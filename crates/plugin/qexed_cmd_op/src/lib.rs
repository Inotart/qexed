//! `qexed_cmd_op`：内建 `/op` 与 `/deop` 服务端命令插件（MIT）。
//!
//! OP 权限门与持久化由 `qexed.cmd.api` 的 [`ServerCommandContext`] 提供
//! （`CommandState::online_players` + `PermissionBackend`，生产环境由
//! `qexed_permission` 的 `PermissionRegistry` / `PermissionHook` 与 `FilePermissionStore`
//! 统一实现，与玩家聊天/控制台/RCON 命令门控共用同一 `ops.json` 与 OP level 0..4 语义）。

use std::sync::Arc;

use qexed_cmd_api::{ServerCommandContext, interpolate};
use qexed_kernel::{KernelError, Plugin, PluginContext, PluginManifest};
use qexed_language::LanguageService;
use qexed_sdk_core::{CoreSdk, ServerCommand};

/// 插件 id（与 `plugin.toml` 一致）。
pub const PLUGIN_ID: &str = "qexed.cmd.op";
/// 授权命令名。
pub const OP_COMMAND_NAME: &str = "op";
/// 撤销命令名。
pub const DEOP_COMMAND_NAME: &str = "deop";

/// 内建 `/op` 与 `/deop` 命令插件。
#[derive(Default)]
pub struct OpPlugin;

impl OpPlugin {
    /// 插件 id。
    pub const ID: &'static str = PLUGIN_ID;

    /// 内嵌清单（来自本 crate 的 `plugin.toml`）。
    pub fn manifest() -> PluginManifest {
        PluginManifest::parse_toml(include_str!("../plugin.toml"))
            .expect("embedded qexed_cmd_op manifest is valid")
    }

    /// 构造 `/op <player>` 命令。
    pub fn op_command(api: Arc<ServerCommandContext>) -> ServerCommand {
        let candidate_api = api.clone();
        ServerCommand::new(OP_COMMAND_NAME, "Grant operator status to a player", move |args| {
            match args {
                [name] => api.op_player(name),
                _ => interpolate(
                    &api.text_for_executor("command.usage", "Usage: /op <player>"),
                    &[("usage", "/op <player>")],
                ),
            }
        })
        .with_usage("/op <targets>")
        .with_arg_candidates(move |completed, _token, players| {
            // `/op <Tab>`：补全在线玩家名。
            if completed.len() != 1 {
                return Vec::new();
            }
            qexed_cmd_api::online_player_candidates(&candidate_api, players)
        })
    }

    /// 构造 `/deop <player>` 命令。
    pub fn deop_command(api: Arc<ServerCommandContext>) -> ServerCommand {
        let candidate_api = api.clone();
        ServerCommand::new(DEOP_COMMAND_NAME, "Revoke operator status from a player", move |args| {
            match args {
                [name] => api.deop_player(name),
                _ => interpolate(
                    &api.text_for_executor("command.usage", "Usage: /deop <player>"),
                    &[("usage", "/deop <player>")],
                ),
            }
        })
        .with_usage("/deop <targets>")
        .with_arg_candidates(move |completed, _token, players| {
            // `/deop <Tab>`：补全在线玩家名。
            if completed.len() != 1 {
                return Vec::new();
            }
            qexed_cmd_api::online_player_candidates(&candidate_api, players)
        })
    }
}

