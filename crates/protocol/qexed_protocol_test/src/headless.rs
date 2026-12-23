//! 无头原版 Minecraft 客户端（VanillaGradle 26.4.1 / 1.18.2 / 1.17.1）驱动。
//!
//! `headless_client/` 是一个使用 `org.spongepowered.gradle.vanilla` 的 Java 工程，
//! 直接驱动原版 `net.minecraft.network.Connection`、原版协议注册表/codec、
//! 原版加密与注册表/维度 NBT 解码器，不启动窗口或渲染器。
//! 本模块负责按版本构建/定位该客户端、以子进程方式运行并解析 JSON 报告。

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::MutexGuard;

use serde::{Deserialize, Serialize};

use crate::ProbeError;

/// Java 侧报告行的前缀标记，避免被 log4j/SLF4J 的 `[STDOUT]:` 包装干扰解析。
pub const REPORT_MARKER: &str = "QEXED_HEADLESS_REPORT:";

/// 原版客户端支持的探测模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HeadlessMode {
    Status,
    Login,
}

impl HeadlessMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Status => "status",
            Self::Login => "login",
        }
    }
}

/// 无头原版客户端运行参数。
#[derive(Debug, Clone)]
pub struct HeadlessClientOptions {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub mode: HeadlessMode,
    pub timeout_ms: u64,
}

impl Default for HeadlessClientOptions {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_string(),
            port: 25565,
            username: "HeadlessVanilla".to_string(),
            mode: HeadlessMode::Login,
            timeout_ms: 20_000,
        }
    }
}

/// 无头原版客户端 JSON 报告。
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct HeadlessClientReport {
    pub ok: bool,
    pub outcome: String,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub port: u16,
    #[serde(default)]
    pub vanilla_version: Option<String>,
    #[serde(default)]
    pub vanilla_protocol: i32,
    #[serde(default)]
    pub motd: Option<String>,
    #[serde(default)]
    pub version_name: Option<String>,
    #[serde(default)]
    pub version_protocol: Option<i32>,
    #[serde(default)]
    pub ping: Option<i64>,
    #[serde(default)]
    pub encryption: String,
    #[serde(default)]
    pub compression: Option<i32>,
    #[serde(default)]
    pub registries: usize,
    #[serde(default)]
    pub registry_entries: usize,
    #[serde(default)]
    pub tags: usize,
    #[serde(default)]
    pub player_id: Option<i32>,
    #[serde(default)]
    pub levels: Option<usize>,
    #[serde(default)]
    pub dimension_min_y: Option<i32>,
    #[serde(default)]
    pub dimension_height: Option<i32>,
    #[serde(default)]
    pub dimension_logical_height: Option<i32>,
    #[serde(default)]
    pub disconnect_reason: Option<String>,
    #[serde(default)]
    pub steps: Vec<String>,
    #[serde(default)]
    pub play_packets: Vec<String>,
}

impl HeadlessClientReport {
    pub fn summary(&self) -> String {
        format!(
            "headless vanilla {} ({}): outcome={} ok={} encryption={} compression={:?} registries={}/{} tags={} play={:?}{}{}",
            self.vanilla_version.as_deref().unwrap_or("?"),
            self.vanilla_protocol,
            self.outcome,
            self.ok,
            self.encryption,
            self.compression,
            self.registries,
            self.registry_entries,
            self.tags,
            self.play_packets,
            self.disconnect_reason
                .as_deref()
                .map(|r| format!(" reason={r:?}"))
                .unwrap_or_default(),
            match (self.dimension_min_y, self.dimension_height, self.dimension_logical_height) {
                (Some(min_y), Some(height), Some(logical_height)) => format!(
                    " dimension(min_y={min_y},height={height},logical_height={logical_height})"
                ),
                _ => String::new(),
            }
        )
    }
}

