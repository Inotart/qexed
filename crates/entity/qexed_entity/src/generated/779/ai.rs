// GENERATED FILE — DO NOT EDIT.
// Regenerate with: python crates/entity/qexed_entity/tools/gen_entities.py --apply
// Sources: 779 entity registry + joined-26.4.1.jar (protocol 779).

#![allow(clippy::large_const_arrays, clippy::approx_constant, clippy::excessive_precision)]

use super::registry::{EntityKind, meta};

/// AI / semantic classification bit flags stored in `EntityMeta::ai_flags`.
/// `living`
pub const AI_FLAG_LIVING: u32 = 1 << 0;
/// `mob`
pub const AI_FLAG_MOB: u32 = 1 << 1;
/// `hostile`
pub const AI_FLAG_HOSTILE: u32 = 1 << 2;
/// `aggressive`
pub const AI_FLAG_AGGRESSIVE: u32 = 1 << 3;
/// `passive`
pub const AI_FLAG_PASSIVE: u32 = 1 << 4;
/// `aquatic`
pub const AI_FLAG_AQUATIC: u32 = 1 << 5;
/// `flying`
pub const AI_FLAG_FLYING: u32 = 1 << 6;
/// `projectile`
pub const AI_FLAG_PROJECTILE: u32 = 1 << 7;
/// `minecart`
pub const AI_FLAG_MINECART: u32 = 1 << 8;
/// `boat`
pub const AI_FLAG_BOAT: u32 = 1 << 9;
/// `item`
pub const AI_FLAG_ITEM: u32 = 1 << 10;
/// `experience_orb`
pub const AI_FLAG_EXPERIENCE_ORB: u32 = 1 << 11;
/// `display`
pub const AI_FLAG_DISPLAY: u32 = 1 << 12;
/// `player`
pub const AI_FLAG_PLAYER: u32 = 1 << 13;
/// `undead`
pub const AI_FLAG_UNDEAD: u32 = 1 << 14;
/// `arthropod`
pub const AI_FLAG_ARTHROPOD: u32 = 1 << 15;
/// `illager`
pub const AI_FLAG_ILLAGER: u32 = 1 << 16;
/// `raider`
pub const AI_FLAG_RAIDER: u32 = 1 << 17;
/// `tameable`
pub const AI_FLAG_TAMEABLE: u32 = 1 << 18;
/// `mount`
pub const AI_FLAG_MOUNT: u32 = 1 << 19;
/// `fall_damage_immune`
pub const AI_FLAG_FALL_DAMAGE_IMMUNE: u32 = 1 << 20;
/// `burn_in_daylight`
pub const AI_FLAG_BURN_IN_DAYLIGHT: u32 = 1 << 21;
/// `boss`
pub const AI_FLAG_BOSS: u32 = 1 << 22;
/// `non_living`
pub const AI_FLAG_NON_LIVING: u32 = 1 << 23;

