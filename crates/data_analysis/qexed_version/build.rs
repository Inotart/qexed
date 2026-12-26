use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::PathBuf;

use serde_json::Value;

/// 把 "26.4" / "1.21.11" / "v26_1_0" 统一解析为 (major, minor, patch)
fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let t = s.trim().trim_start_matches(|c| c == 'v' || c == 'V');
    if t.is_empty() {
        return None;
    }
    let mut parts = t.split(|c| c == '.' || c == '_');
    let a = parts.next()?.parse::<u32>().ok()?;
    let b = match parts.next() {
        Some(p) => p.parse::<u32>().ok()?,
        None => 0,
    };
    let c = match parts.next() {
        Some(p) => p.parse::<u32>().ok()?,
        None => 0,
    };
    if parts.next().is_some() {
        return None;
    }
    Some((a, b, c))
}

fn as_u32(v: &Value) -> Option<u32> {
    v.as_u64().and_then(|n| u32::try_from(n).ok())
}

/// 判断是否为正式版：排除 snapshot / pre / rc 等开发版本。
/// 正式版形如 "26.4.1" / "1.21.11"，区间如 "26.1-26.1.2"（连字符是范围符，非开发标记）。
fn is_release_version(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    const DEV_MARKERS: &[&str] = &[
        "snapshot", "pre", "rc", "alpha", "beta", "preview", "dev", "nightly", "experimental",
    ];
    !DEV_MARKERS.iter().any(|m| lower.contains(m))
}

fn rerun_if_changed(path: impl std::fmt::Display) {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "cargo:rerun-if-changed={path}");
}

fn main() {
    rerun_if_changed("build.rs");
    rerun_if_changed("version.json");

    let manifest_dir = PathBuf::from(
        env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR must be set"),
    );
    let data_path = manifest_dir.join("version.json");
    let text = fs::read_to_string(&data_path)
        .unwrap_or_else(|e| panic!("cannot read {}: {}", data_path.display(), e));
    let json: Value =
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("invalid version.json: {}", e));

    // game-protocol-version: 具体版本（"x.y" / "x.y.z"） -> 协议号
    let game_arr = json
        .get("game-protocol-version")
        .and_then(Value::as_array)
        .expect("game-protocol-version must be an array");
    let mut patches: BTreeSet<(u32, u32, u32)> = BTreeSet::new();
    let mut minors: BTreeSet<(u32, u32)> = BTreeSet::new();
    let mut g2p: BTreeMap<String, u32> = BTreeMap::new();
    for entry in game_arr {
        let pair = entry.as_array().expect("entry must be an array");
        let g = pair
            .get(0)
            .and_then(Value::as_str)
            .expect("version must be a string");
        if !is_release_version(g) {
            continue; // 排除 snapshot / pre / rc 等开发版本
        }
        let p = pair.get(1).and_then(as_u32).expect("protocol must be u32");
        let t = parse_version(g).unwrap_or_else(|| panic!("bad version string: {}", g));
        patches.insert(t);
        minors.insert((t.0, t.1));
        let norm = format!("{}.{}.{}", t.0, t.1, t.2);
        if let Some(old) = g2p.insert(norm.clone(), p) {
            if old != p {
                panic!("conflict: {} maps to {} and {}", norm, old, p);
            }
        }
    }

    // protocol-game-version: 协议号 -> 版本字符串（原样，可能含区间如 "26.1-26.1.2"）
    let proto_arr = json
        .get("protocol-game-version")
        .and_then(Value::as_array)
        .expect("protocol-game-version must be an array");
    let mut p2g: Vec<(u32, String)> = Vec::new();
    for entry in proto_arr {
        let pair = entry.as_array().expect("entry must be an array");
        let p = pair.get(0).and_then(as_u32).expect("protocol must be u32");
        let g = pair
            .get(1)
            .and_then(Value::as_str)
            .expect("version must be a string")
            .to_string();
        if !is_release_version(&g) {
            continue; // 排除开发版本所在的协议映射
        }
        p2g.push((p, g));
    }

    // "最新正式版"：以 last-version 为准，并用 game-protocol-version 的语义最大值交叉校验
    let last_version = json
        .get("last-version")
        .and_then(Value::as_str)
        .expect("last-version must be a string");
    assert!(
        is_release_version(last_version),
        "last-version must be a release version"
    );
    let last_trip = parse_version(last_version)
        .unwrap_or_else(|| panic!("bad last-version: {}", last_version));
    let max_trip = patches
        .iter()
        .next_back()
        .copied()
        .expect("game-protocol-version must contain at least one release version");
    assert_eq!(
        last_trip, max_trip,
        "last-version ({}) != max semantic release version ({}.{}.{})",
        last_version, max_trip.0, max_trip.1, max_trip.2
    );
    let latest_release_lit = format!(
        "{:?}",
        format!("{}.{}.{}", last_trip.0, last_trip.1, last_trip.2)
    );

    let patches_lit = patches
        .iter()
        .map(|t| format!("{:?}", format!("{}.{}.{}", t.0, t.1, t.2)))
        .collect::<Vec<_>>()
        .join(", ");
    let minors_lit = minors
        .iter()
        .map(|t| format!("{:?}", format!("{}.{}", t.0, t.1)))
        .collect::<Vec<_>>()
        .join(", ");
    let g2p_lit = g2p
        .iter()
        .map(|(g, p)| format!("({:?}, {})", g, p))
        .collect::<Vec<_>>()
        .join(", ");
    let p2g_lit = p2g
        .iter()
        .map(|(p, g)| format!("({}, {:?})", p, g))
        .collect::<Vec<_>>()
        .join(", ");

    let mut out = String::new();
    out.push_str("// 由 build.rs 从 version.json 自动生成，请勿手工编辑。\n\n");
    out.push_str(&format!(
        "pub static ALL_PATCH_VERSIONS: &[&str] = &[{}];\n",
        patches_lit
    ));
    out.push_str(&format!(
        "pub static ALL_MINOR_VERSIONS: &[&str] = &[{}];\n",
        minors_lit
    ));
    out.push_str(&format!(
        "pub static GAME_TO_PROTOCOL: &[(&str, u32)] = &[{}];\n",
        g2p_lit
    ));
    out.push_str(&format!(
        "pub static PROTOCOL_TO_GAME: &[(u32, &str)] = &[{}];\n",
        p2g_lit
    ));
    out.push_str(&format!(
        "pub static LATEST_RELEASE_VERSION: &str = {};\n",
        latest_release_lit
    ));
    out.push('\n');
    out.push_str(LOGIC);

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR must be set"));
    let out_path = out_dir.join("qexed_version_generated.rs");
    fs::write(&out_path, out)
        .unwrap_or_else(|e| panic!("cannot write {}: {}", out_path.display(), e));
}

