//! 764..=777 各协议 `ProtocolStepLegacy` 字节级验收（779 基准投影）。

use bytes::BytesMut;
use qexed_network::PacketTranslator;
use qexed_packet_id_table::{Direction, Stage, protocol_id_of_packet};
use qexed_translate::{
    LEGACY_PROTOCOLS, NetworkTranslator, ProtocolStep, ProtocolStepLegacy,
    pack_version_for_protocol, registries_doc, tags_doc,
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

/// 独立字面量：764..=777 各协议 `select_known_packs` 的 `minecraft:core` 版本串。
/// 来源：`crates/data_analysis/qexed_version/version.json` 与 `notes-login-layouts.md` §4。
/// 不调用被测的 `pack_version_for_protocol`，避免同源期望（tautology）。
const EXPECTED_CORE_VERSIONS: &[(i32, &str)] = &[
    (764, "1.20.2"),
    (765, "1.20.3"),
    (766, "1.20.5"),
    (767, "1.21"),
    (768, "1.21.2"),
    (769, "1.21.4"),
    (770, "1.21.5"),
    (771, "1.21.6"),
    (772, "1.21.7"),
    (773, "1.21.9"),
    (774, "1.21.11"),
    (775, "26.1"),
    (776, "26.2"),
    (777, "26.3"),
];

/// 独立快照指纹：协议、registries.json 内容校验和、tags.json 内容校验和、
/// 动态注册表数、tags 组数、`minecraft:is_fire` 标签条目数。
/// 校验和为 128 位双混合 FNV 内容校验和（见 `content_checksum`），
/// 直接从 `data/<p>/{registries,tags}.json` 原始字节计算，不依赖被测函数。
const EXPECTED_SNAPSHOT_DIGESTS: &[(i32, &str, &str, usize, usize, usize)] = &[
    (764, "5a10ad4743c15d980aa705ecc53e36b2", "ff07680e7475faae2b86c44e2a71dc98", 19, 10, 6),
    (765, "add2acbab9a0a0aad24a88cccb86f05d", "95dc9974f855d1d8202ca0228a166388", 19, 10, 6),
    (766, "149aa19a7bfefc815008ac35007a61e9", "399258f70539631e196507d023a85ca1", 8, 8, 6),
    (767, "54671443eec2720fb08d6bff69facf01", "15a273269c0c9f4ccedfd7af6f79a43c", 11, 13, 7),
    (768, "aa950c27a5e959965d9745b9494abb3d", "e56497ce8e76cb792014d2b65b35bc74", 12, 13, 7),
    (769, "087cf7c5ee16cea8454fd7bfca2763d5", "62f259b1da1cac4807d7f2d7ce171404", 12, 13, 7),
    (770, "3565ae4681be0f0b76b8c3e4219be382", "178e084d3bec929c4aa70a0bc9f3e2e3", 20, 12, 7),
    (771, "84fea94d491b65471814b231fdee9ca3", "30df48a4fbd21ef9b61887c802b80bde", 21, 13, 7),
    (772, "8571bd6b22bf987f4fa44cc4b65b2b11", "8e3e74e9e840e9be3aa010316b64ac88", 22, 13, 7),
    (773, "74f9f1d4a6ff0b2cb1a67632b44859ca", "db8310a064b1d8127d1f6e0b78ddff6d", 21, 13, 7),
    (774, "ed30feec17d50673f51f4a7f1b187901", "242ecd34f2919324bac19ead2b892b01", 23, 14, 7),
    (775, "770d3c05be3a778fc8ca2f8555f6ad2a", "b3586633ca45f5d737c8c540f141d2a6", 28, 15, 7),
    (776, "30a99ac4bf3213cbf222ccf035aafe6c", "7ae01372225abc48c390cdc3c436d7c6", 29, 15, 8),
    (777, "6ae83ee949e7e441e36d54dba2d736bf", "844996f6d8c5c604b224eeb2785655a0", 32, 15, 8),
];

fn content_checksum(bytes: &[u8]) -> String {
    const MASK: u64 = 0xffff_ffff_ffff_ffff;
    let mut a = 0xcbf2_9ce4_8422_2325_u64;
    let mut b = 0x9e37_79b9_7f4a_7c15_u64;
    for &byte in bytes {
        a = (a ^ (byte as u64)).wrapping_mul(0x0000_0100_0000_01b3);
        b = ((b.wrapping_add(byte as u64) ^ (b >> 7)) & MASK)
            .wrapping_mul(0xbf58_476d_1ce4_e5b9);
    }
    format!("{a:016x}{b:016x}")
}

#[test]
fn custom_payload_passthrough_and_id_remap_for_777() {
    // 777（26.3）的 custom_payload 与 779 同为 `channel:String + data:RestBuffer`，
    // 仅 Play CB 包 ID 不同（779=25，777=24）；原样透传投影链（26.3 -> 779 出站）。
    let chain = ProtocolStepLegacy::chain_excluding_for(777);
    let translator = NetworkTranslator::with_chain_for_stage(777, chain, Stage::Play);
    let mut payload = Vec::new();
    write_string(&mut payload, "bungeecord:main");
    payload.extend_from_slice(b"\x00\x07Connect\x00\x05lobby");
    let id_779 = id_of(779, Stage::Play, Direction::Clientbound, "minecraft:custom_payload").unwrap();
    let id_777 = id_of(777, Stage::Play, Direction::Clientbound, "minecraft:custom_payload").unwrap();
    assert_eq!((id_779, id_777), (25, 24));
    let out = translator
        .translate_outbound(frame_of(id_779, &payload))
        .unwrap()
        .expect("777 custom_payload must be projected, not dropped");
    assert_eq!(&out[..], &frame_of(id_777, &payload)[..]);
    assert_eq!(translator.context().stats.packets_translated, 1);
    assert_eq!(translator.context().stats.packets_dropped, 0);
}

fn raw_snapshot_bytes(protocol: i32, kind: &str) -> Vec<u8> {
    let path = format!(
        "{}/data/{}/{kind}.json",
        env!("CARGO_MANIFEST_DIR"),
        protocol
    );
    std::fs::read(&path).unwrap_or_else(|err| panic!("missing snapshot {path}: {err}"))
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
    let chain = ProtocolStepLegacy::chain_excluding_for(protocol);
    assert_eq!(chain.step_count(), 53);
    assert_eq!(chain.steps_from(protocol).len(), 1);
    assert_eq!(
        (chain.steps_from(protocol)[0].from_version(), chain.steps_from(protocol)[0].to_version()),
        (protocol, protocol + 1)
    );
    NetworkTranslator::with_chain_for_stage(protocol, chain, stage)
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
        1, // onlineMode
        0, // enforcesSecureChat
    ]);
    assert_eq!(out.len(), 61);
    out
}

fn expected_login_hex(protocol: i32) -> (&'static str, usize) {
    match protocol {
        764 | 765 => (
            "00000001 00 01 13 6d696e6563726166743a6f766572776f726c64 \
             14 0a 0a 00 01 00 13 6d696e6563726166743a6f766572776f726c64 \
             13 6d696e6563726166743a6f766572776f726c64 \
             0000000000000000 01 00 00 00 00 00",
            86,
        ),
        766 | 767 => (
            "00000001 00 01 13 6d696e6563726166743a6f766572776f726c64 \
             14 0a 0a 00 01 00 00 13 6d696e6563726166743a6f766572776f726c64 \
             0000000000000000 01 00 00 00 00 00 00",
            68,
        ),
        768..=775 => (
            "00000001 00 01 13 6d696e6563726166743a6f766572776f726c64 \
             14 0a 0a 00 01 00 00 13 6d696e6563726166743a6f766572776f726c64 \
             0000000000000000 01 00 00 00 00 00 3f 00",
            69,
        ),
        776 | 777 => (
            "00000001 00 01 13 6d696e6563726166743a6f766572776f726c64 \
             14 0a 0a 00 01 00 00 13 6d696e6563726166743a6f766572776f726c64 \
             0000000000000000 01 00 00 00 00 00 3f 01 00",
            70,
        ),
        _ => panic!("unexpected protocol {protocol}"),
    }
}

fn registry_input_payload(registry_id: &str, has_nbt: bool) -> Vec<u8> {
    let mut out = Vec::new();
    write_string(&mut out, registry_id);
    write_varint(&mut out, 1);
    write_string(&mut out, "minecraft:synthetic_baseline_entry");
    out.push(u8::from(has_nbt));
    if has_nbt {
        // 空匿名 NBT Compound（0x0a + 根名长度 0 + 结束字节 0）。
        out.extend_from_slice(&[0x0a, 0x00, 0x00]);
    }
    out
}

fn registry_expected_payload(
    registry_id: &str,
    entries: Option<&serde_json::Value>,
    has_nbt: bool,
) -> Vec<u8> {
    let list: &[serde_json::Value] = match entries {
        Some(value) => value.as_array().unwrap(),
        None => &[],
    };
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

fn baseline_registries() -> &'static serde_json::Value {
    static DOC: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();
    DOC.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../qexed_configuration/data/779/registries.json"
        ))
        .unwrap()
    })
}

#[test]
fn legacy_protocols_cover_764_to_777() {
    assert_eq!(LEGACY_PROTOCOLS, (764..=777).collect::<Vec<i32>>().as_slice());
    for &protocol in LEGACY_PROTOCOLS {
        let step = ProtocolStepLegacy::new(protocol);
        assert_eq!((step.from_version(), step.to_version()), (protocol, protocol + 1));
        for (stage, direction) in [
            (Stage::Configuration, Direction::Clientbound),
            (Stage::Configuration, Direction::Serverbound),
            (Stage::Play, Direction::Clientbound),
            (Stage::Play, Direction::Serverbound),
        ] {
            let name = match (stage, direction) {
                (Stage::Configuration, Direction::Clientbound) => "minecraft:select_known_packs",
                (Stage::Configuration, Direction::Serverbound) => "minecraft:select_known_packs",
                (Stage::Play, Direction::Clientbound) => "minecraft:login",
                (Stage::Play, Direction::Serverbound) => "minecraft:debug_sample_subscription",
                _ => unreachable!(),
            };
            let _ = (name, protocol_id_of_packet(protocol as u32, stage, direction, name));
        }
    }
}

