//! Example redstone behaviour implementations proving generated data and
//! hand-written behaviour are fully decoupled.
//!
//! Signal directions follow vanilla 26.4.1 bytecode:
//! `RedstoneWireBlock.getSignal`, `LeverBlock/ButtonBlock.getDirectSignal`,
//! `DiodeBlock.getSignal/getDirectSignal`.

pub use crate::generated::states::{BlockState, ComparatorState, LeverState, RedstoneWireState, RepeaterState};
use crate::generated::{Face, Facing};
use crate::traits::{RedstoneSignal, UpdateFlags};

pub type ButtonState = LeverState;

/// Strong/weak power adapter for any redstone state struct.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WireSignal<T>(pub T);

impl RedstoneWireState {
    /// Vanilla `RedstoneWireBlock.ownSignal`: raw `POWER` property.
    pub const fn own_signal(&self) -> u8 { self.power }
}

impl RedstoneSignal for RedstoneWireState {
    /// Vanilla `getSignal`: horizontal sides emit `power` unconditionally;
    /// `DOWN` emits 0; upward connection depends on neighbour-aware
    /// `getConnectionState`, so the pure-state approximation returns 0.
    fn emitted_signal(&self, side: Option<Facing>) -> u8 {
        match side {
            Some(Facing::Down) | Some(Facing::Up) | None => 0,
            Some(_) => self.power,
        }
    }

    /// Vanilla `RedstoneWireBlock.getSignal`: `DOWN` = 0, `power == 0` = 0,
    /// horizontal sides = `power`; `UP` requires neighbour-aware
    /// `getConnectionState` so the pure-state approximation returns 0.
    fn get_signal<W: crate::traits::BlockWorldView>(
        &self, _world: &W, _pos: (i32, i32, i32), side: Facing,
    ) -> u8 {
        if matches!(side, Facing::Down | Facing::Up) || self.power == 0 { 0 } else { self.power }
    }

    /// Vanilla `RedstoneWireBlock.shouldConnectTo`: connects to redstone
    /// conductors (glass qualifies, stairs/leaves/ice do not) and signal sources.
    fn should_connect_to<W: crate::traits::BlockWorldView>(
        &self, world: &W, pos: (i32, i32, i32), side: Facing,
    ) -> bool {
        let (dx, dy, dz) = match side {
            Facing::North => (0, 0, -1), Facing::South => (0, 0, 1),
            Facing::West => (-1, 0, 0), Facing::East => (1, 0, 0),
            Facing::Up => (0, 1, 0), Facing::Down => (0, -1, 0),
        };
        let neighbor = BlockState(world.get_state((pos.0 + dx, pos.1 + dy, pos.2 + dz)));
        neighbor.is_redstone_conductor()
            || neighbor.kind() == crate::generated::BlockKind::RedstoneWire
            || redstone_signal_for_state(neighbor, None).is_some()
    }
}

impl RedstoneSignal for RepeaterState {
    /// Vanilla `DiodeBlock`: `getDirectSignal == getSignal`, emitted toward `facing`.
    fn emitted_signal(&self, side: Option<Facing>) -> u8 {
        if self.powered && !self.locked && side == Some(self.facing) { 15 } else { 0 }
    }
}

impl RedstoneSignal for ComparatorState {
    /// Vanilla `DiodeBlock`: strong signal toward `facing` when powered.
    fn emitted_signal(&self, side: Option<Facing>) -> u8 {
        if self.powered && side == Some(self.facing) { 15 } else { 0 }
    }
}

impl RedstoneSignal for LeverState {
    /// Shared schema for levers and all wooden/stone buttons in 26.4.1.
    /// Vanilla `getDirectSignal`: only the attached direction (`face`/`facing`)
    /// receives 15 when powered.
    fn emitted_signal(&self, side: Option<Facing>) -> u8 {
        if !self.powered { return 0; }
        let attached = match self.face {
            Face::Floor => Facing::Down,
            Face::Ceiling => Facing::Up,
            Face::Wall => self.facing,
        };
        if side == Some(attached) { 15 } else { 0 }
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
/// Button detection uses the generated `is_button_kind!` macro, which expands to
/// compile-time-checked `BlockKind` variant patterns (O(1), no string or table lookup).
#[inline]
pub fn redstone_signal_for_state(state: BlockState, side: Option<Facing>) -> Option<u8> {
    use crate::generated::BlockKind;
    match state.kind() {
        BlockKind::RedstoneWire => Some(RedstoneWireState::from_id(state.to_id()).emitted_signal(side)),
        BlockKind::Repeater => Some(RepeaterState::from_id(state.to_id()).emitted_signal(side)),
        BlockKind::Comparator => Some(ComparatorState::from_id(state.to_id()).emitted_signal(side)),
        BlockKind::Lever => Some(LeverState::from_id(state.to_id()).emitted_signal(side)),
        k if crate::is_button_kind!(k) => Some(ButtonState::from_id(state.to_id()).emitted_signal(side)),
        _ => None,
    }
}

/// Typical neighbor-update flag set used when a redstone state changes.
pub const REDSTONE_UPDATE_FLAGS: UpdateFlags = UpdateFlags::NEIGHBORS
    .with(UpdateFlags::CLIENTS)
    .with(UpdateFlags::REDSTONE_NO_PROPAGATE);
