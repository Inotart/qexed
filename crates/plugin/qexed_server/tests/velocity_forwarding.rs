//! 真实服务端集成测试：`config/paper-global.yml` 的 Velocity modern forwarding
//! 配置生效后，26.3（777）登录期 `velocity:player_info` 查询/验签/转发档案采用，
//! 以及无应答时统一 `login_disconnect` 文案。

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use qexed_login::velocity::{
    VELOCITY_FORWARDING_CHANNEL, VELOCITY_FORWARDING_VERSION, VELOCITY_QUERY_MESSAGE_ID,
    encode_velocity_forwarding,
};
use qexed_packet::net_types::{GameProfile, ProfileProperty};
use uuid::Uuid;

const SECRET: &str = "e2e-forwarding-secret-2026";
const PROTOCOL: i32 = 777;

// 777（26.3）Login 阶段包 ID。
const CB_LOGIN_DISCONNECT: i32 = 0;
const CB_LOGIN_FINISHED: i32 = 2;
const CB_CUSTOM_QUERY: i32 = 4;
const SB_HELLO: i32 = 0;
const SB_CUSTOM_QUERY_ANSWER: i32 = 2;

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

fn temp_root(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qexed_server_velocity_e2e_{label}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(dir.join("config")).unwrap();
    dir
}

fn wait_for_port(port: u16, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return true;
        }
        thread::sleep(Duration::from_millis(50));
    }
    false
}