#[test]
fn select_known_packs_rewrites_core_version_in_both_directions_for_all_protocols() {
    let id_779 = protocol_id_of_packet(
        779,
        Stage::Configuration,
        Direction::Clientbound,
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
    assert_eq!((id_779, id_779_sb), (15, 7));

    assert_eq!(
        EXPECTED_CORE_VERSIONS.iter().map(|&(p, _)| p).collect::<Vec<_>>(),
        LEGACY_PROTOCOLS,
        "独立 core 版本字面量表必须覆盖全部 LEGACY_PROTOCOLS"
    );
    for &(protocol, core) in EXPECTED_CORE_VERSIONS.iter().filter(|&&(p, _)| p >= 766) {
        assert_eq!(pack_version_for_protocol(protocol), core, "protocol {protocol}");
        let id_cb = id_of(
            protocol,
            Stage::Configuration,
            Direction::Clientbound,
            "minecraft:select_known_packs",
        )
        .unwrap();
        let id_sb = id_of(
            protocol,
            Stage::Configuration,
            Direction::Serverbound,
            "minecraft:select_known_packs",
        )
        .unwrap();
        assert_eq!(id_sb, 7, "protocol {protocol}");

        let translator = translator_for(protocol, Stage::Configuration);
        let out = translator
            .translate_outbound(frame_of(id_779, &select_known_packs_payload("26.4.1")))
            .unwrap()
            .unwrap();
        assert_eq!(
            &out[..],
            &frame_of(id_cb, &select_known_packs_payload(core))[..],
            "protocol {protocol} outbound select_known_packs"
        );

        let inbound = translator
            .translate_inbound(frame_of(id_sb, &select_known_packs_payload(core)))
            .unwrap()
            .unwrap();
        assert_eq!(
            &inbound[..],
            &frame_of(id_779_sb, &select_known_packs_payload("26.4.1"))[..],
            "protocol {protocol} inbound select_known_packs"
        );
        assert_eq!(translator.context().stats.packets_translated, 2);
    }

    // 764/765 无 select_known_packs 包：779 帧直接丢弃，且版本串仅用于表完整性。
    for &(protocol, core) in EXPECTED_CORE_VERSIONS.iter().filter(|&&(p, _)| p <= 765) {
        assert_eq!(pack_version_for_protocol(protocol), core, "protocol {protocol}");
        assert_eq!(id_of(protocol, Stage::Configuration, Direction::Clientbound, "minecraft:select_known_packs"), None);
        assert_eq!(id_of(protocol, Stage::Configuration, Direction::Serverbound, "minecraft:select_known_packs"), None);
        let translator = translator_for(protocol, Stage::Configuration);
        assert_eq!(
            translator
                .translate_outbound(frame_of(id_779, &select_known_packs_payload("26.4.1")))
                .unwrap(),
            None
        );
    }
}

#[test]
fn registry_data_projects_exact_snapshot_frames_for_all_protocols() {
    let baseline = baseline_registries()["registries"].as_object().unwrap();
    assert_eq!(baseline.len(), 34);
    let id_779 = protocol_id_of_packet(
        779,
        Stage::Configuration,
        Direction::Clientbound,
        "minecraft:registry_data",
    )
    .unwrap();
    assert_eq!(id_779, 7);

    for &protocol in LEGACY_PROTOCOLS.iter().filter(|&&p| p >= 766) {
        let doc = registries_doc(protocol);
        let registries = doc["registries"].as_object().unwrap();
        let snapshot_count = doc["registry_count"].as_u64().unwrap() as usize;
        assert_eq!(registries.len(), snapshot_count, "protocol {protocol}");
        let alias = ProtocolStepLegacy::new(protocol).registry_alias_slot();
        let expected_total = baseline
            .keys()
            .filter(|k| {
                registries.contains_key(k.as_str())
                    || alias == Some(k.as_str())
            })
            .count();
        let missing_dimension = doc["missing_registries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "dimension" || v == "minecraft:dimension");

        for has_nbt in [false, true] {
            let translator = translator_for(protocol, Stage::Configuration);
            let mut emitted: Vec<(String, Vec<u8>)> = Vec::new();
            for input_key in baseline.keys() {
                let out = translator
                    .translate_outbound(frame_of(id_779, &registry_input_payload(input_key, has_nbt)))
                    .unwrap();
                if let Some(frame) = out {
                    assert_eq!(frame[0], 7, "protocol {protocol} registry_data id");
                    let mut cursor = 0;
                    let target_id = read_string(&frame[1..], &mut cursor);
                    let count = read_varint(&frame[1..], &mut cursor);
                    assert!(count >= 0);
                    emitted.push((target_id, frame[1..].to_vec()));
                }
            }
            // 帧数精确等于目标快照 N +（若使用别名槽则 +1）。
            assert_eq!(emitted.len(), expected_total, "protocol {protocol} has_nbt={has_nbt}");
            let mut seen = std::collections::BTreeSet::new();
            for (target_id, body) in &emitted {
                assert!(seen.insert(target_id.clone()), "protocol {protocol} duplicate {target_id}");
                let entries = match registries.get(target_id) {
                    Some(entries) => Some(entries),
                    None if target_id == "minecraft:dimension" => {
                        assert!(missing_dimension, "protocol {protocol} 不应输出无来源 dimension");
                        assert!(alias.is_some());
                        None // 空条目帧，不伪造 NBT
                    }
                    None => panic!("protocol {protocol} 输出非目标注册表 {target_id}"),
                };
                assert_eq!(
                    body,
                    &registry_expected_payload(target_id, entries, has_nbt),
                    "protocol {protocol} registry {target_id} has_nbt={has_nbt}"
                );
            }
            for key in registries.keys() {
                assert!(seen.contains(key), "protocol {protocol} missing registry {key}");
            }
        }
    }
}

fn write_nbt_string(out: &mut Vec<u8>, text: &str) {
    let raw = text.as_bytes();
    out.extend_from_slice(&(raw.len() as u16).to_be_bytes());
    out.extend_from_slice(raw);
}

fn write_nbt_field(out: &mut Vec<u8>, tag: u8, name: &str, payload: &[u8]) {
    out.push(tag);
    write_nbt_string(out, name);
    out.extend_from_slice(payload);
}

/// 独立按 wiki.vg 1.20.2/1.20.3 Registry Data 规格构造期望的单帧匿名 NBT compound。
fn expected_nbt_registry_compound(doc: &serde_json::Value) -> Vec<u8> {
    let registries = doc["registries"].as_object().unwrap();
    let mut out = vec![0x0a]; // 根匿名 TAG_Compound
    for (registry_id, entries) in registries {
        let list = entries.as_array().unwrap();
        let mut reg_body = Vec::new();
        let mut type_payload = Vec::new();
        write_nbt_string(&mut type_payload, registry_id);
        write_nbt_field(&mut reg_body, 0x08, "type", &type_payload);
        let mut value_payload = vec![0x0a];
        value_payload.extend_from_slice(&(list.len() as i32).to_be_bytes());
        for (index, item) in list.iter().enumerate() {
            let pair = item.as_array().unwrap();
            let entry_id = pair[0].as_str().unwrap();
            let nbt_hex: String = pair[1].as_str().unwrap().chars().filter(|c| !c.is_whitespace()).collect();
            let element = hex_bytes(&nbt_hex);
            assert_ne!(element[0], 0x00);
            let mut entry_body = Vec::new();
            let mut name_payload = Vec::new();
            write_nbt_string(&mut name_payload, entry_id);
            write_nbt_field(&mut entry_body, 0x08, "name", &name_payload);
            write_nbt_field(&mut entry_body, 0x03, "id", &(index as i32).to_be_bytes());
            write_nbt_field(&mut entry_body, element[0], "element", &element[1..]);
            entry_body.push(0x00);
            // TAG_List 中的匿名 TAG_Compound 字段名长度 0。
            value_payload.push(0x0a);
            value_payload.extend_from_slice(&[0x00, 0x00]);
            value_payload.extend_from_slice(&entry_body);
        }
        write_nbt_field(&mut reg_body, 0x09, "value", &value_payload);
        reg_body.push(0x00);
        write_nbt_field(&mut out, 0x0a, registry_id, &reg_body);
    }
    out.push(0x00);
    out
}

#[test]
fn registry_data_nbt_compound_matches_exact_snapshot_for_764_765() {
    let id_779 = protocol_id_of_packet(
        779, Stage::Configuration, Direction::Clientbound, "minecraft:registry_data",
    )
    .unwrap();
    assert_eq!(id_779, 7);

    for &protocol in &[764, 765] {
        let doc = registries_doc(protocol);
        let registries = doc["registries"].as_object().unwrap();
        assert_eq!(registries.len(), 19, "protocol {protocol}");
        assert_eq!(doc["entry_count"].as_u64(), Some(927), "protocol {protocol}");
        assert_eq!(doc["full_nbt_bytes"].as_u64().unwrap() as usize,
            registries.values().flat_map(|v| v.as_array().unwrap())
                .map(|item| item[1].as_str().unwrap().len() / 2).sum::<usize>(),
            "protocol {protocol} full_nbt_bytes");
        let expected_nbt = expected_nbt_registry_compound(doc);
        let expected_frame = frame_of(5, &expected_nbt);

        for input in [
            registry_input_payload("minecraft:dimension_type", false),
            registry_input_payload("minecraft:worldgen/biome", true),
            Vec::new(),
        ] {
            let translator = translator_for(protocol, Stage::Configuration);
            let out = translator
                .translate_outbound(frame_of(id_779, &input))
                .unwrap()
                .unwrap();
            assert_eq!(&out[..], &expected_frame[..], "protocol {protocol} NBT compound 逐字节不一致（无状态/帧顺序无关）");
        }

        // 结构化断言：19 个注册表根字段、每字段 type == 注册表 id、value 列表长度与 entry id/int id/element 全量一致。
        let mut cursor = 1; // 跳过包 ID 5
        assert_eq!(expected_nbt[0], 0x0a);
        let mut count = 0;
        while expected_nbt[cursor] != 0x00 {
            assert_eq!(expected_nbt[cursor], 0x0a, "protocol {protocol} 注册表字段必须是 compound");
            cursor += 1;
            let name_len = u16::from_be_bytes([expected_nbt[cursor], expected_nbt[cursor + 1]]) as usize;
            cursor += 2;
            let registry_id = std::str::from_utf8(&expected_nbt[cursor..cursor + name_len]).unwrap();
            cursor += name_len;
            let entries = registries[registry_id].as_array().unwrap();
            assert_eq!(expected_nbt[cursor], 0x08, "type tag");
            cursor += 1;
            let type_key_len = u16::from_be_bytes([expected_nbt[cursor], expected_nbt[cursor + 1]]) as usize;
            cursor += 2;
            assert_eq!(&expected_nbt[cursor..cursor + type_key_len], b"type");
            cursor += type_key_len;
            let type_len = u16::from_be_bytes([expected_nbt[cursor], expected_nbt[cursor + 1]]) as usize;
            cursor += 2;
            assert_eq!(&expected_nbt[cursor..cursor + type_len], registry_id.as_bytes(), "type == registry_id");
            cursor += type_len;
            assert_eq!(expected_nbt[cursor], 0x09, "value tag");
            cursor += 1;
            let value_len = u16::from_be_bytes([expected_nbt[cursor], expected_nbt[cursor + 1]]) as usize;
            cursor += 2;
            assert_eq!(&expected_nbt[cursor..cursor + value_len], b"value");
            cursor += value_len;
            assert_eq!(expected_nbt[cursor], 0x0a, "list element type compound");
            cursor += 1;
            let list_len = i32::from_be_bytes(expected_nbt[cursor..cursor + 4].try_into().unwrap());
            cursor += 4;
            assert_eq!(list_len as usize, entries.len(), "protocol {protocol} {registry_id} 条目数");
            for (index, item) in entries.iter().enumerate() {
                let pair = item.as_array().unwrap();
                assert_eq!(expected_nbt[cursor], 0x0a);
                assert_eq!(&expected_nbt[cursor + 1..cursor + 3], &[0x00, 0x00], "list 条目匿名 compound");
                cursor += 3;
                assert_eq!(expected_nbt[cursor], 0x08);
                cursor += 1;
                let n = u16::from_be_bytes([expected_nbt[cursor], expected_nbt[cursor + 1]]) as usize;
                cursor += 2;
                assert_eq!(&expected_nbt[cursor..cursor + n], b"name");
                cursor += n;
                let el = u16::from_be_bytes([expected_nbt[cursor], expected_nbt[cursor + 1]]) as usize;
                cursor += 2;
                assert_eq!(&expected_nbt[cursor..cursor + el], pair[0].as_str().unwrap().as_bytes());
                cursor += el;
                assert_eq!(expected_nbt[cursor], 0x03);
                cursor += 1;
                let id_len = u16::from_be_bytes([expected_nbt[cursor], expected_nbt[cursor + 1]]) as usize;
                cursor += 2;
                assert_eq!(&expected_nbt[cursor..cursor + id_len], b"id");
                cursor += id_len;
                assert_eq!(i32::from_be_bytes(expected_nbt[cursor..cursor + 4].try_into().unwrap()), index as i32);
                cursor += 4;
                let nbt_hex: String = pair[1].as_str().unwrap().chars().filter(|c| !c.is_whitespace()).collect();
                let element = hex_bytes(&nbt_hex);
                assert_eq!(expected_nbt[cursor], element[0], "element 根标签");
                cursor += 1;
                let el_len = u16::from_be_bytes([expected_nbt[cursor], expected_nbt[cursor + 1]]) as usize;
                cursor += 2;
                assert_eq!(&expected_nbt[cursor..cursor + el_len], b"element");
                cursor += el_len;
                assert_eq!(&expected_nbt[cursor..cursor + element.len() - 1], &element[1..], "element 全量 NBT");
                cursor += element.len() - 1;
                assert_eq!(expected_nbt[cursor], 0x00, "entry compound 结束");
                cursor += 1;
            }
            assert_eq!(expected_nbt[cursor], 0x00, "注册表 compound 结束");
            cursor += 1;
            count += 1;
        }
        assert_eq!(count, 19);
        assert_eq!(expected_nbt[cursor], 0x00, "根 compound 结束");
        cursor += 1;
        assert_eq!(cursor, expected_nbt.len());
    }
}

#[test]
fn snapshot_digests_and_projection_are_independent_of_production_accessors() {
    assert_eq!(
        EXPECTED_SNAPSHOT_DIGESTS.iter().map(|row| row.0).collect::<Vec<_>>(),
        (764..=777).collect::<Vec<_>>(),
        "独立快照指纹表必须覆盖 764..=777"
    );
    let id_779_tags = protocol_id_of_packet(
        779, Stage::Configuration, Direction::Clientbound, "minecraft:update_tags",
    )
    .unwrap();
    let id_779_registry = protocol_id_of_packet(
        779, Stage::Configuration, Direction::Clientbound, "minecraft:registry_data",
    )
    .unwrap();

    for &(protocol, reg_digest, tags_digest, reg_count, tag_groups, is_fire_count) in
        EXPECTED_SNAPSHOT_DIGESTS
    {
        let raw_reg = raw_snapshot_bytes(protocol, "registries");
        let raw_tags = raw_snapshot_bytes(protocol, "tags");
        assert_eq!(content_checksum(&raw_reg), reg_digest, "protocol {protocol} registries.json 内容校验和");
        assert_eq!(content_checksum(&raw_tags), tags_digest, "protocol {protocol} tags.json 内容校验和");
        let raw_reg_doc: serde_json::Value = serde_json::from_slice(&raw_reg).unwrap();
        let raw_tags_doc: serde_json::Value = serde_json::from_slice(&raw_tags).unwrap();

        // 生产访问器必须与独立原始快照逐字段一致（替换 tags_doc/registries_doc 会失败）。
        assert_eq!(registries_doc(protocol), &raw_reg_doc, "protocol {protocol} registries_doc");
        assert_eq!(tags_doc(protocol), &raw_tags_doc, "protocol {protocol} tags_doc");
        assert_eq!(raw_reg_doc["registries"].as_object().unwrap().len(), reg_count, "protocol {protocol}");
        assert_eq!(raw_tags_doc["registries"].as_object().unwrap().len(), tag_groups, "protocol {protocol}");
        let fire = raw_tags_doc["registries"]["minecraft:damage_type"]
            .as_array()
            .unwrap()
            .iter()
            .find(|tag| tag[0] == "minecraft:is_fire")
            .expect("is_fire");
        assert_eq!(fire[1].as_array().unwrap().len(), is_fire_count, "protocol {protocol} is_fire");

        // 投影输出必须与独立原始快照编码一致，而非仅与生产访问器自洽。
        let translator = translator_for(protocol, Stage::Configuration);
        let tags_out = translator
            .translate_outbound(frame_of(id_779_tags, b"baseline-tags"))
            .unwrap()
            .unwrap();
        assert_eq!(
            &tags_out[..],
            &frame_of(
                id_of(protocol, Stage::Configuration, Direction::Clientbound, "minecraft:update_tags").unwrap(),
                &tags_expected_payload(&raw_tags_doc)
            )[..],
            "protocol {protocol} update_tags 投影与原始快照不一致"
        );
        let mut cursor = 0;
        assert_eq!(read_varint(&tags_out[1..], &mut cursor) as usize, tag_groups, "protocol {protocol} tags 组数");

        if protocol <= 765 {
            let reg_out = translator
                .translate_outbound(frame_of(id_779_registry, &[]))
                .unwrap()
                .unwrap();
            assert_eq!(reg_out[0], 5, "protocol {protocol}");
            assert_eq!(
                &reg_out[1..],
                &expected_nbt_registry_compound(&raw_reg_doc),
                "protocol {protocol} NBT compound 与原始快照不一致"
            );
        } else {
            // 独立字面量：767..=776 缺 dimension，用 779 独有槽输出 1 帧空条目；777 齐全。
            // 772 的 snapshot 已含 dimension 条目，其别名槽 pig_sound_variant 映射回 dimension。
            let alias_slot: Option<&str> = match protocol {
                766..=771 | 773..=776 => Some("minecraft:block_sound_set"),
                772 => Some("minecraft:pig_sound_variant"),
                _ => None,
            };
            let expected_frames = baseline_registries()["registries"]
                .as_object()
                .unwrap()
                .keys()
                .filter(|k| {
                    raw_reg_doc["registries"].as_object().unwrap().contains_key(k.as_str())
                        || alias_slot == Some(k.as_str())
                })
                .count();
            assert_eq!(expected_frames, reg_count + usize::from((766..=776).contains(&protocol)) - usize::from(protocol == 772));
            let mut emitted = 0;
            for input_key in baseline_registries()["registries"].as_object().unwrap().keys() {
                let out = translator
                    .translate_outbound(frame_of(id_779_registry, &registry_input_payload(input_key, false)))
                    .unwrap();
                if let Some(frame) = out {
                    assert_eq!(frame[0], 7, "protocol {protocol}");
                    let mut c = 0;
                    let name = read_string(&frame[1..], &mut c);
                    let expected_entries = match raw_reg_doc["registries"].get(&name) {
                        Some(entries) => Some(entries),
                        None if name == "minecraft:dimension" => None,
                        None => panic!("protocol {protocol} 输出非目标注册表 {name}"),
                    };
                    assert_eq!(
                        &frame[1..],
                        &registry_expected_payload(&name, expected_entries, false),
                        "protocol {protocol} registry_data {name} 与原始快照不一致"
                    );
                    emitted += 1;
                }
            }
            assert_eq!(emitted, expected_frames, "protocol {protocol} registry_data 帧数");
        }
    }
}

fn read_varint(body: &[u8], cursor: &mut usize) -> i32 {
    let (value, len) = qexed_network::split_packet_id(&body[*cursor..]).unwrap();
    *cursor += len;
    value
}

fn read_string(body: &[u8], cursor: &mut usize) -> String {
    let len = read_varint(body, cursor) as usize;
    let s = std::str::from_utf8(&body[*cursor..*cursor + len]).unwrap().to_string();
    *cursor += len;
    s
}

#[test]
fn update_tags_projects_exact_snapshot_for_all_protocols() {
    let id_779 = protocol_id_of_packet(
        779,
        Stage::Configuration,
        Direction::Clientbound,
        "minecraft:update_tags",
    )
    .unwrap();
    assert_eq!(id_779, 14);

    for &protocol in LEGACY_PROTOCOLS {
        let doc = tags_doc(protocol);
        let groups = doc["registries"].as_object().unwrap();
        let id_target = id_of(
            protocol,
            Stage::Configuration,
            Direction::Clientbound,
            "minecraft:update_tags",
        )
        .unwrap();
        let translator = translator_for(protocol, Stage::Configuration);
        let out = translator
            .translate_outbound(frame_of(id_779, b"baseline-tags"))
            .unwrap()
            .unwrap();
        assert_eq!(
            &out[..],
            &frame_of(id_target, &tags_expected_payload(doc))[..],
            "protocol {protocol} update_tags"
        );

        // 解析投影线格式，断言组数与 tags 快照一致，并保留空标签 / is_fire。
        let body = &out[1..];
        let mut cursor = 0;
        assert_eq!(read_varint(body, &mut cursor) as usize, groups.len());
        let mut empty_tags = 0;
        let mut is_fire = None;
        for _ in 0..groups.len() {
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
                    empty_tags += 1;
                }
                if registry == "minecraft:damage_type" && name == "minecraft:is_fire" {
                    is_fire = Some(values);
                }
            }
        }
        assert_eq!(cursor, body.len(), "protocol {protocol} tags 尾部");
        let expected_empty = doc["registries"]
            .as_object()
            .unwrap()
            .values()
            .flat_map(|v| v.as_array().unwrap())
            .filter(|t| t[1].as_array().unwrap().is_empty())
            .count();
        assert_eq!(empty_tags, expected_empty, "protocol {protocol} 空标签数");
        assert!(is_fire.is_some() && !is_fire.unwrap().is_empty(), "protocol {protocol} is_fire");
    }
}

