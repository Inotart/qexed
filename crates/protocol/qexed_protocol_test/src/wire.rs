//! 线格式辅助：VarInt / String / Bool / 匿名 NBT / 文本组件与逐包日志。

use std::collections::HashMap;

use bytes::{Buf, BytesMut};
use qexed_nbt::{Tag, net::NetNbtIo};
use qexed_packet::error::PacketError;
use qexed_packet::{PacketCodec, PacketReader, PacketWriter};
use qexed_packet_id_table::{Direction, Stage};
use serde::Serialize;

use crate::ProbeError;

/// 单帧收发记录（用于报告与逐包诊断）。
#[derive(Debug, Clone, Serialize)]
pub struct PacketLog {
    pub stage: &'static str,
    pub direction: &'static str,
    pub id: i32,
    pub name: Option<String>,
    pub len: usize,
}

impl PacketLog {
    pub fn new(stage: Stage, direction: Direction, id: i32, name: Option<&str>, len: usize) -> Self {
        Self {
            stage: stage.as_str(),
            direction: direction.as_str(),
            id,
            name: name.map(ToOwned::to_owned),
            len,
        }
    }
}

/// 捕获的原始协议帧（用于交给对应版本原版客户端解码器逐帧验证）。
#[derive(Debug, Clone, Serialize)]
pub struct CapturedFrame {
    pub stage: &'static str,
    pub direction: &'static str,
    pub id: i32,
    pub hex: String,
}

/// 十六进制编码（用于原版客户端解码器逐帧回放）。
pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0f) as usize] as char);
    }
    s
}

/// 从帧中拆出 VarInt 包 ID 与载荷。
pub fn split_frame(frame: &BytesMut) -> Result<(i32, &[u8]), ProbeError> {
    let (id, header_len) = qexed_network::split_packet_id(frame).map_err(|_| ProbeError::MalformedFrame)?;
    Ok((id, &frame[header_len..]))
}

/// 读取 VarInt（最多 5 字节，按有符号 i32 语义）。
pub fn read_varint(payload: &[u8], cursor: &mut usize) -> Result<i32, ProbeError> {
    let mut value: u32 = 0;
    for position in 0..5 {
        let byte = *payload
            .get(*cursor)
            .ok_or_else(|| ProbeError::decode("truncated VarInt"))?;
        *cursor += 1;
        let bits = (byte & 0x7f) as u32;
        if position == 4 && bits > 0x0f {
            return Err(ProbeError::decode("VarInt overflow"));
        }
        value |= bits << (7 * position);
        if byte & 0x80 == 0 {
            return Ok(value as i32);
        }
    }
    Err(ProbeError::decode("VarInt too long"))
}

/// 读取带 VarInt 长度前缀的 UTF-8 字符串。
pub fn read_string(payload: &[u8], cursor: &mut usize) -> Result<String, ProbeError> {
    let len = read_varint(payload, cursor)?;
    if len < 0 {
        return Err(ProbeError::decode("negative string length"));
    }
    let end = cursor
        .checked_add(len as usize)
        .ok_or_else(|| ProbeError::decode("string length overflow"))?;
    let bytes = payload
        .get(*cursor..end)
        .ok_or_else(|| ProbeError::decode("truncated string"))?;
    *cursor = end;
    String::from_utf8(bytes.to_vec()).map_err(|e| ProbeError::decode(format!("invalid UTF-8: {e}")))
}

/// 读取布尔字节（0/1）。
pub fn read_bool(payload: &[u8], cursor: &mut usize) -> Result<bool, ProbeError> {
    let byte = *payload
        .get(*cursor)
        .ok_or_else(|| ProbeError::decode("truncated bool"))?;
    *cursor += 1;
    match byte {
        0 => Ok(false),
        1 => Ok(true),
        other => Err(ProbeError::decode(format!("invalid bool byte {other:#x}"))),
    }
}

pub fn write_varint_into(out: &mut Vec<u8>, value: i32) {
    let mut value = value as u32;
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if value == 0 {
            break;
        }
    }
}

pub fn write_string_into(out: &mut Vec<u8>, text: &str) {
    write_varint_into(out, text.len() as i32);
    out.extend_from_slice(text.as_bytes());
}

/// 用生成的包布局解码载荷，要求恰好消费全部字节。
pub fn decode_typed<T: PacketCodec>(payload: &[u8]) -> Result<T, ProbeError> {
    let mut slice = payload;
    let mut reader = PacketReader::new(&mut slice);
    let value = reader.deserialize::<T>().map_err(ProbeError::from)?;
    if slice.has_remaining() {
        return Err(ProbeError::decode(format!(
            "trailing {} bytes after typed decode",
            slice.remaining()
        )));
    }
    Ok(value)
}

