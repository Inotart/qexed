//! 真实 JVM 子进程集成测试（T3-0/T3-1 MVP）。
//!
//! 默认 `JAVA = C:\Users\12198\.jdks\openjdk-25.0.2\bin\java.exe`（可用 `JAVA` 覆盖）。
//! 若环境无 JDK、或 Java 桥/测试插件未编译，则优雅跳过并注明原因（Docker 无 JDK 场景）。

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use qexed_bukkit_host::bridge::{ActionBatch, EventBatch};
use qexed_bukkit_host::process::{DEFAULT_JAVA, ENV_JAVA, JvmBridgeConfig, JvmBridgeProcess};
use qexed_bukkit_host::DEFAULT_MAIN_CLASS;
use serde_json::{Value, json};

fn note(message: &str) {
    let mut stderr = std::io::stderr().lock();
    let _ = writeln!(stderr, "SKIP: {message}");
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

fn java_binary() -> PathBuf {
    std::env::var(ENV_JAVA)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_JAVA))
}

fn java_available(java: &Path) -> bool {
    Command::new(java)
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok()
}

fn bridge_config() -> Option<(JvmBridgeConfig, tempfile::TempDir)> {
    let java = java_binary();
    if !java_available(&java) {
        note(&format!("JDK unavailable (java={}); skipping real JVM integration test", java.display()));
        return None;
    }
    let classes = Path::new(env!("CARGO_MANIFEST_DIR")).join("build/classes");
    if !classes.join("qexed/bridge/Main.class").is_file() {
        note(&format!("bridge classes missing at {}; run build.ps1 / build.sh", classes.display()));
        return None;
    }
    let source_plugins = workspace_root().join("qexed-bukkit-bridge-tests/plugins");
    for name in ["T3SmokePlugin", "T3EventPlugin", "T3ChatFilterPlugin"] {
        if !source_plugins.join(format!("{name}.jar")).is_file() {
            note(&format!("test plugin jar {name}.jar missing; run qexed-bukkit-bridge-tests/build.ps1"));
            return None;
        }
    }
    // 每次测试复制到独立临时目录，避免并行测试互相污染 config.yml。
    let temp = tempfile::tempdir().ok()?;
    let plugins_dir = temp.path().join("plugins");
    std::fs::create_dir_all(&plugins_dir).ok()?;
    for name in ["T3SmokePlugin", "T3EventPlugin", "T3ChatFilterPlugin"] {
        std::fs::copy(
            source_plugins.join(format!("{name}.jar")),
            plugins_dir.join(format!("{name}.jar")),
        )
        .ok()?;
    }
    let filter_data = plugins_dir.join("T3ChatFilterPlugin");
    std::fs::create_dir_all(&filter_data).ok()?;
    std::fs::copy(
        source_plugins.join("T3ChatFilterPlugin/config.yml"),
        filter_data.join("config.yml"),
    )
    .ok()?;
    Some((
        JvmBridgeConfig {
            java,
            classpath: vec![classes],
            main_class: DEFAULT_MAIN_CLASS.to_string(),
            plugins_dir,
            extra_jvm_args: vec!["-Xmx256m".to_string()],
        },
        temp,
    ))
}

fn sample_player() -> Value {
    json!({
        "uuid": "00000000-0000-0000-0000-000000000001",
        "username": "Alice",
        "entity_id": 7,
        "dimension": "minecraft:overworld",
        "language": "zh-CN",
        "game_mode": 0,
        "x": 8.5,
        "y": 64.0,
        "z": 8.5,
        "yaw": 0.0,
        "pitch": 0.0,
        "on_ground": true
    })
}

fn call_json(bridge: &JvmBridgeProcess, method: &str, payload: &Value) -> Value {
    let bytes = bridge
        .call(method, &serde_json::to_vec(payload).unwrap())
        .unwrap_or_else(|err| panic!("call `{method}` failed: {err}"));
    serde_json::from_slice(&bytes).unwrap_or_else(|err| {
        panic!("invalid JSON from `{method}`: {err}: {}", String::from_utf8_lossy(&bytes))
    })
}

type PushLog = Arc<Mutex<Vec<(String, Vec<u8>)>>>;

