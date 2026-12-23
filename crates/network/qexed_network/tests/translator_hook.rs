//! `PacketTranslator` 插件钩子真实行为测试：默认零回归、双向改写、
//! 压缩/加密组合顺序、`PacketSend` / `Stream` 路径与错误暴露。

use std::error::Error;
use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use aes::Aes128;
use bytes::BytesMut;
use cfb8::{Decryptor, Encryptor, cipher::Array, cipher::KeyIvInit};
use flate2::Compression;
use flate2::write::ZlibEncoder;
use qexed_network::error::TcpConnectError;
use qexed_network::{ConnectionState, PacketSend, PacketSink, PacketStream, PacketTranslator};
use qexed_packet::error::PacketError;
use qexed_packet::{Packet, PacketCodec, PacketReader, PacketWriter};
use tokio::net::{TcpListener, TcpStream};
use tokio_stream::StreamExt;

const SECRET: [u8; 16] = *b"qexed-test-key!!";
const OUT_KEY: [u8; 16] = *b"server-to-client";
const OUT_IV: [u8; 16] = *b"outbound-iv-0001";
const IN_KEY: [u8; 16] = *b"client-to-server";
const IN_IV: [u8; 16] = *b"inbound-iv-00001";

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

fn test_packet() -> TestPacket {
    TestPacket {
        tag: 7,
        value: 0x0102_0304,
    }
}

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

fn body_bytes(id: i32, packet: &TestPacket) -> Vec<u8> {
    let mut body = Vec::new();
    encode_varint(id, &mut body);
    body.push(packet.tag);
    body.extend_from_slice(&packet.value.to_be_bytes());
    body
}

fn plain_frame(payload: &[u8]) -> Vec<u8> {
    let mut frame = Vec::new();
    encode_varint(payload.len() as i32, &mut frame);
    frame.extend_from_slice(payload);
    frame
}

/// 与 `PacketSink::write_compressed_body` 对齐的参考压缩帧（阈值 0，必压缩）。
fn compressed_frame(payload: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(payload).unwrap();
    let compressed = encoder.finish().unwrap();
    let mut body = Vec::new();
    encode_varint(payload.len() as i32, &mut body);
    body.extend_from_slice(&compressed);
    plain_frame(&body)
}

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

/// 测试用转译器：把单字节 VarInt 包 ID 0x01 ↔ 0x02 互换，并记录调用次数。
#[derive(Debug, Clone)]
struct SwapTranslator {
    outbound_calls: Arc<AtomicUsize>,
    inbound_calls: Arc<AtomicUsize>,
    fail_outbound: bool,
    fail_inbound: bool,
}

impl SwapTranslator {
    fn normal() -> Self {
        Self {
            outbound_calls: Arc::new(AtomicUsize::new(0)),
            inbound_calls: Arc::new(AtomicUsize::new(0)),
            fail_outbound: false,
            fail_inbound: false,
        }
    }

    fn failing_outbound() -> Self {
        Self {
            fail_outbound: true,
            ..Self::normal()
        }
    }

    fn failing_inbound() -> Self {
        Self {
            fail_inbound: true,
            ..Self::normal()
        }
    }

    fn swap_id(frame: BytesMut) -> Result<Option<BytesMut>, Box<dyn Error + Send + Sync>> {
        let mut frame = frame;
        let swapped = match frame.first().copied() {
            Some(1) => 2,
            Some(2) => 1,
            Some(other) => return Err(format!("unexpected packet id byte: {other:#x}").into()),
            None => return Err("empty frame".into()),
        };
        frame[0] = swapped;
        Ok(Some(frame))
    }
}

impl PacketTranslator for SwapTranslator {
    fn translate_outbound(
        &self,
        frame: BytesMut,
    ) -> Result<Option<BytesMut>, Box<dyn Error + Send + Sync>> {
        self.outbound_calls.fetch_add(1, Ordering::SeqCst);
        if self.fail_outbound {
            return Err("outbound translation rejected".into());
        }
        Self::swap_id(frame)
    }

