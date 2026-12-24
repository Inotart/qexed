//! 端到端测试公共 harness：真实 TCP 客户端（按协议布局构造/解码包）、Mock 会话校验器、
//! 以及覆盖全版本（4..=779）的 offline / online / 认证失败 流程驱动。
#![allow(dead_code)]

use std::future::Future;
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::BytesMut;
use qexed_auth::{
    AuthError, Authenticator, DerivedSession, SessionKeyPair, SessionVerifier,
    derive_client_session, minecraft_server_hash, offline_profile,
};
use qexed_door::{Door, DoorError};
use qexed_nbt::Tag;
use qexed_network::{ConnectionState, Direction, PacketSink, PacketStream, Stage};
use qexed_packet::net_types::{ByteArray, Either, GameProfile, VarInt};
use qexed_packet::{Packet, PacketCodec, PacketReader};
use qexed_packet_id_table::protocol_id_of_packet;
use qexed_protocol::net_extra::{LegacyVerifyToken, ShortByteArray};
use qexed_status::ServerSettings;
use tokio::io::{ReadHalf, WriteHalf};
use tokio::net::TcpStream;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use uuid::Uuid;

pub const STEP_TIMEOUT: Duration = Duration::from_secs(8);
pub const TEST_USERNAME: &str = "Alice";

/// G1..G13 共 37 个协议（与 `qexed_login::DIRECT_PLAY_PROTOCOLS` 除 340 外一致）。
pub const LEGACY_PLAY_PROTOCOLS: &[i32] = &[
    4, 5, 47, 107, 108, 109, 110, 210, 315, 316, 335, 338, 393, 401, 404, 477, 480, 485, 490,
    498, 573, 575, 578, 735, 736, 751, 753, 754, 755, 756, 757, 758, 759, 760, 761, 762, 763,
];

// ─────────────────────────── 通用 ───────────────────────────

pub async fn with_timeout<F: Future>(what: &str, fut: F) -> F::Output {
    match tokio::time::timeout(STEP_TIMEOUT, fut).await {
        Ok(value) => value,
        Err(_) => panic!("step timed out: {what}"),
    }
}

// ─────────────────────────── 服务端 harness ───────────────────────────

pub struct RunningDoor {
    pub addr: SocketAddr,
    shutdown: watch::Sender<bool>,
    handle: JoinHandle<Result<(), DoorError>>,
}

pub async fn start_door(settings: ServerSettings, auth: Arc<Authenticator>) -> RunningDoor {
    let door = with_timeout("Door::bind", Door::bind("127.0.0.1:0", settings, auth))
        .await
        .expect("bind");
    let addr = door.local_addr().expect("local_addr");
    let (tx, rx) = watch::channel(false);
    let handle = tokio::spawn(async move { door.run(rx).await });
    RunningDoor {
        addr,
        shutdown: tx,
        handle,
    }
}

impl RunningDoor {
    pub async fn stop(self) {
        let _ = self.shutdown.send(true);
        match tokio::time::timeout(Duration::from_secs(3), self.handle).await {
            Ok(Ok(Ok(()))) => {}
            Ok(Ok(Err(err))) => panic!("door run failed: {err}"),
            Ok(Err(join)) => panic!("door task join error: {join}"),
            Err(_) => panic!("door did not shut down in time"),
        }
    }
}

// ─────────────────────────── 客户端 harness ───────────────────────────

pub struct Client {
    pub state: ConnectionState,
    pub packets: PacketStream<ReadHalf<TcpStream>>,
    pub sink: PacketSink<WriteHalf<TcpStream>>,
    pub protocol: i32,
}

impl Client {
    pub async fn connect(addr: SocketAddr, protocol: i32) -> Self {
        let stream = with_timeout("TcpStream::connect", TcpStream::connect(addr))
            .await
            .expect("connect");
        let _ = stream.set_nodelay(true);
        let (reader, writer) = tokio::io::split(stream);
        let state = ConnectionState::new(protocol);
        let packets = PacketStream::with_connection_state(reader, state.clone());
        let sink = PacketSink::with_connection_state(writer, state.clone());
        Self {
            state,
            packets,
            sink,
            protocol,
        }
    }

    pub async fn send<P: Packet>(
        &mut self,
        name: &str,
        stage: Stage,
        direction: Direction,
        packet: P,
    ) {
        with_timeout("client send", self.sink.send_by_name(name, stage, direction, packet))
            .await
            .unwrap_or_else(|err| panic!("send {name} failed at protocol {}: {err}", self.protocol));
        with_timeout("client flush", self.sink.flush())
            .await
            .unwrap_or_else(|err| panic!("flush after {name} failed at protocol {}: {err}", self.protocol));
    }

    /// 读取一帧，并断言包 ID 等于数据表 `(protocol, stage, direction, name)` 的查询结果。
    pub async fn recv(&mut self, name: &str, stage: Stage, direction: Direction) -> BytesMut {
        let expected = protocol_id_of_packet(self.protocol as u32, stage, direction, name)
            .unwrap_or_else(|| {
                panic!(
                    "no packet id for {name} ({stage:?}/{direction:?}) at protocol {}",
                    self.protocol
                )
            });
        let frame = with_timeout(
            &format!("recv {name} at protocol {}", self.protocol),
            self.packets.read_packet(),
        )
        .await
        .unwrap_or_else(|err| {
            panic!("read error waiting for {name} at protocol {}: {err}", self.protocol)
        })
        .unwrap_or_else(|| {
            panic!("eof while waiting for {name} at protocol {}", self.protocol)
        });
        let (id, _) = split_id(&frame);
        assert_eq!(
            id, expected,
            "packet id mismatch for {name} at protocol {}: expected {expected}, got {id}",
            self.protocol
        );
        frame
    }

    /// 断言随后连接关闭：读到 EOF 或连接重置；不允许再读到任何完整数据包。
    pub async fn expect_closed(&mut self) {
        match tokio::time::timeout(STEP_TIMEOUT, self.packets.read_packet()).await {
            Ok(Ok(None)) => {}
            Ok(Err(_)) => {}
            Ok(Ok(Some(frame))) => panic!(
                "expected closed connection at protocol {}, got extra packet: {:?}",
                self.protocol, frame
            ),
            Err(_) => panic!("timeout waiting for connection close at protocol {}", self.protocol),
        }
    }
}

// ─────────────────────────── 帧 / 编解码辅助 ───────────────────────────

pub fn split_id(frame: &BytesMut) -> (i32, &[u8]) {
    let bytes: &[u8] = frame.as_ref();
    let mut value: i32 = 0;
    for (pos, byte) in bytes.iter().take(5).enumerate() {
        value |= ((*byte & 0x7f) as i32) << (7 * pos);
        if *byte & 0x80 == 0 {
            return (value, &bytes[pos + 1..]);
        }
    }
    panic!("invalid packet id varint in frame: {bytes:?}");
}

pub fn decode<T: PacketCodec>(frame: &BytesMut) -> T {
    let (_, payload) = split_id(frame);
    let mut slice = payload;
    let mut reader = PacketReader::new(&mut slice);
    let value = reader
        .deserialize::<T>()
        .unwrap_or_else(|err| panic!("decode failed: {err}; payload={payload:?}"));
    assert!(slice.is_empty(), "trailing bytes after decode: {slice:?}");
    value
}

pub fn encrypt_with_public_der(public_key_der: &[u8], data: &[u8]) -> Vec<u8> {
    qexed_auth::rsa_pkcs1_encrypt_with_public_der(public_key_der, data)
        .expect("PKCS1 public encrypt")
}

pub fn text_component(text: &str) -> Tag {
    let mut map = std::collections::HashMap::new();
    map.insert("text".to_string(), Tag::String(Arc::from(text)));
    Tag::Compound(Arc::new(map))
}

// ─────────────────────────── 客户端登录包辅助 ───────────────────────────

pub async fn send_handshake(client: &mut Client, next_state: i32) {
    use qexed_protocol::packets::intention::IntentionLayout1;

    let protocol = client.protocol;
    client
        .send(
            "minecraft:intention",
            Stage::Handshake,
            Direction::Serverbound,
            IntentionLayout1 {
                protocol_version: VarInt(protocol),
                server_address: "localhost".to_string(),
                server_port: 25565,
                next_state: VarInt(next_state),
            },
        )
        .await;
}

pub async fn send_hello(client: &mut Client, username: &str) {
    use qexed_protocol::packets::hello::{
        HelloLayout4, HelloLayout5, HelloLayout6, HelloLayout7, HelloLayout8,
    };

    let protocol = client.protocol;
    match protocol {
        4..=758 => {
            client
                .send(
                    "minecraft:hello",
                    Stage::Login,
                    Direction::Serverbound,
                    HelloLayout4 {
                        username: username.to_string(),
                    },
                )
                .await;
        }
        759 => {
            client
                .send(
                    "minecraft:hello",
                    Stage::Login,
                    Direction::Serverbound,
                    HelloLayout5 {
                        username: username.to_string(),
                        signature: None,
                    },
                )
                .await;
        }
        760 => {
            client
                .send(
                    "minecraft:hello",
                    Stage::Login,
                    Direction::Serverbound,
                    HelloLayout6 {
                        username: username.to_string(),
                        signature: None,
                        player_uuid_opt: None,
                    },
                )
                .await;
        }
        761..=763 => {
            client
                .send(
                    "minecraft:hello",
                    Stage::Login,
                    Direction::Serverbound,
                    HelloLayout7 {
                        username: username.to_string(),
                        player_uuid_opt: None,
                    },
                )
                .await;
        }
        764..=779 => {
            client
                .send(
                    "minecraft:hello",
                    Stage::Login,
                    Direction::Serverbound,
                    HelloLayout8 {
                        username: username.to_string(),
                        player_uuid: Uuid::new_v4(),
                    },
                )
                .await;
        }
        other => panic!("send_hello: unsupported protocol {other}"),
    }
}

pub async fn send_login_acknowledged(client: &mut Client) {
    use qexed_protocol::packets::login_acknowledged::LoginAcknowledgedLayout1;
    client
        .send(
            "minecraft:login_acknowledged",
            Stage::Login,
            Direction::Serverbound,
            LoginAcknowledgedLayout1 {},
        )
        .await;
}

pub struct RsaChallenge {
    pub public_key_der: Vec<u8>,
    pub verify_token: Vec<u8>,
}

