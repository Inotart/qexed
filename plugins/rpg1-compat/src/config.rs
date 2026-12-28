//! 五插件配置：内嵌默认与 `rpg1` `config.yml` 对齐，并支持从
//! `<QEXED_ROOT>/plugins/rpg1-compat/config/` 热加载覆盖。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use qexed_plugin_api::ExternalPlayer;

use crate::yaml::Yaml;

pub const CONFIG_SUBDIR: &str = "plugins/rpg1-compat/config";
pub const META_NAMESPACE_LEVEL: &str = "qexed:entity_level";
pub const META_NAMESPACE_MODEL: &str = "qexed:entity_model";
pub const META_NAMESPACE_STATS: &str = "level_stats";
pub const META_NAMESPACE_NAMEPLATE: &str = "qexed:nameplate";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compression {
    Zlib,
    Gzip,
    None,
}

#[derive(Debug, Clone)]
pub struct PyrpcConfig {
    pub compression: Compression,
    /// 除 `floodgate:netease` pyrpc 包装帧外，额外下发一份 `qexed_hudinfo` / `qexed_nameplate`
    /// 纯 JSON 通道，便于原生 779 客户端/协议注入直接消费。
    pub also_plain_channel: bool,
}

#[derive(Debug, Clone)]
pub struct PermissionConfig {
    /// UUID 或用户名白名单；`*` 表示放行（宿主 `ExternalEvent::Command` 不携带 op/权限位，
    /// 默认放行以保留可调用性，严格 op 等价需宿主在命令入口先行鉴权）。
    pub admins: Vec<String>,
}

impl PermissionConfig {
    pub fn can_admin(&self, player: &ExternalPlayer) -> bool {
        self.admins.iter().any(|entry| {
            entry == "*"
                || entry.eq_ignore_ascii_case(&player.uuid)
                || entry.eq_ignore_ascii_case(&player.username)
        })
    }
}

#[derive(Debug, Clone)]
pub struct EntityLevelConfig {
    pub default_level: i32,
    pub overrides: BTreeMap<String, i32>,
    pub persist_players: bool,
    pub meta_namespace: String,
}

impl EntityLevelConfig {
    /// 与 Java `overrideFor` 一致：先查 `minecraft:<type>`，再查简单名。
    pub fn override_for(&self, entity_type: &str) -> i32 {
        let key = entity_type.trim();
        let simple = key.rsplit(':').next().unwrap_or(key);
        self.overrides
            .get(key)
            .or_else(|| self.overrides.get(simple))
            .copied()
            .unwrap_or(self.default_level.max(1))
    }
}

#[derive(Debug, Clone)]
pub struct EntityModelConfig {
    pub cet_prefix: String,
    pub cet_separator: String,
    pub manage_visible: bool,
    #[allow(dead_code)]
    pub default_visible: bool,
    pub names: BTreeMap<String, String>,
    pub meta_namespace: String,
}

#[derive(Debug, Clone)]
pub struct HudInfoConfig {
    pub position_visible: bool,
    pub gameplay_visible: bool,
    pub gameplay_text: String,
    pub refresh_seconds: u64,
}

