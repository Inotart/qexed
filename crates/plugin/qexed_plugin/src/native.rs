//! T1 原生 `cdylib` 插件加载器与宿主包装（`runtime = "native"`）。
//!
//! # ABI v1 加载流程
//! 1. 发现：扫描 `<plugins_dir>/*/plugin.toml`，仅接管 `runtime = "native"`；
//!    声明 native 但清单非法的目录只记录一次失败（与 [`crate::process::ProcessLoader`]
//!    及 [`crate::loader::StaticLoader`] 互斥）。
//! 2. 入口解析：`entry` 相对插件目录（或绝对路径），依次尝试原样、补平台后缀
//!    （Windows `.dll` / Linux `.so` / macOS `.dylib`）、Unix `lib` 前缀 + 后缀。
//! 3. 校验：`qexed_native_abi_version() == NATIVE_ABI_VERSION`；
//!    `qexed_native_describe` 返回有效 UTF-8 的 id/version 且 id 与 `manifest.id` 一致；
//!    必需符号 `create`/`register`/`enable`/`disable`/`unload`/`destroy` 齐全。
//! 4. 生命周期：`create(host_api)` → `register(handle)` → `enable` → tick/call/...
//!    → `disable` → `unload` → `destroy`。
//!
//! # 不 dlclose
//! 动态库句柄存入进程级缓存且永不释放，禁用/卸载只调用插件的 `unload`/`destroy`；
//! 因此同一路径的库可重复加载（重载创建新实例）而不会触发 `dlclose` 后的代码页失效。
//!
//! # Tick 优先级
//! 若库导出 `qexed_native_tick`，宿主注册一个 `Phase::PreTick` 系统每 tick 调用它，
//! 并记录 [`qexed_kernel::PluginBudget`]；否则消费插件在 `register` 期间通过
//! `host.register_tick` 提交的回调请求（每 tick 按 `interval_ms` 节流）。两者不会重复注册。

