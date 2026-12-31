//! 764..=777 Play Clientbound 内容与数值 ID 投影。
//!
//! 权威输入恒为 779（26.4.1）Play 帧。所有改写按字段语义解析/重编码，
//! 热路径只查 [`super::legacy_mappings::LegacyMappings`] 预建稠密表，
//! 不在逐方块/逐实体循环中查字符串或哈希。

use bytes::BytesMut;

use crate::context::TranslationContext;
use crate::error::TranslateError;
use crate::packet::TranslatedPacket;

use super::legacy_mappings::{mappings_for, LegacyMappings};
use super::protocol_legacy::{
    read_byte_array, skip_optional_block_entity_nbt, write_light_bit_set_as_long_array,
    MAX_CHUNK_DATA_LEN, MAX_LIGHT_DATA_LEN,
};
use super::wire::{
    write_bool, write_i32, write_i64, write_string, write_u8, write_varint, WireCursor,
};

const SECTION_COUNT: usize = 24;
const SECTION_VOLUME: usize = 4096;
const BIOME_VOLUME: usize = 64;
const MAX_PALETTE_LEN: i32 = 4096;
const MAX_ENTRIES: i32 = 65_536;
const MAX_COMPONENTS: i32 = 256;
const MAX_NBT_DEPTH: usize = 64;
const MAX_NBT_ITEMS: i32 = 65_536;

/// 779 `ItemStack.OPTIONAL_STREAM_CODEC` 的非空栈（含数据组件补丁原始字节）。
struct ItemStack779 {
    item: i32,
    count: i32,
    added: Vec<(i32, Vec<u8>)>,
    removed: Vec<i32>,
}

/// 跳过网络 NBT 匿名根标签（779 `writeAnyTag`：1 字节 tagId + 无名称内容）。
fn skip_nbt(reader: &mut WireCursor<'_>, depth: usize) -> Result<(), TranslateError> {
    if depth > MAX_NBT_DEPTH {
        return Err(TranslateError::FrameDecode("NBT 递归深度超限".into()));
    }
    let tag = reader.read_u8()?;
    skip_nbt_payload(reader, tag, depth)
}

fn skip_nbt_payload(
    reader: &mut WireCursor<'_>,
    tag: u8,
    depth: usize,
) -> Result<(), TranslateError> {
    match tag {
        0x00 => Ok(()), // TAG_End
        0x01 => {
            reader.read_bytes(1)?;
            Ok(())
        }
        0x02 => {
            reader.read_bytes(2)?;
            Ok(())
        }
        0x03 | 0x05 => {
            reader.read_bytes(4)?;
            Ok(())
        }
        0x04 | 0x06 => {
            reader.read_bytes(8)?;
            Ok(())
        }
        0x07 | 0x0b | 0x0c => {
            let elem_size = match tag {
                0x07 => 1, // ByteArray
                0x0b => 4, // IntArray
                _ => 8,    // LongArray
            };
            let len = reader.read_i32()?;
            if !(0..=MAX_NBT_ITEMS).contains(&len) {
                return Err(TranslateError::FrameDecode(format!("NBT 数组长度非法: {len}")));
            }
            reader.read_bytes(len as usize * elem_size)?;
            Ok(())
        }
        0x08 => {
            // String：u16 BE 长度 + UTF-8 字节（Java DataOutput.writeUTF）。
            let len = u16::from_be_bytes([reader.read_u8()?, reader.read_u8()?]);
            reader.read_bytes(len as usize)?;
            Ok(())
        }
        0x09 => {
            // List：元素 tag 类型 + i32 BE 长度 + 逐元素内容。
            let child = reader.read_u8()?;
            let len = reader.read_i32()?;
            if !(0..=MAX_NBT_ITEMS).contains(&len) {
                return Err(TranslateError::FrameDecode(format!("NBT List 长度非法: {len}")));
            }
            if len > 0 && child == 0x00 {
                return Err(TranslateError::FrameDecode(
                    "NBT List 非空却声明 TAG_End 元素".into(),
                ));
            }
            for _ in 0..len {
                skip_nbt_payload(reader, child, depth + 1)?;
            }
            Ok(())
        }
        0x0a => {
            // Compound：逐字段 (tag 类型 + u16 BE 名称长度 + 名称 + 内容)，以 TAG_End 结束。
            loop {
                let child = reader.read_u8()?;
                if child == 0x00 {
                    break;
                }
                let name_len = u16::from_be_bytes([reader.read_u8()?, reader.read_u8()?]);
                reader.read_bytes(name_len as usize)?;
                skip_nbt_payload(reader, child, depth + 1)?;
            }
            Ok(())
        }
        other => Err(TranslateError::FrameDecode(format!(
            "未知 NBT tag: {other:#04x}"
        ))),
    }
}

/// 跳过 779 数据组件载荷；仅支持已确认网络布局的组件类型，其余明确报错。
fn skip_component_779(
    reader: &mut WireCursor<'_>,
    component_type: i32,
) -> Result<(), TranslateError> {
    match component_type {
        // custom_data=0：网络 NBT Compound；custom_name=6 / item_name=9：Component 网络 NBT。
        0 | 6 | 9 => skip_nbt(reader, 0),
        // lore=11：VarInt 行数 + 每行 Component 网络 NBT。
        11 => {
            let len = reader.read_varint()?;
            if !(0..=MAX_COMPONENTS).contains(&len) {
                return Err(TranslateError::FrameDecode(format!("lore 行数非法: {len}")));
            }
            for _ in 0..len {
                skip_nbt(reader, 0)?;
            }
            Ok(())
        }
        other => Err(TranslateError::FrameDecode(format!(
            "不支持的 779 数据组件类型: {other}"
        ))),
    }
}

/// 779 `ItemStack.OPTIONAL_STREAM_CODEC`（空栈 VarInt 0；非空 count + item + added + removed）。
fn read_item_stack_779(
    reader: &mut WireCursor<'_>,
) -> Result<Option<ItemStack779>, TranslateError> {
    let count = reader.read_varint()?;
    if count <= 0 {
        return Ok(None);
    }
    if count > 64 {
        return Err(TranslateError::FrameDecode(format!("ItemStack 数量非法: {count}")));
    }
    let item = reader.read_varint()?;
    if !(0..=1_686).contains(&item) {
        return Err(TranslateError::FrameDecode(format!("ItemStack 物品 ID 越界: {item}")));
    }
    let added = reader.read_varint()?;
    let removed = reader.read_varint()?;
    // 官方 26.4.1 DataComponentPatch.STREAM_CODEC：先写 added_count 与 removed_count，
    // 再依次写 added 条目 (id + payload) 和 removed 的 id。
    if !(0..=MAX_COMPONENTS).contains(&added) {
        return Err(TranslateError::FrameDecode(format!(
            "ItemStack added 组件数非法: {added}"
        )));
    }
    if !(0..=MAX_COMPONENTS).contains(&removed) {
        return Err(TranslateError::FrameDecode(format!(
            "ItemStack removed 组件数非法: {removed}"
        )));
    }
    let mut added_components = Vec::with_capacity(added as usize);
    for _ in 0..added {
        let component_type = reader.read_varint()?;
        if component_type < 0 {
            return Err(TranslateError::FrameDecode(format!(
                "ItemStack 组件类型 ID 非法: {component_type}"
            )));
        }
        let start = reader.position();
        skip_component_779(reader, component_type)?;
        let payload = reader.slice_from(start).to_vec();
        added_components.push((component_type, payload));
    }
    let mut removed_components = Vec::with_capacity(removed as usize);
    for _ in 0..removed {
        let component_type = reader.read_varint()?;
        if component_type < 0 {
            return Err(TranslateError::FrameDecode(format!(
                "ItemStack 组件类型 ID 非法: {component_type}"
            )));
        }
        removed_components.push(component_type);
    }
    Ok(Some(ItemStack779 {
        item,
        count,
        added: added_components,
        removed: removed_components,
    }))
}

/// 779 数据组件类型 ID → 目标协议组件 ID；映射不到时返回 `None`（丢弃该组件）。
fn mapped_component(ctx: &TranslationContext, id: i32) -> Option<i32> {
    let ident = crate::mappings_generated::id_to_identifier(779, "data_component_type", id)
        .or_else(|| crate::mappings_generated::id_to_identifier(778, "data_component_type", id))?;
    crate::mappings_generated::identifier_to_id(
        ctx.client_protocol,
        "data_component_type",
        ident,
    )
}

fn write_item_stack_target(
    out: &mut BytesMut,
    stack: Option<&ItemStack779>,
    map: &LegacyMappings,
    ctx: &TranslationContext,
) {
    match stack {
        None => {
            if map.old_item_stack {
                out.extend_from_slice(&[0]);
            } else {
                write_varint(out, 0);
            }
        }
        Some(stack) => {
            let mapped = mapped_item(ctx, map, stack.item as u32);
            if map.old_item_stack {
                out.extend_from_slice(&[1]);
                write_varint(out, mapped);
                out.extend_from_slice(&[stack.count as u8, 0x00]); // count + TAG_End（无 NBT）
            } else {
                write_varint(out, stack.count);
                write_varint(out, mapped);
                let added: Vec<(i32, &[u8])> = stack
                    .added
                    .iter()
                    .filter_map(|(id, payload)| {
                        mapped_component(ctx, *id).map(|mapped_id| (mapped_id, payload.as_slice()))
                    })
                    .collect();
                let removed: Vec<i32> = stack
                    .removed
                    .iter()
                    .filter_map(|&id| mapped_component(ctx, id))
                    .collect();
                write_varint(out, added.len() as i32);
                write_varint(out, removed.len() as i32);
                for (mapped_id, payload) in added {
                    write_varint(out, mapped_id);
                    out.extend_from_slice(payload);
                }
                for mapped_id in removed {
                    write_varint(out, mapped_id);
                }
            }
        }
    }
}

