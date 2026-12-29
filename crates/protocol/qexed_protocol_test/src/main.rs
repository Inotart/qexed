//! qexed_protocol_test CLI：以真实 Minecraft 客户端身份探测服务器（支持全版本 4..=779）。
//!
//! 示例：
//! ```text
//! cargo run -p qexed_protocol_test -- --addr 127.0.0.1:25565 --version 26.4.1 --username Steve
//! cargo run -p qexed_protocol_test -- --addr 127.0.0.1:25565 --all-protocols
//! cargo run -p qexed_protocol_test -- --self-test
//! cargo run -p qexed_protocol_test -- --self-test --online --json
//! ```

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use qexed_protocol_test::client::{ClientOptions, RealClient};
use qexed_protocol_test::harness::{
    MockVerifier, SuiteOptions, mock_auth, mojang_auth, run_suite, spawn_local_server,
};
use qexed_protocol_test::headless::{
    HeadlessClientOptions, HeadlessMode, community_mapped_versions, official_mapped_version_names,
    run_headless_client_for_version,
};
use qexed_protocol_test::matrix::{MatrixOptions, run_parallel_matrix};
use qexed_protocol_test::vanilla_oracle::{
    VanillaOracleReport, run_vanilla_oracle, vanilla_version_for_protocol,
};
use qexed_protocol_test::{ClientReport, ProbeMode, protocol_label, resolve_protocol};
use qexed_status::ServerSettings;

#[derive(serde::Serialize)]
struct OracleLine {
    protocol: i32,
    version: &'static str,
    generation: Option<String>,
    decoded: usize,
    failed: usize,
    total_frames: usize,
    ok: bool,
    error: Option<String>,
    samples: Vec<String>,
    errors: Vec<String>,
}

fn oracle_line_from(protocol: i32, result: Result<VanillaOracleReport, String>) -> OracleLine {
    let version = vanilla_version_for_protocol(protocol).unwrap_or("unknown");
    match result {
        Ok(report) => {
            let ok = report.ok && report.failed == 0 && report.decoded > 0;
            OracleLine {
                protocol,
                version,
                generation: Some(report.generation),
                decoded: report.decoded,
                failed: report.failed,
                total_frames: report.total_frames,
                ok,
                error: None,
                samples: report.samples,
                errors: report.errors,
            }
        }
        Err(err) => OracleLine {
            protocol,
            version,
            generation: None,
            decoded: 0,
            failed: 0,
            total_frames: 0,
            ok: false,
            error: Some(err),
            samples: Vec::new(),
            errors: Vec::new(),
        },
    }
}

/// 对每个协议的捕获帧调用对应版本原版客户端解码器；返回全部协议是否通过。
async fn verify_with_oracle(reports: &[ClientReport], json: bool) -> bool {
    let mut lines = Vec::new();
    for report in reports {
        if !report.is_success() || report.frames.is_empty() {
            continue;
        }
        let protocol = report.protocol;
        let frames = report.frames.clone();
        let result = match tokio::task::spawn_blocking(move || {
            run_vanilla_oracle(protocol, &frames).map_err(|e| e.to_string())
        })
        .await
        {
            Ok(res) => res,
            Err(err) => Err(format!("oracle task panicked: {err}")),
        };
        lines.push(oracle_line_from(protocol, result));
    }
    if json {
        qexed_log::stderr_line(&serde_json::to_string_pretty(&lines).expect(
            "serialize vanilla oracle results",
        ));
    } else {
        for line in &lines {
            qexed_log::stdout_line(&oracle_line_display(line).to_string());
        }
    }
    let passed = lines.iter().filter(|l| l.ok).count();
    qexed_log::stdout_line(&format!("vanilla-oracle: {}/{} protocols decoded by official vanilla clients", passed, lines.len()));
    if lines.is_empty() || passed != lines.len() {
        for line in lines.iter().filter(|l| !l.ok) {
            qexed_log::stderr_line(&format!("[ORACLE FAIL] {}", oracle_line_display(line)));
        }
        return false;
    }
    true
}

