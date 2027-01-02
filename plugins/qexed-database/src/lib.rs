//! `qexed.database`：可选、非内置的 MIT 原生动态库插件（T1 Native ABI v1）。
//!
//! 参考 v4 统一连接池语义自研：不引入任何具体数据库驱动，主仓保持零数据库依赖。
//! 核心提供统一异步连接池、参数化查询入口、KV 接口与后端扩展 SPI；
//! 具体驱动（如 `qexed_database_mysql`）通过 [`DatabaseBackend`] trait 或
//! [`DatabaseBackendV1`] C ABI 注册。
//!
//! - 配置仅来自核心 `PluginConfigRead` 规范化 JSON；无配置事件时安全降级为
//!   **明确标注非持久化**的内存 KV（`memory://`），不伪造任何数据库连接。
//! - 所有查询在独立后台 `tokio` 运行时执行；`qexed_native_call` 立即返回
//!   `request_id`，结果由 `db_poll` / `db_take` / `db_events` 获取。
//! - 不导出 `qexed_native_tick`，绝不参与游戏 tick；禁止 `println` 系宏。

mod abi;
mod config;
mod error;
mod memory;
mod pool;
mod service;
mod spi;
mod store;

use std::ffi::c_void;
use std::ptr;
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, Ordering};

use qexed_kernel::PluginConfigRead;
use qexed_native_abi::{
    LOG_LEVEL_INFO, LOG_LEVEL_WARN, NATIVE_ABI_VERSION, NATIVE_ERR, NATIVE_OK, NativeHostApi,
    NativePluginInfo, slice_from_raw, str_from_raw, write_output,
};
use serde_json::{Value, json};

pub use crate::abi::{
    BACKEND_OP_BEGIN, BACKEND_OP_CLOSE, BACKEND_OP_COMMIT, BACKEND_OP_CONNECT,
    BACKEND_OP_DESCRIBE, BACKEND_OP_EXECUTE, BACKEND_OP_HEALTH, BACKEND_OP_QUERY,
    BACKEND_OP_ROLLBACK, DatabaseBackendCallFn, DatabaseBackendV1, register_foreign_backend,
};
pub use crate::config::{
    CONFIG_NAME, ConfigEventCache, DatabaseConfig, MAX_CONNECTIONS_LIMIT, MAX_IDLE_TIMEOUT_SECS,
    MAX_RETRIES, MAX_TIMEOUT_SECS, config_save_event, redact_text, redact_url, scheme_of,
};
pub use crate::error::DatabaseError;
pub use crate::memory::MemoryBackend;
pub use crate::pool::{ConnectionManager, DatabasePool, PoolHealth, PooledConnection};
pub use crate::service::{DatabaseRuntime, Stats};
pub use crate::spi::{
    BACKEND_ABI_VERSION, BackendDescriptor, BackendRegistry, DatabaseBackend, DatabaseConnection,
    ExecuteResult, MEMORY_BACKEND_NAME, QueryResult, Statement, validate_statement,
};
pub use crate::store::{
    DatabaseStore, ErrorFrame, MAX_KV_KEY_LEN, MAX_TRANSACTION_STATEMENTS, ResponseFrame, Status,
    StoreOp,
};

const ID: &[u8] = b"qexed.database";
const VERSION: &[u8] = b"0.1.0";

/// 进程级默认后端注册表；扩展库通过 `qexed_database_register_backend_v1` 注册。
fn global_registry() -> &'static BackendRegistry {
    static REGISTRY: OnceLock<BackendRegistry> = OnceLock::new();
    REGISTRY.get_or_init(BackendRegistry::new)
}

#[must_use]
pub fn backend_registry() -> &'static BackendRegistry {
    global_registry()
}

/// 两段式调用缓存条目：(method, request_bytes, response_bytes)。
type CallCache = Option<(String, Vec<u8>, Vec<u8>)>;

struct Instance {
    host_api: NativeHostApi,
    enabled: AtomicBool,
    service: DatabaseRuntime,
    call_cache: Mutex<CallCache>,
}

