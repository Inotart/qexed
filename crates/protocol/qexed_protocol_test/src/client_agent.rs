//! 真实原版 `net.minecraft.client.main.Main` + Java Agent 注入钩子驱动。
//!
//! 与 [`crate::headless`] 的「网络层外壳」不同，本模块启动**真正的原版客户端进程**，
//! 通过 `-javaagent` 做字节码注入：
//! - 拦截 GUI 显示（`Window.show`、`Gui.addInitialScreens`），不显示窗口而保留原版登录/资源加载/tick；
//! - 监听全部 `Client*PacketListener.handle*` 收包与 `Connection.send` 发包；
//! - 捕获包处理异常、`CrashReport.forThrowable` 与未捕获异常，落盘为 JSONL 事件流。
//!
//! Java 侧源码见 `client_agent/src/main/java/qexed/agent/ClientAgent.java`。
//! 用于需要覆盖原版主循环、真实登录链与 `ClientPacketListener` 的场景（例如 26.4.1
//! 协议 779 区块调色板崩溃的端到端复验）。

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::headless::{find_java_25, headless_client_dir};
use crate::ProbeError;

/// Agent 源码路径。
pub fn client_agent_source() -> PathBuf {
    headless_client_dir()
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("client_agent")
        .join("src")
        .join("main")
        .join("java")
        .join("qexed")
        .join("agent")
        .join("ClientAgent.java")
}

fn java_bin(java_home: &Path) -> PathBuf {
    let bin = java_home.join("bin");
    if cfg!(windows) {
        bin.join("java.exe")
    } else {
        bin.join("java")
    }
}

fn javac_bin(java_home: &Path) -> PathBuf {
    let bin = java_home.join("bin");
    if cfg!(windows) {
        bin.join("javac.exe")
    } else {
        bin.join("javac")
    }
}

fn jar_bin(java_home: &Path) -> PathBuf {
    let bin = java_home.join("bin");
    if cfg!(windows) {
        bin.join("jar.exe")
    } else {
        bin.join("jar")
    }
}

