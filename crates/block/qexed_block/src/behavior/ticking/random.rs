//! Vanilla `Block.randomTick` / `BlockBehaviour.randomTick` dispatch.
//!
//! Probabilities and light thresholds are taken directly from
//! `joined-26.4.1.jar` (`CropBlock`, `SpreadingSnowyBlock`, `LeavesBlock`,
//! `FarmlandBlock`, `SnowLayerBlock`, `IceBlock`, `SaplingBlock`,
//! `ChangeOverTimeBlock`, `LavaFluid`, etc.).

use crate::generated::{BlockKind, BlockState, CollisionKind, Facing, Prop};
use crate::traits::BlockWorldView;

use super::classification::TickFamily;
use super::presentation::{ParticleEvent, ParticleKind, SoundCue};
use super::{
    Pos, TickEnv, TickOutcome, TickRng, bool_prop, down, growth_speed, int_prop,
    is_air, is_bonemeal_soil, offset, remove, schedule, set,
    set_full, state_at, up, with_bool, with_int,
};

/// Entry point for one random tick at `pos`.
pub fn random_tick<W: BlockWorldView>(
    env: TickEnv, world: &mut W, pos: Pos, state: BlockState, seed: u64,
) -> TickOutcome {
    let kind = state.kind();
    let family = TickFamily::of(kind);
    if !family.may_random_tick() {
        return TickOutcome::none();
    }
    let mut rng = TickRng::new(seed, pos, kind);
    let mut out = TickOutcome::none();
    dispatch(env, world, pos, state, family, &mut rng, &mut out);
    out
}

fn dispatch<W: BlockWorldView>(
    env: TickEnv, world: &mut W, pos: Pos, state: BlockState,
    family: TickFamily, rng: &mut TickRng, out: &mut TickOutcome,
) {
    match family {
        TickFamily::Crop => crop_tick(env, world, pos, state, rng, out),
        TickFamily::Stem => stem_tick(env, world, pos, state, rng, out),
        TickFamily::Sapling => sapling_tick(env, world, pos, state, rng, out),
        TickFamily::MangrovePropagule => mangrove_propagule_tick(env, world, pos, state, rng, out),
        TickFamily::Leaves => leaves_tick(world, pos, state, out),
        TickFamily::GrassSpreading => grass_spreading_tick(env, world, pos, state, rng, out),
        TickFamily::Nylium => nylium_tick(world, pos, state, out),
        TickFamily::Farmland => farmland_tick(env, world, pos, state, out),
        TickFamily::SnowLayer => snow_layer_tick(env, world, pos, state, out),
        TickFamily::Ice => ice_tick(env, world, pos, state, out),
        TickFamily::FrostedIce | TickFamily::BrittleIce => {
            schedule(world, pos, if family == TickFamily::BrittleIce { 24 } else { rng.next_int(21) + 20 }, &mut out.scheduled);
        }
        TickFamily::Icicle => icicle_tick(env, world, pos, state, rng, out),
        TickFamily::Cactus => cactus_tick(world, pos, state, rng, out),
        TickFamily::SugarCane => sugar_cane_tick(world, pos, state, out),
        TickFamily::BambooSapling => bamboo_sapling_tick(env, world, pos, rng, out),
        TickFamily::BambooStalk => bamboo_stalk_tick(env, world, pos, state, rng, out),
        TickFamily::Vine => vine_tick(env, world, pos, state, rng, out),
        TickFamily::NetherVines => nether_vines_tick(world, pos, state, rng, out),
        TickFamily::CaveVines => cave_vines_tick(world, pos, state, rng, out),
        TickFamily::HangingMoss => hanging_moss_tick(env, world, pos, state, out),
        TickFamily::Kelp => kelp_tick(world, pos, state, rng, out),
        TickFamily::Coral => coral_tick(world, pos, state, out),
        TickFamily::Mushroom => mushroom_tick(env, world, pos, state, rng, out),
        TickFamily::Cocoa => cocoa_tick(env, world, pos, state, rng, out),
        TickFamily::SweetBerryBush => sweet_berry_tick(env, world, pos, state, rng, out),
        TickFamily::NetherWart => nether_wart_tick(env, world, pos, state, rng, out),
        TickFamily::ChorusFlower => chorus_flower_tick(world, pos, state, rng, out),
        TickFamily::TurtleEgg => turtle_egg_tick(world, pos, state, rng, out),
        TickFamily::BuddingAmethyst => budding_amethyst_tick(world, pos, state, rng, out),
        TickFamily::PointedDripstone | TickFamily::SulfurSpike => speleothem_tick(world, pos, state, rng, out),
        TickFamily::DriedGhast => dried_ghast_tick(world, pos, state, out),
        TickFamily::Eyeblossom | TickFamily::PottedEyeblossom => eyeblossom_tick(env, world, pos, state, out),
        TickFamily::Fire | TickFamily::SoulFire => {
            schedule(world, pos, 30 + rng.next_int(10), &mut out.scheduled);
        }
        TickFamily::FallingSand => falling_sand_tick(world, pos, out),
        TickFamily::Lava => lava_tick(env, world, pos, rng, out),
        TickFamily::NetherPortal => nether_portal_tick(env, world, pos, rng, out),
        TickFamily::RedstoneOre => redstone_ore_tick(world, pos, state, out),
        TickFamily::CopperWeathering => copper_weathering_tick(world, pos, state, rng, out),
        TickFamily::Mud => mud_tick(world, pos, out),
        TickFamily::Conduit => {
            // ConduitBlockEntity handles the actual mob effects; no block randomTick.
        }
        TickFamily::Beehive => {
            // BeehiveBlock has no randomTick: bees are driven by its block entity.
        }
        TickFamily::Sculk => {
            // Sculk spread is charge-driven via SculkCatalyst scheduled ticks.
        }
        TickFamily::Composter => {
            // ComposterBlock uses a scheduled tick after item insertion.
        }
        _ => {}
    }
}

