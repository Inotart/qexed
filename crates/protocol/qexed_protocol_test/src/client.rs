//! 真实客户端协议状态机：以 Minecraft 客户端身份完成握手、登录、配置与进 Play。
//!
//! 与静态查表/oracle 测试不同，本模块发起真实 TCP 连接，按目标协议发送客户端包、
//! 接收并逐字段解析服务端包，完整协商加密与压缩，最终进入 Play 并发送真实客户端
//! 白名单包（keep_alive / accept_teleportation）。覆盖 `4..=779` 全部 54 个协议。

use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use bytes::BytesMut;
use qexed_auth::{
    SessionKeyPair, derive_client_session, fill_random, rsa_pkcs1_encrypt_with_public_der,
};
use qexed_network::{ConnectionState, Direction, PacketSink, PacketStream, Stage};
use qexed_packet::net_types::{ByteArray, Either, GameProfile, VarInt};
use qexed_packet::Packet;
use qexed_packet_id_table::{
    packet_name_of_id, protocol_id_of_packet,
};
use qexed_protocol::net_extra::{LegacyVerifyToken, ShortByteArray};
use tokio::io::{ReadHalf, WriteHalf};
use tokio::net::TcpStream;

use crate::versions::{
    ProtocolFamily, has_known_packs, has_login_compression_packet, is_nbt_registry_data,
    needs_login_acknowledged,
};
use crate::wire::{
    CapturedFrame, PacketLog, decode_typed, encode_typed, extract_disconnect_text,
    parse_legacy_registry_nbt, read_bool, read_string, read_varint, split_frame,
    write_string_into, write_varint_into,
};
use crate::{ClientReport, EncryptionKind, Outcome, PlayerIdentity, ProbeError, ProbeMode};

/// 客户端行为配置。
#[derive(Clone)]
pub struct ClientOptions {
    pub username: String,
    /// 请求在线登录（旧版 RSA 加密 / 26.4 X25519 会话派生）。
    pub online_mode: bool,
    pub mode: ProbeMode,
    pub step_timeout: Duration,
    /// 进入 Play 后等待初始服务端帧的静默窗口。
    pub play_idle_window: Duration,
    /// 是否严格校验 Play 初始帧数量（针对 qexed_door；对第三方服务器可关闭）。
    pub strict_play_sequence: bool,
    /// 进入 Play 后是否发送真实客户端 keep_alive / accept_teleportation。
    pub send_play_keep_alive: bool,
    /// 握手包中的 server_address 字段。
    pub server_host: String,
    /// 握手包中的 server_port 字段。
    pub server_port: u16,
    /// 日志回调（None 时静默）。
    pub log: Option<std::sync::Arc<dyn Fn(&str) + Send + Sync>>,
}

impl std::fmt::Debug for ClientOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClientOptions")
            .field("username", &self.username)
            .field("online_mode", &self.online_mode)
            .field("mode", &self.mode)
            .field("step_timeout", &self.step_timeout)
            .field("play_idle_window", &self.play_idle_window)
            .field("strict_play_sequence", &self.strict_play_sequence)
            .field("send_play_keep_alive", &self.send_play_keep_alive)
            .field("server_host", &self.server_host)
            .field("server_port", &self.server_port)
            .field("log", &self.log.as_ref().map(|_| "<callback>"))
            .finish()
    }
}

impl Default for ClientOptions {
    fn default() -> Self {
        Self {
            username: "QexedProbe".to_string(),
            online_mode: false,
            mode: ProbeMode::Login,
            step_timeout: Duration::from_secs(10),
            play_idle_window: Duration::from_millis(150),
            strict_play_sequence: true,
            send_play_keep_alive: true,
            server_host: "localhost".to_string(),
            server_port: 25565,
            log: None,
        }
    }
}

/// 一次真实客户端连接。
pub struct RealClient {
    pub protocol: i32,
    pub options: ClientOptions,
    pub state: ConnectionState,
    pub packets: PacketStream<ReadHalf<TcpStream>>,
    pub sink: PacketSink<WriteHalf<TcpStream>>,
    report: ClientReport,
    started: Instant,
}

impl RealClient {
    /// 建立 TCP 连接并初始化共享 [`ConnectionState`]。
    pub async fn connect(
        addr: SocketAddr,
        protocol: i32,
        options: ClientOptions,
    ) -> Result<Self, ProbeError> {
        if !crate::versions::all_supported_protocols().contains(&protocol) {
            return Err(ProbeError::UnsupportedProtocol(protocol));
        }
        if options.username.is_empty() || options.username.len() > 64 {
            return Err(ProbeError::InvalidArgument(
                "username must be 1..=64 chars".to_string(),
            ));
        }
        let stream = tokio::time::timeout(options.step_timeout, TcpStream::connect(addr))
            .await
            .map_err(|_| ProbeError::Timeout("tcp connect"))?
            .map_err(ProbeError::Io)?;
        let _ = stream.set_nodelay(true);
        let (reader, writer) = tokio::io::split(stream);
        let state = ConnectionState::new(protocol);
        let packets = PacketStream::with_connection_state(reader, state.clone());
        let sink = PacketSink::with_connection_state(writer, state.clone());
        let report = ClientReport {
            protocol,
            game_version: qexed_packet_id_table::game_version_of_protocol(protocol as u32)
                .map(ToOwned::to_owned),
            username: options.username.clone(),
            mode: options.mode,
            requested_online: options.online_mode,
            outcome: Outcome::Disconnected {
                stage: "init",
                reason: String::new(),
            },
            compression_threshold: None,
            encryption: EncryptionKind::None,
            steps: Vec::new(),
            sent: Vec::new(),
            received: Vec::new(),
            frames: Vec::new(),
            elapsed_ms: 0,
        };
        Ok(Self {
            protocol,
            options,
            state,
            packets,
            sink,
            report,
            started: Instant::now(),
        })
    }

