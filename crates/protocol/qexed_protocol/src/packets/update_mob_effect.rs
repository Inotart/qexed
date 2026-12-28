//! `minecraft:update_mob_effect`：Play / Clientbound。
//!
//! 组合：
//!   - Play / Clientbound：协议 4..779（1.7.2..26.4.1），tier = typed
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 协议 776..779（26.2–26.4.1）：minecraft-data 无字段；默认沿用 775 布局，并按 ViaVersion 26.x 协议代码 +
//!   NeoForge 26.x javadoc + 同形包推理逐包打补丁（**推导，未官方验证**；详见 tools/gen_packets.py 的 PATCHES / OVERRIDE_STRUCTS）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet::versioned;
use qexed_packet::net_types::{AnyNbt, VarInt};

versioned! {
    // ── UpdateMobEffect：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:update_mob_effect", stage = Play, direction = Clientbound)]
    pub struct UpdateMobEffect {
        /// minecraft-data: `entityId`
        #[packet(version(end = "1.7.10"))]
        entity_id: i32,
        /// minecraft-data: `effectId`
        #[packet(version(end = "1.7.10"))]
        effect_id: i8,
        #[packet(version(end = "1.7.10"))]
        amplifier: i8,
        #[packet(version(end = "1.7.10"))]
        duration: i16,
        /// minecraft-data: `entityId`
        #[packet(version(start = "1.8.0"))]
        entity_id: VarInt,
        /// minecraft-data: `effectId`
        #[packet(version(start = "1.8.0", end = "1.18.1"))]
        effect_id: i8,
        #[packet(version(start = "1.8.0", end = "1.18.1"))]
        amplifier: i8,
        #[packet(version(start = "1.8.0", end = "1.18.1"))]
        duration: VarInt,
        /// minecraft-data: `hideParticles`；同一 wire 槽位的另一版本段声明（原名 `hide_particles`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.8.0", end = "1.8.9"))]
        hide_particles_v2: bool,
        /// minecraft-data: `hideParticles`
        #[packet(version(start = "1.9.0", end = "1.18.1"))]
        hide_particles: i8,
        /// minecraft-data: `effectId`
        #[packet(version(start = "1.18.2"))]
        effect_id: VarInt,
        #[packet(version(start = "1.18.2", end = "1.20.4"))]
        amplifier: i8,
        #[packet(version(start = "1.18.2", end = "1.20.4"))]
        duration: VarInt,
        /// minecraft-data: `hideParticles`；同一 wire 槽位的另一版本段声明（原名 `hide_particles`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.18.2", end = "1.20.4"))]
        hide_particles_v3: i8,
        /// minecraft-data: `factorCodec`
        #[packet(version(start = "1.19.0", end = "1.20.4"))]
        factor_codec: Option<AnyNbt>,
        #[packet(version(start = "1.20.5"))]
        amplifier: VarInt,
        #[packet(version(start = "1.20.5"))]
        duration: VarInt,
        #[packet(version(start = "1.20.5"))]
        flags: u8,
    }
}
