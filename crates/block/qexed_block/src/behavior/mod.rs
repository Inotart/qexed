//! Hand-written behaviour examples and dispatch helpers.
//!
//! The generator never writes here; hosts are expected to replace or extend these
//! examples with their own registries of [`crate::traits`] implementations.

pub mod block_entities;
pub mod redstone;
pub mod ticking;
pub mod redstone_eval;
pub mod interactions;
pub mod placement;

pub use block_entities::{
    BlockEntityFactory, BlockEntityStore, ChestBehavior, FurnaceBehavior,
    block_entity_for_kind, block_entity_for_state, is_valid_block_entity,
};

pub use redstone::{
    ButtonState, ComparatorState, LeverState, RedstoneWireState, RepeaterState, WireSignal,
};
