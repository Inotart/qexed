//! 官方 779 线格式向量往返与畸形帧拒绝测试。

use std::collections::BTreeMap;

use qexed_advancement::codec::{
    AdvancementData, AdvancementProgress, CodecError, MAX_COLLECTION_SIZE, MAX_STRING_LENGTH,
    NetworkDisplay, NetworkIcon, PACKET_CLIENTBOUND_SELECT_ADVANCEMENTS_TAB,
    PACKET_CLIENTBOUND_UPDATE_ADVANCEMENTS, PACKET_SERVERBOUND_SEEN_ADVANCEMENTS,
    PositionedAdvancement, SeenAdvancements, SelectAdvancementsTab, UpdateAdvancements,
    decode_select_advancements_tab, decode_seen_advancements, decode_update_advancements,
    encode_select_advancements_tab, encode_seen_advancements, encode_update_advancements,
    read_varint, write_varint,
};
use qexed_advancement::model::{Advancement, Frame};

fn oracle_vectors() -> Vec<(String, Vec<u8>)> {
    let text = include_str!("../assets/vanilla/oracle_vectors.tsv");
    text.lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .map(|line| {
            let (name, hex) = line.split_once('\t').expect("TSV name<TAB>hex");
            let bytes = (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex byte"))
                .collect();
            (name.to_string(), bytes)
        })
        .collect()
}

#[test]
fn official_oracle_vectors_decode_and_reencode_exactly() {
    let vectors = oracle_vectors();
    assert_eq!(vectors.len(), 11);
    assert_eq!(PACKET_CLIENTBOUND_UPDATE_ADVANCEMENTS, 134);
    assert_eq!(PACKET_CLIENTBOUND_SELECT_ADVANCEMENTS_TAB, 88);
    assert_eq!(PACKET_SERVERBOUND_SEEN_ADVANCEMENTS, 51);

    for (name, bytes) in &vectors {
        if name.starts_with("update_") {
            let packet = decode_update_advancements(bytes)
                .unwrap_or_else(|err| panic!("decode {name}: {err}"));
            assert_eq!(
                decode_update_advancements(&encode_update_advancements(&packet).expect("re-encode"))
                    .expect("decode re-encoded"),
                packet
            );
            // 官方 `AdvancementProgress` 使用 HashMap，Map 迭代顺序不固定；其余向量逐字节一致。
            if name != "update_progress" && name != "update_mixed" {
                assert_eq!(encode_update_advancements(&packet).expect("re-encode"), *bytes, "re-encode {name}");
            }
            match name.as_str() {
                "update_reset" => {
                    assert!(packet.reset);
                    assert!(packet.show_advancements);
                    assert!(packet.added.is_empty() && packet.removed.is_empty() && packet.progress.is_empty());
                }
                "update_add_display" => {
                    assert!(!packet.reset);
                    let entry = &packet.added[0];
                    assert_eq!(entry.id, "minecraft:story/mine_stone");
                    assert_eq!(entry.advancement.parent.as_deref(), Some("minecraft:story/root"));
                    let display = entry.advancement.display.as_ref().expect("display");
                    assert_eq!(display.title, "Root");
                    assert_eq!(display.description, "The root");
                    assert_eq!(display.icon.item_id, 1083); // minecraft:stick
                    assert_eq!(display.icon.count, 1);
                    assert_eq!(display.icon.patch, [0, 0]);
                    assert_eq!(display.frame, Frame::Task);
                    assert_eq!(display.flags, 2); // showToast
                    assert_eq!((entry.x, entry.y), (1.5, -2.25));
                    assert!(entry.advancement.sends_telemetry_event);
                    assert!(!display.to_display().announce_to_chat, "official fromNetwork sets announceToChat=false");
                }
                "update_add_flags" => {
                    let entry = &packet.added[0];
                    let display = entry.advancement.display.as_ref().expect("display");
                    assert_eq!(display.frame, Frame::Goal);
                    assert_eq!(display.flags, 7); // background | showToast | hidden
                    assert_eq!(display.background.as_deref(), Some("minecraft:gui/advancements/backgrounds/adventure"));
                    assert_eq!(display.icon.item_id, 1035); // minecraft:diamond
                    assert_eq!(display.icon.count, 3);
                    assert_eq!(entry.advancement.requirements, vec![vec!["a"], vec!["b"]]);
                    assert_eq!((entry.x, entry.y), (-3.0, 4.0));
                }
                "update_remove" => {
                    assert_eq!(packet.removed, vec!["minecraft:story/root", "minecraft:story/mine_stone"]);
                }
                "update_progress" => {
                    let root = &packet.progress["minecraft:story/root"];
                    assert_eq!(root.criteria.get("tick"), Some(&Some(1700000000123)));
                    let child = &packet.progress["minecraft:story/mine_stone"];
                    assert_eq!(child.criteria.get("a"), Some(&Some(0)));
                    assert_eq!(child.criteria.get("b"), Some(&None));
                }
                "update_mixed" => {
                    assert!(packet.reset);
                    assert_eq!(packet.added.len(), 2);
                    assert_eq!(packet.removed, vec!["qexed:custom/first"]);
                    assert_eq!(packet.progress["minecraft:story/root"].criteria["tick"], Some(42));
                    assert!(packet.show_advancements);
                }
                _ => {}
            }
        } else if name.starts_with("select_tab_") {
            let tab = decode_select_advancements_tab(bytes).expect("decode select tab");
            assert_eq!(encode_select_advancements_tab(&tab).expect("re-encode"), *bytes);
            assert_eq!(
                tab,
                if name == "select_tab_some" {
                    SelectAdvancementsTab::Tab("minecraft:story/root".into())
                } else {
                    SelectAdvancementsTab::None
                }
            );
        } else if name.starts_with("seen_") {
            let seen = decode_seen_advancements(bytes).expect("decode seen");
            assert_eq!(encode_seen_advancements(&seen).expect("re-encode"), *bytes);
            assert_eq!(
                seen,
                if name == "seen_opened" {
                    SeenAdvancements::OpenedTab("minecraft:story/root".into())
                } else {
                    SeenAdvancements::ClosedScreen
                }
            );
        }
    }
}

#[test]
fn four_update_operations_roundtrip() {
    let display = NetworkDisplay {
        title: "Hello".into(),
        description: "World".into(),
        icon: NetworkIcon::simple(1083, 1),
        frame: Frame::Challenge,
        flags: 6,
        background: None,
    };
    let added = vec![PositionedAdvancement {
        id: "qexed:test/one".into(),
        advancement: AdvancementData {
            parent: Some("qexed:test/root".into()),
            display: Some(display),
            requirements: vec![vec!["a".into(), "b".into()], vec!["c".into()]],
            sends_telemetry_event: true,
        },
        x: 2.0,
        y: -1.5,
    }];
    let mut progress = BTreeMap::new();
    progress.insert("qexed:test/one".into(), AdvancementProgress {
        criteria: BTreeMap::from([("a".into(), Some(1234)), ("b".into(), None)]),
    });
    for packet in [
        UpdateAdvancements { reset: true, added: added.clone(), removed: vec![], progress: progress.clone(), show_advancements: true },
        UpdateAdvancements { reset: false, added: added.clone(), removed: vec![], progress: BTreeMap::new(), show_advancements: false },
        UpdateAdvancements::remove(vec!["qexed:test/old".into()]),
        UpdateAdvancements::progress("qexed:test/one", "a", Some(999)),
    ] {
        let bytes = encode_update_advancements(&packet).expect("encode");
        assert_eq!(decode_update_advancements(&bytes).expect("decode"), packet);
    }
    for tab in [SelectAdvancementsTab::None, SelectAdvancementsTab::Tab("qexed:test/one".into())] {
        let bytes = encode_select_advancements_tab(&tab).expect("encode");
        assert_eq!(decode_select_advancements_tab(&bytes).expect("decode"), tab);
    }
    for seen in [SeenAdvancements::ClosedScreen, SeenAdvancements::OpenedTab("qexed:test/one".into())] {
        let bytes = encode_seen_advancements(&seen).expect("encode");
        assert_eq!(decode_seen_advancements(&bytes).expect("decode"), seen);
    }
}

#[test]
fn malformed_frames_are_rejected() {
    let vectors = oracle_vectors();
    let base = vectors.iter().find(|(n, _)| n == "update_add_display").expect("vector").1.clone();

    // 每个前缀都截断（除完整帧外）。
    for len in 0..base.len() {
        assert!(decode_update_advancements(&base[..len]).is_err(), "prefix {len}");
    }
    assert_eq!(decode_update_advancements(&base[..0]), Err(CodecError::Truncated));
    // 尾随字节。
    let mut trailing = base.clone();
    trailing.push(0);
    assert_eq!(decode_update_advancements(&trailing), Err(CodecError::TrailingBytes(1)));

    // 非法 VarInt（5 字节全续位 / 超 32 位）。
    assert_eq!(decode_update_advancements(&[0, 0x80, 0x80, 0x80, 0x80, 0x80]), Err(CodecError::InvalidVarInt));
    let mut buf = Vec::new();
    write_varint(&mut buf, -1);
    assert_eq!(read_varint(&mut buf.as_slice()), Ok(-1));
    assert!(decode_select_advancements_tab(&[2]).is_err());
    assert!(decode_update_advancements(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2]).is_err());

    // 非法资源 ID、非法 NBT、非法帧枚举、非法 seen action、超长字符串。
    assert!(matches!(
        decode_select_advancements_tab(&encode_string_packet("BAD ID")),
        Err(CodecError::InvalidResourceLocation(_))
    ));
    assert_eq!(decode_update_advancements(&[2]), Err(CodecError::InvalidBool(2)));
    let mut bad_frame = base.clone();
    let patch_pos = bad_frame
        .windows(5)
        .position(|w| w == [0xbb, 0x08, 0x01, 0x00, 0x00])
        .expect("item + empty component patch in oracle vector");
    bad_frame[patch_pos + 5] = 9; // AdvancementType(9) 越界
    assert!(matches!(decode_update_advancements(&bad_frame), Err(CodecError::InvalidEnum(_))));
    assert!(matches!(decode_seen_advancements(&[2]), Err(CodecError::InvalidEnum(_))));
    assert!(matches!(decode_seen_advancements(&[0]), Err(CodecError::Truncated)));
    assert!(matches!(decode_seen_advancements(&[0, 1, b'a', 0]), Err(CodecError::TrailingBytes(1))));

    let long = "a".repeat(MAX_STRING_LENGTH + 1);
    assert!(encode_select_advancements_tab(&SelectAdvancementsTab::Tab(long)).is_err());
    assert!(matches!(
        decode_update_advancements(&[0, 255, 255, 255, 255, 7, 0, 0, 0, 0]),
        Err(CodecError::InvalidVarInt) | Err(CodecError::LimitExceeded(_))
    ));
    assert_eq!(MAX_COLLECTION_SIZE, 65536);
}

