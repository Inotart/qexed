//! `ChunkGenerator.applyBiomeDecoration` for a multi-chunk `Region`
//! (`WorldGenRegion` equivalent with write radius 2 in Minecraft 26.4.1).
//!
//! 关键点（跨区块特征不被切割）：原版在 `FEATURES` 阶段以目标区块为中心构建
//! `write_radius = 2` 的 5x5 写入邻域，并对该邻域内的**每个**区块逐区块执行装饰
//! （每个区块用自身 origin 派生 decoration seed，并允许写入半径内相邻区块）。
//! 因此 A 区块的树/矿脉/海草/结构延伸到 B 区块时，B 区块只会保留自己的写入，
//! 同时 A 的写入通过共享 `Region` 落到 B 上；距离目标区块 2 个区块的装饰中心
//! 也必须参与，否则目标区块边界（如 z=15）会缺失跨区块特征。
//!
//! 批量路径将每个唯一装饰 origin 的 `possibleBiomes` 与 step 索引表预计算为
//! `OriginContext`，整批 union 内每个 origin 只执行一次，避免重复计算与重复装饰。

use std::collections::HashMap;

use crate::World;
use crate::decoration::features::FeatureRegistry;
use crate::decoration::meta::DimensionFeatureData;
use crate::decoration::placement::place_with_biome_check;
use crate::decoration::region::Region;
use crate::noise::random::WorldgenRandom;

/// One executed `PlacedFeature` in Java 26.4.1 execution order, recording
/// `WorldgenRandom.getCount()` immediately before and after
/// `FeaturePlacer.placeWithBiomeCheck`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeatureRngEvent {
    pub center: (i32, i32),
    pub step: usize,
    pub index: usize,
    pub feature_seed: i64,
    pub count_before: i32,
    pub count_after: i32,
    pub placed: bool,
}

/// Precomputed per-origin decoration constants (independent of the shared `Region`'s
/// mutable block state), so a unique origin in a batch is only prepared once.
pub struct OriginContext<'a> {
    pub center: (i32, i32),
    pub origin: [i32; 3],
    pub decoration_seed: i64,
    pub possible: Vec<String>,
    pub step_indices: Vec<HashMap<&'a str, usize>>,
    pub debug: bool,
}

impl<'a> OriginContext<'a> {
    pub fn new(
        level: &Region<'_>,
        dim: &'a DimensionFeatureData,
        center: (i32, i32),
        debug: bool,
    ) -> Self {
        let origin = [center.0 << 4, level.min_y, center.1 << 4];
        let mut random = WorldgenRandom::xoroshiro(0);
        let decoration_seed = random.set_decoration_seed(level.seed, origin[0], origin[2]);

        // possibleBiomes: 3x3 chunk `collectBiomesInPalette`, insertion ordered,
        // then retainAll(biomeSource.possibleBiomes()).
        let mut possible: Vec<String> = Vec::new();
        for dx in -1..=1i32 {
            for dz in -1..=1i32 {
                if let Some(chunk) = level.chunks.get(&(center.0 + dx, center.1 + dz))
                    && level.in_read_bounds(center.0 + dx, center.1 + dz)
                {
                    for b in &chunk.biome_palette {
                        if dim.possible_biomes.iter().any(|p| p == b)
                            && !possible.iter().any(|p| p == b)
                        {
                            possible.push(b.clone());
                        }
                    }
                }
            }
        }

        let mut step_indices: Vec<HashMap<&'a str, usize>> = Vec::with_capacity(dim.steps.len());
        for step in &dim.steps {
            let mut m = HashMap::new();
            for (i, id) in step.iter().enumerate() {
                m.insert(id.as_str(), i);
            }
            step_indices.push(m);
        }
        if debug {
            log::info!(
                "decoration center={:?} origin={:?} seed={} biomes={} steps={}",
                center,
                origin,
                decoration_seed,
                possible.len(),
                dim.steps.len()
            );
        }
        Self {
            center,
            origin,
            decoration_seed,
            possible,
            step_indices,
            debug,
        }
    }

    /// Executes all `PlacedFeature`s of one step for this origin, using `level` as
    /// the shared mutable read/write neighborhood.
    pub fn run_step(
        &self,
        level: &mut Region<'_>,
        reg: &FeatureRegistry,
        dim: &DimensionFeatureData,
        random: &mut WorldgenRandom,
        step_index: usize,
        mut events: Option<&mut Vec<FeatureRngEvent>>,
    ) {
        let mut indices: Vec<usize> = Vec::new();
        {
            let map = &self.step_indices[step_index];
            for biome in &self.possible {
                for pf_id in reg.biome_features().features_for_step(biome, step_index) {
                    if let Some(&idx) = map.get(pf_id.as_str()) {
                        indices.push(idx);
                    }
                }
            }
        }
        indices.sort_unstable();
        indices.dedup();
        for &global_index in &indices {
            let Some(pf_id) = dim.steps[step_index].get(global_index) else {
                continue;
            };
            let Some(pf) = reg.placed(pf_id) else {
                continue;
            };
            random.set_feature_seed(self.decoration_seed, global_index as i32, step_index as i32);
            let count_before = random.count;
            let ok = place_with_biome_check(level, reg, pf, random, self.origin);
            let count_after = random.count;
            if let Some(events) = events.as_deref_mut() {
                events.push(FeatureRngEvent {
                    center: self.center,
                    step: step_index,
                    index: global_index,
                    feature_seed: self
                        .decoration_seed
                        .wrapping_add(global_index as i64)
                        .wrapping_add(10000i64.wrapping_mul(step_index as i64)),
                    count_before,
                    count_after,
                    placed: ok,
                });
            }
        }
        let _ = self.debug;
    }
}

