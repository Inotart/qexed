//! `qexed_cmd_reload`：内建 `/reload` 服务端命令插件（MIT）。
//!
//! 实际重载动作由 `ServerCommandContext` 注入的回调决定；默认仅返回文本确认。

use std::sync::Arc;

use qexed_cmd_api::ServerCommandContext;
use qexed_kernel::{KernelError, Plugin, PluginContext, PluginManifest};
use qexed_sdk_core::{CoreSdk, ServerCommand};

/// 插件 id（与 `plugin.toml` 一致）。
pub const PLUGIN_ID: &str = "qexed.cmd.reload";
/// 命令名。
pub const COMMAND_NAME: &str = "reload";

/// 内建 `/reload` 命令插件。
#[derive(Default)]
pub struct ReloadPlugin;

impl ReloadPlugin {
    /// 插件 id。
    pub const ID: &'static str = PLUGIN_ID;

    /// 内嵌清单（来自本 crate 的 `plugin.toml`）。
    pub fn manifest() -> PluginManifest {
        PluginManifest::parse_toml(include_str!("../plugin.toml"))
            .expect("embedded qexed_cmd_reload manifest is valid")
    }

    /// 构造 `/reload` 命令。
    pub fn command(api: Arc<ServerCommandContext>) -> ServerCommand {
        ServerCommand::new(COMMAND_NAME, "Reload server configuration", move |args| {
            if !args.is_empty() {
                return "Usage: /reload".to_string();
            }
            api.reload()
        })
        .with_usage("/reload")
        .with_arg_candidates(|_completed, _token, _players| Vec::new())
    }
}

impl Plugin for ReloadPlugin {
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
    use std::sync::atomic::{AtomicUsize, Ordering};

    use qexed_kernel::{PluginHost, PluginId, PluginRuntime};
    use qexed_cmd_api::CommandApiPlugin;

    use super::*;

    fn host_with_context(context: Arc<ServerCommandContext>) -> (PluginHost, Arc<CoreSdk>) {
        let mut host = PluginHost::new(
            std::env::temp_dir().join(format!("qexed_cmd_reload_test_{}", std::process::id())),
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
    fn handler_invokes_injected_reload_hook_and_rejects_extra_args() {
        let count = Arc::new(AtomicUsize::new(0));
        let count_hook = count.clone();
        let api = Arc::new(ServerCommandContext::default().with_reload(move || {
            let n = count_hook.fetch_add(1, Ordering::SeqCst) + 1;
            format!("Reloaded #{n}")
        }));
        let cmd = ReloadPlugin::command(api);
        assert_eq!((cmd.handler)(&["extra"]), "Usage: /reload");
        assert_eq!(count.load(Ordering::SeqCst), 0);
        assert_eq!((cmd.handler)(&[]), "Reloaded #1");
        assert_eq!((cmd.handler)(&[]), "Reloaded #2");
        assert_eq!(count.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn manifest_matches_expected_id_and_dependency() {
        let manifest = ReloadPlugin::manifest();
        assert_eq!(manifest.id, "qexed.cmd.reload");
        assert_eq!(manifest.version, "0.1.0");
        assert_eq!(manifest.runtime, PluginRuntime::Static);
        assert_eq!(manifest.dependencies.get("qexed.cmd.api").map(String::as_str), Some("^0.1"));
    }

    #[test]
    fn registers_and_cleans_up_reload_command() {
        let (mut host, core) = host_with_context(Arc::new(ServerCommandContext::default()));
        let id = PluginId::new(ReloadPlugin::ID);
        host.add_plugin(ReloadPlugin::manifest(), Box::new(ReloadPlugin)).unwrap();
        host.enable(&id).unwrap();
        assert_eq!(
            core.invoke_server_command("reload", &[]).as_deref(),
            Some("Reload complete")
        );
        host.disable(&id).unwrap();
        assert_eq!(core.invoke_server_command("reload", &[]), None);
    }
}
