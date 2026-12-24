//! 行为槽覆盖语义与解析期拍平（设计文档 §9.1）。
//!
//! 插件在启用/重载期按 `(target RawId, slot, op, priority)` 声明行为覆盖；
//! 解析期把这些声明拍平成按 `RawId` 稠密索引的 [`FlatBehaviorTable`]：
//! tick 热路径只做一次下标计算，零字符串/哈希查找、零动态注册。
//!
//! 覆盖操作：
//! - [`BehaviorOp::Replace`]：替换槽实现（精确键）；同优先级多个 replace 冲突时
//!   先注册者生效，后续记录 [`DiagnosticKind::ReplaceConflict`]；
//! - [`BehaviorOp::Wrap`]：包裹前一个实现（链式，前 → 后），链深超过
//!   [`MAX_WRAP_DEPTH`] 记录 [`DiagnosticKind::WrapDepthExceeded`] 并忽略；
//! - [`BehaviorOp::Add`]：追加并行/附加行为（如额外 AI goal），与主实现共同处理同一批切片；
//! - [`BehaviorOp::Disable`]：显式禁用槽；更高优先级（或同优先级更晚注册）的
//!   `Replace` 可重新启用。
//!
//! 执行顺序：按 `(priority, 注册序号)` 升序处理声明；解析后槽内执行顺序为
//! `base → wraps → additions`（均按声明顺序）。

use std::fmt;
use std::sync::Arc;

use qexed_kernel::{
    BlockPos, DamageContext, EntityState, PluginId, RawId,
};

use crate::command::CommandBuffer;

/// 行为槽种类（实体/方块/物品）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum SlotKind {
    /// 实体生成。
    Spawn = 0,
    /// 实体批量 tick。
    Tick = 1,
    /// 实体受伤。
    Damage = 2,
    /// 实体交互。
    Interact = 3,
    /// 实体目标选择。
    TargetSelect = 4,
    /// 方块批量 tick。
    BlockTick = 5,
    /// 方块放置。
    BlockPlace = 6,
    /// 方块破坏。
    BlockBreak = 7,
    /// 邻居更新。
    NeighborUpdate = 8,
    /// 物品使用。
    UseItem = 9,
}

impl SlotKind {
    /// 槽位数量。
    pub const COUNT: usize = 10;

    /// 全部槽位（按枚举顺序）。
    pub const ALL: [SlotKind; Self::COUNT] = [
        SlotKind::Spawn,
        SlotKind::Tick,
        SlotKind::Damage,
        SlotKind::Interact,
        SlotKind::TargetSelect,
        SlotKind::BlockTick,
        SlotKind::BlockPlace,
        SlotKind::BlockBreak,
        SlotKind::NeighborUpdate,
        SlotKind::UseItem,
    ];

    /// 稠密下标。
    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }
}

/// 行为覆盖操作。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BehaviorOp {
    /// 替换槽实现。
    Replace,
    /// 包裹前一个实现（链式，前 → 后）。
    Wrap,
    /// 追加并行/附加行为。
    Add,
    /// 禁用槽。
    Disable,
}

/// 推荐优先级：内核 < 原版 < 插件默认。
pub mod priority {
    /// 内核默认实现。
    pub const KERNEL: i32 = 0;
    /// 原版实现。
    pub const VANILLA: i32 = 100;
    /// 插件默认优先级。
    pub const PLUGIN_DEFAULT: i32 = 1000;
}

/// wrap 链最大深度。
pub const MAX_WRAP_DEPTH: usize = 16;

/// 方块批量状态（方块行为槽切片元素）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockState {
    /// 方块坐标。
    pub pos: BlockPos,
    /// 方块状态数值。
    pub state: u32,
    /// 是否活跃（进入本轮批处理）。
    pub active: bool,
}

/// 行为执行上下文：当前 tick 与确定性命令缓冲。
pub struct BehaviorCtx<'a> {
    /// 当前 tick 编号。
    pub tick: u64,
    /// 阶段末待应用命令。
    pub commands: &'a mut CommandBuffer,
}

impl<'a> BehaviorCtx<'a> {
    /// 创建上下文。
    pub fn new(tick: u64, commands: &'a mut CommandBuffer) -> Self {
        Self { tick, commands }
    }
}

