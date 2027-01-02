//! `qexed_enchanting` 内建插件生命周期、配置事件与顶替语义测试。

use std::sync::Arc;

use qexed_kernel::{
    KernelError, Plugin, PluginConfigRead, PluginContext, PluginHost, PluginManifest,
};
use qexed_play_world::enchanting::{
    self, DefaultEnchantingProvider, EnchantingProvider, EnchantingRegistry, EnchantingSession,
    OPTION_COUNT,
};
use qexed_play_world::{ItemStack, Registry};

use qexed_enchanting::{
    CONFIG_NAME, PLUGIN_ID, QexedEnchantingPlugin, SERVICE_NAME, active_provider, enchant_item,
    options_for, register_provider_with_priority,
};

static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn test_lock() -> std::sync::MutexGuard<'static, ()> {
    TEST_LOCK.lock().unwrap_or_else(|err| err.into_inner())
}

struct CustomProvider {
    options: [Option<qexed_play_world::enchanting::EnchantOption>; OPTION_COUNT],
}

impl EnchantingProvider for CustomProvider {
    fn options_for(
        &self,
        _session: &EnchantingSession,
    ) -> qexed_play_world::enchanting::EnchantOptions {
        self.options
    }
}

struct ThirdPartyPlugin {
    priority: i32,
}

impl Plugin for ThirdPartyPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let mut options = [None; OPTION_COUNT];
        options[0] = Some(qexed_play_world::enchanting::EnchantOption {
            cost_levels: 1,
            lapis_cost: 1,
            table_level: 10,
        });
        register_provider_with_priority(ctx, self.priority, Arc::new(CustomProvider { options }))
    }
}

fn temp_root(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "qexed_enchanting_{tag}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ))
}

fn session(bookshelves: i32) -> EnchantingSession {
    let mut s = EnchantingSession::new("minecraft:overworld".into(), 8, 63, 8, 42);
    s.item = ItemStack::new(
        Registry::get()
            .item_id("minecraft:diamond_pickaxe")
            .unwrap(),
        1,
    );
    s.bookshelves = bookshelves;
    s.recompute();
    s
}

#[test]
fn manifest_declares_builtin_static_plugin_and_service() {
    let manifest = QexedEnchantingPlugin::manifest();
    assert_eq!(manifest.id, PLUGIN_ID);
    assert_eq!(manifest.runtime, qexed_kernel::PluginRuntime::Static);
    assert_eq!(manifest.version, "0.1.0");
    assert_eq!(
        manifest.entry.as_deref(),
        Some("qexed_enchanting::QexedEnchantingPlugin")
    );
    assert_eq!(manifest.provides.services, vec![SERVICE_NAME]);
    assert_eq!(QexedEnchantingPlugin::ID, "qexed.enchanting");
}