/// Number of vanilla `generation_steps` (at least 11 for structure steps).
pub fn generation_step_count(dim: &DimensionFeatureData) -> usize {
    11usize.max(dim.steps.len())
}

/// Runs all decoration steps for every chunk inside `level`'s write radius.
/// `structures` is invoked per step before the features of that step.
pub fn apply_biome_decoration(
    level: &mut Region,
    reg: &FeatureRegistry,
    dim: &DimensionFeatureData,
    mut structures: impl FnMut(&mut Region, &mut WorldgenRandom, i64, i32),
) {
    let radius = level.write_radius.max(0);
    for dx in -radius..=radius {
        for dz in -radius..=radius {
            let origin_chunk = (level.center.0 + dx, level.center.1 + dz);
            decorate_chunk(level, reg, dim, &mut structures, origin_chunk, None);
        }
    }
}

/// Runs all decoration steps for a single origin chunk `origin_chunk`, using
/// `level` as the shared read/write neighborhood (its `center` and
/// `write_radius` remain fixed for all origin chunks in the same 5x5 window).
pub fn apply_biome_decoration_for_chunk(
    level: &mut Region,
    reg: &FeatureRegistry,
    dim: &DimensionFeatureData,
    mut structures: impl FnMut(&mut Region, &mut WorldgenRandom, i64, i32),
    origin_chunk: (i32, i32),
) {
    decorate_chunk(level, reg, dim, &mut structures, origin_chunk, None);
}

/// Collects the per-feature RNG consumption of the full 5x5 FEATURES stage
/// around `center`, in the exact order of `ChunkGenerator.applyBiomeDecoration`
/// invoked once per chunk of the 5x5 neighborhood.
///
/// Used by parity tests to lock the Java 26.4.1 golden feature RNG sequence
/// (`setDecorationSeed` / `setFeatureSeed` / `WorldgenRandom.getCount`).
pub fn collect_feature_rng_trace(
    world: &mut World<'_>,
    center: (i32, i32),
) -> Vec<FeatureRngEvent> {
    let pad = 2;
    let mut chunks = std::collections::BTreeMap::new();
    for dx in -pad..=pad {
        for dz in -pad..=pad {
            let key = (center.0 + dx, center.1 + dz);
            let chunk = world
                .generate_chunk(key.0, key.1)
                .expect("generate terrain chunk for feature rng trace");
            chunks.insert(key, chunk);
        }
    }
    let dim_meta = world
        .features
        .meta
        .dimension_data(&world.preset, &world.dimension)
        .cloned()
        .expect("dimension feature data");
    let min_y = world.generator.chunk_min_y;
    let height = world.generator.chunk_height;
    let sea_level = world.generator.sea_level();
    let gen_min_y = world.generator.settings.noise_settings.min_y;
    let gen_height = world.generator.settings.noise_settings.height;
    let mut region = Region::new(
        world.data,
        center,
        pad,
        min_y,
        height,
        sea_level,
        world.seed,
        gen_min_y,
        gen_height,
        WorldgenRandom::xoroshiro(0),
    );
    region.chunks = chunks;
    let features = &world.features;
    let structures = &mut world.structure_system;
    let structure_sets = &dim_meta.structure_sets;
    let mut decorate_structures = |region: &mut Region<'_>,
                                   random: &mut WorldgenRandom,
                                   decoration_seed: i64,
                                   step_index: i32| {
        let _ = crate::structure::generate_structures_for_chunk(
            structures,
            region,
            random,
            decoration_seed,
            step_index,
            structure_sets,
        );
    };
    let mut events = Vec::new();
    for dx in -pad..=pad {
        for dz in -pad..=pad {
            let origin_chunk = (center.0 + dx, center.1 + dz);
            decorate_chunk(
                &mut region,
                features,
                &dim_meta,
                &mut decorate_structures,
                origin_chunk,
                Some(&mut events),
            );
        }
    }
    events
}

#[allow(clippy::too_many_arguments)]
fn decorate_chunk(
    level: &mut Region,
    reg: &FeatureRegistry,
    dim: &DimensionFeatureData,
    structures: &mut impl FnMut(&mut Region, &mut WorldgenRandom, i64, i32),
    center: (i32, i32),
    mut events: Option<&mut Vec<FeatureRngEvent>>,
) {
    let debug = std::env::var_os("QEXED_PROGRESS").is_some();
    let ctx = OriginContext::new(level, dim, center, debug);
    let mut random = WorldgenRandom::xoroshiro(0);
    random.set_decoration_seed(level.seed, ctx.origin[0], ctx.origin[2]);
    for step_index in 0..generation_step_count(dim) {
        structures(level, &mut random, ctx.decoration_seed, step_index as i32);
        if step_index < dim.steps.len() {
            ctx.run_step(
                level,
                reg,
                dim,
                &mut random,
                step_index,
                events.as_deref_mut(),
            );
        }
    }
}
