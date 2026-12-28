//! 帧协议 v1（与 `qexed_plugin::process` / `plugins/bukkit-bridge/src/protocol.rs` 字节级一致）。
//!
//! 帧 = `u32 body_len LE` + body（不含长度前缀，上限 [`MAX_FRAME_BYTES`]）；
//! 请求 body = `u8 version` + `u32 seq` + `u8 op` + 负载；
//! 响应 body = `u8 version` + `u32 seq` + `u8 status` + 负载；
//! 主动推送帧：`version` + `seq = 0` + `status = 255` + `u16 event_len` + UTF-8 事件名 + 负载。

use std::io::{self, Read, Write};

/// 协议版本。
pub const PROTOCOL_VERSION: u8 = 1;
/// 单帧字节上限（64 MiB）。
pub const MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;

/// Ping 操作码。
pub const OP_PING: u8 = 1;
/// GenerateChunk 操作码（本桥不支持，返回 status 1）。
pub const OP_GENERATE: u8 = 2;
/// Shutdown 操作码。
pub const OP_SHUTDOWN: u8 = 3;
/// Describe 操作码。
pub const OP_DESCRIBE: u8 = 4;
/// Call 操作码。
pub const OP_CALL: u8 = 5;
/// Notify 操作码。
pub const OP_NOTIFY: u8 = 6;

/// 成功状态码。
pub const STATUS_OK: u8 = 0;
/// 失败状态码（负载为 UTF-8 错误信息）。
pub const STATUS_ERROR: u8 = 1;
/// 子进程主动推送帧状态码。
pub const STATUS_PUSH: u8 = 255;

/// 解码后的响应帧。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessResponse {
    /// 请求序号。
    pub seq: u32,
    /// 状态码。
    pub status: u8,
    /// 响应负载。
    pub body: Vec<u8>,
}

impl ProcessResponse {
    /// 状态码是否为成功。
    #[must_use]
    pub const fn is_ok(&self) -> bool {
        self.status == STATUS_OK
    }
}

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

/// 编码 Ping 请求 body（不含帧长度前缀）。
#[must_use]
pub fn encode_ping_request(seq: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(6);
    out.push(PROTOCOL_VERSION);
    push_u32(&mut out, seq);
    out.push(OP_PING);
    out
}

/// 编码 Shutdown 请求 body（不含帧长度前缀）。
#[must_use]
pub fn encode_shutdown_request(seq: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(6);
    out.push(PROTOCOL_VERSION);
    push_u32(&mut out, seq);
    out.push(OP_SHUTDOWN);
    out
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

/// 编码 Call 请求 body（`u16 method_len + UTF-8 method + raw payload`）。
#[must_use]
pub fn encode_call_request(seq: u32, method: &str, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + method.len() + payload.len());
    out.push(PROTOCOL_VERSION);
    push_u32(&mut out, seq);
    out.push(OP_CALL);
    push_named_bytes(&mut out, method, payload);
    out
}

/// 编码 Notify 请求 body（`u16 event_len + UTF-8 event + raw payload`）。
#[must_use]
pub fn encode_notify_request(seq: u32, event: &str, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + event.len() + payload.len());
    out.push(PROTOCOL_VERSION);
    push_u32(&mut out, seq);
    out.push(OP_NOTIFY);
    push_named_bytes(&mut out, event, payload);
    out
}