/// 仅接受由 `qexed_native_create` 分配且宿主仍视为活跃的句柄。
fn instance(handle: *mut c_void) -> Option<&'static Instance> {
    if handle.is_null() {
        return None;
    }
    Some(unsafe { &*(handle.cast::<Instance>()) })
}

fn log(api: &NativeHostApi, level: u8, text: &str) {
    unsafe { api.log(level, text) };
}

fn compute_output(inst: &Instance, method: &str, req: &[u8]) -> Result<Vec<u8>, i64> {
    match method {
        "ping" => Ok(b"pong".to_vec()),
        "db_call" => {
            if !inst.enabled.load(Ordering::Acquire) {
                return Ok(ResponseFrame::failed(
                    "req-disabled",
                    &DatabaseError::PoolClosed,
                )
                .to_vec());
            }
            Ok(inst.service.submit(req).to_vec())
        }
        "db_poll" => Ok(inst.service.poll(req, false).to_vec()),
        "db_take" => Ok(inst.service.poll(req, true).to_vec()),
        "db_events" => Ok(inst.service.drain_events()),
        "db_stats" => Ok(inst.service.stats_json()),
        "db_health" => {
            let value = match inst.service.pool() {
                Some(pool) => serde_json::to_value(pool.health_snapshot())
                    .unwrap_or(Value::Null),
                None => json!({"backend": "none", "url": "none", "persistent": false}),
            };
            Ok(value.to_string().into_bytes())
        }
        "db_backends" => Ok(inst.service.backends_json()),
        "db_reload" => {
            inst.service.apply_config(inst.service.config());
            Ok(json!({"ok": true}).to_string().into_bytes())
        }
        _ => Err(NATIVE_ERR),
    }
}

/// 必需符号：ABI 版本。
///
/// # Safety
/// 遵循 ABI v1 约定；无参数、无副作用。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_abi_version() -> u32 {
    NATIVE_ABI_VERSION
}

/// 必需符号：静态插件描述（与 `plugin.toml` 一致）。
///
/// # Safety
/// 返回指向静态 UTF-8 字节的描述，调用方不得释放。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_describe() -> NativePluginInfo {
    NativePluginInfo {
        abi_version: NATIVE_ABI_VERSION,
        id_ptr: ID.as_ptr(),
        id_len: ID.len(),
        version_ptr: VERSION.as_ptr(),
        version_len: VERSION.len(),
        flags: 0,
    }
}

/// 必需符号：创建实例并启动专用后台 `tokio` 运行时。
///
/// # Safety
/// `host_api` 必须指向有效的 [`NativeHostApi`]，且 `user_data` 在插件生命周期内有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_create(host_api: *const NativeHostApi) -> *mut c_void {
    if host_api.is_null() {
        return ptr::null_mut();
    }
    let api = unsafe { *host_api };
    if api.abi_version != NATIVE_ABI_VERSION
        || usize::try_from(api.struct_size).unwrap_or(0) < std::mem::size_of::<NativeHostApi>()
    {
        return ptr::null_mut();
    }
    let id = std::str::from_utf8(ID).unwrap_or_default();
    let inst = Box::into_raw(Box::new(Instance {
        host_api: api,
        enabled: AtomicBool::new(false),
        service: DatabaseRuntime::new(api, id, global_registry().clone()),
        call_cache: Mutex::new(None),
    }));
    inst.cast::<c_void>()
}

