//! Chunk structure and terrain filling (port of `ChunkTerrainBuilder`).

pub mod nbt;

use std::collections::HashSet;

use crate::data::VanillaData;
use crate::density::SamplerContext;
use crate::error::WorldResult;
use crate::generator::aquifer::{AIR, SOLID};
use crate::generator::carver::CarvingMask;
use crate::generator::{NoiseChunk, WorldGenerator};
use crate::material::{CompiledRule, MaterialRuntime, MaterialSystem};

pub const SECTION_SIZE: usize = 16 * 16 * 16;
pub const SECTIONS_PER_CHUNK: usize = 24;

pub struct Chunk {
    pub chunk_x: i32,
    pub chunk_z: i32,
    pub min_y: i32,
    pub height: i32,
    /// One 4096-entry block state array per section (air = 0).
    pub sections: Vec<Vec<u32>>,
    /// Biome palette (unique biome ids in this chunk).
    pub biome_palette: Vec<String>,
    /// Final 26.4.1 biome ids at block resolution: index = (y * 16 + z) * 16 + x.
    /// This is the result of `CachedChunkBiomeResolver`'s Voronoi zoom from quart biomes.
    pub biome_cells: Vec<u16>,
    /// Heightmaps by `HeightmapType::index()` (`None` until primed).
    /// Values are `firstAvailable` (absolute Y = highest matching block + 1).
    pub heightmaps: [Option<Vec<i32>>; 6],
}

impl Chunk {
    pub fn new(generator: &WorldGenerator, chunk_x: i32, chunk_z: i32) -> Self {
        // The chunk is sized by the dimension type (`LevelHeightAccessor`),
        // not by the (possibly clamped) noise settings.
        let height = generator.chunk_height;
        let min_y = generator.chunk_min_y;
        let sections = (height / 16) as usize;
        Self {
            chunk_x,
            chunk_z,
            min_y,
            height,
            sections: vec![vec![0u32; SECTION_SIZE]; sections],
            biome_palette: vec!["minecraft:plains".to_string()],
            biome_cells: vec![0u16; (height as usize) * SECTION_SIZE / 16],
            heightmaps: std::array::from_fn(|_| None),
        }
    }

    pub fn section_y(&self, index: usize) -> i32 {
        (self.min_y >> 4) + index as i32
    }

    #[inline]
    pub fn set_block(&mut self, x: usize, y: i32, z: usize, state: u32) {
        let sy = ((y - self.min_y) >> 4) as usize;
        if sy >= self.sections.len() {
            return;
        }
        let ly = ((y - self.min_y) & 15) as usize;
        self.sections[sy][(ly << 8) | (z << 4) | x] = state;
    }

    #[inline]
    pub fn get_block(&self, x: usize, y: i32, z: usize) -> u32 {
        let sy = ((y - self.min_y) >> 4) as usize;
        if sy >= self.sections.len() {
            return 0;
        }
        let ly = ((y - self.min_y) & 15) as usize;
        self.sections[sy][(ly << 8) | (z << 4) | x]
    }

    /// World-coordinate block access; outside build height returns air (0).
    #[inline]
    pub fn get_block_world(&self, x: i32, y: i32, z: i32) -> u32 {
        if y < self.min_y || y >= self.min_y + self.height {
            return 0;
        }
        let lx = (x - (self.chunk_x << 4)) as usize;
        let lz = (z - (self.chunk_z << 4)) as usize;
        self.get_block(lx, y, lz)
    }

    /// `ChunkAccess.setBlockState` (with `ProtoChunk` heightmap update for the
    /// four final heightmaps, which are updated when present).
    /// Returns `(old_state, changed)`; `old_state` is `None` when out of range.
    pub fn set_block_world(
        &mut self,
        data: &VanillaData,
        x: i32,
        y: i32,
        z: i32,
        state: u32,
    ) -> (Option<u32>, bool) {
        if y < self.min_y || y >= self.min_y + self.height {
            return (None, false);
        }
        let lx = (x - (self.chunk_x << 4)) as usize;
        let lz = (z - (self.chunk_z << 4)) as usize;
        let old = self.get_block(lx, y, lz);
        if old == state {
            return (Some(old), false);
        }
        self.set_block(lx, y, lz, state);
        for i in 0..6usize {
            if i == 0 || i == 2 {
                continue; // *_WG heightmaps are snapshots taken at terrain end
            }
            if self.heightmaps[i].is_some() {
                let htype = crate::decoration::level_view::HeightmapType::ALL[i];
                heightmap_update(data, self, htype, lx, y, lz, state);
            }
        }
        (Some(old), true)
    }

