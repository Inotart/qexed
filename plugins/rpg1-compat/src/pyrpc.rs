//! pyrpc 客户端通道的最小 MessagePack + zlib/gzip 等价实现（零新增依赖）。
//!
//! 线格式（`floodgate:netease`）：
//! `["ModEventS2C", [mod, system, event, payload], nil]` 经 MessagePack 编码后压缩。
//! Java `pyrpc` 实际出站恒用 **gzip**（magic `1f 8b`），入站仅识别 zlib/raw；
//! 本实现默认使用 **zlib**（与任务要求的最小等价负载一致），可通过
//! `compat.yml` 的 `pyrpc.compression = gzip|zlib|none` 切换为 gzip 以对齐原版。
//! 由于不依赖 NetEase ModSDK，`payload` 采用与 Java Map 字段同名的 JSON 等价对象，
//! 且可额外下发纯 JSON 通道（`qexed_hudinfo` / `qexed_nameplate`）供原生客户端消费。

use std::collections::BTreeMap;
use std::io::{Read, Write};

use flate2::Compression as FlateCompression;
use flate2::read::{GzDecoder, ZlibDecoder};
use flate2::write::{GzEncoder, ZlibEncoder};
use serde_json::{Map, Value};

use qexed_plugin_api::ExternalAction;

use crate::config::{Compression, Config};

pub const PYRPC_CHANNEL: &str = "floodgate:netease";
pub const MOD_QEXED: &str = "qexed";
pub const SYSTEM_UI_CLIENT: &str = "uiClient";

/// 把 `["ModEventS2C", [mod, system, event, payload], nil]` 编码为 pyrpc 出站字节。
pub fn encode_mod_event_s2c(
    module: &str,
    system: &str,
    event: &str,
    payload: &Value,
    compression: Compression,
) -> Result<Vec<u8>, String> {
    let mut unpacked = Vec::new();
    pack_array_header(&mut unpacked, 3);
    pack_str(&mut unpacked, "ModEventS2C");
    pack_array_header(&mut unpacked, 4);
    pack_str(&mut unpacked, module);
    pack_str(&mut unpacked, system);
    pack_str(&mut unpacked, event);
    pack_value(&mut unpacked, payload);
    unpacked.push(0xc0); // nil
    compress(&unpacked, compression)
}

/// 解码入站 pyrpc 帧，兼容 gzip / zlib / raw；返回 `(event, payload)`。
/// 仅解析 `ModEventC2S`/`ModEventS2C` 的顶层 3 元数组。
pub fn decode_mod_event(data: &[u8]) -> Result<(String, Value), String> {
    let raw = decompress(data)?;
    let mut cur = Cursor { bytes: &raw, pos: 0 };
    let len = unpack_array_header(&mut cur)?;
    if len != 3 {
        return Err(format!("expected 3-element pyrpc frame, got {len}"));
    }
    let kind = unpack_str(&mut cur)?;
    if kind != "ModEventC2S" && kind != "ModEventS2C" {
        return Err(format!("unexpected pyrpc frame kind `{kind}`"));
    }
    let inner_len = unpack_array_header(&mut cur)?;
    if inner_len < 4 {
        return Err(format!("expected 4-element event array, got {inner_len}"));
    }
    let _module = unpack_str(&mut cur)?;
    let _system = unpack_str(&mut cur)?;
    let event = unpack_str(&mut cur)?;
    let payload = unpack_value(&mut cur)?;
    Ok((event, payload))
}

/// 将 pyrpc 事件打包为 `SendPluginMessage`，并按需附带纯 JSON 等价通道。
pub fn send_event(
    config: &Config,
    event: &str,
    data: &Value,
    viewer: Option<&str>,
    plain_channel: &str,
    actions: &mut Vec<ExternalAction>,
) {
    if let Ok(bytes) = encode_mod_event_s2c(MOD_QEXED, SYSTEM_UI_CLIENT, event, data, config.pyrpc.compression) {
        actions.push(ExternalAction::SendPluginMessage {
            channel: PYRPC_CHANNEL.into(),
            data: bytes,
            viewer: viewer.map(str::to_string),
        });
    }
    if config.pyrpc.also_plain_channel {
        actions.push(ExternalAction::SendPluginMessage {
            channel: plain_channel.to_string(),
            data: serde_json::to_vec(data).unwrap_or_default(),
            viewer: viewer.map(str::to_string),
        });
    }
}

pub fn compress(raw: &[u8], compression: Compression) -> Result<Vec<u8>, String> {
    match compression {
        Compression::None => Ok(raw.to_vec()),
        Compression::Zlib => {
            let mut encoder = ZlibEncoder::new(Vec::new(), FlateCompression::default());
            encoder.write_all(raw).map_err(|err| err.to_string())?;
            encoder.finish().map_err(|err| err.to_string())
        }
        Compression::Gzip => {
            let mut encoder = GzEncoder::new(Vec::new(), FlateCompression::default());
            encoder.write_all(raw).map_err(|err| err.to_string())?;
            encoder.finish().map_err(|err| err.to_string())
        }
    }
}

