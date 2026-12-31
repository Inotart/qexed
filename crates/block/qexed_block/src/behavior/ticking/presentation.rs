//! Structured `animateTick`, sound events, particle events and
//! `BlockState.isPathfindable` descriptions.

use crate::generated::meta::{SoundSet, sound_events as generated_sound_events};
use crate::generated::{BlockKind, BlockState, Prop};
use crate::traits::SoundProfile;

use super::classification::TickFamily;
use super::{Pos, TickEnv, TickRng, bool_prop, int_prop};

/// Vanilla `PathComputationType`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PathKind { Air, Land, Water }

/// A single sound cue emitted by a tick or bone meal action.
#[derive(Clone, PartialEq, Debug)]
pub struct SoundCue {
    /// Vanilla sound event identifier (e.g. `"minecraft:block.fire.ambient"`).
    pub id: &'static str,
    pub volume: f32,
    pub pitch: f32,
}

/// Generated `SoundSet` events enriched with a family-derived ambient sound.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct SoundEvents {
    pub set: SoundSet,
    pub break_sound: &'static str,
    pub step_sound: &'static str,
    pub place_sound: &'static str,
    pub hit_sound: &'static str,
    pub fall_sound: &'static str,
    pub ambient: Option<&'static str>,
    pub volume: f32,
    pub pitch: f32,
}

/// Vanilla particle identifier used by `animateTick` / growth effects.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum ParticleKind {
    Smoke,
    LargeSmoke,
    FireFlame,
    SoulFireFlame,
    Lava,
    CampfireSmoke,
    DrippingWater,
    DrippingLava,
    DrippingHoney,
    Leaf,
    Snowflake,
    Firefly,
    SporeBlossom,
    Spore,
    Portal,
    EndRod,
    RedstoneDust,
    Note,
    Bubble,
    SculkSoul,
    CryObsidianTear,
    Honey,
    Wither,
    HappyVillager,
    BoneMeal,
    Dust,
    Ash,
    BlockBreak,
}

impl ParticleKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Smoke => "minecraft:smoke",
            Self::LargeSmoke => "minecraft:large_smoke",
            Self::FireFlame => "minecraft:flame",
            Self::SoulFireFlame => "minecraft:soul_fire_flame",
            Self::Lava => "minecraft:lava",
            Self::CampfireSmoke => "minecraft:campfire_smoke",
            Self::DrippingWater => "minecraft:dripping_water",
            Self::DrippingLava => "minecraft:dripping_lava",
            Self::DrippingHoney => "minecraft:dripping_honey",
            Self::Leaf => "minecraft:falling_leaves",
            Self::Snowflake => "minecraft:snowflake",
            Self::Firefly => "minecraft:firefly",
            Self::SporeBlossom => "minecraft:spore_blossom_air",
            Self::Spore => "minecraft:spore",
            Self::Portal => "minecraft:portal",
            Self::EndRod => "minecraft:end_rod",
            Self::RedstoneDust => "minecraft:redstone",
            Self::Note => "minecraft:note",
            Self::Bubble => "minecraft:bubble",
            Self::SculkSoul => "minecraft:sculk_soul",
            Self::CryObsidianTear => "minecraft:crying_obsidian_tear",
            Self::Honey => "minecraft:honey",
            Self::Wither => "minecraft:wither",
            Self::HappyVillager => "minecraft:happy_villager",
            Self::BoneMeal => "minecraft:bone_meal",
            Self::Dust => "minecraft:dust",
            Self::Ash => "minecraft:ash",
            Self::BlockBreak => "minecraft:block",
        }
    }
}

/// One particle spawn request.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ParticleEvent {
    pub kind: ParticleKind,
    pub pos: Pos,
    pub count: u8,
}

/// Complete client-side `animateTick` description for one state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnimateEvents {
    pub particles: Vec<ParticleEvent>,
    pub sound: Option<SoundCue>,
}

