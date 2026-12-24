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

use qexed_kernel::{
    Capabilities, ChunkSource, DifferentialOutcome, EngineMode, PluginId, RawId, RedstoneEngine,
    RedstoneMiddleware, RedstoneRegion, RegistrySnapshot,
};

use crate::engine::EngineHub;
use crate::error::CoreError;
use crate::furnace::{BlockEntityBatch, FurnaceBatch, FurnaceState, FurnaceTickStats};
use crate::registry::{RegistryEntry, RegistryHub, RegistryKind};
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
            }),
        }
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

    // ── 回滚 ──

    /// 移除插件在 Core SDK 中的全部注册：行为槽声明（并重新拍平）、红石中间件、
    /// 由该插件切换的红石/区块引擎（回退参考引擎）与熔炉批处理器（恢复默认）。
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

        removed
    }

    /// 清空行为槽与红石中间件（退出清理兜底）。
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
}
