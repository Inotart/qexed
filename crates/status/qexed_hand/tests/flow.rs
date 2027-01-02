//! qexed_hand 779 权威基准端到端测试（真实 TCP 回环 + 客户端帧驱动）。
//!
//! 自维护转译层已移除，Login / Configuration / Play 仅放行 779（26.4.1）；
//! 协议数据表中其余 53 个协议在握手阶段即以 `Unsupported protocol version` 断开，
//! 多协议适配需由外部裸字节插件/代理承担。覆盖：
//! - Status：协议全集 4..=779（数据表中的 54 个协议）status_request → status_response(JSON)
//!   → ping/pong 回显 → 关闭；
//! - 779：离线/在线/认证失败完整 X25519/HKDF 登录 → 779 基准 Configuration → Play，
//!   压缩开/关/阈值 0 均覆盖；26.4 签名非法、配置失败、超时与 Hand 生命周期；
//! - 非 779：Login（next_state=2）与 transfer（next_state=3）均断言
//!   `Unsupported protocol version` 且不会进入 Configuration / Play，在线校验器不被调用。
//!
//! 所有客户端包 ID 均按协议查表，不硬编码；无内部函数直调模拟。

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{
    Client, MockVerifier, STEP_TIMEOUT, SUPPORTED_PLAY_PROTOCOL, TEST_USERNAME,
    assert_config_disconnect, client_26_4_login, decode, expect_login_disconnect,
    expect_unsupported_protocol, recv_key_request_26_4, run_auth_failure_protocol,
    run_offline_protocol, run_online_protocol, send_handshake, send_hello, start_hand, with_timeout,
};
use qexed_auth::{AuthConfig, Authenticator, SessionKeyPair, derive_client_session, offline_profile};
use qexed_network::{Direction, Stage};
use qexed_packet::net_types::ByteArray;
use qexed_protocol::packets::key::KeyLayout6;
use qexed_protocol::packets::ping_request::PingRequestLayout1;
use qexed_protocol::packets::pong_response::PongResponseLayout1;
use qexed_protocol::packets::status_request::StatusRequestLayout1;
use qexed_protocol::packets::status_response::StatusResponseLayout1;
use qexed_status::ServerSettings;

/// 协议全集：qexed_packet_id_table 中的全部 54 个协议（1.7.2 协议 4 .. 26.4.1 协议 779）。
const ALL_PROTOCOLS: &[i32] = &[
    4, 5, 47, 107, 108, 109, 110, 210, 315, 316, 335, 338, 340, 393, 401, 404, 477, 480, 485,
    490, 498, 573, 575, 578, 735, 736, 751, 753, 754, 755, 756, 757, 758, 759, 760, 761, 762,
    763, 764, 765, 766, 767, 768, 769, 770, 771, 772, 773, 774, 775, 776, 777, 778, 779,
];

/// 边界协议单列清单（最低 4/5、旧版 47/340/754/763、配置分界 764/766/767/775/776/777、
/// 26.4 分界 778/779）。
const BOUNDARY_PROTOCOLS: &[i32] = &[
    4, 5, 47, 107, 340, 393, 477, 573, 754, 763, 764, 766, 767, 775, 776, 777, 778, 779,
];

fn test_settings() -> ServerSettings {
    ServerSettings {
        motd: "A Qexed Test Server".to_string(),
        max_players: 42,
        online_mode: false,
        compression_threshold: 256,
        kick_message: "Kicked during configuration".to_string(),
        io_timeout: Duration::from_secs(4),
        session_verify_timeout: Duration::from_secs(4),
        ..ServerSettings::default()
    }
}

fn mojang_auth() -> Arc<Authenticator> {
    Arc::new(Authenticator::new_mojang(AuthConfig::default()).expect("mojang authenticator"))
}

fn mock_auth(verifier: Arc<MockVerifier>) -> Arc<Authenticator> {
    Arc::new(Authenticator::new_with_verifier(verifier).expect("mock authenticator"))
}

// ─────────────────────────── 0. 全集完整性 ───────────────────────────