/// Map a generated `SoundSet` to vanilla `block.<group>.<action>` identifiers.
/// The generated `sound_events()` table has empty string fields, so the group
/// name is derived from the `SoundSet` variant and the `SoundProfile` volume /
/// pitch defaults are preserved.
pub fn sound_events(state: BlockState) -> SoundEvents {
    let set = state.meta().sound_set;
    let base = sound_group(set);
    let generated = generated_sound_events(set);
    let profile = state.volume_pitch();
    let sound = |suffix: &str, generated: &'static str| -> &'static str {
        if !generated.is_empty() { generated } else { sound_id(base, suffix) }
    };
    SoundEvents {
        set,
        break_sound: sound("break", generated.break_sound),
        step_sound: sound("step", generated.step_sound),
        place_sound: sound("place", generated.place_sound),
        hit_sound: sound("hit", generated.hit_sound),
        fall_sound: sound("fall", generated.fall_sound),
        ambient: ambient_sound(state),
        volume: profile.0,
        pitch: profile.1,
    }
}

trait VolumePitch {
    fn volume_pitch(self) -> (f32, f32);
}
impl VolumePitch for BlockState {
    fn volume_pitch(self) -> (f32, f32) {
        (SoundProfile::volume(&self), SoundProfile::pitch(&self))
    }
}

