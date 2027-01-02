//! `/locate` 建筑查询：对齐 Minecraft Java 26.4.1 的 `structure_set` 确定性生成。
//!
//! 原版依据（MC Wiki Java 26.4.1）：
//! <https://minecraft.wiki/w/Locate>、<https://minecraft.wiki/w/Structure>；
//! `joined-26.4.1.jar` 中：
//! `net.minecraft.world.level.levelgen.structure.placement.RandomSpreadStructurePlacement#getPotentialStructureChunk`、
//! `AbstractSpreadingStructurePlacement#applyAdditionalChunkRestrictions`、
//! `ChunkGeneratorStructureState#generateRingPositions`、
//! `ChunkGenerator#findNearestMapStructure`、`LocateCommand#locateStructure`。
//!
//! 数据包来源：`crates/world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure_set/*.json`
//! 与 `worldgen/structure/*.json`（源码内嵌 26.4.1 快照，避免运行时工作目录依赖）。
//!
//! 为确保「同 seed 下结构位置完全确定，与玩家坐标无关」，候选搜索环固定以世界原点
//! `(0, 0)` 对应的 region 网格为中心，按原版 `findNearestMapStructure` 的方形环顺序
//! 向外扩展；`origin_x`/`origin_z` 只用于接口兼容，不参与候选坐标计算。

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};

use qexed_world::data::VanillaData;
use qexed_world::density::{ParsedDensityFunctions, SamplerContext};
use qexed_world::generator::WorldGenerator;
use serde_json::Value;

/// 原版 `/locate structure` 默认搜索半径（`ChunkGenerator#findNearestMapStructure` 的 `100`，
/// 单位为 `spacing` 个区块构成的 region 环数）。
pub const DEFAULT_SEARCH_RADIUS: i32 = 100;

/// 区块边长（方块数）。
pub const CHUNK_SIZE: i32 = 16;

const LCG_MULTIPLIER: u64 = 0x0005_DEEC_E66D;
const LCG_INCREMENT: u64 = 0xB;
const LCG_MASK: u64 = (1u64 << 48) - 1;

/// `RandomSpreadType`（`linear` / `triangular`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpreadType {
    Linear,
    Triangular,
}

impl SpreadType {
    /// 与 `net.minecraft.world.level.levelgen.structure.placement.RandomSpreadType#evaluate` 一致。
    fn evaluate(self, rng: &mut LegacyRandomSource, bound: i32) -> i32 {
        match self {
            Self::Linear => rng.next_int_bounded(bound),
            Self::Triangular => {
                (rng.next_int_bounded(bound) + rng.next_int_bounded(bound)) / 2
            }
        }
    }
}

/// `AbstractSpreadingStructurePlacement$FrequencyReductionMethod`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrequencyReductionMethod {
    Default,
    LegacyType1,
    LegacyType2,
    LegacyType3,
}

/// `AbstractSpreadingStructurePlacement$ExclusionZone`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExclusionZone {
    pub other_set: String,
    pub chunk_count: i32,
}

/// `minecraft:random_spread` 参数（逐字段对应原版 structure_set JSON）。
#[derive(Debug, Clone, PartialEq)]
pub struct RandomSpreadPlacement {
    pub spacing: i32,
    pub separation: i32,
    pub salt: i32,
    pub spread_type: SpreadType,
    pub frequency: f32,
    pub frequency_reduction_method: FrequencyReductionMethod,
    pub locate_offset: [i32; 3],
    pub exclusion_zone: Option<ExclusionZone>,
}

/// `minecraft:concentric_rings` 参数。
#[derive(Debug, Clone, PartialEq)]
pub struct ConcentricRingsPlacement {
    pub distance: i32,
    pub spread: i32,
    pub count: i32,
    pub salt: i32,
    pub preferred_biomes: Option<String>,
    pub locate_offset: [i32; 3],
}

/// structure_set 的 `placement` 字段。
#[derive(Debug, Clone, PartialEq)]
pub enum Placement {
    RandomSpread(RandomSpreadPlacement),
    ConcentricRings(ConcentricRingsPlacement),
    Unsupported(String),
}

/// 解析自原版 `worldgen/structure_set/<id>.json` 的配置。
#[derive(Debug, Clone, PartialEq)]
pub struct StructureSetConfig {
    pub id: &'static str,
    pub placement: Placement,
    pub structures: Vec<String>,
}

impl StructureSetConfig {
    /// 该结构集在 `worldgen/structure/*.json` 中声明的生物群系标签（例如
    /// `#minecraft:has_structure/village_plains`）。
    pub fn biome_tags(&self) -> &'static [&'static str] {
        structure_biome_tags(self.id)
    }
}

/// 传给生物群系过滤回调的查询上下文。
#[derive(Debug, Clone, Copy)]
pub struct BiomeQuery<'a> {
    pub seed: i64,
    pub dimension: &'a str,
    pub structure_set_id: &'a str,
    /// 候选结构起始区块 X。
    pub chunk_x: i32,
    /// 候选结构起始区块 Z。
    pub chunk_z: i32,
    /// 对应原版 `RandomSource.fork()` 的种子（用于 `findBiomeHorizontal` 采样）。
    pub fork_seed: i64,
    /// `concentric_rings` 的 `preferred_biomes` 标签。
    pub preferred_biomes: Option<&'a str>,
}

/// 生物群系过滤接口：返回 `true` 表示候选位置允许生成该结构。
pub type BiomeFilter<'a> = dyn Fn(&BiomeQuery<'_>) -> bool + 'a;

/// 原版 `LegacyRandomSource` / `WorldgenRandom` 的 LCG 精确移植。
#[derive(Debug, Clone)]
pub struct LegacyRandomSource {
    seed: u64,
}

impl LegacyRandomSource {
    pub fn new(seed: i64) -> Self {
        let mut rng = Self { seed: 0 };
        rng.set_seed(seed);
        rng
    }