fn oracle_line_display(line: &OracleLine) -> String {
    match (&line.generation, &line.error) {
        (Some(generation), None) => format!(
            "[ORACLE] {:<28} mc={} gen={} frames={}/{}",
            protocol_label(line.protocol),
            line.version,
            generation,
            line.decoded,
            line.total_frames
        ),
        (_, Some(err)) => format!(
            "[ORACLE FAIL] {:<28} mc={} err={}",
            protocol_label(line.protocol),
            line.version,
            err
        ),
        _ => format!(
            "[ORACLE FAIL] {:<28} mc={} frames={}/{} errors={:?}",
            protocol_label(line.protocol),
            line.version,
            line.decoded,
            line.total_frames,
            line.errors
        ),
    }
}

struct Args {
    addr: String,
    protocol: Option<i32>,
    username: String,
    online: bool,
    mode: ProbeMode,
    all_protocols: bool,
    all_versions_parallel: bool,
    jobs: usize,
    self_test: bool,
    compression_threshold: i32,
    timeout_secs: f64,
    idle_ms: u64,
    strict_play: bool,
    keep_alive: bool,
    headless: bool,
    headless_version: String,
    headless_self_test: bool,
    vanilla_oracle: bool,
    matrix_oracle: bool,
    json: bool,
    quiet: bool,
    help: bool,
}

fn usage() -> &'static str {
    "\
qexed_protocol_test — 全版本真实客户端进服测试工具 (4..=779, 54 protocols)

用法:
  qexed_protocol_test [OPTIONS]

选项:
  --addr <HOST:PORT>       目标服务器地址 (默认 127.0.0.1:25565)
  --protocol <N>           协议号 (4..=779，默认 779)
  --version <MC_VERSION>   游戏版本 (如 26.4.1 / 1.21.4 / v1_21_4；与 --protocol 互斥)
  --username <NAME>        玩家名 (默认 QexedProbe)
  --online                 在线模式登录 (旧版 RSA / 26.4 X25519 会话派生)
  --mode <status|login|all> 探测模式 (默认 all：先 status 再 login)
  --all-protocols          对全部 54 个协议依次执行真实客户端探测
  --all-versions-parallel  一次性并行全版本矩阵测试（真实客户端 + 原版 codec + 映射版无头客户端）
  --jobs <N>               并行矩阵最大并发数 (默认 8)
  --self-test              启动内置 qexed_hand 并在其上运行全版本自测
  --compression <N>        --self-test 服务端压缩阈值 (默认 256；负数关闭)
  --timeout <SECS>         单步超时秒数 (默认 10)
  --idle-ms <MS>           Play 初始帧静默窗口 (默认 150)
  --no-strict-play         关闭 Play 初始帧数量严格校验 (用于第三方服务器)
  --no-keep-alive          进入 Play 后不发送客户端保活包
  --headless               使用 VanillaGradle 原版无头客户端探测 --addr
  --headless-version <V>    无头原版客户端版本（1.14.4+ 官方映射或 1.7.2–1.14.3 社区 Yarn 映射，默认 26.4.1）
  --headless-self-test     启动内置 qexed_hand 并用原版无头客户端走 Status + Login
  --vanilla-oracle         用协议对应版本的原版客户端 codec 逐帧验证探测帧（可配合 --self-test / --all-protocols / --protocol）
  --matrix-oracle          在 --all-versions-parallel 中额外执行 ASM 反射 oracle 诊断（较慢，默认关闭）
  --json                   以 JSON 输出探测报告
  --quiet                  抑制逐包/逐协议日志，仅输出汇总
  -h, --help               显示帮助

示例:
  cargo run -p qexed_protocol_test -- --self-test
  cargo run -p qexed_protocol_test -- --vanilla-oracle --self-test
  cargo run -p qexed_protocol_test -- --addr 127.0.0.1:25565 --version 1.21.4 --username Steve
  cargo run -p qexed_protocol_test -- --addr 127.0.0.1:25565 --all-protocols --mode status
