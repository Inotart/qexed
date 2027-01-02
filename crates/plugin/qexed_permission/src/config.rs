//! `qexed_permission` 配置模型与核心配置事件接入。
//!
//! 配置文件 I/O 与 TOML 解析完全由核心独占：核心经 [`qexed_kernel::PluginConfigRead`]
//! 定向推送规范化 JSON，本插件只经 `serde_json` 消费；保存时发布
//! [`qexed_kernel::PluginConfigSave`]（JSON 文本）。
//! `qexed_config::Config` 1.0.0 仅用于声明配置路径/名称元数据，不读盘、不依赖任何 TOML 库。

use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Arc, RwLock};

use qexed_config::Config as QexedConfig;
use qexed_kernel::{EventBus, EventPriority, PluginConfigRead, PluginConfigSave};
use serde::{Deserialize, Serialize};

use crate::levels::clamp_op_level;
use crate::store::normalize_nodes;

/// 内嵌默认配置文本（仅作 schema 文档/示例参考，不由本插件解析）。
pub const DEFAULT_CONFIG_TOML: &str = include_str!("../config/permissions.toml");

/// 配置目录（相对插件根，供核心定位；本插件不直接访问）。
pub const CONFIG_PATH: &str = "plugins/qexed.permission/config";

/// 配置文件名（不含 `.toml`），与 `PluginConfigRead::name` 一致。
pub const CONFIG_NAME: &str = "permissions";

/// 默认拒绝文案；支持 `{player}` / `{command}` / `{node}` / `{group}` /
/// `{required_level}` / `{op_level}` 占位符。
pub const DEFAULT_DENIED_MESSAGE: &str = "You do not have permission to run `{command}`";

/// 默认玩家组名。
pub const DEFAULT_GROUP: &str = "default";

/// 核心配置事件热更新的共享配置句柄。
pub type PermissionConfigHandle = Arc<RwLock<PermissionConfig>>;

/// 精细权限模式下的组定义。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GroupConfig {
    /// allow 节点；`group.<名>` 同时触发组继承（类 LuckPerms / v4 语义）。
    pub permissions: Vec<String>,
    /// deny 节点；显式 deny 优先于任何 allow 节点。
    pub denied: Vec<String>,
    /// 继承的父组列表（带环检测）。
    pub inherits: Vec<String>,
}

/// 精细权限模式下的玩家覆盖定义。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UserConfig {
    /// 主组（缺省使用 `default_group`）。
    pub group: Option<String>,
    /// 附加组。
    pub groups: Vec<String>,
    /// 玩家单独 allow 节点。
    pub permissions: Vec<String>,
    /// 玩家单独 deny 节点（优先于组与玩家的 allow）。
    pub denied: Vec<String>,
}

/// 可选 `qexed.database` 持久化开关。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DatabaseConfig {
    /// `None`（缺省）：检测到 `qexed.database` 服务即启用持久化；
    /// `Some(false)`：强制仅内存；`Some(true)`：尝试数据库，缺失时安全回退内存。
    pub enabled: Option<bool>,
    /// 逻辑表名（由 `qexed.database` 适配器解释，默认 `qexed_permissions`）。
    pub table: String,
}

impl DatabaseConfig {
    /// 逻辑表名（空值回退默认）。
    #[must_use]
    pub fn table_name(&self) -> &str {
        if self.table.is_empty() {
            "qexed_permissions"
        } else {
            &self.table
        }
    }
}

/// `permissions.toml` 规范化 JSON 视图（所有字段均可省略，缺省即原版语义）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PermissionConfig {
    /// 显式开启精细权限模式；声明任意 `[groups.*]` / `[users.*]` 也会自动开启。
    pub enable: bool,
    /// 默认玩家组（默认 `"default"`）。
    pub default_group: String,
    /// 未匹配任何节点时的默认结果（默认 `false`，fail-closed）。
    pub allow_by_default: bool,
    /// 精细模式下 level 4 OP 是否绕过显式 deny（默认 `false`，显式 deny 优先）。
    pub op_bypasses_deny: bool,
    /// 拒绝文案模板。
    pub denied_message: String,
    /// 组表（键为小写组名）。
    pub groups: BTreeMap<String, GroupConfig>,
    /// 玩家覆盖表（键为玩家名或 UUID，大小写不敏感）。
    pub users: BTreeMap<String, UserConfig>,
    /// 命令 → OP level（0..=4）覆盖表；为空时使用 [`crate::levels::default_command_levels`]。
    pub command_levels: BTreeMap<String, u8>,
    /// 命令/子命令 → 权限节点映射。
    pub command_nodes: BTreeMap<String, String>,
    /// 可选数据库持久化配置。
    pub database: DatabaseConfig,
}

