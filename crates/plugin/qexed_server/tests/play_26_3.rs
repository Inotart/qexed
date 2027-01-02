//! 真实原版 26.3（协议 777）无头客户端端到端验证：原经 `qexed_translate` 投影链
//! 进入原生 779 Play 世界并收到 `level_chunk_with_light`（M29 / Paper 26.3 兼容）。
//!
//! #[ignore] 原因：自维护转译层已移除，服务端默认仅支持 779（QEXED_MIN_PROTOCOL=779），
//! 协议 777 在握手阶段即收到 `Unsupported protocol version`；
//! 低版本客户端进服需外部裸字节协议插件/代理承担 777→779 适配。

use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;

use qexed_protocol_test::{run_headless_client_for_version, HeadlessClientOptions, HeadlessMode};

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("free port");
    listener.local_addr().unwrap().port()
}

fn start_server(port: u16) -> ChildGuard {
    let child = Command::new(env!("CARGO_BIN_EXE_qexed_server"))
        .current_dir(std::env::temp_dir())
        .env("QEXED_BIND", format!("127.0.0.1:{port}"))
        .env("QEXED_CONFIG_ROOT", std::env::temp_dir())
        .env("QEXED_PLAY_VIEW_RADIUS", "0")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn qexed_server");
    let guard = ChildGuard(child);
    let mut ready = false;
    for _ in 0..100 {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            ready = true;
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    assert!(ready, "qexed_server did not bind 127.0.0.1:{port}");
    guard
}

#[test]
#[ignore = "需外部裸字节协议插件代理 777->779；自维护 qexed_translate 已移除，当前服务端默认仅 779（QEXED_MIN_PROTOCOL=779）"]
fn vanilla_26_3_client_enters_native_play_world() {
    let port = free_port();
    let _guard = start_server(port);

    let report = run_headless_client_for_version(
        "26.3",
        &HeadlessClientOptions {
            host: "127.0.0.1".to_string(),
            port,
            username: "Probe263".to_string(),
            mode: HeadlessMode::PlayReady,
            timeout_ms: 60_000,
        },
    )
    .expect("run official-mapped vanilla 26.3 headless client");

    assert!(report.ok, "{}", report.summary());
    assert_eq!(report.vanilla_protocol, 777, "{}", report.summary());
    assert_eq!(report.outcome, "Play", "{}", report.summary());
    assert!(
        report
            .play_packets
            .iter()
            .any(|name| name == "handleLevelChunkWithLight"),
        "26.3 client must decode native world chunk through 779->777 projection: {:?}",
        report.play_packets
    );
    assert!(
        report
            .play_packets
            .iter()
            .any(|name| name == "handleSetChunkCacheCenter" || name == "handleMovePlayer"),
        "26.3 client must receive spawn/streaming frames: {:?}",
        report.play_packets
    );
}
