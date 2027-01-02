//! 旧版本客户端 `add_entity` 转译真实 E2E 抽测（当前 `#[ignore]`）。
//!
//! 服务端默认仅放行 779（26.4.1）：下列旧协议客户端（764..=772 short 速度布局、
//! 773+ LP movement 布局、767 旧基线）在握手阶段即收到
//! `Unsupported protocol version`，不再进入 Play；同时 26.4.1 无头客户端探针
//! 尚不支持 `play-entities` 模式（`IllegalArgumentException: unsupported mode:
//! play-entities`），因此无法在不改动外部探针/协议开放策略的前提下恢复本 E2E。
//! 保留原用例与 `QEXED_E2E_VERSIONS` 覆盖能力，待外部裸字节转译插件与探针就绪后启用。
//! 1. 启动真实 `qexed_server`（779 原生 Play 世界）；
//! 2. 后台经 RCON 反复 `/summon zombie ~ ~1 ~` 触发 `add_entity` 下发；
//! 3. 用官方映射无头原版客户端以 `play-entities` 模式登录进服，
//!    要求其原版 codec 完整解码首个 `add_entity`（解码失败会以
//!    `DecoderException: Failed to decode packet 'clientbound/minecraft:add_entity'`
//!    断线，即 1.21.7 用户实测故障形态）。
//!
//! 版本选择：
//! - 默认 `1.21.7,1.21.8,1.21.9,1.20.6`（772/773 布局边界 + 767 旧基线）；
//! - `QEXED_E2E_VERSIONS=1.21.7,26.3,...` 逗号分隔指定任意版本；
//! - 单命令本地反复运行：`cargo test -p qexed_server --test versioned_add_entity_e2e -- --nocapture`。

use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use qexed_protocol_test::{run_headless_client_for_version, HeadlessClientOptions, HeadlessMode};

const RCON_PASSWORD: &str = "qexed-add-entity-e2e";

/// 默认抽测版本：同时覆盖 764..=772（尾部 3×i16 速度）与 773+（LP movement）两种布局。
const DEFAULT_VERSIONS: &[&str] = &["1.21.7", "1.21.8", "1.21.9", "1.20.6"];

struct ChildGuard {
    child: Child,
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("free port");
    listener.local_addr().unwrap().port()
}

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qexed_add_entity_e2e_{label}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn wait_for_port(port: u16, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return true;
        }
        thread::sleep(Duration::from_millis(100));
    }
    false
}

fn wait_for_log(path: &PathBuf, needle: &str, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    loop {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        if text.contains(needle) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "log {} did not contain {needle:?} within {timeout:?}:\n{text}",
            path.display()
        );
        thread::sleep(Duration::from_millis(100));
    }
}

fn start_server(dir: &PathBuf, port: u16, rcon_port: u16) -> ChildGuard {
    let properties = format!(
        "server-ip=127.0.0.1\nserver-port={port}\nmotd=qexed add entity e2e\nonline-mode=false\nnetwork-compression-threshold=256\nmax-players=20\nenable-rcon=true\nrcon.port={rcon_port}\nrcon.password={RCON_PASSWORD}\nlevel-name=world\n"
    );
    std::fs::write(dir.join("server.properties"), properties).unwrap();
    let stdout = std::fs::File::create(dir.join("server.out.log")).unwrap();
    let stderr = std::fs::File::create(dir.join("server.err.log")).unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_qexed_server"))
        .current_dir(dir)
        .env("QEXED_ROOT", dir)
        .env("QEXED_CONFIG_ROOT", dir)
        .env("QEXED_PLAY_VIEW_RADIUS", "0")
        .env("QEXED_TICK_INTERVAL_MS", "20")
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr))
        .spawn()
        .expect("spawn qexed_server");
    let guard = ChildGuard { child };
    assert!(
        wait_for_port(port, Duration::from_secs(20)),
        "qexed_server did not bind 127.0.0.1:{port}"
    );
    wait_for_log(&dir.join("server.out.log"), "Done (", Duration::from_secs(20));
    guard
}