fn decompress(data: &[u8]) -> Result<Vec<u8>, String> {
    if data.len() >= 2 && data[0] == 0x1f && data[1] == 0x8b {
        let mut decoder = GzDecoder::new(data);
        let mut out = Vec::new();
        decoder.read_to_end(&mut out).map_err(|err| err.to_string())?;
        return Ok(out);
    }
    if data.len() >= 2
        && u16::from_be_bytes([data[0], data[1]]).is_multiple_of(31)
        && (data[0] & 0x0f == 8)
    {
        let mut decoder = ZlibDecoder::new(data);
        let mut out = Vec::new();
        decoder.read_to_end(&mut out).map_err(|err| err.to_string())?;
        return Ok(out);
    }
    Ok(data.to_vec())
}

fn pack_array_header(out: &mut Vec<u8>, len: usize) {
    if len < 16 {
        out.push(0x90 | len as u8);
    } else if len <= u16::MAX as usize {
        out.push(0xdc);
        out.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        out.push(0xdd);
        out.extend_from_slice(&(len as u32).to_be_bytes());
    }
}

fn pack_map_header(out: &mut Vec<u8>, len: usize) {
    if len < 16 {
        out.push(0x80 | len as u8);
    } else if len <= u16::MAX as usize {
        out.push(0xde);
        out.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        out.push(0xdf);
        out.extend_from_slice(&(len as u32).to_be_bytes());
    }
}

fn pack_str(out: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    let len = bytes.len();
    if len < 32 {
        out.push(0xa0 | len as u8);
    } else if len <= u8::MAX as usize {
        out.push(0xd9);
        out.push(len as u8);
    } else if len <= u16::MAX as usize {
        out.push(0xda);
        out.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        out.push(0xdb);
        out.extend_from_slice(&(len as u32).to_be_bytes());
    }
    out.extend_from_slice(bytes);
}

fn pack_value(out: &mut Vec<u8>, value: &Value) {
    match value {
        Value::Null => out.push(0xc0),
        Value::Bool(true) => out.push(0xc3),
        Value::Bool(false) => out.push(0xc2),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                if (0..=0x7f).contains(&i) {
                    out.push(i as u8);
                } else if (-32..0).contains(&i) {
                    out.push((i as i8) as u8);
                } else if i >= 0 && i <= u32::MAX as i64 {
                    out.push(0xce);
                    out.extend_from_slice(&(i as u32).to_be_bytes());
                } else {
                    out.push(0xd3);
                    out.extend_from_slice(&i.to_be_bytes());
                }
            } else if let Some(u) = n.as_u64() {
                out.push(0xcf);
                out.extend_from_slice(&u.to_be_bytes());
            } else if let Some(f) = n.as_f64() {
                out.push(0xcb);
                out.extend_from_slice(&f.to_be_bytes());
            } else {
                out.push(0xc0);
            }
        }
        Value::String(s) => pack_str(out, s),
        Value::Array(items) => {
            pack_array_header(out, items.len());
            for item in items {
                pack_value(out, item);
            }
        }
        Value::Object(map) => {
            pack_map_header(out, map.len());
            let ordered: BTreeMap<&String, &Value> = map.iter().collect();
            for (k, v) in ordered {
                pack_str(out, k);
                pack_value(out, v);
            }
        }
    }
}

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if self.bytes.len() < self.pos + n {
            return Err("messagepack truncated".into());
        }
        let slice = &self.bytes[self.pos..self.pos + n];
        self.pos += n;
        Ok(slice)
    }

    fn byte(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
}

fn unpack_array_header(cur: &mut Cursor<'_>) -> Result<usize, String> {
    let tag = cur.byte()?;
    if (0x90..=0x9f).contains(&tag) {
        Ok((tag & 0x0f) as usize)
    } else if tag == 0xdc {
        Ok(u16::from_be_bytes(cur.take(2)?.try_into().unwrap()) as usize)
    } else if tag == 0xdd {
        Ok(u32::from_be_bytes(cur.take(4)?.try_into().unwrap()) as usize)
    } else {
        Err(format!("expected array header, got 0x{tag:02x}"))
    }
}

fn unpack_map_header(cur: &mut Cursor<'_>) -> Result<usize, String> {
    let tag = cur.byte()?;
    if (0x80..=0x8f).contains(&tag) {
        Ok((tag & 0x0f) as usize)
    } else if tag == 0xde {
        Ok(u16::from_be_bytes(cur.take(2)?.try_into().unwrap()) as usize)
    } else if tag == 0xdf {
        Ok(u32::from_be_bytes(cur.take(4)?.try_into().unwrap()) as usize)
    } else {
        Err(format!("expected map header, got 0x{tag:02x}"))
    }
}