/// Max `age` value of age-driven crops and plants.
pub(crate) const fn max_age(kind: BlockKind) -> u8 {
    match kind {
        BlockKind::Beetroots | BlockKind::NetherWart | BlockKind::SweetBerryBush => 3,
        BlockKind::TorchflowerCrop | BlockKind::Cocoa => 2,
        BlockKind::PitcherCrop => 4,
        _ => 7,
    }
}

fn crop_tick<W: BlockWorldView>(
    env: TickEnv, world: &mut W, pos: Pos, state: BlockState,
    rng: &mut TickRng, out: &mut TickOutcome,
) {
    let kind = state.kind();
    let age = int_prop(state, Prop::Age).unwrap_or(0);
    let max = max_age(kind);
    if age >= max { return; }

    // BeetrootBlock.randomTick: only 1/3 of ticks reach CropBlock.randomTick.
    if kind == BlockKind::Beetroots && rng.next_int(3) != 0 { return; }
    // TorchflowerCropBlock.randomTick: only 1/3 of ticks reach CropBlock.randomTick.
    if kind == BlockKind::TorchflowerCrop && rng.next_int(3) != 0 { return; }

    if kind == BlockKind::PitcherCrop {
        let (base_pos, base_state) = if state.get(Prop::Half) == Some(crate::generated::Value::Upper) {
            let lp = down(pos);
            let ls = state_at(world, lp);
            if ls.kind() == BlockKind::PitcherCrop {
                (lp, ls)
            } else {
                (pos, state)
            }
        } else {
            (pos, state)
        };
        let base_age = int_prop(base_state, Prop::Age).unwrap_or(0);
        if base_age >= max { return; }
        // PitcherCropBlock.randomTick draws growth speed, then `grow(1)`
        // which requires sufficient light (>= 8) and an air block above for
        // the double-plant half.
        if env.raw_brightness() < 8 { return; }
        let bound = (25.0 / growth_speed(world, base_pos)) as u32 + 1;
        if rng.next_int(bound) == 0 {
            let new_age = base_age + 1;
            let needs_upper = new_age >= 3;
            if needs_upper && !is_air(world, up(base_pos)) { return; }
            let lower = with_int(base_state, Prop::Age, new_age)
                .with(Prop::Half, crate::generated::Value::Lower);
            set(world, base_pos, lower);
            if needs_upper {
                let upper = with_int(base_state, Prop::Age, new_age)
                    .with(Prop::Half, crate::generated::Value::Upper);
                set_full(world, up(base_pos), upper);
            }
            out.changed = true;
        }
        return;
    }

    if env.raw_brightness() < 9 { return; }
    let bound = (25.0 / growth_speed(world, pos)) as u32 + 1;
    if rng.next_int(bound) == 0 {
        if kind == BlockKind::TorchflowerCrop && age + 1 >= 2 {
            set_full(world, pos, BlockState(BlockKind::Torchflower.first_state_id()));
        } else {
            set(world, pos, with_int(state, Prop::Age, age + 1));
        }
        out.changed = true;
    }
}

fn stem_tick<W: BlockWorldView>(
    env: TickEnv, world: &mut W, pos: Pos, state: BlockState,
    rng: &mut TickRng, out: &mut TickOutcome,
) {
    if env.raw_brightness() < 9 { return; }
    let bound = (25.0 / growth_speed(world, pos)) as u32 + 1;
    if rng.next_int(bound) != 0 { return; }
    let age = int_prop(state, Prop::Age).unwrap_or(0);
    if age < 7 {
        set(world, pos, with_int(state, Prop::Age, age + 1));
        out.changed = true;
        return;
    }
    // Mature stem: try to spawn a pumpkin / melon at an adjacent supported spot.
    let facing = horizontal_random(rng);
    let fruit_pos = offset(pos, facing);
    let support = state_at(world, down(fruit_pos));
    if !is_bonemeal_soil(support.kind()) { return; }
    let (fruit, attached) = match state.kind() {
        BlockKind::PumpkinStem => (BlockKind::Pumpkin, BlockKind::AttachedPumpkinStem),
        _ => (BlockKind::Melon, BlockKind::AttachedMelonStem),
    };
    if is_air(world, fruit_pos) {
        let fruit_state = BlockState(fruit.first_state_id());
        set_full(world, fruit_pos, fruit_state);
        set_full(world, pos, BlockState(attached.first_state_id()).with_facing(facing));
        out.changed = true;
    }
}

fn sapling_tick<W: BlockWorldView>(
    env: TickEnv, world: &mut W, pos: Pos, state: BlockState,
    rng: &mut TickRng, out: &mut TickOutcome,
) {
    if env.above_light >= 9 && rng.next_int(7) == 0 {
        // advanceTree: host performs worldgen tree placement at `pos`.
        out.tree_growth = Some(state.kind());
        out.changed = true;
        out.particles.push(ParticleEvent { kind: ParticleKind::HappyVillager, pos: up(pos), count: 2 });
        let _ = world;
    }
}

fn mangrove_propagule_tick<W: BlockWorldView>(
    env: TickEnv, world: &mut W, pos: Pos, state: BlockState,
    rng: &mut TickRng, out: &mut TickOutcome,
) {
    if bool_prop(state, Prop::Hanging) {
        let age = int_prop(state, Prop::Age).unwrap_or(0);
        if age < 4 {
            set(world, pos, with_int(state, Prop::Age, age + 1));
            out.changed = true;
        }
    } else if rng.next_int(7) == 0 {
        let _ = env;
        out.tree_growth = Some(BlockKind::MangrovePropagule);
        out.changed = true;
        out.particles.push(ParticleEvent { kind: ParticleKind::HappyVillager, pos: up(pos), count: 2 });
    }
}

