//! 防御性加固测试：登录状态提交点（单一 commit）与离线流程不启用旧 RSA 加密。
//!
//! 本文件**只新增**测试，不改动既有流程时序与断言：
//! - `LoginStateCommit` 合法跃迁通过、非法跃迁被拒绝且不污染共享 `ConnectionState`；
//! - 服务端 `ConnectionState::is_encryption_enabled()` 在离线旧流程（4..=777 代表协议）
//!   全程为 `false`，客户端不启用任何加密也能完整解码登录/配置断开包。

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use qexed_auth::{AuthConfig, Authenticator, offline_profile};
use qexed_login::{
    DIRECT_PLAY_PROTOCOLS, LoginError, LoginOutcome, LoginPhase, LoginStateCommit, LoginStateError,
    handle_login,
};
use qexed_network::{ConnectionState, Direction, PacketSink, PacketStream, Stage};
use qexed_packet::PacketReader;
use qexed_packet::net_types::VarInt;
use qexed_packet_id_table::protocol_id_of_packet;
use qexed_status::ServerSettings;
use uuid::Uuid;

const KEY: [u8; 16] = [0x5A; 16];
const IV: [u8; 16] = [0x3C; 16];

fn offline_settings() -> ServerSettings {
    ServerSettings {
        online_mode: false,
        compression_threshold: 256,
        kick_message: "hardening offline kick".to_string(),
        io_timeout: Duration::from_secs(3),
        session_verify_timeout: Duration::from_secs(3),
        ..ServerSettings::default()
    }
}

fn assert_invalid(err: LoginStateError, from: LoginPhase, to: LoginPhase) {
    match err {
        LoginStateError::InvalidTransition {
            from: actual_from,
            to: actual_to,
        } => assert_eq!((actual_from, actual_to), (from, to)),
        other => panic!("expected InvalidTransition({from:?} -> {to:?}), got {other:?}"),
    }
}

// ─────────────────────────── A：状态机合法/非法跃迁 ───────────────────────────

#[test]
fn state_machine_legacy_offline_only_activates_compression_after_send() {
    let state = ConnectionState::new(775);
    let mut commit = LoginStateCommit::new(state.clone());
    assert_eq!(commit.phase(), LoginPhase::Plain);
    assert_eq!(state.compression_threshold(), None);
    assert!(!state.is_encryption_enabled());

    // 离线 764..=777：不发 hello CB / key CB，不发 RSA 加密。
    commit.activate_legacy_compression(256).unwrap();
    assert_eq!(commit.phase(), LoginPhase::LegacyCompressionActive);
    assert_eq!(state.compression_threshold(), Some(256));
    assert!(!state.is_encryption_enabled());
}

#[test]
fn state_machine_legacy_online_encrypts_then_activates_compression() {
    let state = ConnectionState::new(775);
    let mut commit = LoginStateCommit::new(state.clone());

    commit.enable_legacy_encryption(&KEY).unwrap();
    assert_eq!(commit.phase(), LoginPhase::LegacyEncrypted);
    assert!(state.is_encryption_enabled());
    assert_eq!(state.compression_threshold(), None);

    commit.activate_legacy_compression(256).unwrap();
    assert_eq!(commit.phase(), LoginPhase::LegacyCompressionActive);
    assert_eq!(state.compression_threshold(), Some(256));
    assert!(state.is_encryption_enabled());
}

