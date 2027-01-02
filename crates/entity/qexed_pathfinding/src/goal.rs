//! `Goal` trait, `GoalSelector` priority + flag mutexes, and declarative
//! predicates for the common goal families.
//!
//! 26.4.1 `Goal$Flag` has exactly four values (`MOVE`, `LOOK`, `JUMP`, `TARGET`);
//! `UNOBSTRUCTED` was removed in modern versions and is deliberately absent.
//! `GoalSelector.tick` ordering, `WrappedGoal.canBeReplacedBy`, `disabledFlags`
//! and `lockedFlags` mirror `GoalSelector.class` bytecode.

use qexed_entity::EntityKind;

use crate::data;
use crate::types::{BlockPos, GoalCategory, GoalFlags, GoalSelectorKind, Vec3};

/// Read-only mob/environment snapshot used by goal predicates.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct GoalContext {
    pub pos: Vec3,
    /// Target of `goalSelector` movement goals (e.g. wander destination).
    pub move_target: Option<Vec3>,
    /// Current attack target (for melee / ranged / target goals).
    pub attack_target: Option<Vec3>,
    /// Owner / parent / leader position (for follow goals).
    pub owner_pos: Option<Vec3>,
    /// Entity to avoid (for avoid/flee goals).
    pub avoid_target: Option<Vec3>,
    pub in_water: bool,
    pub on_ground: bool,
    pub in_sun: bool,
    pub tick: i64,
    pub no_action_time: i64,
}

/// Pure action returned by a goal tick; the host applies it to its movement control.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum GoalAction {
    /// Request pathfinding to `pos` with a speed multiplier.
    MoveTo(BlockPos, f64),
    /// Face `pos`.
    LookAt(Vec3),
    /// Request a jump.
    Jump,
    /// Perform a melee attack on the current target.
    Attack,
}

/// Vanilla `Goal` contract (26.4.1 `Goal.class`).
pub trait Goal {
    fn flags(&self) -> GoalFlags;
    fn can_use(&self, ctx: &GoalContext) -> bool;
    fn can_continue_to_use(&self, ctx: &GoalContext) -> bool {
        self.can_use(ctx)
    }
    fn is_interruptable(&self) -> bool {
        true
    }
    fn requires_update_every_tick(&self) -> bool {
        false
    }
    fn start(&mut self, _ctx: &GoalContext) {}
    fn stop(&mut self, _ctx: &GoalContext) {}
    fn tick(&mut self, _ctx: &GoalContext) -> Option<GoalAction> {
        None
    }
}

/// Declarative configuration of the covered common goal families.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum GoalSpec {
    /// `RandomStrollGoal` / `WaterAvoidingRandomStrollGoal` / `RandomSwimmingGoal`.
    Wander {
        speed: f64,
        interval_ticks: i64,
        avoid_water: bool,
    },
    /// `LookAtPlayerGoal` / `RandomLookAroundGoal`.
    LookAt { max_dist: f64 },
    /// `MeleeAttackGoal` / `ZombieAttackGoal`.
    MeleeAttack {
        speed: f64,
        attack_range: f64,
        attack_interval: i64,
    },
    /// `FollowOwnerGoal` / `FollowParentGoal`.
    FollowOwner {
        speed: f64,
        min_dist: f64,
        max_dist: f64,
    },
    /// `AvoidEntityGoal` / `FleeSunGoal`.
    AvoidTarget { speed: f64, max_dist: f64 },
    /// `FloatGoal` / `BreathAirGoal` / `FishSwimGoal` / `TryFindLiquidGoal`.
    Water { breath_air: bool },
    /// Data-only goal category (priority/flags registered, no behaviour simulated).
    DataOnly,
}