/// 宿主事件桥接线点（ABI v1 之外的可选扩展符号）：接收核心 `PluginConfigRead`。
///
/// # Safety
/// `handle` 必须为 `qexed_native_create` 返回且尚未 destroy 的活跃实例。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_on_config_read(
    handle: *mut c_void,
    plugin_id_ptr: *const u8,
    plugin_id_len: usize,
    name_ptr: *const u8,
    name_len: usize,
    content_ptr: *const u8,
    content_len: usize,
    error_ptr: *const u8,
    error_len: usize,
) -> i32 {
    let Some(inst) = instance(handle) else {
        return -1;
    };
    let Some(plugin_id) = (unsafe { str_from_raw(plugin_id_ptr, plugin_id_len) }) else {
        return -1;
    };
    let Some(name) = (unsafe { str_from_raw(name_ptr, name_len) }) else {
        return -1;
    };
    let content = if content_ptr.is_null() && content_len == 0 {
        None
    } else {
        unsafe { str_from_raw(content_ptr, content_len) }.map(ToString::to_string)
    };
    let error = if error_ptr.is_null() && error_len == 0 {
        None
    } else {
        unsafe { str_from_raw(error_ptr, error_len) }.map(ToString::to_string)
    };
    if content.is_none() && error.is_none() {
        return -1;
    }
    let event = PluginConfigRead {
        plugin_id: plugin_id.to_string(),
        name: name.to_string(),
        content,
        error,
    };
    if !inst.service.config_cache.on_config_read(&event) {
        return -1;
    }
    if name == CONFIG_NAME
        && let Some(json) = event.content.as_deref()
    {
        match inst.service.apply_core_config_json(json) {
            Ok(()) => log(
                &inst.host_api,
                LOG_LEVEL_INFO,
                "[database] core PluginConfigRead applied",
            ),
            Err(err) => {
                let safe = inst.service.config().redact(&err.to_string());
                log(
                    &inst.host_api,
                    LOG_LEVEL_WARN,
                    &format!("[database] {safe}; keeping safe defaults"),
                );
            }
        }
    }
    NATIVE_OK
}

/// 必需符号：注册（无配置事件时安全降级为非持久化内存 KV）。
///
/// # Safety
/// `handle` 必须为活跃实例。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_register(handle: *mut c_void) -> i32 {
    let Some(inst) = instance(handle) else {
        return -1;
    };
    if !inst.service.is_config_loaded() {
        inst.service.apply_config(DatabaseConfig::default());
        log(
            &inst.host_api,
            LOG_LEVEL_INFO,
            "[database] registered with non-persistent memory KV (awaiting core PluginConfigRead)",
        );
    } else {
        log(&inst.host_api, LOG_LEVEL_INFO, "[database] registered");
    }
    NATIVE_OK
}

/// 必需符号：启用插件。
///
/// # Safety
/// `handle` 必须为活跃实例。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_enable(handle: *mut c_void) -> i32 {
    let Some(inst) = instance(handle) else {
        return -1;
    };
    inst.enabled.store(true, Ordering::Release);
    NATIVE_OK
}

/// 必需符号：禁用插件（拒绝新请求，后台线程保持存活直至 destroy）。
///
/// # Safety
/// `handle` 必须为活跃实例。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_disable(handle: *mut c_void) -> i32 {
    let Some(inst) = instance(handle) else {
        return -1;
    };
    inst.enabled.store(false, Ordering::Release);
    NATIVE_OK
}

/// 必需符号：卸载。
///
/// # Safety
/// `handle` 必须为活跃实例。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_unload(handle: *mut c_void) -> i32 {
    let Some(inst) = instance(handle) else {
        return -1;
    };
    inst.enabled.store(false, Ordering::Release);
    log(&inst.host_api, LOG_LEVEL_INFO, "[database] unloaded");
    NATIVE_OK
}

/// 必需符号：停止后台运行时并释放实例。
///
/// # Safety
/// `handle` 必须为 `qexed_native_create` 返回且尚未释放的实例。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_destroy(handle: *mut c_void) {
    if !handle.is_null() {
        let inst = unsafe { Box::from_raw(handle.cast::<Instance>()) };
        inst.service.shutdown();
        drop(inst);
    }
}