#[test]
fn state_machine_26_4_keeps_compression_none_until_login_acknowledged() {
    let state = ConnectionState::new(779);
    let mut commit = LoginStateCommit::new(state.clone());

    // options_applied 之前不启用加密。
    assert!(!state.is_encryption_enabled());
    assert_invalid(
        commit
            .enable_directional_encryption(&KEY, &IV, &KEY, &IV)
            .unwrap_err(),
        LoginPhase::Plain,
        LoginPhase::DirectionalEncrypted,
    );

    commit.on_options_applied().unwrap();
    assert_eq!(commit.phase(), LoginPhase::OptionsApplied);
    assert!(!state.is_encryption_enabled());

    commit
        .enable_directional_encryption(&KEY, &IV, &KEY, &IV)
        .unwrap();
    assert_eq!(commit.phase(), LoginPhase::DirectionalEncrypted);
    assert!(state.is_encryption_enabled());

    // setup_compression 只宣告：阶段前进但阈值仍为 None。
    commit.declare_26_4_compression().unwrap();
    assert_eq!(commit.phase(), LoginPhase::CompressionDeclared);
    assert_eq!(state.compression_threshold(), None);

    // login_acknowledged 之后才真正激活压缩。
    commit.activate_26_4_compression(256).unwrap();
    assert_eq!(commit.phase(), LoginPhase::CompressionActive);
    assert_eq!(state.compression_threshold(), Some(256));
    assert!(state.is_encryption_enabled());
}

#[test]
fn state_machine_rejects_illegal_transitions_without_mutating_state() {
    let state = ConnectionState::new(779);
    let mut commit = LoginStateCommit::new(state.clone());

    // 未宣告压缩就激活 26.4 压缩阈值。
    assert_invalid(
        commit.activate_26_4_compression(256).unwrap_err(),
        LoginPhase::Plain,
        LoginPhase::CompressionActive,
    );
    // 未 options_applied 就启用分方向加密。
    assert_invalid(
        commit
            .enable_directional_encryption(&KEY, &IV, &KEY, &IV)
            .unwrap_err(),
        LoginPhase::Plain,
        LoginPhase::DirectionalEncrypted,
    );
    // 未启用分方向加密就宣告 setup_compression。
    assert_invalid(
        commit.declare_26_4_compression().unwrap_err(),
        LoginPhase::Plain,
        LoginPhase::CompressionDeclared,
    );

    commit.on_options_applied().unwrap();
    assert_invalid(
        commit.declare_26_4_compression().unwrap_err(),
        LoginPhase::OptionsApplied,
        LoginPhase::CompressionDeclared,
    );
    assert_invalid(
        commit.activate_26_4_compression(256).unwrap_err(),
        LoginPhase::OptionsApplied,
        LoginPhase::CompressionActive,
    );
    assert_invalid(
        commit.enable_legacy_encryption(&KEY).unwrap_err(),
        LoginPhase::OptionsApplied,
        LoginPhase::LegacyEncrypted,
    );

    commit
        .enable_directional_encryption(&KEY, &IV, &KEY, &IV)
        .unwrap();
    assert_invalid(
        commit.activate_26_4_compression(256).unwrap_err(),
        LoginPhase::DirectionalEncrypted,
        LoginPhase::CompressionActive,
    );
    assert_invalid(
        commit.on_options_applied().unwrap_err(),
        LoginPhase::DirectionalEncrypted,
        LoginPhase::OptionsApplied,
    );
    assert_invalid(
        commit.activate_legacy_compression(256).unwrap_err(),
        LoginPhase::DirectionalEncrypted,
        LoginPhase::LegacyCompressionActive,
    );

    commit.declare_26_4_compression().unwrap();
    assert_invalid(
        commit.enable_legacy_encryption(&KEY).unwrap_err(),
        LoginPhase::CompressionDeclared,
        LoginPhase::LegacyEncrypted,
    );
    assert!(matches!(
        commit.activate_26_4_compression(-1),
        Err(LoginStateError::NegativeCompressionThreshold(-1))
    ));
    assert_eq!(state.compression_threshold(), None);

    commit.activate_26_4_compression(0).unwrap();
    assert_eq!(commit.phase(), LoginPhase::CompressionActive);
    assert_eq!(state.compression_threshold(), Some(0));
    assert_invalid(
        commit.declare_26_4_compression().unwrap_err(),
        LoginPhase::CompressionActive,
        LoginPhase::CompressionDeclared,
    );
}