impl GoalSpec {
    /// Conservative defaults aligned with common vanilla `Goal` constructors.
    /// Constructor arguments are not decoded by `gen_pathfinding.py`; see README.
    pub fn for_category(category: GoalCategory, avoid_water: bool) -> Self {
        match category {
            GoalCategory::Wander => Self::Wander {
                speed: 1.0,
                interval_ticks: 120,
                avoid_water,
            },
            GoalCategory::LookAt => Self::LookAt { max_dist: 8.0 },
            GoalCategory::MeleeAttack => Self::MeleeAttack {
                speed: 1.0,
                attack_range: 2.0,
                attack_interval: 20,
            },
            GoalCategory::FollowOwner => Self::FollowOwner {
                speed: 1.0,
                min_dist: 6.0,
                max_dist: 12.0,
            },
            GoalCategory::AvoidTarget => Self::AvoidTarget {
                speed: 1.2,
                max_dist: 16.0,
            },
            GoalCategory::Water => Self::Water { breath_air: false },
            _ => Self::DataOnly,
        }
    }
}

/// A single `Goal` built from [`GoalSpec`] + 26.4.1 flags/priority.
#[derive(Clone, PartialEq, Debug)]
pub struct SimpleGoal {
    pub name: &'static str,
    pub priority: u8,
    pub flags: GoalFlags,
    pub spec: GoalSpec,
    pub interruptable: bool,
    running: bool,
    last_action_tick: i64,
}

impl SimpleGoal {
    pub fn new(name: &'static str, priority: u8, flags: GoalFlags, spec: GoalSpec) -> Self {
        Self {
            name,
            priority,
            flags,
            spec,
            interruptable: true,
            running: false,
            last_action_tick: i64::MIN,
        }
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    fn distance_to(opt: Option<Vec3>, ctx: &GoalContext) -> Option<f64> {
        opt.map(|p| ctx.pos.distance(p))
    }
}

impl Goal for SimpleGoal {
    fn flags(&self) -> GoalFlags {
        self.flags
    }

    fn is_interruptable(&self) -> bool {
        self.interruptable
    }

    fn can_use(&self, ctx: &GoalContext) -> bool {
        match self.spec {
            GoalSpec::Wander {
                avoid_water, ..
            } => {
                !(avoid_water && ctx.in_water)
                    && !(ctx.no_action_time >= 100)
                    && ctx.move_target.is_some()
            }
            GoalSpec::LookAt { max_dist } => {
                Self::distance_to(ctx.attack_target, ctx).is_some_and(|d| d <= max_dist)
                    || self.name.contains("RandomLookAround")
            }
            GoalSpec::MeleeAttack { .. } => ctx.attack_target.is_some(),
            GoalSpec::FollowOwner { max_dist, .. } => {
                Self::distance_to(ctx.owner_pos, ctx).is_some_and(|d| d <= max_dist)
            }
            GoalSpec::AvoidTarget { max_dist, .. } => {
                Self::distance_to(ctx.avoid_target, ctx).is_some_and(|d| d <= max_dist)
            }
            GoalSpec::Water { breath_air } => {
                if breath_air {
                    ctx.in_water
                } else {
                    ctx.in_water
                }
            }
            GoalSpec::DataOnly => false,
        }
    }

    fn can_continue_to_use(&self, ctx: &GoalContext) -> bool {
        match self.spec {
            GoalSpec::Water { .. } => ctx.in_water,
            GoalSpec::MeleeAttack { .. } => ctx.attack_target.is_some(),
            GoalSpec::FollowOwner { .. } => self.can_use(ctx),
            _ => self.can_use(ctx),
        }
    }

    fn start(&mut self, _ctx: &GoalContext) {
        self.running = true;
        self.last_action_tick = i64::MIN;
    }

    fn stop(&mut self, _ctx: &GoalContext) {
        self.running = false;
    }

