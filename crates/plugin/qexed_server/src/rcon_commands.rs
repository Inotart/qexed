//! RCON 命令分发：所有内建服务器命令（`help` / `list` / `version` / `plugins` / `tps` /
//! `op` / `deop` / `say` / `reload` / `stop`）均由 `qexed.cmd.*` 插件经
//! [`CoreSdk::invoke_server_command`] 统一分发；未命中插件注册表时回退原生 Play
//! 世界命令（`qexed_play_world::commands::parse`），其余返回 Unknown 提示。
//!
//! `console.rs` 与 RCON 共用同一个 [`RconHandler`] 实现，因此 stdin 控制台行为完全一致。
//! 实时数据源 [`LiveCommandState`] 由主会话在加载插件前构造并注入 `ServerCommandContext`。

use std::sync::{Arc, Mutex};
use std::time::Instant;

use qexed_cmd_api::{BUILTIN_COMMANDS, CommandState, DefaultCommandState, PermissionBackend, PluginInfo};
use qexed_kernel::KernelShared;
use qexed_permission::{
    DEFAULT_OPS_JSON_LEVEL, FilePermissionStore, PermissionRegistry, PermissionRequest,
    PermissionStore,
};
use qexed_play_world::{PlayWorld, admin::{OperatorEntry, PermissionBridge}, commands};
use qexed_plugin::HookRegistry;
use qexed_rcon::RconHandler;
use qexed_sdk_core::CoreSdk;

/// 由主会话真实对象构造 `DefaultCommandState` 的实时只读数据源。
///
/// 插件初始化时通过 `PluginContext::provide` 注入 `ServerCommandContext`；
/// 每次命令调用时按当前在线玩家、调度 tick、插件快照刷新 `DefaultCommandState`，
/// 保证 Paper 风格措辞与静态快照一致且数据始终实时。
pub struct LiveCommandState {
    core: CoreSdk,
    hooks: HookRegistry,
    shared: Arc<KernelShared>,
    max_players: u32,
    started: Instant,
    plugins: Arc<Mutex<Vec<PluginInfo>>>,
}

impl LiveCommandState {
    /// 绑定主会话的 Core SDK、钩子聚合表、内核共享调度器、玩家上限与启动时间。
    pub fn new(
        core: CoreSdk,
        hooks: HookRegistry,
        shared: Arc<KernelShared>,
        max_players: u32,
        started: Instant,
    ) -> Self {
        Self {
            core,
            hooks,
            shared,
            max_players,
            started,
            plugins: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// 插件加载完成后写入的真实插件快照句柄。
    pub fn plugins_cell(&self) -> Arc<Mutex<Vec<PluginInfo>>> {
        self.plugins.clone()
    }

    fn snapshot(&self) -> DefaultCommandState {
        let game = self
            .core
            .primary_game_version()
            .unwrap_or("unknown")
            .to_string();
        let protocol = self.core.primary_protocol() as u32;
        let elapsed = self.started.elapsed().as_secs_f64();
        let ticks = self.shared.scheduler_tick() as f64;
        let tps = if elapsed > 0.0 {
            (ticks / elapsed).min(20.0)
        } else {
            0.0
        };
        let players: Vec<String> = self
            .hooks
            .online_players()
            .iter()
            .map(|player| player.name.clone())
            .collect();
        let plugins = self
            .plugins
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .clone();
        DefaultCommandState::new(env!("CARGO_PKG_VERSION"), game, protocol)
            .with_max_players(self.max_players)
            .with_online_players(players)
            .with_plugins(plugins)
            .with_tps(tps)
    }
}

impl CommandState for LiveCommandState {
    fn version_text(&self) -> String {
        self.snapshot().version_text()
    }

    fn list_text(&self) -> String {
        self.snapshot().list_text()
    }

    fn plugins_text(&self) -> String {
        self.snapshot().plugins_text()
    }

    fn tps_text(&self) -> String {
        self.snapshot().tps_text()
    }

    fn online_players(&self) -> Vec<String> {
        self.snapshot().online_players()
    }
}

/// 统一权限服务：`qexed_permission` 的 `PermissionRegistry` / `PermissionHook` +
/// 唯一 `ops.json` 文件后端，同时实现 `qexed_cmd_api::PermissionBackend`
/// 与 `qexed_play_world::admin::PermissionBridge`。
///
/// 第三方顶替 `PermissionHook` 时：
/// - `check_command` / `check_command_player` 走顶替 hook 的命令判定；
/// - `store()` 优先取顶替 hook 提供的 `PermissionStore`，缺省回落到同一 `ops.json`。
#[derive(Clone)]
pub struct UnifiedPermissionService {
    registry: PermissionRegistry,
    file_store: Arc<FilePermissionStore>,
}

impl std::fmt::Debug for UnifiedPermissionService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UnifiedPermissionService")
            .field("ops_json", &self.file_store.path())
            .field("provider", &self.registry.active_provider())
            .finish_non_exhaustive()
    }
}