const HEIGHTMAP_NAMES: [&str; 6] = [
    "WORLD_SURFACE_WG",
    "WORLD_SURFACE",
    "OCEAN_FLOOR_WG",
    "OCEAN_FLOOR",
    "MOTION_BLOCKING",
    "MOTION_BLOCKING_NO_LEAVES",
];

pub(crate) fn ceil_log2(value: usize) -> u32 {
    if value <= 1 {
        0
    } else {
        usize::BITS - (value - 1).leading_zeros()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ContainerKind {
    Blocks,
    Biomes,
}

fn write_packed_longs(out: &mut BytesMut, entries: &[u32], bits: u32) {
    if bits == 0 {
        return;
    }
    let per_long = (64 / bits) as usize;
    let mask = (1u64 << bits) - 1;
    for start in (0..entries.len()).step_by(per_long) {
        let mut word = 0_u64;
        for k in 0..per_long {
            if let Some(&value) = entries.get(start + k) {
                word |= ((value as u64) & mask) << (k * bits as usize);
            }
        }
        out.extend_from_slice(&(word as i64).to_be_bytes());
    }
}

fn expected_long_count(entries_len: usize, bits: u32) -> usize {
    // SimpleBitStorage.valuesPerLong = 64 / bits，long 数 = ceil(size / valuesPerLong)。
    let per_long = (64 / bits) as usize;
    entries_len.div_ceil(per_long)
}

/// 读取 779 `PalettedContainer$Data`（bits + palette + packed longs，无长度前缀）。
fn read_paletted_container(
    reader: &mut WireCursor<'_>,
    kind: ContainerKind,
    entries_len: usize,
    long_array_prefix: bool,
    out: &mut Vec<u32>,
) -> Result<(), TranslateError> {
    let bits = reader.read_u8()?;
    out.clear();
    if bits == 0 {
        let single = reader.read_varint()?;
        if single < 0 {
            return Err(TranslateError::FrameDecode("SINGLE 调色板 ID 为负".into()));
        }
        if long_array_prefix {
            let len = reader.read_varint()?;
            if len != 0 {
                return Err(TranslateError::FrameDecode(format!(
                    "SINGLE 调色板 long 数组长度非法: {len}"
                )));
            }
        }
        out.resize(entries_len, single as u32);
        return Ok(());
    }
    if bits > 16 {
        return Err(TranslateError::FrameDecode(format!("调色板位数非法: {bits}")));
    }
    let global = match kind {
        ContainerKind::Blocks => bits == 16,
        // 779 源生物群系 GlobalPalette 线格式位数为 7，非全局容器仅 0..=3 位。
        ContainerKind::Biomes => bits == 7,
    };
    let palette: Vec<u32> = if global {
        Vec::new()
    } else {
        let len = reader.read_varint()?;
        if !(1..=MAX_PALETTE_LEN).contains(&len) {
            return Err(TranslateError::FrameDecode(format!(
                "调色板长度非法: {len}"
            )));
        }
        let mut ids = Vec::with_capacity(len as usize);
        for _ in 0..len {
            let id = reader.read_varint()?;
            if id < 0 {
                return Err(TranslateError::FrameDecode("调色板全局 ID 为负".into()));
            }
            ids.push(id as u32);
        }
        ids
    };
    out.resize(entries_len, 0);
    let longs = expected_long_count(entries_len, bits as u32);
    if long_array_prefix {
        let len = reader.read_varint()?;
        if len as usize != longs {
            return Err(TranslateError::FrameDecode(format!(
                "packed longs 长度前缀不匹配: 期望 {longs}，实际 {len}"
            )));
        }
    }
    let per_long = (64 / bits) as usize;
    let mask = (1u64 << bits) - 1;
    let mut idx = 0;
    for _ in 0..longs {
        let word = reader.read_i64()? as u64;
        for k in 0..per_long {
            if idx >= entries_len {
                break;
            }
            let value = ((word >> (k * bits as usize)) & mask) as usize;
            let id = if global {
                value as u32
            } else {
                *palette.get(value).ok_or_else(|| {
                    TranslateError::FrameDecode(format!("调色板索引越界: {value}"))
                })?
            };
            out[idx] = id;
            idx += 1;
        }
    }
    if idx != entries_len {
        return Err(TranslateError::FrameDecode("调色板 packed longs 不足".into()));
    }
    Ok(())
}

/// 写入目标协议 `PalettedContainer$Data`（`long_array_prefix` 对 764..=769 为 true）。
fn write_paletted_container(
    out: &mut BytesMut,
    entries: &[u32],
    bits: u8,
    global: bool,
    global_ids: &[u32],
    long_array_prefix: bool,
) {
    out.extend_from_slice(&[bits]);
    if bits == 0 {
        write_varint(out, global_ids.first().copied().unwrap_or(0) as i32);
        if long_array_prefix {
            write_varint(out, 0);
        }
        return;
    }
    if !global {
        write_varint(out, global_ids.len() as i32);
        for &id in global_ids {
            write_varint(out, id as i32);
        }
    }
    let longs = expected_long_count(entries.len(), bits as u32);
    if long_array_prefix {
        write_varint(out, longs as i32);
    }
    if global {
        write_packed_longs(out, entries, bits as u32);
    } else {
        let index_of = |id: u32| -> u32 {
            global_ids
                .iter()
                .position(|&v| v == id)
                .unwrap_or(0) as u32
        };
        let local: Vec<u32> = entries.iter().map(|&id| index_of(id)).collect();
        write_packed_longs(out, &local, bits as u32);
    }
}

fn distinct_values(entries: &[u32], out: &mut Vec<u32>) {
    out.clear();
    for &value in entries {
        if !out.contains(&value) {
            out.push(value);
        }
    }
}

fn block_palette_bits(distinct: usize, protocol: i32) -> (u8, bool) {
    match distinct {
        0..=1 => (0, false),
        2..=16 => (4, false),
        17..=256 => (ceil_log2(distinct) as u8, false),
        _ => (if protocol <= 776 { 15 } else { 16 }, true),
    }
}

fn biome_palette_bits(distinct: usize, protocol: i32) -> (u8, bool) {
    let bits = ceil_log2(distinct) as u8;
    if bits <= 3 {
        (bits, false)
    } else {
        (if protocol <= 768 { 6 } else { 7 }, true)
    }
}

fn mapped_block(ctx: &TranslationContext, map: &LegacyMappings, id: u32) -> i32 {
    ctx.mappings
        .get(crate::context::MappingKind::Block, id as i32)
        .unwrap_or_else(|| map.blockstate(id as i32))
}

fn mapped_item(ctx: &TranslationContext, map: &LegacyMappings, id: u32) -> i32 {
    ctx.mappings
        .get(crate::context::MappingKind::Item, id as i32)
        .unwrap_or_else(|| map.item(id as i32))
}

fn mapped_blockentity(ctx: &TranslationContext, map: &LegacyMappings, id: i32) -> i32 {
    ctx.mappings
        .get(crate::context::MappingKind::Registry, id)
        .unwrap_or_else(|| map.blockentity(id))
}

/// 779 heightmaps map codec → 目标 heightmaps（≤769 为匿名 NBT CompoundTag）。
fn project_heightmaps(
    reader: &mut WireCursor<'_>,
    out: &mut BytesMut,
    nbt: bool,
) -> Result<(), TranslateError> {
    let count = reader.read_varint()?;
    if !(0..=6).contains(&count) {
        return Err(TranslateError::FrameDecode(format!(
            "heightmaps 数量非法: {count}"
        )));
    }
    if nbt {
        out.extend_from_slice(&[0x0a]); // TAG_Compound 匿名根
    } else {
        write_varint(out, count);
    }
    for _ in 0..count {
        let ordinal = reader.read_varint()?;
        if !(0..6).contains(&ordinal) {
            return Err(TranslateError::FrameDecode(format!(
                "heightmap ordinal 非法: {ordinal}"
            )));
        }
        let long_count = reader.read_varint()?;
        if !(0..=4_096).contains(&long_count) {
            return Err(TranslateError::FrameDecode(format!(
                "heightmap long 数非法: {long_count}"
            )));
        }
        let words = reader.read_bytes(long_count as usize * 8)?;
        if nbt {
            out.extend_from_slice(&[0x0c]); // TAG_LongArray
            let name = HEIGHTMAP_NAMES[ordinal as usize].as_bytes();
            out.extend_from_slice(&(name.len() as u16).to_be_bytes());
            out.extend_from_slice(name);
            out.extend_from_slice(&long_count.to_be_bytes());
        } else {
            write_varint(out, ordinal);
            write_varint(out, long_count);
        }
        out.extend_from_slice(words);
    }
    if nbt {
        out.extend_from_slice(&[0x00]);
    }
    Ok(())
}

fn project_chunk_sections(
    reader: &mut WireCursor<'_>,
    out: &mut BytesMut,
    map: &LegacyMappings,
    ctx: &TranslationContext,
) -> Result<(), TranslateError> {
    let sections_len = reader.read_varint()?;
    if !(0..MAX_CHUNK_DATA_LEN).contains(&sections_len) {
        return Err(TranslateError::FrameDecode(format!(
            "sections 长度非法: {sections_len}"
        )));
    }
    let bytes = reader.read_bytes(sections_len as usize)?;
    let mut sec_reader = WireCursor::new(bytes);
    let mut sections_out = BytesMut::with_capacity(bytes.len());
    let mut blocks = Vec::with_capacity(SECTION_VOLUME);
    let mut target_blocks = Vec::with_capacity(SECTION_VOLUME);
    let mut distinct_blocks = Vec::with_capacity(256);
    let mut biomes = Vec::with_capacity(SECTION_VOLUME);
    let mut target_biomes = Vec::with_capacity(BIOME_VOLUME);
    let mut distinct_biomes = Vec::with_capacity(BIOME_VOLUME);

    for sy in 0..SECTION_COUNT {
        let non_air_src = sec_reader.read_i16()?;
        if !(0..=4096).contains(&non_air_src) {
            return Err(TranslateError::FrameDecode(format!(
                "section {sy} nonEmptyBlockCount 非法: {non_air_src}"
            )));
        }
        // 权威源 779 的所有 section 均含 fluidCount；目标 ≤774 丢弃该字段。
        let fluid_src = sec_reader.read_i16()?;
        if !(0..=4096).contains(&fluid_src) {
            return Err(TranslateError::FrameDecode(format!(
                "section {sy} fluidCount 非法: {fluid_src}"
            )));
        }
        let _ = fluid_src;
        read_paletted_container(&mut sec_reader, ContainerKind::Blocks, SECTION_VOLUME, false, &mut blocks)?;
        read_paletted_container(&mut sec_reader, ContainerKind::Biomes, SECTION_VOLUME, false, &mut biomes)?;

        target_blocks.clear();
        let mut non_air = 0_u16;
        let mut fluid = 0_u16;
        for &id in &blocks {
            let mapped = mapped_block(ctx, map, id);
            let mapped = mapped.max(0) as u32;
            if mapped != 0 {
                non_air += 1;
            }
            // 流体判定基于权威源 779 的方块状态 ID，避免目标 ID 重编号后错位。
            if map.fluid(id as i32) {
                fluid += 1;
            }
            target_blocks.push(mapped);
        }

        // 779 16×16×16 quart biome 容器 → 目标 4×4×4（y*16 + z*4 + x）。
        target_biomes.clear();
        for by in 0..4 {
            for bz in 0..4 {
                for bx in 0..4 {
                    let src_idx = (by * 4) * 256 + (bz * 4) * 16 + (bx * 4);
                    let biome = biomes[src_idx];
                    let mapped = ctx
                        .mappings
                        .get(crate::context::MappingKind::Registry, biome as i32)
                        .unwrap_or_else(|| map.biome(biome as i32))
                        .max(0) as u32;
                    target_biomes.push(mapped);
                }
            }
        }

        sections_out.extend_from_slice(&non_air.to_be_bytes());
        if map.fluid_count {
            sections_out.extend_from_slice(&fluid.to_be_bytes());
        }

        distinct_values(&target_blocks, &mut distinct_blocks);
        let (bbits, bglobal) = block_palette_bits(distinct_blocks.len(), map.protocol);
        let b_ids = if bglobal {
            target_blocks.clone()
        } else {
            distinct_blocks.clone()
        };
        write_paletted_container(
            &mut sections_out,
            &target_blocks,
            bbits,
            bglobal,
            &b_ids,
            map.long_array_prefix,
        );

        distinct_values(&target_biomes, &mut distinct_biomes);
        let (nbits, nglobal) = biome_palette_bits(distinct_biomes.len(), map.protocol);
        let n_ids = if nglobal {
            target_biomes.clone()
        } else {
            distinct_biomes.clone()
        };
        write_paletted_container(
            &mut sections_out,
            &target_biomes,
            nbits,
            nglobal,
            &n_ids,
            map.long_array_prefix,
        );
    }
    sec_reader.ensure_consumed()?;
    write_varint(out, sections_out.len() as i32);
    out.extend_from_slice(&sections_out);
    Ok(())
}

fn project_block_entities(
    reader: &mut WireCursor<'_>,
    out: &mut BytesMut,
    map: &LegacyMappings,
    ctx: &TranslationContext,
) -> Result<(), TranslateError> {
    let count = reader.read_varint()?;
    if !(0..=MAX_ENTRIES).contains(&count) {
        return Err(TranslateError::FrameDecode(format!(
            "blockEntities 数量非法: {count}"
        )));
    }
    let mut kept = 0_i32;
    let mut entries = BytesMut::new();
    for _ in 0..count {
        let packed_xz = reader.read_u8()?;
        let y = reader.read_i16()?;
        let kind = reader.read_varint()?;
        let nbt_start = reader.position();
        skip_optional_block_entity_nbt(reader)?;
        let nbt = &reader_nbt_slice(reader, nbt_start);
        let mapped = mapped_blockentity(ctx, map, kind);
        if mapped < 0 {
            continue;
        }
        kept += 1;
        entries.extend_from_slice(&[packed_xz]);
        entries.extend_from_slice(&y.to_be_bytes());
        write_varint(&mut entries, mapped);
        entries.extend_from_slice(nbt);
    }
    write_varint(out, kept);
    out.extend_from_slice(&entries);
    Ok(())
}

/// 读取游标从 `start` 到当前位置之间的已消费字节（用于原样复制可选 NBT）。
/// 借自 `WireCursor` 的不可变切片，避免重新拷贝 NBT。
fn reader_nbt_slice<'a>(reader: &WireCursor<'a>, start: usize) -> &'a [u8] {
    reader.slice_from(start)
}

