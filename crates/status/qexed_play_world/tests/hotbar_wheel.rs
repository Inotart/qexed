//! 鼠标滚轮切换快捷栏（`ServerboundSetCarriedItemPacket`）回归测试。
//!
//! 原版依据（26.4.1 字节码）：`ServerGamePacketListenerImpl.handleSetCarriedItem`
//! 只执行 `this.player.getInventory().selected = slot` + `resetLastActionTime`，
//! **不回发任何包**。`ClientboundSetHeldSlotPacket` 客户端处理是
//! `Inventory.setSelectedSlot`，仅用于服务端主动改变手持槽（入服同步、
//! 死亡重生、`handlePickItem` 等）；在收到 SetCarriedItem 时回发会让客户端
//! 把本地滚轮选择覆盖回去（回弹 bug）。

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use qexed_play_world::codec::{
    write_string, write_varint, PACKET_SET_HELD_SLOT, SERVERBOUND_CHAT_COMMAND,
    SERVERBOUND_SET_CARRIED_ITEM, SERVERBOUND_USE_ITEM_ON,
};
use qexed_play_world::{PlayWorld, Registry};
use qexed_plugin::{PluginManager, StaticLoader};
use qexed_world_plugin::VanillaWorldPlugin;
use uuid::Uuid;

static NEXT_ROOT: AtomicU64 = AtomicU64::new(0);

fn test_root(name: &str) -> PathBuf {
    let id = NEXT_ROOT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "qexed_hotbar_wheel_{}_{}_{}",
        name,
        std::process::id(),
        id
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create test root");
    dir
}

fn manager_with_vanilla() -> PluginManager {
    let root = test_root("manager");
    let loader = StaticLoader::new();
    loader
        .register_builtin(VanillaWorldPlugin::manifest(), || {
            Box::new(VanillaWorldPlugin::new())
        })
        .expect("valid builtin manifest");
    let mut manager = PluginManager::new(root.clone());
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&root.join("plugins")).clone();
    assert!(
        !report.has_errors(),
        "unexpected failures: {:?}",
        report.failures
    );
    manager
}

fn setup(name: &str) -> (Arc<PlayWorld>, Uuid, &'static Registry) {
    let manager = manager_with_vanilla();
    let world = PlayWorld::with_save_dir(manager.core(), 0, None);
    let uuid = Uuid::from_u128(0xF3_0000 + NEXT_ROOT.load(Ordering::Relaxed) as u128);
    world.spawn_frames_for(&uuid, "WheelTester");
    assert!(world.set_operator_for(Some(uuid), "WheelTester", true));
    let _ = name;
    (world, uuid, Registry::get())
}

fn frame(id: i32, body: &[u8]) -> bytes::BytesMut {
    let mut out = Vec::with_capacity(body.len() + 5);
    write_varint(&mut out, id);
    out.extend_from_slice(body);
    bytes::BytesMut::from(&out[..])
}

fn command_frame(cmd: &str) -> bytes::BytesMut {
    let mut body = Vec::new();
    write_string(&mut body, cmd);
    frame(SERVERBOUND_CHAT_COMMAND, &body)
}

fn select_slot_frame(slot: i16) -> bytes::BytesMut {
    frame(SERVERBOUND_SET_CARRIED_ITEM, &slot.to_be_bytes())
}

fn use_item_on_frame(pos: (i32, i32, i32), direction: u8, sequence: i32) -> bytes::BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, 0); // MAIN_HAND
    body.extend_from_slice(&qexed_play_world::codec::pack_block_pos(pos.0, pos.1, pos.2)
        .to_be_bytes());
    body.push(direction);
    for _ in 0..3 {
        body.extend_from_slice(&0.5_f32.to_bits().to_be_bytes());
    }
    body.push(0);
    body.push(0);
    write_varint(&mut body, sequence);
    frame(SERVERBOUND_USE_ITEM_ON, &body)
}

fn selected(world: &PlayWorld, uuid: &Uuid) -> usize {
    world
        .session_snapshot(uuid)
        .expect("player session")
        .inventory
        .selected_index()
}

