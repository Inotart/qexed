//! `tree` configured feature: `TreeFeature`, trunk placers, foliage placers,
//! feature sizes, root placers and tree decorators (26.4.1).

use std::collections::HashSet;

use serde_json::Value;

use crate::data::VanillaData;
use crate::decoration::block_updates::update_shape;
use crate::decoration::direction::{Axis, DIRECTIONS, Direction, HORIZONTAL};
use crate::decoration::features::{FeatureRegistry, ParsedFeature};
use crate::decoration::level_view::{HeightmapType, LevelView, fluid_is_source};
use crate::decoration::predicates::HolderSet;
use crate::decoration::providers::IntProvider;
use crate::decoration::state_provider::BlockStateProvider;
use crate::error::{WorldError, WorldResult};
use crate::math::{mth_cos, mth_floor, mth_sin};
use crate::noise::random::WorldgenRandom;

type Pos = [i32; 3];

// ---------------------------------------------------------------------------
// Configuration types
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub struct TreeConfig {
    trunk_provider: BlockStateProvider,
    trunk_placer: TrunkPlacer,
    foliage_provider: BlockStateProvider,
    foliage_placer: FoliagePlacer,
    root_placer: Option<RootPlacer>,
    minimum_size: FeatureSize,
    decorators: Vec<TreeDecorator>,
    ignore_vines: bool,
    below_trunk_provider: BlockStateProvider,
}

#[derive(Debug)]
struct TrunkPlacer {
    base_height: i32,
    height_rand_a: i32,
    height_rand_b: i32,
    kind: TrunkKind,
}

#[derive(Debug)]
enum TrunkKind {
    Straight {
        trunk_width: IntProvider,
    },
    Bending {
        min_height_for_leaves: i32,
        bend_length: IntProvider,
    },
    Cherry {
        branch_count: IntProvider,
        branch_horizontal_length: IntProvider,
        branch_start_offset_from_top: (i32, i32),
        branch_end_offset_from_top: IntProvider,
    },
    DarkOak,
    Fancy,
    Forking,
    Giant,
    MegaJungle,
    Poplar {
        trunk_height_above_branches: IntProvider,
        branch_amount: IntProvider,
    },
    UpwardsBranching {
        extra_branch_steps: IntProvider,
        place_branch_per_log_probability: f32,
        extra_branch_length: IntProvider,
        can_grow_through: HolderSet,
    },
}

#[derive(Debug)]
struct FoliagePlacer {
    radius: IntProvider,
    offset: IntProvider,
    kind: FoliageKind,
}

#[derive(Debug)]
enum FoliageKind {
    Blob {
        height: i32,
    },
    Bush {
        height: i32,
    },
    Fancy {
        height: i32,
    },
    Acacia,
    Cherry {
        height: IntProvider,
        wide_bottom_layer_hole_chance: f32,
        corner_hole_chance: f32,
        hanging_leaves_chance: f32,
        hanging_leaves_extension_chance: f32,
    },
    DarkOak,
    MegaJungle {
        height: i32,
    },
    MegaPine {
        crown_height: IntProvider,
    },
    Pine {
        height: IntProvider,
    },
    Poplar {
        height: IntProvider,
        side_hole_chance: f32,
    },
    RandomSpread {
        foliage_height: IntProvider,
        leaf_placement_attempts: i32,
    },
    Spruce {
        trunk_height: IntProvider,
    },
}

#[derive(Debug)]
enum FeatureSize {
    Two {
        limit: i32,
        lower: i32,
        upper: i32,
        min_clipped: Option<i32>,
    },
    Three {
        limit: i32,
        upper_limit: i32,
        lower: i32,
        middle: i32,
        upper: i32,
        min_clipped: Option<i32>,
    },
}

impl FeatureSize {
    fn get_size_at_height(&self, tree_height: i32, yo: i32) -> i32 {
        match self {
            FeatureSize::Two {
                limit,
                lower,
                upper,
                ..
            } => {
                if yo < *limit {
                    *lower
                } else {
                    *upper
                }
            }
            FeatureSize::Three {
                limit,
                upper_limit,
                lower,
                middle,
                upper,
                ..
            } => {
                if yo < *limit {
                    *lower
                } else if yo >= tree_height - *upper_limit {
                    *upper
                } else {
                    *middle
                }
            }
        }
    }

    fn min_clipped_height(&self) -> Option<i32> {
        match self {
            FeatureSize::Two { min_clipped, .. } | FeatureSize::Three { min_clipped, .. } => {
                *min_clipped
            }
        }
    }
}

#[derive(Debug)]
struct AboveRootPlacement {
    provider: BlockStateProvider,
    chance: f32,
}

#[derive(Debug)]
struct RootPlacer {
    trunk_offset_y: IntProvider,
    root_provider: BlockStateProvider,
    above_root: Option<AboveRootPlacement>,
    kind: RootKind,
}

#[derive(Debug)]
enum RootKind {
    Mangrove {
        can_grow_through: HolderSet,
        muddy_roots_in: HolderSet,
        muddy_roots_provider: BlockStateProvider,
        max_root_width: i32,
        max_root_length: i32,
        random_skew_chance: f32,
    },
}

#[derive(Debug)]
enum TreeDecorator {
    AlterGround {
        provider: BlockStateProvider,
    },
    AttachedToLeaves {
        probability: f32,
        exclusion_radius_xz: i32,
        exclusion_radius_y: i32,
        block_provider: BlockStateProvider,
        required_empty_blocks: i32,
        directions: Vec<Direction>,
    },
    AttachedToLogs {
        probability: f32,
        block_provider: BlockStateProvider,
        directions: Vec<Direction>,
    },
    Beehive {
        probability: f32,
    },
    Cocoa {
        probability: f32,
    },
    CreakingHeart {
        probability: f32,
    },
    LeaveVine {
        probability: f32,
    },
    PaleMoss {
        leaves_probability: f32,
        trunk_probability: f32,
        ground_probability: f32,
    },
    PlaceOnGround {
        tries: i32,
        radius: i32,
        height: i32,
        provider: BlockStateProvider,
    },
    ShelfMushroom {
        probability: f32,
    },
    TrunkVine,
}

#[derive(Debug, Clone, Copy)]
struct FoliageAttachment {
    pos: Pos,
    radius_offset_xz: i32,
    foliage_height_offset: i32,
    size_x: i32,
    size_z: i32,
}

impl FoliageAttachment {
    fn new(pos: Pos, radius_offset_xz: i32, double_trunk: bool) -> Self {
        let size = if double_trunk { 2 } else { 1 };
        Self {
            pos,
            radius_offset_xz,
            foliage_height_offset: 0,
            size_x: size,
            size_z: size,
        }
    }

    fn with_size(pos: Pos, radius_offset_xz: i32, size_x: i32, size_z: i32) -> Self {
        Self {
            pos,
            radius_offset_xz,
            foliage_height_offset: 0,
            size_x,
            size_z,
        }
    }

    fn double_trunk(&self) -> bool {
        self.size_x == 2 && self.size_z == 2
    }
}

// ---------------------------------------------------------------------------
// Parsing
// ---------------------------------------------------------------------------

fn j_i32(v: &Value, key: &str, default: i32) -> i32 {
    v.get(key)
        .and_then(Value::as_i64)
        .map(|n| n as i32)
        .unwrap_or(default)
}

fn j_f32(v: &Value, key: &str, default: f32) -> f32 {
    v.get(key)
        .and_then(Value::as_f64)
        .map(|n| n as f32)
        .unwrap_or(default)
}

fn opt_i32(v: &Value, key: &str) -> Option<i32> {
    v.get(key).and_then(Value::as_i64).map(|n| n as i32)
}

fn opt_ip(v: &Value, key: &str, default: i32) -> WorldResult<IntProvider> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(IntProvider::Constant(default)),
        Some(x) => IntProvider::from_json(x),
    }
}

fn req_ip(v: &Value, key: &str) -> WorldResult<IntProvider> {
    let x = v
        .get(key)
        .ok_or_else(|| WorldError::Data(format!("missing int provider field {key}")))?;
    IntProvider::from_json(x)
}

fn req_provider(data: &VanillaData, v: &Value, key: &str) -> WorldResult<BlockStateProvider> {
    let x = v
        .get(key)
        .ok_or_else(|| WorldError::Data(format!("missing provider field {key}")))?;
    BlockStateProvider::from_json(data, x)
}

fn uniform_bounds(v: &Value) -> WorldResult<(i32, i32)> {
    if let Some(n) = v.as_i64() {
        return Ok((n as i32, n as i32));
    }
    Ok((j_i32(v, "min_inclusive", 0), j_i32(v, "max_inclusive", 0)))
}

fn sample_uniform(random: &mut WorldgenRandom, min: i32, max: i32) -> i32 {
    random.next_int_between_inclusive(min, max)
}

fn parse_directions(v: Option<&Value>) -> Vec<Direction> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(Direction::from_name)
                .collect()
        })
        .unwrap_or_default()
}

fn parse_trunk_placer(v: &Value) -> WorldResult<TrunkPlacer> {
    let ty = v.get("type").and_then(Value::as_str).unwrap_or("");
    let short = ty.strip_prefix("minecraft:").unwrap_or(ty);
    let base_height = j_i32(v, "base_height", 0);
    let height_rand_a = j_i32(v, "height_rand_a", 0);
    let height_rand_b = j_i32(v, "height_rand_b", 0);
    let kind = match short {
        "straight_trunk_placer" => TrunkKind::Straight {
            trunk_width: opt_ip(v, "trunk_width", 1)?,
        },
        "bending_trunk_placer" => TrunkKind::Bending {
            min_height_for_leaves: j_i32(v, "min_height_for_leaves", 1),
            bend_length: req_ip(v, "bend_length")?,
        },
        "cherry_trunk_placer" => {
            let start = v
                .get("branch_start_offset_from_top")
                .ok_or_else(|| WorldError::Data("cherry: branch_start_offset_from_top".into()))?;
            let (start_min, start_max) = uniform_bounds(start)?;
            TrunkKind::Cherry {
                branch_count: req_ip(v, "branch_count")?,
                branch_horizontal_length: req_ip(v, "branch_horizontal_length")?,
                branch_start_offset_from_top: (start_min, start_max),
                branch_end_offset_from_top: req_ip(v, "branch_end_offset_from_top")?,
            }
        }
        "dark_oak_trunk_placer" => TrunkKind::DarkOak,
        "fancy_trunk_placer" => TrunkKind::Fancy,
        "forking_trunk_placer" => TrunkKind::Forking,
        "giant_trunk_placer" => TrunkKind::Giant,
        "mega_jungle_trunk_placer" => TrunkKind::MegaJungle,
        "poplar_trunk_placer" => TrunkKind::Poplar {
            trunk_height_above_branches: req_ip(v, "trunk_height_above_branches")?,
            branch_amount: req_ip(v, "branch_amount")?,
        },
        "upwards_branching_trunk_placer" => TrunkKind::UpwardsBranching {
            extra_branch_steps: req_ip(v, "extra_branch_steps")?,
            place_branch_per_log_probability: j_f32(v, "place_branch_per_log_probability", 0.0),
            extra_branch_length: req_ip(v, "extra_branch_length")?,
            can_grow_through: HolderSet::from_json(
                v.get("can_grow_through").unwrap_or(&Value::Null),
            )?,
        },
        other => {
            return Err(WorldError::Unsupported(format!("trunk placer {other}")));
        }
    };
    Ok(TrunkPlacer {
        base_height,
        height_rand_a,
        height_rand_b,
        kind,
    })
}

fn parse_foliage_placer(v: &Value) -> WorldResult<FoliagePlacer> {
    let ty = v.get("type").and_then(Value::as_str).unwrap_or("");
    let short = ty.strip_prefix("minecraft:").unwrap_or(ty);
    let radius = req_ip(v, "radius")?;
    let offset = req_ip(v, "offset")?;
    let kind = match short {
        "blob_foliage_placer" => FoliageKind::Blob {
            height: j_i32(v, "height", 0),
        },
        "bush_foliage_placer" => FoliageKind::Bush {
            height: j_i32(v, "height", 0),
        },
        "fancy_foliage_placer" => FoliageKind::Fancy {
            height: j_i32(v, "height", 0),
        },
        "acacia_foliage_placer" => FoliageKind::Acacia,
        "cherry_foliage_placer" => FoliageKind::Cherry {
            height: req_ip(v, "height")?,
            wide_bottom_layer_hole_chance: j_f32(v, "wide_bottom_layer_hole_chance", 0.0),
            corner_hole_chance: j_f32(v, "corner_hole_chance", 0.0),
            hanging_leaves_chance: j_f32(v, "hanging_leaves_chance", 0.0),
            hanging_leaves_extension_chance: j_f32(v, "hanging_leaves_extension_chance", 0.0),
        },
        "dark_oak_foliage_placer" => FoliageKind::DarkOak,
        "jungle_foliage_placer" | "mega_jungle_foliage_placer" => FoliageKind::MegaJungle {
            height: j_i32(v, "height", 0),
        },
        "mega_pine_foliage_placer" => FoliageKind::MegaPine {
            crown_height: req_ip(v, "crown_height")?,
        },
        "pine_foliage_placer" => FoliageKind::Pine {
            height: req_ip(v, "height")?,
        },
        "poplar_foliage_placer" => FoliageKind::Poplar {
            height: req_ip(v, "height")?,
            side_hole_chance: j_f32(v, "side_hole_chance", 0.0),
        },
        "random_spread_foliage_placer" => FoliageKind::RandomSpread {
            foliage_height: req_ip(v, "foliage_height")?,
            leaf_placement_attempts: j_i32(v, "leaf_placement_attempts", 0),
        },
        "spruce_foliage_placer" => FoliageKind::Spruce {
            trunk_height: req_ip(v, "trunk_height")?,
        },
        other => {
            return Err(WorldError::Unsupported(format!("foliage placer {other}")));
        }
    };
    Ok(FoliagePlacer {
        radius,
        offset,
        kind,
    })
}

