//! 全版本无头原版客户端包解码器驱动。
//!
//! 与 [`crate::headless`] 中 26.4.1 专用完整无头客户端互补：本模块针对
//! `qexed_packet_id_table` 中的全部 54 个协议，按协议号解析出精确的原版
//! Minecraft 版本，下载/复用该版本官方客户端 jar 与运行库，把真实客户端会话
//! 捕获的原始帧交给 `headless_client` 中的 ASM 通用解码器，逐帧由**该版本真正
//! 的原版客户端包注册表/codec** 解码验证。

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Instant;

use qexed_packet_id_table::versions_of_protocol;
use serde::Deserialize;

use crate::wire::CapturedFrame;
use crate::{ProbeError, all_supported_protocols};

/// 该协议对应的精确原版 Minecraft 版本（数据表版本列表的首个正式版本）。
pub fn vanilla_version_for_protocol(protocol: i32) -> Result<&'static str, ProbeError> {
    if !all_supported_protocols().contains(&protocol) {
        return Err(ProbeError::UnsupportedProtocol(protocol));
    }
    versions_of_protocol(protocol as u32)
        .first()
        .copied()
        .ok_or_else(|| ProbeError::InvalidArgument(format!("no game version for protocol {protocol}")))
}

/// 无头原版客户端工程目录。
pub fn headless_client_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("QEXED_HEADLESS_CLIENT_DIR") {
        return PathBuf::from(dir);
    }
    Path::new(env!("CARGO_MANIFEST_DIR")).join("headless_client")
}

/// 选择可用于启动原版客户端的 JDK（优先 `QEXED_JAVA_HOME`，其次 JDK 25）。
pub fn find_java_25() -> Option<PathBuf> {
    if let Some(home) = std::env::var_os("QEXED_JAVA_HOME") {
        let bin = PathBuf::from(home).join("bin");
        if bin.join("java.exe").exists() || bin.join("java").exists() {
            return Some(bin);
        }
    }
    let candidates = [
        r"C:\Users\12198\.jdks\openjdk-25.0.2\bin",
        r"C:\Program Files\Java\corretto-1.8.0_492\bin",
    ];
    for c in candidates {
        let p = PathBuf::from(c);
        if p.join("java.exe").exists() {
            return Some(p);
        }
    }
    None
}

/// 原版解码器 JSON 报告。
#[derive(Debug, Clone, Deserialize)]
pub struct VanillaOracleReport {
    pub ok: bool,
    pub version: String,
    pub generation: String,
    pub decoded: usize,
    pub failed: usize,
    #[serde(default)]
    pub total_frames: usize,
    #[serde(default)]
    pub samples: Vec<String>,
    #[serde(default)]
    pub errors: Vec<String>,
}

fn has_marker(path: &Path, version: &str) -> bool {
    path.join(format!("client-{version}.jar")).exists()
        || path.join(format!("joined-{version}.jar")).exists()
}

/// 并行任务准备运行库时必须串行执行 gradle（同一工程目录，避免并发构建冲突）。
pub(crate) fn runtime_prep_lock() -> MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(())).lock().unwrap_or_else(|e| e.into_inner())
}

/// 确保指定版本的官方原版客户端运行库与通用驱动已就绪（带缓存）。
pub fn ensure_vanilla_runtime(version: &str) -> Result<(PathBuf, PathBuf), ProbeError> {
    let _guard = runtime_prep_lock();
    ensure_vanilla_runtime_locked(version)
}

