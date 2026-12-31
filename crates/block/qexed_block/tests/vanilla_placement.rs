//! Vanilla 26.4.1 (protocol 779) regression tests for placement, survival,
//! neighbour shape updates, rotation and mirroring.

use qexed_block::behavior::placement::{
    PlacementContext, Rotation, UpdateResult, all_kinds_covered, can_survive,
    family, mirror, place_block_item_state, rotate, state_for_placement, update_shape,
    update_shape_with_flags,
};
use qexed_block::{
    BLOCK_COUNT, BlockKind, BlockState, Facing, Prop, STATE_COUNT, UpdateFlags, Value,
};
use qexed_block::generated::Axis;
use std::collections::HashMap;
use std::io::Read;

/// Mutable in-memory `BlockWorldView` for tests.
#[derive(Clone, Default)]
struct TestWorld {
    states: Vec<u32>,
}

impl TestWorld {
    fn new() -> Self {
        Self { states: vec![0; STATE_COUNT] }
    }
    fn with(mut self, pos: (i32, i32, i32), state: BlockState) -> Self {
        self.put(pos, state);
        self
    }
    fn put(&mut self, pos: (i32, i32, i32), state: BlockState) {
        let idx = ((pos.1 + 64) * 64 + (pos.0 + 32)) * 64 + (pos.2 + 32);
        if idx < 0 {
            return;
        }
        let idx = idx as usize;
        if idx >= self.states.len() {
            self.states.resize(idx + 1, 0);
        }
        self.states[idx] = state.to_id();
    }
    fn get(&self, pos: (i32, i32, i32)) -> u32 {
        let idx = ((pos.1 + 64) * 64 + (pos.0 + 32)) * 64 + (pos.2 + 32);
        if idx < 0 {
            return 0;
        }
        let idx = idx as usize;
        self.states.get(idx).copied().unwrap_or(0)
    }
}

impl qexed_block::BlockWorldView for TestWorld {
    fn get_state(&self, pos: (i32, i32, i32)) -> u32 {
        self.get(pos)
    }
    fn set_state(&mut self, pos: (i32, i32, i32), state: u32, _flags: UpdateFlags) -> bool {
        let old = self.get(pos);
        if old == state {
            return false;
        }
        let idx = ((pos.1 + 64) * 64 + (pos.0 + 32)) * 64 + (pos.2 + 32);
        assert!(idx >= 0);
        let idx = idx as usize;
        if idx >= self.states.len() {
            self.states.resize(idx + 1, 0);
        }
        self.states[idx] = state;
        true
    }
    fn schedule_tick(&mut self, _pos: (i32, i32, i32), _delay: u32) {}
}

fn ctx(hit: Facing, player: Facing) -> PlacementContext {
    PlacementContext::new(hit, player)
}

fn stone() -> BlockState {
    BlockState(BlockKind::Stone.first_state_id())
}

fn state_by_name() -> HashMap<String, u32> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent().unwrap().parent().unwrap().parent().unwrap()
        .join("crates/status/qexed_play_world/data/779/registry_779.gz");
    let mut text = String::new();
    flate2::read::GzDecoder::new(std::fs::File::open(path).expect("registry_779.gz"))
        .read_to_string(&mut text)
        .expect("read registry_779.gz");
    let mut out = HashMap::new();
    let mut section = "";
    for line in text.lines() {
        if let Some(s) = line.strip_prefix('#') {
            section = s;
            continue;
        }
        if section == "block_states" {
            let mut it = line.split('\t');
            let id: u32 = it.next().unwrap().parse().unwrap();
            let name = it.next().unwrap();
            out.insert(name.to_string(), id);
        }
    }
    out
}

fn sid(states: &HashMap<String, u32>, name: &str) -> BlockState {
    BlockState(states[name])
}

#[test]
fn all_1311_block_kinds_have_explicit_family_assignment() {
    assert_eq!(BLOCK_COUNT, 1311);
    assert!(all_kinds_covered());
    // `family` is an exhaustive match; verify each of the 1311 kinds maps to a
    // concrete family and that no `BlockKind` is silently skipped.
    for raw in 0..BLOCK_COUNT as u16 {
        let kind = BlockKind::from_state_id(qexed_block::generated::BLOCK_FIRST_STATE[raw as usize]);
        let f = family(kind);
        assert!(!format!("{f:?}").is_empty(), "{kind:?}");
    }
}

