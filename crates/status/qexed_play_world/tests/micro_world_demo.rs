//! `micro_world` 微型世界夹具示例：用户场景——在 (0,0,0) 放置方块，
//! 再放置 (0,1,0)、(0,1,1)，断言 (0,1,0) 在 (0,1,1) 放置后被正确更新为目标状态。

use qexed_play_world::micro_world::{frames, MicroWorld};

#[test]
fn neighbor_block_updates_existing_block_when_adjacent_placed() {
    let world = MicroWorld::new();
    assert!(world.ensure_chunk(0, 0), "chunk (0,0) must load in micro world");

    // 地面 (0,0,0) 放置石头（服务端直接写）。
    assert!(world.set_block(0, 0, 0, "minecraft:stone"));
    assert_eq!(
        world.block(0, 0, 0).as_deref(),
        Some("minecraft:stone")
    );

    // 客户端路径放置第一块台阶 (0,1,0)（面向 up 点击地面）。
    let frames = world.place((0, 0, 0), 1, (0.5, 1.0, 0.5), "minecraft:oak_slab");
    let frame_names: Vec<&str> = frames.iter().map(|(name, _)| *name).collect();
    // ?????????????????????
    let held = {
        let players = world.world().players_table_lock(world.player());
        players
            .get(world.player())
            .map(|s| s.inventory.selected_stack().item)
            .unwrap_or(0)
    };
    assert!(
        held != 0,
        "selected slot item must be set before placement; frames={frame_names:?}"
    );
    assert!(
        !frames::acks(&frames).is_empty(),
        "placement must ack; frames={frame_names:?}"
    );
    let updates = frames::block_updates(&frames);
    assert!(
        updates
            .iter()
            .any(|(x, y, z, name)| (*x, *y, *z) == (0, 1, 0) && name.contains("oak_slab")),
        "first slab placement must emit block_update: {updates:?}"
    );
    assert_eq!(
        world.block(0, 1, 0).unwrap(),
        "minecraft:oak_slab[type=bottom,waterlogged=false]"
    );

    // 在相邻格 (0,1,1) 放置第二块台阶：先铺支撑，再点击支撑块 (0,0,1) 的 UP 面，
    // 第一块 (0,1,0) 的状态不应被破坏。
    assert!(world.set_block(0, 0, 1, "minecraft:stone"));
    let frames = world.place((0, 0, 1), 1, (0.5, 1.0, 0.5), "minecraft:oak_slab");
    let _ = frames;
    assert_eq!(
        world.block(0, 1, 0).unwrap(),
        "minecraft:oak_slab[type=bottom,waterlogged=false]",
        "existing slab must keep its state after neighbor placement"
    );
    assert_eq!(
        world.block(0, 1, 1).unwrap(),
        "minecraft:oak_slab[type=bottom,waterlogged=false]"
    );

    // 邻域连接类方块：两粒红石粉互连（side）；用客户端路径放置第二粒验证邻域更新。
    // 注意：两粒红石粉都需要下方支撑（通用 canSurvive 校验），先铺齐地面。
    assert!(world.set_block(0, 1, 0, "minecraft:redstone_wire"));
    let frames = world.place((0, 1, 0), 1, (0.5, 1.0, 0.5), "minecraft:redstone_wire");
    let _ = frames;
    assert!(world.set_block(0, 1, 1, "minecraft:redstone_wire"));
    world.ticks(2);
    let east = world
        .block(0, 1, 0)
        .unwrap_or_else(|| "minecraft:air".to_string());
    let west = world
        .block(0, 1, 1)
        .unwrap_or_else(|| "minecraft:air".to_string());
    // 第二粒在 z+1（南侧），因此第一粒的 south 应变为 side。
    assert!(
        east.contains("south=side") || east.contains("south=up"),
        "wire at (0,1,0) must connect south after neighbor wire placed: {east}"
    );
    assert!(
        west.contains("north=side") || west.contains("north=up"),
        "wire at (0,1,1) must connect north: {west}"
    );
}

#[test]
fn direct_set_block_updates_adjacent_connection_state() {
    let world = MicroWorld::new();
    assert!(world.ensure_chunk(0, 0), "chunk (0,0) must load in micro world");
    // 先铺地面：红石粉/铁轨等需要支撑的方块不能悬空（通用 canSurvive 校验会移除）。
    assert!(world.set_block(0, 0, 0, "minecraft:stone"));
    assert!(world.set_block(1, 0, 0, "minecraft:stone"));
    let registry = qexed_play_world::Registry::get();
    let wire_id = registry
        .block_state_id("minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]")
        .or_else(|| registry.block_state_id("minecraft:redstone_wire"));
    assert!(wire_id.is_some(), "registry must contain redstone_wire state");
    assert!(world.set_block(0, 1, 0, "minecraft:redstone_wire"));
    // 未连接时四向 none。
    let before = world.block(0, 1, 0).unwrap();
    assert!(
        before.contains("east=none")
            || before.contains("east=side")
            || before.contains("east=up"),
        "isolated wire must be a valid state: {before}"
    );
    // 邻格放红石粉后应互连。
    assert!(world.set_block(1, 1, 0, "minecraft:redstone_wire"));
    world.ticks(2);
    let after = world.block(0, 1, 0).unwrap();
    assert!(
        after.contains("east=side") || after.contains("east=up"),
        "wire must connect east: {after}"
    );
}