#[test]
fn all_protocols_constant_covers_entire_id_table() {
    let table: Vec<i32> = qexed_packet_id_table::all_protocols()
        .iter()
        .map(|&p| p as i32)
        .collect();
    assert_eq!(ALL_PROTOCOLS, table.as_slice());
    assert_eq!(ALL_PROTOCOLS.first(), Some(&4));
    assert_eq!(ALL_PROTOCOLS.last(), Some(&779));
    assert_eq!(ALL_PROTOCOLS.len(), 54);
    assert_eq!(
        ALL_PROTOCOLS.iter().filter(|&&p| p == SUPPORTED_PLAY_PROTOCOL).count(),
        1,
        "only 779 is supported for Login/Configuration/Play"
    );
    for &p in BOUNDARY_PROTOCOLS {
        assert!(ALL_PROTOCOLS.contains(&p), "boundary protocol {p} missing");
    }
}

// ─────────────────────────── 1. Status 全协议 ───────────────────────────

#[tokio::test]
async fn status_all_protocols() {
    let settings = test_settings();
    let server = start_hand(settings.clone(), mojang_auth()).await;

    for &protocol in ALL_PROTOCOLS {
        let mut client = Client::connect(server.addr, protocol).await;
        send_handshake(&mut client, 1).await;
        client
            .send(
                "minecraft:status_request",
                Stage::Status,
                Direction::Serverbound,
                StatusRequestLayout1 {},
            )
            .await;

        let frame = client
            .recv("minecraft:status_response", Stage::Status, Direction::Clientbound)
            .await;
        let resp: StatusResponseLayout1 = decode(&frame);
        let json: serde_json::Value = serde_json::from_str(&resp.json_response)
            .unwrap_or_else(|err| panic!("protocol {protocol}: status JSON invalid: {err}"));
        assert_eq!(json["version"]["protocol"], protocol, "protocol {protocol}");
        assert_eq!(
            json["version"]["name"],
            qexed_packet_id_table::game_version_of_protocol(protocol as u32)
                .unwrap_or_else(|| panic!("protocol {protocol}: no game version")),
            "protocol {protocol}"
        );
        assert_eq!(json["description"]["text"], settings.motd, "protocol {protocol}");
        assert_eq!(json["players"]["max"], settings.max_players, "protocol {protocol}");
        assert_eq!(json["players"]["online"], 0, "protocol {protocol}");
        assert_eq!(json["players"]["sample"], serde_json::json!([]), "protocol {protocol}");

        let time: i64 = 0x0102_0304_0506_0708 ^ (protocol as i64);
        client
            .send(
                "minecraft:ping_request",
                Stage::Status,
                Direction::Serverbound,
                PingRequestLayout1 { time },
            )
            .await;
        let frame = client
            .recv("minecraft:pong_response", Stage::Status, Direction::Clientbound)
            .await;
        let pong: PongResponseLayout1 = decode(&frame);
        assert_eq!(pong.time, time, "protocol {protocol}: pong echo");
        drop(client);
    }

    // 仅 status_request 不 ping，直接关闭：服务端正常收尾。
    let mut client = Client::connect(server.addr, 779).await;
    send_handshake(&mut client, 1).await;
    client
        .send(
            "minecraft:status_request",
            Stage::Status,
            Direction::Serverbound,
            StatusRequestLayout1 {},
        )
        .await;
    let _ = client
        .recv("minecraft:status_response", Stage::Status, Direction::Clientbound)
        .await;
    drop(client);

    server.stop().await;
}

// ─────────────────────────── 2. 离线 779 与全协议拒绝 ───────────────────────────

#[tokio::test]
async fn offline_779_enters_play_and_other_protocols_rejected() {
    let settings = test_settings();
    let server = start_hand(settings.clone(), mojang_auth()).await;

    for &protocol in ALL_PROTOCOLS {
        with_timeout(
            &format!("offline protocol {protocol}"),
            run_offline_protocol(server.addr, protocol, &settings, 2),
        )
        .await;
    }
    // next_state=3（transfer）与 2 走同一登录链路（非 779 同样拒绝）。
    for &protocol in &[4, 763, 764, 777, 778, 779] {
        with_timeout(
            &format!("offline protocol {protocol} next_state=3"),
            run_offline_protocol(server.addr, protocol, &settings, 3),
        )
        .await;
    }
    server.stop().await;
}

