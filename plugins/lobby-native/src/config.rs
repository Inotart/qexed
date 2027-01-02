//! MIT 自研大厅配置 schema（不复制 GPL v4 配置代码）。
//!
//! 全部结构体带 `#[serde(default)]`，缺省值安全保守：不主动跨服、不刷新 HUD、
//! 不注册编辑区域、不生成 NPC。配置由核心 `PluginConfigRead` 事件（规范化 JSON）提供。

use serde::{Deserialize, Serialize};

/// 核心 `PluginConfigRead` 事件中的配置名（不含 `.toml` 后缀）。
pub const CONFIG_NAME: &str = "lobby";

/// 周期刷新最小间隔，避免误配导致每 tick 刷屏。
pub const MIN_INTERVAL_MS: u64 = 100;

/// 后端服务器状态标签。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerStatus {
    /// 未知（默认）：预检按可连接处理，允许透传。
    #[default]
    Unknown,
    Online,
    Offline,
    Disabled,
    Maintenance,
}

impl ServerStatus {
    /// 面向玩家的中文状态文案。
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Unknown => "未知",
            Self::Online => "在线",
            Self::Offline => "离线",
            Self::Disabled => "关闭",
            Self::Maintenance => "维护中",
        }
    }

    /// 解析状态文本（大小写不敏感）。
    #[must_use]
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "online" | "on" | "up" | "true" | "1" => Self::Online,
            "offline" | "off" | "down" | "false" | "0" => Self::Offline,
            "disabled" | "disable" => Self::Disabled,
            "maintenance" | "maint" => Self::Maintenance,
            _ => Self::Unknown,
        }
    }

    /// 是否允许作为跨服目标（未知状态保守放行）。
    #[must_use]
    pub const fn is_joinable(self) -> bool {
        matches!(self, Self::Unknown | Self::Online)
    }
}

/// 单个后端服务器条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerEntry {
    pub id: String,
    pub display_name: String,
    pub status: ServerStatus,
    pub aliases: Vec<String>,
    pub allowed: bool,
}

impl Default for ServerEntry {
    fn default() -> Self {
        Self {
            id: String::new(),
            display_name: String::new(),
            status: ServerStatus::Unknown,
            aliases: Vec::new(),
            allowed: true,
        }
    }
}

/// `ProxyConnect` 预检配置。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PreflightConfig {
    pub enable: bool,
    pub block_unavailable: bool,
    pub strict_known_servers: bool,
    pub block_same_server: bool,
    pub require_proxy: bool,
}

impl Default for PreflightConfig {
    fn default() -> Self {
        Self {
            enable: true,
            block_unavailable: true,
            strict_known_servers: false,
            block_same_server: true,
            require_proxy: false,
        }
    }
}

/// `/lobby` 菜单与 `bungeecord:main` 响应配置。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StatusMenuConfig {
    pub enable_status_menu: bool,
    pub menu_id: String,
    pub bungeecord_channel: String,
    pub send_get_servers_response: bool,
    pub send_server_name_response: bool,
}

impl Default for StatusMenuConfig {
    fn default() -> Self {
        Self {
            enable_status_menu: false,
            menu_id: String::new(),
            bungeecord_channel: "bungeecord:main".to_string(),
            send_get_servers_response: true,
            send_server_name_response: true,
        }
    }
}

/// BossBar 重发式刷新配置（无增量 flags/每玩家可见性，需 E8）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BossBarConfig {
    pub enable: bool,
    pub id: String,
    pub title: String,
    pub color: String,
    pub overlay: String,
    pub interval_ms: u64,
}

impl Default for BossBarConfig {
    fn default() -> Self {
        Self {
            enable: false,
            id: "qexed_lobby_status".to_string(),
            title: "大厅 · {online_servers}/{total_servers} 在线".to_string(),
            color: "blue".to_string(),
            overlay: "notched_6".to_string(),
            interval_ms: 10_000,
        }
    }
}

/// 周期标题公告条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TitleEntry {
    pub title: String,
    pub subtitle: String,
    pub fade_in: i32,
    pub stay: i32,
    pub fade_out: i32,
}

impl Default for TitleEntry {
    fn default() -> Self {
        Self {
            title: String::new(),
            subtitle: String::new(),
            fade_in: 10,
            stay: 70,
            fade_out: 20,
        }
    }
}

