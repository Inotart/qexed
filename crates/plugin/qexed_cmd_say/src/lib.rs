//! `qexed_cmd_say`：内建 `/say` 服务端命令插件（MIT）。
//!
//! 广播语义由 `ServerCommandContext` 的 [`qexed_cmd_api::BroadcastSink`] 决定：
//! 默认仅返回 `[Server] <message>` 文本；主会话可注入真实全服广播回调。

use std::sync::Arc;

use qexed_cmd_api::ServerCommandContext;
use qexed_kernel::{KernelError, Plugin, PluginContext, PluginManifest};
use qexed_sdk_core::{CoreSdk, ServerCommand};

/// 插件 id（与 `plugin.toml` 一致）。
pub const PLUGIN_ID: &str = "qexed.cmd.say";
/// 命令名。
pub const COMMAND_NAME: &str = "say";

/// 内建 `/say` 命令插件。
#[derive(Default)]
pub struct SayPlugin;

impl SayPlugin {
    /// 插件 id。
    pub const ID: &'static str = PLUGIN_ID;

    /// 内嵌清单（来自本 crate 的 `plugin.toml`）。
    pub fn manifest() -> PluginManifest {
        PluginManifest::parse_toml(include_str!("../plugin.toml"))
            .expect("embedded qexed_cmd_say manifest is valid")
    }

    /// 构造 `/say` 命令。
    pub fn command(api: Arc<ServerCommandContext>) -> ServerCommand {
        let candidate_api = api.clone();
        ServerCommand::new(COMMAND_NAME, "Broadcast a message from the server", move |args| {
            api.broadcast(&args.join(" "))
        })
        .with_usage("/say <message>")
        .with_arg_candidates(move |completed, _token, players| {
            // `/say <Tab>`：可选在线玩家名提及（消息文本本身自由输入）。
            if completed.len() != 1 {
                return Vec::new();
            }
            qexed_cmd_api::online_player_candidates(&candidate_api, players)
        })
    }
}

impl Plugin for SayPlugin {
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
    use std::sync::Mutex;

    use qexed_kernel::{PluginHost, PluginId, PluginRuntime};
    use qexed_cmd_api::{CallbackBroadcast, CommandApiPlugin};

    use super::*;

    fn host_with_context(context: Arc<ServerCommandContext>) -> (PluginHost, Arc<CoreSdk>) {
        let mut host = PluginHost::new(
            std::env::temp_dir().join(format!("qexed_cmd_say_test_{}", std::process::id())),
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
    fn handler_broadcasts_via_injected_sink_and_rejects_empty_message() {
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen_hook = seen.clone();
        let api = Arc::new(
            ServerCommandContext::default().with_broadcast(Arc::new(CallbackBroadcast::new(
                move |text: &str| {
                    seen_hook.lock().unwrap().push(text.to_string());
                    format!("[Broadcast] {text}")
                },
            ))),
        );
        let cmd = SayPlugin::command(api);
        assert_eq!((cmd.handler)(&[]), "Usage: /say <message>");
        assert_eq!((cmd.handler)(&["   "]), "Usage: /say <message>");
        assert_eq!((cmd.handler)(&["hello", "world"]), "[Broadcast] hello world");
        assert_eq!(seen.lock().unwrap().as_slice(), &["hello world".to_string()]);
    }

    #[test]
    fn manifest_matches_expected_id_and_dependency() {
        let manifest = SayPlugin::manifest();
        assert_eq!(manifest.id, "qexed.cmd.say");
        assert_eq!(manifest.version, "0.1.0");
        assert_eq!(manifest.runtime, PluginRuntime::Static);
        assert_eq!(manifest.dependencies.get("qexed.cmd.api").map(String::as_str), Some("^0.1"));
    }

    #[test]
    fn registers_and_cleans_up_say_command() {
        let (mut host, core) = host_with_context(Arc::new(ServerCommandContext::default()));
        let id = PluginId::new(SayPlugin::ID);
        host.add_plugin(SayPlugin::manifest(), Box::new(SayPlugin)).unwrap();
        host.enable(&id).unwrap();
        assert_eq!(
            core.invoke_server_command("say", &["hi"]).as_deref(),
            Some("[Server] hi")
        );
        host.disable(&id).unwrap();
        assert_eq!(core.invoke_server_command("say", &["hi"]), None);
    }
}
