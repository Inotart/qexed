//! `qexed_cmd_api`：内置服务端命令插件的共享上下文服务（MIT）。
//!
//! 命令处理闭包签名 `Fn(&[&str]) -> String` 没有上下文参数，因此各 `qexed.cmd.*`
//! 插件在 `on_register` 中通过 `ctx.require::<ServerCommandContext>()` 取出共享服务，
//! 由 `Arc` 捕获后注入命令处理闭包；`CoreSdk` 仍负责命令注册表本身。
//!
//! 所有能力均为**可注入/可 mock** 的 trait 或回调：
//! - [`CommandState`]：版本 / 在线玩家 / 插件快照 / TPS 的只读数据源（默认
//!   [`DefaultCommandState`] 对齐 `RconContext` 的 Paper 风格输出）；
//! - [`OpStorage`]：OP 授权存储（默认内存 [`MemoryOpStorage`]，可选 Paper 兼容
//!   `ops.json` 文件存储 [`FileOpStorage`]）；
//! - [`BroadcastSink`]：广播语义（默认 [`TextOnlyBroadcast`] 仅返回文本，不臆造
//!   全服发包 API；真实服务端可注入 [`CallbackBroadcast`]）；
//! - `reload` / `shutdown`：可注入回调，默认仅返回文本确认，不执行真实操作。
//!
//! [`CommandApiPlugin`] 通过 [`qexed_kernel::PluginContext::provide`] 把
//! `Arc<ServerCommandContext>` 注册到内核服务表；若宿主已预先注入同名服务
//! （例如主会话绑定真实 RCON 上下文），则跳过注册，避免
//! `KernelError::ServiceAlreadyProvided`。

use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use qexed_kernel::{KernelError, Plugin, PluginContext, PluginManifest};
use qexed_sdk_core::{CoreSdk, ServerCommandInfo};
use serde::{Deserialize, Serialize};

/// 共享服务插件 id（与 `plugin.toml` 一致）。
pub const API_PLUGIN_ID: &str = "qexed.cmd.api";

/// 内建命令规格（静态常量，供 `help` 输出与第三方插件命令合并）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandSpec {
    /// 命令名。
    pub name: &'static str,
    /// 用法文本（如 `/op <targets>`）。
    pub usage: &'static str,
    /// 简短描述。
    pub description: &'static str,
}

/// 命令帮助条目（用法 + 描述，合并内建与插件命令后使用）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandHelp {
    /// 命令名。
    pub name: String,
    /// 用法文本（如 `/op <targets>`）。
    pub usage: String,
    /// 简短描述。
    pub description: String,
}

/// 内建命令目录；`help` 输出与第三方插件命令合并后按命令名排序。
pub const BUILTIN_COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "help",
        usage: "/help [command]",
        description: "Show command help",
    },
    CommandSpec {
        name: "op",
        usage: "/op <targets>",
        description: "Grant operator status to a player",
    },
    CommandSpec {
        name: "deop",
        usage: "/deop <targets>",
        description: "Revoke operator status from a player",
    },
    CommandSpec {
        name: "list",
        usage: "/list",
        description: "List online players",
    },
    CommandSpec {
        name: "version",
        usage: "/version",
        description: "Show server version",
    },
    CommandSpec {
        name: "plugins",
        usage: "/plugins",
        description: "List enabled plugins",
    },
    CommandSpec {
        name: "tps",
        usage: "/tps",
        description: "Show server TPS",
    },
    CommandSpec {
        name: "say",
        usage: "/say <message>",
        description: "Broadcast a message from the server",
    },
    CommandSpec {
        name: "reload",
        usage: "/reload",
        description: "Reload server configuration",
    },
    CommandSpec {
        name: "stop",
        usage: "/stop",
        description: "Stop the server gracefully",
    },
];

/// 插件快照（`plugins` 输出）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginInfo {
    /// 插件 id。
    pub id: String,
    /// 插件版本。
    pub version: String,
    /// 是否启用。
    pub enabled: bool,
}

/// 命令上下文的只读数据源；主会话可用 `CoreSdk` / `HookRegistry` /
/// `KernelShared` / `Instant` 组合实现，测试可直接用 [`DefaultCommandState`]。
pub trait CommandState: Send + Sync + 'static {
    /// `version` 输出。
    fn version_text(&self) -> String;
    /// `list` 输出。
    fn list_text(&self) -> String;
    /// `plugins` 输出。
    fn plugins_text(&self) -> String;
    /// `tps` 输出。
    fn tps_text(&self) -> String;
    /// 在线玩家名（用于 `op` / `deop` 校验目标玩家是否已知；默认空）。
    fn online_players(&self) -> Vec<String> {
        Vec::new()
    }
}

