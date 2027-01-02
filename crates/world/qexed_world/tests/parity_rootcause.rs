//! 原版区块逐方块验收门禁的根因回归与诊断。
//!
//! 根因 1（已修，`src/noise/random.rs`）：`Mth.getSeed(int,int,int)` 中
//! `x * 3129871` 是 32 位 `imul` 再 `i2l`，而 Rust 原先在 i64 上相乘；
//! 当 `|x| > 686` 时乘积溢出 i32，导致 `PositionalRandomFactory::at`
//! 派生的 `minecraft:bedrock_floor` / `minecraft:deepslate` 梯度随机数与原版不同。
//!
//! 根因 2（已修，`src/decoration/predicates.rs`）：`BlockPredicate::MatchingFluids`
//! 拿短 id（`water`）直接匹配 JSON `HolderSet::Values` 中的命名空间 id
//! （`minecraft:water`，见 `placed_feature/disk_sand.json`），导致
//! `disk_sand` / `disk_gravel` / `disk_clay` 的流体过滤恒为 false。
//!
//! 门禁其余偏差属于 `VanillaChunkDump.java` 侧代理缺口（非 Rust 侧）：
//! - `WorldGenLevel` 代理缺少 `getSectionIndex` / `getSectionsCount`，导致
//!   `OreFeature` 的 `BulkSectionAccess` 取不到 section，原版矿石特征不落块；
//! - `invokeName("getHeight")` / `anyHeightMatches` / `ensureCanWrite` 缺失或返回 0/false；
//! - `invokeName("getMinSectionY")` 返回方块 minY(-64) 而非 sectionY(-4)；
//! - 静态注册表标签未 `apply()`，原版 block tags 为空（OCEAN_FLOOR 恒为 0）。
//!
//!   修复这些代理缺口后的原版真值与 Rust 逐方块对齐（见 `diagnose_vanilla_chunk_diff`）。

use std::collections::HashMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use qexed_world::chunk::nbt::{
    chunk_to_nbt, decode_chunk_biomes, decode_chunk_blocks, decode_chunk_heightmaps,
};
use qexed_world::data::VanillaData;
use qexed_world::density::ParsedDensityFunctions;
use qexed_world::World;

type Tag = qexed_nbt::Tag;

fn report(text: &str) {
    let mut err = std::io::stderr();
    let _ = err.write_all(format!("[parity_rootcause] {text}\n").as_bytes());
}

fn runtime_libs_dir() -> PathBuf {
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

fn ensure_vanilla_nbt(seed: i64, cx: i32, cz: i32) -> PathBuf {
    if let Some(p) = std::env::var_os("QEXED_ROOTCAUSE_VANILLA") {
        return PathBuf::from(p);
    }
    let oracle = PathBuf::from(
        std::env::var("QEXED_VANILLA_CHUNK_ORACLE")
            .expect("QEXED_VANILLA_CHUNK_ORACLE or QEXED_ROOTCAUSE_VANILLA required"),
    );
    let libs = runtime_libs_dir();
    let tmp = std::env::temp_dir().join(format!("qexed-rootcause-{}", std::process::id()));
    let classes = tmp.join("classes");
    std::fs::create_dir_all(&classes).expect("create classes");
    let cp = [
        libs.join("*").to_string_lossy().into_owned(),
        std::env::var("CLASSPATH").unwrap_or_default(),
    ]
    .join(";");
    let javac = PathBuf::from(r"C:\Users\12198\.jdks\openjdk-25.0.2\bin\javac.exe");
    let java = PathBuf::from(r"C:\Users\12198\.jdks\openjdk-25.0.2\bin\java.exe");
    let status = Command::new(&javac)
        .arg("-nowarn")
        .arg("-cp")
        .arg(&cp)
        .arg("-d")
        .arg(&classes)
        .arg(&oracle)
        .status()
        .expect("javac");
    assert!(status.success(), "javac oracle failed");
    let out = tmp.join(format!("vanilla_{seed}_{cx}_{cz}.nbt"));
    let cp = format!("{};{}", classes.display(), libs.join("*").display());
    let status = Command::new(&java)
        .arg("-cp")
        .arg(&cp)
        .arg("qexed.headless.VanillaChunkDump")
        .arg(seed.to_string())
        .arg(cx.to_string())
        .arg(cz.to_string())
        .arg(&out)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .expect("run oracle");
    assert!(status.success(), "vanilla oracle failed");
    out
}

fn sections_by_y(tag: &Tag) -> std::collections::BTreeMap<i32, &HashMap<String, Tag>> {
    let Tag::Compound(root) = tag else { panic!("root not compound") };
    let Some(Tag::List(_, sections)) = root.get("sections") else { panic!("no sections") };
    let mut out = std::collections::BTreeMap::new();
    for sec in sections.iter() {
        let Tag::Compound(map) = sec else { continue };
        let sy = match map.get("Y") {
            Some(Tag::Byte(v)) => *v as i32,
            Some(Tag::Int(v)) => *v,
            _ => continue,
        };
        out.insert(sy, map.as_ref());
    }
    out
}

/// 回归：`Mth.getSeed` 的 32 位 x 乘积。
/// 原版 Java 26.4.1（seed=7579587464125771300, `minecraft:bedrock_floor`,
/// 坐标 (1429393,-63,-1328)）实测 `nextFloat() = 0.99878013`。
#[test]
fn positional_random_seed_matches_vanilla_for_overflowing_x() {
    use qexed_world::density::{CompileContext, VerticalAnchors};

    let data = Arc::new(VanillaData::bundled().expect("bundled vanilla data"));
    let mut ctx = CompileContext::new(
        &data,
        7_579_587_464_125_771_300,
        false,
        VerticalAnchors { min_y: -64, height: 384, sea_level: 63 },
    );
    let factory = ctx.get_or_create_random_factory("minecraft:bedrock_floor");
    assert!((factory.at(1_429_393, -63, -1328).next_float() - 0.99878013).abs() < 1e-7);
    assert!((factory.at(1_429_393, -62, -1328).next_float() - 0.34242982).abs() < 1e-7);
    let deepslate = ctx.get_or_create_random_factory("minecraft:deepslate");
    assert!((deepslate.at(1_429_393, -63, -1328).next_float() - 0.44135988).abs() < 1e-7);
}

/// 最小 `LevelView`，用于验证 `disk_sand.json` 的 `matching_fluids` 谓词。
struct WaterView<'a> {
    data: &'a VanillaData,
    water: u32,
    random: qexed_world::noise::random::WorldgenRandom,
}

