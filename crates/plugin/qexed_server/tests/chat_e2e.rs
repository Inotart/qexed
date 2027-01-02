//! `qexed.chat` 真实 `qexed_server` 进程 779 端到端证据。
//!
//! 复用 `play_break_place.rs` / `console_playworld_commands.rs` 的隔离起服模式
//! （独立 `QEXED_ROOT`、随机空闲端口、stdin 优雅关闭），并用最小 779 原生线格式客户端
//! 完成 handshake → hello → X25519/HKDF 密钥交换 → 分方向 AES-128-CFB8 →
//! Configuration → Play，再注入 `SERVERBOUND_CHAT` 帧并逐帧计数 `PACKET_SYSTEM_CHAT`。
//!
//! 覆盖：
//! - 默认配置：恰好 1 帧 `<name> text`（`overlay=false`），无双发；空/超长/畸形帧安全不 panic；
//! - 双玩家广播：发送者立即回帧 + 其他玩家 tick 广播各 1 帧，无重复；
//! - 核心 `publish_plugin_configs("qexed.chat")` 的 `PluginConfigRead` 事件热更新：
//!   自定义 `format` / `rate_limit_per_10s` / `max_length` 在进程内与真实进程内均生效；
//! - P1 外部桥不回归：默认配置下启用 `qexed.play.events` 服务（隔离目录中的
//!   `qexed.lobby.acl.native` DLL），聊天经 `ExternalEvent::Chat` 到达外部桥并短路由其格式化文本，
//!   证明 `qexed.chat` 默认 `SignDecision(AllowUnsigned)` 未短路外部事件；
//!   自定义 `format` 路径返回 `ChatOutcome::ReplyFrames`，按契约短路 `ExternalEvent::Chat`。
//!
//! 所有测试仅使用回环地址与独立临时目录，不触碰运行中的服务器与用户窗口。

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use qexed_auth::{SessionKeyPair, derive_client_session};
use qexed_chat::QexedChatPlugin;
use qexed_kernel::PluginId;
use qexed_play_world::PlayWorld;
use qexed_play_world::chat::{ChatContext, ChatOutcome, SignPolicy};
use qexed_play_world::codec::{
    PACKET_SYSTEM_CHAT, SERVERBOUND_CHAT, read_varint, system_chat_payload, write_string,
    write_varint,
};
use qexed_play_world::external_bridge;
use qexed_plugin::{PluginManager, StaticLoader};
use qexed_sdk_core::{CoreSdk, RemoteService};
use uuid::Uuid;

const PROTOCOL: i32 = 779;
const SB_HANDSHAKE: i32 = 0;
const SB_HELLO: i32 = 0;
const SB_LOGIN_KEY: i32 = 1;
const SB_LOGIN_ACKNOWLEDGED: i32 = 3;
const SB_OPTIONS_APPLIED: i32 = 5;
const CB_LOGIN_DISCONNECT: i32 = 0;
const CB_LOGIN_KEY: i32 = 1;
const CB_LOGIN_FINISHED: i32 = 2;
const CB_SETUP_COMPRESSION: i32 = 3;
const CB_APPLY_OPTIONS: i32 = 6;
const SB_CONFIG_FINISH: i32 = 3;
const SB_CONFIG_SELECT_KNOWN_PACKS: i32 = 7;
const CB_CONFIG_FINISH: i32 = 3;
const CB_CONFIG_SELECT_KNOWN_PACKS: i32 = 15;
const CB_PLAY_LOGIN: i32 = 51;
const CB_PLAY_SYSTEM_CHAT: i32 = 125;
const SB_PLAY_CHAT: i32 = 9;

// ─────────────────────────── AES-128-CFB8（779 26.4 分方向加密）───────────────────────────

const SBOX: [u8; 256] = [
    0x63, 0x7c, 0x77, 0x7b, 0xf2, 0x6b, 0x6f, 0xc5, 0x30, 0x01, 0x67, 0x2b, 0xfe, 0xd7, 0xab, 0x76,
    0xca, 0x82, 0xc9, 0x7d, 0xfa, 0x59, 0x47, 0xf0, 0xad, 0xd4, 0xa2, 0xaf, 0x9c, 0xa4, 0x72, 0xc0,
    0xb7, 0xfd, 0x93, 0x26, 0x36, 0x3f, 0xf7, 0xcc, 0x34, 0xa5, 0xe5, 0xf1, 0x71, 0xd8, 0x31, 0x15,
    0x04, 0xc7, 0x23, 0xc3, 0x18, 0x96, 0x05, 0x9a, 0x07, 0x12, 0x80, 0xe2, 0xeb, 0x27, 0xb2, 0x75,
    0x09, 0x83, 0x2c, 0x1a, 0x1b, 0x6e, 0x5a, 0xa0, 0x52, 0x3b, 0xd6, 0xb3, 0x29, 0xe3, 0x2f, 0x84,
    0x53, 0xd1, 0x00, 0xed, 0x20, 0xfc, 0xb1, 0x5b, 0x6a, 0xcb, 0xbe, 0x39, 0x4a, 0x4c, 0x58, 0xcf,
    0xd0, 0xef, 0xaa, 0xfb, 0x43, 0x4d, 0x33, 0x85, 0x45, 0xf9, 0x02, 0x7f, 0x50, 0x3c, 0x9f, 0xa8,
    0x51, 0xa3, 0x40, 0x8f, 0x92, 0x9d, 0x38, 0xf5, 0xbc, 0xb6, 0xda, 0x21, 0x10, 0xff, 0xf3, 0xd2,
    0xcd, 0x0c, 0x13, 0xec, 0x5f, 0x97, 0x44, 0x17, 0xc4, 0xa7, 0x7e, 0x3d, 0x64, 0x5d, 0x19, 0x73,
    0x60, 0x81, 0x4f, 0xdc, 0x22, 0x2a, 0x90, 0x88, 0x46, 0xee, 0xb8, 0x14, 0xde, 0x5e, 0x0b, 0xdb,
    0xe0, 0x32, 0x3a, 0x0a, 0x49, 0x06, 0x24, 0x5c, 0xc2, 0xd3, 0xac, 0x62, 0x91, 0x95, 0xe4, 0x79,
    0xe7, 0xc8, 0x37, 0x6d, 0x8d, 0xd5, 0x4e, 0xa9, 0x6c, 0x56, 0xf4, 0xea, 0x65, 0x7a, 0xae, 0x08,
    0xba, 0x78, 0x25, 0x2e, 0x1c, 0xa6, 0xb4, 0xc6, 0xe8, 0xdd, 0x74, 0x1f, 0x4b, 0xbd, 0x8b, 0x8a,
    0x70, 0x3e, 0xb5, 0x66, 0x48, 0x03, 0xf6, 0x0e, 0x61, 0x35, 0x57, 0xb9, 0x86, 0xc1, 0x1d, 0x9e,
    0xe1, 0xf8, 0x98, 0x11, 0x69, 0xd9, 0x8e, 0x94, 0x9b, 0x1e, 0x87, 0xe9, 0xce, 0x55, 0x28, 0xdf,
    0x8c, 0xa1, 0x89, 0x0d, 0xbf, 0xe6, 0x42, 0x68, 0x41, 0x99, 0x2d, 0x0f, 0xb0, 0x54, 0xbb, 0x16,
];

