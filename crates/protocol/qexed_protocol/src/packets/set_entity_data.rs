//! `minecraft:set_entity_data`：Play / Clientbound。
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
use crate::net_extra::MdDynamic;
use crate::net_md_generated::{MdSchema0092, MdSchema0093, MdSchema0094, MdSchema0095, MdSchema0096, MdSchema0097, MdSchema0098, MdSchema0399, MdSchema0400, MdSchema0401, MdSchema0402, MdSchema0403, MdSchema0404, MdSchema0405, MdSchema0406, MdSchema0407, MdSchema0408, MdSchema0409, MdSchema0410, MdSchema0411, MdSchema0412, MdSchema0413, MdSchema0414, MdSchema0415, MdSchema0416, MdSchema0417, MdSchema0418};

versioned! {
    // ── SetEntityData：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:set_entity_data", stage = Play, direction = Clientbound)]
    pub struct SetEntityData {
        /// minecraft-data: `entityId`
        #[packet(version(end = "1.7.10"))]
        entity_id: i32,
        #[packet(version(end = "1.7.10"))]
        metadata: Box<MdDynamic<MdSchema0092>>,
        /// minecraft-data: `entityId`
        #[packet(version(start = "1.8.0"))]
        entity_id: VarInt,
        #[packet(version(start = "1.8.0", end = "1.8.9"))]
        metadata: Box<MdDynamic<MdSchema0093>>,
        #[packet(version(start = "1.9.0", end = "1.11.2"))]
        metadata: Box<MdDynamic<MdSchema0094>>,
        #[packet(version(start = "1.12.0", end = "1.12.2"))]
        metadata: Box<MdDynamic<MdSchema0095>>,
        #[packet(version(start = "1.13.0", end = "1.13.1"))]
        metadata: Box<MdDynamic<MdSchema0096>>,
        #[packet(version(start = "1.13.2", end = "1.13.2"))]
        metadata: Box<MdDynamic<MdSchema0097>>,
        #[packet(version(start = "1.14.0", end = "1.15.2"))]
        metadata: Box<MdDynamic<MdSchema0098>>,
        #[packet(version(start = "1.16.0", end = "1.16.5"))]
        metadata: Box<MdDynamic<MdSchema0399>>,
        #[packet(version(start = "1.17.0", end = "1.17.1"))]
        metadata: Box<MdDynamic<MdSchema0400>>,
        #[packet(version(start = "1.18.0", end = "1.18.2"))]
        metadata: Box<MdDynamic<MdSchema0401>>,
        #[packet(version(start = "1.19.0", end = "1.19.0"))]
        metadata: Box<MdDynamic<MdSchema0402>>,
        #[packet(version(start = "1.19.1", end = "1.19.2"))]
        metadata: Box<MdDynamic<MdSchema0403>>,
        #[packet(version(start = "1.19.3", end = "1.19.3"))]
        metadata: Box<MdDynamic<MdSchema0404>>,
        #[packet(version(start = "1.19.4", end = "1.19.4"))]
        metadata: Box<MdDynamic<MdSchema0405>>,
        #[packet(version(start = "1.20.0", end = "1.20.1"))]
        metadata: Box<MdDynamic<MdSchema0406>>,
        #[packet(version(start = "1.20.2", end = "1.20.2"))]
        metadata: Box<MdDynamic<MdSchema0407>>,
        #[packet(version(start = "1.20.3", end = "1.20.4"))]
        metadata: Box<MdDynamic<MdSchema0408>>,
        #[packet(version(start = "1.20.5", end = "1.20.6"))]
        metadata: Box<MdDynamic<MdSchema0409>>,
        #[packet(version(start = "1.21.0", end = "1.21.1"))]
        metadata: Box<MdDynamic<MdSchema0410>>,
        #[packet(version(start = "1.21.2", end = "1.21.3"))]
        metadata: Box<MdDynamic<MdSchema0411>>,
        #[packet(version(start = "1.21.4", end = "1.21.4"))]
        metadata: Box<MdDynamic<MdSchema0412>>,
        #[packet(version(start = "1.21.5", end = "1.21.5"))]
        metadata: Box<MdDynamic<MdSchema0413>>,
        #[packet(version(start = "1.21.6", end = "1.21.6"))]
        metadata: Box<MdDynamic<MdSchema0414>>,
        #[packet(version(start = "1.21.7", end = "1.21.8"))]
        metadata: Box<MdDynamic<MdSchema0415>>,
        #[packet(version(start = "1.21.9", end = "1.21.10"))]
        metadata: Box<MdDynamic<MdSchema0416>>,
        #[packet(version(start = "1.21.11", end = "1.21.11"))]
        metadata: Box<MdDynamic<MdSchema0417>>,
        #[packet(version(start = "26.1.0"))]
        metadata: Box<MdDynamic<MdSchema0418>>,
    }
}
