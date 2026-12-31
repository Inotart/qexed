//! Regression tests for vanilla 26.4.1 (protocol 779) redstone signal evaluation,
//! analog output, wire power convergence, piston resolution and scheduled ticks.

use std::collections::{BTreeSet, HashMap};

use qexed_block::behavior::redstone_eval::{
    REDSTONE_ROLES, RedstoneEvaluator, RedstoneRole, RedstoneTickDispatcher, SignalView,
    TickOutcome, analog_output_signal, button_release_delay, classify_kind,
    comparator_output_signal, container_fill_signal, converge_wire_power, diode_alternate_signal,
    get_best_neighbor_signal, get_direct_signal, get_signal,
    get_signal_from, has_analog_output_signal, is_generated_signal_source,
    is_pushable, is_signal_source, lectern_page_signal, neighbor_update, plate_release_delay,
    resolve_piston, role_counts, scheduled_tick, should_redstone_wire_connect_to,
    update_power_strength, wire_block_signal, wire_connection_state, wire_incoming_signal,
};
use qexed_block::{
    AnalogBlockEntityView, BlockKind, BlockState, BlockWorldView, Facing, Prop, ScheduledTick,
    UpdateFlags, Value, WireSide,
};

type Pos = (i32, i32, i32);

#[derive(Default, Debug)]
struct TestWorld {
    states: HashMap<Pos, u32>,
    ticks: Vec<(Pos, u32)>,
    containers: HashMap<Pos, Vec<(u8, u8)>>,
    comparator_outputs: HashMap<Pos, i32>,
    command_success: HashMap<Pos, i32>,
    jukebox_output: HashMap<Pos, u8>,
    lectern_pages: HashMap<Pos, (u16, u16)>,
    crafter_signals: HashMap<Pos, u8>,
    creaking_signals: HashMap<Pos, u8>,
    vibration_freq: HashMap<Pos, u8>,
    bookshelf_slots: HashMap<Pos, u8>,
    shelf_slots: HashMap<Pos, [bool; 3]>,
    plate_signals: HashMap<Pos, u8>,
    detector_minecarts: BTreeSet<Pos>,
}

impl TestWorld {
    fn new() -> Self { Self::default() }
    fn set(&mut self, pos: Pos, state: BlockState) {
        self.states.insert(pos, state.to_id());
    }
    fn get(&self, pos: Pos) -> BlockState {
        BlockState(*self.states.get(&pos).unwrap_or(&0))
    }
}

impl BlockWorldView for TestWorld {
    fn get_state(&self, pos: Pos) -> u32 { *self.states.get(&pos).unwrap_or(&0) }
    fn set_state(&mut self, pos: Pos, state: u32, _flags: UpdateFlags) -> bool {
        self.states.insert(pos, state);
        true
    }
    fn schedule_tick(&mut self, pos: Pos, delay: u32) { self.ticks.push((pos, delay)); }
}

impl AnalogBlockEntityView for TestWorld {
    fn container_slots(&self, pos: Pos) -> Option<Vec<(u8, u8)>> {
        self.containers.get(&pos).cloned()
    }
    fn comparator_output_signal(&self, pos: Pos) -> i32 {
        *self.comparator_outputs.get(&pos).unwrap_or(&0)
    }
    fn command_success_count(&self, pos: Pos) -> i32 {
        *self.command_success.get(&pos).unwrap_or(&0)
    }
    fn jukebox_playing(&self, pos: Pos) -> bool {
        self.jukebox_output.contains_key(&pos)
    }
    fn jukebox_comparator_output(&self, pos: Pos) -> u8 {
        *self.jukebox_output.get(&pos).unwrap_or(&0)
    }
    fn lectern_page(&self, pos: Pos) -> Option<(u16, u16)> {
        self.lectern_pages.get(&pos).copied()
    }
    fn crafter_signal(&self, pos: Pos) -> u8 {
        *self.crafter_signals.get(&pos).unwrap_or(&0)
    }
    fn creaking_heart_signal(&self, pos: Pos) -> u8 {
        *self.creaking_signals.get(&pos).unwrap_or(&0)
    }
    fn sculk_vibration_frequency(&self, pos: Pos) -> u8 {
        *self.vibration_freq.get(&pos).unwrap_or(&0)
    }
    fn chiseled_bookshelf_last_slot(&self, pos: Pos) -> Option<u8> {
        self.bookshelf_slots.get(&pos).copied()
    }
    fn shelf_slots(&self, pos: Pos) -> Option<[bool; 3]> {
        self.shelf_slots.get(&pos).copied()
    }
    fn pressure_plate_signal(&self, pos: Pos) -> u8 {
        *self.plate_signals.get(&pos).unwrap_or(&0)
    }
    fn detector_rail_has_minecart(&self, pos: Pos) -> bool {
        self.detector_minecarts.contains(&pos)
    }
}

