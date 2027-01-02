//! 端到端测试公共 harness：真实 TCP 客户端（按协议布局构造/解码包）、Mock 会话校验器、
//! 以及 779 权威基准的 offline / online / 认证失败 流程驱动。
//!
//! 自维护转译层已移除：Login / Configuration / Play 仅放行 779；其它协议在握手阶段
//! 即以 `Unsupported protocol version` 断开（Status 仍按 `supported_protocols` 探测），
//! 多协议适配需由外部裸字节插件/代理承担。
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
    derive_client_session, offline_profile,
};
use qexed_hand::{Hand, HandError};
use qexed_nbt::Tag;
use qexed_network::{ConnectionState, Direction, PacketSink, PacketStream, Stage};
use qexed_packet::net_types::{ByteArray, GameProfile, VarInt};
use qexed_packet::{Packet, PacketCodec, PacketReader};
use qexed_packet_id_table::protocol_id_of_packet;
use qexed_status::ServerSettings;
use tokio::io::{ReadHalf, WriteHalf};
use tokio::net::TcpStream;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use uuid::Uuid;

pub const STEP_TIMEOUT: Duration = Duration::from_secs(8);
pub const TEST_USERNAME: &str = "Alice";
/// 当前服务端内建唯一放行的登录/配置/Play 权威协议（26.4.1）。
pub const SUPPORTED_PLAY_PROTOCOL: i32 = 779;

// ─────────────────────────── 通用 ───────────────────────────

pub async fn with_timeout<F: Future>(what: &str, fut: F) -> F::Output {
    match tokio::time::timeout(STEP_TIMEOUT, fut).await {
        Ok(value) => value,
        Err(_) => panic!("step timed out: {what}"),
    }
}

// ─────────────────────────── 服务端 harness ───────────────────────────

pub struct RunningHand {
    pub addr: SocketAddr,
    shutdown: watch::Sender<bool>,
    handle: JoinHandle<Result<(), HandError>>,
}

pub async fn start_hand(settings: ServerSettings, auth: Arc<Authenticator>) -> RunningHand {
    let hand = with_timeout("Hand::bind", Hand::bind("127.0.0.1:0", settings, auth))
        .await
        .expect("bind");
    let addr = hand.local_addr().expect("local_addr");
    let (tx, rx) = watch::channel(false);
    let handle = tokio::spawn(async move { hand.run(rx).await });
    RunningHand {
        addr,
        shutdown: tx,
        handle,
    }
}

