//! `qexed.database.mysql`：MIT 可选 MySQL/MariaDB 后端原生动态库插件（T1 Native ABI v1）。
//!
//! 目标为 `qexed_database` 的 `DatabaseBackend` SPI 提供 `mysql` / `mariadb` scheme 支持。
//! 当前 SPI 尚未落盘，按最小 JSON 契约实现（见 `README.md`，待主会话对齐）：
//! `register_backend`、`query`、`execute`、`transaction`、`get_json`、`set_json`。
//!
//! 日志一律经 `host_api.log` 输出且全部脱敏；禁止 `println` 系宏；MySQL I/O 全部在插件
//! 自有的 tokio runtime 后台执行，无任何阻塞宿主的同步网络等待。

pub mod backend;
pub mod config;
pub mod config_bus;
pub mod error;
pub mod protocol;
pub mod redact;
pub mod v1;

use std::ffi::c_void;
use std::ptr;
use std::sync::Mutex;

use qexed_native_abi::{
    LOG_LEVEL_INFO, LOG_LEVEL_WARN, NATIVE_ABI_VERSION, NATIVE_ERR, NativeHostApi,
    NativePluginInfo, call_output_two_phase, str_from_raw, write_output,
};
use serde_json::{Value as JsonValue, json};

use crate::backend::{BACKEND_NAME, CONTRACT_VERSION, MysqlBackend, PLUGIN_ID};
use crate::config::{CONFIG_NAME, SCHEMES, MysqlConfig};
use crate::config_bus::ConfigEventCache;
use crate::error::{BackendError, ErrorCode};
use crate::redact::redact_text;

const ID: &[u8] = b"qexed.database.mysql";
const VERSION: &[u8] = b"0.1.0";

type CallCache = Mutex<Option<(String, Vec<u8>, Vec<u8>)>>;

struct MysqlPluginInstance {
    host_api: NativeHostApi,
    backend: MysqlBackend,
    config_cache: ConfigEventCache,
    /// ABI 两段式缓冲探测与正式写入复用同一次执行结果，
    /// 避免 `set_json` / `execute` / `transaction` 被重复执行。
    call_cache: CallCache,
}

fn instance(handle: *mut c_void) -> Option<&'static MysqlPluginInstance> {
    if handle.is_null() {
        return None;
    }
    Some(unsafe { &*(handle.cast::<MysqlPluginInstance>()) })
}

fn log(api: &NativeHostApi, level: u8, text: &str) {
    unsafe { api.log(level, &redact_text(text)) };
}

/// 与 `qexed_database::spi::BackendDescriptor` 完全一致的注册描述符。
#[must_use]
pub fn register_backend_json() -> JsonValue {
    v1::descriptor_json()
}

/// 读取核心配置事件或宿主 `config_read` 提供的规范化 JSON 并应用。
fn reload_config(inst: &MysqlPluginInstance) -> bool {
    let raw = match inst.config_cache.read_json(CONFIG_NAME) {
        Some(Some(json)) => Some(json),
        Some(None) => {
            log(
                &inst.host_api,
                LOG_LEVEL_WARN,
                "[mysql] config event reports missing database_mysql config; keeping current config",
            );
            return false;
        }
        None => inst.host_api.config_read.and_then(|read_fn| {
            let name = CONFIG_NAME.as_bytes();
            let result = unsafe {
                call_output_two_phase(|out, cap| {
                    read_fn(
                        inst.host_api.user_data,
                        name.as_ptr(),
                        name.len(),
                        out,
                        cap,
                    )
                })
            };
            result
                .ok()
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        }),
    };
    let Some(raw) = raw else {
        log(
            &inst.host_api,
            LOG_LEVEL_WARN,
            "[mysql] no PluginConfigRead event or config_read callback (awaiting core config)",
        );
        return false;
    };
    match MysqlConfig::from_core_json(&raw) {
        Ok(config) => {
            let display = config.redacted_url();
            inst.backend.apply_config(config);
            log(
                &inst.host_api,
                LOG_LEVEL_INFO,
                &format!("[mysql] configuration applied: {display}"),
            );
            true
        }
        Err(err) => {
            log(&inst.host_api, LOG_LEVEL_WARN, &format!("[mysql] {err}"));
            false
        }
    }
}

fn dispatch(inst: &MysqlPluginInstance, method: &str, req: &JsonValue) -> String {
    match method {
        "reload" => {
            if reload_config(inst) {
                inst.backend.call("state", &json!({})).to_string()
            } else {
                BackendError::new(ErrorCode::InvalidRequest, "failed to reload mysql config")
                    .to_json_value()
                    .to_string()
            }
        }
        _ => inst.backend.call(method, req).to_string(),
    }
}

/// 必需符号：ABI 版本。
///
/// # Safety
/// 无参数、无副作用。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_abi_version() -> u32 {
    NATIVE_ABI_VERSION
}

/// 必需符号：静态插件描述（与 `plugin.toml` 一致）。
///
/// # Safety
/// 返回的指针指向静态 UTF-8 字节，调用方不得释放。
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

/// 必需符号：创建插件实例（不主动连接 MySQL）。
///
/// # Safety
/// `host_api` 必须指向有效的 [`NativeHostApi`]，其 `user_data` 在插件生命周期内有效。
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
    let inst = Box::into_raw(Box::new(MysqlPluginInstance {
        host_api: api,
        backend: MysqlBackend::default(),
        config_cache: ConfigEventCache::new(PLUGIN_ID),
        call_cache: Mutex::new(None),
    }));
    inst.cast::<c_void>()
}