fn sound_id(group: &'static str, suffix: &str) -> &'static str {
    // Static table of the common suffixes; all inputs come from `sound_group`.
    match (group, suffix) {
        (g, "break") => match g {
            "stone" => "minecraft:block.stone.break",
            "grass" => "minecraft:block.grass.break",
            "gravel" => "minecraft:block.gravel.break",
            "sand" => "minecraft:block.sand.break",
            "wood" => "minecraft:block.wood.break",
            "metal" => "minecraft:block.metal.break",
            "glass" => "minecraft:block.glass.break",
            "wool" => "minecraft:block.wool.break",
            "crop" => "minecraft:block.crop.break",
            "leaves" => "minecraft:block.azalea_leaves.break",
            "snow" => "minecraft:block.snow.break",
            "ice" => "minecraft:block.ice.break",
            "sculk" => "minecraft:block.sculk.break",
            "copper" => "minecraft:block.copper.break",
            "fire" => "minecraft:block.fire.extinguish",
            _ => "minecraft:block.stone.break",
        },
        (g, "step") => match g {
            "stone" => "minecraft:block.stone.step",
            "grass" => "minecraft:block.grass.step",
            "gravel" => "minecraft:block.gravel.step",
            "sand" => "minecraft:block.sand.step",
            "wood" => "minecraft:block.wood.step",
            "metal" => "minecraft:block.metal.step",
            "glass" => "minecraft:block.glass.step",
            "wool" => "minecraft:block.wool.step",
            "snow" => "minecraft:block.snow.step",
            "ice" => "minecraft:block.ice.step",
            "copper" => "minecraft:block.copper.step",
            _ => "minecraft:block.stone.step",
        },
        (g, "place") => match g {
            "wood" => "minecraft:block.wood.place",
            "metal" => "minecraft:block.metal.place",
            "stone" => "minecraft:block.stone.place",
            "grass" => "minecraft:block.grass.place",
            "sand" => "minecraft:block.sand.place",
            "gravel" => "minecraft:block.gravel.place",
            "wool" => "minecraft:block.wool.place",
            "glass" => "minecraft:block.glass.place",
            "copper" => "minecraft:block.copper.place",
            "snow" => "minecraft:block.snow.place",
            "ice" => "minecraft:block.ice.place",
            _ => "minecraft:block.stone.place",
        },
        (g, "hit") => match g {
            "wood" => "minecraft:block.wood.hit",
            "metal" => "minecraft:block.metal.hit",
            "stone" => "minecraft:block.stone.hit",
            "grass" => "minecraft:block.grass.hit",
            "sand" => "minecraft:block.sand.hit",
            "gravel" => "minecraft:block.gravel.hit",
            "wool" => "minecraft:block.wool.hit",
            "glass" => "minecraft:block.glass.hit",
            "copper" => "minecraft:block.copper.hit",
            "snow" => "minecraft:block.snow.hit",
            "ice" => "minecraft:block.ice.hit",
            _ => "minecraft:block.stone.hit",
        },
        (g, "fall") => match g {
            "snow" => "minecraft:block.snow.fall",
            "ice" => "minecraft:block.ice.fall",
            "sand" => "minecraft:block.sand.fall",
            "gravel" => "minecraft:block.gravel.fall",
            "grass" => "minecraft:block.grass.fall",
            "wood" => "minecraft:block.wood.fall",
            "metal" | "copper" => "minecraft:block.metal.fall",
            "glass" => "minecraft:block.glass.fall",
            "wool" => "minecraft:block.wool.fall",
            _ => "minecraft:block.stone.fall",
        },
        _ => "minecraft:block.stone.break",
    }
}

const fn sound_group(set: SoundSet) -> &'static str {
    match set {
        SoundSet::Stone | SoundSet::Deepslate | SoundSet::Basalt
        | SoundSet::Tuff | SoundSet::Calcite | SoundSet::DeepslateBricks
        | SoundSet::DeepslateTiles | SoundSet::PolishedDeepslate | SoundSet::PolishedTuff
        | SoundSet::NetherBricks | SoundSet::NetherOre | SoundSet::NetherGoldOre
        | SoundSet::Netherrack | SoundSet::GildedBlackstone | SoundSet::ChiseledSoulshale
        | SoundSet::Cinnabar | SoundSet::ResinBricks | SoundSet::Shelf => "stone",
        SoundSet::Grass
        | SoundSet::RootedDirt | SoundSet::Mud | SoundSet::MudBricks | SoundSet::PackedMud
        | SoundSet::Moss | SoundSet::MossCarpet | SoundSet::Nylium | SoundSet::SoulSand
        | SoundSet::SoulSoil | SoundSet::Sponge
        | SoundSet::DripstoneBlock | SoundSet::CaveVines | SoundSet::HangingRoots
        | SoundSet::Roots | SoundSet::LeafLitter | SoundSet::PinkPetals
        | SoundSet::Bamboo | SoundSet::BambooSapling
        | SoundSet::CactusFlower | SoundSet::SmallDripleaf | SoundSet::BigDripleaf
        | SoundSet::Frogspawn | SoundSet::GlowLichen | SoundSet::MangroveRoots
        | SoundSet::MuddyMangroveRoots | SoundSet::RedShrub | SoundSet::NetherSprouts
        | SoundSet::NetherWart | SoundSet::Fungus | SoundSet::ShelfMushroom
        | SoundSet::WartBlock | SoundSet::WetGrass | SoundSet::StrawBed
        | SoundSet::PotentSulfur | SoundSet::SulfurSpike => "grass",
        SoundSet::Sand => "sand",
        SoundSet::Gravel => "gravel",
        SoundSet::Snow | SoundSet::PowderSnow => "snow",
        SoundSet::Crop | SoundSet::HardCrop | SoundSet::Stem => "crop",
        SoundSet::Copper | SoundSet::CopperBulb | SoundSet::CopperGrate
        | SoundSet::CopperGolemStatue => "copper",
        SoundSet::Iron | SoundSet::Metal | SoundSet::Anvil
        | SoundSet::Chain | SoundSet::NetheriteBlock | SoundSet::HeavyCore => "metal",
        SoundSet::Ice | SoundSet::PackedIce | SoundSet::FrostedIce | SoundSet::BrittleIce
        | SoundSet::BlueIce | SoundSet::IceCrystal | SoundSet::Icicle => "ice",
        SoundSet::Glass | SoundSet::AmethystBlock | SoundSet::AmethystCluster
        | SoundSet::SmallAmethystBud | SoundSet::MediumAmethystBud | SoundSet::LargeAmethystBud
        | SoundSet::Sculk | SoundSet::SculkCatalyst
        | SoundSet::SculkSensor | SoundSet::SculkShrieker | SoundSet::SculkVein => "glass",
        SoundSet::Azalea | SoundSet::AzaleaLeaves | SoundSet::FloweringAzalea
        | SoundSet::CherryLeaves | SoundSet::PoplarLeaves | SoundSet::Wool => "grass",
        SoundSet::Wood | SoundSet::BambooWood | SoundSet::CherryWood
        | SoundSet::NetherWood | SoundSet::BambooWoodHangingSign
        | SoundSet::CherryWoodHangingSign | SoundSet::NetherWoodHangingSign
        | SoundSet::HangingSign => "wood",
        SoundSet::Fire | SoundSet::SporeBlossom
        | SoundSet::Sulfur => "fire",
        _ => "stone",
    }
}