    pub fn set_seed(&mut self, seed: i64) {
        self.seed = (seed as u64 ^ LCG_MULTIPLIER) & LCG_MASK;
    }

    pub fn next(&mut self, bits: u32) -> i32 {
        self.seed = (self.seed.wrapping_mul(LCG_MULTIPLIER).wrapping_add(LCG_INCREMENT)) & LCG_MASK;
        (self.seed >> (48 - bits)) as i32
    }

    pub fn next_int(&mut self) -> i32 {
        self.next(32)
    }

    /// `BitRandomSource#nextInt(int)` 的精确实现（含 2 的幂快速路径与拒绝采样）。
    pub fn next_int_bounded(&mut self, bound: i32) -> i32 {
        assert!(bound > 0, "Bound must be positive");
        if (bound & (bound - 1)) == 0 {
            return ((bound as i64 * self.next(31) as i64) >> 31) as i32;
        }
        loop {
            let bits = self.next(31);
            let result = bits % bound;
            if bits
                .wrapping_sub(result)
                .wrapping_add(bound - 1)
                >= 0
            {
                return result;
            }
        }
    }

    pub fn next_long(&mut self) -> i64 {
        // Java: ((long) next(32) << 32) + next(32)，低位 i32 按符号扩展后相加。
        ((self.next(32) as i64) << 32).wrapping_add(self.next(32) as i64)
    }

    pub fn next_float(&mut self) -> f32 {
        self.next(24) as f32 * 5.960_464_5e-8_f32
    }

    pub fn next_double(&mut self) -> f64 {
        (((self.next(26) as i64) << 27) | (self.next(27) as i64)) as f64
            * 1.110_223_024_625_156_5e-16_f64
    }

    /// `WorldgenRandom#setLargeFeatureWithSalt(long, int, int, int)`。
    pub fn set_large_feature_with_salt(&mut self, seed: i64, x: i32, z: i32, salt: i32) {
        let s = (x as i64)
            .wrapping_mul(341_873_128_712)
            .wrapping_add((z as i64).wrapping_mul(132_897_987_541))
            .wrapping_add(seed)
            .wrapping_add(salt as i64);
        self.set_seed(s);
    }

    /// `WorldgenRandom#setLargeFeatureSeed(long, int, int)`（旧式 legacy reducer 使用）。
    pub fn set_large_feature_seed(&mut self, seed: i64, x: i32, z: i32) {
        self.set_seed(
            seed.wrapping_add(x as i64)
                .wrapping_add((10_000i32.wrapping_mul(z)) as i64),
        );
    }

    /// 对应原版 `RandomSource.fork()`：消费一次 `nextLong()` 并以其为种子派生子 RNG。
    pub fn fork(&mut self) -> Self {
        Self::new(self.next_long())
    }
}

/// `RandomSpreadStructurePlacement#getPotentialStructureChunk`：由 region 坐标确定性
/// 求候选结构起始区块坐标 `(chunk_x, chunk_z)`。
pub fn potential_structure_chunk(
    seed: i64,
    placement: &RandomSpreadPlacement,
    region_x: i32,
    region_z: i32,
) -> (i32, i32) {
    let mut rng = LegacyRandomSource::new(0);
    rng.set_large_feature_with_salt(seed, region_x, region_z, placement.salt);
    let spread = placement.spacing - placement.separation;
    let dx = placement.spread_type.evaluate(&mut rng, spread);
    let dz = placement.spread_type.evaluate(&mut rng, spread);
    (
        region_x.wrapping_mul(placement.spacing).wrapping_add(dx),
        region_z.wrapping_mul(placement.spacing).wrapping_add(dz),
    )
}

/// `AbstractSpreadingStructurePlacement#applyAdditionalChunkRestrictions`：
/// 按 `frequency` 与 `frequency_reduction_method` 判定候选是否保留。
pub fn apply_additional_chunk_restrictions(
    seed: i64,
    placement: &RandomSpreadPlacement,
    chunk_x: i32,
    chunk_z: i32,
) -> bool {
    if placement.frequency >= 1.0 {
        return true;
    }
    let mut rng = LegacyRandomSource::new(0);
    match placement.frequency_reduction_method {
        FrequencyReductionMethod::Default => {
            rng.set_large_feature_with_salt(seed, chunk_x, chunk_z, placement.salt);
            rng.next_float() < placement.frequency
        }
        FrequencyReductionMethod::LegacyType1 => {
            // legacyPillagerOutpostReducer
            let x = chunk_x >> 4;
            let z = chunk_z >> 4;
            rng.set_seed(((x ^ (z << 4)) as i64) ^ seed);
            let _ = rng.next_int();
            rng.next_int_bounded((1.0 / placement.frequency) as i32) == 0
        }
        FrequencyReductionMethod::LegacyType2 => {
            // legacyProbabilityReducerWithDouble
            rng.set_large_feature_seed(seed, chunk_x, chunk_z);
            rng.next_double() < placement.frequency as f64
        }
        FrequencyReductionMethod::LegacyType3 => {
            // legacyArbitrarySaltProbabilityReducer（salt 固定 10387320）
            rng.set_large_feature_with_salt(seed, chunk_x, chunk_z, 10_387_320);
            rng.next_float() < placement.frequency
        }
    }
}

/// `StructurePlacement#getLocatePos`：区块最小方块坐标 + `locate_offset`。
fn locate_pos(chunk_x: i32, chunk_z: i32, locate_offset: [i32; 3]) -> (i32, i32) {
    (
        chunk_x
            .wrapping_mul(CHUNK_SIZE)
            .wrapping_add(locate_offset[0]),
        chunk_z
            .wrapping_mul(CHUNK_SIZE)
            .wrapping_add(locate_offset[2]),
    )
}

fn floor_div(a: i32, b: i32) -> i32 {
    a.div_euclid(b)
}

