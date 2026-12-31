//! 全版本（1.7.2 / 协议 4 .. 26.4.1 / 协议 779）代表性数据包的布局测试。
//!
//! 目的：证明 `versioned!` 生成的多版本布局在旧/中/新版本上编解码字节都正确，而不只是「能编译」。
//! 覆盖三类 layout：
//! - `typed`：真实字段（旧版差异：keep_alive i32/VarInt/i64、1.7 position、1.19 聊天签名、26.4 新登录包……）；
//! - `empty`：真空包（占位清零后的真空包声明）；
//! - `opaque`：`payload: RestBuffer` 无损承载（字节原样往返）。
//!
//! 数据来源区分：≤775 为 minecraft-data 实证；776+ 为 ViaVersion / NeoForge javadoc 推导（未官方抓包验证）。

use bytes::{Bytes, BytesMut};
use qexed_packet::net_types::{
    ByteArray, GameProfile, OptionalVarInt, Position, VarInt,
};
use qexed_packet::{Packet, PacketCodec, PacketReader, PacketWriter};
use qexed_protocol::net_extra::{
    GameRule, GameRuleByKey, GameRuleById, LegacyPosition, LowPrecisionVector, ReportDetail,
    StringMap, Vec3f64, Vec3i32,
};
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

/// 往返：编码 → 解码 → 再编码，必须字节完全一致（并断言解码消费完全部字节）。
fn roundtrip<T: PacketCodec>(value: &T) -> Vec<u8> {
    let bytes = encode(value);
    let decoded: T = decode(&bytes);
    assert_eq!(encode(&decoded), bytes, "decode→encode must be byte-identical");
    bytes
}

fn varint(mut v: i32) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let mut b = (v as u32 & 0x7F) as u8;
        v = ((v as u32) >> 7) as i32;
        if v != 0 {
            b |= 0x80;
        }
        out.push(b);
        if v == 0 {
            return out;
        }
    }
}

fn mcstr(s: &str) -> Vec<u8> {
    let mut out = varint(s.len() as i32);
    out.extend_from_slice(s.as_bytes());
    out
}

/// 1.14+ `Position` 打包：x:26 | z:26 | y:12。
fn packed_position(x: i32, y: i32, z: i32) -> i64 {
    (((x as i64) & 0x3FF_FFFF) << 38) | (((z as i64) & 0x3FF_FFFF) << 12) | ((y as i64) & 0xFFF)
}

/// 1.7.2–1.13.2 `LegacyPosition` 打包：x:26 | y:12 | z:26。
fn packed_legacy_position(x: i32, y: i32, z: i32) -> i64 {
    (((x as i64) & 0x3FF_FFFF) << 38) | (((y as i64) & 0xFFF) << 26) | ((z as i64) & 0x3FF_FFFF)
}

// ─────────────────────────── handshake / status ───────────────────────────

#[test]
fn intention_exact_bytes_from_1_7_2_to_26_4_1() {
    use qexed_protocol::packets::intention::{
        Intention1_7_2HandshakeServerbound, Intention26_1_2HandshakeServerbound,
        Intention26_4_1HandshakeServerbound,
    };

    // 1.7.2：protocolVersion 4 → [0x04]；host "localhost"；port 25565；nextState 2。
    let mut expected_old = vec![0x04];
    expected_old.extend_from_slice(&mcstr("localhost"));
    expected_old.extend_from_slice(&[0x63, 0xDD]);
    expected_old.push(0x02);
    let p172 = Intention1_7_2HandshakeServerbound {
        protocol_version: VarInt(4),
        server_address: "localhost".to_string(),
        server_port: 25565,
        next_state: VarInt(2),
    };
    assert_eq!(encode(&p172), expected_old);
    let decoded: Intention1_7_2HandshakeServerbound = decode(&expected_old);
    assert_eq!(decoded.protocol_version, VarInt(4));
    assert_eq!(decoded.server_address, "localhost");
    assert_eq!(decoded.next_state, VarInt(2));

    // 26.1.2 / 26.4.1：同形（26.4 host 可带 ?query，wire 仍为 String）。
    let mut expected_new = varint(779);
    expected_new.extend_from_slice(&mcstr("mc.example?k=v"));
    expected_new.extend_from_slice(&[0x63, 0xDD]);
    expected_new.push(0x02);
    let p779 = Intention26_4_1HandshakeServerbound {
        protocol_version: VarInt(779),
        server_address: "mc.example?k=v".to_string(),
        server_port: 25565,
        next_state: VarInt(2),
    };
    assert_eq!(encode(&p779), expected_new);
    let decoded: Intention26_4_1HandshakeServerbound = decode(&expected_new);
    assert_eq!(decoded.server_address, "mc.example?k=v");
    let p775 = Intention26_1_2HandshakeServerbound {
        protocol_version: VarInt(775),
        server_address: "localhost".to_string(),
        server_port: 25565,
        next_state: VarInt(2),
    };
    let _ = roundtrip(&p775);
}

#[test]
fn status_response_exact_bytes_old_and_new() {
    use qexed_protocol::packets::status_response::{
        StatusResponse1_7_2StatusClientbound, StatusResponse1_21_5StatusClientbound,
        StatusResponse1_16_4StatusClientbound, StatusResponse26_4_1StatusClientbound,
    };

    let json = "{\"version\":{\"protocol\":4}}";
    let expected = mcstr(json);
    let p172 = StatusResponse1_7_2StatusClientbound { json_response: json.to_string() };
    assert_eq!(encode(&p172), expected);
    let decoded: StatusResponse1_7_2StatusClientbound = decode(&expected);
    assert_eq!(decoded.json_response, json);

    for pkt_bytes in [
        encode(&StatusResponse1_16_4StatusClientbound { json_response: json.to_string() }),
        encode(&StatusResponse1_21_5StatusClientbound { json_response: json.to_string() }),
        encode(&StatusResponse26_4_1StatusClientbound { json_response: json.to_string() }),
    ] {
        assert_eq!(pkt_bytes, expected);
    }
}

// ─────────────────────────── keep_alive：i32 → VarInt → i64 ───────────────────────────

