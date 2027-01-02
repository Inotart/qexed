//! MIT 自研权限门与聊天配置 schema（不复制 GPL v4 配置代码）。
//!
//! 全部结构体带 `#[serde(default)]`，缺省值 fail-closed / 保守：
//! `allow_by_default = false`（无显式许可则拒绝命令）、不广播进出消息、
//! 聊天格式回退为安全的 `<%player_name%> %message%` 并启用速率限制。
//! 两份配置均由核心 `PluginConfigRead` 事件（规范化 JSON）提供。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// 核心 `PluginConfigRead` 事件中的配置名（不含 `.toml` 后缀）。
pub const PERMISSIONS_NAME: &str = "permissions";
pub const CHAT_NAME: &str = "chat";

/// 配置热重载轮询最小间隔（毫秒）。
pub const MIN_CONFIG_POLL_MS: u64 = 100;

/// 占位符静态上下文与自定义 token。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaceholderConfig {
    pub max_players: usize,
    pub online_servers: usize,
    pub total_servers: usize,
    pub servers_summary: String,
    /// 自定义 token：键 `foo` 同时替换 `%foo%` 与 `{foo}`。
    pub extra_tokens: BTreeMap<String, String>,
}

impl Default for PlaceholderConfig {
    fn default() -> Self {
        Self {
            max_players: 100,
            online_servers: 0,
            total_servers: 0,
            servers_summary: "未配置后端".to_string(),
            extra_tokens: BTreeMap::new(),
        }
    }
}

impl PlaceholderConfig {
    /// 规范化 extra_tokens 键（剥离 `%...%` / `{...}` 包裹并丢弃空条目）。
    pub fn normalize(&mut self) {
        let mut clean = BTreeMap::new();
        for (key, value) in std::mem::take(&mut self.extra_tokens) {
            let key = key.trim();
            let key = key
                .strip_prefix('%')
                .and_then(|s| s.strip_suffix('%'))
                .or_else(|| key.strip_prefix('{').and_then(|s| s.strip_suffix('}')))
                .unwrap_or(key)
                .trim();
            if !key.is_empty() {
                clean.insert(key.to_ascii_lowercase(), value);
            }
        }
        self.extra_tokens = clean;
    }

    /// 合并另一份配置的 extra_tokens（同名时以 `other` 覆盖）。
    pub fn merge_extra_tokens(&mut self, other: &Self) {
        for (key, value) in &other.extra_tokens {
            self.extra_tokens.insert(key.clone(), value.clone());
        }
    }
}

/// 权限组定义。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GroupConfig {
    /// 允许的节点；支持 `*`、`prefix.*`、`group.<名>`。
    pub permissions: Vec<String>,
    /// 显式拒绝的节点（优先于允许节点与 `*`）；支持通配符。
    pub denied: Vec<String>,
    /// 直接继承的组名（等价于自动附加 `group.<名>` 节点）。
    pub inherits: Vec<String>,
}

impl GroupConfig {
    pub fn normalize(&mut self) {
        normalize_patterns(&mut self.permissions);
        normalize_patterns(&mut self.denied);
        self.inherits = self
            .inherits
            .iter()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
    }
}

/// 用户覆盖：主组、附加组、个人允许/拒绝节点。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UserConfig {
    pub group: String,
    pub groups: Vec<String>,
    pub permissions: Vec<String>,
    pub denied: Vec<String>,
}

impl UserConfig {
    pub fn normalize(&mut self) {
        self.group = self.group.trim().to_ascii_lowercase();
        self.groups = self
            .groups
            .iter()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        normalize_patterns(&mut self.permissions);
        normalize_patterns(&mut self.denied);
    }
}

/// `config/permissions.toml` 根结构。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PermissionsConfig {
    pub enable: bool,
    pub default_group: String,
    pub allow_by_default: bool,
    pub denied_message: String,
    /// OP 标识：UUID、用户名或 `group:<名>`；OP 绕过 denied。
    pub op: Vec<String>,
    pub config_poll_interval_ms: u64,
    pub groups: BTreeMap<String, GroupConfig>,
    pub users: BTreeMap<String, UserConfig>,
    pub placeholders: PlaceholderConfig,
}

impl Default for PermissionsConfig {
    fn default() -> Self {
        Self {
            enable: true,
            default_group: "default".to_string(),
            allow_by_default: false,
            denied_message: "你没有权限执行 %command%（组：%player_group%）。".to_string(),
            op: Vec::new(),
            config_poll_interval_ms: 10_000,
            groups: BTreeMap::new(),
            users: BTreeMap::new(),
            placeholders: PlaceholderConfig::default(),
        }
    }
}

impl PermissionsConfig {
    pub fn from_core_json(input: &str) -> Result<Self, String> {
        let mut cfg: Self = serde_json::from_str(input)
            .map_err(|err| format!("invalid permissions.toml: {err}"))?;
        cfg.normalize();
        Ok(cfg)
    }