/// 解码响应 body（不含帧长度前缀）。
pub fn decode_process_response(payload: &[u8]) -> Result<ProcessResponse, String> {
    if payload.len() < 6 {
        return Err(format!("response frame too short: {} bytes", payload.len()));
    }
    if payload[0] != PROTOCOL_VERSION {
        return Err(format!(
            "unsupported protocol version {} (expected {PROTOCOL_VERSION})",
            payload[0]
        ));
    }
    let seq = u32::from_le_bytes([payload[1], payload[2], payload[3], payload[4]]);
    Ok(ProcessResponse {
        seq,
        status: payload[5],
        body: payload[6..].to_vec(),
    })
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

/// 解码主动推送帧为 `(event, payload)`。
pub fn decode_push_event(frame: &[u8]) -> Result<(String, Vec<u8>), String> {
    if frame.len() < 8 || frame[5] != STATUS_PUSH {
        return Err("not a push frame".to_string());
    }
    if frame[0] != PROTOCOL_VERSION {
        return Err(format!(
            "unsupported protocol version {} (expected {PROTOCOL_VERSION})",
            frame[0]
        ));
    }
    let body = &frame[6..];
    let len = usize::from(u16::from_le_bytes([body[0], body[1]]));
    if body.len() < 2 + len {
        return Err("push frame event name truncated".to_string());
    }
    let event = std::str::from_utf8(&body[2..2 + len])
        .map_err(|err| format!("push event is not utf-8: {err}"))?
        .to_string();
    Ok((event, body[2 + len..].to_vec()))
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
    use std::io::Cursor;

    #[test]
    fn requests_match_v1_layout() {
        assert_eq!(encode_ping_request(7), vec![1, 7, 0, 0, 0, 1]);
        assert_eq!(encode_shutdown_request(8), vec![1, 8, 0, 0, 0, 3]);
        assert_eq!(encode_describe_request(9), vec![1, 9, 0, 0, 0, 4]);
        let call = encode_call_request(10, "dispatch", b"{}");
        assert_eq!(call[5], OP_CALL);
        assert_eq!(&call[6..8], &8u16.to_le_bytes());
        assert_eq!(&call[8..16], b"dispatch");
        assert_eq!(&call[16..], b"{}");
    }

    #[test]
    fn response_and_method_list_round_trip() {
        let decoded = decode_process_response(&[1, 9, 0, 0, 0, 0, b'o', b'k']).unwrap();
        assert_eq!(decoded.seq, 9);
        assert!(decoded.is_ok());
        assert_eq!(decoded.body, b"ok");
        assert!(!decode_process_response(&[1, 9, 0, 0, 0, 1, b'b', b'a', b'd'])
            .unwrap()
            .is_ok());
        assert!(decode_process_response(&[9, 9, 0, 0, 0, 0]).is_err());
        assert!(decode_process_response(&[1, 2]).is_err());

        let mut payload = 2u16.to_le_bytes().to_vec();
        for name in ["dispatch", "plugins"] {
            payload.extend_from_slice(&u16::try_from(name.len()).unwrap().to_le_bytes());
            payload.extend_from_slice(name.as_bytes());
        }
        assert_eq!(decode_method_list(&payload).unwrap(), ["dispatch", "plugins"]);
        assert!(decode_method_list(&payload[..3]).is_err());
    }

    #[test]
    fn frames_and_push_round_trip() {
        let mut buffer = Vec::new();
        write_process_frame(&mut buffer, b"hello").unwrap();
        write_process_frame(&mut buffer, b"world").unwrap();
        let mut cursor = Cursor::new(buffer);
        assert_eq!(read_process_frame(&mut cursor).unwrap().unwrap(), b"hello");
        assert_eq!(read_process_frame(&mut cursor).unwrap().unwrap(), b"world");
        assert!(read_process_frame(&mut cursor).unwrap().is_none());
        let mut cursor = Cursor::new(((MAX_FRAME_BYTES as u32) + 1).to_le_bytes().to_vec());
        assert!(read_process_frame(&mut cursor).is_err());

        let mut push = vec![PROTOCOL_VERSION];
        push.extend_from_slice(&0u32.to_le_bytes());
        push.push(STATUS_PUSH);
        push.extend_from_slice(&7u16.to_le_bytes());
        push.extend_from_slice(b"on.tick");
        push.extend_from_slice(b"payload");
        let (event, payload) = decode_push_event(&push).unwrap();
        assert_eq!(event, "on.tick");
        assert_eq!(payload, b"payload");
        assert!(decode_push_event(&push[..4]).is_err());
    }
}
