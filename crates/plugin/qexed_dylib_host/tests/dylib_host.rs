//! `qexed_dylib_host` 集成测试：真实构建并加载 T1 ABI v1 `cdylib` 示例插件。
//!
//! 测试通过 `cargo build --offline --manifest-path` 将示例编译到临时目录，
//! 再将产物复制到各测试独立目录，断言完整生命周期、宿主扩展服务、事件扇出、
//! 多消费者 `QEXED_PLAY_EVENT_SERVICE` 兼容、安全热卸载与热重载。

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};

use qexed_dylib_host::{
    DYLIB_ABI_VERSION, DylibError, DylibEventHub, DylibPlugin, DylibPluginConfig, HostBridge,
    NATIVE_ABI_VERSION, resolve_library_candidates, safe_config_rel,
};
use qexed_kernel::{
    Capabilities, EntityState, KernelError, Plugin, PluginContext, PluginHost, PluginId,
    PluginManifest, RawId,
};
use qexed_sdk_core::CoreSdk;

const DEMO_ID: &str = "qexed.dylib.demo";
const PLAY_EVENTS_SERVICE: &str = "qexed.play.events";

/// 构建示例 `cdylib` 一次，并保留在进程临时目录直至进程退出。
struct DemoLibrary {
    path: PathBuf,
    build_dir: PathBuf,
}

impl Drop for DemoLibrary {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.build_dir);
    }
}

fn demo_library() -> &'static DemoLibrary {
    static LIB: OnceLock<DemoLibrary> = OnceLock::new();
    LIB.get_or_init(|| {
        let build_dir = temp_base("build");
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("examples/dylib_demo_plugin/Cargo.toml");
        let output = Command::new("cargo")
            .args([
                "build",
                "--offline",
                "--quiet",
                "--manifest-path",
                manifest.to_str().expect("utf-8 manifest path"),
            ])
            .env("CARGO_TARGET_DIR", &build_dir)
            .output()
            .expect("spawn cargo build for demo cdylib");
        assert!(
            output.status.success(),
            "building demo cdylib failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let file_name = format!(
            "{}qexed_dylib_demo_plugin{}",
            std::env::consts::DLL_PREFIX,
            std::env::consts::DLL_SUFFIX
        );
        let path = build_dir.join("debug").join(file_name);
        assert!(path.is_file(), "demo cdylib missing: {}", path.display());
        DemoLibrary { path, build_dir }
    })
}

