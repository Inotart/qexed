//! Hand-written family defaults and exact `DefaultAttributes` wiring.
//!
//! Exact per-kind base values come from the generated table (never overwritten
//! by hand-written code); the family layer is the place for gameplay overrides.

use crate::attribute::{AttributeInstance, AttributeMap};
use crate::generated::attributes::{AttributeKind, default_attribute_values};
use crate::generated::registry::EntityKind;
use crate::generated::ai::{
    AI_FLAG_AQUATIC, AI_FLAG_ARTHROPOD, AI_FLAG_BOSS, AI_FLAG_BOAT, AI_FLAG_DISPLAY,
    AI_FLAG_EXPERIENCE_ORB, AI_FLAG_FLYING, AI_FLAG_HOSTILE, AI_FLAG_ILLAGER, AI_FLAG_ITEM,
    AI_FLAG_MINECART, AI_FLAG_MOUNT, AI_FLAG_PLAYER, AI_FLAG_PROJECTILE, AI_FLAG_RAIDER,
    AI_FLAG_UNDEAD,
};

/// Broad hand-written entity families used for behavior dispatch.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum EntityFamily {
    Player,
    Undead,
    Arthropod,
    Illager,
    Raider,
    Boss,
    Hostile,
    Passive,
    Aquatic,
    Flying,
    Projectile,
    Minecart,
    Boat,
    Item,
    ExperienceOrb,
    Display,
    Mount,
    NonLiving,
    Other,
}

/// Classifies a kind into one coarse family from generated flags.
pub fn family_of(kind: EntityKind) -> EntityFamily {
    let flags = kind.ai_flags();
    let has = |f: u32| (flags & f) != 0;
    if has(AI_FLAG_ITEM) {
        EntityFamily::Item
    } else if has(AI_FLAG_EXPERIENCE_ORB) {
        EntityFamily::ExperienceOrb
    } else if has(AI_FLAG_DISPLAY) {
        EntityFamily::Display
    } else if has(AI_FLAG_PROJECTILE) {
        EntityFamily::Projectile
    } else if has(AI_FLAG_MINECART) {
        EntityFamily::Minecart
    } else if has(AI_FLAG_BOAT) {
        EntityFamily::Boat
    } else if has(AI_FLAG_PLAYER) {
        EntityFamily::Player
    } else if has(AI_FLAG_BOSS) {
        EntityFamily::Boss
    } else if has(AI_FLAG_ILLAGER) || has(AI_FLAG_RAIDER) {
        EntityFamily::Illager
    } else if has(AI_FLAG_UNDEAD) {
        EntityFamily::Undead
    } else if has(AI_FLAG_ARTHROPOD) {
        EntityFamily::Arthropod
    } else if has(AI_FLAG_AQUATIC) {
        EntityFamily::Aquatic
    } else if has(AI_FLAG_FLYING) {
        EntityFamily::Flying
    } else if has(AI_FLAG_HOSTILE) {
        EntityFamily::Hostile
    } else if has(AI_FLAG_MOUNT) {
        EntityFamily::Mount
    } else if kind.meta().has_attributes {
        EntityFamily::Passive
    } else {
        EntityFamily::NonLiving
    }
}

/// Baseline attributes for a family (generated per-kind values are overlaid by
/// [`default_attributes`]). Non-living entities intentionally have no attributes.
pub fn family_default_attributes(family: EntityFamily) -> AttributeMap {
    let mut map = AttributeMap::new();
    if matches!(family, EntityFamily::NonLiving) {
        return map;
    }
    for kind in [
        AttributeKind::MaxHealth,
        AttributeKind::KnockbackResistance,
        AttributeKind::MovementSpeed,
        AttributeKind::Armor,
        AttributeKind::ArmorToughness,
        AttributeKind::MaxAbsorption,
        AttributeKind::StepHeight,
        AttributeKind::Scale,
        AttributeKind::Gravity,
        AttributeKind::SafeFallDistance,
        AttributeKind::FallDamageMultiplier,
        AttributeKind::JumpStrength,
        AttributeKind::EntityInteractionRange,
        AttributeKind::OxygenBonus,
        AttributeKind::BurningTime,
        AttributeKind::ExplosionKnockbackResistance,
        AttributeKind::WaterMovementEfficiency,
        AttributeKind::MovementEfficiency,
        AttributeKind::AttackKnockback,
        AttributeKind::CameraDistance,
        AttributeKind::WaypointTransmitRange,
        AttributeKind::Bounciness,
        AttributeKind::AirDragModifier,
        AttributeKind::FrictionModifier,
        AttributeKind::NameTagDistance,
        AttributeKind::BelowNameDistance,
        AttributeKind::FollowRange,
    ] {
        map.insert(AttributeInstance::new(kind));
    }
    map
}

/// Builds the default attribute map for `kind`.
///
/// Living entities overlay the exact generated 26.4.1 `DefaultAttributes` values
/// onto the family baseline; non-living entities return an empty map.
pub fn default_attributes(kind: EntityKind) -> AttributeMap {
    if !kind.meta().has_attributes {
        return AttributeMap::new();
    }
    let mut map = family_default_attributes(family_of(kind));
    for &(attribute, value) in default_attribute_values(kind) {
        map.insert(AttributeInstance::with_base(attribute, value));
    }
    map
}
