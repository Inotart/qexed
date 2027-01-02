//! 真实客户端协议矩阵集成测试：覆盖 `qexed_packet_id_table::all_protocols()` 的全部 54 个协议。
//!
//! 与静态 ID/字节 oracle 不同，每项测试都启动本地 `qexed_hand` 并以真实 TCP 客户端身份探测：
//! - Status 探测对全部 54 个协议通过；
//! - 服务端默认仅接受协议 779：779 走完 handshake → login → 加密 → 压缩 → configuration → play，
//!   逐帧按 779 查表校验并发送真实客户端 Play 保活/移动包；
//! - 非 779 在 Login 阶段因 `Unsupported protocol version` 被拒，永不进入 Play；
//!   全版本协议工具自身的版本解析与 ID 表仍由本文件独立测试。

use std::sync::Arc;
use std::time::Duration;

use qexed_protocol_test::harness::{
    MockVerifier, SuiteOptions, mock_auth, mojang_auth, run_suite, spawn_local_server,
};
use qexed_protocol_test::{
    ClientReport, EncryptionKind, MAX_PROTOCOL, MIN_PROTOCOL, PROTOCOL_COUNT, Outcome, ProbeMode,
    all_supported_protocols,
    client::{ClientOptions, RealClient},
    protocol_label, resolve_protocol,
};
use qexed_status::ServerSettings;

/// 服务端默认唯一接受的协议版本；其余协议在 Login 阶段被拒。
const DEFAULT_PROTOCOL: i32 = 779;

fn settings(online: bool, compression_threshold: i32, kick_message: &str) -> ServerSettings {
    ServerSettings {
        compression_threshold,
        online_mode: online,
        max_players: 42,
        kick_message: kick_message.to_string(),
        ..ServerSettings::default()
    }
}

fn suite_options(addr: std::net::SocketAddr, mode: ProbeMode, online: bool) -> SuiteOptions {
    let mut options = SuiteOptions::for_server(addr);
    options.mode = mode;
    options.online = online;
    options.step_timeout = Duration::from_secs(6);
    options.play_idle_window = Duration::from_millis(60);
    options
}

#[tokio::test(flavor = "multi_thread")]
async fn status_probe_all_54_protocols() {
    let server = spawn_local_server(settings(false, 256, "kicked"), mojang_auth())
        .await
        .expect("spawn hand");
    let report = run_suite(suite_options(server.addr, ProbeMode::Status, false)).await;
    server.stop().await;
    assert_eq!(report.total, PROTOCOL_COUNT);
    assert!(
        report.is_success(),
        "status failures: {:?}",
        report.failed
    );
    for item in &report.reports {
        assert!(item.sent.iter().any(|p| p.name.as_deref() == Some("minecraft:status_request")));
        assert!(item.received.iter().any(|p| p.name.as_deref() == Some("minecraft:status_response")));
        assert!(item.received.iter().any(|p| p.name.as_deref() == Some("minecraft:pong_response")));
    }
}

