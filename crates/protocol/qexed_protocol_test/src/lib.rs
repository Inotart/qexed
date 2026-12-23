//! qexed_protocol_test：以真实 Minecraft 客户端身份进入服务器并覆盖全版本（4..=779）的测试工具。
//!
//! 本 crate 提供三层能力：
//! 1. [`client::RealClient`]：真实客户端协议状态机（TCP 握手 → Status / Login →
//!    RSA 或 X25519 加密 → 压缩协商 → Configuration → Play），逐帧按
//!    `qexed_packet_id_table` 校验包 ID，解析注册表/tags/Join Game 并发送真实客户端包；
//! 2. [`harness`]：启动本地 `qexed_door` 实例与 Mock 会话校验器，驱动全版本端到端自测；
//! 3. [`headless`]：调用 `headless_client/` 中用 `org.spongepowered.gradle.vanilla`
//!    构建的无头原版 Minecraft 26.4.1 / 1.18.2 / 1.17.1 客户端（不启动窗口，直接驱动原版 Netty
//!    管线、协议注册表/codec、X25519 会话密钥与注册表/维度 NBT 解码器），提供真正来自原版
//!    客户端的进服验证；
//! 4. `src/matrix.rs`：一次性并行全版本矩阵测试（真实客户端 + 原版 codec 诊断 + 映射版无头客户端）；
//! 5. `src/main.rs`：CLI，可连接任意服务器探测，支持单版本、全版本、并行矩阵与 `--self-test`。
//!
//! 除本 crate 的官方 779 oracle 静态测试（`tests/official_779_oracle.rs`）外，
//! `tests/real_client_all_versions.rs` 以真实 TCP 客户端覆盖数据表中的全部 54 个协议，
//! `tests/headless_vanilla_client.rs` 以真正的原版无头客户端验证 26.4.1 / 1.18.2 / 1.17.1
//! 与并行矩阵。

pub mod client;
pub mod harness;
pub mod headless;
pub mod matrix;
pub mod vanilla_oracle;
pub mod versions;
pub mod wire;

use serde::Serialize;

pub use client::{ClientOptions, RealClient};
pub use harness::{MockVerifier, RunningServer, spawn_local_server};
pub use headless::{
    HeadlessClientOptions, HeadlessClientReport, HeadlessMode, ensure_headless_client_built,
    ensure_headless_client_built_for, find_java_25, headless_client_dir, run_headless_client,
    run_headless_client_117, run_headless_client_118,
};
pub use matrix::{MatrixOptions, MatrixReport, MatrixRow, run_parallel_matrix};
pub use versions::{
    MAX_PROTOCOL, MIN_PROTOCOL, PROTOCOL_COUNT, ProtocolFamily, all_supported_protocols,
    protocol_label, resolve_protocol,
};
pub use wire::PacketLog;

/// 探测失败原因。
#[derive(Debug, thiserror::Error)]
pub enum ProbeError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("network error: {0}")]
    Network(#[from] qexed_network::error::TcpConnectError),
    #[error("decode error: {0}")]
    Decode(String),
    #[error("malformed packet frame")]
    MalformedFrame,
    #[error("step timed out waiting for {0}")]
    Timeout(&'static str),
    #[error("server disconnected at {stage}: {reason}")]
    ServerDisconnected { stage: &'static str, reason: String },
    #[error("connection closed while waiting for {0}")]
    UnexpectedEof(&'static str),
    #[error("packet id mismatch for {name} at protocol {protocol} {stage}/{direction}: expected {expected}, got {actual}")]
    PacketIdMismatch {
        protocol: i32,
        stage: &'static str,
        direction: &'static str,
        name: &'static str,
        expected: i32,
        actual: i32,
    },
    #[error("unexpected packet at protocol {protocol} {stage}/{direction}: id={id} name={name:?}")]
    UnexpectedPacket {
        protocol: i32,
        stage: &'static str,
        direction: &'static str,
        id: i32,
        name: Option<String>,
    },
    #[error("protocol validation failed: {0}")]
    InvalidData(i32, String),
    #[error("unsupported protocol: {0}")]
    UnsupportedProtocol(i32),
    #[error("invalid argument: {0}")]
    InvalidArgument(String),
}

impl ProbeError {
    pub fn decode(msg: impl Into<String>) -> Self {
        Self::Decode(msg.into())
    }

    pub fn invalid(protocol: i32, msg: impl Into<String>) -> Self {
        Self::InvalidData(protocol, msg.into())
    }
}

/// 探测模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ProbeMode {
    /// 只做服务器列表查询（status_request + ping）。
    Status,
    /// 以玩家身份登录并进入 Play。
    Login,
    /// 先 Status 再 Login（两条独立连接，模拟真实客户端打开服务器列表后加入）。
    All,
}

/// 登录加密方式（探测报告字段）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum EncryptionKind {
    None,
    /// 4..=777 在线模式：RSA 交换 16 字节共享密钥 + AES-128-CFB8。
    LegacyAes128,
    /// 778..=779：X25519/HKDF 派生分方向密钥 + AES-128-CFB8。
    ModernX25519,
}

/// 客户端登录成功后得到的玩家身份。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlayerIdentity {
    pub username: String,
    pub uuid: String,
    pub properties: usize,
}

/// 探测结果。
#[derive(Debug, Clone, Serialize)]
pub struct ClientReport {
    pub protocol: i32,
    pub game_version: Option<String>,
    pub username: String,
    pub mode: ProbeMode,
    pub requested_online: bool,
    pub outcome: Outcome,
    pub compression_threshold: Option<i32>,
    pub encryption: EncryptionKind,
    pub steps: Vec<String>,
    pub sent: Vec<PacketLog>,
    pub received: Vec<PacketLog>,
    /// 原样捕获的线格式帧（供对应版本原版客户端解码器逐帧验证）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub frames: Vec<crate::wire::CapturedFrame>,
    pub elapsed_ms: u64,
}

/// 探测最终结局。
#[derive(Debug, Clone, Serialize)]
pub enum Outcome {
    Status {
        motd: String,
        version_name: String,
        version_protocol: i32,
        online: u64,
        max: u64,
        ping: i64,
    },
    Joined {
        profile: PlayerIdentity,
        play_packets: Vec<String>,
        keep_alive_sent: bool,
    },
    /// 服务器主动断开（例如不支持的协议、配置踢出、认证失败）。
    Disconnected {
        stage: &'static str,
        reason: String,
    },
}

impl ClientReport {
    /// 是否成功达成目标（Status 得到合法响应，Login 真实进入 Play）。
    pub fn is_success(&self) -> bool {
        matches!(self.outcome, Outcome::Status { .. } | Outcome::Joined { .. })
    }

    pub fn summary(&self) -> String {
        let label = protocol_label(self.protocol);
        match &self.outcome {
            Outcome::Status {
                motd,
                version_protocol,
                online,
                max,
                ping,
                ..
            } => format!(
                "[OK]   {label:<28} status  motd={motd:?} version={version_protocol} players={online}/{max} ping={ping}ms"
            ),
            Outcome::Joined {
                profile,
                play_packets,
                keep_alive_sent,
            } => format!(
                "[OK]   {label:<28} play    user={} uuid={} frames={} keep_alive={} compression={:?} encryption={:?}",
                profile.username,
                profile.uuid,
                play_packets.len(),
                keep_alive_sent,
                self.compression_threshold,
                self.encryption
            ),
            Outcome::Disconnected { stage, reason } => {
                format!("[KICK] {label:<28} {stage}  {reason}")
            }
        }
    }
}
