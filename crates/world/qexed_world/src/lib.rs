//! `qexed_world`: JSON-driven Minecraft 26.4.1 terrain generation.
//!
//! `VanillaData::bundled()` loads the bundled official registries; set
//! `QEXED_WORLD_DATA` to override the data root. `World::new` selects the
//! dimension's noise settings from the chosen world preset, and
//! `World::generate_chunk` returns block states plus the final block-resolution
//! biome container. `chunk::nbt` serializes DataVersion 5141 sections and
//! `region` reads/writes Anvil `.mca` chunks.
//!
//! `World::generate_chunk` returns terrain-only chunks (biomes, noise/density,
//! aquifers, material rules, carvers, heightmaps, and the Eroded Badlands /
//! Frozen Ocean `SurfaceExtensions`). `World::generate_chunks` runs the full
//! pipeline: terrain is generated once for the union of each target's 5x5
//! neighborhood, then FEATURES/structures run on that cached terrain.
//!
//! Decoration runs each target's full 5x5 origin neighborhood in its own
//! isolated `Region` (vanilla `WorldGenRegion` semantics for a single target).
//! This makes every target's canonical NBT byte-identical to
//! `generate_chunks(&[target])` for *all* features (trees, leaf litter,
//! vegetation, ores, caves, structures), so cross-chunk features can never be
//! clipped or lost in any batch shape or size.
//!
//! Flat-world generation is available through `generator::flat`. Other
//! version-specific surface extensions are not part of the generator pipeline
//! yet.
pub mod chunk;

pub mod data;

pub mod decoration;

pub mod density;

pub mod error;

pub mod generator;

pub mod hooks;

pub mod material;

pub mod math;

pub mod noise;

pub mod region;
mod region_cache;

pub mod structure;

pub mod volume;

use std::collections::{BTreeSet, HashMap};

use std::sync::Arc;

pub use hooks::{ChunkGenerationHook, NoopChunkGenerationHook};

use crate::chunk::Chunk;

use crate::data::VanillaData;

use crate::decoration::features::FeatureRegistry;

use crate::decoration::meta::DimensionFeatureData;

use crate::decoration::pipeline::{OriginContext, generation_step_count};

use crate::decoration::region::Region;

use crate::density::ParsedDensityFunctions;

use crate::error::{WorldError, WorldResult};

use crate::generator::WorldGenerator;

use crate::material::{CompiledRule, MaterialSystem, compile_rule, load_rule};

use crate::noise::random::WorldgenRandom;

use crate::structure::generate::StructureSystem;

/// High-level, seed-scoped world generator for a single dimension.
pub struct World<'a> {
    pub data: &'a VanillaData,
    pub parsed: ParsedDensityFunctions,
    pub generator: WorldGenerator<'a>,
    pub system: MaterialSystem,
    pub rule: CompiledRule,
    pub dimension: String,
    pub preset: String,
    pub seed: i64,
    pub features: FeatureRegistry,
    pub structure_system: structure::StructureSystem,
    pub hook: Option<Arc<dyn ChunkGenerationHook>>,
}

/// Vanilla 26.4.1 `FEATURES` 阶段的 5x5 共享写入邻域半径（对应原版
/// `WorldGenRegion` / `LevelLightEngine.LIGHT_SECTION_PADDING = 2`）。
/// 目标区块边界（如 z=15）可能接收来自距离 2 个区块的装饰中心写入的海草/特征。
const DECORATION_PADDING: i32 = 2;



impl<'a> World<'a> {
    pub fn new(
        data: &'a VanillaData,
        parsed: &ParsedDensityFunctions,
        seed: i64,
        preset: &str,
        dimension: &str,
    ) -> WorldResult<Self> {
        let mut generator = WorldGenerator::new(data, parsed, seed, preset, dimension)?;
        let preliminary_surface = generator
            .compile
            .compile(&generator.settings.noise_router.chunk_surface_level)?;
        let system = MaterialSystem::new(
            &mut generator.compile,
            data,
            generator.settings.sea_level,
            preliminary_surface,
        )?;
        let rule_ast = load_rule(data, parsed, &generator.settings.material_rule)?;
        let rule = compile_rule(&rule_ast, &mut generator.compile, &system)?;
        let features = FeatureRegistry::load(data)?;
        let structure_system = structure::StructureSystem::with_seed(data, seed, (0, 0))?;
        Ok(Self {
            data,
            parsed: ParsedDensityFunctions::load(data)?,
            generator,
            system,
            rule,
            dimension: dimension.to_string(),
            preset: preset.to_string(),
            seed,
            features,
            structure_system,
            hook: None,
        })
    }

