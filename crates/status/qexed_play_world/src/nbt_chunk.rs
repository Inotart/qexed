//! 将 `CoreSdk::generate_chunk` 返回的 26.4.1 命名 NBT 转为 779 区块载荷。

use std::sync::Arc;

use qexed_nbt::{ListHeader, Tag, tag_id};

use crate::block_entities::BlockEntity;
use crate::codec::{
    CHUNK_HEIGHT, CHUNK_VOLUME, ChunkPacketInput, MIN_Y, SECTION_VOLUME, ceil_log2,
    chunk_index, level_chunk_with_light_payload_with_light,
};
use crate::registry::{AIR_STATE_ID, Registry};

#[derive(Debug, Clone)]
pub struct ChunkData {
    pub x: i32,
    pub z: i32,
    /// 长度 `CHUNK_VOLUME`，全局 26.4.1 方块状态 ID。
    pub blocks: Vec<u32>,
    /// 长度 `CHUNK_VOLUME`，全局 26.4.1 生物群系 ID。
    pub biomes: Arc<Vec<u32>>,
    /// 按 `Heightmap.Types` ordinal 索引（0..=5）；发往客户端的是 1/4/5。
    pub heightmaps: [Vec<i64>; 6],
    /// 是否发生过玩家方块改动（卸载时保留脏区块，避免丢失改动）。
    pub dirty: bool,
    /// Anvil `block_entities` 列表（按 `(x, y, z)` 排序）。
    pub block_entities: Vec<BlockEntity>,
    /// 未打包的天空光等级（长度 `CHUNK_VOLUME`，与 `blocks` 同索引）。
    pub sky_light: Vec<u8>,
    /// 未打包的方块光等级（长度 `CHUNK_VOLUME`）。
    pub block_light: Vec<u8>,
}

/// 主世界原版地形区块的非空气方块下限：正常 `minecraft:normal` 区块远超该值；
/// void 区块注入或历史落盘的空 `.mca`（即使含少量玩家方块）远低于该值。
pub const MIN_VANILLA_TERRAIN_BLOCKS: usize = 100;
/// 客户端 3 个高度图至少要有这么多列存在非零地面高度，
/// 用于识别「方块数勉强达标但高度图残缺」的异常区块。
pub const MIN_VANILLA_HEIGHTMAP_COLUMNS: usize = 16;

impl ChunkData {
    /// 快速判断本区块是否具备原版地形（达到阈值即提前返回，热路径无需扫描整块）。
    pub fn has_vanilla_terrain(&self) -> bool {
        let mut non_air = 0usize;
        for &state in &self.blocks {
            if state != AIR_STATE_ID as u32 {
                non_air += 1;
                if non_air >= MIN_VANILLA_TERRAIN_BLOCKS {
                    return true;
                }
            }
        }
        false
    }

