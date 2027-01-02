//! 26.4.1 全部矿物/矿脉配置 parity 回归。
//!
//! 依据 `joined-26.4.1.jar`：
//! - `net.minecraft.world.level.levelgen.feature.AbstractOreFeature`（Codec: targets/size/
//!   discard_chance_on_air_exposure，shouldSkipAirCheck，isAdjacentToAir/checkNeighbors）
//! - `net.minecraft.world.level.levelgen.feature.OreFeature`（place/doPlace 球形体积与列扫描）
//! - `net.minecraft.world.level.levelgen.feature.ScatteredOreFeature`（place/offsetTargetPos/
//!   getRandomPlacementInOneAxisRelativeToOrigin，MAX_DIST_FROM_ORIGIN=7）
//! - `net.minecraft.world.level.levelgen.feature.BlockReplacement`（target/state）

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use qexed_world::data::VanillaData;
use qexed_world::decoration::features::{BlockReplacement, Feature, FeatureRegistry, ParsedFeature};
use qexed_world::decoration::level_view::{HeightmapType, LevelView};
use qexed_world::decoration::predicates::{DIR_OFFSETS, RuleTest};
use qexed_world::math::{lerp_d, mth_ceil, mth_floor, mth_length3, mth_sin};
use qexed_world::noise::random::{RandomSource, WorldgenRandom};
use serde_json::Value;

struct MockLevel<'a> {
    data: &'a VanillaData,
    blocks: HashMap<(i32, i32, i32), u32>,
    default: u32,
    below: Option<(i32, u32)>,
    random: WorldgenRandom,
}

impl<'a> MockLevel<'a> {
    fn new(data: &'a VanillaData, default: u32) -> Self {
        Self {
            data,
            blocks: HashMap::new(),
            default,
            below: None,
            random: WorldgenRandom::new(RandomSource::xoroshiro(12345)),
        }
    }

    /// 模拟主世界 stone/deepslate 分层，且 y=-6..=-2 附近留出洞穴空气以触发
    /// `discard_chance_on_air_exposure`。
    fn layered(data: &'a VanillaData, air_pocket: bool) -> Self {
        let stone = data.blocks.state_from_string("minecraft:stone").unwrap();
        let deepslate = data
            .blocks
            .state_from_string("minecraft:deepslate")
            .unwrap();
        let mut level = Self::new(data, stone);
        level.below = Some((0, deepslate));
        if air_pocket {
            for x in -3..=3 {
                for y in -6..=-2 {
                    for z in -3..=3 {
                        level.blocks.insert((x, y, z), 0);
                    }
                }
            }
        }
        level
    }

    fn placed_vec(&self) -> Vec<(i32, i32, i32, u32)> {
        let mut out: Vec<_> = self
            .blocks
            .iter()
            .filter(|(_, s)| **s != 0)
            .map(|((x, y, z), s)| (*x, *y, *z, *s))
            .collect();
        out.sort();
        out
    }
}

impl LevelView for MockLevel<'_> {
    fn data(&self) -> &VanillaData {
        self.data
    }
    fn get_block(&self, x: i32, y: i32, z: i32) -> u32 {
        self.blocks.get(&(x, y, z)).copied().unwrap_or_else(|| {
            self.below
                .filter(|(split, _)| y < *split)
                .map(|(_, state)| state)
                .unwrap_or(self.default)
        })
    }
    fn set_block(&mut self, x: i32, y: i32, z: i32, state: u32) -> bool {
        self.blocks.insert((x, y, z), state);
        true
    }
    fn biome_at(&self, _x: i32, _y: i32, _z: i32) -> String {
        "minecraft:plains".to_string()
    }
    fn get_height(&self, _htype: HeightmapType, _x: i32, _z: i32) -> i32 {
        256
    }
    fn min_y(&self) -> i32 {
        -64
    }
    fn max_y(&self) -> i32 {
        319
    }
    fn sea_level(&self) -> i32 {
        63
    }
    fn level_random(&mut self) -> &mut WorldgenRandom {
        &mut self.random
    }
}