fn project_light_tail(
    reader: &mut WireCursor<'_>,
    out: &mut BytesMut,
    to_long_array: bool,
) -> Result<(), TranslateError> {
    if to_long_array {
        for what in ["skyYMask", "blockYMask", "emptySkyYMask", "emptyBlockYMask"] {
            write_light_bit_set_as_long_array(reader, out, what)?;
        }
    } else {
        // 777/779 同为 byte-array BitSet：校验长度后原样透传四个掩码。
        let masks_start = reader.position();
        for what in ["skyYMask", "blockYMask", "emptySkyYMask", "emptyBlockYMask"] {
            skip_byte_array(reader, 1_024, what)?;
        }
        out.extend_from_slice(reader.slice_from(masks_start));
    }
    let tail_start = reader.position();
    for what in ["skyUpdates", "blockUpdates"] {
        let count = reader.read_varint()?;
        if !(0..=4_096).contains(&count) {
            return Err(TranslateError::FrameDecode(format!(
                "{what} 数量非法: {count}"
            )));
        }
        for _ in 0..count {
            skip_byte_array(reader, MAX_LIGHT_DATA_LEN, what)?;
        }
    }
    reader.ensure_consumed()?;
    out.extend_from_slice(&reader.full_slice()[tail_start..]);
    Ok(())
}

fn skip_byte_array(
    reader: &mut WireCursor<'_>,
    max_len: i32,
    what: &str,
) -> Result<(), TranslateError> {
    read_byte_array(reader, max_len, what).map(|_| ())
}

/// 779 Play `level_chunk_with_light` → 目标协议完整区块内容 + 光照投影。
pub(crate) fn project_level_chunk_with_light(
    packet: &mut TranslatedPacket,
    ctx: &TranslationContext,
) -> Result<(), TranslateError> {
    let map = mappings_for(ctx.client_protocol);
    let mut reader = WireCursor::new(&packet.payload);
    let chunk_x = reader.read_i32()?;
    let chunk_z = reader.read_i32()?;
    let mut out = BytesMut::with_capacity(packet.payload.len());
    write_i32(&mut out, chunk_x);
    write_i32(&mut out, chunk_z);

    project_heightmaps(&mut reader, &mut out, map.nbt_heightmaps)?;

    // 779 `ClientboundLevelChunkWithLightPacket`：x/z + heightmaps map +
    // VarInt sections_len + sections + VarInt blockEntities count + 光照尾段。
    project_chunk_sections(&mut reader, &mut out, map, ctx)?;
    project_block_entities(&mut reader, &mut out, map, ctx)?;

    project_light_tail(&mut reader, &mut out, ctx.client_protocol <= 776)?;
    packet.payload = out;
    Ok(())
}

/// 779 `block_update`：i64 BE packed pos + VarInt state id。
pub(crate) fn project_block_update(
    packet: &mut TranslatedPacket,
    ctx: &TranslationContext,
) -> Result<(), TranslateError> {
    let map = mappings_for(ctx.client_protocol);
    let mut reader = WireCursor::new(&packet.payload);
    let packed = reader.read_i64()?;
    let state = reader.read_varint()?;
    if !(0..37_840).contains(&state) {
        return Err(TranslateError::FrameDecode(format!(
            "block_update state id 越界: {state}"
        )));
    }
    reader.ensure_consumed()?;
    let mut out = BytesMut::with_capacity(packet.payload.len());
    write_i64(&mut out, packed);
    write_varint(&mut out, mapped_block(ctx, map, state as u32));
    packet.payload = out;
    Ok(())
}

fn project_item_stack_payload(
    packet: &mut TranslatedPacket,
    ctx: &TranslationContext,
    old_prefix_bytes: usize,
) -> Result<(), TranslateError> {
    let map = mappings_for(ctx.client_protocol);
    let mut reader = WireCursor::new(&packet.payload);
    let prefix = if old_prefix_bytes > 0 {
        reader.read_bytes(old_prefix_bytes)?
    } else {
        &[]
    };
    let mut out = BytesMut::with_capacity(packet.payload.len());
    out.extend_from_slice(prefix);
    let stack = read_item_stack_779(&mut reader)?;
    reader.ensure_consumed()?;
    write_item_stack_target(&mut out, stack.as_ref(), map, ctx);
    packet.payload = out;
    Ok(())
}

