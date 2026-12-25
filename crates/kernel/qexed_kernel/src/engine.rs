//! 可替换引擎槽、行为槽与伤害管线 hook。
//!
//! 这些 trait 是「性能优化插件 / 玩法插件」接入内核的粗粒度边界：
//! - [`EngineSlot`] 持有当前引擎、兼容回退引擎与模式（兼容档/优化档/差分测试），
//!   支持代际切换与差分结果比较；
//! - [`ChunkSource`] / [`RedstoneEngine`] / [`PathPlanner`] 为可替换引擎契约；
//! - [`BehaviorTable`] 按 [`RawId`] 稠密索引实体行为并批量 tick；
//! - [`DamagePipeline`] 为扁平阶段列表，无分配逐阶段执行。

use std::sync::Arc;

use crate::registry::RawId;

/// 引擎运行模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EngineMode {
    /// 兼容档：只使用与默认引擎等价的行为（保守）。
    Compatibility,
    /// 优化档：使用插件引擎作为主实现。
    Optimized,
    /// 差分测试：同时运行主实现与参考实现并比较结果。
    Differential,
}

/// 可替换引擎槽：主实现 + 参考/回退实现 + 代际。
pub struct EngineSlot<T: ?Sized> {
    active: Arc<T>,
    fallback: Arc<T>,
    mode: EngineMode,
    generation: u64,
    fallback_activations: u64,
}

impl<T: ?Sized> Clone for EngineSlot<T> {
    fn clone(&self) -> Self {
        Self {
            active: self.active.clone(),
            fallback: self.fallback.clone(),
            mode: self.mode,
            generation: self.generation,
            fallback_activations: self.fallback_activations,
        }
    }
}

impl<T: ?Sized> EngineSlot<T> {
    /// 创建引擎槽：主实现与回退实现；默认兼容档。
    pub fn new(active: Arc<T>, fallback: Arc<T>) -> Self {
        Self {
            active,
            fallback,
            mode: EngineMode::Compatibility,
            generation: 1,
            fallback_activations: 0,
        }
    }

    /// 创建引擎槽并指定模式。
    pub fn with_mode(active: Arc<T>, fallback: Arc<T>, mode: EngineMode) -> Self {
        let mut slot = Self::new(active, fallback);
        slot.mode = mode;
        slot
    }

    /// 当前主实现。
    pub fn active(&self) -> Arc<T> {
        self.active.clone()
    }

    /// 当前参考/回退实现。
    pub fn fallback(&self) -> Arc<T> {
        self.fallback.clone()
    }

    /// 当前模式。
    pub fn mode(&self) -> EngineMode {
        self.mode
    }

    /// 引擎代际（每次切换递增）。
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// 回退激活次数。
    pub fn fallback_activations(&self) -> u64 {
        self.fallback_activations
    }

    /// 切换主实现与模式（热重载/优化档切换）。
    pub fn switch(&mut self, active: Arc<T>, mode: EngineMode) {
        self.active = active;
        self.mode = mode;
        self.generation += 1;
    }

    /// 立即回退到参考实现（兼容档），返回回退引擎。
    pub fn activate_fallback(&mut self) -> Arc<T> {
        self.active = self.fallback.clone();
        self.mode = EngineMode::Compatibility;
        self.fallback_activations += 1;
        self.generation += 1;
        self.active.clone()
    }

    /// 替换参考/回退实现（不改变当前主实现与模式）。
    pub fn set_fallback(&mut self, fallback: Arc<T>) {
        self.fallback = fallback;
    }

    /// 差分运行：同一输入分别交给主实现与参考实现并比较结果。
    pub fn differential<In, Out, F, G>(
        &self,
        input: &In,
        active: F,
        reference: G,
    ) -> DifferentialOutcome<Out>
    where
        F: FnOnce(&T, &In) -> Result<Out, String>,
        G: FnOnce(&T, &In) -> Result<Out, String>,
        Out: PartialEq,
    {
        match active(&self.active, input) {
            Err(err) => DifferentialOutcome::ActiveError(err),
            Ok(active_out) => match reference(&self.fallback, input) {
                Err(err) => DifferentialOutcome::ReferenceError(err),
                Ok(reference_out) => {
                    if active_out == reference_out {
                        DifferentialOutcome::Match(active_out)
                    } else {
                        DifferentialOutcome::Mismatch {
                            active: active_out,
                            reference: reference_out,
                        }
                    }
                }
            },
        }
    }
}