    pub fn get_biome_index(&self, idx: usize) -> &str {
        let p = self.biome_cells.get(idx).copied().unwrap_or(0) as usize;
        self.biome_palette
            .get(p)
            .map(String::as_str)
            .unwrap_or("minecraft:plains")
    }

    pub fn get_biome(&self, block_x: i32, block_y: i32, block_z: i32) -> &str {
        let local_x = (block_x - (self.chunk_x << 4)).clamp(0, 15) as usize;
        let local_z = (block_z - (self.chunk_z << 4)).clamp(0, 15) as usize;
        let local_y = (block_y - self.min_y).clamp(0, self.height - 1) as usize;
        let idx = (local_y * 16 + local_z) * 16 + local_x;
        self.get_biome_index(idx)
    }

    pub fn compute_biomes(&mut self, generator: &mut WorldGenerator, ctx: &mut SamplerContext) {
        let biome_zoom_seed = crate::generator::biome::biome_zoom_seed(generator.seed);
        let min_x = self.chunk_x << 4;
        let min_z = self.chunk_z << 4;
        let min_section_y = self.min_y >> 4;
        let sections = self.sections.len() as i32;
        let mut palette: Vec<String> = Vec::new();
        let mut lookup: std::collections::HashMap<String, u16> = std::collections::HashMap::new();
        // 26.4.1 群系以 quart（4×4×4 方块）为存储粒度；Voronoi 缩放后最多
        // (4+1)×(sections*4+2)×(4+1) 个不同 quart 坐标，按 quart 缓存避免
        // 对每个方块重复执行 6 项气候密度函数与参数列表搜索。
        let mut quart_cache: std::collections::HashMap<(i32, i32, i32), u16> =
            std::collections::HashMap::with_capacity(
                (5 * (sections as usize * 4 + 2) * 5).min(self.height as usize * 256),
            );
        let mut cells = vec![0u16; self.height as usize * 256];
        for y in 0..self.height {
            let block_y = self.min_y + y;
            for z in 0..16 {
                for x in 0..16 {
                    let idx = ((y as usize * 16 + z) * 16) + x;
                    let (qx, qy, qz) = crate::generator::biome::BiomeSource::quart_at_block(
                        min_x + x as i32,
                        block_y,
                        min_z + z as i32,
                        biome_zoom_seed,
                    );
                    let id = *quart_cache.entry((qx, qy, qz)).or_insert_with(|| {
                        let name = generator.biome_source.get_noise_biome_clamped(
                            qx,
                            qy,
                            qz,
                            min_section_y,
                            sections,
                            &generator.climate,
                            ctx,
                        );
                        if let Some(&id) = lookup.get(&name) {
                            id
                        } else {
                            let id = palette.len() as u16;
                            lookup.insert(name.clone(), id);
                            palette.push(name);
                            id
                        }
                    });
                    cells[idx] = id;
                }
            }
        }
        self.biome_palette = palette;
        self.biome_cells = cells;
    }
}

/// `Heightmap.update` semantics for a single heightmap (values = firstAvailable).
pub fn heightmap_update(
    data: &VanillaData,
    chunk: &mut Chunk,
    htype: crate::decoration::level_view::HeightmapType,
    local_x: usize,
    local_y: i32,
    local_z: usize,
    state: u32,
) {
    let idx = local_z * 16 + local_x;
    let opaque = crate::decoration::level_view::heightmap_is_opaque(data, htype, state);
    let Some(hm) = chunk.heightmaps[htype.index()].as_ref() else {
        return;
    };
    let first_available = hm[idx];
    if local_y <= first_available - 2 {
        return;
    }
    if opaque {
        if local_y >= first_available {
            chunk.heightmaps[htype.index()].as_mut().unwrap()[idx] = local_y + 1;
        }
        return;
    }
    if first_available - 1 == local_y {
        let mut new_h = chunk.min_y;
        for y in (chunk.min_y..local_y).rev() {
            let below = chunk.get_block(local_x, y, local_z);
            if crate::decoration::level_view::heightmap_is_opaque(data, htype, below) {
                new_h = y + 1;
                break;
            }
        }
        chunk.heightmaps[htype.index()].as_mut().unwrap()[idx] = new_h;
    }
}

