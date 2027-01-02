//! 扩展后端 C ABI v1（`DatabaseBackendV1`）。
//!
//! `qexed_database_mysql` 等独立动态库可实现本 ABI，在加载后调用
//! `qexed_database_register_backend_v1(&DatabaseBackendV1)` 注册驱动。
//! 所有跨边界数据均为 UTF-8 JSON，输出遵循 `qexed_native_abi` 的两段式缓冲约定：
//! `(null, 0)` 探测长度 / 实际写入返回字节数 / `-1` 错误 / `-2` 缓冲不足。
//!
//! 操作（op）清单：
//! - `describe`: 请求 `{}` → [`BackendDescriptor`] JSON
//! - `connect`:  请求 `{"url": "..."}` → `{"connection_id": 1}`
//! - `health`:   请求 `{"connection_id": 1}` → `{"ok": true}`
//! - `query`:    请求 `{"connection_id": 1, "sql": "...", "params": [...]}` → `{"columns": [], "rows": []}`
//! - `execute`:  请求 `{"connection_id": 1, "sql": "...", "params": [...]}` → `{"affected": 0}`
//! - `begin` / `commit` / `rollback` / `close`: 请求 `{"connection_id": 1}` → `{"ok": true}`
//! - 任意操作失败可返回 `{"error": {"code": "disconnected|busy|backend_error", "message": "..."}}`
//!   （消息务必由后端脱敏，本插件也会再做一次脱敏）。

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use qexed_native_abi::call_output_two_phase;
use serde_json::{Value, json};

use crate::error::DatabaseError;
use crate::spi::{
    BACKEND_ABI_VERSION, BackendDescriptor, BackendRegistry, DatabaseBackend, DatabaseConnection,
    ExecuteResult, QueryResult,
};

pub const BACKEND_OP_DESCRIBE: &str = "describe";
pub const BACKEND_OP_CONNECT: &str = "connect";
pub const BACKEND_OP_HEALTH: &str = "health";
pub const BACKEND_OP_QUERY: &str = "query";
pub const BACKEND_OP_EXECUTE: &str = "execute";
pub const BACKEND_OP_BEGIN: &str = "begin";
pub const BACKEND_OP_COMMIT: &str = "commit";
pub const BACKEND_OP_ROLLBACK: &str = "rollback";
pub const BACKEND_OP_CLOSE: &str = "close";

/// 扩展后端统一入口：`i64 call(op, req, out_ptr, out_cap)`。
pub type DatabaseBackendCallFn = unsafe extern "C" fn(
    op_ptr: *const u8,
    op_len: usize,
    req_ptr: *const u8,
    req_len: usize,
    out_ptr: *mut u8,
    out_cap: usize,
) -> i64;

/// 扩展后端 v1 函数表（由扩展动态库导出静态实例，或经注册表传入）。
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct DatabaseBackendV1 {
    /// 必须等于 [`BACKEND_ABI_VERSION`]。
    pub abi_version: u32,
    /// `sizeof(DatabaseBackendV1)`，用于 ABI 演进检查。
    pub struct_size: u32,
    /// JSON 操作入口；不可为 `None`。
    pub call: Option<DatabaseBackendCallFn>,
}

impl DatabaseBackendV1 {
    /// 校验函数表布局与入口有效性。
    pub fn validate(&self) -> Result<(), DatabaseError> {
        if self.abi_version != BACKEND_ABI_VERSION
            || usize::try_from(self.struct_size).unwrap_or(0)
                < std::mem::size_of::<DatabaseBackendV1>()
        {
            return Err(DatabaseError::BackendRejected(format!(
                "unsupported backend ABI version {} (expected {BACKEND_ABI_VERSION})",
                self.abi_version
            )));
        }
        if self.call.is_none() {
            return Err(DatabaseError::BackendRejected(
                "backend call entry is null".to_string(),
            ));
        }
        Ok(())
    }

    /// 按两段式协议调用 `op`。
    fn invoke(&self, op: &str, req: &Value) -> Result<Value, DatabaseError> {
        self.validate()?;
        let call = self.call.ok_or_else(|| {
            DatabaseError::BackendRejected("backend call entry is null".to_string())
        })?;
        let req_bytes = serde_json::to_vec(req).unwrap_or_else(|_| b"{}".to_vec());
        let result = unsafe {
            call_output_two_phase(|out_ptr, out_cap| {
                call(
                    op.as_ptr(),
                    op.len(),
                    req_bytes.as_ptr(),
                    req_bytes.len(),
                    out_ptr,
                    out_cap,
                )
            })
        };
        let bytes = result.map_err(|code| {
            if code == -2 {
                DatabaseError::Backend("backend output exceeded 4 MiB".to_string())
            } else {
                DatabaseError::Disconnected(format!("backend `{op}` failed with code {code}"))
            }
        })?;
        let value: Value = serde_json::from_slice(&bytes).map_err(|err| {
            DatabaseError::Backend(format!("backend `{op}` returned invalid JSON: {err}"))
        })?;
        if let Some(error) = value.get("error") {
            return Err(decode_error(error));
        }
        Ok(value)
    }
}

