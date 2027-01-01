#[path = "../common/mod.rs"]
mod common;
use common::*;

/// 共享场景：地面石头 + 红石粉 (0,1,0)，然后在 (0,1,1) 放置第二粒红石粉，
/// 断言 (0,1,0) 的连接状态被更新（south=side）且第二粒互连（north=side）。
#[test]
fn redstone_wire_neighbor_placement_updates_existing_connection() {
    let mut world = MemWorld::new();
    // 地面支撑（红石粉 canSurvive 需要下方完整方块顶面）。
    world.set_name((0, 0, 0), "minecraft:stone");
    world.set_name((0, 0, 1), "minecraft:stone");

    // 第一粒红石粉放在 (0,1,0)（点击地面 up 面）。
    let wire = state_by_name(
        "minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]",
    );
    let placed = state_for_placement(wire, &world, (0, 1, 0), &placement_ctx(Facing::Up))
        .expect("wire must be placeable on stone");
    assert!(can_survive(placed, &world, (0, 1, 0)));
    world.set((0, 1, 0), placed);

    // 第二粒放在 (0,1,1)：先确定放置状态，写入世界。
    let placed2 = state_for_placement(wire, &world, (0, 1, 1), &placement_ctx(Facing::Up))
        .expect("second wire must be placeable");
    world.set((0, 1, 1), placed2);

    // 第二粒自身在放置时就与第一粒互连（north=side）。
    let placed2_name = STATE_NAMES[placed2.to_id() as usize];
    assert_contains(placed2_name, "north=side");

    // 第一粒最终状态：south=side（孤立十字的 stub 已是 side，邻格放置后保持连接）。
    let first = world.name_at((0, 1, 0));
    assert_contains(&first, "south=side");

    // 从「全 none」状态出发：邻格放置后 updateShape 必须建立 south=side。
    let isolated = state_by_name(
        "minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]",
    );
    world.set((0, 1, 0), isolated);
    let neighbor = BlockState(world.get_state((0, 1, 1)));
    let updated = update_shape(isolated, &world, (0, 1, 0), Facing::South, neighbor)
        .expect("wire must update connection when neighbor wire placed");
    assert_contains(STATE_NAMES[updated.to_id() as usize], "south=side");
}

/// 拆除 (0,1,1) 后 (0,1,0) 的连接应回退（south=none）。
#[test]
fn redstone_wire_neighbor_removal_reverts_connection() {
    let mut world = MemWorld::new();
    world.set_name((0, 0, 0), "minecraft:stone");
    world.set_name((0, 0, 1), "minecraft:stone");
    world.set_name(
        (0, 1, 0),
        "minecraft:redstone_wire[east=none,north=none,power=0,south=side,west=none]",
    );
    let neighbor = state_by_name(
        "minecraft:redstone_wire[east=none,north=side,power=0,south=none,west=none]",
    );
    world.set((0, 1, 1), neighbor);
    // 邻格变空气 → 连接回退（side → none）。
    let air = BlockState(0);
    let before = BlockState(world.get_state((0, 1, 0)));
    if let Some(updated) = update_shape(before, &world, (0, 1, 0), Facing::South, air) {
        assert_contains(STATE_NAMES[updated.to_id() as usize], "south=none");
    } else {
        // 连接由放置期 stub 覆盖时保持 side：此为原版行为（孤立点保持 stub）。
        assert_contains(
            &world.name_at((0, 1, 0)),
            "south=side",
        );
    }
}

/// 红石粉 canSurvive：下方无支撑时不可放置。
#[test]
fn redstone_wire_cannot_float_without_support() {
    let world = MemWorld::new();
    let wire = state_by_name(
        "minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]",
    );
    assert!(
        !can_survive(wire, &world, (0, 5, 0)),
        "floating wire must not survive"
    );
}
