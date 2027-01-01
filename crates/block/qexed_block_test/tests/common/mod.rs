//! L1 方块测试共享夹具：`HashMap` 内存世界与放置上下文助手。
#![allow(dead_code, unused_imports)]
//!
//! This crate exists because `qexed_block` is a dependency-free leaf: its
//! own `dev-dependencies` cannot depend on `qexed_world` without forming a
//! cycle (`qexed_world -> qexed_block`). Behaviour tests that need a world
//! live here instead.
//!
//! The reference scenario (user-facing example): place a block at (0,0,0),
//! then (0,1,0), then (0,1,1) and verify that (0,1,0) is correctly updated
//! by the placement at (0,1,1) — for connection-type blocks such as
//! `redstone_wire`, fences, walls, glass panes, stairs, etc.

use std::collections::HashMap;

pub use qexed_block::behavior::placement::{
    can_survive, state_for_placement, update_shape, PlacementContext,
};
pub use qexed_block::generated::Facing;
pub use qexed_block::traits::BlockWorldView;
pub use qexed_block::{BlockKind, BlockState, STATE_NAMES};

// ---------------------------------------------------------------------------
// In-memory world view (no TCP, no chunk engine)
// ---------------------------------------------------------------------------

/// Tiny `HashMap`-backed world implementing `BlockWorldView`.
#[derive(Default)]
pub struct MemWorld {
    pub blocks: HashMap<(i32, i32, i32), u32>,
}

impl MemWorld {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&mut self, pos: (i32, i32, i32), state: BlockState) {
        self.blocks.insert(pos, state.to_id());
    }

    pub fn set_name(&mut self, pos: (i32, i32, i32), name: &str) {
        let id = STATE_NAMES
            .iter()
            .position(|&n| n == name)
            .expect("unknown state name");
        self.blocks.insert(pos, id as u32);
    }

    pub fn name_at(&self, pos: (i32, i32, i32)) -> String {
        self.blocks
            .get(&pos)
            .and_then(|&id| STATE_NAMES.get(id as usize))
            .map(|s| (*s).to_string())
            .unwrap_or_else(|| "minecraft:air".to_string())
    }
}

impl BlockWorldView for MemWorld {
    fn get_state(&self, pos: (i32, i32, i32)) -> u32 {
        self.blocks.get(&pos).copied().unwrap_or(0)
    }
    fn set_state(
        &mut self,
        pos: (i32, i32, i32),
        state: u32,
        _flags: qexed_block::UpdateFlags,
    ) -> bool {
        self.blocks.insert(pos, state)
            .is_none_or(|prev| prev != state)
    }
    fn schedule_tick(&mut self, _pos: (i32, i32, i32), _delay: u32) {}
}

pub fn placement_ctx(face: Facing) -> PlacementContext {
    PlacementContext::new(face, Facing::North)
}

pub fn state_by_name(name: &str) -> BlockState {
    let idx = STATE_NAMES
        .iter()
        .position(|&n| n == name)
        .unwrap_or_else(|| panic!("unknown state {name}"));
    BlockState(idx as u32)
}

pub fn assert_contains(state_name: &str, needle: &str) {
    assert!(
        state_name.contains(needle),
        "`{state_name}` must contain `{needle}`"
    );
}