#[test]
fn keep_alive_type_changes_across_versions() {
    use qexed_protocol::packets::keep_alive::{
        KeepAlive1_12_1PlayServerbound, KeepAlive1_12_2PlayClientbound,
        KeepAlive1_16_4PlayClientbound, KeepAlive1_20_2ConfigurationClientbound,
        KeepAlive1_7_10PlayServerbound, KeepAlive1_7_2PlayClientbound,
        KeepAlive1_8_0PlayClientbound, KeepAlive26_4_1PlayServerbound,
    };

    // 1.7.2–1.7.10（协议 4/5）：i32 大端。
    let p172 = KeepAlive1_7_2PlayClientbound { id: 0x0102_0304_i32 };
    assert_eq!(encode(&p172), vec![0x01, 0x02, 0x03, 0x04]);
    let decoded: KeepAlive1_7_2PlayClientbound = decode(&[0x01, 0x02, 0x03, 0x04]);
    assert_eq!(decoded.id, 0x0102_0304_i32);
    assert_eq!(encode(&KeepAlive1_7_10PlayServerbound { id: -1_i32 }), vec![0xFF; 4]);

    // 1.8.0–1.12.1（协议 47..338）：VarInt。
    let p180 = KeepAlive1_8_0PlayClientbound { id: VarInt(300) };
    assert_eq!(encode(&p180), vec![0xAC, 0x02]);
    let decoded: KeepAlive1_8_0PlayClientbound = decode(&[0xAC, 0x02]);
    assert_eq!(decoded.id, VarInt(300));
    assert_eq!(encode(&KeepAlive1_12_1PlayServerbound { id: VarInt(-1) }), vec![0xFF, 0xFF, 0xFF, 0xFF, 0x0F]);

    // 1.12.2+（协议 340..779）：i64 大端。
    let expected_i64 = vec![0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08];
    let p340 = KeepAlive1_12_2PlayClientbound { id: 0x0102_0304_0506_0708_i64 };
    assert_eq!(encode(&p340), expected_i64);
    let decoded: KeepAlive1_12_2PlayClientbound = decode(&expected_i64);
    assert_eq!(decoded.id, 0x0102_0304_0506_0708_i64);
    assert_eq!(
        encode(&KeepAlive1_16_4PlayClientbound { id: 0x0102_0304_0506_0708_i64 }),
        expected_i64
    );
    assert_eq!(encode(&KeepAlive26_4_1PlayServerbound { id: -1_i64 }), vec![0xFF; 8]);

    // configuration 阶段（1.20.2 起）只有 i64 形态。
    let cfg = KeepAlive1_20_2ConfigurationClientbound { id: 5_i64 };
    assert_eq!(encode(&cfg), vec![0, 0, 0, 0, 0, 0, 0, 5]);
}

// ─────────────────────────── position：1.7 vec3i32 → LegacyPosition → Position ───────────────────────────

#[test]
fn block_destruction_position_layout_changes() {
    use qexed_protocol::packets::block_destruction::{
        BlockDestruction1_14_0PlayClientbound, BlockDestruction1_7_2PlayClientbound,
        BlockDestruction1_8_0PlayClientbound,
    };

    // 1.7.2：location 是 3 × i32。
    let p172 = BlockDestruction1_7_2PlayClientbound {
        entity_id: VarInt(5),
        location: Vec3i32 { x: 1, y: 2, z: 3 },
        destroy_stage: 1,
    };
    let mut expected_172 = vec![0x05];
    expected_172.extend_from_slice(&1_i32.to_be_bytes());
    expected_172.extend_from_slice(&2_i32.to_be_bytes());
    expected_172.extend_from_slice(&3_i32.to_be_bytes());
    expected_172.push(0x01);
    assert_eq!(encode(&p172), expected_172);
    let decoded: BlockDestruction1_7_2PlayClientbound = decode(&expected_172);
    assert_eq!(decoded.location, Vec3i32 { x: 1, y: 2, z: 3 });
    assert_eq!(decoded.destroy_stage, 1);

    // 1.8.0–1.13.2：LegacyPosition（x:26 | y:12 | z:26）。
    let p180 = BlockDestruction1_8_0PlayClientbound {
        entity_id: VarInt(5),
        location: LegacyPosition { x: 1, y: 2, z: 3 },
        destroy_stage: 1,
    };
    let mut expected_180 = vec![0x05];
    expected_180.extend_from_slice(&packed_legacy_position(1, 2, 3).to_be_bytes());
    expected_180.push(0x01);
    assert_eq!(encode(&p180), expected_180);
    let decoded: BlockDestruction1_8_0PlayClientbound = decode(&expected_180);
    assert_eq!(decoded.location, LegacyPosition { x: 1, y: 2, z: 3 });
    // 负坐标还原（整包往返：entity_id + LegacyPosition + destroy_stage）。
    let neg = LegacyPosition { x: -33554432, y: -2048, z: -33554432 };
    let bytes = roundtrip(&BlockDestruction1_8_0PlayClientbound {
        entity_id: VarInt(5),
        location: neg.clone(),
        destroy_stage: 1,
    });
    let decoded: BlockDestruction1_8_0PlayClientbound = decode(&bytes);
    assert_eq!(decoded.location, neg);

    // 1.14.0+：Position（x:26 | z:26 | y:12）。
    let p114 = BlockDestruction1_14_0PlayClientbound {
        entity_id: VarInt(5),
        location: Position { x: 1, y: 2, z: 3 },
        destroy_stage: 1,
    };
    let mut expected_114 = vec![0x05];
    expected_114.extend_from_slice(&packed_position(1, 2, 3).to_be_bytes());
    expected_114.push(0x01);
    assert_eq!(encode(&p114), expected_114);
    let decoded: BlockDestruction1_14_0PlayClientbound = decode(&expected_114);
    assert_eq!(decoded.location, Position { x: 1, y: 2, z: 3 });
    let neg = Position { x: -1, y: -2048, z: -33554432 };
    let bytes = roundtrip(&BlockDestruction1_14_0PlayClientbound {
        entity_id: VarInt(5),
        location: neg.clone(),
        destroy_stage: 1,
    });
    let decoded: BlockDestruction1_14_0PlayClientbound = decode(&bytes);
    assert_eq!(decoded.location, neg);
}

// ─────────────────────────── 字段增删：move_player_pos / client_information ───────────────────────────

