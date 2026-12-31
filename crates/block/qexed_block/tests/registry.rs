use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;

use flate2::read::GzDecoder;
use qexed_block::behavior::redstone::{ButtonState, redstone_signal_for_state};
use qexed_block::generated::states::verify_all_typed_states;
use qexed_block::{
    AIR, BIOME_COUNT, BLOCK_COUNT, BlockEntityKind, BlockKind, BlockMeta, BlockState, BreakInfo,
    CollisionKind, Facing, ITEM_COUNT, Prop, STATE_COUNT, STATE_NAMES, ToolKind, ToolTier, Value,
    WireSide, break_info, drop_for_state, meta,
};

fn workspace_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent().unwrap()
        .parent().unwrap()
        .parent().unwrap()
        .to_path_buf()
}

fn registry_text() -> String {
    let path = workspace_root().join("crates/status/qexed_play_world/data/779/registry_779.gz");
    let mut s = String::new();
    GzDecoder::new(std::fs::File::open(path).expect("registry_779.gz"))
        .read_to_string(&mut s)
        .expect("read registry_779.gz");
    s
}

fn registry_sections() -> (Vec<(u32, String)>, HashMap<String, u32>) {
    let text = registry_text();
    let mut section = "";
    let mut states = Vec::new();
    let mut items = HashMap::new();
    for line in text.lines() {
        if let Some(s) = line.strip_prefix('#') {
            section = s;
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        match section {
            "block_states" => states.push((cols[0].parse().unwrap(), cols[1].to_string())),
            "items" => {
                items.insert(cols[1].to_string(), cols[0].parse().unwrap());
            }
            _ => {}
        }
    }
    (states, items)
}

fn parse_state_name(name: &str) -> (&str, HashMap<&str, &str>) {
    if let Some((base, rest)) = name.split_once('[') {
        let props = rest
            .trim_end_matches(']')
            .split(',')
            .map(|kv| {
                let (k, v) = kv.split_once('=').unwrap();
                (k, v)
            })
            .collect();
        (base, props)
    } else {
        (name, HashMap::new())
    }
}

fn state_by_name(states: &[(u32, String)]) -> HashMap<&str, u32> {
    states.iter().map(|(id, n)| (n.as_str(), *id)).collect()
}

#[test]
fn registry_779_full_state_roundtrip_identity() {
    let (states, _) = registry_sections();
    assert_eq!(states.len(), STATE_COUNT);
    assert_eq!(BLOCK_COUNT, 1311);
    assert_eq!(ITEM_COUNT, 1686);
    assert_eq!(BIOME_COUNT, 68);
    assert_eq!(AIR, BlockKind::Air);
    assert_eq!(BlockState::AIR.to_id(), 0);
    let mut seen_blocks = HashSet::new();
    for (id, name) in &states {
        let s = BlockState::from_id(*id);
        assert_eq!(s.to_id(), *id, "raw roundtrip for {name}");
        assert_eq!(STATE_NAMES[*id as usize], *name, "state name for {id}");
        let kind = BlockKind::from_state_id(*id);
        assert_eq!(kind.as_str(), parse_state_name(name).0.strip_prefix("minecraft:").unwrap());
        let first = kind.first_state_id();
        assert!(first <= *id && *id < first + kind.state_count() as u32);
        seen_blocks.insert(kind);
    }
    assert_eq!(seen_blocks.len(), BLOCK_COUNT);
}

#[test]
fn typed_state_structs_roundtrip_all_registry_states() {
    let (states, _) = registry_sections();
    let stateless_bases: HashSet<&str> = states
        .iter()
        .filter(|(_, n)| !n.contains('['))
        .map(|(_, n)| n.split('[').next().unwrap())
        .collect();
    let stateful_count = states
        .iter()
        .filter(|(_, n)| !stateless_bases.contains(n.split('[').next().unwrap()))
        .count();
    let checked = verify_all_typed_states().expect("every typed state struct roundtrips");
    assert_eq!(checked as usize, stateful_count);
    assert!(checked > 37_000);
}

#[test]
fn with_prop_matches_official_state_name_change() {
    let (states, _) = registry_sections();
    let by_name = state_by_name(&states);
    let test_props = [
        (Prop::Facing, "facing"),
        (Prop::Waterlogged, "waterlogged"),
        (Prop::Power, "power"),
        (Prop::North, "north"),
        (Prop::East, "east"),
        (Prop::South, "south"),
        (Prop::West, "west"),
        (Prop::Lit, "lit"),
        (Prop::Powered, "powered"),
        (Prop::Open, "open"),
        (Prop::Half, "half"),
        (Prop::Hinge, "hinge"),
        (Prop::Delay, "delay"),
        (Prop::Shape, "shape"),
        (Prop::Type, "type"),
    ];
    let mut checked = 0usize;
    for (id, name) in &states {
        let (base, props) = parse_state_name(name);
        for (prop, key) in test_props {
            let Some(cur) = props.get(key) else { continue };
            let new_vals = match key {
                "facing" => ["north", "east", "south", "west", "up", "down"].as_slice(),
                "waterlogged" | "lit" | "powered" | "open" => ["false", "true"].as_slice(),
                "power" => ["0", "1", "7", "15"].as_slice(),
                "north" | "east" | "south" | "west" => {
                    if base.contains("redstone_wire") {
                        ["none", "side", "up"].as_slice()
                    } else if cur.contains("low") || cur.contains("tall") {
                        ["none", "low", "tall", "side", "up"].as_slice()
                    } else {
                        ["none", "side", "up"].as_slice()
                    }
                }
                "half" => ["bottom", "top", "lower", "upper"].as_slice(),
                "hinge" => ["left", "right"].as_slice(),
                "delay" => ["1", "2", "3", "4"].as_slice(),
                "shape" => ["straight", "inner_left", "inner_right"].as_slice(),
                "type" => ["bottom", "top", "double"].as_slice(),
                _ => unreachable!(),
            };
            for new_val in new_vals {
                if *new_val == *cur {
                    continue;
                }
                let mut expected_props: Vec<(&str, &str)> = props
                    .iter()
                    .filter(|(k, _)| **k != key)
                    .map(|(k, v)| (*k, *v))
                    .collect();
                expected_props.push((key, new_val));
                expected_props.sort_unstable();
                let expected = format!("{base}[{}]",
                    expected_props.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(","));
                let Some(&expected_id) = by_name.get(expected.as_str()) else { continue };
                let value = match *new_val {
                    "false" => Value::False,
                    "true" => Value::True,
                    "north" => Value::North,
                    "east" => Value::East,
                    "south" => Value::South,
                    "west" => Value::West,
                    "up" => Value::Up,
                    "down" => Value::Down,
                    "none" => Value::None,
                    "side" => Value::Side,
                    "low" => Value::Low,
                    "tall" => Value::Tall,
                    "bottom" => Value::Bottom,
                    "top" => Value::Top,
                    "lower" => Value::Lower,
                    "upper" => Value::Upper,
                    "left" => Value::Left,
                    "right" => Value::Right,
                    "straight" => Value::Straight,
                    "inner_left" => Value::InnerLeft,
                    "inner_right" => Value::InnerRight,
                    "double" => Value::Double,
                    other => qexed_block::generated::int_to_value(other.parse::<u8>().expect("numeric value")),
                };
                let got = BlockState(*id).with(prop, value).to_id();
                assert_eq!(got, expected_id, "state {name} with {key}={new_val} -> {}", STATE_NAMES[got as usize]);
                assert_eq!(BlockState(got).get(prop), Some(value));
                checked += 1;
            }
        }
    }
    assert!(checked > 100_000, "expected broad property coverage, got {checked}");
}

#[test]
fn hot_path_setters_and_typed_states_match_official() {
    let (states, _) = registry_sections();
    let by_name = state_by_name(&states);
    let wire = by_name["minecraft:redstone_wire[east=none,north=side,power=3,south=up,west=none]"];
    let s = BlockState(wire)
        .with_wire_north(WireSide::Up)
        .with_power(15);
    assert_eq!(STATE_NAMES[s.to_id() as usize],
        "minecraft:redstone_wire[east=none,north=up,power=15,south=up,west=none]");
    assert_eq!(BlockState(wire).with_north(Value::Up).to_id(), BlockState(wire).with_wire_north(WireSide::Up).to_id());
    assert_eq!(STATE_NAMES[s.to_id() as usize],
        "minecraft:redstone_wire[east=none,north=up,power=15,south=up,west=none]");
    let typed = qexed_block::RedstoneWireState::from_id(wire)
        .with_north(WireSide::Up)
        .with_power(15);
    assert_eq!(typed.to_id(), s.to_id());
    assert_eq!(redstone_signal_for_state(s, Some(Facing::North)), Some(15));
    assert_eq!(redstone_signal_for_state(s, Some(Facing::Up)), Some(0));

    let door = by_name["minecraft:oak_door[facing=north,half=lower,hinge=left,open=false,powered=false]"];
    let door_open = BlockState(door).with_open(true).with_hinge(qexed_block::Hinge::Right);
    assert_eq!(STATE_NAMES[door_open.to_id() as usize],
        "minecraft:oak_door[facing=north,half=lower,hinge=right,open=true,powered=false]");
    let door_typed = qexed_block::generated::DoorState::from_id(door)
        .with_open(true)
        .with_hinge(qexed_block::Hinge::Right);
    assert_eq!(door_typed.to_id(), door_open.to_id());

    let button = by_name["minecraft:stone_button[face=floor,facing=north,powered=false]"];
    let button_on = ButtonState::from_id(button).with_powered(true);
    assert_eq!(STATE_NAMES[button_on.to_id() as usize],
        "minecraft:stone_button[face=floor,facing=north,powered=true]");
    assert_eq!(redstone_signal_for_state(BlockState(button_on.to_id()), Some(Facing::Down)), Some(15));
    assert_eq!(redstone_signal_for_state(BlockState(button_on.to_id()), Some(Facing::North)), Some(0));

    let repeater = by_name["minecraft:repeater[delay=1,facing=north,locked=false,powered=true]"];
    let delayed = qexed_block::generated::RepeaterState::from_id(repeater)
        .with_delay(qexed_block::Delay::D4);
    assert_eq!(STATE_NAMES[delayed.to_id() as usize],
        "minecraft:repeater[delay=4,facing=north,locked=false,powered=true]");
    assert_eq!(redstone_signal_for_state(BlockState(delayed.to_id()), Some(Facing::North)), Some(15));
    assert_eq!(redstone_signal_for_state(BlockState(delayed.to_id()), Some(Facing::South)), Some(0));

    let comparator = by_name["minecraft:comparator[facing=north,mode=compare,powered=true]"];
    let sub = qexed_block::generated::ComparatorState::from_id(comparator)
        .with_mode(qexed_block::generated::ComparatorMode::Subtract);
    assert_eq!(STATE_NAMES[sub.to_id() as usize],
        "minecraft:comparator[facing=north,mode=subtract,powered=true]");

    let wall = by_name["minecraft:cobblestone_wall[east=none,north=none,south=none,up=true,waterlogged=false,west=none]"];
    let wall_wl = BlockState(wall).with_waterlogged(true);
    assert_eq!(STATE_NAMES[wall_wl.to_id() as usize],
        "minecraft:cobblestone_wall[east=none,north=none,south=none,up=true,waterlogged=true,west=none]");
}

#[test]
fn meta_and_break_info_match_official_samples() {
    let (states, items) = registry_sections();
    let by_name = state_by_name(&states);
    let item = |name: &str| items[name];

    let stone = by_name["minecraft:stone"];
    let m: BlockMeta = meta(stone);
    let b: BreakInfo = break_info(stone);
    assert_eq!((m.hardness, m.blast_resistance), (1.5, 6.0));
    assert_eq!(m.tool, ToolKind::Pickaxe);
    assert_eq!(m.min_tier, ToolTier::Wooden);
    assert_eq!(m.collision, CollisionKind::FullCube);
    assert!(m.solid && m.redstone_conductor && !m.replaceable && !m.waterloggable);
    assert_eq!(m.block_entity, None);
    assert_eq!(m.light_emission, 0);
    assert!(b.requires_correct_tool);
    assert_eq!(b.drop.item, Some(item("minecraft:cobblestone")));
    assert_eq!(b.drop.silk_touch_item, Some(item("minecraft:stone")));
    assert_eq!(drop_for_state(stone), m.drop);
    assert_eq!(b.dig_ticks(4.0), 11);

    let door_lo = by_name["minecraft:oak_door[facing=north,half=lower,hinge=left,open=false,powered=false]"];
    let door_hi = by_name["minecraft:oak_door[facing=north,half=upper,hinge=left,open=false,powered=false]"];
    let md = meta(door_lo);
    assert_eq!((md.hardness, md.blast_resistance), (3.0, 3.0));
    assert_eq!(md.tool, ToolKind::Axe);
    assert_eq!(md.collision, CollisionKind::Door);
    assert_eq!(md.block_entity, None);
    assert_eq!(break_info(door_lo).drop.item, Some(item("minecraft:oak_door")));
    assert_eq!(break_info(door_hi).drop.item, None);
    assert_eq!(meta(by_name["minecraft:oak_door[facing=north,half=lower,hinge=left,open=true,powered=false]"]).collision,
        CollisionKind::Empty);

    let wire = by_name["minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]"];
    let mw = meta(wire);
    assert_eq!((mw.hardness, mw.blast_resistance), (0.0, 0.0));
    assert_eq!(mw.tool, ToolKind::None);
    assert_eq!(mw.collision, CollisionKind::Empty);
    assert!(!mw.solid && !mw.redstone_conductor);
    assert_eq!(break_info(wire).drop.item, Some(item("minecraft:redstone")));

    let furnace_off = by_name["minecraft:furnace[facing=north,lit=false]"];
    let furnace_on = by_name["minecraft:furnace[facing=north,lit=true]"];
    let mf = meta(furnace_on);
    assert_eq!((mf.hardness, mf.blast_resistance), (3.5, 3.5));
    assert_eq!(mf.tool, ToolKind::Pickaxe);
    assert_eq!(mf.block_entity, Some(BlockEntityKind::Furnace));
    assert_eq!(mf.light_emission, 13);
    assert_eq!(meta(furnace_off).light_emission, 0);
    assert_eq!(break_info(furnace_on).drop.item, Some(item("minecraft:furnace")));

    let cake = by_name["minecraft:cake[bites=0]"];
    let mc = meta(cake);
    assert_eq!((mc.hardness, mc.blast_resistance), (0.5, 0.5));
    assert_eq!(mc.collision, CollisionKind::Cake);
    assert!(mc.solid);
    assert!(break_info(cake).drop.is_empty());

    let button = by_name["minecraft:stone_button[face=floor,facing=north,powered=false]"];
    let mb = meta(button);
    assert_eq!((mb.hardness, mb.blast_resistance), (0.5, 0.5));
    assert_eq!(mb.collision, CollisionKind::Button);
    assert!(!mb.solid && !mb.redstone_conductor);
    assert_eq!(break_info(button).drop.item, Some(item("minecraft:stone_button")));

    let wall = by_name["minecraft:cobblestone_wall[east=none,north=none,south=none,up=true,waterlogged=false,west=none]"];
    let mwall = meta(wall);
    assert_eq!((mwall.hardness, mwall.blast_resistance), (2.0, 6.0));
    assert_eq!(mwall.tool, ToolKind::Pickaxe);
    assert!(break_info(wall).requires_correct_tool);
    assert_eq!(mwall.collision, CollisionKind::Wall);
    assert!(!mwall.redstone_conductor);
    assert!(mwall.waterloggable);
    assert_eq!(break_info(wall).drop.item, Some(item("minecraft:cobblestone_wall")));

    assert!(meta(by_name["minecraft:bedrock"]).hardness.is_infinite());
    assert_eq!(meta(by_name["minecraft:glowstone"]).light_emission, 15);
    assert_eq!(meta(by_name["minecraft:chest[facing=north,type=single,waterlogged=true]"]).block_entity,
        Some(BlockEntityKind::Chest));
}

#[test]
fn redstone_dispatch_covers_all_buttons_without_string_matching() {
    let buttons = qexed_block::generated::TAG_BUTTONS;
    assert_eq!(buttons.len(), 15);
    let mut checked = 0usize;
    for kind_id in buttons {
        let kind = BlockKind::from_state_id(qexed_block::generated::BLOCK_FIRST_STATE[kind_id as usize]);
        assert!(qexed_block::generated::is_buttons(kind));
        let first = kind.first_state_id();
        for id in first..first + kind.state_count() as u32 {
            let s = BlockState(id);
            let st = ButtonState::from_id(id);
            let attached = match st.face {
                qexed_block::generated::Face::Floor => Facing::Down,
                qexed_block::generated::Face::Ceiling => Facing::Up,
                qexed_block::generated::Face::Wall => st.facing,
            };
            let expected = Some(if st.powered { 15 } else { 0 });
            assert_eq!(redstone_signal_for_state(s, Some(attached)), expected);
            let other = match attached { Facing::North => Facing::South, _ => Facing::North };
            assert_eq!(redstone_signal_for_state(s, Some(other)), Some(0));
            checked += 1;
        }
    }
    assert!(checked >= buttons.len() * 6);
}

#[test]
fn redstone_semantics_and_invalid_numeric_values() {
    let (states, _) = registry_sections();
    let by_name = state_by_name(&states);
    let wire = by_name["minecraft:redstone_wire[east=none,north=none,power=15,south=none,west=none]"];
    let typed = qexed_block::RedstoneWireState::from_id(wire);
    assert_eq!(redstone_signal_for_state(BlockState(wire), Some(Facing::East)), Some(15));
    assert_eq!(redstone_signal_for_state(BlockState(wire), Some(Facing::Down)), Some(0));
    assert_eq!(redstone_signal_for_state(BlockState(wire), Some(Facing::Up)), Some(0));
    assert_eq!(redstone_signal_for_state(BlockState(wire), None), Some(0));
    // Out-of-range numeric setter must not silently coerce to V0 (power=0).
    assert_eq!(typed.with_power(99).to_id(), wire);
    assert_eq!(typed.with_power(200).power, 15);

    let lever = by_name["minecraft:lever[face=wall,facing=east,powered=true]"];
    assert_eq!(redstone_signal_for_state(BlockState(lever), Some(Facing::East)), Some(15));
    assert_eq!(redstone_signal_for_state(BlockState(lever), Some(Facing::West)), Some(0));

    let repeater = by_name["minecraft:repeater[delay=1,facing=south,locked=false,powered=true]"];
    assert_eq!(redstone_signal_for_state(BlockState(repeater), Some(Facing::South)), Some(15));
    assert_eq!(redstone_signal_for_state(BlockState(repeater), None), Some(0));
    let locked = by_name["minecraft:repeater[delay=1,facing=south,locked=true,powered=true]"];
    assert_eq!(redstone_signal_for_state(BlockState(locked), Some(Facing::South)), Some(0));

    let comparator = by_name["minecraft:comparator[facing=west,mode=subtract,powered=true]"];
    assert_eq!(redstone_signal_for_state(BlockState(comparator), Some(Facing::West)), Some(15));
    assert_eq!(redstone_signal_for_state(BlockState(comparator), Some(Facing::East)), Some(0));
}

struct MockWorld<'a>(&'a [(i32, i32, i32, u32)]);

