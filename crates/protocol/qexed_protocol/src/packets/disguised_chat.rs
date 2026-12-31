//! `minecraft:disguised_chat`：Play / Clientbound。
//!
//! 组合：
//!   - Play / Clientbound：协议 761..779（1.19.3..26.4.1），tier = typed
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 协议 776..779（26.2–26.4.1）：minecraft-data 无字段；默认沿用 775 布局，并按 ViaVersion 26.x 协议代码 +
//!   NeoForge 26.x javadoc + 同形包推理逐包打补丁（**推导，未官方验证**；详见 tools/gen_packets.py 的 PATCHES / OVERRIDE_STRUCTS）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet::versioned;
use qexed_packet::net_types::{AnyNbt, VarInt};
use crate::net_md_generated::MdN0210_chattypesholder;

versioned! {
    // ── DisguisedChat：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:disguised_chat", stage = Play, direction = Clientbound)]
    pub struct DisguisedChat {
        #[packet(version(end = "1.20.2"))]
        message: String,
        /// minecraft-data: `type`
        #[packet(version(end = "1.20.2"))]
        type_: VarInt,
        #[packet(version(end = "1.20.2"))]
        name: String,
        #[packet(version(end = "1.20.2"))]
        target: Option<String>,
        #[packet(version(start = "1.20.3"))]
        message: AnyNbt,
        /// minecraft-data: `type`
        #[packet(version(start = "1.20.3", end = "1.20.6"))]
        type_: VarInt,
        #[packet(version(start = "1.20.3", end = "1.20.6"))]
        name: AnyNbt,
        #[packet(version(start = "1.20.3", end = "1.20.6"))]
        target: Option<AnyNbt>,
        /// minecraft-data: `type`
        #[packet(version(start = "1.21.0"))]
        type_: Box<MdN0210_chattypesholder>,
        #[packet(version(start = "1.21.0"))]
        name: AnyNbt,
        #[packet(version(start = "1.21.0"))]
        target: Option<AnyNbt>,
    }
}
