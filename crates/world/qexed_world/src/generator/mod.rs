//! Core world generation pipeline (26.4.1 `NoiseBasedChunkGenerator` + `NoiseChunk`).

pub mod aquifer;
pub mod biome;
pub mod carver;
pub mod climate;
pub mod flat;
pub mod noise_chunk;
pub mod settings;

use std::sync::Arc;

use crate::data::VanillaData;
use crate::density::{
    CompileContext, ParsedDensityFunctions, Sampler, SamplerContext, VerticalAnchors,
};
use crate::error::WorldResult;
use crate::volume::DensityVolume;

pub use aquifer::Aquifer;
pub use biome::BiomeSource;
pub use climate::ClimateSampler;
pub use flat::FlatSettings;
pub use noise_chunk::{NoiseChunk, NoiseColumn};
pub use settings::{NoiseGeneratorSettings, NoiseSettings, load_noise_settings};

pub struct WorldGenerator<'a> {
    pub data: &'a VanillaData,
    pub seed: i64,
    pub settings: NoiseGeneratorSettings,
    /// Present when the world preset's generator is `minecraft:flat`.
    pub flat: Option<FlatSettings>,
    /// Chunk/level height derived from the dimension type
    /// (`LevelHeightAccessor`: `min_y`, `height`).
    pub chunk_min_y: i32,
    pub chunk_height: i32,
    pub biome_source: BiomeSource,
    common_carver_biome: Option<String>,
    pub compile: CompileContext<'a>,
    final_density: Arc<dyn Sampler>,
    aquifer_samplers: Option<[Arc<dyn Sampler>; 6]>,
    pub climate: ClimateSampler,
    aquifer_random: crate::noise::random::PositionalRandomFactory,
    water_state_id: u32,
    lava_state_id: u32,
}

impl<'a> WorldGenerator<'a> {
    pub fn new(
        data: &'a VanillaData,
        parsed: &ParsedDensityFunctions,
        seed: i64,
        preset: &str,
        dimension: &str,
    ) -> WorldResult<Self> {
        let preset_id = if preset.contains(':') {
            preset.to_string()
        } else {
            format!("minecraft:{preset}")
        };
        let dimension_id = if dimension.contains(':') {
            dimension.to_string()
        } else {
            format!("minecraft:{dimension}")
        };
        let preset_json = data.require_raw("world_preset", &preset_id)?;
        let dimension_json = preset_json
            .get("dimensions")
            .and_then(|d| d.get(&dimension_id))
            .ok_or_else(|| {
                crate::error::WorldError::Data(format!(
                    "{preset_id}: missing dimension {dimension_id}"
                ))
            })?;
        let generator_json = dimension_json.get("generator").ok_or_else(|| {
            crate::error::WorldError::Data(format!("{dimension_id}: missing generator"))
        })?;
        let settings_id = generator_json
            .get("settings")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("minecraft:overworld");
        let generator_type = generator_json
            .get("type")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("minecraft:noise");
        let (flat, raw_settings) = if generator_type == "minecraft:flat" {
            let flat = FlatSettings::from_generator_json(data, generator_json)?;
            // FlatLevelSource.getSeaLevel() = -63; noise settings are unused for
            // flat terrain but provide the compile/climate scaffolding fields.
            let mut s = load_noise_settings(data, parsed, "minecraft:overworld")?;
            s.sea_level = -63;
            (Some(flat), s)
        } else {
            let s = load_noise_settings(data, parsed, settings_id)?;
            (None, s)
        };
        // Vanilla clamps the dimension's noise settings to the chunk height
        // accessor (`NoiseSettings.clampToHeightAccessor`), and the chunk
        // itself is sized by the dimension type (`chunkMinY`, `chunkHeight`).
        let (chunk_min_y, chunk_height) = dimension_height(data, &preset_id, &dimension_id);
        let settings = clamp_settings_to_height(raw_settings, chunk_min_y, chunk_height);
        let biome_source = if let Some(flat) = &flat {
            BiomeSource::Fixed(flat.biome.clone())
        } else {
            BiomeSource::from_world_preset(data, &preset_id, &dimension_id)?
        };
        // If every possible biome has the same ordered list, resolving the
        // climate of all 17x17 source chunks cannot change the carving mask.
        let possible = biome_source.possible_biomes();
        let carvers = |id: &str| data.raw("biome", id).and_then(|v| v.get("carvers"));
        let common_carver_biome = possible.first().filter(|first| {
            let list = carvers(first);
            possible.iter().all(|id| id.starts_with("minecraft:") && carvers(id) == list)
        }).cloned();
        let vertical = VerticalAnchors {
            min_y: settings.noise_settings.min_y,
            height: settings.noise_settings.height,
            sea_level: settings.sea_level,
        };
        let mut compile = CompileContext::new(data, seed, settings.legacy_random_source, vertical);
        let final_density = compile.compile(&settings.noise_router.final_density)?;
        let mut c = |df: &Arc<crate::density::Df>| compile.compile(df);
        let climate = ClimateSampler {
            temperature: c(&settings.noise_router.temperature)?,
            humidity: c(&settings.noise_router.vegetation)?,
            continentalness: c(&settings.noise_router.continents)?,
            erosion: c(&settings.noise_router.erosion)?,
            depth: c(&settings.noise_router.depth)?,
            weirdness: c(&settings.noise_router.ridges)?,
        };
        let aquifer_samplers = match &settings.aquifers {
            Some(aq) => Some([
                c(&aq.barrier)?,
                c(&aq.fluid_level_floodedness)?,
                c(&aq.fluid_level_spread)?,
                c(&aq.lava)?,
                c(&aq.exclusion)?,
                c(&aq.surface_level)?,
            ]),
            None => None,
        };
        let aquifer_random = compile.get_or_create_random_factory("minecraft:aquifer");
        let water_state_id = data.blocks.require_default("minecraft:water");
        let lava_state_id = data.blocks.require_default("minecraft:lava");
        Ok(Self {
            data,
            seed,
            settings,
            flat,
            chunk_min_y,
            chunk_height,
            biome_source,
            common_carver_biome,
            compile,
            final_density,
            aquifer_samplers,
            climate,
            aquifer_random,
            water_state_id,
            lava_state_id,
        })
    }