/// 差分运行结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DifferentialOutcome<Out> {
    /// 主实现与参考实现一致。
    Match(Out),
    /// 结果不一致（需记录/回退）。
    Mismatch { active: Out, reference: Out },
    /// 主实现出错。
    ActiveError(String),
    /// 参考实现出错。
    ReferenceError(String),
}

/// 区块生成服务契约（可替换世界生成引擎）。
///
/// 多世界约定：
/// - 旧引擎只需实现 `generate_chunk`/`generate_chunks`（默认维度感知方法会自动转发）；
/// - 多维度引擎覆盖 `generate_chunk_in`/`generate_chunks_in`，并通过 `worlds()` 声明
///   支持的维度描述；`supports_dimension` 默认按 `worlds()` 判断（未声明时接受任意维度）。
pub trait ChunkSource: Send + Sync {
    /// 生成单个区块的序列化载荷（具体格式由上层约定）。
    fn generate_chunk(&self, x: i32, z: i32) -> Result<Vec<u8>, String>;

    /// 批量生成区块；默认逐个调用 [`Self::generate_chunk`]。
    fn generate_chunks(&self, targets: &[(i32, i32)]) -> Result<Vec<Vec<u8>>, String> {
        targets
            .iter()
            .map(|&(x, z)| self.generate_chunk(x, z))
            .collect()
    }

    /// 维度感知的单个区块生成；默认忽略维度并转发到 [`Self::generate_chunk`]。
    fn generate_chunk_in(&self, _dimension: &str, x: i32, z: i32) -> Result<Vec<u8>, String> {
        self.generate_chunk(x, z)
    }

    /// 维度感知的批量区块生成；默认逐块调用 [`Self::generate_chunk_in`]。
    fn generate_chunks_in(
        &self,
        dimension: &str,
        targets: &[(i32, i32)],
    ) -> Result<Vec<Vec<u8>>, String> {
        targets
            .iter()
            .map(|&(x, z)| self.generate_chunk_in(dimension, x, z))
            .collect()
    }

    /// 该引擎声明提供的世界（空表示未声明；多维度引擎应返回全部维度描述）。
    fn worlds(&self) -> Vec<crate::world::WorldDescriptor> {
        Vec::new()
    }

    /// 是否支持指定维度；默认按 [`Self::worlds`] 判断（未声明世界时接受任意维度）。
    fn supports_dimension(&self, dimension: &str) -> bool {
        let worlds = self.worlds();
        worlds.is_empty() || worlds.iter().any(|world| world.dimension == dimension)
    }
}

/// 方块坐标。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct BlockPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

/// 红石区域一次批处理输入/输出。
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RedstoneRegion {
    /// 待应用的方块变化。
    pub changes: Vec<RedstoneChange>,
    /// 计划刻。
    pub scheduled: Vec<ScheduledRedstoneTick>,
    /// 信号变化。
    pub signals: Vec<SignalChange>,
}

/// 方块状态变化。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedstoneChange {
    pub pos: BlockPos,
    pub old_state: u32,
    pub new_state: u32,
}

/// 计划红石刻。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledRedstoneTick {
    pub pos: BlockPos,
    pub delay: u32,
    pub priority: u8,
}

/// 红石信号变化。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignalChange {
    pub pos: BlockPos,
    pub power: u8,
}

/// 可替换红石引擎契约：一次处理整个区域，不逐方块跨 FFI。
pub trait RedstoneEngine: Send + Sync {
    /// 推进一个区域的红石模拟。
    fn tick_region(&self, region: &mut RedstoneRegion);
}

