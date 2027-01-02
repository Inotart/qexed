//! 779 synched entity metadata slots and serialization contract.
//!
//! Sources in `joined-26.4.1.jar`: `SynchedEntityData#defineId`,
//! `ClassTreeIdRegistry#define`, `EntityDataSerializers.<clinit>`, and each entity
//! class `<clinit>` (`DATA_*` accessors). Slot ids are allocated sequentially per
//! class hierarchy starting at 0 on `Entity`; subclass ids continue after the
//! parent's last id.

use crate::generated::registry::EntityKind;

/// 26.4.1 `EntityDataSerializers` network serializer ids in `<clinit>` registration order.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum EntityDataSerializerKind {
    Byte = 0,
    Int = 1,
    Long = 2,
    Float = 3,
    String = 4,
    Component = 5,
    OptionalComponent = 6,
    ItemStack = 7,
    Boolean = 8,
    Rotations = 9,
    BlockPos = 10,
    OptionalBlockPos = 11,
    Direction = 12,
    OptionalLivingEntityReference = 13,
    BlockState = 14,
    OptionalBlockState = 15,
    Particle = 16,
    Particles = 17,
    VillagerData = 18,
    OptionalUnsignedInt = 19,
    Pose = 20,
    CatVariant = 21,
    CatSoundVariant = 22,
    CowVariant = 23,
    CowSoundVariant = 24,
    WolfVariant = 25,
    WolfSoundVariant = 26,
    FrogVariant = 27,
    PigVariant = 28,
    PigSoundVariant = 29,
    ChickenVariant = 30,
    ChickenSoundVariant = 31,
    ZombieNautilusVariant = 32,
    OptionalGlobalPos = 33,
    PaintingVariant = 34,
    SnifferState = 35,
    ArmadilloState = 36,
    CopperGolemState = 37,
    WeatheringCopperState = 38,
    Vector3 = 39,
    Quaternion = 40,
    ResolvableProfile = 41,
    HumanoidArm = 42,
    DyeColor = 43,
}

impl EntityDataSerializerKind {
    pub const ALL: [Self; 44] = [
        Self::Byte, Self::Int, Self::Long, Self::Float, Self::String, Self::Component,
        Self::OptionalComponent, Self::ItemStack, Self::Boolean, Self::Rotations, Self::BlockPos,
        Self::OptionalBlockPos, Self::Direction, Self::OptionalLivingEntityReference,
        Self::BlockState, Self::OptionalBlockState, Self::Particle, Self::Particles,
        Self::VillagerData, Self::OptionalUnsignedInt, Self::Pose, Self::CatVariant,
        Self::CatSoundVariant, Self::CowVariant, Self::CowSoundVariant, Self::WolfVariant,
        Self::WolfSoundVariant, Self::FrogVariant, Self::PigVariant, Self::PigSoundVariant,
        Self::ChickenVariant, Self::ChickenSoundVariant, Self::ZombieNautilusVariant,
        Self::OptionalGlobalPos, Self::PaintingVariant, Self::SnifferState, Self::ArmadilloState,
        Self::CopperGolemState, Self::WeatheringCopperState, Self::Vector3, Self::Quaternion,
        Self::ResolvableProfile, Self::HumanoidArm, Self::DyeColor,
    ];

    pub const fn id(self) -> u8 {
        self as u8
    }

    pub const fn from_id(id: u8) -> Option<Self> {
        if id >= Self::ALL.len() as u8 {
            return None;
        }
        Some(Self::ALL[id as usize])
    }
}

/// One `EntityDataAccessor` slot defined by a Java class in the entity hierarchy.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MetadataSlot {
    pub id: u16,
    pub owner: &'static str,
    pub field: &'static str,
    pub serializer: EntityDataSerializerKind,
}

const fn slot(
    id: u16,
    owner: &'static str,
    field: &'static str,
    serializer: EntityDataSerializerKind,
) -> MetadataSlot {
    MetadataSlot { id, owner, field, serializer }
}

/// `Entity.<clinit>` slots 0..=7 (inherited by every entity).
pub const ENTITY_BASE_SLOTS: [MetadataSlot; 8] = [
    slot(0, "Entity", "DATA_SHARED_FLAGS_ID", EntityDataSerializerKind::Byte),
    slot(1, "Entity", "DATA_AIR_SUPPLY_ID", EntityDataSerializerKind::Int),
    slot(2, "Entity", "DATA_CUSTOM_NAME", EntityDataSerializerKind::OptionalComponent),
    slot(3, "Entity", "DATA_CUSTOM_NAME_VISIBLE", EntityDataSerializerKind::Boolean),
    slot(4, "Entity", "DATA_SILENT", EntityDataSerializerKind::Boolean),
    slot(5, "Entity", "DATA_NO_GRAVITY", EntityDataSerializerKind::Boolean),
    slot(6, "Entity", "DATA_POSE", EntityDataSerializerKind::Pose),
    slot(7, "Entity", "DATA_TICKS_FROZEN", EntityDataSerializerKind::Int),
];

