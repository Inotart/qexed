//! 默认全原版可用性、插件自定义/覆盖/回滚、优先级顶替/恢复与插件生命周期测试。

use std::sync::Arc;

use qexed_advancement::{
    Advancement, AdvancementConfig, AdvancementEngine, AdvancementProvider, AdvancementRegistry,
    Criterion, GameEvent, QexedAdvancementPlugin, Rewards, VanillaAdvancementProvider,
    publish_config_save, subscribe_config_read,
};
use qexed_kernel::{
    PluginConfigRead, PluginId, PluginRuntime,
};
use qexed_plugin::{PluginManager, StaticLoader};

fn custom_adv(id: &str, trigger: &str) -> Advancement {
    Advancement {
        id: id.to_string(),
        parent: None,
        children: vec![],
        display: None,
        criteria: [("c".to_string(), Criterion { trigger: trigger.to_string(), conditions: None })]
            .into_iter()
            .collect(),
        requirements: vec![vec!["c".to_string()]],
        rewards: Rewards::default(),
        groups: vec![],
        sends_telemetry_event: false,
    }
}

struct FixedProvider(Vec<Advancement>);

impl AdvancementProvider for FixedProvider {
    fn id(&self) -> &str {
        "test.provider"
    }

    fn advancements(&self) -> Vec<Advancement> {
        self.0.clone()
    }
}

fn vanilla_registry() -> AdvancementRegistry {
    let registry = AdvancementRegistry::default();
    registry.register_default(QexedAdvancementPlugin::ID, Arc::new(VanillaAdvancementProvider));
    registry
}

#[test]
fn default_vanilla_table_available_without_custom_definitions() {
    let registry = vanilla_registry();
    assert_eq!(registry.len(), qexed_advancement::VANILLA_ADVANCEMENT_COUNT);
    assert!(!registry.is_overridden());
    assert_eq!(registry.active_provider(), Some(PluginId::new(QexedAdvancementPlugin::ID)));
    let advs = registry.effective_advancements();
    assert!(advs.contains_key("minecraft:story/root"));
    assert!(advs.contains_key("minecraft:recipes/decorations/crafting_table"));
    assert_eq!(advs["minecraft:story/root"].children, vec!["minecraft:story/mine_stone"]);
    let engine = AdvancementEngine::new(registry);
    assert_eq!(engine.full_update("p").added.len(), qexed_advancement::VANILLA_ADVANCEMENT_COUNT);
}

#[test]
fn plugin_custom_override_and_removal_rollback() {
    let registry = vanilla_registry();
    let custom = custom_adv("qexed:custom/first", "minecraft:tick");
    registry.register_advancement("qexed.custom", custom.clone());
    let mut override_root = registry.effective_advancements()["minecraft:story/root"].clone();
    override_root.id = "minecraft:story/root".into();
    override_root.criteria.clear();
    override_root.criteria.insert("custom".into(), Criterion {
        trigger: "minecraft:tick".into(),
        conditions: None,
    });
    override_root.requirements = vec![vec!["custom".into()]];
    registry.register_override("qexed.custom", override_root.clone());

    assert_eq!(registry.len(), qexed_advancement::VANILLA_ADVANCEMENT_COUNT + 1);
    let advs = registry.effective_advancements();
    assert_eq!(advs["qexed:custom/first"], custom);
    assert_eq!(advs["minecraft:story/root"], override_root);

    let engine = AdvancementEngine::new(registry.clone());
    let out = engine.handle_event("p", &GameEvent::Tick, 1);
    assert!(engine.is_unlocked("p", "qexed:custom/first"));
    assert!(engine.is_unlocked("p", "minecraft:story/root"), "overridden criterion used");
    assert!(out.unlocked.contains(&"minecraft:story/root".to_string()));

    assert_eq!(registry.remove_plugin(&PluginId::new("qexed.custom")), 1);
    let restored = registry.effective_advancements();
    assert_eq!(restored.len(), qexed_advancement::VANILLA_ADVANCEMENT_COUNT);
    assert_eq!(restored["minecraft:story/root"].criteria["crafting_table"].trigger, "minecraft:inventory_changed");
    assert!(!restored.contains_key("qexed:custom/first"));
}

