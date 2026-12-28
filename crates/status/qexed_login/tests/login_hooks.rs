//! `LoginHooks` 行为测试：拒绝登录、改写用户名/档案、成功/失败回调。

use std::sync::{Arc, Mutex};
use std::time::Duration;

use qexed_auth::{AuthConfig, Authenticator};
use qexed_login::{
    LoginError, LoginHooks, LoginOutcome, NoopLoginHooks, handle_login_with_hooks,
};
use qexed_network::{ConnectionState, Direction, PacketSink, PacketStream, Stage};
use qexed_packet::net_types::{GameProfile, VarInt};
use qexed_packet::PacketReader;
use qexed_protocol::packets::login_disconnect::LoginDisconnect1_20_2LoginClientbound;
use qexed_protocol::packets::login_finished::LoginFinishedLayout1;
use qexed_status::ServerSettings;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

fn encode_varint(value: i32, out: &mut Vec<u8>) {
    let mut value = value as u32;
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if value == 0 {
            break;
        }
    }
}

fn frame(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    encode_varint(payload.len() as i32, &mut out);
    out.extend_from_slice(payload);
    out
}

fn hello_frame(protocol: i32, username: &str) -> Vec<u8> {
    let id = qexed_packet_id_table::protocol_id_of_packet(
        protocol as u32,
        Stage::Login,
        Direction::Serverbound,
        "minecraft:hello",
    )
    .expect("hello id");
    let mut payload = Vec::new();
    encode_varint(id, &mut payload);
    encode_varint(username.len() as i32, &mut payload);
    payload.extend_from_slice(username.as_bytes());
    frame(&payload)
}

fn settings() -> ServerSettings {
    ServerSettings {
        online_mode: false,
        compression_threshold: -1,
        io_timeout: Duration::from_secs(2),
        ..Default::default()
    }
}

fn authenticator() -> Arc<Authenticator> {
    Arc::new(Authenticator::new_mojang(AuthConfig::default()).unwrap())
}

struct RejectHooks {
    seen_error: Arc<Mutex<Option<LoginError>>>,
}

impl LoginHooks for RejectHooks {
    fn on_login_begin(&self, protocol: i32) -> Result<(), String> {
        assert_eq!(protocol, 763);
        Err("blocked by plugin".to_string())
    }

    fn on_login_error(&self, _protocol: i32, error: &LoginError) {
        *self.seen_error.lock().unwrap() = Some(LoginError::Rejected(error.to_string()));
    }
}

#[tokio::test]
async fn login_begin_hook_can_reject_and_error_hook_observes_it() {
    let (client_io, server_io) = tokio::io::duplex(4096);
    let (server_read, server_write) = tokio::io::split(server_io);
    let (client_read, _client_write) = tokio::io::split(client_io);

    let server_state = ConnectionState::new(763);
    let mut packets = PacketStream::with_connection_state(server_read, server_state.clone());
    let mut sink = PacketSink::with_connection_state(server_write, server_state);

    let seen_error = Arc::new(Mutex::new(None));
    let hooks = RejectHooks {
        seen_error: seen_error.clone(),
    };
    let result = handle_login_with_hooks(
        &mut packets,
        &mut sink,
        &settings(),
        &authenticator(),
        None,
        &hooks,
    )
    .await;
    assert!(matches!(result, Err(LoginError::Rejected(ref msg)) if msg == "blocked by plugin"));
    assert!(seen_error.lock().unwrap().is_some());

    let mut client_packets = PacketStream::with_connection_state(
        client_read,
        ConnectionState::new(763),
    );
    let frame = tokio::time::timeout(Duration::from_secs(2), client_packets.read_packet())
        .await
        .expect("timeout")
        .expect("read error")
        .expect("eof");
    let mut slice: &[u8] = &frame;
    let mut reader = PacketReader::new(&mut slice);
    let id: VarInt = reader.deserialize().unwrap();
    let expected = qexed_packet_id_table::protocol_id_of_packet(
        763,
        Stage::Login,
        Direction::Clientbound,
        "minecraft:login_disconnect",
    )
    .unwrap();
    assert_eq!(id.0, expected);
    let pkt: LoginDisconnect1_20_2LoginClientbound = reader.deserialize().unwrap();
    let json: serde_json::Value = serde_json::from_str(&pkt.reason).unwrap();
    assert_eq!(json["text"], "login rejected: blocked by plugin");
}

struct ProfileRejectHooks;

impl LoginHooks for ProfileRejectHooks {
    fn on_profile_ready(&self, protocol: i32, profile: &GameProfile) -> Result<(), String> {
        assert_eq!(protocol, 340);
        assert_eq!(profile.username, "Alice");
        Err("You are not white-listed on this server!".to_string())
    }
}