use std::ffi::c_void;
use std::path::{Component, Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use libloading::Library;
use qexed_kernel::{
    ChunkSource, EngineMode, EntityBehavior, EntityState, KernelError, Phase, Plugin, PluginBudget,
    PluginContext, PluginId, PluginPaths, PluginRuntime, RawId, SystemDescriptor,
};
use qexed_native_abi::{
    NATIVE_ABI_VERSION, NATIVE_ERR, NATIVE_OK, NativeAbiVersionFn,
    NativeCallFn, NativeCommandCallbackFn, NativeCreateFn, NativeDescribeFn, NativeDestroyFn,
    NativeEntityState, NativeEntityTickBatchFn, NativeGenerateChunkFn, NativeHostApi,
    NativeLifecycleFn, NativeTickCallbackFn, NativeTickFn, SYM_ABI_VERSION, SYM_CALL, SYM_CREATE, SYM_DESCRIBE,
    SYM_DESTROY, SYM_DISABLE, SYM_ENABLE, SYM_ENTITY_TICK_BATCH, SYM_GENERATE_CHUNK, SYM_REGISTER,
    SYM_TICK, SYM_UNLOAD, call_output_two_phase, describe_strings, str_from_raw,
    write_output,
};
use qexed_sdk_core::{CoreSdk, RemoteService, ServerCommand};

use crate::loader::{Discovery, LoadFailure, PluginCandidate, PluginLoader, PluginSource};

/// 进程级动态库缓存：保留 `Library` 句柄，永不 `dlclose`。
static NATIVE_LIBRARIES: OnceLock<Mutex<Vec<Library>>> = OnceLock::new();

fn keep_library(library: Library) {
    NATIVE_LIBRARIES
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .push(library);
}

/// 插件导出的 ABI v1 符号集合（由 [`libloading::Library`] 读取并复制为裸函数指针）。
#[derive(Debug, Clone, Copy)]
struct NativeSymbols {
    abi_version: NativeAbiVersionFn,
    describe: NativeDescribeFn,
    create: NativeCreateFn,
    register: NativeLifecycleFn,
    enable: NativeLifecycleFn,
    disable: NativeLifecycleFn,
    unload: NativeLifecycleFn,
    destroy: NativeDestroyFn,
    tick: Option<NativeTickFn>,
    call: Option<NativeCallFn>,
    entity_tick_batch: Option<NativeEntityTickBatchFn>,
    generate_chunk: Option<NativeGenerateChunkFn>,
}

// SAFETY: 动态库句柄被进程级缓存永久保留，函数指针始终有效；
// 所有调用约定均为 `extern "C"`，宿主串行化插件调用（仅宿主线程/受控回调）。
unsafe impl Send for NativeSymbols {}
unsafe impl Sync for NativeSymbols {}

/// 不透明插件句柄包装（仅用于跨 FFI 传递）。
#[derive(Debug, Clone, Copy)]
struct NativeHandle(*mut c_void);

// SAFETY: 句柄由插件 `create` 分配、`destroy` 释放；宿主保证调用顺序与生命周期，
// 且不会在 `destroy` 之后继续使用句柄。
unsafe impl Send for NativeHandle {}
unsafe impl Sync for NativeHandle {}

/// 将内核实体状态转换为 ABI 兼容的 C 结构体。
#[must_use]
pub fn to_native_entity(state: &EntityState) -> NativeEntityState {
    NativeEntityState {
        entity_id: state.entity_id,
        type_raw_id: state.type_raw_id.as_u32(),
        pos: state.pos,
        yaw: state.yaw,
        pitch: state.pitch,
        alive: u8::from(state.alive),
    }
}

/// 将 ABI C 结构体还原为内核实体状态。
#[must_use]
pub fn from_native_entity(state: NativeEntityState) -> EntityState {
    EntityState {
        entity_id: state.entity_id,
        type_raw_id: RawId(state.type_raw_id),
        pos: state.pos,
        yaw: state.yaw,
        pitch: state.pitch,
        alive: state.alive != 0,
    }
}

/// 宿主回调注册请求（插件在 `create`/`register` 期间提交，由宿主在 `on_register` 落实）。
enum NativeRegistration {
    Command(RegisteredCommand),
    Tick {
        interval_ms: u32,
        callback: NativeTickCallbackFn,
        user_data: NativeHandle,
    },
}

struct RegisteredCommand {
    name: String,
    description: String,
    callback: NativeCommandCallbackFn,
    user_data: NativeHandle,
}

/// 宿主侧的插件上下文（地址固定，通过 `NativeHostApi.user_data` 传给插件）。
struct NativeHostState {
    id: PluginId,
    core: CoreSdk,
    paths: PluginPaths,
    capabilities: qexed_kernel::Capabilities,
    registrations: Mutex<Vec<NativeRegistration>>,
    /// 当前插件是否活跃；`disable`/`unload` 后清空，防止回调访问已销毁实例。
    active: AtomicBool,
}

fn host_api_for(state: &Arc<NativeHostState>) -> NativeHostApi {
    let mut api = NativeHostApi::new(
        Arc::as_ptr(state)
            .cast::<c_void>()
            .cast_mut(),
    );
    api.log = Some(host_log);
    api.config_read = Some(host_config_read);
    api.config_write = Some(host_config_write);
    api.call_service = Some(host_call_service);
    api.register_command = Some(host_register_command);
    api.register_tick = Some(host_register_tick);
    api
}

/// # Safety
/// `user_data` 必须指向仍由 `Arc` 持有的 [`NativeHostState`]。
unsafe fn host_state<'a>(user_data: *mut c_void) -> Option<&'a NativeHostState> {
    if user_data.is_null() {
        return None;
    }
    Some(unsafe { &*(user_data.cast::<NativeHostState>()) })
}

unsafe extern "C" fn host_log(level: u8, ptr: *const u8, len: usize) {
    if level > qexed_native_abi::LOG_LEVEL_TRACE {
        return;
    }
    let Some(text) = (unsafe { str_from_raw(ptr, len) }) else {
        return;
    };
    // 日志回调不携带 user_data，使用最近注册/启用的 native 插件 id 前缀。
    let prefix = LAST_LOG_ID
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .clone()
        .unwrap_or_else(|| "unknown".to_string());
    match level {
        qexed_native_abi::LOG_LEVEL_ERROR => {
            log::error!(target: "qexed_native", "[native:{prefix}] {text}")
        }
        qexed_native_abi::LOG_LEVEL_WARN => {
            log::warn!(target: "qexed_native", "[native:{prefix}] {text}")
        }
        qexed_native_abi::LOG_LEVEL_INFO => {
            log::info!(target: "qexed_native", "[native:{prefix}] {text}")
        }
        qexed_native_abi::LOG_LEVEL_DEBUG => {
            log::debug!(target: "qexed_native", "[native:{prefix}] {text}")
        }
        qexed_native_abi::LOG_LEVEL_TRACE => {
            log::trace!(target: "qexed_native", "[native:{prefix}] {text}")
        }
        _ => {}
    }
}

/// 日志回调不携带 `user_data`；记录当前活跃 native 插件 id 供日志前缀使用。
static LAST_LOG_ID: OnceLock<Mutex<Option<String>>> = OnceLock::new();

fn set_active_log_id(id: &PluginId) {
    *LAST_LOG_ID
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|err| err.into_inner()) = Some(id.as_str().to_string());
}

