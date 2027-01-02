//! `PlacementModifier` (18 types), `PlacedFeature` and the `FeaturePlacer`
//! explicit-stack DFS from vanilla 26.4.1.

use std::sync::OnceLock;

use serde_json::Value;

use crate::data::VanillaData;
use crate::decoration::level_view::{HeightmapType, LevelView};
use crate::decoration::meta::BiomeFeatures;
use crate::decoration::predicates::{BlockPredicate, parse_direction, parse_offset};
use crate::decoration::providers::{HeightProvider, IntProvider};
use crate::error::{WorldError, WorldResult};
use crate::noise::random::WorldgenRandom;
use crate::noise::simplex::SimplexNoise;

/// Lightweight `#[cfg(test)]`-only profiling counters for the 85% hot path.
/// Disabled by default; enabled by `placement::diag::profile_hot_path`.
#[cfg(test)]
pub(crate) mod prof {
    use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
    use std::time::Instant;

    pub static ENABLED: AtomicBool = AtomicBool::new(false);
    pub static PLACE_NS: AtomicU64 = AtomicU64::new(0);
    pub static PLACE_CALLS: AtomicUsize = AtomicUsize::new(0);
    pub static ENV_NS: AtomicU64 = AtomicU64::new(0);
    pub static MODIFY_NS: AtomicU64 = AtomicU64::new(0);
    pub static MODIFY_CALLS: AtomicUsize = AtomicUsize::new(0);
    pub static FEATURE_PLACE_NS: AtomicU64 = AtomicU64::new(0);
    pub static FEATURE_CALLS: AtomicUsize = AtomicUsize::new(0);
    pub static BIOME_AT_NS: AtomicU64 = AtomicU64::new(0);
    pub static HAS_FEATURE_NS: AtomicU64 = AtomicU64::new(0);
    pub static BIOME_CHECKS: AtomicUsize = AtomicUsize::new(0);
    pub static MOD_NS: [AtomicU64; 18] = [
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
    ];
    pub static MOD_CALLS: [AtomicUsize; 18] = [
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
    ];
    pub static SEL_RESOLVE_NS: AtomicU64 = AtomicU64::new(0);
    pub static SEL_RESOLVE_CALLS: AtomicUsize = AtomicUsize::new(0);
    pub static SEL_INLINE: AtomicUsize = AtomicUsize::new(0);
    pub static SEL_STR: AtomicUsize = AtomicUsize::new(0);
    pub static SEL_FORMAT_NS: AtomicU64 = AtomicU64::new(0);
    pub static STATE_LOOKUP_NS: AtomicU64 = AtomicU64::new(0);
    pub static STATE_LOOKUP_CALLS: AtomicUsize = AtomicUsize::new(0);

    pub const FEAT_TYPES: [&str; 22] = [
        "ore",
        "scattered_ore",
        "tree",
        "random_selector",
        "sequence",
        "simple_random_selector",
        "weighted_random_selector",
        "random_boolean_selector",
        "simple_block",
        "vegetation_patch",
        "waterlogged_vegetation_patch",
        "overlay",
        "block_column",
        "disk",
        "spring_feature",
        "block_pile",
        "bamboo",
        "huge_fungus",
        "fallen_tree",
        "geode",
        "netherrack_replace_blobs",
        "other",
    ];
    pub static FEAT_NS: [AtomicU64; 22] = [
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
    ];
    pub static FEAT_CALLS: [AtomicUsize; 22] = [
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
    ];
    #[inline]
    pub fn feat_index(name: &str) -> usize {
        FEAT_TYPES
            .iter()
            .position(|&t| t == name)
            .unwrap_or(FEAT_TYPES.len() - 1)
    }

    pub const ORE_PHASES: [&str; 9] = [
        "ore_init_heightmap",
        "ore_data_pts_alloc",
        "ore_prune",
        "ore_columns_alloc",
        "ore_columns_loop",
        "ore_ensure_can_write",
        "ore_get_block",
        "ore_ruletest",
        "ore_air_and_set",
    ];
    pub static ORE_NS: [AtomicU64; 9] = [
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
    ];
    pub static ORE_CALLS: [AtomicUsize; 9] = [
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
    ];