fn project_container_content(
    packet: &mut TranslatedPacket,
    ctx: &TranslationContext,
) -> Result<(), TranslateError> {
    let map = mappings_for(ctx.client_protocol);
    let mut reader = WireCursor::new(&packet.payload);
    let container_id = if map.old_item_stack { reader.read_u8()? as i32 } else { reader.read_varint()? };
    let state_id = reader.read_varint()?;
    let slots = reader.read_varint()?;
    if !(0..=MAX_ENTRIES).contains(&slots) {
        return Err(TranslateError::FrameDecode(format!("container 槽位数非法: {slots}")));
    }
    let mut stacks = Vec::with_capacity(slots as usize);
    for _ in 0..slots {
        stacks.push(read_item_stack_779(&mut reader)?);
    }
    let carried = read_item_stack_779(&mut reader)?;
    reader.ensure_consumed()?;

    let mut out = BytesMut::with_capacity(packet.payload.len());
    if map.old_item_stack {
        write_u8(&mut out, container_id as u8);
    } else {
        write_varint(&mut out, container_id);
    }
    write_varint(&mut out, state_id);
    write_varint(&mut out, slots);
    for stack in &stacks {
        write_item_stack_target(&mut out, stack.as_ref(), map, ctx);
    }
    write_item_stack_target(&mut out, carried.as_ref(), map, ctx);
    packet.payload = out;
    Ok(())
}

fn project_container_slot(
    packet: &mut TranslatedPacket,
    ctx: &TranslationContext,
) -> Result<(), TranslateError> {
    let map = mappings_for(ctx.client_protocol);
    let mut reader = WireCursor::new(&packet.payload);
    let container_id = if map.old_item_stack { reader.read_u8()? as i32 } else { reader.read_varint()? };
    let state_id = reader.read_varint()?;
    let slot = reader.read_i16()?;
    let stack = read_item_stack_779(&mut reader)?;
    reader.ensure_consumed()?;

    let mut out = BytesMut::with_capacity(packet.payload.len());
    if map.old_item_stack {
        write_u8(&mut out, container_id as u8);
    } else {
        write_varint(&mut out, container_id);
    }
    write_varint(&mut out, state_id);
    out.extend_from_slice(&slot.to_be_bytes());
    write_item_stack_target(&mut out, stack.as_ref(), map, ctx);
    packet.payload = out;
    Ok(())
}

/// 779 `set_time`：i64 gameTime + VarInt clockUpdates + [VarInt id + VarLong totalTicks
/// + f32 partialTick + f32 rate] → 旧版 dayTime / tickDayTime 布局。
fn project_set_time(packet: &mut TranslatedPacket, ctx: &TranslationContext) -> Result<(), TranslateError> {
    let p = ctx.client_protocol;
    if p >= 775 {
        return Ok(()); // 775..=777 与 779 同形
    }
    let mut reader = WireCursor::new(&packet.payload);
    let game_time = reader.read_i64()?;
    let clock_count = reader.read_varint()?;
    if !(0..=64).contains(&clock_count) {
        return Err(TranslateError::FrameDecode(format!("clockUpdates 数量非法: {clock_count}")));
    }
    let mut total_ticks = game_time;
    for _ in 0..clock_count {
        let _clock_id = reader.read_varint()?;
        let ticks = reader.read_varlong()?;
        let _partial = reader.read_f32()?;
        let _rate = reader.read_f32()?;
        if clock_count == 1 || _clock_id == 0 {
            total_ticks = ticks;
        }
    }
    reader.ensure_consumed()?;
    let mut out = BytesMut::with_capacity(17);
    write_i64(&mut out, game_time);
    write_i64(&mut out, total_ticks);
    if p >= 768 {
        write_bool(&mut out, clock_count > 0);
    }
    packet.payload = out;
    Ok(())
}

/// 779 `set_default_spawn_position`：string dimension + packed i64 + yaw f32 + pitch f32。
/// 官方 jar 逐版核实：773..=777（1.21.9..26.3）即 `LevelData.RespawnData`
/// （GlobalPos(dim+pos) + yaw + pitch），与 779 同形透传；
/// 764..=772（1.20.5..1.21.8）为 packed i64 + angle f32。
fn project_default_spawn_position(
    packet: &mut TranslatedPacket,
    ctx: &TranslationContext,
) -> Result<(), TranslateError> {
    if ctx.client_protocol >= 773 {
        return Ok(());
    }
    let mut reader = WireCursor::new(&packet.payload);
    let _dimension = reader.read_string()?;
    let packed = reader.read_i64()?;
    let yaw = reader.read_f32()?;
    let _pitch = reader.read_f32()?;
    reader.ensure_consumed()?;
    let mut out = BytesMut::with_capacity(12);
    write_i64(&mut out, packed);
    out.extend_from_slice(&yaw.to_bits().to_be_bytes());
    packet.payload = out;
    Ok(())
}

/// 779 `respawn` → 764..=777（补回 779 移除的 `seed` 与 `isDebug`，按版本处理 gameType/维度类型）。
fn project_respawn(
    packet: &mut TranslatedPacket,
    ctx: &TranslationContext,
) -> Result<(), TranslateError> {
    let p = ctx.client_protocol;
    let map = mappings_for(p);
    let mut reader = WireCursor::new(&packet.payload);
    let dim_type = reader.read_varint()?;
    let dimension = reader.read_string()?;
    let game_type = reader.read_varint()?;
    let previous_game_type = reader.read_varint()?; // 0 = empty
    let is_flat = reader.read_bool()?;
    let has_last_death = reader.read_bool()?;
    let last_death = if has_last_death {
        Some((reader.read_string()?, reader.read_i64()?))
    } else {
        None
    };
    let portal_cooldown = reader.read_varint()?;
    let sea_level = reader.read_varint()?;
    let data_to_keep = reader.read_u8()?;
    reader.ensure_consumed()?;

    let mut out = BytesMut::with_capacity(packet.payload.len() + 10);
    if p <= 765 {
        let name = map
            .dimension_type_names
            .get(dim_type as usize)
            .cloned()
            .unwrap_or_else(|| "minecraft:overworld".to_string());
        write_string(&mut out, &format!("minecraft:{name}"));
    } else {
        write_varint(&mut out, dim_type);
    }
    write_string(&mut out, &dimension);
    write_i64(&mut out, 0); // 目标独有 seed
    if p <= 774 {
        write_u8(&mut out, game_type as u8);
        write_u8(&mut out, if previous_game_type == 0 { 0xff } else { previous_game_type as u8 });
    } else {
        write_varint(&mut out, game_type);
        write_varint(&mut out, previous_game_type);
    }
    write_bool(&mut out, false); // 目标独有 isDebug
    write_bool(&mut out, is_flat);
    write_bool(&mut out, last_death.is_some());
    if let Some((death_dim, death_pos)) = last_death {
        write_string(&mut out, &death_dim);
        write_i64(&mut out, death_pos);
    }
    write_varint(&mut out, portal_cooldown);
    if p >= 768 {
        write_varint(&mut out, sea_level);
    }
    write_u8(&mut out, data_to_keep);
    packet.payload = out;
    Ok(())
}

/// 779 匿名网络组件 `TAG_String(0x08 + u16 BE len + UTF-8)` → 764 JSON 字符串分量。
fn component_literal_to_json(reader: &mut WireCursor<'_>) -> Result<String, TranslateError> {
    let tag = reader.read_u8()?;
    if tag != 0x08 {
        return Err(TranslateError::FrameDecode(format!(
            "仅支持字面量 TAG_String 分量投影，实际 tag={tag:#04x}"
        )));
    }
    let len_hi = reader.read_u8()? as usize;
    let len_lo = reader.read_u8()? as usize;
    let bytes = reader.read_bytes((len_hi << 8) | len_lo)?;
    let text = std::str::from_utf8(bytes)
        .map_err(|e| TranslateError::FrameDecode(format!("组件文本非 UTF-8: {e}")))?;
    Ok(format!(
        "{{\"text\":{}}}",
        serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string())
    ))
}

/// 764 `system_chat` / `player_combat_kill` 走 JSON 字符串分量（765+ 与 779 NBT 同形）。
fn project_json_component_packet(
    packet: &mut TranslatedPacket,
    player_combat_kill: bool,
) -> Result<(), TranslateError> {
    let mut reader = WireCursor::new(&packet.payload);
    let mut prefix = BytesMut::new();
    if player_combat_kill {
        write_varint(&mut prefix, reader.read_varint()?); // playerId VarInt
    }
    let json = component_literal_to_json(&mut reader)?;
    let overlay = reader.read_bool()?;
    reader.ensure_consumed()?;
    let mut out = BytesMut::with_capacity(packet.payload.len());
    out.extend_from_slice(&prefix);
    write_string(&mut out, &json);
    write_bool(&mut out, overlay);
    packet.payload = out;
    Ok(())
}

