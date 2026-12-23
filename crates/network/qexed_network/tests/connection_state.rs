//! 共享 `ConnectionState` 的读写状态共享、真实加解密往返、阶段移交与幂等性测试。

use std::io::Cursor;

use aes::Aes128;
use cfb8::{Decryptor, Encryptor, cipher::Array, cipher::KeyIvInit};
use qexed_network::error::TcpConnectError;
use qexed_network::{
    ConnectionState, Direction, PacketSend, PacketSink, PacketStream, ProtocolVersion,
    ProtocolVersionError, Stage,
};
use tokio::net::{TcpListener, TcpStream};

/// 测试用 AES-128-CFB8 密钥（旧实现同时作为 IV 使用）。
const SECRET: [u8; 16] = *b"qexed-test-key!!";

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

/// 未压缩、未加密的单帧：`VarInt(len) + payload`。
fn plain_frame(payload: &[u8]) -> Vec<u8> {
    let mut frame = Vec::new();
    encode_varint(payload.len() as i32, &mut frame);
    frame.extend_from_slice(payload);
    frame
}

/// AES-128-CFB8 参考实现（key = iv = `key`，关闭 padding）。
fn reference_cfb8(encrypt: bool, key: &[u8], data: &[u8]) -> Vec<u8> {
    reference_cfb8_iv(encrypt, key, key, data)
}

/// AES-128-CFB8 参考实现（key 与 iv 分离，关闭 padding）。
fn reference_cfb8_iv(encrypt: bool, key: &[u8], iv: &[u8], data: &[u8]) -> Vec<u8> {
    let key: Array<u8, cfb8::cipher::consts::U16> = Array::try_from(key).unwrap();
    let iv: Array<u8, cfb8::cipher::consts::U16> = Array::try_from(iv).unwrap();
    let mut out = data.to_vec();
    if encrypt {
        Encryptor::<Aes128>::new(&key, &iv).encrypt(&mut out);
    } else {
        Decryptor::<Aes128>::new(&key, &iv).decrypt(&mut out);
    }
    out
}

// 分方向加密测试用的四组 16 字节密钥/IV（均互不相同）。
const OUT_KEY: [u8; 16] = *b"server-to-client";
const OUT_IV: [u8; 16] = *b"outbound-iv-0001";
const IN_KEY: [u8; 16] = *b"client-to-server";
const IN_IV: [u8; 16] = *b"inbound-iv-00001";
const ALT_OUT_KEY: [u8; 16] = *b"alt-out-key-0001";
const ALT_OUT_IV: [u8; 16] = *b"alt-out-iv--0001";
const ALT_IN_KEY: [u8; 16] = *b"alt-in-key--0001";
const ALT_IN_IV: [u8; 16] = *b"alt-in-iv---0001";

#[test]
fn connection_state_is_send_sync_clone() {
    fn assert_send_sync<T: Send + Sync>() {}
    fn assert_clone<T: Clone>() {}
    assert_send_sync::<ConnectionState>();
    assert_clone::<ConnectionState>();

    // clone 必须共享同一份内部状态。
    let state = ConnectionState::server_default();
    let cloned = state.clone();
    cloned.set_max_packet_size(1234);
    assert_eq!(state.max_packet_size(), 1234);
    cloned.set_compression_threshold(32);
    assert_eq!(state.compression_threshold(), Some(32));
}

#[test]
fn connection_state_defaults_and_constructors() {
    for state in [
        ConnectionState::server_default(),
        ConnectionState::default(),
    ] {
        assert_eq!(state.protocol_version().get(), 779);
        assert_eq!(
            state.protocol_version().get(),
            qexed_network::DEFAULT_PROTOCOL_VERSION
        );
        assert!(!state.protocol_version().is_proxy());
        assert_eq!(state.effective_protocol(), Ok(779));
        assert_eq!(state.compression_threshold(), None);
        assert!(!state.is_compression_enabled());
        assert_eq!(state.max_packet_size(), 8 * 1024 * 1024);
        assert_eq!(
            state.max_packet_size(),
            qexed_network::state::MAX_PACKET_SIZE
        );
        assert!(!state.is_encryption_enabled());
    }

    let proxy = ConnectionState::proxy();
    assert_eq!(proxy.protocol_version().get(), -1);
    assert!(proxy.protocol_version().is_proxy());
    assert_eq!(
        proxy.effective_protocol(),
        Err(ProtocolVersionError::UnresolvedProxy)
    );

    let fixed = ConnectionState::new(777);
    assert_eq!(fixed.protocol_version().get(), 777);
    assert_eq!(fixed.effective_protocol(), Ok(777));
    assert_eq!(fixed.accept_client_protocol(777), Ok(777));
    assert_eq!(
        fixed.accept_client_protocol(775),
        Err(ProtocolVersionError::Incompatible {
            server: 777,
            client: 775
        })
    );
    assert_eq!(fixed.effective_protocol(), Ok(777));

    let invalid = ConnectionState::new(0);
    assert_eq!(
        invalid.effective_protocol(),
        Err(ProtocolVersionError::Invalid(0))
    );
}

