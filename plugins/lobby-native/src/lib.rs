//! `qexed.lobby.native`：MIT 自研大厅原生动态库插件（T1 Native ABI v1）。
//!
//! `plugin.toml` 声明 `runtime = "native"`；宿主 `NativeLoader` 校验 ABI 后：
//! - 若导出 `qexed_native_call`，以插件 ID `qexed.lobby.native` 注册 `RemoteService`；
//! - 设置 `QEXED_PLAY_EVENT_SERVICE=qexed.lobby.native` 即可把 `EventBatch`/`ActionBatch`
//!   中性外部桥接直接绑定到本动态库，不经 GPL `v4-compat` 进程。
//!
//! 本实现仅依赖主仓 MIT 的 `qexed_native_abi` 与 `qexed_plugin_api`，不复制 GPL 源码，
//! 不做任何 TCP/HTTP 连接（`Capabilities.net = false`），日志一律经 `host_api.log` 输出。

mod config;
mod config_bus;
mod dispatch;
mod hud;
mod placeholders;
mod proxy;
mod state;

use std::ffi::c_void;
use std::ptr;
use std::sync::Mutex;

use qexed_native_abi::{
    LOG_LEVEL_INFO, LOG_LEVEL_WARN, NATIVE_ABI_VERSION, NATIVE_ERR, NATIVE_OK, NativeHostApi,
    NativePluginInfo, slice_from_raw, str_from_raw, write_output,
};
use qexed_plugin_api::{DISPATCH_METHOD, EventBatch, ExternalPlayer};

use crate::config::{CONFIG_NAME, LobbyConfig};
use crate::config_bus::ConfigEventCache;
use crate::state::{LobbyState, PlayerSnapshot};

const ID: &[u8] = b"qexed.lobby.native";
const VERSION: &[u8] = b"0.1.0";
/// 单玩家待发动作上限，防止长时间无 dispatch 时内存增长。
const MAX_PENDING_PER_PLAYER: usize = 64;

/// 插件实例：宿主函数表、互斥保护的运行期状态与两段式输出缓存。
#[derive(Debug)]
struct LobbyInstance {
    host_api: NativeHostApi,
    state: Mutex<LobbyState>,
    /// 核心 `PluginConfigRead` 事件缓存（宿主事件桥注入，插件自身不读文件）。
    config_cache: ConfigEventCache,
    /// `call_output_two_phase` 会先以 `(null, 0)` 探测长度；缓存探测时的 dispatch 结果，
    /// 避免同一次调用重复派发事件（写入成功后即清除）。
    dispatch_cache: Mutex<Option<(Vec<u8>, Vec<u8>)>>,
}

/// 仅接受由 `qexed_native_create` 分配且宿主仍视为活跃的句柄；
/// 生命周期由 `qexed_native_abi` v1 契约保障（宿主在禁用/卸载后不再回调）。
fn instance(handle: *mut c_void) -> Option<&'static LobbyInstance> {
    if handle.is_null() {
        return None;
    }
    Some(unsafe { &*(handle.cast::<LobbyInstance>()) })
}

fn lock_state(inst: &LobbyInstance) -> std::sync::MutexGuard<'_, LobbyState> {
    inst.state.lock().unwrap_or_else(|err| err.into_inner())
}

fn log(api: &NativeHostApi, level: u8, text: &str) {
    unsafe { api.log(level, text) };
}

fn read_config(cache: &ConfigEventCache) -> Result<Vec<u8>, String> {
    cache.read_json(CONFIG_NAME)
}

/// 从核心 `PluginConfigRead` 事件缓存读取规范化 JSON 并应用到状态。
fn reload_config(inst: &LobbyInstance) -> bool {
    match read_config(&inst.config_cache) {
        Ok(bytes) => match LobbyConfig::from_core_json(&String::from_utf8_lossy(&bytes)) {
            Ok(config) => {
                lock_state(inst).apply_config(config, bytes);
                true
            }
            Err(err) => {
                log(&inst.host_api, LOG_LEVEL_WARN, &err);
                false
            }
        },
        Err(err) => {
            log(
                &inst.host_api,
                LOG_LEVEL_WARN,
                &format!("{err}; using safe defaults"),
            );
            false
        }
    }
}

