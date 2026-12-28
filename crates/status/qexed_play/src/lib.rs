//! qexed_play：Configuration 完成后的最小 Play 交接入口。
//!
//! 发出 Play 阶段第一包 `minecraft:login`（Join Game），随后保持连接直到客户端断开或超时。
//! 帧按 779 权威协议表构造后经 `PacketSink::send_raw` 发出，778 客户端由注册在
//! `ConnectionState` 上的转译器按 Play 表转换；779 直通。
//!
//! 注意：此处为最小有效负载（不含区块/实体/世界数据），真实原版客户端可离开
//! 配置加载界面，但无法完整进入可游玩世界；完整 Play 世界与 764..777 Play 转译
//! 属于后续阶段工作。

pub mod hooks;

use bytes::BytesMut;
use qexed_network::error::TcpConnectError;
use qexed_network::{Direction, PacketSink, PacketStream, Stage};
use qexed_packet::net_types::{GameProfile, RestBuffer, VarInt};
use qexed_packet::{PacketCodec as _, PacketWriter};
use qexed_packet_id_table::protocol_id_of_packet;
use qexed_protocol::packets::custom_payload::CustomPayloadPlayClientbound26_4_1PlayClientbound;
use qexed_protocol::packets::entity_event::EntityEvent26_4_1PlayClientbound;
use qexed_protocol::packets::game_event::GameEvent26_4_1PlayClientbound;
use qexed_protocol::packets::keep_alive::KeepAlive26_4_1PlayClientbound;
use qexed_protocol::packets::player_abilities::PlayerAbilitiesPlayClientbound26_4_1PlayClientbound;
use qexed_protocol::packets::player_position::PlayerPosition26_4_1PlayClientbound;
use qexed_protocol::packets::set_health::SetHealth26_4_1PlayClientbound;
use qexed_protocol::packets::set_held_slot::SetHeldSlot26_4_1PlayClientbound;
use qexed_status::ServerSettings;
use tokio::io::{AsyncRead, AsyncWrite};

pub use hooks::{NoopPlayHooks, PlayHooks};

const BASELINE_PROTOCOL: i32 = 779;
const OVERWORLD: &str = "minecraft:overworld";

/// 1.7.x–1.20（G1..G13，37 个协议）：仅发 `login` + `player_position`
/// 两帧 779 基准，其余 11 帧由 `ProtocolStepLegacyPlay` 白名单自然丢弃。
const LEGACY_PLAY_PROTOCOLS: &[i32] = &[
    4, 5, 47, 107, 108, 109, 110, 210, 315, 316, 335, 338, 393, 401, 404, 477, 480, 485, 490,
    498, 573, 575, 578, 735, 736, 751, 753, 754, 755, 756, 757, 758, 759, 760, 761, 762, 763,
];

