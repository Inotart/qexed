//! `structure_set` / `StructurePlacement` 解析与候选区块判定。
//!
//! 与 `joined-26.4.1.jar` 中 `RandomSpreadStructurePlacement`、
//! `ConcentricRingsStructurePlacement`、`AbstractSpreadingStructurePlacement`、
//! `ChunkGeneratorStructureState` 对齐。

use std::collections::BTreeMap;

use serde_json::Value;

use crate::error::{WorldError, WorldResult};
use crate::noise::random::WorldgenRandom;

/// `AbstractSpreadingStructurePlacement$FrequencyReductionMethod`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FrequencyReductionMethod {
    #[default]
    Default,
    LegacyType1,
    LegacyType2,
    LegacyType3,
}

impl FrequencyReductionMethod {
    pub fn from_name(s: &str) -> Self {
        match s {
            "legacy_type_1" | "LEGACY_TYPE_1" => FrequencyReductionMethod::LegacyType1,
            "legacy_type_2" | "LEGACY_TYPE_2" => FrequencyReductionMethod::LegacyType2,
            "legacy_type_3" | "LEGACY_TYPE_3" => FrequencyReductionMethod::LegacyType3,
            _ => FrequencyReductionMethod::Default,
        }
    }

    /// `shouldGenerate(seed, x, z, salt, frequency)`。
    pub fn should_generate(self, seed: i64, x: i32, z: i32, salt: i32, frequency: f32) -> bool {
        let mut rng = WorldgenRandom::legacy(0);
        match self {
            FrequencyReductionMethod::Default => {
                rng.set_large_feature_with_salt(seed, x, z, salt as i64);
                rng.next_float() < frequency
            }
            FrequencyReductionMethod::LegacyType1 => {
                // legacyPillagerOutpostReducer
                let i = x >> 4;
                let j = z >> 4;
                rng.set_seed(((i as i64) ^ ((j as i64) << 4)) ^ seed);
                rng.next_int();
                let bound = (1.0f32 / frequency) as i32;
                bound > 0 && rng.next_int_bound(bound) == 0
            }
            FrequencyReductionMethod::LegacyType2 => {
                // legacyProbabilityReducerWithDouble
                rng.set_large_feature_seed(seed, x, z);
                rng.next_double() < frequency as f64
            }
            FrequencyReductionMethod::LegacyType3 => {
                // legacyArbitrarySaltProbabilityReducer
                rng.set_large_feature_with_salt(seed, x, z, 10387320);
                rng.next_float() < frequency
            }
        }
    }
}

/// `RandomSpreadType`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RandomSpreadType {
    #[default]
    Linear,
    Triangular,
}

impl RandomSpreadType {
    pub fn from_name(s: &str) -> Self {
        match s {
            "triangular" | "TRIANGULAR" => RandomSpreadType::Triangular,
            _ => RandomSpreadType::Linear,
        }
    }

    pub fn evaluate(self, rng: &mut WorldgenRandom, bound: i32) -> i32 {
        if bound <= 0 {
            return 0;
        }
        match self {
            RandomSpreadType::Linear => rng.next_int_bound(bound),
            RandomSpreadType::Triangular => {
                (rng.next_int_bound(bound) + rng.next_int_bound(bound)) / 2
            }
        }
    }
}

/// `AbstractSpreadingStructurePlacement$ExclusionZone`。
#[derive(Debug, Clone)]
pub struct ExclusionZone {
    pub other_set: String,
    pub chunk_count: i32,
}

/// `StructurePlacement`（26.4.1 中仅两种）。
#[derive(Debug, Clone)]
pub enum Placement {
    RandomSpread(RandomSpreadPlacement),
    ConcentricRings(ConcentricRingsPlacement),
}

#[derive(Debug, Clone)]
pub struct RandomSpreadPlacement {
    pub locate_offset: [i32; 3],
    pub frequency_reduction_method: FrequencyReductionMethod,
    pub frequency: f32,
    pub salt: i32,
    pub exclusion_zone: Option<ExclusionZone>,
    pub spacing: i32,
    pub separation: i32,
    pub spread_type: RandomSpreadType,
}

#[derive(Debug, Clone)]
pub struct ConcentricRingsPlacement {
    pub locate_offset: [i32; 3],
    pub frequency_reduction_method: FrequencyReductionMethod,
    pub frequency: f32,
    pub salt: i32,
    pub exclusion_zone: Option<ExclusionZone>,
    pub distance: i32,
    pub spread: i32,
    pub count: i32,
    pub preferred_biomes: String,
}

