//! Scheduled tick evaluation, diamond debounce and `BlockUpdateHook` glue.
//!
//! All delays are in 20 TPS game ticks from 26.4.1 bytecode:
//! repeater `delay * 2` (2/4/6/8), comparator 2, observer 2, torch 2 (160 on
//! burnout), stone button 20 / wooden button 30, normal plate 20 / weighted
//! plate 10, redstone lamp off 4, piston block event 1, dispenser/dropper/
//! crafter 4, command block 1, sculk sensor active 30 / cooldown 10, lightning
//! rod 8, detector rail 20, tripwire hook 10, target hit 8..=20, lectern 2,
//! composter 20.
//!
//! "Diamond debounce": when several update paths converge on the same component
//! during one propagation wave, [`neighbor_update`] deduplicates by position via
//! a `BTreeSet<BlockPos>` (mirroring vanilla `willTickThisTick` /
//! `hasScheduledTick`), so only one scheduled tick is enqueued.

use std::collections::BTreeSet;

use crate::behavior::redstone_eval::{
    BlockPos, REDSTONE_FLAGS, add,
    analog::{AnalogBlockEntityView, NoEntitySignal},
    classify::is_door,
    piston::{PistonAction, PistonMovePlan, piston_neighbor_signal, resolve_piston},
    prop_bool, prop_facing, prop_u8,
    signal::{
        diode_alternate_signal, diode_input_signal, has_neighbor_signal, is_wooden_or_stone_plate,
        is_weighted_plate,
    },
};
use crate::generated::{BlockKind, BlockState, Facing, Prop, Value};
use crate::traits::{BlockUpdateHook, ScheduledTick, BlockWorldView, UpdateFlags};

/// A scheduled tick request (position + delay in game ticks).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ScheduledTickEvent {
    pub pos: BlockPos,
    pub delay: u32,
    /// Host-defined payload (torch burnout bit 31, toggle count low 16 bits).
    pub payload: u32,
}

/// A state transition to be applied at `pos`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StateUpdate {
    pub pos: BlockPos,
    pub state: BlockState,
    pub flags: UpdateFlags,
}

/// Complete outcome of a scheduled tick or neighbor update.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct TickOutcome {
    pub updates: Vec<StateUpdate>,
    pub ticks: Vec<ScheduledTickEvent>,
    pub flags: UpdateFlags,
    /// `ComparatorBlockEntity.setOutputSignal` value when a comparator refreshed.
    pub comparator_output: Option<i32>,
    /// True when a dispenser / dropper / crafter dispatch should happen.
    pub dispense: bool,
    /// True when a command block should execute its command.
    pub execute_command: bool,
    /// Piston block event awaiting execution (delay 1 tick).
    pub piston_action: Option<PistonAction>,
    pub piston_plan: Option<PistonMovePlan>,
}

impl TickOutcome {
    pub fn is_empty(&self) -> bool {
        self.updates.is_empty()
            && self.ticks.is_empty()
            && self.comparator_output.is_none()
            && !self.dispense
            && !self.execute_command
            && self.piston_action.is_none()
    }
    #[inline]
    fn update(&mut self, pos: BlockPos, state: BlockState) {
        self.updates.push(StateUpdate { pos, state, flags: REDSTONE_FLAGS });
        self.flags = self.flags.with(REDSTONE_FLAGS);
    }
    #[inline]
    fn schedule(&mut self, pos: BlockPos, delay: u32) {
        self.ticks.push(ScheduledTickEvent { pos, delay, payload: 0 });
    }
    #[inline]
    fn schedule_with_payload(&mut self, pos: BlockPos, delay: u32, payload: u32) {
        self.ticks.push(ScheduledTickEvent { pos, delay, payload });
    }
}

/// Stone / polished blackstone buttons: 20 ticks; all wooden/bamboo/nether
/// buttons: 30 ticks (`Blocks.java` `new ButtonBlock(..., 20|30, ...)`).
pub fn button_release_delay(kind: BlockKind) -> u32 {
    if matches!(kind, BlockKind::StoneButton | BlockKind::PolishedBlackstoneButton) { 20 } else { 30 }
}