#[tokio::test]
async fn profile_ready_hook_rejects_after_profile_resolution() {
    let (client_io, server_io) = tokio::io::duplex(4096);
    let (server_read, server_write) = tokio::io::split(server_io);
    let (client_read, mut client_write) = tokio::io::split(client_io);

    let hello = hello_frame(340, "Alice");
    client_write.write_all(&hello).await.unwrap();
    client_write.flush().await.unwrap();

    let server_state = ConnectionState::new(340);
    let mut packets = PacketStream::with_connection_state(server_read, server_state.clone());
    let mut sink = PacketSink::with_connection_state(server_write, server_state);

    let result = handle_login_with_hooks(
        &mut packets,
        &mut sink,
        &settings(),
        &authenticator(),
        None,
        &ProfileRejectHooks,
    )
    .await;
    assert!(
        matches!(result, Err(LoginError::Rejected(ref msg)) if msg == "You are not white-listed on this server!"),
        "unexpected result: {result:?}"
    );

    let mut client_packets = PacketStream::with_connection_state(
        client_read,
        ConnectionState::new(340),
    );
    let frame = tokio::time::timeout(Duration::from_secs(2), client_packets.read_packet())
        .await
        .expect("timeout")
        .expect("read error")
        .expect("eof");
    let mut slice: &[u8] = &frame;
    let mut reader = PacketReader::new(&mut slice);
    let id: VarInt = reader.deserialize().unwrap();
    let expected = qexed_packet_id_table::protocol_id_of_packet(
        340,
        Stage::Login,
        Direction::Clientbound,
        "minecraft:login_disconnect",
    )
    .unwrap();
    assert_eq!(id.0, expected);
    let reason: String = reader.deserialize().unwrap();
    let json: serde_json::Value = serde_json::from_str(&reason).unwrap();
    assert_eq!(
        json["text"],
        "login rejected: You are not white-listed on this server!"
    );
}

struct RewriteHooks {
    fixed_uuid: Uuid,
    seen_username: Arc<Mutex<Option<String>>>,
    seen_profile: Arc<Mutex<Option<GameProfile>>>,
    seen_success: Arc<Mutex<Option<LoginOutcome>>>,
}

impl LoginHooks for RewriteHooks {
    fn on_username(&self, protocol: i32, username: &mut String) {
        assert_eq!(protocol, 340);
        *self.seen_username.lock().unwrap() = Some(username.clone());
        *username = "Charlie".to_string();
    }

    fn on_profile(&self, protocol: i32, profile: &mut GameProfile) {
        assert_eq!(protocol, 340);
        *self.seen_profile.lock().unwrap() = Some(profile.clone());
        profile.username = "Hooked".to_string();
        profile.uuid = self.fixed_uuid;
    }

    fn on_login_success(&self, protocol: i32, outcome: &LoginOutcome) {
        assert_eq!(protocol, 340);
        *self.seen_success.lock().unwrap() = Some(outcome.clone());
    }
}

#[tokio::test]
async fn username_and_profile_hooks_rewrite_login_finished() {
    let (client_io, server_io) = tokio::io::duplex(4096);
    let (server_read, server_write) = tokio::io::split(server_io);
    let (client_read, mut client_write) = tokio::io::split(client_io);

    let fixed_uuid = Uuid::from_u128(0x1234_5678_9abc_def0_1234_5678_9abc_def0);
    let hooks = RewriteHooks {
        fixed_uuid,
        seen_username: Arc::new(Mutex::new(None)),
        seen_profile: Arc::new(Mutex::new(None)),
        seen_success: Arc::new(Mutex::new(None)),
    };

    let hello = hello_frame(340, "Alice");
    client_write.write_all(&hello).await.unwrap();
    client_write.flush().await.unwrap();

    let server_state = ConnectionState::new(340);
    let mut packets = PacketStream::with_connection_state(server_read, server_state.clone());
    let mut sink = PacketSink::with_connection_state(server_write, server_state);

    let outcome = handle_login_with_hooks(
        &mut packets,
        &mut sink,
        &settings(),
        &authenticator(),
        None,
        &hooks,
    )
    .await
    .unwrap();

    let LoginOutcome::EnteredPlay(profile) = outcome else {
        panic!("expected EnteredPlay, got {outcome:?}");
    };
    assert_eq!(profile.username, "Hooked");
    assert_eq!(profile.uuid, fixed_uuid);
    assert_eq!(hooks.seen_username.lock().unwrap().as_deref(), Some("Alice"));
    // on_profile 看到的是按（被改写的）用户名解析出的离线档案。
    assert_eq!(
        hooks
            .seen_profile
            .lock()
            .unwrap()
            .as_ref()
            .map(|profile| profile.username.as_str()),
        Some("Charlie")
    );
    assert!(hooks.seen_success.lock().unwrap().is_some());

    // 客户端收到的 login_finished 使用 hook 改写后的档案。
    let mut client_packets =
        PacketStream::with_connection_state(client_read, ConnectionState::new(340));
    let frame = tokio::time::timeout(Duration::from_secs(2), client_packets.read_packet())
        .await
        .expect("timeout")
        .expect("read error")
        .expect("eof");
    let mut slice: &[u8] = &frame;
    let mut reader = PacketReader::new(&mut slice);
    let id: VarInt = reader.deserialize().unwrap();
    assert_eq!(id.0, 2);
    let pkt: LoginFinishedLayout1 = reader.deserialize().unwrap();
    assert_eq!(pkt.username, "Hooked");
    assert_eq!(pkt.uuid_str, fixed_uuid.hyphenated().to_string());
}

#[tokio::test]
async fn noop_login_hooks_keep_default_behavior() {
    let (client_io, server_io) = tokio::io::duplex(4096);
    let (server_read, server_write) = tokio::io::split(server_io);
    let (_client_read, mut client_write) = tokio::io::split(client_io);

    let hello = hello_frame(340, "Alice");
    client_write.write_all(&hello).await.unwrap();
    client_write.flush().await.unwrap();

    let server_state = ConnectionState::new(340);
    let mut packets = PacketStream::with_connection_state(server_read, server_state.clone());
    let mut sink = PacketSink::with_connection_state(server_write, server_state);
    let outcome = handle_login_with_hooks(
        &mut packets,
        &mut sink,
        &settings(),
        &authenticator(),
        None,
        &NoopLoginHooks,
    )
    .await
    .unwrap();
    let LoginOutcome::EnteredPlay(profile) = outcome else {
        panic!("expected EnteredPlay");
    };
    assert_eq!(profile.username, "Alice");
}
