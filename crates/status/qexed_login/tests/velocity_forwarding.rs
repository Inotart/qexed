//! Velocity modern forwarding 登录测试：779 基准协议 777/779 的 `custom_query` 查询、
//! 验签、转发档案采用、坏签名/无应答拒绝，以及 <393 协议拒绝。

use std::sync::{Arc, Mutex};
use std::time::Duration;

use qexed_auth::{AuthConfig, Authenticator};
use qexed_login::velocity::{
    VELOCITY_FORWARDING_CHANNEL, VELOCITY_FORWARDING_VERSION, VELOCITY_QUERY_MESSAGE_ID,
    encode_velocity_forwarding,
};
use qexed_login::{LoginError, LoginHooks, LoginOutcome, handle_login_with_hooks};
use qexed_network::{ConnectionState, Direction, PacketSink, PacketStream};
use qexed_packet::PacketReader;
use qexed_packet::net_types::{GameProfile, ProfileProperty, VarInt};
use qexed_protocol::packets::custom_query::CustomQuery1_13_0LoginClientbound;
use qexed_protocol::packets::key::KeyLayout1;
use qexed_protocol::packets::login_disconnect::LoginDisconnectLayout1;
use qexed_protocol::packets::login_finished::LoginFinishedLayout5;
use qexed_status::{ServerSettings, VelocityForwarding};
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

const SECRET: &str = "shared-forwarding-secret";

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

fn write_string(out: &mut Vec<u8>, s: &str) {
    encode_varint(s.len() as i32, out);
    out.extend_from_slice(s.as_bytes());
}

fn packet_id(protocol: i32, direction: Direction, name: &str) -> i32 {
    qexed_packet_id_table::protocol_id_of_packet(
        protocol as u32,
        qexed_network::Stage::Login,
        direction,
        name,
    )
    .unwrap_or_else(|| panic!("missing {name} @ {protocol} {direction:?}"))
}

fn hello_frame(protocol: i32, username: &str) -> Vec<u8> {
    let id = packet_id(protocol, Direction::Serverbound, "minecraft:hello");
    let mut payload = Vec::new();
    encode_varint(id, &mut payload);
    write_string(&mut payload, username);
    if protocol >= 764 {
        payload.extend_from_slice(Uuid::nil().as_bytes());
    }
    frame(&payload)
}

fn custom_query_answer_frame(protocol: i32, message_id: i32, data: Option<&[u8]>) -> Vec<u8> {
    let id = packet_id(
        protocol,
        Direction::Serverbound,
        "minecraft:custom_query_answer",
    );
    let mut payload = Vec::new();
    encode_varint(id, &mut payload);
    encode_varint(message_id, &mut payload);
    match data {
        Some(bytes) => {
            payload.push(1);
            payload.extend_from_slice(bytes);
        }
        None => payload.push(0),
    }
    frame(&payload)
}

fn login_acknowledged_frame(protocol: i32) -> Vec<u8> {
    let id = packet_id(
        protocol,
        Direction::Serverbound,
        "minecraft:login_acknowledged",
    );
    let mut payload = Vec::new();
    encode_varint(id, &mut payload);
    frame(&payload)
}

fn forwarded_profile() -> GameProfile {
    GameProfile {
        uuid: Uuid::from_u128(0x0102_0304_0506_0708_090a_0b0c_0d0e_0f10),
        username: "ProxyPlayer".to_string(),
        properties: vec![ProfileProperty {
            name: "textures".to_string(),
            value: "skin-value".to_string(),
            signature: Some("skin-signature".to_string()),
        }],
    }
}

fn forwarded_data(secret: &str) -> Vec<u8> {
    encode_velocity_forwarding(secret, "203.0.113.7:54321", &forwarded_profile(), 1).unwrap()
}

fn settings(velocity: Option<VelocityForwarding>, online_mode: bool) -> ServerSettings {
    ServerSettings {
        online_mode,
        compression_threshold: -1,
        io_timeout: Duration::from_secs(2),
        session_verify_timeout: Duration::from_secs(2),
        velocity_forwarding: velocity,
        ..Default::default()
    }
}

fn authenticator() -> Arc<Authenticator> {
    Arc::new(Authenticator::new_mojang(AuthConfig::default()).unwrap())
}

struct ReadFrame {
    id: i32,
    payload: Vec<u8>,
}

async fn read_frame(
    packets: &mut PacketStream<tokio::io::ReadHalf<tokio::io::DuplexStream>>,
) -> ReadFrame {
    let frame = tokio::time::timeout(Duration::from_secs(2), packets.read_packet())
        .await
        .expect("read timeout")
        .expect("read error")
        .expect("unexpected eof");
    let mut slice: &[u8] = &frame;
    let mut reader = PacketReader::new(&mut slice);
    let id: VarInt = reader.deserialize().unwrap();
    ReadFrame {
        id: id.0,
        payload: slice.to_vec(),
    }
}