/// Pressure plate release delay: 20 for normal, 10 for weighted.
pub fn plate_release_delay(kind: BlockKind) -> u32 {
    if is_weighted_plate(kind) { 10 } else { 20 }
}

/// Redstone torch burnout history (`RedstoneTorchBlock.RECENT_TOGGLE_TIMER = 60`,
/// `MAX_RECENT_TOGGLES = 8`, `RESTART_DELAY = 160`).
#[derive(Clone, Debug, Default)]
pub struct TorchToggleHistory {
    toggles: Vec<u64>,
}

impl TorchToggleHistory {
    pub fn new() -> Self { Self { toggles: Vec::new() } }
    pub fn prune(&mut self, game_time: u64) {
        self.toggles.retain(|&t| game_time.saturating_sub(t) <= 60);
    }
    /// Record a toggle at `game_time`; returns true when the torch burned out.
    pub fn toggle(&mut self, game_time: u64) -> bool {
        self.prune(game_time);
        self.toggles.push(game_time);
        self.toggles.len() >= 8
    }
    pub fn count(&self) -> usize { self.toggles.len() }
}

/// Exact `ComparatorBlock.calculateOutputSignal` (compare / subtract).
pub fn comparator_output_signal<W: AnalogBlockEntityView + ?Sized>(
    world: &W,
    pos: BlockPos,
    state: BlockState,
) -> i32 {
    use crate::behavior::redstone_eval::analog::analog_output_signal;
    let facing = prop_facing(state);
    let back_pos = add(pos, facing);
    let back_state = BlockState(world.get_state(back_pos));
    let mut input = i32::from(diode_input_signal(world, pos, state));
    if crate::behavior::redstone_eval::analog::has_analog_output_signal(back_state) {
        input = analog_output_signal(world, back_pos, facing.opposite());
    } else if input < 15 && back_state.meta().redstone_conductor {
        let beyond = add(back_pos, facing);
        let beyond_state = BlockState(world.get_state(beyond));
        let block_analog = if crate::behavior::redstone_eval::analog::has_analog_output_signal(beyond_state) {
            Some(analog_output_signal(world, beyond, facing.opposite()))
        } else { None };
        let frame_analog = world.item_frame_analog_output(beyond);
        match (block_analog, frame_analog) {
            (Some(a), Some(b)) => input = a.max(i32::from(b)),
            (Some(a), None) => input = a,
            (None, Some(b)) => input = i32::from(b),
            (None, None) => {}
        }
    }
    if input == 0 { return 0; }
    let side = i32::from(diode_alternate_signal(world, pos, state));
    if side > input { return 0; }
    if matches!(state.get(Prop::Mode), Some(Value::Subtract)) {
        input - side
    } else {
        input
    }
}

fn comparator_should_turn_on<W: AnalogBlockEntityView + ?Sized>(
    world: &W,
    pos: BlockPos,
    state: BlockState,
) -> bool {
    let input = i32::from(diode_input_signal(world, pos, state));
    if input == 0 { return false; }
    let side = i32::from(diode_alternate_signal(world, pos, state));
    input > side || (input == side && !matches!(state.get(Prop::Mode), Some(Value::Subtract)))
}