    /// 仅构造地形生成所需的编译上下文，跳过未使用的装饰注册表加载。
    fn new_terrain_only(
        data: &'a VanillaData,
        parsed: &ParsedDensityFunctions,
        seed: i64,
        preset: &str,
        dimension: &str,
    ) -> WorldResult<Self> {
        let mut generator = WorldGenerator::new(data, parsed, seed, preset, dimension)?;
        let preliminary_surface = generator
            .compile
            .compile(&generator.settings.noise_router.chunk_surface_level)?;
        let system = MaterialSystem::new(
            &mut generator.compile,
            data,
            generator.settings.sea_level,
            preliminary_surface,
        )?;
        let rule_ast = load_rule(data, parsed, &generator.settings.material_rule)?;
        let rule = compile_rule(&rule_ast, &mut generator.compile, &system)?;
        Ok(Self {
            data,
            parsed: ParsedDensityFunctions::load(data)?,
            generator,
            system,
            rule,
            dimension: dimension.to_string(),
            preset: preset.to_string(),
            seed,
            features: FeatureRegistry {
                placed: HashMap::new(),
                configured: HashMap::new(),
                biome_features: Default::default(),
                meta: Default::default(),
                feature_indices: HashMap::new(),
                biome_feature_index: Default::default(),
            },
            structure_system: structure::StructureSystem::with_seed(data, seed, (0, 0))?,
            hook: None,
        })
    }

    /// 安装区块生成钩子（替换已有钩子）。
    pub fn set_hook(&mut self, hook: Arc<dyn ChunkGenerationHook>) {
        self.hook = Some(hook);
    }

    /// 移除区块生成钩子，恢复默认生成行为。
    pub fn clear_hook(&mut self) {
        self.hook = None;
    }

    pub fn generate_chunk(&mut self, chunk_x: i32, chunk_z: i32) -> WorldResult<Chunk> {
        let mut chunk = chunk::generate_chunk(
            self.data,
            &mut self.generator,
            &self.rule,
            &self.system,
            self.seed,
            chunk_x,
            chunk_z,
        )?;
        if let Some(hook) = &self.hook {
            hook.on_chunk_generated(chunk_x, chunk_z, &mut chunk)?;
        }
        Ok(chunk)
    }

    /// Generates terrain for one chunk (biomes + terrain + heightmaps only).
    fn generate_terrain_chunk(&mut self, chunk_x: i32, chunk_z: i32) -> WorldResult<Chunk> {
        self.generate_chunk(chunk_x, chunk_z)
    }

