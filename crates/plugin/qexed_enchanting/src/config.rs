//! `qexed_enchanting` 配置与核心 `PluginConfigRead` 事件订阅。
//!
//! 配置架构遵循核心约定：**配置文件 I/O 与 TOML 解析完全由核心 `PluginConfigHost` 负责**，
//! 核心经 [`qexed_kernel::PluginConfigRead`] 定向推送规范化 JSON，本插件仅经
//! `serde_json` 反序列化；需要保存时发布 [`qexed_kernel::PluginConfigSave`]。
//! 本 crate 不依赖 `toml` / `toml_edit` / `qexed_toml`，也不直接读写配置文件。

use std::sync::{Arc, RwLock};

use qexed_config::Config;
use qexed_kernel::{EventBus, EventPriority, PluginConfigRead, PluginConfigSave, SubscriptionId};
use serde::{Deserialize, Serialize};

/// 内嵌默认配置文本（仅作文档/默认值参考，不由本插件解析）。
pub const DEFAULT_CONFIG_TOML: &str = include_str!("../config/enchanting.toml");
/// 配置文件名（不含 `.toml`），与 `PluginConfigRead::name` 一致。
pub const CONFIG_NAME: &str = "enchanting";
/// 26.4.1 `EnchantingTableBlock` 书架权重上限。
pub const VANILLA_MAX_BOOKSHELVES: i32 = 15;

/// 核心配置事件热更新的共享配置句柄。
pub type ConfigHandle = Arc<RwLock<EnchantingConfig>>;

/// `qexed_enchanting` 配置（所有字段可选，缺省与 `config/enchanting.toml` 一致）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EnchantingConfig {
    /// 是否启用内置默认附魔台选项；`false` 时提供者的三档选项为空（第三方顶替不受影响）。
    pub table_enabled: bool,
    /// 附魔台有效书架上限，收敛到 `0..=15`；默认 15 与 26.4.1 原版一致。
    pub max_bookshelves: i32,
}

impl Default for EnchantingConfig {
    fn default() -> Self {
        Self {
            table_enabled: true,
            max_bookshelves: VANILLA_MAX_BOOKSHELVES,
        }
    }
}

/// 向冻结的 `qexed_config` 1.0.0 声明配置 schema。
impl Config for EnchantingConfig {
    const PATH: &'static str = "config";
    const NAME: &'static str = CONFIG_NAME;
}

impl EnchantingConfig {
    /// 解析核心推送的规范化 JSON 并收敛数值到安全范围。
    pub fn from_json(input: &str) -> Result<Self, serde_json::Error> {
        let mut config: Self = serde_json::from_str(input)?;
        config.max_bookshelves = config.max_bookshelves.clamp(0, VANILLA_MAX_BOOKSHELVES);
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
            target: "qexed_enchanting",
            "core config read failed for {}: {err}; keeping current config",
            event.name
        );
        return false;
    }
    let Some(json) = event.content.as_deref() else {
        // 配置文件不存在：保留当前（默认）配置。
        return false;
    };
    match EnchantingConfig::from_json(json) {
        Ok(parsed) => {
            *config.write().unwrap_or_else(|err| err.into_inner()) = parsed;
            true
        }
        Err(err) => {
            log::warn!(
                target: "qexed_enchanting",
                "invalid config JSON: {err}; keeping current config"
            );
            false
        }
    }
}

/// 订阅核心定向发布的 `PluginConfigRead`，返回订阅 ID 供插件清理时取消。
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
pub fn publish_config_save(events: &EventBus, plugin_id: &str, config: &EnchantingConfig) {
    let mut event = PluginConfigSave {
        plugin_id: plugin_id.to_string(),
        name: CONFIG_NAME.to_string(),
        content: config.to_json(),
    };
    events.publish(&mut event);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_matches_vanilla_26_4_1() {
        let config = EnchantingConfig::default();
        assert!(config.table_enabled);
        assert_eq!(config.max_bookshelves, VANILLA_MAX_BOOKSHELVES);
        assert!(DEFAULT_CONFIG_TOML.contains("table_enabled = true"));
        assert!(DEFAULT_CONFIG_TOML.contains("max_bookshelves = 15"));
        assert_eq!(
            config.to_json(),
            r#"{"table_enabled":true,"max_bookshelves":15}"#
        );
        assert_eq!(EnchantingConfig::from_json(&config.to_json()).unwrap(), config);
        assert_eq!(EnchantingConfig::PATH, "config");
        assert_eq!(EnchantingConfig::NAME, CONFIG_NAME);
    }

    #[test]
    fn config_read_events_update_handle_and_ignore_invalid_or_foreign_events() {
        let events = EventBus::new();
        let handle: ConfigHandle = Arc::new(RwLock::new(EnchantingConfig::default()));
        let sub = subscribe_config_read(&events, crate::PLUGIN_ID, handle.clone());

        let mut foreign = PluginConfigRead {
            plugin_id: "other.plugin".into(),
            name: CONFIG_NAME.into(),
            content: Some(r#"{"max_bookshelves":0}"#.into()),
            error: None,
        };
        events.publish_to_plugin("other.plugin", &mut foreign);
        assert_eq!(handle.read().unwrap().max_bookshelves, 15);

        let mut valid = PluginConfigRead {
            plugin_id: crate::PLUGIN_ID.into(),
            name: CONFIG_NAME.into(),
            content: Some(r#"{"table_enabled":false,"max_bookshelves":7}"#.into()),
            error: None,
        };
        assert_eq!(events.publish_to_plugin(crate::PLUGIN_ID, &mut valid), 1);
        assert_eq!(
            *handle.read().unwrap(),
            EnchantingConfig {
                table_enabled: false,
                max_bookshelves: 7
            }
        );

        let bad = PluginConfigRead {
            plugin_id: crate::PLUGIN_ID.into(),
            name: CONFIG_NAME.into(),
            content: Some(r#"{"max_bookshelves":99}"#.into()),
            error: None,
        };
        assert!(apply_config_event(&handle, &bad));
        assert_eq!(handle.read().unwrap().max_bookshelves, 15);

        let malformed = PluginConfigRead {
            plugin_id: crate::PLUGIN_ID.into(),
            name: CONFIG_NAME.into(),
            content: Some("{not json".into()),
            error: None,
        };
        assert!(!apply_config_event(&handle, &malformed));
        assert_eq!(handle.read().unwrap().max_bookshelves, 15);

        assert!(events.unsubscribe(sub));
    }
}
