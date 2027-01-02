//! 面向上层插件的统一 `DatabaseStore` JSON API。
//!
//! 支持 `query` / `execute` / `transaction` / `get_json` / `set_json` / `delete_json`；
//! 所有驱动调用在后台运行时经 `spawn_blocking` 完成，调用方只需提交并轮询 `request_id`。
//!
//! SQL 注入防护：
//! - `query` / `execute` / `transaction` 的唯一入口是 [`Statement`]（`sql` + `params` 数组）；
//! - [`validate_statement`] 拒绝堆叠语句、SQL 注释与 NUL 字节；
//! - 后端必须使用驱动参数绑定 API，禁止将 `params` 拼接进 SQL 文本；
//! - KV 接口的表名走标识符白名单，key/value 一律作为参数绑定。

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::config::{DEFAULT_KV_TABLE, DatabaseConfig, is_safe_identifier};
use crate::error::DatabaseError;
use crate::pool::{DatabasePool, PoolHealth, PooledConnection};
use crate::spi::{Statement, validate_statement};

/// 最大 key 长度，防止异常请求占用内存。
pub const MAX_KV_KEY_LEN: usize = 512;
/// 单事务最大语句数。
pub const MAX_TRANSACTION_STATEMENTS: usize = 128;

/// 统一存储操作（JSON 标签 `op`）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum StoreOp {
    Query {
        sql: String,
        params: Vec<Value>,
    },
    Execute {
        sql: String,
        params: Vec<Value>,
    },
    Transaction {
        statements: Vec<StoreOp>,
    },
    GetJson {
        #[serde(default)]
        table: Option<String>,
        key: String,
    },
    SetJson {
        #[serde(default)]
        table: Option<String>,
        key: String,
        value: Value,
    },
    DeleteJson {
        #[serde(default)]
        table: Option<String>,
        key: String,
    },
}

impl StoreOp {
    /// 校验请求结构与参数化 SQL 约束。
    pub fn validate(&self) -> Result<(), DatabaseError> {
        match self {
            Self::Query { sql, params } | Self::Execute { sql, params } => {
                validate_statement(&Statement::new(sql, params.clone()))?;
                Ok(())
            }
            Self::Transaction { statements } => {
                if statements.is_empty() || statements.len() > MAX_TRANSACTION_STATEMENTS {
                    return Err(DatabaseError::InvalidRequest(
                        "transaction must contain 1..=128 statements".to_string(),
                    ));
                }
                for stmt in statements {
                    match stmt {
                        Self::Query { .. }
                        | Self::Execute { .. }
                        | Self::GetJson { .. }
                        | Self::SetJson { .. }
                        | Self::DeleteJson { .. } => stmt.validate()?,
                        Self::Transaction { .. } => {
                            return Err(DatabaseError::InvalidRequest(
                                "nested transactions are not allowed".to_string(),
                            ));
                        }
                    }
                }
                Ok(())
            }
            Self::GetJson { table, key }
            | Self::DeleteJson { table, key }
            | Self::SetJson { table, key, .. } => {
                validate_kv(table.as_deref(), key)?;
                Ok(())
            }
        }
    }
}

fn validate_kv(table: Option<&str>, key: &str) -> Result<String, DatabaseError> {
    let table = table.unwrap_or(DEFAULT_KV_TABLE);
    if !is_safe_identifier(table) {
        return Err(DatabaseError::InvalidRequest(
            "unsafe kv table identifier".to_string(),
        ));
    }
    if key.is_empty() || key.len() > MAX_KV_KEY_LEN {
        return Err(DatabaseError::InvalidRequest(
            "kv key length must be 1..=512".to_string(),
        ));
    }
    Ok(table.to_string())
}

/// 统一存储服务：持有一个 [`DatabasePool`]，向 Rust 调用者提供异步 JSON API。
#[derive(Clone, Debug)]
pub struct DatabaseStore {
    pool: Arc<DatabasePool>,
}

impl DatabaseStore {
    #[must_use]
    pub fn new(pool: Arc<DatabasePool>) -> Self {
        Self { pool }
    }

    #[must_use]
    pub fn pool(&self) -> &Arc<DatabasePool> {
        &self.pool
    }

    #[must_use]
    pub fn health(&self) -> PoolHealth {
        self.pool.health_snapshot()
    }

