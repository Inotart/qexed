//! `PlacementModifier` (18 types), `PlacedFeature` and the `FeaturePlacer`
//! explicit-stack DFS from vanilla 26.4.1.

use std::sync::OnceLock;

use serde_json::Value;

use crate::data::VanillaData;
use crate::decoration::level_view::{HeightmapType, LevelView};
use crate::decoration::meta::BiomeFeatures;
use crate::decoration::predicates::{BlockPredicate, parse_direction, parse_offset};
use crate::decoration::providers::{HeightProvider, IntProvider, weighted_entries};
use crate::decoration::state_provider::BlockStateProvider;
use crate::error::{WorldError, WorldResult};
use crate::noise::random::WorldgenRandom;
use crate::noise::simplex::SimplexNoise;

fn biome_info_noise() -> &'static SimplexNoise {
    static NOISE: OnceLock<SimplexNoise> = OnceLock::new();
    NOISE.get_or_init(|| {
        let mut r = crate::noise::random::RandomSource::legacy(2345);
        SimplexNoise::new(&mut r, true)
    })
}

#[derive(Debug, Clone)]
pub enum PlacementModifier {
    Biome,
    BlockPredicateFilter {
        predicate: BlockPredicate,
    },
    Count {
        count: IntProvider,
    },
    CountOnEveryLayer {
        count: IntProvider,
    },
    EnvironmentScan {
        direction: usize,
        target: BlockPredicate,
        allowed: BlockPredicate,
        max_steps: i32,
    },
    FixedPlacement {
        positions: Vec<[i32; 3]>,
    },
    HeightRange {
        height: HeightProvider,
    },
    Heightmap {
        heightmap: HeightmapType,
    },
    InSquare,
    NoiseBasedCount {
        noise_to_count_ratio: i32,
        noise_factor: f64,
        noise_offset: f64,
    },
    NoiseThresholdCount {
        noise_level: f64,
        below_noise: i32,
        above_noise: i32,
    },
    Offset {
        x: IntProvider,
        y: IntProvider,
        z: IntProvider,
    },
    RandomChance {
        chance: f32,
    },
    RandomlySelected {
        placements: Vec<PlacementModifier>,
    },
    RarityFilter {
        chance: i32,
    },
    SurfaceRelativeThresholdFilter {
        heightmap: HeightmapType,
        min_inclusive: i32,
        max_inclusive: i32,
    },
    SurfaceWaterDepthFilter {
        max_water_depth: i32,
    },
    Cuboid {
        x: IntProvider,
        y: IntProvider,
        z: IntProvider,
    },
}

