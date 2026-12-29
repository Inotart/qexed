//! RCON 命令分发：内置 `list` / `version` / `plugins` / `tps`，其余交给插件命令钩子
//! （[`CoreSdk::invoke_server_command`]）。

use std::sync::Arc;
use std::time::Instant;

use qexed_kernel::KernelShared;
use qexed_plugin::HookRegistry;
use qexed_rcon::RconHandler;
use qexed_sdk_core::CoreSdk;

/// 启动时快照的插件信息（id、版本、是否启用）。
#[derive(Debug, Clone)]
pub struct PluginEntry {
    /// 插件 id。
    pub id: String,
    /// 插件版本。
    pub version: String,
    /// 是否启用。
    pub enabled: bool,
}

/// RCON 命令执行上下文。
pub struct RconContext {
    /// Core SDK（主版本与插件命令钩子）。
    pub core: CoreSdk,
    /// 钩子聚合表（在线玩家）。
    pub hooks: HookRegistry,
    /// 内核共享组件（tick 计数）。
    pub shared: Arc<KernelShared>,
    /// 最大玩家数（`list` 输出）。
    pub max_players: u32,
    /// 插件快照（`plugins` 输出）。
    pub plugins: Vec<PluginEntry>,
    /// 服务启动时间（`tps` 计算）。
    pub started: Instant,
}

impl RconContext {
    /// 服务端版本文本（`version` 输出）。
    pub fn version_text(&self) -> String {
        let protocol = self.core.primary_protocol();
        let game = self.core.primary_game_version().unwrap_or("unknown");
        format!(
            "This server is running qexed version {} (Minecraft {game} / protocol {protocol})",
            env!("CARGO_PKG_VERSION")
        )
    }

    /// 在线玩家列表文本（Paper 风格）。
    pub fn list_text(&self) -> String {
        let players = self.hooks.online_players();
        let names: Vec<String> = players.iter().map(|p| p.name.clone()).collect();
        let suffix = if names.is_empty() {
            String::new()
        } else {
            format!(" {}", names.join(", "))
        };
        format!(
            "There are {} of a max of {} players online:{}",
            players.len(),
            self.max_players,
            suffix
        )
    }

    /// 插件列表文本（Paper 风格）。
    pub fn plugins_text(&self) -> String {
        let enabled = self.plugins.iter().filter(|p| p.enabled).count();
        let mut out = format!("Server Plugins ({}):", enabled);
        for plugin in &self.plugins {
            if plugin.enabled {
                out.push_str(&format!("\n- {} ({})", plugin.id, plugin.version));
            }
        }
        out
    }

    /// TPS 文本：由调度器已完成 tick 数与启动后时长估算（封顶 20.0）。
    pub fn tps_text(&self) -> String {
        let elapsed = self.started.elapsed().as_secs_f64();
        let ticks = self.shared.scheduler_tick() as f64;
        let tps = if elapsed > 0.0 {
            (ticks / elapsed).min(20.0)
        } else {
            0.0
        };
        format!("TPS from last 1m, 5m, 15m: {tps:.1}, {tps:.1}, {tps:.1}")
    }

    /// 分派一条命令（已由 RCON 层去掉首尾空白与前导 `/`）。
    pub fn dispatch(&self, command: &str) -> String {
        let mut parts = command.split_whitespace();
        let Some(name) = parts.next() else {
            return String::new();
        };
        let args: Vec<&str> = parts.collect();
        let builtin = ["help", "list", "version", "plugins", "tps"];
        match name.to_ascii_lowercase().as_str() {
            "help" => {
                let mut out = format!("Available commands: {}", builtin.join(", "));
                let suffix = self.plugin_command_suffix();
                if !suffix.is_empty() {
                    out.push_str(&suffix);
                }
                out
            }
            "list" => self.list_text(),
            "version" => self.version_text(),
            "plugins" => self.plugins_text(),
            "tps" => self.tps_text(),
            other => {
                if let Some(output) = self.core.invoke_server_command(other, &args) {
                    return output;
                }
                format!(
                    "Unknown command `{other}`. Available: list, version, plugins, tps{}",
                    self.plugin_command_suffix()
                )
            }
        }
    }