#[tokio::test]
async fn offline_without_compression_representatives() {
    let settings = ServerSettings {
        compression_threshold: -1,
        kick_message: "no compression kick".to_string(),
        ..test_settings()
    };
    let server = start_hand(settings.clone(), mojang_auth()).await;
    for &protocol in &[4, 5, 47, 340, 754, 763, 764, 766, 767, 775, 776, 777, 778, 779] {
        with_timeout(
            &format!("offline no-compression protocol {protocol}"),
            run_offline_protocol(server.addr, protocol, &settings, 2),
        )
        .await;
    }
    server.stop().await;
}

#[tokio::test]
async fn offline_zero_threshold_representatives() {
    let settings = ServerSettings {
        compression_threshold: 0,
        kick_message: "zero threshold kick".to_string(),
        ..test_settings()
    };
    let server = start_hand(settings.clone(), mojang_auth()).await;
    for &protocol in &[4, 47, 763, 764, 766, 776, 777, 778, 779] {
        with_timeout(
            &format!("offline threshold=0 protocol {protocol}"),
            run_offline_protocol(server.addr, protocol, &settings, 2),
        )
        .await;
    }
    server.stop().await;
}

// ─────────────────────────── 3. 在线 Mock 全协议 ───────────────────────────

#[tokio::test]
async fn online_mock_verifier_all_protocols() {
    let verifier = Arc::new(MockVerifier::accept(offline_profile(TEST_USERNAME)));
    let settings = ServerSettings {
        online_mode: true,
        ..test_settings()
    };
    let server = start_hand(settings.clone(), mock_auth(verifier.clone())).await;

    for &protocol in ALL_PROTOCOLS {
        with_timeout(
            &format!("online protocol {protocol}"),
            run_online_protocol(server.addr, protocol, &settings, &verifier),
        )
        .await;
    }
    assert_eq!(
        verifier.calls(),
        1,
        "only 779 should reach session verification; others are rejected at handshake"
    );
    server.stop().await;
}

#[tokio::test]
async fn online_mock_verifier_without_compression() {
    let verifier = Arc::new(MockVerifier::accept(offline_profile(TEST_USERNAME)));
    let settings = ServerSettings {
        online_mode: true,
        compression_threshold: -1,
        kick_message: "online no compression".to_string(),
        ..test_settings()
    };
    let server = start_hand(settings.clone(), mock_auth(verifier.clone())).await;
    for &protocol in &[4, 47, 340, 763, 764, 766, 767, 775, 776, 777, 778, 779] {
        with_timeout(
            &format!("online no-compression protocol {protocol}"),
            run_online_protocol(server.addr, protocol, &settings, &verifier),
        )
        .await;
    }
    assert_eq!(verifier.calls(), 1, "only 779 reaches verification");
    server.stop().await;
}

#[tokio::test]
async fn online_auth_failure_all_protocols() {
    let verifier = Arc::new(MockVerifier::reject());
    let settings = ServerSettings {
        online_mode: true,
        ..test_settings()
    };
    let server = start_hand(settings.clone(), mock_auth(verifier.clone())).await;

    for &protocol in ALL_PROTOCOLS {
        with_timeout(
            &format!("auth failure protocol {protocol}"),
            run_auth_failure_protocol(server.addr, protocol, &settings, &verifier),
        )
        .await;
    }
    assert_eq!(verifier.calls(), 1, "only 779 reaches verification");
    server.stop().await;
}

// ─────────────────────────── 4. 779 签名非法（明文断开） ───────────────────────────

