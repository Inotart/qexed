//! 内存 KV 兜底后端（**非持久化**，进程退出即丢失）。
//!
//! 无扩展后端注册时仅允许 `memory://`；本后端不伪造数据库连接、不解释 SQL，
//! 仅实现 `get_json` / `set_json` / `delete_json` 与事务提交/回滚语义。

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use serde_json::Value;

use crate::error::DatabaseError;
use crate::spi::{
    BackendDescriptor, DatabaseBackend, DatabaseConnection, ExecuteResult, MEMORY_BACKEND_NAME,
    QueryResult, Statement,
};

#[derive(Debug, Default)]
struct MemoryState {
    data: BTreeMap<(String, String), Value>,
    /// 当前活动事务所有者连接 ID。
    tx_owner: Option<u64>,
    /// 事务写集合（提交时一次性 apply，回滚直接丢弃）。
    staged: BTreeMap<(String, String), Option<Value>>,
}

/// 非持久化内存后端：每建立一次“连接”分配唯一 `conn_id` 用于事务归属判断。
#[derive(Debug, Clone)]
pub struct MemoryBackend {
    state: Arc<Mutex<MemoryState>>,
    next_id: Arc<std::sync::atomic::AtomicU64>,
}

impl Default for MemoryBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl MemoryBackend {
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(MemoryState::default())),
            next_id: Arc::new(std::sync::atomic::AtomicU64::new(1)),
        }
    }
}

impl DatabaseBackend for MemoryBackend {
    fn descriptor(&self) -> BackendDescriptor {
        BackendDescriptor {
            name: MEMORY_BACKEND_NAME.to_string(),
            version: "0.1.0".to_string(),
            schemes: vec!["memory".to_string()],
            persistent: false,
            supports_transactions: true,
            supports_parameterized_sql: false,
        }
    }

    fn connect(&self, url: &str) -> Result<Box<dyn DatabaseConnection>, DatabaseError> {
        if !self.supports_url(url) {
            return Err(DatabaseError::InvalidConfig(format!(
                "memory backend does not accept `{url}`"
            )));
        }
        let id = self
            .next_id
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Ok(Box::new(MemoryConnection {
            id,
            state: Arc::clone(&self.state),
        }))
    }
}

struct MemoryConnection {
    id: u64,
    state: Arc<Mutex<MemoryState>>,
}

impl MemoryConnection {
    fn lock(&self) -> std::sync::MutexGuard<'_, MemoryState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn assert_owner(&self, state: &MemoryState) -> Result<(), DatabaseError> {
        if state.tx_owner != Some(self.id) {
            return Err(DatabaseError::InvalidRequest(
                "no active transaction on this connection".to_string(),
            ));
        }
        Ok(())
    }
}

impl DatabaseConnection for MemoryConnection {
    fn health_check(&mut self) -> Result<(), DatabaseError> {
        drop(self.lock());
        Ok(())
    }

    fn query(&mut self, _stmt: &Statement) -> Result<QueryResult, DatabaseError> {
        Err(DatabaseError::UnsupportedOperation(
            "memory KV backend has no SQL engine; use get_json/set_json".to_string(),
        ))
    }

    fn execute(&mut self, _stmt: &Statement) -> Result<ExecuteResult, DatabaseError> {
        Err(DatabaseError::UnsupportedOperation(
            "memory KV backend has no SQL engine; use get_json/set_json".to_string(),
        ))
    }

    fn begin(&mut self) -> Result<(), DatabaseError> {
        let mut state = self.lock();
        if state.tx_owner.is_some() {
            return Err(DatabaseError::Busy(
                "another connection holds the memory transaction".to_string(),
            ));
        }
        state.tx_owner = Some(self.id);
        state.staged.clear();
        Ok(())
    }

    fn commit(&mut self) -> Result<(), DatabaseError> {
        let mut state = self.lock();
        self.assert_owner(&state)?;
        for ((table, key), value) in std::mem::take(&mut state.staged) {
            match value {
                Some(v) => {
                    state.data.insert((table, key), v);
                }
                None => {
                    state.data.remove(&(table, key));
                }
            }
        }
        state.tx_owner = None;
        Ok(())
    }

