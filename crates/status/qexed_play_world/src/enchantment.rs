//! 26.4.1 附魔表与物品附魔（复用 `ItemStack.enchantments` 与 `DataComponentPatch` 编码）。
//!
//! 适用物品、互斥组与注册表 ID 对齐 26.4.1 内置数据包
//! (`data/minecraft/enchantment/*.json`、`data/minecraft/tags/item/enchantable/*`、
//! `data/minecraft/tags/enchantment/exclusive_set/*`)。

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

/// 按 26.4.1 物品名判定粗粒度可附魔类别；非可附魔物品返回 `None`。
pub fn item_category(item_name: &str) -> Option<ItemCategory> {
    if item_tags(item_name) == 0 {
        return None;
    }
    let short = item_name.strip_prefix("minecraft:").unwrap_or(item_name);
    if short.ends_with("_sword")
        || short.ends_with("_spear")
        || short == "mace"
    {
        return Some(ItemCategory::Weapon);
    }
    if short.ends_with("_axe")
        || short.ends_with("_pickaxe")
        || short.ends_with("_shovel")
        || short.ends_with("_hoe")
        || short == "shears"
        || short == "fishing_rod"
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
        _ => Some(ItemCategory::Tool),
    }
}

/// 26.4.1 `item/enchantable/*` 标签位。
mod tag {
    pub const SWORD: u32 = 1 << 0;
    pub const SPEAR: u32 = 1 << 1;
    pub const AXE: u32 = 1 << 2;
    pub const PICKAXE: u32 = 1 << 3;
    pub const SHOVEL: u32 = 1 << 4;
    pub const HOE: u32 = 1 << 5;
    pub const SHEARS: u32 = 1 << 6;
    pub const HEAD_ARMOR: u32 = 1 << 7;
    pub const CHEST_ARMOR: u32 = 1 << 8;
    pub const LEG_ARMOR: u32 = 1 << 9;
    pub const FOOT_ARMOR: u32 = 1 << 10;
    pub const ELYTRA: u32 = 1 << 11;
    pub const SHIELD: u32 = 1 << 12;
    pub const BOW: u32 = 1 << 13;
    pub const CROSSBOW: u32 = 1 << 14;
    pub const TRIDENT: u32 = 1 << 15;
    pub const MACE: u32 = 1 << 16;
    pub const FISHING_ROD: u32 = 1 << 17;
    pub const FLINT_AND_STEEL: u32 = 1 << 18;
    pub const BRUSH: u32 = 1 << 19;
    pub const CARROT_ON_A_STICK: u32 = 1 << 20;
    pub const WARPED_FUNGUS_ON_A_STICK: u32 = 1 << 21;
    pub const COMPASS: u32 = 1 << 22;
    pub const CARVED_PUMPKIN: u32 = 1 << 23;
    pub const SKULL: u32 = 1 << 24;

    pub const MELEE_WEAPON: u32 = SWORD | SPEAR;
    pub const SHARP_WEAPON: u32 = MELEE_WEAPON | AXE;
    pub const FIRE_ASPECT: u32 = MELEE_WEAPON | MACE;
    pub const SWEEPING: u32 = SWORD;
    pub const MINING: u32 = AXE | PICKAXE | SHOVEL | HOE | SHEARS;
    pub const MINING_LOOT: u32 = AXE | PICKAXE | SHOVEL | HOE;
    pub const ARMOR: u32 = HEAD_ARMOR | CHEST_ARMOR | LEG_ARMOR | FOOT_ARMOR;
    pub const DURABILITY: u32 = ARMOR
        | ELYTRA
        | SHIELD
        | MELEE_WEAPON
        | MINING
        | BOW
        | CROSSBOW
        | TRIDENT
        | FLINT_AND_STEEL
        | BRUSH
        | FISHING_ROD
        | CARROT_ON_A_STICK
        | WARPED_FUNGUS_ON_A_STICK
        | MACE;
}

