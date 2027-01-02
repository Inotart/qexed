//! qexed_login：Login 阶段全版本流程（协议 4..=779，1.7.2..26.4.1）。
//!
//! 按协议分三段：
//!
//! - **4..=763（无 Configuration 阶段）**：读 `minecraft:hello` 解出用户名；
//!   离线模式直接、在线模式先走旧 RSA 加密握手 + 会话校验。属于 [`DIRECT_PLAY_PROTOCOLS`]
//!   全部 38 个协议（340 + P0 107..578 的 20 个 + P1 735..763 的 14 个 +
//!   P2 G1/G2 的 4/5/47）走原生直进 Play 流程：可选 `login_compression`（仅协议 >= 47，
//!   4/5 的 ID 表无该包，跳过压缩）→ `login_finished`（`send_login_finished_legacy_play`
//!   按协议选 `LoginFinishedLayout1/2/3`，CB ID=2）→ 直接返回 [`LoginOutcome::EnteredPlay`]
//!   （客户端不发 `login_acknowledged`）。
//! - **764..=777（Configuration 阶段旧登录流程）**：
//!   `hello` →（在线：`hello` CB 加密请求 → `key` SB → RSA 解密 → 双向 AES → 会话校验）
//!   → 可选 `login_compression` → `login_finished` → `login_acknowledged`；
//!   成功后返回 [`LoginOutcome::EnteredConfiguration`]，由调用方经含 `ProtocolStepLegacy`
//!   的转译链完成 779 基准 Configuration → Play（无配置阶段踢出）。
//! - **778..=779（26.4 X25519/HKDF 新登录流程）**：
//!   `hello` → `key` CB（salt/server_name/X25519 公钥/should_authenticate）→
//!   `key` SB（client_key + integrity signature）→ 派生会话密钥并校验签名 →
//!   在线校验 `authentication_digest` → `apply_options{ENCRYPTION}` → `options_applied` →
//!   分方向 AES 加密 → 可选 `setup_compression`（仅宣告阈值）→
//!   `login_finished{game_profile, session_id, options}` → `login_acknowledged` →
//!   若启用压缩则在 ack 之后才激活压缩，返回 [`LoginOutcome::EnteredConfiguration`]。
//!
//! 所有错误路径都会尽力发送 `minecraft:login_disconnect`（JSON 文本 `{"text": reason}`，
//! 走当前连接的明文/加密/压缩状态）后返回 [`LoginError`]。
//!
//! 各版本线格式布局统一取自 `qexed_protocol::packets` 的生成布局结构（`HelloLayout*` /
//! `KeyLayout*` / `LoginFinishedLayout*`），包 ID 全部经 `PacketSink::packet_id` 按协议查表。

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use bytes::BytesMut;
use qexed_auth::{
    AuthError, Authenticator, DEFAULT_SERVER_NAME, SessionKeyPair, create_salt,
    derive_server_session, offline_profile, random_verify_token,
};
use qexed_network::error::TcpConnectError;
use qexed_network::{ConnectionState, Direction, PacketSink, PacketStream, Stage};
use qexed_packet::error::PacketError;
use qexed_packet::net_types::{ByteArray, Either, GameProfile, VarInt};
use qexed_packet::{PacketCodec, PacketReader};
use qexed_protocol::net_extra::ShortByteArray;
use qexed_status::ServerSettings;
use tokio::io::{AsyncRead, AsyncWrite};
use uuid::Uuid;

pub mod hooks;
pub mod velocity;

pub use hooks::{LoginHooks, NoopLoginHooks};

/// 4..=763 全部 38 个「Login 原生直进 Play」协议集合
/// （P2 G1/G2 4/5/47 + 340 + P0 G3..G6 共 20 个 + P1 NBT 族 G7..G13 共 14 个）。
pub const DIRECT_PLAY_PROTOCOLS: &[i32] = &[
    4, 5, 47, 107, 108, 109, 110, 210, 315, 316, 335, 338, 340, 393, 401, 404, 477, 480, 485,
    490, 498, 573, 575, 578, 735, 736, 751, 753, 754, 755, 756, 757, 758, 759, 760, 761, 762,
    763,
];

// ─────────────────────────── 错误 / 返回 ───────────────────────────

