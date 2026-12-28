//! qexed 进程插件帧协议 v1 风格的编解码（与 `qexed_plugin::process` 字节级一致）。
//!
//! 帧布局（整数均为 little-endian）：
//! - 帧 = `u32 body_len` + body（`body_len` 不含这 4 字节，上限 [`MAX_FRAME_BYTES`]）
//! - 请求 body = `u8 version` + `u32 seq` + `u8 op` + 请求负载
//! - 响应 body = `u8 version` + `u32 seq` + `u8 status` + 响应负载
//! - 主动推送帧（子进程 → 宿主）：`version` + `seq = 0` + `status = 255` +
//!   `u16 event_len` + UTF-8 事件名 + 负载
//!
//! 本模块只做字节级编解码，不含任何进程/I/O 逻辑；宿主侧客户端见 [`crate::process`]。

use std::io::{self, Read, Write};

/// 进程插件协议版本。
pub const PROTOCOL_VERSION: u8 = 1;
/// 单帧最大字节数。
pub const MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;

/// Ping 操作码（空负载）。
pub const OP_PING: u8 = 1;
/// GenerateChunk 操作码（本桥不支持，返回 status 1）。
pub const OP_GENERATE: u8 = 2;
/// Shutdown 操作码（空负载）。
pub const OP_SHUTDOWN: u8 = 3;
/// 可选扩展：能力/方法列表协商操作码。
pub const OP_DESCRIBE: u8 = 4;
/// 可选扩展：通用方法调用操作码。
pub const OP_CALL: u8 = 5;
/// 可选扩展：宿主 → 插件通知操作码。
pub const OP_NOTIFY: u8 = 6;

/// 成功状态码。
pub const STATUS_OK: u8 = 0;
/// 失败状态码（负载为 UTF-8 错误信息）。
pub const STATUS_ERROR: u8 = 1;
/// 主动推送事件帧的状态码（子进程 → 宿主）。
pub const STATUS_PUSH: u8 = 255;

/// 协议响应。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessResponse {
    /// 对应的请求序号。
    pub seq: u32,
    /// 状态码（[`STATUS_OK`] 或 [`STATUS_ERROR`]）。
    pub status: u8,
    /// 响应负载。
    pub body: Vec<u8>,
}

impl ProcessResponse {
    /// 是否成功。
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

fn push_named_bytes(out: &mut Vec<u8>, name: &str, payload: &[u8]) {
    let bytes = name.as_bytes();
    let len = u16::try_from(bytes.len()).unwrap_or(u16::MAX);
    push_u16(out, len);
    out.extend_from_slice(&bytes[..usize::from(len)]);
    out.extend_from_slice(payload);
}

/// 编码 Call 请求 body（不含帧长度前缀）：`method` 为 UTF-8 方法名 + 原始负载。
#[must_use]
pub fn encode_call_request(seq: u32, method: &str, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 + 2 + method.len() + payload.len());
    out.push(PROTOCOL_VERSION);
    push_u32(&mut out, seq);
    out.push(OP_CALL);
    push_named_bytes(&mut out, method, payload);
    out
}

/// 编码 Notify 请求 body（不含帧长度前缀）：`event` 为 UTF-8 通知名 + 原始负载。
#[must_use]
pub fn encode_notify_request(seq: u32, event: &str, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 + 2 + event.len() + payload.len());
    out.push(PROTOCOL_VERSION);
    push_u32(&mut out, seq);
    out.push(OP_NOTIFY);
    push_named_bytes(&mut out, event, payload);
    out
}

/// 编码响应 body（不含帧长度前缀），供子进程/测试使用。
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

/// 解码响应 body（不含帧长度前缀）。
pub fn decode_process_response(payload: &[u8]) -> Result<ProcessResponse, String> {
    if payload.len() < 6 {
        return Err(format!("response frame too short: {} bytes", payload.len()));
    }
    let version = payload[0];
    if version != PROTOCOL_VERSION {
        return Err(format!(
            "unsupported protocol version {version} (expected {PROTOCOL_VERSION})"
        ));
    }
    let seq = u32::from_le_bytes([payload[1], payload[2], payload[3], payload[4]]);
    let status = payload[5];
    Ok(ProcessResponse {
        seq,
        status,
        body: payload[6..].to_vec(),
    })
}

