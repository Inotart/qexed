//! `minecraft:entity_position_sync`：Play / Clientbound。
//!
//! 组合：
//!   - Play / Clientbound：协议 768..779（1.21.2..26.4.1），tier = typed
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
use crate::net_extra::{PositionPath, PositionPath779};

versioned! {
    // ── EntityPositionSync：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:entity_position_sync", stage = Play, direction = Clientbound)]
    pub struct EntityPositionSync {
        /// minecraft-data: `entityId`
        entity_id: VarInt,
        #[packet(version(end = "26.2.0"))]
        x: f64,
        #[packet(version(end = "26.2.0"))]
        y: f64,
        #[packet(version(end = "26.2.0"))]
        z: f64,
        #[packet(version(end = "26.2.0"))]
        dx: f64,
        #[packet(version(end = "26.2.0"))]
        dy: f64,
        #[packet(version(end = "26.2.0"))]
        dz: f64,
        #[packet(version(end = "26.2.0"))]
        yaw: f32,
        #[packet(version(end = "26.2.0"))]
        pitch: f32,
        /// minecraft-data: `onGround`
        #[packet(version(end = "26.2.0"))]
        on_ground: bool,
        /// 26.3 Wiki / 26.4.1 官方 PositionPath：path_type VarInt + Linear(3×Double) / Stepped(步进数组)
        #[packet(version(start = "26.3.0", end = "26.4.0"))]
        position: PositionPath,
        /// 26.3 Wiki / 26.4.1 官方：yRot（Float，度）
        #[packet(version(start = "26.3.0", end = "26.4.0"))]
        yaw: f32,
        /// 26.3 Wiki / 26.4.1 官方：xRot（Float，度）
        #[packet(version(start = "26.3.0", end = "26.4.0"))]
        pitch: f32,
        /// 26.3 Wiki / 26.4.1 官方：On Ground（Boolean）
        #[packet(version(start = "26.3.0", end = "26.4.0"))]
        on_ground: bool,
        /// 26.4.1 官方 PositionPath（Stepped 含 start_immediately）；同一 wire 槽位的另一版本段声明（原名 `position`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "26.4.1"))]
        position_v2: PositionPath779,
        /// 26.4.1 官方：yRot（Float）
        #[packet(version(start = "26.4.1"))]
        yaw: f32,
        /// 26.4.1 官方：xRot（Float）
        #[packet(version(start = "26.4.1"))]
        pitch: f32,
        /// 26.4.1 官方：yHeadRot（Float，26.4.1 新增）
        #[packet(version(start = "26.4.1"))]
        head_yaw: f32,
        /// 26.4.1 官方：On Ground（Boolean）
        #[packet(version(start = "26.4.1"))]
        on_ground: bool,
    }
}
