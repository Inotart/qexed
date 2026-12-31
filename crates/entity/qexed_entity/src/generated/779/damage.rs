// GENERATED FILE — DO NOT EDIT.
// Regenerate with: python crates/entity/qexed_entity/tools/gen_entities.py --apply
// Sources: 779 entity registry + joined-26.4.1.jar (protocol 779).

#![allow(clippy::large_const_arrays, clippy::approx_constant, clippy::excessive_precision)]

pub const DAMAGE_TYPE_COUNT: usize = 51;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum DamageScaling { WhenCausedByLivingNonPlayer = 0, Always = 1 }
impl DamageScaling {
    pub const fn name(self) -> &'static str {
        match self { DamageScaling::WhenCausedByLivingNonPlayer => "when_caused_by_living_non_player", DamageScaling::Always => "always" }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum DamageEffects { Burning = 0, Drowning = 1, Freezing = 2, Poking = 3, Thorns = 4 }
impl DamageEffects {
    pub const fn name(self) -> &'static str {
        match self { DamageEffects::Burning => "burning", DamageEffects::Drowning => "drowning", DamageEffects::Freezing => "freezing", DamageEffects::Poking => "poking", DamageEffects::Thorns => "thorns" }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum DeathMessageType { FallVariants = 0, IntentionalGameDesign = 1 }
impl DeathMessageType {
    pub const fn name(self) -> &'static str {
        match self { DeathMessageType::FallVariants => "fall_variants", DeathMessageType::IntentionalGameDesign => "intentional_game_design" }
    }
}

/// All 51 damage types present in 26.4.1 `data/minecraft/damage_type/*.json` (sorted by id).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u8)]
pub enum DamageType {
    Arrow = 0,
    BadRespawnPoint = 1,
    Cactus = 2,
    Campfire = 3,
    Cramming = 4,
    DragonBreath = 5,
    Drown = 6,
    DryOut = 7,
    EnderPearl = 8,
    Explosion = 9,
    Fall = 10,
    FallingAnvil = 11,
    FallingBlock = 12,
    FallingStalactite = 13,
    Fireball = 14,
    Fireworks = 15,
    FlyIntoWall = 16,
    Freeze = 17,
    Generic = 18,
    GenericKill = 19,
    HotFloor = 20,
    InFire = 21,
    InWall = 22,
    IndirectMagic = 23,
    Lava = 24,
    LightningBolt = 25,
    MaceSmash = 26,
    Magic = 27,
    MobAttack = 28,
    MobAttackNoAggro = 29,
    MobProjectile = 30,
    OnFire = 31,
    OutOfWorld = 32,
    OutsideBorder = 33,
    PlayerAttack = 34,
    PlayerExplosion = 35,
    SonicBoom = 36,
    Spear = 37,
    Spit = 38,
    Stalagmite = 39,
    Starve = 40,
    Sting = 41,
    SulfurCubeHot = 42,
    SweetBerryBush = 43,
    Thorns = 44,
    Thrown = 45,
    Trident = 46,
    UnattributedFireball = 47,
    WindCharge = 48,
    Wither = 49,
    WitherSkull = 50,
}

pub const DAMAGE_TYPE_NAMES: [&str; 51] = [
    "arrow", "bad_respawn_point", "cactus", "campfire", "cramming", "dragon_breath", "drown",
    "dry_out", "ender_pearl", "explosion", "fall", "falling_anvil", "falling_block",
    "falling_stalactite", "fireball", "fireworks", "fly_into_wall", "freeze", "generic",
    "generic_kill", "hot_floor", "in_fire", "in_wall", "indirect_magic", "lava", "lightning_bolt",
    "mace_smash", "magic", "mob_attack", "mob_attack_no_aggro", "mob_projectile", "on_fire",
    "out_of_world", "outside_border", "player_attack", "player_explosion", "sonic_boom", "spear",
    "spit", "stalagmite", "starve", "sting", "sulfur_cube_hot", "sweet_berry_bush", "thorns",
    "thrown", "trident", "unattributed_fireball", "wind_charge", "wither", "wither_skull",
];

/// Damage type tag bits stored in `DamageTypeMeta::tags`.
pub const DAMAGE_FLAG_ALWAYS_HURTS_ENDER_DRAGONS: u64 = 1u64 << 0;
pub const DAMAGE_FLAG_ALWAYS_KILLS_ARMOR_STANDS: u64 = 1u64 << 1;
pub const DAMAGE_FLAG_ALWAYS_MOST_SIGNIFICANT_FALL: u64 = 1u64 << 2;
pub const DAMAGE_FLAG_ALWAYS_TRIGGERS_SILVERFISH: u64 = 1u64 << 3;
pub const DAMAGE_FLAG_AVOIDS_GUARDIAN_THORNS: u64 = 1u64 << 4;
pub const DAMAGE_FLAG_BURN_FROM_STEPPING: u64 = 1u64 << 5;
pub const DAMAGE_FLAG_BURNS_ARMOR_STANDS: u64 = 1u64 << 6;
pub const DAMAGE_FLAG_BYPASSES_ARMOR: u64 = 1u64 << 7;
pub const DAMAGE_FLAG_BYPASSES_COOLDOWN: u64 = 1u64 << 8;
pub const DAMAGE_FLAG_BYPASSES_EFFECTS: u64 = 1u64 << 9;
pub const DAMAGE_FLAG_BYPASSES_ENCHANTMENTS: u64 = 1u64 << 10;
pub const DAMAGE_FLAG_BYPASSES_INVULNERABILITY: u64 = 1u64 << 11;
pub const DAMAGE_FLAG_BYPASSES_RESISTANCE: u64 = 1u64 << 12;
pub const DAMAGE_FLAG_BYPASSES_SHIELD: u64 = 1u64 << 13;
pub const DAMAGE_FLAG_BYPASSES_WOLF_ARMOR: u64 = 1u64 << 14;
pub const DAMAGE_FLAG_CAN_BREAK_ARMOR_STAND: u64 = 1u64 << 15;
pub const DAMAGE_FLAG_CANNOT_HURT_PERCHING_ENDER_DRAGON: u64 = 1u64 << 16;
pub const DAMAGE_FLAG_DAMAGES_HELMET: u64 = 1u64 << 17;
pub const DAMAGE_FLAG_IGNITES_ARMOR_STANDS: u64 = 1u64 << 18;
pub const DAMAGE_FLAG_IS_DROWNING: u64 = 1u64 << 19;
pub const DAMAGE_FLAG_IS_EXPLOSION: u64 = 1u64 << 20;
pub const DAMAGE_FLAG_IS_FALL: u64 = 1u64 << 21;
pub const DAMAGE_FLAG_IS_FIRE: u64 = 1u64 << 22;
pub const DAMAGE_FLAG_IS_FREEZING: u64 = 1u64 << 23;
pub const DAMAGE_FLAG_IS_LIGHTNING: u64 = 1u64 << 24;
pub const DAMAGE_FLAG_IS_PLAYER_ATTACK: u64 = 1u64 << 25;
pub const DAMAGE_FLAG_IS_PROJECTILE: u64 = 1u64 << 26;
pub const DAMAGE_FLAG_MACE_SMASH: u64 = 1u64 << 27;
pub const DAMAGE_FLAG_NO_ANGER: u64 = 1u64 << 28;
pub const DAMAGE_FLAG_NO_HURT_SOUND: u64 = 1u64 << 29;
pub const DAMAGE_FLAG_NO_IMPACT: u64 = 1u64 << 30;
pub const DAMAGE_FLAG_NO_KNOCKBACK: u64 = 1u64 << 31;
pub const DAMAGE_FLAG_NO_WOLF_RETALIATION: u64 = 1u64 << 32;
pub const DAMAGE_FLAG_PANIC_CAUSES: u64 = 1u64 << 33;
pub const DAMAGE_FLAG_PANIC_ENVIRONMENTAL_CAUSES: u64 = 1u64 << 34;
pub const DAMAGE_FLAG_SULFUR_CUBE_WITH_BLOCK_IMMUNE_TO: u64 = 1u64 << 35;
pub const DAMAGE_FLAG_WITCH_RESISTANT_TO: u64 = 1u64 << 36;
pub const DAMAGE_FLAG_WITHER_IMMUNE_TO: u64 = 1u64 << 37;

/// Static metadata of a 26.4.1 damage type.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct DamageTypeMeta {
    pub name: &'static str,
    pub message_id: &'static str,
    pub exhaustion: f32,
    pub scaling: DamageScaling,
    pub effects: Option<DamageEffects>,
    pub death_message_type: Option<DeathMessageType>,
    pub tags: u64,
}

