//! 工具/武器耐久映射与消耗（`DataComponentPatch` `Damage` 组件，0 起递增，达到上限时损坏）。

use crate::player::{ItemStack, PlayerSession};
use crate::registry::Registry;

/// 返回物品名对应的最大耐久（最后一次使用使 `damage >= max` 时损坏）；非耐久物品返回 `None`。
pub fn tool_max_damage(item_name: &str) -> Option<i32> {
    let short = item_name.strip_prefix("minecraft:").unwrap_or(item_name);
    for (prefix, material_max) in [
        ("wooden_", 59),
        ("stone_", 131),
        ("iron_", 250),
        ("golden_", 32),
        ("diamond_", 1561),
        ("netherite_", 2031),
    ] {
        if let Some(kind) = short.strip_prefix(prefix)
            && matches!(kind, "pickaxe" | "shovel" | "axe" | "hoe" | "sword")
        {
            return Some(material_max);
        }
    }
    match short {
        "shears" => Some(238),
        "flint_and_steel" => Some(64),
        "fishing_rod" => Some(64),
        "bow" => Some(384),
        "crossbow" => Some(465),
        "trident" => Some(250),
        "elytra" => Some(432),
        "shield" => Some(336),
        "brush" => Some(64),
        "mace" => Some(500),
        _ => None,
    }
}

/// 对生存模式主手物品消耗 1 点耐久（达到上限时移出该槽）；返回是否发生变化。
pub fn wear_selected_tool(registry: &Registry, session: &mut PlayerSession) -> bool {
    if !session.game_mode.is_survival_like() || session.survival.dead {
        return false;
    }
    let slot_index = session.inventory.selected_index();
    let stack = session.inventory.get(slot_index);
    if stack.is_empty() || stack.count <= 0 {
        return false;
    }
    let Some(info) = registry.item(stack.item) else {
        return false;
    };
    let Some(max_damage) = tool_max_damage(info.name) else {
        return false;
    };
    let mut updated = stack;
    let next = updated.damage.unwrap_or(0).max(0) + 1;
    if next >= max_damage {
        updated = crate::player::ItemStack::empty();
    } else {
        updated.damage = Some(next);
    }
    session.inventory.set(slot_index, updated);
    true
}

/// 工具在目标方块上的挖掘速度倍率（不匹配/徒手返回 `None`，效率附魔叠加）。
pub fn dig_speed(
    registry: &Registry,
    stack: &ItemStack,
    block_state_name: &str,
) -> Option<f32> {
    if stack.is_empty() {
        return None;
    }
    let item_name = registry.item(stack.item)?.name;
    let item = item_name.strip_prefix("minecraft:").unwrap_or(item_name);
    let block_base = block_state_name.split('[').next().unwrap_or(block_state_name);
    let block = block_base.strip_prefix("minecraft:").unwrap_or(block_base);
    let is_ore = block.ends_with("_ore");
    let pickaxe_block = is_ore
        || matches!(
            block,
            "stone"
                | "cobblestone"
                | "deepslate"
                | "cobbled_deepslate"
                | "netherrack"
                | "ancient_debris"
                | "obsidian"
                | "iron_block"
                | "gold_block"
                | "diamond_block"
                | "emerald_block"
                | "lapis_block"
                | "redstone_block"
                | "coal_block"
                | "copper_block"
                | "netherite_block"
                | "bricks"
                | "stone_bricks"
                | "mud_bricks"
                | "nether_bricks"
                | "sandstone"
                | "red_sandstone"
                | "furnace"
                | "blast_furnace"
                | "smoker"
                | "terracotta"
                | "granite"
                | "diorite"
                | "andesite"
        )
        || block.ends_with("_terracotta")
        || block.ends_with("_glazed_terracotta");
    let axe_block = block.ends_with("_log")
        || block.ends_with("_wood")
        || block.ends_with("_planks")
        || block.ends_with("_fence")
        || block.ends_with("_fence_gate")
        || block.ends_with("_door")
        || block.ends_with("_trapdoor")
        || block.ends_with("_slab")
        || block.ends_with("_stairs")
        || matches!(
            block,
            "crafting_table" | "chest" | "trapped_chest" | "barrel" | "bookshelf" | "pumpkin" | "melon"
        );
    let shovel_block = matches!(
        block,
        "dirt"
            | "grass_block"
            | "sand"
            | "red_sand"
            | "gravel"
            | "clay"
            | "soul_sand"
            | "soul_soil"
            | "snow"
            | "snow_block"
            | "farmland"
            | "podzol"
            | "mycelium"
            | "mud"
            | "muddy_mangrove_roots"
            | "rooted_dirt"
    ) || block.ends_with("_concrete_powder");
    let hoe_block = block.ends_with("_leaves")
        || matches!(
            block,
            "hay_block" | "moss_block" | "sponge" | "wet_sponge" | "dried_kelp_block" | "target" | "shroomlight" | "nether_wart_block" | "warped_wart_block"
        );
    let shears_block = block.ends_with("_leaves")
        || block.ends_with("_wool")
        || matches!(block, "cobweb" | "vine" | "glow_lichen");
    let speed = if item == "shears" && shears_block {
        Some(15.0_f32)
    } else if let Some(kind) = item.strip_prefix("wooden_") {
        material_speed(kind, 2.0, block, pickaxe_block, axe_block, shovel_block, hoe_block)
    } else if let Some(kind) = item.strip_prefix("stone_") {
        material_speed(kind, 4.0, block, pickaxe_block, axe_block, shovel_block, hoe_block)
    } else if let Some(kind) = item.strip_prefix("iron_") {
        material_speed(kind, 6.0, block, pickaxe_block, axe_block, shovel_block, hoe_block)
    } else if let Some(kind) = item.strip_prefix("diamond_") {
        material_speed(kind, 8.0, block, pickaxe_block, axe_block, shovel_block, hoe_block)
    } else if let Some(kind) = item.strip_prefix("netherite_") {
        material_speed(kind, 9.0, block, pickaxe_block, axe_block, shovel_block, hoe_block)
    } else if let Some(kind) = item.strip_prefix("golden_") {
        material_speed(kind, 12.0, block, pickaxe_block, axe_block, shovel_block, hoe_block)
    } else {
        None
    }?;
    let efficiency = stack
        .enchantments
        .iter()
        .find(|enchantment| enchantment.id == "efficiency")
        .map(|enchantment| {
            let level = enchantment.level.max(1);
            (level * level + 1) as f32
        })
        .unwrap_or(0.0);
    Some(speed + efficiency)
}