/// 物品对应的 26.4.1 `enchantable` 标签位集合；0 表示不可附魔。
pub fn item_tags(item_name: &str) -> u32 {
    let short = item_name.strip_prefix("minecraft:").unwrap_or(item_name);
    let material = [
        "wooden",
        "copper",
        "stone",
        "iron",
        "golden",
        "diamond",
        "netherite",
        "leather",
        "chainmail",
        "turtle",
    ];
    let tool_of = |suffix: &str| {
        material
            .iter()
            .any(|m| short == format!("{m}_{suffix}"))
    };
    let mut tags = 0;
    if tool_of("sword") {
        tags |= tag::SWORD;
    }
    if tool_of("spear") {
        tags |= tag::SPEAR;
    }
    if tool_of("axe") {
        tags |= tag::AXE;
    }
    if tool_of("pickaxe") {
        tags |= tag::PICKAXE;
    }
    if tool_of("shovel") {
        tags |= tag::SHOVEL;
    }
    if tool_of("hoe") {
        tags |= tag::HOE;
    }
    if tool_of("helmet") {
        tags |= tag::HEAD_ARMOR;
    }
    if tool_of("chestplate") {
        tags |= tag::CHEST_ARMOR;
    }
    if tool_of("leggings") {
        tags |= tag::LEG_ARMOR;
    }
    if tool_of("boots") {
        tags |= tag::FOOT_ARMOR;
    }
    match short {
        "shears" => tags |= tag::SHEARS,
        "elytra" => tags |= tag::ELYTRA,
        "shield" => tags |= tag::SHIELD,
        "bow" => tags |= tag::BOW,
        "crossbow" => tags |= tag::CROSSBOW,
        "trident" => tags |= tag::TRIDENT,
        "mace" => tags |= tag::MACE,
        "fishing_rod" => tags |= tag::FISHING_ROD,
        "flint_and_steel" => tags |= tag::FLINT_AND_STEEL,
        "brush" => tags |= tag::BRUSH,
        "carrot_on_a_stick" => tags |= tag::CARROT_ON_A_STICK,
        "warped_fungus_on_a_stick" => tags |= tag::WARPED_FUNGUS_ON_A_STICK,
        "compass" => tags |= tag::COMPASS,
        "carved_pumpkin" => tags |= tag::CARVED_PUMPKIN,
        "skeleton_skull"
        | "wither_skeleton_skull"
        | "player_head"
        | "zombie_head"
        | "creeper_head"
        | "dragon_head" => tags |= tag::SKULL,
        _ => {}
    }
    tags
}

#[derive(Debug, Clone, Copy)]
pub struct EnchantmentDef {
    pub id: &'static str,
    pub max_level: i32,
    /// 粗粒度类别（与 `minecraft_docs.json` 目录保持一致）。
    pub categories: &'static [ItemCategory],
    pub treasure: bool,
    /// 26.4.1 附魔注册表 ID（`minecraft:enchantment` 按资源名排序）。
    pub registry_id: i32,
    /// `supported_items` 标签位掩码。
    pub supported: u32,
    /// `exclusive_set` 名称；空串表示无互斥组。
    pub exclusive_set: &'static str,
}