/// Typed view over `EntityMeta::ai_flags`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AiFlags(pub u32);
impl AiFlags {
    pub const EMPTY: AiFlags = AiFlags(0);
    pub const ALL: [AiFlags; 24] = [
        AiFlags::LIVING, AiFlags::MOB, AiFlags::HOSTILE, AiFlags::AGGRESSIVE, AiFlags::PASSIVE, AiFlags::AQUATIC, AiFlags::FLYING, AiFlags::PROJECTILE, AiFlags::MINECART, AiFlags::BOAT, AiFlags::ITEM, AiFlags::EXPERIENCE_ORB, AiFlags::DISPLAY, AiFlags::PLAYER, AiFlags::UNDEAD, AiFlags::ARTHROPOD, AiFlags::ILLAGER, AiFlags::RAIDER, AiFlags::TAMEABLE, AiFlags::MOUNT, AiFlags::FALL_DAMAGE_IMMUNE, AiFlags::BURN_IN_DAYLIGHT, AiFlags::BOSS, AiFlags::NON_LIVING,
    ];
    pub const LIVING: AiFlags = AiFlags(AI_FLAG_LIVING);
    pub const MOB: AiFlags = AiFlags(AI_FLAG_MOB);
    pub const HOSTILE: AiFlags = AiFlags(AI_FLAG_HOSTILE);
    pub const AGGRESSIVE: AiFlags = AiFlags(AI_FLAG_AGGRESSIVE);
    pub const PASSIVE: AiFlags = AiFlags(AI_FLAG_PASSIVE);
    pub const AQUATIC: AiFlags = AiFlags(AI_FLAG_AQUATIC);
    pub const FLYING: AiFlags = AiFlags(AI_FLAG_FLYING);
    pub const PROJECTILE: AiFlags = AiFlags(AI_FLAG_PROJECTILE);
    pub const MINECART: AiFlags = AiFlags(AI_FLAG_MINECART);
    pub const BOAT: AiFlags = AiFlags(AI_FLAG_BOAT);
    pub const ITEM: AiFlags = AiFlags(AI_FLAG_ITEM);
    pub const EXPERIENCE_ORB: AiFlags = AiFlags(AI_FLAG_EXPERIENCE_ORB);
    pub const DISPLAY: AiFlags = AiFlags(AI_FLAG_DISPLAY);
    pub const PLAYER: AiFlags = AiFlags(AI_FLAG_PLAYER);
    pub const UNDEAD: AiFlags = AiFlags(AI_FLAG_UNDEAD);
    pub const ARTHROPOD: AiFlags = AiFlags(AI_FLAG_ARTHROPOD);
    pub const ILLAGER: AiFlags = AiFlags(AI_FLAG_ILLAGER);
    pub const RAIDER: AiFlags = AiFlags(AI_FLAG_RAIDER);
    pub const TAMEABLE: AiFlags = AiFlags(AI_FLAG_TAMEABLE);
    pub const MOUNT: AiFlags = AiFlags(AI_FLAG_MOUNT);
    pub const FALL_DAMAGE_IMMUNE: AiFlags = AiFlags(AI_FLAG_FALL_DAMAGE_IMMUNE);
    pub const BURN_IN_DAYLIGHT: AiFlags = AiFlags(AI_FLAG_BURN_IN_DAYLIGHT);
    pub const BOSS: AiFlags = AiFlags(AI_FLAG_BOSS);
    pub const NON_LIVING: AiFlags = AiFlags(AI_FLAG_NON_LIVING);
    pub const fn from_bits(bits: u32) -> AiFlags { AiFlags(bits) }
    pub const fn bits(self) -> u32 { self.0 }
    pub const fn contains(self, flag: u32) -> bool { (self.0 & flag) != 0 }
    pub const fn union(self, other: AiFlags) -> AiFlags { AiFlags(self.0 | other.0) }
    pub const fn intersects(self, other: AiFlags) -> bool { (self.0 & other.0) != 0 }
    pub const fn from_kind(kind: EntityKind) -> AiFlags { AiFlags(meta(kind).ai_flags) }
}

impl EntityKind {
    pub const fn ai_flags(self) -> u32 { meta(self).ai_flags }
    pub const fn ai(self) -> AiFlags { AiFlags::from_kind(self) }
}

/// Zero-cost data lookup of a kind's AI flag bitset.
pub const fn ai_flags(kind: EntityKind) -> u32 { meta(kind).ai_flags }