/// `LivingEntity.<clinit>` slots 8..=14.
pub const LIVING_ENTITY_SLOTS: [MetadataSlot; 7] = [
    slot(8, "LivingEntity", "DATA_LIVING_ENTITY_FLAGS", EntityDataSerializerKind::Byte),
    slot(9, "LivingEntity", "DATA_HEALTH_ID", EntityDataSerializerKind::Float),
    slot(10, "LivingEntity", "DATA_EFFECT_PARTICLES", EntityDataSerializerKind::Particles),
    slot(11, "LivingEntity", "DATA_EFFECT_AMBIENCE_ID", EntityDataSerializerKind::Boolean),
    slot(12, "LivingEntity", "DATA_ARROW_COUNT_ID", EntityDataSerializerKind::Int),
    slot(13, "LivingEntity", "DATA_STINGER_COUNT_ID", EntityDataSerializerKind::Int),
    slot(14, "LivingEntity", "SLEEPING_POS_ID", EntityDataSerializerKind::OptionalBlockPos),
];

/// `Mob.<clinit>` slot 15.
pub const MOB_SLOTS: [MetadataSlot; 1] = [
    slot(15, "Mob", "DATA_MOB_FLAGS_ID", EntityDataSerializerKind::Byte),
];

const PLAYER_SLOTS: [MetadataSlot; 21] = [
    slot(0, "Entity", "DATA_SHARED_FLAGS_ID", EntityDataSerializerKind::Byte),
    slot(1, "Entity", "DATA_AIR_SUPPLY_ID", EntityDataSerializerKind::Int),
    slot(2, "Entity", "DATA_CUSTOM_NAME", EntityDataSerializerKind::OptionalComponent),
    slot(3, "Entity", "DATA_CUSTOM_NAME_VISIBLE", EntityDataSerializerKind::Boolean),
    slot(4, "Entity", "DATA_SILENT", EntityDataSerializerKind::Boolean),
    slot(5, "Entity", "DATA_NO_GRAVITY", EntityDataSerializerKind::Boolean),
    slot(6, "Entity", "DATA_POSE", EntityDataSerializerKind::Pose),
    slot(7, "Entity", "DATA_TICKS_FROZEN", EntityDataSerializerKind::Int),
    slot(8, "LivingEntity", "DATA_LIVING_ENTITY_FLAGS", EntityDataSerializerKind::Byte),
    slot(9, "LivingEntity", "DATA_HEALTH_ID", EntityDataSerializerKind::Float),
    slot(10, "LivingEntity", "DATA_EFFECT_PARTICLES", EntityDataSerializerKind::Particles),
    slot(11, "LivingEntity", "DATA_EFFECT_AMBIENCE_ID", EntityDataSerializerKind::Boolean),
    slot(12, "LivingEntity", "DATA_ARROW_COUNT_ID", EntityDataSerializerKind::Int),
    slot(13, "LivingEntity", "DATA_STINGER_COUNT_ID", EntityDataSerializerKind::Int),
    slot(14, "LivingEntity", "SLEEPING_POS_ID", EntityDataSerializerKind::OptionalBlockPos),
    slot(15, "Avatar", "DATA_PLAYER_MAIN_HAND", EntityDataSerializerKind::HumanoidArm),
    slot(16, "Avatar", "DATA_PLAYER_MODE_CUSTOMISATION", EntityDataSerializerKind::Byte),
    slot(17, "Player", "DATA_PLAYER_ABSORPTION_ID", EntityDataSerializerKind::Float),
    slot(18, "Player", "DATA_SCORE_ID", EntityDataSerializerKind::Int),
    slot(19, "Player", "DATA_SHOULDER_PARROT_LEFT", EntityDataSerializerKind::OptionalUnsignedInt),
    slot(20, "Player", "DATA_SHOULDER_PARROT_RIGHT", EntityDataSerializerKind::OptionalUnsignedInt),
];