/// 默认的内存数据源，输出与 `RconContext` 的 Paper 风格措辞一致。
#[derive(Debug, Clone)]
pub struct DefaultCommandState {
    /// 服务端版本串。
    pub server_version: String,
    /// 游戏版本串。
    pub game_version: String,
    /// 协议号。
    pub protocol: u32,
    /// 最大玩家数。
    pub max_players: u32,
    /// 在线玩家名。
    pub online_players: Vec<String>,
    /// 插件快照。
    pub plugins: Vec<PluginInfo>,
    /// 估算 TPS（封顶 20.0）。
    pub tps: f64,
}

impl Default for DefaultCommandState {
    fn default() -> Self {
        Self {
            server_version: env!("CARGO_PKG_VERSION").to_string(),
            game_version: "unknown".to_string(),
            protocol: 0,
            max_players: 20,
            online_players: Vec::new(),
            plugins: Vec::new(),
            tps: 0.0,
        }
    }
}

impl DefaultCommandState {
    /// 指定服务端版本、游戏版本与协议号。
    pub fn new(
        server_version: impl Into<String>,
        game_version: impl Into<String>,
        protocol: u32,
    ) -> Self {
        Self {
            server_version: server_version.into(),
            game_version: game_version.into(),
            protocol,
            ..Self::default()
        }
    }

    /// 注入在线玩家名列表。
    pub fn with_online_players(mut self, players: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.online_players = players.into_iter().map(Into::into).collect();
        self
    }

    /// 注入插件快照。
    pub fn with_plugins(mut self, plugins: Vec<PluginInfo>) -> Self {
        self.plugins = plugins;
        self
    }

    /// 注入最大玩家数。
    pub fn with_max_players(mut self, max_players: u32) -> Self {
        self.max_players = max_players;
        self
    }

    /// 注入 TPS。
    pub fn with_tps(mut self, tps: f64) -> Self {
        self.tps = tps;
        self
    }
}

impl CommandState for DefaultCommandState {
    fn version_text(&self) -> String {
        let version = &self.server_version;
        let game = &self.game_version;
        let protocol = self.protocol;
        format!("This server is running qexed version {version} (Minecraft {game} / protocol {protocol})")
    }

    fn list_text(&self) -> String {
        let count = self.online_players.len();
        let max = self.max_players;
        let suffix = if self.online_players.is_empty() {
            String::new()
        } else {
            format!(" {}", self.online_players.join(", "))
        };
        format!("There are {count} of a max of {max} players online:{suffix}")
    }

    fn plugins_text(&self) -> String {
        let enabled = self.plugins.iter().filter(|p| p.enabled).count();
        let mut out = format!("Server Plugins ({enabled}):");
        for plugin in &self.plugins {
            if plugin.enabled {
                let id = &plugin.id;
                let version = &plugin.version;
                out.push_str(&format!("\n- {id} ({version})"));
            }
        }
        out
    }

    fn tps_text(&self) -> String {
        let tps = self.tps.clamp(0.0, 20.0);
        format!("TPS from last 1m, 5m, 15m: {tps:.1}, {tps:.1}, {tps:.1}")
    }

    fn online_players(&self) -> Vec<String> {
        self.online_players.clone()
    }
}

/// OP 授权存储后端（默认内存；主会话可注入 Paper 兼容 `ops.json`）。
pub trait OpStorage: Send + Sync + 'static {
    /// 玩家当前是否拥有 OP 权限（大小写不敏感）。
    fn is_op(&self, name: &str) -> bool;
    /// 设置/撤销 OP 权限；持久化失败时返回错误文本。
    fn set_op(&self, name: &str, enabled: bool) -> Result<(), String>;
    /// 已授权玩家名列表（按名称排序）。
    fn ops(&self) -> Vec<String>;
}

/// 校验 Minecraft 玩家名（1..=16 位 ASCII 字母/数字/下划线）。
pub fn validate_player_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.len() > 16 || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(format!("Invalid player name `{name}`"));
    }
    Ok(())
}

