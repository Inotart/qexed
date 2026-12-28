//! `minecraft:add_entity`：Play / Clientbound。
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
use crate::net_extra::{AddEntityObjectData, LowPrecisionVector, Vec3i16};

versioned! {
    // ── AddEntity：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:add_entity", stage = Play, direction = Clientbound)]
    pub struct AddEntity {
        /// 1.7.2..26.4.1：minecraft-data `entityId: varint`
        entity_id: VarInt,
        /// 1.9+ `objectUUID: UUID`（1.7/1.8 无 UUID）
        #[packet(version(start = "1.9.0"))]
        object_uuid: uuid::Uuid,
        /// 1.7.2..1.13.2 `type: i8`（实体类型/对象类型字节）
        #[packet(version(end = "1.13.2"))]
        entity_type_i8: i8,
        /// 1.14+ `type: varint`（实体类型注册表 ID）
        #[packet(version(start = "1.14.0"))]
        entity_type: VarInt,
        /// 1.7.2..1.8.9 坐标 `x: i32`
        #[packet(version(end = "1.8.9"))]
        x_i32: i32,
        /// 1.7.2..1.8.9 坐标 `y: i32`
        #[packet(version(end = "1.8.9"))]
        y_i32: i32,
        /// 1.7.2..1.8.9 坐标 `z: i32`
        #[packet(version(end = "1.8.9"))]
        z_i32: i32,
        /// 1.9+ 坐标 `x: f64`
        #[packet(version(start = "1.9.0"))]
        x: f64,
        /// 1.9+ 坐标 `y: f64`
        #[packet(version(start = "1.9.0"))]
        y: f64,
        /// 1.9+ 坐标 `z: f64`
        #[packet(version(start = "1.9.0"))]
        z: f64,
        /// 1.7.2..1.21.8 俯仰角 `pitch: i8`（1.21.9 起移到速度之后）
        #[packet(version(end = "1.21.8"))]
        pitch_legacy: i8,
        /// 1.7.2..1.21.8 偏航角 `yaw: i8`（1.21.9 起移到速度之后）
        #[packet(version(end = "1.21.8"))]
        yaw_legacy: i8,
        /// 1.19..1.21.8 头部俯仰 `headPitch: i8`
        #[packet(version(start = "1.19.0", end = "1.21.8"))]
        head_pitch_legacy: i8,
        /// 1.7.2..1.8.9 `objectData`: i32 数据；数据非 0 时跟 vec3i16 速度（见 AddEntityObjectData）
        #[packet(version(end = "1.8.9"))]
        object_data_early: AddEntityObjectData,
        /// 1.9..1.18.2 `objectData: i32`
        #[packet(version(start = "1.9.0", end = "1.18.2"))]
        object_data_i32: i32,
        /// 1.19..1.21.8 `objectData`/`data: varint`
        #[packet(version(start = "1.19.0", end = "1.21.8"))]
        object_data_legacy: VarInt,
        /// 1.9..1.21.8 `velocity: vec3i16`（x/y/z i16）
        #[packet(version(start = "1.9.0", end = "1.21.8"))]
        velocity_legacy: Vec3i16,
        /// 1.21.9+ `velocity: lpVec3`（LOW_PRECISION_VECTOR，与 add_entity_motion 同编码）
        #[packet(version(start = "1.21.9"))]
        velocity: LowPrecisionVector,
        /// 1.21.9+ 俯仰角 `pitch: i8`（位于速度之后）
        #[packet(version(start = "1.21.9"))]
        pitch: i8,
        /// 1.21.9+ 偏航角 `yaw: i8`（位于速度之后）
        #[packet(version(start = "1.21.9"))]
        yaw: i8,
        /// 1.21.9+ 头部俯仰 `headPitch: i8`
        #[packet(version(start = "1.21.9"))]
        head_pitch: i8,
        /// 1.21.9+ `objectData: varint`（对象数据/实体数据，26.4.1 golden data=0）
        #[packet(version(start = "1.21.9"))]
        object_data: VarInt,
    }
}
