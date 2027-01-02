//! 26.4.1 `Node`, `NodeEvaluator`, `WalkNodeEvaluator`, `SwimNodeEvaluator` and
//! `AmphibiousNodeEvaluator` node/passability rules.
//!
//! In `joined-26.4.1.jar` these classes live in
//! `net.minecraft.world.level.pathfinder.*` (moved out of `world.entity.ai.pathing`).
//! Block facts come from read-only `qexed_block` (`meta`, `collision_shape_boxes`,
//! `BLOCK_NAMES`, generated vanilla block tags), `PathType` tags from
//! `data/779/node_evaluator_rules.json`, and constants from
//! `src/generated/779/tables.rs`.

use std::collections::HashMap;

use qexed_block::generated::{
    BLOCK_NAMES, BlockKind, BlockState, CollisionKind, Prop, Value, collision_shape_boxes, meta,
};

use crate::generated::tables::{block_tag_members, path_type_by_ordinal};
use crate::types::{BlockPos, MobTraits, PathType, PathWorldView};

/// One search node (26.4.1 `Node` fields).
#[derive(Clone, PartialEq, Debug)]
pub struct Node {
    pub pos: BlockPos,
    pub g: f32,
    pub h: f32,
    pub f: f32,
    pub came_from: Option<BlockPos>,
    pub closed: bool,
    pub walked_distance: f32,
    pub cost_malus: f32,
    pub path_type: PathType,
    pub in_open_set: bool,
}

impl Node {
    pub fn new(x: i32, y: i32, z: i32) -> Self {
        Self {
            pos: BlockPos::new(x, y, z),
            g: 0.0,
            h: 0.0,
            f: 0.0,
            came_from: None,
            closed: false,
            walked_distance: 0.0,
            cost_malus: 0.0,
            path_type: PathType::Blocked,
            in_open_set: false,
        }
    }

    /// Exact `Node.createHash(x,y,z)` from bytecode (y is intentionally omitted).
    pub const fn create_hash(x: i32, y: i32, z: i32) -> i32 {
        BlockPos::new(x, y, z).vanilla_node_hash()
    }

    pub fn distance_to(&self, other: &Self) -> f32 {
        self.pos.distance_to(other.pos)
    }

    pub fn distance_to_xz(&self, other: &Self) -> f32 {
        let dx = (other.pos.x - self.pos.x) as f32;
        let dz = (other.pos.z - self.pos.z) as f32;
        (dx * dx + dz * dz).sqrt()
    }

    pub fn distance_manhattan(&self, other: &Self) -> f32 {
        self.pos.manhattan(other.pos) as f32
    }

    pub fn clone_and_move(&self, x: i32, y: i32, z: i32) -> Self {
        let mut out = Self::new(x, y, z);
        out.g = self.g;
        out.h = self.h;
        out.f = self.f;
        out.came_from = self.came_from;
        out.closed = self.closed;
        out.walked_distance = self.walked_distance;
        out.cost_malus = self.cost_malus;
        out.path_type = self.path_type;
        out
    }
}

impl BlockPos {
    pub fn distance_to(self, other: Self) -> f32 {
        let dx = (other.x - self.x) as f32;
        let dy = (other.y - self.y) as f32;
        let dz = (other.z - self.z) as f32;
        (dx * dx + dy * dy + dz * dz).sqrt()
    }
}

/// A target node (26.4.1 `Target`), tracking the closest expanded node.
#[derive(Clone, PartialEq, Debug)]
pub struct Target {
    pub pos: BlockPos,
    pub best_heuristic: f32,
    pub best_node: Option<BlockPos>,
    pub reached: bool,
}

impl Target {
    pub fn new(pos: BlockPos) -> Self {
        Self {
            pos,
            best_heuristic: f32::MAX,
            best_node: None,
            reached: false,
        }
    }

    pub fn update_best(&mut self, heuristic: f32, node: BlockPos) {
        if heuristic < self.best_heuristic {
            self.best_heuristic = heuristic;
            self.best_node = Some(node);
        }
    }

    pub fn set_reached(&mut self) {
        self.reached = true;
    }
}

/// 26.4.1 block name of a state ID.
pub fn block_name(state_id: u32) -> &'static str {
    BLOCK_NAMES[BlockKind::from_state_id(state_id) as usize]
}

pub fn in_tag(tag: &str, name: &str) -> bool {
    block_tag_members(tag).contains(&name)
}

pub fn is_water_state(state_id: u32) -> bool {
    matches!(block_name(state_id), "water" | "bubble_column")
}

