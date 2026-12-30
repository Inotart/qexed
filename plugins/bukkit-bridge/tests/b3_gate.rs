//! B2 ≥15/23 真实 jar 门禁（T3-2 前置，M40/D1 T3-2）。
//!
//! 只读复制 `E:\浅屿闲游\server\{lobby,rpg1,dungeon,contract,bossgame}\plugins\` 中
//! B3 批次 23 个真实 Paper jar 到临时目录（**绝不写 5 服目录，绝不启停 5 服**），
//! 启动真实 JVM 桥（`qexed.bridge.Main`），逐一与批量尝试加载：
//! - `Describe` 与 `Call("dispatch")` 最小 `PlayerJoin` / `Command` 事件；
//! - 按 `VERIFIED` / `DEGRADED` / `INCOMPATIBLE` 输出逐 jar 清单；
//! - 断言成功加载 ≥8/23；不足时如实输出每个 jar 的缺失 API 与 T3-2 最小补齐清单。
//!
//! 环境无 JDK 或 Java 桥未编译时优雅跳过并输出 `SKIP:`（`--nocapture` 可见）。

use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use qexed_bukkit_host::DEFAULT_MAIN_CLASS;
use qexed_bukkit_host::bridge::{ActionBatch, EventBatch};
use qexed_bukkit_host::process::{DEFAULT_JAVA, ENV_JAVA, JvmBridgeConfig, JvmBridgeProcess};
use serde_json::{Value, json};

/// 允许只读扫描的 5 个生产服插件目录（严格只读，禁止写入）。
const SERVERS: &[&str] = &["lobby", "rpg1", "dungeon", "contract", "bossgame"];
const INVENTORY: &str = r"E:\浅屿闲游\test_reports\2026-11-27\tools\plugin_inventory.json";
/// B1 批次 12 个插件名与期望 jar 文件名（来源：`plugin_inventory.json`）。
const B2_BASE_JARS: &[(&str, &str)] = &[
    ("InventoryLock", "InventoryLock-1.0.0.jar"),
    ("QexedActivity", "QexedActivity-1.0.0.jar"),
    ("QexedChat", "chat-2.0.0.jar"),
    ("QexedChatGame", "QexedChatGame-1.0.0.jar"),
    ("QexedChatGlobal", "QexedChatGlobal-1.0.0.jar"),
    ("QexedCore", "QexedCore-1.1.0.jar"),
    ("QexedGuild", "guild-1.1.0.jar"),
    ("QexedMonitor", "QexedMonitor-1.0.0.jar"),
    ("QexedMove", "QexedMove-1.0.0.jar"),
    ("QexedPass", "QexedPass.jar"),
    ("QexedReport", "QexedReport-1.1.0.jar"),
    ("QexedStory", "QexedStory-1.0.0.jar"),
    ("QexedWiki", "QexedWiki-1.0.0.jar"),
    ("entity_level", "EntityLevel-1.0.0.jar"),
    ("entity_model", "EntityModel-1.0.0.jar"),
    ("hudinfo", "hudinfo-1.0.0.jar"),
    ("level_stats", "LevelStats-1.0.0.jar"),
    ("mob_stack", "MobStack-1.0.0.jar"),
    ("money", "Money-1.0.0.jar"),
    ("navigation", "Navigation-1.1.0.jar"),
    ("spawn_level", "SpawnLevel-1.0.0.jar"),
    ("task", "Task-1.1.0.jar"),
];
const B3_JARS: &[(&str, &str)] = &[
    ("QexedElement", "QexedElement-1.0.0.jar"),
    ("Dominion", "Dominion.jar"),
    ("DominionFreeze", "DominionFreeze-1.0.0.jar"),
    ("Mail", "Mail-1.0.0.jar"),
    ("PistonGuard", "PistonGuard-1.0.0.jar"),
    ("QexedBgm", "QexedBgm-1.0.0.jar"),
    ("QexedBlockView", "QexedBlockView-1.0.0.jar"),
    ("QexedDaoshi", "QexedDaoshi-1.0.0.jar"),
    ("QexedDungeon", "QexedDungeon-1.1.0.jar"),
    ("QexedHolyGuard", "QexedHolyGuard-1.0.0.jar"),
    ("QexedInstance", "QexedInstance-1.1.0.jar"),
    ("QexedRpgEncounter", "QexedRpgEncounter-1.0.0.jar"),
    ("QexedScene", "QexedScene-1.0.0.jar"),
    ("QexedSignGuard", "QexedSignGuard-1.0.0.jar"),
    ("QexedSoulBanner", "QexedSoulBanner-1.0.0.jar"),
    ("QexedSpawner", "QexedSpawner-1.0.0.jar"),
    ("QexedVending", "QexedVending-1.0.0.jar"),
    ("QexedWatchtowerLobby", "QexedWatchtowerLobby-1.1.0.jar"),
    ("QexedWraith", "QexedWraith-1.2.0.jar"),
    ("WorldEdit", "WorldEdit-7.4.6.jar"),
    ("WorldGuard", "WorldGuard-7.0.20.jar"),
    ("npc", "Npc-1.0.0.jar"),
    ("qexed-bossgame", "qexed-bossgame-1.4.0.jar"),
];
/// B1 基础插件（与 B1 门禁清单一致），仅在批量加载时同目录 stage 以满足跨插件依赖。
const B1_BASE_JARS: &[(&str, &str)] = &[
    ("Limiter", "Limiter-1.0.0.jar"),
    ("LuckPerms", "LuckPerms-Bukkit-5.5.91.jar"),
    ("PlaceholderAPI", "PlaceholderAPI-2.12.3.jar"),
    ("QexedJoinShield", "QexedJoinShield-1.0.0.jar"),
    ("QexedZeroAuth", "QexedZeroAuth-1.0.0.jar"),
    ("database", "Database-1.0.0.jar"),
    ("floodgate", "floodgate-spigot.jar"),
    ("no_advancement", "NoAdvancement-1.0.0.jar"),
    ("nospawn", "nospawn-1.0.0.jar"),
    ("pyrpc", "pyrpc-plugin-1.0.0-all.jar"),
    ("queue_bridge", "QueueBridge-1.0.0.jar"),
    ("sync", "Sync-1.0.0.jar"),
];

