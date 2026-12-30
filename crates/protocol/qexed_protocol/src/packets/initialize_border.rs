//! `minecraft:initialize_border`：Play / Clientbound。
//!
//! 组合：
//!   - Play / Clientbound：协议 755..779（1.17.0..26.4.1），tier = typed
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 协议 776..779（26.2–26.4.1）：minecraft-data 无字段；默认沿用 775 布局，并按 ViaVersion 26.x 协议代码 +
//!   NeoForge 26.x javadoc + 同形包推理逐包打补丁（**推导，未官方验证**；详见 tools/gen_packets.py 的 PATCHES / OVERRIDE_STRUCTS）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet::versioned;
use qexed_packet::net_types::{VarInt, VarLong};

versioned! {
    // ── InitializeBorder：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:initialize_border", stage = Play, direction = Clientbound)]
    pub struct InitializeBorder {
        /// 26.3 Wiki / 26.4.1 官方：newCenterX（Double）
        x: f64,
        /// 26.3 Wiki / 26.4.1 官方：newCenterZ（Double）
        z: f64,
        /// minecraft-data: `oldDiameter`
        old_diameter: f64,
        /// minecraft-data: `newDiameter`
        new_diameter: f64,
        #[packet(version(end = "1.18.2"))]
        speed: VarLong,
        /// minecraft-data: `portalTeleportBoundary`
        #[packet(version(end = "1.18.2"))]
        portal_teleport_boundary: VarInt,
        /// minecraft-data: `warningBlocks`
        #[packet(version(end = "1.18.2"))]
        warning_blocks: VarInt,
        /// minecraft-data: `warningTime`
        #[packet(version(end = "1.18.2"))]
        warning_time: VarInt,
        #[packet(version(start = "1.19.0", end = "26.2.0"))]
        speed: VarInt,
        /// minecraft-data: `portalTeleportBoundary`
        #[packet(version(start = "1.19.0", end = "26.2.0"))]
        portal_teleport_boundary: VarInt,
        /// minecraft-data: `warningBlocks`
        #[packet(version(start = "1.19.0", end = "26.2.0"))]
        warning_blocks: VarInt,
        /// minecraft-data: `warningTime`
        #[packet(version(start = "1.19.0", end = "26.2.0"))]
        warning_time: VarInt,
        /// 26.3 Wiki / 26.4.1 官方：lerpTime 为 VarLong（md 的 varint 为历史错误）
        #[packet(version(start = "26.3.0"))]
        speed: VarLong,
        /// 26.3 Wiki / 26.4.1 官方：newAbsoluteMaxSize（VarInt）
        #[packet(version(start = "26.3.0"))]
        portal_teleport_boundary: VarInt,
        /// 26.3 Wiki / 26.4.1 官方：warningBlocks（VarInt）
        #[packet(version(start = "26.3.0"))]
        warning_blocks: VarInt,
        /// 26.3 Wiki / 26.4.1 官方：warningTime（VarInt）
        #[packet(version(start = "26.3.0"))]
        warning_time: VarInt,
    }
}
