//! `empirical_formula` 配置语义、`PluginConfigRead`/`PluginConfigSave` 核心接线、
//! `XpHook` 顶替与注销自动恢复的集成测试。

use std::sync::{Arc, RwLock};

use qexed_kernel::{KernelError, Plugin, PluginConfigHost, PluginConfigRead, PluginContext, PluginId, PluginManifest};
use qexed_plugin::{PluginManager, StaticLoader};
use qexed_xp::{
    BuiltinFormula, DefaultXpHook, FormulaSpec, QexedXpPlugin, XpConfig, XpHook, XpHookRegistry,
    config::{CONFIG_NAME, publish_config_save},
};

/// 第三方示例 hook：完全自定义公式（每级恒定 10 XP）并覆写发放逻辑。
struct FlatTenXpHook;

impl XpHook for FlatTenXpHook {
    fn formula_label(&self) -> String {
        "FlatTen".to_string()
    }

    fn needed_for_next_level(&self, _level: i32) -> i32 {
        10
    }

    fn total_xp_for_level(&self, level: i32) -> i32 {
        (level.max(0) as i64).saturating_mul(10).min(i64::from(i32::MAX)) as i32
    }

    fn add_experience(
        &self,
        total: i32,
        level: i32,
        _progress: f32,
        amount: i32,
    ) -> (f32, i32, i32) {
        (
            0.42,
            level.saturating_add(1),
            (i64::from(total) + i64::from(amount)).clamp(0, i64::from(i32::MAX)) as i32,
        )
    }
}

#[test]
fn empirical_formula_three_builtin_values_select_wiki_formulas() {
    for (name, formula, l15, l30) in [
        ("Now", BuiltinFormula::Now, 315, 1395),
        ("1.3.1", BuiltinFormula::V131, 255, 825),
        ("Beta 1.8", BuiltinFormula::Beta18, 469, 1725),
    ] {
        let config = XpConfig {
            empirical_formula: name.to_string(),
            ..XpConfig::default()
        };
        assert_eq!(config.formula_spec(), FormulaSpec::Builtin(formula));
        assert_eq!(config.resolution().fallback_warning, None);
        let hook = DefaultXpHook::new(Arc::new(RwLock::new(config)));
        assert_eq!(hook.formula_label(), name);
        assert_eq!(hook.effective_formula(), formula);
        assert_eq!(hook.total_xp_for_level(15), l15);
        assert_eq!(hook.total_xp_for_level(30), l30);
        assert_eq!(hook.state_for_total(l30), (0.0, 30, l30));
    }
}

#[test]
fn empirical_formula_label_values_are_recorded_and_fall_back_to_now() {
    for label in ["CustomRPG", "now", "Beta1.8", "", "  Now"] {
        let config = XpConfig {
            empirical_formula: label.to_string(),
            ..XpConfig::default()
        };
        let spec = config.formula_spec();
        assert_eq!(spec, FormulaSpec::Label(label.to_string()), "label={label:?}");
        let resolution = config.resolution();
        assert_eq!(resolution.effective, BuiltinFormula::Now);
        let warning = resolution.fallback_warning.unwrap();
        assert!(warning.contains(label), "warning should record label: {warning}");

        let hook = DefaultXpHook::new(Arc::new(RwLock::new(config)));
        assert_eq!(hook.formula_label(), label);
        assert_eq!(hook.effective_formula(), BuiltinFormula::Now);
        // 未替代时按 Now 公式真实计算，不伪造自定义公式。
        assert_eq!(hook.needed_for_next_level(0), 7);
        assert_eq!(hook.total_xp_for_level(30), 1395);
        assert_eq!(hook.state_for_total(352), (0.0, 16, 352));
    }
}

#[test]
fn config_cap_and_keep_inventory_apply_to_default_hook() {
    let config = XpConfig::from_json(
        r#"{"empirical_formula":"Now","max_total_experience":100,"keep_inventory_on_death":true}"#,
    )
    .unwrap();
    let hook = DefaultXpHook::new(Arc::new(RwLock::new(config)));
    assert_eq!(hook.max_total_experience(), 100);
    let capped = BuiltinFormula::Now.state_for_total(100);
    assert_eq!(hook.add_experience(0, 0, 0.0, 1000), capped);
    assert_eq!(hook.add_experience(100, capped.1, capped.0, -1000), (0.0, 0, 0));
    assert_eq!(hook.give_experience_levels(0, 0, 0.0, 30), capped);
}