impl UnifiedPermissionService {
    /// 绑定共享权限注册表与唯一 `ops.json` 存储。
    pub fn new(registry: PermissionRegistry, file_store: Arc<FilePermissionStore>) -> Self {
        Self {
            registry,
            file_store,
        }
    }

    /// 共享 `PermissionRegistry` 句柄（供 `qexed_permission` 插件与控制台门控复用）。
    pub fn registry(&self) -> &PermissionRegistry {
        &self.registry
    }

    /// 当前生效 hook 的存储后端；第三方顶替未提供时回落到统一 `ops.json`。
    fn store(&self) -> Arc<dyn PermissionStore> {
        self.registry
            .active()
            .store()
            .unwrap_or_else(|| self.file_store.clone())
    }

    fn player_key(uuid_text: &str, name: &str) -> String {
        let name = name.trim();
        if name.is_empty() {
            uuid_text.trim().to_string()
        } else {
            name.to_string()
        }
    }

    fn is_operator_player(&self, uuid_text: &str, name: &str) -> bool {
        self.store().op_entry_by_identity(uuid_text, name).is_some()
    }

    fn set_operator_for(&self, uuid: Option<&str>, name: &str, op: bool) -> bool {
        let level = op.then_some(DEFAULT_OPS_JSON_LEVEL);
        match self.store().set_op_by_identity(uuid, name, level) {
            Ok(changed) => changed,
            Err(err) => {
                log::warn!(target: "qexed_server", "failed to save ops: {err}");
                false
            }
        }
    }

    fn check_command_player(&self, uuid_text: &str, name: &str, command: &str) -> bool {
        let player = Self::player_key(uuid_text, name);
        self.registry
            .check(&PermissionRequest::command(player, command))
            .allowed
    }

    fn operator_entries(&self) -> Vec<OperatorEntry> {
        self.store()
            .op_entries()
            .into_iter()
            .map(|entry| OperatorEntry {
                uuid: entry.uuid,
                name: entry.name,
                level: u32::from(entry.level),
                bypasses_player_limit: entry.bypasses_player_limit,
            })
            .collect()
    }
}

impl PermissionBackend for UnifiedPermissionService {
    fn check_command(&self, player: &str, command: &str) -> bool {
        self.registry
            .check(&PermissionRequest::command(player, command))
            .allowed
    }

    fn op_entry(&self, player: &str) -> Option<qexed_cmd_api::OpEntry> {
        self.store().op_entry(player).map(|entry| qexed_cmd_api::OpEntry {
            uuid: entry.uuid,
            name: entry.name,
            level: u32::from(entry.level),
            bypasses_player_limit: entry.bypasses_player_limit,
        })
    }

    fn set_op(&self, player: &str, level: Option<u8>) -> Result<(), String> {
        self.store().set_op(player, level)
    }

    fn op_entries(&self) -> Vec<qexed_cmd_api::OpEntry> {
        self.store()
            .op_entries()
            .into_iter()
            .map(|entry| qexed_cmd_api::OpEntry {
                uuid: entry.uuid,
                name: entry.name,
                level: u32::from(entry.level),
                bypasses_player_limit: entry.bypasses_player_limit,
            })
            .collect()
    }
}

impl PermissionBridge for UnifiedPermissionService {
    fn is_operator(&self, uuid_text: &str, name: &str) -> bool {
        self.is_operator_player(uuid_text, name)
    }

    fn set_operator(&self, uuid: Option<&str>, name: &str, op: bool) -> bool {
        self.set_operator_for(uuid, name, op)
    }

    fn check_command(&self, uuid_text: &str, name: &str, command: &str) -> bool {
        self.check_command_player(uuid_text, name, command)
    }

    fn op_entries(&self) -> Vec<OperatorEntry> {
        self.operator_entries()
    }
}

/// RCON 命令执行上下文（保留插件分发与原生 Play 世界命令回退的最小状态）。
pub struct RconContext {
    /// Core SDK（插件命令注册表）。
    pub core: CoreSdk,
    /// 原生 Play 世界句柄（与游戏内 `/` 共用同一命令解析与执行）。
    pub world: Option<Arc<PlayWorld>>,
}

impl RconContext {
    /// 分派一条命令（已由 RCON 层去掉首尾空白与前导 `/`）。
    ///
    /// 控制台与 RCON 共用本入口：不区分来源身份、不另造 `Available:` 列表，
    /// `help` 与未知命令统一经插件注册表 / 原生世界命令分派后透传。
    pub fn dispatch(&self, command: &str) -> String {
        let mut parts = command.split_whitespace();
        let Some(name) = parts.next() else {
            return String::new();
        };
        let args: Vec<&str> = parts.collect();
        let name = name.to_ascii_lowercase();
        // 插件命令优先：内建 10 个 qexed.cmd.* 插件与第三方插件命令统一经 CoreSdk 分发。
        let plugin_output = self.core.invoke_server_command(&name, &args);
        if name == "help" {
            // `qexed_cmd_help` 已产出 `System chat: /...` 时统一规范化行尾空格并去重；
            // 尚未产出该文案时，按原版系统消息行兜底。
            return match plugin_output {
                Some(output) if output.contains("System chat: ") => normalize_system_chat_help(&output),
                fallback => system_chat_help(fallback.as_deref().unwrap_or(""), args.first().copied(), &self.core),
            };
        }
        if let Some(output) = plugin_output {
            return if output.starts_with("Unknown command") {
                dedup_lines(&output)
            } else {
                output
            };
        }
        // 非插件命令回退原生 26.4.1 Play 世界命令（与游戏内 `/` 语义一致）。
        if let Some(world) = &self.world
            && qexed_play_world::supports_native_world(self.core.primary_protocol())
            && !matches!(commands::parse(command), commands::Command::Unknown(_))
        {
            return world.execute_console_command(command).join("\n");
        }
        format!("Unknown command `{name}`. Type \"/help\" for help.")
    }
}

