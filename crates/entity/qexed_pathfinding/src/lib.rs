//! Standalone, synchronous, deterministic pathfinding + Goal foundation for
//! Minecraft 26.4.1 (protocol 779).
//!
//! - [`generated`] is 100% produced by `tools/gen_pathfinding.py --apply` from
//!   `joined-26.4.1.jar` and `data/779/*.json` (DO NOT EDIT).
//! - Everything else is hand-written and never touched by the generator.
//! - Depends only on read-only static facts from `qexed_block` and `qexed_entity`;
//!   no async runtime, no I/O and no mutation of the host world.
//! - **Not wired into production yet**: `qexed_play_world::tick_living` will call
//!   [`navigation::PathNavigation::move_to`] / [`goal::GoalSelector::tick`] later.
//!
//! # Coverage
//!
//! - 27 `PathType` malus values and block tags, `PathFinder` A* (FUDGING = 1.5),
//!   `WalkNodeEvaluator`, `SwimNodeEvaluator`, `AmphibiousNodeEvaluator` node rules.
//! - `Path` node chain with `can_reach`, `advance`, `entity_pos_at_node` and
//!   `traverse` interpolation.
//! - `Ground` / `WaterBound` / `Amphibious` navigation (plus data-only `Flying` /
//!   `WallClimber` classification), speed from `EntityTypeFacts::attribute(MovementSpeed)`.
//! - `Goal` trait, `GoalSelector` priority + four 26.4.1 `Goal$Flag` bits
//!   (`MOVE` / `LOOK` / `JUMP` / `TARGET`; `UNOBSTRUCTED` does not exist in 26.4.1),
//!   and declarative predicates for wander / look_at / melee / follow_owner /
//!   avoid_target / water goals.
//!
//! # Limitations
//!
//! No full entity collision solver, no `Brain` / sensor / activity scheduler,
//! no combat timing, no door opening, no fluid simulation, no chunk loading.

pub mod data;
pub mod generated;
pub mod goal;
pub mod navigation;
pub mod node_evaluator;
pub mod path;
pub mod path_finder;
pub mod types;
pub mod world;

pub use data::{
    attribute_meta, mob_goals, mob_profile, navigation_for, path_type_malus,
};
pub use generated::tables::{
    ATTRIBUTE_DEFAULTS, DEFAULT_MOB_JUMP_HEIGHT, FUDGING, GOAL_FLAG_ORDER, MAX_TIME_RECOMPUTE,
    MOB_GOALS, MOB_PROFILES, PATH_TYPE_MALUS, PATH_TYPE_NAMES, PATH_TYPE_TAGS,
    SPACE_BETWEEN_WALL_POSTS, STUCK_CHECK_INTERVAL, STUCK_THRESHOLD_DISTANCE_FACTOR, MobGoalRow,
    MobProfile, path_type_by_ordinal,
};
pub use goal::{Goal, GoalContext, GoalSelector, GoalSpec, SimpleGoal};
pub use navigation::PathNavigation;
pub use node_evaluator::{
    AmphibiousNodeEvaluator, Node, NodeEvaluator, SwimNodeEvaluator, WalkNodeEvaluator,
};
pub use path::Path;
pub use path_finder::{PathFinder, SearchConfig, SearchStats};
pub use types::{
    BlockPos, GoalCategory, GoalFlags, GoalSelectorKind, MobTraits, NavigationKind, PathType,
    PathWorldView, Vec3,
};
pub use world::GridWorld;