    /// 对指定地址执行一次完整探测（`All` 模式会建立两条独立连接：先 Status 再 Login）。
    pub async fn probe(
        addr: SocketAddr,
        protocol: i32,
        options: ClientOptions,
    ) -> Result<ClientReport, ProbeError> {
        match options.mode {
            ProbeMode::Status => Self::connect(addr, protocol, options).await?.run().await,
            ProbeMode::Login => Self::connect(addr, protocol, options).await?.run().await,
            ProbeMode::All => {
                let status_options = ClientOptions {
                    mode: ProbeMode::Status,
                    ..options.clone()
                };
                let mut status_report = Self::connect(addr, protocol, status_options)
                    .await?
                    .run()
                    .await?;
                let login_options = ClientOptions {
                    mode: ProbeMode::Login,
                    log: options.log.clone(),
                    ..options
                };
                let mut login_report = Self::connect(addr, protocol, login_options)
                    .await?
                    .run()
                    .await?;
                status_report
                    .steps
                    .append(&mut login_report.steps);
                status_report.sent.append(&mut login_report.sent);
                status_report.received.append(&mut login_report.received);
                status_report.outcome = login_report.outcome;
                status_report.compression_threshold = login_report.compression_threshold;
                status_report.encryption = login_report.encryption;
                status_report.elapsed_ms += login_report.elapsed_ms;
                status_report.mode = ProbeMode::All;
                Ok(status_report)
            }
        }
    }

    /// 在当前连接上执行 Status 或 Login 流程。
    pub async fn run(mut self) -> Result<ClientReport, ProbeError> {
        let result = match self.options.mode {
            ProbeMode::Status => self.status_probe().await,
            ProbeMode::Login => self.login_probe().await,
            ProbeMode::All => Err(ProbeError::InvalidArgument(
                "use RealClient::probe for ProbeMode::All".to_string(),
            )),
        };
        self.report.elapsed_ms = self.started.elapsed().as_millis() as u64;
        match result {
            Ok(outcome) => {
                self.report.outcome = outcome;
                Ok(self.report)
            }
            Err(ProbeError::ServerDisconnected { stage, reason }) => {
                self.report.outcome = Outcome::Disconnected { stage, reason };
                Ok(self.report)
            }
            Err(err) => Err(err),
        }
    }

    pub fn report(&self) -> &ClientReport {
        &self.report
    }

    fn log(&self, msg: &str) {
        if let Some(callback) = &self.options.log {
            callback(msg);
        }
    }

    fn step(&mut self, msg: impl Into<String>) {
        let msg = msg.into();
        self.log(&msg);
        self.report.steps.push(msg);
    }

    // ─────────────── 帧收发基础 ───────────────

    async fn send_packet<P: Packet>(
        &mut self,
        name: &'static str,
        stage: Stage,
        direction: Direction,
        packet: P,
    ) -> Result<(), ProbeError> {
        let body = encode_typed(&packet)?;
        self.send_raw_packet(name, stage, direction, &body).await
    }

    async fn send_raw_packet(
        &mut self,
        name: &'static str,
        stage: Stage,
        direction: Direction,
        payload: &[u8],
    ) -> Result<(), ProbeError> {
        let id = protocol_id_of_packet(self.protocol as u32, stage, direction, name)
            .ok_or_else(|| {
                ProbeError::InvalidArgument(format!(
                    "packet {name} missing for protocol {} {stage:?}/{direction:?}",
                    self.protocol
                ))
            })?;
        let mut frame = BytesMut::with_capacity(qexed_network::varint_len(id) + payload.len());
        qexed_network::write_varint(id, &mut frame);
        frame.extend_from_slice(payload);
        self.sink
            .send_raw(&frame)
            .await
            .map_err(ProbeError::Network)?;
        self.sink.flush().await.map_err(ProbeError::Network)?;
        self.report
            .sent
            .push(PacketLog::new(stage, direction, id, Some(name), payload.len()));
        self.report.frames.push(CapturedFrame {
            stage: stage.as_str(),
            direction: direction.as_str(),
            id,
            hex: crate::wire::hex_encode(payload),
        });
        Ok(())
    }

    /// 读取一帧，按当前协议反查包名，并把断开包转换为 [`ProbeError::ServerDisconnected`]。
    async fn recv_frame(
        &mut self,
        what: &'static str,
        stage: Stage,
        direction: Direction,
    ) -> Result<(i32, Vec<u8>, Option<String>), ProbeError> {
        let frame = tokio::time::timeout(self.options.step_timeout, self.packets.read_packet())
            .await
            .map_err(|_| ProbeError::Timeout(what))?
            .map_err(ProbeError::Network)?
            .ok_or(ProbeError::UnexpectedEof(what))?;
        let (id, payload) = split_frame(&frame)?;
        let name = packet_name_of_id(self.protocol as u32, stage, direction, id)
            .map(ToOwned::to_owned);
        self.report
            .received
            .push(PacketLog::new(stage, direction, id, name.as_deref(), payload.len()));
        self.report.frames.push(CapturedFrame {
            stage: stage.as_str(),
            direction: direction.as_str(),
            id,
            hex: crate::wire::hex_encode(payload),
        });
        if is_disconnect_name(name.as_deref(), stage) {
            return Err(ProbeError::ServerDisconnected {
                stage: stage.as_str(),
                reason: extract_disconnect_text(payload),
            });
        }
        Ok((id, payload.to_vec(), name))
    }

    async fn recv_expected(
        &mut self,
        name: &'static str,
        stage: Stage,
        direction: Direction,
        what: &'static str,
    ) -> Result<Vec<u8>, ProbeError> {
        let expected = protocol_id_of_packet(self.protocol as u32, stage, direction, name)
            .ok_or_else(|| {
                ProbeError::InvalidArgument(format!(
                    "packet {name} missing for protocol {} {stage:?}/{direction:?}",
                    self.protocol
                ))
            })?;
        let (id, payload, actual_name) = self.recv_frame(what, stage, direction).await?;
        if id != expected {
            return Err(ProbeError::PacketIdMismatch {
                protocol: self.protocol,
                stage: stage.as_str(),
                direction: direction.as_str(),
                name,
                expected,
                actual: id,
            });
        }
        let _ = actual_name;
        Ok(payload)
    }

    async fn send_handshake(&mut self, next_state: i32) -> Result<(), ProbeError> {
        use qexed_protocol::packets::intention::IntentionLayout1;

        self.send_packet(
            "minecraft:intention",
            Stage::Handshake,
            Direction::Serverbound,
            IntentionLayout1 {
                protocol_version: VarInt(self.protocol),
                server_address: self.options.server_host.clone(),
                server_port: self.options.server_port,
                next_state: VarInt(next_state),
            },
        )
        .await?;
        self.step(format!("handshake protocol={} next_state={next_state}", self.protocol));
        Ok(())
    }

