//! 772（1.21.7）↔ 779（26.4.1）核心 `ProtocolStep` 字节级验收。

use bytes::BytesMut;
use qexed_network::PacketTranslator;
use qexed_packet_id_table::{Direction, Stage, all_protocols, protocol_id_of_packet};
use qexed_translate::{
    DROP_CONFIGURATION_CLIENTBOUND, DROP_PLAY_CLIENTBOUND, DROP_PLAY_SERVERBOUND,
    NetworkTranslator, ProtocolStep772To773, TranslationChain,
};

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

fn select_known_packs_payload(version: &str) -> Vec<u8> {
    let mut body = Vec::new();
    write_varint(&mut body, 1);
    write_string(&mut body, "minecraft");
    write_string(&mut body, "core");
    write_string(&mut body, version);
    body
}

fn translator_for(protocol: i32, stage: Stage) -> NetworkTranslator {
    let mut chain = TranslationChain::with_default_identity_chain();
    chain.replace_step(772, 773, ProtocolStep772To773::new());
    NetworkTranslator::with_chain_for_stage(protocol, chain, stage)
}

#[test]
fn select_known_packs_rewrites_core_version_in_both_directions() {
    let translator = translator_for(772, Stage::Configuration);

    // 出站：Cfg CB 779 id=15 -> 772 id=14，版本 "26.4.1" -> "1.21.7"。
    let id_779 = protocol_id_of_packet(
        779,
        Stage::Configuration,
        Direction::Clientbound,
        "minecraft:select_known_packs",
    )
    .unwrap();
    let id_772 = protocol_id_of_packet(
        772,
        Stage::Configuration,
        Direction::Clientbound,
        "minecraft:select_known_packs",
    )
    .unwrap();
    assert_eq!((id_779, id_772), (15, 14));
    let out = translator
        .translate_outbound(frame_of(id_779, &select_known_packs_payload("26.4.1")))
        .unwrap()
        .unwrap();
    assert_eq!(
        &out[..],
        &frame_of(id_772, &select_known_packs_payload("1.21.7"))[..]
    );

    // 入站：Cfg SB 772 id=7 -> 779 id=7，版本 "1.21.7" -> "26.4.1"。
    let id_772_sb = protocol_id_of_packet(
        772,
        Stage::Configuration,
        Direction::Serverbound,
        "minecraft:select_known_packs",
    )
    .unwrap();
    let id_779_sb = protocol_id_of_packet(
        779,
        Stage::Configuration,
        Direction::Serverbound,
        "minecraft:select_known_packs",
    )
    .unwrap();
    assert_eq!((id_772_sb, id_779_sb), (7, 7));
    let inbound = translator
        .translate_inbound(frame_of(id_772_sb, &select_known_packs_payload("1.21.7")))
        .unwrap()
        .unwrap();
    assert_eq!(
        &inbound[..],
        &frame_of(id_779_sb, &select_known_packs_payload("26.4.1"))[..]
    );
    assert_eq!(translator.context().stats.packets_translated, 2);
}

#[test]
fn select_known_packs_uses_full_varint_string_parsing_not_fixed_offsets() {
    let translator = translator_for(772, Stage::Configuration);
    let id_779 = protocol_id_of_packet(
        779,
        Stage::Configuration,
        Direction::Clientbound,
        "minecraft:select_known_packs",
    )
    .unwrap();
    let id_772 = protocol_id_of_packet(
        772,
        Stage::Configuration,
        Direction::Clientbound,
        "minecraft:select_known_packs",
    )
    .unwrap();

    // 多 pack + 多字节 VarInt 字符串长度（200 字节 namespace），验证不依赖固定偏移。
    let long_namespace = "n".repeat(200);
    let mut payload = Vec::new();
    write_varint(&mut payload, 2);
    write_string(&mut payload, &long_namespace);
    write_string(&mut payload, "core");
    write_string(&mut payload, "26.4.1");
    write_string(&mut payload, "minecraft");
    write_string(&mut payload, "extra");
    write_string(&mut payload, "26.4.1");

    let mut expected = Vec::new();
    write_varint(&mut expected, 2);
    write_string(&mut expected, &long_namespace);
    write_string(&mut expected, "core");
    write_string(&mut expected, "1.21.7");
    write_string(&mut expected, "minecraft");
    write_string(&mut expected, "extra");
    write_string(&mut expected, "1.21.7");

    let out = translator
        .translate_outbound(frame_of(id_779, &payload))
        .unwrap()
        .unwrap();
    assert_eq!(&out[..], &frame_of(id_772, &expected)[..]);
}