fn leaves_tick<W: BlockWorldView>(world: &mut W, pos: Pos, state: BlockState, out: &mut TickOutcome) {
    // LeavesBlock.decaying(state) = !persistent && distance >= 7.
    let persistent = bool_prop(state, Prop::Persistent);
    let distance = int_prop(state, Prop::Distance).unwrap_or(7);
    if !persistent && distance >= 7 {
        remove(world, pos);
        out.changed = true;
        out.particles.push(ParticleEvent { kind: ParticleKind::Leaf, pos: up(pos), count: 2 });
        out.sounds.push(SoundCue { id: "minecraft:block.azalea_leaves.break", volume: 0.8, pitch: 1.0 });
    }
}

fn grass_spreading_tick<W: BlockWorldView>(
    env: TickEnv, world: &mut W, pos: Pos, state: BlockState,
    rng: &mut TickRng, out: &mut TickOutcome,
) {
    // SpreadingSnowyBlock.randomTick: revert to base block if it cannot stay alive.
    let above = state_at(world, up(pos));
    if !can_stay_alive(above) {
        set_full(world, pos, BlockState(BlockKind::Dirt.first_state_id()));
        out.changed = true;
        return;
    }
    if env.above_light < 9 { return; }
    let base = match state.kind() {
        BlockKind::GrassBlock => BlockKind::Dirt,
        BlockKind::Mycelium => BlockKind::Dirt,
        BlockKind::Podzol => BlockKind::Dirt,
        _ => return,
    };
    let default = BlockState(state.kind().first_state_id());
    for _ in 0..4 {
        let dx = rng.next_int(3) as i32 - 1;
        let dy = rng.next_int(5) as i32 - 3;
        let dz = rng.next_int(3) as i32 - 1;
        let target = (pos.0 + dx, pos.1 + dy, pos.2 + dz);
        let target_state = state_at(world, target);
        if target_state.kind() != base { continue; }
        let target_above = state_at(world, up(target));
        if !can_stay_alive(target_above) { continue; }
        let snowy = target_above.kind() == BlockKind::Snow
            && int_prop(target_above, Prop::Layers).unwrap_or(0) == 1;
        let next = if default.has(Prop::Snowy) {
            with_bool(default, Prop::Snowy, snowy)
        } else { default };
        set_full(world, target, next);
        out.changed = true;
    }
}

/// `SpreadingSnowyBlock.canStayAlive` approximation: the block above is not a
/// full fluid and does not completely block light.
pub(crate) fn can_stay_alive(above: BlockState) -> bool {
    if above.kind() == BlockKind::Snow && int_prop(above, Prop::Layers) == Some(1) {
        return true;
    }
    if above.meta().collision == CollisionKind::FullCube && above.is_opaque_full_cube() {
        return false;
    }
    let kind = above.kind();
    if matches!(kind, BlockKind::Water | BlockKind::Lava | BlockKind::BubbleColumn) {
        return false;
    }
    // Light dampening into `above` must be < 15 (i.e. not an opaque full cube).
    above.meta().light_emission < 15 && !above.meta().can_occlude
}

fn nylium_tick<W: BlockWorldView>(world: &mut W, pos: Pos, state: BlockState, out: &mut TickOutcome) {
    // NyliumBlock.canBeNylium: above must not be full fluid / opaque.
    let above = state_at(world, up(pos));
    if !can_stay_alive(above) {
        set_full(world, pos, BlockState(BlockKind::Netherrack.first_state_id()));
        out.changed = true;
        let _ = state;
    }
}

fn farmland_tick<W: BlockWorldView>(
    env: TickEnv, world: &mut W, pos: Pos, state: BlockState, out: &mut TickOutcome,
) {
    let moisture = int_prop(state, Prop::Moisture).unwrap_or(0);
    if is_near_water(world, pos) || env.raining_at {
        if moisture < 7 {
            set(world, pos, with_int(state, Prop::Moisture, 7));
            out.changed = true;
        }
    } else if moisture > 0 {
        set(world, pos, with_int(state, Prop::Moisture, moisture - 1));
        out.changed = true;
    } else if !maintains_farmland(state_at(world, up(pos)).kind()) {
        set_full(world, pos, BlockState(BlockKind::Dirt.first_state_id()));
        out.changed = true;
    }
}

/// `FarmlandBlock.isNearWater`: scan `[x-4..x+4, y..y+1, z-4..z+4]` for water.
fn is_near_water<W: BlockWorldView>(world: &W, pos: Pos) -> bool {
    for dy in 0..=1 {
        for dx in -4..=4 {
            for dz in -4..=4 {
                if state_at(world, (pos.0 + dx, pos.1 + dy, pos.2 + dz)).kind() == BlockKind::Water {
                    return true;
                }
            }
        }
    }
    false
}

/// `BlockTags.MAINTAINS_FARMLAND` approximation.
fn maintains_farmland(kind: BlockKind) -> bool {
    matches!(TickFamily::of(kind),
        TickFamily::Crop | TickFamily::Stem | TickFamily::Vegetation
        | TickFamily::Flower | TickFamily::MossSpread | TickFamily::Sapling
        | TickFamily::MangrovePropagule | TickFamily::SweetBerryBush
        | TickFamily::Cocoa | TickFamily::Mushroom
    ) || matches!(kind, BlockKind::Wheat | BlockKind::Carrots | BlockKind::Potatoes | BlockKind::Beetroots)
}

fn snow_layer_tick<W: BlockWorldView>(
    env: TickEnv, world: &mut W, pos: Pos, _state: BlockState, out: &mut TickOutcome,
) {
    // SnowLayerBlock.randomTick: block light > 11 melts the snow layer.
    if env.block_brightness() > 11 {
        remove(world, pos);
        out.changed = true;
        out.particles.push(ParticleEvent { kind: ParticleKind::DrippingWater, pos, count: 1 });
    }
}

fn ice_tick<W: BlockWorldView>(
    env: TickEnv, world: &mut W, pos: Pos, state: BlockState, out: &mut TickOutcome,
) {
    // IceBlock.randomTick: block light > 11 - lightDampening.
    if env.block_brightness() > 11 - state.meta().light_emission {
        // meltsInto(): water in overworld / air where water evaporates.
        set_full(world, pos, BlockState(BlockKind::Water.first_state_id()));
        out.changed = true;
    }
}

