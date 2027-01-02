//! 26.4.1 `PathFinder` A* search (open-set heap, FUDGING = 1.5 heuristic).

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use crate::generated::tables::FUDGING;
use crate::node_evaluator::{Node, NodeEvaluator, Target};
use crate::path::Path;
use crate::types::BlockPos;

/// Parameters mirroring `PathNavigation.createPath(...)` / `PathFinder.findPath(...)`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct SearchConfig {
    /// `maxDistance` (vanilla `createPath(BlockPos,int)` passes `8.0`).
    pub max_distance: f32,
    /// `reachRange` (vanilla `createPath(BlockPos,int)` passes `1`).
    pub reach_range: i32,
    /// `maxVisitedNodes` (vanilla: `floor(max(followRange, 16) * 16)`).
    pub max_visited_nodes: i32,
    /// `maxVisitedNodesMultiplier` (default `1.0`).
    pub max_visited_nodes_multiplier: f32,
}

impl SearchConfig {
    pub fn vanilla_defaults() -> Self {
        Self {
            max_distance: 8.0,
            reach_range: 1,
            max_visited_nodes: 256,
            max_visited_nodes_multiplier: 1.0,
        }
    }

    pub fn for_mob(follow_range: f64) -> Self {
        let mut cfg = Self::vanilla_defaults();
        cfg.max_distance = follow_range.max(16.0) as f32;
        cfg.max_visited_nodes = (follow_range.max(16.0) * 16.0).floor() as i32;
        cfg
    }
}

/// Deterministic search counters (useful for golden-vector tests).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SearchStats {
    pub expanded: usize,
    pub generated: usize,
    pub max_iterations: usize,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct HeapEntry {
    f: f32,
    pos: BlockPos,
}

impl Eq for HeapEntry {}

impl PartialOrd for HeapEntry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for HeapEntry {
    fn cmp(&self, other: &Self) -> Ordering {
        // Min-heap: lowest f first, then insertion-independent position tie-break.
        other
            .f
            .total_cmp(&self.f)
            .then_with(|| self.pos.cmp(&other.pos))
    }
}

pub struct PathFinder {
    config: SearchConfig,
    stats: SearchStats,
}

impl PathFinder {
    pub fn new(config: SearchConfig) -> Self {
        Self {
            config,
            stats: SearchStats::default(),
        }
    }

    pub fn config(&self) -> SearchConfig {
        self.config
    }

    pub fn set_config(&mut self, config: SearchConfig) {
        self.config = config;
    }

    pub fn stats(&self) -> SearchStats {
        self.stats
    }

