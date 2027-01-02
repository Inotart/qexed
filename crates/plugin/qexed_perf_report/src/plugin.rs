//! `qexed.perf.report`：内置性能统计插件（`/perf` 指令）与游戏内统一统计快照 API。
//!
//! - `/perf sample [seconds] [hz]`：后台线程触发**真实进程内采样**（复用 `generate_bounded` /
//!   `profiler` / `sampler_backend` / `report`），有界 ≤2s，不阻塞游戏 tick；
//! - `/perf status [request_id]`：查询采样进度与当前统计快照；
//! - `/perf report [request_id]`：返回最近完成的统计快照（含报告输出路径）；
//! - [`perf_snapshot`] / [`perf_snapshot_data`]：与 `/perf` 共用同一统计路径的 JSON / 结构化入口，
//!   供 PlayWorld 玩家指令与外部事件桥调用。
//!
//! 统计口径如实标注：仅用户态轻量采样，不含内核栈与硬件性能计数器，不伪造火焰图。

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use qexed_kernel::{KernelError, Plugin, PluginContext, PluginManifest};
use qexed_sdk_core::{CoreSdk, ServerCommand};
use serde::Serialize;
use serde_json::json;

use crate::env::{self, Environment};
use crate::input::BenchConfig;
use crate::model::{Gate, InputScale, LatencyMs, Summary};
use crate::profiler::Symbolication;
use crate::report::OutputPaths;
use crate::{GenerateOptions, Generated, generate_bounded};

/// 插件 id（与 `plugin.toml` 一致）。
pub const PLUGIN_ID: &str = "qexed.perf.report";
/// 统计指令名。
pub const COMMAND_NAME: &str = "perf";
/// 统计快照 schema 版本。
pub const SNAPSHOT_SCHEMA_VERSION: &str = "1.0";
/// 默认采样时长（秒）。
pub const DEFAULT_SAMPLE_SECONDS: f64 = 1.0;
/// 单次采样时长上限（秒）：保证有界、不阻塞游戏 tick。
pub const MAX_SAMPLE_SECONDS: f64 = 2.0;
/// 默认采样频率（Hz）。
pub const DEFAULT_SAMPLE_HZ: u32 = 100;
/// 采样频率上限（Hz）。
pub const MAX_SAMPLE_HZ: u32 = 1000;
/// 默认报告输出目录。
pub const DEFAULT_OUT_DIR: &str = "reports/perf";
/// 命令用法。
pub const USAGE: &str =
    "/perf sample [seconds] [hz] | /perf report [request_id] | /perf status [request_id]";
/// 统计口径限制（与报告内限制一致，不伪造火焰图）。
pub const LIMITATIONS: &str = "用户态轻量采样（Windows StackWalk64 / Unix SIGPROF + backtrace），非 perf/eBPF/DTrace；不含内核栈、硬件性能计数器与精确指令级归因；极短负载样本量有限，无样本时不生成火焰图。";

static GLOBAL_CONTROLLER: std::sync::LazyLock<Arc<PerfController>> =
    std::sync::LazyLock::new(|| Arc::new(PerfController::new()));

/// 游戏内/控制台共用的统计快照（结构化 JSON 可序列化）。
#[derive(Debug, Clone, Serialize)]
pub struct PerfSnapshot {
    pub schema_version: &'static str,
    /// 快照状态：`idle` | `running` | `completed` | `failed`。
    pub status: String,
    pub request_id: Option<u64>,
    pub generated_at: Option<String>,
    /// 真实硬件与运行时环境（核心数、总内存、进程 RSS / 峰值内存 GB 等）。
    pub hardware: Option<Environment>,
    /// 场景汇总（通过 / 失败数量、最差 p99、最低估算 TPS）。
    pub summary: Option<Summary>,
    /// 最差 p99 场景的实测延迟指标（avg/p50/p95/p99/p999/max/total，ms）。
    pub latency_ms: Option<LatencyMs>,
    /// [`Self::latency_ms`] 的来源场景。
    pub latency_basis: Option<String>,
    /// 门禁汇总（对应场景的完整门禁见 [`Self::scenarios`]）。
    pub gate: Option<GateSummary>,
    /// 各场景输入规模、延迟分位与门禁结果。
    pub scenarios: Vec<ScenarioSnapshot>,
    /// 真实采样器信息。
    pub profiler: Option<ProfilerSnapshot>,
    /// 报告输出路径（JSON / Markdown / HTML / SVG / folded / bench_jsonl）。
    pub report_paths: Option<OutputPaths>,
    /// 采样精度限制说明。
    pub limitations: Vec<String>,
    pub note: Option<String>,
    pub error: Option<String>,
}

