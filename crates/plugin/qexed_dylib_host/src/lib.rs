//! `qexed_dylib_host`：MIT 许可的原生动态库插件（`.dll`/`.so`/`.dylib`）内核进程内运行时，
//! **完全兼容既有 T1 [`qexed_native_abi`] v1**，不引入第二套 C ABI。
//!
//! 本 crate 直接在宿主进程内 `dlopen`/`LoadLibrary` 加载动态库，不启动外部进程、
//! 不使用 IPC 进程桥，依赖仅有 `libloading`（MIT/Apache-2.0，已在 `Cargo.lock`）及
//! 工作区既有 MIT crate。
//!
//! # 与既有 T1 `NativeLoader` 的差异与兼容关系
//!
//! | 能力 | T1 `NativeLoader` | `qexed_dylib_host` |
//! |---|---|---|
//! | C ABI v1 符号/`NativeHostApi`/两段式输出 | ✅ | ✅ 完全一致（[`abi`] 直接再导出 `qexed_native_abi`） |
//! | 清单运行时 | `runtime = "native"` | `runtime = "dylib"`（两种清单可用同一份 DLL） |
//! | 库卸载与重载 | 进程级缓存，永不 `dlclose` | `RwLock` 回调门控 + `active` 标志，卸载时安全 `dlclose`/`FreeLibrary`；disable→enable 重载新库 |
//! | 多消费者事件扇出 | 单插件 `RemoteService` | [`DylibEventHub`] 实现 `RemoteService`（`qexed.play.events` / `dispatch`），向全部活跃 DLL 扇出 `EventBatch` 并合并 `ActionBatch` |
//! | 宿主相关服务 | 日志/配置/命令/tick/远程调用 | 以上全部 + 经 `NativeHostApi.call_service` 扩展的在线玩家/大厅状态/玩家消息/BossBar/健康检查（见 [`abi`]） |
//! | 路径隔离与卸载清理 | 配置白名单 + 不卸载 | 配置白名单 + 入口 `canonicalize` 防逃逸 + 完整卸载清理 |
//!
//! 新增能力均通过 ABI v1 既有通道（`NativeHostApi.call_service` 与 `qexed_native_call`）
//! 透传；未使用扩展服务的旧 T1 DLL 可直接加载运行。
//!
//! [`DylibPlugin`] 实现内核 [`Plugin`] trait，可由宿主通过 [`DylibPluginConfig`] 直接实例化；
//! 清单 `runtime = "dylib"` 的发现/加载器接入由主会话在 `qexed_plugin` 侧完成（需添加
//! 对本 crate 的依赖）。

pub mod abi;
pub use abi::*;
pub use qexed_native_abi::{
    NATIVE_ABI_VERSION, NATIVE_ERR, NATIVE_OK, NativeHostApi, NativePluginInfo, as_c_char_ptr,
    call_output_two_phase, describe_strings, slice_from_raw, str_from_raw, write_output,
};

use std::ffi::c_void;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

use libloading::Library;
use qexed_kernel::{
    Capabilities, KernelError, Phase, Plugin, PluginContext, PluginId, PluginPaths, SystemDescriptor,
};
use qexed_sdk_core::{CoreSdk, RemoteService, ServerCommand};