    /// Runs 26.4.1 A* over the evaluator's grid and returns the best `Path`,
    /// or `None` when no target can be approached.
    pub fn find_path(
        &mut self,
        evaluator: &mut dyn NodeEvaluator<'_>,
        start: BlockPos,
        targets: &[BlockPos],
    ) -> Option<Path> {
        if targets.is_empty() {
            return None;
        }
        let start_node = evaluator.get_start(start)?;
        let mut target_nodes: Vec<Target> = targets.iter().map(|&p| Target::new(p)).collect();
        let mut open: BinaryHeap<HeapEntry> = BinaryHeap::new();

        let start_h = best_h(&start_node, &mut target_nodes);
        {
            let s = evaluator.state_mut().node(start);
            s.g = 0.0;
            s.h = start_h;
            s.f = start_h;
            s.closed = false;
            s.in_open_set = true;
        }
        open.push(HeapEntry {
            f: start_h,
            pos: start,
        });

        let max_iterations = (self.config.max_visited_nodes as f32
            * self.config.max_distance
            * self.config.max_visited_nodes_multiplier)
            .floor()
            .max(0.0) as usize;
        self.stats = SearchStats {
            expanded: 0,
            generated: 0,
            max_iterations,
        };
        let mut iterations = 0usize;
        let mut neighbors: Vec<Node> = Vec::with_capacity(32);
        let reach_range = self.config.reach_range as f32;
        let max_distance = self.config.max_distance;

        while let Some(entry) = open.pop() {
            iterations += 1;
            if iterations > max_iterations {
                break;
            }
            let current = evaluator.state().nodes.get(&entry.pos).cloned()?;
            if !current.in_open_set || current.f != entry.f {
                continue; // stale heap entry after changeCost
            }
            evaluator.state_mut().node(entry.pos).in_open_set = false;
            evaluator.state_mut().node(entry.pos).closed = true;
            self.stats.expanded += 1;

            let mut reached_all = true;
            for target in &mut target_nodes {
                if current.pos.manhattan(target.pos) as f32 <= reach_range {
                    target.set_reached();
                }
                if !target.reached {
                    reached_all = false;
                }
            }
            if reached_all {
                break;
            }
            if current.distance_to(&Node::new(start.x, start.y, start.z)) >= max_distance {
                continue;
            }

            evaluator.get_neighbors(&current, &mut neighbors);
            for neighbor in &neighbors {
                let step_dist = current.distance_to(neighbor);
                {
                    let n = evaluator.state_mut().node(neighbor.pos);
                    n.walked_distance = current.walked_distance + step_dist;
                }
                let updated = evaluator.state().nodes.get(&neighbor.pos).cloned()?;
                let new_g = current.g + step_dist + updated.cost_malus;
                let in_open = updated.in_open_set;
                if updated.walked_distance < max_distance
                    && (!in_open || new_g < updated.g)
                    && !updated.closed
                {
                    let h = best_h(&updated, &mut target_nodes) * FUDGING;
                    let f = new_g + h;
                    {
                        let n = evaluator.state_mut().node(neighbor.pos);
                        n.came_from = Some(current.pos);
                        n.g = new_g;
                        n.h = h;
                        n.f = f;
                        n.in_open_set = true;
                    }
                    open.push(HeapEntry {
                        f,
                        pos: updated.pos,
                    });
                    self.stats.generated += 1;
                }
            }
        }

        // Reconstruct best reached path by node count; unreached by distToTarget then node count.
        let reached: Vec<&Target> = target_nodes.iter().filter(|t| t.reached).collect();
        let mut best: Option<Path> = None;
        if !reached.is_empty() {
            for target in reached {
                let Some(best_node) = target.best_node else {
                    continue;
                };
                let path = reconstruct(evaluator, best_node, target.pos, true);
                let better = best.as_ref().is_none_or(|p| path.node_count() < p.node_count());
                if better {
                    best = Some(path);
                }
            }
        } else {
            for target in &target_nodes {
                let Some(best_node) = target.best_node else {
                    continue;
                };
                let path = reconstruct(evaluator, best_node, target.pos, false);
                let better = best.as_ref().is_none_or(|p| {
                    path.dist_to_target().total_cmp(&p.dist_to_target()).is_lt()
                        || (path.dist_to_target() == p.dist_to_target()
                            && path.node_count() < p.node_count())
                });
                if better {
                    best = Some(path);
                }
            }
        }
        best
    }

    /// Like [`Self::find_path`], but returns `None` unless the target was reached
    /// (`Path.canReach()`). Useful for callers that require a fully reachable path.
    pub fn find_reachable_path(
        &mut self,
        evaluator: &mut dyn NodeEvaluator<'_>,
        start: BlockPos,
        targets: &[BlockPos],
    ) -> Option<Path> {
        self.find_path(evaluator, start, targets)
            .filter(Path::can_reach)
    }
}

fn best_h(node: &Node, targets: &mut [Target]) -> f32 {
    let mut best = f32::MAX;
    for target in targets.iter_mut() {
        let d = node.pos.distance_to(target.pos);
        target.update_best(d, node.pos);
        best = best.min(d);
    }
    best
}

fn reconstruct(
    evaluator: &dyn NodeEvaluator<'_>,
    best_node: BlockPos,
    target_pos: BlockPos,
    reached: bool,
) -> Path {
    let mut nodes = Vec::new();
    let mut cur = Some(best_node);
    while let Some(pos) = cur {
        let Some(node) = evaluator.state().nodes.get(&pos) else {
            break;
        };
        nodes.insert(0, node.clone());
        cur = node.came_from;
    }
    Path::new(nodes, target_pos, reached)
}