pub async fn recv_encryption_request(client: &mut Client) -> RsaChallenge {
    use qexed_protocol::packets::hello::{HelloLayout1, HelloLayout2, HelloLayout3};

    let protocol = client.protocol;
    let frame = client.recv("minecraft:hello", Stage::Login, Direction::Clientbound).await;
    match protocol {
        4..=5 => {
            let pkt: HelloLayout1 = decode(&frame);
            assert_eq!(pkt.server_id, "", "protocol {protocol}: server_id must be empty");
            RsaChallenge {
                public_key_der: pkt.public_key_short.0,
                verify_token: pkt.verify_token_short.0,
            }
        }
        47..=765 => {
            let pkt: HelloLayout2 = decode(&frame);
            assert_eq!(pkt.server_id, "", "protocol {protocol}: server_id must be empty");
            RsaChallenge {
                public_key_der: pkt.public_key.0,
                verify_token: pkt.verify_token.0,
            }
        }
        766..=777 => {
            let pkt: HelloLayout3 = decode(&frame);
            assert_eq!(pkt.server_id, "", "protocol {protocol}: server_id must be empty");
            assert!(
                pkt.should_authenticate,
                "protocol {protocol}: should_authenticate must be true in online mode"
            );
            RsaChallenge {
                public_key_der: pkt.public_key.0,
                verify_token: pkt.verify_token.0,
            }
        }
        other => panic!("recv_encryption_request called for unsupported protocol {other}"),
    }
}

/// 发送旧版 `minecraft:key` 响应（普通 verify_token 分支）。
pub async fn send_key_response(client: &mut Client, encrypted_secret: &[u8], encrypted_token: &[u8]) {
    use qexed_protocol::packets::key::{KeyLayout2, KeyLayout3, KeyLayout4, KeyLayout5};

    let protocol = client.protocol;
    match protocol {
        4..=5 => {
            client
                .send(
                    "minecraft:key",
                    Stage::Login,
                    Direction::Serverbound,
                    KeyLayout2 {
                        shared_secret_short: ShortByteArray(encrypted_secret.to_vec()),
                        verify_token_short: ShortByteArray(encrypted_token.to_vec()),
                    },
                )
                .await;
        }
        47..=758 => {
            client
                .send(
                    "minecraft:key",
                    Stage::Login,
                    Direction::Serverbound,
                    KeyLayout3 {
                        shared_secret: ByteArray(encrypted_secret.to_vec()),
                        verify_token_legacy: ByteArray(encrypted_token.to_vec()),
                    },
                )
                .await;
        }
        759..=760 => {
            client
                .send(
                    "minecraft:key",
                    Stage::Login,
                    Direction::Serverbound,
                    KeyLayout4 {
                        shared_secret: ByteArray(encrypted_secret.to_vec()),
                        crypto: Either::Left(LegacyVerifyToken {
                            verify_token: ByteArray(encrypted_token.to_vec()),
                        }),
                    },
                )
                .await;
        }
        761..=777 => {
            client
                .send(
                    "minecraft:key",
                    Stage::Login,
                    Direction::Serverbound,
                    KeyLayout5 {
                        shared_secret: ByteArray(encrypted_secret.to_vec()),
                        verify_token: ByteArray(encrypted_token.to_vec()),
                    },
                )
                .await;
        }
        other => panic!("send_key_response called for unsupported protocol {other}"),
    }
}

/// 旧版在线流程客户端：读加密请求 → RSA 加密 secret/token 回 key → 启用客户端加密。
/// 返回服务端 RSA 公钥 DER（用于计算期望的会话 hash）。
pub async fn client_old_online_auth(client: &mut Client, secret: &[u8; 16]) -> Vec<u8> {
    let challenge = recv_encryption_request(client).await;
    assert_eq!(challenge.verify_token.len(), 4, "protocol {}: verify token must be 4 bytes", client.protocol);
    let enc_secret = encrypt_with_public_der(&challenge.public_key_der, secret);
    let enc_token = encrypt_with_public_der(&challenge.public_key_der, &challenge.verify_token);
    send_key_response(client, &enc_secret, &enc_token).await;
    // 与服务器同步启用双向加密（此后所有帧加密）。
    client
        .state
        .enable_encryption(secret)
        .expect("client enable_encryption");
    challenge.public_key_der
}

pub fn decode_login_disconnect(frame: &BytesMut, protocol: i32) -> String {
    use qexed_protocol::packets::login_disconnect::LoginDisconnectLayout1;

    let pkt: LoginDisconnectLayout1 = decode(frame);
    let json: serde_json::Value = serde_json::from_str(&pkt.reason)
        .unwrap_or_else(|err| panic!("protocol {protocol}: login_disconnect reason must be JSON: {err}"));
    assert_eq!(
        json["text"].is_string(),
        true,
        "protocol {protocol}: login_disconnect reason must contain text"
    );
    json["text"].as_str().unwrap().to_string()
}

/// 读取 `minecraft:login_disconnect` 并断言文案完全相等。
pub async fn expect_login_disconnect(client: &mut Client, expected_text: &str) {
    let protocol = client.protocol;
    let frame = client
        .recv("minecraft:login_disconnect", Stage::Login, Direction::Clientbound)
        .await;
    let text = decode_login_disconnect(&frame, protocol);
    assert_eq!(text, expected_text, "protocol {protocol}: login_disconnect text");
}

pub fn assert_config_disconnect(frame: &BytesMut, protocol: i32, expected_text: &str) {
    use qexed_protocol::packets::disconnect::{DisconnectLayout1, DisconnectLayout2};

    if protocol == 764 {
        let pkt: DisconnectLayout1 = decode(frame);
        let json: serde_json::Value = serde_json::from_str(&pkt.reason)
            .unwrap_or_else(|err| panic!("protocol {protocol}: 764 disconnect reason must be JSON: {err}"));
        assert_eq!(json["text"], expected_text, "protocol {protocol}: configuration disconnect text");
    } else {
        let pkt: DisconnectLayout2 = decode(frame);
        assert_eq!(
            pkt.reason,
            text_component(expected_text),
            "protocol {protocol}: configuration disconnect NBT text"
        );
    }
}

/// 340（1.12.2）官方 `SPacketLoginSuccess` 使用 `UUID.fromString(buf.readString(36))`，
/// 只接受 36 位 `8-4-4-4-12` 带横杠 UUID。
pub fn assert_hyphenated_uuid_340(uuid_str: &str) {
    assert_eq!(uuid_str.len(), 36, "340 LoginSuccess uuid_str must be 36 chars");
    assert_eq!(uuid_str.matches('-').count(), 4, "340 LoginSuccess uuid_str must be 8-4-4-4-12");
    let groups: Vec<&str> = uuid_str.split('-').collect();
    assert_eq!(
        groups.iter().map(|g| g.len()).collect::<Vec<_>>(),
        vec![8, 4, 4, 4, 12],
        "340 LoginSuccess uuid_str must be 8-4-4-4-12"
    );
    assert!(groups.iter().all(|g| g.bytes().all(|b| b.is_ascii_hexdigit())),
        "340 LoginSuccess uuid_str must be hex");
}

/// 解码 4..=763 直进 Play 协议的 `minecraft:login_finished`（CB ID=2，3 种布局）：
/// - 4..=578：`LoginFinishedLayout1`（36 位带横杠 UUID + username）；
/// - 735..=758：`LoginFinishedLayout2`（16B UUID + username）；
/// - 759..=763：`LoginFinishedLayout3`（game_profile，properties count=0）。
pub fn decode_login_finished_direct_play(protocol: i32, frame: &BytesMut) -> GameProfile {
    use qexed_protocol::packets::login_finished::{
        LoginFinishedLayout1, LoginFinishedLayout2, LoginFinishedLayout3,
    };

    match protocol {
        4..=578 => {
            let pkt: LoginFinishedLayout1 = decode(frame);
            assert_hyphenated_uuid_340(&pkt.uuid_str);
            assert_eq!(pkt.uuid_str.len(), 36, "protocol {protocol} uuid_str must be 36 chars");
            GameProfile {
                uuid: uuid::Uuid::parse_str(&pkt.uuid_str).unwrap(),
                username: pkt.username,
                properties: vec![],
            }
        }
        735..=758 => {
            let pkt: LoginFinishedLayout2 = decode(frame);
            GameProfile {
                uuid: pkt.uuid,
                username: pkt.username,
                properties: vec![],
            }
        }
        759..=763 => {
            let pkt: LoginFinishedLayout3 = decode(frame);
            assert!(pkt.game_profile.properties.is_empty(), "protocol {protocol}: properties must be empty");
            pkt.game_profile
        }
        other => panic!("decode_login_finished_direct_play: unsupported protocol {other}"),
    }
}

pub fn decode_login_finished_legacy(protocol: i32, frame: &BytesMut) -> GameProfile {
    use qexed_protocol::packets::login_finished::{
        LoginFinishedLayout3, LoginFinishedLayout4, LoginFinishedLayout5,
    };

    match protocol {
        764..=765 | 768..=775 => {
            let pkt: LoginFinishedLayout3 = decode(frame);
            pkt.game_profile
        }
        766..=767 => {
            let pkt: LoginFinishedLayout4 = decode(frame);
            assert!(!pkt.strict_error_handling, "protocol {protocol}: strict_error_handling must be false");
            pkt.game_profile
        }
        776..=777 => {
            let pkt: LoginFinishedLayout5 = decode(frame);
            assert_ne!(pkt.session_id, Uuid::nil(), "protocol {protocol}: session_id must be set");
            assert_eq!(pkt.session_id.get_version_num(), 4, "protocol {protocol}: session_id should be v4");
            pkt.game_profile
        }
        other => panic!("decode_login_finished_legacy: unsupported protocol {other}"),
    }
}

// ─────────────────────────── Mock 会话校验器 ───────────────────────────

#[derive(Clone)]
pub enum MockBehavior {
    Accept(GameProfile),
    Reject,
}

pub struct MockVerifier {
    pub behavior: MockBehavior,
    pub delay: Option<Duration>,
    calls: AtomicUsize,
    seen: Mutex<Vec<(String, String, Option<IpAddr>)>>,
}

impl MockVerifier {
    pub fn accept(profile: GameProfile) -> Self {
        Self {
            behavior: MockBehavior::Accept(profile),
            delay: None,
            calls: AtomicUsize::new(0),
            seen: Mutex::new(Vec::new()),
        }
    }

    pub fn reject() -> Self {
        Self {
            behavior: MockBehavior::Reject,
            delay: None,
            calls: AtomicUsize::new(0),
            seen: Mutex::new(Vec::new()),
        }
    }

    pub fn with_delay(mut self, delay: Duration) -> Self {
        self.delay = Some(delay);
        self
    }

    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    pub fn seen(&self) -> Vec<(String, String, Option<IpAddr>)> {
        self.seen.lock().unwrap().clone()
    }

    pub fn assert_called_with(&self, protocol: i32, username: &str, hash: &str) {
        let seen = self.seen();
        assert!(
            seen.iter().any(|(u, h, _)| u == username && h == hash),
            "protocol {protocol}: mock verifier not called with ({username}, {hash}); seen={seen:?}"
        );
    }
}

