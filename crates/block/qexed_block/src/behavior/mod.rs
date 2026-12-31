//! Hand-written behaviour examples and dispatch helpers.
//!
//! The generator never writes here; hosts are expected to replace or extend these
//! examples with their own registries of [`crate::traits`] implementations.

pub mod redstone;

pub use redstone::{
    ButtonState, ComparatorState, LeverState, RedstoneWireState, RepeaterState, WireSignal,
};