fn block_state(name: &str) -> BlockState {
    let raw_name = name.strip_suffix(']').unwrap_or(name);
    let (kind, props) = raw_name.split_once('[').unwrap_or((raw_name, ""));
    let kind = match kind {
        "minecraft:air" => BlockKind::Air,
        "minecraft:stone" => BlockKind::Stone,
        "minecraft:glass" => BlockKind::Glass,
        "minecraft:hopper" => BlockKind::Hopper,
        "minecraft:redstone_block" => BlockKind::RedstoneBlock,
        "minecraft:redstone_wire" => BlockKind::RedstoneWire,
        "minecraft:repeater" => BlockKind::Repeater,
        "minecraft:comparator" => BlockKind::Comparator,
        "minecraft:observer" => BlockKind::Observer,
        "minecraft:lever" => BlockKind::Lever,
        "minecraft:stone_button" => BlockKind::StoneButton,
        "minecraft:oak_button" => BlockKind::OakButton,
        "minecraft:stone_pressure_plate" => BlockKind::StonePressurePlate,
        "minecraft:light_weighted_pressure_plate" => BlockKind::LightWeightedPressurePlate,
        "minecraft:redstone_torch" => BlockKind::RedstoneTorch,
        "minecraft:redstone_wall_torch" => BlockKind::RedstoneWallTorch,
        "minecraft:redstone_lamp" => BlockKind::RedstoneLamp,
        "minecraft:copper_bulb" => BlockKind::CopperBulb,
        "minecraft:dispenser" => BlockKind::Dispenser,
        "minecraft:dropper" => BlockKind::Dropper,
        "minecraft:crafter" => BlockKind::Crafter,
        "minecraft:command_block" => BlockKind::CommandBlock,
        "minecraft:sculk_sensor" => BlockKind::SculkSensor,
        "minecraft:target" => BlockKind::Target,
        "minecraft:piston" => BlockKind::Piston,
        "minecraft:sticky_piston" => BlockKind::StickyPiston,
        "minecraft:piston_head" => BlockKind::PistonHead,
        "minecraft:moving_piston" => BlockKind::MovingPiston,
        "minecraft:slime_block" => BlockKind::SlimeBlock,
        "minecraft:honey_block" => BlockKind::HoneyBlock,
        "minecraft:bedrock" => BlockKind::Bedrock,
        "minecraft:oak_door" => BlockKind::OakDoor,
        "minecraft:oak_trapdoor" => BlockKind::OakTrapdoor,
        "minecraft:oak_fence_gate" => BlockKind::OakFenceGate,
        "minecraft:bell" => BlockKind::Bell,
        "minecraft:note_block" => BlockKind::NoteBlock,
        "minecraft:lectern" => BlockKind::Lectern,
        "minecraft:detector_rail" => BlockKind::DetectorRail,
        "minecraft:tripwire_hook" => BlockKind::TripwireHook,
        "minecraft:lightning_rod" => BlockKind::LightningRod,
        "minecraft:composter" => BlockKind::Composter,
        "minecraft:cake" => BlockKind::Cake,
        "minecraft:white_candle_cake" => BlockKind::WhiteCandleCake,
        "minecraft:cauldron" => BlockKind::Cauldron,
        "minecraft:water_cauldron" => BlockKind::WaterCauldron,
        "minecraft:lava_cauldron" => BlockKind::LavaCauldron,
        "minecraft:beehive" => BlockKind::Beehive,
        "minecraft:chest" => BlockKind::Chest,
        "minecraft:trapped_chest" => BlockKind::TrappedChest,
        "minecraft:barrel" => BlockKind::Barrel,
        "minecraft:end_portal_frame" => BlockKind::EndPortalFrame,
        "minecraft:respawn_anchor" => BlockKind::RespawnAnchor,
        "minecraft:chiseled_bookshelf" => BlockKind::ChiseledBookshelf,
        "minecraft:oak_shelf" => BlockKind::OakShelf,
        "minecraft:copper_golem_statue" => BlockKind::CopperGolemStatue,
        "minecraft:creaking_heart" => BlockKind::CreakingHeart,
        "minecraft:jukebox" => BlockKind::Jukebox,
        other => panic!("unknown test block {other}"),
    };
    let mut s = BlockState(kind.first_state_id());
    for pair in props.split(',') {
        if pair.is_empty() { continue; }
        let (k, v) = pair.split_once('=').unwrap();
        let prop = match k {
            "power" => Prop::Power,
            "open" => Prop::Open,
            "powered" => Prop::Powered,
            "lit" => Prop::Lit,
            "locked" => Prop::Locked,
            "delay" => Prop::Delay,
            "mode" => Prop::Mode,
            "facing" => Prop::Facing,
            "face" => Prop::Face,
            "extended" => Prop::Extended,
            "triggered" => Prop::Triggered,
            "crafting" => Prop::Crafting,
            "phase" => Prop::SculkSensorPhase,
            "charges" => Prop::Charges,
            "level" => Prop::Level,
            "honey_level" => Prop::HoneyLevel,
            "bites" => Prop::Bites,
            "eye" => Prop::Eye,
            "has_book" => Prop::HasBook,
            "has_record" => Prop::HasRecord,
            "playlist_mode" => Prop::PlaylistMode,
            "in_wall" => Prop::InWall,
            "half" => Prop::Half,
            "hinge" => Prop::Hinge,
            "note" => Prop::Note,
            "instrument" => Prop::Instrument,
            "pose" => Prop::CopperGolemPose,
            "state" => Prop::CreakingHeartState,
            "creaking_heart_state" => Prop::CreakingHeartState,
            "natural" => Prop::Natural,
            "axis" => Prop::Axis,
            "waterlogged" => Prop::Waterlogged,
            "conditional" => Prop::Conditional,
            "north" => Prop::North,
            "east" => Prop::East,
            "south" => Prop::South,
            "west" => Prop::West,
            _ => panic!("unknown test prop {k}"),
        };
        let value = match v {
            "true" => Value::True,
            "false" => Value::False,
            "up" => Value::Up,
            "down" => Value::Down,
            "north" => Value::North,
            "south" => Value::South,
            "east" => Value::East,
            "west" => Value::West,
            "ceiling" => Value::Ceiling,
            "floor" => Value::Floor,
            "wall" => Value::Wall,
            "side" => Value::Side,
            "none" => Value::None,
            "subtract" => Value::Subtract,
            "compare" => Value::Compare,
            "cooldown" => Value::Cooldown,
            "inactive" => Value::Inactive,
            "lower" => Value::Lower,
            "bottom" => Value::Bottom,
            "left" => Value::Left,
            "standing" => Value::Standing,
            "sitting" => Value::Sitting,
            "running" => Value::Running,
            "star" => Value::Star,
            "uprooted" => Value::Uprooted,
            "awake" => Value::Awake,
            "active" => Value::Active,
            "dormant" => Value::Dormant,
            "y" => Value::Y,
            n => n.parse::<u8>().ok().map(qexed_block::int_to_value).unwrap_or_else(|| panic!("unknown prop value {n}")),
        };
        s = s.with(prop, value);
    }
    s
}

