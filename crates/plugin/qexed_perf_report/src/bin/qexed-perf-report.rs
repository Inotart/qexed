//! `qexed-perf-report`：Qexed 性能报告 CLI（仅通过 qexed_log 输出，禁止 println 系宏）。
//!
//! 默认行为：进程内运行真实 `playworld_bench` 轻量 `chunk-encode` 场景并在采样器下生成
//! `reports/perf/report.json`、`report.md`、`report.html`、`flamegraph.svg` 与 `flamegraph.folded`。
//!
//! 用法：
//! ```text
//! qexed-perf-report [--input PATH]... [--bench-scenario NAME] [--out-dir DIR]
//!   [--profile-hz N] [--max-samples N] [--no-default-bench] [--help]
//!   --bench-count N --bench-iterations N --bench-players 1,4 --bench-entities 100,1000
//!   --bench-chunks 1,10,100 --bench-ticks 600 --bench-edits 10000
//!   --bench-view-radius 3 --bench-workers 8
//! ```

use std::path::PathBuf;
use std::process;

use qexed_perf_report::input::{BENCH_SCENARIOS, BenchConfig};
use qexed_perf_report::report::summary_line;
use qexed_perf_report::{GenerateOptions, generate};

const USAGE: &str = "qexed-perf-report — Qexed 性能报告生成器

用法:
  qexed-perf-report [选项]

选项:
  --input PATH                  读取 playworld_bench JSONL / JSON 数组 / 单对象（可重复）
  --bench-scenario NAME         进程内运行真实 playworld_bench 场景并采样调用栈：
                                all|chunk-encode|chunk-stream|block-edit-persist|play-tick|
                                active-play|chaos-play|entity-sync|external-bridge
  --bench-count N               chunk-encode 区块样本总数（默认 32）
  --bench-iterations N          chunk-encode 每块编码轮数（默认 8）
  --bench-players LIST          玩家规模逗号列表（默认 1,4）
  --bench-entities LIST         实体规模逗号列表（默认 100,1000）
  --bench-chunks LIST           区块分布逗号列表（默认 1,10,100）
  --bench-ticks N               模拟 tick 数（默认 600）
  --bench-edits N               单方块编辑数（默认 10000）
  --bench-view-radius N         视距（默认 3）
  --bench-workers N             并行 worker 数（默认 min(可用核数,8)）
  --profile-hz N                采样频率（默认 100）
  --max-samples N               最大采样数（默认 600）
  --out-dir DIR                 输出目录（默认 reports/perf）
  --no-default-bench            无 --input/--bench-scenario 时不运行默认 smoke 场景
  --help                        显示本帮助

输出文件（不入库，建议将 reports/perf/ 加入 .gitignore）：
  report.json / report.md / report.html / flamegraph.svg / flamegraph.folded / flamegraph.html
  bench_scenarios.jsonl（运行进程内 bench 时保存原始场景 JSONL）";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut options = GenerateOptions::default();
    let mut bench_cfg = BenchConfig::default();
    let mut bench_explicit = false;
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--help" | "-h" => {
                qexed_log::stdout_line(USAGE);
                return;
            }
            "--input" => {
                let value = value(&args, &mut i, arg);
                options.inputs.push(PathBuf::from(value));
            }
            "--bench-scenario" => {
                let value = value(&args, &mut i, arg);
                if !BENCH_SCENARIOS.contains(&value.as_str()) {
                    qexed_log::stderr_line(&format!(
                        "unknown --bench-scenario `{value}`; valid: {}",
                        BENCH_SCENARIOS.join(", ")
                    ));
                    process::exit(2);
                }
                bench_cfg.scenario = value;
                bench_explicit = true;
            }
            "--bench-count" => bench_cfg.count = parse::<usize>(value(&args, &mut i, arg), arg),
            "--bench-iterations" => {
                bench_cfg.iterations = parse::<usize>(value(&args, &mut i, arg), arg)
            }
            "--bench-players" => bench_cfg.players = parse_list(value(&args, &mut i, arg), arg),
            "--bench-entities" => bench_cfg.entities = parse_list(value(&args, &mut i, arg), arg),
            "--bench-chunks" => bench_cfg.chunks = parse_list(value(&args, &mut i, arg), arg),
            "--bench-ticks" => bench_cfg.ticks = parse::<u64>(value(&args, &mut i, arg), arg),
            "--bench-edits" => bench_cfg.edits = parse::<usize>(value(&args, &mut i, arg), arg),
            "--bench-view-radius" => {
                bench_cfg.view_radius = parse::<i32>(value(&args, &mut i, arg), arg)
            }
            "--bench-workers" => bench_cfg.workers = parse::<usize>(value(&args, &mut i, arg), arg),
            "--profile-hz" => options.sample_hz = parse::<u32>(value(&args, &mut i, arg), arg),
            "--max-samples" => options.max_samples = parse::<usize>(value(&args, &mut i, arg), arg),
            "--out-dir" => options.out_dir = PathBuf::from(value(&args, &mut i, arg)),
            "--no-default-bench" => options.no_default_bench = true,
            other => {
                qexed_log::stderr_line(&format!("unknown option: {other} (use --help)"));
                process::exit(2);
            }
        }
        i += 1;
    }
    if bench_explicit {
        options.bench = Some(bench_cfg);
    }
    options.sample_hz = options.sample_hz.max(1);
    options.max_samples = options.max_samples.max(1);

    let generated = match generate(&options) {
        Ok(g) => g,
        Err(err) => {
            qexed_log::stderr_line(&format!("perf report error: {err}"));
            process::exit(1);
        }
    };
    qexed_log::stdout_line(&summary_line(&generated.paths, &generated.report));
}

fn value(args: &[String], index: &mut usize, arg: &str) -> String {
    *index += 1;
    args.get(*index).cloned().unwrap_or_else(|| {
        qexed_log::stderr_line(&format!("missing value for {arg}"));
        process::exit(2);
    })
}

fn parse<T: std::str::FromStr>(raw: String, arg: &str) -> T {
    raw.parse::<T>().unwrap_or_else(|_| {
        qexed_log::stderr_line(&format!("invalid value `{raw}` for {arg}"));
        process::exit(2);
    })
}

fn parse_list<T: std::str::FromStr>(raw: String, arg: &str) -> Vec<T> {
    raw.split(',')
        .map(|item| parse::<T>(item.trim().to_string(), arg))
        .collect()
}
