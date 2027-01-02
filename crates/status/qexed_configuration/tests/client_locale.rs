//! 779（26.4.1）`ServerboundClientInformationPacket` locale 解析、存储、查询与订阅测试。
//!
//! 覆盖：真实字节解析（`zh_cn` / `en_us`）、非法/截断帧安全回退 `en_us`、
//! `ConfigurationHooks::on_client_information` 与 `ClientLocaleRegistry` 订阅/查询，
//! 以及对既有 Configuration 流程的零回归。

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use qexed_configuration::{
    ClientLocaleKey, ClientLocaleRegistry, ConfigurationHooks, DEFAULT_CLIENT_LOCALE,
    client_locales, handle_configuration_with_client_locales, handle_configuration_with_hooks,
    normalize_client_locale, parse_client_information_locale,
};
use qexed_network::{
    ConnectionState, Direction, PacketSink, PacketStream, Stage, split_packet_id,
};
use qexed_packet::net_types::GameProfile;
use qexed_packet_id_table::{packet_name_of_id, protocol_id_of_packet};
use qexed_status::ServerSettings;
use tokio::io::AsyncWriteExt;

const PROTOCOL: i32 = 779;

fn encode_varint(value: i32, out: &mut Vec<u8>) {
    let mut value = value as u32;
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if value == 0 {
            break;
        }
    }
}

fn write_string(out: &mut Vec<u8>, text: &str) {
    encode_varint(text.len() as i32, out);
    out.extend_from_slice(text.as_bytes());
}

/// 26.4.1 `ClientInformation#<init>(FriendlyByteBuf)` 完整载荷。
fn client_information_payload(locale: &str) -> Vec<u8> {
    let mut body = Vec::new();
    write_string(&mut body, locale);
    body.push(8); // view_distance: i8
    encode_varint(0, &mut body); // chat_visibility: VarInt
    body.push(1); // chat_colors: bool
    body.push(0x7f); // skin_parts: u8
    encode_varint(1, &mut body); // main_hand: VarInt
    body.push(0); // text_filtering: bool
    body.push(1); // allow_server_listings: bool
    body
}

/// 构造长度前缀 + VarInt 包 ID + 载荷的真实服务端入站帧。
fn serverbound_frame(name: &str, body: &[u8]) -> Vec<u8> {
    let id = protocol_id_of_packet(
        PROTOCOL as u32,
        Stage::Configuration,
        Direction::Serverbound,
        name,
    )
    .unwrap_or_else(|| panic!("missing serverbound packet {name}"));
    let mut payload = Vec::new();
    encode_varint(id, &mut payload);
    payload.extend_from_slice(body);
    let mut frame = Vec::new();
    encode_varint(payload.len() as i32, &mut frame);
    frame.extend_from_slice(&payload);
    frame
}

#[derive(Default)]
struct RecordingHooks {
    locales_seen: Mutex<Vec<String>>,
    inbound_names: Mutex<Vec<String>>,
}

impl ConfigurationHooks for RecordingHooks {
    fn on_inbound_frame(&self, name: &str, _payload: &[u8]) {
        self.inbound_names.lock().unwrap().push(name.to_string());
    }

    fn on_client_information(&self, locale: &str) {
        self.locales_seen.lock().unwrap().push(locale.to_string());
    }
}

fn select_known_packs_ack() -> Vec<u8> {
    let mut body = Vec::new();
    encode_varint(1, &mut body);
    write_string(&mut body, "minecraft");
    write_string(&mut body, "core");
    write_string(&mut body, "26.4.1");
    serverbound_frame("minecraft:select_known_packs", &body)
}