fn decode<T: qexed_packet::PacketCodec + Default>(payload: &[u8]) -> T {
    let mut slice = payload;
    let mut reader = PacketReader::new(&mut slice);
    let value: T = reader.deserialize().unwrap();
    assert!(reader.buf.remaining() == 0, "trailing bytes in test frame");
    value
}

struct RecordingHooks {
    seen_profile: Arc<Mutex<Option<GameProfile>>>,
    seen_address: Arc<Mutex<Option<(Uuid, String)>>>,
}

impl LoginHooks for RecordingHooks {
    fn on_profile(&self, _protocol: i32, profile: &mut GameProfile) {
        *self.seen_profile.lock().unwrap() = Some(profile.clone());
    }

    fn on_forwarded_address(&self, _protocol: i32, profile: &GameProfile, address: &str) {
        *self.seen_address.lock().unwrap() = Some((profile.uuid, address.to_string()));
    }
}

#[tokio::test]
async fn velocity_forwarding_777_accepts_signed_profile_and_verifies_query() {
    let protocol = 777;
    let (client_io, server_io) = tokio::io::duplex(8192);
    let (server_read, server_write) = tokio::io::split(server_io);
    let (client_read, mut client_write) = tokio::io::split(client_io);

    let server_state = ConnectionState::new(protocol);
    let mut packets = PacketStream::with_connection_state(server_read, server_state.clone());
    let mut sink = PacketSink::with_connection_state(server_write, server_state);
    let seen_profile = Arc::new(Mutex::new(None));
    let seen_address = Arc::new(Mutex::new(None));
    let hooks = RecordingHooks {
        seen_profile: seen_profile.clone(),
        seen_address: seen_address.clone(),
    };
    let settings = settings(
        Some(VelocityForwarding {
            secret: SECRET.to_string(),
        }),
        false,
    );
    let auth = authenticator();

    let server = tokio::spawn(async move {
        handle_login_with_hooks(&mut packets, &mut sink, &settings, &auth, None, &hooks).await
    });

    // 1) hello
    client_write.write_all(&hello_frame(protocol, "ProxyPlayer")).await.unwrap();
    client_write.flush().await.unwrap();
    let mut client_packets =
        PacketStream::with_connection_state(client_read, ConnectionState::new(protocol));

    // 2) 服务端发出 custom_query
    let query_frame = read_frame(&mut client_packets).await;
    assert_eq!(
        query_frame.id,
        packet_id(protocol, Direction::Clientbound, "minecraft:custom_query")
    );
    let query: CustomQuery1_13_0LoginClientbound = decode(&query_frame.payload);
    assert_eq!(query.message_id.0, VELOCITY_QUERY_MESSAGE_ID);
    assert_eq!(query.channel, VELOCITY_FORWARDING_CHANNEL);
    assert_eq!(query.data.0, vec![VELOCITY_FORWARDING_VERSION as u8]);

    // 3) 应答签名转发档案
    client_write
        .write_all(&custom_query_answer_frame(
            protocol,
            VELOCITY_QUERY_MESSAGE_ID,
            Some(&forwarded_data(SECRET)),
        ))
        .await
        .unwrap();
    client_write.flush().await.unwrap();

    // 4) 服务端发 login_finished（无本地认证/加密/压缩），客户端 ack 进入 Configuration
    let finished_frame = read_frame(&mut client_packets).await;
    assert_eq!(
        finished_frame.id,
        packet_id(protocol, Direction::Clientbound, "minecraft:login_finished")
    );
    let finished: LoginFinishedLayout5 = decode(&finished_frame.payload);
    assert_eq!(finished.game_profile, forwarded_profile());

    client_write
        .write_all(&login_acknowledged_frame(protocol))
        .await
        .unwrap();
    client_write.flush().await.unwrap();

    let outcome = server.await.unwrap().unwrap();
    let LoginOutcome::EnteredConfiguration(profile) = outcome else {
        panic!("expected EnteredConfiguration, got {outcome:?}");
    };
    assert_eq!(profile, forwarded_profile());
    // hooks.on_profile 在转发档案之后调用，看到的是转发档案。
    assert_eq!(seen_profile.lock().unwrap().as_ref(), Some(&forwarded_profile()));
    // 验签通过的 Velocity 转发地址（含端口）经 LoginHooks 传出。
    assert_eq!(
        seen_address.lock().unwrap().as_ref(),
        Some(&(forwarded_profile().uuid, "203.0.113.7:54321".to_string()))
    );
}

