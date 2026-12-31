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
    BlockEntityKind, BlockKind, BlockMeta, BlockState, BreakInfo, CollisionKind, Delay, DropSpec,
    Facing, Half, Hinge, Prop, RedstoneWireState, STATE_NAMES, SlabType, SoundSet, StairShape, ToolKind,
    ToolTier, Value, WallConnection, WallHeight, WireSide, break_info, drop_for_state, meta,
};
pub use traits::{
    BlockEntityBehavior, BlockType, BlockUpdateHook, BlockWorldView, Connectable, Orientable,
    PartSlot, RandomTick, RedstoneSignal, ScheduledTick, SoundProfile, SupportRule, TwoPart,
    UpdateFlags, UseBehavior, UseContext,
};