    fn translate_inbound(
        &self,
        frame: BytesMut,
    ) -> Result<Option<BytesMut>, Box<dyn Error + Send + Sync>> {
        self.inbound_calls.fetch_add(1, Ordering::SeqCst);
        if self.fail_inbound {
            return Err("inbound translation rejected".into());
        }
        Self::swap_id(frame)
    }
}

/// 丢弃包 ID 为 0x0A 的帧，其余原样透传。
#[derive(Debug, Clone, Default)]
struct DropTranslator {
    outbound_drops: Arc<AtomicUsize>,
    inbound_drops: Arc<AtomicUsize>,
}

impl PacketTranslator for DropTranslator {
    fn translate_outbound(
        &self,
        frame: BytesMut,
    ) -> Result<Option<BytesMut>, Box<dyn Error + Send + Sync>> {
        if frame.first() == Some(&0x0A) {
            self.outbound_drops.fetch_add(1, Ordering::SeqCst);
            return Ok(None);
        }
        Ok(Some(frame))
    }

    fn translate_inbound(
        &self,
        frame: BytesMut,
    ) -> Result<Option<BytesMut>, Box<dyn Error + Send + Sync>> {
        if frame.first() == Some(&0x0A) {
            self.inbound_drops.fetch_add(1, Ordering::SeqCst);
            return Ok(None);
        }
        Ok(Some(frame))
    }
}

#[tokio::test]
async fn default_without_translator_has_zero_behavior_change() {
    let state = ConnectionState::server_default();
    assert!(state.translator().is_none());

    let payload = [0x01_u8, 0xAA, 0xBB, 0xCC];
    let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    sink.send_raw(payload).await.unwrap();
    let wire = sink.into_inner();
    assert_eq!(wire, plain_frame(&payload));

    let mut stream = PacketStream::with_connection_state(std::io::Cursor::new(wire), state.clone());
    let packet = stream.read_packet().await.unwrap().unwrap();
    assert_eq!(packet.as_ref(), payload.as_slice());
    assert!(stream.read_packet().await.unwrap().is_none());
}

#[tokio::test]
async fn translator_rewrites_send_with_id_and_read_packet_and_can_be_cleared() {
    let translator = Arc::new(SwapTranslator::normal());
    let state = ConnectionState::server_default();
    state.set_translator(Some(translator.clone()));
    assert!(state.translator().is_some());

    let packet = test_packet();
    let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    sink.send_with_id(1, packet.clone()).await.unwrap();
    let wire = sink.into_inner();
    // 出站：明文 1 号包被转译成 2 号包后才封装帧。
    assert_eq!(
        wire,
        plain_frame(&body_bytes(2, &packet)),
        "send_with_id 应写出转译后的帧"
    );
    assert_eq!(translator.outbound_calls.load(Ordering::SeqCst), 1);

    // 入站：线上的 2 号包被转译回 1 号包。
    let mut stream = PacketStream::with_connection_state(
        std::io::Cursor::new(plain_frame(&body_bytes(2, &packet))),
        state.clone(),
    );
    let decoded = stream.read_packet().await.unwrap().unwrap();
    assert_eq!(
        decoded.as_ref(),
        body_bytes(1, &packet).as_slice(),
        "read_packet 应返回转译后的帧"
    );
    assert_eq!(translator.inbound_calls.load(Ordering::SeqCst), 1);

    // 已编码帧是逃生口，不经过转译钩子。
    let mut escape = PacketSink::with_connection_state(Vec::new(), state.clone());
    escape
        .send_encoded_frame(plain_frame(&body_bytes(1, &packet)))
        .await
        .unwrap();
    assert_eq!(escape.into_inner(), plain_frame(&body_bytes(1, &packet)));
    assert_eq!(translator.outbound_calls.load(Ordering::SeqCst), 1);

    // 清除后恢复默认直通。
    state.clear_translator();
    assert!(state.translator().is_none());
    let mut passthrough = PacketSink::with_connection_state(Vec::new(), state.clone());
    passthrough.send_with_id(1, packet.clone()).await.unwrap();
    assert_eq!(
        passthrough.into_inner(),
        plain_frame(&body_bytes(1, &packet))
    );
}

