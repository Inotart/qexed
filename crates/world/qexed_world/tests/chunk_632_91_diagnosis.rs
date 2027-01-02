//! `(632,91)` 真值诊断：当场 Java 26.4.1 oracle 对比 Rust 生成，定位地表纯草地 /
//! 规则阶梯泥土沟槽 / 无树无草花 / 黑色异常方块的逐方块根因。
//!
//! 运行方式：
//! ```text
//! cargo test -p qexed_world --test chunk_632_91_diagnosis --ignored -- --nocapture
//! ```
//!
//! 诊断报告通过 panic 消息一次性输出（禁止 println 系宏）；非 ignored 回归检查
//! 装饰阶段确实把写入同步回返回的 `Chunk`，且 oracle 两处修正齐备。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use qexed_world::chunk::nbt::{
    chunk_to_nbt, decode_chunk_biomes, decode_chunk_blocks, decode_chunk_heightmaps,
};
use qexed_world::data::VanillaData;
use qexed_world::decoration::meta::DimensionFeatureData;
use qexed_world::decoration::pipeline::collect_feature_rng_trace;
use qexed_world::density::ParsedDensityFunctions;
use qexed_world::noise::random::WorldgenRandom;
use qexed_world::World;

const CHUNK: (i32, i32) = (632, 91);
const DEFAULT_SEED: i64 = 12345;
const CONTROL_SEED: i64 = 42;
const MIN_Y: i32 = -64;
const HEIGHT: i32 = 384;

type Tag = qexed_nbt::Tag;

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

fn oracle_source() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("protocol")
        .join("qexed_protocol_test")
        .join("headless_client")
        .join("src")
        .join("main")
        .join("java")
        .join("qexed")
        .join("headless")
        .join("VanillaChunkDump.java")
}

fn find_jdk_25_in(bin_dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let java = bin_dir.join(if cfg!(windows) { "java.exe" } else { "java" });
    let javac = bin_dir.join(if cfg!(windows) { "javac.exe" } else { "javac" });
    if !java.is_file() || !javac.is_file() {
        return None;
    }
    let output = Command::new(&java).arg("-version").output().ok()?;
    let text = String::from_utf8_lossy(&output.stderr);
    let quoted = text.split('"').nth(1)?;
    let major: u32 = quoted.split(['.', '-', '+']).next()?.parse().ok()?;
    (major >= 25).then_some((java, javac))
}

fn find_jdk_25() -> Option<(PathBuf, PathBuf)> {
    let mut homes = Vec::new();
    if let Some(profile) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        homes.push(PathBuf::from(profile).join(r".jdks\openjdk-25.0.2"));
    }
    for key in ["QEXED_VANILLA_JAVA_HOME", "QEXED_JAVA_HOME", "JAVA_HOME"] {
        if let Some(home) = std::env::var_os(key) {
            homes.push(PathBuf::from(home));
        }
    }
    for home in homes {
        if let Some(found) = find_jdk_25_in(&home.join("bin")) {
            return Some(found);
        }
    }
    None
}

