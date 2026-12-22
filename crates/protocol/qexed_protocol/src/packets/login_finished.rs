//! `minecraft:login_finished`：Login / Clientbound。
//!
//! 组合：
//!   - Login / Clientbound：协议 4..779（1.7.2..26.4.1），tier = typed
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 协议 776..779（26.2–26.4.1）：minecraft-data 无字段；默认沿用 775 布局，并按 ViaVersion 26.x 协议代码 +
//!   NeoForge 26.x javadoc + 同形包推理逐包打补丁（**推导，未官方验证**；详见 tools/gen_packets.py 的 PATCHES / OVERRIDE_STRUCTS）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet_macros::versioned;
use qexed_packet::net_types::GameProfile;

versioned! {
    // ── LoginFinished：Login/Clientbound（tier = typed）──
    #[packet(name = "minecraft:login_finished", stage = Login, direction = Clientbound)]
    pub struct LoginFinished {
        /// minecraft-data 1.7..1.15.2：`uuid: string`（旧版为字符串；1.16 起为 UUID，见 `uuid`）
        #[packet(version(end = "1.15.2"))]
        uuid_str: String,
        /// minecraft-data 1.16..1.18.2：`uuid: UUID`（1.18.2 后并入 game_profile）
        #[packet(version(start = "1.16.0", end = "1.18.2"))]
        uuid: uuid::Uuid,
        /// minecraft-data 1.7..1.18.2：`username: string`
        #[packet(version(end = "1.18.2"))]
        username: String,
        /// minecraft-data 1.19+：uuid + username + properties（`GameProfile`）；26.4 javadoc：gameProfile
        #[packet(version(start = "1.19.0"))]
        game_profile: GameProfile,
        /// minecraft-data 1.20.5/1.20.6/1.21/1.21.1：`strictErrorHandling: bool`
        #[packet(version(start = "1.20.5", end = "1.21.1"))]
        strict_error_handling: bool,
        /// 26.2+：尾部追加 session_id（ViaVersion Protocol26_1To26_2 :105-110；26.4 javadoc sessionId）
        #[packet(version(start = "26.2.0"))]
        session_id: uuid::Uuid,
        /// 26.4+：尾部再追加 options 字节（ViaVersion Protocol26_3To26_4 :240-246 写 BYTE；javadoc byte options）
        #[packet(version(start = "26.4.0"))]
        options: u8,
    }
}