/// Login 阶段错误。
#[derive(Debug, thiserror::Error)]
pub enum LoginError {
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
    #[error("authentication failed: {0}")]
    Auth(#[from] AuthError),
    #[error("unsupported protocol version: {0}")]
    UnsupportedProtocol(i32),
    #[error("malformed packet frame (invalid packet id VarInt)")]
    MalformedFrame,
    /// 26.4 `key` SB 中的 `signature` 与派生的 `integrity_digest` 不一致。
    #[error("Invalid key signature")]
    InvalidKeySignature,
    /// 1.19/1.19.2 `key` SB 的 `crypto` 选择了 `LegacySignature` 分支（无 verify_token，无法完成登录）。
    #[error("unsupported key exchange: signed challenge is not supported")]
    UnsupportedKeyExchange,
    /// 内部状态提交点拒绝非法跃迁或底层加密安装失败（正常情况下不可达）。
    #[error(transparent)]
    StateCommit(#[from] LoginStateError),
    /// 插件在 [`LoginHooks::on_login_begin`] 中拒绝登录。
    #[error("login rejected: {0}")]
    Rejected(String),
    /// Velocity modern forwarding 查询失败（无应答、签名错误、协议不支持等）。
    #[error("velocity forwarding failed: {0}")]
    VelocityForwarding(String),
}

impl LoginError {
    /// 发送给客户端的断开文案（`login_disconnect.reason` 的 `{"text": ...}` 内容）。
    pub fn disconnect_text(&self) -> String {
        match self {
            LoginError::UnsupportedProtocol(_) => "Unsupported protocol version".to_string(),
            // 会话服务器传输失败：与 Paper `multiplayer.disconnect.authservers_down` 对齐，
            // 同时避免把 HTTP 传输错误（含请求 URL 中的 serverId=authenticationDigest）回显给客户端。
            LoginError::Auth(AuthError::SessionServerUnavailable | AuthError::Http(_)) => {
                "Authentication servers are down".to_string()
            }
            // 不向客户端泄露验签/解析细节，统一给出 Paper 风格的代理要求。
            LoginError::VelocityForwarding(_) => {
                "This server requires you to connect with Velocity.".to_string()
            }
            other => other.to_string(),
        }
    }
}

/// Login 阶段正常结束时的结果。
///
/// 若启用了 Velocity modern forwarding，验签通过后的玩家真实远端地址通过
/// [`LoginHooks::on_forwarded_address`] 在最终档案确定后传递给宿主/插件；
/// 本枚举保持既有变体形状不变以兼容现有构造点与调用方。
#[derive(Debug, Clone, PartialEq)]
pub enum LoginOutcome {
    /// [`DIRECT_PLAY_PROTOCOLS`] 中的协议：已发 `login_finished`，客户端收到后立即切 Play
    /// （无 `login_acknowledged`）；调用方注册对应 `Stage::Play` 转译器后以 779 基准调用
    /// `qexed_play::handle_play`（340 用 `ProtocolStep340`，其余用 `ProtocolStepLegacyPlay`）。
    EnteredPlay(GameProfile),
    /// 764..=779：已收到 `login_acknowledged`，进入 Configuration 阶段；
    /// 调用方按协议分流：778/779 走 26.4 基准 Configuration 进 Play，764..=777 经
    /// `ProtocolStepLegacy` 转译链走 779 基准 Configuration 进 Play（全部进 Play）。
    EnteredConfiguration(GameProfile),
    /// 4..=763 中不在 [`DIRECT_PLAY_PROTOCOLS`] 的协议（当前为空集，4..=779 全段进 Play，
    /// 仅保留防御性兜底路径）：已在 Login 阶段发送 `login_disconnect` 并应关闭连接。
    Disconnected,
}

// ─────────────────────────── 单一状态提交点（防御性加固） ───────────────────────────
//
// 所有对共享 `ConnectionState` 的压缩/加密写操作都收敛到 [`LoginStateCommit`]，
// 由它按「声明—确认—生效」的阶段机统一提交，避免未来出现「一边发 sink.send、
// 一边另行 set_*」导致的状态不一致。提交点**不改变任何时序**：
//
// | 流程 | 提交方法 | 发生时机（与加固前逐字一致） |
// |---|---|---|
// | 4..=777 在线 | `enable_legacy_encryption` | 收到 `key` SB、RSA 解密并校验 verify_token 之后 |
// | 340 压缩 | `activate_legacy_compression` | 发出 `login_compression` 之后立即设置阈值 |
// | 764..=777 压缩 | `activate_legacy_compression` | 发出 `login_compression` 之后立即设置阈值 |
// | 778..=779 加密 | `on_options_applied` → `enable_directional_encryption` | 收到 `options_applied` 之后启用分方向 AES |
// | 778..=779 压缩宣告 | `declare_26_4_compression` | 发出 `setup_compression` 之后，**不修改** ConnectionState |
// | 778..=779 压缩生效 | `activate_26_4_compression` | 收到 `login_acknowledged` 之后才设置阈值 |

/// 登录流程的协议阶段（用于约束压缩/加密状态提交的合法跃迁）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginPhase {
    /// 明文、无压缩（登录阶段起点）。
    Plain,
    /// 旧 RSA 双向加密已生效（4..=777 在线模式）。
    LegacyEncrypted,
    /// 旧流程 `login_compression` 发出后立即激活压缩（340、764..=777）。
    LegacyCompressionActive,
    /// 26.4 已收到 `options_applied`，尚未安装分方向加密。
    OptionsApplied,
    /// 26.4 分方向 AES 已生效（`options_applied` 之后）。
    DirectionalEncrypted,
    /// 26.4 `setup_compression` 已宣告，但共享状态阈值仍为 `None`（仍走非压缩帧）。
    CompressionDeclared,
    /// 26.4 收到 `login_acknowledged` 后压缩阈值才激活。
    CompressionActive,
}

/// 状态提交点拒绝的非法操作。
#[derive(Debug, thiserror::Error)]
pub enum LoginStateError {
    #[error("invalid login state transition: {from:?} -> {to:?}")]
    InvalidTransition { from: LoginPhase, to: LoginPhase },
    #[error("compression threshold must be >= 0: {0}")]
    NegativeCompressionThreshold(i32),
    #[error("network error: {0}")]
    Network(#[from] TcpConnectError),
}

/// 登录期间压缩/加密状态的唯一提交入口。
///
/// 持有与 `PacketStream`/`PacketSink` 共享的 [`ConnectionState`] 句柄，每个方法先校验
/// 当前 [`LoginPhase`] 是否允许跃迁，再执行（若需要）唯一一次 `ConnectionState` 写操作，
/// 成功后才推进阶段；非法跃迁返回 [`LoginStateError::InvalidTransition`] 且不改动共享状态。
/// 通过 [`Self::phase`] 可查询当前阶段供测试与日志使用（不影响 `PacketSink` / `ConnectionState` API）。
#[derive(Debug)]
pub struct LoginStateCommit {
    state: ConnectionState,
    phase: LoginPhase,
}

impl LoginStateCommit {
    /// 以登录连接当前的共享状态创建提交点，初始阶段为 [`LoginPhase::Plain`]。
    pub fn new(state: ConnectionState) -> Self {
        Self {
            state,
            phase: LoginPhase::Plain,
        }
    }

    /// 当前协议阶段（供测试/日志查询）。
    pub fn phase(&self) -> LoginPhase {
        self.phase
    }

    /// 关联的共享连接状态（只读句柄，供测试/日志查询）。
    pub fn connection_state(&self) -> &ConnectionState {
        &self.state
    }

    fn check(&self, allowed: &[LoginPhase], to: LoginPhase) -> Result<(), LoginStateError> {
        if allowed.contains(&self.phase) {
            Ok(())
        } else {
            Err(LoginStateError::InvalidTransition {
                from: self.phase,
                to,
            })
        }
    }

    /// 4..=777 在线模式：RSA 解密并校验 `verify_token` 后启用旧双向 AES。
    pub fn enable_legacy_encryption(
        &mut self,
        shared_secret: &[u8],
    ) -> Result<(), LoginStateError> {
        self.check(&[LoginPhase::Plain], LoginPhase::LegacyEncrypted)?;
        self.state.enable_encryption(shared_secret)?;
        self.phase = LoginPhase::LegacyEncrypted;
        Ok(())
    }