#[test]
fn all_1311_kinds_have_explicit_redstone_classification() {
    assert_eq!(REDSTONE_ROLES.len(), 1311);
    let mut total = 0;
    for (role, count) in role_counts() {
        assert_eq!(REDSTONE_ROLES.iter().filter(|&&r| r == role).count(), count);
        total += count;
    }
    assert_eq!(total, 1311);
    for id in 0..1311_u32 {
        let kind = BlockKind::from_state_id(qexed_block::generated::BLOCK_FIRST_STATE[id as usize]);
        assert_eq!(REDSTONE_ROLES[kind as usize], classify_kind(kind), "kind={kind:?} id={id}");
    }
    // Generated static signal source set must be classified as active components.
    let mut sources = 0;
    for id in 0..1311_u32 {
        let kind = BlockKind::from_state_id(qexed_block::generated::BLOCK_FIRST_STATE[id as usize]);
        if is_generated_signal_source(kind) {
            sources += 1;
            assert!(
                !matches!(REDSTONE_ROLES[kind as usize], RedstoneRole::PassiveConductor | RedstoneRole::InertNonConductor),
                "{kind:?} is a signal source but classified passive"
            );
            assert!(is_signal_source(BlockState(kind.first_state_id())));
        }
    }
    assert_eq!(sources, 49);
    // Every analog-output-capable block must have an active role.
    for id in 0..1311_u32 {
        let kind = BlockKind::from_state_id(qexed_block::generated::BLOCK_FIRST_STATE[id as usize]);
        if has_analog_output_signal(BlockState(kind.first_state_id())) {
            assert!(
                !matches!(REDSTONE_ROLES[kind as usize], RedstoneRole::PassiveConductor | RedstoneRole::InertNonConductor),
                "{kind:?} has analog output but classified passive"
            );
        }
    }
}

#[test]
fn strong_vs_weak_power_and_conductor_propagation() {
    let mut w = TestWorld::new();
    // repeater (FACING = input/back; output is FACING.getOpposite()) facing west
    // emits strong signal into the stone at (1,0,0); stone conducts strong power
    w.set((0, 0, 0), block_state("minecraft:repeater[facing=west,powered=true]"));
    w.set((1, 0, 0), block_state("minecraft:stone"));
    w.set((2, 0, 0), block_state("minecraft:redstone_wire[power=0]"));
    assert_eq!(get_signal(&w, (0, 0, 0), Facing::West), 15);
    assert_eq!(get_signal(&w, (0, 0, 0), Facing::East), 0);
    assert_eq!(get_direct_signal(&w, (0, 0, 0), Facing::West), 15);
    // Stone is a conductor: strong signal from the repeater propagates to its other faces
    assert_eq!(get_signal_from(&w, (1, 0, 0), Facing::East), 15);
    assert_eq!(get_signal_from(&w, (1, 0, 0), Facing::Up), 15);
    assert_eq!(get_best_neighbor_signal(&w, (2, 0, 0)), 15);
    // Glass is NOT a conductor: strong power does not pass through it
    w.set((1, 0, 0), block_state("minecraft:glass"));
    assert_eq!(get_signal_from(&w, (1, 0, 0), Facing::East), 0);
    assert_eq!(get_best_neighbor_signal(&w, (2, 0, 0)), 0);
    // Redstone block emits weak 15 in all directions but NO direct signal
    w.set((0, 0, 0), block_state("minecraft:redstone_block"));
    assert_eq!(get_signal(&w, (0, 0, 0), Facing::Up), 15);
    assert_eq!(get_direct_signal(&w, (0, 0, 0), Facing::Up), 0);
}

