//! `minecraft:key`：Login / Clientbound、Serverbound。
//!
//! 组合：
//!   - Login / Serverbound：协议 4..779（1.7.2..26.4.1），tier = typed
//!   - Login / Clientbound：协议 778..779（26.4.0..26.4.1），tier = typed
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 协议 776..779（26.2–26.4.1）：minecraft-data 无字段；默认沿用 775 布局，并按 ViaVersion 26.x 协议代码 +
//!   NeoForge 26.x javadoc + 同形包推理逐包打补丁（**推导，未官方验证**；详见 tools/gen_packets.py 的 PATCHES / OVERRIDE_STRUCTS）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet_macros::versioned;
use qexed_packet::net_types::{ByteArray, Either};
use crate::net_extra::{LegacySignature, LegacyVerifyToken, ShortByteArray};

versioned! {
    // ── Key：Login/Serverbound + Login/Clientbound（tier = typed）──
    #[packet(name = "minecraft:key", stage = Login, direction = [Clientbound, Serverbound])]
    pub struct Key {
        /// minecraft-data 1.7：`sharedSecret: buffer{i16}`
        #[packet(Serverbound, version(end = "1.7.10"))]
        shared_secret_short: ShortByteArray,
        /// minecraft-data 1.7：`verifyToken: buffer{i16}`
        #[packet(Serverbound, version(end = "1.7.10"))]
        verify_token_short: ShortByteArray,
        /// minecraft-data 1.8..26.3：`sharedSecret: buffer{varint}`
        #[packet(Serverbound, version(start = "1.8.0", end = "26.3.0"))]
        shared_secret: ByteArray,
        /// minecraft-data 1.8..1.18.2：`verifyToken: buffer{varint}`（1.19 起该槽位改由 has_verify_token/crypto 表达，1.19.3 起恢复为 `verify_token`）
        #[packet(Serverbound, version(start = "1.8.0", end = "1.18.2"))]
        verify_token_legacy: ByteArray,
        /// minecraft-data 1.19/1.19.2：`hasVerifyToken: bool` + switch(hasVerifyToken) 合并为一个 Either：Left 写 true + verifyToken ByteArray；Right 写 false + salt i64 + messageSignature ByteArray
        #[packet(Serverbound, version(start = "1.19.0", end = "1.19.2"))]
        crypto: Either<LegacyVerifyToken, LegacySignature>,
        /// minecraft-data 1.19.3..26.3：`verifyToken: buffer{varint}`
        #[packet(Serverbound, version(start = "1.19.3", end = "26.3.0"))]
        verify_token: ByteArray,
        /// 26.4 新密钥交换：ServerboundKeyPacket(PublicKey clientKey, byte[] signature)；DER 公钥 = ByteArray（ViaVersion BYTE_ARRAY_PRIMITIVE）
        #[packet(Serverbound, version(start = "26.4.0"))]
        client_key: ByteArray,
        /// 26.4：32 字节签名（ViaVersion KEY_SIGNATURE_BYTES = FixedByteArrayType(32)）
        #[packet(Serverbound, version(start = "26.4.0"))]
        signature: [u8; 32],
        /// 26.4：ClientboundKeyPacket(long salt, ...)（ViaVersion LONG）
        #[packet(Clientbound)]
        salt: i64,
        /// 26.4：ClientboundKeyPacket(..., String serverId, ...)；服务端常量为 "server"（ViaVersion DEFAULT_SERVER_NAME）
        #[packet(Clientbound)]
        server_name: String,
        /// 26.4：DER SPKI 公钥（ViaVersion BYTE_ARRAY_PRIMITIVE）
        #[packet(Clientbound)]
        public_key: ByteArray,
        /// 26.4：ClientboundKeyPacket(..., boolean shouldAuthenticate)
        #[packet(Clientbound)]
        should_authenticate: bool,
    }
}