/// 兼容别名：结构化快照数据。
pub type PerfSnapshotData = PerfSnapshot;

#[derive(Debug, Clone, Serialize)]
pub struct GateSummary {
    pub passed: usize,
    pub failed: usize,
    pub all_passed: bool,
    pub worst_p99_ms: Option<f64>,
    pub strict_limit_ms: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScenarioSnapshot {
    pub scenario: String,
    pub source: String,
    pub input_scale: InputScale,
    pub latency_ms: LatencyMs,
    pub gate: Gate,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProfilerSnapshot {
    pub backend: String,
    pub sample_hz: u32,
    pub samples_collected: usize,
    pub elapsed_ms: u64,
    pub symbolication: Symbolication,
    pub named_frames: u64,
    pub address_frames: u64,
}

impl PerfSnapshot {
    /// 从真实生成的报告构造统计快照。
    pub fn from_generated(generated: &Generated, request_id: u64) -> Self {
        let report = &generated.report;
        let worst = report
            .scenarios
            .iter()
            .max_by(|a, b| {
                a.latency_ms
                    .p99
                    .unwrap_or(f64::NEG_INFINITY)
                    .total_cmp(&b.latency_ms.p99.unwrap_or(f64::NEG_INFINITY))
            });
        let latency_basis = worst.map(|s| format!("worst_p99_scenario:{}", s.scenario));
        let gate = Some(GateSummary {
            passed: report.summary.passed,
            failed: report.summary.failed,
            all_passed: report.summary.all_passed,
            worst_p99_ms: report.summary.worst_p99_ms,
            strict_limit_ms: worst.and_then(|s| s.gate.strict_limit_ms),
        });
        Self {
            schema_version: SNAPSHOT_SCHEMA_VERSION,
            status: "completed".to_string(),
            request_id: Some(request_id),
            generated_at: Some(report.generated_at.clone()),
            hardware: Some(report.environment.clone()),
            summary: Some(report.summary.clone()),
            latency_ms: worst.map(|s| s.latency_ms.clone()),
            latency_basis,
            gate,
            scenarios: report
                .scenarios
                .iter()
                .map(|s| ScenarioSnapshot {
                    scenario: s.scenario.clone(),
                    source: s.source.clone(),
                    input_scale: s.input_scale.clone(),
                    latency_ms: s.latency_ms.clone(),
                    gate: s.gate.clone(),
                })
                .collect(),
            profiler: Some(ProfilerSnapshot {
                backend: report.profiler.backend.clone(),
                sample_hz: report.profiler.sample_hz,
                samples_collected: report.profiler.samples_collected,
                elapsed_ms: report.profiler.elapsed_ms,
                symbolication: report.profiler.symbolication,
                named_frames: report.profiler.named_frames,
                address_frames: report.profiler.address_frames,
            }),
            report_paths: Some(generated.paths.clone()),
            limitations: report.profiler.limitations.clone(),
            note: Some(
                "真实进程内采样；仅用户态轻量采样，不含内核栈/硬件性能计数器，不伪造火焰图"
                    .to_string(),
            ),
            error: None,
        }
    }
}

struct SamplingJob {
    id: u64,
    seconds: f64,
    hz: u32,
    started_at: Instant,
    cancel: Arc<AtomicBool>,
    handle: JoinHandle<Result<Generated, String>>,
}

struct CompletedRun {
    snapshot: PerfSnapshot,
}

#[derive(Default)]
struct ControllerState {
    next_id: u64,
    active: Option<SamplingJob>,
    last: Option<CompletedRun>,
    last_error: Option<String>,
}

/// 有界后台采样控制器：负责请求 ID、状态查询与清理终止。
#[derive(Clone)]
pub struct PerfController {
    state: Arc<Mutex<ControllerState>>,
    out_dir: Arc<Mutex<Option<PathBuf>>>,
}

impl Default for PerfController {
    fn default() -> Self {
        Self::new()
    }
}

impl PerfController {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(ControllerState::default())),
            out_dir: Arc::new(Mutex::new(None)),
        }
    }

    /// 指定报告输出目录（测试或自定义部署使用；生产默认 `QEXED_PERF_REPORT_DIR` / `reports/perf`）。
    pub fn with_out_dir(out_dir: impl Into<PathBuf>) -> Self {
        Self {
            state: Arc::new(Mutex::new(ControllerState::default())),
            out_dir: Arc::new(Mutex::new(Some(out_dir.into()))),
        }
    }

    /// 通过核心配置事件更新报告输出目录（无需插件直接使用 TOML 库）。
    pub fn set_out_dir(&self, out_dir: impl Into<PathBuf>) {
        let mut guard = self.out_dir.lock().unwrap_or_else(|err| err.into_inner());
        *guard = Some(out_dir.into());
    }

    fn out_dir(&self) -> PathBuf {
        self.out_dir
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .clone()
            .unwrap_or_else(|| {
                std::env::var("QEXED_PERF_REPORT_DIR")
                    .ok()
                    .filter(|v| !v.trim().is_empty())
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from(DEFAULT_OUT_DIR))
            })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, ControllerState> {
        self.state.lock().unwrap_or_else(|err| err.into_inner())
    }

    /// 当前统计快照（结构化），与 `/perf` 共用同一统计路径。
    pub fn snapshot(&self) -> PerfSnapshot {
        let mut state = self.lock();
        Self::reap_locked(&mut state);
        if let Some(job) = &state.active {
            let mut snap = state
                .last
                .as_ref()
                .map(|run| run.snapshot.clone())
                .unwrap_or_else(Self::idle_snapshot);
            snap.status = "running".to_string();
            snap.request_id = Some(job.id);
            snap.note = Some(format!(
                "后台采样进行中（request_id={}，最多 {:.2}s / {} Hz，不阻塞游戏 tick）；完成后用 /perf status 与 /perf report 查看结果。{}",
                job.id, job.seconds, job.hz, LIMITATIONS
            ));
            return snap;
        }
        if let Some(run) = &state.last {
            return run.snapshot.clone();
        }
        let mut snap = Self::idle_snapshot();
        if let Some(err) = &state.last_error {
            snap.status = "failed".to_string();
            snap.error = Some(err.clone());
        }
        snap
    }

    /// 游戏内统计 JSON 字符串入口。
    pub fn snapshot_json(&self) -> String {
        serde_json::to_string(&self.snapshot()).unwrap_or_else(|_| "{}".to_string())
    }

    fn idle_snapshot() -> PerfSnapshot {
        // 报告生成时始终调用 env::collect() 采集真实峰值；空闲快照缓存首次真实环境，
        // 避免每次查询快照都启动 rustc 子进程影响冷路径响应。
        static IDLE_ENV: std::sync::OnceLock<Environment> = std::sync::OnceLock::new();
        let hardware = IDLE_ENV.get_or_init(env::collect).clone();
        PerfSnapshot {
            schema_version: SNAPSHOT_SCHEMA_VERSION,
            status: "idle".to_string(),
            request_id: None,
            generated_at: Some(hardware.generated_at.clone()),
            hardware: Some(hardware),
            summary: None,
            latency_ms: None,
            latency_basis: None,
            gate: None,
            scenarios: Vec::new(),
            profiler: None,
            report_paths: None,
            limitations: vec![LIMITATIONS.to_string()],
            note: Some("尚未运行采样；使用 /perf sample 触发真实进程内有界采样".to_string()),
            error: None,
        }
    }

    fn reap_locked(state: &mut ControllerState) {
        let finished = state
            .active
            .as_ref()
            .is_some_and(|job| job.handle.is_finished());
        if !finished {
            return;
        }
        let Some(job) = state.active.take() else {
            return;
        };
        match job.handle.join() {
            Ok(Ok(generated)) => {
                state.last = Some(CompletedRun {
                    snapshot: PerfSnapshot::from_generated(&generated, job.id),
                });
                state.last_error = None;
            }
            Ok(Err(err)) => {
                state.last_error = Some(err);
            }
            Err(_) => {
                state.last_error = Some("perf sampling thread panicked".to_string());
            }
        }
    }

    /// 启动一次后台有界采样，立即返回（不等待采样完成）。
    pub fn start_sample(&self, seconds: f64, hz: u32) -> Result<u64, String> {
        if !seconds.is_finite() || seconds <= 0.0 {
            return Err("seconds 必须为有限正数".to_string());
        }
        if hz == 0 || hz > MAX_SAMPLE_HZ {
            return Err(format!("hz 必须在 1..={MAX_SAMPLE_HZ} 之间"));
        }
        let seconds = seconds.min(MAX_SAMPLE_SECONDS);
        let max_samples = ((seconds * hz as f64).ceil() as usize).max(1);
        let options = GenerateOptions {
            out_dir: self.out_dir(),
            inputs: Vec::new(),
            bench: Some(BenchConfig::default()),
            no_default_bench: false,
            sample_hz: hz,
            max_samples,
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let duration = Duration::from_secs_f64(seconds);
        let job_cancel = cancel.clone();
        let handle = thread::Builder::new()
            .name("qexed-perf-sample".to_string())
            .spawn(move || generate_bounded(&options, duration, job_cancel))
            .map_err(|err| format!("spawn perf sample thread: {err}"))?;
        let mut state = self.lock();
        Self::reap_locked(&mut state);
        if let Some(job) = &state.active
            && !job.handle.is_finished()
        {
            drop(state);
            let _ = handle.join();
            return Err("已有采样进行中，请先 /perf status 或等待完成".to_string());
        }
        let id = state.next_id;
        state.next_id = state.next_id.saturating_add(1);
        state.active = Some(SamplingJob {
            id,
            seconds,
            hz,
            started_at: Instant::now(),
            cancel,
            handle,
        });
        Ok(id)
    }

    /// 停止后台采样并注销运行状态（插件清理/禁用调用）。
    pub fn stop_all(&self) {
        let job = {
            let mut state = self.lock();
            state.active.take()
        };
        if let Some(job) = job {
            job.cancel.store(true, Ordering::Relaxed);
            let _ = job.handle.join();
        }
    }

    /// 处理 `/perf` 参数，返回 JSON 文本。
    pub fn handle_command(&self, args: &[&str]) -> String {
        let Some(action) = args.first().copied() else {
            return self.status_response(None);
        };
        match action {
            "sample" => self.sample_response(args),
            "status" => {
                if args.len() > 2 {
                    return Self::error_response("status 仅接受一个可选 request_id", None);
                }
                self.with_optional_id(args.get(1).copied(), Self::status_response)
            }
            "report" => {
                if args.len() > 2 {
                    return Self::error_response("report 仅接受一个可选 request_id", None);
                }
                self.with_optional_id(args.get(1).copied(), Self::report_response)
            }
            other => Self::error_response(
                &format!("未知子命令 `{other}`；用法：{USAGE}"),
                Some(args),
            ),
        }
    }

    fn with_optional_id(
        &self,
        raw: Option<&str>,
        handler: impl FnOnce(&Self, Option<u64>) -> String,
    ) -> String {
        match raw {
            Some(text) => match text.parse::<u64>() {
                Ok(id) => handler(self, Some(id)),
                Err(_) => Self::error_response("request_id 必须为正整数", None),
            },
            None => handler(self, None),
        }
    }

    fn sample_response(&self, args: &[&str]) -> String {
        if args.len() > 3 {
            return Self::error_response("sample 仅接受 [seconds] [hz]", Some(args));
        }
        let seconds = match args.get(1).copied() {
            Some(raw) => match raw.parse::<f64>() {
                Ok(v) if v.is_finite() && v > 0.0 => v,
                _ => return Self::error_response("seconds 必须为有限正数", Some(args)),
            },
            None => DEFAULT_SAMPLE_SECONDS,
        };
        let hz = match args.get(2).copied() {
            Some(raw) => match raw.parse::<u32>() {
                Ok(v) if (1..=MAX_SAMPLE_HZ).contains(&v) => v,
                _ => {
                    return Self::error_response(
                        &format!("hz 必须为 1..={MAX_SAMPLE_HZ} 的整数"),
                        Some(args),
                    )
                }
            },
            None => DEFAULT_SAMPLE_HZ,
        };
        let clamped = seconds > MAX_SAMPLE_SECONDS;
        let effective_seconds = seconds.min(MAX_SAMPLE_SECONDS);
        match self.start_sample(effective_seconds, hz) {
            Ok(id) => {
                let snapshot = self.snapshot();
                json!({
                    "action": "sample",
                    "request_id": id,
                    "status": "running",
                    "seconds": effective_seconds,
                    "hz": hz,
                    "clamped": clamped,
                    "max_samples": ((effective_seconds * hz as f64).ceil() as usize).max(1),
                    "out_dir": self.out_dir().to_string_lossy(),
                    "limitations": LIMITATIONS,
                    "note": "后台线程有界采样（<=2s），不阻塞游戏 tick；完成后用 /perf status 与 /perf report 查看真实结果。",
                    "snapshot": snapshot,
                })
                .to_string()
            }
            Err(err) => Self::error_response(&err, Some(args)),
        }
    }

    fn status_response(&self, request_id: Option<u64>) -> String {
        let mut state = self.lock();
        Self::reap_locked(&mut state);
        let active_info = state.active.as_ref().and_then(|job| {
            request_id.is_none_or(|id| id == job.id).then(|| {
                (
                    "running",
                    Some(job.id),
                    Some(job.started_at.elapsed().as_millis() as u64),
                )
            })
        });
        let last_info = state.last.as_ref().and_then(|run| {
            request_id
                .is_none_or(|id| run.snapshot.request_id == Some(id))
                .then_some(("completed", run.snapshot.request_id, None))
        });
        let result = active_info.or(last_info);
        drop(state);
        let Some((state_name, id, elapsed_ms)) = result else {
            return Self::error_response(
                &format!("未知 request_id={}", request_id.unwrap_or_default()),
                None,
            );
        };
        let snapshot = self.snapshot();
        json!({
            "action": "status",
            "request_id": id,
            "status": state_name,
            "elapsed_ms": elapsed_ms,
            "snapshot": snapshot,
        })
        .to_string()
    }

    fn report_response(&self, request_id: Option<u64>) -> String {
        let mut state = self.lock();
        Self::reap_locked(&mut state);
        let active_id = state.active.as_ref().map(|job| job.id);
        let latest = state.last.as_ref().map(|run| run.snapshot.clone());
        drop(state);
        if let Some(id) = request_id {
            if active_id == Some(id) {
                return self.status_response(Some(id));
            }
            return match latest.filter(|snap| snap.request_id == Some(id)) {
                Some(snapshot) => json!({
                    "action": "report",
                    "request_id": id,
                    "status": "completed",
                    "snapshot": snapshot,
                })
                .to_string(),
                None => Self::error_response(&format!("未知或未完成的 request_id={id}"), None),
            };
        }
        if let Some(snapshot) = latest {
            return json!({
                "action": "report",
                "request_id": snapshot.request_id,
                "status": "completed",
                "snapshot": snapshot,
            })
            .to_string();
        }
        if let Some(id) = active_id {
            return self.status_response(Some(id));
        }
        // 无历史报告时自动启动一次有界后台采样，绝不阻塞 tick。
        match self.start_sample(DEFAULT_SAMPLE_SECONDS, DEFAULT_SAMPLE_HZ) {
            Ok(id) => self.status_response(Some(id)),
            Err(err) => Self::error_response(&err, None),
        }
    }

    fn error_response(message: &str, args: Option<&[&str]>) -> String {
        json!({
            "error": message,
            "usage": USAGE,
            "args": args.unwrap_or(&[]),
        })
        .to_string()
    }
}