    /// 340 / 764..=777：发送 `login_compression` 后立即激活压缩（沿用现状时机）。
    pub fn activate_legacy_compression(&mut self, threshold: i32) -> Result<(), LoginStateError> {
        self.check(
            &[LoginPhase::Plain, LoginPhase::LegacyEncrypted],
            LoginPhase::LegacyCompressionActive,
        )?;
        if threshold < 0 {
            return Err(LoginStateError::NegativeCompressionThreshold(threshold));
        }
        self.state.set_compression_threshold(threshold);
        self.phase = LoginPhase::LegacyCompressionActive;
        Ok(())
    }

    /// 26.4：收到 `options_applied` 的记录（不修改共享状态）。
    pub fn on_options_applied(&mut self) -> Result<(), LoginStateError> {
        self.check(&[LoginPhase::Plain], LoginPhase::OptionsApplied)?;
        self.phase = LoginPhase::OptionsApplied;
        Ok(())
    }

    /// 26.4：在 `options_applied` 之后安装分方向 AES 密钥。
    #[allow(clippy::too_many_arguments)]
    pub fn enable_directional_encryption(
        &mut self,
        outbound_key: &[u8],
        outbound_iv: &[u8],
        inbound_key: &[u8],
        inbound_iv: &[u8],
    ) -> Result<(), LoginStateError> {
        self.check(
            &[LoginPhase::OptionsApplied],
            LoginPhase::DirectionalEncrypted,
        )?;
        self.state.enable_encryption_directional(
            outbound_key,
            outbound_iv,
            inbound_key,
            inbound_iv,
        )?;
        self.phase = LoginPhase::DirectionalEncrypted;
        Ok(())
    }

    /// 26.4：发出 `setup_compression` 后仅记录「已宣告」，**不设置压缩阈值**。
    pub fn declare_26_4_compression(&mut self) -> Result<(), LoginStateError> {
        self.check(
            &[LoginPhase::DirectionalEncrypted],
            LoginPhase::CompressionDeclared,
        )?;
        self.phase = LoginPhase::CompressionDeclared;
        Ok(())
    }

    /// 26.4：收到 `login_acknowledged` 之后才真正激活压缩阈值。
    pub fn activate_26_4_compression(&mut self, threshold: i32) -> Result<(), LoginStateError> {
        self.check(
            &[LoginPhase::CompressionDeclared],
            LoginPhase::CompressionActive,
        )?;
        if threshold < 0 {
            return Err(LoginStateError::NegativeCompressionThreshold(threshold));
        }
        self.state.set_compression_threshold(threshold);
        self.phase = LoginPhase::CompressionActive;
        Ok(())
    }
}

// ─────────────────────────── 帧解析辅助 ───────────────────────────

fn split_frame(frame: &BytesMut) -> Result<(i32, &[u8]), LoginError> {
    let (id, header_len) = qexed_network::split_packet_id(frame)
        .map_err(|_| LoginError::MalformedFrame)?;
    Ok((id, &frame[header_len..]))
}

fn decode_payload<T: PacketCodec>(payload: &[u8]) -> Result<T, LoginError> {
    let mut slice = payload;
    let mut reader = PacketReader::new(&mut slice);
    Ok(reader.deserialize::<T>()?)
}

async fn read_frame_timeout<R: AsyncRead + Unpin>(
    packets: &mut PacketStream<R>,
    dur: Duration,
    what: &'static str,
) -> Result<Option<BytesMut>, LoginError> {
    match tokio::time::timeout(dur, packets.read_packet()).await {
        Err(_) => Err(LoginError::Timeout(what)),
        Ok(Ok(frame)) => Ok(frame),
        Ok(Err(err)) => Err(LoginError::Network(err)),
    }
}

/// 读取下一帧并校验包 ID（按当前协议查表），成功时返回包体（去掉包 ID VarInt）。
async fn read_expected<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    packets: &mut PacketStream<R>,
    sink: &PacketSink<W>,
    settings: &ServerSettings,
    name: &'static str,
    stage: Stage,
    direction: Direction,
    what: &'static str,
) -> Result<BytesMut, LoginError> {
    let expected = sink.packet_id(name, stage, direction)?;
    let frame = read_frame_timeout(packets, settings.io_timeout, what)
        .await?
        .ok_or(LoginError::Closed(what))?;
    let (id, payload) = split_frame(&frame)?;
    if id != expected {
        return Err(LoginError::UnexpectedPacket {
            expected_name: name,
            expected,
            actual: id,
        });
    }
    Ok(BytesMut::from(payload))
}

/// Login 阶段的 Velocity modern forwarding 查询：
/// 发送 `minecraft:custom_query`（`velocity:player_info`，请求 version 1），
/// 读取 `minecraft:custom_query_answer` 并验签解析转发档案。
///
/// 协议 < 393（无 `custom_query` 包）视为不支持；
/// 代理未应答（`data = None`）、`message_id` 不符或验签失败均返回
/// [`LoginError::VelocityForwarding`]。
///
/// 返回完整 [`velocity::ForwardedPlayer`]（含验签通过的 `address`），由调用方经
/// [`LoginHooks::on_forwarded_address`] 传递给宿主。
async fn query_velocity_forwarding<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    packets: &mut PacketStream<R>,
    sink: &mut PacketSink<W>,
    settings: &ServerSettings,
    protocol: i32,
    secret: &str,
) -> Result<velocity::ForwardedPlayer, LoginError> {
    use qexed_packet::net_types::RestBuffer;
    use qexed_protocol::packets::custom_query::CustomQuery1_13_0LoginClientbound;
    use qexed_protocol::packets::custom_query_answer::CustomQueryAnswer1_13_0LoginServerbound;

    if protocol < 393 {
        return Err(LoginError::VelocityForwarding(format!(
            "protocol {protocol} has no login custom_query packet"
        )));
    }

    sink.send_by_name(
        "minecraft:custom_query",
        Stage::Login,
        Direction::Clientbound,
        CustomQuery1_13_0LoginClientbound {
            message_id: VarInt(velocity::VELOCITY_QUERY_MESSAGE_ID),
            channel: velocity::VELOCITY_FORWARDING_CHANNEL.to_string(),
            data: RestBuffer(vec![velocity::VELOCITY_FORWARDING_VERSION as u8]),
        },
    )
    .await?;
    sink.flush().await?;

    let payload = read_expected(
        packets,
        sink,
        settings,
        "minecraft:custom_query_answer",
        Stage::Login,
        Direction::Serverbound,
        "custom_query_answer",
    )
    .await?;
    let answer: CustomQueryAnswer1_13_0LoginServerbound = decode_payload(&payload)?;
    if answer.message_id.0 != velocity::VELOCITY_QUERY_MESSAGE_ID {
        return Err(LoginError::VelocityForwarding(format!(
            "unexpected custom_query message_id {}",
            answer.message_id.0
        )));
    }
    let Some(data) = answer.data else {
        return Err(LoginError::VelocityForwarding(
            "client did not respond to velocity:player_info".to_string(),
        ));
    };
    let forwarded = velocity::parse_velocity_forwarding(&data.0, secret)
        .map_err(|err| LoginError::VelocityForwarding(err.to_string()))?;
    Ok(forwarded)
}