// ─────────────────────── B2：服务端共享状态断言（离线旧流程） ───────────────────────

/// 对离线模式的代表协议直接运行 `handle_login`，在服务端共享 `ConnectionState` 上
/// 持续采样 `is_encryption_enabled()`，验证全程为 `false`；客户端不启用任何加密，
/// 仍能正确解码所有登录/断开包（若服务端误启用 RSA，客户端帧将变为乱码）。
#[tokio::test]
async fn offline_legacy_server_connection_state_never_enables_encryption() {
    let settings = offline_settings();
    let auth = Arc::new(Authenticator::new_mojang(AuthConfig::default()).unwrap());

    for protocol in DIRECT_PLAY_PROTOCOLS
        .iter()
        .copied()
        .chain([764, 777])
    {
        let (client_io, server_io) = tokio::io::duplex(8192);
        let (server_read, server_write) = tokio::io::split(server_io);
        let (client_read, client_write) = tokio::io::split(client_io);

        let server_state = ConnectionState::new(protocol);
        let mut server_packets =
            PacketStream::with_connection_state(server_read, server_state.clone());
        let mut server_sink = PacketSink::with_connection_state(server_write, server_state.clone());
        let probe_state = server_state.clone();
        let settings_clone = settings.clone();
        let auth_clone = auth.clone();
        let server = tokio::spawn(async move {
            handle_login(
                &mut server_packets,
                &mut server_sink,
                &settings_clone,
                &auth_clone,
                None,
            )
            .await
        });

        let done = Arc::new(AtomicBool::new(false));
        let done_probe = done.clone();
        let monitor = tokio::spawn(async move {
            let mut encrypted_samples = 0_usize;
            while !done_probe.load(Ordering::SeqCst) {
                if probe_state.is_encryption_enabled() {
                    encrypted_samples += 1;
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            if probe_state.is_encryption_enabled() {
                encrypted_samples += 1;
            }
            (encrypted_samples, probe_state.compression_threshold())
        });

        // 客户端全程保持明文（不调用 enable_encryption / enable_encryption_directional）。
        let client_state = ConnectionState::new(protocol);
        let mut client_packets = PacketStream::with_connection_state(client_read, client_state.clone());
        let mut client_sink = PacketSink::with_connection_state(client_write, client_state.clone());

        match protocol {
            4..=758 => {
                client_sink
                    .send_by_name(
                        "minecraft:hello",
                        Stage::Login,
                        Direction::Serverbound,
                        qexed_protocol::packets::hello::HelloLayout4 {
                            username: "Alice".to_string(),
                        },
                    )
                    .await
                    .unwrap();
            }
            759 => {
                client_sink
                    .send_by_name(
                        "minecraft:hello",
                        Stage::Login,
                        Direction::Serverbound,
                        qexed_protocol::packets::hello::HelloLayout5 {
                            username: "Alice".to_string(),
                            signature: None,
                        },
                    )
                    .await
                    .unwrap();
            }
            760 => {
                client_sink
                    .send_by_name(
                        "minecraft:hello",
                        Stage::Login,
                        Direction::Serverbound,
                        qexed_protocol::packets::hello::HelloLayout6 {
                            username: "Alice".to_string(),
                            signature: None,
                            player_uuid_opt: None,
                        },
                    )
                    .await
                    .unwrap();
            }
            761..=763 => {
                client_sink
                    .send_by_name(
                        "minecraft:hello",
                        Stage::Login,
                        Direction::Serverbound,
                        qexed_protocol::packets::hello::HelloLayout7 {
                            username: "Alice".to_string(),
                            player_uuid_opt: None,
                        },
                    )
                    .await
                    .unwrap();
            }
            764..=777 => {
                client_sink
                    .send_by_name(
                        "minecraft:hello",
                        Stage::Login,
                        Direction::Serverbound,
                        qexed_protocol::packets::hello::HelloLayout8 {
                            username: "Alice".to_string(),
                            player_uuid: Uuid::new_v4(),
                        },
                    )
                    .await
                    .unwrap();
            }
            other => panic!("unexpected protocol {other}"),
        }
        client_sink.flush().await.unwrap();

        let first = tokio::time::timeout(Duration::from_secs(3), client_packets.read_packet())
            .await
            .expect("timeout waiting for first login packet")
            .expect("read error")
            .expect("eof before first login packet");
        let rsa_hello_cb_id = protocol_id_of_packet(
            protocol as u32,
            Stage::Login,
            Direction::Clientbound,
            "minecraft:hello",
        )
        .expect("RSA encryption request id exists for legacy protocols");
        let mut slice: &[u8] = &first;
        let first_id: VarInt = PacketReader::new(&mut slice).deserialize().unwrap();
        assert_ne!(
            first_id.0, rsa_hello_cb_id,
            "protocol {protocol}: offline mode must not send RSA hello CB"
        );
        assert!(!client_state.is_encryption_enabled());

        if DIRECT_PLAY_PROTOCOLS.contains(&protocol) {
            use qexed_protocol::packets::login_compression::LoginCompressionLayout1;
            use qexed_protocol::packets::login_finished::{
                LoginFinishedLayout1, LoginFinishedLayout2, LoginFinishedLayout3,
            };

            let finished_id = protocol_id_of_packet(
                protocol as u32,
                Stage::Login,
                Direction::Clientbound,
                "minecraft:login_finished",
            )
            .unwrap();
            assert_eq!(finished_id, 2, "protocol {protocol} login_finished CB ID");
            // 协议 4/5 的 login.clientbound 无 login_compression：首帧即 login_finished，压缩未激活。
            let frame = if protocol >= 47 {
                let compression_id = protocol_id_of_packet(
                    protocol as u32,
                    Stage::Login,
                    Direction::Clientbound,
                    "minecraft:login_compression",
                )
                .unwrap();
                assert_eq!(first_id.0, compression_id, "protocol {protocol}");
                let pkt: LoginCompressionLayout1 =
                    PacketReader::new(&mut slice).deserialize().unwrap();
                assert_eq!(pkt.threshold.0, 256, "protocol {protocol}");
                client_state.set_compression_threshold(256);
                client_packets.read_packet().await.unwrap().unwrap()
            } else {
                assert_eq!(first_id.0, finished_id, "protocol {protocol}");
                assert_eq!(client_state.compression_threshold(), None, "protocol {protocol}");
                first.clone()
            };
            let mut slice: &[u8] = &frame;
            let id: VarInt = PacketReader::new(&mut slice).deserialize().unwrap();
            assert_eq!(id.0, finished_id, "protocol {protocol}");
            let expected = offline_profile("Alice");
            match protocol {
                4..=578 => {
                    let finished: LoginFinishedLayout1 =
                        PacketReader::new(&mut slice).deserialize().unwrap();
                    assert_eq!(
                        finished.uuid_str,
                        expected.uuid.hyphenated().to_string()
                    );
                    assert_eq!(finished.uuid_str.len(), 36, "protocol {protocol} LoginSuccess uuid_str must be 36 chars");
                    assert_eq!(finished.uuid_str.matches('-').count(), 4, "protocol {protocol} LoginSuccess uuid_str must be 8-4-4-4-12");
                    assert_eq!(finished.username, "Alice");
                }
                735..=758 => {
                    let finished: LoginFinishedLayout2 =
                        PacketReader::new(&mut slice).deserialize().unwrap();
                    assert_eq!(finished.uuid, expected.uuid, "protocol {protocol} Layout2 UUID");
                    assert_eq!(finished.username, "Alice");
                }
                759..=763 => {
                    let finished: LoginFinishedLayout3 =
                        PacketReader::new(&mut slice).deserialize().unwrap();
                    assert_eq!(finished.game_profile, expected, "protocol {protocol} Layout3 profile");
                    assert!(finished.game_profile.properties.is_empty());
                }
                other => panic!("unexpected DIRECT_PLAY_PROTOCOLS entry {other}"),
            }
            assert!(!client_state.is_encryption_enabled());
        } else {
            use qexed_protocol::packets::login_compression::LoginCompressionLayout1;
            use qexed_protocol::packets::login_finished::{LoginFinishedLayout3, LoginFinishedLayout5};
            use qexed_protocol::packets::login_acknowledged::LoginAcknowledgedLayout1;

            let compression_id = protocol_id_of_packet(
                protocol as u32,
                Stage::Login,
                Direction::Clientbound,
                "minecraft:login_compression",
            )
            .unwrap();
            assert_eq!(first_id.0, compression_id, "protocol {protocol}");
            let pkt: LoginCompressionLayout1 =
                PacketReader::new(&mut slice).deserialize().unwrap();
            assert_eq!(pkt.threshold.0, 256, "protocol {protocol}");
            client_state.set_compression_threshold(256);

            let frame = client_packets.read_packet().await.unwrap().unwrap();
            let finished_id = protocol_id_of_packet(
                protocol as u32,
                Stage::Login,
                Direction::Clientbound,
                "minecraft:login_finished",
            )
            .unwrap();
            let mut slice: &[u8] = &frame;
            let id: VarInt = PacketReader::new(&mut slice).deserialize().unwrap();
            assert_eq!(id.0, finished_id, "protocol {protocol}");
            match protocol {
                764 => {
                    let pkt: LoginFinishedLayout3 =
                        PacketReader::new(&mut slice).deserialize().unwrap();
                    assert_eq!(pkt.game_profile, offline_profile("Alice"));
                }
                777 => {
                    let pkt: LoginFinishedLayout5 =
                        PacketReader::new(&mut slice).deserialize().unwrap();
                    assert_eq!(pkt.game_profile, offline_profile("Alice"));
                }
                other => panic!("unexpected protocol {other}"),
            }
            assert!(!client_state.is_encryption_enabled());

            if protocol >= 764 {
                client_sink
                    .send_by_name(
                        "minecraft:login_acknowledged",
                        Stage::Login,
                        Direction::Serverbound,
                        LoginAcknowledgedLayout1 {},
                    )
                    .await
                    .unwrap();
                client_sink.flush().await.unwrap();
            }
        }

        let outcome = tokio::time::timeout(Duration::from_secs(3), server)
            .await
            .expect("server task timeout")
            .expect("server task join error");
        match outcome {
            Ok(LoginOutcome::EnteredPlay(profile)) if DIRECT_PLAY_PROTOCOLS.contains(&protocol) => {
                assert_eq!(profile, offline_profile("Alice"));
            }
            Ok(LoginOutcome::EnteredConfiguration(profile)) if protocol >= 764 => {
                assert_eq!(profile, offline_profile("Alice"));
            }
            Ok(other) => panic!("protocol {protocol}: unexpected outcome {other:?}"),
            Err(LoginError::UnsupportedProtocol(p)) => panic!("unexpected unsupported {p}"),
            Err(err) => panic!("protocol {protocol}: handle_login failed: {err}"),
        }

        done.store(true, Ordering::SeqCst);
        let (encrypted_samples, final_compression) = monitor.await.unwrap();
        assert_eq!(
            encrypted_samples, 0,
            "protocol {protocol}: server encryption enabled in offline mode"
        );
        assert!(
            !server_state.is_encryption_enabled(),
            "protocol {protocol}: server encryption must stay disabled"
        );
        assert!(!client_state.is_encryption_enabled());
        assert_eq!(
            final_compression,
            if protocol >= 764 || (protocol >= 47 && DIRECT_PLAY_PROTOCOLS.contains(&protocol)) {
                Some(256)
            } else {
                None
            },
            "protocol {protocol}: legacy compression timing"
        );
        drop(client_sink);
    }
}

/// 回归断言：1.12.2（340）官方 `SPacketLoginSuccess` 调用
/// `UUID.fromString(buf.readString(36))`，只接受 36 位 `8-4-4-4-12` 带横杠 UUID。
#[tokio::test]
async fn login_success_340_uuid_str_is_hyphenated_36() {
    let settings = offline_settings();
    let auth = Arc::new(Authenticator::new_mojang(AuthConfig::default()).unwrap());
    let (client_io, server_io) = tokio::io::duplex(8192);
    let (server_read, server_write) = tokio::io::split(server_io);
    let (client_read, client_write) = tokio::io::split(client_io);

    let server_state = ConnectionState::new(340);
    let mut server_packets =
        PacketStream::with_connection_state(server_read, server_state.clone());
    let mut server_sink = PacketSink::with_connection_state(server_write, server_state.clone());
    let settings_clone = settings.clone();
    let auth_clone = auth.clone();
    let server = tokio::spawn(async move {
        handle_login(
            &mut server_packets,
            &mut server_sink,
            &settings_clone,
            &auth_clone,
            None,
        )
        .await
    });

    let client_state = ConnectionState::new(340);
    let mut client_packets = PacketStream::with_connection_state(client_read, client_state.clone());
    let mut client_sink = PacketSink::with_connection_state(client_write, client_state.clone());
    client_sink
        .send_by_name(
            "minecraft:hello",
            Stage::Login,
            Direction::Serverbound,
            qexed_protocol::packets::hello::HelloLayout4 {
                username: "Alice".to_string(),
            },
        )
        .await
        .unwrap();
    client_sink.flush().await.unwrap();

    let first = client_packets.read_packet().await.unwrap().unwrap();
    let compression_id = protocol_id_of_packet(
        340,
        Stage::Login,
        Direction::Clientbound,
        "minecraft:login_compression",
    )
    .unwrap();
    let mut slice: &[u8] = &first;
    let first_id: VarInt = PacketReader::new(&mut slice).deserialize().unwrap();
    assert_eq!(first_id.0, compression_id);
    client_state.set_compression_threshold(256);

    let frame = client_packets.read_packet().await.unwrap().unwrap();
    let finished_id = protocol_id_of_packet(
        340,
        Stage::Login,
        Direction::Clientbound,
        "minecraft:login_finished",
    )
    .unwrap();
    let mut slice: &[u8] = &frame;
    let finished_id_actual: VarInt = PacketReader::new(&mut slice).deserialize().unwrap();
    assert_eq!(finished_id_actual.0, finished_id);
    let finished: qexed_protocol::packets::login_finished::LoginFinishedLayout1 =
        PacketReader::new(&mut slice).deserialize().unwrap();
    assert_eq!(finished.uuid_str.len(), 36, "LoginSuccess uuid_str must be 36 chars");
    assert_eq!(finished.uuid_str.matches('-').count(), 4, "LoginSuccess uuid_str must contain 4 hyphens");
    let groups: Vec<&str> = finished.uuid_str.split('-').collect();
    assert_eq!(
        groups.iter().map(|g| g.len()).collect::<Vec<_>>(),
        vec![8, 4, 4, 4, 12],
        "LoginSuccess uuid_str must be 8-4-4-4-12"
    );
    assert!(groups.iter().all(|g| g.bytes().all(|b| b.is_ascii_hexdigit())));
    assert_eq!(Uuid::parse_str(&finished.uuid_str).unwrap(), offline_profile("Alice").uuid);
    assert_eq!(finished.uuid_str, offline_profile("Alice").uuid.hyphenated().to_string());
    assert_eq!(finished.username, "Alice");
    assert!(matches!(server.await.unwrap(), Ok(LoginOutcome::EnteredPlay(_))));
}
