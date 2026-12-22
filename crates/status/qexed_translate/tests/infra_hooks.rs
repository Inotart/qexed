//! 基础设施验收：Drop 策略帧跳过、`map_chain` 跨相邻 diff 链桥接。

use bytes::BytesMut;
use qexed_network::PacketTranslator;
use qexed_packet_id_table::{Direction, Stage, protocol_id_of_packet};
use qexed_translate::{LossPolicy, MappingData, MappingKind, NetworkTranslator, TranslateError};

fn frame_of(id: i32, body: &[u8]) -> BytesMut {
    let mut frame = BytesMut::new();
    qexed_network::write_varint(id, &mut frame);
    frame.extend_from_slice(body);
    frame
}

#[test]
fn drop_packets_skips_779_only_configuration_frames_without_policy_error() {
    let translator = NetworkTranslator::with_chain_for_stage(
        772,
        qexed_translate::TranslationChain::with_default_identity_chain(),
        Stage::Configuration,
    );
    translator.set_loss_policy(LossPolicy::new().drop_packets([
        "minecraft:post_effects",
        "minecraft:code_of_conduct",
        "minecraft:commands",
    ]));

    for name in [
        "minecraft:post_effects",
        "minecraft:code_of_conduct",
        "minecraft:commands",
    ] {
        let id = protocol_id_of_packet(779, Stage::Configuration, Direction::Clientbound, name)
            .unwrap_or_else(|| panic!("{name} must exist in 779 Configuration"));
        let result = translator.translate_outbound(frame_of(id, b"payload"));
        assert_eq!(
            result.unwrap(),
            None,
            "{name} 应被跳过（Ok(None)），不得报 RejectedByPolicy"
        );
    }
    let stats = translator.context().stats;
    assert_eq!(stats.packets_dropped, 3);
    assert_eq!(stats.packets_rejected, 0);
    assert_eq!(stats.packets_translated, 0);

    // 同名包仍正常走表并降级 ID：update_enabled_features 779=13 -> 772=12。
    let id_779 =
        protocol_id_of_packet(779, Stage::Configuration, Direction::Clientbound, "minecraft:update_enabled_features")
            .unwrap();
    let id_772 =
        protocol_id_of_packet(772, Stage::Configuration, Direction::Clientbound, "minecraft:update_enabled_features")
            .unwrap();
    assert_eq!((id_779, id_772), (13, 12));
    let out = translator
        .translate_outbound(frame_of(id_779, b"body"))
        .unwrap()
        .unwrap();
    assert_eq!(&out[..], &frame_of(id_772, b"body")[..]);
    assert_eq!(translator.context().stats.packets_translated, 1);
}

#[test]
fn drop_policy_also_applies_to_inbound_frames() {
    let translator = NetworkTranslator::with_default_chain_for_stage(772, Stage::Play);
    translator.set_loss_policy(LossPolicy::new().drop_packet("minecraft:swing"));
    let id_772 = protocol_id_of_packet(772, Stage::Play, Direction::Serverbound, "minecraft:swing").unwrap();
    assert_eq!(translator.translate_inbound(frame_of(id_772, b"\x00")).unwrap(), None);
    assert_eq!(translator.context().stats.packets_dropped, 1);
    assert_eq!(translator.context().stats.packets_rejected, 0);
}

#[test]
fn reject_policy_still_reports_rejected_by_policy() {
    let translator = NetworkTranslator::with_default_chain(772);
    translator.set_loss_policy(LossPolicy::new().reject_packet("minecraft:keep_alive"));
    let id = protocol_id_of_packet(779, Stage::Play, Direction::Clientbound, "minecraft:keep_alive").unwrap();
    let err = translator.translate_outbound(frame_of(id, b"x")).unwrap_err();
    assert_eq!(
        err.downcast_ref::<TranslateError>(),
        Some(&TranslateError::RejectedByPolicy("minecraft:keep_alive".to_string()))
    );
    assert_eq!(translator.context().stats.packets_rejected, 1);
    assert_eq!(translator.context().stats.packets_dropped, 0);
}

#[test]
fn map_chain_bridges_779_to_772_along_adjacent_diff_entries() {
    let mapping = MappingData::new();
    // 779 别名到 778；778→777 的 items diff：calcite_pillar -> quartz_pillar，后续各跳不变。
    assert_eq!(mapping.id_for_identifier(779, "items", "calcite_pillar"), Some(12));
    assert_eq!(mapping.id_for_identifier(772, "items", "quartz_pillar"), Some(455));
    assert_eq!(mapping.map_chain(779, 772, "items", 12), Some(455));
    assert_eq!(mapping.map_chain(779, 772, "items", 0), Some(0));
    // 773→772 的 entities diff：copper_golem -> frog。
    assert_eq!(mapping.id_for_identifier(779, "entities", "copper_golem"), Some(28));
    assert_eq!(mapping.id_for_identifier(772, "entities", "frog"), Some(53));
    assert_eq!(mapping.map_chain(779, 772, "entities", 28), Some(53));
    // 773→772 的 sounds diff：item.armor.equip_nautilus -> item.armor.equip_wolf。
    assert_eq!(mapping.id_for_identifier(779, "sounds", "item.armor.equip_nautilus"), Some(59));
    assert_eq!(mapping.id_for_identifier(772, "sounds", "item.armor.equip_wolf"), Some(76));
    assert_eq!(mapping.map_chain(779, 772, "sounds", 59), Some(76));
    // 777→776 的 blocks diff：white_concrete_stairs -> quartz_stairs。
    assert_eq!(mapping.id_for_identifier(779, "blocks", "white_concrete_stairs"), Some(794));
    assert_eq!(mapping.id_for_identifier(772, "blocks", "quartz_stairs"), Some(449));
    assert_eq!(mapping.map_chain(779, 772, "blocks", 794), Some(449));
    // 未知 ID 返回 None，不 panic。
    assert_eq!(mapping.map_chain(779, 772, "items", 999_999), None);
    // 连接覆盖层优先于静态链。
    let mut override_mapping = MappingData::new();
    override_mapping.insert(MappingKind::Item, 12, 777);
    assert_eq!(override_mapping.map_chain(779, 772, "items", 12), Some(777));
}