impl Plugin for OpPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let core: Arc<CoreSdk> = ctx.require::<CoreSdk>()?;
        let api: Arc<ServerCommandContext> = ctx.require::<ServerCommandContext>()?;
        // 可选语言服务：`qexed.language` 可能晚于本插件启用，故挂载服务注册表按需解析；
        // 服务缺失或 key 未命中时 `CommandLanguage` 回退既有英文文案。
        let _ = ctx.require::<dyn LanguageService>().ok();
        api.attach_language_services(ctx.services().clone());
        let id = ctx.id().clone();
        core.register_server_command(&id, Self::op_command(api.clone()))
            .map_err(|err| KernelError::Plugin(err.to_string()))?;
        core.register_server_command(&id, Self::deop_command(api))
            .map_err(|err| KernelError::Plugin(err.to_string()))?;
        let cleanup = core.clone();
        ctx.on_cleanup(move || {
            cleanup.unregister_server_command(&id, OP_COMMAND_NAME);
            cleanup.unregister_server_command(&id, DEOP_COMMAND_NAME);
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use qexed_kernel::{PluginHost, PluginId, PluginRuntime};
    use qexed_cmd_api::{CommandApiPlugin, DefaultCommandState};

    use super::*;

    fn host_with_context(context: Arc<ServerCommandContext>) -> (PluginHost, Arc<CoreSdk>) {
        let mut host = PluginHost::new(
            std::env::temp_dir().join(format!("qexed_cmd_op_test_{}", std::process::id())),
        );
        let core = Arc::new(CoreSdk::new());
        host.shared().services().provide(core.clone()).unwrap();
        host.shared().services().provide(context).unwrap();
        host.add_plugin(CommandApiPlugin::manifest(), Box::new(CommandApiPlugin::new()))
            .unwrap();
        host.enable(&PluginId::new(CommandApiPlugin::ID)).unwrap();
        (host, core)
    }

    fn api_with_steve() -> Arc<ServerCommandContext> {
        let state = DefaultCommandState::default().with_online_players(["Steve"]);
        Arc::new(ServerCommandContext::default().with_state(Arc::new(state)))
    }

    #[test]
    fn op_and_deop_handlers_validate_args_and_player_names() {
        let api = api_with_steve();
        let op = OpPlugin::op_command(api.clone());
        let deop = OpPlugin::deop_command(api);
        assert_eq!((op.handler)(&[]), "Usage: /op <player>");
        assert_eq!((op.handler)(&["Steve", "extra"]), "Usage: /op <player>");
        assert_eq!((op.handler)(&["Ghost"]), "Unknown player `Ghost`");
        assert_eq!((op.handler)(&["steve"]), "Made Steve a server operator");
        assert_eq!((op.handler)(&["Steve"]), "Steve is already an operator");
        assert_eq!((deop.handler)(&[]), "Usage: /deop <player>");
        assert_eq!((deop.handler)(&["Ghost"]), "Unknown player `Ghost`");
        assert_eq!((deop.handler)(&["steve"]), "Made Steve no longer a server operator");
        assert_eq!((deop.handler)(&["Steve"]), "Steve is not a server operator");
    }

    #[test]
    fn manifest_matches_expected_id_and_dependency() {
        let manifest = OpPlugin::manifest();
        assert_eq!(manifest.id, "qexed.cmd.op");
        assert_eq!(manifest.version, "0.1.0");
        assert_eq!(manifest.runtime, PluginRuntime::Static);
        assert_eq!(manifest.dependencies.get("qexed.cmd.api").map(String::as_str), Some("^0.1"));
    }

    #[test]
    fn registers_and_cleans_up_both_op_and_deop_commands() {
        let (mut host, core) = host_with_context(api_with_steve());
        let id = PluginId::new(OpPlugin::ID);
        host.add_plugin(OpPlugin::manifest(), Box::new(OpPlugin)).unwrap();
        host.enable(&id).unwrap();
        assert_eq!(
            core.invoke_server_command("op", &["Steve"]).as_deref(),
            Some("Made Steve a server operator")
        );
        assert_eq!(
            core.invoke_server_command("deop", &["Steve"]).as_deref(),
            Some("Made Steve no longer a server operator")
        );
        host.disable(&id).unwrap();
        assert_eq!(core.invoke_server_command("op", &["Steve"]), None);
        assert_eq!(core.invoke_server_command("deop", &["Steve"]), None);
    }

    #[test]
    fn op_and_deop_handlers_localize_by_executor_client_language() {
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

        let state = DefaultCommandState::default().with_online_players(["Steve"]);
        let api = Arc::new(
            ServerCommandContext::default()
                .with_state(Arc::new(state))
                .with_language(CommandLanguage::new(host.shared().services().clone())),
        );
        let op = OpPlugin::op_command(api.clone());
        let deop = OpPlugin::deop_command(api);

        let _guard = set_command_executor(zh_client);
        assert_eq!((op.handler)(&[]), "用法：/op <player>");
        assert_eq!((op.handler)(&["Ghost"]), "未知玩家 `Ghost`");
        assert_eq!((op.handler)(&["steve"]), "已将 Steve 设为服务器管理员");
        assert_eq!((op.handler)(&["Steve"]), "Steve 已是服务器管理员");
        assert_eq!((deop.handler)(&[]), "用法：/deop <player>");
        assert_eq!((deop.handler)(&["steve"]), "已撤销 Steve 的服务器管理员权限");
        drop(_guard);

        // 无执行者（控制台）：回退英文，与原版一致。
        assert_eq!((op.handler)(&["Ghost"]), "Unknown player `Ghost`");
        assert_eq!((op.handler)(&[]), "Usage: /op <player>");
    }
}
