//! `qexed_pvp`：默认内建 MIT 战斗插件（MC Wiki 核实的多版本战斗机制 + 可替换 `PvpHook`）。
//!
//! - 严格版本枚举 [`CombatVersion`]（默认 `Now` = 26.4.1），覆盖
//!   `Now` / `1.9` / `1.8` / `Beta 1.8` / `Indev`；
//!   **不接受自定义公式字符串或未知版本**：未知版本为非法配置，返回含合法取值列表的错误并安全回退 `Now`；
//! - [`CombatEngine`] 与自由函数提供纯函数战斗计算（冷却、伤害、暴击、横扫、击退、格挡、护甲/抗性/吸收）；
//! - [`PvpHookRegistry`] 提供与 `qexed_brand` / `qexed_xp` 一致的默认/兜底顶替语义。
//!
//! 详细公式、配置语义、版本差异表、边界与接线说明见 `crates/plugin/qexed_pvp/README.md`。

pub mod combat;
pub mod config;
pub mod hook;
pub mod plugin;
pub mod version;

pub use combat::{
    ARMOR_PROTECTION_DIVIDER, AttackDamage, BASE_ARMOR_TOUGHNESS, CombatEngine,
    CRITICAL_MULTIPLIER, DamageEffects, DamageKind, DamageType, DEFAULT_ATTACK_SPEED,
    LEGACY_FIXED_KNOCKBACK, LEGACY_SWORD_BLOCK_MULTIPLIER, MAX_ARMOR_ATTRIBUTE,
    MAX_ARMOR_TOUGHNESS, MAX_ATTACK_SPEED, NOW_STRONG_ATTACK_THRESHOLD,
    SHIELD_ACTIVATION_TICKS, SHIELD_DISABLE_TICKS, SPRINT_KNOCKBACK_BONUS, TICKS_PER_SECOND,
    V19_STRONG_ATTACK_THRESHOLD, ArmorEnchantments, attack_cooldown_ticks, attack_damage,
    attack_damage_with_charge, block_damage, can_attack, can_special_attack, final_damage,
    knockback, shield_disable_ticks,
};
pub use config::{
    CONFIG_NAME, DEFAULT_CONFIG_TOML, ConfigError, PvpConfig, PvpConfigHandle, publish_config_save,
    subscribe_config_read,
};
pub use hook::{DefaultPvpHook, PvpHook, PvpHookRegistry};
pub use plugin::QexedPvpPlugin;
pub use version::{CombatVersion, UnknownCombatVersion};

/// 插件 id（与 `plugin.toml` 一致）。
pub const PLUGIN_ID: &str = "qexed.pvp";
