//! 真实 Velocity 代理端到端（M30）：临时隔离目录启动真实 Velocity 3.5 与
//! `qexed_server` 后端，使用真实 `velocity:player_info` 查询/应答（modern forwarding）
//! 与本仓库真实客户端协议进入 Play 世界。
//!
//! - 代理端最高支持协议 775（26.1），故使用真实 26.1 无头客户端（原版映射），
//!   原经 Velocity → qexed（modern forwarding）→ 775→779 转译链进入原生 Play 世界；
//! - 同时通过后端 RCON `list` 观测到转发后的玩家名，证明转发档案被 Play 层采用。
//!
//! #[ignore] 原因：自维护 `qexed_translate` 已移除，服务端默认仅 779，
//! 775 客户端在握手阶段即收到 `Unsupported protocol version`，775→779 投影链不再存在；
//! 需外部裸字节协议插件/支持 779 的代理承担多协议转发后才能恢复该端到端断言。
//! Velocity modern forwarding 本身的协议握手与 RCON 观测断言保留在下方函数内，待外部插件就绪后启用。
//!
//! 依赖本机 `E:\浅屿闲游\server\proxy\velocity.jar`（或 `QEXED_VELOCITY_JAR`）与
//! Java 25；缺失时跳过（与 `QEXED_TEST_PROCESS_CHUNK_BIN` 的可选外部依赖一致）。

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use qexed_protocol_test::{
    find_java_25, run_headless_client_for_version, HeadlessClientOptions, HeadlessMode,
};

const SECRET: &str = "m30-velocity-proxy-e2e-secret-0123";
const CLIENT_VERSION: &str = "26.1";
const CLIENT_PROTOCOL: i32 = 775;
const CLIENT_NAME: &str = "ProbeViaProxy";
const RCON_PASSWORD: &str = "m30-rcon-pass";

struct ChildGuard {
    child: Child,
    _stdin: Option<ChildStdin>,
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

fn velocity_jar() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("QEXED_VELOCITY_JAR") {
        let path = PathBuf::from(path);
        return path.is_file().then_some(path);
    }
    let default = PathBuf::from(r"E:\浅屿闲游\server\proxy\velocity.jar");
    default.is_file().then_some(default)
}

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qexed_velocity_proxy_e2e_{label}_{}_{}",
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

fn wait_for_log(path: &Path, needle: &str, timeout: Duration) -> String {
    let deadline = Instant::now() + timeout;
    loop {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        if text.contains(needle) {
            return text;
        }
        if Instant::now() >= deadline {
            panic!(
                "log {} did not contain {needle:?} within {timeout:?}:\n{text}",
                path.display()
            );
        }
        thread::sleep(Duration::from_millis(100));
    }
}

fn write_velocity_config(proxy_dir: &Path, port: u16, backend_port: u16) {
    std::fs::write(proxy_dir.join("forwarding.secret"), SECRET).unwrap();
    let config = format!(
        r#"config-version = "2.8"
bind = "127.0.0.1:{port}"
motd = "qexed velocity proxy e2e"
show-max-players = 20
online-mode = false
force-key-authentication = true
prevent-client-proxy-connections = false
player-info-forwarding-mode = "modern"
forwarding-secret-file = "forwarding.secret"
announce-forge = false
kick-existing-players = false
ping-passthrough = "disabled"
sample-players-in-ping = false
enable-player-address-logging = true
forced-hosts = {{ }}

[servers]
lobby = "127.0.0.1:{backend_port}"

try = [
    "lobby"
]

[advanced]
bungee-plugin-message-channel = true
"#
    );
    std::fs::write(proxy_dir.join("velocity.toml"), config).unwrap();
}