impl Chunk {
    /// `Heightmap.primeHeightmaps` for the given types.
    pub fn prime_heightmaps(
        &mut self,
        data: &VanillaData,
        types: &[crate::decoration::level_view::HeightmapType],
    ) {
        if types.is_empty() {
            return;
        }
        for t in types {
            self.heightmaps[t.index()] = Some(vec![self.min_y; 256]);
        }
        let top = self.min_y + self.height - 1;
        for x in 0..16usize {
            for z in 0..16usize {
                let mut pending: Vec<crate::decoration::level_view::HeightmapType> = types.to_vec();
                for y in (self.min_y..=top).rev() {
                    let state = self.get_block(x, y, z);
                    if state == 0 {
                        continue;
                    }
                    let mut i = 0;
                    while i < pending.len() {
                        let t = pending[i];
                        if crate::decoration::level_view::heightmap_is_opaque(data, t, state) {
                            self.heightmaps[t.index()].as_mut().unwrap()[z * 16 + x] = y + 1;
                            pending.remove(i);
                        } else {
                            i += 1;
                        }
                    }
                    if pending.is_empty() {
                        break;
                    }
                }
            }
        }
    }

    /// `Heightmap.copyHeightmap(chunk, from, to)`.
    pub fn copy_heightmap(
        &mut self,
        from: crate::decoration::level_view::HeightmapType,
        to: crate::decoration::level_view::HeightmapType,
    ) {
        if let Some(v) = self.heightmaps[from.index()].clone() {
            self.heightmaps[to.index()] = Some(v);
        }
    }

    /// Primes the four final heightmaps and snapshots the two `*_WG` ones
    /// (`ChunkStatusTasks.buildTerrain` post-processing).
    pub fn finish_terrain_heightmaps(&mut self, data: &VanillaData) {
        use crate::decoration::level_view::HeightmapType as H;
        self.prime_heightmaps(
            data,
            &[
                H::WorldSurface,
                H::OceanFloor,
                H::MotionBlocking,
                H::MotionBlockingNoLeaves,
            ],
        );
        self.copy_heightmap(H::WorldSurface, H::WorldSurfaceWg);
        self.copy_heightmap(H::OceanFloor, H::OceanFloorWg);
    }
}