#[test]
fn every_kind_executes_placement_survival_update_rotate_mirror_without_panic() {
    let s = state_by_name();
    let world = TestWorld::new().with((0, 0, 0), stone());
    let p = (0, 1, 0);
    for raw in 0..BLOCK_COUNT as u16 {
        let base = qexed_block::generated::BLOCK_FIRST_STATE[raw as usize];
        let kind = BlockKind::from_state_id(base);
        let state = BlockState(base);
        let c = ctx(Facing::North, Facing::North);
        let placed = state_for_placement(state, &world, p, &c)
            .unwrap_or(state);
        assert_eq!(placed.kind(), kind, "placement changed kind for {kind:?}");
        let _ = can_survive(placed, &world, p);
        let _ = place_block_item_state(placed, &world, p, &c);
        for &dir in Facing::ALL {
            let res = update_shape_with_flags(placed, &world, p, dir, stone());
            if let Some(next) = res.state {
                assert!(
                    next.kind() == kind || next == BlockState::AIR,
                    "update_shape changed kind for {kind:?}"
                );
                assert_eq!(
                    res.notify_neighbors,
                    res.flags().contains(UpdateFlags::NEIGHBORS)
                );
            }
            // Convergence check: repeated updates with the same neighbour must not oscillate.
            let mut cur = placed;
            let mut seen = vec![cur];
            for _ in 0..6 {
                let next = update_shape(cur, &world, p, dir, stone()).unwrap_or(cur);
                if seen.contains(&next) {
                    break;
                }
                seen.push(next);
                cur = next;
            }
            assert!(seen.len() <= 6, "oscillation for {kind:?} on {dir:?}");
        }
        for rot in [Rotation::None, Rotation::Clockwise90, Rotation::Clockwise180, Rotation::Counterclockwise90] {
            let r = rotate(placed, rot);
            assert_eq!(r.kind(), kind, "rotate changed kind for {kind:?}");
            let rr = rotate(r, Rotation::Clockwise180);
            let rr = rotate(rr, Rotation::Clockwise180);
            assert_eq!(rr, r, "rotate 180 twice must be identity for {kind:?}");
        }
        for axis in [Axis::X, Axis::Y, Axis::Z] {
            let m = mirror(placed, axis);
            assert_eq!(m.kind(), kind, "mirror changed kind for {kind:?}");
            assert_eq!(mirror(m, axis), placed, "mirror twice must be identity for {kind:?}");
        }
    }
    // Sanity: named registry state lookup works and matches the generated first state.
    assert_eq!(sid(&s, "minecraft:stone"), BlockState(BlockKind::Stone.first_state_id()));
}

#[test]
fn slab_placement_and_doubling() {
    let s = state_by_name();
    let slab = sid(&s, "minecraft:oak_slab[type=bottom,waterlogged=false]");
    let world = TestWorld::new().with((0, 0, 0), stone());
    let c = ctx(Facing::Up, Facing::North);
    let placed = state_for_placement(slab, &world, (0, 1, 0), &c).unwrap();
    assert_eq!(placed.get(Prop::Type), Some(Value::Bottom));
    let c_top = PlacementContext { hit_face: Facing::Down, click: (0.5, 0.2, 0.5), ..c };
    let top = state_for_placement(slab, &world, (0, 1, 0), &c_top).unwrap();
    assert_eq!(top.get(Prop::Type), Some(Value::Top));

    let mut world2 = TestWorld::new().with((0, 1, 0), top);
    let doubled = state_for_placement(slab, &world2, (0, 1, 0), &c).unwrap();
    assert_eq!(doubled.get(Prop::Type), Some(Value::Double));
    assert!(!doubled.is_waterlogged());
    world2.put((0, 2, 0), stone());
    assert_eq!(update_shape(doubled, &world2, (0, 1, 0), Facing::Up, stone()), None);
}

