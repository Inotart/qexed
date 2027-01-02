//! `structure` / `template_pool` / `processor_list` JSON 注册表解析。

use std::collections::BTreeMap;

use serde_json::Value;

use crate::data::VanillaData;
use crate::error::{WorldError, WorldResult};
use crate::structure::processor;
use crate::structure::processor::ProcessorListSpec;
use crate::structure::{HeightmapKind, LiquidSettings, Projection, step_index};

/// `HolderSet<Biome>` / `HolderSet<Block>` 等价物。
#[derive(Debug, Clone, Default)]
pub struct HolderSet {
    pub tag: Option<String>,
    pub values: Vec<String>,
}

impl HolderSet {
    pub fn parse(v: &Value) -> Self {
        let mut out = HolderSet::default();
        match v {
            Value::String(s) if s.starts_with('#') => {
                out.tag = Some(s.trim_start_matches('#').to_string())
            }
            Value::String(s) => out.values.push(s.to_string()),
            Value::Array(arr) => {
                for e in arr {
                    if let Some(s) = e.as_str()
                        && s.starts_with('#')
                    {
                        out.tag = Some(s.trim_start_matches('#').to_string());
                    } else if let Some(s) = e.as_str() {
                        out.values.push(s.to_string());
                    } else if let Some(obj) = e.as_object()
                        && let Some(s) = obj.get("id").and_then(Value::as_str)
                    {
                        out.values.push(s.to_string());
                    }
                }
            }
            Value::Object(obj) => {
                if let Some(t) = obj.get("tag").and_then(Value::as_str) {
                    out.tag = Some(t.to_string());
                }
                if let Some(arr) = obj.get("values").and_then(Value::as_array) {
                    let nested = Self::parse(&Value::Array(arr.clone()));
                    out.values.extend(nested.values);
                    if out.tag.is_none() {
                        out.tag = nested.tag;
                    }
                }
            }
            _ => {}
        }
        out
    }

    pub fn contains(&self, id: &str, tags: &crate::data::Tags) -> bool {
        if self.values.iter().any(|v| v == id) {
            return true;
        }
        if let Some(t) = &self.tag
            && tags.contains(t, id)
        {
            return true;
        }
        false
    }
}

/// `HeightProvider`（仅覆盖数据包中出现的 absolute / uniform / constant）。
#[derive(Debug, Clone)]
pub enum HeightProvider {
    Absolute(i32),
    Uniform { min: i32, max: i32 },
    Constant(i32),
}

impl HeightProvider {
    pub fn parse(v: &Value) -> Self {
        if let Some(a) = v.get("absolute").and_then(Value::as_i64) {
            return HeightProvider::Absolute(a as i32);
        }
        if let Some(c) = v.get("value").and_then(Value::as_i64) {
            return HeightProvider::Constant(c as i32);
        }
        match v.get("type").and_then(Value::as_str) {
            Some("minecraft:uniform") => {
                let min = Self::parse(v.get("min_inclusive").unwrap_or(&Value::Null));
                let max = Self::parse(v.get("max_inclusive").unwrap_or(&Value::Null));
                HeightProvider::Uniform {
                    min: min.base_value(),
                    max: max.base_value(),
                }
            }
            Some("minecraft:constant") => {
                HeightProvider::Constant(v.get("value").and_then(Value::as_i64).unwrap_or(0) as i32)
            }
            _ => HeightProvider::Absolute(0),
        }
    }

    fn base_value(&self) -> i32 {
        match self {
            HeightProvider::Absolute(v)
            | HeightProvider::Constant(v)
            | HeightProvider::Uniform { min: v, .. } => *v,
        }
    }