/// 常量时间比较 32 字节摘要。
fn constant_time_eq(a: &[u8; 32], b: &[u8; 32]) -> bool {
    let mut diff = 0_u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

// ─────────────────────────── 断开包 ───────────────────────────

/// 发送 `minecraft:login_disconnect`（`reason` 为 JSON 文本组件 `{"text": reason}`）并 flush。
///
/// 包 ID 与压缩/加密状态均取自 `sink` 当前共享状态；连接已断时返回网络错误，调用方可忽略。
pub async fn send_login_disconnect<W: AsyncWrite + Unpin>(
    sink: &mut PacketSink<W>,
    reason: &str,
) -> Result<(), LoginError> {
    use qexed_protocol::packets::login_disconnect::LoginDisconnectLayout1;

    let reason_json = serde_json::json!({ "text": reason }).to_string();
    sink.send_by_name(
        "minecraft:login_disconnect",
        Stage::Login,
        Direction::Clientbound,
        LoginDisconnectLayout1 {
            reason: reason_json,
        },
    )
    .await?;
    sink.flush().await?;
    Ok(())
}

// ─────────────────────────── Login 流程入口 ───────────────────────────

/// 处理一次 Login 阶段会话。
///
/// - `sink`/`packets` 共享的协议号必须已由调用方设置（`effective_protocol` 可用）；
/// - [`DIRECT_PLAY_PROTOCOLS`]：完成登录并发送 `login_finished` 后返回 [`LoginOutcome::EnteredPlay`]；
/// - 4..=763（除 [`DIRECT_PLAY_PROTOCOLS`]；当前为空集，仅防御性兜底）：
///   发送 `login_disconnect`（`settings.kick_message`）后返回 [`LoginOutcome::Disconnected`]；
/// - 764..=779：完成登录（压缩/加密视配置与协议而定）后返回
///   [`LoginOutcome::EnteredConfiguration`]；
/// - 协议不在 `settings.supported_protocols` 内或任一步失败：尽力发送 `login_disconnect`
///   后返回 [`LoginError`]。
pub async fn handle_login<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    packets: &mut PacketStream<R>,
    sink: &mut PacketSink<W>,
    settings: &ServerSettings,
    authenticator: &Arc<Authenticator>,
    peer_ip: Option<IpAddr>,
) -> Result<LoginOutcome, LoginError> {
    handle_login_with_hooks(
        packets,
        sink,
        settings,
        authenticator,
        peer_ip,
        &NoopLoginHooks,
    )
    .await
}

/// 带插件钩子的 [`handle_login`]。
///
/// 钩子可拒绝登录、改写用户名与游戏档案，并观测成功/失败；
/// 传入 [`NoopLoginHooks`] 时与 [`handle_login`] 行为完全一致。
pub async fn handle_login_with_hooks<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    packets: &mut PacketStream<R>,
    sink: &mut PacketSink<W>,
    settings: &ServerSettings,
    authenticator: &Arc<Authenticator>,
    peer_ip: Option<IpAddr>,
    hooks: &dyn LoginHooks,
) -> Result<LoginOutcome, LoginError> {
    let protocol = sink
        .effective_protocol()
        .map(|protocol| protocol as i32)
        .unwrap_or(-1);
    match handle_login_inner(packets, sink, settings, authenticator, peer_ip, hooks).await {
        Ok(outcome) => {
            hooks.on_login_success(protocol, &outcome);
            Ok(outcome)
        }
        Err(err) => {
            // 走当前连接状态（明文 / 已启用加密；压缩若有）通知客户端，失败则忽略。
            let _ = send_login_disconnect(sink, &err.disconnect_text()).await;
            hooks.on_login_error(protocol, &err);
            Err(err)
        }
    }
}

async fn handle_login_inner<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    packets: &mut PacketStream<R>,
    sink: &mut PacketSink<W>,
    settings: &ServerSettings,
    authenticator: &Arc<Authenticator>,
    peer_ip: Option<IpAddr>,
    hooks: &dyn LoginHooks,
) -> Result<LoginOutcome, LoginError> {
    let protocol = sink.effective_protocol()? as i32;
    if !settings.supported_protocols.contains(&protocol) {
        return Err(LoginError::UnsupportedProtocol(protocol));
    }
    hooks.on_login_begin(protocol).map_err(LoginError::Rejected)?;

    // 单一状态提交点：与 sink/packets 共享同一 ConnectionState，阶段从 Plain 起。
    let mut commit = LoginStateCommit::new(sink.connection_state());

    match protocol {
        4..=763 if DIRECT_PLAY_PROTOCOLS.contains(&protocol) => {
            handle_login_direct_play(
                packets,
                sink,
                &mut commit,
                settings,
                authenticator,
                peer_ip,
                protocol,
                hooks,
            )
            .await
        }
        4..=763 => {
            handle_login_immediate_kick(
                packets,
                sink,
                &mut commit,
                settings,
                authenticator,
                peer_ip,
                protocol,
                hooks,
            )
            .await
        }
        764..=777 => {
            handle_login_with_configuration(
                packets,
                sink,
                &mut commit,
                settings,
                authenticator,
                peer_ip,
                protocol,
                hooks,
            )
            .await
        }
        778..=779 => {
            handle_login_26_4(
                packets,
                sink,
                &mut commit,
                settings,
                authenticator,
                peer_ip,
                protocol,
                hooks,
            )
            .await
        }
        other => Err(LoginError::UnsupportedProtocol(other)),
    }
}