pub fn is_lava_state(state_id: u32) -> bool {
    matches!(block_name(state_id), "lava" | "lava_cauldron")
}

/// `NodeEvaluator.isBurningBlock`: BlockTags.FIRE, LAVA, MAGMA_BLOCK,
/// lit campfires, LAVA_CAULDRON.
pub fn is_burning_block(state_id: u32) -> bool {
    let name = block_name(state_id);
    if in_tag("fire", name)
        || name == "lava"
        || name == "magma_block"
        || name == "lava_cauldron"
    {
        return true;
    }
    if name == "campfire" || name == "soul_campfire" {
        return BlockState::from_id(state_id).get(Prop::Lit) == Some(Value::True);
    }
    false
}

/// `BlockState.isPathfindable(LAND)` == `!isCollisionShapeFullBlock`.
pub fn is_pathfindable_land(state_id: u32) -> bool {
    let m = meta(state_id);
    !(m.has_collision && m.collision == CollisionKind::FullCube)
}

/// `BlockState.isPathfindable(WATER)` (default == LAND).
pub fn is_pathfindable_water(state_id: u32) -> bool {
    is_pathfindable_land(state_id)
}

/// `WalkNodeEvaluator.getPathTypeFromState` (26.4.1), iterating `PathType.values()`
/// in declaration order for tag-driven types.
pub fn path_type_from_state(world: &dyn PathWorldView, pos: BlockPos) -> PathType {
    let state = world.state_id(pos);
    let name = block_name(state);
    for ordinal in 0..27 {
        let kind = path_type_by_ordinal(ordinal);
        if let Some(tag) = kind.block_tag() {
            let tag_name = format!("pathfinding/{}", tag.to_ascii_lowercase());
            if in_tag(&tag_name, name) {
                return kind;
            }
        }
    }
    if is_lava_state(state) {
        return PathType::Lava;
    }
    if is_burning_block(state) {
        return PathType::Fire;
    }
    if name.ends_with("_door") {
        let open = BlockState::from_id(state).get(Prop::Open) == Some(Value::True);
        return if open {
            PathType::DoorOpen
        } else if in_tag("wooden_doors", name) {
            PathType::DoorWoodClosed
        } else {
            PathType::DoorIronClosed
        };
    }
    if in_tag("fences", name)
        || in_tag("walls", name)
        || (name.ends_with("_fence_gate")
            && BlockState::from_id(state).get(Prop::Open) != Some(Value::True))
    {
        return PathType::Fence;
    }
    if !is_pathfindable_land(state) {
        return PathType::Blocked;
    }
    if is_water_state(state) {
        return PathType::Water;
    }
    PathType::Open
}

/// `WalkNodeEvaluator.checkNeighbourBlocks` (26.4.1): 3x3x3 hazard scan.
pub fn check_neighbour_blocks(
    world: &dyn PathWorldView,
    pos: BlockPos,
    current: PathType,
) -> PathType {
    for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                if dx == 0 && dy == 0 && dz == 0 {
                    continue;
                }
                match path_type_from_state(world, pos.offset(dx, dy, dz)) {
                    PathType::Damaging => return PathType::DamagingInNeighbor,
                    PathType::Fire | PathType::Lava => return PathType::FireInNeighbor,
                    PathType::Water => return PathType::WaterBorder,
                    PathType::DamageCautious => return PathType::DamageCautious,
                    _ => {}
                }
            }
        }
    }
    current
}

/// `WalkNodeEvaluator.getPathTypeStatic` (26.4.1).
pub fn get_path_type_static(world: &dyn PathWorldView, pos: BlockPos) -> PathType {
    let own = path_type_from_state(world, pos);
    if own != PathType::Open || pos.y <= world.min_y() + 1 {
        return own;
    }
    let below = path_type_from_state(world, pos.offset(0, -1, 0));
    match below {
        PathType::Open | PathType::Walkable | PathType::WalkableDoor | PathType::DropDown => {
            PathType::Open
        }
        PathType::Fire => PathType::Fire,
        PathType::Damaging => PathType::Damaging,
        PathType::Sticky => PathType::Sticky,
        PathType::PowderSnow => PathType::OnTopOfPowderSnow,
        PathType::DamageCautious => PathType::DamageCautious,
        PathType::OnTopOfDropDown => PathType::OnTopOfDropDown,
        _ => check_neighbour_blocks(world, pos, PathType::Walkable),
    }
}

