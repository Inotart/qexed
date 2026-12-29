//! 附魔台菜单：物品槽/青金石槽、三个等级选项与服务端附魔结算。
//!
//! 槽位：0 物品、1 青金石、2..28 主背包、29..37 快捷栏；数据属性 0..2 为三档等级需求，
//! 3 为随机种子（供客户端呈现）。附魔结果复用 [`crate::enchantment`]。

use crate::codec::{
    PACKET_CONTAINER_SET_CONTENT, PACKET_CONTAINER_SET_DATA, PACKET_OPEN_SCREEN,
    container_set_content_window_payload, open_screen_payload,
};
use crate::enchantment;
use crate::furnace::container_set_data_payload;
use crate::player::{Inventory, ItemStack};
use crate::registry::Registry;

pub const ENCHANTING_WINDOW_ID: i32 = 25;
/// 26.4.1 `menus` 注册表顺序：14 = `enchantment`。
pub const ENCHANTING_MENU_TYPE: i32 = 14;
pub const OPTION_COUNT: usize = 3;

/// 三档选项：`(等级需求, 青金石消耗, 附魔台等级)`。
const OPTION_TABLE: [(i32, i32, i32); OPTION_COUNT] = [(5, 1, 10), (15, 2, 20), (25, 3, 30)];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnchantOption {
    pub cost_levels: i32,
    pub lapis_cost: i32,
    pub table_level: i32,
}

#[derive(Debug, Clone, Default)]
pub struct EnchantingSession {
    pub dimension: String,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub item: ItemStack,
    pub lapis: ItemStack,
    pub seed: i64,
    pub options: [Option<EnchantOption>; OPTION_COUNT],
}

impl EnchantingSession {
    pub fn new(dimension: String, x: i32, y: i32, z: i32, seed: i64) -> Self {
        Self {
            dimension,
            x,
            y,
            z,
            item: ItemStack::empty(),
            lapis: ItemStack::empty(),
            seed,
            options: [None; OPTION_COUNT],
        }
    }

    /// 重新计算三个选项：仅在槽 0 为可附魔物品时可用。
    pub fn recompute(&mut self) {
        let item_name = Registry::get()
            .item(self.item.item)
            .map(|info| info.name.to_string())
            .unwrap_or_default();
        let eligible = !self.item.is_empty()
            && enchantment::item_category(&item_name).is_some();
        self.options = if eligible {
            OPTION_TABLE.map(|(cost_levels, lapis_cost, table_level)| {
                Some(EnchantOption {
                    cost_levels,
                    lapis_cost,
                    table_level,
                })
            })
        } else {
            [None; OPTION_COUNT]
        };
    }

    pub fn is_lapis(stack: &ItemStack) -> bool {
        Registry::get()
            .item(stack.item)
            .is_some_and(|info| info.name == "minecraft:lapis_lazuli")
    }