/// 用生成的包布局编码载荷。
pub fn encode_typed<T: PacketCodec>(value: &T) -> Result<BytesMut, ProbeError> {
    let mut out = BytesMut::new();
    let mut writer = PacketWriter::new(&mut out);
    value.serialize(&mut writer).map_err(ProbeError::from)?;
    Ok(out)
}

/// 解析匿名 NBT root（无根名 compound），要求恰好消费全部字节。
pub fn parse_net_nbt(payload: &[u8]) -> Result<Option<HashMap<String, Tag>>, ProbeError> {
    let mut reader = CountingReader { data: payload, pos: 0 };
    let tag = NetNbtIo::from_reader(&mut reader, false).map_err(|e| {
        ProbeError::decode(format!(
            "{e} at offset {} / {} bytes, prefix={:02x?}",
            reader.pos,
            payload.len(),
            &payload[..payload.len().min(16)]
        ))
    })?;
    if reader.pos != payload.len() {
        return Err(ProbeError::decode(format!(
            "trailing {} bytes after network NBT",
            payload.len() - reader.pos
        )));
    }
    match tag {
        Tag::End => Ok(None),
        Tag::Compound(map) => Ok(Some(map.as_ref().clone())),
        _ => Err(ProbeError::decode("network NBT root is not a compound")),
    }
}

/// 从断开包载荷中提取可读文案：兼容 JSON 文本组件、匿名 NBT 文本组件与纯文本。
pub fn extract_disconnect_text(payload: &[u8]) -> String {
    let raw = String::from_utf8_lossy(payload);
    if let Ok(json) = serde_json::from_str::<serde_json::Value>(raw.trim()) {
        if let Some(text) = json.get("text").and_then(|v| v.as_str()) {
            return text.to_string();
        }
        if let Some(text) = json.as_str() {
            return text.to_string();
        }
    }
    if let Ok(Some(map)) = parse_net_nbt(payload)
        && let Some(Tag::String(text)) = map.get("text") {
            return text.to_string();
        }
    raw.trim().to_string()
}

/// 解析 764/765 单帧 `registry_data` 的旧版匿名 NBT compound。
///
/// 与标准网络 NBT 的差异：`TAG_List(elem=TAG_Compound)` 的每个元素前额外带
/// `elem_tag(0x0a) + u16 空名(0x0000)` 前缀（原 764/765 快照投影格式；当前默认仅 779，多协议由外部裸字节插件/代理承担）。
/// 返回顶层注册表 ID 集合，并校验字节恰好消费完毕。
pub fn parse_legacy_registry_nbt(payload: &[u8]) -> Result<Vec<String>, ProbeError> {
    let mut reader = CountingReader { data: payload, pos: 0 };
    let root = reader.read_u8()?;
    if root != 0x0a {
        return Err(ProbeError::decode(format!(
            "764/765 registry_data root tag expected 0x0a, got {root:#x}"
        )));
    }
    let mut registries = Vec::new();
    loop {
        let tag = reader.read_u8()?;
        if tag == 0x00 {
            break;
        }
        let name = reader.read_nbt_string()?;
        if tag == 0x0a {
            skip_compound_content(&mut reader, true)?;
        } else {
            skip_nbt_value(&mut reader, tag, false)?;
        }
        registries.push(name);
    }
    if reader.pos != payload.len() {
        return Err(ProbeError::decode(format!(
            "trailing {} bytes in 764/765 NBT registry_data",
            payload.len() - reader.pos
        )));
    }
    if registries.is_empty() {
        return Err(ProbeError::decode("empty 764/765 NBT registry compound"));
    }
    Ok(registries)
}