    /// 执行单个存储操作，带有限断连重试（事务不自动重试）。
    pub async fn request(&self, op: StoreOp) -> Result<Value, DatabaseError> {
        op.validate()?;
        let retriable = !matches!(op, StoreOp::Transaction { .. });
        let cfg = self.pool.config().clone();
        let mut attempt = 0;
        loop {
            let mut conn = match self.pool.acquire().await {
                Ok(conn) => conn,
                Err(err) => return Err(sanitize_error(&err, &cfg)),
            };
            let op_clone = op.clone();
            let (result, conn) = tokio::task::spawn_blocking(move || {
                let outcome = run_op(&mut conn, op_clone);
                (outcome, conn)
            })
            .await
            .map_err(|err| DatabaseError::Backend(format!("worker task failed: {err}")))?;

            match result {
                Ok(value) => return Ok(value),
                Err(err) => {
                    let err = sanitize_error(&err, &cfg);
                    if retriable && err.is_transient() && attempt < cfg.max_retries {
                        conn.invalidate();
                        attempt += 1;
                        tokio::time::sleep(std::time::Duration::from_millis(cfg.retry_delay_ms))
                            .await;
                        continue;
                    }
                    if err.is_transient() {
                        conn.invalidate();
                    } else {
                        drop(conn);
                    }
                    return Err(err);
                }
            }
        }
    }

    /// 直接执行 JSON 请求体（与 `db_call` 使用同一套 [`StoreOp`] 协议）。
    pub async fn request_json(&self, req_json: &[u8]) -> Result<Value, DatabaseError> {
        let op: StoreOp = serde_json::from_slice(req_json)
            .map_err(|err| DatabaseError::InvalidRequest(format!("invalid JSON: {err}")))?;
        self.request(op).await
    }

    /// 参数化查询。
    pub async fn query(
        &self,
        sql: impl Into<String>,
        params: Vec<Value>,
    ) -> Result<Value, DatabaseError> {
        self.request(StoreOp::Query {
            sql: sql.into(),
            params,
        })
        .await
    }

    /// 参数化执行。
    pub async fn execute(
        &self,
        sql: impl Into<String>,
        params: Vec<Value>,
    ) -> Result<Value, DatabaseError> {
        self.request(StoreOp::Execute {
            sql: sql.into(),
            params,
        })
        .await
    }

    /// 单连接事务：任一语句失败即整体回滚，不自动重试。
    pub async fn transaction(&self, statements: Vec<StoreOp>) -> Result<Value, DatabaseError> {
        self.request(StoreOp::Transaction { statements }).await
    }

    /// 读取 KV 值；不存在时返回 `None`。
    pub async fn get_json(
        &self,
        key: impl Into<String>,
    ) -> Result<Option<Value>, DatabaseError> {
        let value = self
            .request(StoreOp::GetJson {
                table: None,
                key: key.into(),
            })
            .await?;
        let found = value.get("found").and_then(Value::as_bool).unwrap_or(false);
        Ok(found.then(|| value.get("value").cloned()).flatten())
    }

    /// 写入 KV 值（Upsert 语义）。
    pub async fn set_json(
        &self,
        key: impl Into<String>,
        value: Value,
    ) -> Result<(), DatabaseError> {
        self.request(StoreOp::SetJson {
            table: None,
            key: key.into(),
            value,
        })
        .await?;
        Ok(())
    }

    /// 删除 KV 值。
    pub async fn delete_json(&self, key: impl Into<String>) -> Result<bool, DatabaseError> {
        let value = self
            .request(StoreOp::DeleteJson {
                table: None,
                key: key.into(),
            })
            .await?;
        Ok(value.get("deleted").and_then(Value::as_bool).unwrap_or(false))
    }

    pub async fn close(&self) -> Result<(), DatabaseError> {
        self.pool.close().await
    }
}

fn run_op(conn: &mut PooledConnection, op: StoreOp) -> Result<Value, DatabaseError> {
    match op {
        StoreOp::Query { sql, params } => {
            let stmt = Statement::new(sql, params);
            let result = conn.query(&stmt)?;
            Ok(json!({
                "columns": result.columns,
                "rows": result.rows,
            }))
        }
        StoreOp::Execute { sql, params } => {
            let stmt = Statement::new(sql, params);
            let result = conn.execute(&stmt)?;
            Ok(json!({
                "affected": result.affected,
                "last_insert_id": result.last_insert_id,
            }))
        }
        StoreOp::Transaction { statements } => {
            conn.begin()?;
            let mut results = Vec::with_capacity(statements.len());
            for stmt in statements {
                match run_leaf(conn, stmt) {
                    Ok(value) => results.push(value),
                    Err(err) => {
                        let _ = conn.rollback();
                        return Err(err);
                    }
                }
            }
            match conn.commit() {
                Ok(()) => Ok(json!({ "results": results })),
                Err(err) => {
                    let _ = conn.rollback();
                    Err(err)
                }
            }
        }
        leaf => run_leaf(conn, leaf),
    }
}

