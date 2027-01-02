//! 协议 779（Minecraft Java 26.4.1）Server Code of Conduct 两包的纯函数编解码。
//!
//! 字节码依据（`joined-26.4.1.jar`）：
//! - `net.minecraft.network.protocol.configuration.ClientboundCodeOfConductPacket`：
//!   `STREAM_CODEC = StreamCodec.composite(ByteBufCodecs.STRING_UTF8, ...)`，
//!   且 `ByteBufCodecs.STRING_UTF8 = ByteBufCodecs.stringUtf8(32767)`
//!   （VarInt 长度前缀 + 最多 32767 字节 UTF-8）。
//! - `net.minecraft.network.protocol.configuration.ServerboundAcceptCodeOfConductPacket`：
//!   `STREAM_CODEC = StreamCodec.unit(INSTANCE)`（空载荷）。
//! - `net.minecraft.network.protocol.configuration.ConfigurationPacketTypes`：
//!   `CLIENTBOUND_CODE_OF_CONDUCT` / `SERVERBOUND_ACCEPT_CODE_OF_CONDUCT`。
//! - 包 ID 由 `qexed_packet_id_table` 的 `data/779.json` 核实：
//!   `minecraft:code_of_conduct` = 20，`minecraft:accept_code_of_conduct` = 9。
//!
//! 本模块严格拒绝截断、尾随字节、非法 UTF-8、超长字符串、负数长度和错误包 ID。

use thiserror::Error;

/// 基准协议号（26.4.1）。
pub const PROTOCOL: u32 = 779;
/// 779 Configuration Clientbound `minecraft:code_of_conduct` 包 ID。
pub const CLIENTBOUND_CODE_OF_CONDUCT_ID: i32 = 20;
/// 779 Configuration Serverbound `minecraft:accept_code_of_conduct` 包 ID。
pub const SERVERBOUND_ACCEPT_CODE_OF_CONDUCT_ID: i32 = 9;
/// `ByteBufCodecs.STRING_UTF8` 的 UTF-8 字节长度上限。
pub const MAX_CODE_OF_CONDUCT_BYTES: usize = 32767;
/// VarInt 最大字节数（协议 32 位整数）。
pub const MAX_VARINT_BYTES: usize = 5;

/// 编解码错误。
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CodecError {
    /// 帧或 VarInt 在读满前结束。
    #[error("truncated code-of-conduct frame")]
    Truncated,
    /// 解码完成后仍有剩余字节。
    #[error("trailing bytes in code-of-conduct frame")]
    TrailingBytes,
    /// 字符串不是合法 UTF-8。
    #[error("invalid UTF-8 in code-of-conduct text")]
    InvalidUtf8,
    /// 字符串长度为负。
    #[error("negative string length: {0}")]
    NegativeLength(i32),
    /// 字符串超过 `stringUtf8(32767)` 上限。
    #[error("code-of-conduct text exceeds {MAX_CODE_OF_CONDUCT_BYTES} UTF-8 bytes: {0}")]
    TooLong(usize),
    /// VarInt 超过 5 字节。
    #[error("VarInt too long")]
    VarIntTooLong,
    /// 完整帧的包 ID 与预期不符。
    #[error("unexpected packet id {actual}, expected {expected}")]
    UnexpectedPacketId { expected: i32, actual: i32 },
}

/// `ClientboundCodeOfConductPacket(String codeOfConduct)` 载荷模型。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClientboundCodeOfConductPacket {
    /// 待显示的准则正文（已由上层剥离格式化代码）。
    pub code_of_conduct: String,
}

impl ClientboundCodeOfConductPacket {
    /// 构造包。
    pub fn new(code_of_conduct: impl Into<String>) -> Self {
        Self {
            code_of_conduct: code_of_conduct.into(),
        }
    }

    /// 编码为完整 Configuration 帧：`VarInt(20) + payload`。
    #[must_use]
    pub fn encode_frame(&self) -> Vec<u8> {
        encode_frame_clientbound(self)
    }
}

/// `ServerboundAcceptCodeOfConductPacket.INSTANCE`（空载荷）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ServerboundAcceptCodeOfConductPacket;

impl ServerboundAcceptCodeOfConductPacket {
    /// 单例实例（对齐原版 `INSTANCE`）。
    pub const INSTANCE: Self = Self;

    /// 编码为完整 Configuration 帧：`VarInt(9)`。
    #[must_use]
    pub fn encode_frame(&self) -> Vec<u8> {
        encode_frame_serverbound(self)
    }
}

/// 写入 VarInt（最多 5 字节）。
pub fn write_varint(buf: &mut Vec<u8>, value: i32) {
    let mut remaining = value as u32;
    loop {
        let byte = (remaining & 0x7F) as u8;
        remaining >>= 7;
        if remaining == 0 {
            buf.push(byte);
            break;
        }
        buf.push(byte | 0x80);
    }
}

