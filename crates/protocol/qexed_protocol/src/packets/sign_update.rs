//! `minecraft:sign_update`：Play / Clientbound、Serverbound。
//!
//! 组合：
//!   - Play / Clientbound：协议 4..109（1.7.2..1.9.2），tier = typed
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
use crate::net_extra::{LegacyPosition, PositionIsi};

versioned! {
    // ── SignUpdatePlayClientbound：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:sign_update", stage = Play, direction = Clientbound)]
    pub struct SignUpdatePlayClientbound {
        #[packet(version(end = "1.7.10"))]
        location: PositionIsi,
        #[packet(version(end = "1.7.10"))]
        text1: String,
        #[packet(version(end = "1.7.10"))]
        text2: String,
        #[packet(version(end = "1.7.10"))]
        text3: String,
        #[packet(version(end = "1.7.10"))]
        text4: String,
        #[packet(version(start = "1.8.0"))]
        location: LegacyPosition,
        #[packet(version(start = "1.8.0"))]
        text1: String,
        #[packet(version(start = "1.8.0"))]
        text2: String,
        #[packet(version(start = "1.8.0"))]
        text3: String,
        #[packet(version(start = "1.8.0"))]
        text4: String,
    }

    // ── SignUpdatePlayServerbound：Play/Serverbound（tier = typed）──
    #[packet(name = "minecraft:sign_update", stage = Play, direction = Serverbound)]
    pub struct SignUpdatePlayServerbound {
        #[packet(version(end = "1.7.10"))]
        location: PositionIsi,
        #[packet(version(end = "1.7.10"))]
        text1: String,
        #[packet(version(end = "1.7.10"))]
        text2: String,
        #[packet(version(end = "1.7.10"))]
        text3: String,
        #[packet(version(end = "1.7.10"))]
        text4: String,
        #[packet(version(start = "1.8.0", end = "1.13.2"))]
        location: LegacyPosition,
        #[packet(version(start = "1.8.0", end = "1.13.2"))]
        text1: String,
        #[packet(version(start = "1.8.0", end = "1.13.2"))]
        text2: String,
        #[packet(version(start = "1.8.0", end = "1.13.2"))]
        text3: String,
        #[packet(version(start = "1.8.0", end = "1.13.2"))]
        text4: String,
        /// 26.3 Wiki / 26.4.1 官方：BlockPos
        #[packet(version(start = "1.14.0"))]
        location: Position,
        #[packet(version(start = "1.14.0", end = "1.19.4"))]
        text1: String,
        #[packet(version(start = "1.14.0", end = "1.19.4"))]
        text2: String,
        #[packet(version(start = "1.14.0", end = "1.19.4"))]
        text3: String,
        #[packet(version(start = "1.14.0", end = "1.19.4"))]
        text4: String,
        /// minecraft-data: `isFrontText`
        #[packet(version(start = "1.20.0", end = "26.2.0"))]
        is_front_text: bool,
        /// 26.3 Wiki / 26.4.1 官方：Line 1（String(384)）
        #[packet(version(start = "1.20.0"))]
        text1: String,
        /// 26.3 Wiki / 26.4.1 官方：Line 2（String(384)）
        #[packet(version(start = "1.20.0"))]
        text2: String,
        /// 26.3 Wiki / 26.4.1 官方：Line 3（String(384)）
        #[packet(version(start = "1.20.0"))]
        text3: String,
        /// 26.3 Wiki / 26.4.1 官方：Line 4（String(384)）
        #[packet(version(start = "1.20.0"))]
        text4: String,
        /// 26.3 Wiki / 26.4.1 官方 SignTextSlot：0=BACK、1=FRONT（VarInt Enum，在 4 行文本之后）
        #[packet(version(start = "26.3.0"))]
        text_slot: VarInt,
    }
}