impl SessionVerifier for MockVerifier {
    fn verify<'a>(
        &'a self,
        username: &'a str,
        server_hash: &'a str,
        remote_ip: Option<IpAddr>,
    ) -> Pin<Box<dyn Future<Output = Result<GameProfile, AuthError>> + Send + 'a>> {
        Box::pin(async move {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.seen
                .lock()
                .unwrap()
                .push((username.to_string(), server_hash.to_string(), remote_ip));
            if let Some(delay) = self.delay {
                tokio::time::sleep(delay).await;
            }
            match &self.behavior {
                MockBehavior::Accept(profile) => Ok(profile.clone()),
                MockBehavior::Reject => {
                    Err(AuthError::SessionNotConfirmed(username.to_string()))
                }
            }
        })
    }
}

// ─────────────────────────── 26.4 客户端流程辅助 ───────────────────────────

pub struct Client26_4Outcome {
    pub derived: DerivedSession,
    pub session_id: Uuid,
    pub options: u8,
    pub server_public_key: Vec<u8>,
    pub salt: i64,
}

/// 26.4 客户端登录（hello 已发送之后）：
/// 读 key CB → 派生会话 → 发 key SB（integrity signature）→ 读 apply_options(1) →
/// 发 options_applied → 启用方向加密 → 读 setup_compression（若有）→ 读 login_finished →
/// 发 login_acknowledged → 客户端启用压缩（若启用）。
pub async fn client_26_4_login(
    client: &mut Client,
    username: &str,
    expected_online: bool,
    threshold: i32,
    expected_profile: &GameProfile,
) -> Client26_4Outcome {
    use qexed_protocol::packets::apply_options::ApplyOptionsLayout1;
    use qexed_protocol::packets::key::{KeyLayout1, KeyLayout6};
    use qexed_protocol::packets::login_finished::LoginFinishedLayout6;
    use qexed_protocol::packets::options_applied::OptionsAppliedLayout1;
    use qexed_protocol::packets::setup_compression::SetupCompressionLayout1;

    let protocol = client.protocol;

    // key CB（明文）
    let frame = client.recv("minecraft:key", Stage::Login, Direction::Clientbound).await;
    let key_req: KeyLayout1 = decode(&frame);
    assert_eq!(key_req.server_name, "server", "protocol {protocol}: 26.4 server_name");
    assert_eq!(
        key_req.should_authenticate, expected_online,
        "protocol {protocol}: 26.4 should_authenticate"
    );
    assert!(!key_req.public_key.0.is_empty(), "protocol {protocol}: server X25519 public key must not be empty");

    let key_pair = SessionKeyPair::generate().expect("client X25519 keypair");
    let derived = derive_client_session(
        &key_pair,
        &key_req.server_name,
        username,
        &key_req.public_key.0,
        protocol,
        key_req.salt,
        key_req.should_authenticate,
    )
    .expect("derive_client_session");

    // key SB（明文）：client_key + integrity signature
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

    // apply_options（明文）
    let frame = client.recv("minecraft:apply_options", Stage::Login, Direction::Clientbound).await;
    let apply: ApplyOptionsLayout1 = decode(&frame);
    assert_eq!(apply.options, 1, "protocol {protocol}: apply_options must be ENCRYPTION(1)");

    // options_applied（明文）→ 客户端启用方向加密（outbound=C2S, inbound=S2C）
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
        .expect("client enable directional encryption");

    let compression_enabled = threshold >= 0;
    if compression_enabled {
        // setup_compression：加密、未压缩；只宣告阈值。
        let frame = client
            .recv("minecraft:setup_compression", Stage::Login, Direction::Clientbound)
            .await;
        let pkt: SetupCompressionLayout1 = decode(&frame);
        assert_eq!(pkt.threshold.0, threshold, "protocol {protocol}: setup_compression threshold");
    }

    // login_finished（加密、未压缩）
    let frame = client
        .recv("minecraft:login_finished", Stage::Login, Direction::Clientbound)
        .await;
    let finished: LoginFinishedLayout6 = decode(&frame);
    assert_eq!(
        finished.game_profile, *expected_profile,
        "protocol {protocol}: 26.4 login_finished profile"
    );
    assert_ne!(finished.session_id, Uuid::nil(), "protocol {protocol}: session_id must be set");
    assert_eq!(finished.session_id.get_version_num(), 4, "protocol {protocol}: session_id should be v4");
    assert_eq!(
        finished.options,
        if compression_enabled { 2 } else { 0 },
        "protocol {protocol}: login_finished options"
    );

    // login_acknowledged（加密、未压缩），之后客户端才启用压缩
    send_login_acknowledged(client).await;
    if compression_enabled {
        client.state.set_compression_threshold(threshold);
    }

    Client26_4Outcome {
        derived,
        session_id: finished.session_id,
        options: finished.options,
        server_public_key: key_req.public_key.0,
        salt: key_req.salt,
    }
}

/// 读取 26.4 `key` CB 并断言 `should_authenticate`，返回 (server_pub_der, salt)。
pub async fn recv_key_request_26_4(client: &mut Client, expected_online: bool) -> (Vec<u8>, i64) {
    use qexed_protocol::packets::key::KeyLayout1;

    let protocol = client.protocol;
    let frame = client.recv("minecraft:key", Stage::Login, Direction::Clientbound).await;
    let key_req: KeyLayout1 = decode(&frame);
    assert_eq!(key_req.server_name, "server", "protocol {protocol}: 26.4 server_name");
    assert_eq!(
        key_req.should_authenticate, expected_online,
        "protocol {protocol}: 26.4 should_authenticate"
    );
    assert!(!key_req.public_key.0.is_empty(), "protocol {protocol}: server X25519 public key");
    (key_req.public_key.0, key_req.salt)
}

// ─────────────────────────── 全流程驱动 ───────────────────────────

/// 离线模式全协议流程（online_mode=false）。
pub async fn run_offline_protocol(
    addr: SocketAddr,
    protocol: i32,
    settings: &ServerSettings,
    next_state: i32,
) {
    let mut client = Client::connect(addr, protocol).await;
    send_handshake(&mut client, next_state).await;
    send_hello(&mut client, TEST_USERNAME).await;

    let threshold = settings.compression_threshold;
    let expected_profile = offline_profile(TEST_USERNAME);

    if protocol == 340 || LEGACY_PLAY_PROTOCOLS.contains(&protocol) {
        // 无 Configuration / 无 login_acknowledged：LoginFinished(Layout1/2/3) → 转译链进 Play。
        // 4/5 的 login.clientbound 无 login_compression，不启用压缩；47+ 按阈值启用。
        if protocol >= 47 && threshold >= 0 {
            use qexed_protocol::packets::login_compression::LoginCompressionLayout1;
            let frame = client
                .recv("minecraft:login_compression", Stage::Login, Direction::Clientbound)
                .await;
            let pkt: LoginCompressionLayout1 = decode(&frame);
            assert_eq!(pkt.threshold.0, threshold, "protocol {protocol}: login_compression threshold");
            client.state.set_compression_threshold(threshold);
        }
        let frame = client
            .recv("minecraft:login_finished", Stage::Login, Direction::Clientbound)
            .await;
        let profile = decode_login_finished_direct_play(protocol, &frame);
        assert_eq!(profile, expected_profile, "protocol {protocol}: offline profile");
        if protocol == 340 {
            complete_play_340(&mut client, settings.max_players).await;
        } else {
            complete_play_legacy(&mut client, settings.max_players).await;
        }
        return;
    }

    if protocol <= 777 {
        if threshold >= 0 {
            use qexed_protocol::packets::login_compression::LoginCompressionLayout1;
            let frame = client
                .recv("minecraft:login_compression", Stage::Login, Direction::Clientbound)
                .await;
            let pkt: LoginCompressionLayout1 = decode(&frame);
            assert_eq!(pkt.threshold.0, threshold, "protocol {protocol}: login_compression threshold");
            client.state.set_compression_threshold(threshold);
        }
        let frame = client
            .recv("minecraft:login_finished", Stage::Login, Direction::Clientbound)
            .await;
        let profile = decode_login_finished_legacy(protocol, &frame);
        assert_eq!(profile, expected_profile, "protocol {protocol}: offline profile");
        send_login_acknowledged(&mut client).await;
        if (764..=777).contains(&protocol) {
            complete_configuration_and_enter_play_legacy(&mut client, protocol).await;
            return;
        }
        let frame = client
            .recv("minecraft:disconnect", Stage::Configuration, Direction::Clientbound)
            .await;
        assert_config_disconnect(&frame, protocol, &settings.kick_message);
        client.expect_closed().await;
        return;
    }

    // 778/779：26.4 新流程 → 779 基准配置 → Play
    let outcome = client_26_4_login(&mut client, TEST_USERNAME, settings.online_mode, threshold, &expected_profile).await;
    complete_configuration_and_enter_play(&mut client).await;
    assert_eq!(outcome.options, if threshold >= 0 { 2 } else { 0 });
}

/// 在线模式（Mock 校验通过）全协议流程（online_mode=true）。
pub async fn run_online_protocol(
    addr: SocketAddr,
    protocol: i32,
    settings: &ServerSettings,
    verifier: &MockVerifier,
) {
    let mut client = Client::connect(addr, protocol).await;
    send_handshake(&mut client, 2).await;
    send_hello(&mut client, TEST_USERNAME).await;

    let threshold = settings.compression_threshold;
    let expected_profile = offline_profile(TEST_USERNAME);
    let secret = [0x5A_u8; 16];

    if protocol == 340 || LEGACY_PLAY_PROTOCOLS.contains(&protocol) {
        let public_key_der = client_old_online_auth(&mut client, &secret).await;
        let expected_hash = minecraft_server_hash("", &secret, &public_key_der);
        if protocol >= 47 && threshold >= 0 {
            use qexed_protocol::packets::login_compression::LoginCompressionLayout1;
            let frame = client
                .recv("minecraft:login_compression", Stage::Login, Direction::Clientbound)
                .await;
            let pkt: LoginCompressionLayout1 = decode(&frame);
            assert_eq!(pkt.threshold.0, threshold, "protocol {protocol}: login_compression threshold");
            client.state.set_compression_threshold(threshold);
        }
        let frame = client
            .recv("minecraft:login_finished", Stage::Login, Direction::Clientbound)
            .await;
        let profile = decode_login_finished_direct_play(protocol, &frame);
        assert_eq!(profile, expected_profile, "protocol {protocol}: online profile");
        verifier.assert_called_with(protocol, TEST_USERNAME, &expected_hash);
        if protocol == 340 {
            complete_play_340(&mut client, settings.max_players).await;
        } else {
            complete_play_legacy(&mut client, settings.max_players).await;
        }
        return;
    }

    if protocol <= 777 {
        let public_key_der = client_old_online_auth(&mut client, &secret).await;
        let expected_hash = minecraft_server_hash("", &secret, &public_key_der);
        verifier.assert_called_with(protocol, TEST_USERNAME, &expected_hash);

        if threshold >= 0 {
            use qexed_protocol::packets::login_compression::LoginCompressionLayout1;
            let frame = client
                .recv("minecraft:login_compression", Stage::Login, Direction::Clientbound)
                .await;
            let pkt: LoginCompressionLayout1 = decode(&frame);
            assert_eq!(pkt.threshold.0, threshold, "protocol {protocol}: login_compression threshold");
            client.state.set_compression_threshold(threshold);
        }
        let frame = client
            .recv("minecraft:login_finished", Stage::Login, Direction::Clientbound)
            .await;
        let profile = decode_login_finished_legacy(protocol, &frame);
        assert_eq!(profile, expected_profile, "protocol {protocol}: online profile");
        send_login_acknowledged(&mut client).await;
        if (764..=777).contains(&protocol) {
            complete_configuration_and_enter_play_legacy(&mut client, protocol).await;
            return;
        }
        let frame = client
            .recv("minecraft:disconnect", Stage::Configuration, Direction::Clientbound)
            .await;
        assert_config_disconnect(&frame, protocol, &settings.kick_message);
        client.expect_closed().await;
        return;
    }

    // 778/779：26.4 新流程（在线）
    let outcome = client_26_4_login(&mut client, TEST_USERNAME, settings.online_mode, threshold, &expected_profile).await;
    assert_eq!(
        outcome.derived.authentication_digest.len(),
        40,
        "protocol {protocol}: authentication_digest length"
    );
    verifier.assert_called_with(protocol, TEST_USERNAME, &outcome.derived.authentication_digest);
    complete_configuration_and_enter_play(&mut client).await;
}

