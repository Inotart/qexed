//! `qexed.lobby.acl.native`：MIT 自研大厅命令权限门与聊天格式/限流原生动态库插件
//! （T1 Native ABI v1）。
//!
//! `plugin.toml` 声明 `runtime = "native"`；宿主 `NativeLoader` 校验 ABI 后：
//! - 若导出 `qexed_native_call`，以插件 ID `qexed.lobby.acl.native` 注册 `RemoteService`；
//! - 设置 `QEXED_PLAY_EVENT_SERVICE=qexed.lobby.acl.native` 即可把 `EventBatch`/`ActionBatch`
//!   中性外部桥接直接绑定到本动态库，不经 GPL `v4-compat` 进程。
//!
//! 全局外部桥接只有一条：本插件可独立作为唯一 `dispatch` 服务，或与 `qexed.lobby.native`
//! 合并/互斥部署（详见 `README.md`）。仅依赖主仓 MIT 的 `qexed_native_abi` 与
//! `qexed_plugin_api`，不复制 GPL 源码，不做任何 TCP/HTTP 连接，日志一律经 `host_api.log`。

mod chat;
mod config;
mod config_bus;
mod dispatch;
mod permissions;
mod placeholders;
mod state;

use std::ffi::c_void;
use std::ptr;
use std::sync::Mutex;

use qexed_native_abi::{
    LOG_LEVEL_INFO, LOG_LEVEL_WARN, NATIVE_ABI_VERSION, NATIVE_ERR, NATIVE_OK, NativeHostApi,
    NativePluginInfo, slice_from_raw, str_from_raw, write_output,
};
use qexed_plugin_api::{DISPATCH_METHOD, EventBatch};

use crate::config::{CHAT_NAME, ChatConfig, PERMISSIONS_NAME, PermissionsConfig};
use crate::config_bus::ConfigEventCache;
use crate::permissions::ResolvedPermissions;
use crate::state::AclState;

const ID: &[u8] = b"qexed.lobby.acl.native";
const VERSION: &[u8] = b"0.1.0";

/// 两段式探测缓存条目：`(method, request, response)`。
type CallCacheEntry = (Vec<u8>, Vec<u8>, Vec<u8>);

/// 插件实例：宿主函数表、互斥保护的运行期状态与两段式输出缓存。
#[derive(Debug)]
struct AclInstance {
    host_api: NativeHostApi,
    state: Mutex<AclState>,
    /// 核心 `PluginConfigRead` 事件缓存（宿主事件桥注入，插件自身不读文件）。
    config_cache: ConfigEventCache,
    /// `call_output_two_phase` 会先以 `(null, 0)` 探测长度；缓存探测时的 dispatch/reload 结果，
    /// 避免同一次调用重复派发事件或重复重载配置（写入成功后即清除）。
    call_cache: Mutex<Option<CallCacheEntry>>,
}

fn instance(handle: *mut c_void) -> Option<&'static AclInstance> {
    if handle.is_null() {
        return None;
    }
    Some(unsafe { &*(handle.cast::<AclInstance>()) })
}

fn lock_state(inst: &AclInstance) -> std::sync::MutexGuard<'_, AclState> {
    inst.state.lock().unwrap_or_else(|err| err.into_inner())
}

fn log(api: &NativeHostApi, level: u8, text: &str) {
    unsafe { api.log(level, text) };
}

fn read_config(cache: &ConfigEventCache, name: &str) -> Result<Vec<u8>, String> {
    cache.read_json(name)
}

/// 从核心 `PluginConfigRead` 事件缓存读取并解析两份配置；失败时保留现有配置并输出安全默认。
fn reload_config(inst: &AclInstance) -> bool {
    let mut all_ok = true;

    let perms_result = match read_config(&inst.config_cache, PERMISSIONS_NAME) {
        Ok(bytes) => match PermissionsConfig::from_core_json(&String::from_utf8_lossy(&bytes)) {
            Ok(config) => Some((config, bytes)),
            Err(err) => {
                log(&inst.host_api, LOG_LEVEL_WARN, &err);
                all_ok = false;
                None
            }
        },
        Err(err) => {
            log(&inst.host_api, LOG_LEVEL_WARN, &err);
            all_ok = false;
            None
        }
    };

    let chat_result = match read_config(&inst.config_cache, CHAT_NAME) {
        Ok(bytes) => match ChatConfig::from_core_json(&String::from_utf8_lossy(&bytes)) {
            Ok(config) => Some((config, bytes)),
            Err(err) => {
                log(&inst.host_api, LOG_LEVEL_WARN, &err);
                all_ok = false;
                None
            }
        },
        Err(err) => {
            log(&inst.host_api, LOG_LEVEL_WARN, &err);
            all_ok = false;
            None
        }
    };

    let mut state = lock_state(inst);
    let fallback_perms = state.permissions_config.clone();
    let fallback_chat = state.chat_config.clone();
    let (perms, perms_raw) = match perms_result {
        Some((config, raw)) => (config, raw),
        None => (fallback_perms, state.permissions_raw.clone()),
    };
    let (chat, chat_raw) = match chat_result {
        Some((config, raw)) => (config, raw),
        None => (fallback_chat, state.chat_raw.clone()),
    };
    state.apply_configs(perms, perms_raw, chat, chat_raw);
    all_ok
}

