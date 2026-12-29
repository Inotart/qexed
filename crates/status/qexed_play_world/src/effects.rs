//! 26.4.1 状态效果（药水效果）：注册表 ID、活跃效果与周期作用。
//!
//! 效果 ID 对齐 26.4.1 `BuiltInRegistries.MOB_EFFECT`（`official/26.4.1.json` 的 `mob_effects` 顺序）。

use std::collections::HashMap;

/// 26.4.1 内置状态效果注册表顺序。
pub const EFFECT_NAMES: [&str; 41] = [
    "speed",
    "slowness",
    "haste",
    "mining_fatigue",
    "strength",
    "instant_health",
    "instant_damage",
    "jump_boost",
    "nausea",
    "regeneration",
    "resistance",
    "fire_resistance",
    "water_breathing",
    "invisibility",
    "blindness",
    "night_vision",
    "hunger",
    "weakness",
    "poison",
    "wither",
    "health_boost",
    "absorption",
    "saturation",
    "glowing",
    "levitation",
    "luck",
    "unluck",
    "slow_falling",
    "conduit_power",
    "dolphins_grace",
    "bad_omen",
    "hero_of_the_village",
    "darkness",
    "trial_omen",
    "raid_omen",
    "wind_charged",
    "weaving",
    "oozing",
    "infested",
    "breath_of_the_nautilus",
    "freezing",
];

/// 按名称解析效果 ID（支持 `minecraft:` 前缀与大小写不敏感）；也接受数字 ID。
pub fn effect_id(raw: &str) -> Option<u32> {
    let trimmed = raw.trim();
    if let Ok(id) = trimmed.parse::<u32>()
        && (id as usize) < EFFECT_NAMES.len()
    {
        return Some(id);
    }
    let short = trimmed
        .to_ascii_lowercase()
        .strip_prefix("minecraft:")
        .map(str::to_string)
        .unwrap_or_else(|| trimmed.to_ascii_lowercase());
    EFFECT_NAMES
        .iter()
        .position(|name| *name == short)
        .map(|id| id as u32)
}

pub fn effect_name(id: u32) -> Option<&'static str> {
    EFFECT_NAMES.get(id as usize).copied()
}

/// 活跃效果（等级 `amplifier` 0 起，剩余刻数）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveEffect {
    pub effect_id: u32,
    pub amplifier: i32,
    pub remaining_ticks: i32,
}

#[derive(Debug, Default, Clone)]
pub struct EffectSet {
    effects: Vec<ActiveEffect>,
}

impl EffectSet {
    pub fn all(&self) -> &[ActiveEffect] {
        &self.effects
    }

    pub fn get(&self, effect_id: u32) -> Option<&ActiveEffect> {
        self.effects.iter().find(|effect| effect.effect_id == effect_id)
    }

    /// 添加/刷新效果；返回新增或更新的效果。
    pub fn apply(&mut self, effect_id: u32, amplifier: i32, duration_ticks: i32) -> Option<ActiveEffect> {
        if effect_name(effect_id).is_none() || duration_ticks <= 0 {
            return None;
        }
        let effect = ActiveEffect {
            effect_id,
            amplifier: amplifier.clamp(0, 255),
            remaining_ticks: duration_ticks,
        };
        if let Some(existing) = self
            .effects
            .iter_mut()
            .find(|entry| entry.effect_id == effect_id)
        {
            *existing = effect;
        } else {
            self.effects.push(effect);
        }
        Some(effect)
    }

    pub fn remove(&mut self, effect_id: u32) -> bool {
        let before = self.effects.len();
        self.effects.retain(|effect| effect.effect_id != effect_id);
        self.effects.len() != before
    }

    pub fn clear(&mut self) -> Vec<u32> {
        let ids = self.effects.iter().map(|effect| effect.effect_id).collect();
        self.effects.clear();
        ids
    }

    /// 每 tick 递减持续时间，返回到期需要移除的效果 ID。
    pub fn tick(&mut self) -> Vec<u32> {
        let mut expired = Vec::new();
        for effect in &mut self.effects {
            effect.remaining_ticks -= 1;
            if effect.remaining_ticks <= 0 {
                expired.push(effect.effect_id);
            }
        }
        if !expired.is_empty() {
            self.effects.retain(|effect| effect.remaining_ticks > 0);
        }
        expired
    }

    /// 周期作用的刻度间隔（regeneration/poison/wither/hunger）；其他效果返回 `None`。
    pub fn periodic_interval(effect_id: u32, amplifier: i32) -> Option<i32> {
        let amp = amplifier.max(0);
        match effect_id {
            9 => Some((50 / (amp + 1)).max(1)),  // regeneration: 每 2.5s/(amp+1)
            18 => Some((50 / (amp + 1)).max(1)), // poison
            19 => Some((40 / (amp + 1)).max(1)), // wither
            16 => Some((25 / (amp + 1)).max(1)), // hunger: 消耗饱和度
            _ => None,
        }
    }
}

/// 按命名空间名查询效果 ID（供命令/插件使用）。
pub fn resolve_effect_map() -> HashMap<&'static str, u32> {
    EFFECT_NAMES
        .iter()
        .enumerate()
        .map(|(id, name)| (*name, id as u32))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effect_names_and_ids_match_26_4_1() {
        assert_eq!(effect_id("minecraft:speed"), Some(0));
        assert_eq!(effect_id("REGENERATION"), Some(9));
        assert_eq!(effect_id("poison"), Some(18));
        assert_eq!(effect_id("41"), None);
        assert_eq!(effect_name(4), Some("strength"));
        assert_eq!(effect_name(40), Some("freezing"));
    }

    #[test]
    fn effect_set_apply_tick_and_expire() {
        let mut set = EffectSet::default();
        assert!(set.apply(9, 1, 3).is_some());
        assert_eq!(set.get(9).unwrap().amplifier, 1);
        assert_eq!(set.tick(), Vec::<u32>::new());
        assert_eq!(set.tick(), Vec::<u32>::new());
        assert_eq!(set.tick(), vec![9]);
        assert!(set.get(9).is_none());
        assert_eq!(EffectSet::periodic_interval(9, 1), Some(25));
        assert_eq!(EffectSet::periodic_interval(0, 0), None);
    }
}
