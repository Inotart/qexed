//! `minecraft:change_difficulty`：Play / Clientbound、Serverbound。
//!
//! 组合：
//!   - Play / Clientbound：协议 47..779（1.8.0..26.4.1），tier = typed
//!   - Play / Serverbound：协议 477..779（1.14.0..26.4.1），tier = typed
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
    // ── ChangeDifficultyPlayClientbound：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:change_difficulty", stage = Play, direction = Clientbound)]
    pub struct ChangeDifficultyPlayClientbound {
        #[packet(version(end = "1.21.5"))]
        difficulty: u8,
        /// minecraft-data: `difficultyLocked`
        #[packet(version(start = "1.14.0", end = "1.21.5"))]
        difficulty_locked: bool,
        #[packet(version(start = "1.21.6"))]
        difficulty: VarInt,
        /// minecraft-data: `difficultyLocked`；同一 wire 槽位的另一版本段声明（原名 `difficulty_locked`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.6"))]
        difficulty_locked_v2: bool,
    }

    // ── ChangeDifficultyPlayServerbound：Play/Serverbound（tier = typed）──
    #[packet(name = "minecraft:change_difficulty", stage = Play, direction = Serverbound)]
    pub struct ChangeDifficultyPlayServerbound {
        /// minecraft-data: `newDifficulty`
        #[packet(version(end = "1.21.5"))]
        new_difficulty: u8,
        /// minecraft-data: `newDifficulty`
        #[packet(version(start = "1.21.6"))]
        new_difficulty: VarInt,
    }
}