    pub fn sea_level(&self) -> i32 {
        self.settings.sea_level
    }

    pub fn noise_settings(&self) -> NoiseSettings {
        self.settings.noise_settings
    }

    pub fn build_noise_chunk(
        &mut self,
        chunk_x: i32,
        chunk_z: i32,
        ctx: &mut SamplerContext,
    ) -> WorldResult<NoiseChunk> {
        let ns = self.settings.noise_settings;
        let volume = DensityVolume::new(16, ns.height, 16, chunk_x << 4, ns.min_y, chunk_z << 4);
        let picker = self.settings.global_fluid_picker();
        let aquifer = match &self.aquifer_samplers {
            Some(s) => Aquifer::new(
                s[0].clone(),
                s[1].clone(),
                s[2].clone(),
                s[3].clone(),
                s[4].clone(),
                s[5].clone(),
                self.aquifer_random.clone(),
                &volume,
                picker,
                self.water_state_id,
                self.lava_state_id,
                ctx,
            ),
            None => Aquifer::disabled(picker, self.water_state_id, self.lava_state_id),
        };
        Ok(NoiseChunk::new(volume, &self.final_density, aquifer, ctx))
    }

    pub fn build_carving_mask(
        &mut self,
        chunk_x: i32,
        chunk_z: i32,
        ctx: &mut SamplerContext,
    ) -> WorldResult<Option<carver::CarvingMask>> {
        // Vanilla `VerticalAnchor.Context.forWorldGeneration`:
        // minY = max(level.minY, generator.minY),
        // height = min(level.height, generator.genDepth).
        let ns = self.settings.noise_settings;
        let min_y = self.chunk_min_y.max(ns.min_y);
        let height = self.chunk_height.min(ns.height);
        let anchor_ctx = carver::VerticalAnchorContext {
            min_y,
            height,
            sea_level: self.settings.sea_level,
        };
        let biome_source = &self.biome_source;
        let climate = &self.climate;
        carver::generate_carving_mask(
            self.data,
            self.seed,
            chunk_x,
            chunk_z,
            &anchor_ctx,
            min_y,
            height,
            |sx, sz| self.common_carver_biome.clone().unwrap_or_else(|| {
                biome_source.get_noise_biome(sx << 2, 0, sz << 2, climate, ctx)
            }),
        )
    }
}

/// Resolves the chunk/level height range (`min_y`, `height`) from the
/// dimension type referenced by the world preset.
fn dimension_height(data: &VanillaData, preset_id: &str, dimension_id: &str) -> (i32, i32) {
    let dim_type = data
        .raw("world_preset", preset_id)
        .and_then(|preset| preset.get("dimensions"))
        .and_then(|dims| dims.get(dimension_id))
        .and_then(|dim| dim.get("type"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("minecraft:overworld");
    let raw = data.raw("dimension_type", dim_type);
    let min_y = raw
        .and_then(|v| v.get("min_y"))
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(-64) as i32;
    let height = raw
        .and_then(|v| v.get("height"))
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(384) as i32;
    (min_y, height)
}

/// Mirrors `NoiseSettings.clampToHeightAccessor`.
fn clamp_settings_to_height(
    mut settings: NoiseGeneratorSettings,
    chunk_min_y: i32,
    chunk_height: i32,
) -> NoiseGeneratorSettings {
    let new_min_y = settings.noise_settings.min_y.max(chunk_min_y);
    let new_height = (settings.noise_settings.min_y + settings.noise_settings.height)
        .min(chunk_min_y + chunk_height)
        - new_min_y;
    settings.noise_settings = NoiseSettings {
        min_y: new_min_y,
        height: new_height.max(0),
    };
    settings
}
