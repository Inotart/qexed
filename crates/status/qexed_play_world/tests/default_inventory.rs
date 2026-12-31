//! 回归测试：新玩家生产默认背包为空，读档玩家保留实际背包。
//!
//! 原版 26.4.1 新玩家（生存/创造/冒险）登录时 36 格背包、光标与选中槽均为空；
//! 只有存在 `playerdata/<uuid>.dat` 时才恢复存档物品。

use std::path::PathBuf;

use bytes::BytesMut;
use qexed_packet::net_types::GameProfile;
use qexed_play_world::codec::{
    PACKET_CONTAINER_SET_CONTENT, PACKET_SET_HELD_SLOT, SERVERBOUND_SET_CARRIED_ITEM,
    SERVERBOUND_SET_CREATIVE_MODE_SLOT, container_set_content_payload, set_held_slot_payload,
    write_varint,
};
use qexed_play_world::{GameMode, ItemStack, PlayWorld, PlayerSession, Registry};
use qexed_plugin::{PluginManager, StaticLoader};
use qexed_world_plugin::VanillaWorldPlugin;
use uuid::Uuid;

fn test_root(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qexed_default_inventory_{}_{}_{}",
        name,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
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
    assert!(!report.has_errors(), "unexpected failures: {:?}", report.failures);
    manager
}

fn profile(id: u128, name: &str) -> GameProfile {
    GameProfile {
        uuid: Uuid::from_u128(id),
        username: name.to_string(),
        properties: Vec::new(),
    }
}

fn frame(id: i32, body: &[u8]) -> BytesMut {
    let mut out = Vec::with_capacity(body.len() + 5);
    write_varint(&mut out, id);
    out.extend_from_slice(body);
    BytesMut::from(&out[..])
}

fn creative_slot(slot: i16, item: u32, count: i32) -> BytesMut {
    let mut body = Vec::new();
    body.extend_from_slice(&slot.to_be_bytes());
    if count > 0 {
        write_varint(&mut body, count);
        write_varint(&mut body, item as i32);
        write_varint(&mut body, 0); // added components
        write_varint(&mut body, 0); // removed components
    } else {
        write_varint(&mut body, 0);
    }
    frame(SERVERBOUND_SET_CREATIVE_MODE_SLOT, &body)
}

fn set_carried(slot: i16) -> BytesMut {
    frame(SERVERBOUND_SET_CARRIED_ITEM, &slot.to_be_bytes())
}

#[test]
fn new_player_joins_with_empty_inventory_and_empty_sync() {
    let manager = manager_with_vanilla();
    let world = PlayWorld::with_save_dir(manager.core(), 0, None);
    let alice = profile(0x7100_0001, "EmptyAlice");
    let frames = world.spawn_frames_for(&alice.uuid, &alice.username);

    let snapshot = world.session_snapshot(&alice.uuid).expect("player session");
    assert_eq!(snapshot.inventory.slots.len(), 36);
    assert!(
        snapshot.inventory.slots.iter().all(ItemStack::is_empty),
        "new player inventory must be empty, got slots with items"
    );
    assert!(snapshot.inventory.cursor.is_empty());
    assert_eq!(snapshot.inventory.selected, 0);
    assert_eq!(snapshot.inventory.selected_index(), 0);
    assert_eq!(snapshot.game_mode, GameMode::Creative);

    // 登录帧必须下发与空背包一致的内容同步，避免客户端残留或显示错误物品。
    let empty = vec![ItemStack::empty(); 36];
    let expected_content = container_set_content_payload(&empty);
    let contents: Vec<_> = frames
        .iter()
        .filter(|(name, _)| *name == PACKET_CONTAINER_SET_CONTENT)
        .collect();
    assert_eq!(contents.len(), 1, "login must sync player inventory once");
    assert_eq!(contents[0].1, expected_content);
    let held: Vec<_> = frames
        .iter()
        .filter(|(name, _)| *name == PACKET_SET_HELD_SLOT)
        .collect();
    assert!(!held.is_empty(), "login must sync held slot");
    assert_eq!(held[held.len() - 1].1, set_held_slot_payload(0));
}

#[test]
fn default_session_is_empty_for_survival_creative_and_adventure() {
    let registry = Registry::get();
    for mode in [GameMode::Survival, GameMode::Creative, GameMode::Adventure] {
        let mut session = PlayerSession::new("ModeProbe", registry);
        session.game_mode = mode;
        assert_eq!(session.inventory.slots.len(), 36);
        assert!(
            session.inventory.slots.iter().all(ItemStack::is_empty),
            "default inventory must be empty for {mode:?}"
        );
        assert!(session.inventory.cursor.is_empty());
        assert_eq!(session.inventory.selected, 0);
    }
}

#[test]
fn saved_playerdata_restores_inventory_and_selected_slot() {
    let registry = Registry::get();
    let stone = registry.item_id("minecraft:stone").unwrap();
    let dirt = registry.item_id("minecraft:dirt").unwrap();
    let save_dir = test_root("save");
    let alice = profile(0x7100_0002, "LoadedBob");

    let manager = manager_with_vanilla();
    let world1 = PlayWorld::with_save_dir(manager.core(), 0, Some(save_dir.clone()));
    let join1 = world1.spawn_frames_for(&alice.uuid, &alice.username);
    let join_empty = vec![ItemStack::empty(); 36];
    assert_eq!(
        join1
            .iter()
            .find(|(name, _)| *name == PACKET_CONTAINER_SET_CONTENT)
            .expect("initial content sync")
            .1,
        container_set_content_payload(&join_empty)
    );

    let _ = world1.handle_inbound_for(&alice.uuid, &creative_slot(36, stone, 64));
    let _ = world1.handle_inbound_for(&alice.uuid, &creative_slot(37, dirt, 7));
    let _ = world1.handle_inbound_for(&alice.uuid, &set_carried(3));
    let saved = world1.session_snapshot(&alice.uuid).expect("session");
    assert_eq!(saved.inventory.get(0), ItemStack::new(stone, 64));
    assert_eq!(saved.inventory.get(1), ItemStack::new(dirt, 7));
    assert_eq!(saved.inventory.selected, 3);
    world1.on_exit(&alice.uuid);

    let player_file = save_dir
        .join("playerdata")
        .join(format!("{}.dat", alice.uuid));
    assert!(player_file.exists(), "playerdata not saved: {player_file:?}");

    let manager2 = manager_with_vanilla();
    let world2 = PlayWorld::with_save_dir(manager2.core(), 0, Some(save_dir.clone()));
    let join2 = world2.spawn_frames_for(&alice.uuid, &alice.username);
    let restored = world2.session_snapshot(&alice.uuid).expect("restored session");
    assert_eq!(restored.inventory.get(0), ItemStack::new(stone, 64));
    assert_eq!(restored.inventory.get(1), ItemStack::new(dirt, 7));
    assert!(restored.inventory.get(2).is_empty());
    assert!(restored.inventory.cursor.is_empty());
    assert_eq!(restored.inventory.selected, 3);
    assert_eq!(
        join2
            .iter()
            .find(|(name, _)| *name == PACKET_CONTAINER_SET_CONTENT)
            .expect("restored content sync")
            .1,
        container_set_content_payload(&restored.inventory.slots)
    );

    world2.on_exit(&alice.uuid);
    let _ = std::fs::remove_dir_all(&save_dir);
}
