//! `minecraft:level_chunk_with_light`：Play / Clientbound。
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
use qexed_packet::net_types::{AnyNbt, ByteArray, VarInt};
use crate::net_md_generated::{MdN0387_chunkblockentity, MdN0388_chunkblockentity, MdP0382, MdP0384, MdP0385, MdS0389, MdS0391};

versioned! {
    // ── LevelChunkWithLight：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:level_chunk_with_light", stage = Play, direction = Clientbound)]
    pub struct LevelChunkWithLight {
        #[packet(version(end = "1.14.4"))]
        x: i32,
        #[packet(version(end = "1.14.4"))]
        z: i32,
        /// minecraft-data: `groundUp`
        #[packet(version(end = "1.14.4"))]
        ground_up: bool,
        /// minecraft-data: `bitMap`；同一 wire 槽位的另一版本段声明（原名 `bit_map`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(end = "1.8.9"))]
        bit_map_v2: u16,
        /// minecraft-data: `addBitMap`
        #[packet(version(end = "1.7.10"))]
        add_bit_map: u16,
        /// minecraft-data: `compressedChunkData`
        #[packet(version(end = "1.7.10"))]
        compressed_chunk_data: Vec<u8>,
        /// minecraft-data: `chunkData`；同一 wire 槽位的另一版本段声明（原名 `chunk_data`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.8.0", end = "1.8.9"))]
        chunk_data_v2: ByteArray,
        /// minecraft-data: `bitMap`
        #[packet(version(start = "1.9.0", end = "1.14.4"))]
        bit_map: VarInt,
        /// minecraft-data: `chunkData`；同一 wire 槽位的另一版本段声明（原名 `chunk_data`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.9.0", end = "1.13.2"))]
        chunk_data_v3: ByteArray,
        /// minecraft-data: `blockEntities`
        #[packet(version(start = "1.9.3", end = "1.13.2"))]
        block_entities: Vec<AnyNbt>,
        /// 同一 wire 槽位的另一版本段声明（原名 `heightmaps`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.14.0", end = "1.14.4"))]
        heightmaps_v2: AnyNbt,
        /// minecraft-data: `chunkData`；同一 wire 槽位的另一版本段声明（原名 `chunk_data`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.14.0", end = "1.14.4"))]
        chunk_data_v4: ByteArray,
        /// minecraft-data: `blockEntities`；同一 wire 槽位的另一版本段声明（原名 `block_entities`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.14.0", end = "1.14.4"))]
        block_entities_v2: Vec<AnyNbt>,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.15.0", end = "1.15.2"))]
        body_v2: MdP0382,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.16.0", end = "1.16.1"))]
        body_v3: MdP0384,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）
        #[packet(version(start = "1.16.2", end = "1.16.5"))]
        body: MdP0385,
        /// 同一 wire 槽位的另一版本段声明（原名 `x`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.17.0"))]
        x_v2: i32,
        /// 同一 wire 槽位的另一版本段声明（原名 `z`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.17.0"))]
        z_v2: i32,
        /// minecraft-data: `bitMap`；同一 wire 槽位的另一版本段声明（原名 `bit_map`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.17.0", end = "1.17.1"))]
        bit_map_v3: Vec<i64>,
        #[packet(version(start = "1.17.0", end = "1.21.4"))]
        heightmaps: AnyNbt,
        #[packet(version(start = "1.17.0", end = "1.17.1"))]
        biomes: Vec<VarInt>,
        /// minecraft-data: `chunkData`
        #[packet(version(start = "1.17.0", end = "1.21.4"))]
        chunk_data: ByteArray,
        /// minecraft-data: `blockEntities`；同一 wire 槽位的另一版本段声明（原名 `block_entities`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.17.0", end = "1.17.1"))]
        block_entities_v3: Vec<AnyNbt>,
        /// minecraft-data: `blockEntities`；同一 wire 槽位的另一版本段声明（原名 `block_entities`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.18.0", end = "1.20.1"))]
        block_entities_v4: Vec<Box<MdN0387_chunkblockentity>>,
        /// minecraft-data: `trustEdges`
        #[packet(version(start = "1.18.0", end = "1.19.4"))]
        trust_edges: bool,
        /// minecraft-data: `skyLightMask`；同一 wire 槽位的另一版本段声明（原名 `sky_light_mask`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.18.0", end = "1.20.1"))]
        sky_light_mask_v2: Vec<i64>,
        /// minecraft-data: `blockLightMask`；同一 wire 槽位的另一版本段声明（原名 `block_light_mask`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.18.0", end = "1.20.1"))]
        block_light_mask_v2: Vec<i64>,
        /// minecraft-data: `emptySkyLightMask`；同一 wire 槽位的另一版本段声明（原名 `empty_sky_light_mask`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.18.0", end = "1.20.1"))]
        empty_sky_light_mask_v2: Vec<i64>,
        /// minecraft-data: `emptyBlockLightMask`；同一 wire 槽位的另一版本段声明（原名 `empty_block_light_mask`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.18.0", end = "1.20.1"))]
        empty_block_light_mask_v2: Vec<i64>,
        /// minecraft-data: `skyLight`；同一 wire 槽位的另一版本段声明（原名 `sky_light`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.18.0", end = "1.20.1"))]
        sky_light_v2: Vec<Vec<u8>>,
        /// minecraft-data: `blockLight`；同一 wire 槽位的另一版本段声明（原名 `block_light`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.18.0", end = "1.20.1"))]
        block_light_v2: Vec<Vec<u8>>,
        /// minecraft-data: `blockEntities`；同一 wire 槽位的另一版本段声明（原名 `block_entities`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.2", end = "1.21.4"))]
        block_entities_v5: Vec<Box<MdN0388_chunkblockentity>>,
        /// minecraft-data: `skyLightMask`；同一 wire 槽位的另一版本段声明（原名 `sky_light_mask`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.2", end = "1.21.4"))]
        sky_light_mask_v3: Vec<i64>,
        /// minecraft-data: `blockLightMask`；同一 wire 槽位的另一版本段声明（原名 `block_light_mask`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.2", end = "1.21.4"))]
        block_light_mask_v3: Vec<i64>,
        /// minecraft-data: `emptySkyLightMask`；同一 wire 槽位的另一版本段声明（原名 `empty_sky_light_mask`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.2", end = "1.21.4"))]
        empty_sky_light_mask_v3: Vec<i64>,
        /// minecraft-data: `emptyBlockLightMask`；同一 wire 槽位的另一版本段声明（原名 `empty_block_light_mask`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.2", end = "1.21.4"))]
        empty_block_light_mask_v3: Vec<i64>,
        /// minecraft-data: `skyLight`；同一 wire 槽位的另一版本段声明（原名 `sky_light`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.2", end = "1.21.4"))]
        sky_light_v3: Vec<Vec<u8>>,
        /// minecraft-data: `blockLight`；同一 wire 槽位的另一版本段声明（原名 `block_light`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.2", end = "1.21.4"))]
        block_light_v3: Vec<Vec<u8>>,
        /// 同一 wire 槽位的另一版本段声明（原名 `heightmaps`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.5", end = "1.21.5"))]
        heightmaps_v3: Vec<MdS0389>,
        /// minecraft-data: `chunkData`；同一 wire 槽位的另一版本段声明（原名 `chunk_data`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.5", end = "1.21.5"))]
        chunk_data_v5: Box<ByteArray>,
        /// minecraft-data: `blockEntities`；同一 wire 槽位的另一版本段声明（原名 `block_entities`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.5", end = "1.21.5"))]
        block_entities_v6: Vec<Box<MdN0388_chunkblockentity>>,
        /// minecraft-data: `skyLightMask`；同一 wire 槽位的另一版本段声明（原名 `sky_light_mask`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.5", end = "1.21.5"))]
        sky_light_mask_v4: Vec<i64>,
        /// minecraft-data: `blockLightMask`；同一 wire 槽位的另一版本段声明（原名 `block_light_mask`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.5", end = "1.21.5"))]
        block_light_mask_v4: Vec<i64>,
        /// minecraft-data: `emptySkyLightMask`；同一 wire 槽位的另一版本段声明（原名 `empty_sky_light_mask`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.5", end = "1.21.5"))]
        empty_sky_light_mask_v4: Vec<i64>,
        /// minecraft-data: `emptyBlockLightMask`；同一 wire 槽位的另一版本段声明（原名 `empty_block_light_mask`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.5", end = "1.21.5"))]
        empty_block_light_mask_v4: Vec<i64>,
        /// minecraft-data: `skyLight`；同一 wire 槽位的另一版本段声明（原名 `sky_light`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.5", end = "1.21.5"))]
        sky_light_v4: Vec<Vec<u8>>,
        /// minecraft-data: `blockLight`；同一 wire 槽位的另一版本段声明（原名 `block_light`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.5", end = "1.21.5"))]
        block_light_v4: Vec<Vec<u8>>,
        /// 同一 wire 槽位的另一版本段声明（原名 `heightmaps`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.6"))]
        heightmaps_v4: Vec<MdS0391>,
        /// minecraft-data: `chunkData`；同一 wire 槽位的另一版本段声明（原名 `chunk_data`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.6"))]
        chunk_data_v6: Box<ByteArray>,
        /// minecraft-data: `blockEntities`；同一 wire 槽位的另一版本段声明（原名 `block_entities`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.6"))]
        block_entities_v7: Vec<Box<MdN0388_chunkblockentity>>,
        /// minecraft-data: `skyLightMask`
        #[packet(version(start = "1.21.6"))]
        sky_light_mask: Vec<i64>,
        /// minecraft-data: `blockLightMask`
        #[packet(version(start = "1.21.6"))]
        block_light_mask: Vec<i64>,
        /// minecraft-data: `emptySkyLightMask`
        #[packet(version(start = "1.21.6"))]
        empty_sky_light_mask: Vec<i64>,
        /// minecraft-data: `emptyBlockLightMask`
        #[packet(version(start = "1.21.6"))]
        empty_block_light_mask: Vec<i64>,
        /// minecraft-data: `skyLight`
        #[packet(version(start = "1.21.6"))]
        sky_light: Vec<Vec<u8>>,
        /// minecraft-data: `blockLight`
        #[packet(version(start = "1.21.6"))]
        block_light: Vec<Vec<u8>>,
    }
}
