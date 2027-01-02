//! 协议 779 两包编解码、语言/格式化/版本判定与 Acknowledge/Disconnect 状态机。

use std::sync::Arc;

use qexed_code_of_conduct::{
    CLIENTBOUND_CODE_OF_CONDUCT_ID, AcceptedVersionStore, CodecError, ConductAction,
    ConductCoreConfig, CodeOfConductRuntime, ContentSource, ContentVersion,
    MemoryAcceptedVersionStore, MemoryCodeOfConductProvider, PlayerResponse,
    QexedCodeOfConductPlugin, SERVERBOUND_ACCEPT_CODE_OF_CONDUCT_ID,
    ServerboundAcceptCodeOfConductPacket, decode_client_response_frame, decode_frame_clientbound,
    decode_frame_serverbound, encode_frame_clientbound, encode_frame_serverbound,
    strip_formatting_codes,
};
use uuid::Uuid;

fn runtime_with_texts(entries: &[(&str, &str)]) -> CodeOfConductRuntime {
    let provider = Arc::new(MemoryCodeOfConductProvider::from_entries(
        entries.iter().map(|(k, v)| (*k, *v)),
    ));
    let runtime = CodeOfConductRuntime::with_memory_store(provider);
    runtime.apply_core_config(ConductCoreConfig {
        enable_code_of_conduct: true,
        ..ConductCoreConfig::default()
    });
    runtime
}

#[test]
fn clientbound_and_serverbound_779_frames_roundtrip() {
    let packet = qexed_code_of_conduct::ClientboundCodeOfConductPacket::new(
        "§a请遵守服务器规则\nBe respectful.",
    );
    let frame = encode_frame_clientbound(&packet);
    assert_eq!(frame[0], CLIENTBOUND_CODE_OF_CONDUCT_ID as u8);
    assert_eq!(decode_frame_clientbound(&frame), Ok(packet.clone()));
    assert_eq!(packet.encode_frame(), frame);
    assert_eq!(decode_frame_clientbound(&frame[..frame.len() - 1]), Err(CodecError::Truncated));
    let mut trailing = frame;
    trailing.push(0);
    assert_eq!(decode_frame_clientbound(&trailing), Err(CodecError::TrailingBytes));

    let accept = ServerboundAcceptCodeOfConductPacket::INSTANCE;
    let accept_frame = encode_frame_serverbound(&accept);
    assert_eq!(accept_frame, vec![SERVERBOUND_ACCEPT_CODE_OF_CONDUCT_ID as u8]);
    assert_eq!(decode_frame_serverbound(&accept_frame), Ok(accept));
    assert_eq!(decode_client_response_frame(&accept_frame), Ok(PlayerResponse::Acknowledge));
    assert_eq!(decode_frame_serverbound(&[9, 0]), Err(CodecError::TrailingBytes));
}

#[test]
fn malformed_frames_are_strictly_rejected() {
    // 截断 VarInt、截断 UTF-8、尾随字节、非法 UTF-8、超长文本、错误包 ID。
    let bad_frames: &[&[u8]] = &[
        &[],
        &[20],
        &[20, 0x05, b'h', b'i'],
        &[20, 0x02, 0xFF, 0xFE],
        &[20, 0xFF, 0xFF, 0xFF, 0xFF, 0x0F],
        &[9],
    ];
    for frame in bad_frames {
        assert!(decode_frame_clientbound(frame).is_err(), "frame={frame:?}");
    }
    let oversized = vec![b'a'; 32768];
    let mut frame = vec![20];
    qexed_code_of_conduct::write_varint(&mut frame, oversized.len() as i32);
    frame.extend_from_slice(&oversized);
    assert_eq!(decode_frame_clientbound(&frame), Err(CodecError::TooLong(32768)));
}

#[test]
fn zh_cn_missing_falls_back_to_en_us_and_safe_close_when_no_content() {
    let runtime = runtime_with_texts(&[("en_us", "§aEnglish rules")]);
    assert_eq!(runtime.client_locale(Uuid::nil()), "en_us");
    let selected = runtime.selected_content("zh_cn").expect("fallback exists");
    assert_eq!(selected.lang, "en_us");
    assert_eq!(selected.text, "English rules");
    assert_eq!(selected.source, ContentSource::DefaultFallback);

    let empty = CodeOfConductRuntime::with_memory_store(Arc::new(
        MemoryCodeOfConductProvider::new(),
    ));
    empty.apply_core_config(ConductCoreConfig {
        enable_code_of_conduct: true,
        ..ConductCoreConfig::default()
    });
    let player = Uuid::from_u128(7);
    assert_eq!(empty.start_configuration(player), ConductAction::AllowPlay);
    assert!(empty.can_enter_play(player));
}

