//! `StatusHooks` 行为测试：默认零变化、响应 JSON 改写、ping 回显改写。

use std::sync::Arc;

use qexed_network::{ConnectionState, Direction, PacketSink, PacketStream, Stage};
use qexed_packet::PacketReader;
use qexed_packet::PacketCodec;
use qexed_protocol::packets::pong_response::PongResponse1_20_2StatusClientbound;
use qexed_protocol::packets::status_response::StatusResponse1_20_2StatusClientbound;
use qexed_status::{NoopStatusHooks, ServerSettings, StatusHooks, handle_status, handle_status_with_hooks};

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

fn frame(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    encode_varint(payload.len() as i32, &mut out);
    out.extend_from_slice(payload);
    out
}

fn packet_id(name: &str, stage: Stage, direction: Direction) -> i32 {
    qexed_packet_id_table::protocol_id_of_packet(PROTOCOL as u32, stage, direction, name)
        .unwrap_or_else(|| panic!("missing packet {name}"))
}

fn status_request_frame() -> Vec<u8> {
    let id = packet_id("minecraft:status_request", Stage::Status, Direction::Serverbound);
    let mut payload = Vec::new();
    encode_varint(id, &mut payload);
    frame(&payload)
}

fn ping_request_frame(time: i64) -> Vec<u8> {
    let id = packet_id("minecraft:ping_request", Stage::Status, Direction::Serverbound);
    let mut payload = Vec::new();
    encode_varint(id, &mut payload);
    payload.extend_from_slice(&time.to_be_bytes());
    frame(&payload)
}

async fn read_frames(wire: Vec<u8>) -> Vec<(i32, Vec<u8>)> {
    let mut stream = PacketStream::with_connection_state(
        std::io::Cursor::new(wire),
        ConnectionState::new(PROTOCOL),
    );
    let mut out = Vec::new();
    while let Some(frame) = stream.read_packet().await.unwrap() {
        let (id, header_len) = qexed_network::split_packet_id(&frame).unwrap();
        out.push((id, frame[header_len..].to_vec()));
    }
    out
}

fn decode<T: PacketCodec>(payload: &[u8]) -> T {
    let mut slice = payload;
    let mut reader = PacketReader::new(&mut slice);
    reader.deserialize::<T>().unwrap()
}

fn settings() -> ServerSettings {
    ServerSettings {
        io_timeout: std::time::Duration::from_millis(200),
        ..ServerSettings::default()
    }
}

#[tokio::test]
async fn default_handle_status_behaves_as_before() {
    let state = ConnectionState::new(PROTOCOL);
    let input = status_request_frame();
    let mut packets = PacketStream::with_connection_state(std::io::Cursor::new(input), state.clone());
    let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());

    handle_status(&mut packets, &mut sink, &settings()).await.unwrap();
    let frames = read_frames(sink.into_inner()).await;
    assert_eq!(frames.len(), 1);
    let expected_id = packet_id("minecraft:status_response", Stage::Status, Direction::Clientbound);
    assert_eq!(frames[0].0, expected_id);
    let response: StatusResponse1_20_2StatusClientbound = decode(&frames[0].1);
    let json: serde_json::Value = serde_json::from_str(&response.json_response).unwrap();
    assert_eq!(json["players"]["online"], 0);
    assert_eq!(json["description"]["text"], settings().motd);
    assert!(json.get("modinfo").is_none());
}

struct TestHooks {
    seen_protocols: Arc<std::sync::Mutex<Vec<i32>>>,
}

impl StatusHooks for TestHooks {
    fn on_status_response(&self, protocol: i32, response: &mut serde_json::Value) {
        self.seen_protocols.lock().unwrap().push(protocol);
        response["players"]["online"] = serde_json::json!(5);
        response["modinfo"] = serde_json::json!({ "type": "FML", "version": "qexed-test" });
    }