/// 行为实现契约：所有槽位方法默认空操作，插件按需覆盖。
///
/// 批量方法一次处理整片切片，禁止逐实体回调插件。
pub trait Behavior: Send + Sync {
    /// 实体生成。
    fn on_spawn(&self, _ctx: &mut BehaviorCtx<'_>, _state: &mut EntityState) {}

    /// 实体批量 tick。
    fn tick_batch(&self, _ctx: &mut BehaviorCtx<'_>, _entities: &mut [EntityState]) {}

    /// 实体受伤。
    fn on_damage(
        &self,
        _ctx: &mut BehaviorCtx<'_>,
        _state: &mut EntityState,
        _damage: &mut DamageContext,
    ) {
    }

    /// 实体交互。
    fn on_interact(&self, _ctx: &mut BehaviorCtx<'_>, _state: &mut EntityState) {}

    /// 实体目标选择。
    fn target_select(&self, _ctx: &mut BehaviorCtx<'_>, _state: &mut EntityState) {}

    /// 方块批量 tick。
    fn block_tick_batch(&self, _ctx: &mut BehaviorCtx<'_>, _blocks: &mut [BlockState]) {}

    /// 方块放置。
    fn on_block_place(&self, _ctx: &mut BehaviorCtx<'_>, _pos: BlockPos, _state: u32) {}

    /// 方块破坏。
    fn on_block_break(&self, _ctx: &mut BehaviorCtx<'_>, _pos: BlockPos, _state: u32) {}

    /// 邻居更新。
    fn on_neighbor_update(&self, _ctx: &mut BehaviorCtx<'_>, _pos: BlockPos) {}

    /// 物品使用。
    fn on_item_use(&self, _ctx: &mut BehaviorCtx<'_>, _pos: BlockPos, _item: RawId) {}
}

/// 单条行为槽注册声明。
#[derive(Clone)]
struct SlotRegistration {
    seq: u64,
    plugin: PluginId,
    target: RawId,
    slot: SlotKind,
    op: BehaviorOp,
    priority: i32,
    behavior: Option<Arc<dyn Behavior>>,
}

/// 诊断类型。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiagnosticKind {
    /// 同优先级同键 replace 冲突（先注册者生效）。
    ReplaceConflict { priority: i32 },
    /// wrap 链超过上限（多余 wrap 被忽略）。
    WrapDepthExceeded { limit: usize },
}

impl fmt::Display for DiagnosticKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DiagnosticKind::ReplaceConflict { priority } => {
                write!(f, "replace conflict at priority {priority}")
            }
            DiagnosticKind::WrapDepthExceeded { limit } => {
                write!(f, "wrap chain exceeds limit {limit}")
            }
        }
    }
}

/// 槽解析诊断。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotDiagnostic {
    /// 归属插件。
    pub plugin: PluginId,
    /// 目标 RawId。
    pub target: RawId,
    /// 槽位。
    pub slot: SlotKind,
    /// 诊断类型。
    pub kind: DiagnosticKind,
}

/// 解析后的单个槽位（热路径直接调用）。
#[derive(Clone, Default)]
pub struct ResolvedSlot {
    enabled: bool,
    base: Option<Arc<dyn Behavior>>,
    wraps: Box<[Arc<dyn Behavior>]>,
    additions: Box<[Arc<dyn Behavior>]>,
}

impl ResolvedSlot {
    /// 槽位是否启用（`disable` 后为 `false`）。
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// 是否无任何可执行行为（禁用或空）。
    pub fn is_empty(&self) -> bool {
        !self.enabled || (self.base.is_none() && self.wraps.is_empty() && self.additions.is_empty())
    }

    /// 主实现（replace 后的实现）。
    pub fn base(&self) -> Option<&Arc<dyn Behavior>> {
        self.base.as_ref()
    }

    /// wrap 链（按声明顺序）。
    pub fn wraps(&self) -> &[Arc<dyn Behavior>] {
        &self.wraps
    }

    /// 附加行为（按声明顺序）。
    pub fn additions(&self) -> &[Arc<dyn Behavior>] {
        &self.additions
    }

    /// 链深度（base 1 + wraps + additions）。
    pub fn chain_len(&self) -> usize {
        usize::from(self.base.is_some()) + self.wraps.len() + self.additions.len()
    }

    fn for_each(&self, mut call: impl FnMut(&dyn Behavior)) {
        if !self.enabled {
            return;
        }
        if let Some(base) = &self.base {
            call(base.as_ref());
        }
        for behavior in &self.wraps {
            call(behavior.as_ref());
        }
        for behavior in &self.additions {
            call(behavior.as_ref());
        }
    }
}

impl fmt::Debug for ResolvedSlot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResolvedSlot")
            .field("enabled", &self.enabled)
            .field("base", &self.base.is_some())
            .field("wraps", &self.wraps.len())
            .field("additions", &self.additions.len())
            .finish()
    }
}

/// 解析后的扁平行为表：按 `[target.index() * SLOT_COUNT + slot.index()]` 直接索引。
#[derive(Clone, Default)]
pub struct FlatBehaviorTable {
    slots: Vec<ResolvedSlot>,
    generation: u64,
    populated: usize,
}

impl FlatBehaviorTable {
    /// 空表。
    pub fn empty() -> Self {
        Self::default()
    }

    /// 解析代际。
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// 已分配槽位数量（含空槽）。
    pub fn slot_count(&self) -> usize {
        self.slots.len()
    }

    /// 已解析的非空槽位数量。
    pub fn populated_count(&self) -> usize {
        self.populated
    }

    /// 是否无有效行为。
    pub fn is_empty(&self) -> bool {
        self.populated == 0
    }

    /// 按 `(RawId, SlotKind)` 取槽位（越界返回 `None`）。
    #[inline]
    pub fn slot(&self, target: RawId, slot: SlotKind) -> Option<&ResolvedSlot> {
        let index = target.index().checked_mul(SlotKind::COUNT)?.checked_add(slot.index())?;
        self.slots.get(index)
    }

    #[inline]
    fn active_slot(&self, target: RawId, slot: SlotKind) -> Option<&ResolvedSlot> {
        let resolved = self.slot(target, slot)?;
        if resolved.is_empty() {
            None
        } else {
            Some(resolved)
        }
    }

    /// 分发实体生成；返回是否执行了至少一个行为。
    pub fn dispatch_spawn(
        &self,
        target: RawId,
        ctx: &mut BehaviorCtx<'_>,
        state: &mut EntityState,
    ) -> bool {
        let Some(slot) = self.active_slot(target, SlotKind::Spawn) else {
            return false;
        };
        slot.for_each(|behavior| behavior.on_spawn(ctx, state));
        true
    }

    /// 分发实体批量 tick；返回是否执行了至少一个行为。
    pub fn dispatch_tick(
        &self,
        target: RawId,
        ctx: &mut BehaviorCtx<'_>,
        entities: &mut [EntityState],
    ) -> bool {
        let Some(slot) = self.active_slot(target, SlotKind::Tick) else {
            return false;
        };
        slot.for_each(|behavior| behavior.tick_batch(ctx, entities));
        true
    }

    /// 分发实体受伤；返回是否执行了至少一个行为。
    pub fn dispatch_damage(
        &self,
        target: RawId,
        ctx: &mut BehaviorCtx<'_>,
        state: &mut EntityState,
        damage: &mut DamageContext,
    ) -> bool {
        let Some(slot) = self.active_slot(target, SlotKind::Damage) else {
            return false;
        };
        slot.for_each(|behavior| behavior.on_damage(ctx, state, damage));
        true
    }

    /// 分发实体交互；返回是否执行了至少一个行为。
    pub fn dispatch_interact(
        &self,
        target: RawId,
        ctx: &mut BehaviorCtx<'_>,
        state: &mut EntityState,
    ) -> bool {
        let Some(slot) = self.active_slot(target, SlotKind::Interact) else {
            return false;
        };
        slot.for_each(|behavior| behavior.on_interact(ctx, state));
        true
    }

    /// 分发目标选择；返回是否执行了至少一个行为。
    pub fn dispatch_target_select(
        &self,
        target: RawId,
        ctx: &mut BehaviorCtx<'_>,
        state: &mut EntityState,
    ) -> bool {
        let Some(slot) = self.active_slot(target, SlotKind::TargetSelect) else {
            return false;
        };
        slot.for_each(|behavior| behavior.target_select(ctx, state));
        true
    }

    /// 分发方块批量 tick；返回是否执行了至少一个行为。
    pub fn dispatch_block_tick(
        &self,
        target: RawId,
        ctx: &mut BehaviorCtx<'_>,
        blocks: &mut [BlockState],
    ) -> bool {
        let Some(slot) = self.active_slot(target, SlotKind::BlockTick) else {
            return false;
        };
        slot.for_each(|behavior| behavior.block_tick_batch(ctx, blocks));
        true
    }

    /// 分发方块放置；返回是否执行了至少一个行为。
    pub fn dispatch_block_place(
        &self,
        target: RawId,
        ctx: &mut BehaviorCtx<'_>,
        pos: BlockPos,
        state: u32,
    ) -> bool {
        let Some(slot) = self.active_slot(target, SlotKind::BlockPlace) else {
            return false;
        };
        slot.for_each(|behavior| behavior.on_block_place(ctx, pos, state));
        true
    }

    /// 分发方块破坏；返回是否执行了至少一个行为。
    pub fn dispatch_block_break(
        &self,
        target: RawId,
        ctx: &mut BehaviorCtx<'_>,
        pos: BlockPos,
        state: u32,
    ) -> bool {
        let Some(slot) = self.active_slot(target, SlotKind::BlockBreak) else {
            return false;
        };
        slot.for_each(|behavior| behavior.on_block_break(ctx, pos, state));
        true
    }

    /// 分发邻居更新；返回是否执行了至少一个行为。
    pub fn dispatch_neighbor_update(
        &self,
        target: RawId,
        ctx: &mut BehaviorCtx<'_>,
        pos: BlockPos,
    ) -> bool {
        let Some(slot) = self.active_slot(target, SlotKind::NeighborUpdate) else {
            return false;
        };
        slot.for_each(|behavior| behavior.on_neighbor_update(ctx, pos));
        true
    }

    /// 分发物品使用；返回是否执行了至少一个行为。
    pub fn dispatch_item_use(
        &self,
        target: RawId,
        ctx: &mut BehaviorCtx<'_>,
        pos: BlockPos,
        item: RawId,
    ) -> bool {
        let Some(slot) = self.active_slot(target, SlotKind::UseItem) else {
            return false;
        };
        slot.for_each(|behavior| behavior.on_item_use(ctx, pos, item));
        true
    }
}

impl fmt::Debug for FlatBehaviorTable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FlatBehaviorTable")
            .field("slot_count", &self.slots.len())
            .field("populated", &self.populated)
            .field("generation", &self.generation)
            .finish()
    }
}

