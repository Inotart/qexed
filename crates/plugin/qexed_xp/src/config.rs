//! `qexed_xp` 配置与 `empirical_formula` 语义解析。
//!
//! 配置架构遵循核心约定：**配置文件 I/O 与 TOML 解析完全由核心 `PluginConfigHost` 负责**，
//! 核心经 [`qexed_kernel::PluginConfigRead`] 定向推送规范化 JSON，本插件仅经
//! `serde_json` 反序列化；保存时发布 [`qexed_kernel::PluginConfigSave`]（JSON 文本）。
//! 本 crate 不直接依赖任何 TOML 解析库，也不直接读写配置文件。

use std::fmt;
use std::sync::{Arc, RwLock};

use qexed_config::Config;
use qexed_kernel::{EventBus, EventPriority, PluginConfigRead, PluginConfigSave};
use serde::{Deserialize, Serialize};

/// 内嵌默认配置文本（仅作文档/默认语义参考，不由本插件解析）。
pub const DEFAULT_CONFIG_TOML: &str = include_str!("../config/xp.toml");

/// 配置文件名（不含 `.toml`），与 `config/xp.toml` 及 `PluginConfigRead::name` 一致。
pub const CONFIG_NAME: &str = "xp";

/// 内置公式字面值：`Now`（14w02a+，26.4.1）。
pub const FORMULA_NOW: &str = "Now";
/// 内置公式字面值：`1.3.1`（12w23a–14w02a）。
pub const FORMULA_1_3_1: &str = "1.3.1";
/// 内置公式字面值：`Beta 1.8`（Beta 1.8–12w23a）。
pub const FORMULA_BETA_1_8: &str = "Beta 1.8";

/// 三个由 MC Wiki 表格核实的内置经验公式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BuiltinFormula {
    /// 14w02a+，含 26.4.1 原版 `Player.getXpNeededForNextLevel`。
    Now,
    /// 1.3.1–1.8（12w23a–14w02a）。
    V131,
    /// Beta 1.8–1.3.1（12w23a 之前）。
    Beta18,
}

impl BuiltinFormula {
    /// 配置中的精确字面值（区分大小写）。
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Now => FORMULA_NOW,
            Self::V131 => FORMULA_1_3_1,
            Self::Beta18 => FORMULA_BETA_1_8,
        }
    }

    /// 对应的 Java Edition 历史版本区间。
    #[must_use]
    pub const fn versions(self) -> &'static str {
        match self {
            Self::Now => "14w02a+（含 26.4.1）",
            Self::V131 => "1.3.1–1.8（12w23a–14w02a）",
            Self::Beta18 => "Beta 1.8–1.3.1（12w23a 之前）",
        }
    }

    /// 核对公式所用的 MC Wiki 页面。
    #[must_use]
    pub const fn wiki_page(self) -> &'static str {
        match self {
            Self::Now => "https://minecraft.wiki/w/Experience",
            Self::V131 => "https://minecraft.wiki/w/Experience/Before_14w02a",
            Self::Beta18 => "https://minecraft.wiki/w/Experience/Before_12w23a",
        }
    }
}

/// `empirical_formula` 的解析结果：三个精确内置值或任意 Label。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormulaSpec {
    /// 精确匹配 `"Now"` / `"1.3.1"` / `"Beta 1.8"`（区分大小写）。
    Builtin(BuiltinFormula),
    /// 其他任何值一律视为 Label 公式：仅作标签，交由第三方 `XpHook` 实现。
    Label(String),
}

impl FormulaSpec {
    /// 按字面值解析；除三个内置字面值外，任何字符串（含空串、大小写不同）都是 Label。
    #[must_use]
    pub fn parse(value: &str) -> Self {
        match value {
            FORMULA_NOW => Self::Builtin(BuiltinFormula::Now),
            FORMULA_1_3_1 => Self::Builtin(BuiltinFormula::V131),
            FORMULA_BETA_1_8 => Self::Builtin(BuiltinFormula::Beta18),
            other => Self::Label(other.to_string()),
        }
    }

    /// 是否为 Label 公式。
    #[must_use]
    pub const fn is_label(&self) -> bool {
        matches!(self, Self::Label(_))
    }

    /// 标签文本（内置公式返回对应的规范字面值）。
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Builtin(formula) => formula.label(),
            Self::Label(label) => label.as_str(),
        }
    }
}

/// 核心配置事件解析后的 `xp.toml` 强类型视图（全部字段可选，缺省与内嵌默认一致）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct XpConfig {
    /// 经验公式字段；语义见 [`FormulaSpec`]。
    pub empirical_formula: String,
    /// `totalExperience` 上限，对齐原版 `[0, i32::MAX]` clamp（必须 > 0）。
    pub max_total_experience: i32,
    /// 对应 Wiki `keep_inventory` gamerule：死亡时保留经验（接线标志）。
    pub keep_inventory_on_death: bool,
}

impl Default for XpConfig {
    fn default() -> Self {
        Self {
            empirical_formula: FORMULA_NOW.to_string(),
            max_total_experience: i32::MAX,
            keep_inventory_on_death: false,
        }
    }
}

