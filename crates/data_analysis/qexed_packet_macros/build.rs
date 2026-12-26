//! 为 qexed_packet_macros 生成展开期静态表：版本轴、版本->协议、协议包 ID。
//!
//! 数据源与 qexed_version / qexed_packet_id_table 完全一致，但不调用它们的普通 crate 函数，
//! 所有查询在宏展开期由本 crate 自己完成。

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::PathBuf;

use serde_json::Value;

const STAGES: &[&str] = &["handshake", "status", "login", "configuration", "play"];
const DIRECTIONS: &[&str] = &["clientbound", "serverbound"];

fn parse_version(s: &str) -> Option<(u32, u32, u32, usize)> {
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
    Some((a, b, c, n))
}

fn norm(s: &str) -> String {
    let (a, b, c, _) = parse_version(s).unwrap_or_else(|| panic!("bad version string: {}", s));
    format!("{}.{}.{}", a, b, c)
}

fn is_release(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    const DEV: &[&str] = &[
        "snapshot", "pre", "rc", "alpha", "beta", "preview", "dev", "nightly", "experimental",
    ];
    !DEV.iter().any(|m| lower.contains(m))
}

fn as_u32(v: &Value) -> Option<u32> {
    v.as_u64().and_then(|n| u32::try_from(n).ok())
}
fn as_i32(v: &Value) -> Option<i32> {
    v.as_u64().and_then(|n| i32::try_from(n).ok())
}
fn lit(s: &str) -> String {
    format!("{:?}", s)
}