#[test]
fn move_player_pos_stance_removed_at_1_9_and_flags_replace_on_ground_at_1_21_2() {
    use qexed_protocol::packets::move_player_pos::{
        MovePlayerPos1_20_2PlayServerbound, MovePlayerPos1_21_2PlayServerbound,
        MovePlayerPos1_7_2PlayServerbound,
    };

    // 1.7.2：x, stance, y, z, onGround（stance 在 x 与 y 之间）。
    let p172 = MovePlayerPos1_7_2PlayServerbound {
        x: 1.0,
        stance: 2.0,
        y: 3.0,
        z: 4.0,
        on_ground: true,
    };
    let mut expected_172 = Vec::new();
    for v in [1.0_f64, 2.0, 3.0, 4.0] {
        expected_172.extend_from_slice(&v.to_be_bytes());
    }
    expected_172.push(0x01);
    assert_eq!(encode(&p172), expected_172);
    let decoded: MovePlayerPos1_7_2PlayServerbound = decode(&expected_172);
    assert_eq!(decoded.x, 1.0);
    assert_eq!(decoded.stance, 2.0);
    assert_eq!(decoded.y, 3.0);
    assert_eq!(decoded.z, 4.0);
    assert!(decoded.on_ground);

    // 1.20.2：x, y, z, onGround（无 stance）。
    let p764 = MovePlayerPos1_20_2PlayServerbound { x: 1.0, y: 3.0, z: 4.0, on_ground: false };
    let mut expected_764 = Vec::new();
    for v in [1.0_f64, 3.0, 4.0] {
        expected_764.extend_from_slice(&v.to_be_bytes());
    }
    expected_764.push(0x00);
    assert_eq!(encode(&p764), expected_764);

    // 1.21.2：x, y, z, flags: u8（onGround 位并入 flags）。
    let p768 = MovePlayerPos1_21_2PlayServerbound { x: 1.0, y: 2.0, z: 3.0, flags: 0x05 };
    let mut expected_768 = Vec::new();
    for v in [1.0_f64, 2.0, 3.0] {
        expected_768.extend_from_slice(&v.to_be_bytes());
    }
    expected_768.push(0x05);
    assert_eq!(encode(&p768), expected_768);
    let decoded: MovePlayerPos1_21_2PlayServerbound = decode(&expected_768);
    assert_eq!(decoded.flags, 0x05);
}

#[test]
fn client_information_play_layout_evolves_from_1_7_to_26_4_1() {
    use qexed_protocol::packets::client_information::{
        ClientInformationConfigurationServerbound26_4_1ConfigurationServerbound,
        ClientInformationPlayServerbound1_21_11PlayServerbound,
        ClientInformationPlayServerbound1_7_2PlayServerbound,
        ClientInformationPlayServerbound1_8_9PlayServerbound,
        ClientInformationPlayServerbound1_9_0PlayServerbound,
    };

    // 1.7.2：locale, viewDistance i8, chatFlags i8, chatColors bool, difficulty u8, showCape bool。
    let p172 = ClientInformationPlayServerbound1_7_2PlayServerbound {
        locale: "en".to_string(),
        view_distance: 8,
        chat_flags: 0,
        chat_colors: true,
        difficulty: 2,
        show_cape: true,
    };
    let mut expected_172 = mcstr("en");
    expected_172.extend_from_slice(&[8, 0, 1, 2, 1]);
    assert_eq!(encode(&p172), expected_172);
    let decoded: ClientInformationPlayServerbound1_7_2PlayServerbound = decode(&expected_172);
    assert_eq!(decoded.locale, "en");
    assert_eq!(decoded.view_distance, 8);
    assert_eq!(decoded.chat_flags, 0);
    assert!(decoded.chat_colors);
    assert_eq!(decoded.difficulty, 2);
    assert!(decoded.show_cape);

    // 1.8.9：难度/showCape 移除，增加 skinParts u8（该版本段声明名为 `skin_parts_v2`：1.9 起同槽位因字段重排独立命名）。
    let p180 = ClientInformationPlayServerbound1_8_9PlayServerbound {
        locale: "en".to_string(),
        view_distance: 8,
        chat_flags: 0,
        chat_colors: true,
        skin_parts_v2: 0x7F,
    };
    let mut expected_180 = mcstr("en");
    expected_180.extend_from_slice(&[8, 0, 1, 0x7F]);
    assert_eq!(encode(&p180), expected_180);

    // 1.9.0：chatFlags 变 VarInt，增加 mainHand。
    let p190 = ClientInformationPlayServerbound1_9_0PlayServerbound {
        locale: "en".to_string(),
        view_distance: 8,
        chat_flags: VarInt(0),
        chat_colors: true,
        skin_parts: 0x7F,
        main_hand: VarInt(1),
    };
    let mut expected_190 = mcstr("en");
    expected_190.extend_from_slice(&[8, 0, 1, 0x7F, 0x01]);
    assert_eq!(encode(&p190), expected_190);

    // 1.21.11：+ enableTextFiltering / enableServerListing / particleStatus。
    let p774 = ClientInformationPlayServerbound1_21_11PlayServerbound {
        locale: "zh_cn".to_string(),
        view_distance: 12,
        chat_flags: VarInt(0),
        chat_colors: true,
        skin_parts: 0x7F,
        main_hand: VarInt(1),
        enable_text_filtering: false,
        enable_server_listing: true,
        particle_status: VarInt(2),
    };
    let mut expected_774 = mcstr("zh_cn");
    expected_774.extend_from_slice(&[12, 0, 1, 0x7F, 0x01, 0, 1, 2]);
    assert_eq!(encode(&p774), expected_774);

    // configuration/serverbound（1.20.2+）无 1.7 的 difficulty/showCape，字段与 play 1.21.3+ 相同。
    let cfg = ClientInformationConfigurationServerbound26_4_1ConfigurationServerbound {
        locale: "en".to_string(),
        view_distance: 8,
        chat_flags: VarInt(0),
        chat_colors: true,
        skin_parts: 0x7F,
        main_hand: VarInt(1),
        enable_text_filtering: false,
        enable_server_listing: true,
        particle_status: VarInt(0),
    };
    let bytes = roundtrip(&cfg);
    assert_eq!(bytes.len(), mcstr("en").len() + 8);
}

// ─────────────────────────── 26.1..26.4.1 变化包 ───────────────────────────