#[test]
fn from_protocol_version_shares_existing_handle() {
    let handle = ProtocolVersion::new(775);
    let state = ConnectionState::from_protocol_version(handle.clone());
    assert_eq!(state.effective_protocol(), Ok(775));

    // 外部 handle 的修改对 state 立即可见。
    handle.set(776);
    assert_eq!(state.effective_protocol(), Ok(776));
    assert_eq!(state.protocol_version().get(), 776);

    // state 侧解析同样写回原 handle。
    let proxy_handle = ProtocolVersion::proxy();
    let state_from_proxy = ConnectionState::from_protocol_version(proxy_handle.clone());
    assert_eq!(state_from_proxy.accept_client_protocol(779), Ok(779));
    assert_eq!(proxy_handle.get(), 779);
    assert_eq!(state_from_proxy.effective_protocol(), Ok(779));

    // set_protocol_version 替换句柄后，共享同一 state 的另一侧看到新 handle 的变化。
    let mut sink = PacketSink::with_connection_state(Vec::new(), state_from_proxy.clone());
    let stream =
        PacketStream::with_connection_state(Cursor::new(Vec::<u8>::new()), state_from_proxy.clone());
    let replacement = ProtocolVersion::new(767);
    sink.set_protocol_version(replacement.clone());
    assert_eq!(state_from_proxy.effective_protocol(), Ok(767));
    assert_eq!(stream.effective_protocol(), Ok(767));
    replacement.set(775);
    assert_eq!(sink.effective_protocol(), Ok(775));
    assert_eq!(stream.effective_protocol(), Ok(775));
}

#[test]
fn sink_and_stream_share_compression_max_packet_size_and_protocol() {
    let state = ConnectionState::server_default();
    let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    let mut stream =
        PacketStream::with_connection_state(Cursor::new(Vec::<u8>::new()), state.clone());

    // 默认值两侧一致。
    assert_eq!(sink.compression_threshold(), None);
    assert_eq!(stream.compression_threshold(), None);
    assert!(!sink.is_compression_enabled());
    assert!(!stream.is_compression_enabled());
    assert_eq!(sink.max_packet_size(), 8 * 1024 * 1024);
    assert_eq!(stream.max_packet_size(), 8 * 1024 * 1024);

    // sink 修改 -> stream 立即看到。
    sink.set_compression_threshold(128);
    assert_eq!(sink.compression_threshold(), Some(128));
    assert_eq!(stream.compression_threshold(), Some(128));
    assert!(stream.is_compression_enabled());
    assert_eq!(state.compression_threshold(), Some(128));

    // stream 修改 -> sink 立即看到。
    stream.set_compression_threshold(64);
    assert_eq!(sink.compression_threshold(), Some(64));

    sink.set_compression(true);
    assert_eq!(stream.compression_threshold(), Some(0));
    assert!(stream.is_compression_enabled());

    stream.disable_compression();
    assert_eq!(sink.compression_threshold(), None);
    assert!(!sink.is_compression_enabled());

    stream.set_compression(true);
    assert!(sink.is_compression_enabled());
    assert_eq!(sink.compression_threshold(), Some(0));

    // 负阈值等价于关闭压缩（沿用旧 `(threshold >= 0).then_some(threshold)` 语义）。
    sink.set_compression_threshold(-5);
    assert!(!stream.is_compression_enabled());
    assert_eq!(stream.compression_threshold(), None);

    // max_packet_size 双向共享。
    sink.set_max_packet_size(1024);
    assert_eq!(stream.max_packet_size(), 1024);
    assert_eq!(state.max_packet_size(), 1024);
    stream.set_max_packet_size(2048);
    assert_eq!(sink.max_packet_size(), 2048);
    assert_eq!(state.max_packet_size(), 2048);

    // connection_state() 返回的句柄与两侧共享同一份状态。
    let sink_handle = sink.connection_state();
    let stream_handle = stream.connection_state();
    assert_eq!(sink_handle.protocol_version().get(), 779);
    sink_handle.set_max_packet_size(4096);
    assert_eq!(stream_handle.max_packet_size(), 4096);
    assert_eq!(sink.max_packet_size(), 4096);
    assert_eq!(stream.max_packet_size(), 4096);
}

#[test]
fn proxy_protocol_resolution_is_visible_on_both_sides() {
    // sink 侧解析 -> stream 可见。
    let state = ConnectionState::proxy();
    let sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    let stream = PacketStream::with_connection_state(Cursor::new(Vec::<u8>::new()), state.clone());
    assert_eq!(
        sink.effective_protocol(),
        Err(ProtocolVersionError::UnresolvedProxy)
    );
    assert_eq!(
        stream.effective_protocol(),
        Err(ProtocolVersionError::UnresolvedProxy)
    );

    assert_eq!(sink.accept_client_protocol(777), Ok(777));
    assert_eq!(stream.effective_protocol(), Ok(777));
    assert_eq!(sink.effective_protocol(), Ok(777));
    assert_eq!(stream.protocol_version().get(), 777);
    assert_eq!(state.protocol_version().get(), 777);
    // 已固定版本后，读侧再接受其它版本按不兼容拒绝，且不改变状态。
    assert_eq!(
        stream.accept_client_protocol(775),
        Err(ProtocolVersionError::Incompatible {
            server: 777,
            client: 775
        })
    );
    assert_eq!(state.effective_protocol(), Ok(777));

    // stream 侧解析 -> sink 可见。
    let state = ConnectionState::proxy();
    let sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    let stream = PacketStream::with_connection_state(Cursor::new(Vec::<u8>::new()), state.clone());
    assert_eq!(stream.accept_client_protocol(775), Ok(775));
    assert_eq!(sink.effective_protocol(), Ok(775));
    assert_eq!(sink.protocol_version().get(), 775);
    assert_eq!(state.effective_protocol(), Ok(775));

    let expected = qexed_packet_id_table::protocol_id_of_packet(
        775,
        Stage::Handshake,
        Direction::Serverbound,
        "minecraft:intention",
    )
    .expect("775 handshake intention must exist");
    assert_eq!(
        sink.packet_id("minecraft:intention", Stage::Handshake, Direction::Serverbound)
            .unwrap(),
        expected
    );
}

