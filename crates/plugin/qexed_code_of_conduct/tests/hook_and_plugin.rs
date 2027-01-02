//! Hook 顶替/恢复、核心配置事件消费、语言接线与插件生命周期。

use std::sync::Arc;

use qexed_code_of_conduct::{
    CodeOfConductConfigurationHooks, CodeOfConductHook, CodeOfConductRequest, CodeOfConductRuntime, ConductAction, ConductCoreConfig,
    FnCodeOfConductHook, HookOutcome, MemoryCodeOfConductProvider, PlayerResponse,
    QexedCodeOfConductPlugin, CONFIG_NAME,
};
use qexed_configuration::ConfigurationHooks;
use qexed_kernel::{PluginConfigRead, PluginId};
use qexed_plugin::{PluginManager, StaticLoader};
use uuid::Uuid;

fn test_root(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "qexed_coc_test_{tag}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ))
}

fn enabled_runtime() -> CodeOfConductRuntime {
    let provider = Arc::new(MemoryCodeOfConductProvider::from_entries([
        ("en_us", "English rules"),
        ("zh_cn", "中文准则"),
    ]));
    let runtime = CodeOfConductRuntime::with_memory_store(provider);
    runtime.apply_core_config(ConductCoreConfig {
        enable_code_of_conduct: true,
        ..ConductCoreConfig::default()
    });
    runtime
}

#[test]
fn third_party_hook_short_circuits_and_unregister_restores_default() {
    let runtime = enabled_runtime();
    let player = Uuid::from_u128(10);
    let default_text = runtime
        .start_configuration(player)
        .packet()
        .expect("default content")
        .code_of_conduct
        .clone();
    assert_eq!(default_text, "English rules");
    assert_eq!(
        runtime.handle_response(player, PlayerResponse::Acknowledge),
        ConductAction::AllowPlay
    );

    let hooks = runtime.hooks();
    let third = PluginId::new("third.coc");
    let lease = hooks.register(
        third.clone(),
        10,
        Arc::new(FnCodeOfConductHook(|req: &CodeOfConductRequest<'_>| {
            Some(HookOutcome::Show(format!("custom:{}", req.locale)))
        })),
    );
    assert_eq!(hooks.active_override(), Some(third.clone()));

    let p2 = Uuid::from_u128(11);
    assert_eq!(
        runtime.start_configuration(p2).packet().unwrap().code_of_conduct,
        "custom:en_us"
    );
    assert_eq!(
        runtime.handle_response(p2, PlayerResponse::Acknowledge),
        ConductAction::AllowPlay
    );

    // 更高优先级覆盖，再卸载回到低优先级，最终租约释放恢复默认。
    let high = PluginId::new("high.coc");
    let high_lease = hooks.register(
        high.clone(),
        100,
        Arc::new(FnCodeOfConductHook(|_req: &CodeOfConductRequest<'_>| {
            Some(HookOutcome::Allow)
        })),
    );
    assert_eq!(hooks.active_override(), Some(high));
    let p3 = Uuid::from_u128(12);
    assert_eq!(runtime.start_configuration(p3), ConductAction::AllowPlay);
    assert!(high_lease.release());
    assert_eq!(hooks.active_override(), Some(third));
    drop(lease);
    assert_eq!(hooks.override_count(), 0);
    assert_eq!(hooks.active_override(), None);

    let p4 = Uuid::from_u128(13);
    assert_eq!(
        runtime.start_configuration(p4).packet().unwrap().code_of_conduct,
        "English rules"
    );
}

#[test]
fn hook_can_replace_response_decision() {
    struct DenyAck;
    impl CodeOfConductHook for DenyAck {
        fn on_response(&self, _player: Uuid, _response: PlayerResponse) -> Option<HookOutcome> {
            Some(HookOutcome::Deny)
        }
    }
    let runtime = enabled_runtime();
    let _lease = runtime.hooks().register("strict.coc", 0, Arc::new(DenyAck));
    let player = Uuid::from_u128(14);
    assert!(matches!(runtime.start_configuration(player), ConductAction::Show(_)));
    assert_eq!(
        runtime.handle_response(player, PlayerResponse::Acknowledge),
        ConductAction::Deny
    );
    assert!(!runtime.can_enter_play(player));
}

