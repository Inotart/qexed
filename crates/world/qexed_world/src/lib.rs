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
//! pipeline: terrain for each target plus its 3x3 neighborhood, then biome
//! feature decoration (trees, vegetation, ores, etc.) and returns the targets.
//! Flat-world generation is available through `generator::flat`. Structure
//! placement and other version-specific surface extensions are not part of
//! the generator pipeline yet.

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
pub mod volume;

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

pub use hooks::{ChunkGenerationHook, NoopChunkGenerationHook};

use crate::chunk::Chunk;
use crate::data::VanillaData;
use crate::decoration::features::FeatureRegistry;
use crate::decoration::pipeline::apply_biome_decoration;
use crate::decoration::region::Region;
use crate::density::ParsedDensityFunctions;
use crate::error::WorldResult;
use crate::generator::WorldGenerator;
use crate::material::{CompiledRule, MaterialSystem, compile_rule, load_rule};
use crate::noise::random::WorldgenRandom;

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
    pub hook: Option<Arc<dyn ChunkGenerationHook>>,
}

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

    /// Generates a set of chunks with the full pipeline (terrain for the
    /// targets and their 3x3 neighborhood, then FEATURES for every target).
    /// Returns the target chunks in the order requested.
    pub fn generate_chunks(&mut self, targets: &[(i32, i32)]) -> WorldResult<Vec<Chunk>> {
        let mut need: BTreeSet<(i32, i32)> = BTreeSet::new();
        for &(cx, cz) in targets {
            for dx in -1..=1i32 {
                for dz in -1..=1i32 {
                    need.insert((cx + dx, cz + dz));
                }
            }
        }
        let progress = std::env::var_os("QEXED_PROGRESS").is_some();
        let mut all: HashMap<(i32, i32), Chunk> = HashMap::new();
        for &(cx, cz) in &need {
            if progress {
                eprintln!("terrain ({cx},{cz})");
            }
            let c = self.generate_terrain_chunk(cx, cz)?;
            all.insert((cx, cz), c);
        }
        let dim_meta = self
            .features
            .meta
            .dimension_data(&self.preset, &self.dimension)
            .cloned();
        if let Some(dim_meta) = dim_meta {
            let mut order: Vec<(i32, i32)> = targets.to_vec();
            order.sort_by_key(|&(cx, cz)| (cz, cx));
            order.dedup();
            let min_y = self.generator.chunk_min_y;
            let height = self.generator.chunk_height;
            let sea_level = self.generator.sea_level();
            let gen_min_y = self.generator.settings.noise_settings.min_y;
            let gen_height = self.generator.settings.noise_settings.height;
            for &(cx, cz) in &order {
                if progress {
                    eprintln!("decorate ({cx},{cz})");
                }
                let mut region = Region::new(
                    self.data,
                    (cx, cz),
                    1,
                    min_y,
                    height,
                    sea_level,
                    self.seed,
                    gen_min_y,
                    gen_height,
                    WorldgenRandom::xoroshiro(0),
                );
                for dx in -1..=1i32 {
                    for dz in -1..=1i32 {
                        let key = (cx + dx, cz + dz);
                        if let Some(c) = all.remove(&key) {
                            region.chunks.insert(key, c);
                        }
                    }
                }
                let features = &self.features;
                apply_biome_decoration(&mut region, features, &dim_meta, |_, _, _, _| {});
                for (k, c) in region.chunks {
                    all.insert(k, c);
                }
            }
        }
        let mut out = Vec::with_capacity(targets.len());
        for &(cx, cz) in targets {
            let mut c = all.remove(&(cx, cz)).ok_or_else(|| {
                crate::error::WorldError::Data(format!("missing generated chunk ({cx},{cz})"))
            })?;
            if let Some(hook) = &self.hook {
                hook.on_chunk_decorated(cx, cz, &mut c)?;
            }
            out.push(c);
        }
        Ok(out)
    }
}
