//! `minecraft:update_tags`：Configuration、Play / Clientbound。
//!
//! 组合：
//!   - Configuration / Clientbound：协议 764..779（1.20.2..26.4.1），tier = typed
//!   - Play / Clientbound：协议 393..779（1.13.0..26.4.1），tier = typed
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 协议 776..779（26.2–26.4.1）：minecraft-data 无字段；默认沿用 775 布局，并按 ViaVersion 26.x 协议代码 +
//!   NeoForge 26.x javadoc + 同形包推理逐包打补丁（**推导，未官方验证**；详见 tools/gen_packets.py 的 PATCHES / OVERRIDE_STRUCTS）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet::versioned;
use crate::net_extra::{TagEntry, TagGroup};

versioned! {
    // ── UpdateTagsConfigurationClientbound：Configuration/Clientbound（tier = typed）──
    #[packet(name = "minecraft:update_tags", stage = Configuration, direction = Clientbound)]
    pub struct UpdateTagsConfigurationClientbound {
        tags: Vec<TagGroup>,
    }

    // ── UpdateTagsPlayClientbound：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:update_tags", stage = Play, direction = Clientbound)]
    pub struct UpdateTagsPlayClientbound {
        /// minecraft-data: `blockTags`
        #[packet(version(end = "1.16.5"))]
        block_tags: Vec<TagEntry>,
        /// minecraft-data: `itemTags`
        #[packet(version(end = "1.16.5"))]
        item_tags: Vec<TagEntry>,
        /// minecraft-data: `fluidTags`
        #[packet(version(end = "1.16.5"))]
        fluid_tags: Vec<TagEntry>,
        /// minecraft-data: `entityTags`
        #[packet(version(start = "1.14.0", end = "1.16.5"))]
        entity_tags: Vec<TagEntry>,
        #[packet(version(start = "1.17.0"))]
        tags: Vec<TagGroup>,
    }
}