/// 原生动态库插件宿主错误。
#[derive(Debug, thiserror::Error)]
pub enum DylibError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid dynamic library path `{}`: {reason}", .path.display())]
    InvalidPath { path: PathBuf, reason: String },
    #[error("failed to load dynamic library `{}`: {0}", .path.display())]
    Load {
        path: PathBuf,
        #[source]
        source: libloading::Error,
    },
    #[error("missing required ABI v1 symbol `{0}`")]
    MissingSymbol(&'static str),
    #[error("ABI v1 version mismatch: plugin {plugin}, host {host}")]
    AbiVersion { plugin: u32, host: u32 },
    #[error("plugin describe id `{describe}` does not match manifest id `{manifest}`")]
    DescribeIdMismatch { describe: String, manifest: String },
    #[error("plugin `{0}` returned null handle from `qexed_native_create`")]
    NullHandle(String),
    #[error("plugin lifecycle `{symbol}` failed with code {code}")]
    Lifecycle { symbol: &'static str, code: i32 },
    #[error("plugin call `{method}` failed with code {code}")]
    Call { method: String, code: i64 },
    #[error("dylib plugin is inactive or already unloaded")]
    Inactive,
    #[error("host bridge error: {0}")]
    Bridge(String),
}

/// 宿主业务能力桥接（可选注入，用于替换默认的远程服务路由）。
///
/// 默认实现 [`CoreSdkBridge`] 将玩家消息/BossBar 与大厅状态查询路由至
/// `CoreSdk::call_remote`（远程服务名 `qexed.play` / `qexed.lobby`）；
/// 服务端可在 `DylibLoader` 中注入自定义实现，直接连接 `HookRegistry` / `PlayWorld`。
pub trait HostBridge: Send + Sync {
    /// 输出插件日志（默认使用 `log` crate）。
    fn log(&self, level: u8, message: &str) {
        match level {
            LOG_LEVEL_ERROR => log::error!(target: "qexed_dylib", "{message}"),
            LOG_LEVEL_WARN => log::warn!(target: "qexed_dylib", "{message}"),
            LOG_LEVEL_INFO => log::info!(target: "qexed_dylib", "{message}"),
            LOG_LEVEL_DEBUG => log::debug!(target: "qexed_dylib", "{message}"),
            LOG_LEVEL_TRACE => log::trace!(target: "qexed_dylib", "{message}"),
            _ => {}
        }
    }

    /// 向玩家或全体（player 为空）发送消息；JSON 约定见 [`abi`]。
    fn send_player_message(&self, player: &str, message: &str) -> Result<(), String> {
        let _ = (player, message);
        Err("send_player_message bridge is not attached".to_string())
    }

    /// 设置或移除（`spec` 为空）BossBar；JSON 约定见 [`abi`]。
    fn set_boss_bar(&self, bar_id: &str, spec: &str) -> Result<(), String> {
        let _ = (bar_id, spec);
        Err("set_boss_bar bridge is not attached".to_string())
    }

    /// 返回在线玩家 JSON 数组。
    fn online_players(&self) -> Result<String, String> {
        Err("online_players bridge is not attached".to_string())
    }

    /// 返回大厅状态 JSON 对象。
    fn lobby_state(&self) -> Result<String, String> {
        Err("lobby_state bridge is not attached".to_string())
    }

    /// 调用命名远程服务，返回原始响应字节。
    fn call_service(&self, _service: &str, _method: &str, _payload: &[u8]) -> Result<Vec<u8>, String> {
        Err("call_service bridge is not attached".to_string())
    }
}

/// 基于 [`CoreSdk::call_remote`] 的默认宿主桥接。
#[derive(Clone)]
pub struct CoreSdkBridge {
    core: CoreSdk,
}

impl CoreSdkBridge {
    /// 创建桥接。
    #[must_use]
    pub const fn new(core: CoreSdk) -> Self {
        Self { core }
    }
}

impl HostBridge for CoreSdkBridge {
    fn send_player_message(&self, player: &str, message: &str) -> Result<(), String> {
        let request = serde_json::json!({ "player": player, "message": message });
        self.core
            .call_remote("qexed.play", "send_player_message", request.to_string().as_bytes())
            .map(|_| ())
    }

    fn set_boss_bar(&self, bar_id: &str, spec: &str) -> Result<(), String> {
        let (method, request) = if spec.is_empty() {
            ("remove_boss_bar", serde_json::json!({ "id": bar_id }))
        } else {
            (
                "set_boss_bar",
                serde_json::json!({ "id": bar_id, "spec": spec }),
            )
        };
        self.core
            .call_remote("qexed.play", method, request.to_string().as_bytes())
            .map(|_| ())
    }

    fn online_players(&self) -> Result<String, String> {
        let bytes = self.core.call_remote("qexed.lobby", "online_players", b"{}")?;
        String::from_utf8(bytes).map_err(|err| err.to_string())
    }

    fn lobby_state(&self) -> Result<String, String> {
        let bytes = self.core.call_remote("qexed.lobby", "state", b"{}")?;
        String::from_utf8(bytes).map_err(|err| err.to_string())
    }

    fn call_service(&self, service: &str, method: &str, payload: &[u8]) -> Result<Vec<u8>, String> {
        self.core.call_remote(service, method, payload)
    }
}

/// 原始指针的 `Send`/`Sync` 包装，仅用于插件持有的不透明回调数据。
#[derive(Clone, Copy)]
struct SendPtr(*mut c_void);

// SAFETY: 回调数据由插件实例持有，宿主通过 `callback_gate` 保证卸载后不再调用。
unsafe impl Send for SendPtr {}
unsafe impl Sync for SendPtr {}

#[derive(Clone, Copy)]
struct TickRegistration {
    interval_ms: u32,
    callback: NativeTickCallbackFn,
    user_data: *mut c_void,
}

// SAFETY: 同 SendPtr。
unsafe impl Send for TickRegistration {}

struct DylibHostState {
    id: PluginId,
    core: Mutex<Option<CoreSdk>>,
    bridge: RwLock<Arc<dyn HostBridge>>,
    paths: PluginPaths,
    capabilities: Capabilities,
    active: Arc<AtomicBool>,
    commands: Mutex<Vec<String>>,
    tick_requests: Mutex<Vec<TickRegistration>>,
    subscriptions: Mutex<Vec<String>>,
    callback_gate: Arc<RwLock<()>>,
}

impl DylibHostState {
    fn bridge(&self) -> Arc<dyn HostBridge> {
        self.bridge
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .clone()
    }
}

/// 创建 [`DylibPlugin`] 所需的配置。
#[derive(Clone)]
pub struct DylibPluginConfig {
    /// 插件 id（与 `plugin.toml` 及 `qexed_native_describe` 一致）。
    pub id: PluginId,
    /// 服务器根目录（用于 `<root>/plugins/<id>/config` 路径隔离）。
    pub root: PathBuf,
    /// 清单能力声明（用于配置文件读写白名单）。
    pub capabilities: Capabilities,
    /// 可选宿主业务桥接；`None` 时 [`DylibPlugin::on_register`] 自动装配 [`CoreSdkBridge`]。
    pub bridge: Option<Arc<dyn HostBridge>>,
    /// 可选多消费者事件枢纽；`Some` 时 `on_register` 自动把本插件加入扇出列表。
    pub event_hub: Option<DylibEventHub>,
}

impl DylibPluginConfig {
    /// 创建默认配置。
    #[must_use]
    pub fn new(id: impl Into<PluginId>, root: impl Into<PathBuf>) -> Self {
        Self {
            id: id.into(),
            root: root.into(),
            capabilities: Capabilities::default(),
            bridge: None,
            event_hub: None,
        }
    }

    /// 设置清单能力。
    #[must_use]
    pub fn with_capabilities(mut self, capabilities: Capabilities) -> Self {
        self.capabilities = capabilities;
        self
    }

    /// 注入自定义宿主桥接。
    #[must_use]
    pub fn with_bridge(mut self, bridge: Arc<dyn HostBridge>) -> Self {
        self.bridge = Some(bridge);
        self
    }

    /// 绑定多消费者事件枢纽。
    #[must_use]
    pub fn with_event_hub(mut self, hub: DylibEventHub) -> Self {
        self.event_hub = Some(hub);
        self
    }
}

#[derive(Clone, Copy)]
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

// SAFETY: 函数指针在 `Library` 存活期间有效；`DylibPlugin` 在 drop `Library` 前清空符号。
unsafe impl Send for NativeSymbols {}

/// 内核进程内 T1 ABI v1 动态库插件实例（实现 [`Plugin`]，支持安全热卸载与重载）。
pub struct DylibPlugin {
    config: DylibPluginConfig,
    state: Arc<DylibHostState>,
    symbols: Option<NativeSymbols>,
    handle: Option<*mut c_void>,
    handle_slot: Arc<Mutex<Option<usize>>>,
    library: Option<Library>,
    library_path: PathBuf,
    callback_gate: Arc<RwLock<()>>,
    loaded_cycle: bool,
}

// SAFETY: `callback_gate` 保证卸载时无并发回调；`active` 阻断新回调；
// 生命周期方法由 `PluginHost` 串行化，函数指针在 `Library` 释放前已清空。
unsafe impl Send for DylibPlugin {}

impl DylibPlugin {
    /// 加载动态库、校验 ABI v1 符号与 `describe` 身份，但尚未创建插件实例
    /// （`qexed_native_create` 在 [`Plugin::on_register`] 中调用，与 T1 一致）。
    pub fn from_file(config: DylibPluginConfig, path: &Path) -> Result<Self, DylibError> {
        let (symbols, library) = load_library(&config, path)?;
        let active = Arc::new(AtomicBool::new(false));
        let callback_gate = Arc::new(RwLock::new(()));
        let bridge: Arc<dyn HostBridge> = config
            .bridge
            .clone()
            .unwrap_or_else(|| Arc::new(CoreSdkBridge::new(CoreSdk::new())));
        let state = Arc::new(DylibHostState {
            id: config.id.clone(),
            core: Mutex::new(None),
            bridge: RwLock::new(bridge),
            paths: PluginPaths::new(config.root.clone(), config.id.as_str()),
            capabilities: config.capabilities.clone(),
            active: Arc::clone(&active),
            commands: Mutex::new(Vec::new()),
            tick_requests: Mutex::new(Vec::new()),
            subscriptions: Mutex::new(Vec::new()),
            callback_gate: Arc::clone(&callback_gate),
        });
        Ok(Self {
            config,
            state,
            symbols: Some(symbols),
            handle: None,
            handle_slot: Arc::new(Mutex::new(None)),
            library: Some(library),
            library_path: path.to_path_buf(),
            callback_gate,
            loaded_cycle: false,
        })
    }

    /// 重新打开动态库并校验 ABI v1（用于 disable → enable 的安全热重载）。
    fn ensure_library(&mut self) -> Result<(), DylibError> {
        if self.symbols.is_some() {
            return Ok(());
        }
        let (symbols, library) = load_library(&self.config, &self.library_path)?;
        self.symbols = Some(symbols);
        self.library = Some(library);
        self.loaded_cycle = false;
        Ok(())
    }

    /// 将本插件作为事件消费者绑定到枢纽；可传入自定义消费者 id 以支持多实例扇出。
    pub fn attach_to_hub(&self, hub: &DylibEventHub, id: PluginId) {
        let Some(symbols) = self.symbols else {
            return;
        };
        hub.register(
            id,
            Arc::clone(&self.state.active),
            Arc::clone(&self.callback_gate),
            self.handle_slot.clone(),
            symbols.call,
        );
    }

    /// 若库导出 `qexed_native_entity_tick_batch`，返回可复用的批量实体行为适配器。
    #[must_use]
    pub fn entity_behavior(&self) -> Option<Arc<dyn qexed_kernel::EntityBehavior>> {
        let func = self.symbols?.entity_tick_batch?;
        Some(Arc::new(DylibEntityBehavior {
            active: Arc::clone(&self.state.active),
            gate: Arc::clone(&self.callback_gate),
            handle: Arc::clone(&self.handle_slot),
            func,
        }) as Arc<dyn qexed_kernel::EntityBehavior>)
    }

    /// 若库导出 `qexed_native_generate_chunk`，返回区块源适配器。
    #[must_use]
    pub fn chunk_source(&self) -> Option<Arc<dyn qexed_kernel::ChunkSource>> {
        let func = self.symbols?.generate_chunk?;
        Some(Arc::new(DylibChunkSource {
            active: Arc::clone(&self.state.active),
            gate: Arc::clone(&self.callback_gate),
            handle: Arc::clone(&self.handle_slot),
            func,
        }) as Arc<dyn qexed_kernel::ChunkSource>)
    }

    /// 当前插件是否处于活跃状态。
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.state.active.load(Ordering::Acquire)
    }

    /// 宿主函数表只读视图（供测试/诊断）。
    #[must_use]
    pub fn host_api(&self) -> NativeHostApi {
        make_host_api(&self.state)
    }

    /// 宿主传入的不透明插件句柄（仅用于调试/测试）。
    #[must_use]
    pub fn raw_handle(&self) -> Option<*mut c_void> {
        self.handle
    }

    /// 健康检查：校验 ABI v1 版本、`describe` 身份与活跃句柄。
    pub fn health_check(&self) -> Result<(), DylibError> {
        let symbols = self.symbols.ok_or(DylibError::Inactive)?;
        let version = unsafe { (symbols.abi_version)() };
        if version != NATIVE_ABI_VERSION {
            return Err(DylibError::AbiVersion {
                plugin: version,
                host: NATIVE_ABI_VERSION,
            });
        }
        let info = unsafe { (symbols.describe)() };
        let Some((describe_id, _)) = (unsafe { describe_strings(&info) }) else {
            return Err(DylibError::DescribeIdMismatch {
                describe: String::new(),
                manifest: self.config.id.as_str().to_string(),
            });
        };
        if describe_id != self.config.id.as_str() {
            return Err(DylibError::DescribeIdMismatch {
                describe: describe_id.to_string(),
                manifest: self.config.id.as_str().to_string(),
            });
        }
        if self.handle.is_none() || !self.is_active() {
            return Err(DylibError::Inactive);
        }
        Ok(())
    }

    /// 调用插件的 `qexed_native_call`（ABI v1 两段式输出）。
    pub fn call(&self, method: &str, payload: &[u8]) -> Result<Vec<u8>, DylibError> {
        if !self.is_active() {
            return Err(DylibError::Inactive);
        }
        let _guard = self.callback_gate.read().unwrap_or_else(|err| err.into_inner());
        if !self.is_active() {
            return Err(DylibError::Inactive);
        }
        let (symbols, handle) = (
            self.symbols.ok_or(DylibError::Inactive)?,
            self.handle.ok_or(DylibError::Inactive)?,
        );
        let call = symbols.call.ok_or_else(|| DylibError::Call {
            method: method.to_string(),
            code: NATIVE_ERR,
        })?;
        unsafe {
            call_output_two_phase(|out, cap| {
                call(
                    handle,
                    method.as_ptr(),
                    method.len(),
                    payload.as_ptr(),
                    payload.len(),
                    out,
                    cap,
                )
            })
        }
        .map_err(|code| DylibError::Call {
            method: method.to_string(),
            code,
        })
    }

    /// 向插件扇出一条 `EventBatch` JSON，获取 `ActionBatch` JSON（等价
    /// `CoreSdk::call_remote(PLAY_EVENTS_SERVICE, DISPATCH_METHOD, payload)`）。
    pub fn dispatch_event(&self, event_batch_json: &[u8]) -> Result<Vec<u8>, DylibError> {
        self.call(METHOD_DISPATCH, event_batch_json)
    }

    /// 直接驱动一次 `qexed_native_tick`（测试或自定义 tick 循环使用）。
    pub fn invoke_tick(&self, tick: u64, delta_ms: u32) -> Result<(), DylibError> {
        if !self.is_active() {
            return Err(DylibError::Inactive);
        }
        let _guard = self.callback_gate.read().unwrap_or_else(|err| err.into_inner());
        if !self.is_active() {
            return Err(DylibError::Inactive);
        }
        let (symbols, handle) = (
            self.symbols.ok_or(DylibError::Inactive)?,
            self.handle.ok_or(DylibError::Inactive)?,
        );
        let tick_fn = symbols.tick.ok_or(DylibError::Inactive)?;
        unsafe { tick_fn(handle, tick, delta_ms) };
        Ok(())
    }

    /// 卸载并释放插件实例与动态库句柄（幂等，安全热卸载）。
    pub fn shutdown(&mut self) -> Result<(), DylibError> {
        // 获取写锁，确保所有进入插件的回调（命令/tick/event/call）已退出。
        let _guard = self.callback_gate.write().unwrap_or_else(|err| err.into_inner());
        let Some(symbols) = self.symbols.take() else {
            self.state.active.store(false, Ordering::Release);
            return Ok(());
        };
        let mut result = Ok(());
        if let Some(handle) = self.handle.take() {
            *self.handle_slot.lock().unwrap_or_else(|err| err.into_inner()) = None;
            if self.loaded_cycle {
                // 与 T1 `NativePlugin::teardown` 一致：`unload` 期间宿主回调仍可用（如写状态文件），
                // 写锁已阻断其它并发回调，句柄槽已清空。
                let code = unsafe { (symbols.unload)(handle) };
                self.loaded_cycle = false;
                if code != NATIVE_OK {
                    result = Err(DylibError::Lifecycle {
                        symbol: SYM_UNLOAD,
                        code,
                    });
                }
            }
            unsafe { (symbols.destroy)(handle) };
        }
        self.state.active.store(false, Ordering::Release);
        self.state
            .commands
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .clear();
        self.state
            .tick_requests
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .clear();
        self.state
            .subscriptions
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .clear();
        if let Some(hub) = &self.config.event_hub {
            hub.unregister(&self.config.id);
        }
        drop(self.library.take());
        result
    }
}

