//! `qexed_block_behavior` — 方块行为插件化核心契约与宿主门面。
//!
//! ## 分层边界
//!
//! - **核心自带（只读、绝不让插件处理/修改）**：`qexed_block` 的 26.4.1 / 协议 779
//!   静态方块状态表（37,840 个 `block_state_id`），以及区块流式加载、持久化、
//!   权限与命令树。本 crate 仅通过 [`context::static_facts`] 暴露只读事实查询。
//! - **插件负责**：方块行为（红石、命令方块、酿造台等），只实现
//!   [`BlockBehavior`]，通过宿主注入的 `&dyn BlockContext` 访问最小受控能力，
//!   返回纯数据 [`BehaviorOutcome`]。
//! - **4 crate 解耦**：行为不横向依赖 `block` / `item` / `entity` / `play_world`；
//!   宿主在 `PlayWorld` 实现一次 [`BlockContext`]，统一注入所有行为插件。
//!
//! ## 同步与批量约束
//!
//! - 红石等热路径为同步、确定性、批量 ABI：见
//!   [`BlockBehaviorRegistry::process_scheduled_ticks`]，默认 256/tick 预算门禁；
//! - 不依赖 tokio、IPC、进程桥，注册表不持有跨帧可变全局状态；
//! - 本 crate 尚未接入生产路径，接线点在 `PlayWorld`（由主会话后续完成）。

pub mod behavior;
pub mod context;
pub mod examples;
pub mod registry;

pub use behavior::{
    BehaviorAction, BehaviorContext, BehaviorOutcome, BlockBehavior, BrokenEvent, CommandSource,
    DefaultBehavior, NeighborChangedEvent, PlaceSource, PlacedEvent, PowerQuery, RandomTickEvent,
    ScheduledTick, ScheduledTickEvent, UseEvent,
};
pub use context::{
    BLOCK_COUNT, STATE_COUNT, ActorRef, BlockAddress, BlockContext, ContextError, Direction,
    FrameChannel, Hand, ItemSlotRef, OutputEvent, StateUpdateFlags, StaticBlockFacts,
    is_valid_state_id, static_facts,
};
pub use registry::{
    BatchError, BatchOutcome, BlockBehaviorRegistry, CORE_PLUGIN_ID, ProcessedTick,
    REDSTONE_TICK_BUDGET, RegistryError, deterministic_seed,
};