/// 严格读取 VarInt：拒绝截断与 5 字节以上编码。
pub fn read_varint(bytes: &[u8], cursor: &mut usize) -> Result<i32, CodecError> {
    let mut result = 0_u32;
    for index in 0..MAX_VARINT_BYTES {
        let byte = *bytes.get(*cursor + index).ok_or(CodecError::Truncated)?;
        result |= ((byte & 0x7F) as u32) << (7 * index);
        if byte & 0x80 == 0 {
            *cursor += index + 1;
            return Ok(result as i32);
        }
    }
    Err(CodecError::VarIntTooLong)
}

/// 编码 `ClientboundCodeOfConductPacket` 载荷（VarInt 长度 + UTF-8）。
pub fn encode_clientbound(packet: &ClientboundCodeOfConductPacket) -> Result<Vec<u8>, CodecError> {
    let bytes = packet.code_of_conduct.as_bytes();
    if bytes.len() > MAX_CODE_OF_CONDUCT_BYTES {
        return Err(CodecError::TooLong(bytes.len()));
    }
    let mut out = Vec::with_capacity(3 + bytes.len());
    write_varint(&mut out, bytes.len() as i32);
    out.extend_from_slice(bytes);
    Ok(out)
}

/// 严格解码 `ClientboundCodeOfConductPacket` 载荷：拒绝截断、尾随字节、非法 UTF-8 与超长。
pub fn decode_clientbound(payload: &[u8]) -> Result<ClientboundCodeOfConductPacket, CodecError> {
    let mut cursor = 0_usize;
    let len = read_varint(payload, &mut cursor)?;
    if len < 0 {
        return Err(CodecError::NegativeLength(len));
    }
    let len = len as usize;
    if len > MAX_CODE_OF_CONDUCT_BYTES {
        return Err(CodecError::TooLong(len));
    }
    let end = cursor.checked_add(len).ok_or(CodecError::Truncated)?;
    let slice = payload.get(cursor..end).ok_or(CodecError::Truncated)?;
    if end != payload.len() {
        return Err(CodecError::TrailingBytes);
    }
    let text = std::str::from_utf8(slice).map_err(|_| CodecError::InvalidUtf8)?;
    Ok(ClientboundCodeOfConductPacket::new(text))
}

/// 编码 `ClientboundCodeOfConductPacket` 完整 Configuration 帧。
pub fn encode_frame_clientbound(packet: &ClientboundCodeOfConductPacket) -> Vec<u8> {
    let payload = encode_clientbound(packet).expect("encoded text must fit stringUtf8(32767)");
    let mut frame = Vec::with_capacity(5 + payload.len());
    write_varint(&mut frame, CLIENTBOUND_CODE_OF_CONDUCT_ID);
    frame.extend_from_slice(&payload);
    frame
}

/// 严格解码完整 779 Configuration Clientbound 帧（校验包 ID 20）。
pub fn decode_frame_clientbound(
    frame: &[u8],
) -> Result<ClientboundCodeOfConductPacket, CodecError> {
    let mut cursor = 0_usize;
    let id = read_varint(frame, &mut cursor)?;
    if id != CLIENTBOUND_CODE_OF_CONDUCT_ID {
        return Err(CodecError::UnexpectedPacketId {
            expected: CLIENTBOUND_CODE_OF_CONDUCT_ID,
            actual: id,
        });
    }
    decode_clientbound(frame.get(cursor..).ok_or(CodecError::Truncated)?)
}

/// 编码 `ServerboundAcceptCodeOfConductPacket` 载荷（空字节串）。
#[must_use]
pub fn encode_serverbound(_packet: &ServerboundAcceptCodeOfConductPacket) -> Vec<u8> {
    Vec::new()
}

/// 严格解码 `ServerboundAcceptCodeOfConductPacket` 载荷：任何额外字节均拒绝。
pub fn decode_serverbound(
    payload: &[u8],
) -> Result<ServerboundAcceptCodeOfConductPacket, CodecError> {
    if payload.is_empty() {
        Ok(ServerboundAcceptCodeOfConductPacket::INSTANCE)
    } else {
        Err(CodecError::TrailingBytes)
    }
}

/// 编码 `ServerboundAcceptCodeOfConductPacket` 完整 Configuration 帧。
#[must_use]
pub fn encode_frame_serverbound(_packet: &ServerboundAcceptCodeOfConductPacket) -> Vec<u8> {
    let mut frame = Vec::with_capacity(5);
    write_varint(&mut frame, SERVERBOUND_ACCEPT_CODE_OF_CONDUCT_ID);
    frame
}

/// 严格解码完整 779 Configuration Serverbound 帧（校验包 ID 9 且无载荷）。
pub fn decode_frame_serverbound(
    frame: &[u8],
) -> Result<ServerboundAcceptCodeOfConductPacket, CodecError> {
    let mut cursor = 0_usize;
    let id = read_varint(frame, &mut cursor)?;
    if id != SERVERBOUND_ACCEPT_CODE_OF_CONDUCT_ID {
        return Err(CodecError::UnexpectedPacketId {
            expected: SERVERBOUND_ACCEPT_CODE_OF_CONDUCT_ID,
            actual: id,
        });
    }
    decode_serverbound(frame.get(cursor..).ok_or(CodecError::Truncated)?)
}