/// 解码推送事件帧为 `(event, payload)`；校验版本与 `STATUS_PUSH` 状态码。
pub fn decode_push_event(frame: &[u8]) -> Result<(String, Vec<u8>), String> {
    if frame.len() < 8 {
        return Err(format!("push frame too short: {} bytes", frame.len()));
    }
    if frame[0] != PROTOCOL_VERSION {
        return Err(format!(
            "unsupported protocol version {} (expected {PROTOCOL_VERSION})",
            frame[0]
        ));
    }
    if frame[5] != STATUS_PUSH {
        return Err(format!("push frame status {} is not {STATUS_PUSH}", frame[5]));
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
    fn requests_match_documented_layout() {
        assert_eq!(encode_ping_request(7), vec![1, 7, 0, 0, 0, 1]);
        assert_eq!(encode_shutdown_request(8), vec![1, 8, 0, 0, 0, 3]);
        assert_eq!(encode_describe_request(9), vec![1, 9, 0, 0, 0, 4]);
    }

    #[test]
    fn call_and_notify_encode_named_payload() {
        let call = encode_call_request(1, "dispatch", b"{}");
        assert_eq!(call[0], PROTOCOL_VERSION);
        assert_eq!(call[5], OP_CALL);
        let len = usize::from(u16::from_le_bytes([call[6], call[7]]));
        assert_eq!(&call[8..8 + len], b"dispatch");
        assert_eq!(&call[8 + len..], b"{}");

        let notify = encode_notify_request(2, "hello", b"x");
        assert_eq!(notify[5], OP_NOTIFY);
    }

    #[test]
    fn response_decode_and_reject() {
        let response = [1u8, 9, 0, 0, 0, 0, b'o', b'k'];
        let decoded = decode_process_response(&response).expect("decode");
        assert_eq!(decoded.seq, 9);
        assert!(decoded.is_ok());
        assert_eq!(decoded.body, b"ok");

        let error = [1u8, 1, 0, 0, 0, 1, b'b', b'a', b'd'];
        let decoded = decode_process_response(&error).expect("decode error");
        assert!(!decoded.is_ok());

        let mut bad_version = response;
        bad_version[0] = 99;
        assert!(decode_process_response(&bad_version).is_err());
        assert!(decode_process_response(&[1, 2, 3]).is_err());
    }

    #[test]
    fn method_list_round_trips() {
        let mut payload = Vec::new();
        payload.extend_from_slice(&2u16.to_le_bytes());
        for name in ["dispatch", "plugins"] {
            payload.extend_from_slice(&(name.len() as u16).to_le_bytes());
            payload.extend_from_slice(name.as_bytes());
        }
        assert_eq!(decode_method_list(&payload).unwrap(), ["dispatch", "plugins"]);
        assert!(decode_method_list(&payload[..3]).is_err());
    }

    #[test]
    fn frames_round_trip_and_reject_oversized() {
        let mut buffer = Vec::new();
        write_process_frame(&mut buffer, b"hello").expect("write");
        write_process_frame(&mut buffer, b"world").expect("write");
        let mut cursor = Cursor::new(buffer);
        assert_eq!(read_process_frame(&mut cursor).unwrap().unwrap(), b"hello");
        assert_eq!(read_process_frame(&mut cursor).unwrap().unwrap(), b"world");
        assert!(read_process_frame(&mut cursor).unwrap().is_none());

        let oversized = ((MAX_FRAME_BYTES as u32) + 1).to_le_bytes();
        let mut cursor = Cursor::new(oversized.to_vec());
        assert!(read_process_frame(&mut cursor).is_err());
    }

    #[test]
    fn push_event_decode() {
        let mut frame = vec![PROTOCOL_VERSION];
        frame.extend_from_slice(&0u32.to_le_bytes());
        frame.push(STATUS_PUSH);
        let event = "on.tick";
        frame.extend_from_slice(&(event.len() as u16).to_le_bytes());
        frame.extend_from_slice(event.as_bytes());
        frame.extend_from_slice(b"payload");
        let (name, payload) = decode_push_event(&frame).unwrap();
        assert_eq!(name, "on.tick");
        assert_eq!(payload, b"payload");
        assert!(decode_push_event(&frame[..4]).is_err());
    }
}
