//! Vanilla `Block.tick` / scheduled tick state progression.
//!
//! Covers Frosted Ice, Ice, Snow, Fire, Leaves, Farmland, Cactus, Sugar Cane,
//! Bamboo, Chorus Plant, Fluid, Sculk, TNT, Respawn Anchor, Composter,
//! Dried Ghast, Redstone components, Copper weathering and worldgen logic blocks.

use crate::generated::{BlockKind, BlockState, Prop};
use crate::traits::BlockWorldView;

use super::classification::TickFamily;
use super::presentation::{ParticleEvent, ParticleKind, SoundCue};
use super::random;
use super::{
    Pos, TickEnv, TickOutcome, TickRng, bool_prop, down, int_prop, is_air, offset,
    remove, schedule, set, set_full, state_at, up, with_bool, with_int,
};

/// Entry point for one scheduled tick. `payload` is the delay passed to
/// `BlockWorldView::schedule_tick`.
pub fn scheduled_tick<W: BlockWorldView>(
    env: TickEnv, world: &mut W, pos: Pos, state: BlockState, payload: u32,
) -> TickOutcome {
    let kind = state.kind();
    let mut rng = TickRng::new(payload as u64 ^ 0x5DEECE66D, pos, kind);
    let mut out = TickOutcome::none();
    match kind {
        BlockKind::Ice => super::random::noop_ice_melt_check(env, world, pos, state, &mut out),
        BlockKind::FrostedIce => frosted_ice_tick(env, world, pos, state, &mut rng, &mut out),
        BlockKind::BrittleIce => brittle_ice_tick(env, world, pos, state, &mut out),
        BlockKind::Snow => snow_accumulation_tick(env, world, pos, state, &mut out),
        BlockKind::Fire => fire_tick(env, world, pos, state, &mut rng, &mut out),
        BlockKind::SoulFire => {
            if state_at(world, down(pos)).kind() != BlockKind::SoulSand
                && state_at(world, down(pos)).kind() != BlockKind::SoulSoil
            {
                remove(world, pos);
                out.changed = true;
            }
        }
        BlockKind::Campfire | BlockKind::SoulCampfire => {
            // CampfireBlock has no scheduled tick; lit state is block-entity driven.
        }
        BlockKind::Tnt => {
            remove(world, pos);
            out.exploded = true;
            out.changed = true;
            out.sounds.push(SoundCue { id: "minecraft:entity.generic.explode", volume: 4.0, pitch: 1.0 });
        }
        BlockKind::RespawnAnchor => {
            let charges = int_prop(state, Prop::Charges).unwrap_or(0);
            if charges > 0 {
                set(world, pos, with_int(state, Prop::Charges, charges - 1));
                out.changed = true;
            } else {
                remove(world, pos);
                out.exploded = true;
                out.changed = true;
            }
        }
        BlockKind::Composter => {
            // ComposterBlock.tick: level 7 -> 8 + ready sound.
            if int_prop(state, Prop::Level).unwrap_or(0) == 7 {
                set(world, pos, with_int(state, Prop::Level, 8));
                out.changed = true;
                out.sounds.push(SoundCue { id: "minecraft:block.composter.ready", volume: 1.0, pitch: 1.0 });
            }
        }
        BlockKind::DriedGhast => dried_ghast_tick(world, pos, state, &mut out),
        BlockKind::SculkSensor | BlockKind::CalibratedSculkSensor => {
            // SculkSensorBlock.tick: ACTIVE -> COOLDOWN (200 ticks) -> INACTIVE.
            let phase = state.get(Prop::SculkSensorPhase);
            match phase {
                Some(crate::generated::Value::Active) => {
                    // ACTIVE -> COOLDOWN
                    set(world, pos, state.with(Prop::SculkSensorPhase, crate::generated::Value::Cooldown));
                    schedule(world, pos, 200, &mut out.scheduled);
                    out.changed = true;
                }
                Some(crate::generated::Value::Cooldown) => {
                    // COOLDOWN -> INACTIVE
                    set(world, pos, state.with(Prop::SculkSensorPhase, crate::generated::Value::Inactive));
                    out.changed = true;
                }
                _ => {}
            }
        }
        BlockKind::SculkShrieker => {
            if bool_prop(state, Prop::Shrieking) {
                set(world, pos, with_bool(state, Prop::Shrieking, false));
                out.changed = true;
            }
        }
        BlockKind::SculkCatalyst => {
            if bool_prop(state, Prop::Bloom) {
                set(world, pos, with_bool(state, Prop::Bloom, false));
                out.changed = true;
            }
        }
        BlockKind::Sculk | BlockKind::SculkVein => sculk_spread_tick(world, pos, state, payload, &mut out),
        BlockKind::Water | BlockKind::Lava => fluid_tick(env, world, pos, state, &mut rng, &mut out),
        BlockKind::BubbleColumn => bubble_column_tick(world, pos, state, &mut out),
        BlockKind::Farmland => super::random::noop_farmland_check(env, world, pos, state, &mut out),
        BlockKind::LightningRod => command_logic_tick(world, pos, state, &mut out),
        BlockKind::Cactus | BlockKind::SugarCane | BlockKind::Bamboo
        | BlockKind::PaleHangingMoss | BlockKind::ChorusPlant | BlockKind::Kelp
        | BlockKind::KelpPlant | BlockKind::WeepingVines | BlockKind::WeepingVinesPlant
        | BlockKind::TwistingVines | BlockKind::TwistingVinesPlant
        | BlockKind::CaveVines | BlockKind::CaveVinesPlant => {
            support_check_tick(world, pos, state, &mut out);
        }
        BlockKind::NetherPortal => {
            // NetherPortalBlock.randomTick handles zombified piglin spawning.
        }
        _ => match TickFamily::of(kind) {
            TickFamily::Leaves => leaves_distance_tick(world, pos, state, &mut out),
            TickFamily::Coral => random::noop_coral_check(world, pos, state, &mut out),
            TickFamily::FallingSand => random::noop_falling_check(world, pos, &mut out),
            TickFamily::PointedDripstone | TickFamily::SulfurSpike => {
                // PointedDripstoneBlock.tick: drip into a cauldron below.
                dripstone_tick(world, pos, &mut out);
            }
            TickFamily::CopperWeathering => {
                // WeatheringCopperCollection uses random ticks, not scheduled ticks.
            }
            TickFamily::RedstoneOre => {
                if bool_prop(state, Prop::Lit) {
                    set(world, pos, with_bool(state, Prop::Lit, false));
                    out.changed = true;
                }
            }
            TickFamily::RedstoneCircuit => redstone_tick(world, pos, state, payload, &mut out),
            TickFamily::DoorLike => door_tick(world, pos, state, &mut out),
            TickFamily::Container => container_tick(world, pos, state, &mut out),
            TickFamily::CommandLogic => command_logic_tick(world, pos, state, &mut out),
            TickFamily::Vegetation | TickFamily::Flower | TickFamily::MossSpread
            | TickFamily::Crop | TickFamily::Stem | TickFamily::Sapling => {
                support_check_tick(world, pos, state, &mut out);
            }
            _ => {}
        },
    }
    let _ = env;
    out
}

