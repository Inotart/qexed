//! `minecraft:map_chunk_bulk`：Play / Clientbound。
//!
//! 组合：
//!   - Play / Clientbound：协议 4..47（1.7.2..1.8.9），tier = typed
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 本包在 776..779（26.2–26.4.1）不存在或布局与 775 相同（无 ViaVersion 记录的 wire 变化）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet::versioned;
use qexed_packet::net_types::RestBuffer;
use crate::net_md_generated::{MdP0534, MdS0536};

versioned! {
    // ── MapChunkBulk：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:map_chunk_bulk", stage = Play, direction = Clientbound)]
    pub struct MapChunkBulk {
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）
        #[packet(version(end = "1.7.10"))]
        body: MdP0534,
        /// minecraft-data: `skyLightSent`
        #[packet(version(start = "1.8.0"))]
        sky_light_sent: bool,
        #[packet(version(start = "1.8.0"))]
        meta: Vec<MdS0536>,
        #[packet(version(start = "1.8.0"))]
        data: RestBuffer,
    }
}
