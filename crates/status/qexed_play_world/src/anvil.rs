//! 铁砧：同物品耐久合并/材料修复、附魔合并与重命名（简化原版规则）。
//!
//! 菜单槽位：0 左输入、1 右输入、2 产物，3..38 为玩家背包；客户端属性 0 为等级消耗。
//! 纯逻辑 [`combine`] 与网络层解耦，便于单测与后续事件钩子复用。

use qexed_plugin_api::ItemEnchantment;

use crate::codec::{
    PACKET_CONTAINER_SET_CONTENT, PACKET_CONTAINER_SET_DATA, PACKET_OPEN_SCREEN,
    container_set_content_window_payload, open_screen_payload,
};
use crate::durability::tool_max_damage;
use crate::enchantment::{enchantment_by_name, enchantment_for_item};
use crate::furnace::container_set_data_payload;
use crate::player::{Inventory, ItemStack};
use crate::registry::Registry;

pub const ANVIL_WINDOW_ID: i32 = 24;
/// 26.4.1 `menus` 注册表顺序：9 = `anvil`。
pub const ANVIL_MENU_TYPE: i32 = 9;
/// 原版"过于昂贵"阈值。
pub const TOO_EXPENSIVE_COST: i32 = 40;
const MAX_NAME_CHARS: usize = 50;