fn frosted_ice_tick<W: BlockWorldView>(
    env: TickEnv, world: &mut W, pos: Pos, state: BlockState,
    rng: &mut TickRng, out: &mut TickOutcome,
) {
    // FrostedIceBlock.tick: light > 11 - dampening increases cracking.
    let increase = env.block_brightness() > 11 - state.meta().light_emission
        || (env.raining_at && rng.chance(0.1));
    if increase {
        let age = int_prop(state, Prop::Age).unwrap_or(0);
        if age >= 3 {
            set_full(world, pos, BlockState(BlockKind::Water.first_state_id()));
            out.changed = true;
            out.particles.push(ParticleEvent { kind: ParticleKind::DrippingWater, pos, count: 1 });
            // propagateMelting: schedule neighbouring frosted ice to melt too.
            for &f in crate::generated::Facing::ALL {
                let np = offset(pos, f);
                if state_at(world, np).kind() == BlockKind::FrostedIce {
                    world.schedule_tick(np, 20 + rng.next_int(20));
                    out.scheduled.push(20 + rng.next_int(20));
                }
            }
            return;
        }
        set(world, pos, with_int(state, Prop::Age, age + 1));
        out.changed = true;
        out.sounds.push(SoundCue { id: "minecraft:block.glass.break", volume: 0.3, pitch: 1.2 });
    }
    let delay = 20 + rng.next_int(21);
    schedule(world, pos, delay, &mut out.scheduled);
}