impl RunningHand {
    pub async fn stop(self) {
        let _ = self.shutdown.send(true);
        match tokio::time::timeout(Duration::from_secs(3), self.handle).await {
            Ok(Ok(Ok(()))) => {}
            Ok(Ok(Err(err))) => panic!("hand run failed: {err}"),
            Ok(Err(join)) => panic!("hand task join error: {join}"),
            Err(_) => panic!("hand did not shut down in time"),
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

/// 按客户端协议握手包布局发送 `minecraft:hello`；
/// 非 779 协议仅用于验证握手阶段的 `Unsupported protocol version` 拒绝路径。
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

pub fn decode_login_disconnect(frame: &BytesMut, protocol: i32) -> String {
    use qexed_protocol::packets::login_disconnect::LoginDisconnectLayout1;

    let pkt: LoginDisconnectLayout1 = decode(frame);
    let json: serde_json::Value = serde_json::from_str(&pkt.reason)
        .unwrap_or_else(|err| panic!("protocol {protocol}: login_disconnect reason must be JSON: {err}"));
    assert!(
        json["text"].is_string(),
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
    use qexed_protocol::packets::disconnect::DisconnectLayout2;

    assert_eq!(protocol, SUPPORTED_PLAY_PROTOCOL, "only 779 enters Configuration");
    let pkt: DisconnectLayout2 = decode(frame);
    assert_eq!(
        pkt.reason,
        text_component(expected_text),
        "protocol {protocol}: configuration disconnect NBT text"
    );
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
    assert_eq!(protocol, SUPPORTED_PLAY_PROTOCOL, "only 779 runs 26.4 login");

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
    assert_eq!(protocol, SUPPORTED_PLAY_PROTOCOL, "expected 779, got {protocol}");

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
    use qexed_protocol::net_extra::KnownPack;
    client
        .send(
            "minecraft:select_known_packs",
            Stage::Configuration,
            Direction::Serverbound,
            qexed_protocol::packets::select_known_packs::SelectKnownPacksConfigurationServerboundLayout1 {
                packs: vec![KnownPack {
                    namespace: "minecraft".to_string(),
                    id: "core".to_string(),
                    version: "26.4.1".to_string(),
                }],
            },
        )
        .await;

    // 5) 34 个 registry_data（core 路径只发 entry_id，bool=false）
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

// ─────────────────────────── 全流程驱动 ───────────────────────────

/// 断言非 779 协议在握手阶段即被拒绝：Login（next_state=2/3）收到
/// `Unsupported protocol version` 的 `login_disconnect` 并关闭，绝不进入 Configuration / Play。
pub async fn expect_unsupported_protocol(addr: SocketAddr, protocol: i32, next_state: i32) {
    assert_ne!(
        protocol, SUPPORTED_PLAY_PROTOCOL,
        "779 must not be rejected as unsupported"
    );
    assert!(matches!(next_state, 2 | 3), "only Login/transfer can be rejected with login_disconnect");
    let mut client = Client::connect(addr, protocol).await;
    send_handshake(&mut client, next_state).await;
    send_hello(&mut client, TEST_USERNAME).await;
    expect_login_disconnect(&mut client, "Unsupported protocol version").await;
    client.expect_closed().await;
}

/// 离线模式流程：779 走完整 26.4 登录 → 配置 → Play；其它协议断言被拒。
pub async fn run_offline_protocol(
    addr: SocketAddr,
    protocol: i32,
    settings: &ServerSettings,
    next_state: i32,
) {
    if protocol != SUPPORTED_PLAY_PROTOCOL {
        expect_unsupported_protocol(addr, protocol, next_state).await;
        return;
    }

    let mut client = Client::connect(addr, protocol).await;
    send_handshake(&mut client, next_state).await;
    send_hello(&mut client, TEST_USERNAME).await;

    let threshold = settings.compression_threshold;
    let expected_profile = offline_profile(TEST_USERNAME);
    let outcome = client_26_4_login(&mut client, TEST_USERNAME, false, threshold, &expected_profile).await;
    complete_configuration_and_enter_play(&mut client).await;
    assert_eq!(outcome.options, if threshold >= 0 { 2 } else { 0 });
}

/// 在线模式（Mock 校验通过）流程：779 走完整 26.4 登录 → 配置 → Play；
/// 其它协议在握手阶段被拒，且不会触发会话校验器。
pub async fn run_online_protocol(
    addr: SocketAddr,
    protocol: i32,
    settings: &ServerSettings,
    verifier: &MockVerifier,
) {
    let calls_before = verifier.calls();
    if protocol != SUPPORTED_PLAY_PROTOCOL {
        expect_unsupported_protocol(addr, protocol, 2).await;
        assert_eq!(
            verifier.calls(),
            calls_before,
            "protocol {protocol}: rejected handshake must not trigger session verification"
        );
        return;
    }

    let mut client = Client::connect(addr, protocol).await;
    send_handshake(&mut client, 2).await;
    send_hello(&mut client, TEST_USERNAME).await;

    let threshold = settings.compression_threshold;
    let expected_profile = offline_profile(TEST_USERNAME);
    let outcome = client_26_4_login(&mut client, TEST_USERNAME, settings.online_mode, threshold, &expected_profile).await;
    assert_eq!(
        outcome.derived.authentication_digest.len(),
        40,
        "protocol {protocol}: authentication_digest length"
    );
    verifier.assert_called_with(protocol, TEST_USERNAME, &outcome.derived.authentication_digest);
    complete_configuration_and_enter_play(&mut client).await;
}

/// 在线模式认证失败（Mock 返回错误）：779 在加密启用前明文断开；
/// 其它协议在握手阶段即被 `Unsupported protocol version` 拒绝，不触发校验器。
pub async fn run_auth_failure_protocol(
    addr: SocketAddr,
    protocol: i32,
    _settings: &ServerSettings,
    verifier: &MockVerifier,
) {
    let calls_before = verifier.calls();
    if protocol != SUPPORTED_PLAY_PROTOCOL {
        expect_unsupported_protocol(addr, protocol, 2).await;
        assert_eq!(
            verifier.calls(),
            calls_before,
            "protocol {protocol}: rejected handshake must not trigger session verification"
        );
        return;
    }

    let mut client = Client::connect(addr, protocol).await;
    send_handshake(&mut client, 2).await;
    send_hello(&mut client, TEST_USERNAME).await;

    // 779：收到 key CB → 发 key SB（签名合法）→ 认证失败必须在加密启用前明文断开。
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

    assert!(
        verifier.calls() > calls_before,
        "protocol {protocol}: mock verifier should have been called"
    );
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