/// Evaluate the vanilla `tick()` of the redstone component at `pos`.
/// `payload` is host-defined per component (for torches: bit 31 marks a 160-tick
/// burnout restart; low 16 bits carry recent-toggle count).
pub fn scheduled_tick<W: AnalogBlockEntityView + ?Sized>(
    world: &W,
    pos: BlockPos,
    payload: u32,
) -> TickOutcome {
    use BlockKind::*;
    let mut out = TickOutcome::default();
    let state = BlockState(world.get_state(pos));
    let kind = state.kind();
    match kind {
        Repeater => {
            if diode_alternate_signal(world, pos, state) > 0 { return out; }
            let delay = (prop_u8(state, Prop::Delay).clamp(1, 4) as u32) * 2;
            let on = prop_bool(state, Prop::Powered);
            let should_turn_on = diode_input_signal(world, pos, state) > 0;
            if on && !should_turn_on {
                out.update(pos, state.with_powered(false));
            } else if !on {
                out.update(pos, state.with_powered(true));
                if !should_turn_on { out.schedule(pos, delay); }
            }
        }
        Comparator => {
            let output = comparator_output_signal(world, pos, state);
            let old = world.comparator_output_signal(pos);
            let source_on = comparator_should_turn_on(world, pos, state);
            let is_on = prop_bool(state, Prop::Powered);
            out.comparator_output = Some(output);
            if output != old || is_on != source_on {
                if is_on && !source_on { out.update(pos, state.with_powered(false)); }
                else if !is_on && source_on { out.update(pos, state.with_powered(true)); }
            }
        }
        Observer => {
            if prop_bool(state, Prop::Powered) {
                out.update(pos, state.with_powered(false));
            } else {
                out.update(pos, state.with_powered(true));
                out.schedule(pos, 2);
            }
        }
        RedstoneTorch | RedstoneWallTorch => {
            let neighbor = torch_neighbor_signal(world, pos, state);
            let lit = prop_bool(state, Prop::Lit);
            let burned_out = (payload & 0x8000_0000) != 0;
            if burned_out {
                // RESTART_DELAY = 160 finished: retry lighting if no input
                if !neighbor { out.update(pos, state.with_lit(true)); }
            } else if lit {
                if neighbor {
                    out.update(pos, state.with_lit(false));
                    if (payload & 0xFFFF) >= 7 {
                        out.schedule_with_payload(pos, 160, 0x8000_0000);
                    }
                }
            } else if !neighbor && (payload & 0xFFFF) < 8 {
                out.update(pos, state.with_lit(true));
            }
        }
        k if crate::is_button_kind!(k) => {
            if prop_bool(state, Prop::Powered) {
                out.update(pos, state.with_powered(false));
            }
        }
        k if is_wooden_or_stone_plate(k) => {
            if prop_bool(state, Prop::Powered) {
                let signal = world.pressure_plate_signal(pos);
                if signal == 0 {
                    out.update(pos, state.with_powered(false));
                } else {
                    out.schedule(pos, 20);
                }
            }
        }
        k if is_weighted_plate(k) => {
            let signal = world.pressure_plate_signal(pos);
            if prop_u8(state, Prop::Power) != signal {
                out.update(pos, state.with(Prop::Power, crate::generated::int_to_value(signal)));
            }
            if signal > 0 { out.schedule(pos, 10); }
        }
        RedstoneLamp => {
            if prop_bool(state, Prop::Lit) && !has_neighbor_signal(world, pos) {
                out.update(pos, state.with_lit(false));
            }
        }
        CopperBulb => {
            let signal = has_neighbor_signal(world, pos);
            let powered = prop_bool(state, Prop::Powered);
            if signal != powered {
                let mut next = state.with_powered(signal);
                if !powered { next = next.with_lit(!prop_bool(state, Prop::Lit)); }
                out.update(pos, next);
            }
        }
        k if is_door(k) => {
            let signal = door_neighbor_signal(world, pos, state);
            if signal != prop_bool(state, Prop::Powered) {
                out.update(pos, state.with_powered(signal).with_open(signal));
            }
        }
        k if crate::behavior::redstone_eval::signal::is_trapdoor(k) || is_fence_gate(k) => {
            let signal = has_neighbor_signal(world, pos);
            if signal != prop_bool(state, Prop::Powered) {
                out.update(pos, state.with_powered(signal).with_open(signal));
            }
        }
        Bell | NoteBlock => {
            let signal = has_neighbor_signal(world, pos);
            if signal != prop_bool(state, Prop::Powered) {
                out.update(pos, state.with_powered(signal));
            }
            if kind == NoteBlock && signal { out.dispense = false; } // note play handled by host
        }
        CommandBlock | RepeatingCommandBlock | ChainCommandBlock => {
            out.execute_command = true;
        }
        Dispenser | Dropper | Crafter => {
            out.dispense = true;
            let mut next = state.with(Prop::Triggered, Value::False);
            if kind == Crafter {
                next = next.with(Prop::Crafting, Value::False);
            }
            out.update(pos, next);
        }
        SculkSensor | CalibratedSculkSensor => {
            match state.get(Prop::SculkSensorPhase) {
                Some(Value::Active) => {
                    out.update(
                        pos,
                        state.with(Prop::SculkSensorPhase, Value::Cooldown)
                            .with(Prop::Power, crate::generated::int_to_value(0)),
                    );
                    out.schedule(pos, 10);
                }
                Some(Value::Cooldown) => {
                    out.update(pos, state.with(Prop::SculkSensorPhase, Value::Inactive));
                }
                _ => {}
            }
        }
        Target => {
            if prop_u8(state, Prop::Power) != 0 {
                out.update(pos, state.with_power(0));
            }
        }
        Lectern => {
            if prop_bool(state, Prop::Powered) {
                out.update(pos, state.with_powered(false));
            }
        }
        DetectorRail => {
            let pressed = world.detector_rail_has_minecart(pos);
            if pressed != prop_bool(state, Prop::Powered) {
                out.update(pos, state.with_powered(pressed));
            }
            if pressed { out.schedule(pos, 20); }
        }
        TripwireHook => {
            let powered = world.tripwire_hook_powered(pos);
            if powered != prop_bool(state, Prop::Powered) {
                out.update(pos, state.with_powered(powered));
            }
            if powered { out.schedule(pos, 10); }
        }
        LightningRod => {
            if prop_bool(state, Prop::Powered) {
                out.update(pos, state.with_powered(false));
            }
        }
        Composter => {
            if prop_u8(state, Prop::Level) == 7 {
                out.update(pos, state.with(Prop::Level, crate::generated::int_to_value(8)));
            }
        }
        Piston | StickyPiston => {
            let direction = prop_facing(state);
            let extended = prop_u8(state, Prop::Extended) != 0;
            let powered = piston_neighbor_signal(world, pos, direction);
            let action = if powered && !extended {
                PistonAction::Extend
            } else if !powered && extended {
                PistonAction::Contract
            } else {
                return out;
            };
            let plan = resolve_piston(world, pos, direction, powered);
            if powered && plan.is_none() { return out; }
            out.piston_action = Some(action);
            out.piston_plan = plan;
            out.schedule(pos, 1);
        }
        _ => {}
    }
    out
}

