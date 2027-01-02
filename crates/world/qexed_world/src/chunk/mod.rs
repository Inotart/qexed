//! Chunk structure and terrain filling (port of `ChunkTerrainBuilder`).

pub mod nbt;

use crate::data::VanillaData;
use crate::density::SamplerContext;
use crate::error::WorldResult;
use crate::generator::aquifer::{AIR, SOLID};
use crate::generator::carver::CarvingMask;
use crate::generator::{NoiseChunk, NoiseColumn, WorldGenerator};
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

    pub fn get_biome_palette_index(&self, block_x: i32, block_y: i32, block_z: i32) -> usize {
        let local_x = (block_x - (self.chunk_x << 4)).clamp(0, 15) as usize;
        let local_z = (block_z - (self.chunk_z << 4)).clamp(0, 15) as usize;
        let local_y = (block_y - self.min_y).clamp(0, self.height - 1) as usize;
        let idx = (local_y * 16 + local_z) * 16 + local_x;
        self.biome_cells.get(idx).copied().unwrap_or(0) as usize
    }

    pub fn get_biome(&self, block_x: i32, block_y: i32, block_z: i32) -> &str {
        let local_x = (block_x - (self.chunk_x << 4)).clamp(0, 15) as usize;
        let local_z = (block_z - (self.chunk_z << 4)).clamp(0, 15) as usize;
        let local_y = (block_y - self.min_y).clamp(0, self.height - 1) as usize;
        let idx = (local_y * 16 + local_z) * 16 + local_x;
        self.get_biome_index(idx)
    }

    pub fn compute_biomes(&mut self, generator: &mut WorldGenerator, ctx: &mut SamplerContext) {
        use crate::generator::biome::{BiomeSource, biome_fiddle, biome_zoom_seed};
        use crate::volume::DensityVolume;

        if let BiomeSource::Fixed(name) = &generator.biome_source {
            self.biome_palette = vec![name.clone()];
            self.biome_cells.fill(0);
            return;
        }
        let seed = biome_zoom_seed(generator.seed);
        let grid = DensityVolume::with_step(
            6,
            self.height / 4 + 2,
            6,
            (self.chunk_x << 4) - 4,
            self.min_y - 4,
            (self.chunk_z << 4) - 4,
            4,
            4,
            4,
        );
        let mut names = Vec::<String>::new();
        let mut ids = Vec::with_capacity(grid.size());
        generator
            .biome_source
            .fill_quarts(&grid, &generator.climate, ctx, |name| {
                let id = names.iter().position(|s| s == name).unwrap_or_else(|| {
                    names.push(name.to_owned());
                    names.len() - 1
                });
                ids.push(id as u16);
            });

        // Each corner belongs to up to eight 4³ cells. Compute its offsets once.
        let mut jitter = Vec::with_capacity(grid.size());
        for x in 0..grid.size_x {
            for z in 0..grid.size_z {
                for y in 0..grid.size_y {
                    jitter.push(biome_fiddle(
                        seed,
                        grid.block_x(x) >> 2,
                        grid.block_y(y) >> 2,
                        grid.block_z(z) >> 2,
                    ));
                }
            }
        }
        // Same bit order and strict comparison as BiomeSource::quart_at_block.
        let offsets: [usize; 8] = std::array::from_fn(|i| {
            grid.index_unchecked((i >> 2) as i32, ((i >> 1) & 1) as i32, (i & 1) as i32)
        });
        for qx in 0..5 {
            for qz in 0..5 {
                for qy in 0..grid.size_y - 1 {
                    let base = grid.index_unchecked(qx, qy, qz);
                    let corners = offsets.map(|offset| ids[base + offset]);
                    let uniform = corners.iter().all(|&id| id == corners[0]);
                    let x0 = qx * 4 - 2;
                    let y0 = qy * 4 - 2;
                    let z0 = qz * 4 - 2;
                    for y in y0.max(0)..(y0 + 4).min(self.height) {
                        for z in z0.max(0)..(z0 + 4).min(16) {
                            let row = ((y * 16 + z) * 16) as usize;
                            let start = x0.max(0) as usize;
                            let end = (x0 + 4).min(16) as usize;
                            if uniform {
                                self.biome_cells[row + start..row + end].fill(corners[0]);
                                continue;
                            }
                            for x in start..end {
                                let mut best = f64::INFINITY;
                                let mut id = corners[0];
                                for (i, &offset) in offsets.iter().enumerate() {
                                    let [fx, fy, fz] = jitter[base + offset];
                                    let dx = (x as i32 - x0) as f64 * 0.25 - (i >> 2) as f64 + fx;
                                    let dy = (y - y0) as f64 * 0.25 - ((i >> 1) & 1) as f64 + fy;
                                    let dz = (z - z0) as f64 * 0.25 - (i & 1) as f64 + fz;
                                    let d = dz * dz + dy * dy + dx * dx;
                                    if d < best {
                                        best = d;
                                        id = corners[i];
                                    }
                                }
                                self.biome_cells[row + x] = id;
                            }
                        }
                    }
                }
            }
        }
        // Preserve first use order in Y/Z/X and exclude unused halo biomes.
        let mut palette: Vec<String> = Vec::new();
        let mut remap = vec![u16::MAX; names.len()];
        for id in &mut self.biome_cells {
            let entry = &mut remap[*id as usize];
            if *entry == u16::MAX {
                *entry = palette.len() as u16;
                palette.push(std::mem::take(&mut names[*id as usize]));
            }
            *id = *entry;
        }
        self.biome_palette = palette;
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
        let full_mask: u32 = if types.len() >= 32 {
            u32::MAX
        } else {
            (1u32 << types.len()) - 1
        };
        for x in 0..16usize {
            for z in 0..16usize {
                let mut mask = full_mask;
                let horizontal = (z << 4) | x;
                let flat = z * 16 + x;
                'scan: for sy in (0..self.sections.len()).rev() {
                    let section = &self.sections[sy];
                    let base_y = self.min_y + (sy * 16) as i32;
                    for ly in (0..16usize).rev() {
                        let state = section[(ly << 8) | horizontal];
                        if state == 0 {
                            continue;
                        }
                        let y = base_y + ly as i32;
                        let mut m = mask;
                        while m != 0 {
                            let ti = m.trailing_zeros() as usize;
                            m &= m - 1;
                            let t = types[ti];
                            if crate::decoration::level_view::heightmap_is_opaque(data, t, state) {
                                self.heightmaps[t.index()].as_mut().unwrap()[flat] = y + 1;
                                mask &= !(1u32 << ti);
                            }
                        }
                        if mask == 0 {
                            break 'scan;
                        }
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
    // Keep references valid across set_block calls without allocating a String per block.
    let biome_palette = chunk.biome_palette.clone();
    let palette_ids: Vec<u32> = biome_palette
        .iter()
        .map(|b| system.biome_numeric_id(b))
        .collect();
    let mut column = NoiseColumn::new(
        noise_chunk.volume.min_block_y,
        noise_chunk.volume.size_y as usize,
    );

    for x in 0..16usize {
        for z in 0..16usize {
            let block_x = (chunk.chunk_x << 4) + x as i32;
            let block_z = (chunk.chunk_z << 4) + z as i32;
            noise_chunk.fill_column(x as i32, z as i32, ctx, &mut column);
            let initial_height = column.top_block_y() + 1;
            let biome_idx = chunk.get_biome_palette_index(block_x, initial_height, block_z);
            let surface_biome = biome_palette[biome_idx].as_str();
            let surface_biome_id = palette_ids[biome_idx];
            if surface_biome == "minecraft:eroded_badlands" {
                system.extend_eroded_badlands(&mut column, block_x, block_z, water);
            }

            // Surface noise and preliminary surface depend only on X/Z. The biome
            // and stone/water depths, however, must be refreshed at every solid Y.
            let mut rt = MaterialRuntime::new(
                system,
                ctx,
                block_x,
                block_z,
                column.surface_gradient_x,
                column.surface_gradient_z,
                surface_biome,
                surface_biome_id,
            );
            let mut solid_above_depth = 0;
            let mut fluid_height = i32::MIN;
            let mut next_ceiling_y = i32::MAX;
            let mut carved_top_block = false;
            let top = column.top_index_y;
            let carve_base = carving_mask.map(|m| m.column_base(x, z));
            let biome_col = (z << 4) | x;
            let min_block_y = column.min_block_y;

            if top >= 0 {
                for y in (0..=top as usize).rev() {
                    let block_y = min_block_y + y as i32;
                    let in_range = block_y >= min_gen_y && block_y <= max_gen_y;
                    let carved = match (carving_mask, carve_base) {
                        (Some(m), Some(base)) => m.is_carved_at(base, block_y),
                        _ => false,
                    };
                    let noise_block = column.blocks[y];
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
                        if y as i32 <= next_ceiling_y {
                            next_ceiling_y = column.get_ceiling_below_index(y as i32);
                        }
                        solid_above_depth += 1;
                        if in_range {
                            let solid_below_depth = y as i32 - next_ceiling_y + 1;
                            let local_y = (block_y - chunk.min_y) as usize;
                            let id = chunk.biome_cells[(local_y << 8) | biome_col] as usize;
                            rt.biome = &biome_palette[id];
                            rt.biome_id = palette_ids[id];
                            rt.update_y(
                                solid_above_depth,
                                solid_below_depth,
                                fluid_height,
                                block_y,
                            );
                            let mut block = rule.try_apply(&mut rt);
                            if carved
                                && !block.is_some_and(|s| {
                                    data.block_tags
                                        .contains("minecraft:uncarvable", data.blocks.name(s))
                                })
                            {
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
                            if let Some(state) = block
                                && state != air
                            {
                                chunk.set_block(x, block_y, z, state);
                            }
                        }
                    }
                }
            }
            if surface_biome == "minecraft:frozen_ocean"
                || surface_biome == "minecraft:deep_frozen_ocean"
            {
                let min_surface_level = rt.get_min_surface_level();
                system.extend_frozen_ocean(
                    chunk,
                    x,
                    z,
                    block_x,
                    block_z,
                    surface_biome,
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
