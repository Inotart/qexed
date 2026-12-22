//! 流程协议包（status / login / configuration disconnect）在全版本轴
//! （1.7.2 / 协议 4 .. 26.4.1 / 协议 779）上的 exact-bytes 编解码测试。
//!
//! 字段布局依据：
//! - 1.7.2..26.1.2（协议 4..775）：minecraft-data `md_<ver>_protocol.json`（与 `tools/gen_packets.py` 一致）；
//! - 26.2..26.4.1（协议 776..779）：minecraft-data 无字段；按 ViaVersion 26.x 协议代码 + NeoForge 26.x javadoc 推导：
//!   - 776：`login_finished` 尾加 `session_id: UUID`；
//!   - 778：`key` clientbound 改为 `{salt: i64, server_name: String, public_key: ByteArray, should_authenticate: bool}`，
//!     `key` serverbound 改为 `{client_key: ByteArray, signature: [u8; 32]}`；`setup_compression` 沿用 `threshold: VarInt`；
//!     新增 `apply_options { options: u8 }` 与空包 `options_applied`；`login_finished` 尾再加 `options: u8`。
//!   这些 776+ 布局是推导结论，**未经官方包格式抓包验证**。

use std::collections::HashMap;
use std::sync::Arc;

use bytes::{Bytes, BytesMut};
use qexed_nbt::Tag;
use qexed_packet::net_types::{AnyNbt, ByteArray, Either, GameProfile, ProfileProperty, VarInt};
use qexed_packet::{Packet, PacketCodec, PacketReader, PacketWriter};
use qexed_protocol::net_extra::{ChatSignature, LegacySignature, LegacyVerifyToken, ShortByteArray};
use uuid::Uuid;

fn encode<T: PacketCodec>(value: &T) -> Vec<u8> {
    let mut buf = BytesMut::new();
    let mut writer = PacketWriter::new(&mut buf);
    writer.serialize(value).unwrap();
    buf.to_vec()
}

fn decode<T: PacketCodec>(bytes: &[u8]) -> T {
    let mut cursor = Bytes::copy_from_slice(bytes);
    let mut reader = PacketReader::new(&mut cursor);
    let value = reader.deserialize().unwrap();
    assert_eq!(
        bytes::Buf::remaining(&cursor),
        0,
        "decoder must consume all bytes"
    );
    value
}

fn assert_packet<T: Packet>() {}

fn text_component(text: &str) -> AnyNbt {
    let mut map = HashMap::new();
    map.insert("text".to_string(), Tag::String(Arc::from(text)));
    Tag::Compound(Arc::new(map))
}

fn sample_uuid() -> Uuid {
    let mut bytes = [0u8; 16];
    for (i, b) in bytes.iter_mut().enumerate() {
        *b = i as u8;
    }
    Uuid::from_bytes(bytes)
}

fn sample_profile() -> GameProfile {
    GameProfile {
        uuid: sample_uuid(),
        username: "Alex".to_string(),
        properties: vec![
            ProfileProperty {
                name: "textures".to_string(),
                value: "abc".to_string(),
                signature: Some("sig".to_string()),
            },
            ProfileProperty {
                name: "x".to_string(),
                value: "y".to_string(),
                signature: None,
            },
        ],
    }
}

/// `GameProfile` 的 wire 字节：uuid(16) + username + varint 计数的 properties。
fn profile_bytes(profile: &GameProfile) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(profile.uuid.as_bytes());
    out.push(profile.username.len() as u8);
    out.extend_from_slice(profile.username.as_bytes());
    out.push(profile.properties.len() as u8);
    for p in &profile.properties {
        out.push(p.name.len() as u8);
        out.extend_from_slice(p.name.as_bytes());
        out.push(p.value.len() as u8);
        out.extend_from_slice(p.value.as_bytes());
        match &p.signature {
            Some(sig) => {
                out.push(0x01);
                out.push(sig.len() as u8);
                out.extend_from_slice(sig.as_bytes());
            }
            None => out.push(0x00),
        }
    }
    out
}

// ─────────────────────────── Status ───────────────────────────

#[test]
fn status_request_is_empty_for_all_representative_versions() {
    use qexed_protocol::packets::status_request::{
        StatusRequest1_20_2StatusServerbound, StatusRequest1_21_1StatusServerbound,
        StatusRequest1_7_2StatusServerbound, StatusRequest1_8_0StatusServerbound,
        StatusRequest1_12_2StatusServerbound, StatusRequest26_1_2StatusServerbound,
        StatusRequest26_3_0StatusServerbound, StatusRequest26_4_0StatusServerbound,
        StatusRequest26_4_1StatusServerbound,
    };

    let _ = decode::<StatusRequest1_7_2StatusServerbound>(&[]);
    let _ = decode::<StatusRequest1_8_0StatusServerbound>(&[]);
    let _ = decode::<StatusRequest1_12_2StatusServerbound>(&[]);
    let _ = decode::<StatusRequest1_20_2StatusServerbound>(&[]);
    let _ = decode::<StatusRequest1_21_1StatusServerbound>(&[]);
    let _ = decode::<StatusRequest26_1_2StatusServerbound>(&[]);
    let _ = decode::<StatusRequest26_3_0StatusServerbound>(&[]);
    let _ = decode::<StatusRequest26_4_0StatusServerbound>(&[]);
    let _ = decode::<StatusRequest26_4_1StatusServerbound>(&[]);

    assert_eq!(encode(&StatusRequest1_7_2StatusServerbound {}), Vec::<u8>::new());
    assert_eq!(encode(&StatusRequest1_20_2StatusServerbound {}), Vec::<u8>::new());
    assert_eq!(encode(&StatusRequest26_4_1StatusServerbound {}), Vec::<u8>::new());
}

