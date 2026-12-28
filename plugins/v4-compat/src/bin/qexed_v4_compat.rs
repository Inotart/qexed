//! 独立进程插件入口：在隔离进程中加载 v4 WASM 插件并响应宿主批量事件帧。
//!
//! 协议为 qexed 进程插件 v1 帧格式（长度前缀 + `[version, seq, op, ...]`），
//! 仅处理 Ping/Describe/Call/Notify/Shutdown，不接管区块生成；
//! stdin/stdout 仅承载二进制帧，所有运行日志写 stderr。

use std::io::{self, BufReader, Write};
use std::path::PathBuf;
use std::sync::Arc;

use qexed_plugin::process::{
    OP_CALL, OP_DESCRIBE, OP_GENERATE, OP_NOTIFY, OP_PING, OP_SHUTDOWN, PROTOCOL_VERSION,
    STATUS_ERROR, STATUS_OK, decode_method_list, encode_process_response, read_process_frame,
    write_process_frame,
};
use qexed_plugin_api::DISPATCH_METHOD;

struct StderrLogger;

impl log::Log for StderrLogger {
    fn enabled(&self, _meta: &log::Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &log::Record<'_>) {
        let _ = writeln!(
            io::stderr(),
            "[{}] [qexed_v4_compat] {}",
            record.level(),
            record.args()
        );
    }

    fn flush(&self) {}
}

static LOGGER: StderrLogger = StderrLogger;

fn read_named(payload: &[u8]) -> Option<(&str, &[u8])> {
    if payload.len() < 2 {
        return None;
    }
    let len = usize::from(u16::from_le_bytes([payload[0], payload[1]]));
    if payload.len() < 2 + len {
        return None;
    }
    let name = std::str::from_utf8(&payload[2..2 + len]).ok()?;
    Some((name, &payload[2 + len..]))
}

fn encode_methods(methods: &[&str]) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(&(methods.len() as u16).to_le_bytes());
    for method in methods {
        body.extend_from_slice(&(method.len() as u16).to_le_bytes());
        body.extend_from_slice(method.as_bytes());
    }
    body
}

fn wasm_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("QEXED_V4_WASM_DIR") {
        return PathBuf::from(dir);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let local = parent.join("wasm");
            if local.is_dir() {
                return local;
            }
            if let Some(root) = parent.parent() {
                let sibling = root.join("wasm");
                if sibling.is_dir() {
                    return sibling;
                }
            }
            return local;
        }
    }
    PathBuf::from("wasm")
}

fn main() -> io::Result<()> {
    let _ = log::set_logger(&LOGGER);
    log::set_max_level(log::LevelFilter::Info);

    let dir = wasm_dir();
    log::info!("loading v4 wasm plugins from {}", dir.display());
    let manager = Arc::new(qexed_v4_compat::PluginManager::load_from_dir(&dir));
    let active = qexed_v4_compat::install(manager.clone());
    log::info!("v4 wasm bridge active={active} count={}", manager.plugin_count());

    let stdin = io::stdin();
    let mut reader = BufReader::new(stdin.lock());
    let mut stdout = io::stdout().lock();

    while let Some(frame) = read_process_frame(&mut reader)? {
        if frame.len() < 6 || frame[0] != PROTOCOL_VERSION {
            write_process_frame(&mut stdout, &encode_process_response(0, STATUS_ERROR, b"bad frame"))?;
            continue;
        }
        let seq = u32::from_le_bytes([frame[1], frame[2], frame[3], frame[4]]);
        let op = frame[5];
        let body = &frame[6..];
        let (status, response) = match op {
            OP_PING => (STATUS_OK, Vec::new()),
            OP_DESCRIBE => {
                let encoded = encode_methods(&[DISPATCH_METHOD]);
                if decode_method_list(&encoded).is_ok() {
                    (STATUS_OK, encoded)
                } else {
                    (STATUS_ERROR, b"describe encode failed".to_vec())
                }
            }
            OP_CALL => match read_named(body) {
                Some((DISPATCH_METHOD, payload)) => match qexed_v4_compat::bridge::dispatch_bytes(
                    &manager, payload,
                ) {
                    Ok(bytes) => (STATUS_OK, bytes),
                    Err(err) => (STATUS_ERROR, err.into_bytes()),
                },
                Some((method, _)) => (
                    STATUS_ERROR,
                    format!("unknown method `{method}`").into_bytes(),
                ),
                None => (STATUS_ERROR, b"malformed call frame".to_vec()),
            },
            OP_NOTIFY => match read_named(body) {
                Some(("reload", _)) => {
                    let report = manager.reload_changed();
                    log::info!(
                        "v4 wasm reload notify: changed={} loaded={} preserved={} removed={}",
                        report.changed,
                        report.loaded,
                        report.preserved,
                        report.removed
                    );
                    (STATUS_OK, Vec::new())
                }
                Some((event, _)) => {
                    log::debug!("ignoring unknown notify event `{event}`");
                    (STATUS_OK, Vec::new())
                }
                None => (STATUS_ERROR, b"malformed notify frame".to_vec()),
            },
            OP_SHUTDOWN => {
                write_process_frame(&mut stdout, &encode_process_response(seq, STATUS_OK, b""))?;
                stdout.flush()?;
                break;
            }
            OP_GENERATE => (STATUS_ERROR, b"not a chunk source plugin".to_vec()),
            _ => (STATUS_ERROR, format!("unknown op {op}").into_bytes()),
        };
        write_process_frame(&mut stdout, &encode_process_response(seq, status, &response))?;
        stdout.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describe_payload_decodes() {
        let encoded = encode_methods(&[DISPATCH_METHOD]);
        assert_eq!(decode_method_list(&encoded).unwrap(), vec!["dispatch"]);
    }

    #[test]
    fn named_payload_parses() {
        let mut frame = Vec::new();
        frame.extend_from_slice(&(DISPATCH_METHOD.len() as u16).to_le_bytes());
        frame.extend_from_slice(DISPATCH_METHOD.as_bytes());
        frame.extend_from_slice(b"{}");
        assert_eq!(read_named(&frame), Some((DISPATCH_METHOD, b"{}".as_slice())));
        assert_eq!(read_named(&frame[..3]), None);
    }

    #[test]
    fn describe_request_is_valid() {
        // 保持与宿主 OP_DESCRIBE 帧布局一致
        let req = qexed_plugin::process::encode_describe_request(1);
        assert_eq!(req[0], PROTOCOL_VERSION);
        assert_eq!(req[5], OP_DESCRIBE);
    }

    #[test]
    fn reload_notify_frame_is_parsed() {
        let frame = qexed_plugin::process::encode_notify_request(7, "reload", b"");
        assert_eq!(frame[0], PROTOCOL_VERSION);
        assert_eq!(frame[5], OP_NOTIFY);
        assert_eq!(read_named(&frame[6..]), Some(("reload", b"".as_slice())));
    }
}