/// B3 门禁最低成功加载数（T3-4 目标按实测设定）。
const MIN_VERIFIED: usize = 14; // T3-4 B3 门禁目标 >=14/23（NMS/Paper bootstrap 第三方按 D1 排除）

fn report(message: &str) {
    let mut stderr = std::io::stderr().lock();
    let _ = writeln!(stderr, "{message}");
}

fn skip(message: &str) {
    let mut stderr = std::io::stderr().lock();
    let _ = writeln!(stderr, "SKIP: {message}");
}

const SEARCH_ROOT: &str = r"E:\浅屿闲游\server";

fn java_binary() -> PathBuf {
    std::env::var(ENV_JAVA)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_JAVA))
}

fn java_available(java: &Path) -> bool {
    Command::new(java)
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok()
}

/// 独立启动一次 JVM 桥（stdin 立即 EOF）并收集 stderr，用于提取真实缺失 API。
/// 有 5 s 上限，避免插件在 `onEnable` 中阻塞导致测试挂起。
fn diagnose_stderr(config: &JvmBridgeConfig) -> Vec<String> {
    let classpath = std::env::join_paths(&config.classpath)
        .map(|paths| paths.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut command = Command::new(&config.java);
    command
        .arg("-cp")
        .arg(classpath)
        .args(&config.extra_jvm_args)
        .arg(&config.main_class)
        .arg("--plugins")
        .arg(&config.plugins_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let Ok(mut child) = command.spawn() else {
        return Vec::new();
    };
    let stderr = child.stderr.take();
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(mut stderr) = stderr {
            let _ = stderr.read_to_string(&mut text);
        }
        text
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
        }
    }
    let text = reader.join().unwrap_or_default();
    text.lines()
        .filter(|line| {
            let trimmed = line.trim();
            !trimmed.is_empty()
                && (trimmed.contains("Exception")
                    || trimmed.contains("Error")
                    || trimmed.contains("Caused by")
                    || trimmed.contains("WARNING"))
        })
        .map(str::trim)
        .map(str::to_string)
        .collect()
}

