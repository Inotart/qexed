//! `qexed_title` 配置与核心 `PluginConfigRead` 事件接入。
//!
//! 配置由核心 `PluginConfigHost` 独占解析 TOML 并定向推送规范化 JSON；
//! 本 crate 仅用 `serde_json` 消费，不依赖 `toml` / `toml_edit` / `qexed_toml`，
//! 不直接读写配置文件；`qexed_config` 1.0.0 仅用于声明配置路径/名称元数据。

use std::sync::{Arc, RwLock};

use qexed_config::Config as QexedConfig;
use qexed_kernel::{EventBus, EventPriority, PluginConfigRead, PluginConfigSave, SubscriptionId};
use qexed_sdk_core::{CoreSdk, ServerCommand};
use serde::{Deserialize, Serialize};

use crate::command::COMMAND_NAME;
use crate::service::TitleService;
use crate::title::TitleTimes;

/// 配置目录（相对插件根，供核心定位；本插件不直接访问）。
pub const CONFIG_PATH: &str = "plugins/qexed.title/config";
/// 配置文件名（不含 `.toml`），与 `PluginConfigRead::name` 一致。
pub const CONFIG_NAME: &str = "title";
/// 默认配置 JSON 文档（核心解析 TOML 后推送等价 JSON）。
pub const DEFAULT_CONFIG_JSON: &str =
    r#"{"default_fade_in":10,"default_stay":70,"default_fade_out":20,"enable_title_command":true}"#;

/// 核心配置事件热更新的共享配置句柄。
pub type ConfigHandle = Arc<RwLock<TitleConfig>>;

/// `title.toml` 规范化 JSON 视图（所有字段均可省略，缺省即原版语义）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TitleConfig {
    /// 默认淡入 tick（原版 `10`）。
    pub default_fade_in: i32,
    /// 默认停留 tick（原版 `70`）。
    pub default_stay: i32,
    /// 默认淡出 tick（原版 `20`）。
    pub default_fade_out: i32,
    /// 是否通过 `CoreSdk::register_server_command` 注册 `/title` 服务端命令。
    pub enable_title_command: bool,
}

impl Default for TitleConfig {
    fn default() -> Self {
        Self {
            default_fade_in: TitleTimes::VANILLA.fade_in,
            default_stay: TitleTimes::VANILLA.stay,
            default_fade_out: TitleTimes::VANILLA.fade_out,
            enable_title_command: true,
        }
    }
}

impl QexedConfig for TitleConfig {
    const PATH: &'static str = CONFIG_PATH;
    const NAME: &'static str = CONFIG_NAME;
}

impl TitleConfig {
    /// 消费核心推送的规范化 JSON 并安全规范化（越界值收敛，绝不 panic）。
    pub fn from_core_json(input: &str) -> Result<Self, serde_json::Error> {
        let parsed: Self = serde_json::from_str(input)?;
        Ok(parsed.normalized())
    }

    /// 生成核心 `PluginConfigSave.content` 所需的规范化 JSON。
    #[must_use]
    pub fn to_core_json(&self) -> String {
        serde_json::to_string(&self.normalized()).unwrap_or_else(|_| DEFAULT_CONFIG_JSON.to_string())
    }

    /// 收敛到合法时长区间（非负且总和不超过 `i32::MAX`）。
    #[must_use]
    pub fn normalized(&self) -> Self {
        let fade_in = self.default_fade_in.clamp(0, i32::MAX);
        let mut fade_out = self.default_fade_out.clamp(0, i32::MAX);
        let mut stay = self.default_stay.clamp(0, i32::MAX);
        let budget = i64::from(i32::MAX) - i64::from(fade_in) - i64::from(fade_out);
        if budget < 0 {
            fade_out = (i64::from(i32::MAX) - i64::from(fade_in)).max(0) as i32;
            stay = 0;
        } else {
            stay = stay.min(budget as i32);
        }
        Self {
            default_fade_in: fade_in,
            default_stay: stay,
            default_fade_out: fade_out,
            enable_title_command: self.enable_title_command,
        }
    }

    /// 当前默认标题时长。
    #[must_use]
    pub fn times(&self) -> TitleTimes {
        TitleTimes::new(
            self.default_fade_in,
            self.default_stay,
            self.default_fade_out,
        )
        .unwrap_or(TitleTimes::VANILLA)
    }
}