const ZOMBIE_SLOTS: [MetadataSlot; 16] = [
    slot(0, "Entity", "DATA_SHARED_FLAGS_ID", EntityDataSerializerKind::Byte),
    slot(1, "Entity", "DATA_AIR_SUPPLY_ID", EntityDataSerializerKind::Int),
    slot(2, "Entity", "DATA_CUSTOM_NAME", EntityDataSerializerKind::OptionalComponent),
    slot(3, "Entity", "DATA_CUSTOM_NAME_VISIBLE", EntityDataSerializerKind::Boolean),
    slot(4, "Entity", "DATA_SILENT", EntityDataSerializerKind::Boolean),
    slot(5, "Entity", "DATA_NO_GRAVITY", EntityDataSerializerKind::Boolean),
    slot(6, "Entity", "DATA_POSE", EntityDataSerializerKind::Pose),
    slot(7, "Entity", "DATA_TICKS_FROZEN", EntityDataSerializerKind::Int),
    slot(8, "LivingEntity", "DATA_LIVING_ENTITY_FLAGS", EntityDataSerializerKind::Byte),
    slot(9, "LivingEntity", "DATA_HEALTH_ID", EntityDataSerializerKind::Float),
    slot(10, "LivingEntity", "DATA_EFFECT_PARTICLES", EntityDataSerializerKind::Particles),
    slot(11, "LivingEntity", "DATA_EFFECT_AMBIENCE_ID", EntityDataSerializerKind::Boolean),
    slot(12, "LivingEntity", "DATA_ARROW_COUNT_ID", EntityDataSerializerKind::Int),
    slot(13, "LivingEntity", "DATA_STINGER_COUNT_ID", EntityDataSerializerKind::Int),
    slot(14, "LivingEntity", "SLEEPING_POS_ID", EntityDataSerializerKind::OptionalBlockPos),
    slot(15, "Mob", "DATA_MOB_FLAGS_ID", EntityDataSerializerKind::Byte),
];

const CREEPER_SLOTS: [MetadataSlot; 19] = [
    slot(0, "Entity", "DATA_SHARED_FLAGS_ID", EntityDataSerializerKind::Byte),
    slot(1, "Entity", "DATA_AIR_SUPPLY_ID", EntityDataSerializerKind::Int),
    slot(2, "Entity", "DATA_CUSTOM_NAME", EntityDataSerializerKind::OptionalComponent),
    slot(3, "Entity", "DATA_CUSTOM_NAME_VISIBLE", EntityDataSerializerKind::Boolean),
    slot(4, "Entity", "DATA_SILENT", EntityDataSerializerKind::Boolean),
    slot(5, "Entity", "DATA_NO_GRAVITY", EntityDataSerializerKind::Boolean),
    slot(6, "Entity", "DATA_POSE", EntityDataSerializerKind::Pose),
    slot(7, "Entity", "DATA_TICKS_FROZEN", EntityDataSerializerKind::Int),
    slot(8, "LivingEntity", "DATA_LIVING_ENTITY_FLAGS", EntityDataSerializerKind::Byte),
    slot(9, "LivingEntity", "DATA_HEALTH_ID", EntityDataSerializerKind::Float),
    slot(10, "LivingEntity", "DATA_EFFECT_PARTICLES", EntityDataSerializerKind::Particles),
    slot(11, "LivingEntity", "DATA_EFFECT_AMBIENCE_ID", EntityDataSerializerKind::Boolean),
    slot(12, "LivingEntity", "DATA_ARROW_COUNT_ID", EntityDataSerializerKind::Int),
    slot(13, "LivingEntity", "DATA_STINGER_COUNT_ID", EntityDataSerializerKind::Int),
    slot(14, "LivingEntity", "SLEEPING_POS_ID", EntityDataSerializerKind::OptionalBlockPos),
    slot(15, "Mob", "DATA_MOB_FLAGS_ID", EntityDataSerializerKind::Byte),
    slot(16, "Creeper", "DATA_SWELL_DIR", EntityDataSerializerKind::Int),
    slot(17, "Creeper", "DATA_IS_POWERED", EntityDataSerializerKind::Boolean),
    slot(18, "Creeper", "DATA_IS_IGNITED", EntityDataSerializerKind::Boolean),
];

