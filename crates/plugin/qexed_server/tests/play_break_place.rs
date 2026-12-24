//! 真实原版 26.4.1（协议 779）无头客户端端到端验证：方块破坏/放置与跨区块流式加载/卸载。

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
        .env("QEXED_BIND", format!("127.0.0.1:{port}"))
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

fn run_client(port: u16, mode: HeadlessMode, timeout_ms: u64) -> qexed_protocol_test::HeadlessClientReport {
    run_headless_client_for_version(
        "26.4.1",
        &HeadlessClientOptions {
            host: "127.0.0.1".to_string(),
            port,
            username: "QexedProbe".to_string(),
            mode,
            timeout_ms,
        },
    )
    .expect("run official-mapped vanilla 26.4.1 headless client")
}

#[test]
fn vanilla_26_4_1_client_play_break_place_and_chunk_streaming() {
    let port = free_port();
    let _guard = start_server(port);

    // 1) 破坏与放置：官方 codec 校验 block_update / block_changed_ack。
    let report = run_client(port, HeadlessMode::PlayBreakPlace, 60_000);
    assert!(report.ok, "{}", report.summary());
    assert_eq!(report.outcome, "Play");
    assert!(report.break_verified, "vanilla codec must verify break");
    assert!(report.place_verified, "vanilla codec must verify place");
    assert_eq!(report.break_state.as_deref(), Some("minecraft:air"));
    assert!(
        report
            .place_state
            .as_deref()
            .is_some_and(|s| s.contains("minecraft:stone")),
        "placed block must be minecraft:stone, got {:?}",
        report.place_state
    );

    // 2) 跨区块行走：官方 codec 校验 level_chunk_with_light / forget_level_chunk 与流式加载。
    let report = run_client(port, HeadlessMode::PlayWalkLoad, 120_000);
    assert!(report.ok, "{}", report.summary());
    assert_eq!(report.outcome, "Play");
    assert!(
        report.walk_verified,
        "vanilla codecs must verify chunk streaming"
    );
    for key in ["0,0", "1,0", "2,0"] {
        assert!(
            report.loaded_chunks.iter().any(|s| s == key),
            "missing loaded chunk {key}: {:?}",
            report.loaded_chunks
        );
    }
    for key in ["0,0", "2,0"] {
        assert!(
            report.unloaded_chunks.iter().any(|s| s == key),
            "missing unloaded chunk {key}: {:?}",
            report.unloaded_chunks
        );
    }
}
