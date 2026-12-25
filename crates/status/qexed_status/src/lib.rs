//! qexed_status：服务端共享配置 [`ServerSettings`] 与 Status 阶段（服务器列表 ping）流程。
//!
//! 流程（4..=779 全版本布局一致）：
//! 1. 读 `minecraft:status_request`（空包）；
//! 2. 回复 `minecraft:status_response`（JSON 文本）；
//! 3. 在 `io_timeout` 内等待 `minecraft:ping_request{time}`，收到则回 `minecraft:pong_response{time}`；
//!    连接关闭 / 超时 / 客户端直接断开 → 正常结束。
//!
//! 所有包 ID 均通过 `qexed_packet_id_table`（`PacketSink::packet_id` / `send_by_name`）按当前协议查询，
//! 不硬编码。

use std::ops::RangeInclusive;
use std::sync::Arc;
use std::time::Duration;

use bytes::BytesMut;
use qexed_network::error::TcpConnectError;
use qexed_network::{Direction, PacketSink, PacketStream, Stage};
use qexed_packet::error::PacketError;
use qexed_packet::{PacketCodec, PacketReader};
use qexed_protocol::ServerVersion;
use tokio::io::{AsyncRead, AsyncWrite};

pub mod hooks;

pub use hooks::{NoopStatusHooks, StatusHooks};

// ─────────────────────────── 共享配置 ───────────────────────────

/// 服务端流程共享配置（status / login / configuration / door 共用，放本叶子 crate 避免环依赖）。
#[derive(Debug, Clone)]
pub struct ServerSettings {
    /// MOTD 文本（status JSON `description.text`）。
    pub motd: String,
    /// 最大玩家数（status JSON `players.max`）。
    pub max_players: u32,
    /// 是否启用正版在线认证。
    pub online_mode: bool,
    /// 压缩阈值；`>= 0` 启用（0 合法），负数关闭（login 不发压缩包）。
    pub compression_threshold: i32,
    /// 支持的协议号闭区间（默认 4..=779，覆盖 1.7.2..26.4.1 全部 54 个协议）。
    pub supported_protocols: RangeInclusive<i32>,
    /// 进入 Configuration 阶段后立即踢出时的提示文案。
    pub kick_message: String,
    /// 读取单个数据包（status / login 阶段）的超时时间。
    pub io_timeout: Duration,
    /// 在线模式会话校验（`verify_session`）的超时时间。
    pub session_verify_timeout: Duration,
    /// 服务端主 MC 版本（默认 779 / 26.4.1，未显式覆盖）。
    ///
    /// 插件可通过 `CoreSdk::set_primary_protocol` / `set_primary_game_version` 修改
    /// （仅允许 `qexed_protocol` 支持的版本）；显式设置后 Status JSON 的
    /// `version.name`/`version.protocol` 报告主版本，未设置时保持按客户端协议回显。
    pub server_version: Arc<ServerVersion>,
    /// Velocity modern forwarding（`Some` 时登录期发送 `minecraft:custom_query`
    /// 并在 `velocity:player_info` 上校验 HMAC-SHA256、采用转发档案，跳过本地认证）。
    pub velocity_forwarding: Option<VelocityForwarding>,
}

/// Velocity modern forwarding 配置（对应 `config/paper-global.yml` 的
/// `proxies.velocity`：`enabled: true` + `forwarding-mode: modern` + 非空 `secret`）。
///
/// `None`（[`ServerSettings::velocity_forwarding`] 默认）表示未启用代理转发，
/// 登录行为与旧版完全一致（按 `online_mode` 走离线/正版校验）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VelocityForwarding {
    /// 与代理端 `forwarding.secret` 相同的共享密钥。
    pub secret: String,
}

impl Default for ServerSettings {
    fn default() -> Self {
        Self {
            motd: "A Qexed Server".to_string(),
            max_players: 20,
            online_mode: true,
            compression_threshold: 256,
            supported_protocols: 4..=779,
            kick_message: "This server is not accepting players yet.".to_string(),
            io_timeout: Duration::from_secs(10),
            session_verify_timeout: Duration::from_secs(15),
            server_version: Arc::new(ServerVersion::default_server()),
            velocity_forwarding: None,
        }
    }
}

// ─────────────────────────── 错误 ───────────────────────────

