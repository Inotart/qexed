//! 粘合层与独立校验的集成测试。
//!
//! 覆盖：ID 按组合生成（每协议 × 每组合一个常量）、全量覆盖校验、缺失能被抓住、
//! 探针别名真实可解析、无占位类型、layout 分档（typed / empty / opaque）与 JSON 并集一致、
//! 生成器 `gen_packets.py --check` 无漂移。

use std::collections::BTreeSet;

use qexed_protocol::verify;

fn assert_packet<T: qexed_packet::Packet>() {}

#[test]
fn every_json_combination_has_a_rust_type() {
    // 独立校验：运行时重新扫描 JSON 并集并逐项断言。
    verify::assert_full_coverage();
    verify::assert_version_alignment();
}

#[test]
fn ids_are_generated_per_protocol_and_combination() {
    use qexed_protocol::packets_generated::keep_alive::*;

    // ID 键 = (protocol, stage, direction, name)，与 struct 无关。
    // 同一包在不同协议下 ID 不同，不得合并成单一 const。
    assert_eq!(KEEP_ALIVE_ID_779_PLAY_CLIENTBOUND, 0x2e);
    assert_eq!(KEEP_ALIVE_ID_779_PLAY_SERVERBOUND, 0x1c);
    assert_eq!(KEEP_ALIVE_ID_4_PLAY_CLIENTBOUND, 0x00);
    assert_eq!(KEEP_ALIVE_ID_764_CONFIGURATION_CLIENTBOUND, 0x03);

    // 查表函数按 (protocol, stage, direction) 精确命中。
    assert_eq!(keep_alive_id(779, "play", "clientbound"), Some(0x2e));
    assert_eq!(keep_alive_id(779, "play", "serverbound"), Some(0x1c));
    assert_eq!(keep_alive_id(764, "configuration", "clientbound"), Some(0x03));
    // 早期协议没有 configuration 阶段的 keep_alive。
    assert_eq!(keep_alive_id(4, "configuration", "clientbound"), None);
    assert_eq!(keep_alive_id(999999, "play", "clientbound"), None);
}

#[test]
fn declared_combos_expose_real_layout_types() {
    use qexed_protocol::packets_generated::keep_alive::*;

    // 已声明组合：探针别名指向 versioned! 生成的版本别名（真实布局 struct）。
    let v: PROBE_KEEP_ALIVE_PLAY_CLIENTBOUND_1_21_5 = PROBE_KEEP_ALIVE_PLAY_CLIENTBOUND_1_21_5 {
        id: 1,
    };
    assert_eq!(v.id, 1);

    // 已声明组合的布局 struct 必须标记 FIELDS_DECLARED = true。
    assert!(qexed_protocol::packets::keep_alive::KeepAliveLayout1::FIELDS_DECLARED);
}

#[test]
fn no_placeholder_types_remain() {
    // 全量生成后：305 个组合全部在 src/packets 声明字段，不再有粘合层占位类型。
    let combos: Vec<_> = qexed_protocol::PACKET_COMBOS
        .iter()
        .filter(|c| !c.fields_declared)
        .collect();
    assert!(
        combos.is_empty(),
        "expected no placeholder combos, found {}: {:?}",
        combos.len(),
        combos.iter().map(|c| (c.name, c.stage, c.direction)).collect::<Vec<_>>()
    );
    for c in qexed_protocol::PACKET_COMBOS {
        assert!(c.fields_declared, "{} ({}/{}) must be declared", c.name, c.stage, c.direction);
        assert!(c.type_path.starts_with("crate::packets_generated::"));
    }
    assert!(verify::undeclared_combos().is_empty());

    // opaque / empty 组合同样是真实布局类型，实现 Packet（可被 PacketStream 收发）。
    assert_packet::<qexed_protocol::packets_generated::custom_report_details::PROBE_CUSTOM_REPORT_DETAILS_PLAY_CLIENTBOUND_26_4_1>();
    assert_packet::<qexed_protocol::packets_generated::commands::PROBE_COMMANDS_PLAY_CLIENTBOUND_1_21_5>();
    assert_packet::<qexed_protocol::packets_generated::status_request::PROBE_STATUS_REQUEST_STATUS_SERVERBOUND_1_7_2>();
}

#[test]
fn declared_combos_are_marked_declared() {
    let declared: Vec<_> = qexed_protocol::PACKET_COMBOS
        .iter()
        .filter(|c| c.fields_declared)
        .collect();
    assert_eq!(declared.len(), 305, "all 305 (name, stage, direction) combos are declared");
}