fn brittle_ice_tick<W: BlockWorldView>(
    env: TickEnv, world: &mut W, pos: Pos, state: BlockState, out: &mut TickOutcome,
) {
    let age = int_prop(state, Prop::Age).unwrap_or(0);
    if age >= 2 || env.block_brightness() > 11 {
        set_full(world, pos, BlockState(BlockKind::Water.first_state_id()));
        out.changed = true;
    } else {
        set(world, pos, with_int(state, Prop::Age, age + 1));
        out.changed = true;
        schedule(world, pos, 24, &mut out.scheduled);
    }
}

/// Snow accumulation driven by weather ticks (`layers` 1..=8).
fn snow_accumulation_tick<W: BlockWorldView>(
    env: TickEnv, world: &mut W, pos: Pos, state: BlockState, out: &mut TickOutcome,
) {
    if !env.raining_at || env.block_brightness() > 11 { return; }
    let layers = int_prop(state, Prop::Layers).unwrap_or(1);
    if layers < 8 {
        set_full(world, pos, with_int(state, Prop::Layers, layers + 1));
        out.changed = true;
    }
}

fn fire_tick<W: BlockWorldView>(
    env: TickEnv, world: &mut W, pos: Pos, state: BlockState,
    rng: &mut TickRng, out: &mut TickOutcome,
) {
    // FireBlock.getFireTickDelay = 30 + nextInt(10).
    schedule(world, pos, 30 + rng.next_int(10), &mut out.scheduled);
    if !env.player_nearby && !env.allow_fire_ticks_away_from_player { return; }
    let age = int_prop(state, Prop::Age).unwrap_or(0);
    // Rain burnout: chance = 0.2 + age * 0.03.
    if !env.infiniburn_below && env.raining && rng.chance(0.2 + age as f64 * 0.03) {
        remove(world, pos);
        out.changed = true;
        out.sounds.push(SoundCue { id: "minecraft:block.fire.extinguish", volume: 1.0, pitch: 1.0 });
        return;
    }
    let new_age = (age + (rng.next_int(3) / 2) as u8).min(15);
    if new_age != age {
        set(world, pos, with_int(state, Prop::Age, new_age));
        out.changed = true;
    }
    // Spread to burnable neighbours when age allows.
    if !env.infiniburn_below && age >= 3 && rng.chance(0.25) {
        for &f in crate::generated::Facing::ALL {
            let np = offset(pos, f);
            if is_air(world, np)
                && state_at(world, down(np)).meta().is_opaque_full_cube()
                && random::has_flammable_neighbor(world, np)
            {
                let next_age = (age + (rng.next_int(5) / 4) as u8).min(15);
                set_full(world, np, with_int(BlockState(BlockKind::Fire.first_state_id()), Prop::Age, next_age));
                out.changed = true;
                out.particles.push(ParticleEvent { kind: ParticleKind::FireFlame, pos: up(np), count: 1 });
            }
        }
    }
}

fn dried_ghast_tick<W: BlockWorldView>(
    world: &mut W, pos: Pos, state: BlockState, out: &mut TickOutcome,
) {
    let hydration = int_prop(state, Prop::Hydration).unwrap_or(0);
    if bool_prop(state, Prop::Waterlogged) {
        if hydration < 3 {
            set(world, pos, with_int(state, Prop::Hydration, hydration + 1));
            out.changed = true;
            out.sounds.push(SoundCue { id: "minecraft:block.dried_ghast.transition", volume: 1.0, pitch: 1.0 });
        } else {
            // Host spawns the happy ghastling and removes the dried ghast.
            remove(world, pos);
            out.changed = true;
            out.sounds.push(SoundCue { id: "minecraft:entity.ghast.shriek", volume: 1.0, pitch: 1.0 });
        }
    } else if hydration > 0 {
        set(world, pos, with_int(state, Prop::Hydration, hydration - 1));
        out.changed = true;
    }
}