#[test]
fn set_game_rule_and_game_rule_values_26_1_to_26_4_1() {
    use qexed_protocol::packets::game_rule_values::GameRuleValues26_1_2PlayClientbound;
    use qexed_protocol::packets::set_game_rule::{
        SetGameRule26_1_2PlayServerbound, SetGameRule26_4_0PlayServerbound,
        SetGameRule26_4_1PlayServerbound,
    };

    // 26.1：entries: Vec<{name, value}>。
    let p775 = SetGameRule26_1_2PlayServerbound {
        entries: vec![GameRule { name: "pvp".to_string(), value: "true".to_string() }],
    };
    let mut expected_775 = vec![0x01];
    expected_775.extend_from_slice(&mcstr("pvp"));
    expected_775.extend_from_slice(&mcstr("true"));
    assert_eq!(encode(&p775), expected_775);
    let decoded: SetGameRule26_1_2PlayServerbound = decode(&expected_775);
    assert_eq!(decoded.entries, vec![GameRule { name: "pvp".to_string(), value: "true".to_string() }]);

    // game_rule_values（26.1 新增 play/clientbound）：values: Vec<{name, value}>。
    let values = GameRuleValues26_1_2PlayClientbound {
        values: vec![
            GameRule { name: "keep_inventory".to_string(), value: "false".to_string() },
            GameRule { name: "pvp".to_string(), value: "true".to_string() },
        ],
    };
    let mut expected_values = vec![0x02];
    expected_values.extend_from_slice(&mcstr("keep_inventory"));
    expected_values.extend_from_slice(&mcstr("false"));
    expected_values.extend_from_slice(&mcstr("pvp"));
    expected_values.extend_from_slice(&mcstr("true"));
    assert_eq!(encode(&values), expected_values);

    // 26.4（778）：entries: Vec<{rule_key: String, value: String}>（仍为字符串键，与 26.1 md {name, value} 同形）。
    // 依据：ViaVersion Protocol26_4To26_4_1 的 registerServerbound 读新客户端(26.4.1) VAR_INT id、写旧服务端(26.4) STRING key。
    let p778 = SetGameRule26_4_0PlayServerbound {
        entries: vec![GameRuleByKey { rule_key: "keep_inventory".to_string(), value: "true".to_string() }],
    };
    let mut expected_778 = vec![0x01];
    expected_778.extend_from_slice(&mcstr("keep_inventory"));
    expected_778.extend_from_slice(&mcstr("true"));
    assert_eq!(encode(&p778), expected_778);
    let decoded: SetGameRule26_4_0PlayServerbound = decode(&expected_778);
    assert_eq!(
        decoded.entries,
        vec![GameRuleByKey { rule_key: "keep_inventory".to_string(), value: "true".to_string() }]
    );

    // 26.4.1（779）：entries: Vec<{rule_id: VarInt, value: String}>（规则名改注册表 id）。
    let p779 = SetGameRule26_4_1PlayServerbound {
        entries: vec![GameRuleById { rule_id: VarInt(3), value: "false".to_string() }],
    };
    let mut expected_779 = vec![0x01, 0x03];
    expected_779.extend_from_slice(&mcstr("false"));
    assert_eq!(encode(&p779), expected_779);
    let decoded: SetGameRule26_4_1PlayServerbound = decode(&expected_779);
    assert_eq!(decoded.entries, vec![GameRuleById { rule_id: VarInt(3), value: "false".to_string() }]);
}

#[test]
fn transfer_adds_string_map_properties_at_26_4() {
    use qexed_protocol::packets::transfer::{
        TransferConfigurationClientbound1_20_5ConfigurationClientbound,
        TransferConfigurationClientbound26_4_1ConfigurationClientbound,
        TransferPlayClientbound26_1_2PlayClientbound, TransferPlayClientbound26_4_0PlayClientbound,
        TransferPlayClientbound26_4_1PlayClientbound,
    };

    // ≤26.3：host + port。
    let p775 = TransferPlayClientbound26_1_2PlayClientbound {
        host: "mc.example".to_string(),
        port: VarInt(25565),
    };
    let mut expected_old = mcstr("mc.example");
    expected_old.extend_from_slice(&[0xDD, 0xC7, 0x01]); // VarInt(25565) = 0x63DD
    assert_eq!(encode(&p775), expected_old);
    let decoded: TransferPlayClientbound26_1_2PlayClientbound = decode(&expected_old);
    assert_eq!(decoded.host, "mc.example");
    assert_eq!(decoded.port, VarInt(25565));

    // 26.4：尾部追加 properties: Map<String,String>（VarInt 计数 + 每项 key/value 两个 String）。
    let p778 = TransferPlayClientbound26_4_0PlayClientbound {
        host: "mc.example".to_string(),
        port: VarInt(25565),
        properties: StringMap(vec![]),
    };
    let mut expected_empty = expected_old.clone();
    expected_empty.push(0x00);
    assert_eq!(encode(&p778), expected_empty);

    let p779 = TransferPlayClientbound26_4_1PlayClientbound {
        host: "mc.example".to_string(),
        port: VarInt(25565),
        properties: StringMap(vec![("a".to_string(), "b".to_string())]),
    };
    let mut expected_props = expected_old.clone();
    expected_props.push(0x01);
    expected_props.extend_from_slice(&mcstr("a"));
    expected_props.extend_from_slice(&mcstr("b"));
    assert_eq!(encode(&p779), expected_props);
    let decoded: TransferPlayClientbound26_4_1PlayClientbound = decode(&expected_props);
    assert_eq!(decoded.properties, StringMap(vec![("a".to_string(), "b".to_string())]));

    // config/cb：1.20.5 起 host+port；26.4.1 起 + properties。
    let cfg_old = TransferConfigurationClientbound1_20_5ConfigurationClientbound {
        host: "mc.example".to_string(),
        port: VarInt(25565),
    };
    assert_eq!(encode(&cfg_old), expected_old);
    let cfg_new = TransferConfigurationClientbound26_4_1ConfigurationClientbound {
        host: "mc.example".to_string(),
        port: VarInt(25565),
        properties: StringMap(vec![("k1".to_string(), "v1".to_string()), ("k2".to_string(), "".to_string())]),
    };
    let bytes = roundtrip(&cfg_new);
    assert!(bytes.starts_with(&expected_old));
    assert_eq!(bytes[expected_old.len()], 0x02);
}