impl<'a> qexed_world::decoration::level_view::LevelView for WaterView<'a> {
    fn data(&self) -> &VanillaData { self.data }
    fn get_block(&self, _x: i32, _y: i32, _z: i32) -> u32 { self.water }
    fn set_block(&mut self, _x: i32, _y: i32, _z: i32, _state: u32) -> bool { true }
    fn biome_at(&self, _x: i32, _y: i32, _z: i32) -> String { "minecraft:plains".into() }
    fn get_height(&self, _htype: qexed_world::decoration::level_view::HeightmapType, _x: i32, _z: i32) -> i32 { 63 }
    fn min_y(&self) -> i32 { -64 }
    fn max_y(&self) -> i32 { 319 }
    fn sea_level(&self) -> i32 { 63 }
    fn level_random(&mut self) -> &mut qexed_world::noise::random::WorldgenRandom { &mut self.random }
}

/// 回归：`placed_feature/disk_sand.json` 中的
/// `{"type":"matching_fluids","fluids":"minecraft:water","state":{"source":"true"}}`
/// 必须匹配静态水源（此前短 id `water` 与命名空间 id `minecraft:water` 不匹配）。
#[test]
fn matching_fluids_accepts_namespaced_water_holder_set() {
    use qexed_world::decoration::predicates::BlockPredicate;

    let data = Arc::new(VanillaData::bundled().expect("bundled vanilla data"));
    let water = data.blocks.require_default("minecraft:water");
    let predicate = BlockPredicate::from_json(
        &data,
        &serde_json::json!({
            "type": "matching_fluids",
            "fluids": "minecraft:water",
            "state": { "source": "true" }
        }),
    )
    .expect("parse matching_fluids");
    let level = WaterView {
        data: &data,
        water,
        random: qexed_world::noise::random::WorldgenRandom::xoroshiro(0),
    };
    assert!(predicate.test(&level, 64, 63, 64));
}

