//! `qexed_cmd_help`：内建 `/help` 服务端命令插件（MIT）。
//!
//! 通过 `qexed.cmd.api` 的 [`ServerCommandContext`] 生成完整帮助（内建命令 +
//! `CoreSdk::server_commands()` 插件命令，含 usage/description）。

use std::sync::Arc;

use qexed_cmd_api::{ServerCommandContext, current_command_client, interpolate};
use qexed_kernel::{KernelError, Plugin, PluginContext, PluginManifest};
use qexed_language::LanguageService;
use qexed_sdk_core::{CoreSdk, ServerCommand};

/// 插件 id（与 `plugin.toml` 一致）。
pub const PLUGIN_ID: &str = "qexed.cmd.help";
/// 命令名。
pub const COMMAND_NAME: &str = "help";

/// 内建 `/help` 命令插件。
#[derive(Default)]
pub struct HelpPlugin;

impl HelpPlugin {
    /// 插件 id。
    pub const ID: &'static str = PLUGIN_ID;

    /// 内嵌清单（来自本 crate 的 `plugin.toml`）。
    pub fn manifest() -> PluginManifest {
        PluginManifest::parse_toml(include_str!("../plugin.toml"))
            .expect("embedded qexed_cmd_help manifest is valid")
    }

    /// 构造 `/help` 命令；`core` 用于读取插件命令列表，`api` 用于生成帮助文本。
    pub fn command(core: &CoreSdk, api: Arc<ServerCommandContext>) -> ServerCommand {
        let core = core.clone();
        let candidates_core = core.clone();
        ServerCommand::new(COMMAND_NAME, "Show command help", move |args| {
            let client = current_command_client().unwrap_or_default();
            match args {
                [] => match api.help_title_for_client(&client) {
                    Some(title) => format!("{title}\n{}", api.help_text_from_core(&core)),
                    None => api.help_text_from_core(&core),
                },
                [name] => api
                    .help_for(name, &core.server_commands())
                    .unwrap_or_else(|| api.unknown_command_for_client(name, &client)),
                _ => interpolate(
                    &api.text_for_client("command.usage", &client, "Usage: /help [command]"),
                    &[("usage", "/help [command]")],
                ),
            }
        })
        .with_usage("/help [command]")
        .with_arg_candidates(move |completed, _token, _players| {
            // `/help <Tab>`：补全内建命令与插件命令名。
            if completed.len() != 1 {
                return Vec::new();
            }
            qexed_cmd_api::command_catalog(&candidates_core.server_commands())
                .into_iter()
                .map(|cmd| cmd.name)
                .collect()
        })
    }
}

