use bytes::{Bytes, BytesMut};
use flate2::Compression;
use flate2::write::ZlibEncoder;
use qexed_packet::PacketCodec;
use std::io::Write;
use std::ops::{Deref, DerefMut};
use tokio::io::{AsyncWrite, AsyncWriteExt, WriteHalf};
use tokio::net::TcpStream;

use crate::error::TcpConnectError;
use crate::packet_read::{varint_len, write_varint};
use crate::protocol::{ProtocolVersion, ProtocolVersionError};
use crate::state::ConnectionState;
use qexed_packet_id_table::{Direction, Stage};

pub struct PacketSink<W> {
    writer: W,
    state: ConnectionState,
}

pub struct PacketSend {
    inner: PacketSink<WriteHalf<TcpStream>>,
    compression_threshold: i32,
}

impl PacketSink<tokio::io::Sink> {
    pub fn encode_payload_frame_with_threshold<B: AsRef<[u8]>>(
        payload: B,
        compression_threshold: Option<i32>,
    ) -> Result<Bytes, TcpConnectError> {
        let mut sink = PacketSink::new(tokio::io::sink());
        if let Some(threshold) = compression_threshold {
            sink.set_compression_threshold(threshold);
        }
        sink.encode_payload_frame(payload)
    }
}

impl<W: AsyncWrite + Unpin> PacketSink<W> {
    pub fn new(writer: W) -> Self {
        Self::with_connection_state(writer, ConnectionState::server_default())
    }

    /// 使用共享 [`ConnectionState`] 创建写侧。
    ///
    /// 与另一个持有同一 state 的 [`crate::PacketStream`] / [`crate::PacketSink`] 共享
    /// 协议版本、压缩阈值、加密状态与最大包长：任意一侧修改配置，另一侧立即生效。
    pub fn with_connection_state(writer: W, state: ConnectionState) -> Self {
        Self { writer, state }
    }

    pub fn with_compression_threshold(writer: W, threshold: i32) -> Self {
        let sink = Self::new(writer);
        sink.state.set_compression_threshold(threshold);
        sink
    }

    pub fn with_protocol_version(mut self, version: ProtocolVersion) -> Self {
        self.set_protocol_version(version);
        self
    }

    /// 返回与当前写侧共享同一状态的 [`ConnectionState`] 句柄。
    ///
    /// 上层可把它交给另一侧（如 [`crate::PacketStream`]）或下一阶段，无需两侧分别 set。
    pub fn connection_state(&self) -> ConnectionState {
        self.state.clone()
    }

    /// 返回与当前 sink 共享同一状态的协议版本 handle。
    pub fn protocol_version(&self) -> ProtocolVersion {
        self.state.protocol_version()
    }

    /// 替换 state 中的协议版本 handle（经 [`ConnectionState::set_protocol_version`]）。
    pub fn set_protocol_version(&mut self, version: ProtocolVersion) {
        self.state.set_protocol_version(version);
    }

    /// 接受客户端在 handshake 中声明的协议版本（见 [`ProtocolVersion::accept_client`]）。
    pub fn accept_client_protocol(&self, client: i32) -> Result<i32, ProtocolVersionError> {
        self.state.accept_client_protocol(client)
    }

    /// 当前有效协议号；代理模式未解析时返回错误。
    pub fn effective_protocol(&self) -> Result<u32, ProtocolVersionError> {
        self.state.effective_protocol()
    }

    pub fn set_compression_threshold(&mut self, threshold: i32) {
        self.state.set_compression_threshold(threshold);
    }

    pub fn set_compression(&mut self, enabled: bool) {
        self.state.set_compression(enabled);
    }

    pub fn disable_compression(&mut self) {
        self.state.disable_compression();
    }

    pub fn is_compression_enabled(&self) -> bool {
        self.state.is_compression_enabled()
    }

    pub fn compression_threshold(&self) -> Option<i32> {
        self.state.compression_threshold()
    }

    pub fn enable_encryption(&mut self, shared_secret: &[u8]) -> Result<(), TcpConnectError> {
        self.state.enable_encryption(shared_secret)
    }

    pub fn set_encryption(&mut self, shared_secret: &[u8]) -> Result<(), TcpConnectError> {
        self.state.set_encryption(shared_secret)
    }