#[test]
#[ignore = "diagnostic against the vanilla 26.4.1 oracle (needs QEXED_ROOTCAUSE_VANILLA or QEXED_VANILLA_CHUNK_ORACLE)"]
fn diagnose_vanilla_chunk_diff() {
    let seed: i64 = std::env::var("QEXED_ROOTCAUSE_SEED")
        .unwrap_or_else(|_| "42".into())
        .parse()
        .unwrap();
    let cx: i32 = std::env::var("QEXED_ROOTCAUSE_CX")
        .unwrap_or_else(|_| "4".into())
        .parse()
        .unwrap();
    let cz: i32 = std::env::var("QEXED_ROOTCAUSE_CZ")
        .unwrap_or_else(|_| "-63".into())
        .parse()
        .unwrap();
    let vanilla_path = ensure_vanilla_nbt(seed, cx, cz);
    report(&format!("seed={seed} chunk=({cx},{cz}) vanilla={}", vanilla_path.display()));

    let data = Arc::new(VanillaData::bundled().expect("bundled vanilla data"));
    let parsed = Arc::new(ParsedDensityFunctions::load(&data).expect("parsed density functions"));
    let mut world = World::new(&data, &parsed, seed, "normal", "overworld").expect("World::new");
    let mut chunks = world.generate_chunks(&[(cx, cz)]).expect("generate_chunks");
    let chunk = chunks.remove(0);
    let ours = chunk_to_nbt(&data, &chunk);
    let ours_bytes = qexed_nbt::to_vec_canonical("", &ours).expect("encode ours");
    let ours_tag = qexed_nbt::named::from_slice(&ours_bytes).expect("decode ours").1;
    let vanilla_bytes = std::fs::read(&vanilla_path).expect("read vanilla");
    let vanilla_tag = qexed_nbt::named::from_slice(&vanilla_bytes).expect("decode vanilla").1;
    let bv = decode_chunk_blocks(&data, &vanilla_tag, chunk.min_y, chunk.height)
        .expect("decode vanilla blocks");

    let terrain = world.generate_chunk(cx, cz).expect("generate_chunk terrain only");
    let mut terrain_mismatch = 0usize;
    let mut terrain_samples = Vec::new();
    for (idx, (&o, &v)) in terrain.sections.iter().flatten().zip(bv.iter()).enumerate() {
        if o != v {
            terrain_mismatch += 1;
            if terrain_samples.len() < 8 {
                let local = idx % 256;
                let x = local % 16;
                let z = local / 16;
                let y = terrain.min_y + (idx / 256) as i32;
                terrain_samples.push(format!(
                    "({x},{y},{z}) ours={o} ({}) vanilla={v} ({})",
                    data.blocks.name(o),
                    data.blocks.name(v)
                ));
            }
        }
    }
    report(&format!("TERRAIN_ONLY mismatches={terrain_mismatch}; samples: {}", terrain_samples.join(" ; ")));
    report(&format!("TERRAIN_BIOMES={:?}", terrain.biome_palette));

    let bo = decode_chunk_blocks(&data, &ours_tag, chunk.min_y, chunk.height).expect("decode ours blocks");
    let mut by_y: std::collections::BTreeMap<i32, (usize, Vec<(usize, usize, u32, u32)>)> =
        std::collections::BTreeMap::new();
    let mut total = 0usize;
    for (idx, (&o, &v)) in bo.iter().zip(bv.iter()).enumerate() {
        if o != v {
            total += 1;
            let local = idx % 256;
            let x = local % 16;
            let z = local / 16;
            let y = chunk.min_y + (idx / 256) as i32;
            let e = by_y.entry(y).or_insert((0, Vec::new()));
            e.0 += 1;
            if e.1.len() < 4 {
                e.1.push((x, z, o, v));
            }
        }
    }
    report(&format!("block_mismatches={total}"));
    let sand_o = bo.iter().filter(|&&x| x == 121).count();
    let sand_v = bv.iter().filter(|&&x| x == 121).count();
    let gravel_o = bo.iter().filter(|&&x| x == 127).count();
    let gravel_v = bv.iter().filter(|&&x| x == 127).count();
    report(&format!("SAND ours={sand_o} vanilla={sand_v}; GRAVEL ours={gravel_o} vanilla={gravel_v}"));
    for (y, (count, samples)) in &by_y {
        let names: Vec<String> = samples
            .iter()
            .map(|(x, z, o, v)| {
                format!(
                    "({x},{y},{z}) qexed={o} ({}) vanilla={v} ({})",
                    data.blocks.name(*o),
                    data.blocks.name(*v)
                )
            })
            .collect();
        report(&format!("  y={y}: {count} mismatches; samples: {}", names.join(" ; ")));
    }

    let bio = decode_chunk_biomes(&ours_tag, chunk.min_y, chunk.height).expect("decode ours biomes");
    let bivo = decode_chunk_biomes(&vanilla_tag, chunk.min_y, chunk.height).expect("decode vanilla biomes");
    let mut bio_mismatches = 0usize;
    let mut bio_samples = Vec::new();
    for (idx, (o, v)) in bio.iter().zip(bivo.iter()).enumerate() {
        if o != v {
            bio_mismatches += 1;
            if bio_samples.len() < 8 {
                let local = idx % 256;
                let x = local % 16;
                let z = local / 16;
                let y = chunk.min_y + (idx / 256) as i32;
                bio_samples.push(format!("({x},{y},{z}) qexed={o} vanilla={v}"));
            }
        }
    }
    report(&format!("biome_mismatches={bio_mismatches}; samples: {}", bio_samples.join(" ; ")));

    let hmo = decode_chunk_heightmaps(&ours_tag, chunk.height).expect("decode ours hm");
    let hmv = decode_chunk_heightmaps(&vanilla_tag, chunk.height).expect("decode vanilla hm");
    for (name, v) in &hmv {
        let o = hmo.get(name).expect("missing hm");
        let diffs: Vec<(usize, u32, u32)> = o
            .iter()
            .zip(v.iter())
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(i, (a, b))| (i, *a, *b))
            .collect();
        report(&format!("heightmap {name}: {} diffs; first={:?}", diffs.len(), diffs.first()));
    }

    let sec_o = sections_by_y(&ours_tag);
    let sec_v = sections_by_y(&vanilla_tag);
    for label in ["BlockLight", "SkyLight"] {
        let mut missing = Vec::new();
        let mut diff = Vec::new();
        for (sy, vsec) in &sec_v {
            let Some(Tag::ByteArray(vb)) = vsec.get(label) else { continue };
            match sec_o.get(sy).and_then(|s| s.get(label)) {
                None => missing.push(*sy),
                Some(Tag::ByteArray(ob)) if ob != vb => diff.push(*sy),
                _ => {}
            }
        }
        report(&format!("{label}: missing={missing:?} diff={diff:?}"));
    }
}