/// `RedstoneTorchBlock.hasNeighborSignal` / `RedstoneWallTorchBlock.hasNeighborSignal`.
pub fn torch_neighbor_signal<W: AnalogBlockEntityView + ?Sized>(
    world: &W,
    pos: BlockPos,
    state: BlockState,
) -> bool {
    if state.kind() == BlockKind::RedstoneWallTorch {
        let wall = prop_facing(state).opposite();
        has_neighbor_signal(world, add(pos, wall))
    } else {
        has_neighbor_signal(world, add(pos, Facing::Down))
    }
}

fn door_neighbor_signal<W: AnalogBlockEntityView + ?Sized>(
    world: &W,
    pos: BlockPos,
    state: BlockState,
) -> bool {
    let companion = match state.get(Prop::Half) {
        Some(Value::Lower) => add(pos, Facing::Up),
        Some(Value::Upper) => add(pos, Facing::Down),
        _ => pos,
    };
    has_neighbor_signal(world, pos) || has_neighbor_signal(world, companion)
}

#[inline]
fn is_fence_gate(kind: BlockKind) -> bool {
    use BlockKind::*;
    matches!(
        kind,
        OakFenceGate | SpruceFenceGate | BirchFenceGate | JungleFenceGate | AcaciaFenceGate
            | CherryFenceGate | DarkOakFenceGate | PaleOakFenceGate | MangroveFenceGate
            | PoplarFenceGate | BambooFenceGate | CrimsonFenceGate | WarpedFenceGate
    )
}