fn xtime(value: u8) -> u8 {
    (value << 1) ^ if value & 0x80 != 0 { 0x1b } else { 0 }
}

fn aes128_expand_key(key: &[u8; 16]) -> [[u8; 16]; 11] {
    let mut round_keys = [[0_u8; 16]; 11];
    round_keys[0] = *key;
    let mut rcon = 1_u8;
    for round in 1..=10 {
        let prev = round_keys[round - 1];
        let mut next = [0_u8; 16];
        next[0] = prev[0] ^ SBOX[prev[13] as usize] ^ rcon;
        next[1] = prev[1] ^ SBOX[prev[14] as usize];
        next[2] = prev[2] ^ SBOX[prev[15] as usize];
        next[3] = prev[3] ^ SBOX[prev[12] as usize];
        for i in 4..16 {
            next[i] = prev[i] ^ next[i - 4];
        }
        round_keys[round] = next;
        rcon = xtime(rcon);
    }
    round_keys
}

fn aes128_encrypt_block(round_keys: &[[u8; 16]; 11], block: &[u8; 16]) -> [u8; 16] {
    let mut state = [0_u8; 16];
    for i in 0..16 {
        state[i] = block[i] ^ round_keys[0][i];
    }
    for round in 1..=10 {
        // SubBytes + ShiftRows（列主序状态下第 row 行左移 row 列）
        let mut shifted = [0_u8; 16];
        for col in 0..4 {
            for row in 0..4 {
                let src_col = (col + row) % 4;
                shifted[row + 4 * col] = SBOX[state[row + 4 * src_col] as usize];
            }
        }
        if round < 10 {
            for col in 0..4 {
                let idx = 4 * col;
                let (a, b, c, d) = (
                    shifted[idx],
                    shifted[idx + 1],
                    shifted[idx + 2],
                    shifted[idx + 3],
                );
                let sum = a ^ b ^ c ^ d;
                shifted[idx] = a ^ sum ^ xtime(a ^ b);
                shifted[idx + 1] = b ^ sum ^ xtime(b ^ c);
                shifted[idx + 2] = c ^ sum ^ xtime(c ^ d);
                shifted[idx + 3] = d ^ sum ^ xtime(d ^ a);
            }
        }
        for i in 0..16 {
            state[i] = shifted[i] ^ round_keys[round][i];
        }
    }
    state
}

/// AES-128-CFB8：逐字节反馈，加解密共用同一密钥流与 IV 推进逻辑。
struct Cfb8 {
    round_keys: [[u8; 16]; 11],
    iv: [u8; 16],
}

impl Cfb8 {
    fn new(key: &[u8; 16], iv: &[u8; 16]) -> Self {
        Self {
            round_keys: aes128_expand_key(key),
            iv: *iv,
        }
    }

    /// `encrypt = true` 时输入为明文、输出为密文并反馈密文到 IV；
    /// `encrypt = false` 时输入为密文、输出为明文并反馈输入密文到 IV。
    fn apply(&mut self, data: &mut [u8], encrypt: bool) {
        for byte in data.iter_mut() {
            let keystream = aes128_encrypt_block(&self.round_keys, &self.iv)[0];
            let input = *byte;
            *byte = input ^ keystream;
            self.iv.rotate_left(1);
            self.iv[15] = if encrypt { *byte } else { input };
        }
    }
}

#[test]
fn aes128_cfb8_matches_779_golden_vector() {
    // FIPS-197 AES-128 单块已知答案
    let key = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
    let plain = [
        0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee,
        0xff,
    ];
    let keys = aes128_expand_key(&key);
    assert_eq!(
        aes128_encrypt_block(&keys, &plain),
        [
            0x69, 0xc4, 0xe0, 0xd8, 0x6a, 0x7b, 0x04, 0x30, 0xd8, 0xcd, 0xb7, 0x80, 0x70, 0xb4,
            0xc5, 0x5a
        ]
    );

    // crates/protocol/qexed_protocol_test/tests/data/779/golden_779.tsv:
    // aes_cfb8_cipher_128 (key=iv=00112233445566778899aabbccddeeff)
    let key_iv = [
        0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee,
        0xff,
    ];
    let mut wire = [
        0x00, 0x8b, 0x06, 0x09, 0x6c, 0x6f, 0x63, 0x61, 0x6c, 0x68, 0x6f, 0x73, 0x74, 0x63, 0xdd,
        0x02,
    ];
    let expected = [
        0x62, 0x3b, 0xb7, 0xe4, 0x73, 0x87, 0xdd, 0xf1, 0xaf, 0x33, 0xd4, 0x92, 0xd8, 0x41, 0xdd,
        0x98,
    ];
    Cfb8::new(&key_iv, &key_iv).apply(&mut wire, true);
    assert_eq!(wire, expected);
    let mut decrypted = expected;
    Cfb8::new(&key_iv, &key_iv).apply(&mut decrypted, false);
    assert_eq!(
        decrypted,
        [
            0x00, 0x8b, 0x06, 0x09, 0x6c, 0x6f, 0x63, 0x61, 0x6c, 0x68, 0x6f, 0x73, 0x74, 0x63,
            0xdd, 0x02
        ]
    );
}

