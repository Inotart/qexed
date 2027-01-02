//! 集成测试公共桩：可控延迟/故障的 Mock 后端与 ABI 测试载荷。

#![allow(dead_code)]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use qexed_database::{
    BackendDescriptor, BackendRegistry, DatabaseBackend, DatabaseConnection,
    DatabaseError, ExecuteResult, QueryResult, Statement,
};
use serde_json::json;

#[derive(Debug, Default)]
pub struct MockState {
    pub connections_created: AtomicUsize,
    pub live_connections: AtomicUsize,
    pub connect_delay_ms: u64,
    pub query_delay_ms: u64,
    pub fail_first_connects: usize,
    pub fail_first_queries: AtomicUsize,
    pub events: Mutex<Vec<String>>,
}

impl MockState {
    pub fn record(&self, event: impl Into<String>) {
        self.events.lock().unwrap_or_else(|e| e.into_inner()).push(event.into());
    }
}

#[derive(Clone)]
pub struct MockBackend {
    pub desc: BackendDescriptor,
    pub state: Arc<MockState>,
}

impl MockBackend {
    pub fn new(name: &str, scheme: &str, state: Arc<MockState>) -> Self {
        Self {
            desc: BackendDescriptor {
                name: name.to_string(),
                version: "0.1.0".to_string(),
                schemes: vec![scheme.to_string()],
                persistent: true,
                supports_transactions: true,
                supports_parameterized_sql: true,
            },
            state,
        }
    }

    pub fn register(self, registry: &BackendRegistry) {
        registry.register(Arc::new(self)).unwrap();
    }
}

impl DatabaseBackend for MockBackend {
    fn descriptor(&self) -> BackendDescriptor {
        self.desc.clone()
    }

    fn connect(&self, url: &str) -> Result<Box<dyn DatabaseConnection>, DatabaseError> {
        if self.state.connect_delay_ms > 0 {
            std::thread::sleep(Duration::from_millis(self.state.connect_delay_ms));
        }
        if self
            .state
            .connections_created
            .fetch_add(1, Ordering::SeqCst)
            < self.state.fail_first_connects
        {
            return Err(DatabaseError::Disconnected(format!(
                "transient handshake failure at {url}"
            )));
        }
        self.state.live_connections.fetch_add(1, Ordering::SeqCst);
        self.state.record("connect");
        Ok(Box::new(MockConnection {
            state: Arc::clone(&self.state),
        }))
    }
}

struct MockConnection {
    state: Arc<MockState>,
}

impl MockConnection {
    fn run_stmt(&mut self, stmt: &Statement) -> Result<(), DatabaseError> {
        if self.state.query_delay_ms > 0 {
            std::thread::sleep(Duration::from_millis(self.state.query_delay_ms));
        }
        self.state.record(format!("stmt:{}|params={:?}", stmt.sql, stmt.params));
        if self.state.fail_first_queries.load(Ordering::SeqCst) > 0 {
            self.state
                .fail_first_queries
                .fetch_sub(1, Ordering::SeqCst);
            return Err(DatabaseError::Disconnected(
                "connection lost with password=s3cr3t-pass".to_string(),
            ));
        }
        Ok(())
    }
}

impl DatabaseConnection for MockConnection {
    fn health_check(&mut self) -> Result<(), DatabaseError> {
        Ok(())
    }

    fn query(&mut self, stmt: &Statement) -> Result<QueryResult, DatabaseError> {
        self.run_stmt(stmt)?;
        if stmt.sql.starts_with("SELECT value") {
            return Ok(QueryResult {
                columns: vec!["value".to_string()],
                rows: vec![vec![json!({"stored": true})]],
            });
        }
        Ok(QueryResult {
            columns: vec!["ok".to_string()],
            rows: vec![vec![json!(1)]],
        })
    }

    fn execute(&mut self, stmt: &Statement) -> Result<ExecuteResult, DatabaseError> {
        self.run_stmt(stmt)?;
        Ok(ExecuteResult {
            affected: 1,
            last_insert_id: None,
        })
    }

    fn begin(&mut self) -> Result<(), DatabaseError> {
        self.state.record("begin");
        Ok(())
    }

    fn commit(&mut self) -> Result<(), DatabaseError> {
        self.state.record("commit");
        Ok(())
    }

    fn rollback(&mut self) -> Result<(), DatabaseError> {
        self.state.record("rollback");
        Ok(())
    }

    fn close(&mut self) -> Result<(), DatabaseError> {
        self.state.live_connections.fetch_sub(1, Ordering::SeqCst);
        self.state.record("close");
        Ok(())
    }
}

/// 构造默认内存配置 JSON。
pub fn memory_config_json() -> String {
    json!({"url": "memory://", "max_connections": 4, "min_connections": 1}).to_string()
}

/// 构造含凭据的 URL（用于脱敏断言，测试用假密码）。
pub const SECRET_PASSWORD: &str = "s3cr3t-pass";

pub fn secret_mysql_config_json() -> String {
    json!({
        "url": format!("mysql://app:{SECRET_PASSWORD}@127.0.0.1:3306/qexed?api_key=sk-topsecret"),
        "max_connections": 2,
        "min_connections": 1,
        "acquire_timeout_secs": 1,
        "api_key": "sk-topsecret"
    })
    .to_string()
}

pub fn assert_no_secrets(text: &str) {
    assert!(!text.contains(SECRET_PASSWORD), "password leaked: {text}");
    assert!(!text.contains("sk-topsecret"), "api_key leaked: {text}");
}