fn ambient_sound(state: BlockState) -> Option<&'static str> {
    let kind = state.kind();
    match kind {
        BlockKind::Fire => Some("minecraft:block.fire.ambient"),
        BlockKind::SoulFire => Some("minecraft:block.soul_fire.ambient"),
        BlockKind::Campfire | BlockKind::SoulCampfire => Some("minecraft:block.campfire.crackling"),
        BlockKind::Lava => Some("minecraft:block.lava.ambient"),
        BlockKind::BubbleColumn => Some("minecraft:block.bubble_column.ambient"),
        BlockKind::Beehive | BlockKind::BeeNest => Some("minecraft:block.beehive.ambient"),
        BlockKind::Furnace | BlockKind::BlastFurnace | BlockKind::Smoker => Some("minecraft:block.furnace.fire_crackle"),
        BlockKind::NoteBlock => Some("minecraft:block.note_block.harp"),
        BlockKind::RedstoneWire => Some("minecraft:block.redstone_wire.ambient"),
        BlockKind::CryingObsidian => Some("minecraft:block.crying_obsidian.ambient"),
        BlockKind::NetherPortal => Some("minecraft:block.nether_portal.ambient"),
        BlockKind::EndPortal => Some("minecraft:block.end_portal.ambient"),
        BlockKind::EndGateway => Some("minecraft:block.end_gateway.ambient"),
        BlockKind::Conduit => Some("minecraft:block.conduit.ambient"),
        BlockKind::SculkShrieker | BlockKind::SculkCatalyst | BlockKind::SculkSensor
        | BlockKind::CalibratedSculkSensor => Some("minecraft:block.sculk.ambient"),
        BlockKind::CreakingHeart => Some("minecraft:block.creaking_heart.ambient"),
        BlockKind::DriedGhast => Some("minecraft:block.dried_ghast.ambient"),
        BlockKind::Jukebox => Some("minecraft:block.jukebox.play"),
        _ => match TickFamily::of(kind) {
            TickFamily::TorchLike if bool_prop(state, Prop::Lit) => {
                Some("minecraft:block.candle.ambient")
            }
            TickFamily::CopperWeathering | TickFamily::WaxedCopper => {
                Some("minecraft:block.copper.ambient")
            }
            _ => None,
        },
    }
}

