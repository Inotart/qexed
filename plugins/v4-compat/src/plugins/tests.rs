use std::{fs, path::Path};

use super::{BlockDropQuery, MiningSpeedQuery, PluginManager, files::plugin_files};
use crate::players::{DroppedItemEntity, EntityPosition, OnlinePlayer};

#[test]
fn plugin_files_only_keeps_wasm_files_in_stable_order() {
    let dir = tempfile::tempdir().unwrap();
    touch(dir.path().join("b.wasm"));
    touch(dir.path().join("a.txt"));
    touch(dir.path().join("a.wasm"));

    let names = plugin_files(dir.path())
        .into_iter()
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect::<Vec<_>>();

    assert_eq!(names, ["a.wasm", "b.wasm"]);
}

fn touch(path: impl AsRef<Path>) {
    fs::write(path, []).unwrap();
}

#[test]
fn empty_plugin_manager_keeps_mining_speed_unchanged() {
    let manager = PluginManager::empty_for_tests();
    let speed = manager.apply_mining_speed(MiningSpeedQuery {
        block_state: 1,
        block_name: "minecraft:stone".to_string(),
        item_id: None,
        enchantments: Vec::new(),
        plugin_enchantments: Vec::new(),
        speed: 3.0,
    });

    assert_eq!(speed, 3.0);
}

#[test]
fn missing_plugin_event_does_not_wait_for_plugin_lock() {
    let manager = PluginManager::empty_for_tests();
    let plugins = manager
        .plugins
        .get()
        .expect("empty plugin manager should be initialized");

    assert!(plugins.is_empty());

    let speed = manager.apply_mining_speed(MiningSpeedQuery {
        block_state: 1,
        block_name: "minecraft:stone".to_string(),
        item_id: None,
        enchantments: Vec::new(),
        plugin_enchantments: Vec::new(),
        speed: 3.0,
    });

    assert_eq!(speed, 3.0);
}

#[test]
fn empty_plugin_manager_keeps_block_drops_default() {
    let manager = PluginManager::empty_for_tests();
    let drops = manager.apply_block_drops(BlockDropQuery {
        player: None,
        player_position: None,
        block_state: 1,
        block_name: "minecraft:stone".to_string(),
        position: super::BlockDropPosition { x: 0, y: 64, z: 0 },
        tool_item_id: None,
        enchantments: Vec::new(),
        plugin_enchantments: Vec::new(),
        default_item_id: Some(1),
    });

    assert!(drops.is_none());
}

#[test]
fn empty_plugin_manager_allows_item_pickup() {
    let manager = PluginManager::empty_for_tests();
    let player = OnlinePlayer {
        profile: qexed_packet::net_types::GameProfile {
            uuid: uuid::Uuid::new_v4(),
            username: "Steve".to_string(),
            properties: Vec::new(),
        },
        entity_id: 1,
        game_mode: 0,
        position: EntityPosition {
            x: 0.5,
            y: 64.0,
            z: 0.5,
            yaw: 0.0,
            pitch: 0.0,
            on_ground: true,
        },
        dimension: "minecraft:overworld".to_string(),
        language: "zh-CN".to_string(),
    };
    let item = DroppedItemEntity {
        entity_id: 2,
        dimension: "minecraft:overworld".to_string(),
        item_id: Some(1),
        item_count: 1,
    };

    let response = manager.handle_player_item_pickup(&player, &item);

    assert!(!response.cancel);
    assert!(response.actions.is_empty());
}