/// `ChunkGeneratorStructureState#generateRingPositions` 的确定性部分：
/// 生成 `count` 个强力圈候选区块坐标（未做 `findBiomeHorizontal` 精修，
/// 过滤由 [`BiomeFilter`] 接管；每次迭代仍消费 `fork()` 以保持与 vanilla RNG 对齐）。
pub fn concentric_ring_positions(
    seed: i64,
    placement: &ConcentricRingsPlacement,
) -> Vec<(i32, i32, i64)> {
    if placement.count <= 0 {
        return Vec::new();
    }
    let mut rng = LegacyRandomSource::new(seed);
    let mut angle = rng.next_double() * std::f64::consts::TAU;
    let mut in_ring = 0usize;
    let mut ring = 0i32;
    let mut per_ring = placement.spread.max(1);
    let mut out = Vec::with_capacity(placement.count as usize);
    for index in 0..placement.count {
        let radius = (4 * placement.distance + placement.distance * ring * 6) as f64
            + (rng.next_double() - 0.5) * (placement.distance as f64 * 2.5);
        let x = java_round(angle.cos() * radius) as i32;
        let z = java_round(angle.sin() * radius) as i32;
        let fork_seed = rng.next_long();
        out.push((x, z, fork_seed));
        angle += std::f64::consts::TAU / per_ring as f64;
        in_ring += 1;
        if in_ring == per_ring as usize {
            in_ring = 0;
            ring += 1;
            per_ring += (2 * per_ring) / (ring + 1);
            per_ring = per_ring.min(placement.count - index);
            angle += rng.next_double() * std::f64::consts::TAU;
        }
    }
    out
}

/// Java `Math.round(double)`：`floor(x + 0.5)`（而非 Rust `f64::round` 的 half-away-from-zero）。
fn java_round(value: f64) -> i64 {
    (value + 0.5).floor() as i64
}

/// 按原版方形环顺序遍历以 region `(0, 0)` 为中心的半径 `0..=max_radius` 的所有 region。
fn visit_search_rings(max_radius: i32, mut visit: impl FnMut(i32, i32) -> Option<(i32, i32)>) -> Option<(i32, i32)> {
    let radius = max_radius.max(0);
    for r in 0..=radius {
        for dx in -r..=r {
            let border_x = dx == -r || dx == r;
            for dz in -r..=r {
                if !border_x && dz != -r && dz != r {
                    continue;
                }
                if let Some(found) = visit(dx, dz) {
                    return Some(found);
                }
            }
        }
    }
    None
}

/// 仅考虑已知维度独占的结构集（其余结构集由生物群系标签自然约束）。
fn dimension_allows(dimension: &str, structure_set_id: &str) -> bool {
    let dim = normalize_dimension(dimension);
    match structure_set_id {
        "minecraft:end_cities" => dim == "minecraft:the_end",
        "minecraft:nether_complexes" | "minecraft:nether_fossils" => dim == "minecraft:the_nether",
        _ => true,
    }
}

