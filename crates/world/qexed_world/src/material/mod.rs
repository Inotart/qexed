//! Port of vanilla 26.4.1 material rules / conditions / `MaterialSystem` /
//! `MaterialRuleContext`.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::Value;

use crate::chunk::Chunk;
use crate::data::VanillaData;
use crate::density::sampler::OreVeinDensity;
use crate::density::{
    CompileContext, Df, GradientCoord, ParsedDensityFunctions, Sampler, SamplerContext,
    parse_gradient_coord,
};
use crate::error::{WorldError, WorldResult};
use crate::generator::aquifer::SOLID;
use crate::generator::carver::CarvingMask;
use crate::generator::noise_chunk::NoiseColumn;
use crate::math;
use crate::noise::perlin::Noise;
use crate::noise::random::{PositionalRandomFactory, RandomSource};
use crate::noise::simplex::SimplexNoise;

const SURFACE_DEPTH_OFFSET: i32 = 8;

// ---------------------------------------------------------------------------
// MaterialSystem
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
struct BiomeClimate {
    base_temperature: f32,
    frozen_modifier: bool,
}

struct SurfaceExtensions {
    badlands_pillar_noise: Arc<dyn Noise>,
    badlands_pillar_roof_noise: Arc<dyn Noise>,
    badlands_surface_noise: Arc<dyn Noise>,
    iceberg_pillar_noise: Arc<dyn Noise>,
    iceberg_pillar_roof_noise: Arc<dyn Noise>,
    iceberg_surface_noise: Arc<dyn Noise>,
}

impl SurfaceExtensions {
    fn new(compile: &mut CompileContext) -> WorldResult<Self> {
        Ok(Self {
            badlands_pillar_noise: compile.create_noise_sampler("minecraft:badlands_pillar")?,
            badlands_pillar_roof_noise: compile
                .create_noise_sampler("minecraft:badlands_pillar_roof")?,
            badlands_surface_noise: compile.create_noise_sampler("minecraft:badlands_surface")?,
            iceberg_pillar_noise: compile.create_noise_sampler("minecraft:iceberg_pillar")?,
            iceberg_pillar_roof_noise: compile
                .create_noise_sampler("minecraft:iceberg_pillar_roof")?,
            iceberg_surface_noise: compile.create_noise_sampler("minecraft:iceberg_surface")?,
        })
    }

