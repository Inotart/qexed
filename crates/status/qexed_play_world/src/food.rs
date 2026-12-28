//! 食物属性表：`(饥饿值恢复, 饱和度恢复)`，用于 `use_item` 进食处理。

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
        _ => return None,
    };
    Some(values)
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
}
