//! `NetworkTranslator` 适配器真实行为测试：779 ↔ v 双向转译、779 直通、错误透传与网络层接入。

use std::sync::Arc;

use bytes::BytesMut;
use qexed_network::{ConnectionState, PacketSink, PacketStream, PacketTranslator, write_varint};
use qexed_packet_id_table::{Direction, Stage, protocol_id_of_packet};
use qexed_translate::{LossPolicy, NetworkTranslator, TranslateError};

fn frame_of(id: i32, body: &[u8]) -> BytesMut {
    let mut frame = BytesMut::new();
    write_varint(id, &mut frame);
    frame.extend_from_slice(body);
    frame
}

fn plain_frame(payload: &[u8]) -> Vec<u8> {
    let mut frame = BytesMut::new();
    write_varint(payload.len() as i32, &mut frame);
    frame.extend_from_slice(payload);
    frame.to_vec()
}

fn id_of(protocol: i32, direction: Direction, name: &str) -> i32 {
    protocol_id_of_packet(protocol as u32, Stage::Play, direction, name)
        .unwrap_or_else(|| panic!("{name}@{protocol}/{direction:?} must exist"))
}

#[test]
fn adapter_is_send_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<NetworkTranslator>();
}

#[test]
fn outbound_downgrades_779_to_client_and_inbound_upgrades_client_to_779() {
    // 764: minecraft:keep_alive(clientbound) = 36, 779 = 46；
    //      minecraft:chat(serverbound) = 5, 779 = 9。
    let client = 764;
    let translator = NetworkTranslator::with_default_chain(client);
    assert_eq!(translator.client_protocol(), client);

    let cb_779 = id_of(779, Direction::Clientbound, "minecraft:keep_alive");
    let cb_764 = id_of(client, Direction::Clientbound, "minecraft:keep_alive");
    assert_eq!((cb_779, cb_764), (46, 36));

    let out = translator
        .translate_outbound(frame_of(cb_779, b"keep-alive-payload"))
        .unwrap()
        .unwrap();
    assert_eq!(&out[..], &frame_of(cb_764, b"keep-alive-payload")[..]);

    let sb_764 = id_of(client, Direction::Serverbound, "minecraft:chat");
    let sb_779 = id_of(779, Direction::Serverbound, "minecraft:chat");
    assert_eq!((sb_764, sb_779), (5, 9));
    let inbound = translator
        .translate_inbound(frame_of(sb_764, b"chat-payload"))
        .unwrap()
        .unwrap();
    assert_eq!(&inbound[..], &frame_of(sb_779, b"chat-payload")[..]);

    // 入站（Serverbound）方向：779 -> 764 出站再入站回到原始 779 帧。
    let back = translator
        .translate_inbound(frame_of(sb_764, b"chat-payload"))
        .unwrap()
        .unwrap();
    assert_eq!(&back[..], &frame_of(sb_779, b"chat-payload")[..]);
    assert_eq!(translator.context().stats.packets_translated, 3);
}

#[test]
fn adapter_with_777_and_custom_chain_uses_real_id_tables() {
    let translator = NetworkTranslator::with_default_chain(777);
    let cb_779 = id_of(779, Direction::Clientbound, "minecraft:keep_alive");
    let cb_777 = id_of(777, Direction::Clientbound, "minecraft:keep_alive");
    assert_eq!((cb_779, cb_777), (46, 45));

    let out = translator
        .translate_outbound(frame_of(cb_779, b"x"))
        .unwrap()
        .unwrap();
    assert_eq!(&out[..], &frame_of(cb_777, b"x")[..]);

    let sb_779 = id_of(779, Direction::Serverbound, "minecraft:chat");
    let sb_777 = id_of(777, Direction::Serverbound, "minecraft:chat");
    let inbound = translator
        .translate_inbound(frame_of(sb_777, b"y"))
        .unwrap()
        .unwrap();
    assert_eq!(&inbound[..], &frame_of(sb_779, b"y")[..]);
}

#[test]
fn adapter_with_779_passes_frames_through_without_lookup() {
    let translator = NetworkTranslator::with_default_chain(779);
    // 非法 VarInt / 未知包 ID 原样直通，证明未查表、未组链。
    let raw = BytesMut::from(&[0x80u8, 0x80, 0x80, 0x80, 0x80, 0xAB][..]);
    assert_eq!(
        &translator.translate_outbound(raw.clone()).unwrap().unwrap()[..],
        &raw[..]
    );
    assert_eq!(
        &translator.translate_inbound(raw.clone()).unwrap().unwrap()[..],
        &raw[..]
    );
    assert_eq!(translator.context().stats.packets_translated, 0);
}

