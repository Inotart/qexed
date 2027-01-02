//! 单行 JSON / 人类可读报告与元数据采集。

use serde_json::Value;
use serde_json::json;

use super::harness::{Samples, StatsSummary};

pub struct ScenarioReport {
    pub scenario: &'static str,
    pub elements: usize,
    pub ticks: u64,
    pub avg_ms: f64,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub p999_ms: f64,
    pub max_ms: f64,
    pub total_ms: f64,
    pub strict_limit_ms: Option<f64>,
    pub pass: bool,
    pub invariants_ok: bool,
    pub counters: Value,
    pub detail: String,
    pub meta: Value,
}

impl ScenarioReport {
    #[allow(clippy::too_many_arguments)]
    pub fn from_samples(
        scenario: &'static str,
        elements: usize,
        ticks: u64,
        stats: &StatsSummary,
        strict_limit_ms: Option<f64>,
        invariants_ok: bool,
        counters: Value,
        detail: impl Into<String>,
        meta: Value,
    ) -> Self {
        let pass =
            invariants_ok && strict_limit_ms.is_none_or(|limit| stats.p99_ms <= limit);
        Self {
            scenario,
            elements,
            ticks,
            avg_ms: stats.avg_ms,
            p50_ms: stats.p50_ms,
            p95_ms: stats.p95_ms,
            p99_ms: stats.p99_ms,
            p999_ms: stats.p999_ms,
            max_ms: stats.max_ms,
            total_ms: stats.total_ms,
            strict_limit_ms,
            pass,
            invariants_ok,
            counters,
            detail: detail.into(),
            meta,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn from_packed_samples(
        scenario: &'static str,
        elements: usize,
        ticks: u64,
        samples: &Samples,
        strict_limit_ms: Option<f64>,
        invariants_ok: bool,
        counters: Value,
        detail: impl Into<String>,
        meta: Value,
    ) -> Self {
        Self::from_samples(
            scenario,
            elements,
            ticks,
            &samples.summary(),
            strict_limit_ms,
            invariants_ok,
            counters,
            detail,
            meta,
        )
    }

    pub fn json_line(&self) -> String {
        let value = json!({
            "scenario": self.scenario,
            "elements": self.elements,
            "ticks": self.ticks,
            "avg_ms": self.avg_ms,
            "p50_ms": self.p50_ms,
            "p95_ms": self.p95_ms,
            "p99_ms": self.p99_ms,
            "p999_ms": self.p999_ms,
            "max_ms": self.max_ms,
            "total_ms": self.total_ms,
            "strict_limit_ms": self.strict_limit_ms,
            "pass": self.pass,
            "invariants_ok": self.invariants_ok,
            "counters": self.counters,
            "detail": self.detail,
            "meta": self.meta,
        });
        serde_json::to_string(&value).unwrap_or_else(|_| "{\"scenario\":\"ERROR\"}".to_string())
    }

    /// 生成单行报告（JSON 或人类可读格式），由调用方决定输出通道。
    pub fn format_line(&self, json: bool) -> String {
        if json {
            self.json_line()
        } else {
            format!(
                "[{}] elements={} ticks={} total={:.2}ms avg={:.4}ms p50={:.4}ms p99={:.4}ms p999={:.4}ms max={:.4}ms strict_limit={:?} invariants={} {} {}",
                self.scenario,
                self.elements,
                self.ticks,
                self.total_ms,
                self.avg_ms,
                self.p50_ms,
                self.p99_ms,
                self.p999_ms,
                self.max_ms,
                self.strict_limit_ms,
                self.invariants_ok,
                self.detail,
                if self.pass { "STRICT_OK" } else { "STRICT_FAIL" }
            )
        }
    }
}

pub fn base_meta(seed: i64, args: &[String]) -> Value {
    json!({
        "seed": seed,
        "args": args.join(" "),
        "version": env!("CARGO_PKG_VERSION"),
        "profile": if cfg!(debug_assertions) { "debug" } else { "release" },
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "cpus": std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0),
        "date": chrono::Utc::now().to_rfc3339(),
    })
}
