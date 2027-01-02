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
    let root = std::env::temp_dir().join(format!("qexed-break-place-{port}"));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("create temp root");
    std::fs::write(
        root.join("ops.json"),
        r#"[{"uuid":"","name":"QexedProbe","level":4,"bypassesPlayerLimit":true}]"#,
    )
    .expect("write ops.json");
    let child = Command::new(env!("CARGO_BIN_EXE_qexed_server"))
        .current_dir(&root)
        .env("QEXED_BIND", format!("127.0.0.1:{port}"))
        .env("QEXED_ROOT", &root)
        .env("QEXED_CONFIG_ROOT", &root)
        // 离线测试语义：headless 26.4.1 客户端无 Mojang 会话，显式关闭正版校验；
        // server.properties 缺省 / 生产默认仍为 online-mode=true。
        .env("QEXED_ONLINE_MODE", "false")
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

/// 真实原版 `net.minecraft.client.main.Main` + Java Agent 注入端到端复验。
///
/// 需要本机 `.minecraft` 资源目录（设置 `QEXED_REAL_CLIENT_MC_DIR`），未设置时跳过。
/// 该测试直接运行真实客户端进程与原版 `ClientPacketListener.handleLevelChunkWithLight`，
/// 是 26.4.1 区块调色板崩溃（`No value with id 135`）的最终回归验证。
#[test]
fn vanilla_26_4_1_real_main_with_agent_enters_play() {
    let Ok(mc_dir) = std::env::var("QEXED_REAL_CLIENT_MC_DIR") else {
        qexed_log::stderr_line("skip real Main + agent test: set QEXED_REAL_CLIENT_MC_DIR to a .minecraft directory");
        return;
    };
    let mc_dir = std::path::PathBuf::from(mc_dir);
    let version_json = mc_dir.join("versions").join("26.4.1").join("26.4.1.json");
    let version: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&version_json)
            .unwrap_or_else(|e| panic!("read {}: {e}", version_json.display())),
    )
    .expect("parse 26.4.1.json");
    let asset_index = version["assetIndex"]["id"].as_str().unwrap_or("36").to_string();

    let port = free_port();
    let _guard = start_server(port);
    let report = qexed_protocol_test::run_real_client_agent(&qexed_protocol_test::RealClientAgentOptions {
        host: "127.0.0.1".to_string(),
        port,
        mc_dir,
        asset_index,
        gui_mode: "none".to_string(), // 保留真实 SDL 窗口与渲染管线，仅跳过新手引导屏
        timeout_ms: 90_000,
        stop_after_chunks: 2,
        ..Default::default()
    })
    .expect("run real 26.4.1 Main with -javaagent");

    qexed_log::stderr_line(&format!("real client agent: {}", report.summary()));
    // 优先输出自动诊断：失败时直接指出窗口不存在、卡在哪个状态机阶段、缺哪个协议事件。
    if let Some(diagnosis) = report.diagnose() {
        panic!("real client failed to enter world: {diagnosis}\n{}", report.summary());
    }
    assert!(report.transform_errors.is_empty(), "agent transform failed: {:?}", report.transform_errors);
    assert!(report.gui_blocks > 0, "agent must intercept initial screens: {}", report.summary());
    assert_eq!(
        report.window_suppressed, 0,
        "real SDL window must not be suppressed: {}",
        report.summary()
    );
    assert!(
        report.window_shown > 0 && report.ok,
        "real SDL window must exist (handle != 0, size > 0): {}",
        report.summary()
    );
    assert!(
        report.level_chunk_handlers > 0,
        "real client must handle level chunk: {}",
        report.summary()
    );
    assert!(
        report.game_event_types.iter().any(|t| t == "LEVEL_CHUNKS_LOAD_START"),
        "server must send LEVEL_CHUNKS_LOAD_START(13): {}",
        report.summary()
    );
    assert!(report.level_load_started > 0, "LevelLoadTracker must advance: {}", report.summary());
    assert!(report.client_loaded, "client must set clientLoaded=true: {}", report.summary());
    // 26.4.1 客户端收到 LEVEL_CHUNKS_LOAD_START(13) 后才会通过 LevelLoadTracker
    // 发出 ServerboundPlayerLoadedPacket，解除「加载地形中」画面；
    // 缺少该事件会一直卡住直到 30s 超时断开。
    assert!(
        report.player_loaded > 0,
        "real client must leave Loading terrain screen: {}",
        report.summary()
    );
    assert!(report.crashes.is_empty(), "client crash captured: {:?}", report.crashes);
    assert!(report.uncaught.is_empty(), "uncaught exception captured: {:?}", report.uncaught);
    let real_errors = report.real_packet_errors();
    assert!(
        real_errors.is_empty(),
        "real packet handler errors: {real_errors:?}\n{}",
        report.summary()
    );
    assert!(
        !report.stdout_tail.contains("No value with id")
            && !report.stderr_tail.contains("No value with id"),
        "palette regression detected in client log"
    );
}