fn icicle_tick<W: BlockWorldView>(
    env: TickEnv, world: &mut W, pos: Pos, state: BlockState,
    rng: &mut TickRng, out: &mut TickOutcome,
) {
    let tip = bool_prop(state, Prop::Tip);
    if tip && env.block_brightness() > 11 - state.meta().light_emission {
        remove(world, pos);
        out.changed = true;
        return;
    }
    speleothem_tick(world, pos, state, rng, out);
}

fn cactus_tick<W: BlockWorldView>(
    world: &mut W, pos: Pos, state: BlockState, rng: &mut TickRng, out: &mut TickOutcome,
) {
    let above = up(pos);
    if !is_air(world, above) { return; }
    let age = int_prop(state, Prop::Age).unwrap_or(0);
    let mut h = 1;
    while h < 3 && state_at(world, (pos.0, pos.1 - h, pos.2)).kind() == BlockKind::Cactus {
        h += 1;
        if h == 3 && age == 15 { return; }
    }
    if age == 8 {
        let p = if h >= 3 { 0.25 } else { 0.1 };
        if rng.chance(p) {
            set_full(world, above, BlockState(BlockKind::CactusFlower.first_state_id()));
            out.changed = true;
        }
    } else if age == 15 && h < 3 {
        set_full(world, above, BlockState(BlockKind::Cactus.first_state_id()));
        set_full(world, pos, BlockState(BlockKind::Cactus.first_state_id()));
        out.changed = true;
    }
    if age < 15 {
        set(world, pos, with_int(state, Prop::Age, age + 1));
        out.changed = true;
    }
}

fn sugar_cane_tick<W: BlockWorldView>(
    world: &mut W, pos: Pos, state: BlockState, out: &mut TickOutcome,
) {
    let above = up(pos);
    if !is_air(world, above) { return; }
    let mut h = 1;
    while h < 3 && state_at(world, (pos.0, pos.1 - h, pos.2)).kind() == BlockKind::SugarCane {
        h += 1;
    }
    if h >= 3 { return; }
    let age = int_prop(state, Prop::Age).unwrap_or(0);
    if age == 15 {
        set_full(world, above, BlockState(BlockKind::SugarCane.first_state_id()));
        set(world, pos, with_int(state, Prop::Age, 0));
    } else {
        set(world, pos, with_int(state, Prop::Age, age + 1));
    }
    out.changed = true;
}

fn bamboo_sapling_tick<W: BlockWorldView>(
    env: TickEnv, world: &mut W, pos: Pos, rng: &mut TickRng, out: &mut TickOutcome,
) {
    if rng.next_int(3) != 0 { return; }
    let above = up(pos);
    if is_air(world, above) && env.raw_brightness() >= 9 {
        set_full(world, pos, with_int(BlockState(BlockKind::Bamboo.first_state_id()), Prop::Stage, 1));
        set_full(world, above, with_int(BlockState(BlockKind::Bamboo.first_state_id()), Prop::Stage, 0));
        out.changed = true;
    }
}

fn bamboo_stalk_tick<W: BlockWorldView>(
    env: TickEnv, world: &mut W, pos: Pos, state: BlockState,
    rng: &mut TickRng, out: &mut TickOutcome,
) {
    if int_prop(state, Prop::Stage).unwrap_or(1) != 0 { return; }
    if rng.next_int(3) != 0 { return; }
    let above = up(pos);
    if !is_air(world, above) || env.raw_brightness() < 9 { return; }
    let mut height = 1;
    while height < 16 && state_at(world, (pos.0, pos.1 - height, pos.2)).kind() == BlockKind::Bamboo {
        height += 1;
    }
    if height >= 16 { return; }
    let stage = if height > 1 { 1 } else { 0 };
    let mut new_stalk = with_int(BlockState(BlockKind::Bamboo.first_state_id()), Prop::Stage, stage);
    if state.has(Prop::Leaves) {
        new_stalk = new_stalk.with(Prop::Leaves, state.get(Prop::Leaves).unwrap());
    }
    set_full(world, above, new_stalk);
    set(world, pos, with_int(state, Prop::Stage, 1));
    out.changed = true;
}

fn vine_tick<W: BlockWorldView>(
    env: TickEnv, world: &mut W, pos: Pos, state: BlockState,
    rng: &mut TickRng, out: &mut TickOutcome,
) {
    if !env.spread_vines || rng.next_int(4) != 0 { return; }
    let facing = rng.random_facing();
    match facing {
        Facing::Up => {
            if pos.1 >= 320 || !can_stay_alive(state_at(world, up(pos))) { return; }
            set_full(world, up(pos), with_bool(state, Prop::Up, true));
            out.changed = true;
        }
        Facing::Down => {
            let below = down(pos);
            let below_state = state_at(world, below);
            if below_state.kind() != BlockKind::Vine && is_air(world, below) {
                let mut next = BlockState(BlockKind::Vine.first_state_id());
                // Copy random horizontal faces like VineBlock.copyRandomFaces.
                for h in horizontal_facings() {
                    if rng.next_bool() && bool_prop(state, vine_prop(h)) {
                        next = with_bool(next, vine_prop(h), true);
                    }
                }
                if horizontal_face_count(next) > 0 {
                    set_full(world, below, next);
                    out.changed = true;
                }
            }
        }
        _ => {
            let prop = vine_prop(facing);
            if bool_prop(state, prop) { return; }
            let target = offset(pos, facing);
            if is_air(world, target) {
                set_full(world, target, with_bool(BlockState(BlockKind::Vine.first_state_id()), prop, true));
                out.changed = true;
            } else if state_at(world, target).meta().is_opaque_full_cube() {
                set(world, pos, with_bool(state, prop, true));
                out.changed = true;
            }
        }
    }
}

fn vine_prop(facing: Facing) -> Prop {
    match facing {
        Facing::North => Prop::North,
        Facing::East => Prop::East,
        Facing::South => Prop::South,
        Facing::West => Prop::West,
        _ => Prop::Up,
    }
}

