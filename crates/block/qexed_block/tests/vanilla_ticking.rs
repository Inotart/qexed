use std::collections::HashMap;

use qexed_block::behavior::ticking::{
    CLASSIFICATION_COVERS_ALL, FAMILY_BY_KIND, PathKind, ParticleKind, TickEnv, TickFamily,
    VanillaTicking, verify_classification,
};
use qexed_block::generated::BLOCK_FIRST_STATE;
use qexed_block::traits::{BlockWorldView, UpdateFlags};
use qexed_block::generated::int_to_value;
use qexed_block::{BlockKind, BlockState, BLOCK_COUNT, Prop, Value};

#[derive(Default)]
struct TestWorld {
    blocks: HashMap<(i32, i32, i32), u32>,
    scheduled: Vec<((i32, i32, i32), u32)>,
    sets: usize,
}

impl TestWorld {
    fn new() -> Self { Self::default() }

    fn put(&mut self, pos: (i32, i32, i32), state: BlockState) {
        self.blocks.insert(pos, state.to_id());
    }

    fn state(&self, pos: (i32, i32, i32)) -> BlockState {
        BlockState(self.get_state(pos))
    }

    fn kind(&self, pos: (i32, i32, i32)) -> BlockKind {
        self.state(pos).kind()
    }
}

impl BlockWorldView for TestWorld {
    fn get_state(&self, pos: (i32, i32, i32)) -> u32 {
        self.blocks.get(&pos).copied().unwrap_or(0)
    }

    fn set_state(&mut self, pos: (i32, i32, i32), state: u32, _flags: UpdateFlags) -> bool {
        self.sets += 1;
        if state == 0 {
            self.blocks.remove(&pos);
        } else {
            self.blocks.insert(pos, state);
        }
        true
    }

    fn schedule_tick(&mut self, pos: (i32, i32, i32), delay: u32) {
        self.scheduled.push((pos, delay));
    }
}

fn block(kind: BlockKind) -> BlockState {
    BlockState(kind.first_state_id())
}

fn int_state(kind: BlockKind, prop: Prop, value: u8) -> BlockState {
    block(kind).with(prop, int_to_value(value))
}

const P: (i32, i32, i32) = (0, 0, 0);

fn bright_env() -> TickEnv {
    TickEnv::default()
}

fn find_changed<F>(
    world: &mut TestWorld,
    ticking: &VanillaTicking,
    pos: (i32, i32, i32),
    state: BlockState,
    mut pred: F,
) -> (u64, qexed_block::behavior::ticking::TickOutcome)
where
    F: FnMut(&TestWorld, &qexed_block::behavior::ticking::TickOutcome) -> bool,
{
    for seed in 0..20_000u64 {
        let outcome = ticking.random_tick_state(world, pos, state, seed);
        if pred(world, &outcome) {
            return (seed, outcome);
        }
    }
    panic!("no seed produced the expected random tick for {:?}", state.kind());
}