/// 核心定向 `PluginConfigRead` → 插件事件桥（与 `qexed_plugin::NativeLoader` 约定一致）。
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
    let event = qexed_kernel::PluginConfigRead {
        plugin_id: plugin_id.to_string(),
        name: name.to_string(),
        content,
        error,
    };
    if inst.config_cache.on_config_read(&event) {
        if reload_config(inst) {
            log(
                &inst.host_api,
                LOG_LEVEL_INFO,
                "[mysql] reloaded configuration from PluginConfigRead",
            );
        }
        0
    } else {
        -1
    }
}

/// 必需符号：读取配置并声明后端能力（未配置 URL 时不主动连库）。
///
/// # Safety
/// `handle` 必须为活跃实例。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_register(handle: *mut c_void) -> i32 {
    let Some(inst) = instance(handle) else {
        return -1;
    };
    reload_config(inst);
    log(
        &inst.host_api,
        LOG_LEVEL_INFO,
        &format!(
            "[mysql] backend `{BACKEND_NAME}` registered for schemes {:?} (contract {CONTRACT_VERSION})",
            SCHEMES
        ),
    );
    0
}

/// 必需符号：启用后端。
///
/// # Safety
/// `handle` 必须为活跃实例。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_enable(handle: *mut c_void) -> i32 {
    let Some(inst) = instance(handle) else {
        return -1;
    };
    inst.backend.set_enabled(true);
    0
}

/// 必需符号：禁用后端并断开现有连接池。
///
/// # Safety
/// `handle` 必须为活跃实例。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_disable(handle: *mut c_void) -> i32 {
    let Some(inst) = instance(handle) else {
        return -1;
    };
    inst.backend.set_enabled(false);
    let _ = inst.backend.call("disconnect", &json!({}));
    0
}

/// 必需符号：卸载（清理连接池与缓存）。
///
/// # Safety
/// `handle` 必须为活跃实例。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_unload(handle: *mut c_void) -> i32 {
    let Some(inst) = instance(handle) else {
        return -1;
    };
    inst.backend.set_enabled(false);
    let _ = inst.backend.call("disconnect", &json!({}));
    if let Ok(mut cache) = inst.call_cache.lock() {
        *cache = None;
    }
    log(&inst.host_api, LOG_LEVEL_INFO, "[mysql] unloaded");
    0
}

/// 必需符号：释放实例。
///
/// # Safety
/// `handle` 必须为 `qexed_native_create` 返回且尚未释放的实例。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_destroy(handle: *mut c_void) {
    if !handle.is_null() {
        drop(unsafe { Box::from_raw(handle.cast::<MysqlPluginInstance>()) });
    }
}

/// 与 `qexed_database` 对齐的后端描述导出（两段式输出约定）。
///
/// 生产注册路径为静态函数表 `QEXED_DATABASE_MYSQL_BACKEND_V1`，
/// 由宿主传给 `qexed_database::qexed_database_register_backend_v1`。
///
/// # Safety
/// 若 `out_cap > 0`，`out_ptr` 必须指向至少 `out_cap` 个可写字节。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_database_register_backend(
    out_ptr: *mut u8,
    out_cap: usize,
) -> i64 {
    let bytes = register_backend_json().to_string().into_bytes();
    unsafe { write_output(&bytes, out_ptr, out_cap) }
}

/// 可选符号：通用方法调用，承载 `qexed_database` SPI 的 JSON 请求/响应。
///
/// 方法：`register_backend` / `connect` / `disconnect` / `health` / `query` /
/// `execute` / `transaction` / `get_json` / `set_json` / `state` / `ping` / `reload`。
/// 所有结果（含失败）均为脱敏 JSON，方便宿主记录清晰错误而非 panic。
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
    let Some(raw_req) = (unsafe { str_from_raw(req_ptr, req_len) }) else {
        return NATIVE_ERR;
    };
    let req_json = if raw_req.trim().is_empty() {
        json!({})
    } else {
        match serde_json::from_str::<JsonValue>(raw_req) {
            Ok(value) => value,
            Err(err) => {
                return unsafe {
                    write_output(
                        &BackendError::new(ErrorCode::InvalidRequest, err.to_string())
                            .to_json_value()
                            .to_string()
                            .into_bytes(),
                        out_ptr,
                        out_cap,
                    )
                };
            }
        }
    };
    let response = {
        let mut cache = inst.call_cache.lock().unwrap_or_else(|e| e.into_inner());
        if cache
            .as_ref()
            .is_some_and(|(m, r, _)| m == method && r == raw_req.as_bytes())
        {
            cache.as_ref().map_or_else(Vec::new, |(_, _, b)| b.clone())
        } else {
            let bytes = dispatch(inst, method, &req_json).into_bytes();
            *cache = Some((method.to_string(), raw_req.as_bytes().to_vec(), bytes.clone()));
            bytes
        }
    };
    let written = unsafe { write_output(&response, out_ptr, out_cap) };
    if written >= 0 && !out_ptr.is_null()
        && let Ok(mut cache) = inst.call_cache.lock()
    {
        *cache = None;
    }
    written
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
            Some(("qexed.database.mysql", "0.1.0"))
        );
    }
}