fn horizontal_face_count(state: BlockState) -> u8 {
    let mut n = 0;
    for &p in &[Prop::North, Prop::East, Prop::South, Prop::West] {
        if bool_prop(state, p) { n += 1; }
    }
    n
}

/// `GrowingPlantHeadBlock.randomTick` (Weeping / Twisting / Cave Vines).
fn nether_vines_tick<W: BlockWorldView>(
    world: &mut W, pos: Pos, state: BlockState, rng: &mut TickRng, out: &mut TickOutcome,
) {
    let age = int_prop(state, Prop::Age).unwrap_or(0);
    if age >= 25 || !rng.chance(0.1) { return; }
    let down_dir = state.kind() == BlockKind::WeepingVines;
    let next_pos = if down_dir { down(pos) } else { up(pos) };
    let next = state_at(world, next_pos);
    if !is_air(world, next_pos) && next.kind() != state.kind() { return; }
    let next_age = age.saturating_add(1).min(25);
    if is_air(world, next_pos) {
        set_full(world, next_pos, with_int(state, Prop::Age, next_age));
    } else {
        set(world, next_pos, with_int(next, Prop::Age, next_age));
    }
    out.changed = true;
}

fn cave_vines_tick<W: BlockWorldView>(
    world: &mut W, pos: Pos, state: BlockState, rng: &mut TickRng, out: &mut TickOutcome,
) {
    let age = int_prop(state, Prop::Age).unwrap_or(0);
    if age >= 25 || !rng.chance(0.1) { return; }
    let below = down(pos);
    let below_state = state_at(world, below);
    if !is_air(world, below) && below_state.kind() != BlockKind::CaveVinesPlant { return; }
    let berries = bool_prop(state, Prop::Berries) || rng.chance(0.11);
    let next = if is_air(world, below) {
        with_bool(with_int(BlockState(BlockKind::CaveVinesPlant.first_state_id()), Prop::Age, 0), Prop::Berries, berries)
    } else {
        with_bool(below_state, Prop::Berries, berries)
    };
    set_full(world, below, next);
    out.changed = true;
}

fn hanging_moss_tick<W: BlockWorldView>(
    env: TickEnv, world: &mut W, pos: Pos, state: BlockState, out: &mut TickOutcome,
) {
    // HangingMossBlock.tick (scheduled support check) mirrored for random ticks.
    let above = state_at(world, up(pos));
    if above.meta().is_opaque_full_cube() {
        let _ = (env, state);
        return;
    }
    remove(world, pos);
    out.changed = true;
}

/// `GrowingPlantHeadBlock.randomTick` with `growPerTickProbability = 0.14`.
fn kelp_tick<W: BlockWorldView>(
    world: &mut W, pos: Pos, state: BlockState, rng: &mut TickRng, out: &mut TickOutcome,
) {
    let age = int_prop(state, Prop::Age).unwrap_or(0);
    if age >= 25 || !rng.chance(0.14) { return; }
    let above = up(pos);
    let above_state = state_at(world, above);
    if above_state.kind() != BlockKind::Water && above_state.kind() != BlockKind::KelpPlant
        && above_state.kind() != BlockKind::Kelp {
        return;
    }
    let next_age = (age + 1).min(25);
    if above_state.kind() == BlockKind::Water {
        set_full(world, above, with_int(BlockState(BlockKind::KelpPlant.first_state_id()), Prop::Age, next_age));
    } else {
        set(world, above, with_int(above_state, Prop::Age, next_age));
    }
    out.changed = true;
}

/// `CoralBlock.tick`: die without water in a 4-block radius.
pub(crate) fn coral_tick<W: BlockWorldView>(
    world: &mut W, pos: Pos, state: BlockState, out: &mut TickOutcome,
) {
    if has_water_nearby(world, pos, 4) { return; }
    if let Some(dead) = dead_coral(state.kind()) {
        set_full(world, pos, BlockState(dead.first_state_id()));
        out.changed = true;
    }
}

pub(crate) fn has_water_nearby<W: BlockWorldView>(world: &W, pos: Pos, radius: i32) -> bool {
    let mut dx = -radius;
    while dx <= radius {
        let mut dy = -radius;
        while dy <= radius {
            let mut dz = -radius;
            while dz <= radius {
                if state_at(world, (pos.0 + dx, pos.1 + dy, pos.2 + dz)).kind() == BlockKind::Water {
                    return true;
                }
                dz += 1;
            }
            dy += 1;
        }
        dx += 1;
    }
    false
}

fn dead_coral(kind: BlockKind) -> Option<BlockKind> {
    // Explicit mapping from each live coral to its dead counterpart.
    Some(match kind {
        BlockKind::TubeCoralBlock => BlockKind::DeadTubeCoralBlock,
        BlockKind::BrainCoralBlock => BlockKind::DeadBrainCoralBlock,
        BlockKind::BubbleCoralBlock => BlockKind::DeadBubbleCoralBlock,
        BlockKind::FireCoralBlock => BlockKind::DeadFireCoralBlock,
        BlockKind::HornCoralBlock => BlockKind::DeadHornCoralBlock,
        BlockKind::TubeCoral => BlockKind::DeadTubeCoral,
        BlockKind::BrainCoral => BlockKind::DeadBrainCoral,
        BlockKind::BubbleCoral => BlockKind::DeadBubbleCoral,
        BlockKind::FireCoral => BlockKind::DeadFireCoral,
        BlockKind::HornCoral => BlockKind::DeadHornCoral,
        BlockKind::TubeCoralFan => BlockKind::DeadTubeCoralFan,
        BlockKind::BrainCoralFan => BlockKind::DeadBrainCoralFan,
        BlockKind::BubbleCoralFan => BlockKind::DeadBubbleCoralFan,
        BlockKind::FireCoralFan => BlockKind::DeadFireCoralFan,
        BlockKind::HornCoralFan => BlockKind::DeadHornCoralFan,
        BlockKind::TubeCoralWallFan => BlockKind::DeadTubeCoralWallFan,
        BlockKind::BrainCoralWallFan => BlockKind::DeadBrainCoralWallFan,
        BlockKind::BubbleCoralWallFan => BlockKind::DeadBubbleCoralWallFan,
        BlockKind::FireCoralWallFan => BlockKind::DeadFireCoralWallFan,
        BlockKind::HornCoralWallFan => BlockKind::DeadHornCoralWallFan,
        _ => return None,
    })
}