/// `WalkNodeEvaluator.getFloorLevel(BlockGetter, BlockPos)` from exact collision boxes.
pub fn floor_level(world: &dyn PathWorldView, pos: BlockPos) -> f64 {
    let below = pos.offset(0, -1, 0);
    let boxes = collision_shape_boxes(world.state_id(below));
    let max_y = boxes.iter().fold(0.0_f64, |acc, b| acc.max(b.max_y));
    below.y as f64 + max_y
}

/// Axis-aligned bounding box used for swept collision checks (`AABB`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Aabb {
    pub min_x: f64,
    pub min_y: f64,
    pub min_z: f64,
    pub max_x: f64,
    pub max_y: f64,
    pub max_z: f64,
}

impl Aabb {
    pub fn intersects(&self, other: &Self) -> bool {
        self.min_x < other.max_x
            && self.max_x > other.min_x
            && self.min_y < other.max_y
            && self.max_y > other.min_y
            && self.min_z < other.max_z
            && self.max_z > other.min_z
    }

    pub fn move_by(self, dx: f64, dy: f64, dz: f64) -> Self {
        Self {
            min_x: self.min_x + dx,
            min_y: self.min_y + dy,
            min_z: self.min_z + dz,
            max_x: self.max_x + dx,
            max_y: self.max_y + dy,
            max_z: self.max_z + dz,
        }
    }
}

