//! Chunk NBT serialization (26.4.1 DataVersion 5141 layout) and reference decoding.

use std::collections::HashMap;
use std::sync::Arc;

use qexed_nbt::{ListHeader, Tag, tag_id};

use crate::chunk::{Chunk, SECTION_SIZE};
use crate::data::VanillaData;
use crate::data::qexed_bridge;
use crate::error::{WorldError, WorldResult};

#[path = "light.rs"]
pub mod light;

pub use light::{ChunkLight, compute_chunk_light, compute_neighborhood_light};

pub const DATA_VERSION: i32 = 5141;

/// Converts a generated chunk to the vanilla 26.4.1 chunk NBT compound.
///
/// Light arrays are opt-in to keep the terrain-only canonical NBT hash and
/// throughput unchanged: use [`chunk_to_nbt_with_light`] with
/// [`compute_neighborhood_light`] or [`generate_chunks_with_light`] for
/// byte-exact vanilla `BlockLight` / `SkyLight` and `isLightOn = true`.
pub fn chunk_to_nbt(data: &VanillaData, chunk: &Chunk) -> Tag {
    chunk_to_nbt_impl(data, chunk, None)
}

/// Converts a generated chunk to the vanilla 26.4.1 chunk NBT compound using
/// externally computed `BlockLight` / `SkyLight` (2048 bytes per section).
pub fn chunk_to_nbt_with_light(data: &VanillaData, chunk: &Chunk, light: &ChunkLight) -> Tag {
    chunk_to_nbt_impl(data, chunk, Some(light))
}

fn chunk_to_nbt_impl(data: &VanillaData, chunk: &Chunk, light: Option<&ChunkLight>) -> Tag {
    let mut root = HashMap::new();
    root.insert("DataVersion".into(), Tag::Int(DATA_VERSION));
    root.insert("xPos".into(), Tag::Int(chunk.chunk_x));
    root.insert("zPos".into(), Tag::Int(chunk.chunk_z));
    root.insert("yPos".into(), Tag::Int(chunk.min_y >> 4));
    root.insert("status".into(), Tag::String(Arc::from("minecraft:full")));
    root.insert(
        "isLightOn".into(),
        Tag::Byte(if light.is_some() { 1 } else { 0 }),
    );

    let mut sections = Vec::with_capacity(chunk.sections.len());
    // Reuse dense state-to-palette slots; clear only those touched by this section.
    let mut state_slots = vec![u16::MAX; data.blocks.max_state_id as usize + 1];
    let mut indices = Vec::<u16>::with_capacity(SECTION_SIZE);
    for (i, blocks) in chunk.sections.iter().enumerate() {
        let sy = chunk.section_y(i);
        let mut sec = HashMap::new();
        sec.insert("Y".into(), Tag::Byte(sy as i8));

        // Block states palette + packed data
        let mut palette_ids: Vec<u32> = Vec::new();
        indices.clear();
        let mut extra = HashMap::new(); // Out-of-registry IDs supplied by hooks.
        for &id in blocks {
            let slot = state_slots
                .get_mut(id as usize)
                .unwrap_or_else(|| extra.entry(id).or_insert(u16::MAX));
            if *slot == u16::MAX {
                *slot = palette_ids.len() as u16;
                palette_ids.push(id);
            }
            indices.push(*slot);
        }
        for &id in &palette_ids {
            if let Some(slot) = state_slots.get_mut(id as usize) {
                *slot = u16::MAX;
            }
        }
        let bs_palette = palette_ids
            .iter()
            .map(|&id| state_to_tag(data, id))
            .collect::<Vec<_>>();
        let mut bs = HashMap::new();
        bs.insert(
            "palette".into(),
            Tag::new_list(tag_id::COMPOUND, bs_palette).unwrap_or_else(|_| {
                Tag::List(
                    ListHeader {
                        tag_id: tag_id::COMPOUND,
                        length: 0,
                    },
                    Arc::from(Vec::new()),
                )
            }),
        );
        let bits = ceil_log2(palette_ids.len()).max(4);
        bs.insert("data".into(), pack_indices(&indices, bits));
        sec.insert("block_states".into(), Tag::Compound(Arc::new(bs)));

        // 26.4.1 stores the final upscaled biome palette at 16x16x16 blocks per section.
        let mut biome_palette: Vec<String> = Vec::new();
        let mut slots = vec![u16::MAX; chunk.biome_palette.len() + 1];
        indices.clear();
        for index in i * SECTION_SIZE..(i + 1) * SECTION_SIZE {
            let id = chunk.biome_cells.get(index).copied().unwrap_or(0) as usize;
            let slot = &mut slots[id.min(chunk.biome_palette.len())];
            if *slot == u16::MAX {
                let b = chunk.get_biome_index(index);
                *slot = biome_palette
                    .iter()
                    .position(|name| name == b)
                    .unwrap_or_else(|| {
                        biome_palette.push(b.to_owned());
                        biome_palette.len() - 1
                    }) as u16;
            }
            indices.push(*slot);
        }
        let bbits = ceil_log2(biome_palette.len());
        let bpalette = Tag::string_list(biome_palette).unwrap_or_else(|_| {
            Tag::List(
                ListHeader {
                    tag_id: tag_id::STRING,
                    length: 0,
                },
                Arc::from(Vec::new()),
            )
        });
        let mut biomes = HashMap::new();
        biomes.insert("palette".into(), bpalette);
        if bbits > 0 {
            biomes.insert("data".into(), pack_indices(&indices, bbits));
        }
        sec.insert("biomes".into(), Tag::Compound(Arc::new(biomes)));
        if let Some(light) = light {
            sec.insert(
                "BlockLight".into(),
                Tag::byte_array_from_u8_slice(&light.packed_block(i)),
            );
            sec.insert(
                "SkyLight".into(),
                Tag::byte_array_from_u8_slice(&light.packed_sky(i)),
            );
        }
        sections.push(Tag::Compound(Arc::new(sec)));
    }
    root.insert(
        "sections".into(),
        Tag::new_list(tag_id::COMPOUND, sections).unwrap_or_else(|_| {
            Tag::List(
                ListHeader {
                    tag_id: tag_id::COMPOUND,
                    length: 0,
                },
                Arc::from(Vec::new()),
            )
        }),
    );

    root.insert(
        "Heightmaps".into(),
        Tag::Compound(Arc::new(compute_heightmaps(data, chunk))),
    );

    Tag::Compound(Arc::new(root))
}