/// Compile-time check: entity kind has `living` metadata.
#[macro_export]
macro_rules! is_living_kind {
    ($kind:expr) => {
        matches!($kind,
            $crate::EntityKind::Allay
            | $crate::EntityKind::Armadillo
            | $crate::EntityKind::ArmorStand
            | $crate::EntityKind::Axolotl
            | $crate::EntityKind::Bat
            | $crate::EntityKind::Bee
            | $crate::EntityKind::Blaze
            | $crate::EntityKind::Bogged
            | $crate::EntityKind::Breeze
            | $crate::EntityKind::Camel
            | $crate::EntityKind::CamelHusk
            | $crate::EntityKind::Cat
            | $crate::EntityKind::CaveSpider
            | $crate::EntityKind::Chicken
            | $crate::EntityKind::Cod
            | $crate::EntityKind::CopperGolem
            | $crate::EntityKind::Cow
            | $crate::EntityKind::Creaking
            | $crate::EntityKind::Creeper
            | $crate::EntityKind::Dolphin
            | $crate::EntityKind::Donkey
            | $crate::EntityKind::Drowned
            | $crate::EntityKind::ElderGuardian
            | $crate::EntityKind::Enderman
            | $crate::EntityKind::Endermite
            | $crate::EntityKind::EnderDragon
            | $crate::EntityKind::Evoker
            | $crate::EntityKind::Fox
            | $crate::EntityKind::Frog
            | $crate::EntityKind::Frostbite
            | $crate::EntityKind::Ghast
            | $crate::EntityKind::HappyGhast
            | $crate::EntityKind::Giant
            | $crate::EntityKind::GlowSquid
            | $crate::EntityKind::Goat
            | $crate::EntityKind::Guardian
            | $crate::EntityKind::Hoglin
            | $crate::EntityKind::Horse
            | $crate::EntityKind::Husk
            | $crate::EntityKind::Illusioner
            | $crate::EntityKind::IronGolem
            | $crate::EntityKind::Llama
            | $crate::EntityKind::MagmaCube
            | $crate::EntityKind::Mannequin
            | $crate::EntityKind::Mooshroom
            | $crate::EntityKind::Mule
            | $crate::EntityKind::Nautilus
            | $crate::EntityKind::Ocelot
            | $crate::EntityKind::Panda
            | $crate::EntityKind::Parched
            | $crate::EntityKind::Parrot
            | $crate::EntityKind::Phantom
            | $crate::EntityKind::Pig
            | $crate::EntityKind::Piglin
            | $crate::EntityKind::PiglinBrute
            | $crate::EntityKind::Pillager
            | $crate::EntityKind::PolarBear
            | $crate::EntityKind::Pufferfish
            | $crate::EntityKind::Rabbit
            | $crate::EntityKind::Ravager
            | $crate::EntityKind::Salmon
            | $crate::EntityKind::Sheep
            | $crate::EntityKind::Shulker
            | $crate::EntityKind::Silverfish
            | $crate::EntityKind::Skeleton
            | $crate::EntityKind::SkeletonHorse
            | $crate::EntityKind::Slime
            | $crate::EntityKind::Sniffer
            | $crate::EntityKind::SnowGolem
            | $crate::EntityKind::Spider
            | $crate::EntityKind::Squid
            | $crate::EntityKind::Stray
            | $crate::EntityKind::Strider
            | $crate::EntityKind::SulfurCube
            | $crate::EntityKind::Tadpole
            | $crate::EntityKind::TraderLlama
            | $crate::EntityKind::TropicalFish
            | $crate::EntityKind::Turtle
            | $crate::EntityKind::Vex
            | $crate::EntityKind::Villager
            | $crate::EntityKind::Vindicator
            | $crate::EntityKind::WanderingTrader
            | $crate::EntityKind::Warden
            | $crate::EntityKind::Witch
            | $crate::EntityKind::Wither
            | $crate::EntityKind::WitherSkeleton
            | $crate::EntityKind::Wolf
            | $crate::EntityKind::Zoglin
            | $crate::EntityKind::Zombie
            | $crate::EntityKind::ZombieHorse
            | $crate::EntityKind::ZombieNautilus
            | $crate::EntityKind::ZombieVillager
            | $crate::EntityKind::ZombifiedPiglin
            | $crate::EntityKind::Player
        )
    };
}

/// Compile-time check: entity kind has `mob` metadata.
#[macro_export]
macro_rules! is_mob_kind {
    ($kind:expr) => {
        matches!($kind,
            $crate::EntityKind::Allay
            | $crate::EntityKind::Armadillo
            | $crate::EntityKind::Axolotl
            | $crate::EntityKind::Bat
            | $crate::EntityKind::Bee
            | $crate::EntityKind::Blaze
            | $crate::EntityKind::Bogged
            | $crate::EntityKind::Breeze
            | $crate::EntityKind::Camel
            | $crate::EntityKind::CamelHusk
            | $crate::EntityKind::Cat
            | $crate::EntityKind::CaveSpider
            | $crate::EntityKind::Chicken
            | $crate::EntityKind::Cod
            | $crate::EntityKind::CopperGolem
            | $crate::EntityKind::Cow
            | $crate::EntityKind::Creaking
            | $crate::EntityKind::Creeper
            | $crate::EntityKind::Dolphin
            | $crate::EntityKind::Donkey
            | $crate::EntityKind::Drowned
            | $crate::EntityKind::ElderGuardian
            | $crate::EntityKind::Enderman
            | $crate::EntityKind::Endermite
            | $crate::EntityKind::EnderDragon
            | $crate::EntityKind::Evoker
            | $crate::EntityKind::Fox
            | $crate::EntityKind::Frog
            | $crate::EntityKind::Frostbite
            | $crate::EntityKind::Ghast
            | $crate::EntityKind::HappyGhast
            | $crate::EntityKind::Giant
            | $crate::EntityKind::GlowSquid
            | $crate::EntityKind::Goat
            | $crate::EntityKind::Guardian
            | $crate::EntityKind::Hoglin
            | $crate::EntityKind::Horse
            | $crate::EntityKind::Husk
            | $crate::EntityKind::Illusioner
            | $crate::EntityKind::IronGolem
            | $crate::EntityKind::Llama
            | $crate::EntityKind::MagmaCube
            | $crate::EntityKind::Mooshroom
            | $crate::EntityKind::Mule
            | $crate::EntityKind::Nautilus
            | $crate::EntityKind::Ocelot
            | $crate::EntityKind::Panda
            | $crate::EntityKind::Parched
            | $crate::EntityKind::Parrot
            | $crate::EntityKind::Phantom
            | $crate::EntityKind::Pig
            | $crate::EntityKind::Piglin
            | $crate::EntityKind::PiglinBrute
            | $crate::EntityKind::Pillager
            | $crate::EntityKind::PolarBear
            | $crate::EntityKind::Pufferfish
            | $crate::EntityKind::Rabbit
            | $crate::EntityKind::Ravager
            | $crate::EntityKind::Salmon
            | $crate::EntityKind::Sheep
            | $crate::EntityKind::Shulker
            | $crate::EntityKind::Silverfish
            | $crate::EntityKind::Skeleton
            | $crate::EntityKind::SkeletonHorse
            | $crate::EntityKind::Slime
            | $crate::EntityKind::Sniffer
            | $crate::EntityKind::SnowGolem
            | $crate::EntityKind::Spider
            | $crate::EntityKind::Squid
            | $crate::EntityKind::Stray
            | $crate::EntityKind::Strider
            | $crate::EntityKind::SulfurCube
            | $crate::EntityKind::Tadpole
            | $crate::EntityKind::TraderLlama
            | $crate::EntityKind::TropicalFish
            | $crate::EntityKind::Turtle
            | $crate::EntityKind::Vex
            | $crate::EntityKind::Villager
            | $crate::EntityKind::Vindicator
            | $crate::EntityKind::WanderingTrader
            | $crate::EntityKind::Warden
            | $crate::EntityKind::Witch
            | $crate::EntityKind::Wither
            | $crate::EntityKind::WitherSkeleton
            | $crate::EntityKind::Wolf
            | $crate::EntityKind::Zoglin
            | $crate::EntityKind::Zombie
            | $crate::EntityKind::ZombieHorse
            | $crate::EntityKind::ZombieNautilus
            | $crate::EntityKind::ZombieVillager
            | $crate::EntityKind::ZombifiedPiglin
        )
    };
}