fn sculk_spread_tick<W: BlockWorldView>(
    world: &mut W, pos: Pos, state: BlockState, payload: u32, out: &mut TickOutcome,
) {
    // Charge-driven sculk spread: a scheduled tick with payload > 0 grows a
    // sculk / sculk vein neighbour when the target is replaceable.
    if payload == 0 { return; }
    let mut rng = TickRng::new(payload as u64, pos, state.kind());
    let f = rng.random_facing();
    let np = offset(pos, f);
    let target = state_at(world, np);
    if target.meta().replaceable || is_air(world, np) {
        let spread = if state.kind() == BlockKind::SculkVein {
            BlockKind::SculkVein
        } else if rng.chance(0.5) {
            BlockKind::SculkVein
        } else {
            BlockKind::Sculk
        };
        set_full(world, np, BlockState(spread.first_state_id()));
        out.changed = true;
        out.particles.push(ParticleEvent { kind: ParticleKind::SculkSoul, pos: up(np), count: 1 });
    }
}

fn fluid_tick<W: BlockWorldView>(
    env: TickEnv, world: &mut W, pos: Pos, state: BlockState,
    rng: &mut TickRng, out: &mut TickOutcome,
) {
    if state.kind() == BlockKind::Lava {
        // LiquidBlock.tick -> BubbleColumn update + LavaFluid.randomTick ignition.
        let below = state_at(world, down(pos));
        if below.kind() == BlockKind::Water || below.kind() == BlockKind::BubbleColumn {
            out.particles.push(ParticleEvent { kind: ParticleKind::Lava, pos, count: 1 });
        }
        super::random::noop_lava_ignition(env, world, pos, rng, out);
    }
}

fn bubble_column_tick<W: BlockWorldView>(
    world: &mut W, pos: Pos, state: BlockState, out: &mut TickOutcome,
) {
    let below = state_at(world, down(pos));
    if below.kind() == BlockKind::Lava || below.kind() == BlockKind::Campfire
        || below.kind() == BlockKind::SoulCampfire || below.kind() == BlockKind::MagmaBlock
    {
        let dragging = bool_prop(state, Prop::Drag);
        set(world, pos, with_bool(state, Prop::Drag, !dragging));
        out.changed = true;
    }
}

fn leaves_distance_tick<W: BlockWorldView>(
    world: &mut W, pos: Pos, state: BlockState, out: &mut TickOutcome,
) {
    let cur = int_prop(state, Prop::Distance).unwrap_or(7);
    let mut best = 7u8;
    for &f in crate::generated::Facing::ALL {
        let n = state_at(world, offset(pos, f));
        if crate::generated::is_logs(n.kind()) {
            best = 1;
            break;
        }
        if TickFamily::of(n.kind()) == TickFamily::Leaves {
            let nd = int_prop(n, Prop::Distance).unwrap_or(7);
            let cand = nd.saturating_add(1);
            if cand < best { best = cand; }
        }
    }
    if best != cur {
        set(world, pos, with_int(state, Prop::Distance, best));
        out.changed = true;
    }
}