fn pack_indices(indices: &[u16], bits: u32) -> Tag {
    let words: Vec<i64> = indices
        .chunks(64 / bits as usize)
        .map(|group| {
            group
                .iter()
                .rev()
                .fold(0u64, |word, &id| (word << bits) | u64::from(id)) as i64
        })
        .collect();
    Tag::LongArray(Arc::from(words))
}

fn compute_heightmaps(data: &VanillaData, chunk: &Chunk) -> HashMap<String, Tag> {
    const NAMES: [(&str, usize); 4] = [
        ("WORLD_SURFACE", 1),
        ("OCEAN_FLOOR", 3),
        ("MOTION_BLOCKING", 4),
        ("MOTION_BLOCKING_NO_LEAVES", 5),
    ];
    let mut values: [Vec<u32>; 4] = std::array::from_fn(|_| vec![0; 256]);
    let mut have_all = true;
    for (i, (_, slot)) in NAMES.iter().enumerate() {
        match &chunk.heightmaps[*slot] {
            Some(hm) => {
                for c in 0..256 {
                    values[i][c] = (hm[c] - chunk.min_y).max(0) as u32;
                }
            }
            None => have_all = false,
        }
    }
    if !have_all {
        const MOTION_TAG: &str = "minecraft:blocks_motion_in_heightmap";
        const MOTION_NO_LEAVES_TAG: &str = "minecraft:blocks_motion_in_heightmap_no_leaves";
        values = std::array::from_fn(|_| vec![0; 256]);
        // `qexed_block::BlockState::AIR` is the authority (0); the runtime
        // lookup stays as validation/fallback.
        let air = data
            .blocks
            .default_state("minecraft:air")
            .unwrap_or_else(qexed_bridge::air_state_id);
        let min_y = chunk.min_y;
        let max_y = chunk.min_y + chunk.height - 1;
        for z in 0..16usize {
            for x in 0..16usize {
                let index = z * 16 + x;
                let mut pending = [true; 4];
                for y in (min_y..=max_y).rev() {
                    let state = chunk.get_block(x, y, z);
                    let name = data.blocks.name(state);
                    let fluid = name == "minecraft:water" || name == "minecraft:lava";
                    let height = (y + 1 - min_y) as u32;
                    let predicates = [
                        state != air,
                        data.block_tags.contains(MOTION_TAG, name),
                        data.block_tags.contains(MOTION_TAG, name) || fluid,
                        data.block_tags.contains(MOTION_NO_LEAVES_TAG, name) || fluid,
                    ];
                    for i in 0..4 {
                        if pending[i] && predicates[i] {
                            values[i][index] = height;
                            pending[i] = false;
                        }
                    }
                    if pending.iter().all(|remaining| !remaining) {
                        break;
                    }
                }
            }
        }
    }

    let bits = ceil_log2(chunk.height as usize + 1);
    let per_long = 64 / bits;
    let mut out = HashMap::with_capacity(NAMES.len());
    for ((name, _), column_heights) in NAMES.into_iter().zip(values) {
        let mut packed = Vec::with_capacity(256_usize.div_ceil(per_long as usize));
        for start in (0..256usize).step_by(per_long as usize) {
            let mut word = 0u64;
            for offset in 0..per_long as usize {
                let index = start + offset;
                if index < 256 {
                    word |= (column_heights[index] as u64) << (offset as u32 * bits);
                }
            }
            packed.push(word as i64);
        }
        out.insert(name.into(), Tag::LongArray(Arc::from(packed)));
    }
    out
}