/// 独立转写自 `AbstractOreFeature.shouldSkipAirCheck` / `checkAirExposure` /
/// `checkNeighbors`（Direction.values() 顺序即 DIR_OFFSETS，谓词为 BlockState::isAir）。
fn java_should_skip_air_check(random: &mut WorldgenRandom, discard: f32) -> bool {
    if discard <= 0.0 {
        true
    } else if discard >= 1.0 {
        false
    } else {
        random.next_float() >= discard
    }
}

fn java_check_air_exposure(
    level: &dyn LevelView,
    random: &mut WorldgenRandom,
    discard: f32,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    if java_should_skip_air_check(random, discard) {
        return true;
    }
    let data = level.data();
    !DIR_OFFSETS
        .iter()
        .any(|off| data.blocks.is_air(level.get_block(x + off[0], y + off[1], z + off[2])))
}

/// 独立转写自 `OreFeature.place` + `OreFeature.doPlace`（joined-26.4.1.jar）。
/// 仅用于 parity 参照，不调用 `qexed_world::decoration::features::ore`。
fn java_ore_place(
    targets: &[BlockReplacement],
    size: i32,
    discard: f32,
    level: &mut MockLevel<'_>,
    random: &mut WorldgenRandom,
    origin_x: i32,
    origin_y: i32,
    origin_z: i32,
) -> Vec<(i32, i32, i32, u32)> {
    let dir = random.next_float() * std::f32::consts::PI;
    let spread_xy = size as f32 / 8.0;
    let max_radius = ((size as f32 / 16.0 * 2.0 + 1.0) / 2.0).ceil() as i32;
    let sin_dir = (dir as f64).sin();
    let cos_dir = (dir as f64).cos();
    let x0 = origin_x as f64 + sin_dir * spread_xy as f64;
    let x1 = origin_x as f64 - sin_dir * spread_xy as f64;
    let z0 = origin_z as f64 + cos_dir * spread_xy as f64;
    let z1 = origin_z as f64 - cos_dir * spread_xy as f64;
    let y0 = (origin_y + random.next_int_bound(3) - 2) as f64;
    let y1 = (origin_y + random.next_int_bound(3) - 2) as f64;
    let x_start = origin_x - mth_ceil(spread_xy as f64) - max_radius;
    let y_start = origin_y - 2 - max_radius;
    let z_start = origin_z - mth_ceil(spread_xy as f64) - max_radius;
    let size_xz = 2 * (mth_ceil(spread_xy as f64) + max_radius);
    if !level.any_height_matches(
        HeightmapType::OceanFloorWg,
        x_start,
        z_start,
        x_start + size_xz - 1,
        z_start + size_xz - 1,
        y_start,
        i32::MAX,
    ) {
        return Vec::new();
    }

    let mut data = vec![0.0f64; (size as usize) * 4];
    let mut max_r = 0.0f64;
    for i in 0..size {
        let step = i as f32 / size as f32;
        let xx = lerp_d(step as f64, x0, x1);
        let yy = lerp_d(step as f64, y0, y1);
        let zz = lerp_d(step as f64, z0, z1);
        let ss = random.next_double() * size as f64 / 16.0;
        // Java: `Mth.sin((double)(PI * step)) + 1.0f` 在 f32 中相加后提升为 double。
        let sin_val = mth_sin((std::f32::consts::PI * step) as f64);
        let r = (((sin_val + 1.0f32) as f64) * ss + 1.0) / 2.0;
        let idx = (i as usize) * 4;
        data[idx] = xx;
        data[idx + 1] = yy;
        data[idx + 2] = zz;
        data[idx + 3] = r;
        max_r = max_r.max(r);
    }

    let step_dist = mth_length3(x1 - x0, y1 - y0, z1 - z0) / size as f64;
    for i in 0..(size as usize - 1) {
        let idx = i * 4;
        if data[idx + 3] <= 0.0 {
            continue;
        }
        let radius = data[idx + 3];
        for j in (i + 1)..(size as usize) {
            let jdx = j * 4;
            let other_radius = data[jdx + 3];
            if other_radius <= 0.0 {
                continue;
            }
            let dist = (j - i) as f64 * step_dist;
            let dr = radius - other_radius;
            if dr * dr > dist * dist {
                if dr <= 0.0 {
                    data[idx + 3] = -1.0;
                    break;
                }
                data[jdx + 3] = -1.0;
            }
            if dist > max_r {
                break;
            }
        }
    }

    let grid_max_x = x_start + size_xz - 1;
    let grid_max_z = z_start + size_xz - 1;
    let n = (size_xz as usize) * (size_xz as usize);
    let mut min_y = vec![i32::MAX; n];
    let mut max_y = vec![i32::MIN; n];
    let mut touched_min_x = size_xz;
    let mut touched_max_x = -1;
    let mut touched_min_z = size_xz;
    let mut touched_max_z = -1;
    for i in 0..(size as usize) {
        let idx = i * 4;
        let r = data[idx + 3];
        if r < 0.0 {
            continue;
        }
        let r_sq = r * r;
        let xx = data[idx];
        let yy = data[idx + 1];
        let zz = data[idx + 2];
        let x_min = mth_floor(xx - r).max(x_start);
        let z_min = mth_floor(zz - r).max(z_start);
        let x_max = mth_floor(xx + r).clamp(x_min, grid_max_x);
        let z_max = mth_floor(zz + r).clamp(z_min, grid_max_z);
        touched_min_x = touched_min_x.min(x_min - x_start);
        touched_max_x = touched_max_x.max(x_max - x_start);
        touched_min_z = touched_min_z.min(z_min - z_start);
        touched_max_z = touched_max_z.max(z_max - z_start);
        for x in x_min..=x_max {
            let dx = x as f64 + 0.5 - xx;
            let rem_x = r_sq - dx * dx;
            if rem_x <= 0.0 {
                continue;
            }
            let row = (x - x_start) * size_xz - z_start;
            for z in z_min..=z_max {
                let dz = z as f64 + 0.5 - zz;
                let rem = rem_x - dz * dz;
                if rem <= 0.0 {
                    continue;
                }
                let half_span = rem.sqrt();
                let y_low = (mth_floor(yy - 0.5 - half_span) + 1).max(level.min_y());
                let y_high = (mth_ceil(yy - 0.5 + half_span) - 1).min(level.max_y());
                if y_low <= y_high {
                    let index = (row + z) as usize;
                    min_y[index] = min_y[index].min(y_low);
                    max_y[index] = max_y[index].max(y_high);
                }
            }
        }
    }

    for gx in touched_min_x..=touched_max_x {
        let xx = x_start + gx;
        let row = gx * size_xz;
        for gz in touched_min_z..=touched_max_z {
            let index = (row + gz) as usize;
            let y_min = min_y[index];
            if y_min == i32::MAX {
                continue;
            }
            let y_max = max_y[index];
            let zz = z_start + gz;
            let can_write_all = level.ensure_can_write(xx, y_min, zz)
                && (y_max == y_min || level.ensure_can_write(xx, y_max, zz));
            for y in y_min..=y_max {
                if !(can_write_all || level.ensure_can_write(xx, y, zz)) {
                    continue;
                }
                let state = level.get_block(xx, y, zz);
                for target in targets {
                    if target.target.test(level.data(), state, xx, y, zz, random) {
                        if java_check_air_exposure(level, random, discard, xx, y, zz) {
                            level.set_block(xx, y, zz, target.state);
                        }
                        break;
                    }
                }
            }
        }
    }
    level.placed_vec()
}