/// Play 阶段错误。
#[derive(Debug, thiserror::Error)]
pub enum PlayError {
    #[error("network error: {0}")]
    Network(#[from] TcpConnectError),
    #[error("missing 779 Play packet id for {0}")]
    MissingPacketId(String),
}

/// VarInt 编码；委托 `qexed_packet::codec::var::VarInt`。
fn write_varint(buf: &mut Vec<u8>, value: i32) {
    let _ = qexed_packet::net_types::VarInt(value).serialize(&mut PacketWriter::new(buf));
}

/// 协议字符串（VarInt 长度 + UTF-8）；委托 `qexed_packet::codec::string::write_str`。
fn write_string(buf: &mut Vec<u8>, text: &str) {
    let mut writer = PacketWriter::new(buf);
    let _ = qexed_packet::codec::string::write_str(&mut writer, text);
}

/// 用 `qexed_protocol` 生成的 779 权威包结构编码载荷，避免在 `qexed_play` 手工拼 wire 字段。
fn encode_779<T: qexed_packet::PacketCodec>(packet: &T) -> Vec<u8> {
    let mut out = Vec::new();
    packet
        .serialize(&mut PacketWriter::new(&mut out))
        .expect("779 Play 基线静态载荷编码不应失败");
    out
}

/// 构造 779 Play `minecraft:login` 的最小有效负载。
///
/// 说明：`qexed_protocol` 中 `minecraft:login`(Play/Clientbound) 因协议 735 的
/// `dimensionCodec` 字段无法从数据源自动映射，整包被标为 opaque（`RestBuffer`），
/// 生成类型不提供逐字段构造；此处按 26.4.1 官方 `ClientboundLoginPacket.STREAM_CODEC`
/// 与 `CommonPlayerSpawnInfo.STREAM_CODEC` 的最小必填字段显式编码，并由下方
/// `minimal_login_payload_matches_26_4_1_stream_codec` 逐字段回归验证。
/// （其它 typed 包均已改用 `qexed_protocol` 生成结构；见 [`encode_779`]。）
///
/// `online_mode` 固定为 1：26.4.1 客户端按包内 bool 解析该字段，离线服务端填 1 亦合法，
/// 且与真机验证的 61 字节序列一致。
pub fn minimal_login_payload(max_players: u32) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&1_i32.to_be_bytes()); // playerId (INT)
    out.push(0); // hardcore (BOOL)
    write_varint(&mut out, 1); // levels count
    write_string(&mut out, OVERWORLD); // levels[0] = "minecraft:overworld"
    write_varint(&mut out, max_players.min(i32::MAX as u32) as i32); // maxPlayers (VAR_INT)
    write_varint(&mut out, 10); // chunkRadius (VAR_INT)
    write_varint(&mut out, 10); // simulationDistance (VAR_INT)
    out.push(0); // reducedDebugInfo (BOOL)
    out.push(1); // showDeathScreen (BOOL)
    out.push(0); // doLimitedCrafting (BOOL)
    // CommonPlayerSpawnInfo.STREAM_CODEC
    write_varint(&mut out, 0); // dimensionType = 0 (overworld, DimensionType registry ID)
    write_string(&mut out, OVERWORLD); // dimension = "minecraft:overworld"
    out.push(1); // gameType = creative (enum VarInt)
    out.push(0); // previousGameType = 空 (OPTIONAL_VAR_INT 0)
    out.push(0); // isFlat (BOOL)
    out.push(0); // lastDeathLocation = 空 (BOOL 0)
    write_varint(&mut out, 0); // portalCooldown (VAR_INT)
    write_varint(&mut out, 63); // seaLevel (VAR_INT)
    out.push(1); // onlineMode (BOOL)
    out.push(0); // enforcesSecureChat (BOOL)
    out
}

/// 构造 779 Play `minecraft:player_position` 的最小有效负载（61B）；使用生成结构 `PlayerPosition`。
fn minimal_player_position_payload() -> Vec<u8> {
    encode_779(&PlayerPosition26_4_1PlayClientbound {
        teleport_id_v2: VarInt(1),
        x: 0.0,
        y: 64.0,
        z: 0.0,
        dx: 0.0,
        dy: 0.0,
        dz: 0.0,
        yaw: 0.0,
        pitch: 0.0,
        flags_v3: 0,
    })
}

/// 构造 779 Play `minecraft:level_chunk_with_light` 的最小空载荷（16B）；
/// `ProtocolStep340` 忽略其内容并生成 1.12.2 合法空区块。
fn minimal_level_chunk_with_light_payload() -> Vec<u8> {
    vec![0_u8; 16]
}

/// 构造 779 Play `minecraft:set_default_spawn_position` 的最小有效负载（36B）。
///
/// `qexed_protocol` 中该包因协议 773 的 `globalPos` 内联结构无法自动映射而标为 opaque，
/// 此处按 340 投影所需的最小 779 基准帧显式构造（仅用于 1.12.2 协议序列）。
fn minimal_set_default_spawn_position_payload() -> Vec<u8> {
    let mut out = Vec::with_capacity(36);
    write_string(&mut out, OVERWORLD);
    out.extend_from_slice(&64_i64.to_be_bytes()); // location (y=64)
    out.extend_from_slice(&0_u32.to_be_bytes()); // yaw
    out.extend_from_slice(&0_u32.to_be_bytes()); // pitch
    out
}