#[test]
fn core_config_host_save_and_read_event_drive_default_hook() {
    let root = std::env::temp_dir().join(format!(
        "qexed_xp_config_host_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let events = qexed_kernel::EventBus::new();
    let host = PluginConfigHost::new(&root, events.clone());
    host.attach();

    let config = Arc::new(RwLock::new(XpConfig::default()));
    let sub = qexed_xp::config::subscribe_config_read(&events, QexedXpPlugin::ID, config.clone());
    let hook = DefaultXpHook::new(config.clone());

    // 无配置文件时核心推送 content=None，保留内嵌默认。
    host.publish_read(QexedXpPlugin::ID, CONFIG_NAME);
    assert_eq!(hook.needed_for_next_level(0), 7);

    // 插件通过 PluginConfigSave 发布 JSON，核心转换为 TOML 写盘并回执 PluginConfigRead。
    let desired = XpConfig::from_json(
        r#"{"empirical_formula":"Beta 1.8","max_total_experience":4625,"keep_inventory_on_death":true}"#,
    )
    .unwrap();
    publish_config_save(&events, QexedXpPlugin::ID, &desired);
    assert_eq!(*config.read().unwrap(), desired);
    assert_eq!(hook.total_xp_for_level(50), 4625);
    assert_eq!(hook.state_for_total(4625), (0.0, 50, 4625));
    assert_eq!(hook.add_experience(0, 0, 0.0, 5000), (0.0, 50, 4625));
    assert!(root.join("plugins").join(QexedXpPlugin::ID).join("config").join("xp.toml").is_file());

    // 主/备公式回切同样经核心事件即时生效。
    let mut read = PluginConfigRead {
        plugin_id: QexedXpPlugin::ID.to_string(),
        name: CONFIG_NAME.to_string(),
        content: Some(r#"{"empirical_formula":"Now"}"#.to_string()),
        error: None,
    };
    assert_eq!(events.publish_to_plugin(QexedXpPlugin::ID, &mut read), 1);
    assert_eq!(hook.total_xp_for_level(30), 1395);

    assert!(events.unsubscribe(sub));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn hook_registry_short_circuits_restores_and_respects_priority() {
    let registry = XpHookRegistry::default();
    let default: Arc<dyn XpHook> = Arc::new(DefaultXpHook::new(Arc::new(RwLock::new(
        XpConfig::default(),
    ))));
    let default_id = PluginId::new(QexedXpPlugin::ID);
    registry.register_default(default_id.clone(), default.clone());
    assert_eq!(registry.active_provider(), Some(default_id.clone()));
    assert_eq!(registry.needed_for_next_level(0), 7);
    assert_eq!(registry.state_for_total(1395), (0.0, 30, 1395));
    assert!(!registry.is_overridden());

    let third_id = PluginId::new("third.xp");
    let third: Arc<dyn XpHook> = Arc::new(FlatTenXpHook);
    registry.register(third_id.clone(), third.clone());
    assert!(registry.is_overridden());
    assert_eq!(registry.active_provider(), Some(third_id.clone()));
    assert_eq!(registry.active_formula_label(), "FlatTen");
    assert_eq!(registry.needed_for_next_level(0), 10);
    assert_eq!(registry.total_xp_for_level(30), 300);
    assert_eq!(registry.add_experience(0, 0, 0.0, 25), (0.42, 1, 25));
    assert_eq!(registry.hook_count(), 2);

    // 优先级更高的 hook 顶替低优先级 hook。
    let high_id = PluginId::new("high.xp");
    registry.register_with_priority(high_id.clone(), 10, default.clone());
    assert_eq!(registry.active_provider(), Some(high_id.clone()));
    assert_eq!(registry.needed_for_next_level(0), 7);
    assert_eq!(registry.remove_plugin(&high_id), 1);
    assert_eq!(registry.active_provider(), Some(third_id.clone()));

    // 注销第三方 hook 后默认实现自动恢复。
    assert!(registry.unregister(&third_id));
    assert!(!registry.is_overridden());
    assert_eq!(registry.active_provider(), Some(default_id.clone()));
    assert_eq!(registry.needed_for_next_level(0), 7);
    assert_eq!(registry.state_for_total(1395), (0.0, 30, 1395));

    // 连默认实现也清空后仍有无空兜底 Now。
    assert_eq!(registry.remove_plugin(&default_id), 1);
    assert_eq!(registry.active_provider(), None);
    assert_eq!(registry.needed_for_next_level(15), 37);
    assert_eq!(registry.total_xp_for_level(64), 10252);
}

struct ThirdPartyXpPlugin;

const THIRD_MANIFEST: &str = r#"
id = "third.xp"
version = "0.1.0"
api = "0.1"
runtime = "static"
entry = "third_party_xp::Plugin"

[dependencies]
"qexed.xp" = "^0.1"
"#;

impl Plugin for ThirdPartyXpPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        XpHookRegistry::install(ctx, Arc::new(FlatTenXpHook))
    }
}

#[test]
fn plugin_lifecycle_install_and_disable_restores_default() {
    let root = std::env::temp_dir().join(format!(
        "qexed_xp_hook_test_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let loader = StaticLoader::new();
    loader
        .register_builtin(qexed_plugin_example::ExamplePlugin::manifest(), || {
            Box::new(qexed_plugin_example::ExamplePlugin::new())
        })
        .unwrap();
    loader
        .register_builtin(QexedXpPlugin::manifest(), || Box::new(QexedXpPlugin::new()))
        .unwrap();
    loader
        .register_builtin(PluginManifest::parse_toml(THIRD_MANIFEST).unwrap(), || {
            Box::new(ThirdPartyXpPlugin)
        })
        .unwrap();
    let mut manager = PluginManager::new(&root);
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&root.join("plugins")).clone();
    assert!(report.is_enabled(QexedXpPlugin::ID), "{:?}", report.failures);
    assert!(report.is_enabled("third.xp"), "{:?}", report.failures);

    let registry = manager.shared().services().require::<XpHookRegistry>().unwrap();
    assert_eq!(registry.active_provider().unwrap().as_str(), "third.xp");
    assert_eq!(registry.total_xp_for_level(30), 300);
    assert_eq!(registry.add_experience(0, 0, 0.0, 20), (0.42, 1, 20));

    manager.host_mut().disable(&PluginId::new("third.xp")).unwrap();
    assert_eq!(registry.active_provider().unwrap().as_str(), QexedXpPlugin::ID);
    assert_eq!(registry.total_xp_for_level(30), 1395);
    assert_eq!(registry.add_experience(0, 0, 0.0, 7), (0.0, 1, 7));

    manager.shutdown();
    assert_eq!(registry.hook_count(), 0);
    let _ = std::fs::remove_dir_all(&root);
}
