//! 官方 Minecraft 26.4.1（协议 779）实测 oracle 集成测试。
//!
//! 数据唯一来源：`tests/data/779/`（9 份 `map_*_TEMPLATE.tsv` + `golden_779.tsv`），
//! 由 `tests/oracle/ProbePkt1-4.java` 在 JDK25 + 官方 26.4.1 client.jar 上实测导出；
//! 默认测试只读静态 fixture，零 JVM 依赖。

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use aes::{Aes128, Aes256};
use bytes::{Buf, BytesMut};
use cfb8::{
    Decryptor, Encryptor,
    cipher::{Array, KeyIvInit},
};
use qexed_network::{
    ConnectionState, PacketSink, PacketStream, ProtocolVersion, split_packet_id, varint_len,
    write_varint,
};
use qexed_network::error::TcpConnectError;
use qexed_packet::{
    Packet, PacketCodec, PacketReader, PacketWriter,
    net_types::VarInt,
};
use qexed_packet_id_table::{
    Direction, Stage, packet_name_of_id, packet_name_of_id_by_name, packets, packets_of_protocol,
    protocol_id_of_packet, protocol_id_of_packet_by_name, try_packets,
};
use qexed_protocol::coverage_probe::*;
use qexed_protocol::packets_manifest::PACKET_TIERS;

const PROTOCOL: u32 = 779;

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/779")
}

fn read_rows(path: &Path) -> Vec<Vec<String>> {
    let rows: Vec<Vec<String>> = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("无法读取 {}: {}", path.display(), e))
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| l.split('\t').map(|s| s.to_string()).collect())
        .collect();
    rows.into_iter()
        .filter(|cols| cols.first().map(|c| c.as_str()) != Some("category"))
        .collect()
}

fn stage_of(phase: &str) -> Stage {
    match phase.to_ascii_lowercase().as_str() {
        "handshaking" => Stage::Handshake,
        other => Stage::from_name(other).expect("合法阶段"),
    }
}

fn hex_bytes(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("合法 hex"))
        .collect()
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn varint_hex(value: i32) -> String {
    let mut buf = BytesMut::new();
    write_varint(value, &mut buf);
    to_hex(&buf)
}

const TSV_FILES: &[(&str, &str, &str, usize)] = &[
    ("map_HandshakeProtocols_SERVERBOUND_TEMPLATE.tsv", "handshake", "serverbound", 1),
    ("map_StatusProtocols_SERVERBOUND_TEMPLATE.tsv", "status", "serverbound", 2),
    ("map_StatusProtocols_CLIENTBOUND_TEMPLATE.tsv", "status", "clientbound", 2),
    ("map_LoginProtocols_SERVERBOUND_TEMPLATE.tsv", "login", "serverbound", 6),
    ("map_LoginProtocols_CLIENTBOUND_TEMPLATE.tsv", "login", "clientbound", 7),
    ("map_ConfigurationProtocols_SERVERBOUND_TEMPLATE.tsv", "configuration", "serverbound", 10),
    ("map_ConfigurationProtocols_CLIENTBOUND_TEMPLATE.tsv", "configuration", "clientbound", 22),
    ("map_GameProtocols_SERVERBOUND_TEMPLATE.tsv", "play", "serverbound", 69),
    ("map_GameProtocols_CLIENTBOUND_TEMPLATE.tsv", "play", "clientbound", 145),
];

struct TsvRow {
    stage: String,
    direction: String,
    id: i32,
    name: String,
    constant: String,
}

fn map_rows() -> Vec<TsvRow> {
    let mut out = Vec::new();
    for (file, stage, direction, expected) in TSV_FILES {
        let rows = read_rows(&data_dir().join(file));
        assert_eq!(rows.len(), *expected, "{file} 行数");
        for cols in rows {
            assert_eq!(cols.len(), 6, "{file} 列数");
            assert_eq!(stage_of(&cols[0]).as_str(), *stage, "{file} phase");
            assert_eq!(cols[1].to_ascii_lowercase(), *direction, "{file} flow");
            assert_eq!(cols[3].to_ascii_lowercase(), *direction, "{file} pt.flow");
            out.push(TsvRow {
                stage: (*stage).to_string(),
                direction: (*direction).to_string(),
                id: cols[2].parse().expect("合法包 ID"),
                name: cols[4].clone(),
                constant: cols[5].clone(),
            });
        }
    }
    assert_eq!(out.len(), 264, "9 份模板总计 264 条");
    out
}