/// 规范化 `System chat: /...` 帮助行：命令名后保留一个空格（与原版 `/<cmd> ` 口径一致），
/// 并按行去重，保证 RCON 与控制台输出完全相同。
fn normalize_system_chat_help(output: &str) -> String {
    let lines = output.lines().map(|line| {
        if let Some(rest) = line.strip_prefix("System chat: /") {
            let name = rest.split_whitespace().next().unwrap_or("");
            if !name.is_empty() && !rest.starts_with(&format!("{name} ")) {
                return format!("System chat: /{name} ");
            }
        }
        line.to_string()
    });
    dedup_lines(&lines.collect::<Vec<_>>().join("\n"))
}

/// 原版 `System chat: /...` 帮助文案兜底：内建命令与插件命令按名去重排序，每行一条。
fn system_chat_help(output: &str, query: Option<&str>, core: &CoreSdk) -> String {
    let mut entries: Vec<(String, String, String)> = BUILTIN_COMMANDS
        .iter()
        .map(|spec| {
            (
                spec.name.to_string(),
                spec.usage.to_string(),
                spec.description.to_string(),
            )
        })
        .collect();
    for cmd in core.server_commands() {
        if !entries.iter().any(|(name, _, _)| name.eq_ignore_ascii_case(&cmd.name)) {
            entries.push((cmd.name, cmd.usage, cmd.description));
        }
    }
    entries.sort_by_key(|entry| entry.0.to_ascii_lowercase());
    if let Some(query) = query {
        return match entries
            .iter()
            .find(|(name, _, _)| name.eq_ignore_ascii_case(query))
        {
            Some((_, usage, description)) => format!("System chat: {usage} - {description}"),
            None => format!("Unknown command `{query}`. Type \"/help\" for help."),
        };
    }
    if output.contains("System chat: ") {
        return normalize_system_chat_help(output);
    }
    entries
        .iter()
        .map(|(_, usage, description)| {
            let usage = usage.trim_end();
            if usage.split_whitespace().count() == 1 {
                format!("System chat: {usage} ")
            } else {
                format!("System chat: {usage} - {description}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// 去重重响应行（按行保序），防止未知命令/帮助文本重复输出。
fn dedup_lines(output: &str) -> String {
    let mut seen = std::collections::HashSet::new();
    output
        .lines()
        .filter(|line| seen.insert(*line))
        .collect::<Vec<_>>()
        .join("\n")
}

/// 供控制台与 RCON 共用的具体命令处理器：暴露 `CoreSdk` 以驱动 Tab 补全。
pub struct RconCommandHandler {
    ctx: RconContext,
    permission: Mutex<Option<PermissionRegistry>>,
}

impl RconCommandHandler {
    /// 插件命令注册表与参数补全候选的实时句柄。
    pub fn core(&self) -> &CoreSdk {
        &self.ctx.core
    }

    /// 注入共享 `PermissionRegistry`，使控制台/RCON 命令门控遵循当前生效 `PermissionHook`。
    pub fn with_permission_registry(self: &Arc<Self>, registry: PermissionRegistry) -> &Arc<Self> {
        *self
            .permission
            .lock()
            .unwrap_or_else(|err| err.into_inner()) = Some(registry);
        self
    }
}

impl RconHandler for RconCommandHandler {
    fn handle(&self, command: &str) -> String {
        if let Some(registry) = self
            .permission
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .clone()
            && !registry.check_console(command)
        {
            let name = command.split_whitespace().next().unwrap_or("");
            return format!("Unknown command `{name}`. Type \"/help\" for help.");
        }
        self.ctx.dispatch(command)
    }
}

/// 安装玩家命令执行者语言桥接：`PlayWorld::execute_command_for` 处理带玩家 UUID 的
/// 游戏内命令时，以该 UUID 调用 `qexed_cmd_api::set_command_executor`，使 `qexed_cmd_*`
/// 按客户端语言渲染；控制台/RCON 不经此入口，保持 `en_us`。
pub fn install_player_command_executor() {
    let _ = PlayWorld::install_command_executor_bridge(|client| {
        Box::new(qexed_cmd_api::set_command_executor(client))
    });
}

/// 构造可交给 `qexed_rcon::RconServer` 与 `console::spawn` 的命令处理器。
pub fn handler(ctx: RconContext) -> Arc<RconCommandHandler> {
    install_player_command_executor();
    Arc::new(RconCommandHandler {
        ctx,
        permission: Mutex::new(None),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use qexed_cmd_api::{CallbackBroadcast, ServerCommandContext};
    use qexed_cmd_help::HelpPlugin;
    use qexed_cmd_list::ListPlugin;
    use qexed_cmd_plugins::PluginsPlugin;
    use qexed_cmd_tps::TpsPlugin;
    use qexed_cmd_version::VersionPlugin;
    use qexed_kernel::{EventBus, PluginId};
    use qexed_rcon::RconHandler;
    use qexed_sdk_core::ServerCommand;

    struct TestRig {
        ctx: RconContext,
        hooks: HookRegistry,
    }

    fn test_rig() -> TestRig {
        let core = CoreSdk::new();
        let hooks = HookRegistry::new(EventBus::new());
        let shared = Arc::new(KernelShared::new("."));
        let state = Arc::new(LiveCommandState::new(
            core.clone(),
            hooks.clone(),
            shared,
            200,
            Instant::now(),
        ));
        *state
            .plugins_cell()
            .lock()
            .unwrap_or_else(|err| err.into_inner()) = vec![
            PluginInfo {
                id: "qexed.world.vanilla".to_string(),
                version: "0.1.0".to_string(),
                enabled: true,
            },
            PluginInfo {
                id: "qexed.example".to_string(),
                version: "0.1.0".to_string(),
                enabled: true,
            },
        ];
        let api = Arc::new(
            ServerCommandContext::default()
                .with_state(state)
                .with_broadcast(Arc::new(CallbackBroadcast::new(|text| {
                    format!("[Server] {text}")
                }))),
        );
        let role = PluginId::new("test.plugin");
        core.register_server_command(&role, HelpPlugin::command(&core, api.clone()))
            .unwrap();
        core.register_server_command(&role, ListPlugin::command(api.clone()))
            .unwrap();
        core.register_server_command(&role, VersionPlugin::command(api.clone()))
            .unwrap();
        core.register_server_command(&role, PluginsPlugin::command(api.clone()))
            .unwrap();
        core.register_server_command(&role, TpsPlugin::command(api.clone()))
            .unwrap();
        core.register_server_command(
            &role,
            ServerCommand::new("echo", "echo args", |args| args.join(" ")),
        )
        .unwrap();
        TestRig {
            ctx: RconContext {
                core,
                world: None,
            },
            hooks,
        }
    }

    #[test]
    fn builtin_commands_match_paper_wording() {
        let rig = test_rig();
        assert!(rig
            .ctx
            .dispatch("list")
            .starts_with("There are 0 of a max of 200 players online:"));
        assert!(rig
            .ctx
            .dispatch("version")
            .contains("This server is running qexed version"));
        assert!(rig
            .ctx
            .dispatch("version")
            .contains("Minecraft 26.4.1 / protocol 779"));
        let plugins = rig.ctx.dispatch("plugins");
        assert_eq!(
            plugins,
            "Server Plugins (2):\n- qexed.world.vanilla (0.1.0)\n- qexed.example (0.1.0)"
        );
        let tps = rig.ctx.dispatch("tps");
        assert!(tps.starts_with("TPS from last 1m, 5m, 15m: "), "{tps}");
        assert!(tps.ends_with(", 0.0"), "{tps}");
        assert!(rig.ctx.dispatch("").is_empty());
        let help = rig.ctx.dispatch("help");
        let help_lines: Vec<&str> = help.lines().collect();
        assert_eq!(help_lines.len(), std::collections::HashSet::<&str>::from_iter(help_lines.iter().copied()).len(), "{help}");
        assert!(help_lines.iter().any(|line| line.starts_with("System chat: /help ")), "{help}");
        assert!(help_lines.iter().any(|line| line.starts_with("System chat: /op ")), "{help}");
        assert!(help_lines.iter().any(|line| line.starts_with("System chat: /echo")), "{help}");
        assert!(!help.contains("Available commands:"), "{help}");
        let say_help = rig.ctx.dispatch("help say");
        assert!(say_help.starts_with("System chat: /say "), "{say_help}");
    }

    #[test]
    fn plugin_command_hook_dispatches_and_unknown_is_deduplicated() {
        let rig = test_rig();
        assert_eq!(rig.ctx.dispatch("echo hello world"), "hello world");
        let unknown = rig.ctx.dispatch("missing");
        assert_eq!(unknown, "Unknown command `missing`. Type \"/help\" for help.");
        assert!(!unknown.contains("Available:"), "{unknown}");
        let unknown_num = rig.ctx.dispatch("1");
        assert_eq!(unknown_num, "Unknown command `1`. Type \"/help\" for help.");
    }

    #[test]
    fn command_plugins_share_injected_context_and_dispatch_all_commands() {
        use std::sync::atomic::{AtomicBool, Ordering};

        use qexed_cmd_api::DefaultCommandState;
        use qexed_cmd_op::OpPlugin;
        use qexed_cmd_reload::ReloadPlugin;
        use qexed_cmd_say::SayPlugin;
        use qexed_cmd_stop::StopPlugin;

        let core = CoreSdk::new();
        let stopped = Arc::new(AtomicBool::new(false));
        let stopped_hook = stopped.clone();
        let api = Arc::new(
            ServerCommandContext::default()
                .with_state(Arc::new(
                    DefaultCommandState::new("0.0.1", "26.4.1", 779)
                        .with_max_players(20)
                        .with_online_players(["Steve"]),
                ))
                .with_broadcast(Arc::new(CallbackBroadcast::new(|text| {
                    format!("[Server] {text}")
                })))
                .with_reload(|| "Reload complete".to_string())
                .with_shutdown(move || {
                    stopped_hook.store(true, Ordering::SeqCst);
                    "Stopping the server".to_string()
                }),
        );
        let role = PluginId::new("test.plugin");
        core.register_server_command(&role, OpPlugin::op_command(api.clone()))
            .unwrap();
        core.register_server_command(&role, OpPlugin::deop_command(api.clone()))
            .unwrap();
        core.register_server_command(&role, SayPlugin::command(api.clone()))
            .unwrap();
        core.register_server_command(&role, ReloadPlugin::command(api.clone()))
            .unwrap();
        core.register_server_command(&role, StopPlugin::command(api.clone()))
            .unwrap();
        let ctx = RconContext {
            core,
            world: None,
        };
        assert_eq!(ctx.dispatch("op Steve"), "Made Steve a server operator");
        assert_eq!(ctx.dispatch("op Steve"), "Steve is already an operator");
        assert_eq!(ctx.dispatch("deop Steve"), "Made Steve no longer a server operator");
        assert_eq!(ctx.dispatch("say hi"), "[Server] hi");
        assert_eq!(ctx.dispatch("reload"), "Reload complete");
        assert_eq!(ctx.dispatch("stop"), "Stopping the server");
        assert!(stopped.load(Ordering::SeqCst));
    }

    #[test]
    fn list_reports_online_players_from_hook_registry() {
        let rig = test_rig();
        let profile = qexed_packet::net_types::GameProfile {
            uuid: uuid::Uuid::nil(),
            username: "Steve".to_string(),
            properties: Vec::new(),
        };
        use qexed_play::PlayHooks;
        rig.hooks.on_play_enter(777, &profile, &mut Vec::new());
        assert_eq!(
            rig.ctx.dispatch("list"),
            "There are 1 of a max of 200 players online: Steve"
        );
        rig.hooks.on_play_exit_profile(777, &profile);
        assert_eq!(
            rig.ctx.dispatch("list"),
            "There are 0 of a max of 200 players online:"
        );
    }

    fn move_player_frame(x: f64, y: f64, z: f64) -> bytes::BytesMut {
        use qexed_play_world::codec::{SERVERBOUND_MOVE_PLAYER_POS, write_varint};
        let mut frame = Vec::new();
        write_varint(&mut frame, SERVERBOUND_MOVE_PLAYER_POS);
        frame.extend_from_slice(&x.to_be_bytes());
        frame.extend_from_slice(&y.to_be_bytes());
        frame.extend_from_slice(&z.to_be_bytes());
        frame.push(1);
        bytes::BytesMut::from(&frame[..])
    }

    fn chat_command_frame(command: &str) -> bytes::BytesMut {
        use qexed_play_world::codec::{SERVERBOUND_CHAT_COMMAND, write_varint};
        let mut frame = Vec::new();
        write_varint(&mut frame, SERVERBOUND_CHAT_COMMAND);
        write_varint(&mut frame, command.len() as i32);
        frame.extend_from_slice(command.as_bytes());
        bytes::BytesMut::from(&frame[..])
    }

    fn clear_creative_slot_frame(slot: i16) -> bytes::BytesMut {
        use qexed_play_world::codec::{SERVERBOUND_SET_CREATIVE_MODE_SLOT, write_varint};
        let mut frame = Vec::new();
        write_varint(&mut frame, SERVERBOUND_SET_CREATIVE_MODE_SLOT);
        frame.extend_from_slice(&slot.to_be_bytes());
        write_varint(&mut frame, 0); // count=0 表示空栈
        bytes::BytesMut::from(&frame[..])
    }

    fn setup_world_with_player() -> (std::sync::Arc<PlayWorld>, uuid::Uuid) {
        use qexed_kernel::{ChunkSource, EngineMode, PluginId};

        /// 最小全空气 779 区块 NBT（无 `sections` 条目），避免依赖测试专用构造入口。
        fn air_chunk_nbt(x: i32, z: i32) -> Vec<u8> {
            let mut out = vec![0x0a, 0x00, 0x00]; // TAG_Compound + 空根名
            out.extend_from_slice(&[0x03, 0x00, 0x04]);
            out.extend_from_slice(b"xPos");
            out.extend_from_slice(&x.to_be_bytes());
            out.extend_from_slice(&[0x03, 0x00, 0x04]);
            out.extend_from_slice(b"zPos");
            out.extend_from_slice(&z.to_be_bytes());
            out.extend_from_slice(&[0x09, 0x00, 0x08]);
            out.extend_from_slice(b"sections");
            out.push(0x0a); // 元素类型 TAG_Compound
            out.extend_from_slice(&0_i32.to_be_bytes()); // 长度 0
            out.push(0x00); // TAG_End
            out
        }

        struct AirChunkSource;
        impl ChunkSource for AirChunkSource {
            fn generate_chunk(&self, x: i32, z: i32) -> Result<Vec<u8>, String> {
                Ok(air_chunk_nbt(x, z))
            }
        }

        let core = CoreSdk::new();
        core.install_chunk(
            &PluginId::new("test.air_chunk"),
            Arc::new(AirChunkSource),
            EngineMode::Compatibility,
        );
        let world = PlayWorld::with_view_radius(core, 0);
        let alice = uuid::Uuid::from_u128(901);
        world.spawn_frames_for(&alice, "Alice");
        world.set_operator_for(Some(alice), "Alice", true);
        world.handle_inbound_for(&alice, &move_player_frame(8.5, 64.0, 8.5));
        world.handle_inbound_for(&alice, &clear_creative_slot_frame(36));
        (world, alice)
    }

    fn world_state(world: &PlayWorld, alice: &uuid::Uuid, ignore_mob_drops: bool) -> String {
        let session = world.session_snapshot(alice).expect("Alice session");
        let rotten_flesh = world.registry().item_id("minecraft:rotten_flesh");
        let inventory: Vec<(u32, i32)> = session
            .inventory
            .slots
            .iter()
            .map(|slot| {
                let entry = (slot.item, slot.count);
                // `/kill` 掉落物归属不同：将腐肉槽视作空槽而非删除该槽，
                // 保持背包槽位数一致（filter 会让两侧 Vec 长度不等）。
                if ignore_mob_drops && rotten_flesh == Some(slot.item) {
                    (0, 0)
                } else {
                    entry
                }
            })
            .collect();
        format!(
            "effects={:?}|mobs={:?}|inventory={inventory:?}|blocks={:?}",
            world.effect_snapshot(alice),
            world.natural_mob_snapshot(),
            [
                (8_i32, 63_i32, 8_i32),
                (13_i32, 63_i32, 8_i32),
                (13_i32, 64_i32, 8_i32),
                (8_i32, 65_i32, 8_i32),
            ]
            .map(|(x, y, z)| world.get_block(x, y, z))
        )
    }

    #[test]
    fn unified_permission_service_shares_ops_json_and_hook_overrides_across_gates() {
        use qexed_cmd_api::{PermissionBackend, ServerCommandContext};
        use qexed_permission::{
            DefaultPermissionHook, PermissionConfig, PermissionConfigHandle, PermissionDecision,
            PermissionHook, PermissionMode, PermissionReason,
        };
        use qexed_play_world::admin::PermissionBridge;

        let dir = std::env::temp_dir().join(format!(
            "qexed_unified_permission_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let path = dir.join("ops.json");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            &path,
            r#"[{"uuid":"12345678-9abc-def0-1234-56789abcdef0","name":"Steve","level":4,"bypassesPlayerLimit":false}]"#,
        )
        .unwrap();
        let file_store = Arc::new(FilePermissionStore::open(&path).unwrap());
        let config: PermissionConfigHandle = Arc::new(std::sync::RwLock::new(
            PermissionConfig::default(),
        ));
        let registry = PermissionRegistry::default();
        registry.register_default(
            qexed_permission::PLUGIN_ID,
            Arc::new(DefaultPermissionHook::new(config.clone(), file_store.clone())),
        );
        let service = UnifiedPermissionService::new(registry.clone(), file_store.clone());

        // `/op` 后端、世界 OP 门控与聊天命令门控共用同一 ops.json + PermissionRegistry。
        assert_eq!(PermissionBackend::op_entry(&service, "Steve").unwrap().level, 4);
        assert!(PermissionBridge::is_operator(&service, "", "Steve"));
        assert!(PermissionBridge::check_command(&service, "", "Steve", "gamemode survival"));
        assert!(!PermissionBackend::check_command(&service, "Guest", "gamemode survival"));
        assert!(PermissionBridge::check_command(&service, "", "Guest", "help"));

        let api = ServerCommandContext::default()
            .with_backend(Arc::new(service.clone()) as Arc<dyn PermissionBackend>);
        assert_eq!(api.op_player("Guest"), "Unknown player `Guest`");
        assert!(!PermissionBackend::check_command(&service, "Guest", "gamemode survival"));
        assert_eq!(api.op_player("Steve"), "Steve is already an operator");
        assert_eq!(api.deop_player("Steve"), "Made Steve no longer a server operator");
        assert_eq!(std::fs::read_to_string(&path).unwrap().trim(), "[]");
        assert!(!PermissionBridge::is_operator(&service, "", "Steve"));
        assert!(!PermissionBridge::check_command(&service, "", "Steve", "gamemode survival"));

        // 顶替 PermissionHook：聊天门控、控制台/RCON 门控同时遵循顶替实现，
        // 且顶替 hook 未提供 store 时仍回落到同一 ops.json。
        struct DenyHook;
        impl PermissionHook for DenyHook {
            fn check(&self, _request: &PermissionRequest) -> PermissionDecision {
                PermissionDecision {
                    allowed: false,
                    mode: PermissionMode::FineGrained,
                    required_level: 0,
                    op_level: 0,
                    node: "*".to_string(),
                    reason: PermissionReason::ExplicitDeny,
                    message: "denied by override".to_string(),
                }
            }
            fn check_console(&self, _command: &str) -> bool {
                false
            }
        }
        registry.register("test.override", Arc::new(DenyHook));
        assert!(!PermissionBridge::check_command(&service, "", "Steve", "help"));
        assert!(!PermissionBackend::check_command(&service, "Steve", "help"));
        let console_handler = handler(RconContext {
            core: CoreSdk::new(),
            world: None,
        });
        console_handler.with_permission_registry(registry.clone());
        assert_eq!(
            RconHandler::handle(&*console_handler, "stop"),
            "Unknown command `stop`. Type \"/help\" for help."
        );
        registry.unregister(&qexed_kernel::PluginId::new("test.override"));
        assert!(PermissionBridge::check_command(&service, "", "Steve", "help"));
        assert!(RconHandler::handle(&*console_handler, "help").contains("System chat: /help"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn console_commands_match_in_game_slash_world_state_and_relative_origin() {
        use qexed_play_world::codec::{
            PACKET_ENTITY_EVENT, PACKET_REMOVE_ENTITIES, entity_event_payload,
            remove_entities_payload,
        };

        // 26.4.1 `LivingEntity.die` / `tickDeath` 实体事件。
        const ENTITY_EVENT_DEATH: u8 = 3;
        const ENTITY_EVENT_POOF: u8 = 60;

        let (rcon_world, alice) = setup_world_with_player();
        let (ingame_world, ingame_alice) = setup_world_with_player();
        let ctx = RconContext {
            core: CoreSdk::new(),
            world: Some(rcon_world.clone()),
        };

        let commands = [
            "/summon zombie ~ ~1 ~",
            "/effect give @a resistance 10 0",
            "/tp @a ~5 ~ ~",
            "/setblock ~ ~-1 ~ stone",
            "/give @a diamond 3",
            "/kill @e[type=zombie]",
        ];
        let mut summoned_zombie_id: Option<i32> = None;
        for command in commands {
            let response = ctx.dispatch(command);
            assert!(!response.starts_with("Unknown command"), "{command}: {response}");
            assert!(
                !response.contains("方块坐标无效"),
                "{command}: {response}"
            );
            if command.starts_with("/give") {
                assert!(response.contains("已给予"), "{command}: {response}");
            }
            if command.starts_with("/summon zombie") {
                let rcon_mobs = rcon_world.natural_mob_snapshot();
                assert_eq!(rcon_mobs.len(), 1, "{command}: {response}");
                // 两侧在同一条命令执行后的 mob 一致性由下方 `world_state` 比对与
                // 20 tick 死亡时序断言覆盖；此处控制台侧刚执行完，游戏内侧尚未执行。
                summoned_zombie_id = Some(rcon_mobs[0].1);
            }
            // 游戏内 `/` 的相对坐标基准是执行者位置；重置到与控制台相同的
            // CONSOLE_ORIGIN 后再执行，即可逐条比对相同基准下的世界状态。
            ingame_world.handle_inbound_for(&ingame_alice, &move_player_frame(8.5, 64.0, 8.5));
            let ingame_frames =
                ingame_world.handle_inbound_for(&ingame_alice, &chat_command_frame(command));
            // `/kill @e[type=zombie]` 的掉落物按执行者归属结算：控制台执行者无实体不入库，
            // 游戏内执行者 Alice 会拿到腐肉；比对时仅排除这一归属差异，并单独断言死亡时序。
            let ignore_mob_drops = command == "/kill @e[type=zombie]";
            assert_eq!(
                world_state(&rcon_world, &alice, ignore_mob_drops),
                world_state(&ingame_world, &ingame_alice, ignore_mob_drops),
                "world state diverged after `{command}`"
            );
            if command == "/kill @e[type=zombie]" {
                let zombie_id = summoned_zombie_id.expect("summoned zombie id");
                assert!(response.contains("已清除 1 个生物"), "{response}");
                // 26.4.1 LivingEntity.die：立即广播 event 3 并结算掉落，
                // 尸体保留 20 tick 死亡动画，不得立即 remove_entities。
                assert!(
                    ingame_frames.contains(&(
                        PACKET_ENTITY_EVENT,
                        entity_event_payload(zombie_id, ENTITY_EVENT_DEATH),
                    )),
                    "in-game `/kill` must emit entity_event(id,3)"
                );
                assert!(
                    !ingame_frames
                        .iter()
                        .any(|(packet, _)| *packet == PACKET_REMOVE_ENTITIES),
                    "26.4.1 death animation must keep the corpse for 20 ticks"
                );
                assert_eq!(rcon_world.natural_mob_snapshot().len(), 1);
                assert_eq!(ingame_world.natural_mob_snapshot().len(), 1);
                let rotten_flesh = rcon_world
                    .registry()
                    .item_id("minecraft:rotten_flesh")
                    .unwrap();
                assert!(
                    ingame_world
                        .session_snapshot(&ingame_alice)
                        .unwrap()
                        .inventory
                        .slots
                        .iter()
                        .any(|slot| slot.item == rotten_flesh && slot.count > 0),
                    "in-game `/kill` actor must receive the zombie drop"
                );
                assert!(
                    !rcon_world
                        .session_snapshot(&alice)
                        .unwrap()
                        .inventory
                        .slots
                        .iter()
                        .any(|slot| slot.item == rotten_flesh),
                    "console `/kill` has no player entity to credit the drop to"
                );
            }
            if command == "/tp @a ~5 ~ ~" {
                assert_eq!(
                    rcon_world.session_snapshot(&alice).unwrap().position,
                    ingame_world.session_snapshot(&ingame_alice).unwrap().position,
                    "`/tp @a ~5 ~ ~` must match in-game relative conversion"
                );
            }
        }

        // 相对坐标换算基准与游戏内 `/` 相同（CONSOLE_ORIGIN），且最终状态可观测。
        assert_eq!(
            rcon_world.session_snapshot(&alice).unwrap().position,
            (13.5, 64.0, 8.5)
        );
        assert_eq!(
            ingame_world.session_snapshot(&ingame_alice).unwrap().position,
            (8.5, 64.0, 8.5)
        );

        // 26.4.1 LivingEntity.tickDeath：deathTime 1..=19 保留尸体，
        // 第 20 tick 广播 event 60（POOF）并 remove_entities；控制台与游戏内 `/kill` 同步完成。
        let zombie_id = summoned_zombie_id.expect("summoned zombie id");
        for tick in 1..=20_u64 {
            let rcon_frames = rcon_world.tick_natural_mob_ai_for(&alice, tick, None);
            let ingame_frames = ingame_world.tick_natural_mob_ai_for(&ingame_alice, tick, None);
            if tick < 20 {
                for frames in [&rcon_frames, &ingame_frames] {
                    assert!(
                        !frames
                            .iter()
                            .any(|(packet, _)| *packet == PACKET_REMOVE_ENTITIES),
                        "deathTime={tick} must not remove the corpse"
                    );
                    assert!(
                        !frames.contains(&(
                            PACKET_ENTITY_EVENT,
                            entity_event_payload(zombie_id, ENTITY_EVENT_POOF),
                        )),
                        "deathTime={tick} must not emit POOF yet"
                    );
                }
                assert_eq!(rcon_world.natural_mob_snapshot().len(), 1);
                assert_eq!(ingame_world.natural_mob_snapshot().len(), 1);
            } else {
                for frames in [&rcon_frames, &ingame_frames] {
                    assert!(
                        frames.contains(&(
                            PACKET_ENTITY_EVENT,
                            entity_event_payload(zombie_id, ENTITY_EVENT_POOF),
                        )),
                        "tick 20 must broadcast event 60 (POOF)"
                    );
                    assert!(
                        frames.contains(&(
                            PACKET_REMOVE_ENTITIES,
                            remove_entities_payload(&[zombie_id]),
                        )),
                        "tick 20 must remove_entities"
                    );
                }
            }
        }
        assert!(rcon_world.natural_mob_snapshot().is_empty());
        assert!(ingame_world.natural_mob_snapshot().is_empty());
        assert_eq!(
            world_state(&rcon_world, &alice, true),
            world_state(&ingame_world, &ingame_alice, true),
            "world state diverged after 20-tick death animation"
        );
        let resistance = qexed_play_world::effects::effect_id("resistance").unwrap();
        assert_eq!(
            rcon_world.effect_snapshot(&alice),
            vec![qexed_play_world::effects::ActiveEffect {
                effect_id: resistance,
                amplifier: 0,
                remaining_ticks: 200,
            }]
        );
        let stone = rcon_world.registry().block_state_id("minecraft:stone");
        assert_eq!(rcon_world.get_block(8, 63, 8), stone);
        let diamond = rcon_world.registry().item_id("minecraft:diamond").unwrap();
        assert!(
            rcon_world
                .session_snapshot(&alice)
                .unwrap()
                .inventory
                .slots
                .iter()
                .any(|slot| slot.item == diamond && slot.count == 3),
            "diamond={diamond}, inventory={:?}",
            rcon_world
                .session_snapshot(&alice)
                .unwrap()
                .inventory
                .slots
                .iter()
                .filter(|slot| slot.item == diamond)
                .collect::<Vec<_>>()
        );
    }
}
