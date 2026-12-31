//! Vanilla 26.4.1 `BonemealableBlock` implementation.
//!
//! Sources: `joined-26.4.1.jar` bytecode for `CropBlock`, `BeetrootBlock`,
//! `TorchflowerCropBlock`, `PitcherCropBlock`, `StemBlock`, `SaplingBlock`,
//! `MangrovePropaguleBlock`, `BambooSaplingBlock`, `BambooStalkBlock`,
//! `CocoaBlock`, `SweetBerryBushBlock`, `MushroomBlock`, `GrassBlock`,
//! `TallGrassBlock`, `BushBlock`, `SeaPickleBlock`, `SeagrassBlock`,
//! `CaveVinesBlock`, `HangingMossBlock`, `BigDripleafBlock`,
//! `SmallDripleafBlock`, `GlowLichenBlock`, `NetherrackBlock`,
//! `NyliumBlock`, `MossyCarpetBlock`, `GrowingPlantHeadBlock`, etc.

use crate::generated::{BlockKind, BlockState, CollisionKind, Facing, Prop, Value};
use crate::traits::BlockWorldView;

use super::classification::TickFamily;
use super::presentation::{ParticleEvent, ParticleKind, SoundCue};
use super::{
    Pos, TickEnv, TickRng, bool_prop, down, int_prop, is_air, offset, set_full,
    state_at, up, with_bool, with_int,
};

/// Deterministic result of `plan_bonemeal` without mutating a world.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BonemealPlan {
    /// Whether the action would change at least one block.
    pub changed: bool,
    /// Planned state replacements `(pos, new_state)`.
    pub changes: Vec<(Pos, BlockState)>,
    /// Host should run worldgen tree / huge-mushroom / huge-fungus placement.
    pub tree_growth: Option<BlockKind>,
    /// Sounds emitted by the action.
    pub sounds: Vec<SoundCue>,
    /// Particles emitted by the action.
    pub particles: Vec<ParticleEvent>,
    /// Scheduled tick delays requested by the action.
    pub scheduled: Vec<u32>,
}

/// Result of applying bone meal through [`super::VanillaTicking::perform_bonemeal`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BonemealOutcome {
    /// Whether the world was mutated (or a host tree-growth action requested).
    pub changed: bool,
    /// Applied state replacements `(pos, new_state)`.
    pub changes: Vec<(Pos, BlockState)>,
    /// Host should run worldgen tree / huge-mushroom / huge-fungus placement.
    pub tree_growth: Option<BlockKind>,
    /// Sounds emitted by the action.
    pub sounds: Vec<SoundCue>,
    /// Particles emitted by the action.
    pub particles: Vec<ParticleEvent>,
    /// Scheduled tick delays requested by the action.
    pub scheduled: Vec<u32>,
}

/// Vanilla `CropBlock.getBonemealAgeIncrease` / `BeetrootBlock` / `TorchflowerCropBlock`.
///
/// `seed` substitutes for `RandomSource.nextInt(4)`: most crops gain 2..=5
/// (`Mth.nextInt(random, 2, 5)`), beetroot gains `increase / 3` (0..=1),
/// torchflower crop gains exactly 1, and pitcher crop always grows one stage.
pub const fn bonemeal_age_increase(kind: BlockKind, seed: u64) -> u8 {
    match kind {
        BlockKind::Wheat | BlockKind::Carrots | BlockKind::Potatoes => {
            2 + (seed % 4) as u8
        }
        BlockKind::Beetroots => match seed % 4 {
            0 => 0,
            _ => 1,
        },
        BlockKind::TorchflowerCrop => 1,
        BlockKind::PitcherCrop => 1,
        _ => 0,
    }
}

fn max_age(kind: BlockKind) -> u8 {
    match kind {
        BlockKind::Beetroots | BlockKind::SweetBerryBush | BlockKind::Cocoa => 3,
        BlockKind::TorchflowerCrop => 2,
        BlockKind::PitcherCrop => 4,
        _ => 7,
    }
}

fn is_grass_like_spreader(kind: BlockKind) -> bool {
    matches!(kind,
        BlockKind::ShortGrass | BlockKind::Fern | BlockKind::Bush | BlockKind::RedShrub
        | BlockKind::ShortDryGrass | BlockKind::TallDryGrass | BlockKind::FireflyBush
        | BlockKind::Sunflower | BlockKind::Lilac | BlockKind::RoseBush | BlockKind::Peony
        | BlockKind::PinkPetals | BlockKind::Wildflowers | BlockKind::LeafLitter
        | BlockKind::ShelfMushroom
    )
}