    pub fn normalize(&mut self) {
        if self.default_group.trim().is_empty() {
            self.default_group = "default".to_string();
        } else {
            self.default_group = self.default_group.trim().to_ascii_lowercase();
        }
        if self.denied_message.trim().is_empty() {
            self.denied_message = "你没有权限执行 %command%（组：%player_group%）。".to_string();
        }
        self.config_poll_interval_ms = self.config_poll_interval_ms.max(MIN_CONFIG_POLL_MS);
        self.op = self
            .op
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        let mut groups = BTreeMap::new();
        for (name, mut group) in std::mem::take(&mut self.groups) {
            let name = name.trim().to_ascii_lowercase();
            if name.is_empty() {
                continue;
            }
            group.normalize();
            groups.insert(name, group);
        }
        self.groups = groups;

        let mut users = BTreeMap::new();
        for (ident, mut user) in std::mem::take(&mut self.users) {
            let ident = ident.trim().to_string();
            if ident.is_empty() {
                continue;
            }
            user.normalize();
            users.insert(ident, user);
        }
        self.users = users;
        self.placeholders.normalize();
    }
}

/// 聊天速率限制配置。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RateLimitConfig {
    pub enable: bool,
    pub max_messages: usize,
    pub window_ms: u64,
}

impl Default for RateLimitConfig {
    fn default() -> Self {
        Self {
            enable: true,
            max_messages: 5,
            window_ms: 5_000,
        }
    }
}

impl RateLimitConfig {
    pub fn normalize(&mut self) {
        self.max_messages = self.max_messages.max(1);
        self.window_ms = self.window_ms.max(1);
    }
}

/// `config/chat.toml` 根结构。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChatConfig {
    pub enable: bool,
    pub format: String,
    pub join: String,
    pub leave: String,
    pub join_enable: bool,
    pub leave_enable: bool,
    pub max_message_length: usize,
    pub rate_limit: RateLimitConfig,
    pub placeholders: PlaceholderConfig,
}

impl Default for ChatConfig {
    fn default() -> Self {
        Self {
            enable: true,
            format: "<%player_name%> %message%".to_string(),
            join: String::new(),
            leave: String::new(),
            join_enable: false,
            leave_enable: false,
            max_message_length: 256,
            rate_limit: RateLimitConfig::default(),
            placeholders: PlaceholderConfig::default(),
        }
    }
}

impl ChatConfig {
    pub fn from_core_json(input: &str) -> Result<Self, String> {
        let mut cfg: Self = serde_json::from_str(input)
            .map_err(|err| format!("invalid chat.toml: {err}"))?;
        cfg.normalize();
        Ok(cfg)
    }

    pub fn normalize(&mut self) {
        if self.format.trim().is_empty() {
            self.format = "<%player_name%> %message%".to_string();
        }
        self.max_message_length = self.max_message_length.max(1);
        self.rate_limit.normalize();
        self.placeholders.normalize();
    }
}

fn normalize_patterns(patterns: &mut Vec<String>) {
    *patterns = patterns
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_defaults_are_fail_closed_and_broadcast_free() {
        let perms = PermissionsConfig::default();
        assert!(perms.enable);
        assert!(!perms.allow_by_default);
        assert_eq!(perms.default_group, "default");
        assert!(perms.op.is_empty());
        assert!(perms.groups.is_empty());

        let chat = ChatConfig::default();
        assert!(chat.enable);
        assert_eq!(chat.format, "<%player_name%> %message%");
        assert!(!chat.join_enable);
        assert!(!chat.leave_enable);
        assert!(chat.rate_limit.enable);
        assert_eq!(chat.rate_limit.max_messages, 5);
    }

    #[test]
    fn parses_partial_permissions_core_json_with_defaults() {
        let cfg = PermissionsConfig::from_core_json(
            r#"
            {
              "default_group": "guest",
              "config_poll_interval_ms": 1,
              "op": ["Alice", "group:operator"],
              "groups": {
                "guest": { "permissions": [" HELP ", "lobby.*"], "inherits": ["vip"] },
                "vip": { "permissions": ["*"] }
              },
              "users": { "uuid-1": { "group": "VIP" } }
            }
            "#,
        )
        .expect("valid partial core json");
        assert_eq!(cfg.default_group, "guest");
        assert_eq!(cfg.config_poll_interval_ms, MIN_CONFIG_POLL_MS);
        assert_eq!(cfg.op, vec!["Alice", "group:operator"]);
        assert_eq!(cfg.groups["guest"].permissions, vec!["help", "lobby.*"]);
        assert_eq!(cfg.groups["guest"].inherits, vec!["vip"]);
        assert_eq!(cfg.users["uuid-1"].group, "vip");
        assert!(!cfg.allow_by_default);
    }

    #[test]
    fn parses_partial_chat_core_json_and_normalizes_tokens() {
        let cfg = ChatConfig::from_core_json(
            r#"
            {
              "format": "[%tag%] <%player_name%> %message%",
              "max_message_length": 0,
              "rate_limit": { "max_messages": 0, "window_ms": 0 },
              "placeholders": {
                "extra_tokens": { "%tag%": "VIP", "{server}": "lobby", "": "ignored" }
              }
            }
            "#,
        )
        .expect("valid partial core json");
        assert_eq!(cfg.max_message_length, 1);
        assert_eq!(cfg.rate_limit.max_messages, 1);
        assert_eq!(cfg.rate_limit.window_ms, 1);
        assert_eq!(cfg.placeholders.extra_tokens.get("tag").map(String::as_str), Some("VIP"));
        assert_eq!(cfg.placeholders.extra_tokens.get("server").map(String::as_str), Some("lobby"));
        assert_eq!(cfg.placeholders.extra_tokens.len(), 2);
    }

    #[test]
    fn invalid_core_json_is_rejected() {
        assert!(PermissionsConfig::from_core_json("groups = [not valid").is_err());
        assert!(ChatConfig::from_core_json(r#"{"rate_limit":{"max_messages":"x"}}"#).is_err());
    }
}