/// 复制 oracle 到独立临时目录并强制校验两处已知修正；返回编译后的 classpath。
fn prepare_oracle(java: &Path, javac: &Path, libs: &Path, scratch: &Path) -> Result<String, String> {
    let source = oracle_source();
    let raw = std::fs::read_to_string(&source)
        .map_err(|e| format!("read oracle {}: {e}", source.display()))?;
    let fixed_get_height = raw.contains("args == null || args.length == 0")
        || raw.contains("if (args != null && args.length == 0)");
    let fixed_tags = raw.contains("pendingTags.forEach(net.minecraft.core.Registry.PendingTags::apply)");
    let fixed_biomes = raw.contains("generator.createBiomes(noiseResolver, randomState, chunk)");
    let fixed_sections = raw.contains("case \"getSectionsCount\"") && raw.contains("case \"getSectionIndex\"");
    if !(fixed_get_height && fixed_tags && fixed_biomes && fixed_sections) {
        return Err(format!(
            "oracle missing fixes: getHeight={fixed_get_height} pendingTags={fixed_tags} \
             createBiomes={fixed_biomes} sections={fixed_sections}"
        ));
    }
    let mut patched = raw.replace(
        "if (args != null && args.length == 0) {\n                    yield VanillaState.height;",
        "if (args == null || args.length == 0) {\n                    yield VanillaState.height;",
    );
    if !patched.contains("if (args == null || args.length == 0)") {
        patched = raw;
    }
    let copied = scratch.join("VanillaChunkDump.java");
    std::fs::write(&copied, patched).map_err(|e| format!("copy oracle: {e}"))?;
    let classes = scratch.join("classes");
    std::fs::create_dir_all(&classes).map_err(|e| format!("create classes dir: {e}"))?;
    let cp = [libs.join("*").to_string_lossy().into_owned()].join(if cfg!(windows) { ";" } else { ":" });
    let output = Command::new(javac)
        .arg("-nowarn")
        .arg("-cp")
        .arg(&cp)
        .arg("-d")
        .arg(&classes)
        .arg(&copied)
        .output()
        .map_err(|e| format!("run javac: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "javac failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let _ = java;
    Ok([
        classes.to_string_lossy().into_owned(),
        libs.join("*").to_string_lossy().into_owned(),
    ]
    .join(if cfg!(windows) { ";" } else { ":" }))
}

fn run_oracle(java: &Path, cp: &str, seed: i64, out: &Path) -> Result<(), String> {
    let output = Command::new(java)
        .arg("-cp")
        .arg(cp)
        .arg("qexed.headless.VanillaChunkDump")
        .arg(seed.to_string())
        .arg(CHUNK.0.to_string())
        .arg(CHUNK.1.to_string())
        .arg(out)
        .output()
        .map_err(|e| format!("run oracle: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "oracle exited {}: stdout={} stderr={}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(())
}

fn read_nbt(path: &Path) -> Result<Tag, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    qexed_nbt::named::from_slice(&bytes)
        .map(|(_, tag)| tag)
        .map_err(|e| format!("parse NBT {}: {e}", path.display()))
}

fn state_label(data: &VanillaData, id: u32) -> String {
    let name = data.blocks.name(id);
    let mut props: Vec<String> = data
        .blocks
        .props(id)
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect();
    if props.is_empty() {
        return name.to_string();
    }
    props.sort();
    format!("{name}[{}]", props.join(","))
}

fn top_lines<K: Ord + std::fmt::Display>(counts: &BTreeMap<K, usize>, limit: usize) -> Vec<String> {
    let mut items: Vec<(&K, usize)> = counts.iter().map(|(k, &v)| (k, v)).collect();
    items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    let total = items.len();
    let mut lines: Vec<String> = items
        .into_iter()
        .take(limit)
        .map(|(k, v)| format!("    {k}: {v}"))
        .collect();
    if total > limit {
        lines.push(format!("    ... ({total} entries total, {} omitted)", total - limit));
    }
    lines
}

fn sections_count(tag: &Tag) -> usize {
    match tag {
        Tag::Compound(root) => match root.get("sections") {
            Some(Tag::List(_, list)) => list.len(),
            _ => 0,
        },
        _ => 0,
    }
}

fn is_tree_base(base: &str) -> bool {
    base.contains("_log")
        || base.contains("_wood")
        || base.contains("_leaves")
        || base.contains("_sapling")
        || base.contains("mushroom_block")
}

fn is_grass_plant(base: &str) -> bool {
    matches!(
        base,
        "minecraft:short_grass"
            | "minecraft:tall_grass"
            | "minecraft:fern"
            | "minecraft:large_fern"
            | "minecraft:dead_bush"
            | "minecraft:seagrass"
            | "minecraft:tall_seagrass"
    )
}

fn is_flower(base: &str) -> bool {
    base.contains("flower")
        || matches!(
            base,
            "minecraft:poppy"
                | "minecraft:dandelion"
                | "minecraft:blue_orchid"
                | "minecraft:allium"
                | "minecraft:azure_bluet"
                | "minecraft:red_tulip"
                | "minecraft:orange_tulip"
                | "minecraft:white_tulip"
                | "minecraft:pink_tulip"
                | "minecraft:oxeye_daisy"
                | "minecraft:cornflower"
                | "minecraft:lily_of_the_valley"
                | "minecraft:wither_rose"
                | "minecraft:sunflower"
                | "minecraft:lilac"
                | "minecraft:rose_bush"
                | "minecraft:peony"
                | "minecraft:pink_petals"
                | "minecraft:torchflower"
        )
}

fn is_vegetation_feature(id: &str) -> bool {
    let s = id.to_ascii_lowercase();
    s.contains("tree")
        || s.contains("grass")
        || s.contains("flower")
        || s.contains("fern")
        || s.contains("bush")
        || s.contains("vegetation")
        || s.contains("sapling")
        || s.contains("mushroom")
        || s.contains("patch")
        || s.contains("wildflower")
}

fn diagnosis_for_seed(data: &VanillaData, java: &Path, cp: &str, scratch: &Path, seed: i64) -> Result<String, String> {
    let out = scratch.join(format!("vanilla_{seed}_{}_{}.nbt", CHUNK.0, CHUNK.1));
    run_oracle(java, cp, seed, &out)?;
    let vanilla = read_nbt(&out)?;

    let parsed = Arc::new(ParsedDensityFunctions::load(data).map_err(|e| e.to_string())?);
    let mut world = World::new(data, &parsed, seed, "normal", "overworld").map_err(|e| e.to_string())?;
    let terrain_only = world.generate_chunk(CHUNK.0, CHUNK.1).map_err(|e| e.to_string())?;
    let biome_palette = terrain_only.biome_palette.clone();
    let full = world
        .generate_chunks(&[CHUNK])
        .map_err(|e| e.to_string())?
        .remove(0);

    let ours_nbt = chunk_to_nbt(data, &full);
    let ours_bytes = qexed_nbt::to_vec_canonical("", &ours_nbt).map_err(|e| e.to_string())?;
    let ours = qexed_nbt::named::from_slice(&ours_bytes)
        .map(|(_, t)| t)
        .map_err(|e| e.to_string())?;

    let blocks_o = decode_chunk_blocks(data, &ours, MIN_Y, HEIGHT).map_err(|e| e.to_string())?;
    let blocks_v = decode_chunk_blocks(data, &vanilla, MIN_Y, HEIGHT).map_err(|e| e.to_string())?;
    let biomes_o = decode_chunk_biomes(&ours, MIN_Y, HEIGHT).map_err(|e| e.to_string())?;
    let biomes_v = decode_chunk_biomes(&vanilla, MIN_Y, HEIGHT).map_err(|e| e.to_string())?;
    let hm_o = decode_chunk_heightmaps(&ours, HEIGHT).map_err(|e| e.to_string())?;
    let hm_v = decode_chunk_heightmaps(&vanilla, HEIGHT).map_err(|e| e.to_string())?;

    let terrain_count = terrain_only
        .sections
        .iter()
        .flat_map(|s| s.iter())
        .filter(|&&id| !data.blocks.is_air(id))
        .count();
    let full_count = full
        .sections
        .iter()
        .flat_map(|s| s.iter())
        .filter(|&&id| !data.blocks.is_air(id))
        .count();

    let mut q_non_air = 0usize;
    let mut v_non_air = 0usize;
    let mut migration: BTreeMap<String, usize> = BTreeMap::new();
    let mut q_base: BTreeMap<String, usize> = BTreeMap::new();
    let mut v_base: BTreeMap<String, usize> = BTreeMap::new();
    let mut y_diffs: BTreeMap<i32, usize> = BTreeMap::new();
    let mut samples: Vec<String> = Vec::new();
    let mut q_y_layer_material: BTreeMap<(i32, String), usize> = BTreeMap::new();
    let mut v_y_layer_material: BTreeMap<(i32, String), usize> = BTreeMap::new();

    for (idx, (&o, &v)) in blocks_o.iter().zip(blocks_v.iter()).enumerate() {
        let ob = data.blocks.name(o);
        let vb = data.blocks.name(v);
        *q_base.entry(ob.to_string()).or_insert(0) += 1;
        *v_base.entry(vb.to_string()).or_insert(0) += 1;
        let local = idx % 256;
        let x = (local % 16) as i32;
        let z = (local / 16) as i32;
        let y = MIN_Y + (idx / 256) as i32;
        if !data.blocks.is_air(o) {
            q_non_air += 1;
            *q_y_layer_material.entry((y, ob.to_string())).or_insert(0) += 1;
        }
        if !data.blocks.is_air(v) {
            v_non_air += 1;
            *v_y_layer_material.entry((y, vb.to_string())).or_insert(0) += 1;
        }
        if o != v {
            *migration.entry(format!("{ob} -> {vb}")).or_insert(0) += 1;
            *y_diffs.entry(y).or_insert(0) += 1;
            if samples.len() < 40 {
                samples.push(format!(
                    "    ({x},{y},{z}) qexed={} vanilla={}",
                    state_label(data, o),
                    state_label(data, v)
                ));
            }
        }
    }
    let total_block_diffs: usize = blocks_o
        .iter()
        .zip(blocks_v.iter())
        .filter(|(o, v)| o != v)
        .count();
    let count = |map: &BTreeMap<String, usize>, pred: fn(&str) -> bool| -> usize {
        map.iter().filter(|(k, _)| pred(k)).map(|(_, &v)| v).sum()
    };

    let mut biome_diffs = 0usize;
    let mut biome_migration: BTreeMap<String, usize> = BTreeMap::new();
    let mut biome_samples: Vec<String> = Vec::new();
    for (idx, (o, v)) in biomes_o.iter().zip(biomes_v.iter()).enumerate() {
        if o != v {
            biome_diffs += 1;
            *biome_migration.entry(format!("{o} -> {v}")).or_insert(0) += 1;
            if biome_samples.len() < 12 {
                let local = idx % 256;
                biome_samples.push(format!(
                    "    ({},{},{}) qexed={o} vanilla={v}",
                    local % 16,
                    MIN_Y + (idx / 256) as i32,
                    local / 16
                ));
            }
        }
    }

    let mut lines = Vec::new();
    lines.push(format!(
        "=== CHUNK (632,91) TRUTH DIAGNOSIS: seed={seed} (default={DEFAULT_SEED}) ==="
    ));
    lines.push("[0] summary".into());
    lines.push(format!(
        "  seed={seed} chunk=({},{}) sections: qexed={} vanilla={}",
        CHUNK.0,
        CHUNK.1,
        sections_count(&ours),
        sections_count(&vanilla)
    ));
    lines.push(format!(
        "  non_air: qexed={q_non_air} vanilla={v_non_air} block_diffs={total_block_diffs} biome_diffs={biome_diffs}"
    ));
    lines.push(format!(
        "  decoration write-back: terrain_only_non_air={terrain_count} full_pipeline_non_air={full_count} delta={}",
        full_count as i64 - terrain_count as i64
    ));
    lines.push(format!("  qexed terrain chunk biome_palette={biome_palette:?}"));
    let invalid_ids = blocks_o
        .iter()
        .filter(|&&id| data.blocks.desc(id).is_none())
        .count();
    let x_user = 10125.951_f64 - (CHUNK.0 * 16) as f64; // 13.951
    let z_user = 1462.885_f64 - (CHUNK.1 * 16) as f64; // 6.885
    let (ux, uz) = (x_user.floor() as i32, z_user.floor() as i32);
    let y_user = 120.72616_f64.floor() as i32;
    let idx_user = |blocks: &[u32]| -> u32 {
        blocks[(y_user - MIN_Y) as usize * 256 + (uz as usize) * 16 + ux as usize]
    };
    let surface_at = |blocks: &[u32]| -> (i32, String) {
        for y in (MIN_Y..MIN_Y + HEIGHT).rev() {
            let id = blocks[(y - MIN_Y) as usize * 256 + (uz as usize) * 16 + ux as usize];
            if !data.blocks.is_air(id) {
                return (y, data.blocks.name(id).to_string());
            }
        }
        (MIN_Y, "minecraft:air".to_string())
    };
    lines.push(format!(
        "  [0c] user XYZ (10125.951/120.72616/1462.885) -> local ({ux}, {y_user}, {uz}): \
         qexed_block={} vanilla_block={} | surface qexed={:?} vanilla={:?} | \
         out_of_registry_state_ids_in_qexed={invalid_ids}",
        state_label(data, idx_user(&blocks_o)),
        state_label(data, idx_user(&blocks_v)),
        surface_at(&blocks_o),
        surface_at(&blocks_v),
    ));
    lines.push(format!(
        "  [0b] decisive pipeline check: qexed World::generate_chunks trees(log+leaves+wood)={} \
         grass_plants={} flowers={} grass_block={} dirt={} | vanilla trees={} grass_plants={} \
         flowers={} grass_block={} dirt={}",
        count(&q_base, is_tree_base),
        count(&q_base, is_grass_plant),
        count(&q_base, is_flower),
        count(&q_base, |b: &str| b == "minecraft:grass_block"),
        count(&q_base, |b: &str| b == "minecraft:dirt"),
        count(&v_base, is_tree_base),
        count(&v_base, is_grass_plant),
        count(&v_base, is_flower),
        count(&v_base, |b: &str| b == "minecraft:grass_block"),
        count(&v_base, |b: &str| b == "minecraft:dirt"),
    ));

    lines.push(format!(
        "[1] base-name migration matrix Top 20 of {} pairs (qexed -> vanilla):",
        migration.len()
    ));
    lines.extend(top_lines(&migration, 20));
    let q_absent: BTreeMap<String, usize> = v_base
        .iter()
        .filter(|(k, _)| !q_base.contains_key(*k))
        .map(|(k, &v)| (k.clone(), v))
        .collect();
    lines.push(format!(
        "[1b] vanilla base names absent in qexed (Top 20 of {}):",
        q_absent.len()
    ));
    lines.extend(top_lines(&q_absent, 20));
    let v_absent: BTreeMap<String, usize> = q_base
        .iter()
        .filter(|(k, _)| !v_base.contains_key(*k))
        .map(|(k, &v)| (k.clone(), v))
        .collect();
    lines.push(format!(
        "[1c] qexed base names absent in vanilla (Top 20 of {}):",
        v_absent.len()
    ));
    lines.extend(top_lines(&v_absent, 20));

    let surface_diffs: usize = y_diffs
        .iter()
        .filter(|&(&y, _)| (110..=130).contains(&y))
        .map(|(_, &c)| c)
        .sum();
    let deep_diffs: usize = y_diffs
        .iter()
        .filter(|&(&y, _)| (-64..=0).contains(&y))
        .map(|(_, &c)| c)
        .sum();
    lines.push("[2] Y-layer diff distribution".into());
    lines.push(format!(
        "  surface y=110..130: {surface_diffs} diffs; deep y=-64..0: {deep_diffs} diffs; non-zero layers={}",
        y_diffs.len()
    ));
    let mut top_y: Vec<(i32, usize)> = y_diffs.iter().map(|(&y, &c)| (y, c)).collect();
    top_y.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    lines.push(format!(
        "  top Y: {}",
        top_y
            .iter()
            .take(12)
            .map(|(y, c)| format!("y={y}:{c}"))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    lines.push("  surface layers y=110..130 (diffs | qexed grass_block/dirt | vanilla grass_block/dirt):".into());
    for y in 110..=130 {
        let qg = q_y_layer_material.get(&(y, "minecraft:grass_block".into())).copied().unwrap_or(0);
        let qd = q_y_layer_material.get(&(y, "minecraft:dirt".into())).copied().unwrap_or(0);
        let vg = v_y_layer_material.get(&(y, "minecraft:grass_block".into())).copied().unwrap_or(0);
        let vd = v_y_layer_material.get(&(y, "minecraft:dirt".into())).copied().unwrap_or(0);
        let d = y_diffs.get(&y).copied().unwrap_or(0);
        if d > 0 || qg > 0 || vg > 0 || qd > 0 || vd > 0 {
            lines.push(format!("    y={y}: diffs={d} qexed(g={qg},d={qd}) vanilla(g={vg},d={vd})"));
        }
    }
    lines.push("  deep layers y=-64..0 with diffs:".into());
    for (&y, &c) in y_diffs.iter().filter(|&(&y, _)| (-64..=0).contains(&y)) {
        lines.push(format!("    y={y}: {c}"));
    }

    lines.push(format!("[3] first {} differing coordinates:", samples.len()));
    lines.extend(samples);

    lines.push("[4] heightmap per-column differences".into());
    for name in [
        "WORLD_SURFACE",
        "OCEAN_FLOOR",
        "MOTION_BLOCKING",
        "MOTION_BLOCKING_NO_LEAVES",
    ] {
        let o = &hm_o[name];
        let v = &hm_v[name];
        let mut diffs = 0usize;
        let mut hm_samples = Vec::new();
        for (idx, (&ov, &vv)) in o.iter().zip(v.iter()).enumerate() {
            if ov != vv {
                diffs += 1;
                if hm_samples.len() < 8 {
                    hm_samples.push(format!(
                        "      (x={},z={}) qexed={}(y={}) vanilla={}(y={})",
                        idx % 16,
                        idx / 16,
                        ov,
                        MIN_Y + ov as i32,
                        vv,
                        MIN_Y + vv as i32
                    ));
                }
            }
        }
        lines.push(format!("    {name}: differing_columns={diffs}/256"));
        lines.extend(hm_samples);
    }

    lines.push(format!("[5] biome differences total={biome_diffs}, Top 10 migration:"));
    lines.extend(top_lines(&biome_migration, 10));
    lines.extend(biome_samples);

    lines.push("[6] category counts (whole chunk, qexed vs vanilla)".into());
    for (label, pred) in [
        ("tree_total", is_tree_base as fn(&str) -> bool),
        ("tree_logs", (|b: &str| b.contains("_log")) as fn(&str) -> bool),
        ("tree_leaves", (|b: &str| b.contains("_leaves")) as fn(&str) -> bool),
        ("tree_wood", (|b: &str| b.contains("_wood")) as fn(&str) -> bool),
        ("grass_plants", is_grass_plant as fn(&str) -> bool),
        ("flowers", is_flower as fn(&str) -> bool),
        ("grass_block", (|b: &str| b == "minecraft:grass_block") as fn(&str) -> bool),
        ("dirt", (|b: &str| b == "minecraft:dirt") as fn(&str) -> bool),
    ] {
        lines.push(format!("    {label}: qexed={} vanilla={}", count(&q_base, pred), count(&v_base, pred)));
    }

    // 地表列 top-Y 与顶层方块迁移（直接暴露规则阶梯泥土沟槽）
    let mut top_migration: BTreeMap<String, usize> = BTreeMap::new();
    let mut q_top_y_hist: BTreeMap<i32, usize> = BTreeMap::new();
    let mut v_top_y_hist: BTreeMap<i32, usize> = BTreeMap::new();
    let top_block = |blocks: &[u32], x: i32, z: i32| -> Option<(i32, u32)> {
        for y in (MIN_Y..MIN_Y + HEIGHT).rev() {
            let id = blocks[(y - MIN_Y) as usize * 256 + (z as usize) * 16 + x as usize];
            if !data.blocks.is_air(id) {
                return Some((y, id));
            }
        }
        None
    };
    for z in 0..16 {
        for x in 0..16 {
            let q = top_block(&blocks_o, x, z);
            let v = top_block(&blocks_v, x, z);
            match (q, v) {
                (Some((qy, qid)), Some((vy, vid))) => {
                    *q_top_y_hist.entry(qy).or_insert(0) += 1;
                    *v_top_y_hist.entry(vy).or_insert(0) += 1;
                    *top_migration
                        .entry(format!(
                            "y={qy}/{} -> y={vy}/{}",
                            data.blocks.name(qid),
                            data.blocks.name(vid)
                        ))
                        .or_insert(0) += 1;
                }
                (q, v) => {
                    *top_migration
                        .entry(format!("{q:?} -> {v:?}"))
                        .or_insert(0) += 1;
                }
            }
        }
    }
    lines.push("[7] surface column top non-air block transitions (Top 20 of {})".into());
    lines.extend(top_lines(&top_migration, 20));
    lines.push(format!("  qexed top-Y histogram: {:?}", q_top_y_hist));
    lines.push(format!("  vanilla top-Y histogram: {:?}", v_top_y_hist));

    // 装饰阶段仪表：25 个 origin 的 seed 与 FEATURES 事件
    lines.push("[8] decoration stage instrumentation".into());
    let mut trace_world = World::new(data, &parsed, seed, "normal", "overworld").map_err(|e| e.to_string())?;
    let events = collect_feature_rng_trace(&mut trace_world, CHUNK);
    let center_events: Vec<_> = events.iter().filter(|e| e.center == CHUNK).collect();
    let mut seeds: BTreeMap<(i32, i32), i64> = BTreeMap::new();
    let mut r0 = WorldgenRandom::xoroshiro(0);
    for dx in -2..=2 {
        for dz in -2..=2 {
            let c = (CHUNK.0 + dx, CHUNK.1 + dz);
            let mut r = WorldgenRandom::xoroshiro(0);
            seeds.insert(c, r.set_decoration_seed(seed, c.0 << 4, c.1 << 4));
        }
    }
    let _ = r0.set_decoration_seed(seed, CHUNK.0 << 4, CHUNK.1 << 4);
    lines.push(format!(
        "  total FEATURES events={} center(632,91) events={} placed_true_at_center={}",
        events.len(),
        center_events.len(),
        center_events.iter().filter(|e| e.placed).count()
    ));
    lines.push(format!(
        "  center(632,91) decoration_seed={} (worldgenRandom origin=[{}, {}, {}])",
        seeds[&CHUNK],
        CHUNK.0 << 4,
        MIN_Y,
        CHUNK.1 << 4
    ));
    lines.push(format!(
        "  distinct decoration seeds across 25 origins={} (expected 25)",
        seeds.values().collect::<std::collections::BTreeSet<_>>().len()
    ));
    let dim: &DimensionFeatureData = world
        .features
        .meta
        .dimension_data("minecraft:normal", "minecraft:overworld")
        .expect("overworld dimension feature data");
    lines.push(format!(
        "  dim steps={} possible_biomes={} structure_sets={}",
        dim.steps.len(),
        dim.possible_biomes.len(),
        dim.structure_sets.len()
    ));
    for biome in &biome_palette {
        let mut veg: Vec<String> = Vec::new();
        for (step, ids) in world.features.biome_features().features_for_step(biome, 0).iter().enumerate() {
            let _ = step;
            if is_vegetation_feature(ids) {
                veg.push(ids.clone());
            }
        }
        let mut all_steps_veg = 0usize;
        let mut resolved = 0usize;
        for step in 0..dim.steps.len() {
            for id in world.features.biome_features().features_for_step(biome, step) {
                if is_vegetation_feature(id) {
                    all_steps_veg += 1;
                    if world.features.placed(id).is_some() {
                        resolved += 1;
                    }
                }
            }
        }
        lines.push(format!(
            "  biome={biome} step0_veg_features={} total_veg_features={} resolved_in_registry={}",
            veg.len(),
            all_steps_veg,
            resolved
        ));
        lines.push(format!("    step0_veg={veg:?}"));
    }
    let center_veg: Vec<_> = center_events
        .iter()
        .filter(|e| dim.steps.get(e.step).and_then(|s| s.get(e.index))
            .is_some_and(|id| is_vegetation_feature(id)))
        .collect();
    lines.push(format!(
        "  center(632,91) vegetation FEATURES events={} placed_true={}",
        center_veg.len(),
        center_veg.iter().filter(|e| e.placed).count()
    ));
    for e in center_veg.iter().take(30) {
        let id = dim.steps[e.step][e.index].as_str();
        lines.push(format!(
            "    step={} idx={} {id} placed={} rng_count {}->{} feature_seed={}",
            e.step, e.index, e.placed, e.count_before, e.count_after, e.feature_seed
        ));
    }
    lines.push("=== END CHUNK (632,91) TRUTH DIAGNOSIS ===".into());
    Ok(lines.join("\n"))
}

/// 非 ignored 回归：确认默认种子下装饰阶段确实落块并同步回 `generate_chunks` 返回的 `Chunk`，
/// 且 oracle 的两处真值修正与 JDK 25 / 运行库均齐备。
#[test]
fn decoration_writeback_and_oracle_prerequisites() {
    let source = std::fs::read_to_string(oracle_source()).expect("read oracle source");
    assert!(
        source.contains("args == null || args.length == 0")
            || source.contains("if (args != null && args.length == 0)"),
        "oracle getHeight zero-arg fix missing"
    );
    assert!(
        source.contains("pendingTags.forEach(net.minecraft.core.Registry.PendingTags::apply)"),
        "oracle pending tags fix missing"
    );
    assert!(
        source.contains("generator.createBiomes(noiseResolver, randomState, chunk)"),
        "oracle createBiomes fix missing"
    );
    let libs = runtime_libs_dir();
    assert!(
        libs.join("joined-26.4.1.jar").is_file(),
        "missing vanilla runtime jar: {}",
        libs.display()
    );
    assert!(find_jdk_25().is_some(), "JDK 25 unavailable");

    let data = VanillaData::bundled().expect("bundled vanilla data");
    let parsed = Arc::new(ParsedDensityFunctions::load(&data).expect("density functions"));
    let mut world = World::new(&data, &parsed, DEFAULT_SEED, "normal", "overworld").expect("World::new");
    let terrain = world.generate_chunk(CHUNK.0, CHUNK.1).expect("terrain chunk");
    let full = world.generate_chunks(&[CHUNK]).expect("decorated chunks").remove(0);
    let non_air = |c: &qexed_world::chunk::Chunk| -> usize {
        c.sections
            .iter()
            .flat_map(|s| s.iter())
            .filter(|&&id| !data.blocks.is_air(id))
            .count()
    };
    assert!(
        non_air(&full) > non_air(&terrain),
        "decoration did not write back to returned chunk (632,91): terrain={} full={}",
        non_air(&terrain),
        non_air(&full)
    );
}

/// 当场真值诊断（需要 JDK 25 与 26.4.1 运行库）；报告通过 panic 消息一次性输出。
#[test]
#[ignore = "requires JDK 25 + runtime-libs/26.4.1; run with --ignored -- --nocapture"]
fn chunk_632_91_vanilla_truth_diagnosis() {
    let Some((java, javac)) = find_jdk_25() else {
        panic!("JDK 25 unavailable");
    };
    let libs = runtime_libs_dir();
    assert!(
        libs.join("joined-26.4.1.jar").is_file(),
        "missing vanilla runtime jar: {}",
        libs.display()
    );
    let scratch = std::env::temp_dir().join(format!("qexed-chunk-632-91-diag-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).expect("create scratch dir");
    let cp = prepare_oracle(&java, &javac, &libs, &scratch).expect("prepare oracle");
    let data = VanillaData::bundled().expect("bundled vanilla data");

    let effective_seed = std::env::var("QEXED_WORLD_SEED")
        .ok()
        .and_then(|s| s.trim().parse::<i64>().ok())
        .unwrap_or(DEFAULT_SEED);
    let mut seeds = vec![effective_seed];
    for s in [DEFAULT_SEED, CONTROL_SEED] {
        if !seeds.contains(&s) {
            seeds.push(s);
        }
    }
    let mut report = vec![format!(
        "CHUNK (632,91) diagnosis | effective_seed={effective_seed} | seeds={seeds:?} | \
         java_oracle=VanillaChunkDump.java (copied to {} with both fixes)",
        scratch.display()
    )];
    for seed in seeds {
        match diagnosis_for_seed(&data, &java, &cp, &scratch, seed) {
            Ok(section) => report.push(section),
            Err(e) => report.push(format!("=== seed={seed} FAILED: {e} ===")),
        }
    }
    panic!("{}", report.join("\n\n"));
}