/// Client-side `animateTick` events for `state` at `pos`.
pub fn animate_tick(state: BlockState, pos: Pos, seed: u64, env: TickEnv) -> AnimateEvents {
    let mut particles = Vec::new();
    let mut sound = None;
    let kind = state.kind();
    let mut rng = TickRng::new(seed, pos, kind);

    match kind {
        BlockKind::Fire => {
            particles.push(ParticleEvent { kind: ParticleKind::FireFlame, pos: up_scaled(pos), count: 1 });
            if rng.chance(0.25) {
                particles.push(ParticleEvent { kind: ParticleKind::Smoke, pos: up_scaled(pos), count: 1 });
            }
            sound = Some(SoundCue { id: "minecraft:block.fire.ambient", volume: 1.0, pitch: rng.next_float() });
        }
        BlockKind::SoulFire => {
            particles.push(ParticleEvent { kind: ParticleKind::SoulFireFlame, pos: up_scaled(pos), count: 1 });
            sound = Some(SoundCue { id: "minecraft:block.soul_fire.ambient", volume: 1.0, pitch: rng.next_float() });
        }
        BlockKind::Campfire | BlockKind::SoulCampfire => {
            let lit = bool_prop(state, Prop::Lit);
            if lit {
                let flame = if kind == BlockKind::SoulCampfire { ParticleKind::SoulFireFlame } else { ParticleKind::FireFlame };
                particles.push(ParticleEvent { kind: flame, pos: up_scaled(pos), count: 1 });
                if rng.chance(0.3) {
                    particles.push(ParticleEvent { kind: ParticleKind::CampfireSmoke, pos: up_scaled(pos), count: 1 });
                }
                sound = Some(SoundCue { id: "minecraft:block.campfire.crackling", volume: 0.5, pitch: 1.0 });
            } else if rng.chance(0.1) {
                particles.push(ParticleEvent { kind: ParticleKind::LargeSmoke, pos: up_scaled(pos), count: 1 });
            }
        }
        BlockKind::Lava => {
            if rng.chance(0.2) {
                particles.push(ParticleEvent { kind: ParticleKind::Lava, pos: up_scaled(pos), count: 1 });
            }
            if rng.chance(0.1) {
                particles.push(ParticleEvent { kind: ParticleKind::Smoke, pos: up_scaled(pos), count: 1 });
            }
            sound = Some(SoundCue { id: "minecraft:block.lava.ambient", volume: 0.2, pitch: rng.next_float() * 0.2 + 0.8 });
        }
        BlockKind::NetherPortal => {
            if rng.chance(0.05) {
                particles.push(ParticleEvent { kind: ParticleKind::Portal, pos: up_scaled(pos), count: 1 });
            }
            sound = Some(SoundCue { id: "minecraft:block.nether_portal.ambient", volume: 0.5, pitch: rng.next_float() * 0.2 + 0.9 });
        }
        BlockKind::EndPortal | BlockKind::EndGateway => {
            if rng.chance(0.04) {
                particles.push(ParticleEvent { kind: ParticleKind::Portal, pos: up_scaled(pos), count: 1 });
            }
            sound = Some(SoundCue { id: if kind == BlockKind::EndGateway {
                "minecraft:block.end_gateway.ambient"
            } else { "minecraft:block.end_portal.ambient" }, volume: 0.5, pitch: 1.0 });
        }
        BlockKind::CryingObsidian => {
            if rng.chance(0.05) {
                particles.push(ParticleEvent { kind: ParticleKind::CryObsidianTear, pos: up_scaled(pos), count: 1 });
            }
            sound = Some(SoundCue { id: "minecraft:block.crying_obsidian.ambient", volume: 1.0, pitch: 1.0 });
        }
        BlockKind::SporeBlossom => {
            if rng.chance(0.2) {
                particles.push(ParticleEvent { kind: ParticleKind::SporeBlossom, pos: up_scaled(pos), count: 1 });
            }
        }
        BlockKind::FireflyBush => {
            particles.push(ParticleEvent { kind: ParticleKind::Firefly, pos: up_scaled(pos), count: 1 });
        }
        BlockKind::Composter => {
            if int_prop(state, Prop::Level).unwrap_or(0) == 8 && rng.chance(0.1) {
                particles.push(ParticleEvent { kind: ParticleKind::HappyVillager, pos: up_scaled(pos), count: 1 });
            }
        }
        BlockKind::Beehive | BlockKind::BeeNest => {
            if rng.chance(0.05) {
                particles.push(ParticleEvent { kind: ParticleKind::Dust, pos: up_scaled(pos), count: 1 });
            }
            sound = Some(SoundCue { id: "minecraft:block.beehive.ambient", volume: 1.0, pitch: 1.0 });
        }
        BlockKind::RedstoneWire => {
            if int_prop(state, Prop::Power).unwrap_or(0) > 0 && rng.chance(0.1) {
                particles.push(ParticleEvent { kind: ParticleKind::RedstoneDust, pos: up_scaled(pos), count: 1 });
            }
            sound = Some(SoundCue { id: "minecraft:block.redstone_wire.ambient", volume: 0.05, pitch: 1.0 });
        }
        BlockKind::Repeater => {
            if bool_prop(state, Prop::Powered) && rng.chance(0.05) {
                particles.push(ParticleEvent { kind: ParticleKind::RedstoneDust, pos: up_scaled(pos), count: 1 });
            }
            sound = Some(SoundCue { id: "minecraft:block.repeater.click", volume: 0.1, pitch: 1.0 });
        }
        BlockKind::NoteBlock => {
            sound = Some(SoundCue { id: "minecraft:block.note_block.harp", volume: 0.8, pitch: 1.0 });
        }
        BlockKind::Ice | BlockKind::PackedIce => {
            if env.raining && rng.chance(0.01) {
                particles.push(ParticleEvent { kind: ParticleKind::DrippingWater, pos: down_scaled(pos), count: 1 });
            }
        }
        BlockKind::HoneyBlock => {
            if rng.chance(0.02) {
                particles.push(ParticleEvent { kind: ParticleKind::DrippingHoney, pos: down_scaled(pos), count: 1 });
            }
        }
        BlockKind::PointedDripstone | BlockKind::SulfurSpike => {
            if rng.chance(0.02) {
                particles.push(ParticleEvent { kind: ParticleKind::DrippingWater, pos: down_scaled(pos), count: 1 });
            }
        }
        BlockKind::WetSponge => {
            if rng.chance(0.1) {
                particles.push(ParticleEvent { kind: ParticleKind::DrippingWater, pos: down_scaled(pos), count: 1 });
            }
        }
        BlockKind::Conduit => {
            if rng.chance(0.15) {
                particles.push(ParticleEvent { kind: ParticleKind::Bubble, pos: up_scaled(pos), count: 1 });
            }
            sound = Some(SoundCue { id: "minecraft:block.conduit.ambient", volume: 0.5, pitch: 1.0 });
        }
        BlockKind::BubbleColumn => {
            particles.push(ParticleEvent { kind: ParticleKind::Bubble, pos: up_scaled(pos), count: 1 });
            sound = Some(SoundCue { id: "minecraft:block.bubble_column.ambient", volume: 0.5, pitch: 1.0 });
        }
        BlockKind::SculkShrieker | BlockKind::SculkCatalyst | BlockKind::Sculk
        | BlockKind::SculkVein | BlockKind::SculkSensor | BlockKind::CalibratedSculkSensor => {
            if rng.chance(0.02) {
                particles.push(ParticleEvent { kind: ParticleKind::SculkSoul, pos: up_scaled(pos), count: 1 });
            }
        }
        BlockKind::EndRod => {
            if rng.chance(0.03) {
                particles.push(ParticleEvent { kind: ParticleKind::EndRod, pos: up_scaled(pos), count: 1 });
            }
        }
        BlockKind::WitherRose | BlockKind::Spawner => {
            if rng.chance(0.05) {
                particles.push(ParticleEvent { kind: ParticleKind::Wither, pos: up_scaled(pos), count: 1 });
            }
        }
        BlockKind::Furnace | BlockKind::BlastFurnace | BlockKind::Smoker => {
            sound = Some(SoundCue { id: "minecraft:block.furnace.fire_crackle", volume: 0.5, pitch: 1.0 });
        }
        BlockKind::LightningRod | BlockKind::CopperBulb | BlockKind::ExposedCopperBulb
        | BlockKind::WeatheredCopperBulb | BlockKind::OxidizedCopperBulb => {
            if rng.chance(0.03) {
                particles.push(ParticleEvent { kind: ParticleKind::Dust, pos: up_scaled(pos), count: 1 });
            }
        }
        _ => match TickFamily::of(kind) {
            TickFamily::Leaves => {
                if rng.chance(0.01) {
                    particles.push(ParticleEvent { kind: ParticleKind::DrippingWater, pos: down_scaled(pos), count: 1 });
                }
                if rng.chance(0.005) {
                    particles.push(ParticleEvent { kind: ParticleKind::Leaf, pos: up_scaled(pos), count: 1 });
                }
            }
            TickFamily::TorchLike if bool_prop(state, Prop::Lit) => {
                if rng.chance(0.1) {
                    particles.push(ParticleEvent { kind: ParticleKind::FireFlame, pos: up_scaled(pos), count: 1 });
                }
                if rng.chance(0.05) {
                    particles.push(ParticleEvent { kind: ParticleKind::Smoke, pos: up_scaled(pos), count: 1 });
                }
            }
            TickFamily::CopperWeathering | TickFamily::FallingSand if rng.chance(0.005) => {
                particles.push(ParticleEvent { kind: ParticleKind::Dust, pos: up_scaled(pos), count: 1 });
            }
            _ => {}
        },
    }

    AnimateEvents { particles, sound }
}