fn rerun_if_changed(path: impl std::fmt::Display) {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "cargo:rerun-if-changed={path}");
}

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let version_json = manifest.join("../qexed_version/version.json");
    let data_dir = manifest.join("../qexed_packet_id_table/data");

    rerun_if_changed("build.rs");
    rerun_if_changed(version_json.display());
    rerun_if_changed(data_dir.display());

    let text = fs::read_to_string(&version_json)
        .unwrap_or_else(|e| panic!("cannot read {}: {}", version_json.display(), e));
    let json: Value = serde_json::from_str(&text).expect("invalid version.json");

    let mut patches: BTreeSet<(u32, u32, u32)> = BTreeSet::new();
    let mut minors: BTreeSet<(u32, u32)> = BTreeSet::new();
    let mut v2p: BTreeMap<String, u32> = BTreeMap::new();
    for entry in json
        .get("game-protocol-version")
        .and_then(Value::as_array)
        .expect("game-protocol-version must be an array")
    {
        let pair = entry.as_array().expect("entry must be an array");
        let g = pair[0].as_str().expect("version must be a string");
        if !is_release(g) {
            continue;
        }
        let p = pair[1].as_u64().and_then(|n| u32::try_from(n).ok()).expect("protocol must be u32");
        let (a, b, c, _) = parse_version(g).unwrap_or_else(|| panic!("bad version: {}", g));
        patches.insert((a, b, c));
        minors.insert((a, b));
        let key = format!("{}.{}.{}", a, b, c);
        match v2p.insert(key.clone(), p) {
            Some(old) => assert_eq!(old, p, "conflicting protocol for {}", key),
            None => {}
        }
    }

    let last = json.get("last-version").and_then(Value::as_str).expect("last-version");
    assert!(is_release(last), "last-version must be a release version");
    let (la, lb, lc, _) = parse_version(last).expect("bad last-version");
    let latest = format!("{}.{}.{}", la, lb, lc);

    // 包 ID 表：按 (规范化版本, stage, direction, name, id) 拍平；
    // 同时建立协议键表 (name, stage, direction, protocol, id) 与全量并集。
    let mut paths: Vec<PathBuf> = fs::read_dir(&data_dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {}", data_dir.display(), e))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    paths.sort();
    assert!(!paths.is_empty(), "no packet id data files");

    let mut ids: Vec<(String, String, String, String, i32)> = Vec::new();
    let mut seen: BTreeSet<(String, String, String, String)> = BTreeSet::new();
    // 协议键表：(name, stage, direction, protocol) -> id。
    let mut protocol_ids: BTreeMap<(String, String, String, u32), i32> = BTreeMap::new();
    // 全量并集：(name, stage, direction)。
    let mut union: BTreeSet<(String, String, String)> = BTreeSet::new();
    for path in &paths {
        rerun_if_changed(path.display());
        let t = fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("cannot read {}: {}", path.display(), e));
        let j: Value = serde_json::from_str(&t).expect("invalid packet id json");
        assert_eq!(j.get("schema_version").and_then(as_u32), Some(1), "schema_version");
        let protocol = j
            .get("protocol_id")
            .and_then(as_u32)
            .unwrap_or_else(|| panic!("missing protocol_id in {}", path.display()));
        let versions = j
            .get("versions")
            .and_then(Value::as_array)
            .expect("versions must be an array")
            .iter()
            .map(|v| v.as_str().expect("version must be a string"))
            .map(norm)
            .collect::<Vec<_>>();
        let states = j.get("states").and_then(Value::as_object).expect("states");
        for stage in STAGES {
            for direction in DIRECTIONS {
                let list = states
                    .get(*stage)
                    .and_then(Value::as_object)
                    .and_then(|o| o.get(*direction))
                    .and_then(Value::as_array)
                    .unwrap_or_else(|| panic!("missing states.{}.{}", stage, direction));
                for item in list {
                    let name = item.get("name").and_then(Value::as_str).expect("packet name");
                    let id = item.get("protocol_id").and_then(as_i32).expect("packet id");
                    union.insert((
                        name.to_string(),
                        (*stage).to_string(),
                        (*direction).to_string(),
                    ));
                    let pkey = (
                        name.to_string(),
                        (*stage).to_string(),
                        (*direction).to_string(),
                        protocol,
                    );
                    match protocol_ids.insert(pkey.clone(), id) {
                        Some(old) => assert_eq!(old, id, "conflicting id for {:?}", pkey),
                        None => {}
                    }
                    for v in &versions {
                        let key = (v.clone(), (*stage).to_string(), (*direction).to_string(), name.to_string());
                        if seen.insert(key.clone()) {
                            ids.push((key.0, key.1, key.2, key.3, id));
                        } else if let Some(existing) = ids.iter().find(|e| {
                            e.0 == key.0 && e.1 == key.1 && e.2 == key.2 && e.3 == key.3
                        }) {
                            assert_eq!(existing.4, id, "conflicting id for {:?}", key);
                        }
                    }
                }
            }
        }
    }
    ids.sort();

    let patches_lit = patches
        .iter()
        .map(|t| lit(&format!("{}.{}.{}", t.0, t.1, t.2)))
        .collect::<Vec<_>>()
        .join(", ");
    let minors_lit = minors
        .iter()
        .map(|t| lit(&format!("{}.{}", t.0, t.1)))
        .collect::<Vec<_>>()
        .join(", ");
    let v2p_lit = v2p
        .iter()
        .map(|(v, p)| format!("({}, {})", lit(v), p))
        .collect::<Vec<_>>()
        .join(",\n    ");
    let ids_lit = ids
        .iter()
        .map(|(v, s, d, n, i)| format!("({}, {}, {}, {}, {})", lit(v), lit(s), lit(d), lit(n), i))
        .collect::<Vec<_>>()
        .join(",\n    ");
    let union_lit = union
        .iter()
        .map(|(n, s, d)| format!("({}, {}, {})", lit(n), lit(s), lit(d)))
        .collect::<Vec<_>>()
        .join(",\n    ");
    let protocol_ids_lit = protocol_ids
        .iter()
        .map(|((n, s, d, p), i)| format!("({}, {}, {}, {}, {})", lit(n), lit(s), lit(d), p, i))
        .collect::<Vec<_>>()
        .join(",\n    ");

    let mut out = String::new();
    out.push_str("// 由 build.rs 生成，请勿手工编辑。\n\n");
    out.push_str(&format!("pub static ALL_PATCH_VERSIONS: &[&str] = &[{}];\n\n", patches_lit));
    out.push_str(&format!("#[allow(dead_code)]
    pub static ALL_MINOR_VERSIONS: &[&str] = &[{}];\n\n", minors_lit));
    out.push_str(&format!("pub static LATEST_RELEASE_VERSION: &str = {};\n\n", lit(&latest)));
    out.push_str(&format!(
        "pub static VERSION_PROTOCOL: &[(&str, u32)] = &[\n    {}\n];\n\n",
        v2p_lit
    ));
    out.push_str(&format!(
        "pub static PACKET_IDS: &[(&str, &str, &str, &str, i32)] = &[\n    {}\n];\n\n",
        ids_lit
    ));
    out.push_str(&format!(
        "pub static UNION_COMBOS: &[(&str, &str, &str)] = &[\n    {}\n];\n\n",
        union_lit
    ));
    out.push_str(&format!(
        "pub static PROTOCOL_PACKET_IDS: &[(&str, &str, &str, u32, i32)] = &[\n    {}\n];\n",
        protocol_ids_lit
    ));

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let out_path = out_dir.join("qexed_packet_macros_generated.rs");
    fs::write(&out_path, out).unwrap_or_else(|e| panic!("cannot write {}: {}", out_path.display(), e));
}
