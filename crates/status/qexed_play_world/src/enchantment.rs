//! 26.4.1 附魔表与物品附魔（复用 `ItemStack.enchantments` 与 `DataComponentPatch` 编码）。

use qexed_plugin_api::ItemEnchantment;

use crate::player::ItemStack;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemCategory {
    Weapon,
    Tool,
    Armor,
    Bow,
    Trident,
}

/// 按 26.4.1 物品名判定可附魔类别；非可附魔物品返回 `None`。
pub fn item_category(item_name: &str) -> Option<ItemCategory> {
    let short = item_name.strip_prefix("minecraft:").unwrap_or(item_name);
    if short.ends_with("_sword") || short == "mace" {
        return Some(ItemCategory::Weapon);
    }
    if short.ends_with("_pickaxe")
        || short.ends_with("_axe")
        || short.ends_with("_shovel")
        || short.ends_with("_hoe")
        || short == "shears"
    {
        return Some(ItemCategory::Tool);
    }
    if short.ends_with("_helmet")
        || short.ends_with("_chestplate")
        || short.ends_with("_leggings")
        || short.ends_with("_boots")
        || short == "elytra"
    {
        return Some(ItemCategory::Armor);
    }
    match short {
        "bow" | "crossbow" => Some(ItemCategory::Bow),
        "trident" => Some(ItemCategory::Trident),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy)]
pub struct EnchantmentDef {
    pub id: &'static str,
    pub max_level: i32,
    pub categories: &'static [ItemCategory],
    pub treasure: bool,
}

/// 常见原版附魔（ID 对齐 `codec::enchantment_registry_id`）。
pub const ENCHANTMENTS: &[EnchantmentDef] = &[
    EnchantmentDef { id: "protection", max_level: 4, categories: &[ItemCategory::Armor], treasure: false },
    EnchantmentDef { id: "fire_protection", max_level: 4, categories: &[ItemCategory::Armor], treasure: false },
    EnchantmentDef { id: "feather_falling", max_level: 4, categories: &[ItemCategory::Armor], treasure: false },
    EnchantmentDef { id: "blast_protection", max_level: 4, categories: &[ItemCategory::Armor], treasure: false },
    EnchantmentDef { id: "projectile_protection", max_level: 4, categories: &[ItemCategory::Armor], treasure: false },
    EnchantmentDef { id: "thorns", max_level: 3, categories: &[ItemCategory::Armor], treasure: false },
    EnchantmentDef { id: "depth_strider", max_level: 3, categories: &[ItemCategory::Armor], treasure: false },
    EnchantmentDef { id: "aqua_affinity", max_level: 1, categories: &[ItemCategory::Armor], treasure: false },
    EnchantmentDef { id: "sharpness", max_level: 5, categories: &[ItemCategory::Weapon], treasure: false },
    EnchantmentDef { id: "smite", max_level: 5, categories: &[ItemCategory::Weapon], treasure: false },
    EnchantmentDef { id: "bane_of_arthropods", max_level: 5, categories: &[ItemCategory::Weapon], treasure: false },
    EnchantmentDef { id: "knockback", max_level: 2, categories: &[ItemCategory::Weapon], treasure: false },
    EnchantmentDef { id: "fire_aspect", max_level: 2, categories: &[ItemCategory::Weapon], treasure: false },
    EnchantmentDef { id: "looting", max_level: 3, categories: &[ItemCategory::Weapon], treasure: false },
    EnchantmentDef { id: "sweeping_edge", max_level: 3, categories: &[ItemCategory::Weapon], treasure: false },
    EnchantmentDef { id: "efficiency", max_level: 5, categories: &[ItemCategory::Tool], treasure: false },
    EnchantmentDef { id: "silk_touch", max_level: 1, categories: &[ItemCategory::Tool], treasure: false },
    EnchantmentDef { id: "fortune", max_level: 3, categories: &[ItemCategory::Tool], treasure: false },
    EnchantmentDef { id: "unbreaking", max_level: 3, categories: &[ItemCategory::Weapon, ItemCategory::Tool, ItemCategory::Armor, ItemCategory::Bow, ItemCategory::Trident], treasure: false },
    EnchantmentDef { id: "mending", max_level: 1, categories: &[ItemCategory::Weapon, ItemCategory::Tool, ItemCategory::Armor, ItemCategory::Bow, ItemCategory::Trident], treasure: true },
    EnchantmentDef { id: "power", max_level: 5, categories: &[ItemCategory::Bow], treasure: false },
    EnchantmentDef { id: "punch", max_level: 2, categories: &[ItemCategory::Bow], treasure: false },
    EnchantmentDef { id: "flame", max_level: 1, categories: &[ItemCategory::Bow], treasure: false },
    EnchantmentDef { id: "infinity", max_level: 1, categories: &[ItemCategory::Bow], treasure: false },
    EnchantmentDef { id: "luck_of_the_sea", max_level: 3, categories: &[ItemCategory::Tool], treasure: false },
    EnchantmentDef { id: "lure", max_level: 3, categories: &[ItemCategory::Tool], treasure: false },
    EnchantmentDef { id: "impaling", max_level: 5, categories: &[ItemCategory::Trident], treasure: false },
    EnchantmentDef { id: "loyalty", max_level: 3, categories: &[ItemCategory::Trident], treasure: false },
    EnchantmentDef { id: "riptide", max_level: 3, categories: &[ItemCategory::Trident], treasure: false },
    EnchantmentDef { id: "channeling", max_level: 1, categories: &[ItemCategory::Trident], treasure: false },
];

