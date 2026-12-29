//! Opt-in T3 host bridge to the isolated Bukkit/Paper JVM subprocess (`qexed.bridge.Main`).
//!
//! Wire format matches `plugins/bukkit-bridge/src/protocol.rs` (`u32 body_len LE` + body),
//! and event/action JSON matches `qexed_plugin_api::bridge::{EventBatch, ActionBatch}`.
//! Zero behavior change unless `QEXED_BUKKIT_BRIDGE_ENABLED=1` and JVM classes are present.

use std::io::{BufWriter, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

use qexed_plugin_api::{ActionBatch, EventBatch, ExternalAction, ExternalEvent};

pub const PROTOCOL_VERSION: u8 = 1;
pub const MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;
pub const OP_PING: u8 = 1;
pub const OP_SHUTDOWN: u8 = 3;
pub const OP_CALL: u8 = 5;
pub const STATUS_OK: u8 = 0;
pub const STATUS_PUSH: u8 = 255;
pub const DEFAULT_TIMEOUT_MS: u64 = 8_000;

/// 帧编解码：请求体 `version + seq + op + payload`；响应体 `version + seq + status + payload`。
pub fn encode_request(seq: u32, op: u8, payload: &[u8]) -> Vec<u8> {
    let mut body = Vec::with_capacity(6 + payload.len());
    body.push(PROTOCOL_VERSION);
    body.extend_from_slice(&seq.to_le_bytes());
    body.push(op);
    body.extend_from_slice(payload);
    body
}

pub fn encode_call(seq: u32, method: &str, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + method.len() + payload.len());
    out.push(PROTOCOL_VERSION);
    out.extend_from_slice(&seq.to_le_bytes());
    out.push(OP_CALL);
    let name_len = u16::try_from(method.len()).unwrap_or(u16::MAX);
    out.extend_from_slice(&name_len.to_le_bytes());
    out.extend_from_slice(method.as_bytes());
    out.extend_from_slice(payload);
    out
}

pub fn decode_response(body: &[u8]) -> Result<(u32, u8, Vec<u8>), String> {
    if body.len() < 6 {
        return Err(format!("response too short: {} bytes", body.len()));
    }
    if body[0] != PROTOCOL_VERSION {
        return Err(format!("unsupported protocol version {}", body[0]));
    }
    let seq = u32::from_le_bytes([body[1], body[2], body[3], body[4]]);
    Ok((seq, body[5], body[6..].to_vec()))
}

pub fn write_frame<W: Write>(writer: &mut W, body: &[u8]) -> std::io::Result<()> {
    let len = u32::try_from(body.len())
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "frame too large"))?;
    writer.write_all(&len.to_le_bytes())?;
    writer.write_all(body)?;
    writer.flush()
}

pub fn read_frame<R: Read>(reader: &mut R) -> std::io::Result<Option<Vec<u8>>> {
    let mut len_bytes = [0u8; 4];
    match reader.read_exact(&mut len_bytes) {
        Ok(()) => {}
        Err(err) if err.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(err) => return Err(err),
    }
    let len = u32::from_le_bytes(len_bytes) as usize;
    if len > MAX_FRAME_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("frame length {len} exceeds limit"),
        ));
    }
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body)?;
    Ok(Some(body))
}

/// 子进程 JVM 桥接客户端（读线程 + 有界超时 + 崩溃检测）。
pub struct BukkitBridgeProcess {
    child: Mutex<Option<Child>>,
    stdin: Mutex<BufWriter<ChildStdin>>,
    rx: Mutex<mpsc::Receiver<Vec<u8>>>,
    next_seq: AtomicU32,
    timeout: Duration,
    alive: std::sync::Arc<AtomicBool>,
}