/// 读取 779 `Vec3.LP_STREAM_CODEC` 低精度向量并解码为分量
/// （对照官方 `net.minecraft.network.LpVec3.read`，Mojang 映射 26.4.1）：
/// `first u8 == 0` 为零向量（1 字节）；否则 `second u8 + u32 BE` 拼成
/// `combined = rest<<16 | second<<8 | first`（48 位），`scale = first & 0x03`，
/// `first & 0x04 != 0` 时再读一个 VarInt 并 `scale |= varint << 2`；
/// 每个分量取 15 位量化 `unpack(v) = min(v & 0x7fff, 32766) * 2 / 32766 - 1`，
/// 再乘 `scale`。x/y/z 分别位于 bit 3/18/33。
fn read_lp_vec3(reader: &mut WireCursor<'_>) -> Result<(f64, f64, f64), TranslateError> {
    let first = reader.read_u8()?;
    if first == 0 {
        return Ok((0.0, 0.0, 0.0));
    }
    let second = reader.read_u8()?;
    let rest = reader.read_u32()?;
    let combined = ((rest as u64) << 16) | ((second as u64) << 8) | first as u64;
    let mut scale = (first & 0x03) as u64;
    if first & 0x04 != 0 {
        let extension = reader.read_varint()? as u32 as u64;
        scale |= extension << 2;
    }
    let unpack = |bits: u64| -> f64 {
        let quantized = (bits & 0x7fff) as f64;
        quantized.min(32_766.0) * 2.0 / 32_766.0 - 1.0
    };
    let x = unpack(combined >> 3) * scale as f64;
    let y = unpack(combined >> 18) * scale as f64;
    let z = unpack(combined >> 33) * scale as f64;
    Ok((x, y, z))
}

/// 旧协议（764..=772）速度分量 short 编码：先 clamp 到 ±3.9，再乘 8000
/// （对照 1.21.7 `ClientboundAddEntityPacket` 构造器中 `Mth.clamp(dx, -3.9, 3.9) * 8000`）。
fn velocity_short(value: f64) -> i16 {
    let clamped = value.clamp(-3.9, 3.9);
    (clamped * 8000.0) as i16
}

/// 779 `add_entity` → 764..=779：按稠密实体表改写 `type`。
///
/// 官方 jar 字段布局（`javap -c net.minecraft.network.protocol.game.ClientboundAddEntityPacket`）：
/// - 773..=779（1.21.9..26.4.1，逐版核实 773/777/778/779 同构）：
///   `id VarInt, uuid 16B, type VarInt, x/y/z 3×f64, movement LP Vec3, xRot/yRot/yHeadRot 3×u8, data VarInt`；
/// - 764..=772（1.20.5..1.21.8）：
///   `id VarInt, uuid 16B, type VarInt, x/y/z 3×f64, xRot/yRot/yHeadRot 3×u8, data VarInt, xa/ya/za 3×i16`。
///
/// 即：779 的 LP movement 在 773..=779 原样透传；764..=772 必须解码为
/// `xa/ya/za 3×i16（clamp ±3.9 后 ×8000）` 追加到 data 之后，否则旧客户端
/// 解码 `add_entity` 时 short 速度缺失导致 DecoderException（1.21.7 实测崩溃根因）。
/// 778（26.4）与 779 为同补丁线布局且实体注册表一致，直接原样透传
/// （legacy mappings 仅覆盖 764..=777）。
fn project_add_entity(
    packet: &mut TranslatedPacket,
    ctx: &TranslationContext,
) -> Result<(), TranslateError> {
    let mut reader = WireCursor::new(&packet.payload);
    let entity_id = reader.read_varint()?;
    let uuid = reader.read_bytes(16)?;
    let type_id = reader.read_varint()?;

    if ctx.client_protocol >= 778 {
        return Ok(()); // 原生同构协议：不改动 payload
    }

    let map = mappings_for(ctx.client_protocol);
    let mapped = map.entity(type_id);

    let mut out = BytesMut::with_capacity(packet.payload.len() + 6);
    write_varint(&mut out, entity_id);
    out.extend_from_slice(uuid);
    write_varint(&mut out, mapped);

    if ctx.client_protocol >= 773 {
        let remaining = reader.full_slice().len() - reader.position();
        let rest = reader.read_bytes(remaining)?;
        out.extend_from_slice(rest);
    } else {
        out.extend_from_slice(reader.read_bytes(24)?); // x/y/z f64 原样透传
        let (vx, vy, vz) = read_lp_vec3(&mut reader)?;
        let remaining = reader.full_slice().len() - reader.position();
        let rest = reader.read_bytes(remaining)?; // xRot/yRot/yHeadRot + data
        out.extend_from_slice(rest);
        for value in [vx, vy, vz] {
            out.extend_from_slice(&velocity_short(value).to_be_bytes());
        }
    }
    packet.payload = out;
    Ok(())
}

/// 779 `ClientboundTeleportEntityPacket` → 764..=767 的 PositionRotation 布局。
/// 779（及 768..=777 同形）：entityId VarInt、x/y/z 3×f64、dx/dy/dz 3×f64、
/// yRot f32、xRot f32、Relative u32 BE、onGround bool。
/// 旧协议 764..=767：entityId VarInt、x/y/z 3×f64、yRot i8、xRot i8、onGround bool。
fn project_teleport_entity(packet: &mut TranslatedPacket) -> Result<(), TranslateError> {
    let mut reader = WireCursor::new(&packet.payload);
    let entity_id = reader.read_varint()?;
    let xyz = reader.read_bytes(24)?; // x/y/z f64 原样保留
    reader.read_bytes(24)?; // dx/dy/dz f64 丢弃
    let yaw = reader.read_f32()?;
    let pitch = reader.read_f32()?;
    reader.read_u32()?; // Relative 位集丢弃（宿主始终发 0）
    let on_ground = reader.read_bool()?;
    reader.ensure_consumed()?;

    let mut out = BytesMut::with_capacity(32);
    write_varint(&mut out, entity_id);
    out.extend_from_slice(xyz);
    // Mth.packDegrees，与 qexed_play_world::codec::pack_degrees 一致：
    // `(deg * 256.0 / 360.0) as i32 as u8`（向零截断后取低 8 位）。
    // 旧协议字节顺序为 yRot（yaw）在前、xRot（pitch）在后。
    out.extend_from_slice(&[
        (yaw * 256.0 / 360.0) as i32 as u8,
        (pitch * 256.0 / 360.0) as i32 as u8,
        u8::from(on_ground),
    ]);
    packet.payload = out;
    Ok(())
}

/// 779 `player_position` → 764..=767 旧布局
/// （官方 jar 逐版核实 764..=767 同构：1.20.2..1.21.1）：
/// - 779（768..=779 同构）：`teleportId VarInt + x/y/z 3×f64 + dx/dy/dz 3×f64
///   + yRot/xRot 2×f32 + relatives i32 BE（Relative.SET_STREAM_CODEC = INT）`；
/// - 764..=767：`x/y/z 3×f64 + yRot/xRot 2×f32 + relatives u8 + teleportId VarInt`（id 在末尾，
///   无 dx/dy/dz，relatives 为 1 字节）。
///
/// 768..=777 与 779 同形原样透传。
fn project_player_position(packet: &mut TranslatedPacket) -> Result<(), TranslateError> {
    let mut reader = WireCursor::new(&packet.payload);
    let id = reader.read_varint()?;
    let xyz = reader.read_bytes(24)?; // x/y/z 原样保留
    reader.read_bytes(24)?; // dx/dy/dz 丢弃
    let yaw = reader.read_f32()?;
    let pitch = reader.read_f32()?;
    let relatives = reader.read_u32()?; // 779 i32 BE → 旧版 u8（宿主恒发 0）
    reader.ensure_consumed()?;

    let mut out = BytesMut::with_capacity(38);
    out.extend_from_slice(xyz);
    out.extend_from_slice(&yaw.to_bits().to_be_bytes());
    out.extend_from_slice(&pitch.to_bits().to_be_bytes());
    let relative_byte = [relatives as u8];
    out.extend_from_slice(&relative_byte);
    write_varint(&mut out, id);
    packet.payload = out;
    Ok(())
}