fn parse_feature_size(v: &Value) -> WorldResult<FeatureSize> {
    let ty = v.get("type").and_then(Value::as_str).unwrap_or("");
    let short = ty.strip_prefix("minecraft:").unwrap_or(ty);
    match short {
        "two_layers_feature_size" => Ok(FeatureSize::Two {
            limit: j_i32(v, "limit", 1),
            lower: j_i32(v, "lower_size", 0),
            upper: j_i32(v, "upper_size", 1),
            min_clipped: opt_i32(v, "min_clipped_height"),
        }),
        "three_layers_feature_size" => Ok(FeatureSize::Three {
            limit: j_i32(v, "limit", 1),
            upper_limit: j_i32(v, "upper_limit", 1),
            lower: j_i32(v, "lower_size", 0),
            middle: j_i32(v, "middle_size", 1),
            upper: j_i32(v, "upper_size", 1),
            min_clipped: opt_i32(v, "min_clipped_height"),
        }),
        other => Err(WorldError::Unsupported(format!("feature size {other}"))),
    }
}

fn parse_root_placer(data: &VanillaData, v: &Value) -> WorldResult<RootPlacer> {
    let ty = v.get("type").and_then(Value::as_str).unwrap_or("");
    let short = ty.strip_prefix("minecraft:").unwrap_or(ty);
    match short {
        "mangrove_root_placer" => {
            let above_root = match v.get("above_root_placement") {
                Some(Value::Object(_)) => {
                    let a = v.get("above_root_placement").unwrap();
                    Some(AboveRootPlacement {
                        provider: BlockStateProvider::from_json(
                            data,
                            a.get("above_root_provider").unwrap_or(&Value::Null),
                        )?,
                        chance: j_f32(a, "above_root_placement_chance", 0.0),
                    })
                }
                _ => None,
            };
            let m = v
                .get("mangrove_root_placement")
                .ok_or_else(|| WorldError::Data("missing mangrove_root_placement".into()))?;
            Ok(RootPlacer {
                trunk_offset_y: req_ip(v, "trunk_offset_y")?,
                root_provider: req_provider(data, v, "root_provider")?,
                above_root,
                kind: RootKind::Mangrove {
                    can_grow_through: HolderSet::from_json(
                        m.get("can_grow_through").unwrap_or(&Value::Null),
                    )?,
                    muddy_roots_in: HolderSet::from_json(
                        m.get("muddy_roots_in").unwrap_or(&Value::Null),
                    )?,
                    muddy_roots_provider: req_provider(data, m, "muddy_roots_provider")?,
                    max_root_width: j_i32(m, "max_root_width", 1),
                    max_root_length: j_i32(m, "max_root_length", 1),
                    random_skew_chance: j_f32(m, "random_skew_chance", 0.0),
                },
            })
        }
        other => Err(WorldError::Unsupported(format!("root placer {other}"))),
    }
}

fn parse_decorator(data: &VanillaData, v: &Value) -> WorldResult<TreeDecorator> {
    let ty = v.get("type").and_then(Value::as_str).unwrap_or("");
    let short = ty.strip_prefix("minecraft:").unwrap_or(ty);
    match short {
        "alter_ground" => Ok(TreeDecorator::AlterGround {
            provider: req_provider(data, v, "provider")?,
        }),
        "attached_to_leaves" => Ok(TreeDecorator::AttachedToLeaves {
            probability: j_f32(v, "probability", 0.0),
            exclusion_radius_xz: j_i32(v, "exclusion_radius_xz", 0),
            exclusion_radius_y: j_i32(v, "exclusion_radius_y", 0),
            block_provider: req_provider(data, v, "block_provider")?,
            required_empty_blocks: j_i32(v, "required_empty_blocks", 1),
            directions: parse_directions(v.get("directions")),
        }),
        "attached_to_logs" => Ok(TreeDecorator::AttachedToLogs {
            probability: j_f32(v, "probability", 0.0),
            block_provider: req_provider(data, v, "block_provider")?,
            directions: parse_directions(v.get("directions")),
        }),
        "beehive" => Ok(TreeDecorator::Beehive {
            probability: j_f32(v, "probability", 0.0),
        }),
        "cocoa" => Ok(TreeDecorator::Cocoa {
            probability: j_f32(v, "probability", 0.0),
        }),
        "creaking_heart" => Ok(TreeDecorator::CreakingHeart {
            probability: j_f32(v, "probability", 0.0),
        }),
        "leave_vine" => Ok(TreeDecorator::LeaveVine {
            probability: j_f32(v, "probability", 0.0),
        }),
        "pale_moss" => Ok(TreeDecorator::PaleMoss {
            leaves_probability: j_f32(v, "leaves_probability", 0.0),
            trunk_probability: j_f32(v, "trunk_probability", 0.0),
            ground_probability: j_f32(v, "ground_probability", 0.0),
        }),
        "place_on_ground" => Ok(TreeDecorator::PlaceOnGround {
            tries: j_i32(v, "tries", 128),
            radius: j_i32(v, "radius", 2),
            height: j_i32(v, "height", 1),
            provider: req_provider(data, v, "block_state_provider")?,
        }),
        "shelf_mushroom" => Ok(TreeDecorator::ShelfMushroom {
            probability: j_f32(v, "probability", 0.0),
        }),
        "trunk_vine" => Ok(TreeDecorator::TrunkVine),
        other => Err(WorldError::Unsupported(format!("tree decorator {other}"))),
    }
}

pub fn parse_tree(data: &VanillaData, config: &Value) -> WorldResult<ParsedFeature> {
    let trunk_placer = parse_trunk_placer(
        config
            .get("trunk_placer")
            .ok_or_else(|| WorldError::Data("tree: missing trunk_placer".into()))?,
    )?;
    let foliage_placer = parse_foliage_placer(
        config
            .get("foliage_placer")
            .ok_or_else(|| WorldError::Data("tree: missing foliage_placer".into()))?,
    )?;
    let minimum_size = parse_feature_size(
        config
            .get("minimum_size")
            .ok_or_else(|| WorldError::Data("tree: missing minimum_size".into()))?,
    )?;
    let root_placer = match config.get("root_placer") {
        Some(v) if !v.is_null() => Some(parse_root_placer(data, v)?),
        _ => None,
    };
    let mut decorators = Vec::new();
    if let Some(arr) = config.get("decorators").and_then(Value::as_array) {
        for d in arr {
            decorators.push(parse_decorator(data, d)?);
        }
    }
    Ok(ParsedFeature::Tree(TreeConfig {
        trunk_provider: req_provider(data, config, "trunk_provider")?,
        trunk_placer,
        foliage_provider: req_provider(data, config, "foliage_provider")?,
        foliage_placer,
        root_placer,
        minimum_size,
        decorators,
        ignore_vines: config
            .get("ignore_vines")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        below_trunk_provider: req_provider(data, config, "below_trunk_provider")?,
    }))
}

// ---------------------------------------------------------------------------
// Java HashSet<BlockPos> iteration order emulation
// ---------------------------------------------------------------------------

fn pos_hash(p: Pos) -> i32 {
    p[1].wrapping_add(p[2].wrapping_mul(31))
        .wrapping_mul(31)
        .wrapping_add(p[0])
}

/// Returns the iteration order of a `java.util.HashSet<BlockPos>` containing
/// `items` in insertion order.
fn hashset_order(items: &[Pos]) -> Vec<Pos> {
    let n = items.len();
    if n == 0 {
        return Vec::new();
    }
    let mut cap: usize = 16;
    while n > cap * 3 / 4 {
        cap <<= 1;
    }
    let mask = (cap - 1) as u32;
    let mut v: Vec<(u32, Pos)> = items
        .iter()
        .map(|&p| {
            let h = pos_hash(p);
            let spread = (h ^ ((h as u32) >> 16) as i32) as u32;
            (spread & mask, p)
        })
        .collect();
    v.sort_by_key(|x| x.0);
    v.into_iter().map(|x| x.1).collect()
}

fn sorted_by_y(items: &[Pos]) -> Vec<Pos> {
    let mut v = hashset_order(items);
    v.sort_by_key(|p| p[1]);
    v
}

/// `Util.shuffle(List, RandomSource)`.
fn shuffle<T>(list: &mut [T], random: &mut WorldgenRandom) {
    let mut i = list.len();
    while i > 1 {
        let j = random.next_int_bound(i as i32) as usize;
        i -= 1;
        if j != i {
            list.swap(j, i);
        }
    }
}

fn shuffled_copy<T: Clone>(list: &[T], random: &mut WorldgenRandom) -> Vec<T> {
    let mut v = list.to_vec();
    shuffle(&mut v, random);
    v
}

// ---------------------------------------------------------------------------
// Small geometry helpers
// ---------------------------------------------------------------------------

fn move_dir(p: Pos, d: Direction, n: i32) -> Pos {
    [
        p[0] + d.step_x() * n,
        p[1] + d.step_y() * n,
        p[2] + d.step_z() * n,
    ]
}

fn rel(p: Pos, d: Direction) -> Pos {
    [p[0] + d.step_x(), p[1] + d.step_y(), p[2] + d.step_z()]
}

fn manhattan(a: Pos, b: Pos) -> i32 {
    (a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] - b[2]).abs()
}

fn between_closed(min: Pos, max: Pos) -> Vec<Pos> {
    let (x0, x1) = (min[0].min(max[0]), min[0].max(max[0]));
    let (y0, y1) = (min[1].min(max[1]), min[1].max(max[1]));
    let (z0, z1) = (min[2].min(max[2]), min[2].max(max[2]));
    let mut out = Vec::new();
    for z in z0..=z1 {
        for y in y0..=y1 {
            for x in x0..=x1 {
                out.push([x, y, z]);
            }
        }
    }
    out
}

fn axis_dir_positive(d: Direction) -> bool {
    matches!(d, Direction::Up | Direction::South | Direction::East)
}

fn get_optional_distance_at(data: &VanillaData, state: u32) -> Option<i32> {
    let name = data.blocks.name(state);
    if data
        .block_tags
        .contains("minecraft:prevents_nearby_leaf_decay", name)
    {
        return Some(0);
    }
    data.blocks
        .prop_str(state, "distance")
        .and_then(|s| s.parse::<i32>().ok())
}

// ---------------------------------------------------------------------------
// Voxel shape for updateLeaves / updateShapeAtEdge
// ---------------------------------------------------------------------------

struct VoxelShape {
    xs: usize,
    ys: usize,
    zs: usize,
    bits: Vec<bool>,
}

impl VoxelShape {
    fn new(xs: usize, ys: usize, zs: usize) -> Self {
        Self {
            xs,
            ys,
            zs,
            bits: vec![false; xs * ys * zs],
        }
    }

    fn idx(&self, x: i32, y: i32, z: i32) -> Option<usize> {
        if x < 0 || y < 0 || z < 0 {
            return None;
        }
        let (x, y, z) = (x as usize, y as usize, z as usize);
        if x >= self.xs || y >= self.ys || z >= self.zs {
            return None;
        }
        Some((y * self.zs + z) * self.xs + x)
    }

    fn is_full(&self, x: i32, y: i32, z: i32) -> bool {
        self.idx(x, y, z).map(|i| self.bits[i]).unwrap_or(false)
    }

    fn fill(&mut self, x: i32, y: i32, z: i32) {
        if let Some(i) = self.idx(x, y, z) {
            self.bits[i] = true;
        }
    }

    fn size(&self, axis: usize) -> usize {
        match axis {
            0 => self.xs,
            1 => self.ys,
            _ => self.zs,
        }
    }
}

/// `AxisCycle.cycle(x, y, z, axis)` for cycle 0=NONE, 1=FORWARD, 2=BACKWARD.
fn axis_cycle_vals(cycle: usize, x: i32, y: i32, z: i32) -> [i32; 3] {
    match cycle {
        0 => [x, y, z],
        1 => [z, x, y],
        _ => [y, z, x],
    }
}

fn axis_cycle_axis(cycle: usize, axis: usize) -> usize {
    match cycle {
        0 => axis,
        1 => (axis + 1) % 3,
        _ => (axis + 2) % 3,
    }
}

fn axis_cycle_inverse(cycle: usize) -> usize {
    match cycle {
        0 => 0,
        1 => 2,
        _ => 1,
    }
}

fn direction_for(axis: usize, positive: bool) -> Direction {
    match (axis, positive) {
        (0, false) => Direction::West,
        (0, true) => Direction::East,
        (1, false) => Direction::Down,
        (1, true) => Direction::Up,
        (2, false) => Direction::North,
        _ => Direction::South,
    }
}

/// `DiscreteVoxelShape.forAllFaces`.
fn for_each_face(shape: &VoxelShape, mut f: impl FnMut(Direction, i32, i32, i32)) {
    for transform in 0..3usize {
        let inv = axis_cycle_inverse(transform);
        let c_axis = axis_cycle_axis(inv, 2);
        let a_size = shape.size(axis_cycle_axis(inv, 0));
        let b_size = shape.size(axis_cycle_axis(inv, 1));
        let c_size = shape.size(c_axis);
        let negative = direction_for(c_axis, false);
        let positive = direction_for(c_axis, true);
        for a in 0..a_size as i32 {
            for b in 0..b_size as i32 {
                let mut last_full = false;
                for c in 0..=(c_size as i32) {
                    let full = if c != c_size as i32 {
                        let v = axis_cycle_vals(inv, a, b, c);
                        shape.is_full(v[0], v[1], v[2])
                    } else {
                        false
                    };
                    if !last_full && full {
                        let v = axis_cycle_vals(inv, a, b, c);
                        f(negative, v[0], v[1], v[2]);
                    }
                    if last_full && !full {
                        let v = axis_cycle_vals(inv, a, b, c - 1);
                        f(positive, v[0], v[1], v[2]);
                    }
                    last_full = full;
                }
            }
        }
    }
}