fn support_check_tick<W: BlockWorldView>(
    world: &mut W, pos: Pos, state: BlockState, out: &mut TickOutcome,
) {
    let kind = state.kind();
    let supported = match kind {
        BlockKind::Cactus | BlockKind::SugarCane | BlockKind::Bamboo
        | BlockKind::Kelp | BlockKind::KelpPlant | BlockKind::Seagrass
        | BlockKind::TallSeagrass | BlockKind::ChorusPlant => {
            let below = state_at(world, down(pos)).kind();
            matches!(below,
                BlockKind::Sand | BlockKind::RedSand | BlockKind::Dirt
                | BlockKind::GrassBlock | BlockKind::Podzol | BlockKind::Farmland
                | BlockKind::Water | BlockKind::EndStone | BlockKind::ChorusPlant
                | BlockKind::Bamboo | BlockKind::BambooSapling | BlockKind::SugarCane
                | BlockKind::Cactus | BlockKind::Kelp | BlockKind::KelpPlant
                | BlockKind::Gravel | BlockKind::CoarseDirt
            )
        }
        BlockKind::WeepingVines | BlockKind::WeepingVinesPlant
        | BlockKind::TwistingVines | BlockKind::TwistingVinesPlant
        | BlockKind::CaveVines | BlockKind::CaveVinesPlant
        | BlockKind::PaleHangingMoss => {
            state_at(world, up(pos)).meta().is_opaque_full_cube()
        }
        _ => true,
    };
    if !supported {
        remove(world, pos);
        out.changed = true;
    }
}

fn dripstone_tick<W: BlockWorldView>(world: &mut W, pos: Pos, out: &mut TickOutcome) {
    let below = down(pos);
    let cauldron = match state_at(world, below).kind() {
        BlockKind::Cauldron => Some(BlockKind::WaterCauldron),
        BlockKind::WaterCauldron => Some(BlockKind::WaterCauldron),
        _ => None,
    };
    if let Some(k) = cauldron {
        set_full(world, below, BlockState(k.first_state_id()));
        out.changed = true;
        out.particles.push(ParticleEvent { kind: ParticleKind::DrippingWater, pos: below, count: 1 });
    }
}

fn redstone_tick<W: BlockWorldView>(
    world: &mut W, pos: Pos, state: BlockState, payload: u32, out: &mut TickOutcome,
) {
    match state.kind() {
        BlockKind::RedstoneLamp => {
            if bool_prop(state, Prop::Lit) {
                set(world, pos, with_bool(state, Prop::Lit, false));
                out.changed = true;
            }
        }
        BlockKind::RedstoneTorch | BlockKind::RedstoneWallTorch => {
            if !bool_prop(state, Prop::Lit) {
                set(world, pos, with_bool(state, Prop::Lit, true));
                out.changed = true;
            }
        }
        BlockKind::Repeater | BlockKind::Comparator => {
            let _ = payload;
            // DiodeBlock.tick updates the powered state from input; stateful
            // redstone evaluation is handled by `behavior::redstone`.
        }
        BlockKind::Observer => {
            if bool_prop(state, Prop::Powered) {
                set(world, pos, with_bool(state, Prop::Powered, false));
                out.changed = true;
            }
        }
        kind if crate::generated::is_buttons(kind) && bool_prop(state, Prop::Powered) => {
            set(world, pos, with_bool(state, Prop::Powered, false));
            out.changed = true;
        }
        _ => {}
    }
}

fn door_tick<W: BlockWorldView>(
    world: &mut W, pos: Pos, state: BlockState, out: &mut TickOutcome,
) {
    // TrapDoorBlock / FenceGateBlock scheduled tick closes the door.
    if bool_prop(state, Prop::Open) {
        set(world, pos, with_bool(state, Prop::Open, false));
        out.changed = true;
    }
}

fn container_tick<W: BlockWorldView>(
    world: &mut W, pos: Pos, state: BlockState, out: &mut TickOutcome,
) {
    match state.kind() {
        BlockKind::EnderChest | BlockKind::Chest | BlockKind::TrappedChest
        | BlockKind::Barrel | BlockKind::ShulkerBox => {
            if bool_prop(state, Prop::Open) {
                set(world, pos, with_bool(state, Prop::Open, false));
                out.changed = true;
            }
        }
        BlockKind::Hopper => {
            // HopperBlock.tick handles cooldown via its block entity.
        }
        _ => {}
    }
}

