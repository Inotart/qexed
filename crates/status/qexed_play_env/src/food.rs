//! 食物属性表：`(饥饿值恢复, 饱和度恢复)`，用于 `use_item` 进食处理。
//!
//! 数值对齐 26.4.1 本地 MC Wiki `Food` / 各食物条目（Java Edition）。

/// 原版多数食物按住使用 32 tick（1.6 秒）；干海带 16 tick，蜂蜜瓶 40 tick。
pub const DEFAULT_EAT_TICKS: u64 = 32;

pub fn eat_ticks(item_name: &str) -> u64 {
    match item_name {
        "minecraft:dried_kelp" => 16,
        "minecraft:honey_bottle" => 40,
        _ => DEFAULT_EAT_TICKS,
    }
}

/// 满饥饿（20/20）时仍可食用的食物（Wiki `Food#Eating while at full hunger`）。
pub fn is_always_edible(item_name: &str) -> bool {
    matches!(
        item_name,
        "minecraft:chorus_fruit"
            | "minecraft:golden_apple"
            | "minecraft:enchanted_golden_apple"
            | "minecraft:honey_bottle"
            | "minecraft:suspicious_stew"
    )
}

/// 返回 779 物品名对应的食物属性；非食物返回 `None`。
pub fn food_properties(item_name: &str) -> Option<(i32, f32)> {
    let values = match item_name {
        "minecraft:apple" => (4, 2.4),
        "minecraft:bread" => (5, 6.0),
        "minecraft:carrot" => (3, 3.6),
        "minecraft:potato" => (1, 0.6),
        "minecraft:baked_potato" => (5, 6.0),
        "minecraft:beetroot" => (1, 1.2),
        "minecraft:beetroot_soup" => (6, 7.2),
        "minecraft:melon_slice" => (2, 1.2),
        "minecraft:sweet_berries" => (2, 0.4),
        "minecraft:glow_berries" => (2, 0.4),
        "minecraft:cookie" => (2, 0.4),
        "minecraft:pumpkin_pie" => (8, 4.8),
        "minecraft:dried_kelp" => (1, 0.6),
        "minecraft:cooked_beef" => (8, 12.8),
        "minecraft:cooked_porkchop" => (8, 12.8),
        "minecraft:cooked_chicken" => (6, 7.2),
        "minecraft:cooked_mutton" => (6, 9.6),
        "minecraft:cooked_cod" => (5, 6.0),
        "minecraft:cooked_salmon" => (6, 9.6),
        "minecraft:golden_apple" => (4, 9.6),
        "minecraft:enchanted_golden_apple" => (4, 9.6),
        "minecraft:mushroom_stew" => (6, 7.2),
        "minecraft:rabbit_stew" => (10, 12.0),
        "minecraft:rotten_flesh" => (4, 0.8),
        "minecraft:spider_eye" => (2, 3.2),
        // 26.4.1 注册表 ID 为无 raw_ 前缀的裸名；同时保留 raw_* 别名兼容旧名/审计口径。
        "minecraft:beef" | "minecraft:raw_beef" => (3, 1.8),
        "minecraft:porkchop" | "minecraft:raw_porkchop" => (3, 1.8),
        "minecraft:chicken" | "minecraft:raw_chicken" => (2, 1.2),
        "minecraft:mutton" | "minecraft:raw_mutton" => (2, 1.2),
        "minecraft:cod" | "minecraft:raw_cod" => (2, 0.4),
        "minecraft:salmon" | "minecraft:raw_salmon" => (2, 0.4),
        "minecraft:rabbit" | "minecraft:raw_rabbit" => (3, 1.8),
        "minecraft:cooked_rabbit" => (5, 6.0),
        "minecraft:chorus_fruit" => (4, 2.4),
        "minecraft:honey_bottle" => (6, 1.2),
        "minecraft:golden_carrot" => (6, 14.4),
        "minecraft:poisonous_potato" => (2, 0.4),
        "minecraft:pufferfish" => (1, 0.2),
        "minecraft:tropical_fish" => (1, 0.2),
        "minecraft:suspicious_stew" => (6, 7.2),
        _ => return None,
    };
    Some(values)
}