/// Compile-time check: entity kind has `hostile` metadata.
#[macro_export]
macro_rules! is_hostile_kind {
    ($kind:expr) => {
        matches!($kind,
            $crate::EntityKind::Blaze
            | $crate::EntityKind::Bogged
            | $crate::EntityKind::Breeze
            | $crate::EntityKind::CamelHusk
            | $crate::EntityKind::CaveSpider
            | $crate::EntityKind::Creaking
            | $crate::EntityKind::Creeper
            | $crate::EntityKind::Drowned
            | $crate::EntityKind::ElderGuardian
            | $crate::EntityKind::Enderman
            | $crate::EntityKind::Endermite
            | $crate::EntityKind::EnderDragon
            | $crate::EntityKind::Evoker
            | $crate::EntityKind::Frostbite
            | $crate::EntityKind::Ghast
            | $crate::EntityKind::Giant
            | $crate::EntityKind::Guardian
            | $crate::EntityKind::Hoglin
            | $crate::EntityKind::Husk
            | $crate::EntityKind::Illusioner
            | $crate::EntityKind::MagmaCube
            | $crate::EntityKind::Parched
            | $crate::EntityKind::Phantom
            | $crate::EntityKind::Piglin
            | $crate::EntityKind::PiglinBrute
            | $crate::EntityKind::Pillager
            | $crate::EntityKind::Ravager
            | $crate::EntityKind::Shulker
            | $crate::EntityKind::Silverfish
            | $crate::EntityKind::Skeleton
            | $crate::EntityKind::Slime
            | $crate::EntityKind::Spider
            | $crate::EntityKind::Stray
            | $crate::EntityKind::SulfurCube
            | $crate::EntityKind::Vex
            | $crate::EntityKind::Vindicator
            | $crate::EntityKind::Warden
            | $crate::EntityKind::Witch
            | $crate::EntityKind::Wither
            | $crate::EntityKind::WitherSkeleton
            | $crate::EntityKind::Zoglin
            | $crate::EntityKind::Zombie
            | $crate::EntityKind::ZombieHorse
            | $crate::EntityKind::ZombieNautilus
            | $crate::EntityKind::ZombieVillager
            | $crate::EntityKind::ZombifiedPiglin
        )
    };
}