impl Placement {
    pub fn parse(v: &Value) -> WorldResult<Self> {
        let obj = v
            .as_object()
            .ok_or_else(|| WorldError::Data("structure_set placement must be an object".into()))?;
        let kind = obj
            .get("type")
            .and_then(Value::as_str)
            .ok_or_else(|| WorldError::Data("structure_set placement missing type".into()))?;
        let offset = obj
            .get("locate_offset")
            .and_then(Value::as_array)
            .map(|a| {
                [
                    a.first().and_then(Value::as_i64).unwrap_or(0) as i32,
                    a.get(1).and_then(Value::as_i64).unwrap_or(0) as i32,
                    a.get(2).and_then(Value::as_i64).unwrap_or(0) as i32,
                ]
            })
            .unwrap_or([0, 0, 0]);
        let method = FrequencyReductionMethod::from_name(
            obj.get("frequency_reduction_method")
                .and_then(Value::as_str)
                .unwrap_or("default"),
        );
        let frequency = obj.get("frequency").and_then(Value::as_f64).unwrap_or(1.0) as f32;
        let salt = obj.get("salt").and_then(Value::as_i64).unwrap_or(0) as i32;
        let exclusion_zone = obj.get("exclusion_zone").map(|z| ExclusionZone {
            other_set: z
                .get("other_set")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            chunk_count: z.get("chunk_count").and_then(Value::as_i64).unwrap_or(0) as i32,
        });
        let int_field = |key: &str, default: i32| -> i32 {
            obj.get(key)
                .and_then(Value::as_i64)
                .unwrap_or(default as i64) as i32
        };
        match kind.rsplit(':').next().unwrap_or(kind) {
            "random_spread" => {
                let spacing = int_field("spacing", 1).max(1);
                let separation = int_field("separation", 0).max(0);
                Ok(Placement::RandomSpread(RandomSpreadPlacement {
                    locate_offset: offset,
                    frequency_reduction_method: method,
                    frequency,
                    salt,
                    exclusion_zone,
                    spacing,
                    separation: separation.min(spacing - 1),
                    spread_type: RandomSpreadType::from_name(
                        obj.get("spread_type")
                            .and_then(Value::as_str)
                            .unwrap_or("linear"),
                    ),
                }))
            }
            "concentric_rings" => Ok(Placement::ConcentricRings(ConcentricRingsPlacement {
                locate_offset: offset,
                frequency_reduction_method: method,
                frequency,
                salt,
                exclusion_zone,
                distance: int_field("distance", 32),
                spread: int_field("spread", 3).max(1),
                count: int_field("count", 128),
                preferred_biomes: obj
                    .get("preferred_biomes")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            })),
            other => Err(WorldError::Unsupported(format!(
                "structure placement `{other}`"
            ))),
        }
    }

    pub fn locate_offset(&self) -> [i32; 3] {
        match self {
            Placement::RandomSpread(p) => p.locate_offset,
            Placement::ConcentricRings(p) => p.locate_offset,
        }
    }

    pub fn exclusion_zone(&self) -> Option<&ExclusionZone> {
        match self {
            Placement::RandomSpread(p) => p.exclusion_zone.as_ref(),
            Placement::ConcentricRings(p) => p.exclusion_zone.as_ref(),
        }
    }

    /// `StructurePlacement.getLocatePos(ChunkPos)`。
    pub fn locate_pos(&self, cx: i32, cz: i32) -> (i32, i32, i32) {
        let off = self.locate_offset();
        ((cx << 4) + 8 + off[0], off[1], (cz << 4) + 8 + off[2])
    }

    /// `AbstractSpreadingStructurePlacement.applyAdditionalChunkRestrictions`。
    pub fn apply_additional_chunk_restrictions(&self, seed: i64, cx: i32, cz: i32) -> bool {
        let (method, frequency, salt) = match self {
            Placement::RandomSpread(p) => (p.frequency_reduction_method, p.frequency, p.salt),
            Placement::ConcentricRings(p) => (p.frequency_reduction_method, p.frequency, p.salt),
        };
        frequency >= 1.0 || method.should_generate(seed, cx, cz, salt, frequency)
    }
}

impl RandomSpreadPlacement {
    pub fn apply_additional_chunk_restrictions(&self, seed: i64, cx: i32, cz: i32) -> bool {
        Placement::RandomSpread(self.clone()).apply_additional_chunk_restrictions(seed, cx, cz)
    }

    /// `RandomSpreadStructurePlacement.getPotentialStructureChunk(long, int, int)`。
    pub fn potential_structure_chunk(&self, seed: i64, cx: i32, cz: i32) -> (i32, i32) {
        let cell_x = cx.div_euclid(self.spacing);
        let cell_z = cz.div_euclid(self.spacing);
        let mut rng = WorldgenRandom::legacy(0);
        rng.set_large_feature_with_salt(seed, cell_x, cell_z, self.salt as i64);
        let bound = self.spacing - self.separation;
        let dx = self.spread_type.evaluate(&mut rng, bound);
        let dz = self.spread_type.evaluate(&mut rng, bound);
        (cell_x * self.spacing + dx, cell_z * self.spacing + dz)
    }

