//! `minecraft:named_sound_effect`：Play / Clientbound。
//!
//! 组合：
//!   - Play / Clientbound：协议 4..760（1.7.2..1.19.2），tier = typed
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 本包在 776..779（26.2–26.4.1）不存在或布局与 775 相同（无 ViaVersion 记录的 wire 变化）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet_macros::versioned;
use qexed_packet::net_types::VarInt;

versioned! {
    // ── NamedSoundEffect：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:named_sound_effect", stage = Play, direction = Clientbound)]
    pub struct NamedSoundEffect {
        /// minecraft-data: `soundName`
        sound_name: String,
        #[packet(version(end = "1.8.9"))]
        x: i32,
        #[packet(version(end = "1.8.9"))]
        y: i32,
        #[packet(version(end = "1.8.9"))]
        z: i32,
        #[packet(version(end = "1.8.9"))]
        volume: f32,
        #[packet(version(end = "1.8.9"))]
        pitch: u8,
        /// minecraft-data: `soundCategory`
        #[packet(version(start = "1.9.0"))]
        sound_category: VarInt,
        #[packet(version(start = "1.9.0"))]
        x: i32,
        #[packet(version(start = "1.9.0"))]
        y: i32,
        #[packet(version(start = "1.9.0"))]
        z: i32,
        #[packet(version(start = "1.9.0"))]
        volume: f32,
        #[packet(version(start = "1.9.0", end = "1.9.4"))]
        pitch: u8,
        #[packet(version(start = "1.10.0"))]
        pitch: f32,
        #[packet(version(start = "1.19.0"))]
        seed: i64,
    }
}