// ─────────────────────────── 最小 779 原生线格式客户端 ───────────────────────────

struct Frame {
    id: i32,
    payload: Vec<u8>,
}

struct Client779 {
    stream: TcpStream,
    outbound: Option<Cfb8>,
    inbound: Option<Cfb8>,
}

fn read_exact_stream(stream: &mut TcpStream, buf: &mut [u8]) {
    stream.read_exact(buf).expect("read from 779 server");
}

impl Client779 {
    fn connect(port: u16, username: &str) -> Self {
        let stream = TcpStream::connect(("127.0.0.1", port)).expect("connect 779 server");
        stream
            .set_read_timeout(Some(Duration::from_millis(120)))
            .expect("set read timeout");
        let mut client = Self {
            stream,
            outbound: None,
            inbound: None,
        };

        // 1) Intention 握手（protocol=779, next_state=2 Login）
        let mut handshake = Vec::new();
        write_varint(&mut handshake, SB_HANDSHAKE);
        write_varint(&mut handshake, PROTOCOL);
        write_string(&mut handshake, "localhost");
        handshake.extend_from_slice(&port.to_be_bytes());
        write_varint(&mut handshake, 2);
        client.send_frame(&handshake);

        // 2) Hello（离线模式；服务端按 username 生成离线档案）
        let mut hello = Vec::new();
        write_varint(&mut hello, SB_HELLO);
        write_string(&mut hello, username);
        hello.extend_from_slice(
            Uuid::from_u128(0x1122_3344_5566_7788_99aa_bbcc_ddee_ff00).as_bytes(),
        );
        client.send_frame(&hello);

        // 3) 26.4 key CB → X25519/HKDF 派生 → key SB
        let key_frame = client.read_frame_timeout(Duration::from_secs(10), "login key");
        assert_eq!(key_frame.id, CB_LOGIN_KEY, "expected login key CB");
        let mut pos = 8; // 前 8 字节为 i64_be salt
        let salt = i64::from_be_bytes(
            key_frame.payload[0..8]
                .try_into()
                .expect("key salt must be 8 bytes"),
        );
        let server_name = read_string_at(&key_frame.payload, &mut pos);
        let server_public_key = read_byte_array_at(&key_frame.payload, &mut pos);
        assert_eq!(
            key_frame.payload[pos], 0,
            "offline mode: should_authenticate = false"
        );

        let client_keys = SessionKeyPair::generate().expect("generate client X25519 keys");
        let derived = derive_client_session(
            &client_keys,
            &server_name,
            username,
            &server_public_key,
            PROTOCOL,
            salt,
            false,
        )
        .expect("derive 26.4 client session");

        let mut key_response = Vec::new();
        write_varint(&mut key_response, SB_LOGIN_KEY);
        write_varint(&mut key_response, client_keys.public_key_der().len() as i32);
        key_response.extend_from_slice(client_keys.public_key_der());
        key_response.extend_from_slice(&derived.integrity_digest); // 固定 32 字节，无长度前缀
        client.send_frame(&key_response);

        // 4) apply_options CB → options_applied SB → 启用分方向 AES-128-CFB8
        let apply = client.read_frame_timeout(Duration::from_secs(10), "apply_options");
        assert_eq!(apply.id, CB_APPLY_OPTIONS, "expected apply_options CB");
        let mut options_applied = Vec::new();
        write_varint(&mut options_applied, SB_OPTIONS_APPLIED);
        client.send_frame(&options_applied);
        client.outbound = Some(Cfb8::new(
            &derived.client_to_server_key,
            &derived.client_to_server_iv,
        ));
        client.inbound = Some(Cfb8::new(
            &derived.server_to_client_key,
            &derived.server_to_client_iv,
        ));

        // 5) login_finished CB（禁用压缩时无 setup_compression）→ login_acknowledged SB
        loop {
            let frame = client.read_frame_timeout(Duration::from_secs(10), "login_finished");
            if frame.id == CB_SETUP_COMPRESSION {
                panic!("test server must disable compression via network-compression-threshold=-1");
            }
            if frame.id == CB_LOGIN_FINISHED {
                break;
            }
            assert_eq!(
                frame.id, CB_LOGIN_DISCONNECT,
                "unexpected login frame {}",
                frame.id
            );
        }
        let mut ack = Vec::new();
        write_varint(&mut ack, SB_LOGIN_ACKNOWLEDGED);
        client.send_frame(&ack);

        // 6) Configuration：回复 known_packs 与 finish_configuration
        let mut saw_known_packs = false;
        let mut saw_finish = false;
        for _ in 0..128 {
            let frame = client.read_frame_timeout(Duration::from_secs(15), "configuration");
            if frame.id == CB_CONFIG_SELECT_KNOWN_PACKS {
                let mut known = Vec::new();
                write_varint(&mut known, SB_CONFIG_SELECT_KNOWN_PACKS);
                write_varint(&mut known, 1);
                write_string(&mut known, "minecraft");
                write_string(&mut known, "core");
                write_string(&mut known, "26.4.1");
                client.send_frame(&known);
                saw_known_packs = true;
            }
            if frame.id == CB_CONFIG_FINISH {
                let mut finish = Vec::new();
                write_varint(&mut finish, SB_CONFIG_FINISH);
                client.send_frame(&finish);
                saw_finish = true;
                break;
            }
        }
        assert!(saw_known_packs, "missing configuration select_known_packs");
        assert!(saw_finish, "missing configuration finish_configuration");

        // 7) Play 第一包 minecraft:login 到达即视为已进 Play（PlayWorld 已 spawn 玩家）
        loop {
            let frame = client.read_frame_timeout(Duration::from_secs(15), "play login");
            if frame.id == CB_PLAY_LOGIN {
                break;
            }
            assert_ne!(
                frame.id, 2,
                "server sent configuration disconnect before Play"
            );
        }
        client
    }