/// True if any block collision AABB overlaps `box_` (mirrors `hasCollisions`).
pub fn has_collisions(world: &dyn PathWorldView, box_: Aabb) -> bool {
    let x0 = box_.min_x.floor() as i32;
    let x1 = box_.max_x.floor() as i32;
    let y0 = box_.min_y.floor() as i32;
    let y1 = box_.max_y.floor() as i32;
    let z0 = box_.min_z.floor() as i32;
    let z1 = box_.max_z.floor() as i32;
    for y in y0..=y1 {
        for z in z0..=z1 {
            for x in x0..=x1 {
                let pos = BlockPos::new(x, y, z);
                for b in collision_shape_boxes(world.state_id(pos)) {
                    let block_box = Aabb {
                        min_x: x as f64 + b.min_x,
                        min_y: y as f64 + b.min_y,
                        min_z: z as f64 + b.min_z,
                        max_x: x as f64 + b.max_x,
                        max_y: y as f64 + b.max_y,
                        max_z: z as f64 + b.max_z,
                    };
                    if box_.intersects(&block_box) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn does_block_have_partial_collision(kind: PathType) -> bool {
    matches!(
        kind,
        PathType::Fence | PathType::DoorWoodClosed | PathType::DoorIronClosed
    )
}

/// Shared state of the three node evaluators.
pub struct EvaluatorState<'a> {
    pub world: &'a dyn PathWorldView,
    pub traits: MobTraits,
    pub nodes: HashMap<BlockPos, Node>,
    pub path_types: HashMap<BlockPos, PathType>,
    pub malus_overrides: HashMap<PathType, f32>,
    pub allow_breaching: bool,
    pub prefers_shallow_swimming: bool,
    pub amphibious: bool,
}

impl<'a> EvaluatorState<'a> {
    pub fn new(world: &'a dyn PathWorldView, traits: MobTraits) -> Self {
        Self {
            world,
            traits,
            nodes: HashMap::new(),
            path_types: HashMap::new(),
            malus_overrides: HashMap::new(),
            allow_breaching: false,
            prefers_shallow_swimming: false,
            amphibious: false,
        }
    }

    pub fn node(&mut self, pos: BlockPos) -> &mut Node {
        self.nodes.entry(pos).or_insert_with(|| Node::new(pos.x, pos.y, pos.z))
    }

    pub fn get_cached_path_type(&mut self, pos: BlockPos) -> PathType {
        if let Some(&pt) = self.path_types.get(&pos) {
            return pt;
        }
        let pt = self.get_path_type(pos);
        self.path_types.insert(pos, pt);
        pt
    }

    pub fn get_target_node_at(&mut self, x: f64, y: f64, z: f64) -> Target {
        Target::new(BlockPos::new(x.floor() as i32, y.floor() as i32, z.floor() as i32))
    }

    pub fn mob_malus(&self, kind: PathType) -> f32 {
        self.traits
            .pathfinding_malus(kind, self.malus_overrides.get(&kind).copied())
    }

    /// `WalkNodeEvaluator.getFloorLevel`: floatable fluid yields `y + 0.5`.
    pub fn get_floor_level(&self, pos: BlockPos) -> f64 {
        if (self.traits.can_float || self.amphibious)
            && is_water_state(self.world.state_id(pos))
        {
            return pos.y as f64 + 0.5;
        }
        floor_level(self.world, pos)
    }

    pub fn get_path_type(&self, pos: BlockPos) -> PathType {
        get_path_type_static(self.world, pos)
    }

    pub fn has_collisions(&self, box_: Aabb) -> bool {
        has_collisions(self.world, box_)
    }

    /// `WalkNodeEvaluator.canReachWithoutCollision` swept AABB check from `from` toward `target`.
    pub fn can_reach_without_collision(&self, from: BlockPos, target: BlockPos) -> bool {
        let w = self.traits.width as f64;
        let h = self.traits.height as f64;
        let start = Aabb {
            min_x: from.x as f64 + 0.5 - w * 0.5,
            min_y: from.y as f64,
            min_z: from.z as f64 + 0.5 - w * 0.5,
            max_x: from.x as f64 + 0.5 + w * 0.5,
            max_y: from.y as f64 + h,
            max_z: from.z as f64 + 0.5 + w * 0.5,
        };
        let dx = (target.x - from.x) as f64;
        let dy = (target.y - from.y) as f64;
        let dz = (target.z - from.z) as f64;
        let steps = ((dx * dx + dy * dy + dz * dz).sqrt() / w.max(h).max(0.5))
            .ceil()
            .max(1.0) as i32;
        let sx = dx / steps as f64;
        let sy = dy / steps as f64;
        let sz = dz / steps as f64;
        let mut current = start;
        for _ in 0..steps {
            current = current.move_by(sx, sy, sz);
            if self.has_collisions(current) {
                return false;
            }
        }
        true
    }

    pub fn get_node_and_update_cost(
        &mut self,
        pos: BlockPos,
        kind: PathType,
        malus: f32,
    ) -> Node {
        let node = self.node(pos);
        node.path_type = kind;
        node.cost_malus = node.cost_malus.max(malus);
        node.clone()
    }

    pub fn get_blocked_node(&mut self, pos: BlockPos) -> Node {
        let node = self.node(pos);
        node.path_type = PathType::Blocked;
        node.cost_malus = -1.0;
        node.clone()
    }

    pub fn get_closed_node(&mut self, pos: BlockPos, kind: PathType) -> Node {
        let node = self.node(pos);
        node.closed = true;
        node.path_type = kind;
        node.cost_malus = kind.malus();
        node.clone()
    }
}

/// Common `NodeEvaluator` interface consumed by [`crate::PathFinder`].
pub trait NodeEvaluator<'a> {
    fn state(&self) -> &EvaluatorState<'a>;
    fn state_mut(&mut self) -> &mut EvaluatorState<'a>;

    /// Vanilla `getStart()` receives the mob's grid position from the caller.
    fn get_start(&mut self, pos: BlockPos) -> Option<Node>;
    fn get_target(&mut self, x: f64, y: f64, z: f64) -> Target;
    fn get_neighbors(&mut self, current: &Node, out: &mut Vec<Node>);
    fn get_path_type(&self, pos: BlockPos) -> PathType;
}

/// Horizontal directions in `Direction.Plane.HORIZONTAL` order (N, E, S, W).
const HORIZONTAL: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

/// 26.4.1 `WalkNodeEvaluator` (ground navigation).
pub struct WalkNodeEvaluator<'a> {
    pub state: EvaluatorState<'a>,
    neighbors: [Option<BlockPos>; 4],
}

impl<'a> WalkNodeEvaluator<'a> {
    pub fn new(world: &'a dyn PathWorldView, traits: MobTraits) -> Self {
        Self {
            state: EvaluatorState::new(world, traits),
            neighbors: [None; 4],
        }
    }

    /// `WalkNodeEvaluator.getStartNode` / `canStartAt`.
    pub fn get_start_node(&mut self, pos: BlockPos) -> Option<Node> {
        let floor = self.state.get_floor_level(pos);
        if floor - pos.y as f64 > self.state.traits.mob_jump_height() {
            return None;
        }
        let state = self.state.world.state_id(pos);
        let m = meta(state);
        if m.has_collision && m.collision == CollisionKind::FullCube {
            return None;
        }
        let pt = self.state.get_cached_path_type(pos);
        let malus = self.state.mob_malus(pt);
        if malus < 0.0 {
            return None;
        }
        Some(self.state.get_node_and_update_cost(pos, pt, malus))
    }

    /// `WalkNodeEvaluator.findAcceptedNode` (26.4.1).
    pub fn find_accepted_node(
        &mut self,
        from: BlockPos,
        pos: BlockPos,
        max_up_step: i32,
        floor_current: f64,
        incoming: PathType,
    ) -> Option<Node> {
        let floor_level = self.state.get_floor_level(pos);
        if floor_level - floor_current > self.state.traits.mob_jump_height() {
            return None;
        }
        let kind = self.state.get_cached_path_type(pos);
        let malus = self.state.mob_malus(kind);
        let mut node = None;
        if malus >= 0.0 {
            node = Some(self.state.get_node_and_update_cost(pos, kind, malus));
        }
        if does_block_have_partial_collision(incoming)
            && node.as_ref().is_some_and(|n| n.cost_malus >= 0.0)
            && !self.state.can_reach_without_collision(from, pos)
        {
            node = None;
        }
        if kind == PathType::Walkable || (self.state.amphibious && kind == PathType::Water) {
            return node;
        }
        let bad = node.as_ref().is_none_or(|n| n.cost_malus < 0.0);
        if bad && max_up_step > 0 {
            let fence_ok = kind != PathType::Fence || self.state.traits.can_walk_over_fences;
            if fence_ok
                && kind != PathType::UnpassableRail
                && kind != PathType::DropDown
                && kind != PathType::PowderSnow
            {
                return self.try_jump_on(from, pos, max_up_step, floor_current, incoming);
            }
        }
        if !self.state.amphibious && kind == PathType::Water && !self.state.traits.can_float {
            return self.try_find_first_non_water_below(pos, node);
        }
        if kind == PathType::Open {
            return self.try_find_first_ground_node_below(pos);
        }
        if does_block_have_partial_collision(kind) && node.is_none() {
            return Some(self.state.get_closed_node(pos, kind));
        }
        node
    }

    pub fn try_jump_on(
        &mut self,
        from: BlockPos,
        pos: BlockPos,
        max_up_step: i32,
        floor_current: f64,
        incoming: PathType,
    ) -> Option<Node> {
        let mut node = self.find_accepted_node(
            from,
            pos.offset(0, 1, 0),
            max_up_step - 1,
            floor_current,
            incoming,
        )?;
        if self.state.traits.width >= 1.0 {
            return Some(node);
        }
        if !matches!(node.path_type, PathType::Open | PathType::Walkable) {
            return Some(node);
        }
        let w = self.state.traits.width as f64;
        let head_y = self.state.get_floor_level(from.offset(0, 1, 0)) + 0.001;
        let jump_floor = self.state.get_floor_level(node.pos) - 0.002;
        if jump_floor <= head_y {
            return Some(node);
        }
        let box_ = Aabb {
            min_x: from.x as f64 + 0.5 - w * 0.5,
            min_y: head_y,
            min_z: from.z as f64 + 0.5 - w * 0.5,
            max_x: from.x as f64 + 0.5 + w * 0.5,
            max_y: jump_floor,
            max_z: from.z as f64 + 0.5 + w * 0.5,
        };
        if self.state.has_collisions(box_) {
            return None;
        }
        node.path_type = PathType::Open;
        Some(node)
    }

    pub fn try_find_first_non_water_below(
        &mut self,
        pos: BlockPos,
        mut node: Option<Node>,
    ) -> Option<Node> {
        let mut y = pos.y;
        while y > self.state.world.min_y()
            && is_water_state(self.state.world.state_id(BlockPos::new(pos.x, y, pos.z)))
        {
            y -= 1;
        }
        if y < self.state.world.min_y() {
            return None;
        }
        let p = BlockPos::new(pos.x, y, pos.z);
        let kind = self.state.get_cached_path_type(p);
        let malus = self.state.mob_malus(kind);
        if malus >= 0.0 {
            node = Some(self.state.get_node_and_update_cost(p, kind, malus));
        }
        node
    }

    pub fn try_find_first_ground_node_below(&mut self, pos: BlockPos) -> Option<Node> {
        let mut y = pos.y;
        while y > self.state.world.min_y() {
            let p = BlockPos::new(pos.x, y, pos.z);
            let kind = self.state.get_cached_path_type(p);
            let malus = self.state.mob_malus(kind);
            if malus >= 0.0 {
                return Some(self.state.get_node_and_update_cost(p, kind, malus));
            }
            y -= 1;
        }
        None
    }

    pub fn is_neighbor_valid(&self, neighbor: Option<&Node>, current: &Node) -> bool {
        let Some(neighbor) = neighbor else {
            return false;
        };
        !neighbor.closed && (neighbor.cost_malus >= 0.0 || current.cost_malus < 0.0)
    }

    pub fn is_diagonal_valid(
        &self,
        current: &Node,
        side1: Option<&Node>,
        side2: Option<&Node>,
    ) -> bool {
        let (Some(s1), Some(s2)) = (side1, side2) else {
            return false;
        };
        if s1.pos.y > current.pos.y || s2.pos.y > current.pos.y {
            return false;
        }
        if s2.path_type == PathType::WalkableDoor || s1.path_type == PathType::WalkableDoor {
            return false;
        }
        if self.state.traits.width > 1.0 && (s2.cost_malus > 0.0 || s1.cost_malus > 0.0) {
            return false;
        }
        let narrow_fence = s2.path_type == PathType::Fence
            && s1.path_type == PathType::Fence
            && self.state.traits.width < 0.5;
        let ok1 = s2.pos.y >= current.pos.y || s2.cost_malus < 0.0 || narrow_fence;
        let ok2 = s1.pos.y >= current.pos.y || s1.cost_malus < 0.0 || narrow_fence;
        ok1 && ok2
    }

    pub fn is_diagonal_node_valid(&self, node: Option<&Node>) -> bool {
        node.is_some_and(|n| !n.closed && n.path_type != PathType::WalkableDoor && n.cost_malus >= 0.0)
    }
}

impl<'a> NodeEvaluator<'a> for WalkNodeEvaluator<'a> {
    fn state(&self) -> &EvaluatorState<'a> {
        &self.state
    }

    fn state_mut(&mut self) -> &mut EvaluatorState<'a> {
        &mut self.state
    }

    fn get_start(&mut self, pos: BlockPos) -> Option<Node> {
        self.get_start_node(pos)
    }

    fn get_target(&mut self, x: f64, y: f64, z: f64) -> Target {
        self.state.get_target_node_at(x, y, z)
    }

    fn get_neighbors(&mut self, current: &Node, out: &mut Vec<Node>) {
        out.clear();
        let above = self.state.get_cached_path_type(current.pos.offset(0, 1, 0));
        let here = self.state.get_cached_path_type(current.pos);
        let max_up_step = if self.state.mob_malus(above) >= 0.0 && here != PathType::Sticky {
            (1.0_f32).max(self.state.traits.step_height).floor() as i32
        } else {
            0
        };
        let floor_current = self.state.get_floor_level(current.pos);

        for (i, &(dx, dz)) in HORIZONTAL.iter().enumerate() {
            let neighbor = self.find_accepted_node(
                current.pos,
                current.pos.offset(dx, 0, dz),
                max_up_step,
                floor_current,
                here,
            );
            self.neighbors[i] = neighbor.as_ref().map(|n| n.pos);
            if self.is_neighbor_valid(neighbor.as_ref(), current)
                && let Some(n) = neighbor
            {
                out.push(n);
            }
        }
        for (i, &(dx, dz)) in HORIZONTAL.iter().enumerate() {
            let clockwise = HORIZONTAL[(i + 1) % 4];
            let s1 = self.neighbors[i].and_then(|p| self.state.nodes.get(&p));
            let s2 = self.neighbors[(i + 1) % 4].and_then(|p| self.state.nodes.get(&p));
            if !self.is_diagonal_valid(current, s1, s2) {
                continue;
            }
            let diag = self.find_accepted_node(
                current.pos,
                current.pos.offset(dx + clockwise.0, 0, dz + clockwise.1),
                max_up_step,
                floor_current,
                here,
            );
            if self.is_diagonal_node_valid(diag.as_ref())
                && let Some(n) = diag
            {
                out.push(n);
            }
        }
    }

    fn get_path_type(&self, pos: BlockPos) -> PathType {
        self.state.get_path_type(pos)
    }
}