    fn tick(&mut self, ctx: &GoalContext) -> Option<GoalAction> {
        match self.spec {
            GoalSpec::Wander {
                interval_ticks, ..
            } => {
                if self.last_action_tick == i64::MIN
                    || ctx.tick.saturating_sub(self.last_action_tick) >= interval_ticks
                {
                    self.last_action_tick = ctx.tick;
                    ctx.move_target.map(|p| GoalAction::MoveTo(to_block(p), 1.0))
                } else {
                    None
                }
            }
            GoalSpec::LookAt { .. } => {
                let target = ctx.attack_target.or(ctx.owner_pos)?;
                Some(GoalAction::LookAt(target))
            }
            GoalSpec::MeleeAttack {
                attack_range,
                attack_interval,
                ..
            } => {
                let target = ctx.attack_target?;
                let dist = ctx.pos.distance(target);
                if dist <= attack_range {
                    if self.last_action_tick == i64::MIN
                        || ctx.tick.saturating_sub(self.last_action_tick) >= attack_interval
                    {
                        self.last_action_tick = ctx.tick;
                        Some(GoalAction::Attack)
                    } else {
                        None
                    }
                } else {
                    Some(GoalAction::MoveTo(to_block(target), 1.0))
                }
            }
            GoalSpec::FollowOwner { min_dist, .. } => {
                let owner = ctx.owner_pos?;
                let dist = ctx.pos.distance(owner);
                if dist > min_dist {
                    Some(GoalAction::MoveTo(to_block(owner), 1.0))
                } else {
                    Some(GoalAction::LookAt(owner))
                }
            }
            GoalSpec::AvoidTarget { .. } => {
                let threat = ctx.avoid_target?;
                let away = Vec3::new(
                    ctx.pos.x + (ctx.pos.x - threat.x),
                    ctx.pos.y,
                    ctx.pos.z + (ctx.pos.z - threat.z),
                );
                Some(GoalAction::MoveTo(to_block(away), 1.2))
            }
            GoalSpec::Water { .. } => {
                if ctx.in_water && !ctx.on_ground {
                    Some(GoalAction::Jump)
                } else {
                    None
                }
            }
            GoalSpec::DataOnly => None,
        }
    }
}

fn to_block(pos: Vec3) -> BlockPos {
    BlockPos::new(pos.x.floor() as i32, pos.y.floor() as i32, pos.z.floor() as i32)
}

/// One registered `(priority, Goal)` pair (26.4.1 `WrappedGoal`).
struct WrappedGoal {
    priority: u8,
    goal: Box<dyn Goal>,
    running: bool,
}

impl WrappedGoal {
    /// `WrappedGoal.canBeReplacedBy`: interruptable && lower priority number wins.
    fn can_be_replaced_by(&self, other: &WrappedGoal) -> bool {
        self.goal.is_interruptable() && other.priority < self.priority
    }
}

/// Priority + `EnumSet<Flag>` mutex selector (26.4.1 `GoalSelector`).
pub struct GoalSelector {
    goals: Vec<WrappedGoal>,
    /// Flag -> index into `goals` (vanilla `lockedFlags` `EnumMap`).
    locked_flags: [Option<usize>; 4],
    disabled_flags: GoalFlags,
}

impl GoalSelector {
    pub fn new() -> Self {
        Self {
            goals: Vec::new(),
            locked_flags: [None; 4],
            disabled_flags: GoalFlags::NONE,
        }
    }

    /// Builds a selector from statically decoded `registerGoals` rows of a mob.
    pub fn from_mob(entity: EntityKind, selector: GoalSelectorKind) -> Self {
        let mut out = Self::new();
        for row in data::mob_goals(entity) {
            if (row.selector == GoalSelectorKind::Target) != (selector == GoalSelectorKind::Target) {
                continue;
            }
            let flags = GoalFlags::from_bits(row.flags);
            let spec = GoalSpec::for_category(row.category, row.class_name.contains("WaterAvoiding"));
            out.add_goal(
                row.priority,
                Box::new(SimpleGoal::new(row.class_name, row.priority, flags, spec)),
            );
        }
        out
    }

    pub fn add_goal(&mut self, priority: u8, goal: Box<dyn Goal>) {
        self.goals.push(WrappedGoal {
            priority,
            goal,
            running: false,
        });
    }

    pub fn remove_goals(&mut self, predicate: impl Fn(&dyn Goal) -> bool) {
        for w in self.goals.iter_mut() {
            let matches = predicate(w.goal.as_ref());
            if matches && w.running {
                w.goal.stop(&GoalContext::default());
            }
        }
        for slot in &mut self.locked_flags {
            if slot.is_some_and(|i| predicate(self.goals[i].goal.as_ref())) {
                *slot = None;
            }
        }
        self.goals.retain(|w| !predicate(w.goal.as_ref()));
    }

