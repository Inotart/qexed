//! `minecraft:set_equipment`：Play / Clientbound。
//!
//! 组合：
//!   - Play / Clientbound：协议 4..779（1.7.2..26.4.1），tier = typed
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
use crate::net_md_generated::{MdB0810, MdB0812, MdB0814, MdB0816, MdB0818, MdB0820, MdB0822, MdB0824, MdB0826, MdB0828, MdB0830, MdB0832, MdN0143_slot, MdN0146_slot, MdN0149_slot, MdN0152_slot};

versioned! {
    // ── SetEquipment：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:set_equipment", stage = Play, direction = Clientbound)]
    pub struct SetEquipment {
        /// minecraft-data: `entityId`
        #[packet(version(end = "1.7.10"))]
        entity_id: i32,
        /// 同一 wire 槽位的另一版本段声明（原名 `slot`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(end = "1.7.10"))]
        slot_v2: i16,
        /// 同一 wire 槽位的另一版本段声明（原名 `item`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(end = "1.7.10"))]
        item_v2: Box<MdN0143_slot>,
        /// minecraft-data: `entityId`
        #[packet(version(start = "1.8.0"))]
        entity_id: VarInt,
        /// 同一 wire 槽位的另一版本段声明（原名 `slot`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.8.0", end = "1.8.9"))]
        slot_v3: i16,
        /// 同一 wire 槽位的另一版本段声明（原名 `item`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.8.0", end = "1.8.9"))]
        item_v3: Box<MdN0146_slot>,
        #[packet(version(start = "1.9.0", end = "1.15.2"))]
        slot: VarInt,
        #[packet(version(start = "1.9.0", end = "1.12.2"))]
        item: Box<MdN0146_slot>,
        /// 同一 wire 槽位的另一版本段声明（原名 `item`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.13.0", end = "1.13.1"))]
        item_v4: Box<MdN0149_slot>,
        /// 同一 wire 槽位的另一版本段声明（原名 `item`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.13.2", end = "1.15.2"))]
        item_v5: Box<MdN0152_slot>,
        #[packet(version(start = "1.16.0", end = "1.20.1"))]
        equipments: MdB0810,
        /// 同一 wire 槽位的另一版本段声明（原名 `equipments`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.2", end = "1.20.4"))]
        equipments_v2: MdB0812,
        /// 同一 wire 槽位的另一版本段声明（原名 `equipments`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.5", end = "1.20.6"))]
        equipments_v3: MdB0814,
        /// 同一 wire 槽位的另一版本段声明（原名 `equipments`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.0", end = "1.21.1"))]
        equipments_v4: MdB0816,
        /// 同一 wire 槽位的另一版本段声明（原名 `equipments`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.2", end = "1.21.3"))]
        equipments_v5: MdB0818,
        /// 同一 wire 槽位的另一版本段声明（原名 `equipments`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.4", end = "1.21.4"))]
        equipments_v6: MdB0820,
        /// 同一 wire 槽位的另一版本段声明（原名 `equipments`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.5", end = "1.21.5"))]
        equipments_v7: MdB0822,
        /// 同一 wire 槽位的另一版本段声明（原名 `equipments`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.6", end = "1.21.6"))]
        equipments_v8: MdB0824,
        /// 同一 wire 槽位的另一版本段声明（原名 `equipments`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.7", end = "1.21.8"))]
        equipments_v9: MdB0826,
        /// 同一 wire 槽位的另一版本段声明（原名 `equipments`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.9", end = "1.21.10"))]
        equipments_v10: MdB0828,
        /// 同一 wire 槽位的另一版本段声明（原名 `equipments`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.11", end = "1.21.11"))]
        equipments_v11: MdB0830,
        /// 同一 wire 槽位的另一版本段声明（原名 `equipments`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "26.1.0"))]
        equipments_v12: MdB0832,
    }
}