#[tokio::test]
async fn shared_compression_and_max_packet_size_take_effect_on_wire() {
    // 压缩阈值共享：sink 设置后，新建的 stream 无需重复 set 即可解压。
    let state = ConnectionState::server_default();
    let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    sink.set_compression_threshold(128);
    let payload: Vec<u8> = (0..512).map(|i| (i % 251) as u8).collect();
    sink.send_raw(&payload).await.unwrap();
    let wire = sink.into_inner();

    let (frame_len, header_len) = decode_varint(&wire);
    assert_eq!(frame_len as usize, wire.len() - header_len);
    let body = &wire[header_len..];
    let (data_len, used) = decode_varint(body);
    assert_eq!(data_len as usize, payload.len());
    assert!(
        used + 2 < payload.len(),
        "压缩后帧体应明显小于明文，实际 len={}",
        body.len()
    );

    let mut stream = PacketStream::with_connection_state(Cursor::new(wire.clone()), state.clone());
    assert_eq!(stream.compression_threshold(), Some(128));
    let decoded = stream.read_packet().await.unwrap().unwrap();
    assert_eq!(decoded.as_ref(), payload.as_slice());

    // 反例：未共享阈值的独立 stream 会把同一帧当未压缩数据解析，得不到原 payload。
    let mut independent = PacketStream::new(Cursor::new(wire));
    assert_eq!(independent.compression_threshold(), None);
    let wrong = independent.read_packet().await.unwrap().unwrap();
    assert_ne!(wrong.as_ref(), payload.as_slice());

    // 最大包长共享：sink 设置后 stream 立即看到并用于解码上限。
    let state = ConnectionState::server_default();
    let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    let mut stream =
        PacketStream::with_connection_state(Cursor::new(Vec::<u8>::new()), state.clone());
    sink.set_max_packet_size(16);
    assert_eq!(stream.max_packet_size(), 16);

    let err = sink.send_raw(vec![0u8; 32]).await.unwrap_err();
    assert!(matches!(
        err,
        TcpConnectError::PacketTooLarge { size: 32, max: 16 }
    ));

    // stream 侧读取超过共享上限的帧同样被拒绝。
    let mut oversized_stream =
        PacketStream::with_connection_state(Cursor::new(plain_frame(&[0u8; 32])), state.clone());
    let err = oversized_stream.read_packet().await.unwrap_err();
    assert!(matches!(
        err,
        TcpConnectError::PacketTooLarge { size: 32, max: 16 }
    ));

    // 任一侧放宽上限后，两侧同时生效，读写正常。
    stream.set_max_packet_size(1024);
    assert_eq!(sink.max_packet_size(), 1024);
    sink.send_raw(vec![0u8; 32]).await.unwrap();
    let wire = sink.into_inner();
    let mut reader = PacketStream::with_connection_state(Cursor::new(wire), state.clone());
    let packet = reader.read_packet().await.unwrap().unwrap();
    assert_eq!(packet.as_ref(), [0u8; 32].as_slice());
}