impl QexedConfig for PermissionConfig {
    const PATH: &'static str = CONFIG_PATH;
    const NAME: &'static str = CONFIG_NAME;
}

/// 配置 JSON 解析错误（核心已完成 TOML → JSON 转换）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    /// 规范化 JSON 语法或字段类型错误。
    Json(String),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(err) => write!(f, "invalid permission config JSON: {err}"),
        }
    }
}

impl std::error::Error for ConfigError {}

impl PermissionConfig {
    /// 消费核心推送的规范化 JSON 并安全规范化（越界值降级，绝不 panic）。
    pub fn from_core_json(input: &str) -> Result<Self, ConfigError> {
        let raw: Self =
            serde_json::from_str(input).map_err(|err| ConfigError::Json(err.to_string()))?;
        Ok(raw.normalized())
    }

    /// 生成核心 `PluginConfigSave.content` 所需的规范化 JSON。
    #[must_use]
    pub fn to_core_json(&self) -> String {
        serde_json::to_string(&self.normalized()).unwrap_or_else(|_| "{}".to_string())
    }

    /// 安全规范化：键小写、节点归一化、OP level 夹取到 0..=4、空文案回退默认。
    #[must_use]
    pub fn normalized(&self) -> Self {
        let default_group = normalize_key(&self.default_group);
        let default_group = if default_group.is_empty() {
            DEFAULT_GROUP.to_string()
        } else {
            default_group
        };
        let denied_message = self.denied_message.trim().to_string();
        let denied_message = if denied_message.is_empty() || denied_message.chars().count() > 256 {
            DEFAULT_DENIED_MESSAGE.to_string()
        } else {
            denied_message
        };

        let mut groups = BTreeMap::new();
        for (name, group) in &self.groups {
            let key = normalize_key(name);
            if key.is_empty() {
                continue;
            }
            let normalized = GroupConfig {
                permissions: normalize_nodes(&group.permissions),
                denied: normalize_nodes(&group.denied),
                inherits: normalize_nodes(&group.inherits),
            };
            groups
                .entry(key)
                .and_modify(|existing: &mut GroupConfig| {
                    existing
                        .permissions
                        .extend(normalized.permissions.iter().cloned());
                    existing.denied.extend(normalized.denied.iter().cloned());
                    existing
                        .inherits
                        .extend(normalized.inherits.iter().cloned());
                    existing.permissions = normalize_nodes(&existing.permissions);
                    existing.denied = normalize_nodes(&existing.denied);
                    existing.inherits = normalize_nodes(&existing.inherits);
                })
                .or_insert(normalized);
        }

        let mut users = BTreeMap::new();
        for (key, user) in &self.users {
            let key = normalize_key(key);
            if key.is_empty() {
                continue;
            }
            let normalized = UserConfig {
                group: user
                    .group
                    .as_deref()
                    .map(normalize_key)
                    .filter(|g| !g.is_empty()),
                groups: normalize_nodes(&user.groups),
                permissions: normalize_nodes(&user.permissions),
                denied: normalize_nodes(&user.denied),
            };
            users
                .entry(key)
                .and_modify(|existing: &mut UserConfig| {
                    if existing.group.is_none() {
                        existing.group = normalized.group.clone();
                    }
                    existing.groups.extend(normalized.groups.iter().cloned());
                    existing
                        .permissions
                        .extend(normalized.permissions.iter().cloned());
                    existing.denied.extend(normalized.denied.iter().cloned());
                    existing.groups = normalize_nodes(&existing.groups);
                    existing.permissions = normalize_nodes(&existing.permissions);
                    existing.denied = normalize_nodes(&existing.denied);
                })
                .or_insert(normalized);
        }

        let command_levels = self
            .command_levels
            .iter()
            .filter_map(|(cmd, level)| {
                let key = normalize_key(cmd);
                (!key.is_empty()).then(|| (key, clamp_op_level(*level)))
            })
            .collect();
        let command_nodes = self
            .command_nodes
            .iter()
            .filter_map(|(cmd, node)| {
                let key = normalize_key(cmd);
                let value = normalize_key(node);
                (!key.is_empty() && !value.is_empty()).then_some((key, value))
            })
            .collect();

        Self {
            enable: self.enable,
            default_group,
            allow_by_default: self.allow_by_default,
            op_bypasses_deny: self.op_bypasses_deny,
            denied_message,
            groups,
            users,
            command_levels,
            command_nodes,
            database: DatabaseConfig {
                enabled: self.database.enabled,
                table: self.database.table.trim().to_string(),
            },
        }
    }