/// 默认内存 OP 存储（按小写名归一，输出保留首次授权时的原始大小写）。
#[derive(Debug, Default)]
pub struct MemoryOpStorage {
    ops: Mutex<BTreeSet<String>>,
}

impl MemoryOpStorage {
    /// 空 OP 表。
    pub fn new() -> Self {
        Self::default()
    }
}

impl OpStorage for MemoryOpStorage {
    fn is_op(&self, name: &str) -> bool {
        let key = name.to_ascii_lowercase();
        self.ops
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .contains(&key)
    }

    fn set_op(&self, name: &str, enabled: bool) -> Result<(), String> {
        validate_player_name(name)?;
        let key = name.to_ascii_lowercase();
        let mut guard = self.ops.lock().unwrap_or_else(|err| err.into_inner());
        if enabled {
            guard.insert(key);
        } else {
            guard.remove(&key);
        }
        Ok(())
    }

    fn ops(&self) -> Vec<String> {
        self.ops
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .iter()
            .cloned()
            .collect()
    }
}

/// `ops.json` 条目（兼容 Paper/vanilla 字段）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OpEntry {
    /// UUID 字符串（纯名称授权可为空）。
    #[serde(default)]
    pub uuid: String,
    /// 玩家名。
    pub name: String,
    /// OP 等级（默认 4）。
    #[serde(default = "default_op_level")]
    pub level: u32,
    /// 是否绕过玩家上限。
    #[serde(rename = "bypassesPlayerLimit", default)]
    pub bypasses_player_limit: bool,
}

fn default_op_level() -> u32 {
    4
}

/// Paper 兼容 `ops.json` 文件存储。
#[derive(Debug)]
pub struct FileOpStorage {
    path: PathBuf,
    entries: Mutex<Vec<OpEntry>>,
}

impl FileOpStorage {
    /// 打开（或创建空表）指定 `ops.json` 路径。
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, String> {
        let path = path.into();
        let entries = if path.exists() {
            let text = fs::read_to_string(&path).map_err(|err| err.to_string())?;
            serde_json::from_str::<Vec<OpEntry>>(&text).map_err(|err| err.to_string())?
        } else {
            Vec::new()
        };
        Ok(Self {
            path,
            entries: Mutex::new(entries),
        })
    }

    /// 文件路径。
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn write_entries(&self, entries: &[OpEntry]) -> Result<(), String> {
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|err| err.to_string())?;
        }
        let json = serde_json::to_string_pretty(entries).map_err(|err| err.to_string())?;
        fs::write(&self.path, json).map_err(|err| err.to_string())
    }
}

impl OpStorage for FileOpStorage {
    fn is_op(&self, name: &str) -> bool {
        self.entries
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .iter()
            .any(|entry| entry.name.eq_ignore_ascii_case(name))
    }

    fn set_op(&self, name: &str, enabled: bool) -> Result<(), String> {
        validate_player_name(name)?;
        let mut guard = self.entries.lock().unwrap_or_else(|err| err.into_inner());
        let mut next = guard.clone();
        if enabled {
            if !next.iter().any(|entry| entry.name.eq_ignore_ascii_case(name)) {
                next.push(OpEntry {
                    uuid: String::new(),
                    name: name.to_string(),
                    level: default_op_level(),
                    bypasses_player_limit: false,
                });
            }
        } else {
            next.retain(|entry| !entry.name.eq_ignore_ascii_case(name));
        }
        self.write_entries(&next)?;
        *guard = next;
        Ok(())
    }

    fn ops(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .entries
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .iter()
            .map(|entry| entry.name.clone())
            .collect();
        names.sort_by_key(|name| name.to_ascii_lowercase());
        names
    }
}

/// 广播语义接收器：`say` 的交付策略由注入实现决定。
///
/// - [`TextOnlyBroadcast`]：仅返回给命令调用方的文本（不向在线玩家发包）；
/// - [`CallbackBroadcast`]：由主会话注入真实全服广播回调。
pub trait BroadcastSink: Send + Sync + 'static {
    /// 广播 `text` 并返回展示给命令调用方的确认文本。
    fn broadcast(&self, text: &str) -> String;
}

/// 默认仅返回文本的广播实现（不臆造网络发包 API）。
#[derive(Debug, Clone, Copy, Default)]
pub struct TextOnlyBroadcast;