/// Neighbor-change dispatch with diamond debounce.
///
/// Call with a fresh `pending` set each propagation wave. Returns the exact
/// scheduled ticks / state transitions triggered by `pos` changing state.
pub fn neighbor_update<W: AnalogBlockEntityView + ?Sized>(
    world: &W,
    pos: BlockPos,
    pending: &mut BTreeSet<BlockPos>,
) -> TickOutcome {
    use BlockKind::*;
    let mut out = TickOutcome::default();
    if !pending.insert(pos) { return out; }
    let state = BlockState(world.get_state(pos));
    let kind = state.kind();
    match kind {
        // Scheduled-tick components: only enqueue when a state change is pending,
        // preventing duplicate ticks from diamond-shaped wire networks.
        Repeater => {
            if diode_alternate_signal(world, pos, state) == 0
                && prop_bool(state, Prop::Powered) != (diode_input_signal(world, pos, state) > 0)
            {
                out.schedule(pos, (prop_u8(state, Prop::Delay).clamp(1, 4) as u32) * 2);
            }
        }
        Comparator => {
            let output = comparator_output_signal(world, pos, state);
            let old = world.comparator_output_signal(pos);
            if output != old || prop_bool(state, Prop::Powered) != comparator_should_turn_on(world, pos, state) {
                out.schedule(pos, 2);
            }
        }
        Observer => {
            // updateShape on the facing side triggers a 2-tick pulse.
            let front = prop_facing(state);
            if world.get_state(add(pos, front)) != 0 {
                out.schedule(pos, 2);
            }
        }
        RedstoneTorch | RedstoneWallTorch => {
            let lit = prop_bool(state, Prop::Lit);
            if lit == torch_neighbor_signal(world, pos, state) {
                out.schedule(pos, 2);
            }
        }
        RedstoneLamp => {
            let lit = prop_bool(state, Prop::Lit);
            if lit != has_neighbor_signal(world, pos) {
                if lit { out.schedule(pos, 4); }
                else { out.update(pos, state.with_lit(true)); }
            }
        }
        Piston | StickyPiston => {
            let direction = prop_facing(state);
            let extended = prop_u8(state, Prop::Extended) != 0;
            let powered = piston_neighbor_signal(world, pos, direction);
            if powered && !extended {
                if let Some(plan) = resolve_piston(world, pos, direction, true) {
                    out.piston_action = Some(PistonAction::Extend);
                    out.piston_plan = Some(plan);
                    out.schedule(pos, 1);
                }
            } else if !powered && extended {
                out.piston_action = Some(PistonAction::Contract);
                out.piston_plan = resolve_piston(world, pos, direction, false);
                out.schedule(pos, 1);
            }
        }
        Dispenser | Dropper | Crafter => {
            let should_trigger = has_neighbor_signal(world, pos)
                || (kind == Dispenser && has_neighbor_signal(world, add(pos, Facing::Up)));
            let triggered = matches!(state.get(Prop::Triggered), Some(Value::True));
            if should_trigger && !triggered {
                out.schedule(pos, 4);
                out.update(pos, state.with(Prop::Triggered, Value::True));
            } else if !should_trigger && triggered {
                let mut next = state.with(Prop::Triggered, Value::False);
                if kind == Crafter { next = next.with(Prop::Crafting, Value::False); }
                out.update(pos, next);
            }
        }
        CommandBlock | RepeatingCommandBlock | ChainCommandBlock => {
            if has_neighbor_signal(world, pos) { out.schedule(pos, 1); }
        }
        CopperBulb => {
            let signal = has_neighbor_signal(world, pos);
            let powered = prop_bool(state, Prop::Powered);
            if signal != powered {
                let mut next = state.with_powered(signal);
                if !powered { next = next.with_lit(!prop_bool(state, Prop::Lit)); }
                out.update(pos, next);
            }
        }
        k if is_door(k) => {
            let signal = door_neighbor_signal(world, pos, state);
            if signal != prop_bool(state, Prop::Powered) {
                out.update(pos, state.with_powered(signal).with_open(signal));
            }
        }
        k if crate::behavior::redstone_eval::signal::is_trapdoor(k) || is_fence_gate(k) => {
            let signal = has_neighbor_signal(world, pos);
            if signal != prop_bool(state, Prop::Powered) {
                out.update(pos, state.with_powered(signal).with_open(signal));
            }
        }
        Bell | NoteBlock => {
            let signal = has_neighbor_signal(world, pos);
            if signal != prop_bool(state, Prop::Powered) {
                out.update(pos, state.with_powered(signal));
            }
        }
        RedstoneWire => {
            let update = crate::behavior::redstone_eval::wire::update_power_strength(world, pos);
            if update.changed || update.state != state {
                out.update(pos, update.state);
            }
        }
        _ => {}
    }
    out
}

