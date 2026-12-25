//! `PlayHooks` 行为测试：enter/tick/clientbound/serverbound/exit 与默认零变化。

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use bytes::BytesMut;
use qexed_network::{
    split_packet_id, ConnectionState, Direction, PacketSink, PacketStream, Stage,
};
use qexed_packet::net_types::GameProfile;
use qexed_packet_id_table::{packet_name_of_id, protocol_id_of_packet};
use qexed_play::{handle_play, handle_play_with_hooks, NoopPlayHooks, PlayHooks};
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

fn settings(io_timeout: Duration) -> ServerSettings {
    ServerSettings {
        max_players: 20,
        io_timeout,
        ..Default::default()
    }
}

struct TestHooks {
    ticks: AtomicU64,
    exited: AtomicBool,
    saw_serverbound: AtomicBool,
}

impl PlayHooks for TestHooks {
    fn on_play_enter(
        &self,
        protocol: i32,
        _profile: &GameProfile,
        baseline: &mut Vec<(&'static str, Vec<u8>)>,
    ) {
        assert_eq!(protocol, PROTOCOL);
        // 追加一个 keep_alive，并由 on_clientbound 改写其载荷。
        baseline.push(("minecraft:keep_alive", vec![7_u8; 8]));
        // 追加一个 set_health，并由 on_clientbound 丢弃。
        baseline.push(("minecraft:set_health", vec![0_u8; 9]));
    }

    fn tick_interval(&self) -> Option<Duration> {
        Some(Duration::from_millis(20))
    }

    fn on_tick(
        &self,
        protocol: i32,
        tick: u64,
        _profile: &GameProfile,
    ) -> Vec<(&'static str, Vec<u8>)> {
        assert_eq!(protocol, PROTOCOL);
        self.ticks.store(tick, Ordering::SeqCst);
        vec![("minecraft:keep_alive", vec![tick as u8; 8])]
    }

    fn on_clientbound(&self, _protocol: i32, name: &str, payload: &mut Vec<u8>) -> bool {
        match name {
            "minecraft:set_health" => false,
            "minecraft:keep_alive" => {
                if payload.first() == Some(&7) {
                    payload.fill(99);
                }
                true
            }
            _ => true,
        }
    }

    fn on_serverbound(&self, _protocol: i32, _frame: &mut BytesMut) -> bool {
        self.saw_serverbound.store(true, Ordering::SeqCst);
        true
    }

    fn on_serverbound_reply(
        &self,
        protocol: i32,
        _profile: &GameProfile,
        frame: &mut BytesMut,
    ) -> Vec<(&'static str, Vec<u8>)> {
        assert_eq!(protocol, PROTOCOL);
        if frame.as_ref() == [0x1C, 0, 0, 0, 0, 0, 0, 0, 0] {
            vec![("minecraft:block_changed_ack", vec![42])]
        } else {
            Vec::new()
        }
    }

    fn on_play_exit(&self, protocol: i32) {
        assert_eq!(protocol, PROTOCOL);
        self.exited.store(true, Ordering::SeqCst);
    }
}

async fn read_frame(packets: &mut PacketStream<tokio::io::ReadHalf<tokio::io::DuplexStream>>) -> (String, Vec<u8>) {
    let frame = tokio::time::timeout(Duration::from_secs(2), packets.read_packet())
        .await
        .expect("timeout reading play frame")
        .expect("read error")
        .expect("unexpected eof");
    let (id, header_len) = split_packet_id(&frame).unwrap();
    let name = packet_name_of_id(
        PROTOCOL as u32,
        Stage::Play,
        Direction::Clientbound,
        id,
    )
    .unwrap_or("unknown")
    .to_string();
    (name, frame[header_len..].to_vec())
}

#[tokio::test]
async fn hooks_rewrite_baseline_drive_ticks_and_observe_exit() {
    let (client_io, server_io) = tokio::io::duplex(1 << 16);
    let (server_read, server_write) = tokio::io::split(server_io);
    let (client_read, mut client_write) = tokio::io::split(client_io);

    let hooks = Arc::new(TestHooks {
        ticks: AtomicU64::new(0),
        exited: AtomicBool::new(false),
        saw_serverbound: AtomicBool::new(false),
    });
    let server_hooks = hooks.clone();
    let server = tokio::spawn(async move {
        let state = ConnectionState::new(PROTOCOL);
        let mut packets = PacketStream::with_connection_state(server_read, state.clone());
        let mut sink = PacketSink::with_connection_state(server_write, state);
        handle_play_with_hooks(
            &mut packets,
            &mut sink,
            &GameProfile::default(),
            PROTOCOL,
            &settings(Duration::from_secs(5)),
            server_hooks.as_ref(),
        )
        .await
    });

    let mut client_packets =
        PacketStream::with_connection_state(client_read, ConnectionState::new(PROTOCOL));

    // 1) baseline：login，随后是 hook 追加并被改写的 keep_alive（99）；set_health 被丢弃。
    let (name, _) = read_frame(&mut client_packets).await;
    assert_eq!(name, "minecraft:login");
    let (name, payload) = read_frame(&mut client_packets).await;
    assert_eq!(name, "minecraft:keep_alive");
    assert_eq!(payload, vec![99_u8; 8]);

    // 2) 至少收到一个 tick 帧（keep_alive[tick]）。
    let (name, payload) = read_frame(&mut client_packets).await;
    assert_eq!(name, "minecraft:keep_alive");
    assert_eq!(payload.len(), 8);
    assert_eq!(payload[0], 1);
    assert!(hooks.ticks.load(Ordering::SeqCst) >= 1);

    // 3) 客户端发一帧任意 Play 包，触发 on_serverbound。
    let id = protocol_id_of_packet(
        PROTOCOL as u32,
        Stage::Play,
        Direction::Serverbound,
        "minecraft:keep_alive",
    )
    .unwrap();
    let mut payload = Vec::new();
    encode_varint(id, &mut payload);
    payload.extend_from_slice(&[0_u8; 8]);
    let mut framed = Vec::new();
    encode_varint(payload.len() as i32, &mut framed);
    framed.extend_from_slice(&payload);
    client_write.write_all(&framed).await.unwrap();
    client_write.flush().await.unwrap();

    // 等 on_serverbound 观测到。
    for _ in 0..50 {
        if hooks.saw_serverbound.load(Ordering::SeqCst) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(hooks.saw_serverbound.load(Ordering::SeqCst));

    // 3b) 入站帧的即时回复在下一个 tick 帧之前送达。
    let (name, payload) = read_frame(&mut client_packets).await;
    assert_eq!(name, "minecraft:block_changed_ack");
    assert_eq!(payload, vec![42]);

    // 4) 关闭写侧与读侧，服务端立即退出并回调 on_play_exit。
    drop(client_write);
    drop(client_packets);
    server.await.unwrap().unwrap();
    assert!(hooks.exited.load(Ordering::SeqCst));
}

#[tokio::test]
async fn noop_play_hooks_keep_single_login_and_timeout_exit() {
    let (client_io, server_io) = tokio::io::duplex(1 << 16);
    let (server_read, server_write) = tokio::io::split(server_io);
    let (client_read, client_write) = tokio::io::split(client_io);

    let server = tokio::spawn(async move {
        let state = ConnectionState::new(PROTOCOL);
        let mut packets = PacketStream::with_connection_state(server_read, state.clone());
        let mut sink = PacketSink::with_connection_state(server_write, state);
        handle_play(
            &mut packets,
            &mut sink,
            &GameProfile::default(),
            PROTOCOL,
            &settings(Duration::from_millis(100)),
        )
        .await
    });

    let mut client_packets =
        PacketStream::with_connection_state(client_read, ConnectionState::new(PROTOCOL));
    let (name, payload) = read_frame(&mut client_packets).await;
    assert_eq!(name, "minecraft:login");
    assert_eq!(payload.len(), 61);

    // 没有第二帧（不驱动 tick）。
    assert!(
        tokio::time::timeout(Duration::from_millis(60), client_packets.read_packet())
            .await
            .is_err(),
        "noop hooks must not emit extra frames"
    );

    // 空闲超时后正常返回。
    server.await.unwrap().unwrap();
    drop(client_write);

    // 直接验证 NoopPlayHooks 的 tick 配置为 None。
    assert!(NoopPlayHooks.tick_interval().is_none());
}