// ─────────────────────────── 读取 hello / 上限 ───────────────────────────

/// 读取 `login_start`（`minecraft:hello` Serverbound）并按协议布局解出用户名。
async fn read_hello_username<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    packets: &mut PacketStream<R>,
    sink: &PacketSink<W>,
    settings: &ServerSettings,
    protocol: i32,
    hooks: &dyn LoginHooks,
) -> Result<String, LoginError> {
    use qexed_protocol::packets::hello::{
        HelloLayout4, HelloLayout5, HelloLayout6, HelloLayout7, HelloLayout8,
    };

    let payload = read_expected(
        packets,
        sink,
        settings,
        "minecraft:hello",
        Stage::Login,
        Direction::Serverbound,
        "login_start",
    )
    .await?;

    let username = match protocol {
        // 1.7.2..1.18.2：仅 username
        4..=758 => decode_payload::<HelloLayout4>(&payload)?.username,
        // 1.19：username + signature
        759 => decode_payload::<HelloLayout5>(&payload)?.username,
        // 1.19.1/1.19.2：username + signature + optional playerUUID
        760 => decode_payload::<HelloLayout6>(&payload)?.username,
        // 1.19.3..1.20.1：username + optional playerUUID
        761..=763 => decode_payload::<HelloLayout7>(&payload)?.username,
        // 1.20.2..26.4.1：username + player_uuid
        764..=779 => decode_payload::<HelloLayout8>(&payload)?.username,
        other => return Err(LoginError::UnsupportedProtocol(other)),
    };
    let mut username = username;
    hooks.on_username(protocol, &mut username);
    Ok(username)
}

// ─────────────────────────── 直进 Play（4..=763 子集） ───────────────────────────

/// [`DIRECT_PLAY_PROTOCOLS`] 中的协议无 Configuration 阶段：`hello` →（在线：旧 RSA）→
/// 可选 `login_compression`（发后立即激活压缩）→ `login_finished`（按协议选布局）→
/// 直接返回 [`LoginOutcome::EnteredPlay`]（客户端不发 `login_acknowledged`）。
#[allow(clippy::too_many_arguments)]
async fn handle_login_direct_play<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    packets: &mut PacketStream<R>,
    sink: &mut PacketSink<W>,
    commit: &mut LoginStateCommit,
    settings: &ServerSettings,
    authenticator: &Arc<Authenticator>,
    peer_ip: Option<IpAddr>,
    protocol: i32,
    hooks: &dyn LoginHooks,
) -> Result<LoginOutcome, LoginError> {
    let username = read_hello_username(packets, sink, settings, protocol, hooks).await?;

    // 启用 Velocity modern forwarding 时由代理完成认证：跳过本地 RSA 加密/会话校验，
    // 直接用转发档案（UUID/用户名/属性）；未启用时保持原 online_mode/离线行为。
    // 转发地址暂存，待 hooks.on_profile 确定最终档案后再经 on_forwarded_address 传递。
    let mut forwarded_address: Option<String> = None;
    let mut profile = if let Some(velocity) = &settings.velocity_forwarding {
        let forwarded =
            query_velocity_forwarding(packets, sink, settings, protocol, &velocity.secret).await?;
        forwarded_address = Some(forwarded.address);
        forwarded.profile
    } else if settings.online_mode {
        online_rsa_auth(
            packets,
            sink,
            commit,
            settings,
            authenticator,
            peer_ip,
            protocol,
            &username,
        )
        .await?
    } else {
        offline_profile(&username)
    };
    hooks.on_profile(protocol, &mut profile);
    hooks
        .on_profile_ready(protocol, &profile)
        .map_err(LoginError::Rejected)?;
    if let Some(address) = forwarded_address.as_deref() {
        hooks.on_forwarded_address(protocol, &profile, address);
    }

    let threshold = settings.compression_threshold;
    // 协议 4/5（1.7.2–1.7.10）的 login.clientbound ID 表不含 minecraft:login_compression，
    // 发送会抛 PacketIdNotFound；1.7 客户端无该包，跳过压缩。47（1.8）保持压缩。
    if protocol >= 47 && threshold >= 0 {
        use qexed_protocol::packets::login_compression::LoginCompressionLayout1;
        sink.send_by_name(
            "minecraft:login_compression",
            Stage::Login,
            Direction::Clientbound,
            LoginCompressionLayout1 {
                threshold: VarInt(threshold),
            },
        )
        .await?;
        commit.activate_legacy_compression(threshold)?;
    }

    send_login_finished_legacy_play(sink, protocol, &profile).await?;
    sink.flush().await?;
    Ok(LoginOutcome::EnteredPlay(profile))
}

/// 发送 4..=763 的 `minecraft:login_finished`（CB id=2，按协议分派 3 种布局）：
/// - `Layout1`（4..578）：`uuid_str:String`（36 位带横杠 `8-4-4-4-12`，`UUID.fromString` 兼容）+ `username:String`；
/// - `Layout2`（735..758）：`uuid:UUID(16B)` + `username:String`；
/// - `Layout3`（759..763）：`uuid:UUID(16B)` + `username:String` + 空 `properties:Array`（count=0）。
async fn send_login_finished_legacy_play<W: AsyncWrite + Unpin>(
    sink: &mut PacketSink<W>,
    protocol: i32,
    profile: &GameProfile,
) -> Result<(), LoginError> {
    use qexed_protocol::packets::login_finished::{
        LoginFinishedLayout1, LoginFinishedLayout2, LoginFinishedLayout3,
    };

    match protocol {
        4..=578 => {
            sink.send_by_name(
                "minecraft:login_finished",
                Stage::Login,
                Direction::Clientbound,
                LoginFinishedLayout1 {
                    uuid_str: profile.uuid.hyphenated().to_string(),
                    username: profile.username.clone(),
                },
            )
            .await?;
        }
        735..=758 => {
            sink.send_by_name(
                "minecraft:login_finished",
                Stage::Login,
                Direction::Clientbound,
                LoginFinishedLayout2 {
                    uuid: profile.uuid,
                    username: profile.username.clone(),
                },
            )
            .await?;
        }
        759..=763 => {
            sink.send_by_name(
                "minecraft:login_finished",
                Stage::Login,
                Direction::Clientbound,
                LoginFinishedLayout3 {
                    game_profile: profile.clone(),
                },
            )
            .await?;
        }
        other => return Err(LoginError::UnsupportedProtocol(other)),
    }
    Ok(())
}