#[tokio::test]
async fn protocol_26_4_invalid_key_signature_sends_plaintext_disconnect() {
    let settings = test_settings();
    let server = start_hand(settings.clone(), mojang_auth()).await;

    for &protocol in &[779] {
        let mut client = Client::connect(server.addr, protocol).await;
        send_handshake(&mut client, 2).await;
        send_hello(&mut client, TEST_USERNAME).await;

        let (server_pub, salt) = recv_key_request_26_4(&mut client, false).await;
        let key_pair = SessionKeyPair::generate().expect("client X25519 keypair");
        let derived = derive_client_session(
            &key_pair,
            "server",
            TEST_USERNAME,
            &server_pub,
            protocol,
            salt,
            false,
        )
        .expect("derive_client_session");
        let mut bad_signature = derived.integrity_digest;
        bad_signature[0] ^= 0xFF;
        client
            .send(
                "minecraft:key",
                Stage::Login,
                Direction::Serverbound,
                KeyLayout6 {
                    client_key: ByteArray(key_pair.public_key_der().to_vec()),
                    signature: bad_signature,
                },
            )
            .await;

        // 尚未启用加密：明文读取 login_disconnect。
        expect_login_disconnect(&mut client, "Invalid key signature").await;
        client.expect_closed().await;
    }
    server.stop().await;
}

// ─────────────────────────── 5. 协议范围 / 边界协议 ───────────────────────────

#[tokio::test]
async fn unsupported_protocol_range_rejects_login_and_status() {
    // supported=779..=779，客户端 777 拒绝。
    {
        let settings = ServerSettings {
            supported_protocols: 779..=779,
            ..test_settings()
        };
        let server = start_hand(settings, mojang_auth()).await;
        let mut client = Client::connect(server.addr, 777).await;
        send_handshake(&mut client, 2).await;
        expect_login_disconnect(&mut client, "Unsupported protocol version").await;
        client.expect_closed().await;

        let mut status_client = Client::connect(server.addr, 777).await;
        send_handshake(&mut status_client, 1).await;
        status_client.expect_closed().await;
        server.stop().await;
    }
    // supported=4..=9，客户端 779 拒绝。
    {
        let settings = ServerSettings {
            supported_protocols: 4..=9,
            ..test_settings()
        };
        let server = start_hand(settings, mojang_auth()).await;
        let mut client = Client::connect(server.addr, 779).await;
        send_handshake(&mut client, 2).await;
        expect_login_disconnect(&mut client, "Unsupported protocol version").await;
        client.expect_closed().await;

        let mut status_client = Client::connect(server.addr, 779).await;
        send_handshake(&mut status_client, 1).await;
        status_client.expect_closed().await;
        server.stop().await;
    }
}

#[tokio::test]
async fn boundary_protocols_match_expected_branch() {
    let settings = test_settings();
    let server = start_hand(settings.clone(), mojang_auth()).await;

    for &protocol in BOUNDARY_PROTOCOLS {
        if protocol != SUPPORTED_PLAY_PROTOCOL {
            // 非 779：Login(next_state=2) 与 transfer(next_state=3) 均被拒，
            // 不会进入 Configuration / Play（多协议需外部裸字节插件/代理）。
            expect_unsupported_protocol(server.addr, protocol, 2).await;
            expect_unsupported_protocol(server.addr, protocol, 3).await;
            continue;
        }

        // 779 新登录：完整 X25519 + apply_options + setup_compression + login_finished。
        use qexed_protocol::packets::apply_options::ApplyOptionsLayout1;
        use qexed_protocol::packets::login_finished::LoginFinishedLayout6;
        use qexed_protocol::packets::options_applied::OptionsAppliedLayout1;
        use qexed_protocol::packets::setup_compression::SetupCompressionLayout1;

        let mut client = Client::connect(server.addr, protocol).await;
        send_handshake(&mut client, 2).await;
        send_hello(&mut client, "Boundary").await;

        let (server_pub, salt) = recv_key_request_26_4(&mut client, false).await;
        let key_pair = SessionKeyPair::generate().expect("client X25519 keypair");
        let derived = derive_client_session(
            &key_pair,
            "server",
            "Boundary",
            &server_pub,
            protocol,
            salt,
            false,
        )
        .expect("derive_client_session");
        client
            .send(
                "minecraft:key",
                Stage::Login,
                Direction::Serverbound,
                KeyLayout6 {
                    client_key: ByteArray(key_pair.public_key_der().to_vec()),
                    signature: derived.integrity_digest,
                },
            )
            .await;
        let frame = client
            .recv("minecraft:apply_options", Stage::Login, Direction::Clientbound)
            .await;
        assert_eq!(decode::<ApplyOptionsLayout1>(&frame).options, 1);
        client
            .send(
                "minecraft:options_applied",
                Stage::Login,
                Direction::Serverbound,
                OptionsAppliedLayout1 {},
            )
            .await;
        client
            .state
            .enable_encryption_directional(
                &derived.client_to_server_key,
                &derived.client_to_server_iv,
                &derived.server_to_client_key,
                &derived.server_to_client_iv,
            )
            .expect("client directional encryption");
        let frame = client
            .recv("minecraft:setup_compression", Stage::Login, Direction::Clientbound)
            .await;
        assert_eq!(decode::<SetupCompressionLayout1>(&frame).threshold.0, 256);
        let frame = client
            .recv("minecraft:login_finished", Stage::Login, Direction::Clientbound)
            .await;
        let finished: LoginFinishedLayout6 = decode(&frame);
        assert_eq!(finished.game_profile, offline_profile("Boundary"));
        assert_eq!(finished.options, 2);
        common::send_login_acknowledged(&mut client).await;
        client.state.set_compression_threshold(256);
        common::complete_configuration_and_enter_play(&mut client).await;
        drop(client);
    }
    server.stop().await;
}

