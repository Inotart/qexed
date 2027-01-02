//! `qexed_recipe_book` 配置与核心 `PluginConfigRead` 事件订阅。
//!
//! 遵循核心约定：TOML 文件 I/O 与解析完全由 `PluginConfigHost` 负责，
//! 本插件仅通过 [`qexed_kernel::PluginConfigRead`] 接收规范化 JSON 并用
//! `serde_json` 反序列化；不依赖 `toml` / `toml_edit` / `qexed_toml`。

use std::sync::{Arc, RwLock};

use qexed_config::Config;
use qexed_kernel::{EventBus, EventPriority, PluginConfigRead, PluginConfigSave, SubscriptionId};
use serde::{Deserialize, Serialize};

/// 内嵌默认配置文本（仅作文档/默认值参考，不由本插件解析）。
pub const DEFAULT_CONFIG_TOML: &str = include_str!("../config/recipe_book.toml");
/// 配置文件名（不含 `.toml`），与 `PluginConfigRead::name` 一致。
pub const CONFIG_NAME: &str = "recipe_book";
/// 单包显示条目上限。
pub const MAX_DISPLAY_ENTRIES_CAP: usize = 16_384;

/// 核心配置事件热更新的共享配置句柄。
pub type ConfigHandle = Arc<RwLock<RecipeBookConfig>>;

/// `qexed_recipe_book` 配置（所有字段缺省与 `config/recipe_book.toml` 一致）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecipeBookConfig {
    /// 入服时是否自动下发配方书帧。
    pub send_on_join: bool,
    /// 得到原料/首次进服时是否自动解锁配方。
    pub auto_unlock: bool,
    /// 单次 `recipe_book_add` 的显示条目上限。
    pub max_display_entries: usize,
}

impl Default for RecipeBookConfig {
    fn default() -> Self {
        Self {
            send_on_join: true,
            auto_unlock: true,
            max_display_entries: 4096,
        }
    }
}

impl Config for RecipeBookConfig {
    const PATH: &'static str = "config";
    const NAME: &'static str = CONFIG_NAME;
}

impl RecipeBookConfig {
    /// 解析核心推送的规范化 JSON 并收敛数值到安全范围。
    pub fn from_json(input: &str) -> Result<Self, serde_json::Error> {
        let mut config: Self = serde_json::from_str(input)?;
        config.max_display_entries = config.max_display_entries.min(MAX_DISPLAY_ENTRIES_CAP);
        Ok(config)
    }

    /// 序列化为 JSON 文本（供宿主/测试观测）。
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
            target: "qexed_recipe_book",
            "core config read failed for {}: {err}; keeping current config",
            event.name
        );
        return false;
    }
    let Some(json) = event.content.as_deref() else {
        return false;
    };
    match RecipeBookConfig::from_json(json) {
        Ok(parsed) => {
            *config.write().unwrap_or_else(|err| err.into_inner()) = parsed;
            true
        }
        Err(err) => {
            log::warn!(
                target: "qexed_recipe_book",
                "invalid config JSON: {err}; keeping current config"
            );
            false
        }
    }
}

/// 订阅核心定向发布的 `PluginConfigRead`，返回订阅 ID 供清理时取消。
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

/// 向核心发布 `PluginConfigSave`，由核心将 JSON 转为 TOML 并原子写盘。
pub fn publish_config_save(events: &EventBus, plugin_id: &str, config: &RecipeBookConfig) {
    let mut event = PluginConfigSave {
        plugin_id: plugin_id.to_string(),
        name: CONFIG_NAME.to_string(),
        content: config.to_json(),
    };
    events.publish(&mut event);
}