#[test]
fn torch_and_lever_signals_follow_bytecode_direction() {
    let mut w = TestWorld::new();
    w.set((0, 0, 0), block_state("minecraft:redstone_torch[lit=true]"));
    assert_eq!(get_signal(&w, (0, 0, 0), Facing::Up), 0);
    assert_eq!(get_signal(&w, (0, 0, 0), Facing::Down), 15);
    assert_eq!(get_direct_signal(&w, (0, 0, 0), Facing::Down), 15);
    assert_eq!(get_direct_signal(&w, (0, 0, 0), Facing::North), 0);
    w.set((0, 0, 0), block_state("minecraft:redstone_wall_torch[facing=north,lit=true]"));
    assert_eq!(get_signal(&w, (0, 0, 0), Facing::North), 0);
    assert_eq!(get_signal(&w, (0, 0, 0), Facing::South), 15);
    assert_eq!(get_direct_signal(&w, (0, 0, 0), Facing::Down), 15);

    // Vanilla FaceAttachedHorizontalDirectionalBlock.getConnectedDirection:
    // FLOOR -> UP, CEILING -> DOWN, WALL -> FACING
    w.set((0, 0, 0), block_state("minecraft:lever[face=floor,facing=north,powered=true]"));
    assert_eq!(get_direct_signal(&w, (0, 0, 0), Facing::Up), 15);
    assert_eq!(get_direct_signal(&w, (0, 0, 0), Facing::Down), 0);
    w.set((0, 0, 0), block_state("minecraft:lever[face=ceiling,facing=north,powered=true]"));
    assert_eq!(get_direct_signal(&w, (0, 0, 0), Facing::Down), 15);
    w.set((0, 0, 0), block_state("minecraft:lever[face=wall,facing=east,powered=true]"));
    assert_eq!(get_direct_signal(&w, (0, 0, 0), Facing::East), 15);
    assert_eq!(get_direct_signal(&w, (0, 0, 0), Facing::Up), 0);
    // ShouldConnectTo overrides
    assert!(should_redstone_wire_connect_to(&w, (0, 0, 0), Some(Facing::East)));
    assert!(should_redstone_wire_connect_to(&w, (0, 0, 0), Some(Facing::North)));
    w.set((0, 0, 0), block_state("minecraft:repeater[facing=east,powered=false]"));
    assert!(should_redstone_wire_connect_to(&w, (0, 0, 0), Some(Facing::East)));
    assert!(should_redstone_wire_connect_to(&w, (0, 0, 0), Some(Facing::West)));
    assert!(!should_redstone_wire_connect_to(&w, (0, 0, 0), Some(Facing::North)));
    w.set((0, 0, 0), block_state("minecraft:observer[facing=north,powered=false]"));
    assert!(should_redstone_wire_connect_to(&w, (0, 0, 0), Some(Facing::North)));
    assert!(!should_redstone_wire_connect_to(&w, (0, 0, 0), Some(Facing::South)));
}

#[test]
fn wire_decay_along_flat_line_and_power_suppression() {
    let mut w = TestWorld::new();
    w.set((0, 0, 0), block_state("minecraft:repeater[facing=west,powered=true]"));
    for x in 1..=16 {
        w.set((x, 0, 0), block_state("minecraft:redstone_wire[power=0]"));
    }
    let positions: Vec<Pos> = (1..=16).map(|x| (x, 0, 0)).collect();
    let passes = converge_wire_power(&mut w, &positions);
    assert!(passes <= positions.len());
    for (i, &pos) in positions.iter().enumerate() {
        let expected = 15 - i as u8;
        assert_eq!(w.get(pos).get(Prop::Power).unwrap().as_u8(), Some(expected), "at {pos:?}");
    }
    // getBlockSignal mutes wire emission: a wire adjacent to only wires has block signal 0
    assert_eq!(wire_block_signal(&w, (5, 0, 0)), 0);
    assert_eq!(wire_incoming_signal(&w, (5, 0, 0)), 11);
    let view = SignalView::suppressed(&w);
    assert_eq!(get_signal(&view, (4, 0, 0), Facing::East), 0);
}

#[test]
fn wire_up_climb_and_down_drop() {
    let mut w = TestWorld::new();
    // Wire on ground at (0,0,0) power 15, conductor at (1,0,0),
    // no conductor above (0,1,0), wire on top of conductor at (1,1,0).
    w.set((0, 0, 0), block_state("minecraft:redstone_wire[power=15]"));
    w.set((1, 0, 0), block_state("minecraft:stone"));
    w.set((1, 1, 0), block_state("minecraft:redstone_wire[power=0]"));
    let u = update_power_strength(&w, (1, 1, 0));
    assert_eq!(u.power, 14);
    // Vanilla getConnectionState keeps an isolated dot with all NONE sides.
    assert_eq!(u.north, WireSide::None);
    // Down-branch: wire at (1,-1,0) below a non-conductor (glass) at (1,0,0)
    // feeds wire at (2,0,0) with strength 15 - 1 = 14.
    w = TestWorld::new();
    w.set((1, -1, 0), block_state("minecraft:redstone_wire[power=15]"));
    w.set((1, 0, 0), block_state("minecraft:glass"));
    w.set((2, 0, 0), block_state("minecraft:redstone_wire[power=0]"));
    assert_eq!(update_power_strength(&w, (2, 0, 0)).power, 14);
}

#[test]
fn wire_side_up_has_no_oscillation_and_converges() {
    let mut w = TestWorld::new();
    // Mixed side/up geometry around conductors; iterate to a fixed point.
    w.set((0, 0, 0), block_state("minecraft:repeater[facing=west,powered=true]"));
    w.set((1, 0, 0), block_state("minecraft:redstone_wire[power=0]"));
    w.set((2, 0, 0), block_state("minecraft:stone"));
    w.set((2, 1, 0), block_state("minecraft:redstone_wire[power=0]"));
    w.set((3, 1, 0), block_state("minecraft:redstone_wire[power=0]"));
    w.set((3, 0, 0), block_state("minecraft:stone"));
    w.set((4, 0, 0), block_state("minecraft:redstone_wire[power=0]"));
    let positions = [(1, 0, 0), (2, 1, 0), (3, 1, 0), (4, 0, 0)];
    let passes = converge_wire_power(&mut w, &positions);
    assert!(passes > 0 && passes <= 16 * positions.len());
    let snapshot: Vec<u32> = positions.iter().map(|&p| w.get_state(p)).collect();
    for &pos in &positions {
        let u = update_power_strength(&w, pos);
        assert_eq!(u.state.to_id(), w.get_state(pos));
    }
    assert_eq!(snapshot, positions.iter().map(|&p| w.get_state(p)).collect::<Vec<_>>());
    // Connection shape is recomputed deterministically without feeding back into power
    let shape = wire_connection_state(&w, w.get((1, 0, 0)), (1, 0, 0));
    assert_eq!(shape.get(Prop::Power).unwrap().as_u8(), Some(15));
}