#[test]
fn stairs_half_shape_and_corner_connection() {
    let s = state_by_name();
    let stair = sid(&s, "minecraft:oak_stairs[facing=north,half=bottom,shape=straight,waterlogged=false]");
    let world = TestWorld::new().with((0, 0, 0), stone());
    let c = PlacementContext { hit_face: Facing::Up, player_facing: Facing::West, click: (0.5, 0.2, 0.5), ..ctx(Facing::Up, Facing::West) };
    let placed = state_for_placement(stair, &world, (0, 1, 0), &c).unwrap();
    assert_eq!(placed.get(Prop::Facing), Some(Value::West));
    assert_eq!(placed.get(Prop::Half), Some(Value::Bottom));
    assert_eq!(placed.get(Prop::Shape), Some(Value::Straight));

    // Stair facing west at (0,1,-1) (north of north-facing stair at (0,1,0))
    // creates an OUTER_LEFT corner on the north-facing stair.
    let west = sid(&s, "minecraft:oak_stairs[facing=west,half=bottom,shape=straight,waterlogged=false]");
    let world2 = TestWorld::new()
        .with((0, 1, -1), west)
        .with((0, 0, 0), stone());
    let corner = state_for_placement(stair, &world2, (0, 1, 0), &ctx(Facing::Up, Facing::North)).unwrap();
    assert_eq!(corner.get(Prop::Shape), Some(Value::OuterLeft));
    assert_eq!(update_shape(corner, &world2, (0, 1, 0), Facing::North, west), None);
    let straight = update_shape(corner, &TestWorld::new(), (0, 1, 0), Facing::North, BlockState::AIR).unwrap();
    assert_eq!(straight.get(Prop::Shape), Some(Value::Straight));
}

#[test]
fn wall_fence_and_pane_connections_follow_neighbours() {
    let s = state_by_name();
    let wall = sid(&s, "minecraft:cobblestone_wall[east=none,north=none,south=none,up=false,waterlogged=false,west=none]");
    let world = TestWorld::new()
        .with((0, 1, 0), stone())
        .with((0, 1, -1), stone());
    let placed = state_for_placement(wall, &world, (0, 1, 0), &ctx(Facing::Up, Facing::North)).unwrap();
    assert_eq!(placed.get(Prop::North), Some(Value::Tall));
    assert_eq!(placed.get(Prop::Up), Some(Value::False));

    let fence = sid(&s, "minecraft:oak_fence[east=false,north=false,south=false,waterlogged=false,west=false]");
    let f = state_for_placement(fence, &world, (0, 1, 0), &ctx(Facing::Up, Facing::North)).unwrap();
    assert_eq!(f.get(Prop::North), Some(Value::True));
    let changed = update_shape(f, &TestWorld::new(), (0, 1, 0), Facing::North, BlockState::AIR).unwrap();
    assert_eq!(changed.get(Prop::North), Some(Value::False));

    let bars = sid(&s, "minecraft:iron_bars[east=false,north=false,south=false,waterlogged=false,west=false]");
    let b = state_for_placement(bars, &world, (0, 1, 0), &ctx(Facing::Up, Facing::North)).unwrap();
    assert_eq!(b.get(Prop::North), Some(Value::True));
    let b2 = update_shape(b, &TestWorld::new(), (0, 1, 0), Facing::North, BlockState::AIR).unwrap();
    assert_eq!(b2.get(Prop::North), Some(Value::False));
}

#[test]
fn door_placement_hinge_survival_and_two_part_update() {
    let s = state_by_name();
    let door = sid(&s, "minecraft:oak_door[facing=north,half=lower,hinge=left,open=false,powered=false]");
    let world = TestWorld::new().with((0, 0, 0), stone());
    let c = ctx(Facing::Up, Facing::South);
    let placed = state_for_placement(door, &world, (0, 1, 0), &c).unwrap();
    assert_eq!(placed.get(Prop::Facing), Some(Value::South));
    assert_eq!(placed.get(Prop::Half), Some(Value::Lower));
    assert_eq!(placed.get(Prop::Open), Some(Value::False));
    assert!(can_survive(placed, &world, (0, 1, 0)));
    assert!(!can_survive(placed, &TestWorld::new(), (0, 1, 0)));

    let upper = placed.with(Prop::Half, Value::Upper);
    assert!(!can_survive(upper, &world, (0, 2, 0)));
    assert!(can_survive(upper, &TestWorld::new().with((0, 1, 0), placed), (0, 2, 0)));
    // Removing the lower half breaks the upper half.
    assert_eq!(
        update_shape(upper, &TestWorld::new(), (0, 2, 0), Facing::Down, BlockState::AIR),
        Some(BlockState::AIR)
    );
    // Mirror flips hinge side; rotate only changes facing.
    let mirrored = mirror(placed, Axis::X);
    assert_eq!(mirrored.get(Prop::Facing), Some(Value::North));
    assert_ne!(mirrored.get(Prop::Hinge), placed.get(Prop::Hinge));
    assert_eq!(rotate(placed, Rotation::Clockwise90).get(Prop::Facing), Some(Value::West));
}