#[test]
fn spectator_action_optional_var_int_at_26_2_vs_old_spectate_entity() {
    use qexed_protocol::packets::spectate_entity::SpectateEntity26_1_2PlayServerbound;
    use qexed_protocol::packets::spectator_action::{
        SpectatorAction26_2_0PlayServerbound, SpectatorAction26_3_0PlayServerbound,
        SpectatorAction26_4_0PlayServerbound, SpectatorAction26_4_1PlayServerbound,
    };

    // 26.1：spectate_entity 是裸 entityId VarInt。
    let old = SpectateEntity26_1_2PlayServerbound { entity_id: VarInt(42) };
    assert_eq!(encode(&old), vec![0x2A]);

    // 26.2 改名 spectator_action：OptionalInt，0 = 无目标，否则 entityId + 1。
    let none = SpectatorAction26_2_0PlayServerbound { spectate_entity_id: OptionalVarInt(None) };
    assert_eq!(encode(&none), vec![0x00]);
    let some = SpectatorAction26_2_0PlayServerbound {
        spectate_entity_id: OptionalVarInt(Some(VarInt(41))),
    };
    assert_eq!(encode(&some), vec![0x2A]); // 41 + 1 = 42
    let decoded: SpectatorAction26_2_0PlayServerbound = decode(&[0x2A]);
    assert_eq!(decoded.spectate_entity_id, OptionalVarInt(Some(VarInt(41))));

    // 26.3 / 26.4 / 26.4.1 同形。
    for pkt_bytes in [
        encode(&SpectatorAction26_3_0PlayServerbound {
            spectate_entity_id: OptionalVarInt(Some(VarInt(41))),
        }),
        encode(&SpectatorAction26_4_0PlayServerbound {
            spectate_entity_id: OptionalVarInt(Some(VarInt(41))),
        }),
        encode(&SpectatorAction26_4_1PlayServerbound {
            spectate_entity_id: OptionalVarInt(Some(VarInt(41))),
        }),
    ] {
        assert_eq!(pkt_bytes, vec![0x2A]);
    }
}

#[test]
fn swing_punch_and_swing_animation_26_1_to_26_4_1() {
    use qexed_protocol::packets::punch::{Punch26_3_0PlayServerbound, Punch26_4_1PlayServerbound};
    use qexed_protocol::packets::swing::{
        Swing1_7_2PlayServerbound, Swing1_8_0PlayServerbound, Swing1_9_0PlayServerbound,
        Swing26_2_0PlayServerbound,
    };
    use qexed_protocol::packets::swing_animation::{
        SwingAnimation26_3_0PlayClientbound, SwingAnimation26_4_1PlayClientbound,
    };

    // swing（serverbound）：1.7.2 = entityId i32 + animation i8；1.8.0 无字段；1.9+ = hand: VarInt。
    let p172 = Swing1_7_2PlayServerbound { entity_id: 5, animation: 1 };
    assert_eq!(encode(&p172), vec![0, 0, 0, 5, 1]);
    assert_eq!(encode(&Swing1_8_0PlayServerbound {}), Vec::<u8>::new());
    assert_eq!(encode(&Swing1_9_0PlayServerbound { hand: VarInt(1) }), vec![0x01]);
    assert_eq!(encode(&Swing26_2_0PlayServerbound { hand: VarInt(0) }), vec![0x00]);

    // 26.3：serverbound swing 删除，新增 punch（ServerboundPunchPacket 无字段）。
    let _ = decode::<Punch26_3_0PlayServerbound>(&[]);
    assert_eq!(encode(&Punch26_3_0PlayServerbound {}), Vec::<u8>::new());
    assert_eq!(encode(&Punch26_4_1PlayServerbound {}), Vec::<u8>::new());

    // 26.3 clientbound swing_animation：entity_id VarInt + hand VarInt + animation_type VarInt + duration VarInt
    // （Wiki 777 + 26.4.1 官方 ClientboundSwingAnimationPacket / SwingAnimation.STREAM_CODEC）。
    let p777 = SwingAnimation26_3_0PlayClientbound {
        entity_id: VarInt(42),
        hand: VarInt(1),
        animation_type: VarInt(0),
        duration: VarInt(6),
    };
    let expected = vec![0x2A, 0x01, 0x00, 0x06];
    assert_eq!(encode(&p777), expected);
    let decoded: SwingAnimation26_3_0PlayClientbound = decode(&expected);
    assert_eq!(decoded.entity_id, VarInt(42));
    assert_eq!(decoded.hand, VarInt(1));
    assert_eq!(decoded.animation_type, VarInt(0));
    assert_eq!(decoded.duration, VarInt(6));
    let decoded: SwingAnimation26_4_1PlayClientbound = decode(&expected);
    assert_eq!(decoded.animation_type, VarInt(0));
    assert_eq!(decoded.duration, VarInt(6));
}