#[derive(Debug, Clone, Copy)]
pub struct Curve {
    pub base: f64,
    pub per_level: f64,
    pub max: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct IntCurve {
    pub base: i64,
    pub per_level: i64,
    pub max: i64,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ScaleCurve {
    pub per_level: f64,
    pub max_multiplier: f64,
}

#[derive(Debug, Clone, Default)]
pub struct MobProfile {
    pub health: Option<f64>,
    pub damage: Option<f64>,
    pub armor: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct LootDrop {
    pub item: String,
    pub min: i64,
    pub max: i64,
    pub chance: f64,
}

#[derive(Debug, Clone)]
pub struct LootBand {
    pub min_level: i64,
    pub max_level: i64,
    pub drops: Vec<LootDrop>,
}

#[derive(Debug, Clone)]
pub struct LevelStatsConfig {
    pub player_enabled: bool,
    pub player_max_health: Curve,
    pub player_attack_damage: Curve,
    pub player_hunger: IntCurve,
    pub bow_enabled: bool,
    pub bow_use_attack_attribute: bool,
    pub bow_base_attack: f64,
    pub bow_fix_stuck_arrow: bool,
    pub bow_speed_base: f64,
    pub mob_enabled: bool,
    pub mob_use_player_formula: bool,
    pub mob_health_mode: String,
    pub mob_attack_mode: String,
    pub mob_scale_hp: ScaleCurve,
    pub mob_scale_atk: ScaleCurve,
    pub mob_scale_armor: ScaleCurve,
    pub mob_armor_enabled: bool,
    pub mob_max_health: Curve,
    pub mob_attack_damage: Curve,
    pub mob_ignore_types: Vec<String>,
    pub mob_dummy_max_health: f64,
    pub mob_dummy_armor: f64,
    pub mob_custom_scale_hp: ScaleCurve,
    pub mob_custom_scale_atk: ScaleCurve,
    pub mob_custom_profiles: BTreeMap<String, MobProfile>,
    pub mob_attribute_max_health_cap: f64,
    pub exp_enabled: bool,
    pub exp_base_multiplier: f64,
    pub exp_per_level: f64,
    pub exp_max_multiplier: f64,
    pub exp_ignore_types: Vec<String>,
    pub loot_enabled: bool,
    pub loot_clear_vanilla: bool,
    pub loot_multiply_by_stack: bool,
    pub loot_tables: Vec<LootBand>,
}

#[derive(Debug, Clone)]
pub struct NameplateConfig {
    pub auto_players: bool,
    pub auto_name_enabled: bool,
    pub auto_name_interval_ticks: u64,
    pub include_players: bool,
    pub include_mobs: bool,
    #[allow(dead_code)]
    pub include_items: bool,
    pub skip_npcs: bool,
    pub format_entity: String,
    #[allow(dead_code)]
    pub format_item: String,
    pub digit_style: String,
    pub debug: bool,
    pub cet_prefix: String,
    pub cet_use_head_ui: bool,
    pub cet_ui_show_health: bool,
    pub names: BTreeMap<String, String>,
    pub refresh_seconds: u64,
    #[allow(dead_code)]
    pub hide_vanilla_name: bool,
    pub player_name_only: bool,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub entity_level: EntityLevelConfig,
    pub entity_model: EntityModelConfig,
    pub hudinfo: HudInfoConfig,
    pub level_stats: LevelStatsConfig,
    pub nameplate: NameplateConfig,
    pub permissions: PermissionConfig,
    pub pyrpc: PyrpcConfig,
}

fn curve(doc: &Yaml, path: &str, base: f64, per_level: f64, max: f64) -> Curve {
    Curve {
        base: doc.f64(&format!("{path}.base"), base),
        per_level: doc.f64(&format!("{path}.per-level"), per_level),
        max: doc.f64(&format!("{path}.max"), max),
    }
}

fn int_curve(doc: &Yaml, path: &str, base: i64, per_level: i64, max: i64) -> IntCurve {
    IntCurve {
        base: doc.int(&format!("{path}.base"), base),
        per_level: doc.int(&format!("{path}.per-level"), per_level),
        max: doc.int(&format!("{path}.max"), max),
    }
}

fn scale(doc: &Yaml, path: &str, per_level: f64, max_multiplier: f64) -> ScaleCurve {
    ScaleCurve {
        per_level: doc.f64(&format!("{path}.per-level"), per_level),
        max_multiplier: doc.f64(&format!("{path}.max-multiplier"), max_multiplier),
    }
}

fn string_map(doc: &Yaml, path: &str) -> BTreeMap<String, String> {
    doc.map_entries(path)
        .into_iter()
        .filter_map(|(k, v)| match v {
            Yaml::Scalar(s) => Some((k.to_lowercase(), s)),
            _ => None,
        })
        .collect()
}

fn int_map(doc: &Yaml, path: &str) -> BTreeMap<String, i32> {
    doc.map_entries(path)
        .into_iter()
        .filter_map(|(k, v)| match v {
            Yaml::Scalar(s) => s.trim().parse::<i32>().ok().map(|v| (k.to_lowercase(), v)),
            _ => None,
        })
        .collect()
}

fn defaults() -> Config {
    let player_max_health = Curve {
        base: 20.0,
        per_level: 2.0,
        max: 200.0,
    };
    let player_attack_damage = Curve {
        base: 1.0,
        per_level: 0.5,
        max: 50.0,
    };
    Config {
        entity_level: EntityLevelConfig {
            default_level: 1,
            overrides: BTreeMap::new(),
            persist_players: true,
            meta_namespace: META_NAMESPACE_LEVEL.into(),
        },
        entity_model: EntityModelConfig {
            cet_prefix: "@cet_".into(),
            cet_separator: "@".into(),
            manage_visible: true,
            default_visible: false,
            names: BTreeMap::new(),
            meta_namespace: META_NAMESPACE_MODEL.into(),
        },
        hudinfo: HudInfoConfig {
            position_visible: true,
            gameplay_visible: true,
            gameplay_text: "§a[阶段1] §f悬浮乐岛".into(),
            refresh_seconds: 5,
        },
        level_stats: LevelStatsConfig {
            player_enabled: false,
            player_max_health,
            player_attack_damage,
            player_hunger: IntCurve {
                base: 20,
                per_level: 1,
                max: 40,
            },
            bow_enabled: true,
            bow_use_attack_attribute: true,
            bow_base_attack: 1.0,
            bow_fix_stuck_arrow: false,
            bow_speed_base: 3.0,
            mob_enabled: true,
            mob_use_player_formula: true,
            mob_health_mode: "scale".into(),
            mob_attack_mode: "scale".into(),
            mob_scale_hp: ScaleCurve {
                per_level: 0.11,
                max_multiplier: 12.0,
            },
            mob_scale_atk: ScaleCurve {
                per_level: 0.045,
                max_multiplier: 5.0,
            },
            mob_scale_armor: ScaleCurve {
                per_level: 0.11,
                max_multiplier: 12.0,
            },
            mob_armor_enabled: true,
            mob_max_health: player_max_health,
            mob_attack_damage: player_attack_damage,
            mob_ignore_types: vec!["ARMOR_STAND".into(), "ITEM_FRAME".into()],
            mob_dummy_max_health: 99999.0,
            mob_dummy_armor: 0.0,
            mob_custom_scale_hp: ScaleCurve {
                per_level: 0.15,
                max_multiplier: 12.0,
            },
            mob_custom_scale_atk: ScaleCurve {
                per_level: 0.045,
                max_multiplier: 5.0,
            },
            mob_custom_profiles: BTreeMap::new(),
            mob_attribute_max_health_cap: 100000.0,
            exp_enabled: true,
            exp_base_multiplier: 1.0,
            exp_per_level: 0.11,
            exp_max_multiplier: 12.0,
            exp_ignore_types: vec!["ARMOR_STAND".into()],
            loot_enabled: false,
            loot_clear_vanilla: true,
            loot_multiply_by_stack: true,
            loot_tables: Vec::new(),
        },
        nameplate: NameplateConfig {
            auto_players: false,
            auto_name_enabled: true,
            auto_name_interval_ticks: 20,
            include_players: false,
            include_mobs: true,
            include_items: true,
            skip_npcs: true,
            format_entity: "[Lv.%level%]%name% %hp%/%max%".into(),
            format_item: "%name% x %amount%".into(),
            digit_style: "normal".into(),
            debug: false,
            cet_prefix: "@cet_".into(),
            cet_use_head_ui: false,
            cet_ui_show_health: true,
            names: BTreeMap::new(),
            refresh_seconds: 1,
            hide_vanilla_name: false,
            player_name_only: false,
        },
        permissions: PermissionConfig {
            admins: vec!["*".into()],
        },
        pyrpc: PyrpcConfig {
            compression: Compression::Zlib,
            also_plain_channel: true,
        },
    }
}

impl Config {
    /// 创建与 rpg1 部署配置对齐的默认配置。
    #[must_use]
    pub fn default_rpg1() -> Self {
        defaults()
    }

    /// 从 `<root>/plugins/rpg1-compat/config/` 加载配置；缺失文件或语法错误时回退默认值。
    /// 支持 `<config>/entity_level/config.yml` 与 `<config>/entity_level.yml` 两种布局。
    #[must_use]
    pub fn load(root: &Path) -> Self {
        let dir = root.join(CONFIG_SUBDIR);
        let mut cfg = defaults();
        let level = load_doc(&dir, "entity_level");
        let model = load_doc(&dir, "entity_model");
        let hud = load_doc(&dir, "hudinfo");
        let stats = load_doc(&dir, "level_stats");
        let plate = load_doc(&dir, "nameplate");
        let common = load_doc(&dir, "compat");

        if let Some(doc) = &level {
            cfg.entity_level.default_level = doc.int("default-level", 1).max(1) as i32;
            cfg.entity_level.overrides = int_map(doc, "overrides");
            cfg.entity_level.persist_players = doc.bool("persist-players", true);
        }
        if let Some(doc) = &model {
            cfg.entity_model.cet_prefix = doc.string("cet.prefix", "@cet_");
            cfg.entity_model.cet_separator = doc.string("cet.separator", "@");
            cfg.entity_model.manage_visible = doc.bool("manage-visible", true);
            cfg.entity_model.default_visible = doc.bool("default-visible", false);
            cfg.entity_model.names = string_map(doc, "names");
        }
        if let Some(doc) = &hud {
            cfg.hudinfo.position_visible = doc.bool("position.visible", true);
            cfg.hudinfo.gameplay_visible = doc.bool("gameplay.visible", true);
            cfg.hudinfo.gameplay_text = doc.string("gameplay.text", &cfg.hudinfo.gameplay_text);
            cfg.hudinfo.refresh_seconds = doc.int("refresh-seconds", 5).max(0) as u64;
        }
        if let Some(doc) = &stats {
            let s = &mut cfg.level_stats;
            s.player_enabled = doc.bool("player.enabled", false);
            s.player_max_health = curve(doc, "player.max-health", 20.0, 2.0, 200.0);
            s.player_attack_damage = curve(doc, "player.attack-damage", 1.0, 0.5, 50.0);
            s.player_hunger = int_curve(doc, "player.hunger", 20, 1, 40);
            s.bow_enabled = doc.bool("bow.enabled", true);
            s.bow_use_attack_attribute = doc.bool("bow.use-attack-attribute", true);
            s.bow_base_attack = doc.f64("bow.base-attack", 1.0);
            s.bow_fix_stuck_arrow = doc.bool("bow.fix-stuck-arrow", false);
            s.bow_speed_base = doc.f64("bow.speed-base", 3.0);
            s.mob_enabled = doc.bool("mob.enabled", true);
            s.mob_use_player_formula = doc.bool("mob.use-player-formula", true);
            s.mob_health_mode = doc.string("mob.health-mode", "scale").to_lowercase();
            s.mob_attack_mode = doc.string("mob.attack-mode", "scale").to_lowercase();
            s.mob_scale_hp = scale(doc, "mob.scale.max-health", 0.11, 12.0);
            s.mob_scale_atk = scale(doc, "mob.scale.attack-damage", 0.045, 5.0);
            s.mob_scale_armor = ScaleCurve {
                per_level: doc.f64("mob.scale.armor.per-level", 0.11).max(0.0),
                max_multiplier: doc.f64("mob.scale.armor.max-bonus", 12.0).max(0.0),
            };
            s.mob_armor_enabled = doc.bool("mob.armor-enabled", true);
            s.mob_max_health = curve(doc, "mob.max-health", s.player_max_health.base, s.player_max_health.per_level, s.player_max_health.max);
            s.mob_attack_damage = curve(doc, "mob.attack-damage", s.player_attack_damage.base, s.player_attack_damage.per_level, s.player_attack_damage.max);
            let ignore = doc.string_list("mob.ignore-types");
            if !ignore.is_empty() {
                s.mob_ignore_types = ignore.into_iter().map(|v| v.to_uppercase()).collect();
            }
            s.mob_dummy_max_health = doc.f64("mob.dummy.max-health", 99999.0);
            s.mob_dummy_armor = doc.f64("mob.dummy.armor", 0.0);
            s.mob_custom_scale_hp = scale(doc, "mob.custom.scale.max-health", 0.15, 12.0);
            s.mob_custom_scale_atk = scale(doc, "mob.custom.scale.attack-damage", 0.045, 5.0);
            let profiles = doc.map_entries("mob.custom.profiles");
            for (name, val) in profiles {
                s.mob_custom_profiles.insert(
                    name.to_lowercase(),
                    MobProfile {
                        health: val.f64("health", f64::NAN).into_option(),
                        damage: val.f64("damage", f64::NAN).into_option(),
                        armor: val.f64("armor", f64::NAN).into_option(),
                    },
                );
            }
            s.mob_attribute_max_health_cap = doc.f64("mob.attribute-max-health-cap", 100000.0);
            s.exp_enabled = doc.bool("exp.enabled", true);
            s.exp_base_multiplier = doc.f64("exp.base-multiplier", 1.0);
            s.exp_per_level = doc.f64("exp.per-level", 0.11);
            s.exp_max_multiplier = doc.f64("exp.max-multiplier", 12.0);
            let exp_ignore = doc.string_list("exp.ignore-types");
            if !exp_ignore.is_empty() {
                s.exp_ignore_types = exp_ignore.into_iter().map(|v| v.to_uppercase()).collect();
            }
            s.loot_enabled = doc.bool("loot.enabled", false);
            s.loot_clear_vanilla = doc.bool("loot.clear-vanilla", true);
            s.loot_multiply_by_stack = doc.bool("loot.multiply-by-stack", true);
            s.loot_tables = doc
                .seq_items("loot.tables")
                .iter()
                .map(|band| LootBand {
                    min_level: band.int("min-level", 1),
                    max_level: band.int("max-level", 9999),
                    drops: band
                        .seq_items("drops")
                        .iter()
                        .map(|drop| LootDrop {
                            item: drop.string("item", ""),
                            min: drop.int("min", 1),
                            max: drop.int("max", drop.int("min", 1)).max(drop.int("min", 1)),
                            chance: drop.f64("chance", 1.0),
                        })
                        .collect(),
                })
                .collect();
        }
        if let Some(doc) = &plate {
            let p = &mut cfg.nameplate;
            p.auto_players = doc.bool("auto-players", false);
            p.auto_name_enabled = doc.bool("auto-name.enabled", true);
            p.auto_name_interval_ticks = doc.int("auto-name.interval-ticks", 20).max(5) as u64;
            p.include_players = doc.bool("auto-name.include-players", false);
            p.include_mobs = doc.bool("auto-name.include-mobs", true);
            p.include_items = doc.bool("auto-name.include-items", true);
            p.skip_npcs = doc.bool("auto-name.skip-npcs", true);
            p.format_entity = doc.string("auto-name.format-entity", "[Lv.%level%]%name% %hp%/%max%");
            p.format_item = doc.string("auto-name.format-item", "%name% x %amount%");
            p.digit_style = doc.string("auto-name.digit-style", "normal");
            p.debug = doc.bool("auto-name.debug", false);
            p.cet_prefix = doc.string("cet.prefix", "@cet_");
            p.cet_use_head_ui = doc.bool("cet.use-head-ui", false);
            p.cet_ui_show_health = doc.bool("cet.ui-show-health", true);
            p.names = string_map(doc, "names");
            p.refresh_seconds = doc.int("refresh-seconds", 1).max(5) as u64;
            p.hide_vanilla_name = doc.bool("hide-vanilla-name", false);
            p.player_name_only = doc.bool("player-name-only", false);
        }
        if let Some(doc) = &common {
            let admins = doc.string_list("permissions.admins");
            if !admins.is_empty() {
                cfg.permissions.admins = admins;
            }
            cfg.pyrpc.compression = match doc.string("pyrpc.compression", "zlib").to_lowercase().as_str() {
                "gzip" => Compression::Gzip,
                "none" | "raw" => Compression::None,
                _ => Compression::Zlib,
            };
            cfg.pyrpc.also_plain_channel = doc.bool("pyrpc.also_plain_channel", true);
        }
        cfg
    }

    /// QEXED_ROOT 环境变量（未设置时回退当前目录）。
    #[must_use]
    pub fn qexed_root() -> PathBuf {
        std::env::var("QEXED_ROOT")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
    }
}

trait FiniteOption {
    fn into_option(self) -> Option<f64>;
}

impl FiniteOption for f64 {
    fn into_option(self) -> Option<f64> {
        if self.is_finite() { Some(self) } else { None }
    }
}

fn load_doc(dir: &Path, name: &str) -> Option<Yaml> {
    let candidates = [
        dir.join(name).join("config.yml"),
        dir.join(format!("{name}.yml")),
        dir.join(name).join("config.yaml"),
    ];
    for path in candidates {
        if let Ok(text) = std::fs::read_to_string(&path) {
            match Yaml::parse(&text) {
                Ok(doc) => return Some(doc),
                Err(err) => {
                    log::warn!("[rpg1-compat] invalid config {}: {err}", path.display());
                    return None;
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_defaults_match_rpg1_config() {
        let cfg = Config::default_rpg1();
        assert_eq!(cfg.entity_level.default_level, 1);
        assert!(cfg.entity_level.persist_players);
        assert!(!cfg.level_stats.player_enabled);
        assert_eq!(cfg.level_stats.mob_scale_hp.per_level, 0.11);
        assert_eq!(cfg.level_stats.exp_per_level, 0.11);
        assert_eq!(cfg.level_stats.exp_max_multiplier, 12.0);
        assert_eq!(cfg.hudinfo.gameplay_text, "§a[阶段1] §f悬浮乐岛");
        assert_eq!(cfg.nameplate.format_entity, "[Lv.%level%]%name% %hp%/%max%");
        assert_eq!(cfg.nameplate.auto_name_interval_ticks, 20);
    }

    #[test]
    fn loads_all_five_rpg1_config_files() {
        let root = PathBuf::from(r"E:\浅屿闲游\server\rpg1\plugins");
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join(CONFIG_SUBDIR);
        for name in ["entity_level", "entity_model", "hudinfo", "level_stats", "nameplate"] {
            let src = root.join(name).join("config.yml");
            if src.is_file() {
                std::fs::create_dir_all(dir.join(name)).unwrap();
                std::fs::copy(&src, dir.join(name).join("config.yml")).unwrap();
            }
        }
        let cfg = Config::load(temp.path());
        assert_eq!(cfg.level_stats.mob_custom_profiles.get("holy_guard").unwrap().health, Some(500.0));
        assert_eq!(cfg.level_stats.mob_scale_armor.per_level, 0.11);
        assert_eq!(cfg.level_stats.exp_per_level, 0.11);
        assert_eq!(cfg.hudinfo.refresh_seconds, 5);
        assert_eq!(cfg.nameplate.cet_prefix, "@cet_");
        assert!(cfg.entity_model.manage_visible);
    }
}
