//! `minecraft:spawn_entity_living`：Play / Clientbound。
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

use qexed_packet::versioned;
use qexed_packet::net_types::VarInt;
use crate::net_extra::MdDynamic;
use crate::net_md_generated::{MdN0868_vec3i16, MdSchema0092, MdSchema0093, MdSchema0094, MdSchema0095, MdSchema0096, MdSchema0097, MdSchema0098};

versioned! {
    // ── SpawnEntityLiving：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:spawn_entity_living", stage = Play, direction = Clientbound)]
    pub struct SpawnEntityLiving {
        /// minecraft-data: `entityId`
        entity_id: VarInt,
        /// minecraft-data: `type`
        #[packet(version(end = "1.8.9"))]
        type_: u8,
        #[packet(version(end = "1.8.9"))]
        x: i32,
        #[packet(version(end = "1.8.9"))]
        y: i32,
        #[packet(version(end = "1.8.9"))]
        z: i32,
        #[packet(version(end = "1.8.9"))]
        yaw: i8,
        #[packet(version(end = "1.8.9"))]
        pitch: i8,
        /// minecraft-data: `headPitch`
        #[packet(version(end = "1.8.9"))]
        head_pitch: i8,
        #[packet(version(end = "1.8.9"))]
        velocity: Box<MdN0868_vec3i16>,
        /// 同一 wire 槽位的另一版本段声明（原名 `metadata`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(end = "1.7.10"))]
        metadata_v2: Box<MdDynamic<MdSchema0092>>,
        #[packet(version(start = "1.8.0", end = "1.8.9"))]
        metadata: Box<MdDynamic<MdSchema0093>>,
        /// minecraft-data: `entityUUID`
        #[packet(version(start = "1.9.0"))]
        entity_uuid: uuid::Uuid,
        /// minecraft-data: `type`
        #[packet(version(start = "1.9.0", end = "1.10.2"))]
        type_: u8,
        #[packet(version(start = "1.9.0", end = "1.10.2"))]
        x: f64,
        #[packet(version(start = "1.9.0", end = "1.10.2"))]
        y: f64,
        #[packet(version(start = "1.9.0", end = "1.10.2"))]
        z: f64,
        #[packet(version(start = "1.9.0", end = "1.10.2"))]
        yaw: i8,
        #[packet(version(start = "1.9.0", end = "1.10.2"))]
        pitch: i8,
        /// minecraft-data: `headPitch`
        #[packet(version(start = "1.9.0", end = "1.10.2"))]
        head_pitch: i8,
        #[packet(version(start = "1.9.0", end = "1.10.2"))]
        velocity: Box<MdN0868_vec3i16>,
        /// 同一 wire 槽位的另一版本段声明（原名 `metadata`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.9.0", end = "1.10.2"))]
        metadata_v3: Box<MdDynamic<MdSchema0094>>,
        /// minecraft-data: `type`
        #[packet(version(start = "1.11.0"))]
        type_: VarInt,
        #[packet(version(start = "1.11.0"))]
        x: f64,
        #[packet(version(start = "1.11.0"))]
        y: f64,
        #[packet(version(start = "1.11.0"))]
        z: f64,
        #[packet(version(start = "1.11.0"))]
        yaw: i8,
        #[packet(version(start = "1.11.0"))]
        pitch: i8,
        /// minecraft-data: `headPitch`
        #[packet(version(start = "1.11.0"))]
        head_pitch: i8,
        #[packet(version(start = "1.11.0"))]
        velocity: Box<MdN0868_vec3i16>,
        /// 同一 wire 槽位的另一版本段声明（原名 `metadata`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.11.0", end = "1.11.2"))]
        metadata_v4: Box<MdDynamic<MdSchema0094>>,
        /// 同一 wire 槽位的另一版本段声明（原名 `metadata`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.12.0", end = "1.12.2"))]
        metadata_v5: Box<MdDynamic<MdSchema0095>>,
        /// 同一 wire 槽位的另一版本段声明（原名 `metadata`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.13.0", end = "1.13.1"))]
        metadata_v6: Box<MdDynamic<MdSchema0096>>,
        /// 同一 wire 槽位的另一版本段声明（原名 `metadata`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.13.2", end = "1.13.2"))]
        metadata_v7: Box<MdDynamic<MdSchema0097>>,
        /// 同一 wire 槽位的另一版本段声明（原名 `metadata`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.14.0", end = "1.14.4"))]
        metadata_v8: Box<MdDynamic<MdSchema0098>>,
    }
}