fn update_shape_at_edge(
    level: &mut dyn LevelView,
    shape: &VoxelShape,
    start_x: i32,
    start_y: i32,
    start_z: i32,
) {
    let lvl: &mut dyn LevelView = level;
    for_each_face(shape, |dir, fx, fy, fz| {
        let (px, py, pz) = (start_x + fx, start_y + fy, start_z + fz);
        let (nx, ny, nz) = dir.offset(px, py, pz);
        let state = lvl.get_block(px, py, pz);
        let neighbor_state = lvl.get_block(nx, ny, nz);
        let new_state = update_shape(lvl, state, px, py, pz, dir, neighbor_state);
        if new_state != state {
            lvl.set_block(px, py, pz, new_state);
        }
        let new_neighbor = update_shape(
            lvl,
            neighbor_state,
            nx,
            ny,
            nz,
            dir.get_opposite(),
            new_state,
        );
        if new_neighbor != neighbor_state {
            lvl.set_block(nx, ny, nz, new_neighbor);
        }
    });
}

// ---------------------------------------------------------------------------
// Tree builder
// ---------------------------------------------------------------------------

struct TreeBuilder<'a> {
    cfg: &'a TreeConfig,
    level: &'a mut dyn LevelView,
    reg: &'a FeatureRegistry,
    logs: Vec<Pos>,
    log_set: HashSet<Pos>,
    leaves: Vec<Pos>,
    leaf_set: HashSet<Pos>,
    roots: Vec<Pos>,
    root_set: HashSet<Pos>,
    decorations: Vec<Pos>,
    deco_set: HashSet<Pos>,
}

impl<'a> TreeBuilder<'a> {
    fn new(cfg: &'a TreeConfig, level: &'a mut dyn LevelView, reg: &'a FeatureRegistry) -> Self {
        Self {
            cfg,
            level,
            reg,
            logs: Vec::new(),
            log_set: HashSet::new(),
            leaves: Vec::new(),
            leaf_set: HashSet::new(),
            roots: Vec::new(),
            root_set: HashSet::new(),
            decorations: Vec::new(),
            deco_set: HashSet::new(),
        }
    }

    fn block(&self, p: Pos) -> u32 {
        self.level.get_block(p[0], p[1], p[2])
    }

    fn is_air(&self, p: Pos) -> bool {
        self.level.data().blocks.is_air(self.block(p))
    }

    fn is_vine(&self, p: Pos) -> bool {
        self.level.data().blocks.name(self.block(p)) == "minecraft:vine"
    }

    fn is_air_or_leaves(&self, p: Pos) -> bool {
        let data = self.level.data();
        let st = self.block(p);
        data.blocks.is_air(st)
            || data
                .block_tags
                .contains("minecraft:leaves", data.blocks.name(st))
    }

    /// `TreeFeature.validTreePos` (air or `#minecraft:replaceable_by_trees`).
    fn valid_tree_pos(&self, p: Pos) -> bool {
        let data = self.level.data();
        let st = self.block(p);
        data.blocks.is_air(st)
            || data
                .block_tags
                .contains("minecraft:replaceable_by_trees", data.blocks.name(st))
    }

    /// `TrunkPlacer.validTreePos` (virtual; UpwardsBranching also allows `can_grow_through`).
    fn trunk_valid_tree_pos(&self, p: Pos) -> bool {
        if self.valid_tree_pos(p) {
            return true;
        }
        if let TrunkKind::UpwardsBranching {
            can_grow_through, ..
        } = &self.cfg.trunk_placer.kind
        {
            let data = self.level.data();
            let st = self.block(p);
            return can_grow_through.matches(data.blocks.name(st), &data.block_tags);
        }
        false
    }

    /// `TrunkPlacer.isFree`.
    fn trunk_is_free(&self, p: Pos) -> bool {
        if self.trunk_valid_tree_pos(p) {
            return true;
        }
        let data = self.level.data();
        let st = self.block(p);
        data.block_tags
            .contains("minecraft:logs", data.blocks.name(st))
    }

    fn add_unique(set: &mut HashSet<Pos>, list: &mut Vec<Pos>, p: Pos) {
        if set.insert(p) {
            list.push(p);
        }
    }

    fn trunk_set(&mut self, p: Pos, state: u32) {
        Self::add_unique(&mut self.log_set, &mut self.logs, p);
        self.level.set_block(p[0], p[1], p[2], state);
    }

    fn root_set(&mut self, p: Pos, state: u32) {
        Self::add_unique(&mut self.root_set, &mut self.roots, p);
        self.level.set_block(p[0], p[1], p[2], state);
    }

    fn foliage_set(&mut self, p: Pos, state: u32) {
        Self::add_unique(&mut self.leaf_set, &mut self.leaves, p);
        self.level.set_block(p[0], p[1], p[2], state);
    }

    fn decoration_set(&mut self, p: Pos, state: u32) {
        Self::add_unique(&mut self.deco_set, &mut self.decorations, p);
        self.level.set_block(p[0], p[1], p[2], state);
    }

    fn place_log(&mut self, random: &mut WorldgenRandom, p: Pos, axis: Option<Axis>) -> bool {
        if self.trunk_valid_tree_pos(p) {
            let cfg = self.cfg;
            let mut state = cfg
                .trunk_provider
                .get_state(self.level, random, p[0], p[1], p[2]);
            if let Some(axis) = axis {
                state = self
                    .level
                    .data()
                    .blocks
                    .with_property(state, "axis", axis.name());
            }
            self.trunk_set(p, state);
            true
        } else {
            false
        }
    }

    fn place_log_if_free(&mut self, random: &mut WorldgenRandom, p: Pos) {
        if self.trunk_is_free(p) {
            self.place_log(random, p, None);
        }
    }

    fn place_below_trunk(&mut self, random: &mut WorldgenRandom, p: Pos) {
        let cfg = self.cfg;
        if let Some(state) = cfg
            .below_trunk_provider
            .get_optional_state(self.level, random, p[0], p[1], p[2])
        {
            self.trunk_set(p, state);
        }
    }

    fn try_place_leaf(&mut self, random: &mut WorldgenRandom, p: Pos) -> bool {
        let data = self.level.data();
        let cur = self.block(p);
        let persistent = data.blocks.prop_bool(cur, "persistent").unwrap_or(false);
        if !persistent && self.valid_tree_pos(p) {
            let cfg = self.cfg;
            let mut state = cfg
                .foliage_provider
                .get_state(self.level, random, p[0], p[1], p[2]);
            if data.blocks.prop_str(state, "waterlogged").is_some() {
                let waterlogged = self.level.is_water_at(p[0], p[1], p[2])
                    && fluid_is_source(data, self.level.get_block(p[0], p[1], p[2]));
                state = data.blocks.with_property(
                    state,
                    "waterlogged",
                    if waterlogged { "true" } else { "false" },
                );
            }
            self.foliage_set(p, state);
            true
        } else {
            false
        }
    }

    // -----------------------------------------------------------------------
    // Main placement
    // -----------------------------------------------------------------------

    fn do_place(&mut self, random: &mut WorldgenRandom, origin: Pos) -> bool {
        let cfg = self.cfg;
        let tree_height = cfg.trunk_placer.tree_height(random);
        let foliage_height = cfg.foliage_placer.foliage_height(random, tree_height);
        let trunk_height = tree_height - foliage_height;
        let leaf_radius = cfg.foliage_placer.foliage_radius(random, trunk_height);
        let trunk_origin = match &cfg.root_placer {
            Some(rp) => {
                let dy = rp.trunk_offset_y.sample(random);
                [origin[0], origin[1] + dy, origin[2]]
            }
            None => origin,
        };
        let min_y = origin[1].min(trunk_origin[1]);
        let max_y = origin[1].max(trunk_origin[1]) + tree_height + 1;
        if min_y < self.level.min_y() + 1 || max_y > self.level.max_y() + 1 {
            return false;
        }
        let min_clipped = cfg.minimum_size.min_clipped_height();
        let clipped = self.get_max_free_tree_height(tree_height, trunk_origin);
        if clipped >= tree_height || min_clipped.is_some_and(|m| clipped >= m) {
            if let Some(rp) = &cfg.root_placer {
                if !self.place_roots(rp, random, origin, trunk_origin) {
                    return false;
                }
            }
            let attachments = self.place_trunk(random, clipped, trunk_origin);
            for att in attachments {
                self.create_foliage(
                    &cfg.foliage_placer,
                    random,
                    att,
                    foliage_height,
                    leaf_radius,
                );
            }
            true
        } else {
            false
        }
    }

    fn get_max_free_tree_height(&self, max_tree_height: i32, tree_pos: Pos) -> i32 {
        let cfg = self.cfg;
        for y in 0..=(max_tree_height + 1) {
            let r = cfg.minimum_size.get_size_at_height(max_tree_height, y);
            for x in -r..=r {
                for z in -r..=r {
                    let p = [tree_pos[0] + x, tree_pos[1] + y, tree_pos[2] + z];
                    if !self.trunk_is_free(p) || (!cfg.ignore_vines && self.is_vine(p)) {
                        return y - 2;
                    }
                }
            }
        }
        max_tree_height
    }

    // -----------------------------------------------------------------------
    // Trunk placers
    // -----------------------------------------------------------------------