    fn send_frame(&mut self, payload: &[u8]) {
        let mut wire = Vec::with_capacity(payload.len() + 5);
        let mut len = Vec::new();
        write_varint(&mut len, payload.len() as i32);
        wire.extend_from_slice(&len);
        wire.extend_from_slice(payload);
        if let Some(cipher) = self.outbound.as_mut() {
            cipher.apply(&mut wire, true);
        }
        self.stream.write_all(&wire).expect("write 779 frame");
        self.stream.flush().expect("flush 779 frame");
    }

    /// 读取一帧；安静超时返回 `None`，其它 IO 错误直接 panic。
    fn read_frame_opt(&mut self, timeout: Duration, what: &str) -> Option<Frame> {
        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return None;
            }
            self.stream
                .set_read_timeout(Some(remaining.min(Duration::from_millis(120))))
                .expect("set read timeout");
            let mut len_bytes = [0_u8; 1];
            match self.stream.read(&mut len_bytes) {
                Ok(0) => panic!("server closed connection while waiting for {what}"),
                Ok(_) => {
                    if let Some(cipher) = self.inbound.as_mut() {
                        cipher.apply(&mut len_bytes, false);
                    }
                    let mut value = u32::from(len_bytes[0] & 0x7f);
                    let mut shift = 7;
                    while len_bytes[0] & 0x80 != 0 {
                        read_exact_stream(&mut self.stream, &mut len_bytes);
                        if let Some(cipher) = self.inbound.as_mut() {
                            cipher.apply(&mut len_bytes, false);
                        }
                        value |= u32::from(len_bytes[0] & 0x7f) << shift;
                        shift += 7;
                        assert!(shift < 35, "varint frame length too long");
                    }
                    let mut payload = vec![0_u8; value as usize];
                    read_exact_stream(&mut self.stream, &mut payload);
                    if let Some(cipher) = self.inbound.as_mut() {
                        cipher.apply(&mut payload, false);
                    }
                    let mut pos = 0;
                    let id = read_varint(&payload, &mut pos).expect("packet id varint");
                    return Some(Frame {
                        id,
                        payload: payload[pos..].to_vec(),
                    });
                }
                Err(err)
                    if matches!(
                        err.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    continue;
                }
                Err(err) => panic!("read {what}: {err}"),
            }
        }
    }

    fn read_frame_timeout(&mut self, timeout: Duration, what: &str) -> Frame {
        self.read_frame_opt(timeout, what)
            .unwrap_or_else(|| panic!("timeout waiting for {what}"))
    }

    /// 收集一段静默窗口内的全部帧；返回空表示没有收到任何帧。
    fn collect_until_quiet(&mut self, quiet: Duration, max_wait: Duration) -> Vec<Frame> {
        let deadline = Instant::now() + max_wait;
        let mut frames = Vec::new();
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            match self.read_frame_opt(quiet.min(remaining), "next frame") {
                Some(frame) => frames.push(frame),
                None => break,
            }
        }
        frames
    }
}

fn read_string_at(bytes: &[u8], pos: &mut usize) -> String {
    let len = read_varint(bytes, pos).expect("string length") as usize;
    let end = *pos + len;
    let text = std::str::from_utf8(bytes.get(*pos..end).expect("string bytes"))
        .expect("valid UTF-8 string")
        .to_string();
    *pos = end;
    text
}

fn read_byte_array_at(bytes: &[u8], pos: &mut usize) -> Vec<u8> {
    let len = read_varint(bytes, pos).expect("byte array length") as usize;
    let end = *pos + len;
    let data = bytes.get(*pos..end).expect("byte array bytes").to_vec();
    *pos = end;
    data
}

fn decode_system_chat(payload: &[u8]) -> Option<(String, bool)> {
    if payload.first() != Some(&0x08) {
        return None;
    }
    let len = u16::from_be_bytes([*payload.get(1)?, *payload.get(2)?]) as usize;
    let text = std::str::from_utf8(payload.get(3..3 + len)?)
        .ok()?
        .to_string();
    let overlay = *payload.get(3 + len)? != 0;
    Some((text, overlay))
}

fn system_chats(frames: &[Frame]) -> Vec<(String, bool)> {
    frames
        .iter()
        .filter(|frame| frame.id == CB_PLAY_SYSTEM_CHAT)
        .filter_map(|frame| decode_system_chat(&frame.payload))
        .collect()
}

fn chat_payload(message: &str) -> Vec<u8> {
    let mut payload = Vec::new();
    write_varint(&mut payload, SB_PLAY_CHAT);
    write_string(&mut payload, message);
    payload
}

// ─────────────────────────── 真实进程起服与清理 ───────────────────────────

struct TestServer {
    child: Child,
    stdin: Option<ChildStdin>,
    root: PathBuf,
    stdout_path: PathBuf,
    stderr_path: PathBuf,
}

