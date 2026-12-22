//! qexed_network 协议版本与包 ID 查询行为测试。

use std::io::Cursor;

use bytes::Buf;
use qexed_network::error::TcpConnectError;
use qexed_network::{
    DEFAULT_GAME_VERSION, DEFAULT_PROTOCOL_VERSION, Direction, PROXY_PROTOCOL_VERSION, PacketSink,
    PacketStream, ProtocolVersion, ProtocolVersionError, Stage,
};
use qexed_packet::error::PacketError;
use qexed_packet::{Packet, PacketCodec, PacketReader, PacketWriter};

#[derive(Debug, Clone, Default)]
struct TestPacket {
    tag: u8,
    value: i32,
}

impl PacketCodec for TestPacket {
    fn serialize(&self, w: &mut PacketWriter) -> Result<(), PacketError> {
        self.tag.serialize(w)?;
        self.value.serialize(w)
    }

    fn deserialize(&mut self, r: &mut PacketReader) -> Result<(), PacketError> {
        self.tag.deserialize(r)?;
        self.value.deserialize(r)
    }
}

impl Packet for TestPacket {}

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

fn decode_varint(bytes: &[u8]) -> (i32, usize) {
    let mut value = 0_i32;
    for (position, byte) in bytes.iter().enumerate() {
        value |= ((byte & 0x7f) as i32) << (7 * position);
        if byte & 0x80 == 0 {
            return (value, position + 1);
        }
    }
    panic!("incomplete varint in {:?}", bytes);
}

fn test_packet() -> TestPacket {
    TestPacket {
        tag: 7,
        value: 0x0102_0304,
    }
}

fn body_bytes(id: i32, packet: &TestPacket) -> Vec<u8> {
    let mut body = Vec::new();
    encode_varint(id, &mut body);
    body.push(packet.tag);
    body.extend_from_slice(&packet.value.to_be_bytes());
    body
}

/// 把未压缩 payload 按 `VarInt(长度) + payload` 封装成单帧。
fn frame_bytes(payload: &[u8]) -> Vec<u8> {
    let mut frame = Vec::new();
    encode_varint(payload.len() as i32, &mut frame);
    frame.extend_from_slice(payload);
    frame
}

#[test]
fn default_protocol_version_is_server_26_4_1() {
    let version = ProtocolVersion::default();
    assert_eq!(version.get(), DEFAULT_PROTOCOL_VERSION);
    assert_eq!(version.get(), 779);
    assert_eq!(DEFAULT_GAME_VERSION, "26.4.1");
    assert!(!version.is_proxy());
    assert_eq!(version.effective_protocol(), Ok(779));

    let server_default = ProtocolVersion::server_default();
    assert_eq!(server_default.get(), 779);
    assert!(!server_default.is_proxy());
    assert_eq!(server_default.effective_protocol(), Ok(779));

    // 用真实 ID 表验证 779 即 26.4.1。
    assert_eq!(
        qexed_packet_id_table::game_version_of_protocol(779),
        Some("26.4.1")
    );
    assert!(qexed_packet_id_table::versions_of_protocol(779).contains(&"26.4.1"));
    assert!(qexed_packet_id_table::contains_protocol(779));
}

#[test]
fn proxy_version_is_unresolved_until_client_handshake() {
    let version = ProtocolVersion::proxy();
    assert_eq!(version.get(), PROXY_PROTOCOL_VERSION);
    assert_eq!(version.get(), -1);
    assert!(version.is_proxy());
    assert_eq!(
        version.effective_protocol(),
        Err(ProtocolVersionError::UnresolvedProxy)
    );
}

