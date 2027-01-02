//! `qexed_time` 配置模型与核心配置事件接入。
//!
//! 配置文件 I/O 与 TOML 解析完全由核心独占：核心经 [`qexed_kernel::PluginConfigRead`]
//! 定向推送规范化 JSON，本插件仅用 `serde_json` 消费；保存时发布
//! [`qexed_kernel::PluginConfigSave`]（JSON 文本）。
//! `qexed_config::Config` 1.0.0 冻结仅用于声明配置路径/名称元数据，不读盘、不依赖 TOML 库。

use std::sync::{Arc, RwLock};

use qexed_config::Config as QexedConfig;
use qexed_kernel::{EventBus, EventPriority, PluginConfigRead, PluginConfigSave, SubscriptionId};
use serde::{Deserialize, Serialize};

use crate::clock::{DEFAULT_TICK_RATE, normalize_tick_rate};
use crate::hook::TimeService;

/// 配置目录（相对插件根，供核心定位；本插件不直接访问）。
pub const CONFIG_PATH: &str = "plugins/qexed.time/config";
/// 配置文件名（不含 `.toml`），与 `PluginConfigRead::name` 一致。
pub const CONFIG_NAME: &str = "time";

/// 核心配置事件热更新的共享配置句柄。
pub type TimeConfigHandle = Arc<RwLock<TimeConfig>>;

/// `time.toml` 规范化 JSON 视图（所有字段均可省略，缺省即原版语义）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TimeConfig {
    /// 初始 `game_time`（tick），仅在插件 `on_register` 时应用到时钟；
    /// 运行期热更新不会重置当前世界时间。
    pub game_time: i64,
    /// 26.4.1 `ClockNetworkState.rate`（默认 `1.0`；非有限/非正值回退 `1.0`，上限 100.0）。
    pub tick_rate: f32,
    /// `doDaylightCycle` gamerule：是否自然推进时间（默认 `true`）。
    pub advance_time: bool,
}

impl Default for TimeConfig {
    fn default() -> Self {
        Self {
            game_time: 0,
            tick_rate: DEFAULT_TICK_RATE,
            advance_time: true,
        }
    }
}

impl QexedConfig for TimeConfig {
    const PATH: &'static str = CONFIG_PATH;
    const NAME: &'static str = CONFIG_NAME;
}

/// 配置 JSON 解析错误（核心已完成 TOML → JSON 转换）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    /// 规范化 JSON 语法或字段类型错误。
    Json(String),
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Json(err) => write!(f, "invalid time config JSON: {err}"),
        }
    }
}

impl std::error::Error for ConfigError {}

impl TimeConfig {
    /// 消费核心推送的规范化 JSON 并安全规范化（越界值降级，绝不 panic）。
    pub fn from_core_json(input: &str) -> Result<Self, ConfigError> {
        let raw: Self = serde_json::from_str(input).map_err(|err| ConfigError::Json(err.to_string()))?;
        Ok(raw.normalized())
    }

    /// 生成核心 `PluginConfigSave.content` 所需的规范化 JSON。
    #[must_use]
    pub fn to_core_json(&self) -> String {
        serde_json::to_string(&self.normalized()).unwrap_or_else(|_| "{}".to_string())
    }

    /// 安全规范化：`game_time >= 0`，`tick_rate` 落在 `(0, 100]`。
    #[must_use]
    pub fn normalized(&self) -> Self {
        Self {
            game_time: self.game_time.max(0),
            tick_rate: normalize_tick_rate(self.tick_rate),
            advance_time: self.advance_time,
        }
    }
}

/// 把配置中的运行期参数（速率 / gamerule）应用到时间服务，不重置当前世界时间。
pub fn apply_runtime_config(service: &TimeService, config: &TimeConfig) {
    service.set_tick_rate(config.tick_rate);
    service.set_advance_time(config.advance_time);
}

/// 处理核心定向推送的 `PluginConfigRead`；非法 JSON 或读取失败时告警并保留先前配置。
pub fn handle_config_read(
    event: &PluginConfigRead,
    expected_name: &str,
    config: &TimeConfigHandle,
    service: &TimeService,
) {
    if event.name != expected_name {
        return;
    }
    if let Some(err) = &event.error {
        log::warn!(
            target: "qexed_time",
            "core config read failed for `{}`: {err}; keeping current config", event.name
        );
        return;
    }
    let next = match event.content.as_deref() {
        None => TimeConfig::default(),
        Some(json) => match TimeConfig::from_core_json(json) {
            Ok(parsed) => parsed,
            Err(err) => {
                log::warn!(target: "qexed_time", "{err}; keeping current config");
                return;
            }
        },
    };
    *config.write().unwrap_or_else(|err| err.into_inner()) = next.clone();
    apply_runtime_config(service, &next);
}

/// 订阅核心定向发布的 `PluginConfigRead`，成功后即时热更新共享配置与时间服务。
#[must_use]
pub fn subscribe_config_read(
    events: &EventBus,
    plugin_id: &str,
    config: TimeConfigHandle,
    service: TimeService,
) -> SubscriptionId {
    events.subscribe_for_plugin::<PluginConfigRead, _>(
        plugin_id.to_string(),
        EventPriority::Normal,
        move |event| handle_config_read(event, CONFIG_NAME, &config, &service),
    )
}

/// 向核心发布 `PluginConfigSave`，由核心负责 TOML 转换与原子写盘。
pub fn publish_config_save(events: &EventBus, plugin_id: &str, config: &TimeConfig) {
    let mut event = PluginConfigSave {
        plugin_id: plugin_id.to_string(),
        name: CONFIG_NAME.to_string(),
        content: config.to_core_json(),
    };
    events.publish(&mut event);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_json_roundtrip_and_normalization() {
        assert_eq!(TimeConfig::default(), TimeConfig {
            game_time: 0,
            tick_rate: 1.0,
            advance_time: true
        });
        let cfg = TimeConfig::from_core_json(
            r#"{"game_time":-5,"tick_rate":2.5,"advance_time":false}"#,
        )
        .unwrap();
        assert_eq!(cfg, TimeConfig {
            game_time: 0,
            tick_rate: 2.5,
            advance_time: false
        });
        assert!(TimeConfig::from_core_json(r#"{"tick_rate":"bad"}"#).is_err());
        assert_eq!(TimeConfig::from_core_json("{}").unwrap(), TimeConfig::default());
        assert!(cfg.to_core_json().contains("\"tick_rate\":2.5"));
    }
}