/// 无头客户端 Gradle 工程路径（可用 `QEXED_HEADLESS_CLIENT_DIR` 覆盖）。
pub fn headless_client_dir() -> PathBuf {
    std::env::var_os("QEXED_HEADLESS_CLIENT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("headless_client"))
}

fn java_bin(java_home: &Path) -> PathBuf {
    let bin = java_home.join("bin");
    let exe = if cfg!(windows) { "java.exe" } else { "java" };
    if cfg!(windows) && bin.join("java.exe").exists() {
        bin.join("java.exe")
    } else if bin.join("java").exists() {
        bin.join("java")
    } else {
        PathBuf::from(exe)
    }
}

fn java_major(java: &Path) -> Option<u32> {
    let output = Command::new(java).arg("-version").output().ok()?;
    let text = String::from_utf8_lossy(&output.stderr);
    let text = if text.trim().is_empty() {
        String::from_utf8_lossy(&output.stdout).into_owned()
    } else {
        text.into_owned()
    };
    // openjdk version "25.0.2" 2026-01-20 / java version "1.8.0_503"
    let quoted = text.split('"').nth(1)?;
    let first = quoted.split(['.', '-', '+']).next()?;
    if first == "1" {
        quoted.split(['.', '-', '+']).nth(1)?.parse().ok()
    } else {
        first.parse().ok()
    }
}

/// 查找可运行原版 26.4.1 的 JDK（主版本 >= 25）。
pub fn find_java_25() -> Result<PathBuf, ProbeError> {
    let mut candidates = Vec::new();
    if let Some(home) = std::env::var_os("QEXED_JAVA_HOME") {
        candidates.push(java_bin(Path::new(&home)));
    }
    if let Some(home) = std::env::var_os("JAVA_HOME") {
        candidates.push(java_bin(Path::new(&home)));
    }
    let home = Path::new(env!("USERPROFILE"));
    candidates.push(java_bin(&home.join(r".jdks\openjdk-25.0.2")));
    candidates.push(java_bin(Path::new(r"D:\bin\store\25")));
    candidates.push(PathBuf::from(if cfg!(windows) {
        "java.exe"
    } else {
        "java"
    }));

    let mut seen = Vec::new();
    for candidate in candidates {
        if seen.contains(&candidate) {
            continue;
        }
        seen.push(candidate.clone());
        if let Some(major) = java_major(&candidate) {
            if major >= 25 {
                return Ok(candidate);
            }
        }
    }
    Err(ProbeError::InvalidArgument(
        "headless vanilla client requires JDK >= 25 (set QEXED_JAVA_HOME)".into(),
    ))
}

/// 并行任务准备运行库时必须串行执行 gradle（与 vanilla_oracle 共用同一把锁）。
fn headless_build_lock() -> MutexGuard<'static, ()> {
    crate::vanilla_oracle::runtime_prep_lock()
}