fn minimal_login_payload_779() -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&1_i32.to_be_bytes()); // playerId
    out.push(0); // hardcore
    write_varint(&mut out, 1); // levels count
    write_string(&mut out, "minecraft:overworld");
    write_varint(&mut out, 20); // maxPlayers
    write_varint(&mut out, 10); // chunkRadius
    write_varint(&mut out, 10); // simulationDistance
    out.extend_from_slice(&[0, 1, 0]); // reducedDebugInfo, showDeathScreen, doLimitedCrafting
    write_varint(&mut out, 0); // dimensionType
    write_string(&mut out, "minecraft:overworld"); // dimension
    out.extend_from_slice(&[
        1, // gameType
        0, // previousGameType (Optional<GameType> = 空)
        0, // isFlat
        0, // lastDeathLocation = 空
        0, // portalCooldown
        63, // seaLevel
        1, // onlineMode (779 独有)
        0, // enforcesSecureChat
    ]);
    assert_eq!(out.len(), 61);
    out
}

#[test]
fn play_login_rewrites_61_bytes_to_exact_772_69_bytes() {
    let translator = translator_for(772, Stage::Play);
    let id_779 = protocol_id_of_packet(779, Stage::Play, Direction::Clientbound, "minecraft:login")
        .unwrap();
    let id_772 = protocol_id_of_packet(772, Stage::Play, Direction::Clientbound, "minecraft:login")
        .unwrap();
    assert_eq!((id_779, id_772), (51, 43));

    let out = translator
        .translate_outbound(frame_of(id_779, &minimal_login_payload_779()))
        .unwrap()
        .unwrap();

    // 精确字段序列：779 `p[..53]`（dimension 结束） + seed(8B) +
    // `p[53..55]`（gameType/previousGameType） + isDebug(0) +
    // `p[55..59]`（isFlat/lastDeath/portalCooldown/seaLevel=63） + `p[60]`（enforcesSecureChat）。
    let p = minimal_login_payload_779();
    let mut formula = p[..53].to_vec();
    formula.extend_from_slice(&[0u8; 8]);
    formula.extend_from_slice(&p[53..55]);
    formula.push(0);
    formula.extend_from_slice(&p[55..59]);
    formula.push(p[60]);
    assert_eq!(formula.len(), 69);

    let expected_payload = hex_bytes(
        "00000001 00 01 13 6d696e6563726166743a6f766572776f726c64 \
         14 0a 0a 00 01 00 00 13 6d696e6563726166743a6f766572776f726c64 \
         0000000000000000 01 00 00 00 00 00 3f 00",
    );
    assert_eq!(expected_payload.len(), 69);
    assert_eq!(expected_payload, formula);
    assert_eq!(&out[..], &frame_of(id_772, &expected_payload)[..]);
    // 尾字段 enforcesSecureChat 保留在最后一字节。
    assert_eq!(*out.last().unwrap(), 0);
}

#[test]
fn play_login_preserves_optional_fields_and_enforces_secure_chat() {
    let mut payload = minimal_login_payload_779();
    payload.truncate(53); // 保留到 dimension 结束
    payload.extend_from_slice(&[
        1, // gameType
        2, // previousGameType = 2（非 Optional）
        1, // isFlat
        1, // lastDeathLocation present
    ]);
    write_string(&mut payload, "minecraft:the_nether");
    payload.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]); // GlobalPos position
    payload.extend_from_slice(&[
        0, // portalCooldown
        0, // seaLevel
        0, // onlineMode（779 独有）
        1, // enforcesSecureChat
    ]);

    let mut expected = payload[..53].to_vec();
    expected.extend_from_slice(&[0u8; 8]); // seed
    expected.extend_from_slice(&[
        1, // gameType
        2, // previousGameType
        0, // isDebug
        1, // isFlat
        1, // lastDeathLocation present
    ]);
    write_string(&mut expected, "minecraft:the_nether");
    expected.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
    expected.extend_from_slice(&[0, 0, 1]); // portalCooldown, seaLevel, enforcesSecureChat

    let translator = translator_for(772, Stage::Play);
    let id_779 = protocol_id_of_packet(779, Stage::Play, Direction::Clientbound, "minecraft:login")
        .unwrap();
    let out = translator
        .translate_outbound(frame_of(id_779, &payload))
        .unwrap()
        .unwrap();
    assert_eq!(&out[..], &frame_of(43, &expected)[..]);
}

#[test]
fn drop_packets_return_none_and_increment_dropped_stats() {
    let cfg = translator_for(772, Stage::Configuration);
    for name in DROP_CONFIGURATION_CLIENTBOUND {
        let id = protocol_id_of_packet(779, Stage::Configuration, Direction::Clientbound, name)
            .unwrap_or_else(|| panic!("{name} 应在 779 Configuration CB 中"));
        assert_eq!(cfg.translate_outbound(frame_of(id, b"x")).unwrap(), None, "{name}");
    }
    assert_eq!(
        cfg.context().stats.packets_dropped as usize,
        DROP_CONFIGURATION_CLIENTBOUND.len()
    );
    assert_eq!(cfg.context().stats.packets_rejected, 0);

    let play = translator_for(772, Stage::Play);
    for name in DROP_PLAY_CLIENTBOUND {
        let id = protocol_id_of_packet(779, Stage::Play, Direction::Clientbound, name)
            .unwrap_or_else(|| panic!("{name} 应在 779 Play CB 中"));
        assert_eq!(play.translate_outbound(frame_of(id, b"x")).unwrap(), None, "{name}");
    }
    for name in DROP_PLAY_SERVERBOUND {
        let id = protocol_id_of_packet(772, Stage::Play, Direction::Serverbound, name).unwrap();
        assert_eq!(play.translate_inbound(frame_of(id, b"\x00")).unwrap(), None, "{name}");
    }
    assert_eq!(
        play.context().stats.packets_dropped as usize,
        DROP_PLAY_CLIENTBOUND.len() + DROP_PLAY_SERVERBOUND.len()
    );
    assert_eq!(play.context().stats.packets_rejected, 0);
}

