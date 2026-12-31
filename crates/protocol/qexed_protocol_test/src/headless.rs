//! 无头原版 Minecraft 客户端（官方映射 26.4.1 / 1.18.2 / 1.17.1 等 + 社区 Yarn 映射 1.7.2–1.14.3）驱动。
//!
//! `headless_client/` 是一个使用 `org.spongepowered.gradle.vanilla` 的 Java 工程，
//! 直接驱动原版 `net.minecraft.network.Connection` / `ClientConnection`、原版协议注册表/codec、
//! 原版加密与注册表/维度 NBT 解码器，不启动窗口或渲染器。
//! 1.14.4+ 使用 Mojang 官方映射 `joined-<V>.jar`；1.7.2–1.14.3 使用官方混淆 client jar 经
//! Legacy Fabric Yarn / Fabric Yarn 扁平化映射的 `flat-named-<V>.jar`。
//! 本模块负责按版本构建/定位该客户端、以子进程方式运行并解析 JSON 报告。

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::MutexGuard;

use serde::{Deserialize, Serialize};

use crate::ProbeError;

/// Java 侧报告行的前缀标记，避免被 log4j/SLF4J 的 `[STDOUT]:` 包装干扰解析。
pub const REPORT_MARKER: &str = "QEXED_HEADLESS_REPORT:";

fn default_mapping() -> String {
    "mojang-official".to_string()
}

/// 原版客户端支持的探测模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HeadlessMode {
    Status,
    Login,
    /// 26.4.1 原生 Play 交互：发送破坏/放置包并用原版 codec 校验 block_update/block_changed_ack。
    PlayBreakPlace,
    /// 26.4.1 原生 Play 流式地图：跨区块移动并用原版 codec 校验加载/卸载。
    PlayWalkLoad,
    /// 26.4.1 原生 Play 方块更新链路：放置/拆除栅栏与开关门，验证邻域连接刷新不死锁。
    PlayFenceUpdate,
    /// 通用反射驱动 Play 就绪探测：保持连接直到收到首个 `level_chunk_with_light`
    ///（覆盖 26.3/777 等经转译链进入原生 Play 世界的版本）。
    PlayReady,
    /// Play 实体抽测：保持连接直到收到并完整解码首个 `add_entity`
    ///（旧协议转译是否正确的真实原版客户端 E2E 验证入口）。
    PlayEntities,
}

impl HeadlessMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Status => "status",
            Self::Login => "login",
            Self::PlayBreakPlace => "play-break-place",
            Self::PlayWalkLoad => "play-walk-load",
            Self::PlayFenceUpdate => "play-fence-update",
            Self::PlayReady => "play-ready",
            Self::PlayEntities => "play-entities",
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
    /// 映射来源：`mojang-official`（官方映射）或 `community-yarn`（社区 Yarn 映射）。
    #[serde(default = "default_mapping")]
    pub mapping: String,
    #[serde(default)]
    pub break_verified: bool,
    #[serde(default)]
    pub place_verified: bool,
    #[serde(default)]
    pub break_state: Option<String>,
    #[serde(default)]
    pub place_state: Option<String>,
    #[serde(default)]
    pub walk_verified: bool,
    #[serde(default)]
    pub loaded_chunks: Vec<String>,
    #[serde(default)]
    pub unloaded_chunks: Vec<String>,
    #[serde(default)]
    pub fence_place_verified: bool,
    #[serde(default)]
    pub fence_neighbor_updated: bool,
    #[serde(default)]
    pub fence_break_verified: bool,
    #[serde(default)]
    pub door_toggle_verified: bool,
}