    // ─────────────── Status 流程 ───────────────

    async fn status_probe(&mut self) -> Result<Outcome, ProbeError> {
        use qexed_protocol::packets::ping_request::PingRequestLayout1;
        use qexed_protocol::packets::pong_response::PongResponseLayout1;
        use qexed_protocol::packets::status_request::StatusRequestLayout1;
        use qexed_protocol::packets::status_response::StatusResponseLayout1;

        let protocol = self.protocol;
        self.send_handshake(1).await?;
        self.send_packet(
            "minecraft:status_request",
            Stage::Status,
            Direction::Serverbound,
            StatusRequestLayout1 {},
        )
        .await?;

        let payload = self
            .recv_expected(
                "minecraft:status_response",
                Stage::Status,
                Direction::Clientbound,
                "status_response",
            )
            .await?;
        let resp: StatusResponseLayout1 = decode_typed(&payload)?;
        let json: serde_json::Value = serde_json::from_str(&resp.json_response)
            .map_err(|e| ProbeError::invalid(protocol, format!("invalid status JSON: {e}")))?;
        let version_protocol = json["version"]["protocol"]
            .as_i64()
            .ok_or_else(|| ProbeError::invalid(protocol, "status missing version.protocol"))?;
        let version_name = json["version"]["name"]
            .as_str()
            .ok_or_else(|| ProbeError::invalid(protocol, "status missing version.name"))?
            .to_string();
        let motd = json["description"]["text"]
            .as_str()
            .or_else(|| json["description"].as_str())
            .ok_or_else(|| ProbeError::invalid(protocol, "status missing description"))?
            .to_string();
        let online = json["players"]["online"].as_u64().unwrap_or(0);
        let max = json["players"]["max"].as_u64().unwrap_or(0);
        let version_protocol_i32 = i32::try_from(version_protocol)
            .map_err(|_| ProbeError::invalid(protocol, "status version.protocol out of i32 range"))?;
        if self.options.strict_play_sequence && version_protocol_i32 != protocol {
            return Err(ProbeError::invalid(
                protocol,
                format!(
                    "status version.protocol={version_protocol} does not match client protocol {protocol}"
                ),
            ));
        }
        self.step(format!("status_response {version_name} motd={motd:?}"));

        let time = 0x0102_0304_0506_0708_i64 ^ (protocol as i64);
        self.send_packet(
            "minecraft:ping_request",
            Stage::Status,
            Direction::Serverbound,
            PingRequestLayout1 { time },
        )
        .await?;
        let payload = self
            .recv_expected(
                "minecraft:pong_response",
                Stage::Status,
                Direction::Clientbound,
                "pong_response",
            )
            .await?;
        let pong: PongResponseLayout1 = decode_typed(&payload)?;
        if pong.time != time {
            return Err(ProbeError::invalid(
                protocol,
                format!("pong echo mismatch: expected {time}, got {}", pong.time),
            ));
        }
        self.step("ping/pong echo verified");
        let _ = self.sink.shutdown().await;
        Ok(Outcome::Status {
            motd,
            version_name,
            version_protocol: version_protocol_i32,
            online,
            max,
            ping: time,
        })
    }

    // ─────────────── Login 流程 ───────────────

    async fn login_probe(&mut self) -> Result<Outcome, ProbeError> {
        let protocol = self.protocol;
        let family = ProtocolFamily::of(protocol);
        let username = self.options.username.clone();
        self.send_handshake(2).await?;
        self.send_hello(&username).await?;

        let profile = match family {
            ProtocolFamily::Modern26_4 => self.login_modern_26_4(&username).await?,
            ProtocolFamily::LegacyConfiguration | ProtocolFamily::LegacyDirectPlay => {
                self.login_legacy(&username).await?
            }
        };
        self.report.encryption = if self.state.is_encryption_enabled() {
            match family {
                ProtocolFamily::Modern26_4 => EncryptionKind::ModernX25519,
                _ => EncryptionKind::LegacyAes128,
            }
        } else {
            EncryptionKind::None
        };

        if family.has_configuration() {
            self.configuration_probe().await?;
        }
        self.play_probe(profile).await
    }

    async fn send_hello(&mut self, username: &str) -> Result<(), ProbeError> {
        use qexed_protocol::packets::hello::{
            HelloLayout4, HelloLayout5, HelloLayout6, HelloLayout7, HelloLayout8,
        };

        let protocol = self.protocol;
        match protocol {
            4..=758 => {
                self.send_packet(
                    "minecraft:hello",
                    Stage::Login,
                    Direction::Serverbound,
                    HelloLayout4 {
                        username: username.to_string(),
                    },
                )
                .await
            }
            759 => {
                self.send_packet(
                    "minecraft:hello",
                    Stage::Login,
                    Direction::Serverbound,
                    HelloLayout5 {
                        username: username.to_string(),
                        signature: None,
                    },
                )
                .await
            }
            760 => {
                self.send_packet(
                    "minecraft:hello",
                    Stage::Login,
                    Direction::Serverbound,
                    HelloLayout6 {
                        username: username.to_string(),
                        signature: None,
                        player_uuid_opt: None,
                    },
                )
                .await
            }
            761..=763 => {
                self.send_packet(
                    "minecraft:hello",
                    Stage::Login,
                    Direction::Serverbound,
                    HelloLayout7 {
                        username: username.to_string(),
                        player_uuid_opt: None,
                    },
                )
                .await
            }
            764..=779 => {
                self.send_packet(
                    "minecraft:hello",
                    Stage::Login,
                    Direction::Serverbound,
                    HelloLayout8 {
                        username: username.to_string(),
                        player_uuid: uuid::Uuid::new_v4(),
                    },
                )
                .await
            }
            other => Err(ProbeError::UnsupportedProtocol(other)),
        }?;
        self.step("login hello sent");
        Ok(())
    }

