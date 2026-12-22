//! `minecraft:spawn_entity_painting`：Play / Clientbound。
//!
//! 组合：
//!   - Play / Clientbound：协议 4..758（1.7.2..1.18.2），tier = typed
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 本包在 776..779（26.2–26.4.1）不存在或布局与 775 相同（无 ViaVersion 记录的 wire 变化）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet_macros::versioned;
use qexed_packet::net_types::{Position, VarInt};
use crate::net_extra::{LegacyPosition, Vec3i32};

versioned! {
    // ── SpawnEntityPainting：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:spawn_entity_painting", stage = Play, direction = Clientbound)]
    pub struct SpawnEntityPainting {
        /// minecraft-data: `entityId`
        entity_id: VarInt,
        #[packet(version(end = "1.8.9"))]
        title: String,
        #[packet(version(end = "1.7.10"))]
        location: Vec3i32,
        #[packet(version(end = "1.7.10"))]
        direction: i32,
        #[packet(version(start = "1.8.0", end = "1.8.9"))]
        location: LegacyPosition,
        #[packet(version(start = "1.8.0", end = "1.8.9"))]
        direction: u8,
        /// minecraft-data: `entityUUID`
        #[packet(version(start = "1.9.0"))]
        entity_uuid: uuid::Uuid,
        #[packet(version(start = "1.9.0", end = "1.12.2"))]
        title: String,
        #[packet(version(start = "1.9.0", end = "1.12.2"))]
        location: LegacyPosition,
        #[packet(version(start = "1.9.0", end = "1.12.2"))]
        direction: u8,
        #[packet(version(start = "1.13.0"))]
        title: VarInt,
        #[packet(version(start = "1.13.0", end = "1.13.2"))]
        location: LegacyPosition,
        #[packet(version(start = "1.13.0", end = "1.13.2"))]
        direction: u8,
        #[packet(version(start = "1.14.0"))]
        location: Position,
        #[packet(version(start = "1.14.0"))]
        direction: u8,
    }
}
