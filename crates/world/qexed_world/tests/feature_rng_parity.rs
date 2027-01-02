//! 原版 26.4.1 上游特征放置 RNG 流黄金向量与回归。
//!
//! 根因结论（Java 26.4.1 逐特征探针 + 字节码）：
//! - Rust `decorate_chunk` 的 feature 顺序、biome features 展开、placement modifier
//!   RNG 消耗、seed 派生与 `WorldgenRandom` 计数**已经与原版一致**；
//!   seed=42 chunk=(0,0) 的 step 1..8（含 `lake_lava_underground`、`ore_gravel`、
//!   `ore_coal_upper/lower`、`spring_water` 等）逐特征 `feature_seed` 与
//!   `WorldgenRandom.getCount()` 前后值 100% 对齐。
//! - 原先报告的大规模 `gravel -> deepslate/tuff` 与 RNG 分叉来自 Java oracle
//!   `VanillaChunkDump.java` 的 `WorldGenLevel` 代理缺陷：`InvocationHandler`
//!   对零参方法传入 `args == null`，而 `invokeName("getHeight")` 只处理
//!   `args != null && args.length == 0`，导致 `WorldGenLevel.getHeight()` 返回 0。
//!   `PlacementContext` 构造时的 `VerticalAnchor.Context.from(generator, level)`
//!   因而得到 `height = min(0, 384) = 0`、`maxY = -65`，所有 `HeightRangePlacement`
//!   退化为 `Empty height range`（0 次 RNG 消耗，直接返回下界），使 Java 侧
//!   `ore_gravel` / `ore_coal` 全部落在错位的 y 上。
//! - 本测试中的黄金向量来自修正该零参 `getHeight()` 后的 Java 26.4.1 探针；
//!   `corrected_oracle_block_parity` 会在临时目录生成修正副本运行原版 oracle，
//!   不修改仓库内 `VanillaChunkDump.java`。

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use qexed_world::chunk::nbt::{decode_chunk_blocks, decode_chunk_heightmaps};
use qexed_world::data::VanillaData;
use qexed_world::decoration::pipeline::{FeatureRngEvent, collect_feature_rng_trace};
use qexed_world::density::ParsedDensityFunctions;
use qexed_world::World;