impl Drop for DylibPlugin {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

impl Plugin for DylibPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        self.ensure_library()
            .map_err(|err| KernelError::Plugin(err.to_string()))?;
        let core: CoreSdk = (*ctx.require::<CoreSdk>()?).clone();
        set_active_log_id(&self.config.id);
        *self.state.core.lock().unwrap_or_else(|err| err.into_inner()) = Some(core.clone());
        if self.config.bridge.is_none() {
            *self.state.bridge.write().unwrap_or_else(|err| err.into_inner()) =
                Arc::new(CoreSdkBridge::new(core.clone()));
        }
        let symbols = self
            .symbols
            .ok_or_else(|| KernelError::Plugin("dylib plugin was already unloaded".into()))?;
        // 与 T1 NativeLoader 一致：宿主回调在 `create` 期间即需可用（注册命令/订阅等）。
        self.state.active.store(true, Ordering::Release);
        let api = make_host_api(&self.state);
        let raw = unsafe { (symbols.create)(&api) };
        if raw.is_null() {
            self.state.active.store(false, Ordering::Release);
            return Err(KernelError::Plugin(format!(
                "dylib plugin `{}` create returned null handle",
                self.config.id
            )));
        }
        self.handle = Some(raw);
        *self.handle_slot.lock().unwrap_or_else(|err| err.into_inner()) = Some(raw as usize);
        self.loaded_cycle = true;

        let code = unsafe { (symbols.register)(raw) };
        if code != NATIVE_OK {
            self.state.active.store(false, Ordering::Release);
            unsafe { (symbols.destroy)(raw) };
            self.handle = None;
            *self.handle_slot.lock().unwrap_or_else(|err| err.into_inner()) = None;
            self.loaded_cycle = false;
            return Err(KernelError::Plugin(format!(
                "dylib plugin `{}` register failed with code {code}",
                self.config.id
            )));
        }
        self.drain_registrations(ctx, &core)?;