fn encode_string_packet(id: &str) -> Vec<u8> {
    let mut out = vec![1];
    write_varint(&mut out, id.len() as i32);
    out.extend_from_slice(id.as_bytes());
    out
}

#[test]
fn domain_advancement_converts_to_network_wire() {
    let adv = Advancement {
        id: "minecraft:story/root".into(),
        parent: None,
        children: vec!["minecraft:story/mine_stone".into()],
        display: Some(qexed_advancement::DisplayInfo {
            icon: qexed_advancement::IconTemplate {
                id: "minecraft:stick".into(),
                count: 1,
                components: None,
                patch_hex: None,
            },
            title: "Root".into(),
            description: "The root".into(),
            frame: Frame::Task,
            background: None,
            show_toast: true,
            announce_to_chat: true,
            hidden: false,
        }),
        criteria: Default::default(),
        requirements: vec![vec!["tick".into()]],
        rewards: Default::default(),
        groups: vec![],
        sends_telemetry_event: true,
    };
    let pos = PositionedAdvancement::from_advancement(&adv, 1.5, -2.25).expect("wire");
    let packet = UpdateAdvancements { reset: false, added: vec![pos], removed: vec![], progress: Default::default(), show_advancements: true };
    let bytes = encode_update_advancements(&packet).expect("encode");
    let decoded = decode_update_advancements(&bytes).expect("decode");
    assert_eq!(decoded, packet);
    assert!(decoded.added[0].to_advancement().display.is_some());
    assert!(qexed_advancement::static_table::vanilla_item_id("minecraft:stick").is_some());
    assert!(qexed_advancement::static_table::vanilla_item_name(1083).is_some());
}
