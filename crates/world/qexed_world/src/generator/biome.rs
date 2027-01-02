//! Biome sources: `multi_noise`, `the_end`, `fixed`, `checkerboard`.

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::data::VanillaData;
use crate::density::SamplerContext;
use crate::error::{WorldError, WorldResult};
use crate::generator::climate::{
    ClimateSampler, Parameter, ParameterList, ParameterPoint, TargetPoint, quantize_coord,
};
use crate::volume::DensityVolume;

pub enum BiomeSource {
    MultiNoise { params: ParameterList<String> },
    TheEnd,
    Fixed(String),
}

impl BiomeSource {
    /// Batch the six climate channels on a quart lattice (Y contiguous). The
    /// caller supplies one extra sample on each face for Voronoi selection.
    pub(crate) fn fill_quarts(
        &self,
        volume: &DensityVolume,
        climate: &ClimateSampler,
        ctx: &mut SamplerContext,
        mut emit: impl FnMut(&str),
    ) {
        if let Self::MultiNoise { params } = self {
            let channels = [
                &climate.temperature,
                &climate.humidity,
                &climate.continentalness,
                &climate.erosion,
                &climate.depth,
                &climate.weirdness,
            ]
            .map(|s| {
                let mut values = vec![0.0; volume.size()];
                s.sample_volume(ctx, &mut values, volume);
                values
            });
            let height = volume.stride_z();
            let mut column = Vec::with_capacity(height);
            for start in (0..volume.size()).step_by(height) {
                column.clear();
                for i in start..start + height {
                    let [
                        temperature,
                        humidity,
                        continentalness,
                        erosion,
                        depth,
                        weirdness,
                    ] = channels.each_ref().map(|c| quantize_coord(c[i]));
                    column.push(TargetPoint {
                        temperature,
                        humidity,
                        continentalness,
                        erosion,
                        depth,
                        weirdness,
                    });
                }
                params.resolve_column(&column, |name| emit(name));
            }
        } else {
            for x in 0..volume.size_x {
                for z in 0..volume.size_z {
                    for y in 0..volume.size_y {
                        emit(&self.get_noise_biome(
                            volume.block_x(x) >> 2,
                            volume.block_y(y) >> 2,
                            volume.block_z(z) >> 2,
                            climate,
                            ctx,
                        ));
                    }
                }
            }
        }
    }

    /// Loads the biome source for a dimension from a `world_preset` JSON.
    pub fn from_world_preset(
        data: &VanillaData,
        preset: &str,
        dimension: &str,
    ) -> WorldResult<Self> {
        let preset_id = if preset.contains(':') {
            preset.to_string()
        } else {
            format!("minecraft:{preset}")
        };
        let world =
            data.raw("world_preset", &preset_id)
                .ok_or_else(|| WorldError::UnknownEntry {
                    kind: "world_preset".into(),
                    id: preset_id.clone(),
                })?;
        let dim_id = if dimension.contains(':') {
            dimension.to_string()
        } else {
            format!("minecraft:{dimension}")
        };
        let dim = world
            .get("dimensions")
            .and_then(|d| d.get(&dim_id))
            .ok_or_else(|| WorldError::Data(format!("{preset_id}: missing dimension {dim_id}")))?;
        Self::from_generator_json(
            data,
            dim.get("generator")
                .ok_or_else(|| WorldError::Data("missing generator".into()))?,
        )
    }

    pub fn from_generator_json(data: &VanillaData, generator: &Value) -> WorldResult<Self> {
        let source = generator
            .get("biome_source")
            .ok_or_else(|| WorldError::Data("generator missing biome_source".into()))?;
        let ty = source.get("type").and_then(Value::as_str).unwrap_or("");
        match ty {
            "minecraft:multi_noise" => {
                let preset = source
                    .get("preset")
                    .and_then(Value::as_str)
                    .ok_or_else(|| WorldError::Data("multi_noise missing preset".into()))?;
                let name = preset.strip_prefix("minecraft:").unwrap_or(preset);
                let list_id = format!("minecraft:{name}_biomes");
                let raw = data
                    .raw("multi_noise_biome_source_parameter_list", &list_id)
                    .ok_or_else(|| WorldError::UnknownEntry {
                        kind: "multi_noise_biome_source_parameter_list".into(),
                        id: list_id.clone(),
                    })?;
                let biomes = raw
                    .get("biomes")
                    .and_then(Value::as_array)
                    .ok_or_else(|| WorldError::Data(format!("{list_id}: missing biomes array")))?;
                let mut entries = Vec::with_capacity(biomes.len());
                for entry in biomes {
                    let p = entry
                        .get("parameters")
                        .ok_or_else(|| WorldError::Data("missing parameters".into()))?;
                    let biome = entry
                        .get("biome")
                        .and_then(Value::as_str)
                        .ok_or_else(|| WorldError::Data("missing biome".into()))?
                        .to_string();
                    let pp = ParameterPoint {
                        temperature: parse_param(p, "temperature")?,
                        humidity: parse_param(p, "humidity")?,
                        continentalness: parse_param(p, "continentalness")?,
                        erosion: parse_param(p, "erosion")?,
                        depth: parse_param(p, "depth")?,
                        weirdness: parse_param(p, "weirdness")?,
                        offset: quantize_coord(
                            p.get("offset").and_then(Value::as_f64).unwrap_or(0.0) as f32,
                        ),
                    };
                    entries.push((pp, biome));
                }
                Ok(Self::MultiNoise {
                    params: ParameterList::new(entries),
                })
            }
            "minecraft:the_end" => Ok(Self::TheEnd),
            "minecraft:fixed" => Ok(Self::Fixed(
                source
                    .get("biome")
                    .and_then(Value::as_str)
                    .unwrap_or("minecraft:plains")
                    .to_string(),
            )),
            other => Err(WorldError::Unsupported(format!("biome_source {other}"))),
        }
    }

