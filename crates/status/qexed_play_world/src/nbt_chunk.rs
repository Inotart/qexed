//! 将 `CoreSdk::generate_chunk` 返回的 26.4.1 命名 NBT 转为 779 区块载荷。

use qexed_nbt::Tag;

use crate::codec::{
    CHUNK_HEIGHT, CHUNK_VOLUME, ChunkPacketInput, MIN_Y, SECTION_VOLUME, ceil_log2,
    chunk_index, level_chunk_with_light_payload,
};
use crate::registry::{AIR_STATE_ID, Registry};

#[derive(Debug)]
pub struct ChunkData {
    pub x: i32,
    pub z: i32,
    /// 长度 `CHUNK_VOLUME`，全局 26.4.1 方块状态 ID。
    pub blocks: Vec<u32>,
    /// 长度 `CHUNK_VOLUME`，全局 26.4.1 生物群系 ID。
    pub biomes: Vec<u32>,
    /// 按 `Heightmap.Types` ordinal 索引（0..=5）；发往客户端的是 1/4/5。
    pub heightmaps: [Vec<i64>; 6],
    /// 是否发生过玩家方块改动（卸载时保留脏区块，避免丢失改动）。
    pub dirty: bool,
}

impl ChunkData {
    pub fn from_nbt(nbt_bytes: &[u8], registry: &Registry) -> Result<Self, String> {
        let (_, tag) = qexed_nbt::from_slice(nbt_bytes).map_err(|e| e.to_string())?;
        let root = match tag {
            Tag::Compound(m) => m,
            _ => return Err("chunk NBT root is not a compound".into()),
        };
        let x = match root.get("xPos") {
            Some(Tag::Int(v)) => *v,
            _ => return Err("chunk NBT missing xPos".into()),
        };
        let z = match root.get("zPos") {
            Some(Tag::Int(v)) => *v,
            _ => return Err("chunk NBT missing zPos".into()),
        };

        let mut blocks = vec![AIR_STATE_ID as u32; CHUNK_VOLUME];
        let mut biomes = vec![0u32; CHUNK_VOLUME];
        let Tag::List(_, sections) = root
            .get("sections")
            .ok_or_else(|| "chunk NBT missing sections".to_string())?
        else {
            return Err("chunk NBT sections is not a list".into());
        };
        for sec in sections.iter() {
            let Tag::Compound(sm) = sec else { continue };
            let sy = match sm.get("Y") {
                Some(Tag::Byte(v)) => *v as i32,
                Some(Tag::Int(v)) => *v,
                _ => continue,
            };
            let sec_min_y = sy << 4;
            if sec_min_y < MIN_Y || sec_min_y >= MIN_Y + CHUNK_HEIGHT {
                continue;
            }
            let sec_base = ((sec_min_y - MIN_Y) as usize) * 256;

            if let Some(Tag::Compound(bs)) = sm.get("block_states") {
                let palette = match bs.get("palette") {
                    Some(Tag::List(_, p)) => p,
                    _ => return Err("missing block_states.palette".into()),
                };
                let mut p_ids = Vec::with_capacity(palette.len());
                for entry in palette.iter() {
                    let name = palette_string(entry)
                        .ok_or_else(|| "bad block state palette entry".to_string())?;
                    let id = registry
                        .block_state_id(&name)
                        .ok_or_else(|| format!("unknown 26.4.1 block state {name}"))?;
                    p_ids.push(id);
                }
                let entries = if p_ids.len() <= 1 {
                    vec![0u32; SECTION_VOLUME]
                } else {
                    let bits = ceil_log2(p_ids.len()).max(4);
                    let per_long = 64 / bits;
                    let mask = (1u64 << bits) - 1;
                    let Tag::LongArray(words) = bs
                        .get("data")
                        .ok_or_else(|| "missing block_states.data".to_string())?
                    else {
                        return Err("block_states.data is not a long array".into());
                    };
                    let mut out = Vec::with_capacity(SECTION_VOLUME);
                    for &word in words.iter() {
                        let w = word as u64;
                        for k in 0..per_long as usize {
                            out.push(((w >> (k as u32 * bits)) & mask) as u32);
                        }
                    }
                    out.truncate(SECTION_VOLUME);
                    out
                };
                for (i, &p) in entries.iter().enumerate() {
                    if let Some(&global_id) = p_ids.get(p as usize) {
                        blocks[sec_base + i] = global_id;
                    }
                }
            }

            if let Some(Tag::Compound(biomes_tag)) = sm.get("biomes") {
                let palette = match biomes_tag.get("palette") {
                    Some(Tag::List(_, p)) => p,
                    _ => return Err("missing biomes.palette".into()),
                };
                let mut p_ids = Vec::with_capacity(palette.len());
                for entry in palette.iter() {
                    let name = palette_string(entry)
                        .ok_or_else(|| "bad biome palette entry".to_string())?;
                    let id = registry
                        .biome_id(&name)
                        .ok_or_else(|| format!("unknown 26.4.1 biome {name}"))?;
                    p_ids.push(id);
                }
                let entries = if p_ids.len() <= 1 {
                    vec![0u32; SECTION_VOLUME]
                } else {
                    let bits = ceil_log2(p_ids.len());
                    let per_long = 64 / bits;
                    let mask = (1u64 << bits) - 1;
                    let Tag::LongArray(words) = biomes_tag
                        .get("data")
                        .ok_or_else(|| "missing biomes.data".to_string())?
                    else {
                        return Err("biomes.data is not a long array".into());
                    };
                    let mut out = Vec::with_capacity(SECTION_VOLUME);
                    for &word in words.iter() {
                        let w = word as u64;
                        for k in 0..per_long as usize {
                            out.push(((w >> (k as u32 * bits)) & mask) as u32);
                        }
                    }
                    out.truncate(SECTION_VOLUME);
                    out
                };
                for (i, &p) in entries.iter().enumerate() {
                    if let Some(&global_id) = p_ids.get(p as usize) {
                        biomes[sec_base + i] = global_id;
                    }
                }
            }
        }

        let mut heightmaps: [Vec<i64>; 6] = std::array::from_fn(|_| Vec::new());
        if let Some(Tag::Compound(hms)) = root.get("Heightmaps") {
            for (name, ordinal) in [
                ("WORLD_SURFACE", 1usize),
                ("MOTION_BLOCKING", 4),
                ("MOTION_BLOCKING_NO_LEAVES", 5),
            ] {
                if let Some(Tag::LongArray(words)) = hms.get(name) {
                    heightmaps[ordinal] = words.to_vec();
                }
            }
        }

        Ok(Self {
            x,
            z,
            blocks,
            biomes,
            heightmaps,
            dirty: false,
        })
    }