/// 从 `runtime-libs/<version>/asm-*.jar` 与 Agent 源码编译自包含的 `qexed-client-agent.jar`。
///
/// 把 ASM 类直接打进 Agent jar，避免 `-javaagent` 系统类加载器看不到应用 `-cp` 的问题。
pub fn build_client_agent(java_home: &Path, runtime_libs: &Path, out_dir: &Path) -> Result<PathBuf, ProbeError> {
    let asm_jar = find_asm_jar(runtime_libs)?;
    let source = client_agent_source();
    if !source.is_file() {
        return Err(ProbeError::InvalidArgument(format!(
            "client agent source not found: {}",
            source.display()
        )));
    }
    let classes = out_dir.join("classes");
    fs::create_dir_all(&classes)?;
    let output = Command::new(javac_bin(java_home))
        .arg("-cp")
        .arg(&asm_jar)
        .arg("-d")
        .arg(&classes)
        .arg(&source)
        .output()?;
    if !output.status.success() {
        return Err(ProbeError::InvalidArgument(format!(
            "javac client agent failed:\n{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )));
    }

    // 展开 asm jar 到 classes；删除 module-info.class 以免干扰 java.lang.instrument 可见性。
    let extract = Command::new(jar_bin(java_home))
        .arg("xf")
        .arg(&asm_jar)
        .current_dir(&classes)
        .output()?;
    if !extract.status.success() {
        return Err(ProbeError::InvalidArgument(format!(
            "jar xf {} failed:\n{}",
            asm_jar.display(),
            String::from_utf8_lossy(&extract.stderr)
        )));
    }
    let _ = fs::remove_file(classes.join("module-info.class"));

    let manifest = out_dir.join("manifest.mf");
    fs::write(
        &manifest,
        "Premain-Class: qexed.agent.ClientAgent\nCan-Retransform-Classes: true\n",
    )?;
    let agent_jar = out_dir.join("qexed-client-agent.jar");
    let _ = fs::remove_file(&agent_jar);
    let pack = Command::new(jar_bin(java_home))
        .arg("cfm")
        .arg(&agent_jar)
        .arg(&manifest)
        .arg("-C")
        .arg(&classes)
        .arg(".")
        .output()?;
    if !pack.status.success() {
        return Err(ProbeError::InvalidArgument(format!(
            "jar cfm client agent failed:\n{}",
            String::from_utf8_lossy(&pack.stderr)
        )));
    }
    Ok(agent_jar)
}

fn find_asm_jar(runtime_libs: &Path) -> Result<PathBuf, ProbeError> {
    let mut matches: Vec<PathBuf> = fs::read_dir(runtime_libs)?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.extension().and_then(|s| s.to_str()) == Some("jar")
                && p.file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(|n| n.starts_with("asm-"))
        })
        .collect();
    matches.sort();
    matches.pop().ok_or_else(|| {
        ProbeError::InvalidArgument(format!("asm-*.jar not found in {}", runtime_libs.display()))
    })
}

/// 真实客户端 + Agent 启动参数。
#[derive(Debug, Clone)]
pub struct RealClientAgentOptions {
    pub host: String,
    pub port: u16,
    pub username: String,
    /// 保存 assets/indexes 与 objects 的 `.minecraft` 目录（通过 `QEXED_REAL_CLIENT_MC_DIR` 提供）。
    pub mc_dir: PathBuf,
    /// 26.4.1 官方映射运行库目录（`headless_client/build/runtime-libs/26.4.1`）。
    pub runtime_libs: PathBuf,
    pub asset_index: String,
    pub java_home: Option<PathBuf>,
    /// 已编译的 agent jar；为 `None` 时自动构建到临时目录。
    pub agent_jar: Option<PathBuf>,
    /// `none`（默认）：保留真实窗口与渲染，仅跳过新手引导屏；`window`：noop 窗口显示以无头运行；`screen`：禁用 GUI 渲染。
    pub gui_mode: String,
    /// 进服后自动沿 +X 跨区块移动的步数（0 表示禁用）；经 LocalPlayer 主线程 setPos 触发真实移动包。
    pub auto_walk_steps: usize,
    /// 等待 `auto_walk_done` 后再结束（用于移动加载区块回归）。
    pub stop_after_auto_walk: bool,
    pub timeout_ms: u64,
    /// 达到该收包数即认为已进服并解码完区块，提前结束（0 表示等到超时）。
    pub stop_after_chunks: usize,
}

impl Default for RealClientAgentOptions {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_string(),
            port: 25565,
            username: "QexedAgentProbe".to_string(),
            mc_dir: PathBuf::from("."),
            runtime_libs: headless_client_dir()
                .join("build")
                .join("runtime-libs")
                .join("26.4.1"),
            asset_index: "26.4.1".to_string(),
            java_home: None,
            agent_jar: None,
            gui_mode: "none".to_string(),
            auto_walk_steps: 0,
            stop_after_auto_walk: false,
            timeout_ms: 90_000,
            stop_after_chunks: 0,
        }
    }
}

/// 一行 JSONL 事件。
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AgentEvent {
    pub seq: u64,
    #[serde(rename = "type")]
    pub event_type: String,
    #[serde(default)]
    pub detail: String,
}

/// 真实客户端 Agent 事件汇总报告。
#[derive(Debug, Clone, Serialize)]
pub struct AgentReport {
    pub ok: bool,
    pub outcome: String,
    pub events: usize,
    pub packet_enters: usize,
    pub packet_outs: usize,
    pub level_chunk_handlers: usize,
    pub player_loaded: usize,
    pub client_loaded: bool,
    pub level_load_started: usize,
    pub game_event_types: Vec<String>,
    pub gui_blocks: usize,
    pub attempts: usize,
    pub window_shown: usize,
    pub window_suppressed: usize,
    pub window_detail: String,
    pub auto_walk_steps: usize,
    pub auto_walk_done: bool,
    pub move_player_outs: usize,
    pub keep_alives_sent: usize,
    pub keep_alive_acks: usize,
    pub player_info_updates: usize,
    pub packet_errors: Vec<String>,
    pub crashes: Vec<String>,
    pub uncaught: Vec<String>,
    pub transform_errors: Vec<String>,
    pub key_events: Vec<AgentEvent>,
    pub stdout_tail: String,
    pub stderr_tail: String,
}