    pub fn get_noise_biome(
        &self,
        quart_x: i32,
        quart_y: i32,
        quart_z: i32,
        climate: &ClimateSampler,
        ctx: &mut SamplerContext,
    ) -> String {
        match self {
            BiomeSource::MultiNoise { params } => {
                let target = climate.sample(ctx, quart_x, quart_y, quart_z);
                params.find_value(&target).clone()
            }
            BiomeSource::Fixed(biome) => biome.clone(),
            BiomeSource::TheEnd => {
                let block_x = quart_x << 2;
                let block_y = quart_y << 2;
                let block_z = quart_z << 2;
                let chunk_x = block_x >> 4;
                let chunk_z = block_z >> 4;
                if (chunk_x as i64) * (chunk_x as i64) + (chunk_z as i64) * (chunk_z as i64) <= 4096
                {
                    "minecraft:the_end".into()
                } else {
                    let weird_x = (chunk_x * 2 + 1) * 8;
                    let weird_z = (chunk_z * 2 + 1) * 8;
                    let h = climate.erosion.sample_value(ctx, weird_x, block_y, weird_z) as f64;
                    if h > 0.25 {
                        "minecraft:end_highlands".into()
                    } else if h >= -0.0625 {
                        "minecraft:end_midlands".into()
                    } else if h < -0.21875 {
                        "minecraft:small_end_islands".into()
                    } else {
                        "minecraft:end_barrens".into()
                    }
                }
            }
        }
    }

    /// Resolves the final block-coordinate biome using vanilla's 26.4.1
    /// `BiomeManager` Voronoi zoom over the quart-resolution noise biomes.
    pub fn get_biome_at_block(
        &self,
        block_x: i32,
        block_y: i32,
        block_z: i32,
        biome_zoom_seed: i64,
        climate: &ClimateSampler,
        ctx: &mut SamplerContext,
    ) -> String {
        // A section range wide enough that no real block Y is clamped.
        self.get_biome_at_block_clamped(
            block_x,
            block_y,
            block_z,
            biome_zoom_seed,
            -(i32::MAX / 16),
            i32::MAX / 4,
            climate,
            ctx,
        )
    }

    /// Same as [`Self::get_noise_biome`] but clamps the quart Y to the
    /// chunk's biome storage range, mirroring vanilla 26.4.1
    /// `NoiseBiomeChunk.getNoiseBiome` for `CachedChunkBiomeResolver`:
    /// `minQuartY = (minSectionY << 2) - 1`, `ySize = sectionsCount * 4 + 2`,
    /// `clampedQuartY = clamp(quartY - minQuartY, 0, ySize - 1)`.
    #[allow(clippy::too_many_arguments)]
    pub fn get_noise_biome_clamped(
        &self,
        quart_x: i32,
        quart_y: i32,
        quart_z: i32,
        chunk_min_section_y: i32,
        chunk_sections: i32,
        climate: &ClimateSampler,
        ctx: &mut SamplerContext,
    ) -> String {
        let min_quart_y = (chunk_min_section_y << 2) - 1;
        let y_size = chunk_sections * 4 + 2;
        let clamped = (quart_y - min_quart_y).clamp(0, y_size - 1);
        self.get_noise_biome(quart_x, min_quart_y + clamped, quart_z, climate, ctx)
    }

    /// 26.4.1 `BiomeManager.getNoiseBiomeAtQuart` 的 Voronoi 缩放：
    /// 返回给定方块坐标对应的 quart 坐标（步长 4 格）。
    pub fn quart_at_block(
        block_x: i32,
        block_y: i32,
        block_z: i32,
        biome_zoom_seed: i64,
    ) -> (i32, i32, i32) {
        let abs_x = block_x - 2;
        let abs_y = block_y - 2;
        let abs_z = block_z - 2;
        let parent_x = abs_x >> 2;
        let parent_y = abs_y >> 2;
        let parent_z = abs_z >> 2;
        let fract_x = (abs_x & 3) as f64 / 4.0;
        let fract_y = (abs_y & 3) as f64 / 4.0;
        let fract_z = (abs_z & 3) as f64 / 4.0;

        let mut best_i = 0;
        let mut best_distance = f64::INFINITY;
        for i in 0..8 {
            let x_even = i & 4 == 0;
            let y_even = i & 2 == 0;
            let z_even = i & 1 == 0;
            let qx = if x_even { parent_x } else { parent_x + 1 };
            let qy = if y_even { parent_y } else { parent_y + 1 };
            let qz = if z_even { parent_z } else { parent_z + 1 };
            let dx = if x_even { fract_x } else { fract_x - 1.0 };
            let dy = if y_even { fract_y } else { fract_y - 1.0 };
            let dz = if z_even { fract_z } else { fract_z - 1.0 };
            let distance = biome_fiddled_distance(biome_zoom_seed, qx, qy, qz, dx, dy, dz);
            if best_distance > distance {
                best_i = i;
                best_distance = distance;
            }
        }

        (
            if best_i & 4 == 0 {
                parent_x
            } else {
                parent_x + 1
            },
            if best_i & 2 == 0 {
                parent_y
            } else {
                parent_y + 1
            },
            if best_i & 1 == 0 {
                parent_z
            } else {
                parent_z + 1
            },
        )
    }