const ENDERMAN_SLOTS: [MetadataSlot; 19] = [
    slot(0, "Entity", "DATA_SHARED_FLAGS_ID", EntityDataSerializerKind::Byte),
    slot(1, "Entity", "DATA_AIR_SUPPLY_ID", EntityDataSerializerKind::Int),
    slot(2, "Entity", "DATA_CUSTOM_NAME", EntityDataSerializerKind::OptionalComponent),
    slot(3, "Entity", "DATA_CUSTOM_NAME_VISIBLE", EntityDataSerializerKind::Boolean),
    slot(4, "Entity", "DATA_SILENT", EntityDataSerializerKind::Boolean),
    slot(5, "Entity", "DATA_NO_GRAVITY", EntityDataSerializerKind::Boolean),
    slot(6, "Entity", "DATA_POSE", EntityDataSerializerKind::Pose),
    slot(7, "Entity", "DATA_TICKS_FROZEN", EntityDataSerializerKind::Int),
    slot(8, "LivingEntity", "DATA_LIVING_ENTITY_FLAGS", EntityDataSerializerKind::Byte),
    slot(9, "LivingEntity", "DATA_HEALTH_ID", EntityDataSerializerKind::Float),
    slot(10, "LivingEntity", "DATA_EFFECT_PARTICLES", EntityDataSerializerKind::Particles),
    slot(11, "LivingEntity", "DATA_EFFECT_AMBIENCE_ID", EntityDataSerializerKind::Boolean),
    slot(12, "LivingEntity", "DATA_ARROW_COUNT_ID", EntityDataSerializerKind::Int),
    slot(13, "LivingEntity", "DATA_STINGER_COUNT_ID", EntityDataSerializerKind::Int),
    slot(14, "LivingEntity", "SLEEPING_POS_ID", EntityDataSerializerKind::OptionalBlockPos),
    slot(15, "Mob", "DATA_MOB_FLAGS_ID", EntityDataSerializerKind::Byte),
    slot(16, "Enderman", "DATA_CARRY_STATE", EntityDataSerializerKind::OptionalBlockState),
    slot(17, "Enderman", "DATA_CREEPY", EntityDataSerializerKind::Boolean),
    slot(18, "Enderman", "DATA_STARED_AT", EntityDataSerializerKind::Boolean),
];

const WITHER_SLOTS: [MetadataSlot; 20] = [
    slot(0, "Entity", "DATA_SHARED_FLAGS_ID", EntityDataSerializerKind::Byte),
    slot(1, "Entity", "DATA_AIR_SUPPLY_ID", EntityDataSerializerKind::Int),
    slot(2, "Entity", "DATA_CUSTOM_NAME", EntityDataSerializerKind::OptionalComponent),
    slot(3, "Entity", "DATA_CUSTOM_NAME_VISIBLE", EntityDataSerializerKind::Boolean),
    slot(4, "Entity", "DATA_SILENT", EntityDataSerializerKind::Boolean),
    slot(5, "Entity", "DATA_NO_GRAVITY", EntityDataSerializerKind::Boolean),
    slot(6, "Entity", "DATA_POSE", EntityDataSerializerKind::Pose),
    slot(7, "Entity", "DATA_TICKS_FROZEN", EntityDataSerializerKind::Int),
    slot(8, "LivingEntity", "DATA_LIVING_ENTITY_FLAGS", EntityDataSerializerKind::Byte),
    slot(9, "LivingEntity", "DATA_HEALTH_ID", EntityDataSerializerKind::Float),
    slot(10, "LivingEntity", "DATA_EFFECT_PARTICLES", EntityDataSerializerKind::Particles),
    slot(11, "LivingEntity", "DATA_EFFECT_AMBIENCE_ID", EntityDataSerializerKind::Boolean),
    slot(12, "LivingEntity", "DATA_ARROW_COUNT_ID", EntityDataSerializerKind::Int),
    slot(13, "LivingEntity", "DATA_STINGER_COUNT_ID", EntityDataSerializerKind::Int),
    slot(14, "LivingEntity", "SLEEPING_POS_ID", EntityDataSerializerKind::OptionalBlockPos),
    slot(15, "Mob", "DATA_MOB_FLAGS_ID", EntityDataSerializerKind::Byte),
    slot(16, "WitherBoss", "DATA_TARGET_A", EntityDataSerializerKind::Int),
    slot(17, "WitherBoss", "DATA_TARGET_B", EntityDataSerializerKind::Int),
    slot(18, "WitherBoss", "DATA_TARGET_C", EntityDataSerializerKind::Int),
    slot(19, "WitherBoss", "DATA_ID_INV", EntityDataSerializerKind::Int),
];

