//! [`CoreSdk`]：Core SDK 门面（行为槽 / 注册表 / 引擎 / 熔炉批处理 / 命令缓冲）。
//!
//! 由 `qexed_plugin::PluginManager` 注册为内核服务，T0 插件在 `on_register` 中
//! 通过 `ctx.require::<CoreSdk>()` 取得；`Clone` 共享同一份内部状态。
//!
//! 约定：
//! - 行为槽注册后需在启用/重载边界调用 [`CoreSdk::resolve_behaviors`] 拍平；
//!   热路径用 [`CoreSdk::flat_behaviors`] 取当前不可变快照（`Arc`）直接分发；
//! - 插件应在 `ctx.on_cleanup` 中调用 [`CoreSdk::remove_plugin`]，失败/禁用/卸载时
//!   自动撤销行为槽、红石中间件与引擎切换（注册表条目按只追加语义保留）。

use std::sync::{Arc, Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard};

use qexed_chunk_reader::ChunkReader;
use qexed_kernel::{
    Capabilities, ChunkSource, DifferentialOutcome, EngineMode, PluginId, RawId, RedstoneEngine,
    RedstoneMiddleware, RedstoneRegion, RegistrySnapshot, ServiceRegistry, WorldCreateRequest,
    WorldDescriptor, WorldSource,
};
use qexed_protocol::ServerVersion;

use crate::engine::EngineHub;
use crate::error::CoreError;
use crate::furnace::{BlockEntityBatch, FurnaceBatch, FurnaceState, FurnaceTickStats};
use crate::registry::{RegistryEntry, RegistryHub, RegistryKind};
use crate::remote::{RemoteHub, RemoteService};
use crate::server_command::{ServerCommand, ServerCommandInfo, ServerCommandRegistry};
use crate::slot::{
    Behavior, BehaviorCtx, BehaviorOp, BehaviorRegistry, BehaviorResolution, FlatBehaviorTable,
    SlotDiagnostic, SlotKind,
};

struct CoreSdkInner {
    behaviors: Mutex<BehaviorRegistry>,
    flat: RwLock<Arc<FlatBehaviorTable>>,
    diagnostics: RwLock<Vec<SlotDiagnostic>>,
    registries: RwLock<RegistryHub>,
    engines: RwLock<EngineHub>,
    furnace: RwLock<(Option<PluginId>, Arc<dyn BlockEntityBatch>)>,
    remote: RwLock<RemoteHub>,
    server_commands: ServerCommandRegistry,
    /// 服务端主 MC 版本（与 `ServerSettings`/Status 共享同一份状态）。
    server_version: Arc<ServerVersion>,
    /// 当前显式设置主版本的插件（`None` 表示默认/未覆盖）。
    version_owner: RwLock<Option<PluginId>>,
    /// 内核服务注册表绑定：动态解析单主接口 `qexed.chunk_reader` 的 `Arc<dyn ChunkReader>`，
    /// 使第三方顶替与卸载回滚自动生效（由 `PlayWorldPlugin` 在 `on_register` 绑定）。
    chunk_reader_services: RwLock<Option<ServiceRegistry>>,
    /// 显式注入的区块读取器覆盖（无内核服务时的测试/宿主扩展通道）。
    chunk_reader_override: RwLock<Option<Arc<dyn ChunkReader>>>,
}

/// Core SDK 门面（`Clone` 共享同一份内部状态）。
#[derive(Clone)]
pub struct CoreSdk {
    inner: Arc<CoreSdkInner>,
}

impl Default for CoreSdk {
    fn default() -> Self {
        Self::new()
    }
}

impl CoreSdk {
    /// 创建 Core SDK（空行为/注册表、空操作默认引擎、默认熔炉批处理器）。
    pub fn new() -> Self {
        Self {
            inner: Arc::new(CoreSdkInner {
                behaviors: Mutex::new(BehaviorRegistry::new()),
                flat: RwLock::new(Arc::new(FlatBehaviorTable::empty())),
                diagnostics: RwLock::new(Vec::new()),
                registries: RwLock::new(RegistryHub::new()),
                engines: RwLock::new(EngineHub::with_defaults()),
                furnace: RwLock::new((None, Arc::new(FurnaceBatch::new()))),
                remote: RwLock::new(RemoteHub::default()),
                server_commands: ServerCommandRegistry::new(),
                server_version: Arc::new(ServerVersion::default_server()),
                version_owner: RwLock::new(None),
                chunk_reader_services: RwLock::new(None),
                chunk_reader_override: RwLock::new(None),
            }),
        }
    }