        if let Some(call_fn) = symbols.call {
            let service: Arc<dyn RemoteService> = Arc::new(DylibRemoteService {
                active: Arc::clone(&self.state.active),
                gate: Arc::clone(&self.callback_gate),
                handle: Arc::clone(&self.handle_slot),
                call: call_fn,
            });
            core.register_remote_service(&self.config.id, self.config.id.to_string(), service)
                .map_err(|err| {
                    KernelError::Plugin(format!(
                        "dylib plugin `{}` failed to register remote service: {err}",
                        self.config.id
                    ))
                })?;
        }
        if let Some(hub) = &self.config.event_hub {
            self.attach_to_hub(hub, self.config.id.clone());
        }
        let cleanup_core = core.clone();
        let cleanup_id = self.config.id.clone();
        ctx.on_cleanup(move || {
            cleanup_core.remove_plugin(&cleanup_id);
        });
        Ok(())
    }

    fn on_enable(&mut self, _ctx: &mut PluginContext) -> Result<(), KernelError> {
        let symbols = self
            .symbols
            .ok_or_else(|| KernelError::Plugin("dylib plugin was already unloaded".into()))?;
        let handle = self
            .handle
            .ok_or_else(|| KernelError::Plugin("dylib plugin has no active handle".into()))?;
        self.state.active.store(true, Ordering::Release);
        let code = unsafe { (symbols.enable)(handle) };
        if code != NATIVE_OK {
            return Err(KernelError::Plugin(format!(
                "dylib plugin `{}` enable failed with code {code}",
                self.config.id
            )));
        }
        Ok(())
    }

    fn on_disable(&mut self, _ctx: &mut PluginContext) -> Result<(), KernelError> {
        let code = if let (Some(symbols), Some(handle)) = (self.symbols, self.handle) {
            let _guard = self.callback_gate.read().unwrap_or_else(|err| err.into_inner());
            unsafe { (symbols.disable)(handle) }
        } else {
            NATIVE_OK
        };
        self.shutdown()
            .map_err(|err| KernelError::Plugin(err.to_string()))?;
        if code != NATIVE_OK {
            return Err(KernelError::Plugin(format!(
                "dylib plugin `{}` disable failed with code {code}",
                self.config.id
            )));
        }
        Ok(())
    }

    fn on_unload(&mut self, _ctx: &mut PluginContext) -> Result<(), KernelError> {
        self.shutdown()
            .map_err(|err| KernelError::Plugin(err.to_string()))
    }
}

/// 实体批量行为适配器（ABI v1 `qexed_native_entity_tick_batch`）。
pub struct DylibEntityBehavior {
    active: Arc<AtomicBool>,
    gate: Arc<RwLock<()>>,
    handle: Arc<Mutex<Option<usize>>>,
    func: NativeEntityTickBatchFn,
}

impl qexed_kernel::EntityBehavior for DylibEntityBehavior {
    fn tick_batch(&self, entities: &mut [qexed_kernel::EntityState]) {
        if entities.is_empty() || !self.active.load(Ordering::Acquire) {
            return;
        }
        let _guard = self.gate.read().unwrap_or_else(|err| err.into_inner());
        let Some(handle) = self
            .handle
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .as_ref()
            .copied()
        else {
            return;
        };
        let mut native: Vec<NativeEntityState> = entities.iter().map(to_native_entity).collect();
        unsafe { (self.func)(handle as *mut c_void, native.as_mut_ptr(), native.len()) };
        for (dst, src) in entities.iter_mut().zip(native) {
            *dst = from_native_entity(src);
        }
    }
}

fn to_native_entity(state: &qexed_kernel::EntityState) -> NativeEntityState {
    NativeEntityState {
        entity_id: state.entity_id,
        type_raw_id: state.type_raw_id.as_u32(),
        pos: state.pos,
        yaw: state.yaw,
        pitch: state.pitch,
        alive: u8::from(state.alive),
    }
}

fn from_native_entity(state: NativeEntityState) -> qexed_kernel::EntityState {
    qexed_kernel::EntityState {
        entity_id: state.entity_id,
        type_raw_id: qexed_kernel::RawId(state.type_raw_id),
        pos: state.pos,
        yaw: state.yaw,
        pitch: state.pitch,
        alive: state.alive != ALIVE_FALSE,
    }
}

/// 区块源适配器（ABI v1 `qexed_native_generate_chunk`）。
pub struct DylibChunkSource {
    active: Arc<AtomicBool>,
    gate: Arc<RwLock<()>>,
    handle: Arc<Mutex<Option<usize>>>,
    func: NativeGenerateChunkFn,
}

impl DylibChunkSource {
    fn generate_in(&self, dimension: &str, x: i32, z: i32) -> Result<Vec<u8>, String> {
        if !self.active.load(Ordering::Acquire) {
            return Err("dylib plugin is inactive".to_string());
        }
        let _guard = self.gate.read().unwrap_or_else(|err| err.into_inner());
        let handle = self
            .handle
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .ok_or_else(|| "dylib plugin is inactive".to_string())?;
        let seed = std::env::var("QEXED_WORLD_SEED")
            .ok()
            .and_then(|value| value.trim().parse::<i64>().ok())
            .unwrap_or(12345);
        let dimension = dimension.as_bytes();
        unsafe {
            call_output_two_phase(|out, cap| {
                (self.func)(
                    handle as *mut c_void,
                    seed,
                    dimension.as_ptr(),
                    dimension.len(),
                    x,
                    z,
                    out,
                    cap,
                )
            })
        }
        .map_err(|code| format!("dylib chunk ({x}, {z}) failed with code {code}"))
    }
}

impl qexed_kernel::ChunkSource for DylibChunkSource {
    fn generate_chunk(&self, x: i32, z: i32) -> Result<Vec<u8>, String> {
        self.generate_in("minecraft:overworld", x, z)
    }

    fn generate_chunk_in(&self, dimension: &str, x: i32, z: i32) -> Result<Vec<u8>, String> {
        self.generate_in(dimension, x, z)
    }
}

/// 多消费者原生 DLL 事件枢纽：实现 `RemoteService`，可直接作为
/// `PLAY_EVENTS_SERVICE`（`qexed.play.events`）注册到 `CoreSdk`。
///
/// `dispatch` 方法将 `EventBatch` JSON 扇出给全部活跃 ABI v1 消费者
/// （调用 `qexed_native_call("dispatch", ...)`），并把各消费者的 `ActionBatch`
/// 合并为单个响应；单个消费者失败不影响其他消费者。
#[derive(Clone, Default)]
pub struct DylibEventHub {
    consumers: Arc<Mutex<Vec<HubConsumer>>>,
}

#[derive(Clone)]
struct HubConsumer {
    id: PluginId,
    active: Arc<AtomicBool>,
    gate: Arc<RwLock<()>>,
    handle: Arc<Mutex<Option<usize>>>,
    call: NativeCallFn,
}

impl DylibEventHub {
    /// 创建空枢纽。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 注册或替换一个消费者。
    pub fn register(
        &self,
        id: PluginId,
        active: Arc<AtomicBool>,
        gate: Arc<RwLock<()>>,
        handle: Arc<Mutex<Option<usize>>>,
        call: Option<NativeCallFn>,
    ) {
        let Some(call) = call else {
            return;
        };
        let mut guard = self
            .consumers
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        guard.retain(|consumer| consumer.id != id);
        guard.push(HubConsumer {
            id,
            active,
            gate,
            handle,
            call,
        });
    }

    /// 注销消费者（插件卸载时自动调用）。
    pub fn unregister(&self, id: &PluginId) {
        self.consumers
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .retain(|consumer| &consumer.id != id);
    }

    /// 当前已注册消费者数量。
    #[must_use]
    pub fn consumer_count(&self) -> usize {
        self.consumers
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .len()
    }

    /// 向全部活跃消费者扇出 `EventBatch` JSON，返回逐消费者结果。
    #[must_use]
    pub fn dispatch(&self, event_batch_json: &[u8]) -> Vec<(PluginId, Result<Vec<u8>, String>)> {
        let consumers = self
            .consumers
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .clone();
        consumers
            .into_iter()
            .filter(|consumer| consumer.active.load(Ordering::Acquire))
            .map(|consumer| {
                let result = call_hub_consumer(&consumer, METHOD_DISPATCH, event_batch_json);
                (consumer.id, result)
            })
            .collect()
    }

    /// 扇出并合并所有消费者的 `ActionBatch` JSON。
    pub fn dispatch_merged(&self, event_batch_json: &[u8]) -> Result<Vec<u8>, String> {
        let mut actions = Vec::new();
        for (_, result) in self.dispatch(event_batch_json) {
            let bytes = match result {
                Ok(bytes) => bytes,
                Err(err) => {
                    log::warn!(target: "qexed_dylib", "dylib event consumer failed: {err}");
                    continue;
                }
            };
            let value: serde_json::Value =
                serde_json::from_slice(&bytes).map_err(|err| err.to_string())?;
            match value.get("actions") {
                Some(serde_json::Value::Array(list)) => actions.extend(list.iter().cloned()),
                Some(_) => return Err("invalid ActionBatch: `actions` is not an array".to_string()),
                None if value.is_array() => actions.extend(value.as_array().unwrap().iter().cloned()),
                None => return Err("invalid ActionBatch: missing `actions`".to_string()),
            }
        }
        serde_json::to_vec(&serde_json::json!({ "actions": actions })).map_err(|err| err.to_string())
    }
}

