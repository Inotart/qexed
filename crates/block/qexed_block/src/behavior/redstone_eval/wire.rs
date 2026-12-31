//! `RedstoneWireBlock` connection shape and `DefaultRedstoneWireEvaluator`
//! power strength evaluation (Java 26.4.1, excludes `REDSTONE_EXPERIMENTS`).
//!
//! The evaluator separates two independent computations, exactly as vanilla:
//! 1. `wire_connection_state` (shape): `getMissingConnections` + `getConnectionState`,
//!    derived only from neighbouring blocks / signal sources.
//! 2. `update_power_strength` (power): `getBlockSignal` (all wires muted via
//!    `shouldSignal = false`) max `getIncomingWireSignal` (raw neighbour `POWER`,
//!    minus 1, same-layer / up-climb / down-drop rules).
//!
//! Because (1) never feeds into (2) and `getBlockSignal` mutes wire self-emission,
//! there is no `side <-> up` oscillation and iterative evaluation converges.

use crate::behavior::redstone_eval::{
    BlockPos, MAX_SIGNAL, REDSTONE_FLAGS, add, prop_u8,
    signal::wire_block_signal,
};
use crate::generated::{BlockKind, BlockState, Facing, Prop, WireSide};
use crate::behavior::redstone_eval::analog::AnalogBlockEntityView;
use crate::traits::{BlockWorldView, UpdateFlags};

/// Result of pure [`update_power_strength`]: target `POWER`, recomputed side
/// connections and the resulting wire [`BlockState`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WireUpdate {
    pub power: u8,
    pub north: WireSide,
    pub east: WireSide,
    pub south: WireSide,
    pub west: WireSide,
    pub state: BlockState,
    pub changed: bool,
    pub flags: UpdateFlags,
}

impl WireUpdate {
    #[inline]
    pub fn side(&self, side: Facing) -> WireSide {
        match side {
            Facing::North => self.north,
            Facing::East => self.east,
            Facing::South => self.south,
            Facing::West => self.west,
            Facing::Down | Facing::Up => WireSide::None,
        }
    }
}

/// `RedstoneWireBlock.ownSignal`: raw `POWER` property.
#[inline]
pub fn wire_own_signal(state: BlockState) -> u8 {
    prop_u8(state, Prop::Power)
}

/// `BlockState.isFaceSturdy(..., SupportType.FULL)` approximated from generated
/// collision boxes: every 16x16 cell on the requested face must be covered.
/// Exact for full cubes, slabs, stairs, walls, fences, trapdoors, etc.
pub fn is_face_sturdy(state: BlockState, side: Facing) -> bool {
    let meta = state.meta();
    if matches!(meta.collision, crate::generated::CollisionKind::FullCube) { return true; }
    let boxes = crate::generated::shape_boxes(state.to_id());
    const CELLS: i32 = 16;
    let eps = 1e-4_f64;
    for i in 0..CELLS {
        let u = (f64::from(i) + 0.5) / f64::from(CELLS);
        for j in 0..CELLS {
            let v = (f64::from(j) + 0.5) / f64::from(CELLS);
            let (x, y, z) = match side {
                Facing::Up => (u, 1.0 - eps, v),
                Facing::Down => (u, eps, v),
                Facing::North => (u, v, eps),
                Facing::South => (u, v, 1.0 - eps),
                Facing::West => (eps, u, v),
                Facing::East => (1.0 - eps, u, v),
            };
            let covered = boxes.iter().any(|b| {
                !b.is_empty()
                    && x >= b.min_x && x <= b.max_x
                    && y >= b.min_y && y <= b.max_y
                    && z >= b.min_z && z <= b.max_z
            });
            if !covered { return false; }
        }
    }
    true
}

/// `RedstoneWireBlock.canSurviveOn`: face sturdy upward or a hopper.
pub fn can_survive_on<W: BlockWorldView + ?Sized>(world: &W, pos: BlockPos) -> bool {
    let state = BlockState(world.get_state(pos));
    is_face_sturdy(state, Facing::Up) || state.kind() == BlockKind::Hopper
}

