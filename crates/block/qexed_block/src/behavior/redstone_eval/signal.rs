//! Java Edition `BlockState.getSignal` / `getDirectSignal` / `ownSignal` /
//! `SignalGetter.getBestNeighborSignal` and `RedstoneWireBlock.shouldConnectTo`.
//!
//! Direction convention matches vanilla bytecode and the technical Wiki:
//! `get_signal(world, pos, side)` is the signal emitted *toward* `side` from the
//! block at `pos`, and `get_best_neighbor_signal(world, pos)` queries
//! `get_signal_from(world, pos + dir.offset(), dir)` for all six `dir`.

use crate::behavior::redstone_eval::{
    BlockPos, MAX_SIGNAL, add, analog::AnalogBlockEntityView, connected_direction, prop_bool,
    prop_facing, prop_u8,
};
use crate::generated::{BlockKind, BlockState, Facing, Prop, Value};
use crate::traits::BlockWorldView;

/// Read-only world adapter carrying vanilla `RedstoneWireBlock.shouldSignal`.
///
/// When `should_signal == false` (`RedstoneWireBlock.getBlockSignal`), every
/// redstone wire reports `getSignal = getDirectSignal = isSignalSource = 0`,
/// breaking the `side <-> up` self-feedback loop while still reading wire `POWER`
/// through [`wire_own_signal`](crate::behavior::redstone_eval::wire_own_signal).
pub struct SignalView<'a, W: ?Sized> {
    pub world: &'a W,
    pub should_signal: bool,
}

