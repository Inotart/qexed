//! 26.4.1 方块放置矩阵与红石放置/传播链路测试。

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

fn test_root(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qexed_placement_matrix_{}_{}",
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
    body.extend_from_slice(&36_i16.to_be_bytes());
    write_varint(&mut body, 1);
    write_varint(&mut body, item as i32);
    write_varint(&mut body, 0);
    write_varint(&mut body, 0);
    let _ = world.handle_inbound_for(uuid, &frame(SERVERBOUND_SET_CREATIVE_MODE_SLOT, &body));
}

fn set_rotation(world: &PlayWorld, uuid: &uuid::Uuid, yaw: f32, pitch: f32) {
    let mut body = Vec::new();
    body.extend_from_slice(&yaw.to_bits().to_be_bytes());
    body.extend_from_slice(&pitch.to_bits().to_be_bytes());
    body.push(1);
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
    write_varint(&mut body, 0);
    body.extend_from_slice(&pack_block_pos(clicked.0, clicked.1, clicked.2).to_be_bytes());
    body.push(direction);
    for value in [hit.0, hit.1, hit.2] {
        body.extend_from_slice(&value.to_bits().to_be_bytes());
    }
    body.push(0);
    body.push(0);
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

fn spawn_world(name: &str, uuid: uuid::Uuid) -> std::sync::Arc<PlayWorld> {
    let manager = manager_with_vanilla(name);
    let world = PlayWorld::with_save_dir(manager.core(), 0, None);
    let _ = world.spawn_frames_for(&uuid, "Alice");
    let _ = world.handle_inbound_for(&uuid, &change_game_mode(1));
    world
}

fn set_platform(world: &PlayWorld, cx: i32, y: i32, cz: i32, half: i32) {
    let stone = state_id("minecraft:stone");
    let air = state_id("minecraft:air");
    for x in (cx - half)..=(cx + half) {
        for z in (cz - half)..=(cz + half) {
            world.set_block(x, y, z, stone);
            for dy in 1..=4 {
                world.set_block(x, y + dy, z, air);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn place(
    world: &PlayWorld,
    uuid: &uuid::Uuid,
    item: &str,
    clicked: (i32, i32, i32),
    direction: u8,
    hit: (f32, f32, f32),
    yaw: f32,
    pitch: f32,
    sequence: i32,
) -> Vec<(&'static str, Vec<u8>)> {
    set_held(world, uuid, item);
    set_rotation(world, uuid, yaw, pitch);
    use_item_on(world, uuid, clicked, direction, hit, sequence)
}

#[test]
fn redstone_wire_placement_connects_neighbors_including_cross_block_update() {
    let alice = uuid::Uuid::from_u128(0x301);
    let world = spawn_world("wire", alice);
    set_platform(&world, 4, 100, 4, 2);

    // 放置第一根红石粉（4,101,4）：crossState 输入 + 角规则 → 孤立红石粉为四向 stub 十字。
    let _ = place(
        &world,
        &alice,
        "minecraft:redstone",
        (4, 100, 4),
        1,
        (0.5, 1.0, 0.5),
        0.0,
        90.0,
        1,
    );
    assert_eq!(
        state_name(&world, (4, 101, 4)),
        "minecraft:redstone_wire[east=side,north=side,power=0,south=side,west=side]"
    );

    // 第二根放在东侧（5,101,4）： getConnectionState 的角规则使两根均成直线（east/west=side）。
    let _ = place(
        &world,
        &alice,
        "minecraft:redstone",
        (5, 100, 4),
        1,
        (0.5, 1.0, 0.5),
        0.0,
        90.0,
        2,
    );
    assert_eq!(
        state_name(&world, (5, 101, 4)),
        "minecraft:redstone_wire[east=side,north=none,power=0,south=none,west=side]"
    );
    assert_eq!(
        state_name(&world, (4, 101, 4)),
        "minecraft:redstone_wire[east=side,north=none,power=0,south=none,west=side]"
    );

    // 在 (4,101,5)（南侧）放置拉杆：红石粉南侧连接应从 none 变为 side（信号源连接）。
    let _ = place(
        &world,
        &alice,
        "minecraft:lever",
        (4, 100, 5),
        1,
        (0.5, 1.0, 0.5),
        0.0,
        90.0,
        3,
    );
    assert_eq!(
        state_name(&world, (4, 101, 5)),
        "minecraft:lever[face=floor,facing=south,powered=false]"
    );
    assert_eq!(
        state_name(&world, (4, 101, 4)),
        "minecraft:redstone_wire[east=side,north=none,power=0,south=side,west=none]"
    );
}

#[test]
fn lever_powers_adjacent_dust_and_redstone_lamp_then_turns_off() {
    let alice = uuid::Uuid::from_u128(0x302);
    let world = spawn_world("redstone_chain", alice);
    set_platform(&world, 4, 100, 4, 2);

    // 拉杆 (4,101,4)，红石粉 (5,101,4)，红石灯 (6,101,4)。
    let _ = place(
        &world,
        &alice,
        "minecraft:lever",
        (4, 100, 4),
        1,
        (0.5, 1.0, 0.5),
        0.0,
        90.0,
        1,
    );
    let _ = place(
        &world,
        &alice,
        "minecraft:redstone",
        (5, 100, 4),
        1,
        (0.5, 1.0, 0.5),
        0.0,
        90.0,
        2,
    );
    let _ = place(
        &world,
        &alice,
        "minecraft:redstone_lamp",
        (6, 100, 4),
        1,
        (0.5, 1.0, 0.5),
        0.0,
        90.0,
        3,
    );
    assert!(
        state_name(&world, (5, 101, 4)).contains("power=0"),
        "{}",
        state_name(&world, (5, 101, 4))
    );
    assert!(
        state_name(&world, (6, 101, 4)).contains("lit=false"),
        "{}",
        state_name(&world, (6, 101, 4))
    );

    // 观察者玩家：验证广播最终状态。
    let bob = uuid::Uuid::from_u128(0x303);
    let _ = world.spawn_frames_for(&bob, "Bob");
    let _ = world.handle_inbound_for(&bob, &change_game_mode(1));

    // 右键拉杆开启。
    let _ = use_item_on(&world, &alice, (4, 101, 4), 1, (0.5, 0.5, 0.5), 4);
    assert_eq!(
        state_name(&world, (4, 101, 4)),
        "minecraft:lever[face=floor,facing=south,powered=true]"
    );
    assert_eq!(
        state_name(&world, (5, 101, 4)),
        "minecraft:redstone_wire[east=side,north=none,power=15,south=none,west=side]"
    );
    assert_eq!(
        state_name(&world, (6, 101, 4)),
        "minecraft:redstone_lamp[lit=true]"
    );

    // 广播：观察者下一 tick 收到红石灯 lit=true 与红石粉 power=15 的 block_update。
    let bob_tick = world.on_tick_for(&bob, 1);
    let updates: Vec<u32> = bob_tick
        .iter()
        .filter(|(name, _)| *name == PACKET_BLOCK_UPDATE)
        .filter_map(|(_, payload)| {
            if payload.len() < 9 {
                return None;
            }
            let mut cursor = 8;
            read_varint(payload, &mut cursor).map(|value| value as u32)
        })
        .collect();
    assert!(
        updates.contains(&state_id("minecraft:redstone_lamp[lit=true]"))
            && updates.contains(&state_id(
                "minecraft:redstone_wire[east=side,north=none,power=15,south=none,west=side]"
            )),
        "observer must receive lamp lit + wire power updates, got {updates:?}"
    );

    // 再右键关闭。
    let _ = use_item_on(&world, &alice, (4, 101, 4), 1, (0.5, 0.5, 0.5), 5);
    assert_eq!(
        state_name(&world, (4, 101, 4)),
        "minecraft:lever[face=floor,facing=south,powered=false]"
    );
    assert_eq!(
        state_name(&world, (6, 101, 4)),
        "minecraft:redstone_lamp[lit=false]"
    );
}

#[test]
fn redstone_torch_places_standing_and_wall_and_powers_dust() {
    let alice = uuid::Uuid::from_u128(0x304);
    let world = spawn_world("torch", alice);
    set_platform(&world, 4, 100, 4, 2);

    // 顶面 → redstone_torch[lit=true]（站立模型）。
    let _ = place(
        &world,
        &alice,
        "minecraft:redstone_torch",
        (4, 100, 4),
        1,
        (0.5, 1.0, 0.5),
        0.0,
        90.0,
        1,
    );
    assert_eq!(state_name(&world, (4, 101, 4)), "minecraft:redstone_torch[lit=true]");

    // 四侧面 → redstone_wall_torch[facing=点击面反向]，模型从该墙伸出。
    // 在 (4,101,4) 放一根石柱作为墙面，点击其侧面 → 目标格在石柱旁。
    for (direction, facing) in [
        (5u8, "east"),
        (4, "west"),
        (2, "north"),
        (3, "south"),
    ] {
        set_platform(&world, 4, 100, 4, 2);
        world.set_block(4, 101, 4, state_id("minecraft:stone"));
        let (dx, dy, dz): (i32, i32, i32) = match direction {
            0 => (0, -1, 0),
            1 => (0, 1, 0),
            2 => (0, 0, -1),
            3 => (0, 0, 1),
            4 => (-1, 0, 0),
            _ => (1, 0, 0),
        };
        let target = (4 + dx, 101 + dy, 4 + dz);
        let hit = (
            0.5 - dx as f32 * 0.5,
            0.5 - dy as f32 * 0.5,
            0.5 - dz as f32 * 0.5,
        );
        let _ = place(
            &world,
            &alice,
            "minecraft:redstone_torch",
            (4, 101, 4),
            direction,
            hit,
            0.0,
            0.0,
            10,
        );
        assert_eq!(
            state_name(&world, target),
            format!("minecraft:redstone_wall_torch[facing={facing},lit=true]"),
            "wall torch facing {facing}"
        );
    }

    // 底面且无其余支撑 → 拒绝。
    set_platform(&world, 4, 100, 4, 2);
    let _ = place(
        &world,
        &alice,
        "minecraft:redstone_torch",
        (4, 100, 4),
        0,
        (0.5, 0.0, 0.5),
        0.0,
        -90.0,
        20,
    );
    assert_eq!(state_name(&world, (4, 99, 4)), "minecraft:air");

    // 红石火把点亮相邻红石粉（power=15）与红石灯。
    set_platform(&world, 4, 100, 4, 2);
    let _ = place(
        &world,
        &alice,
        "minecraft:redstone_torch",
        (4, 100, 4),
        1,
        (0.5, 1.0, 0.5),
        0.0,
        90.0,
        30,
    );
    let _ = place(
        &world,
        &alice,
        "minecraft:redstone",
        (5, 100, 4),
        1,
        (0.5, 1.0, 0.5),
        0.0,
        90.0,
        31,
    );
    let _ = place(
        &world,
        &alice,
        "minecraft:redstone_lamp",
        (6, 100, 4),
        1,
        (0.5, 1.0, 0.5),
        0.0,
        90.0,
        32,
    );
    let bob = uuid::Uuid::from_u128(0x306);
    let _ = world.spawn_frames_for(&bob, "TorchProbe");
    for tick in 1..=20 {
        world.tick_redstone_for(&bob, tick);
    }
    assert_eq!(
        state_name(&world, (5, 101, 4)),
        "minecraft:redstone_wire[east=side,north=none,power=15,south=none,west=side]"
    );
    assert_eq!(state_name(&world, (6, 101, 4)), "minecraft:redstone_lamp[lit=true]");
}

#[test]
fn door_right_click_toggles_orphan_upper_half() {
    let alice = uuid::Uuid::from_u128(0x308);
    let world = spawn_world("orphan_door", alice);
    let r = Registry::get();
    let closed = r
        .block_state_id("minecraft:oak_door[facing=north,half=upper,hinge=left,open=false,powered=true]")
        .expect("closed");
    let opened = r
        .block_state_id("minecraft:oak_door[facing=north,half=upper,hinge=left,open=true,powered=true]")
        .expect("opened");
    world.set_block(8, 64, 8, closed);
    let after_set = state_name(&world, (8, 64, 8));
    assert_eq!(after_set, "minecraft:oak_door[facing=north,half=upper,hinge=left,open=false,powered=true]");
    let frames = use_item_on(&world, &alice, (8, 64, 8), 1, (0.5, 0.5, 0.5), 11);
    let names: Vec<&str> = frames.iter().map(|(name, _)| *name).collect();
    assert!(
        frames.iter().any(|(name, payload)| *name == PACKET_BLOCK_UPDATE
            && payload.len() >= 9
            && {
                let mut cursor = 8usize;
                read_varint(payload, &mut cursor).map(|v| v as u32) == Some(opened)
            }),
        "frames must contain door open update, got {names:?}"
    );
}

#[test]
fn torch_inverts_via_strong_powered_stone() {
    let alice = uuid::Uuid::from_u128(0x307);
    let world = spawn_world("torch_inv", alice);
    let r = Registry::get();
    let state = |name: &str| r.block_state_id(name).expect("known");
    world.set_block(8, 64, 8, state("minecraft:stone"));
    world.set_block(8, 65, 8, state("minecraft:redstone_torch[lit=true]"));
    world.set_block(9, 65, 8, state("minecraft:redstone_wire[east=up,north=up,power=0,south=up,west=up]"));
    world.set_block(9, 66, 8, state("minecraft:stone"));
    // 拉杆附着在火把支撑石块的西侧：开启 → 石块强充能 → 火把熄灭（反相）→ 红石粉失电。
    world.set_block(7, 64, 8, state("minecraft:lever[face=wall,facing=east,powered=false]"));
    let _ = use_item_on(&world, &alice, (7, 64, 8), 1, (0.5, 0.5, 0.5), 1);
    assert!(state_name(&world, (7, 64, 8)).contains("powered=true"));
    for tick in 1..=5 {
        world.tick_redstone_for(&alice, tick);
    }
    assert!(
        state_name(&world, (8, 65, 8)).contains("lit=false"),
        "torch must invert off after lever powers its support stone"
    );
    assert!(
        state_name(&world, (9, 65, 8)).contains("power=0"),
        "wire must lose power when torch inverts off"
    );
}

#[test]
fn support_loss_removes_attached_blocks_and_placement_rejects_floating() {
    let alice = uuid::Uuid::from_u128(0x305);
    let world = spawn_world("support", alice);
    let stone = state_id("minecraft:stone");
    let air = state_id("minecraft:air");

    // 浮空红石粉：点击孤立石头侧面 → 目标格无下方支撑 → 拒绝放置（不写世界）。
    set_platform(&world, 4, 100, 4, 0);
    let _ = place(
        &world,
        &alice,
        "minecraft:redstone",
        (4, 100, 4),
        5,
        (1.0, 0.5, 0.5),
        0.0,
        0.0,
        1,
    );
    assert_eq!(state_name(&world, (5, 101, 4)), "minecraft:air");

    // 浮空火把：点击孤立石头底面 → 目标格下方无支撑 → 拒绝。
    let _ = place(
        &world,
        &alice,
        "minecraft:torch",
        (4, 100, 4),
        0,
        (0.5, 0.0, 0.5),
        0.0,
        -90.0,
        2,
    );
    assert_eq!(state_name(&world, (4, 99, 4)), "minecraft:air");

    // 浮空门：点击孤立石头侧面 → 下半格下方无支撑 → 拒绝。
    let _ = place(
        &world,
        &alice,
        "minecraft:oak_door",
        (4, 100, 4),
        5,
        (1.0, 0.5, 0.5),
        0.0,
        0.0,
        3,
    );
    assert_eq!(state_name(&world, (5, 101, 4)), "minecraft:air");
    assert_eq!(state_name(&world, (5, 102, 4)), "minecraft:air");

    // 合法顶面门仍可放置。
    let _ = place(
        &world,
        &alice,
        "minecraft:oak_door",
        (4, 100, 4),
        1,
        (0.5, 1.0, 0.5),
        0.0,
        90.0,
        4,
    );
    assert!(state_name(&world, (4, 101, 4)).starts_with("minecraft:oak_door[facing=south,half=lower"));
    assert!(state_name(&world, (4, 102, 4)).starts_with("minecraft:oak_door[facing=south,half=upper"));

    // 支撑方块被破坏 → 红石粉被移除（updateShape/canSurvive=false → AIR）。
    set_platform(&world, 4, 100, 4, 0);
    world.set_block(4, 100, 4, stone);
    world.set_block(4, 101, 4, state_id("minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]"));
    world.set_block(4, 100, 4, air);
    assert_eq!(state_name(&world, (4, 101, 4)), "minecraft:air");

    // 拉杆支撑被破坏 → 移除。
    set_platform(&world, 4, 100, 4, 0);
    world.set_block(4, 100, 4, stone);
    world.set_block(
        4,
        101,
        4,
        state_id("minecraft:lever[face=floor,facing=south,powered=false]"),
    );
    world.set_block(4, 100, 4, air);
    assert_eq!(state_name(&world, (4, 101, 4)), "minecraft:air");

    // hopper 特例：红石粉可放置在漏斗上方（孤立 → 十字）。
    set_platform(&world, 4, 100, 4, 0);
    world.set_block(4, 100, 4, state_id("minecraft:hopper[enabled=true,facing=down]"));
    let _ = place(
        &world,
        &alice,
        "minecraft:redstone",
        (4, 100, 4),
        1,
        (0.5, 1.0, 0.5),
        0.0,
        90.0,
        4,
    );
    assert_eq!(
        state_name(&world, (4, 101, 4)),
        "minecraft:redstone_wire[east=side,north=side,power=0,south=side,west=side]"
    );

    // 合法支撑面仍可放置（石头顶面红石粉）。
    set_platform(&world, 4, 100, 4, 0);
    let _ = place(
        &world,
        &alice,
        "minecraft:redstone",
        (4, 100, 4),
        1,
        (0.5, 1.0, 0.5),
        0.0,
        90.0,
        5,
    );
    assert_eq!(
        state_name(&world, (4, 101, 4)),
        "minecraft:redstone_wire[east=side,north=side,power=0,south=side,west=side]"
    );
}