    /// 4..=777 旧登录：可选 RSA 加密 → 可选 login_compression → login_finished →
    /// 764..=777 发送 login_acknowledged。
    async fn login_legacy(&mut self, username: &str) -> Result<PlayerIdentity, ProbeError> {
        let protocol = self.protocol;
        if self.options.online_mode {
            self.legacy_rsa_encryption().await?;
        }

        let profile = loop {
            let (id, payload, name) = self
                .recv_frame(
                    "login_compression or login_finished",
                    Stage::Login,
                    Direction::Clientbound,
                )
                .await?;
            match name.as_deref() {
                Some("minecraft:login_compression") if has_login_compression_packet(protocol) => {
                    use qexed_protocol::packets::login_compression::LoginCompressionLayout1;

                    let pkt: LoginCompressionLayout1 = decode_typed(&payload)?;
                    self.state.set_compression_threshold(pkt.threshold.0);
                    self.report.compression_threshold = Some(pkt.threshold.0);
                    self.step(format!("legacy compression threshold={}", pkt.threshold.0));
                }
                Some("minecraft:login_finished") => {
                    let expected =
                        protocol_id_of_packet(protocol as u32, Stage::Login, Direction::Clientbound, "minecraft:login_finished")
                            .ok_or_else(|| ProbeError::invalid(protocol, "missing login_finished id"))?;
                    if id != expected {
                        return Err(ProbeError::PacketIdMismatch {
                            protocol,
                            stage: "login",
                            direction: "clientbound",
                            name: "minecraft:login_finished",
                            expected,
                            actual: id,
                        });
                    }
                    break decode_legacy_login_finished(protocol, &payload)?;
                }
                _ => {
                    return Err(ProbeError::UnexpectedPacket {
                        protocol,
                        stage: "login",
                        direction: "clientbound",
                        id,
                        name,
                    });
                }
            }
        };
        if profile.username != username {
            return Err(ProbeError::invalid(
                protocol,
                format!("login_finished username mismatch: {} vs {username}", profile.username),
            ));
        }
        self.step(format!("login_finished user={} uuid={}", profile.username, profile.uuid));

        if needs_login_acknowledged(protocol) {
            use qexed_protocol::packets::login_acknowledged::LoginAcknowledgedLayout1;

            self.send_packet(
                "minecraft:login_acknowledged",
                Stage::Login,
                Direction::Serverbound,
                LoginAcknowledgedLayout1 {},
            )
            .await?;
            self.step("login_acknowledged sent");
        }
        Ok(profile)
    }

    async fn legacy_rsa_encryption(&mut self) -> Result<(), ProbeError> {
        use qexed_protocol::packets::hello::{HelloLayout1, HelloLayout2, HelloLayout3};
        use qexed_protocol::packets::key::{KeyLayout2, KeyLayout3, KeyLayout4, KeyLayout5};

        let protocol = self.protocol;
        let payload = self
            .recv_expected(
                "minecraft:hello",
                Stage::Login,
                Direction::Clientbound,
                "RSA encryption request",
            )
            .await?;
        let (public_key_der, verify_token) = match protocol {
            4..=5 => {
                let pkt: HelloLayout1 = decode_typed(&payload)?;
                (pkt.public_key_short.0, pkt.verify_token_short.0)
            }
            47..=765 => {
                let pkt: HelloLayout2 = decode_typed(&payload)?;
                (pkt.public_key.0, pkt.verify_token.0)
            }
            766..=777 => {
                let pkt: HelloLayout3 = decode_typed(&payload)?;
                if !pkt.should_authenticate {
                    return Err(ProbeError::invalid(
                        protocol,
                        "server answered online login with should_authenticate=false",
                    ));
                }
                (pkt.public_key.0, pkt.verify_token.0)
            }
            other => return Err(ProbeError::UnsupportedProtocol(other)),
        };
        let mut secret = [0_u8; 16];
        fill_random(&mut secret)
            .map_err(|e| ProbeError::Decode(format!("random bytes: {e}")))?;
        let enc_secret = rsa_pkcs1_encrypt(&public_key_der, &secret)?;
        let enc_token = rsa_pkcs1_encrypt(&public_key_der, &verify_token)?;

        match protocol {
            4..=5 => {
                self.send_packet(
                    "minecraft:key",
                    Stage::Login,
                    Direction::Serverbound,
                    KeyLayout2 {
                        shared_secret_short: ShortByteArray(enc_secret),
                        verify_token_short: ShortByteArray(enc_token),
                    },
                )
                .await?
            }
            47..=758 => {
                self.send_packet(
                    "minecraft:key",
                    Stage::Login,
                    Direction::Serverbound,
                    KeyLayout3 {
                        shared_secret: ByteArray(enc_secret),
                        verify_token_legacy: ByteArray(enc_token),
                    },
                )
                .await?
            }
            759..=760 => {
                self.send_packet(
                    "minecraft:key",
                    Stage::Login,
                    Direction::Serverbound,
                    KeyLayout4 {
                        shared_secret: ByteArray(enc_secret),
                        crypto: Either::Left(LegacyVerifyToken {
                            verify_token: ByteArray(enc_token),
                        }),
                    },
                )
                .await?
            }
            761..=777 => {
                self.send_packet(
                    "minecraft:key",
                    Stage::Login,
                    Direction::Serverbound,
                    KeyLayout5 {
                        shared_secret: ByteArray(enc_secret),
                        verify_token: ByteArray(enc_token),
                    },
                )
                .await?
            }
            other => return Err(ProbeError::UnsupportedProtocol(other)),
        }
        self.state
            .enable_encryption(&secret)
            .map_err(ProbeError::Network)?;
        self.step("legacy RSA + AES-128-CFB8 enabled");
        Ok(())
    }