#[tokio::test]
async fn shared_encryption_roundtrip_matches_aes_128_cfb8_and_disable_restores_plaintext() {
    let state = ConnectionState::server_default();
    let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    let mut sink_observer = PacketSink::with_connection_state(Vec::new(), state.clone());
    let mut stream_observer =
        PacketStream::with_connection_state(Cursor::new(Vec::<u8>::new()), state.clone());

    assert!(!sink.is_encryption_enabled());
    assert!(!sink_observer.is_encryption_enabled());
    assert!(!stream_observer.is_encryption_enabled());
    assert!(!state.is_encryption_enabled());

    // 密钥长度校验沿用旧行为与错误类型，且失败不改变状态。
    let err = sink.enable_encryption(&[0u8; 15]).unwrap_err();
    assert!(matches!(
        err,
        TcpConnectError::InvalidEncryptionKeyLength { length: 15 }
    ));
    let err = state.enable_encryption(&[0u8; 17]).unwrap_err();
    assert!(matches!(
        err,
        TcpConnectError::InvalidEncryptionKeyLength { length: 17 }
    ));
    let err = stream_observer.set_encryption(&[]).unwrap_err();
    assert!(matches!(
        err,
        TcpConnectError::InvalidEncryptionKeyLength { length: 0 }
    ));
    assert!(!state.is_encryption_enabled());
    assert!(!sink.is_encryption_enabled());

    // sink 启用加密：读侧（共享 state）立即为启用。
    sink.enable_encryption(&SECRET).unwrap();
    assert!(sink.is_encryption_enabled());
    assert!(sink_observer.is_encryption_enabled());
    assert!(stream_observer.is_encryption_enabled());
    assert!(state.is_encryption_enabled());

    let payload1 = b"first encrypted payload".to_vec();
    let payload2: Vec<u8> = (0..300).map(|i| (i % 251) as u8).collect();
    sink.send_raw(&payload1).await.unwrap();
    sink.send_raw(&payload2).await.unwrap();
    let wire = sink.into_inner();

    let mut plain = plain_frame(&payload1);
    plain.extend_from_slice(&plain_frame(&payload2));

    // 密文不等于明文，且与独立 AES-128-CFB8（key = iv = SECRET）结果一致。
    assert_ne!(wire, plain);
    assert_eq!(wire.len(), plain.len(), "CFB8 不改变长度");
    let expected_wire = reference_cfb8(true, &SECRET, &plain);
    assert_eq!(wire, expected_wire);
    assert_eq!(reference_cfb8(false, &SECRET, &wire), plain);

    // 共享 state 的 stream 能正确解密并按序还原两帧（cipher 状态连续）。
    let mut stream = PacketStream::with_connection_state(Cursor::new(wire), state.clone());
    assert!(stream.is_encryption_enabled());
    assert_eq!(
        stream.read_packet().await.unwrap().unwrap().as_ref(),
        payload1.as_slice()
    );
    assert_eq!(
        stream.read_packet().await.unwrap().unwrap().as_ref(),
        payload2.as_slice()
    );
    assert!(stream.read_packet().await.unwrap().is_none());

    // stream 侧关闭加密：所有共享者立即看到 false。
    stream.disable_encryption();
    assert!(!stream.is_encryption_enabled());
    assert!(!state.is_encryption_enabled());
    assert!(!sink_observer.is_encryption_enabled());
    assert!(!stream_observer.is_encryption_enabled());

    // 关闭后明文往返正常（线上字节即明文帧）。
    sink_observer.send_raw(&payload1).await.unwrap();
    let plain_wire = sink_observer.into_inner();
    assert_eq!(plain_wire, plain_frame(&payload1));
    let mut plain_stream =
        PacketStream::with_connection_state(Cursor::new(plain_wire), state.clone());
    assert!(!plain_stream.is_encryption_enabled());
    assert_eq!(
        plain_stream.read_packet().await.unwrap().unwrap().as_ref(),
        payload1.as_slice()
    );
}

#[tokio::test]
async fn directional_encryption_roundtrips_with_distinct_direction_keys() {
    // 服务端：outbound = server_to_client，inbound = client_to_server。
    let server_state = ConnectionState::server_default();
    // 客户端：方向相反，outbound = client_to_server，inbound = server_to_client。
    let client_state = ConnectionState::server_default();

    assert!(!server_state.is_encryption_enabled());
    server_state
        .enable_encryption_directional(&OUT_KEY, &OUT_IV, &IN_KEY, &IN_IV)
        .unwrap();
    client_state
        .enable_encryption_directional(&IN_KEY, &IN_IV, &OUT_KEY, &OUT_IV)
        .unwrap();
    assert!(server_state.is_encryption_enabled());
    assert!(client_state.is_encryption_enabled());

    // 服务端 -> 客户端：线上字节必须是 outbound key/iv 的 AES-128-CFB8 结果。
    let mut server_sink = PacketSink::with_connection_state(Vec::new(), server_state.clone());
    let payload_a1 = b"server to client frame one".to_vec();
    let payload_a2: Vec<u8> = (0..257).map(|i| (i % 251) as u8).collect();
    server_sink.send_raw(&payload_a1).await.unwrap();
    server_sink.send_raw(&payload_a2).await.unwrap();
    let wire_to_client = server_sink.into_inner();

    let mut plain_a = plain_frame(&payload_a1);
    plain_a.extend_from_slice(&plain_frame(&payload_a2));
    assert_eq!(wire_to_client.len(), plain_a.len(), "CFB8 不改变长度");
    assert_eq!(
        wire_to_client,
        reference_cfb8_iv(true, &OUT_KEY, &OUT_IV, &plain_a)
    );
    // 仅用 inbound 密钥无法还原（确认方向密钥确实不同）。
    assert_ne!(
        reference_cfb8_iv(false, &IN_KEY, &IN_IV, &wire_to_client),
        plain_a
    );

    let mut client_stream =
        PacketStream::with_connection_state(Cursor::new(wire_to_client), client_state.clone());
    assert!(client_stream.is_encryption_enabled());
    assert_eq!(
        client_stream.read_packet().await.unwrap().unwrap().as_ref(),
        payload_a1.as_slice()
    );
    assert_eq!(
        client_stream.read_packet().await.unwrap().unwrap().as_ref(),
        payload_a2.as_slice()
    );
    assert!(client_stream.read_packet().await.unwrap().is_none());

    // 客户端 -> 服务端：线上字节必须是 inbound key/iv 的 AES-128-CFB8 结果。
    let mut client_sink = PacketSink::with_connection_state(Vec::new(), client_state.clone());
    let payload_b = b"client to server reply".to_vec();
    client_sink.send_raw(&payload_b).await.unwrap();
    let wire_to_server = client_sink.into_inner();
    assert_eq!(
        wire_to_server,
        reference_cfb8_iv(true, &IN_KEY, &IN_IV, &plain_frame(&payload_b))
    );

    let mut server_stream =
        PacketStream::with_connection_state(Cursor::new(wire_to_server), server_state.clone());
    assert_eq!(
        server_stream.read_packet().await.unwrap().unwrap().as_ref(),
        payload_b.as_slice()
    );
}

