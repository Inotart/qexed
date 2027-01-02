//! Standalone, strongly typed entity layer for Minecraft 26.4.1 (protocol 779).
//!
//! - [`generated`] is 100% produced by `tools/gen_entities.py --apply` (DO NOT EDIT).
//! - [`attribute`], [`damage`], [`facts`], [`metadata`], [`runtime`] and [`behavior`]
//!   are hand-written and never touched by the generator.
//! - No business crate is linked or referenced; this is a static facts + pure
//!   evaluation + runtime-contract layer, **not** an AI/physics simulator.

pub mod attribute;
pub mod behavior;
pub mod damage;
pub mod facts;
pub mod generated;
pub mod metadata;
pub mod runtime;

pub use attribute::{
    AttributeInstance, AttributeMap, AttributeModifier, AttributeModifierScope, AttributeOperation,
};
pub use behavior::{
    AiGoal, AiGoalKind, AiProfile, DamageResult, DefaultEntityBehavior, EntityBehavior,
    EntityDamageContext, EntityDeathContext, EntityFamily, EntityTickContext, default_ai_goals,
    default_attributes, family_default_attributes, family_of, profile_for,
};
pub use damage::{
    COMBAT_ARMOR_DIVISOR, COMBAT_ARMOR_PROTECTION_DIVIDER, COMBAT_BASE_ARMOR_TOUGHNESS,
    COMBAT_MAX_ARMOR, COMBAT_MIN_ARMOR_RATIO, DamageCalculation, DamageCalculationInput,
    DamageInstance, DamageModifier, DamageResolver, DamageSource, RESISTANCE_BASE,
    RESISTANCE_PER_LEVEL, compute_damage, damage_after_armor_absorb, damage_after_magic_absorb,
    resistance_factor,
};
pub use facts::{BLOCK_STATE_CARRIERS, EntityDimensions, EntityTypeFacts, EquipmentSlot};
pub use generated::ai::*;
pub use generated::attributes::*;
pub use generated::damage::*;
pub use generated::registry::*;
pub use metadata::{
    ENTITY_BASE_SLOTS, EntityDataSerializerKind, LIVING_ENTITY_SLOTS, MOB_SLOTS, MetadataEntry,
    MetadataError, MetadataSlot, MetadataValue, MetadataWriter, VecMetadataWriter, encode_entry,
    slots_for,
};
pub use runtime::{
    EntityRuntimeError, EntityRuntime, MoveMode, SimpleEntityRuntime, SpawnReason, SpawnRequest,
    Vec3,
};
