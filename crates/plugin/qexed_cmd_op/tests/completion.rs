//! `/op` / `/deop` 参数级 Tab 补全测试（在线玩家名）。

use std::sync::Arc;

use qexed_cmd_api::{CommandApiPlugin, DefaultCommandState, ServerCommandContext};
use qexed_cmd_op::OpPlugin;
use qexed_kernel::{PluginHost, PluginId};
use qexed_sdk_core::CoreSdk;

fn host_with_online_players(players: &[&str]) -> (PluginHost, Arc<CoreSdk>) {
    let dir = std::env::temp_dir().join(format!(
        "qexed_cmd_op_completion_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let mut host = PluginHost::new(dir);
    let core = Arc::new(CoreSdk::new());
    let state = DefaultCommandState::default().with_online_players(players.iter().copied());
    let api = Arc::new(ServerCommandContext::default().with_state(Arc::new(state)));
    host.shared().services().provide(core.clone()).unwrap();
    host.shared().services().provide(api).unwrap();
    host.add_plugin(CommandApiPlugin::manifest(), Box::new(CommandApiPlugin::new()))
        .unwrap();
    host.enable(&PluginId::new(CommandApiPlugin::ID)).unwrap();
    (host, core)
}

#[test]
fn command_name_and_online_player_arg_completion() {
    let (mut host, core) = host_with_online_players(&["Alice", "Alex", "Bob"]);
    let id = PluginId::new(OpPlugin::ID);
    host.add_plugin(OpPlugin::manifest(), Box::new(OpPlugin)).unwrap();
    host.enable(&id).unwrap();

    assert_eq!(core.server_command_suggestions(&[], "o", &[]), vec!["op"]);
    assert_eq!(core.server_command_suggestions(&[], "de", &[]), vec!["deop"]);
    // `/op Al<TAB>` 命中真实在线玩家名（大小写不敏感前缀过滤、去重排序）。
    assert_eq!(
        core.server_command_suggestions(&["op"], "Al", &[]),
        vec!["Alex", "Alice"]
    );
    assert_eq!(
        core.server_command_suggestions(&["deop"], "Al", &["Steve".to_string()]),
        vec!["Alex", "Alice"]
    );
    assert_eq!(
        core.server_command_suggestions(&["deop"], "", &["Steve".to_string()]),
        vec!["Alex", "Alice", "Bob", "Steve"]
    );
    assert_eq!(core.server_command_suggestions(&["op"], "Gh", &[]), Vec::<String>::new());
    assert_eq!(
        core.server_command_suggestions(&["op", "Alice"], "", &[]),
        Vec::<String>::new()
    );
    host.disable(&id).unwrap();
    assert_eq!(core.server_command_suggestions(&[], "o", &[]), Vec::<String>::new());
}