impl Drop for TestServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl TestServer {
    fn stop_cleanly(&mut self) {
        if let Some(stdin) = self.stdin.as_mut() {
            let _ = stdin.write_all(b"stop\n");
            let _ = stdin.flush();
        }
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            if let Some(status) = self.child.try_wait().expect("poll server exit") {
                assert!(status.success(), "server did not exit cleanly: {status}");
                break;
            }
            if Instant::now() >= deadline {
                let _ = self.child.kill();
                let _ = self.child.wait();
                panic!("server did not stop within 15s");
            }
            thread::sleep(Duration::from_millis(50));
        }
        let stdout = std::fs::read_to_string(&self.stdout_path).unwrap_or_default();
        let stderr = std::fs::read_to_string(&self.stderr_path).unwrap_or_default();
        assert!(
            !stdout.contains("panicked"),
            "server panicked (stdout):\n{stdout}"
        );
        assert!(
            !stderr.contains("panicked"),
            "server panicked (stderr):\n{stderr}"
        );
    }
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .expect("free port")
        .local_addr()
        .unwrap()
        .port()
}

fn temp_root(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "qexed_chat_e2e_{label}_{}_{nanos}",
        std::process::id()
    ))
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

fn wait_for_log(path: &Path, needle: &str, timeout: Duration) -> String {
    let deadline = Instant::now() + timeout;
    loop {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        if text.contains(needle) {
            return text;
        }
        if Instant::now() >= deadline {
            panic!("log did not contain `{needle}` within {timeout:?}:\n{text}");
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../")
        .canonicalize()
        .expect("workspace root")
}

fn native_lib_name(entry: &str) -> String {
    format!(
        "{}{}{}",
        std::env::consts::DLL_PREFIX,
        entry,
        std::env::consts::DLL_SUFFIX
    )
}

/// 定位隔离目录所需的 `qexed.lobby.acl.native` DLL（必要时在独立 target 编译）。
fn acl_native_lib() -> PathBuf {
    let file = native_lib_name("qexed_lobby_acl_native");
    let exe_dir = Path::new(env!("CARGO_BIN_EXE_qexed_server"))
        .parent()
        .expect("exe dir");
    let workspace_debug = workspace_root().join("target").join("debug");
    for dir in [exe_dir, workspace_debug.as_path()] {
        let candidate = dir.join(&file);
        if candidate.is_file() {
            return candidate;
        }
    }
    let status = Command::new("cargo")
        .args([
            "build",
            "--offline",
            "--locked",
            "--target-dir",
            exe_dir
                .parent()
                .expect("target dir")
                .to_str()
                .expect("utf8 target dir"),
            "--manifest-path",
        ])
        .arg(workspace_root().join("plugins/lobby-acl-native/Cargo.toml"))
        .status()
        .expect("build lobby-acl-native dll");
    assert!(status.success(), "failed to build lobby-acl-native");
    for dir in [exe_dir, workspace_debug.as_path()] {
        let candidate = dir.join(&file);
        if candidate.is_file() {
            return candidate;
        }
    }
    panic!("compiled native DLL missing: {file}");
}

fn install_acl_native(root: &Path) {
    let src = workspace_root().join("plugins/lobby-acl-native");
    let dir = root.join("plugins").join("qexed.lobby.acl.native");
    std::fs::create_dir_all(dir.join("config")).unwrap();
    std::fs::copy(src.join("plugin.toml"), dir.join("plugin.toml")).unwrap();
    std::fs::copy(
        acl_native_lib(),
        dir.join(native_lib_name("qexed_lobby_acl_native")),
    )
    .unwrap();
    std::fs::copy(
        src.join("config").join("permissions.toml"),
        dir.join("config").join("permissions.toml"),
    )
    .unwrap();
    // 本用例验证默认聊天格式经 ExternalEvent::Chat 到达外部桥并按限速短路，
    // 因此注入与核心/Paper 默认一致的 `<name> text` 格式（仓库示例 chat.toml 的
    // `[%player_group%]` 额外插入 `[default]` 组标签），保留 5 条 / 5s 限速哨兵。
    std::fs::write(
        dir.join("config").join("chat.toml"),
        concat!(
            "enable = true\n",
            "format = \"<%player_name%> %message%\"\n",
            "max_message_length = 256\n",
            "[rate_limit]\n",
            "enable = true\n",
            "max_messages = 5\n",
            "window_ms = 5000\n",
        ),
    )
    .unwrap();
}

fn start_server(
    label: &str,
    chat_config: Option<&str>,
    event_service: Option<&str>,
) -> (TestServer, u16) {
    let root = temp_root(label);
    std::fs::create_dir_all(&root).unwrap();
    let port = free_port();
    std::fs::write(
        root.join("server.properties"),
        format!(
            "server-ip=127.0.0.1\nserver-port={port}\nonline-mode=false\nmax-players=20\nnetwork-compression-threshold=-1\nenable-rcon=false\n"
        ),
    )
    .unwrap();
    if let Some(config) = chat_config {
        let dir = root.join("plugins").join("qexed.chat").join("config");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("chat.toml"), config).unwrap();
    }
    if event_service.is_some() {
        install_acl_native(&root);
    }

    let stdout_path = root.join("server.out.log");
    let stderr_path = root.join("server.err.log");
    let stdout = std::fs::File::create(&stdout_path).unwrap();
    let stderr = std::fs::File::create(&stderr_path).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_qexed_server"));
    command
        .current_dir(&root)
        .env("QEXED_ROOT", &root)
        .env("QEXED_CONFIG_ROOT", &root)
        .env("QEXED_PLUGINS_DIR", root.join("plugins"))
        .env("QEXED_BIND", format!("127.0.0.1:{port}"))
        .env("QEXED_COMPRESSION_THRESHOLD", "-1")
        .env("QEXED_PLAY_VIEW_RADIUS", "0")
        .env_remove("QEXED_PLAY_EVENT_SERVICE")
        .env_remove("QEXED_PLAY_EVENT_SERVICES")
        .stdin(Stdio::piped())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr));
    if let Some(service) = event_service {
        command.env("QEXED_PLAY_EVENT_SERVICE", service);
    }
    let mut child = command.spawn().expect("spawn qexed_server");
    let stdin = child.stdin.take();
    let server = TestServer {
        child,
        stdin,
        root,
        stdout_path,
        stderr_path,
    };
    assert!(
        wait_for_port(port, Duration::from_secs(30)),
        "server did not bind {port}; stderr:\n{}",
        std::fs::read_to_string(&server.stderr_path).unwrap_or_default()
    );
    let log = wait_for_log(&server.stdout_path, "Done (", Duration::from_secs(40));
    // 内建 21 个；event_service 启用时额外 1 个（+4：perf.report / permission /
    // code_of_conduct / language）。
    assert!(
        log.contains("plugins: discovered=21 enabled=21 failed=0")
            || (event_service.is_some()
                && log.contains("plugins: discovered=22 enabled=22 failed=0")),
        "unexpected plugin load report: {log}"
    );
    assert!(
        !log.contains("qexed_server plugin error"),
        "plugin error: {log}"
    );
    (server, port)
}

