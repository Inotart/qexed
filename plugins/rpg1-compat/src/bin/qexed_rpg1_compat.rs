//! 独立进程插件入口：qexed 进程协议 v1 帧循环，暴露 `dispatch(EventBatch)->ActionBatch`。
//!
//! stdin/stdout 仅承载二进制协议帧，所有日志写 stderr；崩溃/重启不影响宿主存档。

use std::io::{self, BufReader, Write};
use std::sync::{Arc, Mutex};

use qexed_plugin::process::{
    OP_CALL, OP_DESCRIBE, OP_GENERATE, OP_NOTIFY, OP_PING, OP_SHUTDOWN, PROTOCOL_VERSION,
    STATUS_ERROR, STATUS_OK, decode_method_list, encode_process_response, read_process_frame,
    write_process_frame,
};
use qexed_plugin_api::DISPATCH_METHOD;

use qexed_rpg1_compat::Runtime;
use qexed_rpg1_compat::runtime::dispatch_bytes;

struct StderrLogger;

impl log::Log for StderrLogger {
    fn enabled(&self, _meta: &log::Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &log::Record<'_>) {
        let _ = writeln!(
            io::stderr(),
            "[{}] [qexed_rpg1_compat] {}",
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

fn main() -> io::Result<()> {
    let _ = log::set_logger(&LOGGER);
    log::set_max_level(log::LevelFilter::Info);

    let runtime = Arc::new(Mutex::new(Runtime::from_env()));
    log::info!(
        "rpg1 compat ready · config={}",
        qexed_rpg1_compat::config::CONFIG_SUBDIR
    );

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
                Some((DISPATCH_METHOD, payload)) => {
                    let mut state = runtime.lock().unwrap_or_else(|err| err.into_inner());
                    match dispatch_bytes(&mut state, payload) {
                        Ok(bytes) => (STATUS_OK, bytes),
                        Err(err) => (STATUS_ERROR, err.into_bytes()),
                    }
                }
                Some((method, _)) => (
                    STATUS_ERROR,
                    format!("unknown method `{method}`").into_bytes(),
                ),
                None => (STATUS_ERROR, b"malformed call frame".to_vec()),
            },
            OP_NOTIFY => match read_named(body) {
                Some(("reload", _)) => {
                    let mut state = runtime.lock().unwrap_or_else(|err| err.into_inner());
                    state.reload();
                    log::info!("rpg1 compat config reloaded");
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
    fn describe_and_call_frames_match_host_protocol() {
        let encoded = encode_methods(&[DISPATCH_METHOD]);
        assert_eq!(decode_method_list(&encoded).unwrap(), vec!["dispatch"]);
        let call = qexed_plugin::process::encode_call_request(3, DISPATCH_METHOD, b"{\"events\":[]}");
        assert_eq!(call[0], PROTOCOL_VERSION);
        assert_eq!(call[5], OP_CALL);
        assert_eq!(read_named(&call[6..]), Some((DISPATCH_METHOD, b"{\"events\":[]}".as_slice())));
    }

    #[test]
    fn reload_notify_frame_parses() {
        let frame = qexed_plugin::process::encode_notify_request(7, "reload", b"");
        assert_eq!(frame[5], OP_NOTIFY);
        assert_eq!(read_named(&frame[6..]), Some(("reload", b"".as_slice())));
    }
}