/// 常见原版附魔（顺序、最大等级、类别数与宝藏标记对齐目录文档；
/// `registry_id`/`supported`/`exclusive_set` 对齐 26.4.1 内置数据包）。
pub const ENCHANTMENTS: &[EnchantmentDef] = &[
    EnchantmentDef { id: "protection", max_level: 4, categories: &[ItemCategory::Armor], treasure: false, registry_id: 28, supported: tag::ARMOR, exclusive_set: "armor" },
    EnchantmentDef { id: "fire_protection", max_level: 4, categories: &[ItemCategory::Armor], treasure: false, registry_id: 11, supported: tag::ARMOR, exclusive_set: "armor" },
    EnchantmentDef { id: "feather_falling", max_level: 4, categories: &[ItemCategory::Armor], treasure: false, registry_id: 9, supported: tag::FOOT_ARMOR, exclusive_set: "" },
    EnchantmentDef { id: "blast_protection", max_level: 4, categories: &[ItemCategory::Armor], treasure: false, registry_id: 3, supported: tag::ARMOR, exclusive_set: "armor" },
    EnchantmentDef { id: "projectile_protection", max_level: 4, categories: &[ItemCategory::Armor], treasure: false, registry_id: 27, supported: tag::ARMOR, exclusive_set: "armor" },
    EnchantmentDef { id: "thorns", max_level: 3, categories: &[ItemCategory::Armor], treasure: false, registry_id: 39, supported: tag::ARMOR, exclusive_set: "" },
    EnchantmentDef { id: "depth_strider", max_level: 3, categories: &[ItemCategory::Armor], treasure: false, registry_id: 7, supported: tag::FOOT_ARMOR, exclusive_set: "boots" },
    EnchantmentDef { id: "aqua_affinity", max_level: 1, categories: &[ItemCategory::Armor], treasure: false, registry_id: 0, supported: tag::HEAD_ARMOR, exclusive_set: "" },
    EnchantmentDef { id: "sharpness", max_level: 5, categories: &[ItemCategory::Weapon], treasure: false, registry_id: 33, supported: tag::SHARP_WEAPON, exclusive_set: "damage" },
    EnchantmentDef { id: "smite", max_level: 5, categories: &[ItemCategory::Weapon], treasure: false, registry_id: 35, supported: tag::SHARP_WEAPON, exclusive_set: "damage" },
    EnchantmentDef { id: "bane_of_arthropods", max_level: 5, categories: &[ItemCategory::Weapon], treasure: false, registry_id: 1, supported: tag::SHARP_WEAPON, exclusive_set: "damage" },
    EnchantmentDef { id: "knockback", max_level: 2, categories: &[ItemCategory::Weapon], treasure: false, registry_id: 17, supported: tag::MELEE_WEAPON, exclusive_set: "" },
    EnchantmentDef { id: "fire_aspect", max_level: 2, categories: &[ItemCategory::Weapon], treasure: false, registry_id: 10, supported: tag::FIRE_ASPECT, exclusive_set: "" },
    EnchantmentDef { id: "looting", max_level: 3, categories: &[ItemCategory::Weapon], treasure: false, registry_id: 18, supported: tag::MELEE_WEAPON, exclusive_set: "" },
    EnchantmentDef { id: "sweeping_edge", max_level: 3, categories: &[ItemCategory::Weapon], treasure: false, registry_id: 37, supported: tag::SWEEPING, exclusive_set: "" },
    EnchantmentDef { id: "efficiency", max_level: 5, categories: &[ItemCategory::Tool], treasure: false, registry_id: 8, supported: tag::MINING, exclusive_set: "" },
    EnchantmentDef { id: "silk_touch", max_level: 1, categories: &[ItemCategory::Tool], treasure: false, registry_id: 34, supported: tag::MINING_LOOT, exclusive_set: "mining" },
    EnchantmentDef { id: "fortune", max_level: 3, categories: &[ItemCategory::Tool], treasure: false, registry_id: 13, supported: tag::MINING_LOOT, exclusive_set: "mining" },
    EnchantmentDef { id: "unbreaking", max_level: 3, categories: &[ItemCategory::Weapon, ItemCategory::Tool, ItemCategory::Armor, ItemCategory::Bow, ItemCategory::Trident], treasure: false, registry_id: 40, supported: tag::DURABILITY, exclusive_set: "" },
    EnchantmentDef { id: "mending", max_level: 1, categories: &[ItemCategory::Weapon, ItemCategory::Tool, ItemCategory::Armor, ItemCategory::Bow, ItemCategory::Trident], treasure: true, registry_id: 23, supported: tag::DURABILITY, exclusive_set: "" },
    EnchantmentDef { id: "power", max_level: 5, categories: &[ItemCategory::Bow], treasure: false, registry_id: 26, supported: tag::BOW, exclusive_set: "" },
    EnchantmentDef { id: "punch", max_level: 2, categories: &[ItemCategory::Bow], treasure: false, registry_id: 29, supported: tag::BOW, exclusive_set: "" },
    EnchantmentDef { id: "flame", max_level: 1, categories: &[ItemCategory::Bow], treasure: false, registry_id: 12, supported: tag::BOW, exclusive_set: "" },
    EnchantmentDef { id: "infinity", max_level: 1, categories: &[ItemCategory::Bow], treasure: false, registry_id: 16, supported: tag::BOW, exclusive_set: "" },
    EnchantmentDef { id: "luck_of_the_sea", max_level: 3, categories: &[ItemCategory::Tool], treasure: false, registry_id: 20, supported: tag::FISHING_ROD, exclusive_set: "" },
    EnchantmentDef { id: "lure", max_level: 3, categories: &[ItemCategory::Tool], treasure: false, registry_id: 22, supported: tag::FISHING_ROD, exclusive_set: "" },
    EnchantmentDef { id: "impaling", max_level: 5, categories: &[ItemCategory::Trident], treasure: false, registry_id: 15, supported: tag::TRIDENT, exclusive_set: "damage" },
    EnchantmentDef { id: "loyalty", max_level: 3, categories: &[ItemCategory::Trident], treasure: false, registry_id: 19, supported: tag::TRIDENT, exclusive_set: "" },
    EnchantmentDef { id: "riptide", max_level: 3, categories: &[ItemCategory::Trident], treasure: false, registry_id: 32, supported: tag::TRIDENT, exclusive_set: "riptide" },
    EnchantmentDef { id: "channeling", max_level: 1, categories: &[ItemCategory::Trident], treasure: false, registry_id: 5, supported: tag::TRIDENT, exclusive_set: "" },
];