pub const DAMAGE_TYPE_METAS: [DamageTypeMeta; 51] = [
    DamageTypeMeta {
        name: "arrow",
        message_id: "arrow",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 43016847362,
    },
    DamageTypeMeta {
        name: "bad_respawn_point",
        message_id: "badRespawnPoint",
        exhaustion: 0.1,
        scaling: DamageScaling::Always,
        effects: None,
        death_message_type: Some(DeathMessageType::IntentionalGameDesign),
        tags: 36508270609,
    },
    DamageTypeMeta {
        name: "cactus",
        message_id: "cactus",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 62277033984,
    },
    DamageTypeMeta {
        name: "campfire",
        message_id: "inFire",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: Some(DamageEffects::Burning),
        death_message_type: None,
        tags: 2151948320,
    },
    DamageTypeMeta {
        name: "cramming",
        message_id: "cramming",
        exhaustion: 0.0,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 2147508352,
    },
    DamageTypeMeta {
        name: "dragon_breath",
        message_id: "dragonBreath",
        exhaustion: 0.0,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 10737426560,
    },
    DamageTypeMeta {
        name: "drown",
        message_id: "drown",
        exhaustion: 0.0,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: Some(DamageEffects::Drowning),
        death_message_type: None,
        tags: 140660727936,
    },
    DamageTypeMeta {
        name: "dry_out",
        message_id: "dryout",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 36507246592,
    },
    DamageTypeMeta {
        name: "ender_pearl",
        message_id: "fall",
        exhaustion: 0.0,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: Some(DeathMessageType::FallVariants),
        tags: 2149589120,
    },
    DamageTypeMeta {
        name: "explosion",
        message_id: "explosion",
        exhaustion: 0.1,
        scaling: DamageScaling::Always,
        effects: None,
        death_message_type: None,
        tags: 45098205201,
    },
    DamageTypeMeta {
        name: "fall",
        message_id: "fall",
        exhaustion: 0.0,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: Some(DeathMessageType::FallVariants),
        tags: 36509327488,
    },
    DamageTypeMeta {
        name: "falling_anvil",
        message_id: "anvil",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 34359877632,
    },
    DamageTypeMeta {
        name: "falling_block",
        message_id: "fallingBlock",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 34359869440,
    },
    DamageTypeMeta {
        name: "falling_stalactite",
        message_id: "fallingStalactite",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 34359877632,
    },
    DamageTypeMeta {
        name: "fireball",
        message_id: "fireball",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: Some(DamageEffects::Burning),
        death_message_type: None,
        tags: 8661237762,
    },
    DamageTypeMeta {
        name: "fireworks",
        message_id: "fireworks",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 42950721553,
    },
    DamageTypeMeta {
        name: "fly_into_wall",
        message_id: "flyIntoWall",
        exhaustion: 0.0,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 2147491968,
    },
    DamageTypeMeta {
        name: "freeze",
        message_id: "freeze",
        exhaustion: 0.0,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: Some(DamageEffects::Freezing),
        death_message_type: None,
        tags: 62285439104,
    },
    DamageTypeMeta {
        name: "generic",
        message_id: "generic",
        exhaustion: 0.0,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 2147491968,
    },
    DamageTypeMeta {
        name: "generic_kill",
        message_id: "genericKill",
        exhaustion: 0.0,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 2147514752,
    },
    DamageTypeMeta {
        name: "hot_floor",
        message_id: "hotFloor",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: Some(DamageEffects::Burning),
        death_message_type: None,
        tags: 62281228320,
    },
    DamageTypeMeta {
        name: "in_fire",
        message_id: "inFire",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: Some(DamageEffects::Burning),
        death_message_type: None,
        tags: 27921752064,
    },
    DamageTypeMeta {
        name: "in_wall",
        message_id: "inWall",
        exhaustion: 0.0,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 2147508352,
    },
    DamageTypeMeta {
        name: "indirect_magic",
        message_id: "indirectMagic",
        exhaustion: 0.0,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 77309436032,
    },
    DamageTypeMeta {
        name: "lava",
        message_id: "lava",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: Some(DamageEffects::Burning),
        death_message_type: None,
        tags: 27921489920,
    },
    DamageTypeMeta {
        name: "lightning_bolt",
        message_id: "lightningBolt",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 27934072832,
    },
    DamageTypeMeta {
        name: "mace_smash",
        message_id: "mace_smash",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 43117477888,
    },
    DamageTypeMeta {
        name: "magic",
        message_id: "magic",
        exhaustion: 0.0,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 79456919704,
    },
    DamageTypeMeta {
        name: "mob_attack",
        message_id: "mob",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 42949672960,
    },
    DamageTypeMeta {
        name: "mob_attack_no_aggro",
        message_id: "mob",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 34628173824,
    },
    DamageTypeMeta {
        name: "mob_projectile",
        message_id: "mob",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 43016781824,
    },
    DamageTypeMeta {
        name: "on_fire",
        message_id: "onFire",
        exhaustion: 0.0,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: Some(DamageEffects::Burning),
        death_message_type: None,
        tags: 27921490112,
    },
    DamageTypeMeta {
        name: "out_of_world",
        message_id: "outOfWorld",
        exhaustion: 0.0,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 2147514500,
    },
    DamageTypeMeta {
        name: "outside_border",
        message_id: "outsideBorder",
        exhaustion: 0.0,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 2147508352,
    },
    DamageTypeMeta {
        name: "player_attack",
        message_id: "player",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 42983260160,
    },
    DamageTypeMeta {
        name: "player_explosion",
        message_id: "explosion.player",
        exhaustion: 0.1,
        scaling: DamageScaling::Always,
        effects: None,
        death_message_type: None,
        tags: 45098237969,
    },
    DamageTypeMeta {
        name: "sonic_boom",
        message_id: "sonic_boom",
        exhaustion: 0.0,
        scaling: DamageScaling::Always,
        effects: None,
        death_message_type: None,
        tags: 77309420672,
    },
    DamageTypeMeta {
        name: "spear",
        message_id: "spear",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 45130743808,
    },
    DamageTypeMeta {
        name: "spit",
        message_id: "mob",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 34359738368,
    },
    DamageTypeMeta {
        name: "stalagmite",
        message_id: "stalagmite",
        exhaustion: 0.0,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 36509327488,
    },
    DamageTypeMeta {
        name: "starve",
        message_id: "starve",
        exhaustion: 0.0,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 2147508864,
    },
    DamageTypeMeta {
        name: "sting",
        message_id: "sting",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 42949672960,
    },
    DamageTypeMeta {
        name: "sulfur_cube_hot",
        message_id: "sulfurCubeHot",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: Some(DamageEffects::Burning),
        death_message_type: None,
        tags: 66576195616,
    },
    DamageTypeMeta {
        name: "sweet_berry_bush",
        message_id: "sweetBerryBush",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: Some(DamageEffects::Poking),
        death_message_type: None,
        tags: 36507230208,
    },
    DamageTypeMeta {
        name: "thorns",
        message_id: "thorns",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: Some(DamageEffects::Thorns),
        death_message_type: None,
        tags: 68719493136,
    },
    DamageTypeMeta {
        name: "thrown",
        message_id: "thrown",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 43016847360,
    },
    DamageTypeMeta {
        name: "trident",
        message_id: "trident",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 43016847362,
    },
    DamageTypeMeta {
        name: "unattributed_fireball",
        message_id: "onFire",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: Some(DamageEffects::Burning),
        death_message_type: None,
        tags: 8661237760,
    },
    DamageTypeMeta {
        name: "wind_charge",
        message_id: "mob",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 43016847362,
    },
    DamageTypeMeta {
        name: "wither",
        message_id: "wither",
        exhaustion: 0.0,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 10737442944,
    },
    DamageTypeMeta {
        name: "wither_skull",
        message_id: "witherSkull",
        exhaustion: 0.1,
        scaling: DamageScaling::WhenCausedByLivingNonPlayer,
        effects: None,
        death_message_type: None,
        tags: 8657043458,
    },
];

