use bytes::{Buf, BytesMut};
use flate2::read::ZlibDecoder;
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

    fn try_parse_packet(&mut self) -> Result<Option<BytesMut>, TcpConnectError> {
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
        self.decode_frame(frame).map(Some)
    }

    fn decode_frame(&self, frame: BytesMut) -> Result<BytesMut, TcpConnectError> {
        let Some(threshold) = self.state.compression_threshold() else {
            return Ok(frame);
        };

        let mut cursor = Cursor::new(frame.as_ref());
        let data_len = read_varint(&mut cursor)?;
        let header_len = cursor.position() as usize;

        if data_len < 0 {
            return Err(TcpConnectError::InvalidCompressedDataLength(data_len));
        }

        if data_len == 0 {
            return Ok(BytesMut::from(&frame[header_len..]));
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

        Ok(BytesMut::from(decompressed.as_slice()))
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

pub(crate) fn read_varint<R: Read>(reader: &mut R) -> Result<i32, PacketReadVarIntParseError> {
    let mut value = 0_i32;

    for position in 0..5 {
        let mut byte = [0_u8; 1];
        let read = reader
            .read(&mut byte)
            .map_err(PacketReadVarIntParseError::ReadError)?;

        if read == 0 {
            return Err(PacketReadVarIntParseError::IncompleteError);
        }

        value |= ((byte[0] & 0x7f) as i32) << (7 * position);
        if (byte[0] & 0x80) == 0 {
            return Ok(value);
        }
    }

    Err(PacketReadVarIntParseError::TooLargeError)
}

pub(crate) fn read_varint_prefix(bytes: &[u8]) -> Result<Option<(i32, usize)>, TcpConnectError> {
    let mut value = 0_i32;

    for (position, byte) in bytes.iter().take(5).enumerate() {
        value |= ((*byte & 0x7f) as i32) << (7 * position);
        if (*byte & 0x80) == 0 {
            return Ok(Some((value, position + 1)));
        }
    }

    if bytes.len() < 5 {
        Ok(None)
    } else {
        Err(TcpConnectError::PacketReadVarIntParseError(
            PacketReadVarIntParseError::TooLargeError,
        ))
    }
}

pub(crate) fn write_varint(value: i32, buf: &mut BytesMut) {
    let mut value = value as u32;

    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        buf.extend_from_slice(&[byte]);

        if value == 0 {
            break;
        }
    }
}

pub(crate) fn varint_len(value: i32) -> usize {
    let mut value = value as u32;
    let mut len = 1;

    while value >= 0x80 {
        value >>= 7;
        len += 1;
    }

    len
}