/// Compile-time check: entity kind has `aggressive` metadata.
#[macro_export]
macro_rules! is_aggressive_kind {
    ($kind:expr) => {
        matches!($kind,
            $crate::EntityKind::Allay
            | $crate::EntityKind::Axolotl
            | $crate::EntityKind::Bee
            | $crate::EntityKind::Blaze
            | $crate::EntityKind::Bogged
            | $crate::EntityKind::Breeze
            | $crate::EntityKind::CamelHusk
            | $crate::EntityKind::Cat
            | $crate::EntityKind::CaveSpider
            | $crate::EntityKind::Creaking
            | $crate::EntityKind::Creeper
            | $crate::EntityKind::Dolphin
            | $crate::EntityKind::Drowned
            | $crate::EntityKind::ElderGuardian
            | $crate::EntityKind::Enderman
            | $crate::EntityKind::Endermite
            | $crate::EntityKind::EnderDragon
            | $crate::EntityKind::Evoker
            | $crate::EntityKind::Fox
            | $crate::EntityKind::Frog
            | $crate::EntityKind::Frostbite
            | $crate::EntityKind::Ghast
            | $crate::EntityKind::Giant
            | $crate::EntityKind::Goat
            | $crate::EntityKind::Guardian
            | $crate::EntityKind::Hoglin
            | $crate::EntityKind::Husk
            | $crate::EntityKind::Illusioner
            | $crate::EntityKind::IronGolem
            | $crate::EntityKind::MagmaCube
            | $crate::EntityKind::Nautilus
            | $crate::EntityKind::Ocelot
            | $crate::EntityKind::Panda
            | $crate::EntityKind::Parched
            | $crate::EntityKind::Parrot
            | $crate::EntityKind::Phantom
            | $crate::EntityKind::Piglin
            | $crate::EntityKind::PiglinBrute
            | $crate::EntityKind::Pillager
            | $crate::EntityKind::PolarBear
            | $crate::EntityKind::Rabbit
            | $crate::EntityKind::Ravager
            | $crate::EntityKind::Shulker
            | $crate::EntityKind::Silverfish
            | $crate::EntityKind::Skeleton
            | $crate::EntityKind::Slime
            | $crate::EntityKind::Spider
            | $crate::EntityKind::Stray
            | $crate::EntityKind::SulfurCube
            | $crate::EntityKind::Vex
            | $crate::EntityKind::Vindicator
            | $crate::EntityKind::Warden
            | $crate::EntityKind::Witch
            | $crate::EntityKind::Wither
            | $crate::EntityKind::WitherSkeleton
            | $crate::EntityKind::Wolf
            | $crate::EntityKind::Zoglin
            | $crate::EntityKind::Zombie
            | $crate::EntityKind::ZombieHorse
            | $crate::EntityKind::ZombieNautilus
            | $crate::EntityKind::ZombieVillager
            | $crate::EntityKind::ZombifiedPiglin
            | $crate::EntityKind::Player
        )
    };
}

/// Compile-time check: entity kind has `passive` metadata.
#[macro_export]
macro_rules! is_passive_kind {
    ($kind:expr) => {
        matches!($kind,
            $crate::EntityKind::Armadillo
            | $crate::EntityKind::Bat
            | $crate::EntityKind::Camel
            | $crate::EntityKind::Chicken
            | $crate::EntityKind::Cod
            | $crate::EntityKind::CopperGolem
            | $crate::EntityKind::Cow
            | $crate::EntityKind::Donkey
            | $crate::EntityKind::HappyGhast
            | $crate::EntityKind::GlowSquid
            | $crate::EntityKind::Horse
            | $crate::EntityKind::Llama
            | $crate::EntityKind::Mooshroom
            | $crate::EntityKind::Mule
            | $crate::EntityKind::Pig
            | $crate::EntityKind::Pufferfish
            | $crate::EntityKind::Salmon
            | $crate::EntityKind::Sheep
            | $crate::EntityKind::SkeletonHorse
            | $crate::EntityKind::Sniffer
            | $crate::EntityKind::SnowGolem
            | $crate::EntityKind::Squid
            | $crate::EntityKind::Strider
            | $crate::EntityKind::Tadpole
            | $crate::EntityKind::TraderLlama
            | $crate::EntityKind::TropicalFish
            | $crate::EntityKind::Turtle
            | $crate::EntityKind::Villager
            | $crate::EntityKind::WanderingTrader
        )
    };
}

/// Compile-time check: entity kind has `aquatic` metadata.
#[macro_export]
macro_rules! is_aquatic_kind {
    ($kind:expr) => {
        matches!($kind,
            $crate::EntityKind::Axolotl
            | $crate::EntityKind::Cod
            | $crate::EntityKind::Dolphin
            | $crate::EntityKind::ElderGuardian
            | $crate::EntityKind::GlowSquid
            | $crate::EntityKind::Guardian
            | $crate::EntityKind::Nautilus
            | $crate::EntityKind::Pufferfish
            | $crate::EntityKind::Salmon
            | $crate::EntityKind::Squid
            | $crate::EntityKind::Tadpole
            | $crate::EntityKind::TropicalFish
            | $crate::EntityKind::Turtle
            | $crate::EntityKind::ZombieNautilus
        )
    };
}