impl BukkitBridgeProcess {
    pub fn spawn(
        java: &str,
        classes: &std::path::Path,
        plugins: &std::path::Path,
        extra_jvm_args: &[String],
        timeout: Duration,
    ) -> Result<Self, String> {
        let classpath = std::env::join_paths([classes.to_path_buf()])
            .map_err(|err| format!("invalid classpath: {err}"))?;
        let mut command = Command::new(java);
        command
            .arg("-cp")
            .arg(classpath)
            .args(extra_jvm_args)
            .arg("qexed.bridge.Main")
            .arg("--plugins")
            .arg(plugins)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        let mut child = command.spawn().map_err(|err| format!("spawn java failed: {err}"))?;
        let stdin = BufWriter::new(child.stdin.take().ok_or("child stdin missing")?);
        let stdout = child.stdout.take().ok_or("child stdout missing")?;
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        let alive_reader = std::sync::Arc::new(AtomicBool::new(true));
        let alive_clone = alive_reader.clone();
        std::thread::Builder::new()
            .name("qexed-bukkit-bridge-reader".into())
            .spawn(move || {
                let mut stdout = stdout;
                loop {
                match read_frame(&mut stdout) {
                    Ok(Some(frame)) => {
                        if tx.send(frame).is_err() {
                            break;
                        }
                    }
                    _ => {
                        alive_clone.store(false, Ordering::Relaxed);
                        break;
                    }
                }
                }
            })
            .map_err(|err| format!("spawn reader thread: {err}"))?;
        let bridge = Self {
            child: Mutex::new(Some(child)),
            stdin: Mutex::new(stdin),
            rx: Mutex::new(rx),
            next_seq: AtomicU32::new(1),
            timeout,
            alive: alive_reader,
        };
        let seq = bridge.next_seq.fetch_add(1, Ordering::Relaxed);
        bridge
            .roundtrip(&encode_request(seq, OP_PING, &[]), seq)
            .map_err(|err| format!("JVM bridge ping failed: {err}"))?;
        log::info!(
            "[qexed_bukkit_bridge] JVM bridge ready (plugins={})",
            plugins.display()
        );
        Ok(bridge)
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Relaxed)
    }

    fn roundtrip(&self, request: &[u8], expected_seq: u32) -> Result<Vec<u8>, String> {
        if !self.is_alive() {
            return Err("JVM bridge is not alive".to_string());
        }
        let deadline = Instant::now() + self.timeout;
        {
            let mut stdin = self.stdin.lock().map_err(|e| e.to_string())?;
            write_frame(&mut *stdin, request).map_err(|err| format!("write frame: {err}"))?;
        }
        let rx = self.rx.lock().map_err(|e| e.to_string())?;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                self.alive.store(false, Ordering::Relaxed);
                return Err("JVM bridge request timed out".to_string());
            }
            let frame = rx
                .recv_timeout(remaining)
                .map_err(|err| format!("JVM bridge response failed: {err}"))?;
            let (seq, status, payload) = decode_response(&frame)?;
            if status == STATUS_PUSH {
                continue;
            }
            if seq != expected_seq {
                return Err(format!("unexpected response seq {seq} (expected {expected_seq})"));
            }
            if status != STATUS_OK {
                return Err(format!(
                    "JVM bridge error: {}",
                    String::from_utf8_lossy(&payload)
                ));
            }
            return Ok(payload);
        }
    }

    pub fn dispatch(&self, events: Vec<ExternalEvent>) -> Vec<ExternalAction> {
        if events.is_empty() || !self.is_alive() {
            return Vec::new();
        }
        let payload = match serde_json::to_vec(&EventBatch { events }) {
            Ok(bytes) => bytes,
            Err(err) => {
                log::warn!("[qexed_bukkit_bridge] serialize event batch failed: {err}");
                return Vec::new();
            }
        };
        let seq = self.next_seq.fetch_add(1, Ordering::Relaxed);
        match self
            .roundtrip(&encode_call(seq, "dispatch", &payload), seq)
            .and_then(|reply| {
                serde_json::from_slice::<ActionBatch>(&reply)
                    .map(|batch| batch.actions)
                    .map_err(|err| format!("parse action batch: {err}"))
            }) {
            Ok(actions) => actions,
            Err(err) => {
                log::warn!("[qexed_bukkit_bridge] dispatch failed: {err}");
                Vec::new()
            }
        }
    }

    pub fn shutdown(&self) {
        let seq = self.next_seq.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut stdin) = self.stdin.lock() {
            let _ = write_frame(&mut *stdin, &encode_request(seq, OP_SHUTDOWN, &[]));
        }
        self.alive.store(false, Ordering::Relaxed);
        if let Ok(mut guard) = self.child.lock()
            && let Some(mut child) = guard.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
    }
}

impl Drop for BukkitBridgeProcess {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_codec_roundtrips_and_rejects_bad_versions() {
        let req = encode_call(7, "dispatch", b"{\"events\":[]}");
        assert_eq!(req[0], PROTOCOL_VERSION);
        assert_eq!(req[5], OP_CALL);
        let body = [1u8, 7, 0, 0, 0, STATUS_OK, b'o', b'k'];
        let (seq, status, payload) = decode_response(&body).unwrap();
        assert_eq!(
            (seq, status, payload.as_slice()),
            (7, STATUS_OK, &b"ok"[..])
        );
        assert!(decode_response(&[9, 1, 0, 0, 0, 0]).is_err());
        assert!(decode_response(&[1, 2, 3]).is_err());
    }

    #[test]
    fn length_prefixed_frames_roundtrip() {
        let mut buffer = Vec::new();
        write_frame(&mut buffer, &encode_request(1, OP_PING, &[])).unwrap();
        write_frame(&mut buffer, &encode_request(2, OP_SHUTDOWN, &[])).unwrap();
        let mut cursor = std::io::Cursor::new(buffer);
        assert_eq!(
            read_frame(&mut cursor).unwrap().unwrap(),
            encode_request(1, OP_PING, &[])
        );
        assert_eq!(
            read_frame(&mut cursor).unwrap().unwrap(),
            encode_request(2, OP_SHUTDOWN, &[])
        );
        assert!(read_frame(&mut cursor).unwrap().is_none());
    }
}
