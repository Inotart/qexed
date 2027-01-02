use bytes::{Buf, BytesMut};
use flate2::read::ZlibDecoder;
use qexed_packet::error::PacketError;
use qexed_packet::net_types::VarInt;
use qexed_packet::{PacketCodec as _, PacketReader, PacketWriter};
use std::collections::VecDeque;
use std::io::{Cursor, Read};
use std::pin::Pin;
use std::task::{Context, Poll};
use tokio::io::{AsyncRead, ReadBuf};
use tokio_stream::Stream;

use crate::error::{PacketReadVarIntParseError, TcpConnectError};
use crate::protocol::{ProtocolVersion, ProtocolVersionError};
use crate::state::ConnectionState;

const READ_BUFFER_SIZE: usize = 4096;

pub struct PacketStream<R> {
    reader: R,
    buffer: BytesMut,
    pending: VecDeque<BytesMut>,
    state: ConnectionState,
}

impl<R: AsyncRead + Unpin> PacketStream<R> {
    pub fn new(reader: R) -> Self {
        Self::with_connection_state(reader, ConnectionState::server_default())
    }

    /// 使用共享 [`ConnectionState`] 创建读侧。
    ///
    /// 与持有同一 state 的 [`crate::PacketSink`] / [`crate::PacketSend`] 共享协议版本、
    /// 压缩阈值、加密状态与最大包长：任意一侧修改配置，另一侧立即生效。
    pub fn with_connection_state(reader: R, state: ConnectionState) -> Self {
        Self {
            reader,
            buffer: BytesMut::with_capacity(READ_BUFFER_SIZE),
            pending: VecDeque::new(),
            state,
        }
    }

    pub fn with_protocol_version(reader: R, version: ProtocolVersion) -> Self {
        Self::with_connection_state(reader, ConnectionState::from_protocol_version(version))
    }

    /// 返回与当前读侧共享同一状态的 [`ConnectionState`] 句柄。
    ///
    /// 上层可把它交给另一侧（如 [`crate::PacketSink`]）或下一阶段，无需两侧分别 set。
    pub fn connection_state(&self) -> ConnectionState {
        self.state.clone()
    }

    /// 返回与当前读半连接共享同一状态的协议版本 handle。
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

    pub async fn read_packet(&mut self) -> Result<Option<BytesMut>, TcpConnectError> {
        use tokio::io::AsyncReadExt;

        loop {
            if let Some(packet) = self.pending.pop_front() {
                return Ok(Some(packet));
            }

            if let Some(packet) = self.try_parse_packet()? {
                return Ok(Some(packet));
            }

            let mut tmp = [0_u8; READ_BUFFER_SIZE];
            let n = self.reader.read(&mut tmp).await?;

            if n == 0 {
                if self.buffer.is_empty() {
                    return Ok(None);
                }

                return Err(TcpConnectError::ConnectionClosedWithIncompletePacket);
            }

            self.push_read_bytes(&tmp[..n])?;
        }
    }

    fn push_read_bytes(&mut self, bytes: &[u8]) -> Result<(), TcpConnectError> {
        match self.state.decrypt_incoming(bytes)? {
            Some(decrypted) => self.buffer.extend_from_slice(&decrypted),
            None => self.buffer.extend_from_slice(bytes),
        }

        Ok(())
    }

    /// 解析缓冲中已完整的帧；返回 `Ok(None)` 表示需要更多字节，
    /// 被原始字节 hook 或入站转译丢弃的帧会在循环内自动跳过并继续解析下一帧。
    fn try_parse_packet(&mut self) -> Result<Option<BytesMut>, TcpConnectError> {
        loop {
            let Some((packet_len, header_len)) = read_varint_prefix(&self.buffer)? else {
                return Ok(None);
            };

            if packet_len < 0 {
                return Err(TcpConnectError::InvalidPacketLength(packet_len));
            }

            let max_packet_size = self.state.max_packet_size();
            let packet_len = packet_len as usize;
            if packet_len > max_packet_size {
                return Err(TcpConnectError::PacketTooLarge {
                    size: packet_len,
                    max: max_packet_size,
                });
            }

            let frame_len = header_len + packet_len;
            if self.buffer.len() < frame_len {
                return Ok(None);
            }

            let mut frame = self.buffer.split_to(frame_len);
            frame.advance(header_len);

            // 原始网络字节 hook：解密后、解压/转译前的帧体字节。
            // `has_active_raw_packet_hooks` 为假时零分配、零拷贝直通；
            // 有活跃 hook 时以宿主独占可写 Vec<u8> 承载帧体，整条 hook 链原地改写。
            if self.state.has_active_raw_packet_hooks() {
                let mut raw = frame.to_vec();
                if !self.state.run_raw_packet_hooks(&mut raw)? {
                    continue;
                }
                frame = BytesMut::from(raw.as_slice());
            }

            if let Some(packet) = self.decode_frame(frame)? {
                return Ok(Some(packet));
            }
        }
    }

