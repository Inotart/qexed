//! 砂轮：移除附魔（可合并两个同物品并恢复耐久），取产物时返还经验。
//!
//! 菜单槽位：0/1 输入、2 产物、3..38 玩家背包；窗口 27 / 菜单类型 16（26.4.1 `grindstone`）。

use crate::codec::{
    PACKET_CONTAINER_SET_CONTENT, PACKET_OPEN_SCREEN, container_set_content_window_payload,
    open_screen_payload,
};
use crate::durability::tool_max_damage;
use crate::player::{Inventory, ItemStack};
use crate::registry::Registry;

pub const GRINDSTONE_WINDOW_ID: i32 = 27;
/// 26.4.1 `menus` 注册表顺序：16 = `grindstone`。
pub const GRINDSTONE_MENU_TYPE: i32 = 16;

#[derive(Debug, Clone, Default)]
pub struct GrindstoneSession {
    pub dimension: String,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub left: ItemStack,
    pub right: ItemStack,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrindstoneResult {
    pub stack: ItemStack,
    /// 取产物时返还的经验值（附魔等级总和）。
    pub xp: i32,
}

fn item_name(stack: &ItemStack) -> Option<&'static str> {
    let name = Registry::get().item(stack.item)?.name;
    Some(name.strip_prefix("minecraft:").unwrap_or(name))
}

fn enchant_xp(stack: &ItemStack) -> i32 {
    stack
        .enchantments
        .iter()
        .map(|enchantment| enchantment.level.max(0))
        .sum()
}

/// 计算砂轮产物：左槽可单独移除附魔，或与右槽同物品合并并移除全部附魔。
pub fn grind(left: &ItemStack, right: &ItemStack) -> Option<GrindstoneResult> {
    if left.is_empty() || left.count != 1 {
        return None;
    }
    let mut result = left.clone();
    let mut xp = enchant_xp(left);
    if right.is_empty() {
        if result.enchantments.is_empty() {
            return None;
        }
        result.enchantments.clear();
        return Some(GrindstoneResult { stack: result, xp });
    }
    if right.count != 1 || left.item != right.item || left.potion != right.potion {
        return None;
    }
    if left.enchantments.is_empty() && right.enchantments.is_empty() {
        let left_name = item_name(left)?;
        let max_damage = tool_max_damage(&format!("minecraft:{left_name}"))?;
        let d1 = left.damage.unwrap_or(0).max(0);
        let d2 = right.damage.unwrap_or(0).max(0);
        if (d1 + d2 - max_damage).max(0) == d1 {
            return None;
        }
    }
    xp += enchant_xp(right);
    result.enchantments.clear();
    if let Some(max_damage) = item_name(left)
        .and_then(|name| tool_max_damage(&format!("minecraft:{name}")))
    {
        let d1 = left.damage.unwrap_or(0).max(0);
        let d2 = right.damage.unwrap_or(0).max(0);
        let merged = (d1 + d2 - max_damage).max(0);
        result.damage = (merged > 0).then_some(merged);
    }
    Some(GrindstoneResult { stack: result, xp })
}

pub fn grindstone_open_frames() -> Vec<(&'static str, Vec<u8>)> {
    vec![(
        PACKET_OPEN_SCREEN,
        open_screen_payload(GRINDSTONE_WINDOW_ID, GRINDSTONE_MENU_TYPE, "Grindstone"),
    )]
}

/// 砂轮 39 槽：0 左输入、1 右输入、2 产物、3..29 主背包、30..38 快捷栏。
pub fn grindstone_content_payload(
    session: &GrindstoneSession,
    inventory: &Inventory,
) -> Vec<u8> {
    let empty = ItemStack::empty();
    let mut slots = vec![empty.clone(); 39];
    slots[0] = session.left.clone();
    slots[1] = session.right.clone();
    slots[2] = grind(&session.left, &session.right)
        .map(|result| result.stack)
        .unwrap_or_else(ItemStack::empty);
    for i in 0..27 {
        slots[3 + i] = inventory.get(9 + i);
    }
    for i in 0..9 {
        slots[30 + i] = inventory.get(i);
    }
    container_set_content_window_payload(GRINDSTONE_WINDOW_ID, 0, &slots, &empty)
}

pub fn grindstone_content_frame(
    session: &GrindstoneSession,
    inventory: &Inventory,
) -> (&'static str, Vec<u8>) {
    (
        PACKET_CONTAINER_SET_CONTENT,
        grindstone_content_payload(session, inventory),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use qexed_plugin_api::ItemEnchantment;

    fn sword(damage: Option<i32>, enchants: &[(&str, i32)]) -> ItemStack {
        let r = Registry::get();
        let mut stack = ItemStack::new(r.item_id("minecraft:diamond_sword").unwrap(), 1);
        stack.damage = damage;
        stack.enchantments = enchants
            .iter()
            .map(|(id, level)| ItemEnchantment {
                id: (*id).to_string(),
                level: *level,
            })
            .collect();
        stack
    }

    #[test]
    fn removes_enchantments_and_reports_xp() {
        let left = sword(Some(100), &[("sharpness", 3), ("unbreaking", 2)]);
        let out = grind(&left, &ItemStack::empty()).unwrap();
        assert!(out.stack.enchantments.is_empty());
        assert_eq!(out.stack.damage, Some(100));
        assert_eq!(out.xp, 5);
        assert!(grind(&sword(None, &[]), &ItemStack::empty()).is_none());
    }

    #[test]
    fn merges_same_item_removes_all_enchants_and_combines_xp() {
        let left = sword(Some(100), &[("sharpness", 2)]);
        let right = sword(Some(100), &[("unbreaking", 1)]);
        let out = grind(&left, &right).unwrap();
        assert!(out.stack.enchantments.is_empty());
        assert_eq!(out.stack.damage, None);
        assert_eq!(out.xp, 3);
        let other = ItemStack::new(Registry::get().item_id("minecraft:iron_sword").unwrap(), 1);
        assert!(grind(&left, &other).is_none());
    }
}
