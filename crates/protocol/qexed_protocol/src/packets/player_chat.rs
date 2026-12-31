//! `minecraft:player_chat`：Play / Clientbound。
//!
//! 组合：
//!   - Play / Clientbound：协议 759..779（1.19.0..26.4.1），tier = typed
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
use crate::net_md_generated::{MdP0643, MdP0645, MdP0649, MdP0650, MdP0651};

versioned! {
    // ── PlayerChat：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:player_chat", stage = Play, direction = Clientbound)]
    pub struct PlayerChat {
        /// minecraft-data: `signedChatContent`
        #[packet(version(end = "1.19.0"))]
        signed_chat_content: String,
        /// minecraft-data: `unsignedChatContent`
        #[packet(version(end = "1.19.0"))]
        unsigned_chat_content: Option<String>,
        /// minecraft-data: `type`
        #[packet(version(end = "1.19.0"))]
        type_: VarInt,
        /// minecraft-data: `senderUuid`
        #[packet(version(end = "1.19.0"))]
        sender_uuid: uuid::Uuid,
        /// minecraft-data: `senderName`
        #[packet(version(end = "1.19.0"))]
        sender_name: String,
        /// minecraft-data: `senderTeam`
        #[packet(version(end = "1.19.0"))]
        sender_team: Option<String>,
        #[packet(version(end = "1.19.0"))]
        timestamp: i64,
        #[packet(version(end = "1.19.0"))]
        salt: i64,
        #[packet(version(end = "1.19.0"))]
        signature: ByteArray,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.19.1", end = "1.19.2"))]
        body_v2: MdP0643,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.19.3", end = "1.20.2"))]
        body_v3: MdP0645,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.3", end = "1.20.6"))]
        body_v4: MdP0649,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.0", end = "1.21.4"))]
        body_v5: MdP0650,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）
        #[packet(version(start = "1.21.5"))]
        body: MdP0651,
    }
}