/// Applies a [`TickOutcome`] to a mutable world.
pub fn apply_outcome<W: BlockWorldView>(world: &mut W, outcome: &TickOutcome) {
    for u in &outcome.updates {
        world.set_state(u.pos, u.state.to_id(), u.flags);
    }
    for t in &outcome.ticks {
        world.schedule_tick(t.pos, t.delay);
    }
}

/// Host-facing hook: attach to a chunk/world update dispatcher to apply
/// [`neighbor_update`] with per-wave diamond debounce.
///
/// The [`BlockUpdateHook`] impl wraps the world in [`NoEntitySignal`] because
/// the trait fixes `W: BlockWorldView`; hosts that track block entities should
/// call [`Self::step_neighbor`] with their [`AnalogBlockEntityView`] world.
#[derive(Debug, Default)]
pub struct RedstoneEvaluator {
    pub pending: std::cell::RefCell<BTreeSet<BlockPos>>,
}

impl RedstoneEvaluator {
    pub fn new() -> Self {
        Self { pending: std::cell::RefCell::new(BTreeSet::new()) }
    }
    /// Clear the pending set at the start of a new propagation wave.
    pub fn begin_wave(&self) {
        self.pending.borrow_mut().clear();
    }
    /// Stateful variant: evaluate and apply a single neighbor update.
    pub fn step_neighbor<W: AnalogBlockEntityView>(
        &self,
        world: &mut W,
        pos: BlockPos,
    ) -> TickOutcome {
        let outcome = {
            let mut pending = self.pending.borrow_mut();
            neighbor_update(world, pos, &mut pending)
        };
        apply_outcome(world, &outcome);
        if !outcome.ticks.is_empty() { self.pending.borrow_mut().remove(&pos); }
        outcome
    }
}

impl BlockUpdateHook for RedstoneEvaluator {
    fn on_neighbor_update<W: BlockWorldView>(
        &self,
        world: &mut W,
        pos: BlockPos,
        _from: Facing,
        _new_neighbor: BlockState,
        _flags: UpdateFlags,
    ) {
        let probe = NoEntitySignal { world: &*world };
        let outcome = {
            let mut pending = self.pending.borrow_mut();
            neighbor_update(&probe, pos, &mut pending)
        };
        apply_outcome(world, &outcome);
        if !outcome.ticks.is_empty() { self.pending.borrow_mut().remove(&pos); }
    }
}

/// Local adapter implementing [`ScheduledTick`] for hosts that register
/// per-block redstone tick handlers (the crate's `behavior::ticking` already
/// owns the blanket `ScheduledTick` impl for `BlockState`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct RedstoneTickDispatcher;

impl ScheduledTick for RedstoneTickDispatcher {
    fn scheduled_tick<W: BlockWorldView>(&self, world: &mut W, pos: BlockPos, payload: u32) {
        let outcome = scheduled_tick(&NoEntitySignal { world: &*world }, pos, payload);
        apply_outcome(world, &outcome);
    }
}