#[inline]
fn ceil_log2(value: usize) -> u32 {
    if value <= 1 {
        0
    } else {
        usize::BITS - (value - 1).leading_zeros()
    }
}

fn state_to_tag(data: &VanillaData, id: u32) -> Tag {
    let mut m = HashMap::new();
    m.insert("Name".into(), Tag::String(Arc::from(data.blocks.name(id))));
    let props = data.blocks.props(id);
    if !props.is_empty() {
        let p: HashMap<String, Tag> = props
            .iter()
            .map(|(k, v)| (k.clone(), Tag::String(Arc::from(v.as_str()))))
            .collect();
        m.insert("Properties".into(), Tag::Compound(Arc::new(p)));
    }
    Tag::Compound(Arc::new(m))
}

fn palette_string(entry: &Tag) -> Option<String> {
    // 26.4.1 `ListTag` writes mixed-type lists as elementType 10 and wraps
    // non-compound elements as `{"": tag}` (`wrapIfNeeded`). Unwrap first.
    let mut tag = entry;
    while let Tag::Compound(m) = tag {
        if m.len() == 1
            && let Some(inner) = m.get("")
        {
            tag = inner;
            continue;
        }
        break;
    }
    match tag {
        Tag::String(s) => Some(s.to_string()),
        Tag::Compound(m) => {
            // Vanilla 26.4.1 uses lowercase `id`/`properties` (and older/custom
            // packs may use `Name`/`Properties`).
            let name = m.get("id").or_else(|| m.get("Name"))?;
            let Tag::String(n) = name else { return None };
            let mut s = n.to_string();
            if let Some(Tag::Compound(props)) = m.get("properties").or_else(|| m.get("Properties"))
            {
                let mut keys: Vec<_> = props.keys().collect();
                keys.sort();
                if !keys.is_empty() {
                    s.push('[');
                    for (i, k) in keys.iter().enumerate() {
                        if i > 0 {
                            s.push(',');
                        }
                        if let Some(Tag::String(v)) = props.get(*k) {
                            s.push_str(k);
                            s.push('=');
                            s.push_str(v);
                        }
                    }
                    s.push(']');
                }
            }
            Some(s)
        }
        _ => None,
    }
}

