//! `qexed_play_plugin`：26.4.1（协议 779）Play 世界逻辑 T0 静态插件。
//!
//! 把原先硬编码在服务端入口中的 `qexed_play_world::{PlayWorld, PlayWorldHooks}`
//! 包装为独立插件（清单 id [`PlayWorldPlugin::ID`] = `qexed.play.26_4_1`）：
//! - `on_register` 中经 `ctx.require::<CoreSdk>()` / `ctx.require::<HookRegistry>()`
//!   取得核心 SDK 与钩子聚合表，创建 `PlayWorld` 并注册 [`PlayHooks`]；
//! - 仅在服务端主 MC 版本为经 `qexed_translate` 投影到 779 权威层的协议家族
//!   （`qexed_play_world::supports_native_world`，764..=779，含 26.3/777 与
//!   26.4.1/779）时激活：每次钩子调用先读取 `CoreSdk::primary_protocol()`，
//!   主版本被插件改为其它受支持版本时本插件自动停用（退化到 `qexed_play`
//!   最小 Play 基线，不追加 779 世界帧/命令/keepalive）；
//! - `ctx.on_cleanup` 移除本插件钩子并回滚自身设置的主版本；禁用/卸载/失败时自动生效。
//!
//! 未加载本插件时服务端仅保留 `qexed_play` 最小 Play 基线（54 协议矩阵零变化）。

use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use bytes::BytesMut;
use qexed_kernel::{KernelError, Plugin, PluginContext, PluginManifest};
use qexed_packet::net_types::GameProfile;
use qexed_play::PlayHooks;
use qexed_play_world::{PlayWorld, PlayWorldHooks, supports_native_world};
use qexed_plugin::{HookRegistry, LoginHooks};
use qexed_sdk_core::CoreSdk;

/// 本插件声明的 26.4.1 协议号。
pub const PLAY_PROTOCOL: i32 = 779;

/// 按服务端主 MC 版本门控的 Play 钩子包装：主版本属于经 `qexed_translate`
/// 投影到 779 权威层的协议家族（[`supports_native_world`]，`764..=779`，含
/// 26.3/777 与 26.4.1/779）时委托给内层 [`PlayWorldHooks`]；其它旧协议主版本
/// 自动停用，退化到 `qexed_play` 最小 Play 基线。
struct PrimaryProtocolGate {
    core: CoreSdk,
    inner: PlayWorldHooks,
}

impl PrimaryProtocolGate {
    fn active(&self) -> bool {
        supports_native_world(self.core.primary_protocol())
    }
}

impl PlayHooks for PrimaryProtocolGate {
    fn on_play_enter(
        &self,
        protocol: i32,
        profile: &GameProfile,
        baseline: &mut Vec<(&'static str, Vec<u8>)>,
    ) {
        if self.active() {
            self.inner.on_play_enter(protocol, profile, baseline);
        }
    }

    fn tick_interval(&self) -> Option<Duration> {
        if self.active() {
            self.inner.tick_interval()
        } else {
            None
        }
    }

    fn on_tick(
        &self,
        protocol: i32,
        tick: u64,
        profile: &GameProfile,
    ) -> Vec<(&'static str, Vec<u8>)> {
        if self.active() {
            self.inner.on_tick(protocol, tick, profile)
        } else {
            Vec::new()
        }
    }

    fn pending_work(&self) -> bool {
        self.active() && self.inner.pending_work()
    }

    fn on_clientbound(&self, protocol: i32, name: &str, payload: &mut Vec<u8>) -> bool {
        !self.active() || self.inner.on_clientbound(protocol, name, payload)
    }

    fn on_serverbound(&self, protocol: i32, frame: &mut BytesMut) -> bool {
        !self.active() || self.inner.on_serverbound(protocol, frame)
    }

    fn on_serverbound_reply(
        &self,
        protocol: i32,
        profile: &GameProfile,
        frame: &mut BytesMut,
    ) -> Vec<(&'static str, Vec<u8>)> {
        if self.active() {
            self.inner.on_serverbound_reply(protocol, profile, frame)
        } else {
            Vec::new()
        }
    }

    fn on_play_exit_profile(&self, protocol: i32, profile: &GameProfile) {
        if self.active() {
            self.inner.on_play_exit_profile(protocol, profile);
        }
    }

    fn on_play_exit(&self, protocol: i32) {
        if self.active() {
            self.inner.on_play_exit(protocol);
        }
    }
}

/// 登录准入闸门：原生世界协议家族激活时按 `PlayWorld` 的 OP/白名单/封禁规则
/// 在档案确定后拒绝登录（`Err(reason)` 由 login 阶段发送 `login_disconnect`），
/// 并把 Velocity 登录期验签通过的转发地址注入 `PlayWorld` 供 `IP` 子通道使用。
pub struct WorldLoginGate {
    core: CoreSdk,
    world: Arc<PlayWorld>,
}

impl WorldLoginGate {
    pub fn new(core: CoreSdk, world: Arc<PlayWorld>) -> Self {
        Self { core, world }
    }
}

impl LoginHooks for WorldLoginGate {
    fn on_profile_ready(&self, _protocol: i32, profile: &GameProfile) -> Result<(), String> {
        if !supports_native_world(self.core.primary_protocol()) {
            return Ok(());
        }
        match self
            .world
            .login_rejection(&profile.uuid, &profile.username)
        {
            Some(reason) => Err(reason),
            None => Ok(()),
        }
    }