    pub fn is_placement_chunk(&self, seed: i64, cx: i32, cz: i32) -> bool {
        self.potential_structure_chunk(seed, cx, cz) == (cx, cz)
    }
}

#[derive(Debug, Clone)]
pub struct StructureSelectionEntry {
    pub structure: String,
    pub weight: i32,
}

#[derive(Debug, Clone)]
pub struct StructureSetSpec {
    pub id: String,
    pub placement: Placement,
    pub structures: Vec<StructureSelectionEntry>,
}

/// `ChunkGeneratorStructureState.generateRingPositions` 的核心环位置计算。
/// 首选生物群系搜索使用 `is_preferred_biome` 回调（在已加载区块上近似
/// `BiomeSource.findBiomeHorizontal` 的 112 格螺旋搜索）。
pub fn generate_ring_positions(
    p: &ConcentricRingsPlacement,
    concentric_rings_seed: i64,
    mut is_preferred_biome: impl FnMut(i32, i32) -> bool,
) -> Vec<(i32, i32)> {
    if p.count <= 0 {
        return Vec::new();
    }
    let mut rng = WorldgenRandom::legacy(0);
    rng.set_seed(concentric_rings_seed);
    let mut angle = rng.next_double() * std::f64::consts::PI * 2.0;
    let mut spread = p.spread.max(1);
    let mut ring_index = 0;
    let mut result = Vec::with_capacity(p.count as usize);
    for i in 0..p.count {
        let radius = (4 * p.distance + p.distance * ring_index * 6) as f64
            + (rng.next_double() - 0.5) * p.distance as f64 * 2.5;
        let x = (angle.cos() * radius).round() as i32;
        let z = (angle.sin() * radius).round() as i32;
        let mut fork = WorldgenRandom::legacy(rng.next_long());
        let mut cx = x >> 4;
        let mut cz = z >> 4;
        // 生物群系偏好搜索：以候选点为中心做小范围方形搜索（近似原版螺旋搜索）。
        let mut found = false;
        'search: for r in 0..=7i32 {
            for dx in -r..=r {
                for dz in -r..=r {
                    if dx.abs() != r && dz.abs() != r {
                        continue;
                    }
                    let tx = x + dx * 16;
                    let tz = z + dz * 16;
                    if is_preferred_biome(tx, tz) {
                        cx = tx >> 4;
                        cz = tz >> 4;
                        found = true;
                        break 'search;
                    }
                }
            }
        }
        let _ = found;
        let _ = &mut fork;
        result.push((cx, cz));
        angle += std::f64::consts::PI * 2.0 / spread as f64;
        ring_index += 1;
        if ring_index >= spread {
            ring_index = 0;
            spread += spread * 2 / (ring_index + 1);
            spread = spread.min(p.count - i);
            angle += rng.next_double() * std::f64::consts::PI * 2.0;
        }
    }
    result
}

pub fn load_structure_sets(
    data: &crate::data::VanillaData,
) -> WorldResult<BTreeMap<String, StructureSetSpec>> {
    let mut out = BTreeMap::new();
    for id in data.ids("structure_set") {
        let raw = data.require_raw("structure_set", id)?;
        let placement = Placement::parse(
            raw.get("placement")
                .ok_or_else(|| WorldError::Data(format!("{id}: missing placement")))?,
        )?;
        let mut structures = Vec::new();
        if let Some(arr) = raw.get("structures").and_then(Value::as_array) {
            for e in arr {
                if let Some(s) = e.get("structure").and_then(Value::as_str) {
                    structures.push(StructureSelectionEntry {
                        structure: s.to_string(),
                        weight: e.get("weight").and_then(Value::as_i64).unwrap_or(1).max(1) as i32,
                    });
                }
            }
        }
        if !structures.is_empty() {
            out.insert(
                id.to_string(),
                StructureSetSpec {
                    id: id.to_string(),
                    placement,
                    structures,
                },
            );
        }
    }
    Ok(out)
}

/// `StructureSet.tryGenerateStartInChunk` 的权重选择（失败条目会被移除）。
pub fn select_structure<'a>(
    entries: &'a [StructureSelectionEntry],
    rng: &mut WorldgenRandom,
) -> Option<&'a str> {
    if entries.len() == 1 {
        return Some(entries[0].structure.as_str());
    }
    let mut candidates: Vec<&StructureSelectionEntry> = entries.iter().collect();
    let mut total: i32 = candidates.iter().map(|e| e.weight).sum();
    while !candidates.is_empty() && total > 0 {
        let mut pick = rng.next_int_bound(total);
        let mut idx = 0;
        for (i, e) in candidates.iter().enumerate() {
            pick -= e.weight;
            if pick < 0 {
                idx = i;
                break;
            }
        }
        if let Some(chosen) = candidates.get(idx) {
            return Some(chosen.structure.as_str());
        }
        total -= candidates[idx].weight;
        candidates.remove(idx);
    }
    None
}
