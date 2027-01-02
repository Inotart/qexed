//! `qexed_weather` 配置与核心 `PluginConfigRead` 事件订阅。
//!
//! 配置由核心 `PluginConfigHost` 独占解析 TOML 并定向推送规范化 JSON；
//! 本 crate 仅经 `serde_json` 反序列化，不依赖 `toml` / `toml_edit` / `qexed_toml`，
//! 不直接读写配置文件；`qexed_config` 1.0.0 仅冻结元数据（`PATH`/`NAME`）。

use std::sync::{Arc, RwLock};

use qexed_config::Config;
use qexed_kernel::{EventBus, EventPriority, PluginConfigRead, PluginConfigSave, SubscriptionId};
use serde::{Deserialize, Serialize};

/// 配置名（不含 `.toml`），与 `PluginConfigRead::name` 一致。
pub const CONFIG_NAME: &str = "weather";
/// 默认配置 JSON 文档（核心解析 TOML 后推送等价 JSON）。
pub const DEFAULT_CONFIG_JSON: &str =
    r#"{"do_weather_cycle":true,"natural_cycle":true,"thunder_chance_pct":25,"seed":2641}"#;

/// 共享运行时配置句柄。
pub type ConfigHandle = Arc<RwLock<WeatherConfig>>;

/// `qexed_weather` 配置（全部字段可选，缺省与原版 26.4.1 口径一致）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherConfig {
    /// 对应原版 `doWeatherCycle` 游戏规则；`false` 时停止自然天气倒计时。
    pub do_weather_cycle: bool,
    /// 是否允许插件自动触发自然天气（关闭后仍响应 `/weather`）。
    pub natural_cycle: bool,
    /// 自然天气转雷暴的概率百分比，收敛到 `0..=100`。
    pub thunder_chance_pct: u32,
    /// 自然天气随机切换固定种子（保证确定性，便于复现）。
    pub seed: u64,
}

impl Default for WeatherConfig {
    fn default() -> Self {
        Self {
            do_weather_cycle: true,
            natural_cycle: true,
            thunder_chance_pct: 25,
            seed: 2641,
        }
    }
}

/// 向冻结的 `qexed_config` 1.0.0 声明配置元数据。
impl Config for WeatherConfig {
    const PATH: &'static str = "config";
    const NAME: &'static str = CONFIG_NAME;
}

impl WeatherConfig {
    /// 解析核心推送的规范化 JSON 并收敛数值范围。
    pub fn from_json(input: &str) -> Result<Self, serde_json::Error> {
        let mut config: Self = serde_json::from_str(input)?;
        config.thunder_chance_pct = config.thunder_chance_pct.min(100);
        Ok(config)
    }

    /// 序列化为 JSON 文本（供保存回执/测试观测）。
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| DEFAULT_CONFIG_JSON.to_string())
    }
}

/// 处理单条核心 `PluginConfigRead` 事件；仅接受本插件、本配置名的成功事件。
pub fn apply_config_event(config: &ConfigHandle, event: &PluginConfigRead) -> bool {
    if event.plugin_id != crate::PLUGIN_ID || event.name != CONFIG_NAME {
        return false;
    }
    if let Some(err) = &event.error {
        log::warn!(
            target: "qexed_weather",
            "core config read failed for {}: {err}; keeping current config",
            event.name
        );
        return false;
    }
    let Some(json) = event.content.as_deref() else {
        // 配置文件不存在：保留当前（默认）配置。
        return false;
    };
    match WeatherConfig::from_json(json) {
        Ok(parsed) => {
            *config.write().unwrap_or_else(|err| err.into_inner()) = parsed;
            true
        }
        Err(err) => {
            log::warn!(
                target: "qexed_weather",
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
pub fn publish_config_save(events: &EventBus, plugin_id: &str, config: &WeatherConfig) {
    let mut event = PluginConfigSave {
        plugin_id: plugin_id.to_string(),
        name: CONFIG_NAME.to_string(),
        content: config.to_json(),
    };
    events.publish(&mut event);
}