#[test]
fn trapdoor_half_facing_and_waterlogging() {
    let s = state_by_name();
    let td = sid(&s, "minecraft:oak_trapdoor[facing=north,half=bottom,open=false,powered=false,waterlogged=false]");
    let world = TestWorld::new().with((0, 0, 0), stone());
    let c = PlacementContext { hit_face: Facing::North, player_facing: Facing::South, click: (0.5, 0.7, 0.5), in_water_source: true, ..ctx(Facing::North, Facing::South) };
    let placed = state_for_placement(td, &world, (0, 1, 0), &c).unwrap();
    assert_eq!(placed.get(Prop::Half), Some(Value::Top));
    assert_eq!(placed.get(Prop::Facing), Some(Value::North));
    assert!(placed.is_waterlogged());
}

#[test]
fn attachments_and_supports_match_vanilla() {
    let s = state_by_name();
    let stone_state = stone();
    let ground = TestWorld::new().with((0, 0, 0), stone_state);
    let empty = TestWorld::new();

    let torch = sid(&s, "minecraft:torch");
    assert!(can_survive(torch, &ground, (0, 1, 0)));
    assert!(!can_survive(torch, &empty, (0, 1, 0)));

    let ladder = sid(&s, "minecraft:ladder[facing=north,waterlogged=false]");
    let wall = TestWorld::new().with((0, 1, 1), stone_state);
    assert!(can_survive(ladder, &wall, (0, 1, 0)));
    assert!(!can_survive(ladder, &empty, (0, 1, 0)));
    assert_eq!(
        update_shape(ladder, &TestWorld::new(), (0, 1, 0), Facing::South, BlockState::AIR),
        Some(BlockState::AIR)
    );

    let wall_torch = sid(&s, "minecraft:wall_torch[facing=north]");
    assert!(can_survive(wall_torch, &wall, (0, 1, 0)));
    assert!(!can_survive(wall_torch, &ground, (0, 1, 0)));

    let torch_placed = state_for_placement(wall_torch, &wall, (0, 1, 0), &ctx(Facing::South, Facing::North)).unwrap();
    assert_eq!(torch_placed.get(Prop::Facing), Some(Value::North));

    let redstone_wire = sid(&s, "minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]");
    assert!(can_survive(redstone_wire, &ground, (0, 1, 0)));
    assert!(!can_survive(redstone_wire, &empty, (0, 1, 0)));

    let rail = sid(&s, "minecraft:rail[shape=north_south,waterlogged=false]");
    assert!(can_survive(rail, &ground, (0, 1, 0)));
    assert!(!can_survive(rail, &empty, (0, 1, 0)));

    let pressure_plate = sid(&s, "minecraft:stone_pressure_plate[powered=false]");
    assert!(can_survive(pressure_plate, &ground, (0, 1, 0)));
    assert!(!can_survive(pressure_plate, &empty, (0, 1, 0)));

    let cactus = sid(&s, "minecraft:cactus[age=0]");
    assert!(can_survive(cactus, &ground, (0, 1, 0)));
    assert!(!can_survive(cactus, &empty, (0, 1, 0)));
    let cactus_blocked = TestWorld::new().with((0, 0, 0), stone_state).with((1, 1, 0), stone_state);
    assert!(!can_survive(cactus, &cactus_blocked, (0, 1, 0)));

    let sand = sid(&s, "minecraft:sand");
    // FallingBlock.canSurvive is vanilla base `true`; falling is scheduled by updateShape.
    assert!(can_survive(sand, &empty, (0, 1, 0)));
    assert_eq!(update_shape_with_flags(sand, &empty, (0, 1, 0), Facing::Down, BlockState::AIR), UpdateResult::UNCHANGED);
}

