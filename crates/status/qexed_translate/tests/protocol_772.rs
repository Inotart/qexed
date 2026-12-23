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

    // registry_data / update_tags 按 772 权威快照投影。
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
    let registries = registries_772();
    let dimension = &registries["registries"]["minecraft:dimension_type"];
    let reg = translator
        .translate_outbound(frame_of(
            id_reg_779,
            &registry_input_payload("minecraft:dimension_type", false),
        ))
        .unwrap()
        .unwrap();
    assert_eq!(
        &reg[..],
        &frame_of(id_reg_772, &registry_expected_payload("minecraft:dimension_type", dimension, false))[..]
    );
    let id_tags_779 = protocol_id_of_packet(
        779,
        Stage::Configuration,
        Direction::Clientbound,
        "minecraft:update_tags",
    )
    .unwrap();
    let id_tags_772 = protocol_id_of_packet(
        772,
        Stage::Configuration,
        Direction::Clientbound,
        "minecraft:update_tags",
    )
    .unwrap();
    assert_eq!((id_tags_779, id_tags_772), (14, 13));
    let tags = translator
        .translate_outbound(frame_of(id_tags_779, b"any-baseline-tags"))
        .unwrap()
        .unwrap();
    assert_eq!(
        &tags[..],
        &frame_of(id_tags_772, &tags_expected_payload(&tags_772()))[..]
    );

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

// ─────────────────────────── 772 权威快照投影 ───────────────────────────

fn registries_772() -> serde_json::Value {
    serde_json::from_str(include_str!("../data/772/registries.json")).unwrap()
}

fn registries_779() -> serde_json::Value {
    serde_json::from_str(include_str!(
        "../../qexed_configuration/data/779/registries.json"
    ))
    .unwrap()
}

fn tags_772() -> serde_json::Value {
    serde_json::from_str(include_str!("../data/772/tags.json")).unwrap()
}

/// 构造 779 基准 registry_data 帧：仅需首条目的 has_nbt 决定整帧 core/full 模式。
fn registry_input_payload(registry_id: &str, has_nbt: bool) -> Vec<u8> {
    let mut out = Vec::new();
    write_string(&mut out, registry_id);
    write_varint(&mut out, 1);
    write_string(&mut out, "minecraft:synthetic_baseline_entry");
    out.push(u8::from(has_nbt));
    out
}

fn registry_expected_payload(
    registry_id: &str,
    entries: &serde_json::Value,
    has_nbt: bool,
) -> Vec<u8> {
    let list = entries.as_array().unwrap();
    let mut out = Vec::new();
    write_string(&mut out, registry_id);
    write_varint(&mut out, list.len() as i32);
    for item in list {
        let pair = item.as_array().unwrap();
        write_string(&mut out, pair[0].as_str().unwrap());
        if has_nbt {
            out.push(1);
            out.extend_from_slice(&hex_bytes(pair[1].as_str().unwrap()));
        } else {
            out.push(0);
        }
    }
    out
}

fn tags_expected_payload(doc: &serde_json::Value) -> Vec<u8> {
    let groups = doc["registries"].as_object().unwrap();
    let mut out = Vec::new();
    write_varint(&mut out, groups.len() as i32);
    for (registry, tags) in groups {
        let list = tags.as_array().unwrap();
        write_string(&mut out, registry);
        write_varint(&mut out, list.len() as i32);
        for tag in list {
            let pair = tag.as_array().unwrap();
            let ids = pair[1].as_array().unwrap();
            write_string(&mut out, pair[0].as_str().unwrap());
            write_varint(&mut out, ids.len() as i32);
            for id in ids {
                write_varint(&mut out, id.as_i64().unwrap() as i32);
            }
        }
    }
    out
}