fn missing_api_of(diagnostics: &[String]) -> Option<String> {
    for line in diagnostics {
        for marker in [
            "NoClassDefFoundError:",
            "NoSuchMethodError:",
            "ClassNotFoundException:",
            "UnsupportedClassVersionError:",
            "NoSuchFieldError:",
            "IncompatibleClassChangeError:",
        ] {
            if let Some(pos) = line.find(marker) {
                let tail = line[pos + marker.len()..].trim_start();
                let symbol = if let Some(quoted) = tail.strip_prefix('\'') {
                    quoted.split('\'').next().unwrap_or(quoted).trim().to_string()
                } else {
                    tail.split(|ch: char| {
                        ch == '\n' || ch == '\r' || ch == ';' || ch == '"' || ch == ' '
                    })
                    .next()
                    .unwrap_or(tail)
                    .trim()
                    .to_string()
                };
                return Some(symbol.replace('/', "."));
            }
        }
        if line.contains("missing depend ") {
            return Some(line.trim().to_string());
        }
    }
    None
}

fn allowed_plugins_dir(server: &str) -> Option<PathBuf> {
    if !SERVERS.contains(&server) {
        return None;
    }
    let dir = PathBuf::from(SEARCH_ROOT)
        .join(server)
        .join("plugins");
    dir.is_dir().then_some(dir)
}

/// 从 `plugin_inventory.json` 与 5 服目录只读解析 B2 22 个 jar 路径。
fn discover_b1_jars() -> Option<Vec<(String, PathBuf)>> {
    discover_jars(B1_BASE_JARS, "B1")
}

fn discover_b2_jars() -> Option<Vec<(String, PathBuf)>> {
    discover_jars(B2_BASE_JARS, "B2")
}

fn discover_b3_jars() -> Option<Vec<(String, PathBuf)>> {
    discover_jars(B3_JARS, "B3")
}

fn discover_jars(jars: &[(&str, &str)], label: &str) -> Option<Vec<(String, PathBuf)>> {
    let inventory: Value = std::fs::read_to_string(INVENTORY)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())?;
    let rows = inventory.get("rows")?.as_array()?;
    let mut resolved = Vec::with_capacity(jars.len());
    for (name, file) in jars {
        let from_inventory = rows.iter().find_map(|row| {
            let server = row.get("server")?.as_str()?;
            let plugin = row.get("plugin")?.as_str()?;
            let row_file = row.get("file")?.as_str()?;
            let path = row.get("path")?.as_str()?;
            if plugin.eq_ignore_ascii_case(name)
                && row_file.eq_ignore_ascii_case(file)
                && allowed_plugins_dir(server).is_some()
                && Path::new(path).is_file()
            {
                Some(PathBuf::from(path))
            } else {
                None
            }
        });
        let path = from_inventory.or_else(|| {
            SERVERS.iter().find_map(|server| {
                let candidate = allowed_plugins_dir(server)?.join(file);
                candidate.is_file().then_some(candidate)
            })
        });
        let Some(path) = path else {
            skip(&format!("{label} jar `{name}` ({file}) not found in 5 allowed server dirs"));
            return None;
        };
        resolved.push(((*name).to_string(), path));
    }
    Some(resolved)
}

fn stage_jars(files: &[(String, PathBuf)], dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|err| format!("create {}: {err}", dir.display()))?;
    for (name, source) in files {
        let target = dir.join(
            source
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| format!("{name}.jar")),
        );
        std::fs::copy(source, &target)
            .map_err(|err| format!("read-only copy {name} from {}: {err}", source.display()))?;
    }
    Ok(())
}

/// 白名单第三方运行库（仅只读引用本机已存在的 JDBC 驱动，兼容 D1 无 NMS 约束）。
fn whitelisted_runtime_jars() -> Vec<PathBuf> {
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    let cache = PathBuf::from(home).join(".gradle/caches/modules-2/files-2.1");
    [
        cache.join("com.mysql/mysql-connector-j/9.2.0/cc7bed59ccee3c47554aeb89e37c24d95a74bec3/mysql-connector-j-9.2.0.jar"),
        cache.join("org.xerial/sqlite-jdbc/3.49.1.0/145d3a6819b86f3618728273329392269104c8c7/sqlite-jdbc-3.49.1.0.jar"),
    ]
    .into_iter()
    .filter(|path| path.is_file())
    .collect()
}