fn unpack_str(cur: &mut Cursor<'_>) -> Result<String, String> {
    let tag = cur.byte()?;
    let len = if (0xa0..=0xbf).contains(&tag) {
        (tag & 0x1f) as usize
    } else if tag == 0xd9 {
        cur.byte()? as usize
    } else if tag == 0xda {
        u16::from_be_bytes(cur.take(2)?.try_into().unwrap()) as usize
    } else if tag == 0xdb {
        u32::from_be_bytes(cur.take(4)?.try_into().unwrap()) as usize
    } else {
        return Err(format!("expected string header, got 0x{tag:02x}"));
    };
    String::from_utf8(cur.take(len)?.to_vec()).map_err(|err| err.to_string())
}

fn unpack_value(cur: &mut Cursor<'_>) -> Result<Value, String> {
    let tag = cur.byte()?;
    if tag <= 0x7f {
        return Ok(Value::from(tag as i64));
    }
    if tag >= 0xe0 {
        return Ok(Value::from((tag as i8) as i64));
    }
    if (0xa0..=0xbf).contains(&tag) || (0xd9..=0xdb).contains(&tag) {
        cur.pos -= 1;
        return Ok(Value::String(unpack_str(cur)?));
    }
    match tag {
        0xc0 => Ok(Value::Null),
        0xc2 => Ok(Value::Bool(false)),
        0xc3 => Ok(Value::Bool(true)),
        0xca => Ok(Value::from(f32::from_be_bytes(cur.take(4)?.try_into().unwrap()))),
        0xcb => Ok(Value::from(f64::from_be_bytes(cur.take(8)?.try_into().unwrap()))),
        0xcc => Ok(Value::from(cur.byte()? as u64)),
        0xcd => Ok(Value::from(u16::from_be_bytes(cur.take(2)?.try_into().unwrap()) as u64)),
        0xce => Ok(Value::from(u32::from_be_bytes(cur.take(4)?.try_into().unwrap()) as u64)),
        0xcf => Ok(Value::from(u64::from_be_bytes(cur.take(8)?.try_into().unwrap()))),
        0xd0 => Ok(Value::from(i8::from_be_bytes(cur.take(1)?.try_into().unwrap()) as i64)),
        0xd1 => Ok(Value::from(i16::from_be_bytes(cur.take(2)?.try_into().unwrap()) as i64)),
        0xd2 => Ok(Value::from(i32::from_be_bytes(cur.take(4)?.try_into().unwrap()) as i64)),
        0xd3 => Ok(Value::from(i64::from_be_bytes(cur.take(8)?.try_into().unwrap()))),
        0x90..=0x9f | 0xdc | 0xdd => {
            cur.pos -= 1;
            let len = unpack_array_header(cur)?;
            let mut items = Vec::with_capacity(len.min(1024));
            for _ in 0..len {
                items.push(unpack_value(cur)?);
            }
            Ok(Value::Array(items))
        }
        0x80..=0x8f | 0xde | 0xdf => {
            cur.pos -= 1;
            let len = unpack_map_header(cur)?;
            let mut map = Map::new();
            for _ in 0..len {
                let key = unpack_str(cur)?;
                let val = unpack_value(cur)?;
                map.insert(key, val);
            }
            Ok(Value::Object(map))
        }
        _ => Err(format!("unsupported messagepack tag 0x{tag:02x}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn s2c_frame_roundtrips_through_zlib_gzip_and_raw() {
        let payload = json!({"event": "qexed_hudinfo", "pos_visible": true, "gameplay_visible": true, "gameplay": "测试"});
        for compression in [Compression::Zlib, Compression::Gzip, Compression::None] {
            let bytes = encode_mod_event_s2c(MOD_QEXED, SYSTEM_UI_CLIENT, "qexed_hudinfo", &payload, compression).unwrap();
            let (event, decoded) = decode_mod_event(&bytes).unwrap();
            assert_eq!(event, "qexed_hudinfo");
            assert_eq!(decoded, payload);
        }
    }

    #[test]
    fn s2c_unpacked_layout_matches_pyrpc_spec() {
        let payload = json!({"event": "qexed_hudinfo"});
        let bytes = encode_mod_event_s2c(MOD_QEXED, SYSTEM_UI_CLIENT, "qexed_hudinfo", &payload, Compression::None).unwrap();
        assert_eq!(bytes[0], 0x93);
        assert_eq!(decode_mod_event(&bytes).unwrap().0, "qexed_hudinfo");
        assert_eq!(bytes[bytes.len() - 1], 0xc0);
        let gzipped = encode_mod_event_s2c(MOD_QEXED, SYSTEM_UI_CLIENT, "qexed_hudinfo", &payload, Compression::Gzip).unwrap();
        assert_eq!(&gzipped[..2], &[0x1f, 0x8b]);
    }
}