/// 26.4.1 `AmphibiousNodeEvaluator` (drowned / axolotl / frog / turtle).
pub struct AmphibiousNodeEvaluator<'a> {
    pub walk: WalkNodeEvaluator<'a>,
}

impl<'a> AmphibiousNodeEvaluator<'a> {
    pub fn new(world: &'a dyn PathWorldView, traits: MobTraits, prefers_shallow_swimming: bool) -> Self {
        let mut walk = WalkNodeEvaluator::new(world, traits);
        walk.state.amphibious = true;
        walk.state.prefers_shallow_swimming = prefers_shallow_swimming;
        // AmphibiousNodeEvaluator.prepare: WATER -> 0, WALKABLE -> 6, WATER_BORDER -> 4.
        walk.state.malus_overrides.insert(PathType::Water, 0.0);
        walk.state.malus_overrides.insert(PathType::Walkable, 6.0);
        walk.state.malus_overrides.insert(PathType::WaterBorder, 4.0);
        Self { walk }
    }
}

impl<'a> NodeEvaluator<'a> for AmphibiousNodeEvaluator<'a> {
    fn state(&self) -> &EvaluatorState<'a> {
        &self.walk.state
    }

    fn state_mut(&mut self) -> &mut EvaluatorState<'a> {
        &mut self.walk.state
    }

    fn get_start(&mut self, pos: BlockPos) -> Option<Node> {
        if is_water_state(self.walk.state.world.state_id(pos)) {
            self.walk.get_start_node(pos)
        } else {
            self.walk.get_start(pos)
        }
    }

    fn get_target(&mut self, x: f64, y: f64, z: f64) -> Target {
        self.walk.state.get_target_node_at(x, y + 0.5, z)
    }

    fn get_neighbors(&mut self, current: &Node, out: &mut Vec<Node>) {
        self.walk.get_neighbors(current, out);
        let above = self.walk.state.get_cached_path_type(current.pos.offset(0, 1, 0));
        let here = self.walk.state.get_cached_path_type(current.pos);
        let max_up_step = if self.walk.state.mob_malus(above) >= 0.0 && here != PathType::Sticky {
            (1.0_f32).max(self.walk.state.traits.step_height).floor() as i32
        } else {
            0
        };
        let floor_current = self.walk.state.get_floor_level(current.pos);
        let up = self.walk.find_accepted_node(
            current.pos,
            current.pos.offset(0, 1, 0),
            max_up_step,
            floor_current,
            here,
        );
        let down = self.walk.find_accepted_node(
            current.pos,
            current.pos.offset(0, -1, 0),
            max_up_step,
            floor_current,
            here,
        );
        for candidate in [up, down] {
            let valid = candidate.as_ref().is_some_and(|n| {
                self.walk.is_neighbor_valid(Some(n), current) && n.path_type == PathType::Water
            });
            if valid {
                let mut n = candidate.unwrap();
                if self.walk.state.prefers_shallow_swimming
                    && n.path_type == PathType::Water
                    && n.pos.y < self.walk.state.world.sea_level() - 10
                {
                    n.cost_malus += 1.0;
                }
                out.push(n);
            }
        }
    }

    fn get_path_type(&self, pos: BlockPos) -> PathType {
        let own_type = path_type_from_state(self.walk.state.world, pos);
        if own_type == PathType::Water {
            for &(dx, dy, dz) in &[
                (0, 1, 0),
                (0, -1, 0),
                (1, 0, 0),
                (-1, 0, 0),
                (0, 0, 1),
                (0, 0, -1),
            ] {
                if path_type_from_state(self.walk.state.world, pos.offset(dx, dy, dz))
                    == PathType::Blocked
                {
                    return PathType::WaterBorder;
                }
            }
            return PathType::Water;
        }
        self.walk.get_path_type(pos)
    }
}