impl BroadcastSink for TextOnlyBroadcast {
    fn broadcast(&self, text: &str) -> String {
        format!("[Server] {text}")
    }
}

/// 注入式全服广播回调。
pub struct CallbackBroadcast {
    callback: Arc<dyn Fn(&str) -> String + Send + Sync>,
}

impl fmt::Debug for CallbackBroadcast {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CallbackBroadcast(..)")
    }
}

impl CallbackBroadcast {
    /// 用回调包装真实广播通道。
    pub fn new<F>(callback: F) -> Self
    where
        F: Fn(&str) -> String + Send + Sync + 'static,
    {
        Self {
            callback: Arc::new(callback),
        }
    }
}

impl BroadcastSink for CallbackBroadcast {
    fn broadcast(&self, text: &str) -> String {
        (self.callback)(text)
    }
}

/// `reload` 回调类型（返回给命令调用方的文本）。
pub type ReloadHook = Arc<dyn Fn() -> String + Send + Sync>;
/// `stop` 回调类型（返回给命令调用方的文本）。
pub type ShutdownHook = Arc<dyn Fn() -> String + Send + Sync>;

fn default_reload() -> String {
    "Reload complete".to_string()
}

fn default_shutdown() -> String {
    "Stopping the server".to_string()
}

/// 所有 `qexed.cmd.*` 插件共享的命令上下文服务。
///
/// 注册方式：主会话在加载插件前
/// `manager.shared().services().provide(Arc::new(ServerCommandContext::...))`，
/// 或由 [`CommandApiPlugin`] 提供默认实例；命令插件统一通过
/// `ctx.require::<ServerCommandContext>()` 取用。
pub struct ServerCommandContext {
    state: Arc<dyn CommandState>,
    ops: Arc<dyn OpStorage>,
    broadcast: Arc<dyn BroadcastSink>,
    reload: ReloadHook,
    shutdown: ShutdownHook,
}

impl fmt::Debug for ServerCommandContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServerCommandContext")
            .field("state", &" dyn CommandState")
            .field("ops", &" dyn OpStorage")
            .field("broadcast", &" dyn BroadcastSink")
            .finish_non_exhaustive()
    }
}

impl Default for ServerCommandContext {
    fn default() -> Self {
        Self {
            state: Arc::new(DefaultCommandState::default()),
            ops: Arc::new(MemoryOpStorage::new()),
            broadcast: Arc::new(TextOnlyBroadcast),
            reload: Arc::new(default_reload),
            shutdown: Arc::new(default_shutdown),
        }
    }
}

impl ServerCommandContext {
    /// 构造全注入上下文。
    pub fn new(
        state: Arc<dyn CommandState>,
        ops: Arc<dyn OpStorage>,
        broadcast: Arc<dyn BroadcastSink>,
        reload: ReloadHook,
        shutdown: ShutdownHook,
    ) -> Self {
        Self {
            state,
            ops,
            broadcast,
            reload,
            shutdown,
        }
    }

    /// 替换只读数据源。
    pub fn with_state(mut self, state: Arc<dyn CommandState>) -> Self {
        self.state = state;
        self
    }

    /// 替换 OP 存储。
    pub fn with_op_storage(mut self, ops: Arc<dyn OpStorage>) -> Self {
        self.ops = ops;
        self
    }

    /// 替换广播接收器。
    pub fn with_broadcast(mut self, broadcast: Arc<dyn BroadcastSink>) -> Self {
        self.broadcast = broadcast;
        self
    }

    /// 替换重载回调。
    pub fn with_reload<F>(mut self, reload: F) -> Self
    where
        F: Fn() -> String + Send + Sync + 'static,
    {
        self.reload = Arc::new(reload);
        self
    }

    /// 替换关闭回调。
    pub fn with_shutdown<F>(mut self, shutdown: F) -> Self
    where
        F: Fn() -> String + Send + Sync + 'static,
    {
        self.shutdown = Arc::new(shutdown);
        self
    }

    /// `version` 输出。
    pub fn version_text(&self) -> String {
        self.state.version_text()
    }

    /// `list` 输出。
    pub fn list_text(&self) -> String {
        self.state.list_text()
    }

    /// `plugins` 输出。
    pub fn plugins_text(&self) -> String {
        self.state.plugins_text()
    }

    /// `tps` 输出。
    pub fn tps_text(&self) -> String {
        self.state.tps_text()
    }