/// `RedstoneWireBlock.shouldConnectTo(state, getter, pos, direction)`
/// delegating to [`should_redstone_wire_connect_to`](crate::behavior::redstone_eval::should_redstone_wire_connect_to).
pub fn wire_should_connect_to<W: BlockWorldView + ?Sized>(
    world: &W,
    pos: BlockPos,
    side: Option<Facing>,
) -> bool {
    crate::behavior::redstone_eval::signal::should_redstone_wire_connect_to(world, pos, side)
}

/// `RedstoneWireBlock.getConnectingSide(level, pos, direction, canConnectUp)`.
pub fn wire_connection_side<W: AnalogBlockEntityView + ?Sized>(
    world: &W,
    pos: BlockPos,
    direction: Facing,
    can_connect_up: bool,
) -> WireSide {
    let relative = add(pos, direction);
    let rs = BlockState(world.get_state(relative));
    if can_connect_up {
        // TrapDoorBlock is special-cased in vanilla before canSurviveOn.
        let is_placeable_above = crate::behavior::redstone_eval::signal::is_trapdoor(rs.kind())
            || can_survive_on(world, relative);
        if is_placeable_above && wire_should_connect_to(world, add(relative, Facing::Up), None) {
            return if is_face_sturdy(rs, direction.opposite()) {
                WireSide::Up
            } else {
                WireSide::Side
            };
        }
    }
    if wire_should_connect_to(world, relative, Some(direction))
        || (!rs.meta().redstone_conductor
            && wire_should_connect_to(world, add(relative, Facing::Down), None))
    {
        WireSide::Side
    } else {
        WireSide::None
    }
}

#[inline]
fn is_connected(side: WireSide) -> bool {
    side != WireSide::None
}

#[inline]
fn is_dot(n: WireSide, e: WireSide, s: WireSide, w: WireSide) -> bool {
    !is_connected(n) && !is_connected(s) && !is_connected(e) && !is_connected(w)
}

fn default_wire_state(power: u8) -> BlockState {
    BlockState(BlockKind::RedstoneWire.first_state_id()).with_power(power.clamp(0, 15))
}

/// `RedstoneWireBlock.getConnectionState` + `getMissingConnections`.
pub fn wire_connection_state<W: AnalogBlockEntityView + ?Sized>(
    world: &W,
    state: BlockState,
    pos: BlockPos,
) -> BlockState {
    let was_dot = is_dot(
        prop_wire_side(state, Prop::North),
        prop_wire_side(state, Prop::East),
        prop_wire_side(state, Prop::South),
        prop_wire_side(state, Prop::West),
    );
    let power = wire_own_signal(state);
    let mut s = default_wire_state(power);
    let can_connect_up = !BlockState(world.get_state(add(pos, Facing::Up)))
        .meta().redstone_conductor;
    for &dir in &[Facing::North, Facing::East, Facing::South, Facing::West] {
        let prop = wire_prop(dir);
        s = s.with(prop, wire_connection_side(world, pos, dir, can_connect_up).to_value());
    }
    let (mut n, mut e, mut south, mut w) = (
        prop_wire_side(s, Prop::North),
        prop_wire_side(s, Prop::East),
        prop_wire_side(s, Prop::South),
        prop_wire_side(s, Prop::West),
    );
    if was_dot && is_dot(n, e, south, w) { return s; }
    let ns_empty = !is_connected(n) && !is_connected(south);
    let ew_empty = !is_connected(e) && !is_connected(w);
    if !is_connected(w) && ns_empty { w = WireSide::Side; }
    if !is_connected(e) && ns_empty { e = WireSide::Side; }
    if !is_connected(n) && ew_empty { n = WireSide::Side; }
    if !is_connected(south) && ew_empty { south = WireSide::Side; }
    s.with_wire_north(n)
        .with_wire_east(e)
        .with_wire_south(south)
        .with_wire_west(w)
}

#[inline]
pub(crate) fn wire_prop(dir: Facing) -> Prop {
    match dir {
        Facing::North => Prop::North,
        Facing::East => Prop::East,
        Facing::South => Prop::South,
        Facing::West => Prop::West,
        _ => Prop::North,
    }
}

#[inline]
fn prop_wire_side(state: BlockState, prop: Prop) -> WireSide {
    state.get(prop).and_then(WireSide::from_value).unwrap_or(WireSide::None)
}