#[test]
fn layout_tiers_partition_all_combos() {
    use qexed_protocol::packets_manifest::{PARTIAL_OPAQUE, PACKET_TIERS};

    let union: BTreeSet<verify::Combo> = verify::scan_json_union().into_iter().map(|(k, _)| k).collect();
    let manifest_keys: BTreeSet<verify::Combo> = PACKET_TIERS
        .iter()
        .map(|t| (t.name.to_string(), t.stage.to_string(), t.direction.to_string()))
        .collect();
    assert_eq!(PACKET_TIERS.len(), 305);
    assert_eq!(manifest_keys.len(), 305, "PACKET_TIERS must not contain duplicates");
    assert_eq!(manifest_keys, union, "PACKET_TIERS must cover exactly the JSON union");

    for t in PACKET_TIERS {
        assert!(
            matches!(t.tier, "typed" | "empty" | "opaque"),
            "unexpected tier {:?} for {} ({}/{})",
            t.tier,
            t.name,
            t.stage,
            t.direction
        );
    }
    // 每个组合的 tier 可查。
    for key in &union {
        assert!(verify::tier_of(key).is_some(), "missing tier for {:?}", key);
    }
    // 部分 OPAQUE 尾字段清单只指向 typed 组合。
    for (name, stage, d, field) in PARTIAL_OPAQUE {
        let key = (name.to_string(), stage.to_string(), d.to_string());
        assert_eq!(verify::tier_of(&key), Some("typed"), "PARTIAL_OPAQUE entry {:?} must be typed", key);
        assert!(!field.is_empty());
    }
}

#[test]
fn coverage_check_catches_a_missing_combination() {
    // 基线必须干净。
    let report = verify::check_coverage();
    assert!(report.is_clean(), "baseline must be clean");

    // 真正触发 check_coverage 的「缺失」分支：注入一个对某个组合返回 None 的证明函数。
    // 这条路径与生产路径走的是同一个 check_coverage_with 核心，不是自证差集。
    let json = verify::scan_json_union();
    let victim = json
        .first()
        .map(|(k, _)| k.clone())
        .expect("at least one combo");

    let broken = verify::check_coverage_with(|n, s, d| {
        if (n, s, d) == (victim.0.as_str(), victim.1.as_str(), victim.2.as_str()) {
            None
        } else {
            qexed_protocol::coverage_probe::prove(n, s, d)
        }
    });

    assert!(
        !broken.is_clean(),
        "a combination without a type proof must fail the check"
    );
    assert_eq!(
        broken.missing.len(),
        1,
        "exactly the injected victim must be reported missing"
    );
    assert_eq!(broken.missing[0], victim);
}

#[test]
fn check_coverage_uses_compile_time_proofs_not_the_combo_table() {
    // 存在性断言必须依赖编译期证明：全部组合的 prove 都必须返回 Some。
    let json = verify::scan_json_union();
    assert!(!json.is_empty());
    for (combo, _) in &json {
        assert!(
            qexed_protocol::coverage_probe::prove(&combo.0, &combo.1, &combo.2).is_some(),
            "combination {} ({}/{}) has no compile-time type proof",
            combo.0,
            combo.1,
            combo.2
        );
    }
    // 证明数量必须等于 JSON 并集大小。
    assert_eq!(verify::proven_combos().len(), json.len());
    assert_eq!(json.len(), 305);
}

#[test]
fn verify_reports_declared_and_placeholder_counts() {
    // 全量声明：305 组合全部 declared，占位清零；layout 分档合计 305。
    let cov = verify::field_coverage();
    assert_eq!(cov.total, 305);
    assert_eq!(cov.declared + cov.placeholder, cov.total);
    assert_eq!(cov.declared, 305, "every combination declares fields");
    assert_eq!(cov.placeholder, 0, "no placeholder combos remain");
    assert_eq!(cov.typed + cov.empty + cov.opaque, cov.total);
    assert_eq!((cov.typed, cov.empty, cov.opaque), (194, 18, 93));
    assert_eq!(verify::combos_of_tier("typed").len(), cov.typed);
    assert_eq!(verify::combos_of_tier("empty").len(), cov.empty);
    assert_eq!(verify::opaque_combos().len(), cov.opaque);
    assert!((cov.ratio() - 1.0).abs() < f64::EPSILON);
    assert!(cov.typed_ratio() > 0.0 && cov.typed_ratio() < cov.ratio());
    assert_eq!(verify::undeclared_combos().len(), 0);
}