/// 按名称解析附魔定义（支持 `minecraft:` 前缀）。
pub fn enchantment_by_name(raw: &str) -> Option<&'static EnchantmentDef> {
    let short = raw.trim().to_ascii_lowercase();
    let short = short.strip_prefix("minecraft:").unwrap_or(&short);
    ENCHANTMENTS.iter().find(|def| def.id == short)
}

/// 检查附魔是否适用于该物品（返回定义与最大等级）。
pub fn enchantment_for_item(raw: &str, item_name: &str) -> Option<&'static EnchantmentDef> {
    let category = item_category(item_name)?;
    let def = enchantment_by_name(raw)?;
    def.categories.contains(&category).then_some(def)
}

/// 向物品栈添加/覆盖一个附魔，返回是否发生变化。
pub fn apply_enchantment(stack: &mut ItemStack, raw: &str, level: i32) -> bool {
    if stack.is_empty() {
        return false;
    }
    let Some(info) = crate::registry::Registry::get().item(stack.item) else {
        return false;
    };
    let Some(def) = enchantment_for_item(raw, info.name) else {
        return false;
    };
    let target = level.clamp(1, def.max_level);
    if let Some(existing) = stack.enchantments.iter_mut().find(|e| e.id == def.id) {
        if existing.level == target {
            return false;
        }
        existing.level = target;
        true
    } else {
        stack.enchantments.push(ItemEnchantment {
            id: def.id.to_string(),
            level: target,
        });
        true
    }
}

/// 附魔台随机附魔：按附魔台等级（1..=30）与确定性种子生成 1..=3 个适用附魔。
pub fn roll_table_enchantments(item_name: &str, table_level: i32, seed: u64) -> Vec<ItemEnchantment> {
    let Some(category) = item_category(item_name) else {
        return Vec::new();
    };
    let level = table_level.clamp(1, 30);
    let candidates: Vec<&EnchantmentDef> = ENCHANTMENTS
        .iter()
        .filter(|def| !def.treasure && def.categories.contains(&category))
        .collect();
    if candidates.is_empty() {
        return Vec::new();
    }
    let count = if level >= 25 { 3 } else if level >= 10 { 2 } else { 1 };
    let mut out: Vec<ItemEnchantment> = Vec::new();
    for offset in 0..count {
        let idx = (crate::random_ticks::pseudo_rand(seed ^ (offset as u64 * 0x9e37_79b9))
            as usize)
            % candidates.len();
        let def = candidates[idx];
        let max_by_level = (level / 10 + 1).clamp(1, def.max_level);
        let ench_level = max_by_level.max(1);
        if let Some(existing) = out.iter_mut().find(|e| e.id == def.id) {
            existing.level = existing.level.max(ench_level);
        } else {
            out.push(ItemEnchantment {
                id: def.id.to_string(),
                level: ench_level,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn category_and_enchantment_lookup() {
        assert_eq!(item_category("minecraft:diamond_sword"), Some(ItemCategory::Weapon));
        assert_eq!(item_category("minecraft:netherite_pickaxe"), Some(ItemCategory::Tool));
        assert_eq!(item_category("minecraft:iron_chestplate"), Some(ItemCategory::Armor));
        assert_eq!(item_category("minecraft:bow"), Some(ItemCategory::Bow));
        assert_eq!(item_category("minecraft:stone"), None);
        assert!(enchantment_for_item("minecraft:sharpness", "minecraft:diamond_sword").is_some());
        assert!(enchantment_for_item("minecraft:fortune", "minecraft:diamond_sword").is_none());
        assert_eq!(enchantment_by_name("minecraft:UNBREAKING").unwrap().max_level, 3);
    }

    #[test]
    fn apply_and_roll_enchantments() {
        let r = crate::registry::Registry::get();
        let mut stack = ItemStack::new(r.item_id("minecraft:diamond_sword").unwrap(), 1);
        assert!(apply_enchantment(&mut stack, "sharpness", 9));
        assert_eq!(stack.enchantments[0].level, 5);
        assert!(!apply_enchantment(&mut stack, "sharpness", 5));
        assert!(apply_enchantment(&mut stack, "unbreaking", 3));
        assert_eq!(stack.enchantments.len(), 2);

        let rolled = roll_table_enchantments("minecraft:diamond_pickaxe", 30, 12345);
        assert!(rolled.len() >= 2 && rolled.len() <= 3);
        assert!(rolled.iter().all(|e| enchantment_for_item(&e.id, "minecraft:diamond_pickaxe").is_some()));
    }
}
