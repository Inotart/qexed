//! `PacketHook` 连接级包钩子测试：默认零回归、与 translator 的顺序、
//! 丢帧与错误暴露。

use std::error::Error;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bytes::BytesMut;
use qexed_network::error::TcpConnectError;
use qexed_network::{ConnectionState, PacketHook, PacketSink, PacketStream, PacketTranslator};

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

fn plain_frame(payload: &[u8]) -> Vec<u8> {
    let mut frame = Vec::new();
    encode_varint(payload.len() as i32, &mut frame);
    frame.extend_from_slice(payload);
    frame
}

fn map_first(mut frame: BytesMut, f: impl FnOnce(u8) -> u8) -> BytesMut {
    let first = f(frame[0]);
    frame[0] = first;
    frame
}

/// 出站 `id * 2`、入站 `id / 2`，并记录调用次数与最后一次输入/输出 id。
#[derive(Default)]
struct DoublingHook {
    outbound_calls: AtomicUsize,
    inbound_calls: AtomicUsize,
    drop_outbound: Option<u8>,
    drop_inbound: Option<u8>,
    fail: bool,
}

impl PacketHook for DoublingHook {
    fn on_outbound(
        &self,
        frame: BytesMut,
    ) -> Result<Option<BytesMut>, Box<dyn Error + Send + Sync>> {
        self.outbound_calls.fetch_add(1, Ordering::SeqCst);
        if self.fail {
            return Err("hook outbound boom".into());
        }
        if self.drop_outbound == Some(frame[0]) {
            return Ok(None);
        }
        Ok(Some(map_first(frame, |id| id.wrapping_mul(2))))
    }

    fn on_inbound(
        &self,
        frame: BytesMut,
    ) -> Result<Option<BytesMut>, Box<dyn Error + Send + Sync>> {
        self.inbound_calls.fetch_add(1, Ordering::SeqCst);
        if self.fail {
            return Err("hook inbound boom".into());
        }
        if self.drop_inbound == Some(frame[0]) {
            return Ok(None);
        }
        Ok(Some(map_first(frame, |id| id / 2)))
    }
}

/// 出站 `id + 10`、入站 `id - 10`。
struct AddTenTranslator {
    outbound_calls: AtomicUsize,
    inbound_calls: AtomicUsize,
}

impl AddTenTranslator {
    fn new() -> Self {
        Self {
            outbound_calls: AtomicUsize::new(0),
            inbound_calls: AtomicUsize::new(0),
        }
    }
}

impl PacketTranslator for AddTenTranslator {
    fn translate_outbound(
        &self,
        frame: BytesMut,
    ) -> Result<Option<BytesMut>, Box<dyn Error + Send + Sync>> {
        self.outbound_calls.fetch_add(1, Ordering::SeqCst);
        Ok(Some(map_first(frame, |id| id.wrapping_add(10))))
    }

    fn translate_inbound(
        &self,
        frame: BytesMut,
    ) -> Result<Option<BytesMut>, Box<dyn Error + Send + Sync>> {
        self.inbound_calls.fetch_add(1, Ordering::SeqCst);
        Ok(Some(map_first(frame, |id| id.wrapping_sub(10))))
    }
}

#[tokio::test]
async fn default_without_hook_has_zero_behavior_change() {
    let state = ConnectionState::server_default();
    assert!(state.packet_hook().is_none());

    let payload = [0x01_u8, 0xAA, 0xBB];
    let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    sink.send_raw(payload).await.unwrap();
    let wire = sink.into_inner();
    assert_eq!(wire, plain_frame(&payload));

    let mut stream = PacketStream::with_connection_state(std::io::Cursor::new(wire), state);
    let packet = stream.read_packet().await.unwrap().unwrap();
    assert_eq!(packet.as_ref(), payload.as_slice());
    assert!(stream.read_packet().await.unwrap().is_none());
}

#[tokio::test]
async fn hook_runs_before_translator_outbound_and_after_translator_inbound() {
    let hook = Arc::new(DoublingHook::default());
    let translator = Arc::new(AddTenTranslator::new());
    let state = ConnectionState::server_default();
    state.set_packet_hook(Some(hook.clone()));
    state.set_translator(Some(translator.clone()));

    // 出站：hook 1 -> 2，translator 2 -> 12。
    let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    sink.send_raw([1_u8, 0xAA]).await.unwrap();
    let wire = sink.into_inner();
    assert_eq!(wire, plain_frame(&[12, 0xAA]));
    assert_eq!(hook.outbound_calls.load(Ordering::SeqCst), 1);
    assert_eq!(translator.outbound_calls.load(Ordering::SeqCst), 1);

    // 入站：translator 12 -> 2，hook 2 -> 1。
    let mut stream = PacketStream::with_connection_state(std::io::Cursor::new(wire), state.clone());
    let decoded = stream.read_packet().await.unwrap().unwrap();
    assert_eq!(decoded.as_ref(), &[1_u8, 0xAA]);
    assert_eq!(translator.inbound_calls.load(Ordering::SeqCst), 1);
    assert_eq!(hook.inbound_calls.load(Ordering::SeqCst), 1);

    // 清除 hook 后仅剩 translator（1 -> 11 出站）。
    state.clear_packet_hook();
    assert!(state.packet_hook().is_none());
    let mut passthrough = PacketSink::with_connection_state(Vec::new(), state);
    passthrough.send_raw([1_u8, 0xAA]).await.unwrap();
    assert_eq!(passthrough.into_inner(), plain_frame(&[11, 0xAA]));
}

#[tokio::test]
async fn hook_can_drop_frames_in_both_directions() {
    let hook = Arc::new(DoublingHook {
        drop_outbound: Some(5),
        drop_inbound: Some(7),
        ..Default::default()
    });
    let state = ConnectionState::server_default();
    state.set_packet_hook(Some(hook));

    let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    sink.send_raw([5_u8, 0x01]).await.unwrap();
    assert!(sink.into_inner().is_empty(), "被出站钩子丢弃的帧不应写出");

    // 入站两帧：第一帧 7 被丢弃，第二帧 3 映射为 3/2=1 返回。
    let mut wire = plain_frame(&[7, 0x01]);
    wire.extend_from_slice(&plain_frame(&[3, 0x02]));
    let mut stream = PacketStream::with_connection_state(std::io::Cursor::new(wire), state);
    let decoded = stream.read_packet().await.unwrap().unwrap();
    assert_eq!(decoded.as_ref(), &[1_u8, 0x02]);
    assert!(stream.read_packet().await.unwrap().is_none());
}

#[tokio::test]
async fn hook_errors_surface_as_translation_errors() {
    let hook = Arc::new(DoublingHook {
        fail: true,
        ..Default::default()
    });
    let state = ConnectionState::server_default();
    state.set_packet_hook(Some(hook));

    let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    let err = sink.send_raw([1_u8]).await.unwrap_err();
    assert!(matches!(err, TcpConnectError::Translation(msg) if msg.contains("hook outbound boom")));

    let mut stream =
        PacketStream::with_connection_state(std::io::Cursor::new(plain_frame(&[1, 0xAA])), state);
    let err = stream.read_packet().await.unwrap_err();
    assert!(matches!(err, TcpConnectError::Translation(msg) if msg.contains("hook inbound boom")));
}
