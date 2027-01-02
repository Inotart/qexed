//! MySQL 后端核心：独立 tokio runtime、连接池、参数化执行、事务、JSON KV、健康检查与重连。

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use mysql_async::{Conn, Params, Pool, Row, TxOpts, Value, prelude::Queryable};
use serde_json::{Value as JsonValue, json};
use tokio::runtime::{Builder, Runtime};

use crate::config::{CONFIG_NAME, MysqlConfig, SCHEMES, kv_table_ddl, validate_identifier};
use crate::error::{BackendError, ErrorCode};
use crate::protocol::{prepare_execute, prepare_query, row_to_json};

/// 与 `qexed_database` 的最小 SPI 契约标识（待主会话对齐后升级）。
pub const BACKEND_NAME: &str = "mysql";
pub const CONTRACT_VERSION: &str = "qexed_database.backend.v1";
pub const PLUGIN_ID: &str = "qexed.database.mysql";
/// 事务中允许的最大语句数。
const MAX_TRANSACTION_STATEMENTS: usize = 256;

struct PoolSlot {
    url: String,
    opts: mysql_async::Opts,
    max_connections: usize,
    acquire_timeout: Duration,
    pool: Option<Pool>,
    kv_ready: bool,
}

impl fmt::Debug for PoolSlot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PoolSlot")
            .field("url", &self.url)
            .field("max_connections", &self.max_connections)
            .field("acquire_timeout", &self.acquire_timeout)
            .field("connected", &self.pool.is_some())
            .field("kv_ready", &self.kv_ready)
            .finish()
    }
}

#[derive(Debug)]
pub struct MysqlBackend {
    runtime: Option<Runtime>,
    config: Mutex<MysqlConfig>,
    inner: tokio::sync::Mutex<PoolSlot>,
    enabled: AtomicBool,
}

impl Drop for MysqlBackend {
    fn drop(&mut self) {
        // 若在异步上下文中析构（例如异步测试），把 runtime 移到独立线程关闭，
        // 避免 tokio 的 "Cannot drop a runtime in a context where blocking is not allowed" panic。
        if let Some(runtime) = self.runtime.take()
            && tokio::runtime::Handle::try_current().is_ok()
        {
            let _ = std::thread::spawn(move || drop(runtime)).join();
        }
    }
}

impl Default for MysqlBackend {
    fn default() -> Self {
        Self::new(MysqlConfig::default())
    }
}

