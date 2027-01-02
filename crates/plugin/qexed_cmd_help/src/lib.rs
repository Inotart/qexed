//! `qexed_cmd_help`：内建 `/help` 服务端命令插件（MIT）。
//!
//! 通过 `qexed.cmd.api` 的 [`ServerCommandContext`] 生成完整帮助（内建命令 +
//! `CoreSdk::server_commands()` 插件命令，含 usage/description）。

use std::sync::Arc;

use qexed_cmd_api::ServerCommandContext;
use qexed_kernel::{KernelError, Plugin, PluginContext, PluginManifest};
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
        ServerCommand::new(COMMAND_NAME, "Show command help", move |args| match args {
            [] => api.help_text_from_core(&core),
            [name] => api
                .help_for(name, &core.server_commands())
                .unwrap_or_else(|| format!("Unknown command `{name}`. Use /help for a list of commands.")),
            _ => "Usage: /help [command]".to_string(),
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
}