#[test]
fn json_layer_below_plugin_layer_above_vanilla_static() {
    let registry = vanilla_registry();
    let json_adv = custom_adv("minecraft:story/root", "minecraft:tick");
    let mut plugin_adv = custom_adv("minecraft:story/root", "minecraft:consume_item");
    plugin_adv.id = "qexed:custom/second".into();
    registry.register_json_layer("qexed.json", vec![json_adv.clone()]);
    assert_eq!(registry.effective_advancements()["minecraft:story/root"].criteria["c"].trigger, "minecraft:tick");
    registry.register_advancement("qexed.plugin", custom_adv("minecraft:story/root", "minecraft:enchanted_item"));
    assert_eq!(
        registry.effective_advancements()["minecraft:story/root"].criteria["c"].trigger,
        "minecraft:enchanted_item"
    );
    assert_eq!(registry.remove_plugin(&PluginId::new("qexed.plugin")), 1);
    assert_eq!(registry.remove_plugin(&PluginId::new("qexed.json")), 1);
    assert_eq!(
        registry.effective_advancements()["minecraft:story/root"].criteria["crafting_table"].trigger,
        "minecraft:inventory_changed"
    );
    let _ = plugin_adv;
}

#[test]
fn priority_provider_replacement_and_fallback_restore() {
    let registry = vanilla_registry();
    let low = Arc::new(FixedProvider(vec![custom_adv("qexed:low/a", "minecraft:tick")]));
    let high = Arc::new(FixedProvider(vec![custom_adv("qexed:high/a", "minecraft:tick")]));
    registry.register_provider_with_priority("qexed.low", 0, low);
    assert_eq!(registry.len(), 1);
    assert!(registry.effective_advancements().contains_key("qexed:low/a"));
    assert!(registry.is_overridden());

    registry.register_provider_with_priority("qexed.high", 10, high);
    assert_eq!(registry.len(), 1);
    assert!(registry.effective_advancements().contains_key("qexed:high/a"));
    assert_eq!(registry.active_provider(), Some(PluginId::new("qexed.high")));

    assert_eq!(registry.remove_plugin(&PluginId::new("qexed.high")), 1);
    assert!(registry.effective_advancements().contains_key("qexed:low/a"));
    assert_eq!(registry.active_provider(), Some(PluginId::new("qexed.low")));

    assert_eq!(registry.remove_plugin(&PluginId::new("qexed.low")), 1);
    assert!(!registry.is_overridden());
    assert_eq!(registry.len(), qexed_advancement::VANILLA_ADVANCEMENT_COUNT);
    assert_eq!(registry.active_provider(), Some(PluginId::new(QexedAdvancementPlugin::ID)));
}

#[test]
fn plugin_lifecycle_config_events_and_cleanup() {
    let root = std::env::temp_dir().join(format!(
        "qexed_advancement_test_{}_{}",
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
        .expect("valid example manifest");
    loader
        .register_builtin(QexedAdvancementPlugin::manifest(), || {
            Box::new(QexedAdvancementPlugin::new())
        })
        .expect("valid builtin manifest");
    let mut manager = PluginManager::new(&root);
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&root.join("plugins")).clone();
    assert!(report.is_enabled(QexedAdvancementPlugin::ID), "{:?}", report.failures);
    assert!(!report.has_errors(), "{:?}", report.failures);

    let manifest = QexedAdvancementPlugin::manifest();
    assert_eq!(manifest.id, "qexed.advancement");
    assert_eq!(manifest.runtime, PluginRuntime::Static);

    let registry = manager
        .shared()
        .services()
        .require::<AdvancementRegistry>()
        .expect("registry provided");
    assert_eq!(registry.len(), qexed_advancement::VANILLA_ADVANCEMENT_COUNT);
    let engine = manager
        .shared()
        .services()
        .require::<AdvancementEngine>()
        .expect("engine provided");
    assert_eq!(engine.full_update("p").added.len(), qexed_advancement::VANILLA_ADVANCEMENT_COUNT);

    // 核心配置热更新 + 保存事件。
    let shared = manager.shared();
    let events = shared.events();
    let config = Arc::new(std::sync::RwLock::new(AdvancementConfig::default()));
    let sub = subscribe_config_read(events, QexedAdvancementPlugin::ID, config.clone());
    let mut read = PluginConfigRead {
        plugin_id: QexedAdvancementPlugin::ID.to_string(),
        name: qexed_advancement::CONFIG_NAME.to_string(),
        content: Some(r#"{"vanilla_enabled":false,"send_full_update_on_join":false}"#.into()),
        error: None,
    };
    events.publish_to_plugin(QexedAdvancementPlugin::ID, &mut read);
    assert!(!config.read().unwrap().vanilla_enabled);
    assert!(!config.read().unwrap().send_full_update_on_join);
    let snapshot = config.read().unwrap().clone();
    publish_config_save(events, QexedAdvancementPlugin::ID, &snapshot);
    events.unsubscribe(sub);

    manager.shutdown();
    assert_eq!(registry.active_provider(), None);
    assert!(registry.is_empty());
    let _ = std::fs::remove_dir_all(&root);
}