impl Plugin for HelpPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let core: Arc<CoreSdk> = ctx.require::<CoreSdk>()?;
        let api: Arc<ServerCommandContext> = ctx.require::<ServerCommandContext>()?;
        // 可选语言服务：缺失或晚于本插件启用均安全回退原版英文帮助文案。
        let _ = ctx.require::<dyn LanguageService>().ok();
        api.attach_language_services(ctx.services().clone());
        let id = ctx.id().clone();
        core.register_server_command(&id, Self::command(&core, api))
            .map_err(|err| KernelError::Plugin(err.to_string()))?;
        let cleanup = core.clone();
        ctx.on_cleanup(move || {
            cleanup.unregister_server_command(&id, COMMAND_NAME);
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use qexed_kernel::{PluginHost, PluginId, PluginRuntime};
    use qexed_cmd_api::CommandApiPlugin;
    use qexed_sdk_core::ServerCommand;

    use super::*;

    fn host_with_context(context: Arc<ServerCommandContext>) -> (PluginHost, Arc<CoreSdk>) {
        let mut host = PluginHost::new(
            std::env::temp_dir().join(format!("qexed_cmd_help_test_{}", std::process::id())),
        );
        let core = Arc::new(CoreSdk::new());
        host.shared().services().provide(core.clone()).unwrap();
        host.shared().services().provide(context).unwrap();
        host.add_plugin(CommandApiPlugin::manifest(), Box::new(CommandApiPlugin::new()))
            .unwrap();
        host.enable(&PluginId::new(CommandApiPlugin::ID)).unwrap();
        (host, core)
    }

    #[test]
    fn manifest_matches_expected_id_and_dependency() {
        let manifest = HelpPlugin::manifest();
        assert_eq!(manifest.id, "qexed.cmd.help");
        assert_eq!(manifest.version, "0.1.0");
        assert_eq!(manifest.runtime, PluginRuntime::Static);
        assert_eq!(manifest.dependencies.get("qexed.cmd.api").map(String::as_str), Some("^0.1"));
    }

    #[test]
    fn handler_lists_and_looks_up_commands_and_rejects_errors() {
        let core = CoreSdk::new();
        core.register_server_command(
            &PluginId::new("test.wiki"),
            ServerCommand::new("wiki", "lookup wiki", |_| "ok".into()).with_usage("/wiki <term>"),
        )
        .unwrap();
        let api = Arc::new(ServerCommandContext::default());
        let cmd = HelpPlugin::command(&core, api);
        let full = (cmd.handler)(&[]);
        assert!(full.contains("System chat: /wiki <term>"), "{full}");
        assert!(full.contains("System chat: /op <targets>"), "{full}");
        assert_eq!(
            (cmd.handler)(&["WIKI"]),
            "System chat: /wiki <term> — lookup wiki"
        );
        assert!((cmd.handler)(&["nope"]).starts_with("Unknown command `nope`."));
        assert_eq!((cmd.handler)(&["a", "b"]), "Usage: /help [command]");
    }

    #[test]
    fn registers_and_cleans_up_help_command() {
        let (mut host, core) = host_with_context(Arc::new(ServerCommandContext::default()));
        let id = PluginId::new(HelpPlugin::ID);
        host.add_plugin(HelpPlugin::manifest(), Box::new(HelpPlugin)).unwrap();
        host.enable(&id).unwrap();
        assert!(core.invoke_server_command("help", &[]).unwrap().contains("System chat: /help [command]"));
        assert!(core.server_commands().iter().any(|c| c.name == "help"));
        host.disable(&id).unwrap();
        assert_eq!(core.invoke_server_command("help", &[]), None);
    }

    #[test]
    fn help_localizes_title_and_unknown_prompt_without_changing_command_list() {
        use qexed_cmd_api::{CommandLanguage, set_command_executor};
        use qexed_language::{ClientLocaleLookup, LocalLanguageService, QexedLanguagePlugin};

        let zh_client = "11111111-1111-1111-1111-111111111111";
        let mut host = qexed_kernel::PluginHost::new(std::env::temp_dir());
        let service = Arc::new(LocalLanguageService::new());
        let zh = zh_client.to_string();
        service.attach_client_locales(Arc::new(move |client: &str| {
            (client == zh).then(|| "zh_cn".to_string())
        }) as Arc<dyn ClientLocaleLookup>);
        let lang_id = host
            .add_plugin(
                QexedLanguagePlugin::manifest(),
                Box::new(QexedLanguagePlugin::with_service(service)),
            )
            .unwrap();
        host.enable(&lang_id).unwrap();

        let core = CoreSdk::new();
        core.register_server_command(
            &PluginId::new("test.wiki"),
            ServerCommand::new("wiki", "lookup wiki", |_| "ok".into()).with_usage("/wiki <term>"),
        )
        .unwrap();
        let api = Arc::new(
            ServerCommandContext::default()
                .with_language(CommandLanguage::new(host.shared().services().clone())),
        );
        let cmd = HelpPlugin::command(&core, api);

        let _guard = set_command_executor(zh_client);
        let full = (cmd.handler)(&[]);
        assert!(full.starts_with("命令帮助\n"), "{full}");
        assert!(full.contains("System chat: /wiki <term>"), "{full}");
        assert!(full.contains("System chat: /op <targets>"), "{full}");
        for line in full.lines().skip(1) {
            assert!(line.starts_with("System chat: /"), "{line}");
        }
        assert_eq!((cmd.handler)(&["WIKI"]), "System chat: /wiki <term> — lookup wiki");
        assert_eq!(
            (cmd.handler)(&["nope"]),
            "未知命令 `nope`。使用 /help 查看命令列表。"
        );
        assert_eq!((cmd.handler)(&["a", "b"]), "用法：/help [command]");
        drop(_guard);

        // 控制台/无语言服务时原版英文与 System chat 格式零回归。
        let plain = HelpPlugin::command(&core, Arc::new(ServerCommandContext::default()));
        assert_eq!((plain.handler)(&["nope"]), "Unknown command `nope`. Use /help for a list of commands.");
        assert_eq!((plain.handler)(&["a", "b"]), "Usage: /help [command]");
        assert!((plain.handler)(&[]).lines().all(|line| line.starts_with("System chat: /")));
    }
}