/// 玩家当前打开的铁砧会话（输入槽与重命名文本随玩家保存，关闭时返还输入物品）。
#[derive(Debug, Clone, Default)]
pub struct AnvilSession {
    pub dimension: String,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub left: ItemStack,
    pub right: ItemStack,
    /// `None` 表示未改名；`Some("")` 表示清除自定义名称。
    pub rename: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnvilResult {
    pub stack: ItemStack,
    pub cost: i32,
    /// 取得产物时是否消耗右槽 1 个物品。
    pub consume_right: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnvilError {
    NoChange,
    TooExpensive,
}

fn short_name(name: &str) -> &str {
    name.strip_prefix("minecraft:").unwrap_or(name)
}

fn clamp_name(raw: &str) -> String {
    raw.trim().chars().take(MAX_NAME_CHARS).collect()
}

/// 附魔互斥组（简化原版）；`a == b` 不视为冲突。
pub fn enchantments_conflict(a: &str, b: &str) -> bool {
    let a = short_name(a);
    let b = short_name(b);
    if a == b {
        return false;
    }
    let damage = |name: &str| matches!(name, "sharpness" | "smite" | "bane_of_arthropods");
    if damage(a) && damage(b) {
        return true;
    }
    let protection = |name: &str| {
        matches!(
            name,
            "protection" | "fire_protection" | "blast_protection" | "projectile_protection"
        )
    };
    if protection(a) && protection(b) {
        return true;
    }
    matches!(
        (a, b),
        ("silk_touch", "fortune")
            | ("fortune", "silk_touch")
            | ("infinity", "mending")
            | ("mending", "infinity")
            | ("channeling", "riptide")
            | ("riptide", "channeling")
            | ("loyalty", "riptide")
            | ("riptide", "loyalty")
    )
}

/// 物品是否可由 `material_name` 在铁砧上修复。
pub fn matches_repair_material(item_name: &str, material_name: &str) -> bool {
    let item = short_name(item_name);
    let material = short_name(material_name);
    let is_gear = item.ends_with("_sword")
        || item.ends_with("_pickaxe")
        || item.ends_with("_axe")
        || item.ends_with("_shovel")
        || item.ends_with("_hoe")
        || item.ends_with("_helmet")
        || item.ends_with("_chestplate")
        || item.ends_with("_leggings")
        || item.ends_with("_boots");
    if !is_gear {
        return matches!((item, material), ("elytra", "phantom_membrane"));
    }
    if item.starts_with("wooden_") {
        return material.ends_with("_planks");
    }
    if item.starts_with("stone_") {
        return matches!(material, "cobblestone" | "cobbled_deepslate");
    }
    if item.starts_with("iron_") || item.starts_with("chainmail_") {
        return material == "iron_ingot";
    }
    if item.starts_with("golden_") {
        return material == "gold_ingot";
    }
    if item.starts_with("diamond_") {
        return material == "diamond";
    }
    if item.starts_with("netherite_") {
        return material == "netherite_ingot";
    }
    if item.starts_with("leather_") {
        return material == "leather";
    }
    if item == "turtle_helmet" {
        return material == "turtle_scute";
    }
    false
}

fn item_short_name(stack: &ItemStack) -> String {
    Registry::get()
        .item(stack.item)
        .map(|info| info.name.to_string())
        .unwrap_or_default()
}

fn merge_enchantments(
    result: &mut ItemStack,
    right: &[ItemEnchantment],
    item_name: &str,
) -> (bool, i32) {
    let mut changed = false;
    let mut cost = 0;
    for incoming in right {
        let Some(def) = enchantment_by_name(&incoming.id) else {
            continue;
        };
        let level = incoming.level.clamp(1, def.max_level);
        if !item_name.is_empty() && enchantment_for_item(&incoming.id, item_name).is_none() {
            continue;
        }
        if let Some(existing) = result
            .enchantments
            .iter_mut()
            .find(|e| short_name(&e.id) == def.id)
        {
            let next = if level == existing.level {
                (existing.level + 1).min(def.max_level)
            } else {
                level.max(existing.level)
            };
            if next > existing.level {
                cost += (next - existing.level) * 2;
                existing.level = next;
                changed = true;
            }
            continue;
        }
        let conflicts = result.enchantments.iter().any(|existing| {
            enchantments_conflict(&existing.id, &incoming.id)
        });
        if conflicts {
            continue;
        }
        result.enchantments.push(ItemEnchantment {
            id: def.id.to_string(),
            level,
        });
        cost += level * 2;
        changed = true;
    }
    (changed, cost)
}

/// 计算铁砧产物与等级消耗；无可执行操作或过于昂贵时返回错误。
pub fn combine(
    left: &ItemStack,
    right: &ItemStack,
    rename: Option<&str>,
) -> Result<AnvilResult, AnvilError> {
    if left.is_empty() {
        return Err(AnvilError::NoChange);
    }
    let left_name = item_short_name(left);
    let desired_name = match rename {
        Some(raw) => clamp_name(raw),
        None => left.name.clone(),
    };
    let renamed = desired_name != left.name;

    if right.is_empty() {
        if !renamed {
            return Err(AnvilError::NoChange);
        }
        let mut result = left.clone();
        result.name = desired_name;
        return Ok(AnvilResult {
            stack: result,
            cost: 1,
            consume_right: false,
        });
    }

    if left.count != 1 || right.count <= 0 {
        return Err(AnvilError::NoChange);
    }
    let right_name = item_short_name(right);

    // 材料修复：每次消耗 1 个材料，恢复最大耐久的 25%。
    if matches_repair_material(&left_name, &right_name) {
        let Some(max_damage) = tool_max_damage(&left_name) else {
            return Err(AnvilError::NoChange);
        };
        let damage = left.damage.unwrap_or(0).max(0);
        let repaired = (damage - (max_damage / 4).max(1)).max(0);
        if repaired == damage && !renamed {
            return Err(AnvilError::NoChange);
        }
        let mut result = left.clone();
        result.name = desired_name;
        result.damage = (repaired > 0).then_some(repaired);
        let cost = 1 + i32::from(renamed);
        if cost >= TOO_EXPENSIVE_COST {
            return Err(AnvilError::TooExpensive);
        }
        return Ok(AnvilResult {
            stack: result,
            cost,
            consume_right: true,
        });
    }

    if left.item != right.item || left.potion != right.potion {
        return Err(AnvilError::NoChange);
    }

    let mut result = left.clone();
    result.name = desired_name;

    let mut durability_changed = false;
    if let Some(max_damage) = tool_max_damage(&left_name) {
        let d1 = left.damage.unwrap_or(0).max(0);
        let d2 = right.damage.unwrap_or(0).max(0);
        let merged = (d1 + d2 - max_damage).max(0);
        if merged != d1 {
            result.damage = (merged > 0).then_some(merged);
            durability_changed = true;
        }
    }

    let (enchant_changed, enchant_cost) =
        merge_enchantments(&mut result, &right.enchantments, &left_name);
    if !durability_changed && !enchant_changed && !renamed {
        return Err(AnvilError::NoChange);
    }
    let base = if durability_changed || enchant_changed { 2 } else { 1 };
    let cost = base + enchant_cost + i32::from(renamed);
    if cost >= TOO_EXPENSIVE_COST {
        return Err(AnvilError::TooExpensive);
    }
    Ok(AnvilResult {
        stack: result,
        cost,
        consume_right: true,
    })
}

/// 菜单预览（失败时不显示产物）。
pub fn preview(session: &AnvilSession) -> Option<AnvilResult> {
    combine(
        &session.left,
        &session.right,
        session.rename.as_deref(),
    )
    .ok()
}

pub fn anvil_open_frames() -> Vec<(&'static str, Vec<u8>)> {
    vec![(
        PACKET_OPEN_SCREEN,
        open_screen_payload(ANVIL_WINDOW_ID, ANVIL_MENU_TYPE, "Repair & Name"),
    )]
}

/// 铁砧 39 槽内容帧：0 左输入、1 右输入、2 产物、3..29 主背包、30..38 快捷栏。
pub fn anvil_content_payload(session: &AnvilSession, inventory: &Inventory) -> Vec<u8> {
    let empty = ItemStack::empty();
    let mut slots = vec![empty.clone(); 39];
    slots[0] = session.left.clone();
    slots[1] = session.right.clone();
    slots[2] = preview(session)
        .map(|result| result.stack)
        .unwrap_or_else(ItemStack::empty);
    for i in 0..27 {
        slots[3 + i] = inventory.get(9 + i);
    }
    for i in 0..9 {
        slots[30 + i] = inventory.get(i);
    }
    container_set_content_window_payload(ANVIL_WINDOW_ID, 0, &slots, &empty)
}

/// `container_set_data` 属性 0：显示所需等级（过于昂贵时固定为 40）。
pub fn anvil_cost_frame(session: &AnvilSession) -> (&'static str, Vec<u8>) {
    let cost = match combine(
        &session.left,
        &session.right,
        session.rename.as_deref(),
    ) {
        Ok(result) => result.cost,
        Err(AnvilError::TooExpensive) => TOO_EXPENSIVE_COST,
        Err(AnvilError::NoChange) => 0,
    };
    (
        PACKET_CONTAINER_SET_DATA,
        container_set_data_payload(ANVIL_WINDOW_ID, 0, cost as i16),
    )
}

pub fn anvil_content_frame(
    session: &AnvilSession,
    inventory: &Inventory,
) -> (&'static str, Vec<u8>) {
    (
        PACKET_CONTAINER_SET_CONTENT,
        anvil_content_payload(session, inventory),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enchant(id: &str, level: i32) -> ItemEnchantment {
        ItemEnchantment {
            id: id.to_string(),
            level,
        }
    }

    fn sword(damage: Option<i32>) -> ItemStack {
        let r = Registry::get();
        let mut stack = ItemStack::new(r.item_id("minecraft:diamond_sword").unwrap(), 1);
        stack.damage = damage;
        stack
    }

    #[test]
    fn rename_only_costs_one_level() {
        let left = sword(None);
        let out = combine(&left, &ItemStack::empty(), Some("Excalibur")).unwrap();
        assert_eq!(out.stack.name, "Excalibur");
        assert_eq!(out.cost, 1);
        assert!(!out.consume_right);
        assert!(matches!(
            combine(&left, &ItemStack::empty(), Some("")),
            Err(AnvilError::NoChange)
        ));
        // 清空自定义名称需要已有名称。
        let mut named = left.clone();
        named.name = "Old".to_string();
        let cleared = combine(&named, &ItemStack::empty(), Some("")).unwrap();
        assert!(cleared.stack.name.is_empty());
    }

    #[test]
    fn same_item_merges_durability_and_enchantments() {
        let mut left = sword(Some(100));
        left.enchantments.push(enchant("sharpness", 1));
        let mut right = sword(Some(100));
        right.enchantments.push(enchant("sharpness", 1));
        right.enchantments.push(enchant("unbreaking", 2));

        let out = combine(&left, &right, None).unwrap();
        assert_eq!(out.stack.damage, None);
        assert_eq!(
            out.stack.enchantments,
            vec![enchant("sharpness", 2), enchant("unbreaking", 2)]
        );
        // base 2 + sharpness 升级 1 级 *2 + unbreaking 2 级 *2 = 8。
        assert_eq!(out.cost, 8);
        assert!(out.consume_right);
    }

    #[test]
    fn incompatible_and_inapplicable_enchantments_are_skipped() {
        let mut left = sword(None);
        left.enchantments.push(enchant("sharpness", 3));
        let mut right = sword(None);
        right.enchantments.push(enchant("smite", 5));
        right.enchantments.push(enchant("power", 5));
        right.enchantments.push(enchant("unbreaking", 1));

        let out = combine(&left, &right, None).unwrap();
        assert_eq!(
            out.stack.enchantments,
            vec![enchant("sharpness", 3), enchant("unbreaking", 1)]
        );
        assert!(!out.stack.enchantments.iter().any(|e| e.id == "smite"));
        assert!(!out.stack.enchantments.iter().any(|e| e.id == "power"));
    }

    #[test]
    fn material_repairs_and_rejects_unrelated() {
        let r = Registry::get();
        let mut pick = ItemStack::new(r.item_id("minecraft:iron_pickaxe").unwrap(), 1);
        pick.damage = Some(200);
        let ingot = ItemStack::new(r.item_id("minecraft:iron_ingot").unwrap(), 2);
        let out = combine(&pick, &ingot, None).unwrap();
        assert_eq!(out.stack.damage, Some(200 - 250 / 4));
        assert_eq!(out.cost, 1);
        assert!(out.consume_right);

        let diamond = ItemStack::new(r.item_id("minecraft:diamond").unwrap(), 1);
        assert!(matches!(
            combine(&pick, &diamond, None),
            Err(AnvilError::NoChange)
        ));
    }

    #[test]
    fn refuses_operations_at_or_above_level_cap() {
        let left = sword(None);
        let mut right = sword(None);
        for (id, level) in [
            ("sharpness", 5),
            ("knockback", 2),
            ("fire_aspect", 2),
            ("looting", 3),
            ("sweeping_edge", 3),
            ("unbreaking", 3),
            ("mending", 1),
        ] {
            right.enchantments.push(enchant(id, level));
        }
        assert!(matches!(
            combine(&left, &right, None),
            Err(AnvilError::TooExpensive)
        ));
    }

    #[test]
    fn conflicts_cover_vanilla_exclusive_groups() {
        assert!(enchantments_conflict("sharpness", "smite"));
        assert!(enchantments_conflict("protection", "fire_protection"));
        assert!(enchantments_conflict("silk_touch", "fortune"));
        assert!(enchantments_conflict("infinity", "mending"));
        assert!(!enchantments_conflict("sharpness", "unbreaking"));
        assert!(!enchantments_conflict("sharpness", "sharpness"));
    }
}