fn mushroom_tick<W: BlockWorldView>(
    env: TickEnv, world: &mut W, pos: Pos, state: BlockState,
    rng: &mut TickRng, out: &mut TickOutcome,
) {
    if rng.next_int(25) != 0 { return; }
    let mut cursor = (
        pos.0 + rng.next_int(3) as i32 - 1,
        pos.1 + rng.next_int(2) as i32,
        pos.2 + rng.next_int(3) as i32 - 1,
    );
    let mut candidate = None;
    for _ in 0..4 {
        if can_mushroom_spread_to(env, world, cursor) { candidate = Some(cursor); }
        cursor = (
            cursor.0 + rng.next_int(3) as i32 - 1,
            cursor.1 + rng.next_int(2) as i32,
            cursor.2 + rng.next_int(3) as i32 - 1,
        );
    }
    if let Some(target) = candidate
        && can_mushroom_spread_to(env, world, target)
    {
        set_full(world, target, state);
        out.changed = true;
    }
}

fn can_mushroom_spread_to<W: BlockWorldView>(env: TickEnv, world: &W, pos: Pos) -> bool {
    if env.raw_brightness() > 12 { return false; }
    let state = state_at(world, pos);
    if !is_air(world, pos) { return false; }
    is_bonemeal_soil(state_at(world, down(pos)).kind()) && state.meta().light_emission < 15
}

fn cocoa_tick<W: BlockWorldView>(
    _env: TickEnv, world: &mut W, pos: Pos, state: BlockState,
    rng: &mut TickRng, out: &mut TickOutcome,
) {
    let age = int_prop(state, Prop::Age).unwrap_or(0);
    if age < 2 && rng.next_int(5) == 0 {
        set(world, pos, with_int(state, Prop::Age, age + 1));
        out.changed = true;
    }
}

fn sweet_berry_tick<W: BlockWorldView>(
    env: TickEnv, world: &mut W, pos: Pos, state: BlockState,
    rng: &mut TickRng, out: &mut TickOutcome,
) {
    let age = int_prop(state, Prop::Age).unwrap_or(0);
    if age < 3 && rng.next_int(5) == 0 && env.above_light >= 9 {
        set(world, pos, with_int(state, Prop::Age, age + 1));
        out.changed = true;
    }
}

fn nether_wart_tick<W: BlockWorldView>(
    _env: TickEnv, world: &mut W, pos: Pos, state: BlockState,
    rng: &mut TickRng, out: &mut TickOutcome,
) {
    let age = int_prop(state, Prop::Age).unwrap_or(0);
    if age < 3 && rng.next_int(10) == 0 {
        set(world, pos, with_int(state, Prop::Age, age + 1));
        out.changed = true;
    }
}

fn chorus_flower_tick<W: BlockWorldView>(
    world: &mut W, pos: Pos, state: BlockState, rng: &mut TickRng, out: &mut TickOutcome,
) {
    let age = int_prop(state, Prop::Age).unwrap_or(0);
    if age >= 5 || !is_air(world, up(pos)) { return; }
    let below = state_at(world, down(pos));
    let can_grow = below.kind() == BlockKind::EndStone
        || below.kind() == BlockKind::ChorusPlant
        || is_air(world, down(pos));
    if !can_grow { return; }
    if age == 4 || rng.chance(0.25) {
        set_full(world, up(pos), with_int(BlockState(BlockKind::ChorusPlant.first_state_id()), Prop::Age, age + 1));
        set(world, pos, with_int(state, Prop::Age, age + 1));
    } else {
        remove(world, pos);
    }
    out.changed = true;
}

fn turtle_egg_tick<W: BlockWorldView>(
    world: &mut W, pos: Pos, state: BlockState, rng: &mut TickRng, out: &mut TickOutcome,
) {
    // EnvironmentAttributes.TURTLE_EGG_HATCH_CHANCE = 1 / 1680 per random tick.
    if !rng.chance(1.0 / 1680.0) { return; }
    if state_at(world, down(pos)).kind() != BlockKind::Sand { return; }
    let hatch = int_prop(state, Prop::Hatch).unwrap_or(0);
    if hatch < 2 {
        set(world, pos, with_int(state, Prop::Hatch, hatch + 1));
        out.sounds.push(SoundCue { id: "minecraft:entity.turtle.egg_crack", volume: 0.7, pitch: 0.9 + rng.next_float() * 0.2 });
    } else {
        remove(world, pos);
        out.sounds.push(SoundCue { id: "minecraft:entity.turtle.egg_hatch", volume: 0.7, pitch: 0.9 + rng.next_float() * 0.2 });
    }
    out.changed = true;
}

fn budding_amethyst_tick<W: BlockWorldView>(
    world: &mut W, pos: Pos, state: BlockState, rng: &mut TickRng, out: &mut TickOutcome,
) {
    if rng.next_int(5) != 0 { return; }
    let facing = rng.random_facing();
    let target = offset(pos, facing);
    let target_state = state_at(world, target);
    let next = match target_state.kind() {
        BlockKind::Air | BlockKind::Water => BlockKind::SmallAmethystBud,
        BlockKind::SmallAmethystBud if target_state.get(Prop::Facing) == Some(facing.to_value()) => {
            BlockKind::MediumAmethystBud
        }
        BlockKind::MediumAmethystBud if target_state.get(Prop::Facing) == Some(facing.to_value()) => {
            BlockKind::LargeAmethystBud
        }
        BlockKind::LargeAmethystBud if target_state.get(Prop::Facing) == Some(facing.to_value()) => {
            BlockKind::AmethystCluster
        }
        _ => return,
    };
    let mut grown = BlockState(next.first_state_id()).with_facing(facing);
    if grown.has(Prop::Waterlogged) {
        grown = with_bool(grown, Prop::Waterlogged, target_state.kind() == BlockKind::Water);
    }
    set_full(world, target, grown);
    out.changed = true;
    let _ = state;
}