/// 构造 779 Play `minecraft:player_abilities` 的最小有效负载（9B）；使用生成结构。
fn minimal_player_abilities_payload() -> Vec<u8> {
    encode_779(&PlayerAbilitiesPlayClientbound26_4_1PlayClientbound {
        flags: 0,
        flying_speed: 0.05,
        walking_speed: 0.1,
    })
}

/// 构造 779 Play `minecraft:set_health` 的最小有效负载（9B）；使用生成结构。
fn minimal_set_health_payload() -> Vec<u8> {
    encode_779(&SetHealth26_4_1PlayClientbound {
        health: 20.0,
        food: VarInt(20),
        food_saturation: 5.0,
    })
}

/// 构造 779 Play `minecraft:set_held_slot` 的最小有效负载；使用生成结构。
fn minimal_set_held_slot_payload() -> Vec<u8> {
    encode_779(&SetHeldSlot26_4_1PlayClientbound { slot: VarInt(0) })
}

/// 构造 779 Play `minecraft:keep_alive` 的最小有效负载（8B i64）；使用生成结构。
fn minimal_keep_alive_payload() -> Vec<u8> {
    encode_779(&KeepAlive26_4_1PlayClientbound { id: 0 })
}

/// 构造 779 Play `minecraft:entity_event` 的最小有效负载；使用生成结构。
fn minimal_entity_event_payload() -> Vec<u8> {
    encode_779(&EntityEvent26_4_1PlayClientbound {
        entity_id: 1,
        entity_status: 28, // op level event
    })
}

/// 构造 779 Play `minecraft:game_event` 的最小有效负载（game_mode=1.0）；使用生成结构。
fn minimal_game_event_payload() -> Vec<u8> {
    encode_779(&GameEvent26_4_1PlayClientbound {
        reason: 3,
        game_mode: 1.0,
    })
}

/// 构造 779 Play `minecraft:custom_payload` 的 `MC|Brand -> qexed` 品牌载荷；使用生成结构。
fn minimal_brand_payload() -> Vec<u8> {
    let mut brand_data = Vec::new();
    write_string(&mut brand_data, "qexed");
    encode_779(&CustomPayloadPlayClientbound26_4_1PlayClientbound {
        channel: "MC|Brand".to_string(),
        data: RestBuffer(brand_data),
    })
}

/// 构造 779 Play 初始包序列（按协议分派，全部为 779 权威基准载荷）。
///
/// - `340`：13 帧最小可玩序列，经 `qexed_translate::ProtocolStep340` 投影为 1.12.2
///   Join Game / Player Position / 空区块等帧，使客户端关闭加载屏并进入世界；
/// - G1..G13 共 37 个协议：仅 2 帧（`minecraft:login` + `minecraft:player_position`），
///   经 `qexed_translate::ProtocolStepLegacyPlay` 投影为对应 Join Game / Player Position；
/// - `764..=779` 及其余协议：仅既有 61B `minecraft:login` 一帧，保证零回归。
pub fn initial_play_baseline(
    protocol: i32,
    settings: &ServerSettings,
) -> Vec<(&'static str, Vec<u8>)> {
    let login = ("minecraft:login", minimal_login_payload(settings.max_players));
    if protocol == 340 {
        return initial_play_baseline_340(login);
    }
    if LEGACY_PLAY_PROTOCOLS.contains(&protocol) {
        return vec![
            login,
            ("minecraft:player_position", minimal_player_position_payload()),
        ];
    }
    vec![login]
}