/// 周期 ActionBar/Title 公告配置（全服 SystemChat 广播需 E11）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnnouncementConfig {
    pub enable: bool,
    pub interval_ms: u64,
    pub action_bar: String,
    pub titles: Vec<TitleEntry>,
}

impl Default for AnnouncementConfig {
    fn default() -> Self {
        Self {
            enable: false,
            interval_ms: 30_000,
            action_bar: String::new(),
            titles: Vec::new(),
        }
    }
}

/// 大厅世界保护区域（复用 `RegisterEditRegion`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GuardRegion {
    pub id: String,
    pub dimension: String,
    pub min_x: i32,
    pub max_x: i32,
    pub min_y: i32,
    pub max_y: i32,
    pub min_z: i32,
    pub max_z: i32,
    pub allow_player_break: bool,
    pub allow_player_place: bool,
    pub allow_plugin_write: bool,
    pub runtime_only: bool,
}

impl Default for GuardRegion {
    fn default() -> Self {
        Self {
            id: String::new(),
            dimension: "minecraft:overworld".to_string(),
            min_x: 0,
            max_x: 0,
            min_y: 0,
            max_y: 0,
            min_z: 0,
            max_z: 0,
            allow_player_break: false,
            allow_player_place: false,
            allow_plugin_write: true,
            runtime_only: true,
        }
    }
}

impl GuardRegion {
    /// 坐标范围是否有效（min <= max）。
    #[must_use]
    pub fn is_valid(&self) -> bool {
        !self.id.trim().is_empty()
            && !self.dimension.trim().is_empty()
            && self.min_x <= self.max_x
            && self.min_y <= self.max_y
            && self.min_z <= self.max_z
    }

    /// 判断坐标是否位于区域内（同维度）。
    #[must_use]
    pub fn contains(&self, dimension: &str, x: f64, y: f64, z: f64) -> bool {
        if !self.is_valid() || dimension != self.dimension {
            return false;
        }
        (self.min_x as f64..=(self.max_x as f64)).contains(&x)
            && (self.min_y as f64..=(self.max_y as f64)).contains(&y)
            && (self.min_z as f64..=(self.max_z as f64)).contains(&z)
    }
}

/// 大厅保护配置。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GuardConfig {
    pub enable: bool,
    pub warn_on_exit: bool,
    pub warning_message: String,
    pub regions: Vec<GuardRegion>,
}

impl Default for GuardConfig {
    fn default() -> Self {
        Self {
            enable: false,
            warn_on_exit: false,
            warning_message: "你已离开大厅保护区域".to_string(),
            regions: Vec::new(),
        }
    }
}

/// 大厅 NPC 实体定义（由 `PlayerJoin` 按 key 重建，内存态）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NpcEntity {
    pub key: String,
    pub dimension: String,
    pub entity_type: String,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub display_name: String,
    pub main_hand_event: String,
    pub off_hand_event: String,
    pub attack_event: String,
}

impl Default for NpcEntity {
    fn default() -> Self {
        Self {
            key: String::new(),
            dimension: "minecraft:overworld".to_string(),
            entity_type: "minecraft:villager".to_string(),
            x: 0.0,
            y: 0.0,
            z: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            display_name: String::new(),
            main_hand_event: String::new(),
            off_hand_event: String::new(),
            attack_event: String::new(),
        }
    }
}

/// NPC 交互触发的动作类型。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NpcActionKind {
    #[default]
    Message,
    ProxyConnect,
    Teleport,
    Menu,
}

/// NPC 交互路由条目。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NpcInteraction {
    pub key: String,
    pub action: String,
    pub kind: NpcActionKind,
    /// 目标服务器 / 菜单 ID；`teleport` 时可选 `dimension:x,y,z,yaw,pitch`。
    pub target: String,
    pub message: String,
    pub dimension: String,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: Option<f32>,
    pub pitch: Option<f32>,
}

impl Default for NpcInteraction {
    fn default() -> Self {
        Self {
            key: String::new(),
            action: String::new(),
            kind: NpcActionKind::Message,
            target: String::new(),
            message: String::new(),
            dimension: String::new(),
            x: 0.0,
            y: 0.0,
            z: 0.0,
            yaw: None,
            pitch: None,
        }
    }
}