    pub const MOD_NAMES: [&str; 18] = [
        "biome",
        "block_predicate_filter",
        "count",
        "count_on_every_layer",
        "environment_scan",
        "fixed_placement",
        "height_range",
        "heightmap",
        "in_square",
        "noise_based_count",
        "noise_threshold_count",
        "offset",
        "random_chance",
        "randomly_selected",
        "rarity_filter",
        "surface_relative_threshold_filter",
        "surface_water_depth_filter",
        "cuboid",
    ];

    #[inline]
    pub fn start() -> Option<Instant> {
        ENABLED.load(Ordering::Relaxed).then(Instant::now)
    }
    #[inline]
    pub fn add(counter: &AtomicU64, t0: Option<Instant>) {
        if let Some(t0) = t0 {
            counter.fetch_add(t0.elapsed().as_nanos() as u64, Ordering::Relaxed);
        }
    }
    #[inline]
    pub fn inc(counter: &AtomicUsize) {
        if ENABLED.load(Ordering::Relaxed) {
            counter.fetch_add(1, Ordering::Relaxed);
        }
    }
    pub fn reset() {
        ENABLED.store(false, Ordering::Relaxed);
        for c in [
            &PLACE_NS,
            &ENV_NS,
            &MODIFY_NS,
            &FEATURE_PLACE_NS,
            &BIOME_AT_NS,
            &HAS_FEATURE_NS,
            &SEL_RESOLVE_NS,
            &SEL_FORMAT_NS,
            &STATE_LOOKUP_NS,
        ] {
            c.store(0, Ordering::Relaxed);
        }
        for c in &MOD_NS {
            c.store(0, Ordering::Relaxed);
        }
        for c in [
            &PLACE_CALLS,
            &MODIFY_CALLS,
            &FEATURE_CALLS,
            &BIOME_CHECKS,
            &SEL_RESOLVE_CALLS,
            &SEL_INLINE,
            &SEL_STR,
            &STATE_LOOKUP_CALLS,
        ] {
            c.store(0, Ordering::Relaxed);
        }
        for c in &MOD_CALLS {
            c.store(0, Ordering::Relaxed);
        }
        for c in &FEAT_NS {
            c.store(0, Ordering::Relaxed);
        }
        for c in &FEAT_CALLS {
            c.store(0, Ordering::Relaxed);
        }
        for c in &ORE_NS {
            c.store(0, Ordering::Relaxed);
        }
        for c in &ORE_CALLS {
            c.store(0, Ordering::Relaxed);
        }
        ENABLED.store(true, Ordering::Relaxed);
    }
    pub fn report() -> String {
        let ns = |v: u64| (v as f64) / 1e6;
        let mut out = String::new();
        let _ = std::fmt::Write::write_fmt(
            &mut out,
            format_args!(
                "prof: place_calls={} place_ms={:.2} env_ms={:.2} modify_ms={:.2} feature_ms={:.2}\n\
                 prof: biome_at_ms={:.2} has_feature_ms={:.2} biome_checks={}\n\
                 prof: sel_resolve_ms={:.2} sel_calls={} sel_inline={} sel_str={} sel_format_ms={:.2}\n\
                 prof: state_lookup_ms={:.2} state_lookup_calls={}\n",
                PLACE_CALLS.load(Ordering::Relaxed),
                ns(PLACE_NS.load(Ordering::Relaxed)),
                ns(ENV_NS.load(Ordering::Relaxed)),
                ns(MODIFY_NS.load(Ordering::Relaxed)),
                ns(FEATURE_PLACE_NS.load(Ordering::Relaxed)),
                ns(BIOME_AT_NS.load(Ordering::Relaxed)),
                ns(HAS_FEATURE_NS.load(Ordering::Relaxed)),
                BIOME_CHECKS.load(Ordering::Relaxed),
                ns(SEL_RESOLVE_NS.load(Ordering::Relaxed)),
                SEL_RESOLVE_CALLS.load(Ordering::Relaxed),
                SEL_INLINE.load(Ordering::Relaxed),
                SEL_STR.load(Ordering::Relaxed),
                ns(SEL_FORMAT_NS.load(Ordering::Relaxed)),
                ns(STATE_LOOKUP_NS.load(Ordering::Relaxed)),
                STATE_LOOKUP_CALLS.load(Ordering::Relaxed),
            ),
        );
        for i in 0..18 {
            let calls = MOD_CALLS[i].load(Ordering::Relaxed);
            if calls > 0 {
                let _ = std::fmt::Write::write_fmt(
                    &mut out,
                    format_args!(
                        "prof: mod[{:02}] {:<32} calls={:<9} ms={:.2}\n",
                        i,
                        MOD_NAMES[i],
                        calls,
                        ns(MOD_NS[i].load(Ordering::Relaxed))
                    ),
                );
            }
        }
        let mut ft: Vec<(u64, usize, &str)> = (0..FEAT_TYPES.len())
            .map(|i| {
                (
                    FEAT_NS[i].load(Ordering::Relaxed),
                    FEAT_CALLS[i].load(Ordering::Relaxed),
                    FEAT_TYPES[i],
                )
            })
            .collect();
        ft.sort_by_key(|a| std::cmp::Reverse(a.0));
        for (ms, calls, name) in ft {
            if calls > 0 {
                let _ = std::fmt::Write::write_fmt(
                    &mut out,
                    format_args!(
                        "prof: feat {:<32} calls={:<9} ms={:.2}\n",
                        name,
                        calls,
                        ns(ms)
                    ),
                );
            }
        }
        for i in 0..ORE_PHASES.len() {
            let calls = ORE_CALLS[i].load(Ordering::Relaxed);
            if calls > 0 {
                let _ = std::fmt::Write::write_fmt(
                    &mut out,
                    format_args!(
                        "prof: {:<32} calls={:<9} ms={:.2}\n",
                        ORE_PHASES[i],
                        calls,
                        ns(ORE_NS[i].load(Ordering::Relaxed))
                    ),
                );
            }
        }
        out
    }
}

