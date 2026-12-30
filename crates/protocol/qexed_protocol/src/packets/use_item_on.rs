//! `minecraft:use_item_on`：Play / Serverbound。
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
use qexed_packet::net_types::{Position, VarInt};
use crate::net_extra::MdDynamic;
use crate::net_md_generated::{MdN1033_position_ibi, MdSchema0009, MdSchema0010};

versioned! {
    // ── UseItemOn：Play/Serverbound（tier = typed）──
    #[packet(name = "minecraft:use_item_on", stage = Play, direction = Serverbound)]
    pub struct UseItemOn {
        #[packet(version(end = "1.7.10"))]
        location: Box<MdN1033_position_ibi>,
        #[packet(version(end = "1.7.10"))]
        direction: i8,
        /// minecraft-data: `heldItem`；同一 wire 槽位的另一版本段声明（原名 `held_item`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(end = "1.7.10"))]
        held_item_v2: MdDynamic<MdSchema0009>,
        /// minecraft-data: `cursorX`
        #[packet(version(end = "1.7.10"))]
        cursor_x: i8,
        /// minecraft-data: `cursorY`
        #[packet(version(end = "1.7.10"))]
        cursor_y: i8,
        /// minecraft-data: `cursorZ`
        #[packet(version(end = "1.7.10"))]
        cursor_z: i8,
        #[packet(version(start = "1.8.0", end = "1.13.2"))]
        location: Position,
        #[packet(version(start = "1.8.0", end = "1.8.9"))]
        direction: i8,
        /// minecraft-data: `heldItem`
        #[packet(version(start = "1.8.0", end = "1.8.9"))]
        held_item: MdDynamic<MdSchema0010>,
        /// minecraft-data: `cursorX`
        #[packet(version(start = "1.8.0", end = "1.8.9"))]
        cursor_x: i8,
        /// minecraft-data: `cursorY`
        #[packet(version(start = "1.8.0", end = "1.8.9"))]
        cursor_y: i8,
        /// minecraft-data: `cursorZ`
        #[packet(version(start = "1.8.0", end = "1.8.9"))]
        cursor_z: i8,
        #[packet(version(start = "1.9.0", end = "1.13.2"))]
        direction: VarInt,
        #[packet(version(start = "1.9.0"))]
        hand: VarInt,
        /// minecraft-data: `cursorX`
        #[packet(version(start = "1.9.0", end = "1.10.2"))]
        cursor_x: i8,
        /// minecraft-data: `cursorY`
        #[packet(version(start = "1.9.0", end = "1.10.2"))]
        cursor_y: i8,
        /// minecraft-data: `cursorZ`
        #[packet(version(start = "1.9.0", end = "1.10.2"))]
        cursor_z: i8,
        /// minecraft-data: `cursorX`
        #[packet(version(start = "1.11.0", end = "1.13.2"))]
        cursor_x: f32,
        /// minecraft-data: `cursorY`
        #[packet(version(start = "1.11.0", end = "1.13.2"))]
        cursor_y: f32,
        /// minecraft-data: `cursorZ`
        #[packet(version(start = "1.11.0", end = "1.13.2"))]
        cursor_z: f32,
        #[packet(version(start = "1.14.0"))]
        location: Position,
        #[packet(version(start = "1.14.0"))]
        direction: VarInt,
        /// minecraft-data: `cursorX`
        #[packet(version(start = "1.14.0"))]
        cursor_x: f32,
        /// minecraft-data: `cursorY`
        #[packet(version(start = "1.14.0"))]
        cursor_y: f32,
        /// minecraft-data: `cursorZ`
        #[packet(version(start = "1.14.0"))]
        cursor_z: f32,
        /// minecraft-data: `insideBlock`
        #[packet(version(start = "1.14.0"))]
        inside_block: bool,
        /// 同一 wire 槽位的另一版本段声明（原名 `sequence`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.19.0", end = "1.21.1"))]
        sequence_v2: VarInt,
        /// minecraft-data: `worldBorderHit`
        #[packet(version(start = "1.21.2"))]
        world_border_hit: bool,
        #[packet(version(start = "1.21.2"))]
        sequence: VarInt,
    }
}