/// 读取一份配置；仅当字节变化时才解析，避免热重载轮询空转。
fn read_if_changed<T>(
    api: &NativeHostApi,
    cache: &ConfigEventCache,
    name: &str,
    raw: &[u8],
    parse: impl Fn(&str) -> Result<T, String>,
) -> Option<(T, Vec<u8>)> {
    match read_config(cache, name) {
        Ok(bytes) if bytes == raw => None,
        Ok(bytes) => match parse(&String::from_utf8_lossy(&bytes)) {
            Ok(config) => Some((config, bytes)),
            Err(err) => {
                log(api, LOG_LEVEL_WARN, &err);
                None
            }
        },
        Err(err) => {
            log(api, LOG_LEVEL_WARN, &err);
            None
        }
    }
}

/// 热重载轮询：仅在两份配置字节发生变化时重算玩家权限。
fn poll_config(inst: &AclInstance) {
    let state = lock_state(inst);
    let perms_raw = state.permissions_raw.clone();
    let chat_raw = state.chat_raw.clone();
    drop(state);
    let perms_update = read_if_changed(
        &inst.host_api,
        &inst.config_cache,
        PERMISSIONS_NAME,
        &perms_raw,
        PermissionsConfig::from_core_json,
    );
    let chat_update = read_if_changed(
        &inst.host_api,
        &inst.config_cache,
        CHAT_NAME,
        &chat_raw,
        ChatConfig::from_core_json,
    );
    if perms_update.is_none() && chat_update.is_none() {
        return;
    }
    let mut state = lock_state(inst);
    let fallback_perms = state.permissions_config.clone();
    let fallback_chat = state.chat_config.clone();
    let (perms, perms_raw) = match perms_update {
        Some((config, raw)) => (config, raw),
        None => (fallback_perms, state.permissions_raw.clone()),
    };
    let (chat, chat_raw) = match chat_update {
        Some((config, raw)) => (config, raw),
        None => (fallback_chat, state.chat_raw.clone()),
    };
    state.apply_configs(perms, perms_raw, chat, chat_raw);
    log(&inst.host_api, LOG_LEVEL_INFO, "[lobby.acl] config hot-reloaded");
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

/// 必需符号：创建实例并保存宿主函数表（此时不触发配置读取）。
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
    let inst = Box::into_raw(Box::new(AclInstance {
        host_api: api,
        state: Mutex::new(AclState::default()),
        config_cache: ConfigEventCache::new(std::str::from_utf8(ID).unwrap_or_default()),
        call_cache: Mutex::new(None),
    }));
    inst.cast::<c_void>()
}

/// 宿主事件桥接线点（ABI v1 之外的可选扩展符号）：接收核心 `PluginConfigRead` 事件。
///
/// 当前 `NativeHostApi` v1 尚无事件订阅回调；宿主需在 `PluginConfigHost` 发布
/// `PluginConfigRead` 时调用本符号，把事件字段注入实例缓存。所有指针在对应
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
    let event = qexed_kernel::PluginConfigRead {
        plugin_id: plugin_id.to_string(),
        name: name.to_string(),
        content,
        error,
    };
    if inst.config_cache.on_config_read(&event) {
        NATIVE_OK
    } else {
        -1
    }
}

/// 必需符号：读取两份配置并初始化安全默认/权限表。
///
/// # Safety
/// `handle` 必须为 `qexed_native_create` 返回且尚未 destroy 的活跃实例。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_register(handle: *mut c_void) -> i32 {
    let Some(inst) = instance(handle) else {
        return -1;
    };
    let loaded = reload_config(inst);
    log(
        &inst.host_api,
        LOG_LEVEL_INFO,
        if loaded {
            "[lobby.acl] registered with config/permissions.toml + config/chat.toml"
        } else {
            "[lobby.acl] registered with safe defaults (awaiting core PluginConfigRead)"
        },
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
    lock_state(inst).enabled = true;
    NATIVE_OK
}

/// 必需符号：禁用并清空玩家权限快照与限流窗口。
///
/// # Safety
/// `handle` 必须为活跃实例。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_disable(handle: *mut c_void) -> i32 {
    let Some(inst) = instance(handle) else {
        return -1;
    };
    lock_state(inst).clear_runtime();
    NATIVE_OK
}

/// 必需符号：卸载（再次清理运行期状态，保留配置供诊断）。
///
/// # Safety
/// `handle` 必须为活跃实例。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_unload(handle: *mut c_void) -> i32 {
    let Some(inst) = instance(handle) else {
        return -1;
    };
    lock_state(inst).clear_runtime();
    log(&inst.host_api, LOG_LEVEL_INFO, "[lobby.acl] unloaded");
    NATIVE_OK
}

/// 必需符号：释放实例。
///
/// # Safety
/// `handle` 必须为 `qexed_native_create` 返回且尚未释放的实例。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_destroy(handle: *mut c_void) {
    if !handle.is_null() {
        drop(unsafe { Box::from_raw(handle.cast::<AclInstance>()) });
    }
}