#[tokio::test]
async fn translation_runs_before_compression_encryption_and_after_decryption_decompression() {
    // 服务端（内部 779 语义 + translator）与客户端（无 translator）使用相同的压缩与方向密钥。
    let server_state = ConnectionState::server_default();
    server_state.set_translator(Some(Arc::new(SwapTranslator::normal())));
    server_state.set_compression_threshold(0);
    server_state
        .enable_encryption_directional(&OUT_KEY, &OUT_IV, &IN_KEY, &IN_IV)
        .unwrap();

    let client_state = ConnectionState::server_default();
    client_state.set_compression_threshold(0);
    client_state
        .enable_encryption_directional(&IN_KEY, &IN_IV, &OUT_KEY, &OUT_IV)
        .unwrap();

    let packet = test_packet();

    // 服务端 -> 客户端：先转译 1->2，再压缩、加长度前缀、AES 加密。
    let mut server_sink = PacketSink::with_connection_state(Vec::new(), server_state.clone());
    server_sink.send_with_id(1, packet.clone()).await.unwrap();
    let wire_to_client = server_sink.into_inner();

    let expected_plain = compressed_frame(&body_bytes(2, &packet));
    assert_eq!(
        wire_to_client,
        reference_cfb8_iv(true, &OUT_KEY, &OUT_IV, &expected_plain),
        "线上字节必须是「转译后 → 压缩 → 加密」的结果"
    );
    assert_ne!(wire_to_client, expected_plain, "线上必须是加密后的密文");
    assert_eq!(
        reference_cfb8_iv(false, &OUT_KEY, &OUT_IV, &wire_to_client),
        expected_plain
    );

    // 客户端按同样配置解密 + 解压后得到转译后的 2 号包。
    let mut client_stream = PacketStream::with_connection_state(
        std::io::Cursor::new(wire_to_client),
        client_state.clone(),
    );
    let decoded = client_stream.read_packet().await.unwrap().unwrap();
    assert_eq!(decoded.as_ref(), body_bytes(2, &packet).as_slice());

    // 客户端 -> 服务端：客户端发出 2 号包，服务端解密 + 解压后再转译为 1 号包。
    let mut client_sink = PacketSink::with_connection_state(Vec::new(), client_state.clone());
    client_sink.send_with_id(2, packet.clone()).await.unwrap();
    let wire_to_server = client_sink.into_inner();
    assert_eq!(
        wire_to_server,
        reference_cfb8_iv(true, &IN_KEY, &IN_IV, &compressed_frame(&body_bytes(2, &packet)))
    );

    let mut server_stream = PacketStream::with_connection_state(
        std::io::Cursor::new(wire_to_server),
        server_state.clone(),
    );
    let decoded = server_stream.read_packet().await.unwrap().unwrap();
    assert_eq!(
        decoded.as_ref(),
        body_bytes(1, &packet).as_slice(),
        "入站转译必须发生在解密与解压之后"
    );
}