/// 最小 RCON 单命令调用（与 velocity_proxy.rs 相同单包语义）。
fn rcon_command(port: u16, command: &str) -> Option<String> {
    use std::io::{Read, Write};
    let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let request = |kind: i32, payload: &str, id: i32| {
        let mut request = Vec::new();
        request.extend_from_slice(&((10 + payload.len()) as i32).to_le_bytes());
        request.extend_from_slice(&id.to_le_bytes());
        request.extend_from_slice(&kind.to_le_bytes());
        request.extend_from_slice(payload.as_bytes());
        request.extend_from_slice(&[0, 0]);
        request
    };
    stream.write_all(&request(3, RCON_PASSWORD, 1)).ok()?;
    let mut len_buf = [0_u8; 4];
    stream.read_exact(&mut len_buf).ok()?;
    let mut buf = vec![0_u8; i32::from_le_bytes(len_buf) as usize];
    stream.read_exact(&mut buf).ok()?;
    stream.write_all(&request(2, command, 2)).ok()?;
    stream.read_exact(&mut len_buf).ok()?;
    let mut buf = vec![0_u8; i32::from_le_bytes(len_buf) as usize];
    stream.read_exact(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf[8..buf.len().saturating_sub(2)]).into_owned())
}

/// 周期性 `/summon` 保证 `add_entity` 下发；测试结束后停止。
fn spawn_summoner(
    rcon_port: u16,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    summoned: std::sync::Arc<std::sync::atomic::AtomicUsize>,
) {
    thread::spawn(move || {
        while !stop.load(std::sync::atomic::Ordering::Relaxed) {
            let reply = rcon_command(rcon_port, "/summon zombie ~ ~1 ~");
            if let Some(text) = reply {
                if text.contains("已生成 zombie") {
                    summoned.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                } else {
                    qexed_log::stderr_line(&format!("[add-entity-e2e] summon reply: {text}"));
                }
            } else {
                qexed_log::stderr_line("[add-entity-e2e] summon rcon failed");
            }
            thread::sleep(Duration::from_millis(500));
        }
    });
}

fn e2e_for_version(version: &str) -> Result<(), String> {
    let dir = temp_dir(&version.replace('.', "_"));
    let game_port = free_port();
    let rcon_port = free_port();
    let _server = start_server(&dir, game_port, rcon_port);
    let log = dir.join("server.out.log");
    let err_log = dir.join("server.err.log");

    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let summoned = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    spawn_summoner(rcon_port, std::sync::Arc::clone(&stop), std::sync::Arc::clone(&summoned));

    let report = run_headless_client_for_version(
        version,
        &HeadlessClientOptions {
            host: "127.0.0.1".to_string(),
            port: game_port,
            username: format!("Headless{version}").replace('.', ""),
            mode: HeadlessMode::PlayEntities,
            timeout_ms: 60_000,
        },
    )
    .map_err(|e| format!("headless client {version} failed to run: {e}"));

    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let summons = summoned.load(std::sync::atomic::Ordering::Relaxed);
    let report = report?;
    let backend_log = std::fs::read_to_string(&log).unwrap_or_default();
    let context = format!(
        "version={version} summons={summons}\nclient: {}\nbackend stdout:\n{backend_log}\nbackend stderr:\n{}",
        report.summary(),
        std::fs::read_to_string(&err_log).unwrap_or_default()
    );
    assert!(
        summons > 0,
        "RCON summon must succeed at least once: {context}"
    );

    if !report.ok {
        return Err(format!(
            "client {version} not ok: {context}\nsteps: {:?}\nplay: {:?}",
            report.steps, report.play_packets
        ));
    }
    assert_eq!(
        report.outcome, "Play-Entities",
        "{version} client must decode an add_entity frame: {context}"
    );
    assert!(
        report
            .steps
            .iter()
            .any(|step| step.starts_with("play.add_entity id=")),
        "{version} client must report decoded add_entity: steps={:?}",
        report.steps
    );
    Ok(())
}

#[test]
#[ignore = "服务端默认仅放行 779，旧协议(767/772/773)握手即被拒；26.4.1 无头客户端探针尚不支持 play-entities 模式，需外部转译插件与探针扩展后恢复"]
fn old_version_clients_decode_add_entity_from_qexed_server() {
    let versions: Vec<String> = std::env::var("QEXED_E2E_VERSIONS")
        .ok()
        .map(|raw| {
            raw.split(',')
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
                .collect()
        })
        .unwrap_or_else(|| DEFAULT_VERSIONS.iter().map(|v| v.to_string()).collect());
    assert!(!versions.is_empty(), "no versions selected for e2e");

    let mut failures = Vec::new();
    for version in &versions {
        if let Err(err) = e2e_for_version(version) {
            failures.push(err);
        }
    }
    assert!(
        failures.is_empty(),
        "add_entity e2e failures:\n{}",
        failures.join("\n---\n")
    );
}
