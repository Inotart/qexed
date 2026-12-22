//! `minecraft:client_information`：Configuration、Play / Serverbound。
//!
//! 组合：
//!   - Configuration / Serverbound：协议 764..779（1.20.2..26.4.1），tier = typed
//!   - Play / Serverbound：协议 4..779（1.7.2..26.4.1），tier = typed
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

versioned! {
    // ── ClientInformationConfigurationServerbound：Configuration/Serverbound（tier = typed）──
    #[packet(name = "minecraft:client_information", stage = Configuration, direction = Serverbound)]
    pub struct ClientInformationConfigurationServerbound {
        locale: String,
        /// minecraft-data: `viewDistance`
        view_distance: i8,
        /// minecraft-data: `chatFlags`
        chat_flags: VarInt,
        /// minecraft-data: `chatColors`
        chat_colors: bool,
        /// minecraft-data: `skinParts`
        skin_parts: u8,
        /// minecraft-data: `mainHand`
        main_hand: VarInt,
        /// minecraft-data: `enableTextFiltering`
        enable_text_filtering: bool,
        /// minecraft-data: `enableServerListing`
        enable_server_listing: bool,
        /// minecraft-data: `particleStatus`
        #[packet(version(start = "1.21.2"))]
        particle_status: VarInt,
    }

    // ── ClientInformationPlayServerbound：Play/Serverbound（tier = typed）──
    #[packet(name = "minecraft:client_information", stage = Play, direction = Serverbound)]
    pub struct ClientInformationPlayServerbound {
        locale: String,
        /// minecraft-data: `viewDistance`
        view_distance: i8,
        /// minecraft-data: `chatFlags`
        #[packet(version(end = "1.8.9"))]
        chat_flags: i8,
        /// minecraft-data: `chatColors`
        #[packet(version(end = "1.8.9"))]
        chat_colors: bool,
        #[packet(version(end = "1.7.10"))]
        difficulty: u8,
        /// minecraft-data: `showCape`
        #[packet(version(end = "1.7.10"))]
        show_cape: bool,
        /// minecraft-data: `skinParts`；同一 wire 槽位的另一版本段声明（原名 `skin_parts`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.8.0", end = "1.8.9"))]
        skin_parts_v2: u8,
        /// minecraft-data: `chatFlags`
        #[packet(version(start = "1.9.0"))]
        chat_flags: VarInt,
        /// minecraft-data: `chatColors`
        #[packet(version(start = "1.9.0"))]
        chat_colors: bool,
        /// minecraft-data: `skinParts`
        #[packet(version(start = "1.9.0"))]
        skin_parts: u8,
        /// minecraft-data: `mainHand`
        #[packet(version(start = "1.9.0"))]
        main_hand: VarInt,
        /// minecraft-data: `disableTextFiltering`
        #[packet(version(start = "1.17.0", end = "1.17.1"))]
        disable_text_filtering: bool,
        /// minecraft-data: `enableTextFiltering`
        #[packet(version(start = "1.18.0"))]
        enable_text_filtering: bool,
        /// minecraft-data: `enableServerListing`
        #[packet(version(start = "1.18.0"))]
        enable_server_listing: bool,
        /// minecraft-data: `particleStatus`
        #[packet(version(start = "1.21.2"))]
        particle_status: VarInt,
    }
}