/// 在线模式认证失败（Mock 返回错误）全协议流程（online_mode=true）。
///
/// - 旧流程（4..=777）：RSA 成功后启用加密，认证失败时服务器以**加密**发 login_disconnect；
/// - 26.4（778/779）：认证发生在启用加密之前，服务器以**明文**发 login_disconnect。
pub async fn run_auth_failure_protocol(
    addr: SocketAddr,
    protocol: i32,
    _settings: &ServerSettings,
    verifier: &MockVerifier,
) {
    let mut client = Client::connect(addr, protocol).await;
    let calls_before = verifier.calls();
    send_handshake(&mut client, 2).await;
    send_hello(&mut client, TEST_USERNAME).await;

    if protocol <= 777 {
        // 旧 RSA 流程（4..=777），客户端启用加密以读取加密的断开包。
        let secret = [0x33_u8; 16];
        let _pub = client_old_online_auth(&mut client, &secret).await;
        let frame = client
            .recv("minecraft:login_disconnect", Stage::Login, Direction::Clientbound)
            .await;
        let text = decode_login_disconnect(&frame, protocol);
        assert!(
            text.contains("authentication failed"),
            "protocol {protocol}: expected auth failure disconnect, got {text:?}"
        );
        client.expect_closed().await;
    } else {
        // 778/779：收到 key CB → 发 key SB（签名合法）→ 认证失败必须在加密启用前明文断开。
        let (server_pub, salt) = recv_key_request_26_4(&mut client, true).await;
        let key_pair = SessionKeyPair::generate().expect("client X25519 keypair");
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
                qexed_protocol::packets::key::KeyLayout6 {
                    client_key: ByteArray(key_pair.public_key_der().to_vec()),
                    signature: derived.integrity_digest,
                },
            )
            .await;
        // 客户端加密尚未启用：按明文读取 login_disconnect。
        let frame = client
            .recv("minecraft:login_disconnect", Stage::Login, Direction::Clientbound)
            .await;
        let text = decode_login_disconnect(&frame, protocol);
        assert!(
            text.contains("authentication failed"),
            "protocol {protocol}: expected plaintext auth failure disconnect, got {text:?}"
        );
        client.expect_closed().await;
    }

    assert!(
        verifier.calls() > calls_before,
        "protocol {protocol}: mock verifier should have been called"
    );
}

// ─────────────────────────── 340（1.12.2）经 ProtocolStep340 进 Play ───────────────────────────

/// 读取 340 Play 帧并剥离 VarInt ID，返回帧体。
async fn recv_play_body_340(client: &mut Client, name: &str) -> Vec<u8> {
    let frame = client
        .recv(name, Stage::Play, Direction::Clientbound)
        .await;
    let (_, body) = split_id(&frame);
    body.to_vec()
}

/// 断言 340 客户端收到 779 基准初始序列经 `ProtocolStep340` 投影后的全部 13 帧。
///
/// 覆盖 Join Game CB 35 20B、Player Position CB 47 34B、空区块 CB 32 82704B 与
/// 其余 10 个最小可玩帧；不在此处等待空闲超时，调用方据此确认连接保持无 disconnect。
pub async fn complete_play_340(client: &mut Client, max_players: u32) {
    assert_eq!(client.protocol, 340);

    // 1) Join Game：20B，levelType="default"（≤16 字符），difficulty=2
    let body = recv_play_body_340(client, "minecraft:login").await;
    let expected_login = vec![
        0x00, 0x00, 0x00, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x02,
        max_players.clamp(0, 255) as u8,
        0x07, b'd', b'e', b'f', b'a', b'u', b'l', b't', 0x00,
    ];
    assert_eq!(body.len(), 20, "340 Join Game must be 20B");
    assert_eq!(body, expected_login, "340 Join Game golden");

    // 2) Player Position：34B，y=64，flags=0，teleportId=1（关闭 GuiDownloadTerrain）
    let body = recv_play_body_340(client, "minecraft:player_position").await;
    assert_eq!(body.len(), 34, "340 Player Position must be 34B");
    assert_eq!(&body[0..8], &[0; 8], "340 pos x");
    assert_eq!(&body[8..16], &64.0_f64.to_bits().to_be_bytes(), "340 pos y");
    assert_eq!(&body[16..24], &[0; 8], "340 pos z");
    assert_eq!(&body[24..32], &[0; 8], "340 pos yaw/pitch");
    assert_eq!(&body[32..33], &[0], "340 pos flags");
    assert_eq!(&body[33..34], &[1], "340 pos teleportId");

    // 3) 空区块：82704B，bitMap=0xFFFF，chunkData=82688B，blockEntities=0
    let body = recv_play_body_340(client, "minecraft:level_chunk_with_light").await;
    assert_eq!(body.len(), 82_704, "340 chunk payload length");
    assert_eq!(&body[0..8], &[0; 8], "340 chunk x/z");
    assert_eq!(body[8], 1, "340 chunk groundUp");
    let mut cursor = 9;
    assert_eq!(read_varint(&body, &mut cursor), 0xFFFF, "340 chunk bitMap");
    assert_eq!(read_varint(&body, &mut cursor), 82_688, "340 chunkData length");
    assert!(body[cursor..cursor + 4096].iter().all(|&b| b == 0));
    assert!(body[cursor + 4096..cursor + 5120]
        .iter()
        .all(|&b| b == 0xFF));
    assert_eq!(body[82_703], 0, "340 chunk blockEntities count");

    // 4) set_default_spawn_position：8B，location=(0,64,0)
    let body = recv_play_body_340(client, "minecraft:set_default_spawn_position").await;
    assert_eq!(body, 64_i64.to_be_bytes(), "340 default spawn");

    // 5..13) 其余 9 帧精确 golden
    for (name, expected) in [
        ("minecraft:player_abilities", &[0, 0x3d, 0x4c, 0xcc, 0xcd, 0x3d, 0xcc, 0xcc, 0xcd][..]),
        ("minecraft:set_health", &[0x41, 0xa0, 0, 0, 20, 0x40, 0xa0, 0, 0][..]),
        ("minecraft:set_held_slot", &[0][..]),
        ("minecraft:custom_payload", &[8, b'M', b'C', b'|', b'B', b'r', b'a', b'n', b'd', 5, b'q', b'e', b'x', b'e', b'd'][..]),
        ("minecraft:keep_alive", &[0_u8; 8][..]),
        ("minecraft:entity_event", &[0, 0, 0, 1, 0x1c][..]),
        ("minecraft:container_set_content", &[0, 0, 0][..]),
        ("minecraft:player_info_update", &[0, 0][..]),
        ("minecraft:game_event", &[3, 0x3f, 0x80, 0, 0][..]),
    ] {
        let body = recv_play_body_340(client, name).await;
        assert_eq!(body.as_slice(), expected, "340 golden mismatch for {name}");
    }
}

// ─────────────────────────── G1..G13 经 ProtocolStepLegacyPlay 进 Play ───────────────────────────

/// 独立字面量：1.16+ `dimensionCodec` 798B NBT（notes-legacy-layouts.md §2.3）。
const CODEC_HEX: &str = concat!(
    "0a00000a00186d696e6563726166743a64696d656e73696f6e5f747970650800047479706500186d696e656372616674",
    "3a64696d656e73696f6e5f7479706509000576616c75650a000000010800046e616d6500136d696e6563726166743a6f",
    "766572776f726c640300026964000000000a0007656c656d656e7401000b7069676c696e5f73616665000100076e6174",
    "7572616c0105000d616d6269656e745f6c696768740000000008000a696e66696e696275726e001e6d696e6563726166",
    "743a696e66696e696275726e5f6f766572776f726c640100147265737061776e5f616e63686f725f776f726b73000100",
    "0c6861735f736b796c69676874010100096265645f776f726b73010800076566666563747300136d696e656372616674",
    "3a6f766572776f726c640100096861735f72616964730103000e6c6f676963616c5f6865696768740000010006001063",
    "6f6f7264696e6174655f7363616c653ff0000000000000010009756c7472617761726d0001000b6861735f6365696c69",
    "6e67000000000a00186d696e6563726166743a776f726c6467656e2f62696f6d650800047479706500186d696e656372",
    "6166743a776f726c6467656e2f62696f6d6509000576616c75650a000000010800046e616d6500106d696e6563726166",
    "743a706c61696e730300026964000000000a0007656c656d656e7408000d70726563697069746174696f6e0004726169",
    "6e0a000765666665637473030009736b795f636f6c6f720078a7ff03000f77617465725f666f675f636f6c6f72000505",
    "33030009666f675f636f6c6f7200c0d8ff03000b77617465725f636f6c6f72003f76e40a000a6d6f6f645f736f756e64",
    "03000a7469636b5f64656c6179000017700600066f66667365744000000000000000080005736f756e6400166d696e65",
    "63726166743a616d6269656e742e63617665030013626c6f636b5f7365617263685f657874656e740000000800000500",
    "0564657074683e00000005000b74656d70657261747572653f4ccccd0500057363616c653d4ccccd050008646f776e66",
    "616c6c3ecccccd08000863617465676f72790006706c61696e7300000000",
);

