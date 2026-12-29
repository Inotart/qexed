//! `qexed-bukkit-bridge-host`：进程插件 v1 适配层，将宿主 `EventBatch` 转发到隔离 JVM 桥。
//!
//! 由 `ProcessLoader` 发现（plugin.toml `runtime = "process"`，`services = ["qexed.play.events"]`），
//! 服务端本体零 JVM/GPL 依赖；不调用 `println!`/`eprintln!`，诊断走 stderr `write!`。

use std::io::{self, Write};
use std::path::PathBuf;
use std::time::Duration;

use qexed_bukkit_bridge::BukkitBridgeProcess;
use qexed_plugin::process::{
    OP_CALL, OP_DESCRIBE, OP_GENERATE, OP_NOTIFY, OP_PING, OP_SHUTDOWN, STATUS_ERROR, STATUS_OK,
    encode_process_response, read_process_frame, write_process_frame, PROTOCOL_VERSION,
};
use qexed_plugin_api::{ActionBatch, EventBatch};

fn stderr_line(message: &str) {
    let mut err = io::stderr().lock();
    let _ = writeln!(err, "{message}");
}

fn encode_method_list(methods: &[&str]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(methods.len() as u16).to_le_bytes());
    for method in methods {
        out.extend_from_slice(&(method.len() as u16).to_le_bytes());
        out.extend_from_slice(method.as_bytes());
    }
    out
}

fn main() {
    let classes = PathBuf::from(
        std::env::var("QEXED_BUKKIT_BRIDGE_CLASSES")
            .unwrap_or_else(|_| "plugins/bukkit-bridge/build/classes".to_string()),
    );
    let plugins = PathBuf::from(
        std::env::var("QEXED_BUKKIT_BRIDGE_PLUGINS")
            .unwrap_or_else(|_| "qexed-bukkit-bridge-tests/plugins".to_string()),
    );
    let java = std::env::var("QEXED_BUKKIT_BRIDGE_JAVA").unwrap_or_else(|_| {
        std::env::var("JAVA_HOME")
            .map(|home| {
                PathBuf::from(home)
                    .join("bin/java.exe")
                    .to_string_lossy()
                    .into_owned()
            })
            .unwrap_or_else(|_| "java".to_string())
    });
    let timeout = Duration::from_millis(
        std::env::var("QEXED_BUKKIT_BRIDGE_TIMEOUT_MS")
            .ok()
            .and_then(|raw| raw.parse().ok())
            .unwrap_or(qexed_bukkit_bridge::DEFAULT_TIMEOUT_MS),
    );
    let extra_jvm_args = std::env::var("QEXED_BUKKIT_BRIDGE_XMX")
        .ok()
        .map(|xmx| vec![format!("-Xmx{xmx}")])
        .unwrap_or_else(|| vec!["-Xmx512m".to_string()]);
    let jvm = match BukkitBridgeProcess::spawn(&java, &classes, &plugins, &extra_jvm_args, timeout) {
        Ok(jvm) => jvm,
        Err(err) => {
            stderr_line(&format!("[qexed_bukkit_bridge_host] JVM startup failed: {err}"));
            return;
        }
    };

    let stdin = io::stdin();
    let mut reader = stdin.lock();
    let stdout = io::stdout();
    let mut writer = stdout.lock();
    loop {
        let body = match read_process_frame(&mut reader) {
            Ok(Some(body)) => body,
            Ok(None) => break,
            Err(err) => {
                stderr_line(&format!("[qexed_bukkit_bridge_host] read frame failed: {err}"));
                break;
            }
        };
        if body.len() < 6 || body[0] != PROTOCOL_VERSION {
            let _ = write_process_frame(&mut writer, &encode_process_response(0, STATUS_ERROR, b"invalid frame"));
            continue;
        }
        let seq = u32::from_le_bytes([body[1], body[2], body[3], body[4]]);
        let op = body[5];
        let payload = &body[6..];
        let (status, response) = match op {
            OP_PING | OP_NOTIFY => (STATUS_OK, Vec::new()),
            OP_SHUTDOWN => (STATUS_OK, Vec::new()),
            OP_DESCRIBE => (STATUS_OK, encode_method_list(&["dispatch"])),
            OP_GENERATE => (STATUS_ERROR, b"chunk generation unsupported".to_vec()),
            OP_CALL => {
                if payload.len() < 2 {
                    (STATUS_ERROR, b"truncated call".to_vec())
                } else {
                    let name_len = u16::from_le_bytes([payload[0], payload[1]]) as usize;
                    if payload.len() < 2 + name_len {
                        (STATUS_ERROR, b"truncated method name".to_vec())
                    } else {
                        let method = String::from_utf8_lossy(&payload[2..2 + name_len]);
                        let args = &payload[2 + name_len..];
                        match method.as_ref() {
                            "dispatch" => match serde_json::from_slice::<EventBatch>(args) {
                                Ok(batch) => {
                                    let actions = jvm.dispatch(batch.events);
                                    match serde_json::to_vec(&ActionBatch { actions }) {
                                        Ok(bytes) => (STATUS_OK, bytes),
                                        Err(err) => {
                                            (STATUS_ERROR, format!("serialize actions: {err}").into_bytes())
                                        }
                                    }
                                }
                                Err(err) => {
                                    (STATUS_ERROR, format!("parse events: {err}").into_bytes())
                                }
                            },
                            _ => (STATUS_ERROR, format!("unknown method `{method}`").into_bytes()),
                        }
                    }
                }
            }
            _ => (STATUS_ERROR, format!("unknown op {op}").into_bytes()),
        };
        let frame = encode_process_response(seq, status, &response);
        if let Err(err) = write_process_frame(&mut writer, &frame) {
            stderr_line(&format!("[qexed_bukkit_bridge_host] write frame failed: {err}"));
            break;
        }
        if op == OP_SHUTDOWN {
            break;
        }
    }
    jvm.shutdown();
}

#[cfg(test)]
mod tests {
    use super::*;
    use qexed_plugin::process::{
        decode_process_response, encode_call_request, encode_describe_request, encode_ping_request,
    };

    #[test]
    fn frame_decoding_matches_host_process_protocol() {
        let ping = encode_ping_request(3);
        assert_eq!((ping[0], ping[5]), (PROTOCOL_VERSION, OP_PING));
        let parsed = decode_process_response(&ping).expect("decode ping");
        assert_eq!(parsed.seq, 3);
        let describe = encode_describe_request(4);
        assert_eq!(describe[5], OP_DESCRIBE);
        let methods = encode_method_list(&["dispatch"]);
        assert_eq!(methods[0], 1);
        assert_eq!(&methods[4..], b"dispatch");
        let call = encode_call_request(5, "dispatch", b"{}");
        assert_eq!(call[5], OP_CALL);
    }
}