fn material_speed(
    kind: &str,
    base: f32,
    _block: &str,
    pickaxe_block: bool,
    axe_block: bool,
    shovel_block: bool,
    hoe_block: bool,
) -> Option<f32> {
    let matches = match kind {
        "pickaxe" => pickaxe_block,
        "axe" => axe_block,
        "shovel" => shovel_block,
        "hoe" => hoe_block,
        _ => false,
    };
    matches.then_some(base)
}

/// 玩家手持武器/工具的攻击伤害（原版剑基础伤害 + 锋利附魔加成）。
pub fn attack_damage(stack: &ItemStack, registry: &Registry) -> f32 {
    let Some(info) = registry.item(stack.item) else {
        return 1.0;
    };
    let name = info.name.strip_prefix("minecraft:").unwrap_or(info.name);
    let sword_bonus = if name.ends_with("_sword") {
        if name.starts_with("wooden_") || name.starts_with("golden_") {
            4.0
        } else if name.starts_with("stone_") {
            5.0
        } else if name.starts_with("iron_") {
            6.0
        } else if name.starts_with("diamond_") {
            7.0
        } else if name.starts_with("netherite_") {
            8.0
        } else {
            0.0
        }
    } else if name == "mace" {
        5.0
    } else {
        0.0
    };
    let sharpness = stack
        .enchantments
        .iter()
        .find(|enchantment| enchantment.id == "sharpness")
        .map(|enchantment| 1.25 * enchantment.level.max(1) as f32)
        .unwrap_or(0.0);
    1.0 + sword_bonus + sharpness
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durability_lookup_covers_tool_tiers_and_specials() {
        assert_eq!(tool_max_damage("minecraft:wooden_pickaxe"), Some(59));
        assert_eq!(tool_max_damage("minecraft:stone_axe"), Some(131));
        assert_eq!(tool_max_damage("minecraft:iron_shovel"), Some(250));
        assert_eq!(tool_max_damage("minecraft:golden_hoe"), Some(32));
        assert_eq!(tool_max_damage("minecraft:diamond_sword"), Some(1561));
        assert_eq!(tool_max_damage("minecraft:netherite_pickaxe"), Some(2031));
        assert_eq!(tool_max_damage("minecraft:shears"), Some(238));
        assert_eq!(tool_max_damage("minecraft:flint_and_steel"), Some(64));
        assert_eq!(tool_max_damage("minecraft:bow"), Some(384));
        assert_eq!(tool_max_damage("minecraft:diamond"), None);
        assert_eq!(tool_max_damage("minecraft:stone"), None);
        assert_eq!(tool_max_damage("minecraft:wooden_button"), None);
    }

    #[test]
    fn dig_speed_matches_tools_and_efficiency() {
        let r = Registry::get();
        let pick = ItemStack::new(r.item_id("minecraft:diamond_pickaxe").unwrap(), 1);
        assert_eq!(dig_speed(r, &pick, "minecraft:stone"), Some(8.0));
        assert_eq!(dig_speed(r, &pick, "minecraft:oak_planks"), None);
        let axe = ItemStack::new(r.item_id("minecraft:iron_axe").unwrap(), 1);
        assert_eq!(dig_speed(r, &axe, "minecraft:oak_log[axis=y]"), Some(6.0));
        let shovel = ItemStack::new(r.item_id("minecraft:stone_shovel").unwrap(), 1);
        assert_eq!(dig_speed(r, &shovel, "minecraft:dirt"), Some(4.0));
        let shears = ItemStack::new(r.item_id("minecraft:shears").unwrap(), 1);
        assert_eq!(dig_speed(r, &shears, "minecraft:oak_leaves[distance=1]"), Some(15.0));
        let mut eff = pick.clone();
        eff.enchantments.push(qexed_plugin_api::ItemEnchantment {
            id: "efficiency".to_string(),
            level: 3,
        });
        assert_eq!(dig_speed(r, &eff, "minecraft:stone"), Some(18.0));
        assert_eq!(dig_speed(r, &ItemStack::empty(), "minecraft:stone"), None);
        assert_eq!(attack_damage(&ItemStack::empty(), r), 1.0);
        let sword = ItemStack::new(r.item_id("minecraft:diamond_sword").unwrap(), 1);
        assert_eq!(attack_damage(&sword, r), 8.0);
        let mut sharp = sword.clone();
        sharp.enchantments.push(qexed_plugin_api::ItemEnchantment {
            id: "sharpness".to_string(),
            level: 2,
        });
        assert_eq!(attack_damage(&sharp, r), 10.5);
    }
}
