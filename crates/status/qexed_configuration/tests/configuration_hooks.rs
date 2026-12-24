//! `ConfigurationHooks` 行为测试：品牌改写、出站帧改写、入站帧观测与默认零变化。

use std::sync::{Arc, Mutex};
use std::time::Duration;

use qexed_configuration::{ConfigurationHooks, handle_configuration_with_hooks};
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

fn frame(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    encode_varint(payload.len() as i32, &mut out);
    out.extend_from_slice(payload);
    out
}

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
    frame(&payload)
}

#[derive(Default)]
struct TestHooks {
    outbound_names: Mutex<Vec<String>>,
    inbound_names: Mutex<Vec<String>>,
}

impl ConfigurationHooks for TestHooks {
    fn server_brand(&self) -> std::borrow::Cow<'_, str> {
        std::borrow::Cow::Borrowed("qexed-hook")
    }

    fn on_outbound_frame(&self, name: &str, payload: &mut Vec<u8>) {
        self.outbound_names.lock().unwrap().push(name.to_string());
        if name == "minecraft:custom_payload" {
            let mut replacement = Vec::new();
            write_string(&mut replacement, "acme:hook");
            write_string(&mut replacement, "hello");
            *payload = replacement;
        }
    }

    fn on_inbound_frame(&self, name: &str, _payload: &[u8]) {
        self.inbound_names.lock().unwrap().push(name.to_string());
    }
}

#[tokio::test]
async fn hooks_rewrite_outbound_frames_and_observe_inbound_frames() {
    let (client_io, server_io) = tokio::io::duplex(1 << 20);
    let (server_read, server_write) = tokio::io::split(server_io);
    let (client_read, mut client_write) = tokio::io::split(client_io);

    let hooks = Arc::new(TestHooks::default());
    let server_hooks = hooks.clone();
    let server = tokio::spawn(async move {
        let state = ConnectionState::new(PROTOCOL);
        let mut packets = PacketStream::with_connection_state(server_read, state.clone());
        let mut sink = PacketSink::with_connection_state(server_write, state);
        handle_configuration_with_hooks(
            &mut packets,
            &mut sink,
            &ServerSettings::default(),
            &GameProfile::default(),
            server_hooks.as_ref(),
        )
        .await
    });

    let mut client_packets = PacketStream::with_connection_state(
        client_read,
        ConnectionState::new(PROTOCOL),
    );
    let mut seen_names = Vec::new();
    let mut first_payload = None;
    let mut select_known_packs = Vec::new();
    encode_varint(1, &mut select_known_packs);
    write_string(&mut select_known_packs, "minecraft");
    write_string(&mut select_known_packs, "core");
    write_string(&mut select_known_packs, "26.4.1");

    loop {
        let frame = tokio::time::timeout(Duration::from_secs(5), client_packets.read_packet())
            .await
            .expect("timeout waiting for configuration frame")
            .expect("read error")
            .expect("eof before finish_configuration");
        let (id, header_len) = split_packet_id(&frame).unwrap();
        let name = packet_name_of_id(PROTOCOL as u32, Stage::Configuration, Direction::Clientbound, id)
            .unwrap_or("unknown")
            .to_string();
        let payload = frame[header_len..].to_vec();
        if first_payload.is_none() {
            first_payload = Some(payload.clone());
        }
        if name == "minecraft:select_known_packs" {
            client_write
                .write_all(&serverbound_frame(
                    "minecraft:select_known_packs",
                    &select_known_packs,
                ))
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
            seen_names.push(name);
            break;
        }
        seen_names.push(name);
    }

    server.await.unwrap().unwrap();

    // 客户端第一帧 custom_payload 被 hook 改写为 acme:hook / hello。
    let mut expected = Vec::new();
    write_string(&mut expected, "acme:hook");
    write_string(&mut expected, "hello");
    assert_eq!(first_payload.as_deref(), Some(expected.as_slice()));

    let outbound = hooks.outbound_names.lock().unwrap();
    assert_eq!(outbound.first().map(String::as_str), Some("minecraft:custom_payload"));
    assert!(outbound.iter().any(|name| name == "minecraft:update_tags"));
    assert!(outbound.iter().any(|name| name == "minecraft:finish_configuration"));
    let registry_frames = outbound
        .iter()
        .filter(|name| name.as_str() == "minecraft:registry_data")
        .count();
    assert_eq!(registry_frames, 34, "779 全量 34 个动态注册表");

    let inbound = hooks.inbound_names.lock().unwrap();
    assert!(inbound.iter().any(|name| name == "minecraft:select_known_packs"));
    assert!(inbound.iter().any(|name| name == "minecraft:finish_configuration"));

    assert_eq!(
        seen_names.last().map(String::as_str),
        Some("minecraft:finish_configuration")
    );
}

struct NoopHooks;

impl ConfigurationHooks for NoopHooks {}

#[tokio::test]
async fn default_brand_is_qexed_when_noop() {
    let (client_io, server_io) = tokio::io::duplex(1 << 20);
    let (server_read, server_write) = tokio::io::split(server_io);
    let (client_read, mut client_write) = tokio::io::split(client_io);

    let server = tokio::spawn(async move {
        let state = ConnectionState::new(PROTOCOL);
        let mut packets = PacketStream::with_connection_state(server_read, state.clone());
        let mut sink = PacketSink::with_connection_state(server_write, state);
        handle_configuration_with_hooks(
            &mut packets,
            &mut sink,
            &ServerSettings::default(),
            &GameProfile::default(),
            &NoopHooks,
        )
        .await
    });

    let mut client_packets =
        PacketStream::with_connection_state(client_read, ConnectionState::new(PROTOCOL));
    let first = tokio::time::timeout(Duration::from_secs(5), client_packets.read_packet())
        .await
        .expect("timeout")
        .expect("read error")
        .expect("eof");
    let (id, header_len) = split_packet_id(&first).unwrap();
    let name = packet_name_of_id(PROTOCOL as u32, Stage::Configuration, Direction::Clientbound, id)
        .unwrap();
    assert_eq!(name, "minecraft:custom_payload");
    let mut expected = Vec::new();
    write_string(&mut expected, "minecraft:brand");
    write_string(&mut expected, "qexed");
    assert_eq!(&first[header_len..], expected.as_slice());

    // 让服务端流程收尾（选择 core + 等 ack），避免后台任务悬挂。
    let mut select = Vec::new();
    encode_varint(1, &mut select);
    write_string(&mut select, "minecraft");
    write_string(&mut select, "core");
    write_string(&mut select, "26.4.1");
    let mut replied_select = false;
    loop {
        let frame = tokio::time::timeout(Duration::from_secs(5), client_packets.read_packet())
            .await
            .expect("timeout")
            .expect("read error")
            .expect("eof");
        let (id, _) = split_packet_id(&frame).unwrap();
        let name =
            packet_name_of_id(PROTOCOL as u32, Stage::Configuration, Direction::Clientbound, id)
                .unwrap_or("unknown");
        if name == "minecraft:select_known_packs" && !replied_select {
            client_write
                .write_all(&serverbound_frame("minecraft:select_known_packs", &select))
                .await
                .unwrap();
            client_write.flush().await.unwrap();
            replied_select = true;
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
}
