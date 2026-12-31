//! Example redstone behaviour implementations proving generated data and
//! hand-written behaviour are fully decoupled.

pub use crate::generated::states::{BlockState, ComparatorState, LeverState, RedstoneWireState, RepeaterState};
use crate::generated::is_buttons;
use crate::generated::{ComparatorMode, Facing, WireSide};
use crate::traits::{RedstoneSignal, UpdateFlags};

pub type ButtonState = LeverState;

/// Strong/weak power adapter for any redstone state struct.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WireSignal<T>(pub T);

impl RedstoneSignal for RedstoneWireState {
    /// A wire conducts `power` horizontally and downward, but not upward into air.
    fn emitted_signal(&self, side: Option<Facing>) -> u8 {
        match side {
            Some(Facing::Up) => 0,
            Some(_) => {
                let connected = matches!(self.north, WireSide::Side | WireSide::Up)
                    || matches!(self.east, WireSide::Side | WireSide::Up)
                    || matches!(self.south, WireSide::Side | WireSide::Up)
                    || matches!(self.west, WireSide::Side | WireSide::Up);
                if connected { self.power } else { 0 }
            }
            None => 0,
        }
    }
}

impl RedstoneSignal for RepeaterState {
    fn emitted_signal(&self, side: Option<Facing>) -> u8 {
        if self.powered && !self.locked && side == Some(self.facing) { 15 } else { 0 }
    }
}

impl RedstoneSignal for ComparatorState {
    fn emitted_signal(&self, side: Option<Facing>) -> u8 {
        if self.powered && side == Some(self.facing) { 15 } else { 0 }
    }
}

impl ComparatorState {
    /// `compare` / `subtract` mode is available directly on the typed struct.
    pub const fn mode(&self) -> ComparatorMode {
        self.mode
    }
}

impl RedstoneSignal for LeverState {
    /// Shared schema for levers and all wooden/stone buttons in 26.4.1.
    fn emitted_signal(&self, _side: Option<Facing>) -> u8 {
        if self.powered { 15 } else { 0 }
    }
}

impl<T: crate::generated::StateView> crate::generated::StateView for WireSignal<T> {
    fn state_id(&self) -> u32 {
        self.0.state_id()
    }
}

impl<T: RedstoneSignal + crate::generated::StateView> RedstoneSignal for WireSignal<T> {
    fn emitted_signal(&self, side: Option<Facing>) -> u8 {
        self.0.emitted_signal(side)
    }
}

/// Dispatch on the raw state's block kind for the five redstone families.
/// Button detection uses the generated `buttons` tag (`const fn` binary search over
/// `u16` block kind IDs), never string suffix matching.
#[inline]
pub fn redstone_signal_for_state(state: BlockState, side: Option<Facing>) -> Option<u8> {
    use crate::generated::BlockKind;
    match state.kind() {
        BlockKind::RedstoneWire => Some(RedstoneWireState::from_id(state.to_id()).emitted_signal(side)),
        BlockKind::Repeater => Some(RepeaterState::from_id(state.to_id()).emitted_signal(side)),
        BlockKind::Comparator => Some(ComparatorState::from_id(state.to_id()).emitted_signal(side)),
        BlockKind::Lever => Some(LeverState::from_id(state.to_id()).emitted_signal(side)),
        k if is_buttons(k) => Some(ButtonState::from_id(state.to_id()).emitted_signal(side)),
        _ => None,
    }
}

/// Typical neighbor-update flag set used when a redstone state changes.
pub const REDSTONE_UPDATE_FLAGS: UpdateFlags = UpdateFlags::NEIGHBORS
    .with(UpdateFlags::CLIENTS)
    .with(UpdateFlags::REDSTONE_NO_PROPAGATE);