/// NPC 配置。
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct NpcConfig {
    pub upsert_on_join: bool,
    pub unknown_interaction_message: bool,
    pub entities: Vec<NpcEntity>,
    pub interactions: Vec<NpcInteraction>,
}

/// 入服兜底大厅路由配置（权威路由属 Velocity 代理）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FallbackConfig {
    pub enable: bool,
    pub lobby_dimensions: Vec<String>,
    pub message: String,
}

impl Default for FallbackConfig {
    fn default() -> Self {
        Self {
            enable: false,
            lobby_dimensions: vec!["minecraft:overworld".to_string()],
            message: "正在将你送回大厅 {server}...".to_string(),
        }
    }
}

/// 可配置文案（支持占位符，仅作用于插件输出）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MessageConfig {
    pub lobby_usage: String,
    pub server_usage: String,
    pub server_list_header: String,
    pub server_list_empty: String,
    pub server_unknown: String,
    pub server_unavailable: String,
    pub connecting: String,
    pub invalid_server_name: String,
    pub proxy_disabled: String,
    pub already_there: String,
    pub status_refreshed: String,
    pub npc_unknown: String,
}

impl Default for MessageConfig {
    fn default() -> Self {
        Self {
            lobby_usage: "用法：/lobby [status|refresh]".to_string(),
            server_usage: "用法：/server <服务器名>".to_string(),
            server_list_header: "可用服务器 ({online_servers}/{total_servers})：".to_string(),
            server_list_empty: "尚未配置服务器列表。".to_string(),
            server_unknown: "未知服务器：{server}".to_string(),
            server_unavailable: "服务器 {server} 当前状态：{status}".to_string(),
            connecting: "正在发送你到 {server}...".to_string(),
            invalid_server_name: "服务器名无效".to_string(),
            proxy_disabled: "代理模式未启用，无法跨服跳转".to_string(),
            already_there: "你已经在服务器 {server}".to_string(),
            status_refreshed: "大厅状态已刷新：{online_servers}/{total_servers} 在线".to_string(),
            npc_unknown: "该 NPC 交互尚未配置".to_string(),
        }
    }
}

/// `[servers]` 配置段。
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ServersConfig {
    pub list: Vec<ServerEntry>,
}

/// `config/lobby.toml` 根结构。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LobbyConfig {
    pub enable: bool,
    pub default_lobby: String,
    pub proxy_server_id: String,
    pub status_refresh_interval_ms: u64,
    pub config_poll_interval_ms: u64,
    pub status_channel: String,
    pub preflight: PreflightConfig,
    pub status_menu: StatusMenuConfig,
    pub boss_bar: BossBarConfig,
    pub announcement: AnnouncementConfig,
    pub guard: GuardConfig,
    pub npc: NpcConfig,
    pub fallback: FallbackConfig,
    pub messages: MessageConfig,
    pub servers: ServersConfig,
}

impl Default for LobbyConfig {
    fn default() -> Self {
        Self {
            enable: true,
            default_lobby: String::new(),
            proxy_server_id: String::new(),
            status_refresh_interval_ms: 5_000,
            config_poll_interval_ms: 10_000,
            status_channel: "qexed:lobby_status".to_string(),
            preflight: PreflightConfig::default(),
            status_menu: StatusMenuConfig::default(),
            boss_bar: BossBarConfig::default(),
            announcement: AnnouncementConfig::default(),
            guard: GuardConfig::default(),
            npc: NpcConfig::default(),
            fallback: FallbackConfig::default(),
            messages: MessageConfig::default(),
            servers: ServersConfig::default(),
        }
    }
}

impl LobbyConfig {
    /// 服务器条目切片（读取 `[servers] list = [...]`）。
    #[must_use]
    pub fn server_entries(&self) -> &[ServerEntry] {
        &self.servers.list
    }

    /// 解析核心 `PluginConfigRead` 事件给出的规范化 JSON 并做安全规范化。
    pub fn from_core_json(input: &str) -> Result<Self, String> {
        let mut cfg: Self = serde_json::from_str(input)
            .map_err(|err| format!("invalid lobby.toml: {err}"))?;
        cfg.normalize();
        Ok(cfg)
    }