fn is_bonemealable_kind(kind: BlockKind) -> bool {
    match TickFamily::of(kind) {
        TickFamily::Crop | TickFamily::Stem | TickFamily::Sapling
        | TickFamily::MangrovePropagule | TickFamily::BambooSapling
        | TickFamily::BambooStalk | TickFamily::SweetBerryBush | TickFamily::Cocoa
        | TickFamily::Seagrass | TickFamily::SeaPickle | TickFamily::Mushroom
        | TickFamily::NetherFungus | TickFamily::CaveVines | TickFamily::HangingMoss
        | TickFamily::MossSpread => true,
        TickFamily::Vegetation | TickFamily::Flower => is_grass_like_spreader(kind),
        _ => matches!(kind,
            BlockKind::GrassBlock | BlockKind::Netherrack
            | BlockKind::CrimsonNylium | BlockKind::WarpedNylium
            | BlockKind::Kelp | BlockKind::KelpPlant
            | BlockKind::WeepingVines | BlockKind::WeepingVinesPlant
            | BlockKind::TwistingVines | BlockKind::TwistingVinesPlant
        ),
    }
}

/// Vanilla `BonemealableBlock.isValidBonemealTarget` + `isBonemealSuccess`
/// collapsed into the state-only predicate exposed by [`super::VanillaTicking`].
///
/// Vanilla's `isBonemealSuccess` draws a random roll for saplings (0.45),
/// azaleas (0.45) and mushrooms (0.40). This API has no seed parameter, so it
/// reports whether the block is a valid target; [`plan_bonemeal`] and
/// [`super::VanillaTicking::perform_bonemeal`] apply the vanilla probabilities
/// using their deterministic seed.
pub fn is_bonemeal_success(state: BlockState, _pos: Pos, _env: TickEnv) -> bool {
    let kind = state.kind();
    if !is_bonemealable_kind(kind) {
        return false;
    }
    match kind {
        BlockKind::Wheat | BlockKind::Carrots | BlockKind::Potatoes => {
            int_prop(state, Prop::Age).unwrap_or(0) < 7
        }
        BlockKind::Beetroots => int_prop(state, Prop::Age).unwrap_or(0) < 3,
        BlockKind::TorchflowerCrop => int_prop(state, Prop::Age).unwrap_or(0) < 2,
        BlockKind::PitcherCrop => int_prop(state, Prop::Age).unwrap_or(0) < 4,
        BlockKind::PumpkinStem | BlockKind::MelonStem => {
            int_prop(state, Prop::Age).unwrap_or(0) < 7
        }
        BlockKind::SweetBerryBush => int_prop(state, Prop::Age).unwrap_or(0) < 3,
        BlockKind::Cocoa => int_prop(state, Prop::Age).unwrap_or(0) < 2,
        BlockKind::MangrovePropagule => {
            bool_prop(state, Prop::Hanging) && int_prop(state, Prop::Age).unwrap_or(0) < 4
                || !bool_prop(state, Prop::Hanging)
        }
        BlockKind::CaveVines | BlockKind::CaveVinesPlant => !bool_prop(state, Prop::Berries),
        BlockKind::WeepingVines | BlockKind::TwistingVines
        | BlockKind::WeepingVinesPlant | BlockKind::TwistingVinesPlant
        | BlockKind::Kelp | BlockKind::KelpPlant => {
            int_prop(state, Prop::Age).unwrap_or(0) < 25
        }
        _ => true,
    }
}

