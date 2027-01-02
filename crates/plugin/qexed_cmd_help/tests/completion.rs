//! `/help` 参数级 Tab 补全与原版 `System chat: /...` 帮助输出测试。

use std::sync::Arc;

use qexed_cmd_api::{CommandApiPlugin, ServerCommandContext};
use qexed_cmd_help::HelpPlugin;
use qexed_kernel::{PluginHost, PluginId};
use qexed_sdk_core::{CoreSdk, ServerCommand};

fn host_with_help() -> (PluginHost, Arc<CoreSdk>) {
    let dir = std::env::temp_dir().join(format!(
        "qexed_cmd_help_completion_{}_{}",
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
    (host, core)
}

#[test]
fn help_arg_completion_lists_builtin_and_plugin_command_names() {
    let (mut host, core) = host_with_help();
    let id = PluginId::new(HelpPlugin::ID);
    host.add_plugin(HelpPlugin::manifest(), Box::new(HelpPlugin)).unwrap();
    host.enable(&id).unwrap();
    core.register_server_command(
        &PluginId::new("test.wiki"),
        ServerCommand::new("wiki", "lookup wiki", |_| "ok".into()).with_usage("/wiki <term>"),
    )
    .unwrap();

    // 命令名 Tab 命中 `/help`。
    assert_eq!(core.server_command_suggestions(&[], "he", &[]), vec!["help"]);
    // `/help <TAB>` 补全内建命令与插件命令名。
    assert_eq!(
        core.server_command_suggestions(&["help"], "op", &[]),
        vec!["op"]
    );
    assert_eq!(
        core.server_command_suggestions(&["help"], "w", &[]),
        vec!["wiki"]
    );
    assert!(core
        .server_command_suggestions(&["help"], "", &[])
        .contains(&"deop".to_string()));
    assert_eq!(
        core.server_command_suggestions(&["help", "wiki"], "", &[]),
        Vec::<String>::new()
    );
    host.disable(&id).unwrap();
}

#[test]
fn help_output_uses_system_chat_lines_without_duplicates() {
    let (_host, core) = host_with_help();
    let api = Arc::new(ServerCommandContext::default());
    let cmd = HelpPlugin::command(&core, api);
    let text = (cmd.handler)(&[]);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 10, "内建 10 条命令无重复：{text}");
    assert!(lines.iter().all(|line| line.starts_with("System chat: /")), "{text}");
    assert!(!text.contains("[console]"), "{text}");
    assert!(!text.contains("Available commands:"), "{text}");
    assert!(lines.contains(&"System chat: /op <targets>"), "{text}");
    assert!(lines.contains(&"System chat: /deop <targets>"), "{text}");
    assert!(lines.contains(&"System chat: /help [command]"), "{text}");
    assert_eq!(
        (cmd.handler)(&["op"]),
        "System chat: /op <targets> — Grant operator status to a player"
    );
}