/// 由玩家快照构造 HUD 渲染所需的最小 `ExternalPlayer` 视图。
fn snapshot_as_player(snap: &PlayerSnapshot) -> ExternalPlayer {
    ExternalPlayer {
        uuid: snap.uuid.clone(),
        username: snap.username.clone(),
        entity_id: 0,
        dimension: snap.dimension.clone(),
        language: snap.language.clone(),
        game_mode: 0,
        x: snap.x,
        y: snap.y,
        z: snap.z,
        yaw: 0.0,
        pitch: 0.0,
        on_ground: true,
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
    let inst = Box::into_raw(Box::new(LobbyInstance {
        host_api: api,
        state: Mutex::new(LobbyState::default()),
        config_cache: ConfigEventCache::new(std::str::from_utf8(ID).unwrap_or_default()),
        dispatch_cache: Mutex::new(None),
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

/// 必需符号：读取配置并初始化保护区域/NPC/HUD 脏标记。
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
            "[lobby] registered with config/lobby.toml"
        } else {
            "[lobby] registered with safe defaults (awaiting core PluginConfigRead)"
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
    let mut state = lock_state(inst);
    state.enabled = state.config.enable;
    NATIVE_OK
}

/// 必需符号：禁用并清空运行期状态与待发动作。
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
    log(&inst.host_api, LOG_LEVEL_INFO, "[lobby] unloaded");
    NATIVE_OK
}

/// 必需符号：释放实例并注销活跃句柄。
///
/// # Safety
/// `handle` 必须为 `qexed_native_create` 返回且尚未释放的实例。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_destroy(handle: *mut c_void) {
    if !handle.is_null() {
        drop(unsafe { Box::from_raw(handle.cast::<LobbyInstance>()) });
    }
}

/// 可选符号：内核 `Phase::PreTick`（默认 50ms/20 TPS）定时驱动。
///
/// 进展时间按 `delta_ms` 累加，不假设与 PlayWorld 的 40ms tick 同拍。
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

    // 配置热重载（仅当字节发生变化时解析）。
    if now.saturating_sub(state.last_config_poll_ms) >= state.config.config_poll_interval_ms {
        state.last_config_poll_ms = now;
        if let Ok(bytes) = read_config(&inst.config_cache)
            && bytes != state.config_raw
        {
            match LobbyConfig::from_core_json(&String::from_utf8_lossy(&bytes)) {
                Ok(config) => state.apply_config(config, bytes),
                Err(err) => log(&inst.host_api, LOG_LEVEL_WARN, &err),
            }
        }
    }

    // 周期性状态快照重算（聚合来自状态通道/E5 的覆盖值）。
    if now.saturating_sub(state.last_status_ms) >= state.config.status_refresh_interval_ms {
        state.refresh_snapshot();
    }

    // 保护区域与 NPC 全局动作（首次配置/热重载时标记脏）。
    if state.regions_dirty {
        state.regions_dirty = false;
        if state.config.guard.enable {
            let actions: Vec<_> = state
                .config
                .guard
                .regions
                .iter()
                .filter(|region| region.is_valid())
                .map(dispatch::guard_region_action)
                .collect();
            state.broadcast_pending.extend(actions);
        }
    }
    if state.npc_dirty {
        state.npc_dirty = false;
        if state.config.npc.upsert_on_join {
            let actions: Vec<_> = state
                .config
                .npc
                .entities
                .iter()
                .map(dispatch::npc_entity_action)
                .collect();
            state.broadcast_pending.extend(actions);
        }
    }

    // BossBar 重发式刷新与周期公告：排入各在线玩家的待发队列，
    // 在下一次该玩家的 dispatch 事件时刷出（现有 ABI 无主动推送通道）。
    let players: Vec<PlayerSnapshot> = state.players.values().cloned().collect();
    let boss_due = state.config.boss_bar.enable
        && (state.boss_dirty
            || now.saturating_sub(state.last_boss_ms) >= state.config.boss_bar.interval_ms);
    let announce_due = state.config.announcement.enable
        && now.saturating_sub(state.last_announce_ms) >= state.config.announcement.interval_ms;
    if boss_due {
        state.last_boss_ms = now;
        state.boss_dirty = false;
    }
    if announce_due {
        state.last_announce_ms = now;
    }
    for snap in &players {
        if state
            .pending
            .get(&snap.uuid)
            .is_some_and(|queue| queue.len() >= MAX_PENDING_PER_PLAYER)
        {
            continue;
        }
        let player = snapshot_as_player(snap);
        if boss_due
            && let Some(action) = hud::boss_bar_action(&state, &player)
        {
            state.queue_player(&snap.uuid, action);
        }
        if announce_due {
            for action in hud::announcement_actions(&state, &player) {
                state.queue_player(&snap.uuid, action);
            }
        }
    }
    if announce_due && !state.config.announcement.titles.is_empty() {
        state.announcement_cursor = state.announcement_cursor.wrapping_add(1);
    }
}

/// 可选符号：通用方法调用；`dispatch` 直接承载 `EventBatch -> ActionBatch`。
///
/// 支持方法：`dispatch` / `ping` / `state` / `reload`。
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
    let response: Result<Vec<u8>, i64> = match method {
        DISPATCH_METHOD => {
            let mut cache = inst
                .dispatch_cache
                .lock()
                .unwrap_or_else(|err| err.into_inner());
            let response = if cache.as_ref().is_some_and(|(cached_req, _)| cached_req == req) {
                cache.as_ref().map(|(_, bytes)| bytes.clone()).unwrap_or_default()
            } else {
                let batch = match EventBatch::from_json(req) {
                    Ok(batch) => batch,
                    Err(err) => {
                        log(&inst.host_api, LOG_LEVEL_WARN, &err);
                        return NATIVE_ERR;
                    }
                };
                let bytes = dispatch::dispatch_batch(&mut lock_state(inst), batch).to_json();
                *cache = Some((req.to_vec(), bytes.clone()));
                bytes
            };
            drop(cache);
            let written = unsafe { write_output(&response, out_ptr, out_cap) };
            if written >= 0 && !out_ptr.is_null() {
                *inst
                    .dispatch_cache
                    .lock()
                    .unwrap_or_else(|err| err.into_inner()) = None;
            }
            return written;
        }
        "ping" => Ok(b"pong".to_vec()),
        "state" => {
            let state = lock_state(inst);
            let value = serde_json::json!({
                "id": std::str::from_utf8(ID).unwrap_or_default(),
                "enabled": state.enabled,
                "ticks": state.ticks,
                "reloads": state.reloads,
                "config_loaded": state.config_loaded,
                "players": state.players.len(),
                "pending": state.pending.values().map(Vec::len).sum::<usize>(),
                "broadcast_pending": state.broadcast_pending.len(),
                "online_servers": state.snapshot.online_servers,
                "total_servers": state.snapshot.total_servers,
                "now_ms": state.now_ms,
            });
            Ok(value.to_string().into_bytes())
        }
        "reload" => {
            if reload_config(inst) {
                Ok(b"ok".to_vec())
            } else {
                Err(NATIVE_ERR)
            }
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
            Some(("qexed.lobby.native", "0.1.0"))
        );
    }
}