fn login_client(port: u16, username: &str) -> Client779 {
    let mut client = Client779::connect(port, username);
    // 排空入服基线帧，避免与聊天帧计数混淆。
    let _ = client.collect_until_quiet(Duration::from_millis(120), Duration::from_millis(250));
    client
}

fn assert_single_chat(client: &mut Client779, message: &str, expected: &str) {
    client.send_frame(&chat_payload(message));
    let frames = client.collect_until_quiet(Duration::from_millis(160), Duration::from_millis(600));
    let chats = system_chats(&frames);
    assert_eq!(
        chats.len(),
        1,
        "expected exactly 1 PACKET_SYSTEM_CHAT for `{message}`, got {chats:?}"
    );
    assert_eq!(chats[0].0, expected);
    assert!(!chats[0].1, "system chat overlay must be false");
}

fn assert_no_chat(client: &mut Client779, message: &str) {
    client.send_frame(&chat_payload(message));
    let frames = client.collect_until_quiet(Duration::from_millis(140), Duration::from_millis(450));
    let chats = system_chats(&frames);
    assert!(
        chats.is_empty(),
        "expected no PACKET_SYSTEM_CHAT for `{message}`, got {chats:?}"
    );
}

/// 断言拒绝路径：只向发信人返回一条本地化拒绝提示帧，绝不广播聊天内容。
///
/// 修改原因：多语言服务接入后 `qexed_chat::default_chat_hook_with_language` 的
/// 拒绝路径返回本地化提示，旧静默丢弃预期过期；新行为由
/// `qexed_chat/tests/language.rs` 覆盖。此处精确断言提示文本，并显式校验
/// 超长/限速消息不会以 `<name> text` 或 `[name] text` 形式广播。
fn assert_rejected_chat(client: &mut Client779, sender: &str, message: &str, notice: &str) {
    client.send_frame(&chat_payload(message));
    let frames = client.collect_until_quiet(Duration::from_millis(140), Duration::from_millis(450));
    let chats = system_chats(&frames);
    assert_eq!(
        chats,
        vec![(notice.to_string(), false)],
        "expected exactly one localized rejection notice for `{message}`, got {chats:?}"
    );
    assert!(
        !chats.iter().any(|(text, _)| {
            text.contains(&format!("<{sender}>"))
                || text.contains(&format!("[{sender}]"))
                || text.contains(message)
        }),
        "rejected message `{message}` must never be broadcast as chat content: {chats:?}"
    );
}

/// 断言旁观者未收到被拒绝消息的广播帧。
fn assert_observer_silent(client: &mut Client779, message: &str) {
    let chats = system_chats(
        &client.collect_until_quiet(Duration::from_millis(140), Duration::from_millis(450)),
    );
    assert!(
        chats.is_empty(),
        "rejected message `{message}` must never reach other players, got {chats:?}"
    );
}

// ─────────────────────────── 真实进程 E2E 用例 ───────────────────────────

#[test]
fn real_server_default_chat_broadcasts_exactly_one_frame_and_handles_edge_cases() {
    let (mut server, port) = start_server("default", None, None);
    let mut alice = login_client(port, "ChatAlice");

    assert_single_chat(&mut alice, "  hello world  ", "<ChatAlice> hello world");

    // 空消息、全空白、超过 256 字符按默认策略丢弃（不 panic、不广播、不双发）。
    assert_no_chat(&mut alice, "");
    assert_no_chat(&mut alice, "   ");
    assert_no_chat(&mut alice, &"x".repeat(257));

    let max_len = "y".repeat(256);
    assert_single_chat(&mut alice, &max_len, &format!("<ChatAlice> {max_len}"));

    // 畸形聊天帧（截断字符串）安全忽略，连接仍存活。
    alice.send_frame(&[0x09, 0x05, b'a', b'b', b'c']);
    let frames = alice.collect_until_quiet(Duration::from_millis(140), Duration::from_millis(400));
    assert!(
        system_chats(&frames).is_empty(),
        "malformed chat must not broadcast"
    );
    assert_single_chat(&mut alice, "still alive", "<ChatAlice> still alive");

    alice.stream.shutdown(std::net::Shutdown::Both).ok();
    server.stop_cleanly();
    let _ = std::fs::remove_dir_all(&server.root);
}

#[test]
fn real_server_default_chat_reaches_other_player_exactly_once() {
    let (mut server, port) = start_server("broadcast", None, None);
    let mut alice = login_client(port, "ChatAlice");
    let mut bob = login_client(port, "ChatBob");

    alice.send_frame(&chat_payload("hello bob"));
    let alice_chats = system_chats(
        &alice.collect_until_quiet(Duration::from_millis(160), Duration::from_millis(600)),
    );
    let bob_chats = system_chats(
        &bob.collect_until_quiet(Duration::from_millis(160), Duration::from_millis(600)),
    );
    assert_eq!(
        alice_chats,
        vec![("<ChatAlice> hello bob".to_string(), false)]
    );
    assert_eq!(
        bob_chats,
        vec![("<ChatAlice> hello bob".to_string(), false)]
    );

    alice.stream.shutdown(std::net::Shutdown::Both).ok();
    bob.stream.shutdown(std::net::Shutdown::Both).ok();
    server.stop_cleanly();
    let _ = std::fs::remove_dir_all(&server.root);
}

