//! 已实现全部方块（1311 BlockKind / 37,840 方块状态）的回归测试脚本。
//!
//! 由 `qexed_test_world_editer` 的 `.rs` 结构可直接 include! 到此套件；
//! 本文件穷举所有状态与方块族，校验生成数据、形状、碰撞与行为层不 panic。

use qexed_block::behavior::placement::{can_survive, state_for_placement, update_shape, PlacementContext};
use qexed_block::generated::{BLOCK_FIRST_STATE, Facing};
use qexed_block::traits::BlockWorldView;
use qexed_block::{BlockKind, BlockState, STATE_COUNT, STATE_NAMES};
use std::collections::HashMap;

#[derive(Default)]
struct MemWorld {
    blocks: HashMap<(i32, i32, i32), u32>,
}

impl MemWorld {
    fn set(&mut self, pos: (i32, i32, i32), state: BlockState) {
        self.blocks.insert(pos, state.to_id());
    }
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

#[test]
fn all_37840_states_have_canonical_names_shapes_and_collision() {
    assert_eq!(STATE_NAMES.len(), STATE_COUNT);
    for id in 0..STATE_COUNT {
        let name = STATE_NAMES[id];
        assert!(name.starts_with("minecraft:"), "state {id} bad name {name}");
        let state = BlockState(id as u32);
        assert_eq!(state.to_id() as usize, id);
        let _ = qexed_block::generated::shapes::shape_boxes(id as u32);
        let _ = qexed_block::generated::shapes::collision_shape_boxes(id as u32);
    }
}

#[test]
fn all_block_kinds_placement_survival_and_neighbor_update_are_panic_free() {
    let mut world = MemWorld::default();
    let stone = BlockState(
        STATE_NAMES
            .iter()
            .position(|&n| n == "minecraft:stone")
            .expect("stone state") as u32,
    );
    for x in -1..=1 {
        for z in -1..=1 {
            world.set((x, 0, z), stone);
        }
    }
    let ctx = PlacementContext::new(Facing::Up, Facing::North);
    for kind_index in 0..qexed_block::BLOCK_COUNT {
        let kind = BlockKind::from_state_id(BLOCK_FIRST_STATE[kind_index]);
        let state = BlockState(kind.first_state_id());
        if let Some(placed) = state_for_placement(state, &world, (0, 1, 0), &ctx)
            && can_survive(placed, &world, (0, 1, 0))
        {
            let _ = STATE_NAMES[placed.to_id() as usize];
            let _ = update_shape(placed, &world, (0, 1, 0), Facing::South, stone);
        }
    }
}