impl PlacementModifier {
    pub fn from_json(data: &VanillaData, v: &Value) -> WorldResult<Self> {
        let ty = v
            .get("type")
            .and_then(Value::as_str)
            .ok_or_else(|| WorldError::Data(format!("placement modifier missing type: {v}")))?;
        let short = ty.strip_prefix("minecraft:").unwrap_or(ty);
        match short {
            "biome" => Ok(PlacementModifier::Biome),
            "block_predicate_filter" => Ok(PlacementModifier::BlockPredicateFilter {
                predicate: BlockPredicate::from_json(
                    data,
                    v.get("predicate").unwrap_or(&Value::Null),
                )?,
            }),
            "count" => Ok(PlacementModifier::Count {
                count: IntProvider::from_json(v.get("count").unwrap_or(&Value::Null))?,
            }),
            "count_on_every_layer" => Ok(PlacementModifier::CountOnEveryLayer {
                count: IntProvider::from_json(v.get("count").unwrap_or(&Value::Null))?,
            }),
            "environment_scan" => Ok(PlacementModifier::EnvironmentScan {
                direction: parse_direction(
                    v.get("direction_of_search")
                        .and_then(Value::as_str)
                        .unwrap_or("down"),
                ),
                target: BlockPredicate::from_json(
                    data,
                    v.get("target_condition").unwrap_or(&Value::Null),
                )?,
                allowed: match v.get("allowed_search_condition") {
                    Some(a) if !a.is_null() => BlockPredicate::from_json(data, a)?,
                    _ => BlockPredicate::True,
                },
                max_steps: v.get("max_steps").and_then(Value::as_i64).unwrap_or(1) as i32,
            }),
            "fixed_placement" => {
                let mut positions = Vec::new();
                if let Some(arr) = v.get("positions").and_then(Value::as_array) {
                    for p in arr {
                        positions.push(parse_offset(Some(p)));
                    }
                }
                Ok(PlacementModifier::FixedPlacement { positions })
            }
            "height_range" => Ok(PlacementModifier::HeightRange {
                height: HeightProvider::from_json(v.get("height").unwrap_or(&Value::Null))?,
            }),
            "heightmap" => Ok(PlacementModifier::Heightmap {
                heightmap: HeightmapType::from_str(
                    v.get("heightmap")
                        .and_then(Value::as_str)
                        .unwrap_or("WORLD_SURFACE"),
                ),
            }),
            "in_square" => Ok(PlacementModifier::InSquare),
            "noise_based_count" => Ok(PlacementModifier::NoiseBasedCount {
                noise_to_count_ratio: v
                    .get("noise_to_count_ratio")
                    .and_then(Value::as_i64)
                    .unwrap_or(0) as i32,
                noise_factor: v.get("noise_factor").and_then(Value::as_f64).unwrap_or(1.0),
                noise_offset: v.get("noise_offset").and_then(Value::as_f64).unwrap_or(0.0),
            }),
            "noise_threshold_count" => Ok(PlacementModifier::NoiseThresholdCount {
                noise_level: v.get("noise_level").and_then(Value::as_f64).unwrap_or(0.0),
                below_noise: v.get("below_noise").and_then(Value::as_i64).unwrap_or(0) as i32,
                above_noise: v.get("above_noise").and_then(Value::as_i64).unwrap_or(0) as i32,
            }),
            "offset" => Ok(PlacementModifier::Offset {
                x: IntProvider::from_json(v.get("x").unwrap_or(&Value::Null))?,
                y: IntProvider::from_json(v.get("y").unwrap_or(&Value::Null))?,
                z: IntProvider::from_json(v.get("z").unwrap_or(&Value::Null))?,
            }),
            "random_chance" => Ok(PlacementModifier::RandomChance {
                chance: v.get("chance").and_then(Value::as_f64).unwrap_or(0.0) as f32,
            }),
            "randomly_selected" => {
                let mut placements = Vec::new();
                if let Some(arr) = v.get("placements").and_then(Value::as_array) {
                    for p in arr {
                        placements.push(Self::from_json(data, p)?);
                    }
                }
                Ok(PlacementModifier::RandomlySelected { placements })
            }
            "rarity_filter" => Ok(PlacementModifier::RarityFilter {
                chance: v.get("chance").and_then(Value::as_i64).unwrap_or(1) as i32,
            }),
            "surface_relative_threshold_filter" => {
                Ok(PlacementModifier::SurfaceRelativeThresholdFilter {
                    heightmap: HeightmapType::from_str(
                        v.get("heightmap")
                            .and_then(Value::as_str)
                            .unwrap_or("WORLD_SURFACE"),
                    ),
                    min_inclusive: v
                        .get("min_inclusive")
                        .and_then(Value::as_i64)
                        .unwrap_or(i32::MIN as i64) as i32,
                    max_inclusive: v
                        .get("max_inclusive")
                        .and_then(Value::as_i64)
                        .unwrap_or(i32::MAX as i64) as i32,
                })
            }
            "surface_water_depth_filter" => Ok(PlacementModifier::SurfaceWaterDepthFilter {
                max_water_depth: v
                    .get("max_water_depth")
                    .and_then(Value::as_i64)
                    .unwrap_or(0) as i32,
            }),
            "cuboid" => Ok(PlacementModifier::Cuboid {
                x: IntProvider::from_json(v.get("x").unwrap_or(&Value::Null))?,
                y: IntProvider::from_json(v.get("y").unwrap_or(&Value::Null))?,
                z: IntProvider::from_json(v.get("z").unwrap_or(&Value::Null))?,
            }),
            other => Err(WorldError::Unsupported(format!(
                "PlacementModifier {other}"
            ))),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn modify(
        &self,
        level: &dyn LevelView,
        random: &mut WorldgenRandom,
        origin: [i32; 3],
        top_feature: Option<&str>,
        biome_features: &BiomeFeatures,
        out: &mut Vec<[i32; 3]>,
    ) {
        let data = level.data();
        match self {
            PlacementModifier::Biome => {
                let Some(top) = top_feature else {
                    return;
                };
                let biome = level.biome_at(origin[0], origin[1], origin[2]);
                if biome_features.has_feature(&biome, top) {
                    out.push(origin);
                }
            }
            PlacementModifier::BlockPredicateFilter { predicate } => {
                if predicate.test(level, origin[0], origin[1], origin[2]) {
                    out.push(origin);
                }
            }
            PlacementModifier::Count { count } => {
                let n = count.sample(random);
                for _ in 0..n.max(0) {
                    out.push(origin);
                }
            }
            PlacementModifier::CountOnEveryLayer { count } => {
                let mut layer = 0;
                loop {
                    let mut found_any = false;
                    let n = count.sample(random);
                    for _ in 0..n.max(0) {
                        let x = random.next_int_bound(16) + origin[0];
                        let z = random.next_int_bound(16) + origin[2];
                        let start_y = level.get_height(HeightmapType::MotionBlocking, x, z);
                        let y = find_on_ground_y(level, data, x, start_y, z, layer);
                        if y != i32::MAX {
                            out.push([x, y, z]);
                            found_any = true;
                        }
                    }
                    layer += 1;
                    if !found_any {
                        break;
                    }
                }
            }
            PlacementModifier::EnvironmentScan {
                direction,
                target,
                allowed,
                max_steps,
            } => {
                let off = crate::decoration::predicates::DIR_OFFSETS[*direction];
                let mut pos = origin;
                if allowed.test(level, pos[0], pos[1], pos[2]) {
                    for _ in 0..*max_steps {
                        if target.test(level, pos[0], pos[1], pos[2]) {
                            out.push(pos);
                            return;
                        }
                        pos = [pos[0] + off[0], pos[1] + off[1], pos[2] + off[2]];
                        if level.is_outside_build_height(pos[1]) {
                            return;
                        }
                        if !allowed.test(level, pos[0], pos[1], pos[2]) {
                            break;
                        }
                    }
                    if target.test(level, pos[0], pos[1], pos[2]) {
                        out.push(pos);
                    }
                }
            }
            PlacementModifier::FixedPlacement { positions } => {
                let cx = origin[0].div_euclid(16);
                let cz = origin[2].div_euclid(16);
                for p in positions {
                    if cx == p[0].div_euclid(16) && cz == p[2].div_euclid(16) {
                        out.push(*p);
                    }
                }
            }
            PlacementModifier::HeightRange { height } => {
                let min_y = level.anchor_min_y_resolved();
                let h = level.anchor_height_resolved();
                let sea = level.sea_level();
                let y = height.sample(random, min_y, h, sea);
                out.push([origin[0], y, origin[2]]);
            }
            PlacementModifier::Heightmap { heightmap } => {
                let h = level.get_height(*heightmap, origin[0], origin[2]);
                if h > level.min_y() {
                    out.push([origin[0], h, origin[2]]);
                }
            }
            PlacementModifier::InSquare => {
                let x = random.next_int_bound(16) + origin[0];
                let z = random.next_int_bound(16) + origin[2];
                out.push([x, origin[1], z]);
            }
            PlacementModifier::NoiseBasedCount {
                noise_to_count_ratio,
                noise_factor,
                noise_offset,
            } => {
                let noise = biome_info_noise().get2(
                    origin[0] as f64 / *noise_factor,
                    origin[2] as f64 / *noise_factor,
                ) as f64;
                let count =
                    ((noise + *noise_offset) * (*noise_to_count_ratio) as f64).ceil() as i32;
                for _ in 0..count.max(0) {
                    out.push(origin);
                }
            }
            PlacementModifier::NoiseThresholdCount {
                noise_level,
                below_noise,
                above_noise,
            } => {
                let noise = biome_info_noise()
                    .get2(origin[0] as f64 / 200.0, origin[2] as f64 / 200.0)
                    as f64;
                let count = if noise < *noise_level {
                    *below_noise
                } else {
                    *above_noise
                };
                for _ in 0..count.max(0) {
                    out.push(origin);
                }
            }
            PlacementModifier::Offset { x, y, z } => {
                let ox = x.sample(random);
                let oy = y.sample(random);
                let oz = z.sample(random);
                out.push([origin[0] + ox, origin[1] + oy, origin[2] + oz]);
            }
            PlacementModifier::RandomChance { chance } => {
                if random.next_float() < *chance {
                    out.push(origin);
                }
            }
            PlacementModifier::RandomlySelected { placements } => {
                if placements.is_empty() {
                    return;
                }
                let idx = random.next_int_bound(placements.len() as i32) as usize;
                placements[idx].modify(level, random, origin, top_feature, biome_features, out);
            }
            PlacementModifier::RarityFilter { chance } => {
                if random.next_float() < 1.0f32 / (*chance as f32) {
                    out.push(origin);
                }
            }
            PlacementModifier::SurfaceRelativeThresholdFilter {
                heightmap,
                min_inclusive,
                max_inclusive,
            } => {
                let surface = level.get_height(*heightmap, origin[0], origin[2]) as i64;
                let min_y = surface + *min_inclusive as i64;
                let max_y = surface + *max_inclusive as i64;
                let y = origin[1] as i64;
                if min_y <= y && y <= max_y {
                    out.push(origin);
                }
            }
            PlacementModifier::SurfaceWaterDepthFilter { max_water_depth } => {
                let ocean = level.get_height(HeightmapType::OceanFloor, origin[0], origin[2]);
                let surface = level.get_height(HeightmapType::WorldSurface, origin[0], origin[2]);
                if surface - ocean <= *max_water_depth {
                    out.push(origin);
                }
            }
            PlacementModifier::Cuboid { x, y, z } => {
                let nx = x.sample(random).max(1);
                let ny = y.sample(random).max(1);
                let nz = z.sample(random).max(1);
                for _ in 0..nx {
                    for _ in 0..ny {
                        for _ in 0..nz {
                            out.push(origin);
                        }
                    }
                }
            }
        }
    }
}

fn find_on_ground_y(
    level: &dyn LevelView,
    data: &VanillaData,
    x: i32,
    y_start: i32,
    z: i32,
    layer_to_place_on: i32,
) -> i32 {
    let is_empty = |state: u32| {
        data.blocks.is_air(state)
            || data.blocks.name(state) == "minecraft:water"
            || data.blocks.name(state) == "minecraft:lava"
    };
    let mut current_layer = 0;
    let mut current_block = level.get_block(x, y_start, z);
    let mut y = y_start;
    while y >= level.min_y() + 1 {
        let below = level.get_block(x, y - 1, z);
        if !is_empty(below)
            && is_empty(current_block)
            && data.blocks.name(below) != "minecraft:bedrock"
        {
            if current_layer == layer_to_place_on {
                return y;
            }
            current_layer += 1;
        }
        current_block = below;
        y -= 1;
    }
    i32::MAX
}

/// `FeaturePlacer.place` / `placeWithBiomeCheck` (explicit-stack DFS over
/// placement modifiers).
#[allow(clippy::too_many_arguments)]
pub fn place_with_biome_check(
    level: &mut dyn LevelView,
    reg: &crate::decoration::features::FeatureRegistry,
    pf: &crate::decoration::features::PlacedFeature,
    random: &mut WorldgenRandom,
    origin: [i32; 3],
) -> bool {
    let biome_check = true;
    place_inner(level, reg, pf, random, origin, biome_check)
}

pub fn place_no_biome_check(
    level: &mut dyn LevelView,
    reg: &crate::decoration::features::FeatureRegistry,
    pf: &crate::decoration::features::PlacedFeature,
    random: &mut WorldgenRandom,
    origin: [i32; 3],
) -> bool {
    place_inner(level, reg, pf, random, origin, false)
}

fn place_inner(
    level: &mut dyn LevelView,
    reg: &crate::decoration::features::FeatureRegistry,
    pf: &crate::decoration::features::PlacedFeature,
    random: &mut WorldgenRandom,
    origin: [i32; 3],
    biome_check: bool,
) -> bool {
    let top_feature = if biome_check {
        Some(pf.id.as_str())
    } else {
        None
    };
    if pf.placement.is_empty() {
        return pf
            .feature
            .place(level, reg, random, origin[0], origin[1], origin[2]);
    }
    let mut positions: Vec<[i32; 3]> = vec![origin];
    let mut modifier_indices: Vec<usize> = vec![0];
    let mut placed_any = false;
    let mut modified: Vec<[i32; 3]> = Vec::new();
    while let Some(pos) = positions.pop() {
        let mi = modifier_indices.pop().unwrap();
        let modifier = &pf.placement[mi];
        modified.clear();
        modifier.modify(
            &*level,
            random,
            pos,
            top_feature,
            reg.biome_features(),
            &mut modified,
        );
        let next = mi + 1;
        if std::env::var("QEXED_FDEBUG").ok().as_deref() == Some(pf.id.as_str()) {
            eprintln!(
                "  [{}] mi={} pos={:?} modified={:?} biome={} top={:?}",
                pf.id,
                mi,
                pos,
                modified,
                level.biome_at(pos[0], pos[1], pos[2]),
                top_feature
            );
        }
        if next < pf.placement.len() {
            for i in (0..modified.len()).rev() {
                positions.push(modified[i]);
                modifier_indices.push(next);
            }
        } else {
            for p in modified.iter() {
                placed_any |= pf.feature.place(level, reg, random, p[0], p[1], p[2]);
            }
        }
    }
    placed_any
}
