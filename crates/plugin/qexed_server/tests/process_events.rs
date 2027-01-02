//! 由原 `runtime = "process"` 外部事件进程端到端测试迁移至内核态等价验证。
//!
//! IPC 进程桥已移除，保留核心不变量：
//! - 真实 `qexed_server` 进程从 `<root>/plugins` 发现并干净加载独立内核态 WASM 插件；
//! - 中性批量事件协议（`EventBatch`/`ActionBatch` 经 `qexed.play.events` 远程服务）
//!   完成事件批处理并返回插件动作；
//! - WASM 插件切换主区块引擎后，禁用/清理回退原版引擎；
//! - 无外部事件服务时服务端保持默认原版行为。

use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use qexed_kernel::{ChunkSource, EngineMode, KernelError, Plugin, PluginContext, PluginId, PluginManifest};
use qexed_play_world::external_bridge::{self, ExternalAction, ExternalEvent, ExternalPlayer};
use qexed_plugin::{PluginManager, StaticLoader};
use qexed_sdk_core::{CoreSdk, RemoteService};
use qexed_world_plugin::{VanillaChunkSource, VanillaWorldPlugin, WorldConfig};

const PLAY_EVENTS_SERVICE: &str = "qexed.play.events";
const DISPATCH_METHOD: &str = "dispatch";

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .expect("free port")
        .local_addr()
        .unwrap()
        .port()
}

fn temp_root(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qexed_kernel_events_{label}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn uleb(mut value: usize, out: &mut Vec<u8>) {
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if value == 0 {
            break;
        }
    }
}

fn section(id: u8, body: &[u8], out: &mut Vec<u8>) {
    out.push(id);
    uleb(body.len(), out);
    out.extend_from_slice(body);
}

fn name(text: &str, out: &mut Vec<u8>) {
    uleb(text.len(), out);
    out.extend_from_slice(text.as_bytes());
}

/// 最小核心 WASM 模块：导入 `qexed.host_chunk_output_write`，输出 `OK`，`x < 0` 返回 1。
fn minimal_wasm_module() -> Vec<u8> {
    let mut out = vec![0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00];

    let mut types = Vec::new();
    uleb(2, &mut types);
    types.extend_from_slice(&[0x60, 0x02, 0x7f, 0x7f, 0x01, 0x7f]); // (i32, i32) -> i32
    types.extend_from_slice(&[0x60, 0x00, 0x01, 0x7f]); // () -> i32
    section(1, &types, &mut out);

    let mut imports = Vec::new();
    uleb(1, &mut imports);
    name("qexed", &mut imports);
    name("host_chunk_output_write", &mut imports);
    imports.extend_from_slice(&[0x00, 0x00]);
    section(2, &imports, &mut out);

    let mut funcs = Vec::new();
    uleb(1, &mut funcs);
    funcs.push(0x00);
    section(3, &funcs, &mut out);

    section(5, &[0x01, 0x00, 0x01], &mut out); // 1 页内存

    let mut exports = Vec::new();
    uleb(2, &mut exports);
    name("memory", &mut exports);
    exports.extend_from_slice(&[0x02, 0x00]);
    name("qexed_generate_chunk", &mut exports);
    exports.extend_from_slice(&[0x00, 0x01]);
    section(7, &exports, &mut out);

    let mut body = vec![0x00];
    body.extend_from_slice(&[0x41, 0x00, 0x41, 0xcf, 0x00, 0x3a, 0x00, 0x00]); // memory[0] = 'O'
    body.extend_from_slice(&[0x41, 0x01, 0x41, 0xcb, 0x00, 0x3a, 0x00, 0x00]); // memory[1] = 'K'
    body.extend_from_slice(&[0x41, 0x00, 0x41, 0x02, 0x10, 0x00, 0x1a]); // output_write(0, 2)
    body.extend_from_slice(&[0x20, 0x00, 0x41, 0x00, 0x48]); // x < 0
    body.extend_from_slice(&[0x04, 0x40, 0x41, 0x01, 0x0f, 0x0b]); // return 1
    body.extend_from_slice(&[0x41, 0x00, 0x0b]);

    let mut codes = Vec::new();
    uleb(1, &mut codes);
    uleb(body.len(), &mut codes);
    codes.extend_from_slice(&body);
    section(10, &codes, &mut out);

    out
}

