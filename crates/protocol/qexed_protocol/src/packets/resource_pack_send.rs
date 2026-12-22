//! `minecraft:resource_pack_send`：Configuration、Play / Clientbound。
//!
//! 组合：
//!   - Configuration / Clientbound：协议 764..764（1.20.2..1.20.2），tier = typed
//!   - Play / Clientbound：协议 47..764（1.8.0..1.20.2），tier = typed
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 本包在 776..779（26.2–26.4.1）不存在或布局与 775 相同（无 ViaVersion 记录的 wire 变化）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet_macros::versioned;

versioned! {
    // ── ResourcePackSendConfigurationClientbound：Configuration/Clientbound（tier = typed）──
    #[packet(name = "minecraft:resource_pack_send", stage = Configuration, direction = Clientbound)]
    pub struct ResourcePackSendConfigurationClientbound {
        url: String,
        hash: String,
        forced: bool,
        /// minecraft-data: `promptMessage`
        prompt_message: Option<String>,
    }

    // ── ResourcePackSendPlayClientbound：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:resource_pack_send", stage = Play, direction = Clientbound)]
    pub struct ResourcePackSendPlayClientbound {
        url: String,
        hash: String,
        #[packet(version(start = "1.17.0"))]
        forced: bool,
        /// minecraft-data: `promptMessage`
        #[packet(version(start = "1.17.0"))]
        prompt_message: Option<String>,
    }
}
