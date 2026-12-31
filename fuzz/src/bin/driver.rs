//! 纯 Rust 确定性长跑驱动（不依赖 libFuzzer，stable Rust / Windows 可用）。
//!
//! 用法（在 `fuzz/` 目录下）：
//! ```text
//! cargo run --release --bin driver -- --target fuzz_varint --seed 1 --iters 200000 --max-secs 600
//! cargo run --release --bin driver -- --target all --seed 1 --iters 50000
//! ```
//!
//! - 输入由 xorshift64* 从 `--seed` 确定性生成（同一 seed/iters 可复现）；
//! - 单次迭代 panic 时，把触发输入的十六进制写入 `crashes/<target>.<seed>.<iter>.hex`
//!   供复现（配合 `--input-hex <file>` 重放），并继续跑完剩余迭代后以非零码退出；
//! - `--max-secs` 为整体时间预算，超时即停止（防无限区块生成/慢路径拖死）；
//! - 汇总写入 `crashes/stats.txt`（全仓禁用标准输出宏，进度以文件 + 退出码呈现）。

use std::panic::{self, AssertUnwindSafe};
use std::time::{Duration, Instant};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut target = "all".to_string();
    let mut seed = 1_u64;
    let mut iters = 50_000_u64;
    let mut max_secs = 0_u64;
    let mut input_hex: Option<String> = None;
    let mut i = 1;
    while i + 1 < args.len() {
        match args[i].as_str() {
            "--target" => {
                target = args[i + 1].clone();
            }
            "--seed" => {
                seed = args[i + 1].parse().expect("--seed <u64>");
            }
            "--iters" => {
                iters = args[i + 1].parse().expect("--iters <u64>");
            }
            "--max-secs" => {
                max_secs = args[i + 1].parse().expect("--max-secs <u64>");
            }
            "--input-hex" => {
                input_hex = Some(args[i + 1].clone());
            }
            other => panic!("unknown arg {other}"),
        }
        i += 2;
    }

    if let Some(path) = input_hex {
        let text = std::fs::read_to_string(&path).expect("read input file");
        let bytes = decode_hex(text.trim());
        let names: Vec<&str> = if target == "all" {
            qexed_fuzz::TARGETS.iter().map(|(n, _)| *n).collect()
        } else {
            vec![target.as_str()]
        };
        let mut replay_panics = 0;
        for name in names {
            let result = panic::catch_unwind(AssertUnwindSafe(|| qexed_fuzz::run_target(name, &bytes)));
            if result.is_err() {
                replay_panics += 1;
            }
            stats_line(&format!("replay {name}: {}", if result.is_err() { "PANIC" } else { "OK" }));
        }
        if replay_panics > 0 {
            panic!("{replay_panics} target(s) panic on replay of {path}");
        }
        return;
    }

    let names: Vec<&str> = if target == "all" {
        qexed_fuzz::TARGETS.iter().map(|(n, _)| *n).collect()
    } else {
        vec![target.as_str()]
    };

    let started = Instant::now();
    let mut total_panics = 0_u64;
    let mut total_iters = 0_u64;
    for name in names {
        let mut rng = qexed_fuzz::Rng::new(seed);
        let mut panics = 0_u64;
        let mut done = 0_u64;
        for iter in 0..iters {
            if max_secs > 0 && started.elapsed() > Duration::from_secs(max_secs) {
                break;
            }
            let data = qexed_fuzz::next_input(&mut rng);
            let result = panic::catch_unwind(AssertUnwindSafe(|| qexed_fuzz::run_target(name, &data)));
            if result.is_err() {
                panics += 1;
                let path = format!("crashes/{name}.{seed}.{iter}.hex");
                let _ = std::fs::create_dir_all("crashes");
                let _ = std::fs::write(&path, encode_hex(&data));
                stats_line(&format!("{name}: panic at iter {iter}, input saved to {path}"));
            }
            done += 1;
        }
        total_iters += done;
        total_panics += panics;
        stats_line(&format!("{name}: {done} iters, {panics} panics"));
    }

    stats_line(&format!(
        "target={target} seed={seed} total: {total_iters} iters in {:?}, {total_panics} panics",
        started.elapsed()
    ));
    if total_panics > 0 {
        panic!("{total_panics} fuzz panics in target {target}");
    }
}

fn stats_line(message: &str) {
    let _ = std::fs::create_dir_all("crashes");
    let mut text = std::fs::read_to_string("crashes/stats.txt").unwrap_or_default();
    text.push_str(message);
    text.push('\n');
    let _ = std::fs::write("crashes/stats.txt", text);
}

fn encode_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn decode_hex(text: &str) -> Vec<u8> {
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).expect("valid hex"))
        .collect()
}