/// 独立字面量：1.16.2+ `dimension` 268B NBT（notes-legacy-layouts.md §2.3）。
const DIM_HEX: &str = concat!(
    "0a000001000b7069676c696e5f73616665000100076e61747572616c0105000d616d6269656e745f6c69676874000000",
    "0008000a696e66696e696275726e001e6d696e6563726166743a696e66696e696275726e5f6f766572776f726c640100",
    "147265737061776e5f616e63686f725f776f726b730001000c6861735f736b796c69676874010100096265645f776f72",
    "6b73010800076566666563747300136d696e6563726166743a6f766572776f726c640100096861735f72616964730103",
    "000e6c6f676963616c5f68656967687400000100060010636f6f7264696e6174655f7363616c653ff000000000000001",
    "0009756c7472617761726d0001000b6861735f6365696c696e670000",
);

/// ??????1.18+ `dimensionCodec` 824B NBT??? min_y/height?infiniburn ? # ????
/// 1.17 (755/756) dimensionCodec 823 B and dimension 293 B.
const CODEC_117_HEX: &str = concat!(
    "0a00000a00186d696e6563726166743a64696d656e73696f6e5f747970650800047479706500186d696e6563726166743a64",
    "696d656e73696f6e5f7479706509000576616c75650a000000010800046e616d6500136d696e6563726166743a6f76657277",
    "6f726c640300026964000000000a0007656c656d656e7401000b7069676c696e5f73616665000100076e61747572616c0105",
    "000d616d6269656e745f6c696768740000000008000a696e66696e696275726e001e6d696e6563726166743a696e66696e69",
    "6275726e5f6f766572776f726c640100147265737061776e5f616e63686f725f776f726b730001000c6861735f736b796c69",
    "676874010100096265645f776f726b73010800076566666563747300136d696e6563726166743a6f766572776f726c640100",
    "096861735f7261696473010300056d696e5f79000000000300066865696768740000010003000e6c6f676963616c5f686569",
    "67687400000100060010636f6f7264696e6174655f7363616c653ff0000000000000010009756c7472617761726d0001000b",
    "6861735f6365696c696e67000000000a00186d696e6563726166743a776f726c6467656e2f62696f6d650800047479706500",
    "186d696e6563726166743a776f726c6467656e2f62696f6d6509000576616c75650a000000010800046e616d6500106d696e",
    "6563726166743a706c61696e730300026964000000000a0007656c656d656e7408000d70726563697069746174696f6e0004",
    "7261696e0a000765666665637473030009736b795f636f6c6f720078a7ff03000f77617465725f666f675f636f6c6f720005",
    "0533030009666f675f636f6c6f7200c0d8ff03000b77617465725f636f6c6f72003f76e40a000a6d6f6f645f736f756e6403",
    "000a7469636b5f64656c6179000017700600066f66667365744000000000000000080005736f756e6400166d696e65637261",
    "66743a616d6269656e742e63617665030013626c6f636b5f7365617263685f657874656e7400000008000005000564657074",
    "683e00000005000b74656d70657261747572653f4ccccd0500057363616c653d4ccccd050008646f776e66616c6c3ecccccd",
    "08000863617465676f72790006706c61696e7300000000",
);

const DIM_117_HEX: &str = concat!(
    "0a000001000b7069676c696e5f73616665000100076e61747572616c0105000d616d6269656e745f6c696768740000000008",
    "000a696e66696e696275726e001e6d696e6563726166743a696e66696e696275726e5f6f766572776f726c64010014726573",
    "7061776e5f616e63686f725f776f726b730001000c6861735f736b796c69676874010100096265645f776f726b7301080007",
    "6566666563747300136d696e6563726166743a6f766572776f726c640100096861735f7261696473010300056d696e5f7900",
    "0000000300066865696768740000010003000e6c6f676963616c5f68656967687400000100060010636f6f7264696e617465",
    "5f7363616c653ff0000000000000010009756c7472617761726d0001000b6861735f6365696c696e670000",
);

const CODEC_118_HEX: &str = concat!(
    "0a00000a00186d696e6563726166743a64696d656e73696f6e5f747970650800047479706500186d696e6563726166743a64",
    "696d656e73696f6e5f7479706509000576616c75650a000000010800046e616d6500136d696e6563726166743a6f76657277",
    "6f726c640300026964000000000a0007656c656d656e7401000b7069676c696e5f73616665000100076e61747572616c0105",
    "000d616d6269656e745f6c696768740000000008000a696e66696e696275726e001f236d696e6563726166743a696e66696e",
    "696275726e5f6f766572776f726c640100147265737061776e5f616e63686f725f776f726b730001000c6861735f736b796c",
    "69676874010100096265645f776f726b73010800076566666563747300136d696e6563726166743a6f766572776f726c6401",
    "00096861735f7261696473010300056d696e5f79ffffffc00300066865696768740000018003000e6c6f676963616c5f6865",
    "6967687400000180060010636f6f7264696e6174655f7363616c653ff0000000000000010009756c7472617761726d000100",
    "0b6861735f6365696c696e67000000000a00186d696e6563726166743a776f726c6467656e2f62696f6d6508000474797065",
    "00186d696e6563726166743a776f726c6467656e2f62696f6d6509000576616c75650a000000010800046e616d6500106d69",
    "6e6563726166743a706c61696e730300026964000000000a0007656c656d656e7408000d70726563697069746174696f6e00",
    "047261696e0a000765666665637473030009736b795f636f6c6f720078a7ff03000f77617465725f666f675f636f6c6f7200",
    "050533030009666f675f636f6c6f7200c0d8ff03000b77617465725f636f6c6f72003f76e40a000a6d6f6f645f736f756e64",
    "03000a7469636b5f64656c6179000017700600066f66667365744000000000000000080005736f756e6400166d696e656372",
    "6166743a616d6269656e742e63617665030013626c6f636b5f7365617263685f657874656e74000000080000050005646570",
    "74683e00000005000b74656d70657261747572653f4ccccd0500057363616c653d4ccccd050008646f776e66616c6c3ecccc",
    "cd08000863617465676f72790006706c61696e7300000000",
);

/// ??????1.18+ `dimension` 294B NBT?
const DIM_118_HEX: &str = concat!(
    "0a000001000b7069676c696e5f73616665000100076e61747572616c0105000d616d6269656e745f6c696768740000000008",
    "000a696e66696e696275726e001f236d696e6563726166743a696e66696e696275726e5f6f766572776f726c640100147265",
    "737061776e5f616e63686f725f776f726b730001000c6861735f736b796c69676874010100096265645f776f726b73010800",
    "076566666563747300136d696e6563726166743a6f766572776f726c640100096861735f7261696473010300056d696e5f79",
    "ffffffc00300066865696768740000018003000e6c6f676963616c5f68656967687400000180060010636f6f7264696e6174",
    "655f7363616c653ff0000000000000010009756c7472617761726d0001000b6861735f6365696c696e670000",
);

