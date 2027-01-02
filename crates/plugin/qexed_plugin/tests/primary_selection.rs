//! 单主接口启动选择：单候选、环境变量覆盖、交互选择、非 TTY 回退、非法输入与退出清理。

use std::collections::BTreeMap;
use std::io::{BufRead, Cursor, Write};
use std::path::PathBuf;
use std::sync::Arc;

use qexed_kernel::manifest::{
    INTERFACE_CHUNK_READER, INTERFACE_CHUNK_SOURCE, KERNEL_API_VERSION, Provides,
};
use qexed_kernel::primary::{
    DEFAULT_CHUNK_READER_PLUGIN, DEFAULT_INTERACTIVE_ATTEMPTS, InteractivePrimarySelector,
    PrimaryConfig, PrimarySelectionRequest, PrimarySelector, env_key, resolve_primary,
};
use qexed_kernel::{Capabilities, KernelError, Plugin, PluginManifest, PluginRuntime, Requires};
use qexed_plugin::{PluginManager, StaticLoader};

struct NoopPlugin;

impl Plugin for NoopPlugin {}

fn manifest(id: &str, interfaces: &[&str]) -> PluginManifest {
    PluginManifest {
        id: id.to_string(),
        version: "0.1.0".to_string(),
        api: KERNEL_API_VERSION.to_string(),
        runtime: PluginRuntime::Static,
        entry: None,
        dependencies: BTreeMap::new(),
        provides: Provides {
            services: Vec::new(),
            interfaces: interfaces.iter().map(|s| (*s).to_string()).collect(),
        },
        requires: Requires::default(),
        capabilities: Capabilities::default(),
    }
}