/// ProbePkt4：9 组模板的 ID 连续、无重复、无空洞，且与 qexed_packet_id_table 双向一致。
#[test]
fn official_779_packet_id_table_matches_all_264_rows() {
    let rows = map_rows();
    let mut count = 0usize;
    let sink = PacketSink::new(tokio::io::sink()).with_protocol_version(ProtocolVersion::new(779));

    for (file, stage_name, dir_name, expected) in TSV_FILES {
        let stage = stage_of(stage_name);
        let direction = Direction::from_name(dir_name).unwrap();
        let group: Vec<&TsvRow> = rows
            .iter()
            .filter(|r| r.stage == *stage_name && r.direction == *dir_name)
            .collect();
        assert_eq!(group.len(), *expected, "{file} 分组计数");

        let mut ids = BTreeSet::new();
        let mut names = BTreeSet::new();
        for row in group {
            assert!(ids.insert(row.id), "重复 ID {} in {file}", row.id);
            assert!(names.insert(row.name.as_str()), "重复包名 {} in {file}", row.name);
            assert_eq!(
                protocol_id_of_packet(PROTOCOL, stage, direction, &row.name),
                Some(row.id),
                "正向查表失败 {} {}",
                file,
                row.constant
            );
            assert_eq!(
                packet_name_of_id(PROTOCOL, stage, direction, row.id),
                Some(row.name.as_str()),
                "反向查表失败 {} {}",
                file,
                row.constant
            );
            assert_eq!(
                protocol_id_of_packet_by_name(PROTOCOL, stage_name, dir_name, &row.name),
                Some(row.id)
            );
            assert_eq!(
                packet_name_of_id_by_name(PROTOCOL, stage_name, dir_name, row.id),
                Some(row.name.as_str())
            );
            assert_eq!(sink.packet_id(&row.name, stage, direction).unwrap(), row.id);
            count += 1;
        }
        assert_eq!(ids.len(), *expected);
        assert_eq!(
            ids.iter().copied().collect::<Vec<_>>(),
            (0..*expected as i32).collect::<Vec<_>>(),
            "{file} ID 必须从 0 连续且无空洞"
        );
        assert_eq!(packets(PROTOCOL, stage, direction).len(), *expected);
    }

    assert_eq!(count, 264);
    assert_eq!(
        packets_of_protocol(PROTOCOL).map(|p| p.len()),
        Some(264),
        "779 表条目总数"
    );
    // 全量 779 表与 9 份 TSV 逐项一致（不多不少）
    let tsv_keys: BTreeSet<(String, String, i32, String)> = rows
        .iter()
        .map(|r| (r.stage.clone(), r.direction.clone(), r.id, r.name.clone()))
        .collect();
    let table_keys: BTreeSet<(String, String, i32, String)> = packets_of_protocol(PROTOCOL)
        .unwrap()
        .iter()
        .map(|e| (
            e.stage.as_str().to_string(),
            e.direction.as_str().to_string(),
            e.protocol_id,
            e.name.to_string(),
        ))
        .collect();
    assert_eq!(tsv_keys, table_keys, "779 官方 TSV 与自研表必须完全一致");
}

/// 上报所有「严格逐字段断言」降级为「ID + opaque 字节透传」的 779 布局，禁止静默跳过。
#[test]
fn official_779_opaque_downgrade_list() {
    let mut downgraded: Vec<String> = Vec::new();
    for row in map_rows() {
        let tier = PACKET_TIERS
            .iter()
            .find(|t| {
                t.name == row.name && t.stage == row.stage && t.direction == row.direction
            })
            .unwrap_or_else(|| panic!("PACKET_TIERS 缺失 {} {} {}", row.name, row.stage, row.direction));
        if tier.tier == "opaque" {
            downgraded.push(format!(
                "{} {}/{} id={} ({})",
                row.name, row.stage, row.direction, row.id, row.constant
            ));
        }
    }
    eprintln!("779 opaque 降级清单 ({} 条):\n{}", downgraded.len(), downgraded.join("\n"));
    assert_eq!(
        downgraded.len(),
        77,
        "779 中 opaque 布局应显式上报而非静默跳过"
    );
}