/// Particle events only (`animateTick` without the sound channel).
pub fn particle_events(state: BlockState, pos: Pos, seed: u64, env: TickEnv) -> Vec<ParticleEvent> {
    animate_tick(state, pos, seed, env).particles
}

#[inline]
fn up_scaled(pos: Pos) -> Pos { (pos.0, pos.1 + 1, pos.2) }

#[inline]
fn down_scaled(pos: Pos) -> Pos { (pos.0, pos.1, pos.2) }

/// Vanilla `BlockState.isPathfindable(PathComputationType)` semantics.
///
/// Mirrors `BlockBehaviour.BlockStateBase.isPathfindable` (`!isCollisionShapeFullBlock`)
/// plus every override in `net/minecraft/world/level/block/*Block.class` found in
/// `joined-26.4.1.jar` (DoorBlock, TrapDoorBlock, FenceGateBlock, SlabBlock,
/// SnowLayerBlock, PowderSnowBlock, LiquidBlock, VegetationBlock, StairBlock,
/// FenceBlock/WallBlock/CrossCollisionBlock, CactusBlock, FarmlandBlock,
/// PathBlock, MudBlock, AzaleaBlock, BambooStalkBlock, CocoaBlock,
/// ChorusPlantBlock, SoulSandBlock, SculkSensorBlock, ShelfBlock,
/// ShelfMushroomBlock, Cell/Chain/etc.).
pub fn is_pathfindable(state: BlockState, path: PathKind) -> bool {
    let kind = state.kind();
    let name = kind.as_str();

    // PowderSnowBlock: always pathfindable.
    if kind == BlockKind::PowderSnow { return true; }

    // SnowLayerBlock: LAND && layers < 5.
    if kind == BlockKind::Snow {
        return match path {
            PathKind::Land => int_prop(state, Prop::Layers).is_none_or(|n| n < 5),
            _ => false,
        };
    }

    // LiquidBlock: water's fluid state is pathfindable for every type, lava's is not.
    if kind == BlockKind::Water { return true; }
    if kind == BlockKind::Lava { return false; }

    // DoorBlock: LAND/AIR => open, WATER => false.
    if crate::generated::is_doors(kind) {
        let open = bool_prop(state, Prop::Open);
        return match path {
            PathKind::Water => false,
            _ => open,
        };
    }
    // TrapDoorBlock: LAND/AIR => open, WATER => waterlogged.
    if crate::generated::is_trapdoors(kind) {
        let open = bool_prop(state, Prop::Open);
        return match path {
            PathKind::Water => bool_prop(state, Prop::Waterlogged),
            _ => open,
        };
    }
    // FenceGateBlock: LAND/AIR => open, WATER => false.
    if crate::generated::is_fence_gates(kind) {
        let open = bool_prop(state, Prop::Open);
        return match path {
            PathKind::Water => false,
            _ => open,
        };
    }

    // SlabBlock: WATER && fluid state is water (waterlogged).
    if crate::generated::is_slabs(kind) {
        return matches!(path, PathKind::Water) && state.is_waterlogged();
    }
    // StairBlock: always false.
    if crate::generated::is_stairs(kind) { return false; }

    // FenceBlock, WallBlock, CrossCollisionBlock (panes / iron bars /
    // copper bars / chains): always false.
    if crate::generated::is_fences(kind)
        || crate::generated::is_walls(kind)
        || name.ends_with("_pane")
        || name.ends_with("_bars")
        || name.ends_with("_chain")
    {
        return false;
    }

    // Explicit `return false;` overrides from the jar's isPathfindable list:
    // CactusBlock, FarmlandBlock, PathBlock, MudBlock, AzaleaBlock,
    // BambooStalkBlock, CocoaBlock, ChorusPlantBlock, SoulSandBlock,
    // SculkSensorBlock, ShelfMushroomBlock, AbstractBedBlock,
    // AbstractCauldronBlock, AbstractSkullBlock, AnvilBlock, BellBlock,
    // BrewingStandBlock, CakeBlock, CandleCakeBlock, CampfireBlock,
    // ChestBlock, ComposterBlock, ConduitBlock, DecoratedPotBlock,
    // DragonEggBlock, EnchantingTableBlock, EndPortalFrameBlock,
    // EnderChestBlock, FlowerPotBlock, GrindstoneBlock, HeavyCoreBlock,
    // HopperBlock, LanternBlock, LecternBlock, RespawnAnchorBlock, RodBlock
    // (EndRod/LightningRod), SeaPickleBlock, SnifferEggBlock,
    // SpeleothemBlock (PointedDripstone/SulfurSpike/Icicle), StonecutterBlock,
    // WallHangingSignBlock.
    if matches!(kind,
        BlockKind::Cactus | BlockKind::Farmland | BlockKind::DirtPath
        | BlockKind::Mud | BlockKind::Azalea | BlockKind::FloweringAzalea
        | BlockKind::Bamboo | BlockKind::Cocoa | BlockKind::ChorusPlant
        | BlockKind::SoulSand | BlockKind::SculkSensor
        | BlockKind::CalibratedSculkSensor | BlockKind::ShelfMushroom
        | BlockKind::Bell | BlockKind::BrewingStand
        | BlockKind::Campfire | BlockKind::SoulCampfire
        | BlockKind::Chest | BlockKind::EnderChest | BlockKind::TrappedChest
        | BlockKind::Composter | BlockKind::Conduit
        | BlockKind::DecoratedPot | BlockKind::DragonEgg
        | BlockKind::EnchantingTable | BlockKind::EndPortalFrame
        | BlockKind::FlowerPot | BlockKind::Grindstone | BlockKind::HeavyCore
        | BlockKind::Hopper | BlockKind::Lectern | BlockKind::RespawnAnchor
        | BlockKind::SeaPickle | BlockKind::SnifferEgg
        | BlockKind::PointedDripstone | BlockKind::SulfurSpike
        | BlockKind::Icicle | BlockKind::Stonecutter
        | BlockKind::EndRod | BlockKind::LightningRod
        | BlockKind::ExposedLightningRod | BlockKind::WeatheredLightningRod
        | BlockKind::OxidizedLightningRod | BlockKind::WaxedLightningRod
        | BlockKind::WaxedExposedLightningRod | BlockKind::WaxedWeatheredLightningRod
        | BlockKind::WaxedOxidizedLightningRod
    ) {
        return false;
    }
    if crate::generated::is_beds(kind)
        || crate::generated::is_skulls(kind)
        || crate::generated::is_candle_cakes(kind)
    {
        return false;
    }
    if name.ends_with("anvil")
        || name.ends_with("chest")
        || name.ends_with("lantern")
        || name.ends_with("cauldron")
        || name.ends_with("wall_hanging_sign")
        || name.contains("potted")
    {
        return false;
    }
    if matches!(kind,
        BlockKind::Cauldron | BlockKind::WaterCauldron | BlockKind::LavaCauldron
        | BlockKind::PowderSnowCauldron
    ) {
        return false;
    }
    if matches!(kind,
        BlockKind::SuspiciousSand | BlockKind::SuspiciousGravel
    ) {
        // BrushableBlock inherits BlockBehaviour default.
    }

    // ShelfBlock (13 wood variants) and CopperGolemStatueBlock:
    // WATER && fluid state is water (waterlogged).
    if name.ends_with("_shelf") || name.ends_with("_copper_golem_statue")
        || matches!(kind, BlockKind::CopperGolemStatue)
    {
        return matches!(path, PathKind::Water) && state.is_waterlogged();
    }

    // VegetationBlock: AIR => !hasCollision; otherwise base default.
    let vegetation = matches!(TickFamily::of(kind),
        TickFamily::Vegetation | TickFamily::Flower
        | TickFamily::MossSpread | TickFamily::Crop | TickFamily::Stem
        | TickFamily::Sapling | TickFamily::MangrovePropagule | TickFamily::Kelp
        | TickFamily::Seagrass | TickFamily::SeaPickle | TickFamily::Coral
        | TickFamily::NetherVines | TickFamily::CaveVines | TickFamily::Vine
        | TickFamily::HangingMoss | TickFamily::NetherWart | TickFamily::Cocoa
        | TickFamily::Mushroom | TickFamily::NetherFungus | TickFamily::ShelfMushroom
        | TickFamily::SweetBerryBush | TickFamily::BambooSapling | TickFamily::BambooStalk
        | TickFamily::SugarCane | TickFamily::Eyeblossom | TickFamily::PottedEyeblossom
        | TickFamily::StaticPlant
    );
    if vegetation && matches!(path, PathKind::Air) {
        return !state.meta().has_collision;
    }

    // Default BlockBehaviour: !isCollisionShapeFullBlock.
    !(state.meta().has_collision
        && state.meta().collision == crate::generated::CollisionKind::FullCube)
}