fn write_backend_config(backend_dir: &Path, port: u16, rcon_port: u16) {
    std::fs::create_dir_all(backend_dir.join("config")).unwrap();
    let properties = format!(
        "server-ip=127.0.0.1\nserver-port={port}\nmotd=qexed velocity backend\nonline-mode=false\nnetwork-compression-threshold=256\nmax-players=20\nenable-rcon=true\nrcon.port={rcon_port}\nrcon.password={RCON_PASSWORD}\nlevel-name=world\n"
    );
    std::fs::write(backend_dir.join("server.properties"), properties).unwrap();
    let paper_global = format!(
        "proxies:\n  velocity:\n    enabled: true\n    forwarding-mode: modern\n    online-mode: false\n    secret: {SECRET}\n"
    );
    std::fs::write(backend_dir.join("config/paper-global.yml"), paper_global).unwrap();
}

fn start_backend(backend_dir: &Path, port: u16) -> ChildGuard {
    let stdout = std::fs::File::create(backend_dir.join("server.out.log")).unwrap();
    let stderr = std::fs::File::create(backend_dir.join("server.err.log")).unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_qexed_server"))
        .current_dir(backend_dir)
        .env("QEXED_ROOT", backend_dir)
        .env("QEXED_CONFIG_ROOT", backend_dir)
        .env("QEXED_PLAY_VIEW_RADIUS", "0")
        .env("QEXED_TICK_INTERVAL_MS", "20")
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr))
        .spawn()
        .expect("spawn qexed_server");
    let guard = ChildGuard {
        child,
        _stdin: None,
    };
    assert!(
        wait_for_port(port, Duration::from_secs(20)),
        "qexed_server did not bind 127.0.0.1:{port}"
    );
    wait_for_log(
        &backend_dir.join("server.out.log"),
        "Done (",
        Duration::from_secs(20),
    );
    guard
}

fn start_velocity(java: &Path, jar: &Path, proxy_dir: &Path, port: u16) -> ChildGuard {
    let stdout = std::fs::File::create(proxy_dir.join("stdout.log")).unwrap();
    let stderr = std::fs::File::create(proxy_dir.join("stderr.log")).unwrap();
    let mut child = Command::new(java)
        .arg("-Xms128M")
        .arg("-Xmx512M")
        .arg("-jar")
        .arg(jar)
        .current_dir(proxy_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr))
        .spawn()
        .expect("spawn velocity");
    let stdin = child.stdin.take();
    let guard = ChildGuard {
        child,
        _stdin: stdin,
    };
    assert!(
        wait_for_port(port, Duration::from_secs(30)),
        "velocity did not bind 127.0.0.1:{port}"
    );
    wait_for_log(
        &proxy_dir.join("stdout.log"),
        "Listening on",
        Duration::from_secs(30),
    );
    guard
}

// ── 最小 Source RCON 客户端（与 `mc_rcon.py` 相同单包认证语义） ──

fn rcon_request(stream: &mut TcpStream, id: i32, kind: i32, body: &str) -> std::io::Result<String> {
    let mut payload = Vec::new();
    payload.extend_from_slice(&id.to_le_bytes());
    payload.extend_from_slice(&kind.to_le_bytes());
    payload.extend_from_slice(body.as_bytes());
    payload.extend_from_slice(&[0, 0]);
    stream.write_all(&(payload.len() as i32).to_le_bytes())?;
    stream.write_all(&payload)?;
    stream.flush()?;
    let mut len_buf = [0_u8; 4];
    stream.read_exact(&mut len_buf)?;
    let len = i32::from_le_bytes(len_buf) as usize;
    let mut body_buf = vec![0_u8; len];
    stream.read_exact(&mut body_buf)?;
    if len < 10 {
        return Ok(String::new());
    }
    let text = &body_buf[8..len - 2];
    Ok(String::from_utf8_lossy(text).into_owned())
}

fn rcon_query(port: u16, command: &str) -> std::io::Result<String> {
    let mut stream = TcpStream::connect(("127.0.0.1", port))?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    // 认证：单包认证成功回单个 type=2 空包。
    let _ = rcon_request(&mut stream, 1, 3, RCON_PASSWORD)?;
    rcon_request(&mut stream, 2, 2, command)
}