    /// 778/779 26.4 新登录：X25519 密钥交换 → 完整性签名 → 分方向 AES →
    /// 可选 setup_compression → login_finished → login_acknowledged 后激活压缩。
    async fn login_modern_26_4(&mut self, username: &str) -> Result<PlayerIdentity, ProbeError> {
        use qexed_protocol::packets::apply_options::ApplyOptionsLayout1;
        use qexed_protocol::packets::key::{KeyLayout1, KeyLayout6};
        use qexed_protocol::packets::login_finished::LoginFinishedLayout6;
        use qexed_protocol::packets::options_applied::OptionsAppliedLayout1;
        use qexed_protocol::packets::setup_compression::SetupCompressionLayout1;

        let protocol = self.protocol;
        let payload = self
            .recv_expected(
                "minecraft:key",
                Stage::Login,
                Direction::Clientbound,
                "26.4 key request",
            )
            .await?;
        let key_req: KeyLayout1 = decode_typed(&payload)?;
        if key_req.salt == 0 || key_req.public_key.0.is_empty() {
            return Err(ProbeError::invalid(protocol, "invalid 26.4 key request"));
        }
        let key_pair = SessionKeyPair::generate()
            .map_err(|e| ProbeError::Decode(format!("X25519 keygen: {e}")))?;
        let derived = derive_client_session(
            &key_pair,
            &key_req.server_name,
            username,
            &key_req.public_key.0,
            protocol,
            key_req.salt,
            key_req.should_authenticate,
        )
        .map_err(|e| ProbeError::Decode(format!("derive_client_session: {e}")))?;

        self.send_packet(
            "minecraft:key",
            Stage::Login,
            Direction::Serverbound,
            KeyLayout6 {
                client_key: ByteArray(key_pair.public_key_der().to_vec()),
                signature: derived.integrity_digest,
            },
        )
        .await?;

        let payload = self
            .recv_expected(
                "minecraft:apply_options",
                Stage::Login,
                Direction::Clientbound,
                "apply_options",
            )
            .await?;
        let apply: ApplyOptionsLayout1 = decode_typed(&payload)?;
        if apply.options & 1 == 0 {
            return Err(ProbeError::invalid(
                protocol,
                format!("apply_options missing ENCRYPTION bit: {}", apply.options),
            ));
        }
        self.send_packet(
            "minecraft:options_applied",
            Stage::Login,
            Direction::Serverbound,
            OptionsAppliedLayout1 {},
        )
        .await?;
        self.state
            .enable_encryption_directional(
                &derived.client_to_server_key,
                &derived.client_to_server_iv,
                &derived.server_to_client_key,
                &derived.server_to_client_iv,
            )
            .map_err(ProbeError::Network)?;
        self.step("26.4 X25519/HKDF + directional AES enabled");

        // setup_compression 为可选包：服务端压缩关闭时不发送。
        let (id, payload, name) = self
            .recv_frame(
                "setup_compression or login_finished",
                Stage::Login,
                Direction::Clientbound,
            )
            .await?;
        let compression_id = protocol_id_of_packet(
            protocol as u32,
            Stage::Login,
            Direction::Clientbound,
            "minecraft:setup_compression",
        )
        .ok_or_else(|| ProbeError::invalid(protocol, "missing setup_compression id"))?;
        let login_finished_id = protocol_id_of_packet(
            protocol as u32,
            Stage::Login,
            Direction::Clientbound,
            "minecraft:login_finished",
        )
        .ok_or_else(|| ProbeError::invalid(protocol, "missing login_finished id"))?;
        let declared_threshold = if id == compression_id {
            let pkt: SetupCompressionLayout1 = decode_typed(&payload)?;
            self.report.compression_threshold = Some(pkt.threshold.0);
            self.step(format!("26.4 compression declared threshold={}", pkt.threshold.0));
            let (id2, payload2, name2) = self
                .recv_frame("login_finished", Stage::Login, Direction::Clientbound)
                .await?;
            if id2 != login_finished_id {
                return Err(ProbeError::UnexpectedPacket {
                    protocol,
                    stage: "login",
                    direction: "clientbound",
                    id: id2,
                    name: name2,
                });
            }
            Some((pkt.threshold.0, payload2))
        } else if id == login_finished_id {
            None
        } else {
            return Err(ProbeError::UnexpectedPacket {
                protocol,
                stage: "login",
                direction: "clientbound",
                id,
                name,
            });
        };
        let (threshold, finished_payload) = match declared_threshold {
            Some((t, p)) => (Some(t), p),
            None => (None, payload),
        };
        let finished: LoginFinishedLayout6 = decode_typed(&finished_payload)?;
        if finished.game_profile.username != username {
            return Err(ProbeError::invalid(
                protocol,
                format!("login_finished username mismatch: {}", finished.game_profile.username),
            ));
        }
        let has_compression_flag = finished.options & 2 != 0;
        if has_compression_flag != threshold.is_some() {
            return Err(ProbeError::invalid(
                protocol,
                format!(
                    "login_finished options={} inconsistent with setup_compression={threshold:?}",
                    finished.options
                ),
            ));
        }
        self.step(format!(
            "login_finished user={} uuid={} options={}",
            finished.game_profile.username,
            finished.game_profile.uuid,
            finished.options
        ));

        use qexed_protocol::packets::login_acknowledged::LoginAcknowledgedLayout1;

        self.send_packet(
            "minecraft:login_acknowledged",
            Stage::Login,
            Direction::Serverbound,
            LoginAcknowledgedLayout1 {},
        )
        .await?;
        if let Some(threshold) = threshold {
            self.state.set_compression_threshold(threshold);
            self.step(format!("26.4 compression activated threshold={threshold}"));
        }
        Ok(profile_of(finished.game_profile))
    }

    // ─────────────── Configuration 流程 ───────────────