fn hex_bytes(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn hex_concat(parts: &[&str]) -> Vec<u8> {
    parts.iter().flat_map(|s| hex_bytes(s)).collect()
}

fn codec_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// 按 md 字段独立构造 G1..G13 Join Game 期望载荷（与被测实现无关）。
pub fn expected_legacy_play_login_g1_g13(protocol: i32, max_players: u32) -> Vec<u8> {
    let mp = max_players.clamp(0, 255) as u8;
    let default_str = "0764656661756c74"; // VarInt 7 + "default"
    let world_names = "01136d696e6563726166743a6f766572776f726c64";
    let hashed_seed = "0000000000000000";
    match protocol {
        // G1 (4/5)：16B（entityId=1, gameMode=1, dimension=0:i8, difficulty=2, maxPlayers, levelType）
        4 | 5 => hex_concat(&[
            "00000001010002", &format!("{mp:02x}"), default_str,
        ]),
        // G2 (47)：G1 + reducedDebugInfo:bool=0（17B）
        47 => hex_concat(&[
            "00000001010002", &format!("{mp:02x}"), default_str, "00",
        ]),
        107 => hex_concat(&[
            "00000001010002", &format!("{mp:02x}"), default_str, "00",
        ]),
        108..=404 => hex_concat(&[
            "00000001010000000002", &format!("{mp:02x}"), default_str, "00",
        ]),
        477..=498 => hex_concat(&[
            "000000010100000000", &format!("{mp:02x}"), default_str, "0a00",
        ]),
        573..=578 => hex_concat(&[
            "000000010100000000", hashed_seed,
            &format!("{mp:02x}"), default_str, "0a0001",
        ]),
        735 | 736 => hex_concat(&[
            "000000010100", world_names, &codec_hex(include_bytes!("../../../qexed_translate/assets/codec/1.16.nbt")),
            "136d696e6563726166743a6f766572776f726c64", default_str,
            hashed_seed, &format!("{mp:02x}0a00010000"),
        ]),
        // G8/G9：previousGameMode(u8/i8=0) 字节均为 00
        751..=754 => hex_concat(&[
            "00000001000100", world_names, CODEC_HEX, DIM_HEX, default_str,
            hashed_seed, &format!("{mp:02x}0a00010000"),
        ]),
        755 | 756 => hex_concat(&[
            "00000001000100", world_names, CODEC_117_HEX, DIM_117_HEX, default_str,
            hashed_seed, &format!("{mp:02x}0a00010000"),
        ]),
        757 => hex_concat(&[
            "00000001000100", world_names,
            &codec_hex(include_bytes!("../../../qexed_translate/assets/codec/1.18.nbt")),
            &codec_hex(include_bytes!("../../../qexed_translate/assets/codec/1.18.dim.nbt")),
            default_str, hashed_seed, &format!("{mp:02x}0a0a00010000"),
        ]),
        758 => hex_concat(&[
            "00000001000100", world_names, CODEC_118_HEX, DIM_118_HEX, default_str,
            hashed_seed, &format!("{mp:02x}0a0a00010000"),
        ]),
        759 => hex_concat(&[
            "00000001000100", world_names,
            &codec_hex(include_bytes!("../../../qexed_translate/assets/codec/1.19.nbt")),
            default_str, default_str, hashed_seed, &format!("{mp:02x}0a0a0001000000"),
        ]),
        760 => hex_concat(&[
            "00000001000100", world_names,
            &codec_hex(include_bytes!("../../../qexed_translate/assets/codec/1.19.1.nbt")),
            default_str, default_str, hashed_seed, &format!("{mp:02x}0a0a0001000000"),
        ]),
        761 => hex_concat(&[
            "00000001000100", world_names,
            &codec_hex(include_bytes!("../../../qexed_translate/assets/codec/1.19.2.nbt")),
            default_str, default_str, hashed_seed, &format!("{mp:02x}0a0a0001000000"),
        ]),
        762 => hex_concat(&[
            "00000001000100", world_names,
            &codec_hex(include_bytes!("../../../qexed_translate/assets/codec/1.19.4.nbt")),
            default_str, default_str, hashed_seed, &format!("{mp:02x}0a0a0001000000"),
        ]),
        763 => hex_concat(&[
            "00000001000100", world_names,
            &codec_hex(include_bytes!("../../../qexed_translate/assets/codec/1.20.1.nbt")),
            default_str, default_str, hashed_seed, &format!("{mp:02x}0a0a000100000000"),
        ]),
        other => panic!("expected_legacy_play_login: unsupported protocol {other}"),
    }
}

/// 断言 G1..G13 客户端收到 2 帧精确投影
/// （Join Game + Player Position 33B/34B/35B），无 ack、连接保持。
pub async fn complete_play_legacy(client: &mut Client, max_players: u32) {
    assert!(LEGACY_PLAY_PROTOCOLS.contains(&client.protocol));
    let protocol = client.protocol;

    // 1) Join Game：按 G1..G13 精确 golden，levelType/worldType/worldName 固定 "default"
    let frame = client
        .recv("minecraft:login", Stage::Play, Direction::Clientbound)
        .await;
    let (_, body) = split_id(&frame);
    let expected_login = expected_legacy_play_login_g1_g13(protocol, max_players);
    assert_eq!(body, expected_login.as_slice(), "protocol {protocol} Join Game golden");

    // 2) Player Position：33B（G1/G2，末字节 onGround/flags）、34B（G3..G8、G12、G13）
    //    或 35B（G9..G11，末尾 dismountVehicle=0）
    let frame = client
        .recv("minecraft:player_position", Stage::Play, Direction::Clientbound)
        .await;
    let (_, body) = split_id(&frame);
    let want_pos = if (4..=47).contains(&protocol) {
        33
    } else if (755..=761).contains(&protocol) {
        35
    } else {
        34
    };
    assert_eq!(body.len(), want_pos, "protocol {protocol} Player Position must be {want_pos}B");
    assert_eq!(&body[0..8], &[0; 8], "protocol {protocol} pos x");
    assert_eq!(&body[8..16], &64.0_f64.to_bits().to_be_bytes(), "protocol {protocol} pos y");
    assert_eq!(&body[16..24], &[0; 8], "protocol {protocol} pos z");
    assert_eq!(&body[24..32], &[0; 8], "protocol {protocol} pos yaw/pitch");
    assert_eq!(&body[32..33], &[0], "protocol {protocol} pos onGround/flags");
    if want_pos >= 34 {
        assert_eq!(&body[33..34], &[1], "protocol {protocol} pos teleportId");
    }
    if want_pos == 35 {
        assert_eq!(body[34], 0, "protocol {protocol} pos dismountVehicle");
    }

    // 3) 无后续帧、连接保持（超时而非 EOF/disconnect）
    match tokio::time::timeout(Duration::from_millis(60), client.packets.read_packet()).await {
        Err(_) => {}
        Ok(Ok(None)) | Ok(Err(_)) => panic!("protocol {protocol}: connection closed prematurely"),
        Ok(Ok(Some(frame))) => panic!("protocol {protocol}: unexpected extra frame {frame:?}"),
    }
}

// ─────────────────────────── 779 基准 Configuration → Play 驱动 ───────────────────────────

fn read_varint(payload: &[u8], cursor: &mut usize) -> i32 {
    let mut value = 0_i32;
    for position in 0..5 {
        let byte = payload[*cursor];
        *cursor += 1;
        value |= ((byte & 0x7f) as i32) << (7 * position);
        if byte & 0x80 == 0 {
            return value;
        }
    }
    panic!("malformed VarInt in configuration payload");
}

fn read_string(payload: &[u8], cursor: &mut usize) -> String {
    let len = read_varint(payload, cursor) as usize;
    let text = String::from_utf8(payload[*cursor..*cursor + len].to_vec()).expect("valid UTF-8");
    *cursor += len;
    text
}

fn read_bool(payload: &[u8], cursor: &mut usize) -> bool {
    let byte = payload[*cursor];
    *cursor += 1;
    assert!(byte <= 1, "invalid bool byte {byte:#x} at {}", *cursor - 1);
    byte == 1
}

/// 按 26.4.1 `ClientboundLoginPacket.STREAM_CODEC` 与 `CommonPlayerSpawnInfo.STREAM_CODEC`
/// 逐字段解码 Play login 负载，断言恰好消费完所有字节（余 0）。
fn assert_26_4_1_play_login(body: &[u8], expected_max_players: i32) {
    assert_eq!(body.len(), 61, "26.4.1 Play login payload must be 61 bytes");
    let mut cur = 0;
    assert_eq!(
        i32::from_be_bytes(body[cur..cur + 4].try_into().unwrap()),
        1,
        "playerId"
    );
    cur += 4;
    assert!(!read_bool(body, &mut cur), "hardcore");
    assert_eq!(read_varint(body, &mut cur), 1, "levels count");
    assert_eq!(read_string(body, &mut cur), "minecraft:overworld", "levels[0]");
    assert_eq!(read_varint(body, &mut cur), expected_max_players, "maxPlayers");
    assert_eq!(read_varint(body, &mut cur), 10, "chunkRadius");
    assert_eq!(read_varint(body, &mut cur), 10, "simulationDistance");
    assert!(!read_bool(body, &mut cur), "reducedDebugInfo");
    assert!(read_bool(body, &mut cur), "showDeathScreen");
    assert!(!read_bool(body, &mut cur), "doLimitedCrafting");
    // CommonPlayerSpawnInfo.STREAM_CODEC
    assert_eq!(read_varint(body, &mut cur), 0, "dimensionType");
    assert_eq!(read_string(body, &mut cur), "minecraft:overworld", "dimension");
    assert_eq!(read_varint(body, &mut cur), 1, "gameType");
    assert_eq!(read_varint(body, &mut cur), 0, "previousGameType");
    assert!(!read_bool(body, &mut cur), "isFlat");
    assert!(!read_bool(body, &mut cur), "lastDeathLocation");
    assert_eq!(read_varint(body, &mut cur), 0, "portalCooldown");
    assert_eq!(read_varint(body, &mut cur), 63, "seaLevel");
    assert!(read_bool(body, &mut cur), "onlineMode");
    assert!(!read_bool(body, &mut cur), "enforcesSecureChat");
    assert_eq!(cur, body.len(), "26.4.1 Play login must consume all bytes");
}

/// 客户端按 779 基准配置序列驱动：读 brand/features/select_known_packs → 回 core →
/// 读 34 个 registry_data 与 update_tags → 回 finish_configuration（夹带 mod_list）→
/// 断言收到 Play 第一包且连接保持。
pub async fn complete_configuration_and_enter_play(client: &mut Client) {
    use qexed_packet::net_types::RestBuffer;
    use qexed_protocol::packets::custom_payload::{
        CustomPayloadConfigurationClientboundLayout1, CustomPayloadConfigurationServerboundLayout1,
    };

    use qexed_protocol::packets::finish_configuration::FinishConfigurationConfigurationServerboundLayout1;
    use qexed_protocol::packets::update_enabled_features::UpdateEnabledFeaturesConfigurationClientboundLayout1;

    let protocol = client.protocol;
    assert!(protocol == 778 || protocol == 779, "expected 778/779, got {protocol}");

    // 1) brand
    let frame = client
        .recv("minecraft:custom_payload", Stage::Configuration, Direction::Clientbound)
        .await;
    let brand: CustomPayloadConfigurationClientboundLayout1 = decode(&frame);
    assert_eq!(brand.channel, "minecraft:brand", "protocol {protocol}");
    assert_eq!(brand.data.0, b"\x05qexed", "protocol {protocol}: brand payload");

    // 2) update_enabled_features
    let frame = client
        .recv("minecraft:update_enabled_features", Stage::Configuration, Direction::Clientbound)
        .await;
    let features: UpdateEnabledFeaturesConfigurationClientboundLayout1 = decode(&frame);
    assert_eq!(features.features, ["minecraft:vanilla"], "protocol {protocol}");

    // 3) select_known_packs（服务端声明）
    let frame = client
        .recv("minecraft:select_known_packs", Stage::Configuration, Direction::Clientbound)
        .await;
    let payload = split_id(&frame).1;
    let mut cursor = 0;
    let count = read_varint(payload, &mut cursor);
    assert_eq!(count, 1, "protocol {protocol}");
    assert_eq!(read_string(payload, &mut cursor), "minecraft");
    assert_eq!(read_string(payload, &mut cursor), "core");
    assert_eq!(read_string(payload, &mut cursor), "26.4.1");
    assert_eq!(cursor, payload.len());

    // 4) 客户端回 select_known_packs(minecraft:core/26.4.1)
    let mut known = Vec::new();
    known.push(1);
    for text in ["minecraft", "core", "26.4.1"] {
        known.push(text.len() as u8);
        known.extend_from_slice(text.as_bytes());
    }
    client
        .send(
            "minecraft:select_known_packs",
            Stage::Configuration,
            Direction::Serverbound,
            qexed_protocol::packets::select_known_packs::SelectKnownPacksConfigurationServerboundLayout1 {
                payload: RestBuffer(known),
            },
        )
        .await;

    // 5) 34 个 registry_data（与 data/779/registries.json 一致；core 路径只发 entry_id，bool=false）
    let mut registries = std::collections::BTreeMap::new();
    for _ in 0..34 {
        let frame = client
            .recv("minecraft:registry_data", Stage::Configuration, Direction::Clientbound)
            .await;
        let payload = split_id(&frame).1;
        let mut cursor = 0;
        let id = read_string(payload, &mut cursor);
        let entry_count = read_varint(payload, &mut cursor);
        assert!(entry_count > 0, "protocol {protocol}: {id} has no entries");
        let mut entries = Vec::new();
        for _ in 0..entry_count {
            let entry_id = read_string(payload, &mut cursor);
            let has_nbt = payload[cursor];
            cursor += 1;
            assert_eq!(has_nbt, 0, "protocol {protocol}: core path must omit NBT");
            entries.push(entry_id);
        }
        assert_eq!(cursor, payload.len(), "protocol {protocol}: {id} trailing bytes");
        assert!(registries.insert(id, entries).is_none(), "duplicate registry");
    }
    for required in [
        "minecraft:dimension_type",
        "minecraft:worldgen/biome",
        "minecraft:damage_type",
        "minecraft:chat_type",
        // 26.4 新增动态注册表（客户端 Item$Properties.initDefault 强依赖 dispense_behavior/default）
        "minecraft:block_sound_set",
        "minecraft:dispense_behavior",
        "minecraft:decorated_pot_pattern",
        "minecraft:block_transformer",
        "minecraft:sulfur_cube_archetype",
        "minecraft:worldgen/block_state_provider",
    ] {
        assert!(registries.contains_key(required), "protocol {protocol}: missing {required}");
        assert!(
            !registries[required].is_empty(),
            "protocol {protocol}: {required} has no entries"
        );
    }
    assert!(
        registries["minecraft:dispense_behavior"]
            .contains(&"minecraft:default".to_string()),
        "protocol {protocol}: dispense_behavior missing minecraft:default"
    );
    assert_eq!(registries["minecraft:block_sound_set"].len(), 138);

    // 6) update_tags（含 damage_type/is_fire、dialog 与 block_sound_set）
    let frame = client
        .recv("minecraft:update_tags", Stage::Configuration, Direction::Clientbound)
        .await;
    let payload = split_id(&frame).1;
    let mut cursor = 0;
    let group_count = read_varint(payload, &mut cursor);
    assert!(group_count > 0);
    let mut is_fire = None;
    let mut dialog_tags = std::collections::BTreeMap::new();
    let mut sound_tags = std::collections::BTreeMap::new();
    for _ in 0..group_count {
        let registry = read_string(payload, &mut cursor);
        let tag_count = read_varint(payload, &mut cursor);
        for _ in 0..tag_count {
            let tag_name = read_string(payload, &mut cursor);
            let ids = read_varint(payload, &mut cursor);
            let mut values = Vec::new();
            for _ in 0..ids {
                values.push(read_varint(payload, &mut cursor));
            }
            if registry == "minecraft:damage_type" && tag_name == "minecraft:is_fire" {
                is_fire = Some(values.clone());
            }
            if registry == "minecraft:dialog" {
                dialog_tags.insert(tag_name, values);
            } else if registry == "minecraft:block_sound_set" {
                sound_tags.insert(tag_name, values);
            }
        }
    }
    assert_eq!(cursor, payload.len());
    assert!(
        is_fire.as_ref().is_some_and(|v| !v.is_empty()),
        "protocol {protocol}: missing damage_type/is_fire tag"
    );
    for required in ["minecraft:pause_screen_additions", "minecraft:quick_actions"] {
        let ids = dialog_tags.get(required).unwrap_or_else(|| {
            panic!("protocol {protocol}: update_tags missing minecraft:dialog/{required}")
        });
        assert!(
            ids.iter().all(|&id| (0..3).contains(&id)),
            "protocol {protocol}: dialog tag {required} entries out of range: {ids:?}"
        );
    }
    let wood_ids = sound_tags.get("minecraft:sounds_wooden").unwrap_or_else(|| {
        panic!("protocol {protocol}: update_tags missing minecraft:block_sound_set/minecraft:sounds_wooden")
    });
    assert!(
        !wood_ids.is_empty()
            && wood_ids
                .iter()
                .all(|&id| (0..registries["minecraft:block_sound_set"].len() as i32).contains(&id)),
        "protocol {protocol}: block_sound_set sounds_wooden out of range: {wood_ids:?}"
    );

    // 7) finish_configuration + 客户端夹带 mod_list 旁路包再回 ack
    let _ = client
        .recv("minecraft:finish_configuration", Stage::Configuration, Direction::Clientbound)
        .await;
    client
        .send(
            "minecraft:custom_payload",
            Stage::Configuration,
            Direction::Serverbound,
            CustomPayloadConfigurationServerboundLayout1 {
                channel: "minecraft:mod_list".to_string(),
                data: RestBuffer(vec![0x00]),
            },
        )
        .await;
    client
        .send(
            "minecraft:finish_configuration",
            Stage::Configuration,
            Direction::Serverbound,
            FinishConfigurationConfigurationServerboundLayout1 {},
        )
        .await;

    // 8) Play 第一包：minecraft:login，连接保持（不读到 configuration disconnect）。
    let frame = client
        .recv("minecraft:login", Stage::Play, Direction::Clientbound)
        .await;
    let (_, body) = split_id(&frame);
    assert_26_4_1_play_login(body, 42);
}

fn write_varint_772(buf: &mut Vec<u8>, value: i32) {
    let mut v = value as u32;
    loop {
        let mut byte = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 {
            byte |= 0x80;
        }
        buf.push(byte);
        if v == 0 {
            break;
        }
    }
}

fn write_string_772(buf: &mut Vec<u8>, text: &str) {
    write_varint_772(buf, text.len() as i32);
    buf.extend_from_slice(text.as_bytes());
}

/// 独立字面量：764..=777 各协议 `select_known_packs` 的 `minecraft:core` 版本串。
/// 不调用被测的 `qexed_translate::pack_version_for_protocol`。
const EXPECTED_CORE_VERSIONS: &[(i32, &str)] = &[
    (764, "1.20.2"),
    (765, "1.20.3"),
    (766, "1.20.5"),
    (767, "1.21"),
    (768, "1.21.2"),
    (769, "1.21.4"),
    (770, "1.21.5"),
    (771, "1.21.6"),
    (772, "1.21.7"),
    (773, "1.21.9"),
    (774, "1.21.11"),
    (775, "26.1"),
    (776, "26.2"),
    (777, "26.3"),
];

fn expected_core_version(protocol: i32) -> &'static str {
    EXPECTED_CORE_VERSIONS
        .iter()
        .find(|(p, _)| *p == protocol)
        .map(|(_, version)| *version)
        .unwrap_or_else(|| panic!("unexpected legacy protocol {protocol}"))
}

