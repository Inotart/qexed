//! `minecraft:set_structure_block`：Play / Serverbound。
//!
//! 组合：
//!   - Play / Serverbound：协议 393..779（1.13.0..26.4.1），tier = typed
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 协议 776..779（26.2–26.4.1）：minecraft-data 无字段；默认沿用 775 布局，并按 ViaVersion 26.x 协议代码 +
//!   NeoForge 26.x javadoc + 同形包推理逐包打补丁（**推导，未官方验证**；详见 tools/gen_packets.py 的 PATCHES / OVERRIDE_STRUCTS）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet::versioned;
use qexed_packet::net_types::{Position, VarInt, VarLong};
use crate::net_extra::LegacyPosition;

versioned! {
    // ── SetStructureBlock：Play/Serverbound（tier = typed）──
    #[packet(name = "minecraft:set_structure_block", stage = Play, direction = Serverbound)]
    pub struct SetStructureBlock {
        #[packet(version(end = "1.13.2"))]
        location: LegacyPosition,
        #[packet(version(end = "1.13.2"))]
        action: VarInt,
        #[packet(version(end = "1.13.2"))]
        mode: VarInt,
        #[packet(version(end = "1.13.2"))]
        name: String,
        #[packet(version(end = "1.13.2"))]
        offset_x: i8,
        #[packet(version(end = "1.13.2"))]
        offset_y: i8,
        #[packet(version(end = "1.13.2"))]
        offset_z: i8,
        #[packet(version(end = "1.13.2"))]
        size_x: i8,
        #[packet(version(end = "1.13.2"))]
        size_y: i8,
        #[packet(version(end = "1.13.2"))]
        size_z: i8,
        #[packet(version(end = "1.13.2"))]
        mirror: VarInt,
        #[packet(version(end = "1.13.2"))]
        rotation: VarInt,
        #[packet(version(end = "1.13.2"))]
        metadata: String,
        #[packet(version(end = "1.13.2"))]
        integrity: f32,
        #[packet(version(end = "1.13.2"))]
        seed: VarLong,
        #[packet(version(end = "1.13.2"))]
        flags: u8,
        /// 26.3 Wiki / 26.4.1 官方：BlockPos
        #[packet(version(start = "1.14.0"))]
        location: Position,
        /// 26.3 Wiki / 26.4.1 官方：UpdateType（VarInt Enum）
        #[packet(version(start = "1.14.0"))]
        action: VarInt,
        /// 26.3 Wiki / 26.4.1 官方：StructureMode（VarInt Enum）
        #[packet(version(start = "1.14.0"))]
        mode: VarInt,
        /// 26.3 Wiki / 26.4.1 官方：name（String）
        #[packet(version(start = "1.14.0"))]
        name: String,
        /// 26.3 Wiki / 26.4.1 官方：offset.x（Byte）
        #[packet(version(start = "1.14.0"))]
        offset_x: i8,
        /// 26.3 Wiki / 26.4.1 官方：offset.y（Byte）
        #[packet(version(start = "1.14.0"))]
        offset_y: i8,
        /// 26.3 Wiki / 26.4.1 官方：offset.z（Byte）
        #[packet(version(start = "1.14.0"))]
        offset_z: i8,
        /// 26.3 Wiki / 26.4.1 官方：size.x（Byte）
        #[packet(version(start = "1.14.0"))]
        size_x: i8,
        /// 26.3 Wiki / 26.4.1 官方：size.y（Byte）
        #[packet(version(start = "1.14.0"))]
        size_y: i8,
        /// 26.3 Wiki / 26.4.1 官方：size.z（Byte）
        #[packet(version(start = "1.14.0"))]
        size_z: i8,
        /// 26.3 Wiki / 26.4.1 官方：Mirror（VarInt Enum）
        #[packet(version(start = "1.14.0"))]
        mirror: VarInt,
        /// 26.3 Wiki / 26.4.1 官方：Rotation（VarInt Enum）
        #[packet(version(start = "1.14.0"))]
        rotation: VarInt,
        /// 26.3 Wiki / 26.4.1 官方：data（String(128)）
        #[packet(version(start = "1.14.0"))]
        metadata: String,
        /// 26.3 Wiki / 26.4.1 官方：integrity（Float）
        #[packet(version(start = "1.14.0"))]
        integrity: f32,
        #[packet(version(start = "1.14.0", end = "1.18.2"))]
        seed: VarLong,
        #[packet(version(start = "1.14.0", end = "1.18.2"))]
        flags: u8,
        #[packet(version(start = "1.19.0", end = "26.2.0"))]
        seed: VarInt,
        #[packet(version(start = "1.19.0", end = "26.2.0"))]
        flags: u8,
        /// 26.3 Wiki / 26.4.1 官方：seed 为 VarLong（md 的 varint 为历史错误）
        #[packet(version(start = "26.3.0"))]
        seed: VarLong,
        /// 26.3 Wiki / 26.4.1 官方：flags（Byte 位掩码）
        #[packet(version(start = "26.3.0"))]
        flags: u8,
    }
}