    fn on_forwarded_address(&self, _protocol: i32, profile: &GameProfile, address: &str) {
        if !supports_native_world(self.core.primary_protocol()) {
            return;
        }
        self.world
            .set_player_forwarded_address(&profile.uuid, address);
    }
}

/// 当前已注册且未卸载的 `PlayWorld` 句柄（供服务端 RCON / stdin 控制台与游戏内 `/`
/// 共用同一命令解析与世界状态）。
static ACTIVE_WORLD: OnceLock<Mutex<Option<Arc<PlayWorld>>>> = OnceLock::new();

fn active_world_slot() -> &'static Mutex<Option<Arc<PlayWorld>>> {
    ACTIVE_WORLD.get_or_init(|| Mutex::new(None))
}

/// 返回已启用的 `PlayWorldPlugin` 所持有的世界句柄；插件未加载或已卸载时为 `None`。
pub fn active_world() -> Option<Arc<PlayWorld>> {
    active_world_slot()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// 26.4.1（协议 779）Play 世界逻辑插件。
pub struct PlayWorldPlugin {
    /// 插件注册后取得的 SDK 句柄（用于活动状态观测）。
    core: Option<CoreSdk>,
    /// 本插件持有的原生世界状态（插件创建，卸载时随引用释放）。
    world: Option<Arc<PlayWorld>>,
    /// 原始 779 世界钩子（测试/观测使用）。
    hooks: Option<PlayWorldHooks>,
}

impl Default for PlayWorldPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayWorldPlugin {
    /// 插件 id（与 `plugin.toml` 一致）。
    pub const ID: &'static str = "qexed.play.26_4_1";

    /// 创建尚未注册的插件实例。
    pub fn new() -> Self {
        Self {
            core: None,
            world: None,
            hooks: None,
        }
    }

    /// 内嵌清单（来自本 crate 的 `plugin.toml`）。
    pub fn manifest() -> PluginManifest {
        PluginManifest::parse_toml(include_str!("../plugin.toml"))
            .expect("embedded play plugin manifest is valid")
    }

    /// 已创建的世界句柄（`on_register` 成功后可用）。
    pub fn world(&self) -> Option<Arc<PlayWorld>> {
        self.world.clone()
    }

    /// 已创建的 779 世界钩子（`on_register` 成功后可用）。
    pub fn hooks(&self) -> Option<PlayWorldHooks> {
        self.hooks.clone()
    }

    /// 当前是否处于激活状态（已注册且主版本属于原生世界转译家族 764..=779）。
    pub fn is_active(&self) -> bool {
        self.core
            .as_ref()
            .is_some_and(|core| supports_native_world(core.primary_protocol()))
    }
}

/// 在所有进程插件注册完成后，按清单发现并启用中性外部事件桥接。
///
/// - `QEXED_PLAY_EVENT_SERVICE`：兼容的单 sink 模式（默认行为完全不变）。
/// - `QEXED_PLAY_EVENT_SERVICES`：opt-in 逗号分隔服务名，按顺序启用多消费者扇出；
///   与 `QEXED_PLAY_EVENT_SERVICE` 同时设置时先绑定单服务变量，再追加多服务列表（去重）。
///
/// 未安装对应进程插件时返回 `false`，服务端保持默认原版行为。
pub fn install_external_bridge(core: &CoreSdk) -> bool {
    let single = std::env::var("QEXED_PLAY_EVENT_SERVICE").ok();
    let multi = std::env::var("QEXED_PLAY_EVENT_SERVICES").unwrap_or_default();
    let services: Vec<&str> = multi
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if services.is_empty() {
        return qexed_play_world::external_bridge::install(core.clone(), single.as_deref());
    }
    let mut ordered: Vec<&str> = Vec::with_capacity(services.len() + 1);
    if let Some(single) = single.as_deref()
        && !single.trim().is_empty()
    {
        ordered.push(single);
    }
    ordered.extend(services);
    qexed_play_world::external_bridge::install_fanout_bridge(core, &ordered)
}

impl Plugin for PlayWorldPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let id = ctx.id().clone();
        let core: CoreSdk = (*ctx.require::<CoreSdk>()?).clone();
        let registry: HookRegistry = (*ctx.require::<HookRegistry>()?).clone();
        // 绑定内核服务注册表：PlayWorld 读取 .mca 时通过 CoreSdk 动态获取单主接口
        // `qexed.chunk_reader` 的 `Arc<dyn ChunkReader>`，第三方顶替/卸载自动生效。
        core.bind_chunk_reader_services(ctx.services().clone());

        let world = PlayWorld::new(core.clone());
        // 测试世界编辑器模式：空白区块注入（GameTest 风格干净场地），
        // 与标准原版地形 Play 世界区分；调试棒由 PlayWorld 按模式自动发放。
        // 仅在存档已重定向到独立 debug 根（或纯内存无存档）时允许注入 void 源，
        // 防止调试空白区块落盘到正式主世界 `world/region/r.x.z.mca`。
        if std::env::var_os("QEXED_TEST_WORLD_EDITOR")
            .is_some_and(|v| v == "1" || v == "true")
        {
            let isolated = world
                .save_dir()
                .is_none_or(qexed_play_world::PlayWorld::is_debug_editor_save_root);
            // 未隔离时保持原版区块引擎，绝不注入 void 源。
            if isolated {
                world.set_chunk_source(Some(std::sync::Arc::new(|dimension, cx, cz| {
                    let _ = dimension;
                    let registry = qexed_play_world::Registry::get();
                    Ok(Some(
                        qexed_play_world::ChunkData::void(cx, cz, registry)
                            .to_nbt_bytes(registry)
                            .unwrap_or_default(),
                    ))
                })));
            }
        }
        let login_gate: Arc<dyn LoginHooks> =
            Arc::new(WorldLoginGate::new(core.clone(), world.clone()));
        registry.register_login(id.clone(), login_gate);
        let world_hooks = PlayWorldHooks::new(world.clone());
        let gate: Arc<dyn PlayHooks> = Arc::new(PrimaryProtocolGate {
            core: core.clone(),
            inner: world_hooks.clone(),
        });
        registry.register_play(id.clone(), gate);

        let cleanup_registry = registry.clone();
        let cleanup_core = core.clone();
        let cleanup_id = id;
        let cleanup_world = world.clone();
        *active_world_slot()
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(world.clone());
        ctx.on_cleanup(move || {
            cleanup_registry.remove_plugin(&cleanup_id);
            cleanup_core.reset_primary_protocol(&cleanup_id);
            cleanup_core.unbind_chunk_reader_services();
            let mut active = active_world_slot()
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if active
                .as_ref()
                .is_some_and(|current| Arc::ptr_eq(current, &cleanup_world))
            {
                *active = None;
            }
        });

        self.core = Some(core);
        self.world = Some(world);
        self.hooks = Some(world_hooks);
        Ok(())
    }
}