/// Build the deterministic result of bone meal without mutating a world.
///
/// Self-growth crops and tree-growth events are exact. Spread families
/// (grass/flowers/nylium/moss) choose candidate positions deterministically
/// from `seed` assuming open air above soil, because this API receives no
/// world view; [`perform_bonemeal`] performs the world-aware search.
pub fn plan_bonemeal(state: BlockState, pos: Pos, _env: TickEnv, seed: u64) -> BonemealPlan {
    let kind = state.kind();
    let mut plan = BonemealPlan::default();
    if !is_bonemeal_success(state, pos, _env) {
        return plan;
    }
    let mut rng = TickRng::new(seed, pos, kind);

    // Random-roll success overrides (vanilla isBonemealSuccess probabilities).
    match kind {
        BlockKind::OakSapling | BlockKind::SpruceSapling | BlockKind::BirchSapling
        | BlockKind::JungleSapling | BlockKind::AcaciaSapling | BlockKind::CherrySapling
        | BlockKind::DarkOakSapling | BlockKind::PaleOakSapling | BlockKind::PoplarSapling
        | BlockKind::Azalea | BlockKind::FloweringAzalea if !rng.chance(0.45) => {
            return plan;
        }
        BlockKind::BrownMushroom | BlockKind::RedMushroom
        | BlockKind::CrimsonFungus | BlockKind::WarpedFungus if !rng.chance(0.40) => {
            return plan;
        }
        _ => {}
    }

    match kind {
        BlockKind::Wheat | BlockKind::Carrots | BlockKind::Potatoes | BlockKind::Beetroots => {
            let age = int_prop(state, Prop::Age).unwrap_or(0);
            let inc = bonemeal_age_increase(kind, rng.next_u64());
            let new_age = age.saturating_add(inc).min(max_age(kind));
            let next = with_int(state, Prop::Age, new_age);
            plan.changes.push((pos, next));
            plan.changed = true;
        }
        BlockKind::TorchflowerCrop => {
            let age = int_prop(state, Prop::Age).unwrap_or(0);
            let new_age = age.saturating_add(1).min(2);
            let next = if new_age >= 2 {
                BlockState(BlockKind::Torchflower.first_state_id())
            } else {
                with_int(state, Prop::Age, new_age)
            };
            plan.changes.push((pos, next));
            plan.changed = true;
        }
        BlockKind::PitcherCrop => {
            let age = int_prop(state, Prop::Age).unwrap_or(0);
            if age < 4 {
                let new_age = age + 1;
                let lower = with_int(state, Prop::Age, new_age)
                    .with(Prop::Half, Value::Lower);
                let upper = with_int(state, Prop::Age, new_age)
                    .with(Prop::Half, Value::Upper);
                if state.get(Prop::Half) == Some(Value::Upper) {
                    plan.changes.push((down(pos), lower));
                    plan.changes.push((pos, upper));
                } else {
                    plan.changes.push((pos, lower));
                    if new_age >= 3 {
                        plan.changes.push((up(pos), upper));
                    }
                }
                plan.changed = true;
            }
        }
        BlockKind::PumpkinStem | BlockKind::MelonStem => {
            let age = int_prop(state, Prop::Age).unwrap_or(0);
            let inc = 2 + rng.next_int(4) as u8;
            let new_age = age.saturating_add(inc).min(7);
            plan.changes.push((pos, with_int(state, Prop::Age, new_age)));
            plan.changed = true;
        }
        BlockKind::Cocoa | BlockKind::SweetBerryBush => {
            let age = int_prop(state, Prop::Age).unwrap_or(0);
            let max = max_age(kind);
            if age < max {
                let new_age = (age + 1).min(max);
                plan.changes.push((pos, with_int(state, Prop::Age, new_age)));
                plan.changed = true;
            }
        }
        BlockKind::MangrovePropagule => {
            if bool_prop(state, Prop::Hanging) {
                let age = int_prop(state, Prop::Age).unwrap_or(0);
                if age < 4 {
                    plan.changes.push((pos, with_int(state, Prop::Age, age + 1)));
                    plan.changed = true;
                }
            } else {
                plan.tree_growth = Some(kind);
                plan.changed = true;
            }
        }
        BlockKind::OakSapling | BlockKind::SpruceSapling | BlockKind::BirchSapling
        | BlockKind::JungleSapling | BlockKind::AcaciaSapling | BlockKind::CherrySapling
        | BlockKind::DarkOakSapling | BlockKind::PaleOakSapling | BlockKind::PoplarSapling
        | BlockKind::Azalea | BlockKind::FloweringAzalea
        | BlockKind::BrownMushroom | BlockKind::RedMushroom
        | BlockKind::CrimsonFungus | BlockKind::WarpedFungus => {
            plan.tree_growth = Some(kind);
            plan.changed = true;
        }
        BlockKind::BambooSapling => {
            let next = with_int(BlockState(BlockKind::Bamboo.first_state_id()), Prop::Stage, 0);
            plan.changes.push((up(pos), next));
            plan.changed = true;
        }
        BlockKind::Bamboo => {
            let count = 1 + rng.next_int(2);
            let mut target = up(pos);
            for _ in 0..count {
                let next = with_int(BlockState(BlockKind::Bamboo.first_state_id()), Prop::Stage, 0);
                plan.changes.push((target, next));
                target = up(target);
            }
            plan.changed = true;
        }
        BlockKind::Seagrass => {
            let lower = BlockState(BlockKind::TallSeagrass.first_state_id())
                .with(Prop::Half, Value::Lower);
            let upper = BlockState(BlockKind::TallSeagrass.first_state_id())
                .with(Prop::Half, Value::Upper);
            plan.changes.push((pos, lower));
            plan.changes.push((up(pos), upper));
            plan.changed = true;
        }
        BlockKind::ShortGrass => {
            let lower = BlockState(BlockKind::TallGrass.first_state_id())
                .with(Prop::Half, Value::Lower);
            let upper = BlockState(BlockKind::TallGrass.first_state_id())
                .with(Prop::Half, Value::Upper);
            plan.changes.push((pos, lower));
            plan.changes.push((up(pos), upper));
            plan.changed = true;
        }
        BlockKind::Fern => {
            let lower = BlockState(BlockKind::LargeFern.first_state_id())
                .with(Prop::Half, Value::Lower);
            let upper = BlockState(BlockKind::LargeFern.first_state_id())
                .with(Prop::Half, Value::Upper);
            plan.changes.push((pos, lower));
            plan.changes.push((up(pos), upper));
            plan.changed = true;
        }
        BlockKind::CaveVines | BlockKind::CaveVinesPlant => {
            plan.changes.push((pos, with_bool(state, Prop::Berries, true)));
            plan.changed = true;
        }
        BlockKind::PaleHangingMoss => {
            let target = down(pos);
            plan.changes.push((pos, with_bool(state, Prop::Tip, false)));
            plan.changes.push((target, with_bool(state, Prop::Tip, true)));
            plan.changed = true;
        }
        BlockKind::GlowLichen => {
            let f = Facing::ALL[rng.next_int(6) as usize];
            let target = offset(pos, f);
            let prop = match f {
                Facing::North => Prop::South,
                Facing::South => Prop::North,
                Facing::East => Prop::West,
                Facing::West => Prop::East,
                Facing::Up => Prop::Down,
                Facing::Down => Prop::Up,
            };
            let next = with_bool(BlockState(BlockKind::GlowLichen.first_state_id()), prop, true);
            plan.changes.push((target, next));
            plan.changed = true;
        }
        BlockKind::BigDripleaf => {
            let facing = state.get(Prop::Facing).unwrap_or(Facing::North.to_value());
            let stem = BlockState(BlockKind::BigDripleafStem.first_state_id())
                .with(Prop::Facing, facing);
            let top = BlockState(BlockKind::BigDripleaf.first_state_id())
                .with(Prop::Facing, facing);
            plan.changes.push((up(pos), stem));
            plan.changes.push((up(up(pos)), top));
            plan.changed = true;
        }
        BlockKind::SmallDripleaf => {
            let facing = state.get(Prop::Facing).unwrap_or(Facing::North.to_value());
            let lower = if state.get(Prop::Half) == Some(Value::Upper) { down(pos) } else { pos };
            let height = 2 + rng.next_int(3) as i32;
            for i in 0..height {
                let target = (lower.0, lower.1 + i, lower.2);
                let is_top = i == height - 1;
                let mut next = BlockState(if is_top {
                    BlockKind::BigDripleaf.first_state_id()
                } else {
                    BlockKind::BigDripleafStem.first_state_id()
                });
                next = next.with(Prop::Facing, facing);
                plan.changes.push((target, next));
            }
            plan.changed = true;
        }
        BlockKind::Kelp | BlockKind::KelpPlant => {
            let mut age = int_prop(state, Prop::Age).unwrap_or(0);
            if age >= 25 { return plan; }
            let mut target = up(pos);
            let count = 1 + rng.next_int(2);
            for _ in 0..count {
                age = (age + 1).min(25);
                let next = with_int(
                    BlockState(BlockKind::KelpPlant.first_state_id()),
                    Prop::Age,
                    age,
                );
                plan.changes.push((target, next));
                target = up(target);
            }
            plan.changed = true;
        }
        BlockKind::WeepingVines | BlockKind::WeepingVinesPlant
        | BlockKind::TwistingVines | BlockKind::TwistingVinesPlant => {
            let mut age = int_prop(state, Prop::Age).unwrap_or(0);
            if age >= 25 { return plan; }
            let downwards = matches!(kind, BlockKind::WeepingVines | BlockKind::WeepingVinesPlant);
            let mut target = if downwards { down(pos) } else { up(pos) };
            let count = 1 + rng.next_int(2);
            for _ in 0..count {
                age = (age + 1).min(25);
                let next = with_int(
                    BlockState(kind.first_state_id()),
                    Prop::Age,
                    age,
                );
                plan.changes.push((target, next));
                target = if downwards { down(target) } else { up(target) };
            }
            plan.changed = true;
        }
        BlockKind::SeaPickle => {
            let pickles = int_prop(state, Prop::Pickles).unwrap_or(1);
            if pickles < 4 {
                plan.changes.push((pos, with_int(state, Prop::Pickles, pickles + 1)));
                plan.changed = true;
            }
        }
        BlockKind::GrassBlock => {
            let dx = rng.next_int(3) as i32 - 1;
            let dy = rng.next_int(3) as i32 - 1;
            let dz = rng.next_int(3) as i32 - 1;
            let target = (pos.0 + dx, pos.1 + dy + 1, pos.2 + dz);
            let plant = if rng.chance(0.35) {
                BlockKind::ShortGrass
            } else if rng.chance(0.15) {
                BlockKind::Fern
            } else {
                BlockKind::Dandelion
            };
            plan.changes.push((target, BlockState(plant.first_state_id())));
            plan.changed = true;
        }
        BlockKind::Netherrack => {
            let dx = rng.next_int(3) as i32 - 1;
            let dy = rng.next_int(3) as i32 - 1;
            let dz = rng.next_int(3) as i32 - 1;
            let target = (pos.0 + dx, pos.1 + dy, pos.2 + dz);
            let nylium = if rng.next_bool() {
                BlockKind::WarpedNylium
            } else {
                BlockKind::CrimsonNylium
            };
            plan.changes.push((target, BlockState(nylium.first_state_id())));
            plan.changed = true;
        }
        BlockKind::CrimsonNylium | BlockKind::WarpedNylium => {
            let root = if kind == BlockKind::CrimsonNylium {
                BlockKind::CrimsonRoots
            } else {
                BlockKind::WarpedRoots
            };
            plan.changes.push((up(pos), BlockState(root.first_state_id())));
            plan.changed = true;
        }
        BlockKind::ShelfMushroom => {
            let f = Facing::ALL[rng.next_int(4) as usize];
            plan.changes.push((offset(pos, f), state));
            plan.changed = true;
        }
        BlockKind::RootedDirt => {
            plan.changes.push((up(pos), BlockState(BlockKind::HangingRoots.first_state_id())));
            plan.changed = true;
        }
        kind if is_grass_like_spreader(kind) => {
            let dx = rng.next_int(3) as i32 - 1;
            let dz = rng.next_int(3) as i32 - 1;
            let target = if dx == 0 && dz == 0 { (pos.0 + 1, pos.1, pos.2) } else { (pos.0 + dx, pos.1, pos.2 + dz) };
            plan.changes.push((target, state));
            plan.changed = true;
        }
        kind if matches!(TickFamily::of(kind), TickFamily::MossSpread) => {
            let dx = rng.next_int(3) as i32 - 1;
            let dz = rng.next_int(3) as i32 - 1;
            let target = (pos.0 + dx, pos.1 + 1, pos.2 + dz);
            plan.changes.push((target, BlockState(BlockKind::ShortGrass.first_state_id())));
            plan.changed = true;
        }
        _ => {}
    }
    if plan.changed {
        plan.particles.push(ParticleEvent { kind: ParticleKind::BoneMeal, pos, count: 8 });
    }
    plan
}

