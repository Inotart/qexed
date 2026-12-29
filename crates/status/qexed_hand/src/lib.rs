//! qexed_hand：TCP 入口与流程编排。
//!
//! 每连接流程（共享一个 [`ConnectionState`]，读写两侧同步协议号 / 压缩 / 加密）：
//! 1. 读 `minecraft:intention` 握手（proxy 状态，handshake 包 ID 按参考协议查表）；
//! 2. 校验 `protocol_version` 是否在 `settings.supported_protocols` 内：
//!    - 不支持：`next_state == 2|3` 时按客户端协议发 `login_disconnect` 后关闭；
//!      `next_state == 1` 直接关闭；
//!    - 支持：`accept_client_protocol` 后读写两侧立即按该协议查表；
//! 3. 分流：
//!    - `next_state == 1` → [`qexed_status::handle_status`]；
//!    - `next_state == 2|3` → [`qexed_login::handle_login`] 成功后按协议分流：
//!      779 走 779 基准 Configuration → Play；778 经 `qexed_translate` 默认 IdentityStep
//!      链走同一 779 基准 Configuration → Play；764..=777 经含
//!      `ProtocolStepLegacy` 的转译链完成 779 基准 Configuration → Play（权威快照投影、
//!      764/765 单帧 NBT registry_data 与 Play login 重编码）；
//!      340 无 Configuration，Login 成功后注册含 `ProtocolStep340` 的 `Stage::Play`
//!      转译链，经 779 权威基准 Play 帧投影进入 1.12.2 Play；G1..G13 共 37 个协议
//!      注册 `ProtocolStepLegacyPlay::chain_excluding_for(protocol)` 经同一 779 基准进 Play
//!      （4..=779 全 54 协议无配置阶段踢出）；
//!    - 其它 → 关闭并返回错误。
//!
//! 所有错误路径仅关闭当前连接，不影响 accept 循环。

pub mod hooks;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use bytes::BytesMut;
use qexed_auth::Authenticator;
use qexed_network::error::TcpConnectError;
use qexed_network::{ConnectionState, Direction, PacketSink, PacketStream, Stage};
use qexed_packet::error::PacketError;
use qexed_packet::{PacketCodec, PacketReader};
use qexed_status::ServerSettings;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::task::JoinHandle;

pub use hooks::{ConnectionHooks, NoopConnectionHooks};

/// 握手包 `minecraft:intention` 在全部受支持协议（4..=779）中包 ID 均为 0；
/// proxy 状态下无法按当前协议查表，用固定的参考协议（1.20.2=764）从数据表查询。
const HANDSHAKE_REFERENCE_PROTOCOL: u32 = 764;

// ─────────────────────────── 错误 ───────────────────────────

