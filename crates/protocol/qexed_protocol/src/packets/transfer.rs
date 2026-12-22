//! `minecraft:transfer`：Configuration、Play / Clientbound。
//!
//! 组合：
//!   - Configuration / Clientbound：协议 766..779（1.20.5..26.4.1），tier = typed
//!   - Play / Clientbound：协议 766..779（1.20.5..26.4.1），tier = typed
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 协议 776..779（26.2–26.4.1）：minecraft-data 无字段；默认沿用 775 布局，并按 ViaVersion 26.x 协议代码 +
//!   NeoForge 26.x javadoc + 同形包推理逐包打补丁（**推导，未官方验证**；详见 tools/gen_packets.py 的 PATCHES / OVERRIDE_STRUCTS）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet_macros::versioned;
use qexed_packet::net_types::VarInt;
use crate::net_extra::StringMap;

versioned! {
    // ── TransferConfigurationClientbound：Configuration/Clientbound（tier = typed）──
    #[packet(name = "minecraft:transfer", stage = Configuration, direction = Clientbound)]
    pub struct TransferConfigurationClientbound {
        /// minecraft-data 1.20.5..26.3：`host: string`
        host: String,
        /// minecraft-data：`port: varint`
        port: VarInt,
        /// 26.4+ 追加 properties：Map<String,String>（NeoForge 26.4 javadoc ClientboundTransferPacket(String host, int port, Map<String,String> properties)；Java版26.4 wiki：字符串到字符串的映射；ViaVersion :371-375 写 VAR_INT count；编码 = VarInt 计数 + 每项 key/value 两个 String）
        #[packet(version(start = "26.4.0"))]
        properties: StringMap,
    }

    // ── TransferPlayClientbound：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:transfer", stage = Play, direction = Clientbound)]
    pub struct TransferPlayClientbound {
        /// minecraft-data 1.20.5..26.3：`host: string`
        host: String,
        /// minecraft-data：`port: varint`
        port: VarInt,
        /// 26.4+ 追加 properties：Map<String,String>（同 config/cb transfer；ViaVersion :56-57 两者共用 handleTransfer）
        #[packet(version(start = "26.4.0"))]
        properties: StringMap,
    }
}
