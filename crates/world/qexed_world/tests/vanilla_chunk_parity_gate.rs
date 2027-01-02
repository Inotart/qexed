//! 原版区块逐方块 / 逐光照验收门禁（真实原版 Java 26.4.1 当场生成真值）。
//!
//! 验收口径：
//! - 每次测试使用 OS 随机生成的 MC seed（禁止固定种子 / 固定哈希指纹）；
//! - 当场调用 `QEXED_VANILLA_CHUNK_ORACLE` 指定的原版 Java 26.4.1 oracle，
//!   以同一 seed / 同一坐标运行原版 `NoiseBasedChunkGenerator` + `LevelLightEngine`，
//!   输出原版 26.4.1 命名区块 NBT（block_states / biomes / Heightmaps / BlockLight / SkyLight）；
//! - Rust 侧用 `qexed_world::chunk::nbt::generate_chunks_with_light`（内部经 `World::generate_chunks`
//!   完整管线生成 5x5 光照 padding 邻域）生成同一区块及光照，以 `chunk_to_nbt_with_light` 序列化，
//!   用 `qexed_nbt` 解析双方 NBT，逐坐标比对 state ID、
//!   逐坐标生物群系、逐列高度图，并逐字节比对 BlockLight / SkyLight；
//! - 场景为创造模式玩家位于原版区块高度上限 +2 以上（y=400 > 319+2）、朝正北（yaw=180）移动时
//!   加载的区块坐标；若设置 `QEXED_VANILLA_CHUNK_LOCATE`，额外比对 `/locate` 找到的结构附近区块。
//!
//! 运行方式（门禁为 `#[ignore]`，需 JDK >= 25 与原版运行库）：
//! ```text
//! set QEXED_VANILLA_CHUNK_ORACLE=<repo>/crates/protocol/qexed_protocol_test/headless_client/src/main/java/qexed/headless/VanillaChunkDump.java
//! set QEXED_VANILLA_CHUNK_LOCATE=minecraft:village   # 可选
//! cargo test -p qexed_world --test vanilla_chunk_parity_gate --ignored -- --nocapture
//! ```
//!
//! 若 JDK 25、joined-26.4.1.jar 或 oracle 不可用，本测试输出 `unverified` 并直接返回：
//! `unverified` 不是通过，不得作为验收证据。

use std::collections::{BTreeMap, HashMap, hash_map::RandomState};
use std::hash::{BuildHasher, Hasher};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use qexed_world::chunk::nbt::{
    decode_chunk_biomes, decode_chunk_blocks, decode_chunk_heightmaps,
};
use qexed_world::data::VanillaData;
use qexed_world::density::ParsedDensityFunctions;
use qexed_world::World;

const PLAY_FLIGHT_Y: i32 = 400; // > 原版 overworld 高度上限 319 + 2
const PLAYER_YAW_NORTH: f32 = 180.0;
const CHUNK_RADIUS_FROM_PLAYER: i32 = 0;

fn report(text: &str) {
    let mut err = std::io::stderr();
    let _ = err.write_all(format!("[vanilla_chunk_parity_gate] {text}\n").as_bytes());
}

/// 环境不满足验收条件时绝不允许测试显示通过，直接以 `unverified` 失败。
fn unverified(reason: &str) -> ! {
    report(&format!("unverified: {reason}"));
    panic!("unverified: {reason}");
}

/// 从 OS 随机源构造 MC seed（RandomState 的密钥由操作系统熵初始化）。
fn os_random_seed() -> i64 {
    let mut h = RandomState::new().build_hasher();
    h.write_u64(std::process::id() as u64);
    h.write_u64(std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0));
    let a = h.finish();
    let b = RandomState::new().build_hasher().finish();
    let c = RandomState::new().build_hasher().finish();
    let seed = (a ^ b.rotate_left(21) ^ c.rotate_left(43)) as i64;
    assert_ne!(seed, 0, "OS random seed must be non-zero");
    seed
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

fn find_java_25_in(bin_dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let exe = if cfg!(windows) { "java.exe" } else { "java" };
    let javac = if cfg!(windows) { "javac.exe" } else { "javac" };
    let java = bin_dir.join(exe);
    let javac_bin = bin_dir.join(javac);
    if !java.is_file() || !javac_bin.is_file() {
        return None;
    }
    let output = Command::new(&java).arg("-version").output().ok()?;
    let text = String::from_utf8_lossy(&output.stderr);
    let quoted = text.split('"').nth(1)?;
    let major: u32 = quoted.split(['.', '-', '+']).next()?.parse().ok()?;
    (major >= 25).then_some((java, javac_bin))
}

