//! 测试夹具：最小外部进程插件，实现进程协议 v1 基础 op 与可选扩展 op
//! （Describe / Call / Notify），供 `tests/process_call.rs` 通过真实子进程验证。

use std::io::{self, BufReader, BufWriter};

use qexed_plugin::process::{
    OP_CALL, OP_DESCRIBE, OP_GENERATE, OP_NOTIFY, OP_PING, OP_SHUTDOWN, PROTOCOL_VERSION,
    STATUS_ERROR, STATUS_OK, encode_process_response, encode_push_event, read_process_frame,
    write_process_frame,
};

struct Request<'a> {
    seq: u32,
    op: u8,
    payload: &'a [u8],
}

fn parse_request(frame: &[u8]) -> Result<Request<'_>, String> {
    if frame.len() < 6 {
        return Err("request frame too short".to_string());
    }
    if frame[0] != PROTOCOL_VERSION {
        return Err(format!("unsupported protocol version {}", frame[0]));
    }
    let seq = u32::from_le_bytes([frame[1], frame[2], frame[3], frame[4]]);
    Ok(Request {
        seq,
        op: frame[5],
        payload: &frame[6..],
    })
}

fn parse_named(payload: &[u8]) -> Result<(&str, &[u8]), String> {
    if payload.len() < 2 {
        return Err("named payload too short".to_string());
    }
    let len = usize::from(u16::from_le_bytes([payload[0], payload[1]]));
    if payload.len() < 2 + len {
        return Err("named payload truncated".to_string());
    }
    let name = std::str::from_utf8(&payload[2..2 + len]).map_err(|err| err.to_string())?;
    Ok((name, &payload[2 + len..]))
}

fn encode_methods(methods: &[&str]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(methods.len() as u16).to_le_bytes());
    for method in methods {
        let bytes = method.as_bytes();
        out.extend_from_slice(&(bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(bytes);
    }
    out
}

fn main() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = BufWriter::new(stdout.lock());
    let mut notifications = 0usize;

    loop {
        let frame = match read_process_frame(&mut reader) {
            Ok(Some(frame)) => frame,
            Ok(None) => break,
            Err(_) => break,
        };
        let request = match parse_request(&frame) {
            Ok(request) => request,
            Err(err) => {
                let response = encode_process_response(0, STATUS_ERROR, err.as_bytes());
                let _ = write_process_frame(&mut writer, &response);
                continue;
            }
        };
        let (status, body) = match request.op {
            OP_PING => (STATUS_OK, Vec::new()),
            OP_GENERATE => {
                let parsed = parse_generate(request.payload);
                match parsed {
                    Ok((dim, x, z)) => (STATUS_OK, format!("{dim}:{x},{z}").into_bytes()),
                    Err(err) => (STATUS_ERROR, err.into_bytes()),
                }
            }
            OP_SHUTDOWN => {
                let response = encode_process_response(request.seq, STATUS_OK, &[]);
                let _ = write_process_frame(&mut writer, &response);
                break;
            }
            OP_DESCRIBE => (
                STATUS_OK,
                encode_methods(&["echo", "upper", "fail", "notify_count", "pid", "hang"]),
            ),
            OP_CALL => match parse_named(request.payload) {
                Ok(("echo", payload)) => (STATUS_OK, payload.to_vec()),
                Ok(("upper", payload)) => (
                    STATUS_OK,
                    String::from_utf8_lossy(payload).to_uppercase().into_bytes(),
                ),
                Ok(("fail", _)) => (STATUS_ERROR, b"fixture failure".to_vec()),
                Ok(("notify_count", _)) => (STATUS_OK, notifications.to_string().into_bytes()),
                Ok(("pid", _)) => (STATUS_OK, std::process::id().to_string().into_bytes()),
                // 测试超时：休眠超过宿主请求超时，用于验证超时杀进程与自动重启。
                Ok(("hang", _)) => {
                    std::thread::sleep(std::time::Duration::from_secs(5));
                    (STATUS_OK, b"done".to_vec())
                }
                Ok((method, _)) => (
                    STATUS_ERROR,
                    format!("unknown method `{method}`").into_bytes(),
                ),
                Err(err) => (STATUS_ERROR, err.into_bytes()),
            },
            OP_NOTIFY => match parse_named(request.payload) {
                Ok((event, payload)) => {
                    // 测试主动推送：先发一帧 plugin → host 推送，再回响应帧。
                    if event == "emit_push" {
                        let push = encode_push_event("fixture.pushed", payload);
                        if write_process_frame(&mut writer, &push).is_err() {
                            break;
                        }
                    }
                    notifications += 1;
                    (STATUS_OK, Vec::new())
                }
                Err(err) => (STATUS_ERROR, err.into_bytes()),
            },
            other => (STATUS_ERROR, format!("unknown op {other}").into_bytes()),
        };
        let response = encode_process_response(request.seq, status, &body);
        if write_process_frame(&mut writer, &response).is_err() {
            break;
        }
    }
}

fn parse_generate(payload: &[u8]) -> Result<(String, i32, i32), String> {
    if payload.len() < 10 {
        return Err("generate payload too short".to_string());
    }
    let _seed = i64::from_le_bytes(payload[0..8].try_into().unwrap());
    let len = usize::from(u16::from_le_bytes([payload[8], payload[9]]));
    if payload.len() < 10 + len + 8 {
        return Err("generate payload truncated".to_string());
    }
    let dim = std::str::from_utf8(&payload[10..10 + len])
        .map_err(|err| err.to_string())?
        .to_string();
    let x = i32::from_le_bytes(payload[10 + len..14 + len].try_into().unwrap());
    let z = i32::from_le_bytes(payload[14 + len..18 + len].try_into().unwrap());
    Ok((dim, x, z))
}
