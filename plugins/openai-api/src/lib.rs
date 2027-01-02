//! `qexed.openai.api`：可选、非内置的 MIT 原生动态库插件（T1 Native ABI v1）。
//!
//! 封装离线已有的 `async-openai 0.43.0`，在**独立后台 `tokio` 运行时**中以异步、
//! 非阻塞方式提供 `chat` / `responses` / `decisions` 三种协议请求能力。
//!
//! - 配置仅来自核心 `PluginConfigRead`（规范化 JSON，用 `serde_json` 解析），
//!   不读文件、不使用 `toml` / `toml_edit` / `qexed_toml`，不打印任何 `println` 系宏。
//! - `api_key` 仅保存在进程内存与 HTTP `Authorization` 头中；不进入日志、错误或输出帧。
//! - 不导出 `qexed_native_tick`，因此不参与游戏 tick，绝不阻塞 Configuration。
//! - `qexed_code_of_conduct` 在无本插件时可独立工作；本插件只是可选的能力提供者。

mod config;
mod protocol;
mod service;

use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use qexed_kernel::PluginConfigRead;
use qexed_native_abi::{
    LOG_LEVEL_INFO, LOG_LEVEL_WARN, NATIVE_ABI_VERSION, NATIVE_ERR, NATIVE_OK, NativeHostApi,
    NativePluginInfo, slice_from_raw, str_from_raw, write_output,
};

use crate::config::{CONFIG_NAME, redact};
use crate::service::OpenAiService;

const ID: &[u8] = b"qexed.openai.api";
const VERSION: &[u8] = b"0.1.0";

type CallCache = Mutex<Option<(String, Vec<u8>, Vec<u8>)>>;

struct Instance {
    host_api: NativeHostApi,
    enabled: AtomicBool,
    service: OpenAiService,
    /// 两段式输出缓存：避免 `(null, 0)` 长度探测与正式写入重复入队。
    call_cache: CallCache,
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

/// 必需符号：创建实例并启动专用后台 `tokio` 运行时（不触发配置读取）。
///
/// # Safety
/// `host_api` 必须指向有效的 [`NativeHostApi`]；`user_data` 在插件生命周期内有效。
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
        service: OpenAiService::new(api, id),
        call_cache: Mutex::new(None),
    }));
    inst.cast::<c_void>()
}

/// 宿主事件桥接线点（ABI v1 之外的可选扩展符号）：接收核心 `PluginConfigRead`。
///
/// `NativeHostApi` v1 尚无事件订阅回调；宿主需在 `PluginConfigHost` 发布
/// `PluginConfigRead` 时调用本符号，把事件字段注入实例缓存。所有指针在
/// `len == 0` 时可为空（表示 `None`）。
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
        && let Ok(bytes) = inst.service.config_cache.read_json(CONFIG_NAME)
    {
        match inst.service.apply_core_config_json(&String::from_utf8_lossy(&bytes)) {
            Ok(()) => log(
                &inst.host_api,
                LOG_LEVEL_INFO,
                "[openai-api] core PluginConfigRead applied",
            ),
            Err(err) => log(
                &inst.host_api,
                LOG_LEVEL_WARN,
                &format!("[openai-api] {err}; keeping previous safe config"),
            ),
        }
    }
    NATIVE_OK
}

/// 必需符号：注册（无配置事件时安全降级，不发任何网络请求）。
///
/// # Safety
/// `handle` 必须为活跃实例。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_register(handle: *mut c_void) -> i32 {
    let Some(inst) = instance(handle) else {
        return -1;
    };
    log(
        &inst.host_api,
        LOG_LEVEL_INFO,
        "[openai-api] registered (awaiting core PluginConfigRead)",
    );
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
    log(&inst.host_api, LOG_LEVEL_INFO, "[openai-api] unloaded");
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

fn compute_output(inst: &Instance, method: &str, req: &[u8]) -> Result<Vec<u8>, i64> {
    match method {
        "ping" => Ok(b"pong".to_vec()),
        "health" => Ok(inst.service.stats().to_string().into_bytes()),
        "openai_request" => {
            if !inst.enabled.load(Ordering::Acquire) {
                let frame = crate::protocol::ResponseFrame::failed(
                    None,
                    "req-disabled",
                    "disabled",
                    "[openai-api] plugin is disabled",
                );
                return Ok(frame.to_vec());
            }
            Ok(inst.service.submit(req).to_vec())
        }
        "openai_poll" => Ok(inst.service.poll(req).to_vec()),
        "openai_take" => Ok(inst.service.take(req).to_vec()),
        "openai_events" => Ok(inst.service.drain_events().to_string().into_bytes()),
        "openai_stats" => Ok(inst.service.stats().to_string().into_bytes()),
        _ => Err(NATIVE_ERR),
    }
}

/// 可选符号：通用方法调用；遵守 ABI v1 两段式输出约定。
///
/// 方法：`openai_request` / `openai_poll` / `openai_take` /
/// `openai_events` / `openai_stats` / `ping` / `health`。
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
        _ => {
            let computed = match compute_output(inst, method, req) {
                Ok(bytes) => bytes,
                Err(code) => return code,
            };
            *cache = Some((method.to_string(), req.to_vec(), computed.clone()));
            computed
        }
    };
    drop(cache);

    let written = unsafe { write_output(&bytes, out_ptr, out_cap) };
    if written >= 0 && !out_ptr.is_null() {
        *inst.call_cache.lock().unwrap_or_else(|err| err.into_inner()) = None;
    }
    written
}

/// 供测试与宿主诊断使用的脱敏版本信息（不含 `api_key`）。
pub fn redacted_diagnostics(text: &str, key: &str) -> String {
    redact(text, key)
}

/// 供测试构造一致的 `openai_stats` 期望字段集合。
pub fn stats_contract_keys() -> Vec<&'static str> {
    vec![
        "config_loaded",
        "configured",
        "max_concurrent_requests",
        "in_flight",
        "queued",
        "completed",
        "errors",
    ]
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
            Some(("qexed.openai.api", "0.1.0"))
        );
    }

    #[test]
    fn manifest_is_valid_for_kernel() {
        let text = include_str!("../plugin.toml");
        let manifest = qexed_kernel::PluginManifest::parse_toml(text)
            .expect("plugin.toml must pass kernel validation");
        assert_eq!(manifest.id, "qexed.openai.api");
        assert_eq!(manifest.runtime, qexed_kernel::PluginRuntime::Native);
        assert_eq!(manifest.entry.as_deref(), Some("qexed_openai_api"));
        assert!(manifest.capabilities.net);
    }

    #[test]
    fn diagnostics_never_leak_api_key() {
        let key = "sk-super-secret";
        let diag = redacted_diagnostics(&format!("bearer Bearer {key}"), key);
        assert!(!diag.contains(key));
        assert!(diag.contains("[REDACTED]"));
    }
}