/// 查询逻辑模板，由 build.rs 原样写入生成文件（数据来自 JSON，逻辑固定）。
const LOGIC: &str = r#"
// ---------- 版本解析与规范化 ----------

/// 解析 "26.4" / "1.21.11" / "v26_1_0"，返回 (x, y, z) 与原始段数
fn parse_version(s: &str) -> Option<((u32, u32, u32), usize)> {
    let t = s.trim().trim_start_matches(|c| c == 'v' || c == 'V');
    if t.is_empty() {
        return None;
    }
    let mut parts = t.split(|c| c == '.' || c == '_');
    let a = parts.next()?.parse::<u32>().ok()?;
    let mut b = 0u32;
    let mut c = 0u32;
    let mut n = 1usize;
    if let Some(p) = parts.next() {
        b = p.parse::<u32>().ok()?;
        n = 2;
    }
    if let Some(p) = parts.next() {
        c = p.parse::<u32>().ok()?;
        n = 3;
    }
    if parts.next().is_some() {
        return None;
    }
    Some(((a, b, c), n))
}

fn triplet(s: &str) -> Option<(u32, u32, u32)> {
    parse_version(s).map(|(t, _)| t)
}

/// 规则1：统一规范化为 x.y.z
pub fn normalize_version(s: &str) -> Option<String> {
    let (t, _) = parse_version(s)?;
    Some(format!("{}.{}.{}", t.0, t.1, t.2))
}

fn encode(t: (u32, u32, u32)) -> u64 {
    t.0 as u64 * 1_000_000_000 + t.1 as u64 * 1_000_000 + t.2 as u64
}

// ---------- 规则2：x.y -> 该 minor 下所有存在的 patch（x.y.z） ----------