/// Apply vanilla `performBonemeal` to `world`.
pub fn perform_bonemeal<W: BlockWorldView>(
    world: &mut W, pos: Pos, state: BlockState, env: TickEnv, seed: u64,
) -> BonemealOutcome {
    let kind = state.kind();
    if !is_bonemeal_success(state, pos, env) {
        return BonemealOutcome::default();
    }
    let mut rng = TickRng::new(seed, pos, kind);
    let mut out = BonemealOutcome::default();

    // Vanilla isBonemealSuccess probability rolls.
    match kind {
        BlockKind::OakSapling | BlockKind::SpruceSapling | BlockKind::BirchSapling
        | BlockKind::JungleSapling | BlockKind::AcaciaSapling | BlockKind::CherrySapling
        | BlockKind::DarkOakSapling | BlockKind::PaleOakSapling | BlockKind::PoplarSapling
        | BlockKind::Azalea | BlockKind::FloweringAzalea if !rng.chance(0.45) => {
            return out;
        }
        BlockKind::BrownMushroom | BlockKind::RedMushroom
        | BlockKind::CrimsonFungus | BlockKind::WarpedFungus if !rng.chance(0.40) => {
            return out;
        }
        _ => {}
    }

    match kind {
        BlockKind::Wheat | BlockKind::Carrots | BlockKind::Potatoes | BlockKind::Beetroots => {
            let age = int_prop(state, Prop::Age).unwrap_or(0);
            let inc = bonemeal_age_increase(kind, rng.next_u64());
            let new_age = age.saturating_add(inc).min(max_age(kind));
            apply(world, &mut out, pos, with_int(state, Prop::Age, new_age));
        }
        BlockKind::TorchflowerCrop => {
            let age = int_prop(state, Prop::Age).unwrap_or(0);
            let new_age = age.saturating_add(1).min(2);
            let next = if new_age >= 2 {
                BlockState(BlockKind::Torchflower.first_state_id())
            } else {
                with_int(state, Prop::Age, new_age)
            };
            apply(world, &mut out, pos, next);
        }
        BlockKind::PitcherCrop => {
            // Resolve the lower half whichever half was clicked.
            let (lower_pos, lower_state) = if state.get(Prop::Half) == Some(Value::Upper) {
                let lp = down(pos);
                let ls = state_at(world, lp);
                if ls.kind() != BlockKind::PitcherCrop { return out; }
                (lp, ls)
            } else {
                (pos, state)
            };
            let age = int_prop(lower_state, Prop::Age).unwrap_or(0);
            if age >= 4 { return out; }
            let new_age = (age + 1).min(4);
            let lower = with_int(lower_state, Prop::Age, new_age)
                .with(Prop::Half, Value::Lower);
            let upper = with_int(lower_state, Prop::Age, new_age)
                .with(Prop::Half, Value::Upper);
            apply(world, &mut out, lower_pos, lower);
            if new_age >= 3 {
                apply(world, &mut out, up(lower_pos), upper);
            }
        }
        BlockKind::PumpkinStem | BlockKind::MelonStem => {
            let age = int_prop(state, Prop::Age).unwrap_or(0);
            let inc = 2 + rng.next_int(4) as u8;
            let new_age = age.saturating_add(inc).min(7);
            apply(world, &mut out, pos, with_int(state, Prop::Age, new_age));
        }
        BlockKind::Cocoa | BlockKind::SweetBerryBush => {
            let age = int_prop(state, Prop::Age).unwrap_or(0);
            let max = max_age(kind);
            if age < max {
                apply(world, &mut out, pos, with_int(state, Prop::Age, (age + 1).min(max)));
            }
        }
        BlockKind::MangrovePropagule => {
            if bool_prop(state, Prop::Hanging) {
                let age = int_prop(state, Prop::Age).unwrap_or(0);
                if age < 4 {
                    apply(world, &mut out, pos, with_int(state, Prop::Age, age + 1));
                }
            } else {
                out.tree_growth = Some(kind);
                out.changed = true;
            }
        }
        BlockKind::OakSapling | BlockKind::SpruceSapling | BlockKind::BirchSapling
        | BlockKind::JungleSapling | BlockKind::AcaciaSapling | BlockKind::CherrySapling
        | BlockKind::DarkOakSapling | BlockKind::PaleOakSapling | BlockKind::PoplarSapling
        | BlockKind::Azalea | BlockKind::FloweringAzalea
        | BlockKind::BrownMushroom | BlockKind::RedMushroom
        | BlockKind::CrimsonFungus | BlockKind::WarpedFungus => {
            out.tree_growth = Some(kind);
            out.changed = true;
        }
        BlockKind::BambooSapling => {
            if is_air(world, up(pos)) {
                let mut next = BlockState(BlockKind::Bamboo.first_state_id());
                next = with_int(next, Prop::Stage, 0);
                if next.has(Prop::Leaves) {
                    next = next.with(Prop::Leaves, Value::Small);
                }
                apply(world, &mut out, up(pos), next);
            }
        }
        BlockKind::Bamboo => {
            let mut top = pos;
            let mut height = 1u32;
            while height < 16 {
                let next = up(top);
                if state_at(world, next).kind() != BlockKind::Bamboo { break; }
                top = next;
                height += 1;
            }
            let count = 1 + rng.next_int(2);
            for i in 0..count {
                if height + i >= 16 { break; }
                let target = up(top);
                if !is_air(world, target) { break; }
                let mut next = with_int(BlockState(BlockKind::Bamboo.first_state_id()), Prop::Stage, 0);
                if next.has(Prop::Leaves) {
                    next = next.with(Prop::Leaves, Value::Small);
                }
                apply(world, &mut out, target, next);
                top = target;
            }
        }
        BlockKind::Seagrass => {
            let above = up(pos);
            if state_at(world, above).kind() == BlockKind::Water {
                let lower = BlockState(BlockKind::TallSeagrass.first_state_id())
                    .with(Prop::Half, Value::Lower);
                let upper = BlockState(BlockKind::TallSeagrass.first_state_id())
                    .with(Prop::Half, Value::Upper);
                apply(world, &mut out, pos, lower);
                apply(world, &mut out, above, upper);
            }
        }
        BlockKind::ShortGrass => {
            if is_air(world, up(pos)) {
                let lower = BlockState(BlockKind::TallGrass.first_state_id())
                    .with(Prop::Half, Value::Lower);
                let upper = BlockState(BlockKind::TallGrass.first_state_id())
                    .with(Prop::Half, Value::Upper);
                apply(world, &mut out, pos, lower);
                apply(world, &mut out, up(pos), upper);
            }
        }
        BlockKind::Fern => {
            if is_air(world, up(pos)) {
                let lower = BlockState(BlockKind::LargeFern.first_state_id())
                    .with(Prop::Half, Value::Lower);
                let upper = BlockState(BlockKind::LargeFern.first_state_id())
                    .with(Prop::Half, Value::Upper);
                apply(world, &mut out, pos, lower);
                apply(world, &mut out, up(pos), upper);
            }
        }
        BlockKind::CaveVines | BlockKind::CaveVinesPlant => {
            apply(world, &mut out, pos, with_bool(state, Prop::Berries, true));
        }
        BlockKind::PaleHangingMoss => {
            let mut tip = pos;
            while state_at(world, down(tip)).kind() == BlockKind::PaleHangingMoss {
                tip = down(tip);
            }
            let target = down(tip);
            if is_air(world, target) || state_at(world, target).meta().replaceable {
                apply(world, &mut out, tip, with_bool(state_at(world, tip), Prop::Tip, false));
                let grown = with_bool(BlockState(kind.first_state_id()), Prop::Tip, true);
                apply(world, &mut out, target, grown);
            }
        }
        BlockKind::Kelp | BlockKind::KelpPlant => {
            let mut age = int_prop(state, Prop::Age).unwrap_or(0);
            if age >= 25 { return out; }
            let mut target = up(pos);
            let count = 1 + rng.next_int(2);
            for _ in 0..count {
                if state_at(world, target).kind() != BlockKind::Water { break; }
                age = (age + 1).min(25);
                let next = with_int(
                    BlockState(BlockKind::KelpPlant.first_state_id()),
                    Prop::Age,
                    age,
                );
                apply(world, &mut out, target, next);
                target = up(target);
            }
        }
        BlockKind::WeepingVines | BlockKind::WeepingVinesPlant
        | BlockKind::TwistingVines | BlockKind::TwistingVinesPlant => {
            let mut age = int_prop(state, Prop::Age).unwrap_or(0);
            if age >= 25 { return out; }
            let downwards = matches!(kind, BlockKind::WeepingVines | BlockKind::WeepingVinesPlant);
            let mut target = if downwards { down(pos) } else { up(pos) };
            let count = 1 + rng.next_int(2);
            for _ in 0..count {
                let target_state = state_at(world, target);
                if !is_air(world, target) && target_state.kind() != kind { break; }
                age = (age + 1).min(25);
                let next = with_int(BlockState(kind.first_state_id()), Prop::Age, age);
                apply(world, &mut out, target, next);
                target = if downwards { down(target) } else { up(target) };
            }
        }
        BlockKind::SeaPickle => {
            let pickles = int_prop(state, Prop::Pickles).unwrap_or(1);
            if pickles < 4 {
                apply(world, &mut out, pos, with_int(state, Prop::Pickles, pickles + 1));
            } else {
                // Spread into nearby water above coral blocks.
                let mut placed = false;
                for dx in -2..=2i32 {
                    for dz in -2..=2i32 {
                        for dy in -2..=2i32 {
                            if dx == 0 && dy == 0 && dz == 0 { continue; }
                            let target = (pos.0 + dx, pos.1 + dy, pos.2 + dz);
                            if state_at(world, target).kind() == BlockKind::Water
                                && is_coral_block(state_at(world, down(target)).kind())
                                && rng.next_int(6) == 0
                            {
                                let n = 1 + rng.next_int(4);
                                let next = with_int(BlockState(kind.first_state_id()), Prop::Pickles, n as u8);
                                apply(world, &mut out, target, next);
                                placed = true;
                                break;
                            }
                        }
                        if placed { break; }
                    }
                    if placed { break; }
                }
            }
        }
        BlockKind::GrassBlock => {
            let mut placed = 0;
            for _ in 0..128 {
                let dx = rng.next_int(3) as i32 - 1;
                let dy = rng.next_int(3) as i32 - 2;
                let dz = rng.next_int(3) as i32 - 1;
                let target = (pos.0 + dx, pos.1 + dy, pos.2 + dz);
                let above = up(target);
                if !is_air(world, above) { continue; }
                let base = state_at(world, target).kind();
                if base != BlockKind::GrassBlock { continue; }
                let plant = if rng.chance(0.1) {
                    BlockKind::Fern
                } else if rng.chance(0.05) {
                    BlockKind::Dandelion
                } else if rng.chance(0.02) {
                    BlockKind::Poppy
                } else {
                    BlockKind::ShortGrass
                };
                apply(world, &mut out, above, BlockState(plant.first_state_id()));
                placed += 1;
                if placed >= 48 { break; }
            }
        }
        BlockKind::Netherrack => {
            for _ in 0..64 {
                let dx = rng.next_int(3) as i32 - 1;
                let dy = rng.next_int(3) as i32 - 1;
                let dz = rng.next_int(3) as i32 - 1;
                let target = (pos.0 + dx, pos.1 + dy, pos.2 + dz);
                if state_at(world, target).kind() == BlockKind::Netherrack {
                    let sprite = state_at(world, up(target));
                    if sprite.meta().can_occlude && sprite.meta().collision == CollisionKind::FullCube {
                        continue;
                    }
                    let nylium = if rng.next_bool() {
                        BlockKind::WarpedNylium
                    } else {
                        BlockKind::CrimsonNylium
                    };
                    apply(world, &mut out, target, BlockState(nylium.first_state_id()));
                    break;
                }
            }
        }
        BlockKind::CrimsonNylium | BlockKind::WarpedNylium => {
            let root = if kind == BlockKind::CrimsonNylium {
                BlockKind::CrimsonRoots
            } else {
                BlockKind::WarpedRoots
            };
            if is_air(world, up(pos)) {
                apply(world, &mut out, up(pos), BlockState(root.first_state_id()));
            }
        }
        BlockKind::ShelfMushroom => {
            if let Some(target) = find_spread_pos(world, pos, &mut rng) {
                apply(world, &mut out, target, state);
            }
        }
        BlockKind::RootedDirt => {
            if is_air(world, up(pos)) {
                apply(world, &mut out, up(pos), BlockState(BlockKind::HangingRoots.first_state_id()));
            }
        }
        BlockKind::GlowLichen => {
            let f = Facing::ALL[rng.next_int(6) as usize];
            let target = offset(pos, f);
            if is_air(world, target) || state_at(world, target).meta().replaceable {
                let mut next = BlockState(BlockKind::GlowLichen.first_state_id());
                let prop = match f {
                    Facing::North => Prop::South,
                    Facing::South => Prop::North,
                    Facing::East => Prop::West,
                    Facing::West => Prop::East,
                    Facing::Up => Prop::Down,
                    Facing::Down => Prop::Up,
                };
                next = with_bool(next, prop, true);
                apply(world, &mut out, target, next);
            }
        }
        BlockKind::BigDripleaf => {
            let above = up(pos);
            if is_air(world, above) {
                let facing = state.get(Prop::Facing).unwrap_or(Facing::North.to_value());
                let mut stem = BlockState(BlockKind::BigDripleafStem.first_state_id());
                stem = stem.with(Prop::Facing, facing);
                apply(world, &mut out, above, stem);
                let mut top = BlockState(BlockKind::BigDripleaf.first_state_id());
                top = top.with(Prop::Facing, facing);
                apply(world, &mut out, up(above), top);
            }
        }
        BlockKind::SmallDripleaf => {
            let facing = state.get(Prop::Facing).unwrap_or(Facing::North.to_value());
            let lower_here = state.get(Prop::Half) != Some(Value::Upper);
            let (lower_pos, upper_pos) = if lower_here {
                (pos, up(pos))
            } else {
                (down(pos), pos)
            };
            let height = 2 + rng.next_int(3) as i32;
            for i in 0..height {
                let target = (lower_pos.0, lower_pos.1 + i, lower_pos.2);
                let is_top = i == height - 1;
                let mut next = BlockState(if is_top {
                    BlockKind::BigDripleaf.first_state_id()
                } else {
                    BlockKind::BigDripleafStem.first_state_id()
                });
                next = next.with(Prop::Facing, facing);
                apply(world, &mut out, target, next);
            }
            let _ = upper_pos;
        }
        BlockKind::MossBlock | BlockKind::PaleMossBlock | BlockKind::MossCarpet
        | BlockKind::PaleMossCarpet | BlockKind::PinkPetals | BlockKind::Wildflowers
        | BlockKind::LeafLitter => {
            if kind == BlockKind::PinkPetals || kind == BlockKind::Wildflowers
                || kind == BlockKind::LeafLitter
            {
                let amount = int_prop(state, Prop::FlowerAmount).unwrap_or(1);
                if amount < 4 {
                    apply(world, &mut out, pos, with_int(state, Prop::FlowerAmount, amount + 1));
                } else if let Some(target) = find_spread_pos(world, pos, &mut rng) {
                    apply(world, &mut out, target, state);
                }
            } else if let Some(target) = find_spread_pos(world, pos, &mut rng) {
                let carpet = if kind == BlockKind::PaleMossBlock {
                    BlockKind::PaleMossCarpet
                } else {
                    BlockKind::MossCarpet
                };
                let next = if state.has(Prop::Bottom) {
                    with_bool(BlockState(carpet.first_state_id()), Prop::Bottom, true)
                } else {
                    BlockState(carpet.first_state_id())
                };
                apply(world, &mut out, target, next);
            }
        }
        kind if is_grass_like_spreader(kind) => {
            if let Some(target) = find_spread_pos(world, pos, &mut rng) {
                apply(world, &mut out, target, state);
            }
        }
        _ => {}
    }

    if out.changed {
        out.particles.push(ParticleEvent { kind: ParticleKind::BoneMeal, pos, count: 8 });
    }
    out
}