fn wait_for_done(stdout_path: &Path, timeout: Duration) -> String {
    let deadline = Instant::now() + timeout;
    loop {
        let text = std::fs::read_to_string(stdout_path).unwrap_or_default();
        if text.contains("Done (") {
            return text;
        }
        if Instant::now() >= deadline {
            panic!("server did not log Done within {timeout:?}; stdout:\n{text}");
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn start_server(root: &Path) -> (ChildGuard, PathBuf, PathBuf) {
    let stdout_path = root.join("server.out.log");
    let stderr_path = root.join("server.err.log");
    let stdout = std::fs::File::create(&stdout_path).unwrap();
    let stderr = std::fs::File::create(&stderr_path).unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_qexed_server"))
        .current_dir(root)
        .env("QEXED_ROOT", root)
        .env("QEXED_CONFIG_ROOT", root)
        .env("QEXED_PLAY_VIEW_RADIUS", "0")
        .env("QEXED_TICK_INTERVAL_MS", "20")
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr))
        .spawn()
        .expect("spawn qexed_server");
    (ChildGuard(child), stdout_path, stderr_path)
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

fn read_varint(reader: &mut impl Read) -> std::io::Result<i32> {
    let mut result: u32 = 0;
    let mut shift = 0;
    loop {
        let mut byte = [0_u8; 1];
        reader.read_exact(&mut byte)?;
        result |= ((byte[0] & 0x7f) as u32) << shift;
        if byte[0] & 0x80 == 0 {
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

fn write_string(text: &str, out: &mut Vec<u8>) {
    encode_varint(text.len() as u32, out);
    out.extend_from_slice(text.as_bytes());
}

fn read_string(bytes: &[u8], pos: &mut usize) -> String {
    let mut slice = &bytes[*pos..];
    let len = read_varint(&mut slice).expect("string length") as usize;
    let consumed = bytes.len() - *pos - slice.len();
    *pos += consumed;
    let text = String::from_utf8(bytes[*pos..*pos + len].to_vec()).expect("utf8 string");
    *pos += len;
    text
}

fn write_frame(stream: &mut TcpStream, payload: &[u8]) {
    let mut frame = Vec::with_capacity(payload.len() + 5);
    encode_varint(payload.len() as u32, &mut frame);
    frame.extend_from_slice(payload);
    stream.write_all(&frame).unwrap();
    stream.flush().unwrap();
}

struct ServerFrame {
    id: i32,
    payload: Vec<u8>,
}

fn read_frame(stream: &mut TcpStream) -> ServerFrame {
    let len = read_varint(stream).expect("read frame length") as usize;
    let mut payload = vec![0_u8; len];
    stream.read_exact(&mut payload).expect("read frame payload");
    let mut slice = &payload[..];
    let id = read_varint(&mut slice).expect("packet id");
    let consumed = payload.len() - slice.len();
    ServerFrame {
        id,
        payload: payload[consumed..].to_vec(),
    }
}

fn connect_login(port: u16, username: &str) -> TcpStream {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect server");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    // Handshake：protocol=777, host, port, next_state=2 (Login)
    let mut handshake = Vec::new();
    encode_varint(0, &mut handshake);
    encode_varint(PROTOCOL as u32, &mut handshake);
    write_string("localhost", &mut handshake);
    handshake.extend_from_slice(&port.to_be_bytes());
    encode_varint(2, &mut handshake);
    write_frame(&mut stream, &handshake);

    // Hello：username + UUID
    let mut hello = Vec::new();
    encode_varint(SB_HELLO as u32, &mut hello);
    write_string(username, &mut hello);
    hello.extend_from_slice(Uuid::from_u128(0xdead_beef).as_bytes());
    write_frame(&mut stream, &hello);
    stream
}

fn parse_custom_query(payload: &[u8]) {
    let mut pos = 0;
    let mut slice = payload;
    let message_id = read_varint(&mut slice).expect("message_id");
    let consumed = payload.len() - slice.len();
    pos += consumed;
    assert_eq!(message_id, VELOCITY_QUERY_MESSAGE_ID);
    let channel = read_string(payload, &mut pos);
    assert_eq!(channel, VELOCITY_FORWARDING_CHANNEL);
    assert_eq!(
        &payload[pos..],
        &[VELOCITY_FORWARDING_VERSION as u8],
        "custom_query requests forwarding version 1"
    );
}

fn answer_query(data: Option<&[u8]>, stream: &mut TcpStream) {
    let mut payload = Vec::new();
    encode_varint(SB_CUSTOM_QUERY_ANSWER as u32, &mut payload);
    encode_varint(VELOCITY_QUERY_MESSAGE_ID as u32, &mut payload);
    match data {
        Some(bytes) => {
            payload.push(1);
            payload.extend_from_slice(bytes);
        }
        None => payload.push(0),
    }
    write_frame(stream, &payload);
}

fn forwarded_profile() -> GameProfile {
    GameProfile {
        uuid: Uuid::from_u128(0x1122_3344_5566_7788_99aa_bbcc_ddee_ff00),
        username: "ProxyForwarded".to_string(),
        properties: vec![ProfileProperty {
            name: "textures".to_string(),
            value: "skin-value".to_string(),
            signature: Some("skin-signature".to_string()),
        }],
    }
}

fn parse_login_finished_profile(payload: &[u8]) -> GameProfile {
    let mut pos = 0;
    let uuid = Uuid::from_bytes(payload[pos..pos + 16].try_into().unwrap());
    pos += 16;
    let username = read_string(payload, &mut pos);
    let remaining = payload.len() - pos;
    let mut count_slice = &payload[pos..];
    let count = read_varint(&mut count_slice).expect("properties count");
    pos += remaining - count_slice.len();
    let mut properties = Vec::new();
    for _ in 0..count {
        let name = read_string(payload, &mut pos);
        let value = read_string(payload, &mut pos);
        assert!(payload[pos] == 0 || payload[pos] == 1);
        let has_signature = payload[pos] == 1;
        pos += 1;
        let signature = if has_signature {
            Some(read_string(payload, &mut pos))
        } else {
            None
        };
        properties.push(ProfileProperty {
            name,
            value,
            signature,
        });
    }
    // 776..=777 LoginFinished 尾部还有 16 字节 session_id。
    assert_eq!(payload.len() - pos, 16, "777 login_finished tail = session_id");
    GameProfile {
        uuid,
        username,
        properties,
    }
}

#[test]
#[ignore = "stale 777 (26.3) login-frame test: server now defaults to protocol 779 only, so 777 handshakes are rejected before custom_query; see qexed_login/tests/velocity_forwarding.rs for 779 coverage"]
fn paper_global_velocity_forwards_777_login_and_rejects_unforwarded_client() {
    let root = temp_root("login");
    let port = free_port();
    std::fs::write(
        root.join("server.properties"),
        format!(
            "server-ip=127.0.0.1\nserver-port={port}\nmotd=Velocity Target\nonline-mode=false\nnetwork-compression-threshold=-1\nmax-players=20\nenable-rcon=false\n"
        ),
    )
    .unwrap();
    std::fs::write(
        root.join("config").join("paper-global.yml"),
        format!(
            "# Paper global config\nproxies:\n  proxy-protocol: false\n  velocity:\n    enabled: true\n    online-mode: false\n    secret: '{SECRET}'\n    forwarding-mode: modern\n  bungee-cord:\n    online-mode: false\n"
        ),
    )
    .unwrap();

    let (_guard, stdout_path, stderr_path) = start_server(&root);
    assert!(
        wait_for_port(port, Duration::from_secs(20)),
        "server did not bind {port}; stderr:\n{}",
        std::fs::read_to_string(&stderr_path).unwrap_or_default()
    );
    let stdout = wait_for_done(&stdout_path, Duration::from_secs(20));
    assert!(
        stdout.contains("qexed_server velocity forwarding: modern"),
        "stdout:\n{stdout}"
    );
    assert!(
        !stdout.contains(SECRET),
        "forwarding secret must never be logged; stdout:\n{stdout}"
    );

    // 1) 合法签名转发：查询 -> 应答 -> login_finished 中的档案即转发档案。
    {
        let mut client = connect_login(port, "ProxyForwarded");
        let query = read_frame(&mut client);
        assert_eq!(query.id, CB_CUSTOM_QUERY, "custom_query must be first login frame");
        parse_custom_query(&query.payload);

        let expected = forwarded_profile();
        let data = encode_velocity_forwarding(SECRET, "203.0.113.9", &expected, 1).unwrap();
        answer_query(Some(&data), &mut client);

        let finished = read_frame(&mut client);
        assert_eq!(finished.id, CB_LOGIN_FINISHED, "expected login_finished");
        let profile = parse_login_finished_profile(&finished.payload);
        assert_eq!(profile, expected);
    }

    // 2) 未提供转发数据（模拟直连后端）：统一 login_disconnect 文案。
    {
        let mut client = connect_login(port, "DirectClient");
        let query = read_frame(&mut client);
        assert_eq!(query.id, CB_CUSTOM_QUERY);
        parse_custom_query(&query.payload);
        answer_query(None, &mut client);

        let disconnect = read_frame(&mut client);
        assert_eq!(disconnect.id, CB_LOGIN_DISCONNECT);
        let mut pos = 0;
        let reason = read_string(&disconnect.payload, &mut pos);
        let json: serde_json::Value = serde_json::from_str(&reason).unwrap();
        assert_eq!(json["text"], "This server requires you to connect with Velocity.");
    }

    let _ = std::fs::remove_dir_all(&root);
}