impl HeadlessClientReport {
    pub fn summary(&self) -> String {
        format!(
            "headless vanilla {} ({}, {}): outcome={} ok={} encryption={} compression={:?} registries={}/{} tags={} play={:?}{}{}",
            self.vanilla_version.as_deref().unwrap_or("?"),
            self.vanilla_protocol,
            self.mapping,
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
    // 跨平台：Windows 用 USERPROFILE，Linux/macOS 退回 HOME（避免编译期 `env!` 在缺失时报错）。
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        candidates.push(java_bin(&PathBuf::from(home).join(r".jdks\openjdk-25.0.2")));
    }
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
        if let Some(major) = java_major(&candidate)
            && major >= 25 {
                return Ok(candidate);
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
            "26.4.1" => "HeadlessVanillaClient.java",
            _ => "HeadlessVanillaClientAny.java",
        });
    let common_source = dir
        .join("src")
        .join("main")
        .join("java")
        .join("qexed")
        .join("headless")
        .join("HeadlessVanillaClientAny.java");
    let verify_source = if version == "26.4.1" {
        Some(dir
            .join("src")
            .join("main")
            .join("java")
            .join("qexed")
            .join("headless")
            .join("VerifyChunkSection.java"))
    } else {
        None
    };
    let jar_mtime = client_jar.metadata().and_then(|m| m.modified()).ok();
    let up_to_date = client_jar.is_file()
        && minecraft_jar.is_file()
        && (!source.is_file() || source.metadata().and_then(|m| m.modified()).ok() <= jar_mtime)
        && (!common_source.is_file() || common_source.metadata().and_then(|m| m.modified()).ok() <= jar_mtime)
        && verify_source.as_ref().is_none_or(|p| !p.is_file() || p.metadata().and_then(|m| m.modified()).ok() <= jar_mtime);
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
    // 首次离线命中本机缓存；失败后在线拉取，并对短暂网络故障（如 Mojang version manifest）
    // 做有限次重试，避免并行矩阵下偶发构建失败。
    let mut attempts: Vec<Vec<&str>> = vec![vec!["--offline"]];
    for _ in 0..3 {
        attempts.push(Vec::new());
    }
    for extra in attempts {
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
        if extra.is_empty() {
            std::thread::sleep(std::time::Duration::from_millis(750));
        }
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
    run_java_report(&java, classpath.as_str(), main_class, None, options)
}

fn run_java_report(
    java: &Path,
    classpath: &str,
    main_class: &str,
    version: Option<&str>,
    options: &HeadlessClientOptions,
) -> Result<HeadlessClientReport, ProbeError> {
    let output = Command::new(java)
        .arg("-cp")
        .arg(classpath)
        .arg(main_class)
        .args(version.into_iter().flat_map(|v| ["--version", v]))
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
    if !report.ok {
        qexed_log::stderr_line(&format!("[headless-vanilla] steps: {:?}", report.steps));
        for line in stdout.lines().filter(|l| l.contains("[headless-")) {
            qexed_log::stderr_line(line);
        }
        if !stderr.trim().is_empty() {
            qexed_log::stderr_line(&format!("[headless-vanilla] stderr:\n{stderr}"));
        }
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

/// Mojang 官方映射起点为 1.14.4（协议 498）；4..=497 无官方映射。
pub fn has_official_mappings(protocol: i32) -> bool {
    (498..=779).contains(&protocol)
}

/// 返回全部具备 Mojang 官方映射的精确原版版本列表（去重、按协议升序）。
pub fn official_mapped_versions() -> Vec<&'static str> {
    let mut out = Vec::new();
    for protocol in crate::all_supported_protocols() {
        if !has_official_mappings(protocol) {
            continue;
        }
        if let Ok(version) = crate::vanilla_oracle::vanilla_version_for_protocol(protocol)
            && !out.contains(&version) {
                out.push(version);
            }
    }
    out
}

/// 返回协议表中 498..=779 对应过的全部官方映射版本名（包含同一协议的次要版本别名，如 1.19.2、1.20.1）。
pub fn official_mapped_version_names() -> Vec<&'static str> {
    let mut out = Vec::new();
    for protocol in crate::all_supported_protocols() {
        if !has_official_mappings(protocol) {
            continue;
        }
        for &version in qexed_packet_id_table::versions_of_protocol(protocol as u32) {
            if !out.contains(&version) {
                out.push(version);
            }
        }
    }
    out
}

/// 返回 20 个无 Mojang 官方映射协议各自的首个原版版本（社区映射目标版本，按协议升序）。
pub fn community_mapped_versions() -> Vec<&'static str> {
    let mut out = Vec::new();
    for protocol in crate::all_supported_protocols() {
        if has_official_mappings(protocol) {
            continue;
        }
        if let Ok(version) = crate::vanilla_oracle::vanilla_version_for_protocol(protocol)
            && !out.contains(&version) {
                out.push(version);
            }
    }
    out
}

/// 返回协议表中 4..=497 对应的全部原版版本名（社区映射候选别名）。
pub fn community_mapped_version_names() -> Vec<&'static str> {
    let mut out = Vec::new();
    for protocol in crate::all_supported_protocols() {
        if has_official_mappings(protocol) {
            continue;
        }
        for &version in qexed_packet_id_table::versions_of_protocol(protocol as u32) {
            if !out.contains(&version) {
                out.push(version);
            }
        }
    }
    out
}

/// 使用指定版本的无头原版客户端（官方 Mojang 映射或社区 Yarn 映射）运行探测。
///
/// - 1.14.4..26.4.1：VanillaGradle `joined-<version>.jar` + Mojang 官方映射；
/// - 1.7.2..1.14.3：官方混淆 client jar + Legacy Fabric Yarn / Fabric Yarn 扁平化社区映射
///   （`community-libs/<version>/flat-named-<version>.jar`，报告标注 `community-yarn`）。
///
/// 两条路径都直接驱动该版本原版 `ClientConnection`/`Connection` 与原版包 codec，
/// 不以自研 TCP 客户端或反射帧解码冒充。
pub fn run_headless_client_for_version(
    version: &str,
    options: &HeadlessClientOptions,
) -> Result<HeadlessClientReport, ProbeError> {
    if community_mapped_versions().contains(&version) {
        return run_community_headless_client_for_version(version, options);
    }
    let main_class = match version {
        "26.4" | "26.4.1" => "qexed.headless.HeadlessVanillaClient",
        "1.18.2" => "qexed.headless.HeadlessVanillaClient118",
        "1.17.1" => "qexed.headless.HeadlessVanillaClient117",
        _ => "qexed.headless.HeadlessVanillaClientAny",
    };
    let libs = ensure_headless_client_built_for(version)?;
    run_headless_client_with(&libs, main_class, options)
}