#[test]
fn classification_covers_all_1311_kinds() {
    assert!(CLASSIFICATION_COVERS_ALL);
    assert!(verify_classification());
    assert_eq!(FAMILY_BY_KIND.len(), BLOCK_COUNT);
    assert_eq!(BLOCK_COUNT, 1311);
    assert_eq!(BLOCK_FIRST_STATE.len(), BLOCK_COUNT);

    for i in 0..BLOCK_COUNT {
        let kind = BlockKind::from_state_id(BLOCK_FIRST_STATE[i]);
        let family = TickFamily::of(kind);
        assert_eq!(FAMILY_BY_KIND[kind as usize], family, "{kind:?}");
        assert!((family as u8) <= (TickFamily::WaxedCopper as u8), "{kind:?}");
    }

    // Spot-check representative assignments across vanilla class families.
    let expect = [
        (BlockKind::Wheat, TickFamily::Crop),
        (BlockKind::TorchflowerCrop, TickFamily::Crop),
        (BlockKind::PitcherCrop, TickFamily::Crop),
        (BlockKind::PumpkinStem, TickFamily::Stem),
        (BlockKind::OakSapling, TickFamily::Sapling),
        (BlockKind::MangrovePropagule, TickFamily::MangrovePropagule),
        (BlockKind::OakLeaves, TickFamily::Leaves),
        (BlockKind::GrassBlock, TickFamily::GrassSpreading),
        (BlockKind::Podzol, TickFamily::GrassSpreading),
        (BlockKind::CrimsonNylium, TickFamily::Nylium),
        (BlockKind::Farmland, TickFamily::Farmland),
        (BlockKind::Snow, TickFamily::SnowLayer),
        (BlockKind::Ice, TickFamily::Ice),
        (BlockKind::FrostedIce, TickFamily::FrostedIce),
        (BlockKind::Fire, TickFamily::Fire),
        (BlockKind::SoulFire, TickFamily::SoulFire),
        (BlockKind::Tnt, TickFamily::Tnt),
        (BlockKind::RespawnAnchor, TickFamily::RespawnAnchor),
        (BlockKind::CopperBlock, TickFamily::CopperWeathering),
        (BlockKind::WaxedCopperBlock, TickFamily::WaxedCopper),
        (BlockKind::Composter, TickFamily::Composter),
        (BlockKind::Beehive, TickFamily::Beehive),
        (BlockKind::Sculk, TickFamily::Sculk),
        (BlockKind::PaleHangingMoss, TickFamily::HangingMoss),
        (BlockKind::PaleMossBlock, TickFamily::MossSpread),
        (BlockKind::DriedGhast, TickFamily::DriedGhast),
        (BlockKind::OpenEyeblossom, TickFamily::Eyeblossom),
        (BlockKind::NetherPortal, TickFamily::NetherPortal),
    ];
    for (kind, family) in expect {
        assert_eq!(TickFamily::of(kind), family, "{kind:?}");
    }
}

#[test]
fn wheat_grows_on_hydrated_farmland_in_light_only() {
    let ticking = VanillaTicking::new(bright_env());
    let wheat = block(BlockKind::Wheat);
    let mut world = TestWorld::new();
    world.put((0, -1, 0), int_state(BlockKind::Farmland, Prop::Moisture, 7));
    world.put(P, wheat);

    let (_seed, outcome) = find_changed(&mut world, &ticking, P, wheat, |w, o| {
        o.changed && w.state(P).get(Prop::Age) == Some(Value::V1)
    });
    assert!(outcome.changed);
    assert_eq!(world.state(P).get(Prop::Age), Some(Value::V1));

    // Darkness (raw brightness < 9) blocks CropBlock.randomTick.
    let dark = VanillaTicking::new(
        TickEnv::default().with_sky_light(0).with_block_light(0).with_above_light(0),
    );
    let mut dark_world = TestWorld::new();
    dark_world.put((0, -1, 0), int_state(BlockKind::Farmland, Prop::Moisture, 7));
    dark_world.put(P, wheat);
    for seed in 0..500 {
        let outcome = dark.random_tick_state(&mut dark_world, P, wheat, seed);
        assert!(!outcome.changed);
    }
    assert_eq!(dark_world.state(P), wheat);
}

#[test]
fn torchflower_crop_matures_into_torchflower() {
    let ticking = VanillaTicking::new(bright_env());
    let crop0 = block(BlockKind::TorchflowerCrop);
    let mut world = TestWorld::new();
    world.put((0, -1, 0), int_state(BlockKind::Farmland, Prop::Moisture, 7));
    world.put(P, crop0);

    find_changed(&mut world, &ticking, P, crop0, |w, o| {
        o.changed && w.state(P).get(Prop::Age) == Some(Value::V1)
    });
    let crop1 = world.state(P);

    let mut world2 = TestWorld::new();
    world2.put((0, -1, 0), int_state(BlockKind::Farmland, Prop::Moisture, 7));
    world2.put(P, crop1);
    find_changed(&mut world2, &ticking, P, crop1, |w, o| {
        o.changed && w.kind(P) == BlockKind::Torchflower
    });
    assert_eq!(world2.kind(P), BlockKind::Torchflower);
}