    /// 在线玩家名列表。
    pub fn online_players(&self) -> Vec<String> {
        self.state.online_players()
    }

    /// 当前 OP 玩家名列表。
    pub fn ops(&self) -> Vec<String> {
        self.ops.ops()
    }

    /// 玩家是否拥有 OP 权限。
    pub fn is_op(&self, name: &str) -> bool {
        self.ops.is_op(name)
    }

    /// 合并内建命令与 `CoreSdk` 插件命令的完整帮助文本（原版 `System chat: /...` 逐行格式）。
    pub fn help_text_from_core(&self, core: &CoreSdk) -> String {
        self.help_text(&core.server_commands())
    }

    /// 合并内建命令与额外插件命令的完整帮助文本（原版 `System chat: /...` 逐行格式）。
    pub fn help_text(&self, plugin_commands: &[ServerCommandInfo]) -> String {
        command_catalog(plugin_commands)
            .iter()
            .map(|cmd| format!("System chat: {}", cmd.usage))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// 查询单条命令帮助；未找到返回 `None`。
    pub fn help_for(&self, query: &str, plugin_commands: &[ServerCommandInfo]) -> Option<String> {
        command_catalog(plugin_commands)
            .into_iter()
            .find(|cmd| cmd.name.eq_ignore_ascii_case(query))
            .map(|cmd| format!("System chat: {} — {}", cmd.usage, cmd.description))
    }

    /// 授予 OP 权限；未知玩家名或存储失败返回明确错误文本。
    pub fn op_player(&self, name: &str) -> String {
        let Some(player) = self.resolve_player(name) else {
            return format!("Unknown player `{name}`");
        };
        if self.ops.is_op(&player) {
            return format!("{player} is already an operator");
        }
        match self.ops.set_op(&player, true) {
            Ok(()) => format!("Made {player} a server operator"),
            Err(err) => format!("Failed to save ops: {err}"),
        }
    }

    /// 撤销 OP 权限；未知玩家名或存储失败返回明确错误文本。
    pub fn deop_player(&self, name: &str) -> String {
        let Some(player) = self.resolve_player(name) else {
            return format!("Unknown player `{name}`");
        };
        if !self.ops.is_op(&player) {
            return format!("{player} is not a server operator");
        }
        match self.ops.set_op(&player, false) {
            Ok(()) => format!("Made {player} no longer a server operator"),
            Err(err) => format!("Failed to save ops: {err}"),
        }
    }

    /// 广播消息；空消息返回用法提示，实际交付策略由 [`BroadcastSink`] 决定。
    pub fn broadcast(&self, text: &str) -> String {
        let message = text.trim();
        if message.is_empty() {
            return "Usage: /say <message>".to_string();
        }
        self.broadcast.broadcast(message)
    }

    /// 触发重载回调并返回结果文本。
    pub fn reload(&self) -> String {
        (self.reload)()
    }

    /// 触发优雅关闭回调并返回结果文本。
    pub fn shutdown(&self) -> String {
        (self.shutdown)()
    }

    /// 在在线玩家与已记录 OP 中解析玩家名（大小写不敏感，返回规范大小写）。
    fn resolve_player(&self, name: &str) -> Option<String> {
        if validate_player_name(name).is_err() {
            return None;
        }
        if let Some(online) = self
            .state
            .online_players()
            .into_iter()
            .find(|candidate| candidate.eq_ignore_ascii_case(name))
        {
            return Some(online);
        }
        self.ops
            .ops()
            .into_iter()
            .find(|candidate| candidate.eq_ignore_ascii_case(name))
    }
}

/// 合并内建命令与插件命令的 `help` 单一数据源（按名称去重并排序）。
///
/// 内建命令优先保留 Wiki 口径的 usage；插件命令仅在其名称未出现时补入，
/// 因此 `help` 输出不会出现重复命令名或 `[console]` 前缀。
pub fn command_catalog(plugin_commands: &[ServerCommandInfo]) -> Vec<CommandHelp> {
    let mut all: Vec<CommandHelp> = BUILTIN_COMMANDS
        .iter()
        .map(|spec| CommandHelp {
            name: spec.name.to_string(),
            usage: spec.usage.to_string(),
            description: spec.description.to_string(),
        })
        .collect();
    for cmd in plugin_commands {
        if !all.iter().any(|entry| entry.name.eq_ignore_ascii_case(&cmd.name)) {
            let usage = if cmd.usage.starts_with('/') {
                cmd.usage.clone()
            } else {
                format!("/{}", cmd.name)
            };
            all.push(CommandHelp {
                name: cmd.name.clone(),
                usage,
                description: cmd.description.clone(),
            });
        }
    }
    all.sort_by_key(|cmd| cmd.name.to_ascii_lowercase());
    all
}

/// 合并 `ServerCommandContext` 与调用方传入的在线玩家名（大小写不敏感去重），
/// 供 `op` / `deop` / `say` 的参数级 Tab 补全使用。
pub fn online_player_candidates(api: &ServerCommandContext, players: &[String]) -> Vec<String> {
    let mut out = api.online_players();
    for name in players {
        if !out.iter().any(|existing| existing.eq_ignore_ascii_case(name)) {
            out.push(name.clone());
        }
    }
    out
}

/// 提供 [`ServerCommandContext`] 服务的内建 MIT 插件。
///
/// 若宿主已通过 `services().provide(...)` 注入真实上下文，本插件不重复提供，
/// 仅作为依赖拓扑节点存在。
pub struct CommandApiPlugin {
    context: Option<Arc<ServerCommandContext>>,
}

impl Default for CommandApiPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl CommandApiPlugin {
    /// 插件 id（与 [`API_PLUGIN_ID`] / `plugin.toml` 一致）。
    pub const ID: &'static str = API_PLUGIN_ID;