/// 驱动完整 779 Configuration 流程；`early_frames` 随 select_known_packs 一起发送，
/// `late_frames` 随 finish_configuration ack 一起发送。返回服务端出站包名序列。
async fn drive_flow(
    hooks: Arc<RecordingHooks>,
    locales: &ClientLocaleRegistry,
    early_frames: Vec<Vec<u8>>,
    late_frames: Vec<Vec<u8>>,
) -> Vec<String> {
    let (client_io, server_io) = tokio::io::duplex(1 << 20);
    let (server_read, server_write) = tokio::io::split(server_io);
    let (client_read, mut client_write) = tokio::io::split(client_io);

    let server_locales = locales.clone();
    let server = tokio::spawn(async move {
        handle_configuration_with_client_locales(
            &mut PacketStream::with_connection_state(server_read, ConnectionState::new(PROTOCOL)),
            &mut PacketSink::with_connection_state(server_write, ConnectionState::new(PROTOCOL)),
            &ServerSettings::default(),
            &GameProfile::default(),
            hooks.as_ref(),
            &server_locales,
        )
        .await
    });

    let mut client_packets =
        PacketStream::with_connection_state(client_read, ConnectionState::new(PROTOCOL));
    let mut outbound = Vec::new();
    loop {
        let frame = tokio::time::timeout(Duration::from_secs(5), client_packets.read_packet())
            .await
            .expect("timeout waiting for configuration frame")
            .expect("read error")
            .expect("eof before finish_configuration");
        let (id, _) = split_packet_id(&frame).unwrap();
        let name = packet_name_of_id(
            PROTOCOL as u32,
            Stage::Configuration,
            Direction::Clientbound,
            id,
        )
        .unwrap_or("unknown")
        .to_string();
        match name.as_str() {
            "minecraft:select_known_packs" => {
                for extra in &early_frames {
                    client_write.write_all(extra).await.unwrap();
                }
                client_write
                    .write_all(&select_known_packs_ack())
                    .await
                    .unwrap();
                client_write.flush().await.unwrap();
            }
            "minecraft:finish_configuration" => {
                for extra in &late_frames {
                    client_write.write_all(extra).await.unwrap();
                }
                client_write
                    .write_all(&serverbound_frame("minecraft:finish_configuration", &[]))
                    .await
                    .unwrap();
                client_write.flush().await.unwrap();
                outbound.push(name);
                break;
            }
            _ => {}
        }
        outbound.push(name);
    }

    server.await.unwrap().unwrap();
    assert_eq!(
        outbound.iter().filter(|n| n.as_str() == "minecraft:registry_data").count(),
        34,
        "779 全量 34 个动态注册表"
    );
    assert_eq!(
        outbound.first().map(String::as_str),
        Some("minecraft:custom_payload")
    );
    assert!(outbound.iter().any(|n| n == "minecraft:update_tags"));
    outbound
}

#[test]
fn parse_779_client_information_payload_extracts_locale_and_rejects_truncation() {
    for locale in ["zh_cn", "en_us", "pt_br", "en"] {
        let payload = client_information_payload(locale);
        assert_eq!(parse_client_information_locale(&payload).unwrap(), locale);
        // 尾部扩展字节安全忽略，不误判为坏帧。
        let mut extended = payload.clone();
        extended.push(0x7f);
        assert_eq!(parse_client_information_locale(&extended).unwrap(), locale);
    }

    let full = client_information_payload("zh_cn");
    for cut in 0..full.len() {
        assert!(
            parse_client_information_locale(&full[..cut]).is_err(),
            "truncated at {cut} must be rejected"
        );
    }

    let mut bad_utf8 = Vec::new();
    encode_varint(2, &mut bad_utf8);
    bad_utf8.extend_from_slice(&[0xff, 0xfe]);
    bad_utf8.extend_from_slice(&full[full.len() - 7..]);
    assert!(parse_client_information_locale(&bad_utf8).is_err());
}

#[test]
fn invalid_or_empty_locale_falls_back_to_en_us() {
    for raw in [
        "",
        "a",
        "中文",
        "../etc/passwd",
        "en;us",
        " zh_cn",
        "zh_cn ",
        "a".repeat(17).as_str(),
    ] {
        assert_eq!(normalize_client_locale(raw), DEFAULT_CLIENT_LOCALE, "{raw:?}");
        assert_eq!(
            parse_client_information_locale(&client_information_payload(raw)).unwrap(),
            DEFAULT_CLIENT_LOCALE,
            "{raw:?}"
        );
    }
    assert_eq!(normalize_client_locale("zh_cn"), "zh_cn");
    assert_eq!(normalize_client_locale("en-US"), "en-US");
}