#[test]
fn proxy_version_resolves_for_shared_sink_and_stream() {
    let shared = ProtocolVersion::proxy();
    let sink = PacketSink::new(Vec::new()).with_protocol_version(shared.clone());
    let stream = PacketStream::with_protocol_version(
        Cursor::new(Vec::<u8>::new()),
        shared.clone(),
    );

    assert_eq!(
        sink.effective_protocol(),
        Err(ProtocolVersionError::UnresolvedProxy)
    );
    assert_eq!(
        stream.effective_protocol(),
        Err(ProtocolVersionError::UnresolvedProxy)
    );

    // 未解析时查询包 ID 必须以协议版本错误暴露给上层。
    let err = sink
        .packet_id(
            "minecraft:keep_alive",
            Stage::Play,
            Direction::Clientbound,
        )
        .unwrap_err();
    assert!(matches!(
        err,
        TcpConnectError::ProtocolVersion(ProtocolVersionError::UnresolvedProxy)
    ));

    // 上层处理 handshake 后调用一次 accept_client，读写两侧共享状态立即生效。
    assert_eq!(stream.accept_client_protocol(779), Ok(779));
    assert_eq!(shared.get(), 779);
    assert!(!shared.is_proxy());
    assert_eq!(sink.effective_protocol(), Ok(779));
    assert_eq!(stream.effective_protocol(), Ok(779));
    assert_eq!(sink.protocol_version().get(), 779);
    assert_eq!(stream.protocol_version().get(), 779);

    let expected = qexed_packet_id_table::protocol_id_of_packet(
        779,
        Stage::Play,
        Direction::Clientbound,
        "minecraft:keep_alive",
    )
    .expect("779 play clientbound keep_alive must exist");
    assert_eq!(
        sink.packet_id(
            "minecraft:keep_alive",
            Stage::Play,
            Direction::Clientbound
        )
        .unwrap(),
        expected
    );
    assert_eq!(sink.accept_client_protocol(779), Ok(779));
}

#[test]
fn proxy_follows_other_client_protocol_versions() {
    for client in [775_u32, 777, 767, 47] {
        let shared = ProtocolVersion::proxy();
        let sink = PacketSink::new(Vec::new()).with_protocol_version(shared.clone());
        assert_eq!(sink.accept_client_protocol(client as i32), Ok(client as i32));
        assert_eq!(shared.effective_protocol(), Ok(client));

        let expected = qexed_packet_id_table::protocol_id_of_packet(
            client,
            Stage::Handshake,
            Direction::Serverbound,
            "minecraft:intention",
        )
        .expect("handshake intention must exist in all protocols");
        assert_eq!(
            sink.packet_id(
                "minecraft:intention",
                Stage::Handshake,
                Direction::Serverbound
            )
            .unwrap(),
            expected
        );
        assert_eq!(expected, 0);
    }
}

#[test]
fn fixed_server_version_rejects_incompatible_client() {
    let version = ProtocolVersion::new(779);
    assert_eq!(
        version.accept_client(777),
        Err(ProtocolVersionError::Incompatible {
            server: 779,
            client: 777
        })
    );
    // 不改变状态。
    assert_eq!(version.get(), 779);
    assert_eq!(version.effective_protocol(), Ok(779));

    assert_eq!(version.accept_client(779), Ok(779));
    assert_eq!(version.get(), 779);

    // 非法客户端版本。
    assert_eq!(version.accept_client(0), Err(ProtocolVersionError::Invalid(0)));
    assert_eq!(version.accept_client(-1), Err(ProtocolVersionError::Invalid(-1)));
    assert_eq!(version.accept_client(-2), Err(ProtocolVersionError::Invalid(-2)));
    assert_eq!(version.get(), 779);

    // sink / stream 委托路径同样暴露错误，且不踢人、不改状态。
    let sink = PacketSink::new(Vec::new());
    assert_eq!(sink.protocol_version().get(), 779);
    let err = sink.accept_client_protocol(777).unwrap_err();
    assert_eq!(
        err,
        ProtocolVersionError::Incompatible {
            server: 779,
            client: 777
        }
    );
    assert_eq!(sink.effective_protocol(), Ok(779));
    let err = TcpConnectError::from(err);
    assert!(matches!(
        err,
        TcpConnectError::ProtocolVersion(ProtocolVersionError::Incompatible {
            server: 779,
            client: 777
        })
    ));
    assert!(err.to_string().contains("777"));
    assert!(err.to_string().contains("779"));

    let stream = PacketStream::new(Cursor::new(Vec::<u8>::new()));
    assert_eq!(stream.protocol_version().get(), 779);
    assert_eq!(
        stream.accept_client_protocol(777),
        Err(ProtocolVersionError::Incompatible {
            server: 779,
            client: 777
        })
    );
    assert_eq!(stream.accept_client_protocol(779), Ok(779));
    assert_eq!(stream.effective_protocol(), Ok(779));

    // 非法当前值在 effective_protocol 中暴露。
    let invalid = ProtocolVersion::new(0);
    assert_eq!(invalid.effective_protocol(), Err(ProtocolVersionError::Invalid(0)));
    let invalid2 = ProtocolVersion::new(-2);
    assert_eq!(invalid2.effective_protocol(), Err(ProtocolVersionError::Invalid(-2)));
}