// ─────────────────────────── 4..=763：防御性兜底（当前不可达） ───────────────────────────

/// 当前 4..=779 全覆盖，全部协议真进 Play；本函数已不可达，保留作为防御性兜底。
async fn handle_login_immediate_kick<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    packets: &mut PacketStream<R>,
    sink: &mut PacketSink<W>,
    commit: &mut LoginStateCommit,
    settings: &ServerSettings,
    authenticator: &Arc<Authenticator>,
    peer_ip: Option<IpAddr>,
    protocol: i32,
    hooks: &dyn LoginHooks,
) -> Result<LoginOutcome, LoginError> {
    let username = read_hello_username(packets, sink, settings, protocol, hooks).await?;

    if settings.online_mode {
        // 旧 RSA 流程：发送加密请求 → 读 key 响应 → 启用加密 → 会话校验。
        let _profile = online_rsa_auth(
            packets,
            sink,
            commit,
            settings,
            authenticator,
            peer_ip,
            protocol,
            &username,
        )
        .await?;
    }

    // 防御性兜底（当前不可达）：没有 Configuration 阶段时，直接在 Login 阶段发断开包并关闭，
    // 不发 login_finished。
    send_login_disconnect(sink, &settings.kick_message).await?;
    Ok(LoginOutcome::Disconnected)
}

// ─────────────────────────── 764..=777：旧登录 → Configuration ───────────────────────────

async fn handle_login_with_configuration<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    packets: &mut PacketStream<R>,
    sink: &mut PacketSink<W>,
    commit: &mut LoginStateCommit,
    settings: &ServerSettings,
    authenticator: &Arc<Authenticator>,
    peer_ip: Option<IpAddr>,
    protocol: i32,
    hooks: &dyn LoginHooks,
) -> Result<LoginOutcome, LoginError> {
    let username = read_hello_username(packets, sink, settings, protocol, hooks).await?;

    let mut forwarded_address: Option<String> = None;
    let mut profile = if let Some(velocity) = &settings.velocity_forwarding {
        let forwarded =
            query_velocity_forwarding(packets, sink, settings, protocol, &velocity.secret).await?;
        forwarded_address = Some(forwarded.address);
        forwarded.profile
    } else if settings.online_mode {
        online_rsa_auth(
            packets,
            sink,
            commit,
            settings,
            authenticator,
            peer_ip,
            protocol,
            &username,
        )
        .await?
    } else {
        offline_profile(&username)
    };
    hooks.on_profile(protocol, &mut profile);
    hooks
        .on_profile_ready(protocol, &profile)
        .map_err(LoginError::Rejected)?;
    if let Some(address) = forwarded_address.as_deref() {
        hooks.on_forwarded_address(protocol, &profile, address);
    }

    // 压缩：`login_compression` 本身不压缩，发送后共享状态才启用压缩。
    let threshold = settings.compression_threshold;
    if threshold >= 0 {
        use qexed_protocol::packets::login_compression::LoginCompressionLayout1;
        sink.send_by_name(
            "minecraft:login_compression",
            Stage::Login,
            Direction::Clientbound,
            LoginCompressionLayout1 {
                threshold: VarInt(threshold),
            },
        )
        .await?;
        commit.activate_legacy_compression(threshold)?;
    }

    send_login_finished_legacy(sink, protocol, &profile).await?;
    sink.flush().await?;
    read_login_acknowledged(packets, sink, settings).await?;
    Ok(LoginOutcome::EnteredConfiguration(profile))
}

/// 发送 764..=777 的 `login_finished`（按协议选布局）。
async fn send_login_finished_legacy<W: AsyncWrite + Unpin>(
    sink: &mut PacketSink<W>,
    protocol: i32,
    profile: &GameProfile,
) -> Result<(), LoginError> {
    use qexed_protocol::packets::login_finished::{
        LoginFinishedLayout3, LoginFinishedLayout4, LoginFinishedLayout5,
    };

    match protocol {
        764..=765 | 768..=775 => {
            sink.send_by_name(
                "minecraft:login_finished",
                Stage::Login,
                Direction::Clientbound,
                LoginFinishedLayout3 {
                    game_profile: profile.clone(),
                },
            )
            .await?;
        }
        766..=767 => {
            sink.send_by_name(
                "minecraft:login_finished",
                Stage::Login,
                Direction::Clientbound,
                LoginFinishedLayout4 {
                    game_profile: profile.clone(),
                    strict_error_handling: false,
                },
            )
            .await?;
        }
        776..=777 => {
            sink.send_by_name(
                "minecraft:login_finished",
                Stage::Login,
                Direction::Clientbound,
                LoginFinishedLayout5 {
                    game_profile: profile.clone(),
                    session_id: Uuid::new_v4(),
                },
            )
            .await?;
        }
        other => return Err(LoginError::UnsupportedProtocol(other)),
    }
    Ok(())
}

/// 读取 `login_acknowledged`（空包）；收到即完成 Login 阶段。
async fn read_login_acknowledged<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    packets: &mut PacketStream<R>,
    sink: &PacketSink<W>,
    settings: &ServerSettings,
) -> Result<(), LoginError> {
    use qexed_protocol::packets::login_acknowledged::LoginAcknowledgedLayout1;

    let payload = read_expected(
        packets,
        sink,
        settings,
        "minecraft:login_acknowledged",
        Stage::Login,
        Direction::Serverbound,
        "login_acknowledged",
    )
    .await?;
    let _ack: LoginAcknowledgedLayout1 = decode_payload(&payload)?;
    Ok(())
}

// ─────────────────────────── 旧 RSA 在线认证（4..=777） ───────────────────────────

