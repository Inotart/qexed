//! MIT 许可的动态库插件示例（T1 `qexed_native_abi` v1）。
//!
//! 仅依赖 `qexed_native_abi`（core-only）与 `serde_json`，不链接宿主 crate，
//! 证明任何符合 T1 ABI v1 的 `cdylib` 均可被 `qexed_dylib_host` 直接加载。
//!
//! - 导出 8 个必需符号与可选 `tick`/`call`/`entity_tick_batch`/`generate_chunk`；
//! - `create` 经 `NativeHostApi.register_command` 注册 `dylibdemo` 命令，并经
//!   `NativeHostApi.call_service` 声明订阅 `tick` / `custom_ping`；
//! - `register` 通过 Host ABI 访问在线玩家、大厅状态、玩家消息、BossBar 与配置读写；
//! - `qexed_native_call` 支持 `dispatch`（`EventBatch` JSON → `ActionBatch` JSON）、
//!   `health`、`state`、`ping`、`host_call`；
//! - 所有日志经 `NativeHostApi.log` 输出，不使用打印宏。

use std::ffi::c_void;
use std::ptr;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use qexed_native_abi::{
    LOG_LEVEL_INFO, NATIVE_ABI_VERSION, NATIVE_ERR, NATIVE_OK, NativeEntityState, NativeHostApi,
    NativePluginInfo, call_output_two_phase, slice_from_raw, str_from_raw, write_output,
};

const ID: &[u8] = b"qexed.dylib.demo";
const VERSION: &[u8] = b"0.1.0";

/// 宿主扩展服务名（经 `NativeHostApi.call_service` 路由，见 `qexed_dylib_host::abi`）。
const HOST_SERVICE_EVENTS: &str = "qexed.host.events";
const HOST_SERVICE_PLAYERS: &str = "qexed.host.players";
const HOST_SERVICE_LOBBY: &str = "qexed.host.lobby";
const HOST_SERVICE_MESSAGE: &str = "qexed.host.message";
const HOST_SERVICE_BOSSBAR: &str = "qexed.host.bossbar";
const HOST_SERVICE_STATUS: &str = "qexed.host.status";

#[derive(Debug)]
struct DemoState {
    phase: &'static str,
    loads: u32,
    unloads: u32,
    ticks: u64,
    events: Vec<String>,
    subscriptions: Vec<String>,
    host_calls: Vec<String>,
    online_players: String,
    lobby_state: String,
    config_read: String,
}

impl Default for DemoState {
    fn default() -> Self {
        Self {
            phase: "created",
            loads: 0,
            unloads: 0,
            ticks: 0,
            events: Vec::new(),
            subscriptions: Vec::new(),
            host_calls: Vec::new(),
            online_players: String::new(),
            lobby_state: String::new(),
            config_read: String::new(),
        }
    }
}

fn state() -> &'static Arc<Mutex<DemoState>> {
    static STATE: OnceLock<Arc<Mutex<DemoState>>> = OnceLock::new();
    STATE.get_or_init(|| Arc::new(Mutex::new(DemoState::default())))
}

fn lock_state() -> MutexGuard<'static, DemoState> {
    state().lock().unwrap_or_else(|err| err.into_inner())
}

struct DemoInstance {
    api: NativeHostApi,
}

/// # Safety
/// `handle` 必须为 `qexed_native_create` 返回且尚未 destroy 的活跃实例。
unsafe fn instance(handle: *mut c_void) -> Option<&'static DemoInstance> {
    if handle.is_null() {
        return None;
    }
    Some(unsafe { &*(handle.cast::<DemoInstance>()) })
}

fn log_info(api: &NativeHostApi, message: &str) {
    if let Some(log) = api.log {
        unsafe { log(LOG_LEVEL_INFO, message.as_ptr(), message.len()) };
    }
}

fn call_host_service(
    api: &NativeHostApi,
    service: &str,
    method: &str,
    request: &[u8],
) -> Result<Vec<u8>, i64> {
    let Some(call_service) = api.call_service else {
        return Err(NATIVE_ERR);
    };
    let response = unsafe {
        call_output_two_phase(|out, cap| {
            call_service(
                api.user_data,
                service.as_ptr(),
                service.len(),
                method.as_ptr(),
                method.len(),
                request.as_ptr(),
                request.len(),
                out,
                cap,
            )
        })
    }?;
    lock_state()
        .host_calls
        .push(format!("{service}.{method}"));
    Ok(response)
}

fn write_config(api: &NativeHostApi, path: &str, data: &[u8]) -> i32 {
    let Some(write) = api.config_write else {
        return -1;
    };
    unsafe {
        write(
            api.user_data,
            path.as_ptr(),
            path.len(),
            data.as_ptr(),
            data.len(),
        )
    }
}

fn read_config(api: &NativeHostApi, path: &str) -> Result<Vec<u8>, i64> {
    let Some(read) = api.config_read else {
        return Err(NATIVE_ERR);
    };
    unsafe {
        call_output_two_phase(|out, cap| {
            read(api.user_data, path.as_ptr(), path.len(), out, cap)
        })
    }
}