    fn rollback(&mut self) -> Result<(), DatabaseError> {
        let mut state = self.lock();
        self.assert_owner(&state)?;
        state.staged.clear();
        state.tx_owner = None;
        Ok(())
    }

    fn close(&mut self) -> Result<(), DatabaseError> {
        if let Ok(mut state) = self.state.lock()
            && state.tx_owner == Some(self.id)
        {
            state.staged.clear();
            state.tx_owner = None;
        }
        Ok(())
    }

    fn kv_get(&mut self, table: &str, key: &str) -> Result<Option<Value>, DatabaseError> {
        let state = self.lock();
        let composite = (table.to_string(), key.to_string());
        if state.tx_owner == Some(self.id)
            && let Some(staged) = state.staged.get(&composite)
        {
            return Ok(staged.clone());
        }
        Ok(state.data.get(&composite).cloned())
    }

    fn kv_set(&mut self, table: &str, key: &str, value: &Value) -> Result<(), DatabaseError> {
        let mut state = self.lock();
        let composite = (table.to_string(), key.to_string());
        if state.tx_owner == Some(self.id) {
            state.staged.insert(composite, Some(value.clone()));
        } else {
            state.data.insert(composite, value.clone());
        }
        Ok(())
    }

    fn kv_delete(&mut self, table: &str, key: &str) -> Result<bool, DatabaseError> {
        let mut state = self.lock();
        let composite = (table.to_string(), key.to_string());
        if state.tx_owner == Some(self.id) {
            let existed = state
                .staged
                .get(&composite)
                .and_then(Option::as_ref)
                .or_else(|| state.data.get(&composite))
                .is_some();
            state.staged.insert(composite, None);
            return Ok(existed);
        }
        Ok(state.data.remove(&composite).is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn memory_backend_is_explicitly_non_persistent_and_rejects_sql() {
        let backend = MemoryBackend::new();
        assert!(!backend.descriptor().persistent);
        assert_eq!(backend.descriptor().schemes, vec!["memory"]);
        let mut conn = backend.connect("memory://").unwrap();
        assert!(conn.health_check().is_ok());
        assert!(matches!(
            conn.query(&Statement::new("SELECT 1", vec![])),
            Err(DatabaseError::UnsupportedOperation(_))
        ));
        assert!(backend.connect("mysql://localhost/db").is_err());
    }

    #[test]
    fn transaction_commit_rollback_and_busy() {
        let backend = MemoryBackend::new();
        let mut a = backend.connect("memory://").unwrap();
        let mut b = backend.connect("memory://").unwrap();
        a.kv_set("t", "k", &json!({"v": 1})).unwrap();
        assert_eq!(a.kv_get("t", "k").unwrap(), Some(json!({"v": 1})));

        a.begin().unwrap();
        assert!(matches!(b.begin(), Err(DatabaseError::Busy(_))));
        a.kv_set("t", "k", &json!({"v": 2})).unwrap();
        a.kv_set("t", "k2", &json!("new")).unwrap();
        // 未提交前另一连接看不到写集合。
        assert_eq!(b.kv_get("t", "k").unwrap(), Some(json!({"v": 1})));
        assert_eq!(b.kv_get("t", "k2").unwrap(), None);
        a.commit().unwrap();
        assert_eq!(b.kv_get("t", "k").unwrap(), Some(json!({"v": 2})));
        assert_eq!(b.kv_get("t", "k2").unwrap(), Some(json!("new")));

        b.begin().unwrap();
        b.kv_set("t", "k", &json!(99)).unwrap();
        b.kv_delete("t", "k2").unwrap();
        b.rollback().unwrap();
        assert_eq!(a.kv_get("t", "k").unwrap(), Some(json!({"v": 2})));
        assert_eq!(a.kv_get("t", "k2").unwrap(), Some(json!("new")));
    }
}
