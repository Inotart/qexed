//! 锻造台：下界合金升级模板 + 钻石装备 + 下界合金锭 → 下界合金装备。
//!
//! 菜单槽位：0 模板、1 基础物品、2 附加材料、3 产物、4..39 玩家背包；
//! 窗口 28 / 菜单类型 22（26.4.1 `smithing`）。

use crate::codec::{
    PACKET_CONTAINER_SET_CONTENT, PACKET_OPEN_SCREEN, container_set_content_window_payload,
    open_screen_payload,
};
use crate::player::{Inventory, ItemStack};
use crate::registry::Registry;

pub const SMITHING_WINDOW_ID: i32 = 28;
/// 26.4.1 `menus` 注册表顺序：22 = `smithing`。
pub const SMITHING_MENU_TYPE: i32 = 22;

#[derive(Debug, Clone, Default)]
pub struct SmithingSession {
    pub dimension: String,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub template: ItemStack,
    pub base: ItemStack,
    pub addition: ItemStack,
}

const NETHERITE_UPGRADES: [(&str, &str); 9] = [
    ("diamond_sword", "netherite_sword"),
    ("diamond_pickaxe", "netherite_pickaxe"),
    ("diamond_axe", "netherite_axe"),
    ("diamond_shovel", "netherite_shovel"),
    ("diamond_hoe", "netherite_hoe"),
    ("diamond_helmet", "netherite_helmet"),
    ("diamond_chestplate", "netherite_chestplate"),
    ("diamond_leggings", "netherite_leggings"),
    ("diamond_boots", "netherite_boots"),
];

fn short_name(stack: &ItemStack) -> Option<&'static str> {
    let name = Registry::get().item(stack.item)?.name;
    Some(name.strip_prefix("minecraft:").unwrap_or(name))
}

/// 计算锻造产物：模板 + 钻石装备 + 下界合金锭；保留附魔/名称/Lore/耐久/组件。
pub fn smith(template: &ItemStack, base: &ItemStack, addition: &ItemStack) -> Option<ItemStack> {
    if template.is_empty()
        || base.is_empty()
        || addition.is_empty()
        || base.count != 1
    {
        return None;
    }
    if short_name(template)? != "netherite_upgrade_smithing_template"
        || short_name(addition)? != "netherite_ingot"
    {
        return None;
    }
    let base_name = short_name(base)?;
    let target = NETHERITE_UPGRADES
        .iter()
        .find(|(diamond, _)| *diamond == base_name)
        .map(|(_, netherite)| *netherite)?;
    let mut result = base.clone();
    result.item = Registry::get().item_id(&format!("minecraft:{target}"))?;
    result.count = 1;
    Some(result)
}

pub fn smithing_open_frames() -> Vec<(&'static str, Vec<u8>)> {
    vec![(
        PACKET_OPEN_SCREEN,
        open_screen_payload(SMITHING_WINDOW_ID, SMITHING_MENU_TYPE, "Upgrade Gear"),
    )]
}

/// 锻造台 40 槽：0 模板、1 基础、2 附加、3 产物、4..30 主背包、31..39 快捷栏。
pub fn smithing_content_payload(
    session: &SmithingSession,
    inventory: &Inventory,
) -> Vec<u8> {
    let empty = ItemStack::empty();
    let mut slots = vec![empty.clone(); 40];
    slots[0] = session.template.clone();
    slots[1] = session.base.clone();
    slots[2] = session.addition.clone();
    slots[3] = smith(&session.template, &session.base, &session.addition)
        .unwrap_or_else(ItemStack::empty);
    for i in 0..27 {
        slots[4 + i] = inventory.get(9 + i);
    }
    for i in 0..9 {
        slots[31 + i] = inventory.get(i);
    }
    container_set_content_window_payload(SMITHING_WINDOW_ID, 0, &slots, &empty)
}

pub fn smithing_content_frame(
    session: &SmithingSession,
    inventory: &Inventory,
) -> (&'static str, Vec<u8>) {
    (
        PACKET_CONTAINER_SET_CONTENT,
        smithing_content_payload(session, inventory),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use qexed_plugin_api::ItemEnchantment;

    fn item(name: &str) -> ItemStack {
        ItemStack::new(Registry::get().item_id(name).unwrap(), 1)
    }

    #[test]
    fn upgrades_diamond_gear_and_preserves_components() {
        let mut sword = item("minecraft:diamond_sword");
        sword.damage = Some(42);
        sword.name = "Excalibur".to_string();
        sword.enchantments.push(ItemEnchantment {
            id: "sharpness".to_string(),
            level: 4,
        });
        let out = smith(
            &item("minecraft:netherite_upgrade_smithing_template"),
            &sword,
            &item("minecraft:netherite_ingot"),
        )
        .expect("netherite sword");
        assert_eq!(
            out.item,
            Registry::get().item_id("minecraft:netherite_sword").unwrap()
        );
        assert_eq!(out.damage, Some(42));
        assert_eq!(out.name, "Excalibur");
        assert_eq!(out.enchantments, sword.enchantments);
    }

    #[test]
    fn rejects_wrong_template_material_or_base() {
        let template = item("minecraft:netherite_upgrade_smithing_template");
        let ingot = item("minecraft:netherite_ingot");
        let diamond_sword = item("minecraft:diamond_sword");
        assert!(smith(&template, &diamond_sword, &ingot).is_some());
        assert!(smith(&ItemStack::empty(), &diamond_sword, &ingot).is_none());
        assert!(smith(&template, &item("minecraft:iron_sword"), &ingot).is_none());
        assert!(smith(&template, &diamond_sword, &item("minecraft:gold_ingot")).is_none());
    }
}