impl<'a, W: ?Sized> SignalView<'a, W> {
    pub fn new(world: &'a W) -> Self { Self { world, should_signal: true } }
    pub fn suppressed(world: &'a W) -> Self { Self { world, should_signal: false } }
    pub fn with_signal(world: &'a W, should_signal: bool) -> Self { Self { world, should_signal } }
}

impl<W: BlockWorldView + ?Sized> BlockWorldView for SignalView<'_, W> {
    #[inline]
    fn get_state(&self, pos: BlockPos) -> u32 { self.world.get_state(pos) }
    #[inline]
    fn set_state(&mut self, _pos: BlockPos, _state: u32, _flags: crate::traits::UpdateFlags) -> bool { false }
    #[inline]
    fn schedule_tick(&mut self, _pos: BlockPos, _delay: u32) {}
}

/// Exact generated `BlockState.isSignalSource()` set (49 `BlockKind` variants).
#[inline]
pub fn is_signal_source(state: BlockState) -> bool {
    crate::is_signal_source_kind!(state.kind())
}

/// Same 49-kind predicate taking a [`BlockKind`] directly.
#[inline]
pub fn is_generated_signal_source(kind: BlockKind) -> bool {
    crate::is_signal_source_kind!(kind)
}

/// Bytecode `isSignalSource`: generated 49 plus `LightningRodBlock.isSignalSource`
/// (which the static generator's class-mapping heuristic skipped).
#[inline]
pub(crate) fn is_vanilla_signal_source(state: BlockState) -> bool {
    is_signal_source(state) || state.kind() == BlockKind::LightningRod
}

/// `BlockBehaviour.ownSignal(state, getter, pos)` (default implementation of
/// `Block.getSignal`; overridden by 18 concrete Java classes).
pub fn own_signal<W: AnalogBlockEntityView + ?Sized>(world: &W, pos: BlockPos) -> u8 {
    use BlockKind::*;
    let state = BlockState(world.get_state(pos));
    match state.kind() {
        RedstoneBlock => 15,
        RedstoneTorch | RedstoneWallTorch => {
            if prop_bool(state, Prop::Lit) { 15 } else { 0 }
        }
        RedstoneWire => prop_u8(state, Prop::Power),
        Repeater => if prop_bool(state, Prop::Powered) { 15 } else { 0 },
        Comparator => {
            if prop_bool(state, Prop::Powered) {
                world.comparator_output_signal(pos).clamp(0, i32::from(MAX_SIGNAL)) as u8
            } else { 0 }
        }
        Observer | Lever | TrappedChest | DetectorRail | TripwireHook | Lectern
        | LightningRod => if prop_bool(state, Prop::Powered) { 15 } else { 0 },
        DaylightDetector | SculkSensor | CalibratedSculkSensor | Target => {
            prop_u8(state, Prop::Power)
        }
        Jukebox => if world.jukebox_playing(pos) { 15 } else { 0 },
        TestBlock => {
            if matches!(state.get(Prop::Mode), Some(Value::Start)) && world.test_block_powered(pos) {
                15
            } else { 0 }
        }
        k if crate::is_button_kind!(k) || is_wooden_or_stone_plate(k) => {
            if prop_bool(state, Prop::Powered) { 15 } else { 0 }
        }
        k if is_weighted_plate(k) => prop_u8(state, Prop::Power),
        _ => 0,
    }
}

/// Vanilla `Block.getSignal(state, getter, pos, direction)` (weak signal).
pub fn get_signal<W: AnalogBlockEntityView + ?Sized>(
    world: &W,
    pos: BlockPos,
    side: Facing,
) -> u8 {
    use BlockKind::*;
    let state = BlockState(world.get_state(pos));
    match state.kind() {
        // Directional overrides
        RedstoneTorch => {
            if side == Facing::Up { 0 } else { own_signal(world, pos) }
        }
        RedstoneWallTorch => {
            if side == prop_facing(state) { 0 } else { own_signal(world, pos) }
        }
        RedstoneWire => {
            // RedstoneWireBlock.getSignal
            let view = SignalView::with_signal(world, world.should_redstone_wire_signal());
            if !view.should_signal || side == Facing::Down { return 0; }
            let power = prop_u8(state, Prop::Power);
            if power == 0 { return 0; }
            if side == Facing::Up { return power; }
            // PROPERTY_BY_DIRECTION.get(side.getOpposite())
            let opposite = side.opposite();
            let side_value = crate::behavior::redstone_eval::wire::wire_connection_state(
                &view, state, pos,
            )
            .get(crate::behavior::redstone_eval::wire::wire_prop(opposite))
            .and_then(crate::generated::WireSide::from_value)
            .unwrap_or(crate::generated::WireSide::None);
            if side_value != crate::generated::WireSide::None { power } else { 0 }
        }
        Repeater | Comparator | Observer => {
            if side == prop_facing(state) { own_signal(world, pos) } else { 0 }
        }
        CalibratedSculkSensor => {
            if side == prop_facing(state) { 0 } else { own_signal(world, pos) }
        }
        // BlockBehaviour default -> ownSignal
        _ => own_signal(world, pos),
    }
}

/// Vanilla `Block.getDirectSignal(state, getter, pos, direction)` (strong signal).
pub fn get_direct_signal<W: AnalogBlockEntityView + ?Sized>(
    world: &W,
    pos: BlockPos,
    side: Facing,
) -> u8 {
    use BlockKind::*;
    let state = BlockState(world.get_state(pos));
    match state.kind() {
        // RedstoneWireBlock.getDirectSignal == shouldSignal ? state.getSignal : 0
        RedstoneWire => {
            if world.should_redstone_wire_signal() { get_signal(world, pos, side) } else { 0 }
        }
        // DiodeBlock / ObserverBlock: getDirectSignal == getSignal
        Repeater | Comparator | Observer => get_signal(world, pos, side),
        // RedstoneTorchBlock (inherited by RedstoneWallTorchBlock): only DOWN
        RedstoneTorch | RedstoneWallTorch => {
            if side == Facing::Down { get_signal(world, pos, side) } else { 0 }
        }
        // ButtonBlock / LeverBlock: attached/connected direction
        Lever => {
            if prop_bool(state, Prop::Powered) && connected_direction(state) == side { 15 } else { 0 }
        }
        k if crate::is_button_kind!(k) => {
            if prop_bool(state, Prop::Powered) && connected_direction(state) == side { 15 } else { 0 }
        }
        // UP-only sources
        k if is_wooden_or_stone_plate(k) || is_weighted_plate(k)
            || matches!(state.kind(), DetectorRail | TrappedChest | Lectern | SculkSensor | CalibratedSculkSensor) =>
        {
            if side == Facing::Up { get_signal(world, pos, side) } else { 0 }
        }
        // Facing-only sources
        TripwireHook | LightningRod
            if prop_bool(state, Prop::Powered) && prop_facing(state) == side => 15,
        _ => 0,
    }
}

/// `SignalGetter.getDirectSignalTo(pos)`: maximum strong signal from the six
/// neighbours' direct-signal outputs toward `pos`.
pub fn get_direct_signal_to<W: AnalogBlockEntityView + ?Sized>(world: &W, pos: BlockPos) -> u8 {
    let mut best = 0;
    for &dir in Facing::ALL {
        let s = get_direct_signal(world, add(pos, dir), dir);
        best = best.max(s);
        if best >= MAX_SIGNAL { return MAX_SIGNAL; }
    }
    best
}

/// `SignalGetter.getSignal(pos, direction)`: weak signal plus strong power
/// re-emitted by a redstone conductor.
pub fn get_signal_from<W: AnalogBlockEntityView + ?Sized>(
    world: &W,
    pos: BlockPos,
    side: Facing,
) -> u8 {
    let state = BlockState(world.get_state(pos));
    let signal = get_signal(world, pos, side);
    if state.meta().redstone_conductor {
        signal.max(get_direct_signal_to(world, pos))
    } else {
        signal
    }
}

/// `SignalGetter.getBestNeighborSignal(pos)` (`Level.getBestNeighborSignal`).
pub fn get_best_neighbor_signal<W: AnalogBlockEntityView + ?Sized>(
    world: &W,
    pos: BlockPos,
) -> u8 {
    let mut best = 0;
    for &dir in Facing::ALL {
        let signal = get_signal_from(world, add(pos, dir), dir);
        if signal >= MAX_SIGNAL { return MAX_SIGNAL; }
        best = best.max(signal);
    }
    best
}

/// `SignalGetter.hasNeighborSignal(pos)`.
pub fn has_neighbor_signal<W: AnalogBlockEntityView + ?Sized>(world: &W, pos: BlockPos) -> bool {
    get_best_neighbor_signal(world, pos) > 0
}

/// `SignalGetter.getControlInputSignal(pos, direction, onlyDiodes)`.
pub fn get_control_input_signal<W: AnalogBlockEntityView + ?Sized>(
    world: &W,
    pos: BlockPos,
    side: Facing,
    only_diodes: bool,
) -> u8 {
    use BlockKind::*;
    let state = BlockState(world.get_state(pos));
    if only_diodes {
        return if matches!(state.kind(), Repeater | Comparator) {
            get_direct_signal(world, pos, side)
        } else { 0 };
    }
    match state.kind() {
        RedstoneBlock => 15,
        RedstoneWire => prop_u8(state, Prop::Power),
        _ if is_vanilla_signal_source(state) => get_direct_signal(world, pos, side),
        _ => 0,
    }
}

/// `DiodeBlock.getInputSignal(level, pos, state)` (back input).
pub fn diode_input_signal<W: AnalogBlockEntityView + ?Sized>(
    world: &W,
    pos: BlockPos,
    state: BlockState,
) -> u8 {
    let facing = prop_facing(state);
    let target = add(pos, facing);
    let input = get_signal_from(world, target, facing);
    if input >= 15 { return input; }
    let ts = BlockState(world.get_state(target));
    input.max(if ts.kind() == BlockKind::RedstoneWire {
        prop_u8(ts, Prop::Power)
    } else { 0 })
}

/// `DiodeBlock.getAlternateSignal(level, pos, state)` (side inputs).
pub fn diode_alternate_signal<W: AnalogBlockEntityView + ?Sized>(
    world: &W,
    pos: BlockPos,
    state: BlockState,
) -> u8 {
    let facing = prop_facing(state);
    let only_diodes = state.kind() == BlockKind::Repeater; // RepeaterBlock.sideInputDiodesOnly
    get_control_input_signal(world, add(pos, facing.clockwise()), facing.clockwise(), only_diodes)
        .max(get_control_input_signal(
            world,
            add(pos, facing.counter_clockwise()),
            facing.counter_clockwise(),
            only_diodes,
        ))
}

/// `BlockBehaviour.shouldRedstoneWireConnectTo(state, getter, pos, direction)`.
/// `BlockState.isSignalSource() && direction != null`, plus three overrides:
/// `RedstoneWireBlock` (always true), `RepeaterBlock` (front/back only),
/// `ObserverBlock` (front only).
pub fn should_redstone_wire_connect_to<W: BlockWorldView + ?Sized>(
    world: &W,
    pos: BlockPos,
    side: Option<Facing>,
) -> bool {
    use BlockKind::*;
    let state = BlockState(world.get_state(pos));
    match state.kind() {
        RedstoneWire => true,
        Repeater => side.is_some_and(|s| {
            let f = prop_facing(state);
            s == f || s == f.opposite()
        }),
        Observer => side == Some(prop_facing(state)),
        _ => side.is_some() && is_vanilla_signal_source(state),
    }
}

/// `RedstoneWireBlock.getBlockSignal`: strong/weak input excluding all wires.
pub fn wire_block_signal<W: AnalogBlockEntityView + ?Sized>(world: &W, pos: BlockPos) -> u8 {
    let view = SignalView::suppressed(world);
    get_best_neighbor_signal(&view, pos)
}

#[inline]
pub(crate) const fn is_wooden_or_stone_plate(kind: BlockKind) -> bool {
    use BlockKind::*;
    matches!(
        kind,
        StonePressurePlate
            | OakPressurePlate | SprucePressurePlate | BirchPressurePlate
            | JunglePressurePlate | AcaciaPressurePlate | CherryPressurePlate
            | DarkOakPressurePlate | PaleOakPressurePlate | MangrovePressurePlate
            | PoplarPressurePlate | BambooPressurePlate | CrimsonPressurePlate
            | WarpedPressurePlate | PolishedBlackstonePressurePlate
    )
}

#[inline]
pub(crate) const fn is_weighted_plate(kind: BlockKind) -> bool {
    matches!(kind, BlockKind::LightWeightedPressurePlate | BlockKind::HeavyWeightedPressurePlate)
}

#[inline]
pub(crate) const fn is_trapdoor(kind: BlockKind) -> bool {
    use BlockKind::*;
    matches!(
        kind,
        OakTrapdoor | SpruceTrapdoor | BirchTrapdoor | JungleTrapdoor | AcaciaTrapdoor
            | CherryTrapdoor | DarkOakTrapdoor | PaleOakTrapdoor | MangroveTrapdoor
            | PoplarTrapdoor | BambooTrapdoor | IronTrapdoor | CrimsonTrapdoor
            | WarpedTrapdoor | CopperTrapdoor | ExposedCopperTrapdoor
            | WeatheredCopperTrapdoor | OxidizedCopperTrapdoor | WaxedCopperTrapdoor
            | WaxedExposedCopperTrapdoor | WaxedWeatheredCopperTrapdoor
            | WaxedOxidizedCopperTrapdoor
    )
}

#[inline]
pub(crate) const fn is_candle_cake(kind: BlockKind) -> bool {
    use BlockKind::*;
    matches!(
        kind,
        CandleCake | WhiteCandleCake | OrangeCandleCake | MagentaCandleCake
            | LightBlueCandleCake | YellowCandleCake | LimeCandleCake | PinkCandleCake
            | GrayCandleCake | LightGrayCandleCake | CyanCandleCake | PurpleCandleCake
            | BlueCandleCake | BrownCandleCake | GreenCandleCake | RedCandleCake
            | BlackCandleCake
    )
}
