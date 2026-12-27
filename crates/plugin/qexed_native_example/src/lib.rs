//! `qexed_native_example`：T1 原生 `cdylib` 示例插件（ABI v1）。
//!
//! 导出全部必需符号及可选 `tick`/`call`/`entity_tick_batch`/`generate_chunk`，
//! 用于验证宿主加载、校验、宿主回调、远程服务、区块源与批量实体行为。
//! 插件不直接打印任何内容，日志一律经 `NativeHostApi.log` 输出。

use std::ffi::c_void;
use std::ptr;
use std::sync::{Mutex, OnceLock};

use qexed_native_abi::{
    NATIVE_ABI_VERSION, NATIVE_ERR, NATIVE_OK, NativeEntityState, NativeHostApi,
    NativePluginInfo, call_output_two_phase, str_from_raw, write_output,
};

const ID: &[u8] = b"qexed.native.example";
const VERSION: &[u8] = b"0.1.0";

#[derive(Debug)]
struct ExampleState {
    phase: &'static str,
    ticks: u64,
    config_writes: u32,
    config_reads: u32,
    commands_registered: u32,
    register_tick_calls: u64,
}

impl Default for ExampleState {
    fn default() -> Self {
        Self {
            phase: "created",
            ticks: 0,
            config_writes: 0,
            config_reads: 0,
            commands_registered: 0,
            register_tick_calls: 0,
        }
    }
}

fn state() -> &'static Mutex<ExampleState> {
    static STATE: OnceLock<Mutex<ExampleState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(ExampleState::default()))
}

fn lock_state() -> std::sync::MutexGuard<'static, ExampleState> {
    state().lock().unwrap_or_else(|err| err.into_inner())
}

struct ExampleInstance {
    host_api: NativeHostApi,
}

fn instance(handle: *mut c_void) -> Option<&'static ExampleInstance> {
    if handle.is_null() {
        return None;
    }
    Some(unsafe { &*(handle.cast::<ExampleInstance>()) })
}

fn log_info(api: &NativeHostApi, message: &str) {
    if let Some(log) = api.log {
        unsafe { log(qexed_native_abi::LOG_LEVEL_INFO, message.as_ptr(), message.len()) };
    }
}

fn write_config(api: &NativeHostApi, path: &str, data: &[u8]) -> i32 {
    let Some(write) = api.config_write else {
        return -1;
    };
    let code = unsafe {
        write(
            api.user_data,
            path.as_ptr(),
            path.len(),
            data.as_ptr(),
            data.len(),
        )
    };
    if code == NATIVE_OK {
        lock_state().config_writes += 1;
    }
    code
}

fn read_config(api: &NativeHostApi, path: &str) -> Result<Vec<u8>, i64> {
    let Some(read) = api.config_read else {
        return Err(NATIVE_ERR);
    };
    let bytes = unsafe {
        call_output_two_phase(|out, cap| {
            read(api.user_data, path.as_ptr(), path.len(), out, cap)
        })
    }?;
    lock_state().config_reads += 1;
    Ok(bytes)
}

/// 必需符号：ABI 版本。
///
/// # Safety
/// 遵循 `qexed_native_abi` v1 调用约定；无参数且无副作用。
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

/// 必需符号：创建实例并拷贝宿主函数表。
///
/// # Safety
/// `host_api` 必须指向有效的 [`NativeHostApi`]，且宿主上下文在插件生命周期内有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_create(host_api: *const NativeHostApi) -> *mut c_void {
    if host_api.is_null() {
        return ptr::null_mut();
    }
    let api = unsafe { *host_api };
    if api.abi_version != NATIVE_ABI_VERSION {
        return ptr::null_mut();
    }
    lock_state().phase = "created";
    let instance = ExampleInstance { host_api: api };
    Box::into_raw(Box::new(instance)).cast::<c_void>()
}

/// 必需符号：注册命令、tick 回调与初始状态文件。
///
/// # Safety
/// `handle` 必须为 `qexed_native_create` 返回且尚未 destroy 的活跃实例。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_register(handle: *mut c_void) -> i32 {
    let Some(inst) = instance(handle) else {
        return -1;
    };
    {
        let mut guard = lock_state();
        guard.phase = "registered";
        guard.commands_registered = 0;
    }
    log_info(&inst.host_api, "native example registered");
    if let Some(register_command) = inst.host_api.register_command {
        let code = unsafe {
            register_command(
                inst.host_api.user_data,
                b"nativeping".as_ptr(),
                b"nativeping".len(),
                b"Native plugin ping command".as_ptr(),
                b"Native plugin ping command".len(),
                native_ping_command,
                ptr::null_mut(),
            )
        };
        if code == NATIVE_OK {
            lock_state().commands_registered += 1;
        }
    }
    if let Some(register_tick) = inst.host_api.register_tick {
        unsafe {
            register_tick(inst.host_api.user_data, 50, host_tick_callback, ptr::null_mut());
        }
    }
    // 能力允许时写入初始状态文件；能力被拒绝时不阻断注册。
    let _ = write_config(&inst.host_api, "state.txt", b"phase=registered\n");
    NATIVE_OK
}

/// 必需符号：启用。
///
/// # Safety
/// `handle` 必须为 `qexed_native_create` 返回的活跃实例。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_enable(handle: *mut c_void) -> i32 {
    if instance(handle).is_none() {
        return -1;
    }
    lock_state().phase = "enabled";
    NATIVE_OK
}

