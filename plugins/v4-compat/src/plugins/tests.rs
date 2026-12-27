use std::{fs, path::Path, sync::Arc};

use super::{
    BlockDropQuery, Capabilities, Capability, DispatchStats, MiningSpeedQuery, PluginEvent,
    PluginManager, SandboxConfig, files::plugin_files,
};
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
    let registry = manager
        .registry
        .read()
        .expect("empty plugin manager registry should be initialized");
    let plugins = registry.as_ref().expect("empty plugin manager registry");
    assert!(plugins.plugins.is_empty());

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

fn sample_wasm(name: &str) -> Option<Vec<u8>> {
    let dir = std::env::var_os("QEXED_V4_WASM_DIR")?;
    fs::read(Path::new(&dir).join(name)).ok()
}

fn stats_subscribers(manager: &PluginManager, event: PluginEvent) -> usize {
    let registry = manager
        .registry
        .read()
        .expect("plugin registry poisoned");
    registry
        .as_ref()
        .map(|registry| registry.subscribers(event).len())
        .unwrap_or(0)
}

#[test]
fn event_interest_cache_only_calls_declared_subscribers() {
    let Some(bytes) = sample_wasm("hello_world.wasm") else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("hello_world.wasm"), bytes).unwrap();
    let manager = PluginManager::load_from_dir_with_sandbox(dir.path(), SandboxConfig::compat_default());
    assert_eq!(manager.plugin_count(), 1);

    let subscribed = PluginEvent::ALL
        .iter()
        .copied()
        .filter(|event| stats_subscribers(&manager, *event) > 0)
        .collect::<Vec<_>>();
    let unsubscribed = PluginEvent::ALL
        .iter()
        .copied()
        .filter(|event| stats_subscribers(&manager, *event) == 0)
        .collect::<Vec<_>>();
    assert!(!subscribed.is_empty());
    assert!(!unsubscribed.is_empty());

    let before = manager.stats();
    for event in unsubscribed {
        manager.emit(event, &[]);
    }
    assert_eq!(manager.stats(), before, "unsubscribed events must not dispatch");

    let event = subscribed[0];
    manager.emit(event, &[]);
    let after = manager.stats();
    assert_eq!(after.event_dispatches - before.event_dispatches, 1);
    assert_eq!(after.candidate_plugins - before.candidate_plugins, 1);
    assert_eq!(
        after.selected_subscribers - before.selected_subscribers,
        stats_subscribers(&manager, event) as u64
    );
}

#[test]
fn empty_manager_stats_record_zero_candidates() {
    let manager = PluginManager::empty_for_tests();
    let before: DispatchStats = manager.stats();
    let speed = manager.apply_mining_speed(MiningSpeedQuery {
        block_state: 1,
        block_name: "minecraft:stone".to_string(),
        item_id: None,
        enchantments: Vec::new(),
        plugin_enchantments: Vec::new(),
        speed: 3.0,
    });
    assert_eq!(speed, 3.0);
    let after = manager.stats();
    assert_eq!(
        after, before,
        "manager without subscribers must not record dispatch work"
    );
}

#[test]
fn capability_policy_rejects_unauthorized_real_plugin_and_allows_default() {
    let Some(bytes) = sample_wasm("gobang.wasm") else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("gobang.wasm"), bytes).unwrap();

    let deny_http = SandboxConfig {
        capabilities: Arc::new(
            Capabilities::parse_names("log,time,config,fs,world_edit,entity_control").unwrap(),
        ),
        ..SandboxConfig::compat_default()
    };
    let denied = PluginManager::load_from_dir_with_sandbox(dir.path(), deny_http);
    assert_eq!(denied.plugin_count(), 0, "gobang imports qexed.http_request");

    let allowed = PluginManager::load_from_dir_with_sandbox(dir.path(), SandboxConfig::compat_default());
    assert_eq!(allowed.plugin_count(), 1);
    assert!(allowed.supports_event(PluginEvent::Init));
    assert!(!Capability::ALL.is_empty());
}

fn current_instance(manager: &PluginManager) -> Arc<std::sync::Mutex<super::instance::PluginInstance>> {
    let registry = manager.registry.read().unwrap();
    Arc::clone(&registry.as_ref().unwrap().plugins[0])
}

#[test]
fn reload_changed_preserves_old_instance_on_failure_and_rebuilds_on_recovery() {
    let Some(bytes) = sample_wasm("hello_world.wasm") else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("hello_world.wasm");
    fs::write(&file, &bytes).unwrap();
    let manager = PluginManager::load_from_dir_with_sandbox(dir.path(), SandboxConfig::compat_default());
    assert_eq!(manager.plugin_count(), 1);
    let original = current_instance(&manager);

    let unchanged = manager.reload_changed();
    assert!(!unchanged.changed);
    assert_eq!(manager.stats().reloads, 0);

    fs::write(&file, [0x00, 0x61, 0x73, 0x6d, 0xff]).unwrap();
    let failed = manager.reload_changed();
    assert!(failed.changed);
    assert_eq!(failed.preserved, 1);
    assert_eq!(failed.loaded, 0);
    assert_eq!(manager.plugin_count(), 1);
    assert!(
        Arc::ptr_eq(&original, &current_instance(&manager)),
        "old instance must be preserved when reload fails"
    );

    fs::write(&file, &bytes).unwrap();
    let recovered = manager.reload_changed();
    assert!(recovered.changed);
    assert_eq!(recovered.loaded, 1);
    assert_eq!(recovered.preserved, 0);
    assert_eq!(manager.plugin_count(), 1);
    assert!(
        !Arc::ptr_eq(&original, &current_instance(&manager)),
        "recovered reload must swap in a fresh instance"
    );
    let stats = manager.stats();
    assert_eq!(stats.reloads, 2);
    assert_eq!(stats.reload_failures, 0);
}