    pub fn sample(
        &self,
        rng: &mut crate::noise::random::WorldgenRandom,
        min_y: i32,
        height: i32,
        surface_y: i32,
    ) -> i32 {
        let resolve = |anchor: i32| -> i32 {
            if anchor > 0 {
                min_y + height - anchor
            } else if anchor < 0 {
                min_y - anchor
            } else {
                surface_y
            }
        };
        match self {
            HeightProvider::Absolute(v) => *v,
            HeightProvider::Constant(v) => resolve(*v),
            HeightProvider::Uniform { min, max } => {
                let a = resolve(*min);
                let b = resolve(*max);
                if a <= b {
                    a + rng.next_int_bound(b - a + 1)
                } else {
                    b + rng.next_int_bound(a - b + 1)
                }
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct PoolAliasSpec {
    pub alias: String,
    pub targets: Vec<(String, i32)>,
}

impl PoolAliasSpec {
    /// `PoolAliasBinding` 的三种形式：direct / random / random_group。
    pub fn parse(v: &Value) -> Vec<Self> {
        let Some(obj) = v.as_object() else {
            return Vec::new();
        };
        let kind = obj.get("type").and_then(Value::as_str).unwrap_or("");
        match kind.rsplit(':').next().unwrap_or(kind) {
            "direct" => {
                let alias = obj.get("alias").and_then(Value::as_str).unwrap_or("");
                let target = obj.get("target").and_then(Value::as_str).unwrap_or("");
                vec![PoolAliasSpec {
                    alias: alias.to_string(),
                    targets: vec![(target.to_string(), 1)],
                }]
            }
            "random" => {
                let alias = obj.get("alias").and_then(Value::as_str).unwrap_or("");
                let targets = obj
                    .get("targets")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|e| {
                                let data = e.get("data").and_then(Value::as_str)?;
                                let weight =
                                    e.get("weight").and_then(Value::as_i64).unwrap_or(1).max(1)
                                        as i32;
                                Some((data.to_string(), weight))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                vec![PoolAliasSpec {
                    alias: alias.to_string(),
                    targets,
                }]
            }
            "random_group" => {
                let mut out = Vec::new();
                let Some(groups) = obj.get("groups").and_then(Value::as_array) else {
                    return out;
                };
                for g in groups {
                    let Some(data) = g.get("data").and_then(Value::as_array) else {
                        continue;
                    };
                    for e in data {
                        if let Some(d) = e.get("alias").and_then(Value::as_str)
                            && let Some(t) = e.get("target").and_then(Value::as_str)
                        {
                            out.push(PoolAliasSpec {
                                alias: d.to_string(),
                                targets: vec![(t.to_string(), 1)],
                            });
                        }
                    }
                }
                out
            }
            _ => Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct StructureSpec {
    pub id: String,
    pub type_name: String,
    pub biomes: HolderSet,
    pub step: i32,
    pub terrain_adaptation: String,
    pub spawn_overrides: Value,
    // jigsaw
    pub start_pool: Option<String>,
    pub start_jigsaw_name: Option<String>,
    pub max_depth: i32,
    pub start_height: HeightProvider,
    pub use_expansion_hack: bool,
    pub project_start_to_heightmap: Option<HeightmapKind>,
    pub max_distance_horizontal: i32,
    pub max_distance_vertical: i32,
    pub dimension_padding_bottom: i32,
    pub dimension_padding_top: i32,
    pub liquid_settings: LiquidSettings,
    pub pool_aliases: BTreeMap<String, Vec<(String, i32)>>,
    // 其它结构类型的字段
    pub is_beached: bool,
    pub mineshaft_type: String,
    pub biome_temp: String,
    pub cluster_probability: f64,
    pub large_probability: f64,
    pub setups: Value,
    pub height: Option<HeightProvider>,
}

impl StructureSpec {
    pub fn parse(id: &str, v: &Value) -> WorldResult<Self> {
        let obj = v
            .as_object()
            .ok_or_else(|| WorldError::Data(format!("structure {id}: expected object")))?;
        let type_name = obj
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let step = step_index(
            obj.get("step")
                .and_then(Value::as_str)
                .unwrap_or("surface_structures"),
        );
        let start_height = obj
            .get("start_height")
            .map(HeightProvider::parse)
            .unwrap_or(HeightProvider::Absolute(0));
        let max_distance = obj.get("max_distance_from_center");
        let (max_distance_horizontal, max_distance_vertical) = match max_distance {
            Some(Value::Number(n)) => (n.as_i64().unwrap_or(80) as i32, 80),
            Some(Value::Object(o)) => (
                o.get("horizontal").and_then(Value::as_i64).unwrap_or(80) as i32,
                o.get("vertical").and_then(Value::as_i64).unwrap_or(80) as i32,
            ),
            _ => (80, 80),
        };
        let padding = obj.get("dimension_padding");
        let (dimension_padding_bottom, dimension_padding_top) = match padding {
            Some(Value::Object(o)) => (
                o.get("bottom").and_then(Value::as_i64).unwrap_or(0) as i32,
                o.get("top").and_then(Value::as_i64).unwrap_or(0) as i32,
            ),
            Some(Value::Number(n)) => {
                let v = n.as_i64().unwrap_or(0) as i32;
                (v, v)
            }
            _ => (0, 0),
        };
        let mut pool_aliases: BTreeMap<String, Vec<(String, i32)>> = BTreeMap::new();
        if let Some(arr) = obj.get("pool_aliases").and_then(Value::as_array) {
            for a in arr {
                for alias in PoolAliasSpec::parse(a) {
                    pool_aliases
                        .entry(alias.alias)
                        .or_default()
                        .extend(alias.targets);
                }
            }
        }
        Ok(Self {
            id: id.to_string(),
            type_name,
            biomes: HolderSet::parse(obj.get("biomes").unwrap_or(&Value::Null)),
            step,
            terrain_adaptation: obj
                .get("terrain_adaptation")
                .and_then(Value::as_str)
                .unwrap_or("none")
                .to_string(),
            spawn_overrides: obj
                .get("spawn_overrides")
                .cloned()
                .unwrap_or(Value::Object(serde_json::Map::new())),
            start_pool: obj
                .get("start_pool")
                .and_then(Value::as_str)
                .map(str::to_string),
            start_jigsaw_name: obj
                .get("start_jigsaw_name")
                .and_then(Value::as_str)
                .map(str::to_string),
            max_depth: obj.get("size").and_then(Value::as_i64).unwrap_or(0) as i32,
            start_height,
            use_expansion_hack: obj
                .get("use_expansion_hack")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            project_start_to_heightmap: obj
                .get("project_start_to_heightmap")
                .and_then(Value::as_str)
                .map(HeightmapKind::from_str),
            max_distance_horizontal,
            max_distance_vertical,
            dimension_padding_bottom,
            dimension_padding_top,
            liquid_settings: LiquidSettings::from_name(
                obj.get("liquid_settings")
                    .and_then(Value::as_str)
                    .unwrap_or("apply_waterlogging"),
            ),
            pool_aliases,
            is_beached: obj
                .get("is_beached")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            mineshaft_type: obj
                .get("mineshaft_type")
                .and_then(Value::as_str)
                .unwrap_or("normal")
                .to_string(),
            biome_temp: obj
                .get("biome_temp")
                .and_then(Value::as_str)
                .unwrap_or("cold")
                .to_string(),
            cluster_probability: obj
                .get("cluster_probability")
                .and_then(Value::as_f64)
                .unwrap_or(0.9),
            large_probability: obj
                .get("large_probability")
                .and_then(Value::as_f64)
                .unwrap_or(0.3),
            setups: obj.get("setups").cloned().unwrap_or(Value::Null),
            height: obj.get("height").map(HeightProvider::parse),
        })
    }

    pub fn short_type(&self) -> &str {
        self.type_name.rsplit(':').next().unwrap_or(&self.type_name)
    }
}

/// `template_pool` 中一个带权重的池元素。
#[derive(Debug, Clone)]
pub struct PoolElementSpec {
    pub element_type: String,
    pub location: Option<String>,
    pub feature: Option<String>,
    pub processors: Option<String>,
    pub inline_processors: Option<ProcessorListSpec>,
    pub projection: Projection,
    pub override_liquid_settings: Option<LiquidSettings>,
    pub children: Vec<PoolElementSpec>,
    pub weight: i32,
}

impl PoolElementSpec {
    pub fn parse(v: &Value) -> Option<Self> {
        let obj = v.as_object()?;
        let element_type = obj
            .get("element_type")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let pr = obj.get("processors");
        let (processors, inline_processors) = match pr {
            Some(Value::String(s)) => (Some(s.clone()), None),
            Some(Value::Object(_)) => (None, Some(processor::parse_inline_processors(pr.unwrap()))),
            _ => (None, None),
        };
        let children = obj
            .get("elements")
            .and_then(Value::as_array)
            .map(|arr| arr.iter().filter_map(Self::parse).collect())
            .unwrap_or_default();
        Some(Self {
            element_type,
            location: obj
                .get("location")
                .and_then(Value::as_str)
                .map(str::to_string),
            feature: obj
                .get("feature")
                .and_then(Value::as_str)
                .map(str::to_string),
            processors,
            inline_processors,
            projection: Projection::from_name(
                obj.get("projection")
                    .and_then(Value::as_str)
                    .unwrap_or("rigid"),
            ),
            override_liquid_settings: obj
                .get("override_liquid_settings")
                .and_then(Value::as_str)
                .map(LiquidSettings::from_name),
            children,
            weight: 1,
        })
    }
}

#[derive(Debug, Clone)]
pub struct TemplatePoolSpec {
    pub id: String,
    pub elements: Vec<PoolElementSpec>,
    pub fallback: String,
    /// 按权重展开后的元素索引（与 `StructureTemplatePool.templates` 一致）。
    pub expanded: Vec<usize>,
}

impl TemplatePoolSpec {
    pub fn parse(id: &str, v: &Value) -> WorldResult<Self> {
        let obj = v
            .as_object()
            .ok_or_else(|| WorldError::Data(format!("template_pool {id}: expected object")))?;
        let mut elements = Vec::new();
        let mut expanded = Vec::new();
        if let Some(arr) = obj.get("elements").and_then(Value::as_array) {
            for e in arr {
                let weight = e
                    .get("weight")
                    .and_then(Value::as_i64)
                    .unwrap_or(1)
                    .clamp(1, 150) as i32;
                if let Some(mut el) = PoolElementSpec::parse(e.get("element").unwrap_or(e)) {
                    el.weight = weight;
                    let idx = elements.len();
                    for _ in 0..weight {
                        expanded.push(idx);
                    }
                    elements.push(el);
                }
            }
        }
        Ok(Self {
            id: id.to_string(),
            elements,
            fallback: obj
                .get("fallback")
                .and_then(Value::as_str)
                .unwrap_or("minecraft:empty")
                .to_string(),
            expanded,
        })
    }

    pub fn is_empty(&self) -> bool {
        self.elements.is_empty()
    }
}

pub fn load_structures(data: &VanillaData) -> WorldResult<BTreeMap<String, StructureSpec>> {
    let mut out = BTreeMap::new();
    for id in data.ids("structure") {
        let raw = data.require_raw("structure", id)?;
        out.insert(id.to_string(), StructureSpec::parse(id, raw)?);
    }
    Ok(out)
}

pub fn load_template_pools(data: &VanillaData) -> WorldResult<BTreeMap<String, TemplatePoolSpec>> {
    let mut out = BTreeMap::new();
    for id in data.ids("template_pool") {
        let raw = data.require_raw("template_pool", id)?;
        out.insert(id.to_string(), TemplatePoolSpec::parse(id, raw)?);
    }
    Ok(out)
}