/// Decodes the four final 26.4.1 heightmaps into 256 column heights relative
/// to the chunk's minY.
pub fn decode_chunk_heightmaps(nbt: &Tag, height: i32) -> WorldResult<HashMap<String, Vec<u32>>> {
    let root = match nbt {
        Tag::Compound(map) => map,
        _ => return Err(WorldError::Data("chunk NBT root is not compound".into())),
    };
    let Some(Tag::Compound(heightmaps)) = root.get("Heightmaps") else {
        return Err(WorldError::Data("missing Heightmaps compound".into()));
    };
    let bits = ceil_log2(height as usize + 1);
    let per_long = 64 / bits;
    let mask = (1u64 << bits) - 1;
    let mut out = HashMap::new();
    for name in [
        "WORLD_SURFACE",
        "OCEAN_FLOOR",
        "MOTION_BLOCKING",
        "MOTION_BLOCKING_NO_LEAVES",
    ] {
        let Some(Tag::LongArray(words)) = heightmaps.get(name) else {
            return Err(WorldError::Data(format!("missing heightmap {name}")));
        };
        let mut values = Vec::with_capacity(256);
        for i in 0..256usize {
            let word_index = i / per_long as usize;
            let shift = (i % per_long as usize) as u32 * bits;
            let word = *words
                .get(word_index)
                .ok_or_else(|| WorldError::Data(format!("short heightmap {name}")))?
                as u64;
            values.push(((word >> shift) & mask) as u32);
        }
        out.insert(name.to_string(), values);
    }
    Ok(out)
}

/// Decodes the final 26.4.1 biome container into block-resolution biome ids:
/// index = `(y - min_y) * 256 + z * 16 + x`.
pub fn decode_chunk_biomes(nbt: &Tag, min_y: i32, height: i32) -> WorldResult<Vec<String>> {
    let root = match nbt {
        Tag::Compound(m) => m,
        _ => return Err(WorldError::Data("chunk NBT root is not compound".into())),
    };
    let mut out = vec!["minecraft:plains".to_string(); (height * 256) as usize];
    let Tag::List(_, sections) = root
        .get("sections")
        .ok_or_else(|| WorldError::Data("missing sections".into()))?
    else {
        return Err(WorldError::Data("sections is not a list".into()));
    };
    for sec in sections.iter() {
        let Tag::Compound(sm) = sec else { continue };
        let sy = match sm.get("Y") {
            Some(Tag::Byte(v)) => *v as i32,
            Some(Tag::Int(v)) => *v,
            _ => continue,
        };
        let section_min_y = sy << 4;
        if section_min_y < min_y || section_min_y >= min_y + height {
            continue;
        }
        let Some(Tag::Compound(biomes)) = sm.get("biomes") else {
            continue;
        };
        let Tag::List(_, palette) = biomes
            .get("palette")
            .ok_or_else(|| WorldError::Data("missing biomes.palette".into()))?
        else {
            return Err(WorldError::Data("biomes.palette is not a list".into()));
        };
        if palette.is_empty() {
            continue;
        }
        let names: Vec<String> = palette
            .iter()
            .map(|entry| {
                palette_string(entry)
                    .ok_or_else(|| WorldError::Data("bad biome palette entry".into()))
            })
            .collect::<WorldResult<_>>()?;
        let bits = ceil_log2(names.len());
        if bits == 0 {
            for y in 0..16 {
                let world_y = section_min_y + y;
                if world_y < min_y || world_y >= min_y + height {
                    continue;
                }
                for z in 0..16 {
                    for x in 0..16 {
                        let idx = ((world_y - min_y) as usize * 16 + z) * 16 + x;
                        out[idx] = names[0].clone();
                    }
                }
            }
            continue;
        }
        let Tag::LongArray(words) = biomes
            .get("data")
            .ok_or_else(|| WorldError::Data("missing biomes.data".into()))?
        else {
            return Err(WorldError::Data("biomes.data is not long array".into()));
        };
        let per_long = 64 / bits;
        let mask = (1u64 << bits) - 1;
        for local_index in 0..SECTION_SIZE {
            let word_index = local_index / per_long as usize;
            let shift = (local_index % per_long as usize) as u32 * bits;
            let word = *words
                .get(word_index)
                .ok_or_else(|| WorldError::Data("short biomes.data array".into()))?
                as u64;
            let palette_index = ((word >> shift) & mask) as usize;
            let biome = names
                .get(palette_index)
                .ok_or_else(|| WorldError::Data("biome palette index out of bounds".into()))?;
            let local_y = local_index / 256;
            let z = (local_index / 16) % 16;
            let x = local_index % 16;
            let world_y = section_min_y + local_y as i32;
            if world_y >= min_y && world_y < min_y + height {
                let idx = ((world_y - min_y) as usize * 16 + z) * 16 + x;
                out[idx] = biome.clone();
            }
        }
    }
    Ok(out)
}

