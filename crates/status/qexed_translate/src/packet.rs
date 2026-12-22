//! 与具体 wire 类型解耦的转译单元 [`TranslatedPacket`]。
//!
//! `qexed_network::PacketStream::read_packet()` 返回的是去掉长度前缀、
//! 保留「VarInt 包 ID + 包体」的 `BytesMut`。本模块直接在该字节形态上工作，
//! 复用 `qexed_network` 公开的无状态 VarInt 原语
//! （`split_packet_id` / `write_varint` / `varint_len`），
//! 仍不依赖 `qexed_network` 的泛型读/写类型；与网络层的对接由
//! [`crate::NetworkTranslator`] 实现 `qexed_network::PacketTranslator` 完成。

use bytes::BytesMut;
use qexed_packet_id_table::{Direction, Stage, packet_name_of_id, protocol_id_of_packet};

use crate::error::TranslateError;

/// 一个可逐跳改写的最小包信封。
///
/// - `name` 为完整资源名（如 `minecraft:keep_alive`），跨版本稳定，是转译的主键；
/// - `stage` / `direction` 决定查表分组；
/// - `payload` 是 VarInt 包 ID 之后的包体，由各跳按增量规则改写；
/// - `skipped` 为真时该帧被丢弃，后续跳与 `to_frame` 均不再处理。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranslatedPacket {
    pub name: String,
    pub stage: Stage,
    pub direction: Direction,
    pub payload: BytesMut,
    pub skipped: bool,
}

impl TranslatedPacket {
    /// 直接构造一个信封（用于测试、以及由上层按名构造出站包）。
    pub fn new(
        name: impl Into<String>,
        stage: Stage,
        direction: Direction,
        payload: BytesMut,
    ) -> Self {
        Self {
            name: name.into(),
            stage,
            direction,
            payload,
            skipped: false,
        }
    }

    /// 标记该帧应被跳过（网络层返回 `Ok(None)`）。
    pub fn skip(&mut self) {
        self.skipped = true;
    }

    /// 从网络层帧构造：拆出 VarInt 包 ID → 反查包名 → 保留剩余包体。
    ///
    /// `frame` 必须已经是 `PacketStream::read_packet()` 的形态：
    /// 即不含外层包长前缀，首部为 VarInt 包 ID。
    pub fn from_frame(
        mut frame: BytesMut,
        protocol: i32,
        stage: Stage,
        direction: Direction,
    ) -> Result<Self, TranslateError> {
        let (id, header_len) = qexed_network::split_packet_id(&frame)
            .map_err(|e| TranslateError::FrameDecode(e.to_string()))?;
        let name = packet_name_of_id(protocol as u32, stage, direction, id)
            .ok_or(TranslateError::UnknownPacketId(protocol, id))?;
        Ok(Self {
            name: name.to_string(),
            stage,
            direction,
            payload: frame.split_off(header_len),
            skipped: false,
        })
    }

    /// 还原为网络层帧：查目标协议包 ID → 写入 VarInt + 包体。
    ///
    /// 返回值可直接交给 `PacketSink::send_raw`（压缩/加密仍由网络层负责）。
    pub fn to_frame(&self, protocol: i32) -> Result<BytesMut, TranslateError> {
        let id = protocol_id_of_packet(protocol as u32, self.stage, self.direction, &self.name)
            .ok_or_else(|| TranslateError::UnknownPacketName(protocol, self.name.clone()))?;
        let mut frame = BytesMut::with_capacity(
            qexed_network::varint_len(id) + self.payload.len(),
        );
        qexed_network::write_varint(id, &mut frame);
        frame.extend_from_slice(&self.payload);
        Ok(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varint_multi_byte_boundary() {
        let mut buf = BytesMut::new();
        qexed_network::write_varint(128, &mut buf);
        assert_eq!(&buf[..], &[0x80, 0x01]);
        assert_eq!(qexed_network::split_packet_id(&buf).unwrap(), (128, 2));

        buf.clear();
        qexed_network::write_varint(144, &mut buf);
        assert_eq!(qexed_network::split_packet_id(&buf).unwrap(), (144, 2));

        buf.clear();
        qexed_network::write_varint(0, &mut buf);
        assert_eq!(&buf[..], &[0x00]);
        assert_eq!(qexed_network::split_packet_id(&buf).unwrap(), (0, 1));
    }

    #[test]
    fn truncated_varint_is_frame_decode_error() {
        let err = qexed_network::split_packet_id(&[0x80, 0x80, 0x80, 0x80, 0x80]).unwrap_err();
        assert!(matches!(
            err,
            qexed_network::error::PacketReadVarIntParseError::TooLargeError
        ));
        let err = TranslatedPacket::from_frame(
            BytesMut::from(&[0x80u8][..]),
            779,
            Stage::Play,
            Direction::Clientbound,
        )
        .unwrap_err();
        assert!(matches!(err, TranslateError::FrameDecode(_)));
    }

    #[test]
    fn fifth_byte_overflow_is_frame_decode_error() {
        for bad in [
            &[0xff_u8, 0xff, 0xff, 0xff, 0x10][..],
            &[0xff, 0xff, 0xff, 0xff, 0x7f][..],
        ] {
            let err = TranslatedPacket::from_frame(
                BytesMut::from(bad),
                779,
                Stage::Play,
                Direction::Clientbound,
            )
            .unwrap_err();
            assert!(matches!(err, TranslateError::FrameDecode(_)));
        }
    }
}