fn find_jdk_25() -> Option<(PathBuf, PathBuf)> {
    let mut homes = Vec::new();
    for key in ["QEXED_VANILLA_JAVA_HOME", "QEXED_JAVA_HOME", "JAVA_HOME"] {
        if let Some(home) = std::env::var_os(key) {
            homes.push(PathBuf::from(home));
        }
    }
    if let Some(profile) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        homes.push(PathBuf::from(profile).join(r".jdks\openjdk-25.0.2"));
    }
    homes.push(PathBuf::from(r"D:\bin\store\25"));
    homes.push(PathBuf::from(r"C:\Program Files\jdk"));
    for home in homes {
        if let Some(found) = find_java_25_in(&home.join("bin")) {
            return Some(found);
        }
    }
    None
}

fn classpath_separator() -> &'static str {
    if cfg!(windows) { ";" } else { ":" }
}

fn oracle_classpath(
    oracle: &Path,
    libs: &Path,
    classes_dir: &Path,
    javac: &Path,
) -> Result<String, String> {
    let joined = libs.join("joined-26.4.1.jar");
    if !joined.is_file() {
        return Err(format!("missing vanilla jar: {}", joined.display()));
    }
    let mut parts = vec![libs.join("*").to_string_lossy().into_owned()];
    if oracle.extension().and_then(|e| e.to_str()) == Some("java") {
        std::fs::create_dir_all(classes_dir)
            .map_err(|e| format!("create oracle classes dir: {e}"))?;
        let mut cp = vec![libs.join("*").to_string_lossy().into_owned()];
        if let Some(existing) = std::env::var_os("CLASSPATH") {
            cp.push(PathBuf::from(existing).to_string_lossy().into_owned());
        }
        let output = Command::new(javac)
            .arg("-nowarn")
            .arg("-cp")
            .arg(cp.join(classpath_separator()))
            .arg("-d")
            .arg(classes_dir)
            .arg(oracle)
            .output()
            .map_err(|e| format!("run javac: {e}"))?;
        if !output.status.success() {
            return Err(format!(
                "javac oracle failed:\n{}",
                String::from_utf8_lossy(&output.stderr)
            ));
        }
        parts.insert(0, classes_dir.to_string_lossy().into_owned());
    } else if oracle.extension().and_then(|e| e.to_str()) == Some("jar") {
        parts.insert(0, oracle.to_string_lossy().into_owned());
    } else {
        return Err(format!(
            "QEXED_VANILLA_CHUNK_ORACLE must point to a .java or .jar: {}",
            oracle.display()
        ));
    }
    Ok(parts.join(classpath_separator()))
}