fn command_logic_tick<W: BlockWorldView>(
    world: &mut W, pos: Pos, state: BlockState, out: &mut TickOutcome,
) {
    match state.kind() {
        BlockKind::SuspiciousSand | BlockKind::SuspiciousGravel => {
            // BrushableBlock.tick clears the dusted stage after 32 ticks.
            if int_prop(state, Prop::Dusted).unwrap_or(0) != 0 {
                set(world, pos, with_int(state, Prop::Dusted, 0));
                out.changed = true;
            }
        }
        BlockKind::CreakingHeart
            if matches!(state.get(Prop::CreakingHeartState), Some(crate::generated::Value::Awake)) =>
        {
            set(world, pos, state.with(Prop::CreakingHeartState, crate::generated::Value::Dormant));
            out.changed = true;
        }
        BlockKind::LightningRod if bool_prop(state, Prop::Powered) => {
            set(world, pos, with_bool(state, Prop::Powered, false));
            out.changed = true;
        }
        _ => {}
    }
}

/// Explicit copper oxidation transitions (15 weathering families × 3 stages).
pub const fn next_copper_kind(kind: BlockKind) -> Option<BlockKind> {
    use BlockKind::*;
    Some(match kind {
        CopperBlock => ExposedCopper,
        ExposedCopper => WeatheredCopper,
        WeatheredCopper => OxidizedCopper,
        CutCopper => ExposedCutCopper,
        ExposedCutCopper => WeatheredCutCopper,
        WeatheredCutCopper => OxidizedCutCopper,
        ChiseledCopper => ExposedChiseledCopper,
        ExposedChiseledCopper => WeatheredChiseledCopper,
        WeatheredChiseledCopper => OxidizedChiseledCopper,
        CutCopperStairs => ExposedCutCopperStairs,
        ExposedCutCopperStairs => WeatheredCutCopperStairs,
        WeatheredCutCopperStairs => OxidizedCutCopperStairs,
        CutCopperSlab => ExposedCutCopperSlab,
        ExposedCutCopperSlab => WeatheredCutCopperSlab,
        WeatheredCutCopperSlab => OxidizedCutCopperSlab,
        CopperDoor => ExposedCopperDoor,
        ExposedCopperDoor => WeatheredCopperDoor,
        WeatheredCopperDoor => OxidizedCopperDoor,
        CopperTrapdoor => ExposedCopperTrapdoor,
        ExposedCopperTrapdoor => WeatheredCopperTrapdoor,
        WeatheredCopperTrapdoor => OxidizedCopperTrapdoor,
        CopperBars => ExposedCopperBars,
        ExposedCopperBars => WeatheredCopperBars,
        WeatheredCopperBars => OxidizedCopperBars,
        CopperGrate => ExposedCopperGrate,
        ExposedCopperGrate => WeatheredCopperGrate,
        WeatheredCopperGrate => OxidizedCopperGrate,
        CopperBulb => ExposedCopperBulb,
        ExposedCopperBulb => WeatheredCopperBulb,
        WeatheredCopperBulb => OxidizedCopperBulb,
        CopperLantern => ExposedCopperLantern,
        ExposedCopperLantern => WeatheredCopperLantern,
        WeatheredCopperLantern => OxidizedCopperLantern,
        CopperChest => ExposedCopperChest,
        ExposedCopperChest => WeatheredCopperChest,
        WeatheredCopperChest => OxidizedCopperChest,
        CopperGolemStatue => ExposedCopperGolemStatue,
        ExposedCopperGolemStatue => WeatheredCopperGolemStatue,
        WeatheredCopperGolemStatue => OxidizedCopperGolemStatue,
        LightningRod => ExposedLightningRod,
        ExposedLightningRod => WeatheredLightningRod,
        WeatheredLightningRod => OxidizedLightningRod,
        CopperChain => ExposedCopperChain,
        ExposedCopperChain => WeatheredCopperChain,
        WeatheredCopperChain => OxidizedCopperChain,
        _ => return None,
    })
}

/// Copy all shared properties from `old` into the default state of `next_kind`.
pub(crate) fn transfer_props(old: BlockState, next_kind: BlockKind) -> BlockState {
    let mut next = BlockState(next_kind.first_state_id());
    for &prop in crate::generated::Prop::ALL {
        if let Some(v) = old.get(prop) {
            next = next.with(prop, v);
        }
    }
    next
}