/// 配置路径白名单校验：仅允许相对路径、禁止 NUL/反斜杠/`..`/绝对路径。
fn safe_config_rel(path: &str) -> Option<PathBuf> {
    if path.is_empty() || path.contains('\0') || path.contains('\\') {
        return None;
    }
    let raw = Path::new(path);
    if raw.is_absolute() {
        return None;
    }
    let mut out = PathBuf::new();
    for component in raw.components() {
        match component {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }
    if out.as_os_str().is_empty() {
        return None;
    }
    Some(out)
}

/// 能力检查的规范化路径：相对路径 `foo/bar.txt` 对应能力路径 `config/foo/bar.txt`。
fn capability_path(rel: &Path) -> String {
    format!("config/{}", rel.to_string_lossy().replace('\\', "/"))
}

fn resolve_config_file(
    state: &NativeHostState,
    path_ptr: *const u8,
    path_len: usize,
    write: bool,
) -> Option<PathBuf> {
    let raw = unsafe { str_from_raw(path_ptr, path_len) }?;
    let rel = safe_config_rel(raw)?;
    let capability = capability_path(&rel);
    let allowed = if write {
        state.capabilities.allows_fs_write(&capability)
    } else {
        state.capabilities.allows_fs_read(&capability)
    };
    if !allowed {
        log::warn!(target: "qexed_native", "[native:{}] config {} denied for `{capability}`", state.id, if write { "write" } else { "read" });
        return None;
    }
    Some(state.paths.config_dir().join(rel))
}

unsafe extern "C" fn host_config_read(
    user_data: *mut c_void,
    path_ptr: *const u8,
    path_len: usize,
    out_ptr: *mut u8,
    out_cap: usize,
) -> i64 {
    let Some(state) = (unsafe { host_state(user_data) }) else {
        return NATIVE_ERR;
    };
    if !state.active.load(Ordering::Acquire) {
        return NATIVE_ERR;
    }
    let Some(file) = resolve_config_file(state, path_ptr, path_len, false) else {
        return NATIVE_ERR;
    };
    let Ok(bytes) = std::fs::read(file) else {
        return NATIVE_ERR;
    };
    unsafe { write_output(&bytes, out_ptr, out_cap) }
}

unsafe extern "C" fn host_config_write(
    user_data: *mut c_void,
    path_ptr: *const u8,
    path_len: usize,
    data_ptr: *const u8,
    data_len: usize,
) -> i32 {
    let Some(state) = (unsafe { host_state(user_data) }) else {
        return -1;
    };
    if !state.active.load(Ordering::Acquire) {
        return -1;
    }
    let Some(file) = resolve_config_file(state, path_ptr, path_len, true) else {
        return -1;
    };
    let Some(data) = (unsafe { qexed_native_abi::slice_from_raw(data_ptr, data_len) }) else {
        return -1;
    };
    let Some(parent) = file.parent() else {
        return -1;
    };
    if std::fs::create_dir_all(parent).is_err() || std::fs::write(&file, data).is_err() {
        return -1;
    }
    NATIVE_OK
}

unsafe extern "C" fn host_call_service(
    user_data: *mut c_void,
    service_ptr: *const u8,
    service_len: usize,
    method_ptr: *const u8,
    method_len: usize,
    req_ptr: *const u8,
    req_len: usize,
    out_ptr: *mut u8,
    out_cap: usize,
) -> i64 {
    let Some(state) = (unsafe { host_state(user_data) }) else {
        return NATIVE_ERR;
    };
    if !state.active.load(Ordering::Acquire) {
        return NATIVE_ERR;
    }
    let (Some(service), Some(method), Some(req)) = (
        unsafe { str_from_raw(service_ptr, service_len) },
        unsafe { str_from_raw(method_ptr, method_len) },
        unsafe { qexed_native_abi::slice_from_raw(req_ptr, req_len) },
    ) else {
        return NATIVE_ERR;
    };
    let Ok(response) = state.core.call_remote(service, method, req) else {
        return NATIVE_ERR;
    };
    unsafe { write_output(&response, out_ptr, out_cap) }
}

unsafe extern "C" fn host_register_command(
    user_data: *mut c_void,
    name_ptr: *const u8,
    name_len: usize,
    description_ptr: *const u8,
    description_len: usize,
    callback: NativeCommandCallbackFn,
    callback_user_data: *mut c_void,
) -> i32 {
    let Some(state) = (unsafe { host_state(user_data) }) else {
        return -1;
    };
    if !state.active.load(Ordering::Acquire) {
        return -1;
    }
    let (Some(name), Some(description)) = (
        unsafe { str_from_raw(name_ptr, name_len) },
        unsafe { str_from_raw(description_ptr, description_len) },
    ) else {
        return -1;
    };
    if name.trim().is_empty() {
        return -1;
    }
    state
        .registrations
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .push(NativeRegistration::Command(RegisteredCommand {
            name: name.to_string(),
            description: description.to_string(),
            callback,
            user_data: NativeHandle(callback_user_data),
        }));
    NATIVE_OK
}

unsafe extern "C" fn host_register_tick(
    user_data: *mut c_void,
    interval_ms: u32,
    callback: NativeTickCallbackFn,
    callback_user_data: *mut c_void,
) -> i32 {
    let Some(state) = (unsafe { host_state(user_data) }) else {
        return -1;
    };
    if !state.active.load(Ordering::Acquire) {
        return -1;
    }
    state
        .registrations
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .push(NativeRegistration::Tick {
            interval_ms,
            callback,
            user_data: NativeHandle(callback_user_data),
        });
    NATIVE_OK
}

/// 远程服务适配器：将 `CoreSdk::call_remote` 转发到插件导出 `qexed_native_call`。
pub struct NativeRemoteService {
    handle: Arc<Mutex<Option<NativeHandle>>>,
    call: NativeCallFn,
}

impl NativeRemoteService {
    fn new(handle: Arc<Mutex<Option<NativeHandle>>>, call: NativeCallFn) -> Self {
        Self { handle, call }
    }
}

impl RemoteService for NativeRemoteService {
    fn call(&self, method: &str, payload: &[u8]) -> Result<Vec<u8>, String> {
        let guard = self.handle.lock().unwrap_or_else(|err| err.into_inner());
        let Some(handle) = guard.as_ref().copied() else {
            return Err("native plugin is inactive".to_string());
        };
        let method_bytes = method.as_bytes();
        unsafe {
            call_output_two_phase(|out, cap| {
                (self.call)(
                    handle.0,
                    method_bytes.as_ptr(),
                    method_bytes.len(),
                    payload.as_ptr(),
                    payload.len(),
                    out,
                    cap,
                )
            })
        }
        .map_err(|code| format!("native call `{method}` failed with code {code}"))
    }

    fn notify(&self, _event: &str, _payload: &[u8]) -> Result<(), String> {
        Ok(())
    }

    fn methods(&self) -> Vec<String> {
        Vec::new()
    }
}

/// 区块源适配器：将 `ChunkSource` 转发到插件导出 `qexed_native_generate_chunk`。
pub struct NativeChunkSource {
    handle: Arc<Mutex<Option<NativeHandle>>>,
    generate_chunk: NativeGenerateChunkFn,
}

impl NativeChunkSource {
    fn new(handle: Arc<Mutex<Option<NativeHandle>>>, generate_chunk: NativeGenerateChunkFn) -> Self {
        Self {
            handle,
            generate_chunk,
        }
    }

    fn generate_in(&self, dimension: &str, x: i32, z: i32) -> Result<Vec<u8>, String> {
        let guard = self.handle.lock().unwrap_or_else(|err| err.into_inner());
        let Some(handle) = guard.as_ref().copied() else {
            return Err("native plugin is inactive".to_string());
        };
        let seed = std::env::var(crate::process::ENV_SEED)
            .ok()
            .and_then(|value| value.trim().parse::<i64>().ok())
            .unwrap_or(crate::process::DEFAULT_SEED);
        let dim = dimension.as_bytes();
        unsafe {
            call_output_two_phase(|out, cap| {
                (self.generate_chunk)(
                    handle.0,
                    seed,
                    dim.as_ptr(),
                    dim.len(),
                    x,
                    z,
                    out,
                    cap,
                )
            })
        }
        .map_err(|code| format!("native chunk ({x}, {z}) failed with code {code}"))
    }
}

impl ChunkSource for NativeChunkSource {
    fn generate_chunk(&self, x: i32, z: i32) -> Result<Vec<u8>, String> {
        self.generate_in(crate::process::DEFAULT_DIMENSION, x, z)
    }

    fn generate_chunk_in(&self, dimension: &str, x: i32, z: i32) -> Result<Vec<u8>, String> {
        self.generate_in(dimension, x, z)
    }
}

/// 实体批量行为适配器：一次 FFI 调用处理整批实体，避免逐实体跨边界。
///
/// 若适配器在插件 `on_register` 之前构造（例如仅调用 `NativeLoader::load_native`
/// 后直接使用），`handle` 为空指针；无状态批量导出仍可工作，依赖实例状态的插件
/// 应先完成 `on_register`。
pub struct NativeEntityBehavior {
    handle: Arc<Mutex<Option<NativeHandle>>>,
    entity_tick_batch: NativeEntityTickBatchFn,
}

impl NativeEntityBehavior {
    fn new(
        handle: Arc<Mutex<Option<NativeHandle>>>,
        entity_tick_batch: NativeEntityTickBatchFn,
    ) -> Self {
        Self {
            handle,
            entity_tick_batch,
        }
    }
}

impl EntityBehavior for NativeEntityBehavior {
    fn tick_batch(&self, entities: &mut [EntityState]) {
        if entities.is_empty() {
            return;
        }
        let guard = self.handle.lock().unwrap_or_else(|err| err.into_inner());
        let handle = guard.as_ref().copied().map_or(ptr::null_mut(), |h| h.0);
        let mut native: Vec<NativeEntityState> = entities.iter().map(to_native_entity).collect();
        unsafe { (self.entity_tick_batch)(handle, native.as_mut_ptr(), native.len()) };
        for (dst, src) in entities.iter_mut().zip(native) {
            *dst = from_native_entity(src);
        }
    }
}

/// `runtime = "native"` 插件的宿主包装（实现 [`Plugin`] 生命周期）。
pub struct NativePlugin {
    id: PluginId,
    symbols: Arc<NativeSymbols>,
    handle: Arc<Mutex<Option<NativeHandle>>>,
    host_state: Option<Arc<NativeHostState>>,
}

// SAFETY: 所有 FFI 指针均由 `NativeSymbols`/`NativeHandle` 包装且动态库永不 dlclose；
// 生命周期调用由 `PluginHost` 串行化，回调仅在插件 active 期间执行。
unsafe impl Send for NativePlugin {}

impl NativePlugin {
    /// 若库导出 `qexed_native_entity_tick_batch`，返回可复用的批量实体行为适配器。
    #[must_use]
    pub fn entity_behavior(&self) -> Option<Arc<dyn EntityBehavior>> {
        self.symbols
            .entity_tick_batch
            .map(|func| Arc::new(NativeEntityBehavior::new(self.handle.clone(), func)) as Arc<dyn EntityBehavior>)
    }

    fn ensure_handle(&self) -> Result<NativeHandle, KernelError> {
        self.handle
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .as_ref()
            .copied()
            .ok_or_else(|| KernelError::Plugin(format!("native plugin `{}` has no active handle", self.id)))
    }

    fn drain_registrations(
        &self,
        ctx: &mut PluginContext,
        state: &NativeHostState,
        core: &CoreSdk,
    ) -> Result<(), KernelError> {
        let pending = std::mem::take(
            &mut *state
                .registrations
                .lock()
                .unwrap_or_else(|err| err.into_inner()),
        );
        let id = self.id.clone();

        // 导出 `qexed_native_tick` 优先；存在时忽略 host.register_tick 请求，避免重复 tick。
        if let Some(tick_fn) = self.symbols.tick {
            if pending
                .iter()
                .any(|reg| matches!(reg, NativeRegistration::Tick { .. }))
            {
                log::debug!(target: "qexed_native", "[native:{id}] exported qexed_native_tick takes precedence over host.register_tick");
            }
            let budget = ctx.budget();
            let handle = self.handle.clone();
            let tick_id = id.clone();
            ctx.register_system_fn(
                Phase::PreTick,
                SystemDescriptor::new("native:tick").with_plugin(id.clone()),
                move |sys| {
                    let guard = handle.lock().unwrap_or_else(|err| err.into_inner());
                    let Some(h) = guard.as_ref().copied() else {
                        return;
                    };
                    if let Ok(mut b) = budget.lock() {
                        b.reset_tick();
                    }
                    let start = Instant::now();
                    unsafe { (tick_fn)(h.0, sys.tick, 50) };
                    record_tick_budget(&budget, &tick_id, start);
                },
            );
        }

        for reg in pending {
            match reg {
                NativeRegistration::Command(cmd) => {
                    let name = cmd.name.clone();
                    let callback = cmd.callback;
                    let cb_user_data = cmd.user_data.0 as usize;
                    let handler = move |args: &[&str]| -> String {
                        let Ok(args_json) = serde_json::to_vec(&args) else {
                            return "native command arguments are not valid utf-8".to_string();
                        };
                        let result = unsafe {
                            call_output_two_phase(|out, cap| {
                                (callback)(
                                    cb_user_data as *mut c_void,
                                    args_json.as_ptr(),
                                    args_json.len(),
                                    out,
                                    cap,
                                )
                            })
                        };
                        match result {
                            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
                            Err(code) => format!("native command failed (code {code})"),
                        }
                    };
                    let command = ServerCommand::new(name.clone(), cmd.description, handler);
                    core.register_server_command(&id, command).map_err(|err| {
                        KernelError::Plugin(format!(
                            "native plugin `{id}` failed to register command `{name}`: {err}"
                        ))
                    })?;
                    let cleanup_core = core.clone();
                    let cleanup_id = id.clone();
                    ctx.on_cleanup(move || {
                        cleanup_core.unregister_server_command(&cleanup_id, &name);
                    });
                }
                NativeRegistration::Tick {
                    interval_ms,
                    callback,
                    user_data,
                } => {
                    if self.symbols.tick.is_some() {
                        continue;
                    }
                    let budget = ctx.budget();
                    let handle = self.handle.clone();
                    let tick_id = id.clone();
                    let tick_user_data = user_data.0 as usize;
                    let mut last_fire_tick_ms: u64 = 0;
                    ctx.register_system_fn(
                        Phase::PreTick,
                        SystemDescriptor::new("native:tick").with_plugin(id.clone()),
                        move |sys| {
                            let now_ms = sys.tick.saturating_mul(50);
                            if interval_ms > 0
                                && last_fire_tick_ms > 0
                                && now_ms.saturating_sub(last_fire_tick_ms) < u64::from(interval_ms)
                            {
                                return;
                            }
                            last_fire_tick_ms = now_ms;
                            let guard = handle.lock().unwrap_or_else(|err| err.into_inner());
                            if guard.is_none() {
                                return;
                            }
                            if let Ok(mut b) = budget.lock() {
                                b.reset_tick();
                            }
                            let start = Instant::now();
                            unsafe { (callback)(tick_user_data as *mut c_void, sys.tick, 50) };
                            record_tick_budget(&budget, &tick_id, start);
                        },
                    );
                }
            }
        }
        Ok(())
    }
}

fn record_tick_budget(budget: &Arc<Mutex<PluginBudget>>, id: &PluginId, start: Instant) {
    let elapsed_ms = start.elapsed().as_secs_f32() * 1000.0;
    if let Ok(mut guard) = budget.lock() {
        let exceeded = guard.record_tick(elapsed_ms);
        if exceeded {
            log::warn!(target: "qexed_native", "[native:{id}] tick exceeded budget {:.2}ms (elapsed {:.2}ms)", guard.tick_budget_ms, elapsed_ms);
        }
    }
}

impl Plugin for NativePlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let id = ctx.id().clone();
        let core: CoreSdk = (*ctx.require::<CoreSdk>()?).clone();
        set_active_log_id(&id);

        let state = Arc::new(NativeHostState {
            id: id.clone(),
            core: core.clone(),
            paths: ctx.paths().clone(),
            capabilities: ctx.manifest().capabilities.clone(),
            registrations: Mutex::new(Vec::new()),
            active: AtomicBool::new(true),
        });
        let api = host_api_for(&state);
        let raw = unsafe { (self.symbols.create)(&api) };
        if raw.is_null() {
            return Err(KernelError::Plugin(format!(
                "native plugin `{id}` create returned null handle"
            )));
        }
        *self.handle.lock().unwrap_or_else(|err| err.into_inner()) = Some(NativeHandle(raw));
        self.host_state = Some(state.clone());

        let code = unsafe { (self.symbols.register)(raw) };
        if code != NATIVE_OK {
            return Err(KernelError::Plugin(format!(
                "native plugin `{id}` register failed with code {code}"
            )));
        }

        self.drain_registrations(ctx, &state, &core)?;

        if let Some(call_fn) = self.symbols.call {
            let svc: Arc<dyn RemoteService> =
                Arc::new(NativeRemoteService::new(self.handle.clone(), call_fn));
            core.register_remote_service(&id, id.to_string(), svc)
                .map_err(|err| {
                    KernelError::Plugin(format!(
                        "native plugin `{id}` failed to register remote service: {err}"
                    ))
                })?;
        }
        if let Some(generate_chunk_fn) = self.symbols.generate_chunk {
            let source: Arc<dyn ChunkSource> =
                Arc::new(NativeChunkSource::new(self.handle.clone(), generate_chunk_fn));
            core.switch_chunk(&id, source, EngineMode::Optimized);
        }

        let cleanup_core = core.clone();
        let cleanup_id = id.clone();
        ctx.on_cleanup(move || {
            cleanup_core.remove_plugin(&cleanup_id);
        });
        Ok(())
    }

    fn on_enable(&mut self, _ctx: &mut PluginContext) -> Result<(), KernelError> {
        let handle = self.ensure_handle()?;
        let code = unsafe { (self.symbols.enable)(handle.0) };
        if code != NATIVE_OK {
            return Err(KernelError::Plugin(format!(
                "native plugin `{}` enable failed with code {code}",
                self.id
            )));
        }
        Ok(())
    }

    fn on_disable(&mut self, _ctx: &mut PluginContext) -> Result<(), KernelError> {
        let Ok(handle) = self.ensure_handle() else {
            return Ok(());
        };
        let code = unsafe { (self.symbols.disable)(handle.0) };
        // 内核 `PluginHost::disable` 会重置 `registered` 并回滚注册项，随后
        // `PluginHost::unload` 不再调用 `on_unload`；因此在 disable 阶段完成
        // 插件 `unload`/`destroy`，`on_unload` 仅作为未启用插件的兜底。
        let teardown = self.teardown(true);
        if code != NATIVE_OK {
            log::error!(target: "qexed_native", "[native:{}] disable failed with code {code}", self.id);
            return Err(KernelError::Plugin(format!(
                "native plugin `{}` disable failed with code {code}",
                self.id
            )));
        }
        teardown
    }

    fn on_unload(&mut self, _ctx: &mut PluginContext) -> Result<(), KernelError> {
        self.teardown(true)
    }
}