/// Compile-time check: entity kind has `flying` metadata.
#[macro_export]
macro_rules! is_flying_kind {
    ($kind:expr) => {
        matches!($kind,
            $crate::EntityKind::Allay
            | $crate::EntityKind::Bat
            | $crate::EntityKind::Bee
            | $crate::EntityKind::Breeze
            | $crate::EntityKind::EnderDragon
            | $crate::EntityKind::Ghast
            | $crate::EntityKind::HappyGhast
            | $crate::EntityKind::Parrot
            | $crate::EntityKind::Phantom
            | $crate::EntityKind::Vex
            | $crate::EntityKind::Wither
        )
    };
}

/// Compile-time check: entity kind has `projectile` metadata.
#[macro_export]
macro_rules! is_projectile_kind {
    ($kind:expr) => {
        matches!($kind,
            $crate::EntityKind::Arrow
            | $crate::EntityKind::BreezeWindCharge
            | $crate::EntityKind::DragonFireball
            | $crate::EntityKind::Egg
            | $crate::EntityKind::EnderPearl
            | $crate::EntityKind::ExperienceBottle
            | $crate::EntityKind::Fireball
            | $crate::EntityKind::FireworkRocket
            | $crate::EntityKind::IceBall
            | $crate::EntityKind::LlamaSpit
            | $crate::EntityKind::SplashPotion
            | $crate::EntityKind::LingeringPotion
            | $crate::EntityKind::ShulkerBullet
            | $crate::EntityKind::SmallFireball
            | $crate::EntityKind::Snowball
            | $crate::EntityKind::SpectralArrow
            | $crate::EntityKind::Trident
            | $crate::EntityKind::WindCharge
            | $crate::EntityKind::WitherSkull
            | $crate::EntityKind::FishingBobber
        )
    };
}

/// Compile-time check: entity kind has `minecart` metadata.
#[macro_export]
macro_rules! is_minecart_kind {
    ($kind:expr) => {
        matches!($kind,
            $crate::EntityKind::ChestMinecart
            | $crate::EntityKind::CommandBlockMinecart
            | $crate::EntityKind::FurnaceMinecart
            | $crate::EntityKind::HopperMinecart
            | $crate::EntityKind::Minecart
            | $crate::EntityKind::SpawnerMinecart
            | $crate::EntityKind::TntMinecart
        )
    };
}

/// Compile-time check: entity kind has `boat` metadata.
#[macro_export]
macro_rules! is_boat_kind {
    ($kind:expr) => {
        matches!($kind,
            $crate::EntityKind::AcaciaBoat
            | $crate::EntityKind::AcaciaChestBoat
            | $crate::EntityKind::BambooChestRaft
            | $crate::EntityKind::BambooRaft
            | $crate::EntityKind::BirchBoat
            | $crate::EntityKind::BirchChestBoat
            | $crate::EntityKind::CherryBoat
            | $crate::EntityKind::CherryChestBoat
            | $crate::EntityKind::DarkOakBoat
            | $crate::EntityKind::DarkOakChestBoat
            | $crate::EntityKind::JungleBoat
            | $crate::EntityKind::JungleChestBoat
            | $crate::EntityKind::MangroveBoat
            | $crate::EntityKind::MangroveChestBoat
            | $crate::EntityKind::OakBoat
            | $crate::EntityKind::OakChestBoat
            | $crate::EntityKind::PaleOakBoat
            | $crate::EntityKind::PaleOakChestBoat
            | $crate::EntityKind::PoplarBoat
            | $crate::EntityKind::PoplarChestBoat
            | $crate::EntityKind::SpruceBoat
            | $crate::EntityKind::SpruceChestBoat
        )
    };
}

/// Compile-time check: entity kind has `item` metadata.
#[macro_export]
macro_rules! is_item_kind {
    ($kind:expr) => {
        matches!($kind,
            $crate::EntityKind::Item
        )
    };
}

/// Compile-time check: entity kind has `experience_orb` metadata.
#[macro_export]
macro_rules! is_experience_orb_kind {
    ($kind:expr) => {
        matches!($kind,
            $crate::EntityKind::ExperienceOrb
        )
    };
}

/// Compile-time check: entity kind has `display` metadata.
#[macro_export]
macro_rules! is_display_kind {
    ($kind:expr) => {
        matches!($kind,
            $crate::EntityKind::BlockDisplay
            | $crate::EntityKind::ItemDisplay
            | $crate::EntityKind::TextDisplay
        )
    };
}