#[tokio::test]
async fn flow_records_and_notifies_locale_from_both_wait_loops() {
    let locales = ClientLocaleRegistry::new();
    let hooks = Arc::new(RecordingHooks::default());
    let key = ClientLocaleKey::uuid(GameProfile::default().uuid);

    let events = Arc::new(Mutex::new(Vec::new()));
    let events_clone = events.clone();
    let sub_id = locales.subscribe(move |key, locale| {
        events_clone.lock().unwrap().push((key.clone(), locale.to_string()));
    });
    assert_eq!(locales.subscriber_count(), 1);

    let early = serverbound_frame(
        "minecraft:client_information",
        &client_information_payload("zh_cn"),
    );
    let late = serverbound_frame(
        "minecraft:client_information",
        &client_information_payload("en_us"),
    );
    drive_flow(hooks.clone(), &locales, vec![early], vec![late]).await;

    assert_eq!(
        *hooks.locales_seen.lock().unwrap(),
        vec!["zh_cn".to_string(), "en_us".to_string()]
    );
    assert_eq!(locales.client_locale(key.clone()), "en_us");
    assert_eq!(locales.client_locale_opt(key.clone()), Some("en_us".to_string()));
    assert_eq!(locales.len(), 1);
    assert_eq!(locales.snapshot().len(), 1);
    assert_eq!(
        *events.lock().unwrap(),
        vec![
            (key.clone(), "zh_cn".to_string()),
            (key, "en_us".to_string()),
        ]
    );
    assert!(hooks.inbound_names.lock().unwrap().iter().any(
        |name| name == "minecraft:client_information"
    ));
    assert!(locales.unsubscribe(sub_id));
    assert_eq!(locales.subscriber_count(), 0);
}

#[tokio::test]
async fn malformed_and_empty_locale_frames_fall_back_safely() {
    let locales = ClientLocaleRegistry::new();
    let hooks = Arc::new(RecordingHooks::default());
    let key = ClientLocaleKey::uuid(GameProfile::default().uuid);

    // 截断帧（只有 locale 字段）直接忽略；空 locale 的合法帧归一化为 en_us。
    let mut truncated = Vec::new();
    write_string(&mut truncated, "zh_cn");
    let truncated_frame = serverbound_frame("minecraft:client_information", &truncated);
    let empty_locale_frame = serverbound_frame(
        "minecraft:client_information",
        &client_information_payload(""),
    );
    let late = serverbound_frame(
        "minecraft:client_information",
        &client_information_payload("pt_br"),
    );

    drive_flow(
        hooks.clone(),
        &locales,
        vec![truncated_frame, empty_locale_frame],
        vec![late],
    )
    .await;

    assert_eq!(
        *hooks.locales_seen.lock().unwrap(),
        vec![DEFAULT_CLIENT_LOCALE.to_string(), "pt_br".to_string()]
    );
    assert_eq!(locales.client_locale(key), "pt_br");
}

#[tokio::test]
async fn only_truncated_frame_keeps_default_en_us() {
    let locales = ClientLocaleRegistry::new();
    let hooks = Arc::new(RecordingHooks::default());
    let key = ClientLocaleKey::uuid(GameProfile::default().uuid);

    let truncated_frame = serverbound_frame("minecraft:client_information", &[0x05]);
    drive_flow(hooks.clone(), &locales, vec![truncated_frame], vec![]).await;

    assert!(hooks.locales_seen.lock().unwrap().is_empty());
    assert!(locales.client_locale_opt(key).is_none());
    assert_eq!(
        locales.client_locale(ClientLocaleKey::uuid(GameProfile::default().uuid)),
        DEFAULT_CLIENT_LOCALE
    );
}

#[tokio::test]
async fn no_client_information_preserves_flow_and_defaults_to_en_us() {
    let locales = ClientLocaleRegistry::new();
    let hooks = Arc::new(RecordingHooks::default());
    let key = ClientLocaleKey::uuid(GameProfile::default().uuid);

    drive_flow(hooks.clone(), &locales, vec![], vec![]).await;

    assert!(hooks.locales_seen.lock().unwrap().is_empty());
    assert_eq!(locales.client_locale(key), DEFAULT_CLIENT_LOCALE);
    assert!(
        hooks
            .inbound_names
            .lock()
            .unwrap()
            .iter()
            .any(|name| name == "minecraft:finish_configuration")
    );
}