impl NativePlugin {
    fn teardown(&mut self, call_unload: bool) -> Result<(), KernelError> {
        let handle = self
            .handle
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .take();
        let Some(handle) = handle else {
            return Ok(());
        };
        let unload_code = if call_unload {
            unsafe { (self.symbols.unload)(handle.0) }
        } else {
            NATIVE_OK
        };
        if let Some(state) = &self.host_state {
            state.active.store(false, Ordering::Release);
            state
                .registrations
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .clear();
        }
        unsafe { (self.symbols.destroy)(handle.0) };
        self.host_state = None;
        if unload_code != NATIVE_OK {
            return Err(KernelError::Plugin(format!(
                "native plugin `{}` unload failed with code {unload_code}",
                self.id
            )));
        }
        Ok(())
    }
}

impl Drop for NativePlugin {
    fn drop(&mut self) {
        let handle = self
            .handle
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .take();
        if let Some(handle) = handle {
            if let Some(state) = &self.host_state {
                state.active.store(false, Ordering::Release);
            }
            let symbols = *self.symbols;
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
                (symbols.destroy)(handle.0);
            }));
        }
    }
}

/// 粗略判断原始 TOML 是否声明了 `runtime = "native"`，避免重复报错。
pub(crate) fn raw_declares_native(text: &str) -> bool {
    crate::process::raw_declares_runtime(text, "native")
}