    /// 解密、解压后的明文帧统一经入站转译钩子；`Ok(None)` 表示该帧被丢弃。
    fn decode_frame(&self, frame: BytesMut) -> Result<Option<BytesMut>, TcpConnectError> {
        let Some(threshold) = self.state.compression_threshold() else {
            return self.state.translate_inbound(frame);
        };

        let mut cursor = Cursor::new(frame.as_ref());
        let data_len = read_varint(&mut cursor)?;
        let header_len = cursor.position() as usize;

        if data_len < 0 {
            return Err(TcpConnectError::InvalidCompressedDataLength(data_len));
        }

        if data_len == 0 {
            return self
                .state
                .translate_inbound(BytesMut::from(&frame[header_len..]));
        }

        if data_len < threshold {
            return Err(TcpConnectError::CompressedDataLengthTooSmall {
                size: data_len,
                threshold,
            });
        }

        let max_packet_size = self.state.max_packet_size();
        let expected_len = data_len as usize;
        if expected_len > max_packet_size {
            return Err(TcpConnectError::PacketTooLarge {
                size: expected_len,
                max: max_packet_size,
            });
        }

        let mut decoder = ZlibDecoder::new(&frame[header_len..]).take(expected_len as u64 + 1);
        let mut decompressed = Vec::with_capacity(expected_len);
        decoder
            .read_to_end(&mut decompressed)
            .map_err(TcpConnectError::DecompressionError)?;

        if decompressed.len() != expected_len {
            return Err(TcpConnectError::DecompressionSizeMismatch {
                expected: expected_len,
                actual: decompressed.len(),
            });
        }

        self.state
            .translate_inbound(BytesMut::from(decompressed.as_slice()))
    }
}

impl<R: AsyncRead + Unpin> Stream for PacketStream<R> {
    type Item = Result<BytesMut, TcpConnectError>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        loop {
            if let Some(packet) = self.pending.pop_front() {
                return Poll::Ready(Some(Ok(packet)));
            }

            match self.try_parse_packet() {
                Ok(Some(packet)) => return Poll::Ready(Some(Ok(packet))),
                Ok(None) => {}
                Err(err) => return Poll::Ready(Some(Err(err))),
            }

            let mut tmp = [0_u8; READ_BUFFER_SIZE];
            let mut read_buf = ReadBuf::new(&mut tmp);
            match Pin::new(&mut self.reader).poll_read(cx, &mut read_buf) {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(Ok(())) => {
                    let n = read_buf.filled().len();
                    if n == 0 {
                        if self.buffer.is_empty() {
                            return Poll::Ready(None);
                        }

                        return Poll::Ready(Some(Err(
                            TcpConnectError::ConnectionClosedWithIncompletePacket,
                        )));
                    }

                    if let Err(err) = self.push_read_bytes(&tmp[..n]) {
                        return Poll::Ready(Some(Err(err)));
                    }
                }
                Poll::Ready(Err(err)) => {
                    return Poll::Ready(Some(Err(TcpConnectError::Io(err))));
                }
            }
        }
    }
}

// ---------------- varint helpers ----------------

/// 从完整帧头部解析 Minecraft VarInt，返回 `(值, 占用字节数)`。
///
/// 空帧、截断、5 字节仍带续位、以及第 5 字节有效位超过 `0x0f`（32 位溢出）
/// 均返回错误；如需流式「等待更多字节」语义，请使用 [`read_varint_prefix`]。
pub fn split_packet_id(bytes: &[u8]) -> Result<(i32, usize), PacketReadVarIntParseError> {
    let mut rest = bytes;
    let before = rest.len();
    let mut reader = PacketReader::new(&mut rest);
    match reader.deserialize::<VarInt>() {
        Ok(value) => Ok((value.0, before - rest.len())),
        // 不足 5 字节且仍带续位 = 截断；其余（5 字节续位/第 5 字节溢出）归为过长。
        Err(PacketError::IncompletePacket) if bytes.len() < 5 => {
            Err(PacketReadVarIntParseError::IncompleteError)
        }
        Err(_) => Err(PacketReadVarIntParseError::TooLargeError),
    }
}

