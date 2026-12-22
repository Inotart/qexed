//! `minecraft:teleport_entity`：Play / Clientbound。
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

use qexed_packet_macros::versioned;
use qexed_packet::net_types::VarInt;

versioned! {
    // ── TeleportEntity：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:teleport_entity", stage = Play, direction = Clientbound)]
    pub struct TeleportEntity {
        /// minecraft-data: `entityId`
        #[packet(version(end = "1.7.10"))]
        entity_id: i32,
        #[packet(version(end = "1.7.10"))]
        x: i32,
        #[packet(version(end = "1.7.10"))]
        y: i32,
        #[packet(version(end = "1.7.10"))]
        z: i32,
        #[packet(version(end = "1.7.10"))]
        yaw: i8,
        #[packet(version(end = "1.7.10"))]
        pitch: i8,
        /// minecraft-data: `entityId`
        #[packet(version(start = "1.8.0"))]
        entity_id: VarInt,
        #[packet(version(start = "1.8.0", end = "1.8.9"))]
        x: i32,
        #[packet(version(start = "1.8.0", end = "1.8.9"))]
        y: i32,
        #[packet(version(start = "1.8.0", end = "1.8.9"))]
        z: i32,
        #[packet(version(start = "1.8.0", end = "1.8.9"))]
        yaw: i8,
        #[packet(version(start = "1.8.0", end = "1.8.9"))]
        pitch: i8,
        /// minecraft-data: `onGround`；同一 wire 槽位的另一版本段声明（原名 `on_ground`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.8.0", end = "1.8.9"))]
        on_ground_v2: bool,
        #[packet(version(start = "1.9.0"))]
        x: f64,
        #[packet(version(start = "1.9.0"))]
        y: f64,
        #[packet(version(start = "1.9.0"))]
        z: f64,
        #[packet(version(start = "1.9.0", end = "1.21.1"))]
        yaw: i8,
        #[packet(version(start = "1.9.0", end = "1.21.1"))]
        pitch: i8,
        /// minecraft-data: `onGround`
        #[packet(version(start = "1.9.0", end = "1.21.1"))]
        on_ground: bool,
        #[packet(version(start = "1.21.2"))]
        dx: f64,
        #[packet(version(start = "1.21.2"))]
        dy: f64,
        #[packet(version(start = "1.21.2"))]
        dz: f64,
        #[packet(version(start = "1.21.2"))]
        yaw: f32,
        #[packet(version(start = "1.21.2"))]
        pitch: f32,
        #[packet(version(start = "1.21.2"))]
        flags: u32,
        /// minecraft-data: `onGround`；同一 wire 槽位的另一版本段声明（原名 `on_ground`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.2"))]
        on_ground_v3: bool,
    }
}