/// 解析 `entry` 的候选动态库路径（原样 / 补平台后缀 / Unix `lib` 前缀 + 后缀）。
#[must_use]
pub fn resolve_library_candidates(dir: &Path, entry: &str) -> Vec<PathBuf> {
    let entry = entry.trim();
    let mut out = Vec::new();
    if entry.is_empty() {
        return out;
    }
    let raw = Path::new(entry);
    let base = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        dir.join(raw)
    };
    let mut push_unique = |path: PathBuf| {
        if !out.contains(&path) {
            out.push(path);
        }
    };
    push_unique(base.clone());

    let suffix = std::env::consts::DLL_SUFFIX;
    let prefix = std::env::consts::DLL_PREFIX;
    let file_name = base.file_name().and_then(|name| name.to_str()).unwrap_or("");
    let parent = base.parent().unwrap_or_else(|| Path::new(""));
    let stem = if !suffix.is_empty() {
        file_name.strip_suffix(suffix).unwrap_or(file_name)
    } else {
        file_name
    };
    if !suffix.is_empty() && stem == file_name {
        push_unique(parent.join(format!("{file_name}{suffix}")));
    }
    if !suffix.is_empty() && !prefix.is_empty() && !stem.starts_with(prefix) {
        push_unique(parent.join(format!("{prefix}{stem}{suffix}")));
    }
    out
}

