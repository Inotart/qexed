//! Standalone, strongly typed block layer for Minecraft 26.4.1 (protocol 779).
//!
//! - [`generated`] is 100% produced by `tools/gen_blocks.py --apply` (DO NOT EDIT).
//! - [`traits`] and [`behavior`] are hand-written and never touched by the generator.
//! - No business crate is linked or referenced.

pub mod behavior;
pub mod generated;
pub mod traits;

pub use generated::{
    AIR, BIOME_COUNT, BLOCK_COUNT, GAME_VERSION, ITEM_COUNT, PROTOCOL_VERSION, STATE_COUNT,
    Aabb, BlockEntityKind, BlockKind, BlockMeta, BlockState, BreakInfo, CollisionKind, Delay,
    DropSpec, Facing, Half, Hinge, OffsetType, PostProcess, PredicateRule, Prop, PushReaction,
    RedstoneWireState, STATE_NAMES, SHAPE_COUNT, SlabType, SoundSet, StairShape, ToolKind,
    ToolTier, Value, WallConnection, WallHeight, WireSide, bool_to_value, break_info,
    drop_for_state, int_to_value, meta, shape_boxes, shape_is_empty,
};
pub use behavior::redstone_eval::AnalogBlockEntityView;
pub use traits::{
    BlockEntityBehavior, BlockType, BlockUpdateHook, BlockWorldView, Connectable, Orientable,
    PartSlot, RandomTick, RedstoneSignal, ScheduledTick, SoundProfile, SupportRule, TwoPart,
    UpdateFlags, UseBehavior, UseContext,
};