/// 独立转写自 `ScatteredOreFeature.place` + `offsetTargetPos` +
/// `getRandomPlacementInOneAxisRelativeToOrigin`（`Math.round(float)` = floor(a + 0.5f)）。
fn java_scattered_ore_place(
    targets: &[BlockReplacement],
    size: i32,
    discard: f32,
    level: &mut MockLevel<'_>,
    random: &mut WorldgenRandom,
    origin_x: i32,
    origin_y: i32,
    origin_z: i32,
) -> Vec<(i32, i32, i32, u32)> {
    let tries = random.next_int_bound(size + 1);
    for i in 0..tries {
        let max_dist = i.min(7) as f32;
        let round_java = |r: &mut WorldgenRandom| {
            let v = (r.next_float() - r.next_float()) * max_dist;
            (v + 0.5).floor() as i32
        };
        let x = origin_x + round_java(random);
        let y = origin_y + round_java(random);
        let z = origin_z + round_java(random);
        let state = level.get_block(x, y, z);
        for target in targets {
            if target.target.test(level.data(), state, x, y, z, random) {
                if java_check_air_exposure(level, random, discard, x, y, z) {
                    level.set_block(x, y, z, target.state);
                }
                break;
            }
        }
    }
    level.placed_vec()
}

fn vector_digest(vec: &[(i32, i32, i32, u32)]) -> (usize, u64) {
    let mut hash = 0xcbf29ce484222325u64;
    for (x, y, z, s) in vec {
        for v in [*x as u64, *y as u64, *z as u64, *s as u64] {
            hash ^= v;
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    (vec.len(), hash)
}

fn ore_targets(parsed: &ParsedFeature) -> (&[BlockReplacement], i32, f32) {
    match parsed {
        ParsedFeature::Ore {
            targets,
            size,
            discard_chance,
        }
        | ParsedFeature::ScatteredOre {
            targets,
            size,
            discard_chance,
        } => (targets, *size, *discard_chance),
        other => panic!("expected ore/scattered_ore, got {other:?}"),
    }
}

fn collect_inline_ore_configs(v: &Value, out: &mut Vec<(String, Value)>) {
    if let Some(obj) = v.as_object() {
        if let Some(ty) = obj.get("type").and_then(Value::as_str)
            && matches!(ty, "minecraft:ore" | "minecraft:scattered_ore")
        {
            out.push((ty.to_string(), v.clone()));
        }
        for val in obj.values() {
            collect_inline_ore_configs(val, out);
        }
    } else if let Some(arr) = v.as_array() {
        for val in arr {
            collect_inline_ore_configs(val, out);
        }
    }
}

#[test]
fn all_vanilla_ore_configurations_parse_and_place_without_panic() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let reg = FeatureRegistry::load(&data).expect("feature registry");

    let mut ore_ids: Vec<&str> = data
        .ids("feature")
        .into_iter()
        .filter(|id| {
            matches!(
                data.raw("feature", id)
                    .and_then(|v| v.get("type"))
                    .and_then(Value::as_str),
                Some("minecraft:ore" | "minecraft:scattered_ore")
            )
        })
        .collect();
    ore_ids.sort();
    assert_eq!(
        ore_ids.len(),
        35,
        "26.4.1 顶层应有 33 个 ore + 2 个 scattered_ore 配置"
    );

    // 同时收集 sequence / selector 中内联的 ore 配置（如 ice_cave_ore_*），
    // 总计 35 个顶层 + 26 个内联 = 61 个矿脉配置。
    let feature_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("assets")
        .join("vanilla")
        .join("data")
        .join("minecraft")
        .join("worldgen")
        .join("feature");
    let mut inline_configs = Vec::new();
    fn walk_dir(dir: &Path, out: &mut Vec<(String, Value)>) {
        for entry in fs::read_dir(dir).expect("read feature dir") {
            let path = entry.expect("dir entry").path();
            if path.is_dir() {
                walk_dir(&path, out);
            } else if path.extension().and_then(|e| e.to_str()) == Some("json") {
                let text = fs::read_to_string(&path).expect("read feature json");
                let v: Value = serde_json::from_str(&text).expect("parse feature json");
                collect_inline_ore_configs(&v, out);
            }
        }
    }
    walk_dir(&feature_dir, &mut inline_configs);
    assert_eq!(
        inline_configs.len(),
        61,
        "26.4.1 全部顶层与内联矿脉配置数量"
    );

    let stone = data.blocks.state_from_string("minecraft:stone").unwrap();
    for (ty, raw) in inline_configs {
        let scattered = ty == "minecraft:scattered_ore";
        let label = format!(
            "{} size={} discard={}",
            ty,
            raw["size"],
            raw["discard_chance_on_air_exposure"]
        );
        let f = Feature::from_json(&data, &raw).expect("parse inline ore config");
        let (targets, size, discard) = ore_targets(f.parsed());
        assert_eq!(size, raw["size"].as_i64().unwrap() as i32, "{label} size");
        assert!(
            (discard as f64 - raw["discard_chance_on_air_exposure"].as_f64().unwrap()).abs()
                < 1e-6,
            "{label} discard_chance_on_air_exposure"
        );
        assert_eq!(
            targets.len(),
            raw["targets"].as_array().unwrap().len(),
            "{label} targets"
        );
        if scattered {
            assert!(matches!(f.parsed(), ParsedFeature::ScatteredOre { .. }), "{label}");
        } else {
            assert!(matches!(f.parsed(), ParsedFeature::Ore { .. }), "{label}");
        }
        for (seed, origin) in [(1, (0, -20, 0)), (42, (7, 32, -9)), (999, (-15, 64, 11))] {
            let mut level = MockLevel::new(&data, stone);
            let mut random = WorldgenRandom::new(RandomSource::xoroshiro(seed));
            let _ = f.place(&mut level, &reg, &mut random, origin.0, origin.1, origin.2);
        }
        let mut cavern = MockLevel::layered(&data, true);
        let mut random = WorldgenRandom::new(RandomSource::xoroshiro(77));
        let _ = f.place(&mut cavern, &reg, &mut random, 0, -4, 0);
    }

    // 目标规则类型覆盖：tag_match / block_match / all_of(tag_match + height_match) / any_of。
    let coal = reg.configured.get("minecraft:ore_coal").unwrap();
    let (targets, _, _) = ore_targets(coal.parsed());
    assert_eq!(targets.len(), 4);
    assert!(matches!(targets[2].target, RuleTest::AllOf(_)));
    let ice_cave = reg.configured.get("minecraft:ice_cave_ore_andesite").unwrap();
    let (targets, _, _) = ore_targets(ice_cave.parsed());
    assert!(matches!(targets[0].target, RuleTest::AnyOf(_)));
}

#[test]
fn ore_placement_vectors_match_java_26_4_1_bytecode_reference() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let reg = FeatureRegistry::load(&data).expect("feature registry");

    // 典型矿脉：煤矿（size=17, discard=0）、钻石大矿脉（size=12, discard=0.7）、
    // 深埋钻石（size=8, discard=1.0）、埋藏煤矿（size=17, discard=0.5, 洞穴空气）、
    // 深板岩层/凝灰岩大矿脉（size=64, discard=0）。
    let cases = [
        ("minecraft:ore_coal", 12345, (0, -20, 0), false, 20, 8168217967797931357),
        (
            "minecraft:ore_diamond_large",
            4242,
            (3, -48, -5),
            false,
            16,
            12580456657471870957,
        ),
        (
            "minecraft:ore_diamond_buried",
            777,
            (0, -4, 0),
            false,
            4,
            4717763977269607123,
        ),
        (
            "minecraft:ore_coal_buried",
            888,
            (0, -4, 0),
            true,
            3,
            14949657346709283097,
        ),
        ("minecraft:ore_tuff", 2026, (-4, -32, 6), false, 656, 9781077237822014872),
    ];
    for (id, seed, origin, air_pocket, expected_count, expected_hash) in cases {
        let (targets, size, discard) = ore_targets(reg.configured.get(id).unwrap().parsed());
        let mut actual = MockLevel::layered(&data, air_pocket);
        let mut actual_rng = WorldgenRandom::new(RandomSource::xoroshiro(seed));
        let placed = reg
            .configured
            .get(id)
            .unwrap()
            .place(&mut actual, &reg, &mut actual_rng, origin.0, origin.1, origin.2);
        let actual_vec = actual.placed_vec();

        let mut expected = MockLevel::layered(&data, air_pocket);
        let mut expected_rng = WorldgenRandom::new(RandomSource::xoroshiro(seed));
        let expected_vec = java_ore_place(
            targets,
            size,
            discard,
            &mut expected,
            &mut expected_rng,
            origin.0,
            origin.1,
            origin.2,
        );
        assert_eq!(
            actual_vec, expected_vec,
            "{id} seed={seed} origin={origin:?} 放置向量与 26.4.1 OreFeature 字节码不一致"
        );
        assert_eq!(placed, !actual_vec.is_empty(), "{id} 返回值");
        let digest = vector_digest(&actual_vec);
        assert_eq!(digest.0, expected_count, "{id} 放置块数向量");
        assert_eq!(digest.1, expected_hash, "{id} 放置坐标向量校验和");
    }
}

