//! 场景数据来源：用户/工具提供的 JSON（JSONL/数组/对象）与进程内真实 `playworld_bench`。

use std::fs;
use std::path::Path;

use qexed_bench_plugins::playworld_bench::options::Options as BenchOptionsInner;
use qexed_bench_plugins::playworld_bench::scenarios;

use crate::model::{ScenarioEntry, parse_scenario_json, scenario_from_json};

#[derive(Debug, Clone)]
pub struct BenchConfig {
    pub scenario: String,
    pub players: Vec<usize>,
    pub entities: Vec<usize>,
    pub chunks: Vec<usize>,
    pub ticks: u64,
    pub edits: usize,
    pub count: usize,
    pub iterations: usize,
    pub view_radius: i32,
    pub workers: usize,
    pub seed: i64,
}

impl Default for BenchConfig {
    fn default() -> Self {
        Self {
            scenario: "chunk-encode".to_string(),
            players: vec![1, 4],
            entities: vec![100, 1000],
            chunks: vec![1, 10, 100],
            ticks: 600,
            edits: 10_000,
            count: 32,
            iterations: 8,
            view_radius: 3,
            workers: std::thread::available_parallelism().map_or(1, |n| n.get().min(8)),
            seed: std::env::var("QEXED_WORLD_SEED")
                .ok()
                .and_then(|v| v.trim().parse::<i64>().ok())
                .unwrap_or(12_345),
        }
    }
}

pub const BENCH_SCENARIOS: &[&str] = &[
    "all",
    "chunk-encode",
    "chunk-stream",
    "block-edit-persist",
    "play-tick",
    "active-play",
    "chaos-play",
    "entity-sync",
    "external-bridge",
];

/// 在进程内运行真实 `playworld_bench` 场景，便于采样器直接采集其调用栈。
pub fn run_bench_in_process(config: &BenchConfig) -> Result<(Vec<ScenarioEntry>, String), String> {
    if !BENCH_SCENARIOS.contains(&config.scenario.as_str()) {
        return Err(format!(
            "unknown bench scenario `{}`; valid: {}",
            config.scenario,
            BENCH_SCENARIOS.join(", ")
        ));
    }
    let argv = vec![
        "qexed-perf-report".to_string(),
        "--bench-scenario".to_string(),
        config.scenario.clone(),
        "--count".to_string(),
        config.count.to_string(),
        "--iterations".to_string(),
        config.iterations.to_string(),
        "--players".to_string(),
        list_str(&config.players),
        "--entities".to_string(),
        list_str(&config.entities),
        "--chunks".to_string(),
        list_str(&config.chunks),
        "--ticks".to_string(),
        config.ticks.to_string(),
        "--edits".to_string(),
        config.edits.to_string(),
        "--view-radius".to_string(),
        config.view_radius.to_string(),
        "--workers".to_string(),
        config.workers.to_string(),
    ];
    let opt = BenchOptionsInner {
        scenarios: vec![config.scenario.clone()],
        players: config.players.clone(),
        players_set: true,
        entities: config.entities.clone(),
        entities_set: true,
        chunks: config.chunks.clone(),
        chunks_set: true,
        ticks: config.ticks,
        ticks_set: true,
        edits: config.edits,
        count: config.count,
        iterations: config.iterations,
        warmup: 1,
        view_radius: config.view_radius,
        view_radius_set: true,
        latency_ms: 0,
        error_every: 0,
        vanilla: false,
        spread: false,
        workers: config.workers.max(1),
        cold_start: false,
        json: true,
        strict: false,
        out: None,
        seed: config.seed,
        argv,
    };
    let reports = scenarios::run_all(&opt)?;
    let mut jsonl = String::new();
    let mut entries = Vec::new();
    for report in reports {
        let line = report.json_line();
        let value: serde_json::Value = serde_json::from_str(&line)
            .map_err(|e| format!("parse playworld_bench JSON line: {e}"))?;
        if let Some(entry) = scenario_from_json(&value, "playworld_bench(in-process)") {
            entries.push(entry);
        }
        jsonl.push_str(&line);
        jsonl.push('\n');
    }
    Ok((entries, jsonl))
}

fn list_str(values: &[usize]) -> String {
    values
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

pub fn read_input_file(path: &Path) -> Result<Vec<ScenarioEntry>, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("cannot read --input `{}`: {e}", path.display()))?;
    let label = format!("json-input:{}", path.display());
    parse_scenario_json(&text, &label)
}

/// 从 JSON 文本直接解析（供库调用方使用）。
pub fn parse_input_text(text: &str, label: &str) -> Result<Vec<ScenarioEntry>, String> {
    parse_scenario_json(text, label)
}