/// 社区 Yarn 映射无头客户端运行库目录（`build/community-libs/<version>`）。
pub fn community_libs_dir(version: &str) -> PathBuf {
    headless_client_dir()
        .join("build")
        .join("community-libs")
        .join(version)
}

/// 社区反射驱动编译目录（`build/community-driver`）。
fn community_driver_dir() -> PathBuf {
    headless_client_dir().join("build").join("community-driver")
}

/// 确保社区 Yarn 映射的无头原版客户端运行库与反射驱动已就绪。
///
/// 运行库由 `headless_client/tools/community/prepare.ps1` 从 Mojang 官方混淆 client jar、
/// Legacy Fabric Yarn / Fabric Yarn 映射和 TinyRemapper 生成；本函数校验产物并按需
/// 用 `javac` 编译纯反射驱动（不依赖 Gradle）。
pub fn ensure_community_client_built_for(version: &str) -> Result<PathBuf, ProbeError> {
    let _guard = headless_build_lock();
    let libs = community_libs_dir(version);
    let flat = libs.join(format!("flat-named-{version}.jar"));
    let index = libs.join(format!("flat-index-{version}.properties"));
    if !flat.is_file() || !index.is_file() {
        return Err(ProbeError::InvalidArgument(format!(
            "community Yarn runtime libs for {version} missing in {}; run `headless_client/tools/community/prepare.ps1 -Version {version}`",
            libs.display()
        )));
    }
    let driver_dir = community_driver_dir();
    let source = headless_client_dir()
        .join("src")
        .join("main")
        .join("java")
        .join("qexed")
        .join("headless")
        .join("HeadlessVanillaClientCommunity.java");
    let class_file = driver_dir
        .join("qexed")
        .join("headless")
        .join("HeadlessVanillaClientCommunity.class");
    let up_to_date = class_file.is_file()
        && source.metadata().and_then(|m| m.modified()).ok()
            <= class_file.metadata().and_then(|m| m.modified()).ok();
    if !up_to_date {
        let java = find_java_25()?;
        let jdk_home = java
            .parent()
            .and_then(|p| p.parent())
            .ok_or_else(|| ProbeError::InvalidArgument("cannot determine JDK_HOME from java".into()))?;
        let javac_exe = if cfg!(windows) { "javac.exe" } else { "javac" };
        let javac = jdk_home.join("bin").join(javac_exe);
        let javac = if javac.is_file() {
            javac
        } else {
            PathBuf::from(javac_exe)
        };
        let output = Command::new(javac)
            .arg("-d")
            .arg(&driver_dir)
            .arg(&source)
            .output()
            .map_err(ProbeError::Io)?;
        if !output.status.success() {
            return Err(ProbeError::InvalidArgument(format!(
                "javac HeadlessVanillaClientCommunity.java failed:\n{}",
                String::from_utf8_lossy(&output.stderr)
            )));
        }
    }
    Ok(libs)
}

fn community_classpath(version: &str, libs: &Path, driver: &Path) -> Result<String, ProbeError> {
    let mut paths = vec![libs.join(format!("flat-named-{version}.jar")), libs.to_path_buf()];
    let mut entries: Vec<PathBuf> = std::fs::read_dir(libs)
        .map_err(ProbeError::Io)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if !name.ends_with(".jar")
            || name.starts_with("flat-named-")
            || name.starts_with("named-")
            || name.starts_with("mcp-named-")
        {
            continue;
        }
        paths.push(path);
    }
    paths.push(driver.to_path_buf());
    std::env::join_paths(paths)
        .map(|s| s.to_string_lossy().into_owned())
        .map_err(|e| ProbeError::InvalidArgument(format!("community classpath: {e}")))
}

/// 使用社区 Yarn 映射的无头原版客户端（1.7.2..1.14.3）运行探测。
pub fn run_community_headless_client_for_version(
    version: &str,
    options: &HeadlessClientOptions,
) -> Result<HeadlessClientReport, ProbeError> {
    let libs = ensure_community_client_built_for(version)?;
    let driver = community_driver_dir();
    let classpath = community_classpath(version, &libs, &driver)?;
    let java = find_java_25()?;
    let mut report = run_java_report(
        &java,
        &classpath,
        "qexed.headless.HeadlessVanillaClientCommunity",
        Some(version),
        options,
    )?;
    if report.mapping == default_mapping() {
        report.mapping = "community-yarn".to_string();
    }
    Ok(report)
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
