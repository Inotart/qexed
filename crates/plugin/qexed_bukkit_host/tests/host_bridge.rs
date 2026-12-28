//! 宿主侧 `qexed_bukkit_host` 与真实 JVM 桥的端到端契约测试（opt-in）。
//!
//! 无 JDK 或 Java 桥/测试插件未编译时优雅跳过（`SKIP:`）。
//! 验证：`RemoteService::methods`/`describe`、`call("dispatch", EventBatch)`、
//! `notify("reload")` 自动重启、JVM 崩溃检测与自动重启、`shutdown` 回收子进程；
//! 全程不加载任何 JVM/JNI 库到宿主进程。

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use qexed_bukkit_host::config::{DEFAULT_MAIN_CLASS, ENV_JAVA, BridgeLaunch};
use qexed_bukkit_host::plugin::BukkitBridgePlugin;
use qexed_bukkit_host::{JvmBridgeConfig, manifest, should_register};
use qexed_plugin_api::{ActionBatch, DISPATCH_METHOD, EventBatch};
use qexed_sdk_core::RemoteService;
use serde_json::Value;

fn skip(message: &str) {
    let mut stderr = std::io::stderr().lock();
    let _ = writeln!(stderr, "SKIP: {message}");
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .expect("workspace base")
        .to_path_buf()
}

fn java_binary() -> PathBuf {
    std::env::var(ENV_JAVA)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            if cfg!(windows) {
                PathBuf::from(r"C:\Users\12198\.jdks\openjdk-25.0.2\bin\java.exe")
            } else {
                PathBuf::from("java")
            }
        })
}

fn minimal_event_batch() -> Vec<u8> {
    EventBatch {
        events: vec![qexed_plugin_api::ExternalEvent::PlayerJoin {
            player: qexed_plugin_api::ExternalPlayer {
                uuid: "00000000-0000-0000-0000-000000000001".into(),
                username: "Alice".into(),
                entity_id: 7,
                dimension: "minecraft:overworld".into(),
                language: "zh-CN".into(),
                game_mode: 0,
                x: 8.5,
                y: 64.0,
                z: 8.5,
                yaw: 0.0,
                pitch: 0.0,
                on_ground: true,
            },
        }],
    }
    .to_json()
}

#[test]
fn opt_in_detection_and_manifest() {
    let root = Path::new("D:/nonexistent-qexed-root");
    assert!(!should_register(root));
    let manifest = manifest();
    assert_eq!(manifest.id, "qexed.bukkit_bridge_host");
    assert_eq!(manifest.provides.services, ["qexed.bukkit_bridge"]);
}

#[test]
fn host_remote_service_contract_with_real_jvm() {
    let java = java_binary();
    if !Command::new(&java)
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok()
    {
        skip(&format!("JDK unavailable (java={})", java.display()));
        return;
    }
    let root = workspace_root();
    let classes = root.join("plugins/bukkit-bridge/build/classes");
    if !classes.join("qexed/bridge/Main.class").is_file() {
        skip(&format!(
            "bridge classes missing at {}; run build.ps1",
            classes.display()
        ));
        return;
    }
    let source_plugins = root.join("qexed-bukkit-bridge-tests/plugins");
    let plugin_names = ["T3SmokePlugin", "T3EventPlugin"];
    for name in plugin_names {
        if !source_plugins.join(format!("{name}.jar")).is_file() {
            skip(&format!("test plugin jar {name}.jar missing; run build.ps1"));
            return;
        }
    }

    let temp = std::env::temp_dir().join(format!("qexed-bukkit-host-test-{}", std::process::id()));
    let plugins_dir = temp.join("plugins");
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(&plugins_dir).expect("create temp plugins dir");
    for name in plugin_names {
        std::fs::copy(
            source_plugins.join(format!("{name}.jar")),
            plugins_dir.join(format!("{name}.jar")),
        )
        .expect("copy test plugin jar");
    }
    let config = JvmBridgeConfig::new(
        BridgeLaunch::Java {
            java,
            classpath: vec![classes],
            main_class: DEFAULT_MAIN_CLASS.to_string(),
            extra_jvm_args: vec!["-Xmx256m".to_string()],
        },
        plugins_dir,
    );
    let plugin = BukkitBridgePlugin::with_timeout(config, Duration::from_secs(20));
    let service = plugin.service();
    service.process().ping().expect("host service ping");

    // Describe / methods
    let methods = RemoteService::methods(&service);
    for expected in ["dispatch", "plugins", "commands", "stats"] {
        assert!(methods.iter().any(|m| m == expected), "missing {expected}");
    }
    let described: Value = serde_json::from_slice(
        &RemoteService::call(&service, "describe", b"{}").expect("describe"),
    )
    .expect("describe JSON");
    assert!(described.as_array().is_some_and(|items| items
        .iter()
        .any(|item| item.as_str() == Some(DISPATCH_METHOD))));

    // dispatch(EventBatch JSON) -> ActionBatch JSON
    let actions_bytes = RemoteService::call(&service, DISPATCH_METHOD, &minimal_event_batch())
        .expect("dispatch");
    let actions = ActionBatch::from_json(&actions_bytes).expect("ActionBatch JSON");
    let messages: Vec<String> = actions
        .actions
        .iter()
        .filter_map(|action| match action {
            qexed_plugin_api::ExternalAction::SystemMessage(text) => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert!(
        messages.iter().any(|m| m == "hello, Alice"),
        "expected T3SmokePlugin join message: {messages:?}"
    );

    // notify("reload") -> 重启子进程并重新加载插件
    RemoteService::notify(&service, "reload", b"{}").expect("reload");
    let plugins: Value = serde_json::from_slice(
        &RemoteService::call(&service, "plugins", b"{}").expect("plugins after reload"),
    )
    .expect("plugins JSON");
    assert_eq!(plugins["loaded"].as_array().map(Vec::len), Some(2));
    let actions_after_reload =
        RemoteService::call(&service, DISPATCH_METHOD, &minimal_event_batch())
            .expect("dispatch after reload");
    assert!(ActionBatch::from_json(&actions_after_reload).is_ok());

    // 崩溃隔离：JVM System.exit(7) 后宿主不崩溃，自动重启
    let crash_before = service.process().crash_count();
    let _ = RemoteService::call(&service, "kill", b"{}");
    assert!(service.process().crash_count() > crash_before);
    let plugins_after_crash: Value = serde_json::from_slice(
        &RemoteService::call(&service, "plugins", b"{}").expect("plugins after crash restart"),
    )
    .expect("plugins JSON after crash");
    assert_eq!(plugins_after_crash["loaded"].as_array().map(Vec::len), Some(2));

    service.process().shutdown();
    assert_eq!(service.process().child_id(), None);
    let _ = std::fs::remove_dir_all(&temp);
}
