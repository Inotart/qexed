//! 跨平台 CPU 采样器与 folded stack 聚合：
//! - 通过 `sampler_backend` 采集真实业务线程调用栈（Windows StackWalk64 / Unix SIGPROF）。
//! - 叠加显式测试阶段打点作为火焰图根节点。
//! - 精度与限制如实写入报告，不伪造内核级火焰图。

use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::sampler_backend;

static CURRENT_PHASE: Mutex<String> = Mutex::new(String::new());

pub(crate) fn current_phase() -> String {
    CURRENT_PHASE.lock().map(|g| g.clone()).unwrap_or_default()
}

pub fn set_phase(name: &str) {
    if let Ok(mut guard) = CURRENT_PHASE.lock() {
        *guard = name.to_string();
    }
}

pub fn clear_phase() {
    set_phase("");
}

/// RAII 阶段标记：`PhaseGuard::new("play-tick")` 到 drop 期间的样本以该阶段为根。
pub struct PhaseGuard {
    previous: String,
}

impl PhaseGuard {
    pub fn new(name: &str) -> Self {
        let previous = CURRENT_PHASE
            .lock()
            .map(|mut guard| std::mem::replace(&mut *guard, name.to_string()))
            .unwrap_or_default();
        Self { previous }
    }
}

impl Drop for PhaseGuard {
    fn drop(&mut self) {
        let prev = self.previous.clone();
        set_phase(&prev);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Symbolication {
    None,
    Resolved,
    Partial,
    AddressesOnly,
}

impl Symbolication {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Resolved => "resolved",
            Self::Partial => "partial",
            Self::AddressesOnly => "addresses-only",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct OfflineProfilers {
    pub pprof_crates: Vec<String>,
    pub flamegraph_crates: Vec<String>,
    pub cache_root: Option<String>,
    pub selected: String,
}

/// 优先检查离线缓存是否具备 `pprof` / `flamegraph` crate；本实现基于实测结果选择采样器。
pub fn detect_offline_profilers() -> OfflineProfilers {
    let cache_root = cargo_cache_root();
    let mut pprof_crates = Vec::new();
    let mut flamegraph_crates = Vec::new();
    if let Some(root) = &cache_root
        && let Ok(entries) = std::fs::read_dir(root)
    {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("pprof-") && name.ends_with(".crate") {
                pprof_crates.push(name);
            } else if name.starts_with("flamegraph-") && name.ends_with(".crate") {
                flamegraph_crates.push(name);
            }
        }
    }
    pprof_crates.sort();
    flamegraph_crates.sort();
    let selected = if pprof_crates.is_empty() && flamegraph_crates.is_empty() {
        format!(
            "lightweight-sampling-backtrace（离线缓存未发现 pprof/flamegraph crate；后端：{}）",
            sampler_backend::backend_description()
        )
    } else {
        format!(
            "lightweight-sampling-backtrace（已发现离线 pprof/flamegraph crate 但未链接；后端：{}）",
            sampler_backend::backend_description()
        )
    };
    OfflineProfilers {
        pprof_crates,
        flamegraph_crates,
        cache_root,
        selected,
    }
}

fn cargo_cache_root() -> Option<String> {
    let mut roots = Vec::new();
    if let Ok(home) = std::env::var("CARGO_HOME") {
        roots.push(std::path::PathBuf::from(home).join("registry/cache"));
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        roots.push(std::path::PathBuf::from(profile).join(".cargo/registry/cache"));
    }
    if let Ok(home) = std::env::var("HOME") {
        roots.push(std::path::PathBuf::from(home).join(".cargo/registry/cache"));
    }
    for root in roots {
        if root.is_dir() {
            return Some(root.to_string_lossy().into_owned());
        }
    }
    None
}

#[derive(Debug, Clone)]
struct Sample {
    phase: String,
    frames: Vec<String>,
}

pub struct Sampler {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<Vec<(String, Vec<u64>)>>>,
    started: Instant,
    hz: u32,
    max_samples: usize,
}

impl Sampler {
    pub fn start(hz: u32, max_samples: usize) -> Self {
        sampler_backend::prepare();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let handle = thread::Builder::new()
            .name("perf-sample".to_string())
            .spawn(move || sampler_backend::sample_loop(flag, hz, max_samples))
            .expect("spawn perf sampler thread");
        Self {
            stop,
            handle: Some(handle),
            started: Instant::now(),
            hz: hz.max(1),
            max_samples,
        }
    }

    /// 返回采样停止标志（供后台有界采样与插件清理提前终止）。
    pub fn stop_handle(&self) -> Arc<AtomicBool> {
        self.stop.clone()
    }

    /// 有界采样：等待 `duration` 后停止采样并聚合结果（供后台采样线程使用）。
    ///
    /// 若外部通过 [`Self::stop_handle`] 提前置位，等待循环会立即结束，不阻塞卸载。
    pub fn stop_after(self, duration: Duration) -> ProfileResult {
        let step = Duration::from_millis(10);
        let mut remaining = duration;
        while !self.stop.load(Ordering::Relaxed) && !remaining.is_zero() {
            let sleep = remaining.min(step);
            std::thread::sleep(sleep);
            remaining = remaining.saturating_sub(sleep);
        }
        self.stop()
    }

    pub fn stop(mut self) -> ProfileResult {
        self.stop.store(true, Ordering::Relaxed);
        let elapsed_ms = self.started.elapsed().as_millis() as u64;
        let raw = self
            .handle
            .take()
            .and_then(|h| h.join().ok())
            .unwrap_or_default();
        let samples: Vec<Sample> = sampler_backend::symbolize(raw)
            .into_iter()
            .map(|(phase, frames)| Sample { phase, frames })
            .collect();
        build_result(samples, elapsed_ms, self.hz, self.max_samples)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ProfileResult {
    pub kind: String,
    pub backend: String,
    pub sample_hz: u32,
    pub max_samples: usize,
    pub samples_collected: usize,
    pub elapsed_ms: u64,
    pub symbolication: Symbolication,
    pub named_frames: u64,
    pub address_frames: u64,
    pub phase_counts: BTreeMap<String, u64>,
    pub top_stacks: Vec<FoldedStack>,
    pub folded_text: String,
    pub limitations: Vec<String>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FoldedStack {
    pub stack: String,
    pub samples: u64,
    pub percent: f64,
}

fn build_result(
    samples: Vec<Sample>,
    elapsed_ms: u64,
    hz: u32,
    max_samples: usize,
) -> ProfileResult {
    let mut counts: BTreeMap<String, u64> = BTreeMap::new();
    let mut phase_counts: BTreeMap<String, u64> = BTreeMap::new();
    let mut named_frames = 0_u64;
    let mut address_frames = 0_u64;

    for sample in &samples {
        let phase = if sample.phase.is_empty() {
            "unphased".to_string()
        } else {
            sample.phase.clone()
        };
        *phase_counts.entry(phase.clone()).or_insert(0) += 1;
        for frame in &sample.frames {
            if frame.starts_with("0x") {
                address_frames += 1;
            } else {
                named_frames += 1;
            }
        }
        let mut parts = vec![format!("phase:{phase}")];
        parts.extend(sample.frames.iter().cloned());
        let folded = parts.join(";");
        *counts.entry(folded).or_insert(0) += 1;
    }

    let symbolication = if samples.is_empty() || samples.iter().all(|s| s.frames.is_empty()) {
        Symbolication::None
    } else if named_frames > 0 && address_frames == 0 {
        Symbolication::Resolved
    } else if named_frames > 0 {
        Symbolication::Partial
    } else {
        Symbolication::AddressesOnly
    };

    let mut stacks: Vec<FoldedStack> = counts
        .into_iter()
        .map(|(stack, count)| FoldedStack {
            percent: 100.0 * count as f64 / samples.len().max(1) as f64,
            stack,
            samples: count,
        })
        .collect();
    stacks.sort_by(|a, b| {
        b.samples
            .cmp(&a.samples)
            .then_with(|| a.stack.cmp(&b.stack))
    });
    let folded_text = stacks
        .iter()
        .map(|s| format!("{} {}", s.stack, s.samples))
        .collect::<Vec<_>>()
        .join("\n");

    let mut notes = Vec::new();
    if samples.is_empty() {
        notes.push(
            "未采集到任何 CPU 样本（可能被 max_samples 或运行时间限制），不生成火焰图。"
                .to_string(),
        );
    } else if symbolication == Symbolication::None {
        notes.push("当前平台仅采集到阶段打点，未获得调用栈帧；火焰图仅按真实阶段样本数展示阶段占比，不代表函数级 CPU 热点。".to_string());
    }
    if symbolication == Symbolication::AddressesOnly {
        notes.push("调用栈符号解析失败（仅地址帧），火焰图仅展示阶段标签与地址分布，需 PDB/DWARF 调试符号以恢复函数名。".to_string());
    } else if symbolication == Symbolication::Partial {
        notes.push("部分帧为地址帧（外部/无符号模块），函数名覆盖率不完整。".to_string());
    }
    if samples.len() >= max_samples {
        notes.push(format!(
            "达到 max_samples={max_samples} 上限，采样提前结束，火焰图仅反映前 {elapsed_ms}ms。"
        ));
    }

    let mut limitations = vec![
        format!("采样后端：{}；按 CPU 时间增量/内核 CPU 定时器取样，非 perf/eBPF/DTrace，不包含内核栈与硬件性能计数器。", sampler_backend::backend_description()),
        "聚合进程内所有 CPU 消费线程样本，不区分单线程 CPU 时间；采样线程自身与符号解析开销可能扰动被测负载。".to_string(),
        "Windows 定时器与调度抖动会影响采样间隔；按样本数估算热点占比，不等同于精确 CPU 指令占比。".to_string(),
        "阶段标签来自显式 instrumented 打点，仅覆盖已打点区间；未打点区间标记为 phase:unphased。".to_string(),
        "符号名依赖 PDB/DWARF；无调试符号时退化为地址帧；内联帧按编译器 Unwind 信息可能合并至调用者。".to_string(),
    ];
    if sampler_backend::backend_kind() == sampler_backend::BackendKind::WindowsStackWalk {
        limitations.push("Windows 采样在后台异步通过 Toolhelp32Snapshot 枚举当前进程线程列表（繁忙系统上可能耗时数百毫秒），被测负载线程通过真实 TID 登记后立即纳入采样；每 tick 只采样 CPU 增量最大的前 4 个线程，极短负载或低 CPU 增量时可能无样本。".to_string());
    }
    if sampler_backend::backend_kind() == sampler_backend::BackendKind::UnixSigprof {
        limitations.push("Unix SIGPROF 处理函数内使用 backtrace() 采集用户态栈，非严格 async-signal-safe；极短负载样本量有限。".to_string());
    }

    ProfileResult {
        kind: "lightweight-sampling-backtrace".to_string(),
        backend: sampler_backend::backend_description().to_string(),
        sample_hz: hz,
        max_samples,
        samples_collected: samples.len(),
        elapsed_ms,
        symbolication,
        named_frames,
        address_frames,
        phase_counts,
        top_stacks: stacks.into_iter().take(40).collect(),
        folded_text,
        limitations,
        notes,
    }
}