impl MysqlBackend {
    /// 创建后端并启动独立 tokio 多线程 runtime；此时不发起任何网络连接。
    #[must_use]
    pub fn new(config: MysqlConfig) -> Self {
        let runtime = Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("qexed-db-mysql")
            .enable_all()
            .build()
            .ok();
        let empty_slot = PoolSlot {
            url: String::new(),
            opts: mysql_async::Opts::default(),
            max_connections: config.max_connections,
            acquire_timeout: Duration::from_secs(config.acquire_timeout_secs.max(1)),
            pool: None,
            kv_ready: false,
        };
        Self {
            runtime,
            config: Mutex::new(config),
            inner: tokio::sync::Mutex::new(empty_slot),
            enabled: AtomicBool::new(true),
        }
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Release);
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Acquire)
    }

    /// 更新配置；URL 或连接池参数变化时让旧池在下次操作时自然重建。
    pub fn apply_config(&self, config: MysqlConfig) {
        *self.config.lock().unwrap_or_else(|e| e.into_inner()) = config;
    }

    pub fn config(&self) -> MysqlConfig {
        self.config.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// 同步 ABI 入口：所有 MySQL I/O 在独立 tokio runtime 后台执行，不占用宿主线程的事件循环。
    ///
    /// 若误在已有 tokio runtime 内同步调用，返回明确错误而非 panic（异步调用方请用 `call_async`）。
    #[must_use]
    pub fn call(&self, method: &str, req: &JsonValue) -> JsonValue {
        if tokio::runtime::Handle::try_current().is_ok() {
            return BackendError::new(
                ErrorCode::RuntimeReentrancy,
                "blocking mysql call invoked inside a tokio runtime; use call_async instead",
            )
            .to_json_value();
        }
        let Some(runtime) = self.runtime.as_ref() else {
            return BackendError::new(
                ErrorCode::ConnectionFailed,
                "mysql backend tokio runtime is unavailable",
            )
            .to_json_value();
        };
        runtime.block_on(self.call_async(method, req))
    }

    /// 异步 SPI 入口：供宿主异步集成与测试直接使用。
    pub async fn call_async(&self, method: &str, req: &JsonValue) -> JsonValue {
        let result = match method {
            "register_backend" => self.register_backend(req).await,
            "ping" => Ok(json!({ "ok": true, "pong": true })),
            "state" => Ok(self.state()),
            "connect" | "init" => self.connect(req).await,
            "disconnect" => self.disconnect().await,
            "health" | "ping_db" => self.health(req).await,
            "query" => self.query(req).await,
            "execute" => self.execute(req).await,
            "transaction" => self.transaction(req).await,
            "get_json" => self.get_json(req).await,
            "set_json" => self.set_json(req).await,
            _ => Err(BackendError::new(
                ErrorCode::UnknownMethod,
                format!("unknown mysql backend method `{method}`"),
            )),
        };
        result.unwrap_or_else(|err| err.to_json_value())
    }

    fn ensure_enabled(&self) -> Result<(), BackendError> {
        if self.is_enabled() {
            Ok(())
        } else {
            Err(BackendError::new(
                ErrorCode::Disabled,
                "mysql backend is disabled",
            ))
        }
    }

    async fn register_backend(&self, req: &JsonValue) -> Result<JsonValue, BackendError> {
        if let Some(name) = req.get("name").and_then(JsonValue::as_str)
            && name != BACKEND_NAME
        {
            return Err(BackendError::new(
                ErrorCode::UnsupportedBackend,
                format!("unsupported backend name `{name}`"),
            ));
        }
        Ok(crate::v1::descriptor_json())
    }

    fn state(&self) -> JsonValue {
        let cfg = self.config();
        let url = cfg.redacted_url();
        json!({
            "ok": true,
            "id": PLUGIN_ID,
            "name": BACKEND_NAME,
            "schemes": SCHEMES,
            "contract": CONTRACT_VERSION,
            "enabled": self.is_enabled(),
            "url": url,
            "configured": !cfg.url.trim().is_empty(),
            "max_connections": cfg.max_connections,
            "acquire_timeout_secs": cfg.acquire_timeout_secs,
            "kv_table": cfg.kv_table,
            "config_name": CONFIG_NAME,
        })
    }

    fn effective_config(&self, req: &JsonValue) -> Result<MysqlConfig, BackendError> {
        let mut cfg = self.config();
        if let Some(url) = req.get("url").and_then(JsonValue::as_str) {
            cfg.url = url.to_string();
        }
        if let Some(max) = req.get("max_connections").and_then(JsonValue::as_u64) {
            cfg.max_connections = usize::try_from(max).unwrap_or(usize::MAX);
        }
        if let Some(timeout) = req.get("acquire_timeout_secs").and_then(JsonValue::as_u64) {
            cfg.acquire_timeout_secs = timeout;
        }
        if let Some(table) = req.get("kv_table").and_then(JsonValue::as_str) {
            validate_identifier(table)?;
            cfg.kv_table = table.to_string();
        }
        Ok(cfg)
    }

    /// 确保连接池与当前配置一致；只建池，不主动连接（懒连接）。
    async fn ensure_pool_locked(
        &self,
        slot: &mut PoolSlot,
        cfg: &MysqlConfig,
    ) -> Result<(), BackendError> {
        let (redacted, opts) = cfg.normalized_url()?;
        let timeout = Duration::from_secs(cfg.acquire_timeout_secs.max(1));
        if slot.pool.is_some() && slot.opts == opts {
            slot.acquire_timeout = timeout;
            return Ok(());
        }
        if let Some(old) = slot.pool.take() {
            let _ = old.disconnect().await;
        }
        slot.opts = opts.clone();
        slot.url = redacted;
        slot.max_connections = cfg.max_connections.max(1);
        slot.acquire_timeout = timeout;
        slot.kv_ready = false;
        slot.pool = Some(Pool::new(opts));
        Ok(())
    }

    async fn invalidate_pool(slot: &mut PoolSlot) {
        if let Some(pool) = slot.pool.take() {
            let _ = pool.disconnect().await;
        }
        slot.kv_ready = false;
    }

    async fn acquire_conn(slot: &mut PoolSlot) -> Result<Conn, BackendError> {
        let pool = slot.pool.as_ref().ok_or_else(|| {
            BackendError::new(ErrorCode::NotConfigured, "mysql pool is not initialized")
        })?;
        match tokio::time::timeout(slot.acquire_timeout, pool.get_conn()).await {
            Err(_) => Err(BackendError::new(
                ErrorCode::AcquireTimeout,
                "timed out acquiring mysql connection from pool",
            )),
            Ok(Err(err)) => {
                let mapped = map_conn_error(err, ErrorCode::ConnectionFailed);
                Self::invalidate_pool(slot).await;
                Err(mapped)
            }
            Ok(Ok(conn)) => Ok(conn),
        }
    }

    async fn ensure_kv_table_locked(
        &self,
        slot: &mut PoolSlot,
        table: &str,
    ) -> Result<(), BackendError> {
        if slot.kv_ready {
            return Ok(());
        }
        let ddl = kv_table_ddl(table);
        let timeout = slot.acquire_timeout;
        let outcome = tokio::time::timeout(timeout, async {
            let mut conn = Self::acquire_conn(slot).await?;
            conn.exec_drop(ddl, Params::Empty)
                .await
                .map_err(BackendError::from)
        })
        .await;
        match outcome {
            Err(_) => Err(BackendError::new(
                ErrorCode::AcquireTimeout,
                "timed out creating qexed_kv table",
            )),
            Ok(Err(err)) => {
                if is_disconnect(&err) {
                    Self::invalidate_pool(slot).await;
                }
                Err(err)
            }
            Ok(Ok(())) => {
                slot.kv_ready = true;
                Ok(())
            }
        }
    }

    async fn connect(&self, req: &JsonValue) -> Result<JsonValue, BackendError> {
        self.ensure_enabled()?;
        let cfg = self.effective_config(req)?;
        {
            let mut slot = self.inner.lock().await;
            self.ensure_pool_locked(&mut slot, &cfg).await?;
        }
        // 主动执行一次 ping，确认 MySQL 服务可达；失败返回清晰错误，不 panic。
        let health = self.health(req).await?;
        Ok(json!({
            "ok": true,
            "connected": true,
            "url": health["url"],
            "max_connections": cfg.max_connections.max(1),
            "acquire_timeout_secs": cfg.acquire_timeout_secs.max(1),
            "kv_table": cfg.kv_table,
        }))
    }

    async fn disconnect(&self) -> Result<JsonValue, BackendError> {
        let mut slot = self.inner.lock().await;
        Self::invalidate_pool(&mut slot).await;
        Ok(json!({ "ok": true, "connected": false }))
    }

    async fn health(&self, req: &JsonValue) -> Result<JsonValue, BackendError> {
        self.ensure_enabled()?;
        let cfg = self.effective_config(req)?;
        let (redacted, _) = cfg.normalized_url()?;
        let mut slot = self.inner.lock().await;
        self.ensure_pool_locked(&mut slot, &cfg).await?;
        let timeout = slot.acquire_timeout;
        let outcome = tokio::time::timeout(timeout, async {
            let mut conn = Self::acquire_conn(&mut slot).await?;
            conn.ping().await.map_err(map_query_error)
        })
        .await;
        match outcome {
            Err(_) => {
                Self::invalidate_pool(&mut slot).await;
                Err(BackendError::new(
                    ErrorCode::AcquireTimeout,
                    "mysql health check timed out",
                ))
            }
            Ok(Err(err)) => {
                if is_disconnect(&err) {
                    Self::invalidate_pool(&mut slot).await;
                }
                Err(err)
            }
            Ok(Ok(())) => Ok(json!({
                "ok": true,
                "healthy": true,
                "url": redacted,
                "pool": {
                    "max_connections": slot.max_connections,
                    "acquire_timeout_secs": slot.acquire_timeout.as_secs(),
                },
            })),
        }
    }

    async fn query(&self, req: &JsonValue) -> Result<JsonValue, BackendError> {
        self.ensure_enabled()?;
        let cfg = self.effective_config(req)?;
        let sql = req
            .get("sql")
            .and_then(JsonValue::as_str)
            .ok_or_else(|| BackendError::new(ErrorCode::InvalidRequest, "missing `sql` string"))?;
        let prepared = prepare_query(sql, req.get("params"))?;
        let max_rows = req
            .get("max_rows")
            .and_then(JsonValue::as_u64)
            .map_or(cfg.max_rows, |n| {
                usize::try_from(n).unwrap_or(usize::MAX).min(cfg.max_rows)
            });

        let mut slot = self.inner.lock().await;
        self.ensure_pool_locked(&mut slot, &cfg).await?;
        let timeout = slot.acquire_timeout;
        let outcome = tokio::time::timeout(timeout, async {
            let mut conn = Self::acquire_conn(&mut slot).await?;
            let qr = conn.exec_iter(prepared.sql, prepared.params).await?;
            let columns: Vec<String> = qr
                .columns_ref()
                .iter()
                .map(|c| c.name_str().into_owned())
                .collect();
            let rows: Vec<Row> = qr.collect_and_drop().await?;
            Ok::<_, BackendError>((columns, rows))
        })
        .await;
        let (columns, rows) = match outcome {
            Err(_) => {
                Self::invalidate_pool(&mut slot).await;
                return Err(BackendError::new(
                    ErrorCode::AcquireTimeout,
                    "mysql query timed out",
                ));
            }
            Ok(Err(err)) => {
                if is_disconnect(&err) {
                    Self::invalidate_pool(&mut slot).await;
                }
                return Err(err);
            }
            Ok(Ok(data)) => data,
        };
        let total = rows.len();
        let json_rows: Vec<JsonValue> = rows
            .iter()
            .take(max_rows)
            .map(|row| JsonValue::Object(row_to_json(row)))
            .collect();
        Ok(json!({
            "ok": true,
            "columns": columns,
            "rows": json_rows,
            "row_count": json_rows.len(),
            "truncated": total > json_rows.len(),
        }))
    }

    async fn execute(&self, req: &JsonValue) -> Result<JsonValue, BackendError> {
        self.ensure_enabled()?;
        let cfg = self.effective_config(req)?;
        let sql = req
            .get("sql")
            .and_then(JsonValue::as_str)
            .ok_or_else(|| BackendError::new(ErrorCode::InvalidRequest, "missing `sql` string"))?;
        let prepared = prepare_execute(sql, req.get("params"))?;
        let mut slot = self.inner.lock().await;
        self.ensure_pool_locked(&mut slot, &cfg).await?;
        let timeout = slot.acquire_timeout;
        let outcome = tokio::time::timeout(timeout, async {
            let mut conn = Self::acquire_conn(&mut slot).await?;
            let qr = conn.exec_iter(prepared.sql, prepared.params).await?;
            let affected_rows = qr.affected_rows();
            let last_insert_id = qr.last_insert_id();
            qr.drop_result().await?;
            Ok::<_, BackendError>((affected_rows, last_insert_id))
        })
        .await;
        match outcome {
            Err(_) => {
                Self::invalidate_pool(&mut slot).await;
                Err(BackendError::new(
                    ErrorCode::AcquireTimeout,
                    "mysql execute timed out",
                ))
            }
            Ok(Err(err)) => {
                if is_disconnect(&err) {
                    Self::invalidate_pool(&mut slot).await;
                }
                Err(err)
            }
            Ok(Ok((affected_rows, last_insert_id))) => Ok(json!({
                "ok": true,
                "affected_rows": affected_rows,
                "last_insert_id": last_insert_id,
            })),
        }
    }

    async fn transaction(&self, req: &JsonValue) -> Result<JsonValue, BackendError> {
        self.ensure_enabled()?;
        let cfg = self.effective_config(req)?;
        let statements = req
            .get("statements")
            .and_then(JsonValue::as_array)
            .ok_or_else(|| {
                BackendError::new(ErrorCode::InvalidRequest, "missing `statements` array")
            })?;
        if statements.is_empty() || statements.len() > MAX_TRANSACTION_STATEMENTS {
            return Err(BackendError::new(
                ErrorCode::InvalidRequest,
                format!("`statements` must contain 1..={MAX_TRANSACTION_STATEMENTS} items"),
            ));
        }
        // 先完成所有语句的静态校验，避免在事务开启后才发现参数/SQL 非法。
        let mut prepared = Vec::with_capacity(statements.len());
        for (idx, stmt) in statements.iter().enumerate() {
            let sql = stmt
                .get("sql")
                .and_then(JsonValue::as_str)
                .ok_or_else(|| {
                    BackendError::new(
                        ErrorCode::InvalidRequest,
                        format!("statement[{idx}] missing `sql` string"),
                    )
                })?;
            prepared.push(prepare_execute(sql, stmt.get("params"))?);
        }

        let mut slot = self.inner.lock().await;
        self.ensure_pool_locked(&mut slot, &cfg).await?;
        let timeout = slot.acquire_timeout;
        let outcome = tokio::time::timeout(timeout, async {
            let mut tx = slot
                .pool
                .as_ref()
                .ok_or_else(|| {
                    BackendError::new(ErrorCode::NotConfigured, "mysql pool is not initialized")
                })?
                .start_transaction(TxOpts::default())
                .await
                .map_err(|err| map_conn_error(err, ErrorCode::ConnectionFailed))?;
            let mut results = Vec::with_capacity(prepared.len());
            for stmt in &prepared {
                let mut qr = tx.exec_iter(stmt.sql.clone(), stmt.params.clone()).await?;
                let columns: Vec<String> = qr
                    .columns_ref()
                    .iter()
                    .map(|c| c.name_str().into_owned())
                    .collect();
                let rows: Vec<Row> = qr.collect().await?;
                let affected_rows = qr.affected_rows();
                let last_insert_id = qr.last_insert_id();
                qr.drop_result().await?;
                results.push(json!({
                    "columns": columns,
                    "rows": rows.iter().map(|row| JsonValue::Object(row_to_json(row))).collect::<Vec<_>>(),
                    "affected_rows": affected_rows,
                    "last_insert_id": last_insert_id,
                }));
            }
            tx.commit().await.map_err(BackendError::from)?;
            Ok::<_, BackendError>(results)
        })
        .await;
        match outcome {
            Err(_) => {
                Self::invalidate_pool(&mut slot).await;
                Err(BackendError::new(
                    ErrorCode::AcquireTimeout,
                    "mysql transaction timed out (rolled back)",
                ))
            }
            Ok(Err(err)) => {
                if is_disconnect(&err) {
                    Self::invalidate_pool(&mut slot).await;
                }
                Err(err)
            }
            Ok(Ok(results)) => Ok(json!({
                "ok": true,
                "committed": true,
                "results": results,
            })),
        }
    }

    async fn get_json(&self, req: &JsonValue) -> Result<JsonValue, BackendError> {
        self.ensure_enabled()?;
        let cfg = self.effective_config(req)?;
        let namespace = require_str(req, "namespace")?;
        let key = require_str(req, "key")?;
        validate_identifier(&cfg.kv_table)?;
        let table = &cfg.kv_table;
        let sql = format!(
            "SELECT `value` FROM `{table}` WHERE namespace = ? AND `key` = ? LIMIT 1"
        );
        let params = Params::Positional(vec![
            Value::Bytes(namespace.as_bytes().to_vec()),
            Value::Bytes(key.as_bytes().to_vec()),
        ]);
        let mut slot = self.inner.lock().await;
        self.ensure_pool_locked(&mut slot, &cfg).await?;
        self.ensure_kv_table_locked(&mut slot, table).await?;
        let timeout = slot.acquire_timeout;
        let outcome = tokio::time::timeout(timeout, async {
            let mut conn = Self::acquire_conn(&mut slot).await?;
            conn.exec_first::<String, _, _>(sql, params)
                .await
                .map_err(BackendError::from)
        })
        .await;
        let raw = match outcome {
            Err(_) => {
                Self::invalidate_pool(&mut slot).await;
                return Err(BackendError::new(
                    ErrorCode::AcquireTimeout,
                    "mysql get_json timed out",
                ));
            }
            Ok(Err(err)) => {
                if is_disconnect(&err) {
                    Self::invalidate_pool(&mut slot).await;
                }
                return Err(err);
            }
            Ok(Ok(raw)) => raw,
        };
        Ok(match raw {
            Some(text) => {
                let value = serde_json::from_str::<JsonValue>(&text)
                    .unwrap_or(JsonValue::String(text));
                json!({
                    "ok": true,
                    "found": true,
                    "namespace": namespace,
                    "key": key,
                    "value": value,
                })
            }
            None => json!({
                "ok": true,
                "found": false,
                "namespace": namespace,
                "key": key,
                "value": null,
            }),
        })
    }

    async fn set_json(&self, req: &JsonValue) -> Result<JsonValue, BackendError> {
        self.ensure_enabled()?;
        let cfg = self.effective_config(req)?;
        let namespace = require_str(req, "namespace")?;
        let key = require_str(req, "key")?;
        let value = req
            .get("value")
            .ok_or_else(|| BackendError::new(ErrorCode::InvalidRequest, "missing `value`"))?;
        let serialized = serde_json::to_string(value)?;
        validate_identifier(&cfg.kv_table)?;
        let table = &cfg.kv_table;
        let sql = format!(
            "INSERT INTO `{table}` (namespace, `key`, value) VALUES (?, ?, ?) \
             ON DUPLICATE KEY UPDATE value = ?"
        );
        let ns = Value::Bytes(namespace.as_bytes().to_vec());
        let k = Value::Bytes(key.as_bytes().to_vec());
        let v = Value::Bytes(serialized.as_bytes().to_vec());
        let params = Params::Positional(vec![ns, k, v.clone(), v]);
        let mut slot = self.inner.lock().await;
        self.ensure_pool_locked(&mut slot, &cfg).await?;
        self.ensure_kv_table_locked(&mut slot, table).await?;
        let timeout = slot.acquire_timeout;
        let outcome = tokio::time::timeout(timeout, async {
            let mut conn = Self::acquire_conn(&mut slot).await?;
            let qr = conn.exec_iter(sql, params).await?;
            let affected_rows = qr.affected_rows();
            qr.drop_result().await?;
            Ok::<_, BackendError>(affected_rows)
        })
        .await;
        match outcome {
            Err(_) => {
                Self::invalidate_pool(&mut slot).await;
                Err(BackendError::new(
                    ErrorCode::AcquireTimeout,
                    "mysql set_json timed out",
                ))
            }
            Ok(Err(err)) => {
                if is_disconnect(&err) {
                    Self::invalidate_pool(&mut slot).await;
                }
                Err(err)
            }
            Ok(Ok(affected_rows)) => Ok(json!({
                "ok": true,
                "namespace": namespace,
                "key": key,
                "affected_rows": affected_rows,
            })),
        }
    }
}

fn require_str(req: &JsonValue, field: &str) -> Result<String, BackendError> {
    req.get(field)
        .and_then(JsonValue::as_str)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .ok_or_else(|| {
            BackendError::new(
                ErrorCode::InvalidRequest,
                format!("missing non-empty `{field}` string"),
            )
        })
}

fn map_conn_error(err: mysql_async::Error, code: ErrorCode) -> BackendError {
    BackendError::new(code, err.to_string())
}

/// 可重试的致命错误（断连/IO/驱动）归一化为 `CONNECTION_FAILED`，
/// 业务 SQL 错误（如语法/约束冲突）保留为 `QUERY_FAILED`。
fn map_query_error(err: mysql_async::Error) -> BackendError {
    let code = if err.is_fatal() {
        ErrorCode::ConnectionFailed
    } else {
        ErrorCode::QueryFailed
    };
    BackendError::new(code, err.to_string())
}

fn is_disconnect(err: &BackendError) -> bool {
    err.code == ErrorCode::ConnectionFailed || err.code == ErrorCode::AcquireTimeout
}