#[tokio::test]
async fn directional_encryption_validates_lengths_and_preserves_state() {
    let state = ConnectionState::server_default();

    // 四个参数分别校验；length 为第一个非法参数的长度。
    let cases: [(&[u8], &[u8], &[u8], &[u8], usize); 4] = [
        (&[0u8; 15], &OUT_IV, &IN_KEY, &IN_IV, 15),
        (&OUT_KEY, &[0u8; 17], &IN_KEY, &IN_IV, 17),
        (&OUT_KEY, &OUT_IV, &[], &IN_IV, 0),
        (&OUT_KEY, &OUT_IV, &IN_KEY, &[0u8; 15], 15),
    ];
    for (out_key, out_iv, in_key, in_iv, expected_len) in cases {
        let err = state
            .enable_encryption_directional(out_key, out_iv, in_key, in_iv)
            .unwrap_err();
        assert!(
            matches!(err, TcpConnectError::InvalidEncryptionKeyLength { length } if length == expected_len),
            "unexpected error: {err:?}"
        );
        assert!(!state.is_encryption_enabled(), "失败不得改变加密状态");
    }

    // 全部非法时报告第一个非法参数。
    let err = state
        .enable_encryption_directional(&[0u8; 1], &[0u8; 2], &[0u8; 3], &[0u8; 4])
        .unwrap_err();
    assert!(matches!(
        err,
        TcpConnectError::InvalidEncryptionKeyLength { length: 1 }
    ));

    // 已启用后传入非法长度：报错且不破坏原状态/密钥流。
    state
        .enable_encryption_directional(&OUT_KEY, &OUT_IV, &IN_KEY, &IN_IV)
        .unwrap();
    let err = state
        .enable_encryption_directional(&OUT_KEY, &OUT_IV, &IN_KEY, &[0u8; 12])
        .unwrap_err();
    assert!(matches!(
        err,
        TcpConnectError::InvalidEncryptionKeyLength { length: 12 }
    ));
    assert!(state.is_encryption_enabled());

    let frame = plain_frame(b"state preserved after invalid key");
    let wire = reference_cfb8_iv(true, &IN_KEY, &IN_IV, &frame);
    let mut stream = PacketStream::with_connection_state(Cursor::new(wire), state.clone());
    assert_eq!(
        stream.read_packet().await.unwrap().unwrap().as_ref(),
        b"state preserved after invalid key".as_slice()
    );
}

#[tokio::test]
async fn changing_one_direction_key_keeps_the_other_direction_working() {
    let state = ConnectionState::server_default();
    state
        .enable_encryption_directional(&OUT_KEY, &OUT_IV, &IN_KEY, &IN_IV)
        .unwrap();

    // 只更换 outbound key/iv（inbound 保持不变）：inbound 解密仍正常。
    state
        .enable_encryption_directional(&ALT_OUT_KEY, &ALT_OUT_IV, &IN_KEY, &IN_IV)
        .unwrap();

    let out_payload = b"outbound after outbound-only change".to_vec();
    let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    sink.send_raw(&out_payload).await.unwrap();
    let out_wire = sink.into_inner();
    assert_eq!(
        out_wire,
        reference_cfb8_iv(true, &ALT_OUT_KEY, &ALT_OUT_IV, &plain_frame(&out_payload))
    );

    let in_payload = b"inbound still uses original key".to_vec();
    let in_wire = reference_cfb8_iv(true, &IN_KEY, &IN_IV, &plain_frame(&in_payload));
    let mut stream = PacketStream::with_connection_state(Cursor::new(in_wire), state.clone());
    assert_eq!(
        stream.read_packet().await.unwrap().unwrap().as_ref(),
        in_payload.as_slice()
    );

    // 反向：只更换 inbound，outbound 仍按上一组 key/iv 输出且流位置从新 cipher 开始。
    state
        .enable_encryption_directional(&ALT_OUT_KEY, &ALT_OUT_IV, &ALT_IN_KEY, &ALT_IN_IV)
        .unwrap();
    let out_payload2 = b"outbound unchanged key material".to_vec();
    let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    sink.send_raw(&out_payload2).await.unwrap();
    let out_wire2 = sink.into_inner();
    assert_eq!(
        out_wire2,
        reference_cfb8_iv(
            true,
            &ALT_OUT_KEY,
            &ALT_OUT_IV,
            &plain_frame(&out_payload2)
        )
    );
    let in_payload2 = b"inbound switched to new key".to_vec();
    let in_wire2 = reference_cfb8_iv(true, &ALT_IN_KEY, &ALT_IN_IV, &plain_frame(&in_payload2));
    let mut stream = PacketStream::with_connection_state(Cursor::new(in_wire2), state.clone());
    assert_eq!(
        stream.read_packet().await.unwrap().unwrap().as_ref(),
        in_payload2.as_slice()
    );
}