    pub fn disable_encryption(&mut self) {
        self.state.disable_encryption();
    }

    pub fn is_encryption_enabled(&self) -> bool {
        self.state.is_encryption_enabled()
    }

    pub fn set_max_packet_size(&mut self, max_packet_size: usize) {
        self.state.set_max_packet_size(max_packet_size);
    }

    pub fn max_packet_size(&self) -> usize {
        self.state.max_packet_size()
    }

    /// 按 `(protocol, stage, direction, name)` 查询包 ID。
    ///
    /// 协议版本为代理模式（`-1`）且尚未通过 handshake 解析时返回协议版本错误；
    /// 表中不存在该包名时返回 [`TcpConnectError::PacketIdNotFound`]。
    pub fn packet_id(
        &self,
        name: &str,
        stage: Stage,
        direction: Direction,
    ) -> Result<i32, TcpConnectError> {
        let protocol = self.effective_protocol()?;
        qexed_packet_id_table::protocol_id_of_packet(protocol, stage, direction, name).ok_or_else(
            || TcpConnectError::PacketIdNotFound {
                protocol,
                stage: stage.as_str().to_string(),
                direction: direction.as_str().to_string(),
                name: name.to_string(),
            },
        )
    }

    /// 按显式包 ID 发送数据包。
    pub async fn send_with_id<T: qexed_packet::Packet>(
        &mut self,
        id: i32,
        packet: T,
    ) -> Result<(), TcpConnectError> {
        self.send_raw(Self::build_send_packet(id, packet)?).await
    }

    /// 按包名查询当前协议版本对应的 ID 后发送数据包。
    pub async fn send_by_name<T: qexed_packet::Packet>(
        &mut self,
        name: &str,
        stage: Stage,
        direction: Direction,
        packet: T,
    ) -> Result<(), TcpConnectError> {
        let id = self.packet_id(name, stage, direction)?;
        self.send_with_id(id, packet).await
    }

    /// [`Self::send_with_id`] 的别名：第一个参数为当前协议版本下的包 ID。
    pub async fn send<T: qexed_packet::Packet>(
        &mut self,
        id: i32,
        packet: T,
    ) -> Result<(), TcpConnectError> {
        self.send_with_id(id, packet).await
    }

    pub fn build_send_packet<T: qexed_packet::Packet>(
        id: i32,
        packet: T,
    ) -> Result<Bytes, TcpConnectError> {
        let mut buf = BytesMut::new();
        let mut writer = qexed_packet::PacketWriter::new(&mut buf);
        qexed_packet::net_types::VarInt(id).serialize(&mut writer)?;
        packet.serialize(&mut writer)?;
        Ok(buf.freeze())
    }

    pub async fn send_raw<B: AsRef<[u8]>>(&mut self, payload: B) -> Result<(), TcpConnectError> {
        // 明文 `VarInt(id) + body` 先经出站转译钩子，再走压缩 + 长度前缀 + CFB8 加密；
        // 压缩后的原始帧体在 encode_frame 内先经原始字节 hook。
        let Some(payload) = self
            .state
            .translate_outbound(BytesMut::from(payload.as_ref()))?
        else {
            return Ok(());
        };
        let Some(frame) = self.encode_frame(&payload)? else {
            return Ok(());
        };
        self.send_encoded_frame(frame).await
    }

    /// 直接发送已编码帧（长度前缀 + 可选压缩，仅剩加密）：**已编码帧不经转译**。
    pub async fn send_encoded_frame<B: AsRef<[u8]>>(
        &mut self,
        frame: B,
    ) -> Result<(), TcpConnectError> {
        let frame = BytesMut::from(frame.as_ref());
        let frame = self.encrypt_frame(&frame)?;
        self.writer.write_all(&frame).await?;
        Ok(())
    }

    pub fn encode_payload_frame<B: AsRef<[u8]>>(
        &self,
        payload: B,
    ) -> Result<Bytes, TcpConnectError> {
        Ok(self
            .encode_frame(payload.as_ref())?
            .map(BytesMut::freeze)
            .unwrap_or_default())
    }