    fn on_ping(&self, protocol: i32, time: &mut i64) {
        self.seen_protocols.lock().unwrap().push(protocol);
        *time += 1;
    }
}

#[tokio::test]
async fn hooks_rewrite_status_json_and_pong_time() {
    let state = ConnectionState::new(PROTOCOL);
    let mut input = status_request_frame();
    input.extend_from_slice(&ping_request_frame(12345));
    let mut packets = PacketStream::with_connection_state(std::io::Cursor::new(input), state.clone());
    let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());

    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let hooks = TestHooks {
        seen_protocols: seen.clone(),
    };
    handle_status_with_hooks(&mut packets, &mut sink, &settings(), &hooks)
        .await
        .unwrap();

    let frames = read_frames(sink.into_inner()).await;
    assert_eq!(frames.len(), 2);

    let response: StatusResponse1_20_2StatusClientbound = decode(&frames[0].1);
    let json: serde_json::Value = serde_json::from_str(&response.json_response).unwrap();
    assert_eq!(json["players"]["online"], 5);
    assert_eq!(json["modinfo"]["version"], "qexed-test");

    let pong: PongResponse1_20_2StatusClientbound = decode(&frames[1].1);
    assert_eq!(pong.time, 12346);
    assert_eq!(*seen.lock().unwrap(), vec![PROTOCOL, PROTOCOL]);
}

#[tokio::test]
async fn explicit_primary_version_overrides_status_while_default_echoes_client() {
    // 默认（未显式覆盖）：Status 仍按客户端协议回显版本名/协议号。
    let state = ConnectionState::new(PROTOCOL);
    let mut packets = PacketStream::with_connection_state(
        std::io::Cursor::new(status_request_frame()),
        state.clone(),
    );
    let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    handle_status(&mut packets, &mut sink, &settings()).await.unwrap();
    let frames = read_frames(sink.into_inner()).await;
    let response: StatusResponse1_20_2StatusClientbound = decode(&frames[0].1);
    let json: serde_json::Value = serde_json::from_str(&response.json_response).unwrap();
    assert_eq!(json["version"]["protocol"], PROTOCOL);
    assert_eq!(
        json["version"]["name"],
        qexed_protocol::game_version_of_protocol(PROTOCOL).unwrap()
    );

    // 插件显式设置主版本为 769（1.21.4）：客户端仍以 779 查询，Status 报告主版本。
    let version = qexed_protocol::ServerVersion::default_server();
    assert_eq!(version.set_primary(769).unwrap(), 769);
    let overridden = ServerSettings {
        server_version: Arc::new(version),
        ..settings()
    };
    let state = ConnectionState::new(PROTOCOL);
    let mut packets = PacketStream::with_connection_state(
        std::io::Cursor::new(status_request_frame()),
        state.clone(),
    );
    let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    handle_status(&mut packets, &mut sink, &overridden)
        .await
        .unwrap();
    let frames = read_frames(sink.into_inner()).await;
    let response: StatusResponse1_20_2StatusClientbound = decode(&frames[0].1);
    let json: serde_json::Value = serde_json::from_str(&response.json_response).unwrap();
    assert_eq!(json["version"]["protocol"], 769);
    assert_eq!(json["version"]["name"], "1.21.4");
    assert_eq!(json["description"]["text"], overridden.motd);
}

#[tokio::test]
async fn noop_hooks_match_default_behavior() {
    let state = ConnectionState::new(PROTOCOL);
    let mut input = status_request_frame();
    input.extend_from_slice(&ping_request_frame(77));
    let mut packets = PacketStream::with_connection_state(std::io::Cursor::new(input), state.clone());
    let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    handle_status_with_hooks(&mut packets, &mut sink, &settings(), &NoopStatusHooks)
        .await
        .unwrap();
    let frames = read_frames(sink.into_inner()).await;
    assert_eq!(frames.len(), 2);
    let pong: PongResponse1_20_2StatusClientbound = decode(&frames[1].1);
    assert_eq!(pong.time, 77);
}