#[test]
fn ping_request_and_pong_response_are_i64_big_endian() {
    use qexed_protocol::packets::ping_request::{
        PingRequest1_20_2PlayServerbound, PingRequest1_20_2StatusServerbound,
        PingRequest1_7_2StatusServerbound, PingRequest26_3_0StatusServerbound,
        PingRequest26_4_1StatusServerbound,
    };
    use qexed_protocol::packets::pong_response::{
        PongResponse1_20_2PlayClientbound, PongResponse1_20_2StatusClientbound,
        PongResponse1_7_2StatusClientbound, PongResponse26_1_2StatusClientbound,
        PongResponse26_4_0StatusClientbound, PongResponse26_4_1StatusClientbound,
    };

    let expected = vec![0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08];

    // Status：1.7.2 与 1.20.2 都是 `time: i64`。
    let ping_old = PingRequest1_7_2StatusServerbound { time: 0x0102_0304_0506_0708 };
    assert_eq!(encode(&ping_old), expected);
    let decoded: PingRequest1_7_2StatusServerbound = decode(&expected);
    assert_eq!(decoded.time, 0x0102_0304_0506_0708);

    let ping764 = PingRequest1_20_2StatusServerbound {
        time: 0x0102_0304_0506_0708,
    };
    assert_eq!(encode(&ping764), expected);
    let decoded: PingRequest1_20_2StatusServerbound = decode(&expected);
    assert_eq!(decoded.time, 0x0102_0304_0506_0708);

    let ping777 = PingRequest26_3_0StatusServerbound { time: 0x0102_0304_0506_0708 };
    assert_eq!(encode(&ping777), expected);
    let ping779 = PingRequest26_4_1StatusServerbound { time: 0x0102_0304_0506_0708 };
    assert_eq!(encode(&ping779), expected);

    // Play：`id: i64`（1.20.2+），与 status 的 `time` 同名不同名、同为 i64。
    let ping_play = PingRequest1_20_2PlayServerbound { id: -2 };
    assert_eq!(
        encode(&ping_play),
        vec![0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xfe]
    );
    let decoded: PingRequest1_20_2PlayServerbound =
        decode(&[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xfe]);
    assert_eq!(decoded.id, -2);

    let pong_old = PongResponse1_7_2StatusClientbound { time: -2 };
    assert_eq!(
        encode(&pong_old),
        vec![0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xfe]
    );
    let pong779 = PongResponse26_4_1StatusClientbound { time: -2 };
    assert_eq!(encode(&pong779), vec![0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xfe]);
    let decoded: PongResponse26_4_1StatusClientbound =
        decode(&[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xfe]);
    assert_eq!(decoded.time, -2);

    let pong_play = PongResponse1_20_2PlayClientbound { id: 1 };
    let decoded: PongResponse1_20_2PlayClientbound = decode(&encode(&pong_play));
    assert_eq!(decoded.id, 1);

    let _ = encode(&PongResponse1_20_2StatusClientbound { time: 1 });
    let _ = encode(&PongResponse26_1_2StatusClientbound { time: 1 });
    let _ = encode(&PongResponse26_4_0StatusClientbound { time: 1 });
}

// ─────────────────────────── Login: hello ───────────────────────────

#[test]
fn hello_serverbound_old_layouts_1_7_to_1_18() {
    use qexed_protocol::packets::hello::{
        Hello1_19_0LoginServerbound, Hello1_19_2LoginServerbound, Hello1_19_3LoginServerbound,
        Hello1_20_1LoginServerbound, Hello1_7_2LoginServerbound,
    };

    // 1.7.x：仅 username。
    let expected_old = {
        let mut v = vec![0x05];
        v.extend_from_slice(b"Steve");
        v
    };
    let p172 = Hello1_7_2LoginServerbound { username: "Steve".to_string() };
    assert_eq!(encode(&p172), expected_old);
    let decoded: Hello1_7_2LoginServerbound = decode(&expected_old);
    assert_eq!(decoded.username, "Steve");

    // 1.19 / 1.19.2：username + option<{timestamp, publicKey, signature}>。
    let mut expected_119 = expected_old.clone();
    expected_119.push(0x01); // signature = Some
    expected_119.extend_from_slice(&0x0102_0304_0506_0708_i64.to_be_bytes());
    expected_119.extend_from_slice(&[0x03, 1, 2, 3]); // publicKey
    expected_119.extend_from_slice(&[0x02, 4, 5]); // signature bytes
    let sig = ChatSignature {
        timestamp: 0x0102_0304_0506_0708,
        public_key: ByteArray(vec![1, 2, 3]),
        signature: ByteArray(vec![4, 5]),
    };
    let p119 = Hello1_19_0LoginServerbound {
        username: "Steve".to_string(),
        signature: Some(sig),
    };
    assert_eq!(encode(&p119), expected_119);
    let decoded: Hello1_19_0LoginServerbound = decode(&expected_119);
    assert_eq!(decoded.username, "Steve");
    let decoded_sig = decoded.signature.expect("signature present");
    assert_eq!(decoded_sig.timestamp, 0x0102_0304_0506_0708);
    assert_eq!(decoded_sig.public_key, ByteArray(vec![1, 2, 3]));
    assert_eq!(decoded_sig.signature, ByteArray(vec![4, 5]));

    // 1.19.2：username + signature(None) + playerUUID Option。
    let uuid = sample_uuid();
    let mut expected_1192 = expected_old.clone();
    expected_1192.push(0x00); // signature = None
    expected_1192.push(0x01); // player_uuid_opt = Some
    expected_1192.extend_from_slice(uuid.as_bytes());
    let p1192 = Hello1_19_2LoginServerbound {
        username: "Steve".to_string(),
        signature: None,
        player_uuid_opt: Some(uuid),
    };
    assert_eq!(encode(&p1192), expected_1192);
    let decoded: Hello1_19_2LoginServerbound = decode(&expected_1192);
    assert_eq!(decoded.player_uuid_opt, Some(uuid));
    assert!(decoded.signature.is_none());

    // 1.19.3..1.20.1：username + playerUUID Option。
    let mut expected_1193 = expected_old.clone();
    expected_1193.push(0x01);
    expected_1193.extend_from_slice(uuid.as_bytes());
    assert_eq!(
        encode(&Hello1_19_3LoginServerbound {
            username: "Steve".to_string(),
            player_uuid_opt: Some(uuid),
        }),
        expected_1193
    );
    let mut expected_none = expected_old.clone();
    expected_none.push(0x00);
    let decoded: Hello1_20_1LoginServerbound = decode(&expected_none);
    assert_eq!(decoded.username, "Steve");
    assert_eq!(decoded.player_uuid_opt, None);
}