fn decode_error(error: &Value) -> DatabaseError {
    let code = error.get("code").and_then(Value::as_str).unwrap_or("backend_error");
    let message = error
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("backend returned an error");
    match code {
        "disconnected" => DatabaseError::Disconnected(message.to_string()),
        "busy" => DatabaseError::Busy(message.to_string()),
        _ => DatabaseError::Backend(message.to_string()),
    }
}

fn require_ok(value: Value) -> Result<(), DatabaseError> {
    if value.get("ok").and_then(Value::as_bool) == Some(true) {
        Ok(())
    } else {
        Err(DatabaseError::Backend(
            "backend did not confirm operation".to_string(),
        ))
    }
}

/// 将外部 C ABI 后端包装为 Rust [`DatabaseBackend`]。
pub struct ForeignBackend {
    table: DatabaseBackendV1,
    descriptor: BackendDescriptor,
}

impl std::fmt::Debug for ForeignBackend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ForeignBackend")
            .field("descriptor", &self.descriptor)
            .finish()
    }
}

impl DatabaseBackend for ForeignBackend {
    fn descriptor(&self) -> BackendDescriptor {
        self.descriptor.clone()
    }

    fn connect(&self, url: &str) -> Result<Box<dyn DatabaseConnection>, DatabaseError> {
        let value = self.table.invoke(BACKEND_OP_CONNECT, &json!({ "url": url }))?;
        let id = value
            .get("connection_id")
            .and_then(Value::as_u64)
            .ok_or_else(|| DatabaseError::Backend("backend did not return connection_id".into()))?;
        Ok(Box::new(ForeignConnection {
            table: self.table,
            id,
            closed: AtomicBool::new(false),
        }))
    }
}

struct ForeignConnection {
    table: DatabaseBackendV1,
    id: u64,
    closed: AtomicBool,
}

impl ForeignConnection {
    fn base_req(&self) -> Value {
        json!({ "connection_id": self.id })
    }

    fn stmt_req(&self, stmt: &crate::spi::Statement) -> Value {
        json!({
            "connection_id": self.id,
            "sql": stmt.sql,
            "params": stmt.params,
        })
    }
}

impl DatabaseConnection for ForeignConnection {
    fn health_check(&mut self) -> Result<(), DatabaseError> {
        require_ok(self.table.invoke(BACKEND_OP_HEALTH, &self.base_req())?)
    }

    fn query(&mut self, stmt: &crate::spi::Statement) -> Result<QueryResult, DatabaseError> {
        let value = self.table.invoke(BACKEND_OP_QUERY, &self.stmt_req(stmt))?;
        serde_json::from_value(value).map_err(|err| {
            DatabaseError::Backend(format!("backend query result invalid: {err}"))
        })
    }

    fn execute(&mut self, stmt: &crate::spi::Statement) -> Result<ExecuteResult, DatabaseError> {
        let value = self.table.invoke(BACKEND_OP_EXECUTE, &self.stmt_req(stmt))?;
        serde_json::from_value(value).map_err(|err| {
            DatabaseError::Backend(format!("backend execute result invalid: {err}"))
        })
    }

    fn begin(&mut self) -> Result<(), DatabaseError> {
        require_ok(self.table.invoke(BACKEND_OP_BEGIN, &self.base_req())?)
    }

    fn commit(&mut self) -> Result<(), DatabaseError> {
        require_ok(self.table.invoke(BACKEND_OP_COMMIT, &self.base_req())?)
    }

    fn rollback(&mut self) -> Result<(), DatabaseError> {
        require_ok(self.table.invoke(BACKEND_OP_ROLLBACK, &self.base_req())?)
    }

    fn close(&mut self) -> Result<(), DatabaseError> {
        if self.closed.swap(true, Ordering::AcqRel) {
            return Ok(());
        }
        require_ok(self.table.invoke(BACKEND_OP_CLOSE, &self.base_req())?)
    }
}

impl Drop for ForeignConnection {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

/// 读取 `DatabaseBackendV1` 的 `describe` 描述并注册到注册表（支持同名顶替）。
pub fn register_foreign_backend(
    registry: &BackendRegistry,
    table: DatabaseBackendV1,
) -> Result<BackendDescriptor, DatabaseError> {
    table.validate()?;
    let value = table.invoke(BACKEND_OP_DESCRIBE, &json!({}))?;
    let descriptor: BackendDescriptor = serde_json::from_value(value)
        .map_err(|err| DatabaseError::BackendRejected(format!("invalid descriptor JSON: {err}")))?;
    descriptor.validate()?;
    let backend: Arc<dyn DatabaseBackend> = Arc::new(ForeignBackend {
        table,
        descriptor: descriptor.clone(),
    });
    registry.register(backend)?;
    Ok(descriptor)
}