fn apply<W: BlockWorldView>(
    world: &mut W, out: &mut BonemealOutcome, pos: Pos, next: BlockState,
) {
    let old = state_at(world, pos);
    if old == next { return; }
    set_full(world, pos, next);
    out.changes.push((pos, next));
    out.changed = true;
    if !out.sounds.iter().any(|s| s.id == "minecraft:item.bone_meal.use") {
        out.sounds.push(SoundCue {
            id: "minecraft:item.bone_meal.use",
            volume: 1.0,
            pitch: 1.0,
        });
    }
}

fn is_coral_block(kind: BlockKind) -> bool {
    matches!(TickFamily::of(kind), TickFamily::Coral)
        && matches!(
            kind.as_str(),
            "minecraft:tube_coral_block"
                | "minecraft:brain_coral_block"
                | "minecraft:bubble_coral_block"
                | "minecraft:fire_coral_block"
                | "minecraft:horn_coral_block"
                | "minecraft:dead_tube_coral_block"
                | "minecraft:dead_brain_coral_block"
                | "minecraft:dead_bubble_coral_block"
                | "minecraft:dead_fire_coral_block"
                | "minecraft:dead_horn_coral_block"
        )
}

/// Vanilla `BonemealableBlock.findSpreadableNeighbourPos`: pick a random
/// horizontal neighbour at the same Y (or one above) that is air with a valid
/// soil block below.
fn find_spread_pos<W: BlockWorldView>(world: &W, pos: Pos, rng: &mut TickRng) -> Option<Pos> {
    const HORIZONTAL: [Facing; 4] =
        [Facing::North, Facing::South, Facing::West, Facing::East];
    let start = rng.next_int(4) as usize;
    for i in 0..4 {
        let f = HORIZONTAL[(start + i) % 4];
        let target = offset(pos, f);
        if is_air(world, target) && is_spread_soil(state_at(world, down(target)).kind()) {
            return Some(target);
        }
    }
    // Also allow same column one block higher for short vegetation.
    let above = up(pos);
    if is_air(world, above) && is_spread_soil(state_at(world, pos).kind()) {
        return Some(above);
    }
    None
}

fn is_spread_soil(kind: BlockKind) -> bool {
    matches!(kind,
        BlockKind::GrassBlock | BlockKind::Dirt | BlockKind::CoarseDirt
        | BlockKind::RootedDirt | BlockKind::Podzol | BlockKind::Mycelium
        | BlockKind::MossBlock | BlockKind::Mud | BlockKind::Farmland
        | BlockKind::MuddyMangroveRoots | BlockKind::PaleMossBlock
    )
}
