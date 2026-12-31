//! 26.4.1 方块放置朝向与液体目标替换整合测试（协议 779）。
//!
//! 覆盖拉杆、火把、红石火把、木/石按钮、楼梯、台阶、原木、活板门，
//! 以及水/岩浆（源与流动）目标被有碰撞方块替换、空气正常、固体拒绝。

use std::path::PathBuf;

use bytes::BytesMut;
use qexed_play_world::codec::{
    PACKET_BLOCK_UPDATE, SERVERBOUND_CHANGE_GAME_MODE, SERVERBOUND_MOVE_PLAYER_ROT,
    SERVERBOUND_SET_CREATIVE_MODE_SLOT, SERVERBOUND_USE_ITEM_ON, pack_block_pos, read_varint,
    write_varint,
};
use qexed_play_world::{PlayWorld, Registry};
use qexed_plugin::{PluginManager, StaticLoader};
use qexed_world_plugin::VanillaWorldPlugin;

const SUPPORT: (i32, i32, i32) = (4, 100, 4);

fn test_root(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qexed_placement_orientation_{}_{}",
        name,
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn manager_with_vanilla(name: &str) -> PluginManager {
    let root = test_root(name);
    let loader = StaticLoader::new();
    loader
        .register_builtin(VanillaWorldPlugin::manifest(), || {
            Box::new(VanillaWorldPlugin::new())
        })
        .expect("valid builtin manifest");
    let mut manager = PluginManager::new(root.clone());
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&root.join("plugins")).clone();
    assert!(!report.has_errors(), "unexpected failures: {:?}", report.failures);
    manager
}

fn frame(id: i32, body: &[u8]) -> BytesMut {
    let mut out = Vec::with_capacity(body.len() + 5);
    write_varint(&mut out, id);
    out.extend_from_slice(body);
    BytesMut::from(&out[..])
}

fn change_game_mode(mode: i32) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, mode);
    frame(SERVERBOUND_CHANGE_GAME_MODE, &body)
}

fn set_held(world: &PlayWorld, uuid: &uuid::Uuid, item_name: &str) {
    let item = Registry::get()
        .item_id(item_name)
        .unwrap_or_else(|| panic!("missing item {item_name}"));
    let mut body = Vec::new();
    body.extend_from_slice(&36_i16.to_be_bytes()); // hotbar slot 0
    write_varint(&mut body, 1);
    write_varint(&mut body, item as i32);
    write_varint(&mut body, 0); // added components
    write_varint(&mut body, 0); // removed components
    let _ = world.handle_inbound_for(uuid, &frame(SERVERBOUND_SET_CREATIVE_MODE_SLOT, &body));
}

fn set_rotation(world: &PlayWorld, uuid: &uuid::Uuid, yaw: f32, pitch: f32) {
    let mut body = Vec::new();
    body.extend_from_slice(&yaw.to_bits().to_be_bytes());
    body.extend_from_slice(&pitch.to_bits().to_be_bytes());
    body.push(1); // onGround
    let _ = world.handle_inbound_for(uuid, &frame(SERVERBOUND_MOVE_PLAYER_ROT, &body));
}

fn use_item_on(
    world: &PlayWorld,
    uuid: &uuid::Uuid,
    clicked: (i32, i32, i32),
    direction: u8,
    hit: (f32, f32, f32),
    sequence: i32,
) -> Vec<(&'static str, Vec<u8>)> {
    let mut body = Vec::new();
    write_varint(&mut body, 0); // main hand
    body.extend_from_slice(&pack_block_pos(clicked.0, clicked.1, clicked.2).to_be_bytes());
    body.push(direction);
    for value in [hit.0, hit.1, hit.2] {
        body.extend_from_slice(&value.to_bits().to_be_bytes());
    }
    body.push(0); // inside
    body.push(0); // world border hit
    write_varint(&mut body, sequence);
    world.handle_inbound_for(uuid, &frame(SERVERBOUND_USE_ITEM_ON, &body))
}