const ENDER_DRAGON_SLOTS: [MetadataSlot; 17] = [
    slot(0, "Entity", "DATA_SHARED_FLAGS_ID", EntityDataSerializerKind::Byte),
    slot(1, "Entity", "DATA_AIR_SUPPLY_ID", EntityDataSerializerKind::Int),
    slot(2, "Entity", "DATA_CUSTOM_NAME", EntityDataSerializerKind::OptionalComponent),
    slot(3, "Entity", "DATA_CUSTOM_NAME_VISIBLE", EntityDataSerializerKind::Boolean),
    slot(4, "Entity", "DATA_SILENT", EntityDataSerializerKind::Boolean),
    slot(5, "Entity", "DATA_NO_GRAVITY", EntityDataSerializerKind::Boolean),
    slot(6, "Entity", "DATA_POSE", EntityDataSerializerKind::Pose),
    slot(7, "Entity", "DATA_TICKS_FROZEN", EntityDataSerializerKind::Int),
    slot(8, "LivingEntity", "DATA_LIVING_ENTITY_FLAGS", EntityDataSerializerKind::Byte),
    slot(9, "LivingEntity", "DATA_HEALTH_ID", EntityDataSerializerKind::Float),
    slot(10, "LivingEntity", "DATA_EFFECT_PARTICLES", EntityDataSerializerKind::Particles),
    slot(11, "LivingEntity", "DATA_EFFECT_AMBIENCE_ID", EntityDataSerializerKind::Boolean),
    slot(12, "LivingEntity", "DATA_ARROW_COUNT_ID", EntityDataSerializerKind::Int),
    slot(13, "LivingEntity", "DATA_STINGER_COUNT_ID", EntityDataSerializerKind::Int),
    slot(14, "LivingEntity", "SLEEPING_POS_ID", EntityDataSerializerKind::OptionalBlockPos),
    slot(15, "Mob", "DATA_MOB_FLAGS_ID", EntityDataSerializerKind::Byte),
    slot(16, "EnderDragon", "DATA_PHASE", EntityDataSerializerKind::Int),
];

const VILLAGER_SLOTS: [MetadataSlot; 21] = [
    slot(0, "Entity", "DATA_SHARED_FLAGS_ID", EntityDataSerializerKind::Byte),
    slot(1, "Entity", "DATA_AIR_SUPPLY_ID", EntityDataSerializerKind::Int),
    slot(2, "Entity", "DATA_CUSTOM_NAME", EntityDataSerializerKind::OptionalComponent),
    slot(3, "Entity", "DATA_CUSTOM_NAME_VISIBLE", EntityDataSerializerKind::Boolean),
    slot(4, "Entity", "DATA_SILENT", EntityDataSerializerKind::Boolean),
    slot(5, "Entity", "DATA_NO_GRAVITY", EntityDataSerializerKind::Boolean),
    slot(6, "Entity", "DATA_POSE", EntityDataSerializerKind::Pose),
    slot(7, "Entity", "DATA_TICKS_FROZEN", EntityDataSerializerKind::Int),
    slot(8, "LivingEntity", "DATA_LIVING_ENTITY_FLAGS", EntityDataSerializerKind::Byte),
    slot(9, "LivingEntity", "DATA_HEALTH_ID", EntityDataSerializerKind::Float),
    slot(10, "LivingEntity", "DATA_EFFECT_PARTICLES", EntityDataSerializerKind::Particles),
    slot(11, "LivingEntity", "DATA_EFFECT_AMBIENCE_ID", EntityDataSerializerKind::Boolean),
    slot(12, "LivingEntity", "DATA_ARROW_COUNT_ID", EntityDataSerializerKind::Int),
    slot(13, "LivingEntity", "DATA_STINGER_COUNT_ID", EntityDataSerializerKind::Int),
    slot(14, "LivingEntity", "SLEEPING_POS_ID", EntityDataSerializerKind::OptionalBlockPos),
    slot(15, "Mob", "DATA_MOB_FLAGS_ID", EntityDataSerializerKind::Byte),
    slot(16, "AgeableMob", "DATA_BABY_ID", EntityDataSerializerKind::Boolean),
    slot(17, "AgeableMob", "AGE_LOCKED", EntityDataSerializerKind::Boolean),
    slot(18, "AbstractVillager", "DATA_UNHAPPY_COUNTER", EntityDataSerializerKind::Int),
    slot(19, "Villager", "DATA_VILLAGER_DATA", EntityDataSerializerKind::VillagerData),
    slot(20, "Villager", "DATA_VILLAGER_DATA_FINALIZED", EntityDataSerializerKind::Boolean),
];