#[cfg(test)]
mod tests {
    use qexed_packet_id_table::{Direction, Stage, packet_name_of_id, protocol_id_of_packet};

    use super::*;

    #[test]
    fn packet_ids_match_779_table() {
        assert_eq!(
            protocol_id_of_packet(
                PROTOCOL,
                Stage::Configuration,
                Direction::Clientbound,
                "minecraft:code_of_conduct"
            ),
            Some(CLIENTBOUND_CODE_OF_CONDUCT_ID)
        );
        assert_eq!(
            packet_name_of_id(
                PROTOCOL,
                Stage::Configuration,
                Direction::Clientbound,
                CLIENTBOUND_CODE_OF_CONDUCT_ID
            ),
            Some("minecraft:code_of_conduct")
        );
        assert_eq!(
            protocol_id_of_packet(
                PROTOCOL,
                Stage::Configuration,
                Direction::Serverbound,
                "minecraft:accept_code_of_conduct"
            ),
            Some(SERVERBOUND_ACCEPT_CODE_OF_CONDUCT_ID)
        );
        assert_eq!(
            packet_name_of_id(
                PROTOCOL,
                Stage::Configuration,
                Direction::Serverbound,
                SERVERBOUND_ACCEPT_CODE_OF_CONDUCT_ID
            ),
            Some("minecraft:accept_code_of_conduct")
        );
    }

    #[test]
    fn clientbound_payload_roundtrips_utf8_and_max_length() {
        for text in ["", "Be kind.", "请遵守规则 §k隐藏", "🎉"] {
            let packet = ClientboundCodeOfConductPacket::new(text);
            let payload = encode_clientbound(&packet).expect("valid text");
            assert_eq!(decode_clientbound(&payload), Ok(packet));
        }
        let max = "a".repeat(MAX_CODE_OF_CONDUCT_BYTES);
        let packet = ClientboundCodeOfConductPacket::new(max);
        let encoded = encode_clientbound(&packet).expect("max length must be accepted");
        assert_eq!(encoded.len(), 3 + MAX_CODE_OF_CONDUCT_BYTES); // VarInt(32767) = 3 bytes
        assert_eq!(decode_clientbound(&encoded), Ok(packet));
    }

    #[test]
    fn clientbound_rejects_malformed_frames() {
        let valid = encode_clientbound(&ClientboundCodeOfConductPacket::new("hello"))
            .expect("valid payload");
        assert_eq!(decode_clientbound(&valid[..valid.len() - 1]), Err(CodecError::Truncated));
        assert_eq!(decode_clientbound(&[]), Err(CodecError::Truncated));
        let mut trailing = valid.clone();
        trailing.push(0);
        assert_eq!(decode_clientbound(&trailing), Err(CodecError::TrailingBytes));
        assert_eq!(decode_clientbound(&[0x02, 0xFF, 0xFE]), Err(CodecError::InvalidUtf8));
        assert_eq!(decode_clientbound(&[0xFF, 0xFF, 0xFF, 0xFF, 0x0F]), Err(CodecError::NegativeLength(-1)));
        assert_eq!(decode_clientbound(&[0xFF, 0xFF, 0xFF, 0xFF, 0x07]), Err(CodecError::TooLong(2147483647)));
        assert_eq!(
            encode_clientbound(&ClientboundCodeOfConductPacket::new("a".repeat(MAX_CODE_OF_CONDUCT_BYTES + 1))),
            Err(CodecError::TooLong(MAX_CODE_OF_CONDUCT_BYTES + 1))
        );
        assert_eq!(decode_clientbound(&[0x80; 6]), Err(CodecError::VarIntTooLong));
        assert_eq!(decode_frame_clientbound(&encode_frame_serverbound(&ServerboundAcceptCodeOfConductPacket)), Err(CodecError::UnexpectedPacketId { expected: 20, actual: 9 }));
    }

    #[test]
    fn serverbound_frame_is_empty_and_strict() {
        let packet = ServerboundAcceptCodeOfConductPacket::INSTANCE;
        assert_eq!(encode_serverbound(&packet), Vec::<u8>::new());
        assert_eq!(decode_serverbound(&[]), Ok(packet));
        assert_eq!(decode_serverbound(&[0x00]), Err(CodecError::TrailingBytes));
        let frame = encode_frame_serverbound(&packet);
        assert_eq!(frame, vec![SERVERBOUND_ACCEPT_CODE_OF_CONDUCT_ID as u8]);
        assert_eq!(decode_frame_serverbound(&frame), Ok(packet));
        assert_eq!(decode_frame_serverbound(&[]), Err(CodecError::Truncated));
        assert_eq!(decode_frame_serverbound(&[20]), Err(CodecError::UnexpectedPacketId { expected: 9, actual: 20 }));
        assert_eq!(decode_frame_serverbound(&[9, 0]), Err(CodecError::TrailingBytes));
    }
}
