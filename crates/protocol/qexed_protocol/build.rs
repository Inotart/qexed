//! qexed_protocol 独立校验的数据源。
//!
//! 本 build.rs **不依赖** qexed_packet_macros 的任何生成表：它自己重新读取
//! qexed_packet_id_table 的全部协议 JSON，算出 (name, stage, direction) 并集，
//! 并为每个组合 × 每个真实版本生成一条**类型存在性证明**（引用
//! `crate::packets_generated::<模块>::PROBE_...`）。
//!
//! 只要粘合层漏掉任何一个组合的类型，这里就会编译失败并指出缺失的组合；
//! 同时产出 `EXPECTED_COMBOS` 供运行时校验 bin 做逐项断言。

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::PathBuf;

use serde_json::Value;

const STAGES: &[&str] = &["handshake", "status", "login", "configuration", "play"];
const DIRECTIONS: &[&str] = &["clientbound", "serverbound"];

fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let t = s.trim().trim_start_matches(|c| c == 'v' || c == 'V');
    if t.is_empty() {
        return None;
    }
    let mut parts = t.split(|c| c == '.' || c == '_');
    let a = parts.next()?.parse::<u32>().ok()?;
    let b = parts.next().and_then(|p| p.parse::<u32>().ok()).unwrap_or(0);
    let c = parts.next().and_then(|p| p.parse::<u32>().ok()).unwrap_or(0);
    if parts.next().is_some() {
        return None;
    }
    Some((a, b, c))
}

fn norm(s: &str) -> String {
    let (a, b, c) = parse_version(s).unwrap_or_else(|| panic!("bad version string: {}", s));
    format!("{}.{}.{}", a, b, c)
}

/// 包名 -> 模块名（去掉 `minecraft:` 前缀，`/` 归一为 `_`）。
fn module_of(name: &str) -> String {
    let base = name.split_once(':').map(|(_, r)| r).unwrap_or(name);
    base.replace('/', "_")
}

fn version_suffix(v: &str) -> String {
    v.split('.').collect::<Vec<_>>().join("_")
}

fn lit(s: &str) -> String {
    format!("{:?}", s)
}

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let data_dir = manifest.join("../../data_analysis/qexed_packet_id_table/data");
    let packets_dir = manifest.join("src").join("packets");

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", data_dir.display());
    println!("cargo:rerun-if-changed={}", packets_dir.display());

    let mut paths: Vec<PathBuf> = fs::read_dir(&data_dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {}", data_dir.display(), e))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    paths.sort();
    assert!(!paths.is_empty(), "no packet id data files in {}", data_dir.display());

    // (name, stage, direction) -> 该组合真实存在的规范化版本集合。
    let mut combos: BTreeMap<(String, String, String), BTreeSet<String>> = BTreeMap::new();
    for path in &paths {
        println!("cargo:rerun-if-changed={}", path.display());
        let text = fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("cannot read {}: {}", path.display(), e));
        let j: Value = serde_json::from_str(&text).expect("invalid packet id json");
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
                    let key = (name.to_string(), (*stage).to_string(), (*direction).to_string());
                    let entry = combos.entry(key).or_default();
                    for v in &versions {
                        entry.insert(v.clone());
                    }
                }
            }
        }
    }

    // 手写包声明模块清单：只声明 src/packets 下真实存在的 .rs 文件。
    let mut modules: BTreeSet<String> = BTreeSet::new();
    if packets_dir.is_dir() {
        for entry in fs::read_dir(&packets_dir).expect("cannot read src/packets") {
            let path = entry.expect("bad dir entry").path();
            if path.extension().is_some_and(|x| x == "rs") {
                let stem = path.file_stem().expect("file stem").to_string_lossy().to_string();
                if stem != "mod" {
                    modules.insert(stem);
                }
            }
        }
    }

    let mut out = String::new();
    out.push_str("// 由 qexed_protocol/build.rs 生成，请勿手工编辑。\n\n");

    out.push_str("/// src/packets 下真实存在的包声明模块。\n");
    out.push_str("pub mod packets {\n");
    for m in &modules {
        let path = packets_dir.join(format!("{}.rs", m));
        out.push_str(&format!(
            "    #[path = {}]\n    pub mod {};\n",
            lit(&path.to_string_lossy()),
            m
        ));
    }
    out.push_str("}\n\n");

    out.push_str("/// 独立于宏生成表的 (name, stage, direction) 并集。\n");
    out.push_str("pub static EXPECTED_COMBOS: &[(&str, &str, &str)] = &[\n");
    for (n, s, d) in combos.keys() {
        out.push_str(&format!("    ({}, {}, {}),\n", lit(n), lit(s), lit(d)));
    }
    out.push_str("];\n\n");

    // 类型存在性证明：逐组合 × 逐版本引用粘合层探针别名。
    out.push_str("/// 逐组合 × 逐版本的类型存在性证明；任一类型缺失即编译失败。\n");
    out.push_str("#[allow(non_camel_case_types)]\n");
    out.push_str("pub mod coverage_probe {\n");
    for ((n, s, d), versions) in &combos {
        let module = module_of(n);
        for v in versions {
            let probe = format!(
                "PROBE_{}_{}_{}_{}",
                module.to_ascii_uppercase(),
                s.to_ascii_uppercase(),
                d.to_ascii_uppercase(),
                version_suffix(v)
            );
            let alias = format!(
                "PROBE_{}_{}_{}_{}",
                module.to_ascii_uppercase(),
                s.to_ascii_uppercase(),
                d.to_ascii_uppercase(),
                version_suffix(v)
            );
            out.push_str(&format!(
                "    /// {} ({}/{}) @ {}\n    #[allow(dead_code)]\n    pub type {} = crate::packets_generated::{}::{};\n",
                n, s, d, v, alias, module, probe
            ));
        }
    }

    // 运行时可查询的存在性证明：每个分支都引用一个真实类型别名，
    // 因此调用返回 Some 即代表该类型**编译期确实存在**。
    // 粘合层漏生成任何类型 -> 这里引用不存在的别名 -> 编译失败。
    out.push_str(
        "\n    /// 逐组合的类型存在性证明：返回 Some 即代表该组合的 Rust 类型编译期存在。\n",
    );
    out.push_str("    pub fn prove(name: &str, stage: &str, direction: &str) -> Option<&'static str> {\n");
    out.push_str("        match (name, stage, direction) {\n");
    for ((n, s, d), versions) in &combos {
        let module = module_of(n);
        // 取该组合任一真实版本的探针别名作为证明载体。
        let Some(first) = versions.iter().next() else {
            continue;
        };
        let alias = format!(
            "PROBE_{}_{}_{}_{}",
            module.to_ascii_uppercase(),
            s.to_ascii_uppercase(),
            d.to_ascii_uppercase(),
            version_suffix(first)
        );
        out.push_str(&format!(
            "            ({}, {}, {}) => Some(::core::any::type_name::<{}>()),\n",
            lit(n),
            lit(s),
            lit(d),
            alias
        ));
    }
    out.push_str("            _ => None,\n        }\n    }\n");
    out.push_str("}\n");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let out_path = out_dir.join("qexed_protocol_generated.rs");
    fs::write(&out_path, out)
        .unwrap_or_else(|e| panic!("cannot write {}: {}", out_path.display(), e));
}