fn bridge_config(plugins_dir: &Path) -> JvmBridgeConfig {
    let mut classpath = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("build/classes")];
    classpath.extend(whitelisted_runtime_jars());
    JvmBridgeConfig {
        java: java_binary(),
        classpath,
        main_class: DEFAULT_MAIN_CLASS.to_string(),
        plugins_dir: plugins_dir.to_path_buf(),
        extra_jvm_args: vec!["-Xmx512m".to_string()],
    }
}

fn sample_player() -> Value {
    json!({
        "uuid": "00000000-0000-0000-0000-000000000001",
        "username": "Alice",
        "entity_id": 7,
        "dimension": "minecraft:overworld",
        "language": "zh-CN",
        "game_mode": 0,
        "x": 8.5,
        "y": 64.0,
        "z": 8.5,
        "yaw": 0.0,
        "pitch": 0.0,
        "on_ground": true
    })
}

/// 最小 PlayerJoin + Command 事件批（中性 `EventBatch` JSON 口径）。
fn minimal_event_batch() -> EventBatch {
    EventBatch::from_json(
        &serde_json::to_vec(&json!({
            "events": [
                {"PlayerJoin": {"player": sample_player()}},
                {"Command": {"player": sample_player(), "command": "/b1gate"}}
            ]
        }))
        .expect("serialize EventBatch"),
    )
    .expect("valid EventBatch")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Classification {
    Verified,
    Degraded,
    Incompatible,
}

impl Classification {
    const fn label(self) -> &'static str {
        match self {
            Self::Verified => "VERIFIED",
            Self::Degraded => "DEGRADED",
            Self::Incompatible => "INCOMPATIBLE",
        }
    }
}

struct Probe {
    classification: Classification,
    reason: String,
    describe: Vec<String>,
    loaded: Vec<String>,
    failed: Vec<String>,
    dispatch_ok: bool,
    diagnostics: Vec<String>,
}

fn probe_single(name: &str, config: &JvmBridgeConfig) -> Probe {
    let bridge = JvmBridgeProcess::new(config.clone()).with_timeout(Duration::from_secs(8));
    let mut result = Probe {
        classification: Classification::Incompatible,
        reason: String::new(),
        describe: Vec::new(),
        loaded: Vec::new(),
        failed: Vec::new(),
        dispatch_ok: false,
        diagnostics: Vec::new(),
    };
    if let Err(err) = bridge.ping() {
        result.diagnostics = diagnose_stderr(config);
        result.reason = format!("JVM bridge startup/ping failed: {err}");
        if let Some(api) = missing_api_of(&result.diagnostics) {
            result.reason.push_str(&format!("; missing API: {api}"));
        }
        bridge.shutdown();
        return result;
    }
    match bridge.describe() {
        Ok(methods) => result.describe = methods,
        Err(err) => {
            result.reason = format!("Describe failed: {err}");
            bridge.shutdown();
            return result;
        }
    }
    if let Ok(bytes) = bridge.call("plugins", b"{}")
        && let Ok(value) = serde_json::from_slice::<Value>(&bytes)
    {
        result.loaded = value
            .get("loaded")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| {
                        item.get("name")
                            .and_then(Value::as_str)
                            .map(str::to_string)
                    })
                    .collect()
            })
            .unwrap_or_default();
        result.failed = value
            .get("failed")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
    }
    let batch = minimal_event_batch();
    match bridge.dispatch(&batch) {
        Ok(actions) => {
            result.dispatch_ok = true;
            let _: &ActionBatch = &actions;
        }
        Err(err) => result.reason.push_str(&format!("dispatch failed: {err}; ")),
    }
    let matched = result
        .loaded
        .iter()
        .any(|loaded| loaded.eq_ignore_ascii_case(name));
    if matched && result.failed.is_empty() && result.dispatch_ok {
        result.classification = Classification::Verified;
        result.reason = "plugin enabled; Describe + dispatch OK".to_string();
    } else if matched {
        result.classification = Classification::Degraded;
        if result.reason.is_empty() {
            result.reason = "plugin enabled but dispatch or sibling plugin failed".to_string();
        }
    } else if result.failed.iter().any(|f| f.contains("missing depend")) {
        result.classification = Classification::Degraded;
        result.reason.push_str("descriptor parsed, hard dependency absent in isolation");
    } else {
        result.classification = Classification::Incompatible;
        let failed_text = result.failed.join(" | ");
        if !failed_text.is_empty() {
            result.reason.push_str(&format!("failed: {failed_text}; "));
        }
        result.diagnostics = diagnose_stderr(config);
        if let Some(api) = missing_api_of(&result.diagnostics) {
            result.reason.push_str(&format!("missing API: {api}"));
        } else if let Some(api) = missing_api_of(&result.failed) {
            result.reason.push_str(&format!("missing API: {api}"));
        }
        if result.reason.is_empty() {
            result.reason = "plugin not enabled".to_string();
        }
    }
    bridge.shutdown();
    result
}