fn initial_play_baseline_340(
    login: (&'static str, Vec<u8>),
) -> Vec<(&'static str, Vec<u8>)> {
    vec![
        login,
        ("minecraft:player_position", minimal_player_position_payload()),
        (
            "minecraft:level_chunk_with_light",
            minimal_level_chunk_with_light_payload(),
        ),
        (
            "minecraft:set_default_spawn_position",
            minimal_set_default_spawn_position_payload(),
        ),
        ("minecraft:player_abilities", minimal_player_abilities_payload()),
        ("minecraft:set_health", minimal_set_health_payload()),
        ("minecraft:set_held_slot", minimal_set_held_slot_payload()),
        ("minecraft:custom_payload", minimal_brand_payload()),
        ("minecraft:keep_alive", minimal_keep_alive_payload()),
        ("minecraft:entity_event", minimal_entity_event_payload()),
        // 以下两包在 qexed_protocol 中为 opaque（复杂容器/列表），仅作为 340 投影的占位最小帧。
        ("minecraft:container_set_content", vec![0_u8; 4]),
        ("minecraft:player_info_update", vec![0_u8; 2]),
        ("minecraft:game_event", minimal_game_event_payload()),
    ]
}

fn frame_of(name: &str, payload: &[u8]) -> Result<BytesMut, PlayError> {
    let id = protocol_id_of_packet(
        BASELINE_PROTOCOL as u32,
        Stage::Play,
        Direction::Clientbound,
        name,
    )
    .ok_or_else(|| PlayError::MissingPacketId(name.to_string()))?;
    let mut frame = BytesMut::with_capacity(qexed_network::varint_len(id) + payload.len());
    qexed_network::write_varint(id, &mut frame);
    frame.extend_from_slice(payload);
    Ok(frame)
}

/// 进入 Play：发出第一包后保持连接，直到客户端断开或 `settings.io_timeout` 空闲超时。
pub async fn handle_play<R, W>(
    packets: &mut PacketStream<R>,
    sink: &mut PacketSink<W>,
    profile: &GameProfile,
    protocol: i32,
    settings: &ServerSettings,
) -> Result<(), PlayError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    handle_play_with_hooks(packets, sink, profile, protocol, settings, &NoopPlayHooks).await
}

/// 带插件钩子的 [`handle_play`]。
///
/// - `on_play_enter` 在基线帧发送前调用，可改写/追加/删除基线帧；
/// - `tick_interval` 返回 `Some` 时驱动周期 tick（`on_tick` 返回本 tick 要发送的帧）；
/// - `on_clientbound` / `on_serverbound` 过滤双向 779 权威 Play 帧；
/// - `on_serverbound_reply` 在入站帧后立即返回要发出的 779 权威出站帧；
/// - `on_play_exit` 在离开 Play 时调用一次。
///
/// 传入 [`NoopPlayHooks`] 时与 [`handle_play`] 行为完全一致（不驱动 tick、不改写帧）。
pub async fn handle_play_with_hooks<R, W>(
    packets: &mut PacketStream<R>,
    sink: &mut PacketSink<W>,
    profile: &GameProfile,
    protocol: i32,
    settings: &ServerSettings,
    hooks: &dyn PlayHooks,
) -> Result<(), PlayError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut baseline = initial_play_baseline(protocol, settings);
    hooks.on_play_enter(protocol, profile, &mut baseline);
    send_play_frames(sink, protocol, baseline, hooks).await?;
    sink.flush().await?;

    let result = play_loop(packets, sink, profile, protocol, settings, hooks).await;
    hooks.on_play_exit_profile(protocol, profile);
    hooks.on_play_exit(protocol);
    result
}