fn state_json(args: Option<&str>) -> Vec<u8> {
    let guard = lock_state();
    let mut value = serde_json::json!({
        "phase": guard.phase,
        "loads": guard.loads,
        "unloads": guard.unloads,
        "ticks": guard.ticks,
        "events": guard.events,
        "subscriptions": guard.subscriptions,
        "host_calls": guard.host_calls,
        "online_players": guard.online_players,
        "lobby_state": guard.lobby_state,
        "config_read": guard.config_read,
    });
    if let Some(args) = args {
        value["args"] = serde_json::Value::String(args.to_string());
    }
    serde_json::to_vec(&value).unwrap_or_default()
}

/// 必需符号：ABI 版本。
///
/// # Safety
/// 遵循 ABI v1；无参数且无副作用。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_abi_version() -> u32 {
    NATIVE_ABI_VERSION
}

/// 必需符号：静态描述信息。
///
/// # Safety
/// 遵循 ABI v1；返回的指针指向静态内存，调用方不得释放。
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

/// 必需符号：创建实例、注册命令与声明事件订阅。
///
/// # Safety
/// `host_api` 必须指向由宿主提供且在插件生命周期内有效的 [`NativeHostApi`]。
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
    *lock_state() = DemoState::default();
    let Some(register_command) = api.register_command else {
        return ptr::null_mut();
    };
    let name = b"dylibdemo";
    let desc = b"dynamic library demo command";
    let code = unsafe {
        register_command(
            api.user_data,
            name.as_ptr(),
            name.len(),
            desc.as_ptr(),
            desc.len(),
            demo_command,
            ptr::null_mut(),
        )
    };
    if code != NATIVE_OK {
        return ptr::null_mut();
    }
    for event in [b"tick".as_slice(), b"custom_ping".as_slice()] {
        if call_host_service(&api, HOST_SERVICE_EVENTS, "subscribe", event).is_err() {
            return ptr::null_mut();
        }
        lock_state()
            .subscriptions
            .push(String::from_utf8_lossy(event).into_owned());
    }
    // 宿主健康检查通过 ABI v1 既有 call_service 通道可用。
    let _ = call_host_service(&api, HOST_SERVICE_STATUS, "health", b"{}");
    Box::into_raw(Box::new(DemoInstance { api })).cast::<c_void>()
}

/// 必需符号：完成注册，访问宿主扩展服务与插件配置目录。
///
/// # Safety
/// `handle` 必须为 `qexed_native_create` 返回的活跃实例。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_register(handle: *mut c_void) -> i32 {
    let Some(inst) = (unsafe { instance(handle) }) else {
        return -1;
    };
    {
        let mut guard = lock_state();
        guard.phase = "registered";
        guard.loads += 1;
    }
    log_info(&inst.api, "dylib demo registered");
    let _ = write_config(&inst.api, "state.txt", b"phase=registered\n");
    if let Ok(bytes) = read_config(&inst.api, "state.txt") {
        lock_state().config_read = String::from_utf8_lossy(&bytes).into_owned();
    }
    if let Ok(bytes) = call_host_service(&inst.api, HOST_SERVICE_PLAYERS, "online_players", b"{}") {
        lock_state().online_players = String::from_utf8_lossy(&bytes).into_owned();
    }
    if let Ok(bytes) = call_host_service(&inst.api, HOST_SERVICE_LOBBY, "state", b"{}") {
        lock_state().lobby_state = String::from_utf8_lossy(&bytes).into_owned();
    }
    let _ = call_host_service(
        &inst.api,
        HOST_SERVICE_MESSAGE,
        "send_player_message",
        br#"{"player":"Alice","message":"greetings from dylib"}"#,
    );
    let _ = call_host_service(
        &inst.api,
        HOST_SERVICE_BOSSBAR,
        "set_boss_bar",
        br#"{"id":"dylib_demo","spec":{"title":"demo"}}"#,
    );
    NATIVE_OK
}

/// 必需符号：启用。
///
/// # Safety
/// `handle` 必须为活跃实例。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_enable(handle: *mut c_void) -> i32 {
    if unsafe { instance(handle) }.is_none() {
        return -1;
    }
    lock_state().phase = "enabled";
    NATIVE_OK
}

/// 必需符号：禁用。
///
/// # Safety
/// `handle` 必须为活跃实例。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_disable(handle: *mut c_void) -> i32 {
    if unsafe { instance(handle) }.is_none() {
        return -1;
    }
    lock_state().phase = "disabled";
    NATIVE_OK
}

/// 必需符号：卸载（写标记文件供热卸载断言）。
///
/// # Safety
/// `handle` 必须为活跃实例。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_unload(handle: *mut c_void) -> i32 {
    let Some(inst) = (unsafe { instance(handle) }) else {
        return -1;
    };
    {
        let mut guard = lock_state();
        guard.phase = "unloaded";
        guard.unloads += 1;
    }
    let _ = write_config(&inst.api, "unloaded.txt", b"unloaded");
    NATIVE_OK
}

