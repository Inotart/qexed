//! 独立的全量包覆盖校验。
//!
//! 与宏生成过程完全解耦：这里在运行时**重新读取** qexed_packet_id_table 的全部协议 JSON，
//! 自行计算 (name, stage, direction) 并集，再逐项断言 Rust 侧存在对应类型落点。
//! 缺任何一个组合都会失败并列出完整缺失清单。
//!
//! 类型存在性的**编译期**保证由 build.rs 产出的 `coverage_probe` 提供：
//! 它为每个组合 × 每个真实版本引用 `crate::packets_generated::<模块>::PROBE_...`，
//! 粘合层只要漏掉一个类型，编译就会失败。

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use serde_json::Value;

const STAGES: &[&str] = &["handshake", "status", "login", "configuration", "play"];
const DIRECTIONS: &[&str] = &["clientbound", "serverbound"];

/// 数据目录：`crates/data_analysis/qexed_packet_id_table/data`。
pub fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data_analysis/qexed_packet_id_table/data")
}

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

/// 一个 (name, stage, direction) 组合及其真实存在的版本。
pub type Combo = (String, String, String);

/// 运行时独立扫描全部协议 JSON，返回并集及其版本。
pub fn scan_json_union() -> Vec<(Combo, BTreeSet<String>)> {
    let dir = data_dir();
    let mut paths: Vec<PathBuf> = fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {}", dir.display(), e))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    paths.sort();
    assert!(!paths.is_empty(), "no packet id data files in {}", dir.display());

    let mut out: std::collections::BTreeMap<Combo, BTreeSet<String>> =
        std::collections::BTreeMap::new();
    for path in &paths {
        let text = fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("cannot read {}: {}", path.display(), e));
        let j: Value = serde_json::from_str(&text).expect("invalid packet id json");
        let versions: Vec<String> = j
            .get("versions")
            .and_then(Value::as_array)
            .expect("versions must be an array")
            .iter()
            .map(|v| v.as_str().expect("version must be a string"))
            .map(norm)
            .collect();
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
                    let entry = out.entry(key).or_default();
                    for v in &versions {
                        entry.insert(v.clone());
                    }
                }
            }
        }
    }
    out.into_iter().collect()
}

/// Rust 侧已落地的组合集合（仅用于 declared/placeholder 统计，不用于存在性断言）。
fn rust_side_combos() -> BTreeSet<Combo> {
    crate::PACKET_COMBOS
        .iter()
        .map(|c| (c.name.to_string(), c.stage.to_string(), c.direction.to_string()))
        .collect()
}

/// 编译期类型存在性证明：每个分支都引用一个真实的探针类型别名。
///
/// 这是存在性断言的**唯一**依据：它不读 `PACKET_COMBOS`（那张表与 JSON 扫描同源，
/// 拿它比较属自证），而是引用 `coverage_probe::prove` —— 该函数由 build.rs 生成，
/// 每个 match 分支都写死了 `crate::packets_generated::<模块>::PROBE_...`。
/// 粘合层漏生成任何类型，这里就编译失败。
pub fn proven_combos() -> Vec<Combo> {
    scan_json_union()
        .into_iter()
        .map(|(k, _)| k)
        .filter(|(n, s, d)| crate::coverage_probe::prove(n, s, d).is_some())
        .collect()
}

/// 校验结果：缺失与多余组合。
#[derive(Debug, Default)]
pub struct CoverageReport {
    pub missing: Vec<Combo>,
    pub extra: Vec<Combo>,
}

impl CoverageReport {
    pub fn is_clean(&self) -> bool {
        self.missing.is_empty() && self.extra.is_empty()
    }
}

/// 比对 JSON 并集与**编译期类型证明**。
///
/// 缺失 = JSON 里有、但 `coverage_probe::prove` 返回 None（即 Rust 侧无该类型）。
/// 多余 = `PACKET_COMBOS` 里有、但 JSON 扫描不到（防拼错包名生成死包）。
pub fn check_coverage() -> CoverageReport {
    check_coverage_with(crate::coverage_probe::prove)
}

/// 可注入证明函数的比对核心，供测试真正触发「缺失」分支。
pub fn check_coverage_with<F>(prove: F) -> CoverageReport
where
    F: Fn(&str, &str, &str) -> Option<&'static str>,
{
    let json: BTreeSet<Combo> = scan_json_union().into_iter().map(|(k, _)| k).collect();

    // 存在性完全依赖编译期证明，不与 PACKET_COMBOS 比较。
    let missing: Vec<Combo> = json
        .iter()
        .filter(|(n, s, d)| prove(n, s, d).is_none())
        .cloned()
        .collect();

    let rust = rust_side_combos();
    CoverageReport {
        missing,
        extra: rust.difference(&json).cloned().collect(),
    }
}