    /// 规范化配置：防止 0 间隔刷屏与无效条目进入动作流。
    pub fn normalize(&mut self) {
        self.status_refresh_interval_ms = self.status_refresh_interval_ms.max(MIN_INTERVAL_MS);
        self.config_poll_interval_ms = self.config_poll_interval_ms.max(MIN_INTERVAL_MS);
        self.boss_bar.interval_ms = self.boss_bar.interval_ms.max(MIN_INTERVAL_MS);
        self.announcement.interval_ms = self.announcement.interval_ms.max(MIN_INTERVAL_MS);
        self.servers.list.retain(|entry| !entry.id.trim().is_empty());
        for entry in &mut self.servers.list {
            entry.id = entry.id.trim().to_string();
            if entry.display_name.trim().is_empty() {
                entry.display_name = entry.id.clone();
            }
        }
        self.guard.regions.retain(GuardRegion::is_valid);
        self.npc.entities.retain(|entity| !entity.key.trim().is_empty());
        self.npc
            .interactions
            .retain(|interaction| !interaction.key.trim().is_empty() && !interaction.action.trim().is_empty());
    }

    /// 按 id / 显示名 / 别名解析服务器（大小写不敏感）。
    #[must_use]
    pub fn resolve_server(&self, query: &str) -> Option<&ServerEntry> {
        let needle = query.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return None;
        }
        self.server_entries().iter().find(|entry| {
            entry.id.eq_ignore_ascii_case(&needle)
                || entry.display_name.eq_ignore_ascii_case(&needle)
                || entry
                    .aliases
                    .iter()
                    .any(|alias| alias.eq_ignore_ascii_case(&needle))
        })
    }

    /// 按 id 获取服务器条目。
    #[must_use]
    pub fn server_by_id(&self, id: &str) -> Option<&ServerEntry> {
        self.server_entries().iter().find(|entry| entry.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_is_safe_and_normalized() {
        let cfg = LobbyConfig::default();
        assert!(cfg.enable);
        assert!(!cfg.guard.enable);
        assert!(!cfg.boss_bar.enable);
        assert!(!cfg.announcement.enable);
        assert!(!cfg.fallback.enable);
        assert!(!cfg.npc.upsert_on_join);
        assert!(cfg.servers.list.is_empty());
        assert_eq!(cfg.status_refresh_interval_ms, 5_000);
    }

    #[test]
    fn parses_partial_core_json_with_defaults_and_clamps_intervals() {
        let cfg = LobbyConfig::from_core_json(
            r#"
            {
              "default_lobby": "lobby",
              "status_refresh_interval_ms": 0,
              "boss_bar": { "enable": true, "interval_ms": 1 },
              "servers": { "list": [
                { "id": "survival", "status": "online", "aliases": ["smp"] },
                { "id": "   " }
              ] },
              "guard": { "regions": [ { "id": "arena", "min_x": 0, "max_x": 10 } ] }
            }
            "#,
        )
        .expect("valid partial core json");
        assert_eq!(cfg.default_lobby, "lobby");
        assert_eq!(cfg.status_refresh_interval_ms, MIN_INTERVAL_MS);
        assert_eq!(cfg.boss_bar.interval_ms, MIN_INTERVAL_MS);
        assert_eq!(cfg.servers.list.len(), 1);
        assert_eq!(cfg.servers.list[0].display_name, "survival");
        assert_eq!(cfg.servers.list[0].status, ServerStatus::Online);
        assert_eq!(cfg.guard.regions.len(), 1);
        assert_eq!(cfg.resolve_server("SMP").map(|s| s.id.as_str()), Some("survival"));
        assert_eq!(cfg.resolve_server("Survival").map(|s| s.id.as_str()), Some("survival"));
        assert!(!cfg.announcement.enable);
    }

    #[test]
    fn invalid_core_json_returns_error() {
        assert!(LobbyConfig::from_core_json("not = [valid").is_err());
    }

    #[test]
    fn status_labels_and_parsing() {
        assert_eq!(ServerStatus::parse("MAINTENANCE"), ServerStatus::Maintenance);
        assert_eq!(ServerStatus::parse("bogus"), ServerStatus::Unknown);
        assert!(ServerStatus::Unknown.is_joinable());
        assert!(!ServerStatus::Offline.is_joinable());
        assert_eq!(ServerStatus::Disabled.label(), "关闭");
    }
}