/// 红石中间件（优化插件可旁路观测/改写区域批次）。
///
/// `filter_*` 默认空操作，可在引擎执行前对批次做去重/合并/限流/重排；
/// `on_*` 为只读观测回调（审计/统计）。
pub trait RedstoneMiddleware: Send + Sync {
    /// 邻居更新批次（只读观测）。
    fn on_neighbor_updates(&self, _positions: &[BlockPos]) {}
    /// 计划刻批次（只读观测）。
    fn on_scheduled_ticks(&self, _ticks: &mut [ScheduledRedstoneTick]) {}
    /// 信号变化批次（只读观测）。
    fn on_signal_changes(&self, _changes: &mut [SignalChange]) {}
    /// 计划刻批次过滤/去重/重排（在引擎执行前调用）。
    fn filter_scheduled_ticks(&self, _ticks: &mut Vec<ScheduledRedstoneTick>) {}
    /// 信号变化批次过滤/去重/重排（在引擎执行前调用）。
    fn filter_signal_changes(&self, _changes: &mut Vec<SignalChange>) {}
}

/// 寻路请求。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathRequest {
    pub from: BlockPos,
    pub to: BlockPos,
    pub max_nodes: u32,
    pub entity_type: RawId,
}

/// 可替换寻路器契约。
pub trait PathPlanner: Send + Sync {
    /// 返回路径节点；无路可走返回 `None`。
    fn plan(&self, request: &PathRequest) -> Option<Vec<BlockPos>>;
}

/// 实体批量状态（热循环按切片传递）。
#[derive(Debug, Clone, PartialEq)]
pub struct EntityState {
    pub entity_id: u64,
    pub type_raw_id: RawId,
    pub pos: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub alive: bool,
}

/// 实体行为槽契约：一次处理同类型实体的整批切片。
pub trait EntityBehavior: Send + Sync {
    /// 批量 tick。
    fn tick_batch(&self, entities: &mut [EntityState]);
}

/// 按实体 [`RawId`] 稠密索引的行为槽表。
#[derive(Default)]
pub struct BehaviorTable {
    slots: Vec<Option<Arc<dyn EntityBehavior>>>,
}

impl BehaviorTable {
    /// 创建空行为表。
    pub fn new() -> Self {
        Self::default()
    }

    /// 为实体类型安装/替换行为。
    pub fn set(&mut self, raw_id: RawId, behavior: Arc<dyn EntityBehavior>) {
        let index = raw_id.index();
        if self.slots.len() <= index {
            self.slots.resize_with(index + 1, || None);
        }
        self.slots[index] = Some(behavior);
    }

    /// 移除实体类型行为。
    pub fn clear(&mut self, raw_id: RawId) {
        if let Some(slot) = self.slots.get_mut(raw_id.index()) {
            *slot = None;
        }
    }

    /// 取行为。
    pub fn get(&self, raw_id: RawId) -> Option<Arc<dyn EntityBehavior>> {
        self.slots.get(raw_id.index()).and_then(Clone::clone)
    }

    /// 对指定实体类型整批调用行为；无行为返回 `false`。
    pub fn dispatch(&self, raw_id: RawId, entities: &mut [EntityState]) -> bool {
        match self.slots.get(raw_id.index()).and_then(Option::as_ref) {
            Some(behavior) => {
                behavior.tick_batch(entities);
                true
            }
            None => false,
        }
    }

    /// 槽位数量（含空槽）。
    pub fn slot_count(&self) -> usize {
        self.slots.len()
    }
}

/// 伤害结算上下文（扁平字段，避免热路径分配）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DamageContext {
    pub amount: f32,
    pub source_raw_id: RawId,
    pub flags: u32,
    pub cancelled: bool,
}

/// 伤害管线阶段。
pub trait DamageStage: Send + Sync {
    /// 修改伤害上下文；设置 `cancelled` 后后续阶段不再执行。
    fn apply(&self, ctx: &mut DamageContext);
}

/// 伤害管线：按注册顺序执行扁平阶段列表。
#[derive(Default, Clone)]
pub struct DamagePipeline {
    stages: Vec<Arc<dyn DamageStage>>,
}

impl DamagePipeline {
    /// 创建空管线。
    pub fn new() -> Self {
        Self::default()
    }

    /// 追加阶段。
    pub fn push(&mut self, stage: Arc<dyn DamageStage>) {
        self.stages.push(stage);
    }