/// 入口层错误（单个连接的失败只影响该连接）。
#[derive(Debug, thiserror::Error)]
pub enum HandError {
    #[error("network error: {0}")]
    Network(#[from] TcpConnectError),
    #[error(transparent)]
    ProtocolVersion(#[from] qexed_network::ProtocolVersionError),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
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
    #[error("unsupported next_state: {0}")]
    UnsupportedNextState(i32),
    #[error("handshake packet id lookup failed")]
    HandshakeLookup,
    #[error("malformed packet frame (invalid packet id VarInt)")]
    MalformedFrame,
    #[error(transparent)]
    Status(#[from] qexed_status::StatusError),
    #[error(transparent)]
    Login(#[from] qexed_login::LoginError),
    #[error(transparent)]
    Configuration(#[from] qexed_configuration::ConfigurationError),
    #[error(transparent)]
    Play(#[from] qexed_play::PlayError),
}

// ─────────────────────────── 帧解析辅助 ───────────────────────────

fn split_frame(frame: &BytesMut) -> Result<(i32, &[u8]), HandError> {
    let (id, header_len) = qexed_network::split_packet_id(frame)
        .map_err(|_| HandError::MalformedFrame)?;
    Ok((id, &frame[header_len..]))
}

fn decode_payload<T: PacketCodec>(payload: &[u8]) -> Result<T, HandError> {
    let mut slice = payload;
    let mut reader = PacketReader::new(&mut slice);
    Ok(reader.deserialize::<T>()?)
}

async fn read_frame_timeout<R: tokio::io::AsyncRead + Unpin>(
    packets: &mut PacketStream<R>,
    dur: Duration,
    what: &'static str,
) -> Result<Option<BytesMut>, HandError> {
    match tokio::time::timeout(dur, packets.read_packet()).await {
        Err(_) => Err(HandError::Timeout(what)),
        Ok(Ok(frame)) => Ok(frame),
        Ok(Err(err)) => Err(HandError::Network(err)),
    }
}

// ─────────────────────────── Hand ───────────────────────────

/// 监听入口：持有 TcpListener 与共享配置 / 认证器 / 连接钩子。
pub struct Hand {
    listener: TcpListener,
    settings: Arc<ServerSettings>,
    authenticator: Arc<Authenticator>,
    hooks: Arc<dyn ConnectionHooks>,
}

impl Hand {
    /// 绑定监听地址（如 `"127.0.0.1:0"`，随后可用 [`Self::local_addr`] 取实际端口）。
    pub async fn bind(
        addr: &str,
        settings: ServerSettings,
        authenticator: Arc<Authenticator>,
    ) -> Result<Self, HandError> {
        Self::bind_with_hooks(
            addr,
            settings,
            authenticator,
            Arc::new(NoopConnectionHooks),
        )
        .await
    }

    /// 带连接钩子的 [`Self::bind`]。
    pub async fn bind_with_hooks(
        addr: &str,
        settings: ServerSettings,
        authenticator: Arc<Authenticator>,
        hooks: Arc<dyn ConnectionHooks>,
    ) -> Result<Self, HandError> {
        let listener = qexed_network::bind(addr).await?;
        Ok(Self {
            listener,
            settings: Arc::new(settings),
            authenticator,
            hooks,
        })
    }

    /// 实际监听地址（测试传 `127.0.0.1:0` 时可取系统分配端口）。
    pub fn local_addr(&self) -> Result<SocketAddr, HandError> {
        Ok(self.listener.local_addr()?)
    }

    /// 运行 accept 循环直到 `shutdown` 收到 `true`（或发送端被丢弃）。
    ///
    /// 每条连接 `tokio::spawn(handle_connection)`；单连接失败被忽略，不会让服务退出。
    /// 退出时 abort 仍存活的连接任务。
    pub async fn run(self, mut shutdown: watch::Receiver<bool>) -> Result<(), HandError> {
        let Hand {
            listener,
            settings,
            authenticator,
            hooks,
        } = self;

        if *shutdown.borrow() {
            return Ok(());
        }

        let mut handles: Vec<JoinHandle<()>> = Vec::new();
        loop {
            tokio::select! {
                changed = shutdown.changed() => {
                    match changed {
                        Ok(()) => {
                            if *shutdown.borrow() {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                accepted = listener.accept() => {
                    match accepted {
                        Ok((stream, peer)) => {
                            let settings = settings.clone();
                            let authenticator = authenticator.clone();
                            let hooks = hooks.clone();
                            handles.retain(|handle| !handle.is_finished());
                            handles.push(tokio::spawn(async move {
                                if let Err(err) = handle_connection_with_hooks(
                                    stream,
                                    peer,
                                    settings,
                                    authenticator,
                                    hooks.as_ref(),
                                )
                                .await
                                {
                                    log::error!("qexed_hand connection error: {err}");
                                }
                            }));
                        }
                        Err(_err) => {
                            // 单次 accept 失败不让服务退出。
                            continue;
                        }
                    }
                }
            }
        }

        for handle in handles {
            handle.abort();
        }
        Ok(())
    }
}

/// 处理一条客户端连接：handshake → status / (login → [configuration →] play，失败时断开) → 关闭。
///
/// 连接内所有错误路径只会关闭当前连接并返回错误，不会 panic。
pub async fn handle_connection(
    stream: TcpStream,
    peer: SocketAddr,
    settings: Arc<ServerSettings>,
    authenticator: Arc<Authenticator>,
) -> Result<(), HandError> {
    handle_connection_with_hooks(
        stream,
        peer,
        settings,
        authenticator,
        &NoopConnectionHooks,
    )
    .await
}

/// 带连接钩子的 [`handle_connection`]。
///
/// 在连接开始/握手/结束时调用 [`ConnectionHooks`] 观测方法，并把
/// [`ConnectionHooks::packet_hook`] 与各阶段专用钩子接入 Status / Login /
/// Configuration / Play 流程；传入 [`NoopConnectionHooks`] 时行为与
/// [`handle_connection`] 完全一致。
pub async fn handle_connection_with_hooks(
    stream: TcpStream,
    peer: SocketAddr,
    settings: Arc<ServerSettings>,
    authenticator: Arc<Authenticator>,
    hooks: &dyn ConnectionHooks,
) -> Result<(), HandError> {
    hooks.on_connection_open(peer);
    let result =
        handle_connection_inner(stream, peer, settings, authenticator, hooks).await;
    hooks.on_connection_close(peer);
    result
}

async fn handle_connection_inner(
    stream: TcpStream,
    peer: SocketAddr,
    settings: Arc<ServerSettings>,
    authenticator: Arc<Authenticator>,
    hooks: &dyn ConnectionHooks,
) -> Result<(), HandError> {
    use qexed_configuration::{ConfigurationHooks, NoopConfigurationHooks};
    use qexed_login::{LoginHooks, NoopLoginHooks};
    use qexed_play::{NoopPlayHooks, PlayHooks};
    use qexed_protocol::packets::intention::IntentionLayout1;
    use qexed_status::{NoopStatusHooks, StatusHooks};

    let _ = stream.set_nodelay(true);
    let (reader, writer) = tokio::io::split(stream);

    // 读、写两侧必须共享同一个 ConnectionState（协议号 / 压缩 / 加密 / 最大包长）。
    let state = ConnectionState::proxy();
    let mut packets = PacketStream::with_connection_state(reader, state.clone());
    let mut sink = PacketSink::with_connection_state(writer, state.clone());

    // ── 1) Handshake（minecraft:intention）──
    let expected_handshake_id = qexed_packet_id_table::protocol_id_of_packet(
        HANDSHAKE_REFERENCE_PROTOCOL,
        Stage::Handshake,
        Direction::Serverbound,
        "minecraft:intention",
    )
    .ok_or(HandError::HandshakeLookup)?;

    let frame = read_frame_timeout(&mut packets, settings.io_timeout, "intention")
        .await?
        .ok_or(HandError::Closed("intention"))?;
    let (id, payload) = split_frame(&frame)?;
    if id != expected_handshake_id {
        return Err(HandError::UnexpectedPacket {
            expected_name: "minecraft:intention",
            expected: expected_handshake_id,
            actual: id,
        });
    }
    let intention: IntentionLayout1 = decode_payload(payload)?;
    let protocol = intention.protocol_version.0;
    let next_state = intention.next_state.0;
    log::debug!("qexed_hand handshake protocol={protocol} next_state={next_state}");
    hooks.on_handshake(peer, protocol, next_state);
    state.set_packet_hook(hooks.packet_hook());

    // ── 2) 协议支持检查 ──
    if !settings.supported_protocols.contains(&protocol) {
        match next_state {
            // Status 没有断开包：不支持时直接关闭。
            1 => return Ok(()),
            // Login：先把共享 state 绑定到客户端协议，再按该协议查表发送 login_disconnect。
            // 原版客户端在握手后会立即发送 minecraft:hello；先读入并丢弃该帧，避免带着
            // 未读数据关闭 socket 时 TCP RST 吞掉 login_disconnect（真实客户端会看不到原因）。
            2 | 3 => {
                state.accept_client_protocol(protocol)?;
                let _ = tokio::time::timeout(Duration::from_millis(200), packets.read_packet()).await;
                let _ = qexed_login::send_login_disconnect(&mut sink, "Unsupported protocol version").await;
                let _ = sink.flush().await;
                let _ = sink.shutdown().await;
                return Ok(());
            }
            other => return Err(HandError::UnsupportedNextState(other)),
        }
    }

    // 绑定客户端协议：共享 state 立即生效，之后所有查表 / 压缩 / 加密都按该协议。
    state.accept_client_protocol(protocol)?;

    // ── 3) 分流 ──
    match next_state {
        1 => {
            let status_hooks: &dyn StatusHooks =
                hooks.status_hooks().unwrap_or(&NoopStatusHooks);
            qexed_status::handle_status_with_hooks(
                &mut packets,
                &mut sink,
                &settings,
                status_hooks,
            )
            .await?;
            let _ = sink.flush().await;
            let _ = sink.shutdown().await;
            Ok(())
        }
        2 | 3 => {
            let login_hooks: &dyn LoginHooks = hooks.login_hooks().unwrap_or(&NoopLoginHooks);
            let outcome = qexed_login::handle_login_with_hooks(
                &mut packets,
                &mut sink,
                &settings,
                &authenticator,
                Some(peer.ip()),
                login_hooks,
            )
            .await;

            match outcome {
                // 340 与 G1..G13 共 37 个协议：无 Configuration、无 login_acknowledged；
                // Login 完成后注册 Stage::Play 的真实跳转译链，779 基准帧投影为客户端协议帧。
                Ok(qexed_login::LoginOutcome::EnteredPlay(profile)) => {
                    let chain = if protocol == 340 {
                        qexed_translate::ProtocolStep340::chain_excluding()
                    } else {
                        qexed_translate::ProtocolStepLegacyPlay::chain_excluding_for(protocol)
                    };
                    let translator = Arc::new(
                        qexed_translate::NetworkTranslator::with_chain_for_stage(
                            protocol,
                            chain,
                            Stage::Play,
                        ),
                    );
                    state.set_translator(Some(translator.clone()));
                    let play_hooks: &dyn PlayHooks =
                        hooks.play_hooks().unwrap_or(&NoopPlayHooks);
                    qexed_play::handle_play_with_hooks(
                        &mut packets,
                        &mut sink,
                        &profile,
                        protocol,
                        &settings,
                        play_hooks,
                    )
                    .await?;
                    let _ = translator;
                }
                Ok(qexed_login::LoginOutcome::EnteredConfiguration(profile)) => {
                    let configuration_hooks: &dyn ConfigurationHooks =
                        hooks.configuration_hooks().unwrap_or(&NoopConfigurationHooks);
                    let play_hooks: &dyn PlayHooks =
                        hooks.play_hooks().unwrap_or(&NoopPlayHooks);
                    match protocol {
                        // 779：779 原生基准配置流程 → Play。
                        779 => {
                            qexed_configuration::handle_configuration_with_hooks(
                                &mut packets,
                                &mut sink,
                                &settings,
                                &profile,
                                configuration_hooks,
                            )
                            .await?;
                            qexed_play::handle_play_with_hooks(
                                &mut packets,
                                &mut sink,
                                &profile,
                                protocol,
                                &settings,
                                play_hooks,
                            )
                            .await?;
                        }
                        // 778：配置阶段就注册转译器，779 权威帧由钩子按 778 表写出/
                        // 客户端回应按 778 表读入并升级为 779；配置完成后切到 Play 阶段继续。
                        778 => {
                            let translator = Arc::new(
                                qexed_translate::NetworkTranslator::with_default_chain_for_stage(
                                    778,
                                    qexed_packet_id_table::Stage::Configuration,
                                ),
                            );
                            state.set_translator(Some(translator.clone()));
                            qexed_configuration::handle_configuration_with_hooks(
                                &mut packets,
                                &mut sink,
                                &settings,
                                &profile,
                                configuration_hooks,
                            )
                            .await?;
                            translator.set_stage(qexed_packet_id_table::Stage::Play);
                            qexed_play::handle_play_with_hooks(
                                &mut packets,
                                &mut sink,
                                &profile,
                                protocol,
                                &settings,
                                play_hooks,
                            )
                            .await?;
                        }
                        // 764..=777：配置阶段注册含 ProtocolStepLegacy 的转译链，
                        // 779 权威帧由钩子按目标协议快照投影后写出；配置完成后切 Play 阶段继续。
                        764..=777 => {
                            let chain =
                                qexed_translate::ProtocolStepLegacy::chain_excluding_for(protocol);
                            let translator = Arc::new(
                                qexed_translate::NetworkTranslator::with_chain_for_stage(
                                    protocol,
                                    chain,
                                    qexed_packet_id_table::Stage::Configuration,
                                ),
                            );
                            state.set_translator(Some(translator.clone()));
                            qexed_configuration::handle_configuration_with_hooks(
                                &mut packets,
                                &mut sink,
                                &settings,
                                &profile,
                                configuration_hooks,
                            )
                            .await?;
                            translator.set_stage(qexed_packet_id_table::Stage::Play);
                            qexed_play::handle_play_with_hooks(
                                &mut packets,
                                &mut sink,
                                &profile,
                                protocol,
                                &settings,
                                play_hooks,
                            )
                            .await?;
                        }
                        other => {
                            return Err(HandError::Configuration(
                                qexed_configuration::ConfigurationError::UnsupportedProtocol(
                                    other,
                                ),
                            ))
                        }
                    }
                }
                // 兜底：4..=763 现已全量进 Play，Disconnected 分支仅保留兼容。
                Ok(qexed_login::LoginOutcome::Disconnected) => {}
                // 失败路径：handle_login 已尽力发送 login_disconnect；关闭当前连接并上报错误。
                Err(err) => {
                    let _ = sink.flush().await;
                    let _ = sink.shutdown().await;
                    return Err(HandError::Login(err));
                }
            }

            let _ = sink.flush().await;
            let _ = sink.shutdown().await;
            Ok(())
        }
        other => Err(HandError::UnsupportedNextState(other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_frame_reads_varint_id() {
        let frame = BytesMut::from(&[0x00_u8, 0x7F][..]);
        let (id, payload) = split_frame(&frame).unwrap();
        assert_eq!(id, 0);
        assert_eq!(payload, &[0x7F]);

        assert!(matches!(
            split_frame(&BytesMut::from(&[0x80_u8; 5][..])),
            Err(HandError::MalformedFrame)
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
                Err(HandError::MalformedFrame)
            ));
        }
        let frame = BytesMut::from(&[0xff_u8, 0xff, 0xff, 0xff, 0x0f][..]);
        let (id, payload) = split_frame(&frame).unwrap();
        assert_eq!(id, -1);
        assert!(payload.is_empty());
    }
}