#[tokio::test]
async fn directional_encryption_overrides_legacy_and_legacy_enable_is_noop() {
    let state = ConnectionState::server_default();
    state.enable_encryption(&SECRET).unwrap();

    // 分方向密钥覆盖旧共享密钥。
    state
        .enable_encryption_directional(&OUT_KEY, &OUT_IV, &IN_KEY, &IN_IV)
        .unwrap();
    assert!(state.is_encryption_enabled());

    let payload1 = b"first frame with directional keys".to_vec();
    let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    sink.send_raw(&payload1).await.unwrap();

    // 已启用时旧 enable_encryption 仍保持幂等：直接 Ok，不重置分方向 cipher。
    sink.enable_encryption(&SECRET).unwrap();
    state.enable_encryption(&SECRET).unwrap();
    state.set_encryption(&SECRET).unwrap();

    let payload2 = b"second frame continues directional stream".to_vec();
    sink.send_raw(&payload2).await.unwrap();
    let wire = sink.into_inner();

    let mut plain = plain_frame(&payload1);
    plain.extend_from_slice(&plain_frame(&payload2));
    assert_eq!(
        wire,
        reference_cfb8_iv(true, &OUT_KEY, &OUT_IV, &plain),
        "旧 enable_encryption 不得重置已安装的分方向 cipher"
    );
    assert_ne!(wire, reference_cfb8(true, &SECRET, &plain));

    // 读侧按 inbound 密钥可还原两帧（连续密钥流）。
    let in_wire = reference_cfb8_iv(true, &IN_KEY, &IN_IV, &plain);
    let mut stream = PacketStream::with_connection_state(Cursor::new(in_wire), state.clone());
    assert_eq!(
        stream.read_packet().await.unwrap().unwrap().as_ref(),
        payload1.as_slice()
    );
    assert_eq!(
        stream.read_packet().await.unwrap().unwrap().as_ref(),
        payload2.as_slice()
    );

    // disable 后旧 enable_encryption 恢复原有行为（key = iv = SECRET）。
    state.disable_encryption();
    assert!(!state.is_encryption_enabled());
    state.enable_encryption(&SECRET).unwrap();
    let payload3 = b"legacy shared secret after disable".to_vec();
    let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    sink.send_raw(&payload3).await.unwrap();
    let wire = sink.into_inner();
    assert_eq!(wire, reference_cfb8(true, &SECRET, &plain_frame(&payload3)));
}

#[tokio::test]
async fn repeated_enable_encryption_is_idempotent_and_preserves_cipher_state() {
    let state = ConnectionState::server_default();
    let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    let mut stream_probe =
        PacketStream::with_connection_state(Cursor::new(Vec::<u8>::new()), state.clone());

    sink.enable_encryption(&SECRET).unwrap();
    let payload1 = b"first frame before duplicate enable".to_vec();
    sink.send_raw(&payload1).await.unwrap();

    // 模拟 packets.enable + sink.enable 的多重调用：已启用必须直接 Ok 且不重置 cipher。
    sink.enable_encryption(&SECRET).unwrap();
    state.enable_encryption(&SECRET).unwrap();
    state.set_encryption(&SECRET).unwrap();
    stream_probe.enable_encryption(&SECRET).unwrap();
    stream_probe.set_encryption(&SECRET).unwrap();
    // 非法长度仍报旧错误，且不破坏已启用的加密状态。
    let err = state.enable_encryption(&[0u8; 15]).unwrap_err();
    assert!(matches!(
        err,
        TcpConnectError::InvalidEncryptionKeyLength { length: 15 }
    ));
    assert!(state.is_encryption_enabled());

    let payload2 = b"second frame after duplicate enable".to_vec();
    sink.send_raw(&payload2).await.unwrap();
    let wire = sink.into_inner();

    let mut plain = plain_frame(&payload1);
    plain.extend_from_slice(&plain_frame(&payload2));
    // 若重复调用重置了 cipher，两帧不会等于用同一初始密钥流连续加密的结果。
    assert_eq!(wire, reference_cfb8(true, &SECRET, &plain));
    assert_ne!(wire, plain);

    let mut stream = PacketStream::with_connection_state(Cursor::new(wire), state.clone());
    assert!(stream.is_encryption_enabled());
    assert_eq!(
        stream.read_packet().await.unwrap().unwrap().as_ref(),
        payload1.as_slice()
    );
    assert_eq!(
        stream.read_packet().await.unwrap().unwrap().as_ref(),
        payload2.as_slice()
    );
    assert!(stream.read_packet().await.unwrap().is_none());
}

