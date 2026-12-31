//! Standalone, strongly typed entity layer for Minecraft 26.4.1 (protocol 779).
//!
//! - [`generated`] is 100% produced by `tools/gen_entities.py --apply` (DO NOT EDIT).
//! - [`attribute`], [`damage`] and [`behavior`] are hand-written and never touched by the generator.
//! - No business crate is linked or referenced.

pub mod attribute;
pub mod behavior;
pub mod damage;
pub mod generated;

pub use attribute::{AttributeInstance, AttributeMap, AttributeModifier, AttributeOperation};
pub use behavior::{
    AiGoal, AiGoalKind, AiProfile, DamageResult, DefaultEntityBehavior, EntityBehavior,
    EntityDamageContext, EntityDeathContext, EntityFamily, EntityTickContext, default_ai_goals,
    default_attributes, family_default_attributes, family_of, profile_for,
};
pub use damage::{DamageInstance, DamageModifier, DamageResolver};
pub use generated::ai::*;
pub use generated::attributes::*;
pub use generated::damage::*;
pub use generated::registry::*;