unsafe fn load_symbols(library: &Library) -> Result<NativeSymbols, String> {
    unsafe fn get<T: Copy>(library: &Library, name: &str) -> Result<T, String> {
        unsafe { library.get::<T>(name.as_bytes()) }
            .map(|symbol| *symbol)
            .map_err(|err| format!("missing symbol `{name}`: {err}"))
    }
    unsafe fn get_opt<T: Copy>(library: &Library, name: &str) -> Option<T> {
        unsafe { library.get::<T>(name.as_bytes()) }
            .ok()
            .map(|symbol| *symbol)
    }
    Ok(NativeSymbols {
        abi_version: unsafe { get(library, SYM_ABI_VERSION) }?,
        describe: unsafe { get(library, SYM_DESCRIBE) }?,
        create: unsafe { get(library, SYM_CREATE) }?,
        register: unsafe { get(library, SYM_REGISTER) }?,
        enable: unsafe { get(library, SYM_ENABLE) }?,
        disable: unsafe { get(library, SYM_DISABLE) }?,
        unload: unsafe { get(library, SYM_UNLOAD) }?,
        destroy: unsafe { get(library, SYM_DESTROY) }?,
        tick: unsafe { get_opt(library, SYM_TICK) },
        call: unsafe { get_opt(library, SYM_CALL) },
        entity_tick_batch: unsafe { get_opt(library, SYM_ENTITY_TICK_BATCH) },
        generate_chunk: unsafe { get_opt(library, SYM_GENERATE_CHUNK) },
    })
}

/// `runtime = "native"` 插件加载器（默认注册于 [`crate::PluginManager::new`]）。
#[derive(Debug, Default)]
pub struct NativeLoader;