    pub async fn flush(&mut self) -> Result<(), TcpConnectError> {
        self.writer.flush().await?;
        Ok(())
    }

    pub async fn shutdown(&mut self) -> Result<(), TcpConnectError> {
        self.writer.shutdown().await?;
        Ok(())
    }

    pub fn get_ref(&self) -> &W {
        &self.writer
    }

    pub fn get_mut(&mut self) -> &mut W {
        &mut self.writer
    }

    pub fn into_inner(self) -> W {
        self.writer
    }

    /// 压缩后、加长度前缀与加密前的原始字节帧 hook 入口；`Ok(None)` 表示丢帧。
    fn encode_frame(&self, payload: &[u8]) -> Result<Option<BytesMut>, TcpConnectError> {
        let max_packet_size = self.state.max_packet_size();
        if payload.len() > max_packet_size {
            return Err(TcpConnectError::PacketTooLarge {
                size: payload.len(),
                max: max_packet_size,
            });
        }

        let mut body = BytesMut::new();

        match self.state.compression_threshold() {
            Some(threshold) => self.write_compressed_body(payload, threshold, &mut body)?,
            None => body.extend_from_slice(payload),
        }

        if self.state.has_active_raw_packet_hooks() {
            // 宿主独占可写 Vec<u8>：整条 hook 链共享同一缓冲，原地改写零拷贝。
            let mut raw = body.to_vec();
            if !self.state.run_raw_packet_hooks(&mut raw)? {
                return Ok(None);
            }
            body = BytesMut::from(raw.as_slice());
        }

        if body.len() > max_packet_size {
            return Err(TcpConnectError::PacketTooLarge {
                size: body.len(),
                max: max_packet_size,
            });
        }

        let mut frame = BytesMut::with_capacity(varint_len(body.len() as i32) + body.len());
        write_varint(body.len() as i32, &mut frame);
        frame.extend_from_slice(&body);
        Ok(Some(frame))
    }

    fn write_compressed_body(
        &self,
        payload: &[u8],
        threshold: i32,
        body: &mut BytesMut,
    ) -> Result<(), TcpConnectError> {
        if threshold >= 0 && payload.len() >= threshold as usize {
            let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
            encoder
                .write_all(payload)
                .map_err(TcpConnectError::CompressionError)?;
            let compressed = encoder
                .finish()
                .map_err(TcpConnectError::CompressionError)?;

            write_varint(payload.len() as i32, body);
            body.extend_from_slice(&compressed);
        } else {
            write_varint(0, body);
            body.extend_from_slice(payload);
        }

        Ok(())
    }

    fn encrypt_frame(&mut self, frame: &BytesMut) -> Result<BytesMut, TcpConnectError> {
        match self.state.encrypt_outgoing(frame)? {
            Some(encrypted) => Ok(BytesMut::from(encrypted.as_slice())),
            None => Ok(frame.clone()),
        }
    }
}

impl PacketSend {
    pub fn new(socket_write: WriteHalf<TcpStream>, compression_threshold: isize) -> Self {
        Self::with_connection_state(
            socket_write,
            compression_threshold,
            ConnectionState::server_default(),
        )
    }

    /// 使用共享 [`ConnectionState`] 创建写半连接。
    ///
    /// `compression_threshold` 仅作为 `set_compression(true)` 时恢复的默认阈值保存
    /// （与改造前 `PacketSend::new` 一致，构造时不立即开启压缩）；当前生效的
    /// 压缩/加密/协议/最大包长均来自 `state`。
    pub fn with_connection_state(
        socket_write: WriteHalf<TcpStream>,
        compression_threshold: isize,
        state: ConnectionState,
    ) -> Self {
        Self {
            inner: PacketSink::with_connection_state(socket_write, state),
            compression_threshold: normalize_threshold(compression_threshold),
        }
    }

    /// 返回与当前写半连接共享同一状态的 [`ConnectionState`] 句柄。
    pub fn connection_state(&self) -> ConnectionState {
        self.inner.connection_state()
    }

    pub fn with_protocol_version(mut self, version: ProtocolVersion) -> Self {
        self.inner.set_protocol_version(version);
        self
    }