/// 26.4.1 完整 `minecraft:enchantment` 注册表顺序（43 项，按资源名排序）。
pub const REGISTRY_ORDER: &[&str] = &[
    "aqua_affinity",
    "bane_of_arthropods",
    "binding_curse",
    "blast_protection",
    "breach",
    "channeling",
    "density",
    "depth_strider",
    "efficiency",
    "feather_falling",
    "fire_aspect",
    "fire_protection",
    "flame",
    "fortune",
    "frost_walker",
    "impaling",
    "infinity",
    "knockback",
    "looting",
    "loyalty",
    "luck_of_the_sea",
    "lunge",
    "lure",
    "mending",
    "multishot",
    "piercing",
    "power",
    "projectile_protection",
    "protection",
    "punch",
    "quick_charge",
    "respiration",
    "riptide",
    "sharpness",
    "silk_touch",
    "smite",
    "soul_speed",
    "sweeping_edge",
    "swift_sneak",
    "thorns",
    "unbreaking",
    "vanishing_curse",
    "wind_burst",
];

/// 26.4.1 附魔注册表 ID；未知附魔返回 `None`。
pub fn enchantment_registry_id(raw: &str) -> Option<i32> {
    let short = raw.trim().trim_start_matches("minecraft:");
    REGISTRY_ORDER
        .iter()
        .position(|name| *name == short)
        .map(|id| id as i32)
}

/// 按名称解析附魔定义（支持 `minecraft:` 前缀）。
pub fn enchantment_by_name(raw: &str) -> Option<&'static EnchantmentDef> {
    let short = raw.trim().to_ascii_lowercase();
    let short = short.strip_prefix("minecraft:").unwrap_or(&short);
    ENCHANTMENTS.iter().find(|def| def.id == short)
}

/// 物品是否可经附魔台获得至少一个非宝藏附魔。
pub fn has_table_enchantments(item_name: &str) -> bool {
    let tags = item_tags(item_name);
    tags != 0 && ENCHANTMENTS.iter().any(|def| !def.treasure && (tags & def.supported != 0))
}

/// 检查附魔是否适用于该物品（按 26.4.1 `supported_items` 标签）。
pub fn enchantment_for_item(raw: &str, item_name: &str) -> Option<&'static EnchantmentDef> {
    let tags = item_tags(item_name);
    if tags == 0 {
        return None;
    }
    let def = enchantment_by_name(raw)?;
    (tags & def.supported != 0).then_some(def)
}

/// 两个附魔是否互斥（26.4.1 `exclusive_set` 与附加互斥规则）。
pub fn enchantments_conflict(a: &str, b: &str) -> bool {
    let a = a.trim().trim_start_matches("minecraft:");
    let b = b.trim().trim_start_matches("minecraft:");
    if a == b {
        return false;
    }
    let (Some(left), Some(right)) = (enchantment_by_name(a), enchantment_by_name(b)) else {
        return false;
    };
    if !left.exclusive_set.is_empty() && left.exclusive_set == right.exclusive_set {
        return true;
    }
    matches!(
        (a, b),
        ("infinity", "mending")
            | ("mending", "infinity")
            | ("channeling", "riptide")
            | ("riptide", "channeling")
            | ("loyalty", "riptide")
            | ("riptide", "loyalty")
            | ("depth_strider", "frost_walker")
            | ("frost_walker", "depth_strider")
    )
}