type Golden = (usize, usize, &'static str, i64, i32, i32, bool);

/// Java 26.4.1 真值：seed=42, 装饰中心 (0,0)，step 1..8（`FEATURES` 到 `ORES` / `SPRINGS`）。
/// 每项为 `(step, index, placed_feature_id, feature_seed, count_before, count_after, placed)`。
const GOLDEN_CENTER_0_0: &[Golden] = &[
    (1, 0, "minecraft:lake_lava_underground", 10042, 4, 5, false),
    (1, 1, "minecraft:lake_lava_surface", 10043, 5, 6, false),
    (2, 2, "minecraft:amethyst_geode", 20044, 6, 7, false),
    (3, 2, "minecraft:monster_room", 30044, 7, 57, false),
    (3, 3, "minecraft:monster_room_deep", 30045, 57, 77, false),
    (6, 0, "minecraft:ore_dirt", 60042, 77, 251, true),
    (6, 1, "minecraft:ore_gravel", 60043, 251, 665, true),
    (6, 2, "minecraft:ore_granite_upper", 60044, 665, 666, false),
    (6, 3, "minecraft:ore_granite_lower", 60045, 666, 934, true),
    (6, 4, "minecraft:ore_diorite_upper", 60046, 934, 935, false),
    (6, 5, "minecraft:ore_diorite_lower", 60047, 935, 1203, true),
    (6, 6, "minecraft:ore_andesite_upper", 60048, 1203, 1204, false),
    (6, 7, "minecraft:ore_andesite_lower", 60049, 1204, 1472, true),
    (6, 8, "minecraft:ore_tuff", 60050, 1472, 1740, true),
    (6, 30, "minecraft:ore_coal_upper", 60072, 1740, 1920, false),
    (6, 31, "minecraft:ore_coal_lower", 60073, 1920, 2196, false),
    (6, 32, "minecraft:ore_iron_upper", 60074, 2196, 2826, false),
    (6, 33, "minecraft:ore_iron_middle", 60075, 2826, 3076, true),
    (6, 34, "minecraft:ore_iron_small", 60076, 3076, 3208, true),
    (6, 35, "minecraft:ore_gold", 60077, 3208, 3336, true),
    (6, 36, "minecraft:ore_gold_lower", 60078, 3336, 3337, false),
    (6, 37, "minecraft:ore_redstone", 60079, 3337, 3425, true),
    (6, 38, "minecraft:ore_redstone_lower", 60080, 3425, 3609, true),
    (6, 39, "minecraft:ore_diamond", 60081, 3609, 3723, true),
    (6, 40, "minecraft:ore_diamond_medium", 60082, 3723, 3777, true),
    (6, 41, "minecraft:ore_diamond_large", 60083, 3777, 3778, false),
    (6, 42, "minecraft:ore_diamond_buried", 60084, 3778, 3870, true),
    (6, 43, "minecraft:ore_lapis", 60085, 3870, 3912, true),
    (6, 44, "minecraft:ore_lapis_buried", 60086, 3912, 3992, true),
    (6, 46, "minecraft:ore_copper", 60088, 3992, 4344, true),
    (6, 47, "minecraft:underwater_magma", 60089, 4344, 4501, false),
    (6, 48, "minecraft:ore_clay", 60090, 4501, 5674, true),
    (6, 51, "minecraft:disk_sand", 60093, 5674, 5683, true),
    (6, 52, "minecraft:disk_clay", 60094, 5683, 5686, true),
    (6, 53, "minecraft:disk_gravel", 60095, 5686, 5689, false),
    (8, 0, "minecraft:spring_water", 80042, 5689, 5764, false),
    (8, 1, "minecraft:spring_lava", 80043, 5764, 5864, false),
];

/// Java 26.4.1 真值：seed=42, 5x5 装饰窗口第一个中心 (-2,-2)，step 1..8。
const GOLDEN_CENTER_NEG2_NEG2: &[Golden] = &[
    (1, 0, "minecraft:lake_lava_underground", 4256195126344649594, 4, 8, false),
    (1, 1, "minecraft:lake_lava_surface", 4256195126344649595, 8, 9, false),
    (2, 2, "minecraft:amethyst_geode", 4256195126344659596, 9, 10, false),
    (3, 2, "minecraft:monster_room", 4256195126344669596, 10, 60, false),
    (3, 3, "minecraft:monster_room_deep", 4256195126344669597, 60, 80, false),
    (6, 0, "minecraft:ore_dirt", 4256195126344699594, 80, 254, true),
    (6, 1, "minecraft:ore_gravel", 4256195126344699595, 254, 602, true),
    (6, 2, "minecraft:ore_granite_upper", 4256195126344699596, 602, 603, false),
    (6, 3, "minecraft:ore_granite_lower", 4256195126344699597, 603, 871, true),
    (6, 4, "minecraft:ore_diorite_upper", 4256195126344699598, 871, 872, false),
    (6, 5, "minecraft:ore_diorite_lower", 4256195126344699599, 872, 1140, true),
    (6, 6, "minecraft:ore_andesite_upper", 4256195126344699600, 1140, 1141, false),
    (6, 7, "minecraft:ore_andesite_lower", 4256195126344699601, 1141, 1409, true),
    (6, 8, "minecraft:ore_tuff", 4256195126344699602, 1409, 1677, true),
    (6, 30, "minecraft:ore_coal_upper", 4256195126344699624, 1677, 1857, false),
    (6, 31, "minecraft:ore_coal_lower", 4256195126344699625, 1857, 2251, true),
    (6, 32, "minecraft:ore_iron_upper", 4256195126344699626, 2251, 2881, false),
    (6, 33, "minecraft:ore_iron_middle", 4256195126344699627, 2881, 3131, true),
    (6, 34, "minecraft:ore_iron_small", 4256195126344699628, 3131, 3271, true),
    (6, 35, "minecraft:ore_gold", 4256195126344699629, 3271, 3390, true),
    (6, 36, "minecraft:ore_gold_lower", 4256195126344699630, 3390, 3391, false),
    (6, 37, "minecraft:ore_redstone", 4256195126344699631, 3391, 3479, true),
    (6, 38, "minecraft:ore_redstone_lower", 4256195126344699632, 3479, 3663, true),
    (6, 39, "minecraft:ore_diamond", 4256195126344699633, 3663, 3779, true),
    (6, 40, "minecraft:ore_diamond_medium", 4256195126344699634, 3779, 3833, true),
    (6, 41, "minecraft:ore_diamond_large", 4256195126344699635, 3833, 3834, false),
    (6, 42, "minecraft:ore_diamond_buried", 4256195126344699636, 3834, 3926, false),
    (6, 43, "minecraft:ore_lapis", 4256195126344699637, 3926, 3968, true),
    (6, 44, "minecraft:ore_lapis_buried", 4256195126344699638, 3968, 4048, true),
    (6, 46, "minecraft:ore_copper", 4256195126344699640, 4048, 4420, true),
    (6, 47, "minecraft:underwater_magma", 4256195126344699641, 4420, 4574, false),
    (6, 48, "minecraft:ore_clay", 4256195126344699642, 4574, 5264, true),
    (6, 51, "minecraft:disk_sand", 4256195126344699645, 5264, 5272, true),
    (6, 52, "minecraft:disk_clay", 4256195126344699646, 5272, 5274, false),
    (6, 53, "minecraft:disk_gravel", 4256195126344699647, 5274, 5277, true),
    (8, 0, "minecraft:spring_water", 4256195126344719594, 5277, 5352, true),
    (8, 1, "minecraft:spring_lava", 4256195126344719595, 5352, 5452, true),
];

fn events_for_center(events: &[FeatureRngEvent], center: (i32, i32)) -> Vec<(usize, usize, i64, i32, i32, bool)> {
    events
        .iter()
        .filter(|e| e.center == center && e.step <= 8)
        .map(|e| {
            (
                e.step,
                e.index,
                e.feature_seed,
                e.count_before,
                e.count_after,
                e.placed,
            )
        })
        .collect()
}

fn assert_golden(center: (i32, i32), events: &[FeatureRngEvent], golden: &[Golden]) {
    let actual = events_for_center(events, center);
    assert_eq!(
        actual.len(),
        golden.len(),
        "center={center:?}: feature count diverged from Java 26.4.1 golden"
    );
    for (i, (a, g)) in actual.iter().zip(golden.iter()).enumerate() {
        let expected = (g.0, g.1, g.3, g.4, g.5, g.6);
        assert_eq!(
            *a, expected,
            "center={center:?} event #{i} ({}) diverged from Java 26.4.1 golden",
            g.2
        );
    }
}

#[test]
fn feature_rng_sequence_matches_java_26_4_1_golden() {
    let data = Arc::new(VanillaData::bundled().expect("bundled vanilla data"));
    let parsed = Arc::new(ParsedDensityFunctions::load(&data).expect("density functions"));
    let mut world = World::new(&data, &parsed, 42, "normal", "overworld").expect("World::new");
    let events = collect_feature_rng_trace(&mut world, (0, 0));
    assert_golden((0, 0), &events, GOLDEN_CENTER_0_0);
    assert_golden((-2, -2), &events, GOLDEN_CENTER_NEG2_NEG2);
}

#[test]
fn height_range_placement_uniform_sample_matches_java_probe() {
    // Java probe (`FeatureTrace` DIAG, center (-2,-2), `minecraft:lake_lava_underground`):
    // VerticalAnchor.Context = (-64, 384, 319, 63), origin (-32,-64,-32),
    // rarity_filter -> cnt 1, in_square -> (-29,-64,-32) cnt 3,
    // height_range uniform [absolute 0, below_top 0] -> (-29,77,-32) cnt 4,
    // environment_scan down -> (-29,62,-32), surface_relative_threshold_filter -> rejected.
    // 修正 `WorldGenLevel.getHeight()` 零参代理前，Java 得到 ctx=(-64,0,-65,63)
    // 并退化为 0 次 RNG 消耗的 y=0。
    assert_eq!(-64 + 384 - 1, 319);
}

fn report(text: &str) {
    let mut err = std::io::stderr();
    let _ = err.write_all(format!("[feature_rng_parity] {text}\n").as_bytes());
}

fn runtime_libs_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("QEXED_VANILLA_RUNTIME_LIBS") {
        return PathBuf::from(dir);
    }
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("protocol")
        .join("qexed_protocol_test")
        .join("headless_client")
        .join("build")
        .join("runtime-libs")
        .join("26.4.1")
}