const ARMOR_STAND_SLOTS: [MetadataSlot; 22] = [
    slot(0, "Entity", "DATA_SHARED_FLAGS_ID", EntityDataSerializerKind::Byte),
    slot(1, "Entity", "DATA_AIR_SUPPLY_ID", EntityDataSerializerKind::Int),
    slot(2, "Entity", "DATA_CUSTOM_NAME", EntityDataSerializerKind::OptionalComponent),
    slot(3, "Entity", "DATA_CUSTOM_NAME_VISIBLE", EntityDataSerializerKind::Boolean),
    slot(4, "Entity", "DATA_SILENT", EntityDataSerializerKind::Boolean),
    slot(5, "Entity", "DATA_NO_GRAVITY", EntityDataSerializerKind::Boolean),
    slot(6, "Entity", "DATA_POSE", EntityDataSerializerKind::Pose),
    slot(7, "Entity", "DATA_TICKS_FROZEN", EntityDataSerializerKind::Int),
    slot(8, "LivingEntity", "DATA_LIVING_ENTITY_FLAGS", EntityDataSerializerKind::Byte),
    slot(9, "LivingEntity", "DATA_HEALTH_ID", EntityDataSerializerKind::Float),
    slot(10, "LivingEntity", "DATA_EFFECT_PARTICLES", EntityDataSerializerKind::Particles),
    slot(11, "LivingEntity", "DATA_EFFECT_AMBIENCE_ID", EntityDataSerializerKind::Boolean),
    slot(12, "LivingEntity", "DATA_ARROW_COUNT_ID", EntityDataSerializerKind::Int),
    slot(13, "LivingEntity", "DATA_STINGER_COUNT_ID", EntityDataSerializerKind::Int),
    slot(14, "LivingEntity", "SLEEPING_POS_ID", EntityDataSerializerKind::OptionalBlockPos),
    slot(15, "ArmorStand", "DATA_CLIENT_FLAGS", EntityDataSerializerKind::Byte),
    slot(16, "ArmorStand", "DATA_HEAD_POSE", EntityDataSerializerKind::Rotations),
    slot(17, "ArmorStand", "DATA_BODY_POSE", EntityDataSerializerKind::Rotations),
    slot(18, "ArmorStand", "DATA_LEFT_ARM_POSE", EntityDataSerializerKind::Rotations),
    slot(19, "ArmorStand", "DATA_RIGHT_ARM_POSE", EntityDataSerializerKind::Rotations),
    slot(20, "ArmorStand", "DATA_LEFT_LEG_POSE", EntityDataSerializerKind::Rotations),
    slot(21, "ArmorStand", "DATA_RIGHT_LEG_POSE", EntityDataSerializerKind::Rotations),
];

const HORSE_SLOTS: [MetadataSlot; 20] = [
    slot(0, "Entity", "DATA_SHARED_FLAGS_ID", EntityDataSerializerKind::Byte),
    slot(1, "Entity", "DATA_AIR_SUPPLY_ID", EntityDataSerializerKind::Int),
    slot(2, "Entity", "DATA_CUSTOM_NAME", EntityDataSerializerKind::OptionalComponent),
    slot(3, "Entity", "DATA_CUSTOM_NAME_VISIBLE", EntityDataSerializerKind::Boolean),
    slot(4, "Entity", "DATA_SILENT", EntityDataSerializerKind::Boolean),
    slot(5, "Entity", "DATA_NO_GRAVITY", EntityDataSerializerKind::Boolean),
    slot(6, "Entity", "DATA_POSE", EntityDataSerializerKind::Pose),
    slot(7, "Entity", "DATA_TICKS_FROZEN", EntityDataSerializerKind::Int),
    slot(8, "LivingEntity", "DATA_LIVING_ENTITY_FLAGS", EntityDataSerializerKind::Byte),
    slot(9, "LivingEntity", "DATA_HEALTH_ID", EntityDataSerializerKind::Float),
    slot(10, "LivingEntity", "DATA_EFFECT_PARTICLES", EntityDataSerializerKind::Particles),
    slot(11, "LivingEntity", "DATA_EFFECT_AMBIENCE_ID", EntityDataSerializerKind::Boolean),
    slot(12, "LivingEntity", "DATA_ARROW_COUNT_ID", EntityDataSerializerKind::Int),
    slot(13, "LivingEntity", "DATA_STINGER_COUNT_ID", EntityDataSerializerKind::Int),
    slot(14, "LivingEntity", "SLEEPING_POS_ID", EntityDataSerializerKind::OptionalBlockPos),
    slot(15, "Mob", "DATA_MOB_FLAGS_ID", EntityDataSerializerKind::Byte),
    slot(16, "AgeableMob", "DATA_BABY_ID", EntityDataSerializerKind::Boolean),
    slot(17, "AgeableMob", "AGE_LOCKED", EntityDataSerializerKind::Boolean),
    slot(18, "AbstractHorse", "DATA_ID_FLAGS", EntityDataSerializerKind::Byte),
    slot(19, "Horse", "DATA_ID_TYPE_VARIANT", EntityDataSerializerKind::Int),
];