fn ensure_vanilla_runtime_locked(version: &str) -> Result<(PathBuf, PathBuf), ProbeError> {
    let base = headless_client_dir();
    let runtime_dir = base.join("build").join("runtime-libs").join(version);
    let driver_dir = base.join("build").join("driver");
    if has_marker(&runtime_dir, version)
        && driver_dir.join("qexed-headless-vanilla-client-0.1.0.jar").exists()
    {
        return Ok((runtime_dir, driver_dir));
    }
    let java = find_java_25().ok_or_else(|| {
        ProbeError::InvalidArgument("JDK not found; set QEXED_JAVA_HOME".to_string())
    })?;
    let java_home = java
        .parent()
        .and_then(|p| p.parent())
        .unwrap_or(&java);
    let gradle = if cfg!(windows) { "gradle.bat" } else { "gradle" };
    // VanillaGradle 0.3.2 要求 JVM >= 25；JAVA_HOME 必须是 JDK 根目录而非 .../bin。
    // 对 Mojang version manifest 短暂不可达做有限次重试。
    let mut last_err = String::new();
    for _ in 0..3 {
        let output = Command::new(gradle)
            .args(["fetchVanilla", "--no-daemon"])
            .current_dir(&base)
            .env("JAVA_HOME", java_home)
            .env("QEXED_MC_VERSION", version)
            .env_remove("GRADLE_OPTS")
            .output()
            .map_err(|e| ProbeError::InvalidArgument(format!("spawn gradle: {e}")))?;
        if output.status.success() && has_marker(&runtime_dir, version) {
            return Ok((runtime_dir, driver_dir));
        }
        last_err = format!(
            "gradle fetchVanilla {version} failed: {}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        std::thread::sleep(std::time::Duration::from_millis(750));
    }
    Err(ProbeError::InvalidArgument(last_err))
}

/// 用协议对应版本的原版客户端 codec 逐帧回放真实会话并解析报告。
pub fn run_vanilla_oracle(
    protocol: i32,
    frames: &[CapturedFrame],
) -> Result<VanillaOracleReport, ProbeError> {
    let version = vanilla_version_for_protocol(protocol)?;
    let (runtime_dir, driver_dir) = ensure_vanilla_runtime(version)?;
    let work = headless_client_dir()
        .join("build")
        .join("oracle")
        .join(format!("protocol-{protocol}"));
    std::fs::create_dir_all(&work)
        .map_err(|e| ProbeError::InvalidArgument(format!("create oracle work dir: {e}")))?;
    let frames_path = work.join("frames.tsv");
    let cfg_path = work.join("config.txt");
    let mut tsv = String::new();
    for f in frames {
        tsv.push_str(f.stage);
        tsv.push('\t');
        tsv.push_str(f.direction);
        tsv.push('\t');
        tsv.push_str(&f.id.to_string());
        tsv.push('\t');
        tsv.push_str(&f.hex);
        tsv.push('\n');
    }
    std::fs::write(&frames_path, tsv)
        .map_err(|e| ProbeError::InvalidArgument(format!("write frames.tsv: {e}")))?;
    let cfg = format!(
        "version={version}\nruntimeDir={}\ndriverDir={}\nframes={}\n",
        runtime_dir.display(),
        driver_dir.display(),
        frames_path.display()
    );
    std::fs::write(&cfg_path, cfg)
        .map_err(|e| ProbeError::InvalidArgument(format!("write config.txt: {e}")))?;

    let java = find_java_25().ok_or_else(|| {
        ProbeError::InvalidArgument("JDK not found; set QEXED_JAVA_HOME".to_string())
    })?;
    let cp = format!("{}/*", driver_dir.display());
    let started = Instant::now();
    let output = Command::new(java.join(if cfg!(windows) { "java.exe" } else { "java" }))
        .args(["-cp", &cp, "qexed.headless.OracleLauncher"])
        .arg(&cfg_path)
        .output()
        .map_err(|e| ProbeError::InvalidArgument(format!("spawn vanilla oracle: {e}")))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    // log4j 可能把 stdout 包装成 "[HH:MM:SS] [main/INFO]: [STDOUT]: QEXED_HEADLESS_REPORT:{...}"。
    let line = stdout
        .lines()
        .find_map(|l| {
            l.find("QEXED_HEADLESS_REPORT:")
                .map(|pos| &l[pos + "QEXED_HEADLESS_REPORT:".len()..])
        })
        .ok_or_else(|| {
            ProbeError::InvalidArgument(format!(
                "vanilla oracle produced no report (exit {:?}): {} {}",
                output.status.code(),
                stdout,
                String::from_utf8_lossy(&output.stderr)
            ))
        })?;
    let mut report: VanillaOracleReport = serde_json::from_str(line.trim())
        .map_err(|e| ProbeError::InvalidArgument(format!("parse oracle report: {e}: {line}")))?;
    if report.total_frames == 0 {
        report.total_frames = report.decoded + report.failed;
    }
    let _ = started;
    Ok(report)
}

/// 对单次探测报告中的帧执行原版客户端解码验证。
pub fn verify_report_with_vanilla(report: &crate::ClientReport) -> Result<VanillaOracleReport, ProbeError> {
    run_vanilla_oracle(report.protocol, &report.frames)
}