    /// 使用默认内存上下文创建插件。
    pub fn new() -> Self {
        Self { context: None }
    }

    /// 使用指定上下文创建插件。
    pub fn with_context(context: Arc<ServerCommandContext>) -> Self {
        Self {
            context: Some(context),
        }
    }

    /// 内嵌清单（来自本 crate 的 `plugin.toml`）。
    pub fn manifest() -> PluginManifest {
        PluginManifest::parse_toml(include_str!("../plugin.toml"))
            .expect("embedded qexed_cmd_api manifest is valid")
    }
}

impl Plugin for CommandApiPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        if ctx.services().get::<ServerCommandContext>().is_none() {
            let context = self
                .context
                .clone()
                .unwrap_or_else(|| Arc::new(ServerCommandContext::default()));
            ctx.provide(context)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use qexed_kernel::{PluginHost, PluginId};
    use qexed_sdk_core::ServerCommand;

    use super::*;

    fn state_with_players() -> Arc<dyn CommandState> {
        Arc::new(
            DefaultCommandState::new("0.0.1", "26.4.1", 779)
                .with_max_players(200)
                .with_online_players(["Steve", "Alex"])
                .with_plugins(vec![PluginInfo {
                    id: "qexed.example".to_string(),
                    version: "0.1.0".to_string(),
                    enabled: true,
                }])
                .with_tps(19.96),
        )
    }

    #[test]
    fn default_state_matches_paper_wording() {
        let api = ServerCommandContext::default().with_state(state_with_players());
        assert_eq!(
            api.version_text(),
            "This server is running qexed version 0.0.1 (Minecraft 26.4.1 / protocol 779)"
        );
        assert_eq!(api.list_text(), "There are 2 of a max of 200 players online: Steve, Alex");
        assert_eq!(api.plugins_text(), "Server Plugins (1):\n- qexed.example (0.1.0)");
        assert_eq!(api.tps_text(), "TPS from last 1m, 5m, 15m: 20.0, 20.0, 20.0");
    }

    #[test]
    fn help_merges_builtin_and_sdk_plugin_commands_with_usage() {
        let core = CoreSdk::new();
        core.register_server_command(
            &PluginId::new("test.wiki"),
            ServerCommand::new("wiki", "lookup wiki", |_| "ok".into()).with_usage("/wiki <term>"),
        )
        .unwrap();
        let api = ServerCommandContext::default();
        let help = api.help_text_from_core(&core);
        let lines: Vec<&str> = help.lines().collect();
        assert_eq!(lines.len(), 11, "builtin 10 + wiki，无重复：{help}");
        assert!(lines.iter().all(|line| line.starts_with("System chat: /")), "{help}");
        assert!(lines.contains(&"System chat: /op <targets>"), "{help}");
        assert!(lines.contains(&"System chat: /deop <targets>"), "{help}");
        assert!(lines.contains(&"System chat: /wiki <term>"), "{help}");
        assert_eq!(
            api.help_for("WIKI", &core.server_commands()).as_deref(),
            Some("System chat: /wiki <term> — lookup wiki")
        );
        assert_eq!(api.help_for("missing", &core.server_commands()), None);
    }