/// Decodes a chunk NBT into a dense array of block state ids:
/// index = `(y - min_y) * 256 + z * 16 + x`.
pub fn decode_chunk_blocks(
    data: &VanillaData,
    nbt: &Tag,
    min_y: i32,
    height: i32,
) -> WorldResult<Vec<u32>> {
    let root = match nbt {
        Tag::Compound(m) => m,
        _ => return Err(WorldError::Data("chunk NBT root is not compound".into())),
    };
    let air = data
        .blocks
        .default_state("minecraft:air")
        .unwrap_or_else(qexed_bridge::air_state_id);
    let mut out = vec![air; (height * 256) as usize];
    let Tag::List(_, sections) = root
        .get("sections")
        .ok_or_else(|| WorldError::Data("missing sections".into()))?
    else {
        return Err(WorldError::Data("sections is not a list".into()));
    };
    for sec in sections.iter() {
        let Tag::Compound(sm) = sec else { continue };
        let sy = match sm.get("Y") {
            Some(Tag::Byte(v)) => *v as i32,
            Some(Tag::Int(v)) => *v,
            _ => continue,
        };
        let sec_min_y = sy << 4;
        if sec_min_y < min_y || sec_min_y >= min_y + height {
            continue;
        }
        let Tag::Compound(bs) = sm
            .get("block_states")
            .ok_or_else(|| WorldError::Data("missing block_states".into()))?
        else {
            continue;
        };
        let Tag::List(_, palette) = bs
            .get("palette")
            .ok_or_else(|| WorldError::Data("missing palette".into()))?
        else {
            continue;
        };
        let mut p_ids = Vec::with_capacity(palette.len());
        for entry in palette.iter() {
            let s = palette_string(entry).ok_or_else(|| {
                let desc = match entry {
                    Tag::Compound(m) => format!("compound keys={:?}", m.keys().collect::<Vec<_>>()),
                    Tag::String(s) => format!("string {s}"),
                    Tag::Byte(_) => "byte".to_string(),
                    Tag::Short(_) => "short".to_string(),
                    Tag::Int(_) => "int".to_string(),
                    Tag::Long(_) => "long".to_string(),
                    Tag::List(_, _) => "list".to_string(),
                    _ => "other".to_string(),
                };
                WorldError::Data(format!("bad palette entry ({desc})"))
            })?;
            p_ids.push(data.blocks.state_from_string(&s).unwrap_or_else(|| {
                let (name, _) = s.split_once('[').unwrap_or((&s, ""));
                data.blocks.require_default(name)
            }));
        }
        let entries = if p_ids.len() == 1 {
            vec![0u32; SECTION_SIZE]
        } else {
            let bits = ceil_log2(p_ids.len()).max(4);
            let per_long = 64 / bits;
            let mask = (1u64 << bits) - 1;
            let Tag::LongArray(longs) = bs
                .get("data")
                .ok_or_else(|| WorldError::Data("missing block_states.data".into()))?
            else {
                return Err(WorldError::Data(
                    "block_states.data is not long array".into(),
                ));
            };
            let mut e = Vec::with_capacity(SECTION_SIZE);
            for &word in longs.iter() {
                let w = word as u64;
                for k in 0..per_long {
                    e.push(((w >> (k * bits)) & mask) as u32);
                }
            }
            e.truncate(SECTION_SIZE);
            e
        };
        for (i, &p) in entries.iter().enumerate() {
            if (p as usize) >= p_ids.len() {
                continue;
            }
            let y = sec_min_y + (i >> 8) as i32;
            let z = ((i >> 4) & 15) as i32;
            let x = (i & 15) as i32;
            let out_idx = ((y - min_y) * 256 + (z << 4) + x) as usize;
            out[out_idx] = p_ids[p as usize];
        }
    }
    Ok(out)
}

