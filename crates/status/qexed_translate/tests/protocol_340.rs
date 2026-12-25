//! 340（1.12.2）`ProtocolStep340` 逐包字节级验收（779 权威基准 → 1.12.2 Play）。
//!
//! 所有期望 hex 为独立字面量，来源：`notes-340-projections.md` §1/§2.2/§3 与
//! `md_1.12.2_protocol.json`；不复用被测实现生成期望值。

use bytes::BytesMut;
use qexed_network::PacketTranslator;
use qexed_packet_id_table::{Direction, Stage, packet_name_of_id, packets, protocol_id_of_packet};
use qexed_translate::{
    CLIENTBOUND_PROJECTORS, NetworkTranslator, ProtocolStep, ProtocolStep340,
    SERVERBOUND_UPGRADERS, TranslatedPacket, TranslationChain, TranslationContext,
};

fn id_of(protocol: i32, stage: Stage, direction: Direction, name: &str) -> Option<i32> {
    protocol_id_of_packet(protocol as u32, stage, direction, name)
}

fn frame_of(id: i32, body: &[u8]) -> BytesMut {
    let mut frame = BytesMut::new();
    qexed_network::write_varint(id, &mut frame);
    frame.extend_from_slice(body);
    frame
}

fn write_varint(buf: &mut Vec<u8>, value: i32) {
    let mut v = value as u32;
    loop {
        let mut byte = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 {
            byte |= 0x80;
        }
        buf.push(byte);
        if v == 0 {
            break;
        }
    }
}

fn write_string(buf: &mut Vec<u8>, text: &str) {
    write_varint(buf, text.len() as i32);
    buf.extend_from_slice(text.as_bytes());
}

fn hex_bytes(hex: &str) -> Vec<u8> {
    let cleaned: String = hex.chars().filter(|c| !c.is_whitespace()).collect();
    assert_eq!(cleaned.len() % 2, 0);
    (0..cleaned.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&cleaned[i..i + 2], 16).unwrap())
        .collect()
}

/// 独立字面量：779 Play `minecraft:login` 61B（maxPlayers=20，26.4.1 真机 golden）。
const LOGIN_779_61B: &[u8] = &[
    0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x13, 0x6d, 0x69, 0x6e, 0x65, 0x63, 0x72, 0x61, 0x66,
    0x74, 0x3a, 0x6f, 0x76, 0x65, 0x72, 0x77, 0x6f, 0x72, 0x6c, 0x64, 0x14, 0x0a, 0x0a, 0x00,
    0x01, 0x00, 0x00, 0x13, 0x6d, 0x69, 0x6e, 0x65, 0x63, 0x72, 0x61, 0x66, 0x74, 0x3a, 0x6f,
    0x76, 0x65, 0x72, 0x77, 0x6f, 0x72, 0x6c, 0x64, 0x01, 0x00, 0x00, 0x00, 0x00, 0x3f, 0x01,
    0x00,
];

/// 独立字面量：340 Join Game（CB 35=0x23，20B 载荷）golden。
const LOGIN_340_20B: &[u8] =
    &[0, 0, 0, 1, 1, 0, 0, 0, 0, 2, 20, 7, b'd', b'e', b'f', b'a', b'u', b'l', b't', 0];
const LOGIN_340_FRAME: &[u8] = &[
    0x23, 0, 0, 0, 1, 1, 0, 0, 0, 0, 2, 20, 7, b'd', b'e', b'f', b'a', b'u', b'l', b't', 0,
];

/// 独立字面量：779 `player_position` 61B（id=1, y=64.0, flags=0）。
fn player_position_779_61b(id: i32, flags: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(61);
    write_varint(&mut out, id);
    for value in [0.0_f64, 64.0, 0.0, 0.0, 0.0, 0.0] {
        out.extend_from_slice(&value.to_bits().to_be_bytes());
    }
    out.extend_from_slice(&[0_u8; 8]); // yaw, pitch
    out.extend_from_slice(&flags.to_be_bytes());
    assert_eq!(out.len(), 61);
    out
}