#[test]
fn core_plugin_config_read_json_controls_enable_and_content() {
    let root = test_root("config");
    let loader = StaticLoader::new();
    loader
        .register_builtin(qexed_plugin_example::ExamplePlugin::manifest(), || {
            Box::new(qexed_plugin_example::ExamplePlugin::new())
        })
        .unwrap();
    loader
        .register_builtin(QexedCodeOfConductPlugin::manifest(), || {
            Box::new(QexedCodeOfConductPlugin::new())
        })
        .unwrap();
    let mut manager = PluginManager::new(&root);
    manager.add_loader(Box::new(loader));
    assert!(manager.load_all(&root.join("plugins")).is_enabled(QexedCodeOfConductPlugin::ID));
    let shared = manager.shared();
    let events = shared.events();
    let runtime = shared
        .services()
        .require::<CodeOfConductRuntime>()
        .expect("runtime service");

    let mut read = PluginConfigRead {
        plugin_id: QexedCodeOfConductPlugin::ID.into(),
        name: CONFIG_NAME.into(),
        content: Some(
            r#"{"enable-code-of-conduct": true, "texts": {"en_us": "Be kind", "zh_cn": "友善待人"}}"#
                .into(),
        ),
        error: None,
    };
    assert_eq!(events.publish_to_plugin(QexedCodeOfConductPlugin::ID, &mut read), 1);
    assert!(runtime.is_enabled());
    let player = Uuid::from_u128(20);
    runtime.set_player_locale(player, "zh_cn");
    assert_eq!(runtime.client_locale(player), "zh_cn");
    assert_eq!(
        runtime.start_configuration(player).packet().unwrap().code_of_conduct,
        "友善待人"
    );

    // 非法 JSON 保持上一次有效配置。
    read.content = Some("{not json".into());
    events.publish_to_plugin(QexedCodeOfConductPlugin::ID, &mut read);
    assert!(runtime.is_enabled());

    // 关闭开关后不再拦截连接。
    read.content = Some(r#"{"enable-code-of-conduct": false}"#.into());
    events.publish_to_plugin(QexedCodeOfConductPlugin::ID, &mut read);
    assert!(!runtime.is_enabled());
    let other = Uuid::from_u128(21);
    assert_eq!(runtime.start_configuration(other), ConductAction::AllowPlay);
    assert!(runtime.can_enter_play(other));
    manager.shutdown();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn configuration_hooks_on_client_information_and_core_locale_registry_feed_locale() {
    let runtime = enabled_runtime();
    let hooks = CodeOfConductConfigurationHooks::new(Arc::new(runtime.clone()));
    hooks.on_client_information("zh_cn");
    let player = Uuid::from_u128(30);
    assert_eq!(runtime.client_locale(player), "zh_cn");
    assert_eq!(
        runtime.start_configuration(player).packet().unwrap().code_of_conduct,
        "中文准则"
    );
    runtime.end_connection(player);

    // 核心 client_locales() 按玩家 UUID 记录的语言优先。
    let key = qexed_configuration::ClientLocaleKey::uuid(Uuid::from_u128(31));
    qexed_configuration::client_locales().record(key.clone(), "zh_cn");
    assert_eq!(runtime.client_locale(Uuid::from_u128(31)), "zh_cn");
    qexed_configuration::client_locales().remove(&key);
}

#[test]
fn plugin_manager_lifecycle_registers_config_event_and_cleans_up() {
    let root = test_root("lifecycle");
    let loader = StaticLoader::new();
    loader
        .register_builtin(qexed_plugin_example::ExamplePlugin::manifest(), || {
            Box::new(qexed_plugin_example::ExamplePlugin::new())
        })
        .expect("example manifest");
    loader
        .register_builtin(QexedCodeOfConductPlugin::manifest(), || {
            Box::new(QexedCodeOfConductPlugin::new())
        })
        .expect("coc manifest");
    let mut manager = PluginManager::new(&root);
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&root.join("plugins")).clone();
    assert!(report.is_enabled(QexedCodeOfConductPlugin::ID), "{:?}", report.failures);
    assert!(!report.has_errors(), "{:?}", report.failures);

    let runtime = manager
        .shared()
        .services()
        .require::<CodeOfConductRuntime>()
        .expect("runtime service");
    assert!(!runtime.is_enabled());

    let mut read = PluginConfigRead {
        plugin_id: QexedCodeOfConductPlugin::ID.into(),
        name: CONFIG_NAME.into(),
        content: Some(r#"{"enable-code-of-conduct": true, "texts": {"en_us": "Managed rules"}}"#.into()),
        error: None,
    };
    assert_eq!(
        manager.shared().events().publish_to_plugin(QexedCodeOfConductPlugin::ID, &mut read),
        1
    );
    let player = Uuid::from_u128(40);
    assert_eq!(
        runtime.start_configuration(player).packet().unwrap().code_of_conduct,
        "Managed rules"
    );

    let sub_before = qexed_configuration::client_locales().subscriber_count();
    manager.shutdown();
    assert_eq!(
        qexed_configuration::client_locales().subscriber_count(),
        sub_before.saturating_sub(1)
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn hook_registry_receives_configuration_hook_and_removes_on_shutdown() {
    let root = test_root("hook_registry");
    let loader = StaticLoader::new();
    loader
        .register_builtin(qexed_plugin_example::ExamplePlugin::manifest(), || {
            Box::new(qexed_plugin_example::ExamplePlugin::new())
        })
        .unwrap();
    let plugin_manifest = QexedCodeOfConductPlugin::manifest();
    let expected_plugin_id = plugin_manifest.id.clone();
    loader
        .register_builtin(plugin_manifest, || Box::new(QexedCodeOfConductPlugin::new()))
        .unwrap();
    let mut manager = PluginManager::new(&root);
    manager.add_loader(Box::new(loader));
    assert!(manager.load_all(&root.join("plugins")).is_enabled(QexedCodeOfConductPlugin::ID));
    assert!(manager.hooks().remove_plugin(&PluginId::new(expected_plugin_id)) > 0);
    manager.shutdown();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn plugin_manifest_capabilities_are_static_and_no_net() {
    let manifest = QexedCodeOfConductPlugin::manifest();
    assert_eq!(manifest.id, "qexed.code_of_conduct");
    assert_eq!(manifest.runtime, qexed_kernel::PluginRuntime::Static);
    assert!(!manifest.capabilities.net);
}