/// 真实原版 26.4.1 客户端进服后自动移动：验证跨区块加载/卸载与 Play 阶段 keepalive/ping。
///
/// Agent 在 `ServerboundPlayerLoadedPacket` 后通过 `Minecraft.execute` 把 `LocalPlayer.setPos`
/// 排到主线程，逐块沿 +X 移动；客户端发出真实 `ServerboundMovePlayerPacket`，服务端据此
/// 下发 `SetChunkCacheCenter` / `ForgetLevelChunk` / `LevelChunkWithLight`，并以 keepalive
/// 往返延迟回写 `ClientboundPlayerInfoUpdatePacket`。
#[test]
fn vanilla_26_4_1_real_main_auto_walk_streams_chunks_and_keepalive() {
    let Ok(mc_dir) = std::env::var("QEXED_REAL_CLIENT_MC_DIR") else {
        qexed_log::stderr_line("skip real Main + agent walk test: set QEXED_REAL_CLIENT_MC_DIR to a .minecraft directory");
        return;
    };
    let mc_dir = std::path::PathBuf::from(mc_dir);
    let version_json = mc_dir.join("versions").join("26.4.1").join("26.4.1.json");
    let version: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&version_json)
            .unwrap_or_else(|e| panic!("read {}: {e}", version_json.display())),
    )
    .expect("parse 26.4.1.json");
    let asset_index = version["assetIndex"]["id"].as_str().unwrap_or("36").to_string();

    let port = free_port();
    let _guard = start_server(port);
    let report = qexed_protocol_test::run_real_client_agent(&qexed_protocol_test::RealClientAgentOptions {
        host: "127.0.0.1".to_string(),
        port,
        mc_dir,
        asset_index,
        gui_mode: "none".to_string(),
        auto_walk_steps: 2,
        stop_after_auto_walk: true,
        timeout_ms: 180_000,
        ..Default::default()
    })
    .expect("run real 26.4.1 Main with -javaagent autoWalk");

    qexed_log::stderr_line(&format!("real client walk agent: {}", report.summary()));
    if let Some(diagnosis) = report.diagnose() {
        panic!("real client failed to enter world: {diagnosis}\n{}", report.summary());
    }
    assert!(report.ok, "{}", report.summary());
    assert_eq!(report.window_suppressed, 0, "{}", report.summary());
    assert!(report.window_shown > 0, "{}", report.summary());
    assert!(report.transform_errors.is_empty(), "agent transform failed: {:?}", report.transform_errors);
    assert!(report.crashes.is_empty(), "client crash captured: {:?}", report.crashes);
    assert!(report.uncaught.is_empty(), "uncaught exception captured: {:?}", report.uncaught);
    assert!(
        report.real_packet_errors().is_empty(),
        "real packet handler errors: {:?}\n{}",
        report.real_packet_errors(),
        report.summary()
    );

    // 自动移动确实走真实 LocalPlayer.tick -> ServerboundMovePlayerPacket 路径。
    assert!(report.auto_walk_done, "auto walk did not finish: {}", report.summary());
    assert_eq!(report.auto_walk_steps, 2, "{}", report.summary());
    assert!(
        report.move_player_outs >= 2,
        "client must send move packets while walking: {}",
        report.summary()
    );
    // 移动触发服务端流式加载/卸载：中心变化 >=3 次、新区块进入、旧区块卸载。
    let entered = report
        .key_events
        .iter()
        .filter(|e| {
            e.event_type == "packet_enter"
                && e.detail.contains("handleLevelChunkWithLight")
        })
        .count();
    let center_updates = report
        .key_events
        .iter()
        .filter(|e| {
            e.event_type == "packet_enter"
                && e.detail.contains("handleSetChunkCacheCenter")
        })
        .count();
    let unloads = report
        .key_events
        .iter()
        .filter(|e| {
            e.event_type == "packet_enter"
                && e.detail.contains("handleForgetLevelChunk")
        })
        .count();
    assert!(
        entered > 2 && center_updates >= 2 && unloads > 0,
        "chunk streaming must load new chunks and unload old ones: entered={entered} center_updates={center_updates} unloads={unloads}\n{}",
        report.summary()
    );

    // Play 阶段 keepalive/ping：服务端发 ClientboundKeepAlivePacket，客户端回
    // ServerboundKeepAlivePacket，服务端回写带真实 RTT 的 ClientboundPlayerInfoUpdatePacket。
    assert!(
        report.keep_alives_sent > 0 && report.keep_alive_acks > 0 && report.player_info_updates > 0,
        "keepalive/ping roundtrip missing: {}",
        report.summary()
    );
}