/// 独立字面量：340 `player_position`（CB 47=0x2f，34B 载荷，teleportId=1）golden。
const PLAYER_POSITION_340_FRAME: &[u8] = &[
    0x2f, // CB id 47
    0, 0, 0, 0, 0, 0, 0, 0, // x = 0
    0x40, 0x50, 0, 0, 0, 0, 0, 0, // y = 64.0 (f64 BE)
    0, 0, 0, 0, 0, 0, 0, 0, // z = 0
    0, 0, 0, 0, 0, 0, 0, 0, // yaw, pitch
    0, // flags
    1, // teleportId
];

/// 13 个 779 基准帧 → 340 CB ID 独立期望表（notes-340-projections.md §3.5）。
const EXPECTED_CB_IDS: &[(&str, i32, i32)] = &[
    ("minecraft:login", 51, 35),
    ("minecraft:player_position", 74, 47),
    ("minecraft:level_chunk_with_light", 47, 32),
    ("minecraft:set_default_spawn_position", 100, 70),
    ("minecraft:player_abilities", 66, 44),
    ("minecraft:set_health", 107, 65),
    ("minecraft:set_held_slot", 108, 58),
    ("minecraft:custom_payload", 25, 24),
    ("minecraft:keep_alive", 46, 31),
    ("minecraft:entity_event", 35, 27),
    ("minecraft:container_set_content", 19, 20),
    ("minecraft:player_info_update", 72, 46),
    ("minecraft:game_event", 40, 30),
];

fn translate_outbound(chain: &TranslationChain, name: &str, body: &[u8]) -> BytesMut {
    let mut ctx = TranslationContext::new(340);
    let frame = frame_of(id_of(779, Stage::Play, Direction::Clientbound, name).unwrap(), body);
    let mut packet = TranslatedPacket::from_frame(frame, 779, Stage::Play, Direction::Clientbound)
        .expect("from_frame 779");
    chain.translate_clientbound(&mut packet, &mut ctx).unwrap();
    assert!(!packet.skipped, "{name} must not be dropped");
    packet.to_frame(340).unwrap()
}

#[test]
fn chain_excluding_has_41_hops_with_real_step_at_340_393() {
    let chain = ProtocolStep340::chain_excluding();
    let path = chain.find_path(340, 779).unwrap();
    assert_eq!(path.len(), 41, "find_path(340, 779) must be 41 hops");
    let from_steps = chain.steps_from(340);
    assert_eq!(from_steps.len(), 1);
    assert_eq!((from_steps[0].from_version(), from_steps[0].to_version()), (340, 393));
    assert!(path.first().unwrap().to_version() == 393);
    assert_eq!(
        path.iter()
            .filter(|s| s.from_version() == 340 && s.to_version() == 393)
            .count(),
        1
    );

    // 守卫：对 764..=779 上下文本跳不改变任何帧。
    for protocol in 764..=779 {
        let mut ctx = TranslationContext::new(protocol);
        let mut packet = TranslatedPacket::new(
            "minecraft:login",
            Stage::Play,
            Direction::Clientbound,
            BytesMut::from(LOGIN_779_61B),
        );
        ProtocolStep340::new()
            .translate_clientbound(&mut packet, &mut ctx)
            .unwrap();
        assert!(!packet.skipped);
        assert_eq!(&packet.payload[..], LOGIN_779_61B, "protocol {protocol} guard");
    }
}

#[test]
fn id_name_bijection_for_13_baseline_frames() {
    assert_eq!(CLIENTBOUND_PROJECTORS.len(), 13);
    for &(name, id_779, id_340) in EXPECTED_CB_IDS {
        assert_eq!(id_of(779, Stage::Play, Direction::Clientbound, name), Some(id_779));
        assert_eq!(id_of(340, Stage::Play, Direction::Clientbound, name), Some(id_340));
        assert_eq!(packet_name_of_id(340, Stage::Play, Direction::Clientbound, id_340), Some(name));
        assert!(CLIENTBOUND_PROJECTORS.contains(&name));
    }
}