/// 向物品栈添加/覆盖一个附魔，返回是否发生变化；互斥附魔会被拒绝。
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
    if stack
        .enchantments
        .iter()
        .any(|existing| enchantments_conflict(&existing.id, def.id))
    {
        return false;
    }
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

/// 附魔台随机附魔：按附魔台等级（1..=30）与确定性种子生成 1..=3 个互不冲突的适用附魔。
pub fn roll_table_enchantments(item_name: &str, table_level: i32, seed: u64) -> Vec<ItemEnchantment> {
    if item_tags(item_name) == 0 {
        return Vec::new();
    }
    let level = table_level.clamp(1, 30);
    let candidates: Vec<&EnchantmentDef> = ENCHANTMENTS
        .iter()
        .filter(|def| !def.treasure && (item_tags(item_name) & def.supported != 0))
        .collect();
    if candidates.is_empty() {
        return Vec::new();
    }
    let count = if level >= 25 { 3 } else if level >= 10 { 2 } else { 1 };
    let mut out: Vec<ItemEnchantment> = Vec::new();
    for offset in 0..count {
        let available: Vec<&EnchantmentDef> = candidates
            .iter()
            .copied()
            .filter(|def| {
                !out
                    .iter()
                    .any(|e| e.id == def.id || enchantments_conflict(&e.id, def.id))
            })
            .collect();
        let Some(def) = available
            .get((crate::random_ticks::pseudo_rand(seed ^ (offset as u64 * 0x9e37_79b9)) as usize)
                % available.len())
            .copied()
        else {
            break;
        };
        let max_by_level = (level / 10 + 1).clamp(1, def.max_level);
        let ench_level = max_by_level.max(1);
        out.push(ItemEnchantment {
            id: def.id.to_string(),
            level: ench_level,
        });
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
    fn registry_ids_match_26_4_1_alphabetical_enchantment_registry() {
        // 26.4.1 `data/minecraft/enchantment/*.json` 按资源名排序加载（43 项）。
        let vanilla_order = [
            "aqua_affinity", "bane_of_arthropods", "binding_curse", "blast_protection",
            "breach", "channeling", "density", "depth_strider", "efficiency",
            "feather_falling", "fire_aspect", "fire_protection", "flame", "fortune",
            "frost_walker", "impaling", "infinity", "knockback", "looting", "loyalty",
            "luck_of_the_sea", "lunge", "lure", "mending", "multishot", "piercing",
            "power", "projectile_protection", "protection", "punch", "quick_charge",
            "respiration", "riptide", "sharpness", "silk_touch", "smite", "soul_speed",
            "sweeping_edge", "swift_sneak", "thorns", "unbreaking", "vanishing_curse",
            "wind_burst",
        ];
        assert_eq!(REGISTRY_ORDER, vanilla_order);
        for (id, name) in vanilla_order.iter().enumerate() {
            assert_eq!(enchantment_registry_id(name), Some(id as i32), "{name}");
            assert_eq!(enchantment_registry_id(&format!("minecraft:{name}")), Some(id as i32));
        }
        assert_eq!(enchantment_registry_id("minecraft:unknown"), None);
        for def in ENCHANTMENTS {
            assert_eq!(enchantment_registry_id(def.id), Some(def.registry_id));
        }
    }

    /// 断言 26.4.1 `supported_items` 精确矩阵：允许集合与禁止集合均逐一校验。
    #[test]
    fn vanilla_26_4_1_supported_items_matrix() {
        let matrix: &[(&str, &[&str], &[&str])] = &[
            // 钻石镐：只能获得挖掘/耐久类附魔，绝无剑类/盔甲类/钓鱼类。
            (
                "minecraft:diamond_pickaxe",
                &["efficiency", "fortune", "silk_touch", "unbreaking", "mending"],
                &[
                    "sharpness", "smite", "bane_of_arthropods", "knockback", "fire_aspect",
                    "looting", "sweeping_edge", "protection", "fire_protection",
                    "feather_falling", "blast_protection", "projectile_protection",
                    "thorns", "depth_strider", "aqua_affinity", "power", "punch",
                    "flame", "infinity", "luck_of_the_sea", "lure", "impaling",
                    "loyalty", "riptide", "channeling",
                ],
            ),
            // 钻石剑：`sharp_weapon` 与 `melee_weapon`。
            (
                "minecraft:diamond_sword",
                &[
                    "sharpness", "smite", "bane_of_arthropods", "knockback",
                    "fire_aspect", "looting", "sweeping_edge", "unbreaking", "mending",
                ],
                &[
                    "efficiency", "fortune", "silk_touch", "protection", "power",
                    "luck_of_the_sea", "impaling", "aqua_affinity",
                ],
            ),
            // 钻石斧：`sharp_weapon` + `mining`，但不含 `melee_weapon` 专属附魔。
            (
                "minecraft:diamond_axe",
                &[
                    "sharpness", "smite", "bane_of_arthropods", "efficiency",
                    "fortune", "silk_touch", "unbreaking", "mending",
                ],
                &[
                    "knockback", "fire_aspect", "looting", "sweeping_edge",
                    "protection", "power", "luck_of_the_sea",
                ],
            ),
            // 胸甲：四防 + 荆棘 + 耐久；不含靴子/头盔专属。
            (
                "minecraft:diamond_chestplate",
                &[
                    "protection", "fire_protection", "blast_protection",
                    "projectile_protection", "thorns", "unbreaking", "mending",
                ],
                &[
                    "feather_falling", "depth_strider", "aqua_affinity",
                    "sharpness", "efficiency", "power",
                ],
            ),
            // 靴子：`foot_armor`。
            (
                "minecraft:diamond_boots",
                &[
                    "protection", "fire_protection", "blast_protection",
                    "projectile_protection", "thorns", "feather_falling",
                    "depth_strider", "unbreaking", "mending",
                ],
                &["aqua_affinity", "sharpness", "efficiency", "luck_of_the_sea"],
            ),
            // 头盔：`head_armor`。
            (
                "minecraft:diamond_helmet",
                &[
                    "protection", "fire_protection", "blast_protection",
                    "projectile_protection", "thorns", "aqua_affinity",
                    "unbreaking", "mending",
                ],
                &["feather_falling", "depth_strider", "sharpness", "efficiency"],
            ),
            // 弓：`bow`。
            (
                "minecraft:bow",
                &["power", "punch", "flame", "infinity", "unbreaking", "mending"],
                &["sharpness", "fortune", "protection", "luck_of_the_sea"],
            ),
            // 三叉戟：`trident`。
            (
                "minecraft:trident",
                &[
                    "impaling", "loyalty", "riptide", "channeling",
                    "unbreaking", "mending",
                ],
                &["sharpness", "power", "fortune", "protection"],
            ),
            // 钓鱼竿：`fishing`（原版不是 Tool 通用类别）。
            (
                "minecraft:fishing_rod",
                &["luck_of_the_sea", "lure", "unbreaking", "mending"],
                &["fortune", "efficiency", "sharpness", "protection"],
            ),
            // 剪刀：`mining` 但不属于 `mining_loot`。
            (
                "minecraft:shears",
                &["efficiency", "unbreaking", "mending"],
                &["fortune", "silk_touch", "sharpness", "protection"],
            ),
            // 锤（26.4.1 mace）：`fire_aspect` 仅限近战武器与锤，不能锐利。
            (
                "minecraft:mace",
                &["fire_aspect", "unbreaking", "mending"],
                &["sharpness", "sweeping_edge", "efficiency", "protection"],
            ),
        ];
        for &(item, allowed, forbidden) in matrix {
            for name in allowed {
                assert!(
                    enchantment_for_item(name, item).is_some(),
                    "{item} 应允许 {name}"
                );
            }
            for name in forbidden {
                assert!(
                    enchantment_for_item(name, item).is_none(),
                    "{item} 不应允许 {name}"
                );
            }
        }
    }

    #[test]
    fn vanilla_26_4_1_exclusive_sets_are_enforced() {
        let armor = ["protection", "fire_protection", "blast_protection", "projectile_protection"];
        let damage = ["sharpness", "smite", "bane_of_arthropods", "impaling"];
        for group in [&armor, &damage] {
            for a in group {
                for b in group {
                    assert_eq!(
                        enchantments_conflict(a, b),
                        a != b,
                        "{a} vs {b}"
                    );
                }
            }
        }
        assert!(enchantments_conflict("fortune", "silk_touch"));
        assert!(enchantments_conflict("silk_touch", "fortune"));
        assert!(enchantments_conflict("riptide", "loyalty"));
        assert!(enchantments_conflict("riptide", "channeling"));
        assert!(enchantments_conflict("infinity", "mending"));
        // 非互斥组合可以同时存在。
        for (a, b) in [
            ("sharpness", "unbreaking"),
            ("protection", "thorns"),
            ("efficiency", "fortune"),
            ("power", "infinity"),
            ("looting", "fire_aspect"),
        ] {
            assert!(!enchantments_conflict(a, b), "{a} vs {b}");
            assert!(!enchantments_conflict(b, a), "{b} vs {a}");
        }
    }

    #[test]
    fn apply_and_roll_enchantments() {
        let r = crate::registry::Registry::get();
        let mut stack = ItemStack::new(r.item_id("minecraft:diamond_sword").unwrap(), 1);
        assert!(apply_enchantment(&mut stack, "sharpness", 9));
        assert_eq!(stack.enchantments[0].level, 5);
        assert!(!apply_enchantment(&mut stack, "sharpness", 5));
        assert!(!apply_enchantment(&mut stack, "smite", 5));
        assert!(apply_enchantment(&mut stack, "unbreaking", 3));
        assert_eq!(stack.enchantments.len(), 2);

        let mut armor = ItemStack::new(r.item_id("minecraft:diamond_chestplate").unwrap(), 1);
        assert!(apply_enchantment(&mut armor, "protection", 4));
        assert!(!apply_enchantment(&mut armor, "fire_protection", 4));
        assert!(!apply_enchantment(&mut armor, "blast_protection", 4));
        assert_eq!(armor.enchantments.len(), 1);
        assert_eq!(armor.enchantments[0].id, "protection");
        assert_eq!(armor.enchantments[0].level, 4);

        // 附魔台不生成宝藏附魔、冲突附魔或错误类别附魔。
        for &(item, table_level) in &[
            ("minecraft:diamond_pickaxe", 30),
            ("minecraft:diamond_sword", 30),
            ("minecraft:diamond_chestplate", 20),
            ("minecraft:bow", 10),
            ("minecraft:trident", 30),
            ("minecraft:fishing_rod", 15),
        ] {
            let rolled = roll_table_enchantments(item, table_level, 12345);
            assert!(rolled.len() >= 2 && rolled.len() <= 3, "{item}");
            for e in &rolled {
                let def = enchantment_for_item(&e.id, item).unwrap_or_else(|| panic!("{item} got {}", e.id));
                assert!(!def.treasure, "table must not roll treasure {}", e.id);
                assert!((1..=def.max_level).contains(&e.level));
            }
            for (i, a) in rolled.iter().enumerate() {
                for b in &rolled[i + 1..] {
                    assert!(!enchantments_conflict(&a.id, &b.id), "{item}: {} vs {}", a.id, b.id);
                    assert_ne!(a.id, b.id);
                }
            }
        }
        assert!(roll_table_enchantments("minecraft:stone", 30, 12345).is_empty());
    }

    #[test]
    fn only_items_with_table_enchantments_show_options() {
        assert!(has_table_enchantments("minecraft:diamond_pickaxe"));
        assert!(has_table_enchantments("minecraft:diamond_sword"));
        assert!(has_table_enchantments("minecraft:diamond_chestplate"));
        assert!(has_table_enchantments("minecraft:fishing_rod"));
        assert!(!has_table_enchantments("minecraft:stone"));
        assert!(!has_table_enchantments("minecraft:carved_pumpkin"));
        assert!(!has_table_enchantments("minecraft:compass"));
        assert_eq!(item_tags("minecraft:carved_pumpkin") & tag::DURABILITY, 0);
    }
}