#[tokio::test]
async fn velocity_forwarding_direct_play_delivers_forwarded_address() {
    let protocol = 401;
    let (client_io, server_io) = tokio::io::duplex(8192);
    let (server_read, server_write) = tokio::io::split(server_io);
    let (client_read, mut client_write) = tokio::io::split(client_io);
    let server_state = ConnectionState::new(protocol);
    let mut packets = PacketStream::with_connection_state(server_read, server_state.clone());
    let mut sink = PacketSink::with_connection_state(server_write, server_state);
    let seen_profile = Arc::new(Mutex::new(None));
    let seen_address = Arc::new(Mutex::new(None));
    let hooks = RecordingHooks {
        seen_profile: seen_profile.clone(),
        seen_address: seen_address.clone(),
    };
    let settings = settings(
        Some(VelocityForwarding {
            secret: SECRET.to_string(),
        }),
        false,
    );
    let auth = authenticator();
    let server = tokio::spawn(async move {
        handle_login_with_hooks(&mut packets, &mut sink, &settings, &auth, None, &hooks).await
    });

    client_write
        .write_all(&hello_frame(protocol, "ProxyPlayer"))
        .await
        .unwrap();
    client_write.flush().await.unwrap();
    let mut client_packets =
        PacketStream::with_connection_state(client_read, ConnectionState::new(protocol));

    let query_frame = read_frame(&mut client_packets).await;
    assert_eq!(
        query_frame.id,
        packet_id(protocol, Direction::Clientbound, "minecraft:custom_query")
    );
    client_write
        .write_all(&custom_query_answer_frame(
            protocol,
            VELOCITY_QUERY_MESSAGE_ID,
            Some(&forwarded_data(SECRET)),
        ))
        .await
        .unwrap();
    client_write.flush().await.unwrap();

    let finished_frame = read_frame(&mut client_packets).await;
    assert_eq!(
        finished_frame.id,
        packet_id(protocol, Direction::Clientbound, "minecraft:login_finished")
    );
    let outcome = server.await.unwrap().unwrap();
    let LoginOutcome::EnteredPlay(profile) = outcome else {
        panic!("expected EnteredPlay, got {outcome:?}");
    };
    assert_eq!(profile, forwarded_profile());
    assert_eq!(seen_profile.lock().unwrap().as_ref(), Some(&profile));
    assert_eq!(
        seen_address.lock().unwrap().as_ref(),
        Some(&(profile.uuid, "203.0.113.7:54321".to_string()))
    );
}

#[tokio::test]
async fn velocity_forwarding_rejects_bad_signature_and_missing_answer() {
    let protocol = 777;
    for (label, answer) in [
        ("bad signature", Some(forwarded_data("wrong-secret"))),
        ("missing answer", None),
    ] {
        let (client_io, server_io) = tokio::io::duplex(8192);
        let (server_read, server_write) = tokio::io::split(server_io);
        let (client_read, mut client_write) = tokio::io::split(client_io);
        let server_state = ConnectionState::new(protocol);
        let mut packets = PacketStream::with_connection_state(server_read, server_state.clone());
        let mut sink = PacketSink::with_connection_state(server_write, server_state);
        let settings = settings(
            Some(VelocityForwarding {
                secret: SECRET.to_string(),
            }),
            false,
        );
        let auth = authenticator();
        let server = tokio::spawn(async move {
            handle_login_with_hooks(
                &mut packets,
                &mut sink,
                &settings,
                &auth,
                None,
                &qexed_login::NoopLoginHooks,
            )
            .await
        });

        client_write
            .write_all(&hello_frame(protocol, "ProxyPlayer"))
            .await
            .unwrap();
        client_write.flush().await.unwrap();
        let mut client_packets =
            PacketStream::with_connection_state(client_read, ConnectionState::new(protocol));
        let _query = read_frame(&mut client_packets).await;
        // 先写应答再关闭写端，避免断开帧被读之前写端关闭导致竞态。
        let answer_bytes = custom_query_answer_frame(protocol, VELOCITY_QUERY_MESSAGE_ID, answer.as_deref());
        client_write.write_all(&answer_bytes).await.unwrap();
        client_write.flush().await.unwrap();

        // 服务端应发 login_disconnect（统一文案，不泄露验签细节）
        let disconnect_frame = read_frame(&mut client_packets).await;
        assert_eq!(
            disconnect_frame.id,
            packet_id(protocol, Direction::Clientbound, "minecraft:login_disconnect"),
            "{label}: expected login_disconnect"
        );
        let disconnect: LoginDisconnectLayout1 = decode(&disconnect_frame.payload);
        let json: serde_json::Value = serde_json::from_str(&disconnect.reason).unwrap();
        assert_eq!(json["text"], "This server requires you to connect with Velocity.");

        let err = server.await.unwrap().unwrap_err();
        assert!(
            matches!(err, LoginError::VelocityForwarding(_)),
            "{label}: expected VelocityForwarding error, got {err:?}"
        );
        assert_eq!(
            err.disconnect_text(),
            "This server requires you to connect with Velocity."
        );
    }
}