#[test]
fn comparator_compare_subtract_and_side_inputs() {
    let mut w = TestWorld::new();
    // Vanilla FACING points to the input/back: facing=west means back at (-1,0,0),
    // output toward the east (signal direction = West), side inputs north/south.
    w.set((0, 0, 0), block_state("minecraft:comparator[facing=west,mode=compare,powered=false]"));
    w.set((-1, 0, 0), block_state("minecraft:redstone_wire[power=10]"));
    w.set((0, 0, -1), block_state("minecraft:redstone_wire[power=4]"));
    let state = w.get((0, 0, 0));
    assert_eq!(comparator_output_signal(&w, (0, 0, 0), state), 10);
    let powered = state.with_powered(true);
    w.set((0, 0, 0), powered);
    w.comparator_outputs.insert((0, 0, 0), 10);
    assert_eq!(get_signal(&w, (0, 0, 0), Facing::West), 10);
    assert_eq!(get_direct_signal(&w, (0, 0, 0), Facing::West), 10);
    w.set((0, 0, 0), block_state("minecraft:comparator[facing=west,mode=subtract,powered=false]"));
    let subtract_state = w.get((0, 0, 0));
    assert_eq!(comparator_output_signal(&w, (0, 0, 0), subtract_state), 6);
    // side > back -> 0 in both modes
    w.set((0, 0, -1), block_state("minecraft:redstone_wire[power=12]"));
    assert_eq!(comparator_output_signal(&w, (0, 0, 0), subtract_state), 0);
    w.set((0, 0, 0), block_state("minecraft:comparator[facing=west,mode=compare,powered=false]"));
    assert_eq!(comparator_output_signal(&w, (0, 0, 0), w.get((0, 0, 0))), 0);
}

#[test]
fn repeater_lock_and_delay_ticks() {
    let mut w = TestWorld::new();
    w.set((0, 0, 0), block_state("minecraft:repeater[facing=west,delay=3,locked=false,powered=false]"));
    w.set((-1, 0, 0), block_state("minecraft:redstone_wire[power=15]"));
    let state = w.get((0, 0, 0));
    assert_eq!(diode_alternate_signal(&w, (0, 0, 0), state), 0);
    let out = scheduled_tick(&w, (0, 0, 0), 0);
    assert_eq!(out.updates.len(), 1);
    assert!(out.updates[0].state.get(Prop::Powered) == Some(Value::True));
    // delay=3 -> 6 game ticks
    w.set((-1, 0, 0), block_state("minecraft:air"));
    let out = scheduled_tick(&w, (0, 0, 0), 0);
    assert!(out.ticks.iter().any(|t| t.delay == 6));
    // side diode locks the repeater: no tick scheduled, no state change
    w.set((0, 0, 0), block_state("minecraft:repeater[facing=west,delay=3,locked=true,powered=true]"));
    w.set((0, 0, -1), block_state("minecraft:repeater[facing=north,powered=true]"));
    let locked = scheduled_tick(&w, (0, 0, 0), 0);
    assert!(locked.is_empty());
}

