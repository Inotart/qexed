//! T1 原生 `cdylib` 插件（`runtime = "native"`）集成测试。
//!
//! 运行前需先构建示例库：`cargo build -p qexed_native_example`；也可通过
//! `QEXED_NATIVE_TEST_LIB` 指定示例库绝对路径。找不到库时跳过（避免默认
//! `cargo test --workspace` 失败）。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use qexed_kernel::{
    EngineMode, EntityState, EventPriority, KernelError, Plugin, PluginConfigRead, PluginConfigSave,
    PluginContext, PluginManifest, RawId,
};
use qexed_plugin::{
    NativeLoader, PluginCandidate, PluginManager, PluginSource, StaticLoader,
    from_native_entity, to_native_entity,
};
use qexed_sdk_core::{CoreSdk, RemoteService};

fn example_library() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("QEXED_NATIVE_TEST_LIB") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    let lib_name = if cfg!(windows) {
        "qexed_native_example.dll"
    } else if cfg!(target_os = "macos") {
        "libqexed_native_example.dylib"
    } else {
        "libqexed_native_example.so"
    };
    let mut dirs = Vec::new();
    if let Ok(target) = std::env::var("CARGO_TARGET_DIR") {
        let target = PathBuf::from(target);
        dirs.push(target.join("debug"));
        dirs.push(target.join("release"));
    }
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    dirs.push(manifest_dir.join("../../../target/debug"));
    dirs.push(manifest_dir.join("../../../target/release"));
    dirs.push(manifest_dir.join("../../target/debug"));
    dirs.push(manifest_dir.join("../../target/release"));
    for dir in dirs {
        let candidate = dir.join(lib_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    qexed_log::stderr_line(
        "skip native_plugin tests: example cdylib not found (build with `cargo build -p qexed_native_example` or set QEXED_NATIVE_TEST_LIB)",
    );
    None
}

fn temp_base(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "qexed_native_plugin_{label}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}

fn write_manifest(plugins_dir: &Path, dir: &str, toml: &str) -> PathBuf {
    let dir = plugins_dir.join(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("plugin.toml");
    std::fs::write(&path, toml).unwrap();
    path
}

const EXAMPLE_MANIFEST: &str = r#"
id = "qexed.native.example"
version = "0.1.0"
api = "0.1"
runtime = "native"
entry = "qexed_native_example"

[capabilities]
"fs.read" = ["config/**"]
"fs.write" = ["config/**"]
tick_budget_ms = 50.0
"#;

fn setup_example(base: &Path, lib: &Path, manifest: &str) -> PathBuf {
    let plugins_dir = base.join("plugins");
    let dir = plugins_dir.join("native_example");
    std::fs::create_dir_all(&dir).unwrap();
    let lib_name = lib.file_name().expect("example library file name");
    std::fs::copy(lib, dir.join(lib_name)).unwrap();
    write_manifest(&plugins_dir, "native_example", manifest);
    plugins_dir
}

fn state_field(state: &str, field: &str) -> u64 {
    state
        .split(';')
        .find_map(|entry| entry.strip_prefix(&format!("{field}=")))
        .and_then(|value| value.parse().ok())
        .unwrap_or_else(|| panic!("missing field `{field}` in `{state}`"))
}

struct HealthyStatic;
impl Plugin for HealthyStatic {
    fn on_register(&mut self, _ctx: &mut PluginContext) -> Result<(), KernelError> {
        Ok(())
    }
}

struct EchoService;
impl RemoteService for EchoService {
    fn call(&self, method: &str, payload: &[u8]) -> Result<Vec<u8>, String> {
        if method == "echo" {
            Ok(payload.to_vec())
        } else {
            Err("unknown method".to_string())
        }
    }
    fn notify(&self, _event: &str, _payload: &[u8]) -> Result<(), String> {
        Ok(())
    }
    fn methods(&self) -> Vec<String> {
        vec!["echo".to_string()]
    }
}

#[test]
fn missing_entry_missing_library_and_invalid_manifest_are_reported_once() {
    let base = temp_base("failures");
    let plugins_dir = base.join("plugins");
    write_manifest(
        &plugins_dir,
        "noentry",
        r#"
id = "test.noentry"
version = "0.1.0"
api = "0.1"
runtime = "native"
"#,
    );
    write_manifest(
        &plugins_dir,
        "nolib",
        r#"
id = "test.nolib"
version = "0.1.0"
api = "0.1"
runtime = "native"
entry = "does_not_exist"
"#,
    );
    write_manifest(
        &plugins_dir,
        "invalid",
        r#"
id = "test.invalid"
version = "0.1.0"
api = "9.9"
runtime = "native"
entry = "qexed_native_example"
"#,
    );

    let static_loader = StaticLoader::new();
    static_loader.register("test.healthy", || Box::new(HealthyStatic));
    let mut manager = PluginManager::new(&base);
    manager.add_loader(Box::new(static_loader));
    write_manifest(
        &plugins_dir,
        "healthy",
        r#"
id = "test.healthy"
version = "0.1.0"
api = "0.1"
runtime = "static"
"#,
    );

    let report = manager.load_all(&plugins_dir).clone();
    assert_eq!(
        report
            .enabled
            .iter()
            .map(|id| id.as_str())
            .collect::<Vec<_>>(),
        vec!["test.healthy"]
    );
    assert_eq!(report.failures.len(), 3, "failures: {:?}", report.failures);
    assert!(report
        .failures
        .iter()
        .any(|f| f.plugin.as_deref() == Some("test.noentry") && f.message.contains("entry")));
    assert!(report.failures.iter().any(|f| {
        f.plugin.as_deref() == Some("test.nolib")
            && (f.message.contains("not found") || f.message.contains("library"))
            && f.message.contains("entry")
    }));
    let api_errors: Vec<_> = report
        .failures
        .iter()
        .filter(|f| f.message.contains("requires api"))
        .collect();
    assert_eq!(api_errors.len(), 1, "should report invalid native manifest once");
    assert!(!report
        .failures
        .iter()
        .any(|f| f.message.contains("no plugin loader for runtime Native")));
    assert!(manager.shutdown().is_empty());
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn native_example_loads_command_remote_tick_config_chunk_and_reloads() {
    let Some(lib) = example_library() else {
        return;
    };
    let base = temp_base("lifecycle");
    let plugins_dir = setup_example(&base, &lib, EXAMPLE_MANIFEST);
    let mut manager = PluginManager::new(&base);

    // 供示例 `call_service` 方法验证宿主 host.call_service 回调。
    manager.core().register_remote_service(
        &qexed_kernel::PluginId::new("test.echo"),
        "echo.svc",
        Arc::new(EchoService),
    ).unwrap();

    let report = manager.load_all(&plugins_dir).clone();
    assert!(report.is_enabled("qexed.native.example"), "report: {report:?}");
    assert!(report.failures.is_empty(), "failures: {:?}", report.failures);

    let core: CoreSdk = manager.core();
    // 服务端命令（host.register_command → CoreSdk::register_server_command）。
    let reply = core
        .invoke_server_command("nativeping", &["a", "b"])
        .expect("nativeping registered");
    assert!(reply.starts_with("pong:"), "reply: {reply}");
    assert!(reply.contains("\"a\"") && reply.contains("\"b\""), "reply: {reply}");

    // 远程服务（qexed_native_call → CoreSdk::call_remote）。
    assert_eq!(core.call_remote("qexed.native.example", "ping", b"x").unwrap(), b"pong");
    assert_eq!(core.call_remote("qexed.native.example", "echo", b"hi").unwrap(), b"hi");
    assert!(core.call_remote("qexed.native.example", "fail", b"").is_err());
    assert_eq!(
        core.call_remote("qexed.native.example", "call_service", b"echo.svc\necho\nrelayed")
            .unwrap(),
        b"relayed"
    );

    // 区块源（qexed_native_generate_chunk → CoreSdk::switch_chunk）。
    assert_eq!(core.chunk_mode(), EngineMode::Optimized);
    assert_eq!(core.generate_chunk(3, -4).unwrap(), b"NATIVE_CHUNK:3:-4");
    assert_eq!(
        core.generate_chunk_in("minecraft:overworld", 5, 6).unwrap(),
        b"NATIVE_CHUNK:5:6"
    );

    // tick（导出 qexed_native_tick → Phase::PreTick 系统 + 预算记录）。
    let before = String::from_utf8(
        core.call_remote("qexed.native.example", "state", b"").unwrap(),
    ).unwrap();
    for _ in 0..3 {
        manager.run_tick();
    }
    let after = String::from_utf8(
        core.call_remote("qexed.native.example", "state", b"").unwrap(),
    ).unwrap();
    assert!(
        state_field(&after, "ticks") >= state_field(&before, "ticks") + 3,
        "before: {before}, after: {after}"
    );

    // 核心独占配置 I/O：先登记保存/定向读取事件观测器，再验证新契约闭环。
    let config_dir = base.join("plugins/qexed.native.example/config");
    let saves = Arc::new(Mutex::new(Vec::<PluginConfigSave>::new()));
    let save_log = saves.clone();
    manager.shared().events().subscribe::<PluginConfigSave, _>(
        EventPriority::Monitor,
        move |event| save_log.lock().unwrap().push(event.clone()),
    );
    let reads = Arc::new(Mutex::new(Vec::<PluginConfigRead>::new()));
    let read_log = reads.clone();
    manager.shared().events().subscribe_for_plugin::<PluginConfigRead, _>(
        "qexed.native.example",
        EventPriority::Monitor,
        move |event| read_log.lock().unwrap().push(event.clone()),
    );
    // 注册期插件尝试写旧状态文件 `state.txt`：被核心路径/内容校验拒绝，无保存事件或文件。
    assert!(!saves.lock().unwrap().iter().any(|e| e.name == "state"));
    assert!(!config_dir.join("state.toml").exists());
    assert!(!config_dir.join("state.txt").exists());

    // 核心 save_config + publish_plugin_configs → 定向 PluginConfigRead → host_config_read 规范化 JSON。
    manager
        .config_host()
        .save_config("qexed.native.example", "settings", r#"{"motd":"core-value"}"#)
        .expect("core save settings");
    manager
        .config_host()
        .publish_plugin_configs("qexed.native.example");
    assert!(reads.lock().unwrap().iter().any(|event| {
        event.plugin_id == "qexed.native.example"
            && event.name == "settings"
            && event.content.as_deref() == Some(r#"{"motd":"core-value"}"#)
            && event.error.is_none()
    }));
    assert_eq!(
        core.call_remote("qexed.native.example", "read_config", b"settings.toml")
            .unwrap(),
        br#"{"motd":"core-value"}"#
    );
    assert_eq!(
        manager
            .config_host()
            .cached("qexed.native.example", "settings")
            .unwrap()
            .as_deref(),
        Some(r#"{"motd":"core-value"}"#)
    );

    // host_config_write 只发 PluginConfigSave，核心落盘 TOML 并回执 PluginConfigRead。
    assert_eq!(
        core.call_remote(
            "qexed.native.example",
            "write_config",
            b"settings\n{\"motd\":\"plugin-value\"}",
        )
        .unwrap(),
        b"ok"
    );
    assert!(saves.lock().unwrap().iter().any(|event| {
        event.plugin_id == "qexed.native.example"
            && event.name == "settings"
            && event.content == r#"{"motd":"plugin-value"}"#
    }));
    let on_disk =
        std::fs::read_to_string(config_dir.join("settings.toml")).expect("core wrote TOML");
    assert!(on_disk.contains("motd = \"plugin-value\""), "on_disk: {on_disk}");
    assert!(!on_disk.contains('{'), "core owns JSON→TOML: {on_disk}");
    assert!(reads.lock().unwrap().iter().any(|event| {
        event.plugin_id == "qexed.native.example"
            && event.name == "settings"
            && event.content.as_deref() == Some(r#"{"motd":"plugin-value"}"#)
            && event.error.is_none()
    }));
    assert_eq!(
        core.call_remote("qexed.native.example", "read_config", b"settings")
            .unwrap(),
        br#"{"motd":"plugin-value"}"#
    );
    // 未缓存/不存在配置由核心事件缓存确认缺席，返回空内容而非直读文件。
    assert_eq!(
        core.call_remote("qexed.native.example", "read_config", b"missing.toml")
            .unwrap(),
        b""
    );

    // 路径穿越/绝对路径/嵌套路径一律拒绝，且不会写出逃逸文件。
    for bad in [
        b"../escape".as_slice(),
        b"/tmp/escape",
        b"sub/nested.txt",
        b"a\\b",
    ] {
        let mut write_req = bad.to_vec();
        write_req.extend_from_slice(b"\n{\"bad\":true}");
        assert!(
            core.call_remote("qexed.native.example", "write_config", &write_req)
                .is_err(),
            "reject write path {:?}",
            String::from_utf8_lossy(bad)
        );
        assert!(
            core.call_remote("qexed.native.example", "read_config", bad)
                .is_err(),
            "reject read path {:?}",
            String::from_utf8_lossy(bad)
        );
    }
    assert!(!base.join("plugins/qexed.native.example/escape").exists());
    assert!(!config_dir.join("sub").exists());

    // 跨插件隔离：其他插件的配置事件不会流入本插件事件缓存。
    manager
        .config_host()
        .save_config("other.plugin", "settings", r#"{"motd":"secret-of-b"}"#)
        .expect("core save other plugin");
    manager.config_host().publish_plugin_configs("other.plugin");
    assert_eq!(
        core.call_remote("qexed.native.example", "read_config", b"settings.toml")
            .unwrap(),
        br#"{"motd":"plugin-value"}"#
    );
    assert!(!reads.lock().unwrap().iter().any(|event| {
        event.plugin_id == "qexed.native.example"
            && event.content.as_deref() == Some(r#"{"motd":"secret-of-b"}"#)
    }));

    // 卸载生命周期：禁用/卸载调用 unload/destroy，CoreSdk 与区块引擎回退。
    let errors = manager.shutdown();
    assert!(errors.is_empty(), "shutdown errors: {errors:?}");
    assert_eq!(core.chunk_mode(), EngineMode::Compatibility);
    assert!(core.generate_chunk(3, -4).is_err());
    assert_eq!(core.invoke_server_command("nativeping", &[]), None);
    assert!(core.call_remote("qexed.native.example", "ping", b"").is_err());
    // 卸载阶段插件旧标记请求 `unloaded.txt` 被路径校验拒绝，无直写文件与保存事件。
    assert!(saves.lock().unwrap().iter().all(|event| event.name != "unloaded"));
    assert!(!config_dir.join("unloaded.txt").exists());
    assert!(!config_dir.join("unloaded.toml").exists());
    assert!(std::fs::read_to_string(config_dir.join("settings.toml"))
        .unwrap()
        .contains("motd = \"plugin-value\""));

    // 不 dlclose：同一路径新建 manager 可再次加载并创建新实例。
    let mut reloaded = PluginManager::new(&base);
    let report2 = reloaded.load_all(&plugins_dir).clone();
    assert!(report2.is_enabled("qexed.native.example"), "report: {report2:?}");
    assert!(report2.failures.is_empty(), "failures: {:?}", report2.failures);
    assert!(reloaded.core().call_remote("qexed.native.example", "ping", b"").is_ok());
    assert!(reloaded.shutdown().is_empty());

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn config_write_is_denied_without_fs_write_capability() {
    let Some(lib) = example_library() else {
        return;
    };
    let base = temp_base("no_fs_write");
    let manifest = r#"
id = "qexed.native.example"
version = "0.1.0"
api = "0.1"
runtime = "native"
entry = "qexed_native_example"

[capabilities]
tick_budget_ms = 50.0
"#;
    let plugins_dir = setup_example(&base, &lib, manifest);
    let mut manager = PluginManager::new(&base);
    let report = manager.load_all(&plugins_dir).clone();
    assert!(report.is_enabled("qexed.native.example"), "report: {report:?}");
    assert!(report.failures.is_empty(), "failures: {:?}", report.failures);
    let core = manager.core();
    let config_dir = base.join("plugins/qexed.native.example/config");
    let saves = Arc::new(Mutex::new(Vec::<PluginConfigSave>::new()));
    let save_log = saves.clone();
    manager.shared().events().subscribe::<PluginConfigSave, _>(
        EventPriority::Monitor,
        move |event| save_log.lock().unwrap().push(event.clone()),
    );
    // 注册期旧状态写入与能力缺失下的核心配置写入均不产生保存事件或文件。
    assert!(!config_dir.join("state.toml").exists());
    assert!(!config_dir.join("state.txt").exists());
    assert!(saves.lock().unwrap().is_empty());
    assert!(
        core.call_remote(
            "qexed.native.example",
            "write_config",
            b"settings\n{\"motd\":\"denied\"}",
        )
        .is_err()
    );
    assert!(!config_dir.join("settings.toml").exists());
    assert!(saves.lock().unwrap().is_empty(), "no save event without fs.write");
    // 即使核心保存并发布配置，缺少 fs.read 能力时 host_config_read 仍拒绝。
    manager
        .config_host()
        .save_config("qexed.native.example", "settings", r#"{"motd":"core-value"}"#)
        .expect("core save settings");
    manager
        .config_host()
        .publish_plugin_configs("qexed.native.example");
    assert!(core
        .call_remote("qexed.native.example", "read_config", b"settings.toml")
        .is_err());
    assert!(core
        .call_remote("qexed.native.example", "read_config", b"state.txt")
        .is_err());
    assert!(manager.shutdown().is_empty());
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn native_entity_behavior_ticks_10k_entities_in_one_batch() {
    let Some(lib) = example_library() else {
        return;
    };
    let base = temp_base("entities");
    let plugins_dir = setup_example(&base, &lib, EXAMPLE_MANIFEST);
    let candidate = PluginCandidate {
        manifest: PluginManifest::parse_toml(EXAMPLE_MANIFEST).unwrap(),
        dir: Some(plugins_dir.join("native_example")),
        source: PluginSource::Directory,
    };
    let plugin = NativeLoader::new().load_native(&candidate).expect("load native plugin");
    let behavior = plugin.entity_behavior().expect("entity_tick_batch exported");

    let count = 10_000usize;
    let mut entities: Vec<EntityState> = (0..count)
        .map(|index| EntityState {
            entity_id: index as u64,
            type_raw_id: RawId((index % 7) as u32),
            pos: [index as f64 * 0.25, 64.0, -(index as f64) * 0.5],
            yaw: 0.125,
            pitch: -0.25,
            alive: true,
        })
        .collect();
    let expected: Vec<EntityState> = entities.clone();
    behavior.tick_batch(&mut entities);
    for (actual, before) in entities.iter().zip(&expected) {
        assert_eq!(actual.entity_id, before.entity_id);
        assert_eq!(actual.type_raw_id, before.type_raw_id);
        assert_eq!(actual.pos[0], before.pos[0]);
        assert_eq!(actual.pos[1], before.pos[1] + 1.0);
        assert_eq!(actual.pos[2], before.pos[2]);
        assert_eq!(actual.yaw, before.yaw + 1.0);
        assert_eq!(actual.pitch, before.pitch);
        assert!(actual.alive);
    }
    // 空切片与 ABI 结构体往返。
    behavior.tick_batch(&mut []);
    assert_eq!(from_native_entity(to_native_entity(&expected[0])), expected[0]);
    let _ = std::fs::remove_dir_all(&base);
}