#[test]
fn post_effects_and_add_transient_block_26_3_and_later() {
    use qexed_protocol::packets::add_transient_block::{
        AddTransientBlock26_3_0PlayClientbound, AddTransientBlock26_4_1PlayClientbound,
    };
    use qexed_protocol::packets::post_effects::{
        PostEffectsConfigurationClientbound26_3_0ConfigurationClientbound,
        PostEffectsConfigurationClientbound26_4_1ConfigurationClientbound,
        PostEffectsPlayClientbound26_3_0PlayClientbound,
        PostEffectsPlayClientbound26_4_1PlayClientbound,
    };

    // post_effects：List<Identifier> → Vec<String>（VarInt 计数 + 每个 String）。
    let mut expected_pe = vec![0x02];
    expected_pe.extend_from_slice(&mcstr("minecraft:blur"));
    expected_pe.extend_from_slice(&mcstr("minecraft:invert"));
    let cfg = PostEffectsConfigurationClientbound26_3_0ConfigurationClientbound {
        post_effects: vec!["minecraft:blur".to_string(), "minecraft:invert".to_string()],
    };
    assert_eq!(encode(&cfg), expected_pe);
    let decoded: PostEffectsConfigurationClientbound26_3_0ConfigurationClientbound = decode(&expected_pe);
    assert_eq!(decoded.post_effects.len(), 2);
    assert_eq!(decoded.post_effects[1], "minecraft:invert");
    let play = PostEffectsPlayClientbound26_3_0PlayClientbound {
        post_effects: vec!["minecraft:blur".to_string(), "minecraft:invert".to_string()],
    };
    assert_eq!(encode(&play), expected_pe);
    // 26.4.1 仍同形。
    let cfg_new = PostEffectsConfigurationClientbound26_4_1ConfigurationClientbound {
        post_effects: vec!["minecraft:blur".to_string(), "minecraft:invert".to_string()],
    };
    assert_eq!(encode(&cfg_new), expected_pe);
    let play_new = PostEffectsPlayClientbound26_4_1PlayClientbound {
        post_effects: vec!["minecraft:blur".to_string(), "minecraft:invert".to_string()],
    };
    assert_eq!(encode(&play_new), expected_pe);

    // add_transient_block：pos: Position(64bit) + block_state: VarInt。
    let mut expected_atb = packed_position(1, 2, 3).to_be_bytes().to_vec();
    expected_atb.extend_from_slice(&varint(100));
    let atb = AddTransientBlock26_3_0PlayClientbound {
        pos: Position { x: 1, y: 2, z: 3 },
        block_state: VarInt(100),
    };
    assert_eq!(encode(&atb), expected_atb);
    let decoded: AddTransientBlock26_3_0PlayClientbound = decode(&expected_atb);
    assert_eq!(decoded.pos, Position { x: 1, y: 2, z: 3 });
    assert_eq!(decoded.block_state, VarInt(100));
    let atb_new = AddTransientBlock26_4_1PlayClientbound {
        pos: Position { x: 1, y: 2, z: 3 },
        block_state: VarInt(100),
    };
    assert_eq!(encode(&atb_new), expected_atb);
}

#[test]
fn add_entity_motion_26_4_low_precision_vector_is_lossless() {
    use qexed_protocol::packets::add_entity_motion::{
        AddEntityMotion26_4_0PlayClientbound, AddEntityMotion26_4_1PlayClientbound,
    };

    // 零向量编码形态：单字节 0x00。
    let zero = AddEntityMotion26_4_0PlayClientbound {
        id: VarInt(7),
        impulse: LowPrecisionVector(vec![0x00]),
    };
    assert_eq!(encode(&zero), vec![0x07, 0x00]);
    let decoded: AddEntityMotion26_4_0PlayClientbound = decode(&[0x07, 0x00]);
    assert_eq!(decoded.id, VarInt(7));
    assert_eq!(decoded.impulse, LowPrecisionVector(vec![0x00]));

    // 非零形态 = 6 字节：first u8 + second u8 + remaining u32（大端）。
    // 与 ViaVersion LowPrecisionVectorType 一致：read = UNSIGNED_BYTE + UNSIGNED_BYTE + UNSIGNED_INT，
    // write = writeByte(packed) + writeByte(packed >> 8) + writeInt(packed >> 16)。
    // first = 0x03（bit2=0：无 VarInt 扩展），second = 0x12，remaining = 0x3456789A。
    let six = AddEntityMotion26_4_1PlayClientbound {
        id: VarInt(300),
        impulse: LowPrecisionVector(vec![0x03, 0x12, 0x34, 0x56, 0x78, 0x9A]),
    };
    let mut expected_six = varint(300);
    expected_six.extend_from_slice(&[0x03, 0x12, 0x34, 0x56, 0x78, 0x9A]);
    assert_eq!(expected_six.len(), varint(300).len() + 6, "non-zero LOW_PRECISION_VECTOR must be 6 bytes");
    assert_eq!(encode(&six), expected_six);
    // decode 消费完全部字节（含 6 字节向量），再编码字节一致。
    let decoded: AddEntityMotion26_4_1PlayClientbound = decode(&expected_six);
    assert_eq!(decoded.id, VarInt(300));
    assert_eq!(decoded.impulse, LowPrecisionVector(vec![0x03, 0x12, 0x34, 0x56, 0x78, 0x9A]));
    assert_eq!(encode(&decoded), expected_six);

    // 续位形态 = 6 字节 + VarInt 扩展：first=0x07（bit2=1 置位），second=0x00，remaining=0x00000001，
    // 再跟扩展 scale 的 VarInt [0x02] → 共 7 字节。
    let seven = AddEntityMotion26_4_0PlayClientbound {
        id: VarInt(1),
        impulse: LowPrecisionVector(vec![0x07, 0x00, 0x00, 0x00, 0x00, 0x01, 0x02]),
    };
    let expected_seven = vec![0x01, 0x07, 0x00, 0x00, 0x00, 0x00, 0x01, 0x02];
    assert_eq!(encode(&seven), expected_seven);
    let decoded: AddEntityMotion26_4_0PlayClientbound = decode(&expected_seven);
    assert_eq!(
        decoded.impulse,
        LowPrecisionVector(vec![0x07, 0x00, 0x00, 0x00, 0x00, 0x01, 0x02])
    );

    // 续位形态 + 多字节 VarInt 扩展（0x80 0x01）：6 + 2 = 8 字节向量，仍按原始字节无损往返。
    let eight = AddEntityMotion26_4_1PlayClientbound {
        id: VarInt(7),
        impulse: LowPrecisionVector(vec![0x0F, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x01]),
    };
    let mut expected_eight = vec![0x07];
    expected_eight.extend_from_slice(&[0x0F, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x01]);
    assert_eq!(encode(&eight), expected_eight);
    let decoded: AddEntityMotion26_4_1PlayClientbound = decode(&expected_eight);
    assert_eq!(
        decoded.impulse,
        LowPrecisionVector(vec![0x0F, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x01])
    );
}