/// 按原版 `structure_set.json` 计算确定性结构坐标，使用内置 26.4.1 生物群系过滤。
///
/// `origin_x`/`origin_z` 与搜索中心无关（保证不同玩家位置返回同一结果）；
/// `max_radius` 为 region 环半径（原版 `/locate structure` 使用 `100`）。
pub fn locate_structure(
    seed: i64,
    dimension: &str,
    structure_set_id: &str,
    origin_x: i32,
    origin_z: i32,
    max_radius: i32,
) -> Option<(i32, i32)> {
    locate_structure_with_biome_filter(
        seed,
        dimension,
        structure_set_id,
        origin_x,
        origin_z,
        max_radius,
        Some(&vanilla_biome_allows as &BiomeFilter<'_>),
    )
}

/// 可注入生物群系过滤器的版本；传 `None` 则只按 structure_set 放置规则与频率削减筛选。
pub fn locate_structure_with_biome_filter(
    seed: i64,
    dimension: &str,
    structure_set_id: &str,
    _origin_x: i32,
    _origin_z: i32,
    max_radius: i32,
    biome_filter: Option<&BiomeFilter<'_>>,
) -> Option<(i32, i32)> {
    let canonical = normalize_structure_set_id(structure_set_id)?;
    let config = structure_set(canonical)?;
    if !dimension_allows(dimension, canonical) {
        return None;
    }
    let query_allowed = |chunk_x: i32, chunk_z: i32, fork_seed: i64| -> bool {
        let Some(filter) = biome_filter else {
            return true;
        };
        filter(&BiomeQuery {
            seed,
            dimension,
            structure_set_id: canonical,
            chunk_x,
            chunk_z,
            fork_seed,
            preferred_biomes: match &config.placement {
                Placement::ConcentricRings(p) => p.preferred_biomes.as_deref(),
                Placement::RandomSpread(_) | Placement::Unsupported(_) => None,
            },
        })
    };

    match &config.placement {
        Placement::RandomSpread(placement) => visit_search_rings(max_radius, |rx, rz| {
            let (cx, cz) = potential_structure_chunk(seed, placement, rx, rz);
            if !apply_additional_chunk_restrictions(seed, placement, cx, cz) {
                return None;
            }
            if is_excluded(seed, placement, cx, cz, &query_allowed) {
                return None;
            }
            if !query_allowed(cx, cz, 0) {
                return None;
            }
            Some(locate_pos(cx, cz, placement.locate_offset))
        }),
        Placement::ConcentricRings(placement) => {
            let limit = (max_radius.max(0) as f64) * 32.0;
            let mut best: Option<(f64, (i32, i32))> = None;
            for (cx, cz, fork_seed) in concentric_ring_positions(seed, placement) {
                if (cx as f64).hypot(cz as f64) > limit {
                    continue;
                }
                if !query_allowed(cx, cz, fork_seed) {
                    continue;
                }
                let dist = (cx as f64).powi(2) + (cz as f64).powi(2);
                if best.is_none_or(|(best_dist, _)| dist < best_dist) {
                    best = Some((dist, locate_pos(cx, cz, placement.locate_offset)));
                }
            }
            best.map(|(_, pos)| pos)
        }
        Placement::Unsupported(_) => None,
    }
}

/// `ExclusionZone#isPlacementForbidden`：检查 `chunk_count` 范围内是否存在被排除结构集的
/// 候选区块（只遍历目标附近可能落入的 region，避免 21x21 逐区块重复计算）。
fn is_excluded(
    seed: i64,
    placement: &RandomSpreadPlacement,
    chunk_x: i32,
    chunk_z: i32,
    query_allowed: &impl Fn(i32, i32, i64) -> bool,
) -> bool {
    let Some(zone) = &placement.exclusion_zone else {
        return false;
    };
    let Some(other_id) = normalize_structure_set_id(&zone.other_set) else {
        return false;
    };
    let Some(other) = structure_set(other_id) else {
        return false;
    };
    let Placement::RandomSpread(other_placement) = &other.placement else {
        return false;
    };
    let count = zone.chunk_count.max(0);
    let min_x = chunk_x - count;
    let max_x = chunk_x + count;
    let min_z = chunk_z - count;
    let max_z = chunk_z + count;
    let rx_min = floor_div(min_x, other_placement.spacing);
    let rx_max = floor_div(max_x, other_placement.spacing);
    let rz_min = floor_div(min_z, other_placement.spacing);
    let rz_max = floor_div(max_z, other_placement.spacing);
    for rx in rx_min..=rx_max {
        for rz in rz_min..=rz_max {
            let (ox, oz) = potential_structure_chunk(seed, other_placement, rx, rz);
            if ox < min_x || ox > max_x || oz < min_z || oz > max_z {
                continue;
            }
            if apply_additional_chunk_restrictions(seed, other_placement, ox, oz)
                && query_allowed(ox, oz, 0)
            {
                return true;
            }
        }
    }
    false
}

/// 内置 26.4.1 生物群系过滤：依据内嵌 `worldgen/structure/*.json` 的 `biomes` 标签与
/// `qexed_world` 的 26.4.1 气候/群系采样器判断候选区块列中是否存在允许的群系。
pub fn vanilla_biome_allows(query: &BiomeQuery<'_>) -> bool {
    let Some(data) = vanilla_data() else {
        return true;
    };
    let Some(generator) = vanilla_generator(query.seed, query.dimension) else {
        return true;
    };

    let mut allowed: HashSet<String> = HashSet::new();
    if let Some(tag) = query.preferred_biomes {
        let tag = normalize_tag_id(tag);
        if tag.starts_with("minecraft:") {
            allowed.extend(data.biome_tags.entries(&tag).iter().cloned());
        }
    } else {
        for tag in structure_biome_tags(query.structure_set_id) {
            allowed.extend(data.biome_tags.entries(tag).iter().cloned());
        }
    }
    if allowed.is_empty() {
        return true;
    }

    // 对齐 vanilla `Structure$GenerationContext#couldValidBiomeExistInTerrainColumn`：
    // 检查候选区块列在垂直方向上是否存在任一允许的群系（步长 8 quart = 32 格，
    // 覆盖原版 min_y..min_y+height 全范围，兼顾查询性能）。
    let block_x = query.chunk_x * CHUNK_SIZE + CHUNK_SIZE / 2;
    let block_z = query.chunk_z * CHUNK_SIZE + CHUNK_SIZE / 2;
    let min_q = generator.chunk_min_y.div_euclid(4);
    let max_q = (generator.chunk_min_y + generator.chunk_height).div_euclid(4);
    let mut ctx = SamplerContext::new();
    let mut quart_y = min_q;
    while quart_y <= max_q {
        let biome = generator.biome_source.get_noise_biome(
            block_x.div_euclid(4),
            quart_y,
            block_z.div_euclid(4),
            &generator.climate,
            &mut ctx,
        );
        if allowed.contains(&biome) {
            return true;
        }
        quart_y += 8;
    }
    false
}

static DATA: OnceLock<Option<&'static Arc<VanillaData>>> = OnceLock::new();
static PARSED: OnceLock<Option<&'static ParsedDensityFunctions>> = OnceLock::new();
static GENERATORS: Mutex<Option<HashMap<(i64, String), &'static WorldGenerator<'static>>>> =
    Mutex::new(None);

fn vanilla_data() -> Option<&'static VanillaData> {
    DATA.get_or_init(|| {
        VanillaData::bundled()
            .ok()
            .map(|arc| &*Box::leak(Box::new(arc)))
    })
    .as_ref()
    .copied()
    .map(|arc| &**arc)
}

fn vanilla_parsed() -> Option<&'static ParsedDensityFunctions> {
    *PARSED.get_or_init(|| {
        let data = vanilla_data()?;
        ParsedDensityFunctions::load(data)
            .ok()
            .map(|parsed| &*Box::leak(Box::new(parsed)))
    })
}

fn vanilla_generator(seed: i64, dimension: &str) -> Option<&'static WorldGenerator<'static>> {
    let data = vanilla_data()?;
    let parsed = vanilla_parsed()?;
    let mut guard = GENERATORS.lock().ok()?;
    let cache = guard.get_or_insert_with(HashMap::new);
    let key = (seed, normalize_dimension(dimension).to_string());
    if let Some(generator) = cache.get(&key) {
        return Some(generator);
    }
    let generator = WorldGenerator::new(data, parsed, seed, "minecraft:normal", &key.1).ok()?;
    let generator: &'static WorldGenerator<'static> = Box::leak(Box::new(generator));
    cache.insert(key, generator);
    Some(generator)
}

fn normalize_tag_id(tag: &str) -> String {
    if let Some(rest) = tag.strip_prefix('#') {
        if rest.contains(':') {
            rest.to_string()
        } else {
            format!("minecraft:{rest}")
        }
    } else if tag.contains(':') {
        tag.to_string()
    } else {
        format!("minecraft:{tag}")
    }
}