    /// 返回与当前写半连接共享同一状态的协议版本 handle。
    pub fn protocol_version(&self) -> ProtocolVersion {
        self.inner.protocol_version()
    }

    pub fn set_protocol_version(&mut self, version: ProtocolVersion) {
        self.inner.set_protocol_version(version);
    }

    /// 接受客户端在 handshake 中声明的协议版本（见 [`ProtocolVersion::accept_client`]）。
    pub fn accept_client_protocol(&self, client: i32) -> Result<i32, ProtocolVersionError> {
        self.inner.accept_client_protocol(client)
    }

    pub fn effective_protocol(&self) -> Result<u32, ProtocolVersionError> {
        self.inner.effective_protocol()
    }

    pub fn packet_id(
        &self,
        name: &str,
        stage: Stage,
        direction: Direction,
    ) -> Result<i32, TcpConnectError> {
        self.inner.packet_id(name, stage, direction)
    }

    pub async fn send_with_id<T: qexed_packet::Packet>(
        &mut self,
        id: i32,
        packet: T,
    ) -> Result<(), TcpConnectError> {
        self.inner.send_with_id(id, packet).await
    }

    pub async fn send_by_name<T: qexed_packet::Packet>(
        &mut self,
        name: &str,
        stage: Stage,
        direction: Direction,
        packet: T,
    ) -> Result<(), TcpConnectError> {
        self.inner.send_by_name(name, stage, direction, packet).await
    }

    /// [`Self::send_with_id`] 的别名：第一个参数为当前协议版本下的包 ID。
    pub async fn send<T: qexed_packet::Packet>(
        &mut self,
        id: i32,
        packet: T,
    ) -> Result<(), TcpConnectError> {
        self.inner.send(id, packet).await
    }

    pub async fn build_send_packet<T: qexed_packet::Packet>(
        id: i32,
        packet: T,
    ) -> Result<Bytes, TcpConnectError> {
        PacketSink::<WriteHalf<TcpStream>>::build_send_packet(id, packet)
    }

    pub async fn send_raw<B: AsRef<[u8]>>(&mut self, payload: B) -> Result<(), TcpConnectError> {
        self.inner.send_raw(payload).await
    }

    pub fn set_compression(&mut self, enabled: bool) {
        if enabled {
            self.inner
                .set_compression_threshold(self.compression_threshold);
        } else {
            self.inner.disable_compression();
        }
    }

    pub fn set_compression_threshold(&mut self, compression_threshold: isize) {
        self.compression_threshold = normalize_threshold(compression_threshold);
        if self.inner.is_compression_enabled() {
            self.inner
                .set_compression_threshold(self.compression_threshold);
        }
    }

    pub fn enable_encryption(&mut self, shared_secret: &[u8]) -> Result<(), TcpConnectError> {
        self.inner.enable_encryption(shared_secret)
    }

    pub fn set_encryption(&mut self, shared_secret: &[u8]) -> Result<(), TcpConnectError> {
        self.inner.set_encryption(shared_secret)
    }

    pub fn disable_encryption(&mut self) {
        self.inner.disable_encryption();
    }

    pub fn is_encryption_enabled(&self) -> bool {
        self.inner.is_encryption_enabled()
    }

    pub fn is_compression_enabled(&self) -> bool {
        self.inner.is_compression_enabled()
    }

    pub async fn flush(&mut self) -> Result<(), TcpConnectError> {
        self.inner.flush().await
    }

    pub async fn shutdown(&mut self) -> Result<(), TcpConnectError> {
        self.inner.shutdown().await
    }

    pub fn get_ref(&self) -> &WriteHalf<TcpStream> {
        self.inner.get_ref()
    }

    pub fn get_mut(&mut self) -> &mut WriteHalf<TcpStream> {
        self.inner.get_mut()
    }

    pub fn into_inner(self) -> WriteHalf<TcpStream> {
        self.inner.into_inner()
    }
}

impl Deref for PacketSend {
    type Target = PacketSink<WriteHalf<TcpStream>>;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl DerefMut for PacketSend {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

fn normalize_threshold(compression_threshold: isize) -> i32 {
    compression_threshold
        .try_into()
        .unwrap_or(if compression_threshold < 0 {
            -1
        } else {
            i32::MAX
        })
}