/// 旧版在线认证：发送加密请求（`minecraft:hello` CB，按协议选 1.7 短数组 / 1.8+ ByteArray /
/// 1.20.5+ `should_authenticate`）→ 读 `minecraft:key` SB（按协议解码）→ RSA 解密 →
/// 共享状态启用双向 AES-128-CFB8 → 带超时的会话校验。
#[allow(clippy::too_many_arguments)]
async fn online_rsa_auth<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    packets: &mut PacketStream<R>,
    sink: &mut PacketSink<W>,
    commit: &mut LoginStateCommit,
    settings: &ServerSettings,
    authenticator: &Arc<Authenticator>,
    peer_ip: Option<IpAddr>,
    protocol: i32,
    username: &str,
) -> Result<GameProfile, LoginError> {
    use qexed_protocol::packets::hello::{HelloLayout1, HelloLayout2, HelloLayout3};
    use qexed_protocol::packets::key::{KeyLayout2, KeyLayout3, KeyLayout4, KeyLayout5};

    let verify_token = random_verify_token();
    let public_key_der = authenticator.public_key_der().to_vec();

    // 1) 加密请求（minecraft:hello Clientbound）
    match protocol {
        4..=5 => {
            sink.send_by_name(
                "minecraft:hello",
                Stage::Login,
                Direction::Clientbound,
                HelloLayout1 {
                    server_id: String::new(),
                    public_key_short: ShortByteArray(public_key_der),
                    verify_token_short: ShortByteArray(verify_token.clone()),
                },
            )
            .await?;
        }
        47..=765 => {
            sink.send_by_name(
                "minecraft:hello",
                Stage::Login,
                Direction::Clientbound,
                HelloLayout2 {
                    server_id: String::new(),
                    public_key: ByteArray(public_key_der),
                    verify_token: ByteArray(verify_token.clone()),
                },
            )
            .await?;
        }
        766..=777 => {
            sink.send_by_name(
                "minecraft:hello",
                Stage::Login,
                Direction::Clientbound,
                HelloLayout3 {
                    server_id: String::new(),
                    public_key: ByteArray(public_key_der),
                    verify_token: ByteArray(verify_token.clone()),
                    should_authenticate: true,
                },
            )
            .await?;
        }
        other => return Err(LoginError::UnsupportedProtocol(other)),
    }
    sink.flush().await?;

    // 2) 客户端加密响应（minecraft:key Serverbound），按协议布局解码出加密的 secret/token
    let payload = read_expected(
        packets,
        sink,
        settings,
        "minecraft:key",
        Stage::Login,
        Direction::Serverbound,
        "encryption_response",
    )
    .await?;

    let (encrypted_secret, encrypted_token) = match protocol {
        4..=5 => {
            let key: KeyLayout2 = decode_payload(&payload)?;
            (key.shared_secret_short.0, key.verify_token_short.0)
        }
        47..=758 => {
            let key: KeyLayout3 = decode_payload(&payload)?;
            (key.shared_secret.0, key.verify_token_legacy.0)
        }
        759..=760 => {
            let key: KeyLayout4 = decode_payload(&payload)?;
            match key.crypto {
                Either::Left(verify) => (key.shared_secret.0, verify.verify_token.0),
                Either::Right(_) => return Err(LoginError::UnsupportedKeyExchange),
            }
        }
        761..=777 => {
            let key: KeyLayout5 = decode_payload(&payload)?;
            (key.shared_secret.0, key.verify_token.0)
        }
        other => return Err(LoginError::UnsupportedProtocol(other)),
    };

    // 3) RSA 解密并校验 verify_token / shared_secret 长度（失败时尚未启用加密）
    let shared_secret =
        authenticator.decrypt_login_key(&encrypted_secret, &encrypted_token, &verify_token)?;

    // 4) 通过单一提交点启用双向加密（读侧与写侧共享同一 ConnectionState）
    commit.enable_legacy_encryption(&shared_secret)?;

    // 5) 会话校验（带超时）；失败时断开包将走已启用的加密发送
    match tokio::time::timeout(
        settings.session_verify_timeout,
        authenticator.verify_session(username, &shared_secret, peer_ip),
    )
    .await
    {
        Err(_) => Err(LoginError::Timeout("session_verify")),
        Ok(Err(err)) => Err(LoginError::Auth(err)),
        Ok(Ok(profile)) => Ok(profile),
    }
}

// ─────────────────────────── 778..=779：26.4 新登录流程 ───────────────────────────