fn install_wasm_plugin(root: &Path) {
    let plugin_dir = root.join("plugins").join("kernel.wasm.events");
    std::fs::create_dir_all(&plugin_dir).unwrap();
    std::fs::write(plugin_dir.join("plugin.wasm"), minimal_wasm_module()).unwrap();
    std::fs::write(
        plugin_dir.join("plugin.toml"),
        r#"id = "test.kernel.wasm"
version = "0.1.0"
api = "0.1"
runtime = "wasm"
entry = "plugin.wasm"

[dependencies]
"qexed.world.vanilla" = "^0.1"
"#,
    )
    .unwrap();
}

fn wait_for_port(port: u16, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return true;
        }
        thread::sleep(Duration::from_millis(50));
    }
    false
}

fn start_server(root: &Path, bind: u16) -> (ChildGuard, PathBuf) {
    let stdout_path = root.join("server.out.log");
    let stdout = std::fs::File::create(&stdout_path).unwrap();
    let stderr = std::fs::File::create(root.join("server.err.log")).unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_qexed_server"))
        .current_dir(root)
        .env("QEXED_ROOT", root)
        .env("QEXED_CONFIG_ROOT", root)
        .env("QEXED_BIND", format!("127.0.0.1:{bind}"))
        .env("QEXED_PLAY_VIEW_RADIUS", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr))
        .spawn()
        .expect("spawn qexed_server");
    let guard = ChildGuard(child);
    assert!(wait_for_port(bind, Duration::from_secs(30)), "server bind timeout");
    (guard, stdout_path)
}