    fn extend_eroded_badlands(
        &self,
        column: &mut NoiseColumn,
        block_x: i32,
        block_z: i32,
        water_id: u32,
    ) {
        let surface_noise = self
            .badlands_surface_noise
            .get(block_x as f64, 0.0, block_z as f64) as f64;
        let pillar_noise =
            self.badlands_pillar_noise
                .get(block_x as f64 * 0.2, 0.0, block_z as f64 * 0.2);
        let pillar_buffer = (surface_noise * 8.25)
            .abs()
            .min((pillar_noise * 15.0f32) as f64);
        if pillar_buffer <= 0.0 {
            return;
        }
        let pillar_floor =
            (self
                .badlands_pillar_roof_noise
                .get(block_x as f64 * 0.75, 0.0, block_z as f64 * 0.75) as f64
                * 1.5)
                .abs();
        let extension_top =
            64.0 + (pillar_buffer * pillar_buffer * 2.5).min((pillar_floor * 50.0).ceil() + 24.0);
        let start_y = (extension_top.floor() as i32).min(column.max_block_y());
        if column.top_block_y() + 1 > start_y {
            return;
        }
        for y in (column.min_block_y..=start_y).rev() {
            let block = column.get_block_for_index(y - column.min_block_y);
            if block == SOLID {
                break;
            }
            if block == Some(water_id) {
                return;
            }
        }
        for y in (column.min_block_y..=start_y).rev() {
            if !column.is_empty(y) {
                break;
            }
            column.set_solid(y);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn extend_frozen_ocean(
        &self,
        system: &MaterialSystem,
        chunk: &mut Chunk,
        local_x: usize,
        local_z: usize,
        block_x: i32,
        block_z: i32,
        biome_id: &str,
        initial_height: i32,
        min_surface_level: i32,
        carving_mask: Option<&CarvingMask>,
        air_id: u32,
        water_id: u32,
        snow_block_id: u32,
        packed_ice_id: u32,
    ) {
        let surface_noise = self
            .iceberg_surface_noise
            .get(block_x as f64, 0.0, block_z as f64) as f64;
        let pillar_noise =
            self.iceberg_pillar_noise
                .get(block_x as f64 * 1.28, 0.0, block_z as f64 * 1.28);
        let iceberg = (surface_noise * 8.25)
            .abs()
            .min((pillar_noise * 15.0f32) as f64);
        if iceberg <= 1.8 {
            return;
        }
        let iceberg_roof =
            (self
                .iceberg_pillar_roof_noise
                .get(block_x as f64 * 1.17, 0.0, block_z as f64 * 1.17) as f64
                * 1.5)
                .abs();
        let mut top = (iceberg * iceberg * 1.2).min((iceberg_roof * 40.0).ceil() + 14.0);
        if system.should_melt_frozen_ocean_iceberg_slightly(biome_id, block_x, block_z) {
            top -= 2.0;
        }
        if top <= 2.0 {
            return;
        }

        // Java `SurfaceExtensions.extendFrozenOcean` narrows these doubles to int
        // before comparing with block Y (`y < (int)extensionTop`, `y > (int)extensionBottom`).
        let extension_bottom = (system.sea_level as f64 - top - 7.0) as i32;
        top += system.sea_level as f64;
        let extension_top = top as i32;
        let mut random = system.noise_random.at(block_x, 0, block_z);
        let max_snow_depth = 2 + random.next_int_bound(4);
        let min_snow_height = system.sea_level + 18 + random.next_int_bound(10);
        let mut snow_depth = 0;
        let start_y = initial_height.max(extension_top + 1);
        for y in (min_surface_level..=start_y).rev() {
            let block = chunk.get_block(local_x, y, local_z);
            let should_freeze_air =
                block == air_id && y < extension_top && random.next_double() > 0.01;
            let should_freeze_water = block == water_id
                && y > extension_bottom
                && y < system.sea_level
                && random.next_double() > 0.15;
            if !should_freeze_air && !should_freeze_water {
                continue;
            }
            let state = if snow_depth <= max_snow_depth && y > min_snow_height {
                snow_depth += 1;
                snow_block_id
            } else {
                packed_ice_id
            };
            if carving_mask.is_none_or(|mask| !mask.is_carved(local_x, y, local_z)) {
                chunk.set_block(local_x, y, local_z, state);
            }
        }
    }
}

pub struct MaterialSystem {
    pub sea_level: i32,
    pub preliminary_surface: Arc<dyn Sampler>,
    clay_bands: Vec<u32>,
    clay_bands_offset: Arc<dyn Noise>,
    surface_noise: Arc<dyn Noise>,
    surface_secondary_noise: Arc<dyn Noise>,
    noise_random: PositionalRandomFactory,
    biome_climates: HashMap<String, BiomeClimate>,
    biome_ids: HashMap<String, u32>,
    temperature_noise: SimplexNoise,
    frozen_temperature_noise: Vec<(SimplexNoise, f64, f32)>,
    biome_info_noise: SimplexNoise,
    surface_extensions: SurfaceExtensions,
}

impl MaterialSystem {
    pub fn new(
        compile: &mut CompileContext,
        data: &VanillaData,
        sea_level: i32,
        preliminary_surface: Arc<dyn Sampler>,
    ) -> WorldResult<Self> {
        // Java: `MaterialSystem` receives `randomState.random` directly (the root
        // PositionalRandomFactory).
        let noise_random = compile.root_positional_factory();
        let clay_bands_offset = compile.create_noise_sampler("minecraft:clay_bands_offset")?;
        let surface_noise = compile.create_noise_sampler("minecraft:surface")?;
        let surface_secondary_noise =
            compile.create_noise_sampler("minecraft:surface_secondary")?;
        let mut bands_random = noise_random.from_hash_of("minecraft:clay_bands");
        let clay_bands = generate_bands(data, &mut bands_random);
        let (biome_climates, biome_ids) = load_biome_climates(data);

        // These biome temperature noises are static vanilla noises initialized
        // from fixed LegacyRandomSource seeds, not the world seed.
        let mut temperature_random = RandomSource::legacy(1234);
        let temperature_noise = SimplexNoise::new(&mut temperature_random, true);
        let mut frozen_random = RandomSource::legacy(3456);
        let frozen_noise_parameters: [(f64, f32); 3] =
            [(1.0, 0.14285715), (0.5, 0.2857143), (0.25, 0.5714286)];
        let frozen_temperature_noise = frozen_noise_parameters
            .into_iter()
            .map(|(frequency, amplitude)| {
                (
                    SimplexNoise::new(&mut frozen_random, true),
                    frequency,
                    amplitude,
                )
            })
            .collect();
        let mut biome_info_random = RandomSource::legacy(2345);
        let biome_info_noise = SimplexNoise::new(&mut biome_info_random, true);
        let surface_extensions = SurfaceExtensions::new(compile)?;
        Ok(Self {
            sea_level,
            preliminary_surface,
            clay_bands,
            clay_bands_offset,
            surface_noise,
            surface_secondary_noise,
            noise_random,
            biome_climates,
            biome_ids,
            temperature_noise,
            frozen_temperature_noise,
            biome_info_noise,
            surface_extensions,
        })
    }

    pub fn get_surface_depth(&self, block_x: i32, block_z: i32) -> i32 {
        let noise = self.surface_noise.get(block_x as f64, 0.0, block_z as f64) as f64;
        let extra = self.noise_random.at(block_x, 0, block_z).next_double() * 0.25;
        (noise * 2.75 + 3.0 + extra) as i32
    }

    /// Numeric biome id used by compiled biome conditions; `u32::MAX` when the
    /// name is not in the biome registry (conditions then fall back to strings).
    pub fn biome_numeric_id(&self, biome: &str) -> u32 {
        self.biome_ids.get(biome).copied().unwrap_or(u32::MAX)
    }

    pub fn get_surface_secondary(&self, block_x: i32, block_z: i32) -> f64 {
        self.surface_secondary_noise
            .get(block_x as f64, 0.0, block_z as f64) as f64
    }

    /// 26.4.1 `Biome.getHeightAdjustedTemperature`, including the optional
    /// frozen-ocean patch modifier. Returns `None` for unknown biome ids.
    pub fn temperature_at(&self, biome_id: &str, x: i32, y: i32, z: i32) -> Option<f32> {
        let climate = *self.biome_climates.get(biome_id)?;
        let mut temperature = climate.base_temperature;
        if climate.frozen_modifier {
            let large_variation = self.frozen_temperature_noise.iter().fold(
                0.0f32,
                |value, (noise, frequency, amplitude)| {
                    value
                        + *amplitude
                            * noise.get2(x as f64 * 0.05 * frequency, z as f64 * 0.05 * frequency)
                },
            ) * 7.0f32;
            let edge_variation = self.biome_info_noise.get2(x as f64 * 0.2, z as f64 * 0.2);
            let ice_patches = large_variation as f64 + edge_variation as f64;
            if ice_patches < 0.3
                && self.biome_info_noise.get2(x as f64 * 0.09, z as f64 * 0.09) < 0.8
            {
                temperature = 0.2f32;
            }
        }

        let snow_level = self.sea_level + 17;
        if y > snow_level {
            // Java performs the coordinate division and all height adjustment
            // arithmetic as f32 before widening the noise coordinates.
            let temperature_x = (x as f32 / 8.0f32) as f64;
            let temperature_z = (z as f32 / 8.0f32) as f64;
            let variation = self.temperature_noise.get2(temperature_x, temperature_z) * 8.0f32;
            temperature -= (variation + y as f32 - snow_level as f32) * 0.05f32 / 40.0f32;
        }
        Some(temperature)
    }

    /// Vanilla `Biome.coldEnoughToSnow` uses warm-enough-to-rain threshold 0.15F.
    pub fn cold_enough_to_snow(&self, biome_id: &str, x: i32, y: i32, z: i32) -> bool {
        self.temperature_at(biome_id, x, y, z)
            .is_some_and(|temperature| temperature < 0.15f32)
    }

    /// Vanilla `shouldMeltFrozenOceanIcebergSlightly` threshold.
    pub fn should_melt_frozen_ocean_iceberg_slightly(
        &self,
        biome_id: &str,
        x: i32,
        z: i32,
    ) -> bool {
        self.temperature_at(biome_id, x, self.sea_level, z)
            .is_some_and(|temperature| temperature > 0.1f32)
    }

    pub fn extend_eroded_badlands(
        &self,
        column: &mut NoiseColumn,
        block_x: i32,
        block_z: i32,
        water_id: u32,
    ) {
        self.surface_extensions
            .extend_eroded_badlands(column, block_x, block_z, water_id);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn extend_frozen_ocean(
        &self,
        chunk: &mut Chunk,
        local_x: usize,
        local_z: usize,
        block_x: i32,
        block_z: i32,
        biome_id: &str,
        initial_height: i32,
        min_surface_level: i32,
        carving_mask: Option<&CarvingMask>,
        air_id: u32,
        water_id: u32,
        snow_block_id: u32,
        packed_ice_id: u32,
    ) {
        self.surface_extensions.extend_frozen_ocean(
            self,
            chunk,
            local_x,
            local_z,
            block_x,
            block_z,
            biome_id,
            initial_height,
            min_surface_level,
            carving_mask,
            air_id,
            water_id,
            snow_block_id,
            packed_ice_id,
        );
    }

    pub fn get_band(&self, x: i32, y: i32, z: i32) -> u32 {
        let offset =
            (self.clay_bands_offset.get(x as f64, 0.0, z as f64) as f64 * 4.0).round() as i32;
        let len = self.clay_bands.len() as i32;
        // Java `MaterialSystem.getBand`: `clayBands[(y + offset + len) % len]` (truncating `%`).
        // Since y >= -64, offset in [-4, 4], len = 192, the numerator is always positive.
        let idx = (y + offset + len) % len;
        self.clay_bands[idx as usize]
    }
}

fn load_biome_climates(
    data: &VanillaData,
) -> (HashMap<String, BiomeClimate>, HashMap<String, u32>) {
    let mut climates = HashMap::new();
    let mut ids = HashMap::new();
    for (idx, id) in data.ids("biome").into_iter().enumerate() {
        ids.insert(id.to_string(), idx as u32);
        let Some(raw) = data.raw("biome", id) else {
            continue;
        };
        let Some(base_temperature) = raw.get("temperature").and_then(Value::as_f64) else {
            continue;
        };
        let frozen_modifier =
            raw.get("temperature_modifier").and_then(Value::as_str) == Some("frozen");
        climates.insert(
            id.to_string(),
            BiomeClimate {
                base_temperature: base_temperature as f32,
                frozen_modifier,
            },
        );
    }
    (climates, ids)
}

fn generate_bands(data: &VanillaData, random: &mut RandomSource) -> Vec<u32> {
    let terracotta = data.blocks.require_default("minecraft:terracotta");
    let orange = data.blocks.require_default("minecraft:orange_terracotta");
    let yellow = data.blocks.require_default("minecraft:yellow_terracotta");
    let brown = data.blocks.require_default("minecraft:brown_terracotta");
    let red = data.blocks.require_default("minecraft:red_terracotta");
    let white = data.blocks.require_default("minecraft:white_terracotta");
    let light_gray = data
        .blocks
        .require_default("minecraft:light_gray_terracotta");
    let mut bands = vec![terracotta; 192];
    // Java `MaterialSystem.generateBands`: `for (int i = 0; i < bands.length; ++i)`
    // with `i += random.nextInt(5) + 1` inside the body — the for-loop's `++i`
    // adds a further +1 per iteration (effective stride `nextInt(5) + 2`).
    let mut i = 0usize;
    while i < bands.len() {
        i += random.next_int_bound(5) as usize + 1;
        if i < bands.len() {
            bands[i] = orange;
        }
        i += 1;
    }
    make_bands(random, &mut bands, 1, yellow);
    make_bands(random, &mut bands, 2, brown);
    make_bands(random, &mut bands, 1, red);
    let white_count = random.next_int_between_inclusive(9, 15);
    let mut ix = 0;
    let mut start = 0usize;
    while ix < white_count && start < bands.len() {
        bands[start] = white;
        // Java `XoroshiroRandomSource.nextBoolean()` is `(nextLong() & 1L) != 0`,
        // i.e. the LSB of the next long (not its sign bit).
        if start > 1 && (random.next_long() & 1) != 0 {
            bands[start - 1] = light_gray;
        }
        if start + 1 < bands.len() && (random.next_long() & 1) != 0 {
            bands[start + 1] = light_gray;
        }
        start += random.next_int_bound(16) as usize + 4;
        ix += 1;
    }
    bands
}

fn make_bands(random: &mut RandomSource, bands: &mut [u32], base_width: usize, state: u32) {
    let count = random.next_int_between_inclusive(6, 15);
    for _ in 0..count {
        let width = base_width + random.next_int_bound(3) as usize;
        let start = random.next_int_bound(bands.len() as i32) as usize;
        for p in 0..width {
            if start + p < bands.len() {
                bands[start + p] = state;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Runtime context
// ---------------------------------------------------------------------------

pub struct MaterialRuntime<'a> {
    pub system: &'a MaterialSystem,
    pub ctx: &'a mut SamplerContext,
    pub block_x: i32,
    pub block_y: i32,
    pub block_z: i32,
    pub surface_gradient_x: i32,
    pub surface_gradient_z: i32,
    pub surface_depth: i32,
    pub stone_depth_above: i32,
    pub stone_depth_below: i32,
    pub water_height: i32,
    pub biome: &'a str,
    pub biome_id: u32,
    last_update_xz: i64,
    last_update_y: i64,
    surface_secondary: f64,
    last_surface_secondary_xz: i64,
    /// Per-column cache for 2D (`is_3d == false`) noise threshold conditions.
    noise2d_cache: [f32; NOISE2D_CACHE],
    noise2d_valid: u64,
    /// Minimum surface level for the current (x, z) column, sampled once per column.
    pub min_surface_level_y: i32,
}

const NOISE2D_CACHE: usize = 64;

impl<'a> MaterialRuntime<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        system: &'a MaterialSystem,
        ctx: &'a mut SamplerContext,
        block_x: i32,
        block_z: i32,
        surface_gradient_x: i32,
        surface_gradient_z: i32,
        biome: &'a str,
        biome_id: u32,
    ) -> Self {
        let surface_depth = system.get_surface_depth(block_x, block_z);
        let preliminary = system
            .preliminary_surface
            .sample_value(ctx, block_x, 0, block_z);
        let min_surface_level_y = math::floor_f(preliminary) + surface_depth - SURFACE_DEPTH_OFFSET;
        Self {
            system,
            ctx,
            block_x,
            block_y: 0,
            block_z,
            surface_gradient_x,
            surface_gradient_z,
            surface_depth,
            stone_depth_above: 0,
            stone_depth_below: 0,
            water_height: i32::MIN,
            biome,
            biome_id,
            last_update_xz: 0,
            last_update_y: 0,
            surface_secondary: 0.0,
            last_surface_secondary_xz: -1,
            noise2d_cache: [0.0; NOISE2D_CACHE],
            noise2d_valid: 0,
            min_surface_level_y,
        }
    }

    #[inline]
    pub fn update_xz(&mut self, block_x: i32, block_z: i32, gx: i32, gz: i32) {
        self.last_update_xz += 1;
        self.last_update_y += 1;
        self.block_x = block_x;
        self.block_z = block_z;
        self.surface_gradient_x = gx;
        self.surface_gradient_z = gz;
        self.surface_depth = self.system.get_surface_depth(block_x, block_z);
        let preliminary = self
            .system
            .preliminary_surface
            .sample_value(self.ctx, block_x, 0, block_z);
        self.min_surface_level_y =
            math::floor_f(preliminary) + self.surface_depth - SURFACE_DEPTH_OFFSET;
        self.noise2d_valid = 0;
    }

    #[inline]
    pub fn update_y(
        &mut self,
        stone_depth_above: i32,
        stone_depth_below: i32,
        water_height: i32,
        block_y: i32,
    ) {
        self.last_update_y += 1;
        self.block_y = block_y;
        self.water_height = water_height;
        self.stone_depth_below = stone_depth_below;
        self.stone_depth_above = stone_depth_above;
    }

    pub fn get_surface_secondary(&mut self) -> f64 {
        if self.last_surface_secondary_xz != self.last_update_xz {
            self.last_surface_secondary_xz = self.last_update_xz;
            self.surface_secondary = self
                .system
                .get_surface_secondary(self.block_x, self.block_z);
        }
        self.surface_secondary
    }

    #[inline]
    pub fn get_min_surface_level(&self) -> i32 {
        self.min_surface_level_y
    }
}

// ---------------------------------------------------------------------------
// AST
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub enum Condition {
    Biome(Vec<String>),
    NoiseThreshold {
        noise: String,
        min_threshold: f64,
        max_threshold: f64,
        is_3d: bool,
    },
    VerticalGradient {
        random_name: String,
        true_at_and_below: GradientCoord,
        false_at_and_above: GradientCoord,
    },
    YAbove {
        anchor: GradientCoord,
        surface_depth_multiplier: i32,
        add_stone_depth: bool,
    },
    Water {
        offset: i32,
        surface_depth_multiplier: i32,
        add_stone_depth: bool,
    },
    Temperature,
    Steep,
    Not(Box<Condition>),
    Hole,
    AbovePreliminarySurface,
    StoneDepth {
        offset: i32,
        add_surface_depth: bool,
        secondary_depth_range: i32,
        surface_type: CaveSurface,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaveSurface {
    Floor,
    Ceiling,
}

#[derive(Debug, Clone)]
pub enum MaterialRule {
    Block(u32),
    Bandlands,
    Sequence(Vec<MaterialRule>),
    Condition(Condition, Box<MaterialRule>),
    OreVein {
        ore_block: u32,
        raw_ore_block: u32,
        filler_block: u32,
        raw_ore_chance: f32,
        density: Arc<Df>,
        richness: Arc<Df>,
        filler_gap: Arc<Df>,
    },
}

// ---------------------------------------------------------------------------
// Parser
// ---------------------------------------------------------------------------

fn full_id(id: &str) -> String {
    if id.contains(':') {
        id.to_string()
    } else {
        format!("minecraft:{id}")
    }
}

pub fn load_rule(
    data: &VanillaData,
    parsed: &ParsedDensityFunctions,
    id: &str,
) -> WorldResult<MaterialRule> {
    let full = full_id(id);
    let raw = data
        .raw("material_rule", &full)
        .ok_or_else(|| WorldError::UnknownEntry {
            kind: "material_rule".into(),
            id: full.clone(),
        })?;
    parse_rule(data, parsed, raw)
}

fn parse_rule(
    data: &VanillaData,
    parsed: &ParsedDensityFunctions,
    v: &Value,
) -> WorldResult<MaterialRule> {
    if let Some(s) = v.as_str() {
        return load_rule(data, parsed, s);
    }
    let obj = v
        .as_object()
        .ok_or_else(|| WorldError::Data(format!("bad material rule: {v}")))?;
    let ty = obj
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("")
        .replace("minecraft:", "");
    match ty.as_str() {
        "block" => {
            let name = obj
                .get("result_state")
                .and_then(Value::as_str)
                .ok_or_else(|| WorldError::Data("block rule missing result_state".into()))?;
            Ok(MaterialRule::Block(parse_block_state(data, name)?))
        }
        "bandlands" => Ok(MaterialRule::Bandlands),
        "sequence" => {
            let arr = obj
                .get("sequence")
                .and_then(Value::as_array)
                .ok_or_else(|| WorldError::Data("sequence rule missing sequence".into()))?;
            let mut rules = Vec::with_capacity(arr.len());
            for item in arr {
                rules.push(parse_rule(data, parsed, item)?);
            }
            Ok(MaterialRule::Sequence(rules))
        }
        "condition" => {
            let cond = parse_condition(
                data,
                parsed,
                obj.get("if_true")
                    .ok_or_else(|| WorldError::Data("condition missing if_true".into()))?,
            )?;
            let then = parse_rule(
                data,
                parsed,
                obj.get("then_run")
                    .ok_or_else(|| WorldError::Data("condition missing then_run".into()))?,
            )?;
            Ok(MaterialRule::Condition(cond, Box::new(then)))
        }
        "ore_vein" => Ok(MaterialRule::OreVein {
            ore_block: parse_block_state_str(data, obj, "ore_block")?,
            raw_ore_block: parse_block_state_str(data, obj, "raw_ore_block")?,
            filler_block: parse_block_state_str(data, obj, "filler_block")?,
            raw_ore_chance: obj
                .get("raw_ore_chance")
                .and_then(Value::as_f64)
                .unwrap_or(0.02) as f32,
            density: parsed.parse_value(
                data,
                obj.get("density")
                    .ok_or_else(|| WorldError::Data("ore_vein missing density".into()))?,
            )?,
            richness: parsed.parse_value(
                data,
                obj.get("richness")
                    .ok_or_else(|| WorldError::Data("ore_vein missing richness".into()))?,
            )?,
            filler_gap: parsed.parse_value(
                data,
                obj.get("filler_gap")
                    .ok_or_else(|| WorldError::Data("ore_vein missing filler_gap".into()))?,
            )?,
        }),
        other => Err(WorldError::Unsupported(format!("material rule `{other}`"))),
    }
}

fn parse_block_state(data: &VanillaData, s: &str) -> WorldResult<u32> {
    Ok(data.blocks.state_from_string(s).unwrap_or_else(|| {
        let (name, _) = split_state(s);
        data.blocks.require_default(name)
    }))
}

fn parse_block_state_str(
    data: &VanillaData,
    obj: &serde_json::Map<String, Value>,
    key: &str,
) -> WorldResult<u32> {
    let v = obj
        .get(key)
        .ok_or_else(|| WorldError::Data(format!("missing {key}")))?;
    match v {
        Value::String(s) => parse_block_state(data, s),
        Value::Object(o) => {
            let name = o
                .get("Name")
                .and_then(Value::as_str)
                .unwrap_or("minecraft:stone");
            let props: Vec<(String, String)> = o
                .get("Properties")
                .and_then(Value::as_object)
                .map(|m| {
                    m.iter()
                        .map(|(k, val)| (k.clone(), val.as_str().unwrap_or("").to_string()))
                        .collect()
                })
                .unwrap_or_default();
            let refs: Vec<(&str, &str)> = props
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect();
            Ok(data
                .blocks
                .state(name, &refs)
                .unwrap_or_else(|| data.blocks.require_default(name)))
        }
        _ => Err(WorldError::Data(format!("bad block state {key}: {v}"))),
    }
}

fn split_state(s: &str) -> (&str, Vec<(String, String)>) {
    if let Some(br) = s.find('[') {
        let name = &s[..br];
        let inside = s[br + 1..].trim_end_matches(']');
        let props = inside
            .split(',')
            .filter(|p| !p.is_empty())
            .map(|p| {
                let mut it = p.splitn(2, '=');
                (
                    it.next().unwrap_or("").to_string(),
                    it.next().unwrap_or("").to_string(),
                )
            })
            .collect();
        (name, props)
    } else {
        (s, Vec::new())
    }
}

fn parse_condition(
    data: &VanillaData,
    parsed: &ParsedDensityFunctions,
    v: &Value,
) -> WorldResult<Condition> {
    if let Some(s) = v.as_str() {
        return parse_condition(
            data,
            parsed,
            data.raw("material_condition", &full_id(s)).ok_or_else(|| {
                WorldError::UnknownEntry {
                    kind: "material_condition".into(),
                    id: s.into(),
                }
            })?,
        );
    }
    let obj = v
        .as_object()
        .ok_or_else(|| WorldError::Data(format!("bad material condition: {v}")))?;
    let ty = obj
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("")
        .replace("minecraft:", "");
    let int = |k: &str| -> i32 { obj.get(k).and_then(Value::as_i64).unwrap_or(0) as i32 };
    let boolean = |k: &str| -> bool { obj.get(k).and_then(Value::as_bool).unwrap_or(false) };
    match ty.as_str() {
        "biome" => {
            let b = obj
                .get("biome_is")
                .ok_or_else(|| WorldError::Data("biome missing biome_is".into()))?;
            let mut list = Vec::new();
            match b {
                Value::String(s) => list.push(full_id(s)),
                Value::Array(arr) => {
                    for x in arr {
                        if let Some(s) = x.as_str() {
                            if let Some(tag) = s.strip_prefix('#') {
                                // `Tags::entries` stores fully qualified `minecraft:<tag>` keys.
                                let tag = full_id(tag);
                                for e in data.biome_tags.entries(&tag) {
                                    list.push(full_id(e));
                                }
                            } else {
                                list.push(full_id(s));
                            }
                        }
                    }
                }
                _ => return Err(WorldError::Data(format!("bad biome_is: {b}"))),
            }
            Ok(Condition::Biome(list))
        }
        "noise_threshold" => {
            let noise = obj
                .get("noise")
                .and_then(Value::as_str)
                .unwrap_or("minecraft:surface")
                .to_string();
            Ok(Condition::NoiseThreshold {
                noise,
                min_threshold: obj
                    .get("min_threshold")
                    .and_then(Value::as_f64)
                    .unwrap_or(-1.0),
                max_threshold: obj
                    .get("max_threshold")
                    .and_then(Value::as_f64)
                    .unwrap_or(1.0),
                is_3d: boolean("is_3d"),
            })
        }
        "vertical_gradient" => Ok(Condition::VerticalGradient {
            random_name: obj
                .get("random_name")
                .and_then(Value::as_str)
                .unwrap_or("minecraft:material")
                .to_string(),
            true_at_and_below: parse_gradient_coord(obj.get("true_at_and_below"))?,
            false_at_and_above: parse_gradient_coord(obj.get("false_at_and_above"))?,
        }),
        "y_above" => Ok(Condition::YAbove {
            anchor: parse_gradient_coord(obj.get("anchor"))?,
            surface_depth_multiplier: int("surface_depth_multiplier"),
            add_stone_depth: boolean("add_stone_depth"),
        }),
        "water" => Ok(Condition::Water {
            offset: int("offset"),
            surface_depth_multiplier: int("surface_depth_multiplier"),
            add_stone_depth: boolean("add_stone_depth"),
        }),
        "temperature" => Ok(Condition::Temperature),
        "steep" => Ok(Condition::Steep),
        "not" => Ok(Condition::Not(Box::new(parse_condition(
            data,
            parsed,
            obj.get("invert")
                .ok_or_else(|| WorldError::Data("not missing invert".into()))?,
        )?))),
        "hole" => Ok(Condition::Hole),
        "above_preliminary_surface" => Ok(Condition::AbovePreliminarySurface),
        "stone_depth" => Ok(Condition::StoneDepth {
            offset: int("offset"),
            add_surface_depth: boolean("add_surface_depth"),
            secondary_depth_range: int("secondary_depth_range"),
            surface_type: if obj.get("surface_type").and_then(Value::as_str) == Some("ceiling") {
                CaveSurface::Ceiling
            } else {
                CaveSurface::Floor
            },
        }),
        other => Err(WorldError::Unsupported(format!(
            "material condition `{other}`"
        ))),
    }
}

// ---------------------------------------------------------------------------
// Compiled evaluator
// ---------------------------------------------------------------------------

/// Compact depth-first program. A failed condition skips its entire subtree;
/// the first successful material still terminates the enclosing sequence.
pub struct CompiledRule {
    program: Vec<CompiledOp>,
    conditions: Vec<CompiledCondition>,
    ores: Vec<OreVeinRuntime>,
}

#[derive(Clone, Copy)]
enum CompiledOp {
    Block(u32),
    Bandlands,
    Condition { cond: u32, destination: u32 },
    OreVein(u32),
}

enum OreDensity {
    Fast(OreVeinDensity),
    Generic(Arc<dyn Sampler>),
}

impl OreDensity {
    #[inline]
    fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        match self {
            OreDensity::Fast(d) => Sampler::sample_value(d, ctx, x, y, z),
            OreDensity::Generic(s) => s.sample_value(ctx, x, y, z),
        }
    }
}

struct OreVeinRuntime {
    ore_block: u32,
    raw_ore_block: u32,
    filler_block: u32,
    raw_ore_chance: f32,
    density: OreDensity,
    richness: Arc<dyn Sampler>,
    filler_gap: Arc<dyn Sampler>,
    y_min: i32,
    y_max: i32,
    /// Static upper bound on positive density outputs (`INFINITY` if unknown).
    max_density: f32,
    random_factory: PositionalRandomFactory,
}

/// Static upper bound on the value returned by `df`, when every possible
/// branch output is a bounded constant (used for ore vein densities whose
/// only positive branch is a literal). Returns `None` when unknown.
fn density_positive_upper_bound(df: &Df) -> Option<f32> {
    match df {
        Df::Constant(v) if !v.is_nan() => Some(*v),
        Df::Clamp { max, .. } if !max.is_nan() => Some(*max),
        Df::RangeChoice {
            when_in_range,
            when_out_of_range,
            ..
        } => {
            let a = density_positive_upper_bound(when_in_range)?;
            let b = density_positive_upper_bound(when_out_of_range)?;
            Some(a.max(b))
        }
        _ => None,
    }
}

pub struct CompiledCondition(CompiledConditionKind);

enum CompiledBiomeSet {
    One(u32),
    /// Biome numeric ids below 128 (vanilla has 68 biomes).
    Bitset {
        lo: u64,
        hi: u64,
    },
    Many(Vec<u32>),
    Names(Vec<String>),
}

enum CompiledConditionKind {
    Biome(CompiledBiomeSet),
    NoiseThreshold {
        noise: Arc<dyn Noise>,
        min_threshold: f64,
        max_threshold: f64,
        is_3d: bool,
        /// Per-column cache slot for 2D noise, or `-1` when uncached.
        cache_slot: i32,
    },
    VerticalGradient {
        true_at_and_below: i32,
        false_at_and_above: i32,
        random_factory: PositionalRandomFactory,
    },
    YAbove {
        anchor_y: i32,
        surface_depth_multiplier: i32,
        add_stone_depth: bool,
    },
    Water {
        offset: i32,
        surface_depth_multiplier: i32,
        add_stone_depth: bool,
    },
    Temperature,
    Steep,
    Not(Box<CompiledCondition>),
    Hole,
    AbovePreliminarySurface,
    StoneDepth {
        offset: i32,
        add_surface_depth: bool,
        secondary_depth_range: i32,
        ceiling: bool,
    },
}

struct RuleBuilder {
    program: Vec<CompiledOp>,
    conditions: Vec<CompiledCondition>,
    ores: Vec<OreVeinRuntime>,
    noise2d_slots: u32,
}

pub fn compile_rule(
    rule: &MaterialRule,
    compile: &mut CompileContext,
    system: &MaterialSystem,
) -> WorldResult<CompiledRule> {
    let mut builder = RuleBuilder {
        program: Vec::new(),
        conditions: Vec::new(),
        ores: Vec::new(),
        noise2d_slots: 0,
    };
    emit_rule(rule, compile, system, &mut builder)?;
    Ok(CompiledRule {
        program: builder.program,
        conditions: builder.conditions,
        ores: builder.ores,
    })
}

fn emit_rule(
    rule: &MaterialRule,
    compile: &mut CompileContext,
    system: &MaterialSystem,
    builder: &mut RuleBuilder,
) -> WorldResult<()> {
    match rule {
        MaterialRule::Block(id) => builder.program.push(CompiledOp::Block(*id)),
        MaterialRule::Bandlands => builder.program.push(CompiledOp::Bandlands),
        MaterialRule::Sequence(rules) => {
            for r in rules {
                emit_rule(r, compile, system, builder)?;
            }
        }
        MaterialRule::Condition(cond, then) => {
            let c = compile_condition(cond, compile, system, &mut builder.noise2d_slots)?;
            let cond_idx = builder.conditions.len() as u32;
            builder.conditions.push(c);
            let branch = builder.program.len();
            builder.program.push(CompiledOp::Condition {
                cond: cond_idx,
                destination: 0,
            });
            emit_rule(then, compile, system, builder)?;
            let next = builder.program.len() as u32;
            if let CompiledOp::Condition { destination, .. } = &mut builder.program[branch] {
                *destination = next;
            }
        }
        MaterialRule::OreVein {
            ore_block,
            raw_ore_block,
            filler_block,
            raw_ore_chance,
            density,
            richness,
            filler_gap,
        } => {
            let max_density = density_positive_upper_bound(density).unwrap_or(f32::INFINITY);
            let (density, y_min, y_max) = match compile.try_compile_ore_density(density)? {
                Some((fast, y_min, y_max)) => (OreDensity::Fast(fast), y_min, y_max),
                None => {
                    let (d, y_min, y_max) = compile.compile_y_range_choice(density)?;
                    (OreDensity::Generic(d), y_min, y_max)
                }
            };
            let ore_idx = builder.ores.len() as u32;
            builder.ores.push(OreVeinRuntime {
                ore_block: *ore_block,
                raw_ore_block: *raw_ore_block,
                filler_block: *filler_block,
                raw_ore_chance: *raw_ore_chance,
                density,
                richness: compile.compile(richness)?,
                filler_gap: compile.compile(filler_gap)?,
                y_min,
                y_max,
                max_density,
                random_factory: compile.get_or_create_random_factory("minecraft:ore"),
            });
            builder.program.push(CompiledOp::OreVein(ore_idx));
        }
    }
    Ok(())
}

fn compile_condition(
    cond: &Condition,
    compile: &mut CompileContext,
    system: &MaterialSystem,
    noise2d_slots: &mut u32,
) -> WorldResult<CompiledCondition> {
    let kind = match cond {
        Condition::Biome(list) => {
            let mut ids = Vec::with_capacity(list.len());
            let mut all = !list.is_empty();
            for name in list {
                match system.biome_ids.get(name) {
                    Some(&id) => ids.push(id),
                    None => {
                        all = false;
                        break;
                    }
                }
            }
            let set = if all {
                if ids.len() == 1 {
                    CompiledBiomeSet::One(ids[0])
                } else {
                    ids.sort_unstable();
                    ids.dedup();
                    if ids.last().is_some_and(|&id| id < 128) {
                        let mut lo = 0u64;
                        let mut hi = 0u64;
                        for &id in &ids {
                            if id < 64 {
                                lo |= 1u64 << id;
                            } else {
                                hi |= 1u64 << (id - 64);
                            }
                        }
                        CompiledBiomeSet::Bitset { lo, hi }
                    } else {
                        CompiledBiomeSet::Many(ids)
                    }
                }
            } else {
                CompiledBiomeSet::Names(list.clone())
            };
            CompiledConditionKind::Biome(set)
        }
        Condition::NoiseThreshold {
            noise,
            min_threshold,
            max_threshold,
            is_3d,
        } => {
            let n = compile.create_noise_sampler(noise)?;
            let cache_slot = if *is_3d {
                -1
            } else if (*noise2d_slots as usize) < NOISE2D_CACHE {
                let slot = *noise2d_slots as i32;
                *noise2d_slots += 1;
                slot
            } else {
                *noise2d_slots += 1;
                -1
            };
            CompiledConditionKind::NoiseThreshold {
                noise: n,
                min_threshold: *min_threshold,
                max_threshold: *max_threshold,
                is_3d: *is_3d,
                cache_slot,
            }
        }
        Condition::VerticalGradient {
            random_name,
            true_at_and_below,
            false_at_and_above,
        } => CompiledConditionKind::VerticalGradient {
            true_at_and_below: compile.vertical.resolve(*true_at_and_below),
            false_at_and_above: compile.vertical.resolve(*false_at_and_above),
            random_factory: compile.get_or_create_random_factory(random_name),
        },
        Condition::YAbove {
            anchor,
            surface_depth_multiplier,
            add_stone_depth,
        } => CompiledConditionKind::YAbove {
            anchor_y: compile.vertical.resolve(*anchor),
            surface_depth_multiplier: *surface_depth_multiplier,
            add_stone_depth: *add_stone_depth,
        },
        Condition::Water {
            offset,
            surface_depth_multiplier,
            add_stone_depth,
        } => CompiledConditionKind::Water {
            offset: *offset,
            surface_depth_multiplier: *surface_depth_multiplier,
            add_stone_depth: *add_stone_depth,
        },
        Condition::Temperature => CompiledConditionKind::Temperature,
        Condition::Steep => CompiledConditionKind::Steep,
        Condition::Not(inner) => CompiledConditionKind::Not(Box::new(compile_condition(
            inner,
            compile,
            system,
            noise2d_slots,
        )?)),
        Condition::Hole => CompiledConditionKind::Hole,
        Condition::AbovePreliminarySurface => CompiledConditionKind::AbovePreliminarySurface,
        Condition::StoneDepth {
            offset,
            add_surface_depth,
            secondary_depth_range,
            surface_type,
        } => CompiledConditionKind::StoneDepth {
            offset: *offset,
            add_surface_depth: *add_surface_depth,
            secondary_depth_range: *secondary_depth_range,
            ceiling: *surface_type == CaveSurface::Ceiling,
        },
    };
    Ok(CompiledCondition(kind))
}

impl CompiledRule {
    /// Returns `Some(block_state_id)` if a rule matched, `None` otherwise.
    #[inline]
    pub fn try_apply(&self, rt: &mut MaterialRuntime) -> Option<u32> {
        self.try_apply_inner(rt)
    }

    #[inline]
    fn apply_ore(ore: &OreVeinRuntime, rt: &mut MaterialRuntime) -> Option<u32> {
        // The positional random is local to this block position, so rolling
        // first is observationally identical while skipping the density
        // evaluation whenever the roll cannot pass.
        let roll = ore
            .random_factory
            .next_float_at(rt.block_x, rt.block_y, rt.block_z);
        if roll > ore.max_density {
            return None;
        }
        let d = ore
            .density
            .sample_value(rt.ctx, rt.block_x, rt.block_y, rt.block_z);
        if d <= 0.0 || roll > d {
            return None;
        }
        let r = ore
            .richness
            .sample_value(rt.ctx, rt.block_x, rt.block_y, rt.block_z);
        let mut random = ore
            .random_factory
            .at_after_one_float(rt.block_x, rt.block_y, rt.block_z);
        if random.next_float() < r {
            let gap = ore
                .filler_gap
                .sample_value(rt.ctx, rt.block_x, rt.block_y, rt.block_z);
            if gap < 0.0 {
                Some(if random.next_float() < ore.raw_ore_chance {
                    ore.raw_ore_block
                } else {
                    ore.ore_block
                })
            } else {
                Some(ore.filler_block)
            }
        } else {
            Some(ore.filler_block)
        }
    }

    fn try_apply_inner(&self, rt: &mut MaterialRuntime) -> Option<u32> {
        let mut pc = 0usize;
        while let Some(&op) = self.program.get(pc) {
            pc += 1;
            match op {
                CompiledOp::Block(id) => return Some(id),
                CompiledOp::Bandlands => {
                    return Some(rt.system.get_band(rt.block_x, rt.block_y, rt.block_z));
                }
                CompiledOp::Condition { cond, destination } => {
                    let ok = self.conditions[cond as usize].test(rt);
                    if !ok {
                        pc = destination as usize;
                    }
                }
                CompiledOp::OreVein(idx) => {
                    let ore = &self.ores[idx as usize];
                    if rt.block_y < ore.y_min || rt.block_y >= ore.y_max {
                        continue;
                    }
                    if let Some(block) = Self::apply_ore(ore, rt) {
                        return Some(block);
                    }
                }
            }
        }
        None
    }
}

impl CompiledCondition {
    #[inline]
    fn test(&self, rt: &mut MaterialRuntime) -> bool {
        self.test_inner(rt)
    }
    fn test_inner(&self, rt: &mut MaterialRuntime) -> bool {
        match &self.0 {
            CompiledConditionKind::Biome(set) => match set {
                CompiledBiomeSet::One(id) => rt.biome_id == *id,
                CompiledBiomeSet::Bitset { lo, hi } => {
                    let id = rt.biome_id;
                    if id < 64 {
                        (*lo >> id) & 1 != 0
                    } else if id < 128 {
                        (*hi >> (id - 64)) & 1 != 0
                    } else {
                        false
                    }
                }
                CompiledBiomeSet::Many(ids) => ids.contains(&rt.biome_id),
                CompiledBiomeSet::Names(names) => names.iter().any(|b| b == rt.biome),
            },
            CompiledConditionKind::NoiseThreshold {
                noise,
                min_threshold,
                max_threshold,
                is_3d,
                cache_slot,
            } => {
                let v = if *is_3d {
                    noise.get(rt.block_x as f64, rt.block_y as f64, rt.block_z as f64)
                } else if *cache_slot >= 0 {
                    let slot = *cache_slot as usize;
                    let bit = 1u64 << slot;
                    if rt.noise2d_valid & bit != 0 {
                        rt.noise2d_cache[slot]
                    } else {
                        let value = noise.get(rt.block_x as f64, 0.0, rt.block_z as f64);
                        rt.noise2d_cache[slot] = value;
                        rt.noise2d_valid |= bit;
                        value
                    }
                } else {
                    noise.get(rt.block_x as f64, 0.0, rt.block_z as f64)
                } as f64;
                v >= *min_threshold && v <= *max_threshold
            }
            CompiledConditionKind::VerticalGradient {
                true_at_and_below,
                false_at_and_above,
                random_factory,
            } => {
                let y = rt.block_y;
                if y <= *true_at_and_below {
                    true
                } else if y >= *false_at_and_above {
                    false
                } else {
                    let probability = map(
                        y as f64,
                        *true_at_and_below as f64,
                        *false_at_and_above as f64,
                        1.0,
                        0.0,
                    );
                    (random_factory.at(rt.block_x, y, rt.block_z).next_float() as f64) < probability
                }
            }
            CompiledConditionKind::YAbove {
                anchor_y,
                surface_depth_multiplier,
                add_stone_depth,
            } => {
                rt.block_y
                    + if *add_stone_depth {
                        rt.stone_depth_above
                    } else {
                        0
                    }
                    >= *anchor_y + rt.surface_depth * *surface_depth_multiplier
            }
            CompiledConditionKind::Water {
                offset,
                surface_depth_multiplier,
                add_stone_depth,
            } => {
                rt.water_height == i32::MIN
                    || rt.block_y
                        + if *add_stone_depth {
                            rt.stone_depth_above
                        } else {
                            0
                        }
                        >= rt.water_height + *offset + rt.surface_depth * *surface_depth_multiplier
            }
            CompiledConditionKind::Temperature => rt
                .system
                .cold_enough_to_snow(rt.biome, rt.block_x, rt.block_y, rt.block_z),
            CompiledConditionKind::Steep => {
                rt.surface_gradient_x <= -4 || rt.surface_gradient_z >= 4
            }
            CompiledConditionKind::Not(inner) => !inner.test(rt),
            CompiledConditionKind::Hole => rt.surface_depth <= 0,
            CompiledConditionKind::AbovePreliminarySurface => {
                rt.block_y >= rt.get_min_surface_level()
            }
            CompiledConditionKind::StoneDepth {
                offset,
                add_surface_depth,
                secondary_depth_range,
                ceiling,
            } => {
                let stone_depth = if *ceiling {
                    rt.stone_depth_below
                } else {
                    rt.stone_depth_above
                };
                let surface_depth = if *add_surface_depth {
                    rt.surface_depth
                } else {
                    0
                };
                let secondary = if *secondary_depth_range == 0 {
                    0
                } else {
                    map(
                        rt.get_surface_secondary(),
                        -1.0,
                        1.0,
                        0.0,
                        *secondary_depth_range as f64,
                    ) as i32
                };
                stone_depth <= 1 + *offset + surface_depth + secondary
            }
        }
    }
}

fn map(value: f64, old_min: f64, old_max: f64, new_min: f64, new_max: f64) -> f64 {
    new_min + (value - old_min) * (new_max - new_min) / (old_max - old_min)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn biome_condition_expands_tags_with_minecraft_namespace() {
        let data = VanillaData::bundled().expect("bundled vanilla data");
        let parsed = ParsedDensityFunctions::load(&data).expect("density functions");
        let cond = parse_condition(
            &data,
            &parsed,
            &json!({
                "type": "minecraft:biome",
                "biome_is": ["#is_mountain", "#minecraft:is_badlands", "minecraft:plains"]
            }),
        )
        .expect("parse biome condition");
        let Condition::Biome(list) = cond else {
            panic!("expected biome condition");
        };
        assert!(list.contains(&"minecraft:stony_peaks".to_string()));
        assert!(list.contains(&"minecraft:badlands".to_string()));
        assert!(list.contains(&"minecraft:plains".to_string()));
    }

    #[test]
    fn condition_string_reference_accepts_missing_namespace() {
        let data = VanillaData::bundled().expect("bundled vanilla data");
        let parsed = ParsedDensityFunctions::load(&data).expect("density functions");
        let cond = parse_condition(&data, &parsed, &json!("on_floor")).expect("parse on_floor");
        assert!(matches!(
            cond,
            Condition::StoneDepth {
                offset: 0,
                add_surface_depth: false,
                secondary_depth_range: 0,
                surface_type: CaveSurface::Floor
            }
        ));
    }

    /// 原版 `MaterialSystem.generateBands` 前 20 项（seed=12345，官方映射字节码探针）。
    #[test]
    fn clay_bands_match_java_26_4_1() {
        let data = VanillaData::bundled().expect("bundled vanilla data");
        let mut root = RandomSource::new(false, 12345);
        let factory = root.fork_positional();
        let mut rng = factory.from_hash_of("minecraft:clay_bands");
        let bands = generate_bands(&data, &mut rng);
        let prefix: Vec<&str> = bands[..20]
            .iter()
            .map(|&id| {
                data.blocks
                    .name(id)
                    .strip_prefix("minecraft:")
                    .unwrap_or("")
            })
            .collect();
        assert_eq!(
            prefix,
            [
                "white_terracotta",
                "red_terracotta",
                "red_terracotta",
                "terracotta",
                "terracotta",
                "orange_terracotta",
                "terracotta",
                "terracotta",
                "terracotta",
                "light_gray_terracotta",
                "white_terracotta",
                "light_gray_terracotta",
                "terracotta",
                "terracotta",
                "terracotta",
                "terracotta",
                "light_gray_terracotta",
                "white_terracotta",
                "light_gray_terracotta",
                "brown_terracotta",
            ]
        );
    }
}