/// Small stack/vector with inline storage for the common case, spilling to
/// `Vec` only when a modifier or DFS stack exceeds `N` entries.
#[derive(Debug)]
pub struct SmallStack<T: Copy, const N: usize> {
    inline: [T; N],
    len: usize,
    spill: Vec<T>,
}

impl<T: Copy, const N: usize> SmallStack<T, N> {
    #[inline]
    fn new(fill: T) -> Self {
        Self {
            inline: [fill; N],
            len: 0,
            spill: Vec::new(),
        }
    }
    #[inline]
    fn push(&mut self, p: T) {
        if self.len < N {
            self.inline[self.len] = p;
            self.len += 1;
        } else {
            self.spill.push(p);
        }
    }
    #[inline]
    fn pop(&mut self) -> Option<T> {
        if let Some(p) = self.spill.pop() {
            return Some(p);
        }
        if self.len > 0 {
            self.len -= 1;
            return Some(self.inline[self.len]);
        }
        None
    }
    #[inline]
    fn clear(&mut self) {
        self.len = 0;
        self.spill.clear();
    }
    #[inline]
    fn len(&self) -> usize {
        self.len + self.spill.len()
    }
    #[inline]
    fn get(&self, i: usize) -> Option<T> {
        if i < self.len {
            Some(self.inline[i])
        } else {
            self.spill.get(i - self.len).copied()
        }
    }
    #[inline]
    fn each(&self, mut f: impl FnMut(T)) {
        for &p in &self.inline[..self.len] {
            f(p);
        }
        for &p in &self.spill {
            f(p);
        }
    }
}

