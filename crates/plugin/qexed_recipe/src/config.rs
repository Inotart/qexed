//! `qexed_recipe` 配置与核心 `PluginConfigRead` 事件订阅。
//!
//! 遵循核心配置架构：配置文件 I/O 与 TOML 解析完全由核心 `PluginConfigHost` 负责，
//! 核心经 [`qexed_kernel::PluginConfigRead`] 推送规范化 JSON，本插件仅经 `serde_json`
//! 反序列化；本 crate 不依赖 `toml` / `toml_edit` / `qexed_toml`，`qexed_config` 1.0.0
//! 冻结仅用于 `Config` 元数据声明。

use std::sync::{Arc, RwLock};

use qexed_config::Config;
use qexed_kernel::{EventBus, EventPriority, PluginConfigRead, PluginConfigSave, SubscriptionId};
use serde::{Deserialize, Serialize};

/// 内嵌默认配置文本（仅作文档/默认值参考，不由本插件解析）。
pub const DEFAULT_CONFIG_TOML: &str = include_str!("../config/recipe.toml");
/// 配置文件名（不含 `.toml`），与 `PluginConfigRead::name` 一致。
pub const CONFIG_NAME: &str = "recipe";

pub type ConfigHandle = Arc<RwLock<RecipeConfig>>;

/// 核心配置事件热更新的共享配置句柄。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecipeConfig {
    /// 是否启用编译期静态 26.4.1 原版配方底层。
    pub vanilla_enabled: bool,
    /// 是否启用运行期 JSON 层增补/覆盖。
    pub json_layer_enabled: bool,
    /// 是否按 779 `Registry`（`data/779/items.tsv`）严格校验物品 ID。
    pub strict_item_validation: bool,
}

impl Default for RecipeConfig {
    fn default() -> Self {
        Self {
            vanilla_enabled: true,
            json_layer_enabled: true,
            strict_item_validation: true,
        }
    }
}

impl Config for RecipeConfig {
    const PATH: &'static str = "config";
    const NAME: &'static str = CONFIG_NAME;
}

impl RecipeConfig {
    pub fn from_json(input: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(input)
    }

    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_string())
    }
}

/// 处理单条核心 `PluginConfigRead` 事件；仅接受本插件、本配置名的成功事件。
pub fn apply_config_event(config: &ConfigHandle, event: &PluginConfigRead) -> bool {
    if event.plugin_id != crate::PLUGIN_ID || event.name != CONFIG_NAME {
        return false;
    }
    if let Some(err) = &event.error {
        log::warn!(
            target: "qexed_recipe",
            "core config read failed for {}: {err}; keeping current config",
            event.name
        );
        return false;
    }
    let Some(json) = event.content.as_deref() else {
        return false;
    };
    match RecipeConfig::from_json(json) {
        Ok(parsed) => {
            *config.write().unwrap_or_else(|err| err.into_inner()) = parsed;
            true
        }
        Err(err) => {
            log::warn!(
                target: "qexed_recipe",
                "invalid config JSON: {err}; keeping current config"
            );
            false
        }
    }
}

#[must_use]
pub fn subscribe_config_read(
    events: &EventBus,
    plugin_id: &str,
    config: ConfigHandle,
) -> SubscriptionId {
    let target = plugin_id.to_string();
    events.subscribe_for_plugin::<PluginConfigRead, _>(
        plugin_id.to_string(),
        EventPriority::Normal,
        move |event| {
            if event.plugin_id != target {
                return;
            }
            apply_config_event(&config, event);
        },
    )
}

pub fn publish_config_save(events: &EventBus, plugin_id: &str, config: &RecipeConfig) {
    let mut event = PluginConfigSave {
        plugin_id: plugin_id.to_string(),
        name: CONFIG_NAME.to_string(),
        content: config.to_json(),
    };
    events.publish(&mut event);
}