/// 用 5x5 邻域区块计算光照并序列化目标区块为 26.4.1 NBT。
///
/// `get_chunk` 应返回以 `chunk` 为中心 ±2 区块范围内的区块（中心区块除外也可）。
pub fn chunk_to_nbt_with_neighborhood<'a, F>(data: &VanillaData, chunk: &Chunk, get_chunk: F) -> Tag
where
    F: Fn(i32, i32) -> Option<&'a Chunk>,
{
    let light = compute_neighborhood_light(
        (chunk.chunk_x, chunk.chunk_z),
        chunk.min_y,
        chunk.height,
        get_chunk,
    );
    chunk_to_nbt_with_light(data, chunk, &light)
}

/// 完整 5x5 padding 光照的批量生成路径（对应原版 `VanillaChunkDump`）。
///
/// 通过 [`crate::World::generate_chunks`] 为目标及其 ±2 邻域生成并装饰区块，
/// 再按 `LevelLightEngine.LIGHT_SECTION_PADDING = 2` 计算每个目标区块的
/// `BlockLight` / `SkyLight`，返回 `(Chunk, ChunkLight)` 对（顺序与 `targets` 一致）。
///
/// 主会话在 `vanilla_chunk_parity_gate.rs` 中的最小切换点：
/// 将 `let mut chunks = world.generate_chunks(&[(target_cx, target_cz)])...;`
/// 与 `let ours = chunk_to_nbt(&data, &chunk);`
/// 替换为：
/// ```text
/// let mut chunks = qexed_world::chunk::nbt::generate_chunks_with_light(
///     &mut world, &[(target_cx, target_cz)]
/// ).expect("qexed_world generate_chunks_with_light");
/// let (chunk, light) = chunks.remove(0);
/// let ours = chunk_to_nbt_with_light(&data, &chunk, &light);
/// ```
pub fn generate_chunks_with_light(
    world: &mut crate::World<'_>,
    targets: &[(i32, i32)],
) -> WorldResult<Vec<(Chunk, ChunkLight)>> {
    use std::collections::HashMap;

    let mut padded: Vec<(i32, i32)> = Vec::new();
    for &(cx, cz) in targets {
        for dx in -light::LIGHT_SECTION_PADDING..=light::LIGHT_SECTION_PADDING {
            for dz in -light::LIGHT_SECTION_PADDING..=light::LIGHT_SECTION_PADDING {
                let key = (cx + dx, cz + dz);
                if !padded.contains(&key) {
                    padded.push(key);
                }
            }
        }
    }
    let generated = world.generate_chunks(&padded)?;
    let by_pos: HashMap<(i32, i32), usize> = generated
        .iter()
        .enumerate()
        .map(|(i, c)| ((c.chunk_x, c.chunk_z), i))
        .collect();
    let find = |x: i32, z: i32| by_pos.get(&(x, z)).and_then(|&i| generated.get(i));
    let mut lights = Vec::with_capacity(targets.len());
    for &(cx, cz) in targets {
        let chunk = find(cx, cz)
            .ok_or_else(|| WorldError::Data(format!("missing generated chunk ({cx},{cz})")))?;
        lights.push(compute_neighborhood_light(
            (cx, cz),
            chunk.min_y,
            chunk.height,
            find,
        ));
    }
    let mut slots: Vec<Option<Chunk>> = generated.into_iter().map(Some).collect();
    let mut out = Vec::with_capacity(targets.len());
    for (&(cx, cz), light) in targets.iter().zip(lights) {
        let idx = by_pos[&(cx, cz)];
        out.push((slots[idx].take().expect("chunk present once"), light));
    }
    Ok(out)
}