#[test]
fn registry_data_projects_772_registries_and_drops_779_only_registries() {
    let regs_772 = registries_772()["registries"]
        .as_object()
        .unwrap()
        .clone();
    let regs_779 = registries_779()["registries"]
        .as_object()
        .unwrap()
        .clone();
    assert_eq!(regs_772.len(), 22);
    assert_eq!(regs_779.len(), 34);
    assert_eq!(regs_772.values().map(|v| v.as_array().unwrap().len()).sum::<usize>(), 366);

    let id_779 = protocol_id_of_packet(
        779,
        Stage::Configuration,
        Direction::Clientbound,
        "minecraft:registry_data",
    )
    .unwrap();
    let id_772 = protocol_id_of_packet(
        772,
        Stage::Configuration,
        Direction::Clientbound,
        "minecraft:registry_data",
    )
    .unwrap();
    assert_eq!((id_779, id_772), (7, 7));

    let mut only_779: Vec<&String> = regs_779.keys().filter(|k| !regs_772.contains_key(*k)).collect();
    only_779.sort();
    assert_eq!(only_779.len(), 13);
    let dropped: Vec<&&String> = only_779
        .iter()
        .filter(|k| k.as_str() != "minecraft:pig_sound_variant")
        .collect();
    assert_eq!(dropped.len(), 12);

    // 无状态、逐帧确定性：正序与逆序交叉调用结果完全一致。
    for has_nbt in [false, true] {
        let forward = translator_for(772, Stage::Configuration);
        let reverse = translator_for(772, Stage::Configuration);
        let mut keys: Vec<&String> = regs_772.keys().collect();
        for key in &keys {
            let (input_key, target_key) = if key.as_str() == "minecraft:dimension" {
                ("minecraft:pig_sound_variant", "minecraft:dimension")
            } else {
                (key.as_str(), key.as_str())
            };
            assert!(regs_779.contains_key(input_key), "779 应含 {input_key}");
            let input = frame_of(id_779, &registry_input_payload(input_key, has_nbt));
            let expected = frame_of(
                id_772,
                &registry_expected_payload(target_key, &regs_772[target_key], has_nbt),
            );
            let out = forward.translate_outbound(input.clone()).unwrap().expect("772 registry");
            assert_eq!(&out[..], &expected[..], "forward {key} has_nbt={has_nbt}");
            let out_rev = reverse.translate_outbound(input).unwrap().expect("772 registry");
            assert_eq!(&out_rev[..], &expected[..], "reverse {key} has_nbt={has_nbt}");
        }
        for key in dropped.iter().rev() {
            assert_eq!(
                forward
                    .translate_outbound(frame_of(id_779, &registry_input_payload(key, has_nbt)))
                    .unwrap(),
                None,
                "779-only registry {key} must be dropped"
            );
            assert_eq!(
                reverse
                    .translate_outbound(frame_of(id_779, &registry_input_payload(key, has_nbt)))
                    .unwrap(),
                None,
                "779-only registry {key} must be dropped"
            );
        }
        keys.reverse();
    }
}

#[test]
fn update_tags_projects_772_snapshot_with_empty_tags_and_is_fire() {
    let doc = tags_772();
    let groups = doc["registries"].as_object().unwrap();
    assert_eq!(groups.len(), 13);

    let id_779 = protocol_id_of_packet(
        779,
        Stage::Configuration,
        Direction::Clientbound,
        "minecraft:update_tags",
    )
    .unwrap();
    let id_772 = protocol_id_of_packet(
        772,
        Stage::Configuration,
        Direction::Clientbound,
        "minecraft:update_tags",
    )
    .unwrap();
    assert_eq!((id_779, id_772), (14, 13));

    let translator = translator_for(772, Stage::Configuration);
    let expected = frame_of(id_772, &tags_expected_payload(&doc));
    let out = translator
        .translate_outbound(frame_of(id_779, b"baseline-tags"))
        .unwrap()
        .unwrap();
    assert_eq!(&out[..], &expected[..]);

    // 解析投影后的线格式，确认 13 组、4 个空标签与 damage_type/is_fire 保留。
    let body = &out[1..];
    fn read_varint(body: &[u8], c: &mut usize) -> i32 {
        let (value, len) = qexed_network::split_packet_id(&body[*c..]).unwrap();
        *c += len;
        value
    }
    fn read_string(body: &[u8], c: &mut usize) -> String {
        let len = read_varint(body, c) as usize;
        let s = std::str::from_utf8(&body[*c..*c + len]).unwrap().to_string();
        *c += len;
        s
    }
    let mut cursor = 0;
    let group_count = read_varint(body, &mut cursor);
    assert_eq!(group_count, 13);
    let mut empty_tags = Vec::new();
    let mut is_fire = None;
    for _ in 0..group_count {
        let registry = read_string(body, &mut cursor);
        let tag_count = read_varint(body, &mut cursor);
        for _ in 0..tag_count {
            let name = read_string(body, &mut cursor);
            let ids = read_varint(body, &mut cursor);
            let mut values = Vec::new();
            for _ in 0..ids {
                values.push(read_varint(body, &mut cursor));
            }
            if values.is_empty() {
                empty_tags.push((registry.clone(), name.clone()));
            }
            if registry == "minecraft:damage_type" && name == "minecraft:is_fire" {
                is_fire = Some(values);
            }
        }
    }
    assert_eq!(cursor, body.len());
    assert_eq!(empty_tags.len(), 4);
    assert!(empty_tags.contains(&("minecraft:block".into(), "minecraft:incorrect_for_diamond_tool".into())));
    assert!(empty_tags.contains(&("minecraft:dialog".into(), "minecraft:pause_screen_additions".into())));
    assert_eq!(is_fire, Some(vec![21, 3, 31, 24, 20, 45, 14]));
}
