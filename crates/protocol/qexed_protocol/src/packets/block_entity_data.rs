//! `minecraft:block_entity_data`：Play / Clientbound。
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
use qexed_packet::net_types::{OptionalNbt, Position, VarInt};
use crate::net_extra::{CompressedNbt, LegacyPosition, PositionIsi};

versioned! {
    // ── BlockEntityData：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:block_entity_data", stage = Play, direction = Clientbound)]
    pub struct BlockEntityData {
        #[packet(version(end = "1.7.10"))]
        location: PositionIsi,
        #[packet(version(end = "1.7.10"))]
        action: u8,
        /// minecraft-data: `nbtData`
        #[packet(version(end = "1.7.10"))]
        nbt_data: CompressedNbt,
        #[packet(version(start = "1.8.0", end = "1.13.2"))]
        location: LegacyPosition,
        #[packet(version(start = "1.8.0", end = "1.13.2"))]
        action: u8,
        /// minecraft-data: `nbtData`
        #[packet(version(start = "1.8.0", end = "1.13.2"))]
        nbt_data: OptionalNbt,
        #[packet(version(start = "1.14.0"))]
        location: Position,
        #[packet(version(start = "1.14.0", end = "1.17.1"))]
        action: u8,
        /// minecraft-data: `nbtData`
        #[packet(version(start = "1.14.0", end = "1.17.1"))]
        nbt_data: OptionalNbt,
        #[packet(version(start = "1.18.0"))]
        action: VarInt,
        /// minecraft-data: `nbtData`
        #[packet(version(start = "1.18.0"))]
        nbt_data: OptionalNbt,
    }
}
