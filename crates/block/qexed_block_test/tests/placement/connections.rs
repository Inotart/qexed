#[path = "../common/mod.rs"]
mod common;
use common::*;

/// 栅栏互连与拆除回退（连接类方块通用语义抽查）。
#[test]
fn fence_connections_follow_neighbor_updates() {
    let mut world = MemWorld::new();
    let empty = "minecraft:oak_fence[east=false,north=false,south=false,waterlogged=false,west=false]";
    world.set_name((0, 0, 0), "minecraft:stone");
    world.set_name((0, 0, 1), "minecraft:stone");
    world.set_name((0, 1, 0), empty);

    // 南侧放第二根栅栏 → 第一根 south=true。
    world.set_name((0, 1, 1), empty);
    let neighbor = BlockState(world.get_state((0, 1, 1)));
    let updated = update_shape(
        BlockState(world.get_state((0, 1, 0))),
        &world,
        (0, 1, 0),
        Facing::South,
        neighbor,
    )
    .expect("fence must update connection");
    assert_contains(STATE_NAMES[updated.to_id() as usize], "south=true");

    // 拆除南侧（先真正移除 (0,1,1)，再向第一根投递 air 邻格变化）→ 回退 false。
    world.blocks.remove(&(0, 1, 1));
    let reverted = update_shape(updated, &world, (0, 1, 0), Facing::South, BlockState(0))
        .expect("fence must revert connection");
    assert_contains(STATE_NAMES[reverted.to_id() as usize], "south=false");
}

/// 玻璃板互连（pane 家族）。
#[test]
fn glass_pane_connections_follow_neighbor_updates() {
    let mut world = MemWorld::new();
    let empty = "minecraft:glass_pane[east=false,north=false,south=false,waterlogged=false,west=false]";
    world.set_name((0, 1, 0), empty);
    world.set_name((0, 1, 1), empty);
    let neighbor = BlockState(world.get_state((0, 1, 1)));
    let updated = update_shape(
        BlockState(world.get_state((0, 1, 0))),
        &world,
        (0, 1, 0),
        Facing::South,
        neighbor,
    )
    .expect("pane must update connection");
    assert_contains(STATE_NAMES[updated.to_id() as usize], "south=true");
}