fn temp_base(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "qexed_dylib_host_{label}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}

/// 为单个测试复制独立 DLL，避免 Windows/Linux 下同一库映射共享静态状态。
fn isolated_demo_library(label: &str) -> PathBuf {
    let base = temp_base(label);
    std::fs::create_dir_all(&base).unwrap();
    let target = base.join(format!(
        "{}qexed_dylib_demo_plugin{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    ));
    std::fs::copy(&demo_library().path, &target).unwrap();
    target
}

fn demo_capabilities() -> Capabilities {
    Capabilities {
        fs_read: vec!["config/**".to_string()],
        fs_write: vec!["config/**".to_string()],
        tick_budget_ms: Some(50.0),
        ..Capabilities::default()
    }
}

fn demo_manifest() -> PluginManifest {
    let entry = format!(
        "qexed_dylib_demo_plugin{}",
        std::env::consts::DLL_SUFFIX
    );
    PluginManifest::parse_toml(&format!(
        r#"
id = "{DEMO_ID}"
version = "0.1.0"
api = "0.1"
runtime = "dylib"
entry = "{entry}"

[capabilities]
"fs.read" = ["config/**"]
"fs.write" = ["config/**"]
tick_budget_ms = 50.0
"#
    ))
    .expect("valid dylib manifest")
}

#[derive(Default)]
struct DemoBridge {
    messages: Mutex<Vec<(String, String)>>,
    bars: Mutex<Vec<(String, String)>>,
    services: Mutex<Vec<(String, String)>>,
}

impl HostBridge for DemoBridge {
    fn send_player_message(&self, player: &str, message: &str) -> Result<(), String> {
        self.messages
            .lock()
            .unwrap()
            .push((player.to_string(), message.to_string()));
        Ok(())
    }

    fn set_boss_bar(&self, bar_id: &str, spec: &str) -> Result<(), String> {
        self.bars
            .lock()
            .unwrap()
            .push((bar_id.to_string(), spec.to_string()));
        Ok(())
    }

    fn online_players(&self) -> Result<String, String> {
        Ok(r#"[{"name":"Alice"}]"#.to_string())
    }

    fn lobby_state(&self) -> Result<String, String> {
        Ok(r#"{"server":"lobby"}"#.to_string())
    }

    fn call_service(&self, service: &str, method: &str, payload: &[u8]) -> Result<Vec<u8>, String> {
        self.services.lock().unwrap().push((
            format!("{service}.{method}"),
            String::from_utf8_lossy(payload).into_owned(),
        ));
        Ok(b"ok".to_vec())
    }
}

/// 测试用包装：保留 `Arc<Mutex<DylibPlugin>>` 以便直接访问宿主 API，
/// 同时由 `PluginHost` 正常驱动 `Plugin` 生命周期与注册项回滚。
struct SharedPlugin(Arc<Mutex<DylibPlugin>>);

impl Plugin for SharedPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        self.0.lock().unwrap().on_register(ctx)
    }

    fn on_enable(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        self.0.lock().unwrap().on_enable(ctx)
    }

    fn on_disable(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        self.0.lock().unwrap().on_disable(ctx)
    }

    fn on_unload(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        self.0.lock().unwrap().on_unload(ctx)
    }
}

fn json_field<'a>(value: &'a serde_json::Value, key: &str) -> &'a serde_json::Value {
    value
        .get(key)
        .unwrap_or_else(|| panic!("missing JSON field `{key}` in {value}"))
}

fn demo_config(root: &Path, bridge: Arc<DemoBridge>, hub: Option<DylibEventHub>) -> DylibPluginConfig {
    let mut config = DylibPluginConfig::new(DEMO_ID, root)
        .with_capabilities(demo_capabilities())
        .with_bridge(bridge);
    if let Some(hub) = hub {
        config = config.with_event_hub(hub);
    }
    config
}

#[test]
fn loads_real_cdylib_and_drives_full_lifecycle() {
    let lib = isolated_demo_library("lifecycle");
    let root = temp_base("lifecycle_root");
    let bridge = Arc::new(DemoBridge::default());
    let plugin = Arc::new(Mutex::new(
        DylibPlugin::from_file(demo_config(&root, bridge.clone(), None), &lib).unwrap(),
    ));
    assert_eq!(DYLIB_ABI_VERSION, NATIVE_ABI_VERSION);
    assert_eq!(plugin.lock().unwrap().host_api().abi_version, NATIVE_ABI_VERSION);
    assert!(plugin.lock().unwrap().raw_handle().is_none());
    assert!(matches!(
        plugin.lock().unwrap().health_check(),
        Err(DylibError::Inactive)
    ));

    let mut host = PluginHost::new(&root);
    let core = CoreSdk::new();
    host.shared().services().provide(Arc::new(core.clone())).unwrap();
    let id = host
        .add_plugin(demo_manifest(), Box::new(SharedPlugin(plugin.clone())))
        .unwrap();
    host.enable(&id).unwrap();

    {
        let guard = plugin.lock().unwrap();
        guard.health_check().unwrap();
        assert!(guard.raw_handle().is_some());
        assert!(guard.is_active());
        assert_eq!(guard.call("ping", b"").unwrap(), b"pong".to_vec());
    }

    // 内核 tick → qexed_native_tick → 插件状态 JSON。
    host.shared().run_live_tick();
    let state: serde_json::Value = serde_json::from_str(
        &core.invoke_server_command("dylibdemo", &["hello"]).unwrap(),
    )
    .unwrap();
    assert_eq!(json_field(&state, "phase"), "ticking");
    assert_eq!(json_field(&state, "loads"), 1);
    assert_eq!(json_field(&state, "ticks"), 1);
    assert_eq!(json_field(&state, "args"), r#"["hello"]"#);
    assert_eq!(
        json_field(&state, "subscriptions"),
        &serde_json::json!(["tick", "custom_ping"])
    );
    assert_eq!(json_field(&state, "config_read"), "phase=registered\n");

    // 扩展宿主服务全部经 ABI v1 `call_service` 调用并记录在插件状态中。
    let host_calls = json_field(&state, "host_calls")
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|value| value.as_str())
        .collect::<Vec<_>>();
    for expected in [
        "qexed.host.status.health",
        "qexed.host.events.subscribe",
        "qexed.host.players.online_players",
        "qexed.host.lobby.state",
        "qexed.host.message.send_player_message",
        "qexed.host.bossbar.set_boss_bar",
    ] {
        assert!(
            host_calls.contains(&expected),
            "missing host service `{expected}` in {host_calls:?}"
        );
    }
    assert_eq!(
        bridge.messages.lock().unwrap().as_slice(),
        &[("Alice".to_string(), "greetings from dylib".to_string())]
    );
    assert_eq!(bridge.bars.lock().unwrap().len(), 1);
    assert_eq!(
        json_field(&state, "online_players"),
        r#"[{"name":"Alice"}]"#
    );
    assert_eq!(json_field(&state, "lobby_state"), r#"{"server":"lobby"}"#);

    // dispatch（EventBatch → ActionBatch）与 health 方法。
    let batch = br#"{"events":[{"kind":"a"},{"kind":"b"}]}"#;
    let actions: serde_json::Value =
        serde_json::from_slice(&plugin.lock().unwrap().dispatch_event(batch).unwrap()).unwrap();
    assert_eq!(json_field(&actions, "actions").as_array().unwrap().len(), 2);
    let remote_actions: serde_json::Value =
        serde_json::from_slice(&core.call_remote(DEMO_ID, "dispatch", batch).unwrap()).unwrap();
    assert_eq!(remote_actions, actions);
    let health: serde_json::Value =
        serde_json::from_slice(&plugin.lock().unwrap().call("health", b"").unwrap()).unwrap();
    assert_eq!(json_field(&health, "ok"), true);
    assert_eq!(json_field(&health, "abi_version"), 1);

    // 可选符号适配器：实体批量行为与区块源。
    let behavior = plugin.lock().unwrap().entity_behavior().unwrap();
    let mut entities = [EntityState {
        entity_id: 7,
        type_raw_id: RawId(1),
        pos: [1.0, 64.0, 2.0],
        yaw: 0.0,
        pitch: 0.0,
        alive: true,
    }];
    behavior.tick_batch(&mut entities);
    assert_eq!(entities[0].pos[1], 65.0);
    assert_eq!(entities[0].yaw, 1.0);
    let chunk = plugin.lock().unwrap().chunk_source().unwrap();
    assert_eq!(
        chunk.generate_chunk_in("minecraft:overworld", 3, 4).unwrap(),
        b"DYLIB_CHUNK:3:4"
    );
    drop(chunk);
    drop(behavior);

    // 安全热卸载：禁用后释放库、清理命令与远程服务、写出 unloaded.txt。
    host.disable(&id).unwrap();
    assert!(!plugin.lock().unwrap().is_active());
    assert!(matches!(
        plugin.lock().unwrap().health_check(),
        Err(DylibError::Inactive)
    ));
    assert_eq!(
        std::fs::read_to_string(root.join("plugins").join(DEMO_ID).join("config/unloaded.txt"))
            .unwrap(),
        "unloaded"
    );
    assert!(core.invoke_server_command("dylibdemo", &[]).is_none());

    // 热重载：重新 enable 时重新 dlopen，重新注册 remotes/系统/命令。
    host.enable(&id).unwrap();
    {
        let guard = plugin.lock().unwrap();
        guard.health_check().unwrap();
        assert_eq!(guard.call("ping", b"").unwrap(), b"pong".to_vec());
    }
    let state2: serde_json::Value =
        serde_json::from_str(&core.invoke_server_command("dylibdemo", &[]).unwrap()).unwrap();
    // 热重载后 DLL 静态状态可能随 os 卸载策略重置，因此只断言重新进入活跃生命周期。
    assert!(json_field(&state2, "loads").as_u64().unwrap() >= 1);
    assert!(matches!(
        json_field(&state2, "phase").as_str(),
        Some("registered" | "enabled" | "created")
    ));

    host.unload(&id).unwrap();
    assert!(host.list().is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn event_hub_fans_out_for_play_event_service() {
    let lib = isolated_demo_library("hub");
    let root = temp_base("hub_root");
    let hub = DylibEventHub::new();
    let bridge = Arc::new(DemoBridge::default());
    let plugin = Arc::new(Mutex::new(
        DylibPlugin::from_file(demo_config(&root, bridge, Some(hub.clone())), &lib).unwrap(),
    ));
    let mut host = PluginHost::new(&root);
    let core = CoreSdk::new();
    host.shared().services().provide(Arc::new(core.clone())).unwrap();
    let id = host
        .add_plugin(demo_manifest(), Box::new(SharedPlugin(plugin.clone())))
        .unwrap();
    host.enable(&id).unwrap();

    // on_register 已自动绑定 config.id；再以两个合成消费者 id 验证多消费者扇出。
    plugin
        .lock()
        .unwrap()
        .attach_to_hub(&hub, PluginId::new("consumer.a"));
    plugin
        .lock()
        .unwrap()
        .attach_to_hub(&hub, PluginId::new("consumer.b"));
    assert_eq!(hub.consumer_count(), 3);
    hub.unregister(&PluginId::new(DEMO_ID));
    assert_eq!(hub.consumer_count(), 2);

    let batch = br#"{"events":[{"kind":"join"},{"kind":"chat"},{"kind":"attack"}]}"#;
    let results = hub.dispatch(batch);
    assert_eq!(results.len(), 2);
    for (_, result) in &results {
        let value: serde_json::Value = serde_json::from_slice(result.as_ref().unwrap()).unwrap();
        assert_eq!(json_field(&value, "actions").as_array().unwrap().len(), 3);
    }

    // 将枢纽作为 QEXED_PLAY_EVENT_SERVICE 注册，验证 EventBatch → ActionBatch 合并。
    core.register_remote_service(&PluginId::new("dylib.hub"), PLAY_EVENTS_SERVICE, Arc::new(hub.clone()))
        .unwrap();
    let merged: serde_json::Value =
        serde_json::from_slice(&core.call_remote(PLAY_EVENTS_SERVICE, "dispatch", batch).unwrap())
            .unwrap();
    assert_eq!(json_field(&merged, "actions").as_array().unwrap().len(), 6);

    hub.unregister(&PluginId::new("consumer.a"));
    hub.unregister(&PluginId::new("consumer.b"));
    host.unload(&id).unwrap();
    assert_eq!(hub.consumer_count(), 0);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn rejects_incompatible_abi_and_unsafe_paths() {
    let lib = isolated_demo_library("reject");
    let root = temp_base("reject_root");
    let bridge = Arc::new(DemoBridge::default());

    let mismatch = DylibPlugin::from_file(
        DylibPluginConfig::new("other.plugin", &root).with_bridge(bridge.clone()),
        &lib,
    );
    assert!(matches!(
        mismatch,
        Err(DylibError::DescribeIdMismatch { describe, manifest })
            if describe == DEMO_ID && manifest == "other.plugin"
    ));

    let bogus = root.join("bogus.dll");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(&bogus, b"not a dll").unwrap();
    assert!(matches!(
        DylibPlugin::from_file(
            demo_config(&root, bridge.clone(), None),
            &bogus
        ),
        Err(DylibError::Load { .. })
    ));
    assert!(matches!(
        DylibPlugin::from_file(
            demo_config(&root, bridge, None),
            &root.join("not_a_library.txt")
        ),
        Err(DylibError::InvalidPath { .. })
    ));

    assert_eq!(safe_config_rel("../escape"), None);
    assert_eq!(safe_config_rel("/abs.txt"), None);
    assert_eq!(safe_config_rel("sub/ok.txt"), Some(PathBuf::from("sub/ok.txt")));
    assert!(resolve_library_candidates(Path::new("../demo/demo"), &root).is_err());

    let _ = std::fs::remove_dir_all(&root);
}