impl AgentReport {
    pub fn summary(&self) -> String {
        format!(
            "outcome={} events={} enter={} out={} chunks={} loaded={} client_loaded={} level_load_started={} game_events={:?} gui_blocks={} attempts={} window={} window_suppressed={} window_detail={:?} auto_walk_steps={} auto_walk_done={} move_outs={} keepalives={} keepalive_acks={} player_info_updates={} errors={} crashes={} uncaught={}",
            self.outcome,
            self.events,
            self.packet_enters,
            self.packet_outs,
            self.level_chunk_handlers,
            self.player_loaded,
            self.client_loaded,
            self.level_load_started,
            self.game_event_types,
            self.gui_blocks,
            self.attempts,
            self.window_shown,
            self.window_suppressed,
            self.window_detail,
            self.auto_walk_steps,
            self.auto_walk_done,
            self.move_player_outs,
            self.keep_alives_sent,
            self.keep_alive_acks,
            self.player_info_updates,
            self.packet_errors.len(),
            self.crashes.len(),
            self.uncaught.len()
        )
    }

    /// 过滤掉原版正常的多线程包排队信号，只保留真正的包处理失败。
    pub fn real_packet_errors(&self) -> Vec<&String> {
        self.packet_errors
            .iter()
            .filter(|e| !e.contains("RunningOnDifferentThreadException"))
            .collect()
    }

    /// 对失败给出可直接定位的根因；成功返回 `None`。
    pub fn diagnose(&self) -> Option<String> {
        diagnose_events(&self.key_events)
    }
}

fn is_player_loaded(event: &AgentEvent) -> bool {
    (event.event_type == "packet_out" && event.detail.contains("ServerboundPlayerLoadedPacket"))
        || (event.event_type == "method_enter"
            && event.detail.contains("ClientPacketListener.notifyPlayerLoaded"))
}

/// 解析 `window_shown` 事件里的 SDL 句柄与尺寸（`handle=<i64> size=<w>x<h>`）。
fn parse_window_detail(detail: &str) -> Option<(i64, u32, u32)> {
    let handle = detail
        .split("handle=")
        .nth(1)?
        .split_whitespace()
        .next()?
        .parse::<i64>()
        .ok()?;
    let size = detail.split("size=").nth(1)?.split_whitespace().next()?;
    let (w, h) = size.split_once('x')?;
    Some((handle, w.parse::<u32>().ok()?, h.parse::<u32>().ok()?))
}

fn diagnose_window_events(events: &[AgentEvent]) -> Option<String> {
    if let Some(e) = events.iter().find(|e| e.event_type == "window_suppressed") {
        return Some(format!("real SDL window suppressed (no window exists): {}", e.detail));
    }
    if let Some(e) = events.iter().find(|e| e.event_type == "window_shown") {
        match parse_window_detail(&e.detail) {
            Some((handle, w, h)) if handle != 0 && w > 0 && h > 0 => None,
            _ => Some(format!("real SDL window invalid (no usable window): {}", e.detail)),
        }
    } else if events.iter().any(|e| e.event_type == "agent_start") {
        Some("real SDL window was never shown (Window.show not reached)".to_string())
    } else {
        None
    }
}

/// 纯函数诊断：根据 Agent 事件流判断客户端为何没有解除「加载地形中」。
///
/// 这样测试失败时直接输出根因（例如漏发 `LEVEL_CHUNKS_LOAD_START(13)`、窗口被 noop 抑制），
/// 而不是只报一个笼统的断言失败。
fn diagnose_events(events: &[AgentEvent]) -> Option<String> {
    for (kind, label) in [
        ("crash", "client crash"),
        ("uncaught_exception", "uncaught exception"),
    ] {
        if let Some(e) = events.iter().find(|e| e.event_type == kind) {
            return Some(format!("{label}: {}", e.detail));
        }
    }
    if let Some(e) = events
        .iter()
        .find(|e| e.event_type == "packet_error" && !e.detail.contains("RunningOnDifferentThreadException"))
    {
        return Some(format!("packet handler error: {}", e.detail));
    }
    if !events.iter().any(|e| e.event_type == "agent_start") {
        return Some("agent did not start".to_string());
    }
    if let Some(window_diag) = diagnose_window_events(events) {
        return Some(window_diag);
    }
    if !events.iter().any(|e| {
        e.event_type == "method_enter" && e.detail.contains("Minecraft.onGameLoadFinished")
    }) && !events.iter().any(|e| e.event_type == "gui_blocked") {
        return Some(
            "client stalled before game load finished (bootstrap/resource loading; no connection attempted)"
                .to_string(),
        );
    }
    if !events.iter().any(|e| e.event_type == "packet_enter") {
        return Some(
            "client finished loading but never received any server packet (connection not established)"
                .to_string(),
        );
    }
    if events.iter().any(is_player_loaded) {
        return None;
    }
    let game_events: Vec<&str> = events
        .iter()
        .filter(|e| e.event_type == "packet_enter" && e.detail.contains("ClientboundGameEventPacket"))
        .filter_map(|e| e.detail.split("type=").nth(1))
        .filter_map(|tail| tail.split_whitespace().next())
        .collect();
    if !game_events.contains(&"LEVEL_CHUNKS_LOAD_START") {
        return Some(format!(
            "stuck in LevelLoadTracker.WaitingForServer: LEVEL_CHUNKS_LOAD_START(13) missing; observed game_event types={game_events:?}"
        ));
    }
    if !events.iter().any(|e| {
        e.event_type == "method_enter" && e.detail.contains("LevelLoadTracker.loadingPacketsReceived")
    }) {
        return Some(
            "LEVEL_CHUNKS_LOAD_START observed but LevelLoadTracker.loadingPacketsReceived() never called"
                .to_string(),
        );
    }
    if !events
        .iter()
        .any(|e| e.event_type == "client_loaded" && e.detail.contains("loaded=true"))
    {
        return Some(
            "stuck in LevelLoadTracker.WaitingForPlayerChunk: setClientLoaded(true) / ServerboundPlayerLoadedPacket never fired"
                .to_string(),
        );
    }
    Some("setClientLoaded(true) observed but ServerboundPlayerLoadedPacket missing".to_string())
}

