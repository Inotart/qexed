//! 同步、确定性的方块行为契约。
//!
//! 行为按 `block_state_id` 由 [`crate::BlockBehaviorRegistry`] 路由，
//! 所有钩子返回纯数据 [`BehaviorOutcome`]；不依赖 tokio、IPC 或跨帧全局状态。

use crate::context::{
    ActorRef, BlockAddress, Direction, Hand, ItemSlotRef, OutputEvent, StateUpdateFlags,
};

/// 每次行为回调的统一基础字段（由宿主按当前模拟帧确定性填充）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BehaviorContext {
    /// 核心校验过的目标方块地址。
    pub address: BlockAddress,
    /// 路由命中的方块状态 ID。
    pub state_id: u32,
    /// 当前确定性模拟 tick。
    pub tick: u64,
    /// 由 tick/输入派生的确定性种子（随机刻等使用，无全局 RNG）。
    pub seed: u64,
}

/// 计划刻输入项；字段声明顺序即确定性排序键
/// `(tick, priority, sequence, address, state_id, payload)`。
///
/// `sequence` 由宿主在入队时单调赋予，用于打破同 tick / 同优先级的平局；
/// 注册表自身不持有跨帧递增计数器。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScheduledTick {
    pub tick: u64,
    /// 数值越小优先级越高（红石相位可约定 0 = 常规传播）。
    pub priority: u8,
    pub sequence: u64,
    pub address: BlockAddress,
    /// 调度时的状态 ID，同时作为批量处理的路由键。
    pub state_id: u32,
    /// 附加载荷（如红石信号强度或酿造剩余 tick）。
    pub payload: u32,
}

impl ScheduledTick {
    #[inline]
    pub const fn new(
        tick: u64,
        priority: u8,
        sequence: u64,
        address: BlockAddress,
        state_id: u32,
        payload: u32,
    ) -> Self {
        Self {
            tick,
            priority,
            sequence,
            address,
            state_id,
            payload,
        }
    }
}

/// 放置来源。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PlaceSource {
    Player(ActorRef),
    Dispenser(BlockAddress),
    Piston(BlockAddress),
    World,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlacedEvent {
    pub base: BehaviorContext,
    pub previous_state_id: u32,
    pub source: PlaceSource,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrokenEvent {
    pub base: BehaviorContext,
    pub breaker: Option<ActorRef>,
    pub tool_slot: Option<ItemSlotRef>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NeighborChangedEvent {
    pub base: BehaviorContext,
    pub neighbor: BlockAddress,
    pub neighbor_state_id: u32,
    pub from: Direction,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UseEvent {
    pub base: BehaviorContext,
    pub actor: ActorRef,
    pub hand: Hand,
    pub face: Direction,
    pub held_slot: ItemSlotRef,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScheduledTickEvent {
    pub base: BehaviorContext,
    pub priority: u8,
    pub payload: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RandomTickEvent {
    pub base: BehaviorContext,
}

/// 红石强/弱信号查询上下文。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PowerQuery {
    pub base: BehaviorContext,
    pub from: Direction,
}

/// 声明式命令执行请求；解析、权限与命令树始终归核心所有。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CommandSource {
    CommandBlock(BlockAddress),
    Player(ActorRef),
    Script,
}

/// 行为输出的纯数据动作，由宿主按顺序执行。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum BehaviorAction {
    SetState {
        address: BlockAddress,
        state_id: u32,
        flags: StateUpdateFlags,
    },
    SetBlockEntityNbt {
        address: BlockAddress,
        nbt: Vec<u8>,
    },
    DeductItem {
        actor: ActorRef,
        slot: ItemSlotRef,
        count: u32,
    },
    DropItem {
        address: BlockAddress,
        /// 不透明物品栈编码字节；由核心物品注册表解释。
        payload: Vec<u8>,
    },
    EmitCommand {
        address: BlockAddress,
        command: String,
        source: CommandSource,
    },
    Output(OutputEvent),
}

impl From<OutputEvent> for BehaviorAction {
    #[inline]
    fn from(event: OutputEvent) -> Self {
        Self::Output(event)
    }
}

/// 同步行为回调的统一结果：纯数据、可重放、无副作用句柄。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BehaviorOutcome {
    pub actions: Vec<BehaviorAction>,
    pub schedule_ticks: Vec<ScheduledTick>,
    /// 行为是否接管了该事件；`false` 且无输出表示交由核心默认流程处理。
    pub handled: bool,
}

impl BehaviorOutcome {
    #[inline]
    pub const fn empty() -> Self {
        Self {
            actions: Vec::new(),
            schedule_ticks: Vec::new(),
            handled: false,
        }
    }

    #[inline]
    pub const fn handled() -> Self {
        Self {
            actions: Vec::new(),
            schedule_ticks: Vec::new(),
            handled: true,
        }
    }

    #[inline]
    pub fn with_action(mut self, action: BehaviorAction) -> Self {
        self.actions.push(action);
        self.handled = true;
        self
    }

    #[inline]
    pub fn with_tick(mut self, tick: ScheduledTick) -> Self {
        self.schedule_ticks.push(tick);
        self.handled = true;
        self
    }

    #[inline]
    pub fn is_noop(&self) -> bool {
        !self.handled && self.actions.is_empty() && self.schedule_ticks.is_empty()
    }
}

/// 核心默认行为兜底实现（全部无操作）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DefaultBehavior;

impl BlockBehavior for DefaultBehavior {}

/// 方块行为插件实现的同步契约。
///
/// 所有方法都有默认空实现：插件只需覆写所关心的钩子。
/// 路由由 [`crate::BlockBehaviorRegistry`] 按 `event.base.state_id` 完成，
/// 插件无需也不应横向依赖 `block` / `item` / `entity` / `play_world` 四个 crate。
pub trait BlockBehavior: Send + Sync {
    fn on_placed(&self, _ctx: &dyn crate::BlockContext, _event: &PlacedEvent) -> BehaviorOutcome {
        BehaviorOutcome::empty()
    }

    fn on_broken(&self, _ctx: &dyn crate::BlockContext, _event: &BrokenEvent) -> BehaviorOutcome {
        BehaviorOutcome::empty()
    }

    fn on_neighbor_changed(
        &self,
        _ctx: &dyn crate::BlockContext,
        _event: &NeighborChangedEvent,
    ) -> BehaviorOutcome {
        BehaviorOutcome::empty()
    }

    fn on_use(&self, _ctx: &dyn crate::BlockContext, _event: &UseEvent) -> BehaviorOutcome {
        BehaviorOutcome::empty()
    }

    fn on_scheduled_tick(
        &self,
        _ctx: &dyn crate::BlockContext,
        _event: &ScheduledTickEvent,
    ) -> BehaviorOutcome {
        BehaviorOutcome::empty()
    }

    fn on_random_tick(
        &self,
        _ctx: &dyn crate::BlockContext,
        _event: &RandomTickEvent,
    ) -> BehaviorOutcome {
        BehaviorOutcome::empty()
    }

    fn strong_power(&self, _ctx: &dyn crate::BlockContext, _query: &PowerQuery) -> u8 {
        0
    }

    fn weak_power(&self, _ctx: &dyn crate::BlockContext, _query: &PowerQuery) -> u8 {
        0
    }
}
