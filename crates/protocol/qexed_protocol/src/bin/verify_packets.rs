//! 独立的全量包覆盖校验 bin。
//!
//! 运行时重新扫描 qexed_packet_id_table 的全部协议 JSON，算出 (name, stage, direction) 并集，
//! 逐项断言 Rust 侧存在对应类型。缺任何一个组合即以非零退出码失败并列出完整缺失清单。
//!
//! 存在性断言依赖**编译期类型证明**（`coverage_probe::prove`，每个分支引用真实类型别名），
//! 而不是与 JSON 扫描同源的 `PACKET_COMBOS` 表比较。
//!
//! 用法：
//! - `cargo run -p qexed_protocol --bin verify_packets`             存在性校验，默认 exit 0；
//! - `cargo run -p qexed_protocol --bin verify_packets -- --strict` 额外要求字段声明覆盖率达标（305/305）。
//!
//! 全量生成后没有占位类型：305 个组合全部 `FIELDS_DECLARED = true`；其中 layout 分为
//! `typed`（真实字段）/ `empty`（真空包）/ `opaque`（`payload: RestBuffer` 无损承载，未逐字段建模，
//! 分档见 `packets_manifest::PACKET_TIERS`）。`--strict` 只检查 declared 覆盖率，不把 opaque 当作占位。

use qexed_protocol::verify;

/// `--strict` 下要求的字段实现覆盖率阈值（声明字段的组合占比）。
const STRICT_MIN_RATIO: f64 = 1.0;

fn main() {
    let strict = std::env::args().any(|a| a == "--strict");
    let report = verify::check_coverage();
    let union = verify::scan_json_union();
    let cov = verify::field_coverage();

    println!(
        "=== packet coverage verification{} ===",
        if strict { " (strict)" } else { "" }
    );
    println!("JSON union combinations scanned : {}", union.len());
    println!("Rust side combinations          : {}", qexed_protocol::PACKET_COMBOS.len());
    println!("compile-time type proofs        : {}", verify::proven_combos().len());
    println!();
    println!("--- field implementation coverage ---");
    println!("  declared (fields implemented) : {}", cov.declared);
    println!("  placeholder (empty struct)    : {}", cov.placeholder);
    println!("  total                         : {}", cov.total);
    println!("  ratio                         : {:.2}%", cov.ratio() * 100.0);
    println!("  --- layout tiers (packets_manifest::PACKET_TIERS) ---");
    println!("  typed  (real fields)          : {}", cov.typed);
    println!("  empty  (vacuous packets)      : {}", cov.empty);
    println!("  opaque (payload: RestBuffer)  : {}", cov.opaque);
    println!(
        "  partial opaque (typed + RestBuffer tail): {}",
        verify::partial_opaque_fields().len()
    );
    for (n, s, d, f) in verify::partial_opaque_fields() {
        println!("    - {} ({}/{}) 尾字段 `{}`", n, s, d, f);
    }

    if !report.is_clean() {
        if !report.missing.is_empty() {
            println!(
                "\nFAIL: {} combination(s) exist in JSON but have no Rust type:",
                report.missing.len()
            );
            for (n, s, d) in &report.missing {
                println!("  - {} ({}/{})", n, s, d);
            }
        }
        if !report.extra.is_empty() {
            println!(
                "\nFAIL: {} combination(s) exist on the Rust side but not in any JSON:",
                report.extra.len()
            );
            for (n, s, d) in &report.extra {
                println!("  - {} ({}/{})", n, s, d);
            }
        }
        std::process::exit(1);
    }

    println!("\nOK: every JSON combination has a Rust type; no extra combinations.");

    if !strict {
        println!(
            "note: {} combination(s) are placeholders (fields not yet declared); \
             run with --strict to require full field implementation.",
            cov.placeholder
        );
        return;
    }

    // strict：字段实现覆盖率低于阈值即失败，并列出全部未声明组合。
    if cov.ratio() + f64::EPSILON < STRICT_MIN_RATIO {
        let undeclared = verify::undeclared_combos();
        println!(
            "\nFAIL (strict): field implementation coverage {:.2}% < required {:.2}%",
            cov.ratio() * 100.0,
            STRICT_MIN_RATIO * 100.0
        );
        println!("  {} combination(s) have no declared fields:", undeclared.len());
        for (n, s, d) in &undeclared {
            println!("    - {} ({}/{})", n, s, d);
        }
        std::process::exit(1);
    }

    println!(
        "OK (strict): every combination has declared fields ({} typed / {} empty / {} opaque).",
        cov.typed, cov.empty, cov.opaque
    );
}