/// 向冻结的 `qexed_config` 1.0.0 声明配置 schema：
/// `<插件根>/config/xp.toml`（核心侧可经 `PluginConfigHost::load_with_defaults::<XpConfig>` 使用）。
impl Config for XpConfig {
    const PATH: &'static str = "config";
    const NAME: &'static str = CONFIG_NAME;
}

/// 配置 JSON 解析/校验错误（核心已完成 TOML → JSON 转换）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    /// 规范化 JSON 语法或字段类型错误。
    Json(String),
    /// `max_total_experience` 必须是正数。
    InvalidMaxTotalExperience(i32),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(err) => write!(f, "invalid xp config JSON: {err}"),
            Self::InvalidMaxTotalExperience(value) => {
                write!(f, "invalid max_total_experience {value}: must be > 0")
            }
        }
    }
}

impl std::error::Error for ConfigError {}

/// 配置解析后的公式决议（含 Label 回退的如实记录）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormulaResolution {
    /// 配置中的原始字面值。
    pub configured: String,
    /// 精确解析结果。
    pub spec: FormulaSpec,
    /// 实际兜底使用的内置公式（Label 时为 `Now`）。
    pub effective: BuiltinFormula,
    /// Label 回退告警文本；内置公式为 `None`。
    pub fallback_warning: Option<String>,
}

impl XpConfig {
    /// 从核心推送的规范化 JSON 解析并校验配置。
    pub fn from_json(input: &str) -> Result<Self, ConfigError> {
        let config: Self =
            serde_json::from_str(input).map_err(|err| ConfigError::Json(err.to_string()))?;
        if config.max_total_experience <= 0 {
            return Err(ConfigError::InvalidMaxTotalExperience(
                config.max_total_experience,
            ));
        }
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

    /// 解析 `empirical_formula`。
    #[must_use]
    pub fn formula_spec(&self) -> FormulaSpec {
        FormulaSpec::parse(&self.empirical_formula)
    }

    /// 计算实际生效的内置公式与 Label 回退说明。
    #[must_use]
    pub fn resolution(&self) -> FormulaResolution {
        match self.formula_spec() {
            FormulaSpec::Builtin(builtin) => FormulaResolution {
                configured: self.empirical_formula.clone(),
                spec: FormulaSpec::Builtin(builtin),
                effective: builtin,
                fallback_warning: None,
            },
            FormulaSpec::Label(label) => FormulaResolution {
                configured: self.empirical_formula.clone(),
                spec: FormulaSpec::Label(label.clone()),
                effective: BuiltinFormula::Now,
                fallback_warning: Some(format!(
                    "empirical_formula `{label}` is a Label formula (delegated to a third-party XpHook); \
                     without an active replacement hook qexed_xp falls back to `Now`"
                )),
            },
        }
    }
}

/// 订阅核心定向发布的 `PluginConfigRead`（仅处理本插件的 `config/xp.toml`），
/// 解析成功后即时更新共享配置句柄；返回订阅 ID 供插件清理时取消。
#[must_use]
pub fn subscribe_config_read(
    events: &EventBus,
    plugin_id: &str,
    config: Arc<RwLock<XpConfig>>,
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
                log::warn!(target: "qexed_xp", "core config read failed for {}: {err}; keeping current config", event.name);
                return;
            }
            let Some(json) = event.content.as_deref() else {
                // 文件不存在：保留内嵌默认配置。
                return;
            };
            match XpConfig::from_json(json) {
                Ok(parsed) => {
                    if let Some(warning) = parsed.resolution().fallback_warning {
                        log::warn!(target: "qexed_xp", "{warning}");
                    }
                    *config.write().unwrap_or_else(|err| err.into_inner()) = parsed;
                }
                Err(err) => {
                    log::warn!(target: "qexed_xp", "{err}; keeping current config");
                }
            }
        },
    )
}