/// 非默认协议：Login 被拒且永不进入 Play（不分配加密/压缩，不发送 Play 包）。
fn assert_rejected_at_login(item: &ClientReport) {
    assert!(
        !item.is_success(),
        "{} unexpectedly succeeded",
        protocol_label(item.protocol)
    );
    match &item.outcome {
        Outcome::Disconnected { stage, reason } => {
            assert_eq!(*stage, "login", "{}", protocol_label(item.protocol));
            assert!(
                reason.contains("Unsupported protocol version"),
                "{} unexpected reason: {reason}",
                protocol_label(item.protocol)
            );
        }
        other => panic!("{} expected login disconnect, got {other:?}", protocol_label(item.protocol)),
    }
    assert_eq!(item.encryption, EncryptionKind::None, "{}", protocol_label(item.protocol));
    assert_eq!(item.compression_threshold, None, "{}", protocol_label(item.protocol));
    assert!(
        item.received
            .iter()
            .all(|p| p.name.as_deref() != Some("minecraft:login")),
        "{} entered Play",
        protocol_label(item.protocol)
    );
    assert!(
        item.sent
            .iter()
            .all(|p| p.name.as_deref() != Some("minecraft:keep_alive")),
        "{} sent Play keep_alive",
        protocol_label(item.protocol)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn offline_login_779_enters_play_and_non_779_are_rejected() {
    let server = spawn_local_server(settings(false, 256, "kicked"), mojang_auth())
        .await
        .expect("spawn hand");
    let report = run_suite(suite_options(server.addr, ProbeMode::All, false)).await;
    server.stop().await;
    assert_eq!(report.total, PROTOCOL_COUNT);
    assert_eq!(report.reports.len(), PROTOCOL_COUNT);
    assert_eq!(report.failed.len(), PROTOCOL_COUNT - 1);
    assert!(
        report.failed.iter().all(|(p, reason)| *p != DEFAULT_PROTOCOL
            && reason.contains("Unsupported protocol version")),
        "unexpected failures: {:?}",
        report.failed
    );

    let mut play_count = 0;
    for item in &report.reports {
        if item.protocol != DEFAULT_PROTOCOL {
            assert_rejected_at_login(item);
            continue;
        }
        play_count += 1;
        assert!(item.is_success(), "779 offline login failed: {}", item.summary());
        assert!(
            item.sent.iter().any(|p| p.name.as_deref() == Some("minecraft:intention")),
            "779 missing handshake"
        );
        assert!(
            item.sent.iter().any(|p| p.name.as_deref() == Some("minecraft:hello")),
            "779 missing hello"
        );
        assert!(
            item.received.iter().any(|p| p.name.as_deref() == Some("minecraft:login_finished")),
            "779 missing login_finished"
        );
        assert!(
            item.received.iter().any(|p| p.name.as_deref() == Some("minecraft:login")),
            "779 missing Play login"
        );
        assert!(
            item.sent.iter().any(|p| p.name.as_deref() == Some("minecraft:keep_alive")),
            "779 missing Play keep_alive"
        );
        assert_eq!(item.compression_threshold, Some(256), "779 compression negotiation");
        assert!(!item.frames.is_empty(), "779 missing captured frames");
        assert!(item.received.iter().all(|p| p.id >= 0), "779 has negative packet id");
    }
    assert_eq!(play_count, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn online_login_779_x25519_and_non_779_are_rejected() {
    let verifier = Arc::new(MockVerifier::accept());
    let server = spawn_local_server(settings(true, 256, "kicked"), mock_auth(verifier.clone()))
        .await
        .expect("spawn hand");
    let report = run_suite(suite_options(server.addr, ProbeMode::Login, true)).await;
    server.stop().await;
    assert_eq!(report.total, PROTOCOL_COUNT);
    assert_eq!(verifier.calls(), 1, "only 779 may trigger session verification");
    assert!(
        verifier.seen().iter().all(|(user, hash, _)| user == "QexedProbe" && !hash.is_empty()),
        "session verification must carry username and positive server hash"
    );
    let mut play_count = 0;
    for item in &report.reports {
        if item.protocol != DEFAULT_PROTOCOL {
            assert_rejected_at_login(item);
            continue;
        }
        play_count += 1;
        assert!(item.is_success(), "779 online login failed: {}", item.summary());
        assert_eq!(item.compression_threshold, Some(256));
        assert!(
            matches!(item.encryption, EncryptionKind::ModernX25519),
            "779 must use 26.4 X25519"
        );
    }
    assert_eq!(play_count, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn compression_disabled_779_and_non_779_are_rejected() {
    let verifier = Arc::new(MockVerifier::accept());
    let server = spawn_local_server(settings(true, -1, "kicked"), mock_auth(verifier.clone()))
        .await
        .expect("spawn hand");
    let report = run_suite(suite_options(server.addr, ProbeMode::Login, true)).await;
    server.stop().await;
    assert_eq!(report.total, PROTOCOL_COUNT);
    assert_eq!(verifier.calls(), 1);
    let mut play_count = 0;
    for item in &report.reports {
        if item.protocol != DEFAULT_PROTOCOL {
            assert_rejected_at_login(item);
            continue;
        }
        play_count += 1;
        assert!(item.is_success(), "779 login without compression failed: {}", item.summary());
        assert_eq!(item.compression_threshold, None);
        assert!(matches!(item.encryption, EncryptionKind::ModernX25519));
    }
    assert_eq!(play_count, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn unsupported_protocol_and_auth_failure_are_reported_as_disconnect() {
    let mut restricted = settings(false, 256, "kicked");
    restricted.supported_protocols = 779..=779;
    let server = spawn_local_server(restricted, mojang_auth())
        .await
        .expect("spawn hand");
    let options = ClientOptions {
        mode: ProbeMode::Login,
        step_timeout: Duration::from_secs(6),
        play_idle_window: Duration::from_millis(60),
        ..ClientOptions::default()
    };
    let report = RealClient::probe(server.addr, 4, options)
        .await
        .expect("probe should return report on unsupported protocol");
    server.stop().await;
    assert!(!report.is_success());
    match report.outcome {
        qexed_protocol_test::Outcome::Disconnected { stage, reason } => {
            assert_eq!(stage, "login");
            assert!(reason.contains("Unsupported protocol version"), "{reason}");
        }
        other => panic!("expected login disconnect, got {other:?}"),
    }

    let verifier = Arc::new(MockVerifier::reject());
    let server = spawn_local_server(settings(true, 256, "kicked"), mock_auth(verifier.clone()))
        .await
        .expect("spawn hand");
    let options = ClientOptions {
        mode: ProbeMode::Login,
        online_mode: true,
        step_timeout: Duration::from_secs(6),
        ..ClientOptions::default()
    };
    let report = RealClient::probe(server.addr, 779, options)
        .await
        .expect("probe should return report on auth failure");
    server.stop().await;
    assert!(!report.is_success());
    assert_eq!(verifier.calls(), 1);
    assert!(matches!(
        report.outcome,
        qexed_protocol_test::Outcome::Disconnected { .. }
    ));
}

#[test]
fn version_resolution_and_protocol_coverage() {
    let protocols = all_supported_protocols();
    assert_eq!(protocols.len(), PROTOCOL_COUNT);
    assert_eq!(protocols.first(), Some(&MIN_PROTOCOL));
    assert_eq!(protocols.last(), Some(&MAX_PROTOCOL));
    assert_eq!(resolve_protocol("779"), Some(779));
    assert_eq!(resolve_protocol("26.4.1"), Some(779));
    assert_eq!(resolve_protocol("1.21.4"), Some(769));
    assert_eq!(resolve_protocol("1.7.2"), Some(4));
    assert_eq!(resolve_protocol("0"), None);
    assert_eq!(resolve_protocol("780"), None);
}