    /// 执行管线；取消后停止后续阶段。
    pub fn apply(&self, ctx: &mut DamageContext) {
        for stage in &self.stages {
            if ctx.cancelled {
                break;
            }
            stage.apply(ctx);
        }
    }

    /// 阶段数量。
    pub fn len(&self) -> usize {
        self.stages.len()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.stages.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct AddEngine(i32);
    struct SubEngine(i32);
    impl ChunkSource for AddEngine {
        fn generate_chunk(&self, x: i32, _z: i32) -> Result<Vec<u8>, String> {
            Ok(vec![(x + self.0) as u8])
        }
    }
    impl ChunkSource for SubEngine {
        fn generate_chunk(&self, x: i32, _z: i32) -> Result<Vec<u8>, String> {
            Ok(vec![(x - self.0) as u8])
        }
    }

    #[test]
    fn engine_slot_switch_fallback_and_differential() {
        let mut slot: EngineSlot<dyn ChunkSource> = EngineSlot::with_mode(
            Arc::new(AddEngine(1)),
            Arc::new(SubEngine(1)),
            EngineMode::Optimized,
        );
        assert_eq!(slot.active().generate_chunk(2, 0).unwrap(), vec![3]);
        assert_eq!(slot.generation(), 1);
        assert_eq!(
            slot.differential(&2, |engine, x| engine.generate_chunk(*x, 0), |engine, x| {
                engine.generate_chunk(*x, 0)
            }),
            DifferentialOutcome::Mismatch {
                active: vec![3],
                reference: vec![1]
            }
        );
        let fallback = slot.activate_fallback();
        assert_eq!(fallback.generate_chunk(2, 0).unwrap(), vec![1]);
        assert_eq!(slot.mode(), EngineMode::Compatibility);
        assert_eq!(slot.fallback_activations(), 1);
        slot.switch(Arc::new(AddEngine(2)), EngineMode::Differential);
        assert_eq!(slot.generation(), 3);
    }

    struct DimensionEngine;

    impl ChunkSource for DimensionEngine {
        fn generate_chunk(&self, x: i32, z: i32) -> Result<Vec<u8>, String> {
            Ok(format!("default:{x},{z}").into_bytes())
        }

        fn generate_chunk_in(&self, dimension: &str, x: i32, z: i32) -> Result<Vec<u8>, String> {
            Ok(format!("{dimension}:{x},{z}").into_bytes())
        }

        fn worlds(&self) -> Vec<crate::world::WorldDescriptor> {
            vec![
                crate::world::WorldDescriptor::vanilla(
                    "minecraft:overworld",
                    "minecraft:normal",
                    -64,
                    384,
                    63,
                ),
                crate::world::WorldDescriptor::vanilla(
                    "minecraft:the_nether",
                    "minecraft:normal",
                    0,
                    256,
                    32,
                ),
            ]
        }
    }

    #[test]
    fn chunk_source_dimension_defaults_and_multi_world_override() {
        // 旧引擎只实现 generate_chunk：维度感知方法转发，且未声明世界时接受任意维度。
        let legacy = AddEngine(1);
        assert_eq!(legacy.generate_chunk_in("minecraft:the_nether", 2, 3).unwrap(), vec![3]);
        assert_eq!(
            legacy.generate_chunks_in("minecraft:the_nether", &[(2, 3)]).unwrap(),
            vec![vec![3]]
        );
        assert!(legacy.worlds().is_empty());
        assert!(legacy.supports_dimension("acme:any"));

        let multi = DimensionEngine;
        assert_eq!(multi.generate_chunk(1, 2).unwrap(), b"default:1,2");
        assert_eq!(
            multi.generate_chunk_in("minecraft:the_nether", 1, 2).unwrap(),
            b"minecraft:the_nether:1,2"
        );
        assert_eq!(
            multi.generate_chunks_in("minecraft:overworld", &[(0, 0), (1, 1)]).unwrap(),
            vec![b"minecraft:overworld:0,0".to_vec(), b"minecraft:overworld:1,1".to_vec()]
        );
        assert_eq!(multi.worlds().len(), 2);
        assert!(multi.supports_dimension("minecraft:the_nether"));
        assert!(!multi.supports_dimension("minecraft:the_end"));
    }
}
