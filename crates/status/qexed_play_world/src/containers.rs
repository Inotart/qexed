//! 方块容器（箱子/木桶/潜影盒）菜单窗口：打开帧、内容帧与槽位映射。
//!
//! 行为对齐 26.4.1 `GenericContainerMenu`：
//! 槽位 `0..N` 为容器格，随后 27 格主背包（玩家背包索引 `9..=35`），
//! 最后 9 格快捷栏（玩家背包索引 `0..=8`）。

use crate::block_entities::{self, BlockEntity};
use crate::codec::{
    PACKET_OPEN_SCREEN, container_set_content_window_payload, open_screen_payload,
};
use crate::player::{Inventory, ItemStack};

/// 方块容器窗口 id（避开菜单 2、工作台 21、熔炉 22）。
pub const CONTAINER_WINDOW_ID: i32 = 23;

/// 末影箱窗口 id（避开菜单 2、工作台 21、熔炉 22、容器 23、铁砧 24、附魔台 25、酿造台 26、砂轮 27、锻造台 28）。
pub const ENDER_CHEST_WINDOW_ID: i32 = 29;
/// `generic_9x3` 菜单类型（末影箱使用 3 行通用容器）。
pub const GENERIC_9X3_MENU_TYPE: i32 = 2;
pub const ENDER_CHEST_SLOTS: usize = 27;

/// 方块容器是否支持交互式 GUI（箱子/陷阱箱/木桶/潜影盒）。
pub fn is_container_block_entity(entity: &BlockEntity) -> bool {
    matches!(
        entity.entity_type,
        block_entities::TYPE_CHEST
            | block_entities::TYPE_TRAPPED_CHEST
            | block_entities::TYPE_BARREL
            | block_entities::TYPE_SHULKER_BOX
    )
}

/// 容器标题（按方块实体 id 映射）。
pub fn container_title(entity: &BlockEntity) -> &'static str {
    match entity.id {
        "minecraft:barrel" => "Barrel",
        "minecraft:trapped_chest" => "Trapped Chest",
        "minecraft:shulker_box" => "Shulker Box",
        _ => "Chest",
    }
}

/// `generic_Nx9` 菜单类型：行数 - 1（1 行 = 0 … 6 行 = 5）。
pub fn menu_type_for_slots(container_slots: usize) -> i32 {
    let rows = container_slots.div_ceil(9).clamp(1, 6) as i32;
    rows - 1
}

/// 打开方块容器窗口帧。
pub fn container_open_frames(title: &str, container_slots: usize) -> Vec<(&'static str, Vec<u8>)> {
    vec![(
        PACKET_OPEN_SCREEN,
        open_screen_payload(
            CONTAINER_WINDOW_ID,
            menu_type_for_slots(container_slots),
            title,
        ),
    )]
}

/// 容器窗口内容帧：容器格 + 27 主背包 + 9 快捷栏。
pub fn container_content_payload(items: &[ItemStack], inventory: &Inventory) -> Vec<u8> {
    let empty = ItemStack::empty();
    let mut slots = vec![empty.clone(); items.len() + 36];
    for (index, item) in items.iter().enumerate() {
        slots[index] = item.clone();
    }
    for i in 0..27 {
        slots[items.len() + i] = inventory.get(9 + i);
    }
    for i in 0..9 {
        slots[items.len() + 27 + i] = inventory.get(i);
    }
    container_set_content_window_payload(CONTAINER_WINDOW_ID, 0, &slots, &empty)
}

/// 打开末影箱窗口帧（窗口 29 / `generic_9x3`）。
pub fn ender_chest_open_frames() -> Vec<(&'static str, Vec<u8>)> {
    vec![(
        PACKET_OPEN_SCREEN,
        open_screen_payload(ENDER_CHEST_WINDOW_ID, GENERIC_9X3_MENU_TYPE, "Ender Chest"),
    )]
}

/// 末影箱 27 + 36 槽内容帧：0..26 末影箱、27..53 主背包、54..62 快捷栏。
pub fn ender_chest_content_payload(items: &[ItemStack], inventory: &Inventory) -> Vec<u8> {
    let empty = ItemStack::empty();
    let mut slots = vec![empty.clone(); ENDER_CHEST_SLOTS + 36];
    for (index, item) in items.iter().take(ENDER_CHEST_SLOTS).enumerate() {
        slots[index] = item.clone();
    }
    for i in 0..27 {
        slots[ENDER_CHEST_SLOTS + i] = inventory.get(9 + i);
    }
    for i in 0..9 {
        slots[ENDER_CHEST_SLOTS + 27 + i] = inventory.get(i);
    }
    container_set_content_window_payload(ENDER_CHEST_WINDOW_ID, 0, &slots, &empty)
}

/// 容器菜单槽位 → 玩家背包索引（0..8 快捷栏、9..35 主背包）；非玩家背包槽返回 `None`。
pub fn container_slot_to_inventory(slot: i16, container_slots: usize) -> Option<usize> {
    let slot = usize::try_from(slot).ok()?;
    if slot < container_slots || slot >= container_slots + 36 {
        return None;
    }
    let offset = slot - container_slots;
    if offset < 27 {
        Some(9 + offset)
    } else {
        Some(offset - 27)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_mapping_matches_generic_9x3_layout() {
        let size = 27;
        assert_eq!(container_slot_to_inventory(26, size), None);
        assert_eq!(container_slot_to_inventory(27, size), Some(9));
        assert_eq!(container_slot_to_inventory(53, size), Some(35));
        assert_eq!(container_slot_to_inventory(54, size), Some(0));
        assert_eq!(container_slot_to_inventory(62, size), Some(8));
        assert_eq!(container_slot_to_inventory(63, size), None);
        assert_eq!(container_slot_to_inventory(-1, size), None);
        assert_eq!(menu_type_for_slots(27), 2);
        assert_eq!(menu_type_for_slots(54), 5);
    }
}