    async fn configuration_probe(&mut self) -> Result<(), ProbeError> {
        use qexed_protocol::packets::custom_payload::CustomPayloadConfigurationClientboundLayout1;
        use qexed_protocol::packets::finish_configuration::FinishConfigurationConfigurationServerboundLayout1;
        use qexed_protocol::packets::update_enabled_features::UpdateEnabledFeaturesConfigurationClientboundLayout1;

        let protocol = self.protocol;

        // 1) brand
        let payload = self
            .recv_expected(
                "minecraft:custom_payload",
                Stage::Configuration,
                Direction::Clientbound,
                "configuration brand",
            )
            .await?;
        let brand: CustomPayloadConfigurationClientboundLayout1 = decode_typed(&payload)?;
        if brand.channel != "minecraft:brand" {
            return Err(ProbeError::invalid(
                protocol,
                format!("unexpected configuration custom_payload channel {}", brand.channel),
            ));
        }
        let server_brand = String::from_utf8_lossy(&brand.data.0).to_string();
        self.step(format!("configuration brand={server_brand:?}"));

        // 2) update_enabled_features
        let payload = self
            .recv_expected(
                "minecraft:update_enabled_features",
                Stage::Configuration,
                Direction::Clientbound,
                "update_enabled_features",
            )
            .await?;
        let features: UpdateEnabledFeaturesConfigurationClientboundLayout1 = decode_typed(&payload)?;
        if features.features.is_empty() {
            return Err(ProbeError::invalid(protocol, "empty enabled features"));
        }
        self.step(format!("enabled_features={:?}", features.features));

        // 3) select_known_packs（766..=779）：回显服务端声明的 minecraft:core 版本
        if has_known_packs(protocol) {
            let payload = self
                .recv_expected(
                    "minecraft:select_known_packs",
                    Stage::Configuration,
                    Direction::Clientbound,
                    "select_known_packs",
                )
                .await?;
            let packs = parse_known_packs(&payload)?;
            let core = packs
                .iter()
                .find(|(ns, id, _)| ns == "minecraft" && id == "core")
                .ok_or_else(|| {
                    ProbeError::invalid(protocol, "select_known_packs missing minecraft:core")
                })?;
            let mut response = Vec::new();
            write_varint_into(&mut response, 1);
            write_string_into(&mut response, &core.0);
            write_string_into(&mut response, &core.1);
            write_string_into(&mut response, &core.2);
            self.send_raw_packet(
                "minecraft:select_known_packs",
                Stage::Configuration,
                Direction::Serverbound,
                &response,
            )
            .await?;
            self.step(format!("known_packs minecraft:core/{}", core.2));
        }

        // 4) registry_data（764/765 单帧 NBT；766..=779 逐注册表帧）直到 update_tags
        let mut registries = BTreeSet::new();
        let mut nbt_registry_names = Vec::new();
        let mut nbt_frames = 0_usize;
        loop {
            let (id, payload, name) = self
                .recv_frame(
                    "registry_data or update_tags",
                    Stage::Configuration,
                    Direction::Clientbound,
                )
                .await?;
            match name.as_deref() {
                Some("minecraft:registry_data") => {
                    if is_nbt_registry_data(protocol) {
                        let registries = parse_legacy_registry_nbt(&payload)?;
                        nbt_frames += 1;
                        nbt_registry_names.extend(registries);
                    } else {
                        let mut cursor = 0_usize;
                        let registry_id = read_string(&payload, &mut cursor)?;
                        let count = read_varint(&payload, &mut cursor)?;
                        if count < 0 {
                            return Err(ProbeError::invalid(
                                protocol,
                                "negative registry entry count",
                            ));
                        }
                        for _ in 0..count {
                            let _entry_id = read_string(&payload, &mut cursor)?;
                            if read_bool(&payload, &mut cursor)? {
                                let mut slice = &payload[cursor..];
                                if parse_net_nbt_reader(&mut slice).is_err() {
                                    return Err(ProbeError::invalid(
                                        protocol,
                                        format!("malformed NBT entry in {registry_id}"),
                                    ));
                                }
                                cursor = payload.len() - slice.len();
                            }
                        }
                        if cursor != payload.len() {
                            return Err(ProbeError::invalid(
                                protocol,
                                format!("trailing bytes in registry_data {registry_id}"),
                            ));
                        }
                        registries.insert(registry_id);
                    }
                }
                Some("minecraft:update_tags") => {
                    validate_tags_payload(protocol, &payload)?;
                    break;
                }
                _ => {
                    return Err(ProbeError::UnexpectedPacket {
                        protocol,
                        stage: "configuration",
                        direction: "clientbound",
                        id,
                        name,
                    });
                }
            }
        }
        if is_nbt_registry_data(protocol) {
            if nbt_frames != 1 {
                return Err(ProbeError::invalid(
                    protocol,
                    format!("expected 1 NBT registry_data frame, got {nbt_frames}"),
                ));
            }
            self.step(format!(
                "registry_data single NBT compound ({} registries) validated",
                nbt_registry_names.len()
            ));
        } else {
            for required in [
                "minecraft:dimension_type",
                "minecraft:worldgen/biome",
                "minecraft:damage_type",
                "minecraft:chat_type",
            ] {
                if !registries.contains(required) {
                    return Err(ProbeError::invalid(
                        protocol,
                        format!("registry_data missing required {required}"),
                    ));
                }
            }
            self.step(format!("registry_data {} registries validated", registries.len()));
        }
        self.step("update_tags validated");

        // 5) finish_configuration CB
        self.recv_expected(
            "minecraft:finish_configuration",
            Stage::Configuration,
            Direction::Clientbound,
            "finish_configuration",
        )
        .await?;

        // 6) 真实客户端旁路包 mod_list + finish_configuration ack
        let mut mod_list = Vec::new();
        write_string_into(&mut mod_list, "minecraft:mod_list");
        write_varint_into(&mut mod_list, 0);
        self.send_raw_packet(
            "minecraft:custom_payload",
            Stage::Configuration,
            Direction::Serverbound,
            &mod_list,
        )
        .await?;
        self.send_packet(
            "minecraft:finish_configuration",
            Stage::Configuration,
            Direction::Serverbound,
            FinishConfigurationConfigurationServerboundLayout1 {},
        )
        .await?;
        self.step("finish_configuration acknowledged");
        Ok(())
    }

    // ─────────────── Play 流程 ───────────────

