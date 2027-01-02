//! `qexed_pvp` 配置与 `combat_version` 严格校验。
//!
//! 配置架构遵循核心约定：**配置文件 I/O 与 TOML 解析完全由核心 `PluginConfigHost` 负责**，
//! 核心经 [`qexed_kernel::PluginConfigRead`] 定向推送规范化 JSON，本插件仅经
//! `serde_json` 反序列化；保存时发布 [`qexed_kernel::PluginConfigSave`]（JSON 文本）。
//! 本 crate 只依赖冻结的 `qexed_config` 1.0.0 公开 API 声明配置 schema，
//! 不直接依赖任何 TOML 解析库，也不直接读写配置文件。
//!
//! **战斗系统只接受明确支持的版本枚举**：不存在「未知值作为标签交由第三方实现」的路径；
//! 未知版本一律是非法配置，返回 [`ConfigError::UnknownCombatVersion`]（含合法取值列表），
//! 并在事件处理中 `log::warn!` 后安全回退默认 [`CombatVersion::Now`]。

use std::fmt;
use std::sync::{Arc, RwLock};

use qexed_config::Config;
use qexed_kernel::{EventBus, EventPriority, PluginConfigRead, PluginConfigSave};
use serde::{Deserialize, Serialize};

use crate::version::{CombatVersion, UnknownCombatVersion};

/// 内嵌默认配置文本（仅作文档/默认语义参考，不由本插件解析）。
pub const DEFAULT_CONFIG_TOML: &str = include_str!("../config/pvp.toml");

/// 配置文件名（不含 `.toml`），与 `config/pvp.toml` 及 `PluginConfigRead::name` 一致。
pub const CONFIG_NAME: &str = "pvp";

/// 核心配置事件热更新的共享配置句柄。
pub type PvpConfigHandle = Arc<RwLock<PvpConfig>>;

/// 核心配置事件解析后的 `pvp.toml` 强类型视图（全部字段可选，缺省与内嵌默认一致）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PvpConfig {
    /// 战斗版本键；仅接受 [`CombatVersion::VALID_KEYS`]，默认 `"Now"`（26.4.1）。
    pub combat_version: String,
    /// 是否启用 1.9+ 横扫伤害（Sweeping Edge）；默认 `true`。
    pub enable_sweeping: bool,
    /// 是否启用 1.9+ 正面盾牌格挡；默认 `true`。
    pub enable_shield: bool,
    /// 是否启用跳落/空中暴击；默认 `true`。
    pub enable_critical: bool,
    /// 旧战斗点击即攻击：为 `true` 时跳过冷却门控；默认 `false`。
    pub legacy_click_attack: bool,
}

impl Default for PvpConfig {
    fn default() -> Self {
        Self {
            combat_version: CombatVersion::DEFAULT_KEY.to_string(),
            enable_sweeping: true,
            enable_shield: true,
            enable_critical: true,
            legacy_click_attack: false,
        }
    }
}

/// 向冻结的 `qexed_config` 1.0.0 声明配置 schema：`<插件根>/config/pvp.toml`。
impl Config for PvpConfig {
    const PATH: &'static str = "config";
    const NAME: &'static str = CONFIG_NAME;
}

/// 配置 JSON 解析/校验错误（核心已完成 TOML → JSON 转换）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    /// 规范化 JSON 语法或字段类型错误。
    Json(String),
    /// `combat_version` 不在明确支持的版本枚举中（错误信息包含全部合法取值）。
    UnknownCombatVersion(UnknownCombatVersion),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(err) => write!(f, "invalid pvp config JSON: {err}"),
            Self::UnknownCombatVersion(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for ConfigError {}

impl PvpConfig {
    /// 从核心推送的规范化 JSON 解析并**严格校验**配置。
    ///
    /// 未知 `combat_version` 返回 [`ConfigError::UnknownCombatVersion`]，绝不视为可接受的标签。
    pub fn from_json(input: &str) -> Result<Self, ConfigError> {
        let config: Self =
            serde_json::from_str(input).map_err(|err| ConfigError::Json(err.to_string()))?;
        CombatVersion::parse(&config.combat_version)
            .map_err(ConfigError::UnknownCombatVersion)?;
        Ok(config)
    }

    /// 序列化为 JSON 文本，供 [`PluginConfigSave`] 发布给核心保存。
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| Self::default_json())
    }

    /// 默认配置的 JSON 文本。
    #[must_use]
    pub fn default_json() -> String {
        serde_json::to_string(&Self::default()).unwrap_or_else(|_| "{}".to_string())
    }

    /// 严格解析 `combat_version`；未知值返回含合法列表的错误。
    pub fn combat_version(&self) -> Result<CombatVersion, UnknownCombatVersion> {
        CombatVersion::parse(&self.combat_version)
    }

    /// 实际生效的版本：合法时返回对应枚举，非法时记录 `log::warn!` 并安全回退默认 `Now`。
    #[must_use]
    pub fn effective_version(&self) -> CombatVersion {
        match self.combat_version() {
            Ok(version) => version,
            Err(err) => {
                log::warn!(target: "qexed_pvp", "{err}; falling back to default `Now`");
                CombatVersion::Now
            }
        }
    }
}

