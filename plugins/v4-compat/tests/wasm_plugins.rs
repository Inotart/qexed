//! 29 个 v4 WASM 插件在独立进程插件中的真实加载与命令派发回归。

use std::path::PathBuf;
use std::sync::Arc;

use qexed_plugin_api::{
    ActionBatch, EventBatch, ExternalAction, ExternalEvent, ExternalPlayer, ExternalPose,
};
use qexed_v4_compat::{PluginManager, SandboxConfig, bridge};

fn wasm_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("QEXED_V4_WASM_DIR") {
        return PathBuf::from(dir);
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../v4/target/wasm32-unknown-unknown/release")
}

/// 未构建示例插件时优雅跳过；设置 `QEXED_V4_WASM_DIR` 可指向独立仓库的产物目录。
fn require_wasm_dir() -> Option<PathBuf> {
    let dir = wasm_dir();
    let count = std::fs::read_dir(&dir)
        .ok()
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.path().extension().is_some_and(|ext| ext == "wasm"))
                .count()
        })
        .unwrap_or(0);
    if count < 29 {
        qexed_log::stderr_line(&format!(
            "skipping v4 wasm plugin tests: set QEXED_V4_WASM_DIR or build qexed-example-demo-plugins (found {count}/29 wasm in {})",
            dir.display()
        ));
        return None;
    }
    Some(dir)
}

fn player() -> ExternalPlayer {
    ExternalPlayer {
        uuid: uuid::Uuid::new_v4().to_string(),
        username: "Steve".to_string(),
        entity_id: 1,
        dimension: "minecraft:overworld".to_string(),
        language: "zh-CN".to_string(),
        game_mode: 0,
        x: 8.5,
        y: 64.0,
        z: 8.5,
        yaw: 0.0,
        pitch: 0.0,
        on_ground: true,
    }
}

fn isolate_config_root() {
    static ROOT: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
    let dir = ROOT.get_or_init(|| tempfile::tempdir().unwrap());
    // Rust 2024 下 set_var 为 unsafe；仅影响本测试二进制的插件配置隔离。
    unsafe { std::env::set_var("QEXED_CONFIG_ROOT", dir.path()) };
}

#[test]
fn loads_all_v4_wasm_plugins_and_dispatches_creature_game_command() {
    isolate_config_root();
    let Some(dir) = require_wasm_dir() else {
        return;
    };
    let manager = Arc::new(PluginManager::load_from_dir(&dir));
    assert_eq!(manager.plugin_count(), 29);
    assert!(bridge::install(manager.clone()));
    let p = player();

    let request = EventBatch {
        events: vec![ExternalEvent::Command {
            player: p.clone(),
            command: "creature menu".to_string(),
        }],
    };
    let bytes = bridge::dispatch_bytes(&manager, &request.to_json()).unwrap();
    let actions = ActionBatch::from_json(&bytes).unwrap().actions;
    assert!(
        !actions.is_empty(),
        "/creature menu should produce at least one plugin action"
    );
    assert!(
        actions.iter().any(|action| matches!(
            action,
            ExternalAction::OpenMenu(_) | ExternalAction::SystemMessage(_)
        )),
        "unexpected actions: {actions:?}"
    );

    let join = EventBatch {
        events: vec![ExternalEvent::PlayerJoin { player: p.clone() }],
    };
    let bytes = bridge::dispatch_bytes(&manager, &join.to_json()).unwrap();
    let join_actions = ActionBatch::from_json(&bytes).unwrap().actions;
    assert!(!join_actions.is_empty(), "join should announce plugin commands");

    let tick = EventBatch {
        events: vec![ExternalEvent::PlayerTick {
            tick: 20,
            player: p.clone(),
        }],
    };
    let _ = bridge::dispatch_bytes(&manager, &tick.to_json()).unwrap();
    let leave = EventBatch {
        events: vec![ExternalEvent::PlayerLeave { player: p }],
    };
    let _ = bridge::dispatch_bytes(&manager, &leave.to_json()).unwrap();
}