fn read_tail(path: &Path, max_bytes: usize) -> String {
    let Ok(bytes) = fs::read(path) else {
        return String::new();
    };
    let start = bytes.len().saturating_sub(max_bytes);
    String::from_utf8_lossy(&bytes[start..]).into_owned()
}

fn parse_events(path: &Path) -> Vec<AgentEvent> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|line| serde_json::from_str::<AgentEvent>(line).ok())
        .collect()
}

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// 启动真实 `net.minecraft.client.main.Main` + Agent，等待区块解码后结束并返回事件报告。
pub fn run_real_client_agent(opts: &RealClientAgentOptions) -> Result<AgentReport, ProbeError> {
    let java_home = match opts.java_home.clone() {
        Some(home) => home,
        None => find_java_25()?
            .parent()
            .and_then(|bin| bin.parent())
            .map(Path::to_path_buf)
            .ok_or_else(|| ProbeError::InvalidArgument("cannot determine JAVA_HOME from java".into()))?,
    };
    if !opts.runtime_libs.is_dir() {
        return Err(ProbeError::InvalidArgument(format!(
            "runtime libs not found: {}",
            opts.runtime_libs.display()
        )));
    }
    let assets_dir = opts.mc_dir.join("assets");
    if !assets_dir.is_dir() {
        return Err(ProbeError::InvalidArgument(format!(
            "assets dir not found: {} (set QEXED_REAL_CLIENT_MC_DIR)",
            assets_dir.display()
        )));
    }

    // Windows 下 SDL/Vulkan 建窗后偶发资源加载卡死（未连服），对这类启动阶段卡死做一次有界重试；
    // 协议阶段失败不重试，避免掩盖真实回归。
    for attempt in 1..=2_u32 {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let work = std::env::temp_dir().join(format!(
        "qexed-real-agent-{}-{unique}-a{attempt}",
        std::process::id()
    ));
    let game_dir = work.join("game");
    fs::create_dir_all(&game_dir)?;
    let events_path = work.join("events.jsonl");
    let quickplay_path = work.join("quickplay.json");
    let stdout_path = work.join("stdout.log");
    let stderr_path = work.join("stderr.log");

    let agent_jar = match &opts.agent_jar {
        Some(jar) => jar.clone(),
        None => build_client_agent(&java_home, &opts.runtime_libs, &work.join("agent"))?,
    };

    let mut jars: Vec<PathBuf> = fs::read_dir(&opts.runtime_libs)?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("jar"))
        .collect();
    jars.sort();
    if jars.is_empty() {
        return Err(ProbeError::InvalidArgument(format!(
            "no jars in {}",
            opts.runtime_libs.display()
        )));
    }
    let cp = jars
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(if cfg!(windows) { ";" } else { ":" });

    let mut agent_arg = format!(
        "-javaagent:{}=events={},noGui=true,guiMode={}",
        agent_jar.display(),
        events_path.display(),
        opts.gui_mode
    );
    if opts.auto_walk_steps > 0 {
        agent_arg.push_str(&format!(",autoWalk={}", opts.auto_walk_steps));
    }
    let mut command = Command::new(java_bin(&java_home));
    command
        .arg("-Xmx1G")
        .arg(&agent_arg)
        .arg("-cp")
        .arg(&cp)
        .arg("net.minecraft.client.main.Main")
        .arg("--username")
        .arg(&opts.username)
        .arg("--uuid")
        .arg("00000000-0000-0000-0000-000000000001")
        .arg("--accessToken")
        .arg("0")
        .arg("--userType")
        .arg("legacy")
        .arg("--offlineDeveloperMode")
        .arg("--version")
        .arg("26.4.1")
        .arg("--versionType")
        .arg("release")
        .arg("--gameDir")
        .arg(&game_dir)
        .arg("--assetsDir")
        .arg(&assets_dir)
        .arg("--assetIndex")
        .arg(&opts.asset_index)
        .arg("--quickPlayMultiplayer")
        .arg(format!("{}:{}", opts.host, opts.port))
        .arg("--quickPlayPath")
        .arg(&quickplay_path)
        .arg("--width")
        .arg("854")
        .arg("--height")
        .arg("480")
        .stdout(Stdio::from(fs::File::create(&stdout_path)?))
        .stderr(Stdio::from(fs::File::create(&stderr_path)?));

    let child = command.spawn()?;
    let mut guard = ChildGuard(child);
    let start = Instant::now();
    let timeout = Duration::from_millis(opts.timeout_ms);
    let mut outcome = "timeout";
    while start.elapsed() < timeout {
        let events = parse_events(&events_path);
        let chunks = events
            .iter()
            .filter(|e| {
                e.event_type == "packet_enter"
                    && e.detail.contains("handleLevelChunkWithLight")
            })
            .count();
        let fatal = events.iter().any(|e| {
            e.event_type == "crash"
                || (e.event_type == "packet_error"
                    && !e.detail.contains("RunningOnDifferentThreadException"))
        });
        // 26.4.1 客户端通过 LevelLoadTracker 后才发 ServerboundPlayerLoadedPacket，
        // 解除「加载地形中」画面；缺少它就会一直卡住直到 30s 超时断开。
        let loaded = events.iter().any(is_player_loaded);
        let walk_done = opts.auto_walk_steps == 0
            || events.iter().any(|e| e.event_type == "auto_walk_done");
        if opts.stop_after_chunks > 0 && chunks >= opts.stop_after_chunks && loaded && walk_done {
            outcome = "player_loaded";
            break;
        }
        if opts.stop_after_auto_walk && walk_done && loaded {
            outcome = "player_loaded";
            thread::sleep(Duration::from_millis(1_500)); // 等最后一批区块与 keepalive 落盘
            break;
        }
        if fatal {
            outcome = "error_captured";
            break;
        }
        thread::sleep(Duration::from_millis(200));
    }
    thread::sleep(Duration::from_millis(800)); // 让最后一个 handler 完成解码并刷盘
    let _ = guard.0.kill();
    let _ = guard.0.wait();

    let events = parse_events(&events_path);
    if outcome == "timeout" && events.iter().any(|e| e.event_type == "agent_start") {
        outcome = "completed";
    }
    let keys: HashSet<&str> = [
        "agent_start", "gui_blocked", "method_enter", "crash", "uncaught_exception",
        "transform_error", "packet_enter", "packet_out", "client_loaded", "packet_error",
        "window_shown", "window_suppressed", "auto_walk_step", "auto_walk_chunk",
        "auto_walk_timeout", "auto_walk_done", "auto_walk_error",
    ]
    .into_iter()
    .collect();
    let key_events = events
        .iter()
        .filter(|e| keys.contains(e.event_type.as_str()))
        .cloned()
        .collect();

    let player_loaded = events.iter().filter(|e| is_player_loaded(e)).count();
    let window_valid = diagnose_window_events(&events).is_none();
    let report = AgentReport {
        ok: outcome != "timeout"
            && window_valid
            && player_loaded > 0
            && events.iter().any(|e| {
                e.event_type == "packet_enter" && e.detail.contains("handleLevelChunkWithLight")
            }),
        outcome: outcome.to_string(),
        events: events.len(),
        packet_enters: events.iter().filter(|e| e.event_type == "packet_enter").count(),
        packet_outs: events.iter().filter(|e| e.event_type == "packet_out").count(),
        level_chunk_handlers: events
            .iter()
            .filter(|e| {
                e.event_type == "packet_enter" && e.detail.contains("handleLevelChunkWithLight")
            })
            .count(),
        player_loaded,
        client_loaded: events
            .iter()
            .any(|e| e.event_type == "client_loaded" && e.detail.contains("loaded=true")),
        level_load_started: events
            .iter()
            .filter(|e| {
                e.event_type == "method_enter"
                    && e.detail.contains("LevelLoadTracker.loadingPacketsReceived")
            })
            .count(),
        game_event_types: events
            .iter()
            .filter(|e| e.event_type == "packet_enter" && e.detail.contains("ClientboundGameEventPacket"))
            .filter_map(|e| e.detail.split("type=").nth(1))
            .filter_map(|tail| tail.split_whitespace().next())
            .map(str::to_string)
            .collect(),
        gui_blocks: events.iter().filter(|e| e.event_type == "gui_blocked").count(),
        attempts: attempt as usize,
        window_shown: events.iter().filter(|e| e.event_type == "window_shown").count(),
        window_suppressed: events.iter().filter(|e| e.event_type == "window_suppressed").count(),
        window_detail: events
            .iter()
            .find(|e| e.event_type == "window_shown")
            .map(|e| e.detail.clone())
            .unwrap_or_default(),
        auto_walk_steps: events
            .iter()
            .filter(|e| e.event_type == "auto_walk_step")
            .count(),
        auto_walk_done: events.iter().any(|e| e.event_type == "auto_walk_done"),
        move_player_outs: events
            .iter()
            .filter(|e| e.event_type == "packet_out" && e.detail.contains("ServerboundMovePlayerPacket"))
            .count(),
        keep_alives_sent: events
            .iter()
            .filter(|e| e.event_type == "packet_enter" && e.detail.contains("ClientboundKeepAlivePacket"))
            .count(),
        keep_alive_acks: events
            .iter()
            .filter(|e| e.event_type == "packet_out" && e.detail.contains("ServerboundKeepAlivePacket"))
            .count(),
        player_info_updates: events
            .iter()
            .filter(|e| e.event_type == "packet_enter" && e.detail.contains("ClientboundPlayerInfoUpdatePacket"))
            .count(),
        packet_errors: events
            .iter()
            .filter(|e| e.event_type == "packet_error")
            .map(|e| e.detail.clone())
            .collect(),
        crashes: events
            .iter()
            .filter(|e| e.event_type == "crash")
            .map(|e| e.detail.clone())
            .collect(),
        uncaught: events
            .iter()
            .filter(|e| e.event_type == "uncaught_exception")
            .map(|e| e.detail.clone())
            .collect(),
        transform_errors: events
            .iter()
            .filter(|e| e.event_type == "transform_error")
            .map(|e| e.detail.clone())
            .collect(),
        key_events,
        stdout_tail: read_tail(&stdout_path, 8_192),
        stderr_tail: read_tail(&stderr_path, 4_096),
    };
    if let Some(diag) = report.diagnose()
        && attempt == 1 && diag.contains("stalled before game load finished") {
            qexed_log::stderr_line(&format!("real client agent bootstrap stalled, retrying once: {}", report.summary()));
            continue;
        }
    return Ok(report);
    }
    unreachable!("loop always returns")
}