fn speleothem_tick<W: BlockWorldView>(
    world: &mut W, pos: Pos, state: BlockState, rng: &mut TickRng, out: &mut TickOutcome,
) {
    // SpeleothemBlock.randomTick: nextFloat() < 0.011377778f.
    if !rng.chance(0.011377778) { return; }
    let tip = bool_prop(state, Prop::Tip);
    let vertical = state.get(Prop::VerticalDirection);
    let direction = vertical.and_then(|v| match v {
        crate::generated::Value::Up => Some(1),
        crate::generated::Value::Down => Some(-1),
        _ => None,
    }).unwrap_or(0);
    let base = if direction > 0 { down(pos) } else { up(pos) };
    let base_state = state_at(world, base);
    let supports = base_state.kind() == state.kind()
        || base_state.meta().is_opaque_full_cube()
        || base_state.kind() == BlockKind::DripstoneBlock;
    if !supports || !tip { return; }
    let tip_pos = if direction > 0 { up(pos) } else { down(pos) };
    if !is_air(world, tip_pos) { return; }
    let kind = state.kind();
    let next = with_bool(BlockState(kind.first_state_id()), Prop::Tip, true);
    set_full(world, pos, with_bool(state, Prop::Tip, false));
    set_full(world, tip_pos, next);
    out.changed = true;
}

fn dried_ghast_tick<W: BlockWorldView>(
    world: &mut W, pos: Pos, state: BlockState, out: &mut TickOutcome,
) {
    if bool_prop(state, Prop::Waterlogged) || int_prop(state, Prop::Hydration).unwrap_or(0) > 0 {
        // Schedules the 5000-tick (250 s) hydration/dehydration countdown.
        schedule(world, pos, 5000, &mut out.scheduled);
    }
}

fn eyeblossom_tick<W: BlockWorldView>(
    env: TickEnv, world: &mut W, pos: Pos, state: BlockState, out: &mut TickOutcome,
) {
    let is_open = matches!(state.kind(), BlockKind::OpenEyeblossom | BlockKind::PottedOpenEyeblossom);
    let desired = match env.eyeblossom_open {
        Some(v) => v,
        None => return,
    };
    if is_open == desired { return; }
    let next = if is_open { BlockKind::ClosedEyeblossom } else { BlockKind::OpenEyeblossom };
    let next_state = if matches!(state.kind(), BlockKind::PottedOpenEyeblossom | BlockKind::PottedClosedEyeblossom) {
        BlockState(if is_open { BlockKind::PottedClosedEyeblossom } else { BlockKind::PottedOpenEyeblossom }.first_state_id())
    } else {
        let mut s = BlockState(next.first_state_id());
        for &p in &[Prop::Facing, Prop::Waterlogged] {
            if let Some(v) = state.get(p) { s = s.with(p, v); }
        }
        s
    };
    set_full(world, pos, next_state);
    out.changed = true;
    out.sounds.push(SoundCue {
        id: if is_open {
            "minecraft:block.eyeblossom.close_long"
        } else { "minecraft:block.eyeblossom.open_long" },
        volume: 1.0,
        pitch: 1.0,
    });
}

/// `FallingBlock` support check (also used by scheduled ticks).
pub(crate) fn falling_sand_tick<W: BlockWorldView>(
    world: &mut W, pos: Pos, out: &mut TickOutcome,
) {
    let below = state_at(world, down(pos));
    let can_fall = below.meta().collision == CollisionKind::Empty
        || below.kind() == BlockKind::Water
        || below.kind() == BlockKind::Lava
        || below.meta().replaceable;
    if can_fall {
        remove(world, pos);
        out.falling = true;
        out.changed = true;
        out.particles.push(ParticleEvent { kind: ParticleKind::BlockBreak, pos, count: 4 });
    }
}

/// Vanilla `LavaFluid.randomTick` fire ignition around lava.
fn lava_tick<W: BlockWorldView>(
    env: TickEnv, world: &mut W, pos: Pos, rng: &mut TickRng, out: &mut TickOutcome,
) {
    if !env.player_in_8_chunks && !env.allow_fire_ticks_away_from_player { return; }
    let i = rng.next_int(3);
    let mut cursor = pos;
    let steps = if i > 0 { i as i32 } else { 3 };
    for _ in 0..steps {
        cursor = (
            cursor.0 + rng.next_int(3) as i32 - 1,
            cursor.1 + 1,
            cursor.2 + rng.next_int(3) as i32 - 1,
        );
        let state = state_at(world, cursor);
        if is_air(world, cursor) && has_flammable_neighbor(world, cursor) {
            set_full(world, cursor, BlockState(BlockKind::Fire.first_state_id()));
            out.changed = true;
            out.sounds.push(SoundCue { id: "minecraft:block.fire.ignite", volume: 1.0, pitch: 1.0 });
            return;
        }
        if state.meta().collision == CollisionKind::FullCube && !state.meta().replaceable { return; }
    }
}

pub(crate) fn has_flammable_neighbor<W: BlockWorldView>(world: &W, pos: Pos) -> bool {
    for &f in Facing::ALL {
        let s = state_at(world, offset(pos, f));
        if matches!(TickFamily::of(s.kind()),
            TickFamily::StaticBuilding | TickFamily::StaticDecor
            | TickFamily::Vegetation | TickFamily::Flower | TickFamily::Leaves
        ) && s.meta().ignited_by_lava {
            return true;
        }
    }
    false
}

