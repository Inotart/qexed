//! T2 内核态 WASM 插件（`runtime = "wasm"`）发现/加载/生命周期等价测试。
//!
//! 迁移自原 `runtime = "process"` 的发现与错误路径用例：缺失入口模块、清单错误不重复、
//! 默认加载器注册、正常加载后切换主区块引擎并在退出时清理，均不依赖 IPC 进程桥。

use std::path::{Path, PathBuf};

use qexed_kernel::{EngineMode, KernelError, Plugin, PluginContext, PluginRuntime};
use qexed_plugin::{PluginManager, StaticLoader};

fn temp_base(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "qexed_plugin_wasm_{label}_{}_{}",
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

struct HealthyStatic;
impl Plugin for HealthyStatic {
    fn on_register(&mut self, _ctx: &mut PluginContext) -> Result<(), KernelError> {
        Ok(())
    }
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

#[test]
fn wasm_plugin_with_missing_module_is_reported_and_does_not_block_others() {
    let base = temp_base("missing_module");
    let plugins_dir = base.join("plugins");
    write_manifest(
        &plugins_dir,
        "wasm",
        r#"
id = "test.wasm"
version = "0.1.0"
api = "0.1"
runtime = "wasm"
entry = "does-not-exist.wasm"
"#,
    );
    write_manifest(
        &plugins_dir,
        "static",
        r#"
id = "test.static"
version = "0.1.0"
api = "0.1"
runtime = "static"
"#,
    );
    let loader = StaticLoader::new();
    loader.register("test.static", || Box::new(HealthyStatic));
    let mut manager = PluginManager::new(&base);
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&plugins_dir).clone();

    assert!(report.is_enabled("test.static"));
    assert!(!report.is_enabled("test.wasm"));
    assert_eq!(report.failures.len(), 1, "failures: {:?}", report.failures);
    assert!(
        report.failures[0].plugin.as_deref() == Some("test.wasm")
            && report.failures[0].message.contains("module not found"),
        "failures: {:?}",
        report.failures
    );
    assert!(manager.shutdown().is_empty());
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn invalid_wasm_manifest_is_reported_once() {
    let base = temp_base("invalid");
    let plugins_dir = base.join("plugins");
    write_manifest(
        &plugins_dir,
        "wasm",
        r#"
id = "test.wasm"
version = "0.1.0"
api = "0.1"
runtime = "wasm"
"#,
    );
    let mut manager = PluginManager::new(&base);
    let report = manager.load_all(&plugins_dir).clone();
    let matching: Vec<_> = report
        .failures
        .iter()
        .filter(|f| f.plugin.as_deref() == Some("test.wasm") || f.message.contains("entry"))
        .collect();
    assert_eq!(matching.len(), 1, "failures: {:?}", report.failures);
    assert!(matching[0].message.contains("entry"));
    assert!(!report
        .failures
        .iter()
        .any(|f| f.message.contains("no plugin loader")));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn wasm_loader_is_registered_by_default_and_reports_wasm_runtime() {
    let base = temp_base("default_loader");
    let plugins_dir = base.join("plugins");
    write_manifest(
        &plugins_dir,
        "wasm",
        r#"
id = "test.wasm"
version = "0.1.0"
api = "0.1"
runtime = "wasm"
entry = "does-not-exist.wasm"
"#,
    );
    let mut manager = PluginManager::new(&base);
    let report = manager.load_all(&plugins_dir).clone();
    // 不手动添加任何加载器：WasmLoader 由 PluginManager::new 默认注册。
    assert!(
        !report
            .failures
            .iter()
            .any(|f| f.message.contains("no plugin loader")),
        "failures: {:?}",
        report.failures
    );
    assert_eq!(format!("{:?}", PluginRuntime::Wasm), "Wasm");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn wasm_plugin_from_directory_switches_chunk_engine_and_cleans_up_on_shutdown() {
    let base = temp_base("load");
    let plugins_dir = base.join("plugins");
    let plugin_dir = plugins_dir.join("wasm_example");
    write_manifest(
        &plugins_dir,
        "wasm_example",
        r#"
id = "test.wasm.example"
version = "0.1.0"
api = "0.1"
runtime = "wasm"
entry = "plugin.wasm"
"#,
    );
    std::fs::write(plugin_dir.join("plugin.wasm"), minimal_wasm_module()).unwrap();

    let mut manager = PluginManager::new(&base);
    let report = manager.load_all(&plugins_dir).clone();
    assert!(report.is_enabled("test.wasm.example"), "report: {report:?}");
    assert!(report.failures.is_empty(), "failures: {:?}", report.failures);

    let core = manager.core();
    assert_eq!(core.chunk_mode(), EngineMode::Optimized);
    assert_eq!(core.generate_chunk(3, -4).unwrap(), b"OK");
    assert_eq!(
        core.generate_chunk_in("minecraft:the_nether", 1, 2).unwrap(),
        b"OK"
    );

    let errors = manager.shutdown();
    assert!(errors.is_empty(), "shutdown errors: {errors:?}");
    assert_eq!(core.chunk_mode(), EngineMode::Compatibility);
    assert!(core.generate_chunk(3, -4).is_err());
    let _ = std::fs::remove_dir_all(&base);
}