pub(crate) fn read_varint<R: Read>(reader: &mut R) -> Result<i32, PacketReadVarIntParseError> {
    // 逐字节读到续位结束（最多 5 字节），再交给 `qexed_packet` 的 VarInt 解码。
    let mut bytes = [0_u8; 5];
    let mut len = 0_usize;
    while len < bytes.len() {
        let mut byte = [0_u8; 1];
        let read = reader
            .read(&mut byte)
            .map_err(PacketReadVarIntParseError::ReadError)?;
        if read == 0 {
            return Err(PacketReadVarIntParseError::IncompleteError);
        }
        bytes[len] = byte[0];
        len += 1;
        if byte[0] & 0x80 == 0 {
            break;
        }
    }
    let mut slice = &bytes[..len];
    let mut packet_reader = PacketReader::new(&mut slice);
    packet_reader
        .deserialize::<VarInt>()
        .map(|value| value.0)
        .map_err(|err| match err {
            PacketError::IncompletePacket => PacketReadVarIntParseError::IncompleteError,
            _ => PacketReadVarIntParseError::TooLargeError,
        })
}

pub(crate) fn read_varint_prefix(bytes: &[u8]) -> Result<Option<(i32, usize)>, TcpConnectError> {
    match split_packet_id(bytes) {
        Ok(parsed) => Ok(Some(parsed)),
        Err(PacketReadVarIntParseError::IncompleteError) => Ok(None),
        Err(err) => Err(TcpConnectError::PacketReadVarIntParseError(err)),
    }
}

/// 写入 Minecraft VarInt（低位先行 7 位 LEB128，最多 5 字节）；委托 `qexed_packet` `VarInt`。
pub fn write_varint(value: i32, buf: &mut BytesMut) {
    let _ = VarInt(value).serialize(&mut PacketWriter::new(buf));
}

/// 返回 [`write_varint`] 编码 `value` 所需字节数（委托 `VarInt` 序列化到栈上 5 字节缓冲）。
pub fn varint_len(value: i32) -> usize {
    let mut buf = [0_u8; 5];
    let total = buf.len();
    let mut slice = &mut buf[..];
    let _ = VarInt(value).serialize(&mut PacketWriter::new(&mut slice));
    total - slice.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_varint_prefix_keeps_streaming_none_semantics() {
        for bytes in [
            &[][..],
            &[0x80][..],
            &[0x80, 0x80][..],
            &[0x80, 0x80, 0x80][..],
            &[0x80, 0x80, 0x80, 0x80][..],
        ] {
            assert_eq!(read_varint_prefix(bytes).unwrap(), None);
        }
        // 5 字节仍带续位 / 第 5 字节溢出，都应立刻报错而非继续等待。
        for bytes in [
            &[0x80, 0x80, 0x80, 0x80, 0x80][..],
            &[0x80, 0x80, 0x80, 0x80, 0x08 | 0x80][..],
            &[0xff, 0xff, 0xff, 0xff, 0x10][..],
            &[0xff, 0xff, 0xff, 0xff, 0x7f][..],
        ] {
            assert!(matches!(
                read_varint_prefix(bytes),
                Err(TcpConnectError::PacketReadVarIntParseError(
                    PacketReadVarIntParseError::TooLargeError
                ))
            ));
        }
        assert_eq!(
            read_varint_prefix(&[0xff, 0xff, 0xff, 0xff, 0x0f]).unwrap(),
            Some((-1, 5))
        );
    }

    #[test]
    fn streaming_read_varint_rejects_fifth_byte_overflow() {
        for bytes in [
            &[0xff_u8, 0xff, 0xff, 0xff, 0x10][..],
            &[0xff, 0xff, 0xff, 0xff, 0x7f][..],
            &[0x80, 0x80, 0x80, 0x80, 0x80][..],
        ] {
            let mut cursor = Cursor::new(bytes);
            assert!(matches!(
                read_varint(&mut cursor),
                Err(PacketReadVarIntParseError::TooLargeError)
            ));
        }
        let mut cursor = Cursor::new(&[0xff_u8, 0xff, 0xff, 0xff, 0x0f][..]);
        assert_eq!(read_varint(&mut cursor).unwrap(), -1);
    }
}
