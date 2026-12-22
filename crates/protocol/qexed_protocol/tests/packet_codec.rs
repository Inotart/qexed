//! qexed_protocol 中已声明数据包布局的 `Packet` / `PacketCodec` 真实编解码测试。
//!
//! 覆盖：手写包声明生成的布局实现 `Packet`；逐字段往返；多字段声明顺序的精确线格式；
//! 探针别名继承底层布局的 `Packet` 实现；占位类型不参与（compile_fail 见 crate 文档）。

use bytes::{Buf as _, Bytes, BytesMut};
use qexed_packet::{Packet, PacketCodec, PacketReader, PacketWriter};

fn encode<T: PacketCodec>(value: &T) -> Vec<u8> {
    let mut buf = BytesMut::new();
    let mut writer = PacketWriter::new(&mut buf);
    writer.serialize(value).unwrap();
    buf.to_vec()
}

fn decode<T: PacketCodec>(bytes: &[u8]) -> T {
    let mut cursor = Bytes::copy_from_slice(bytes);
    let mut reader = PacketReader::new(&mut cursor);
    let value = reader.deserialize().unwrap();
    assert_eq!(reader.buf.remaining(), 0, "decoder must consume all bytes");
    value
}

fn assert_packet<T: Packet>() {}

#[test]
fn declared_layouts_implement_packet() {
    use qexed_protocol::packets::{intention, keep_alive, status_response};
    use qexed_protocol::packets_generated::{intention as gen_intention, keep_alive as gen_keep_alive};

    assert_packet::<intention::IntentionLayout1>();
    assert_packet::<keep_alive::KeepAliveLayout1>();
    assert_packet::<status_response::StatusResponseLayout1>();

    // 版本别名与粘合层探针别名自动继承底层布局的 Packet 实现。
    assert_packet::<intention::Intention1_21_5HandshakeServerbound>();
    assert_packet::<gen_intention::PROBE_INTENTION_HANDSHAKE_SERVERBOUND_1_21_5>();
    assert_packet::<gen_keep_alive::PROBE_KEEP_ALIVE_PLAY_CLIENTBOUND_1_21_5>();
    assert_packet::<gen_keep_alive::PROBE_KEEP_ALIVE_PLAY_SERVERBOUND_1_21_5>();
    assert_packet::<gen_keep_alive::PROBE_KEEP_ALIVE_CONFIGURATION_CLIENTBOUND_1_21_5>();
    assert_packet::<gen_keep_alive::PROBE_KEEP_ALIVE_CONFIGURATION_SERVERBOUND_1_21_5>();
}

#[test]
fn intention_roundtrips_in_declaration_order() {
    use qexed_packet::net_types::VarInt;
    use qexed_protocol::packets::intention::Intention1_21_5HandshakeServerbound;

    let packet = Intention1_21_5HandshakeServerbound {
        protocol_version: VarInt(769),
        server_address: "localhost".to_string(),
        server_port: 25565,
        next_state: VarInt(2),
    };
    let bytes = encode(&packet);

    // wire：protocolVersion VarInt(769) = [0x81, 0x06]
    let mut expected = vec![0x81, 0x06];
    expected.push(0x09); // String 长度 VarInt
    expected.extend_from_slice(b"localhost");
    expected.extend_from_slice(&[0x63, 0xDD]); // u16 25565
    expected.push(0x02); // nextState VarInt(2)
    assert_eq!(bytes, expected);

    let decoded: Intention1_21_5HandshakeServerbound = decode(&bytes);
    assert_eq!(decoded.protocol_version, VarInt(769));
    assert_eq!(decoded.server_address, "localhost");
    assert_eq!(decoded.server_port, 25565);
    assert_eq!(decoded.next_state, VarInt(2));
}

#[test]
fn keep_alive_roundtrips_via_probe_alias() {
    use qexed_protocol::packets_generated::keep_alive::PROBE_KEEP_ALIVE_PLAY_CLIENTBOUND_1_21_5;

    let packet = PROBE_KEEP_ALIVE_PLAY_CLIENTBOUND_1_21_5 {
        id: 0x0102_0304_0506_0708,
    };
    let bytes = encode(&packet);
    assert_eq!(
        bytes,
        vec![0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08]
    );

    let decoded: PROBE_KEEP_ALIVE_PLAY_CLIENTBOUND_1_21_5 = decode(&bytes);
    assert_eq!(decoded.id, 0x0102_0304_0506_0708);
}

#[test]
fn status_response_roundtrips() {
    use qexed_protocol::packets::status_response::StatusResponse1_21_5StatusClientbound;

    let packet = StatusResponse1_21_5StatusClientbound {
        json_response: "{\"a\":1}".to_string(),
    };
    let bytes = encode(&packet);
    let mut expected = vec![0x07];
    expected.extend_from_slice(b"{\"a\":1}");
    assert_eq!(bytes, expected);

    let decoded: StatusResponse1_21_5StatusClientbound = decode(&bytes);
    assert_eq!(decoded.json_response, "{\"a\":1}");
}
