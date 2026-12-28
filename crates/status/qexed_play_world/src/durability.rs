//! 工具/武器耐久映射与消耗（`DataComponentPatch` `Damage` 组件，0 起递增，达到上限时损坏）。

use crate::player::PlayerSession;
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
}