    /// Variant of [`Self::get_biome_at_block`] that applies the
    /// `NoiseBiomeChunk` quart Y clamp using the chunk's section range.
    #[allow(clippy::too_many_arguments)]
    pub fn get_biome_at_block_clamped(
        &self,
        block_x: i32,
        block_y: i32,
        block_z: i32,
        biome_zoom_seed: i64,
        chunk_min_section_y: i32,
        chunk_sections: i32,
        climate: &ClimateSampler,
        ctx: &mut SamplerContext,
    ) -> String {
        let (qx, qy, qz) = Self::quart_at_block(block_x, block_y, block_z, biome_zoom_seed);
        self.get_noise_biome_clamped(
            qx,
            qy,
            qz,
            chunk_min_section_y,
            chunk_sections,
            climate,
            ctx,
        )
    }

    pub fn possible_biomes(&self) -> Vec<String> {
        match self {
            BiomeSource::MultiNoise { params } => {
                let mut seen = std::collections::BTreeSet::new();
                for (_, b) in params.entries() {
                    seen.insert(b.clone());
                }
                seen.into_iter().collect()
            }
            BiomeSource::Fixed(b) => vec![b.clone()],
            BiomeSource::TheEnd => vec![
                "minecraft:the_end".into(),
                "minecraft:end_highlands".into(),
                "minecraft:end_midlands".into(),
                "minecraft:small_end_islands".into(),
                "minecraft:end_barrens".into(),
            ],
        }
    }
}

/// `BiomeManager.obfuscateSeed`: Guava `sha256().hashLong(seed).asLong()`.
pub fn biome_zoom_seed(seed: i64) -> i64 {
    let digest = Sha256::digest(seed.to_le_bytes());
    i64::from_le_bytes(digest[..8].try_into().unwrap())
}

fn biome_fiddled_distance(
    seed: i64,
    quart_x: i32,
    quart_y: i32,
    quart_z: i32,
    distance_x: f64,
    distance_y: f64,
    distance_z: f64,
) -> f64 {
    let [fiddle_x, fiddle_y, fiddle_z] = biome_fiddle(seed, quart_x, quart_y, quart_z);
    (distance_z + fiddle_z).powi(2)
        + (distance_y + fiddle_y).powi(2)
        + (distance_x + fiddle_x).powi(2)
}

pub(crate) fn biome_fiddle(seed: i64, quart_x: i32, quart_y: i32, quart_z: i32) -> [f64; 3] {
    let mut fiddle_seed = seed;
    for coord in [quart_x, quart_y, quart_z, quart_x, quart_y, quart_z] {
        fiddle_seed = linear_congruential_next(fiddle_seed, coord as i64);
    }
    let fiddle_x = get_fiddle(fiddle_seed);
    fiddle_seed = linear_congruential_next(fiddle_seed, seed);
    let fiddle_y = get_fiddle(fiddle_seed);
    fiddle_seed = linear_congruential_next(fiddle_seed, seed);
    let fiddle_z = get_fiddle(fiddle_seed);
    [fiddle_x, fiddle_y, fiddle_z]
}

#[inline]
fn linear_congruential_next(seed: i64, value: i64) -> i64 {
    seed.wrapping_mul(
        seed.wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407),
    )
    .wrapping_add(value)
}

#[inline]
fn get_fiddle(seed: i64) -> f64 {
    let uniform = ((seed >> 24).rem_euclid(1024)) as f64 / 1024.0;
    (uniform - 0.5) * 0.9
}

fn parse_param(p: &Value, key: &str) -> WorldResult<Parameter> {
    let v = p
        .get(key)
        .ok_or_else(|| WorldError::Data(format!("climate parameter missing {key}")))?;
    if let Some(f) = v.as_f64() {
        return Ok(Parameter::from_f32(f as f32, f as f32));
    }
    let arr = v
        .as_array()
        .ok_or_else(|| WorldError::Data(format!("bad climate parameter {key}: {v}")))?;
    let min = arr.first().and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let max = arr.get(1).and_then(Value::as_f64).unwrap_or(min as f64) as f32;
    Ok(Parameter::from_f32(min, max))
}