#[test]
fn hello_serverbound_exact_bytes_764_to_779() {
    use qexed_protocol::packets::hello::{
        Hello1_20_2LoginServerbound, Hello1_21_0LoginServerbound, Hello1_21_1LoginServerbound,
        Hello26_1_2LoginServerbound, Hello26_3_0LoginServerbound, Hello26_4_0LoginServerbound,
        Hello26_4_1LoginServerbound,
    };

    let uuid = sample_uuid();
    let mut expected = vec![0x05];
    expected.extend_from_slice(b"Steve");
    expected.extend_from_slice(uuid.as_bytes());

    let p764 = Hello1_20_2LoginServerbound {
        username: "Steve".to_string(),
        player_uuid: uuid,
    };
    assert_eq!(encode(&p764), expected);
    let decoded: Hello1_20_2LoginServerbound = decode(&expected);
    assert_eq!(decoded.username, "Steve");
    assert_eq!(decoded.player_uuid, uuid);

    // 767 / 775 / 777 / 778 / 779 的 serverbound hello 同形。
    for bytes in [
        encode(&Hello1_21_0LoginServerbound { username: "Steve".into(), player_uuid: uuid }),
        encode(&Hello1_21_1LoginServerbound { username: "Steve".into(), player_uuid: uuid }),
        encode(&Hello26_1_2LoginServerbound { username: "Steve".into(), player_uuid: uuid }),
        encode(&Hello26_3_0LoginServerbound { username: "Steve".into(), player_uuid: uuid }),
        encode(&Hello26_4_0LoginServerbound { username: "Steve".into(), player_uuid: uuid }),
        encode(&Hello26_4_1LoginServerbound { username: "Steve".into(), player_uuid: uuid }),
    ] {
        assert_eq!(bytes, expected);
    }
}

#[test]
fn hello_clientbound_1_7_uses_short_prefixed_arrays() {
    use qexed_protocol::packets::hello::{
        Hello1_7_10LoginClientbound, Hello1_7_2LoginClientbound, Hello1_8_0LoginClientbound,
    };

    // 1.7：serverId "" + publicKey(i16 长度 2) + verifyToken(i16 长度 1)。
    let expected_short = vec![
        0x00, // serverId ""
        0x00, 0x02, 0xAA, 0xBB, // publicKey: i16 BE 长度 2 + 字节
        0x00, 0x01, 0x07, // verifyToken: i16 BE 长度 1 + 字节
    ];
    let p172 = Hello1_7_2LoginClientbound {
        server_id: String::new(),
        public_key_short: ShortByteArray(vec![0xAA, 0xBB]),
        verify_token_short: ShortByteArray(vec![0x07]),
    };
    assert_eq!(encode(&p172), expected_short);
    let decoded: Hello1_7_2LoginClientbound = decode(&expected_short);
    assert_eq!(decoded.server_id, "");
    assert_eq!(decoded.public_key_short, ShortByteArray(vec![0xAA, 0xBB]));
    assert_eq!(decoded.verify_token_short, ShortByteArray(vec![0x07]));
    assert_eq!(
        encode(&Hello1_7_10LoginClientbound {
            server_id: String::new(),
            public_key_short: ShortByteArray(vec![0xAA, 0xBB]),
            verify_token_short: ShortByteArray(vec![0x07]),
        }),
        expected_short
    );

    // 1.8 起改为 varint 计数的 ByteArray。
    let expected_varint = vec![0x00, 0x02, 0xAA, 0xBB, 0x01, 0x07];
    let p180 = Hello1_8_0LoginClientbound {
        server_id: String::new(),
        public_key: ByteArray(vec![0xAA, 0xBB]),
        verify_token: ByteArray(vec![0x07]),
    };
    assert_eq!(encode(&p180), expected_varint);
}

#[test]
fn hello_clientbound_without_should_authenticate_at_764_and_765() {
    use qexed_protocol::packets::hello::{
        Hello1_20_2LoginClientbound, Hello1_20_3LoginClientbound, Hello1_20_4LoginClientbound,
    };

    // serverId "" / publicKey [1,2,3] / verifyToken [4,5]
    let expected = vec![0x00, 0x03, 0x01, 0x02, 0x03, 0x02, 0x04, 0x05];

    let p764 = Hello1_20_2LoginClientbound {
        server_id: String::new(),
        public_key: ByteArray(vec![1, 2, 3]),
        verify_token: ByteArray(vec![4, 5]),
    };
    assert_eq!(encode(&p764), expected);
    let decoded: Hello1_20_2LoginClientbound = decode(&expected);
    assert_eq!(decoded.server_id, "");
    assert_eq!(decoded.public_key, ByteArray(vec![1, 2, 3]));
    assert_eq!(decoded.verify_token, ByteArray(vec![4, 5]));

    let p765 = Hello1_20_3LoginClientbound {
        server_id: String::new(),
        public_key: ByteArray(vec![1, 2, 3]),
        verify_token: ByteArray(vec![4, 5]),
    };
    assert_eq!(encode(&p765), expected);
    let p765b = Hello1_20_4LoginClientbound {
        server_id: String::new(),
        public_key: ByteArray(vec![1, 2, 3]),
        verify_token: ByteArray(vec![4, 5]),
    };
    assert_eq!(encode(&p765b), expected);
}

#[test]
fn hello_clientbound_has_should_authenticate_from_766_through_777() {
    use qexed_protocol::packets::hello::{
        Hello1_20_5LoginClientbound, Hello1_20_6LoginClientbound, Hello1_21_0LoginClientbound,
        Hello1_21_1LoginClientbound, Hello26_1_2LoginClientbound, Hello26_3_0LoginClientbound,
    };

    let mut expected = vec![0x00, 0x03, 0x01, 0x02, 0x03, 0x02, 0x04, 0x05, 0x01];

    let p766 = Hello1_20_5LoginClientbound {
        server_id: String::new(),
        public_key: ByteArray(vec![1, 2, 3]),
        verify_token: ByteArray(vec![4, 5]),
        should_authenticate: true,
    };
    assert_eq!(encode(&p766), expected);
    let decoded: Hello1_20_5LoginClientbound = decode(&expected);
    assert_eq!(decoded.server_id, "");
    assert_eq!(decoded.public_key, ByteArray(vec![1, 2, 3]));
    assert_eq!(decoded.verify_token, ByteArray(vec![4, 5]));
    assert!(decoded.should_authenticate);

    let same_fields = |should_authenticate: bool| {
        (
            String::new(),
            ByteArray(vec![1, 2, 3]),
            ByteArray(vec![4, 5]),
            should_authenticate,
        )
    };
    let (s, k, v, a) = same_fields(true);
    assert_eq!(
        encode(&Hello1_20_6LoginClientbound { server_id: s.clone(), public_key: k.clone(), verify_token: v.clone(), should_authenticate: a }),
        expected
    );
    assert_eq!(
        encode(&Hello1_21_0LoginClientbound { server_id: s.clone(), public_key: k.clone(), verify_token: v.clone(), should_authenticate: a }),
        expected
    );
    assert_eq!(
        encode(&Hello1_21_1LoginClientbound { server_id: s.clone(), public_key: k.clone(), verify_token: v.clone(), should_authenticate: a }),
        expected
    );

    // should_authenticate = false → 末尾 0x00
    expected[8] = 0x00;
    let p775 = Hello26_1_2LoginClientbound {
        server_id: String::new(),
        public_key: ByteArray(vec![1, 2, 3]),
        verify_token: ByteArray(vec![4, 5]),
        should_authenticate: false,
    };
    assert_eq!(encode(&p775), expected);
    let p777 = Hello26_3_0LoginClientbound {
        server_id: String::new(),
        public_key: ByteArray(vec![1, 2, 3]),
        verify_token: ByteArray(vec![4, 5]),
        should_authenticate: false,
    };
    assert_eq!(encode(&p777), expected);
    let decoded: Hello26_3_0LoginClientbound = decode(&expected);
    assert!(!decoded.should_authenticate);
}