#[cfg(test)]
mod tests {
    use super::{diagnose_events, AgentEvent};

    fn event(seq: u64, event_type: &str, detail: &str) -> AgentEvent {
        AgentEvent {
            seq,
            event_type: event_type.to_string(),
            detail: detail.to_string(),
        }
    }

    const WINDOW: (&str, &str) = (
        "window_shown",
        "window=com.mojang.blaze3d.platform.Window handle=140737488355328 size=854x480 fb=854x480",
    );
    const GAME_LOADED: (&str, &str) = (
        "method_enter",
        "net/minecraft/client/Minecraft.onGameLoadFinished",
    );

    /// 回归 M15：如果服务端又错发 game_event(3)，诊断必须直接指出缺失 13。
    #[test]
    fn diagnose_catches_missing_level_chunks_load_start() {
        let events = vec![
            event(1, "agent_start", "java=25.0.2"),
            event(2, WINDOW.0, WINDOW.1),
            event(3, GAME_LOADED.0, GAME_LOADED.1),
            event(4, "packet_enter", "listener=ClientPacketListener method=handleGameEvent packet=net.minecraft.network.protocol.game.ClientboundGameEventPacket type=CHANGE_GAME_MODE"),
            event(3, "packet_enter", "listener=ClientPacketListener method=handleLevelChunkWithLight packet=net.minecraft.network.protocol.game.ClientboundLevelChunkWithLightPacket"),
            event(4, "packet_error", "listener=ClientPacketListener method=handleGameEvent net.minecraft.server.RunningOnDifferentThreadException"),
        ];
        let diag = diagnose_events(&events).expect("must detect stuck client");
        assert!(diag.contains("LEVEL_CHUNKS_LOAD_START(13) missing"), "{diag}");
        assert!(diag.contains("CHANGE_GAME_MODE"), "{diag}");
    }

