//! `qexed_advancement` 配置模型与核心 `PluginConfigRead` / `PluginConfigSave` 接入。
//!
//! 配置文件 I/O 与 TOML 解析完全由核心独占；本插件只经 `serde_json` 消费核心推送的规范化 JSON，
//! 保存时发布 `PluginConfigSave`（JSON 文本）。`qexed_config::Config` 1.0.0 仅用于声明元数据。

use std::fmt;
use std::sync::{Arc, RwLock};

use qexed_config::Config as QexedConfig;
use qexed_kernel::{EventBus, EventPriority, PluginConfigRead, PluginConfigSave, SubscriptionId};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 配置目录（相对插件根，供核心定位；本插件不直接访问）。
pub const CONFIG_PATH: &str = "plugins/qexed.advancement/config";
/// 配置文件名（不含 `.toml`），与 `PluginConfigRead::name` 一致。
pub const CONFIG_NAME: &str = "advancements";

/// 共享运行时配置句柄。
pub type AdvancementConfigHandle = Arc<RwLock<AdvancementConfig>>;

/// `advancements.toml` 规范化 JSON 视图（缺省即全部 1919 条原版成就）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AdvancementConfig {
    /// 总开关；关闭时不提供默认 provider。
    pub enabled: bool,
    /// 是否加载编译期 1919 条原版成就静态表。
    pub vanilla_enabled: bool,
    /// 玩家登录时是否发送全量重置包。
    pub send_full_update_on_join: bool,
    /// 是否通过注入的 `AdvancementStore` 持久化进度。
    pub persist_progress: bool,
    /// 运行期 JSON 动态增补/覆盖（`{"id": "...", ...}` 对象数组，字段同原版 JSON）。
    pub json_advancements: Vec<Value>,
}

impl Default for AdvancementConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            vanilla_enabled: true,
            send_full_update_on_join: true,
            persist_progress: true,
            json_advancements: Vec::new(),
        }
    }
}

impl QexedConfig for AdvancementConfig {
    const PATH: &'static str = CONFIG_PATH;
    const NAME: &'static str = CONFIG_NAME;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    Json(String),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(err) => write!(f, "invalid advancement config JSON: {err}"),
        }
    }
}

impl std::error::Error for ConfigError {}

impl AdvancementConfig {
    /// 消费核心推送的规范化 JSON。
    pub fn from_core_json(input: &str) -> Result<Self, ConfigError> {
        serde_json::from_str(input).map_err(|err| ConfigError::Json(err.to_string()))
    }

    /// 生成核心 `PluginConfigSave.content` 所需的规范化 JSON。
    #[must_use]
    pub fn to_core_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_string())
    }
}

/// 订阅核心定向发布的 `PluginConfigRead`，成功后热更新共享配置句柄。
#[must_use]
pub fn subscribe_config_read(
    events: &EventBus,
    plugin_id: &str,
    config: AdvancementConfigHandle,
) -> SubscriptionId {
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
                    target: "qexed_advancement",
                    "core config read failed for `{}`: {err}; keeping current config", event.name
                );
                return;
            }
            match event.content.as_deref() {
                None => {
                    *config.write().unwrap_or_else(|e| e.into_inner()) = AdvancementConfig::default();
                }
                Some(json) => match AdvancementConfig::from_core_json(json) {
                    Ok(parsed) => {
                        *config.write().unwrap_or_else(|e| e.into_inner()) = parsed;
                    }
                    Err(err) => {
                        log::warn!(target: "qexed_advancement", "{err}; keeping current config");
                    }
                },
            }
        },
    )
}

/// 向核心发布 `PluginConfigSave`，由核心负责 TOML 转换与原子写盘。
pub fn publish_config_save(events: &EventBus, plugin_id: &str, config: &AdvancementConfig) {
    let mut event = PluginConfigSave {
        plugin_id: plugin_id.to_string(),
        name: CONFIG_NAME.to_string(),
        content: config.to_core_json(),
    };
    events.publish(&mut event);
}