/// 解析结果：扁平表 + 诊断。
#[derive(Clone)]
pub struct BehaviorResolution {
    /// 拍平后的行为表。
    pub table: FlatBehaviorTable,
    /// 冲突/上限诊断。
    pub diagnostics: Vec<SlotDiagnostic>,
}

impl fmt::Debug for BehaviorResolution {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BehaviorResolution")
            .field("table", &self.table)
            .field("diagnostics", &self.diagnostics)
            .finish()
    }
}

/// 行为槽注册表（启用/重载期可变；解析后冻结为 [`FlatBehaviorTable`]）。
#[derive(Default)]
pub struct BehaviorRegistry {
    registrations: Vec<SlotRegistration>,
    next_seq: u64,
    generation: u64,
}

impl BehaviorRegistry {
    /// 创建空注册表。
    pub fn new() -> Self {
        Self::default()
    }

    /// 注册行为槽覆盖声明（不立即生效，需调用 [`Self::resolve`]）。
    ///
    /// `op == Disable` 时忽略 `behavior`，等价于 [`Self::disable`]。
    pub fn register(
        &mut self,
        plugin: &PluginId,
        target: RawId,
        slot: SlotKind,
        op: BehaviorOp,
        priority: i32,
        behavior: Arc<dyn Behavior>,
    ) -> Result<(), crate::CoreError> {
        let behavior = if op == BehaviorOp::Disable {
            None
        } else {
            Some(behavior)
        };
        self.push(plugin, target, slot, op, priority, behavior)
    }

