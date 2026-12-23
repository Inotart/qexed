//! 真实客户端全版本集成测试：覆盖 `qexed_packet_id_table::all_protocols()` 的全部 54 个协议。
//!
//! 与静态 ID/字节 oracle 不同，每项测试都启动本地 `qexed_door`，并以真实 TCP 客户端
//! 身份走完 handshake → status / login → 加密 → 压缩 → configuration → play，
//! 逐帧按目标协议查表校验，并发送真实客户端 Play 保活/移动包。

use std::sync::Arc;
use std::time::Duration;

use qexed_protocol_test::harness::{
    MockVerifier, SuiteOptions, mock_auth, mojang_auth, run_suite, spawn_local_server,
};
use qexed_protocol_test::{
    MAX_PROTOCOL, MIN_PROTOCOL, PROTOCOL_COUNT, ProbeMode, all_supported_protocols,
    client::{ClientOptions, RealClient},
    protocol_label, resolve_protocol,
};
use qexed_status::ServerSettings;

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
        .expect("spawn door");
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

#[tokio::test(flavor = "multi_thread")]
async fn offline_login_enters_play_for_all_54_protocols() {
    let server = spawn_local_server(settings(false, 256, "kicked"), mojang_auth())
        .await
        .expect("spawn door");
    let report = run_suite(suite_options(server.addr, ProbeMode::All, false)).await;
    server.stop().await;
    assert_eq!(report.total, PROTOCOL_COUNT);
    assert!(
        report.is_success(),
        "offline login failures: {:?}",
        report.failed
    );
    for item in &report.reports {
        assert!(
            item.sent.iter().any(|p| p.name.as_deref() == Some("minecraft:intention")),
            "{} missing handshake",
            protocol_label(item.protocol)
        );
        assert!(
            item.sent.iter().any(|p| p.name.as_deref() == Some("minecraft:hello")),
            "{} missing hello",
            protocol_label(item.protocol)
        );
        assert!(
            item.received.iter().any(|p| p.name.as_deref() == Some("minecraft:login_finished")),
            "{} missing login_finished",
            protocol_label(item.protocol)
        );
        assert!(
            item.received.iter().any(|p| p.name.as_deref() == Some("minecraft:login")),
            "{} missing Play login",
            protocol_label(item.protocol)
        );
        assert!(
            item.sent.iter().any(|p| p.name.as_deref() == Some("minecraft:keep_alive")),
            "{} missing Play keep_alive",
            protocol_label(item.protocol)
        );
        assert_eq!(
            item.compression_threshold,
            if item.protocol >= 47 { Some(256) } else { None },
            "{} compression negotiation",
            protocol_label(item.protocol)
        );
        assert!(
            item.received.iter().all(|p| p.id >= 0),
            "{} has negative packet id",
            protocol_label(item.protocol)
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn online_login_rsa_and_x25519_for_all_54_protocols() {
    let verifier = Arc::new(MockVerifier::accept());
    let server = spawn_local_server(settings(true, 256, "kicked"), mock_auth(verifier.clone()))
        .await
        .expect("spawn door");
    let report = run_suite(suite_options(server.addr, ProbeMode::Login, true)).await;
    server.stop().await;
    assert_eq!(report.total, PROTOCOL_COUNT);
    assert!(
        report.is_success(),
        "online login failures: {:?}",
        report.failed
    );
    assert_eq!(
        verifier.calls(),
        PROTOCOL_COUNT,
        "every online protocol must trigger session verification"
    );
    assert!(
        verifier.seen().iter().all(|(user, hash, _)| user == "QexedProbe" && !hash.is_empty()),
        "session verification must carry username and positive server hash"
    );
    for item in &report.reports {
        if item.protocol >= 778 {
            assert!(
                matches!(
                    item.encryption,
                    qexed_protocol_test::EncryptionKind::ModernX25519
                ),
                "{} must use 26.4 X25519",
                protocol_label(item.protocol)
            );
        } else {
            assert!(
                matches!(
                    item.encryption,
                    qexed_protocol_test::EncryptionKind::LegacyAes128
                ),
                "{} must use legacy RSA + AES",
                protocol_label(item.protocol)
            );
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn compression_disabled_all_54_protocols() {
    let verifier = Arc::new(MockVerifier::accept());
    let server = spawn_local_server(settings(true, -1, "kicked"), mock_auth(verifier))
        .await
        .expect("spawn door");
    let report = run_suite(suite_options(server.addr, ProbeMode::Login, true)).await;
    server.stop().await;
    assert!(
        report.is_success(),
        "no-compression failures: {:?}",
        report.failed
    );
    assert!(report.reports.iter().all(|item| item.compression_threshold.is_none()));
}

#[tokio::test(flavor = "multi_thread")]
async fn unsupported_protocol_and_auth_failure_are_reported_as_disconnect() {
    let mut restricted = settings(false, 256, "kicked");
    restricted.supported_protocols = 779..=779;
    let server = spawn_local_server(restricted, mojang_auth())
        .await
        .expect("spawn door");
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
        .expect("spawn door");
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
