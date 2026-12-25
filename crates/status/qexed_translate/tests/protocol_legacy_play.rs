//! G1..G13（4/5/47 与 107..763 共 37 个协议）`ProtocolStepLegacyPlay` 字节级验收。
//!
//! 期望 hex 为独立字面量，来源：`notes-g1-g2.md` §0/§5、`notes-legacy-layouts.md` §1/§2.2/§2.3 与
//! `cache/md_{1.7,1.8,1.9,1.9.2,1.13,1.14,1.15,1.16,1.16.2,1.17,1.18,1.19,1.19.4,1.20}_protocol.json`
//! 字段定义；不复用被测实现生成期望值。

use bytes::BytesMut;
use qexed_network::PacketTranslator;
use qexed_packet_id_table::{
    Direction, Stage, all_protocols, packet_name_of_id, packets, protocol_id_of_packet,
};
use qexed_translate::{
    G1_G2_SERVERBOUND_UPGRADERS, LEGACY_PLAY_CLIENTBOUND_PROJECTORS, LEGACY_PLAY_PROTOCOLS,
    LEGACY_PLAY_SERVERBOUND_UPGRADERS, NetworkTranslator, ProtocolStep, ProtocolStepLegacyPlay,
    TranslatedPacket, TranslationChain, TranslationContext, TranslationStats,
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

/// 独立字面量：779 Play `minecraft:login` 61B（maxPlayers=20，26.4.1 真机 golden）。
const LOGIN_779_61B: &[u8] = &[
    0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x13, 0x6d, 0x69, 0x6e, 0x65, 0x63, 0x72, 0x61, 0x66,
    0x74, 0x3a, 0x6f, 0x76, 0x65, 0x72, 0x77, 0x6f, 0x72, 0x6c, 0x64, 0x14, 0x0a, 0x0a, 0x00,
    0x01, 0x00, 0x00, 0x13, 0x6d, 0x69, 0x6e, 0x65, 0x63, 0x72, 0x61, 0x66, 0x74, 0x3a, 0x6f,
    0x76, 0x65, 0x72, 0x77, 0x6f, 0x72, 0x6c, 0x64, 0x01, 0x00, 0x00, 0x00, 0x00, 0x3f, 0x01,
    0x00,
];

/// 独立字面量：G1（4/5）Join Game（CB 1，16B 载荷，dimension:i8，无 reducedDebugInfo）golden 帧。
const LOGIN_G1_FRAME: &[u8] = &[
    1, 0, 0, 0, 1, 1, 0, 2, 20, 7, b'd', b'e', b'f', b'a', b'u', b'l', b't',
];
/// 独立字面量：G2（47）Join Game（CB 1，17B 载荷，G1 + reducedDebugInfo:bool=0）golden 帧。
const LOGIN_G2_FRAME: &[u8] = &[
    1, 0, 0, 0, 1, 1, 0, 2, 20, 7, b'd', b'e', b'f', b'a', b'u', b'l', b't', 0,
];

/// 独立字面量：G3 Join Game（CB 35，17B 载荷，dimension:i8）golden 帧。
const LOGIN_G3_FRAME: &[u8] =
    &[0x23, 0, 0, 0, 1, 1, 0, 2, 20, 7, b'd', b'e', b'f', b'a', b'u', b'l', b't', 0];
/// 独立字面量：G4 Join Game（CB 35，20B 载荷，dimension:i32）golden 载荷。
const LOGIN_G4_20B: &[u8] = &[
    0, 0, 0, 1, 1, 0, 0, 0, 0, 2, 20, 7, b'd', b'e', b'f', b'a', b'u', b'l', b't', 0,
];
/// 独立字面量：G5 Join Game（CB 37=0x25，20B 载荷，无 difficulty，含 viewDistance）golden 帧。
const LOGIN_G5_FRAME: &[u8] = &[
    0x25, 0, 0, 0, 1, 1, 0, 0, 0, 0, 20, 7, b'd', b'e', b'f', b'a', b'u', b'l', b't', 10, 0,
];
/// 独立字面量：G6 Join Game（CB 38=0x26，29B 载荷，+hashedSeed +enableRespawnScreen）golden 帧。
const LOGIN_G6_FRAME: &[u8] = &[
    0x26, 0, 0, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 20, 7, b'd', b'e', b'f', b'a',
    b'u', b'l', b't', 10, 0, 1,
];

/// 独立字面量：G1/G2 Player Position 33B 载荷（x=0,y=64,z=0,yaw=pitch=0，末字节 onGround/flags=0）。
const POSITION_33B: &[u8] = &[
    0, 0, 0, 0, 0, 0, 0, 0, 0x40, 0x50, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0,
];

/// 独立字面量：G3..G8、G12、G13 Player Position 34B 载荷
/// （x=0,y=64,z=0,yaw=pitch=0,flags=0,teleportId=1）。
const POSITION_34B: &[u8] = &[
    0, 0, 0, 0, 0, 0, 0, 0, 0x40, 0x50, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 1,
];

/// 独立字面量：G9..G11 Player Position 35B 载荷（34B + `dismountVehicle:bool=0`）。
const POSITION_35B: &[u8] = &[
    0, 0, 0, 0, 0, 0, 0, 0, 0x40, 0x50, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 1, 0,
];

fn hex_bytes(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

/// 独立字面量：1.16+ `dimensionCodec` 798B NBT（notes-legacy-layouts.md §2.3）。
const CODEC_HEX: &str = concat!(
    "0a00000a00186d696e6563726166743a64696d656e73696f6e5f747970650800047479706500186d696e656372616674",
    "3a64696d656e73696f6e5f7479706509000576616c75650a000000010800046e616d6500136d696e6563726166743a6f",
    "766572776f726c640300026964000000000a0007656c656d656e7401000b7069676c696e5f73616665000100076e6174",
    "7572616c0105000d616d6269656e745f6c696768740000000008000a696e66696e696275726e001e6d696e6563726166",
    "743a696e66696e696275726e5f6f766572776f726c640100147265737061776e5f616e63686f725f776f726b73000100",
    "0c6861735f736b796c69676874010100096265645f776f726b73010800076566666563747300136d696e656372616674",
    "3a6f766572776f726c640100096861735f72616964730103000e6c6f676963616c5f6865696768740000010006001063",
    "6f6f7264696e6174655f7363616c653ff0000000000000010009756c7472617761726d0001000b6861735f6365696c69",
    "6e67000000000a00186d696e6563726166743a776f726c6467656e2f62696f6d650800047479706500186d696e656372",
    "6166743a776f726c6467656e2f62696f6d6509000576616c75650a000000010800046e616d6500106d696e6563726166",
    "743a706c61696e730300026964000000000a0007656c656d656e7408000d70726563697069746174696f6e0004726169",
    "6e0a000765666665637473030009736b795f636f6c6f720078a7ff03000f77617465725f666f675f636f6c6f72000505",
    "33030009666f675f636f6c6f7200c0d8ff03000b77617465725f636f6c6f72003f76e40a000a6d6f6f645f736f756e64",
    "03000a7469636b5f64656c6179000017700600066f66667365744000000000000000080005736f756e6400166d696e65",
    "63726166743a616d6269656e742e63617665030013626c6f636b5f7365617263685f657874656e740000000800000500",
    "0564657074683e00000005000b74656d70657261747572653f4ccccd0500057363616c653d4ccccd050008646f776e66",
    "616c6c3ecccccd08000863617465676f72790006706c61696e7300000000",
);

/// 独立字面量：1.16.2+ `dimension` 268B NBT（notes-legacy-layouts.md §2.3）。
const DIM_HEX: &str = concat!(
    "0a000001000b7069676c696e5f73616665000100076e61747572616c0105000d616d6269656e745f6c69676874000000",
    "0008000a696e66696e696275726e001e6d696e6563726166743a696e66696e696275726e5f6f766572776f726c640100",
    "147265737061776e5f616e63686f725f776f726b730001000c6861735f736b796c69676874010100096265645f776f72",
    "6b73010800076566666563747300136d696e6563726166743a6f766572776f726c640100096861735f72616964730103",
    "000e6c6f676963616c5f68656967687400000100060010636f6f7264696e6174655f7363616c653ff000000000000001",
    "0009756c7472617761726d0001000b6861735f6365696c696e670000",
);

/// 1.17 (755/756) `dimensionCodec` 823 B and `dimension` 293 B.
const CODEC_117_HEX: &str = concat!(
    "0a00000a00186d696e6563726166743a64696d656e73696f6e5f747970650800047479706500186d696e6563726166743a64",
    "696d656e73696f6e5f7479706509000576616c75650a000000010800046e616d6500136d696e6563726166743a6f76657277",
    "6f726c640300026964000000000a0007656c656d656e7401000b7069676c696e5f73616665000100076e61747572616c0105",
    "000d616d6269656e745f6c696768740000000008000a696e66696e696275726e001e6d696e6563726166743a696e66696e69",
    "6275726e5f6f766572776f726c640100147265737061776e5f616e63686f725f776f726b730001000c6861735f736b796c69",
    "676874010100096265645f776f726b73010800076566666563747300136d696e6563726166743a6f766572776f726c640100",
    "096861735f7261696473010300056d696e5f79000000000300066865696768740000010003000e6c6f676963616c5f686569",
    "67687400000100060010636f6f7264696e6174655f7363616c653ff0000000000000010009756c7472617761726d0001000b",
    "6861735f6365696c696e67000000000a00186d696e6563726166743a776f726c6467656e2f62696f6d650800047479706500",
    "186d696e6563726166743a776f726c6467656e2f62696f6d6509000576616c75650a000000010800046e616d6500106d696e",
    "6563726166743a706c61696e730300026964000000000a0007656c656d656e7408000d70726563697069746174696f6e0004",
    "7261696e0a000765666665637473030009736b795f636f6c6f720078a7ff03000f77617465725f666f675f636f6c6f720005",
    "0533030009666f675f636f6c6f7200c0d8ff03000b77617465725f636f6c6f72003f76e40a000a6d6f6f645f736f756e6403",
    "000a7469636b5f64656c6179000017700600066f66667365744000000000000000080005736f756e6400166d696e65637261",
    "66743a616d6269656e742e63617665030013626c6f636b5f7365617263685f657874656e7400000008000005000564657074",
    "683e00000005000b74656d70657261747572653f4ccccd0500057363616c653d4ccccd050008646f776e66616c6c3ecccccd",
    "08000863617465676f72790006706c61696e7300000000",
);

const DIM_117_HEX: &str = concat!(
    "0a000001000b7069676c696e5f73616665000100076e61747572616c0105000d616d6269656e745f6c696768740000000008",
    "000a696e66696e696275726e001e6d696e6563726166743a696e66696e696275726e5f6f766572776f726c64010014726573",
    "7061776e5f616e63686f725f776f726b730001000c6861735f736b796c69676874010100096265645f776f726b7301080007",
    "6566666563747300136d696e6563726166743a6f766572776f726c640100096861735f7261696473010300056d696e5f7900",
    "0000000300066865696768740000010003000e6c6f676963616c5f68656967687400000100060010636f6f7264696e617465",
    "5f7363616c653ff0000000000000010009756c7472617761726d0001000b6861735f6365696c696e670000",
);


/// 独立字面量：1.18+ `dimensionCodec` 824B NBT（`min_y=-64`, `height=384`, `logical_height=384`）。
const CODEC_118_HEX: &str = concat!(
    "0a00000a00186d696e6563726166743a64696d656e73696f6e5f747970650800047479706500186d696e6563726166743a64",
    "696d656e73696f6e5f7479706509000576616c75650a000000010800046e616d6500136d696e6563726166743a6f76657277",
    "6f726c640300026964000000000a0007656c656d656e7401000b7069676c696e5f73616665000100076e61747572616c0105",
    "000d616d6269656e745f6c696768740000000008000a696e66696e696275726e001f236d696e6563726166743a696e66696e",
    "696275726e5f6f766572776f726c640100147265737061776e5f616e63686f725f776f726b730001000c6861735f736b796c",
    "69676874010100096265645f776f726b73010800076566666563747300136d696e6563726166743a6f766572776f726c6401",
    "00096861735f7261696473010300056d696e5f79ffffffc00300066865696768740000018003000e6c6f676963616c5f6865",
    "6967687400000180060010636f6f7264696e6174655f7363616c653ff0000000000000010009756c7472617761726d000100",
    "0b6861735f6365696c696e67000000000a00186d696e6563726166743a776f726c6467656e2f62696f6d6508000474797065",
    "00186d696e6563726166743a776f726c6467656e2f62696f6d6509000576616c75650a000000010800046e616d6500106d69",
    "6e6563726166743a706c61696e730300026964000000000a0007656c656d656e7408000d70726563697069746174696f6e00",
    "047261696e0a000765666665637473030009736b795f636f6c6f720078a7ff03000f77617465725f666f675f636f6c6f7200",
    "050533030009666f675f636f6c6f7200c0d8ff03000b77617465725f636f6c6f72003f76e40a000a6d6f6f645f736f756e64",
    "03000a7469636b5f64656c6179000017700600066f66667365744000000000000000080005736f756e6400166d696e656372",
    "6166743a616d6269656e742e63617665030013626c6f636b5f7365617263685f657874656e74000000080000050005646570",
    "74683e00000005000b74656d70657261747572653f4ccccd0500057363616c653d4ccccd050008646f776e66616c6c3ecccc",
    "cd08000863617465676f72790006706c61696e7300000000",
);

/// 独立字面量：1.18+ `dimension` 294B NBT。
const DIM_118_HEX: &str = concat!(
    "0a000001000b7069676c696e5f73616665000100076e61747572616c0105000d616d6269656e745f6c696768740000000008",
    "000a696e66696e696275726e001f236d696e6563726166743a696e66696e696275726e5f6f766572776f726c640100147265",
    "737061776e5f616e63686f725f776f726b730001000c6861735f736b796c69676874010100096265645f776f726b73010800",
    "076566666563747300136d696e6563726166743a6f766572776f726c640100096861735f7261696473010300056d696e5f79",
    "ffffffc00300066865696768740000018003000e6c6f676963616c5f68656967687400000180060010636f6f7264696e6174",
    "655f7363616c653ff0000000000000010009756c7472617761726d0001000b6861735f6365696c696e670000",
);

fn hex_concat(parts: &[&str]) -> Vec<u8> {
    parts.iter().flat_map(|s| hex_bytes(s)).collect()
}

fn codec_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn player_position_779_61b(id: i32, flags: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(61);
    write_varint(&mut out, id);
    for value in [0.0_f64, 64.0, 0.0, 0.0, 0.0, 0.0] {
        out.extend_from_slice(&value.to_bits().to_be_bytes());
    }
    out.extend_from_slice(&[0_u8; 8]);
    out.extend_from_slice(&flags.to_be_bytes());
    assert_eq!(out.len(), 61);
    out
}

fn translate_outbound(protocol: i32, chain: &TranslationChain, name: &str, body: &[u8]) -> BytesMut {
    let mut ctx = TranslationContext::new(protocol);
    let frame = frame_of(id_of(779, Stage::Play, Direction::Clientbound, name).unwrap(), body);
    let mut packet = TranslatedPacket::from_frame(frame, 779, Stage::Play, Direction::Clientbound)
        .expect("from_frame 779");
    chain.translate_clientbound(&mut packet, &mut ctx).unwrap();
    assert!(!packet.skipped, "{protocol}: {name} must not be dropped");
    packet.to_frame(protocol).unwrap()
}

#[test]
fn chain_excluding_for_all_37_protocols_reaches_779() {
    let protocols: Vec<i32> = all_protocols().iter().map(|&p| p as i32).collect();
    assert_eq!(LEGACY_PLAY_PROTOCOLS.len(), 37);
    for &protocol in LEGACY_PLAY_PROTOCOLS {
        let expected_to = *protocols
            .windows(2)
            .find(|w| w[0] == protocol)
            .expect("protocol must have a successor")
            .get(1)
            .unwrap();
        let chain = ProtocolStepLegacyPlay::chain_excluding_for(protocol);
        let path = chain.find_path(protocol, 779).unwrap();
        assert_eq!(
            path.len(),
            protocols.len() - 1 - protocols.iter().position(|&p| p == protocol).unwrap(),
            "protocol {protocol}: hop count must match default chain"
        );
        assert_eq!(path.first().unwrap().to_version(), expected_to);
        let from_steps = chain.steps_from(protocol);
        assert_eq!(from_steps.len(), 1, "protocol {protocol}: exactly one real hop");
        assert_eq!(
            (from_steps[0].from_version(), from_steps[0].to_version()),
            (protocol, expected_to)
        );
        assert_eq!(
            path.iter()
                .filter(|s| s.from_version() == protocol && s.to_version() == expected_to)
                .count(),
            1
        );
    }
    // 340 的 41 跳路径不受影响（同 340 模板）。
    assert_eq!(ProtocolStepLegacyPlay::chain_excluding_for(340).find_path(340, 779).unwrap().len(), 41);

    // 守卫：对其它协议的上下文不改写帧。
    for &protocol in LEGACY_PLAY_PROTOCOLS {
        let step = ProtocolStepLegacyPlay::new(protocol, ProtocolStepLegacyPlay::next_protocol(protocol).unwrap());
        for other in [340, 735, 764, 779] {
            if other == protocol {
                continue;
            }
            let mut ctx = TranslationContext::new(other);
            let mut packet = TranslatedPacket::new(
                "minecraft:login",
                Stage::Play,
                Direction::Clientbound,
                BytesMut::from(LOGIN_779_61B),
            );
            step.translate_clientbound(&mut packet, &mut ctx).unwrap();
            assert!(!packet.skipped, "guard {protocol} vs {other}");
            assert_eq!(&packet.payload[..], LOGIN_779_61B, "guard {protocol} vs {other}");
        }
    }
}

#[test]
fn id_name_bijection_for_whitelisted_frames() {
    assert_eq!(LEGACY_PLAY_CLIENTBOUND_PROJECTORS.len(), 3);
    assert_eq!(LEGACY_PLAY_SERVERBOUND_UPGRADERS.len(), 6);
    assert_eq!(G1_G2_SERVERBOUND_UPGRADERS.len(), 5);
    assert!(!G1_G2_SERVERBOUND_UPGRADERS.contains(&"minecraft:accept_teleportation"));
    for &protocol in LEGACY_PLAY_PROTOCOLS {
        assert_eq!(id_of(protocol, Stage::Login, Direction::Clientbound, "minecraft:login_finished"), Some(2));
        let login_id = id_of(protocol, Stage::Play, Direction::Clientbound, "minecraft:login").unwrap();
        let pos_id = id_of(protocol, Stage::Play, Direction::Clientbound, "minecraft:player_position").unwrap();
        assert_eq!(
            packet_name_of_id(protocol as u32, Stage::Play, Direction::Clientbound, login_id),
            Some("minecraft:login")
        );
        assert_eq!(
            packet_name_of_id(protocol as u32, Stage::Play, Direction::Clientbound, pos_id),
            Some("minecraft:player_position")
        );
        let sb_whitelist = if (4..=47).contains(&protocol) {
            G1_G2_SERVERBOUND_UPGRADERS
        } else {
            LEGACY_PLAY_SERVERBOUND_UPGRADERS
        };
        for name in sb_whitelist {
            assert!(id_of(protocol, Stage::Play, Direction::Serverbound, name).is_some(), "protocol {protocol} missing SB {name}");
        }
    }
    // 各族代表协议 CB ID 精确值（notes-g1-g2.md §0、notes-legacy-layouts.md §1）。
    for &(p, login_id, pos_id) in &[
        (4, 1, 8),
        (5, 1, 8),
        (47, 1, 8),
        (107, 35, 46),
        (108, 35, 46),
        (109, 35, 46),
        (338, 35, 47),
        (393, 37, 50),
        (477, 37, 53),
        (573, 38, 54),
        (578, 38, 54),
        (735, 37, 53),
        (736, 37, 53),
        (751, 36, 52),
        (753, 36, 52),
        (754, 36, 52),
        (755, 38, 56),
        (756, 38, 56),
        (757, 38, 56),
        (758, 38, 56),
        (759, 35, 54),
        (760, 37, 57),
        (761, 36, 56),
        (762, 40, 60),
        (763, 40, 60),
    ] {
        assert_eq!(id_of(p, Stage::Play, Direction::Clientbound, "minecraft:login"), Some(login_id));
        assert_eq!(id_of(p, Stage::Play, Direction::Clientbound, "minecraft:player_position"), Some(pos_id));
    }
    // LoginFinished 全 37 协议 CB ID=2（735..758 Layout2 / 759..763 Layout3）。
    for &protocol in LEGACY_PLAY_PROTOCOLS {
        assert_eq!(id_of(protocol, Stage::Login, Direction::Clientbound, "minecraft:login_finished"), Some(2));
    }
}

#[test]
fn join_game_golden_for_g1_g2() {
    // G1 (4, 5)：CB 1，16B 载荷（entityId=1, gameMode=1, dimension=0, difficulty=2,
    // maxPlayers=20, levelType="default"），无 reducedDebugInfo。
    for &protocol in &[4, 5] {
        let frame = translate_outbound(
            protocol,
            &ProtocolStepLegacyPlay::chain_excluding_for(protocol),
            "minecraft:login",
            LOGIN_779_61B,
        );
        assert_eq!(&frame[..], LOGIN_G1_FRAME, "protocol {protocol} G1 Join Game golden");
        assert_eq!(frame.len(), 17);
    }
    // G2 (47)：CB 1，G1 + reducedDebugInfo:bool=0（17B 载荷 / 18B 帧）。
    let frame = translate_outbound(
        47,
        &ProtocolStepLegacyPlay::chain_excluding_for(47),
        "minecraft:login",
        LOGIN_779_61B,
    );
    assert_eq!(&frame[..], LOGIN_G2_FRAME, "47 G2 Join Game golden");
    assert_eq!(frame.len(), 18);
    assert!(!frame.windows(19).any(|w| w == b"minecraft:overworld"));
}

#[test]
fn join_game_golden_for_g3_g4_g5_g6_representatives() {
    // G3: 107 (dimension:i8，17B 载荷 / 18B 帧)
    let frame = translate_outbound(107, &ProtocolStepLegacyPlay::chain_excluding_for(107), "minecraft:login", LOGIN_779_61B);
    assert_eq!(&frame[..], LOGIN_G3_FRAME, "107 G3 Join Game golden");
    assert_eq!(&frame[1..], &LOGIN_G3_FRAME[1..]);
    assert_eq!(frame.len(), 18);
    assert!(!frame.windows(19).any(|w| w == b"minecraft:overworld"));

    // G4: 108 (1.9.1 起 dimension:i32，20B 载荷) 与 109/393 (同布局，ID=37)
    let frame = translate_outbound(108, &ProtocolStepLegacyPlay::chain_excluding_for(108), "minecraft:login", LOGIN_779_61B);
    assert_eq!(frame.len(), 21);
    assert_eq!(frame[0], 0x23);
    assert_eq!(&frame[1..], LOGIN_G4_20B, "108 G4 Join Game golden");
    let frame = translate_outbound(109, &ProtocolStepLegacyPlay::chain_excluding_for(109), "minecraft:login", LOGIN_779_61B);
    assert_eq!(frame.len(), 21);
    assert_eq!(frame[0], 0x23);
    assert_eq!(&frame[1..], LOGIN_G4_20B, "109 G4 Join Game golden");
    let frame = translate_outbound(393, &ProtocolStepLegacyPlay::chain_excluding_for(393), "minecraft:login", LOGIN_779_61B);
    assert_eq!(frame.len(), 21);
    assert_eq!(frame[0], 0x25);
    assert_eq!(&frame[1..], LOGIN_G4_20B, "393 G4 Join Game golden");

    // G5: 477 (删 difficulty，增 viewDistance)
    let frame = translate_outbound(477, &ProtocolStepLegacyPlay::chain_excluding_for(477), "minecraft:login", LOGIN_779_61B);
    assert_eq!(&frame[..], LOGIN_G5_FRAME, "477 G5 Join Game golden");

    // G6: 573 (+hashedSeed:i64 +enableRespawnScreen)
    let frame = translate_outbound(573, &ProtocolStepLegacyPlay::chain_excluding_for(573), "minecraft:login", LOGIN_779_61B);
    assert_eq!(&frame[..], LOGIN_G6_FRAME, "573 G6 Join Game golden");

    // 每个 P0 协议均按其族布局生成合法帧，且 CB ID 正确。
    for &protocol in LEGACY_PLAY_PROTOCOLS {
        let chain = ProtocolStepLegacyPlay::chain_excluding_for(protocol);
        let frame = translate_outbound(protocol, &chain, "minecraft:login", LOGIN_779_61B);
        let want_len = match protocol {
            4 | 5 => 17,
            47 => 18,
            107 => 18,
            108..=404 => 21,
            477..=498 => 21,
            573..=578 => 30,
            735 | 736 => 1109,
            751..=754 => 1117,
            755 | 756 => 1167,
            757 => 23936,
            758 => 1170,
            759 => 26898,
            760 | 761 => 26892,
            762 => 169103,
            _ => 178051,
        };
        assert_eq!(frame.len(), want_len, "protocol {protocol} Join Game frame length");
        assert_eq!(frame[0] as i32, id_of(protocol, Stage::Play, Direction::Clientbound, "minecraft:login").unwrap());
        if protocol <= 578 {
            assert!(!frame.windows(19).any(|w| w == b"minecraft:overworld"));
        }
    }
}

#[test]
fn join_game_golden_for_g7_g13_nbt_representatives() {
    let codec = hex_bytes(CODEC_HEX);
    let dim = hex_bytes(DIM_HEX);
    assert_eq!(codec.len(), 798);
    assert_eq!(dim.len(), 268);

    // 按 md 字段逐字段独立构造 G7..G13 期望载荷（不复用被测实现）。
    let world_names = concat!(
        "01", // count = 1
        "13", "6d696e6563726166743a6f766572776f726c64", // "minecraft:overworld" (19)
    );
    let default_str = "0764656661756c74"; // VarInt 7 + "default"
    let head_g7 = "00000001"; // entityId = 1
    let head_g8 = "0000000100"; // entityId = 1, isHardcore = 0
    let gm_u8 = "0100"; // gameMode = 1, previousGameMode(u8) = 0
    let gm_i8 = "0100"; // gameMode = 1, previousGameMode(i8) = 0
    let hashed_seed = "0000000000000000";
    let tail_base = concat!(
        "14", // maxPlayers:VarInt = 20
        "0a", // viewDistance:VarInt = 10
        "00", // reducedDebugInfo = 0
        "01", // enableRespawnScreen = 1
        "00", // isDebug = 0
        "00", // isFlat = 0
    );

    let c116 = codec_hex(include_bytes!("../assets/codec/1.16.nbt"));
    // G7 (735): 无 isHardcore，dimension:String="minecraft:overworld"，maxPlayers:u8，无 simulationDistance。
    let g7_parts = [
        head_g7,
        gm_u8,
        world_names,
        &c116,
        "136d696e6563726166743a6f766572776f726c64",
        default_str,
        hashed_seed,
        "14", // maxPlayers:u8 = 20
        "0a", // viewDistance:VarInt = 10
        "00010000",
    ];
    let g7 = hex_concat(&g7_parts);
    assert_eq!(g7.len(), 1108);
    let mut g7_frame = hex_bytes("25"); // CB 37
    g7_frame.extend_from_slice(&g7);
    let frame = translate_outbound(735, &ProtocolStepLegacyPlay::chain_excluding_for(735), "minecraft:login", LOGIN_779_61B);
    assert_eq!(&frame[..], g7_frame.as_slice(), "735 G7 Join Game golden");

    // G8 (751): isHardcore + dimension:DIM_NBT + maxPlayers:VarInt。
    let g8 = hex_concat(&[
        head_g8,
        gm_u8,
        world_names,
        CODEC_HEX,
        DIM_HEX,
        default_str,
        hashed_seed,
        tail_base,
    ]);
    assert_eq!(g8.len(), 1116);
    let frame = translate_outbound(751, &ProtocolStepLegacyPlay::chain_excluding_for(751), "minecraft:login", LOGIN_779_61B);
    assert_eq!(frame[0], 0x24); // CB 36
    assert_eq!(&frame[1..], g8.as_slice(), "751 G8 Join Game golden");

    // G9 (755/756): 同 G8，previousGameMode:i8=0，1.17 维度 NBT 增加 min_y/height。
    let g9 = hex_concat(&[
        head_g8,
        gm_i8,
        world_names,
        CODEC_117_HEX,
        DIM_117_HEX,
        default_str,
        hashed_seed,
        tail_base,
    ]);
    assert_eq!(g9.len(), 1166);
    for &(protocol, id) in &[(755, 0x26), (756, 0x26)] {
        let frame = translate_outbound(protocol, &ProtocolStepLegacyPlay::chain_excluding_for(protocol), "minecraft:login", LOGIN_779_61B);
        assert_eq!(frame[0], id, "{protocol} G9 CB ID");
        assert_eq!(&frame[1..], g9.as_slice(), "{protocol} G9 Join Game golden");
    }

    // G10 (757, 758): G9 + simulationDistance:VarInt(10) 在 viewDistance 后；1.18 维度 NBT。
    let g10 = hex_concat(&[
        head_g8,
        gm_i8,
        world_names,
        CODEC_118_HEX,
        DIM_118_HEX,
        default_str,
        hashed_seed,
        "14", "0a", "0a", // maxPlayers, viewDistance, simulationDistance
        "00010000",
    ]);
    assert_eq!(g10.len(), 1169);
    let c118_1 = codec_hex(include_bytes!("../assets/codec/1.18.nbt"));
    let d118_1 = codec_hex(include_bytes!("../assets/codec/1.18.dim.nbt"));
    let g10_757 = hex_concat(&[
        head_g8,
        gm_i8,
        world_names,
        &c118_1,
        &d118_1,
        default_str,
        hashed_seed,
        "14", "0a", "0a", // maxPlayers, viewDistance, simulationDistance
        "00010000",
    ]);
    assert_eq!(g10_757.len(), 23935);
    let frame = translate_outbound(757, &ProtocolStepLegacyPlay::chain_excluding_for(757), "minecraft:login", LOGIN_779_61B);
    assert_eq!(frame[0], 0x26);
    assert_eq!(&frame[1..], g10_757.as_slice(), "757 G10 Join Game golden");
    let frame = translate_outbound(758, &ProtocolStepLegacyPlay::chain_excluding_for(758), "minecraft:login", LOGIN_779_61B);
    assert_eq!(&frame[1..], g10.as_slice(), "758 G10 Join Game golden");

    // G11 (759, 760, 761): 无 dimension NBT，平铺 worldType/worldName="default"，末尾 death=00。
    // 注册表 NBT 分别来自 1.19 / 1.19.1 / 1.19.2 官方 codec。
    for &(protocol, id, nbt) in &[
        (759, 0x23, include_bytes!("../assets/codec/1.19.nbt").as_slice()),
        (760, 0x25, include_bytes!("../assets/codec/1.19.1.nbt").as_slice()),
        (761, 0x24, include_bytes!("../assets/codec/1.19.2.nbt").as_slice()),
    ] {
        let g11 = hex_concat(&[
            head_g8,
            gm_i8,
            world_names,
            &codec_hex(nbt),
            default_str,
            default_str,
            hashed_seed,
            "14", "0a", "0a",
            "00010000",
            "00", // death = 空
        ]);
        let frame = translate_outbound(protocol, &ProtocolStepLegacyPlay::chain_excluding_for(protocol), "minecraft:login", LOGIN_779_61B);
        assert_eq!(frame[0], id, "protocol {protocol} CB ID");
        assert_eq!(&frame[1..], g11.as_slice(), "{protocol} G11 Join Game golden");
    }

    // G12 (762): 同 G11（ID=40），1.19.4 注册表 NBT。
    let g12 = hex_concat(&[
        head_g8, gm_i8, world_names,
        &codec_hex(include_bytes!("../assets/codec/1.19.4.nbt")),
        default_str, default_str, hashed_seed,
        "14", "0a", "0a", "00010000", "00",
    ]);
    assert_eq!(g12.len(), 169102);
    let frame = translate_outbound(762, &ProtocolStepLegacyPlay::chain_excluding_for(762), "minecraft:login", LOGIN_779_61B);
    assert_eq!(frame[0], 0x28);
    assert_eq!(&frame[1..], g12.as_slice(), "762 G12 Join Game golden");

    // G13 (763): G12 + 末尾 portalCooldown:VarInt=0（ID=40），1.20.1 注册表 NBT。
    let mut g13 = hex_concat(&[
        head_g8, gm_i8, world_names,
        &codec_hex(include_bytes!("../assets/codec/1.20.1.nbt")),
        default_str, default_str, hashed_seed,
        "14", "0a", "0a", "00010000", "00",
    ]);
    g13.extend_from_slice(&[0]);
    assert_eq!(g13.len(), 178050);
    let frame = translate_outbound(763, &ProtocolStepLegacyPlay::chain_excluding_for(763), "minecraft:login", LOGIN_779_61B);
    assert_eq!(frame[0], 0x28);
    assert_eq!(&frame[1..], g13.as_slice(), "763 G13 Join Game golden");

    // 严禁 worldType/worldName 透传 19 字符 "minecraft:overworld"（仅注册表标识符允许出现）。
    let default_bytes = hex_bytes(default_str);
    assert_eq!(
        g12.windows(default_bytes.len())
            .filter(|w| *w == default_bytes.as_slice())
            .count(),
        2,
        "worldType 与 worldName 必须均为 default"
    );
}

#[test]
fn join_game_118_nbt_contains_required_dimension_fields() {
    #[derive(Debug)]
    enum Tag {
        Byte,
        Int(i32),
        Float(f32),
        Double(f64),
        String(String),
        List(Vec<Tag>),
        Compound(Vec<(String, Tag)>),
    }
    impl Tag {
        fn field(&self, name: &str) -> &Tag {
            match self {
                Tag::Compound(fields) => &fields.iter().find(|(k, _)| k == name).unwrap_or_else(|| panic!("missing NBT field {name} in {:?}", fields.iter().map(|(k,_)| k).collect::<Vec<_>>())).1,
                _ => panic!("not a compound"),
            }
        }
        fn as_i32(&self) -> i32 {
            match self { Tag::Int(v) => *v, _ => panic!("not TAG_Int: {self:?}") }
        }
        fn as_str(&self) -> &str {
            match self { Tag::String(v) => v, _ => panic!("not TAG_String: {self:?}") }
        }
        fn as_f32(&self) -> f32 {
            match self { Tag::Float(v) => *v, _ => panic!("not TAG_Float: {self:?}") }
        }
        fn as_f64(&self) -> f64 {
            match self { Tag::Double(v) => *v, _ => panic!("not TAG_Double: {self:?}") }
        }
    }
    /// 独立的最小 NBT 解析器，不复用被测实现常量。
    struct Nbt<'a>(&'a [u8], usize);
    impl<'a> Nbt<'a> {
        fn u8(&mut self) -> u8 { let v = self.0[self.1]; self.1 += 1; v }
        fn u16(&mut self) -> u16 { let v = u16::from_be_bytes(self.0[self.1..self.1 + 2].try_into().unwrap()); self.1 += 2; v }
        fn i32(&mut self) -> i32 { let v = i32::from_be_bytes(self.0[self.1..self.1 + 4].try_into().unwrap()); self.1 += 4; v }
        fn string(&mut self) -> String {
            let n = self.u16() as usize;
            let s = std::str::from_utf8(&self.0[self.1..self.1 + n]).unwrap().to_owned();
            self.1 += n;
            s
        }
        fn payload(&mut self, tag: u8) -> Tag {
            match tag {
                1 => { self.u8(); Tag::Byte }
                2 => { self.1 += 2; Tag::Byte }
                3 => Tag::Int(self.i32()),
                4 => { self.1 += 8; Tag::Byte }
                5 => { let v = f32::from_be_bytes(self.0[self.1..self.1 + 4].try_into().unwrap()); self.1 += 4; Tag::Float(v) }
                6 => { let v = f64::from_be_bytes(self.0[self.1..self.1 + 8].try_into().unwrap()); self.1 += 8; Tag::Double(v) }
                7 => { let n = self.u16() as usize; self.1 += n; Tag::Byte }
                8 => Tag::String(self.string()),
                9 => {
                    let et = self.u8();
                    let n = self.i32();
                    assert!((0..=64).contains(&n), "NBT list count {n}");
                    Tag::List((0..n).map(|_| self.payload(et)).collect())
                }
                10 => Tag::Compound(self.compound()),
                _ => panic!("unknown NBT tag {tag}"),
            }
        }
        fn compound(&mut self) -> Vec<(String, Tag)> {
            let mut out = Vec::new();
            loop {
                let tag = self.u8();
                if tag == 0 { break; }
                let name = self.string();
                out.push((name, self.payload(tag)));
            }
            out
        }
        fn named(&mut self) -> Tag {
            let tag = self.u8();
            let name = self.string();
            assert!(name.is_empty(), "root NBT name must be empty");
            self.payload(tag)
        }
    }

    // 协议 758（1.18.2）Join Game：ID(1) + entityId(4) + isHardcore(1) + gameMode(1)
    // + previousGameMode(1) + worldNames(VarInt 1 + VarInt 19 + 19B) = 29B。
    let frame = translate_outbound(758, &ProtocolStepLegacyPlay::chain_excluding_for(758), "minecraft:login", LOGIN_779_61B);
    let mut reader = Nbt(&frame, 29);
    let codec_root = reader.named();
    let dim_type = match codec_root.field("minecraft:dimension_type").field("value") {
        Tag::List(entries) => entries[0].field("element").field("min_y").as_i32(),
        _ => panic!("dimension_type.value must be a list"),
    };
    assert_eq!(dim_type, -64);

    // 1.18.2 DimensionType 必需字段，缺失即客户端解码失败。
    let codec_dim = match codec_root.field("minecraft:dimension_type").field("value") {
        Tag::List(entries) => entries[0].field("element"),
        _ => unreachable!(),
    };
    assert_eq!(codec_dim.field("min_y").as_i32(), -64);
    assert_eq!(codec_dim.field("height").as_i32(), 384);
    assert_eq!(codec_dim.field("logical_height").as_i32(), 384);
    assert_eq!(
        codec_dim.field("infiniburn").as_str(),
        "#minecraft:infiniburn_overworld"
    );

    // dimension NBT 紧随 codec 之后，同样必须包含 1.18 字段。
    let dimension = reader.named();
    assert_eq!(dimension.field("min_y").as_i32(), -64);
    assert_eq!(dimension.field("height").as_i32(), 384);
    assert_eq!(dimension.field("logical_height").as_i32(), 384);
    assert_eq!(
        dimension.field("infiniburn").as_str(),
        "#minecraft:infiniburn_overworld"
    );
    assert_eq!(dimension.field("ambient_light").as_f32(), 0.0);
    assert_eq!(dimension.field("coordinate_scale").as_f64(), 1.0);
}

#[test]
fn position_golden_for_all_37_protocols_and_flags() {
    let body = player_position_779_61b(1, 0);
    for &protocol in LEGACY_PLAY_PROTOCOLS {
        let chain = ProtocolStepLegacyPlay::chain_excluding_for(protocol);
        let frame = translate_outbound(protocol, &chain, "minecraft:player_position", &body);
        assert_eq!(frame[0] as i32, id_of(protocol, Stage::Play, Direction::Clientbound, "minecraft:player_position").unwrap());
        if (4..=47).contains(&protocol) {
            assert_eq!(frame.len(), 34, "protocol {protocol}: 33B payload + 1B ID");
            assert_eq!(&frame[1..], POSITION_33B, "protocol {protocol} position golden");
        } else if (755..=761).contains(&protocol) {
            assert_eq!(frame.len(), 36, "protocol {protocol}: 35B payload + 1B ID");
            assert_eq!(&frame[1..], POSITION_35B, "protocol {protocol} position golden");
        } else {
            assert_eq!(frame.len(), 35, "protocol {protocol}: 34B payload + 1B ID");
            assert_eq!(&frame[1..], POSITION_34B, "protocol {protocol} position golden");
        }
    }

    // G1/G2 (4/5/47)：无 teleportId；4/5 末字节 onGround 恒 0，47 末字节为 flags 低 5 位。
    for &protocol in &[4, 5, 47] {
        let chain = ProtocolStepLegacyPlay::chain_excluding_for(protocol);
        let frame = translate_outbound(protocol, &chain, "minecraft:player_position", &player_position_779_61b(7, 0x1f));
        assert_eq!(frame.len(), 34, "protocol {protocol} 33B payload + 1B ID");
        assert_eq!(frame[33], if protocol == 47 { 0x1f } else { 0 }, "protocol {protocol} onGround/flags");
        let frame = translate_outbound(protocol, &chain, "minecraft:player_position", &player_position_779_61b(7, 0x100));
        assert_eq!(frame[33], 0, "protocol {protocol} flags truncation");
    }

    // flags 截断至低 5 位，teleportId 取 779.id（34B 与 35B 两档均校验）。
    for &protocol in &[477, 755, 762] {
        let chain = ProtocolStepLegacyPlay::chain_excluding_for(protocol);
        let frame = translate_outbound(protocol, &chain, "minecraft:player_position", &player_position_779_61b(7, 0x1f));
        assert_eq!(frame[33], 0x1f, "protocol {protocol} flags");
        assert_eq!(frame[34], 7, "protocol {protocol} teleportId");
        if (755..=761).contains(&protocol) {
            assert_eq!(frame[35], 0, "protocol {protocol} dismountVehicle");
        }
        let frame = translate_outbound(protocol, &chain, "minecraft:player_position", &player_position_779_61b(7, 0x100));
        assert_eq!(frame[33], 0, "protocol {protocol} flags truncation");
    }

    // 60B 输入必须被 FrameDecode 拒绝。
    let chain = ProtocolStepLegacyPlay::chain_excluding_for(477);
    let mut ctx = TranslationContext::new(477);
    let short = frame_of(74, &body[1..]);
    let mut packet = TranslatedPacket::from_frame(short, 779, Stage::Play, Direction::Clientbound).unwrap();
    assert!(matches!(
        chain.translate_clientbound(&mut packet, &mut ctx),
        Err(qexed_translate::TranslateError::FrameDecode(_))
    ));
}

#[test]
fn whitelist_outside_drops_all_other_frames() {
    let cb_779 = packets(779, Stage::Play, Direction::Clientbound);
    assert_eq!(cb_779.len(), 145);
    for &protocol in LEGACY_PLAY_PROTOCOLS {
        let chain = ProtocolStepLegacyPlay::chain_excluding_for(protocol);
        let translator = NetworkTranslator::with_chain_for_stage(protocol, chain, Stage::Play);
        let mut dropped_cb = 0_u64;
        for entry in cb_779 {
            if LEGACY_PLAY_CLIENTBOUND_PROJECTORS.contains(&entry.name) {
                continue;
            }
            let out = translator
                .translate_outbound(frame_of(entry.protocol_id, &[0_u8; 4]))
                .expect("translate_outbound must not error");
            assert!(out.is_none(), "protocol {protocol}: CB {} must drop", entry.name);
            dropped_cb += 1;
        }
        assert_eq!(dropped_cb, 142, "protocol {protocol} CB drop count");
        assert_eq!(translator.context().stats, TranslationStats { packets_dropped: 142, ..Default::default() });

        let sb = packets(protocol as u32, Stage::Play, Direction::Serverbound);
        let sb_whitelist = if (4..=47).contains(&protocol) {
            G1_G2_SERVERBOUND_UPGRADERS
        } else {
            LEGACY_PLAY_SERVERBOUND_UPGRADERS
        };
        let mut dropped_sb = 0_u64;
        for entry in sb {
            if sb_whitelist.contains(&entry.name) {
                continue;
            }
            let out = translator
                .translate_inbound(frame_of(entry.protocol_id, &[0_u8; 4]))
                .expect("translate_inbound must not error");
            assert!(out.is_none(), "protocol {protocol}: SB {} must drop", entry.name);
            dropped_sb += 1;
        }
        assert_eq!(dropped_sb as usize, sb.len() - sb_whitelist.len(), "protocol {protocol} SB drop count");
    }
}

#[test]
fn custom_payload_projection_maps_channel_and_legacy_frame_layout() {
    fn string_payload(channel: &str, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        write_varint(&mut out, channel.len() as i32);
        out.extend_from_slice(channel.as_bytes());
        out.extend_from_slice(data);
        out
    }
    let connect = b"\x00\x07Connect\x00\x05lobby";

    // 1.13+（393）：命名空间通道与现代载荷原样保留，仅包 ID 映射 25 -> 25。
    let frame = translate_outbound(
        393,
        &ProtocolStepLegacyPlay::chain_excluding_for(393),
        "minecraft:custom_payload",
        &string_payload("bungeecord:main", connect),
    );
    assert_eq!(
        &frame[..],
        &frame_of(25, &string_payload("bungeecord:main", connect))[..]
    );

    // 1.8..1.12.2（47）：`bungeecord:main` -> `BungeeCord`（无长度前缀）。
    let frame = translate_outbound(
        47,
        &ProtocolStepLegacyPlay::chain_excluding_for(47),
        "minecraft:custom_payload",
        &string_payload("bungeecord:main", connect),
    );
    assert_eq!(&frame[..], &frame_of(63, &string_payload("BungeeCord", connect))[..]);

    // 1.7.x（4）：通道映射 + `data: ShortByteArray`（2 字节大端长度前缀）。
    let mut legacy = Vec::new();
    write_varint(&mut legacy, "BungeeCord".len() as i32);
    legacy.extend_from_slice(b"BungeeCord");
    legacy.extend_from_slice(&(connect.len() as u16).to_be_bytes());
    legacy.extend_from_slice(connect);
    let frame = translate_outbound(
        4,
        &ProtocolStepLegacyPlay::chain_excluding_for(4),
        "minecraft:custom_payload",
        &string_payload("bungeecord:main", connect),
    );
    assert_eq!(&frame[..], &frame_of(63, &legacy)[..]);

    // brand 通道在旧协议同样映射，且 1.7.x 同样补长度前缀。
    let brand_data = b"qexed";
    let mut brand = Vec::new();
    write_varint(&mut brand, "MC|Brand".len() as i32);
    brand.extend_from_slice(b"MC|Brand");
    brand.extend_from_slice(&(brand_data.len() as u16).to_be_bytes());
    brand.extend_from_slice(brand_data);
    let frame = translate_outbound(
        4,
        &ProtocolStepLegacyPlay::chain_excluding_for(4),
        "minecraft:custom_payload",
        &string_payload("minecraft:brand", brand_data),
    );
    assert_eq!(&frame[..], &frame_of(63, &brand)[..]);

    // 1.12.2 及更早：其它含命名空间的通道非法，必须 skip + record_dropped。
    let chain = ProtocolStepLegacyPlay::chain_excluding_for(47);
    let mut ctx = TranslationContext::new(47);
    let frame = frame_of(
        id_of(779, Stage::Play, Direction::Clientbound, "minecraft:custom_payload").unwrap(),
        &string_payload("example:unknown", b"x"),
    );
    let mut packet =
        TranslatedPacket::from_frame(frame, 779, Stage::Play, Direction::Clientbound).unwrap();
    chain.translate_clientbound(&mut packet, &mut ctx).unwrap();
    assert!(packet.skipped);
    assert_eq!(ctx.stats, TranslationStats { packets_dropped: 1, ..Default::default() });
}

#[test]
fn serverbound_whitelist_passthrough_ids_preserved() {
    let chain = ProtocolStepLegacyPlay::chain_excluding_for(477);
    let expected: &[(&str, &[u8])] = &[
        ("minecraft:accept_teleportation", &[1]),
        ("minecraft:keep_alive", &[0; 8]),
        ("minecraft:move_player_pos_rot", &[0; 33]),
        ("minecraft:move_player_pos", &[0; 25]),
        ("minecraft:move_player_rot", &[0; 9]),
        ("minecraft:move_player_status_only", &[0]),
    ];
    for &(name, payload) in expected {
        let id_p = id_of(477, Stage::Play, Direction::Serverbound, name).unwrap();
        let id_779 = id_of(779, Stage::Play, Direction::Serverbound, name).unwrap();
        let mut ctx = TranslationContext::new(477);
        let mut packet = TranslatedPacket::from_frame(
            frame_of(id_p, payload),
            477,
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

#[test]
fn g1_g2_serverbound_whitelist_passthrough_and_accept_teleportation_dropped() {
    for &protocol in &[4, 5, 47] {
        assert!(id_of(protocol, Stage::Play, Direction::Serverbound, "minecraft:accept_teleportation").is_none());
        let chain = ProtocolStepLegacyPlay::chain_excluding_for(protocol);
        let cases: Vec<(&str, Vec<u8>, Vec<u8>)> = if matches!(protocol, 4 | 5) {
            // 1.7.2/1.7.10：move_player_pos/pos_rot 线序为 x, y, stance, z；
            // keep_alive 为 i32。升级到 779 后丢弃 stance / 扩为 i64。
            let mut pos_rot = Vec::new();
            pos_rot.extend_from_slice(&1.0_f64.to_be_bytes());
            pos_rot.extend_from_slice(&64.0_f64.to_be_bytes());
            pos_rot.extend_from_slice(&65.62_f64.to_be_bytes());
            pos_rot.extend_from_slice(&2.0_f64.to_be_bytes());
            pos_rot.extend_from_slice(&90.0_f32.to_be_bytes());
            pos_rot.extend_from_slice(&(-15.0_f32).to_be_bytes());
            pos_rot.push(1);
            let mut pos = Vec::new();
            pos.extend_from_slice(&1.0_f64.to_be_bytes());
            pos.extend_from_slice(&64.0_f64.to_be_bytes());
            pos.extend_from_slice(&65.62_f64.to_be_bytes());
            pos.extend_from_slice(&2.0_f64.to_be_bytes());
            pos.push(1);
            let mut expected_pos_rot = Vec::new();
            expected_pos_rot.extend_from_slice(&1.0_f64.to_be_bytes());
            expected_pos_rot.extend_from_slice(&64.0_f64.to_be_bytes());
            expected_pos_rot.extend_from_slice(&2.0_f64.to_be_bytes());
            expected_pos_rot.extend_from_slice(&90.0_f32.to_be_bytes());
            expected_pos_rot.extend_from_slice(&(-15.0_f32).to_be_bytes());
            expected_pos_rot.push(1);
            let mut expected_pos = Vec::new();
            expected_pos.extend_from_slice(&1.0_f64.to_be_bytes());
            expected_pos.extend_from_slice(&64.0_f64.to_be_bytes());
            expected_pos.extend_from_slice(&2.0_f64.to_be_bytes());
            expected_pos.push(1);
            vec![
                (
                    "minecraft:keep_alive",
                    0x1122_3344_i32.to_be_bytes().to_vec(),
                    0x1122_3344_i64.to_be_bytes().to_vec(),
                ),
                ("minecraft:move_player_pos_rot", pos_rot, expected_pos_rot),
                ("minecraft:move_player_pos", pos, expected_pos),
                ("minecraft:move_player_rot", vec![0; 9], vec![0; 9]),
                ("minecraft:move_player_status_only", vec![0], vec![0]),
            ]
        } else {
            vec![
                ("minecraft:keep_alive", vec![0; 8], vec![0; 8]),
                ("minecraft:move_player_pos_rot", vec![0; 33], vec![0; 33]),
                ("minecraft:move_player_pos", vec![0; 25], vec![0; 25]),
                ("minecraft:move_player_rot", vec![0; 9], vec![0; 9]),
                ("minecraft:move_player_status_only", vec![0], vec![0]),
            ]
        };
        for (name, input, expected) in cases {
            let id_p = id_of(protocol, Stage::Play, Direction::Serverbound, name).unwrap();
            let id_779 = id_of(779, Stage::Play, Direction::Serverbound, name).unwrap();
            let mut ctx = TranslationContext::new(protocol);
            let mut packet = TranslatedPacket::from_frame(
                frame_of(id_p, &input),
                protocol,
                Stage::Play,
                Direction::Serverbound,
            )
            .unwrap();
            chain.translate_serverbound(&mut packet, &mut ctx).unwrap();
            assert!(!packet.skipped, "protocol {protocol} {name}");
            let out = packet.to_frame(779).unwrap();
            let (got_id, header_len) = qexed_network::split_packet_id(&out).unwrap();
            assert_eq!(got_id, id_779, "protocol {protocol} {name}");
            assert_eq!(&out[header_len..], expected.as_slice(), "protocol {protocol} {name} payload");
        }
        // 1.7/1.8 客户端不发 teleportId 确认包：即使注入同名包也必须 Drop 并计数。
        // 协议 p 的 ID 表中无此包名，故直接构造信封验证白名单丢弃语义。
        let mut ctx = TranslationContext::new(protocol);
        let mut packet = TranslatedPacket::new(
            "minecraft:accept_teleportation",
            Stage::Play,
            Direction::Serverbound,
            BytesMut::from(&[1_u8][..]),
        );
        ProtocolStepLegacyPlay::new(protocol, ProtocolStepLegacyPlay::next_protocol(protocol).unwrap())
            .translate_serverbound(&mut packet, &mut ctx)
            .unwrap();
        assert!(packet.skipped, "protocol {protocol} accept_teleportation must be skipped");
        assert_eq!(ctx.stats.packets_dropped, 1);
    }
}





