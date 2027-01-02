//! SPI 契约回归与离线测试（不依赖外部 MySQL 服务，不启停任何服务进程）。

use std::ffi::c_void;
use std::ptr;

use qexed_database_mysql::backend::{CONTRACT_VERSION, MysqlBackend, PLUGIN_ID};
use qexed_database_mysql::v1::{
    BACKEND_ABI_VERSION, QEXED_DATABASE_MYSQL_BACKEND_V1, backend_v1_table,
    descriptor_json, qexed_database_mysql_backend_v1, qexed_database_mysql_backend_v1_call,
};
use qexed_database_mysql::config::{
    CONFIG_NAME, DEFAULT_KV_TABLE, DEFAULT_MAX_CONNECTIONS, MysqlConfig, SCHEMES, kv_table_ddl,
    normalize_url, validate_identifier,
};
use qexed_database_mysql::error::ErrorCode;
use qexed_database_mysql::protocol::{prepare_execute, prepare_query};
use qexed_database_mysql::redact::{redact_text, redact_url};
use qexed_database_mysql::{
    qexed_database_register_backend, qexed_native_abi_version, qexed_native_call,
    qexed_native_create, qexed_native_describe, qexed_native_destroy, qexed_native_disable,
    qexed_native_enable, qexed_native_on_config_read, qexed_native_register, qexed_native_unload,
    register_backend_json,
};
use qexed_native_abi::{NATIVE_ABI_VERSION, NativeHostApi, call_output_two_phase, describe_strings};
use serde_json::{Value as JsonValue, json};

const SECRET: &str = "S3cr3tP@ssw0rd!";
const UNREACHABLE_URL: &str = "mysql://qexed:S3cr3tP@ssw0rd!@127.0.0.1:1/qexed";

fn unreachable_config() -> MysqlConfig {
    MysqlConfig {
        url: UNREACHABLE_URL.to_string(),
        max_connections: 2,
        acquire_timeout_secs: 1,
        kv_table: DEFAULT_KV_TABLE.to_string(),
        max_rows: 100,
    }
}

fn assert_no_secret(text: &str) {
    assert!(
        !text.contains(SECRET),
        "credentials leaked into output: {text}"
    );
    assert!(
        !text.contains("S3cr3tP"),
        "credentials fragment leaked into output: {text}"
    );
}

#[test]
fn url_scheme_validation_and_pool_constraints() {
    let mysql = normalize_url("mysql://u:p@127.0.0.1:3306/db", 4).expect("mysql scheme");
    assert!(mysql.0.contains("***:***@127.0.0.1:3306/db"));
    assert_eq!(mysql.1.pool_opts().constraints().max(), 4);
    assert_eq!(mysql.1.ip_or_hostname(), "127.0.0.1");
    assert_eq!(mysql.1.db_name(), Some("db"));

    // mariadb:// 必须被归一化为 mysql_async 可接受的 mysql://
    let mariadb = normalize_url("mariadb://u:p@127.0.0.1:3307/maria?pool_max=99", 6)
        .expect("mariadb scheme");
    assert!(mariadb.0.starts_with("mysql://"));
    assert_eq!(mariadb.1.tcp_port(), 3307);
    assert_eq!(mariadb.1.pool_opts().constraints().max(), 6);
    assert!(!mariadb.0.contains("99"), "pool_max from URL should be overridden");

    for bad in ["postgres://127.0.0.1/db", "sqlite://x.db", "http://127.0.0.1"] {
        let err = normalize_url(bad, 4).unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidScheme, "bad={bad}");
    }
    assert_eq!(
        normalize_url("mysql://", 4).unwrap_err().code,
        ErrorCode::InvalidUrl
    );
    assert_eq!(
        normalize_url("   ", 4).unwrap_err().code,
        ErrorCode::NotConfigured
    );
    assert_eq!(
        validate_identifier("qexed_kv; DROP TABLE users").unwrap_err().code,
        ErrorCode::InvalidIdentifier
    );
    assert!(validate_identifier("qexed_kv_2026").is_ok());
}