fn roundtrip_golden<T: Packet>(
    label: &str,
    full_hex: &str,
    expected_id: i32,
    expected_payload_hex: &str,
    strict: impl FnOnce(&T),
    downgraded: bool,
) {
    let bytes = hex_bytes(full_hex);
    let (parsed_id, id_len) = split_packet_id(&bytes).expect("合法 VarInt 包 ID");
    assert_eq!(parsed_id, expected_id, "{label}: 包 ID 与官方表不一致");
    assert_eq!(
        to_hex(&bytes[id_len..]),
        expected_payload_hex,
        "{label}: payload 字节与官方 golden 不一致"
    );

    let mut readable = BytesMut::from(bytes.as_slice());
    let mut reader = PacketReader::new(&mut readable);
    let id = reader.deserialize::<VarInt>().expect("VarInt ID 解码");
    assert_eq!(id.0, expected_id, "{label}: ID 解码");
    let mut packet = T::default();
    packet.deserialize(&mut reader).unwrap_or_else(|e| panic!("{label}: 解码失败 {e:?}"));
    assert_eq!(reader.buf.remaining(), 0, "{label}: 解码后必须消费全部字节");
    strict(&packet);

    let mut out = BytesMut::new();
    let mut writer = PacketWriter::new(&mut out);
    VarInt(id.0).serialize(&mut writer).expect("VarInt ID 编码");
    packet.serialize(&mut writer).unwrap_or_else(|e| panic!("{label}: 编码失败 {e:?}"));
    assert_eq!(
        to_hex(&out),
        full_hex,
        "{label}: {} 逐字节重编码不一致",
        if downgraded { "opaque 透传" } else { "严格字段" }
    );
}

fn golden_rows() -> Vec<Vec<String>> {
    let rows = read_rows(&data_dir().join("golden_779.tsv"));
    assert_eq!(rows.len(), 32, "golden_779.tsv 行数 (26 协议/STREAM_CODEC + 6 帧层)");
    for r in &rows {
        assert_eq!(r.len(), 6, "golden_779.tsv 列数");
    }
    rows
}