#[test]
fn beetroot_and_pitcher_crop_advance_by_stage() {
    let ticking = VanillaTicking::new(bright_env());
    let beet = block(BlockKind::Beetroots);
    let mut world = TestWorld::new();
    world.put((0, -1, 0), int_state(BlockKind::Farmland, Prop::Moisture, 7));
    world.put(P, beet);
    find_changed(&mut world, &ticking, P, beet, |w, o| {
        o.changed && w.state(P).get(Prop::Age) == Some(Value::V1)
    });

    let pitcher = block(BlockKind::PitcherCrop);
    let mut world2 = TestWorld::new();
    world2.put((0, -1, 0), int_state(BlockKind::Farmland, Prop::Moisture, 7));
    world2.put(P, pitcher);
    world2.put((0, 1, 0), block(BlockKind::Air));
    find_changed(&mut world2, &ticking, P, pitcher, |w, o| {
        o.changed && w.state(P).get(Prop::Age) == Some(Value::V1)
    });
}

#[test]
fn sapling_random_tick_and_bonemeal_request_tree_growth() {
    let ticking = VanillaTicking::new(TickEnv::default().with_above_light(9));
    let sapling = block(BlockKind::OakSapling);
    let mut world = TestWorld::new();
    world.put(P, sapling);
    let (_seed, outcome) = find_changed(&mut world, &ticking, P, sapling, |_, o| {
        o.tree_growth.is_some()
    });
    assert_eq!(outcome.tree_growth, Some(BlockKind::OakSapling));

    // Bone meal on a sapling uses the vanilla 0.45 success roll.
    let mut world2 = TestWorld::new();
    world2.put(P, sapling);
    let mut success = false;
    for seed in 0..200 {
        let out = ticking.perform_bonemeal(&mut world2, P, sapling, seed);
        if out.changed {
            assert_eq!(out.tree_growth, Some(BlockKind::OakSapling));
            assert!(out.particles.iter().any(|p| p.kind == ParticleKind::BoneMeal));
            success = true;
            break;
        }
    }
    assert!(success);
}

#[test]
fn leaves_decay_only_when_distance_is_seven_and_not_persistent() {
    let ticking = VanillaTicking::default();
    let decaying = block(BlockKind::OakLeaves)
        .with(Prop::Distance, Value::V7)
        .with(Prop::Persistent, Value::False);
    let mut world = TestWorld::new();
    world.put(P, decaying);
    let outcome = ticking.random_tick_state(&mut world, P, decaying, 7);
    assert!(outcome.changed);
    assert_eq!(world.kind(P), BlockKind::Air);
    assert!(outcome.particles.iter().any(|p| p.kind == ParticleKind::Leaf));

    let persistent = block(BlockKind::OakLeaves)
        .with(Prop::Distance, Value::V7)
        .with(Prop::Persistent, Value::True);
    let mut world2 = TestWorld::new();
    world2.put(P, persistent);
    let out2 = ticking.random_tick_state(&mut world2, P, persistent, 7);
    assert!(!out2.changed);
    assert_eq!(world2.kind(P), BlockKind::OakLeaves);

    let close = block(BlockKind::OakLeaves)
        .with(Prop::Distance, Value::V6)
        .with(Prop::Persistent, Value::False);
    let mut world3 = TestWorld::new();
    world3.put(P, close);
    let out3 = ticking.random_tick_state(&mut world3, P, close, 7);
    assert!(!out3.changed);
    assert_eq!(world3.kind(P), BlockKind::OakLeaves);
}