#[tokio::test]
async fn default_handle_configuration_with_hooks_writes_global_registry() {
    let hooks = Arc::new(RecordingHooks::default());
    let key = ClientLocaleKey::uuid(GameProfile::default().uuid);
    let early = serverbound_frame(
        "minecraft:client_information",
        &client_information_payload("zh_cn"),
    );

    let (client_io, server_io) = tokio::io::duplex(1 << 20);
    let (server_read, server_write) = tokio::io::split(server_io);
    let (client_read, mut client_write) = tokio::io::split(client_io);
    let server_hooks = hooks.clone();
    let server = tokio::spawn(async move {
        handle_configuration_with_hooks(
            &mut PacketStream::with_connection_state(server_read, ConnectionState::new(PROTOCOL)),
            &mut PacketSink::with_connection_state(server_write, ConnectionState::new(PROTOCOL)),
            &ServerSettings::default(),
            &GameProfile::default(),
            server_hooks.as_ref(),
        )
        .await
    });

    let mut client_packets =
        PacketStream::with_connection_state(client_read, ConnectionState::new(PROTOCOL));
    loop {
        let frame = tokio::time::timeout(Duration::from_secs(5), client_packets.read_packet())
            .await
            .expect("timeout")
            .expect("read error")
            .expect("eof");
        let (id, _) = split_packet_id(&frame).unwrap();
        let name = packet_name_of_id(
            PROTOCOL as u32,
            Stage::Configuration,
            Direction::Clientbound,
            id,
        )
        .unwrap_or("unknown");
        if name == "minecraft:select_known_packs" {
            client_write.write_all(&early).await.unwrap();
            client_write
                .write_all(&select_known_packs_ack())
                .await
                .unwrap();
            client_write.flush().await.unwrap();
        }
        if name == "minecraft:finish_configuration" {
            client_write
                .write_all(&serverbound_frame("minecraft:finish_configuration", &[]))
                .await
                .unwrap();
            client_write.flush().await.unwrap();
            break;
        }
    }
    server.await.unwrap().unwrap();

    assert_eq!(client_locales().client_locale(key.clone()), "zh_cn");
    assert_eq!(*hooks.locales_seen.lock().unwrap(), vec!["zh_cn".to_string()]);
    client_locales().remove(&key);
}

#[test]
fn registry_query_by_peer_alias_and_unsubscribe() {
    let locales = ClientLocaleRegistry::new();
    let peer: SocketAddr = "127.0.0.1:25565".parse().unwrap();
    let uuid = "00000000-0000-0000-0000-000000000042";
    let key = ClientLocaleKey::uuid(uuid);

    assert!(locales.is_empty());
    assert_eq!(locales.client_locale(ClientLocaleKey::from(peer)), DEFAULT_CLIENT_LOCALE);

    locales.bind_peer(peer, uuid);
    locales.record(key.clone(), "zh_cn");
    assert_eq!(locales.client_locale(ClientLocaleKey::from(peer)), "zh_cn");
    assert_eq!(locales.client_locale(key.clone()), "zh_cn");

    let seen = Arc::new(Mutex::new(Vec::new()));
    let seen_clone = seen.clone();
    let sub_id = locales.subscribe(move |_, locale| {
        seen_clone.lock().unwrap().push(locale.to_string());
    });
    locales.record(key.clone(), "en_us");
    assert!(locales.unsubscribe(sub_id));
    locales.record(key.clone(), "fr_fr");
    assert_eq!(*seen.lock().unwrap(), vec!["en_us".to_string()]);
    assert_eq!(locales.client_locale(ClientLocaleKey::from(peer)), "fr_fr");

    locales.unbind_peer(&peer);
    assert_eq!(locales.client_locale(ClientLocaleKey::from(peer)), DEFAULT_CLIENT_LOCALE);
    assert_eq!(locales.remove(&key), Some("fr_fr".to_string()));
    assert!(locales.is_empty());
}