    /// 客户端 3 个高度图（`WORLD_SURFACE` / `MOTION_BLOCKING` /
    /// `MOTION_BLOCKING_NO_LEAVES`）长度必须正确，且地表高度图不得明显残缺。
    pub fn has_valid_client_heightmaps(&self) -> bool {
        let bits = ceil_log2(CHUNK_HEIGHT as usize + 1);
        let per_long = 64 / bits as usize;
        let expected = 256_usize.div_ceil(per_long);
        if [1usize, 4, 5]
            .iter()
            .any(|&ordinal| self.heightmaps[ordinal].len() != expected)
        {
            return false;
        }
        let mask = (1u64 << bits) - 1;
        let mut columns = 0usize;
        for &word in &self.heightmaps[1] {
            let w = word as u64;
            for k in 0..per_long {
                if (w >> (k as u32 * bits)) & mask != 0 {
                    columns += 1;
                    if columns >= MIN_VANILLA_HEIGHTMAP_COLUMNS {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// 自定义维度专用纯空气 void 区块：插件通过 `world_set_blocks` 自建场馆，
    /// 无需 Overworld 地形生成；3 个客户端高度图按全空气打包（长度正确、值为 0）。
    pub fn void(x: i32, z: i32, registry: &Registry) -> Self {
        let plains_id = registry.biome_id("minecraft:plains").unwrap_or(42);
        let mut data = Self {
            x,
            z,
            blocks: vec![AIR_STATE_ID as u32; CHUNK_VOLUME],
            biomes: Arc::new(vec![plains_id; CHUNK_VOLUME]),
            heightmaps: std::array::from_fn(|_| Vec::new()),
            dirty: false,
            block_entities: Vec::new(),
            sky_light: Vec::new(),
            block_light: Vec::new(),
        };
        data.recompute_heightmaps();
        data.recompute_light();
        data
    }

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
            if !(MIN_Y..MIN_Y + CHUNK_HEIGHT).contains(&sec_min_y) {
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

        let block_entities = parse_block_entities(root.get("block_entities"), x, z);

        let mut data = Self {
            x,
            z,
            blocks,
            biomes: Arc::new(biomes),
            heightmaps,
            dirty: false,
            block_entities,
            sky_light: Vec::new(),
            block_light: Vec::new(),
        };
        data.recompute_light();
        Ok(data)
    }

    /// 按区块内方块重新计算并缓存天空光/方块光（区块外部按不透明边界保守处理）。
    pub fn recompute_light(&mut self) {
        let light = crate::light::compute_chunk_light(&self.blocks);
        self.sky_light = light.sky;
        self.block_light = light.block;
    }

    pub fn block(&self, x: i32, y: i32, z: i32) -> Option<u32> {
        chunk_index(x, y, z).map(|i| self.blocks[i])
    }

    pub fn block_entity_at(&self, x: i32, y: i32, z: i32) -> Option<&BlockEntity> {
        self.block_entities
            .iter()
            .find(|entity| entity.x == x && entity.y == y && entity.z == z)
    }

    pub fn block_entity_at_mut(&mut self, x: i32, y: i32, z: i32) -> Option<&mut BlockEntity> {
        self.block_entities
            .iter_mut()
            .find(|entity| entity.x == x && entity.y == y && entity.z == z)
    }

    /// 插入/替换指定坐标的方块实体并标记区块脏。
    pub fn set_block_entity(&mut self, entity: BlockEntity) {
        self.block_entities
            .retain(|existing| !(existing.x == entity.x && existing.y == entity.y && existing.z == entity.z));
        self.block_entities.push(entity);
        self.block_entities.sort_by_key(|e| (e.x, e.y, e.z));
        self.dirty = true;
    }

    /// 移除指定坐标的方块实体；存在时标记区块脏。
    pub fn remove_block_entity(&mut self, x: i32, y: i32, z: i32) -> Option<BlockEntity> {
        let pos = self
            .block_entities
            .iter()
            .position(|entity| entity.x == x && entity.y == y && entity.z == z)?;
        let removed = self.block_entities.remove(pos);
        self.dirty = true;
        Some(removed)
    }

    /// 修改方块并同步重算 3 个发往客户端的高度图。
    pub fn set_block(&mut self, x: i32, y: i32, z: i32, state_id: u32) -> bool {
        let changed = self.set_block_raw(x, y, z, state_id);
        if changed {
            self.recompute_light();
        }
        changed
    }

    /// 修改方块/高度图但不重算光照（`PlayWorld` 负责跨区块增量光更新）。
    pub(crate) fn set_block_raw(&mut self, x: i32, y: i32, z: i32, state_id: u32) -> bool {
        let Some(idx) = chunk_index(x, y, z) else {
            return false;
        };
        if self.blocks[idx] == state_id {
            return false;
        }
        self.blocks[idx] = state_id;
        self.dirty = true;
        if state_id == AIR_STATE_ID as u32 {
            let abs_x = self.x * 16 + x.rem_euclid(16);
            let abs_z = self.z * 16 + z.rem_euclid(16);
            self.block_entities.retain(|entity| {
                !(entity.x == abs_x && entity.y == y && entity.z == abs_z)
            });
        }
        self.recompute_heightmap_column(x, z);
        true
    }

    /// 批量修改方块并只重算一次高度图；返回每个编辑是否真正发生变化。
    pub fn set_blocks(&mut self, edits: &[(i32, i32, i32, u32)]) -> Vec<bool> {
        let changed = self.set_blocks_raw(edits);
        if changed.iter().any(|&changed| changed) {
            self.recompute_light();
        }
        changed
    }

    /// 批量修改方块但不重算光照。
    pub(crate) fn set_blocks_raw(&mut self, edits: &[(i32, i32, i32, u32)]) -> Vec<bool> {
        let mut changed = Vec::with_capacity(edits.len());
        for &(lx, y, lz, state_id) in edits {
            let Some(idx) = chunk_index(lx, y, lz) else {
                changed.push(false);
                continue;
            };
            if self.blocks[idx] == state_id {
                changed.push(false);
                continue;
            }
            self.blocks[idx] = state_id;
            self.dirty = true;
            if state_id == AIR_STATE_ID as u32 {
                let abs_x = self.x * 16 + lx.rem_euclid(16);
                let abs_z = self.z * 16 + lz.rem_euclid(16);
                self.block_entities
                    .retain(|entity| !(entity.x == abs_x && entity.y == y && entity.z == abs_z));
            }
            changed.push(true);
        }
        if changed.iter().any(|c| *c) {
            let mut columns = Vec::new();
            for (i, &(lx, _, lz, _)) in edits.iter().enumerate() {
                if changed[i] && !columns.contains(&(lx, lz)) {
                    columns.push((lx, lz));
                }
            }
            for (lx, lz) in columns {
                self.recompute_heightmap_column(lx, lz);
            }
        }
        changed
    }

    /// 只重算被编辑方块所在列的高度图（原全量实现每编辑一次都扫描 98,304 个方块）。
    fn recompute_heightmap_column(&mut self, x: i32, z: i32) {
        let col = z.rem_euclid(16) as usize * 16 + x.rem_euclid(16) as usize;
        let mut height = 0u32;
        for y in (MIN_Y..MIN_Y + CHUNK_HEIGHT).rev() {
            if self.blocks[((y - MIN_Y) as usize * 256) + col] != AIR_STATE_ID as u32 {
                height = (y + 1 - MIN_Y) as u32;
                break;
            }
        }
        let bits = ceil_log2(CHUNK_HEIGHT as usize + 1);
        let per_long = 64 / bits as usize;
        let word_idx = col / per_long;
        let bit_offset = (col % per_long) as u32 * bits;
        let mask = ((1u64 << bits) - 1) << bit_offset;
        for ordinal in [1usize, 4, 5] {
            if let Some(word) = self.heightmaps[ordinal].get_mut(word_idx) {
                *word = (*word & !mask as i64) | ((height as u64) << bit_offset) as i64;
            }
        }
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
            let mut packed = Vec::with_capacity(256_usize.div_ceil(per_long));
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
        level_chunk_with_light_payload_with_light(
            &ChunkPacketInput {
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
                block_entities: &self.block_entities,
            },
            &self.sky_light,
            &self.block_light,
        )
    }

    /// 编码为 26.4.1 命名 NBT 区块（可被 [`Self::from_nbt`] 重新解析，用于 `.mca` 持久化）。
    pub fn to_nbt(&self, registry: &Registry) -> Tag {
        use std::collections::HashMap;
        use std::sync::Arc;

        fn compound(entries: Vec<(&str, Tag)>) -> Tag {
            let mut map = HashMap::new();
            for (k, v) in entries {
                map.insert(k.to_string(), v);
            }
            Tag::Compound(Arc::new(map))
        }

        fn int_list(header: u8, items: Vec<Tag>) -> Tag {
            Tag::List(
                qexed_nbt::ListHeader {
                    tag_id: header,
                    length: items.len() as i32,
                },
                Arc::from(items),
            )
        }

        fn block_palette_entry(state_name: &str) -> Tag {
            let (base, props) = match state_name.split_once('[') {
                Some((base, rest)) => (base, Some(rest.trim_end_matches(']'))),
                None => (state_name, None),
            };
            let mut entries = vec![("Name", Tag::String(Arc::from(base)))];
            if let Some(props) = props {
                let mut map = HashMap::new();
                for pair in props.split(',') {
                    if let Some((k, v)) = pair.split_once('=') {
                        map.insert(k.to_string(), Tag::String(Arc::from(v)));
                    }
                }
                if !map.is_empty() {
                    entries.push(("Properties", Tag::Compound(Arc::new(map))));
                }
            }
            compound(entries)
        }

        fn pack_indices(indices: &[u32], bits: u32) -> Vec<i64> {
            let per_long = 64 / bits as usize;
            let mask = if bits >= 64 { u64::MAX } else { (1u64 << bits) - 1 };
            let mut out = Vec::with_capacity(indices.len().div_ceil(per_long));
            for chunk in indices.chunks(per_long) {
                let mut word = 0u64;
                for (k, &idx) in chunk.iter().enumerate() {
                    word |= ((idx as u64) & mask) << (k as u32 * bits);
                }
                out.push(word as i64);
            }
            out
        }

        let sections_meta: Vec<(i8, usize)> = (0..(CHUNK_HEIGHT / 16))
            .map(|i| (((MIN_Y >> 4) + i) as i8, i as usize))
            .collect();
        let mut sections = Vec::with_capacity(sections_meta.len());
        for (sy, sec_idx) in sections_meta {
            let base = sec_idx * SECTION_VOLUME;
            let block_slice = &self.blocks[base..base + SECTION_VOLUME];
            let biome_slice = &self.biomes[base..base + SECTION_VOLUME];

            let mut b_palette: Vec<u32> = Vec::new();
            let mut b_lookup: HashMap<u32, u32> = HashMap::new();
            let mut b_indices = Vec::with_capacity(SECTION_VOLUME);
            for &state in block_slice {
                let idx = *b_lookup.entry(state).or_insert_with(|| {
                    b_palette.push(state);
                    (b_palette.len() - 1) as u32
                });
                b_indices.push(idx);
            }
            let b_names: Vec<Tag> = b_palette
                .iter()
                .map(|&id| {
                    let name = registry
                        .block_state_name(id)
                        .unwrap_or("minecraft:air");
                    block_palette_entry(name)
                })
                .collect();
            let mut bs_entries = vec![("palette", int_list(10, b_names))];
            if b_palette.len() > 1 {
                let bits = ceil_log2(b_palette.len()).max(4);
                let packed = pack_indices(&b_indices, bits);
                bs_entries.push(("data", Tag::LongArray(Arc::from(packed))));
            }
            let block_states = compound(bs_entries);

            let mut biome_palette: Vec<u32> = Vec::new();
            let mut biome_lookup: HashMap<u32, u32> = HashMap::new();
            let mut biome_indices = Vec::with_capacity(SECTION_VOLUME);
            for &biome in biome_slice {
                let idx = *biome_lookup.entry(biome).or_insert_with(|| {
                    biome_palette.push(biome);
                    (biome_palette.len() - 1) as u32
                });
                biome_indices.push(idx);
            }
            let biome_names: Vec<Tag> = biome_palette
                .iter()
                .map(|&id| {
                    let name = registry.biome_name(id).unwrap_or("minecraft:plains");
                    Tag::String(Arc::from(name))
                })
                .collect();
            let mut bio_entries = vec![("palette", int_list(8, biome_names))];
            if biome_palette.len() > 1 {
                let bits = ceil_log2(biome_palette.len()).max(1);
                let packed = pack_indices(&biome_indices, bits);
                bio_entries.push(("data", Tag::LongArray(Arc::from(packed))));
            }
            let biomes = compound(bio_entries);

            sections.push(compound(vec![
                ("Y", Tag::Byte(sy)),
                ("block_states", block_states),
                ("biomes", biomes),
            ]));
        }

        let mut hm_entries = Vec::new();
        for (name, ordinal) in [
            ("WORLD_SURFACE", 1usize),
            ("MOTION_BLOCKING", 4),
            ("MOTION_BLOCKING_NO_LEAVES", 5),
        ] {
            if !self.heightmaps[ordinal].is_empty() {
                hm_entries.push((
                    name,
                    Tag::LongArray(Arc::from(self.heightmaps[ordinal].clone())),
                ));
            }
        }

        let block_entities: Vec<Tag> = self.block_entities.iter().map(BlockEntity::to_nbt).collect();

        compound(vec![
            ("DataVersion", Tag::Int(5141)),
            ("xPos", Tag::Int(self.x)),
            ("zPos", Tag::Int(self.z)),
            ("yPos", Tag::Int(MIN_Y)),
            ("status", Tag::String(Arc::from("minecraft:full"))),
            ("LastUpdate", Tag::Int(0)),
            ("sections", int_list(10, sections)),
            ("Heightmaps", compound(hm_entries)),
            (
                "block_entities",
                Tag::List(
                    ListHeader {
                        tag_id: tag_id::COMPOUND,
                        length: block_entities.len() as i32,
                    },
                    Arc::from(block_entities),
                ),
            ),
        ])
    }

    /// 命名 NBT 字节（无 gzip，直接写入 `.mca` 的 zlib 载荷前）。
    pub fn to_nbt_bytes(&self, registry: &Registry) -> Result<Vec<u8>, String> {
        qexed_nbt::to_vec("", &self.to_nbt(registry)).map_err(|e| e.to_string())
    }
}

fn palette_string(entry: &Tag) -> Option<String> {
    let mut tag = entry;
    while let Tag::Compound(m) = tag {
        if m.len() == 1
            && let Some(inner) = m.get("") {
                tag = inner;
                continue;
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

/// 解析 Anvil `block_entities` 列表，仅保留坐标落在本区块内的条目。
fn parse_block_entities(tag: Option<&Tag>, chunk_x: i32, chunk_z: i32) -> Vec<BlockEntity> {
    let Some(Tag::List(_, entries)) = tag else {
        return Vec::new();
    };
    let chunk_min_x = chunk_x * 16;
    let chunk_min_z = chunk_z * 16;
    let mut out: Vec<BlockEntity> = entries
        .iter()
        .filter_map(BlockEntity::from_nbt)
        .filter(|entity| {
            (0..16).contains(&(entity.x - chunk_min_x))
                && (0..16).contains(&(entity.z - chunk_min_z))
                && (MIN_Y..MIN_Y + CHUNK_HEIGHT).contains(&entity.y)
        })
        .collect();
    out.sort_by_key(|e| (e.x, e.y, e.z));
    out.dedup_by_key(|e| (e.x, e.y, e.z));
    out
}

/// 单个 16 层高度段的稀疏碰撞切片：仅解码目标高度段的方块调色板，
/// 跳过完整 `ChunkData` 的 24 段方块/生物群系/高度图构造与 779 客户端编码。
#[derive(Debug, Clone)]
pub struct SparseSection {
    pub section_y: i32,
    /// 长度 `SECTION_VOLUME`，索引 `(y - section_y*16) * 256 + z*16 + x`。
    pub blocks: Vec<u32>,
}

impl SparseSection {
    pub fn from_slice(nbt_bytes: &[u8], section_y: i32, registry: &Registry) -> Result<Self, String> {
        let (_, tag) = qexed_nbt::from_slice(nbt_bytes).map_err(|e| e.to_string())?;
        let Tag::Compound(root) = tag else {
            return Err("chunk NBT root is not a compound".into());
        };
        let mut blocks = vec![AIR_STATE_ID as u32; SECTION_VOLUME];
        if let Some(Tag::List(_, sections)) = root.get("sections") {
            for sec in sections.iter() {
                let Tag::Compound(sm) = sec else { continue };
                let sy = match sm.get("Y") {
                    Some(Tag::Byte(v)) => *v as i32,
                    Some(Tag::Int(v)) => *v,
                    _ => continue,
                };
                if sy != section_y {
                    continue;
                }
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
                    if p_ids.len() <= 1 {
                        if let Some(&id) = p_ids.first() {
                            blocks.fill(id);
                        }
                    } else if let Some(Tag::LongArray(words)) = bs.get("data") {
                        let bits = ceil_log2(p_ids.len()).max(4);
                        let per_long = 64 / bits;
                        let mask = (1u64 << bits) - 1;
                        let mut out = Vec::with_capacity(SECTION_VOLUME);
                        for &word in words.iter() {
                            let w = word as u64;
                            for k in 0..per_long as usize {
                                out.push(((w >> (k as u32 * bits)) & mask) as u32);
                            }
                        }
                        for (i, &p) in out.iter().take(SECTION_VOLUME).enumerate() {
                            if let Some(&global_id) = p_ids.get(p as usize) {
                                blocks[i] = global_id;
                            }
                        }
                    }
                }
                break;
            }
        }
        Ok(Self { section_y, blocks })
    }

    #[inline]
    pub fn block(&self, lx: i32, y: i32, lz: i32) -> Option<u32> {
        let idx = (y.rem_euclid(16) as usize) * 256
            + (lz.rem_euclid(16) as usize) * 16
            + (lx.rem_euclid(16) as usize);
        self.blocks.get(idx).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn void_chunk_is_all_air_with_zero_heightmaps_and_encodes_779() {
        let registry = Registry::get();
        let mut chunk = ChunkData::void(3, -4, registry);
        assert_eq!((chunk.x, chunk.z), (3, -4));
        assert!(!chunk.dirty);
        assert_eq!(chunk.blocks.len(), CHUNK_VOLUME);
        assert_eq!(chunk.biomes.len(), CHUNK_VOLUME);
        assert!(chunk.blocks.iter().all(|&b| b == AIR_STATE_ID as u32));
        let plains = registry.biome_id("minecraft:plains").unwrap_or(42);
        assert!(chunk.biomes.iter().all(|&b| b == plains));
        let bits = ceil_log2(CHUNK_HEIGHT as usize + 1);
        let expected_len = 256_usize.div_ceil(64 / bits as usize);
        for ordinal in [1usize, 4, 5] {
            assert_eq!(chunk.heightmaps[ordinal].len(), expected_len);
            assert!(chunk.heightmaps[ordinal].iter().all(|&w| w == 0));
        }

        // 779 载荷可生成；NBT 往返保持全空气。
        let payload = chunk.level_chunk_with_light_payload();
        assert!(!payload.is_empty());
        let bytes = chunk.to_nbt_bytes(registry).expect("encode void NBT");
        let parsed = ChunkData::from_nbt(&bytes, registry).expect("decode void NBT");
        assert_eq!((parsed.x, parsed.z), (3, -4));
        assert!(parsed.blocks.iter().all(|&b| b == AIR_STATE_ID as u32));
        assert!(parsed.biomes.iter().all(|&b| b == plains));

        // 插件编辑后重算高度图并标记 dirty。
        let stone = registry.block_state_id("minecraft:stone").unwrap();
        assert!(chunk.set_block(7, -52, 9, stone));
        assert!(chunk.dirty);
        assert_eq!(chunk.block(7, -52, 9), Some(stone));
        assert!(chunk.heightmaps[1].iter().any(|&w| w != 0));
    }

    #[test]
    fn void_with_few_placed_blocks_is_not_vanilla_terrain() {
        let registry = Registry::get();
        let mut chunk = ChunkData::void(0, 0, registry);
        assert!(!chunk.has_vanilla_terrain());
        assert!(!chunk.has_valid_client_heightmaps());
        let stone = registry.block_state_id("minecraft:stone").unwrap();
        assert!(chunk.set_block(5, -22, 11, stone));
        assert!(chunk.set_block(6, -22, 11, stone));
        assert!(!chunk.has_vanilla_terrain());
        assert!(!chunk.has_valid_client_heightmaps());
    }
}

