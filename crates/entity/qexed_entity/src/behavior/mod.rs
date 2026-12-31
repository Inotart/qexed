//! Hand-written behavior extension point.
//!
//! The generator never writes this directory; hosts can replace or extend these
//! skeletons without touching `src/generated/`.

pub mod classification;
pub mod defaults;
pub mod goals;

pub use classification::{AiProfile, profile_for};
pub use defaults::{EntityFamily, default_attributes, family_default_attributes, family_of};
pub use goals::{EMPTY_GOALS, default_ai_goals};

use crate::damage::DamageInstance;
use crate::generated::registry::EntityKind;

/// Minimal mutable context for a server tick callback.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntityTickContext {
    pub tick: u64,
    pub on_ground: bool,
    pub health: f32,
}

/// Minimal context for damage callbacks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntityDamageContext {
    pub attack_cooldown: u32,
    pub invulnerable: bool,
}

/// Minimal context for death callbacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntityDeathContext {
    pub killer: Option<EntityKind>,
}

/// Result a behavior returns from [`EntityBehavior::on_damage`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DamageResult {
    Continue,
    Cancel,
    ModifyAmount(f32),
}

/// Skeleton trait for per-entity behavior; generated data stays immutable behind it.
pub trait EntityBehavior {
    fn kind(&self) -> EntityKind;

    fn tick(&mut self, _ctx: &mut EntityTickContext) {}

    fn on_damage(&mut self, _ctx: &mut EntityDamageContext, _event: &mut DamageInstance) -> DamageResult {
        DamageResult::Continue
    }

    fn on_death(&mut self, _ctx: &mut EntityDeathContext) {}

    fn ai_goals(&self) -> &'static [AiGoal] {
        &[]
    }
}

/// A single AI goal skeleton (priority, kind, tick interval).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AiGoal {
    pub priority: u8,
    pub kind: AiGoalKind,
    pub interval_ticks: u32,
}

impl AiGoal {
    pub const fn new(priority: u8, kind: AiGoalKind, interval_ticks: u32) -> Self {
        Self { priority, kind, interval_ticks }
    }
}

/// Skeleton AI goal kinds; hosts map these to concrete goal implementations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AiGoalKind {
    Float,
    Panic,
    MeleeAttack,
    RangedAttack,
    AvoidEntity,
    LookAtPlayer,
    RandomStroll,
    WaterAvoidingRandomStroll,
    FollowParent,
    Tempt,
    Breed,
    FollowOwner,
    NearestAttackableTarget,
    Custom(&'static str),
}

/// Default no-op behavior implementation proving the extension point compiles.
#[derive(Clone, Copy, Debug)]
pub struct DefaultEntityBehavior {
    pub kind: EntityKind,
}

impl DefaultEntityBehavior {
    pub const fn new(kind: EntityKind) -> Self {
        Self { kind }
    }
}

impl EntityBehavior for DefaultEntityBehavior {
    fn kind(&self) -> EntityKind {
        self.kind
    }

    fn ai_goals(&self) -> &'static [AiGoal] {
        default_ai_goals(self.kind)
    }
}