#[tokio::test]
async fn stage_handoff_only_passes_connection_state() {
    // 阶段 A：配置压缩阈值、加密、最大包长，并解析代理协议、写出数据。
    let state = ConnectionState::proxy();
    let mut stage_a_sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    stage_a_sink.set_compression_threshold(64);
    stage_a_sink.enable_encryption(&SECRET).unwrap();
    stage_a_sink.set_max_packet_size(1024 * 1024);
    assert_eq!(stage_a_sink.accept_client_protocol(779), Ok(779));

    let payload: Vec<u8> = b"stage handoff payload ".repeat(16);
    assert!(payload.len() >= 64);
    stage_a_sink.send_raw(&payload).await.unwrap();
    let wire = stage_a_sink.into_inner();
    assert_ne!(wire, plain_frame(&payload));

    // 阶段 B：只拿到 state，不做任何 set。
    let stage_b_state = state.clone();
    let mut stage_b_stream =
        PacketStream::with_connection_state(Cursor::new(wire), stage_b_state.clone());
    assert_eq!(stage_b_stream.compression_threshold(), Some(64));
    assert_eq!(stage_b_stream.max_packet_size(), 1024 * 1024);
    assert!(stage_b_stream.is_encryption_enabled());
    assert_eq!(stage_b_stream.effective_protocol(), Ok(779));
    assert_eq!(
        stage_b_stream.read_packet().await.unwrap().unwrap().as_ref(),
        payload.as_slice()
    );

    // 阶段 B 的写侧同样只靠 state，无需重复设置即可用正确的压缩/加密/协议写出帧。
    let mut stage_b_sink = PacketSink::with_connection_state(Vec::new(), stage_b_state.clone());
    assert_eq!(stage_b_sink.compression_threshold(), Some(64));
    assert!(stage_b_sink.is_encryption_enabled());
    assert_eq!(stage_b_sink.effective_protocol(), Ok(779));

    let reply = b"stage b reply using shared state".to_vec(); // 32 bytes < threshold 64
    stage_b_sink.send_raw(&reply).await.unwrap();
    let reply_wire = stage_b_sink.into_inner();
    let mut reply_stream =
        PacketStream::with_connection_state(Cursor::new(reply_wire), stage_b_state.clone());
    assert_eq!(
        reply_stream.read_packet().await.unwrap().unwrap().as_ref(),
        reply.as_slice()
    );

    // 代理协议接力：阶段 A 的 stream 从 handshake 解析客户端版本并 accept，
    // 阶段 B 的 sink 只接收 state 即可按该版本查询包 ID。
    let declared = 775_i32;
    let mut handshake_body = Vec::new();
    encode_varint(0, &mut handshake_body);
    encode_varint(declared, &mut handshake_body);
    handshake_body.push(0);
    let mut hs_sink = PacketSink::new(Vec::new());
    hs_sink.send_raw(&handshake_body).await.unwrap();
    let hs_wire = hs_sink.into_inner();

    let proxy_state = ConnectionState::proxy();
    let mut stage_a_stream =
        PacketStream::with_connection_state(Cursor::new(hs_wire), proxy_state.clone());
    assert_eq!(
        stage_a_stream.effective_protocol(),
        Err(ProtocolVersionError::UnresolvedProxy)
    );
    let handshake_payload = stage_a_stream.read_packet().await.unwrap().unwrap();
    let (packet_id, used) = decode_varint(&handshake_payload[..]);
    assert_eq!(packet_id, 0);
    let (client_protocol, _) = decode_varint(&handshake_payload[used..]);
    assert_eq!(client_protocol, declared);
    assert_eq!(
        stage_a_stream.accept_client_protocol(client_protocol),
        Ok(declared)
    );

    let stage_b_sink = PacketSink::with_connection_state(Vec::new(), proxy_state.clone());
    assert_eq!(stage_b_sink.effective_protocol(), Ok(declared as u32));
    let expected = qexed_packet_id_table::protocol_id_of_packet(
        declared as u32,
        Stage::Handshake,
        Direction::Serverbound,
        "minecraft:intention",
    )
    .expect("775 handshake intention must exist");
    assert_eq!(
        stage_b_sink
            .packet_id(
                "minecraft:intention",
                Stage::Handshake,
                Direction::Serverbound
            )
            .unwrap(),
        expected
    );
}