impl DamageType {
    pub const ALL: [DamageType; 51] = [
        DamageType::Arrow, DamageType::BadRespawnPoint, DamageType::Cactus, DamageType::Campfire,
        DamageType::Cramming, DamageType::DragonBreath, DamageType::Drown, DamageType::DryOut,
        DamageType::EnderPearl, DamageType::Explosion, DamageType::Fall, DamageType::FallingAnvil,
        DamageType::FallingBlock, DamageType::FallingStalactite, DamageType::Fireball,
        DamageType::Fireworks, DamageType::FlyIntoWall, DamageType::Freeze, DamageType::Generic,
        DamageType::GenericKill, DamageType::HotFloor, DamageType::InFire, DamageType::InWall,
        DamageType::IndirectMagic, DamageType::Lava, DamageType::LightningBolt,
        DamageType::MaceSmash, DamageType::Magic, DamageType::MobAttack,
        DamageType::MobAttackNoAggro, DamageType::MobProjectile, DamageType::OnFire,
        DamageType::OutOfWorld, DamageType::OutsideBorder, DamageType::PlayerAttack,
        DamageType::PlayerExplosion, DamageType::SonicBoom, DamageType::Spear, DamageType::Spit,
        DamageType::Stalagmite, DamageType::Starve, DamageType::Sting, DamageType::SulfurCubeHot,
        DamageType::SweetBerryBush, DamageType::Thorns, DamageType::Thrown, DamageType::Trident,
        DamageType::UnattributedFireball, DamageType::WindCharge, DamageType::Wither,
        DamageType::WitherSkull,
    ];
    pub const fn id(self) -> u8 { self as u8 }
    pub const fn name(self) -> &'static str { DAMAGE_TYPE_NAMES[self as usize] }
    pub const fn meta(self) -> &'static DamageTypeMeta { &DAMAGE_TYPE_METAS[self as usize] }
    pub const fn has_flag(self, flag: u64) -> bool { (self.meta().tags & flag) != 0 }
    pub fn from_name(name: &str) -> Option<DamageType> {
        let bare = name.strip_prefix("minecraft:").unwrap_or(name);
        match bare {
            "arrow" => Some(DamageType::Arrow),
            "bad_respawn_point" => Some(DamageType::BadRespawnPoint),
            "cactus" => Some(DamageType::Cactus),
            "campfire" => Some(DamageType::Campfire),
            "cramming" => Some(DamageType::Cramming),
            "dragon_breath" => Some(DamageType::DragonBreath),
            "drown" => Some(DamageType::Drown),
            "dry_out" => Some(DamageType::DryOut),
            "ender_pearl" => Some(DamageType::EnderPearl),
            "explosion" => Some(DamageType::Explosion),
            "fall" => Some(DamageType::Fall),
            "falling_anvil" => Some(DamageType::FallingAnvil),
            "falling_block" => Some(DamageType::FallingBlock),
            "falling_stalactite" => Some(DamageType::FallingStalactite),
            "fireball" => Some(DamageType::Fireball),
            "fireworks" => Some(DamageType::Fireworks),
            "fly_into_wall" => Some(DamageType::FlyIntoWall),
            "freeze" => Some(DamageType::Freeze),
            "generic" => Some(DamageType::Generic),
            "generic_kill" => Some(DamageType::GenericKill),
            "hot_floor" => Some(DamageType::HotFloor),
            "in_fire" => Some(DamageType::InFire),
            "in_wall" => Some(DamageType::InWall),
            "indirect_magic" => Some(DamageType::IndirectMagic),
            "lava" => Some(DamageType::Lava),
            "lightning_bolt" => Some(DamageType::LightningBolt),
            "mace_smash" => Some(DamageType::MaceSmash),
            "magic" => Some(DamageType::Magic),
            "mob_attack" => Some(DamageType::MobAttack),
            "mob_attack_no_aggro" => Some(DamageType::MobAttackNoAggro),
            "mob_projectile" => Some(DamageType::MobProjectile),
            "on_fire" => Some(DamageType::OnFire),
            "out_of_world" => Some(DamageType::OutOfWorld),
            "outside_border" => Some(DamageType::OutsideBorder),
            "player_attack" => Some(DamageType::PlayerAttack),
            "player_explosion" => Some(DamageType::PlayerExplosion),
            "sonic_boom" => Some(DamageType::SonicBoom),
            "spear" => Some(DamageType::Spear),
            "spit" => Some(DamageType::Spit),
            "stalagmite" => Some(DamageType::Stalagmite),
            "starve" => Some(DamageType::Starve),
            "sting" => Some(DamageType::Sting),
            "sulfur_cube_hot" => Some(DamageType::SulfurCubeHot),
            "sweet_berry_bush" => Some(DamageType::SweetBerryBush),
            "thorns" => Some(DamageType::Thorns),
            "thrown" => Some(DamageType::Thrown),
            "trident" => Some(DamageType::Trident),
            "unattributed_fireball" => Some(DamageType::UnattributedFireball),
            "wind_charge" => Some(DamageType::WindCharge),
            "wither" => Some(DamageType::Wither),
            "wither_skull" => Some(DamageType::WitherSkull),
            _ => None,
        }
    }
}

/// O(1) static metadata lookup by damage type.
pub const fn damage_meta(kind: DamageType) -> &'static DamageTypeMeta { kind.meta() }
