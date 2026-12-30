//! `minecraft:sound_entity`：Play / Clientbound。
//!
//! 组合：
//!   - Play / Clientbound：协议 477..779（1.14.0..26.4.1），tier = typed
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 协议 776..779（26.2–26.4.1）：minecraft-data 无字段；默认沿用 775 布局，并按 ViaVersion 26.x 协议代码 +
//!   NeoForge 26.x javadoc + 同形包推理逐包打补丁（**推导，未官方验证**；详见 tools/gen_packets.py 的 PATCHES / OVERRIDE_STRUCTS）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet::versioned;
use qexed_packet::net_types::VarInt;
use crate::net_md_generated::{MdN0216_itemsoundholder, MdP0865};

versioned! {
    // ── SoundEntity：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:sound_entity", stage = Play, direction = Clientbound)]
    pub struct SoundEntity {
        /// minecraft-data: `soundId`
        #[packet(version(end = "1.19.2"))]
        sound_id: VarInt,
        /// minecraft-data: `soundCategory`
        #[packet(version(end = "1.19.2"))]
        sound_category: VarInt,
        /// minecraft-data: `entityId`
        #[packet(version(end = "1.19.2"))]
        entity_id: VarInt,
        #[packet(version(end = "1.19.2"))]
        volume: f32,
        #[packet(version(end = "1.19.2"))]
        pitch: f32,
        /// 同一 wire 槽位的另一版本段声明（原名 `seed`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.19.0", end = "1.19.2"))]
        seed_v2: i64,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）
        #[packet(version(start = "1.19.3", end = "1.20.4"))]
        body: MdP0865,
        #[packet(version(start = "1.20.5"))]
        sound: Box<MdN0216_itemsoundholder>,
        /// minecraft-data: `soundCategory`；同一 wire 槽位的另一版本段声明（原名 `sound_category`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.5"))]
        sound_category_v2: Box<VarInt>,
        /// minecraft-data: `entityId`；同一 wire 槽位的另一版本段声明（原名 `entity_id`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.5"))]
        entity_id_v2: VarInt,
        /// 同一 wire 槽位的另一版本段声明（原名 `volume`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.5"))]
        volume_v2: f32,
        /// 同一 wire 槽位的另一版本段声明（原名 `pitch`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.5"))]
        pitch_v2: f32,
        #[packet(version(start = "1.20.5"))]
        seed: i64,
    }
}