/// Fills a chunk using the vanilla `ChunkTerrainBuilder` algorithm.
#[allow(clippy::too_many_arguments)]
pub fn fill_chunk(
    data: &VanillaData,
    chunk: &mut Chunk,
    noise_chunk: &mut NoiseChunk,
    rule: &CompiledRule,
    system: &MaterialSystem,
    carving_mask: Option<&CarvingMask>,
    ctx: &mut SamplerContext,
) -> WorldResult<()> {
    // Vanilla `ChunkTerrainBuilder` only writes blocks inside the generation
    // (noise volume) range; outside it the chunk stays air.
    let min_gen_y = noise_chunk.volume.min_block_y;
    let max_gen_y = noise_chunk.volume.max_block_y();
    let air = data.blocks.require_default("minecraft:air");
    let water = data.blocks.require_default("minecraft:water");
    let snow_block = data.blocks.require_default("minecraft:snow_block");
    let packed_ice = data.blocks.require_default("minecraft:packed_ice");
    let dirt = data.blocks.require_default("minecraft:dirt");
    let uncarvable: HashSet<String> = data
        .block_tags
        .entries("minecraft:uncarvable")
        .iter()
        .cloned()
        .collect();

    for x in 0..16usize {
        for z in 0..16usize {
            let block_x = (chunk.chunk_x << 4) + x as i32;
            let block_z = (chunk.chunk_z << 4) + z as i32;
            let mut column = noise_chunk.prepare_column(x as i32, z as i32, ctx);
            let initial_height = column.top_block_y() + 1;
            let surface_biome = chunk
                .get_biome(block_x, initial_height, block_z)
                .to_string();
            if surface_biome == "minecraft:eroded_badlands" {
                system.extend_eroded_badlands(&mut column, block_x, block_z, water);
            }

            let mut solid_above_depth = 0;
            let mut fluid_height = i32::MIN;
            let mut next_ceiling_y = i32::MAX;
            let mut carved_top_block = false;

            for y in (0..=column.top_index_y).rev() {
                let block_y = column.block_y(y);
                let in_range = block_y >= min_gen_y && block_y <= max_gen_y;
                let carved = carving_mask
                    .map(|m| m.is_carved(x, block_y, z))
                    .unwrap_or(false);
                let noise_block = column.get_block_for_index(y);
                if noise_block == AIR {
                    solid_above_depth = 0;
                    fluid_height = i32::MIN;
                    carved_top_block &= carved;
                } else if noise_block != SOLID {
                    if fluid_height == i32::MIN {
                        fluid_height = block_y + 1;
                    }
                    if in_range {
                        chunk.set_block(x, block_y, z, noise_block.unwrap());
                    }
                    carved_top_block &= carved;
                } else {
                    if y <= next_ceiling_y {
                        next_ceiling_y = column.get_ceiling_below_index(y);
                    }
                    solid_above_depth += 1;
                    if in_range {
                        let solid_below_depth = y - next_ceiling_y + 1;
                        let biome = chunk.get_biome(block_x, block_y, block_z).to_string();
                        let mut rt = MaterialRuntime::new(
                            system,
                            ctx,
                            block_x,
                            block_z,
                            column.surface_gradient_x,
                            column.surface_gradient_z,
                            &biome,
                        );
                        rt.update_y(solid_above_depth, solid_below_depth, fluid_height, block_y);
                        let mut block = rule.try_apply(&mut rt);
                        let block_uncarvable = block
                            .map(|s| uncarvable.contains(data.blocks.name(s)))
                            .unwrap_or(false);
                        if carved && !block_uncarvable {
                            let aquifer_block = noise_chunk
                                .aquifer
                                .compute_substance(block_x, block_y, block_z, 0.0, rt.ctx);
                            if aquifer_block == AIR {
                                carved_top_block |= solid_above_depth == 1;
                                continue;
                            }
                            if aquifer_block != SOLID {
                                carved_top_block |= solid_above_depth == 1;
                                chunk.set_block(x, block_y, z, aquifer_block.unwrap());
                                continue;
                            }
                        }
                        if carved_top_block {
                            if block == Some(dirt) {
                                rt.update_y(1, solid_below_depth, fluid_height, block_y);
                                block = rule.try_apply(&mut rt);
                            }
                            carved_top_block = false;
                        }
                        if let Some(state) = block {
                            if state != air {
                                chunk.set_block(x, block_y, z, state);
                            }
                        }
                    }
                }
            }
            if surface_biome == "minecraft:frozen_ocean"
                || surface_biome == "minecraft:deep_frozen_ocean"
            {
                let mut surface_runtime = MaterialRuntime::new(
                    system,
                    ctx,
                    block_x,
                    block_z,
                    column.surface_gradient_x,
                    column.surface_gradient_z,
                    &surface_biome,
                );
                let min_surface_level = surface_runtime.get_min_surface_level();
                drop(surface_runtime);
                system.extend_frozen_ocean(
                    chunk,
                    x,
                    z,
                    block_x,
                    block_z,
                    &surface_biome,
                    initial_height,
                    min_surface_level,
                    carving_mask,
                    air,
                    water,
                    snow_block,
                    packed_ice,
                );
            }
        }
    }
    let _ = uncarvable;
    Ok(())
}

/// Builds a complete chunk from JSON-driven world generation.
pub fn generate_chunk(
    data: &VanillaData,
    generator: &mut WorldGenerator,
    rule: &CompiledRule,
    system: &MaterialSystem,
    seed: i64,
    chunk_x: i32,
    chunk_z: i32,
) -> WorldResult<Chunk> {
    let mut ctx = SamplerContext::new();
    let mut chunk = Chunk::new(generator, chunk_x, chunk_z);
    chunk.compute_biomes(generator, &mut ctx);
    if let Some(flat) = &generator.flat {
        crate::generator::flat::fill_flat_layers(&mut chunk, &flat.layers);
        chunk.finish_terrain_heightmaps(data);
        return Ok(chunk);
    }
    let carving_mask = generator.build_carving_mask(chunk_x, chunk_z, &mut ctx)?;
    let mut noise_chunk = generator.build_noise_chunk(chunk_x, chunk_z, &mut ctx)?;
    fill_chunk(
        data,
        &mut chunk,
        &mut noise_chunk,
        rule,
        system,
        carving_mask.as_ref(),
        &mut ctx,
    )?;
    chunk.finish_terrain_heightmaps(data);
    let _ = seed;
    Ok(chunk)
}
