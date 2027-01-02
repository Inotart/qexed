//! Deterministic in-memory `PathWorldView` implementations for tests and wiring.

use std::collections::BTreeMap;

use qexed_block::generated::{BLOCK_FIRST_STATE, BLOCK_NAMES, STATE_COUNT};

use crate::types::{BlockPos, PathWorldView};

/// Looks up the first block state ID of a 26.4.1 block registry name.
pub fn state_by_name(name: &str) -> Option<u32> {
    BLOCK_NAMES
        .iter()
        .position(|&n| n == name)
        .map(|i| BLOCK_FIRST_STATE[i])
}

/// Sparse deterministic block world: unspecified positions are air (`0`).
#[derive(Clone, PartialEq, Debug)]
pub struct GridWorld {
    states: BTreeMap<(i32, i32, i32), u32>,
    min_y: i32,
    max_y: i32,
    sea_level: i32,
}

impl GridWorld {
    pub fn new() -> Self {
        Self {
            states: BTreeMap::new(),
            min_y: -64,
            max_y: 319,
            sea_level: 63,
        }
    }

    pub fn with_bounds(min_y: i32, max_y: i32, sea_level: i32) -> Self {
        let mut w = Self::new();
        w.min_y = min_y;
        w.max_y = max_y;
        w.sea_level = sea_level;
        w
    }

    pub fn set_state(&mut self, pos: BlockPos, state_id: u32) {
        assert!(state_id < STATE_COUNT as u32, "invalid 26.4.1 block state id {state_id}");
        if state_id == 0 {
            self.states.remove(&(pos.x, pos.y, pos.z));
        } else {
            self.states.insert((pos.x, pos.y, pos.z), state_id);
        }
    }

    pub fn set(&mut self, pos: BlockPos, name: &str) {
        self.set_state(pos, state_by_name(name).expect("unknown 26.4.1 block name"));
    }

    /// Fills an axis-aligned box (inclusive) with one block state.
    pub fn fill(&mut self, from: BlockPos, to: BlockPos, state_id: u32) {
        for y in from.y..=to.y {
            for z in from.z..=to.z {
                for x in from.x..=to.x {
                    self.set_state(BlockPos::new(x, y, z), state_id);
                }
            }
        }
    }

    pub fn fill_name(&mut self, from: BlockPos, to: BlockPos, name: &str) {
        self.fill(from, to, state_by_name(name).expect("unknown 26.4.1 block name"));
    }
}

impl Default for GridWorld {
    fn default() -> Self {
        Self::new()
    }
}

impl PathWorldView for GridWorld {
    fn state_id(&self, pos: BlockPos) -> u32 {
        self.states.get(&(pos.x, pos.y, pos.z)).copied().unwrap_or(0)
    }

    fn min_y(&self) -> i32 {
        self.min_y
    }

    fn max_y(&self) -> i32 {
        self.max_y
    }

    fn sea_level(&self) -> i32 {
        self.sea_level
    }
}