#[test]
fn login_61b_to_20b_golden_and_variations() {
    let chain = ProtocolStep340::chain_excluding();
    let frame = translate_outbound(&chain, "minecraft:login", LOGIN_779_61B);
    assert_eq!(&frame[..], LOGIN_340_FRAME, "340 Join Game golden frame");
    assert_eq!(&frame[1..], LOGIN_340_20B);
    assert!(!frame.windows(19).any(|w| w == b"minecraft:overworld"));

    // maxPlayers=42 → 第 11 字节 0x2a
    let mut login42 = LOGIN_779_61B.to_vec();
    login42[26] = 42;
    let frame = translate_outbound(&chain, "minecraft:login", &login42);
    assert_eq!(frame[11], 42);

    // hardcore=1 → gameMode bit3 置位（0x09）
    let mut hardcore = LOGIN_779_61B.to_vec();
    hardcore[4] = 1;
    let frame = translate_outbound(&chain, "minecraft:login", &hardcore);
    assert_eq!(frame[5], 0x09);

    // dimension="minecraft:the_nether" → dimension=-1，levelType 仍为 "default"
    let mut patched = Vec::new();
    patched.extend_from_slice(&LOGIN_779_61B[..33]);
    write_string(&mut patched, "minecraft:the_nether");
    patched.extend_from_slice(&LOGIN_779_61B[53..]);
    assert_eq!(patched.len(), 62);
    let frame = translate_outbound(&chain, "minecraft:login", &patched);
    assert_eq!(&frame[6..10], &(-1_i32).to_be_bytes());
    assert_eq!(frame[12], 7);
    assert_eq!(&frame[13..20], b"default");
}

#[test]
fn player_position_61b_to_34b_golden_and_flags() {
    let chain = ProtocolStep340::chain_excluding();
    let body = player_position_779_61b(1, 0);
    let frame = translate_outbound(&chain, "minecraft:player_position", &body);
    assert_eq!(&frame[..], PLAYER_POSITION_340_FRAME);
    assert_eq!(frame.len(), 35);

    let body = player_position_779_61b(7, 0x1f);
    let frame = translate_outbound(&chain, "minecraft:player_position", &body);
    assert_eq!(frame[33], 0x1f);
    assert_eq!(frame[34], 7);

    let body = player_position_779_61b(7, 0x100);
    let frame = translate_outbound(&chain, "minecraft:player_position", &body);
    assert_eq!(frame[33], 0, "仅保留低 5 位");

    // 60B 输入必须被 FrameDecode 拒绝（防止漏读 id 造成错位）
    let mut ctx = TranslationContext::new(340);
    let short = frame_of(
        id_of(779, Stage::Play, Direction::Clientbound, "minecraft:player_position").unwrap(),
        &body[1..],
    );
    let mut packet = TranslatedPacket::from_frame(short, 779, Stage::Play, Direction::Clientbound)
        .unwrap();
    assert!(matches!(
        chain.translate_clientbound(&mut packet, &mut ctx),
        Err(qexed_translate::TranslateError::FrameDecode(_))
    ));
}