/// 统一 Play Clientbound 投影入口；返回是否由本模块接管。
pub(crate) fn project_play_clientbound(
    packet: &mut TranslatedPacket,
    ctx: &TranslationContext,
) -> Result<bool, TranslateError> {
    match packet.name.as_str() {
        "minecraft:level_chunk_with_light" => {
            project_level_chunk_with_light(packet, ctx)?;
            Ok(true)
        }
        "minecraft:block_update" => {
            project_block_update(packet, ctx)?;
            Ok(true)
        }
        "minecraft:container_set_content" => {
            project_container_content(packet, ctx)?;
            Ok(true)
        }
        "minecraft:container_set_slot" => {
            project_container_slot(packet, ctx)?;
            Ok(true)
        }
        "minecraft:set_cursor_item" => {
            project_item_stack_payload(packet, ctx, 0)?;
            Ok(true)
        }
        "minecraft:set_time" => {
            project_set_time(packet, ctx)?;
            Ok(true)
        }
        "minecraft:set_default_spawn_position" => {
            project_default_spawn_position(packet, ctx)?;
            Ok(true)
        }
        "minecraft:respawn" => {
            project_respawn(packet, ctx)?;
            Ok(true)
        }
        "minecraft:add_entity" => {
            project_add_entity(packet, ctx)?;
            Ok(true)
        }
        "minecraft:teleport_entity" => {
            if ctx.client_protocol <= 767 {
                project_teleport_entity(packet)?;
            }
            Ok(true)
        }
        "minecraft:player_position" => {
            if ctx.client_protocol <= 767 {
                project_player_position(packet)?;
            }
            Ok(true)
        }
        "minecraft:system_chat" if ctx.client_protocol == 764 => {
            project_json_component_packet(packet, false)?;
            Ok(true)
        }
        "minecraft:player_combat_kill" if ctx.client_protocol == 764 => {
            project_json_component_packet(packet, true)?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::steps::legacy_mappings::assert_source_table_sizes;

    #[test]
    fn dense_tables_and_palette_boundaries_are_consistent() {
        assert_source_table_sizes();
        assert_eq!(mappings_for(777).blockstate(0), 0); // air
        assert_eq!(mappings_for(777).blockstate(1), 1); // stone
        assert_eq!(mappings_for(777).biome(42), 41); // 779 plains(42) → 777 plains(41)
        assert_eq!(mappings_for(764).biome(42), 39); // → 764 plains(39)
        assert_eq!(mappings_for(777).plains_biome_id, 41);
        assert_eq!(mappings_for(777).block_global_bits, 16);
        assert_eq!(mappings_for(776).block_global_bits, 15);
        assert_eq!(mappings_for(768).biome_global_bits, 6);
        assert_eq!(mappings_for(769).biome_global_bits, 7);
        assert!(mappings_for(775).fluid_count);
        assert!(!mappings_for(774).fluid_count);
        assert!(mappings_for(769).long_array_prefix);
        assert!(!mappings_for(770).long_array_prefix);
        assert_eq!(block_palette_bits(1, 777), (0, false));
        assert_eq!(block_palette_bits(16, 777), (4, false));
        assert_eq!(block_palette_bits(257, 776), (15, true));
        assert_eq!(block_palette_bits(257, 777), (16, true));
        assert_eq!(biome_palette_bits(8, 777), (3, false));
        assert_eq!(biome_palette_bits(9, 768), (6, true));
        assert_eq!(biome_palette_bits(9, 777), (7, true));
    }

    #[test]
    fn paletted_container_roundtrips_single_linear_and_global() {
        for long_prefix in [false, true] {
            for (bits, global, entries, palette) in [
                (0_u8, false, vec![7_u32; 64], vec![7_u32]),
                (
                    4,
                    false,
                    (0..64).map(|i| [1_u32, 5, 7][i % 3]).collect(),
                    vec![1, 5, 7],
                ),
                (7, true, (0..64).map(|i| (i % 68) as u32).collect(), vec![]),
            ] {
                let mut out = BytesMut::new();
                write_paletted_container(&mut out, &entries, bits, global, &palette, long_prefix);
                let mut reader = WireCursor::new(&out);
                let mut decoded = Vec::new();
                let kind = if bits == 16 {
                    ContainerKind::Blocks
                } else {
                    ContainerKind::Biomes
                };
                read_paletted_container(&mut reader, kind, entries.len(), long_prefix, &mut decoded).unwrap();
                reader.ensure_consumed().unwrap();
                assert_eq!(decoded, entries);
            }
        }
    }

    #[test]
    fn skip_nbt_covers_all_vanilla_tags_and_rejects_unknown() {
        let mut bytes = Vec::new();
        bytes.push(0x0a); // TAG_Compound 根
        let field = |tag: u8, payload: &[u8], bytes: &mut Vec<u8>| {
            bytes.push(tag);
            bytes.extend_from_slice(&[0x00, 0x00]); // 空字段名 u16 BE
            bytes.extend_from_slice(payload);
        };
        field(0x01, &[0x7f], &mut bytes); // Byte
        field(0x02, &[0x00, 0x02], &mut bytes); // Short
        field(0x03, &[0, 0, 0, 3], &mut bytes); // Int
        field(0x04, &[0; 8], &mut bytes); // Long
        field(0x05, &[0x3f, 0x80, 0, 0], &mut bytes); // Float
        field(0x06, &[0x3f, 0xf0, 0, 0, 0, 0, 0, 0], &mut bytes); // Double
        field(0x07, &[0, 0, 0, 3, 1, 2, 3], &mut bytes); // ByteArray
        field(0x08, &[0x00, 0x02, b'h', b'i'], &mut bytes); // String
        field(0x09, &[0x03, 0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0, 2], &mut bytes); // List<Int>
        field(
            0x0a,
            &[0x08, 0x00, 0x01, b'k', 0x00, 0x01, b'v', 0x00],
            &mut bytes,
        ); // Compound
        field(0x0b, &[0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0, 2], &mut bytes); // IntArray
        field(0x0c, &[0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 9], &mut bytes); // LongArray
        bytes.push(0x00); // TAG_End

        let mut reader = WireCursor::new(&bytes);
        skip_nbt(&mut reader, 0).unwrap();
        reader.ensure_consumed().unwrap();

        let mut end = WireCursor::new(&[0x00]);
        skip_nbt(&mut end, 0).unwrap();
        end.ensure_consumed().unwrap();

        let mut unknown = WireCursor::new(&[0x0d]);
        assert!(skip_nbt(&mut unknown, 0).is_err());
        let mut truncated = WireCursor::new(&[0x0a, 0x03, 0x00, 0x00]);
        assert!(skip_nbt(&mut truncated, 0).is_err());
    }

    #[test]
    fn entity_dense_mapping_bridges_779_ids_to_targets() {
        assert_eq!(mappings_for(777).entity(145), 143); // villager
        assert_eq!(mappings_for(777).entity(68), 67); // horse
        assert_eq!(mappings_for(777).entity(103), 101); // pig
        assert_eq!(mappings_for(777).entity(147), 145); // wandering_trader
        assert_eq!(mappings_for(777).entity(156), 154); // zombie
        assert_eq!(mappings_for(777).entity(57), 154); // 778→777 diff: frostbite → zombie
        assert_eq!(mappings_for(777).entity(70), 123); // 778→777 diff: ice_ball → snowball
        assert_eq!(mappings_for(776).entity(145), 140);
        assert_eq!(mappings_for(775).entity(145), 139);
        assert_eq!(mappings_for(764).entity(145), 108);
        assert_eq!(mappings_for(764).entity(156), 118);
        assert_eq!(mappings_for(764).entity(57), 118);
        assert_eq!(mappings_for(764).entity(70), 92);
        for protocol in 764..=779 {
            assert!(
                qexed_packet_id_table::protocol_id_of_packet(
                    protocol as u32,
                    qexed_packet_id_table::Stage::Play,
                    qexed_packet_id_table::Direction::Clientbound,
                    "minecraft:add_entity"
                )
                .is_some(),
                "协议 {protocol} 必须存在 add_entity 包 ID，否则帧会被丢弃"
            );
        }
    }

    /// 构造 779 `add_entity` 载荷：entityId VarInt + uuid 16B + type VarInt(=145 villager)
    /// + x/y/z f64 + movement LP 向量 + xRot/yRot/yHeadRot + data VarInt。
    fn add_entity_779(movement: &[u8]) -> Vec<u8> {
        let mut buf = BytesMut::new();
        write_varint(&mut buf, 42);
        buf.extend_from_slice(&[
            0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd,
            0xee, 0xff,
        ]);
        write_varint(&mut buf, 145);
        for value in [1.5_f64, 64.0, 2.5] {
            buf.extend_from_slice(&value.to_be_bytes());
        }
        buf.extend_from_slice(movement);
        buf.extend_from_slice(&[0x00, 0x80, 0x80]); // xRot, yRot, yHeadRot
        write_varint(&mut buf, 0); // data
        buf.to_vec()
    }

    /// 测试侧镜像官方 `net.minecraft.network.LpVec3.write`（Mojang 映射 26.4.1）
    /// 编码低精度向量，用于构造真实 779 movement 字节并与投影后速度 short 交叉验证。
    fn lp_vec3_bytes(x: f64, y: f64, z: f64) -> Vec<u8> {
        let abs_max = x.abs().max(y.abs()).max(z.abs());
        if abs_max < 3.051_944_088_384_301e-5 {
            return vec![0x00];
        }
        let scale = abs_max.ceil() as u64;
        let continuation = (scale & 3) != scale;
        let flags = if continuation { scale & 3 | 4 } else { scale };
        let pack = |d: f64| ((d / scale as f64 * 0.5 + 0.5) * 32_766.0).round() as u64;
        let combined = flags | pack(x) << 3 | pack(y) << 18 | pack(z) << 33;
        let mut out = BytesMut::new();
        out.extend_from_slice(&[(combined & 0xff) as u8, (combined >> 8 & 0xff) as u8]);
        out.extend_from_slice(&((combined >> 16) as u32).to_be_bytes());
        if continuation {
            write_varint(&mut out, (scale >> 2) as i32);
        }
        out.to_vec()
    }

    fn project_packet_for(
        protocol: i32,
        name: &str,
        payload: &[u8],
    ) -> Result<BytesMut, TranslateError> {
        let ctx = TranslationContext::new(protocol);
        let mut packet = TranslatedPacket::new(
            name,
            qexed_packet_id_table::Stage::Play,
            qexed_packet_id_table::Direction::Clientbound,
            BytesMut::from(payload),
        );
        assert!(project_play_clientbound(&mut packet, &ctx)?);
        Ok(packet.payload)
    }

    fn project_for(protocol: i32, payload: &[u8]) -> Result<BytesMut, TranslateError> {
        project_packet_for(protocol, "minecraft:add_entity", payload)
    }

    #[test]
    fn add_entity_maps_type_and_rewrites_velocity_for_764_to_772() {
        let input = add_entity_779(&[0x00]);
        assert_eq!(input.len(), 48);
        let head = &input[..17]; // entityId + uuid；779 type(145 = 0x91 0x01) 位于 17..19
        let xyz = &input[19..43];
        let rotations_data = &[0x00_u8, 0x80, 0x80, 0x00];
        let zero_velocity = &[0x00_u8, 0x00, 0x00, 0x00, 0x00, 0x00];

        // 773..=779 同构（对照官方 jar 逐版核实）：仅替换 type VarInt。
        let mut expected_777 = head.to_vec();
        expected_777.extend_from_slice(&[0x8f, 0x01]); // villager 777=143
        expected_777.extend_from_slice(xyz);
        expected_777.extend_from_slice(&[0x00]); // movement 零向量
        expected_777.extend_from_slice(rotations_data);
        assert_eq!(project_for(777, &input).unwrap().as_ref(), expected_777.as_slice());
        assert_eq!(project_for(777, &input).unwrap().len(), input.len());

        let mut expected_773 = head.to_vec();
        expected_773.extend_from_slice(&[0x88, 0x01]); // villager 773=136
        expected_773.extend_from_slice(&input[19..]);
        assert_eq!(project_for(773, &input).unwrap().as_ref(), expected_773.as_slice());

        // 764..=772（对照 1.21.7 官方 jar）：xRot/yRot/yHeadRot + data 之后
        // 追加 xa/ya/za 3×i16（零向量 → 3×0）。
        let mut expected_772 = head.to_vec();
        expected_772.extend_from_slice(&[0x86, 0x01]); // villager 772=134
        expected_772.extend_from_slice(xyz);
        expected_772.extend_from_slice(rotations_data);
        expected_772.extend_from_slice(zero_velocity);
        assert_eq!(project_for(772, &input).unwrap().as_ref(), expected_772.as_slice());
        assert_eq!(expected_772.len(), input.len() + 5); // type 2B + 6B 速度 − LP 1B

        let mut expected_764 = head.to_vec();
        expected_764.push(0x6c); // villager 764=108
        expected_764.extend_from_slice(xyz);
        expected_764.extend_from_slice(rotations_data);
        expected_764.extend_from_slice(zero_velocity);
        let out_764 = project_for(764, &input).unwrap();
        assert_eq!(out_764.as_ref(), expected_764.as_slice());
        assert_eq!(out_764.len(), input.len() + 4);
        assert_eq!(&out_764[out_764.len() - 10..out_764.len() - 6], rotations_data);
        assert_eq!(&out_764[out_764.len() - 6..], zero_velocity.as_slice());
    }

    #[test]
    fn add_entity_decodes_lp_movement_into_velocity_shorts_for_772() {
        // 真实 LP 编码（镜像官方 LpVec3.write）→ 772 short 速度（×8000）。
        // LP 15 位量化存在 ±scale/32766 舍入误差，期望值按官方 unpack 公式复算。
        let unpack = |bits: u64| -> f64 {
            let quantized = (bits & 0x7fff) as f64;
            quantized.min(32_766.0) * 2.0 / 32_766.0 - 1.0
        };
        for (vx, vy, vz) in [
            (0.5_f64, 0.0, 0.0),
            (-1.0, 2.0, -3.5),
            (0.125, 0.031_25, -0.0),
            (-3.9, 3.9, 0.5), // clamp 边界
        ] {
            let movement = lp_vec3_bytes(vx, vy, vz);
            let input = add_entity_779(&movement);
            let out = project_for(772, &input).unwrap();
            // 复算 LP 解码值（与官方 LpVec3.read 同式）。
            let combined = ((u32::from_be_bytes(movement[2..6].try_into().unwrap()) as u64) << 16)
                | ((movement[1] as u64) << 8)
                | movement[0] as u64;
            let scale = if movement[0] & 0x04 != 0 {
                let mut s = (movement[0] & 3) as u64;
                s |= (movement[6] as u64) << 2;
                s
            } else {
                (movement[0] & 3) as u64
            };
            let decoded = [
                unpack(combined >> 3) * scale as f64,
                unpack(combined >> 18) * scale as f64,
                unpack(combined >> 33) * scale as f64,
            ];
            // 输出尾部 6 字节 = xa/ya/za 3×i16 BE。
            let tail = &out[out.len() - 6..];
            let expected: Vec<u8> = decoded
                .iter()
                .flat_map(|v| {
                    let s = ((*v).clamp(-3.9, 3.9) * 8000.0) as i16;
                    s.to_be_bytes()
                })
                .collect();
            assert_eq!(tail, expected.as_slice(), "movement=({vx},{vy},{vz})");
            // 量化误差不超过 1 LSB（×8000 后）。
            for (decoded_v, exact_v) in decoded.iter().zip([vx, vy, vz]) {
                assert!(
                    (decoded_v - exact_v).abs() <= scale as f64 * 2.0 / 32_766.0,
                    "decoded={decoded_v} exact={exact_v} scale={scale}"
                );
            }
            // 旧格式整体长度 = 779 长度 − LP 字节 + 6。
            assert_eq!(out.len(), input.len() - movement.len() + 6);
        }
        // 零向量 1 字节，速度全 0。
        let zero = add_entity_779(&[0x00]);
        let out = project_for(772, &zero).unwrap();
        assert_eq!(&out[out.len() - 6..], &[0u8; 6]);
        // 773 透传时不追加速度 short：输出长度与输入一致（含原 LP 字节）。
        let movement = lp_vec3_bytes(0.5, 0.0, 0.0);
        let input_773 = add_entity_779(&movement);
        let out_773 = project_for(773, &input_773).unwrap();
        assert_eq!(out_773.len(), input_773.len());
        assert!(out_773.windows(movement.len()).any(|w| w == movement.as_slice()));
    }

    #[test]
    fn add_entity_keeps_nonzero_lp_vec3_variants_for_773_plus() {
        for movement in [
            &[0x02_u8, 0x00, 0x00, 0x00, 0x00, 0x00][..], // first & 0x04 == 0
            &[0x04_u8, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03][..], // 带 VarInt 扩展
        ] {
            let input = add_entity_779(movement);
            // 773..=779：movement 原样透传。
            let mut expected_777 = input[..17].to_vec();
            expected_777.extend_from_slice(&[0x8f, 0x01]);
            expected_777.extend_from_slice(&input[19..]);
            assert_eq!(project_for(777, &input).unwrap().as_ref(), expected_777.as_slice());

            // 764：跳过 movement 并按解码值追加速度 short
            // （0x02 → scale=2，各分量 unpack(0)=-1 → -2.0；0x04+VarInt3 → scale=12 → -12.0）。
            let mut expected_764 = input[..17].to_vec();
            expected_764.push(0x6c); // 764 villager
            expected_764.extend_from_slice(&input[19..43]); // x/y/z
            expected_764.extend_from_slice(&input[43 + movement.len()..]); // xRot/yRot/yHeadRot/data
            let scale = if movement[0] & 0x04 != 0 {
                ((movement[0] & 3) as i32 | ((movement[6] as i32) << 2)) as f64
            } else {
                (movement[0] & 3) as f64
            };
            let velocity = -scale;
            for value in [velocity; 3] {
                expected_764
                    .extend_from_slice(&((value.clamp(-3.9, 3.9) * 8000.0) as i16).to_be_bytes());
            }
            assert_eq!(project_for(764, &input).unwrap().as_ref(), expected_764.as_slice());
        }
    }

    #[test]
    fn player_position_projects_old_layout_for_764_to_767() {
        // 779 载荷（与 qexed_play_world::codec::player_position_payload 同形）：
        // teleportId VarInt + x/y/z/dx/dy/dz 6×f64 + yaw/pitch 2×f32 + relatives i32 BE。
        let mut input = BytesMut::new();
        write_varint(&mut input, 1); // teleportId
        for value in [8.5_f64, 64.0, 8.5, 0.0, 0.5, -0.5] {
            input.extend_from_slice(&value.to_be_bytes());
        }
        input.extend_from_slice(&90.0_f32.to_be_bytes());
        input.extend_from_slice(&(-10.0_f32).to_be_bytes());
        input.extend_from_slice(&0_u32.to_be_bytes());

        for protocol in [764_i32, 765, 766, 767] {
            let out = project_packet_for(protocol, "minecraft:player_position", &input).unwrap();
            let mut expected = BytesMut::new();
            for value in [8.5_f64, 64.0, 8.5] {
                expected.extend_from_slice(&value.to_be_bytes());
            }
            expected.extend_from_slice(&90.0_f32.to_be_bytes());
            expected.extend_from_slice(&(-10.0_f32).to_be_bytes());
            expected.extend_from_slice(&[0x00]); // relatives u8 = 0
            write_varint(&mut expected, 1); // teleportId 在末尾
            assert_eq!(out.as_ref(), expected.as_ref(), "protocol {protocol}");
        }
        // 768..=779 同形透传。
        for protocol in [768_i32, 772, 777, 779] {
            let out = project_packet_for(protocol, "minecraft:player_position", &input).unwrap();
            assert_eq!(out.as_ref(), input.as_ref(), "protocol {protocol}");
        }
    }

    #[test]
    fn add_entity_truncated_payload_is_frame_decode_error() {
        let input = add_entity_779(&[0x02, 0x00, 0x00, 0x00, 0x00, 0x00]);
        for end in [0, 10, 18, 30, 43, 44, 45, 46, 47] {
            assert!(matches!(
                project_for(764, &input[..end]),
                Err(TranslateError::FrameDecode(_))
            ), "764 truncated at {end}");
        }
        // 完整载荷解码成功。
        assert!(project_for(764, &input).is_ok());
        assert!(matches!(
            project_for(777, &input[..18]),
            Err(TranslateError::FrameDecode(_))
        ));
        // 带扩展 VarInt 的 movement 后续字节被截断（无扩展 VarInt）必须报错。
        let ext = add_entity_779(&[0x04, 0x00, 0x00, 0x00, 0x00, 0x00]);
        assert!(matches!(
            project_for(764, &ext[..17 + 2 + 24 + 6]),
            Err(TranslateError::FrameDecode(_))
        ));
    }

    #[test]
    fn add_entity_layout_verified_for_every_supported_protocol_764_to_779() {
        // 官方 jar 逐版核实的两种布局（javap -c ClientboundAddEntityPacket）：
        // - 764..=772：id VI + uuid + type VI + xyz 3×f64 + xRot/yRot/yHeadRot 3×u8
        //   + data VI + xa/ya/za 3×i16（速度，clamp ±3.9 × 8000）；
        // - 773..=779：id VI + uuid + type VI + xyz 3×f64 + movement LP Vec3
        //   + xRot/yRot/yHeadRot 3×u8 + data VI。
        // 每个 (源实体, movement) 组合投影到全部 16 个协议后，按目标布局逐字节校验可完整解码。
        let movement = lp_vec3_bytes(-1.25, 0.75, 2.0);
        for source_type in [0_u32, 145, 50 /* xp orb */, 163 /* 越界 → armor_stand 兜底 */] {
            let mut buf = BytesMut::new();
            write_varint(&mut buf, 7);
            buf.extend_from_slice(&[0xAB; 16]);
            write_varint(&mut buf, source_type as i32);
            for value in [-3.5_f64, 64.0, 100.25] {
                buf.extend_from_slice(&value.to_be_bytes());
            }
            buf.extend_from_slice(&movement);
            buf.extend_from_slice(&[0x40, 0xC0, 0x20]); // xRot/yRot/yHeadRot
            write_varint(&mut buf, 3); // data
            let input = buf.to_vec();

            for protocol in 764..=779 {
                assert!(
                    qexed_packet_id_table::protocol_id_of_packet(
                        protocol as u32,
                        qexed_packet_id_table::Stage::Play,
                        qexed_packet_id_table::Direction::Clientbound,
                        "minecraft:add_entity",
                    )
                    .is_some(),
                    "协议 {protocol} 必须存在 add_entity 包 ID"
                );
                let out = project_for(protocol, &input).unwrap();

                // 按目标协议布局重新解析，要求无剩余、无缺失。
                let mut reader = WireCursor::new(&out);
                assert_eq!(reader.read_varint().unwrap(), 7, "protocol {protocol}");
                assert_eq!(reader.read_bytes(16).unwrap(), &[0xAB; 16]);
                let mapped_type = reader.read_varint().unwrap();
                assert!(mapped_type >= 0);
                reader.read_bytes(24).unwrap(); // xyz
                if protocol >= 773 {
                    reader.read_bytes(6).unwrap(); // LP movement（非零向量 6 字节起）
                    reader.read_bytes(3).unwrap(); // rotations
                    reader.read_varint().unwrap(); // data
                } else {
                    reader.read_bytes(3).unwrap(); // rotations
                    reader.read_varint().unwrap(); // data
                    let (xa, ya, za) = (
                        reader.read_i16().unwrap(),
                        reader.read_i16().unwrap(),
                        reader.read_i16().unwrap(),
                    );
                    for (short, exact) in
                        [(xa, -1.25_f64), (ya, 0.75), (za, 2.0)]
                    {
                        let decoded = f64::from(short) / 8000.0;
                        assert!(
                            (decoded - exact).abs() <= scale_tolerance(),
                            "protocol {protocol}: short={short} exact={exact}"
                        );
                    }
                }
                reader.ensure_consumed().unwrap();
            }
        }
    }

    /// LP 量化 1 LSB（×8000）允许的最大速度换算误差（movement 最大分量 2.0 → scale=2）。
    fn scale_tolerance() -> f64 {
        2.0 * 2.0 / 32_766.0 * 8000.0 + 1.0
    }

    #[test]
    fn entity_fallback_uses_target_armor_stand_id() {
        // 目标协议 entities 表中的 armor_stand ID（来自 mappings_generated.rs REGISTRY_TABLES）：
        // 764/765=2，766/767=3，768..=778=5；用于 778→目标协议无法桥接的实体与越界 ID 兜底。
        assert_eq!(mappings_for(764).entity_fallback, 2);
        assert_eq!(mappings_for(765).entity_fallback, 2);
        assert_eq!(mappings_for(766).entity_fallback, 3);
        assert_eq!(mappings_for(767).entity_fallback, 3);
        assert_eq!(mappings_for(777).entity_fallback, 5);
        // 越界 ID 返回 armor_stand，而非 acacia_boat(0)。
        assert_eq!(mappings_for(764).entity(163), 2);
        assert_eq!(mappings_for(766).entity(9999), 3);
        assert_eq!(mappings_for(777).entity(9999), 5);
        // 构建期兜底：778 的 poplar_boat(108)/poplar_chest_boat(109) 在旧协议无对应项。
        assert_eq!(mappings_for(764).entity(108), 2);
        assert_eq!(mappings_for(764).entity(109), 2);
        assert_eq!(mappings_for(766).entity(108), 3);
        assert_eq!(mappings_for(776).entity(108), 5);
        // 777 已收录 poplar_boat(106)，不发生兜底。
        assert_eq!(mappings_for(777).entity(108), 106);
        // 表内可映射项不受兜底影响。
        assert_eq!(mappings_for(777).entity(0), 0); // acacia_boat
        assert_eq!(mappings_for(777).entity(5), 5); // armor_stand
        assert_eq!(mappings_for(777).entity(145), 143); // villager
    }

    /// 构造 779 `teleport_entity` 载荷（与 qexed_play_world::codec::teleport_entity_payload 同形）：
    /// entityId VarInt + x/y/z 3×f64 + dx/dy/dz 3×f64 + yRot f32 + xRot f32 + Relative u32 BE + onGround bool。
    fn teleport_entity_779(yaw: f32, pitch: f32, on_ground: bool) -> Vec<u8> {
        let mut buf = BytesMut::new();
        write_varint(&mut buf, 42);
        for value in [1.5_f64, 64.0, 2.5, 0.0, 0.0, 0.0] {
            buf.extend_from_slice(&value.to_bits().to_be_bytes());
        }
        buf.extend_from_slice(&yaw.to_bits().to_be_bytes());
        buf.extend_from_slice(&pitch.to_bits().to_be_bytes());
        buf.extend_from_slice(&0_u32.to_be_bytes());
        buf.extend_from_slice(&[u8::from(on_ground)]);
        buf.to_vec()
    }

    #[test]
    fn teleport_entity_projects_old_layout_for_764_to_767_and_passthrough_for_768_plus() {
        let input = teleport_entity_779(90.0, 10.0, true);
        assert_eq!(input.len(), 62);
        for protocol in 764..=779 {
            assert!(
                qexed_packet_id_table::protocol_id_of_packet(
                    protocol as u32,
                    qexed_packet_id_table::Stage::Play,
                    qexed_packet_id_table::Direction::Clientbound,
                    "minecraft:teleport_entity"
                )
                .is_some(),
                "协议 {protocol} 必须存在 teleport_entity 包 ID"
            );
        }

        let expected_old: &[u8] = &[
            0x2a, // entityId = 42
            0x3f, 0xf8, 0, 0, 0, 0, 0, 0, // x = 1.5
            0x40, 0x50, 0, 0, 0, 0, 0, 0, // y = 64.0
            0x40, 0x04, 0, 0, 0, 0, 0, 0, // z = 2.5
            0x40, // yRot = (90*256/360) as i32 as u8 = 64
            0x07, // xRot = (10*256/360) as i32 as u8 = 7
            0x01, // onGround
        ];
        assert_eq!(expected_old.len(), 28);
        for protocol in 764..=767 {
            let out = project_packet_for(protocol, "minecraft:teleport_entity", &input).unwrap();
            assert_eq!(out.as_ref(), expected_old, "protocol {protocol}");
        }

        // 768..=777 与 779 同形，原样透传。
        for protocol in 768..=777 {
            let out = project_packet_for(protocol, "minecraft:teleport_entity", &input).unwrap();
            assert_eq!(out.as_ref(), input.as_slice(), "protocol {protocol} passthrough");
        }
    }

    #[test]
    fn teleport_entity_packs_signed_and_boundary_degrees() {
        for (yaw, pitch, on_ground, y_rot, x_rot) in [
            (-90.0_f32, 180.0_f32, false, 0xc0_u8, 0x80_u8),
            (360.0_f32, 0.0_f32, true, 0x00_u8, 0x00_u8),
            (-180.0_f32, -90.0_f32, true, 0x80_u8, 0xc0_u8),
        ] {
            let input = teleport_entity_779(yaw, pitch, on_ground);
            let mut expected = input[..25].to_vec(); // entityId + x/y/z 原样
            expected.extend_from_slice(&[y_rot, x_rot, u8::from(on_ground)]);
            let out = project_packet_for(764, "minecraft:teleport_entity", &input).unwrap();
            assert_eq!(out.as_ref(), expected.as_slice(), "yaw={yaw}, pitch={pitch}");
            assert_eq!(out.len(), 28);
        }
    }

    #[test]
    fn teleport_entity_truncated_or_invalid_payload_is_frame_decode_error() {
        let input = teleport_entity_779(90.0, 10.0, true);
        for end in 0..input.len() {
            assert!(matches!(
                project_packet_for(764, "minecraft:teleport_entity", &input[..end]),
                Err(TranslateError::FrameDecode(_))
            ), "764 truncated at {end}");
        }
        let mut bad_bool = input.clone();
        *bad_bool.last_mut().unwrap() = 0x02;
        assert!(matches!(
            project_packet_for(764, "minecraft:teleport_entity", &bad_bool),
            Err(TranslateError::FrameDecode(_))
        ));
        let mut trailing = input;
        trailing.push(0x00);
        assert!(matches!(
            project_packet_for(764, "minecraft:teleport_entity", &trailing),
            Err(TranslateError::FrameDecode(_))
        ));
    }
}
