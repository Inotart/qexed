//! 统一连接池、扩展 SPI 与 `DatabaseStore` 行为测试（纯内存桩，不接触真实网络）。

mod common;

use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::time::{Duration, Instant};

use common::{MockBackend, MockState, assert_no_secrets, secret_mysql_config_json};
use qexed_database::{
    BackendDescriptor, BackendRegistry, ConnectionManager, DatabaseBackend, DatabaseConfig,
    DatabaseError, DatabasePool, DatabaseStore, MEMORY_BACKEND_NAME, Statement, StoreOp,
    config_save_event, redact_text, redact_url, scheme_of, validate_statement,
};
use qexed_kernel::PluginConfigRead;
use serde_json::json;

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
}

#[test]
fn config_parsing_event_cache_and_redaction() {
    // 缺省配置：明确非持久化的内存模式，越界值收敛。
    let cfg = DatabaseConfig::from_core_json(
        r#"{"max_connections":9999,"min_connections":50,"acquire_timeout_secs":0,"idle_timeout_secs":999999,"max_retries":99,"backend":" MYSQL ","unknown_field":true}"#,
    )
    .unwrap();
    assert_eq!(cfg.url, "memory://");
    assert_eq!(cfg.max_connections, 128);
    assert_eq!(cfg.min_connections, 50);
    assert_eq!(cfg.acquire_timeout_secs, 1);
    assert_eq!(cfg.idle_timeout_secs, 86_400);
    assert_eq!(cfg.max_retries, 3);
    assert_eq!(cfg.backend.as_deref(), Some("mysql"));

    // 非法 URL / 表名报错，且错误文本不含密码。
    let err = DatabaseConfig::from_core_json(
        r#"{"url":"bad url://u:s3cr3t-pass@host/db"}"#,
    )
    .unwrap_err();
    assert!(matches!(err, DatabaseError::InvalidConfig(_)));
    assert_no_secrets(&err.to_string());
    assert!(DatabaseConfig::from_core_json(r#"{"kv_table":"bad;DROP"}"#).is_err());
    assert!(scheme_of("mysql://host").is_some());
    assert!(scheme_of("not-a-url").is_none());
    assert_eq!(redact_url("redis://:secret@host:6379/0?password=p"), "redis://:[REDACTED]@host:6379/0?password=[REDACTED]");
    assert!(!redact_text("Bearer abc.def", &[]).contains("abc.def"));

    // PluginConfigSave 契约。
    let save = config_save_event(&cfg);
    assert_eq!(save.plugin_id, "qexed.database");
    assert_eq!(save.name, "database");
    assert_eq!(DatabaseConfig::from_core_json(&save.content).unwrap(), cfg);

    // 核心 PluginConfigRead 事件按 plugin_id 与路径过滤。
    let cache = qexed_database::ConfigEventCache::new("qexed.database");
    assert!(!cache.on_config_read(&PluginConfigRead {
        plugin_id: "other.plugin".into(),
        name: "database".into(),
        content: Some("{}".into()),
        error: None,
    }));
    assert!(!cache.on_config_read(&PluginConfigRead {
        plugin_id: "qexed.database".into(),
        name: "../escape".into(),
        content: Some("{}".into()),
        error: None,
    }));
    assert!(cache.read_json("database").is_err());
    assert!(cache.on_config_read(&PluginConfigRead {
        plugin_id: "qexed.database".into(),
        name: "database".into(),
        content: Some(r#"{"url":"memory://"}"#.into()),
        error: None,
    }));
    assert!(String::from_utf8(cache.read_json("database").unwrap())
        .unwrap()
        .contains("memory://"));
}

#[test]
fn pool_acquire_limit_and_timeout() {
    let rt = runtime();
    rt.block_on(async {
        let state = Arc::new(MockState {
            connect_delay_ms: 80,
            ..Default::default()
        });
        let registry = BackendRegistry::new();
        MockBackend::new("mock", "mock", Arc::clone(&state)).register(&registry);
        let config = DatabaseConfig::from_core_json(
            r#"{"url":"mock://local","backend":"mock","max_connections":2,"min_connections":0,"acquire_timeout_secs":1}"#,
        )
        .unwrap();
        let pool = DatabasePool::open(config, &registry).await.unwrap();

        let start = Instant::now();
        let a = pool.acquire().await.unwrap();
        let b = pool.acquire().await.unwrap();
        assert!(start.elapsed() >= Duration::from_millis(60));
        assert_eq!(pool.health_snapshot().total, 2);
        assert_eq!(pool.health_snapshot().active, 2);

        let timeout_start = Instant::now();
        let err = pool.acquire().await.unwrap_err();
        assert!(matches!(err, DatabaseError::AcquireTimeout { secs: 1 }), "{err:?}");
        assert!(timeout_start.elapsed() >= Duration::from_millis(900));
        assert_eq!(pool.health_snapshot().acquire_timeouts, 1);

        // 归还后第三次获取成功，且不会超过 max_connections 创建第三条物理连接。
        a.release().unwrap();
        let c = pool.acquire().await.unwrap();
        assert_eq!(pool.health_snapshot().total, 2);
        drop((b, c));
        assert_eq!(state.live_connections.load(std::sync::atomic::Ordering::SeqCst), 2);
        pool.close().await.unwrap();
        assert!(matches!(pool.acquire().await, Err(DatabaseError::PoolClosed)));
        assert!(pool.health_snapshot().closed);
    });
}

#[test]
fn memory_kv_read_write_and_transaction_semantics() {
    let rt = runtime();
    rt.block_on(async {
        let registry = BackendRegistry::new();
        let cfg = DatabaseConfig::default();
        let pool = DatabasePool::open(cfg, &registry).await.unwrap();
        let store = DatabaseStore::new(Arc::new(pool));

        assert_eq!(store.health().backend, MEMORY_BACKEND_NAME);
        assert!(!store.health().persistent);
        assert_eq!(store.get_json("perm:alice").await.unwrap(), None);
        store.set_json("perm:alice", json!({"group": "admin"})).await.unwrap();
        assert_eq!(
            store.get_json("perm:alice").await.unwrap(),
            Some(json!({"group": "admin"}))
        );
        assert_eq!(
            store.request_json(br#"{"op":"get_json","key":"perm:alice"}"#)
                .await
                .unwrap()["found"],
            true
        );

        // 事务提交：两条写入原子生效。
        let committed = store
            .transaction(vec![
                StoreOp::SetJson {
                    table: None,
                    key: "tx:a".into(),
                    value: json!(1),
                },
                StoreOp::SetJson {
                    table: None,
                    key: "tx:b".into(),
                    value: json!(2),
                },
            ])
            .await
            .unwrap();
        assert_eq!(committed["results"].as_array().unwrap().len(), 2);
        assert_eq!(store.get_json("tx:a").await.unwrap(), Some(json!(1)));
        assert_eq!(store.get_json("tx:b").await.unwrap(), Some(json!(2)));

        // 事务中失败：整体回滚，先前写入保留、新增写入不生效。
        let err = store
            .transaction(vec![
                StoreOp::SetJson {
                    table: None,
                    key: "tx:a".into(),
                    value: json!(99),
                },
                StoreOp::Query {
                    sql: "SELECT 1".into(),
                    params: vec![],
                },
            ])
            .await
            .unwrap_err();
        assert!(matches!(err, DatabaseError::UnsupportedOperation(_)), "{err}");
        assert_eq!(store.get_json("tx:a").await.unwrap(), Some(json!(1)));

        // 显式 delete_json。
        assert!(store.delete_json("tx:b").await.unwrap());
        assert!(!store.delete_json("tx:b").await.unwrap());
        assert_eq!(store.get_json("tx:b").await.unwrap(), None);
        store.close().await.unwrap();
    });
}

#[test]
fn backend_registration_replacement_and_unregistration() {
    let rt = runtime();
    rt.block_on(async {
        let registry = BackendRegistry::new();
        let state_v1 = Arc::new(MockState::default());
        let mut v1 = MockBackend::new("customdb", "customdb", Arc::clone(&state_v1));
        v1.desc.version = "1.0.0".into();
        assert!(registry.register(Arc::new(v1)).unwrap().is_none());

        let state_v2 = Arc::new(MockState::default());
        let mut v2 = MockBackend::new("customdb", "customdb", Arc::clone(&state_v2));
        v2.desc.version = "2.0.0".into();
        let replaced = registry.register(Arc::new(v2)).unwrap().unwrap();
        assert_eq!(replaced.version, "1.0.0");
        assert_eq!(registry.descriptors()[0].version, "2.0.0");

        let cfg = DatabaseConfig::from_core_json(r#"{"url":"customdb://local"}"#).unwrap();
        let pool = DatabasePool::open(cfg.clone(), &registry).await.unwrap();
        assert_eq!(pool.health_snapshot().backend, "customdb");
        assert_eq!(state_v2.connections_created.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(state_v1.connections_created.load(std::sync::atomic::Ordering::SeqCst), 0);
        pool.close().await.unwrap();

        // 卸载后不再伪造连接：返回 NoBackend；memory:// 仍安全降级。
        assert_eq!(registry.unregister("customdb").unwrap().version, "2.0.0");
        let err = DatabasePool::open(cfg, &registry).await.unwrap_err();
        assert!(matches!(err, DatabaseError::NoBackend { scheme } if scheme == "customdb"));
        let mem = DatabasePool::open(DatabaseConfig::default(), &registry).await.unwrap();
        assert_eq!(mem.health_snapshot().backend, MEMORY_BACKEND_NAME);
        assert!(!mem.health_snapshot().persistent);
        mem.close().await.unwrap();

        // 显式指定不存在的后端名 → UnknownBackend。
        let cfg_explicit = DatabaseConfig::from_core_json(
            r#"{"url":"memory://","backend":"ghost"}"#,
        )
        .unwrap();
        assert!(matches!(
            DatabasePool::open(cfg_explicit, &registry).await,
            Err(DatabaseError::UnknownBackend(_))
        ));
    });
}

#[test]
fn sql_injection_guard_and_parameterized_entry() {
    assert!(validate_statement(&Statement::new("SELECT * FROM t WHERE k = $1", vec![json!("x")])).is_ok());
    assert!(validate_statement(&Statement::new("SELECT 1; DROP TABLE t", vec![])).is_err());
    assert!(validate_statement(&Statement::new("SELECT 1 -- comment", vec![])).is_err());
    assert!(validate_statement(&Statement::new("SELECT /* x */ 1", vec![])).is_err());
    assert!(validate_statement(&Statement::new("SELECT 'unterminated", vec![])).is_err());
    assert!(validate_statement(&Statement::new("SELECT \0", vec![])).is_err());
    assert!(validate_statement(&Statement::new("SELECT 'a;b';", vec![])).is_ok());

    let rt = runtime();
    rt.block_on(async {
        let state = Arc::new(MockState::default());
        let registry = BackendRegistry::new();
        MockBackend::new("sqlmock", "sqlmock", Arc::clone(&state)).register(&registry);
        let cfg = DatabaseConfig::from_core_json(r#"{"url":"sqlmock://local"}"#).unwrap();
        let pool = Arc::new(DatabasePool::open(cfg, &registry).await.unwrap());
        let store = DatabaseStore::new(pool);

        let err = store
            .query("SELECT 1; DELETE FROM users", vec![])
            .await
            .unwrap_err();
        assert_eq!(err.code(), "sql_injection_guard");

        let err = store
            .request(StoreOp::SetJson {
                table: Some("bad; table".into()),
                key: "k".into(),
                value: json!(1),
            })
            .await
            .unwrap_err();
        assert_eq!(err.code(), "invalid_request");

        // 参数化查询将值原样交给驱动，绝不拼入 SQL。
        let result = store
            .query("SELECT value FROM kv WHERE key = $1", vec![json!("alice' OR 1=1")])
            .await
            .unwrap();
        assert_eq!(result["columns"], json!(["value"]));
        {
            let events = state.events.lock().unwrap_or_else(|e| e.into_inner());
            assert!(events.iter().any(|event| event.contains("stmt:SELECT value FROM kv WHERE key = $1|params=[String(\"alice' OR 1=1\")]")));
        }

        // 默认 KV SQL 走参数绑定，key 不进入 SQL 文本。
        store.set_json("kv_key", json!({"v": 7})).await.unwrap();
        {
            let events = state.events.lock().unwrap_or_else(|e| e.into_inner());
            assert!(events.iter().any(|event| event.contains("ON CONFLICT (key)") && event.contains("kv_key") && !event.contains("INSERT INTO qexed_kv (key, value) VALUES (kv_key")));
        }
        assert_eq!(store.get_json("kv_key").await.unwrap(), Some(json!({"stored": true})));
        store.close().await.unwrap();
    });
}

#[test]
fn disconnect_retry_and_transaction_no_retry() {
    let rt = runtime();
    rt.block_on(async {
        let state = Arc::new(MockState {
            fail_first_queries: AtomicUsize::new(1),
            ..Default::default()
        });
        let registry = BackendRegistry::new();
        MockBackend::new("retrydb", "retrydb", Arc::clone(&state)).register(&registry);
        let cfg = DatabaseConfig::from_core_json(
            r#"{"url":"retrydb://local","max_retries":1,"retry_delay_ms":1}"#,
        )
        .unwrap();
        let store = DatabaseStore::new(Arc::new(
            DatabasePool::open(cfg, &registry).await.unwrap(),
        ));

        // 单条幂等操作断连后自动重试成功，错误文本在对外帧中已脱敏。
        let result = store.execute("UPDATE t SET v = $1", vec![json!(1)]).await.unwrap();
        assert_eq!(result["affected"], 1);
        assert_eq!(state.fail_first_queries.load(std::sync::atomic::Ordering::SeqCst), 0);

        // 事务遇断连不自动重试，触发回滚。
        state.fail_first_queries.store(1, std::sync::atomic::Ordering::SeqCst);
        let err = store
            .transaction(vec![StoreOp::Execute {
                sql: "UPDATE t SET v = $1".into(),
                params: vec![json!(2)],
            }])
            .await
            .unwrap_err();
        assert_eq!(err.code(), "disconnected");
        assert_no_secrets(&err.to_string());
        {
            let events = state.events.lock().unwrap_or_else(|e| e.into_inner());
            assert_eq!(events.iter().filter(|e| e.as_str() == "rollback").count(), 1);
        }
        store.close().await.unwrap();
    });
}

#[test]
fn connection_manager_trait_and_secret_config_redaction() {
    let rt = runtime();
    rt.block_on(async {
        let registry = BackendRegistry::new();
        let cfg = DatabaseConfig::from_core_json(&secret_mysql_config_json()).unwrap();
        let err = DatabasePool::open(cfg.clone(), &registry).await.unwrap_err();
        assert!(matches!(&err, DatabaseError::NoBackend { scheme } if scheme == "mysql"));
        assert_no_secrets(&err.to_string());
        assert_no_secrets(&format!("{cfg:?}"));
        assert_no_secrets(&cfg.redact("failed: password=s3cr3t-pass api_key=sk-topsecret"));

        // 通过 ConnectionManager trait 调用，验证统一接口。
        let manager: &dyn ConnectionManager = &DatabasePool::open(DatabaseConfig::default(), &registry).await.unwrap();
        assert_eq!(manager.health_check().await.unwrap().backend, MEMORY_BACKEND_NAME);
        let conn = manager.acquire().await.unwrap();
        manager.release(conn).await.unwrap();
        manager.close().await.unwrap();
        assert!(matches!(manager.acquire().await, Err(DatabaseError::PoolClosed)));
    });
}

#[test]
fn descriptor_validation_rejects_bad_metadata() {
    let bad = BackendDescriptor {
        name: "Bad Name".into(),
        version: "1".into(),
        schemes: vec!["bad".into()],
        persistent: true,
        supports_transactions: false,
        supports_parameterized_sql: false,
    };
    assert!(bad.validate().is_err());
    let good = MockBackend::new("valid", "valid", Arc::new(MockState::default())).descriptor();
    assert!(good.validate().is_ok());
}