pub fn patch_versions_of_minor(minor: &str) -> Vec<&'static str> {
    let Some((m, _)) = parse_version(minor) else {
        return Vec::new();
    };
    ALL_PATCH_VERSIONS
        .iter()
        .copied()
        .filter(|v| triplet(*v).map(|t| (t.0, t.1) == (m.0, m.1)).unwrap_or(false))
        .collect()
}

// ---------- 规则3：x -> 该 major 下所有存在的 minor（x.y） ----------

pub fn minor_versions_of_major(major: &str) -> Vec<&'static str> {
    let t = major.trim().trim_start_matches(|c| c == 'v' || c == 'V');
    let Ok(m) = t.parse::<u32>() else {
        return Vec::new();
    };
    ALL_MINOR_VERSIONS
        .iter()
        .copied()
        .filter(|v| v.split('.').next().and_then(|s| s.parse::<u32>().ok()) == Some(m))
        .collect()
}

// ---------- 规则4：协议号 -> 版本字符串（原样，允许区间） ----------

pub fn game_version_of_protocol(protocol: u32) -> Option<&'static str> {
    PROTOCOL_TO_GAME
        .iter()
        .find(|(p, _)| *p == protocol)
        .map(|(_, g)| *g)
}

// ---------- 规则5：版本字符串（x.y / x.y.z） -> 协议号 ----------

pub fn protocol_of_version(version: &str) -> Option<u32> {
    let norm = normalize_version(version)?;
    GAME_TO_PROTOCOL
        .iter()
        .find(|(g, _)| *g == norm.as_str())
        .map(|(_, p)| *p)
}

// ---------- 规则6：vX_Y_Z -> 协议号 ----------

pub fn protocol_of_v_version(v: &str) -> Option<u32> {
    protocol_of_version(v)
}

// ---------- 规则7：v 前缀版本的区间查询 ----------

/// 规则7a：传 v_x_y（也兼容 v_x_y_z）返回该 minor 下所有 patch（x.y.z）
pub fn patch_versions_of_v_minor(v: &str) -> Vec<&'static str> {
    patch_versions_of_minor(v)
}

/// 规则7b：传 v_x 返回该 major 下所有 minor（x.y）
pub fn minor_versions_of_v_major(v: &str) -> Vec<&'static str> {
    minor_versions_of_major(v)
}

// ---------- 规则8：start/end（粒度一致）返回连续区间 ----------

/// 返回 [start, end] 区间内实际存在的连续版本列表（start/end 粒度须一致）。
/// 特殊地：end 传字面量 "-1" 表示最新正式版（LATEST_RELEASE_VERSION，编译期确定），
/// 此时上界粒度自动跟随 start（x.y -> 最新 minor；x.y.z -> 最新 patch）。
pub fn versions_in_range(start: &str, end: &str) -> Vec<&'static str> {
    let Some((s_trip, s_gran)) = parse_version(start) else {
        return Vec::new();
    };
    let (e_trip, e_gran) = if end.trim() == "-1" {
        let Some((latest, _)) = parse_version(LATEST_RELEASE_VERSION) else {
            return Vec::new();
        };
        // x.y 取到最新 minor（patch 置 0）；x.y.z 取到最新 patch
        let trip = if s_gran == 2 {
            (latest.0, latest.1, 0)
        } else {
            latest
        };
        (trip, s_gran)
    } else {
        let Some(parsed) = parse_version(end) else {
            return Vec::new();
        };
        parsed
    };
    if s_gran != e_gran {
        return Vec::new();
    }
    let lo = encode(s_trip);
    let hi = encode(e_trip);
    if s_gran == 2 {
        ALL_MINOR_VERSIONS
            .iter()
            .copied()
            .filter(|v| {
                let trip = triplet(&format!("{}.0", *v)).unwrap_or((0, 0, 0));
                let n = encode(trip);
                n >= lo && n <= hi
            })
            .collect()
    } else if s_gran == 3 {
        ALL_PATCH_VERSIONS
            .iter()
            .copied()
            .filter(|v| {
                let n = encode(triplet(*v).unwrap_or((0, 0, 0)));
                n >= lo && n <= hi
            })
            .collect()
    } else {
        Vec::new()
    }
}
"#;
