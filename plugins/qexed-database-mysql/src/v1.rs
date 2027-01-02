//! `qexed_database` 扩展后端 C ABI v1（`DatabaseBackendV1`）实现。
//!
//! 与 `plugins/qexed-database/src/abi.rs` 的布局与操作契约逐字段一致，
//! 本模块不直接依赖 `qexed_database` rlib，避免把宿主 `#[no_mangle]` 符号链入本动态库。
//!
//! 操作：`describe` / `connect` / `health` / `query` / `execute` /
//! `begin` / `commit` / `rollback` / `close`，输入输出均为 UTF-8 JSON，
//! 遵循 `qexed_native_abi` 两段式缓冲约定。

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use mysql_async::{Conn, prelude::Queryable};
use qexed_native_abi::{NATIVE_ERR, NATIVE_BUFFER_TOO_SMALL, str_from_raw, write_output};
use serde_json::{Value as JsonValue, json};

use crate::backend::BACKEND_NAME;
use crate::config::{MysqlConfig, SCHEMES, normalize_url};
use crate::error::{BackendError, ErrorCode};
use crate::protocol::{prepare_execute, prepare_query, row_to_json};

/// 必须与 `qexed_database::spi::BACKEND_ABI_VERSION` 一致。
pub const BACKEND_ABI_VERSION: u32 = 1;

pub type DatabaseBackendCallFn = unsafe extern "C" fn(
    op_ptr: *const u8,
    op_len: usize,
    req_ptr: *const u8,
    req_len: usize,
    out_ptr: *mut u8,
    out_cap: usize,
) -> i64;

/// 与 `qexed_database::abi::DatabaseBackendV1` 布局一致。
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct DatabaseBackendV1 {
    pub abi_version: u32,
    pub struct_size: u32,
    pub call: Option<DatabaseBackendCallFn>,
}

/// 静态后端函数表；宿主可读取该符号并把指针传给 `qexed_database_register_backend_v1`。
#[unsafe(no_mangle)]
pub static QEXED_DATABASE_MYSQL_BACKEND_V1: DatabaseBackendV1 = DatabaseBackendV1 {
    abi_version: BACKEND_ABI_VERSION,
    struct_size: std::mem::size_of::<DatabaseBackendV1>() as u32,
    call: Some(qexed_database_mysql_backend_v1_call),
};

/// 以值形式返回后端函数表，便于跨动态库边界读取。
#[unsafe(no_mangle)]
pub extern "C" fn qexed_database_mysql_backend_v1() -> DatabaseBackendV1 {
    QEXED_DATABASE_MYSQL_BACKEND_V1
}

/// 供 Rust 侧宿主/测试直接使用的后端函数表。
#[must_use]
pub fn backend_v1_table() -> DatabaseBackendV1 {
    QEXED_DATABASE_MYSQL_BACKEND_V1
}

/// 后端描述符（与 `qexed_database::spi::BackendDescriptor` 字段一致）。
#[must_use]
pub fn descriptor_json() -> JsonValue {
    json!({
        "name": BACKEND_NAME,
        "version": env!("CARGO_PKG_VERSION"),
        "schemes": SCHEMES,
        "persistent": true,
        "supports_transactions": true,
        "supports_parameterized_sql": true,
    })
}

struct V1State {
    runtime: Option<Arc<tokio::runtime::Runtime>>,
    next_id: u64,
    connections: HashMap<u64, Conn>,
}

impl V1State {
    fn new() -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("qexed-db-mysql-v1")
            .enable_all()
            .build()
            .ok()
            .map(Arc::new);
        Self {
            runtime,
            next_id: 1,
            connections: HashMap::new(),
        }
    }
}

impl Drop for V1State {
    fn drop(&mut self) {
        if let Some(runtime) = self.runtime.take()
            && tokio::runtime::Handle::try_current().is_ok()
        {
            let _ = std::thread::spawn(move || drop(runtime)).join();
        }
    }
}

fn state() -> &'static Mutex<V1State> {
    static STATE: OnceLock<Mutex<V1State>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(V1State::new()))
}

/// 两段式探测与正式写入共享同一次执行结果，避免重复执行 query/execute/begin 等操作。
/// 独立于 `state()` 锁，避免 `compute_v1` 内部再次获取连接状态时自死锁。
type CacheEntry = (Vec<u8>, Vec<u8>, Vec<u8>);

fn call_cache() -> &'static Mutex<Option<CacheEntry>> {
    static CACHE: OnceLock<Mutex<Option<CacheEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn abi_error(code: &str, message: impl Into<String>) -> JsonValue {
    let message = crate::error::BackendError::new(ErrorCode::QueryFailed, message.into()).message;
    json!({ "error": { "code": code, "message": message } })
}

