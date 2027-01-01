#[path = "../common/mod.rs"]
mod common;
use common::*;

/// 全部 1311 个 BlockKind 的放置 + update_shape 冒烟（不 panic）。
#[test]
fn all_kinds_placement_and_shape_update_smoke() {
    let mut world = MemWorld::new();
    // 简单石头地面。
    for x in -1..=1 {
        for z in -1..=1 {
            world.set_name((x, 0, z), "minecraft:stone");
        }
    }
    for kind_index in 0..qexed_block::BLOCK_COUNT {
        let kind =
            BlockKind::from_state_id(qexed_block::generated::BLOCK_FIRST_STATE[kind_index]);
        let state = BlockState(kind.first_state_id());
        let pos = (0, 1, 0);
        if let Some(placed) = state_for_placement(state, &world, pos, &placement_ctx(Facing::Up))
            && can_survive(placed, &world, pos)
        {
            let _ = STATE_NAMES[placed.to_id() as usize];
            // 邻域变化（南格变石头）触发 updateShape，不允许 panic。
            let neighbor = state_by_name("minecraft:stone");
            let _ = update_shape(placed, &world, pos, Facing::South, neighbor);
        }
    }
}
