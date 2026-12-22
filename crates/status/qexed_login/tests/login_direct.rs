//! `qexed_login` 直接调用测试（内存 duplex；door 入口已提前做协议校验，这里单独覆盖
//! `handle_login` 自身的 `supported_protocols` 校验与 `login_disconnect` 发送）。

use std::sync::Arc;
use std::time::Duration;

use qexed_auth::{AuthConfig, Authenticator};
use qexed_login::{LoginError, handle_login};
use qexed_network::{ConnectionState, Direction, PacketSink, PacketStream, Stage};
use qexed_packet::net_types::VarInt;
use qexed_packet::PacketReader;
use qexed_packet_id_table::protocol_id_of_packet;
use qexed_status::ServerSettings;

#[tokio::test]
async fn handle_login_rejects_unsupported_protocol_and_sends_login_disconnect() {
    use qexed_protocol::packets::login_disconnect::LoginDisconnect1_20_2LoginClientbound;

    let settings = ServerSettings {
        online_mode: false,
        supported_protocols: 779..=779,
        io_timeout: Duration::from_secs(2),
        ..Default::default()
    };
    let auth = Arc::new(Authenticator::new_mojang(AuthConfig::default()).unwrap());

    let (client_io, server_io) = tokio::io::duplex(4096);
    let (server_read, server_write) = tokio::io::split(server_io);
    let (client_read, client_write) = tokio::io::split(client_io);

    let server_state = ConnectionState::new(775);
    let mut packets = PacketStream::with_connection_state(server_read, server_state.clone());
    let mut sink = PacketSink::with_connection_state(server_write, server_state);

    let result = handle_login(&mut packets, &mut sink, &settings, &auth, None).await;
    match result {
        Err(LoginError::UnsupportedProtocol(775)) => {}
        other => panic!("expected UnsupportedProtocol(775), got {other:?}"),
    }

    // 客户端（独立 state，同样 775）读取 login_disconnect（id 由数据表查询决定）。
    let client_state = ConnectionState::new(775);
    let mut client_packets = PacketStream::with_connection_state(client_read, client_state);
    let frame = tokio::time::timeout(Duration::from_secs(2), client_packets.read_packet())
        .await
        .expect("timeout waiting for login_disconnect")
        .expect("read error")
        .expect("eof before login_disconnect");

    let mut slice: &[u8] = &frame;
    let mut reader = PacketReader::new(&mut slice);
    let id: VarInt = reader.deserialize().expect("packet id varint");
    let expected_id =
        protocol_id_of_packet(775, Stage::Login, Direction::Clientbound, "minecraft:login_disconnect")
            .expect("login_disconnect id at 775");
    assert_eq!(id.0, expected_id);

    let pkt: LoginDisconnect1_20_2LoginClientbound = reader.deserialize().expect("login_disconnect body");
    let json: serde_json::Value = serde_json::from_str(&pkt.reason).expect("JSON reason");
    assert_eq!(json["text"], "Unsupported protocol version");

    drop(client_write);
}