#[test]
fn rail_chest_and_repeater_placement() {
    let s = state_by_name();
    let world = TestWorld::new().with((0, 0, 0), stone());
    let rail = sid(&s, "minecraft:rail[shape=north_south,waterlogged=false]");
    let r = state_for_placement(rail, &world, (0, 1, 0), &ctx(Facing::Up, Facing::East)).unwrap();
    assert_eq!(r.get(Prop::Shape), Some(Value::EastWest));

    let chest = sid(&s, "minecraft:chest[facing=north,type=single,waterlogged=false]");
    let c = state_for_placement(chest, &world, (0, 1, 0), &ctx(Facing::Up, Facing::South)).unwrap();
    assert_eq!(c.get(Prop::Facing), Some(Value::North));
    assert_eq!(c.get(Prop::Type), Some(Value::Single));

    let mut world2 = TestWorld::new()
        .with((0, 0, 0), stone())
        .with((1, 1, 0), c);
    let paired = state_for_placement(chest, &world2, (0, 1, 0), &ctx(Facing::Up, Facing::South)).unwrap();
    assert_ne!(paired.get(Prop::Type), Some(Value::Single));
    world2.put((0, 1, 0), paired);
    let updated = update_shape(paired, &world2, (0, 1, 0), Facing::East, c).unwrap();
    assert_eq!(updated.get(Prop::Type), Some(Value::Single));

    let repeater = sid(&s, "minecraft:repeater[delay=1,facing=north,locked=false,powered=false]");
    let rep = state_for_placement(repeater, &world, (0, 1, 0), &ctx(Facing::Up, Facing::West)).unwrap();
    assert_eq!(rep.get(Prop::Facing), Some(Value::West));
    assert_eq!(rep.get(Prop::Delay), Some(Value::V1));
}

#[test]
fn rotation_and_mirror_of_orientation_families() {
    let s = state_by_name();
    // Facing-only family (furnace)
    let furnace = sid(&s, "minecraft:furnace[facing=north,lit=false]");
    assert_eq!(rotate(furnace, Rotation::Clockwise90).get(Prop::Facing), Some(Value::East));
    assert_eq!(mirror(furnace, Axis::X).get(Prop::Facing), Some(Value::South));
    assert_eq!(mirror(furnace, Axis::Z).get(Prop::Facing), Some(Value::North));

    // Axis pillar: rotation swaps X/Z; mirror is identity (RotatedPillarBlock).
    let log = sid(&s, "minecraft:oak_log[axis=x]");
    assert_eq!(rotate(log, Rotation::Clockwise90).get(Prop::Axis), Some(Value::Z));
    assert_eq!(rotate(log, Rotation::Clockwise180).get(Prop::Axis), Some(Value::Z));
    assert_eq!(rotate(log, Rotation::None), log);
    assert_eq!(mirror(log, Axis::X), log);

    // Wall connections rotate/mirror.
    let wall = sid(&s, "minecraft:cobblestone_wall[east=tall,north=none,south=none,up=false,waterlogged=false,west=none]");
    let rw = rotate(wall, Rotation::Clockwise90);
    assert_eq!(rw.get(Prop::South), Some(Value::Tall));
    assert_eq!(mirror(wall, Axis::Z).get(Prop::West), Some(Value::Tall));

    // 16-way rotation (sign / skull / banner).
    let banner = sid(&s, "minecraft:white_banner[rotation=0]");
    assert_eq!(rotate(banner, Rotation::Clockwise90).get(Prop::Rotation), Some(Value::V4));
    assert_eq!(mirror(banner, Axis::Z), banner);
    assert_eq!(mirror(rotate(banner, Rotation::Clockwise90), Axis::X).get(Prop::Rotation), Some(Value::V12));

    // Stairs mirror swaps inner/outer left/right only on relevant axis.
    let inner = sid(&s, "minecraft:oak_stairs[facing=north,half=bottom,shape=inner_left,waterlogged=false]");
    assert_eq!(mirror(inner, Axis::X).get(Prop::Shape), Some(Value::InnerRight));
    assert_eq!(mirror(inner, Axis::Z).get(Prop::Shape), Some(Value::InnerLeft));
}

