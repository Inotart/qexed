//! 信标：金字塔层级、支付槽、主/副效果与范围增益。
//!
//! 菜单槽位：0 支付物品、1..27 主背包、28..36 快捷栏；窗口 30 / 菜单类型 10
//! （26.4.1 `beacon`）。数据属性：0 层级、1 主效果 ID（-1 无）、2 副效果 ID。

use crate::codec::{
    PACKET_CONTAINER_SET_CONTENT, PACKET_CONTAINER_SET_DATA, PACKET_OPEN_SCREEN,
    container_set_content_window_payload, open_screen_payload,
};
use crate::effects::EFFECT_NAMES;
use crate::furnace::container_set_data_payload;
use crate::player::{Inventory, ItemStack};
use crate::registry::Registry;

pub const BEACON_WINDOW_ID: i32 = 30;
/// 26.4.1 `menus` 注册表顺序：10 = `beacon`。
pub const BEACON_MENU_TYPE: i32 = 10;
pub const BEACON_SLOT_COUNT: usize = 37;
/// 副效果所需最低金字塔层级。
pub const SECONDARY_LEVEL: i32 = 4;
/// 信标增益持续时间（刻）。
pub const EFFECT_DURATION_TICKS: i32 = 260;

/// 信标允许的效果：速度/急迫/抗性提升/跳跃提升/力量/生命恢复（官方 `mob_effects` 顺序）。
pub const BEACON_EFFECTS: [i32; 6] = [0, 2, 10, 7, 4, 9];

/// 信标状态（保存在方块实体 NBT：`Levels` / `Primary` / `Secondary`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BeaconState {
    pub levels: i32,
    pub primary: Option<i32>,
    pub secondary: Option<i32>,
}

pub fn is_payment_item(item_name: &str) -> bool {
    matches!(
        item_name.strip_prefix("minecraft:").unwrap_or(item_name),
        "iron_ingot" | "gold_ingot" | "diamond" | "emerald" | "netherite_ingot"
    )
}

pub fn is_payment_stack(stack: &ItemStack) -> bool {
    if stack.is_empty() {
        return false;
    }
    Registry::get()
        .item(stack.item)
        .is_some_and(|info| is_payment_item(info.name))
}

pub fn effect_allowed(effect_id: i32) -> bool {
    BEACON_EFFECTS.contains(&effect_id)
}

pub fn effect_name(effect_id: i32) -> Option<&'static str> {
    usize::try_from(effect_id)
        .ok()
        .and_then(|id| EFFECT_NAMES.get(id).copied())
}

pub fn range(levels: i32) -> f64 {
    (levels.max(0) * 10 + 10) as f64
}

pub fn beacon_open_frames() -> Vec<(&'static str, Vec<u8>)> {
    vec![(
        PACKET_OPEN_SCREEN,
        open_screen_payload(BEACON_WINDOW_ID, BEACON_MENU_TYPE, "Beacon"),
    )]
}

/// 信标 37 槽内容：0 支付、1..27 主背包、28..36 快捷栏。
pub fn beacon_content_payload(
    payment: &ItemStack,
    inventory: &Inventory,
) -> Vec<u8> {
    let empty = ItemStack::empty();
    let mut slots = vec![empty.clone(); BEACON_SLOT_COUNT];
    slots[0] = payment.clone();
    for i in 0..27 {
        slots[1 + i] = inventory.get(9 + i);
    }
    for i in 0..9 {
        slots[28 + i] = inventory.get(i);
    }
    container_set_content_window_payload(BEACON_WINDOW_ID, 0, &slots, &empty)
}

pub fn beacon_data_frames(state: &BeaconState) -> Vec<(&'static str, Vec<u8>)> {
    [
        (0, state.levels),
        (1, state.primary.unwrap_or(-1)),
        (2, state.secondary.unwrap_or(-1)),
    ]
    .into_iter()
    .map(|(property, value)| {
        (
            PACKET_CONTAINER_SET_DATA,
            container_set_data_payload(
                BEACON_WINDOW_ID,
                property,
                value.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
            ),
        )
    })
    .collect()
}

pub fn beacon_content_frame(
    payment: &ItemStack,
    inventory: &Inventory,
) -> (&'static str, Vec<u8>) {
    (
        PACKET_CONTAINER_SET_CONTENT,
        beacon_content_payload(payment, inventory),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beacon_effects_and_range_match_vanilla_table() {
        assert!(effect_allowed(0));
        assert!(effect_allowed(2));
        assert!(effect_allowed(10));
        assert!(effect_allowed(7));
        assert!(effect_allowed(4));
        assert!(effect_allowed(9));
        assert!(!effect_allowed(1));
        assert_eq!(effect_name(0), Some("speed"));
        assert_eq!(range(1), 20.0);
        assert_eq!(range(4), 50.0);
    }

    #[test]
    fn payment_and_data_frames() {
        let r = Registry::get();
        assert!(is_payment_item("minecraft:iron_ingot"));
        assert!(is_payment_item("diamond"));
        assert!(!is_payment_item("minecraft:stone"));
        assert!(is_payment_stack(&ItemStack::new(
            r.item_id("minecraft:emerald").unwrap(),
            1
        )));
        let state = BeaconState {
            levels: 3,
            primary: Some(4),
            secondary: None,
        };
        assert_eq!(beacon_data_frames(&state).len(), 3);
    }
}