#[test]
fn grass_spreads_to_dirt_and_reverts_when_covered() {
    let ticking = VanillaTicking::new(bright_env());
    let grass = block(BlockKind::GrassBlock);
    let mut world = TestWorld::new();
    // Surround with dirt so any of the four attempts can land on a valid target.
    for dx in -1..=1 {
        for dz in -1..=1 {
            for dy in -3..=3 {
                let pos = (dx, dy, dz);
                if pos == P {
                    world.put(P, grass);
                } else if pos.1 == 0 && (dx != 0 || dz != 0) {
                    world.put(pos, block(BlockKind::Dirt));
                }
            }
        }
    }
    let (_seed, outcome) = find_changed(&mut world, &ticking, P, grass, |w, o| {
        o.changed && (-1..=1).any(|dx| (-1..=1).any(|dz| {
            (dx != 0 || dz != 0) && w.kind((dx, 0, dz)) == BlockKind::GrassBlock
        }))
    });
    assert!(outcome.changed);

    // Covered grass reverts to dirt without needing light.
    let dark = VanillaTicking::new(
        TickEnv::default().with_sky_light(0).with_block_light(0).with_above_light(0),
    );
    let mut covered = TestWorld::new();
    covered.put(P, grass);
    covered.put((0, 1, 0), block(BlockKind::Stone));
    let out = dark.random_tick_state(&mut covered, P, grass, 0);
    assert!(out.changed);
    assert_eq!(covered.kind(P), BlockKind::Dirt);
}

#[test]
fn ice_and_snow_melt_at_block_light_twelve() {
    let ice = block(BlockKind::Ice);
    let mut world = TestWorld::new();
    world.put(P, ice);
    let lit = VanillaTicking::new(TickEnv::default().with_block_light(12));
    let out = lit.random_tick_state(&mut world, P, ice, 0);
    assert!(out.changed);
    assert_eq!(world.kind(P), BlockKind::Water);

    let mut world2 = TestWorld::new();
    world2.put(P, ice);
    let dim = VanillaTicking::new(TickEnv::default().with_block_light(11));
    let out2 = dim.random_tick_state(&mut world2, P, ice, 0);
    assert!(!out2.changed);
    assert_eq!(world2.kind(P), BlockKind::Ice);

    let snow = int_state(BlockKind::Snow, Prop::Layers, 1);
    let mut world3 = TestWorld::new();
    world3.put(P, snow);
    let out3 = lit.random_tick_state(&mut world3, P, snow, 0);
    assert!(out3.changed);
    assert_eq!(world3.kind(P), BlockKind::Air);
}

#[test]
fn farmland_hydrates_and_dries() {
    let ticking = VanillaTicking::default();
    let dry = int_state(BlockKind::Farmland, Prop::Moisture, 0);
    let mut near = TestWorld::new();
    near.put(P, dry);
    near.put((3, 0, 0), block(BlockKind::Water));
    near.put((0, 1, 0), block(BlockKind::Wheat));
    let out = ticking.random_tick_state(&mut near, P, dry, 0);
    assert!(out.changed);
    assert_eq!(near.state(P).get(Prop::Moisture), Some(Value::V7));

    let moist = int_state(BlockKind::Farmland, Prop::Moisture, 5);
    let mut far = TestWorld::new();
    far.put(P, moist);
    far.put((0, 1, 0), block(BlockKind::Wheat));
    let out2 = ticking.random_tick_state(&mut far, P, moist, 0);
    assert!(out2.changed);
    assert_eq!(far.state(P).get(Prop::Moisture), Some(Value::V4));

    // Bare dry farmland without water or a crop reverts to dirt.
    let mut bare = TestWorld::new();
    bare.put(P, dry);
    let out3 = ticking.random_tick_state(&mut bare, P, dry, 0);
    assert!(out3.changed);
    assert_eq!(bare.kind(P), BlockKind::Dirt);
}

#[test]
fn bonemeal_age_increase_matches_vanilla_overrides() {
    for seed in 0..64 {
        let wheat = VanillaTicking::bonemeal_age_increase(BlockKind::Wheat, seed);
        assert!((2..=5).contains(&wheat));
        let carrot = VanillaTicking::bonemeal_age_increase(BlockKind::Carrots, seed);
        assert!((2..=5).contains(&carrot));
        let beet = VanillaTicking::bonemeal_age_increase(BlockKind::Beetroots, seed);
        assert!(beet <= 1);
        assert_eq!(VanillaTicking::bonemeal_age_increase(BlockKind::TorchflowerCrop, seed), 1);
        assert_eq!(VanillaTicking::bonemeal_age_increase(BlockKind::PitcherCrop, seed), 1);
        assert_eq!(VanillaTicking::bonemeal_age_increase(BlockKind::Stone, seed), 0);
    }
}

