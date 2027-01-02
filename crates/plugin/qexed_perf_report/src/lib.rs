//! Qexed 性能报告生成器：真实硬件/内存/核心数采集 + playworld_bench/JSON 场景聚合 +
//! 跨平台轻量采样 CPU 火焰图，输出机器可读 JSON 与人类可读 Markdown/HTML。
//!
//! 同时提供内置插件 [`plugin::QexedPerfReportPlugin`]（`/perf` 统计指令）与
//! [`perf_snapshot`] 游戏内统计 API，二者复用同一套真实采样与报告管线。

pub mod env;
pub mod flamegraph;
pub mod input;
pub mod model;
pub mod plugin;
pub mod profiler;
pub mod report;
mod sampler_backend;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::Builder as ThreadBuilder;
use std::time::{Duration, Instant};

use input::BenchConfig;
use profiler::{OfflineProfilers, PhaseGuard, ProfileResult, Sampler};
use report::{OutputPaths, PerfReport};

pub use plugin::{PerfSnapshot, PerfSnapshotData, perf_snapshot, perf_snapshot_data};

#[derive(Debug, Clone)]
pub struct GenerateOptions {
    pub out_dir: PathBuf,
    pub inputs: Vec<PathBuf>,
    /// Some 时运行真实 `playworld_bench` 场景；None 且无 inputs 时运行默认 smoke 场景。
    pub bench: Option<BenchConfig>,
    /// 为 true 时即使无 inputs 也不运行默认 smoke 场景。
    pub no_default_bench: bool,
    pub sample_hz: u32,
    pub max_samples: usize,
}

impl Default for GenerateOptions {
    fn default() -> Self {
        Self {
            out_dir: PathBuf::from("reports/perf"),
            inputs: Vec::new(),
            bench: None,
            no_default_bench: false,
            sample_hz: 100,
            max_samples: 600,
        }
    }
}

pub struct Generated {
    pub report: PerfReport,
    pub paths: OutputPaths,
    pub bench_jsonl: Option<String>,
}

/// 采集并生成完整报告（采样器覆盖真实场景执行区间）。
pub fn generate(options: &GenerateOptions) -> Result<Generated, String> {
    generate_inner(options, None, None)
}

/// 有界采样版本：采样器至多运行 `duration`，且 `cancel` 置位时立即停止。
///
/// 供服务进程内 `/perf` 在后台线程调用，保证不阻塞游戏 tick 与插件关闭。
pub fn generate_bounded(
    options: &GenerateOptions,
    duration: Duration,
    cancel: Arc<AtomicBool>,
) -> Result<Generated, String> {
    generate_inner(
        options,
        Some(duration.max(Duration::from_millis(1))),
        Some(cancel),
    )
}