/// 可选符号：内核 `Phase::PreTick`（默认 50ms/20 TPS）驱动时钟与配置热重载。
///
/// `now_ms` 按 `delta_ms` 累加，不假设与 PlayWorld 的 40ms tick 同拍。
///
/// # Safety
/// `handle` 必须为活跃实例。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_tick(handle: *mut c_void, tick: u64, delta_ms: u32) {
    let Some(inst) = instance(handle) else {
        return;
    };
    let mut state = lock_state(inst);
    if !state.enabled {
        return;
    }
    state.ticks = tick.max(state.ticks.saturating_add(1));
    state.now_ms = state.now_ms.saturating_add(u64::from(delta_ms));
    let now = state.now_ms;
    let poll_interval = state.permissions_config.config_poll_interval_ms;
    let rate_limit = state.chat_config.rate_limit;
    for record in state.players.values_mut() {
        record.chat_window.prune(now, &rate_limit);
    }
    drop(state);

    if now.saturating_sub(lock_state(inst).last_config_poll_ms) >= poll_interval {
        lock_state(inst).last_config_poll_ms = now;
        poll_config(inst);
    }
}

/// 可选符号：通用方法调用；`dispatch` 直接承载 `EventBatch -> ActionBatch`。
///
/// 支持方法：`dispatch` / `ping` / `state` / `permissions` / `reload`。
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
    // 有副作用的方法按 (method, req) 缓存两段式探测结果，避免重复派发/重复重载。
    if method == DISPATCH_METHOD || method == "reload" {
        let mut cache = inst.call_cache.lock().unwrap_or_else(|err| err.into_inner());
        let response = if cache
            .as_ref()
            .is_some_and(|(cached_method, cached_req, _)| cached_method == method.as_bytes() && cached_req == req)
        {
            cache.as_ref().map(|(_, _, bytes)| bytes.clone()).unwrap_or_default()
        } else {
            let bytes = if method == DISPATCH_METHOD {
                let batch = match EventBatch::from_json(req) {
                    Ok(batch) => batch,
                    Err(err) => {
                        log(&inst.host_api, LOG_LEVEL_WARN, &err);
                        return NATIVE_ERR;
                    }
                };
                dispatch::dispatch_batch(&mut lock_state(inst), batch).to_json()
            } else if reload_config(inst) {
                b"ok".to_vec()
            } else {
                return NATIVE_ERR;
            };
            *cache = Some((method.as_bytes().to_vec(), req.to_vec(), bytes.clone()));
            bytes
        };
        drop(cache);
        let written = unsafe { write_output(&response, out_ptr, out_cap) };
        if written >= 0 && !out_ptr.is_null() {
            *inst.call_cache.lock().unwrap_or_else(|err| err.into_inner()) = None;
        }
        return written;
    }

    let response: Result<Vec<u8>, i64> = match method {
        "ping" => Ok(b"pong".to_vec()),
        "state" => {
            let state = lock_state(inst);
            let value = serde_json::json!({
                "id": std::str::from_utf8(ID).unwrap_or_default(),
                "enabled": state.enabled,
                "permissions_enable": state.permissions_config.enable,
                "chat_enable": state.chat_config.enable,
                "ticks": state.ticks,
                "now_ms": state.now_ms,
                "reloads": state.reloads,
                "config_loaded": state.config_loaded,
                "players": state.players.len(),
                "default_group": state.permissions_config.default_group,
                "allow_by_default": state.permissions_config.allow_by_default,
                "rate_limit_max_messages": state.chat_config.rate_limit.max_messages,
                "rate_limit_window_ms": state.chat_config.rate_limit.window_ms,
                "extra_tokens": state.placeholder_static.extra_tokens.len(),
            });
            Ok(value.to_string().into_bytes())
        }
        "permissions" => {
            let query: serde_json::Value = serde_json::from_slice(req).unwrap_or_default();
            let uuid = query.get("uuid").and_then(serde_json::Value::as_str).unwrap_or_default();
            let username = query
                .get("username")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default();
            let mut player = qexed_plugin_api::ExternalPlayer {
                uuid: uuid.to_string(),
                username: username.to_string(),
                entity_id: 0,
                dimension: String::new(),
                language: String::new(),
                game_mode: 0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
                yaw: 0.0,
                pitch: 0.0,
                on_ground: true,
            };
            if uuid.is_empty() && username.is_empty() {
                player.uuid = std::str::from_utf8(req).unwrap_or_default().to_string();
            }
            let state = lock_state(inst);
            let resolved = ResolvedPermissions::resolve(&state.permissions_config, &player);
            Ok(serde_json::to_vec(&resolved).unwrap_or_default())
        }
        _ => Err(NATIVE_ERR),
    };
    match response {
        Ok(bytes) => unsafe { write_output(&bytes, out_ptr, out_cap) },
        Err(code) => code,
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
            Some(("qexed.lobby.acl.native", "0.1.0"))
        );
    }
}