/// 游戏内/控制台共用的统计快照 JSON 字符串（PlayWorld 与外部事件桥调用入口）。
pub fn perf_snapshot() -> String {
    GLOBAL_CONTROLLER.snapshot_json()
}

/// 游戏内/控制台共用的结构化统计快照。
pub fn perf_snapshot_data() -> PerfSnapshot {
    GLOBAL_CONTROLLER.snapshot()
}

/// 内置性能统计插件：`on_register` 注册 `/perf`，`on_cleanup` 注销命令并停止后台采样。
pub struct QexedPerfReportPlugin {
    controller: Arc<PerfController>,
}

impl Default for QexedPerfReportPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl QexedPerfReportPlugin {
    /// 插件 id。
    pub const ID: &'static str = PLUGIN_ID;

    /// 内嵌清单（来自本 crate 的 `plugin.toml`）。
    pub fn manifest() -> PluginManifest {
        PluginManifest::parse_toml(include_str!("../plugin.toml"))
            .expect("embedded qexed_perf_report manifest is valid")
    }

    /// 使用全局共享控制器构造（与 `perf_snapshot()` 共用实时状态）。
    pub fn new() -> Self {
        Self {
            controller: GLOBAL_CONTROLLER.clone(),
        }
    }

    /// 使用独立控制器构造（测试/隔离部署）。
    pub fn with_controller(controller: Arc<PerfController>) -> Self {
        Self { controller }
    }