// ─────────────────────────── 6. 超时 / 异常 / Hand 生命周期 ───────────────────────────

#[tokio::test]
async fn session_verify_timeout_sends_login_disconnect() {
    let verifier = Arc::new(MockVerifier::accept(offline_profile(TEST_USERNAME)).with_delay(Duration::from_secs(3)));
    let settings = ServerSettings {
        online_mode: true,
        session_verify_timeout: Duration::from_millis(150),
        io_timeout: Duration::from_secs(2),
        ..test_settings()
    };
    let server = start_hand(settings, mock_auth(verifier.clone())).await;

    for &protocol in &[775, 779] {
        if protocol != SUPPORTED_PLAY_PROTOCOL {
            expect_unsupported_protocol(server.addr, protocol, 2).await;
            continue;
        }
        let mut client = Client::connect(server.addr, protocol).await;
        send_handshake(&mut client, 2).await;
        send_hello(&mut client, TEST_USERNAME).await;

        // 779：认证在加密前完成，超时也是明文 login_disconnect。
        let (server_pub, salt) = recv_key_request_26_4(&mut client, true).await;
        let key_pair = SessionKeyPair::generate().expect("client keypair");
        let derived = derive_client_session(
            &key_pair,
            "server",
            TEST_USERNAME,
            &server_pub,
            protocol,
            salt,
            true,
        )
        .expect("derive_client_session");
        client
            .send(
                "minecraft:key",
                Stage::Login,
                Direction::Serverbound,
                KeyLayout6 {
                    client_key: ByteArray(key_pair.public_key_der().to_vec()),
                    signature: derived.integrity_digest,
                },
            )
            .await;
        let frame = client
            .recv("minecraft:login_disconnect", Stage::Login, Direction::Clientbound)
            .await;
        let text = common::decode_login_disconnect(&frame, protocol);
        assert!(
            text.contains("timed out"),
            "protocol {protocol}: expected timeout disconnect, got {text:?}"
        );
        client.expect_closed().await;
    }
    assert_eq!(verifier.calls(), 1, "only 779 reaches verification");
    server.stop().await;
}

