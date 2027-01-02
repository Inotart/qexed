//! `/plugins` 命令名与空参数补全测试。

use std::sync::Arc;

use qexed_cmd_api::{CommandApiPlugin, ServerCommandContext};
use qexed_cmd_plugins::PluginsPlugin;
use qexed_kernel::{PluginHost, PluginId};
use qexed_sdk_core::CoreSdk;

#[test]
fn command_name_completion_and_no_arg_candidates() {
    let dir = std::env::temp_dir().join(format!(
        "qexed_cmd_plugins_completion_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let mut host = PluginHost::new(dir);
    let core = Arc::new(CoreSdk::new());
    host.shared().services().provide(core.clone()).unwrap();
    host.shared()
        .services()
        .provide(Arc::new(ServerCommandContext::default()))
        .unwrap();
    host.add_plugin(CommandApiPlugin::manifest(), Box::new(CommandApiPlugin::new()))
        .unwrap();
    host.enable(&PluginId::new(CommandApiPlugin::ID)).unwrap();

    let id = PluginId::new(PluginsPlugin::ID);
    host.add_plugin(PluginsPlugin::manifest(), Box::new(PluginsPlugin)).unwrap();
    host.enable(&id).unwrap();

    assert_eq!(core.server_command_suggestions(&[], "pl", &[]), vec!["plugins"]);
    assert_eq!(
        core.server_command_suggestions(&["plugins"], "", &["Steve".to_string()]),
        Vec::<String>::new()
    );
    host.disable(&id).unwrap();
}
