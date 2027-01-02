//! `PluginManager` / `StaticLoader` 测试：目录发现、清单错误、失败回滚、依赖拓扑与退出清理。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use qexed_kernel::{
    Capabilities, KERNEL_API_VERSION, KernelError, Plugin, PluginContext, PluginManifest,
    PluginRuntime, Provides, Requires,
};
use qexed_hand::ConnectionHooks;
use qexed_plugin::{HookRegistry, PluginManager, StaticLoader};
use qexed_sdk_core::CoreSdk;
use qexed_status::StatusHooks;
use serde_json::Value;

struct TagStatus {
    tag: &'static str,
}

impl StatusHooks for TagStatus {
    fn on_status_response(&self, _protocol: i32, response: &mut Value) {
        let entry = response
            .as_object_mut()
            .unwrap()
            .entry("order")
            .or_insert_with(|| Value::Array(Vec::new()));
        entry
            .as_array_mut()
            .unwrap()
            .push(Value::String(self.tag.to_string()));
    }
}

struct StatusPlugin {
    tag: &'static str,
    fail_enable: bool,
}

impl StatusPlugin {
    fn new(tag: &'static str) -> Self {
        Self {
            tag,
            fail_enable: false,
        }
    }

    fn failing(tag: &'static str) -> Self {
        Self {
            tag,
            fail_enable: true,
        }
    }
}

impl Plugin for StatusPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let hooks = ctx.require::<HookRegistry>()?;
        let id = ctx.id().clone();
        let status: Arc<dyn StatusHooks> = Arc::new(TagStatus { tag: self.tag });
        hooks.register_status(id.clone(), status);
        let cleanup = hooks.clone();
        ctx.on_cleanup(move || {
            cleanup.remove_plugin(&id);
        });
        Ok(())
    }

    fn on_enable(&mut self, _ctx: &mut PluginContext) -> Result<(), KernelError> {
        if self.fail_enable {
            Err(KernelError::Plugin(format!("{} enable failed", self.tag)))
        } else {
            Ok(())
        }
    }
}

fn manifest(id: &str, deps: &[(&str, &str)]) -> PluginManifest {
    PluginManifest {
        id: id.to_string(),
        version: "0.1.0".to_string(),
        api: KERNEL_API_VERSION.to_string(),
        runtime: PluginRuntime::Static,
        entry: None,
        dependencies: deps
            .iter()
            .map(|(dep, version)| (dep.to_string(), version.to_string()))
            .collect::<BTreeMap<_, _>>(),
        provides: Provides::default(),
        requires: Requires::default(),
        capabilities: Capabilities::default(),
    }
}