impl RemoteService for DylibEventHub {
    fn call(&self, method: &str, payload: &[u8]) -> Result<Vec<u8>, String> {
        if method == DISPATCH_METHOD {
            self.dispatch_merged(payload)
        } else {
            Err(format!("unsupported dylib event hub method `{method}`"))
        }
    }

    fn notify(&self, _event: &str, payload: &[u8]) -> Result<(), String> {
        let _ = self.dispatch(payload);
        Ok(())
    }

    fn methods(&self) -> Vec<String> {
        vec![DISPATCH_METHOD.to_string()]
    }
}

struct DylibRemoteService {
    active: Arc<AtomicBool>,
    gate: Arc<RwLock<()>>,
    handle: Arc<Mutex<Option<usize>>>,
    call: NativeCallFn,
}

impl RemoteService for DylibRemoteService {
    fn call(&self, method: &str, payload: &[u8]) -> Result<Vec<u8>, String> {
        if !self.active.load(Ordering::Acquire) {
            return Err("dylib plugin is inactive".to_string());
        }
        let _guard = self.gate.read().unwrap_or_else(|err| err.into_inner());
        let handle = self
            .handle
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .ok_or_else(|| "dylib plugin is inactive".to_string())?;
        unsafe {
            call_output_two_phase(|out, cap| {
                (self.call)(
                    handle as *mut c_void,
                    method.as_ptr(),
                    method.len(),
                    payload.as_ptr(),
                    payload.len(),
                    out,
                    cap,
                )
            })
        }
        .map_err(|code| format!("dylib call `{method}` failed with code {code}"))
    }

    fn notify(&self, event: &str, payload: &[u8]) -> Result<(), String> {
        let _ = self.call(event, payload);
        Ok(())
    }

    fn methods(&self) -> Vec<String> {
        Vec::new()
    }
}

// ── 内部实现 ──────────────────────────────────────────────────────────────

fn load_library(
    config: &DylibPluginConfig,
    path: &Path,
) -> Result<(NativeSymbols, Library), DylibError> {
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase);
    if !matches!(ext.as_deref(), Some("dll" | "so" | "dylib")) {
        return Err(DylibError::InvalidPath {
            path: path.to_path_buf(),
            reason: "entry must be a .dll/.so/.dylib dynamic library".to_string(),
        });
    }
    let library = unsafe { Library::new(path) }.map_err(|source| DylibError::Load {
        path: path.to_path_buf(),
        source,
    })?;
    let symbols = NativeSymbols {
        abi_version: required_symbol(&library, SYM_ABI_VERSION)?,
        describe: required_symbol(&library, SYM_DESCRIBE)?,
        create: required_symbol(&library, SYM_CREATE)?,
        register: required_symbol(&library, SYM_REGISTER)?,
        enable: required_symbol(&library, SYM_ENABLE)?,
        disable: required_symbol(&library, SYM_DISABLE)?,
        unload: required_symbol(&library, SYM_UNLOAD)?,
        destroy: required_symbol(&library, SYM_DESTROY)?,
        tick: optional_symbol(&library, SYM_TICK),
        call: optional_symbol(&library, SYM_CALL),
        entity_tick_batch: optional_symbol(&library, SYM_ENTITY_TICK_BATCH),
        generate_chunk: optional_symbol(&library, SYM_GENERATE_CHUNK),
    };
    let version = unsafe { (symbols.abi_version)() };
    if version != NATIVE_ABI_VERSION {
        return Err(DylibError::AbiVersion {
            plugin: version,
            host: NATIVE_ABI_VERSION,
        });
    }
    let info = unsafe { (symbols.describe)() };
    if info.abi_version != NATIVE_ABI_VERSION {
        return Err(DylibError::AbiVersion {
            plugin: info.abi_version,
            host: NATIVE_ABI_VERSION,
        });
    }
    let Some((describe_id, describe_version)) = (unsafe { describe_strings(&info) }) else {
        return Err(DylibError::DescribeIdMismatch {
            describe: String::new(),
            manifest: config.id.as_str().to_string(),
        });
    };
    if describe_id != config.id.as_str() {
        return Err(DylibError::DescribeIdMismatch {
            describe: describe_id.to_string(),
            manifest: config.id.as_str().to_string(),
        });
    }
    // 版本差异仅记录，不阻断加载（与 T1 NativeLoader 一致）。
    let _ = describe_version;
    Ok((symbols, library))
}

fn required_symbol<T: Copy>(library: &Library, name: &'static str) -> Result<T, DylibError> {
    unsafe { library.get::<T>(name.as_bytes()) }
        .map(|symbol| *symbol)
        .map_err(|_| DylibError::MissingSymbol(name))
}

fn optional_symbol<T: Copy>(library: &Library, name: &'static str) -> Option<T> {
    unsafe { library.get::<T>(name.as_bytes()) }
        .ok()
        .map(|symbol| *symbol)
}

fn make_host_api(state: &Arc<DylibHostState>) -> NativeHostApi {
    let mut api = NativeHostApi::new(Arc::as_ptr(state).cast_mut().cast::<c_void>());
    api.log = Some(host_log);
    api.config_read = Some(host_config_read);
    api.config_write = Some(host_config_write);
    api.call_service = Some(host_call_service);
    api.register_command = Some(host_register_command);
    api.register_tick = Some(host_register_tick);
    api
}

/// # Safety
/// `user_data` 必须指向由 `Arc<DylibHostState>` 持有的有效宿主状态。
unsafe fn host_state<'a>(user_data: *mut c_void) -> Option<&'a DylibHostState> {
    if user_data.is_null() {
        return None;
    }
    Some(unsafe { &*user_data.cast::<DylibHostState>() })
}

unsafe extern "C" fn host_log(level: u8, message: *const u8, len: usize) {
    let Some(text) = (unsafe { str_from_raw(message, len) }) else {
        return;
    };
    let prefix = LAST_LOG_ID
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .clone()
        .unwrap_or_else(|| "unknown".to_string());
    match level {
        LOG_LEVEL_ERROR => log::error!(target: "qexed_dylib", "[dylib:{prefix}] {text}"),
        LOG_LEVEL_WARN => log::warn!(target: "qexed_dylib", "[dylib:{prefix}] {text}"),
        LOG_LEVEL_INFO => log::info!(target: "qexed_dylib", "[dylib:{prefix}] {text}"),
        LOG_LEVEL_DEBUG => log::debug!(target: "qexed_dylib", "[dylib:{prefix}] {text}"),
        LOG_LEVEL_TRACE => log::trace!(target: "qexed_dylib", "[dylib:{prefix}] {text}"),
        _ => {}
    }
}

static LAST_LOG_ID: std::sync::OnceLock<Mutex<Option<String>>> = std::sync::OnceLock::new();

fn set_active_log_id(id: &PluginId) {
    *LAST_LOG_ID
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|err| err.into_inner()) = Some(id.as_str().to_string());
}