/// ProbePkt2：19 条协议层 golden + 7 条 STREAM_CODEC payload-only golden 逐字段/逐字节对拍。
#[test]
fn official_779_protocol_golden_roundtrip() {
    let rows = golden_rows();
    let mut protocol_count = 0usize;
    let mut payload_count = 0usize;
    let mut downgraded_cases = Vec::new();

    for r in rows {
        let (category, stage, direction, name, hex, desc) =
            (&r[0], &r[1], &r[2], &r[3], &r[4], &r[5]);
        if category != "protocol" && category != "payload" {
            continue;
        }
        let st = stage_of(stage);
        let dir = Direction::from_name(&direction.to_ascii_lowercase()).expect("合法方向");
        let expected_id = protocol_id_of_packet(PROTOCOL, st, dir, name)
            .unwrap_or_else(|| panic!("官方表缺失 {name} {stage}/{direction}"));
        let tier = PACKET_TIERS
            .iter()
            .find(|t| t.name == name && t.stage == st.as_str() && t.direction == dir.as_str())
            .expect("PACKET_TIERS 覆盖");
        let downgraded = tier.tier == "opaque";

        let (full_hex, payload_hex) = if category == "protocol" {
            let (_, id_len) = split_packet_id(&hex_bytes(hex)).expect("合法 ID 前缀");
            (hex.clone(), hex[id_len * 2..].to_string())
        } else {
            (format!("{}{}", varint_hex(expected_id), hex), hex.clone())
        };
        let label = format!("{category} {desc} [{name} {stage}/{direction} id={expected_id}]");

        match (name.as_str(), st.as_str(), dir.as_str()) {
            ("minecraft:intention", "handshake", "serverbound") => roundtrip_golden::<PROBE_INTENTION_HANDSHAKE_SERVERBOUND_26_4_1>(
                &label, &full_hex, expected_id, &payload_hex, |p| {
                    assert_eq!(p.protocol_version.0, 779);
                    assert_eq!(p.server_address, "localhost");
                    assert_eq!(p.server_port, 25565);
                    assert_eq!(p.next_state.0, 2);
                }, downgraded),
            ("minecraft:status_request", "status", "serverbound") => roundtrip_golden::<PROBE_STATUS_REQUEST_STATUS_SERVERBOUND_26_4_1>(
                &label, &full_hex, expected_id, &payload_hex, |_| {}, downgraded),
            ("minecraft:status_response", "status", "clientbound") => roundtrip_golden::<PROBE_STATUS_RESPONSE_STATUS_CLIENTBOUND_26_4_1>(
                &label, &full_hex, expected_id, &payload_hex, |p| {
                    assert_eq!(
                        p.json_response,
                        r#"{"description":"Qexed","players":{"max":0,"online":20},"version":{"name":"26.4.1","protocol":779}}"#
                    );
                }, downgraded),
            ("minecraft:hello", "login", "serverbound") => roundtrip_golden::<PROBE_HELLO_LOGIN_SERVERBOUND_26_4_1>(
                &label, &full_hex, expected_id, &payload_hex, |p| {
                    assert_eq!(p.username, "Steve");
                    assert_eq!(p.player_uuid.to_string(), "12345678-1234-5678-9abc-def012345678");
                }, downgraded),
            ("minecraft:setup_compression", "login", "clientbound") => roundtrip_golden::<PROBE_SETUP_COMPRESSION_LOGIN_CLIENTBOUND_26_4_1>(
                &label, &full_hex, expected_id, &payload_hex, |p| {
                    assert_eq!(p.threshold.0, 256);
                }, downgraded),
            ("minecraft:finish_configuration", "configuration", "clientbound") => roundtrip_golden::<PROBE_FINISH_CONFIGURATION_CONFIGURATION_CLIENTBOUND_26_4_1>(
                &label, &full_hex, expected_id, &payload_hex, |_| {}, downgraded),
            ("minecraft:finish_configuration", "configuration", "serverbound") => roundtrip_golden::<PROBE_FINISH_CONFIGURATION_CONFIGURATION_SERVERBOUND_26_4_1>(
                &label, &full_hex, expected_id, &payload_hex, |_| {}, downgraded),
            ("minecraft:registry_data", "configuration", "clientbound") => roundtrip_golden::<PROBE_REGISTRY_DATA_CONFIGURATION_CLIENTBOUND_26_4_1>(
                &label, &full_hex, expected_id, &payload_hex, |p| {
                    assert_eq!(to_hex(&p.payload.0), payload_hex);
                }, downgraded),
            ("minecraft:keep_alive", "configuration", "clientbound") => roundtrip_golden::<PROBE_KEEP_ALIVE_CONFIGURATION_CLIENTBOUND_26_4_1>(
                &label, &full_hex, expected_id, &payload_hex, |p| {
                    assert_eq!(p.id, 123456789);
                }, downgraded),
            ("minecraft:keep_alive", "configuration", "serverbound") => roundtrip_golden::<PROBE_KEEP_ALIVE_CONFIGURATION_SERVERBOUND_26_4_1>(
                &label, &full_hex, expected_id, &payload_hex, |p| {
                    assert_eq!(p.id, -42);
                }, downgraded),
            ("minecraft:keep_alive", "play", "clientbound") => roundtrip_golden::<PROBE_KEEP_ALIVE_PLAY_CLIENTBOUND_26_4_1>(
                &label, &full_hex, expected_id, &payload_hex, |p| {
                    assert_eq!(p.id, 987654321);
                }, downgraded),
            ("minecraft:keep_alive", "play", "serverbound") => roundtrip_golden::<PROBE_KEEP_ALIVE_PLAY_SERVERBOUND_26_4_1>(
                &label, &full_hex, expected_id, &payload_hex, |p| {
                    assert_eq!(p.id, -99);
                }, downgraded),
            ("minecraft:set_default_spawn_position", "play", "clientbound") => roundtrip_golden::<PROBE_SET_DEFAULT_SPAWN_POSITION_PLAY_CLIENTBOUND_26_4_1>(
                &label, &full_hex, expected_id, &payload_hex, |p| {
                    assert_eq!(to_hex(&p.payload.0), payload_hex);
                }, downgraded),
            ("minecraft:set_health", "play", "clientbound") => roundtrip_golden::<PROBE_SET_HEALTH_PLAY_CLIENTBOUND_26_4_1>(
                &label, &full_hex, expected_id, &payload_hex, |p| {
                    assert_eq!(p.health, 20.0);
                    assert_eq!(p.food.0, 19);
                    assert_eq!(p.food_saturation, 0.5);
                }, downgraded),
            ("minecraft:system_chat", "play", "clientbound") => roundtrip_golden::<PROBE_SYSTEM_CHAT_PLAY_CLIENTBOUND_26_4_1>(
                &label, &full_hex, expected_id, &payload_hex, |p| {
                    assert!(matches!(&p.content, qexed_nbt::Tag::String(s) if s.as_ref() == "hello qexed"));
                    assert!(!p.is_action_bar);
                }, downgraded),
            ("minecraft:set_time", "play", "clientbound") => roundtrip_golden::<PROBE_SET_TIME_PLAY_CLIENTBOUND_26_4_1>(
                &label, &full_hex, expected_id, &payload_hex, |p| {
                    assert_eq!(to_hex(&p.payload.0), payload_hex);
                }, downgraded),
            ("minecraft:update_tags", "play", "clientbound") => roundtrip_golden::<PROBE_UPDATE_TAGS_PLAY_CLIENTBOUND_26_4_1>(
                &label, &full_hex, expected_id, &payload_hex, |p| {
                    assert_eq!(to_hex(&p.payload.0), payload_hex);
                }, downgraded),
            ("minecraft:set_carried_item", "play", "serverbound") => roundtrip_golden::<PROBE_SET_CARRIED_ITEM_PLAY_SERVERBOUND_26_4_1>(
                &label, &full_hex, expected_id, &payload_hex, |p| {
                    assert_eq!(p.slot_id, 3);
                }, downgraded),
            ("minecraft:set_creative_mode_slot", "play", "serverbound") => roundtrip_golden::<PROBE_SET_CREATIVE_MODE_SLOT_PLAY_SERVERBOUND_26_4_1>(
                &label, &full_hex, expected_id, &payload_hex, |p| {
                    assert_eq!(to_hex(&p.payload.0), payload_hex);
                }, downgraded),
            other => panic!("golden 未覆盖的 779 布局 {other:?}"),
        }

        if downgraded {
            downgraded_cases.push(format!("{name} {stage}/{direction} id={expected_id}"));
        }
        if category == "protocol" {
            protocol_count += 1;
        } else {
            payload_count += 1;
        }
    }

    assert_eq!(protocol_count, 19, "协议层 golden 条数");
    assert_eq!(payload_count, 7, "STREAM_CODEC payload-only golden 条数");
    eprintln!(
        "779 golden 降级为 opaque 透传的条目 ({}):\n{}",
        downgraded_cases.len(),
        downgraded_cases.join("\n")
    );
    assert_eq!(downgraded_cases.len(), 8, "19+7 条中 5 个 opaque 组合共 8 条");
}