fn normalize_dimension(dimension: &str) -> &'static str {
    let id = dimension.strip_prefix("minecraft:").unwrap_or(dimension);
    match id {
        "the_nether" | "nether" => "minecraft:the_nether",
        "the_end" | "end" => "minecraft:the_end",
        _ => "minecraft:overworld",
    }
}

/// 将 `/locate structure ...` 的结构名或结构集名归一到 `minecraft:<structure_set>`。
/// 例如 `village`、`villages`、`minecraft:village_plains` → `minecraft:villages`。
pub fn normalize_structure_set_id(input: &str) -> Option<&'static str> {
    let trimmed = input.trim();
    let bare = trimmed.strip_prefix("minecraft:").unwrap_or(trimmed);
    let bare = bare.strip_prefix('#').unwrap_or(bare);
    let sets = structure_sets();
    // 1. 结构集 ID（含单复数常见误写）
    if let Some(set) = sets.iter().find(|s| s.id == format!("minecraft:{bare}")) {
        return Some(set.id);
    }
    // 2. 常用 /locate 名称别名
    let alias = match bare {
        "village" | "villages" => "minecraft:villages",
        "pillager_outpost" | "outpost" | "pillager_outposts" => "minecraft:pillager_outposts",
        "desert_pyramid" | "pyramid" | "desert_pyramids" => "minecraft:desert_pyramids",
        "igloo" | "igloos" => "minecraft:igloos",
        "jungle_temple" | "jungle_pyramid" | "jungle_temples" => "minecraft:jungle_temples",
        "stronghold" | "strongholds" => "minecraft:strongholds",
        "mineshaft" | "mineshaft_mesa" | "mineshafts" => "minecraft:mineshafts",
        "swamp_hut" | "witch_hut" | "swamp_huts" => "minecraft:swamp_huts",
        "mansion" | "woodland_mansion" | "woodland_mansions" => "minecraft:woodland_mansions",
        "monument" | "ocean_monument" | "ocean_monuments" => "minecraft:ocean_monuments",
        "ancient_city" | "ancient_cities" => "minecraft:ancient_cities",
        "buried_treasure" | "treasure" | "buried_treasures" => "minecraft:buried_treasures",
        "fortress" | "nether_fortress" | "bastion" | "bastion_remnant" => {
            "minecraft:nether_complexes"
        }
        "nether_complex" | "nether_complexes" => "minecraft:nether_complexes",
        "nether_fossil" | "nether_fossils" => "minecraft:nether_fossils",
        "end_city" | "end_cities" => "minecraft:end_cities",
        "ruined_portal" | "portal" | "ruined_portals" => "minecraft:ruined_portals",
        "shipwreck" | "shipwrecks" => "minecraft:shipwrecks",
        "ocean_ruin" | "ocean_ruins" => "minecraft:ocean_ruins",
        "trail_ruin" | "trail_ruins" => "minecraft:trail_ruins",
        "trial_chamber" | "trial_chambers" => "minecraft:trial_chambers",
        "abandoned_camp" => "minecraft:abandoned_camp",
        _ => "",
    };
    if !alias.is_empty() {
        return Some(alias);
    }
    // 3. 结构 ID（任一结构所属结构集）
    let structure_id = format!("minecraft:{bare}");
    for set in sets {
        if set.structures.contains(&structure_id) {
            return Some(set.id);
        }
    }
    // 4. 单复数补齐
    let plural = format!("minecraft:{bare}s");
    if let Some(set) = sets.iter().find(|s| s.id == plural) {
        return Some(set.id);
    }
    None
}

/// 获取指定结构集配置（例如 `minecraft:villages`）。
pub fn structure_set(id: &str) -> Option<&'static StructureSetConfig> {
    let canonical = normalize_structure_set_id(id)?;
    structure_sets().iter().find(|s| s.id == canonical)
}

/// 全部 26.4.1 内嵌 structure_set 配置。
pub fn structure_sets() -> &'static [StructureSetConfig] {
    static SETS: OnceLock<Vec<StructureSetConfig>> = OnceLock::new();
    SETS.get_or_init(|| {
        RAW_STRUCTURE_SETS
            .iter()
            .map(|(id, json)| parse_structure_set(id, json))
            .collect()
    })
}

fn parse_structure_set(id: &'static str, json: &str) -> StructureSetConfig {
    let root: Value = serde_json::from_str(json).expect("valid vanilla structure_set JSON");
    let placement = root
        .get("placement")
        .expect("structure_set missing placement");
    let ty = placement
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let locate_offset = parse_offset(placement.get("locate_offset"));
    let salt = placement
        .get("salt")
        .and_then(Value::as_i64)
        .unwrap_or(0) as i32;
    let placement = match ty {
        "minecraft:random_spread" => Placement::RandomSpread(RandomSpreadPlacement {
            spacing: placement.get("spacing").and_then(Value::as_i64).unwrap_or(1) as i32,
            separation: placement
                .get("separation")
                .and_then(Value::as_i64)
                .unwrap_or(0) as i32,
            salt,
            spread_type: match placement
                .get("spread_type")
                .and_then(Value::as_str)
                .unwrap_or("linear")
            {
                "triangular" => SpreadType::Triangular,
                _ => SpreadType::Linear,
            },
            frequency: placement
                .get("frequency")
                .and_then(Value::as_f64)
                .unwrap_or(1.0) as f32,
            frequency_reduction_method: match placement
                .get("frequency_reduction_method")
                .and_then(Value::as_str)
                .unwrap_or("default")
            {
                "legacy_type_1" => FrequencyReductionMethod::LegacyType1,
                "legacy_type_2" => FrequencyReductionMethod::LegacyType2,
                "legacy_type_3" => FrequencyReductionMethod::LegacyType3,
                _ => FrequencyReductionMethod::Default,
            },
            locate_offset,
            exclusion_zone: placement.get("exclusion_zone").map(|zone| ExclusionZone {
                other_set: zone
                    .get("other_set")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                chunk_count: zone
                    .get("chunk_count")
                    .and_then(Value::as_i64)
                    .unwrap_or(0) as i32,
            }),
        }),
        "minecraft:concentric_rings" => Placement::ConcentricRings(ConcentricRingsPlacement {
            distance: placement.get("distance").and_then(Value::as_i64).unwrap_or(32) as i32,
            spread: placement.get("spread").and_then(Value::as_i64).unwrap_or(3) as i32,
            count: placement.get("count").and_then(Value::as_i64).unwrap_or(0) as i32,
            salt,
            preferred_biomes: placement
                .get("preferred_biomes")
                .and_then(Value::as_str)
                .map(str::to_string),
            locate_offset,
        }),
        other => Placement::Unsupported(other.to_string()),
    };
    let structures = root
        .get("structures")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|entry| entry.get("structure").and_then(Value::as_str))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    StructureSetConfig {
        id,
        placement,
        structures,
    }
}