#[tokio::test]
async fn io_timeout_and_unexpected_packets_do_not_break_server() {
    let settings = ServerSettings {
        io_timeout: Duration::from_millis(250),
        ..test_settings()
    };
    let server = start_hand(settings, mojang_auth()).await;

    // (1) 握手超时 → 服务端关闭。
    let mut idle = Client::connect(server.addr, 779).await;
    let started = std::time::Instant::now();
    idle.expect_closed().await;
    assert!(started.elapsed() >= Duration::from_millis(100));

    // (2) 登录 hello 超时 → login_disconnect 后关闭。
    let mut client = Client::connect(server.addr, 779).await;
    send_handshake(&mut client, 2).await;
    let frame = client
        .recv("minecraft:login_disconnect", Stage::Login, Direction::Clientbound)
        .await;
    let text = common::decode_login_disconnect(&frame, 779);
    assert!(text.contains("timed out waiting for login_start"), "{text}");
    client.expect_closed().await;

    // (3) status 阶段意外包 → 关闭，不影响后续连接。
    let mut client = Client::connect(server.addr, 779).await;
    send_handshake(&mut client, 1).await;
    client
        .send(
            "minecraft:ping_request",
            Stage::Status,
            Direction::Serverbound,
            PingRequestLayout1 { time: 1 },
        )
        .await;
    client.expect_closed().await;

    // (4) 非法 next_state → 关闭。
    let mut client = Client::connect(server.addr, 779).await;
    send_handshake(&mut client, 99).await;
    client.expect_closed().await;

    // 服务仍正常。
    let mut client = Client::connect(server.addr, 779).await;
    send_handshake(&mut client, 1).await;
    client
        .send(
            "minecraft:status_request",
            Stage::Status,
            Direction::Serverbound,
            StatusRequestLayout1 {},
        )
        .await;
    let frame = client
        .recv("minecraft:status_response", Stage::Status, Direction::Clientbound)
        .await;
    let resp: StatusResponseLayout1 = decode(&frame);
    let json: serde_json::Value = serde_json::from_str(&resp.json_response).unwrap();
    assert_eq!(json["version"]["protocol"], 779);
    drop(client);

    let _ = STEP_TIMEOUT;
    server.stop().await;
}

#[tokio::test]
async fn hand_shutdown_stops_accept_loop_and_aborts_connections() {
    let server = start_hand(test_settings(), mojang_auth()).await;
    let addr = server.addr;
    let mut idle = Client::connect(addr, 779).await;
    // 先完成一次正常 status 往返，再触发 shutdown。
    let mut client = Client::connect(addr, 779).await;
    send_handshake(&mut client, 1).await;
    client
        .send(
            "minecraft:status_request",
            Stage::Status,
            Direction::Serverbound,
            StatusRequestLayout1 {},
        )
        .await;
    let _ = client
        .recv("minecraft:status_response", Stage::Status, Direction::Clientbound)
        .await;
    drop(client);

    server.stop().await;
    idle.expect_closed().await;
}

// ─────────────────────────── 7. B2 加固：779 离线流程不启用旧 RSA 加密 ───────────────────────────

/// 非 779 协议全部在握手阶段被拒：不发送旧 RSA 加密请求，也不进入 Play；
/// 779 离线流程的「无旧 RSA 请求 + 方向加密时序」由下方 26.4 专测逐帧验证。
#[tokio::test]
async fn non_779_protocols_never_enter_legacy_rsa_or_play_flow() {
    let settings = test_settings();
    assert!(!settings.online_mode);
    let server = start_hand(settings.clone(), mojang_auth()).await;

    for &protocol in ALL_PROTOCOLS.iter().filter(|&&p| p != SUPPORTED_PLAY_PROTOCOL) {
        with_timeout(
            &format!("unsupported no-RSA protocol {protocol}"),
            expect_unsupported_protocol(server.addr, protocol, 2),
        )
        .await;
    }
    server.stop().await;
}