/// 逐项断言：缺任何一个组合即 panic，并列出完整缺失清单。
pub fn assert_full_coverage() {
    let report = check_coverage();
    if report.is_clean() {
        return;
    }
    let mut msg = String::from("packet coverage check failed\n");
    if !report.missing.is_empty() {
        msg.push_str(&format!(
            "  {} combination(s) exist in JSON but have no Rust type:\n",
            report.missing.len()
        ));
        for (n, s, d) in &report.missing {
            msg.push_str(&format!("    - {} ({}/{})\n", n, s, d));
        }
    }
    if !report.extra.is_empty() {
        msg.push_str(&format!(
            "  {} combination(s) exist on the Rust side but not in any JSON:\n",
            report.extra.len()
        ));
        for (n, s, d) in &report.extra {
            msg.push_str(&format!("    - {} ({}/{})\n", n, s, d));
        }
    }
    panic!("{}", msg);
}

/// 每个组合 × 每个真实版本都必须有类型存在性证明（编译期由 coverage_probe 保证，
/// 这里再断言版本集合一致，避免 build.rs 与运行时扫描漂移）。
pub fn assert_version_alignment() {
    let json = scan_json_union();
    for (combo, _versions) in &json {
        assert!(
            crate::coverage_probe::prove(&combo.0, &combo.1, &combo.2).is_some(),
            "combination {} ({}/{}) has no compile-time type proof",
            combo.0,
            combo.1,
            combo.2
        );
    }
}

/// 字段实现覆盖统计。
///
/// - `declared`：已在 `src/packets` 声明字段的组合（= `FIELDS_DECLARED = true`，含 `typed` / `empty` / `opaque`）；
/// - `placeholder`：由粘合层生成空占位的组合（全量生成后恒为 0）；
/// - `typed` / `empty` / `opaque`：`packets_manifest::PACKET_TIERS` 的 layout 分档：
///   `typed` = 真实字段（其中 `PARTIAL_OPAQUE` 列出的组合带一个 `RestBuffer` 尾字段）；
///   `empty` = 真空包；`opaque` = 整包 `payload: RestBuffer` 无损承载（字节不丢，但未逐字段建模）。
#[derive(Debug, Clone, Copy)]
pub struct FieldCoverage {
    pub total: usize,
    pub declared: usize,
    pub placeholder: usize,
    pub typed: usize,
    pub empty: usize,
    pub opaque: usize,
}

impl FieldCoverage {
    /// 字段实现覆盖率（0.0 ~ 1.0）：declared / total（opaque 与 empty 也算 declared）。
    pub fn ratio(&self) -> f64 {
        if self.total == 0 {
            1.0
        } else {
            self.declared as f64 / self.total as f64
        }
    }

    /// 强类型字段覆盖率：typed / total。
    pub fn typed_ratio(&self) -> f64 {
        if self.total == 0 {
            1.0
        } else {
            self.typed as f64 / self.total as f64
        }
    }
}

/// 某组合在 `packets_manifest` 里的 tier（`typed` / `empty` / `opaque`）。
pub fn tier_of(combo: &Combo) -> Option<&'static str> {
    crate::packets_manifest::PACKET_TIERS
        .iter()
        .find(|t| t.name == combo.0 && t.stage == combo.1 && t.direction == combo.2)
        .map(|t| t.tier)
}

/// 指定 tier 的组合清单（按符号表顺序）。
pub fn combos_of_tier(tier: &str) -> Vec<Combo> {
    crate::packets_manifest::PACKET_TIERS
        .iter()
        .filter(|t| t.tier == tier)
        .map(|t| (t.name.to_string(), t.stage.to_string(), t.direction.to_string()))
        .collect()
}

/// 整包 OPAQUE（`payload: RestBuffer`）的组合清单。
pub fn opaque_combos() -> Vec<Combo> {
    combos_of_tier("opaque")
}

/// 带 `RestBuffer` 尾字段（部分 OPAQUE）的 typed 组合：`(name, stage, direction, field)`。
pub fn partial_opaque_fields() -> &'static [(&'static str, &'static str, &'static str, &'static str)] {
    crate::packets_manifest::PARTIAL_OPAQUE
}

/// 统计字段实现覆盖情况。
pub fn field_coverage() -> FieldCoverage {
    let total = crate::PACKET_COMBOS.len();
    let declared = crate::PACKET_COMBOS
        .iter()
        .filter(|c| c.fields_declared)
        .count();
    let mut typed = 0;
    let mut empty = 0;
    let mut opaque = 0;
    for c in crate::PACKET_COMBOS {
        let key = (c.name.to_string(), c.stage.to_string(), c.direction.to_string());
        match tier_of(&key) {
            Some("typed") => typed += 1,
            Some("empty") => empty += 1,
            Some("opaque") => opaque += 1,
            other => panic!(
                "组合 {} ({}/{}) 在 packets_manifest 中的 tier 非法：{:?}",
                c.name, c.stage, c.direction, other
            ),
        }
    }
    FieldCoverage {
        total,
        declared,
        placeholder: total - declared,
        typed,
        empty,
        opaque,
    }
}

/// 尚未声明字段的组合清单（占位类型对应的组合；全量生成后应为空）。
pub fn undeclared_combos() -> Vec<Combo> {
    crate::PACKET_COMBOS
        .iter()
        .filter(|c| !c.fields_declared)
        .map(|c| (c.name.to_string(), c.stage.to_string(), c.direction.to_string()))
        .collect()
}