#[test]
fn real_server_plugin_config_read_applies_format_and_rate_limit() {
    // 启动时核心 `manager.rs:323` → `publish_plugin_configs("qexed.chat")` 读取该文件
    // 并经 `PluginConfigRead` 热更新 `QexedChatPlugin` 的共享配置句柄。
    let config = r#"
format = "[{name}] {message}"
max_length = 8
rate_limit_per_10s = 2
sign_policy = "allow_unsigned"
"#;
    let (mut server, port) = start_server("config", Some(config), None);
    let mut alice = login_client(port, "ChatCfg");
    let mut bob = login_client(port, "ChatCfgBob");

    assert_single_chat(&mut alice, "hello", "[ChatCfg] hello");
    assert_eq!(
        system_chats(
            &bob.collect_until_quiet(Duration::from_millis(160), Duration::from_millis(600))
        ),
        vec![("[ChatCfg] hello".to_string(), false)]
    );

    // 超长消息被 max_length 门禁拒绝，不消耗限速窗口。
    // 修改原因：多语言服务接入后拒绝路径返回本地化提示，旧静默丢弃预期过期；
    // 新行为由 qexed_chat/tests/language.rs 覆盖。
    // 提示仅回给发信人，超长内容绝不广播为 `[ChatCfg] 123456789`，旁观者收不到任何帧。
    assert_rejected_chat(
        &mut alice,
        "ChatCfg",
        "123456789",
        "Chat message is too long (max 8 characters)",
    );
    assert_observer_silent(&mut bob, "123456789");

    assert_single_chat(&mut alice, "world", "[ChatCfg] world");
    assert_eq!(
        system_chats(
            &bob.collect_until_quiet(Duration::from_millis(160), Duration::from_millis(600))
        ),
        vec![("[ChatCfg] world".to_string(), false)]
    );
    // 10 秒内第 3 条被 rate_limit_per_10s 拒绝：同样仅回本地化限速提示，不广播给旁观者。
    assert_rejected_chat(
        &mut alice,
        "ChatCfg",
        "again",
        "You are sending messages too quickly (max 2 per 10 seconds)",
    );
    assert_observer_silent(&mut bob, "again");

    alice.stream.shutdown(std::net::Shutdown::Both).ok();
    bob.stream.shutdown(std::net::Shutdown::Both).ok();
    server.stop_cleanly();
    let _ = std::fs::remove_dir_all(&server.root);
}

#[test]
fn real_server_default_chat_reaches_external_bridge_without_short_circuit() {
    // 默认 `qexed.chat` 配置（不写 chat.toml），启用 `qexed.play.events` 服务。
    // 隔离目录中的 `qexed.lobby.acl.native` DLL 对 `ExternalEvent::Chat` 返回动作短路核心默认广播；
    // 测试注入的 ACL `chat.toml` 采用与核心默认一致的 `<%player_name%> %message%` 格式，
    // 并启用 5 条 / 5s 限流，超限返回空文本 SystemMessage 哨兵。
    // 前 5 条与默认广播文案相同；第 6 条若被 ACL 限速哨兵替换为空文本，
    // 即证明 ExternalEvent::Chat 确实穿过 `qexed.chat` 默认 hook 到达外部桥（无该桥时第 6 条会照常广播）。
    let (mut server, port) = start_server("bridge", None, Some("qexed.lobby.acl.native"));
    let log = std::fs::read_to_string(&server.stdout_path).unwrap_or_default();
    assert!(
        log.contains("qexed_server external event bridge active"),
        "external event bridge must be active: {log}"
    );

    let mut bridge_player = login_client(port, "ChatBridge");
    for index in 1..=5 {
        assert_single_chat(
            &mut bridge_player,
            &format!("bridge probe {index}"),
            &format!("<ChatBridge> bridge probe {index}"),
        );
    }
    // ACL 外部桥限速哨兵：空文本 SystemMessage（而非 `<ChatBridge> bridge probe 6`）。
    assert_single_chat(&mut bridge_player, "bridge probe 6", "");

    bridge_player.stream.shutdown(std::net::Shutdown::Both).ok();
    server.stop_cleanly();
    let _ = std::fs::remove_dir_all(&server.root);
}

// ─────────────────────────── 进程内配置事件与短路契约 ───────────────────────────

/// 记录 `ExternalEvent::Chat` 是否到达外部桥的最小 `RemoteService`。
struct RecordingBridge {
    seen: Arc<Mutex<Vec<serde_json::Value>>>,
}

impl RemoteService for RecordingBridge {
    fn call(&self, method: &str, payload: &[u8]) -> Result<Vec<u8>, String> {
        assert_eq!(method, "dispatch");
        let batch: serde_json::Value =
            serde_json::from_slice(payload).map_err(|err| err.to_string())?;
        if let Some(events) = batch.get("events").and_then(|v| v.as_array()) {
            self.seen
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .extend(events.clone());
        }
        serde_json::to_vec(&serde_json::json!({ "actions": [] })).map_err(|err| err.to_string())
    }
}

