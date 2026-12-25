//! `NoiseGeneratorSettings`, `NoiseSettings`, `NoiseRouter`, `Aquifer.Config`.

use std::sync::Arc;

use serde_json::Value;

use crate::data::VanillaData;
use crate::density::{Df, ParsedDensityFunctions};
use crate::error::{WorldError, WorldResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoiseSettings {
    pub min_y: i32,
    pub height: i32,
}

impl NoiseSettings {
    pub fn max_y(&self) -> i32 {
        self.min_y + self.height - 1
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FluidStatus {
    pub fluid_level: i32,
    /// Block state id of the fluid (`0` = air).
    pub fluid_type: u32,
}

impl FluidStatus {
    /// `FluidStatus.at(blockY)` -> `Some(fluid_type)` if `blockY < fluid_level`, else `None`.
    #[inline]
    pub fn at(&self, block_y: i32) -> Option<u32> {
        if block_y < self.fluid_level && self.fluid_type != 0 {
            Some(self.fluid_type)
        } else {
            None
        }
    }
}

/// Inline representation of the default overworld fluid picker:
/// `y < threshold` selects lava, otherwise sea fluid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlobalFluidPicker {
    pub lava: FluidStatus,
    pub sea: FluidStatus,
    pub threshold: i32,
    pub max_fluid_level: i32,
}

impl GlobalFluidPicker {
    #[inline]
    pub fn new(lava: FluidStatus, sea: FluidStatus) -> Self {
        Self {
            lava,
            sea,
            threshold: lava.fluid_level.min(sea.fluid_level),
            max_fluid_level: lava.fluid_level.max(sea.fluid_level),
        }
    }

    #[inline]
    pub fn pick(&self, y: i32) -> FluidStatus {
        if y < self.threshold {
            self.lava
        } else {
            self.sea
        }
    }
}

#[derive(Debug, Clone)]
pub struct AquiferConfig {
    pub barrier: Arc<Df>,
    pub fluid_level_floodedness: Arc<Df>,
    pub fluid_level_spread: Arc<Df>,
    pub lava: Arc<Df>,
    pub exclusion: Arc<Df>,
    pub surface_level: Arc<Df>,
}

#[derive(Debug, Clone)]
pub struct NoiseRouter {
    pub temperature: Arc<Df>,
    pub vegetation: Arc<Df>,
    pub continents: Arc<Df>,
    pub erosion: Arc<Df>,
    pub depth: Arc<Df>,
    pub ridges: Arc<Df>,
    pub chunk_surface_level: Arc<Df>,
    pub final_density: Arc<Df>,
}

#[derive(Debug, Clone)]
pub struct NoiseGeneratorSettings {
    pub noise_settings: NoiseSettings,
    pub default_fluid: u32,
    pub noise_router: NoiseRouter,
    pub material_rule: String,
    pub sea_level: i32,
    pub aquifers: Option<AquiferConfig>,
    pub legacy_random_source: bool,
    pub lava_state: u32,
}

impl NoiseGeneratorSettings {
    pub fn global_fluid_picker(&self) -> GlobalFluidPicker {
        GlobalFluidPicker::new(
            FluidStatus {
                fluid_level: -54,
                fluid_type: self.lava_state,
            },
            FluidStatus {
                fluid_level: self.sea_level,
                fluid_type: self.default_fluid,
            },
        )
    }

    /// Returns the vanilla global fluid picker (`NoiseBasedChunkGenerator.createFluidPicker`).
    pub fn fluid_picker(&self) -> Box<dyn Fn(i32, i32, i32) -> FluidStatus> {
        let picker = self.global_fluid_picker();
        Box::new(move |_x, y, _z| picker.pick(y))
    }
}

/// Loads `noise_settings/<id>` (e.g. `overworld`, `nether`, `end`).
pub fn load_noise_settings(
    data: &VanillaData,
    parsed: &ParsedDensityFunctions,
    id: &str,
) -> WorldResult<NoiseGeneratorSettings> {
    let full_id = if id.contains(':') {
        id.to_string()
    } else {
        format!("minecraft:{id}")
    };
    let raw = data
        .raw("noise_settings", &full_id)
        .ok_or_else(|| WorldError::UnknownEntry {
            kind: "noise_settings".into(),
            id: full_id.clone(),
        })?;

    let noise = raw
        .get("noise")
        .ok_or_else(|| WorldError::Data("noise_settings: missing noise".into()))?;
    let min_y = noise
        .get("min_y")
        .and_then(Value::as_i64)
        .ok_or_else(|| WorldError::Data("noise_settings: missing min_y".into()))?
        as i32;
    let height = noise
        .get("height")
        .and_then(Value::as_i64)
        .ok_or_else(|| WorldError::Data("noise_settings: missing height".into()))?
        as i32;
    let sea_level = raw.get("sea_level").and_then(Value::as_i64).unwrap_or(63) as i32;
    let legacy_random_source = raw
        .get("legacy_random_source")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let default_fluid_name = raw
        .get("default_fluid")
        .and_then(Value::as_str)
        .unwrap_or("minecraft:water");
    let default_fluid = data.blocks.require_default(default_fluid_name);
    let material_rule = raw
        .get("material_rule")
        .and_then(Value::as_str)
        .ok_or_else(|| WorldError::Data(format!("{full_id}: missing material_rule")))?
        .to_string();

    let router = raw
        .get("noise_router")
        .ok_or_else(|| WorldError::Data(format!("{full_id}: missing noise_router")))?;
    let df = |key: &str| -> WorldResult<Arc<Df>> {
        let v = router
            .get(key)
            .ok_or_else(|| WorldError::Data(format!("{full_id}: noise_router missing {key}")))?;
        parsed.parse_value(data, v)
    };
    let noise_router = NoiseRouter {
        temperature: df("temperature")?,
        vegetation: df("vegetation")?,
        continents: df("continents")?,
        erosion: df("erosion")?,
        depth: df("depth")?,
        ridges: df("ridges")?,
        chunk_surface_level: df("chunk_surface_level")?,
        final_density: df("final_density")?,
    };

    let aquifers = match raw.get("aquifers") {
        Some(Value::Object(_)) => {
            let aq = raw.get("aquifers").unwrap();
            let a = |key: &str| -> WorldResult<Arc<Df>> {
                let v = aq.get(key).ok_or_else(|| {
                    WorldError::Data(format!("{full_id}: aquifers missing {key}"))
                })?;
                parsed.parse_value(data, v)
            };
            Some(AquiferConfig {
                barrier: a("barrier")?,
                fluid_level_floodedness: a("fluid_level_floodedness")?,
                fluid_level_spread: a("fluid_level_spread")?,
                lava: a("lava")?,
                exclusion: a("exclusion")?,
                surface_level: a("surface_level")?,
            })
        }
        _ => None,
    };

    Ok(NoiseGeneratorSettings {
        noise_settings: NoiseSettings { min_y, height },
        default_fluid,
        noise_router,
        material_rule,
        sea_level,
        aquifers,
        legacy_random_source,
        lava_state: data.blocks.require_default("minecraft:lava"),
    })
}