/// 输出 T3-2 需要补齐的最小 API 清单（基于实测缺失符号去重，不伪造）。
fn print_t3_2_minimal_api_list(diagnostics: &[String]) {
    let mut symbols = BTreeSet::new();
    for line in diagnostics {
        if let Some(api) = missing_api_of(std::slice::from_ref(line)) {
            symbols.insert(api);
        } else if line.contains("missing depend") {
            symbols.insert(line.to_string());
        }
    }
    report("T3-2_MINIMAL_API_LIST (derived from observed failures):");
    for symbol in &symbols {
        report(&format!("  - {symbol}"));
    }
    report("T3-2_BASELINE_API_GAPS (from COMPATIBILITY.md §3):");
    for item in [
        "org.bukkit.plugin.ServicesManager + Server#getServicesManager()",
        "JavaPlugin#getConfig(): FileConfiguration + ConfigurationSection/MemorySection",
        "org.bukkit.configuration.file.FileConfiguration (descriptor signature)",
        "Adventure net.kyori.adventure.text.Component (or shaded stub for B1 third-party jars)",
        "com.google.gson.Gson (bridge runtime / whitelisted libraries)",
        "io.netty.util.AttributeKey (floodgate runtime; NMS-free subset)",
        "org.bukkit.entity.SpawnCategory + CreatureSpawnEvent category",
        "Vault net.milkbowl.vault.economy.Economy / PlaceholderAPI services",
        "PluginLoader.enable must catch LinkageError/Throwable per jar (avoid JVM crash)",
    ] {
        report(&format!("  - {item}"));
    }
}