    pub fn block(&self, x: i32, y: i32, z: i32) -> Option<u32> {
        chunk_index(x, y, z).map(|i| self.blocks[i])
    }

    /// 修改方块并同步重算 3 个发往客户端的高度图。
    pub fn set_block(&mut self, x: i32, y: i32, z: i32, state_id: u32) -> bool {
        let Some(idx) = chunk_index(x, y, z) else {
            return false;
        };
        if self.blocks[idx] == state_id {
            return false;
        }
        self.blocks[idx] = state_id;
        self.dirty = true;
        self.recompute_heightmaps();
        true
    }

    fn recompute_heightmaps(&mut self) {
        let bits = ceil_log2(CHUNK_HEIGHT as usize + 1);
        let per_long = 64 / bits as usize;
        let mut values: [Vec<u32>; 3] = std::array::from_fn(|_| vec![0u32; 256]); // WORLD_SURFACE, MOTION_BLOCKING, MOTION_BLOCKING_NO_LEAVES
        for z in 0..16usize {
            for x in 0..16usize {
                let col = z * 16 + x;
                for y in (MIN_Y..MIN_Y + CHUNK_HEIGHT).rev() {
                    let state = self.blocks[((y - MIN_Y) as usize * 256) + col];
                    if state == AIR_STATE_ID as u32 {
                        continue;
                    }
                    let height = (y + 1 - MIN_Y) as u32;
                    values[0][col] = height;
                    values[1][col] = height;
                    values[2][col] = height;
                    break;
                }
            }
        }
        for (values, ordinal) in values.iter().zip([1usize, 4, 5]) {
            let mut packed = Vec::with_capacity((256 + per_long - 1) / per_long);
            for start in (0..256).step_by(per_long) {
                let mut word = 0u64;
                for k in 0..per_long {
                    if let Some(&v) = values.get(start + k) {
                        word |= (v as u64) << (k as u32 * bits);
                    }
                }
                packed.push(word as i64);
            }
            self.heightmaps[ordinal] = packed;
        }
    }

    pub fn level_chunk_with_light_payload(&self) -> Vec<u8> {
        level_chunk_with_light_payload(&ChunkPacketInput {
            chunk_x: self.x,
            chunk_z: self.z,
            blocks: &self.blocks,
            biomes: &self.biomes,
            heightmaps: &[
                (1, &self.heightmaps[1]),
                (4, &self.heightmaps[4]),
                (5, &self.heightmaps[5]),
            ],
            registry: Registry::get(),
        })
    }
}

fn palette_string(entry: &Tag) -> Option<String> {
    let mut tag = entry;
    while let Tag::Compound(m) = tag {
        if m.len() == 1 {
            if let Some(inner) = m.get("") {
                tag = inner;
                continue;
            }
        }
        break;
    }
    match tag {
        Tag::String(s) => Some(s.to_string()),
        Tag::Compound(m) => {
            let name = m.get("id").or_else(|| m.get("Name"))?;
            let Tag::String(n) = name else { return None };
            let mut s = n.to_string();
            if let Some(Tag::Compound(props)) = m.get("properties").or_else(|| m.get("Properties")) {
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