"
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        addr: "127.0.0.1:25565".to_string(),
        protocol: None,
        username: "QexedProbe".to_string(),
        online: false,
        mode: ProbeMode::All,
        all_protocols: false,
        all_versions_parallel: false,
        jobs: 8,
        self_test: false,
        compression_threshold: 256,
        timeout_secs: 10.0,
        idle_ms: 150,
        strict_play: true,
        keep_alive: true,
        headless: false,
        headless_version: "26.4.1".to_string(),
        headless_self_test: false,
        vanilla_oracle: false,
        matrix_oracle: false,
        json: false,
        quiet: false,
        help: false,
    };
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < raw.len() {
        let key = raw[i].as_str();
        let next = |i: &mut usize| -> Result<String, String> {
            *i += 1;
            raw.get(*i)
                .cloned()
                .ok_or_else(|| format!("missing value for {key}"))
        };
        match key {
            "-h" | "--help" => args.help = true,
            "--addr" => args.addr = next(&mut i)?,
            "--protocol" => {
                if args.protocol.is_some() {
                    return Err("--protocol and --version are mutually exclusive".into());
                }
                args.protocol = Some(
                    next(&mut i)?
                        .parse()
                        .map_err(|_| "invalid --protocol (expected integer)".to_string())?,
                );
            }
            "--version" => {
                if args.protocol.is_some() {
                    return Err("--protocol and --version are mutually exclusive".into());
                }
                let raw_version = next(&mut i)?;
                args.protocol = Some(
                    resolve_protocol(&raw_version)
                        .ok_or_else(|| format!("unknown Minecraft version: {raw_version}"))?,
                );
            }
            "--username" => args.username = next(&mut i)?,
            "--online" => args.online = true,
            "--mode" => {
                args.mode = match next(&mut i)?.as_str() {
                    "status" => ProbeMode::Status,
                    "login" => ProbeMode::Login,
                    "all" => ProbeMode::All,
                    other => return Err(format!("invalid --mode {other:?}")),
                };
            }
            "--all-protocols" => args.all_protocols = true,
            "--all-versions-parallel" => args.all_versions_parallel = true,
            "--jobs" => args.jobs = next(&mut i)?.parse().map_err(|_| "invalid --jobs".to_string())?,
            "--self-test" => args.self_test = true,
            "--compression" => args.compression_threshold = next(&mut i)?.parse().map_err(|_| "invalid --compression".to_string())?,
            "--timeout" => args.timeout_secs = next(&mut i)?.parse().map_err(|_| "invalid --timeout".to_string())?,
            "--idle-ms" => args.idle_ms = next(&mut i)?.parse().map_err(|_| "invalid --idle-ms".to_string())?,
            "--no-strict-play" => args.strict_play = false,
            "--no-keep-alive" => args.keep_alive = false,
            "--headless" => args.headless = true,
            "--headless-version" => args.headless_version = next(&mut i)?,
            "--headless-self-test" => args.headless_self_test = true,
            "--vanilla-oracle" => args.vanilla_oracle = true,
            "--matrix-oracle" => args.matrix_oracle = true,
            "--json" => args.json = true,
            "--quiet" => args.quiet = true,
            other => return Err(format!("unknown option {other:?}")),
        }
        i += 1;
    }
    if args.timeout_secs <= 0.0 {
        return Err("--timeout must be positive".into());
    }
    let mut supported = official_mapped_version_names();
    supported.extend(community_mapped_versions());
    if !supported.contains(&args.headless_version.as_str()) {
        return Err(format!(
            "unsupported --headless-version {:?} (requires Mojang official mappings 1.14.4+ or prepared community Yarn mappings 1.7.2–1.14.3; available: {})",
            args.headless_version,
            supported.join(", ")
        ));
    }
    Ok(args)
}

fn resolve_addr(raw: &str) -> Result<SocketAddr, String> {
    use std::net::ToSocketAddrs;
    raw.to_socket_addrs()
        .map_err(|e| format!("cannot resolve --addr {raw:?}: {e}"))?
        .next()
        .ok_or_else(|| format!("no address resolved for {raw:?}"))
}

fn client_options(args: &Args, log: Option<Arc<dyn Fn(&str) + Send + Sync>>) -> ClientOptions {
    let addr = resolve_addr(&args.addr).unwrap_or_else(|_| SocketAddr::from(([127, 0, 0, 1], 25565)));
    ClientOptions {
        username: args.username.clone(),
        online_mode: args.online,
        mode: args.mode,
        step_timeout: Duration::from_secs_f64(args.timeout_secs),
        play_idle_window: Duration::from_millis(args.idle_ms),
        strict_play_sequence: args.strict_play,
        send_play_keep_alive: args.keep_alive,
        server_host: addr.ip().to_string(),
        server_port: addr.port(),
        log,
    }
}

