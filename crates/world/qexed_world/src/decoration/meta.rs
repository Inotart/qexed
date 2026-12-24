//! Exported vanilla worldgen metadata (`worldgen_meta/*.json`): ordered
//! structure registry, structure sets, and `FeatureSorter` per-step feature
//! ordering for every world preset/dimension.

use std::collections::HashMap;
use std::path::Path;

use serde_json::Value;

use crate::data::VanillaData;
use crate::decoration::predicates::HolderSet;
use crate::error::{WorldError, WorldResult};

#[derive(Debug, Clone)]
pub struct StructureMeta {
    pub id: String,
    pub step: i32,
    pub step_name: String,
    pub type_name: String,
    pub terrain_adjustment: String,
    pub biomes: HolderSet,
}

#[derive(Debug, Clone)]
pub struct DimensionFeatureData {
    pub possible_biomes: Vec<String>,
    /// For each generation step: placed feature ids in `FeatureSorter` global index order.
    pub steps: Vec<Vec<String>>,
    pub structure_sets: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct WorldgenMeta {
    pub structures: Vec<StructureMeta>,
    pub structure_sets_order: Vec<String>,
    /// preset id -> dimension id -> data
    pub sorter: HashMap<String, HashMap<String, DimensionFeatureData>>,
}

impl WorldgenMeta {
    pub fn load(data: &VanillaData) -> WorldResult<Self> {
        let dir = data
            .root
            .join("data")
            .join("minecraft")
            .join("worldgen_meta");
        Self::load_dir(&dir)
    }

    pub fn load_dir(dir: &Path) -> WorldResult<Self> {
        let read = |name: &str| -> WorldResult<Value> {
            let path = dir.join(name);
            let text = std::fs::read_to_string(&path).map_err(|e| {
                WorldError::Data(format!(
                    "worldgen_meta: cannot read {}: {e}",
                    path.display()
                ))
            })?;
            serde_json::from_str(&text)
                .map_err(|e| WorldError::Data(format!("worldgen_meta {}: {e}", path.display())))
        };
        let structures_raw = read("structures_ordered.json")?;
        let sets_raw = read("structure_sets_ordered.json")?;
        let sorter_raw = read("feature_sorter.json")?;

        let mut structures = Vec::new();
        if let Some(arr) = structures_raw.get("structures").and_then(Value::as_array) {
            for s in arr {
                let id = s
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let biomes_v = s.get("biomes").cloned().unwrap_or(Value::Null);
                let biomes = match biomes_v.get("tag").and_then(Value::as_str) {
                    Some(t) => HolderSet::Tag(t.to_string()),
                    None => match biomes_v.get("values") {
                        Some(v) => HolderSet::from_json(v)?,
                        None => HolderSet::from_json(&biomes_v)?,
                    },
                };
                structures.push(StructureMeta {
                    id,
                    step: s.get("step").and_then(Value::as_i64).unwrap_or(0) as i32,
                    step_name: s
                        .get("step_name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    type_name: s
                        .get("type")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    terrain_adjustment: s
                        .get("terrain_adjustment")
                        .and_then(Value::as_str)
                        .unwrap_or("NONE")
                        .to_string(),
                    biomes,
                });
            }
        }
        let mut structure_sets_order = Vec::new();
        if let Some(arr) = sets_raw.get("structure_sets").and_then(Value::as_array) {
            for s in arr {
                if let Some(id) = s.as_str() {
                    structure_sets_order.push(id.to_string());
                }
            }
        }
        let mut sorter = HashMap::new();
        if let Some(presets) = sorter_raw.get("presets").and_then(Value::as_object) {
            for (preset, dims) in presets {
                let mut dim_map = HashMap::new();
                if let Some(dims) = dims.as_object() {
                    for (dim, d) in dims {
                        let possible_biomes = d
                            .get("possible_biomes")
                            .and_then(Value::as_array)
                            .map(|a| {
                                a.iter()
                                    .filter_map(Value::as_str)
                                    .map(str::to_string)
                                    .collect()
                            })
                            .unwrap_or_default();
                        let mut steps = Vec::new();
                        if let Some(arr) = d.get("steps").and_then(Value::as_array) {
                            for st in arr {
                                let list = st
                                    .get("features")
                                    .and_then(Value::as_array)
                                    .or_else(|| st.as_array());
                                let mut ids = Vec::new();
                                if let Some(list) = list {
                                    for f in list {
                                        if let Some(id) = f.get("id").and_then(Value::as_str) {
                                            ids.push(id.to_string());
                                        } else if let Some(id) = f.as_str() {
                                            ids.push(id.to_string());
                                        }
                                    }
                                }
                                steps.push(ids);
                            }
                        }
                        let structure_sets = d
                            .get("structure_sets")
                            .and_then(Value::as_array)
                            .map(|a| {
                                a.iter()
                                    .filter_map(Value::as_str)
                                    .map(str::to_string)
                                    .collect()
                            })
                            .unwrap_or_default();
                        dim_map.insert(
                            dim.clone(),
                            DimensionFeatureData {
                                possible_biomes,
                                steps,
                                structure_sets,
                            },
                        );
                    }
                }
                sorter.insert(preset.clone(), dim_map);
            }
        }
        Ok(Self {
            structures,
            structure_sets_order,
            sorter,
        })
    }

    pub fn dimension_data(&self, preset: &str, dimension: &str) -> Option<&DimensionFeatureData> {
        let p = if preset.contains(':') {
            preset.to_string()
        } else {
            format!("minecraft:{preset}")
        };
        let d = if dimension.contains(':') {
            dimension.to_string()
        } else {
            format!("minecraft:{dimension}")
        };
        self.sorter.get(&p).and_then(|m| m.get(&d))
    }

    /// Structures grouped by step ordinal in registry order.
    pub fn structures_by_step(&self, step: i32) -> Vec<&StructureMeta> {
        self.structures.iter().filter(|s| s.step == step).collect()
    }
}

/// `BiomeGenerationSettings` feature lists: biome id -> step -> placed feature ids.
#[derive(Debug, Clone, Default)]
pub struct BiomeFeatures {
    map: HashMap<String, Vec<Vec<String>>>,
}

impl BiomeFeatures {
    pub fn load(data: &VanillaData) -> Self {
        let mut map = HashMap::new();
        for id in data.ids("biome") {
            if let Some(raw) = data.raw("biome", id) {
                let mut steps = Vec::new();
                if let Some(feats) = raw.get("features").and_then(Value::as_array) {
                    for step in feats {
                        let mut list = Vec::new();
                        if let Some(arr) = step.as_array() {
                            for f in arr {
                                if let Some(s) = f.as_str() {
                                    list.push(s.to_string());
                                } else if let Some(s) = f.get("id").and_then(Value::as_str) {
                                    list.push(s.to_string());
                                }
                            }
                        }
                        steps.push(list);
                    }
                }
                map.insert(id.to_string(), steps);
            }
        }
        Self { map }
    }

    pub fn has_feature(&self, biome: &str, placed_feature: &str) -> bool {
        self.map
            .get(biome)
            .map(|steps| {
                steps
                    .iter()
                    .any(|list| list.iter().any(|f| f == placed_feature))
            })
            .unwrap_or(false)
    }

    pub fn features_for_step(&self, biome: &str, step: usize) -> &[String] {
        self.map
            .get(biome)
            .and_then(|steps| steps.get(step))
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }
}
