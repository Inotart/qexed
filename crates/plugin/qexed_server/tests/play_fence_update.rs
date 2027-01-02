//! 无头 26.4.1 官方客户端 E2E：栅栏/门/方块更新不死锁不断连。
//!
//! 在 `play-break-place` 之外新增 `play-fence-update` 模式，用原版 Netty 管线与 codec
//! 复现「放置栅栏 → 邻域连接属性刷新 → 拆除栅栏 → 门开关」的完整服务端方块更新链路，
//! 验证不出现锁重入自死锁（旧 bug 会使客户端 keepalive 超时断连）。

use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use qexed_protocol_test::{run_headless_client_for_version, HeadlessClientOptions, HeadlessMode};

struct ChildGuard(Child, Option<ChildStdin>);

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

/// 26.4.1 流体改动后出生点附近 (10,63,9) 等点击支撑格为水；26.4.1
/// `BlockPlaceContext.replaceClicked` 对水等可替换方块会改为原位替换，
/// 使客户端按 UP 面对 (10,64,9)/(8,64,9)/(9,64,9) 的放置落到 y=63，
/// 永远等不到期望的 `block_update` 而超时。
/// 通过服务端控制台显式铺实三个点击支撑格并清空目标作业格，保证本 E2E
/// 只验证栅栏连接属性刷新、门开关与形状更新链路，不依赖出生点地形。
fn prepare_fence_terrain(guard: &mut ChildGuard, stdout_path: &Path) {
    let commands = [
        "/setblock 8 63 9 stone",
        "/setblock 9 63 9 stone",
        "/setblock 10 63 9 stone",
        "/setblock 8 64 9 air",
        "/setblock 9 64 9 air",
        "/setblock 10 64 9 air",
        "/setblock 10 65 9 air",
        "/setblock 10 66 9 air",
    ];
    let expected = [
        "已将 (8, 63, 9) 设置为 minecraft:stone",
        "已将 (9, 63, 9) 设置为 minecraft:stone",
        "已将 (10, 63, 9) 设置为 minecraft:stone",
        "已将 (8, 64, 9) 设置为 minecraft:air",
        "已将 (9, 64, 9) 设置为 minecraft:air",
        "已将 (10, 64, 9) 设置为 minecraft:air",
        "已将 (10, 65, 9) 设置为 minecraft:air",
        "已将 (10, 66, 9) 设置为 minecraft:air",
    ];
    let mut stdin = guard.0.stdin.take().expect("server stdin");
    for command in commands {
        writeln!(stdin, "{command}").expect("write fence terrain setup command");
    }
    stdin.flush().expect("flush fence terrain setup commands");
    guard.1 = Some(stdin);
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let log = std::fs::read_to_string(stdout_path).unwrap_or_default();
        if expected.iter().all(|line| log.contains(line)) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "fence terrain setup did not finish; server log:\n{log}"
        );
        thread::sleep(Duration::from_millis(50));
    }
}

fn start_server(port: u16) -> ChildGuard {
    let root = std::env::temp_dir().join(format!("qexed-fence-{port}"));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("create temp root");
    std::fs::write(
        root.join("ops.json"),
        r#"[{"uuid":"","name":"QexedFenceProbe","level":4,"bypassesPlayerLimit":true}]"#,
    )
    .expect("write ops.json");
    let stdout_path = root.join("server.out.log");
    let stdout = std::fs::File::create(&stdout_path).expect("create server stdout log");
    let child = Command::new(env!("CARGO_BIN_EXE_qexed_server"))
        .current_dir(&root)
        .env("QEXED_BIND", format!("127.0.0.1:{port}"))
        .env("QEXED_ROOT", &root)
        .env("QEXED_CONFIG_ROOT", &root)
        // 离线测试语义：headless 26.4.1 客户端无 Mojang 会话，显式关闭正版校验；
        // server.properties 缺省 / 生产默认仍为 online-mode=true。
        .env("QEXED_ONLINE_MODE", "false")
        .env("QEXED_PLAY_VIEW_RADIUS", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::from(stdout))
        .stderr(if std::env::var("QEXED_PROBE_INBOUND").is_ok() {
            Stdio::from(std::fs::File::create(std::env::temp_dir().join("qexed_fence_probe.err")).unwrap())
        } else {
            Stdio::null()
        })
        .spawn()
        .expect("spawn qexed_server");
    let mut guard = ChildGuard(child, None);
    let mut ready = false;
    for _ in 0..100 {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            ready = true;
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    assert!(ready, "qexed_server did not bind 127.0.0.1:{port}");
    prepare_fence_terrain(&mut guard, &stdout_path);
    guard
}

#[test]
fn vanilla_26_4_1_fence_door_and_shape_updates_do_not_deadlock() {
    let port = free_port();
    let _guard = start_server(port);
    let report = run_headless_client_for_version(
        "26.4.1",
        &HeadlessClientOptions {
            host: "127.0.0.1".to_string(),
            port,
            username: "QexedFenceProbe".to_string(),
            mode: HeadlessMode::PlayFenceUpdate,
            timeout_ms: 90_000,
        },
    )
    .expect("run official-mapped vanilla 26.4.1 headless client");
    assert!(report.ok, "{}", report.summary());
    assert_eq!(report.outcome, "Play");
    assert!(report.fence_place_verified, "{}", report.summary());
    assert!(report.fence_neighbor_updated, "{}", report.summary());
    assert!(report.fence_break_verified, "{}", report.summary());
    assert!(report.door_toggle_verified, "{}", report.summary());
}