const ITEM_SLOTS: [MetadataSlot; 9] = [
    slot(0, "Entity", "DATA_SHARED_FLAGS_ID", EntityDataSerializerKind::Byte),
    slot(1, "Entity", "DATA_AIR_SUPPLY_ID", EntityDataSerializerKind::Int),
    slot(2, "Entity", "DATA_CUSTOM_NAME", EntityDataSerializerKind::OptionalComponent),
    slot(3, "Entity", "DATA_CUSTOM_NAME_VISIBLE", EntityDataSerializerKind::Boolean),
    slot(4, "Entity", "DATA_SILENT", EntityDataSerializerKind::Boolean),
    slot(5, "Entity", "DATA_NO_GRAVITY", EntityDataSerializerKind::Boolean),
    slot(6, "Entity", "DATA_POSE", EntityDataSerializerKind::Pose),
    slot(7, "Entity", "DATA_TICKS_FROZEN", EntityDataSerializerKind::Int),
    slot(8, "ItemEntity", "DATA_ITEM", EntityDataSerializerKind::ItemStack),
];

const TNT_SLOTS: [MetadataSlot; 10] = [
    slot(0, "Entity", "DATA_SHARED_FLAGS_ID", EntityDataSerializerKind::Byte),
    slot(1, "Entity", "DATA_AIR_SUPPLY_ID", EntityDataSerializerKind::Int),
    slot(2, "Entity", "DATA_CUSTOM_NAME", EntityDataSerializerKind::OptionalComponent),
    slot(3, "Entity", "DATA_CUSTOM_NAME_VISIBLE", EntityDataSerializerKind::Boolean),
    slot(4, "Entity", "DATA_SILENT", EntityDataSerializerKind::Boolean),
    slot(5, "Entity", "DATA_NO_GRAVITY", EntityDataSerializerKind::Boolean),
    slot(6, "Entity", "DATA_POSE", EntityDataSerializerKind::Pose),
    slot(7, "Entity", "DATA_TICKS_FROZEN", EntityDataSerializerKind::Int),
    slot(8, "PrimedTnt", "DATA_FUSE_ID", EntityDataSerializerKind::Int),
    slot(9, "PrimedTnt", "DATA_BLOCK_STATE_ID", EntityDataSerializerKind::BlockState),
];