#[test]
fn play_login_matches_exact_golden_bytes_for_all_protocols() {
    let id_779 = protocol_id_of_packet(779, Stage::Play, Direction::Clientbound, "minecraft:login")
        .unwrap();
    assert_eq!(id_779, 51);
    let p = minimal_login_payload_779();

    for &protocol in LEGACY_PROTOCOLS {
        let id_target =
            id_of(protocol, Stage::Play, Direction::Clientbound, "minecraft:login")
                .unwrap();
        let (hex, len) = expected_login_hex(protocol);
        let expected = hex_bytes(hex);
        assert_eq!(expected.len(), len, "protocol {protocol} golden length");

        let translator = translator_for(protocol, Stage::Play);
        let out = translator
            .translate_outbound(frame_of(id_779, &p))
            .unwrap()
            .unwrap();
        assert_eq!(out[0] as i32, id_target, "protocol {protocol} login id");
        assert_eq!(&out[1..], &expected[..], "protocol {protocol} login bytes");
    }
}

#[test]
fn serverbound_upgrades_and_drops_for_all_protocols() {
    for &protocol in LEGACY_PROTOCOLS {
        let translator = translator_for(protocol, Stage::Play);
        if (766..=772).contains(&protocol) {
            let id_legacy = id_of(
                protocol,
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
            let out = translator
                .translate_inbound(frame_of(id_legacy, &[0x03]))
                .unwrap()
                .unwrap();
            assert_eq!(&out[..], &frame_of(id_779, &[0x01, 0x03])[..], "protocol {protocol}");
        }
        if protocol <= 776 {
            let id_swing =
                id_of(protocol, Stage::Play, Direction::Serverbound, "minecraft:swing")
                    .unwrap();
            assert_eq!(translator.translate_inbound(frame_of(id_swing, b"")).unwrap(), None);
        }
    }
}

#[test]
fn drop_packets_by_name_and_missing_target_id() {
    let cfg = translator_for(767, Stage::Configuration);
    let id_commands_779 = protocol_id_of_packet(
        779,
        Stage::Configuration,
        Direction::Clientbound,
        "minecraft:commands",
    )
    .unwrap();
    assert_eq!(cfg.translate_outbound(frame_of(id_commands_779, b"x")).unwrap(), None);
    assert_eq!(cfg.context().stats.packets_dropped, 1);

    let play = translator_for(773, Stage::Play);
    let id_779 = protocol_id_of_packet(
        779,
        Stage::Play,
        Direction::Clientbound,
        "minecraft:swing_animation",
    )
    .unwrap();
    assert_eq!(play.translate_outbound(frame_of(id_779, b"x")).unwrap(), None);
    assert_eq!(play.context().stats.packets_rejected, 0);
}

// ── 775/776（26.1/26.2）light mask long[] 投影 ──

fn write_long_array_775(buf: &mut Vec<u8>, words: &[u64]) {
    write_varint(buf, words.len() as i32);
    for word in words {
        buf.extend_from_slice(&word.to_be_bytes());
    }
}

fn write_bit_set_bytes_779(buf: &mut Vec<u8>, bytes: &[u8]) {
    write_varint(buf, bytes.len() as i32);
    buf.extend_from_slice(bytes);
}

const SECTION_COUNT: usize = 24;
const SECTION_VOLUME: usize = 4096;
const HEIGHTMAP_NAMES: [&str; 6] = [
    "WORLD_SURFACE_WG",
    "WORLD_SURFACE",
    "OCEAN_FLOOR_WG",
    "OCEAN_FLOOR",
    "MOTION_BLOCKING",
    "MOTION_BLOCKING_NO_LEAVES",
];

/// 独立静态表查询：源 779 方块状态是否为流体（与 `qexed_play_world::registry::is_fluid_state` 一致）。
fn source_is_fluid(src: u32) -> bool {
    use qexed_translate::mappings_generated::id_to_identifier;
    let Some(name) = id_to_identifier(779, "blockstates", src as i32) else {
        return false;
    };
    let name = name.strip_prefix("minecraft:").unwrap_or(name);
    let (base, props) = name.split_once('[').unwrap_or((name, ""));
    matches!(
        base,
        "water" | "lava" | "bubble_column" | "kelp" | "kelp_plant" | "seagrass" | "tall_seagrass"
    ) || props.contains("waterlogged=true")
}
/// 独立静态表查询（直接读 `REGISTRY_TABLES` / `DIFF_ENTRIES`，不调用稠密映射缓存）。
fn static_block_id(p: i32, src: u32) -> u32 {
    use qexed_translate::mappings_generated::{diff_entry, identifier_to_id, id_to_identifier};
    if src == 0 {
        return 0;
    }
    let Some(name) = id_to_identifier(779, "blockstates", src as i32) else {
        return 0;
    };
    let name = name.strip_prefix("minecraft:").unwrap_or(name);
    let mut bridged = name.to_string();
    let mut cursor = 778;
    while cursor > p {
        if let Some(next) = diff_entry(cursor, cursor - 1, "blockstates", &bridged) {
            bridged = next.to_string();
        } else if let Some((base, props)) = bridged.split_once('[') {
            if let Some(next) = diff_entry(cursor, cursor - 1, "blockstates", base) {
                bridged = format!("{next}{props}");
            }
        }
        cursor -= 1;
    }
    let canonical = match bridged.split_once('[') {
        Some((base, props)) => {
            let mut parts: Vec<&str> = props.trim_end_matches(']').split(',').collect();
            parts.sort_unstable();
            format!("{base}[{}]", parts.join(","))
        }
        None => bridged.clone(),
    };
    identifier_to_id(p, "blockstates", &canonical)
        .or_else(|| identifier_to_id(p, "blockstates", bridged.split('[').next().unwrap()))
        .unwrap_or(0) as u32
}

/// 独立静态表查询（直接读两份原始 registries.json 快照，不调用 diff 链 / 稠密映射缓存）。
fn static_biome_id(p: i32, src: u32) -> u32 {
    use std::collections::HashMap;
    use std::sync::OnceLock;
    static SOURCE_BIOMES: OnceLock<Vec<String>> = OnceLock::new();
    let src_names = SOURCE_BIOMES.get_or_init(|| {
        let doc: serde_json::Value = serde_json::from_str(include_str!(
            "../../qexed_configuration/data/779/registries.json"
        ))
        .unwrap();
        doc["registries"]["minecraft:worldgen/biome"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e[0].as_str().unwrap().to_string())
            .collect()
    });
    static TARGETS: OnceLock<HashMap<i32, HashMap<String, u32>>> = OnceLock::new();
    let targets = TARGETS.get_or_init(|| {
        let entries: [(i32, &str); 14] = [
            (764, include_str!("../data/764/registries.json")),
            (765, include_str!("../data/765/registries.json")),
            (766, include_str!("../data/766/registries.json")),
            (767, include_str!("../data/767/registries.json")),
            (768, include_str!("../data/768/registries.json")),
            (769, include_str!("../data/769/registries.json")),
            (770, include_str!("../data/770/registries.json")),
            (771, include_str!("../data/771/registries.json")),
            (772, include_str!("../data/772/registries.json")),
            (773, include_str!("../data/773/registries.json")),
            (774, include_str!("../data/774/registries.json")),
            (775, include_str!("../data/775/registries.json")),
            (776, include_str!("../data/776/registries.json")),
            (777, include_str!("../data/777/registries.json")),
        ];
        let mut all = HashMap::new();
        for (proto, json) in entries {
            let doc: serde_json::Value = serde_json::from_str(json).unwrap();
            let mut m = HashMap::new();
            for (id, e) in doc["registries"]["minecraft:worldgen/biome"]
                .as_array()
                .unwrap()
                .iter()
                .enumerate()
            {
                m.insert(e[0].as_str().unwrap().to_string(), id as u32);
            }
            all.insert(proto, m);
        }
        all
    });
    let map = &targets[&p];
    let fallback = map["minecraft:plains"];
    let key = &src_names[src as usize];
    map.get(key).copied().unwrap_or(fallback)
}

fn ceil_log2(value: usize) -> u32 {
    if value <= 1 {
        0
    } else {
        usize::BITS - (value - 1).leading_zeros()
    }
}

fn distinct_values(entries: &[u32]) -> Vec<u32> {
    let mut out = Vec::new();
    for &value in entries {
        if !out.contains(&value) {
            out.push(value);
        }
    }
    out
}

fn write_packed_longs(out: &mut Vec<u8>, entries: &[u32], bits: u32) {
    if bits == 0 {
        return;
    }
    let per_long = (64 / bits) as usize;
    let mask = (1u64 << bits) - 1;
    for start in (0..entries.len()).step_by(per_long) {
        let mut word = 0_u64;
        for k in 0..per_long {
            if let Some(&value) = entries.get(start + k) {
                word |= ((value as u64) & mask) << (k * bits as usize);
            }
        }
        out.extend_from_slice(&word.to_be_bytes());
    }
}

fn write_paletted_container(
    out: &mut Vec<u8>,
    entries: &[u32],
    bits: u8,
    global: bool,
    palette: &[u32],
    long_prefix: bool,
) {
    out.push(bits);
    if bits == 0 {
        write_varint(out, palette[0] as i32);
        if long_prefix {
            write_varint(out, 0);
        }
        return;
    }
    if !global {
        write_varint(out, palette.len() as i32);
        for &id in palette {
            write_varint(out, id as i32);
        }
    }
    let per_long = (64 / bits) as usize;
    let longs = (entries.len() + per_long - 1) / per_long;
    if long_prefix {
        write_varint(out, longs as i32);
    }
    let local: Vec<u32> = if global {
        entries.to_vec()
    } else {
        entries
            .iter()
            .map(|id| palette.iter().position(|&p| p == *id).unwrap() as u32)
            .collect()
    };
    write_packed_longs(out, &local, bits as u32);
}

fn source_block_layout(entries: &[u32]) -> (u8, bool, Vec<u32>) {
    let distinct = distinct_values(entries);
    match distinct.len() {
        0..=1 => (0, false, distinct),
        2..=16 => (4, false, distinct),
        17..=32 => (5, false, distinct),
        33..=64 => (6, false, distinct),
        65..=128 => (7, false, distinct),
        129..=256 => (8, false, distinct),
        _ => (16, true, entries.to_vec()),
    }
}

fn source_biome_layout(entries: &[u32]) -> (u8, bool, Vec<u32>) {
    let distinct = distinct_values(entries);
    let bits = ceil_log2(distinct.len()) as u8;
    if bits == 0 {
        (0, false, distinct)
    } else if bits <= 3 {
        (bits, false, distinct)
    } else {
        (7, true, entries.to_vec())
    }
}

fn target_block_layout(entries: &[u32], p: i32) -> (u8, bool, Vec<u32>) {
    let distinct = distinct_values(entries);
    match distinct.len() {
        0..=1 => (0, false, distinct),
        2..=16 => (4, false, distinct),
        17..=256 => (ceil_log2(distinct.len()) as u8, false, distinct),
        _ => (if p <= 776 { 15 } else { 16 }, true, entries.to_vec()),
    }
}

fn target_biome_layout(entries: &[u32], p: i32) -> (u8, bool, Vec<u32>) {
    let distinct = distinct_values(entries);
    let bits = ceil_log2(distinct.len()) as u8;
    if bits <= 3 {
        (bits, false, distinct)
    } else {
        (if p <= 768 { 6 } else { 7 }, true, entries.to_vec())
    }
}

struct ChunkFixture {
    sections: Vec<(Vec<u32>, Vec<u32>)>,
    heightmaps: Vec<(i32, Vec<i64>)>,
    block_entities: Vec<(u8, i16, i32, Option<Vec<u8>>)>,
    masks: [(u64, Vec<u8>); 4],
    tail: Vec<u8>,
}

impl ChunkFixture {
    fn empty() -> Self {
        Self {
            sections: (0..SECTION_COUNT)
                .map(|_| (vec![0; SECTION_VOLUME], vec![42; SECTION_VOLUME]))
                .collect(),
            heightmaps: vec![(1, vec![0x0102_0304_0506_0708, 0x1112_1314_1516_1718])],
            block_entities: Vec::new(),
            masks: std::array::from_fn(|_| (0, Vec::new())),
            tail: Vec::new(),
        }
    }

    fn with_light(
        mut self,
        masks: [(u64, Vec<u8>); 4],
        tail: Vec<u8>,
    ) -> Self {
        self.masks = masks;
        self.tail = tail;
        self
    }

    /// 仅编码 x/z + heightmaps + sections + blockEntities（不含光照掩码与尾段）。
    fn encode_content(&self, target: Option<i32>) -> Vec<u8> {
        let long_prefix = target.is_some_and(|p| p <= 769);
        let nbt_heightmaps = target.is_some_and(|p| p <= 769);
        let fluid_count = target.is_none() || target.is_some_and(|p| p >= 775);
        let map_block = |id: u32| target.map_or(id, |p| static_block_id(p, id));

        let mut out = Vec::new();
        out.extend_from_slice(&1_i32.to_be_bytes()); // x
        out.extend_from_slice(&(-2_i32).to_be_bytes()); // z

        if nbt_heightmaps {
            out.push(0x0a); // 匿名根 compound
            for (ordinal, longs) in &self.heightmaps {
                let name = HEIGHTMAP_NAMES[*ordinal as usize];
                out.extend_from_slice(&[0x0c]); // TAG_LongArray
                out.extend_from_slice(&(name.len() as u16).to_be_bytes());
                out.extend_from_slice(name.as_bytes());
                out.extend_from_slice(&(longs.len() as i32).to_be_bytes());
                for &word in longs {
                    out.extend_from_slice(&word.to_be_bytes());
                }
            }
            out.push(0x00);
        } else {
            write_varint(&mut out, self.heightmaps.len() as i32);
            for (ordinal, longs) in &self.heightmaps {
                write_varint(&mut out, *ordinal);
                write_varint(&mut out, longs.len() as i32);
                for &word in longs {
                    out.extend_from_slice(&word.to_be_bytes());
                }
            }
        }

        let mut sections_out = Vec::new();
        for (src_blocks, src_biomes) in &self.sections {
            let blocks: Vec<u32> = src_blocks.iter().copied().map(&map_block).collect();
            // 目标 764..=777 生物群系容器为 4×4×4=64 项，由源 779 的 16×16×16 quart 降采样。
            let biomes: Vec<u32> = match target {
                None => src_biomes.clone(),
                Some(_) => (0..64)
                    .map(|i| {
                        let y = i / 16;
                        let z = (i % 16) / 4;
                        let x = i % 4;
                        let src_idx = (y * 4) * 256 + (z * 4) * 16 + x * 4;
                        static_biome_id(target.unwrap(), src_biomes[src_idx])
                    })
                    .collect(),
            };
            let non_air = blocks.iter().filter(|&&id| id != 0).count() as u16;
            let fluid = src_blocks
                .iter()
                .filter(|&&id| source_is_fluid(id))
                .count() as u16;
            sections_out.extend_from_slice(&non_air.to_be_bytes());
            if fluid_count {
                sections_out.extend_from_slice(&fluid.to_be_bytes());
            }
            let (bbits, bglobal, bp) = match target {
                None => source_block_layout(src_blocks),
                Some(p) => target_block_layout(&blocks, p),
            };
            write_paletted_container(
                &mut sections_out,
                if target.is_none() { src_blocks } else { &blocks },
                bbits,
                bglobal,
                &bp,
                long_prefix,
            );
            let (nbits, nglobal, np) = match target {
                None => source_biome_layout(src_biomes),
                Some(p) => target_biome_layout(&biomes, p),
            };
            write_paletted_container(
                &mut sections_out,
                if target.is_none() { src_biomes } else { &biomes },
                nbits,
                nglobal,
                &np,
                long_prefix,
            );
        }
        write_varint(&mut out, sections_out.len() as i32);
        out.extend_from_slice(&sections_out);

        write_varint(&mut out, self.block_entities.len() as i32);
        for (packed_xz, y, kind, nbt) in &self.block_entities {
            out.push(*packed_xz);
            out.extend_from_slice(&y.to_be_bytes());
            write_varint(&mut out, *kind);
            if let Some(nbt) = nbt {
                out.extend_from_slice(nbt);
            } else {
                out.push(0x00);
            }
        }
        out
    }

    /// `target = None` 编码 779 权威帧；`target = Some(p)` 按独立期望布局编码目标帧。
    fn encode(&self, target: Option<i32>) -> Vec<u8> {
        let long_array_masks = target.is_some_and(|p| p <= 776);
        let mut out = self.encode_content(target);
        for (_, bytes) in &self.masks {
            if long_array_masks {
                let mut words = Vec::new();
                for chunk in bytes.chunks(8) {
                    let mut raw = [0_u8; 8];
                    raw[..chunk.len()].copy_from_slice(chunk);
                    words.push(u64::from_le_bytes(raw));
                }
                while words.last() == Some(&0) {
                    words.pop();
                }
                write_varint(&mut out, words.len() as i32);
                for word in words {
                    out.extend_from_slice(&word.to_be_bytes());
                }
            } else {
                write_varint(&mut out, bytes.len() as i32);
                out.extend_from_slice(bytes);
            }
        }
        out.extend_from_slice(&self.tail);
        out
    }
}

/// `0x0a` 根 compound，字段 `id: "test"`，以 `0x00` 结束。
fn sample_block_entity_nbt() -> Vec<u8> {
    vec![
        0x0a, 0x08, 0x00, 0x02, b'i', b'd', 0x00, 0x04, b't', b'e', b's', b't', 0x00,
    ]
}

fn light_tail(sky_updates: &[&[u8]], block_updates: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    write_varint(&mut out, sky_updates.len() as i32);
    for bytes in sky_updates {
        write_varint(&mut out, bytes.len() as i32);
        out.extend_from_slice(bytes);
    }
    write_varint(&mut out, block_updates.len() as i32);
    for bytes in block_updates {
        write_varint(&mut out, bytes.len() as i32);
        out.extend_from_slice(bytes);
    }
    out
}

/// 构造覆盖 24 section 的复杂区块：SINGLE / LINEAR / HASHMAP / GLOBAL 调色板、
/// 流体计数、779 独有生物群系 fallback、779 独有方块状态重映射、方块实体与 NBT 高度图。
fn rich_chunk_fixture() -> ChunkFixture {
    let mut fixture = ChunkFixture::empty();
    // section 0：全空气 + 全 plains（SINGLE / SINGLE）
    // section 1：3 种方块（air / stone / water[level=0]）+ 3 种生物群系（LINEAR / LINEAR）
    fixture.sections[1].0 = (0..SECTION_VOLUME).map(|i| [0_u32, 1, 89][i % 3]).collect();
    fixture.sections[1].1 = (0..SECTION_VOLUME).map(|i| [42_u32, 0, 1][i % 3]).collect();
    // section 2：17 种方块（HASHMAP 5 bits）+ 8 种生物群系（3 bits）
    fixture.sections[2].0 = (0..SECTION_VOLUME)
        .map(|i| ((i % 17) + 1) as u32)
        .collect();
    fixture.sections[2].1 = (0..SECTION_VOLUME)
        .map(|i| if i % 17 == 0 { 42 } else { (i % 8) as u32 })
        .collect();
    // section 3：300 种方块（GLOBAL 16 bits）+ 10 种生物群系（GLOBAL 7 bits）
    fixture.sections[3].0 = (0..SECTION_VOLUME)
        .map(|i| ((i % 300) + 1) as u32)
        .collect();
    fixture.sections[3].1 = (0..SECTION_VOLUME)
        .map(|i| if i % 11 == 0 { 42 } else { (i % 10) as u32 })
        .collect();
    // section 4：ice_caves(27) 与 firefly_bush(37839) 的确定性 fallback
    fixture.sections[4].0 = (0..SECTION_VOLUME)
        .map(|i| if i % 2 == 0 { 37839 } else { 89 })
        .collect();
    fixture.sections[4].1 = (0..SECTION_VOLUME)
        .map(|i| if i % 2 == 0 { 27 } else { 42 })
        .collect();
    fixture.heightmaps = vec![
        (1, vec![0x0102_0304_0506_0708, 0x1112_1314_1516_1718]),
        (4, vec![0x2223_2425_2627_2829]),
        (5, vec![]),
    ];
    fixture.block_entities = vec![
        (0x12, 0x0040, 5, Some(sample_block_entity_nbt())),
        (0x34, -1, 2, None),
    ];
    fixture.tail = light_tail(&[], &[]);
    fixture
}

fn assert_payload_eq(actual: &[u8], expected: &[u8], label: &str) {
    if actual == expected {
        return;
    }
    let len = actual.len().min(expected.len());
    let first = (0..len).find(|&i| actual[i] != expected[i]).unwrap_or(len);
    let lo = first.saturating_sub(8);
    let hi_a = (first + 16).min(actual.len());
    let hi_e = (first + 16).min(expected.len());
    panic!(
        "{label}: len actual={} expected={} first_diff={first}\n  actual[{}..{}]={:02x?}\n  expect[{}..{}]={:02x?}",
        actual.len(), expected.len(), lo, hi_a, &actual[lo..hi_a], lo, hi_e, &expected[lo..hi_e]
    );
}

#[test]
fn level_chunk_with_light_projects_full_content_for_all_legacy_protocols() {
    let id_779 = protocol_id_of_packet(
        779,
        Stage::Play,
        Direction::Clientbound,
        "minecraft:level_chunk_with_light",
    )
    .unwrap();
    let fixture = rich_chunk_fixture();
    let payload = fixture.encode(None);

    for &protocol in LEGACY_PROTOCOLS {
        let id_target = id_of(
            protocol,
            Stage::Play,
            Direction::Clientbound,
            "minecraft:level_chunk_with_light",
        )
        .unwrap();
        let translator = translator_for(protocol, Stage::Play);
        let translated = translator.translate_outbound(frame_of(id_779, &payload));
        if let Err(e) = &translated {
            panic!("protocol {protocol} chunk translate error: {e}");
        }
        let out = translated.unwrap().unwrap_or_else(|| panic!("protocol {protocol} chunk packet must not be dropped"));
        assert_eq!(out[0] as i32, id_target, "protocol {protocol} chunk id");
        assert_payload_eq(&out[1..], &fixture.encode(Some(protocol))[..], &format!("protocol {protocol} chunk bytes"));
    }
}

#[test]
fn level_chunk_with_light_light_masks_project_to_long_arrays_for_26_1_and_26_2() {
    let id_779 = protocol_id_of_packet(
        779,
        Stage::Play,
        Direction::Clientbound,
        "minecraft:level_chunk_with_light",
    )
    .unwrap();
    let fixture = ChunkFixture::empty().with_light(
        [
            (0, vec![0xff, 0xff, 0xff]),
            (0, vec![]),
            (0, vec![0x01]),
            (0, vec![0xff, 0xff, 0x00]),
        ],
        light_tail(&[&[1, 2, 3]], &[&[4, 5], &[]]),
    );
    let payload = fixture.encode(None);

    // 独立期望：BitSet.valueOf(byte[]) 的 long word 去掉尾部零 word 后按 writeLongArray 大端写出。
    let mut expected_775 = fixture.encode_content(Some(775));
    write_long_array_775(&mut expected_775, &[0x00ff_ffff]);
    write_long_array_775(&mut expected_775, &[]);
    write_long_array_775(&mut expected_775, &[1]);
    write_long_array_775(&mut expected_775, &[0xffff]);
    expected_775.extend_from_slice(&light_tail(&[&[1, 2, 3]], &[&[4, 5], &[]]));
    assert_eq!(expected_775, fixture.encode(Some(775)));

    for &protocol in LEGACY_PROTOCOLS.iter().filter(|&&p| p <= 776) {
        let translator = translator_for(protocol, Stage::Play);
        let out = translator
            .translate_outbound(frame_of(id_779, &payload))
            .unwrap()
            .unwrap();
        assert_eq!(
            &out[1..],
            &fixture.encode(Some(protocol))[..],
            "protocol {protocol} chunk masks and content"
        );
    }
}

#[test]
fn level_chunk_with_light_multiword_mask_projection_and_777_passthrough() {
    let id_779 = protocol_id_of_packet(
        779,
        Stage::Play,
        Direction::Clientbound,
        "minecraft:level_chunk_with_light",
    )
    .unwrap();
    let sky = [0x00_u8, 0, 0, 0, 0, 0, 0, 0x80, 0x01]; // 2 个非零 long word
    let fixture = ChunkFixture::empty().with_light(
        [(0, sky.to_vec()), (0, vec![]), (0, vec![]), (0, vec![])],
        light_tail(&[], &[]),
    );
    let payload = fixture.encode(None);

    // 775/776 的光照掩码为 long[]；同时区块内容按目标协议布局投影。
    for &protocol in &[775, 776] {
        let translator = translator_for(protocol, Stage::Play);
        let out = translator
            .translate_outbound(frame_of(id_779, &payload))
            .unwrap()
            .unwrap();
        let mut expected = fixture.encode_content(Some(protocol));
        write_long_array_775(&mut expected, &[0x8000_0000_0000_0000, 1]);
        write_long_array_775(&mut expected, &[]);
        write_long_array_775(&mut expected, &[]);
        write_long_array_775(&mut expected, &[]);
        expected.extend_from_slice(&light_tail(&[], &[]));
        assert_eq!(&out[1..], &expected[..], "protocol {protocol} multiword mask");
    }

    // 777（26.3）仅区块内容与 ID 投影（fluidCount 与 ≤776 Global 位宽差异），掩码维持 byte-array。
    let translator = translator_for(777, Stage::Play);
    let out = translator
        .translate_outbound(frame_of(id_779, &payload))
        .unwrap()
        .unwrap();
    assert_eq!(
        &out[1..],
        &fixture.encode(Some(777))[..],
        "777 chunk content projection"
    );
}

#[test]
fn block_update_projects_state_id_for_all_legacy_protocols() {
    let id_779 = protocol_id_of_packet(
        779, Stage::Play, Direction::Clientbound, "minecraft:block_update",
    )
    .unwrap();
    let packed = 0x0003_0005_0007_i64;
    for src in [0_u32, 1, 89, 37839] {
        let mut payload = Vec::new();
        payload.extend_from_slice(&packed.to_be_bytes());
        write_varint(&mut payload, src as i32);
        for &protocol in LEGACY_PROTOCOLS {
            let out = translator_for(protocol, Stage::Play)
                .translate_outbound(frame_of(id_779, &payload))
                .unwrap()
                .unwrap();
            let mut expected = Vec::new();
            expected.extend_from_slice(&packed.to_be_bytes());
            write_varint(&mut expected, static_block_id(protocol, src) as i32);
            assert_eq!(
                out[0] as i32,
                id_of(protocol, Stage::Play, Direction::Clientbound, "minecraft:block_update").unwrap()
            );
            assert_eq!(&out[1..], &expected[..], "protocol {protocol} block_update src={src}");
        }
    }
}

#[test]
fn set_time_and_default_spawn_position_project_for_legacy_protocols() {
    let time_id = protocol_id_of_packet(779, Stage::Play, Direction::Clientbound, "minecraft:set_time").unwrap();
    let mut time_payload = Vec::new();
    time_payload.extend_from_slice(&123_456_i64.to_be_bytes());
    write_varint(&mut time_payload, 1); // clockUpdates
    write_varint(&mut time_payload, 0); // clock id
    let mut varlong = 987_654_u64;
    loop {
        let mut byte = (varlong & 0x7f) as u8;
        varlong >>= 7;
        if varlong != 0 {
            byte |= 0x80;
        }
        time_payload.push(byte);
        if varlong == 0 {
            break;
        }
    }
    time_payload.extend_from_slice(&0.5_f32.to_be_bytes());
    time_payload.extend_from_slice(&1.0_f32.to_be_bytes());

    let spawn_id = protocol_id_of_packet(
        779, Stage::Play, Direction::Clientbound, "minecraft:set_default_spawn_position",
    )
    .unwrap();
    let mut spawn_payload = Vec::new();
    write_string(&mut spawn_payload, "minecraft:overworld");
    spawn_payload.extend_from_slice(&0x0001_0002_0003_i64.to_be_bytes());
    spawn_payload.extend_from_slice(&90.0_f32.to_be_bytes());
    spawn_payload.extend_from_slice(&(-15.0_f32).to_be_bytes());

    for &protocol in LEGACY_PROTOCOLS {
        let out = translator_for(protocol, Stage::Play)
            .translate_outbound(frame_of(time_id, &time_payload))
            .unwrap()
            .unwrap();
        assert_eq!(
            out[0] as i32,
            id_of(protocol, Stage::Play, Direction::Clientbound, "minecraft:set_time").unwrap()
        );
        let expected = if protocol <= 774 {
            let mut e = Vec::new();
            e.extend_from_slice(&123_456_i64.to_be_bytes());
            e.extend_from_slice(&987_654_i64.to_be_bytes());
            if protocol >= 768 {
                e.push(1); // tickDayTime
            }
            e
        } else {
            time_payload.clone()
        };
        assert_eq!(&out[1..], &expected[..], "protocol {protocol} set_time");

        let out = translator_for(protocol, Stage::Play)
            .translate_outbound(frame_of(spawn_id, &spawn_payload))
            .unwrap()
            .unwrap();
        assert_eq!(
            out[0] as i32,
            id_of(protocol, Stage::Play, Direction::Clientbound, "minecraft:set_default_spawn_position").unwrap()
        );
        let expected = if protocol <= 774 {
            let mut e = Vec::new();
            e.extend_from_slice(&0x0001_0002_0003_i64.to_be_bytes());
            e.extend_from_slice(&90.0_f32.to_be_bytes());
            e
        } else {
            spawn_payload.clone()
        };
        assert_eq!(&out[1..], &expected[..], "protocol {protocol} set_default_spawn_position");
    }
}

fn static_item_id(p: i32, src: u32) -> u32 {
    use qexed_translate::mappings_generated::{diff_entry, identifier_to_id, id_to_identifier};
    let Some(name) = id_to_identifier(779, "items", src as i32) else {
        return 0;
    };
    let name = name.strip_prefix("minecraft:").unwrap_or(name);
    let mut current = name.to_string();
    let mut cursor = 778;
    while cursor > p {
        if let Some(next) = diff_entry(cursor, cursor - 1, "items", &current) {
            current = next.to_string();
        }
        cursor -= 1;
    }
    identifier_to_id(p, "items", &current).unwrap_or(0).max(0) as u32
}

fn write_item_stack_779(buf: &mut Vec<u8>, stack: Option<(u32, u8)>) {
    match stack {
        None => write_varint(buf, 0),
        Some((item, count)) => {
            write_varint(buf, count as i32);
            write_varint(buf, item as i32);
            write_varint(buf, 0);
            write_varint(buf, 0);
        }
    }
}

fn write_item_stack_target(buf: &mut Vec<u8>, stack: Option<(u32, u8)>, p: i32) {
    match stack {
        None => {
            if p <= 765 {
                buf.push(0);
            } else {
                write_varint(buf, 0);
            }
        }
        Some((item, count)) => {
            let id = static_item_id(p, item);
            if p <= 765 {
                buf.push(1);
                write_varint(buf, id as i32);
                buf.push(count);
                buf.push(0); // TAG_End
            } else {
                write_varint(buf, count as i32);
                write_varint(buf, id as i32);
                write_varint(buf, 0);
                write_varint(buf, 0);
            }
        }
    }
}

#[test]
fn container_packets_and_cursor_item_project_item_ids_for_all_protocols() {
    let stacks: [Option<(u32, u8)>; 2] = [Some((1, 16)), None];
    let carried = Some((2_u32, 5_u8));

    let mut content = Vec::new();
    write_varint(&mut content, 3); // containerId
    write_varint(&mut content, 7); // stateId
    write_varint(&mut content, stacks.len() as i32);
    for stack in stacks {
        write_item_stack_779(&mut content, stack);
    }
    write_item_stack_779(&mut content, carried);

    let mut slot = Vec::new();
    write_varint(&mut slot, 4); // containerId
    write_varint(&mut slot, 9); // stateId
    slot.extend_from_slice(&12_i16.to_be_bytes());
    write_item_stack_779(&mut slot, carried);

    let mut cursor = Vec::new();
    write_item_stack_779(&mut cursor, Some((1685, 1)));

    for &protocol in LEGACY_PROTOCOLS {
        let old_item = protocol <= 765;
        let mut expected_content = Vec::new();
        if old_item {
            expected_content.push(3);
        } else {
            write_varint(&mut expected_content, 3);
        }
        write_varint(&mut expected_content, 7);
        write_varint(&mut expected_content, stacks.len() as i32);
        for stack in stacks {
            write_item_stack_target(&mut expected_content, stack, protocol);
        }
        write_item_stack_target(&mut expected_content, carried, protocol);

        let mut expected_slot = Vec::new();
        if old_item {
            expected_slot.push(4);
        } else {
            write_varint(&mut expected_slot, 4);
        }
        write_varint(&mut expected_slot, 9);
        expected_slot.extend_from_slice(&12_i16.to_be_bytes());
        write_item_stack_target(&mut expected_slot, carried, protocol);

        for (name, payload, expected) in [
            ("minecraft:container_set_content", &content, &expected_content),
            ("minecraft:container_set_slot", &slot, &expected_slot),
        ] {
            let id_779 = protocol_id_of_packet(779, Stage::Play, Direction::Clientbound, name).unwrap();
            let out = translator_for(protocol, Stage::Play)
                .translate_outbound(frame_of(id_779, payload))
                .unwrap_or_else(|e| panic!("protocol {protocol} {name} translate error: {e}"))
                .unwrap();
            assert_eq!(out[0] as i32, id_of(protocol, Stage::Play, Direction::Clientbound, name).unwrap());
            assert_eq!(&out[1..], &expected[..], "protocol {protocol} {name}");
        }

        let cursor_name = "minecraft:set_cursor_item";
        let id_779 = protocol_id_of_packet(779, Stage::Play, Direction::Clientbound, cursor_name).unwrap();
        let out = translator_for(protocol, Stage::Play)
            .translate_outbound(frame_of(id_779, &cursor))
            .unwrap();
        if protocol <= 767 {
            assert!(out.is_none(), "protocol {protocol} must drop {cursor_name}");
        } else {
            let out = out.unwrap();
            assert_eq!(out[0] as i32, id_of(protocol, Stage::Play, Direction::Clientbound, cursor_name).unwrap());
            let mut expected_cursor = Vec::new();
            write_item_stack_target(&mut expected_cursor, Some((1685, 1)), protocol);
            assert_eq!(&out[1..], &expected_cursor[..], "protocol {protocol} {cursor_name}");
        }
    }
}

/// Probe6 `stack_all`：779 `minecraft:paper` ×1，带 custom_data=0 + item_name=9 + lore=11。
fn probe6_named_menu_paper_779() -> Vec<u8> {
    hex_bytes(
        "0191090300000a08000f71657865645f6d656e755f6974656d000f6d696e6563726166743a7061706572000908000548656c6c6f0b010800024c31",
    )
}

fn write_item_stack_779_patched(
    buf: &mut Vec<u8>,
    item: u32,
    count: u8,
    added: &[(i32, &[u8])],
    removed: &[i32],
) {
    write_varint(buf, count as i32);
    write_varint(buf, item as i32);
    write_varint(buf, added.len() as i32);
    write_varint(buf, removed.len() as i32);
    for (id, payload) in added {
        write_varint(buf, *id);
        buf.extend_from_slice(payload);
    }
    for id in removed {
        write_varint(buf, *id);
    }
}

fn static_component_id(p: i32, src: i32) -> Option<i32> {
    use qexed_translate::mappings_generated::{identifier_to_id, id_to_identifier};
    let ident = id_to_identifier(779, "data_component_type", src)?;
    identifier_to_id(p, "data_component_type", ident)
}

#[test]
fn container_set_content_with_menu_item_components_projects_for_all_protocols() {
    let named = probe6_named_menu_paper_779();
    let mut content = Vec::new();
    write_varint(&mut content, 2); // window_id
    write_varint(&mut content, 0); // state_id
    write_varint(&mut content, 2); // slots
    content.extend_from_slice(&named); // slot 0: 带组件补丁的菜单纸张
    write_varint(&mut content, 0); // slot 1: 空栈
    write_varint(&mut content, 0); // carried: 空栈

    let custom_data = &named[6..43]; // 0a 08 00 0f ... 00 0f ... 00
    let item_name = &named[44..52]; // 08 00 05 "Hello"
    let lore = &named[53..59]; // 01 08 00 02 "L1"
    assert_eq!(custom_data[0], 0x0a);
    assert_eq!(item_name[0], 0x08);
    assert_eq!(lore[0], 0x01);

    for &protocol in LEGACY_PROTOCOLS {
        let mut expected = Vec::new();
        if protocol <= 765 {
            expected.push(2);
        } else {
            write_varint(&mut expected, 2);
        }
        write_varint(&mut expected, 0);
        write_varint(&mut expected, 2);

        if protocol <= 765 {
            expected.push(1);
            write_varint(&mut expected, static_item_id(protocol, 1169) as i32);
            expected.push(1);
            expected.push(0); // TAG_End，组件补丁被丢弃
        } else {
            assert_eq!(static_component_id(protocol, 0), Some(0));
            if protocol == 775 || protocol == 777 {
                // 775/777 与 779 组件 ID 一致（Probe6/Probe7）
                assert_eq!(static_component_id(protocol, 6), Some(6));
                assert_eq!(static_component_id(protocol, 9), Some(9));
                assert_eq!(static_component_id(protocol, 11), Some(11));
            }
            expected.push(1); // count
            write_varint(&mut expected, static_item_id(protocol, 1169) as i32);
            write_varint(&mut expected, 3); // added_count
            write_varint(&mut expected, 0); // removed_count
            for (id, payload) in [(0, custom_data), (9, item_name), (11, lore)] {
                let mapped_id = static_component_id(protocol, id).unwrap_or_else(|| {
                    panic!("protocol {protocol} 缺少组件 {id} 的映射")
                });
                write_varint(&mut expected, mapped_id);
                expected.extend_from_slice(payload);
            }
        }
        expected.push(0); // slot 1
        expected.push(0); // carried

        let name = "minecraft:container_set_content";
        let id_779 = protocol_id_of_packet(779, Stage::Play, Direction::Clientbound, name).unwrap();
        let out = translator_for(protocol, Stage::Play)
            .translate_outbound(frame_of(id_779, &content))
            .unwrap_or_else(|e| panic!("protocol {protocol} {name} translate error: {e}"))
            .unwrap();
        assert_eq!(
            out[0] as i32,
            id_of(protocol, Stage::Play, Direction::Clientbound, name).unwrap()
        );
        assert_eq!(&out[1..], &expected[..], "protocol {protocol} {name}");
    }
}

#[test]
fn container_slot_and_cursor_item_project_component_patches_and_removed_ids() {
    let item_name = hex_bytes("08000548656c6c6f");
    let mut stack = Vec::new();
    write_item_stack_779_patched(&mut stack, 1169, 1, &[(9, &item_name)], &[6, 9]);

    let mut slot = Vec::new();
    write_varint(&mut slot, 2);
    write_varint(&mut slot, 0);
    slot.extend_from_slice(&10_i16.to_be_bytes());
    slot.extend_from_slice(&stack);

    for &protocol in LEGACY_PROTOCOLS {
        let mut expected_stack = Vec::new();
        if protocol <= 765 {
            expected_stack.push(1);
            write_varint(&mut expected_stack, static_item_id(protocol, 1169) as i32);
            expected_stack.push(1);
            expected_stack.push(0);
        } else {
            expected_stack.push(1);
            write_varint(&mut expected_stack, static_item_id(protocol, 1169) as i32);
            write_varint(&mut expected_stack, 1); // added
            write_varint(&mut expected_stack, 2); // removed
            write_varint(&mut expected_stack, static_component_id(protocol, 9).unwrap());
            expected_stack.extend_from_slice(&item_name);
            write_varint(&mut expected_stack, static_component_id(protocol, 6).unwrap());
            write_varint(&mut expected_stack, static_component_id(protocol, 9).unwrap());
        }

        let cursor_name = "minecraft:set_cursor_item";
        let id_779 =
            protocol_id_of_packet(779, Stage::Play, Direction::Clientbound, cursor_name).unwrap();
        let out = translator_for(protocol, Stage::Play)
            .translate_outbound(frame_of(id_779, &stack))
            .unwrap();
        if protocol <= 767 {
            assert!(out.is_none(), "protocol {protocol} must drop {cursor_name}");
        } else {
            let out = out.unwrap();
            assert_eq!(
                out[0] as i32,
                id_of(protocol, Stage::Play, Direction::Clientbound, cursor_name).unwrap()
            );
            assert_eq!(&out[1..], &expected_stack[..], "protocol {protocol} {cursor_name}");
        }

        let slot_name = "minecraft:container_set_slot";
        let id_779 =
            protocol_id_of_packet(779, Stage::Play, Direction::Clientbound, slot_name).unwrap();
        let out = translator_for(protocol, Stage::Play)
            .translate_outbound(frame_of(id_779, &slot))
            .unwrap_or_else(|e| panic!("protocol {protocol} {slot_name} translate error: {e}"))
            .unwrap();
        assert_eq!(
            out[0] as i32,
            id_of(protocol, Stage::Play, Direction::Clientbound, slot_name).unwrap()
        );
        let mut expected_slot = Vec::new();
        if protocol <= 765 {
            expected_slot.push(2);
        } else {
            write_varint(&mut expected_slot, 2);
        }
        write_varint(&mut expected_slot, 0);
        expected_slot.extend_from_slice(&10_i16.to_be_bytes());
        expected_slot.extend_from_slice(&expected_stack);
        assert_eq!(&out[1..], &expected_slot[..], "protocol {protocol} {slot_name}");
    }
}

#[test]
fn unsupported_779_component_type_reports_explicit_error() {
    let mut stack = Vec::new();
    write_item_stack_779_patched(&mut stack, 1169, 1, &[(99, &[0x00])], &[]);
    let name = "minecraft:set_cursor_item";
    let id_779 = protocol_id_of_packet(779, Stage::Play, Direction::Clientbound, name).unwrap();
    let err = translator_for(777, Stage::Play)
        .translate_outbound(frame_of(id_779, &stack))
        .unwrap_err();
    assert!(
        err.to_string().contains("不支持的 779 数据组件类型: 99"),
        "unexpected error: {err}"
    );
}

#[test]
fn respawn_and_chat_component_project_for_legacy_protocols() {
    let mut respawn = Vec::new();
    write_varint(&mut respawn, 0); // dimension type
    write_string(&mut respawn, "minecraft:overworld");
    write_varint(&mut respawn, 1); // gameType
    write_varint(&mut respawn, 0); // previousGameType = empty
    respawn.push(0); // isFlat
    respawn.push(1); // hasLastDeath
    write_string(&mut respawn, "minecraft:overworld");
    respawn.extend_from_slice(&42_i64.to_be_bytes());
    write_varint(&mut respawn, 10); // portalCooldown
    write_varint(&mut respawn, -64); // seaLevel
    respawn.push(3); // dataToKeep

    let mut chat = Vec::new();
    chat.extend_from_slice(&[0x08, 0x00, 0x05]); // TAG_String(u16 BE len)
    chat.extend_from_slice(b"hello");
    chat.push(1); // overlay

    let mut kill = vec![0x07]; // playerId VarInt
    kill.extend_from_slice(&chat);

    for &protocol in LEGACY_PROTOCOLS {
        let mut expected = Vec::new();
        if protocol <= 765 {
            let doc: serde_json::Value = serde_json::from_str(match protocol {
                764 => include_str!("../data/764/registries.json"),
                _ => include_str!("../data/765/registries.json"),
            })
            .unwrap();
            let name = doc["registries"]["minecraft:dimension_type"][0][0].as_str().unwrap();
            write_string(&mut expected, name);
        } else {
            write_varint(&mut expected, 0);
        }
        write_string(&mut expected, "minecraft:overworld");
        expected.extend_from_slice(&0_i64.to_be_bytes()); // seed
        if protocol <= 774 {
            expected.push(1);
            expected.push(0xff);
        } else {
            write_varint(&mut expected, 1);
            write_varint(&mut expected, 0);
        }
        expected.extend_from_slice(&[0, 0, 1]); // isDebug, isFlat, hasLastDeath
        write_string(&mut expected, "minecraft:overworld");
        expected.extend_from_slice(&42_i64.to_be_bytes());
        write_varint(&mut expected, 10);
        if protocol >= 768 {
            write_varint(&mut expected, -64);
        }
        expected.push(3);

        let id_779 = protocol_id_of_packet(779, Stage::Play, Direction::Clientbound, "minecraft:respawn").unwrap();
        let out = translator_for(protocol, Stage::Play)
            .translate_outbound(frame_of(id_779, &respawn))
            .unwrap()
            .unwrap();
        assert_eq!(out[0] as i32, id_of(protocol, Stage::Play, Direction::Clientbound, "minecraft:respawn").unwrap());
        assert_eq!(&out[1..], &expected[..], "protocol {protocol} respawn");

        for (name, payload, prefix_len) in [
            ("minecraft:system_chat", &chat, 0_usize),
            ("minecraft:player_combat_kill", &kill, 1_usize),
        ] {
            let id_779 = protocol_id_of_packet(779, Stage::Play, Direction::Clientbound, name).unwrap();
            let out = translator_for(protocol, Stage::Play)
                .translate_outbound(frame_of(id_779, payload))
                .unwrap_or_else(|e| panic!("protocol {protocol} {name} translate error: {e}"))
                .unwrap();
            assert_eq!(out[0] as i32, id_of(protocol, Stage::Play, Direction::Clientbound, name).unwrap());
            let expected_msg = if protocol == 764 {
                let mut e = payload[..prefix_len].to_vec();
                write_string(&mut e, "{\"text\":\"hello\"}");
                e.push(1);
                e
            } else {
                payload.clone()
            };
            assert_eq!(&out[1..], &expected_msg[..], "protocol {protocol} {name}");
        }
    }
}

#[test]
fn light_update_masks_project_for_26_1_and_passthrough_for_777() {
    let id_779 = protocol_id_of_packet(
        779,
        Stage::Play,
        Direction::Clientbound,
        "minecraft:light_update",
    )
    .unwrap();
    let mut prefix = Vec::new();
    write_varint(&mut prefix, 3); // chunkX
    write_varint(&mut prefix, -5); // chunkZ
    let sky = [0xff_u8, 0xff, 0xff];
    let mut tail = Vec::new();
    write_varint(&mut tail, 1);
    write_bit_set_bytes_779(&mut tail, &[9, 8]);
    write_varint(&mut tail, 0);

    let mut payload = prefix.clone();
    write_bit_set_bytes_779(&mut payload, &sky);
    write_bit_set_bytes_779(&mut payload, &[]);
    write_bit_set_bytes_779(&mut payload, &[]);
    write_bit_set_bytes_779(&mut payload, &sky);
    payload.extend_from_slice(&tail);

    let mut expected = prefix;
    write_long_array_775(&mut expected, &[0x00ff_ffff]);
    write_long_array_775(&mut expected, &[]);
    write_long_array_775(&mut expected, &[]);
    write_long_array_775(&mut expected, &[0x00ff_ffff]);
    expected.extend_from_slice(&tail);

    for &protocol in &[775, 776] {
        let translator = translator_for(protocol, Stage::Play);
        let out = translator
            .translate_outbound(frame_of(id_779, &payload))
            .unwrap()
            .unwrap();
        assert_eq!(&out[1..], &expected[..], "protocol {protocol} light_update");
    }

    let translator = translator_for(777, Stage::Play);
    let out = translator
        .translate_outbound(frame_of(id_779, &payload))
        .unwrap()
        .unwrap();
    assert_eq!(&out[1..], &payload[..], "777 light_update must pass through unchanged");
}