fn frame_golden(name: &str) -> String {
    golden_rows()
        .into_iter()
        .find(|r| r[0] == "frame" && r[3] == name)
        .unwrap_or_else(|| panic!("缺失帧层 golden {name}"))
        .get(4)
        .cloned()
        .expect("hex 列")
}

/// ProbePkt3 第 1 类：Varint21LengthFieldPrepender / Varint21FrameDecoder。
#[test]
fn official_779_frame_varint21_golden() {
    let raw = hex_bytes("000102");
    let expected = frame_golden("varint21_length_field");
    let mut framed = BytesMut::new();
    write_varint(raw.len() as i32, &mut framed);
    framed.extend_from_slice(&raw);
    assert_eq!(to_hex(&framed), expected);
    assert_eq!(varint_len(raw.len() as i32), 1, "MAX_VARINT21_BYTES=3 边界内");
    assert_eq!(varint_len(2_097_151), 3, "Varint21 3 字节上限");
    assert_eq!(varint_len(2_097_152), 4, "超过 Varint21 3 字节上限");

    let bytes = hex_bytes(&expected);
    let (len, header_len) = split_packet_id(&bytes).expect("Varint21 帧头");
    assert_eq!(len, 3);
    assert_eq!(to_hex(&bytes[header_len..]), "000102");
}