    pub fn controller(&self) -> Arc<PerfController> {
        self.controller.clone()
    }

    /// 构造 `/perf` 服务端命令。
    pub fn command(controller: Arc<PerfController>) -> ServerCommand {
        ServerCommand::new(
            COMMAND_NAME,
            "Trigger real in-process performance sampling and report",
            move |args| controller.handle_command(args),
        )
        .with_usage(USAGE)
        .with_arg_candidates(|_completed, _token, _players| {
            vec!["sample".to_string(), "report".to_string(), "status".to_string()]
        })
    }
}

impl Plugin for QexedPerfReportPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let core: Arc<CoreSdk> = ctx.require::<CoreSdk>()?;
        let id = ctx.id().clone();
        core.register_server_command(&id, Self::command(self.controller.clone()))
            .map_err(|err| KernelError::Plugin(err.to_string()))?;
        let cleanup_core = core.clone();
        let cleanup_id = id;
        let cleanup_controller = self.controller.clone();
        ctx.on_cleanup(move || {
            cleanup_core.unregister_server_command(&cleanup_id, COMMAND_NAME);
            cleanup_controller.stop_all();
        });
        // 配置经核心事件获取（规范化 JSON），插件不直接解析 TOML。
        let config_controller = self.controller.clone();
        ctx.subscribe_config_read(move |event| {
            if let Some(content) = event.content.as_deref()
                && let Ok(value) = serde_json::from_str::<serde_json::Value>(content)
                && let Some(out_dir) = value.get("out_dir").and_then(|v| v.as_str())
                && !out_dir.trim().is_empty()
            {
                config_controller.set_out_dir(out_dir);
            }
        });
        let _ = ctx.request_config_read("perf");
        Ok(())
    }

    fn on_disable(&mut self, _ctx: &mut PluginContext) -> Result<(), KernelError> {
        self.controller.stop_all();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use qexed_kernel::{PluginHost, PluginId, PluginRuntime};
    use serde_json::Value;

    use super::*;

    fn temp_out_dir(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "qexed_perf_report_{name}_{}_{}",
            std::process::id(),
            Instant::now().elapsed().as_nanos()
        ))
    }

    fn parse(text: &str) -> Value {
        serde_json::from_str(text).expect("command returns valid JSON")
    }

    fn plugin_host(controller: Arc<PerfController>) -> (PluginHost, Arc<CoreSdk>) {
        let mut host = PluginHost::new(temp_out_dir("host"));
        let core = Arc::new(CoreSdk::new());
        host.shared().services().provide(core.clone()).unwrap();
        let id = PluginId::new(PLUGIN_ID);
        host.add_plugin(
            QexedPerfReportPlugin::manifest(),
            Box::new(QexedPerfReportPlugin::with_controller(controller)),
        )
        .unwrap();
        host.enable(&id).unwrap();
        (host, core)
    }

    #[test]
    fn manifest_matches_builtin_plugin_contract() {
        let manifest = QexedPerfReportPlugin::manifest();
        assert_eq!(manifest.id, "qexed.perf.report");
        assert_eq!(manifest.version, "0.1.0");
        assert_eq!(manifest.runtime, PluginRuntime::Static);
    }

    #[test]
    fn command_registration_and_argument_errors() {
        let controller = Arc::new(PerfController::with_out_dir(temp_out_dir("args")));
        let (mut host, core) = plugin_host(controller.clone());
        assert_eq!(core.server_commands().len(), 1);
        assert_eq!(core.server_commands()[0].name, COMMAND_NAME);

        let invalid = core.invoke_server_command("perf", &["bogus"]).unwrap();
        assert!(parse(&invalid)["error"].is_string());
        let invalid_seconds = core
            .invoke_server_command("perf", &["sample", "abc", "50"])
            .unwrap();
        assert!(parse(&invalid_seconds)["error"].is_string());
        let invalid_hz = core
            .invoke_server_command("perf", &["sample", "0.2", "0"])
            .unwrap();
        assert!(parse(&invalid_hz)["error"].is_string());
        let unknown_id = core.invoke_server_command("perf", &["status", "9999"]).unwrap();
        assert!(parse(&unknown_id)["error"].is_string());

        let id = PluginId::new(PLUGIN_ID);
        host.disable(&id).unwrap();
        assert_eq!(core.invoke_server_command("perf", &["status"]), None);
    }

    #[test]
    fn sample_is_non_blocking_and_returns_request_id() {
        let out_dir = temp_out_dir("nonblocking");
        let controller = Arc::new(PerfController::with_out_dir(out_dir.clone()));
        let started = Instant::now();
        let response = controller.handle_command(&["sample", "0.3", "100"]);
        let elapsed = started.elapsed();
        let value = parse(&response);
        assert_eq!(value["status"], "running");
        assert_eq!(value["action"], "sample");
        assert_eq!(value["seconds"], 0.3);
        assert_eq!(value["hz"], 100);
        assert!(value["request_id"].is_u64());
        assert!(elapsed < Duration::from_millis(200), "sample must not block");
        assert!(value["note"].as_str().unwrap().contains("不阻塞游戏 tick"));
        controller.stop_all();
        let _ = std::fs::remove_dir_all(out_dir);
    }

    #[test]
    fn sample_clamps_duration_to_two_seconds_and_reports_it() {
        let out_dir = temp_out_dir("clamp");
        let controller = Arc::new(PerfController::with_out_dir(out_dir.clone()));
        let response = controller.handle_command(&["sample", "30", "100"]);
        let value = parse(&response);
        assert_eq!(value["seconds"], MAX_SAMPLE_SECONDS);
        assert_eq!(value["clamped"], true);
        controller.stop_all();
        let _ = std::fs::remove_dir_all(out_dir);
    }

    #[test]
    fn sample_and_report_produce_real_snapshot_and_files() {
        let out_dir = temp_out_dir("real");
        let controller = Arc::new(PerfController::with_out_dir(out_dir.clone()));
        let started = controller.handle_command(&["sample", "0.5", "100"]);
        let id = parse(&started)["request_id"].as_u64().unwrap();
        let deadline = Instant::now() + Duration::from_secs(60);
        let mut report = String::new();
        while Instant::now() < deadline {
            let candidate = controller.handle_command(&["report", &id.to_string()]);
            if parse(&candidate)["status"] == "completed" {
                report = candidate;
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        controller.stop_all();
        assert!(!report.is_empty(), "bounded real sampling should complete");
        let value = parse(&report);
        let snapshot = &value["snapshot"];
        assert_eq!(snapshot["status"], "completed");
        assert!(snapshot["hardware"]["logical_cores"].as_u64().unwrap() >= 1);
        assert!(snapshot["hardware"]["total_memory_gb"].is_number());
        assert!(snapshot["hardware"]["process_peak_rss_gb"].is_number());
        assert!(snapshot["summary"]["scenario_count"].as_u64().unwrap() >= 1);
        assert!(!snapshot["scenarios"].as_array().unwrap().is_empty());
        let scenario = &snapshot["scenarios"][0];
        assert!(scenario["input_scale"].is_object());
        for key in ["avg", "p50", "p95", "p99", "p999", "max"] {
            assert!(scenario["latency_ms"][key].is_number(), "missing {key}");
        }
        assert!(scenario["gate"]["pass"].is_boolean());
        assert!(snapshot["gate"]["all_passed"].is_boolean());
        assert!(
            snapshot["profiler"]["samples_collected"].as_u64().unwrap() >= 1,
            "real bounded sampling must collect real samples: profiler={}",
            snapshot["profiler"]
        );
        assert!(snapshot["limitations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item.as_str().unwrap().contains("不是 perf/eBPF/DTrace")
                || item.as_str().unwrap().contains("非 perf/eBPF/DTrace")));
        let paths = &snapshot["report_paths"];
        assert!(paths["json"].as_str().unwrap().ends_with("report.json"));
        assert!(out_dir.join("report.json").is_file());
        assert!(out_dir.join("report.md").is_file());
        assert!(out_dir.join("report.html").is_file());
        controller.stop_all();
        let _ = std::fs::remove_dir_all(out_dir);
    }

    #[test]
    fn snapshot_api_matches_perf_command_path() {
        let out_dir = temp_out_dir("snapshot");
        let controller = Arc::new(PerfController::with_out_dir(out_dir.clone()));
        let idle = parse(&controller.snapshot_json());
        assert_eq!(idle["status"], "idle");
        assert!(idle["hardware"]["logical_cores"].as_u64().unwrap() >= 1);
        assert!(idle["scenarios"].as_array().unwrap().is_empty());
        assert!(idle["note"]
            .as_str()
            .unwrap()
            .contains("/perf sample"));

        let started = controller.handle_command(&["sample", "0.1", "50"]);
        let id = parse(&started)["request_id"].as_u64().unwrap();
        let deadline = Instant::now() + Duration::from_secs(60);
        while Instant::now() < deadline {
            if parse(&controller.snapshot_json())["status"] == "completed" {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        let snap = parse(&controller.snapshot_json());
        let command = parse(&controller.handle_command(&["status", &id.to_string()]));
        assert_eq!(snap["status"], "completed");
        assert_eq!(snap["request_id"], command["snapshot"]["request_id"]);
        assert_eq!(snap["report_paths"], command["snapshot"]["report_paths"]);
        assert_eq!(snap["latency_ms"], command["snapshot"]["latency_ms"]);
        controller.stop_all();
        let _ = std::fs::remove_dir_all(out_dir);
    }

    #[test]
    fn config_event_updates_out_dir_without_toml_dependency() {
        let controller = Arc::new(PerfController::new());
        let (host, _core) = plugin_host(controller.clone());
        let custom = std::env::temp_dir().join("qexed_perf_config_event_out");
        let mut event = qexed_kernel::config_events::PluginConfigRead {
            plugin_id: PLUGIN_ID.to_string(),
            name: "perf".to_string(),
            content: Some(json!({ "out_dir": custom.to_string_lossy() }).to_string()),
            error: None,
        };
        host.shared()
            .events()
            .publish_to_plugin(PLUGIN_ID, &mut event);
        assert_eq!(controller.out_dir(), custom);
    }

    #[test]
    fn cleanup_unregisters_command_and_stops_background_sampling() {
        let out_dir = temp_out_dir("cleanup");
        let controller = Arc::new(PerfController::with_out_dir(out_dir.clone()));
        let (mut host, core) = plugin_host(controller.clone());
        let started = controller.handle_command(&["sample", "1.5", "100"]);
        assert_eq!(parse(&started)["status"], "running");
        {
            let state = controller.lock();
            assert!(state.active.is_some());
        }
        let id = PluginId::new(PLUGIN_ID);
        host.disable(&id).unwrap();
        assert_eq!(core.invoke_server_command("perf", &["status"]), None);
        {
            let state = controller.lock();
            assert!(state.active.is_none(), "background sampling must stop");
        }
        host.unload(&id).unwrap();
        let _ = std::fs::remove_dir_all(out_dir);
    }
}