#[test]
fn undeclared_commands_do_not_leak_skyblock_help() {
    isolate_config_root();
    let Some(dir) = require_wasm_dir() else {
        return;
    };
    let manager = Arc::new(PluginManager::load_from_dir(&dir));
    assert_eq!(manager.plugin_count(), 29);
    assert!(bridge::install(manager.clone()));
    let p = player();
    // 先 drain `qexed_plugin_init` 阶段入队的场馆方块/实体 pending 动作。
    let drain = EventBatch {
        events: vec![ExternalEvent::PlayerLeave { player: p.clone() }],
    };
    let _ = bridge::dispatch_bytes(&manager, &drain.to_json()).unwrap();

    let dispatch = |command: &str| -> Vec<ExternalAction> {
        let batch = EventBatch {
            events: vec![ExternalEvent::Command {
                player: p.clone(),
                command: command.to_string(),
            }],
        };
        let bytes = bridge::dispatch_bytes(&manager, &batch.to_json()).unwrap();
        ActionBatch::from_json(&bytes).unwrap().actions
    };
    let skyblock_messages = |actions: &[ExternalAction]| -> Vec<String> {
        actions
            .iter()
            .filter_map(|action| match action {
                ExternalAction::SystemMessage(text) if text.contains("Skyblock") => Some(text.clone()),
                _ => None,
            })
            .collect()
    };

    // /help 与未知命令未由任何插件声明，应交给宿主内置处理，不产生插件动作。
    assert!(dispatch("help").is_empty(), "/help must not be handled by plugins");
    assert!(dispatch("totally_unknown_command").is_empty());
    // 已声明命令也不应收到 Skyblock 的垃圾回复。
    assert!(
        skyblock_messages(&dispatch("xiangqi")).is_empty(),
        "/xiangqi must not leak Skyblock help"
    );
    // 声明命令的插件仍正常响应。
    let help = dispatch("skyblock");
    assert!(
        skyblock_messages(&help)
            .iter()
            .any(|text| text.contains("/skyblock help")),
        "expected skyblock help: {help:?}"
    );
    let island = dispatch("island");
    assert!(
        island.iter().any(|action| matches!(
            action,
            ExternalAction::SystemMessage(text) if text.contains("Island")
        )),
        "expected island info: {island:?}"
    );
}

#[test]
fn player_move_event_reaches_plugins_without_world_access() {
    isolate_config_root();
    let Some(dir) = require_wasm_dir() else {
        return;
    };
    let manager = Arc::new(PluginManager::load_from_dir(&dir));
    assert!(bridge::install(manager.clone()));
    let p = player();
    let batch = EventBatch {
        events: vec![ExternalEvent::PlayerMove {
            player: p.clone(),
            previous: ExternalPose {
                x: 8.5,
                y: 64.0,
                z: 8.5,
                yaw: 0.0,
                pitch: 0.0,
                on_ground: true,
            },
            block_name: "minecraft:stone".to_string(),
        }],
    };
    let bytes = bridge::dispatch_bytes(&manager, &batch.to_json()).unwrap();
    assert!(ActionBatch::from_json(&bytes).is_ok());
}

#[test]
fn compat_sandbox_loads_all_plugins_with_interest_filtering_and_reload_noop() {
    isolate_config_root();
    let Some(dir) = require_wasm_dir() else {
        return;
    };
    let manager = Arc::new(PluginManager::load_from_dir_with_sandbox(
        &dir,
        SandboxConfig::compat_default(),
    ));
    assert_eq!(manager.plugin_count(), 29);
    assert!(bridge::install(manager.clone()));

    let p = player();
    let batch = EventBatch {
        events: vec![
            ExternalEvent::PlayerJoin { player: p.clone() },
            ExternalEvent::Command {
                player: p.clone(),
                command: "creature menu".to_string(),
            },
            ExternalEvent::PlayerLeave { player: p },
        ],
    };
    let bytes = bridge::dispatch_bytes(&manager, &batch.to_json()).unwrap();
    assert!(ActionBatch::from_json(&bytes).is_ok());

    let stats = manager.stats();
    assert!(stats.event_dispatches > 0);
    assert_eq!(stats.candidate_plugins, 29 * stats.event_dispatches);
    assert!(
        stats.selected_subscribers < stats.candidate_plugins,
        "interest filtering must avoid scanning all 29 plugins for every event: {stats:?}"
    );
    assert_eq!(stats.plugin_errors, 0, "no plugin should trap under default budget");
    assert_eq!(stats.capability_denials, 0);

    let reload = manager.reload_changed();
    assert!(!reload.changed, "unchanged wasm directory must not rebuild");
    assert_eq!(manager.stats().reloads, 0);
}