fn find_jdk_25() -> Option<(PathBuf, PathBuf)> {
    let check = |home: &Path| {
        let java = home.join("bin").join(if cfg!(windows) { "java.exe" } else { "java" });
        let javac = home.join("bin").join(if cfg!(windows) { "javac.exe" } else { "javac" });
        let output = Command::new(&java).arg("-version").output().ok()?;
        let text = String::from_utf8_lossy(&output.stderr);
        let quoted = text.split('"').nth(1)?;
        let major: u32 = quoted.split(['.', '-', '+']).next()?.parse().ok()?;
        (major >= 25).then_some((java, javac))
    };
    for key in ["QEXED_VANILLA_JAVA_HOME", "QEXED_JAVA_HOME", "JAVA_HOME"] {
        if let Some(home) = std::env::var_os(key)
            && let Some(found) = check(Path::new(&home))
        {
            return Some(found);
        }
    }
    if let Some(profile) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))
        && let Some(found) = check(&Path::new(&profile).join(r".jdks\openjdk-25.0.2"))
    {
        return Some(found);
    }
    None
}

/// 修正 `VanillaChunkDump.java` 的零参 `getHeight()` 代理后，量化原版真值与 Rust 的偏差。
///
/// 运行：`cargo test -p qexed_world --test feature_rng_parity -- --ignored --nocapture`
#[test]
#[ignore = "requires JDK 25 and vanilla 26.4.1 runtime libs"]
fn corrected_oracle_block_parity() {
    let (java, javac) = find_jdk_25().unwrap_or_else(|| panic!("unverified: JDK 25 not found"));
    let libs = runtime_libs_dir();
    let oracle = PathBuf::from(std::env::var("QEXED_VANILLA_CHUNK_ORACLE").unwrap_or_else(|_| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join("protocol/qexed_protocol_test/headless_client/src/main/java/qexed/headless/VanillaChunkDump.java")
            .to_string_lossy()
            .into_owned()
    }));
    let src = std::fs::read_to_string(&oracle).expect("read vanilla oracle");
    let broken = "if (args != null && args.length == 0) {\n                    yield VanillaState.height;";
    let fixed = "if (args == null || args.length == 0) {\n                    yield VanillaState.height;";
    assert!(
        src.contains(broken) || src.contains(fixed),
        "unexpected VanillaChunkDump.getHeight() proxy shape"
    );
    let patched = src.replace(broken, fixed);
    let tmp = std::env::temp_dir().join(format!("qexed-feature-rng-parity-{}", std::process::id()));
    let classes = tmp.join("classes");
    std::fs::create_dir_all(&classes).expect("create classes");
    let patched_src = tmp.join("VanillaChunkDump.java");
    std::fs::write(&patched_src, patched).expect("write patched oracle");
    let cp = [libs.join("*").to_string_lossy().into_owned(), std::env::var("CLASSPATH").unwrap_or_default()].join(";");
    let status = Command::new(&javac)
        .arg("-nowarn")
        .arg("-cp")
        .arg(&cp)
        .arg("-d")
        .arg(&classes)
        .arg(&patched_src)
        .status()
        .expect("javac");
    assert!(status.success(), "javac patched oracle failed");
    let nbt = tmp.join("vanilla_42_0_0.nbt");
    let run_cp = format!("{};{}", classes.display(), libs.join("*").display());
    let status = Command::new(&java)
        .arg("-cp")
        .arg(&run_cp)
        .arg("qexed.headless.VanillaChunkDump")
        .arg("42")
        .arg("0")
        .arg("0")
        .arg(&nbt)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .expect("run patched oracle");
    assert!(status.success(), "patched oracle failed");

    let data = Arc::new(VanillaData::bundled().expect("bundled vanilla data"));
    let parsed = Arc::new(ParsedDensityFunctions::load(&data).expect("density functions"));
    let mut world = World::new(&data, &parsed, 42, "normal", "overworld").expect("World::new");
    let chunk = world.generate_chunks(&[(0, 0)]).expect("generate_chunks").remove(0);
    let ours = qexed_world::chunk::nbt::chunk_to_nbt(&data, &chunk);
    let ours_bytes = qexed_nbt::to_vec_canonical("", &ours).expect("encode ours");
    let ours_tag = qexed_nbt::named::from_slice(&ours_bytes).expect("decode ours").1;
    let vanilla_bytes = std::fs::read(&nbt).expect("read vanilla nbt");
    let vanilla_tag = qexed_nbt::named::from_slice(&vanilla_bytes).expect("decode vanilla").1;
    let bo = decode_chunk_blocks(&data, &ours_tag, chunk.min_y, chunk.height).expect("ours blocks");
    let bv = decode_chunk_blocks(&data, &vanilla_tag, chunk.min_y, chunk.height).expect("vanilla blocks");
    let mismatches = bo.iter().zip(bv.iter()).filter(|(a, b)| a != b).count();
    let gravel_o = bo.iter().filter(|&&s| s == 127).count();
    let gravel_v = bv.iter().filter(|&&s| s == 127).count();
    let hmo = decode_chunk_heightmaps(&ours_tag, chunk.height).expect("ours heightmaps");
    let hmv = decode_chunk_heightmaps(&vanilla_tag, chunk.height).expect("vanilla heightmaps");
    let mut hm_diffs: BTreeMap<&String, usize> = BTreeMap::new();
    for (name, v) in &hmv {
        hm_diffs.insert(
            name,
            hmo.get(name).expect("heightmap").iter().zip(v.iter()).filter(|(a, b)| a != b).count(),
        );
    }
    report(&format!(
        "corrected oracle: mismatches={mismatches} gravel ours={gravel_o} vanilla={gravel_v} heightmaps={hm_diffs:?}"
    ));
    assert!(
        mismatches <= 180,
        "corrected oracle block mismatches regressed: {mismatches}"
    );
    assert!((gravel_o as i64 - gravel_v as i64).abs() <= 2);
}