fn system_messages(batch: &ActionBatch) -> Vec<String> {
    batch
        .actions
        .iter()
        .filter_map(|action| match action {
            qexed_bukkit_host::bridge::ExternalAction::SystemMessage(text) => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn system_messages_from_value(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.get("SystemMessage").and_then(Value::as_str).map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn full_protocol_round_trip_with_real_jvm() {
    let Some((config, _temp)) = bridge_config() else { return; };
    let pushes: PushLog = Arc::new(Mutex::new(Vec::new()));
    let collector = pushes.clone();
    let bridge = JvmBridgeProcess::new(config).with_timeout(Duration::from_secs(30));
    bridge.set_push_handler(move |event, payload| {
        collector.lock().unwrap().push((event.to_string(), payload.to_vec()));
    });

    // Ping / Describe
    bridge.ping().expect("ping");
    let methods = bridge.describe().expect("describe");
    for expected in ["dispatch", "plugins", "commands", "stats", "subscriptions", "push", "kill"] {
        assert!(methods.iter().any(|m| m == expected), "missing method {expected}: {methods:?}");
    }

    // plugin.yml 依赖拓扑与加载结果
    let plugins = call_json(&bridge, "plugins", &json!({}));
    assert_eq!(plugins["loaded"].as_array().unwrap().len(), 3, "loaded: {plugins}");
    assert!(plugins["failed"].as_array().unwrap().is_empty(), "failed: {plugins}");
    let commands = plugins["commands"].as_array().unwrap();
    for cmd in ["tbping", "tbevent", "tbfilter", "tbsched"] {
        assert!(commands.iter().any(|c| c == cmd), "missing command {cmd}: {commands:?}");
    }

    // 事件兴趣集（@EventHandler 反射上报）
    let subscriptions = call_json(&bridge, "subscriptions", &json!({}));
    let subs = subscriptions.as_array().unwrap();
    for expected in [
        "PlayerJoinEvent", "PlayerQuitEvent", "AsyncPlayerChatEvent",
        "PlayerCommandPreprocessEvent", "BlockBreakEvent", "EntityDamageByEntityEvent",
        "PlayerDeathEvent",
    ] {
        assert!(subs.iter().any(|s| s == expected), "missing subscription {expected}: {subs:?}");
    }
    for unexpected in ["PlayerMoveEvent", "InventoryClickEvent", "PlayerInteractEvent"] {
        assert!(!subs.iter().any(|s| s == unexpected), "unexpected subscription {unexpected}");
    }

    // dispatch: EventBatch JSON -> ActionBatch JSON
    let batch = EventBatch::from_json(
        &serde_json::to_vec(&json!({
            "events": [
                {"PlayerJoin": {"player": sample_player()}},
                {"Chat": {"player": sample_player(), "message": "badword spam here"}},
                {"Command": {"player": sample_player(), "command": "/tbping"}},
                {"BlockBreak": {"player": sample_player(), "x": 1, "y": 64, "z": 2,
                                "block_state": 1, "block_name": "minecraft:stone"}},
                {"PlayerAttack": {"player": sample_player(), "target": "minecraft:zombie",
                                  "target_entity_id": 42, "damage": 20.0}},
                {"PlayerDeath": {"player": sample_player(), "cause": "fall"}}
            ]
        }))
        .unwrap(),
    )
    .expect("valid EventBatch");
    let actions = bridge.dispatch(&batch).expect("dispatch");
    let messages = system_messages(&actions);
    assert!(messages.contains(&"hello, Alice".to_string()), "join message missing: {messages:?}");
    assert!(messages.contains(&"<Alice> [blocked]".to_string()), "chat filter missing: {messages:?}");
    assert!(messages.contains(&"TB_PING:pong".to_string()), "command missing: {messages:?}");
    assert!(messages.contains(&"RIP Alice".to_string()), "death message missing: {messages:?}");
    assert!(
        actions.actions.iter().any(|action| matches!(
            action,
            qexed_bukkit_host::bridge::ExternalAction::EntityAttackResult { entity_id: 42, cancel: false, damage: Some(10.0), .. }
        )),
        "attack damage clamp missing: {:?}",
        actions.actions
    );

    // 命令直调与配置往返
    let command_result = call_json(&bridge, "commands", &json!({
        "command": "/tbping direct",
        "player": sample_player()
    }));
    assert_eq!(command_result["handled"], true);
    assert!(system_messages_from_value(&command_result["actions"]).contains(&"TB_PING:direct".to_string()));
    let filter_result = call_json(&bridge, "commands", &json!({
        "command": "/tbfilter",
        "player": sample_player()
    }));
    assert!(
        system_messages_from_value(&filter_result["actions"])
            .iter()
            .any(|m| m == "TB_FILTER:spam:1:true"),
        "filter command result: {filter_result}"
    );
    assert!(_temp.path().join("plugins/T3SmokePlugin/config.yml").is_file(),
        "T3SmokePlugin.saveConfig did not write config.yml");

    // 调度器：runTask / runTaskLater / runTaskTimer / cancelTask
    let sched = call_json(&bridge, "commands", &json!({"command": "/tbsched"}));
    assert_eq!(sched["handled"], true);
    let mut scheduler_messages = Vec::new();
    for _ in 0..6 {
        let empty = EventBatch::from_json(br#"{"events":[]}"#).unwrap();
        scheduler_messages.extend(system_messages(&bridge.dispatch(&empty).expect("tick dispatch")));
    }
    assert!(scheduler_messages.iter().any(|m| m.ends_with("TBSCHED:now")), "{scheduler_messages:?}");
    assert!(scheduler_messages.iter().any(|m| m.ends_with("TBSCHED:later")), "{scheduler_messages:?}");
    assert!(scheduler_messages.iter().any(|m| m.ends_with("TBSCHED:timer:1")), "{scheduler_messages:?}");
    assert!(scheduler_messages.iter().any(|m| m.ends_with("TBSCHED:timer:2")), "{scheduler_messages:?}");
    assert_eq!(
        scheduler_messages.iter().filter(|m| m.contains("TBSCHED:timer:")).count(),
        2, "timer should be cancelled after 2 runs: {scheduler_messages:?}"
    );

    // Notify: PluginMessage -> STATUS_PUSH(SendPluginMessage)
    bridge.notify("PluginMessage", &serde_json::to_vec(&json!({
        "channel": "qexed:test",
        "player": sample_player(),
        "data": [80, 73, 78, 71] // "PING"
    })).unwrap()).expect("notify PluginMessage");
    bridge.notify("tick", b"{}").expect("notify tick");
    {
        let pushes = pushes.lock().unwrap();
        assert!(pushes.iter().any(|(event, payload)| {
            event == "SendPluginMessage"
                && String::from_utf8_lossy(payload).contains("\"qexed:test\"")
                && String::from_utf8_lossy(payload).contains("80,79,78,71")
        }), "expected SendPluginMessage push with PONG bytes: {pushes:?}");
    }
    call_json(&bridge, "push", &json!({"event": "Manual", "payload": {"x": 1}}));
    assert!(pushes.lock().unwrap().iter().any(|(event, _)| event == "Manual"));

    // 统计与优雅关闭
    let stats = call_json(&bridge, "stats", &json!({}));
    assert_eq!(stats["plugins_loaded"], 3);
    assert_eq!(stats["plugins_failed"], 0);
    assert!(stats["callbacks"].as_u64().unwrap() > 0);
    assert!(stats["dispatch_calls"].as_u64().unwrap() >= 1);
    bridge.shutdown();
    assert!(bridge.child_id().is_none(), "shutdown should terminate child");
}

#[test]
fn event_interest_filtering_produces_zero_callbacks() {
    let Some((config, _temp)) = bridge_config() else { return; };
    let bridge = JvmBridgeProcess::new(config).with_timeout(Duration::from_secs(30));
    let baseline = call_json(&bridge, "stats", &json!({}))["callbacks"].as_u64().unwrap();

    let batch = EventBatch::from_json(
        &serde_json::to_vec(&json!({
            "events": [
                {"PlayerMove": {"player": sample_player(), "previous": {"x": 0.0, "y": 64.0, "z": 0.0,
                    "yaw": 0.0, "pitch": 0.0, "on_ground": true}, "block_name": "minecraft:stone"}},
                {"ContainerClick": {"player": sample_player(), "slot": 0, "button": 0}},
                {"UseItemOn": {"player": sample_player(), "x": 0, "y": 64, "z": 0,
                    "block_state": 1, "block_name": "minecraft:stone", "hand": "main_hand", "sequence": 1}},
                {"PlayerTick": {"tick": 1, "player": sample_player()}}
            ]
        }))
        .unwrap(),
    )
    .unwrap();
    for _ in 0..5 {
        let actions = bridge.dispatch(&batch).expect("dispatch unsubscribed batch");
        assert!(actions.actions.is_empty(), "unsubscribed events produced actions: {actions:?}");
    }
    assert_eq!(
        call_json(&bridge, "stats", &json!({}))["callbacks"].as_u64().unwrap(),
        baseline,
        "unsubscribed events must produce zero callbacks"
    );

    let subscribed = EventBatch::from_json(
        &serde_json::to_vec(&json!({"events": [{"PlayerJoin": {"player": sample_player()}}]})).unwrap(),
    )
    .unwrap();
    let actions = bridge.dispatch(&subscribed).expect("dispatch subscribed");
    assert!(system_messages(&actions).contains(&"hello, Alice".to_string()));
    assert!(call_json(&bridge, "stats", &json!({}))["callbacks"].as_u64().unwrap() > baseline);
    bridge.shutdown();
}

fn kill_child(pid: u32) -> bool {
    #[cfg(windows)]
    {
        Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/F"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }
    #[cfg(not(windows))]
    {
        Command::new("kill")
            .args(["-9", &pid.to_string()])
            .status()
            .is_ok_and(|status| status.success())
    }
}

#[test]
fn child_process_kill_does_not_crash_host() {
    let Some((config, _temp)) = bridge_config() else { return; };
    let bridge = JvmBridgeProcess::new(config).with_timeout(Duration::from_secs(30));
    bridge.ping().expect("initial ping");
    let pid = bridge.child_id().expect("child pid");
    assert!(kill_child(pid), "failed to kill child pid {pid}");
    // 子进程被杀后：单次请求内自动检测、重起并恢复，宿主不崩溃。
    bridge.ping().expect("ping after external kill");
    assert!(bridge.crash_count() >= 1, "crash not observed");
    let plugins = call_json(&bridge, "plugins", &json!({}));
    assert_eq!(plugins["loaded"].as_array().unwrap().len(), 3);

    // 模拟 JVM 内部 System.exit(7) 崩溃
    let _ = bridge.call("kill", b"{}");
    bridge.ping().expect("ping after JVM exit");
    assert!(bridge.crash_count() >= 2, "second crash not observed");
    bridge.shutdown();
}