/// 必需符号：禁用。
///
/// # Safety
/// `handle` 必须为 `qexed_native_create` 返回的活跃实例。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_disable(handle: *mut c_void) -> i32 {
    if instance(handle).is_none() {
        return -1;
    }
    lock_state().phase = "disabled";
    NATIVE_OK
}

/// 必需符号：卸载（写标记文件供生命周期断言）。
///
/// # Safety
/// `handle` 必须为 `qexed_native_create` 返回的活跃实例。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_unload(handle: *mut c_void) -> i32 {
    let Some(inst) = instance(handle) else {
        return -1;
    };
    lock_state().phase = "unloaded";
    let _ = write_config(&inst.host_api, "unloaded.txt", b"unloaded");
    NATIVE_OK
}

/// 必需符号：释放实例。
///
/// # Safety
/// `handle` 必须为 `qexed_native_create` 返回且尚未释放的实例；重复释放未定义。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_destroy(handle: *mut c_void) {
    if !handle.is_null() {
        drop(unsafe { Box::from_raw(handle.cast::<ExampleInstance>()) });
    }
}

/// 可选符号：每 tick 调用，累计 tick 计数。
///
/// # Safety
/// `handle` 必须为活跃实例；`tick`/`delta_ms` 由宿主提供。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qexed_native_tick(handle: *mut c_void, tick: u64, _delta_ms: u32) {
    if instance(handle).is_none() {
        return;
    }
    let mut guard = lock_state();
    guard.ticks = tick + 1;
    guard.phase = "ticking";
}

/// 可选符号：通用方法调用。
///
/// 支持方法：`ping` / `state` / `echo` / `write_config` / `read_config` /
/// `call_service` / `fail`。`call_service` 入参格式为 `service\nmethod\npayload`。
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
    let Some(inst) = instance(handle) else {
        return NATIVE_ERR;
    };
    let Some(method) = (unsafe { str_from_raw(method_ptr, method_len) }) else {
        return NATIVE_ERR;
    };
    let Some(req) = (unsafe { qexed_native_abi::slice_from_raw(req_ptr, req_len) }) else {
        return NATIVE_ERR;
    };
    let response: Result<Vec<u8>, i64> = (|| -> Result<Vec<u8>, i64> {
        match method {
            "ping" => Ok(b"pong".to_vec()),
            "state" => {
                let guard = lock_state();
                Ok(format!(
                    "phase={};ticks={};config_writes={};config_reads={};commands={};register_tick_calls={}",
                    guard.phase,
                    guard.ticks,
                    guard.config_writes,
                    guard.config_reads,
                    guard.commands_registered,
                    guard.register_tick_calls
                )
                .into_bytes())
            }
            "echo" => Ok(req.to_vec()),
            "write_config" => {
                let text = std::str::from_utf8(req).map_err(|_| NATIVE_ERR)?;
                let (path, content) = text.split_once('\n').ok_or(NATIVE_ERR)?;
                let code = write_config(&inst.host_api, path, content.as_bytes());
                if code == NATIVE_OK {
                    Ok(b"ok".to_vec())
                } else {
                    Err(NATIVE_ERR)
                }
            }
            "read_config" => {
                let path = std::str::from_utf8(req).unwrap_or("state.txt");
                let path = if path.is_empty() { "state.txt" } else { path };
                read_config(&inst.host_api, path)
            }
            "call_service" => {
                let text = std::str::from_utf8(req).map_err(|_| NATIVE_ERR)?;
                let (service, rest) = text.split_once('\n').ok_or(NATIVE_ERR)?;
                let (method, payload) = rest.split_once('\n').ok_or(NATIVE_ERR)?;
                let call_service = inst.host_api.call_service.ok_or(NATIVE_ERR)?;
                unsafe {
                    call_output_two_phase(|out, cap| {
                        call_service(
                            inst.host_api.user_data,
                            service.as_ptr(),
                            service.len(),
                            method.as_ptr(),
                            method.len(),
                            payload.as_ptr(),
                            payload.len(),
                            out,
                            cap,
                        )
                    })
                }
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

/// 可选符号：一次批量处理所有实体（`pos[1] += 1.0`，`yaw += 1.0`）。
///
/// # Safety
/// `entities_ptr` 必须在 `len > 0` 时指向 `len` 个可读写的 [`NativeEntityState`]；
/// 该导出无状态，允许 `handle` 为空。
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

/// 可选符号：生成示例区块载荷 `NATIVE_CHUNK:<x>:<z>`。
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
    if instance(handle).is_none() {
        return NATIVE_ERR;
    }
    let payload = format!("NATIVE_CHUNK:{x}:{z}").into_bytes();
    unsafe { write_output(&payload, out_ptr, out_cap) }
}

unsafe extern "C" fn native_ping_command(
    _user_data: *mut c_void,
    args_ptr: *const u8,
    args_len: usize,
    out_ptr: *mut u8,
    out_cap: usize,
) -> i64 {
    let Some(args) = (unsafe { str_from_raw(args_ptr, args_len) }) else {
        return NATIVE_ERR;
    };
    let payload = format!("pong:{args}").into_bytes();
    unsafe { write_output(&payload, out_ptr, out_cap) }
}

unsafe extern "C" fn host_tick_callback(_user_data: *mut c_void, _tick: u64, _delta_ms: u32) {
    lock_state().register_tick_calls += 1;
}