#[tokio::main(flavor = "multi_thread")]
async fn main() {
    let args = match parse_args() {
        Ok(args) => args,
        Err(err) => {
            qexed_log::stderr_line(&format!("error: {err}\n\n{}", usage()));
            std::process::exit(2);
        }
    };
    if args.help {
        qexed_log::stdout_write(usage());
        return;
    }

    if args.headless || args.headless_self_test {
        let server = if args.headless_self_test {
            let settings = ServerSettings {
                compression_threshold: args.compression_threshold,
                online_mode: args.online,
                max_players: 42,
                ..ServerSettings::default()
            };
            let auth = if args.online {
                mock_auth(Arc::new(MockVerifier::accept()))
            } else {
                mojang_auth()
            };
            match spawn_local_server(settings, auth).await {
                Ok(server) => Some(server),
                Err(err) => {
                    qexed_log::stderr_line(&format!("failed to start local server: {err}"));
                    std::process::exit(1);
                }
            }
        } else {
            None
        };
        let addr = match &server {
            Some(server) => server.addr,
            None => match resolve_addr(&args.addr) {
                Ok(addr) => addr,
                Err(err) => {
                    qexed_log::stderr_line(&err);
                    std::process::exit(2);
                }
            },
        };
        let modes = match args.mode {
            ProbeMode::Status => vec![HeadlessMode::Status],
            ProbeMode::Login => vec![HeadlessMode::Login],
            ProbeMode::All => vec![HeadlessMode::Status, HeadlessMode::Login],
        };
        let timeout_ms = (args.timeout_secs * 1000.0).max(1000.0) as u64;
        let mut reports = Vec::new();
        for mode in modes {
            let options = HeadlessClientOptions {
                host: addr.ip().to_string(),
                port: addr.port(),
                username: args.username.clone(),
                mode,
                timeout_ms,
            };
            let version = args.headless_version.clone();
            let report = match tokio::task::spawn_blocking(move || {
                run_headless_client_for_version(&version, &options)
            })
            .await {
                Ok(Ok(report)) => report,
                Ok(Err(err)) => {
                    qexed_log::stderr_line(&format!("[FAIL] headless vanilla {mode:?}: {err}"));
                    std::process::exit(1);
                }
                Err(err) => {
                    qexed_log::stderr_line(&format!("[FAIL] headless vanilla join error: {err}"));
                    std::process::exit(1);
                }
            };
            if !args.quiet && !args.json {
                qexed_log::stdout_line(&report.summary().to_string());
            }
            reports.push(report);
        }
        if let Some(server) = server {
            server.stop().await;
        }
        if args.json {
            qexed_log::stdout_line(&serde_json::to_string_pretty(&reports).expect("serialize headless reports").to_string());
        }
        if !reports.iter().all(|report| report.ok) {
            std::process::exit(1);
        }
        return;
    }

    let log: Option<Arc<dyn Fn(&str) + Send + Sync>> = if args.quiet || args.json {
        None
    } else {
        Some(Arc::new(|line: &str| qexed_log::stdout_line(line)))
    };

    if args.all_versions_parallel {
        let matrix = MatrixOptions {
            protocols: match args.protocol {
                Some(protocol) => vec![protocol],
                None => Vec::new(),
            },
            jobs: args.jobs,
            username: args.username.clone(),
            mode: args.mode,
            step_timeout: Duration::from_secs_f64(args.timeout_secs),
            play_idle_window: Duration::from_millis(args.idle_ms),
            strict_play_sequence: args.strict_play,
            include_oracle: args.matrix_oracle,
            compression_threshold: args.compression_threshold,
            ..Default::default()
        };
        let report = match run_parallel_matrix(matrix).await {
            Ok(report) => report,
            Err(err) => {
                qexed_log::stderr_line(&format!("[FAIL] parallel matrix: {err}"));
                std::process::exit(1);
            }
        };
        if args.json {
            qexed_log::stdout_line(&serde_json::to_string_pretty(&report).expect("serialize matrix report").to_string());
        } else {
            for row in &report.rows {
                qexed_log::stdout_line(&row.display().to_string());
            }
            let mapped_play = report.rows.iter().filter(|r| r.headless_ok == Some(true)).count();
            let official_play = report
                .rows
                .iter()
                .filter(|r| r.headless_ok == Some(true) && r.headless_mapping.as_deref() != Some("community-yarn"))
                .count();
            let community_play = mapped_play - official_play;
            let no_headless = report.rows.iter().filter(|r| r.headless_ok.is_none()).count();
            qexed_log::stdout_line(&format!("parallel-matrix: {}/{} passed (jobs={}, elapsed={}ms, mapped-headless={}, official={}, community={}, no-headless={})",
                report.passed,
                report.total,
                report.jobs,
                report.elapsed_ms,
                mapped_play,
                official_play,
                community_play,
                no_headless));
        }
        if !report.is_success() {
            std::process::exit(1);
        }
        return;
    }

    if args.self_test {
        let settings = ServerSettings {
            compression_threshold: args.compression_threshold,
            online_mode: args.online,
            max_players: 42,
            kick_message: "Kicked during configuration".to_string(),
            ..ServerSettings::default()
        };
        let auth = if args.online {
            mock_auth(Arc::new(MockVerifier::accept()))
        } else {
            mojang_auth()
        };
        let server = match spawn_local_server(settings, auth).await {
            Ok(server) => server,
            Err(err) => {
                qexed_log::stderr_line(&format!("failed to start local server: {err}"));
                std::process::exit(1);
            }
        };
        let mut suite = SuiteOptions::for_server(server.addr);
        suite.protocols = match args.protocol {
            Some(protocol) => vec![protocol],
            None => Vec::new(),
        };
        suite.username = args.username.clone();
        suite.online = args.online;
        suite.mode = args.mode;
        suite.step_timeout = Duration::from_secs_f64(args.timeout_secs);
        suite.play_idle_window = Duration::from_millis(args.idle_ms);
        suite.strict_play_sequence = args.strict_play;
        suite.log = log.clone();

        let report = run_suite(suite).await;
        server.stop().await;
        if args.json {
            qexed_log::stdout_line(&serde_json::to_string_pretty(&report.reports).expect("serialize suite reports").to_string());
        } else if args.quiet {
            for (protocol, err) in &report.failed {
                qexed_log::stderr_line(&format!("[FAIL] {}: {err}", protocol_label(*protocol)));
            }
        }
        qexed_log::stdout_line(&format!("self-test: {}/{} passed (online={}, compression={})",
            report.passed,
            report.total,
            args.online,
            args.compression_threshold));
        let oracle_ok = if args.vanilla_oracle {
            verify_with_oracle(&report.reports, args.json).await
        } else {
            true
        };
        if !report.is_success() || !oracle_ok {
            std::process::exit(1);
        }
        return;
    }

    let addr = match resolve_addr(&args.addr) {
        Ok(addr) => addr,
        Err(err) => {
            qexed_log::stderr_line(&err);
            std::process::exit(2);
        }
    };

    let reports = if args.all_protocols {
        let mut suite = SuiteOptions::for_server(addr);
        suite.username = args.username.clone();
        suite.online = args.online;
        suite.mode = args.mode;
        suite.step_timeout = Duration::from_secs_f64(args.timeout_secs);
        suite.play_idle_window = Duration::from_millis(args.idle_ms);
        suite.strict_play_sequence = args.strict_play;
        suite.log = log;
        let report = run_suite(suite).await;
        if args.json {
            qexed_log::stdout_line(&serde_json::to_string_pretty(&report.reports).expect("serialize suite reports").to_string());
        } else if args.quiet {
            for (protocol, err) in &report.failed {
                qexed_log::stderr_line(&format!("[FAIL] {}: {err}", protocol_label(*protocol)));
            }
        }
        qexed_log::stdout_line(&format!("suite: {}/{} passed", report.passed, report.total));
        let oracle_ok = if args.vanilla_oracle {
            verify_with_oracle(&report.reports, args.json).await
        } else {
            true
        };
        if !report.is_success() || !oracle_ok {
            std::process::exit(1);
        }
        return;
    } else {
        let protocol = args.protocol.unwrap_or(779);
        let options = client_options(&args, log);
        match RealClient::probe(addr, protocol, options).await {
            Ok(report) => vec![report],
            Err(err) => {
                qexed_log::stderr_line(&format!("[FAIL] {}: {err}", protocol_label(protocol)));
                std::process::exit(1);
            }
        }
    };

    let oracle_ok = if args.vanilla_oracle {
        verify_with_oracle(&reports, args.json).await
    } else {
        true
    };
    if args.json {
        qexed_log::stdout_line(&serde_json::to_string_pretty(&reports).expect("serialize report").to_string());
    } else if args.quiet {
        for report in &reports {
            qexed_log::stderr_line(&report.summary());
        }
    }
    if !reports.iter().all(|r| r.is_success()) || !oracle_ok {
        std::process::exit(1);
    }
}
