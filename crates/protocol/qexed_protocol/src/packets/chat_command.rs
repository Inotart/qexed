//! `minecraft:chat_command`：Play / Serverbound。
//!
//! 组合：
//!   - Play / Serverbound：协议 759..779（1.19.0..26.4.1），tier = typed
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
use crate::net_md_generated::{MdS0009, MdS0010, MdS0011, MdS0012};

versioned! {
    // ── ChatCommand：Play/Serverbound（tier = typed）──
    #[packet(name = "minecraft:chat_command", stage = Play, direction = Serverbound)]
    pub struct ChatCommand {
        command: String,
        #[packet(version(end = "1.20.4"))]
        timestamp: i64,
        #[packet(version(end = "1.20.4"))]
        salt: i64,
        /// minecraft-data: `argumentSignatures`；同一 wire 槽位的另一版本段声明（原名 `argument_signatures`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(end = "1.19.2"))]
        argument_signatures_v2: Vec<MdS0011>,
        /// minecraft-data: `signedPreview`
        #[packet(version(end = "1.19.2"))]
        signed_preview: bool,
        /// minecraft-data: `previousMessages`
        #[packet(version(start = "1.19.1", end = "1.19.2"))]
        previous_messages: Box<Vec<MdS0009>>,
        /// minecraft-data: `lastRejectedMessage`
        #[packet(version(start = "1.19.1", end = "1.19.2"))]
        last_rejected_message: Option<MdS0010>,
        /// minecraft-data: `argumentSignatures`
        #[packet(version(start = "1.19.3", end = "1.20.4"))]
        argument_signatures: Vec<MdS0012>,
        /// minecraft-data: `messageCount`
        #[packet(version(start = "1.19.3", end = "1.20.4"))]
        message_count: VarInt,
        #[packet(version(start = "1.19.3", end = "1.20.4"))]
        acknowledged: Vec<u8>,
    }
}
