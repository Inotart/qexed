//! 原生插件 ABI `config_read` / `config_write` 的核心配置事件接线验证。
//!
//! 核心 [`PluginConfigHost`] 独占 `<QEXED_ROOT>/plugins/<id>/config/<name>.toml`
//! 的文件 I/O 与 TOML 解析，按 `plugin_id` 定向发布 [`PluginConfigRead`]；原生
//! `host_config_read` 只读核心事件缓存并向插件注入 `qexed_native_on_config_read`，
//! `host_config_write` 只发布 [`PluginConfigSave`]。本测试用真实 `cdylib` 验证
//! 事件闭环、跨插件隔离与插件侧无 TOML 文件直读/直写。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use qexed_kernel::{
    EventPriority, PluginConfigHost, PluginConfigRead, PluginConfigSave, PluginHost, PluginManifest,
    PluginState,
};
use qexed_plugin::{NativeLoader, PluginCandidate, PluginSource};
use qexed_sdk_core::CoreSdk;

const EXAMPLE_ID: &str = "qexed.native.example";
const LOBBY_ID: &str = "qexed.lobby.native";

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

const LOBBY_MANIFEST: &str = r#"
id = "qexed.lobby.native"
version = "0.1.0"
api = "0.1"
runtime = "native"
entry = "qexed_lobby_native"

[capabilities]
"fs.read" = ["config/**"]
tick_budget_ms = 50.0
"#;

fn temp_root(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "qexed_native_config_events_{label}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../")
        .canonicalize()
        .expect("workspace root")
}

fn lib_name(entry: &str) -> String {
    format!(
        "{}{}{}",
        std::env::consts::DLL_PREFIX,
        entry,
        std::env::consts::DLL_SUFFIX
    )
}