#[tokio::test]
async fn packet_send_and_stream_poll_next_both_invoke_translator() {
    let translator = Arc::new(SwapTranslator::normal());
    let state = ConnectionState::server_default();
    state.set_translator(Some(translator.clone()));
    state.set_compression_threshold(0);
    state.enable_encryption(&SECRET).unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let connect_task = tokio::spawn(async move { TcpStream::connect(addr).await.unwrap() });
    let (server_stream, _) = listener.accept().await.unwrap();
    let peer = connect_task.await.unwrap();

    let (_server_read_half, server_write_half) = tokio::io::split(server_stream);
    let (peer_read_half, _peer_write_half) = tokio::io::split(peer);

    let mut send = PacketSend::with_connection_state(server_write_half, 0, state.clone());
    let mut stream = PacketStream::with_connection_state(peer_read_half, state.clone());
    let packet = test_packet();

    // PacketSend::send_with_id 经 send_raw 触发出站钩子。
    send.send_with_id(1, packet.clone()).await.unwrap();
    send.flush().await.unwrap();
    assert_eq!(translator.outbound_calls.load(Ordering::SeqCst), 1);

    // Stream::poll_next（tokio_stream::StreamExt::next）经 try_parse_packet 触发入站钩子。
    let received = stream.next().await.unwrap().unwrap();
    // 同一 translator 双向各交换一次，双次互换后回到 1 号包；调用计数证明钩子生效。
    assert_eq!(received.as_ref(), body_bytes(1, &packet).as_slice());
    assert_eq!(translator.inbound_calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn translator_error_is_exposed_and_write_side_emits_no_partial_frame() {
    let state = ConnectionState::server_default();
    state.set_translator(Some(Arc::new(SwapTranslator::failing_outbound())));
    let packet = test_packet();

    let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    let err = sink.send_with_id(1, packet).await.unwrap_err();
    match &err {
        TcpConnectError::Translation(msg) => {
            assert!(msg.contains("outbound translation rejected"), "{msg}");
        }
        other => panic!("unexpected error: {other:?}"),
    }
    assert!(err.to_string().contains("packet translation failed"));
    assert!(
        sink.into_inner().is_empty(),
        "转译失败时不得写出任何半帧"
    );

    // 入站错误同样经 TcpConnectError::Translation 暴露（read_packet 与 Stream 两条路径）。
    let state = ConnectionState::server_default();
    state.set_translator(Some(Arc::new(SwapTranslator::failing_inbound())));
    let wire = plain_frame(&body_bytes(2, &test_packet()));
    let mut stream =
        PacketStream::with_connection_state(std::io::Cursor::new(wire.clone()), state.clone());
    let err = stream.read_packet().await.unwrap_err();
    assert!(
        matches!(&err, TcpConnectError::Translation(msg) if msg.contains("inbound translation rejected")),
        "unexpected error: {err:?}"
    );

    let mut stream2 = PacketStream::with_connection_state(std::io::Cursor::new(wire), state);
    let err = stream2.next().await.unwrap().unwrap_err();
    assert!(matches!(err, TcpConnectError::Translation(_)));
}

#[tokio::test]
async fn translator_returning_none_writes_no_bytes_on_send_raw() {
    let translator = Arc::new(DropTranslator::default());
    let state = ConnectionState::server_default();
    state.set_translator(Some(translator.clone()));
    state.set_compression_threshold(0);
    state.enable_encryption(&SECRET).unwrap();

    let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    sink.send_raw([0x0A_u8, 0x01, 0x02]).await.unwrap();
    assert!(
        sink.get_ref().is_empty(),
        "转译返回 None 时不得写出任何字节（含长度前缀与加密帧）"
    );
    assert_eq!(translator.outbound_drops.load(Ordering::SeqCst), 1);

    sink.send_raw([0x01_u8, 0xAA]).await.unwrap();
    assert!(!sink.get_ref().is_empty());
    assert_eq!(translator.outbound_drops.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn translator_returning_none_skips_consecutive_inbound_frames() {
    let translator = Arc::new(DropTranslator::default());
    let state = ConnectionState::server_default();
    state.set_translator(Some(translator.clone()));

    let dropped = [0x0A_u8, 0x11];
    let kept = [0x01_u8, 0x22, 0x33];
    let mut wire = Vec::new();
    for _ in 0..2 {
        wire.extend_from_slice(&plain_frame(&dropped));
    }
    wire.extend_from_slice(&plain_frame(&kept));

    let mut stream = PacketStream::with_connection_state(std::io::Cursor::new(wire.clone()), state.clone());
    let packet = stream.read_packet().await.unwrap().unwrap();
    assert_eq!(packet.as_ref(), kept.as_slice());
    assert!(stream.read_packet().await.unwrap().is_none());
    assert_eq!(translator.inbound_drops.load(Ordering::SeqCst), 2);

    let mut stream2 = PacketStream::with_connection_state(std::io::Cursor::new(wire), state);
    let packet = stream2.next().await.unwrap().unwrap();
    assert_eq!(packet.as_ref(), kept.as_slice());
    assert!(stream2.next().await.is_none());
}