fn skip_nbt_value(reader: &mut CountingReader<'_>, tag: u8, legacy_value_list: bool) -> Result<(), ProbeError> {
    match tag {
        0x01 => reader.advance(1)?,
        0x02 => reader.advance(2)?,
        0x03 | 0x05 => reader.advance(4)?,
        0x04 | 0x06 => reader.advance(8)?,
        0x08 => {
            let _ = reader.read_nbt_string()?;
        }
        0x07 | 0x0b | 0x0c => {
            let len = reader.read_i32()?;
            if len < 0 {
                return Err(ProbeError::decode("negative NBT array length"));
            }
            let stride = match tag {
                0x07 => 1,
                0x0b => 4,
                _ => 8,
            };
            let bytes = (len as i64)
                .checked_mul(stride)
                .ok_or_else(|| ProbeError::decode("NBT array length overflow"))?;
            reader.advance(bytes as usize)?;
        }
        0x09 => {
            let elem = reader.read_u8()?;
            let len = reader.read_i32()?;
            if len < 0 {
                return Err(ProbeError::decode("negative NBT list length"));
            }
            for _ in 0..len {
                // 764/765 快照的顶层 "value" List<Compound> 元素带 `0x0a + u16 空名` 前缀，
                // 而 element 内部嵌套的 NBT 为标准网络格式（无前缀）。
                if legacy_value_list && elem == 0x0a {
                    let marker = reader.read_u8()?;
                    if marker != 0x0a {
                        return Err(ProbeError::decode(format!(
                            "unexpected list compound marker {marker:#x}"
                        )));
                    }
                    if !reader.read_nbt_string()?.is_empty() {
                        return Err(ProbeError::decode("non-empty list compound element name"));
                    }
                    skip_compound_content(reader, false)?;
                } else {
                    skip_nbt_value(reader, elem, false)?;
                }
            }
        }
        0x0a => skip_compound_content(reader, false)?,
        other => return Err(ProbeError::decode(format!("unknown NBT tag id {other:#x}"))),
    }
    Ok(())
}

fn skip_compound_content(reader: &mut CountingReader<'_>, allow_legacy_value_list: bool) -> Result<(), ProbeError> {
    loop {
        let tag = reader.read_u8()?;
        if tag == 0x00 {
            return Ok(());
        }
        let name = reader.read_nbt_string()?;
        let is_legacy_value = allow_legacy_value_list && tag == 0x09 && name == "value";
        skip_nbt_value(reader, tag, is_legacy_value)?;
    }
}

struct CountingReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> CountingReader<'a> {
    fn read_u8(&mut self) -> Result<u8, ProbeError> {
        let byte = *self
            .data
            .get(self.pos)
            .ok_or_else(|| ProbeError::decode("unexpected EOF in NBT"))?;
        self.pos += 1;
        Ok(byte)
    }

    fn read_exact(&mut self, len: usize) -> Result<&'a [u8], ProbeError> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or_else(|| ProbeError::decode("NBT length overflow"))?;
        let slice = self
            .data
            .get(self.pos..end)
            .ok_or_else(|| ProbeError::decode("unexpected EOF in NBT"))?;
        self.pos = end;
        Ok(slice)
    }

    fn advance(&mut self, len: usize) -> Result<(), ProbeError> {
        let _ = self.read_exact(len)?;
        Ok(())
    }

    fn read_i32(&mut self) -> Result<i32, ProbeError> {
        Ok(i32::from_be_bytes(self.read_exact(4)?.try_into().unwrap()))
    }

    fn read_nbt_string(&mut self) -> Result<String, ProbeError> {
        let len = u16::from_be_bytes(self.read_exact(2)?.try_into().unwrap()) as usize;
        let bytes = self.read_exact(len)?;
        String::from_utf8(bytes.to_vec()).map_err(|e| ProbeError::decode(format!("invalid NBT string: {e}")))
    }
}

impl std::io::Read for CountingReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let available = &self.data[self.pos..];
        let n = available.len().min(buf.len());
        buf[..n].copy_from_slice(&available[..n]);
        self.pos += n;
        Ok(n)
    }
}

impl From<PacketError> for ProbeError {
    fn from(err: PacketError) -> Self {
        Self::Decode(err.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varint_and_string_roundtrip() {
        for value in [0, 1, 127, 128, 255, 2097151, -1, i32::MAX, i32::MIN] {
            let mut buf = Vec::new();
            write_varint_into(&mut buf, value);
            let mut cursor = 0;
            assert_eq!(read_varint(&buf, &mut cursor).unwrap(), value);
            assert_eq!(cursor, buf.len());
        }
        let mut buf = Vec::new();
        write_string_into(&mut buf, "minecraft:overworld");
        let mut cursor = 0;
        assert_eq!(read_string(&buf, &mut cursor).unwrap(), "minecraft:overworld");
        assert_eq!(cursor, buf.len());
    }

    #[test]
    fn disconnect_text_supports_json_and_nbt() {
        assert_eq!(
            extract_disconnect_text(br#"{"text":"Unsupported protocol version"}"#),
            "Unsupported protocol version"
        );
        let mut nbt = vec![0x0a, 0x08, 0x00, 0x04, b't', b'e', b'x', b't'];
        nbt.extend_from_slice(&7_u16.to_be_bytes());
        nbt.extend_from_slice(b"kicked!");
        nbt.push(0x00);
        assert_eq!(extract_disconnect_text(&nbt), "kicked!");
    }
}