/// 26.4.1 `SwimNodeEvaluator` (fish / dolphin / squid / guardian).
pub struct SwimNodeEvaluator<'a> {
    pub state: EvaluatorState<'a>,
}

impl<'a> SwimNodeEvaluator<'a> {
    pub fn new(world: &'a dyn PathWorldView, traits: MobTraits, allow_breaching: bool) -> Self {
        let mut state = EvaluatorState::new(world, traits);
        state.allow_breaching = allow_breaching;
        Self { state }
    }

    /// 26.4.1 `SwimNodeEvaluator.getPathTypeOfMob` (mob AABB volume scan).
    pub fn get_path_type_of_mob(&self, pos: BlockPos, mob: MobTraits) -> PathType {
        let w = mob.entity_width();
        let h = mob.entity_height();
        let d = mob.entity_depth();
        let mut breach = false;
        for dx in 0..w {
            for dy in 0..h {
                for dz in 0..d {
                    let p = pos.offset(dx, dy, dz);
                    let here = self.state.world.state_id(p);
                    let below = self.state.world.state_id(p.offset(0, -1, 0));
                    if is_water_state(here) {
                        continue;
                    }
                    if !is_pathfindable_water(below)
                        || block_name(here) != "air"
                        || !is_water_state(below)
                    {
                        return PathType::Blocked;
                    }
                    breach = true;
                }
            }
        }
        let end = pos.offset(w - 1, h - 1, d - 1);
        if breach {
            PathType::Breach
        } else if is_pathfindable_water(self.state.world.state_id(end)) {
            PathType::Water
        } else {
            PathType::Blocked
        }
    }