impl qexed_block::BlockWorldView for MockWorld<'_> {
    fn get_state(&self, pos: (i32, i32, i32)) -> u32 {
        self.0.iter().find(|(x, y, z, _)| (*x, *y, *z) == pos).map_or(0, |s| s.3)
    }
    fn set_state(&mut self, _pos: (i32, i32, i32), _state: u32, _flags: qexed_block::UpdateFlags) -> bool { false }
    fn schedule_tick(&mut self, _pos: (i32, i32, i32), _delay: u32) {}
}

#[test]
fn vanilla_block_properties_and_block_entities() {
    use qexed_block::behavior::block_entities::{block_entity_for_state, is_valid_block_entity};
    use qexed_block::behavior::redstone::RedstoneWireState;
    use qexed_block::{BlockEntityBehavior, BlockWorldView, RedstoneSignal};

    let (states, _) = registry_sections();
    let by_name = state_by_name(&states);
    let glass = BlockState(by_name["minecraft:glass"]);
    let stairs = BlockState(by_name["minecraft:oak_stairs[facing=north,half=bottom,shape=straight,waterlogged=false]"]);
    let stone = BlockState(by_name["minecraft:stone"]);
    let leaves = BlockState(by_name["minecraft:oak_leaves[distance=1,persistent=false,waterlogged=false]"]);

    // Glass: has collision, no occlusion, and 26.4.1 explicitly overrides
    // `isRedstoneConductor(never)` -> not a conductor.
    assert!(glass.has_collision() && !glass.is_opaque_full_cube() && !glass.is_redstone_conductor());
    // Stone: opaque full cube + redstone conductor.
    assert!(stone.is_opaque_full_cube() && stone.is_redstone_conductor());
    // Stairs: non-full collision shape -> neither opaque full cube nor conductor.
    assert!(!stairs.is_opaque_full_cube() && !stairs.is_redstone_conductor() && stairs.has_collision());
    // Leaves: explicit `isRedstoneConductor(never)` override.
    assert!(!leaves.is_redstone_conductor());
    assert_eq!(glass.meta().collision, CollisionKind::FullCube);
    assert_eq!(stairs.meta().collision, CollisionKind::Stairs);

    let wire = RedstoneWireState::from_id(
        by_name["minecraft:redstone_wire[east=up,north=up,power=15,south=up,west=up]"],
    );
    assert_eq!(wire.own_signal(), 15);
    let world = MockWorld(&[(1, 0, 0, stone.to_id()), (0, 0, -1, stairs.to_id())]);
    assert!(wire.should_connect_to(&world, (0, 0, 0), Facing::East));
    assert!(!wire.should_connect_to(&world, (0, 0, 0), Facing::North));
    assert_eq!(wire.get_signal(&world, (0, 0, 0), Facing::East), 15);
    assert_eq!(wire.get_direct_signal(&world, (0, 0, 0), Facing::Down), 0);

    assert_eq!(block_entity_for_state(BlockState(by_name["minecraft:furnace[facing=north,lit=false]"])),
        Some(BlockEntityKind::Furnace));
    assert_eq!(block_entity_for_state(stone), None);
    assert!(is_valid_block_entity(BlockState(by_name["minecraft:furnace[facing=north,lit=false]"]),
        BlockEntityKind::Furnace));
    assert!(!is_valid_block_entity(stone, BlockEntityKind::Furnace));
    assert_eq!(qexed_block::behavior::FurnaceBehavior.block_entity_kind(), Some(BlockEntityKind::Furnace));

    // Direction offsets and neighbour lookup share one convention.
    assert_eq!(Facing::North.offset(), (0, 0, -1));
    assert_eq!(Facing::East.offset(), (1, 0, 0));
    assert_eq!(Facing::Up.offset(), (0, 1, 0));
    assert_eq!(world.neighbor_state((0, 0, 0), Facing::East), stone.to_id());
    assert_eq!(world.neighbor_states((0, 0, 0))[
        qexed_block::generated::Facing::ALL.iter().position(|f| *f == Facing::East).unwrap()
    ], stone.to_id());
}