    /// 注册显式禁用声明。
    pub fn disable(
        &mut self,
        plugin: &PluginId,
        target: RawId,
        slot: SlotKind,
        priority: i32,
    ) -> Result<(), crate::CoreError> {
        self.push(plugin, target, slot, BehaviorOp::Disable, priority, None)
    }

    fn push(
        &mut self,
        plugin: &PluginId,
        target: RawId,
        slot: SlotKind,
        op: BehaviorOp,
        priority: i32,
        behavior: Option<Arc<dyn Behavior>>,
    ) -> Result<(), crate::CoreError> {
        if plugin.as_str().trim().is_empty() {
            return Err(crate::CoreError::InvalidBehavior(
                "empty plugin id".to_string(),
            ));
        }
        if op != BehaviorOp::Disable && behavior.is_none() {
            return Err(crate::CoreError::InvalidBehavior(format!(
                "op {op:?} requires a behavior"
            )));
        }
        self.next_seq += 1;
        self.generation += 1;
        self.registrations.push(SlotRegistration {
            seq: self.next_seq,
            plugin: plugin.clone(),
            target,
            slot,
            op,
            priority,
            behavior,
        });
        Ok(())
    }

    /// 移除指定插件的全部声明；返回移除数量。
    pub fn remove_plugin(&mut self, plugin: &PluginId) -> usize {
        let before = self.registrations.len();
        self.registrations.retain(|reg| &reg.plugin != plugin);
        let removed = before - self.registrations.len();
        if removed > 0 {
            self.generation += 1;
        }
        removed
    }