#[test]
#[ignore = "需外部裸字节协议插件代理 775->779；自维护 qexed_translate 已移除，当前服务端默认仅 779（QEXED_MIN_PROTOCOL=779）"]
fn real_velocity_modern_forwarding_enters_qexed_play_world() {
    let Some(jar) = velocity_jar() else {
        qexed_log::stderr_line("skipping real Velocity proxy e2e: velocity.jar not found (set QEXED_VELOCITY_JAR)");
        return;
    };
    let java = find_java_25().expect("Java 25 for Velocity");

    let root = temp_dir("modern");
    let proxy_dir = root.join("proxy");
    let backend_dir = root.join("backend");
    std::fs::create_dir_all(&proxy_dir).unwrap();
    std::fs::create_dir_all(&backend_dir).unwrap();

    let proxy_port = free_port();
    let backend_port = free_port();
    let rcon_port = free_port();
    write_velocity_config(&proxy_dir, proxy_port, backend_port);
    write_backend_config(&backend_dir, backend_port, rcon_port);

    let _backend = start_backend(&backend_dir, backend_port);
    let _velocity = start_velocity(&java, &jar, &proxy_dir, proxy_port);

    // 客户端运行期间轮询后端 RCON `list`，捕获转发后的在线玩家名。
    let poll_stop = Arc::new(AtomicBool::new(false));
    let poll_port = rcon_port;
    let poll_handle = {
        let stop = Arc::clone(&poll_stop);
        thread::spawn(move || {
            let mut seen = Vec::new();
            while !stop.load(Ordering::Relaxed) {
                if let Ok(text) = rcon_query(poll_port, "list")
                    && !seen.contains(&text) {
                        seen.push(text);
                    }
                thread::sleep(Duration::from_millis(30));
            }
            seen
        })
    };

    let report = run_headless_client_for_version(
        CLIENT_VERSION,
        &HeadlessClientOptions {
            host: "127.0.0.1".to_string(),
            port: proxy_port,
            username: CLIENT_NAME.to_string(),
            mode: HeadlessMode::PlayReady,
            timeout_ms: 60_000,
        },
    )
    .expect("run real 26.1 headless client through Velocity");

    poll_stop.store(true, Ordering::Relaxed);
    let lists = poll_handle.join().unwrap_or_default();

    let backend_log = std::fs::read_to_string(backend_dir.join("server.out.log")).unwrap_or_default();
    let backend_err = std::fs::read_to_string(backend_dir.join("server.err.log")).unwrap_or_default();
    let proxy_log = std::fs::read_to_string(proxy_dir.join("stdout.log")).unwrap_or_default();
    let context = format!(
        "client: {}\nbackend stdout:\n{backend_log}\nbackend stderr:\n{backend_err}\nvelocity stdout:\n{proxy_log}\nrcon lists: {lists:?}",
        report.summary()
    );

    assert!(report.ok, "{context}");
    assert_eq!(report.vanilla_protocol, CLIENT_PROTOCOL, "{context}");
    assert_eq!(report.outcome, "Play", "{context}");
    assert!(
        report
            .play_packets
            .iter()
            .any(|name| name == "handleLevelChunkWithLight"),
        "26.1 client must receive native world chunks through Velocity + qexed: {context}"
    );
    assert!(
        backend_log.contains("qexed_server velocity forwarding: modern"),
        "{context}"
    );
    assert!(
        !backend_err.contains("requires to connect with Velocity")
            && !backend_log.contains("This server requires you to connect with Velocity."),
        "{context}"
    );
    assert!(
        lists
            .iter()
            .any(|text| text.contains("1 of a max of 20 players online") && text.contains(CLIENT_NAME)),
        "backend RCON list must observe forwarded profile `{CLIENT_NAME}`: {context}"
    );
    assert!(
        proxy_log.contains(CLIENT_NAME),
        "Velocity log should mention connecting player: {context}"
    );
}