#[test]
fn hello_layout_disappears_at_778_and_compression_renames() {
    use qexed_protocol::packets::hello::hello_layout;
    use qexed_protocol::packets::key::key_layout;
    use qexed_protocol::packets::login_compression::login_compression_layout;
    use qexed_protocol::packets::setup_compression::setup_compression_layout;

    assert!(hello_layout("1.7.2", "login", "clientbound").is_some());
    assert!(hello_layout("1.20.2", "login", "clientbound").is_some());
    assert!(hello_layout("26.3.0", "login", "clientbound").is_some());
    // 26.4(778) / 26.4.1(779)：login clientbound hello 改名为 key，不存在。
    assert!(hello_layout("26.4.0", "login", "clientbound").is_none());
    assert!(hello_layout("26.4.1", "login", "clientbound").is_none());
    // hello serverbound 仍存在（1.7.2 起全版本）。
    assert!(hello_layout("1.7.2", "login", "serverbound").is_some());
    assert!(hello_layout("26.4.1", "login", "serverbound").is_some());

    // key clientbound 仅在 26.4+ 存在；serverbound 从 1.7.2 起存在。
    assert!(key_layout("26.3.0", "login", "clientbound").is_none());
    assert!(key_layout("26.4.0", "login", "clientbound").is_some());
    assert!(key_layout("26.4.1", "login", "clientbound").is_some());
    assert!(key_layout("1.7.2", "login", "serverbound").is_some());
    assert!(key_layout("1.20.2", "login", "serverbound").is_some());

    // login_compression 1.8..26.3；setup_compression 仅 26.4+。
    assert!(login_compression_layout("1.7.2", "login", "clientbound").is_none());
    assert!(login_compression_layout("1.8.0", "login", "clientbound").is_some());
    assert!(login_compression_layout("1.20.2", "login", "clientbound").is_some());
    assert!(login_compression_layout("26.3.0", "login", "clientbound").is_some());
    assert!(login_compression_layout("26.4.0", "login", "clientbound").is_none());
    assert!(setup_compression_layout("26.3.0", "login", "clientbound").is_none());
    assert!(setup_compression_layout("26.4.0", "login", "clientbound").is_some());
    assert!(setup_compression_layout("26.4.1", "login", "clientbound").is_some());
}

// ─────────────────────────── Login: key ───────────────────────────

#[test]
fn key_serverbound_1_7_uses_short_prefixed_arrays() {
    use qexed_protocol::packets::key::{Key1_7_10LoginServerbound, Key1_7_2LoginServerbound};

    // sharedSecret: i16 长度 4 + [0x11;4]；verifyToken: i16 长度 2 + [1,2]。
    let expected = vec![0x00, 0x04, 0x11, 0x11, 0x11, 0x11, 0x00, 0x02, 0x01, 0x02];
    let p = Key1_7_2LoginServerbound {
        shared_secret_short: ShortByteArray(vec![0x11; 4]),
        verify_token_short: ShortByteArray(vec![1, 2]),
    };
    assert_eq!(encode(&p), expected);
    let decoded: Key1_7_2LoginServerbound = decode(&expected);
    assert_eq!(decoded.shared_secret_short, ShortByteArray(vec![0x11; 4]));
    assert_eq!(decoded.verify_token_short, ShortByteArray(vec![1, 2]));
    assert_eq!(
        encode(&Key1_7_10LoginServerbound {
            shared_secret_short: ShortByteArray(vec![0x11; 4]),
            verify_token_short: ShortByteArray(vec![1, 2]),
        }),
        expected
    );
}

#[test]
fn key_serverbound_1_19_crypto_branch_is_either() {
    use qexed_protocol::packets::key::{Key1_19_0LoginServerbound, Key1_19_2LoginServerbound};

    // hasVerifyToken = true → Either::Left 写 bool(true) + verifyToken: ByteArray。
    let expected_left = vec![0x03, 1, 2, 3, 0x01, 0x02, 9, 8];
    let p_left = Key1_19_0LoginServerbound {
        shared_secret: ByteArray(vec![1, 2, 3]),
        crypto: Either::Left(LegacyVerifyToken { verify_token: ByteArray(vec![9, 8]) }),
    };
    assert_eq!(encode(&p_left), expected_left);
    let decoded: Key1_19_0LoginServerbound = decode(&expected_left);
    assert_eq!(decoded.shared_secret, ByteArray(vec![1, 2, 3]));
    assert_eq!(
        decoded.crypto,
        Either::Left(LegacyVerifyToken { verify_token: ByteArray(vec![9, 8]) })
    );

    // hasVerifyToken = false → salt: i64 + messageSignature: ByteArray。
    let expected_right = vec![
        0x03, 1, 2, 3, // sharedSecret
        0x00, // hasVerifyToken = false
        0, 0, 0, 0, 0, 0, 0, 5, // salt = 5
        0x01, 0x07, // messageSignature
    ];
    let p_right = Key1_19_2LoginServerbound {
        shared_secret: ByteArray(vec![1, 2, 3]),
        crypto: Either::Right(LegacySignature {
            salt: 5,
            message_signature: ByteArray(vec![0x07]),
        }),
    };
    assert_eq!(encode(&p_right), expected_right);
    let decoded: Key1_19_2LoginServerbound = decode(&expected_right);
    assert_eq!(
        decoded.crypto,
        Either::Right(LegacySignature { salt: 5, message_signature: ByteArray(vec![0x07]) })
    );
}