/// Status 阶段错误。
#[derive(Debug, thiserror::Error)]
pub enum StatusError {
    #[error("network error: {0}")]
    Network(#[from] TcpConnectError),
    #[error(transparent)]
    ProtocolVersion(#[from] qexed_network::ProtocolVersionError),
    #[error("decode error: {0}")]
    Decode(#[from] PacketError),
    #[error("timed out waiting for {0}")]
    Timeout(&'static str),
    #[error("connection closed while waiting for {0}")]
    Closed(&'static str),
    #[error("unexpected packet while waiting for {expected_name}: expected id {expected}, got {actual}")]
    UnexpectedPacket {
        expected_name: &'static str,
        expected: i32,
        actual: i32,
    },
    #[error("malformed packet frame (invalid packet id VarInt)")]
    MalformedFrame,
}

// ─────────────────────────── 帧解析辅助 ───────────────────────────

/// 拆出「包 ID VarInt + 包体」。
fn split_frame(frame: &BytesMut) -> Result<(i32, &[u8]), StatusError> {
    let (id, header_len) = qexed_network::split_packet_id(frame)
        .map_err(|_| StatusError::MalformedFrame)?;
    Ok((id, &frame[header_len..]))
}

fn decode_payload<T: PacketCodec>(payload: &[u8]) -> Result<T, StatusError> {
    let mut slice = payload;
    let mut reader = PacketReader::new(&mut slice);
    Ok(reader.deserialize::<T>()?)
}

async fn read_frame_timeout<R: AsyncRead + Unpin>(
    packets: &mut PacketStream<R>,
    dur: Duration,
    what: &'static str,
) -> Result<Option<BytesMut>, StatusError> {
    match tokio::time::timeout(dur, packets.read_packet()).await {
        Err(_) => Err(StatusError::Timeout(what)),
        Ok(Ok(frame)) => Ok(frame),
        Ok(Err(err)) => Err(StatusError::Network(err)),
    }
}

// ─────────────────────────── Status 流程 ───────────────────────────

/// 处理一次 Status 阶段会话（调用前 `sink`/`packets` 共享的协议号已由 door 设置）。
///
/// - `status_request` 不合法 / 超时 / 连接关闭 → 返回对应错误；
/// - 已回复 `status_response` 后：等待 `ping_request` 并回复 `pong_response`；
///   若等待超时、对端关闭或读取失败 → 视为正常结束返回 `Ok(())`；
///   若收到其它包 ID → 返回 [`StatusError::UnexpectedPacket`]。
pub async fn handle_status<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    packets: &mut PacketStream<R>,
    sink: &mut PacketSink<W>,
    settings: &ServerSettings,
) -> Result<(), StatusError> {
    handle_status_with_hooks(packets, sink, settings, &NoopStatusHooks).await
}

/// 带插件钩子的 [`handle_status`]。
///
/// 钩子可改写 `status_response` JSON 与 `pong_response` 回显时间；
/// 传入 [`NoopStatusHooks`] 时与 [`handle_status`] 行为完全一致。
pub async fn handle_status_with_hooks<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    packets: &mut PacketStream<R>,
    sink: &mut PacketSink<W>,
    settings: &ServerSettings,
    hooks: &dyn StatusHooks,
) -> Result<(), StatusError> {
    use qexed_protocol::packets::ping_request::PingRequest1_20_2StatusServerbound;
    use qexed_protocol::packets::pong_response::PongResponse1_20_2StatusClientbound;
    use qexed_protocol::packets::status_request::StatusRequest1_20_2StatusServerbound;
    use qexed_protocol::packets::status_response::StatusResponse1_20_2StatusClientbound;

    // 1) status_request
    let expected_id = sink.packet_id("minecraft:status_request", Stage::Status, Direction::Serverbound)?;
    let frame = read_frame_timeout(packets, settings.io_timeout, "status_request")
        .await?
        .ok_or(StatusError::Closed("status_request"))?;
    let (id, payload) = split_frame(&frame)?;
    if id != expected_id {
        return Err(StatusError::UnexpectedPacket {
            expected_name: "minecraft:status_request",
            expected: expected_id,
            actual: id,
        });
    }
    let _request: StatusRequest1_20_2StatusServerbound = decode_payload(payload)?;

    // 2) status_response
    let client_protocol = sink.effective_protocol()? as i32;
    // 默认按客户端协议回显（54 协议多版本兼容）；插件显式设置主版本后报告服务端主版本。
    let protocol = if settings.server_version.is_explicit() {
        settings.server_version.primary()
    } else {
        client_protocol
    };
    let game_version = qexed_protocol::game_version_of_protocol(protocol)
        .unwrap_or("unknown")
        .to_string();
    let mut body = serde_json::json!({
        "version": {
            "name": game_version,
            "protocol": protocol,
        },
        "players": {
            "max": settings.max_players,
            "online": 0,
            "sample": [],
        },
        "description": {
            "text": settings.motd,
        },
        "enforcesSecureChat": false,
    });
    hooks.on_status_response(protocol, &mut body);
    sink.send_by_name(
        "minecraft:status_response",
        Stage::Status,
        Direction::Clientbound,
        StatusResponse1_20_2StatusClientbound {
            json_response: body.to_string(),
        },
    )
    .await?;
    sink.flush().await?;

    // 3) 可选 ping：EOF / 超时 / 读取错误均视为正常结束。
    let expected_ping_id = sink.packet_id("minecraft:ping_request", Stage::Status, Direction::Serverbound)?;
    let next = match read_frame_timeout(packets, settings.io_timeout, "ping_request").await {
        Ok(Some(frame)) => frame,
        Ok(None) => return Ok(()),
        Err(StatusError::Timeout(_)) => return Ok(()),
        Err(StatusError::Network(_)) => return Ok(()),
        Err(err) => return Err(err),
    };
    let (id, payload) = split_frame(&next)?;
    if id != expected_ping_id {
        return Err(StatusError::UnexpectedPacket {
            expected_name: "minecraft:ping_request",
            expected: expected_ping_id,
            actual: id,
        });
    }
    let mut ping: PingRequest1_20_2StatusServerbound = decode_payload(payload)?;
    hooks.on_ping(protocol, &mut ping.time);
    sink.send_by_name(
        "minecraft:pong_response",
        Stage::Status,
        Direction::Clientbound,
        PongResponse1_20_2StatusClientbound { time: ping.time },
    )
    .await?;
    sink.flush().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_settings_match_spec() {
        let s = ServerSettings::default();
        assert_eq!(s.motd, "A Qexed Server");
        assert_eq!(s.max_players, 20);
        assert!(s.online_mode);
        assert_eq!(s.compression_threshold, 256);
        assert_eq!(s.supported_protocols, 4..=779);
        assert_eq!(s.kick_message, "This server is not accepting players yet.");
        assert_eq!(s.io_timeout, Duration::from_secs(10));
        assert_eq!(s.session_verify_timeout, Duration::from_secs(15));
    }

    #[test]
    fn split_frame_reads_varint_id_and_payload() {
        // id = 1, payload = [0xAA, 0xBB]
        let frame = BytesMut::from(&[0x01_u8, 0xAA, 0xBB][..]);
        let (id, payload) = split_frame(&frame).unwrap();
        assert_eq!(id, 1);
        assert_eq!(payload, &[0xAA, 0xBB]);

        // 两字节 VarInt id = 300 (0xAC 0x02)
        let frame = BytesMut::from(&[0xAC_u8, 0x02, 0x07][..]);
        let (id, payload) = split_frame(&frame).unwrap();
        assert_eq!(id, 300);
        assert_eq!(payload, &[0x07]);

        // 非法（5 字节均带续位）
        let frame = BytesMut::from(&[0x80_u8; 5][..]);
        assert!(matches!(split_frame(&frame), Err(StatusError::MalformedFrame)));
    }

    #[test]
    fn split_frame_rejects_fifth_byte_overflow() {
        for bad in [
            &[0xff_u8, 0xff, 0xff, 0xff, 0x10][..],
            &[0xff, 0xff, 0xff, 0xff, 0x7f][..],
        ] {
            assert!(matches!(
                split_frame(&BytesMut::from(bad)),
                Err(StatusError::MalformedFrame)
            ));
        }
        let frame = BytesMut::from(&[0xff_u8, 0xff, 0xff, 0xff, 0x0f][..]);
        let (id, payload) = split_frame(&frame).unwrap();
        assert_eq!(id, -1);
        assert!(payload.is_empty());
    }
}