fn temp_base(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "qexed_primary_selection_{label}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}

fn manager_with(manifests: &[PluginManifest], config: PrimaryConfig) -> (PathBuf, PluginManager) {
    let base = temp_base("case");
    let loader = StaticLoader::new();
    for m in manifests {
        let m = m.clone();
        loader
            .register_builtin(m, || Box::new(NoopPlugin))
            .expect("valid builtin manifest");
    }
    let mut manager = PluginManager::new(&base);
    manager.add_loader(Box::new(loader));
    manager.set_primary_config(config);
    (base, manager)
}

fn no_env_config() -> PrimaryConfig {
    PrimaryConfig {
        env: Some(Arc::new(|_| None)),
        selector: None,
        interactive_tty: Some(false),
        max_attempts: DEFAULT_INTERACTIVE_ATTEMPTS,
    }
}

fn env_config(key: String, value: String) -> PrimaryConfig {
    PrimaryConfig {
        env: Some(Arc::new(move |name| (name == key).then(|| value.clone()))),
        selector: None,
        interactive_tty: Some(false),
        max_attempts: DEFAULT_INTERACTIVE_ATTEMPTS,
    }
}

#[test]
fn single_candidate_is_selected_automatically() {
    let (base, mut manager) = manager_with(
        &[manifest("acme.only_reader", &[INTERFACE_CHUNK_READER])],
        no_env_config(),
    );
    let report = manager.load_all(&base.join("plugins")).clone();
    assert!(!report.has_errors(), "failures: {:?}", report.failures);
    assert_eq!(
        manager.primary_provider(INTERFACE_CHUNK_READER),
        Some("acme.only_reader")
    );
    assert_eq!(
        manager.primary_selections().get(INTERFACE_CHUNK_READER),
        Some(&"acme.only_reader".to_string())
    );
    assert_eq!(manager.primary_provider(INTERFACE_CHUNK_SOURCE), None);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn multiple_candidates_can_be_overridden_by_env_var() {
    let (base, mut manager) = manager_with(
        &[
            manifest(DEFAULT_CHUNK_READER_PLUGIN, &[INTERFACE_CHUNK_READER]),
            manifest("acme.first_reader", &[INTERFACE_CHUNK_READER]),
            manifest("acme.custom_reader", &[INTERFACE_CHUNK_READER]),
        ],
        env_config(
            env_key(INTERFACE_CHUNK_READER),
            "acme.custom_reader".to_string(),
        ),
    );
    let report = manager.load_all(&base.join("plugins")).clone();
    assert!(!report.has_errors(), "failures: {:?}", report.failures);
    assert_eq!(
        manager.primary_provider(INTERFACE_CHUNK_READER),
        Some("acme.custom_reader")
    );
    assert_eq!(
        report.primaries.get(INTERFACE_CHUNK_READER),
        Some(&"acme.custom_reader".to_string())
    );
    // 其余候选仍作为普通插件加载。
    assert!(report.is_enabled("acme.first_reader"));
    assert!(report.is_enabled(DEFAULT_CHUNK_READER_PLUGIN));
    let _ = std::fs::remove_dir_all(&base);
}

struct PickingSelector {
    pick: String,
}

impl PrimarySelector for PickingSelector {
    fn select(
        &self,
        request: &PrimarySelectionRequest<'_>,
        output: &mut dyn Write,
        _input: &mut dyn BufRead,
    ) -> Result<Option<String>, KernelError> {
        assert_eq!(request.interface, INTERFACE_CHUNK_READER);
        assert_eq!(request.default_provider, Some(DEFAULT_CHUNK_READER_PLUGIN));
        assert_eq!(request.env_var, "QEXED_PRIMARY_QEXED_CHUNK_READER");
        writeln!(output, "interactive prompt for {}", request.interface)?;
        for candidate in request.candidates {
            writeln!(output, "candidate={candidate}")?;
        }
        Ok(Some(self.pick.clone()))
    }
}

#[test]
fn multiple_candidates_with_custom_selector_choose_interactively() {
    let (base, mut manager) = manager_with(
        &[
            manifest(DEFAULT_CHUNK_READER_PLUGIN, &[INTERFACE_CHUNK_READER]),
            manifest("acme.first_reader", &[INTERFACE_CHUNK_READER]),
            manifest("acme.second_reader", &[INTERFACE_CHUNK_READER]),
        ],
        PrimaryConfig {
            env: Some(Arc::new(|_| None)),
            selector: Some(Arc::new(PickingSelector {
                pick: "acme.second_reader".to_string(),
            })),
            interactive_tty: Some(true),
            max_attempts: 3,
        },
    );
    let mut output = Vec::new();
    let report = manager
        .load_all_with_io(
            &base.join("plugins"),
            &mut output,
            &mut Cursor::new(Vec::new()),
        )
        .clone();
    assert!(!report.has_errors(), "failures: {:?}", report.failures);
    assert_eq!(
        manager.primary_provider(INTERFACE_CHUNK_READER),
        Some("acme.second_reader")
    );
    let prompt = String::from_utf8(output).unwrap();
    assert!(prompt.contains(DEFAULT_CHUNK_READER_PLUGIN));
    assert!(prompt.contains("acme.first_reader"));
    assert!(prompt.contains("acme.second_reader"));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn interactive_selector_retries_bounded_times_on_invalid_input() {
    let slot = qexed_kernel::primary::PrimarySlot::new(
        INTERFACE_CHUNK_READER,
        DEFAULT_CHUNK_READER_PLUGIN,
    )
    .unwrap();
    let candidates = vec![
        DEFAULT_CHUNK_READER_PLUGIN.to_string(),
        "acme.reader".to_string(),
    ];
    let config = PrimaryConfig {
        env: Some(Arc::new(|_| None)),
        selector: Some(Arc::new(InteractivePrimarySelector::new())),
        interactive_tty: Some(true),
        max_attempts: 3,
    };
    let mut output = Vec::new();
    let mut input = Cursor::new("nope\n99\n1\n".as_bytes());
    let resolution = resolve_primary(&slot, &candidates, &config, &mut output, &mut input).unwrap();
    assert_eq!(resolution.choice.provider, "acme.reader");
    let prompt = String::from_utf8(output).unwrap();
    assert_eq!(prompt.matches("invalid selection").count(), 2);

    // 耗尽重问次数后回退默认内置项，绝不阻塞。
    let mut output = Vec::new();
    let mut input = Cursor::new("bad\nbad\nbad\n".as_bytes());
    let resolution = resolve_primary(&slot, &candidates, &config, &mut output, &mut input).unwrap();
    assert_eq!(resolution.choice.provider, DEFAULT_CHUNK_READER_PLUGIN);
    assert!(!resolution.warnings.is_empty());
}

#[test]
fn non_tty_falls_back_to_default_builtin() {
    let (base, mut manager) = manager_with(
        &[
            manifest("acme.alpha_reader", &[INTERFACE_CHUNK_READER]),
            manifest(DEFAULT_CHUNK_READER_PLUGIN, &[INTERFACE_CHUNK_READER]),
            manifest("acme.zeta_reader", &[INTERFACE_CHUNK_READER]),
        ],
        PrimaryConfig {
            env: Some(Arc::new(|_| None)),
            selector: Some(Arc::new(PickingSelector {
                pick: "acme.alpha_reader".to_string(),
            })),
            interactive_tty: Some(false),
            max_attempts: 3,
        },
    );
    let report = manager.load_all(&base.join("plugins")).clone();
    assert!(!report.has_errors(), "failures: {:?}", report.failures);
    assert_eq!(
        manager.primary_provider(INTERFACE_CHUNK_READER),
        Some(DEFAULT_CHUNK_READER_PLUGIN)
    );
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn invalid_env_var_and_invalid_selector_result_do_not_crash() {
    let key = env_key(INTERFACE_CHUNK_READER);
    let (base, mut manager) = manager_with(
        &[
            manifest(DEFAULT_CHUNK_READER_PLUGIN, &[INTERFACE_CHUNK_READER]),
            manifest("acme.reader", &[INTERFACE_CHUNK_READER]),
        ],
        env_config(key.clone(), "acme.not_installed".to_string()),
    );
    let report = manager.load_all(&base.join("plugins")).clone();
    assert!(report.has_errors());
    assert!(
        report
            .failures
            .iter()
            .any(|failure| failure.message.contains(&key)
                && failure.message.contains("acme.not_installed"))
    );
    assert_eq!(manager.primary_provider(INTERFACE_CHUNK_READER), None);
    // 失败不阻断插件本身加载。
    assert!(report.is_enabled("acme.reader"));
    let _ = std::fs::remove_dir_all(&base);

    let (base, mut manager) = manager_with(
        &[
            manifest(DEFAULT_CHUNK_READER_PLUGIN, &[INTERFACE_CHUNK_READER]),
            manifest("acme.reader", &[INTERFACE_CHUNK_READER]),
        ],
        PrimaryConfig {
            env: Some(Arc::new(|_| None)),
            selector: Some(Arc::new(PickingSelector {
                pick: "acme.unknown".to_string(),
            })),
            interactive_tty: Some(true),
            max_attempts: 3,
        },
    );
    let mut output = Vec::new();
    let report = manager
        .load_all_with_io(
            &base.join("plugins"),
            &mut output,
            &mut Cursor::new(Vec::new()),
        )
        .clone();
    assert!(!report.has_errors(), "failures: {:?}", report.failures);
    assert_eq!(
        manager.primary_provider(INTERFACE_CHUNK_READER),
        Some(DEFAULT_CHUNK_READER_PLUGIN)
    );
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn unrelated_plugins_do_not_affect_selection() {
    let (base, mut manager) = manager_with(
        &[
            manifest("qexed.play.26_4_1", &[]),
            manifest("acme.custom_service", &["acme.some_interface"]),
            manifest("acme.source", &[INTERFACE_CHUNK_SOURCE]),
            manifest("acme.reader", &[INTERFACE_CHUNK_READER]),
        ],
        no_env_config(),
    );
    let report = manager.load_all(&base.join("plugins")).clone();
    assert!(!report.has_errors(), "failures: {:?}", report.failures);
    assert_eq!(
        manager.primary_provider(INTERFACE_CHUNK_READER),
        Some("acme.reader")
    );
    assert_eq!(
        manager.primary_provider(INTERFACE_CHUNK_SOURCE),
        Some("acme.source")
    );
    assert_eq!(manager.primary_selections().len(), 2);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn shutdown_clears_primary_selections() {
    let (base, mut manager) = manager_with(
        &[
            manifest(DEFAULT_CHUNK_READER_PLUGIN, &[INTERFACE_CHUNK_READER]),
            manifest("acme.reader", &[INTERFACE_CHUNK_READER]),
            manifest("qexed.world.vanilla", &[INTERFACE_CHUNK_SOURCE]),
        ],
        no_env_config(),
    );
    let report = manager.load_all(&base.join("plugins")).clone();
    assert!(!report.has_errors(), "failures: {:?}", report.failures);
    assert_eq!(manager.primary_selections().len(), 2);

    assert!(manager.shutdown().is_empty());
    assert!(manager.primary_selections().is_empty());
    assert_eq!(manager.primary_provider(INTERFACE_CHUNK_READER), None);
    assert_eq!(manager.primary_provider(INTERFACE_CHUNK_SOURCE), None);
    let _ = std::fs::remove_dir_all(&base);
}