#[test]
fn debug_sample_subscription_upgrades_to_debug_subscription_request() {
    let translator = translator_for(772, Stage::Play);
    let id_772 = protocol_id_of_packet(
        772,
        Stage::Play,
        Direction::Serverbound,
        "minecraft:debug_sample_subscription",
    )
    .unwrap();
    let id_779 = protocol_id_of_packet(
        779,
        Stage::Play,
        Direction::Serverbound,
        "minecraft:debug_subscription_request",
    )
    .unwrap();
    assert_eq!((id_772, id_779), (22, 23));

    let mut body = Vec::new();
    write_varint(&mut body, 3);
    let out = translator
        .translate_inbound(frame_of(id_772, &body))
        .unwrap()
        .unwrap();
    assert_eq!(&out[..], &frame_of(id_779, &[0x01, 0x03])[..]);
    assert_eq!(translator.context().stats.packets_translated, 1);
}

#[test]
fn replaced_step_via_network_translator_covers_both_stages_and_all_54_protocols() {
    let mut chain = TranslationChain::with_default_identity_chain();
    assert_eq!(chain.step_count(), 53);
    chain.replace_step(772, 773, ProtocolStep772To773::new());
    assert_eq!(chain.step_count(), 53);

    let protocols = all_protocols();
    assert_eq!(protocols.len(), 54);
    for &protocol in protocols {
        chain
            .find_path(protocol as i32, 779)
            .unwrap_or_else(|e| panic!("protocol {protocol}: {e}"));
    }
    let path = chain.find_path(772, 779).unwrap();
    assert_eq!(path.len(), 7);
    assert_eq!((path[0].from_version(), path[0].to_version()), (772, 773));

    let translator = NetworkTranslator::with_chain_for_stage(772, chain, Stage::Configuration);
    let id_packs_779 = protocol_id_of_packet(
        779,
        Stage::Configuration,
        Direction::Clientbound,
        "minecraft:select_known_packs",
    )
    .unwrap();
    let id_packs_772 = protocol_id_of_packet(
        772,
        Stage::Configuration,
        Direction::Clientbound,
        "minecraft:select_known_packs",
    )
    .unwrap();
    let out = translator
        .translate_outbound(frame_of(id_packs_779, &select_known_packs_payload("26.4.1")))
        .unwrap()
        .unwrap();
    assert_eq!(
        &out[..],
        &frame_of(id_packs_772, &select_known_packs_payload("1.21.7"))[..]
    );

    // registry_data / update_tags 本轮保持 payload 透传、仅换 ID。
    let (id_reg_779, id_reg_772) = (
        protocol_id_of_packet(
            779,
            Stage::Configuration,
            Direction::Clientbound,
            "minecraft:registry_data",
        )
        .unwrap(),
        protocol_id_of_packet(
            772,
            Stage::Configuration,
            Direction::Clientbound,
            "minecraft:registry_data",
        )
        .unwrap(),
    );
    assert_eq!((id_reg_779, id_reg_772), (7, 7));
    let reg = translator
        .translate_outbound(frame_of(id_reg_779, b"snapshot-body"))
        .unwrap()
        .unwrap();
    assert_eq!(&reg[..], &frame_of(id_reg_772, b"snapshot-body")[..]);

    translator.set_stage(Stage::Play);
    let id_login_779 =
        protocol_id_of_packet(779, Stage::Play, Direction::Clientbound, "minecraft:login").unwrap();
    let login = translator
        .translate_outbound(frame_of(id_login_779, &minimal_login_payload_779()))
        .unwrap()
        .unwrap();
    assert_eq!(login[0], 43);
    assert_eq!(login.len(), 1 + 69);

    let id_subscribe_772 = protocol_id_of_packet(
        772,
        Stage::Play,
        Direction::Serverbound,
        "minecraft:debug_sample_subscription",
    )
    .unwrap();
    let inbound = translator
        .translate_inbound(frame_of(id_subscribe_772, &[0x00]))
        .unwrap()
        .unwrap();
    assert_eq!(&inbound[..], &frame_of(23, &[0x01, 0x00])[..]);
}
