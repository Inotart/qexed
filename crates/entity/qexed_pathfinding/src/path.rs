//! 26.4.1 `Path` node chain, `canReach`, `advance` and traversal interpolation.

use crate::types::{BlockPos, Vec3};
use crate::node_evaluator::Node;

/// Node chain produced by [`crate::PathFinder`] (26.4.1 `Path`).
#[derive(Clone, PartialEq, Debug)]
pub struct Path {
    nodes: Vec<Node>,
    next_node_index: usize,
    target: BlockPos,
    dist_to_target: f32,
    reached: bool,
}

impl Path {
    /// Mirrors `Path(List<Node>, BlockPos, boolean reached)`.
    pub fn new(nodes: Vec<Node>, target: BlockPos, reached: bool) -> Self {
        let dist_to_target = nodes
            .last()
            .map_or(f32::MAX, |end| end.pos.manhattan(target) as f32);
        Self {
            nodes,
            next_node_index: 0,
            target,
            dist_to_target,
            reached,
        }
    }

    pub fn advance(&mut self) {
        self.next_node_index += 1;
    }

    pub fn not_started(&self) -> bool {
        self.next_node_index == 0
    }

    pub fn is_done(&self) -> bool {
        self.next_node_index >= self.nodes.len()
    }

    pub fn end_node(&self) -> Option<&Node> {
        self.nodes.last()
    }

    pub fn node(&self, index: usize) -> Option<&Node> {
        self.nodes.get(index)
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn next_node_index(&self) -> usize {
        self.next_node_index
    }

    pub fn set_next_node_index(&mut self, index: usize) {
        self.next_node_index = index;
    }

    pub fn truncate_nodes(&mut self, len: usize) {
        if self.nodes.len() > len {
            self.nodes.truncate(len);
        }
    }

    pub fn replace_node(&mut self, index: usize, node: Node) {
        if let Some(slot) = self.nodes.get_mut(index) {
            *slot = node;
        }
    }

    pub fn target(&self) -> BlockPos {
        self.target
    }

    pub fn dist_to_target(&self) -> f32 {
        self.dist_to_target
    }

    /// `Path.canReach()`.
    pub fn can_reach(&self) -> bool {
        self.reached
    }

    pub fn next_node(&self) -> Option<&Node> {
        self.nodes.get(self.next_node_index)
    }

    pub fn previous_node(&self) -> Option<&Node> {
        self.next_node_index
            .checked_sub(1)
            .and_then(|i| self.nodes.get(i))
    }

    pub fn next_node_pos(&self) -> Option<BlockPos> {
        self.next_node().map(|n| n.pos)
    }

    /// `Path.getEntityPosAtNode`: `node.x + floor(bbWidth + 1) * 0.5`,
    /// `node.y`, `node.z + floor(bbWidth + 1) * 0.5`.
    pub fn entity_pos_at_node(&self, mob_width: f32, index: usize) -> Option<Vec3> {
        let node = self.nodes.get(index)?;
        let half_offset = (mob_width + 1.0).floor() as f64 * 0.5;
        Some(Vec3::new(
            node.pos.x as f64 + half_offset,
            node.pos.y as f64,
            node.pos.z as f64 + half_offset,
        ))
    }

    pub fn next_entity_pos(&self, mob_width: f32) -> Option<Vec3> {
        self.entity_pos_at_node(mob_width, self.next_node_index)
    }

    /// `Path.sameAs` (ignores `nextNodeIndex`, compares node chains).
    pub fn same_as(&self, other: &Self) -> bool {
        self.nodes == other.nodes
    }

    /// Suggested movement speed along this path (`speedModifier` from `moveTo`).
    pub fn copy(&self) -> Self {
        Self {
            nodes: self.nodes.clone(),
            next_node_index: self.next_node_index,
            target: self.target,
            dist_to_target: self.dist_to_target,
            reached: self.reached,
        }
    }

    /// Returns the next waypoint interpolated between the current entity
    /// position and the next node center, advancing completed nodes.
    ///
    /// `waypoint_tolerance` mirrors `PathNavigation.followThePath`:
    /// `maxDistanceToWaypoint = max(0.75 - width/2, width/2)`.
    /// `vertical_tolerance` mirrors `getMaxVerticalDistanceToWaypoint` (1.0 ground, 0.5 water).
    pub fn traverse(
        &mut self,
        mob_pos: Vec3,
        mob_width: f32,
        speed: f64,
        waypoint_tolerance: f32,
        vertical_tolerance: f32,
    ) -> Option<Vec3> {
        if self.is_done() {
            return None;
        }
        if let Some(next) = self.next_node_pos() {
            let dx = (mob_pos.x - (next.x as f64 + 0.5)).abs();
            let dy = (mob_pos.y - next.y as f64).abs();
            let dz = (mob_pos.z - (next.z as f64 + 0.5)).abs();
            if dx < waypoint_tolerance as f64
                && dz < waypoint_tolerance as f64
                && dy < vertical_tolerance as f64
            {
                self.advance();
            }
        }
        let target = self.next_entity_pos(mob_width)?;
        let dx = target.x - mob_pos.x;
        let dy = target.y - mob_pos.y;
        let dz = target.z - mob_pos.z;
        let dist = (dx * dx + dy * dy + dz * dz).sqrt();
        if dist <= 0.0 {
            self.advance();
            return self.next_entity_pos(mob_width);
        }
        let step = speed.min(dist);
        Some(Vec3::new(
            mob_pos.x + dx * step / dist,
            mob_pos.y + dy * step / dist,
            mob_pos.z + dz * step / dist,
        ))
    }
}