/// Compile-time check: entity kind has `player` metadata.
#[macro_export]
macro_rules! is_player_kind {
    ($kind:expr) => {
        matches!($kind,
            $crate::EntityKind::Player
        )
    };
}

/// Compile-time check: entity kind has `undead` metadata.
#[macro_export]
macro_rules! is_undead_kind {
    ($kind:expr) => {
        matches!($kind,
            $crate::EntityKind::Bogged
            | $crate::EntityKind::CamelHusk
            | $crate::EntityKind::Drowned
            | $crate::EntityKind::Frostbite
            | $crate::EntityKind::Husk
            | $crate::EntityKind::Parched
            | $crate::EntityKind::Phantom
            | $crate::EntityKind::Skeleton
            | $crate::EntityKind::SkeletonHorse
            | $crate::EntityKind::Stray
            | $crate::EntityKind::Wither
            | $crate::EntityKind::WitherSkeleton
            | $crate::EntityKind::Zoglin
            | $crate::EntityKind::Zombie
            | $crate::EntityKind::ZombieHorse
            | $crate::EntityKind::ZombieNautilus
            | $crate::EntityKind::ZombieVillager
            | $crate::EntityKind::ZombifiedPiglin
        )
    };
}

/// Compile-time check: entity kind has `arthropod` metadata.
#[macro_export]
macro_rules! is_arthropod_kind {
    ($kind:expr) => {
        matches!($kind,
            $crate::EntityKind::Bee
            | $crate::EntityKind::CaveSpider
            | $crate::EntityKind::Endermite
            | $crate::EntityKind::Silverfish
            | $crate::EntityKind::Spider
        )
    };
}

/// Compile-time check: entity kind has `illager` metadata.
#[macro_export]
macro_rules! is_illager_kind {
    ($kind:expr) => {
        matches!($kind,
            $crate::EntityKind::Evoker
            | $crate::EntityKind::Illusioner
            | $crate::EntityKind::Pillager
            | $crate::EntityKind::Vindicator
        )
    };
}

/// Compile-time check: entity kind has `raider` metadata.
#[macro_export]
macro_rules! is_raider_kind {
    ($kind:expr) => {
        matches!($kind,
            $crate::EntityKind::Evoker
            | $crate::EntityKind::Illusioner
            | $crate::EntityKind::Pillager
            | $crate::EntityKind::Ravager
            | $crate::EntityKind::Vindicator
            | $crate::EntityKind::Witch
        )
    };
}

/// Compile-time check: entity kind has `tameable` metadata.
#[macro_export]
macro_rules! is_tameable_kind {
    ($kind:expr) => {
        matches!($kind,
            $crate::EntityKind::Cat
            | $crate::EntityKind::Nautilus
            | $crate::EntityKind::Parrot
            | $crate::EntityKind::Wolf
            | $crate::EntityKind::ZombieNautilus
        )
    };
}

/// Compile-time check: entity kind has `mount` metadata.
#[macro_export]
macro_rules! is_mount_kind {
    ($kind:expr) => {
        matches!($kind,
            $crate::EntityKind::Camel
            | $crate::EntityKind::CamelHusk
            | $crate::EntityKind::Donkey
            | $crate::EntityKind::Horse
            | $crate::EntityKind::Llama
            | $crate::EntityKind::Mule
            | $crate::EntityKind::Nautilus
            | $crate::EntityKind::Pig
            | $crate::EntityKind::SkeletonHorse
            | $crate::EntityKind::Strider
            | $crate::EntityKind::TraderLlama
            | $crate::EntityKind::ZombieHorse
            | $crate::EntityKind::ZombieNautilus
        )
    };
}

/// Compile-time check: entity kind has `fall_damage_immune` metadata.
#[macro_export]
macro_rules! is_fall_damage_immune_kind {
    ($kind:expr) => {
        matches!($kind,
            $crate::EntityKind::Allay
            | $crate::EntityKind::Bat
            | $crate::EntityKind::Bee
            | $crate::EntityKind::Blaze
            | $crate::EntityKind::Breeze
            | $crate::EntityKind::Cat
            | $crate::EntityKind::Chicken
            | $crate::EntityKind::CopperGolem
            | $crate::EntityKind::Ghast
            | $crate::EntityKind::HappyGhast
            | $crate::EntityKind::IronGolem
            | $crate::EntityKind::MagmaCube
            | $crate::EntityKind::Ocelot
            | $crate::EntityKind::Parrot
            | $crate::EntityKind::Phantom
            | $crate::EntityKind::Shulker
            | $crate::EntityKind::SnowGolem
            | $crate::EntityKind::Wither
        )
    };
}