/// 可选符号：通用方法调用；遵守 ABI v1 两段式输出约定。
///
/// 方法：`db_call` / `db_poll` / `db_take` / `db_events` / `db_stats` /
/// `db_health` / `db_backends` / `db_reload` / `ping`。
///
/// # Safety
/// `handle` 必须为活跃实例；输入输出遵守 ABI v1 两段式缓冲约定。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_call(
    handle: *mut c_void,
    method_ptr: *const u8,
    method_len: usize,
    req_ptr: *const u8,
    req_len: usize,
    out_ptr: *mut u8,
    out_cap: usize,
) -> i64 {
    let Some(inst) = instance(handle) else {
        return NATIVE_ERR;
    };
    let Some(method) = (unsafe { str_from_raw(method_ptr, method_len) }) else {
        return NATIVE_ERR;
    };
    let Some(req) = (unsafe { slice_from_raw(req_ptr, req_len) }) else {
        return NATIVE_ERR;
    };

    let mut cache = inst.call_cache.lock().unwrap_or_else(|err| err.into_inner());
    let bytes = match cache.as_ref() {
        Some((cached_method, cached_req, cached_bytes))
            if cached_method == method && cached_req == req =>
        {
            cached_bytes.clone()
        }
        _ => match compute_output(inst, method, req) {
            Ok(bytes) => {
                *cache = Some((method.to_string(), req.to_vec(), bytes.clone()));
                bytes
            }
            Err(code) => return code,
        },
    };
    drop(cache);

    let written = unsafe { write_output(&bytes, out_ptr, out_cap) };
    if written >= 0 && !out_ptr.is_null() {
        *inst.call_cache.lock().unwrap_or_else(|err| err.into_inner()) = None;
    }
    written
}

/// 扩展 SPI：注册一个实现 [`DatabaseBackendV1`] 的 C ABI 后端（支持同名顶替）。
///
/// 返回 `NATIVE_OK` (0) 或 `-1`。注册后若需重建当前连接池，可调用 `db_reload`。
///
/// # Safety
/// `table` 必须指向有效的静态 [`DatabaseBackendV1`]，且 `call` 函数指针在整个
/// 后端生命周期内保持有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_database_register_backend_v1(
    table: *const DatabaseBackendV1,
) -> i32 {
    if table.is_null() {
        return -1;
    }
    let table = unsafe { *table };
    match register_foreign_backend(global_registry(), table) {
        Ok(descriptor) => {
            let msg = format!(
                "[database] backend `{}` v{} registered (schemes={:?}, persistent={})",
                descriptor.name,
                descriptor.version,
                descriptor.schemes,
                descriptor.persistent
            );
            // 全局注册入口可能早于插件实例创建，无法经 host_api.log 输出；由宿主记录返回值。
            let _ = msg;
            NATIVE_OK
        }
        Err(_) => -1,
    }
}

/// 扩展 SPI：按名称卸载一个已注册的后端。
///
/// # Safety
/// `name_ptr` 必须指向 `name_len` 个有效可读 UTF-8 字节（`name_len == 0` 时允许空）。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_database_unregister_backend(
    name_ptr: *const u8,
    name_len: usize,
) -> i32 {
    let Some(name) = (unsafe { str_from_raw(name_ptr, name_len) }) else {
        return -1;
    };
    if global_registry().unregister(name).is_some() {
        NATIVE_OK
    } else {
        -1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qexed_native_abi::describe_strings;

    #[test]
    fn describe_matches_manifest_and_abi_version() {
        let info = unsafe { qexed_native_describe() };
        assert_eq!(unsafe { qexed_native_abi_version() }, NATIVE_ABI_VERSION);
        assert_eq!(info.abi_version, NATIVE_ABI_VERSION);
        assert_eq!(
            unsafe { describe_strings(&info) },
            Some(("qexed.database", "0.1.0"))
        );
    }

    #[test]
    fn config_save_event_matches_core_contract() {
        let cfg = DatabaseConfig::default();
        let event = config_save_event(&cfg);
        assert_eq!(event.plugin_id, "qexed.database");
        assert_eq!(event.name, CONFIG_NAME);
        let parsed = DatabaseConfig::from_core_json(&event.content).unwrap();
        assert_eq!(parsed, cfg);
    }

    #[test]
    fn global_registry_rejects_bad_abi_table() {
        let bad = DatabaseBackendV1 {
            abi_version: BACKEND_ABI_VERSION + 1,
            struct_size: 0,
            call: None,
        };
        assert_eq!(unsafe { qexed_database_register_backend_v1(&bad) }, -1);
        assert_eq!(
            unsafe { qexed_database_unregister_backend(b"missing".as_ptr(), 7) },
            -1
        );
    }
}