/// 直接读取独立快照原始 JSON 作为期望值，不经过 `qexed_translate::registries_doc` / `tags_doc`。
fn raw_snapshot_doc(protocol: i32, kind: &str) -> serde_json::Value {
    let path = format!(
        "{}/../qexed_translate/data/{}/{kind}.json",
        env!("CARGO_MANIFEST_DIR"),
        protocol
    );
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|err| panic!("missing snapshot {path}: {err}"));
    serde_json::from_str(&raw).unwrap()
}

/// 按 779 同线格式编码目标协议权威注册表（core 路径 has_nbt=0）。
fn expected_legacy_registry_payload(registry_id: &str, entries: Option<&serde_json::Value>) -> Vec<u8> {
    let list: &[serde_json::Value] = match entries {
        Some(value) => value.as_array().unwrap(),
        None => &[],
    };
    let mut out = Vec::new();
    write_string_772(&mut out, registry_id);
    write_varint_772(&mut out, list.len() as i32);
    for item in list {
        let pair = item.as_array().unwrap();
        write_string_772(&mut out, pair[0].as_str().unwrap());
        out.push(0);
    }
    out
}

/// 按 779 同线格式编码目标协议权威 tags（保留空标签与 damage_type/is_fire）。
fn expected_legacy_tags_payload(doc: &serde_json::Value) -> Vec<u8> {
    let groups = doc["registries"].as_object().unwrap();
    let mut out = Vec::new();
    write_varint_772(&mut out, groups.len() as i32);
    for (registry, tags) in groups {
        let list = tags.as_array().unwrap();
        write_string_772(&mut out, registry);
        write_varint_772(&mut out, list.len() as i32);
        for tag in list {
            let pair = tag.as_array().unwrap();
            let ids = pair[1].as_array().unwrap();
            write_string_772(&mut out, pair[0].as_str().unwrap());
            write_varint_772(&mut out, ids.len() as i32);
            for id in ids {
                write_varint_772(&mut out, id.as_i64().unwrap() as i32);
            }
        }
    }
    out
}

/// 按 764/765 单帧匿名 NBT compound 线格式编码目标协议权威注册表快照（全量 element NBT）。
fn expected_legacy_nbt_registry_payload(doc: &serde_json::Value) -> Vec<u8> {
    fn nbt_string(out: &mut Vec<u8>, text: &str) {
        let raw = text.as_bytes();
        out.extend_from_slice(&(raw.len() as u16).to_be_bytes());
        out.extend_from_slice(raw);
    }
    fn field(out: &mut Vec<u8>, tag: u8, name: &str, payload: &[u8]) {
        out.push(tag);
        nbt_string(out, name);
        out.extend_from_slice(payload);
    }
    let registries = doc["registries"].as_object().unwrap();
    let mut out = vec![0x0a];
    for (registry_id, entries) in registries {
        let list = entries.as_array().unwrap();
        let mut reg = Vec::new();
        let mut type_payload = Vec::new();
        nbt_string(&mut type_payload, registry_id);
        field(&mut reg, 0x08, "type", &type_payload);
        let mut value = vec![0x0a];
        value.extend_from_slice(&(list.len() as i32).to_be_bytes());
        for (index, item) in list.iter().enumerate() {
            let pair = item.as_array().unwrap();
            let mut name_payload = Vec::new();
            nbt_string(&mut name_payload, pair[0].as_str().unwrap());
            let hex: String = pair[1].as_str().unwrap().chars().filter(|c| !c.is_whitespace()).collect();
            let nbt: Vec<u8> = (0..hex.len()).step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect();
            assert_ne!(nbt[0], 0x00);
            let mut entry = Vec::new();
            field(&mut entry, 0x08, "name", &name_payload);
            field(&mut entry, 0x03, "id", &(index as i32).to_be_bytes());
            field(&mut entry, nbt[0], "element", &nbt[1..]);
            entry.push(0x00);
            value.push(0x0a);
            value.extend_from_slice(&[0x00, 0x00]);
            value.extend_from_slice(&entry);
        }
        field(&mut reg, 0x09, "value", &value);
        reg.push(0x00);
        field(&mut out, 0x0a, registry_id, &reg);
    }
    out.push(0x00);
    out
}

/// `notes-login-layouts.md` §2 最小合法载荷（maxPlayers=20），把第 26 字节
/// 改为 qexed_play 实际使用的 maxPlayers=42。
fn expected_legacy_play_login(protocol: i32, max_players: u8) -> Vec<u8> {
    let hex = match protocol {
        764 | 765 => "00000001 00 01 13 6d696e6563726166743a6f766572776f726c64 \
                14 0a 0a 00 01 00 13 6d696e6563726166743a6f766572776f726c64 \
                13 6d696e6563726166743a6f766572776f726c64 \
                0000000000000000 01 00 00 00 00 00",
        766 | 767 => "00000001 00 01 13 6d696e6563726166743a6f766572776f726c64 \
                14 0a 0a 00 01 00 00 13 6d696e6563726166743a6f766572776f726c64 \
                0000000000000000 01 00 00 00 00 00 00",
        768..=775 => "00000001 00 01 13 6d696e6563726166743a6f766572776f726c64 \
                14 0a 0a 00 01 00 00 13 6d696e6563726166743a6f766572776f726c64 \
                0000000000000000 01 00 00 00 00 00 3f 00",
        776 | 777 => "00000001 00 01 13 6d696e6563726166743a6f766572776f726c64 \
                14 0a 0a 00 01 00 00 13 6d696e6563726166743a6f766572776f726c64 \
                0000000000000000 01 00 00 00 00 00 3f 01 00",
        other => panic!("unexpected legacy protocol {other}"),
    };
    let cleaned: String = hex.chars().filter(|c| !c.is_whitespace()).collect();
    let mut bytes: Vec<u8> = (0..cleaned.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&cleaned[i..i + 2], 16).unwrap())
        .collect();
    bytes[26] = max_players;
    bytes
}