    pub fn disable_control_flag(&mut self, flag: GoalFlags) {
        self.disabled_flags = self.disabled_flags.union(flag);
    }

    pub fn enable_control_flag(&mut self, flag: GoalFlags) {
        self.disabled_flags = GoalFlags::from_bits(self.disabled_flags.bits() & !flag.bits());
    }

    pub fn set_control_flag(&mut self, flag: GoalFlags, enabled: bool) {
        if enabled {
            self.enable_control_flag(flag);
        } else {
            self.disable_control_flag(flag);
        }
    }

    pub fn disabled_flags(&self) -> GoalFlags {
        self.disabled_flags
    }

    pub fn available_goals(&self) -> impl Iterator<Item = (u8, &dyn Goal)> {
        self.goals.iter().map(|w| (w.priority, w.goal.as_ref()))
    }

    pub fn running_goals(&self) -> impl Iterator<Item = (u8, &dyn Goal)> {
        self.goals
            .iter()
            .filter(|w| w.running)
            .map(|w| (w.priority, w.goal.as_ref()))
    }

    fn flag_index(flag: GoalFlags) -> Option<usize> {
        match flag {
            GoalFlags::MOVE => Some(0),
            GoalFlags::LOOK => Some(1),
            GoalFlags::JUMP => Some(2),
            GoalFlags::TARGET => Some(3),
            _ => None,
        }
    }

    fn goal_can_be_replaced_for_all_flags(&self, candidate_idx: usize) -> bool {
        let candidate_flags = self.goals[candidate_idx].goal.flags();
        for fi in 0..4 {
            let bit = GoalFlags::from_bits(1 << fi);
            if !candidate_flags.contains(bit) {
                continue;
            }
            let replaceable = match self.locked_flags[fi] {
                Some(holder) => self.goals[holder].can_be_replaced_by(&self.goals[candidate_idx]),
                None => true, // vanilla NO_GOAL sentinel (priority Integer.MAX_VALUE)
            };
            if !replaceable {
                return false;
            }
        }
        true
    }

    /// Mirrors `GoalSelector.tick()` then `tickRunningGoals(true)`.
    pub fn tick(&mut self, ctx: &GoalContext) -> Vec<GoalAction> {
        // 1. Cleanup: stop running goals with disabled flags or failed continuation.
        for i in 0..self.goals.len() {
            if self.goals[i].running
                && (self.goals[i].goal.flags().intersects(self.disabled_flags)
                    || !self.goals[i].goal.can_continue_to_use(ctx))
            {
                self.goals[i].running = false;
                self.goals[i].goal.stop(ctx);
            }
        }
        for fi in 0..4 {
            if let Some(idx) = self.locked_flags[fi]
                && (!self.goals[idx].running
                    || self.goals[idx].goal.flags().intersects(self.disabled_flags))
            {
                self.locked_flags[fi] = None;
            }
        }

        // 2. Update: select the lowest-priority usable goal compatible with locked flags.
        for candidate in 0..self.goals.len() {
            if self.goals[candidate].running
                || self.goals[candidate].goal.flags().intersects(self.disabled_flags)
                || !self.goal_can_be_replaced_for_all_flags(candidate)
                || !self.goals[candidate].goal.can_use(ctx)
            {
                continue;
            }
            let flags = self.goals[candidate].goal.flags();
            for fi in 0..4 {
                let bit = GoalFlags::from_bits(1 << fi);
                if !flags.contains(bit) {
                    continue;
                }
                if let Some(holders) = Self::flag_index(bit) {
                    if let Some(prev) = self.locked_flags[holders] {
                        self.goals[prev].running = false;
                        self.goals[prev].goal.stop(ctx);
                    }
                    self.locked_flags[holders] = Some(candidate);
                }
            }
            self.goals[candidate].running = true;
            self.goals[candidate].goal.start(ctx);
        }

        // 3. Tick all running goals.
        let mut actions = Vec::new();
        for w in &mut self.goals {
            if w.running
                && let Some(action) = w.goal.tick(ctx)
            {
                actions.push(action);
            }
        }
        actions
    }
}

impl Default for GoalSelector {
    fn default() -> Self {
        Self::new()
    }
}