/// 必需符号：释放实例。
///
/// # Safety
/// `handle` 必须为 `qexed_native_create` 返回且尚未释放的实例；重复释放未定义。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_destroy(handle: *mut c_void) {
    if !handle.is_null() {
        drop(unsafe { Box::from_raw(handle.cast::<DemoInstance>()) });
    }
}

/// 可选符号：每 tick 累计计数。
///
/// # Safety
/// `handle` 必须为活跃实例。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_tick(handle: *mut c_void, tick: u64, _delta_ms: u32) {
    if unsafe { instance(handle) }.is_none() {
        return;
    }
    let mut guard = lock_state();
    guard.ticks = tick + 1;
    guard.phase = "ticking";
}

/// 可选符号：通用方法调用。
///
/// 支持 `dispatch` / `health` / `state` / `ping` / `host_call` / `fail`。
///
/// # Safety
/// `handle` 必须为活跃实例；输入/输出指针须遵守 ABI v1 两段式缓冲约定。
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
    let Some(inst) = (unsafe { instance(handle) }) else {
        return NATIVE_ERR;
    };
    let Some(method) = (unsafe { str_from_raw(method_ptr, method_len) }) else {
        return NATIVE_ERR;
    };
    let Some(req) = (unsafe { slice_from_raw(req_ptr, req_len) }) else {
        return NATIVE_ERR;
    };
    let response: Result<Vec<u8>, i64> = (|| -> Result<Vec<u8>, i64> {
        match method {
            "dispatch" => {
                let batch: serde_json::Value =
                    serde_json::from_slice(req).map_err(|_| NATIVE_ERR)?;
                let events = batch
                    .get("events")
                    .and_then(serde_json::Value::as_array)
                    .ok_or(NATIVE_ERR)?;
                let actions: Vec<serde_json::Value> = events
                    .iter()
                    .enumerate()
                    .map(|(index, _)| {
                        let data = format!("dylib_demo:{index}").into_bytes();
                        serde_json::json!({
                            "SendPluginMessage": {
                                "channel": "qexed:dylib_demo",
                                "data": data,
                            }
                        })
                    })
                    .collect();
                lock_state().events.push(format!("dispatch:{}", events.len()));
                serde_json::to_vec(&serde_json::json!({ "actions": actions }))
                    .map_err(|_| NATIVE_ERR)
            }
            "health" => {
                let guard = lock_state();
                serde_json::to_vec(&serde_json::json!({
                    "ok": true,
                    "abi_version": NATIVE_ABI_VERSION,
                    "phase": guard.phase,
                    "loads": guard.loads,
                    "unloads": guard.unloads,
                }))
                .map_err(|_| NATIVE_ERR)
            }
            "state" => Ok(state_json(None)),
            "ping" => Ok(b"pong".to_vec()),
            "host_call" => {
                let text = std::str::from_utf8(req).map_err(|_| NATIVE_ERR)?;
                let (service, rest) = text.split_once('\n').ok_or(NATIVE_ERR)?;
                let (method, payload) = rest.split_once('\n').ok_or(NATIVE_ERR)?;
                call_host_service(&inst.api, service, method, payload.as_bytes())
            }
            "fail" => Err(NATIVE_ERR),
            _ => Err(NATIVE_ERR),
        }
    })();
    match response {
        Ok(bytes) => unsafe { write_output(&bytes, out_ptr, out_cap) },
        Err(code) => code,
    }
}

/// 可选符号：批量实体行为（`pos[1] += 1.0`、`yaw += 1.0`）。
///
/// # Safety
/// `entities_ptr` 必须在 `len > 0` 时指向 `len` 个可读写的 [`NativeEntityState`]。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_entity_tick_batch(
    _handle: *mut c_void,
    entities_ptr: *mut NativeEntityState,
    len: usize,
) {
    if entities_ptr.is_null() || len == 0 {
        return;
    }
    let entities = unsafe { std::slice::from_raw_parts_mut(entities_ptr, len) };
    for entity in entities {
        entity.pos[1] += 1.0;
        entity.yaw += 1.0;
    }
}

/// 可选符号：生成示例区块载荷 `DYLIB_CHUNK:<x>:<z>`。
///
/// # Safety
/// `handle` 必须为活跃实例；输出缓冲须遵守 ABI v1 两段式约定。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_generate_chunk(
    handle: *mut c_void,
    _seed: i64,
    _dim_ptr: *const u8,
    _dim_len: usize,
    x: i32,
    z: i32,
    out_ptr: *mut u8,
    out_cap: usize,
) -> i64 {
    if unsafe { instance(handle) }.is_none() {
        return NATIVE_ERR;
    }
    let payload = format!("DYLIB_CHUNK:{x}:{z}").into_bytes();
    unsafe { write_output(&payload, out_ptr, out_cap) }
}

unsafe extern "C" fn demo_command(
    _user_data: *mut c_void,
    args_ptr: *const u8,
    args_len: usize,
    out_ptr: *mut u8,
    out_cap: usize,
) -> i64 {
    let args = unsafe { str_from_raw(args_ptr, args_len) }.unwrap_or("");
    let body = state_json(Some(args));
    unsafe { write_output(&body, out_ptr, out_cap) }
}
