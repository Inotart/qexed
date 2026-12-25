//! 外部进程插件（`runtime = "process"`）发现/加载错误路径测试。

use std::path::{Path, PathBuf};

use qexed_kernel::PluginRuntime;
use qexed_plugin::{PluginManager, StaticLoader};

fn temp_base(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "qexed_plugin_process_{label}_{}_{}",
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

#[test]
fn process_plugin_with_missing_binary_is_reported_and_does_not_block_others() {
    let base = temp_base("missing_bin");
    let plugins_dir = base.join("plugins");
    write_manifest(
        &plugins_dir,
        "external",
        r#"
id = "test.external"
version = "0.1.0"
api = "0.1"
runtime = "process"
entry = "does-not-exist"
"#,
    );
    let mut manager = PluginManager::new(&base);
    manager.add_loader(Box::new(StaticLoader::new()));
    let report = manager.load_all(&plugins_dir).clone();
    assert!(
        report
            .failures
            .iter()
            .any(|f| f.message.contains("command not found")),
        "failures: {:?}",
        report.failures
    );
    assert!(!report.is_enabled("test.external"));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn invalid_process_manifest_is_reported_once() {
    let base = temp_base("invalid");
    let plugins_dir = base.join("plugins");
    write_manifest(
        &plugins_dir,
        "external",
        r#"
id = "test.external"
version = "0.1.0"
api = "0.1"
runtime = "process"
"#,
    );
    let mut manager = PluginManager::new(&base);
    manager.add_loader(Box::new(StaticLoader::new()));
    let report = manager.load_all(&plugins_dir).clone();
    let matching: Vec<_> = report
        .failures
        .iter()
        .filter(|f| f.plugin.as_deref() == Some("test.external") || f.message.contains("entry"))
        .collect();
    assert_eq!(matching.len(), 1, "failures: {:?}", report.failures);
    assert!(matching[0].message.contains("entry"));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn process_loader_is_registered_by_default_and_reports_process_runtime() {
    let base = temp_base("default_loader");
    let plugins_dir = base.join("plugins");
    write_manifest(
        &plugins_dir,
        "external",
        r#"
id = "test.external"
version = "0.1.0"
api = "0.1"
runtime = "process"
entry = "does-not-exist"
"#,
    );
    let mut manager = PluginManager::new(&base);
    let report = manager.load_all(&plugins_dir).clone();
    // 不手动添加任何加载器：ProcessLoader 由 PluginManager::new 默认注册，
    // 不会出现 "no plugin loader for runtime Process"。
    assert!(
        !report
            .failures
            .iter()
            .any(|f| f.message.contains("no plugin loader")),
        "failures: {:?}",
        report.failures
    );
    assert_eq!(format!("{:?}", PluginRuntime::Process), "Process");
    let _ = std::fs::remove_dir_all(&base);
}