fn generate_inner(
    options: &GenerateOptions,
    duration: Option<Duration>,
    cancel: Option<Arc<AtomicBool>>,
) -> Result<Generated, String> {
    if cancel
        .as_ref()
        .is_some_and(|flag| flag.load(Ordering::Relaxed))
    {
        return Err("perf sampling cancelled".to_string());
    }
    let offline = profiler::detect_offline_profilers();
    let bench_cfg = options.bench.clone().or_else(|| {
        if options.inputs.is_empty() && !options.no_default_bench {
            Some(BenchConfig::default())
        } else {
            None
        }
    });

    // 被测负载与采样器准备并行启动：Windows 线程枚举（Toolhelp32Snapshot）在繁忙系统上可能耗时数百毫秒，
    // 若等枚举完成再启动负载，短时有界采样窗口内真实负载线程尚未创建，可能采不到任何样本。
    let collect_inputs = options.inputs.clone();
    let collect_cancel = cancel.clone();
    let collect_handle = ThreadBuilder::new()
        .name("qexed-perf-collect".to_string())
        .spawn(move || -> Result<(Vec<model::ScenarioEntry>, Vec<String>, Option<String>), String> {
            crate::sampler_backend::register_workload_thread();
            let mut sources = Vec::new();
            let mut scenarios = Vec::new();
            let mut bench_jsonl = None;
            if let Some(cfg) = &bench_cfg {
                if collect_cancel
                    .as_ref()
                    .is_some_and(|flag| flag.load(Ordering::Relaxed))
                {
                    return Err("perf sampling cancelled".to_string());
                }
                let _phase = PhaseGuard::new(&format!("bench:{}", cfg.scenario));
                let (entries, jsonl) = input::run_bench_in_process(cfg)?;
                bench_jsonl = Some(jsonl);
                sources.push(format!("playworld_bench(in-process:{})", cfg.scenario));
                scenarios.extend(entries);
            }
            let _phase = PhaseGuard::new("input-parse");
            for path in &collect_inputs {
                let entries = input::read_input_file(path)?;
                sources.push(format!("json-input:{}", path.display()));
                scenarios.extend(entries);
            }
            Ok((scenarios, sources, bench_jsonl))
        })
        .map_err(|err| format!("spawn perf collect thread: {err}"))?;

    let sampler = Sampler::start(options.sample_hz, options.max_samples);
    let stop = sampler.stop_handle();

    // 有界采样看门狗：无论被测负载是否结束，采样器至多运行 duration。
    let watchdog = duration.map(|limit| {
        let stop = stop.clone();
        std::thread::Builder::new()
            .name("perf-sample-watchdog".to_string())
            .spawn(move || {
                let deadline = Instant::now() + limit;
                while !stop.load(Ordering::Relaxed) && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(10));
                }
                stop.store(true, Ordering::Relaxed);
            })
            .expect("spawn perf sample watchdog")
    });
    // 取消监视：插件清理时置位 cancel 即可提前终止采样。
    let cancel_monitor = cancel.as_ref().map(|flag| {
        let stop = stop.clone();
        let flag = flag.clone();
        std::thread::Builder::new()
            .name("perf-sample-cancel".to_string())
            .spawn(move || {
                while !stop.load(Ordering::Relaxed) && !flag.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(10));
                }
                stop.store(true, Ordering::Relaxed);
            })
            .expect("spawn perf sample cancel monitor")
    });

    // 有界模式等待看门狗到达采样时长上限后再停采样器（避免刚启动就被停止而零样本）；
    // 无界模式采样器覆盖整个被测负载执行区间。
    let (profile, collected) = if let Some(watchdog) = watchdog {
        let _ = watchdog.join();
        if let Some(cancel_monitor) = cancel_monitor {
            let _ = cancel_monitor.join();
        }
        let profile: ProfileResult = {
            let _phase = PhaseGuard::new("report-overhead");
            sampler.stop()
        };
        (
            profile,
            collect_handle
                .join()
                .map_err(|_| "perf collect thread panicked".to_string())?,
        )
    } else {
        let collected = collect_handle
            .join()
            .map_err(|_| "perf collect thread panicked".to_string())?;
        let profile: ProfileResult = {
            let _phase = PhaseGuard::new("report-overhead");
            sampler.stop()
        };
        (profile, collected)
    };
    let (scenarios, sources, bench_jsonl) = collected?;

    // 环境在被测负载结束后采集，使 process_peak_rss_gb 真实包含峰值。
    let environment = env::collect();
    let mut report = PerfReport::new(environment, scenarios, sources, &profile, offline);
    let paths = report.write_outputs(&profile, &options.out_dir, bench_jsonl.as_deref())?;
    Ok(Generated {
        report,
        paths,
        bench_jsonl,
    })
}

/// 从 JSON 文本构造报告（不运行采样器，用于离线已有 profile 数据的库调用场景）。
pub fn build_report_from_json(
    text: &str,
    label: &str,
    profile: &ProfileResult,
) -> Result<PerfReport, String> {
    let scenarios = input::parse_input_text(text, label)?;
    let environment = env::collect();
    let offline: OfflineProfilers = profiler::detect_offline_profilers();
    Ok(PerfReport::new(
        environment,
        scenarios,
        vec![label.to_string()],
        profile,
        offline,
    ))
}

pub fn write_report(
    report: &mut PerfReport,
    profile: &ProfileResult,
    out_dir: &Path,
) -> Result<OutputPaths, String> {
    report.write_outputs(profile, out_dir, None)
}
