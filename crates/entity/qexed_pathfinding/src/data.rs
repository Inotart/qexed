//! Hand-written module wiring generated 26.4.1 tables to typed queries.

use qexed_entity::{EntityKind, EntityTypeFacts, generated::attributes::AttributeKind};

use crate::generated::tables::{
    MOB_GOALS, MOB_PROFILES, PATH_TYPE_MALUS, PATH_TYPE_NAMES, MobGoalRow, MobProfile,
};
use crate::types::{NavigationKind, PathType};

/// Static metadata of one 26.4.1 attribute (`Attributes.<clinit>`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct AttributeMeta {
    pub name: &'static str,
    pub default: f64,
    pub min: f64,
    pub max: f64,
    pub syncable: bool,
}

/// Looks up an attribute by its vanilla registry name.
pub fn attribute_meta(name: &str) -> Option<AttributeMeta> {
    crate::generated::tables::ATTRIBUTE_DEFAULTS
        .iter()
        .find(|(n, _, _, _, _)| *n == name)
        .map(|&(name, default, min, max, syncable)| AttributeMeta {
            name,
            default,
            min,
            max,
            syncable,
        })
}

/// Malus of a `PathType` from the exact 26.4.1 enum declaration.
pub const fn path_type_malus(kind: PathType) -> f32 {
    PATH_TYPE_MALUS[kind as usize]
}

/// Vanilla enum name of a `PathType`.
pub const fn path_type_name(kind: PathType) -> &'static str {
    PATH_TYPE_NAMES[kind as usize]
}

/// Generated 26.4.1 mob profile (navigation kind + embedded attribute defaults).
pub fn mob_profile(entity: EntityKind) -> Option<&'static MobProfile> {
    let name = entity.name();
    MOB_PROFILES.iter().find(|p| p.name == name)
}

/// Navigation class for an entity kind; falls back to ground for non-listed mobs.
pub fn navigation_for(entity: EntityKind) -> NavigationKind {
    mob_profile(entity).map_or(NavigationKind::Ground, |p| p.navigation)
}

/// Statically decoded `registerGoals` rows for an entity kind.
pub fn mob_goals(entity: EntityKind) -> &'static [MobGoalRow] {
    let Some(p) = mob_profile(entity) else {
        return &[];
    };
    &MOB_GOALS[p.goal_start as usize..p.goal_end as usize]
}

/// Effective `MovementSpeed` from `qexed_entity::EntityTypeFacts` (with modifiers
/// from `AttributeMap` already applied). Returns `None` for non-living entities.
pub fn movement_speed(facts: EntityTypeFacts) -> Option<f64> {
    facts.attribute(AttributeKind::MovementSpeed)
}

/// Effective `StepHeight` (`maxUpStep` in 26.4.1) or vanilla default `0.6`.
pub fn step_height(facts: EntityTypeFacts) -> f64 {
    facts.attribute(AttributeKind::StepHeight).unwrap_or(0.6)
}

/// Effective `JumpStrength` or vanilla default `0.42`.
pub fn jump_strength(facts: EntityTypeFacts) -> f64 {
    facts.attribute(AttributeKind::JumpStrength).unwrap_or(0.42)
}

/// Effective `FollowRange` or vanilla default `16.0`.
pub fn follow_range(facts: EntityTypeFacts) -> f64 {
    facts.attribute(AttributeKind::FollowRange).unwrap_or(16.0)
}