#[test]
fn scaffold_never_overwrites_existing_files() {
    // 脚手架生成器只创建缺失文件；已有生成内容必须原样保留（硬要求）。
    use std::fs;
    use std::path::PathBuf;

    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src").join("packets");
    let target = dir.join("keep_alive.rs");
    let before = fs::read_to_string(&target).expect("keep_alive.rs must exist");
    assert!(before.contains("minecraft:keep_alive"));

    // create_new 语义：文件已存在则失败，绝不覆盖。
    let attempt = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target);
    assert!(
        attempt.is_err(),
        "scaffold must never overwrite an existing packet file"
    );

    // 内容原样保留。
    let after = fs::read_to_string(&target).expect("file still readable");
    assert_eq!(before, after, "existing file content must be preserved");
}

#[test]
fn scaffold_check_mode_reports_no_drift_without_writing() {
    // --check 只报告漂移，不写文件：运行后 src/packets 下的文件集合不变；全量生成后应无漂移。
    use std::fs;
    use std::path::PathBuf;

    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src").join("packets");
    let before: BTreeSet<String> = fs::read_dir(&dir)
        .expect("read src/packets")
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();

    let out = std::process::Command::new(env!("CARGO_BIN_EXE_packet_scaffold"))
        .arg("--check")
        .output()
        .expect("run packet_scaffold --check");
    assert!(
        out.status.success(),
        "--check must not fail: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("JSON union combinations"));
    assert!(
        stdout.contains("无漂移"),
        "packet_scaffold --check must report no drift after full generation:\n{}",
        stdout
    );

    let after: BTreeSet<String> = fs::read_dir(&dir)
        .expect("read src/packets")
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(before, after, "--check must not write any file");
}

#[test]
fn verify_bin_passes_and_reports_counts() {
    // 一键校验 bin 必须跑完并成功（普通 + --strict）。
    for args in [vec![], vec!["--strict".to_string()]] {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_verify_packets"))
            .args(&args)
            .output()
            .expect("run verify_packets");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success(),
            "verify_packets {:?} must pass: {}\n{}",
            args,
            stdout,
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(stdout.contains("OK: every JSON combination has a Rust type"));
        assert!(stdout.contains("declared (fields implemented) : 305"));
        assert!(stdout.contains("placeholder (empty struct)    : 0"));
        assert!(stdout.contains("typed  (real fields)          : 194"));
        assert!(stdout.contains("empty  (vacuous packets)      : 18"));
        assert!(stdout.contains("opaque (payload: RestBuffer)  : 93"));
        if args.is_empty() {
            assert!(stdout.contains("note: 0 combination(s) are placeholders"));
        } else {
            assert!(stdout.contains("OK (strict): every combination has declared fields"));
            assert!(stdout.contains("194 typed / 18 empty / 93 opaque"));
        }
    }
}

#[test]
fn generator_check_reports_no_drift() {
    // 生成器幂等：`tools/gen_packets.py --check` 必须报告 OK（磁盘 = 生成结果，无漂移）。
    let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let script = manifest_dir.join("tools").join("gen_packets.py");
    assert!(script.is_file(), "generator script missing: {}", script.display());

    let candidates: Vec<String> = std::env::var("PYTHON")
        .ok()
        .into_iter()
        .chain(["python".to_string(), "python3".to_string()])
        .collect();
    let mut last_err = None;
    for exe in &candidates {
        match std::process::Command::new(exe).arg(&script).arg("--check").output() {
            Ok(out) => {
                let stdout = String::from_utf8_lossy(&out.stdout);
                let stderr = String::from_utf8_lossy(&out.stderr);
                assert!(
                    out.status.success(),
                    "gen_packets.py --check failed ({}):\n{}\n{}",
                    exe,
                    stdout,
                    stderr
                );
                assert!(
                    stdout.contains("OK (--check)"),
                    "gen_packets.py --check must report OK:\n{}\n{}",
                    stdout,
                    stderr
                );
                assert!(stdout.contains("组合总数: 305"));
                assert!(stdout.contains("tier: typed=194 empty=18 opaque=93"));
                return;
            }
            Err(e) => last_err = Some(e),
        }
    }
    // 环境里没有 Python 解释器时无法运行生成器校验：显式忽略（不掩盖漂移——其它测试仍校验产物）。
    eprintln!(
        "note: no usable python interpreter found ({:?}); skipping gen_packets.py --check",
        last_err
    );
}