#[test]
fn packet_id_lookup_reports_missing_and_invalid() {
    let mut sink = PacketSink::new(Vec::new());
    assert_eq!(sink.effective_protocol(), Ok(779));

    let err = sink
        .packet_id(
            "minecraft:definitely_not_a_real_packet",
            Stage::Play,
            Direction::Clientbound,
        )
        .unwrap_err();
    match &err {
        TcpConnectError::PacketIdNotFound {
            protocol,
            stage,
            direction,
            name,
        } => {
            assert_eq!(*protocol, 779);
            assert_eq!(stage, "play");
            assert_eq!(direction, "clientbound");
            assert_eq!(name, "minecraft:definitely_not_a_real_packet");
        }
        other => panic!("unexpected error: {other:?}"),
    }
    let display = err.to_string();
    assert!(display.contains("779"), "display: {display}");
    assert!(display.contains("play"), "display: {display}");
    assert!(display.contains("clientbound"), "display: {display}");
    assert!(
        display.contains("minecraft:definitely_not_a_real_packet"),
        "display: {display}"
    );

    // 真实包名放到错误阶段/方向也查不到。
    let err = sink
        .packet_id("minecraft:keep_alive", Stage::Handshake, Direction::Serverbound)
        .unwrap_err();
    assert!(matches!(
        err,
        TcpConnectError::PacketIdNotFound { .. }
    ));

    // 显式设置为非法协议值后，查询返回协议版本错误。
    sink.set_protocol_version(ProtocolVersion::new(-2));
    let err = sink
        .packet_id(
            "minecraft:keep_alive",
            Stage::Play,
            Direction::Clientbound,
        )
        .unwrap_err();
    assert!(matches!(
        err,
        TcpConnectError::ProtocolVersion(ProtocolVersionError::Invalid(-2))
    ));

    // 切回服务端默认版本后恢复正常。
    sink.set_protocol_version(ProtocolVersion::server_default());
    assert_eq!(sink.effective_protocol(), Ok(779));
}

#[test]
fn build_send_packet_prefixes_packet_id_varint() {
    let packet = test_packet();

    // 单字节 ID。
    let id = qexed_packet_id_table::protocol_id_of_packet(
        779,
        Stage::Play,
        Direction::Clientbound,
        "minecraft:keep_alive",
    )
    .expect("779 play clientbound keep_alive must exist");
    let bytes = PacketSink::<Vec<u8>>::build_send_packet(id, packet.clone()).unwrap();
    assert_eq!(bytes.as_ref(), body_bytes(id, &packet).as_slice());

    // 多字节 VarInt ID（300 -> ac 02）。
    let bytes = PacketSink::<Vec<u8>>::build_send_packet(300, packet.clone()).unwrap();
    assert_eq!(bytes.as_ref(), body_bytes(300, &packet).as_slice());
    assert_eq!(&bytes[..2], &[0xac, 0x02]);

    // 0 号包。
    let bytes = PacketSink::<Vec<u8>>::build_send_packet(0, packet.clone()).unwrap();
    assert_eq!(bytes.as_ref(), body_bytes(0, &packet).as_slice());
}

