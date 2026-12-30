//! `minecraft:chat`：Play / Clientbound、Serverbound。
//!
//! 组合：
//!   - Play / Clientbound：协议 4..758（1.7.2..1.18.2），tier = typed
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
use qexed_packet::net_types::{ByteArray, VarInt};
use crate::net_md_generated::{MdS0009, MdS0010};

versioned! {
    // ── ChatPlayClientbound：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:chat", stage = Play, direction = Clientbound)]
    pub struct ChatPlayClientbound {
        message: String,
        #[packet(version(start = "1.8.0"))]
        position: i8,
        #[packet(version(start = "1.16.0"))]
        sender: uuid::Uuid,
    }

    // ── ChatPlayServerbound：Play/Serverbound（tier = typed）──
    #[packet(name = "minecraft:chat", stage = Play, direction = Serverbound)]
    pub struct ChatPlayServerbound {
        message: String,
        #[packet(version(start = "1.19.0"))]
        timestamp: i64,
        #[packet(version(start = "1.19.0"))]
        salt: i64,
        /// 同一 wire 槽位的另一版本段声明（原名 `signature`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.19.0", end = "1.19.2"))]
        signature_v2: ByteArray,
        /// minecraft-data: `signedPreview`
        #[packet(version(start = "1.19.0", end = "1.19.2"))]
        signed_preview: bool,
        /// minecraft-data: `previousMessages`
        #[packet(version(start = "1.19.1", end = "1.19.2"))]
        previous_messages: Box<Vec<MdS0009>>,
        /// minecraft-data: `lastRejectedMessage`
        #[packet(version(start = "1.19.1", end = "1.19.2"))]
        last_rejected_message: Option<MdS0010>,
        #[packet(version(start = "1.19.3"))]
        signature: Option<Vec<u8>>,
        #[packet(version(start = "1.19.3"))]
        offset: VarInt,
        #[packet(version(start = "1.19.3"))]
        acknowledged: Vec<u8>,
        #[packet(version(start = "1.21.5"))]
        checksum: u8,
    }
}
