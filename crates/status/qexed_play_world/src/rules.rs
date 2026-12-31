//! 服务端游戏规则（`/difficulty` 与 `/gamerule`），持久化为管理目录下 `qexed-rules.json`。
//!
//! 未启用存档/管理目录时为纯内存状态；初始难度可由服务端根目录 `server.properties`
//! 的 `difficulty` 提供，其余规则默认与原版一致（`naturalRegeneration`/`fallDamage`/
//! `doDaylightCycle`/`doMobSpawning` 为 `true`，`pvp` 为 `true`，`keepInventory` 为 `false`）。

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

fn default_true() -> bool {
    true
}

fn default_difficulty() -> String {
    "normal".to_string()
}

fn default_random_tick_speed() -> i32 {
    3
}

/// 游戏规则状态。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ServerRules {
    #[serde(default = "default_difficulty")]
    pub difficulty: String,
    #[serde(default = "default_true")]
    pub pvp: bool,
    #[serde(default)]
    pub keep_inventory: bool,
    #[serde(default = "default_true")]
    pub natural_regeneration: bool,
    #[serde(default = "default_true")]
    pub fall_damage: bool,
    #[serde(default = "default_true")]
    pub do_daylight_cycle: bool,
    #[serde(default = "default_true")]
    pub do_mob_spawning: bool,
    #[serde(default = "default_true")]
    pub do_weather_cycle: bool,
    /// 26.4.1 `doFireTick` 等价：false 时火焰不推进 age/不蔓延/不烧毁（仍可被天气/水移除）。
    #[serde(default = "default_true")]
    pub do_fire_tick: bool,
    #[serde(default = "default_random_tick_speed")]
    pub random_tick_speed: i32,
}

impl Default for ServerRules {
    fn default() -> Self {
        Self {
            difficulty: default_difficulty(),
            pvp: true,
            keep_inventory: false,
            natural_regeneration: true,
            fall_damage: true,
            do_daylight_cycle: true,
            do_mob_spawning: true,
            do_weather_cycle: true,
            do_fire_tick: true,
            random_tick_speed: default_random_tick_speed(),
        }
    }
}

impl ServerRules {
    /// 从管理目录加载规则文件（不存在或解析失败时回退默认值并使用 `default_difficulty`）。
    pub fn load(dir: Option<&Path>, initial_difficulty: Option<&str>) -> Self {
        let mut rules = Self::default();
        if let Some(initial) = initial_difficulty
            && let Ok(normalized) = normalize_difficulty(initial)
        {
            rules.difficulty = normalized.to_string();
        }
        let Some(dir) = dir else {
            return rules;
        };
        let path = dir.join("qexed-rules.json");
        match fs::read_to_string(&path) {
            Ok(raw) => match serde_json::from_str::<ServerRules>(&raw) {
                Ok(loaded) => {
                    rules = loaded;
                    if normalize_difficulty(&rules.difficulty).is_err() {
                        rules.difficulty = default_difficulty();
                    }
                }
                Err(err) => log::warn!("failed to parse {}: {err}", path.display()),
            },
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => log::warn!("failed to read {}: {err}", path.display()),
        }
        rules
    }

    /// 保存规则到管理目录（`None` 时仅保留内存状态）。
    pub fn save(&self, dir: Option<&Path>) {
        let Some(dir) = dir else {
            return;
        };
        let _ = fs::create_dir_all(dir);
        let path = dir.join("qexed-rules.json");
        match serde_json::to_string_pretty(self) {
            Ok(raw) => {
                if let Err(err) = fs::write(&path, raw) {
                    log::warn!("failed to write {}: {err}", path.display());
                }
            }
            Err(err) => log::warn!("failed to serialize {}: {err}", path.display()),
        }
    }