    /// 区分「没收到 13」与「收到 13 但卡在等待玩家 section 编译」。
    #[test]
    fn diagnose_catches_stuck_waiting_for_player_chunk() {
        let events = vec![
            event(1, "agent_start", "java=25.0.2"),
            event(2, WINDOW.0, WINDOW.1),
            event(3, GAME_LOADED.0, GAME_LOADED.1),
            event(4, "packet_enter", "listener=ClientPacketListener method=handleGameEvent packet=net.minecraft.network.protocol.game.ClientboundGameEventPacket type=LEVEL_CHUNKS_LOAD_START"),
            event(5, "method_enter", "net/minecraft/client/multiplayer/LevelLoadTracker.loadingPacketsReceived"),
            event(6, "client_loaded", "loaded=false"),
        ];
        let diag = diagnose_events(&events).expect("must detect stuck client");
        assert!(diag.contains("WaitingForPlayerChunk"), "{diag}");
    }

    #[test]
    fn diagnose_ok_when_player_loaded() {
        let events = vec![
            event(1, "agent_start", "java=25.0.2"),
            event(2, WINDOW.0, WINDOW.1),
            event(3, GAME_LOADED.0, GAME_LOADED.1),
            event(4, "packet_enter", "listener=ClientPacketListener method=handleGameEvent packet=net.minecraft.network.protocol.game.ClientboundGameEventPacket type=LEVEL_CHUNKS_LOAD_START"),
            event(5, "client_loaded", "loaded=true"),
            event(6, "packet_out", "packet=net.minecraft.network.protocol.game.ServerboundPlayerLoadedPacket"),
        ];
        assert_eq!(diagnose_events(&events), None);
    }

