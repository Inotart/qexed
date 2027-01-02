//! `runtime = "dylib"` 自动发现/加载接线集成测试。
//!
//! 复用 `qexed_dylib_host/examples/dylib_demo_plugin` 的 T1 ABI v1 `cdylib`：
//! 优先取 `QEXED_DYLIB_TEST_LIB` 或既有 target 产物，否则通过 `cargo build --offline`
//! 编译到临时目录。断言 `PluginManager::new` 默认注册的 `DylibLoader` 可完成
//! 发现/启用/远程服务/命令/清理/重载，以及缺失或非法入口不崩溃且只报告一次。

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use qexed_kernel::PluginRuntime;
use qexed_plugin::loader::DylibLoader;
use qexed_plugin::{PluginLoader, PluginManager};

const DEMO_ID: &str = "qexed.dylib.demo";

struct DemoLibrary {
    path: PathBuf,
    build_dir: Option<PathBuf>,
}

impl Drop for DemoLibrary {
    fn drop(&mut self) {
        if let Some(dir) = &self.build_dir {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

fn demo_library() -> &'static DemoLibrary {
    static LIB: OnceLock<DemoLibrary> = OnceLock::new();
    LIB.get_or_init(|| {
        if let Ok(path) = std::env::var("QEXED_DYLIB_TEST_LIB") {
            let path = PathBuf::from(path);
            if path.is_file() {
                return DemoLibrary {
                    path,
                    build_dir: None,
                };
            }
        }
        let file_name = format!(
            "{}qexed_dylib_demo_plugin{}",
            std::env::consts::DLL_PREFIX,
            std::env::consts::DLL_SUFFIX
        );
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
            let candidate = dir.join(&file_name);
            if candidate.is_file() {
                return DemoLibrary {
                    path: candidate,
                    build_dir: None,
                };
            }
        }
        let build_dir = temp_base("build");
        let manifest = manifest_dir.join("../qexed_dylib_host/examples/dylib_demo_plugin/Cargo.toml");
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
        let path = build_dir.join("debug").join(&file_name);
        assert!(path.is_file(), "demo cdylib missing: {}", path.display());
        DemoLibrary {
            path,
            build_dir: Some(build_dir),
        }
    })
}

fn temp_base(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "qexed_dylib_loader_{label}_{}_{}",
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

fn demo_manifest() -> String {
    format!(
        r#"
id = "{DEMO_ID}"
version = "0.1.0"
api = "0.1"
runtime = "dylib"
entry = "qexed_dylib_demo_plugin{}"

[capabilities]
"fs.read" = ["config/**"]
"fs.write" = ["config/**"]
tick_budget_ms = 50.0
"#,
        std::env::consts::DLL_SUFFIX
    )
}

fn setup_demo(root: &Path, manifest: &str) -> PathBuf {
    let plugins_dir = root.join("plugins");
    let dir = plugins_dir.join("dylib_demo");
    std::fs::create_dir_all(&dir).unwrap();
    let lib_name = demo_library().path.file_name().expect("library file name");
    std::fs::copy(&demo_library().path, dir.join(lib_name)).unwrap();
    write_manifest(&plugins_dir, "dylib_demo", manifest);
    plugins_dir
}

#[test]
fn dylib_loader_discovers_and_default_manager_enables_and_cleans_up() {
    let loader = DylibLoader::new();
    assert_eq!(loader.runtime(), PluginRuntime::Dylib);

    let base = temp_base("lifecycle");
    let plugins_dir = setup_demo(&base, &demo_manifest());
    let discovery = loader.discover(&plugins_dir);
    assert!(discovery.failures.is_empty(), "{:?}", discovery.failures);
    assert_eq!(discovery.candidates.len(), 1);
    assert_eq!(discovery.candidates[0].manifest.id, DEMO_ID);
    assert_eq!(discovery.candidates[0].manifest.runtime, PluginRuntime::Dylib);
    assert!(loader.load_dylib(&discovery.candidates[0]).is_ok());

    let mut manager = PluginManager::new(&base);
    let report = manager.load_all(&plugins_dir).clone();
    assert!(report.is_enabled(DEMO_ID), "report: {report:?}");
    assert!(report.failures.is_empty(), "failures: {:?}", report.failures);
    assert_eq!(report.discovered.len(), 1);

    let core = manager.core();
    assert_eq!(core.call_remote(DEMO_ID, "ping", b"").unwrap(), b"pong");
    let state: serde_json::Value =
        serde_json::from_str(&core.invoke_server_command("dylibdemo", &["hello"]).unwrap())
            .unwrap();
    assert_eq!(state["args"], r#"["hello"]"#);
    manager.run_tick();

    let errors = manager.shutdown();
    assert!(errors.is_empty(), "shutdown errors: {errors:?}");
    assert!(core.call_remote(DEMO_ID, "ping", b"").is_err());
    assert!(core.invoke_server_command("dylibdemo", &[]).is_none());
    assert_eq!(
        std::fs::read_to_string(base.join("plugins").join(DEMO_ID).join("config/unloaded.txt"))
            .unwrap(),
        "unloaded"
    );

    // 安全卸载后同一入口可再次加载（热重载不依赖进程级缓存）。
    let mut reloaded = PluginManager::new(&base);
    let report2 = reloaded.load_all(&plugins_dir).clone();
    assert!(report2.is_enabled(DEMO_ID), "report: {report2:?}");
    assert!(report2.failures.is_empty(), "failures: {:?}", report2.failures);
    assert_eq!(
        reloaded.core().call_remote(DEMO_ID, "ping", b"").unwrap(),
        b"pong"
    );
    assert!(reloaded.shutdown().is_empty());
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn missing_and_invalid_entries_are_reported_once_without_crashing() {
    let base = temp_base("failures");
    let plugins_dir = base.join("plugins");
    write_manifest(
        &plugins_dir,
        "noentry",
        r#"
id = "test.dylib.noentry"
version = "0.1.0"
api = "0.1"
runtime = "dylib"
"#,
    );
    write_manifest(
        &plugins_dir,
        "badext",
        r#"
id = "test.dylib.badext"
version = "0.1.0"
api = "0.1"
runtime = "dylib"
entry = "plugin.wasm"
"#,
    );
    write_manifest(
        &plugins_dir,
        "badapi",
        r#"
id = "test.dylib.badapi"
version = "0.1.0"
api = "9.9"
runtime = "dylib"
entry = "missing.dll"
"#,
    );
    write_manifest(
        &plugins_dir,
        "nolib",
        r#"
id = "test.dylib.nolib"
version = "0.1.0"
api = "0.1"
runtime = "dylib"
entry = "does_not_exist.dll"
"#,
    );
    write_manifest(
        &plugins_dir,
        "escape",
        r#"
id = "test.dylib.escape"
version = "0.1.0"
api = "0.1"
runtime = "dylib"
entry = "../escape.dll"
"#,
    );
    let corrupt = plugins_dir.join("corrupt");
    std::fs::create_dir_all(&corrupt).unwrap();
    std::fs::write(corrupt.join("bogus.dll"), b"not a real library").unwrap();
    write_manifest(
        &plugins_dir,
        "corrupt",
        r#"
id = "test.dylib.corrupt"
version = "0.1.0"
api = "0.1"
runtime = "dylib"
entry = "bogus.dll"
"#,
    );

    let mut manager = PluginManager::new(&base);
    let report = manager.load_all(&plugins_dir).clone();
    assert_eq!(report.failures.len(), 6, "failures: {:?}", report.failures);
    assert!(report.enabled.is_empty());
    assert!(!report
        .failures
        .iter()
        .any(|f| f.message.contains("no plugin loader for runtime Dylib")));
    for id in [
        "test.dylib.noentry",
        "test.dylib.badext",
        "test.dylib.badapi",
        "test.dylib.nolib",
        "test.dylib.escape",
        "test.dylib.corrupt",
    ] {
        let hits = report
            .failures
            .iter()
            .filter(|f| f.plugin.as_deref() == Some(id) || f.message.contains(id))
            .count();
        assert_eq!(hits, 1, "expected exactly one failure for `{id}`: {report:?}");
    }
    assert!(report
        .failures
        .iter()
        .any(|f| f.message.contains("requires api")));
    assert!(report
        .failures
        .iter()
        .any(|f| f.message.contains("inside plugin directory")));
    assert!(manager.shutdown().is_empty());
    let _ = std::fs::remove_dir_all(&base);
}