fn find_library(entry: &str, extra_dir: Option<&Path>) -> Option<PathBuf> {
    let name = lib_name(entry);
    let mut dirs = Vec::new();
    if let Some(dir) = extra_dir {
        dirs.push(dir.to_path_buf());
    }
    if let Ok(target) = std::env::var("CARGO_TARGET_DIR") {
        let target = PathBuf::from(target);
        dirs.push(target.join("debug"));
        dirs.push(target.join("release"));
    }
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    dirs.push(base.join("../../../target/debug"));
    dirs.push(base.join("../../../target/release"));
    dirs.push(base.join("../../target/debug"));
    dirs.push(base.join("../../target/release"));
    for dir in dirs {
        let candidate = dir.join(&name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

struct ConfigEventFixture {
    root: PathBuf,
    host: PluginHost,
    config_host: Arc<PluginConfigHost>,
    core: CoreSdk,
    saves: Arc<Mutex<Vec<PluginConfigSave>>>,
    reads: Arc<Mutex<Vec<PluginConfigRead>>>,
}

impl ConfigEventFixture {
    fn new(label: &str) -> Self {
        let root = temp_root(label);
        let host = PluginHost::new(&root);
        let events = host.shared().events().clone();
        let config_host = Arc::new(PluginConfigHost::new(&root, events.clone()));
        config_host.attach();
        let core = CoreSdk::new();
        host.shared()
            .services()
            .provide(Arc::new(core.clone()))
            .expect("provide CoreSdk");
        host.shared()
            .services()
            .provide(config_host.clone())
            .expect("provide PluginConfigHost");

        let saves = Arc::new(Mutex::new(Vec::new()));
        let save_log = saves.clone();
        events.subscribe::<PluginConfigSave, _>(EventPriority::Monitor, move |event| {
            save_log.lock().unwrap().push(event.clone());
        });
        let reads = Arc::new(Mutex::new(Vec::new()));
        Self {
            root,
            host,
            config_host,
            core,
            saves,
            reads,
        }
    }

    fn load_native(&mut self, manifest_text: &str, library: &Path) {
        let manifest = PluginManifest::parse_toml(manifest_text).expect("valid manifest");
        let id = manifest.id.clone();
        let entry = manifest.entry.as_deref().expect("entry").to_string();
        let dir = self.root.join("plugins").join(&id);
        std::fs::create_dir_all(&dir).expect("plugin dir");
        std::fs::copy(library, dir.join(lib_name(entry.trim()))).expect("copy cdylib");
        std::fs::write(dir.join("plugin.toml"), manifest_text).expect("write manifest");

        let read_log = self.reads.clone();
        self.host
            .shared()
            .events()
            .subscribe_for_plugin::<PluginConfigRead, _>(
                id.clone(),
                EventPriority::Monitor,
                move |event| {
                    read_log.lock().unwrap().push(event.clone());
                },
            );

        let candidate = PluginCandidate {
            manifest: manifest.clone(),
            dir: Some(dir),
            source: PluginSource::Directory,
        };
        let plugin = NativeLoader::new()
            .load_native(&candidate)
            .expect("load native cdylib");
        let plugin_id = self.host.add_plugin(manifest, Box::new(plugin)).expect("add plugin");
        self.host.enable(&plugin_id).expect("enable plugin");
        assert_eq!(
            self.host.plugin_state(&plugin_id),
            Some(PluginState::Enabled)
        );
    }

    fn shutdown(&mut self) {
        assert!(self.host.unload_all().is_empty(), "clean native unload");
    }
}

#[test]
fn native_abi_config_read_uses_core_event_cache_and_write_emits_save_event() {
    let Some(lib) = find_library("qexed_native_example", None) else {
        qexed_log::stderr_line("skip native_config_events example: cdylib not built");
        return;
    };
    let mut fx = ConfigEventFixture::new("example");
    fx.load_native(EXAMPLE_MANIFEST, &lib);

    // 插件注册期尝试写入非核心配置名 `state.txt`：被路径校验拒绝，核心不产生保存事件或 .toml 文件。
    assert!(!fx
        .saves
        .lock()
        .unwrap()
        .iter()
        .any(|event| event.name == "state"));
    assert!(!fx
        .root
        .join("plugins/qexed.native.example/config/state.toml")
        .exists());
    assert!(!fx
        .root
        .join("plugins/qexed.native.example/config/state.txt")
        .exists());

    // 核心独占 TOML 解析与事件发布：config_read 拿到规范化 JSON。
    fx.config_host
        .save_config(EXAMPLE_ID, "settings", r#"{"motd":"core-value"}"#)
        .expect("core save");
    fx.config_host.publish_plugin_configs(EXAMPLE_ID);
    let seeded = fx
        .reads
        .lock()
        .unwrap()
        .iter()
        .any(|event| {
            event.plugin_id == EXAMPLE_ID
                && event.name == "settings"
                && event.content.as_deref() == Some(r#"{"motd":"core-value"}"#)
                && event.error.is_none()
        });
    assert!(seeded, "core published PluginConfigRead to native plugin");

    let core_json = fx
        .core
        .call_remote(EXAMPLE_ID, "read_config", b"settings.toml")
        .expect("read_config via host API");
    assert_eq!(core_json, br#"{"motd":"core-value"}"#);
    assert_eq!(
        fx.config_host.cached(EXAMPLE_ID, "settings").unwrap().as_deref(),
        Some(r#"{"motd":"core-value"}"#)
    );

    // 插件经 config_write 发送 PluginConfigSave，核心将 JSON 转为 TOML 并回执。
    let saved = fx.core.call_remote(
        EXAMPLE_ID,
        "write_config",
        b"settings\n{\"motd\":\"plugin-value\"}",
    );
    assert_eq!(saved.as_deref(), Ok(&b"ok"[..]));
    assert!(fx.saves.lock().unwrap().iter().any(|event| {
        event.plugin_id == EXAMPLE_ID
            && event.name == "settings"
            && event.content == r#"{"motd":"plugin-value"}"#
    }));
    let on_disk =
        std::fs::read_to_string(fx.root.join("plugins/qexed.native.example/config/settings.toml"))
            .expect("core wrote TOML");
    assert!(
        on_disk.contains("motd = \"plugin-value\""),
        "core owns JSON→TOML: {on_disk}"
    );
    assert!(!on_disk.contains('{'), "plugin did not write raw JSON: {on_disk}");
    assert_eq!(
        fx.config_host.cached(EXAMPLE_ID, "settings").unwrap().as_deref(),
        Some(r#"{"motd":"plugin-value"}"#)
    );
    assert!(fx.reads.lock().unwrap().iter().any(|event| {
        event.plugin_id == EXAMPLE_ID
            && event.name == "settings"
            && event.content.as_deref() == Some(r#"{"motd":"plugin-value"}"#)
    }));
    assert_eq!(
        fx.core
            .call_remote(EXAMPLE_ID, "read_config", b"settings")
            .unwrap(),
        br#"{"motd":"plugin-value"}"#
    );

    // 未缓存/不存在的配置返回空输出（而非直读文件失败），证明走事件缓存。
    assert_eq!(
        fx.core
            .call_remote(EXAMPLE_ID, "read_config", b"missing.toml")
            .unwrap(),
        b""
    );

    // 非法路径/穿越/绝对路径被拒绝。
    for bad in [
        b"../escape".as_slice(),
        b"/abs/config",
        b"sub/nested.txt",
        b"a\\b",
    ] {
        let mut write_req = bad.to_vec();
        write_req.extend_from_slice(b"\n");
        write_req.extend_from_slice(br#"{"bad":true}"#);
        assert!(
            fx.core.call_remote(EXAMPLE_ID, "write_config", &write_req).is_err(),
            "reject write path {:?}",
            String::from_utf8_lossy(bad)
        );
        assert!(
            fx.core.call_remote(EXAMPLE_ID, "read_config", bad).is_err(),
            "reject read path {:?}",
            String::from_utf8_lossy(bad)
        );
    }
    assert!(!fx.root.join("plugins/qexed.native.example/escape").exists());

    // 跨插件隔离：B 的配置事件不会流入 A，A 的 config_read 始终返回 A 的缓存。
    fx.config_host
        .save_config("other.plugin", "settings", r#"{"motd":"secret-of-b"}"#)
        .expect("core save for B");
    fx.config_host.publish_plugin_configs("other.plugin");
    assert_eq!(
        fx.core
            .call_remote(EXAMPLE_ID, "read_config", b"settings.toml")
            .unwrap(),
        br#"{"motd":"plugin-value"}"#
    );
    assert!(!fx.reads.lock().unwrap().iter().any(|event| {
        event.plugin_id == EXAMPLE_ID
            && event.content.as_deref() == Some(r#"{"motd":"secret-of-b"}"#)
    }));
    fx.shutdown();
    let _ = std::fs::remove_dir_all(&fx.root);
}

#[test]
fn lobby_cdylib_receives_core_config_read_event_bridge() {
    let workspace = workspace_root();
    let Some(lib) = find_library(
        "qexed_lobby_native",
        Some(&workspace.join("plugins/lobby-native/target/debug")),
    ) else {
        qexed_log::stderr_line("skip native_config_events lobby: cdylib not built");
        return;
    };
    let mut fx = ConfigEventFixture::new("lobby");
    let config_dir = fx.root.join("plugins/qexed.lobby.native/config");
    std::fs::create_dir_all(&config_dir).expect("lobby config dir");
    std::fs::write(
        config_dir.join("lobby.toml"),
        "enable = true\n\n[servers]\nlist = []\n",
    )
    .expect("seed TOML for core");

    fx.load_native(LOBBY_MANIFEST, &lib);

    let initial = fx
        .core
        .call_remote(LOBBY_ID, "state", b"")
        .expect("lobby state");
    let initial: serde_json::Value = serde_json::from_slice(&initial).unwrap();
    assert_eq!(initial["config_loaded"], false);

    // 核心读取并解析 TOML → 定向 PluginConfigRead → 宿主桥接 qexed_native_on_config_read。
    fx.config_host.publish_plugin_configs(LOBBY_ID);
    assert!(fx.reads.lock().unwrap().iter().any(|event| {
        event.plugin_id == LOBBY_ID
            && event.name == "lobby"
            && event.content.as_deref().is_some()
            && event.error.is_none()
    }));
    assert_eq!(
        fx.core.call_remote(LOBBY_ID, "reload", b"").unwrap(),
        b"ok",
        "native ConfigEventCache received core injected JSON"
    );
    let loaded = fx.core.call_remote(LOBBY_ID, "state", b"").unwrap();
    let loaded: serde_json::Value = serde_json::from_slice(&loaded).unwrap();
    assert_eq!(loaded["config_loaded"], true);
    let reloads = loaded["reloads"].as_u64().unwrap();

    // 核心保存并回执 PluginConfigRead → 再次桥接注入，插件可热重载。
    fx.config_host
        .save_config(
            LOBBY_ID,
            "lobby",
            r#"{"enable":true,"status_refresh_interval_ms":4321,"servers":{"list":[]}}"#,
        )
        .expect("core save lobby");
    assert_eq!(fx.core.call_remote(LOBBY_ID, "reload", b"").unwrap(), b"ok");
    let updated = fx.core.call_remote(LOBBY_ID, "state", b"").unwrap();
    let updated: serde_json::Value = serde_json::from_slice(&updated).unwrap();
    assert_eq!(updated["config_loaded"], true);
    assert!(updated["reloads"].as_u64().unwrap() > reloads);

    // 其他插件的配置事件不得触达本插件的定向订阅。
    fx.config_host
        .save_config(
            "qexed.lobby.acl.native",
            "lobby",
            r#"{"acl_only_marker":true}"#,
        )
        .expect("core save other plugin");
    fx.config_host.publish_plugin_configs("qexed.lobby.acl.native");
    assert!(!fx.reads.lock().unwrap().iter().any(|event| {
        event.plugin_id == LOBBY_ID
            && event.content.as_deref() == Some(r#"{"acl_only_marker":true}"#)
    }));
    fx.shutdown();
    let _ = std::fs::remove_dir_all(&fx.root);
}

#[test]
fn config_host_cache_and_events_are_keyed_by_plugin_id() {
    let fx = ConfigEventFixture::new("cache");
    let shared = fx.host.shared();
    let events = shared.events();
    let seen_a = Arc::new(Mutex::new(Vec::<PluginConfigRead>::new()));
    let seen_b = Arc::new(Mutex::new(Vec::<PluginConfigRead>::new()));
    let log_a = seen_a.clone();
    let log_b = seen_b.clone();
    events.subscribe_for_plugin::<PluginConfigRead, _>("a.plugin", EventPriority::Normal, move |event| {
        log_a.lock().unwrap().push(event.clone());
    });
    events.subscribe_for_plugin::<PluginConfigRead, _>("b.plugin", EventPriority::Normal, move |event| {
        log_b.lock().unwrap().push(event.clone());
    });

    fx.config_host.save_config("a.plugin", "main", r#"{"who":"A"}"#).unwrap();
    fx.config_host.save_config("b.plugin", "main", r#"{"who":"B"}"#).unwrap();
    fx.config_host.publish_plugin_configs("a.plugin");
    fx.config_host.publish_plugin_configs("b.plugin");

    assert_eq!(
        fx.config_host.cached("a.plugin", "main").unwrap().as_deref(),
        Some(r#"{"who":"A"}"#)
    );
    assert_eq!(
        fx.config_host.cached("b.plugin", "main").unwrap().as_deref(),
        Some(r#"{"who":"B"}"#)
    );
    assert_eq!(fx.config_host.cached("a.plugin", "other"), None);
    assert_eq!(events.handler_count_for_plugin::<PluginConfigRead>("a.plugin"), 1);
    assert_eq!(events.handler_count_for_plugin::<PluginConfigRead>("b.plugin"), 1);
    assert_eq!(seen_a.lock().unwrap().len(), 1);
    assert_eq!(seen_a.lock().unwrap()[0].content.as_deref(), Some(r#"{"who":"A"}"#));
    assert_eq!(seen_b.lock().unwrap().len(), 1);
    assert_eq!(seen_b.lock().unwrap()[0].content.as_deref(), Some(r#"{"who":"B"}"#));
    let _ = std::fs::remove_dir_all(&fx.root);
}