async fn handle_login_26_4<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    packets: &mut PacketStream<R>,
    sink: &mut PacketSink<W>,
    commit: &mut LoginStateCommit,
    settings: &ServerSettings,
    authenticator: &Arc<Authenticator>,
    peer_ip: Option<IpAddr>,
    protocol: i32,
    hooks: &dyn LoginHooks,
) -> Result<LoginOutcome, LoginError> {
    use qexed_protocol::packets::apply_options::ApplyOptionsLayout1;
    use qexed_protocol::packets::key::{KeyLayout1, KeyLayout6};
    use qexed_protocol::packets::login_finished::LoginFinishedLayout6;
    use qexed_protocol::packets::options_applied::OptionsAppliedLayout1;
    use qexed_protocol::packets::setup_compression::SetupCompressionLayout1;

    // 1) hello（username + player_uuid）
    let username = read_hello_username(packets, sink, settings, protocol, hooks).await?;

    // 1.5) Velocity modern forwarding（如启用）：在 hello 之后立即查询并验签，
    // 得到转发档案与真实地址；此时不做本地正版认证，key 交换的 should_authenticate 置 false。
    let mut forwarded_address: Option<String> = None;
    let forwarded_profile = match &settings.velocity_forwarding {
        Some(velocity) => {
            let forwarded =
                query_velocity_forwarding(packets, sink, settings, protocol, &velocity.secret)
                    .await?;
            forwarded_address = Some(forwarded.address);
            Some(forwarded.profile)
        }
        None => None,
    };

    // 2) 生成 X25519 会话密钥对与盐，发送 key CB（明文）
    let key_pair = SessionKeyPair::generate()?;
    let salt = create_salt();
    let server_name = DEFAULT_SERVER_NAME;
    let should_authenticate = settings.online_mode && forwarded_profile.is_none();

    sink.send_by_name(
        "minecraft:key",
        Stage::Login,
        Direction::Clientbound,
        KeyLayout1 {
            salt,
            server_name: server_name.to_string(),
            public_key: ByteArray(key_pair.public_key_der().to_vec()),
            should_authenticate,
        },
    )
    .await?;
    sink.flush().await?;

    // 3) 读 key SB（client_key + integrity signature），派生会话并校验签名
    let payload = read_expected(
        packets,
        sink,
        settings,
        "minecraft:key",
        Stage::Login,
        Direction::Serverbound,
        "encryption_response",
    )
    .await?;
    let response: KeyLayout6 = decode_payload(&payload)?;
    let derived = derive_server_session(
        &key_pair,
        server_name,
        &username,
        &response.client_key.0,
        protocol,
        salt,
        should_authenticate,
    )?;
    if !constant_time_eq(&derived.integrity_digest, &response.signature) {
        // 此时尚未启用加密：外层以明文发送 login_disconnect("Invalid key signature")。
        return Err(LoginError::InvalidKeySignature);
    }

    // 4) 离线档案 / 转发档案 / 在线校验 authentication_digest（此时仍未启用加密，失败为明文断开）
    let mut profile = match forwarded_profile {
        Some(profile) => profile,
        None if should_authenticate => {
            match tokio::time::timeout(
                settings.session_verify_timeout,
                authenticator.verify_session_with_hash(
                    &username,
                    &derived.authentication_digest,
                    peer_ip,
                ),
            )
            .await
            {
                Err(_) => return Err(LoginError::Timeout("session_verify")),
                Ok(Err(err)) => return Err(LoginError::Auth(err)),
                Ok(Ok(profile)) => profile,
            }
        }
        None => offline_profile(&username),
    };
    hooks.on_profile(protocol, &mut profile);
    hooks
        .on_profile_ready(protocol, &profile)
        .map_err(LoginError::Rejected)?;
    if let Some(address) = forwarded_address.as_deref() {
        hooks.on_forwarded_address(protocol, &profile, address);
    }

    // 5) apply_options{ENCRYPTION}（明文）→ 读 options_applied（明文）→ 启用分方向加密。
    sink.send_by_name(
        "minecraft:apply_options",
        Stage::Login,
        Direction::Clientbound,
        ApplyOptionsLayout1 { options: 1 },
    )
    .await?;
    sink.flush().await?;

    let payload = read_expected(
        packets,
        sink,
        settings,
        "minecraft:options_applied",
        Stage::Login,
        Direction::Serverbound,
        "options_applied",
    )
    .await?;
    let _applied: OptionsAppliedLayout1 = decode_payload(&payload)?;
    commit.on_options_applied()?;

    // 服务端 outbound = server_to_client，inbound = client_to_server。
    commit.enable_directional_encryption(
        &derived.server_to_client_key,
        &derived.server_to_client_iv,
        &derived.client_to_server_key,
        &derived.client_to_server_iv,
    )?;

    // 6) setup_compression：仅宣告阈值（加密、未压缩），此帧不启用压缩。
    let compression_enabled = settings.compression_threshold >= 0;
    if compression_enabled {
        sink.send_by_name(
            "minecraft:setup_compression",
            Stage::Login,
            Direction::Clientbound,
            SetupCompressionLayout1 {
                threshold: VarInt(settings.compression_threshold),
            },
        )
        .await?;
        // 只记录宣告阶段：共享状态压缩阈值仍为 None。
        commit.declare_26_4_compression()?;
    }

    // 7) login_finished{game_profile, session_id, options}（加密、未压缩）。
    sink.send_by_name(
        "minecraft:login_finished",
        Stage::Login,
        Direction::Clientbound,
        LoginFinishedLayout6 {
            game_profile: profile.clone(),
            session_id: Uuid::new_v4(),
            options: if compression_enabled { 2 } else { 0 },
        },
    )
    .await?;
    sink.flush().await?;

    // 8) 读 login_acknowledged（加密、未压缩）；之后才启用压缩。
    read_login_acknowledged(packets, sink, settings).await?;
    if compression_enabled {
        commit.activate_26_4_compression(settings.compression_threshold)?;
    }

    Ok(LoginOutcome::EnteredConfiguration(profile))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_frame_reads_varint_id() {
        let frame = BytesMut::from(&[0x00_u8, 0x0A, 0x0B][..]);
        let (id, payload) = split_frame(&frame).unwrap();
        assert_eq!(id, 0);
        assert_eq!(payload, &[0x0A, 0x0B]);

        let frame = BytesMut::from(&[0x80_u8, 0x01, 0x42][..]);
        let (id, payload) = split_frame(&frame).unwrap();
        assert_eq!(id, 128);
        assert_eq!(payload, &[0x42]);

        assert!(matches!(
            split_frame(&BytesMut::from(&[0x80_u8; 5][..])),
            Err(LoginError::MalformedFrame)
        ));
    }

    #[test]
    fn split_frame_rejects_fifth_byte_overflow() {
        for bad in [
            &[0xff_u8, 0xff, 0xff, 0xff, 0x10][..],
            &[0xff, 0xff, 0xff, 0xff, 0x7f][..],
        ] {
            assert!(matches!(
                split_frame(&BytesMut::from(bad)),
                Err(LoginError::MalformedFrame)
            ));
        }
        // 第 5 字节低 4 位合法边界：0xffffffff == -1
        let frame = BytesMut::from(&[0xff_u8, 0xff, 0xff, 0xff, 0x0f][..]);
        let (id, payload) = split_frame(&frame).unwrap();
        assert_eq!(id, -1);
        assert!(payload.is_empty());
    }

    #[test]
    fn send_login_disconnect_is_callable_with_any_writer() {
        fn _assert_sig<W: AsyncWrite + Unpin>() {
            let _ = send_login_disconnect::<W>;
        }
    }

    #[test]
    fn constant_time_eq_matches() {
        let a = [7_u8; 32];
        assert!(constant_time_eq(&a, &a));
        let mut b = a;
        b[31] ^= 1;
        assert!(!constant_time_eq(&a, &b));
    }

    #[test]
    fn disconnect_text_uses_stable_messages() {
        assert_eq!(
            LoginError::UnsupportedProtocol(1).disconnect_text(),
            "Unsupported protocol version"
        );
        assert_eq!(LoginError::InvalidKeySignature.disconnect_text(), "Invalid key signature");
        assert_eq!(
            LoginError::Auth(AuthError::SessionServerUnavailable).disconnect_text(),
            "Authentication servers are down"
        );
        assert!(
            LoginError::Timeout("session_verify")
                .disconnect_text()
                .contains("timed out")
        );
    }
}
