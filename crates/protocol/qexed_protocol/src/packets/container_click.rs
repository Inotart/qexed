//! `minecraft:container_click`：Play / Serverbound。
//!
//! 组合：
//!   - Play / Serverbound：协议 4..779（1.7.2..26.4.1），tier = typed
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 协议 776..779（26.2–26.4.1）：minecraft-data 无字段；默认沿用 775 布局，并按 ViaVersion 26.x 协议代码 +
//!   NeoForge 26.x javadoc + 同形包推理逐包打补丁（**推导，未官方验证**；详见 tools/gen_packets.py 的 PATCHES / OVERRIDE_STRUCTS）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet::versioned;
use qexed_packet::net_types::VarInt;
use crate::net_extra::MdDynamic;
use crate::net_md_generated::{MdN0143_slot, MdN0146_slot, MdN0149_slot, MdN0152_slot, MdN0157_slot, MdN0165_hashedslot, MdS0155, MdS0156, MdS0160, MdS0161, MdS0162, MdS0163, MdS0164, MdSchema0002, MdSchema0004, MdSchema0006, MdSchema0008};

versioned! {
    // ── ContainerClick：Play/Serverbound（tier = typed）──
    #[packet(name = "minecraft:container_click", stage = Play, direction = Serverbound)]
    pub struct ContainerClick {
        /// minecraft-data: `windowId`
        #[packet(version(end = "1.7.10"))]
        window_id: i8,
        #[packet(version(end = "1.7.10"))]
        slot: i16,
        /// minecraft-data: `mouseButton`
        #[packet(version(end = "1.7.10"))]
        mouse_button: i8,
        /// 同一 wire 槽位的另一版本段声明（原名 `action`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(end = "1.7.10"))]
        action_v2: i16,
        #[packet(version(end = "1.7.10"))]
        mode: i8,
        /// 同一 wire 槽位的另一版本段声明（原名 `item`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(end = "1.7.10"))]
        item_v2: Box<MdN0143_slot>,
        /// minecraft-data: `windowId`
        #[packet(version(start = "1.8.0", end = "1.20.4"))]
        window_id: u8,
        #[packet(version(start = "1.8.0", end = "1.17.0"))]
        slot: i16,
        /// minecraft-data: `mouseButton`
        #[packet(version(start = "1.8.0", end = "1.17.0"))]
        mouse_button: i8,
        #[packet(version(start = "1.8.0", end = "1.16.5"))]
        action: i16,
        #[packet(version(start = "1.8.0", end = "1.17.0"))]
        mode: i8,
        #[packet(version(start = "1.8.0", end = "1.12.2"))]
        item: Box<MdN0146_slot>,
        /// 同一 wire 槽位的另一版本段声明（原名 `item`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.13.0", end = "1.13.1"))]
        item_v3: Box<MdN0149_slot>,
        /// 同一 wire 槽位的另一版本段声明（原名 `item`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.13.2", end = "1.16.5"))]
        item_v4: Box<MdN0152_slot>,
        /// minecraft-data: `changedSlots`；同一 wire 槽位的另一版本段声明（原名 `changed_slots`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.17.0", end = "1.17.0"))]
        changed_slots_v2: Vec<MdS0155>,
        /// minecraft-data: `cursorItem`；同一 wire 槽位的另一版本段声明（原名 `cursor_item`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.17.0", end = "1.17.0"))]
        cursor_item_v2: Box<MdN0152_slot>,
        /// minecraft-data: `stateId`；同一 wire 槽位的另一版本段声明（原名 `state_id`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.17.1", end = "1.20.4"))]
        state_id_v2: VarInt,
        #[packet(version(start = "1.17.1", end = "1.20.4"))]
        slot: i16,
        /// minecraft-data: `mouseButton`
        #[packet(version(start = "1.17.1", end = "1.20.4"))]
        mouse_button: i8,
        #[packet(version(start = "1.17.1", end = "1.20.4"))]
        mode: VarInt,
        /// minecraft-data: `changedSlots`；同一 wire 槽位的另一版本段声明（原名 `changed_slots`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.17.1", end = "1.20.1"))]
        changed_slots_v3: Vec<MdS0155>,
        /// minecraft-data: `cursorItem`；同一 wire 槽位的另一版本段声明（原名 `cursor_item`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.17.1", end = "1.20.1"))]
        cursor_item_v3: Box<MdN0152_slot>,
        /// minecraft-data: `changedSlots`；同一 wire 槽位的另一版本段声明（原名 `changed_slots`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.2", end = "1.20.4"))]
        changed_slots_v4: Vec<MdS0156>,
        /// minecraft-data: `cursorItem`；同一 wire 槽位的另一版本段声明（原名 `cursor_item`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.2", end = "1.20.4"))]
        cursor_item_v4: Box<MdN0157_slot>,
        /// minecraft-data: `windowId`
        #[packet(version(start = "1.20.5"))]
        window_id: VarInt,
        /// minecraft-data: `stateId`
        #[packet(version(start = "1.20.5"))]
        state_id: VarInt,
        #[packet(version(start = "1.20.5"))]
        slot: i16,
        /// minecraft-data: `mouseButton`
        #[packet(version(start = "1.20.5"))]
        mouse_button: i8,
        #[packet(version(start = "1.20.5"))]
        mode: VarInt,
        /// minecraft-data: `changedSlots`；同一 wire 槽位的另一版本段声明（原名 `changed_slots`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.5", end = "1.20.6"))]
        changed_slots_v5: Vec<MdS0160>,
        /// minecraft-data: `cursorItem`；同一 wire 槽位的另一版本段声明（原名 `cursor_item`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.5", end = "1.20.6"))]
        cursor_item_v5: MdDynamic<MdSchema0002>,
        /// minecraft-data: `changedSlots`；同一 wire 槽位的另一版本段声明（原名 `changed_slots`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.0", end = "1.21.1"))]
        changed_slots_v6: Vec<MdS0161>,
        /// minecraft-data: `cursorItem`；同一 wire 槽位的另一版本段声明（原名 `cursor_item`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.0", end = "1.21.1"))]
        cursor_item_v6: MdDynamic<MdSchema0004>,
        /// minecraft-data: `changedSlots`；同一 wire 槽位的另一版本段声明（原名 `changed_slots`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.2", end = "1.21.3"))]
        changed_slots_v7: Vec<MdS0162>,
        /// minecraft-data: `cursorItem`；同一 wire 槽位的另一版本段声明（原名 `cursor_item`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.2", end = "1.21.3"))]
        cursor_item_v7: MdDynamic<MdSchema0006>,
        /// minecraft-data: `changedSlots`；同一 wire 槽位的另一版本段声明（原名 `changed_slots`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.4", end = "1.21.4"))]
        changed_slots_v8: Vec<MdS0163>,
        /// minecraft-data: `cursorItem`；同一 wire 槽位的另一版本段声明（原名 `cursor_item`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.4", end = "1.21.4"))]
        cursor_item_v8: MdDynamic<MdSchema0008>,
        /// minecraft-data: `changedSlots`
        #[packet(version(start = "1.21.5"))]
        changed_slots: Vec<MdS0164>,
        /// minecraft-data: `cursorItem`
        #[packet(version(start = "1.21.5"))]
        cursor_item: Option<Box<MdN0165_hashedslot>>,
    }
}