unsafe extern "C" fn host_call_service(
    user_data: *mut c_void,
    service: *const u8,
    service_len: usize,
    method: *const u8,
    method_len: usize,
    request: *const u8,
    request_len: usize,
    out_ptr: *mut u8,
    out_cap: usize,
) -> i64 {
    let Some(state) = (unsafe { host_state(user_data) }) else {
        return NATIVE_ERR;
    };
    if !state.active.load(Ordering::Acquire) {
        return NATIVE_ERR;
    }
    let (Some(service), Some(method), Some(request)) = (
        unsafe { str_from_raw(service, service_len) },
        unsafe { str_from_raw(method, method_len) },
        unsafe { slice_from_raw(request, request_len) },
    ) else {
        return NATIVE_ERR;
    };
    let response = match service {
        HOST_SERVICE_PLAYERS if method == "online_players" => {
            state.bridge().online_players().map(String::into_bytes)
        }
        HOST_SERVICE_LOBBY if method == "state" => {
            state.bridge().lobby_state().map(String::into_bytes)
        }
        HOST_SERVICE_MESSAGE if method == "send_player_message" => {
            decode_message_request(request)
                .and_then(|(player, message)| state.bridge().send_player_message(&player, &message))
                .map(|()| Vec::new())
        }
        HOST_SERVICE_BOSSBAR
            if matches!(method, "set_boss_bar" | "remove_boss_bar") =>
        {
            decode_bossbar_request(request, method == "remove_boss_bar")
                .and_then(|(id, spec)| state.bridge().set_boss_bar(&id, &spec))
                .map(|()| Vec::new())
        }
        HOST_SERVICE_EVENTS if method == "subscribe" => {
            match unsafe { str_from_raw(request.as_ptr(), request.len()) } {
                Some(name) if !name.is_empty() && name.len() <= 128 => {
                    state
                        .subscriptions
                        .lock()
                        .unwrap_or_else(|err| err.into_inner())
                        .push(name.to_string());
                    Ok(Vec::new())
                }
                _ => Err("invalid event name".to_string()),
            }
        }
        HOST_SERVICE_STATUS if method == "health" => Ok(serde_json::json!({
            "active": state.active.load(Ordering::Acquire),
            "abi_version": NATIVE_ABI_VERSION,
            "commands": state.commands.lock().unwrap_or_else(|err| err.into_inner()).len(),
            "subscriptions": state.subscriptions.lock().unwrap_or_else(|err| err.into_inner()).len(),
        })
        .to_string()
        .into_bytes()),
        _ => state.bridge().call_service(service, method, request),
    };
    match response {
        Ok(bytes) => unsafe { write_output(&bytes, out_ptr, out_cap) },
        Err(_) => NATIVE_ERR,
    }
}

fn decode_message_request(request: &[u8]) -> Result<(String, String), String> {
    let value: serde_json::Value = serde_json::from_slice(request).map_err(|err| err.to_string())?;
    let player = value
        .get("player")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_string();
    let message = value
        .get("message")
        .and_then(serde_json::Value::as_str)
        .ok_or("missing message")?
        .to_string();
    Ok((player, message))
}

fn decode_bossbar_request(request: &[u8], remove: bool) -> Result<(String, String), String> {
    let value: serde_json::Value = serde_json::from_slice(request).map_err(|err| err.to_string())?;
    let id = value
        .get("id")
        .and_then(serde_json::Value::as_str)
        .ok_or("missing bossbar id")?
        .to_string();
    if id.is_empty() {
        return Err("empty bossbar id".to_string());
    }
    let spec = if remove {
        String::new()
    } else {
        value
            .get("spec")
            .map(serde_json::Value::to_string)
            .unwrap_or_default()
    };
    Ok((id, spec))
}

unsafe extern "C" fn host_register_command(
    user_data: *mut c_void,
    name: *const u8,
    name_len: usize,
    description: *const u8,
    description_len: usize,
    callback: NativeCommandCallbackFn,
    callback_data: *mut c_void,
) -> i32 {
    let Some(state) = (unsafe { host_state(user_data) }) else {
        return -1;
    };
    if !state.active.load(Ordering::Acquire) {
        return -1;
    }
    let (Some(name), Some(description)) = (
        unsafe { str_from_raw(name, name_len) },
        unsafe { str_from_raw(description, description_len) },
    ) else {
        return -1;
    };
    if !valid_event_or_command_name(name) || name.len() > 64 {
        return -1;
    }
    let Some(core) = state
        .core
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .clone()
    else {
        return -1;
    };
    let active = Arc::clone(&state.active);
    let gate = Arc::clone(&state.callback_gate);
    let cb_data = SendPtr(callback_data);
    let command = ServerCommand::new(name, description, move |args| {
        if !active.load(Ordering::Acquire) {
            return "dylib plugin is inactive".to_string();
        }
        let _guard = gate.read().unwrap_or_else(|err| err.into_inner());
        if !active.load(Ordering::Acquire) {
            return "dylib plugin is inactive".to_string();
        }
        let Ok(args_json) = serde_json::to_vec(args) else {
            return "invalid command arguments".to_string();
        };
        let output = unsafe {
            call_output_two_phase(|out_ptr, out_cap| {
                invoke_command_callback(callback, cb_data, &args_json, out_ptr, out_cap)
            })
        };
        match output {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(code) => format!("command failed with code {code}"),
        }
    });
    let registered_name = command.name.clone();
    if core
        .register_server_command(&state.id, command)
        .is_err()
    {
        return -1;
    }
    state
        .commands
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .push(registered_name);
    NATIVE_OK
}

fn invoke_command_callback(
    callback: NativeCommandCallbackFn,
    data: SendPtr,
    args_json: &[u8],
    out_ptr: *mut u8,
    out_cap: usize,
) -> i64 {
    unsafe {
        callback(
            data.0,
            args_json.as_ptr(),
            args_json.len(),
            out_ptr,
            out_cap,
        )
    }
}

unsafe extern "C" fn host_register_tick(
    user_data: *mut c_void,
    interval_ms: u32,
    callback: NativeTickCallbackFn,
    callback_data: *mut c_void,
) -> i32 {
    let Some(state) = (unsafe { host_state(user_data) }) else {
        return -1;
    };
    if !state.active.load(Ordering::Acquire) {
        return -1;
    }
    state
        .tick_requests
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .push(TickRegistration {
            interval_ms,
            callback,
            user_data: callback_data,
        });
    NATIVE_OK
}

unsafe extern "C" fn host_config_read(
    user_data: *mut c_void,
    path: *const u8,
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
    let Some(file) = resolve_config_path(state, path, path_len, false) else {
        return NATIVE_ERR;
    };
    let Ok(bytes) = std::fs::read(file) else {
        return NATIVE_ERR;
    };
    unsafe { write_output(&bytes, out_ptr, out_cap) }
}

unsafe extern "C" fn host_config_write(
    user_data: *mut c_void,
    path: *const u8,
    path_len: usize,
    data: *const u8,
    data_len: usize,
) -> i32 {
    let Some(state) = (unsafe { host_state(user_data) }) else {
        return -1;
    };
    if !state.active.load(Ordering::Acquire) {
        return -1;
    }
    let Some(file) = resolve_config_path(state, path, path_len, true) else {
        return -1;
    };
    let Some(bytes) = (unsafe { slice_from_raw(data, data_len) }) else {
        return -1;
    };
    let Some(parent) = file.parent() else {
        return -1;
    };
    if std::fs::create_dir_all(parent).is_err() || std::fs::write(file, bytes).is_err() {
        return -1;
    }
    NATIVE_OK
}

fn valid_event_or_command_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':' | '.'))
}

/// 校验配置相对路径：仅允许插件私有 `config` 目录内的普通相对路径段。
#[must_use]
pub fn safe_config_rel(path: &str) -> Option<PathBuf> {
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
    (!out.as_os_str().is_empty()).then_some(out)
}

fn resolve_config_path(
    state: &DylibHostState,
    path_ptr: *const u8,
    path_len: usize,
    write: bool,
) -> Option<PathBuf> {
    let raw = unsafe { str_from_raw(path_ptr, path_len) }?;
    let rel = safe_config_rel(raw)?;
    let capability = format!("config/{}", rel.to_string_lossy().replace('\\', "/"));
    let allowed = if write {
        state.capabilities.allows_fs_write(&capability)
    } else {
        state.capabilities.allows_fs_read(&capability)
    };
    if !allowed {
        return None;
    }
    let base = state.paths.config_dir();
    let full = base.join(rel);
    let parent = full.parent()?;
    if let (Ok(canon_base), Ok(canon_parent)) =
        (std::fs::canonicalize(&base), std::fs::canonicalize(parent))
        && !canon_parent.starts_with(canon_base)
    {
        return None;
    }
    Some(full)
}