/// 确保指定 Minecraft 版本的无头客户端及其官方映射运行库已构建。
/// 返回 `build/runtime-libs/<version>` 目录（其中含 `joined-<version>.jar` 与驱动 jar）。
pub fn ensure_headless_client_built_for(version: &str) -> Result<PathBuf, ProbeError> {
    let _guard = headless_build_lock();
    let dir = headless_client_dir();
    let libs = dir.join("build").join("runtime-libs").join(version);
    let client_jar = libs.join("qexed-headless-vanilla-client-0.1.0.jar");
    let minecraft_jar = libs.join(format!("joined-{version}.jar"));
    let source = dir
        .join("src")
        .join("main")
        .join("java")
        .join("qexed")
        .join("headless")
        .join(match version {
            "1.17.1" => "HeadlessVanillaClient117.java",
            "1.18.2" => "HeadlessVanillaClient118.java",
            _ => "HeadlessVanillaClient.java",
        });
    let up_to_date = client_jar.is_file()
        && minecraft_jar.is_file()
        && (!source.is_file()
            || source.metadata().and_then(|m| m.modified()).ok()
                <= client_jar.metadata().and_then(|m| m.modified()).ok());
    if up_to_date {
        return Ok(libs);
    }

    let java = find_java_25()?;
    let java_home = java
        .parent()
        .and_then(|p| p.parent())
        .ok_or_else(|| ProbeError::InvalidArgument("cannot determine JAVA_HOME from java".into()))?;
    let gradle = if cfg!(windows) { "gradle.bat" } else { "gradle" };

    let mut last_err = String::new();
    for extra in [vec!["--offline"], Vec::new()] {
        let output = Command::new(gradle)
            .arg("installRuntimeLibs")
            .args(&extra)
            .arg("--no-daemon")
            .current_dir(&dir)
            .env("JAVA_HOME", java_home)
            .env("QEXED_MC_VERSION", version)
            .output()
            .map_err(|e| {
                ProbeError::InvalidArgument(format!("run gradle in {}: {e}", dir.display()))
            })?;
        if output.status.success() && client_jar.is_file() && minecraft_jar.is_file() {
            return Ok(libs);
        }
        last_err = format!(
            "gradle installRuntimeLibs {version} {:?} failed:\n{}\n{}",
            extra,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    Err(ProbeError::InvalidArgument(last_err))
}

/// 确保 26.4.1 无头客户端及其运行期依赖（含原版客户端 jar）已构建，返回兼容的根 runtime-libs 目录。
pub fn ensure_headless_client_built() -> Result<PathBuf, ProbeError> {
    ensure_headless_client_built_for("26.4.1")?;
    Ok(headless_client_dir().join("build").join("runtime-libs"))
}

fn run_headless_client_with(
    libs: &Path,
    main_class: &str,
    options: &HeadlessClientOptions,
) -> Result<HeadlessClientReport, ProbeError> {
    let java = find_java_25()?;
    let classpath = format!("{}", libs.join("*").display());
    let output = Command::new(java)
        .arg("-cp")
        .arg(&classpath)
        .arg(main_class)
        .arg("--host")
        .arg(&options.host)
        .arg("--port")
        .arg(options.port.to_string())
        .arg("--username")
        .arg(&options.username)
        .arg("--mode")
        .arg(options.mode.as_str())
        .arg("--timeout-ms")
        .arg(options.timeout_ms.to_string())
        .output()
        .map_err(ProbeError::Io)?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let line = stdout
        .lines()
        .find_map(|line| line.find(REPORT_MARKER).map(|pos| &line[pos + REPORT_MARKER.len()..]))
        .ok_or_else(|| {
            ProbeError::InvalidArgument(format!(
                "headless vanilla client produced no report (exit={}):\nSTDOUT:\n{stdout}\nSTDERR:\n{stderr}",
                output.status
            ))
        })?;
    let mut report = serde_json::from_str::<HeadlessClientReport>(line.trim())
        .map_err(|e| ProbeError::InvalidArgument(format!("invalid headless report: {e}: {line}")))?;
    if !report.ok && !stderr.trim().is_empty() {
        eprintln!("[headless-vanilla] stderr:\n{stderr}");
    }
    if !report.ok && report.disconnect_reason.is_none() {
        report.disconnect_reason = Some(format!("java stderr: {stderr}"));
    }
    Ok(report)
}

/// 运行无头原版 Minecraft 26.4.1 客户端并解析其 JSON 报告。
pub fn run_headless_client(options: &HeadlessClientOptions) -> Result<HeadlessClientReport, ProbeError> {
    let libs = ensure_headless_client_built()?;
    run_headless_client_with(&libs, "qexed.headless.HeadlessVanillaClient", options)
}

/// 运行无头原版 Minecraft 1.17.1（协议 756）客户端并解析其 JSON 报告。
///
/// 使用 VanillaGradle 0.2.x 提供的 Mojang 官方映射 `joined-1.17.1.jar`，
/// 真实原版 `ClientboundLoginPacket` / `DimensionType.CODEC` 会解码服务端维度 NBT。
pub fn run_headless_client_117(
    options: &HeadlessClientOptions,
) -> Result<HeadlessClientReport, ProbeError> {
    let libs = ensure_headless_client_built_for("1.17.1")?;
    run_headless_client_with(&libs, "qexed.headless.HeadlessVanillaClient117", options)
}

/// 运行无头原版 Minecraft 1.18.2（协议 758）客户端并解析其 JSON 报告。
///
/// 使用 VanillaGradle 0.2.x 提供的 Mojang 官方映射 `joined-1.18.2.jar`，
/// 真实原版 `ClientboundLoginPacket` / `DimensionType.CODEC` 会解码服务端维度 NBT。
pub fn run_headless_client_118(
    options: &HeadlessClientOptions,
) -> Result<HeadlessClientReport, ProbeError> {
    let libs = ensure_headless_client_built_for("1.18.2")?;
    run_headless_client_with(&libs, "qexed.headless.HeadlessVanillaClient118", options)
}