#[test]
fn scheduled_tick_delays_match_vanilla_bytecode() {
    let mut w = TestWorld::new();
    // Comparator 2 ticks (facing=west, back at west)
    w.set((0, 0, 0), block_state("minecraft:comparator[facing=west,mode=compare,powered=false]"));
    w.set((-1, 0, 0), block_state("minecraft:redstone_wire[power=7]"));
    let mut pending = BTreeSet::new();
    let out = neighbor_update(&w, (0, 0, 0), &mut pending);
    assert_eq!(out.ticks.first().map(|t| t.delay), Some(2));

    // Observer 2 ticks
    w = TestWorld::new();
    w.set((0, 0, 0), block_state("minecraft:observer[facing=north,powered=false]"));
    w.set((0, 0, -1), block_state("minecraft:stone"));
    assert_eq!(neighbor_update(&w, (0, 0, 0), &mut BTreeSet::new()).ticks.first().map(|t| t.delay), Some(2));

    // Redstone lamp: turn on immediately, off after 4 ticks
    w = TestWorld::new();
    w.set((0, 0, 0), block_state("minecraft:redstone_lamp[lit=false]"));
    w.set((1, 0, 0), block_state("minecraft:redstone_block"));
    let out = neighbor_update(&w, (0, 0, 0), &mut BTreeSet::new());
    assert_eq!(out.updates.len(), 1);
    assert!(out.updates[0].state.get(Prop::Lit) == Some(Value::True));
    w.set((0, 0, 0), out.updates[0].state);
    w.set((1, 0, 0), block_state("minecraft:air"));
    let out = neighbor_update(&w, (0, 0, 0), &mut BTreeSet::new());
    assert_eq!(out.ticks.first().map(|t| t.delay), Some(4));

    // Button release delays
    assert_eq!(button_release_delay(BlockKind::StoneButton), 20);
    assert_eq!(button_release_delay(BlockKind::PolishedBlackstoneButton), 20);
    assert_eq!(button_release_delay(BlockKind::OakButton), 30);
    assert_eq!(button_release_delay(BlockKind::BambooButton), 30);
    assert_eq!(plate_release_delay(BlockKind::StonePressurePlate), 20);
    assert_eq!(plate_release_delay(BlockKind::LightWeightedPressurePlate), 10);

    // Dispenser / dropper / crafter: 4 ticks; command block: 1 tick
    for (name, expected) in [
        ("minecraft:dispenser[facing=north,triggered=false]", 4),
        ("minecraft:dropper[facing=north,triggered=false]", 4),
        ("minecraft:crafter[facing=north,triggered=false,crafting=false]", 4),
        ("minecraft:command_block[facing=north,conditional=false]", 1),
    ] {
        w = TestWorld::new();
        w.set((0, 0, 0), block_state(name));
        w.set((1, 0, 0), block_state("minecraft:redstone_block"));
        assert_eq!(neighbor_update(&w, (0, 0, 0), &mut BTreeSet::new()).ticks.first().map(|t| t.delay), Some(expected), "{name}");
    }

    // Copper bulb toggles immediately, no scheduled tick
    w = TestWorld::new();
    w.set((0, 0, 0), block_state("minecraft:copper_bulb[lit=false,powered=false]"));
    w.set((1, 0, 0), block_state("minecraft:redstone_block"));
    let out = neighbor_update(&w, (0, 0, 0), &mut BTreeSet::new());
    assert!(out.ticks.is_empty());
    assert!(out.updates[0].state.get(Prop::Lit) == Some(Value::True));

    // Sculk sensor active -> cooldown (10 ticks) -> inactive
    w = TestWorld::new();
    w.set((0, 0, 0), block_state("minecraft:sculk_sensor[power=9,phase=active,waterlogged=false]"));
    let out = scheduled_tick(&w, (0, 0, 0), 0);
    assert_eq!(out.ticks.first().map(|t| t.delay), Some(10));
    assert_eq!(out.updates[0].state.get(Prop::Power).unwrap().as_u8(), Some(0));

    // Target hit decay, lectern depower, detector rail 20, tripwire hook 10, lightning rod 8
    w = TestWorld::new();
    w.set((0, 0, 0), block_state("minecraft:target[power=12]"));
    assert_eq!(scheduled_tick(&w, (0, 0, 0), 0).updates[0].state.get(Prop::Power).unwrap().as_u8(), Some(0));
    w.set((0, 0, 0), block_state("minecraft:lectern[has_book=true,powered=true,facing=north]"));
    assert_eq!(scheduled_tick(&w, (0, 0, 0), 0).updates[0].state.get(Prop::Powered), Some(Value::False));
    w.set((0, 0, 0), block_state("minecraft:detector_rail[powered=true]"));
    assert_eq!(scheduled_tick(&w, (0, 0, 0), 0).updates[0].state.get(Prop::Powered), Some(Value::False));
    w.set((0, 0, 0), block_state("minecraft:lightning_rod[powered=true,facing=north]"));
    assert_eq!(scheduled_tick(&w, (0, 0, 0), 0).updates[0].state.get(Prop::Powered), Some(Value::False));
    w.set((0, 0, 0), block_state("minecraft:composter[level=7]"));
    assert_eq!(scheduled_tick(&w, (0, 0, 0), 0).updates[0].state.get(Prop::Level).unwrap().as_u8(), Some(8));
}

#[test]
fn diamond_debounce_schedules_only_once_per_wave() {
    let mut w = TestWorld::new();
    w.set((0, 0, 0), block_state("minecraft:redstone_lamp[lit=false]"));
    w.set((1, 0, 0), block_state("minecraft:redstone_block"));
    let evaluator = RedstoneEvaluator::new();
    let first: TickOutcome = evaluator.step_neighbor(&mut w, (0, 0, 0));
    assert_eq!(first.updates.len(), 1);
    // A second path reaching the same lamp in the same wave is debounced
    let second = evaluator.step_neighbor(&mut w, (0, 0, 0));
    assert!(second.is_empty());
    evaluator.begin_wave();
    let third = evaluator.step_neighbor(&mut w, (0, 0, 0));
    assert!(third.is_empty()); // already lit, no state change needed
}

#[test]
fn piston_push_pull_limits_and_sticky_separation() {
    let mut w = TestWorld::new();
    w.set((0, 0, 0), block_state("minecraft:piston[facing=east,extended=false]"));
    // Push 12 stone blocks succeeds
    for x in 1..=12 { w.set((x, 0, 0), block_state("minecraft:stone")); }
    let plan = resolve_piston(&w, (0, 0, 0), Facing::East, true).unwrap();
    assert_eq!(plan.to_push.len(), 12);
    // 13 stone blocks fail
    w.set((13, 0, 0), block_state("minecraft:stone"));
    assert!(resolve_piston(&w, (0, 0, 0), Facing::East, true).is_none());
    // Bedrock cannot be pushed
    w.set((1, 0, 0), block_state("minecraft:bedrock"));
    assert!(resolve_piston(&w, (0, 0, 0), Facing::East, true).is_none());
    // Honey and slime do NOT stick to each other: honey attached sideways is not pulled
    w = TestWorld::new();
    w.set((0, 0, 0), block_state("minecraft:sticky_piston[facing=east,extended=true]"));
    w.set((1, 0, 0), block_state("minecraft:air")); // piston head removed before retraction
    w.set((2, 0, 0), block_state("minecraft:slime_block"));
    w.set((2, 1, 0), block_state("minecraft:honey_block"));
    let pull = resolve_piston(&w, (0, 0, 0), Facing::East, false).unwrap();
    assert_eq!(pull.to_push.len(), 1);
    assert_eq!(pull.push_direction, Facing::West);
    // Stone attached sideways IS pulled by slime (2 blocks total)
    w.set((2, 1, 0), block_state("minecraft:stone"));
    let pull = resolve_piston(&w, (0, 0, 0), Facing::East, false).unwrap();
    assert_eq!(pull.to_push.len(), 2);
    assert_eq!(pull.push_direction, Facing::West);
    // PushReaction::Pop (redstone wire): only destroyable when allow_destroyable
    w.set((3, 0, 0), block_state("minecraft:redstone_wire[power=0]"));
    assert!(!is_pushable(&w, (3, 0, 0), Facing::East, false, Facing::East));
    assert!(is_pushable(&w, (3, 0, 0), Facing::East, true, Facing::East));
}