/// 向核心发布 `PluginConfigSave`，由核心将 JSON 转为 TOML 并原子写盘，
/// 随后核心会定向发布 `PluginConfigRead` 回执。
pub fn publish_config_save(events: &EventBus, plugin_id: &str, config: &XpConfig) {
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
        let config = XpConfig::default();
        assert!(DEFAULT_CONFIG_TOML.contains("empirical_formula = \"Now\""));
        assert_eq!(config.empirical_formula, FORMULA_NOW);
        assert_eq!(config.max_total_experience, i32::MAX);
        assert!(!config.keep_inventory_on_death);
        assert_eq!(XpConfig::from_json(&config.to_json()), Ok(config.clone()));
        assert_eq!(
            config.resolution(),
            FormulaResolution {
                configured: "Now".into(),
                spec: FormulaSpec::Builtin(BuiltinFormula::Now),
                effective: BuiltinFormula::Now,
                fallback_warning: None,
            }
        );
        assert_eq!(XpConfig::PATH, "config");
        assert_eq!(XpConfig::NAME, "xp");
    }

    #[test]
    fn formula_parsing_is_case_sensitive_and_labels_never_error() {
        assert_eq!(FormulaSpec::parse("Now"), FormulaSpec::Builtin(BuiltinFormula::Now));
        assert_eq!(FormulaSpec::parse("1.3.1"), FormulaSpec::Builtin(BuiltinFormula::V131));
        assert_eq!(FormulaSpec::parse("Beta 1.8"), FormulaSpec::Builtin(BuiltinFormula::Beta18));
        for label in ["now", "NOW", "beta 1.8", "CustomRPG", "", "Now "] {
            let spec = FormulaSpec::parse(label);
            assert_eq!(spec, FormulaSpec::Label(label.to_string()));
            assert!(spec.is_label());
            let config = XpConfig {
                empirical_formula: label.to_string(),
                ..XpConfig::default()
            };
            let resolution = config.resolution();
            assert_eq!(resolution.effective, BuiltinFormula::Now);
            assert!(resolution.fallback_warning.is_some());
        }
    }

    #[test]
    fn config_rejects_non_positive_cap_and_accepts_overrides() {
        let config = XpConfig::from_json(
            r#"{"empirical_formula":"1.3.1","max_total_experience":10000,"keep_inventory_on_death":true}"#,
        )
        .unwrap();
        assert_eq!(config.max_total_experience, 10000);
        assert!(config.keep_inventory_on_death);
        assert_eq!(config.resolution().effective, BuiltinFormula::V131);

        assert_eq!(
            XpConfig::from_json(r#"{"max_total_experience":0}"#),
            Err(ConfigError::InvalidMaxTotalExperience(0))
        );
        assert!(matches!(
            XpConfig::from_json(r#"{"max_total_experience":-1}"#),
            Err(ConfigError::InvalidMaxTotalExperience(-1))
        ));
        assert_eq!(XpConfig::from_json("{}"), Ok(XpConfig::default()));
    }

    #[test]
    fn config_read_event_updates_shared_config_and_ignores_others() {
        let events = EventBus::new();
        let shared = Arc::new(RwLock::new(XpConfig::default()));
        let sub = subscribe_config_read(&events, "qexed.xp", shared.clone());

        let mut other = PluginConfigRead {
            plugin_id: "other.plugin".to_string(),
            name: CONFIG_NAME.to_string(),
            content: Some(r#"{"empirical_formula":"Beta 1.8"}"#.to_string()),
            error: None,
        };
        events.publish_to_plugin("other.plugin", &mut other);
        assert_eq!(shared.read().unwrap().empirical_formula, "Now");

        let mut wrong_name = PluginConfigRead {
            plugin_id: "qexed.xp".to_string(),
            name: "other".to_string(),
            content: Some(r#"{"empirical_formula":"Beta 1.8"}"#.to_string()),
            error: None,
        };
        events.publish_to_plugin("qexed.xp", &mut wrong_name);
        assert_eq!(shared.read().unwrap().empirical_formula, "Now");

        let mut read = PluginConfigRead {
            plugin_id: "qexed.xp".to_string(),
            name: CONFIG_NAME.to_string(),
            content: Some(
                r#"{"empirical_formula":"1.3.1","max_total_experience":5000,"keep_inventory_on_death":true}"#
                    .to_string(),
            ),
            error: None,
        };
        assert_eq!(events.publish_to_plugin("qexed.xp", &mut read), 1);
        assert_eq!(shared.read().unwrap().empirical_formula, "1.3.1");
        assert_eq!(shared.read().unwrap().max_total_experience, 5000);
        assert!(shared.read().unwrap().keep_inventory_on_death);

        // 错误内容不覆盖现有配置。
        let mut bad = PluginConfigRead {
            plugin_id: "qexed.xp".to_string(),
            name: CONFIG_NAME.to_string(),
            content: Some(r#"{"max_total_experience":0}"#.to_string()),
            error: None,
        };
        events.publish_to_plugin("qexed.xp", &mut bad);
        assert_eq!(shared.read().unwrap().max_total_experience, 5000);

        assert!(events.unsubscribe(sub));
    }

    #[test]
    fn config_save_event_publishes_json_for_core() {
        let events = EventBus::new();
        let seen = Arc::new(std::sync::Mutex::new(None));
        let seen_clone = seen.clone();
        let _sub = events.subscribe::<PluginConfigSave, _>(
            EventPriority::Normal,
            move |event| {
                *seen_clone.lock().unwrap_or_else(|err| err.into_inner()) =
                    Some((event.plugin_id.clone(), event.name.clone(), event.content.clone()));
            },
        );
        let config = XpConfig {
            empirical_formula: "CustomRPG".to_string(),
            ..XpConfig::default()
        };
        publish_config_save(&events, "qexed.xp", &config);
        let (id, name, json) = seen.lock().unwrap_or_else(|err| err.into_inner()).take().unwrap();
        assert_eq!(id, "qexed.xp");
        assert_eq!(name, "xp");
        assert_eq!(XpConfig::from_json(&json), Ok(config));
    }
}