    /// 是否启用精细权限模式（无配置/空配置保持原版 OP level 语义）。
    #[must_use]
    pub fn is_fine_grained(&self) -> bool {
        self.enable || !self.groups.is_empty() || !self.users.is_empty()
    }

    /// 命令所需 OP level：先查配置覆盖，再查默认表，未知命令 fail-closed 使用 level 2。
    #[must_use]
    pub fn required_op_level(&self, root: &str) -> u8 {
        self.command_levels
            .get(&normalize_key(root))
            .copied()
            .or_else(|| crate::levels::vanilla_command_level(root))
            .unwrap_or(crate::levels::UNKNOWN_COMMAND_LEVEL)
    }

    /// 把拒绝文案模板渲染为可读消息。
    #[must_use]
    pub fn format_denied_message(
        &self,
        player: &str,
        command: &str,
        node: &str,
        group: &str,
        required: u8,
        op_level: u8,
    ) -> String {
        let template = if self.denied_message.trim().is_empty() {
            DEFAULT_DENIED_MESSAGE
        } else {
            &self.denied_message
        };
        template
            .replace("{player}", player)
            .replace("{command}", command)
            .replace("{node}", node)
            .replace("{group}", group)
            .replace("{required_level}", &required.to_string())
            .replace("{op_level}", &op_level.to_string())
    }
}

fn normalize_key(key: &str) -> String {
    key.trim().to_ascii_lowercase()
}

/// 订阅核心定向发布的 `PluginConfigRead`，成功后即时热更新共享配置句柄。
///
/// 非法 JSON 或读取失败时 `log::warn!` 并保留先前配置（初始即原版默认语义）。
#[must_use]
pub fn subscribe_config_read(
    events: &EventBus,
    plugin_id: &str,
    config: PermissionConfigHandle,
) -> qexed_kernel::SubscriptionId {
    let target = plugin_id.to_string();
    events.subscribe_for_plugin::<PluginConfigRead, _>(
        plugin_id.to_string(),
        EventPriority::Normal,
        move |event| {
            if event.plugin_id != target || event.name != CONFIG_NAME {
                return;
            }
            if let Some(err) = &event.error {
                log::warn!(
                    target: "qexed_permission",
                    "core config read failed for `{}`: {err}; keeping current config", event.name
                );
                return;
            }
            match event.content.as_deref() {
                None => {
                    *config.write().unwrap_or_else(|err| err.into_inner()) =
                        PermissionConfig::default();
                }
                Some(json) => match PermissionConfig::from_core_json(json) {
                    Ok(parsed) => {
                        *config.write().unwrap_or_else(|err| err.into_inner()) = parsed;
                    }
                    Err(err) => {
                        log::warn!(target: "qexed_permission", "{err}; keeping current config");
                    }
                },
            }
        },
    )
}

/// 向核心发布 `PluginConfigSave`，由核心负责 TOML 转换与原子写盘。
pub fn publish_config_save(events: &EventBus, plugin_id: &str, config: &PermissionConfig) {
    let mut event = PluginConfigSave {
        plugin_id: plugin_id.to_string(),
        name: CONFIG_NAME.to_string(),
        content: config.to_core_json(),
    };
    events.publish(&mut event);
}