#[test]
fn analog_signal_source_formulas() {
    // Container fullness: 32 of 64 in one hopper slot (5 slots) -> alpha = 0.5/5 = 0.1
    // -> floor(0.1 * 14) + 1 = 2
    assert_eq!(container_fill_signal(&[(32, 64), (0, 64), (0, 64), (0, 64), (0, 64)]), 2);
    assert_eq!(container_fill_signal(&[]), 0);
    assert_eq!(container_fill_signal(&[(64, 64)]), 15);
    assert_eq!(container_fill_signal(&[(1, 1)]), 15);
    assert_eq!(lectern_page_signal(0, 15), 1);
    assert_eq!(lectern_page_signal(14, 15), 15);
    assert_eq!(lectern_page_signal(0, 1), 15);

    let mut w = TestWorld::new();
    w.set((0, 0, 0), block_state("minecraft:cake[bites=2]"));
    assert_eq!(analog_output_signal(&w, (0, 0, 0), Facing::North), 10);
    w.set((0, 0, 0), block_state("minecraft:white_candle_cake"));
    assert_eq!(analog_output_signal(&w, (0, 0, 0), Facing::North), 14);
    w.set((0, 0, 0), block_state("minecraft:water_cauldron[level=2]"));
    assert_eq!(analog_output_signal(&w, (0, 0, 0), Facing::North), 2);
    w.set((0, 0, 0), block_state("minecraft:lava_cauldron"));
    assert_eq!(analog_output_signal(&w, (0, 0, 0), Facing::North), 3);
    w.set((0, 0, 0), block_state("minecraft:beehive[honey_level=5,facing=north]"));
    assert_eq!(analog_output_signal(&w, (0, 0, 0), Facing::North), 5);
    w.set((0, 0, 0), block_state("minecraft:composter[level=8]"));
    assert_eq!(analog_output_signal(&w, (0, 0, 0), Facing::North), 8);
    w.set((0, 0, 0), block_state("minecraft:copper_bulb[lit=true,powered=true]"));
    assert_eq!(analog_output_signal(&w, (0, 0, 0), Facing::North), 15);
    w.set((0, 0, 0), block_state("minecraft:end_portal_frame[eye=true,facing=north]"));
    assert_eq!(analog_output_signal(&w, (0, 0, 0), Facing::North), 15);
    w.set((0, 0, 0), block_state("minecraft:respawn_anchor[charges=3]"));
    assert_eq!(analog_output_signal(&w, (0, 0, 0), Facing::North), 11);
    w.set((0, 0, 0), block_state("minecraft:copper_golem_statue[pose=star,facing=north]"));
    assert_eq!(analog_output_signal(&w, (0, 0, 0), Facing::North), 4);
    w.set((0, 0, 0), block_state("minecraft:creaking_heart[natural=false,creaking_heart_state=awake,axis=y]"));
    w.creaking_signals.insert((0, 0, 0), 9);
    assert_eq!(analog_output_signal(&w, (0, 0, 0), Facing::North), 9);
    w.set((0, 0, 0), block_state("minecraft:chiseled_bookshelf[facing=north]"));
    w.bookshelf_slots.insert((0, 0, 0), 3);
    assert_eq!(analog_output_signal(&w, (0, 0, 0), Facing::North), 4);
    w.set((0, 0, 0), block_state("minecraft:oak_shelf[facing=north,waterlogged=false]"));
    w.shelf_slots.insert((0, 0, 0), [true, false, true]);
    assert_eq!(analog_output_signal(&w, (0, 0, 0), Facing::South), 5);
    assert_eq!(analog_output_signal(&w, (0, 0, 0), Facing::North), 0);
    w.set((0, 0, 0), block_state("minecraft:command_block[facing=north,conditional=false]"));
    w.command_success.insert((0, 0, 0), 7);
    assert_eq!(analog_output_signal(&w, (0, 0, 0), Facing::North), 7);
    w.set((0, 0, 0), block_state("minecraft:jukebox[has_record=true,playlist_mode=false]"));
    w.jukebox_output.insert((0, 0, 0), 13);
    assert_eq!(analog_output_signal(&w, (0, 0, 0), Facing::North), 13);
    assert_eq!(get_signal(&w, (0, 0, 0), Facing::Down), 15);
    w.set((0, 0, 0), block_state("minecraft:lectern[has_book=true,powered=false,facing=north]"));
    w.lectern_pages.insert((0, 0, 0), (3, 4));
    assert_eq!(analog_output_signal(&w, (0, 0, 0), Facing::North), 15);
    w.set((0, 0, 0), block_state("minecraft:crafter[facing=north,triggered=false,crafting=false]"));
    w.crafter_signals.insert((0, 0, 0), 6);
    assert_eq!(analog_output_signal(&w, (0, 0, 0), Facing::North), 6);
    w.set((0, 0, 0), block_state("minecraft:sculk_sensor[power=9,phase=active,waterlogged=false]"));
    w.vibration_freq.insert((0, 0, 0), 11);
    assert_eq!(analog_output_signal(&w, (0, 0, 0), Facing::North), 11);
    // Chest blocked above -> 0 even with items
    w.set((0, 0, 0), block_state("minecraft:chest[facing=north]"));
    w.containers.insert((0, 0, 0), vec![(64, 64), (0, 64), (0, 64), (0, 64), (0, 64), (0, 64), (0, 64), (0, 64), (0, 64), (0, 64), (0, 64), (0, 64), (0, 64), (0, 64), (0, 64), (0, 64), (0, 64), (0, 64), (0, 64), (0, 64), (0, 64), (0, 64), (0, 64), (0, 64), (0, 64), (0, 64), (0, 64)]);
    assert_eq!(analog_output_signal(&w, (0, 0, 0), Facing::North), 1);
    w.set((0, 1, 0), block_state("minecraft:stone"));
    assert_eq!(analog_output_signal(&w, (0, 0, 0), Facing::North), 0);
    // Java-only: NoteBlock / Target have no analog output
    w.set((0, 0, 0), block_state("minecraft:note_block[powered=false,note=12]"));
    assert!(!has_analog_output_signal(w.get((0, 0, 0))));
    w.set((0, 0, 0), block_state("minecraft:target[power=15]"));
    assert_eq!(analog_output_signal(&w, (0, 0, 0), Facing::North), 0);
}