#[tokio::test]
async fn send_with_id_and_send_by_name_write_real_frames() {
    let packet = test_packet();

    // send_with_id
    let mut sink = PacketSink::new(Vec::new());
    sink.send_with_id(300, packet.clone()).await.unwrap();
    let wire = sink.into_inner();
    assert_eq!(wire, frame_bytes(&body_bytes(300, &packet)));

    // send(id, packet) 别名
    let mut sink = PacketSink::new(Vec::new());
    sink.send(5, packet.clone()).await.unwrap();
    assert_eq!(sink.into_inner(), frame_bytes(&body_bytes(5, &packet)));

    // send_by_name：ID 来自 779 的真实查询结果。
    let id = qexed_packet_id_table::protocol_id_of_packet(
        779,
        Stage::Play,
        Direction::Clientbound,
        "minecraft:keep_alive",
    )
    .expect("779 play clientbound keep_alive must exist");
    let mut sink = PacketSink::new(Vec::new());
    sink.send_by_name(
        "minecraft:keep_alive",
        Stage::Play,
        Direction::Clientbound,
        packet.clone(),
    )
    .await
    .unwrap();
    let wire = sink.into_inner();
    assert_eq!(wire, frame_bytes(&body_bytes(id, &packet)));

    // send_by_name 遇到未知包名：错误且不写出任何字节。
    let mut sink = PacketSink::new(Vec::new());
    let err = sink
        .send_by_name(
            "minecraft:no_such_packet",
            Stage::Play,
            Direction::Clientbound,
            packet.clone(),
        )
        .await
        .unwrap_err();
    assert!(matches!(err, TcpConnectError::PacketIdNotFound { .. }));
    assert!(sink.into_inner().is_empty());

    // send_by_name 遇到代理未解析：错误且不写出任何字节。
    let mut sink =
        PacketSink::new(Vec::new()).with_protocol_version(ProtocolVersion::proxy());
    let err = sink
        .send_by_name(
            "minecraft:keep_alive",
            Stage::Play,
            Direction::Clientbound,
            packet.clone(),
        )
        .await
        .unwrap_err();
    assert!(matches!(
        err,
        TcpConnectError::ProtocolVersion(ProtocolVersionError::UnresolvedProxy)
    ));
    assert!(sink.into_inner().is_empty());
}

#[tokio::test]
async fn proxy_handshake_read_on_stream_updates_shared_sink_ids() {
    // 客户端 handshake 帧：ID 0（minecraft:intention）+ 协议号 779 + 后续字段（此处用 0 占位）。
    let declared_protocol = 779_i32;
    let mut handshake_body = Vec::new();
    encode_varint(0, &mut handshake_body);
    encode_varint(declared_protocol, &mut handshake_body);
    handshake_body.push(0);

    let mut handshake_sink = PacketSink::new(Vec::new());
    handshake_sink.send_raw(&handshake_body).await.unwrap();
    let wire = handshake_sink.into_inner();

    let shared = ProtocolVersion::proxy();
    let mut stream =
        PacketStream::with_protocol_version(Cursor::new(wire), shared.clone());
    let mut sink = PacketSink::new(Vec::new()).with_protocol_version(shared.clone());

    // 读取前双方均未解析。
    assert_eq!(
        sink.effective_protocol(),
        Err(ProtocolVersionError::UnresolvedProxy)
    );

    // 读端真实解析出一帧 handshake payload。
    let mut payload = stream.read_packet().await.unwrap().unwrap();
    let (packet_id, used) = decode_varint(&payload[..]);
    payload.advance(used);
    assert_eq!(
        packet_id,
        qexed_packet_id_table::protocol_id_of_packet(
            declared_protocol as u32,
            Stage::Handshake,
            Direction::Serverbound,
            "minecraft:intention"
        )
        .unwrap()
    );
    let (client_protocol, used) = decode_varint(&payload[..]);
    payload.advance(used);
    assert_eq!(client_protocol, declared_protocol);

    // 上层业务用流侧 handle 接受客户端声明版本。
    assert_eq!(stream.accept_client_protocol(client_protocol), Ok(779));
    // 写侧共享同一 handle，立即按 779 取 ID 并写出真实帧。
    assert_eq!(sink.effective_protocol(), Ok(779));

    let packet = test_packet();
    sink.send_by_name(
        "minecraft:keep_alive",
        Stage::Play,
        Direction::Clientbound,
        packet.clone(),
    )
    .await
    .unwrap();
    let wire = sink.into_inner();
    let (frame_len, header_len) = decode_varint(&wire);
    assert_eq!(frame_len as usize, wire.len() - header_len);

    let id_779 = qexed_packet_id_table::protocol_id_of_packet(
        779,
        Stage::Play,
        Direction::Clientbound,
        "minecraft:keep_alive",
    )
    .unwrap();
    assert_eq!(&wire[header_len..], body_bytes(id_779, &packet).as_slice());
}