#[test]
fn add_entity_26_4_1_matches_play_world_golden() {
    use qexed_protocol::packets::add_entity::AddEntity26_4_1PlayClientbound;

    let packet = AddEntity26_4_1PlayClientbound {
        entity_id: VarInt(42),
        object_uuid: Uuid::from_u128(0x0011_2233_4455_6677_8899_aabb_ccdd_eeff),
        entity_type: VarInt(145),
        x: 1.5,
        y: 64.0,
        z: 2.5,
        velocity: LowPrecisionVector(vec![0x00]),
        pitch: -128,
        yaw: 0,
        head_pitch: -128,
        object_data: VarInt(0),
    };
    let golden = [
        0x2a, 0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd,
        0xee, 0xff, 0x91, 0x01, 0x3f, 0xf8, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x40, 0x50, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x40, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80,
        0x00, 0x80, 0x00,
    ];
    assert_eq!(encode(&packet), golden);
    let decoded: AddEntity26_4_1PlayClientbound = decode(&golden);
    assert_eq!(decoded.entity_id, VarInt(42));
    assert_eq!(decoded.object_uuid, packet.object_uuid);
    assert_eq!(decoded.entity_type, VarInt(145));
    assert_eq!(decoded.x, 1.5);
    assert_eq!(decoded.y, 64.0);
    assert_eq!(decoded.z, 2.5);
    assert_eq!(decoded.velocity, LowPrecisionVector(vec![0x00]));
    assert_eq!(decoded.pitch, -128);
    assert_eq!(decoded.yaw, 0);
    assert_eq!(decoded.head_pitch, -128);
    assert_eq!(decoded.object_data, VarInt(0));
}

#[test]
fn low_precision_vector_codec_matches_viaversion_layout() {
    use qexed_protocol::net_extra::LowPrecisionVector;

    // 零向量：1 字节 0x00。
    let zero: LowPrecisionVector = decode(&[0x00]);
    assert_eq!(zero, LowPrecisionVector(vec![0x00]));
    assert_eq!(encode(&LowPrecisionVector(vec![0x00])), vec![0x00]);

    // 非零形态：6 字节（first u8 + second u8 + remaining u32 BE），decode 必须恰好消费 6 字节
    // （`decode` 辅助函数断言 remaining == 0，4 字节实现会在此报「decoder must consume all bytes」）。
    let six: LowPrecisionVector = decode(&[0x03, 0x12, 0x34, 0x56, 0x78, 0x9A]);
    assert_eq!(six.0.len(), 6);
    assert_eq!(encode(&six), vec![0x03, 0x12, 0x34, 0x56, 0x78, 0x9A]);

    // 续位形态：6 字节 + VarInt 扩展（单字节 0x02）。
    let cont: LowPrecisionVector = decode(&[0x07, 0x00, 0x00, 0x00, 0x00, 0x01, 0x02]);
    assert_eq!(cont.0, vec![0x07, 0x00, 0x00, 0x00, 0x00, 0x01, 0x02]);
    assert_eq!(encode(&cont), vec![0x07, 0x00, 0x00, 0x00, 0x00, 0x01, 0x02]);

    // 续位形态 + 两字节 VarInt 扩展（0x80 0x01）：6 + 2 = 8 字节。
    let cont2: LowPrecisionVector = decode(&[0x07, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x01]);
    assert_eq!(cont2.0, vec![0x07, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x01]);
}

#[test]
fn projectile_power_vec3f64_to_f64_at_1_21() {
    use qexed_protocol::packets::projectile_power::{
        ProjectilePower1_20_5PlayClientbound, ProjectilePower1_21_0PlayClientbound,
    };

    // 1.20.5 / 1.20.6：power: Vec3<f64>。
    let old = ProjectilePower1_20_5PlayClientbound {
        id: VarInt(9),
        power: Vec3f64 { x: 1.0, y: 2.0, z: 3.0 },
    };
    let mut expected_old = vec![0x09];
    for v in [1.0_f64, 2.0, 3.0] {
        expected_old.extend_from_slice(&v.to_be_bytes());
    }
    assert_eq!(encode(&old), expected_old);
    let decoded: ProjectilePower1_20_5PlayClientbound = decode(&expected_old);
    assert_eq!(decoded.power, Vec3f64 { x: 1.0, y: 2.0, z: 3.0 });

    // 1.21.0：power 换成 acceleration_power: f64。
    let new = ProjectilePower1_21_0PlayClientbound { id: VarInt(9), acceleration_power: 0.5 };
    let mut expected_new = vec![0x09];
    expected_new.extend_from_slice(&0.5_f64.to_be_bytes());
    assert_eq!(encode(&new), expected_new);
    let decoded: ProjectilePower1_21_0PlayClientbound = decode(&expected_new);
    assert_eq!(decoded.acceleration_power, 0.5);
}

// ─────────────────────────── empty（真空包）与 opaque（RestBuffer 无损） ───────────────────────────

#[test]
fn empty_packets_roundtrip_across_versions() {
    use qexed_protocol::packets::bundle_delimiter::{
        BundleDelimiter1_19_4PlayClientbound, BundleDelimiter26_4_1PlayClientbound,
    };
    use qexed_protocol::packets::clear_dialog::{
        ClearDialogConfigurationClientbound26_4_1ConfigurationClientbound,
        ClearDialogPlayClientbound26_4_1PlayClientbound,
    };
    use qexed_protocol::packets::client_tick_end::ClientTickEnd26_4_1PlayServerbound;
    use qexed_protocol::packets::finish_configuration::{
        FinishConfigurationConfigurationClientbound26_4_1ConfigurationClientbound,
        FinishConfigurationConfigurationServerbound26_4_1ConfigurationServerbound,
    };
    use qexed_protocol::packets::reset_chat::ResetChat26_4_1ConfigurationClientbound;
    use qexed_protocol::packets::start_configuration::StartConfiguration26_4_1PlayClientbound;

    let _ = decode::<BundleDelimiter1_19_4PlayClientbound>(&[]);
    let _ = decode::<BundleDelimiter26_4_1PlayClientbound>(&[]);
    let _ = decode::<ClearDialogConfigurationClientbound26_4_1ConfigurationClientbound>(&[]);
    let _ = decode::<ClearDialogPlayClientbound26_4_1PlayClientbound>(&[]);
    let _ = decode::<ClientTickEnd26_4_1PlayServerbound>(&[]);
    let _ = decode::<FinishConfigurationConfigurationClientbound26_4_1ConfigurationClientbound>(&[]);
    let _ = decode::<FinishConfigurationConfigurationServerbound26_4_1ConfigurationServerbound>(&[]);
    let _ = decode::<ResetChat26_4_1ConfigurationClientbound>(&[]);
    let _ = decode::<StartConfiguration26_4_1PlayClientbound>(&[]);

    assert_eq!(encode(&BundleDelimiter1_19_4PlayClientbound {}), Vec::<u8>::new());
    assert_eq!(encode(&BundleDelimiter26_4_1PlayClientbound {}), Vec::<u8>::new());
    assert_eq!(encode(&ResetChat26_4_1ConfigurationClientbound {}), Vec::<u8>::new());
    assert_eq!(encode(&StartConfiguration26_4_1PlayClientbound {}), Vec::<u8>::new());
    assert_eq!(encode(&ClientTickEnd26_4_1PlayServerbound {}), Vec::<u8>::new());
    assert_eq!(
        encode(&FinishConfigurationConfigurationClientbound26_4_1ConfigurationClientbound {}),
        Vec::<u8>::new()
    );
    assert_eq!(
        encode(&FinishConfigurationConfigurationServerbound26_4_1ConfigurationServerbound {}),
        Vec::<u8>::new()
    );
}