    fn plugin_command_suffix(&self) -> String {
        let commands = self.core.server_commands();
        if commands.is_empty() {
            String::new()
        } else {
            let names: Vec<&str> = commands.iter().map(|c| c.name.as_str()).collect();
            format!(", {}", names.join(", "))
        }
    }
}

struct ContextHandler(RconContext);

impl RconHandler for ContextHandler {
    fn handle(&self, command: &str) -> String {
        self.0.dispatch(command)
    }
}

/// 构造可交给 `qexed_rcon::RconServer` 的命令处理器。
pub fn handler(ctx: RconContext) -> Arc<dyn RconHandler> {
    Arc::new(ContextHandler(ctx))
}

#[cfg(test)]
mod tests {
    use super::*;
    use qexed_kernel::PluginId;
    use qexed_kernel::EventBus;
    use qexed_sdk_core::ServerCommand;

    fn test_context() -> RconContext {
        let role = PluginId::new("test.plugin");
        RconContext {
            core: CoreSdk::new(),
            hooks: HookRegistry::new(EventBus::new()),
            shared: Arc::new(KernelShared::new(".")),
            max_players: 200,
            plugins: vec![
                PluginEntry {
                    id: "qexed.world.vanilla".to_string(),
                    version: "0.1.0".to_string(),
                    enabled: true,
                },
                PluginEntry {
                    id: "qexed.example".to_string(),
                    version: "0.1.0".to_string(),
                    enabled: true,
                },
            ],
            started: Instant::now(),
        }
        .tap_register(role)
    }

    trait TapRegister {
        fn tap_register(self, plugin: PluginId) -> Self;
    }

    impl TapRegister for RconContext {
        fn tap_register(self, plugin: PluginId) -> Self {
            self.core
                .register_server_command(
                    &plugin,
                    ServerCommand::new("echo", "echo args", |args| args.join(" ")),
                )
                .unwrap();
            self
        }
    }

    #[test]
    fn builtin_commands_match_paper_wording() {
        let ctx = test_context();
        assert!(ctx.dispatch("list").starts_with("There are 0 of a max of 200 players online:"));
        assert!(ctx.dispatch("version").contains("This server is running qexed version"));
        assert!(ctx.dispatch("version").contains("Minecraft 26.4.1 / protocol 779"));
        let plugins = ctx.dispatch("plugins");
        assert_eq!(
            plugins,
            "Server Plugins (2):\n- qexed.world.vanilla (0.1.0)\n- qexed.example (0.1.0)"
        );
        let tps = ctx.dispatch("tps");
        assert!(tps.starts_with("TPS from last 1m, 5m, 15m: "), "{tps}");
        assert!(tps.ends_with(", 0.0"), "{tps}");
        assert!(ctx.dispatch("").is_empty());
        let help = ctx.dispatch("help");
        assert!(help.contains("Available commands: help, list, version, plugins, tps"));
    }

    #[test]
    fn plugin_command_hook_dispatches_and_unknown_reports_available() {
        let ctx = test_context();
        assert_eq!(ctx.dispatch("echo hello world"), "hello world");
        let unknown = ctx.dispatch("missing");
        assert!(unknown.starts_with("Unknown command `missing`."), "{unknown}");
        assert!(unknown.contains("echo"), "{unknown}");
    }

    #[test]
    fn list_reports_online_players_from_hook_registry() {
        let ctx = test_context();
        let profile = qexed_packet::net_types::GameProfile {
            uuid: uuid::Uuid::nil(),
            username: "Steve".to_string(),
            properties: Vec::new(),
        };
        use qexed_play::PlayHooks;
        ctx.hooks.on_play_enter(777, &profile, &mut Vec::new());
        assert_eq!(
            ctx.dispatch("list"),
            "There are 1 of a max of 200 players online: Steve"
        );
        ctx.hooks.on_play_exit_profile(777, &profile);
        assert_eq!(
            ctx.dispatch("list"),
            "There are 0 of a max of 200 players online:"
        );
    }
}