    async fn play_probe(&mut self, profile: PlayerIdentity) -> Result<Outcome, ProbeError> {
        use crate::versions::expected_play_initial_frames;

        let protocol = self.protocol;
        let mut play_packets = Vec::new();
        let mut keep_alive_echo = false;

        while play_packets.len() < 256 {
            match tokio::time::timeout(
                self.options.play_idle_window,
                self.packets.read_packet(),
            )
            .await
            {
                Err(_) => break,
                Ok(Ok(None)) => return Err(ProbeError::UnexpectedEof("play initial packets")),
                Ok(Err(err)) => return Err(ProbeError::Network(err)),
                Ok(Ok(Some(frame))) => {
                    let (id, payload) = split_frame(&frame)?;
                    let name = packet_name_of_id(
                        protocol as u32,
                        Stage::Play,
                        Direction::Clientbound,
                        id,
                    )
                    .map(ToOwned::to_owned);
                    self.report.received.push(PacketLog::new(
                        Stage::Play,
                        Direction::Clientbound,
                        id,
                        name.as_deref(),
                        payload.len(),
                    ));
                    self.report.frames.push(CapturedFrame {
                        stage: "play",
                        direction: "clientbound",
                        id,
                        hex: crate::wire::hex_encode(payload),
                    });
                    if is_disconnect_name(name.as_deref(), Stage::Play) {
                        return Err(ProbeError::ServerDisconnected {
                            stage: "play",
                            reason: extract_disconnect_text(payload),
                        });
                    }
                    let name = name.ok_or_else(|| ProbeError::UnexpectedPacket {
                        protocol,
                        stage: "play",
                        direction: "clientbound",
                        id,
                        name: None,
                    })?;
                    if play_packets.is_empty() && name != "minecraft:login" {
                        return Err(ProbeError::invalid(
                            protocol,
                            format!("first Play packet must be minecraft:login, got {name}"),
                        ));
                    }
                    match name.as_str() {
                        "minecraft:login" => validate_play_login(protocol, payload)?,
                        "minecraft:player_position" => {
                            validate_play_position(protocol, payload)?
                        }
                        "minecraft:keep_alive" => {
                            if self.options.send_play_keep_alive {
                                let echo = encode_play_keep_alive_sb(protocol, payload)?;
                                self.send_raw_packet(
                                    "minecraft:keep_alive",
                                    Stage::Play,
                                    Direction::Serverbound,
                                    &echo,
                                )
                                .await?;
                                keep_alive_echo = true;
                            }
                        }
                        _ => {}
                    }
                    play_packets.push(name);
                }
            }
        }
        if self.options.strict_play_sequence {
            if let Some(expected) = expected_play_initial_frames(protocol) {
                if play_packets.len() != expected {
                    return Err(ProbeError::invalid(
                        protocol,
                        format!(
                            "expected {expected} initial Play frames, got {}: {play_packets:?}",
                            play_packets.len()
                        ),
                    ));
                }
            }
        }
        self.step(format!("play entered ({:?})", play_packets));

        let mut keep_alive_sent = keep_alive_echo;
        if self.options.send_play_keep_alive {
            if !keep_alive_echo {
                let payload = encode_play_keep_alive_sb(protocol, &[0; 8])?;
                self.send_raw_packet(
                    "minecraft:keep_alive",
                    Stage::Play,
                    Direction::Serverbound,
                    &payload,
                )
                .await?;
                keep_alive_sent = true;
            }
            // 真实客户端在收到 Player Position 后发送确认传送包；仅在该协议存在此包时发送。
            if protocol_id_of_packet(
                protocol as u32,
                Stage::Play,
                Direction::Serverbound,
                "minecraft:accept_teleportation",
            )
            .is_some()
            {
                self.send_raw_packet(
                    "minecraft:accept_teleportation",
                    Stage::Play,
                    Direction::Serverbound,
                    &[1],
                )
                .await?;
            } else if protocol_id_of_packet(
                protocol as u32,
                Stage::Play,
                Direction::Serverbound,
                "minecraft:move_player_status_only",
            )
            .is_some()
            {
                self.send_raw_packet(
                    "minecraft:move_player_status_only",
                    Stage::Play,
                    Direction::Serverbound,
                    &[0],
                )
                .await?;
            }
            // 确认服务器未立即断开连接。
            match tokio::time::timeout(Duration::from_millis(120), self.packets.read_packet())
                .await
            {
                Ok(Ok(Some(frame))) => {
                    let (id, payload) = split_frame(&frame)?;
                    let name =
                        packet_name_of_id(protocol as u32, Stage::Play, Direction::Clientbound, id);
                    self.report.received.push(PacketLog::new(
                        Stage::Play,
                        Direction::Clientbound,
                        id,
                        name,
                        payload.len(),
                    ));
                    self.report.frames.push(CapturedFrame {
                        stage: "play",
                        direction: "clientbound",
                        id,
                        hex: crate::wire::hex_encode(payload),
                    });
                    if is_disconnect_name(name, Stage::Play) {
                        return Err(ProbeError::ServerDisconnected {
                            stage: "play",
                            reason: extract_disconnect_text(payload),
                        });
                    }
                }
                Ok(Ok(None)) => return Err(ProbeError::UnexpectedEof("play keepalive check")),
                Ok(Err(err)) => return Err(ProbeError::Network(err)),
                Err(_) => {}
            }
            self.step("play client packets sent and connection alive");
        }

        let _ = self.sink.shutdown().await;
        Ok(Outcome::Joined {
            profile,
            play_packets,
            keep_alive_sent,
        })
    }
}

// ─────────────── 独立辅助函数 ───────────────

fn is_disconnect_name(name: Option<&str>, stage: Stage) -> bool {
    match stage {
        Stage::Login => name == Some("minecraft:login_disconnect"),
        Stage::Configuration | Stage::Play => name == Some("minecraft:disconnect"),
        _ => false,
    }
}

fn rsa_pkcs1_encrypt(public_key_der: &[u8], data: &[u8]) -> Result<Vec<u8>, ProbeError> {
    rsa_pkcs1_encrypt_with_public_der(public_key_der, data)
        .map_err(|e| ProbeError::Decode(format!("RSA encrypt failed: {e}")))
}

fn profile_of(profile: GameProfile) -> PlayerIdentity {
    PlayerIdentity {
        username: profile.username,
        uuid: profile.uuid.hyphenated().to_string(),
        properties: profile.properties.len(),
    }
}