fn parse_offset(value: Option<&Value>) -> [i32; 3] {
    let Some(arr) = value.and_then(Value::as_array) else {
        return [0, 0, 0];
    };
    [
        arr.first().and_then(Value::as_i64).unwrap_or(0) as i32,
        arr.get(1).and_then(Value::as_i64).unwrap_or(0) as i32,
        arr.get(2).and_then(Value::as_i64).unwrap_or(0) as i32,
    ]
}

/// 查询指定结构集下各结构的 `worldgen/structure/*.json#biomes` 标签。
pub fn structure_biome_tags(structure_set_id: &str) -> &'static [&'static str] {
    static TAGS: OnceLock<HashMap<String, &'static [&'static str]>> = OnceLock::new();
    let map = TAGS.get_or_init(|| {
        let mut out: HashMap<String, Vec<&'static str>> = HashMap::new();
        for (name, json) in RAW_STRUCTURES {
            let Ok(root) = serde_json::from_str::<Value>(json) else {
                continue;
            };
            let Some(tag) = root.get("biomes").and_then(Value::as_str) else {
                continue;
            };
            let tag: &'static str = Box::leak(tag.to_string().into_boxed_str());
            let structure_id = format!("minecraft:{name}");
            for set in structure_sets() {
                if set.structures.contains(&structure_id) {
                    out.entry(set.id.to_string()).or_default().push(tag);
                }
            }
        }
        out.into_iter()
            .map(|(k, v)| (k, &*v.leak()))
            .collect()
    });
    let canonical = normalize_structure_set_id(structure_set_id).unwrap_or("");
    map.get(canonical).copied().unwrap_or(&[])
}