/// 离线模式 779：无旧 hello CB 加密请求；key CB 的 `should_authenticate=false`，
/// 客户端在 `options_applied` 之前不启用加密，`setup_compression` 与 `login_finished`
/// 期间压缩阈值仍为 None（ack 之后才激活）。
#[tokio::test]
async fn offline_26_4_has_no_legacy_rsa_request_and_activates_encryption_only_after_options_applied() {
    use qexed_protocol::packets::apply_options::ApplyOptionsLayout1;
    use qexed_protocol::packets::key::{KeyLayout1, KeyLayout6};
    use qexed_protocol::packets::login_finished::LoginFinishedLayout6;
    use qexed_protocol::packets::options_applied::OptionsAppliedLayout1;
    use qexed_protocol::packets::setup_compression::SetupCompressionLayout1;

    let settings = test_settings();
    assert!(!settings.online_mode);
    let server = start_hand(settings.clone(), mojang_auth()).await;

    for &protocol in &[779] {
        with_timeout(
            &format!("offline 26.4 no legacy RSA protocol {protocol}"),
            async {
                // 26.4 登录 clientbound 不存在旧 RSA 加密请求包（minecraft:hello）。
                assert!(
                    qexed_packet_id_table::protocol_id_of_packet(
                        protocol as u32,
                        Stage::Login,
                        Direction::Clientbound,
                        "minecraft:hello",
                    )
                    .is_none(),
                    "protocol {protocol}: legacy hello CB must not exist"
                );

                let mut client = Client::connect(server.addr, protocol).await;
                send_handshake(&mut client, 2).await;
                send_hello(&mut client, TEST_USERNAME).await;
                assert!(!client.state.is_encryption_enabled());

                let first = with_timeout(
                    &format!("first 26.4 offline packet at protocol {protocol}"),
                    client.packets.read_packet(),
                )
                .await
                .unwrap()
                .unwrap();
                let key_cb_id = qexed_packet_id_table::protocol_id_of_packet(
                    protocol as u32,
                    Stage::Login,
                    Direction::Clientbound,
                    "minecraft:key",
                )
                .unwrap();
                assert_eq!(common::split_id(&first).0, key_cb_id, "protocol {protocol}");
                let key_req: KeyLayout1 = common::decode(&first);
                assert_eq!(key_req.server_name, "server", "protocol {protocol}");
                assert!(!key_req.should_authenticate, "protocol {protocol}: offline");
                assert!(!client.state.is_encryption_enabled(), "protocol {protocol}");

                let key_pair = SessionKeyPair::generate().expect("client X25519 keypair");
                let derived = derive_client_session(
                    &key_pair,
                    &key_req.server_name,
                    TEST_USERNAME,
                    &key_req.public_key.0,
                    protocol,
                    key_req.salt,
                    key_req.should_authenticate,
                )
                .expect("derive_client_session");
                client
                    .send(
                        "minecraft:key",
                        Stage::Login,
                        Direction::Serverbound,
                        KeyLayout6 {
                            client_key: ByteArray(key_pair.public_key_der().to_vec()),
                            signature: derived.integrity_digest,
                        },
                    )
                    .await;

                let frame = client
                    .recv("minecraft:apply_options", Stage::Login, Direction::Clientbound)
                    .await;
                assert_eq!(common::decode::<ApplyOptionsLayout1>(&frame).options, 1);
                assert!(
                    !client.state.is_encryption_enabled(),
                    "protocol {protocol}: encryption must wait for options_applied"
                );

                client
                    .send(
                        "minecraft:options_applied",
                        Stage::Login,
                        Direction::Serverbound,
                        OptionsAppliedLayout1 {},
                    )
                    .await;
                client
                    .state
                    .enable_encryption_directional(
                        &derived.client_to_server_key,
                        &derived.client_to_server_iv,
                        &derived.server_to_client_key,
                        &derived.server_to_client_iv,
                    )
                    .expect("client directional encryption");
                assert!(client.state.is_encryption_enabled());

                let frame = client
                    .recv("minecraft:setup_compression", Stage::Login, Direction::Clientbound)
                    .await;
                assert_eq!(
                    common::decode::<SetupCompressionLayout1>(&frame).threshold.0,
                    settings.compression_threshold
                );
                assert_eq!(
                    client.state.compression_threshold(),
                    None,
                    "protocol {protocol}: setup_compression must not activate compression yet"
                );

                let frame = client
                    .recv("minecraft:login_finished", Stage::Login, Direction::Clientbound)
                    .await;
                let finished: LoginFinishedLayout6 = common::decode(&frame);
                assert_eq!(finished.game_profile, offline_profile(TEST_USERNAME));
                assert_eq!(finished.options, 2);
                assert_eq!(client.state.compression_threshold(), None);

                common::send_login_acknowledged(&mut client).await;
                client
                    .state
                    .set_compression_threshold(settings.compression_threshold);
                common::complete_configuration_and_enter_play(&mut client).await;
                drop(client);
            },
        )
        .await;
    }
    server.stop().await;
}