/// 滚轮请求不得回发任何 `set_held_slot` 帧（回弹根因）。
#[test]
fn set_carried_item_updates_selected_without_echoing_set_held_slot() {
    let (world, uuid, _r) = setup("echo");
    for slot in 0..9_i16 {
        let reply = world.handle_inbound_for(&uuid, &select_slot_frame(slot));
        assert_eq!(
            selected(&world, &uuid),
            slot as usize,
            "滚轮请求 slot {slot} 应更新服务端 selected"
        );
        assert!(
            !reply.iter().any(|(name, _)| *name == PACKET_SET_HELD_SLOT),
            "滚轮请求 slot {slot} 的回包不得含 set_held_slot（客户端会回弹）：{:?}",
            reply.iter().map(|(n, _)| *n).collect::<Vec<_>>()
        );
    }
    // 无效槽位（-1 / 9）忽略且不回发。
    for slot in [-1_i16, 9] {
        let reply = world.handle_inbound_for(&uuid, &select_slot_frame(slot));
        assert!(reply.is_empty());
        assert!(!reply.iter().any(|(name, _)| *name == PACKET_SET_HELD_SLOT));
    }
}

/// 入服帧仍包含服务端主动下发的 `set_held_slot`（原版 join 同步路径保留）。
#[test]
fn spawn_frames_still_carry_server_initiated_set_held_slot() {
    let (world, _uuid, _r) = setup("spawn");
    let frames = world.spawn_frames();
    assert!(
        frames.iter().any(|(name, _)| *name == PACKET_SET_HELD_SLOT),
        "入服同步帧应包含 set_held_slot"
    );
}

/// 滚轮切槽后，放置/攻击等交互必须使用新选中槽的物品。
#[test]
fn interactions_after_wheel_use_newly_selected_slot_item() {
    let (world, uuid, r) = setup("use");
    let _ = world.handle_inbound_for(&uuid, &command_frame("/gamemode creative"));
    let _ = world.handle_inbound_for(&uuid, &command_frame("/clear"));
    let _ = world.handle_inbound_for(&uuid, &command_frame("/give stone 1"));
    let _ = world.handle_inbound_for(&uuid, &command_frame("/give dirt 1"));

    let stone = r.block_state_id("minecraft:stone").unwrap();
    let dirt = r.block_state_id("minecraft:dirt").unwrap();
    let air = r.block_state_id("minecraft:air").unwrap();
    let floor = (8, 63, 8);
    for x in 4..=12 {
        for z in 4..=12 {
            for y in 55..=70 {
                let _ = world.set_block_in("minecraft:overworld", x, y, z, air);
            }
        }
    }
    let _ = world.set_block_in("minecraft:overworld", floor.0, floor.1, floor.2, stone);
    let _ = world.handle_inbound_for(&uuid, &command_frame("/tp 8.5 65.0 8.5"));

    // 滚轮切到槽 1（dirt），放置的应是 dirt。
    let reply = world.handle_inbound_for(&uuid, &select_slot_frame(1));
    assert!(!reply.iter().any(|(name, _)| *name == PACKET_SET_HELD_SLOT));
    assert_eq!(selected(&world, &uuid), 1);
    let _ = world.handle_inbound_for(&uuid, &use_item_on_frame(floor, 1, 1));
    assert_eq!(
        world.get_block_in("minecraft:overworld", 8, 64, 8),
        Some(dirt),
        "滚轮选中槽 1 后放置应使用 dirt"
    );

    // 滚轮切回槽 0（stone），放置的应是 stone。
    let _ = world.handle_inbound_for(&uuid, &select_slot_frame(0));
    assert_eq!(selected(&world, &uuid), 0);
    let _ = world.set_block_in("minecraft:overworld", 8, 64, 8, air);
    let _ = world.handle_inbound_for(&uuid, &use_item_on_frame(floor, 1, 2));
    assert_eq!(
        world.get_block_in("minecraft:overworld", 8, 64, 8),
        Some(stone),
        "滚轮选中槽 0 后放置应使用 stone"
    );
}
