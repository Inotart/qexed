//! `minecraft:move_entity_pos_rot`：Play / Clientbound。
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
use crate::net_extra::{MoveEntityDelta, MoveEntityDelta779};

versioned! {
    // ── MoveEntityPosRot：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:move_entity_pos_rot", stage = Play, direction = Clientbound)]
    pub struct MoveEntityPosRot {
        /// minecraft-data: `entityId`
        #[packet(version(end = "1.7.10"))]
        entity_id: i32,
        /// minecraft-data: `dX`；同一 wire 槽位的另一版本段声明（原名 `d_x`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(end = "1.7.10"))]
        d_x_v2: i8,
        /// minecraft-data: `dY`；同一 wire 槽位的另一版本段声明（原名 `d_y`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(end = "1.7.10"))]
        d_y_v2: i8,
        /// minecraft-data: `dZ`；同一 wire 槽位的另一版本段声明（原名 `d_z`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(end = "1.7.10"))]
        d_z_v2: i8,
        #[packet(version(end = "1.7.10"))]
        yaw: i8,
        #[packet(version(end = "1.7.10"))]
        pitch: i8,
        /// minecraft-data: `entityId`
        #[packet(version(start = "1.8.0"))]
        entity_id: VarInt,
        /// minecraft-data: `dX`；同一 wire 槽位的另一版本段声明（原名 `d_x`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.8.0", end = "1.8.9"))]
        d_x_v3: i8,
        /// minecraft-data: `dY`；同一 wire 槽位的另一版本段声明（原名 `d_y`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.8.0", end = "1.8.9"))]
        d_y_v3: i8,
        /// minecraft-data: `dZ`；同一 wire 槽位的另一版本段声明（原名 `d_z`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.8.0", end = "1.8.9"))]
        d_z_v3: i8,
        #[packet(version(start = "1.8.0", end = "1.8.9"))]
        yaw: i8,
        #[packet(version(start = "1.8.0", end = "1.8.9"))]
        pitch: i8,
        /// minecraft-data: `onGround`；同一 wire 槽位的另一版本段声明（原名 `on_ground`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.8.0", end = "1.8.9"))]
        on_ground_v2: bool,
        /// minecraft-data: `dX`
        #[packet(version(start = "1.9.0", end = "26.2.0"))]
        d_x: i16,
        /// minecraft-data: `dY`
        #[packet(version(start = "1.9.0", end = "26.2.0"))]
        d_y: i16,
        /// minecraft-data: `dZ`
        #[packet(version(start = "1.9.0", end = "26.2.0"))]
        d_z: i16,
        #[packet(version(start = "1.9.0", end = "26.2.0"))]
        yaw: i8,
        #[packet(version(start = "1.9.0", end = "26.2.0"))]
        pitch: i8,
        /// minecraft-data: `onGround`
        #[packet(version(start = "1.9.0", end = "26.2.0"))]
        on_ground: bool,
        /// 26.3 Wiki / 26.4.1 官方 VecDelta：properties VarInt + 定点增量/步进数组
        #[packet(version(start = "26.3.0", end = "26.4.0"))]
        delta: MoveEntityDelta,
        /// 26.3 Wiki / 26.4.1 官方：yRot（Angle/Byte，位于位置数据之后）
        #[packet(version(start = "26.3.0", end = "26.4.0"))]
        yaw: i8,
        /// 26.3 Wiki / 26.4.1 官方：xRot（Angle/Byte）
        #[packet(version(start = "26.3.0", end = "26.4.0"))]
        pitch: i8,
        /// 26.3 Wiki / 26.4.1 官方 VecDelta：properties VarInt + 定点增量/步进数组；同一 wire 槽位的另一版本段声明（原名 `delta`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "26.4.1"))]
        delta_v2: MoveEntityDelta779,
        /// 26.3 Wiki / 26.4.1 官方：yRot（Angle/Byte，位于位置数据之后）
        #[packet(version(start = "26.4.1"))]
        yaw: i8,
        /// 26.3 Wiki / 26.4.1 官方：xRot（Angle/Byte）
        #[packet(version(start = "26.4.1"))]
        pitch: i8,
    }
}