fn run_leaf(conn: &mut PooledConnection, op: StoreOp) -> Result<Value, DatabaseError> {
    match op {
        StoreOp::Query { sql, params } => {
            let result = conn.query(&Statement::new(sql, params))?;
            Ok(json!({ "columns": result.columns, "rows": result.rows }))
        }
        StoreOp::Execute { sql, params } => {
            let result = conn.execute(&Statement::new(sql, params))?;
            Ok(json!({ "affected": result.affected, "last_insert_id": result.last_insert_id }))
        }
        StoreOp::GetJson { table, key } => {
            let table = validate_kv(table.as_deref(), &key)?;
            let value = conn.kv_get(&table, &key)?;
            Ok(json!({
                "key": key,
                "found": value.is_some(),
                "value": value,
            }))
        }
        StoreOp::SetJson { table, key, value } => {
            let table = validate_kv(table.as_deref(), &key)?;
            conn.kv_set(&table, &key, &value)?;
            Ok(json!({ "ok": true, "key": key }))
        }
        StoreOp::DeleteJson { table, key } => {
            let table = validate_kv(table.as_deref(), &key)?;
            let deleted = conn.kv_delete(&table, &key)?;
            Ok(json!({ "ok": true, "deleted": deleted }))
        }
        StoreOp::Transaction { .. } => Err(DatabaseError::InvalidRequest(
            "nested transactions are not allowed".to_string(),
        )),
    }
}

/// 在所有对外错误文本中抹除 URL/API key 凭据，同时保留原错误码与重试语义。
#[must_use]
pub fn sanitize_error(err: &DatabaseError, cfg: &DatabaseConfig) -> DatabaseError {
    let r = |msg: &str| cfg.redact(msg);
    match err {
        DatabaseError::InvalidConfig(m) => DatabaseError::InvalidConfig(r(m)),
        DatabaseError::BackendRejected(m) => DatabaseError::BackendRejected(r(m)),
        DatabaseError::Disconnected(m) => DatabaseError::Disconnected(r(m)),
        DatabaseError::Busy(m) => DatabaseError::Busy(r(m)),
        DatabaseError::InvalidRequest(m) => DatabaseError::InvalidRequest(r(m)),
        DatabaseError::SqlInjectionGuard(m) => DatabaseError::SqlInjectionGuard(r(m)),
        DatabaseError::UnsupportedOperation(m) => DatabaseError::UnsupportedOperation(r(m)),
        DatabaseError::Backend(m) => DatabaseError::Backend(r(m)),
        DatabaseError::NoBackend { scheme } => DatabaseError::NoBackend {
            scheme: scheme.clone(),
        },
        DatabaseError::UnknownBackend(name) => DatabaseError::UnknownBackend(name.clone()),
        DatabaseError::AcquireTimeout { secs } => DatabaseError::AcquireTimeout { secs: *secs },
        DatabaseError::QueueFull => DatabaseError::QueueFull,
        DatabaseError::PoolClosed => DatabaseError::PoolClosed,
    }
}

/// 异步响应帧状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Queued,
    Pending,
    Completed,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorFrame {
    pub code: String,
    pub message: String,
}

/// 统一响应帧：始终包含 `request_id` / `status` / `result` / `error`。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResponseFrame {
    pub op: Option<String>,
    pub request_id: String,
    pub status: Status,
    pub result: Option<Value>,
    pub error: Option<ErrorFrame>,
}

impl ResponseFrame {
    #[must_use]
    pub fn queued(op: impl Into<String>, request_id: impl Into<String>) -> Self {
        Self {
            op: Some(op.into()),
            request_id: request_id.into(),
            status: Status::Queued,
            result: None,
            error: None,
        }
    }

    #[must_use]
    pub fn pending(request_id: impl Into<String>) -> Self {
        Self {
            op: None,
            request_id: request_id.into(),
            status: Status::Pending,
            result: None,
            error: None,
        }
    }

    #[must_use]
    pub fn completed(request_id: impl Into<String>, result: Value) -> Self {
        Self {
            op: None,
            request_id: request_id.into(),
            status: Status::Completed,
            result: Some(result),
            error: None,
        }
    }

    #[must_use]
    pub fn failed(request_id: impl Into<String>, err: &DatabaseError) -> Self {
        Self {
            op: None,
            request_id: request_id.into(),
            status: Status::Error,
            result: None,
            error: Some(ErrorFrame {
                code: err.code().to_string(),
                message: err.to_string(),
            }),
        }
    }

    #[must_use]
    pub fn to_vec(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_else(|_| b"{}".to_vec())
    }
}