#[test]
fn key_serverbound_exact_bytes_764_to_777() {
    use qexed_protocol::packets::key::{
        Key1_20_2LoginServerbound, Key1_21_0LoginServerbound, Key26_1_2LoginServerbound,
        Key26_3_0LoginServerbound,
    };

    let mut expected = vec![0x10];
    expected.extend_from_slice(&[0x11; 16]);
    expected.extend_from_slice(&[0x04, 1, 2, 3, 4]);

    let make = || {
        (
            ByteArray(vec![0x11; 16]),
            ByteArray(vec![1, 2, 3, 4]),
        )
    };

    let (s, v) = make();
    let p764 = Key1_20_2LoginServerbound {
        shared_secret: s,
        verify_token: v,
    };
    assert_eq!(encode(&p764), expected);
    let decoded: Key1_20_2LoginServerbound = decode(&expected);
    assert_eq!(decoded.shared_secret, ByteArray(vec![0x11; 16]));
    assert_eq!(decoded.verify_token, ByteArray(vec![1, 2, 3, 4]));

    let (s, v) = make();
    assert_eq!(encode(&Key1_21_0LoginServerbound { shared_secret: s, verify_token: v }), expected);
    let (s, v) = make();
    assert_eq!(encode(&Key26_1_2LoginServerbound { shared_secret: s, verify_token: v }), expected);
    let (s, v) = make();
    assert_eq!(encode(&Key26_3_0LoginServerbound { shared_secret: s, verify_token: v }), expected);
}

#[test]
fn key_serverbound_26_4_is_new_key_exchange() {
    use qexed_protocol::packets::key::{Key26_4_0LoginServerbound, Key26_4_1LoginServerbound};

    // clientKey: ByteArray [9,9,9]；signature: [u8; 32]。
    let mut expected = vec![0x03, 9, 9, 9];
    expected.extend_from_slice(&[0x5A; 32]);

    let p778 = Key26_4_0LoginServerbound {
        client_key: ByteArray(vec![9, 9, 9]),
        signature: [0x5A; 32],
    };
    assert_eq!(encode(&p778), expected);
    let decoded: Key26_4_0LoginServerbound = decode(&expected);
    assert_eq!(decoded.client_key, ByteArray(vec![9, 9, 9]));
    assert_eq!(decoded.signature, [0x5A; 32]);

    let p779 = Key26_4_1LoginServerbound {
        client_key: ByteArray(vec![9, 9, 9]),
        signature: [0x5A; 32],
    };
    assert_eq!(encode(&p779), expected);
}

#[test]
fn key_clientbound_exact_bytes_at_778_and_779_uses_26_4_key_exchange() {
    use qexed_protocol::packets::key::{Key26_4_0LoginClientbound, Key26_4_1LoginClientbound};

    // 26.4：salt: i64(0x0102030405060708) / server_name "server" / public_key [0xAA,0xBB] / should_auth true。
    let mut expected = 0x0102_0304_0506_0708_i64.to_be_bytes().to_vec();
    expected.push(0x06);
    expected.extend_from_slice(b"server");
    expected.extend_from_slice(&[0x02, 0xAA, 0xBB]);
    expected.push(0x01);

    let p778 = Key26_4_0LoginClientbound {
        salt: 0x0102_0304_0506_0708,
        server_name: "server".to_string(),
        public_key: ByteArray(vec![0xAA, 0xBB]),
        should_authenticate: true,
    };
    assert_eq!(encode(&p778), expected);
    let decoded: Key26_4_0LoginClientbound = decode(&expected);
    assert_eq!(decoded.salt, 0x0102_0304_0506_0708);
    assert_eq!(decoded.server_name, "server");
    assert_eq!(decoded.public_key, ByteArray(vec![0xAA, 0xBB]));
    assert!(decoded.should_authenticate);

    // 26.4.1：同形；server_name 可被服务端替换为其它名字，should_authenticate = false。
    let mut expected_779 = (-7_i64).to_be_bytes().to_vec();
    expected_779.push(0x0A);
    expected_779.extend_from_slice(b"mc.example");
    expected_779.extend_from_slice(&[0x01, 0x07]);
    expected_779.push(0x00);
    let p779 = Key26_4_1LoginClientbound {
        salt: -7,
        server_name: "mc.example".to_string(),
        public_key: ByteArray(vec![0x07]),
        should_authenticate: false,
    };
    assert_eq!(encode(&p779), expected_779);
    let decoded: Key26_4_1LoginClientbound = decode(&expected_779);
    assert_eq!(decoded.salt, -7);
    assert_eq!(decoded.server_name, "mc.example");
    assert!(!decoded.should_authenticate);
}

// ─────────────────────────── Login: login_finished ───────────────────────────

#[test]
fn login_finished_old_layouts_1_7_to_1_18() {
    use qexed_protocol::packets::login_finished::{
        LoginFinished1_15_2LoginClientbound, LoginFinished1_16_0LoginClientbound,
        LoginFinished1_18_2LoginClientbound, LoginFinished1_7_2LoginClientbound,
    };

    // 1.7..1.15.2：uuid 是字符串。
    let expected_str = {
        let mut v = vec![0x03];
        v.extend_from_slice(b"abc");
        v.push(0x04);
        v.extend_from_slice(b"Alex");
        v
    };
    let p172 = LoginFinished1_7_2LoginClientbound {
        uuid_str: "abc".to_string(),
        username: "Alex".to_string(),
    };
    assert_eq!(encode(&p172), expected_str);
    let decoded: LoginFinished1_7_2LoginClientbound = decode(&expected_str);
    assert_eq!(decoded.uuid_str, "abc");
    assert_eq!(decoded.username, "Alex");
    assert_eq!(
        encode(&LoginFinished1_15_2LoginClientbound {
            uuid_str: "abc".to_string(),
            username: "Alex".to_string(),
        }),
        expected_str
    );

    // 1.16..1.18.2：uuid 是 UUID，仍无 properties。
    let uuid = sample_uuid();
    let mut expected_uuid = uuid.as_bytes().to_vec();
    expected_uuid.push(0x04);
    expected_uuid.extend_from_slice(b"Alex");
    let p116 = LoginFinished1_16_0LoginClientbound { uuid, username: "Alex".to_string() };
    assert_eq!(encode(&p116), expected_uuid);
    let decoded: LoginFinished1_16_0LoginClientbound = decode(&expected_uuid);
    assert_eq!(decoded.uuid, uuid);
    assert_eq!(decoded.username, "Alex");
    assert_eq!(
        encode(&LoginFinished1_18_2LoginClientbound { uuid, username: "Alex".to_string() }),
        expected_uuid
    );
}