/// 解析清单 `entry` 为候选动态库路径，保证相对入口不逃逸插件目录。
///
/// 依次尝试原样、平台扩展名（`.dll`/`.so`/`.dylib`）与 `lib` 前缀变体；仅返回真实存在
/// 且（相对入口）经 `canonicalize` 确认位于 `plugin_dir` 内的文件。
pub fn resolve_library_candidates(
    entry: &Path,
    plugin_dir: &Path,
) -> Result<Vec<PathBuf>, DylibError> {
    let platform_ext = std::env::consts::DLL_EXTENSION;
    let relative = !entry.is_absolute();
    let candidates = if relative {
        if entry
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_)))
        {
            return Err(DylibError::InvalidPath {
                path: entry.to_path_buf(),
                reason: "relative entry must stay inside plugin directory".to_string(),
            });
        }
        let base = plugin_dir.join(entry);
        let mut list = vec![base.clone()];
        if base.extension().and_then(|ext| ext.to_str()) != Some(platform_ext) {
            list.push(base.with_extension(platform_ext));
        }
        if let Some(file_name) = base.file_name().and_then(|name| name.to_str()) {
            let prefixed = base.with_file_name(format!("{}{}", std::env::consts::DLL_PREFIX, file_name));
            list.push(prefixed.clone());
            if prefixed.extension().and_then(|ext| ext.to_str()) != Some(platform_ext) {
                list.push(prefixed.with_extension(platform_ext));
            }
        }
        list
    } else {
        vec![entry.to_path_buf()]
    };
    let plugin_root = relative.then(|| std::fs::canonicalize(plugin_dir).ok()).flatten();
    let mut found = Vec::new();
    for candidate in candidates {
        if !candidate.is_file() {
            continue;
        }
        if let Some(root) = &plugin_root
            && let Ok(canon) = std::fs::canonicalize(&candidate)
            && !canon.starts_with(root)
        {
            continue;
        }
        if !found.contains(&candidate) {
            found.push(candidate);
        }
    }
    if found.is_empty() {
        return Err(DylibError::InvalidPath {
            path: entry.to_path_buf(),
            reason: "no matching dynamic library found".to_string(),
        });
    }
    Ok(found)
}

fn call_hub_consumer(
    consumer: &HubConsumer,
    method: &str,
    payload: &[u8],
) -> Result<Vec<u8>, String> {
    if !consumer.active.load(Ordering::Acquire) {
        return Err("dylib consumer is inactive".to_string());
    }
    let _guard = consumer.gate.read().unwrap_or_else(|err| err.into_inner());
    let handle = consumer
        .handle
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .ok_or_else(|| "dylib consumer has no handle".to_string())?;
    unsafe {
        call_output_two_phase(|out, cap| {
            (consumer.call)(
                handle as *mut c_void,
                method.as_ptr(),
                method.len(),
                payload.as_ptr(),
                payload.len(),
                out,
                cap,
            )
        })
    }
    .map_err(|code| format!("dylib `{}` call `{method}` failed: {code}", consumer.id))
}

impl DylibPlugin {
    fn drain_registrations(
        &self,
        ctx: &mut PluginContext,
        core: &CoreSdk,
    ) -> Result<(), KernelError> {
        let symbols = self
            .symbols
            .ok_or_else(|| KernelError::Plugin("dylib plugin was already unloaded".into()))?;
        let pending = std::mem::take(
            &mut *self
                .state
                .tick_requests
                .lock()
                .unwrap_or_else(|err| err.into_inner()),
        );
        // 导出 `qexed_native_tick` 优先；否则消费 `register_tick` 请求。
        if let Some(tick_fn) = symbols.tick {
            let budget = ctx.budget();
            let active = Arc::clone(&self.state.active);
            let gate = Arc::clone(&self.callback_gate);
            let handle = Arc::clone(&self.handle_slot);
            let id = self.config.id.clone();
            ctx.register_system_fn(
                Phase::PreTick,
                SystemDescriptor::new("dylib:tick").with_plugin(id.clone()),
                move |sys| {
                    if !active.load(Ordering::Acquire) {
                        return;
                    }
                    let _guard = gate.read().unwrap_or_else(|err| err.into_inner());
                    let Some(h) = handle
                        .lock()
                        .unwrap_or_else(|err| err.into_inner())
                        .as_ref()
                        .copied()
                    else {
                        return;
                    };
                    if let Ok(mut b) = budget.lock() {
                        b.reset_tick();
                    }
                    let start = Instant::now();
                    unsafe { tick_fn(h as *mut c_void, sys.tick, 50) };
                    record_tick_budget(&budget, &id, start);
                },
            );
        }
        for reg in pending {
            if symbols.tick.is_some() {
                continue;
            }
            let budget = ctx.budget();
            let active = Arc::clone(&self.state.active);
            let gate = Arc::clone(&self.callback_gate);
            let handle = Arc::clone(&self.handle_slot);
            let id = self.config.id.clone();
            let cb_data = reg.user_data as usize;
            let mut last_fire_ms: u64 = 0;
            ctx.register_system_fn(
                Phase::PreTick,
                SystemDescriptor::new("dylib:tick").with_plugin(id.clone()),
                move |sys| {
                    let now_ms = sys.tick.saturating_mul(50);
                    if reg.interval_ms > 0
                        && last_fire_ms > 0
                        && now_ms.saturating_sub(last_fire_ms) < u64::from(reg.interval_ms)
                    {
                        return;
                    }
                    if !active.load(Ordering::Acquire) {
                        return;
                    }
                    let _guard = gate.read().unwrap_or_else(|err| err.into_inner());
                    if handle
                        .lock()
                        .unwrap_or_else(|err| err.into_inner())
                        .is_none()
                    {
                        return;
                    }
                    last_fire_ms = now_ms;
                    if let Ok(mut b) = budget.lock() {
                        b.reset_tick();
                    }
                    let start = Instant::now();
                    unsafe { (reg.callback)(cb_data as *mut c_void, sys.tick, 50) };
                    record_tick_budget(&budget, &id, start);
                },
            );
        }
        let cleanup_core = core.clone();
        let cleanup_id = self.config.id.clone();
        let state = Arc::clone(&self.state);
        ctx.on_cleanup(move || {
            state.active.store(false, Ordering::Release);
            let commands = std::mem::take(
                &mut *state.commands.lock().unwrap_or_else(|err| err.into_inner()),
            );
            for name in commands {
                cleanup_core.unregister_server_command(&cleanup_id, &name);
            }
        });
        Ok(())
    }
}