#[test]
fn tall_plants_leaves_and_double_plant_updates() {
    let s = state_by_name();
    let world = TestWorld::new().with((0, 0, 0), stone());
    let lower = sid(&s, "minecraft:sunflower[half=lower]");
    let upper = lower.with(Prop::Half, Value::Upper);
    let placed = state_for_placement(lower, &world, (0, 1, 0), &ctx(Facing::Up, Facing::North)).unwrap();
    assert_eq!(placed.get(Prop::Half), Some(Value::Lower));
    assert!(can_survive(placed, &world, (0, 1, 0)));
    assert!(!can_survive(upper, &world, (0, 2, 0)));
    assert!(can_survive(upper, &TestWorld::new().with((0, 1, 0), placed), (0, 2, 0)));
    assert_eq!(
        update_shape(upper, &TestWorld::new(), (0, 2, 0), Facing::Down, BlockState::AIR),
        Some(BlockState::AIR)
    );
}

#[test]
fn block_item_placement_differs_from_block_state_for_placement() {
    let s = state_by_name();
    let torch = sid(&s, "minecraft:torch");
    let wall_torch = sid(&s, "minecraft:wall_torch[facing=north]");

    // Block.getStateForPlacement on the standing torch keeps its own kind.
    let ground = TestWorld::new().with((0, 0, 0), stone());
    assert_eq!(state_for_placement(torch, &ground, (0, 1, 0), &ctx(Facing::Up, Facing::North)), Some(torch));

    // StandingAndWallBlockItem.getPlacementState chooses the wall variant when
    // the nearest looking direction is horizontal and the wall can support it.
    let wall = TestWorld::new().with((0, 1, 1), stone());
    let item_state = place_block_item_state(torch, &wall, (0, 1, 0), &ctx(Facing::South, Facing::North)).unwrap();
    assert_eq!(item_state.kind(), wall_torch.kind());
    assert_eq!(item_state.get(Prop::Facing), Some(Value::North));
    assert_eq!(place_block_item_state(torch, &ground, (0, 1, 0), &ctx(Facing::Up, Facing::North)), Some(torch));
    assert_eq!(place_block_item_state(torch, &TestWorld::new(), (0, 1, 0), &ctx(Facing::Up, Facing::North)), None);

    // ScaffoldingBlockItem.mustSurvive() = false: canPlace skips canSurvive.
    let scaffolding = sid(&s, "minecraft:scaffolding[bottom=true,distance=0,waterlogged=false]");
    assert!(!can_survive(scaffolding, &TestWorld::new(), (0, 1, 0)));
    assert!(place_block_item_state(scaffolding, &TestWorld::new(), (0, 1, 0), &ctx(Facing::Up, Facing::North)).is_some());
}

#[test]
fn hanging_attachments_require_ceiling_support() {
    let s = state_by_name();
    let hanging_roots = sid(&s, "minecraft:hanging_roots[waterlogged=false]");
    let ceiling = TestWorld::new().with((0, 2, 0), stone());
    assert!(can_survive(hanging_roots, &ceiling, (0, 1, 0)));
    assert!(!can_survive(hanging_roots, &TestWorld::new(), (0, 1, 0)));
    assert_eq!(
        update_shape(hanging_roots, &TestWorld::new(), (0, 1, 0), Facing::Up, BlockState::AIR),
        Some(BlockState::AIR)
    );

    let lantern = sid(&s, "minecraft:lantern[hanging=true,waterlogged=false]");
    assert!(can_survive(lantern, &ceiling, (0, 1, 0)));
    let standing = lantern.with(Prop::Hanging, Value::False);
    let floor = TestWorld::new().with((0, 0, 0), stone());
    assert!(can_survive(standing, &floor, (0, 1, 0)));
    assert!(!can_survive(standing, &ceiling, (0, 1, 0)));
}
