//! 26.4.1 `PathNavigation`: `GroundPathNavigation`, `WaterBoundPathNavigation`,
//! `AmphibiousPathNavigation` (plus data-only `Flying` / `WallClimber` kinds).
//!
//! Speed comes from `qexed_entity::EntityTypeFacts::attribute(MovementSpeed)`;
//! no entity movement physics or `MoveControl` side effects are simulated.

use qexed_block::meta;

use crate::data;
use crate::types::GoalFlags;
use crate::node_evaluator::{NodeEvaluator, block_name, evaluator_for};
use crate::path::Path;
use crate::path_finder::{PathFinder, SearchConfig};
use crate::types::{BlockPos, MobTraits, NavigationKind, PathWorldView, Vec3};

/// Synchronous navigation state for one mob.
pub struct PathNavigation<'a> {
    kind: NavigationKind,
    world: &'a dyn PathWorldView,
    traits: MobTraits,
    evaluator: Box<dyn NodeEvaluator<'a> + 'a>,
    finder: PathFinder,
    path: Option<Path>,
    speed_modifier: f64,
    tick: i32,
    required_path_length: f32,
    max_distance_to_waypoint: f32,
}

impl<'a> PathNavigation<'a> {
    pub fn new(kind: NavigationKind, world: &'a dyn PathWorldView, traits: MobTraits) -> Self {
        let evaluator = evaluator_for(kind, world, traits);
        let finder = PathFinder::new(SearchConfig::for_mob(traits.follow_range));
        let max_distance_to_waypoint = if traits.width > 0.75 {
            traits.width * 0.5
        } else {
            0.75 - traits.width * 0.5
        };
        Self {
            kind,
            world,
            traits,
            evaluator,
            finder,
            path: None,
            speed_modifier: 1.0,
            tick: 0,
            required_path_length: 16.0,
            max_distance_to_waypoint,
        }
    }

    /// Builds navigation from `EntityTypeFacts` (movement speed from
    /// `EntityTypeFacts::attribute(MovementSpeed)`).
    pub fn from_facts(
        world: &'a dyn PathWorldView,
        facts: qexed_entity::EntityTypeFacts,
    ) -> Self {
        Self::new(data::navigation_for(facts.kind()), world, MobTraits::from_facts(facts))
    }

    pub fn kind(&self) -> NavigationKind {
        self.kind
    }

    pub fn traits(&self) -> MobTraits {
        self.traits
    }

    pub fn speed_modifier(&self) -> f64 {
        self.speed_modifier
    }

    pub fn set_speed_modifier(&mut self, modifier: f64) {
        self.speed_modifier = modifier.max(0.0);
    }

    pub fn set_required_path_length(&mut self, length: f32) {
        self.required_path_length = length;
        let mut cfg = self.finder.config();
        cfg.max_visited_nodes = (self.traits.follow_range.max(length as f64) * 16.0).floor() as i32;
        self.finder.set_config(cfg);
    }

    /// Effective blocks per tick: `MovementSpeed * speedModifier`.
    pub fn effective_speed(&self) -> f64 {
        self.traits.movement_speed * self.speed_modifier
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_ref()
    }

    pub fn is_done(&self) -> bool {
        self.path.as_ref().is_none_or(Path::is_done)
    }

    pub fn is_in_progress(&self) -> bool {
        !self.is_done()
    }

    pub fn stop(&mut self) {
        self.path = None;
    }

    pub fn can_navigate_ground(&self) -> bool {
        self.kind != NavigationKind::WaterBound
    }

    /// 26.4.1 `PathNavigation.isStableDestination`.
    pub fn is_stable_destination(&self, pos: BlockPos) -> bool {
        match self.kind {
            NavigationKind::WaterBound => {
                !meta(self.world.state_id(pos)).is_opaque_full_cube()
            }
            NavigationKind::Amphibious => self.world.state_id(pos.offset(0, -1, 0)) != 0,
            _ => meta(self.world.state_id(pos.offset(0, -1, 0))).is_opaque_full_cube(),
        }
    }