    /// 某档选项的提示：`(附魔注册表 ID, 等级 - 1)`；无选项返回 `None`。
    pub fn option_clue(&self, index: usize) -> Option<(i32, i32)> {
        let option = (*self.options.get(index)?)?;
        if self.item.is_empty() {
            return None;
        }
        let item_name = Registry::get()
            .item(self.item.item)
            .map(|info| info.name.to_string())?;
        let seed = (self.seed as u64)
            ^ (index as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let rolled = enchantment::roll_table_enchantments(&item_name, option.table_level, seed);
        let first = rolled.first()?;
        let def = enchantment::enchantment_by_name(&first.id)?;
        let registry_id = crate::codec::enchantment_registry_id(&first.id);
        let level = first.level.clamp(1, def.max_level);
        Some((registry_id, level - 1))
    }

    /// 生成某档选项的附魔后物品；无可用选项或无法新增附魔时返回 `None`。
    pub fn roll_option(&self, index: usize) -> Option<ItemStack> {
        let option = (*self.options.get(index)?)?;
        if self.item.is_empty() {
            return None;
        }
        let item_name = Registry::get()
            .item(self.item.item)
            .map(|info| info.name.to_string())?;
        let seed = (self.seed as u64)
            ^ (index as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let rolled = enchantment::roll_table_enchantments(&item_name, option.table_level, seed);
        let mut stack = self.item.clone();
        let mut applied = false;
        for e in rolled {
            if enchantment::apply_enchantment(&mut stack, &e.id, e.level) {
                applied = true;
            }
        }
        applied.then_some(stack)
    }
}

pub fn enchanting_open_frames() -> Vec<(&'static str, Vec<u8>)> {
    vec![(
        PACKET_OPEN_SCREEN,
        open_screen_payload(ENCHANTING_WINDOW_ID, ENCHANTING_MENU_TYPE, "Enchant"),
    )]
}

/// 附魔台 38 槽内容帧：0 物品、1 青金石、2..28 主背包、29..37 快捷栏。
pub fn enchanting_content_payload(session: &EnchantingSession, inventory: &Inventory) -> Vec<u8> {
    let empty = ItemStack::empty();
    let mut slots = vec![empty.clone(); 38];
    slots[0] = session.item.clone();
    slots[1] = session.lapis.clone();
    for i in 0..27 {
        slots[2 + i] = inventory.get(9 + i);
    }
    for i in 0..9 {
        slots[29 + i] = inventory.get(i);
    }
    container_set_content_window_payload(ENCHANTING_WINDOW_ID, 0, &slots, &empty)
}

/// 数据属性帧：0..2 三档等级需求、3 种子低 15 位、4..6 附魔提示 ID（无则 -1）、
/// 7..9 提示等级（等级 - 1）。
pub fn enchanting_data_frames(session: &EnchantingSession) -> Vec<(&'static str, Vec<u8>)> {
    let mut frames = Vec::with_capacity(10);
    for index in 0..OPTION_COUNT {
        let cost = session.options[index].map(|o| o.cost_levels).unwrap_or(0);
        frames.push((
            PACKET_CONTAINER_SET_DATA,
            container_set_data_payload(
                ENCHANTING_WINDOW_ID,
                index as i32,
                cost as i16,
            ),
        ));
    }
    frames.push((
        PACKET_CONTAINER_SET_DATA,
        container_set_data_payload(
            ENCHANTING_WINDOW_ID,
            3,
            (session.seed & 0x7fff) as i16,
        ),
    ));
    for index in 0..OPTION_COUNT {
        let clue = session.option_clue(index).map(|(id, _)| id).unwrap_or(-1);
        frames.push((
            PACKET_CONTAINER_SET_DATA,
            container_set_data_payload(ENCHANTING_WINDOW_ID, 4 + index as i32, clue as i16),
        ));
    }
    for index in 0..OPTION_COUNT {
        let clue = session.option_clue(index).map(|(_, level)| level).unwrap_or(0);
        frames.push((
            PACKET_CONTAINER_SET_DATA,
            container_set_data_payload(ENCHANTING_WINDOW_ID, 7 + index as i32, clue as i16),
        ));
    }
    frames
}

pub fn enchanting_content_frame(
    session: &EnchantingSession,
    inventory: &Inventory,
) -> (&'static str, Vec<u8>) {
    (
        PACKET_CONTAINER_SET_CONTENT,
        enchanting_content_payload(session, inventory),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session_with_item(name: &str) -> EnchantingSession {
        let mut session = EnchantingSession::new("minecraft:overworld".to_string(), 0, 64, 0, 42);
        let item = Registry::get().item_id(name).unwrap();
        session.item = ItemStack::new(item, 1);
        session.recompute();
        session
    }

    #[test]
    fn options_only_available_for_enchantable_items() {
        let session = session_with_item("minecraft:stone");
        assert!(session.options.iter().all(Option::is_none));

        let session = session_with_item("minecraft:diamond_sword");
        assert_eq!(
            session.options,
            [
                Some(EnchantOption {
                    cost_levels: 5,
                    lapis_cost: 1,
                    table_level: 10
                }),
                Some(EnchantOption {
                    cost_levels: 15,
                    lapis_cost: 2,
                    table_level: 20
                }),
                Some(EnchantOption {
                    cost_levels: 25,
                    lapis_cost: 3,
                    table_level: 30
                }),
            ]
        );
    }

    #[test]
    fn roll_option_is_deterministic_and_valid_for_item() {
        let session = session_with_item("minecraft:diamond_pickaxe");
        let first = session.roll_option(2).expect("third option");
        let second = session.roll_option(2).expect("third option");
        assert_eq!(first, second);
        assert!(!first.enchantments.is_empty());
        assert!(
            first
                .enchantments
                .iter()
                .all(|e| enchantment::enchantment_for_item(&e.id, "minecraft:diamond_pickaxe").is_some())
        );
        assert!(session.roll_option(3).is_none());

        let empty = EnchantingSession::new("minecraft:overworld".to_string(), 0, 64, 0, 1);
        assert!(empty.roll_option(0).is_none());
        assert!(empty.option_clue(0).is_none());
    }

    #[test]
    fn clues_are_deterministic_and_match_roll() {
        let session = session_with_item("minecraft:diamond_sword");
        let clue = session.option_clue(2).expect("third option clue");
        assert!(clue.0 >= 0);
        assert!(clue.1 >= 0);
        let rolled = session.roll_option(2).expect("roll");
        let first = &rolled.enchantments[0];
        assert_eq!(clue.0, crate::codec::enchantment_registry_id(&first.id));
        assert_eq!(clue.1, first.level - 1);
        assert_eq!(enchanting_data_frames(&session).len(), 10);
    }

    #[test]
    fn lapis_detection_uses_registry_name() {
        let r = Registry::get();
        let lapis = ItemStack::new(r.item_id("minecraft:lapis_lazuli").unwrap(), 1);
        let diamond = ItemStack::new(r.item_id("minecraft:diamond").unwrap(), 1);
        assert!(EnchantingSession::is_lapis(&lapis));
        assert!(!EnchantingSession::is_lapis(&diamond));
        assert!(!EnchantingSession::is_lapis(&ItemStack::empty()));
    }
}