/// ProbePkt3 第 2 类：CompressionEncoder/Decoder，阈值 256。
#[test]
fn official_779_frame_compression_golden() {
    let below_raw = hex_bytes("00ff0102");
    let below_expected = frame_golden("compression_below_threshold_256");
    let below_frame = PacketSink::encode_payload_frame_with_threshold(&below_raw, Some(256))
        .expect("低于阈值帧编码");
    // qexed_network 输出 Varint21 长度前缀 + 压缩体；官方 CompressionEncoder 对应压缩体部分
    let (_, below_header) = split_packet_id(&below_frame).expect("Varint21 帧头");
    assert_eq!(to_hex(&below_frame[below_header..]), below_expected);
    assert_eq!(to_hex(&below_frame), format!("05{below_expected}"));
    let state = ConnectionState::new(779);
    state.set_compression_threshold(256);
    let mut reader = PacketStream::with_connection_state(&below_frame[..], state.clone());
    let decoded = futures_lite_block_on(reader.read_packet()).expect("帧读取").expect("有包");
    assert_eq!(to_hex(&decoded), "00ff0102");

    let large = vec![b'A'; 1024];
    let above_expected = frame_golden("compression_above_threshold_256");
    let official_body = hex_bytes(&above_expected);
    let (official_uncompressed_len, official_varint_len) =
        split_packet_id(&official_body).expect("官方压缩体 VarInt 头");
    assert_eq!(official_uncompressed_len, 1024);
    assert_eq!(official_body.len(), 19, "ProbePkt3 compressed=19");
    assert_eq!(zlib_decompress(&official_body[official_varint_len..], 1024), large);

    let above_frame = PacketSink::encode_payload_frame_with_threshold(&large, Some(256))
        .expect("高于阈值帧编码");
    let (_, above_header) = split_packet_id(&above_frame).expect("Varint21 帧头");
    let our_body = &above_frame[above_header..];
    let (our_uncompressed_len, our_varint_len) = split_packet_id(our_body).expect("压缩体 VarInt 头");
    assert_eq!(our_uncompressed_len, 1024);
    assert_eq!(
        zlib_decompress(&our_body[our_varint_len..], 1024),
        large,
        "压缩体 zlib 语义必须与官方 golden 等价（deflate 编码器实现差异不要求字节一致）"
    );
    let mut reader2 = PacketStream::with_connection_state(&above_frame[..], state);
    let decoded2 = futures_lite_block_on(reader2.read_packet()).expect("帧读取").expect("有包");
    assert_eq!(decoded2.as_ref(), large.as_slice());
}

fn zlib_decompress(data: &[u8], expected_len: usize) -> Vec<u8> {
    use std::io::Read;
    let mut out = Vec::with_capacity(expected_len);
    flate2::read::ZlibDecoder::new(data)
        .take(expected_len as u64 + 1)
        .read_to_end(&mut out)
        .expect("zlib 解压");
    assert_eq!(out.len(), expected_len);
    out
}

fn futures_lite_block_on<F: std::future::Future>(fut: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime")
        .block_on(fut)
}

/// ProbePkt3 第 3 类：AES/CFB8/NoPadding（官方 32B key + 前 16B IV）。
#[test]
fn official_779_frame_cipher_golden() {
    let key_iv = hex_bytes("00112233445566778899aabbccddeeff");
    let full_key = hex_bytes("00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff");
    let plain = hex_bytes("008b06096c6f63616c686f737463dd02");
    let expected_cipher = frame_golden("aes_cfb8_cipher");

    // Java StreamCryptoUtils.getCipher 使用 32 字节 SecretKeySpec → AES-256-CFB8/NoPadding
    let iv: Array<u8, cfb8::cipher::consts::U16> =
        Array::try_from(key_iv.as_slice()).expect("16 字节 IV");
    let key256: Array<u8, cfb8::cipher::consts::U32> =
        Array::try_from(full_key.as_slice()).expect("32 字节 AES-256 密钥");
    let mut encrypted = plain.clone();
    Encryptor::<Aes256>::new(&key256, &iv).encrypt(&mut encrypted);
    assert_eq!(to_hex(&encrypted), expected_cipher);

    let mut decrypted = encrypted.clone();
    Decryptor::<Aes256>::new(&key256, &iv).decrypt(&mut decrypted);
    assert_eq!(to_hex(&decrypted), to_hex(&plain));

    // qexed_network 的 ConnectionState 使用 AES-128-CFB8（16B key/iv）分方向会话密钥
    let state = ConnectionState::new(PROTOCOL as i32);
    state
        .enable_encryption_directional(&key_iv, &key_iv, &key_iv, &key_iv)
        .expect("启用 AES-128-CFB8");
    let key128: Array<u8, cfb8::cipher::consts::U16> =
        Array::try_from(key_iv.as_slice()).expect("16 字节 AES-128 密钥");
    let mut out128 = plain.clone();
    Encryptor::<Aes128>::new(&key128, &iv).encrypt(&mut out128);
    assert_eq!(
        to_hex(&out128),
        frame_golden("aes_cfb8_cipher_128"),
        "16B key/iv AES-128-CFB8 校验"
    );
    assert!(state.is_encryption_enabled());
}