// ─────────────────────────── 9. 779 配置失败路径 ───────────────────────────

/// 注入非法的客户端 select_known_packs（count=99 > 64）触发配置阶段失败；
/// 断言 779 收到按 779 表正确 ID 的 `minecraft:disconnect`，文案为 "configuration failed"。
#[tokio::test]
async fn configuration_failure_sends_correct_disconnect_for_779() {
    use qexed_protocol::net_extra::KnownPack;
    use qexed_protocol::packets::select_known_packs::SelectKnownPacksConfigurationServerboundLayout1;

    let settings = test_settings();
    let server = start_hand(settings.clone(), mojang_auth()).await;

    for protocol in [779] {
        let mut client = Client::connect(server.addr, protocol).await;
        send_handshake(&mut client, 2).await;
        send_hello(&mut client, TEST_USERNAME).await;
        let expected_profile = offline_profile(TEST_USERNAME);
        client_26_4_login(
            &mut client,
            TEST_USERNAME,
            false,
            settings.compression_threshold,
            &expected_profile,
        )
        .await;

        // 消费配置阶段前 3 帧：brand / update_enabled_features / select_known_packs。
        for name in [
            "minecraft:custom_payload",
            "minecraft:update_enabled_features",
            "minecraft:select_known_packs",
        ] {
            let _ = client
                .recv(name, Stage::Configuration, Direction::Clientbound)
                .await;
        }

        // 注入非法 known_packs 数量（>64），立即触发 ConfigurationError::InvalidData。
        client
            .send(
                "minecraft:select_known_packs",
                Stage::Configuration,
                Direction::Serverbound,
                SelectKnownPacksConfigurationServerboundLayout1 {
                    packs: vec![KnownPack::default(); 99],
                },
            )
            .await;

        let frame = client
            .recv("minecraft:disconnect", Stage::Configuration, Direction::Clientbound)
            .await;
        assert_config_disconnect(&frame, protocol, "configuration failed");
        client.expect_closed().await;
    }
    server.stop().await;
}

// ─────────────────────────── 10. 无内建转译链：非 779 全量拒绝 ───────────────────────────

/// 原 764..=777 转译链端到端用例依赖已删除的 `qexed_translate` 快照资产与投影步骤；
/// 现改为断言这些协议（以及 778）在 Login / transfer 握手阶段均收到
/// `Unsupported protocol version`，不进入 Configuration / Play。
#[tokio::test]
async fn legacy_protocols_are_rejected_without_translator() {
    let settings = test_settings();
    let server = start_hand(settings.clone(), mojang_auth()).await;

    for &protocol in &[764, 765, 766, 767, 770, 773, 776, 777, 778] {
        expect_unsupported_protocol(server.addr, protocol, 2).await;
        expect_unsupported_protocol(server.addr, protocol, 3).await;
    }
    server.stop().await;
}

/// 原 340 专属投影（`ProtocolStep340`）与 37 个旧协议 `ProtocolStepLegacyPlay`
/// golden 用例随转译层删除而移除；这里断言这些协议在 Login / transfer 均被拒，
/// 并保留一条 779 全链路对照（离线 → Configuration → Play）。
#[tokio::test]
async fn all_non_779_protocols_rejected_and_779_enters_play() {
    let settings = test_settings();
    let server = start_hand(settings.clone(), mojang_auth()).await;

    for &protocol in ALL_PROTOCOLS.iter().filter(|&&p| p != SUPPORTED_PLAY_PROTOCOL) {
        expect_unsupported_protocol(server.addr, protocol, 3).await;
    }
    run_offline_protocol(server.addr, SUPPORTED_PLAY_PROTOCOL, &settings, 2).await;
    server.stop().await;
}