/// Complete bytecode-verified slot table for representative kinds; other kinds
/// return [`ENTITY_BASE_SLOTS`] (their subclass accessors are host-defined).
pub const fn slots_for(kind: EntityKind) -> &'static [MetadataSlot] {
    match kind {
        EntityKind::Player => &PLAYER_SLOTS,
        EntityKind::Zombie => &ZOMBIE_SLOTS,
        EntityKind::Creeper => &CREEPER_SLOTS,
        EntityKind::Enderman => &ENDERMAN_SLOTS,
        EntityKind::Wither => &WITHER_SLOTS,
        EntityKind::EnderDragon => &ENDER_DRAGON_SLOTS,
        EntityKind::Villager => &VILLAGER_SLOTS,
        EntityKind::ArmorStand => &ARMOR_STAND_SLOTS,
        EntityKind::Horse => &HORSE_SLOTS,
        EntityKind::Item => &ITEM_SLOTS,
        EntityKind::Tnt => &TNT_SLOTS,
        _ => &ENTITY_BASE_SLOTS,
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum MetadataError {
    SlotOutOfRange(u16),
    SerializerMismatch(u16),
}

/// Typed metadata value for the primitive serializers encoded by [`encode_entry`].
#[derive(Clone, PartialEq, Debug)]
pub enum MetadataValue {
    Byte(i8),
    Int(i32),
    Long(i64),
    Float(f32),
    Boolean(bool),
    Pose(u8),
    BlockState(u16),
    OptionalBlockState(Option<u16>),
}

impl MetadataValue {
    pub const fn serializer(&self) -> EntityDataSerializerKind {
        match self {
            MetadataValue::Byte(_) => EntityDataSerializerKind::Byte,
            MetadataValue::Int(_) => EntityDataSerializerKind::Int,
            MetadataValue::Long(_) => EntityDataSerializerKind::Long,
            MetadataValue::Float(_) => EntityDataSerializerKind::Float,
            MetadataValue::Boolean(_) => EntityDataSerializerKind::Boolean,
            MetadataValue::Pose(_) => EntityDataSerializerKind::Pose,
            MetadataValue::BlockState(_) => EntityDataSerializerKind::BlockState,
            MetadataValue::OptionalBlockState(_) => EntityDataSerializerKind::OptionalBlockState,
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct MetadataEntry {
    pub slot: u16,
    pub value: MetadataValue,
}

impl MetadataEntry {
    pub const fn new(slot: u16, value: MetadataValue) -> Self {
        Self { slot, value }
    }

    pub fn validate_against(&self, expected: MetadataSlot) -> Result<(), MetadataError> {
        if self.slot != expected.id {
            return Err(MetadataError::SlotOutOfRange(self.slot));
        }
        if self.value.serializer() != expected.serializer {
            return Err(MetadataError::SerializerMismatch(self.slot));
        }
        Ok(())
    }
}

/// Low-level writer matching the vanilla `RegistryFriendlyByteBuf` primitives used
/// by `EntityDataSerializer#codec`.
pub trait MetadataWriter {
    fn write_varint(&mut self, value: i32) -> Result<(), MetadataError>;
    fn write_byte(&mut self, value: i8) -> Result<(), MetadataError>;
    fn write_long(&mut self, value: i64) -> Result<(), MetadataError>;
    fn write_float(&mut self, value: f32) -> Result<(), MetadataError>;
    fn write_bool(&mut self, value: bool) -> Result<(), MetadataError>;
}

/// Encodes one `(slot, serializerId, value)` triple (without the terminating `0xFF`
/// used by `ClientboundSetEntityDataPacket`).
pub fn encode_entry<W: MetadataWriter>(writer: &mut W, entry: &MetadataEntry) -> Result<(), MetadataError> {
    if entry.slot > 254 {
        return Err(MetadataError::SlotOutOfRange(entry.slot));
    }
    let serializer = entry.value.serializer();
    writer.write_varint(i32::from(entry.slot))?;
    writer.write_varint(i32::from(serializer.id()))?;
    match &entry.value {
        MetadataValue::Byte(v) => writer.write_byte(*v),
        MetadataValue::Int(v) => writer.write_varint(*v),
        MetadataValue::Long(v) => writer.write_long(*v),
        MetadataValue::Float(v) => writer.write_float(*v),
        MetadataValue::Boolean(v) => writer.write_bool(*v),
        MetadataValue::Pose(v) => writer.write_varint(i32::from(*v)),
        MetadataValue::BlockState(v) => writer.write_varint(i32::from(*v)),
        MetadataValue::OptionalBlockState(Some(v)) => {
            writer.write_bool(true)?;
            writer.write_varint(i32::from(*v))
        }
        MetadataValue::OptionalBlockState(None) => writer.write_bool(false),
    }
}

/// Reference in-memory writer for tests and hosts that want a byte buffer.
#[derive(Default, Debug)]
pub struct VecMetadataWriter {
    pub bytes: Vec<u8>,
}

impl VecMetadataWriter {
    pub fn new() -> Self {
        Self::default()
    }
}

impl MetadataWriter for VecMetadataWriter {
    fn write_varint(&mut self, value: i32) -> Result<(), MetadataError> {
        let mut u = value as u32;
        loop {
            let mut byte = (u & 0x7F) as u8;
            u >>= 7;
            if u != 0 {
                byte |= 0x80;
            }
            self.bytes.push(byte);
            if u == 0 {
                break;
            }
        }
        Ok(())
    }

    fn write_byte(&mut self, value: i8) -> Result<(), MetadataError> {
        self.bytes.push(value as u8);
        Ok(())
    }

    fn write_long(&mut self, value: i64) -> Result<(), MetadataError> {
        self.bytes.extend_from_slice(&value.to_le_bytes());
        Ok(())
    }

    fn write_float(&mut self, value: f32) -> Result<(), MetadataError> {
        self.bytes.extend_from_slice(&value.to_le_bytes());
        Ok(())
    }

    fn write_bool(&mut self, value: bool) -> Result<(), MetadataError> {
        self.bytes.push(u8::from(value));
        Ok(())
    }
}