    /// Generates a set of chunks with the full pipeline (terrain cached for the
    /// union of each target's 5x5 neighborhood, then FEATURES on each target's
    /// isolated 5x5 window). Returns the target chunks in the order requested.
    pub fn generate_chunks(&mut self, targets: &[(i32, i32)]) -> WorldResult<Vec<Chunk>> {
        let pad = DECORATION_PADDING;
        let mut need: BTreeSet<(i32, i32)> = BTreeSet::new();
        for &(cx, cz) in targets {
            for dx in -pad..=pad {
                for dz in -pad..=pad {
                    need.insert((cx + dx, cz + dz));
                }
            }
        }
        let progress = std::env::var_os("QEXED_PROGRESS").is_some();
        let dim_meta = self
            .features
            .meta
            .dimension_data(&self.preset, &self.dimension)
            .cloned();
        let mut order: Vec<(i32, i32)> = targets.to_vec();
        order.sort_by_key(|&(cx, cz)| (cz, cx));
        order.dedup();
        let multi = dim_meta.is_some() && order.len() > 1;
        let cpus = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1);
        let mut all: HashMap<(i32, i32), Chunk> = HashMap::new();
        if multi {
            // 邻域地形互不依赖且逐块确定，按 worker 并行生成，避免大批量时的串行瓶颈。
            let data = self.data;
            let parsed = &self.parsed;
            let seed = self.seed;
            let preset = Arc::new(self.preset.clone());
            let dimension = Arc::new(self.dimension.clone());
            let need_vec: Vec<(i32, i32)> = need.into_iter().collect();
            let terrain_workers = cpus.min(16).min(need_vec.len()).max(1);
            let terrain_chunk_size = need_vec.len().div_ceil(terrain_workers);
            let terrain_results: Vec<WorldResult<Vec<((i32, i32), Chunk)>>> =
                std::thread::scope(|scope| {
                    let handles: Vec<_> = need_vec
                        .chunks(terrain_chunk_size)
                        .map(|group| {
                            let preset = Arc::clone(&preset);
                            let dimension = Arc::clone(&dimension);
                            scope.spawn(move || {
                                let mut world = World::new_terrain_only(
                                    data, parsed, seed, &preset, &dimension,
                                )?;
                                let mut out = Vec::with_capacity(group.len());
                                for &key in group {
                                    if progress {
                                        log::info!("terrain ({},{})", key.0, key.1);
                                    }
                                    let c = world.generate_chunk(key.0, key.1)?;
                                    out.push((key, c));
                                }
                                Ok(out)
                            })
                        })
                        .collect();
                    handles
                        .into_iter()
                        .map(|h| h.join().expect("worker panicked"))
                        .collect()
                });
            for r in terrain_results {
                for (key, c) in r? {
                    all.insert(key, c);
                }
            }
        } else {
            // 邻域地形只生成一次，目标重叠时直接复用缓存块。
            for &(cx, cz) in &need {
                if progress {
                    log::info!("terrain ({cx},{cz})");
                }
                let c = self.generate_terrain_chunk(cx, cz)?;
                all.insert((cx, cz), c);
            }
        }
        if let Some(dim_meta) = dim_meta {
            let features = &self.features;
            let data = self.data;
            let seed = self.seed;
            let meta = DecorationMeta {
                min_y: self.generator.chunk_min_y,
                height: self.generator.chunk_height,
                sea_level: self.generator.sea_level(),
                gen_min_y: self.generator.settings.noise_settings.min_y,
                gen_height: self.generator.settings.noise_settings.height,
            };
            let terrain = Arc::new(all);
            // 通用跨区块完整性不变量：每个目标都在自身严格 5x5 隔离窗口内执行
            // 完整 25 个 origin 装饰，与单目标生成逐字节一致，任何跨区块特征都不会被切割。
            let jobs: Vec<DecorationJob> = order
                .iter()
                .map(|&key| DecorationJob {
                    targets: vec![key],
                    bounds: (key.0 - pad, key.1 - pad, key.0 + pad, key.1 + pad),
                })
                .collect();
            let job_workers = cpus.min(jobs.len()).max(1);
            let job_size = jobs.len().div_ceil(job_workers);
            let results: Vec<WorldResult<Vec<Chunk>>> = std::thread::scope(|scope| {
                let handles: Vec<_> = jobs
                    .chunks(job_size)
                    .map(|group| {
                        let terrain = Arc::clone(&terrain);
                        let dim_meta = &dim_meta;
                        let meta = &meta;
                        scope.spawn(move || {
                            let mut structures = StructureSystem::with_seed(data, seed, (0, 0))?;
                            let mut out =
                                Vec::with_capacity(group.iter().map(|j| j.targets.len()).sum());
                            for job in group {
                                out.extend(decorate_job(
                                    data,
                                    &mut structures,
                                    &terrain,
                                    job,
                                    features,
                                    dim_meta,
                                    meta,
                                    seed,
                                    progress,
                                )?);
                            }
                            Ok(out)
                        })
                    })
                    .collect();
                handles
                    .into_iter()
                    .map(|h| h.join().expect("worker panicked"))
                    .collect()
            });
            let mut decorated: HashMap<(i32, i32), Chunk> = HashMap::new();
            for r in results {
                for c in r? {
                    decorated.insert((c.chunk_x, c.chunk_z), c);
                }
            }
            let mut out = Vec::with_capacity(targets.len());
            for &(cx, cz) in targets {
                let mut c = decorated.remove(&(cx, cz)).ok_or_else(|| {
                    WorldError::Data(format!("missing generated chunk ({cx},{cz})"))
                })?;
                if let Some(hook) = &self.hook {
                    hook.on_chunk_decorated(cx, cz, &mut c)?;
                }
                out.push(c);
            }
            return Ok(out);
        }
        let mut out = Vec::with_capacity(targets.len());
        for &(cx, cz) in targets {
            let mut c = all
                .remove(&(cx, cz))
                .ok_or_else(|| WorldError::Data(format!("missing generated chunk ({cx},{cz})")))?;
            if let Some(hook) = &self.hook {
                hook.on_chunk_decorated(cx, cz, &mut c)?;
            }
            out.push(c);
        }
        Ok(out)
    }
}
struct DecorationMeta {
    min_y: i32,
    height: i32,
    sea_level: i32,
    gen_min_y: i32,
    gen_height: i32,
}
struct DecorationJob {
    /// Target chunk coordinates owned by this job.
    targets: Vec<(i32, i32)>,
    /// Job read/write window bounds (target bounds expanded by `pad`).
    bounds: (i32, i32, i32, i32),
}