#[test]
fn bonemeal_grows_crops_sweet_berries_cocoa_and_torchflower() {
    let ticking = VanillaTicking::new(bright_env());
    let wheat = block(BlockKind::Wheat);
    let mut world = TestWorld::new();
    world.put(P, wheat);
    let out = ticking.perform_bonemeal(&mut world, P, wheat, 0);
    assert!(out.changed);
    let age = world.state(P).get(Prop::Age).and_then(Value::as_u8).unwrap();
    assert!((2..=5).contains(&age), "wheat age after bone meal = {age}");
    assert!(out.particles.iter().any(|p| p.kind == ParticleKind::BoneMeal));

    let berry = block(BlockKind::SweetBerryBush);
    let mut berry_world = TestWorld::new();
    berry_world.put(P, berry);
    let bout = ticking.perform_bonemeal(&mut berry_world, P, berry, 0);
    assert!(bout.changed);
    assert_eq!(berry_world.state(P).get(Prop::Age), Some(Value::V1));

    let cocoa = block(BlockKind::Cocoa);
    let mut cocoa_world = TestWorld::new();
    cocoa_world.put(P, cocoa);
    let cout = ticking.perform_bonemeal(&mut cocoa_world, P, cocoa, 0);
    assert!(cout.changed);
    assert_eq!(cocoa_world.state(P).get(Prop::Age), Some(Value::V1));

    let tf0 = block(BlockKind::TorchflowerCrop);
    let mut tf_world = TestWorld::new();
    tf_world.put(P, tf0);
    ticking.perform_bonemeal(&mut tf_world, P, tf0, 0);
    assert_eq!(tf_world.state(P).get(Prop::Age), Some(Value::V1));
    let tf1 = tf_world.state(P);
    ticking.perform_bonemeal(&mut tf_world, P, tf1, 0);
    assert_eq!(tf_world.kind(P), BlockKind::Torchflower);
}

