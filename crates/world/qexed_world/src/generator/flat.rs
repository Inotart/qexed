//! `FlatLevelSource` and `FlatLevelGeneratorSettings` (26.4.1).

use serde_json::Value;

use crate::data::VanillaData;
use crate::error::{WorldError, WorldResult};

/// One entry in `FlatLevelGeneratorSettings.layers` before expansion.
#[derive(Debug, Clone)]
pub struct FlatLayerInfo {
    pub height: i32,
    pub block: u32,
}

/// `FlatLevelGeneratorSettings` from a `generator` of type `minecraft:flat`.
#[derive(Debug, Clone)]
pub struct FlatSettings {
    /// `structure_overrides` (`None` = all structure sets, `Some` = listed structure sets).
    pub structure_overrides: Option<Vec<String>>,
    pub layers_info: Vec<FlatLayerInfo>,
    pub biome: String,
    /// Expanded bottom-to-top block state ids (`FlatLevelGeneratorSettings.getLayers()`).
    pub layers: Vec<u32>,
    pub void_gen: bool,
    pub decoration: bool,
    pub add_lakes: bool,
}

impl FlatSettings {
    pub fn from_generator_json(data: &VanillaData, generator: &Value) -> WorldResult<Self> {
        let raw_settings = generator
            .get("settings")
            .ok_or_else(|| WorldError::Data("flat generator missing settings".into()))?;
        let settings_json = if let Some(s) = raw_settings.as_str() {
            let id = if s.contains(':') {
                s.to_string()
            } else {
                format!("minecraft:{s}")
            };
            let preset = data
                .raw("flat_level_generator_preset", &id)
                .ok_or_else(|| WorldError::UnknownEntry {
                    kind: "flat_level_generator_preset".into(),
                    id: id.clone(),
                })?;
            preset
                .get("settings")
                .ok_or_else(|| WorldError::Data(format!("flat preset {id} missing settings")))?
        } else {
            raw_settings
        };
        Self::from_settings_json(data, settings_json)
    }

    pub fn from_settings_json(data: &VanillaData, s: &Value) -> WorldResult<Self> {
        let biome = s
            .get("biome")
            .and_then(Value::as_str)
            .unwrap_or("minecraft:plains")
            .to_string();
        let biome = if biome.contains(':') {
            biome
        } else {
            format!("minecraft:{biome}")
        };
        let decoration = s.get("features").and_then(Value::as_bool).unwrap_or(false);
        let add_lakes = s.get("lakes").and_then(Value::as_bool).unwrap_or(false);
        let structure_overrides = s.get("structure_overrides").and_then(|v| match v {
            Value::Array(arr) => Some(
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(|id| {
                        if id.contains(':') {
                            id.to_string()
                        } else {
                            format!("minecraft:{id}")
                        }
                    })
                    .collect(),
            ),
            Value::String(id) => Some(vec![if id.contains(':') {
                id.to_string()
            } else {
                format!("minecraft:{id}")
            }]),
            _ => None,
        });

        let mut layers_info = Vec::new();
        if let Some(arr) = s.get("layers").and_then(Value::as_array) {
            for entry in arr {
                let height = entry.get("height").and_then(Value::as_i64).unwrap_or(0) as i32;
                let block_s = entry
                    .get("block")
                    .and_then(Value::as_str)
                    .unwrap_or("minecraft:air");
                let block_name = if block_s.contains(':') {
                    block_s.to_string()
                } else {
                    format!("minecraft:{block_s}")
                };
                let block = data
                    .blocks
                    .state_from_string(&block_name)
                    .unwrap_or_else(|| data.blocks.require_default("minecraft:air"));
                layers_info.push(FlatLayerInfo { height, block });
            }
        }

        let mut layers = Vec::new();
        for l in &layers_info {
            for _ in 0..l.height.max(0) {
                layers.push(l.block);
            }
        }
        let air = data.blocks.require_default("minecraft:air");
        let cave_air = data
            .blocks
            .default_state("minecraft:cave_air")
            .unwrap_or(air);
        let void_air = data
            .blocks
            .default_state("minecraft:void_air")
            .unwrap_or(air);
        let void_gen = layers
            .iter()
            .all(|&b| b == air || b == cave_air || b == void_air);

        Ok(Self {
            structure_overrides,
            layers_info,
            biome,
            layers,
            void_gen,
            decoration,
            add_lakes,
        })
    }

    /// `FlatLevelGeneratorSettings.adjustGenerationSettings(biome)` feature list
    /// (excluding the `FillLayerFeature` entries, which are handled separately via
    /// `fill_layers_inline`).
    pub fn biome_features_enabled_for(&self, biome_id: &str) -> bool {
        (!self.void_gen || biome_id == "minecraft:the_void") && self.decoration
    }

    /// Non-motion-blocking layers become `FillLayerFeature` entries at
    /// `TOP_LAYER_MODIFICATION` (`FlatLevelGeneratorSettings` lines 166-176).
    pub fn non_motion_blocking_layers(&self, data: &VanillaData) -> Vec<(usize, u32)> {
        let mut out = Vec::new();
        for (i, &b) in self.layers.iter().enumerate() {
            let name = data.blocks.name(b);
            let is_motion = data
                .block_tags
                .contains("minecraft:blocks_motion_in_heightmap", name);
            if !is_motion {
                out.push((i, b));
            }
        }
        out
    }
}

/// `FlatLevelSource.buildTerrain` layer fill onto a chunk (`min_y + layer_index`).
pub fn fill_flat_layers(chunk: &mut crate::chunk::Chunk, layers: &[u32]) {
    let count = (chunk.height as usize).min(layers.len());
    for layer_index in 0..count {
        let state = layers[layer_index];
        let y = chunk.min_y + layer_index as i32;
        for z in 0..16usize {
            for x in 0..16usize {
                chunk.set_block(x, y, z, state);
            }
        }
    }
}