#[test]
fn scheduled_tick_trait_dispatcher_applies_to_world() {
    let mut w = TestWorld::new();
    w.set((0, 0, 0), block_state("minecraft:redstone_lamp[lit=true]"));
    RedstoneTickDispatcher.scheduled_tick(&mut w, (0, 0, 0), 0);
    assert_eq!(w.get((0, 0, 0)).get(Prop::Lit), Some(Value::False));
}

#[test]
fn torch_burnout_history_and_restart_delay() {
    let mut history = qexed_block::behavior::redstone_eval::TorchToggleHistory::new();
    for (i, t) in [0, 5, 10, 15, 20, 25, 30, 35].into_iter().enumerate() {
        assert_eq!(history.toggle(t), i == 7, "toggle #{i}");
    }
    assert_eq!(history.count(), 8);
    history.prune(120);
    assert_eq!(history.count(), 0);

    let mut w = TestWorld::new();
    w.set((0, 0, 0), block_state("minecraft:redstone_torch[lit=true]"));
    w.set((0, -1, 0), block_state("minecraft:stone"));
    w.set((0, -2, 0), block_state("minecraft:redstone_block"));
    // payload low 16 bits = recent toggle count (>= 7) triggers 160-tick burnout restart
    let out = scheduled_tick(&w, (0, 0, 0), 7);
    assert_eq!(out.updates[0].state.get(Prop::Lit), Some(Value::False));
    assert!(out.ticks.iter().any(|t| t.delay == 160 && (t.payload & 0x8000_0000) != 0));
    // burnout restart tick (bit 31) relights when input is gone
    w.set((0, -2, 0), block_state("minecraft:air"));
    let out = scheduled_tick(&w, (0, 0, 0), 0x8000_0000);
    assert_eq!(out.updates[0].state.get(Prop::Lit), Some(Value::True));
}

#[test]
fn door_powered_updates_and_wire_up_connection() {
    let mut w = TestWorld::new();
    w.set((0, 0, 0), block_state("minecraft:oak_door[facing=north,half=lower,hinge=left,open=false,powered=false]"));
    w.set((1, 0, 0), block_state("minecraft:redstone_block"));
    let out = neighbor_update(&w, (0, 0, 0), &mut BTreeSet::new());
    assert_eq!(out.updates.len(), 1);
    assert!(out.updates[0].state.get(Prop::Powered) == Some(Value::True));
    assert!(out.updates[0].state.get(Prop::Open) == Some(Value::True));
    w.set((0, 0, 0), block_state("minecraft:oak_trapdoor[facing=north,half=bottom,open=false,powered=false,waterlogged=false]"));
    let out = neighbor_update(&w, (0, 0, 0), &mut BTreeSet::new());
    assert!(out.updates[0].state.get(Prop::Powered) == Some(Value::True));
    w.set((0, 0, 0), block_state("minecraft:oak_fence_gate[facing=north,in_wall=false,open=false,powered=false]"));
    let out = neighbor_update(&w, (0, 0, 0), &mut BTreeSet::new());
    assert!(out.updates[0].state.get(Prop::Open) == Some(Value::True));

    // getConnectingSide -> UP when a wire climbs onto a full cube with wire above
    w = TestWorld::new();
    w.set((0, 0, 0), block_state("minecraft:redstone_wire[power=0]"));
    w.set((1, 0, 0), block_state("minecraft:stone"));
    w.set((1, 1, 0), block_state("minecraft:redstone_wire[power=0]"));
    assert_eq!(
        qexed_block::behavior::redstone_eval::wire_connection_side(&w, (0, 0, 0), Facing::East, true),
        WireSide::Up
    );
}