    pub fn find_accepted_node(&mut self, pos: BlockPos) -> Option<Node> {
        let kind = self.get_path_type(pos);
        if !self.state.allow_breaching && kind != PathType::Water {
            return None;
        }
        if kind != PathType::Water && kind != PathType::Breach {
            return None;
        }
        let malus = self.state.mob_malus(kind);
        if malus < 0.0 {
            return None;
        }
        let mut node = self.state.get_node_and_update_cost(pos, kind, malus);
        if !is_water_state(self.state.world.state_id(pos)) {
            node.cost_malus += 8.0;
        }
        Some(node)
    }

    pub fn is_node_valid(&self, node: Option<&Node>) -> bool {
        node.is_some_and(|n| !n.closed)
    }
}

fn swim_axis_index(dx: i32, dz: i32) -> usize {
    match (dx, dz) {
        (0, 1) => 2,
        (0, -1) => 3,
        (1, 0) => 4,
        (-1, 0) => 5,
        _ => 2,
    }
}

impl<'a> NodeEvaluator<'a> for SwimNodeEvaluator<'a> {
    fn state(&self) -> &EvaluatorState<'a> {
        &self.state
    }

    fn state_mut(&mut self) -> &mut EvaluatorState<'a> {
        &mut self.state
    }

    fn get_start(&mut self, pos: BlockPos) -> Option<Node> {
        let kind = self.get_path_type(pos);
        if kind != PathType::Water && !(self.state.allow_breaching && kind == PathType::Breach) {
            return None;
        }
        let malus = self.state.mob_malus(kind);
        if malus < 0.0 {
            return None;
        }
        Some(self.state.get_node_and_update_cost(pos, kind, malus))
    }

    fn get_target(&mut self, x: f64, y: f64, z: f64) -> Target {
        self.state.get_target_node_at(x, y, z)
    }

    fn get_neighbors(&mut self, current: &Node, out: &mut Vec<Node>) {
        out.clear();
        let mut axes: [Option<Node>; 6] = [const { None }; 6];
        for (i, &(dx, dy, dz)) in DIRECTIONS_6.iter().enumerate() {
            let n = self.find_accepted_node(current.pos.offset(dx, dy, dz));
            axes[i] = n.clone();
            if self.is_node_valid(n.as_ref())
                && let Some(n) = n
            {
                out.push(n);
            }
        }
        for (i, &(dx, dz)) in HORIZONTAL.iter().enumerate() {
            let (dx2, dz2) = HORIZONTAL[(i + 1) % 4];
            let ok1 = axes[swim_axis_index(dx, dz)]
                .as_ref()
                .is_some_and(|n| n.cost_malus >= 0.0);
            let ok2 = axes[swim_axis_index(dx2, dz2)]
                .as_ref()
                .is_some_and(|n| n.cost_malus >= 0.0);
            if ok1 && ok2 {
                let diag = self.find_accepted_node(current.pos.offset(dx + dx2, 0, dz + dz2));
                if self.is_node_valid(diag.as_ref())
                    && let Some(n) = diag
                {
                    out.push(n);
                }
            }
        }
    }

    fn get_path_type(&self, pos: BlockPos) -> PathType {
        if let Some(&cached) = self.state.path_types.get(&pos) {
            return cached;
        }
        let kind = self.get_path_type_of_mob(pos, self.state.traits);
        if kind == PathType::Water {
            PathType::Water
        } else if self.state.allow_breaching && kind == PathType::Breach {
            PathType::Breach
        } else {
            PathType::Blocked
        }
    }
}

const DIRECTIONS_6: [(i32, i32, i32); 6] = [
    (0, 1, 0),
    (0, -1, 0),
    (1, 0, 0),
    (-1, 0, 0),
    (0, 0, 1),
    (0, 0, -1),
];

/// Convenience constructor for the evaluator matching a `NavigationKind`.
pub fn evaluator_for<'a>(
    kind: crate::types::NavigationKind,
    world: &'a dyn PathWorldView,
    traits: MobTraits,
) -> Box<dyn NodeEvaluator<'a> + 'a> {
    match kind {
        crate::types::NavigationKind::WaterBound => {
            let mut swim = SwimNodeEvaluator::new(world, traits, traits.allow_breaching);
            // WaterAnimal.<init>: setPathfindingMalus(PathType.WATER, 0.0F)
            swim.state.malus_overrides.insert(PathType::Water, 0.0);
            Box::new(swim)
        }
        crate::types::NavigationKind::Amphibious => {
            Box::new(AmphibiousNodeEvaluator::new(world, traits, false))
        }
        _ => Box::new(WalkNodeEvaluator::new(world, traits)),
    }
}