/// Runs all decoration steps for one origin inside `region`.
fn decorate_isolated_origin(
    region: &mut Region<'_>,
    features: &FeatureRegistry,
    dim_meta: &DimensionFeatureData,
    structures: &mut impl FnMut(&mut Region<'_>, &mut WorldgenRandom, i64, i32),
    origin: (i32, i32),
) {
    let ctx = OriginContext::new(region, dim_meta, origin, false);
    let mut random = WorldgenRandom::xoroshiro(0);
    random.set_decoration_seed(region.seed, ctx.origin[0], ctx.origin[2]);
    for step_index in 0..generation_step_count(dim_meta) {
        structures(region, &mut random, ctx.decoration_seed, step_index as i32);
        if step_index < dim_meta.steps.len() {
            ctx.run_step(region, features, dim_meta, &mut random, step_index, None);
        }
    }
}

/// Decorates one target inside its own strict 5x5 isolated window. Every origin
/// in the target's 5x5 neighborhood runs in the target's own `Region`, so batch
/// output is canonical-NBT byte-identical to `generate_chunks(&[target])` for
/// *all* features (trees, leaf litter, vegetation, ores, caves, structures) and
/// no cross-chunk feature can be clipped or lost.
#[allow(clippy::too_many_arguments)]
fn decorate_job(
    data: &VanillaData,
    structures: &mut StructureSystem,
    terrain: &HashMap<(i32, i32), Chunk>,
    job: &DecorationJob,
    features: &FeatureRegistry,
    dim_meta: &DimensionFeatureData,
    meta: &DecorationMeta,
    seed: i64,
    progress: bool,
) -> WorldResult<Vec<Chunk>> {
    let pad = DECORATION_PADDING;
    let (min_x, min_z, max_x, max_z) = job.bounds;
    let mut region = Region::new(
        data,
        job.targets[0],
        pad,
        meta.min_y,
        meta.height,
        meta.sea_level,
        seed,
        meta.gen_min_y,
        meta.gen_height,
        WorldgenRandom::xoroshiro(0),
    );
    region.set_write_bounds(min_x, min_z, max_x, max_z);
    for cx in min_x..=max_x {
        for cz in min_z..=max_z {
            if let Some(c) = terrain.get(&(cx, cz)) {
                region.chunks.insert((cx, cz), clone_chunk(c));
            }
        }
    }
    let mut structure_error: Option<WorldError> = None;
    {
        let mut decorate_structures = |region: &mut Region<'_>,
                                       random: &mut WorldgenRandom,
                                       decoration_seed: i64,
                                       step_index: i32| {
            if structure_error.is_none()
                && let Err(e) = structure::generate_structures_for_chunk(
                    structures,
                    region,
                    random,
                    decoration_seed,
                    step_index,
                    &dim_meta.structure_sets,
                )
            {
                structure_error = Some(e);
            }
        };
        for &target in &job.targets {
            let (tx, tz) = target;
            let bounds = (tx - pad, tz - pad, tx + pad, tz + pad);
            region.center = (tx, tz);
            region.set_write_bounds(bounds.0, bounds.1, bounds.2, bounds.3);
            for dx in -pad..=pad {
                for dz in -pad..=pad {
                    if progress {
                        log::info!("decorate ({},{})", tx + dx, tz + dz);
                    }
                    decorate_isolated_origin(
                        &mut region,
                        features,
                        dim_meta,
                        &mut decorate_structures,
                        (tx + dx, tz + dz),
                    );
                }
            }
        }
    }
    if let Some(e) = structure_error {
        return Err(e);
    }
    let mut out = Vec::with_capacity(job.targets.len());
    for &key in &job.targets {
        let c = region.chunks.remove(&key).ok_or_else(|| {
            WorldError::Data(format!("missing decorated chunk ({},{})", key.0, key.1))
        })?;
        out.push(c);
    }
    Ok(out)
}

/// 复制纯地形块，供每个装饰窗口使用（`Chunk` 不实现 `Clone`）。
fn clone_chunk(c: &Chunk) -> Chunk {
    Chunk {
        chunk_x: c.chunk_x,
        chunk_z: c.chunk_z,
        min_y: c.min_y,
        height: c.height,
        sections: c.sections.clone(),
        biome_palette: c.biome_palette.clone(),
        biome_cells: c.biome_cells.clone(),
        heightmaps: c.heightmaps.clone(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    use crate::noise::random::WorldgenRandom;

    use crate::structure::placement::{Placement, load_structure_sets, select_structure};

    /// 真实地形路径下，`generate_chunks` 会通过装饰回调放置结构方块。
    #[test]
    fn generate_chunks_places_structures_on_real_terrain() {
        let data = VanillaData::bundled().unwrap();
        let parsed = ParsedDensityFunctions::load(&data).unwrap();
        // seed=2579 在区块 (0,0) 生成平原村庄，且原版地形为平原。
        let seed = 2579i64;
        let villages = data
            .require_raw("structure_set", "minecraft:villages")
            .unwrap();
        let placement = match Placement::parse(villages.get("placement").unwrap()).unwrap() {
            Placement::RandomSpread(p) => p,
            _ => panic!("villages must use random-spread placement"),
        };
        assert_eq!(placement.potential_structure_chunk(seed, 0, 0), (0, 0));
        let sets = load_structure_sets(&data).unwrap();
        let mut rng = WorldgenRandom::legacy(0);
        rng.set_large_feature_seed(seed, 0, 0);
        assert_eq!(
            select_structure(&sets["minecraft:villages"].structures, &mut rng),
            Some("minecraft:village_plains")
        );
        let mut world = World::new(&data, &parsed, seed, "normal", "overworld").unwrap();
        let terrain = world.generate_chunk(0, 0).unwrap();
        assert!(
            terrain
                .biome_palette
                .iter()
                .any(|b| b == "minecraft:plains")
        );
        let decorated = world.generate_chunks(&[(0, 0)]).unwrap();
        let wood = data.blocks.require_default("minecraft:oak_planks");
        let count_planks = |c: &Chunk| -> usize {
            c.sections
                .iter()
                .flat_map(|section| section.iter())
                .filter(|&&state| state == wood)
                .count()
        };
        assert_eq!(
            count_planks(&terrain),
            0,
            "terrain-only should have no planks"
        );
        assert!(
            count_planks(&decorated[0]) > 0,
            "generate_chunks should place village planks on real terrain"
        );
    }
}