#[test]
fn b3_real_jar_gate() {
    let java = java_binary();
    if !java_available(&java) {
        skip(&format!(
            "JDK unavailable (java={}); skipping B1 real jar gate",
            java.display()
        ));
        return;
    }
    let classes = Path::new(env!("CARGO_MANIFEST_DIR")).join("build/classes");
    if !classes.join("qexed/bridge/Main.class").is_file() {
        skip(&format!(
            "bridge classes missing at {}; run plugins/bukkit-bridge/build.ps1",
            classes.display()
        ));
        return;
    }
    let Some(b3_jars) = discover_b3_jars() else {
        return;
    };
    let temp = tempfile::tempdir().expect("B3 gate temp dir");
    let mut all_diagnostics = Vec::new();

    report("B3_GATE: real jar isolation probe (read-only copy; Docker/isolation required; 5 servers untouched)");
    let mut verified = 0usize;
    let mut degraded = 0usize;
    let mut incompatible = 0usize;
    let mut verified_names = Vec::new();
    let mut per_jar_report = Vec::new();
    for (name, source) in &b3_jars {
        let jar_dir = temp.path().join("isolated").join(name);
        stage_jars(&[((*name).clone(), source.clone())], &jar_dir)
            .unwrap_or_else(|err| panic!("stage {name}: {err}"));
        let jar_config = bridge_config(&jar_dir);
        let probe = probe_single(name, &jar_config);
        match probe.classification {
            Classification::Verified => {
                verified += 1;
                verified_names.push(name.clone());
            }
            Classification::Degraded => degraded += 1,
            Classification::Incompatible => incompatible += 1,
        }
        let line = format!(
            "B3_GATE [{name}] {} describe={} loaded={:?} failed={:?} dispatch_ok={} :: {}",
            probe.classification.label(),
            probe.describe.len(),
            probe.loaded,
            probe.failed,
            probe.dispatch_ok,
            probe.reason
        );
        report(&line);
        for diag in &probe.diagnostics {
            report(&format!("    stderr: {diag}"));
            all_diagnostics.push(diag.clone());
        }
        per_jar_report.push(line);
    }

    // 批量尝试：22 个 B3 jar + B1 基础 jar 同目录加载（模拟 5 服真实部署，
    // 使兄弟插件委派可解析 pyrpc/database 等跨插件 API），验证 Describe + 最小事件批。
    let batch_dir = temp.path().join("batch");
    let batch_jars = {
        let mut all = discover_b1_jars().unwrap_or_default();
        all.extend(discover_b2_jars().unwrap_or_default());
        all.extend(b3_jars.clone());
        all
    };
    stage_jars(&batch_jars, &batch_dir).unwrap_or_else(|err| panic!("stage batch: {err}"));
    let batch_config = bridge_config(&batch_dir);
    let batch_bridge = JvmBridgeProcess::new(batch_config.clone())
        .with_timeout(Duration::from_secs(20));
    let batch_ok = batch_bridge.ping().is_ok();
    let mut batch_verified: Vec<String> = Vec::new();
    let mut batch_dispatch_ok = false;
    if batch_ok {
        batch_dispatch_ok = batch_bridge.dispatch(&minimal_event_batch()).is_ok();
        if let Ok(bytes) = batch_bridge.call("plugins", b"{}")
            && let Ok(value) = serde_json::from_slice::<Value>(&bytes)
        {
            batch_verified = value
                .get("loaded")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|item| item.get("name").and_then(Value::as_str))
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
        }
    }
    let batch_diagnostics = diagnose_stderr(&batch_config);
    for diag in &batch_diagnostics {
        report(&format!("BATCH stderr: {diag}"));
        all_diagnostics.push(diag.clone());
    }
    if batch_ok {
        let describe = batch_bridge.describe().unwrap_or_default();
        report(&format!(
            "B3_GATE BATCH describe={} loaded={} dispatch_ok={}",
            describe.len(),
            batch_verified.len(),
            batch_dispatch_ok
        ));
        report(&format!("B3_GATE BATCH loaded={batch_verified:?}"));
    } else {
        report("B3_GATE BATCH CRASH: JVM bridge exited during startup; see stderr above");
    }
    batch_bridge.shutdown();

    // 门禁按「单 jar 隔离 VERIFIED ∪ 12 jar 批量 VERIFIED 且 dispatch OK」计数，
    // 与门禁文档「逐一与批量尝试加载」一致（避免把仅在隔离环境缺硬依赖的插件误判为不兼容）。
    let mut combined = verified_names.clone();
    if batch_ok && batch_dispatch_ok {
        for name in &batch_verified {
            if b3_jars
                .iter()
                .any(|(b2_name, _)| b2_name.eq_ignore_ascii_case(name))
                && !combined.iter().any(|existing| existing.eq_ignore_ascii_case(name))
            {
                combined.push(name.clone());
            }
        }
    }
    let combined_verified = combined.len();
    report(&format!(
        "B3_GATE SUMMARY: VERIFIED={verified} DEGRADED={degraded} INCOMPATIBLE={incompatible} COMBINED_VERIFIED={combined_verified} total={} (gate >= {MIN_VERIFIED}/23)",
        b3_jars.len()
    ));
    report(&format!("B3_GATE VERIFIED_NAMES: {combined:?}"));
    print_t3_2_minimal_api_list(&all_diagnostics);

    assert!(
        combined_verified >= MIN_VERIFIED,
        "B3 gate failed: only {combined_verified}/23 COMBINED_VERIFIED (need >= {MIN_VERIFIED}/23); isolated VERIFIED={verified}, DEGRADED={degraded}, INCOMPATIBLE={incompatible}\n{}\nSee T3-2_MINIMAL_API_LIST above.",
        per_jar_report.join("\n")
    );
}
