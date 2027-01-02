//! `QexedCmdBlockPlugin` 生命周期、清单与核心配置事件接线测试。

use std::sync::{Arc, RwLock};

use qexed_block_behavior::{BlockBehaviorRegistry, CORE_PLUGIN_ID};
use qexed_cmd_block::{
    CONFIG_NAME, CommandBlockConfig, PLUGIN_ID, QexedCmdBlockPlugin, SharedBehaviorRegistry,
    command_block_state_ids,
};
use qexed_kernel::{PluginConfigRead, PluginHost, PluginRuntime, PluginState};

#[test]
fn manifest_matches_required_id_and_static_runtime() {
    let manifest = QexedCmdBlockPlugin::manifest();
    assert_eq!(manifest.id, PLUGIN_ID);
    assert_eq!(PLUGIN_ID, "qexed.cmd.block");
    assert_eq!(manifest.runtime, PluginRuntime::Static);
    assert_eq!(manifest.version, "0.1.0");
    assert_eq!(manifest.api, "0.1");
    assert!(!manifest.capabilities.net);
}

#[test]
fn plugin_enable_registers_all_ids_and_disable_restores_fallback() {
    let shared_registry: Arc<SharedBehaviorRegistry> =
        Arc::new(RwLock::new(BlockBehaviorRegistry::with_default()));
    let mut host = PluginHost::new(std::env::temp_dir());
    host.shared()
        .services()
        .provide(Arc::clone(&shared_registry))
        .expect("provide shared registry");

    let id = host
        .add_plugin(QexedCmdBlockPlugin::manifest(), Box::new(QexedCmdBlockPlugin::new()))
        .expect("add plugin");
    host.enable(&id).expect("enable plugin");
    assert_eq!(host.plugin_state(&id), Some(PluginState::Enabled));

    let ids = command_block_state_ids();
    {
        let registry = shared_registry.read().unwrap();
        assert_eq!(registry.registered_owner(ids[0]), Some(PLUGIN_ID));
        assert_eq!(registry.registered_owner(*ids.last().unwrap()), Some(PLUGIN_ID));
        assert!(ids.iter().all(|&state_id| registry.registered_owner(state_id) == Some(PLUGIN_ID)));
        assert_eq!(registry.registered_ids(), ids);
    }

    host.disable(&id).expect("disable plugin");
    assert_eq!(host.plugin_state(&id), Some(PluginState::Disabled));
    {
        let registry = shared_registry.read().unwrap();
        assert_eq!(registry.registered_owner(ids[0]), None);
        assert!(registry.registered_ids().is_empty());
    }
    assert_eq!(
        shared_registry.write().unwrap().unregister_plugin(CORE_PLUGIN_ID),
        Vec::<u32>::new()
    );

    host.enable(&id).expect("re-enable plugin");
    assert_eq!(shared_registry.read().unwrap().registered_owner(ids[0]), Some(PLUGIN_ID));
    host.unload(&id).expect("unload plugin");
    assert_eq!(shared_registry.read().unwrap().registered_owner(ids[0]), None);
}

#[test]
fn plugin_config_read_hot_reloads_behavior_without_reregistration() {
    let shared_registry: Arc<SharedBehaviorRegistry> =
        Arc::new(RwLock::new(BlockBehaviorRegistry::with_default()));
    let mut host = PluginHost::new(std::env::temp_dir());
    host.shared()
        .services()
        .provide(Arc::clone(&shared_registry))
        .expect("provide shared registry");

    let plugin = QexedCmdBlockPlugin::with_config(CommandBlockConfig::default());
    let config_handle = plugin.config_handle();
    let id = host
        .add_plugin(QexedCmdBlockPlugin::manifest(), Box::new(plugin))
        .expect("add plugin");
    host.enable(&id).expect("enable plugin");

    let mut event = PluginConfigRead {
        plugin_id: PLUGIN_ID.to_owned(),
        name: CONFIG_NAME.to_owned(),
        content: Some(r#"{"enable_command_blocks":false,"max_commands_per_tick":8}"#.to_owned()),
        error: None,
    };
    host.shared().events().publish_to_plugin(PLUGIN_ID, &mut event);
    let current = qexed_cmd_block::current_config(&config_handle);
    assert!(!current.enable_command_blocks);
    assert_eq!(current.max_commands_per_tick, 8);

    // 热更新不重注册，归属仍为 qexed.cmd.block。
    assert_eq!(
        shared_registry.read().unwrap().registered_owner(command_block_state_ids()[0]),
        Some(PLUGIN_ID)
    );
}
