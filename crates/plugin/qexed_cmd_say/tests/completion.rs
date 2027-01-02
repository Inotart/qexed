//! `/say` 命令名与在线玩家名提及补全测试。

use std::sync::Arc;

use qexed_cmd_api::{CommandApiPlugin, DefaultCommandState, ServerCommandContext};
use qexed_cmd_say::SayPlugin;
use qexed_kernel::{PluginHost, PluginId};
use qexed_sdk_core::CoreSdk;

#[test]
fn command_name_and_online_player_mention_completion() {
    let dir = std::env::temp_dir().join(format!(
        "qexed_cmd_say_completion_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let mut host = PluginHost::new(dir);
    let core = Arc::new(CoreSdk::new());
    let state = DefaultCommandState::default().with_online_players(["Alice", "Bob"]);
    let api = Arc::new(ServerCommandContext::default().with_state(Arc::new(state)));
    host.shared().services().provide(core.clone()).unwrap();
    host.shared().services().provide(api).unwrap();
    host.add_plugin(CommandApiPlugin::manifest(), Box::new(CommandApiPlugin::new()))
        .unwrap();
    host.enable(&PluginId::new(CommandApiPlugin::ID)).unwrap();

    let id = PluginId::new(SayPlugin::ID);
    host.add_plugin(SayPlugin::manifest(), Box::new(SayPlugin)).unwrap();
    host.enable(&id).unwrap();

    assert_eq!(core.server_command_suggestions(&[], "sa", &[]), vec!["say"]);
    assert_eq!(
        core.server_command_suggestions(&["say"], "Al", &["Alex".to_string()]),
        vec!["Alex", "Alice"]
    );
    assert_eq!(
        core.server_command_suggestions(&["say", "Alice"], "", &[]),
        Vec::<String>::new()
    );
    host.disable(&id).unwrap();
}