async fn send_play_frames<W: AsyncWrite + Unpin>(
    sink: &mut PacketSink<W>,
    protocol: i32,
    frames: Vec<(&'static str, Vec<u8>)>,
    hooks: &dyn PlayHooks,
) -> Result<(), PlayError> {
    for (name, mut payload) in frames {
        if !hooks.on_clientbound(protocol, name, &mut payload) {
            continue;
        }
        let frame = frame_of(name, &payload)?;
        sink.send_raw(frame).await?;
    }
    Ok(())
}

async fn play_loop<R, W>(
    packets: &mut PacketStream<R>,
    sink: &mut PacketSink<W>,
    profile: &GameProfile,
    protocol: i32,
    settings: &ServerSettings,
    hooks: &dyn PlayHooks,
) -> Result<(), PlayError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let tick_interval = hooks.tick_interval();
    let Some(interval) = tick_interval else {
        // 默认路径：无 tick，与原实现完全一致。
        loop {
            match tokio::time::timeout(settings.io_timeout, packets.read_packet()).await {
                Err(_) => return Ok(()),
                Ok(Ok(None)) => return Ok(()),
                Ok(Err(_)) => return Ok(()),
                Ok(Ok(Some(mut frame))) => {
                    // 尚未实现 Play 业务包处理；保持连接直至客户端断开或超时。
                    if hooks.on_serverbound(protocol, &mut frame) {
                        let replies = hooks.on_serverbound_reply(protocol, profile, &mut frame);
                        if !replies.is_empty() {
                            send_play_frames(sink, protocol, replies, hooks).await?;
                            sink.flush().await?;
                        }
                    }
                }
            }
        }
    };

    let mut tick: u64 = 0;
    let mut last_activity = tokio::time::Instant::now();
    let mut next_tick = tokio::time::Instant::now() + interval;
    loop {
        let now = tokio::time::Instant::now();
        let idle_deadline = last_activity + settings.io_timeout;
        if now >= idle_deadline {
            return Ok(());
        }
        if now >= next_tick {
            tick += 1;
            let frames = hooks.on_tick(protocol, tick, profile);
            if !frames.is_empty() || hooks.pending_work() {
                last_activity = tokio::time::Instant::now();
            }
            send_play_frames(sink, protocol, frames, hooks).await?;
            sink.flush().await?;
            next_tick = tokio::time::Instant::now() + interval;
            continue;
        }
        let wake = next_tick.min(idle_deadline);
        match tokio::time::timeout(wake - now, packets.read_packet()).await {
            Err(_) => continue,
            Ok(Ok(None)) => return Ok(()),
            Ok(Err(_)) => return Ok(()),
            Ok(Ok(Some(mut frame))) => {
                last_activity = tokio::time::Instant::now();
                if hooks.on_serverbound(protocol, &mut frame) {
                    let replies = hooks.on_serverbound_reply(protocol, profile, &mut frame);
                    if !replies.is_empty() {
                        send_play_frames(sink, protocol, replies, hooks).await?;
                        sink.flush().await?;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 26.4.1 `ClientboundLoginPacket.STREAM_CODEC` 逐字段解码游标。
    struct Cursor<'a> {
        bytes: &'a [u8],
        pos: usize,
    }

    impl<'a> Cursor<'a> {
        fn new(bytes: &'a [u8]) -> Self {
            Self { bytes, pos: 0 }
        }

        fn take(&mut self, n: usize) -> &'a [u8] {
            let end = self.pos + n;
            assert!(
                end <= self.bytes.len(),
                "truncated at {} (need {} bytes)",
                self.pos,
                n
            );
            let slice = &self.bytes[self.pos..end];
            self.pos = end;
            slice
        }

        fn u8(&mut self) -> u8 {
            self.take(1)[0]
        }

        fn bool(&mut self) -> bool {
            match self.u8() {
                0 => false,
                1 => true,
                b => panic!("invalid bool byte {b:#x} at {}", self.pos - 1),
            }
        }

        fn i32_be(&mut self) -> i32 {
            i32::from_be_bytes(self.take(4).try_into().unwrap())
        }

        fn varint(&mut self) -> i32 {
            let mut value: u32 = 0;
            for i in 0..5 {
                let b = self.u8();
                value |= ((b & 0x7f) as u32) << (i * 7);
                if b & 0x80 == 0 {
                    return value as i32;
                }
            }
            panic!("varint too long");
        }

        fn string(&mut self) -> String {
            let len = self.varint() as usize;
            String::from_utf8(self.take(len).to_vec()).unwrap()
        }

        fn remaining(&self) -> usize {
            self.bytes.len() - self.pos
        }
    }

    /// 诊断报告给出的 26.4.1 真机期望 61 字节（max_players=20）。
    const EXPECTED_26_4_1_LOGIN: &[u8] = &[
        0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x13, 0x6d, 0x69, 0x6e, 0x65, 0x63, 0x72, 0x61,
        0x66, 0x74, 0x3a, 0x6f, 0x76, 0x65, 0x72, 0x77, 0x6f, 0x72, 0x6c, 0x64, 0x14, 0x0a,
        0x0a, 0x00, 0x01, 0x00, 0x00, 0x13, 0x6d, 0x69, 0x6e, 0x65, 0x63, 0x72, 0x61, 0x66,
        0x74, 0x3a, 0x6f, 0x76, 0x65, 0x72, 0x77, 0x6f, 0x72, 0x6c, 0x64, 0x01, 0x00, 0x00,
        0x00, 0x00, 0x3f, 0x01, 0x00,
    ];

    #[test]
    fn minimal_login_payload_has_expected_shape() {
        let payload = minimal_login_payload(20);
        assert_eq!(payload.len(), 61, "26.4.1 login payload must be 61 bytes");
        assert_eq!(&payload[..4], &1_i32.to_be_bytes());
        assert_eq!(payload[4], 0);
        assert_eq!(payload[5], 1); // one world name
        assert!(payload
            .windows(OVERWORLD.len())
            .any(|w| w == OVERWORLD.as_bytes()));
        assert_eq!(
            &payload[payload.len() - 8..],
            &[1, 0, 0, 0, 0, 0x3f, 1, 0][..]
        );
        let frame = frame_of("minecraft:login", &payload).unwrap();
        let (id, header_len) = qexed_network::split_packet_id(&frame).unwrap();
        assert_eq!(
            id,
            protocol_id_of_packet(779, Stage::Play, Direction::Clientbound, "minecraft:login")
                .unwrap()
        );
        assert_eq!(&frame[header_len..], &payload[..]);
    }

    #[test]
    fn minimal_login_payload_matches_26_4_1_stream_codec() {
        let payload = minimal_login_payload(20);
        assert_eq!(payload.len(), 61);
        assert_eq!(&payload[..], EXPECTED_26_4_1_LOGIN);

        let mut cur = Cursor::new(&payload);
        // ClientboundLoginPacket.STREAM_CODEC
        assert_eq!(cur.i32_be(), 1); // 1. playerId (INT)
        assert!(!cur.bool()); // 2. hardcore (BOOL)
        assert_eq!(cur.varint(), 1); // 3. levels count
        assert_eq!(cur.string(), OVERWORLD); // levels[0]
        assert_eq!(cur.varint(), 20); // 4. maxPlayers (VAR_INT)
        assert_eq!(cur.varint(), 10); // 5. chunkRadius (VAR_INT)
        assert_eq!(cur.varint(), 10); // 6. simulationDistance (VAR_INT)
        assert!(!cur.bool()); // 7. reducedDebugInfo (BOOL)
        assert!(cur.bool()); // 8. showDeathScreen (BOOL)
        assert!(!cur.bool()); // 9. doLimitedCrafting (BOOL)
        // 10. CommonPlayerSpawnInfo.STREAM_CODEC
        assert_eq!(cur.varint(), 0); // 10.1 dimensionType (holderRegistry ID)
        assert_eq!(cur.string(), OVERWORLD); // 10.2 dimension
        assert_eq!(cur.varint(), 1); // 10.3 gameType (creative)
        assert_eq!(cur.varint(), 0); // 10.4 previousGameType (OPTIONAL_VAR_INT 空)
        assert!(!cur.bool()); // 10.5 isFlat (BOOL)
        assert!(!cur.bool()); // 10.6 lastDeathLocation (BOOL 0 = 空)
        assert_eq!(cur.varint(), 0); // 10.7 portalCooldown (VAR_INT)
        assert_eq!(cur.varint(), 63); // 10.8 seaLevel (VAR_INT)
        assert!(cur.bool()); // 11. onlineMode (BOOL)
        assert!(!cur.bool()); // 12. enforcesSecureChat (BOOL)
        assert_eq!(
            cur.remaining(),
            0,
            "26.4.1 ClientboundLoginPacket must consume all 61 bytes"
        );
    }

    #[test]
    fn initial_play_baseline_is_single_login_for_non_340() {
        let settings = ServerSettings {
            max_players: 20,
            ..ServerSettings::default()
        };
        for protocol in [764, 772, 777, 778, 779] {
            let baseline = initial_play_baseline(protocol, &settings);
            assert_eq!(baseline.len(), 1, "protocol {protocol} must stay single-frame");
            assert_eq!(baseline[0].0, "minecraft:login");
            assert_eq!(baseline[0].1.as_slice(), EXPECTED_26_4_1_LOGIN);
        }
    }

    #[test]
    fn initial_play_baseline_for_legacy_play_has_2_frames() {
        let settings = ServerSettings {
            max_players: 20,
            ..ServerSettings::default()
        };
        for &protocol in LEGACY_PLAY_PROTOCOLS {
            let baseline = initial_play_baseline(protocol, &settings);
            assert_eq!(baseline.len(), 2, "protocol {protocol} must have exactly 2 frames");
            assert_eq!(baseline[0].0, "minecraft:login");
            assert_eq!(baseline[0].1.as_slice(), EXPECTED_26_4_1_LOGIN);
            assert_eq!(baseline[1].0, "minecraft:player_position");
            assert_eq!(baseline[1].1.len(), 61);
        }
    }

    #[test]
    fn initial_play_baseline_for_340_has_13_frames() {
        let settings = ServerSettings {
            max_players: 20,
            ..ServerSettings::default()
        };
        let baseline = initial_play_baseline(340, &settings);
        let expected: &[(&str, usize)] = &[
            ("minecraft:login", 61),
            ("minecraft:player_position", 61),
            ("minecraft:level_chunk_with_light", 16),
            ("minecraft:set_default_spawn_position", 36),
            ("minecraft:player_abilities", 9),
            ("minecraft:set_health", 9),
            ("minecraft:set_held_slot", 1),
            ("minecraft:custom_payload", 15),
            ("minecraft:keep_alive", 8),
            ("minecraft:entity_event", 5),
            ("minecraft:container_set_content", 4),
            ("minecraft:player_info_update", 2),
            ("minecraft:game_event", 5),
        ];
        assert_eq!(baseline.len(), expected.len());
        for i in 0..expected.len() {
            let (name, payload) = &baseline[i];
            let (want_name, want_len) = expected[i];
            assert_eq!(*name, want_name);
            assert_eq!(payload.len(), want_len, "payload size for {name}");
            assert!(
                id_of_779_play_clientbound(name).is_some(),
                "779 baseline must have id for {name}"
            );
        }
        assert_eq!(baseline[0].1.as_slice(), EXPECTED_26_4_1_LOGIN);
        assert_eq!(
            &baseline[1].1,
            &hex_bytes(concat!(
                "01",
                "0000000000000000",
                "4050000000000000",
                "0000000000000000",
                "000000000000000000000000000000000000000000000000",
                "0000000000000000",
                "00000000",
            ))
        );
    }

    fn id_of_779_play_clientbound(name: &str) -> Option<i32> {
        protocol_id_of_packet(779, Stage::Play, Direction::Clientbound, name)
    }

    fn hex_bytes(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect()
    }
}