#[test]
fn scattered_ore_placement_vectors_match_java_round_half_up() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let reg = FeatureRegistry::load(&data).expect("feature registry");
    let debris = data
        .blocks
        .state_from_string("minecraft:ancient_debris")
        .unwrap();
    let basalt = data.blocks.state_from_string("minecraft:basalt").unwrap();

    for (id, seed, origin) in [
        ("minecraft:ore_ancient_debris_large", 5150, (0, 16, 0)),
        ("minecraft:ore_ancient_debris_small", 991, (-6, 24, 9)),
    ] {
        let (targets, size, discard) = ore_targets(reg.configured.get(id).unwrap().parsed());
        let mut actual = MockLevel::new(&data, basalt);
        let mut actual_rng = WorldgenRandom::new(RandomSource::xoroshiro(seed));
        assert!(reg
            .configured
            .get(id)
            .unwrap()
            .place(&mut actual, &reg, &mut actual_rng, origin.0, origin.1, origin.2));

        let mut expected = MockLevel::new(&data, basalt);
        let mut expected_rng = WorldgenRandom::new(RandomSource::xoroshiro(seed));
        let expected_vec = java_scattered_ore_place(
            targets,
            size,
            discard,
            &mut expected,
            &mut expected_rng,
            origin.0,
            origin.1,
            origin.2,
        );
        assert_eq!(
            actual.placed_vec(),
            expected_vec,
            "{id} seed={seed} 与 26.4.1 ScatteredOreFeature 字节码不一致"
        );
        assert!(
            expected_vec
                .iter()
                .any(|(_, _, _, s)| *s == debris),
            "{id} 应至少放置一块 ancient_debris"
        );
    }

    // Java Math.round(float) 对负半整数向 +inf 取整（Rust f32::round 则远离 0）。
    assert_eq!((-0.5f32 + 0.5).floor() as i32, 0);
    assert_eq!((-1.5f32 + 0.5).floor() as i32, -1);
}

#[test]
fn discard_chance_on_air_exposure_consumes_random_only_when_in_range() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let stone = data.blocks.state_from_string("minecraft:stone").unwrap();
    let coal = data.blocks.state_from_string("minecraft:coal_ore").unwrap();
    let mut r0 = WorldgenRandom::new(RandomSource::xoroshiro(314));
    assert!(java_should_skip_air_check(&mut r0, 0.0));
    let mut r1 = WorldgenRandom::new(RandomSource::xoroshiro(314));
    assert!(!java_should_skip_air_check(&mut r1, 1.0));
    assert_eq!(r0.next_float(), r1.next_float(), "discard=0/1 不消耗随机数");

    let mut level = MockLevel::new(&data, stone);
    level.blocks.insert((0, 0, 0), coal);
    level.blocks.insert((1, 0, 0), 0);
    // 仅 (1,0,0) 为空气，其余为石头。
    assert!(java_check_air_exposure(
        &level,
        &mut WorldgenRandom::new(RandomSource::xoroshiro(1)),
        0.0,
        0,
        0,
        0
    ));
    assert!(!java_check_air_exposure(
        &level,
        &mut WorldgenRandom::new(RandomSource::xoroshiro(1)),
        1.0,
        0,
        0,
        0
    ));
}
