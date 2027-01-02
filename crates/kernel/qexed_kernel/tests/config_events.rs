//! 核心侧插件配置事件契约测试：路径隔离、定向路由、保存落盘与回执、取消订阅。
//!
//! 全部通过内存事件与临时目录完成；事件内容由核心解析为规范化 JSON，
//! 插件侧仅需 `serde_json`，不接触任何 TOML 库。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use qexed_kernel::config_events::{PluginConfigRead, PluginConfigSave};
use qexed_kernel::config_host::PluginConfigHost;
use qexed_kernel::manifest::{Capabilities, KERNEL_API_VERSION, PluginManifest, PluginRuntime};
use qexed_kernel::{EventBus, KernelError, Plugin, PluginContext, PluginHost, PluginState};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempRoot(PathBuf);

impl TempRoot {
    fn new(label: &str) -> Self {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "qexed_config_events_{label}_{}_{seq}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp root");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn write_plugin_config(&self, plugin_id: &str, name: &str, content: &str) -> PathBuf {
        let file = self
            .0
            .join("plugins")
            .join(plugin_id)
            .join("config")
            .join(format!("{name}.toml"));
        std::fs::create_dir_all(file.parent().expect("parent dir")).expect("create config dir");
        std::fs::write(&file, content).expect("write config");
        file
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn manifest(id: &str) -> PluginManifest {
    PluginManifest {
        id: id.to_string(),
        version: "1.0.0".to_string(),
        api: KERNEL_API_VERSION.to_string(),
        runtime: PluginRuntime::Static,
        entry: None,
        dependencies: Default::default(),
        provides: Default::default(),
        requires: Default::default(),
        capabilities: Capabilities::default(),
    }
}

/// 订阅 `PluginConfigRead` 并在 `on_register` 中通过 `PluginContext` 记录事件的测试插件。
struct Subscriber {
    seen: Arc<Mutex<Vec<PluginConfigRead>>>,
    save_json: Option<String>,
}

impl Plugin for Subscriber {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let seen = self.seen.clone();
        ctx.subscribe_config_read(move |event| {
            seen.lock().unwrap_or_else(|err| err.into_inner()).push(event.clone());
        });
        Ok(())
    }

    fn on_enable(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        if let Some(json) = &self.save_json {
            assert!(ctx.send_config_save("main", json.clone()));
        }
        Ok(())
    }
}

#[derive(Debug, serde::Deserialize)]
#[serde(default)]
struct SampleConfig {
    enable: bool,
    label: String,
    interval_ms: u64,
}

impl Default for SampleConfig {
    fn default() -> Self {
        Self {
            enable: false,
            label: "default".to_string(),
            interval_ms: 1000,
        }
    }
}

#[test]
fn read_events_are_routed_by_plugin_id_and_never_leak_between_plugins() {
    let root = TempRoot::new("isolation");
    root.write_plugin_config("a.plugin", "main", "enable = true\nlabel = \"A\"\n");
    root.write_plugin_config("b.plugin", "main", "enable = true\nlabel = \"B\"\n");

    let mut host = PluginHost::new(root.path());
    let config_host = Arc::new(PluginConfigHost::new(root.path(), host.shared().events().clone()));
    host.shared().services().provide(config_host.clone()).unwrap();

    let seen_a = Arc::new(Mutex::new(Vec::new()));
    let seen_b = Arc::new(Mutex::new(Vec::new()));
    let id_a = host
        .add_plugin(
            manifest("a.plugin"),
            Box::new(Subscriber {
                seen: seen_a.clone(),
                save_json: None,
            }),
        )
        .unwrap();
    let id_b = host
        .add_plugin(
            manifest("b.plugin"),
            Box::new(Subscriber {
                seen: seen_b.clone(),
                save_json: None,
            }),
        )
        .unwrap();
    host.enable_all().unwrap();

    // 启动加载阶段由核心发布各自 `config/*.toml` 内容。
    config_host.publish_plugin_configs(id_a.as_str());
    config_host.publish_plugin_configs(id_b.as_str());
    assert_eq!(host.plugin_state(&id_a), Some(PluginState::Enabled));
    assert_eq!(host.plugin_state(&id_b), Some(PluginState::Enabled));

    // 普通 publish 不会触达插件定向订阅，防止事件绕过路由。
    let shared = host.shared();
    let events = shared.events();
    assert_eq!(
        events.publish(&mut PluginConfigRead {
            plugin_id: "a.plugin".to_string(),
            name: "main".to_string(),
            content: Some(r#"{"label":"LEAK"}"#.to_string()),
            error: None,
        }),
        0
    );

    let guard_a = seen_a.lock().unwrap_or_else(|err| err.into_inner());
    let guard_b = seen_b.lock().unwrap_or_else(|err| err.into_inner());
    assert_eq!(guard_a.len(), 1);
    assert_eq!(guard_b.len(), 1);
    let a_json = guard_a[0].content.as_deref().expect("A content");
    let b_json = guard_b[0].content.as_deref().expect("B content");
    let a_cfg: SampleConfig = serde_json::from_str(a_json).expect("A valid JSON");
    let b_cfg: SampleConfig = serde_json::from_str(b_json).expect("B valid JSON");
    assert_eq!(a_cfg.label, "A");
    assert_eq!(b_cfg.label, "B");
    assert_eq!(a_cfg.interval_ms, 1000); // 缺省字段由插件 serde(default) 补齐
    assert!(!guard_a.iter().any(|e| e.content.as_deref().is_some_and(|c| c.contains("\"B\""))));
    assert!(!guard_b.iter().any(|e| e.content.as_deref().is_some_and(|c| c.contains("\"A\""))));
    assert_eq!(events.handler_count_for_plugin::<PluginConfigRead>("a.plugin"), 1);
    assert_eq!(events.handler_count_for_plugin::<PluginConfigRead>("b.plugin"), 1);
}

#[test]
fn read_event_content_is_canonical_json_parsable_by_plugin_without_toml() {
    let root = TempRoot::new("read");
    root.write_plugin_config(
        "a.plugin",
        "main",
        r#"
        enable = true
        label = "大厅"
        interval_ms = 250
        "#,
    );
    let mut host = PluginHost::new(root.path());
    let config_host = Arc::new(PluginConfigHost::new(root.path(), host.shared().events().clone()));
    host.shared().services().provide(config_host.clone()).unwrap();

    let seen = Arc::new(Mutex::new(Vec::new()));
    host.add_plugin(
        manifest("a.plugin"),
        Box::new(Subscriber {
            seen: seen.clone(),
            save_json: None,
        }),
    )
    .unwrap();
    host.enable_all().unwrap();
    config_host.publish_read("a.plugin", "main");

    let guard = seen.lock().unwrap_or_else(|err| err.into_inner());
    assert_eq!(guard.len(), 1);
    assert_eq!(guard[0].plugin_id, "a.plugin");
    assert_eq!(guard[0].name, "main");
    assert!(guard[0].error.is_none());
    let cfg: SampleConfig =
        serde_json::from_str(guard[0].content.as_deref().unwrap()).expect("canonical JSON");
    assert!(cfg.enable);
    assert_eq!(cfg.label, "大厅");
    assert_eq!(cfg.interval_ms, 250);
    assert_eq!(
        config_host.cached("a.plugin", "main").expect("cached").as_deref(),
        guard[0].content.as_deref()
    );
}

#[test]
fn save_event_persists_toml_and_publishes_receipt() {
    let root = TempRoot::new("save");
    let mut host = PluginHost::new(root.path());
    let config_host = Arc::new(PluginConfigHost::new(root.path(), host.shared().events().clone()));
    config_host.attach();
    host.shared().services().provide(config_host.clone()).unwrap();

    let seen = Arc::new(Mutex::new(Vec::new()));
    host.add_plugin(
        manifest("a.plugin"),
        Box::new(Subscriber {
            seen: seen.clone(),
            save_json: Some(r#"{"enable":true,"label":"saved","interval_ms":500}"#.to_string()),
        }),
    )
    .unwrap();
    host.enable_all().unwrap();

    let file = root.path().join("plugins/a.plugin/config/main.toml");
    let raw = std::fs::read_to_string(&file).expect("save wrote TOML file");
    let doc: toml_edit::DocumentMut = raw
        .parse::<toml_edit::DocumentMut>()
        .expect("saved file is valid TOML");
    assert_eq!(doc["label"].as_str(), Some("saved"));
    assert_eq!(doc["interval_ms"].as_integer(), Some(500));

    let guard = seen.lock().unwrap_or_else(|err| err.into_inner());
    assert_eq!(guard.len(), 1);
    assert!(guard[0].error.is_none());
    let receipt: SampleConfig =
        serde_json::from_str(guard[0].content.as_deref().unwrap()).expect("receipt JSON");
    assert_eq!(receipt.label, "saved");
    assert_eq!(receipt.interval_ms, 500);
}

#[test]
fn illegal_paths_and_invalid_content_are_rejected_with_error_receipt() {
    let root = TempRoot::new("reject");
    let mut host = PluginHost::new(root.path());
    let config_host = Arc::new(PluginConfigHost::new(root.path(), host.shared().events().clone()));
    config_host.attach();
    host.shared().services().provide(config_host.clone()).unwrap();

    for (plugin, name) in [
        ("a.plugin", "../evil"),
        ("a.plugin", "main.toml"),
        ("a.plugin", "/abs"),
        ("a.plugin/../b", "main"),
        ("", "main"),
    ] {
        assert!(
            config_host.resolve_config_path(plugin, name).is_err(),
            "should reject ({plugin:?}, {name:?})"
        );
    }
    assert!(config_host.save_config("a.plugin", "main", "not json").is_err());
    assert!(config_host.save_config("a.plugin", "main", "[1,2,3]").is_err());

    let seen = Arc::new(Mutex::new(Vec::new()));
    host.add_plugin(
        manifest("a.plugin"),
        Box::new(Subscriber {
            seen: seen.clone(),
            save_json: None,
        }),
    )
    .unwrap();
    host.enable_all().unwrap();

    // 非法保存请求：核心拒绝写盘并回执错误，不泄露其他插件配置。
    host.shared().events().publish(&mut PluginConfigSave {
        plugin_id: "a.plugin".to_string(),
        name: "../evil".to_string(),
        content: r#"{"enable":true}"#.to_string(),
    });
    assert!(!root.path().join("plugins/a.plugin/config/evil.toml").exists());
    {
        let guard = seen.lock().unwrap_or_else(|err| err.into_inner());
        assert_eq!(guard.len(), 1);
        assert!(guard[0].content.is_none());
        assert!(guard[0].error.is_some());
    }

    // 磁盘上非法 TOML：读取事件携带错误而非 panic。
    root.write_plugin_config("a.plugin", "broken", "enable = [not valid");
    config_host.publish_read("a.plugin", "broken");
    let guard = seen.lock().unwrap_or_else(|err| err.into_inner());
    assert_eq!(guard.len(), 2);
    assert!(guard[1].content.is_none());
    assert!(guard[1].error.is_some());
}

#[test]
fn disable_and_on_cleanup_cancel_config_subscription() {
    let root = TempRoot::new("cleanup");
    let mut host = PluginHost::new(root.path());
    let config_host = Arc::new(PluginConfigHost::new(root.path(), host.shared().events().clone()));
    host.shared().services().provide(config_host.clone()).unwrap();

    let seen = Arc::new(Mutex::new(Vec::new()));
    let cleanup_calls = Arc::new(Mutex::new(0));
    struct CleanupSubscriber {
        seen: Arc<Mutex<Vec<PluginConfigRead>>>,
        cleanup_calls: Arc<Mutex<u32>>,
    }
    impl Plugin for CleanupSubscriber {
        fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
            let seen = self.seen.clone();
            ctx.subscribe_config_read(move |event| {
                seen.lock()
                    .unwrap_or_else(|err| err.into_inner())
                    .push(event.clone());
            });
            let calls = self.cleanup_calls.clone();
            ctx.on_cleanup(move || {
                *calls.lock().unwrap_or_else(|err| err.into_inner()) += 1;
            });
            Ok(())
        }
    }

    let id = host
        .add_plugin(
            manifest("a.plugin"),
            Box::new(CleanupSubscriber {
                seen: seen.clone(),
                cleanup_calls: cleanup_calls.clone(),
            }),
        )
        .unwrap();
    host.enable(&id).unwrap();
    let shared = host.shared();
    let events = shared.events();
    assert_eq!(events.handler_count_for_plugin::<PluginConfigRead>("a.plugin"), 1);
    config_host.publish_read("a.plugin", "main");
    assert_eq!(seen.lock().unwrap_or_else(|err| err.into_inner()).len(), 1);

    host.disable(&id).unwrap();
    assert_eq!(*cleanup_calls.lock().unwrap_or_else(|err| err.into_inner()), 1);
    assert_eq!(events.handler_count_for_plugin::<PluginConfigRead>("a.plugin"), 0);
    config_host.publish_read("a.plugin", "main");
    assert_eq!(seen.lock().unwrap_or_else(|err| err.into_inner()).len(), 1);
}

#[test]
fn typed_load_with_defaults_uses_qexed_config_1_0_0_api() {
    #[derive(Debug, serde::Serialize, serde::Deserialize)]
    #[serde(default)]
    struct TypedConfig {
        enable: bool,
        label: String,
        interval_ms: u64,
    }
    impl Default for TypedConfig {
        fn default() -> Self {
            Self {
                enable: false,
                label: String::new(),
                interval_ms: 1000,
            }
        }
    }
    impl qexed_config::Config for TypedConfig {
        const PATH: &'static str = "config";
        const NAME: &'static str = "main";
    }

    let root = TempRoot::new("typed");
    root.write_plugin_config(
        "a.plugin",
        "main",
        "enable = true\nlabel = \"typed\"\n",
    );
    let config_host = PluginConfigHost::new(root.path(), EventBus::new());

    let cfg: TypedConfig = config_host.load_with_defaults("a.plugin", false).unwrap();
    assert!(cfg.enable);
    assert_eq!(cfg.label, "typed");
    assert_eq!(cfg.interval_ms, 1000);
}