/// Sink accepted by `PlacementModifier::modify*`: `Vec` for external callers,
/// `SmallStack` for the allocation-free `place_inner` hot path.
pub trait PositionSink {
    fn push(&mut self, p: [i32; 3]);
}

impl PositionSink for Vec<[i32; 3]> {
    #[inline]
    fn push(&mut self, p: [i32; 3]) {
        Vec::push(self, p);
    }
}
impl<const N: usize> PositionSink for SmallStack<[i32; 3], N> {
    #[inline]
    fn push(&mut self, p: [i32; 3]) {
        SmallStack::push(self, p);
    }
}

#[cfg(test)]
struct ModifyGuard {
    t0: Option<std::time::Instant>,
    idx: usize,
}
#[cfg(test)]
impl Drop for ModifyGuard {
    fn drop(&mut self) {
        prof::add(&prof::MODIFY_NS, self.t0);
        prof::add(&prof::MOD_NS[self.idx], self.t0);
    }
}

fn biome_info_noise() -> &'static SimplexNoise {
    static NOISE: OnceLock<SimplexNoise> = OnceLock::new();
    NOISE.get_or_init(|| {
        let mut r = crate::noise::random::RandomSource::legacy(2345);
        SimplexNoise::new(&mut r, true)
    })
}

/// Process-wide cache of `QEXED_FDEBUG`: read once instead of a locked env
/// scan on every placement modifier step (millions of calls per 5×5 window).
fn debug_feature_id() -> Option<&'static str> {
    static DEBUG: OnceLock<Option<String>> = OnceLock::new();
    DEBUG
        .get_or_init(|| std::env::var("QEXED_FDEBUG").ok())
        .as_deref()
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
        xz_size: IntProvider,
        y_size: IntProvider,
        include_edges: bool,
        include_interior: bool,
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
                xz_size: IntProvider::from_json(v.get("xz_size").unwrap_or(&Value::Null))?,
                y_size: IntProvider::from_json(v.get("y_size").unwrap_or(&Value::Null))?,
                include_edges: v
                    .get("include_edges")
                    .and_then(Value::as_bool)
                    .unwrap_or(true),
                include_interior: v
                    .get("include_interior")
                    .and_then(Value::as_bool)
                    .unwrap_or(true),
            }),
            other => Err(WorldError::Unsupported(format!(
                "PlacementModifier {other}"
            ))),
        }
    }

    #[cfg(test)]
    fn prof_index(&self) -> usize {
        match self {
            PlacementModifier::Biome => 0,
            PlacementModifier::BlockPredicateFilter { .. } => 1,
            PlacementModifier::Count { .. } => 2,
            PlacementModifier::CountOnEveryLayer { .. } => 3,
            PlacementModifier::EnvironmentScan { .. } => 4,
            PlacementModifier::FixedPlacement { .. } => 5,
            PlacementModifier::HeightRange { .. } => 6,
            PlacementModifier::Heightmap { .. } => 7,
            PlacementModifier::InSquare => 8,
            PlacementModifier::NoiseBasedCount { .. } => 9,
            PlacementModifier::NoiseThresholdCount { .. } => 10,
            PlacementModifier::Offset { .. } => 11,
            PlacementModifier::RandomChance { .. } => 12,
            PlacementModifier::RandomlySelected { .. } => 13,
            PlacementModifier::RarityFilter { .. } => 14,
            PlacementModifier::SurfaceRelativeThresholdFilter { .. } => 15,
            PlacementModifier::SurfaceWaterDepthFilter { .. } => 16,
            PlacementModifier::Cuboid { .. } => 17,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn modify<S: PositionSink>(
        &self,
        level: &dyn LevelView,
        random: &mut WorldgenRandom,
        origin: [i32; 3],
        top_feature: Option<&str>,
        biome_features: &BiomeFeatures,
        out: &mut S,
    ) {
        self.modify_indexed(
            level,
            random,
            origin,
            top_feature,
            None,
            None,
            biome_features,
            out,
        );
    }

    /// Same as `modify`, with an optional dense `BiomeFeatureIndex` fast path
    /// for `PlacementModifier::Biome` (no behavior change; falls back to the
    /// string-based `BiomeFeatures::has_feature` when no index is supplied).
    #[allow(clippy::too_many_arguments)]
    pub fn modify_indexed<S: PositionSink>(
        &self,
        level: &dyn LevelView,
        random: &mut WorldgenRandom,
        origin: [i32; 3],
        top_feature: Option<&str>,
        top_feature_index: Option<u32>,
        biome_index: Option<&crate::decoration::features::BiomeFeatureIndex>,
        biome_features: &BiomeFeatures,
        out: &mut S,
    ) {
        #[cfg(test)]
        let _guard = ModifyGuard {
            t0: prof::start(),
            idx: self.prof_index(),
        };
        #[cfg(test)]
        prof::inc(&prof::MODIFY_CALLS);
        #[cfg(test)]
        prof::inc(&prof::MOD_CALLS[_guard.idx]);
        let data = level.data();
        match self {
            PlacementModifier::Biome => {
                let Some(top) = top_feature else {
                    return;
                };
                #[cfg(test)]
                let t_at = prof::start();
                let biome = level.biome_at(origin[0], origin[1], origin[2]);
                #[cfg(test)]
                {
                    prof::add(&prof::BIOME_AT_NS, t_at);
                    prof::inc(&prof::BIOME_CHECKS);
                }
                #[cfg(test)]
                let t_hf = prof::start();
                let ok = match (top_feature_index, biome_index) {
                    (Some(idx), Some(index)) => index.has_feature(&biome, idx),
                    _ => biome_features.has_feature(&biome, top),
                };
                #[cfg(test)]
                prof::add(&prof::HAS_FEATURE_NS, t_hf);
                if ok {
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
                placements[idx].modify_indexed(
                    level,
                    random,
                    origin,
                    top_feature,
                    top_feature_index,
                    biome_index,
                    biome_features,
                    out,
                );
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
            // `CuboidPlacement#modify` (26.4.1): y_size is sampled first, then
            // xz_size twice; positions are offset by (x, y, z) and filtered by
            // include_edges / include_interior.
            PlacementModifier::Cuboid {
                xz_size,
                y_size,
                include_edges,
                include_interior,
            } => {
                let ny = y_size.sample(random);
                let nx = xz_size.sample(random);
                let nz = xz_size.sample(random);
                for x in 0..nx {
                    let x_edge = x == 0 || x == nx - 1;
                    for y in 0..ny {
                        let y_edge = y == 0 || y == ny - 1;
                        for z in 0..nz {
                            let z_edge = z == 0 || z == nz - 1;
                            if !include_edges
                                && ((x_edge && y_edge) || (z_edge && y_edge) || (x_edge && z_edge))
                            {
                                continue;
                            }
                            if !include_interior && !(x_edge || y_edge || z_edge) {
                                continue;
                            }
                            out.push([origin[0] + x, origin[1] + y, origin[2] + z]);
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
    while y > level.min_y() {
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

#[cfg(test)]
struct PlaceGuard {
    t0: Option<std::time::Instant>,
}
#[cfg(test)]
impl Drop for PlaceGuard {
    fn drop(&mut self) {
        prof::add(&prof::PLACE_NS, self.t0);
    }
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
    #[cfg(test)]
    let _guard = PlaceGuard { t0: prof::start() };
    #[cfg(test)]
    prof::inc(&prof::PLACE_CALLS);
    let top_feature = if biome_check {
        Some(pf.id.as_str())
    } else {
        None
    };
    let top_feature_index = if biome_check {
        reg.feature_indices.get(pf.id.as_str()).copied()
    } else {
        None
    };
    if pf.placement.is_empty() {
        return pf
            .feature
            .place(level, reg, random, origin[0], origin[1], origin[2]);
    }
    let mut positions: SmallStack<[i32; 3], 16> = SmallStack::new([0; 3]);
    let mut modifier_indices: SmallStack<usize, 16> = SmallStack::new(0);
    let mut placed_any = false;
    let mut modified: SmallStack<[i32; 3], 64> = SmallStack::new([0; 3]);
    positions.push(origin);
    modifier_indices.push(0);
    while let Some(pos) = positions.pop() {
        let mi = modifier_indices.pop().unwrap();
        let modifier = &pf.placement[mi];
        modified.clear();
        modifier.modify_indexed(
            &*level,
            random,
            pos,
            top_feature,
            top_feature_index,
            Some(&reg.biome_feature_index),
            reg.biome_features(),
            &mut modified,
        );
        let next = mi + 1;
        #[cfg(test)]
        let t_env = prof::start();
        let debug_feature = debug_feature_id().is_some_and(|id| id == pf.id.as_str());
        #[cfg(test)]
        prof::add(&prof::ENV_NS, t_env);
        if debug_feature {
            log::info!(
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
            // Reverse push order preserves the original DFS LIFO visitation.
            for i in (0..modified.len()).rev() {
                positions.push(modified.get(i).unwrap());
                modifier_indices.push(next);
            }
        } else {
            modified.each(|p| {
                #[cfg(test)]
                let t_feat = prof::start();
                #[cfg(test)]
                prof::inc(&prof::FEATURE_CALLS);
                placed_any |= pf.feature.place(level, reg, random, p[0], p[1], p[2]);
                #[cfg(test)]
                prof::add(&prof::FEATURE_PLACE_NS, t_feat);
            });
        }
    }
    placed_any
}

#[cfg(test)]
mod diag {
    use std::time::Instant;

    use crate::World;
    use crate::data::VanillaData;
    use crate::density::ParsedDensityFunctions;

    use super::prof;

    /// Diagnostic-only profile of `place_with_biome_check` on the exact
    /// `decorated_throughput_gate` workload (16×16 = 256 target chunks).
    /// Writes the report to `QEXED_PROFILE_OUT`; no stdout macros.
    #[test]
    #[ignore = "diagnostic placement hot-path profile; run with -- --ignored"]
    fn profile_hot_path() {
        let data = VanillaData::bundled().unwrap();
        let parsed = ParsedDensityFunctions::load(&data).unwrap();
        let targets: Vec<(i32, i32)> = (0..16)
            .flat_map(|z| (0..16).map(move |x| (100 + x, 200 + z)))
            .collect();
        let mut world = World::new(&data, &parsed, 12345, "normal", "overworld").unwrap();
        // Pass 1: uninstrumented wall-clock measurement (matches the throughput gate).
        let start = Instant::now();
        let chunks = world.generate_chunks(&targets).unwrap();
        let elapsed = start.elapsed().as_secs_f64().max(1e-6);
        let mut report = format!(
            "UNINSTRUMENTED elapsed={elapsed:.3}s chunks={} rate={:.2}/s ms_per_chunk={:.2}\n",
            chunks.len(),
            chunks.len() as f64 / elapsed,
            elapsed * 1000.0 / chunks.len() as f64
        );
        drop(chunks);
        // Pass 2: instrumented breakdown of `place_with_biome_check`.
        prof::reset();
        let start = Instant::now();
        let chunks = world.generate_chunks(&targets).unwrap();
        let elapsed = start.elapsed().as_secs_f64().max(1e-6);
        prof::ENABLED.store(false, std::sync::atomic::Ordering::Relaxed);
        report.push_str(&format!(
            "elapsed={elapsed:.3}s chunks={} rate={:.2}/s ms_per_chunk={:.2}\n",
            chunks.len(),
            chunks.len() as f64 / elapsed,
            elapsed * 1000.0 / chunks.len() as f64
        ));
        report.push_str(&prof::report());
        if let Ok(path) = std::env::var("QEXED_PROFILE_OUT") {
            std::fs::write(path, report).expect("write profile report");
        }
        assert!(!chunks.is_empty());
    }
}