#[test]
fn chunk_projection_golden_1_12_2() {
    let chain = ProtocolStep340::chain_excluding();
    let frame = translate_outbound(&chain, "minecraft:level_chunk_with_light", &[0_u8; 16]);
    assert_eq!(frame[0], 32, "340 CB level_chunk_with_light id=32");
    let body = &frame[1..];
    assert_eq!(body.len(), 82_704);
    assert_eq!(&body[0..8], &[0; 8]); // x, z
    assert_eq!(body[8], 1); // groundUp
    let mut cursor = 9;
    let read_varint = |body: &[u8], cursor: &mut usize| -> i32 {
        let mut v = 0_i32;
        for i in 0..5 {
            let b = body[*cursor];
            *cursor += 1;
            v |= ((b & 0x7f) as i32) << (7 * i);
            if b & 0x80 == 0 {
                return v;
            }
        }
        panic!("bad varint");
    };
    assert_eq!(read_varint(body, &mut cursor), 0xFFFF); // bitMap
    assert_eq!(read_varint(body, &mut cursor), 82_688); // chunkData length
    assert_eq!(body.len() - cursor - 1, 82_688, "chunkData + blockEntities");
    for section in body[cursor..cursor + 16 * 5_120].chunks(5_120) {
        assert_eq!(section.len(), 5_120);
        assert!(section[..4096].iter().all(|&b| b == 0));
        assert!(section[4096..].iter().all(|&b| b == 0xFF));
    }
    assert!(body[cursor + 16 * 5_120..cursor + 16 * 5_120 + 512]
        .iter()
        .all(|&b| b == 0)); // heightmap
    assert!(body[cursor + 16 * 5_120 + 512..cursor + 82_688]
        .iter()
        .all(|&b| b == 1)); // biomes = plains
    assert_eq!(body[body.len() - 1], 0); // blockEntities count
}

#[test]
fn remaining_nine_baseline_projections_golden() {
    use qexed_translate::TranslationStats;

    let chain = ProtocolStep340::chain_excluding();
    let expected: Vec<(&str, Vec<u8>, Vec<u8>)> = vec![
        (
            "minecraft:set_default_spawn_position",
            hex_bytes("136d696e6563726166743a6f766572776f726c6400000000000000400000000000000000"),
            vec![0, 0, 0, 0, 0, 0, 0, 0x40],
        ),
        (
            "minecraft:player_abilities",
            hex_bytes("003d4ccccd3dcccccd"),
            hex_bytes("003d4ccccd3dcccccd"),
        ),
        (
            "minecraft:set_health",
            hex_bytes("41a000001440a00000"),
            hex_bytes("41a000001440a00000"),
        ),
        ("minecraft:set_held_slot", vec![0], vec![0]),
        (
            "minecraft:custom_payload",
            hex_bytes("084d437c4272616e6405717565786564"),
            hex_bytes("084d437c4272616e6405717565786564"),
        ),
        (
            "minecraft:keep_alive",
            hex_bytes("0000000000000000"),
            hex_bytes("0000000000000000"),
        ),
        ("minecraft:entity_event", hex_bytes("000000011c"), hex_bytes("000000011c")),
        (
            "minecraft:container_set_content",
            vec![0, 0, 0, 0],
            vec![0, 0, 0],
        ),
        ("minecraft:player_info_update", vec![0, 0], vec![0, 0]),
        ("minecraft:game_event", hex_bytes("033f800000"), hex_bytes("033f800000")),
    ];
    assert_eq!(expected.len(), 10);
    for (name, input, want) in &expected {
        let frame = translate_outbound(&chain, name, input);
        assert_eq!(&frame[1..], want.as_slice(), "340 projection golden for {name}");
    }

    // minecraft:brand 通道改写
    let mut brand = Vec::new();
    write_string(&mut brand, "minecraft:brand");
    write_string(&mut brand, "qexed");
    let frame = translate_outbound(&chain, "minecraft:custom_payload", &brand);
    assert!(frame.windows(8).any(|w| w == b"MC|Brand"));
    assert!(!frame.windows(16).any(|w| w == b"minecraft:brand"));

    // bungeecord:main -> BungeeCord（1.12.2 无命名空间通道），载荷原样透传。
    let mut channel = Vec::new();
    write_string(&mut channel, "bungeecord:main");
    channel.extend_from_slice(b"\x00\x07Connect\x00\x05lobby");
    let frame = translate_outbound(&chain, "minecraft:custom_payload", &channel);
    assert!(frame.windows(10).any(|w| w == b"BungeeCord"));
    assert!(!frame.windows(15).any(|w| w == b"bungeecord:main"));
    assert!(frame.windows(16).any(|w| w == b"\x00\x07Connect\x00\x05lobby"));

    // set_held_slot 越界、非空 inventory/player_info 列表须 skip + record_dropped
    for (name, input) in [
        ("minecraft:set_held_slot", vec![0x80, 0x01]),
        ("minecraft:container_set_content", vec![0, 0, 1, 0]),
        ("minecraft:player_info_update", vec![0, 1]),
    ] {
        let mut ctx = TranslationContext::new(340);
        let frame = frame_of(id_of(779, Stage::Play, Direction::Clientbound, name).unwrap(), &input);
        let mut packet = TranslatedPacket::from_frame(frame, 779, Stage::Play, Direction::Clientbound)
            .unwrap();
        chain.translate_clientbound(&mut packet, &mut ctx).unwrap();
        assert!(packet.skipped, "{name} must skip");
        assert_eq!(ctx.stats, TranslationStats { packets_dropped: 1, ..Default::default() });
    }
}