fn abi_error_from(err: &BackendError) -> JsonValue {
    let code = match err.code {
        ErrorCode::ConnectionFailed
        | ErrorCode::AcquireTimeout
        | ErrorCode::HealthCheckFailed
        | ErrorCode::NotConfigured => "disconnected",
        _ => "backend_error",
    };
    abi_error(code, err.message.clone())
}

fn conn_id(req: &JsonValue) -> Result<u64, JsonValue> {
    req.get("connection_id")
        .and_then(JsonValue::as_u64)
        .ok_or_else(|| abi_error("backend_error", "missing `connection_id`"))
}

fn require_op_param(url: &str, max_connections: usize) -> Result<mysql_async::Opts, JsonValue> {
    let cfg = MysqlConfig {
        url: url.to_string(),
        max_connections,
        ..MysqlConfig::default()
    };
    normalize_url(&cfg.url, cfg.max_connections)
        .map(|(_, opts)| opts)
        .map_err(|err| abi_error_from(&err))
}

fn op_describe() -> JsonValue {
    descriptor_json()
}

fn op_connect(req: &JsonValue) -> JsonValue {
    let Some(url) = req.get("url").and_then(JsonValue::as_str) else {
        return abi_error("backend_error", "missing `url` string");
    };
    let max = req
        .get("max_connections")
        .and_then(JsonValue::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(MysqlConfig::default().max_connections);
    let opts = match require_op_param(url, max) {
        Ok(opts) => opts,
        Err(err) => return err,
    };
    let runtime = state()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .runtime
        .clone();
    let Some(runtime) = runtime else {
        return abi_error("disconnected", "mysql backend runtime unavailable");
    };
    // 主动建立物理连接；MySQL 不可达时返回清晰 disconnected 错误，绝不伪造连接对象。
    match runtime.block_on(Conn::new(opts)) {
        Ok(conn) => {
            let mut guard = state().lock().unwrap_or_else(|e| e.into_inner());
            let id = guard.next_id;
            guard.next_id = guard.next_id.wrapping_add(1).max(1);
            guard.connections.insert(id, conn);
            json!({ "connection_id": id })
        }
        Err(err) => abi_error("disconnected", BackendError::from(err).message),
    }
}

async fn run_on_conn(conn: &mut Conn, op: &str, req: &JsonValue) -> Result<JsonValue, JsonValue> {
    match op {
        "health" => match conn.ping().await {
            Ok(()) => Ok(json!({ "ok": true })),
            Err(err) => Err(abi_error("disconnected", BackendError::from(err).message)),
        },
        "query" => {
            let sql = req
                .get("sql")
                .and_then(JsonValue::as_str)
                .ok_or_else(|| abi_error("backend_error", "missing `sql` string"))?;
            let (sql, params) = prepare_query(sql, req.get("params"))
                .map(|p| (p.sql, p.params))
                .map_err(|err| abi_error_from(&err))?;
            let qr = conn
                .exec_iter(sql, params)
                .await
                .map_err(|err| abi_error_from(&BackendError::from(err)))?;
            let columns: Vec<String> = qr
                .columns_ref()
                .iter()
                .map(|c| c.name_str().into_owned())
                .collect();
            let rows = qr
                .collect_and_drop::<mysql_async::Row>()
                .await
                .map_err(|err| abi_error_from(&BackendError::from(err)))?
                .iter()
                .map(|row| {
                    let obj = row_to_json(row);
                    JsonValue::Array(
                        columns
                            .iter()
                            .map(|name| obj.get(name).cloned().unwrap_or(JsonValue::Null))
                            .collect(),
                    )
                })
                .collect::<Vec<_>>();
            Ok(json!({ "columns": columns, "rows": rows }))
        }
        "execute" => {
            let sql = req
                .get("sql")
                .and_then(JsonValue::as_str)
                .ok_or_else(|| abi_error("backend_error", "missing `sql` string"))?;
            let (sql, params) = prepare_execute(sql, req.get("params"))
                .map(|p| (p.sql, p.params))
                .map_err(|err| abi_error_from(&err))?;
            let qr = conn
                .exec_iter(sql, params)
                .await
                .map_err(|err| abi_error_from(&BackendError::from(err)))?;
            let affected = qr.affected_rows();
            let last_insert_id = qr.last_insert_id().map(|id| id.to_string());
            qr.drop_result()
                .await
                .map_err(|err| abi_error_from(&BackendError::from(err)))?;
            Ok(json!({
                "affected": affected,
                "last_insert_id": last_insert_id,
            }))
        }
        "begin" | "commit" | "rollback" => {
            let sql = match op {
                "begin" => "START TRANSACTION",
                "commit" => "COMMIT",
                _ => "ROLLBACK",
            };
            match conn.query_drop(sql).await {
                Ok(()) => Ok(json!({ "ok": true })),
                Err(err) => {
                    let mapped = BackendError::from(err);
                    let code = if mapped.code == ErrorCode::ConnectionFailed {
                        "disconnected"
                    } else {
                        "backend_error"
                    };
                    Err(abi_error(code, mapped.message))
                }
            }
        }
        _ => Err(abi_error(
            "backend_error",
            format!("unknown backend op `{op}`"),
        )),
    }
}

fn op_with_connection(op: &str, req: &JsonValue) -> JsonValue {
    let id = match conn_id(req) {
        Ok(id) => id,
        Err(err) => return err,
    };
    let mut guard = state().lock().unwrap_or_else(|e| e.into_inner());
    let Some(runtime) = guard.runtime.clone() else {
        return abi_error("disconnected", "mysql backend runtime unavailable");
    };
    let result = match guard.connections.get_mut(&id) {
        Some(conn) => runtime.block_on(run_on_conn(conn, op, req)),
        None => Err(abi_error("disconnected", format!("unknown mysql connection {id}"))),
    };
    match result {
        Ok(value) => value,
        Err(err) => {
            // 致命断连时移除坏连接，让上层连接池重新 connect。
            if err.get("error").and_then(|e| e["code"].as_str()) == Some("disconnected") {
                guard.connections.remove(&id);
            }
            err
        }
    }
}

fn compute_v1(op: &str, req: &JsonValue) -> JsonValue {
    match op {
        "describe" => op_describe(),
        "connect" => op_connect(req),
        "health" | "query" | "execute" | "begin" | "commit" | "rollback" => {
            op_with_connection(op, req)
        }
        "close" => {
            let id = match conn_id(req) {
                Ok(id) => id,
                Err(err) => return err,
            };
            let mut guard = state().lock().unwrap_or_else(|e| e.into_inner());
            if guard.connections.remove(&id).is_some() {
                json!({ "ok": true })
            } else {
                abi_error("disconnected", format!("unknown mysql connection {id}"))
            }
        }
        _ => abi_error("backend_error", format!("unknown backend op `{op}`")),
    }
}

/// C ABI v1 入口：两段式缓冲与结果缓存。
///
/// # Safety
/// 指针必须指向 `len` 个有效可读字节（`len == 0` 时可空）；
/// `out_cap > 0` 时 `out_ptr` 必须指向至少 `out_cap` 个可写字节。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_database_mysql_backend_v1_call(
    op_ptr: *const u8,
    op_len: usize,
    req_ptr: *const u8,
    req_len: usize,
    out_ptr: *mut u8,
    out_cap: usize,
) -> i64 {
    let Some(op) = (unsafe { str_from_raw(op_ptr, op_len) }) else {
        return NATIVE_ERR;
    };
    let Some(req_bytes) = (unsafe { str_from_raw(req_ptr, req_len) }) else {
        return NATIVE_ERR;
    };
    let req: JsonValue = if req_bytes.trim().is_empty() {
        json!({})
    } else {
        match serde_json::from_str(req_bytes) {
            Ok(value) => value,
            Err(err) => {
                let bytes = abi_error("backend_error", format!("invalid JSON request: {err}"))
                    .to_string()
                    .into_bytes();
                return unsafe { write_output(&bytes, out_ptr, out_cap) };
            }
        }
    };
    let mut guard = call_cache().lock().unwrap_or_else(|e| e.into_inner());
    let response = if guard
        .as_ref()
        .is_some_and(|(c_op, c_req, _)| c_op == op.as_bytes() && c_req == req_bytes.as_bytes())
    {
        guard.as_ref().map_or_else(Vec::new, |(_, _, b)| b.clone())
    } else {
        let bytes = compute_v1(op, &req).to_string().into_bytes();
        *guard = Some((
            op.as_bytes().to_vec(),
            req_bytes.as_bytes().to_vec(),
            bytes.clone(),
        ));
        bytes
    };
    drop(guard);
    let written = unsafe { write_output(&response, out_ptr, out_cap) };
    if written != NATIVE_BUFFER_TOO_SMALL && !out_ptr.is_null() {
        *call_cache().lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    written
}