/// 内嵌 `data/minecraft/worldgen/structure_set/*.json`（26.4.1）。
const RAW_STRUCTURE_SETS: &[(&str, &str)] = &[
    ("minecraft:abandoned_camp", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure_set/abandoned_camp.json")),
    ("minecraft:ancient_cities", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure_set/ancient_cities.json")),
    ("minecraft:buried_treasures", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure_set/buried_treasures.json")),
    ("minecraft:desert_pyramids", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure_set/desert_pyramids.json")),
    ("minecraft:end_cities", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure_set/end_cities.json")),
    ("minecraft:igloos", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure_set/igloos.json")),
    ("minecraft:jungle_temples", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure_set/jungle_temples.json")),
    ("minecraft:mineshafts", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure_set/mineshafts.json")),
    ("minecraft:nether_complexes", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure_set/nether_complexes.json")),
    ("minecraft:nether_fossils", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure_set/nether_fossils.json")),
    ("minecraft:ocean_monuments", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure_set/ocean_monuments.json")),
    ("minecraft:ocean_ruins", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure_set/ocean_ruins.json")),
    ("minecraft:pillager_outposts", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure_set/pillager_outposts.json")),
    ("minecraft:ruined_portals", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure_set/ruined_portals.json")),
    ("minecraft:shipwrecks", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure_set/shipwrecks.json")),
    ("minecraft:strongholds", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure_set/strongholds.json")),
    ("minecraft:swamp_huts", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure_set/swamp_huts.json")),
    ("minecraft:trail_ruins", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure_set/trail_ruins.json")),
    ("minecraft:trial_chambers", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure_set/trial_chambers.json")),
    ("minecraft:villages", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure_set/villages.json")),
    ("minecraft:woodland_mansions", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure_set/woodland_mansions.json")),
];

/// 内嵌 `data/minecraft/worldgen/structure/*.json`（仅用于读取 `biomes` 标签）。
const RAW_STRUCTURES: &[(&str, &str)] = &[
    ("abandoned_camp_bamboo_jungle", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/abandoned_camp_bamboo_jungle.json")),
    ("abandoned_camp_birch_forest", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/abandoned_camp_birch_forest.json")),
    ("abandoned_camp_cherry_grove", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/abandoned_camp_cherry_grove.json")),
    ("abandoned_camp_dappled_forest", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/abandoned_camp_dappled_forest.json")),
    ("abandoned_camp_flower_forest", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/abandoned_camp_flower_forest.json")),
    ("abandoned_camp_forest", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/abandoned_camp_forest.json")),
    ("abandoned_camp_meadow", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/abandoned_camp_meadow.json")),
    ("abandoned_camp_old_growth_birch_forest", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/abandoned_camp_old_growth_birch_forest.json")),
    ("abandoned_camp_old_growth_pine_taiga", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/abandoned_camp_old_growth_pine_taiga.json")),
    ("abandoned_camp_old_growth_spruce_taiga", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/abandoned_camp_old_growth_spruce_taiga.json")),
    ("abandoned_camp_pale_garden", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/abandoned_camp_pale_garden.json")),
    ("abandoned_camp_savanna", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/abandoned_camp_savanna.json")),
    ("abandoned_camp_snowy_taiga", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/abandoned_camp_snowy_taiga.json")),
    ("abandoned_camp_sparse_jungle", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/abandoned_camp_sparse_jungle.json")),
    ("abandoned_camp_swamp", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/abandoned_camp_swamp.json")),
    ("abandoned_camp_taiga", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/abandoned_camp_taiga.json")),
    ("abandoned_camp_windswept_forest", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/abandoned_camp_windswept_forest.json")),
    ("abandoned_camp_wooded_badlands", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/abandoned_camp_wooded_badlands.json")),
    ("ancient_city", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/ancient_city.json")),
    ("bastion_remnant", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/bastion_remnant.json")),
    ("buried_treasure", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/buried_treasure.json")),
    ("desert_pyramid", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/desert_pyramid.json")),
    ("end_city", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/end_city.json")),
    ("fortress", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/fortress.json")),
    ("igloo", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/igloo.json")),
    ("jungle_pyramid", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/jungle_pyramid.json")),
    ("mansion", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/mansion.json")),
    ("mineshaft", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/mineshaft.json")),
    ("mineshaft_mesa", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/mineshaft_mesa.json")),
    ("monument", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/monument.json")),
    ("nether_fossil", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/nether_fossil.json")),
    ("ocean_ruin_cold", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/ocean_ruin_cold.json")),
    ("ocean_ruin_warm", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/ocean_ruin_warm.json")),
    ("pillager_outpost", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/pillager_outpost.json")),
    ("ruined_portal", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/ruined_portal.json")),
    ("ruined_portal_desert", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/ruined_portal_desert.json")),
    ("ruined_portal_jungle", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/ruined_portal_jungle.json")),
    ("ruined_portal_mountain", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/ruined_portal_mountain.json")),
    ("ruined_portal_nether", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/ruined_portal_nether.json")),
    ("ruined_portal_ocean", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/ruined_portal_ocean.json")),
    ("ruined_portal_swamp", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/ruined_portal_swamp.json")),
    ("shipwreck", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/shipwreck.json")),
    ("shipwreck_beached", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/shipwreck_beached.json")),
    ("stronghold", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/stronghold.json")),
    ("swamp_hut", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/swamp_hut.json")),
    ("trail_ruins", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/trail_ruins.json")),
    ("trial_chambers", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/trial_chambers.json")),
    ("village_desert", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/village_desert.json")),
    ("village_plains", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/village_plains.json")),
    ("village_savanna", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/village_savanna.json")),
    ("village_snowy", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/village_snowy.json")),
    ("village_taiga", include_str!("../../../world/qexed_world/assets/vanilla/data/minecraft/worldgen/structure/village_taiga.json")),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn placement_of(id: &str) -> &RandomSpreadPlacement {
        match &structure_set(id).expect("structure set").placement {
            Placement::RandomSpread(p) => p,
            _ => panic!("expected random_spread placement"),
        }
    }

    #[test]
    fn candidate_formula_matches_joined_26_4_1_jar() {
        // 由 joined-26.4.1.jar `RandomSpreadStructurePlacement#getPotentialStructureChunk`
        // 实测得到（Bootstrap.bootStrap 后直接调用原版类）。
        let villages = placement_of("minecraft:villages");
        assert_eq!(potential_structure_chunk(0, villages, 0, 0), (15, 2));
        assert_eq!(potential_structure_chunk(0, villages, 1, 0), (56, 15));
        assert_eq!(potential_structure_chunk(0, villages, 0, 1), (17, 59));
        assert_eq!(potential_structure_chunk(0, villages, -1, -1), (-9, -34));
        assert_eq!(potential_structure_chunk(0, villages, 3, -2), (125, -47));
        assert_eq!(potential_structure_chunk(12345, villages, 0, 0), (21, 5));
        assert_eq!(potential_structure_chunk(12345, villages, -1, -1), (-22, -32));
        assert_eq!(potential_structure_chunk(12345, villages, 3, -2), (113, -51));
        assert_eq!(potential_structure_chunk(-20250617, villages, 0, 0), (1, 6));

        let pyramids = placement_of("minecraft:desert_pyramids");
        assert_eq!(potential_structure_chunk(12345, pyramids, 0, 0), (17, 5));
        assert_eq!(potential_structure_chunk(12345, pyramids, -1, -1), (-14, -22));

        let end_cities = placement_of("minecraft:end_cities");
        assert_eq!(potential_structure_chunk(12345, end_cities, 0, 0), (3, 1));
        assert_eq!(potential_structure_chunk(12345, end_cities, -1, -1), (-13, -15));
        assert_eq!(potential_structure_chunk(12345, end_cities, 3, -2), (63, -39));
        assert_eq!(potential_structure_chunk(-20250617, end_cities, 0, 0), (6, 5));
    }

    #[test]
    fn legacy_random_source_matches_java_random() {
        let mut rng = LegacyRandomSource::new(0);
        assert_eq!(rng.next_long(), -4_962_768_465_676_381_896);
    }

    #[test]
    fn ring_positions_match_joined_26_4_1_jar() {
        let strongholds = match &structure_set("minecraft:strongholds").unwrap().placement {
            Placement::ConcentricRings(p) => p,
            _ => panic!("expected concentric_rings"),
        };
        let seed0: Vec<(i32, i32)> = concentric_ring_positions(0, strongholds)
            .into_iter()
            .take(8)
            .map(|(x, z, _)| (x, z))
            .collect();
        assert_eq!(
            seed0,
            vec![
                (-13, -106),
                (121, 52),
                (-92, 69),
                (-75, -342),
                (223, -203),
                (278, 89),
                (69, 316),
                (-213, 194),
            ]
        );
        let seed12345: Vec<(i32, i32)> = concentric_ring_positions(12345, strongholds)
            .into_iter()
            .take(8)
            .map(|(x, z, _)| (x, z))
            .collect();
        assert_eq!(
            seed12345,
            vec![
                (-105, 124),
                (-39, -107),
                (114, 21),
                (293, 0),
                (178, 308),
                (-172, 299),
                (-307, 0),
                (-177, -306),
            ]
        );
    }

    #[test]
    fn frequency_reduction_matches_joined_26_4_1_jar() {
        let villages = placement_of("minecraft:villages");
        let outposts = placement_of("minecraft:pillager_outposts");
        let mineshafts = placement_of("minecraft:mineshafts");
        let treasures = placement_of("minecraft:buried_treasures");
        let seed = 12345;
        assert!(apply_additional_chunk_restrictions(seed, villages, 21, 5));
        assert!(apply_additional_chunk_restrictions(seed, outposts, 5, 2));
        assert!(!apply_additional_chunk_restrictions(seed, outposts, 21, 5));
        // 原版在该种子 [-3,3] region 内无 mineshaft / buried_treasure 通过频率削减
        for rx in -3..=3 {
            for rz in -3..=3 {
                let (mx, mz) = potential_structure_chunk(seed, mineshafts, rx, rz);
                assert!(!apply_additional_chunk_restrictions(seed, mineshafts, mx, mz));
                let (tx, tz) = potential_structure_chunk(seed, treasures, rx, rz);
                assert!(!apply_additional_chunk_restrictions(seed, treasures, tx, tz));
            }
        }
    }

    #[test]
    fn embedded_data_pack_parses_all_structure_sets() {
        let sets = structure_sets();
        assert_eq!(sets.len(), 21);
        assert!(sets.iter().all(|s| !s.structures.is_empty()));
        assert!(sets.iter().all(|s| !matches!(s.placement, Placement::Unsupported(_))));
        let villages = structure_set("minecraft:villages").unwrap();
        assert_eq!(villages.structures.len(), 5);
        assert!(
            villages
                .biome_tags()
                .contains(&"#minecraft:has_structure/village_plains")
        );
        let strongholds = structure_set("minecraft:strongholds").unwrap();
        assert_eq!(
            strongholds.biome_tags(),
            &["#minecraft:has_structure/stronghold"]
        );
        assert!(matches!(
            strongholds.placement,
            Placement::ConcentricRings(ConcentricRingsPlacement {
                count: 128,
                distance: 32,
                spread: 3,
                ..
            })
        ));
    }

    #[test]
    fn locate_command_aliases_resolve() {
        for input in [
            "village",
            "minecraft:village",
            "minecraft:villages",
            "villages",
            "village_plains",
        ] {
            assert_eq!(normalize_structure_set_id(input), Some("minecraft:villages"));
        }
        assert_eq!(
            normalize_structure_set_id("pillager_outpost"),
            Some("minecraft:pillager_outposts")
        );
        assert_eq!(
            normalize_structure_set_id("desert_pyramid"),
            Some("minecraft:desert_pyramids")
        );
        assert_eq!(
            normalize_structure_set_id("igloo"),
            Some("minecraft:igloos")
        );
        assert_eq!(
            normalize_structure_set_id("stronghold"),
            Some("minecraft:strongholds")
        );
        assert_eq!(
            normalize_structure_set_id("mineshaft"),
            Some("minecraft:mineshafts")
        );
        assert_eq!(
            normalize_structure_set_id("valley"),
            None
        );
    }

    #[test]
    fn fixed_seed_is_deterministic_and_origin_independent() {
        let seeds = [0i64, 12345, -20250617];
        for id in [
            "village",
            "pillager_outpost",
            "desert_pyramid",
            "igloo",
            "stronghold",
            "mineshaft",
        ] {
            for seed in seeds {
                let a = locate_structure(seed, "minecraft:overworld", id, 0, 0, 30);
                let b = locate_structure(seed, "minecraft:overworld", id, 987_654, -123_456, 30);
                assert_eq!(a, b, "origin independence failed for {id} seed {seed}");
                assert!(
                    a.is_some(),
                    "expected structure {id} for seed {seed} within radius 30"
                );
                let c = locate_structure(seed, "minecraft:overworld", id, -50_000, 50_000, 30);
                assert_eq!(a, c);
            }
        }
    }

    #[test]
    fn random_seeds_are_repeatable() {
        // 确定性伪随机种子序列（不依赖外部熵），覆盖正负 64 位 seed。
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        for _ in 0..6 {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let seed = (state >> 17) as i64;
            let first = locate_structure(seed, "minecraft:overworld", "village", 0, 0, 12);
            let second = locate_structure(seed, "overworld", "minecraft:villages", 777, -888, 12);
            assert_eq!(first, second);
            if let Some((x, z)) = first {
                assert_eq!(x.rem_euclid(16), 0, "village locate_offset is zero");
                assert_eq!(z.rem_euclid(16), 0);
            }
        }
    }

    #[test]
    fn biome_filter_can_reject_candidates() {
        let id = "minecraft:villages";
        let without = locate_structure_with_biome_filter(12345, "minecraft:overworld", id, 0, 0, 20, None);
        assert!(without.is_some());
        let never: &BiomeFilter<'_> = &|_| false;
        let filtered =
            locate_structure_with_biome_filter(12345, "minecraft:overworld", id, 0, 0, 20, Some(never));
        assert_eq!(filtered, None);
        let always: &BiomeFilter<'_> = &|_| true;
        assert_eq!(
            locate_structure_with_biome_filter(12345, "minecraft:overworld", id, 0, 0, 20, Some(always)),
            without
        );
    }

    #[test]
    fn builtin_biome_filter_finds_village_in_allowed_biome() {
        let pos = locate_structure(12345, "minecraft:overworld", "village", 0, 0, 30);
        assert!(pos.is_some(), "expected a village for seed 12345");
        let (x, z) = pos.unwrap();
        // 内置生物群系过滤返回的位置必须通过 vanilla_biome_allows。
        assert!(vanilla_biome_allows(&BiomeQuery {
            seed: 12345,
            dimension: "minecraft:overworld",
            structure_set_id: "minecraft:villages",
            chunk_x: x / 16,
            chunk_z: z / 16,
            fork_seed: 0,
            preferred_biomes: None,
        }));
    }
}
