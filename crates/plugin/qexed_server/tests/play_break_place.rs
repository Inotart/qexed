//! 真实原版 26.4.1（协议 779）无头客户端端到端验证：方块破坏与放置。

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

#[test]
fn vanilla_26_4_1_client_breaks_and_places_blocks() {
    let port = free_port();
    let child = Command::new(env!("CARGO_BIN_EXE_qexed_server"))
        .env("QEXED_BIND", format!("127.0.0.1:{port}"))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn qexed_server");
    let _guard = ChildGuard(child);

    let mut ready = false;
    for _ in 0..100 {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            ready = true;
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    assert!(ready, "qexed_server did not bind 127.0.0.1:{port}");

    let report = run_headless_client_for_version(
        "26.4.1",
        &HeadlessClientOptions {
            host: "127.0.0.1".to_string(),
            port,
            username: "QexedProbe".to_string(),
            mode: HeadlessMode::PlayBreakPlace,
            timeout_ms: 60_000,
        },
    )
    .expect("run official-mapped vanilla 26.4.1 headless client");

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
}