/// `CuboidPlacement#modify` 26.4.1 黄金向量：先采 `y_size`，再连续两次采 `xz_size`，
/// 然后按 (x, y, z) 顺序偏移输出，并按 `include_edges` / `include_interior` 过滤。
/// Java `new WorldgenRandom(new XoroshiroRandomSource(12345))` 对
/// `UniformInt.of(2, 4)` 三次采样为 `(4, 3, 3)`（共 3 次 `next(31)`）。
#[test]
fn cuboid_placement_matches_26_4_1_rng_order_and_offsets() {
    use qexed_world::decoration::placement::PlacementModifier;

    let data = Arc::new(VanillaData::bundled().expect("bundled vanilla data"));
    let level = WaterView {
        data: &data,
        water: data.blocks.require_default("minecraft:water"),
        random: qexed_world::noise::random::WorldgenRandom::xoroshiro(0),
    };
    let biome_features = qexed_world::decoration::meta::BiomeFeatures::default();
    let mut cfg = serde_json::json!({
        "type": "minecraft:cuboid",
        "xz_size": { "type": "minecraft:uniform", "min_inclusive": 2, "max_inclusive": 4 },
        "y_size": { "type": "minecraft:uniform", "min_inclusive": 2, "max_inclusive": 4 }
    });

    let modifier = PlacementModifier::from_json(&data, &cfg).expect("parse cuboid");
    let mut random = qexed_world::noise::random::WorldgenRandom::xoroshiro(12345);
    let mut out = Vec::new();
    modifier.modify(&level, &mut random, [100, 64, -200], None, &biome_features, &mut out);
    assert_eq!(random.count, 3);
    assert_eq!(out.len(), 36);
    assert_eq!(out.first(), Some(&[100, 64, -200]));
    assert_eq!(out.last(), Some(&[102, 67, -198]));

    cfg["include_interior"] = serde_json::json!(false);
    let modifier = PlacementModifier::from_json(&data, &cfg).expect("parse cuboid shell");
    let mut random = qexed_world::noise::random::WorldgenRandom::xoroshiro(12345);
    out.clear();
    modifier.modify(&level, &mut random, [100, 64, -200], None, &biome_features, &mut out);
    assert_eq!(random.count, 3);
    assert_eq!(out.len(), 34);
    assert!(!out.contains(&[101, 65, -199]));
    assert!(!out.contains(&[101, 66, -199]));

    cfg["include_edges"] = serde_json::json!(false);
    let modifier = PlacementModifier::from_json(&data, &cfg).expect("parse cuboid faces");
    let mut random = qexed_world::noise::random::WorldgenRandom::xoroshiro(12345);
    out.clear();
    modifier.modify(&level, &mut random, [100, 64, -200], None, &biome_features, &mut out);
    assert_eq!(random.count, 3);
    assert_eq!(
        out,
        vec![
            [100, 65, -199],
            [100, 66, -199],
            [101, 64, -199],
            [101, 65, -200],
            [101, 65, -198],
            [101, 66, -200],
            [101, 66, -198],
            [101, 67, -199],
            [102, 65, -199],
            [102, 66, -199],
        ]
    );
}