fn state_name(world: &PlayWorld, pos: (i32, i32, i32)) -> String {
    world
        .get_block(pos.0, pos.1, pos.2)
        .and_then(|id| Registry::get().block_state_name(id))
        .map(str::to_string)
        .unwrap_or_else(|| panic!("missing block at {pos:?}"))
}

fn state_id(name: &str) -> u32 {
    Registry::get()
        .block_state_id(name)
        .unwrap_or_else(|| panic!("missing state {name}"))
}

fn push_block_update_state(
    frames: &[(&'static str, Vec<u8>)],
    pos: (i32, i32, i32),
) -> Option<u32> {
    let packed = pack_block_pos(pos.0, pos.1, pos.2).to_be_bytes();
    frames.iter().find_map(|(name, payload)| {
        if *name != PACKET_BLOCK_UPDATE || payload.len() < 9 || payload[..8] != packed {
            return None;
        }
        let mut cursor = 8;
        read_varint(payload, &mut cursor).map(|value| value as u32)
    })
}

fn reset_around_support(world: &PlayWorld) {
    let air = state_id("minecraft:air");
    world.set_block(SUPPORT.0, SUPPORT.1, SUPPORT.2, state_id("minecraft:stone"));
    for (dx, dy, dz) in [
        (0, 1, 0),
        (0, -1, 0),
        (1, 0, 0),
        (-1, 0, 0),
        (0, 0, 1),
        (0, 0, -1),
    ] {
        world.set_block(
            SUPPORT.0 + dx,
            SUPPORT.1 + dy,
            SUPPORT.2 + dz,
            air,
        );
    }
}

fn target_for(direction: u8) -> (i32, i32, i32) {
    let (dx, dy, dz) = match direction {
        0 => (0, -1, 0),
        1 => (0, 1, 0),
        2 => (0, 0, -1),
        3 => (0, 0, 1),
        4 => (-1, 0, 0),
        _ => (1, 0, 0),
    };
    (SUPPORT.0 + dx, SUPPORT.1 + dy, SUPPORT.2 + dz)
}

#[allow(clippy::too_many_arguments)]
fn place_item(
    world: &PlayWorld,
    uuid: &uuid::Uuid,
    item: &str,
    direction: u8,
    hit: (f32, f32, f32),
    yaw: f32,
    pitch: f32,
    sequence: i32,
) -> (String, Vec<(&'static str, Vec<u8>)>) {
    set_held(world, uuid, item);
    set_rotation(world, uuid, yaw, pitch);
    let frames = use_item_on(world, uuid, SUPPORT, direction, hit, sequence);
    let target = target_for(direction);
    (state_name(world, target), frames)
}

fn spawn_world(name: &str, uuid: uuid::Uuid) -> std::sync::Arc<PlayWorld> {
    let manager = manager_with_vanilla(name);
    let world = PlayWorld::with_save_dir(manager.core(), 0, None);
    let _ = world.spawn_frames_for(&uuid, "Alice");
    let _ = world.handle_inbound_for(&uuid, &change_game_mode(1));
    reset_around_support(&world);
    world
}

#[test]
fn placement_orientation_matches_vanilla_for_required_families() {
    let alice = uuid::Uuid::from_u128(0x101);
    let world = spawn_world("families", alice);
    let mut seq = 1_i32;

    // 拉杆：顶面 → floor，facing=玩家水平朝向；侧面 → wall/facing=点击面；底面 → ceiling。
    reset_around_support(&world);
    let (name, _) = place_item(
        &world,
        &alice,
        "minecraft:lever",
        1,
        (0.5, 1.0, 0.5),
        0.0,
        90.0,
        seq,
    );
    seq += 1;
    assert_eq!(name, "minecraft:lever[face=floor,facing=south,powered=false]");

    for (direction, facing) in [(5, "east"), (4, "west"), (2, "north"), (3, "south")] {
        reset_around_support(&world);
        let (name, _) = place_item(
            &world,
            &alice,
            "minecraft:lever",
            direction,
            (0.5, 0.5, 0.5),
            180.0,
            0.0,
            seq,
        );
        seq += 1;
        assert_eq!(
            name,
            format!("minecraft:lever[face=wall,facing={facing},powered=false]"),
            "lever side {facing}"
        );
    }

    reset_around_support(&world);
    let (name, _) = place_item(
        &world,
        &alice,
        "minecraft:lever",
        0,
        (0.5, 0.0, 0.5),
        0.0,
        -90.0,
        seq,
    );
    seq += 1;
    assert_eq!(name, "minecraft:lever[face=ceiling,facing=south,powered=false]");

    // 火把 / 红石火把：顶面→落地变体；侧面→墙挂变体；底面→不可放置。
    reset_around_support(&world);
    let (name, _) = place_item(
        &world,
        &alice,
        "minecraft:torch",
        1,
        (0.5, 1.0, 0.5),
        0.0,
        90.0,
        seq,
    );
    seq += 1;
    assert_eq!(name, "minecraft:torch");

    reset_around_support(&world);
    let (name, _) = place_item(
        &world,
        &alice,
        "minecraft:torch",
        5,
        (1.0, 0.5, 0.5),
        0.0,
        0.0,
        seq,
    );
    seq += 1;
    assert_eq!(name, "minecraft:wall_torch[facing=east]");

    reset_around_support(&world);
    let (name, _) = place_item(
        &world,
        &alice,
        "minecraft:redstone_torch",
        1,
        (0.5, 1.0, 0.5),
        0.0,
        90.0,
        seq,
    );
    seq += 1;
    assert_eq!(name, "minecraft:redstone_torch[lit=true]");

    reset_around_support(&world);
    let (name, _) = place_item(
        &world,
        &alice,
        "minecraft:redstone_torch",
        2,
        (0.5, 0.5, 0.0),
        0.0,
        0.0,
        seq,
    );
    seq += 1;
    assert_eq!(
        name,
        "minecraft:redstone_wall_torch[facing=north,lit=true]"
    );

    reset_around_support(&world);
    let (name, _) = place_item(
        &world,
        &alice,
        "minecraft:torch",
        0,
        (0.5, 0.0, 0.5),
        0.0,
        -90.0,
        seq,
    );
    seq += 1;
    assert_eq!(name, "minecraft:air", "torch cannot be placed on ceiling without support");

    // 木/石按钮：与拉杆同族。
    reset_around_support(&world);
    let (name, _) = place_item(
        &world,
        &alice,
        "minecraft:oak_button",
        1,
        (0.5, 1.0, 0.5),
        0.0,
        90.0,
        seq,
    );
    seq += 1;
    assert_eq!(
        name,
        "minecraft:oak_button[face=floor,facing=south,powered=false]"
    );

    reset_around_support(&world);
    let (name, _) = place_item(
        &world,
        &alice,
        "minecraft:stone_button",
        5,
        (1.0, 0.5, 0.5),
        0.0,
        0.0,
        seq,
    );
    seq += 1;
    assert_eq!(
        name,
        "minecraft:stone_button[face=wall,facing=east,powered=false]"
    );

    // 楼梯：facing=玩家水平朝向；half 由点击面/hit_y 决定；shape=straight。
    reset_around_support(&world);
    let (name, _) = place_item(
        &world,
        &alice,
        "minecraft:oak_stairs",
        1,
        (0.5, 1.0, 0.5),
        90.0,
        90.0,
        seq,
    );
    seq += 1;
    assert_eq!(
        name,
        "minecraft:oak_stairs[facing=west,half=bottom,shape=straight,waterlogged=false]"
    );

    reset_around_support(&world);
    let (name, _) = place_item(
        &world,
        &alice,
        "minecraft:oak_stairs",
        5,
        (1.0, 0.75, 0.5),
        180.0,
        0.0,
        seq,
    );
    seq += 1;
    assert_eq!(
        name,
        "minecraft:oak_stairs[facing=north,half=top,shape=straight,waterlogged=false]"
    );

    reset_around_support(&world);
    let (name, _) = place_item(
        &world,
        &alice,
        "minecraft:oak_stairs",
        5,
        (1.0, 0.25, 0.5),
        180.0,
        0.0,
        seq,
    );
    seq += 1;
    assert_eq!(
        name,
        "minecraft:oak_stairs[facing=north,half=bottom,shape=straight,waterlogged=false]"
    );

    reset_around_support(&world);
    let (name, _) = place_item(
        &world,
        &alice,
        "minecraft:oak_stairs",
        0,
        (0.5, 0.0, 0.5),
        0.0,
        -90.0,
        seq,
    );
    seq += 1;
    assert_eq!(
        name,
        "minecraft:oak_stairs[facing=south,half=top,shape=straight,waterlogged=false]"
    );

    // 台阶：bottom/top 与同种台阶合并 double。
    reset_around_support(&world);
    let (name, _) = place_item(
        &world,
        &alice,
        "minecraft:oak_slab",
        1,
        (0.5, 1.0, 0.5),
        0.0,
        90.0,
        seq,
    );
    seq += 1;
    assert_eq!(name, "minecraft:oak_slab[type=bottom,waterlogged=false]");

    reset_around_support(&world);
    let (name, _) = place_item(
        &world,
        &alice,
        "minecraft:oak_slab",
        0,
        (0.5, 0.0, 0.5),
        0.0,
        -90.0,
        seq,
    );
    seq += 1;
    assert_eq!(name, "minecraft:oak_slab[type=top,waterlogged=false]");

    reset_around_support(&world);
    let (name, _) = place_item(
        &world,
        &alice,
        "minecraft:oak_slab",
        5,
        (1.0, 0.75, 0.5),
        0.0,
        0.0,
        seq,
    );
    seq += 1;
    assert_eq!(name, "minecraft:oak_slab[type=top,waterlogged=false]");

    reset_around_support(&world);
    let (name, _) = place_item(
        &world,
        &alice,
        "minecraft:oak_slab",
        5,
        (1.0, 0.25, 0.5),
        0.0,
        0.0,
        seq,
    );
    seq += 1;
    assert_eq!(name, "minecraft:oak_slab[type=bottom,waterlogged=false]");

    // 点击已有 bottom 台阶顶面 → 合并为 double（目标为点击格自身）。
    reset_around_support(&world);
    let bottom_slab = state_id("minecraft:oak_slab[type=bottom,waterlogged=false]");
    world.set_block(SUPPORT.0, SUPPORT.1 + 1, SUPPORT.2, bottom_slab);
    set_held(&world, &alice, "minecraft:oak_slab");
    set_rotation(&world, &alice, 0.0, 90.0);
    let _ = use_item_on(
        &world,
        &alice,
        (SUPPORT.0, SUPPORT.1 + 1, SUPPORT.2),
        1,
        (0.5, 1.0, 0.5),
        seq,
    );
    seq += 1;
    assert_eq!(
        state_name(&world, (SUPPORT.0, SUPPORT.1 + 1, SUPPORT.2)),
        "minecraft:oak_slab[type=double,waterlogged=false]"
    );
    assert_eq!(
        state_name(&world, (SUPPORT.0, SUPPORT.1 + 2, SUPPORT.2)),
        "minecraft:air"
    );

    // 原木：axis 随点击面。
    reset_around_support(&world);
    let (name, _) = place_item(
        &world,
        &alice,
        "minecraft:oak_log",
        1,
        (0.5, 1.0, 0.5),
        0.0,
        90.0,
        seq,
    );
    seq += 1;
    assert_eq!(name, "minecraft:oak_log[axis=y]");

    reset_around_support(&world);
    let (name, _) = place_item(
        &world,
        &alice,
        "minecraft:oak_log",
        5,
        (1.0, 0.5, 0.5),
        0.0,
        0.0,
        seq,
    );
    seq += 1;
    assert_eq!(name, "minecraft:oak_log[axis=x]");

    reset_around_support(&world);
    let (name, _) = place_item(
        &world,
        &alice,
        "minecraft:oak_log",
        2,
        (0.5, 0.5, 0.0),
        0.0,
        0.0,
        seq,
    );
    seq += 1;
    assert_eq!(name, "minecraft:oak_log[axis=z]");

    // 活板门：facing/half 按点击面与 hit_y。
    reset_around_support(&world);
    let (name, _) = place_item(
        &world,
        &alice,
        "minecraft:oak_trapdoor",
        1,
        (0.5, 1.0, 0.5),
        0.0,
        90.0,
        seq,
    );
    seq += 1;
    assert_eq!(
        name,
        "minecraft:oak_trapdoor[facing=north,half=bottom,open=false,powered=false,waterlogged=false]"
    );

    reset_around_support(&world);
    let (name, _) = place_item(
        &world,
        &alice,
        "minecraft:oak_trapdoor",
        5,
        (1.0, 0.75, 0.5),
        0.0,
        0.0,
        seq,
    );
    seq += 1;
    assert_eq!(
        name,
        "minecraft:oak_trapdoor[facing=east,half=top,open=false,powered=false,waterlogged=false]"
    );

    reset_around_support(&world);
    let (name, _) = place_item(
        &world,
        &alice,
        "minecraft:oak_trapdoor",
        5,
        (1.0, 0.25, 0.5),
        0.0,
        0.0,
        seq,
    );
    seq += 1;
    assert_eq!(
        name,
        "minecraft:oak_trapdoor[facing=east,half=bottom,open=false,powered=false,waterlogged=false]"
    );

    reset_around_support(&world);
    let (name, _) = place_item(
        &world,
        &alice,
        "minecraft:oak_trapdoor",
        0,
        (0.5, 0.0, 0.5),
        90.0,
        -90.0,
        seq,
    );
    assert_eq!(
        name,
        "minecraft:oak_trapdoor[facing=east,half=top,open=false,powered=false,waterlogged=false]"
    );
}

#[test]
fn liquid_targets_replaced_by_solid_block_and_unreplaceable_solid_rejected() {
    let alice = uuid::Uuid::from_u128(0x202);
    let world = spawn_world("liquids", alice);
    let target = (SUPPORT.0, SUPPORT.1 + 1, SUPPORT.2);
    let mut seq = 1_i32;

    for (liquid, expected_item) in [
        ("minecraft:water[level=0]", "minecraft:stone"),
        ("minecraft:water[level=7]", "minecraft:stone"),
        ("minecraft:lava[level=0]", "minecraft:cobblestone"),
        ("minecraft:lava[level=7]", "minecraft:cobblestone"),
        ("minecraft:air", "minecraft:stone"),
    ] {
        reset_around_support(&world);
        world.set_block(target.0, target.1, target.2, state_id(liquid));
        assert_eq!(state_name(&world, target), liquid);
        set_held(&world, &alice, expected_item);
        set_rotation(&world, &alice, 0.0, 90.0);
        let frames = use_item_on(
            &world,
            &alice,
            SUPPORT,
            1,
            (0.5, 1.0, 0.5),
            seq,
        );
        seq += 1;
        assert_eq!(
            state_name(&world, target),
            expected_item,
            "target {liquid} should be replaced by {expected_item}"
        );
        let expected_id = state_id(expected_item);
        assert_eq!(
            push_block_update_state(&frames, target),
            Some(expected_id),
            "block_update must carry final state for {liquid}"
        );
    }

    // 目标为不可替换固体：放置失败，目标保持原固体，不发送该格 block_update。
    reset_around_support(&world);
    let target_stone = state_id("minecraft:stone");
    world.set_block(target.0, target.1, target.2, target_stone);
    assert_eq!(state_name(&world, target), "minecraft:stone");
    set_held(&world, &alice, "minecraft:cobblestone");
    set_rotation(&world, &alice, 0.0, 90.0);
    let frames = use_item_on(
        &world,
        &alice,
        SUPPORT,
        1,
        (0.5, 1.0, 0.5),
        seq,
    );
    assert_eq!(state_name(&world, target), "minecraft:stone");
    assert_eq!(push_block_update_state(&frames, target), None);
}
