//! T3 宿主接线验证：进程插件清单服务声明 + 进程插件 v1 帧往返（opt-in JVM 可用时）。

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use qexed_kernel::manifest::{PluginManifest, PluginRuntime};
use qexed_plugin::process::{
    OP_CALL, OP_SHUTDOWN, STATUS_OK, decode_process_response,
    encode_call_request, encode_describe_request, encode_ping_request, encode_shutdown_request,
    read_process_frame, write_process_frame,
};
use qexed_plugin_api::{ActionBatch, EventBatch, ExternalEvent, ExternalPlayer, PLAY_EVENTS_SERVICE};

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

fn note(message: &str) {
    let mut err = io::stderr().lock();
    let _ = writeln!(err, "SKIP: {message}");
}

#[test]
fn manifest_declares_play_events_process_service() {
    let text = include_str!("../plugin.toml");
    let manifest = PluginManifest::parse_toml(text).expect("valid plugin manifest");
    assert_eq!(manifest.id, "qexed.bukkit.bridge");
    assert_eq!(manifest.runtime, PluginRuntime::Process);
    assert_eq!(manifest.entry.as_deref(), Some("qexed-bukkit-bridge-host"));
    assert!(
        manifest.provides.services.iter().any(|s| s == PLAY_EVENTS_SERVICE),
        "manifest must provide {PLAY_EVENTS_SERVICE}"
    );
}

#[test]
fn process_plugin_roundtrips_dispatch_through_jvm_bridge() {
    let root = workspace_root();
    let classes = root.join("plugins/bukkit-bridge/build/classes");
    let plugins = root.join("qexed-bukkit-bridge-tests/plugins");
    if !classes.join("qexed/bridge/Main.class").is_file()
        || !plugins.join("T3SmokePlugin.jar").is_file()
    {
        note("JVM bridge classes or test plugin jars missing; run build.ps1 / build.sh first");
        return;
    }
    let java = std::env::var("QEXED_BUKKIT_BRIDGE_JAVA").unwrap_or_else(|_| {
        let from_home = std::env::var("JAVA_HOME")
            .ok()
            .map(|h| PathBuf::from(h).join("bin/java").to_string_lossy().into_owned());
        from_home.unwrap_or_else(|| "java".to_string())
    });
    if Command::new(&java).arg("-version").output().is_err() {
        note(&format!("java binary `{java}` unavailable"));
        return;
    }

    let mut child = match Command::new(env!("CARGO_BIN_EXE_qexed-bukkit-bridge-host"))
        .env("QEXED_BUKKIT_BRIDGE_JAVA", &java)
        .env("QEXED_BUKKIT_BRIDGE_CLASSES", &classes)
        .env("QEXED_BUKKIT_BRIDGE_PLUGINS", &plugins)
        .env("QEXED_BUKKIT_BRIDGE_TIMEOUT_MS", "10000")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
    {
        Ok(child) => child,
        Err(err) => {
            note(&format!("spawn host process failed: {err}"));
            return;
        }
    };
    let mut stdin = child.stdin.take().expect("child stdin");
    let mut stdout = child.stdout.take().expect("child stdout");

    let mut request = |seq: u32, body: Vec<u8>| -> Vec<u8> {
        write_process_frame(&mut stdin, &body).expect("write frame");
        let reply = read_process_frame(&mut stdout)
            .expect("read frame")
            .expect("response frame");
        let parsed = decode_process_response(&reply).expect("decode response");
        assert_eq!(parsed.seq, seq);
        assert_eq!(parsed.status, STATUS_OK);
        parsed.body
    };

    assert!(request(1, encode_ping_request(1)).is_empty());
    let describe = request(2, encode_describe_request(2));
    assert!(String::from_utf8_lossy(&describe).contains("dispatch"));

    let event = ExternalEvent::Command {
        player: ExternalPlayer {
            uuid: "00000000-0000-0000-0000-000000000001".into(),
            username: "Alice".into(),
            entity_id: 1,
            dimension: "minecraft:overworld".into(),
            language: "en_us".into(),
            game_mode: 0,
            x: 0.0,
            y: 64.0,
            z: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            on_ground: true,
        },
        command: "tbping".into(),
    };
    let payload = EventBatch { events: vec![event] }.to_json();
    let call = encode_call_request(3, "dispatch", &payload);
    assert_eq!(call[5], OP_CALL);
    let reply = request(3, call);
    let actions = serde_json::from_slice::<ActionBatch>(&reply).expect("action batch json");
    assert!(
        actions
            .actions
            .iter()
            .any(|a| format!("{a:?}").contains("T3Smoke") || format!("{a:?}").contains("pong")),
        "expected plugin action from JVM bridge, got: {:?}",
        actions.actions
    );

    let _ = write_process_frame(&mut stdin, &encode_shutdown_request(4));
    assert_eq!(encode_shutdown_request(4)[5], OP_SHUTDOWN);
    let _ = child.wait();
}