#[test]
fn previously_opaque_packets_roundtrip_typed() {
    use qexed_packet::net_types::VarInt;
    use qexed_protocol::packets::commands::{CommandsPlayClientbound1_13_0PlayClientbound, CommandsPlayClientbound1_21_6PlayClientbound};
    use qexed_protocol::packets::custom_report_details::CustomReportDetailsPlayClientbound26_4_1PlayClientbound;
    use qexed_protocol::packets::explode::{Explode1_7_2PlayClientbound, Explode26_4_1PlayClientbound};
    use qexed_protocol::packets::set_entity_data::SetEntityData26_1_2PlayClientbound;

    // custom_report_details（1.21+）已类型化为 Vec<ReportDetail>（key/value 字符串）。
    let report = CustomReportDetailsPlayClientbound26_4_1PlayClientbound {
        details: vec![ReportDetail {
            key: "reason".to_string(),
            value: "中文详情".to_string(),
        }],
    };
    let report_bytes = encode(&report);
    let decoded: CustomReportDetailsPlayClientbound26_4_1PlayClientbound = decode(&report_bytes);
    assert_eq!(decoded.details, report.details);
    assert_eq!(roundtrip(&report), report_bytes);

    // commands：空节点数组 + rootIndex。
    let empty = CommandsPlayClientbound1_13_0PlayClientbound { nodes: vec![], root_index: VarInt(0) };
    assert_eq!(encode(&empty), vec![0x00, 0x00]);
    let decoded: CommandsPlayClientbound1_21_6PlayClientbound = decode(&[0x00, 0x00]);
    assert_eq!(decoded.root_index, VarInt(0));
    assert_eq!(roundtrip(&decoded), vec![0x00, 0x00]);

    // explode：1.7.2 与 26.4.1 已按历史/Wiki/官方字节码逐字段类型化。
    let e_old = Explode1_7_2PlayClientbound {
        x: 1.0, y: 2.0, z: 3.0, radius: 4.0, affected_block_offsets: vec![],
        player_motion_x: 0.0, player_motion_y: 0.0, player_motion_z: 0.0,
    };
    let bytes_old = encode(&e_old);
    let d_old: Explode1_7_2PlayClientbound = decode(&bytes_old);
    assert_eq!((d_old.x, d_old.y, d_old.z, d_old.radius), (1.0, 2.0, 3.0, 4.0));
    assert_eq!(encode(&d_old), bytes_old);
    let e_new = Explode26_4_1PlayClientbound { body: Default::default() };
    assert_eq!(roundtrip(&e_new), encode(&e_new));

    // entityMetadata：空元数据以 0xFF（1.13+）结束。
    let entity = SetEntityData26_1_2PlayClientbound {
        entity_id: VarInt(42),
        metadata: Box::default(),
    };
    assert_eq!(encode(&entity), vec![0x2A, 0xFF]);
    let d_entity: SetEntityData26_1_2PlayClientbound = decode(&[0x2A, 0xFF]);
    assert_eq!(d_entity.entity_id, VarInt(42));
    assert_eq!(encode(&d_entity), vec![0x2A, 0xFF]);
}

#[test]
fn typed_and_opaque_representatives_implement_packet() {
    assert_packet::<qexed_protocol::packets::keep_alive::KeepAlive1_7_2PlayClientbound>();
    assert_packet::<qexed_protocol::packets::keep_alive::KeepAlive26_4_1PlayServerbound>();
    assert_packet::<qexed_protocol::packets::block_destruction::BlockDestruction1_8_0PlayClientbound>();
    assert_packet::<qexed_protocol::packets::block_destruction::BlockDestruction1_14_0PlayClientbound>();
    assert_packet::<qexed_protocol::packets::set_game_rule::SetGameRule26_4_1PlayServerbound>();
    assert_packet::<qexed_protocol::packets::transfer::TransferPlayClientbound26_4_1PlayClientbound>();
    assert_packet::<qexed_protocol::packets::spectator_action::SpectatorAction26_2_0PlayServerbound>();
    assert_packet::<qexed_protocol::packets::punch::Punch26_3_0PlayServerbound>();
    assert_packet::<qexed_protocol::packets::post_effects::PostEffectsPlayClientbound26_3_0PlayClientbound>();
    assert_packet::<qexed_protocol::packets::swing_animation::SwingAnimation26_3_0PlayClientbound>();
    assert_packet::<qexed_protocol::packets::add_entity_motion::AddEntityMotion26_4_0PlayClientbound>();
    assert_packet::<qexed_protocol::packets::add_transient_block::AddTransientBlock26_3_0PlayClientbound>();
    assert_packet::<qexed_protocol::packets::apply_options::ApplyOptions26_4_0LoginClientbound>();
    assert_packet::<qexed_protocol::packets::options_applied::OptionsApplied26_4_0LoginServerbound>();
    // opaque 也是真实 Packet 实现：
    assert_packet::<qexed_protocol::packets::explode::Explode26_4_1PlayClientbound>();
    assert_packet::<qexed_protocol::packets::commands::CommandsPlayClientbound26_4_1PlayClientbound>();
    // 未使用到的辅助类型在其它包里被用到（避免 dead_code 误报，同时固定类型存在）：
    let _ = GameProfile::default();
    let _ = ByteArray::default();
    let _: Uuid = Uuid::nil();
}