#[test]
fn formatting_codes_are_stripped_before_display_and_versioning() {
    assert_eq!(
        strip_formatting_codes("§0Black §kObfuscated &cRed &RReset"),
        "Black Obfuscated Red Reset"
    );
    let runtime = runtime_with_texts(&[("en_us", "§aBe nice §r&lto all&R")]);
    let selected = runtime.selected_content("en_us").expect("content");
    assert_eq!(selected.text, "Be nice to all");
    assert_eq!(selected.version, ContentVersion::of("Be nice to all"));
}

#[test]
fn first_join_old_version_and_same_version_are_distinguished() {
    let provider = MemoryCodeOfConductProvider::from_entries([("en_us", "Rules v1")]);
    let store = Arc::new(MemoryAcceptedVersionStore::new());
    let runtime = CodeOfConductRuntime::new(Arc::new(provider), store.clone());
    runtime.apply_core_config(ConductCoreConfig {
        enable_code_of_conduct: true,
        ..ConductCoreConfig::default()
    });
    let player = Uuid::from_u128(42);

    // 首次加入 → 显示
    let action = runtime.start_configuration(player);
    let packet = action.packet().expect("first join must show");
    assert_eq!(packet.code_of_conduct, "Rules v1");
    assert!(!runtime.can_enter_play(player));
    assert_eq!(
        runtime.handle_response(player, PlayerResponse::Acknowledge),
        ConductAction::AllowPlay
    );
    assert_eq!(
        store.accepted_version(player),
        Some(ContentVersion::of("Rules v1"))
    );
    assert!(runtime.can_enter_play(player));

    // 同版本重连 → 不显示
    assert_eq!(runtime.start_configuration(player), ConductAction::AllowPlay);

    // 准则内容变更（旧版本）→ 再次显示
    // 准则内容变更（旧版本）→ 再次显示（核心重新推送 texts）
    runtime.apply_core_config(ConductCoreConfig {
        enable_code_of_conduct: true,
        texts: [("en_us".to_string(), "Rules v2".to_string())].into_iter().collect(),
        ..ConductCoreConfig::default()
    });
    let action = runtime.start_configuration(player);
    let packet = action.packet().expect("old version must show");
    assert_eq!(packet.code_of_conduct, "Rules v2");
    assert_eq!(
        runtime.handle_response(player, PlayerResponse::Acknowledge),
        ConductAction::AllowPlay
    );
    assert_eq!(
        store.accepted_version(player),
        Some(ContentVersion::of("Rules v2"))
    );
}

#[test]
fn acknowledge_and_disconnect_state_machine_blocks_unaccepted_play() {
    let runtime = runtime_with_texts(&[("en_us", "Rules")]);
    let player = Uuid::from_u128(99);
    assert!(matches!(runtime.start_configuration(player), ConductAction::Show(_)));
    assert!(!runtime.can_enter_play(player));

    // 未收到 Acknowledge 即试图进入 Play → 拒绝
    assert_eq!(
        runtime.handle_response(player, PlayerResponse::Disconnect),
        ConductAction::Deny
    );
    assert!(!runtime.can_enter_play(player));
    assert_eq!(
        runtime.handle_response(player, PlayerResponse::Acknowledge),
        ConductAction::Deny
    );

    // 帧级闭环：显示帧 → 客户端 Acknowledge 帧 → 放行
    let other = Uuid::from_u128(100);
    let frame = runtime.start_configuration(other).encode_frame().expect("show frame");
    let decoded = decode_frame_clientbound(&frame).expect("valid clientbound frame");
    assert_eq!(decoded.code_of_conduct, "Rules");
    let ack = encode_frame_serverbound(&ServerboundAcceptCodeOfConductPacket::INSTANCE);
    assert_eq!(
        runtime.handle_response(other, decode_client_response_frame(&ack).unwrap()),
        ConductAction::AllowPlay
    );
    assert!(runtime.can_enter_play(other));

    runtime.end_connection(other);
    // 已接受版本仍在存储中，重连不重复提示
    assert_eq!(runtime.start_configuration(other), ConductAction::AllowPlay);
}

#[test]
fn plugin_manifest_matches_static_mit_contract() {
    let manifest = QexedCodeOfConductPlugin::manifest();
    assert_eq!(manifest.id, QexedCodeOfConductPlugin::ID);
    assert_eq!(manifest.runtime, qexed_kernel::PluginRuntime::Static);
    assert_eq!(manifest.version, "0.1.0");
}
