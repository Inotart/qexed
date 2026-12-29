//! T1 原生 `cdylib` 插件（`runtime = "native"`）集成测试。
//!
//! 运行前需先构建示例库：`cargo build -p qexed_native_example`；也可通过
//! `QEXED_NATIVE_TEST_LIB` 指定示例库绝对路径。找不到库时跳过（避免默认
//! `cargo test --workspace` 失败）。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use qexed_kernel::{EngineMode, EntityState, KernelError, Plugin, PluginContext, PluginManifest, RawId};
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

    // 配置能力校验与路径安全。
    assert_eq!(
        core.call_remote("qexed.native.example", "write_config", b"caller.txt\nhello").unwrap(),
        b"ok"
    );
    let config_dir = base.join("plugins/qexed.native.example/config");
    assert_eq!(std::fs::read(config_dir.join("caller.txt")).unwrap(), b"hello");
    assert_eq!(
        core.call_remote("qexed.native.example", "read_config", b"caller.txt").unwrap(),
        b"hello"
    );
    assert_eq!(
        core.call_remote("qexed.native.example", "write_config", b"nested/deep.txt\nhello nested").unwrap(),
        b"ok"
    );
    assert_eq!(std::fs::read(config_dir.join("nested/deep.txt")).unwrap(), b"hello nested");
    assert_eq!(
        core.call_remote("qexed.native.example", "read_config", b"nested/deep.txt").unwrap(),
        b"hello nested"
    );
    assert!(core.call_remote("qexed.native.example", "write_config", b"../escape\nBAD").is_err());
    assert!(!base.join("plugins/qexed.native.example/escape").exists());
    assert!(core.call_remote("qexed.native.example", "write_config", b"/tmp/escape\nBAD").is_err());

    // 卸载生命周期：禁用/卸载调用 unload/destroy，CoreSdk 与区块引擎回退。
    let errors = manager.shutdown();
    assert!(errors.is_empty(), "shutdown errors: {errors:?}");
    assert_eq!(core.chunk_mode(), EngineMode::Compatibility);
    assert!(core.generate_chunk(3, -4).is_err());
    assert_eq!(core.invoke_server_command("nativeping", &[]), None);
    assert!(core.call_remote("qexed.native.example", "ping", b"").is_err());
    assert_eq!(std::fs::read(config_dir.join("unloaded.txt")).unwrap(), b"unloaded");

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
    assert!(!config_dir.join("state.txt").exists());
    assert!(core.call_remote("qexed.native.example", "write_config", b"caller.txt\nBAD").is_err());
    assert!(!config_dir.join("caller.txt").exists());
    assert!(core.call_remote("qexed.native.example", "read_config", b"state.txt").is_err());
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