/// Compile-time check: entity kind has `burn_in_daylight` metadata.
#[macro_export]
macro_rules! is_burn_in_daylight_kind {
    ($kind:expr) => {
        matches!($kind,
            $crate::EntityKind::Bogged
            | $crate::EntityKind::Drowned
            | $crate::EntityKind::Frostbite
            | $crate::EntityKind::Phantom
            | $crate::EntityKind::Skeleton
            | $crate::EntityKind::Stray
            | $crate::EntityKind::WitherSkeleton
            | $crate::EntityKind::Zombie
            | $crate::EntityKind::ZombieHorse
            | $crate::EntityKind::ZombieNautilus
            | $crate::EntityKind::ZombieVillager
        )
    };
}

/// Compile-time check: entity kind has `boss` metadata.
#[macro_export]
macro_rules! is_boss_kind {
    ($kind:expr) => {
        matches!($kind,
            $crate::EntityKind::EnderDragon
            | $crate::EntityKind::Warden
            | $crate::EntityKind::Wither
        )
    };
}

/// Compile-time check: entity kind has `non_living` metadata.
#[macro_export]
macro_rules! is_non_living_kind {
    ($kind:expr) => {
        matches!($kind,
            $crate::EntityKind::AcaciaBoat
            | $crate::EntityKind::AcaciaChestBoat
            | $crate::EntityKind::AreaEffectCloud
            | $crate::EntityKind::Arrow
            | $crate::EntityKind::BambooChestRaft
            | $crate::EntityKind::BambooRaft
            | $crate::EntityKind::BirchBoat
            | $crate::EntityKind::BirchChestBoat
            | $crate::EntityKind::BlockDisplay
            | $crate::EntityKind::BreezeWindCharge
            | $crate::EntityKind::CherryBoat
            | $crate::EntityKind::CherryChestBoat
            | $crate::EntityKind::ChestMinecart
            | $crate::EntityKind::CommandBlockMinecart
            | $crate::EntityKind::Cushion
            | $crate::EntityKind::DarkOakBoat
            | $crate::EntityKind::DarkOakChestBoat
            | $crate::EntityKind::DragonFireball
            | $crate::EntityKind::Egg
            | $crate::EntityKind::EnderPearl
            | $crate::EntityKind::EndCrystal
            | $crate::EntityKind::EvokerFangs
            | $crate::EntityKind::ExperienceBottle
            | $crate::EntityKind::ExperienceOrb
            | $crate::EntityKind::EyeOfEnder
            | $crate::EntityKind::FallingBlock
            | $crate::EntityKind::Fireball
            | $crate::EntityKind::FireworkRocket
            | $crate::EntityKind::FurnaceMinecart
            | $crate::EntityKind::GlowItemFrame
            | $crate::EntityKind::HopperMinecart
            | $crate::EntityKind::IceBall
            | $crate::EntityKind::Interaction
            | $crate::EntityKind::Item
            | $crate::EntityKind::ItemDisplay
            | $crate::EntityKind::ItemFrame
            | $crate::EntityKind::JungleBoat
            | $crate::EntityKind::JungleChestBoat
            | $crate::EntityKind::LeashKnot
            | $crate::EntityKind::LightningBolt
            | $crate::EntityKind::LlamaSpit
            | $crate::EntityKind::MangroveBoat
            | $crate::EntityKind::MangroveChestBoat
            | $crate::EntityKind::Marker
            | $crate::EntityKind::Minecart
            | $crate::EntityKind::OakBoat
            | $crate::EntityKind::OakChestBoat
            | $crate::EntityKind::OminousItemSpawner
            | $crate::EntityKind::Painting
            | $crate::EntityKind::PaleOakBoat
            | $crate::EntityKind::PaleOakChestBoat
            | $crate::EntityKind::PoplarBoat
            | $crate::EntityKind::PoplarChestBoat
            | $crate::EntityKind::SplashPotion
            | $crate::EntityKind::LingeringPotion
            | $crate::EntityKind::ShulkerBullet
            | $crate::EntityKind::SmallFireball
            | $crate::EntityKind::Snowball
            | $crate::EntityKind::SpawnerMinecart
            | $crate::EntityKind::SpectralArrow
            | $crate::EntityKind::SpruceBoat
            | $crate::EntityKind::SpruceChestBoat
            | $crate::EntityKind::TextDisplay
            | $crate::EntityKind::Tnt
            | $crate::EntityKind::TntMinecart
            | $crate::EntityKind::Trident
            | $crate::EntityKind::WindCharge
            | $crate::EntityKind::WitherSkull
            | $crate::EntityKind::FishingBobber
        )
    };
}
