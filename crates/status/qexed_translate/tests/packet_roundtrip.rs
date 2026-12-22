//! 包信封与真实包 ID 表往返测试。

use bytes::BytesMut;
use qexed_network::write_varint;
use qexed_packet_id_table::{Direction, Stage, all_protocols, packet_name_of_id, protocol_id_of_packet, packets};
use qexed_translate::{TranslateError, TranslatedPacket};

fn frame_of(id: i32, body: &[u8]) -> BytesMut {
    let mut frame = BytesMut::new();
    write_varint(id, &mut frame);
    frame.extend_from_slice(body);
    frame
}

#[test]
fn roundtrip_with_real_names_and_ids() {
    // (协议, 阶段, 方向, 包名, ID) — 均取自 data/<协议>.json。
    let cases: &[(i32, Stage, Direction, &str, i32)] = &[
        (4, Stage::Play, Direction::Clientbound, "minecraft:disconnect", 64),
        (47, Stage::Play, Direction::Clientbound, "minecraft:update_entity_nbt", 73),
        (340, Stage::Play, Direction::Clientbound, "minecraft:update_mob_effect", 79),
        (764, Stage::Play, Direction::Clientbound, "minecraft:update_tags", 112),
        // 128 起 VarInt 变为双字节，覆盖多字节边界。
        (775, Stage::Play, Direction::Clientbound, "minecraft:ticking_step", 128),
        (778, Stage::Play, Direction::Clientbound, "minecraft:take_item_entity", 128),
        (779, Stage::Play, Direction::Clientbound, "minecraft:show_dialog", 144),
        (779, Stage::Configuration, Direction::Clientbound, "minecraft:cookie_request", 0),
        (779, Stage::Play, Direction::Serverbound, "minecraft:custom_click_action", 68),
    ];

    for &(protocol, stage, direction, name, id) in cases {
        assert_eq!(
            protocol_id_of_packet(protocol as u32, stage, direction, name),
            Some(id),
            "查表校对 {name}@{protocol}"
        );
        assert_eq!(
            packet_name_of_id(protocol as u32, stage, direction, id),
            Some(name)
        );

        let body = b"payload-body";
        let frame = frame_of(id, body);
        let packet = TranslatedPacket::from_frame(frame.clone(), protocol, stage, direction)
            .unwrap_or_else(|e| panic!("{name}@{protocol}: {e}"));

        assert_eq!(packet.name, name);
        assert_eq!(packet.stage, stage);
        assert_eq!(packet.direction, direction);
        assert_eq!(&packet.payload[..], body);

        let rebuilt = packet.to_frame(protocol).unwrap();
        assert_eq!(&rebuilt[..], &frame_of(id, body)[..], "{name}@{protocol}");
    }
}

#[test]
fn varint_boundary_bytes_are_correct() {
    // 775 / 778 / 779 的 ID 128 编码为 0x80 0x01。
    let frame = frame_of(128, b"x");
    assert_eq!(&frame[..2], &[0x80, 0x01]);
    let packet = TranslatedPacket::from_frame(frame, 775, Stage::Play, Direction::Clientbound)
        .unwrap();
    assert_eq!(packet.name, "minecraft:ticking_step");
    assert_eq!(&packet.payload[..], b"x");
}

#[test]
fn every_protocol_can_roundtrip_its_first_play_packet() {
    for &protocol in all_protocols() {
        let group = packets(protocol as u32, Stage::Play, Direction::Clientbound);
        let entry = group
            .first()
            .unwrap_or_else(|| panic!("protocol {protocol} 无 play/clientbound 包"));
        let body = b"body";
        let frame = frame_of(entry.protocol_id, body);
        let packet =
            TranslatedPacket::from_frame(frame, protocol as i32, Stage::Play, Direction::Clientbound)
                .unwrap_or_else(|e| panic!("protocol {protocol}: {e}"));
        assert_eq!(packet.name, entry.name);
        assert_eq!(
            &packet.to_frame(protocol as i32).unwrap()[..],
            &frame_of(entry.protocol_id, body)[..]
        );
    }
}

#[test]
fn unknown_id_returns_typed_error() {
    let err = TranslatedPacket::from_frame(
        frame_of(999_999, b""),
        779,
        Stage::Play,
        Direction::Clientbound,
    )
    .unwrap_err();
    assert_eq!(err, TranslateError::UnknownPacketId(779, 999_999));
}

#[test]
fn unknown_name_in_to_frame_returns_typed_error() {
    let packet = TranslatedPacket::new(
        "minecraft:does_not_exist",
        Stage::Play,
        Direction::Clientbound,
        BytesMut::new(),
    );
    let err = packet.to_frame(779).unwrap_err();
    assert_eq!(
        err,
        TranslateError::UnknownPacketName(779, "minecraft:does_not_exist".to_string())
    );
}