#[test]
fn adapter_propagates_translate_errors_and_loss_policy() {
    let translator = NetworkTranslator::with_default_chain(764);

    let err = translator
        .translate_outbound(frame_of(999_999, b""))
        .unwrap_err();
    assert_eq!(
        err.downcast_ref::<TranslateError>(),
        Some(&TranslateError::UnknownPacketId(779, 999_999))
    );

    let err = translator
        .translate_inbound(frame_of(999_999, b""))
        .unwrap_err();
    assert_eq!(
        err.downcast_ref::<TranslateError>(),
        Some(&TranslateError::UnknownPacketId(764, 999_999))
    );

    translator.set_loss_policy(LossPolicy::new().reject_packet("minecraft:keep_alive"));
    let err = translator
        .translate_outbound(frame_of(46, b"x"))
        .unwrap_err();
    assert_eq!(
        err.downcast_ref::<TranslateError>(),
        Some(&TranslateError::RejectedByPolicy(
            "minecraft:keep_alive".to_string()
        ))
    );
    assert_eq!(translator.context().stats.packets_rejected, 1);
}

#[test]
fn adapter_configuration_stage_translates_by_configuration_tables() {
    // 779 与 778 配置阶段包 ID 完全一致；777 的 update_tags=0x0d、select_known_packs=0x0e。
    let translator = NetworkTranslator::with_default_chain_for_stage(778, Stage::Configuration);
    assert_eq!(translator.stage(), Stage::Configuration);
    let tags_779 = protocol_id_of_packet(779, Stage::Configuration, Direction::Clientbound, "minecraft:update_tags").unwrap();
    let tags_778 = protocol_id_of_packet(778, Stage::Configuration, Direction::Clientbound, "minecraft:update_tags").unwrap();
    assert_eq!((tags_779, tags_778), (14, 14));
    let out = translator
        .translate_outbound(frame_of(tags_779, b"tags-payload"))
        .unwrap()
        .unwrap();
    assert_eq!(&out[..], &frame_of(tags_778, b"tags-payload")[..]);

    let known_778 = protocol_id_of_packet(778, Stage::Configuration, Direction::Serverbound, "minecraft:select_known_packs").unwrap();
    let known_779 = protocol_id_of_packet(779, Stage::Configuration, Direction::Serverbound, "minecraft:select_known_packs").unwrap();
    let inbound = translator
        .translate_inbound(frame_of(known_778, b"core"))
        .unwrap()
        .unwrap();
    assert_eq!(&inbound[..], &frame_of(known_779, b"core")[..]);

    // 776 配置阶段 ID 与 779 不同，确认按 Configuration 表而非 Play 表转换。
    let t776 = NetworkTranslator::with_default_chain_for_stage(776, Stage::Configuration);
    let tags_776 = protocol_id_of_packet(776, Stage::Configuration, Direction::Clientbound, "minecraft:update_tags").unwrap();
    assert_eq!(tags_776, 13);
    let out = t776
        .translate_outbound(frame_of(tags_779, b"tags"))
        .unwrap()
        .unwrap();
    assert_eq!(&out[..], &frame_of(tags_776, b"tags")[..]);

    t776.set_stage(Stage::Play);
    assert_eq!(t776.stage(), Stage::Play);
    let keep_779 = id_of(779, Direction::Clientbound, "minecraft:keep_alive");
    let keep_776 = id_of(776, Direction::Clientbound, "minecraft:keep_alive");
    assert_eq!(
        &t776.translate_outbound(frame_of(keep_779, b"ka")).unwrap().unwrap()[..],
        &frame_of(keep_776, b"ka")[..]
    );
}

#[tokio::test]
async fn adapter_registered_on_connection_state_runs_through_network_hooks() {
    let state = ConnectionState::server_default();
    state.set_translator(Some(Arc::new(NetworkTranslator::with_default_chain(764))));

    let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    sink.send_raw(&frame_of(46, b"outbound"))
        .await
        .unwrap();
    assert_eq!(sink.into_inner(), plain_frame(&frame_of(36, b"outbound")));

    let mut stream = PacketStream::with_connection_state(
        std::io::Cursor::new(plain_frame(&frame_of(5, b"inbound"))),
        state.clone(),
    );
    let decoded = stream.read_packet().await.unwrap().unwrap();
    assert_eq!(&decoded[..], &frame_of(9, b"inbound")[..]);
}