    /// 清空全部声明。
    pub fn clear(&mut self) {
        if !self.registrations.is_empty() {
            self.registrations.clear();
            self.generation += 1;
        }
    }

    /// 声明数量。
    pub fn len(&self) -> usize {
        self.registrations.len()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.registrations.is_empty()
    }

    /// 结构代际（每次注册/移除递增）。
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// 解析期拍平：按 `(priority, seq)` 处理声明并生成扁平表与诊断。
    pub fn resolve(&self) -> BehaviorResolution {
        struct Builder {
            enabled: bool,
            base: Option<Arc<dyn Behavior>>,
            replace_priority: Option<i32>,
            wraps: Vec<Arc<dyn Behavior>>,
            additions: Vec<Arc<dyn Behavior>>,
        }
        impl Default for Builder {
            fn default() -> Self {
                Self {
                    enabled: true,
                    base: None,
                    replace_priority: None,
                    wraps: Vec::new(),
                    additions: Vec::new(),
                }
            }
        }

        let max_target = self
            .registrations
            .iter()
            .map(|reg| reg.target.index())
            .max()
            .map(|index| index + 1)
            .unwrap_or(0);
        let slot_count = max_target * SlotKind::COUNT;
        let mut builders: Vec<Builder> = (0..slot_count).map(|_| Builder::default()).collect();

        let mut ordered: Vec<&SlotRegistration> = self.registrations.iter().collect();
        ordered.sort_by_key(|reg| (reg.priority, reg.seq));

        let mut diagnostics = Vec::new();
        for reg in ordered {
            let index = reg.target.index() * SlotKind::COUNT + reg.slot.index();
            let builder = &mut builders[index];
            match reg.op {
                BehaviorOp::Replace => {
                    if builder.replace_priority == Some(reg.priority) {
                        diagnostics.push(SlotDiagnostic {
                            plugin: reg.plugin.clone(),
                            target: reg.target,
                            slot: reg.slot,
                            kind: DiagnosticKind::ReplaceConflict {
                                priority: reg.priority,
                            },
                        });
                        continue;
                    }
                    builder.enabled = true;
                    builder.base = reg.behavior.clone();
                    builder.replace_priority = Some(reg.priority);
                }
                BehaviorOp::Wrap => {
                    if builder.wraps.len() >= MAX_WRAP_DEPTH {
                        diagnostics.push(SlotDiagnostic {
                            plugin: reg.plugin.clone(),
                            target: reg.target,
                            slot: reg.slot,
                            kind: DiagnosticKind::WrapDepthExceeded {
                                limit: MAX_WRAP_DEPTH,
                            },
                        });
                        continue;
                    }
                    if let Some(behavior) = &reg.behavior {
                        builder.wraps.push(behavior.clone());
                    }
                }
                BehaviorOp::Add => {
                    if let Some(behavior) = &reg.behavior {
                        builder.additions.push(behavior.clone());
                    }
                }
                BehaviorOp::Disable => {
                    builder.enabled = false;
                }
            }
        }

        let mut slots = Vec::with_capacity(slot_count);
        let mut populated = 0;
        for builder in builders {
            let resolved = ResolvedSlot {
                enabled: builder.enabled,
                base: builder.base,
                wraps: builder.wraps.into_boxed_slice(),
                additions: builder.additions.into_boxed_slice(),
            };
            if !resolved.is_empty() {
                populated += 1;
            }
            slots.push(resolved);
        }

        BehaviorResolution {
            table: FlatBehaviorTable {
                slots,
                generation: self.generation,
                populated,
            },
            diagnostics,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TagBehavior {
        tag: &'static str,
        log: Arc<std::sync::Mutex<Vec<String>>>,
        bump: f64,
    }

    impl TagBehavior {
        fn new(tag: &'static str, log: Arc<std::sync::Mutex<Vec<String>>>) -> Self {
            Self {
                tag,
                log,
                bump: 1.0,
            }
        }
    }

    impl Behavior for TagBehavior {
        fn on_spawn(&self, _ctx: &mut BehaviorCtx<'_>, _state: &mut EntityState) {
            self.log.lock().unwrap().push(self.tag.to_string());
        }

        fn tick_batch(&self, _ctx: &mut BehaviorCtx<'_>, entities: &mut [EntityState]) {
            self.log.lock().unwrap().push(self.tag.to_string());
            for entity in entities {
                entity.pos[0] += self.bump;
            }
        }
    }

    fn entity(id: u64) -> EntityState {
        EntityState {
            entity_id: id,
            type_raw_id: RawId::new(1),
            pos: [0.0, 0.0, 0.0],
            yaw: 0.0,
            pitch: 0.0,
            alive: true,
        }
    }

    #[test]
    fn replace_wrap_add_resolve_and_dispatch_in_order() {
        let log = Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut registry = BehaviorRegistry::new();
        let target = RawId::new(3);
        let plugin_a = PluginId::new("plugin.a");
        let plugin_b = PluginId::new("plugin.b");

        registry
            .register(
                &plugin_a,
                target,
                SlotKind::Tick,
                BehaviorOp::Replace,
                priority::PLUGIN_DEFAULT,
                Arc::new(TagBehavior::new("base", log.clone())),
            )
            .unwrap();
        registry
            .register(
                &plugin_b,
                target,
                SlotKind::Tick,
                BehaviorOp::Wrap,
                priority::PLUGIN_DEFAULT + 1,
                Arc::new(TagBehavior::new("wrap", log.clone())),
            )
            .unwrap();
        registry
            .register(
                &plugin_b,
                target,
                SlotKind::Tick,
                BehaviorOp::Add,
                priority::PLUGIN_DEFAULT + 2,
                Arc::new(TagBehavior::new("add", log.clone())),
            )
            .unwrap();

        let resolution = registry.resolve();
        assert!(resolution.diagnostics.is_empty());
        assert_eq!(resolution.table.generation(), registry.generation());
        assert_eq!(resolution.table.populated_count(), 1);
        let slot = resolution.table.slot(target, SlotKind::Tick).unwrap();
        assert!(slot.is_enabled());
        assert_eq!(slot.chain_len(), 3);

        let mut buffer = CommandBuffer::new();
        let mut ctx = BehaviorCtx::new(0, &mut buffer);
        let mut entities = vec![entity(1), entity(2)];
        assert!(resolution
            .table
            .dispatch_tick(target, &mut ctx, &mut entities));
        assert_eq!(*log.lock().unwrap(), vec!["base", "wrap", "add"]);
        assert_eq!(entities[0].pos[0], 3.0);
        assert_eq!(entities[1].pos[0], 3.0);

        // 未注册目标零开销直接返回 false。
        assert!(!resolution
            .table
            .dispatch_tick(RawId::new(9), &mut ctx, &mut entities));
    }

    #[test]
    fn same_priority_replace_conflict_keeps_first_and_diagnoses_later() {
        let log = Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut registry = BehaviorRegistry::new();
        let target = RawId::new(2);
        registry
            .register(
                &PluginId::new("first"),
                target,
                SlotKind::Spawn,
                BehaviorOp::Replace,
                priority::VANILLA,
                Arc::new(TagBehavior::new("first", log.clone())),
            )
            .unwrap();
        registry
            .register(
                &PluginId::new("second"),
                target,
                SlotKind::Spawn,
                BehaviorOp::Replace,
                priority::VANILLA,
                Arc::new(TagBehavior::new("second", log.clone())),
            )
            .unwrap();
        let resolution = registry.resolve();
        assert_eq!(resolution.diagnostics.len(), 1);
        assert_eq!(resolution.diagnostics[0].plugin, PluginId::new("second"));
        assert_eq!(
            resolution.diagnostics[0].kind,
            DiagnosticKind::ReplaceConflict {
                priority: priority::VANILLA
            }
        );
        let slot = resolution.table.slot(target, SlotKind::Spawn).unwrap();
        assert_eq!(slot.chain_len(), 1);

        // 更高优先级 replace 生效。
        registry
            .register(
                &PluginId::new("higher"),
                target,
                SlotKind::Spawn,
                BehaviorOp::Replace,
                priority::PLUGIN_DEFAULT,
                Arc::new(TagBehavior::new("higher", log.clone())),
            )
            .unwrap();
        let resolution = registry.resolve();
        let slot = resolution.table.slot(target, SlotKind::Spawn).unwrap();
        assert_eq!(slot.chain_len(), 1);
        assert!(slot.base().is_some());
        let mut buffer = CommandBuffer::new();
        let mut ctx = BehaviorCtx::new(0, &mut buffer);
        let mut state = entity(1);
        assert!(resolution.table.dispatch_spawn(target, &mut ctx, &mut state));
        assert_eq!(*log.lock().unwrap(), vec!["higher"]);
    }

    #[test]
    fn wrap_depth_limit_and_disable_semantics() {
        let log = Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut registry = BehaviorRegistry::new();
        let target = RawId::new(5);
        let plugin = PluginId::new("plugin.wrap");
        for index in 0..(MAX_WRAP_DEPTH + 2) {
            registry
                .register(
                    &plugin,
                    target,
                    SlotKind::Tick,
                    BehaviorOp::Wrap,
                    priority::PLUGIN_DEFAULT + index as i32,
                    Arc::new(TagBehavior::new("wrap", log.clone())),
                )
                .unwrap();
        }
        let resolution = registry.resolve();
        assert_eq!(resolution.diagnostics.len(), 2);
        assert!(resolution
            .diagnostics
            .iter()
            .all(|diag| diag.kind == DiagnosticKind::WrapDepthExceeded { limit: MAX_WRAP_DEPTH }));
        assert_eq!(
            resolution
                .table
                .slot(target, SlotKind::Tick)
                .unwrap()
                .chain_len(),
            MAX_WRAP_DEPTH
        );

        // 禁用后 dispatch 返回 false；更高优先级 replace 重新启用。
        let mut registry = BehaviorRegistry::new();
        registry
            .disable(&plugin, target, SlotKind::Tick, priority::PLUGIN_DEFAULT)
            .unwrap();
        let resolution = registry.resolve();
        assert!(resolution
            .table
            .slot(target, SlotKind::Tick)
            .unwrap()
            .is_empty());
        let mut buffer = CommandBuffer::new();
        let mut ctx = BehaviorCtx::new(0, &mut buffer);
        let mut entities = vec![entity(1)];
        assert!(!resolution.table.dispatch_tick(target, &mut ctx, &mut entities));

        registry
            .register(
                &plugin,
                target,
                SlotKind::Tick,
                BehaviorOp::Replace,
                priority::PLUGIN_DEFAULT + 1,
                Arc::new(TagBehavior::new("re-enabled", log.clone())),
            )
            .unwrap();
        let resolution = registry.resolve();
        assert!(resolution
            .table
            .dispatch_tick(target, &mut ctx, &mut entities));
        assert_eq!(*log.lock().unwrap(), vec!["re-enabled"]);
    }

    #[test]
    fn remove_plugin_drops_its_registrations() {
        let log = Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut registry = BehaviorRegistry::new();
        let target = RawId::new(1);
        let a = PluginId::new("a");
        let b = PluginId::new("b");
        registry
            .register(
                &a,
                target,
                SlotKind::Tick,
                BehaviorOp::Replace,
                priority::PLUGIN_DEFAULT,
                Arc::new(TagBehavior::new("a", log.clone())),
            )
            .unwrap();
        registry
            .register(
                &b,
                target,
                SlotKind::Tick,
                BehaviorOp::Wrap,
                priority::PLUGIN_DEFAULT + 1,
                Arc::new(TagBehavior::new("b", log.clone())),
            )
            .unwrap();
        assert_eq!(registry.remove_plugin(&a), 1);
        assert_eq!(registry.len(), 1);
        let resolution = registry.resolve();
        assert_eq!(
            resolution
                .table
                .slot(target, SlotKind::Tick)
                .unwrap()
                .wraps()
                .len(),
            1
        );
    }
}