#[tokio::test]
async fn packet_send_shares_state_over_real_tcp() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let connect_task = tokio::spawn(async move { TcpStream::connect(addr).await.unwrap() });
    let (server_stream, _) = listener.accept().await.unwrap();
    let peer = connect_task.await.unwrap();

    // 服务端写半连接 -> 对端读半连接，模拟真实 TCP 上的发送/接收；
    // 两端在测试中共享同一个 ConnectionState（真实部署里由同一连接对象持有）。
    let (_server_read_half, server_write_half) = tokio::io::split(server_stream);
    let (peer_read_half, _peer_write_half) = tokio::io::split(peer);

    let state = ConnectionState::proxy();
    let mut send = PacketSend::with_connection_state(server_write_half, 256, state.clone());
    let mut stream = PacketStream::with_connection_state(peer_read_half, state.clone());

    // 构造时保存的默认阈值不立即开启压缩（保持 PacketSend::new 旧语义）。
    assert!(!send.is_compression_enabled());
    assert_eq!(stream.compression_threshold(), None);
    assert_eq!(send.connection_state().compression_threshold(), None);

    // set_compression(true) 使用 saved default 256，并通过共享 state 同步到读侧。
    send.set_compression(true);
    assert!(send.is_compression_enabled());
    assert_eq!(state.compression_threshold(), Some(256));
    assert_eq!(stream.compression_threshold(), Some(256));

    // 开启状态下修改阈值：两侧立即可见。
    send.set_compression_threshold(128);
    assert_eq!(stream.compression_threshold(), Some(128));
    assert_eq!(state.compression_threshold(), Some(128));

    // 读侧关闭压缩：写侧立即可见；未启用时 set_compression_threshold 只保存默认值。
    stream.disable_compression();
    assert!(!send.is_compression_enabled());
    send.set_compression_threshold(64);
    assert!(!send.is_compression_enabled());
    assert_eq!(state.compression_threshold(), None);

    // 代理协议通过 PacketSend 解析，读侧立即可见。
    assert_eq!(
        send.effective_protocol(),
        Err(ProtocolVersionError::UnresolvedProxy)
    );
    assert_eq!(
        stream.effective_protocol(),
        Err(ProtocolVersionError::UnresolvedProxy)
    );
    assert_eq!(send.accept_client_protocol(777), Ok(777));
    assert_eq!(stream.effective_protocol(), Ok(777));
    assert_eq!(state.effective_protocol(), Ok(777));

    // 通过 PacketSend 启用加密：读侧立即为启用。
    send.enable_encryption(&SECRET).unwrap();
    assert!(send.is_encryption_enabled());
    assert!(stream.is_encryption_enabled());
    assert!(state.is_encryption_enabled());

    // 第一帧：压缩开启（阈值 0，确保 payload 被 zlib 压缩）+ 加密。
    send.set_compression(false);
    send.set_compression_threshold(0);
    send.set_compression(true); // saved default = 0
    assert_eq!(stream.compression_threshold(), Some(0));

    let payload1: Vec<u8> = (0..400).map(|i| (i % 251) as u8).collect();
    send.send_raw(&payload1).await.unwrap();
    send.flush().await.unwrap();
    // 对端 PacketStream 无需任何 set，按共享 state（阈值 0 + 加密）读取并还原压缩帧。
    assert_eq!(
        stream.read_packet().await.unwrap().unwrap().as_ref(),
        payload1.as_slice()
    );

    // 第二帧：关闭压缩，仅加密。
    send.set_compression(false);
    assert_eq!(stream.compression_threshold(), None);
    let payload2 = b"plaintext but encrypted over tcp".to_vec();
    send.send_raw(&payload2).await.unwrap();
    send.flush().await.unwrap();
    assert_eq!(
        stream.read_packet().await.unwrap().unwrap().as_ref(),
        payload2.as_slice()
    );

    // 读侧关闭加密后 PacketSend 立即可见，后续写出明文。
    stream.disable_encryption();
    assert!(!send.is_encryption_enabled());
    assert!(!state.is_encryption_enabled());
    send.send_raw(&payload2).await.unwrap();
    send.flush().await.unwrap();
    assert_eq!(
        stream.read_packet().await.unwrap().unwrap().as_ref(),
        payload2.as_slice()
    );

    // 最大包长同样经共享 state 从 PacketSend 传播到读侧。
    send.set_max_packet_size(2048);
    assert_eq!(stream.max_packet_size(), 2048);
    assert_eq!(state.max_packet_size(), 2048);
    let too_big = vec![0_u8; 4096];
    let err = send.send_raw(&too_big).await.unwrap_err();
    assert!(matches!(
        err,
        TcpConnectError::PacketTooLarge { size: 4096, max: 2048 }
    ));
    assert_eq!(stream.max_packet_size(), 2048);
}

fn hex_bytes(hex: &str) -> Vec<u8> {
    assert_eq!(hex.len() % 2, 0);
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

/// 由替换前加密实现的 `EVP_aes_128_cfb8`（`pad(false)`）对 `plain_frame(...)`
/// 生成的黄金密文，锁定替换后的字节级兼容（含分方向 key/iv）。
#[tokio::test]
async fn aes_128_cfb8_matches_known_answer_vectors() {
    let state = ConnectionState::server_default();
    state.enable_encryption(&SECRET).unwrap();
    let plain = b"qexed-cfb8-known-answer-test-vector-1234567890";
    let expected = hex_bytes(
        "c180c08689cf4bdb352dcc556c8968d94bf207e765bdbacb2e5812f728e175f0a73377a04c99c7203bea620b85dd0e",
    );
    let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    sink.send_raw(plain).await.unwrap();
    assert_eq!(sink.into_inner(), expected);
    let mut stream = PacketStream::with_connection_state(Cursor::new(expected), state);
    assert_eq!(stream.read_packet().await.unwrap().unwrap().as_ref(), plain);

    let directional = [
        (
            &OUT_KEY,
            &OUT_IV,
            b"directional-cfb8-outbound-known-answer-vector".as_slice(),
            "6329efd5a8a7354e7483d1c8e622208ceacc870c01676fd10798b8522df10a58486babb1cf56997dfc8f9582e497",
        ),
        (
            &IN_KEY,
            &IN_IV,
            b"directional-cfb8-inbound-known-answer-vector".as_slice(),
            "da92971da69cf475728e0022bbc14cb8067b2c3f223a4503d86b3d9e3207b8d1b7e393fa7d72655f4b17188aa1",
        ),
    ];
    for (key, iv, plain, expected_hex) in directional {
        let state = ConnectionState::server_default();
        state
            .enable_encryption_directional(key, iv, key, iv)
            .unwrap();
        let expected = hex_bytes(expected_hex);
        let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());
        sink.send_raw(plain).await.unwrap();
        assert_eq!(sink.into_inner(), expected);
        let mut stream = PacketStream::with_connection_state(Cursor::new(expected), state);
        assert_eq!(stream.read_packet().await.unwrap().unwrap().as_ref(), plain);
    }
}