/// 把配置中的默认时长应用到标题服务（不清除正在显示的标题）。
pub fn apply_runtime_config(service: &TitleService, config: &TitleConfig) {
    service.set_default_times(config.times());
}

/// 处理单条核心 `PluginConfigRead` 事件；非法 JSON 或读取失败时告警并保留先前配置。
/// 返回是否成功应用了新配置。
pub fn handle_config_read(
    event: &PluginConfigRead,
    expected_name: &str,
    config: &ConfigHandle,
    service: &TitleService,
    core: &CoreSdk,
    plugin_id: &str,
    make_command: &dyn Fn() -> ServerCommand,
) -> bool {
    if event.name != expected_name {
        return false;
    }
    if let Some(err) = &event.error {
        log::warn!(
            target: "qexed_title",
            "core config read failed for `{}`: {err}; keeping current config", event.name
        );
        return false;
    }
    let Some(json) = event.content.as_deref() else {
        return false;
    };
    let next = match TitleConfig::from_core_json(json) {
        Ok(parsed) => parsed,
        Err(err) => {
            log::warn!(target: "qexed_title", "{err}; keeping current config");
            return false;
        }
    };
    let previous = config.read().unwrap_or_else(|err| err.into_inner()).clone();
    *config.write().unwrap_or_else(|err| err.into_inner()) = next.clone();
    service.set_config(next.clone());
    let pid = qexed_kernel::PluginId::new(plugin_id);
    if next.enable_title_command && !previous.enable_title_command {
        let _ = core.register_server_command(&pid, make_command());
    } else if !next.enable_title_command && previous.enable_title_command {
        core.unregister_server_command(&pid, COMMAND_NAME);
    }
    true
}

/// 订阅核心定向发布的 `PluginConfigRead`，成功后即时热更新共享配置与标题服务。
#[must_use]
pub fn subscribe_config_read(
    events: &EventBus,
    plugin_id: &str,
    config: ConfigHandle,
    service: TitleService,
    core: CoreSdk,
    make_command: Arc<dyn Fn() -> ServerCommand + Send + Sync>,
) -> SubscriptionId {
    let target = plugin_id.to_string();
    events.subscribe_for_plugin::<PluginConfigRead, _>(
        plugin_id.to_string(),
        EventPriority::Normal,
        move |event| {
            if event.plugin_id != target {
                return;
            }
            handle_config_read(
                event,
                CONFIG_NAME,
                &config,
                &service,
                &core,
                &target,
                make_command.as_ref(),
            );
        },
    )
}

/// 向核心发布 `PluginConfigSave`，由核心负责 TOML 转换与原子写盘。
pub fn publish_config_save(events: &EventBus, plugin_id: &str, config: &TitleConfig) {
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
        assert_eq!(
            TitleConfig::default(),
            TitleConfig {
                default_fade_in: 10,
                default_stay: 70,
                default_fade_out: 20,
                enable_title_command: true,
            }
        );
        let cfg = TitleConfig::from_core_json(
            r#"{"default_fade_in":-5,"default_stay":3,"default_fade_out":7,"enable_title_command":false}"#,
        )
        .unwrap();
        assert_eq!(cfg.times(), TitleTimes::new(0, 3, 7).unwrap());
        assert!(!cfg.enable_title_command);
        assert!(cfg.to_core_json().contains("\"enable_title_command\":false"));
        assert_eq!(TitleConfig::from_core_json("{}").unwrap(), TitleConfig::default());
        assert!(TitleConfig::from_core_json(r#"{"default_stay":"bad"}"#).is_err());
    }

    #[test]
    fn normalizes_overflowing_sum() {
        let cfg = TitleConfig {
            default_fade_in: i32::MAX,
            default_stay: i32::MAX,
            default_fade_out: i32::MAX,
            enable_title_command: true,
        }
        .normalized();
        assert!(cfg.times().valid());
        assert_eq!(cfg.default_fade_in, i32::MAX);
        assert_eq!(cfg.default_stay, 0);
        assert_eq!(cfg.default_fade_out, 0);
    }
}
