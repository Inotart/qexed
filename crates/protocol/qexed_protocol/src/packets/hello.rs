//! `minecraft:hello`：Login / Clientbound、Serverbound。
//!
//! 组合：
//!   - Login / Serverbound：协议 4..779（1.7.2..26.4.1），tier = typed
//!   - Login / Clientbound：协议 4..777（1.7.2..26.3.0），tier = typed
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 协议 776..779（26.2–26.4.1）：minecraft-data 无字段；默认沿用 775 布局，并按 ViaVersion 26.x 协议代码 +
//!   NeoForge 26.x javadoc + 同形包推理逐包打补丁（**推导，未官方验证**；详见 tools/gen_packets.py 的 PATCHES / OVERRIDE_STRUCTS）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet_macros::versioned;
use qexed_packet::net_types::ByteArray;
use crate::net_extra::{ChatSignature, ShortByteArray};

versioned! {
    // ── Hello：Login/Serverbound + Login/Clientbound（tier = typed）──
    #[packet(name = "minecraft:hello", stage = Login, direction = [Clientbound, Serverbound])]
    pub struct Hello {
        /// minecraft-data 1.7..26.4.1：`username: string`
        #[packet(Serverbound)]
        username: String,
        /// minecraft-data 1.19/1.19.2：`signature: option<{timestamp i64, publicKey buffer, signature buffer}>`
        #[packet(Serverbound, version(start = "1.19.0", end = "1.19.2"))]
        signature: Option<ChatSignature>,
        /// minecraft-data 1.19.2..1.20.1：`playerUUID: option<UUID>`（1.20.2 起为必填 `player_uuid: UUID`）
        #[packet(Serverbound, version(start = "1.19.1", end = "1.20.1"))]
        player_uuid_opt: Option<uuid::Uuid>,
        /// minecraft-data 1.20.2+：`playerUUID: UUID`
        #[packet(Serverbound, version(start = "1.20.2"))]
        player_uuid: uuid::Uuid,
        /// minecraft-data 1.7..26.3：`serverId: string`
        #[packet(Clientbound)]
        server_id: String,
        /// minecraft-data 1.7：`publicKey: buffer{i16}`
        #[packet(Clientbound, version(end = "1.7.10"))]
        public_key_short: ShortByteArray,
        /// minecraft-data 1.7：`verifyToken: buffer{i16}`
        #[packet(Clientbound, version(end = "1.7.10"))]
        verify_token_short: ShortByteArray,
        /// minecraft-data 1.8+：`publicKey: buffer{varint}`
        #[packet(Clientbound, version(start = "1.8.0"))]
        public_key: ByteArray,
        /// minecraft-data 1.8+：`verifyToken: buffer{varint}`
        #[packet(Clientbound, version(start = "1.8.0"))]
        verify_token: ByteArray,
        /// minecraft-data 1.20.5+：`shouldAuthenticate: bool`
        #[packet(Clientbound, version(start = "1.20.5"))]
        should_authenticate: bool,
    }
}