#[test]
fn parameterized_sql_and_injection_defense() {
    let injection = "1'; DROP TABLE qexed_users; --";
    let sql = "SELECT id, name FROM qexed_users WHERE name = ? AND age > ?";
    let prepared = prepare_query(sql, Some(&json!([injection, 18]))).expect("valid query");
    assert_eq!(prepared.sql, sql, "user values must never be interpolated into SQL");
    assert!(!prepared.sql.contains("DROP TABLE"));
    let mysql_async::Params::Positional(values) = prepared.params else {
        panic!("expected positional parameters");
    };
    assert_eq!(values.len(), 2);
    assert_eq!(
        values[0],
        mysql_async::Value::Bytes(injection.as_bytes().to_vec())
    );
    assert_eq!(values[1], mysql_async::Value::Int(18));

    // 参数数量不符
    assert_eq!(
        prepare_query(sql, Some(&json!([injection])))
            .unwrap_err()
            .code,
        ErrorCode::ParameterCountMismatch
    );
    assert_eq!(
        prepare_query(sql, Some(&json!({"name": injection})))
            .unwrap_err()
            .code,
        ErrorCode::InvalidParameter
    );
    // 查询方法拒绝写语句
    assert_eq!(
        prepare_query("DELETE FROM qexed_users WHERE id = ?", Some(&json!([1])))
            .unwrap_err()
            .code,
        ErrorCode::InvalidSql
    );
    // 多语句拒绝
    assert_eq!(
        prepare_execute(
            "INSERT INTO t VALUES (?); DROP TABLE t",
            Some(&json!([1]))
        )
        .unwrap_err()
        .code,
        ErrorCode::MultipleStatements
    );
    // 字符串字面量中的 ? 不算占位符
    let literal = prepare_query("SELECT '?' AS q, id FROM t WHERE id = ?", Some(&json!([7])))
        .expect("literal question mark ignored");
    assert_eq!(literal.sql, "SELECT '?' AS q, id FROM t WHERE id = ?");
    // 对象/数组参数被序列化为 JSON 字符串绑定，而不是拼接
    let prepared = prepare_execute(
        "UPDATE t SET payload = ? WHERE id = ?",
        Some(&json!([{"a": "1'; DROP TABLE t"}, 3])),
    )
    .expect("object param");
    let mysql_async::Params::Positional(values) = prepared.params else {
        panic!("expected positional parameters");
    };
    assert_eq!(
        values[0],
        mysql_async::Value::Bytes(br#"{"a":"1'; DROP TABLE t"}"#.to_vec())
    );
}

#[test]
fn json_kv_ddl_and_serialization() {
    let ddl = kv_table_ddl(DEFAULT_KV_TABLE);
    assert!(ddl.contains("CREATE TABLE IF NOT EXISTS `qexed_kv`"));
    assert!(ddl.contains("namespace VARCHAR(191) NOT NULL"));
    assert!(ddl.contains("`key` VARCHAR(191) NOT NULL"));
    assert!(ddl.contains("value JSON NOT NULL"));
    assert!(ddl.contains("PRIMARY KEY (namespace, `key`)"));
    assert!(ddl.contains("ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"));
    assert!(!kv_table_ddl("bad; DROP TABLE x").contains("DROP TABLE"));

    // JSON 列字节按结构化 JSON 解析；非 JSON 字节回退为 UTF-8 字符串。
    let payload = br#"{"level":42,"ok":true}"#;
    let parsed = qexed_database_mysql::protocol::mysql_to_json(
        &mysql_async::Value::Bytes(payload.to_vec()),
        mysql_async::consts::ColumnType::MYSQL_TYPE_JSON,
    );
    assert_eq!(parsed, json!({"level": 42, "ok": true}));
    let text = qexed_database_mysql::protocol::mysql_to_json(
        &mysql_async::Value::Bytes(b"plain text".to_vec()),
        mysql_async::consts::ColumnType::MYSQL_TYPE_VAR_STRING,
    );
    assert_eq!(text, json!("plain text"));
    assert_eq!(
        qexed_database_mysql::protocol::mysql_to_json(
            &mysql_async::Value::Int(-7),
            mysql_async::consts::ColumnType::MYSQL_TYPE_LONG
        ),
        json!(-7)
    );
    assert_eq!(
        serde_json::from_str::<JsonValue>(&serde_json::to_string(&json!({"a": [1, null, true]})).unwrap())
            .unwrap(),
        json!({"a": [1, null, true]})
    );
}

#[test]
fn credential_redaction_everywhere() {
    let raw = format!("mysql://alice:{SECRET}@db.internal:3306/qexed?password={SECRET}&ssl=true");
    let redacted = redact_url(&raw);
    assert!(!redacted.contains("alice"));
    assert_no_secret(&redacted);
    assert!(redacted.contains("db.internal:3306/qexed"));
    assert!(redacted.contains("ssl=true"));

    let encoded = "mariadb://bob:S3cr3tP%40ssw0rd%21@127.0.0.1:3306/db";
    let redacted = redact_url(encoded);
    assert!(!redacted.contains("bob"));
    assert_no_secret(&redacted);

    let log_line = "failed to connect to mysql://root:S3cr3tP@ssw0rd!@10.0.0.1/db with {\"password\": \"S3cr3tP@ssw0rd!\"}";
    let cleaned = redact_text(log_line);
    assert_no_secret(&cleaned);
    assert!(cleaned.contains("10.0.0.1/db"));

    let backend = MysqlBackend::new(unreachable_config());
    for method in ["state", "register_backend"] {
        let response = backend.call(method, &json!({})).to_string();
        assert_no_secret(&response);
        assert!(!response.contains("alice"));
    }
    let err_resp = backend.call("health", &json!({})).to_string();
    assert_no_secret(&err_resp);
}

#[test]
fn unreachable_mysql_returns_structured_error_without_panic() {
    let backend = MysqlBackend::new(unreachable_config());
    let cases = [
        ("connect", json!({})),
        ("health", json!({})),
        ("query", json!({"sql": "SELECT 1", "params": []})),
        ("execute", json!({"sql": "INSERT INTO t VALUES (?)", "params": [1]})),
        (
            "transaction",
            json!({"statements": [{"sql": "INSERT INTO t VALUES (?)", "params": [1]}]}),
        ),
        ("get_json", json!({"namespace": "ns", "key": "k"})),
        ("set_json", json!({"namespace": "ns", "key": "k", "value": {"a": 1}})),
    ];
    for (method, req) in cases {
        let resp = backend.call(method, &req);
        assert_eq!(resp["ok"], false, "method={method} resp={resp}");
        assert!(resp["error"].is_string(), "method={method}");
        let code = resp["code"].as_str().unwrap_or_default();
        assert!(
            matches!(
                code,
                "CONNECTION_FAILED" | "ACQUIRE_TIMEOUT" | "HEALTH_CHECK_FAILED"
            ),
            "method={method} unexpected code={code} resp={resp}"
        );
        assert_no_secret(&resp.to_string());
    }
    // 禁用后返回明确的 DISABLED，不尝试连接
    backend.set_enabled(false);
    let disabled = backend.call("query", &json!({"sql": "SELECT 1"}));
    assert_eq!(disabled["code"], "DISABLED");
}

#[tokio::test]
async fn blocking_call_inside_tokio_runtime_is_rejected_without_panic() {
    let backend = MysqlBackend::new(unreachable_config());
    let resp = backend.call("state", &json!({}));
    assert_eq!(resp["ok"], false);
    assert_eq!(resp["code"], "RUNTIME_REENTRANCY");
    // 异步入口在 tokio runtime 内正常工作
    let state = backend.call_async("state", &json!({})).await;
    assert_eq!(state["ok"], true);
    assert_eq!(state["name"], "mysql");
}

#[test]
fn spi_contract_regression_via_native_abi() {
    let api = NativeHostApi::new(ptr::null_mut());
    let handle = unsafe { qexed_native_create(&api) };
    assert!(!handle.is_null());
    let info = unsafe { qexed_native_describe() };
    assert_eq!(unsafe { qexed_native_abi_version() }, NATIVE_ABI_VERSION);
    assert_eq!(
        unsafe { describe_strings(&info) },
        Some(("qexed.database.mysql", "0.1.0"))
    );
    assert_eq!(unsafe { qexed_native_register(handle) }, 0);
    assert_eq!(unsafe { qexed_native_enable(handle) }, 0);

    // 直接导出的 register_backend C 符号（两段式输出）
    let raw = unsafe { call_output_two_phase(|out, cap| qexed_database_register_backend(out, cap)) }
        .expect("register_backend output");
    let desc: JsonValue = serde_json::from_slice(&raw).expect("valid JSON");
    assert_eq!(desc["name"], "mysql");
    assert_eq!(desc["schemes"], json!(SCHEMES));
    assert_eq!(desc["version"], "0.1.0");
    assert_eq!(desc["persistent"], true);
    assert_eq!(desc["supports_transactions"], true);
    assert_eq!(desc["supports_parameterized_sql"], true);
    assert_eq!(register_backend_json(), desc);

    // qexed_native_call 两段式调用（探测与正式写入使用缓存，不重复执行）
    let req = br#"{"name":"mysql"}"#;
    let mut probe = Vec::new();
    let needed = call_two_phase(handle, b"register_backend", req, None);
    assert!(needed >= 0);
    probe.resize(usize::try_from(needed).unwrap(), 0);
    let written = call_two_phase(handle, b"register_backend", req, Some(&mut probe));
    assert_eq!(written, needed);
    let parsed: JsonValue = serde_json::from_slice(&probe).expect("valid JSON");
    assert_eq!(parsed, desc);

    // 核心 PluginConfigRead 事件注入（含脱敏校验）
    let cfg = json!({
        "url": format!("mysql://qexed:{SECRET}@127.0.0.1:1/qexed"),
        "max_connections": 3,
        "acquire_timeout_secs": 1,
        "kv_table": "qexed_kv"
    })
    .to_string();
    let ok = unsafe {
        qexed_native_on_config_read(
            handle,
            PLUGIN_ID.as_ptr(),
            PLUGIN_ID.len(),
            CONFIG_NAME.as_bytes().as_ptr(),
            CONFIG_NAME.len(),
            cfg.as_ptr(),
            cfg.len(),
            ptr::null(),
            0,
        )
    };
    assert_eq!(ok, 0);
    let state_response = native_call_json(handle, "state", b"{}");
    assert_eq!(state_response["ok"], true);
    assert_eq!(state_response["max_connections"], 3);
    assert_no_secret(&state_response.to_string());
    assert!(state_response["url"].as_str().unwrap_or_default().contains("***:***@"));

    // 错误方法/非法 JSON 返回清晰结构，不 panic
    let unknown = native_call_json(handle, "not_a_method", b"{}");
    assert_eq!(unknown["code"], "UNKNOWN_METHOD");
    let bad_name = native_call_json(handle, "register_backend", br#"{"name":"sqlite"}"#);
    assert_eq!(bad_name["code"], "UNSUPPORTED_BACKEND");
    let invalid_json = native_call_json(handle, "query", b"{not-json");
    assert_eq!(invalid_json["code"], "INVALID_REQUEST");

    assert_eq!(unsafe { qexed_native_disable(handle) }, 0);
    assert_eq!(unsafe { qexed_native_unload(handle) }, 0);
    unsafe { qexed_native_destroy(handle) };
}

#[test]
fn spi_request_validation_and_two_phase_buffer() {
    let backend = MysqlBackend::new(MysqlConfig::default());
    // 未配置 URL：校验先于连接，返回静态/请求级错误。
    assert_eq!(
        backend.call("query", &json!({}))["code"],
        "INVALID_REQUEST"
    );
    assert_eq!(
        backend.call("transaction", &json!({"statements": []}))["code"],
        "INVALID_REQUEST"
    );
    assert_eq!(
        backend.call(
            "transaction",
            &json!({"statements": [{"sql": "DELETE FROM t; DROP TABLE t", "params": []}]})
        )["code"],
        "MULTIPLE_STATEMENTS"
    );
    assert_eq!(
        backend.call("get_json", &json!({"namespace": "ns"}))["code"],
        "INVALID_REQUEST"
    );
    assert_eq!(
        backend.call("set_json", &json!({"namespace": "ns", "key": "k"}))["code"],
        "INVALID_REQUEST"
    );
    assert_eq!(
        backend.call("query", &json!({"sql": "SELECT 1"}))["code"],
        "NOT_CONFIGURED"
    );
    assert_eq!(backend.call("unknown", &json!({}))["code"], "UNKNOWN_METHOD");

    // ABI 两段式：缓冲不足返回 NATIVE_BUFFER_TOO_SMALL，且后续读取结果一致。
    let api = NativeHostApi::new(ptr::null_mut());
    let handle = unsafe { qexed_native_create(&api) };
    assert_eq!(unsafe { qexed_native_register(handle) }, 0);
    let needed = call_two_phase(handle, b"state", b"{}", None);
    assert!(needed > 4);
    let mut small = vec![0u8; 4];
    assert_eq!(
        call_two_phase(handle, b"state", b"{}", Some(&mut small)),
        qexed_native_abi::NATIVE_BUFFER_TOO_SMALL
    );
    let mut full = vec![0u8; usize::try_from(needed).unwrap()];
    assert_eq!(
        call_two_phase(handle, b"state", b"{}", Some(&mut full)),
        needed
    );
    let state: JsonValue = serde_json::from_slice(&full).expect("valid JSON");
    assert_eq!(state["name"], "mysql");
    assert_eq!(state["ok"], true);
    unsafe { qexed_native_destroy(handle) };
}

#[test]
fn config_event_bridge_filters_unrelated_and_invalid_events() {
    let api = NativeHostApi::new(ptr::null_mut());
    let handle = unsafe { qexed_native_create(&api) };
    assert_eq!(unsafe { qexed_native_register(handle) }, 0);

    let cfg = br#"{"url":"mariadb://u:p@127.0.0.1:1/qexed","max_connections":9}"#;
    let bad_id = b"qexed.other.plugin";
    assert_eq!(
        unsafe {
            qexed_native_on_config_read(
                handle,
                bad_id.as_ptr(),
                bad_id.len(),
                CONFIG_NAME.as_bytes().as_ptr(),
                CONFIG_NAME.len(),
                cfg.as_ptr(),
                cfg.len(),
                ptr::null(),
                0,
            )
        },
        -1
    );
    let state = native_call_json(handle, "state", b"{}");
    assert_eq!(state["max_connections"], DEFAULT_MAX_CONNECTIONS);

    // 带 error 字段的事件不得应用。
    let err = b"invalid toml";
    assert_eq!(
        unsafe {
            qexed_native_on_config_read(
                handle,
                PLUGIN_ID.as_ptr(),
                PLUGIN_ID.len(),
                CONFIG_NAME.as_bytes().as_ptr(),
                CONFIG_NAME.len(),
                ptr::null(),
                0,
                err.as_ptr(),
                err.len(),
            )
        },
        -1
    );
    // 路径穿越名称不得应用。
    let traversal = b"../../secret";
    assert_eq!(
        unsafe {
            qexed_native_on_config_read(
                handle,
                PLUGIN_ID.as_ptr(),
                PLUGIN_ID.len(),
                traversal.as_ptr(),
                traversal.len(),
                cfg.as_ptr(),
                cfg.len(),
                ptr::null(),
                0,
            )
        },
        -1
    );

    // 合法事件生效。
    assert_eq!(
        unsafe {
            qexed_native_on_config_read(
                handle,
                PLUGIN_ID.as_ptr(),
                PLUGIN_ID.len(),
                CONFIG_NAME.as_bytes().as_ptr(),
                CONFIG_NAME.len(),
                cfg.as_ptr(),
                cfg.len(),
                ptr::null(),
                0,
            )
        },
        0
    );
    let state = native_call_json(handle, "state", b"{}");
    assert_eq!(state["max_connections"], 9);
    assert!(state["url"]
        .as_str()
        .unwrap_or_default()
        .contains("***:***@127.0.0.1:1/qexed"));
    unsafe { qexed_native_destroy(handle) };
}

#[test]
fn v1_backend_abi_table_and_error_paths() {
    // 与 qexed_database::abi::DatabaseBackendV1 布局一致（u32 + u32 + 函数指针）。
    let table = backend_v1_table();
    assert_eq!(table.abi_version, BACKEND_ABI_VERSION);
    assert_eq!(
        usize::try_from(table.struct_size).unwrap(),
        std::mem::size_of::<qexed_database_mysql::v1::DatabaseBackendV1>()
    );
    assert!(table.call.is_some());
    let table_fn = qexed_database_mysql_backend_v1();
    assert_eq!(table_fn.abi_version, QEXED_DATABASE_MYSQL_BACKEND_V1.abi_version);
    assert_eq!(CONTRACT_VERSION, "qexed_database.backend.v1");

    let call_op = |op: &str, req: JsonValue| -> JsonValue {
        let op = op.as_bytes();
        let req = req.to_string().into_bytes();
        let needed = unsafe {
            qexed_database_mysql_backend_v1_call(
                op.as_ptr(),
                op.len(),
                req.as_ptr(),
                req.len(),
                ptr::null_mut(),
                0,
            )
        };
        assert!(needed >= 0, "v1 call probe failed for {op:?}");
        let mut buf = vec![0u8; usize::try_from(needed).unwrap()];
        let written = unsafe {
            qexed_database_mysql_backend_v1_call(
                op.as_ptr(),
                op.len(),
                req.as_ptr(),
                req.len(),
                buf.as_mut_ptr(),
                buf.len(),
            )
        };
        assert_eq!(written, needed);
        serde_json::from_slice(&buf).expect("valid JSON")
    };

    // describe 返回与 qexed_database::spi::BackendDescriptor 完全一致的字段。
    let desc = call_op("describe", json!({}));
    assert_eq!(desc, descriptor_json());
    assert_eq!(desc["name"], "mysql");
    assert_eq!(desc["schemes"], json!(["mysql", "mariadb"]));

    // 不可达 DB 的 connect 返回 disconnected 错误，不返回伪造的 connection_id。
    let connect = call_op("connect", json!({"url": UNREACHABLE_URL}));
    assert_eq!(connect["error"]["code"], "disconnected");
    assert!(connect.get("connection_id").is_none());
    assert_no_secret(&connect.to_string());
    // scheme 非法属于请求/后端错误，与网络断连区分。
    assert_eq!(
        call_op("connect", json!({"url": "postgres://127.0.0.1/db"}))["error"]["code"],
        "backend_error"
    );
    // 不存在连接 ID 的 health/query/execute/begin/commit/rollback/close 均返回清晰错误。
    for op in [
        "health",
        "query",
        "execute",
        "begin",
        "commit",
        "rollback",
        "close",
    ] {
        let resp = call_op(op, json!({"connection_id": 999999}));
        assert_eq!(resp["error"]["code"], "disconnected", "op={op}");
    }
    assert_eq!(
        call_op("unknown_op", json!({}))["error"]["code"],
        "backend_error"
    );
    assert_eq!(
        call_op("query", json!({"connection_id": 1}))["error"]["code"],
        "disconnected"
    );
    assert_eq!(
        call_op("health", json!({}))["error"]["code"],
        "backend_error"
    );
}

fn call_two_phase(
    handle: *mut c_void,
    method: &[u8],
    req: &[u8],
    out: Option<&mut [u8]>,
) -> i64 {
    let ptr = out.as_ref().map_or(ptr::null_mut(), |b| b.as_ptr().cast_mut());
    let len = out.map_or(0, |b| b.len());
    unsafe { qexed_native_call(handle, method.as_ptr(), method.len(), req.as_ptr(), req.len(), ptr, len) }
}

fn native_call_json(handle: *mut c_void, method: &str, req: &[u8]) -> JsonValue {
    let needed = call_two_phase(handle, method.as_bytes(), req, None);
    assert!(needed >= 0, "two-phase probe failed: {needed}");
    let mut buf = vec![0u8; usize::try_from(needed).unwrap()];
    let written = call_two_phase(handle, method.as_bytes(), req, Some(&mut buf));
    assert_eq!(written, needed);
    serde_json::from_slice(&buf).expect("valid JSON response")
}
