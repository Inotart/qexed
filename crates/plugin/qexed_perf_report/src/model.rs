//! 报告数据模型：场景规模、延迟分位、吞吐、门禁与摘要；兼容 playworld_bench JSONL 与用户 JSON。

use serde::Serialize;
use serde_json::{Map, Value};

pub const SCHEMA_VERSION: &str = "1.0";

#[derive(Debug, Clone, Serialize)]
pub struct InputScale {
    pub players: Option<u64>,
    pub chunks: Option<u64>,
    pub view_radius: Option<i64>,
    pub edits: Option<u64>,
    pub ticks: Option<u64>,
    pub entities: Option<u64>,
    pub elements: Option<u64>,
    pub iterations: Option<u64>,
    pub workers: Option<u64>,
    pub generated_chunks: Option<u64>,
    pub prewarmed_chunks: Option<u64>,
    pub rpc_calls: Option<u64>,
    pub bytes: Option<u64>,
    pub frames: Option<u64>,
    /// counters 中其余数值型规模指标（保留完整输入规模信息）。
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LatencyMs {
    pub avg: Option<f64>,
    pub p50: Option<f64>,
    pub p95: Option<f64>,
    pub p99: Option<f64>,
    pub p999: Option<f64>,
    pub max: Option<f64>,
    pub total: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Throughput {
    /// 20 TPS 上限下的估算 TPS（`tps_estimate` 或 `min(20, 1000/max(p99,50))`）。
    pub tps: Option<f64>,
    pub tps_basis: Option<String>,
    pub frames: Option<u64>,
    pub bytes: Option<u64>,
    pub write_amplification: Option<f64>,
    /// 由 `elements / (total_ms/1000)` 推导的操作/秒。
    pub derived_ops_per_sec: Option<f64>,
    pub derived_ops_basis: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Gate {
    pub strict_limit_ms: Option<f64>,
    pub strict_limit_basis: String,
    pub write_amplification_limit: Option<f64>,
    pub write_amplification_limit_basis: String,
    pub invariants_ok: Option<bool>,
    pub pass: bool,
    pub pass_basis: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScenarioEntry {
    pub scenario: String,
    pub source: String,
    pub input_scale: InputScale,
    pub latency_ms: LatencyMs,
    pub throughput: Throughput,
    pub gate: Gate,
    pub detail: Option<String>,
    pub raw_counters: Map<String, Value>,
    pub raw_meta: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub scenario_count: usize,
    pub passed: usize,
    pub failed: usize,
    pub all_passed: bool,
    pub worst_p99_ms: Option<f64>,
    pub min_tps: Option<f64>,
    pub total_frames: Option<u64>,
    pub total_bytes: Option<u64>,
}

pub fn summarize(scenarios: &[ScenarioEntry]) -> Summary {
    let passed = scenarios.iter().filter(|s| s.gate.pass).count();
    let failed = scenarios.len() - passed;
    let worst_p99_ms = scenarios
        .iter()
        .filter_map(|s| s.latency_ms.p99)
        .fold(None::<f64>, |acc, v| Some(acc.map_or(v, |a| a.max(v))));
    let min_tps = scenarios
        .iter()
        .filter_map(|s| s.throughput.tps)
        .fold(None::<f64>, |acc, v| Some(acc.map_or(v, |a| a.min(v))));
    let total_frames = sum_option_u64(scenarios.iter().map(|s| s.throughput.frames));
    let total_bytes = sum_option_u64(scenarios.iter().map(|s| s.throughput.bytes));
    Summary {
        scenario_count: scenarios.len(),
        passed,
        failed,
        all_passed: failed == 0 && !scenarios.is_empty(),
        worst_p99_ms,
        min_tps,
        total_frames,
        total_bytes,
    }
}

fn sum_option_u64(values: impl Iterator<Item = Option<u64>>) -> Option<u64> {
    let mut any = false;
    let mut sum = 0_u64;
    for v in values.flatten() {
        any = true;
        sum = sum.saturating_add(v);
    }
    any.then_some(sum)
}

fn as_obj(value: &Value) -> &Map<String, Value> {
    value.as_object().unwrap_or(&EMPTY_MAP)
}

static EMPTY_MAP: std::sync::LazyLock<Map<String, Value>> = std::sync::LazyLock::new(Map::new);

fn num(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

fn first_num(objects: &[&Map<String, Value>], keys: &[&str]) -> Option<f64> {
    keys.iter().find_map(|key| {
        objects
            .iter()
            .rev()
            .find_map(|obj| obj.get(*key).and_then(num))
    })
}

fn first_u64(objects: &[&Map<String, Value>], keys: &[&str]) -> Option<u64> {
    first_num(objects, keys).and_then(|v| {
        if v >= 0.0 {
            Some(v.round() as u64)
        } else {
            None
        }
    })
}

fn first_i64(objects: &[&Map<String, Value>], keys: &[&str]) -> Option<i64> {
    first_num(objects, keys).map(|v| v.round() as i64)
}

/// 从 `qexed-bench-playworld --json --out` 的单行 JSON 或用户自定义场景 JSON 构造条目。
pub fn scenario_from_json(value: &Value, source: &str) -> Option<ScenarioEntry> {
    let root = as_obj(value);
    let scenario = ["scenario", "name", "id", "bench"]
        .iter()
        .find_map(|key| root.get(*key).and_then(|v| v.as_str()))
        .map(str::to_string)?;

    let counters = root
        .get("counters")
        .map(as_obj)
        .cloned()
        .unwrap_or_default();
    let meta = root.get("meta").map(as_obj).cloned().unwrap_or_default();
    let params = meta.get("params").map(as_obj).cloned().unwrap_or_default();
    let latency_obj = root
        .get("latency_ms")
        .or_else(|| root.get("latency"))
        .map(as_obj)
        .cloned()
        .unwrap_or_default();
    let gate_obj = root.get("gate").map(as_obj).cloned().unwrap_or_default();

    let top = [root, &latency_obj, &counters, &params, &gate_obj];
    let latency_ms = LatencyMs {
        avg: first_num(&top, &["avg_ms", "avg"]),
        p50: first_num(
            &top,
            &["p50_ms", "p50", "tick_p50_ms", "player_on_tick_p50_ms"],
        ),
        p95: first_num(&top, &["p95_ms", "p95"]),
        p99: first_num(
            &top,
            &["p99_ms", "p99", "mspt_p99", "player_on_tick_p99_ms"],
        ),
        p999: first_num(&top, &["p999_ms", "p999", "player_on_tick_p999_ms"]),
        max: first_num(&top, &["max_ms", "max", "tick_max_ms"]),
        total: first_num(&top, &["total_ms", "total"]),
    };

    let canonical = [
        "players",
        "chunks",
        "view_radius",
        "edits",
        "ticks",
        "entities",
        "elements",
        "iterations",
        "workers",
        "generated",
        "prewarmed_chunks",
        "rpc_calls",
        "bytes",
        "frames",
        "alloc_count",
        "alloc_bytes",
        "encodes",
        "encoded_bytes_total",
        "written_bytes",
        "logical_nbt_bytes",
        "request_bytes",
        "response_bytes",
        "level_chunks",
        "block_updates",
        "moves",
        "failed_edits",
        "reload_checked",
        "reload_mismatches",
        "write_calls",
        "region_delta_bytes",
        "pvp_attacks",
        "mine_actions",
        "place_actions",
        "item_uses",
        "natural_mobs_spawned",
        "latency_ms",
        "error_every",
        "errors",
        "dedup_ok",
        "sent_chunks_ok",
        "write_amplification",
        "write_amplification_limit",
        "write_amplification_ok",
        "golden_match",
        "variant_sanity",
        "timeouts",
        "teleport_duplicates_per_player_tick",
        "slowest_ticks",
        "top_frames",
        "mspt_p99",
        "tps_estimate",
        "mode",
        "variants",
        "seed",
        "args",
        "version",
        "profile",
        "os",
        "arch",
        "cpus",
        "date",
    ];
    let mut extra = Map::new();
    for (key, value) in &counters {
        if !canonical.contains(&key.as_str()) && num(value).is_some() {
            extra.insert(key.clone(), value.clone());
        }
    }
    let scale_objects = [root, &counters, &params];
    let input_scale = InputScale {
        players: first_u64(&scale_objects, &["players"]),
        chunks: first_u64(&scale_objects, &["chunks"]),
        view_radius: first_i64(&scale_objects, &["view_radius"]),
        edits: first_u64(&scale_objects, &["edits"]),
        ticks: first_u64(&scale_objects, &["ticks"]),
        entities: first_u64(&scale_objects, &["entities"]),
        elements: first_u64(&scale_objects, &["elements"]),
        iterations: first_u64(&scale_objects, &["iterations"]),
        workers: first_u64(&scale_objects, &["workers"]),
        generated_chunks: first_u64(&scale_objects, &["generated"]),
        prewarmed_chunks: first_u64(&scale_objects, &["prewarmed_chunks"]),
        rpc_calls: first_u64(&scale_objects, &["rpc_calls"]),
        bytes: first_u64(&scale_objects, &["bytes", "written_bytes"]),
        frames: first_u64(&scale_objects, &["frames"]),
        extra,
    };

    let (tps, tps_basis) = if let Some(v) = first_num(&[root, &counters], &["tps_estimate", "tps"])
    {
        (
            Some(v),
            Some("counters.tps_estimate / input.tps".to_string()),
        )
    } else {
        latency_ms
            .p99
            .map(|p99| {
                (
                    Some(20.0_f64.min(1000.0 / p99.max(50.0))),
                    Some(
                        "derived: min(20, 1000/max(p99_ms,50))，与 play-tick 口径一致".to_string(),
                    ),
                )
            })
            .unwrap_or((None, None))
    };

    let amp = first_num(&[root, &counters], &["write_amplification"]);
    let (amp_limit, amp_limit_basis) = if let Some(v) = first_num(
        &[root, &counters, &gate_obj],
        &["write_amplification_limit"],
    ) {
        (
            Some(v),
            "input/counters.write_amplification_limit".to_string(),
        )
    } else if counters.get("mode").and_then(|v| v.as_str()) == Some("cached") {
        (
            Some(2.0),
            "playworld_bench cached 模式硬门禁 2.0×（PLAYWORLD_BENCH.md）".to_string(),
        )
    } else {
        (None, "未声明写放大门禁".to_string())
    };

    let (strict_limit_ms, strict_limit_basis) =
        if let Some(v) = first_num(&[root, &gate_obj], &["strict_limit_ms"]) {
            (Some(v), "input.strict_limit_ms".to_string())
        } else if let Some(v) = latency_obj.get("strict_limit_ms").and_then(num) {
            (Some(v), "input.latency_ms.strict_limit_ms".to_string())
        } else {
            (
                None,
                "未声明 p99 门禁阈值（只统计，不判定通过）".to_string(),
            )
        };

    let invariants_ok = ["invariants_ok", "invariants"].iter().find_map(|key| {
        root.get(*key)
            .or_else(|| gate_obj.get(*key))
            .and_then(Value::as_bool)
    });
    let input_pass = root
        .get("pass")
        .or_else(|| gate_obj.get("pass"))
        .and_then(Value::as_bool);
    let p99_ok = strict_limit_ms.is_none_or(|limit| latency_ms.p99.is_none_or(|p99| p99 <= limit));
    let amp_ok = amp_limit.is_none_or(|limit| amp.is_none_or(|a| a <= limit));
    let invariants_gate_ok = invariants_ok != Some(false);
    let computed_pass = p99_ok && amp_ok && invariants_gate_ok && latency_ms.p99.is_some();
    let (pass, pass_basis) = match input_pass {
        Some(v) => (
            v && computed_pass,
            "input.pass 与本地复算(p99/写放大/不变量)取交集".to_string(),
        ),
        None => (
            computed_pass,
            "computed: p99<=strict_limit_ms && write_amplification<=limit && invariants_ok!=false"
                .to_string(),
        ),
    };

    let (derived_ops_per_sec, derived_ops_basis) = match (input_scale.elements, latency_ms.total) {
        (Some(elements), Some(total_ms)) if total_ms > 0.0 => (
            Some(elements as f64 / (total_ms / 1000.0)),
            Some("elements / (total_ms/1000)".to_string()),
        ),
        _ => (None, None),
    };

    let detail = root
        .get("detail")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .or_else(|| {
            root.get("message")
                .and_then(|v| v.as_str())
                .map(str::to_string)
        });

    let scale_bytes = input_scale.bytes;
    let scale_frames = input_scale.frames;
    Some(ScenarioEntry {
        scenario,
        source: source.to_string(),
        input_scale,
        latency_ms,
        throughput: Throughput {
            tps,
            tps_basis,
            frames: scale_frames,
            bytes: scale_bytes,
            write_amplification: amp,
            derived_ops_per_sec,
            derived_ops_basis,
        },
        gate: Gate {
            strict_limit_ms,
            strict_limit_basis,
            write_amplification_limit: amp_limit,
            write_amplification_limit_basis: amp_limit_basis,
            invariants_ok,
            pass,
            pass_basis,
        },
        detail,
        raw_counters: counters,
        raw_meta: meta,
    })
}

/// 解析 JSONL（每行一个对象）、JSON 数组、单对象或 `{"scenarios":[...]}`。
pub fn parse_scenario_json(text: &str, source: &str) -> Result<Vec<ScenarioEntry>, String> {
    let trimmed = text.trim().trim_start_matches('\u{feff}');
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let mut values = Vec::new();
    if let Ok(parsed) = serde_json::from_str::<Value>(trimmed) {
        match parsed {
            Value::Array(arr) => values.extend(arr),
            Value::Object(_) => values.push(parsed),
            _ => return Err(format!("{source}: expected JSON object/array")),
        }
    } else {
        // JSONL：逐行解析（整份文本并非单个合法 JSON 值时）
        for (idx, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let parsed: Value = serde_json::from_str(line)
                .map_err(|e| format!("{source}:{idx}: invalid JSON line: {e}"))?;
            values.push(parsed);
        }
    }
    let mut entries = Vec::new();
    for value in values {
        if let Some(list) = value.get("scenarios").and_then(Value::as_array) {
            for item in list {
                if let Some(entry) = scenario_from_json(item, source) {
                    entries.push(entry);
                }
            }
        } else if let Some(entry) = scenario_from_json(&value, source) {
            entries.push(entry);
        }
    }
    Ok(entries)
}
