//! 以玩家身份放置方块 + 设置玩家放置面（yaw/pitch）测试。

use qexed_play_world::micro_plugins::MicroPluginSet;
use qexed_play_world::micro_world::{frames, MicroWorld};

#[test]
fn main_player_facing_controls_oriented_block_placement() {
    let world = MicroWorld::with_plugins(MicroPluginSet::all());
    world.place_structure_strict((0, 0, 0), (15, 70, 15), |w| {
        assert!(w.set_block(8, 63, 8, "minecraft:stone"));
    });

    // yaw=0 → south；yaw=180 → north。
    let f1 = world.place_with_facing(
        (8, 63, 8),
        1,
        (0.5, 1.0, 0.5),
        "minecraft:oak_stairs",
        0.0,
        0.0,
    );
    let a = world.block(8, 64, 8).unwrap();
    assert!(a.contains("facing=south"), "yaw=0 must place south-facing stairs: {a}");
    assert!(!frames::acks(&f1).is_empty());

    // 清空第一块再以 yaw=180 重放，避免点击已放置台阶导致目标格上移。
    assert!(world.set_block(8, 64, 8, "minecraft:air"));
    let f2 = world.place_with_facing(
        (8, 63, 8),
        1,
        (0.5, 1.0, 0.5),
        "minecraft:oak_stairs",
        180.0,
        0.0,
    );
    let b = world.block(8, 64, 8).unwrap();
    assert!(b.contains("facing=north"), "yaw=180 must change facing: {b}");
    assert!(!frames::acks(&f2).is_empty());
}

#[test]
fn virtual_player_places_as_identity_with_facing_override() {
    let world = MicroWorld::with_plugins(MicroPluginSet::all());
    world.place_structure_strict((0, 0, 0), (15, 70, 15), |w| {
        assert!(w.set_block(8, 63, 8, "minecraft:stone"));
    });
    let alice = world.spawn_player("Alice");
    world.set_player_position_for(&alice, (8.5, 64.0, 6.5));

    let placed = world.place_as(
        &alice,
        (8, 63, 8),
        1,
        (0.5, 1.0, 0.5),
        "minecraft:oak_door",
        Some((90.0, 0.0)), // yaw=90 → west
    );
    let lower = world.block(8, 64, 8).unwrap();
    let upper = world.block(8, 65, 8).unwrap();
    assert!(lower.contains("minecraft:oak_door"), "door lower half: {lower}");
    assert!(upper.contains("minecraft:oak_door"), "door upper half: {upper}");
    assert!(lower.contains("facing=west"), "player facing must set door orientation: {lower}");
    assert!(!frames::acks(&placed).is_empty(), "placement must be acked to the acting player");
    // 主玩家背包未被改动，证明是以虚拟玩家身份放置。
    let main_held = {
        let players = world.world().players_table_lock(world.player());
        players.get(world.player()).map(|s| s.inventory.selected_stack().item).unwrap_or(0)
    };
    assert_eq!(main_held, 0);
    let _ = world.player_snapshot(&alice);
}