/// `RedstoneWireEvaluator.getIncomingWireSignal(level, pos)`:
/// max raw `POWER` of connected horizontal / up-climbing / down-dropping wires, minus 1.
pub fn wire_incoming_signal<W: AnalogBlockEntityView + ?Sized>(world: &W, pos: BlockPos) -> u8 {
    let mut wire_signal = 0_u8;
    let above_pos = add(pos, Facing::Up);
    let above_conductor = BlockState(world.get_state(above_pos)).meta().redstone_conductor;
    for &dir in &[Facing::North, Facing::East, Facing::South, Facing::West] {
        let neighbor_pos = add(pos, dir);
        let neighbor_state = BlockState(world.get_state(neighbor_pos));
        wire_signal = wire_signal.max(wire_raw_power(neighbor_state));
        let neighbor_conductor = neighbor_state.meta().redstone_conductor;
        if neighbor_conductor && !above_conductor {
            let above_neighbor = add(neighbor_pos, Facing::Up);
            wire_signal = wire_signal.max(wire_raw_power(BlockState(world.get_state(above_neighbor))));
        } else if !neighbor_conductor {
            let below_neighbor = add(neighbor_pos, Facing::Down);
            wire_signal = wire_signal.max(wire_raw_power(BlockState(world.get_state(below_neighbor))));
        }
    }
    wire_signal.saturating_sub(1)
}

#[inline]
fn wire_raw_power(state: BlockState) -> u8 {
    if state.kind() == BlockKind::RedstoneWire { prop_u8(state, Prop::Power) } else { 0 }
}

/// Pure `DefaultRedstoneWireEvaluator.updatePowerStrength`.
///
/// Returns the target `POWER`, recomputed connection sides, resulting
/// [`BlockState`], whether `POWER` changed, and the update flags vanilla
/// would pass to `Level.setBlock` / `updateNeighborsAt`.
pub fn update_power_strength<W: AnalogBlockEntityView + ?Sized>(world: &W, pos: BlockPos) -> WireUpdate {
    let current = BlockState(world.get_state(pos));
    let block_signal = wire_block_signal(world, pos);
    let target = if block_signal == MAX_SIGNAL {
        MAX_SIGNAL
    } else {
        block_signal.max(wire_incoming_signal(world, pos))
    };
    let shape = wire_connection_state(world, current, pos);
    let final_state = shape.with_power(target);
    let changed = wire_own_signal(current) != target;
    WireUpdate {
        power: target,
        north: prop_wire_side(final_state, Prop::North),
        east: prop_wire_side(final_state, Prop::East),
        south: prop_wire_side(final_state, Prop::South),
        west: prop_wire_side(final_state, Prop::West),
        state: final_state,
        changed,
        flags: REDSTONE_FLAGS,
    }
}

/// Iteratively apply [`update_power_strength`] to `positions` until a fixed
/// point (monotone convergence in at most `16 * positions.len()` passes).
/// Returns the number of iterations performed; the last pass changes nothing.
pub fn converge_wire_power<W: AnalogBlockEntityView>(
    world: &mut W,
    positions: &[BlockPos],
) -> usize {
    let max_passes = 16 * positions.len().max(1);
    for pass in 0..max_passes {
        let mut any_changed = false;
        for &pos in positions {
            let current = world.get_state(pos);
            if BlockState(current).kind() != BlockKind::RedstoneWire { continue; }
            let result = update_power_strength(world, pos);
            if result.state.to_id() != current {
                world.set_state(pos, result.state.to_id(), result.flags);
                any_changed = true;
            }
        }
        if !any_changed { return pass + 1; }
    }
    max_passes
}

/// `RedstoneWireBlock.getSignal` for a standalone wire state with explicit shape.
pub fn wire_emitted_signal(state: BlockState, should_signal: bool, side: Facing) -> u8 {
    if !should_signal || side == Facing::Down { return 0; }
    let power = wire_own_signal(state);
    if power == 0 { return 0; }
    if side == Facing::Up { return power; }
    if is_connected(prop_wire_side(state, wire_prop(side.opposite()))) { power } else { 0 }
}