fn decode_legacy_login_finished(
    protocol: i32,
    payload: &[u8],
) -> Result<PlayerIdentity, ProbeError> {
    use qexed_protocol::packets::login_finished::{
        LoginFinishedLayout1, LoginFinishedLayout2, LoginFinishedLayout3, LoginFinishedLayout4,
        LoginFinishedLayout5,
    };

    let profile = match protocol {
        4..=578 => {
            let pkt: LoginFinishedLayout1 = decode_typed(payload)?;
            if pkt.uuid_str.len() != 36 || pkt.uuid_str.matches('-').count() != 4 {
                return Err(ProbeError::invalid(
                    protocol,
                    format!("invalid 36-char UUID in login_finished: {:?}", pkt.uuid_str),
                ));
            }
            let uuid = uuid::Uuid::parse_str(&pkt.uuid_str)
                .map_err(|e| ProbeError::invalid(protocol, format!("invalid UUID: {e}")))?;
            GameProfile {
                uuid,
                username: pkt.username,
                properties: vec![],
            }
        }
        735..=758 => {
            let pkt: LoginFinishedLayout2 = decode_typed(payload)?;
            GameProfile {
                uuid: pkt.uuid,
                username: pkt.username,
                properties: vec![],
            }
        }
        759..=765 | 768..=775 => decode_typed::<LoginFinishedLayout3>(payload)?.game_profile,
        766..=767 => {
            let pkt: LoginFinishedLayout4 = decode_typed(payload)?;
            if pkt.strict_error_handling {
                return Err(ProbeError::invalid(
                    protocol,
                    "unexpected strict_error_handling=true",
                ));
            }
            pkt.game_profile
        }
        776..=777 => {
            let pkt: LoginFinishedLayout5 = decode_typed(payload)?;
            if pkt.session_id == uuid::Uuid::nil() {
                return Err(ProbeError::invalid(protocol, "nil session_id in login_finished"));
            }
            pkt.game_profile
        }
        other => return Err(ProbeError::UnsupportedProtocol(other)),
    };
    Ok(profile_of(profile))
}

fn parse_known_packs(payload: &[u8]) -> Result<Vec<(String, String, String)>, ProbeError> {
    let mut cursor = 0_usize;
    let count = read_varint(payload, &mut cursor)?;
    if !(0..=64).contains(&count) {
        return Err(ProbeError::Decode(format!("invalid known_packs count {count}")));
    }
    let mut packs = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let ns = read_string(payload, &mut cursor)?;
        let id = read_string(payload, &mut cursor)?;
        let ver = read_string(payload, &mut cursor)?;
        packs.push((ns, id, ver));
    }
    if cursor != payload.len() {
        return Err(ProbeError::Decode("trailing bytes in select_known_packs".into()));
    }
    Ok(packs)
}

fn parse_net_nbt_reader<R: std::io::Read>(reader: &mut R) -> Result<(), ProbeError> {
    qexed_nbt::net::NetNbtIo::from_reader(reader, false)
        .map(|_| ())
        .map_err(|e| ProbeError::decode(e.to_string()))
}

fn validate_tags_payload(protocol: i32, payload: &[u8]) -> Result<(), ProbeError> {
    let mut cursor = 0_usize;
    let groups = read_varint(payload, &mut cursor)?;
    if groups < 0 {
        return Err(ProbeError::invalid(protocol, "negative tag group count"));
    }
    for _ in 0..groups {
        let _registry = read_string(payload, &mut cursor)?;
        let tags = read_varint(payload, &mut cursor)?;
        if tags < 0 {
            return Err(ProbeError::invalid(protocol, "negative tag count"));
        }
        for _ in 0..tags {
            let _tag_name = read_string(payload, &mut cursor)?;
            let ids = read_varint(payload, &mut cursor)?;
            if ids < 0 {
                return Err(ProbeError::invalid(protocol, "negative tag id count"));
            }
            for _ in 0..ids {
                let _ = read_varint(payload, &mut cursor)?;
            }
        }
    }
    if cursor != payload.len() {
        return Err(ProbeError::invalid(
            protocol,
            format!("trailing {} bytes in update_tags", payload.len() - cursor),
        ));
    }
    Ok(())
}

/// 校验 Play Join Game 载荷的通用不变量（entityId/playerId = 1，长度合理）。
fn validate_play_login(protocol: i32, payload: &[u8]) -> Result<(), ProbeError> {
    if payload.len() < 16 {
        return Err(ProbeError::invalid(
            protocol,
            format!("Play login payload too short: {} bytes", payload.len()),
        ));
    }
    if i32::from_be_bytes(payload[0..4].try_into().unwrap()) != 1 {
        return Err(ProbeError::invalid(
            protocol,
            "Play login playerId/entityId must be 1",
        ));
    }
    Ok(())
}

/// 校验 Player Position 中 y=64 的 f64 坐标（旧版从 0 开始，26.4 基准从 VarInt teleportId 之后开始）。
fn validate_play_position(protocol: i32, payload: &[u8]) -> Result<(), ProbeError> {
    let offset = match protocol {
        764..=779 => 1, // VarInt teleportId = 1
        _ => 0,
    };
    let min_len = offset + 32;
    if payload.len() < min_len {
        return Err(ProbeError::invalid(
            protocol,
            format!("Play player_position payload too short: {} bytes", payload.len()),
        ));
    }
    let y = f64::from_be_bytes(payload[offset + 8..offset + 16].try_into().unwrap());
    if (y - 64.0).abs() > f64::EPSILON {
        return Err(ProbeError::invalid(
            protocol,
            format!("Play player_position y expected 64.0, got {y}"),
        ));
    }
    Ok(())
}

/// 构造 Play Serverbound `minecraft:keep_alive` 载荷。
///
/// qexed_door 的 779 权威基准发送 8 字节 `0` 载荷，其旧协议转译链
/// (`ProtocolStep340::verify_serverbound`) 统一按 i64 校验 8 字节回显，包括 47..=338。
/// 1.7.2/1.7.10（4/5）的 `keep_alive` 线格式为 i32（4B），由
/// `ProtocolStepLegacyPlay` 升级为 779 的 i64。因此 4/5 回显/补发 4 字节，其余 8 字节。
fn encode_play_keep_alive_sb(protocol: i32, cb_payload: &[u8]) -> Result<Vec<u8>, ProbeError> {
    if matches!(protocol, 4 | 5) {
        return if cb_payload.len() >= 4 {
            Ok(cb_payload[0..4].to_vec())
        } else {
            Ok(vec![0_u8; 4])
        };
    }
    if cb_payload.len() >= 8 {
        Ok(cb_payload[0..8].to_vec())
    } else {
        Ok(vec![0_u8; 8])
    }
}

/// 供外部一次性探测某个协议（Status + Login）。
pub async fn probe_protocol(
    addr: SocketAddr,
    protocol: i32,
    options: ClientOptions,
) -> Result<ClientReport, ProbeError> {
    RealClient::probe(addr, protocol, options).await
}