#[tokio::test]
async fn velocity_forwarding_rejects_protocol_without_custom_query() {
    let protocol = 340;
    let (client_io, server_io) = tokio::io::duplex(8192);
    let (server_read, server_write) = tokio::io::split(server_io);
    let (client_read, mut client_write) = tokio::io::split(client_io);
    let server_state = ConnectionState::new(protocol);
    let mut packets = PacketStream::with_connection_state(server_read, server_state.clone());
    let mut sink = PacketSink::with_connection_state(server_write, server_state);
    let settings = settings(
        Some(VelocityForwarding {
            secret: SECRET.to_string(),
        }),
        false,
    );
    let auth = authenticator();
    let server = tokio::spawn(async move {
        handle_login_with_hooks(
            &mut packets,
            &mut sink,
            &settings,
            &auth,
            None,
            &qexed_login::NoopLoginHooks,
        )
        .await
    });

    client_write.write_all(&hello_frame(protocol, "Alice")).await.unwrap();
    client_write.flush().await.unwrap();
    let mut client_packets =
        PacketStream::with_connection_state(client_read, ConnectionState::new(protocol));

    // 协议 340 无 custom_query：直接回 login_disconnect。
    let disconnect_frame = read_frame(&mut client_packets).await;
    assert_eq!(
        disconnect_frame.id,
        packet_id(protocol, Direction::Clientbound, "minecraft:login_disconnect")
    );
    let disconnect: LoginDisconnectLayout1 = decode(&disconnect_frame.payload);
    let json: serde_json::Value = serde_json::from_str(&disconnect.reason).unwrap();
    assert_eq!(json["text"], "This server requires you to connect with Velocity.");

    let err = server.await.unwrap().unwrap_err();
    assert!(matches!(err, LoginError::VelocityForwarding(_)));
}

#[tokio::test]
async fn velocity_forwarding_26_4_queries_before_key_exchange_and_disables_mojang_auth() {
    let protocol = 779;
    let (client_io, server_io) = tokio::io::duplex(8192);
    let (server_read, server_write) = tokio::io::split(server_io);
    let (client_read, mut client_write) = tokio::io::split(client_io);
    let server_state = ConnectionState::new(protocol);
    let mut packets = PacketStream::with_connection_state(server_read, server_state.clone());
    let mut sink = PacketSink::with_connection_state(server_write, server_state);
    // online_mode=true 也必须被现代转发短路（should_authenticate=false）。
    let settings = settings(
        Some(VelocityForwarding {
            secret: SECRET.to_string(),
        }),
        true,
    );
    let auth = authenticator();
    let server = tokio::spawn(async move {
        handle_login_with_hooks(
            &mut packets,
            &mut sink,
            &settings,
            &auth,
            None,
            &qexed_login::NoopLoginHooks,
        )
        .await
    });

    client_write
        .write_all(&hello_frame(protocol, "ProxyPlayer"))
        .await
        .unwrap();
    client_write.flush().await.unwrap();
    let mut client_packets =
        PacketStream::with_connection_state(client_read, ConnectionState::new(protocol));

    // 第一帧必须是 custom_query（在 key CB 之前）。
    let query_frame = read_frame(&mut client_packets).await;
    assert_eq!(
        query_frame.id,
        packet_id(protocol, Direction::Clientbound, "minecraft:custom_query")
    );
    let query: CustomQuery1_13_0LoginClientbound = decode(&query_frame.payload);
    assert_eq!(query.channel, VELOCITY_FORWARDING_CHANNEL);

    client_write
        .write_all(&custom_query_answer_frame(
            protocol,
            VELOCITY_QUERY_MESSAGE_ID,
            Some(&forwarded_data(SECRET)),
        ))
        .await
        .unwrap();
    client_write.flush().await.unwrap();

    // 下一帧是 26.4 key CB 且 should_authenticate=false。
    let key_frame = read_frame(&mut client_packets).await;
    assert_eq!(
        key_frame.id,
        packet_id(protocol, Direction::Clientbound, "minecraft:key")
    );
    let key: KeyLayout1 = decode(&key_frame.payload);
    assert!(!key.should_authenticate);
    assert!(!key.public_key.0.is_empty());

    // 不继续 X25519 响应，关闭客户端连接让服务端收尾（验证查询已通过、不再走在线校验）。
    drop(client_write);
    drop(client_packets);
    let err = server.await.unwrap().unwrap_err();
    assert!(
        matches!(err, LoginError::Closed(_) | LoginError::Network(_)),
        "expected closed/network error after client disconnect, got {err:?}"
    );
}