    // ── 服务端主 MC 版本（primary protocol） ──

    /// 共享主版本句柄（与 `ServerSettings::server_version` 为同一实例时状态互通）。
    pub fn server_version(&self) -> Arc<ServerVersion> {
        self.inner.server_version.clone()
    }

    /// 当前主版本协议号（默认 779 / 26.4.1）。
    pub fn primary_protocol(&self) -> i32 {
        self.inner.server_version.primary()
    }

    /// 当前主版本游戏版本名（如 `"26.4.1"`）。
    pub fn primary_game_version(&self) -> Option<&'static str> {
        self.inner.server_version.primary_game_version()
    }

    /// 主版本是否被插件显式设置过。
    pub fn primary_protocol_is_explicit(&self) -> bool {
        self.inner.server_version.is_explicit()
    }

    /// 当前显式设置主版本的归属插件。
    pub fn primary_protocol_owner(&self) -> Option<PluginId> {
        self.read_version_owner().clone()
    }

    /// `qexed_protocol` 支持的协议号列表（升序）。
    pub fn supported_protocols(&self) -> Vec<i32> {
        qexed_protocol::allowed_primary_protocols()
    }

    /// 校验协议号是否为 `qexed_protocol` 支持的版本。
    pub fn is_protocol_supported(protocol: i32) -> bool {
        qexed_protocol::is_supported_protocol(protocol)
    }

    /// 解析游戏版本名（如 `"1.21.4"` / `"26.4.1"`）为受支持协议号。
    pub fn resolve_protocol(version: &str) -> Option<i32> {
        qexed_protocol::resolve_protocol(version)
    }

    /// 设置服务端主 MC 版本（协议号）。
    ///
    /// 只允许 `qexed_protocol` 支持的版本，否则返回 [`CoreError::UnsupportedProtocol`]
    /// 且不改变当前值；成功后记录归属插件，`remove_plugin`/`clear_runtime` 时恢复默认
    /// 779（26.4.1）。默认调用方为插件 `on_register` 或管理命令（冷路径）。
    pub fn set_primary_protocol(
        &self,
        plugin: &PluginId,
        protocol: i32,
    ) -> Result<i32, CoreError> {
        let applied = self.inner.server_version.set_primary(protocol)?;
        *self.write_version_owner() = Some(plugin.clone());
        Ok(applied)
    }

    /// 以游戏版本名设置服务端主 MC 版本（如 `"1.21.4"`），校验同 [`Self::set_primary_protocol`]。
    pub fn set_primary_game_version(
        &self,
        plugin: &PluginId,
        version: &str,
    ) -> Result<i32, CoreError> {
        let applied = self.inner.server_version.set_primary_version(version)?;
        *self.write_version_owner() = Some(plugin.clone());
        Ok(applied)
    }

    /// 回滚插件对主版本的覆盖（仅当归属该插件时生效），返回是否发生回滚。
    pub fn reset_primary_protocol(&self, plugin: &PluginId) -> bool {
        let mut owner = self.write_version_owner();
        if owner.as_ref() != Some(plugin) {
            return false;
        }
        *owner = None;
        self.inner.server_version.clear();
        true
    }

    // ── 行为槽 ──

    /// 注册行为槽覆盖声明（启用/重载边界调用 [`Self::resolve_behaviors`] 生效）。
    pub fn register_behavior(
        &self,
        plugin: &PluginId,
        target: RawId,
        slot: SlotKind,
        op: BehaviorOp,
        priority: i32,
        behavior: Arc<dyn Behavior>,
    ) -> Result<(), CoreError> {
        self.lock_behaviors()
            .register(plugin, target, slot, op, priority, behavior)
    }

    /// 注册显式禁用声明。
    pub fn disable_behavior(
        &self,
        plugin: &PluginId,
        target: RawId,
        slot: SlotKind,
        priority: i32,
    ) -> Result<(), CoreError> {
        self.lock_behaviors().disable(plugin, target, slot, priority)
    }

    /// 解析期拍平：生成扁平行为表并原子切换当前快照，返回诊断。
    pub fn resolve_behaviors(&self) -> BehaviorResolution {
        let registry = self.lock_behaviors();
        let resolution = registry.resolve();
        drop(registry);
        *self.write_flat() = Arc::new(resolution.table.clone());
        *self.write_diagnostics() = resolution.diagnostics.clone();
        resolution
    }

    /// 当前扁平行为表快照（热路径直接持有 `Arc` 分发）。
    pub fn flat_behaviors(&self) -> Arc<FlatBehaviorTable> {
        self.read_flat().clone()
    }

    /// 最近一次解析诊断。
    pub fn last_diagnostics(&self) -> Vec<SlotDiagnostic> {
        self.read_diagnostics().clone()
    }

    // ── 注册表 ──

    /// 写入注册表条目：先按插件能力清单校验命名空间键，再追加分配稠密 `RawId`。
    pub fn register_entry(
        &self,
        plugin: &PluginId,
        kind: RegistryKind,
        key: impl Into<String>,
        capabilities: &Capabilities,
    ) -> Result<RawId, CoreError> {
        let key = key.into();
        if !capabilities.allows_registry_write(&key) {
            return Err(CoreError::RegistryWriteDenied(key));
        }
        self.write_registries()
            .register(kind, key, Some(plugin.clone()))
            .map_err(CoreError::Registry)
    }

    /// 指定种类注册表条目数量。
    pub fn registry_len(&self, kind: RegistryKind) -> usize {
        self.read_registries().len(kind)
    }

    /// 按命名空间键查 `RawId`（解析/冷路径使用）。
    pub fn registry_raw_id(&self, kind: RegistryKind, key: &str) -> Option<RawId> {
        self.read_registries().raw_id(kind, key)
    }

    /// 按 `RawId` 取条目（热路径使用）。
    pub fn registry_entry(&self, kind: RegistryKind, id: RawId) -> Option<RegistryEntry> {
        self.read_registries().get(kind, id).cloned()
    }

    /// 指定种类注册表不可变快照（并行 tick 只读访问）。
    pub fn registry_snapshot(&self, kind: RegistryKind) -> RegistrySnapshot<RegistryEntry> {
        self.read_registries().snapshot(kind)
    }

    /// 冻结全部注册表（进入 tick 热路径只读阶段）。
    pub fn freeze_registries(&self) {
        self.write_registries().freeze_all();
    }

    /// 全部注册表是否已冻结。
    pub fn registries_frozen(&self) -> bool {
        self.read_registries().all_frozen()
    }

    // ── 引擎服务 ──

    /// 安装默认区块引擎（同时作为主实现与兼容回退实现，归属插件卸载时回退）。
    pub fn install_chunk(
        &self,
        plugin: &PluginId,
        engine: Arc<dyn ChunkSource>,
        mode: EngineMode,
    ) {
        self.write_engines()
            .install_chunk(plugin.clone(), engine, mode);
    }

    /// 热切换区块主引擎并记录归属插件；参考/回退实现保持不变。
    pub fn switch_chunk(
        &self,
        plugin: &PluginId,
        engine: Arc<dyn ChunkSource>,
        mode: EngineMode,
    ) {
        self.write_engines()
            .switch_chunk(plugin.clone(), engine, mode);
    }

    /// 立即回退到区块参考/兼容引擎（通常为默认原版地形）。
    pub fn fallback_chunk(&self) -> Arc<dyn ChunkSource> {
        self.write_engines().fallback_chunk()
    }

    /// 当前区块主引擎。
    pub fn chunk_source(&self) -> Arc<dyn ChunkSource> {
        self.read_engines().chunk().active()
    }

    /// 当前区块参考/回退引擎。
    pub fn chunk_fallback(&self) -> Arc<dyn ChunkSource> {
        self.read_engines().chunk().fallback()
    }

    /// 区块引擎当前模式。
    pub fn chunk_mode(&self) -> EngineMode {
        self.read_engines().chunk().mode()
    }

    /// 区块引擎代际（每次切换递增）。
    pub fn chunk_generation(&self) -> u64 {
        self.read_engines().chunk().generation()
    }

    /// 区块引擎回退激活次数。
    pub fn chunk_fallback_activations(&self) -> u64 {
        self.read_engines().chunk().fallback_activations()
    }

    /// 用当前区块引擎生成一个区块的序列化载荷。
    pub fn generate_chunk(&self, x: i32, z: i32) -> Result<Vec<u8>, String> {
        self.chunk_source().generate_chunk(x, z)
    }

    /// 用当前区块引擎批量生成区块的序列化载荷。
    pub fn generate_chunks(&self, targets: &[(i32, i32)]) -> Result<Vec<Vec<u8>>, String> {
        self.chunk_source().generate_chunks(targets)
    }

    // ── 多世界与自定义世界 ──

    /// 注册插件自定义世界（同步区块操作契约）。
    ///
    /// 维度必须非空、未被注册，且描述符须为 [`qexed_kernel::WorldChunkMode::Synchronous`]，
    /// 与 [`WorldSource`] 的同步语义一致；否则返回 [`CoreError::InvalidWorld`]。
    /// 由该插件清理/卸载时自动注销。
    pub fn register_world(
        &self,
        plugin: &PluginId,
        descriptor: WorldDescriptor,
        source: Arc<dyn WorldSource>,
    ) -> Result<(), CoreError> {
        self.create_world(plugin, WorldCreateRequest::custom(descriptor, source))
            .map(|_| ())
    }

    /// 按请求创建世界（持久自定义世界或临时世界），返回落地的世界描述。
    ///
    /// - 持久世界（`WorldPersistence::Persistent`）必须提供 `WorldSource`；
    /// - 临时世界（`WorldPersistence::Temporary`）可无 `source`：生成走当前区块引擎
    ///   （维度取 `generator_dimension`，缺省为世界维度），`save_chunk` 写入宿主内存，
    ///   `delete_world`/`unregister_world`/插件清理时丢弃；
    /// - 所有操作同步完成，描述符必须为 `WorldChunkMode::Synchronous`。
    pub fn create_world(
        &self,
        plugin: &PluginId,
        request: WorldCreateRequest,
    ) -> Result<WorldDescriptor, CoreError> {
        self.write_engines()
            .create_world(plugin.clone(), request)
    }

    /// 创建临时世界（请求 `descriptor` 必须为 `WorldDescriptor::temporary`）。
    pub fn create_temporary_world(
        &self,
        plugin: &PluginId,
        descriptor: WorldDescriptor,
    ) -> Result<WorldDescriptor, CoreError> {
        if !descriptor.is_temporary() {
            return Err(CoreError::InvalidWorld(format!(
                "create_temporary_world requires WorldPersistence::Temporary (`{}`)",
                descriptor.dimension
            )));
        }
        self.create_world(plugin, WorldCreateRequest::temporary(descriptor))
    }

    /// 注销/删除指定维度的自定义或临时世界；返回是否存在并已移除。
    /// 临时世界的宿主内存区块随注册一并丢弃。
    pub fn delete_world(&self, dimension: &str) -> bool {
        self.write_engines().unregister_world(dimension)
    }

    /// 注销指定维度的自定义世界；返回是否存在并已移除。
    pub fn unregister_world(&self, dimension: &str) -> bool {
        self.write_engines().unregister_world(dimension)
    }

    /// 清空临时世界已保存的全部内存区块（不注销世界），返回清除数量。
    /// 非临时世界或未注册维度返回错误。
    pub fn reset_temporary_world(&self, dimension: &str) -> Result<usize, String> {
        let world = {
            let engines = self.read_engines();
            engines.world_entry(dimension)
        };
        let world = world.ok_or_else(|| format!("no world registered for `{dimension}`"))?;
        world.clear_temporary_chunks()
    }

    /// 已注册的插件自定义/临时世界描述（按注册顺序）。
    pub fn registered_worlds(&self) -> Vec<WorldDescriptor> {
        self.read_engines().registered_worlds()
    }

    /// 查询指定维度的插件自定义世界源。
    pub fn world_source(&self, dimension: &str) -> Option<Arc<dyn WorldSource>> {
        self.read_engines().world_source(dimension)
    }

    /// 当前可用世界描述：自定义世界优先，其后为区块引擎声明的世界（按维度去重）；
    /// 当前区块引擎未声明世界时补充回退引擎的声明（如进程插件回退到原版三维度）。
    pub fn worlds(&self) -> Vec<WorldDescriptor> {
        let mut worlds = self.registered_worlds();
        let active = self.chunk_source();
        let mut engine_worlds = active.worlds();
        if engine_worlds.is_empty() {
            let fallback = self.chunk_fallback();
            if !Arc::ptr_eq(&active, &fallback) {
                engine_worlds = fallback.worlds();
            }
        }
        for world in engine_worlds {
            if !worlds
                .iter()
                .any(|existing| existing.dimension == world.dimension)
            {
                worlds.push(world);
            }
        }
        worlds
    }

    /// 查询指定维度的世界描述（自定义世界或区块引擎声明）。
    pub fn world(&self, dimension: &str) -> Option<WorldDescriptor> {
        self.worlds()
            .into_iter()
            .find(|world| world.dimension == dimension)
    }

    /// 是否支持指定维度：已注册自定义/临时世界，或当前区块引擎支持该维度。
    pub fn supports_dimension(&self, dimension: &str) -> bool {
        self.read_engines().world_entry(dimension).is_some()
            || self.chunk_source().supports_dimension(dimension)
    }

    /// 生成指定维度单个区块：自定义/临时世界优先，否则走当前区块引擎。
    pub fn generate_chunk_in(
        &self,
        dimension: &str,
        x: i32,
        z: i32,
    ) -> Result<Vec<u8>, String> {
        let engines = self.read_engines();
        if let Some(world) = engines.world_entry(dimension) {
            let engine = engines.chunk().active();
            drop(engines);
            return world.generate_chunk(engine.as_ref(), x, z);
        }
        let engine = engines.chunk().active();
        drop(engines);
        engine.generate_chunk_in(dimension, x, z)
    }

    /// 批量生成指定维度区块：自定义/临时世界优先，否则走当前区块引擎。
    pub fn generate_chunks_in(
        &self,
        dimension: &str,
        targets: &[(i32, i32)],
    ) -> Result<Vec<Vec<u8>>, String> {
        let engines = self.read_engines();
        if let Some(world) = engines.world_entry(dimension) {
            let engine = engines.chunk().active();
            drop(engines);
            return world.generate_chunks(engine.as_ref(), targets);
        }
        let engine = engines.chunk().active();
        drop(engines);
        engine.generate_chunks_in(dimension, targets)
    }

    fn world_entry(&self, dimension: &str) -> Result<crate::engine::RegisteredWorld, String> {
        let world = {
            let engines = self.read_engines();
            engines.world_entry(dimension)
        };
        world.ok_or_else(|| format!("no custom world registered for `{dimension}`"))
    }

    /// 从自定义/临时世界同步读取区块载荷；`Ok(None)` 表示无现成数据（可回退生成）。
    /// 临时世界优先读取宿主内存，未命中再询问自定义源（若有）。
    pub fn load_chunk(
        &self,
        dimension: &str,
        x: i32,
        z: i32,
    ) -> Result<Option<Vec<u8>>, String> {
        self.world_entry(dimension)?.load_chunk(x, z)
    }

    /// 向自定义/临时世界同步保存区块载荷；临时世界仅写入宿主内存。
    pub fn save_chunk(
        &self,
        dimension: &str,
        x: i32,
        z: i32,
        data: &[u8],
    ) -> Result<(), String> {
        self.world_entry(dimension)?.save_chunk(x, z, data)
    }

    /// 同步卸载自定义/临时世界中的区块状态（临时世界丢弃宿主内存副本）。
    pub fn unload_chunk(&self, dimension: &str, x: i32, z: i32) -> Result<(), String> {
        self.world_entry(dimension)?.unload_chunk(x, z)
    }

    // ── 远程服务互调（进程/外部插件，冷路径） ──

    /// 注册一个远程服务（按名称路由）；校验名称非空且未重复登记。
    /// 归属插件在 `remove_plugin` / `clear_runtime` 时自动注销。
    ///
    /// 注意：远程服务按名称/方法字符串路由，仅用于冷路径或粗粒度能力
    /// （外部进程、存档、查询、批处理请求）；不得用于逐实体/逐方块热路径。
    pub fn register_remote_service(
        &self,
        plugin: &PluginId,
        name: impl Into<String>,
        service: Arc<dyn RemoteService>,
    ) -> Result<(), CoreError> {
        let name = name.into();
        self.write_remote()
            .register(plugin.clone(), &name, service)
            .map_err(CoreError::InvalidRemoteService)
    }

    /// 注销指定名称的远程服务；返回是否存在并已移除。
    pub fn unregister_remote_service(&self, name: &str) -> bool {
        self.write_remote().unregister(name)
    }

    /// 已注册远程服务名称（按注册顺序）。
    pub fn registered_remote_services(&self) -> Vec<String> {
        self.read_remote().names()
    }

    /// 查询远程服务提供的方法列表（冷路径；可能触发一次远程协商）。
    pub fn remote_methods(&self, name: &str) -> Result<Vec<String>, String> {
        let service = self.remote_service(name)?;
        Ok(service.methods())
    }

    /// 调用远程服务的命名方法（冷路径）。
    pub fn call_remote(
        &self,
        name: &str,
        method: &str,
        payload: &[u8],
    ) -> Result<Vec<u8>, String> {
        self.remote_service(name)?.call(method, payload)
    }

    /// 向远程服务推送命名通知（冷路径）。
    pub fn notify_remote(
        &self,
        name: &str,
        event: &str,
        payload: &[u8],
    ) -> Result<(), String> {
        self.remote_service(name)?.notify(event, payload)
    }

    /// 查询指定名称的远程服务句柄（克隆后可在锁外调用）。
    pub fn remote_service(&self, name: &str) -> Result<Arc<dyn RemoteService>, String> {
        self.read_remote()
            .find(name)
            .ok_or_else(|| format!("remote service `{name}` is not registered"))
    }

    /// 安装红石中间件（归属插件，`remove_plugin` 时自动移除）。
    pub fn add_redstone_middleware(&self, plugin: &PluginId, middleware: Arc<dyn RedstoneMiddleware>) {
        self.write_engines()
            .add_redstone_middleware(plugin.clone(), middleware);
    }

    /// 热切换红石主引擎并记录归属插件。
    pub fn switch_redstone_engine(
        &self,
        plugin: &PluginId,
        engine: Arc<dyn RedstoneEngine>,
        mode: EngineMode,
    ) {
        self.write_engines()
            .switch_redstone(plugin.clone(), engine, mode);
    }

    /// 立即回退到红石参考/兼容引擎。
    pub fn fallback_redstone_engine(&self) -> Arc<dyn RedstoneEngine> {
        self.write_engines().fallback_redstone()
    }

    /// 推进一个红石区域（中间件过滤/观测 → 当前引擎）。
    pub fn tick_redstone(&self, region: &mut RedstoneRegion) {
        self.read_engines().tick_redstone(region);
    }

    /// 差分比较当前红石主引擎与回退引擎。
    pub fn differential_redstone(&self, region: &RedstoneRegion) -> DifferentialOutcome<RedstoneRegion> {
        self.read_engines().differential_redstone(region)
    }

    /// 红石引擎当前模式。
    pub fn redstone_mode(&self) -> EngineMode {
        self.read_engines().redstone().mode()
    }

    /// 红石引擎代际（每次切换递增）。
    pub fn redstone_generation(&self) -> u64 {
        self.read_engines().redstone().generation()
    }

    /// 红石引擎回退激活次数。
    pub fn redstone_fallback_activations(&self) -> u64 {
        self.read_engines().redstone().fallback_activations()
    }

    /// 已安装红石中间件数量。
    pub fn redstone_middleware_count(&self) -> usize {
        self.read_engines().redstone_middlewares().len()
    }

    // ── 熔炉批处理 ──

    /// 替换当前熔炉批处理器（记录归属插件，`remove_plugin` 时恢复默认）。
    pub fn set_furnace_batch(&self, plugin: &PluginId, batch: Arc<dyn BlockEntityBatch>) {
        *self.write_furnace() = (Some(plugin.clone()), batch);
    }

    /// 当前熔炉批处理器。
    pub fn furnace_batch(&self) -> Arc<dyn BlockEntityBatch> {
        self.read_furnace().1.clone()
    }

    /// 推进一批熔炉状态（调用当前批处理器）。
    pub fn tick_furnaces(
        &self,
        ctx: &mut BehaviorCtx<'_>,
        states: &mut [FurnaceState],
    ) -> FurnaceTickStats {
        let batch = self.furnace_batch();
        batch.tick_batch(ctx, states)
    }

    // ── 区块读取服务（单主接口 `qexed.chunk_reader`） ──

    /// 绑定内核服务注册表，使 [`Self::chunk_reader`] 动态反映 `qexed.chunk_reader`
    /// 单主接口的当前主提供者（第三方顶替 / 卸载回滚自动生效）。
    pub fn bind_chunk_reader_services(&self, services: ServiceRegistry) {
        *self.write_chunk_reader_services() = Some(services);
    }

    /// 解除内核服务注册表绑定（宿主插件清理时调用）。
    pub fn unbind_chunk_reader_services(&self) {
        *self.write_chunk_reader_services() = None;
    }

    /// 显式设置/替换区块读取器覆盖；传 `None` 撤销覆盖（测试 / 宿主扩展通道）。
    pub fn set_chunk_reader(&self, reader: Option<Arc<dyn ChunkReader>>) {
        *self.write_chunk_reader_override() = reader;
    }

    /// 当前生效的区块读取器：优先内核服务（单主接口选中者），其次显式覆盖。
    /// 两者均不可用返回 `None`，调用方回退默认 Anvil `.mca` 读取路径。
    #[must_use]
    pub fn chunk_reader(&self) -> Option<Arc<dyn ChunkReader>> {
        if let Some(services) = self.read_chunk_reader_services().clone()
            && let Some(reader) = services.get::<dyn ChunkReader>()
        {
            return Some(reader);
        }
        self.read_chunk_reader_override().clone()
    }

    // ── 回滚 ──

    /// 移除插件在 Core SDK 中的全部注册：行为槽声明（并重新拍平）、红石中间件、
    /// 由该插件切换的红石/区块引擎（回退参考引擎）、熔炉批处理器（恢复默认）
    /// 与自定义世界。
    ///
    /// 返回移除的注册项数量（注册表条目按只追加语义保留，不计入）。
    pub fn remove_plugin(&self, plugin: &PluginId) -> usize {
        let mut removed = 0;

        let behavior_removed = {
            let mut registry = self.lock_behaviors();
            let count = registry.remove_plugin(plugin);
            if count > 0 {
                let resolution = registry.resolve();
                *self.write_flat() = Arc::new(resolution.table.clone());
                *self.write_diagnostics() = resolution.diagnostics;
            }
            count
        };
        removed += behavior_removed;

        removed += self.write_engines().remove_plugin(plugin);

        let mut furnace = self.write_furnace();
        if furnace.0.as_ref() == Some(plugin) {
            *furnace = (None, Arc::new(FurnaceBatch::new()));
            removed += 1;
        }
        drop(furnace);

        removed += self.write_remote().remove_plugin(plugin);

        removed += self.inner.server_commands.remove_plugin(plugin);

        if self.reset_primary_protocol(plugin) {
            removed += 1;
        }

        removed
    }

    /// 清空行为槽、红石中间件、自定义世界、远程服务、插件命令与主版本覆盖（退出清理兜底）。
    pub fn clear_runtime(&self) {
        {
            let mut registry = self.lock_behaviors();
            registry.clear();
            let resolution = registry.resolve();
            *self.write_flat() = Arc::new(resolution.table);
            *self.write_diagnostics() = resolution.diagnostics;
        }
        self.write_engines().clear_runtime();
        *self.write_furnace() = (None, Arc::new(FurnaceBatch::new()));
        self.write_remote().clear();
        self.inner.server_commands.clear();
        *self.write_version_owner() = None;
        self.inner.server_version.clear();
        *self.write_chunk_reader_services() = None;
        *self.write_chunk_reader_override() = None;
    }

    // ── 插件服务端命令（RCON / 控制台钩子） ──

    /// 注册插件命令；同名已存在时返回 [`CoreError::CommandAlreadyRegistered`]。
    pub fn register_server_command(
        &self,
        plugin: &PluginId,
        command: ServerCommand,
    ) -> Result<(), CoreError> {
        self.inner.server_commands.register(plugin, command)
    }

    /// 注销归属该插件的命令，返回是否移除。
    pub fn unregister_server_command(&self, plugin: &PluginId, name: &str) -> bool {
        self.inner.server_commands.unregister(plugin, name)
    }

    /// 已注册的插件命令信息（按命令名排序）。
    pub fn server_commands(&self) -> Vec<ServerCommandInfo> {
        self.inner.server_commands.list()
    }

    /// 调用插件命令；未注册返回 `None`。
    pub fn invoke_server_command(&self, name: &str, args: &[&str]) -> Option<String> {
        self.inner.server_commands.invoke(name, args)
    }

    /// Tab 补全候选（仅插件命令名与参数候选，去重排序）。
    ///
    /// `completed` 为已确认 token（含命令名；为空时补全命令名），`token` 为当前 token 前缀，
    /// `players` 为在线玩家名；调用方按 `token` 再过滤一次亦幂等。
    pub fn server_command_suggestions(
        &self,
        completed: &[&str],
        token: &str,
        players: &[String],
    ) -> Vec<String> {
        self.inner.server_commands.suggestions(completed, token, players)
    }

    // ── 锁辅助 ──

    fn lock_behaviors(&self) -> MutexGuard<'_, BehaviorRegistry> {
        self.inner
            .behaviors
            .lock()
            .unwrap_or_else(|err| err.into_inner())
    }

    fn read_flat(&self) -> RwLockReadGuard<'_, Arc<FlatBehaviorTable>> {
        self.inner.flat.read().unwrap_or_else(|err| err.into_inner())
    }

    fn write_flat(&self) -> RwLockWriteGuard<'_, Arc<FlatBehaviorTable>> {
        self.inner.flat.write().unwrap_or_else(|err| err.into_inner())
    }

    fn read_diagnostics(&self) -> RwLockReadGuard<'_, Vec<SlotDiagnostic>> {
        self.inner
            .diagnostics
            .read()
            .unwrap_or_else(|err| err.into_inner())
    }

    fn write_diagnostics(&self) -> RwLockWriteGuard<'_, Vec<SlotDiagnostic>> {
        self.inner
            .diagnostics
            .write()
            .unwrap_or_else(|err| err.into_inner())
    }

    fn read_registries(&self) -> RwLockReadGuard<'_, RegistryHub> {
        self.inner
            .registries
            .read()
            .unwrap_or_else(|err| err.into_inner())
    }

    fn write_registries(&self) -> RwLockWriteGuard<'_, RegistryHub> {
        self.inner
            .registries
            .write()
            .unwrap_or_else(|err| err.into_inner())
    }

    fn read_engines(&self) -> RwLockReadGuard<'_, EngineHub> {
        self.inner
            .engines
            .read()
            .unwrap_or_else(|err| err.into_inner())
    }

    fn write_engines(&self) -> RwLockWriteGuard<'_, EngineHub> {
        self.inner
            .engines
            .write()
            .unwrap_or_else(|err| err.into_inner())
    }

    fn read_furnace(&self) -> RwLockReadGuard<'_, (Option<PluginId>, Arc<dyn BlockEntityBatch>)> {
        self.inner
            .furnace
            .read()
            .unwrap_or_else(|err| err.into_inner())
    }

    fn write_furnace(&self) -> RwLockWriteGuard<'_, (Option<PluginId>, Arc<dyn BlockEntityBatch>)> {
        self.inner
            .furnace
            .write()
            .unwrap_or_else(|err| err.into_inner())
    }

    fn read_remote(&self) -> RwLockReadGuard<'_, RemoteHub> {
        self.inner
            .remote
            .read()
            .unwrap_or_else(|err| err.into_inner())
    }

    fn write_remote(&self) -> RwLockWriteGuard<'_, RemoteHub> {
        self.inner
            .remote
            .write()
            .unwrap_or_else(|err| err.into_inner())
    }

    fn read_version_owner(&self) -> RwLockReadGuard<'_, Option<PluginId>> {
        self.inner
            .version_owner
            .read()
            .unwrap_or_else(|err| err.into_inner())
    }

    fn write_version_owner(&self) -> RwLockWriteGuard<'_, Option<PluginId>> {
        self.inner
            .version_owner
            .write()
            .unwrap_or_else(|err| err.into_inner())
    }

    fn read_chunk_reader_services(&self) -> RwLockReadGuard<'_, Option<ServiceRegistry>> {
        self.inner
            .chunk_reader_services
            .read()
            .unwrap_or_else(|err| err.into_inner())
    }

    fn write_chunk_reader_services(&self) -> RwLockWriteGuard<'_, Option<ServiceRegistry>> {
        self.inner
            .chunk_reader_services
            .write()
            .unwrap_or_else(|err| err.into_inner())
    }

    fn read_chunk_reader_override(&self) -> RwLockReadGuard<'_, Option<Arc<dyn ChunkReader>>> {
        self.inner
            .chunk_reader_override
            .read()
            .unwrap_or_else(|err| err.into_inner())
    }

    fn write_chunk_reader_override(&self) -> RwLockWriteGuard<'_, Option<Arc<dyn ChunkReader>>> {
        self.inner
            .chunk_reader_override
            .write()
            .unwrap_or_else(|err| err.into_inner())
    }
}