    fn place_trunk(
        &mut self,
        random: &mut WorldgenRandom,
        tree_height: i32,
        origin: Pos,
    ) -> Vec<FoliageAttachment> {
        let cfg = self.cfg;
        match &cfg.trunk_placer.kind {
            TrunkKind::Straight { trunk_width } => {
                let width = trunk_width.sample(random);
                let nw = (width - 1) / 2;
                let se = width / 2;
                let nw_pos = [origin[0] - nw, origin[1], origin[2] - nw];
                let se_pos = [origin[0] + se, origin[1], origin[2] + se];
                for p in between_closed(nw_pos, se_pos) {
                    self.place_below_trunk(random, [p[0], p[1] - 1, p[2]]);
                }
                for y in 0..tree_height {
                    for p in between_closed(nw_pos, se_pos) {
                        self.place_log(random, [p[0], p[1] + y, p[2]], None);
                    }
                }
                vec![FoliageAttachment::with_size(
                    [nw_pos[0], nw_pos[1] + tree_height, nw_pos[2]],
                    0,
                    width,
                    width,
                )]
            }
            TrunkKind::Bending {
                min_height_for_leaves,
                bend_length,
            } => {
                let direction = Direction::get_random_horizontal(random);
                let log_height = tree_height - 1;
                let mut pos = origin;
                self.place_below_trunk(random, [pos[0], pos[1] - 1, pos[2]]);
                let mut foliage_points = Vec::new();
                for i in 0..=log_height {
                    if i + 1 >= log_height + random.next_int_bound(2) {
                        pos = move_dir(pos, direction, 1);
                    }
                    if self.valid_tree_pos(pos) {
                        self.place_log(random, pos, None);
                    }
                    if i >= *min_height_for_leaves {
                        foliage_points.push(FoliageAttachment::new(pos, 0, false));
                    }
                    pos = [pos[0], pos[1] + 1, pos[2]];
                }
                let dir_length = bend_length.sample(random);
                for _ in 0..=dir_length {
                    if self.valid_tree_pos(pos) {
                        self.place_log(random, pos, None);
                    }
                    foliage_points.push(FoliageAttachment::new(pos, 0, false));
                    pos = move_dir(pos, direction, 1);
                }
                foliage_points
            }
            TrunkKind::Cherry {
                branch_count,
                branch_horizontal_length,
                branch_start_offset_from_top,
                branch_end_offset_from_top,
            } => {
                self.place_below_trunk(random, [origin[0], origin[1] - 1, origin[2]]);
                let (smin, smax) = *branch_start_offset_from_top;
                let first = (tree_height - 1 + sample_uniform(random, smin, smax)).max(0);
                let second_raw = (tree_height - 1 + sample_uniform(random, smin, smax - 1)).max(0);
                let mut second = second_raw;
                if second >= first {
                    second += 1;
                }
                let branches = branch_count.sample(random);
                let has_middle = branches == 3;
                let has_both = branches >= 2;
                let trunk_height = if has_middle {
                    tree_height
                } else if has_both {
                    first.max(second) + 1
                } else {
                    first + 1
                };
                for y in 0..trunk_height {
                    self.place_log(random, [origin[0], origin[1] + y, origin[2]], None);
                }
                let mut attachments = Vec::new();
                if has_middle {
                    attachments.push(FoliageAttachment::new(
                        [origin[0], origin[1] + trunk_height, origin[2]],
                        0,
                        false,
                    ));
                }
                let tree_direction = Direction::get_random_horizontal(random);
                let att1 = self.cherry_generate_branch(
                    random,
                    tree_height,
                    origin,
                    tree_direction,
                    first,
                    first < trunk_height - 1,
                    branch_end_offset_from_top,
                    branch_horizontal_length,
                );
                attachments.push(att1);
                if has_both {
                    let att2 = self.cherry_generate_branch(
                        random,
                        tree_height,
                        origin,
                        tree_direction.get_opposite(),
                        second,
                        second < trunk_height - 1,
                        branch_end_offset_from_top,
                        branch_horizontal_length,
                    );
                    attachments.push(att2);
                }
                attachments
            }
            TrunkKind::DarkOak => {
                let mut attachments = Vec::new();
                let below = [origin[0], origin[1] - 1, origin[2]];
                self.place_below_trunk(random, below);
                self.place_below_trunk(random, [below[0] + 1, below[1], below[2]]);
                self.place_below_trunk(random, [below[0], below[1], below[2] + 1]);
                self.place_below_trunk(random, [below[0] + 1, below[1], below[2] + 1]);
                let lean = Direction::get_random_horizontal(random);
                let lean_height = tree_height - random.next_int_bound(4);
                let mut lean_steps = 2 - random.next_int_bound(3);
                let x = origin[0];
                let y = origin[1];
                let z = origin[2];
                let mut tx = x;
                let mut tz = z;
                let ey = y + tree_height - 1;
                for dy in 0..tree_height {
                    if dy >= lean_height && lean_steps > 0 {
                        tx += lean.step_x();
                        tz += lean.step_z();
                        lean_steps -= 1;
                    }
                    let yy = y + dy;
                    let p = [tx, yy, tz];
                    if self.is_air_or_leaves(p) {
                        self.place_log(random, p, None);
                        self.place_log(random, [p[0] + 1, p[1], p[2]], None);
                        self.place_log(random, [p[0], p[1], p[2] + 1], None);
                        self.place_log(random, [p[0] + 1, p[1], p[2] + 1], None);
                    }
                }
                attachments.push(FoliageAttachment::new([tx, ey, tz], 0, true));
                for ox in -1..=2 {
                    for oz in -1..=2 {
                        if (ox < 0 || ox > 1 || oz < 0 || oz > 1) && random.next_int_bound(3) <= 0 {
                            let length = random.next_int_bound(3) + 2;
                            for branch_y in 0..length {
                                self.place_log(random, [x + ox, ey - branch_y - 1, z + oz], None);
                            }
                            attachments.push(FoliageAttachment::new(
                                [x + ox, ey, z + oz],
                                0,
                                false,
                            ));
                        }
                    }
                }
                attachments
            }
            TrunkKind::Fancy => self.place_fancy_trunk(random, tree_height, origin),
            TrunkKind::Forking => {
                self.place_below_trunk(random, [origin[0], origin[1] - 1, origin[2]]);
                let mut attachments = Vec::new();
                let lean = Direction::get_random_horizontal(random);
                let lean_height = tree_height - random.next_int_bound(4) - 1;
                let mut lean_steps = 3 - random.next_int_bound(3);
                let mut tx = origin[0];
                let mut tz = origin[2];
                let mut ey: Option<i32> = None;
                for yo in 0..tree_height {
                    let yy = origin[1] + yo;
                    if yo >= lean_height && lean_steps > 0 {
                        tx += lean.step_x();
                        tz += lean.step_z();
                        lean_steps -= 1;
                    }
                    if self.place_log(random, [tx, yy, tz], None) {
                        ey = Some(yy + 1);
                    }
                }
                if let Some(ey) = ey {
                    attachments.push(FoliageAttachment::new([tx, ey, tz], 1, false));
                }
                tx = origin[0];
                tz = origin[2];
                let branch_dir = Direction::get_random_horizontal(random);
                if branch_dir != lean {
                    let branch_pos = lean_height - random.next_int_bound(2) - 1;
                    let mut branch_steps = 1 + random.next_int_bound(3);
                    let mut ey2: Option<i32> = None;
                    let mut yo = branch_pos;
                    while yo < tree_height && branch_steps > 0 {
                        if yo >= 1 {
                            let yyx = origin[1] + yo;
                            tx += branch_dir.step_x();
                            tz += branch_dir.step_z();
                            if self.place_log(random, [tx, yyx, tz], None) {
                                ey2 = Some(yyx + 1);
                            }
                        }
                        yo += 1;
                        branch_steps -= 1;
                    }
                    if let Some(ey) = ey2 {
                        attachments.push(FoliageAttachment::new([tx, ey, tz], 0, false));
                    }
                }
                attachments
            }
            TrunkKind::Giant => self.place_giant_trunk(random, tree_height, origin),
            TrunkKind::MegaJungle => {
                let mut attachments = self.place_giant_trunk(random, tree_height, origin);
                let mut branch_height = tree_height - 2 - random.next_int_bound(4);
                while branch_height > tree_height / 2 {
                    let angle = random.next_float() * ((std::f64::consts::PI * 2.0) as f32);
                    let mut bx = 0;
                    let mut bz = 0;
                    for b in 0..5 {
                        bx = (1.5f32 + mth_cos(angle as f64) * b as f32) as i32;
                        bz = (1.5f32 + mth_sin(angle as f64) * b as f32) as i32;
                        let pos = [
                            origin[0] + bx,
                            origin[1] + branch_height - 3 + b / 2,
                            origin[2] + bz,
                        ];
                        self.place_log(random, pos, None);
                    }
                    attachments.push(FoliageAttachment::new(
                        [origin[0] + bx, origin[1] + branch_height, origin[2] + bz],
                        -2,
                        false,
                    ));
                    branch_height -= 2 + random.next_int_bound(4);
                }
                attachments
            }
            TrunkKind::Poplar {
                trunk_height_above_branches,
                branch_amount,
            } => {
                self.place_below_trunk(random, [origin[0], origin[1] - 1, origin[2]]);
                let trunk_height_up_to_branches =
                    tree_height - trunk_height_above_branches.sample(random);
                for y in 0..tree_height {
                    self.place_log(random, [origin[0], origin[1] + y, origin[2]], None);
                    let directions = get_shuffled_branch_directions(random);
                    if trunk_height_up_to_branches - 1 == y {
                        let branches = branch_amount.sample(random);
                        for x in 0..branches {
                            if let Some(&dir) = directions.get(x as usize) {
                                let p = [
                                    origin[0] + dir.step_x(),
                                    origin[1] + y,
                                    origin[2] + dir.step_z(),
                                ];
                                self.place_log(random, p, Some(dir.axis()));
                            }
                        }
                    }
                }
                vec![FoliageAttachment::new(
                    [
                        origin[0],
                        origin[1] + trunk_height_up_to_branches,
                        origin[2],
                    ],
                    0,
                    false,
                )]
            }
            TrunkKind::UpwardsBranching {
                extra_branch_steps,
                place_branch_per_log_probability,
                extra_branch_length,
                ..
            } => {
                let mut attachments = Vec::new();
                for height_pos in 0..tree_height {
                    let current_height = origin[1] + height_pos;
                    let log_pos = [origin[0], current_height, origin[2]];
                    if self.place_log(random, log_pos, None)
                        && height_pos < tree_height - 1
                        && random.next_float() < *place_branch_per_log_probability
                    {
                        let branch_dir = Direction::get_random_horizontal(random);
                        let branch_len = extra_branch_length.sample(random);
                        let branch_pos = 0.max(branch_len - extra_branch_length.sample(random) - 1);
                        let branch_steps = extra_branch_steps.sample(random);
                        self.upwards_place_branch(
                            random,
                            tree_height,
                            &mut attachments,
                            log_pos,
                            current_height,
                            branch_dir,
                            branch_pos,
                            branch_steps,
                        );
                    }
                    if height_pos == tree_height - 1 {
                        attachments.push(FoliageAttachment::new(
                            [origin[0], current_height + 1, origin[2]],
                            0,
                            false,
                        ));
                    }
                }
                attachments
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn cherry_generate_branch(
        &mut self,
        random: &mut WorldgenRandom,
        tree_height: i32,
        origin: Pos,
        branch_direction: Direction,
        offset_from_origin: i32,
        middle_continues_upwards: bool,
        branch_end_offset_from_top: &IntProvider,
        branch_horizontal_length: &IntProvider,
    ) -> FoliageAttachment {
        let mut log_pos = [origin[0], origin[1] + offset_from_origin, origin[2]];
        let branch_end_offset = tree_height - 1 + branch_end_offset_from_top.sample(random);
        let extend_away = middle_continues_upwards || branch_end_offset < offset_from_origin;
        let distance_to_trunk =
            branch_horizontal_length.sample(random) + if extend_away { 1 } else { 0 };
        let branch_end_pos = [
            origin[0] + branch_direction.step_x() * distance_to_trunk,
            origin[1] + branch_end_offset,
            origin[2] + branch_direction.step_z() * distance_to_trunk,
        ];
        let steps_horizontally = if extend_away { 2 } else { 1 };
        let sideways = Some(branch_direction.axis());
        for _ in 0..steps_horizontally {
            log_pos = move_dir(log_pos, branch_direction, 1);
            self.place_log(random, log_pos, sideways);
        }
        let vertical_direction = if branch_end_pos[1] > log_pos[1] {
            Direction::Up
        } else {
            Direction::Down
        };
        loop {
            let distance = manhattan(log_pos, branch_end_pos);
            if distance == 0 {
                return FoliageAttachment::new(
                    [branch_end_pos[0], branch_end_pos[1] + 1, branch_end_pos[2]],
                    0,
                    false,
                );
            }
            let chance = ((branch_end_pos[1] - log_pos[1]).abs() as f32) / (distance as f32);
            let grow_vertically = random.next_float() < chance;
            if grow_vertically {
                log_pos = move_dir(log_pos, vertical_direction, 1);
                self.place_log(random, log_pos, None);
            } else {
                log_pos = move_dir(log_pos, branch_direction, 1);
                self.place_log(random, log_pos, sideways);
            }
        }
    }

    fn place_giant_trunk(
        &mut self,
        random: &mut WorldgenRandom,
        tree_height: i32,
        origin: Pos,
    ) -> Vec<FoliageAttachment> {
        let below = [origin[0], origin[1] - 1, origin[2]];
        self.place_below_trunk(random, below);
        self.place_below_trunk(random, [below[0] + 1, below[1], below[2]]);
        self.place_below_trunk(random, [below[0], below[1], below[2] + 1]);
        self.place_below_trunk(random, [below[0] + 1, below[1], below[2] + 1]);
        for hh in 0..tree_height {
            self.place_log_if_free(random, [origin[0], origin[1] + hh, origin[2]]);
            if hh < tree_height - 1 {
                self.place_log_if_free(random, [origin[0] + 1, origin[1] + hh, origin[2]]);
                self.place_log_if_free(random, [origin[0] + 1, origin[1] + hh, origin[2] + 1]);
                self.place_log_if_free(random, [origin[0], origin[1] + hh, origin[2] + 1]);
            }
        }
        vec![FoliageAttachment::new(
            [origin[0], origin[1] + tree_height, origin[2]],
            0,
            true,
        )]
    }

    fn place_fancy_trunk(
        &mut self,
        random: &mut WorldgenRandom,
        tree_height: i32,
        origin: Pos,
    ) -> Vec<FoliageAttachment> {
        let height = tree_height + 2;
        let trunk_height = mth_floor(height as f64 * 0.618);
        self.place_below_trunk(random, [origin[0], origin[1] - 1, origin[2]]);
        let clusters_per_y = 1.min(mth_floor(1.382 + (1.0f64 * height as f64 / 13.0).powf(2.0)));
        let trunk_top = origin[1] + trunk_height;
        let mut relative_y = height - 5;
        let mut foliage_coords: Vec<(Pos, i32)> = Vec::new();
        foliage_coords.push(([origin[0], origin[1] + relative_y, origin[2]], trunk_top));
        while relative_y >= 0 {
            let tree_shape = fancy_tree_shape(height, relative_y);
            if tree_shape >= 0.0f32 {
                for _ in 0..clusters_per_y {
                    let radius =
                        1.0f64 * (tree_shape as f64) * ((random.next_float() as f64) + 0.328);
                    let angle = ((random.next_float() * 2.0f32) as f64) * std::f64::consts::PI;
                    let x = radius * angle.sin() + 0.5;
                    let z = radius * angle.cos() + 0.5;
                    let check_start = [
                        origin[0] + mth_floor(x),
                        origin[1] + relative_y - 1,
                        origin[2] + mth_floor(z),
                    ];
                    let check_end = [check_start[0], check_start[1] + 5, check_start[2]];
                    if self.fancy_make_limb(random, check_start, check_end, false) {
                        let dx = origin[0] - check_start[0];
                        let dz = origin[2] - check_start[2];
                        let branch_height =
                            (check_start[1] as f64) - ((dx * dx + dz * dz) as f64).sqrt() * 0.381;
                        let branch_top = if branch_height > trunk_top as f64 {
                            trunk_top
                        } else {
                            branch_height as i32
                        };
                        let check_branch_base = [origin[0], branch_top, origin[2]];
                        if self.fancy_make_limb(random, check_branch_base, check_start, false) {
                            foliage_coords.push((check_start, check_branch_base[1]));
                        }
                    }
                }
            }
            relative_y -= 1;
        }
        self.fancy_make_limb(
            random,
            origin,
            [origin[0], origin[1] + trunk_height, origin[2]],
            true,
        );
        self.fancy_make_branches(random, height, origin, &foliage_coords);
        let mut attachments = Vec::new();
        for (pos, branch_base) in &foliage_coords {
            if fancy_trim_branches(height, branch_base - origin[1]) {
                attachments.push(FoliageAttachment::new(*pos, 0, false));
            }
        }
        attachments
    }

    fn fancy_make_limb(
        &mut self,
        random: &mut WorldgenRandom,
        start_pos: Pos,
        end_pos: Pos,
        do_place: bool,
    ) -> bool {
        if !do_place && start_pos == end_pos {
            return true;
        }
        let delta = [
            end_pos[0] - start_pos[0],
            end_pos[1] - start_pos[1],
            end_pos[2] - start_pos[2],
        ];
        let steps = delta[0].abs().max(delta[1].abs()).max(delta[2].abs());
        let dx = delta[0] as f32 / steps as f32;
        let dy = delta[1] as f32 / steps as f32;
        let dz = delta[2] as f32 / steps as f32;
        for i in 0..=steps {
            let bp = [
                start_pos[0] + mth_floor((0.5f32 + i as f32 * dx) as f64),
                start_pos[1] + mth_floor((0.5f32 + i as f32 * dy) as f64),
                start_pos[2] + mth_floor((0.5f32 + i as f32 * dz) as f64),
            ];
            if do_place {
                let axis = fancy_log_axis(start_pos, bp);
                self.place_log(random, bp, Some(axis));
            } else if !self.trunk_is_free(bp) {
                return false;
            }
        }
        true
    }

    fn fancy_make_branches(
        &mut self,
        random: &mut WorldgenRandom,
        height: i32,
        origin: Pos,
        foliage_coords: &[(Pos, i32)],
    ) {
        for (end_pos, branch_base) in foliage_coords {
            let base_coord = [origin[0], *branch_base, origin[2]];
            if base_coord != *end_pos && fancy_trim_branches(height, *branch_base - origin[1]) {
                self.fancy_make_limb(random, base_coord, *end_pos, true);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn upwards_place_branch(
        &mut self,
        random: &mut WorldgenRandom,
        tree_height: i32,
        attachments: &mut Vec<FoliageAttachment>,
        log_pos: Pos,
        current_height: i32,
        branch_dir: Direction,
        branch_pos: i32,
        branch_steps: i32,
    ) {
        let mut height_along_branch = current_height + branch_pos;
        let mut log_x = log_pos[0];
        let mut log_z = log_pos[2];
        let mut branch_placement_index = branch_pos;
        let mut branch_steps = branch_steps;
        while branch_placement_index < tree_height && branch_steps > 0 {
            if branch_placement_index >= 1 {
                let placement_height = current_height + branch_placement_index;
                log_x += branch_dir.step_x();
                log_z += branch_dir.step_z();
                height_along_branch = placement_height;
                if self.place_log(random, [log_x, placement_height, log_z], None) {
                    height_along_branch = placement_height + 1;
                }
                attachments.push(FoliageAttachment::new(
                    [log_x, placement_height, log_z],
                    0,
                    false,
                ));
            }
            branch_placement_index += 1;
            branch_steps -= 1;
        }
        if height_along_branch - current_height > 1 {
            let foliage_pos = [log_x, height_along_branch, log_z];
            attachments.push(FoliageAttachment::new(foliage_pos, 0, false));
            attachments.push(FoliageAttachment::new(
                [foliage_pos[0], foliage_pos[1] - 2, foliage_pos[2]],
                0,
                false,
            ));
        }
    }

    // -----------------------------------------------------------------------
    // Root placers
    // -----------------------------------------------------------------------

    fn place_roots(
        &mut self,
        rp: &RootPlacer,
        random: &mut WorldgenRandom,
        origin: Pos,
        trunk_origin: Pos,
    ) -> bool {
        match &rp.kind {
            RootKind::Mangrove {
                can_grow_through,
                muddy_roots_in,
                muddy_roots_provider,
                max_root_width,
                max_root_length,
                random_skew_chance,
            } => {
                let mut root_positions: Vec<Pos> = Vec::new();
                let mut column_y = origin[1];
                while column_y < trunk_origin[1] {
                    if !self
                        .mangrove_can_place_root(can_grow_through, [origin[0], column_y, origin[2]])
                    {
                        return false;
                    }
                    column_y += 1;
                }
                root_positions.push([trunk_origin[0], trunk_origin[1] - 1, trunk_origin[2]]);
                for dir in HORIZONTAL {
                    let pos = rel(trunk_origin, dir);
                    let mut positions_in_direction: Vec<Pos> = Vec::new();
                    if !self.mangrove_simulate_roots(
                        random,
                        pos,
                        dir,
                        trunk_origin,
                        &mut positions_in_direction,
                        0,
                        can_grow_through,
                        *max_root_width,
                        *max_root_length,
                        *random_skew_chance,
                    ) {
                        return false;
                    }
                    root_positions.extend(positions_in_direction);
                    root_positions.push(rel(trunk_origin, dir));
                }
                for root_pos in root_positions {
                    self.mangrove_place_root(
                        rp,
                        muddy_roots_in,
                        muddy_roots_provider,
                        random,
                        root_pos,
                    );
                }
                true
            }
        }
    }

    fn mangrove_can_place_root(&self, can_grow_through: &HolderSet, p: Pos) -> bool {
        if self.valid_tree_pos(p) {
            return true;
        }
        let data = self.level.data();
        let st = self.block(p);
        can_grow_through.matches(data.blocks.name(st), &data.block_tags)
    }

    #[allow(clippy::too_many_arguments)]
    fn mangrove_simulate_roots(
        &self,
        random: &mut WorldgenRandom,
        root_pos: Pos,
        dir: Direction,
        root_origin: Pos,
        out: &mut Vec<Pos>,
        layer: i32,
        can_grow_through: &HolderSet,
        max_root_width: i32,
        max_root_length: i32,
        random_skew_chance: f32,
    ) -> bool {
        if layer != max_root_length && out.len() as i32 <= max_root_length {
            let candidates = self.mangrove_potential_root_positions(
                random,
                root_pos,
                dir,
                root_origin,
                max_root_width,
                random_skew_chance,
            );
            for pos in candidates {
                if self.mangrove_can_place_root(can_grow_through, pos) {
                    out.push(pos);
                    if !self.mangrove_simulate_roots(
                        random,
                        pos,
                        dir,
                        root_origin,
                        out,
                        layer + 1,
                        can_grow_through,
                        max_root_width,
                        max_root_length,
                        random_skew_chance,
                    ) {
                        return false;
                    }
                }
            }
            true
        } else {
            false
        }
    }

    fn mangrove_potential_root_positions(
        &self,
        random: &mut WorldgenRandom,
        pos: Pos,
        prev_dir: Direction,
        root_origin: Pos,
        max_root_width: i32,
        random_skew_chance: f32,
    ) -> Vec<Pos> {
        let below = [pos[0], pos[1] - 1, pos[2]];
        let next_to = rel(pos, prev_dir);
        let width = manhattan(pos, root_origin);
        if width > max_root_width - 3 && width <= max_root_width {
            if random.next_float() < random_skew_chance {
                vec![below, [next_to[0], next_to[1] - 1, next_to[2]]]
            } else {
                vec![below]
            }
        } else if width > max_root_width {
            vec![below]
        } else if random.next_float() < random_skew_chance {
            vec![below]
        } else if random.next_bool() {
            vec![next_to]
        } else {
            vec![below]
        }
    }

    fn potentially_waterlogged(&self, p: Pos, state: u32) -> u32 {
        let data = self.level.data();
        if data.blocks.prop_str(state, "waterlogged").is_some() {
            let waterlogged = self.level.is_water_at(p[0], p[1], p[2]);
            data.blocks.with_property(
                state,
                "waterlogged",
                if waterlogged { "true" } else { "false" },
            )
        } else {
            state
        }
    }

    fn root_place_root(&mut self, rp: &RootPlacer, random: &mut WorldgenRandom, p: Pos) {
        if self.valid_tree_pos(p) {
            let state = rp
                .root_provider
                .get_state(self.level, random, p[0], p[1], p[2]);
            let state = self.potentially_waterlogged(p, state);
            self.root_set(p, state);
            if let Some(above) = &rp.above_root {
                let above_pos = [p[0], p[1] + 1, p[2]];
                if random.next_float() < above.chance && self.is_air(above_pos) {
                    let s = above.provider.get_state(
                        self.level,
                        random,
                        above_pos[0],
                        above_pos[1],
                        above_pos[2],
                    );
                    let s = self.potentially_waterlogged(above_pos, s);
                    self.root_set(above_pos, s);
                }
            }
        }
    }

    fn mangrove_place_root(
        &mut self,
        rp: &RootPlacer,
        muddy_roots_in: &HolderSet,
        muddy_roots_provider: &BlockStateProvider,
        random: &mut WorldgenRandom,
        p: Pos,
    ) {
        let data = self.level.data();
        let st = self.block(p);
        let is_muddy = muddy_roots_in.matches(data.blocks.name(st), &data.block_tags);
        if is_muddy {
            let s = muddy_roots_provider.get_state(self.level, random, p[0], p[1], p[2]);
            let s = self.potentially_waterlogged(p, s);
            self.root_set(p, s);
        } else {
            self.root_place_root(rp, random, p);
        }
    }

    // -----------------------------------------------------------------------
    // Foliage placers
    // -----------------------------------------------------------------------

    fn create_foliage(
        &mut self,
        fp: &FoliagePlacer,
        random: &mut WorldgenRandom,
        att: FoliageAttachment,
        foliage_height: i32,
        leaf_radius: i32,
    ) {
        let offset = fp.offset.sample(random);
        match &fp.kind {
            FoliageKind::Blob { .. } => {
                let fh = foliage_height + att.foliage_height_offset;
                for yo in ((offset - fh)..=offset).rev() {
                    let current_radius = (leaf_radius + att.radius_offset_xz - 1 - yo / 2).max(0);
                    self.place_leaves_row(
                        fp,
                        random,
                        att.pos,
                        current_radius,
                        yo,
                        att.double_trunk(),
                    );
                }
            }
            FoliageKind::Bush { .. } => {
                let fh = foliage_height + att.foliage_height_offset;
                for yo in ((offset - fh)..=offset).rev() {
                    let current_radius = leaf_radius + att.radius_offset_xz - 1 - yo;
                    self.place_leaves_row(
                        fp,
                        random,
                        att.pos,
                        current_radius,
                        yo,
                        att.double_trunk(),
                    );
                }
            }
            FoliageKind::Fancy { .. } => {
                for yo in ((offset - foliage_height)..=offset).rev() {
                    let current_radius = leaf_radius
                        + if yo != offset && yo != offset - foliage_height {
                            1
                        } else {
                            0
                        };
                    self.place_leaves_row(
                        fp,
                        random,
                        att.pos,
                        current_radius,
                        yo,
                        att.double_trunk(),
                    );
                }
            }
            FoliageKind::Acacia => {
                let double_trunk = att.double_trunk();
                let foliage_pos = [att.pos[0], att.pos[1] + offset, att.pos[2]];
                let fh = foliage_height + att.foliage_height_offset;
                self.place_leaves_row(
                    fp,
                    random,
                    foliage_pos,
                    leaf_radius + att.radius_offset_xz,
                    -1 - fh,
                    double_trunk,
                );
                self.place_leaves_row(fp, random, foliage_pos, leaf_radius - 1, -fh, double_trunk);
                self.place_leaves_row(
                    fp,
                    random,
                    foliage_pos,
                    leaf_radius + att.radius_offset_xz - 1,
                    0,
                    double_trunk,
                );
            }
            FoliageKind::Cherry {
                hanging_leaves_chance,
                hanging_leaves_extension_chance,
                ..
            } => {
                let double_trunk = att.double_trunk();
                let foliage_pos = [att.pos[0], att.pos[1] + offset, att.pos[2]];
                let current_radius = leaf_radius + att.radius_offset_xz - 1;
                let fh = foliage_height + att.foliage_height_offset;
                self.place_leaves_row(
                    fp,
                    random,
                    foliage_pos,
                    current_radius - 2,
                    fh - 3,
                    double_trunk,
                );
                self.place_leaves_row(
                    fp,
                    random,
                    foliage_pos,
                    current_radius - 1,
                    fh - 4,
                    double_trunk,
                );
                for y in (0..=(fh - 5)).rev() {
                    self.place_leaves_row(fp, random, foliage_pos, current_radius, y, double_trunk);
                }
                self.place_leaves_row_with_hanging(
                    fp,
                    random,
                    foliage_pos,
                    current_radius,
                    -1,
                    double_trunk,
                    *hanging_leaves_chance,
                    *hanging_leaves_extension_chance,
                );
                self.place_leaves_row_with_hanging(
                    fp,
                    random,
                    foliage_pos,
                    current_radius - 1,
                    -2,
                    double_trunk,
                    *hanging_leaves_chance,
                    *hanging_leaves_extension_chance,
                );
            }
            FoliageKind::DarkOak => {
                let pos = [att.pos[0], att.pos[1] + offset, att.pos[2]];
                let double_trunk = att.double_trunk();
                if double_trunk {
                    self.place_leaves_row(fp, random, pos, leaf_radius + 2, -1, double_trunk);
                    self.place_leaves_row(fp, random, pos, leaf_radius + 3, 0, double_trunk);
                    self.place_leaves_row(fp, random, pos, leaf_radius + 2, 1, double_trunk);
                    if random.next_bool() {
                        self.place_leaves_row(fp, random, pos, leaf_radius, 2, double_trunk);
                    }
                } else {
                    self.place_leaves_row(fp, random, pos, leaf_radius + 2, -1, double_trunk);
                    self.place_leaves_row(fp, random, pos, leaf_radius + 1, 0, double_trunk);
                }
            }
            FoliageKind::MegaJungle { .. } => {
                let leaf_height = (if att.double_trunk() {
                    foliage_height
                } else {
                    1 + random.next_int_bound(2)
                }) + att.foliage_height_offset;
                for yo in ((offset - leaf_height)..=offset).rev() {
                    let current_radius = leaf_radius + att.radius_offset_xz + 1 - yo;
                    self.place_leaves_row(
                        fp,
                        random,
                        att.pos,
                        current_radius,
                        yo,
                        att.double_trunk(),
                    );
                }
            }
            FoliageKind::MegaPine { .. } => {
                let foliage_pos = att.pos;
                let mut prev_radius = 0;
                let fh = foliage_height + att.foliage_height_offset;
                let mut yy = foliage_pos[1] - fh + offset;
                let end = foliage_pos[1] + offset;
                while yy <= end {
                    let yo = foliage_pos[1] - yy;
                    let smooth_radius = leaf_radius
                        + att.radius_offset_xz
                        + mth_floor(((yo as f32) / (fh as f32) * 3.5f32) as f64);
                    let jagged_radius = if yo > 0 && smooth_radius == prev_radius && (yy & 1) == 0 {
                        smooth_radius + 1
                    } else {
                        smooth_radius
                    };
                    self.place_leaves_row(
                        fp,
                        random,
                        [foliage_pos[0], yy, foliage_pos[2]],
                        jagged_radius,
                        0,
                        att.double_trunk(),
                    );
                    prev_radius = smooth_radius;
                    yy += 1;
                }
            }
            FoliageKind::Pine { .. } => {
                let mut current_radius = 0;
                let fh = foliage_height + att.foliage_height_offset;
                for yo in ((offset - fh)..=offset).rev() {
                    self.place_leaves_row(
                        fp,
                        random,
                        att.pos,
                        current_radius,
                        yo,
                        att.double_trunk(),
                    );
                    if current_radius >= 1 && yo == offset - fh + 1 {
                        current_radius -= 1;
                    } else if current_radius < leaf_radius + att.radius_offset_xz {
                        current_radius += 1;
                    }
                }
            }
            FoliageKind::Poplar {
                side_hole_chance, ..
            } => {
                let double_trunk = att.double_trunk();
                let foliage_pos = [att.pos[0], att.pos[1] + offset, att.pos[2]];
                let current_radius = leaf_radius + att.radius_offset_xz - 1;
                let flip_rhombus_shape = random.next_bool();
                let fh = foliage_height + att.foliage_height_offset;
                let side = *side_hole_chance;
                self.poplar_place_leaves_row(
                    random,
                    foliage_pos,
                    current_radius - 2,
                    fh - 1,
                    double_trunk,
                    fh,
                    flip_rhombus_shape,
                    side,
                );
                self.poplar_place_leaves_row(
                    random,
                    foliage_pos,
                    current_radius - 1,
                    fh - 2,
                    double_trunk,
                    fh,
                    flip_rhombus_shape,
                    side,
                );
                self.poplar_place_leaves_row(
                    random,
                    foliage_pos,
                    current_radius - 1,
                    fh - 3,
                    double_trunk,
                    fh,
                    flip_rhombus_shape,
                    side,
                );
                for y in (1..=(fh - 4)).rev() {
                    self.poplar_place_leaves_row(
                        random,
                        foliage_pos,
                        current_radius,
                        y,
                        double_trunk,
                        fh,
                        flip_rhombus_shape,
                        side,
                    );
                }
                self.poplar_replace_leaves_with_log(
                    random,
                    foliage_pos,
                    current_radius,
                    fh - 4,
                    double_trunk,
                    fh,
                    flip_rhombus_shape,
                );
                self.poplar_place_leaves_row(
                    random,
                    foliage_pos,
                    current_radius - 1,
                    0,
                    double_trunk,
                    fh,
                    flip_rhombus_shape,
                    side,
                );
                let r = (current_radius - 2).clamp(1, 2);
                self.poplar_place_leaves_row(
                    random,
                    foliage_pos,
                    r,
                    -1,
                    double_trunk,
                    fh,
                    flip_rhombus_shape,
                    side,
                );
            }
            FoliageKind::RandomSpread {
                foliage_height: fh_provider,
                leaf_placement_attempts,
            } => {
                let origin = att.pos;
                let fh = fh_provider.sample(random);
                for _ in 0..*leaf_placement_attempts {
                    let dx =
                        random.next_int_bound(leaf_radius) - random.next_int_bound(leaf_radius);
                    let dy = random.next_int_bound(fh) - random.next_int_bound(fh);
                    let dz =
                        random.next_int_bound(leaf_radius) - random.next_int_bound(leaf_radius);
                    let p = [origin[0] + dx, origin[1] + dy, origin[2] + dz];
                    self.try_place_leaf(random, p);
                }
            }
            FoliageKind::Spruce { .. } => {
                let foliage_pos = att.pos;
                let mut current_radius = random.next_int_bound(2);
                let mut max_radius = 1;
                let mut min_radius = 0;
                let fh = foliage_height + att.foliage_height_offset;
                for yo in (-fh..=offset).rev() {
                    self.place_leaves_row(
                        fp,
                        random,
                        foliage_pos,
                        current_radius,
                        yo,
                        att.double_trunk(),
                    );
                    if current_radius >= max_radius {
                        current_radius = min_radius;
                        min_radius = 1;
                        max_radius = (max_radius + 1).min(leaf_radius + att.radius_offset_xz);
                    } else {
                        current_radius += 1;
                    }
                }
            }
        }
    }

    fn place_leaves_row(
        &mut self,
        fp: &FoliagePlacer,
        random: &mut WorldgenRandom,
        origin: Pos,
        current_radius: i32,
        y: i32,
        double_trunk: bool,
    ) {
        let offset = if double_trunk { 1 } else { 0 };
        for dx in -current_radius..=(current_radius + offset) {
            for dz in -current_radius..=(current_radius + offset) {
                if !should_skip_location_signed(fp, random, dx, y, dz, current_radius, double_trunk)
                {
                    let p = [origin[0] + dx, origin[1] + y, origin[2] + dz];
                    self.try_place_leaf(random, p);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn place_leaves_row_with_hanging(
        &mut self,
        fp: &FoliagePlacer,
        random: &mut WorldgenRandom,
        origin: Pos,
        current_radius: i32,
        y: i32,
        double_trunk: bool,
        hanging_leaves_chance: f32,
        hanging_leaves_extension_chance: f32,
    ) {
        self.place_leaves_row(fp, random, origin, current_radius, y, double_trunk);
        let offset = if double_trunk { 1 } else { 0 };
        let log_pos = [origin[0], origin[1] - 1, origin[2]];
        for along_edge in HORIZONTAL {
            let to_edge = along_edge.clockwise_around_y();
            let offset_to_edge = if axis_dir_positive(to_edge) {
                current_radius + offset
            } else {
                current_radius
            };
            let mut pos = [origin[0], origin[1] + y - 1, origin[2]];
            pos = move_dir(pos, to_edge, offset_to_edge);
            pos = move_dir(pos, along_edge, -current_radius);
            let mut offset_along_edge = -current_radius;
            while offset_along_edge < current_radius + offset {
                let up = [pos[0], pos[1] + 1, pos[2]];
                let leaves_above = self.leaf_set.contains(&up);
                if leaves_above
                    && self.try_place_extension(random, hanging_leaves_chance, log_pos, pos)
                {
                    let down = [pos[0], pos[1] - 1, pos[2]];
                    self.try_place_extension(
                        random,
                        hanging_leaves_extension_chance,
                        log_pos,
                        down,
                    );
                }
                offset_along_edge += 1;
                pos = move_dir(pos, along_edge, 1);
            }
        }
    }

    fn try_place_extension(
        &mut self,
        random: &mut WorldgenRandom,
        chance: f32,
        log_pos: Pos,
        pos: Pos,
    ) -> bool {
        if manhattan(pos, log_pos) >= 7 {
            return false;
        }
        if random.next_float() > chance {
            return false;
        }
        self.try_place_leaf(random, pos)
    }

    #[allow(clippy::too_many_arguments)]
    fn poplar_place_leaves_row(
        &mut self,
        random: &mut WorldgenRandom,
        origin: Pos,
        current_radius: i32,
        y: i32,
        double_trunk: bool,
        foliage_height: i32,
        flip_rhombus_shape: bool,
        side_hole_chance: f32,
    ) {
        let offset = if double_trunk { 1 } else { 0 };
        for dx in -current_radius..=(current_radius + offset) {
            for dz in -current_radius..=(current_radius + offset) {
                if !poplar_should_skip(
                    random,
                    dx,
                    y,
                    dz,
                    current_radius,
                    foliage_height,
                    flip_rhombus_shape,
                    side_hole_chance,
                ) {
                    let p = [origin[0] + dx, origin[1] + y, origin[2] + dz];
                    self.try_place_leaf(random, p);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn poplar_replace_leaves_with_log(
        &mut self,
        random: &mut WorldgenRandom,
        origin: Pos,
        current_radius: i32,
        y: i32,
        double_trunk: bool,
        foliage_height: i32,
        flip_rhombus_shape: bool,
    ) {
        let offset = if double_trunk { 1 } else { 0 };
        let partial = poplar_partial_row(foliage_height, y);
        for dx in -current_radius..=(current_radius + offset) {
            for dz in -current_radius..=(current_radius + offset) {
                let abs_dz = dz.abs();
                let abs_dx = dx.abs();
                let corner =
                    poplar_corner_to_cut(dx, dz, current_radius, partial, flip_rhombus_shape);
                if poplar_within_rhombus(current_radius, abs_dx, abs_dz, corner, 2)
                    && ((abs_dz == 0 && current_radius - abs_dx >= 4)
                        || (abs_dx == 0 && current_radius - abs_dz >= 4))
                {
                    let p = [origin[0] + dx, origin[1] + y, origin[2] + dz];
                    let cfg = self.cfg;
                    let fol = cfg
                        .foliage_provider
                        .get_state(self.level, random, p[0], p[1], p[2]);
                    let cur = self.block(p);
                    if cur == fol {
                        let axis = if abs_dz == 0 { Axis::X } else { Axis::Z };
                        let st = cfg
                            .trunk_provider
                            .get_state(self.level, random, p[0], p[1], p[2]);
                        let st = self
                            .level
                            .data()
                            .blocks
                            .with_property(st, "axis", axis.name());
                        self.foliage_set(p, st);
                    }
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Decorators
    // -----------------------------------------------------------------------

    fn run_decorators(&mut self, random: &mut WorldgenRandom) {
        let logs = sorted_by_y(&self.logs);
        let leaves = sorted_by_y(&self.leaves);
        let roots = sorted_by_y(&self.roots);
        let cfg = self.cfg;
        for dec in &cfg.decorators {
            match dec {
                TreeDecorator::AlterGround { provider } => {
                    self.decor_alter_ground(provider, random, &logs, &roots);
                }
                TreeDecorator::AttachedToLeaves {
                    probability,
                    exclusion_radius_xz,
                    exclusion_radius_y,
                    block_provider,
                    required_empty_blocks,
                    directions,
                } => {
                    self.decor_attached_to_leaves(
                        *probability,
                        *exclusion_radius_xz,
                        *exclusion_radius_y,
                        block_provider,
                        *required_empty_blocks,
                        directions,
                        random,
                        &leaves,
                    );
                }
                TreeDecorator::AttachedToLogs {
                    probability,
                    block_provider,
                    directions,
                } => {
                    self.decor_attached_to_logs(
                        *probability,
                        block_provider,
                        directions,
                        random,
                        &logs,
                    );
                }
                TreeDecorator::Beehive { probability } => {
                    self.decor_beehive(*probability, random, &logs, &leaves);
                }
                TreeDecorator::Cocoa { probability } => {
                    self.decor_cocoa(*probability, random, &logs);
                }
                TreeDecorator::CreakingHeart { probability } => {
                    self.decor_creaking_heart(*probability, random, &logs);
                }
                TreeDecorator::LeaveVine { probability } => {
                    self.decor_leave_vine(*probability, random, &leaves);
                }
                TreeDecorator::PaleMoss {
                    leaves_probability,
                    trunk_probability,
                    ground_probability,
                } => {
                    self.decor_pale_moss(
                        *leaves_probability,
                        *trunk_probability,
                        *ground_probability,
                        random,
                        &logs,
                        &leaves,
                    );
                }
                TreeDecorator::PlaceOnGround {
                    tries,
                    radius,
                    height,
                    provider,
                } => {
                    self.decor_place_on_ground(
                        *tries, *radius, *height, provider, random, &logs, &roots,
                    );
                }
                TreeDecorator::ShelfMushroom { probability } => {
                    self.decor_shelf_mushroom(*probability, random, &logs);
                }
                TreeDecorator::TrunkVine => {
                    self.decor_trunk_vine(random, &logs);
                }
            }
        }
    }

    fn lowest_trunk_or_root(logs: &[Pos], roots: &[Pos]) -> Vec<Pos> {
        let mut out = Vec::new();
        if roots.is_empty() {
            out.extend_from_slice(logs);
        } else if !logs.is_empty() && roots[0][1] == logs[0][1] {
            out.extend_from_slice(logs);
            out.extend_from_slice(roots);
        } else {
            out.extend_from_slice(roots);
        }
        out
    }

    fn decor_alter_ground(
        &mut self,
        provider: &BlockStateProvider,
        random: &mut WorldgenRandom,
        logs: &[Pos],
        roots: &[Pos],
    ) {
        let block_positions = Self::lowest_trunk_or_root(logs, roots);
        if block_positions.is_empty() {
            return;
        }
        let min_y = block_positions[0][1];
        let positions: Vec<Pos> = block_positions
            .iter()
            .copied()
            .filter(|p| p[1] == min_y)
            .collect();
        for pos in positions {
            self.alter_place_circle(provider, random, [pos[0] - 1, pos[1], pos[2] - 1]);
            self.alter_place_circle(provider, random, [pos[0] + 2, pos[1], pos[2] - 1]);
            self.alter_place_circle(provider, random, [pos[0] - 1, pos[1], pos[2] + 2]);
            self.alter_place_circle(provider, random, [pos[0] + 2, pos[1], pos[2] + 2]);
            for _ in 0..5 {
                let placement = random.next_int_bound(64);
                let xx = placement % 8;
                let zz = placement / 8;
                if xx == 0 || xx == 7 || zz == 0 || zz == 7 {
                    self.alter_place_circle(
                        provider,
                        random,
                        [pos[0] - 3 + xx, pos[1], pos[2] - 3 + zz],
                    );
                }
            }
        }
    }

    fn alter_place_circle(
        &mut self,
        provider: &BlockStateProvider,
        random: &mut WorldgenRandom,
        pos: Pos,
    ) {
        for xx in -2i32..=2 {
            for zz in -2i32..=2 {
                if xx.abs() != 2 || zz.abs() != 2 {
                    self.alter_place_block_at(provider, random, [pos[0] + xx, pos[1], pos[2] + zz]);
                }
            }
        }
    }

    fn alter_place_block_at(
        &mut self,
        provider: &BlockStateProvider,
        random: &mut WorldgenRandom,
        pos: Pos,
    ) {
        for dy in (-3..=2).rev() {
            let cursor = [pos[0], pos[1] + dy, pos[2]];
            if let Some(replace_with) =
                provider.get_optional_state(self.level, random, cursor[0], cursor[1], cursor[2])
            {
                self.decoration_set(cursor, replace_with);
                break;
            }
            if !self.is_air(cursor) && dy < 0 {
                break;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn decor_attached_to_leaves(
        &mut self,
        probability: f32,
        exclusion_radius_xz: i32,
        exclusion_radius_y: i32,
        block_provider: &BlockStateProvider,
        required_empty_blocks: i32,
        directions: &[Direction],
        random: &mut WorldgenRandom,
        leaves: &[Pos],
    ) {
        let mut blacklist: HashSet<Pos> = HashSet::new();
        for leaf_pos in shuffled_copy(leaves, random) {
            let direction = directions[random.next_int_bound(directions.len() as i32) as usize];
            let placement_pos = rel(leaf_pos, direction);
            if !blacklist.contains(&placement_pos) && random.next_float() < probability {
                let mut ok = true;
                for i in 1..=required_empty_blocks {
                    let off = move_dir(leaf_pos, direction, i);
                    if !self.is_air(off) {
                        ok = false;
                        break;
                    }
                }
                if ok {
                    let corner1 = [
                        placement_pos[0] - exclusion_radius_xz,
                        placement_pos[1] - exclusion_radius_y,
                        placement_pos[2] - exclusion_radius_xz,
                    ];
                    let corner2 = [
                        placement_pos[0] + exclusion_radius_xz,
                        placement_pos[1] + exclusion_radius_y,
                        placement_pos[2] + exclusion_radius_xz,
                    ];
                    for p in between_closed(corner1, corner2) {
                        blacklist.insert(p);
                    }
                    let state = block_provider.get_state(
                        self.level,
                        random,
                        placement_pos[0],
                        placement_pos[1],
                        placement_pos[2],
                    );
                    self.decoration_set(placement_pos, state);
                }
            }
        }
    }

    fn decor_attached_to_logs(
        &mut self,
        probability: f32,
        block_provider: &BlockStateProvider,
        directions: &[Direction],
        random: &mut WorldgenRandom,
        logs: &[Pos],
    ) {
        for log_pos in shuffled_copy(logs, random) {
            let direction = directions[random.next_int_bound(directions.len() as i32) as usize];
            let placement_pos = rel(log_pos, direction);
            if random.next_float() <= probability && self.is_air(placement_pos) {
                let state = block_provider.get_state(
                    self.level,
                    random,
                    placement_pos[0],
                    placement_pos[1],
                    placement_pos[2],
                );
                self.decoration_set(placement_pos, state);
            }
        }
    }

    fn decor_beehive(
        &mut self,
        probability: f32,
        random: &mut WorldgenRandom,
        logs: &[Pos],
        leaves: &[Pos],
    ) {
        if logs.is_empty() {
            return;
        }
        if random.next_float() >= probability {
            return;
        }
        let hive_y = if !leaves.is_empty() {
            (leaves[0][1] - 1).max(logs[0][1] + 1)
        } else {
            (logs[0][1] + 1 + random.next_int_bound(3)).min(logs[logs.len() - 1][1])
        };
        // SPAWN_DIRECTIONS = HORIZONTAL excluding NORTH (opposite of SOUTH)
        let spawn_directions = [Direction::East, Direction::South, Direction::West];
        let mut hive_placements: Vec<Pos> = Vec::new();
        for pos in logs {
            if pos[1] == hive_y {
                for d in spawn_directions {
                    hive_placements.push(rel(*pos, d));
                }
            }
        }
        if hive_placements.is_empty() {
            return;
        }
        shuffle(&mut hive_placements, random);
        let bee_nest = self
            .level
            .data()
            .blocks
            .state("minecraft:bee_nest", &[("facing", "south")])
            .unwrap_or(0);
        for pos in hive_placements {
            let south = rel(pos, Direction::South);
            if self.is_air(pos) && self.is_air(south) {
                self.decoration_set(pos, bee_nest);
                break;
            }
        }
    }

    fn decor_cocoa(&mut self, probability: f32, random: &mut WorldgenRandom, logs: &[Pos]) {
        if random.next_float() >= probability {
            return;
        }
        if logs.is_empty() {
            return;
        }
        let tree_y = logs[0][1];
        for pos in logs {
            if pos[1] - tree_y <= 2 {
                for direction in HORIZONTAL {
                    if random.next_float() <= 0.25f32 {
                        let opposite = direction.get_opposite();
                        let cocoa_pos = [
                            pos[0] + opposite.step_x(),
                            pos[1],
                            pos[2] + opposite.step_z(),
                        ];
                        if self.is_air(cocoa_pos) {
                            let age = random.next_int_bound(3).to_string();
                            let st = self
                                .level
                                .data()
                                .blocks
                                .state(
                                    "minecraft:cocoa",
                                    &[("age", &age), ("facing", direction.name())],
                                )
                                .unwrap_or(0);
                            self.decoration_set(cocoa_pos, st);
                        }
                    }
                }
            }
        }
    }

    fn decor_creaking_heart(
        &mut self,
        probability: f32,
        random: &mut WorldgenRandom,
        logs: &[Pos],
    ) {
        if logs.is_empty() {
            return;
        }
        if random.next_float() >= probability {
            return;
        }
        let heart_placements = shuffled_copy(logs, random);
        let data = self.level.data();
        let mut target: Option<Pos> = None;
        'outer: for pos in heart_placements {
            for dir in DIRECTIONS {
                let np = rel(pos, dir);
                let st = self.block(np);
                if !data
                    .block_tags
                    .contains("minecraft:logs", data.blocks.name(st))
                {
                    continue 'outer;
                }
            }
            target = Some(pos);
            break;
        }
        if let Some(pos) = target {
            let st = data
                .blocks
                .state(
                    "minecraft:creaking_heart",
                    &[("state", "dormant"), ("natural", "true")],
                )
                .unwrap_or(0);
            self.decoration_set(pos, st);
        }
    }

    fn decor_leave_vine(&mut self, probability: f32, random: &mut WorldgenRandom, leaves: &[Pos]) {
        let leaves: Vec<Pos> = leaves.to_vec();
        for pos in leaves {
            if random.next_float() < probability {
                let west = [pos[0] - 1, pos[1], pos[2]];
                if self.is_air(west) {
                    self.add_hanging_vine(west, "east");
                }
            }
            if random.next_float() < probability {
                let east = [pos[0] + 1, pos[1], pos[2]];
                if self.is_air(east) {
                    self.add_hanging_vine(east, "west");
                }
            }
            if random.next_float() < probability {
                let north = [pos[0], pos[1], pos[2] - 1];
                if self.is_air(north) {
                    self.add_hanging_vine(north, "south");
                }
            }
            if random.next_float() < probability {
                let south = [pos[0], pos[1], pos[2] + 1];
                if self.is_air(south) {
                    self.add_hanging_vine(south, "north");
                }
            }
        }
    }

    fn place_vine(&mut self, pos: Pos, dir_prop: &str) {
        let data = self.level.data();
        let st = data
            .blocks
            .default_state("minecraft:vine")
            .map(|s| data.blocks.with_property(s, dir_prop, "true"))
            .unwrap_or(0);
        self.decoration_set(pos, st);
    }

    fn add_hanging_vine(&mut self, pos: Pos, dir_prop: &str) {
        self.place_vine(pos, dir_prop);
        let mut cur = [pos[0], pos[1] - 1, pos[2]];
        let mut max_dir = 4;
        while self.is_air(cur) && max_dir > 0 {
            self.place_vine(cur, dir_prop);
            cur = [cur[0], cur[1] - 1, cur[2]];
            max_dir -= 1;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn decor_pale_moss(
        &mut self,
        leaves_probability: f32,
        trunk_probability: f32,
        ground_probability: f32,
        random: &mut WorldgenRandom,
        logs: &[Pos],
        leaves: &[Pos],
    ) {
        let shuffled_logs = shuffled_copy(logs, random);
        if shuffled_logs.is_empty() {
            return;
        }
        let mut origin = shuffled_logs[0];
        for p in &shuffled_logs {
            if p[1] < origin[1] {
                origin = *p;
            }
        }
        if random.next_float() < ground_probability {
            if let Some(f) = self.reg.configured.get("minecraft:pale_moss_patch") {
                let reg = self.reg;
                let level = &mut *self.level;
                f.place(level, reg, random, origin[0], origin[1] + 1, origin[2]);
            }
        }
        for pos in logs {
            if random.next_float() < trunk_probability {
                let down = [pos[0], pos[1] - 1, pos[2]];
                if self.is_air(down) {
                    self.add_moss_hanger(down, random);
                }
            }
        }
        for pos in leaves {
            if random.next_float() < leaves_probability {
                let down = [pos[0], pos[1] - 1, pos[2]];
                if self.is_air(down) {
                    self.add_moss_hanger(down, random);
                }
            }
        }
    }

    fn add_moss_hanger(&mut self, pos: Pos, random: &mut WorldgenRandom) {
        let default = self
            .level
            .data()
            .blocks
            .default_state("minecraft:pale_hanging_moss")
            .unwrap_or(0);
        let mut cur = pos;
        while self.is_air([cur[0], cur[1] - 1, cur[2]]) && !(random.next_float() < 0.5f32) {
            let st = self
                .level
                .data()
                .blocks
                .with_property(default, "tip", "false");
            self.decoration_set(cur, st);
            cur = [cur[0], cur[1] - 1, cur[2]];
        }
        let st = self
            .level
            .data()
            .blocks
            .with_property(default, "tip", "true");
        self.decoration_set(cur, st);
    }

    #[allow(clippy::too_many_arguments)]
    fn decor_place_on_ground(
        &mut self,
        tries: i32,
        radius: i32,
        height: i32,
        provider: &BlockStateProvider,
        random: &mut WorldgenRandom,
        logs: &[Pos],
        roots: &[Pos],
    ) {
        let block_positions = Self::lowest_trunk_or_root(logs, roots);
        if block_positions.is_empty() {
            return;
        }
        let origin = block_positions[0];
        let min_y = origin[1];
        let mut min_x = origin[0];
        let mut max_x = origin[0];
        let mut min_z = origin[2];
        let mut max_z = origin[2];
        for p in &block_positions {
            if p[1] == min_y {
                min_x = min_x.min(p[0]);
                max_x = max_x.max(p[0]);
                min_z = min_z.min(p[2]);
                max_z = max_z.max(p[2]);
            }
        }
        let min_x = min_x - radius;
        let max_x = max_x + radius;
        let min_y = min_y - height;
        let max_y = min_y + 2 * height;
        let min_z = min_z - radius;
        let max_z = max_z + radius;
        for _ in 0..tries {
            let px = random.next_int_between_inclusive(min_x, max_x);
            let py = random.next_int_between_inclusive(min_y, max_y);
            let pz = random.next_int_between_inclusive(min_z, max_z);
            let pos = [px, py, pz];
            let above_pos = [px, py + 1, pz];
            let above_state = self.block(above_pos);
            let data = self.level.data();
            let above_ok = data.blocks.is_air(above_state)
                || data.blocks.name(above_state) == "minecraft:vine";
            let solid = data.blocks.collision_full_block(self.block(pos));
            let height_ok = self
                .level
                .get_height(HeightmapType::MotionBlockingNoLeaves, px, pz)
                <= above_pos[1];
            if above_ok && solid && height_ok {
                let state = provider.get_state(
                    self.level,
                    random,
                    above_pos[0],
                    above_pos[1],
                    above_pos[2],
                );
                self.decoration_set(above_pos, state);
            }
        }
    }

    fn decor_shelf_mushroom(
        &mut self,
        probability: f32,
        random: &mut WorldgenRandom,
        logs: &[Pos],
    ) {
        if random.next_float() >= probability {
            return;
        }
        if logs.is_empty() {
            return;
        }
        let fallen = logs[0][1] == logs[logs.len() - 1][1];
        if fallen {
            let axis_x = logs[0][0] != logs[logs.len() - 1][0];
            let directions = if axis_x {
                [Direction::North, Direction::South]
            } else {
                [Direction::East, Direction::West]
            };
            for log_pos in logs {
                for facing in directions {
                    if random.next_float() <= 0.25f32 {
                        self.shelf_try_place_fallen(*log_pos, facing, random);
                    }
                }
            }
        } else {
            let first = Direction::get_random_horizontal(random);
            let directions = [first, first.clockwise_around_y()];
            let tree_base_y = logs[0][1];
            for log_pos in logs {
                let dy = log_pos[1] - tree_base_y;
                if (1..=4).contains(&dy) {
                    for facing in directions {
                        if random.next_float() <= 0.25f32
                            && self.shelf_try_place_standing(*log_pos, facing, random)
                        {
                            break;
                        }
                    }
                }
            }
        }
    }

    fn shelf_replaceable(&self, pos: Pos) -> bool {
        let data = self.level.data();
        if !data.blocks.can_be_replaced(self.block(pos)) {
            return false;
        }
        let is_water = |p: Pos| data.blocks.name(self.block(p)) == "minecraft:water";
        if is_water(pos)
            || is_water([pos[0] + 1, pos[1], pos[2]])
            || is_water([pos[0] - 1, pos[1], pos[2]])
            || is_water([pos[0], pos[1], pos[2] - 1])
            || is_water([pos[0], pos[1], pos[2] + 1])
        {
            return false;
        }
        true
    }

    fn shelf_has_mushroom_at(&self, pos: Pos) -> bool {
        self.level.data().blocks.name(self.block(pos)) == "minecraft:shelf_mushroom"
    }

    fn shelf_has_adjacent_mushroom(&self, pos: Pos) -> bool {
        for dir in HORIZONTAL {
            if self.shelf_has_mushroom_at(rel(pos, dir)) {
                return true;
            }
        }
        false
    }

    fn shelf_place_mushroom(&mut self, pos: Pos, facing: Direction, random: &mut WorldgenRandom) {
        let age = random.next_int_bound(2).to_string();
        let st = self
            .level
            .data()
            .blocks
            .state(
                "minecraft:shelf_mushroom",
                &[("age", &age), ("facing", facing.name())],
            )
            .unwrap_or(0);
        self.decoration_set(pos, st);
    }

    fn shelf_try_place_standing(
        &mut self,
        log_pos: Pos,
        facing: Direction,
        random: &mut WorldgenRandom,
    ) -> bool {
        let mushroom_pos = rel(log_pos, facing);
        if !self.shelf_replaceable(mushroom_pos) {
            return false;
        }
        if self.shelf_has_mushroom_at([mushroom_pos[0], mushroom_pos[1] - 1, mushroom_pos[2]]) {
            return false;
        }
        self.shelf_place_mushroom(mushroom_pos, facing, random);
        true
    }

    fn shelf_try_place_fallen(
        &mut self,
        log_pos: Pos,
        facing: Direction,
        random: &mut WorldgenRandom,
    ) {
        let mushroom_pos = rel(log_pos, facing);
        if self.shelf_replaceable(mushroom_pos)
            && !self.shelf_has_adjacent_mushroom(mushroom_pos)
            && !self.shelf_has_adjacent_mushroom(log_pos)
        {
            self.shelf_place_mushroom(mushroom_pos, facing, random);
        }
    }

    fn decor_trunk_vine(&mut self, random: &mut WorldgenRandom, logs: &[Pos]) {
        let logs: Vec<Pos> = logs.to_vec();
        for pos in logs {
            if random.next_int_bound(3) > 0 {
                let west = [pos[0] - 1, pos[1], pos[2]];
                if self.is_air(west) {
                    self.place_vine(west, "east");
                }
            }
            if random.next_int_bound(3) > 0 {
                let east = [pos[0] + 1, pos[1], pos[2]];
                if self.is_air(east) {
                    self.place_vine(east, "west");
                }
            }
            if random.next_int_bound(3) > 0 {
                let north = [pos[0], pos[1], pos[2] - 1];
                if self.is_air(north) {
                    self.place_vine(north, "south");
                }
            }
            if random.next_int_bound(3) > 0 {
                let south = [pos[0], pos[1], pos[2] + 1];
                if self.is_air(south) {
                    self.place_vine(south, "north");
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // updateLeaves
    // -----------------------------------------------------------------------

    fn update_leaves(&mut self, min: Pos, shape: &mut VoxelShape) {
        let fill = |p: Pos, shape: &mut VoxelShape| {
            shape.fill(p[0] - min[0], p[1] - min[1], p[2] - min[2]);
        };
        for p in &self.logs {
            fill(*p, shape);
        }
        for p in &self.decorations {
            fill(*p, shape);
        }
        for p in &self.roots {
            fill(*p, shape);
        }
        let max = [
            min[0] + shape.xs as i32 - 1,
            min[1] + shape.ys as i32 - 1,
            min[2] + shape.zs as i32 - 1,
        ];
        let inside = |p: Pos| {
            p[0] >= min[0]
                && p[0] <= max[0]
                && p[1] >= min[1]
                && p[1] <= max[1]
                && p[2] >= min[2]
                && p[2] <= max[2]
        };
        let mut blocks_to_check: Vec<Pos> = hashset_order(&self.logs);
        let mut next_blocks: Vec<Pos> = Vec::new();
        let mut distance = 0i32;
        while !blocks_to_check.is_empty() || !next_blocks.is_empty() {
            if blocks_to_check.is_empty() {
                blocks_to_check = std::mem::take(&mut next_blocks);
                distance += 1;
            }
            let pos = blocks_to_check.pop().unwrap();
            let neighbor_distance = distance + 1;
            for dir in DIRECTIONS {
                let np = rel(pos, dir);
                if !inside(np) {
                    continue;
                }
                let ix = np[0] - min[0];
                let iy = np[1] - min[1];
                let iz = np[2] - min[2];
                if !shape.is_full(ix, iy, iz) {
                    let ns = self.level.get_block(np[0], np[1], np[2]);
                    let new_state = {
                        let data = self.level.data();
                        match get_optional_distance_at(data, ns) {
                            Some(existing) if existing >= neighbor_distance => {
                                Some(data.blocks.with_property(
                                    ns,
                                    "distance",
                                    &neighbor_distance.to_string(),
                                ))
                            }
                            _ => None,
                        }
                    };
                    if let Some(new_state) = new_state {
                        self.level.set_block(np[0], np[1], np[2], new_state);
                        shape.fill(ix, iy, iz);
                        if neighbor_distance + 1 < 7 {
                            next_blocks.push(np);
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Free helpers for foliage placers
// ---------------------------------------------------------------------------

impl FoliagePlacer {
    fn foliage_height(&self, random: &mut WorldgenRandom, tree_height: i32) -> i32 {
        match &self.kind {
            FoliageKind::Blob { height } => *height,
            FoliageKind::Bush { height } => *height,
            FoliageKind::Fancy { height } => *height,
            FoliageKind::Acacia => 0,
            FoliageKind::Cherry { height, .. } => height.sample(random),
            FoliageKind::DarkOak => 4,
            FoliageKind::MegaJungle { height } => *height,
            FoliageKind::MegaPine { crown_height } => crown_height.sample(random),
            FoliageKind::Pine { height } => height.sample(random),
            FoliageKind::Poplar { height, .. } => height.sample(random),
            FoliageKind::RandomSpread { foliage_height, .. } => foliage_height.sample(random),
            FoliageKind::Spruce { trunk_height } => {
                4.max(tree_height - trunk_height.sample(random))
            }
        }
    }

    fn foliage_radius(&self, random: &mut WorldgenRandom, trunk_height: i32) -> i32 {
        match &self.kind {
            FoliageKind::Pine { .. } => {
                self.radius.sample(random) + random.next_int_bound((trunk_height + 1).max(1))
            }
            _ => self.radius.sample(random),
        }
    }
}

fn should_skip_location_signed(
    fp: &FoliagePlacer,
    random: &mut WorldgenRandom,
    dx: i32,
    y: i32,
    dz: i32,
    current_radius: i32,
    double_trunk: bool,
) -> bool {
    if let FoliageKind::DarkOak = fp.kind {
        let cond = y != 0
            || !double_trunk
            || (dx != -current_radius && dx < current_radius)
            || (dz != -current_radius && dz < current_radius);
        if !cond {
            return true;
        }
    }
    let (min_dx, min_dz) = if double_trunk {
        (dx.abs().min((dx - 1).abs()), dz.abs().min((dz - 1).abs()))
    } else {
        (dx.abs(), dz.abs())
    };
    should_skip_location(fp, random, min_dx, y, min_dz, current_radius, double_trunk)
}

fn should_skip_location(
    fp: &FoliagePlacer,
    random: &mut WorldgenRandom,
    dx: i32,
    y: i32,
    dz: i32,
    current_radius: i32,
    double_trunk: bool,
) -> bool {
    match &fp.kind {
        FoliageKind::Blob { .. } => {
            dx == current_radius
                && dz == current_radius
                && (random.next_int_bound(2) == 0 || y == 0)
        }
        FoliageKind::Bush { .. } => {
            dx == current_radius && dz == current_radius && random.next_int_bound(2) == 0
        }
        FoliageKind::Fancy { .. } => {
            let a = dx as f32 + 0.5;
            let b = dz as f32 + 0.5;
            a * a + b * b > (current_radius * current_radius) as f32
        }
        FoliageKind::Acacia => {
            if y == 0 {
                (dx > 1 || dz > 1) && dx != 0 && dz != 0
            } else {
                dx == current_radius && dz == current_radius && current_radius > 0
            }
        }
        FoliageKind::Cherry {
            wide_bottom_layer_hole_chance,
            corner_hole_chance,
            ..
        } => {
            if y == -1
                && (dx == current_radius || dz == current_radius)
                && random.next_float() < *wide_bottom_layer_hole_chance
            {
                return true;
            }
            let corner = dx == current_radius && dz == current_radius;
            let wide_layer = current_radius > 2;
            if wide_layer {
                corner
                    || (dx + dz > current_radius * 2 - 2
                        && random.next_float() < *corner_hole_chance)
            } else {
                corner && random.next_float() < *corner_hole_chance
            }
        }
        FoliageKind::DarkOak => {
            if y == -1 && !double_trunk {
                dx == current_radius && dz == current_radius
            } else if y == 1 {
                dx + dz > current_radius * 2 - 2
            } else {
                false
            }
        }
        FoliageKind::MegaJungle { .. } | FoliageKind::MegaPine { .. } => {
            if dx + dz >= 7 {
                true
            } else {
                dx * dx + dz * dz > current_radius * current_radius
            }
        }
        FoliageKind::Pine { .. } | FoliageKind::Spruce { .. } => {
            dx == current_radius && dz == current_radius && current_radius > 0
        }
        FoliageKind::Poplar { .. } => false,
        FoliageKind::RandomSpread { .. } => false,
    }
}

fn poplar_partial_row(foliage_height: i32, y: i32) -> bool {
    foliage_height - 1 == y || foliage_height - 2 == y
}

fn poplar_corner_to_cut(dx: i32, dz: i32, current_radius: i32, partial: bool, flip: bool) -> i32 {
    let is_small = if flip {
        (dx > 0 && dz > 0) || (dz < 0 && dx < 0)
    } else {
        (dx > 0 && dz < 0) || (dz > 0 && dx < 0)
    };
    if is_small {
        current_radius - 1
    } else if partial {
        current_radius + 1
    } else {
        current_radius
    }
}

fn poplar_within_rhombus(
    current_radius: i32,
    abs_dx: i32,
    abs_dz: i32,
    corner: i32,
    additional: i32,
) -> bool {
    abs_dx + abs_dz <= current_radius * 2 - (corner + additional)
}

#[allow(clippy::too_many_arguments)]
fn poplar_should_skip(
    random: &mut WorldgenRandom,
    dx: i32,
    y: i32,
    dz: i32,
    current_radius: i32,
    foliage_height: i32,
    flip: bool,
    side_hole_chance: f32,
) -> bool {
    let partial = poplar_partial_row(foliage_height, y);
    let corner = poplar_corner_to_cut(dx, dz, current_radius, partial, flip);
    let abs_dx = dx.abs();
    let abs_dz = dz.abs();
    let is_edge = abs_dx == current_radius || abs_dz == current_radius;
    if partial && is_edge {
        return true;
    }
    let additional = if random.next_float() <= side_hole_chance {
        1
    } else {
        0
    };
    !poplar_within_rhombus(current_radius, abs_dx, abs_dz, corner, additional)
}

fn fancy_tree_shape(height: i32, y: i32) -> f32 {
    if (y as f32) < (height as f32) * 0.3f32 {
        return -1.0;
    }
    let radius = height as f32 / 2.0;
    let adjacent = radius - y as f32;
    let mut distance = (radius * radius - adjacent * adjacent).sqrt();
    if adjacent == 0.0 {
        distance = radius;
    } else if adjacent.abs() >= radius {
        return 0.0;
    }
    distance * 0.5
}

fn fancy_trim_branches(height: i32, local_y: i32) -> bool {
    (local_y as f64) >= (height as f64) * 0.2
}

fn fancy_log_axis(start: Pos, p: Pos) -> Axis {
    let xdiff = (p[0] - start[0]).abs();
    let zdiff = (p[2] - start[2]).abs();
    let maxdiff = xdiff.max(zdiff);
    if maxdiff > 0 {
        if xdiff == maxdiff { Axis::X } else { Axis::Z }
    } else {
        Axis::Y
    }
}

fn get_shuffled_branch_directions(random: &mut WorldgenRandom) -> Vec<Direction> {
    let mut dirs: Vec<Direction> = DIRECTIONS.to_vec();
    shuffle(&mut dirs, random);
    dirs.into_iter().filter(|d| d.axis() != Axis::Y).collect()
}

impl TrunkPlacer {
    fn tree_height(&self, random: &mut WorldgenRandom) -> i32 {
        self.base_height
            + random.next_int_bound(self.height_rand_a + 1)
            + random.next_int_bound(self.height_rand_b + 1)
    }
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
pub fn place_tree(
    cfg: &TreeConfig,
    level: &mut dyn LevelView,
    reg: &FeatureRegistry,
    random: &mut WorldgenRandom,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    let mut builder = TreeBuilder::new(cfg, level, reg);
    let result = builder.do_place(random, [x, y, z]);
    if result && (!builder.logs.is_empty() || !builder.leaves.is_empty()) {
        if !cfg.decorators.is_empty() {
            builder.run_decorators(random);
        }
        let mut min = [i32::MAX, i32::MAX, i32::MAX];
        let mut max = [i32::MIN, i32::MIN, i32::MIN];
        let mut any = false;
        for list in [
            &builder.roots,
            &builder.logs,
            &builder.leaves,
            &builder.decorations,
        ] {
            for p in list {
                any = true;
                min[0] = min[0].min(p[0]);
                min[1] = min[1].min(p[1]);
                min[2] = min[2].min(p[2]);
                max[0] = max[0].max(p[0]);
                max[1] = max[1].max(p[1]);
                max[2] = max[2].max(p[2]);
            }
        }
        if !any {
            return false;
        }
        let xs = (max[0] - min[0] + 1) as usize;
        let ys = (max[1] - min[1] + 1) as usize;
        let zs = (max[2] - min[2] + 1) as usize;
        let mut shape = VoxelShape::new(xs, ys, zs);
        builder.update_leaves(min, &mut shape);
        let leaves: Vec<Pos> = builder.leaves.clone();
        for p in leaves {
            let lx = p[0] - min[0];
            let ly = p[1] - min[1];
            let lz = p[2] - min[2];
            if !shape.is_full(lx, ly, lz) {
                shape.fill(lx, ly, lz);
            }
        }
        update_shape_at_edge(builder.level, &shape, min[0], min[1], min[2]);
        return true;
    }
    false
}
