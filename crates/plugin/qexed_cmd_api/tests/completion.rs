//! `qexed_cmd_api` 的 help 源数据与在线玩家补全候选测试。

use std::sync::Arc;

use qexed_cmd_api::{
    BUILTIN_COMMANDS, CommandApiPlugin, DefaultCommandState, ServerCommandContext,
    command_catalog, online_player_candidates,
};
use qexed_kernel::{PluginHost, PluginId};
use qexed_sdk_core::{CoreSdk, ServerCommand};

#[test]
fn builtin_catalog_is_deduplicated_and_wiki_aligned() {
    let core = CoreSdk::new();
    let plugin = PluginId::new("test.plugin");
    // 与内建同名的插件命令不得在 help 中产生重复条目。
    core.register_server_command(
        &plugin,
        ServerCommand::new("OP", "duplicate op", |_| "ok".into()).with_usage("/op <player>"),
    )
    .unwrap();
    core.register_server_command(
        &plugin,
        ServerCommand::new("wiki", "lookup wiki", |_| "ok".into()).with_usage("/wiki <term>"),
    )
    .unwrap();

    let catalog = command_catalog(&core.server_commands());
    assert_eq!(catalog.len(), BUILTIN_COMMANDS.len() + 1);
    assert_eq!(catalog.iter().filter(|c| c.name == "op").count(), 1);
    assert_eq!(catalog.iter().find(|c| c.name == "op").unwrap().usage, "/op <targets>");
    assert_eq!(catalog.iter().find(|c| c.name == "deop").unwrap().usage, "/deop <targets>");
    assert_eq!(catalog.iter().find(|c| c.name == "wiki").unwrap().usage, "/wiki <term>");

    let api = ServerCommandContext::default();
    let help = api.help_text_from_core(&core);
    assert_eq!(help.lines().count(), catalog.len());
    assert!(help.lines().all(|line| line.starts_with("System chat: /")), "{help}");
    assert_eq!(
        api.help_for("op", &core.server_commands()).as_deref(),
        Some("System chat: /op <targets> — Grant operator status to a player")
    );
}

#[test]
fn online_player_candidates_merge_context_and_passed_players() {
    let state = DefaultCommandState::default().with_online_players(["Alice", "Bob"]);
    let api = ServerCommandContext::default().with_state(Arc::new(state));
    assert_eq!(
        online_player_candidates(&api, &["Alice".into(), "Alex".into()]),
        vec!["Alice", "Bob", "Alex"]
    );
    let mut host = PluginHost::new(std::env::temp_dir().join(format!(
        "qexed_cmd_api_completion_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    )));
    host.add_plugin(CommandApiPlugin::manifest(), Box::new(CommandApiPlugin::new()))
        .unwrap();
    host.enable(&PluginId::new(CommandApiPlugin::ID)).unwrap();
    assert!(host.shared().services().get::<ServerCommandContext>().is_some());
}
