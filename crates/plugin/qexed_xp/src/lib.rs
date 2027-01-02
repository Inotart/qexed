//! `qexed_xp`：默认内建 MIT 经验插件（MC Wiki 核实公式 + 可替换 `XpHook`）。
//!
//! - 三套 Wiki 核实公式：[`BuiltinFormula::Now`]（14w02a+，26.4.1 原版）、
//!   [`BuiltinFormula::V131`]（1.3.1–1.8）、[`BuiltinFormula::Beta18`]（Beta 1.8–1.3.1）；
//! - `empirical_formula` 仅精确识别三个字面值，其他值一律为 Label 公式，
//!   交由第三方 [`XpHook`] 实现；未替代时如实回退 `Now` 并告警；
//! - [`XpHookRegistry`] 提供与 `qexed_brand` 一致的默认/兜底顶替语义。
//!
//! 详细公式、配置语义与接线说明见 `crates/plugin/qexed_xp/README.md`。

pub mod config;
pub mod formula;
pub mod hook;
pub mod plugin;

pub use config::{
    BuiltinFormula, CONFIG_NAME, DEFAULT_CONFIG_TOML, FORMULA_1_3_1, FORMULA_BETA_1_8, FORMULA_NOW,
    FormulaResolution, FormulaSpec, XpConfig, publish_config_save, subscribe_config_read,
};
pub use formula::{
    JE_MAX_LEVEL_BEFORE_NEEDED_OVERFLOW, JE_WIKI_BAR_DISAPPEAR_LEVEL, VANILLA_MAX_TOTAL_EXPERIENCE,
    XpState, default_add_experience, default_add_experience_with_cap,
    default_give_experience_levels_with_cap, default_state_for_total,
};
pub use hook::{DefaultXpHook, XpHook, XpHookRegistry};
pub use plugin::QexedXpPlugin;

/// 插件 id（与 `plugin.toml` 一致）。
pub const PLUGIN_ID: &str = "qexed.xp";