/// 调用原版 Java oracle，返回 stdout 文本。
fn run_oracle(
    java: &Path,
    classpath: &str,
    seed: i64,
    cx: i32,
    cz: i32,
    out_nbt: &Path,
    locate_struct: Option<&str>,
) -> Result<String, String> {
    let mut cmd = Command::new(java);
    cmd.arg("-cp")
        .arg(classpath)
        .arg("qexed.headless.VanillaChunkDump")
        .arg(seed.to_string())
        .arg(cx.to_string())
        .arg(cz.to_string())
        .arg(out_nbt);
    if let Some(structure) = locate_struct {
        cmd.arg(structure);
    }
    let output = cmd.output().map_err(|e| format!("run vanilla oracle: {e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    if !output.status.success() {
        return Err(format!(
            "vanilla oracle exited {}:\nSTDOUT:\n{stdout}\nSTDERR:\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(stdout)
}

fn read_nbt(path: &Path) -> Result<TagAlias, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    qexed_nbt::named::from_slice(&bytes)
        .map(|(_, tag)| tag)
        .map_err(|e| format!("parse NBT {}: {e}", path.display()))
}

type TagAlias = qexed_nbt::Tag;

fn sections_by_y(tag: &TagAlias) -> Result<std::collections::BTreeMap<i32, &std::collections::HashMap<String, TagAlias>>, String> {
    let TagAlias::Compound(root) = tag else {
        return Err("chunk NBT root is not compound".into());
    };
    let Some(TagAlias::List(_, sections)) = root.get("sections") else {
        return Err("chunk NBT missing sections".into());
    };
    let mut out = std::collections::BTreeMap::new();
    for sec in sections.iter() {
        let TagAlias::Compound(map) = sec else { continue };
        let sy = match map.get("Y") {
            Some(TagAlias::Byte(v)) => *v as i32,
            Some(TagAlias::Int(v)) => *v,
            _ => continue,
        };
        out.insert(sy, map.as_ref());
    }
    Ok(out)
}

fn light_bytes(sec: &std::collections::HashMap<String, TagAlias>, key: &str) -> Option<Vec<u8>> {
    match sec.get(key) {
        Some(TagAlias::ByteArray(bytes)) => Some(bytes.iter().map(|&b| b as u8).collect()),
        _ => None,
    }
}

/// 方块状态可读标签（`minecraft:stone[a=x,b=y]`，属性排序以保证诊断输出稳定）。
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

fn tag_i32(tag: &TagAlias, key: &str) -> Option<i32> {
    let TagAlias::Compound(map) = tag else {
        return None;
    };
    match map.get(key) {
        Some(TagAlias::Int(v)) => Some(*v),
        Some(TagAlias::Byte(v)) => Some(*v as i32),
        Some(TagAlias::Long(v)) => i32::try_from(*v).ok(),
        _ => None,
    }
}

/// 按频次降序（同频次按键升序）输出 Top N 统计行。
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

/// 按 vanilla 基名猜测可能涉及的特征族，仅用于失败诊断提示，不作为结论。
fn feature_family(base_name: &str) -> &'static str {
    let base = base_name.rsplit_once(':').map(|(_, b)| b).unwrap_or(base_name);
    if base.contains("bedrock") {
        "基岩层 (bedrock)"
    } else if base.ends_with("_ore") || base.contains("_ore_") || base.contains("debris") {
        "矿脉 (*_ore / ancient_debris)"
    } else if base.starts_with("deepslate")
        || base.starts_with("cobbled_deepslate")
        || base.starts_with("tuff")
        || base.contains("deepslate")
        || matches!(base, "stone" | "andesite" | "diorite" | "granite" | "calcite" | "dripstone_block")
    {
        "地下/深层材质规则 (deepslate / tuff / stone)"
    } else if base.contains("_log")
        || base.contains("_wood")
        || base.contains("_leaves")
        || base.contains("_sapling")
        || base.contains("mushroom_block")
    {
        "树/装饰 (*_log / *_wood / *_leaves)"
    } else if base.contains("water") || base.contains("lava") || base.contains("ice") || base.contains("snow") {
        "流体/水体/冰雪层"
    } else if base.contains("grass")
        || base.contains("flower")
        || base.contains("fern")
        || base.contains("vine")
        || base.contains("mushroom")
        || base.contains("sculk")
    {
        "地表装饰/植被 (grass / flower / vine / sculk)"
    } else {
        "其他（需人工确认）"
    }
}

/// 按特征族聚合「(族, 基名) -> 数量」，按族总量降序输出，仅作诊断提示。
fn family_hint_lines(counts: BTreeMap<(&'static str, String), usize>) -> Vec<String> {
    let mut families: BTreeMap<&'static str, Vec<(String, usize)>> = BTreeMap::new();
    for ((family, base), count) in counts {
        families.entry(family).or_default().push((base, count));
    }
    let mut families: Vec<(&'static str, Vec<(String, usize)>, usize)> = families
        .into_iter()
        .map(|(family, mut bases)| {
            bases.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            let total: usize = bases.iter().map(|(_, c)| *c).sum();
            (family, bases, total)
        })
        .collect();
    families.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(b.0)));
    let mut lines = Vec::new();
    for (family, bases, total) in families {
        lines.push(format!("  {family} (mismatches={total}):"));
        for (base, count) in bases.into_iter().take(8) {
            lines.push(format!("    {base}: {count}"));
        }
    }
    lines
}

struct LightDiff<'a> {
    label: &'a str,
    mismatches: usize,
    compared_sections: usize,
    compared_bytes: usize,
    samples: Vec<String>,
}

/// 逐字节比较光照，统计全部不一致的 nibble 并输出前 10 个 nibble 坐标与两侧光级。
fn compare_light<'a>(
    label: &'a str,
    ours_sections: &BTreeMap<i32, &HashMap<String, TagAlias>>,
    vanilla_sections: &BTreeMap<i32, &HashMap<String, TagAlias>>,
    cx: i32,
    cz: i32,
) -> Result<LightDiff<'a>, String> {
    let mut diff = LightDiff {
        label,
        mismatches: 0,
        compared_sections: 0,
        compared_bytes: 0,
        samples: Vec::new(),
    };
    for (sy, vanilla_sec) in vanilla_sections {
        let v_bytes = match light_bytes(vanilla_sec, label) {
            Some(b) => b,
            None => continue,
        };
        let o_bytes = ours_sections
            .get(sy)
            .and_then(|s| light_bytes(s, label))
            .ok_or_else(|| {
                format!("missing {label} in qexed chunk section Y={sy} (vanilla has {} bytes)", v_bytes.len())
            })?;
        if o_bytes.len() != v_bytes.len() {
            return Err(format!(
                "{label} section Y={sy} byte length mismatch: qexed={} vanilla={}",
                o_bytes.len(),
                v_bytes.len()
            ));
        }
        diff.compared_sections += 1;
        diff.compared_bytes += v_bytes.len();
        for (i, (&o, &v)) in o_bytes.iter().zip(v_bytes.iter()).enumerate() {
            if o == v {
                continue;
            }
            // DataLayer 每字节两个 nibble，索引按 (local_y << 8) | (local_z << 4) | local_x。
            let nibble_index = i * 2;
            for half in 0..2 {
                let ni = nibble_index + half;
                let ov = if half == 0 { o & 0x0f } else { (o >> 4) & 0x0f };
                let vv = if half == 0 { v & 0x0f } else { (v >> 4) & 0x0f };
                if ov != vv {
                    diff.mismatches += 1;
                    if diff.samples.len() < 10 {
                        let ly = (ni >> 8) & 15;
                        let lz = (ni >> 4) & 15;
                        let lx = ni & 15;
                        diff.samples.push(format!(
                            "      section Y={sy} local=({lx},{ly},{lz}) world=({},{},{}) \
                             byte={i} nibble={ni}: qexed={ov} vanilla={vv}",
                            cx * 16 + lx as i32,
                            (sy << 4) + ly as i32,
                            cz * 16 + lz as i32
                        ));
                    }
                }
            }
        }
    }
    report(&format!(
        "compared {label}: {} sections, {} bytes, {} nibble mismatches",
        diff.compared_sections, diff.compared_bytes, diff.mismatches
    ));
    Ok(diff)
}