    /// 设置难度（`peaceful`/`easy`/`normal`/`hard`，大小写不敏感），返回规范化后的名称。
    pub fn set_difficulty(&mut self, raw: &str) -> Result<&'static str, String> {
        let normalized = normalize_difficulty(raw)?;
        self.difficulty = normalized.to_string();
        Ok(normalized)
    }

    pub fn difficulty_name(&self) -> &'static str {
        normalize_difficulty(&self.difficulty).unwrap_or("normal")
    }

    pub fn is_peaceful(&self) -> bool {
        self.difficulty_name() == "peaceful"
    }

    /// 环境/摔落伤害倍率（peaceful=0、easy=0.5、normal=1、hard=1.5）。
    pub fn damage_multiplier(&self) -> f32 {
        match self.difficulty_name() {
            "peaceful" => 0.0,
            "easy" => 0.5,
            "hard" => 1.5,
            _ => 1.0,
        }
    }

    pub fn get_gamerule(&self, name: &str) -> Option<bool> {
        match name.trim().to_ascii_lowercase().as_str() {
            "keepinventory" => Some(self.keep_inventory),
            "naturalregeneration" => Some(self.natural_regeneration),
            "falldamage" => Some(self.fall_damage),
            "dodaylightcycle" => Some(self.do_daylight_cycle),
            "domobspawning" => Some(self.do_mob_spawning),
            "doweathercycle" => Some(self.do_weather_cycle),
            "dofiretick" => Some(self.do_fire_tick),
            _ => None,
        }
    }

    /// 设置布尔游戏规则；未知规则名返回错误说明。
    pub fn set_gamerule(&mut self, name: &str, value: bool) -> Result<(), String> {
        self.set_gamerule_value(name, crate::commands::RuleValue::Bool(value))
    }

    /// 设置游戏规则（布尔或整数）。
    pub fn set_gamerule_value(&mut self, name: &str, value: crate::commands::RuleValue) -> Result<(), String> {
        match name.trim().to_ascii_lowercase().as_str() {
            "keepinventory" => Self::set_bool_rule(value, &mut self.keep_inventory),
            "naturalregeneration" => Self::set_bool_rule(value, &mut self.natural_regeneration),
            "falldamage" => Self::set_bool_rule(value, &mut self.fall_damage),
            "dodaylightcycle" => Self::set_bool_rule(value, &mut self.do_daylight_cycle),
            "domobspawning" => Self::set_bool_rule(value, &mut self.do_mob_spawning),
            "doweathercycle" => Self::set_bool_rule(value, &mut self.do_weather_cycle),
            "dofiretick" => Self::set_bool_rule(value, &mut self.do_fire_tick),
            "pvp" => Self::set_bool_rule(value, &mut self.pvp),
            "randomtickspeed" => match value {
                crate::commands::RuleValue::Int(speed) => {
                    self.random_tick_speed = speed.clamp(0, 4096);
                    Ok(())
                }
                crate::commands::RuleValue::Bool(_) => Err("randomTickSpeed 需要整数值".to_string()),
            },
            _ => Err(format!("未知游戏规则：{name}")),
        }
    }

    fn set_bool_rule(value: crate::commands::RuleValue, target: &mut bool) -> Result<(), String> {
        match value {
            crate::commands::RuleValue::Bool(v) => {
                *target = v;
                Ok(())
            }
            crate::commands::RuleValue::Int(_) => Err("该规则需要 true/false 值".to_string()),
        }
    }

    /// 所有支持的布尔规则名（规范大小写，按字典序）。
    pub const GAMERULES: [&'static str; 8] = [
        "doDaylightCycle",
        "doFireTick",
        "doMobSpawning",
        "doWeatherCycle",
        "fallDamage",
        "keepInventory",
        "naturalRegeneration",
        "pvp",
    ];
}

/// 规范化难度名。
pub fn normalize_difficulty(raw: &str) -> Result<&'static str, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "peaceful" | "p" | "0" => Ok("peaceful"),
        "easy" | "e" | "1" => Ok("easy"),
        "normal" | "n" | "2" => Ok("normal"),
        "hard" | "h" | "3" => Ok("hard"),
        other => Err(format!(
            "无效难度：{other}（可用：peaceful|easy|normal|hard）"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "qexed-rules-{label}-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ))
    }

    #[test]
    fn defaults_and_difficulty_aliases() {
        let mut rules = ServerRules::default();
        assert_eq!(rules.difficulty_name(), "normal");
        assert!(rules.pvp);
        assert!(rules.natural_regeneration);
        assert!(rules.fall_damage);
        assert!(rules.do_daylight_cycle);
        assert!(!rules.keep_inventory);
        assert_eq!(rules.set_difficulty("H").unwrap(), "hard");
        assert_eq!(rules.difficulty_name(), "hard");
        assert!(rules.set_difficulty("nightmare").is_err());
        assert_eq!(normalize_difficulty("2").unwrap(), "normal");
    }

    #[test]
    fn gamerules_get_set_and_roundtrip() {
        let dir = temp_dir("roundtrip");
        let mut rules = ServerRules::load(Some(&dir), Some("easy"));
        assert_eq!(rules.difficulty_name(), "easy");
        assert_eq!(rules.get_gamerule("keepInventory"), Some(false));
        rules.set_gamerule("keepInventory", true).unwrap();
        rules.set_gamerule("naturalRegeneration", false).unwrap();
        rules.set_gamerule("fallDamage", false).unwrap();
        rules.set_gamerule("doDaylightCycle", false).unwrap();
        rules.set_gamerule("doMobSpawning", false).unwrap();
        rules
            .set_gamerule_value("randomTickSpeed", crate::commands::RuleValue::Int(6))
            .unwrap();
        assert!(
            rules
                .set_gamerule_value("randomTickSpeed", crate::commands::RuleValue::Bool(true))
                .is_err()
        );
        assert!(rules.set_gamerule("bogusRule", true).is_err());
        rules.save(Some(&dir));

        let reloaded = ServerRules::load(Some(&dir), Some("hard"));
        assert_eq!(reloaded.difficulty_name(), "easy");
        assert!(reloaded.keep_inventory);
        assert!(!reloaded.natural_regeneration);
        assert!(!reloaded.fall_damage);
        assert!(!reloaded.do_daylight_cycle);
        assert!(!reloaded.do_mob_spawning);
        assert_eq!(reloaded.random_tick_speed, 6);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn malformed_file_falls_back_to_defaults() {
        let dir = temp_dir("malformed");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("qexed-rules.json"), b"{bad").unwrap();
        let rules = ServerRules::load(Some(&dir), Some("peaceful"));
        assert_eq!(rules.difficulty_name(), "peaceful");
        assert!(rules.natural_regeneration);
        let _ = fs::remove_dir_all(&dir);
    }
}