#[test]
fn login_finished_1_19_onwards_uses_game_profile() {
    use qexed_protocol::packets::login_finished::LoginFinished1_19_0LoginClientbound;

    let profile = sample_profile();
    let expected = profile_bytes(&profile);
    let p = LoginFinished1_19_0LoginClientbound { game_profile: profile.clone() };
    assert_eq!(encode(&p), expected);
    let decoded: LoginFinished1_19_0LoginClientbound = decode(&expected);
    assert_eq!(decoded.game_profile, profile);
}

#[test]
fn login_finished_exact_bytes_764_to_779() {
    use qexed_protocol::packets::login_finished::{
        LoginFinished1_20_2LoginClientbound, LoginFinished1_20_3LoginClientbound,
        LoginFinished1_20_5LoginClientbound, LoginFinished1_21_0LoginClientbound,
        LoginFinished1_21_1LoginClientbound, LoginFinished1_21_2LoginClientbound,
        LoginFinished26_1_2LoginClientbound, LoginFinished26_2_0LoginClientbound,
        LoginFinished26_3_0LoginClientbound, LoginFinished26_4_0LoginClientbound,
        LoginFinished26_4_1LoginClientbound,
    };

    let profile = sample_profile();
    let session_id = Uuid::from_bytes([0x42; 16]);
    let expected = profile_bytes(&profile);

    // 764 / 765 / 768..775：仅 game_profile。
    let p764 = LoginFinished1_20_2LoginClientbound {
        game_profile: profile.clone(),
    };
    assert_eq!(encode(&p764), expected);
    let decoded: LoginFinished1_20_2LoginClientbound = decode(&expected);
    assert_eq!(decoded.game_profile, profile);

    let p765 = LoginFinished1_20_3LoginClientbound {
        game_profile: profile.clone(),
    };
    assert_eq!(encode(&p765), expected);

    // 766..=767（1.20.5-1.20.6、1.21-1.21.1）：尾部 bool strictErrorHandling。
    let mut expected_strict = expected.clone();
    expected_strict.push(0x01);
    let p766 = LoginFinished1_20_5LoginClientbound {
        game_profile: profile.clone(),
        strict_error_handling: true,
    };
    assert_eq!(encode(&p766), expected_strict);
    let decoded: LoginFinished1_20_5LoginClientbound = decode(&expected_strict);
    assert_eq!(decoded.game_profile, profile);
    assert!(decoded.strict_error_handling);

    let p767 = LoginFinished1_21_0LoginClientbound {
        game_profile: profile.clone(),
        strict_error_handling: true,
    };
    assert_eq!(encode(&p767), expected_strict);
    let p767b = LoginFinished1_21_1LoginClientbound {
        game_profile: profile.clone(),
        strict_error_handling: true,
    };
    assert_eq!(encode(&p767b), expected_strict);

    // 768..775：strict_error_handling 移除。
    let p768 = LoginFinished1_21_2LoginClientbound {
        game_profile: profile.clone(),
    };
    assert_eq!(encode(&p768), expected);
    let p775 = LoginFinished26_1_2LoginClientbound {
        game_profile: profile.clone(),
    };
    assert_eq!(encode(&p775), expected);

    // 776 / 777（26.2 / 26.3）：尾部追加 session_id: UUID（ViaVersion Protocol26_1To26_2）。
    let mut expected_session = expected.clone();
    expected_session.extend_from_slice(session_id.as_bytes());
    let p776 = LoginFinished26_2_0LoginClientbound {
        game_profile: profile.clone(),
        session_id,
    };
    assert_eq!(encode(&p776), expected_session);
    let decoded: LoginFinished26_2_0LoginClientbound = decode(&expected_session);
    assert_eq!(decoded.game_profile, profile);
    assert_eq!(decoded.session_id, session_id);
    let p777 = LoginFinished26_3_0LoginClientbound {
        game_profile: profile.clone(),
        session_id,
    };
    assert_eq!(encode(&p777), expected_session);

    // 778 / 779（26.4 / 26.4.1）：再追加 options: u8（ViaVersion Protocol26_3To26_4 写 BYTE）。
    let mut expected_options = expected_session.clone();
    expected_options.push(0x00);
    let p778 = LoginFinished26_4_0LoginClientbound {
        game_profile: profile.clone(),
        session_id,
        options: 0,
    };
    assert_eq!(encode(&p778), expected_options);
    let decoded: LoginFinished26_4_0LoginClientbound = decode(&expected_options);
    assert_eq!(decoded.game_profile, profile);
    assert_eq!(decoded.session_id, session_id);
    assert_eq!(decoded.options, 0);

    let p779 = LoginFinished26_4_1LoginClientbound {
        game_profile: profile.clone(),
        session_id,
        options: 0x03,
    };
    let mut expected_779 = expected_session.clone();
    expected_779.push(0x03);
    assert_eq!(encode(&p779), expected_779);
    let decoded: LoginFinished26_4_1LoginClientbound = decode(&expected_779);
    assert_eq!(decoded.options, 0x03);
}

#[test]
fn login_finished_empty_properties_serializes_zero_count() {
    use qexed_protocol::packets::login_finished::LoginFinished26_1_2LoginClientbound;

    let uuid = Uuid::from_bytes([0xAB; 16]);
    let profile = GameProfile {
        uuid,
        username: "Steve".to_string(),
        properties: Vec::new(),
    };
    let mut expected = Vec::new();
    expected.extend_from_slice(&[0xAB; 16]);
    expected.extend_from_slice(&[0x05]);
    expected.extend_from_slice(b"Steve");
    expected.push(0x00);

    let packet = LoginFinished26_1_2LoginClientbound {
        game_profile: profile,
    };
    assert_eq!(encode(&packet), expected);
    let decoded: LoginFinished26_1_2LoginClientbound = decode(&expected);
    assert_eq!(decoded.game_profile.uuid, uuid);
    assert_eq!(decoded.game_profile.username, "Steve");
    assert!(decoded.game_profile.properties.is_empty());
}

// ─────────────────────────── Login: compression / options / disconnect / ack ───────────────────────────