    /// 自动化测试必须捕获「窗口根本不存在」：noop Window.show() 不再被当成成功。
    #[test]
    fn diagnose_catches_suppressed_or_missing_window() {
        let suppressed = vec![
            event(1, "agent_start", "java=25.0.2"),
            event(2, "window_suppressed", "com/mojang/blaze3d/platform/Window.show"),
            event(3, "packet_out", "packet=net.minecraft.network.protocol.game.ServerboundPlayerLoadedPacket"),
        ];
        let diag = diagnose_events(&suppressed).expect("must detect suppressed window");
        assert!(diag.contains("window suppressed"), "{diag}");

        let missing = vec![
            event(1, "agent_start", "java=25.0.2"),
            event(2, "packet_out", "packet=net.minecraft.network.protocol.game.ServerboundPlayerLoadedPacket"),
        ];
        let diag = diagnose_events(&missing).expect("must detect missing window");
        assert!(diag.contains("never shown"), "{diag}");

        let zero_handle = vec![
            event(1, "agent_start", "java=25.0.2"),
            event(2, "window_shown", "window=com.mojang.blaze3d.platform.Window handle=0 size=0x0 fb=0x0"),
            event(3, "packet_out", "packet=net.minecraft.network.protocol.game.ServerboundPlayerLoadedPacket"),
        ];
        let diag = diagnose_events(&zero_handle).expect("must detect invalid window");
        assert!(diag.contains("window invalid"), "{diag}");
    }

    /// 窗口已创建但还没连服时，不能误报「缺 LEVEL_CHUNKS_LOAD_START(13)」。
    #[test]
    fn diagnose_catches_bootstrap_stall_before_connection() {
        let events = vec![
            event(1, "agent_start", "java=25.0.2"),
            event(2, WINDOW.0, WINDOW.1),
            event(3, "method_enter", "net/minecraft/client/Minecraft.run"),
        ];
        let diag = diagnose_events(&events).expect("must detect bootstrap stall");
        assert!(diag.contains("stalled before game load finished"), "{diag}");
    }
}