    /// `GroundPathNavigation.findSurfacePosition`: moves an air target down to
    /// the first surface, or a solid target up out of the solid column.
    pub fn surface_position(&self, pos: BlockPos) -> BlockPos {
        let state = self.world.state_id(pos);
        if block_name(state) == "air" {
            let mut y = pos.y - 1;
            while y >= self.world.min_y() && block_name(self.world.state_id(BlockPos::new(pos.x, y, pos.z))) == "air" {
                y -= 1;
            }
            if y >= self.world.min_y() {
                return BlockPos::new(pos.x, y + 1, pos.z);
            }
            let mut y = pos.y + 1;
            while y <= self.world.max_y() && block_name(self.world.state_id(BlockPos::new(pos.x, y, pos.z))) == "air" {
                y += 1;
            }
            return BlockPos::new(pos.x, y, pos.z);
        }
        let m = meta(state);
        if m.has_collision {
            let mut y = pos.y + 1;
            while y <= self.world.max_y()
                && meta(self.world.state_id(BlockPos::new(pos.x, y, pos.z))).has_collision
            {
                y += 1;
            }
            return BlockPos::new(pos.x, y, pos.z);
        }
        pos
    }

    /// Searches for a path from `start` to any of `targets` (26.4.1 `createPath`).
    pub fn create_path(&mut self, start: BlockPos, targets: &[BlockPos]) -> Option<Path> {
        if targets.is_empty() {
            return None;
        }
        let cfg = SearchConfig {
            max_distance: self
                .traits
                .follow_range
                .max(self.required_path_length as f64) as f32,
            reach_range: 1,
            max_visited_nodes: (self
                .traits
                .follow_range
                .max(self.required_path_length as f64)
                * 16.0)
                .floor() as i32,
            max_visited_nodes_multiplier: 1.0,
        };
        self.finder.set_config(cfg);
        let resolved: Vec<BlockPos> = if self.kind == NavigationKind::Ground {
            targets.iter().map(|&p| self.surface_position(p)).collect()
        } else {
            targets.to_vec()
        };
        let path = self.finder.find_path(
            self.evaluator.as_mut(),
            start,
            &resolved,
        );
        if path.is_some() {
            self.tick = 0;
        }
        path
    }

    /// Starts following a path with an extra speed factor (`moveTo(Path, double)`).
    pub fn move_to(&mut self, path: Option<Path>, speed_modifier: f64) -> bool {
        let Some(path) = path else {
            self.path = None;
            return false;
        };
        let changed = self.path.as_ref().is_none_or(|p| !p.same_as(&path));
        if changed {
            self.path = Some(path);
        }
        if self.is_done() {
            return false;
        }
        self.set_speed_modifier(speed_modifier);
        true
    }

    /// Convenience wrapper: create a path to `target` and start following it.
    pub fn move_to_pos(&mut self, start: BlockPos, target: BlockPos, speed_modifier: f64) -> bool {
        let path = self.create_path(start, &[target]);
        self.move_to(path, speed_modifier)
    }

    /// One navigation tick: advances waypoints and returns the wanted position.
    ///
    /// `delta_ticks` is normally `1.0` (20 TPS). This does *not* move the entity;
    /// the host applies the returned wanted position through its own movement control.
    pub fn tick(&mut self, mob_pos: Vec3, delta_ticks: f64) -> Option<Vec3> {
        self.tick += 1;
        let vertical_tolerance = match self.kind {
            NavigationKind::WaterBound => 0.5,
            _ => 1.0,
        };
        let speed = self.effective_speed() * delta_ticks * 20.0;
        self.path.as_mut()?.traverse(
            mob_pos,
            self.traits.width,
            speed,
            self.max_distance_to_waypoint,
            vertical_tolerance,
        )
    }

    /// Returns the current full `Goal$Flag` set implied by an active path.
    pub fn active_flags(&self) -> GoalFlags {
        if self.is_in_progress() {
            GoalFlags::MOVE
        } else {
            GoalFlags::NONE
        }
    }
}