    #[test]
    fn op_and_deop_validate_known_players_and_persist_in_memory() {
        let api = ServerCommandContext::default().with_state(state_with_players());
        assert_eq!(api.op_player(""), "Unknown player ``");
        assert_eq!(api.op_player("bad name"), "Unknown player `bad name`");
        assert_eq!(api.op_player("Ghost"), "Unknown player `Ghost`");
        assert_eq!(api.op_player("steve"), "Made Steve a server operator");
        assert!(api.is_op("STEVE"));
        assert_eq!(api.op_player("Steve"), "Steve is already an operator");
        assert_eq!(api.deop_player("steve"), "Made Steve no longer a server operator");
        assert!(!api.is_op("Steve"));
        assert_eq!(api.deop_player("Steve"), "Steve is not a server operator");
    }

    #[test]
    fn file_op_storage_writes_paper_compatible_ops_json() {
        let dir = std::env::temp_dir().join(format!(
            "qexed_cmd_api_ops_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let path = dir.join("ops.json");
        let storage = Arc::new(FileOpStorage::open(&path).unwrap());
        let api = ServerCommandContext::default()
            .with_state(state_with_players())
            .with_op_storage(storage);
        assert_eq!(api.op_player("Steve"), "Made Steve a server operator");
        let text = fs::read_to_string(&path).unwrap();
        let entries: Vec<OpEntry> = serde_json::from_str(&text).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "Steve");
        assert_eq!(entries[0].level, 4);
        assert_eq!(api.ops(), vec!["Steve"]);
        // 离线 OP 再次打开仍可撤销（由存储识别已知玩家）。
        let reopened = ServerCommandContext::default()
            .with_state(Arc::new(DefaultCommandState::default()))
            .with_op_storage(Arc::new(FileOpStorage::open(&path).unwrap()));
        assert_eq!(reopened.deop_player("steve"), "Made Steve no longer a server operator");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn broadcast_reload_shutdown_have_explicit_injectable_semantics() {
        let sent = Arc::new(Mutex::new(Vec::<String>::new()));
        let sent_hook = sent.clone();
        let stopped = Arc::new(AtomicBool::new(false));
        let stopped_hook = stopped.clone();
        let api = ServerCommandContext::default()
            .with_broadcast(Arc::new(CallbackBroadcast::new(move |text: &str| {
                sent_hook.lock().unwrap().push(text.to_string());
                format!("[Broadcast] {text}")
            })))
            .with_reload(|| "Config reloaded".to_string())
            .with_shutdown(move || {
                stopped_hook.store(true, Ordering::SeqCst);
                "Shutdown requested".to_string()
            });

        assert_eq!(api.broadcast("   "), "Usage: /say <message>");
        assert_eq!(api.broadcast("  hello everyone "), "[Broadcast] hello everyone");
        assert_eq!(sent.lock().unwrap().as_slice(), &["hello everyone".to_string()]);
        assert_eq!(api.reload(), "Config reloaded");
        assert_eq!(api.shutdown(), "Shutdown requested");
        assert!(stopped.load(Ordering::SeqCst));
    }

    #[test]
    fn command_api_plugin_provides_service_once_and_is_idempotent() {
        let manifest = CommandApiPlugin::manifest();
        assert_eq!(manifest.id, "qexed.cmd.api");
        assert_eq!(manifest.runtime, qexed_kernel::PluginRuntime::Static);

        let mut host = PluginHost::new(std::env::temp_dir().join("qexed_cmd_api_host_test"));
        host.add_plugin(CommandApiPlugin::manifest(), Box::new(CommandApiPlugin::new()))
            .unwrap();
        let context = Arc::new(ServerCommandContext::default());
        host.shared().services().provide(context.clone()).unwrap();
        let id = PluginId::new(CommandApiPlugin::ID);
        host.enable(&id).unwrap();
        assert!(Arc::ptr_eq(
            &host.shared().services().require::<ServerCommandContext>().unwrap(),
            &context
        ));
        host.disable(&id).unwrap();
        assert!(Arc::ptr_eq(
            &host.shared().services().require::<ServerCommandContext>().unwrap(),
            &context
        ));
    }
}