fn record_tick_budget(budget: &Arc<Mutex<qexed_kernel::PluginBudget>>, id: &PluginId, start: Instant) {
    let elapsed_ms = start.elapsed().as_secs_f32() * 1000.0;
    if let Ok(mut guard) = budget.lock()
        && guard.record_tick(elapsed_ms)
    {
        log::warn!(target: "qexed_dylib", "[dylib:{id}] tick exceeded budget {:.2}ms (elapsed {:.2}ms)", guard.tick_budget_ms, elapsed_ms);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qexed_sdk_core::ServerCommandRegistry;

    #[test]
    fn config_rel_path_is_isolated() {
        assert_eq!(safe_config_rel("settings.yml"), Some(PathBuf::from("settings.yml")));
        assert_eq!(safe_config_rel("./sub/a.json"), Some(PathBuf::from("sub/a.json")));
        for bad in [
            "",
            "..",
            "../secret.txt",
            "sub/../../secret.txt",
            "/etc/passwd",
            "C:\\Windows\\win.ini",
            "sub\\file",
            "a\0b",
        ] {
            assert_eq!(safe_config_rel(bad), None, "must reject `{bad}`");
        }
    }

    #[test]
    fn entry_candidates_reject_traversal_and_missing_library() {
        let base = std::env::temp_dir().join(format!(
            "qexed_dylib_host_paths_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let plugin_dir = base.join("plugins").join("demo");
        std::fs::create_dir_all(&plugin_dir).unwrap();
        let suffix = std::env::consts::DLL_SUFFIX;
        let candidate = plugin_dir.join(format!("demo{suffix}"));
        std::fs::write(&candidate, b"not a real library").unwrap();
        assert!(resolve_library_candidates(Path::new("demo"), &plugin_dir)
            .unwrap()
            .contains(&candidate));
        assert!(resolve_library_candidates(Path::new("../demo/demo"), &plugin_dir).is_err());
        assert!(resolve_library_candidates(Path::new("missing.so"), &plugin_dir).is_err());
        assert!(resolve_library_candidates(&candidate, &plugin_dir)
            .unwrap()
            .contains(&candidate));
        let _ = std::fs::remove_dir_all(&base);
    }

    struct RecordingBridge {
        players: String,
        lobby: String,
        messages: Mutex<Vec<(String, String)>>,
        bars: Mutex<Vec<(String, String)>>,
        services: Mutex<Vec<(String, String)>>,
    }

    impl HostBridge for RecordingBridge {
        fn send_player_message(&self, player: &str, message: &str) -> Result<(), String> {
            self.messages
                .lock()
                .unwrap()
                .push((player.to_string(), message.to_string()));
            Ok(())
        }

        fn set_boss_bar(&self, bar_id: &str, spec: &str) -> Result<(), String> {
            self.bars
                .lock()
                .unwrap()
                .push((bar_id.to_string(), spec.to_string()));
            Ok(())
        }

        fn online_players(&self) -> Result<String, String> {
            Ok(self.players.clone())
        }

        fn lobby_state(&self) -> Result<String, String> {
            Ok(self.lobby.clone())
        }

        fn call_service(&self, service: &str, method: &str, payload: &[u8]) -> Result<Vec<u8>, String> {
            self.services
                .lock()
                .unwrap()
                .push((format!("{service}.{method}"), String::from_utf8_lossy(payload).into_owned()));
            Ok(b"ok".to_vec())
        }
    }

    fn test_state(bridge: Arc<dyn HostBridge>, capabilities: Capabilities) -> Arc<DylibHostState> {
        let root = std::env::temp_dir().join("qexed_dylib_host_unit");
        Arc::new(DylibHostState {
            id: PluginId::new("demo.dylib"),
            core: Mutex::new(Some(CoreSdk::new())),
            bridge: RwLock::new(bridge),
            paths: PluginPaths::new(root, "demo.dylib"),
            capabilities,
            active: Arc::new(AtomicBool::new(true)),
            commands: Mutex::new(Vec::new()),
            tick_requests: Mutex::new(Vec::new()),
            subscriptions: Mutex::new(Vec::new()),
            callback_gate: Arc::new(RwLock::new(())),
        })
    }

    unsafe extern "C" fn test_cmd_cb(
        _data: *mut c_void,
        args: *const u8,
        args_len: usize,
        out_ptr: *mut u8,
        out_cap: usize,
    ) -> i64 {
        let args = unsafe { str_from_raw(args, args_len) }.unwrap_or("");
        unsafe { write_output(args.as_bytes(), out_ptr, out_cap) }
    }

    #[test]
    fn host_api_commands_extended_services_and_inactive_gate() {
        let bridge = Arc::new(RecordingBridge {
            players: r#"[{"name":"Alice"}]"#.to_string(),
            lobby: r#"{"server":"lobby"}"#.to_string(),
            messages: Mutex::new(Vec::new()),
            bars: Mutex::new(Vec::new()),
            services: Mutex::new(Vec::new()),
        });
        let state = test_state(bridge.clone(), Capabilities::default());
        let api = make_host_api(&state);
        let cmd_name = b"dylib_echo";
        let cmd_desc = b"echo";
        assert_eq!(
            unsafe {
                (api.register_command.unwrap())(
                    api.user_data,
                    cmd_name.as_ptr(),
                    cmd_name.len(),
                    cmd_desc.as_ptr(),
                    cmd_desc.len(),
                    test_cmd_cb,
                    std::ptr::null_mut(),
                )
            },
            NATIVE_OK
        );
        let core = state.core.lock().unwrap().clone().unwrap();
        assert_eq!(
            core.invoke_server_command("dylib_echo", &["hello"]).as_deref(),
            Some("[\"hello\"]")
        );

        let call_output = |service: &[u8], method: &[u8], req: &[u8]| unsafe {
            call_output_two_phase(|out, cap| {
                (api.call_service.unwrap())(
                    api.user_data,
                    service.as_ptr(),
                    service.len(),
                    method.as_ptr(),
                    method.len(),
                    req.as_ptr(),
                    req.len(),
                    out,
                    cap,
                )
            })
        };
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(
                &call_output(HOST_SERVICE_PLAYERS.as_bytes(), b"online_players", b"{}").unwrap()
            )
            .unwrap()[0]["name"],
            "Alice"
        );
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(
                &call_output(HOST_SERVICE_LOBBY.as_bytes(), b"state", b"{}").unwrap()
            )
            .unwrap()["server"],
            "lobby"
        );
        assert!(call_output(
            HOST_SERVICE_MESSAGE.as_bytes(),
            b"send_player_message",
            br#"{"player":"Alice","message":"hi"}"#
        )
        .is_ok());
        assert!(call_output(
            HOST_SERVICE_BOSSBAR.as_bytes(),
            b"set_boss_bar",
            br#"{"id":"b1","spec":{"title":"hi"}}"#
        )
        .is_ok());
        assert_eq!(
            bridge.messages.lock().unwrap().as_slice(),
            &[("Alice".to_string(), "hi".to_string())]
        );
        assert_eq!(bridge.bars.lock().unwrap().len(), 1);
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(
                &call_output(HOST_SERVICE_STATUS.as_bytes(), b"health", b"{}").unwrap()
            )
            .unwrap()["abi_version"],
            1
        );

        state.active.store(false, Ordering::Release);
        assert!(call_output(HOST_SERVICE_PLAYERS.as_bytes(), b"online_players", b"{}").is_err());
        core.unregister_server_command(&state.id, "dylib_echo");
        assert!(core.invoke_server_command("dylib_echo", &[]).is_none());
        drop(ServerCommandRegistry::new());
    }

    #[test]
    fn config_read_write_respect_capabilities_and_isolation() {
        let base = std::env::temp_dir().join(format!(
            "qexed_dylib_config_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let bridge = Arc::new(RecordingBridge {
            players: String::new(),
            lobby: String::new(),
            messages: Mutex::new(Vec::new()),
            bars: Mutex::new(Vec::new()),
            services: Mutex::new(Vec::new()),
        });
        let state = Arc::new(DylibHostState {
            id: PluginId::new("demo.dylib"),
            core: Mutex::new(None),
            bridge: RwLock::new(bridge),
            paths: PluginPaths::new(&base, "demo.dylib"),
            capabilities: Capabilities {
                fs_read: vec!["config/**".to_string()],
                fs_write: vec!["config/cache/*".to_string()],
                ..Capabilities::default()
            },
            active: Arc::new(AtomicBool::new(true)),
            commands: Mutex::new(Vec::new()),
            tick_requests: Mutex::new(Vec::new()),
            subscriptions: Mutex::new(Vec::new()),
            callback_gate: Arc::new(RwLock::new(())),
        });
        let api = make_host_api(&state);
        let good = b"cache/a.txt";
        let data = b"value";
        assert_eq!(
            unsafe {
                (api.config_write.unwrap())(
                    api.user_data,
                    good.as_ptr(),
                    good.len(),
                    data.as_ptr(),
                    data.len(),
                )
            },
            NATIVE_OK
        );
        let read = unsafe {
            call_output_two_phase(|out, cap| {
                (api.config_read.unwrap())(api.user_data, good.as_ptr(), good.len(), out, cap)
            })
        }
        .unwrap();
        assert_eq!(read, data);
        for bad in ["../outside.txt", "settings.yml", "/abs.txt", "sub\\x"] {
            let bytes = bad.as_bytes();
            assert_eq!(
                unsafe {
                    (api.config_write.unwrap())(
                        api.user_data,
                        bytes.as_ptr(),
                        bytes.len(),
                        data.as_ptr(),
                        data.len(),
                    )
                },
                -1,
                "must deny `{bad}`"
            );
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}
