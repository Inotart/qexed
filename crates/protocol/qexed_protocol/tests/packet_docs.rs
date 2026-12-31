//! `packet_docs.json` 元数据与生成包清单 / 包 ID 表的一致性测试。

use std::collections::{BTreeMap, BTreeSet};

use qexed_doc::protocol::ProtocolCatalog;
use qexed_packet_id_table::protocol_id_of_packet_by_name;
use qexed_protocol::packet_docs::PACKET_DOCS_JSON;
use qexed_protocol::packets_manifest::PACKET_TIERS;

#[test]
fn packet_docs_json_matches_manifest_and_id_table() {
    let catalog =
        ProtocolCatalog::from_json_str(PACKET_DOCS_JSON).expect("packet_docs.json 必须可解析");
    catalog.validate().expect("packet_docs.json 必须通过校验");

    assert_eq!(catalog.schema_version, 1);
    assert_eq!(catalog.stats.combos, PACKET_TIERS.len());
    assert_eq!(catalog.packets.len(), PACKET_TIERS.len());
    assert_eq!(catalog.stats.protocols, catalog.protocols.len());
    assert_eq!(
        catalog.stats.typed + catalog.stats.empty + catalog.stats.opaque,
        catalog.stats.combos
    );
    assert_eq!(catalog.stats.partial_opaque, catalog.partial_opaque.len());

    let manifest: BTreeMap<(&str, &str, &str), &str> = PACKET_TIERS
        .iter()
        .map(|t| ((t.name, t.stage, t.direction), t.tier))
        .collect();
    let mut seen = BTreeSet::new();
    for packet in &catalog.packets {
        let key = (
            packet.name.as_str(),
            packet.stage.as_str(),
            packet.direction.as_str(),
        );
        assert!(seen.insert(key), "重复的包组合：{key:?}");
        let expected_tier = manifest
            .get(&key)
            .unwrap_or_else(|| panic!("manifest 缺少组合 {key:?}"));
        assert_eq!(&packet.tier, expected_tier, "tier 不一致：{key:?}");

        assert_eq!(
            packet.ids.len(),
            packet.protocols.len(),
            "protocols/ids 长度不一致：{key:?}"
        );
        for (idx, id) in packet.ids.iter().enumerate() {
            assert_eq!(packet.protocols[idx], id.protocol, "协议顺序不一致：{key:?}");
            let expected = protocol_id_of_packet_by_name(
                id.protocol as u32,
                &packet.stage,
                &packet.direction,
                &packet.name,
            )
            .unwrap_or_else(|| panic!("ID 表缺少 {key:?} @ 协议 {}", id.protocol));
            assert_eq!(
                id.id, expected,
                "包 ID 不一致：{key:?} @ 协议 {}",
                id.protocol
            );
        }
    }

    // 代表包的字段/版本区间抽查。
    let add_entity = catalog
        .packets
        .iter()
        .find(|p| {
            p.name == "minecraft:add_entity"
                && p.stage == "play"
                && p.direction == "clientbound"
        })
        .expect("add_entity");
    assert_eq!(add_entity.tier, "typed");
    let velocity = add_entity
        .fields
        .iter()
        .find(|f| f.name == "velocity")
        .expect("add_entity.velocity");
    assert_eq!(velocity.ty, "LowPrecisionVector");
    assert_eq!(velocity.start.as_deref(), Some("1.21.9"));
    assert!(add_entity
        .fields_at_version("26.4.1")
        .iter()
        .any(|f| f.name == "velocity"));
    assert!(!add_entity
        .fields_at_version("1.20.1")
        .iter()
        .any(|f| f.name == "velocity"));

    let login = catalog
        .packets
        .iter()
        .find(|p| p.name == "minecraft:login" && p.stage == "play")
        .expect("login");
    assert!(login
        .description
        .as_deref()
        .is_some_and(|d| d.contains("Join Game")));
    let online_mode = login
        .fields
        .iter()
        .find(|f| f.name == "online_mode")
        .expect("login.online_mode");
    assert_eq!(online_mode.start.as_deref(), Some("26.2.0"));
    assert_eq!(
        online_mode.doc.as_deref(),
        Some("26.2+ 新增字段：服务端是否处于正版/在线认证模式。")
    );

    let commands = catalog
        .packets
        .iter()
        .find(|p| {
            p.name == "minecraft:commands"
                && p.stage == "play"
                && p.direction == "clientbound"
        })
        .expect("commands");
    assert_eq!(commands.tier, "typed");
    assert!(commands.reason.is_none());

    let boss = catalog
        .packets
        .iter()
        .find(|p| {
            p.name == "minecraft:boss_event"
                && p.stage == "play"
                && p.direction == "clientbound"
        })
        .expect("boss_event");
    assert_eq!(boss.tier, "typed");
    assert!(boss.reason.is_none());
    assert!(
        catalog.packets.iter().all(|p| p.tier != "opaque"),
        "all previously opaque combinations are typed"
    );

    // Markdown 渲染端到端：概览/协议表/每包章节/多页面 slug 唯一。
    let markdown = catalog.render_markdown();
    assert!(markdown.contains("# Qexed 协议数据包文档"));
    assert!(markdown.contains("### `minecraft:add_entity`"));
    assert!(markdown.contains("### `minecraft:login`"));
    assert!(markdown.contains("## 协议目录"));
    let pages = catalog.render_markdown_pages();
    assert_eq!(pages.len(), catalog.packets.len() + 1);
    assert_eq!(pages[0].0, "index.md");
    let paths: BTreeSet<&str> = pages.iter().map(|(path, _)| path.as_str()).collect();
    assert_eq!(paths.len(), pages.len(), "页面 slug 必须唯一");

    // 再次序列化再反序列化保持等价。
    let roundtrip: ProtocolCatalog =
        ProtocolCatalog::from_json_str(&catalog.to_json_pretty()).expect("JSON 往返");
    assert_eq!(roundtrip.stats, catalog.stats);
    assert_eq!(roundtrip.packets.len(), catalog.packets.len());
}
