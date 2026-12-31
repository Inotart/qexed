//! Skeleton AI goal tables; hosts replace with concrete goal implementations.

use crate::behavior::{AiGoal, AiGoalKind};
use crate::generated::ai::{AI_FLAG_FLYING, AI_FLAG_HOSTILE, AI_FLAG_NON_LIVING, AI_FLAG_PROJECTILE};
use crate::generated::registry::EntityKind;

pub const EMPTY_GOALS: &[AiGoal] = &[];

const HOSTILE_GOALS: &[AiGoal] = &[
    AiGoal::new(0, AiGoalKind::Float, 1),
    AiGoal::new(2, AiGoalKind::MeleeAttack, 20),
    AiGoal::new(4, AiGoalKind::LookAtPlayer, 10),
    AiGoal::new(6, AiGoalKind::RandomStroll, 120),
];

const FLYING_GOALS: &[AiGoal] = &[
    AiGoal::new(0, AiGoalKind::Float, 1),
    AiGoal::new(5, AiGoalKind::RandomStroll, 60),
];

const PASSIVE_GOALS: &[AiGoal] = &[
    AiGoal::new(0, AiGoalKind::Float, 1),
    AiGoal::new(1, AiGoalKind::Panic, 1),
    AiGoal::new(5, AiGoalKind::RandomStroll, 120),
];

/// Data-driven default goal skeleton selected from generated AI flags.
pub const fn default_ai_goals(kind: EntityKind) -> &'static [AiGoal] {
    let flags = kind.ai_flags();
    if (flags & AI_FLAG_PROJECTILE) != 0 || (flags & AI_FLAG_NON_LIVING) != 0 {
        EMPTY_GOALS
    } else if (flags & AI_FLAG_HOSTILE) != 0 {
        HOSTILE_GOALS
    } else if (flags & AI_FLAG_FLYING) != 0 {
        FLYING_GOALS
    } else {
        PASSIVE_GOALS
    }
}