fn chat_frames(frames: &[(&'static str, Vec<u8>)]) -> Vec<String> {
    frames
        .iter()
        .filter(|(name, _)| *name == PACKET_SYSTEM_CHAT)
        .filter_map(|(_, payload)| {
            decode_system_chat(payload).map(|(text, overlay)| {
                assert!(!overlay, "system chat overlay must be false");
                text
            })
        })
        .collect()
}

fn chat_frame_bytes(message: &str) -> bytes::BytesMut {
    let mut body = Vec::new();
    write_string(&mut body, message);
    let mut frame = Vec::new();
    write_varint(&mut frame, SERVERBOUND_CHAT);
    frame.extend_from_slice(&body);
    bytes::BytesMut::from(&frame[..])
}

/// 显式调用核心 `publish_plugin_configs("qexed.chat")` 验证 `PluginConfigRead` 链路，
/// 并断言默认路径不短路 `ExternalEvent::Chat`、自定义 `format` 路径短路外部事件的契约。
#[test]
fn plugin_config_read_and_external_chat_short_circuit_contract() {
    const SERVICE: &str = "test.chat.recording.bridge";
    let root = temp_root("contract");
    let config_dir = root.join("plugins").join("qexed.chat").join("config");
    std::fs::create_dir_all(&config_dir).unwrap();

    let loader = StaticLoader::new();
    loader
        .register_builtin(QexedChatPlugin::manifest(), || {
            Box::new(QexedChatPlugin::new())
        })
        .expect("valid chat manifest");
    let mut manager = PluginManager::new(&root);
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&root.join("plugins")).clone();
    assert!(
        report.is_enabled(QexedChatPlugin::ID),
        "{:?}",
        report.failures
    );

    let world = PlayWorld::with_view_radius(CoreSdk::default(), 0);
    let alice = Uuid::from_u128(0x5101);
    world.spawn_frames_for(&alice, "Alice");
    let registry = manager.hooks();
    registry.bind_play_world(world.clone());
    assert_eq!(
        world.chat_hook_count(),
        1,
        "default chat hook must be bound"
    );

    let seen = Arc::new(Mutex::new(Vec::new()));
    manager
        .core()
        .register_remote_service(
            &PluginId::new("test.chat.recording.plugin"),
            SERVICE,
            Arc::new(RecordingBridge { seen: seen.clone() }),
        )
        .expect("register recording bridge");
    assert!(
        external_bridge::install(manager.core(), Some(SERVICE)),
        "recording bridge must install"
    );

    // 1) 默认配置（无 chat.toml）：hook 返回 SignDecision(AllowUnsigned)，不短路 ExternalEvent::Chat。
    manager.config_host().publish_plugin_configs("qexed.chat");
    assert!(manager.config_host().cached("qexed.chat", "chat").is_some());
    assert_eq!(
        chat_frames(&world.handle_inbound_for(&alice, &chat_frame_bytes("default hello"))),
        vec!["<Alice> default hello"]
    );
    assert_eq!(seen.lock().unwrap_or_else(|e| e.into_inner()).len(), 1);
    assert!(
        seen.lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .any(|event| event.get("Chat").is_some()),
        "ExternalEvent::Chat must reach bridge under default config"
    );

    // 2) 核心 publish_plugin_configs 读取自定义 format / rate_limit / sign_policy：
    //    自定义 format 使 hook 返回 ChatOutcome::ReplyFrames，短路 ExternalEvent::Chat。
    std::fs::write(
        config_dir.join("chat.toml"),
        r#"
format = "[{name}] {message}"
max_length = 16
rate_limit_per_10s = 1
sign_policy = "allow_unsigned"
"#,
    )
    .unwrap();
    manager.config_host().publish_plugin_configs("qexed.chat");
    let cached = manager
        .config_host()
        .cached("qexed.chat", "chat")
        .flatten()
        .expect("normalized JSON cached");
    let parsed: serde_json::Value = serde_json::from_str(&cached).unwrap();
    assert_eq!(parsed["format"], "[{name}] {message}");
    assert_eq!(parsed["rate_limit_per_10s"], 1);
    assert_eq!(parsed["sign_policy"], "allow_unsigned");

    seen.lock().unwrap_or_else(|e| e.into_inner()).clear();
    assert_eq!(
        chat_frames(&world.handle_inbound_for(&alice, &chat_frame_bytes("custom hello"))),
        vec!["[Alice] custom hello"]
    );
    assert!(
        seen.lock().unwrap_or_else(|e| e.into_inner()).is_empty(),
        "custom format ReplyFrames must short-circuit ExternalEvent::Chat"
    );
    // 限流与长度门禁在自定义 format 下同样生效。
    assert!(
        chat_frames(&world.handle_inbound_for(&alice, &chat_frame_bytes("rate limited")))
            .is_empty()
    );
    assert!(
        chat_frames(&world.handle_inbound_for(&alice, &chat_frame_bytes("12345678901234567")))
            .is_empty()
    );

    // 3) 显式校验 hook 在自定义 format 下产出 ReplyFrames，默认 format 下产出 SignDecision(AllowUnsigned)。
    let default_ctx_config = Arc::new(std::sync::RwLock::new(qexed_chat::ChatConfig::default()));
    let limiter = Arc::new(Mutex::new(qexed_chat::ChatRateLimiter::default()));
    let default_hook = qexed_chat::default_chat_hook(default_ctx_config, limiter);
    let ctx = ChatContext {
        uuid: &alice,
        name: "Alice",
        message: "probe",
        signed: None,
        dimension: "minecraft:overworld",
        world: &world,
    };
    assert!(matches!(
        default_hook(&ctx),
        ChatOutcome::SignDecision(SignPolicy::AllowUnsigned)
    ));

    external_bridge::uninstall();
    assert!(
        manager.shutdown().is_empty(),
        "plugin shutdown must not report errors"
    );
    assert_eq!(world.chat_hook_count(), 0);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn core_system_chat_codec_matches_expected_wire_shape() {
    let payload = system_chat_payload("<Alice> hello", false);
    assert_eq!(
        decode_system_chat(&payload),
        Some(("<Alice> hello".to_string(), false))
    );
    assert_eq!(payload.last(), Some(&0));
    let overlay = system_chat_payload("hint", true);
    assert_eq!(
        decode_system_chat(&overlay),
        Some(("hint".to_string(), true))
    );
}