/// 订阅核心定向发布的 `PluginConfigRead`（仅处理本插件的 `config/pvp.toml`），
/// 解析成功后即时更新共享配置句柄；解析失败记录 `log::warn!` 并保留当前配置
/// （初始化时默认配置即 `Now`，即安全回退默认 `Now`）。
#[must_use]
pub fn subscribe_config_read(
    events: &EventBus,
    plugin_id: &str,
    config: Arc<RwLock<PvpConfig>>,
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
                log::warn!(target: "qexed_pvp", "core config read failed for {}: {err}; keeping current config", event.name);
                return;
            }
            let Some(json) = event.content.as_deref() else {
                // 文件不存在：保留内嵌默认配置（Now）。
                return;
            };
            match PvpConfig::from_json(json) {
                Ok(parsed) => {
                    *config.write().unwrap_or_else(|err| err.into_inner()) = parsed;
                }
                Err(err) => {
                    log::warn!(target: "qexed_pvp", "{err}; keeping current config (default `Now` if none was loaded)");
                }
            }
        },
    )
}

/// 向核心发布 `PluginConfigSave`，由核心将 JSON 转为 TOML 并原子写盘，
/// 随后核心会定向发布 `PluginConfigRead` 回执。
pub fn publish_config_save(events: &EventBus, plugin_id: &str, config: &PvpConfig) {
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
    fn embedded_default_doc_matches_default_config() {
        let config = PvpConfig::default();
        assert!(DEFAULT_CONFIG_TOML.contains("combat_version = \"Now\""));
        assert_eq!(config.combat_version, "Now");
        assert!(config.enable_sweeping);
        assert!(config.enable_shield);
        assert!(config.enable_critical);
        assert!(!config.legacy_click_attack);
        assert_eq!(PvpConfig::from_json(&config.to_json()), Ok(config.clone()));
        assert_eq!(config.combat_version(), Ok(CombatVersion::Now));
        assert_eq!(PvpConfig::PATH, "config");
        assert_eq!(PvpConfig::NAME, "pvp");
    }

    #[test]
    fn unknown_version_is_illegal_config_with_valid_keys_error() {
        for bad in ["now", "NOW", "1.9.1", "1.8.9", "beta 1.8", "Alpha", "Custom", ""] {
            let json = format!(r#"{{"combat_version":"{bad}"}}"#);
            let err = PvpConfig::from_json(&json).unwrap_err();
            assert_eq!(
                err,
                ConfigError::UnknownCombatVersion(UnknownCombatVersion {
                    input: bad.to_string()
                })
            );
            assert!(err.to_string().contains(&UnknownCombatVersion::valid_keys_list()));
            let raw = PvpConfig {
                combat_version: bad.to_string(),
                ..PvpConfig::default()
            };
            assert_eq!(raw.effective_version(), CombatVersion::Now);
        }
    }

    #[test]
    fn config_read_event_updates_shared_config_and_ignores_others() {
        let events = EventBus::new();
        let shared = Arc::new(RwLock::new(PvpConfig::default()));
        let sub = subscribe_config_read(&events, "qexed.pvp", shared.clone());

        let mut other = PluginConfigRead {
            plugin_id: "other.plugin".to_string(),
            name: CONFIG_NAME.to_string(),
            content: Some(r#"{"combat_version":"1.8"}"#.to_string()),
            error: None,
        };
        events.publish_to_plugin("other.plugin", &mut other);
        assert_eq!(shared.read().unwrap().combat_version, "Now");

        let mut wrong_name = PluginConfigRead {
            plugin_id: "qexed.pvp".to_string(),
            name: "other".to_string(),
            content: Some(r#"{"combat_version":"1.8"}"#.to_string()),
            error: None,
        };
        events.publish_to_plugin("qexed.pvp", &mut wrong_name);
        assert_eq!(shared.read().unwrap().combat_version, "Now");

        let mut read = PluginConfigRead {
            plugin_id: "qexed.pvp".to_string(),
            name: CONFIG_NAME.to_string(),
            content: Some(
                r#"{"combat_version":"1.8","enable_sweeping":false,"enable_shield":false,"legacy_click_attack":true}"#
                    .to_string(),
            ),
            error: None,
        };
        assert_eq!(events.publish_to_plugin("qexed.pvp", &mut read), 1);
        {
            let cfg = shared.read().unwrap();
            assert_eq!(cfg.combat_version(), Ok(CombatVersion::V18));
            assert!(!cfg.enable_sweeping);
            assert!(!cfg.enable_shield);
            assert!(cfg.legacy_click_attack);
        }

        // 非法版本不覆盖现有配置，保留上一条有效配置。
        let mut bad = PluginConfigRead {
            plugin_id: "qexed.pvp".to_string(),
            name: CONFIG_NAME.to_string(),
            content: Some(r#"{"combat_version":"CustomRPG"}"#.to_string()),
            error: None,
        };
        events.publish_to_plugin("qexed.pvp", &mut bad);
        assert_eq!(shared.read().unwrap().combat_version, "1.8");

        assert!(events.unsubscribe(sub));
    }

    #[test]
    fn config_save_event_publishes_json_for_core() {
        let events = EventBus::new();
        let seen = Arc::new(std::sync::Mutex::new(None));
        let seen_clone = seen.clone();
        let _sub = events.subscribe::<PluginConfigSave, _>(EventPriority::Normal, move |event| {
            *seen_clone.lock().unwrap_or_else(|err| err.into_inner()) =
                Some((event.plugin_id.clone(), event.name.clone(), event.content.clone()));
        });
        let config = PvpConfig {
            combat_version: "Beta 1.8".to_string(),
            ..PvpConfig::default()
        };
        publish_config_save(&events, "qexed.pvp", &config);
        let (id, name, json) = seen.lock().unwrap_or_else(|err| err.into_inner()).take().unwrap();
        assert_eq!(id, "qexed.pvp");
        assert_eq!(name, "pvp");
        assert_eq!(PvpConfig::from_json(&json), Ok(config));
    }
}
