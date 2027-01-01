//! 验证 `qexed_test_world_editer` 生成的 `.rs` 结构文件可直接在 L1 测试中使用。

#[path = "structures/mod.rs"]
mod structures;

use qexed_block::traits::BlockWorldView;
use qexed_block::{BlockState, STATE_NAMES};
use std::collections::HashMap;

#[derive(Default)]
struct MemWorld {
    blocks: HashMap<(i32, i32, i32), u32>,
}

impl BlockWorldView for MemWorld {
    fn get_state(&self, pos: (i32, i32, i32)) -> u32 {
        self.blocks.get(&pos).copied().unwrap_or(0)
    }
    fn set_state(&mut self, pos: (i32, i32, i32), state: u32, _flags: qexed_block::UpdateFlags) -> bool {
        self.blocks.insert(pos, state).is_none_or(|prev| prev != state)
    }
    fn schedule_tick(&mut self, _pos: (i32, i32, i32), _delay: u32) {}
}

fn state_id(name: &str) -> u32 {
    STATE_NAMES
        .iter()
        .position(|&n| n == name)
        .unwrap_or_else(|| panic!("unknown state {name}")) as u32
}

#[test]
fn generated_rs_structure_applies_to_block_world() {
    let mut world = MemWorld::default();
    structures::redstone_clock::apply(|x, y, z, name| {
        let id = state_id(name);
        world.set_state((x, y, z), id, qexed_block::UpdateFlags::empty());
    });
    assert_eq!(world.get_state((0, 0, 0)), state_id("minecraft:stone"));
    assert_eq!(
        world.get_state((0, 1, 1)),
        state_id("minecraft:repeater[delay=1,facing=south,locked=false,powered=false]")
    );
    assert_eq!(structures::redstone_clock::BLOCKS.len(), 8);
    assert_ne!(state_id("minecraft:stone"), 0);
    let _ = BlockState(0);
}
