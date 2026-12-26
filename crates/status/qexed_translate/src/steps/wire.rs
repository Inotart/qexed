//! 逐字段 VarInt/String/原始整数线编解码游标。
//!
//! 只作用于 `TranslatedPacket::payload`（包 ID 之后），用于真实 `ProtocolStep`
//! 做完整字段解析与重编码，避免任何依赖固定偏移的字节拼接。

use bytes::BytesMut;

use crate::error::TranslateError;

/// 最小字符串长度上限（Minecraft 协议 VarInt 前缀，防止畸形帧过度读取）。
const MAX_STRING_LEN: i32 = 262_144;

pub(crate) struct WireCursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> WireCursor<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    pub fn is_empty(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    pub fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }

    pub fn position(&self) -> usize {
        self.pos
    }

    pub fn full_slice(&self) -> &'a [u8] {
        self.bytes
    }

    /// 返回从 `start` 到当前游标位置之间的已消费字节切片。
    pub fn slice_from(&self, start: usize) -> &'a [u8] {
        &self.bytes[start..self.pos]
    }

    pub fn read_varint(&mut self) -> Result<i32, TranslateError> {
        let (value, len) = qexed_network::split_packet_id(&self.bytes[self.pos..])
            .map_err(|e| TranslateError::FrameDecode(format!("VarInt: {e}")))?;
        self.pos += len;
        Ok(value)
    }

    pub fn read_bool(&mut self) -> Result<bool, TranslateError> {
        match self.read_u8()? {
            0 => Ok(false),
            1 => Ok(true),
            other => Err(TranslateError::FrameDecode(format!(
                "bool 非法字节: {other:#04x}"
            ))),
        }
    }

    pub fn read_u8(&mut self) -> Result<u8, TranslateError> {
        let byte = *self.bytes.get(self.pos).ok_or_else(|| {
            TranslateError::FrameDecode("u8: 载荷提前结束".to_string())
        })?;
        self.pos += 1;
        Ok(byte)
    }

    pub fn read_u32(&mut self) -> Result<u32, TranslateError> {
        let slice = self.read_bytes(4)?;
        Ok(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
    }

    pub fn read_i32(&mut self) -> Result<i32, TranslateError> {
        let slice = self.read_bytes(4)?;
        Ok(i32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
    }

    pub fn read_f32(&mut self) -> Result<f32, TranslateError> {
        Ok(f32::from_bits(self.read_u32()?))
    }

    pub fn read_f64(&mut self) -> Result<f64, TranslateError> {
        let slice = self.read_bytes(8)?;
        let mut arr = [0_u8; 8];
        arr.copy_from_slice(slice);
        Ok(f64::from_bits(u64::from_be_bytes(arr)))
    }

    pub fn read_i64(&mut self) -> Result<i64, TranslateError> {
        let slice = self.read_bytes(8)?;
        let mut arr = [0_u8; 8];
        arr.copy_from_slice(slice);
        Ok(i64::from_be_bytes(arr))
    }

    pub fn read_i16(&mut self) -> Result<i16, TranslateError> {
        let slice = self.read_bytes(2)?;
        Ok(i16::from_be_bytes([slice[0], slice[1]]))
    }

    /// VarLong（64 位 LEB128，最多 10 字节）。
    pub fn read_varlong(&mut self) -> Result<i64, TranslateError> {
        let mut value: u64 = 0;
        for i in 0..10 {
            let byte = self.read_u8()?;
            value |= ((byte & 0x7f) as u64) << (i * 7);
            if byte & 0x80 == 0 {
                return Ok(value as i64);
            }
        }
        Err(TranslateError::FrameDecode("VarLong 超过 10 字节".into()))
    }

    pub fn read_string(&mut self) -> Result<String, TranslateError> {
        let len = self.read_varint()?;
        if !(0..=MAX_STRING_LEN).contains(&len) {
            return Err(TranslateError::FrameDecode(format!(
                "String 长度非法: {len}"
            )));
        }
        let slice = self.read_bytes(len as usize)?;
        std::str::from_utf8(slice)
            .map(str::to_string)
            .map_err(|e| TranslateError::FrameDecode(format!("String 非 UTF-8: {e}")))
    }

    pub fn read_bytes(&mut self, len: usize) -> Result<&'a [u8], TranslateError> {
        let end = self.pos.checked_add(len).ok_or_else(|| {
            TranslateError::FrameDecode("长度溢出".to_string())
        })?;
        let slice = self.bytes.get(self.pos..end).ok_or_else(|| {
            TranslateError::FrameDecode(format!(
                "载荷不足: 需要 {len} 字节，剩余 {}",
                self.remaining()
            ))
        })?;
        self.pos = end;
        Ok(slice)
    }

    pub fn ensure_consumed(&self) -> Result<(), TranslateError> {
        if self.is_empty() {
            Ok(())
        } else {
            Err(TranslateError::FrameDecode(format!(
                "载荷尾部多余 {} 字节",
                self.remaining()
            )))
        }
    }
}

pub(crate) fn write_varint(buf: &mut BytesMut, value: i32) {
    qexed_network::write_varint(value, buf);
}

pub(crate) fn write_u8(buf: &mut BytesMut, value: u8) {
    buf.extend_from_slice(&[value]);
}

pub(crate) fn write_bool(buf: &mut BytesMut, value: bool) {
    buf.extend_from_slice(&[u8::from(value)]);
}

pub(crate) fn write_i32(buf: &mut BytesMut, value: i32) {
    buf.extend_from_slice(&value.to_be_bytes());
}

pub(crate) fn write_f32(buf: &mut BytesMut, value: f32) {
    buf.extend_from_slice(&value.to_bits().to_be_bytes());
}

pub(crate) fn write_f64(buf: &mut BytesMut, value: f64) {
    buf.extend_from_slice(&value.to_bits().to_be_bytes());
}

pub(crate) fn write_i64(buf: &mut BytesMut, value: i64) {
    buf.extend_from_slice(&value.to_be_bytes());
}

pub(crate) fn write_string(buf: &mut BytesMut, text: &str) {
    write_varint(buf, text.len() as i32);
    buf.extend_from_slice(text.as_bytes());
}