#[test]
fn compression_threshold_is_varint() {
    use qexed_protocol::packets::login_compression::{
        LoginCompression1_20_2LoginClientbound, LoginCompression1_21_0LoginClientbound,
        LoginCompression1_8_0LoginClientbound, LoginCompression26_1_2LoginClientbound,
        LoginCompression26_3_0LoginClientbound,
    };
    use qexed_protocol::packets::setup_compression::{
        SetupCompression26_4_0LoginClientbound, SetupCompression26_4_1LoginClientbound,
    };

    // 256 → VarInt [0x80, 0x02]
    let expected = vec![0x80, 0x02];

    // 1.8 起才有 login_compression。
    assert_eq!(encode(&LoginCompression1_8_0LoginClientbound { threshold: VarInt(256) }), expected);

    let p764 = LoginCompression1_20_2LoginClientbound { threshold: VarInt(256) };
    assert_eq!(encode(&p764), expected);
    let decoded: LoginCompression1_20_2LoginClientbound = decode(&expected);
    assert_eq!(decoded.threshold, VarInt(256));

    assert_eq!(encode(&LoginCompression1_21_0LoginClientbound { threshold: VarInt(256) }), expected);
    assert_eq!(encode(&LoginCompression26_1_2LoginClientbound { threshold: VarInt(256) }), expected);
    assert_eq!(encode(&LoginCompression26_3_0LoginClientbound { threshold: VarInt(256) }), expected);

    // 26.4 起改名为 setup_compression，wire 仍为 threshold: VarInt（同形）。
    let zero: SetupCompression26_4_0LoginClientbound = decode(&[0x00]);
    assert_eq!(zero.threshold, VarInt(0));
    assert_eq!(encode(&SetupCompression26_4_0LoginClientbound { threshold: VarInt(0) }), vec![0x00]);
    assert_eq!(encode(&SetupCompression26_4_0LoginClientbound { threshold: VarInt(256) }), expected);
    assert_eq!(encode(&SetupCompression26_4_1LoginClientbound { threshold: VarInt(256) }), expected);
}

#[test]
fn apply_options_and_options_applied_at_26_4() {
    use qexed_protocol::packets::apply_options::{
        ApplyOptions26_4_0LoginClientbound, ApplyOptions26_4_1LoginClientbound,
    };
    use qexed_protocol::packets::options_applied::{
        OptionsApplied26_4_0LoginServerbound, OptionsApplied26_4_1LoginServerbound,
    };

    // ClientboundApplyOptionsPacket(byte options)：位 1 = ENCRYPTION、2 = COMPRESSION。
    let p778 = ApplyOptions26_4_0LoginClientbound { options: 0x01 };
    assert_eq!(encode(&p778), vec![0x01]);
    let decoded: ApplyOptions26_4_0LoginClientbound = decode(&[0x01]);
    assert_eq!(decoded.options, 0x01);
    assert_eq!(encode(&ApplyOptions26_4_1LoginClientbound { options: 0x02 }), vec![0x02]);

    // ServerboundOptionsAppliedPacket：无字段（INSTANCE）。
    let _ = decode::<OptionsApplied26_4_0LoginServerbound>(&[]);
    let _ = decode::<OptionsApplied26_4_1LoginServerbound>(&[]);
    assert_eq!(encode(&OptionsApplied26_4_0LoginServerbound {}), Vec::<u8>::new());
    assert_eq!(encode(&OptionsApplied26_4_1LoginServerbound {}), Vec::<u8>::new());
}

#[test]
fn login_disconnect_reason_is_json_string() {
    use qexed_protocol::packets::login_disconnect::{
        LoginDisconnect1_20_2LoginClientbound, LoginDisconnect1_21_0LoginClientbound,
        LoginDisconnect1_7_2LoginClientbound, LoginDisconnect26_1_2LoginClientbound,
        LoginDisconnect26_4_1LoginClientbound,
    };

    let reason = "{\"text\":\"no\"}"; // 13 字节
    let mut expected = vec![0x0d];
    expected.extend_from_slice(reason.as_bytes());

    // 1.7.2 起 reason 都是 String。
    let p172 = LoginDisconnect1_7_2LoginClientbound { reason: reason.to_string() };
    assert_eq!(encode(&p172), expected);

    let p764 = LoginDisconnect1_20_2LoginClientbound { reason: reason.to_string() };
    assert_eq!(encode(&p764), expected);
    let decoded: LoginDisconnect1_20_2LoginClientbound = decode(&expected);
    assert_eq!(decoded.reason, reason);

    let p767 = LoginDisconnect1_21_0LoginClientbound { reason: reason.to_string() };
    assert_eq!(encode(&p767), expected);
    let p775 = LoginDisconnect26_1_2LoginClientbound { reason: reason.to_string() };
    assert_eq!(encode(&p775), expected);
    let p779 = LoginDisconnect26_4_1LoginClientbound { reason: reason.to_string() };
    assert_eq!(encode(&p779), expected);
}

#[test]
fn login_acknowledged_is_empty() {
    use qexed_protocol::packets::login_acknowledged::{
        LoginAcknowledged1_20_2LoginServerbound, LoginAcknowledged1_21_0LoginServerbound,
        LoginAcknowledged26_1_2LoginServerbound, LoginAcknowledged26_4_1LoginServerbound,
    };

    let _ = decode::<LoginAcknowledged1_20_2LoginServerbound>(&[]);
    let _ = decode::<LoginAcknowledged1_21_0LoginServerbound>(&[]);
    let _ = decode::<LoginAcknowledged26_1_2LoginServerbound>(&[]);
    let _ = decode::<LoginAcknowledged26_4_1LoginServerbound>(&[]);

    assert_eq!(encode(&LoginAcknowledged1_20_2LoginServerbound {}), Vec::<u8>::new());
    assert_eq!(encode(&LoginAcknowledged26_4_1LoginServerbound {}), Vec::<u8>::new());
}

// ─────────────────────────── Configuration: disconnect ───────────────────────────

#[test]
fn configuration_disconnect_764_is_json_string() {
    use qexed_protocol::packets::disconnect::Disconnect1_20_2ConfigurationClientbound;

    let reason = "{\"text\":\"kick\"}"; // 15 字节
    let mut expected = vec![0x0f];
    expected.extend_from_slice(reason.as_bytes());

    let packet = Disconnect1_20_2ConfigurationClientbound { reason: reason.to_string() };
    assert_eq!(encode(&packet), expected);
    let decoded: Disconnect1_20_2ConfigurationClientbound = decode(&expected);
    assert_eq!(decoded.reason, reason);
}