#[test]
fn drop_policy_all_non_whitelisted_names() {
    let chain = ProtocolStep340::chain_excluding();
    let translator = NetworkTranslator::with_chain_for_stage(340, chain, Stage::Play);

    let cb_779 = packets(779, Stage::Play, Direction::Clientbound);
    assert_eq!(cb_779.len(), 145);
    let mut dropped_cb = 0_u64;
    for entry in cb_779 {
        if CLIENTBOUND_PROJECTORS.contains(&entry.name) {
            continue;
        }
        let out = translator
            .translate_outbound(frame_of(entry.protocol_id, &[0_u8; 4]))
            .expect("translate_outbound must not error");
        assert!(out.is_none(), "779-only/incompatible CB {} must drop", entry.name);
        dropped_cb += 1;
    }
    assert_eq!(dropped_cb, 132);
    assert_eq!(translator.context().stats.packets_dropped, 132);

    let sb_340 = packets(340, Stage::Play, Direction::Serverbound);
    assert_eq!(sb_340.len(), 33);
    let mut dropped_sb = 0_u64;
    for entry in sb_340 {
        if SERVERBOUND_UPGRADERS.contains(&entry.name) {
            continue;
        }
        let out = translator
            .translate_inbound(frame_of(entry.protocol_id, &[0_u8; 4]))
            .expect("translate_inbound must not error");
        assert!(out.is_none(), "incompatible SB {} must drop", entry.name);
        dropped_sb += 1;
    }
    assert_eq!(dropped_sb, 27);
}

#[test]
fn serverbound_whitelist_passthrough_ids_preserved() {
    let chain = ProtocolStep340::chain_excluding();
    let expected: &[(&str, i32, i32, &[u8])] = &[
        ("minecraft:accept_teleportation", 0, 0, &[1]),
        ("minecraft:keep_alive", 11, 28, &[0, 0, 0, 0, 0, 0, 0, 0]),
        (
            "minecraft:move_player_pos_rot",
            14,
            31,
            &[0; 33], // x,y,z:f64 + yaw,pitch:f32 + onGround:bool
        ),
        ("minecraft:move_player_pos", 13, 30, &[0; 25]),
        ("minecraft:move_player_rot", 15, 32, &[0; 9]),
        ("minecraft:move_player_status_only", 12, 33, &[0]),
    ];
    assert_eq!(SERVERBOUND_UPGRADERS.len(), 6);
    for &(name, id_340, id_779, payload) in expected {
        assert_eq!(id_of(340, Stage::Play, Direction::Serverbound, name), Some(id_340));
        assert_eq!(id_of(779, Stage::Play, Direction::Serverbound, name), Some(id_779));
        let mut ctx = TranslationContext::new(340);
        let mut packet = TranslatedPacket::from_frame(
            frame_of(id_340, payload),
            340,
            Stage::Play,
            Direction::Serverbound,
        )
        .unwrap();
        chain.translate_serverbound(&mut packet, &mut ctx).unwrap();
        assert!(!packet.skipped, "{name}");
        let out = packet.to_frame(779).unwrap();
        let (got_id, header_len) = qexed_network::split_packet_id(&out).unwrap();
        assert_eq!(got_id, id_779, "{name}");
        assert_eq!(&out[header_len..], payload, "{name} payload passthrough");
    }
}
