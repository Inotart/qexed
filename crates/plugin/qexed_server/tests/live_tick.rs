//! 实时 tick 集成测试：启动真实 `qexed_server` 进程，经 Status 查询观察全局 tick 推进。
//!
//! 服务端默认每 50ms 运行一次 `PluginManager::run_tick`（20 TPS）；测试设置
//! `QEXED_TICK_INTERVAL_MS=20`，示例插件订阅 `TickEvent` 并把计数写入
//! Status JSON 的 `qexed_example.server_ticks`，据此验证实时循环确实在驱动插件系统。

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("free port");
    listener.local_addr().unwrap().port()
}

fn temp_base(label: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "qexed_server_live_tick_{label}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}

fn start_server(port: u16, base: &std::path::Path) -> ChildGuard {
    let _ = std::fs::create_dir_all(base);
    let child = Command::new(env!("CARGO_BIN_EXE_qexed_server"))
        .current_dir(base)
        .env("QEXED_BIND", format!("127.0.0.1:{port}"))
        .env("QEXED_ROOT", base)
        .env("QEXED_CONFIG_ROOT", base)
        .env("QEXED_TICK_INTERVAL_MS", "20")
        .env("QEXED_PLAY_VIEW_RADIUS", "0")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn qexed_server");
    let guard = ChildGuard(child);
    let mut ready = false;
    for _ in 0..150 {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            ready = true;
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    assert!(ready, "qexed_server did not bind 127.0.0.1:{port}");
    guard
}

fn encode_varint(mut value: u32, out: &mut Vec<u8>) {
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

fn write_string(text: &str, out: &mut Vec<u8>) {
    encode_varint(text.len() as u32, out);
    out.extend_from_slice(text.as_bytes());
}

fn frame(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    encode_varint(payload.len() as u32, &mut out);
    out.extend_from_slice(payload);
    out
}

fn read_varint<R: Read>(reader: &mut R) -> std::io::Result<i32> {
    let mut result: u32 = 0;
    let mut shift = 0;
    loop {
        let mut byte = [0_u8; 1];
        reader.read_exact(&mut byte)?;
        let byte = byte[0];
        result |= ((byte & 0x7f) as u32) << shift;
        if byte & 0x80 == 0 {
            break;
        }
        shift += 7;
        if shift >= 35 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "varint too long",
            ));
        }
    }
    Ok(result as i32)
}

fn read_packet<R: Read>(reader: &mut R) -> std::io::Result<Vec<u8>> {
    let len = read_varint(reader)? as usize;
    let mut payload = vec![0_u8; len];
    reader.read_exact(&mut payload)?;
    Ok(payload)
}

/// 打开一个 Status 连接并解析返回的 JSON。
fn status_json(port: u16) -> serde_json::Value {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect status");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("set read timeout");
    let mut handshake = Vec::new();
    encode_varint(0, &mut handshake); // packet id 0 = minecraft:intention
    encode_varint(779, &mut handshake);
    write_string("localhost", &mut handshake);
    handshake.extend_from_slice(&port.to_be_bytes());
    encode_varint(1, &mut handshake); // next_state = status
    stream
        .write_all(&frame(&handshake))
        .expect("send handshake");
    stream.write_all(&[0x01, 0x00]).expect("send status_request");
    stream.flush().expect("flush");

    let payload = read_packet(&mut stream).expect("read status_response");
    assert_eq!(payload[0], 0, "status_response packet id");
    let slice = &payload[1..];
    let mut len: usize = 0;
    let mut shift = 0;
    let mut idx = 0;
    loop {
        let byte = slice[idx];
        idx += 1;
        len |= ((byte & 0x7f) as usize) << shift;
        if byte & 0x80 == 0 {
            break;
        }
        shift += 7;
    }
    let json_text = std::str::from_utf8(&slice[idx..idx + len]).expect("utf8 status json");
    serde_json::from_str(json_text).expect("parse status json")
}

#[test]
fn real_server_live_tick_drives_plugin_tick_events() {
    let port = free_port();
    let base = temp_base("drive");
    let _guard = start_server(port, &base);

    let first = status_json(port);
    let ticks_first = first["qexed_example"]["server_ticks"]
        .as_u64()
        .unwrap_or_else(|| panic!("missing server_ticks in {first}"));
    assert!(
        ticks_first >= 1,
        "expected live tick to have run at least once, got {ticks_first}"
    );

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut ticks_later = ticks_first;
    while Instant::now() < deadline && ticks_later <= ticks_first {
        thread::sleep(Duration::from_millis(120));
        let later = status_json(port);
        ticks_later = later["qexed_example"]["server_ticks"]
            .as_u64()
            .unwrap_or_else(|| panic!("missing server_ticks in {later}"));
    }
    assert!(
        ticks_later > ticks_first,
        "server_ticks did not advance over time: {ticks_first} -> {ticks_later}"
    );

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn tick_interval_zero_disables_live_tick() {
    let port = free_port();
    let base = temp_base("disabled");
    let _ = std::fs::create_dir_all(&base);
    let child = ChildGuard(
        Command::new(env!("CARGO_BIN_EXE_qexed_server"))
            .current_dir(&base)
            .env("QEXED_BIND", format!("127.0.0.1:{port}"))
            .env("QEXED_ROOT", &base)
            .env("QEXED_CONFIG_ROOT", &base)
            .env("QEXED_TICK_INTERVAL_MS", "0")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn qexed_server"),
    );
    let mut ready = false;
    for _ in 0..150 {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            ready = true;
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    assert!(ready, "qexed_server did not bind 127.0.0.1:{port}");

    thread::sleep(Duration::from_millis(150));
    let json = status_json(port);
    assert_eq!(json["qexed_example"]["server_ticks"], 0);
    drop(child);
    let _ = std::fs::remove_dir_all(&base);
}