impl NativeLoader {
    /// 创建加载器。
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// 按候选清单校验并加载原生动态库，返回具体 [`NativePlugin`] 类型
    /// （供需要 [`NativePlugin::entity_behavior`] 的宿主/测试使用）。
    pub fn load_native(&self, candidate: &PluginCandidate) -> Result<NativePlugin, KernelError> {
        let manifest = &candidate.manifest;
        let id = PluginId::new(manifest.id.clone());
        let dir = candidate.dir.as_deref().ok_or_else(|| {
            KernelError::Loader(format!("native plugin `{id}` has no directory"))
        })?;
        let entry = manifest
            .entry
            .as_deref()
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
            .ok_or_else(|| {
                KernelError::Loader(format!(
                    "native plugin `{id}` missing `entry` in plugin.toml"
                ))
            })?;
        let paths = resolve_library_candidates(dir, entry);
        let path = paths.iter().find(|path| path.is_file()).ok_or_else(|| {
            KernelError::Loader(format!(
                "native plugin `{id}` library not found for entry `{entry}` (tried: {})",
                paths
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        })?;
        let library = unsafe { Library::new(path) }.map_err(|err| {
            KernelError::Loader(format!(
                "native plugin `{id}` cannot load library `{}`: {err}",
                path.display()
            ))
        })?;
        let symbols = unsafe { load_symbols(&library) }.map_err(|err| {
            KernelError::Loader(format!("native plugin `{id}` invalid ABI symbols: {err}"))
        })?;
        let version = unsafe { (symbols.abi_version)() };
        if version != NATIVE_ABI_VERSION {
            return Err(KernelError::Loader(format!(
                "native plugin `{id}` abi version mismatch: library {version}, host {NATIVE_ABI_VERSION}"
            )));
        }
        let info = unsafe { (symbols.describe)() };
        if info.abi_version != NATIVE_ABI_VERSION {
            return Err(KernelError::Loader(format!(
                "native plugin `{id}` describe abi version mismatch: {} (expected {NATIVE_ABI_VERSION})",
                info.abi_version
            )));
        }
        let Some((describe_id, describe_version)) = (unsafe { describe_strings(&info) }) else {
            return Err(KernelError::Loader(format!(
                "native plugin `{id}` describe returned missing id or version"
            )));
        };
        if describe_id != manifest.id {
            return Err(KernelError::Loader(format!(
                "native plugin describe id `{describe_id}` does not match manifest id `{}`",
                manifest.id
            )));
        }
        if describe_version != manifest.version {
            log::warn!(target: "qexed_native", "[native:{id}] describe version `{describe_version}` differs from manifest version `{}`", manifest.version);
        }
        // 校验通过：永久保留库句柄（不 dlclose），函数指针与库同寿。
        keep_library(library);
        Ok(NativePlugin {
            id,
            symbols: Arc::new(symbols),
            handle: Arc::new(Mutex::new(None)),
            host_state: None,
        })
    }
}

impl PluginLoader for NativeLoader {
    fn runtime(&self) -> PluginRuntime {
        PluginRuntime::Native
    }

    fn discover(&self, plugins_dir: &Path) -> Discovery {
        let mut discovery = Discovery::default();
        let read_dir = match std::fs::read_dir(plugins_dir) {
            Ok(read_dir) => read_dir,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return discovery,
            Err(err) => {
                discovery.failures.push(
                    LoadFailure::new(format!("cannot read plugins directory: {err}"))
                        .with_path(plugins_dir),
                );
                return discovery;
            }
        };
        let mut dirs: Vec<PathBuf> = read_dir
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.is_dir())
            .collect();
        dirs.sort();

        for dir in dirs {
            let manifest_path = dir.join("plugin.toml");
            if !manifest_path.is_file() {
                continue;
            }
            let text = match std::fs::read_to_string(&manifest_path) {
                Ok(text) => text,
                Err(err) => {
                    discovery.failures.push(
                        LoadFailure::new(format!("cannot read manifest: {err}"))
                            .with_path(&manifest_path),
                    );
                    continue;
                }
            };
            if !raw_declares_native(&text) {
                continue;
            }
            let manifest = match qexed_kernel::PluginManifest::parse_toml(&text) {
                Ok(manifest) => manifest,
                Err(err) => {
                    discovery
                        .failures
                        .push(LoadFailure::new(err.to_string()).with_path(&manifest_path));
                    continue;
                }
            };
            if manifest.runtime != PluginRuntime::Native {
                continue;
            }
            discovery.candidates.push(PluginCandidate {
                manifest,
                dir: Some(dir),
                source: PluginSource::Directory,
            });
        }
        discovery
    }

    fn load(&self, candidate: &PluginCandidate) -> Result<Box<dyn Plugin>, KernelError> {
        Ok(Box::new(self.load_native(candidate)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qexed_kernel::Capabilities;

    #[test]
    fn config_path_validation_rejects_traversal_absolute_and_nul() {
        let base = Path::new("/srv/root");
        assert_eq!(safe_config_rel("state.txt"), Some(PathBuf::from("state.txt")));
        assert_eq!(
            safe_config_rel("sub/state.txt"),
            Some(PathBuf::from("sub/state.txt"))
        );
        assert_eq!(safe_config_rel("./state.txt"), Some(PathBuf::from("state.txt")));
        assert_eq!(safe_config_rel("../escape"), None);
        assert_eq!(safe_config_rel("sub/../escape"), None);
        assert_eq!(safe_config_rel("/abs/path"), None);
        assert_eq!(safe_config_rel("a\\b"), None);
        assert_eq!(safe_config_rel("a\0b"), None);
        assert_eq!(safe_config_rel(""), None);
        assert_eq!(capability_path(Path::new("sub/state.txt")), "config/sub/state.txt");
        assert_eq!(base.join("plugins"), Path::new("/srv/root/plugins"));
    }

    #[test]
    fn resolves_entry_with_platform_suffix_and_prefix() {
        let dir = Path::new("/plugins/demo");
        let paths = resolve_library_candidates(dir, "qexed_native_example");
        assert_eq!(paths[0], dir.join("qexed_native_example"));
        let suffix = std::env::consts::DLL_SUFFIX;
        let prefix = std::env::consts::DLL_PREFIX;
        assert!(paths.iter().any(|path| {
            path == &dir.join(format!("qexed_native_example{suffix}"))
        }));
        if !prefix.is_empty() {
            assert!(paths.iter().any(|path| {
                path == &dir.join(format!("{prefix}qexed_native_example{suffix}"))
            }));
        }
        assert!(resolve_library_candidates(dir, "  ").is_empty());
        assert_eq!(
            resolve_library_candidates(dir, "/abs/libdemo.so")[0],
            PathBuf::from("/abs/libdemo.so")
        );
    }

    #[test]
    fn native_entity_conversion_round_trips() {
        let state = EntityState {
            entity_id: 42,
            type_raw_id: RawId(7),
            pos: [1.5, -2.25, 3.0],
            yaw: 0.5,
            pitch: -0.25,
            alive: true,
        };
        let native = to_native_entity(&state);
        assert_eq!(native.type_raw_id, 7);
        assert_eq!(native.alive, 1);
        assert_eq!(from_native_entity(native), state);
        let dead = NativeEntityState { alive: 0, ..native };
        assert!(!from_native_entity(dead).alive);
    }

    #[test]
    fn host_callbacks_collect_registration_requests_and_enforce_capabilities() {
        let root = std::env::temp_dir().join(format!(
            "qexed_native_host_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut capabilities = Capabilities::default();
        capabilities.fs_write.push("config/**".to_string());
        capabilities.fs_read.push("config/**".to_string());
        let state = Arc::new(NativeHostState {
            id: PluginId::new("test.native"),
            core: CoreSdk::new(),
            paths: PluginPaths::new(&root, "test.native"),
            capabilities,
            registrations: Mutex::new(Vec::new()),
            active: AtomicBool::new(true),
        });
        let api = host_api_for(&state);
        let ud = api.user_data;
        assert_eq!(
            unsafe { (api.register_command.unwrap())(
                ud, b"ping".as_ptr(), 4, b"desc".as_ptr(), 4,
                test_command_callback, std::ptr::null_mut(),
            ) },
            NATIVE_OK
        );
        assert_eq!(
            unsafe { (api.register_tick.unwrap())(
                ud, 50, test_tick_callback, std::ptr::null_mut(),
            ) },
            NATIVE_OK
        );
        assert_eq!(state.registrations.lock().unwrap().len(), 2);

        let file = b"caller.txt";
        let content = b"hello";
        assert_eq!(
            unsafe { (api.config_write.unwrap())(ud, file.as_ptr(), file.len(), content.as_ptr(), content.len()) },
            NATIVE_OK
        );
        assert_eq!(
            std::fs::read(root.join("plugins/test.native/config/caller.txt")).unwrap(),
            content
        );
        let mut buffer = vec![0u8; 32];
        let read = unsafe { (api.config_read.unwrap())(ud, file.as_ptr(), file.len(), buffer.as_mut_ptr(), buffer.len()) };
        assert_eq!(read, content.len() as i64);
        assert_eq!(&buffer[..read as usize], content);

        // `config/**` 对多级路径生效。
        let nested = b"sub/nested.txt";
        assert_eq!(
            unsafe { (api.config_write.unwrap())(ud, nested.as_ptr(), nested.len(), content.as_ptr(), content.len()) },
            NATIVE_OK
        );
        assert_eq!(
            std::fs::read(root.join("plugins/test.native/config/sub/nested.txt")).unwrap(),
            content
        );
        let mut nested_buffer = vec![0u8; 32];
        let nested_read = unsafe {
            (api.config_read.unwrap())(
                ud,
                nested.as_ptr(),
                nested.len(),
                nested_buffer.as_mut_ptr(),
                nested_buffer.len(),
            )
        };
        assert_eq!(nested_read, content.len() as i64);
        assert_eq!(&nested_buffer[..nested_read as usize], content);

        let escape = b"../escape";
        assert_eq!(
            unsafe { (api.config_write.unwrap())(ud, escape.as_ptr(), escape.len(), content.as_ptr(), content.len()) },
            -1
        );
        assert!(!root.join("plugins/test.native/escape").exists());
        let abs = b"/abs";
        assert_eq!(
            unsafe { (api.config_write.unwrap())(ud, abs.as_ptr(), abs.len(), content.as_ptr(), content.len()) },
            -1
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    unsafe extern "C" fn test_command_callback(
        _ud: *mut c_void,
        args_ptr: *const u8,
        args_len: usize,
        out_ptr: *mut u8,
        out_cap: usize,
    ) -> i64 {
        let args = unsafe { qexed_native_abi::slice_from_raw(args_ptr, args_len) }.unwrap();
        unsafe { write_output(args, out_ptr, out_cap) }
    }

    unsafe extern "C" fn test_tick_callback(_ud: *mut c_void, _tick: u64, _delta_ms: u32) {}
}