fn wait_for_log(path: &Path, needle: &str, timeout: Duration) -> String {
    let deadline = Instant::now() + timeout;
    loop {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        if text.contains(needle) {
            return text;
        }
        if Instant::now() >= deadline {
            panic!("log did not contain `{needle}` within {timeout:?}:\n{text}");
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// 中性事件批次服务：按 `EventBatch`/`ActionBatch` JSON 协议回应 `Chat` 事件。
struct EventBatchService;

impl RemoteService for EventBatchService {
    fn call(&self, method: &str, payload: &[u8]) -> Result<Vec<u8>, String> {
        if method != DISPATCH_METHOD {
            return Err(format!("unknown method `{method}`"));
        }
        let batch: serde_json::Value =
            serde_json::from_slice(payload).map_err(|err| format!("invalid event batch: {err}"))?;
        let events = batch
            .get("events")
            .and_then(serde_json::Value::as_array)
            .ok_or_else(|| "event batch missing `events`".to_string())?;
        let actions: Vec<serde_json::Value> = events
            .iter()
            .map(|event| {
                let chat = event.get("Chat");
                let username = chat
                    .and_then(|value| value.get("player"))
                    .and_then(|player| player.get("username"))
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("?");
                let message = chat
                    .and_then(|value| value.get("message"))
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("");
                serde_json::json!({ "SystemMessage": format!("{username}: {message}") })
            })
            .collect();
        serde_json::to_vec(&serde_json::json!({ "actions": actions }))
            .map_err(|err| format!("invalid action batch: {err}"))
    }
}

struct EventBatchPlugin;

impl Plugin for EventBatchPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let id = ctx.id().clone();
        let core = ctx.require::<CoreSdk>()?.clone();
        core.register_remote_service(&id, PLAY_EVENTS_SERVICE, Arc::new(EventBatchService))
            .map_err(|err| KernelError::Plugin(err.to_string()))?;
        let cleanup_core = core;
        let cleanup_id = id;
        ctx.on_cleanup(move || {
            cleanup_core.remove_plugin(&cleanup_id);
        });
        Ok(())
    }
}

fn event_manifest() -> PluginManifest {
    PluginManifest::parse_toml(
        r#"
id = "test.kernel.events"
version = "0.1.0"
api = "0.1"
runtime = "static"

[provides]
services = ["qexed.play.events"]
"#,
    )
    .expect("valid event plugin manifest")
}

fn sample_player() -> ExternalPlayer {
    ExternalPlayer {
        uuid: "00000000-0000-0000-0000-000000000001".to_string(),
        username: "Alice".to_string(),
        entity_id: 1,
        dimension: "minecraft:overworld".to_string(),
        language: "en_us".to_string(),
        game_mode: 0,
        x: 0.0,
        y: 64.0,
        z: 0.0,
        yaw: 0.0,
        pitch: 0.0,
        on_ground: true,
    }
}

#[test]
fn server_loads_kernel_wasm_plugin_from_plugins_dir() {
    let root = temp_root("wasm");
    install_wasm_plugin(&root);
    let bind = free_port();
    let (_guard, log_path) = start_server(&root, bind);
    let log = wait_for_log(&log_path, "Done (", Duration::from_secs(40));
    // 内建 21 个 + 1 个 kernel wasm 插件（17 → 21：新增 perf.report / permission /
    // code_of_conduct / language 四个 MIT 内建基础插件）。
    assert!(
        log.contains("plugins: discovered=22 enabled=22 failed=0"),
        "kernel wasm plugin must load cleanly: {log}"
    );
    assert!(!log.contains("qexed_server plugin error"), "unexpected plugin error: {log}");
    assert!(!log.contains("external event bridge active"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn event_batch_and_wasm_engine_switch_fall_back_to_vanilla() {
    let root = temp_root("events");
    install_wasm_plugin(&root);
    let plugins = root.join("plugins");

    let loader = StaticLoader::new();
    loader
        .register_builtin(VanillaWorldPlugin::manifest(), || {
            Box::new(VanillaWorldPlugin::with_config(WorldConfig::default()))
        })
        .expect("valid vanilla manifest");
    loader
        .register_builtin(event_manifest(), || Box::new(EventBatchPlugin))
        .expect("valid event manifest");
    let mut manager = PluginManager::new(&root);
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&plugins).clone();
    assert!(!report.has_errors(), "unexpected failures: {:?}", report.failures);
    assert!(report.is_enabled(VanillaWorldPlugin::ID));
    assert!(report.is_enabled("test.kernel.events"));
    assert!(report.is_enabled("test.kernel.wasm"));

    let core = manager.core();
    assert!(external_bridge::install(core.clone(), None), "event bridge must activate");
    let player = sample_player();
    let actions = external_bridge::dispatch_batch(vec![
        ExternalEvent::Chat {
            player: player.clone(),
            message: "hello".to_string(),
        },
        ExternalEvent::Chat {
            player,
            message: "world".to_string(),
        },
    ]);
    assert_eq!(
        actions,
        vec![
            ExternalAction::SystemMessage("Alice: hello".to_string()),
            ExternalAction::SystemMessage("Alice: world".to_string()),
        ]
    );
    external_bridge::uninstall();

    // 内核态 WASM 插件切换主区块引擎（不经 IPC 进程桥）。
    assert_eq!(core.chunk_mode(), EngineMode::Optimized);
    assert_eq!(core.generate_chunk(0, 0).expect("wasm chunk"), b"OK");
    assert_eq!(
        core.generate_chunk_in("minecraft:the_nether", 1, 2)
            .expect("wasm dimension chunk"),
        b"OK"
    );

    // 禁用 WASM 插件后自动回退原版引擎。
    manager
        .host_mut()
        .disable(&PluginId::new("test.kernel.wasm"))
        .expect("disable wasm plugin");
    assert_eq!(core.chunk_mode(), EngineMode::Compatibility);
    assert_eq!(core.chunk_fallback_activations(), 1);
    let vanilla = VanillaChunkSource::new(WorldConfig::default())
        .generate_chunk(0, 0)
        .expect("direct vanilla chunk");
    assert_eq!(core.generate_chunk(0, 0).expect("fallback vanilla chunk"), vanilla);

    let errors = manager.shutdown();
    assert!(errors.is_empty(), "shutdown errors: {errors:?}");
    assert!(!external_bridge::has_sink());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn server_without_external_plugin_keeps_default_behavior() {
    let root = temp_root("disabled");
    let bind = free_port();
    let (_guard, log_path) = start_server(&root, bind);
    let log = wait_for_log(&log_path, "Done (", Duration::from_secs(40));
    assert!(!log.contains("external event bridge active"));
}
