//! `minecraft:section_blocks_update`：Play / Clientbound。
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
use qexed_packet::net_types::{VarInt, VarLong};
use crate::net_md_generated::{MdP0780, MdS0782};

versioned! {
    // ── SectionBlocksUpdate：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:section_blocks_update", stage = Play, direction = Clientbound)]
    pub struct SectionBlocksUpdate {
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）
        #[packet(version(end = "1.7.10"))]
        body: MdP0780,
        /// minecraft-data: `chunkX`
        #[packet(version(start = "1.8.0", end = "1.16.1"))]
        chunk_x: i32,
        /// minecraft-data: `chunkZ`
        #[packet(version(start = "1.8.0", end = "1.16.1"))]
        chunk_z: i32,
        #[packet(version(start = "1.8.0", end = "1.16.1"))]
        records: Vec<MdS0782>,
        /// minecraft-data: `chunkCoordinates`
        #[packet(version(start = "1.16.2"))]
        chunk_coordinates: u64,
        /// minecraft-data: `notTrustEdges`
        #[packet(version(start = "1.16.2", end = "1.19.0"))]
        not_trust_edges: bool,
        /// 同一 wire 槽位的另一版本段声明（原名 `records`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.16.2", end = "1.18.2"))]
        records_v2: Vec<VarLong>,
        /// 同一 wire 槽位的另一版本段声明（原名 `records`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.19.0", end = "1.19.0"))]
        records_v3: Vec<VarInt>,
        /// minecraft-data: `suppressLightUpdates`
        #[packet(version(start = "1.19.1", end = "1.19.4"))]
        suppress_light_updates: bool,
        /// 同一 wire 槽位的另一版本段声明（原名 `records`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.19.1"))]
        records_v4: Vec<VarInt>,
    }
}