/// 逐坐标比对 state ID、生物群系、高度图与逐字节光照；失败时一次性返回结构化差异报告。
fn compare_chunks(
    data: &VanillaData,
    ours: &TagAlias,
    vanilla: &TagAlias,
    min_y: i32,
    height: i32,
    seed: i64,
    context: &str,
) -> Result<(), String> {
    let root_o = match ours {
        TagAlias::Compound(m) => m,
        _ => return Err("qexed NBT root is not compound".into()),
    };
    let root_v = match vanilla {
        TagAlias::Compound(m) => m,
        _ => return Err("vanilla NBT root is not compound".into()),
    };
    for key in ["xPos", "zPos", "yPos"] {
        if root_o.get(key) != root_v.get(key) {
            return Err(format!("{context}: chunk coordinate tag {key} mismatch"));
        }
    }
    let cx = tag_i32(ours, "xPos").unwrap_or(0);
    let cz = tag_i32(ours, "zPos").unwrap_or(0);
    let cy = tag_i32(ours, "yPos").unwrap_or(min_y >> 4);

    let blocks_o = decode_chunk_blocks(data, ours, min_y, height)
        .map_err(|e| format!("{context}: decode qexed blocks: {e}"))?;
    let blocks_v = decode_chunk_blocks(data, vanilla, min_y, height)
        .map_err(|e| format!("{context}: decode vanilla blocks: {e}"))?;
    if blocks_o.len() != blocks_v.len() {
        return Err(format!("{context}: block array length mismatch"));
    }

    let mut block_mismatches = 0usize;
    let mut q_non_air = 0usize;
    let mut v_non_air = 0usize;
    let mut q_base_present: BTreeMap<String, usize> = BTreeMap::new();
    let mut v_base_present: BTreeMap<String, usize> = BTreeMap::new();
    let mut migration: BTreeMap<String, usize> = BTreeMap::new();
    let mut q_state_freq: BTreeMap<String, usize> = BTreeMap::new();
    let mut v_state_freq: BTreeMap<String, usize> = BTreeMap::new();
    let mut y_mismatches: BTreeMap<i32, usize> = BTreeMap::new();
    let mut v_family_base: BTreeMap<(&'static str, String), usize> = BTreeMap::new();
    let mut q_family_base: BTreeMap<(&'static str, String), usize> = BTreeMap::new();
    let mut block_samples: Vec<String> = Vec::new();
    for (idx, (&o, &v)) in blocks_o.iter().zip(blocks_v.iter()).enumerate() {
        let o_label = state_label(data, o);
        let v_label = state_label(data, v);
        let o_base = data.blocks.name(o);
        let v_base = data.blocks.name(v);
        *q_base_present.entry(o_base.to_string()).or_insert(0) += 1;
        *v_base_present.entry(v_base.to_string()).or_insert(0) += 1;
        if !data.blocks.is_air(o) {
            q_non_air += 1;
        }
        if !data.blocks.is_air(v) {
            v_non_air += 1;
        }
        if o != v {
            block_mismatches += 1;
            let local = idx % 256;
            let x = local % 16;
            let z = local / 16;
            let y = min_y + (idx / 256) as i32;
            *y_mismatches.entry(y).or_insert(0) += 1;
            *migration.entry(format!("{o_base} -> {v_base}")).or_insert(0) += 1;
            *q_state_freq.entry(o_label.clone()).or_insert(0) += 1;
            *v_state_freq.entry(v_label.clone()).or_insert(0) += 1;
            if block_samples.len() < 30 {
                block_samples.push(format!("    ({x},{y},{z}) qexed={o_label} vanilla={v_label}"));
            }
            if !data.blocks.is_air(v) {
                *v_family_base
                    .entry((feature_family(v_base), v_base.to_string()))
                    .or_insert(0) += 1;
            }
            if !data.blocks.is_air(o) {
                *q_family_base
                    .entry((feature_family(o_base), o_base.to_string()))
                    .or_insert(0) += 1;
            }
        }
    }

    let biomes_o = decode_chunk_biomes(ours, min_y, height)
        .map_err(|e| format!("{context}: decode qexed biomes: {e}"))?;
    let biomes_v = decode_chunk_biomes(vanilla, min_y, height)
        .map_err(|e| format!("{context}: decode vanilla biomes: {e}"))?;
    let mut biome_mismatches = 0usize;
    let mut biome_samples: Vec<String> = Vec::new();
    let mut biome_migration: BTreeMap<String, usize> = BTreeMap::new();
    for (idx, (o, v)) in biomes_o.iter().zip(biomes_v.iter()).enumerate() {
        if o != v {
            biome_mismatches += 1;
            if biome_samples.len() < 20 {
                let local = idx % 256;
                let x = local % 16;
                let z = local / 16;
                let y = min_y + (idx / 256) as i32;
                biome_samples.push(format!("    ({x},{y},{z}) qexed={o} vanilla={v}"));
            }
            *biome_migration.entry(format!("{o} -> {v}")).or_insert(0) += 1;
        }
    }

    let hm_o = decode_chunk_heightmaps(ours, height)
        .map_err(|e| format!("{context}: decode qexed heightmaps: {e}"))?;
    let hm_v = decode_chunk_heightmaps(vanilla, height)
        .map_err(|e| format!("{context}: decode vanilla heightmaps: {e}"))?;
    let mut heightmap_mismatches = Vec::new();
    let mut heightmap_column_mismatches = 0usize;
    let mut heightmap_details: Vec<String> = Vec::new();
    for name in [
        "WORLD_SURFACE",
        "OCEAN_FLOOR",
        "MOTION_BLOCKING",
        "MOTION_BLOCKING_NO_LEAVES",
    ] {
        let o = hm_o.get(name).ok_or_else(|| format!("{context}: missing heightmap {name} in qexed"))?;
        let v = hm_v.get(name).ok_or_else(|| format!("{context}: missing heightmap {name} in vanilla"))?;
        let mut diffs = 0usize;
        let mut samples: Vec<String> = Vec::new();
        for (idx, (&ov, &vv)) in o.iter().zip(v.iter()).enumerate() {
            if ov != vv {
                diffs += 1;
                if samples.len() < 10 {
                    let x = idx % 16;
                    let z = idx / 16;
                    samples.push(format!(
                        "      ({x},{z}) qexed={ov}(world_y={}) vanilla={vv}(world_y={})",
                        min_y + ov as i32,
                        min_y + vv as i32
                    ));
                }
            }
        }
        if diffs > 0 {
            heightmap_column_mismatches += diffs;
            heightmap_mismatches.push(format!("{name}({diffs}/256 cols)"));
            heightmap_details.push(format!("    {name}: differing_columns={diffs}/256, first samples:"));
            heightmap_details.extend(samples);
        }
    }

    let sec_o = sections_by_y(ours).map_err(|e| format!("{context}: {e}"))?;
    let sec_v = sections_by_y(vanilla).map_err(|e| format!("{context}: {e}"))?;
    let block_light = compare_light("BlockLight", &sec_o, &sec_v, cx, cz);
    let sky_light = compare_light("SkyLight", &sec_o, &sec_v, cx, cz);

    let light_total = |res: &Result<LightDiff<'_>, String>| match res {
        Ok(d) => d.mismatches,
        Err(_) => 0,
    };
    let bl_nibbles = light_total(&block_light);
    let sl_nibbles = light_total(&sky_light);
    let total_diffs = block_mismatches
        + biome_mismatches
        + heightmap_column_mismatches
        + bl_nibbles
        + sl_nibbles;
    let has_structural_light_err = block_light.is_err() || sky_light.is_err();

    if total_diffs == 0 && !has_structural_light_err {
        return Ok(());
    }

    let mut lines = Vec::new();
    lines.push("=== VANILLA CHUNK PARITY DIFF DIAGNOSTIC REPORT ===".to_string());
    lines.push("[0] summary".to_string());
    lines.push(format!(
        "  context={context} seed={seed} chunk=({cx},{cz}) section_y={cy} y_range=[{min_y}, {})",
        min_y + height
    ));
    lines.push(format!(
        "  sections: qexed={} vanilla={}",
        sec_o.len(),
        sec_v.len()
    ));
    lines.push(format!(
        "  total_blocks: qexed={} vanilla={} (non_air qexed={q_non_air} vanilla={v_non_air})",
        blocks_o.len(),
        blocks_v.len()
    ));
    lines.push(format!(
        "  total_differences={total_diffs} blocks={block_mismatches} biomes={biome_mismatches} \
         heightmap_columns={heightmap_column_mismatches} BlockLight_nibbles={bl_nibbles} \
         SkyLight_nibbles={sl_nibbles}"
    ));

    lines.push(format!(
        "[1] block migration matrix by base name (qexed -> vanilla), Top 20 of {} pairs:",
        migration.len()
    ));
    lines.extend(top_lines(&migration, 20));
    lines.push("[1b] differing-position state frequency, qexed side (Top 12):".to_string());
    lines.extend(top_lines(&q_state_freq, 12));
    lines.push("[1c] differing-position state frequency, vanilla side (Top 12):".to_string());
    lines.extend(top_lines(&v_state_freq, 12));
    let vanilla_absent: BTreeMap<String, usize> = v_base_present
        .iter()
        .filter(|(k, _)| !q_base_present.contains_key(*k))
        .map(|(k, &v)| (k.clone(), v))
        .collect();
    lines.push(format!(
        "[1d] vanilla base names entirely absent in qexed (by vanilla count, Top 20 of {}):",
        vanilla_absent.len()
    ));
    lines.extend(top_lines(&vanilla_absent, 20));
    let qexed_extra: BTreeMap<String, usize> = q_base_present
        .iter()
        .filter(|(k, _)| !v_base_present.contains_key(*k))
        .map(|(k, &v)| (k.clone(), v))
        .collect();
    lines.push(format!(
        "[1e] qexed base names entirely absent in vanilla (by qexed count, Top 20 of {}):",
        qexed_extra.len()
    ));
    lines.extend(top_lines(&qexed_extra, 20));

    lines.push(format!(
        "[2] block mismatches by Y layer (non-zero layers={}, ascending Y, up to 60):",
        y_mismatches.len()
    ));
    let mut y_top: Vec<(i32, usize)> = y_mismatches.iter().map(|(&y, &c)| (y, c)).collect();
    y_top.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    lines.push(format!(
        "  top Y layers by count: {}",
        y_top
            .iter()
            .take(10)
            .map(|(y, c)| format!("y={y}:{c}"))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    for (y_shown, (&y, &c)) in y_mismatches.iter().enumerate() {
        if y_shown >= 60 {
            lines.push(format!("    ... ({} more Y layers)", y_mismatches.len() - y_shown));
            break;
        }
        lines.push(format!("    y={y}: {c}"));
    }

    lines.push(format!("[3] first {} differing block coordinates:", block_samples.len()));
    lines.extend(block_samples);

    lines.push("[4] light nibble mismatches (first 10 samples per layer):".to_string());
    for (res, label) in [(&block_light, "BlockLight"), (&sky_light, "SkyLight")] {
        match res {
            Ok(d) => {
                lines.push(format!(
                    "  {}: total={} compared_sections={} compared_bytes={}",
                    d.label, d.mismatches, d.compared_sections, d.compared_bytes
                ));
                lines.extend(d.samples.iter().cloned());
            }
            Err(e) => lines.push(format!("  {label} structural error: {e}")),
        }
    }

    lines.push(format!("[5] biome mismatches (total={biome_mismatches}, first {}):", biome_samples.len()));
    lines.push("  top biome migration (Top 10):".to_string());
    lines.extend(top_lines(&biome_migration, 10));
    lines.extend(biome_samples);
    lines.push(format!(
        "[5b] heightmap differences (total differing columns={heightmap_column_mismatches}, mismatched={:?}):",
        heightmap_mismatches
    ));
    lines.extend(heightmap_details);

    lines.push("[6] suspected missing feature families by vanilla state name (heuristic hints only, NOT conclusions):".to_string());
    lines.extend(family_hint_lines(v_family_base));
    lines.push("[6b] qexed-side feature families at differing positions (heuristic hints only, NOT conclusions):".to_string());
    lines.extend(family_hint_lines(q_family_base));
    lines.push("=== END DIFF DIAGNOSTIC REPORT ===".to_string());
    Err(lines.join("\n"))
}

#[test]
#[ignore = "requires QEXED_VANILLA_CHUNK_ORACLE + JDK 25 + joined-26.4.1.jar; run with --ignored -- --nocapture"]
fn vanilla_chunk_block_and_light_parity_gate() {
    let _ = (PLAY_FLIGHT_Y, PLAYER_YAW_NORTH, CHUNK_RADIUS_FROM_PLAYER);
    let oracle = match std::env::var_os("QEXED_VANILLA_CHUNK_ORACLE") {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => unverified("QEXED_VANILLA_CHUNK_ORACLE is not set (point to VanillaChunkDump.java or its jar)"),
    };
    let Some((java, javac)) = find_jdk_25() else {
        unverified("JDK >= 25 (java + javac) is unavailable");
    };
    let libs = runtime_libs_dir();
    if !libs.join("joined-26.4.1.jar").is_file() {
        unverified(&format!("joined-26.4.1.jar unavailable at {}", libs.display()));
    }
    let tmp = std::env::temp_dir().join(format!("qexed-vanilla-parity-{}", std::process::id()));
    if let Err(e) = std::fs::create_dir_all(&tmp) {
        unverified(&format!("cannot create temp dir {}: {e}", tmp.display()));
    }
    let classpath = match oracle_classpath(&oracle, &libs, &tmp.join("classes"), &javac) {
        Ok(cp) => cp,
        Err(e) => unverified(&format!("cannot compile/locate oracle: {e}")),
    };

    // 默认使用 OS 随机 seed 与飞行路径随机坐标；仅在显式设置全部三个诊断变量时
    // 固定为指定 seed / 坐标以复现根因，判定口径不变。
    let fixed = (
        std::env::var("QEXED_VANILLA_CHUNK_SEED").ok(),
        std::env::var("QEXED_VANILLA_CHUNK_CX").ok(),
        std::env::var("QEXED_VANILLA_CHUNK_CZ").ok(),
    );
    let (seed, cx, cz) = match fixed {
        (Some(s), Some(x), Some(z)) => (
            s.parse::<i64>().expect("QEXED_VANILLA_CHUNK_SEED"),
            x.parse::<i32>().expect("QEXED_VANILLA_CHUNK_CX"),
            z.parse::<i32>().expect("QEXED_VANILLA_CHUNK_CZ"),
        ),
        _ => {
            let seed = os_random_seed();
            // 玩家创造模式位于 y=400、朝正北（yaw=180）飞行，取移动路径上随机区块。
            let mut rng = RandomState::new().build_hasher();
            rng.write_i64(seed);
            let spread = (rng.finish() % 400_000) as i32 - 200_000;
            let cx = spread;
            let cz = -(PLAY_FLIGHT_Y / 16) - 1 - (rng.finish() % 64) as i32; // 正北方向（yaw=180 → -Z）
            (seed, cx, cz)
        }
    };
    let vanilla_nbt = tmp.join(format!("vanilla_{seed}_{cx}_{cz}.nbt"));
    let locate_struct = std::env::var("QEXED_VANILLA_CHUNK_LOCATE").ok().filter(|s| !s.is_empty());

    let stdout = match run_oracle(
        &java,
        &classpath,
        seed,
        cx,
        cz,
        &vanilla_nbt,
        locate_struct.as_deref(),
    ) {
        Ok(out) => out,
        Err(e) => unverified(&format!("vanilla oracle failed: {e}")),
    };
    report(&format!("OS-random seed={seed}, chunk=({cx},{cz}), player_y={PLAY_FLIGHT_Y}, yaw={PLAYER_YAW_NORTH}"));
    if let Some(line) = stdout.lines().find(|l| l.contains("QEXED_ORACLE_LOCATE:")) {
        report(line);
    }

    let data = Arc::new(VanillaData::bundled().expect("bundled vanilla data"));
    let parsed = Arc::new(ParsedDensityFunctions::load(&data).expect("parsed density functions"));
    let mut world = World::new(&data, &parsed, seed, "normal", "overworld").expect("World::new");

    let mut check_target = |target_cx: i32, target_cz: i32, vanilla_path: &Path, label: &str| {
        // generate_chunks_with_light 内部通过 generate_chunks 生成目标及其 5x5 光照 padding 邻域，
        // 完成特征装饰后按 LevelLightEngine padding 计算 BlockLight / SkyLight。
        let mut chunks = qexed_world::chunk::nbt::generate_chunks_with_light(
            &mut world, &[(target_cx, target_cz)]
        ).expect("qexed_world generate_chunks_with_light");
        let (chunk, light) = chunks.remove(0);
        let ours = qexed_world::chunk::nbt::chunk_to_nbt_with_light(&data, &chunk, &light);
        let ours_bytes = qexed_nbt::to_vec_canonical("", &ours).expect("encode qexed chunk NBT");
        let ours_tag = qexed_nbt::named::from_slice(&ours_bytes).expect("decode qexed chunk NBT").1;
        let vanilla_tag = read_nbt(vanilla_path).expect("read vanilla chunk NBT");
        compare_chunks(&data, &ours_tag, &vanilla_tag, chunk.min_y, chunk.height, seed, label)
    };

    if let Err(e) = check_target(cx, cz, &vanilla_nbt, &format!("chunk ({cx},{cz})")) {
        panic!("vanilla chunk parity failed:\n{e}");
    }
    report(&format!("PASS: chunk ({cx},{cz}) block states, biomes, heightmaps, BlockLight and SkyLight are byte-identical to vanilla 26.4.1"));

    if locate_struct.is_some() {
        let locate_line = stdout
            .lines()
            .find(|l| l.contains("QEXED_ORACLE_LOCATE:{"))
            .expect("oracle must print QEXED_ORACLE_LOCATE JSON");
        let json = &locate_line[locate_line.find("QEXED_ORACLE_LOCATE:").unwrap() + "QEXED_ORACLE_LOCATE:".len()..];
        let locate_cx = json.split("\"cx\":").nth(1).and_then(|s| s.split([',', '}']).next())
            .and_then(|s| s.trim().parse::<i32>().ok()).expect("locate cx");
        let locate_cz = json.split("\"cz\":").nth(1).and_then(|s| s.split([',', '}']).next())
            .and_then(|s| s.trim().parse::<i32>().ok()).expect("locate cz");
        let locate_nbt = PathBuf::from(format!("{}.locate.nbt", vanilla_nbt.display()));
        if !locate_nbt.is_file() {
            unverified(&format!("/locate returned no structure for {}", locate_struct.unwrap_or_default()));
        }
        if let Err(e) = check_target(locate_cx, locate_cz, &locate_nbt,
                &format!("/locate chunk ({locate_cx},{locate_cz})")) {
            panic!("vanilla /locate structure parity failed:\n{e}");
        }
        report(&format!("PASS: /locate chunk ({locate_cx},{locate_cz}) matches vanilla 26.4.1"));
    }
}