#[test]
fn bonemeal_spread_and_structural_plants() {
    let ticking = VanillaTicking::new(bright_env());

    // Short grass -> double tall grass.
    let grass = block(BlockKind::ShortGrass);
    let mut w = TestWorld::new();
    w.put(P, grass);
    w.put((0, -1, 0), block(BlockKind::GrassBlock));
    let out = ticking.perform_bonemeal(&mut w, P, grass, 0);
    assert!(out.changed);
    assert_eq!(w.kind(P), BlockKind::TallGrass);
    assert_eq!(w.state(P).get(Prop::Half), Some(Value::Lower));
    assert_eq!(w.kind((0, 1, 0)), BlockKind::TallGrass);
    assert_eq!(w.state((0, 1, 0)).get(Prop::Half), Some(Value::Upper));

    // Fern -> large fern.
    let fern = block(BlockKind::Fern);
    let mut wf = TestWorld::new();
    wf.put(P, fern);
    let fout = ticking.perform_bonemeal(&mut wf, P, fern, 0);
    assert!(fout.changed);
    assert_eq!(wf.kind(P), BlockKind::LargeFern);
    assert_eq!(wf.kind((0, 1, 0)), BlockKind::LargeFern);

    // Seagrass -> tall seagrass when water is above.
    let seagrass = block(BlockKind::Seagrass);
    let mut ws = TestWorld::new();
    ws.put(P, seagrass);
    ws.put((0, 1, 0), block(BlockKind::Water));
    let sout = ticking.perform_bonemeal(&mut ws, P, seagrass, 0);
    assert!(sout.changed);
    assert_eq!(ws.kind(P), BlockKind::TallSeagrass);
    assert_eq!(ws.state(P).get(Prop::Half), Some(Value::Lower));
    assert_eq!(ws.kind((0, 1, 0)), BlockKind::TallSeagrass);
    assert_eq!(ws.state((0, 1, 0)).get(Prop::Half), Some(Value::Upper));

    // Pale hanging moss grows downward.
    let top = (0, 3, 0);
    let moss = block(BlockKind::PaleHangingMoss).with(Prop::Tip, Value::True);
    let mut wm = TestWorld::new();
    wm.put(top, moss);
    wm.put((0, 4, 0), block(BlockKind::PaleOakLeaves));
    let mout = ticking.perform_bonemeal(&mut wm, top, moss, 0);
    assert!(mout.changed);
    assert_eq!(wm.kind((0, 2, 0)), BlockKind::PaleHangingMoss);
    assert_eq!(wm.state((0, 2, 0)).get(Prop::Tip), Some(Value::True));
    assert_eq!(wm.state(top).get(Prop::Tip), Some(Value::False));

    // Cave vines get berries.
    let vines = block(BlockKind::CaveVines).with(Prop::Berries, Value::False);
    let mut wc = TestWorld::new();
    wc.put(P, vines);
    let cout = ticking.perform_bonemeal(&mut wc, P, vines, 0);
    assert!(cout.changed);
    assert_eq!(wc.state(P).get(Prop::Berries), Some(Value::True));

    // Azalea requests tree growth on a successful 0.45 roll.
    let azalea = block(BlockKind::Azalea);
    let mut wa = TestWorld::new();
    wa.put(P, azalea);
    let mut ok = false;
    for seed in 0..200 {
        let out = ticking.perform_bonemeal(&mut wa, P, azalea, seed);
        if out.changed {
            assert_eq!(out.tree_growth, Some(BlockKind::Azalea));
            ok = true;
            break;
        }
    }
    assert!(ok);
}

#[test]
fn bonemeal_plan_matches_self_growth() {
    let ticking = VanillaTicking::new(bright_env());
    let wheat = block(BlockKind::Wheat);
    let plan = ticking.plan_bonemeal(wheat, P, 42);
    assert!(plan.changed);
    // Plan uses a deterministic RNG stream; age must still be a legal 2..=5 advance.
    let planned = plan.changes[0].1;
    let age = planned.get(Prop::Age).and_then(Value::as_u8).unwrap();
    assert!((2..=5).contains(&age), "planned age = {age}");
    assert!(!ticking.is_bonemeal_success(block(BlockKind::Stone), P));
    assert!(ticking.is_bonemeal_success(wheat, P));
}

#[test]
fn scheduled_ticks_progress_vanilla_state_machines() {
    let ticking = VanillaTicking::new(bright_env());

    let tnt = block(BlockKind::Tnt);
    let mut w = TestWorld::new();
    w.put(P, tnt);
    let out = ticking.scheduled_tick_state(&mut w, P, tnt, 80);
    assert!(out.exploded && out.changed);
    assert_eq!(w.kind(P), BlockKind::Air);

    let composter = int_state(BlockKind::Composter, Prop::Level, 7);
    let mut wc = TestWorld::new();
    wc.put(P, composter);
    let cout = ticking.scheduled_tick_state(&mut wc, P, composter, 1);
    assert!(cout.changed);
    assert_eq!(wc.state(P).get(Prop::Level), Some(Value::V8));
    assert!(cout.sounds.iter().any(|s| s.id.contains("composter.ready")));

    let sensor = block(BlockKind::SculkSensor)
        .with(Prop::SculkSensorPhase, Value::Active);
    let mut ws = TestWorld::new();
    ws.put(P, sensor);
    let sout = ticking.scheduled_tick_state(&mut ws, P, sensor, 30);
    assert!(sout.changed);
    assert_eq!(ws.state(P).get(Prop::SculkSensorPhase), Some(Value::Cooldown));
    assert_eq!(sout.scheduled, vec![200]);

    let snow = int_state(BlockKind::Snow, Prop::Layers, 1);
    let mut wsn = TestWorld::new();
    wsn.put(P, snow);
    let rain = VanillaTicking::new(TickEnv::default().with_raining(true, true));
    let snout = rain.scheduled_tick_state(&mut wsn, P, snow, 1);
    assert!(snout.changed);
    assert_eq!(wsn.state(P).get(Prop::Layers), Some(Value::V2));

    let fire = block(BlockKind::Fire);
    let mut wf = TestWorld::new();
    wf.put(P, fire);
    let fout = ticking.scheduled_tick_state(&mut wf, P, fire, 1);
    assert_eq!(fout.scheduled.len(), 1);
    assert!((30..=39).contains(&fout.scheduled[0]));

    let frosted = int_state(BlockKind::FrostedIce, Prop::Age, 3);
    let mut wi = TestWorld::new();
    wi.put(P, frosted);
    let lit = VanillaTicking::new(TickEnv::default().with_block_light(12));
    let iout = lit.scheduled_tick_state(&mut wi, P, frosted, 1);
    assert!(iout.changed);
    assert_eq!(wi.kind(P), BlockKind::Water);
}