/// 764..=777 经转译链完成 Configuration → Play 的客户端驱动与逐字段验收。
///
/// 断言：764/765 跳过 `select_known_packs` 且收到单帧匿名 NBT compound `registry_data`（ID=5），
/// 766..=777 的 `select_known_packs` core 版本串与协议对应、`registry_data` 仅输出目标协议
/// 权威快照注册表（恰好 N 帧，缺失 dimension 时含 1 帧空条目）、`update_tags` 与目标 tags
/// 快照逐字节一致；客户端回 `finish_configuration` 后进入 Play，收到 CB `minecraft:login`
/// 精确字节（764,765=86B / 766,767=68B / 768..=775=69B / 776,777=70B），连接保持无 disconnect。
pub async fn complete_configuration_and_enter_play_legacy(client: &mut Client, protocol: i32) {
    use qexed_packet::net_types::RestBuffer;
    use qexed_protocol::packets::custom_payload::CustomPayloadConfigurationClientboundLayout1;

    use qexed_protocol::packets::finish_configuration::FinishConfigurationConfigurationServerboundLayout1;
    use qexed_protocol::packets::select_known_packs::SelectKnownPacksConfigurationServerboundLayout1;
    use qexed_protocol::packets::update_enabled_features::UpdateEnabledFeaturesConfigurationClientboundLayout1;

    assert!(
        (764..=777).contains(&protocol),
        "unexpected legacy protocol {protocol}"
    );
    assert_eq!(client.protocol, protocol);
    let nbt_registry_data = protocol <= 765;
    let core_version = expected_core_version(protocol);
    let id_registry = protocol_id_of_packet(
        protocol as u32, Stage::Configuration, Direction::Clientbound, "minecraft:registry_data",
    ).unwrap();
    let id_update_tags = protocol_id_of_packet(
        protocol as u32, Stage::Configuration, Direction::Clientbound, "minecraft:update_tags",
    ).unwrap();
    let id_finish = protocol_id_of_packet(
        protocol as u32, Stage::Configuration, Direction::Clientbound, "minecraft:finish_configuration",
    ).unwrap();
    let id_login = protocol_id_of_packet(
        protocol as u32, Stage::Play, Direction::Clientbound, "minecraft:login",
    ).unwrap();

    // 1) brand
    let frame = client
        .recv("minecraft:custom_payload", Stage::Configuration, Direction::Clientbound)
        .await;
    let brand: CustomPayloadConfigurationClientboundLayout1 = decode(&frame);
    assert_eq!(brand.channel, "minecraft:brand", "protocol {protocol}");
    assert_eq!(brand.data.0, b"\x05qexed", "protocol {protocol}");

    // 2) update_enabled_features
    let frame = client
        .recv("minecraft:update_enabled_features", Stage::Configuration, Direction::Clientbound)
        .await;
    let features: UpdateEnabledFeaturesConfigurationClientboundLayout1 = decode(&frame);
    assert_eq!(features.features, ["minecraft:vanilla"], "protocol {protocol}");

    if !nbt_registry_data {
        // 3) select_known_packs：core 版本串为协议对应版本
        let frame = client
            .recv("minecraft:select_known_packs", Stage::Configuration, Direction::Clientbound)
            .await;
        let (id, body) = split_id(&frame);
        assert_eq!(
            id,
            protocol_id_of_packet(
                protocol as u32, Stage::Configuration, Direction::Clientbound, "minecraft:select_known_packs",
            ).unwrap(),
            "protocol {protocol}"
        );
        let mut cursor = 0;
        assert_eq!(read_varint(body, &mut cursor), 1);
        assert_eq!(read_string(body, &mut cursor), "minecraft");
        assert_eq!(read_string(body, &mut cursor), "core");
        assert_eq!(read_string(body, &mut cursor), core_version, "protocol {protocol}");
        assert_eq!(cursor, body.len());

        // 4) 客户端回 select_known_packs(core_version)（SB id=7）
        let mut known = Vec::new();
        write_varint_772(&mut known, 1);
        for text in ["minecraft", "core", core_version] {
            write_string_772(&mut known, text);
        }
        client
            .send(
                "minecraft:select_known_packs",
                Stage::Configuration,
                Direction::Serverbound,
                SelectKnownPacksConfigurationServerboundLayout1 {
                    payload: RestBuffer(known),
                },
            )
            .await;
    }

    // 5) registry_data：764/765 为单帧匿名 NBT compound（19 注册表 / 927 条全量 NBT，ID=5）；
    //    766..=777 为逐注册表帧（缺失 dimension 时额外 1 帧空条目）。
    let regs_doc = raw_snapshot_doc(protocol, "registries");
    let registries = regs_doc["registries"].as_object().unwrap();
    if nbt_registry_data {
        assert_eq!(id_registry, 5, "protocol {protocol}");
        assert_eq!(registries.len(), 19, "protocol {protocol}");
        assert_eq!(regs_doc["entry_count"].as_u64(), Some(927), "protocol {protocol}");
        let frame = client
            .recv("minecraft:registry_data", Stage::Configuration, Direction::Clientbound)
            .await;
        let (id, body) = split_id(&frame);
        assert_eq!(id, id_registry, "protocol {protocol}");
        assert_eq!(
            body,
            expected_legacy_nbt_registry_payload(&regs_doc).as_slice(),
            "protocol {protocol} NBT compound registry_data 逐字节不一致"
        );
    } else {
        let mut expected_ids: std::collections::BTreeSet<String> =
            registries.keys().cloned().collect();
        if (766..=776).contains(&protocol) {
            expected_ids.insert("minecraft:dimension".to_string());
        }
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..expected_ids.len() {
            let frame = client
                .recv("minecraft:registry_data", Stage::Configuration, Direction::Clientbound)
                .await;
            let (id, body) = split_id(&frame);
            assert_eq!(id, id_registry, "protocol {protocol}");
            let mut cursor = 0;
            let registry_id = read_string(body, &mut cursor);
            assert!(expected_ids.contains(&registry_id), "protocol {protocol} 收到非目标注册表 {registry_id}");
            let expected = expected_legacy_registry_payload(&registry_id, registries.get(&registry_id));
            assert_eq!(body, expected.as_slice(), "protocol {protocol} registry_data {registry_id} 字节不一致");
            assert!(seen.insert(registry_id), "protocol {protocol} 重复注册表帧");
        }
        assert_eq!(seen, expected_ids, "protocol {protocol} 注册表帧集合不一致");
    }

    // 6) update_tags：与目标 tags 快照逐字节一致
    let tags_doc = raw_snapshot_doc(protocol, "tags");
    let frame = client
        .recv("minecraft:update_tags", Stage::Configuration, Direction::Clientbound)
        .await;
    let (id, body) = split_id(&frame);
    assert_eq!(id, id_update_tags, "protocol {protocol}");
    assert_eq!(body, expected_legacy_tags_payload(&tags_doc).as_slice(), "protocol {protocol} tags");

    // 7) finish_configuration + 客户端 ack
    let frame = client
        .recv("minecraft:finish_configuration", Stage::Configuration, Direction::Clientbound)
        .await;
    assert_eq!(split_id(&frame).0, id_finish, "protocol {protocol}");
    client
        .send(
            "minecraft:finish_configuration",
            Stage::Configuration,
            Direction::Serverbound,
            FinishConfigurationConfigurationServerboundLayout1 {},
        )
        .await;

    // 8) Play 第一包：minecraft:login，按目标字节布局逐字段断言
    let frame = client
        .recv("minecraft:login", Stage::Play, Direction::Clientbound)
        .await;
    let (id, body) = split_id(&frame);
    assert_eq!(id, id_login, "protocol {protocol} Play login ID");
    let expected_payload = expected_legacy_play_login(protocol, 42);
    assert_eq!(body, expected_payload.as_slice(), "protocol {protocol} Play login 字节");
    let mut c = 0;
    assert_eq!(&body[c..c + 4], &1_i32.to_be_bytes(), "playerId");
    c += 4;
    assert_eq!(body[c], 0, "hardcore");
    c += 1;
    assert_eq!(read_varint(body, &mut c), 1, "levels count");
    assert_eq!(read_string(body, &mut c), "minecraft:overworld", "level name");
    assert_eq!(read_varint(body, &mut c), 42, "maxPlayers");
    assert_eq!(read_varint(body, &mut c), 10, "chunkRadius");
    assert_eq!(read_varint(body, &mut c), 10, "simulationDistance");
    assert!(!read_bool(body, &mut c), "reducedDebugInfo");
    assert!(read_bool(body, &mut c), "showDeathScreen");
    assert!(!read_bool(body, &mut c), "doLimitedCrafting");
    if nbt_registry_data {
        // 764/765 平铺世界字段：worldType / worldName / hashedSeed / gameMode(u8) /
        // previousGameMode(i8) / isDebug / isFlat / death / portalCooldown。
        assert_eq!(read_string(body, &mut c), "minecraft:overworld", "worldType");
        assert_eq!(read_string(body, &mut c), "minecraft:overworld", "worldName");
        assert_eq!(&body[c..c + 8], &[0u8; 8], "hashedSeed");
        c += 8;
        assert_eq!(body[c], 1, "gameMode(u8)");
        c += 1;
        assert_eq!(body[c] as i8, 0, "previousGameMode(i8)");
        c += 1;
        assert!(!read_bool(body, &mut c), "isDebug");
        assert!(!read_bool(body, &mut c), "isFlat");
        assert!(!read_bool(body, &mut c), "lastDeathLocation present");
        assert_eq!(read_varint(body, &mut c), 0, "portalCooldown");
    } else {
        assert_eq!(read_varint(body, &mut c), 0, "dimensionType");
        assert_eq!(read_string(body, &mut c), "minecraft:overworld", "dimension");
        assert_eq!(&body[c..c + 8], &[0u8; 8], "seed");
        c += 8;
        assert_eq!(read_varint(body, &mut c), 1, "gameType");
        assert_eq!(read_varint(body, &mut c), 0, "previousGameType");
        assert!(!read_bool(body, &mut c), "isDebug");
        assert!(!read_bool(body, &mut c), "isFlat");
        assert!(!read_bool(body, &mut c), "lastDeathLocation present");
        assert_eq!(read_varint(body, &mut c), 0, "portalCooldown");
        if protocol >= 768 {
            assert_eq!(read_varint(body, &mut c), 63, "seaLevel");
        }
        if protocol >= 776 {
            assert!(read_bool(body, &mut c), "onlineMode");
        }
        assert!(!read_bool(body, &mut c), "enforcesSecureChat");
    }
    assert_eq!(c, body.len(), "protocol {protocol} Play login 字节恰好消费完毕");

    // 9) 连接保持：短窗口内无 disconnect 等额外帧。
    let quiet = tokio::time::timeout(Duration::from_millis(120), client.packets.read_packet()).await;
    assert!(matches!(quiet, Err(_)), "protocol {protocol} Play 连接应保持且无 disconnect");
}

/// 772 兼容入口。
pub async fn complete_configuration_and_enter_play_772(client: &mut Client) {
    complete_configuration_and_enter_play_legacy(client, 772).await;
}