/// 食物附带状态效果：`(效果名, 放大器 0 起, 持续刻)`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoodEffect {
    pub effect: &'static str,
    pub amplifier: i32,
    pub duration_ticks: i32,
}

pub fn food_effects(item_name: &str) -> &'static [FoodEffect] {
    const GOLDEN_APPLE: &[FoodEffect] = &[
        FoodEffect {
            effect: "absorption",
            amplifier: 0,
            duration_ticks: 2400,
        },
        FoodEffect {
            effect: "regeneration",
            amplifier: 1,
            duration_ticks: 100,
        },
    ];
    const ENCHANTED_GOLDEN_APPLE: &[FoodEffect] = &[
        FoodEffect {
            effect: "absorption",
            amplifier: 3,
            duration_ticks: 2400,
        },
        FoodEffect {
            effect: "regeneration",
            amplifier: 1,
            duration_ticks: 400,
        },
        FoodEffect {
            effect: "resistance",
            amplifier: 0,
            duration_ticks: 6000,
        },
        FoodEffect {
            effect: "fire_resistance",
            amplifier: 0,
            duration_ticks: 6000,
        },
    ];
    const ROTTEN_FLESH: &[FoodEffect] = &[FoodEffect {
        effect: "hunger",
        amplifier: 0,
        duration_ticks: 600,
    }];
    const SPIDER_EYE: &[FoodEffect] = &[FoodEffect {
        effect: "poison",
        amplifier: 0,
        duration_ticks: 80,
    }];
    match item_name {
        "minecraft:golden_apple" => GOLDEN_APPLE,
        "minecraft:enchanted_golden_apple" => ENCHANTED_GOLDEN_APPLE,
        "minecraft:rotten_flesh" => ROTTEN_FLESH,
        "minecraft:spider_eye" => SPIDER_EYE,
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_foods_and_non_foods() {
        assert_eq!(food_properties("minecraft:apple"), Some((4, 2.4)));
        assert_eq!(food_properties("minecraft:cooked_beef"), Some((8, 12.8)));
        assert_eq!(food_properties("minecraft:stone"), None);
        assert_eq!(food_properties("minecraft:diamond"), None);
    }

    #[test]
    fn je_food_table_and_consumption_times() {
        assert_eq!(food_properties("minecraft:beef"), Some((3, 1.8)));
        assert_eq!(food_properties("minecraft:raw_beef"), Some((3, 1.8)));
        assert_eq!(food_properties("minecraft:porkchop"), Some((3, 1.8)));
        assert_eq!(food_properties("minecraft:chicken"), Some((2, 1.2)));
        assert_eq!(food_properties("minecraft:mutton"), Some((2, 1.2)));
        assert_eq!(food_properties("minecraft:cod"), Some((2, 0.4)));
        assert_eq!(food_properties("minecraft:salmon"), Some((2, 0.4)));
        assert_eq!(food_properties("minecraft:rabbit"), Some((3, 1.8)));
        assert_eq!(food_properties("minecraft:chorus_fruit"), Some((4, 2.4)));
        assert_eq!(food_properties("minecraft:honey_bottle"), Some((6, 1.2)));
        assert_eq!(food_properties("minecraft:mushroom_stew"), Some((6, 7.2)));
        assert_eq!(food_properties("minecraft:beetroot_soup"), Some((6, 7.2)));
        assert_eq!(eat_ticks("minecraft:raw_beef"), 32);
        assert_eq!(eat_ticks("minecraft:dried_kelp"), 16);
        assert_eq!(eat_ticks("minecraft:honey_bottle"), 40);
        assert!(is_always_edible("minecraft:honey_bottle"));
        assert!(is_always_edible("minecraft:golden_apple"));
        assert!(!is_always_edible("minecraft:raw_beef"));
    }
}
