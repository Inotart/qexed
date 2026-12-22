//! `minecraft:transaction`：Play / Clientbound、Serverbound。
//!
//! 组合：
//!   - Play / Clientbound：协议 4..754（1.7.2..1.16.5），tier = typed
//!   - Play / Serverbound：协议 4..754（1.7.2..1.16.5），tier = typed
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 本包在 776..779（26.2–26.4.1）不存在或布局与 775 相同（无 ViaVersion 记录的 wire 变化）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet_macros::versioned;

versioned! {
    // ── TransactionPlayClientbound：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:transaction", stage = Play, direction = Clientbound)]
    pub struct TransactionPlayClientbound {
        /// minecraft-data: `windowId`
        #[packet(version(end = "1.7.10"))]
        window_id: u8,
        #[packet(version(end = "1.7.10"))]
        action: i16,
        #[packet(version(end = "1.7.10"))]
        accepted: bool,
        /// minecraft-data: `windowId`
        #[packet(version(start = "1.8.0"))]
        window_id: i8,
        #[packet(version(start = "1.8.0"))]
        action: i16,
        #[packet(version(start = "1.8.0"))]
        accepted: bool,
    }

    // ── TransactionPlayServerbound：Play/Serverbound（tier = typed）──
    #[packet(name = "minecraft:transaction", stage = Play, direction = Serverbound)]
    pub struct TransactionPlayServerbound {
        /// minecraft-data: `windowId`
        window_id: i8,
        action: i16,
        accepted: bool,
    }
}
