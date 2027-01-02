//! `qexed_cmd_plugins`：内建 `/plugins` 服务端命令插件（MIT）。

use std::sync::Arc;

use qexed_cmd_api::ServerCommandContext;
use qexed_kernel::{KernelError, Plugin, PluginContext, PluginManifest};
use qexed_sdk_core::{CoreSdk, ServerCommand};

/// 插件 id（与 `plugin.toml` 一致）。
pub const PLUGIN_ID: &str = "qexed.cmd.plugins";
/// 命令名。
pub const COMMAND_NAME: &str = "plugins";

/// 内建 `/plugins` 命令插件。
#[derive(Default)]
pub struct PluginsPlugin;

impl PluginsPlugin {
    /// 插件 id。
    pub const ID: &'static str = PLUGIN_ID;

    /// 内嵌清单（来自本 crate 的 `plugin.toml`）。
    pub fn manifest() -> PluginManifest {
        PluginManifest::parse_toml(include_str!("../plugin.toml"))
            .expect("embedded qexed_cmd_plugins manifest is valid")
    }

    /// 构造 `/plugins` 命令。
    pub fn command(api: Arc<ServerCommandContext>) -> ServerCommand {
        ServerCommand::new(COMMAND_NAME, "List enabled plugins", move |args| {
            if !args.is_empty() {
                return "Usage: /plugins".to_string();
            }
            api.plugins_text()
        })
        .with_usage("/plugins")
        .with_arg_candidates(|_completed, _token, _players| Vec::new())
    }
}

impl Plugin for PluginsPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let core: Arc<CoreSdk> = ctx.require::<CoreSdk>()?;
        let api: Arc<ServerCommandContext> = ctx.require::<ServerCommandContext>()?;
        let id = ctx.id().clone();
        core.register_server_command(&id, Self::command(api))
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
    use qexed_cmd_api::{CommandApiPlugin, DefaultCommandState, PluginInfo};

    use super::*;

    fn host_with_context(context: Arc<ServerCommandContext>) -> (PluginHost, Arc<CoreSdk>) {
        let mut host = PluginHost::new(
            std::env::temp_dir().join(format!("qexed_cmd_plugins_test_{}", std::process::id())),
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
    fn handler_lists_only_enabled_plugins_and_rejects_extra_args() {
        let state = DefaultCommandState::default().with_plugins(vec![
            PluginInfo {
                id: "qexed.world.vanilla".to_string(),
                version: "0.1.0".to_string(),
                enabled: true,
            },
            PluginInfo {
                id: "disabled.plugin".to_string(),
                version: "0.2.0".to_string(),
                enabled: false,
            },
        ]);
        let cmd = PluginsPlugin::command(Arc::new(ServerCommandContext::default().with_state(Arc::new(state))));
        assert_eq!(
            (cmd.handler)(&[]),
            "Server Plugins (1):\n- qexed.world.vanilla (0.1.0)"
        );
        assert_eq!((cmd.handler)(&["extra"]), "Usage: /plugins");
    }

    #[test]
    fn manifest_matches_expected_id_and_dependency() {
        let manifest = PluginsPlugin::manifest();
        assert_eq!(manifest.id, "qexed.cmd.plugins");
        assert_eq!(manifest.version, "0.1.0");
        assert_eq!(manifest.runtime, PluginRuntime::Static);
        assert_eq!(manifest.dependencies.get("qexed.cmd.api").map(String::as_str), Some("^0.1"));
    }

    #[test]
    fn registers_and_cleans_up_plugins_command() {
        let (mut host, core) = host_with_context(Arc::new(ServerCommandContext::default()));
        let id = PluginId::new(PluginsPlugin::ID);
        host.add_plugin(PluginsPlugin::manifest(), Box::new(PluginsPlugin)).unwrap();
        host.enable(&id).unwrap();
        assert_eq!(
            core.invoke_server_command("plugins", &[]).as_deref(),
            Some("Server Plugins (0):")
        );
        host.disable(&id).unwrap();
        assert_eq!(core.invoke_server_command("plugins", &[]), None);
    }
}