fn nether_portal_tick<W: BlockWorldView>(
    env: TickEnv, _world: &mut W, _pos: Pos, rng: &mut TickRng, out: &mut TickOutcome,
) {
    // NetherPortalBlock.randomTick: zombified piglin spawn with difficulty-gated
    // 1/2000 chance (spawning is host-owned).
    if env.spawning_monsters && env.difficulty > 0 && env.nether_portal_spawns_piglins
        && env.player_nearby && rng.next_int(2000) < env.difficulty as u32
    {
        out.sounds.push(SoundCue { id: "minecraft:entity.zombie_piglin.ambient", volume: 1.0, pitch: 1.0 });
    }
}

fn redstone_ore_tick<W: BlockWorldView>(
    world: &mut W, pos: Pos, state: BlockState, out: &mut TickOutcome,
) {
    if bool_prop(state, Prop::Lit) {
        set_full(world, pos, with_bool(state, Prop::Lit, false));
        out.changed = true;
    }
}

/// `ChangeOverTimeBlock.changeOverTime` with the local Manhattan-4 ratio.
fn copper_weathering_tick<W: BlockWorldView>(
    world: &mut W, pos: Pos, state: BlockState, rng: &mut TickRng, out: &mut TickOutcome,
) {
    let Some(next_kind) = super::scheduled::next_copper_kind(state.kind()) else { return; };
    let stage = copper_stage(state.kind());
    let modifier = if stage == 0 { 0.75 } else { 1.0 };
    if !rng.chance(0.05688889) { return; }
    if !rng.chance(modifier) { return; }
    let (same, total) = copper_neighbor_counts(world, pos, stage);
    let ratio = (same + 1) as f64 / (total + 2) as f64;
    if !rng.chance(ratio * ratio * modifier) { return; }
    let next = super::scheduled::transfer_props(state, next_kind);
    set_full(world, pos, next);
    out.changed = true;
    out.particles.push(ParticleEvent { kind: ParticleKind::Dust, pos: up(pos), count: 2 });
}

/// 0 = unaffected, 1 = exposed, 2 = weathered, 3 = oxidized.
pub(crate) const fn copper_stage(kind: BlockKind) -> u8 {
    let n = kind.as_str();
    if starts_with(n, "minecraft:oxidized_") { 3 }
    else if starts_with(n, "minecraft:weathered_") { 2 }
    else if starts_with(n, "minecraft:exposed_") { 1 }
    else { 0 }
}

const fn starts_with(s: &str, prefix: &str) -> bool {
    let mut i = 0;
    while i < prefix.len() {
        if i >= s.len() || s.as_bytes()[i] != prefix.as_bytes()[i] { return false; }
        i += 1;
    }
    true
}

fn copper_neighbor_counts<W: BlockWorldView>(world: &W, pos: Pos, stage: u8) -> (u32, u32) {
    let mut same = 0u32;
    let mut total = 0u32;
    let mut dx: i32 = -4;
    while dx <= 4 {
        let rem = 4 - dx.abs();
        let mut dy: i32 = -rem;
        while dy <= rem {
            let mut dz: i32 = -rem;
            while dz <= rem {
                let manhattan = dx.abs() + dy.abs() + dz.abs();
                if manhattan > 0 && manhattan <= 4 {
                    let k = state_at(world, (pos.0 + dx, pos.1 + dy, pos.2 + dz)).kind();
                    if TickFamily::of(k) == TickFamily::CopperWeathering {
                        total += 1;
                        if copper_stage(k) == stage { same += 1; }
                    }
                }
                dz += 1;
            }
            dy += 1;
        }
        dx += 1;
    }
    (same, total)
}

fn mud_tick<W: BlockWorldView>(world: &mut W, pos: Pos, out: &mut TickOutcome) {
    // MudBlock: if pointed dripstone is directly below and a water source above,
    // mud converts to clay (vanilla schedules this via dripstone water transfer).
    if state_at(world, down(pos)).kind() == BlockKind::PointedDripstone
        && state_at(world, up(pos)).kind() == BlockKind::Water
    {
        set_full(world, pos, BlockState(BlockKind::Clay.first_state_id()));
        out.changed = true;
    }
}

fn horizontal_random(rng: &mut TickRng) -> Facing {
    horizontal_facings()[rng.next_int(4) as usize]
}

const fn horizontal_facings() -> [Facing; 4] {
    [Facing::North, Facing::East, Facing::South, Facing::West]
}

// ---- scheduled-tick helpers shared with `scheduled.rs` -----------------

/// `IceBlock.randomTick` exposed for the scheduled-tick entry point.
pub(crate) fn noop_ice_melt_check<W: BlockWorldView>(
    env: TickEnv, world: &mut W, pos: Pos, state: BlockState, out: &mut TickOutcome,
) {
    ice_tick(env, world, pos, state, out);
}

/// `FarmlandBlock.randomTick` exposed for the scheduled-tick entry point.
pub(crate) fn noop_farmland_check<W: BlockWorldView>(
    env: TickEnv, world: &mut W, pos: Pos, state: BlockState, out: &mut TickOutcome,
) {
    farmland_tick(env, world, pos, state, out);
}

/// `CoralBlock.randomTick` exposed for the scheduled-tick entry point.
pub(crate) fn noop_coral_check<W: BlockWorldView>(
    world: &mut W, pos: Pos, state: BlockState, out: &mut TickOutcome,
) {
    coral_tick(world, pos, state, out);
}

/// `FallingBlock.tick` exposed for the scheduled-tick entry point.
pub(crate) fn noop_falling_check<W: BlockWorldView>(
    world: &mut W, pos: Pos, out: &mut TickOutcome,
) {
    falling_sand_tick(world, pos, out);
}

/// `LavaFluid.randomTick` ignition exposed for the scheduled-tick entry point.
pub(crate) fn noop_lava_ignition<W: BlockWorldView>(
    env: TickEnv, world: &mut W, pos: Pos, rng: &mut TickRng, out: &mut TickOutcome,
) {
    lava_tick(env, world, pos, rng, out);
}
