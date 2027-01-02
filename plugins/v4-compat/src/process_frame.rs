//! 进程插件 v1 帧协议（自包含子集，供 `qexed_v4_compat` 独立进程入口使用）。
//!
//! 协议与历史 `qexed_plugin::process` v1 完全一致（整数均为 little-endian）：
//! - 帧 = `u32 body_len` + body（`body_len` 不含这 4 字节，上限 [`MAX_FRAME_BYTES`]）
//! - 请求 body = `u8 version` + `u32 seq` + `u8 op` + 请求负载
//! - 响应 body = `u8 version` + `u32 seq` + `u8 status` + 响应负载
//!
//! 主仓已移除宿主侧 IPC 桥，本模块仅保留外部进程自身所需的帧编解码，
//! 不依赖 `qexed_plugin`、不引入任何第三方依赖。

use std::io::{self, Read, Write};

/// 进程插件协议版本。
pub const PROTOCOL_VERSION: u8 = 1;
/// 单帧最大字节数。
pub const MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;

/// Ping 操作码。
pub const OP_PING: u8 = 1;
/// GenerateChunk 操作码。
pub const OP_GENERATE: u8 = 2;
/// Shutdown 操作码。
pub const OP_SHUTDOWN: u8 = 3;
/// 可选扩展：能力/方法列表协商操作码。
pub const OP_DESCRIBE: u8 = 4;
/// 可选扩展：通用方法调用操作码。
pub const OP_CALL: u8 = 5;
/// 可选扩展：宿主 → 插件通知操作码。
pub const OP_NOTIFY: u8 = 6;

/// 成功状态码。
pub const STATUS_OK: u8 = 0;
/// 失败状态码。
pub const STATUS_ERROR: u8 = 1;
/// 主动推送事件帧的状态码。
pub const STATUS_PUSH: u8 = 255;

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_named_bytes(out: &mut Vec<u8>, name: &str, payload: &[u8]) {
    let bytes = name.as_bytes();
    let len = u16::try_from(bytes.len()).unwrap_or(u16::MAX);
    push_u16(out, len);
    out.extend_from_slice(&bytes[..usize::from(len)]);
    out.extend_from_slice(payload);
}

/// 编码 Describe 请求 body（不含帧长度前缀）。
#[must_use]
pub fn encode_describe_request(seq: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(6);
    out.push(PROTOCOL_VERSION);
    push_u32(&mut out, seq);
    out.push(OP_DESCRIBE);
    out
}

/// 编码 Notify 请求 body（不含帧长度前缀）。
#[must_use]
pub fn encode_notify_request(seq: u32, event: &str, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 + 2 + event.len() + payload.len());
    out.push(PROTOCOL_VERSION);
    push_u32(&mut out, seq);
    out.push(OP_NOTIFY);
    push_named_bytes(&mut out, event, payload);
    out
}

/// 编码响应 body（不含帧长度前缀），供独立进程插件使用。
#[must_use]
pub fn encode_process_response(seq: u32, status: u8, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 + body.len());
    out.push(PROTOCOL_VERSION);
    push_u32(&mut out, seq);
    out.push(status);
    out.extend_from_slice(body);
    out
}

/// 解码 Describe 响应负载为方法名列表。
pub fn decode_method_list(payload: &[u8]) -> Result<Vec<String>, String> {
    if payload.len() < 2 {
        return Err("describe payload too short".to_string());
    }
    let count = usize::from(u16::from_le_bytes([payload[0], payload[1]]));
    let mut cursor = 2;
    let mut methods = Vec::with_capacity(count);
    for _ in 0..count {
        if payload.len() < cursor + 2 {
            return Err("describe method length truncated".to_string());
        }
        let len = usize::from(u16::from_le_bytes([payload[cursor], payload[cursor + 1]]));
        cursor += 2;
        if payload.len() < cursor + len {
            return Err("describe method name truncated".to_string());
        }
        let name = std::str::from_utf8(&payload[cursor..cursor + len])
            .map_err(|err| format!("describe method is not utf-8: {err}"))?;
        methods.push(name.to_string());
        cursor += len;
    }
    if cursor != payload.len() {
        return Err("describe payload has trailing bytes".to_string());
    }
    Ok(methods)
}

/// 写入一个长度前缀帧并刷新。
pub fn write_process_frame<W: Write>(writer: &mut W, payload: &[u8]) -> io::Result<()> {
    let len = u32::try_from(payload.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "frame too large"))?;
    writer.write_all(&len.to_le_bytes())?;
    writer.write_all(payload)?;
    writer.flush()
}

/// 读取一个长度前缀帧；流在帧边界正常结束时返回 `None`。
pub fn read_process_frame<R: Read>(reader: &mut R) -> io::Result<Option<Vec<u8>>> {
    let mut len_bytes = [0u8; 4];
    match reader.read_exact(&mut len_bytes) {
        Ok(()) => {}
        Err(err) if err.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(err) => return Err(err),
    }
    let len = u32::from_le_bytes(len_bytes) as usize;
    if len > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("frame length {len} exceeds limit {MAX_FRAME_BYTES}"),
        ));
    }
    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload)?;
    Ok(Some(payload))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_roundtrip_and_method_list() {
        let mut buf = Vec::new();
        let body = encode_notify_request(7, "reload", b"ok");
        write_process_frame(&mut buf, &body).expect("write frame");
        assert_eq!(read_process_frame(&mut buf.as_slice()).expect("read"), Some(body));
        assert_eq!(
            read_process_frame(&mut buf.as_slice()).expect("read eof"),
            None
        );

        let mut describe = vec![2, 0];
        for name in ["dispatch", "ping"] {
            push_u16(&mut describe, u16::try_from(name.len()).expect("len"));
            describe.extend_from_slice(name.as_bytes());
        }
        assert_eq!(
            decode_method_list(&describe).expect("decode"),
            vec!["dispatch".to_string(), "ping".to_string()]
        );
        assert!(decode_method_list(&[0, 0, 1]).is_err());
    }
}