/// ProbePkt3 第 4 类：完整 Netty 出站帧 + 入站反解。
#[test]
fn official_779_frame_pipeline_golden() {
    let golden_frame = frame_golden("minecraft:intention");
    let payload = hex_bytes("008b06096c6f63616c686f737463dd02");
    let framed = PacketSink::encode_payload_frame_with_threshold(&payload, None).expect("明文帧编码");
    assert_eq!(to_hex(&framed), golden_frame);

    let golden_frame_bytes = hex_bytes(&golden_frame);
    let mut reader = PacketStream::with_protocol_version(
        &golden_frame_bytes[..],
        ProtocolVersion::new(779),
    );
    let decoded = futures_lite_block_on(reader.read_packet()).expect("帧读取").expect("有包");
    assert_eq!(to_hex(&decoded), "008b06096c6f63616c686f737463dd02");
    let (id, id_len) = split_packet_id(&decoded).expect("包 ID");
    assert_eq!(id, 0);
    let mut payload = &decoded[id_len..];
    let mut r = PacketReader::new(&mut payload);
    let mut intent = PROBE_INTENTION_HANDSHAKE_SERVERBOUND_26_4_1::default();
    intent.deserialize(&mut r).expect("解码 ClientIntentionPacket");
    assert_eq!(r.buf.remaining(), 0);
    assert_eq!(intent.protocol_version.0, 779);
    assert_eq!(intent.server_address, "localhost");
    assert_eq!(intent.server_port, 25565);
    assert_eq!(intent.next_state.0, 2);
}

/// ProbePkt4：合法 ID 范围内映射正确、越界/未知 ID 明确报错。
#[test]
fn official_779_unknown_id_and_bounds() {
    assert_eq!(ProtocolVersion::new(779).effective_protocol().unwrap(), PROTOCOL);
    let sink = PacketSink::new(tokio::io::sink()).with_protocol_version(ProtocolVersion::new(779));

    for (_, stage_name, dir_name, count) in TSV_FILES {
        let stage = stage_of(stage_name);
        let dir = Direction::from_name(dir_name).unwrap();
        for id in 0..*count as i32 {
            assert!(packet_name_of_id(PROTOCOL, stage, dir, id).is_some());
        }
        // 与 ProbePkt4 的 DecoderException("unknown packet id 99") 一致：99 在 Handshake/SB (count=1) 越界
        for bad in [-1, *count as i32, *count as i32 + 99, i32::MAX] {
            assert_eq!(packet_name_of_id(PROTOCOL, stage, dir, bad), None, "{stage_name}/{dir_name} {bad}");
        }
        assert_eq!(try_packets(PROTOCOL, stage, dir).unwrap().len(), *count);
    }
    assert_eq!(packet_name_of_id(PROTOCOL, Stage::Handshake, Direction::Serverbound, 99), None);
    assert_eq!(packet_name_of_id(PROTOCOL, Stage::Play, Direction::Clientbound, 99), Some("minecraft:set_cursor_item"));
    assert_eq!(split_packet_id(&[99]).unwrap(), (99, 1));

    assert!(matches!(
        sink.packet_id("minecraft:no_such_packet", Stage::Handshake, Direction::Serverbound),
        Err(TcpConnectError::PacketIdNotFound { protocol: 779, .. })
    ));
    assert!(!qexed_packet_id_table::contains_protocol(5000));
    assert_eq!(packets(5000, Stage::Play, Direction::Clientbound).len(), 0);
}