#[test]
fn plugin_service_registration_config_events_and_cleanup() {
    let _guard = test_lock();
    let root = temp_root("lifecycle");
    let mut host = PluginHost::new(&root);
    let id = host
        .add_plugin(
            QexedEnchantingPlugin::manifest(),
            Box::new(QexedEnchantingPlugin::new()),
        )
        .unwrap();
    host.enable(&id).unwrap();

    let services = host.shared().services().clone();
    let registry = services
        .get::<EnchantingRegistry>()
        .expect("ctx.provide 发布 EnchantingRegistry");
    assert_eq!(registry.active_plugin().as_deref(), Some(PLUGIN_ID));
    assert_eq!(
        enchanting::active_provider_plugin().as_deref(),
        Some(PLUGIN_ID)
    );
    assert_eq!(
        qexed_enchanting::registry_from_services(&services)
            .unwrap()
            .provider_count(),
        1
    );
    assert_eq!(
        qexed_enchanting::provider_from_services(&services).options_for(&session(10)),
        DefaultEnchantingProvider.options_for(&session(10))
    );

    // 默认配置下纯 API 与 26.4.1 内置默认逐字节等价。
    let mut s = session(10);
    assert_eq!(options_for(&s), DefaultEnchantingProvider.options_for(&s));
    assert_eq!(qexed_enchanting::option_clue(&s, 2), s.option_clue(2));
    assert_eq!(qexed_enchanting::roll_option(&s, 2), s.roll_option(2));
    let mut stack = ItemStack::new(
        Registry::get().item_id("minecraft:diamond_sword").unwrap(),
        1,
    );
    assert!(enchant_item(&mut stack, "sharpness", 5));
    assert_eq!(stack.enchantments[0].id, "sharpness");
    assert_eq!(stack.enchantments[0].level, 5);

    // 核心定向推送 PluginConfigRead 后立即生效（无需读盘）。
    let mut read = PluginConfigRead {
        plugin_id: PLUGIN_ID.into(),
        name: CONFIG_NAME.into(),
        content: Some(r#"{"table_enabled":true,"max_bookshelves":0}"#.into()),
        error: None,
    };
    assert_eq!(
        host.shared().events().publish_to_plugin(PLUGIN_ID, &mut read),
        1
    );
    assert_eq!(options_for(&s).map(|o| o.unwrap().cost_levels), [5, 15, 25]);

    let mut disable = PluginConfigRead {
        plugin_id: PLUGIN_ID.into(),
        name: CONFIG_NAME.into(),
        content: Some(r#"{"table_enabled":false}"#.into()),
        error: None,
    };
    host.shared()
        .events()
        .publish_to_plugin(PLUGIN_ID, &mut disable);
    assert_eq!(options_for(&s), [None; OPTION_COUNT]);
    s.recompute_with(active_provider().as_ref());
    assert_eq!(active_provider().roll_option(&s, 0), None);

    host.disable(&id).unwrap();
    assert!(!services.contains::<EnchantingRegistry>());
    assert_eq!(enchanting::active_provider_plugin(), None);
    assert_eq!(registry.provider_count(), 0);
    assert_eq!(options_for(&s), DefaultEnchantingProvider.options_for(&s));

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn third_party_priority_override_and_unregister_restores_builtin_default() {
    let _guard = test_lock();
    let root = temp_root("override");
    let mut host = PluginHost::new(&root);
    let builtin = host
        .add_plugin(
            QexedEnchantingPlugin::manifest(),
            Box::new(QexedEnchantingPlugin::new()),
        )
        .unwrap();
    host.enable(&builtin).unwrap();
    let services = host.shared().services().clone();
    let registry = qexed_enchanting::registry_from_services(&services).unwrap();

    let low_manifest = PluginManifest::parse_toml(
        r#"
id = "test.enchanting_low"
version = "0.1.0"
api = "0.1"
runtime = "static"
entry = "unused"
"#,
    )
    .unwrap();
    let high_manifest = PluginManifest::parse_toml(
        r#"
id = "test.enchanting_high"
version = "0.1.0"
api = "0.1"
runtime = "static"
entry = "unused"
"#,
    )
    .unwrap();
    let low = host
        .add_plugin(low_manifest, Box::new(ThirdPartyPlugin { priority: 1 }))
        .unwrap();
    let high = host
        .add_plugin(high_manifest, Box::new(ThirdPartyPlugin { priority: 10 }))
        .unwrap();
    host.enable(&low).unwrap();
    host.enable(&high).unwrap();
    assert_eq!(
        registry.active_plugin().as_deref(),
        Some("test.enchanting_high")
    );

    let s = session(0);
    assert_eq!(options_for(&s)[0].unwrap().cost_levels, 1);

    host.disable(&high).unwrap();
    assert_eq!(
        registry.active_plugin().as_deref(),
        Some("test.enchanting_low")
    );
    host.disable(&low).unwrap();
    assert_eq!(registry.active_plugin().as_deref(), Some(PLUGIN_ID));
    assert_eq!(options_for(&s), DefaultEnchantingProvider.options_for(&s));

    host.disable(&builtin).unwrap();
    assert_eq!(enchanting::active_provider_plugin(), None);
    assert_eq!(options_for(&s), DefaultEnchantingProvider.options_for(&s));

    let _ = std::fs::remove_dir_all(&root);
}