fn temp_base(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "qexed_plugin_{label}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}

fn write_plugin_toml(plugins_dir: &Path, dir: &str, toml: &str) -> PathBuf {
    let dir = plugins_dir.join(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("plugin.toml");
    std::fs::write(&path, toml).unwrap();
    path
}

fn order_after_status(manager: &PluginManager) -> Vec<String> {
    let registry = manager.hooks();
    let status = ConnectionHooks::status_hooks(&registry).expect("status hooks registered");
    let mut response = serde_json::json!({});
    status.on_status_response(779, &mut response);
    response["order"]
        .as_array()
        .map(|values| {
            values
                .iter()
                .map(|value| value.as_str().unwrap().to_string())
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn discovers_and_enables_plugins_from_plugin_toml_directories() {
    let base = temp_base("discover");
    let plugins_dir = base.join("plugins");
    write_plugin_toml(
        &plugins_dir,
        "alpha",
        r#"
id = "test.alpha"
version = "0.1.0"
api = "0.1"
runtime = "static"
"#,
    );
    write_plugin_toml(
        &plugins_dir,
        "beta",
        r#"
id = "test.beta"
version = "0.1.0"
api = "0.1"
runtime = "static"

[dependencies]
"test.alpha" = "^0.1"
"#,
    );
    // 清单非法（API 不兼容）。
    write_plugin_toml(
        &plugins_dir,
        "bad",
        r#"
id = "test.bad"
version = "0.1.0"
api = "9.9"
runtime = "static"
"#,
    );
    // 清单合法但未注册工厂。
    write_plugin_toml(
        &plugins_dir,
        "nofactory",
        r#"
id = "test.nofactory"
version = "0.1.0"
api = "0.1"
runtime = "static"
"#,
    );
    // 非 static 运行时由其他加载器负责：StaticLoader 应忽略，
    // 但默认注册的 WasmLoader 会发现该候选并在加载阶段因模块缺失报错。
    write_plugin_toml(
        &plugins_dir,
        "wasm",
        r#"
id = "test.wasm"
version = "0.1.0"
api = "0.1"
runtime = "wasm"
entry = "test.wasm"
"#,
    );

    let loader = StaticLoader::new();
    loader.register("test.alpha", || Box::new(StatusPlugin::new("test.alpha")));
    loader.register("test.beta", || Box::new(StatusPlugin::new("test.beta")));
    assert_eq!(loader.factory_count(), 2);

    let mut manager = PluginManager::new(&base);
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&plugins_dir).clone();

    assert_eq!(
        report
            .enabled
            .iter()
            .map(|id| id.as_str())
            .collect::<Vec<_>>(),
        vec!["test.alpha", "test.beta"]
    );
    assert_eq!(report.discovered.len(), 3);
    assert_eq!(report.failures.len(), 3, "failures: {:?}", report.failures);
    assert!(report.has_errors());
    assert!(report.failures.iter().any(|failure| {
        failure.message.contains("test.bad") && failure.message.contains("requires api")
    }));
    assert!(report.failures.iter().any(|failure| {
        failure.plugin.as_deref() == Some("test.nofactory")
            && failure.message.contains("no static plugin factory")
    }));
    assert!(report.discovered.iter().any(|id| id.as_str() == "test.wasm"));
    assert!(!report.is_enabled("test.wasm"));
    assert!(report
        .failures
        .iter()
        .any(|failure| failure.plugin.as_deref() == Some("test.wasm")
            && failure.message.contains("module not found")));

    assert_eq!(
        order_after_status(&manager),
        vec!["test.alpha", "test.beta"]
    );

    let errors = manager.shutdown();
    assert!(errors.is_empty(), "shutdown errors: {errors:?}");
    assert!(manager.hooks().is_empty());
    assert!(manager.host().list().is_empty());

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn failed_enable_rolls_back_hooks_and_blocks_dependents_only() {
    let base = temp_base("rollback");
    let loader = StaticLoader::new();
    loader
        .register_builtin(manifest("test.good", &[]), || {
            Box::new(StatusPlugin::new("test.good"))
        })
        .unwrap();
    loader
        .register_builtin(manifest("test.bad", &[]), || {
            Box::new(StatusPlugin::failing("test.bad"))
        })
        .unwrap();
    loader
        .register_builtin(manifest("test.dep", &[("test.bad", "^0.1")]), || {
            Box::new(StatusPlugin::new("test.dep"))
        })
        .unwrap();

    let mut manager = PluginManager::new(&base);
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&base.join("plugins")).clone();

    assert_eq!(
        report
            .enabled
            .iter()
            .map(|id| id.as_str())
            .collect::<Vec<_>>(),
        vec!["test.good"]
    );
    assert_eq!(report.failures.len(), 2, "failures: {:?}", report.failures);
    assert!(report
        .failures
        .iter()
        .any(|failure| failure.plugin.as_deref() == Some("test.bad")
            && failure.message.contains("enable failed")));
    assert!(report
        .failures
        .iter()
        .any(|failure| failure.plugin.as_deref() == Some("test.dep")
            && failure.message.contains("dependency not enabled")));

    // test.bad 在 on_register 中注册的钩子已通过 cleanup 回滚。
    assert_eq!(order_after_status(&manager), vec!["test.good"]);
    assert_eq!(manager.hooks().plugin_ids().len(), 1);

    manager.shutdown();
    assert!(manager.hooks().is_empty());
}

#[test]
fn duplicate_ids_and_missing_dependencies_are_reported_without_blocking_independent_plugins() {
    let base = temp_base("duplicates");

    // 两个加载器发现同一 id：后者被记为重复并跳过。
    let loader_a = StaticLoader::new();
    loader_a
        .register_builtin(manifest("test.dup", &[]), || {
            Box::new(StatusPlugin::new("test.dup"))
        })
        .unwrap();
    let loader_b = StaticLoader::new();
    loader_b
        .register_builtin(manifest("test.dup", &[]), || {
            Box::new(StatusPlugin::new("test.dup"))
        })
        .unwrap();

    let mut manager = PluginManager::new(&base);
    manager.add_loader(Box::new(loader_a));
    manager.add_loader(Box::new(loader_b));
    let report = manager.load_all(&base.join("plugins")).clone();
    assert!(report.is_enabled("test.dup"));
    assert!(report
        .failures
        .iter()
        .any(|failure| failure.message.contains("duplicate plugin id")));

    // 缺失依赖：拓扑不可用，但独立插件仍能启用。
    let loader = StaticLoader::new();
    loader
        .register_builtin(manifest("test.independent", &[]), || {
            Box::new(StatusPlugin::new("test.independent"))
        })
        .unwrap();
    loader
        .register_builtin(manifest("test.missingdep", &[("test.nope", "^0.1")]), || {
            Box::new(StatusPlugin::new("test.missingdep"))
        })
        .unwrap();
    let mut manager = PluginManager::new(&base);
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&base.join("plugins")).clone();
    assert!(report.is_enabled("test.independent"));
    assert!(!report.is_enabled("test.missingdep"));
    assert!(report
        .failures
        .iter()
        .any(|failure| failure.message.contains("dependency not found")));
    assert_eq!(order_after_status(&manager), vec!["test.independent"]);
}

#[test]
fn manager_registers_core_sdk_service_and_clears_it_on_shutdown() {
    let base = temp_base("core_service");
    let loader = StaticLoader::new();
    loader
        .register_builtin(manifest("test.core", &[]), || {
            Box::new(StatusPlugin::new("test.core"))
        })
        .unwrap();
    let mut manager = PluginManager::new(&base);
    assert!(manager.shared().services().require::<CoreSdk>().is_ok());
    assert!(manager.shared().services().require::<HookRegistry>().is_ok());
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&base.join("plugins")).clone();
    assert!(report.is_enabled("test.core"));
    assert_eq!(manager.core().redstone_middleware_count(), 0);
    assert!(manager.shutdown().is_empty());
    assert!(manager.hooks().is_empty());
    assert_eq!(manager.core().redstone_middleware_count(), 0);
}