#[test]
fn configuration_disconnect_765_plus_is_anonymous_nbt() {
    use qexed_protocol::packets::disconnect::{
        Disconnect1_20_3ConfigurationClientbound, Disconnect1_20_4ConfigurationClientbound,
        Disconnect1_20_5ConfigurationClientbound, Disconnect1_21_0ConfigurationClientbound,
        Disconnect26_1_2ConfigurationClientbound, Disconnect26_3_0ConfigurationClientbound,
        Disconnect26_4_0ConfigurationClientbound, Disconnect26_4_1ConfigurationClientbound,
    };

    let tag = text_component("bye");
    // anonymousNbt = tag_id(0x0A) + 无名字 Compound：
    //   0x08 + 名字 "text"(u16 长度 4) + 值 "bye"(u16 长度 3) + END(0x00)
    let mut expected = vec![0x0a, 0x08, 0x00, 0x04];
    expected.extend_from_slice(b"text");
    expected.extend_from_slice(&[0x00, 0x03]);
    expected.extend_from_slice(b"bye");
    expected.push(0x00);

    let p765 = Disconnect1_20_3ConfigurationClientbound { reason: tag.clone() };
    assert_eq!(encode(&p765), expected);
    let decoded: Disconnect1_20_3ConfigurationClientbound = decode(&expected);
    assert_eq!(decoded.reason, tag);

    for bytes in [
        encode(&Disconnect1_20_4ConfigurationClientbound { reason: tag.clone() }),
        encode(&Disconnect1_20_5ConfigurationClientbound { reason: tag.clone() }),
        encode(&Disconnect1_21_0ConfigurationClientbound { reason: tag.clone() }),
        encode(&Disconnect26_1_2ConfigurationClientbound { reason: tag.clone() }),
        encode(&Disconnect26_3_0ConfigurationClientbound { reason: tag.clone() }),
        encode(&Disconnect26_4_0ConfigurationClientbound { reason: tag.clone() }),
        encode(&Disconnect26_4_1ConfigurationClientbound { reason: tag.clone() }),
    ] {
        assert_eq!(bytes, expected);
    }
}

#[test]
fn play_disconnect_shares_layout_from_1_7_to_26_4_1() {
    use qexed_protocol::packets::disconnect::{
        Disconnect1_7_2PlayClientbound, Disconnect1_20_2PlayClientbound,
        Disconnect26_1_2PlayClientbound, Disconnect26_4_1PlayClientbound,
    };

    // 1.7.2..1.20.2：reason 是 JSON 字符串（含 play/clientbound 的 1.7.2 旧版本）。
    let reason = "bye";
    let mut expected_str = vec![0x03];
    expected_str.extend_from_slice(reason.as_bytes());
    assert_eq!(
        encode(&Disconnect1_7_2PlayClientbound { reason: reason.to_string() }),
        expected_str
    );
    assert_eq!(
        encode(&Disconnect1_20_2PlayClientbound { reason: reason.to_string() }),
        expected_str
    );

    // 1.20.3+：reason 是 anonymousNbt。
    let tag = text_component("bye");
    let mut expected_nbt = vec![0x0a, 0x08, 0x00, 0x04];
    expected_nbt.extend_from_slice(b"text");
    expected_nbt.extend_from_slice(&[0x00, 0x03]);
    expected_nbt.extend_from_slice(b"bye");
    expected_nbt.push(0x00);
    let decoded: Disconnect26_1_2PlayClientbound = decode(&expected_nbt);
    assert_eq!(decoded.reason, text_component("bye"));
    assert_eq!(
        encode(&Disconnect26_4_1PlayClientbound { reason: tag }),
        expected_nbt
    );
}

#[test]
fn all_flow_layouts_implement_packet() {
    use qexed_protocol::packets::{
        apply_options, disconnect, hello, key, login_acknowledged, login_compression,
        login_disconnect, login_finished, options_applied, ping_request, pong_response,
        setup_compression, status_request, status_response,
    };

    assert_packet::<status_request::StatusRequestLayout1>();
    assert_packet::<status_response::StatusResponseLayout1>();
    assert_packet::<ping_request::PingRequestLayout1>();
    assert_packet::<pong_response::PongResponseLayout1>();
    assert_packet::<hello::Hello1_20_2LoginServerbound>();
    assert_packet::<hello::Hello1_7_2LoginClientbound>();
    assert_packet::<hello::Hello1_21_0LoginClientbound>();
    assert_packet::<hello::Hello26_3_0LoginClientbound>();
    assert_packet::<key::Key1_7_2LoginServerbound>();
    assert_packet::<key::Key1_19_0LoginServerbound>();
    assert_packet::<key::Key26_4_0LoginClientbound>();
    assert_packet::<key::Key26_4_1LoginServerbound>();
    assert_packet::<key::Key1_20_2LoginServerbound>();
    assert_packet::<login_finished::LoginFinished1_7_2LoginClientbound>();
    assert_packet::<login_finished::LoginFinished1_20_2LoginClientbound>();
    assert_packet::<login_finished::LoginFinished1_20_5LoginClientbound>();
    assert_packet::<login_finished::LoginFinished1_21_0LoginClientbound>();
    assert_packet::<login_finished::LoginFinished26_1_2LoginClientbound>();
    assert_packet::<login_finished::LoginFinished26_2_0LoginClientbound>();
    assert_packet::<login_finished::LoginFinished26_4_0LoginClientbound>();
    assert_packet::<login_finished::LoginFinished26_4_1LoginClientbound>();
    assert_packet::<login_compression::LoginCompression1_8_0LoginClientbound>();
    assert_packet::<login_compression::LoginCompression1_20_2LoginClientbound>();
    assert_packet::<setup_compression::SetupCompression26_4_0LoginClientbound>();
    assert_packet::<apply_options::ApplyOptions26_4_0LoginClientbound>();
    assert_packet::<options_applied::OptionsApplied26_4_0LoginServerbound>();
    assert_packet::<login_disconnect::LoginDisconnect1_7_2LoginClientbound>();
    assert_packet::<login_disconnect::LoginDisconnect1_20_2LoginClientbound>();
    assert_packet::<login_acknowledged::LoginAcknowledged1_20_2LoginServerbound>();
    assert_packet::<disconnect::Disconnect1_20_2ConfigurationClientbound>();
    assert_packet::<disconnect::Disconnect1_20_3ConfigurationClientbound>();
    assert_packet::<disconnect::Disconnect26_4_1ConfigurationClientbound>();
    assert_packet::<disconnect::Disconnect1_7_2PlayClientbound>();
    assert_packet::<disconnect::Disconnect26_4_1PlayClientbound>();
}