#[test]
fn presentation_sounds_particles_and_pathfinding() {
    let ticking = VanillaTicking::default();
    let stone_events = ticking.sound_events(block(BlockKind::Stone));
    assert_eq!(stone_events.break_sound, "minecraft:block.stone.break");
    assert_eq!(stone_events.step_sound, "minecraft:block.stone.step");
    let grass_events = ticking.sound_events(block(BlockKind::GrassBlock));
    assert_eq!(grass_events.break_sound, "minecraft:block.grass.break");
    let wood_events = ticking.sound_events(block(BlockKind::OakPlanks));
    assert_eq!(wood_events.break_sound, "minecraft:block.wood.break");
    let sand_events = ticking.sound_events(block(BlockKind::Sand));
    assert_eq!(sand_events.break_sound, "minecraft:block.sand.break");
    let snow_events = ticking.sound_events(int_state(BlockKind::Snow, Prop::Layers, 1));
    assert_eq!(snow_events.break_sound, "minecraft:block.snow.break");
    let ice_events = ticking.sound_events(block(BlockKind::Ice));
    assert_eq!(ice_events.break_sound, "minecraft:block.ice.break");
    let copper_events = ticking.sound_events(block(BlockKind::CopperBlock));
    assert_eq!(copper_events.break_sound, "minecraft:block.copper.break");

    let fire = block(BlockKind::Fire);
    let anim = ticking.animate_tick(fire, P, 1);
    assert!(anim.particles.iter().any(|p| p.kind == ParticleKind::FireFlame));
    assert_eq!(anim.sound.as_ref().unwrap().id, "minecraft:block.fire.ambient");

    let lit_campfire = block(BlockKind::Campfire).with(Prop::Lit, Value::True);
    let camp = ticking.animate_tick(lit_campfire, P, 1);
    assert!(camp.particles.iter().any(|p| p.kind == ParticleKind::FireFlame));
    assert!(camp.sound.is_some());

    // Pathfinding semantics from vanilla overrides.
    assert!(!ticking.is_pathfindable(block(BlockKind::Stone), PathKind::Land));
    assert!(ticking.is_pathfindable(block(BlockKind::Air), PathKind::Air));
    assert!(ticking.is_pathfindable(block(BlockKind::Water), PathKind::Air));
    assert!(ticking.is_pathfindable(block(BlockKind::Water), PathKind::Land));
    assert!(!ticking.is_pathfindable(block(BlockKind::Lava), PathKind::Water));
    assert!(ticking.is_pathfindable(block(BlockKind::PowderSnow), PathKind::Land));

    let snow1 = int_state(BlockKind::Snow, Prop::Layers, 1);
    let snow5 = int_state(BlockKind::Snow, Prop::Layers, 5);
    assert!(ticking.is_pathfindable(snow1, PathKind::Land));
    assert!(!ticking.is_pathfindable(snow1, PathKind::Water));
    assert!(!ticking.is_pathfindable(snow5, PathKind::Land));

    let door_closed = block(BlockKind::OakDoor).with(Prop::Open, Value::False);
    let door_open = block(BlockKind::OakDoor).with(Prop::Open, Value::True);
    assert!(!ticking.is_pathfindable(door_closed, PathKind::Land));
    assert!(ticking.is_pathfindable(door_open, PathKind::Land));
    assert!(!ticking.is_pathfindable(door_open, PathKind::Water));

    let trap_closed = block(BlockKind::OakTrapdoor)
        .with(Prop::Open, Value::False)
        .with(Prop::Waterlogged, Value::False);
    let trap_water = trap_closed.with(Prop::Waterlogged, Value::True);
    assert!(!ticking.is_pathfindable(trap_closed, PathKind::Land));
    assert!(ticking.is_pathfindable(trap_water, PathKind::Water));

    let gate_closed = block(BlockKind::OakFenceGate).with(Prop::Open, Value::False);
    let gate_open = block(BlockKind::OakFenceGate).with(Prop::Open, Value::True);
    assert!(!ticking.is_pathfindable(gate_closed, PathKind::Land));
    assert!(ticking.is_pathfindable(gate_open, PathKind::Land));
    assert!(!ticking.is_pathfindable(gate_open, PathKind::Water));

    let slab = block(BlockKind::OakSlab).with(Prop::Waterlogged, Value::False);
    let slab_wet = slab.with(Prop::Waterlogged, Value::True);
    assert!(!ticking.is_pathfindable(slab, PathKind::Water));
    assert!(ticking.is_pathfindable(slab_wet, PathKind::Water));
    assert!(!ticking.is_pathfindable(slab_wet, PathKind::Land));

    assert!(!ticking.is_pathfindable(block(BlockKind::OakStairs), PathKind::Land));
    assert!(!ticking.is_pathfindable(block(BlockKind::OakFence), PathKind::Land));
    assert!(!ticking.is_pathfindable(block(BlockKind::OakLeaves), PathKind::Land));
    assert!(ticking.is_pathfindable(block(BlockKind::ShortGrass), PathKind::Air));
    assert!(!ticking.is_pathfindable(block(BlockKind::Chest), PathKind::Land));
    assert!(!ticking.is_pathfindable(block(BlockKind::Cauldron), PathKind::Land));
    assert!(!ticking.is_pathfindable(block(BlockKind::EnchantingTable), PathKind::Land));
    assert!(!ticking.is_pathfindable(block(BlockKind::Hopper), PathKind::Land));
    assert!(!ticking.is_pathfindable(block(BlockKind::Composter), PathKind::Land));
    assert!(!ticking.is_pathfindable(block(BlockKind::PointedDripstone), PathKind::Land));
    assert!(!ticking.is_pathfindable(block(BlockKind::Anvil), PathKind::Land));
    assert!(!ticking.is_pathfindable(block(BlockKind::WhiteBed), PathKind::Land));
    assert!(!ticking.is_pathfindable(block(BlockKind::EndRod), PathKind::Land));
}

#[test]
fn copper_weathering_advances_through_stages() {
    let ticking = VanillaTicking::new(bright_env());
    let copper = block(BlockKind::CopperBlock);
    let mut world = TestWorld::new();
    world.put(P, copper);
    let (seed, out) = find_changed(&mut world, &ticking, P, copper, |w, o| {
        o.changed && w.kind(P) == BlockKind::ExposedCopper
    });
    assert!(out.changed, "seed {seed}");
    assert_eq!(world.kind(P), BlockKind::ExposedCopper);

    // Waxed copper never weathers.
    let waxed = block(BlockKind::WaxedCopperBlock);
    let mut ww = TestWorld::new();
    ww.put(P, waxed);
    for seed in 0..200 {
        let out = ticking.random_tick_state(&mut ww, P, waxed, seed);
        assert!(!out.changed);
    }
    assert_eq!(ww.kind(P), BlockKind::WaxedCopperBlock);
}
