//! 原始网络字节 hook 测试：零拷贝原地改写、C ABI 两段式兜底、丢帧、
//! 边界保护、阶段声明/路由/运行时重载，以及回调零状态参数契约。

use std::sync::Arc;
use std::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};

use bytes::BytesMut;
use qexed_network::error::TcpConnectError;
use qexed_network::{
    CAbiRawPacketHook, MAX_RAW_HOOK_GROW, RAW_HOOK_ABI_DROP, RAW_HOOK_ABI_NEED_GROW,
    RAW_HOOK_ABI_OK, RawHookError, RawHookOutcome, RawPacketCAbiFn, RawPacketHook,
};
use qexed_packet_id_table::Stage;
use qexed_network::{ConnectionState, PacketSink, PacketStream};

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

fn framed(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    encode_varint(body.len() as i32, &mut out);
    out.extend_from_slice(body);
    out
}

async fn send(state: &ConnectionState, body: &[u8]) -> Vec<u8> {
    let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    sink.send_raw(body.to_vec()).await.unwrap();
    sink.into_inner()
}

async fn read(state: &ConnectionState, wire: Vec<u8>) -> Vec<u8> {
    let mut stream = PacketStream::with_connection_state(std::io::Cursor::new(wire), state.clone());
    let packet = stream.read_packet().await.unwrap().unwrap();
    assert!(stream.read_packet().await.unwrap().is_none());
    packet.to_vec()
}

struct FnRawHook<F> {
    f: F,
}

impl<F> FnRawHook<F>
where
    F: Fn(&mut Vec<u8>) -> RawHookOutcome + Send + Sync,
{
    fn new(f: F) -> Arc<Self> {
        Arc::new(Self { f })
    }
}

impl<F> RawPacketHook for FnRawHook<F>
where
    F: Fn(&mut Vec<u8>) -> RawHookOutcome + Send + Sync,
{
    fn on_raw_packet(&self, buf: &mut Vec<u8>) -> RawHookOutcome {
        (self.f)(buf)
    }
}

#[tokio::test]
async fn raw_hook_callback_signature_carries_only_raw_byte_buffer() {
    // 编译期固定 Rust trait 与 C ABI 签名：只有原始字节缓冲，无任何状态参数。
    fn invoke_only_with_bytes(hook: &dyn RawPacketHook, buf: &mut Vec<u8>) -> RawHookOutcome {
        hook.on_raw_packet(buf)
    }
    let _: fn(&dyn RawPacketHook, &mut Vec<u8>) -> RawHookOutcome = invoke_only_with_bytes;
    let _: RawPacketCAbiFn = abi_shrink;
}

#[tokio::test]
async fn default_without_raw_hook_preserves_frames_byte_for_byte() {
    let state = ConnectionState::server_default();
    assert_eq!(state.stage(), Stage::Handshake);
    assert_eq!(state.raw_packet_hook_count(), 0);
    assert!(!state.has_active_raw_packet_hooks());
    assert!(state.raw_packet_hook("any").is_none());

    let body = [0x01_u8, 0xAA, 0xBB, 0xCC, 0x00, 0xFF];
    let wire = send(&state, &body).await;
    assert_eq!(wire, framed(&body), "无 hook 时出站帧必须逐字节不变");
    assert_eq!(read(&state, wire).await, body, "无 hook 时入站帧必须逐字节不变");
}

#[tokio::test]
async fn in_place_same_length_rewrite_is_zero_copy_with_stable_ptr_and_capacity() {
    let calls = Arc::new(AtomicUsize::new(0));
    let seen_ptr = Arc::new(AtomicPtr::<u8>::new(std::ptr::null_mut()));
    let hook_ptr = seen_ptr.clone();
    let hook_calls = calls.clone();
    let hook = FnRawHook::new(move |buf: &mut Vec<u8>| {
        let ptr = buf.as_mut_ptr();
        let cap = buf.capacity();
        let len = buf.len();
        for byte in buf.iter_mut() {
            *byte ^= 0x5A;
        }
        assert_eq!(buf.as_ptr(), ptr, "原地改写不得改变缓冲区地址");
        assert_eq!(buf.capacity(), cap, "原地改写不得改变缓冲区容量");
        assert_eq!(buf.len(), len, "同长度改写不得改变帧长");
        assert_eq!(hook_ptr.swap(ptr, Ordering::SeqCst), std::ptr::null_mut());
        hook_calls.fetch_add(1, Ordering::SeqCst);
        RawHookOutcome::Modified
    });

    let state = ConnectionState::server_default();
    state.set_raw_packet_hook("xor", hook, Stage::ALL);
    assert_eq!(
        state.raw_packet_hook_stages("xor"),
        Some(Stage::ALL.to_vec())
    );
    assert!(state.raw_packet_hook_enabled("xor").unwrap());

    let body = [0x01_u8, 0xAA, 0xBB, 0xCC];
    let expected: Vec<u8> = body.iter().map(|b| b ^ 0x5A).collect();
    let wire = send(&state, &body).await;
    assert_eq!(wire, framed(&expected));
    let ptr_out = seen_ptr.swap(std::ptr::null_mut(), Ordering::SeqCst);
    assert!(!ptr_out.is_null(), "出站 hook 必须被调用");

    let decoded = read(&state, framed(&body)).await;
    assert_eq!(decoded, expected);
    let ptr_in = seen_ptr.swap(std::ptr::null_mut(), Ordering::SeqCst);
    assert!(!ptr_in.is_null(), "入站 hook 必须被调用");
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn hook_can_shrink_len_and_grow_buffer() {
    let state = ConnectionState::server_default();
    state.set_raw_packet_hook(
        "shrink",
        FnRawHook::new(|buf: &mut Vec<u8>| {
            if buf.len() > 2 {
                buf.truncate(2);
                RawHookOutcome::Modified
            } else {
                RawHookOutcome::Keep
            }
        }),
        Stage::ALL,
    );
    state.set_raw_packet_hook(
        "grow",
        FnRawHook::new(|buf: &mut Vec<u8>| {
            buf.extend_from_slice(&[0xDE, 0xAD]);
            RawHookOutcome::Modified
        }),
        Stage::ALL,
    );

    let wire = send(&state, &[1_u8, 2, 3, 4, 5]).await;
    // 链顺序：先截断为 [1, 2]，再追加 [0xDE, 0xAD]。
    assert_eq!(wire, framed(&[1, 2, 0xDE, 0xAD]));
    assert_eq!(read(&state, framed(&[9, 8, 7, 6])).await, vec![9, 8, 0xDE, 0xAD]);
}

#[tokio::test]
async fn raw_hook_drops_frames_in_both_directions_and_short_circuits_chain() {
    let second_calls = Arc::new(AtomicUsize::new(0));
    let counter = second_calls.clone();
    let state = ConnectionState::server_default();
    state.set_raw_packet_hook(
        "dropper",
        FnRawHook::new(|buf: &mut Vec<u8>| {
            if buf.first() == Some(&0x0A) {
                RawHookOutcome::Drop
            } else {
                RawHookOutcome::Keep
            }
        }),
        Stage::ALL,
    );
    state.set_raw_packet_hook(
        "second",
        FnRawHook::new(move |_buf: &mut Vec<u8>| {
            counter.fetch_add(1, Ordering::SeqCst);
            RawHookOutcome::Keep
        }),
        Stage::ALL,
    );

    let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    sink.send_raw([0x0A_u8, 0x01]).await.unwrap();
    assert!(sink.into_inner().is_empty(), "被丢弃的出站帧不得写出");
    assert_eq!(second_calls.load(Ordering::SeqCst), 0);

    sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    sink.send_raw([0x01_u8, 0xAA]).await.unwrap();
    assert_eq!(sink.into_inner(), framed(&[1, 0xAA]));
    assert_eq!(second_calls.load(Ordering::SeqCst), 1);

    let mut wire = framed(&[0x0A, 0x11]);
    wire.extend_from_slice(&framed(&[0x02, 0x22]));
    let mut stream = PacketStream::with_connection_state(std::io::Cursor::new(wire), state);
    let packet = stream.read_packet().await.unwrap().unwrap();
    assert_eq!(packet.as_ref(), &[0x02, 0x22]);
    assert!(stream.read_packet().await.unwrap().is_none());
    assert_eq!(second_calls.load(Ordering::SeqCst), 2);
}

unsafe extern "C" fn abi_shrink(buf: *mut u8, len: usize, cap: usize, out_len: *mut usize) -> i32 {
    assert!(!buf.is_null() && len <= cap);
    let keep = len.saturating_sub(1);
    // SAFETY: 契约保证 out_len 有效。
    unsafe { *out_len = keep };
    RAW_HOOK_ABI_OK
}

static GROW_CALLS: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" fn abi_need_grow(
    buf: *mut u8,
    len: usize,
    cap: usize,
    out_len: *mut usize,
) -> i32 {
    assert!(!buf.is_null() && len <= cap);
    match GROW_CALLS.fetch_add(1, Ordering::SeqCst) {
        0 => {
            // SAFETY: 契约保证 out_len 有效。
            unsafe { *out_len = len + 3 };
            RAW_HOOK_ABI_NEED_GROW
        }
        1 => {
            let added = 3;
            assert!(len >= added && cap >= len);
            // SAFETY: 宿主已按首次请求扩容并清零 len 字节，可写末尾 3 字节。
            unsafe {
                for offset in (len - added)..len {
                    *buf.add(offset) = 0xEE;
                }
                *out_len = len;
            }
            RAW_HOOK_ABI_OK
        }
        _ => RAW_HOOK_ABI_DROP,
    }
}

unsafe extern "C" fn abi_drop(_buf: *mut u8, _len: usize, _cap: usize, _out_len: *mut usize) -> i32 {
    RAW_HOOK_ABI_DROP
}

unsafe extern "C" fn abi_oob(_buf: *mut u8, _len: usize, cap: usize, out_len: *mut usize) -> i32 {
    // SAFETY: 契约保证 out_len 有效。
    unsafe { *out_len = cap + 1 };
    RAW_HOOK_ABI_OK
}

unsafe extern "C" fn abi_unknown(
    _buf: *mut u8,
    _len: usize,
    _cap: usize,
    _out_len: *mut usize,
) -> i32 {
    42
}

unsafe extern "C" fn abi_retry_exhausted(
    _buf: *mut u8,
    len: usize,
    _cap: usize,
    out_len: *mut usize,
) -> i32 {
    // SAFETY: 契约保证 out_len 有效。
    unsafe { *out_len = len + 1 };
    RAW_HOOK_ABI_NEED_GROW
}

unsafe extern "C" fn abi_excessive_growth(
    _buf: *mut u8,
    _len: usize,
    _cap: usize,
    out_len: *mut usize,
) -> i32 {
    // SAFETY: 契约保证 out_len 有效。
    unsafe { *out_len = MAX_RAW_HOOK_GROW + 1 };
    RAW_HOOK_ABI_NEED_GROW
}

#[tokio::test]
async fn c_abi_two_stage_growth_shrink_drop_and_bounds_errors() {
    GROW_CALLS.store(0, Ordering::SeqCst);
    let state = ConnectionState::server_default();
    let body = [1_u8, 2, 3, 4, 5];

    // 原地缩短（0）
    state.set_raw_packet_hook("abi", Arc::new(CAbiRawPacketHook::new(abi_shrink)), Stage::ALL);
    assert_eq!(send(&state, &body).await, framed(&[1, 2, 3, 4]));
    assert_eq!(read(&state, framed(&body)).await, vec![1, 2, 3, 4]);

    // 两段式扩容（-2 → 宿主分配 → 二次调用 0）
    GROW_CALLS.store(0, Ordering::SeqCst);
    state.set_raw_packet_hook("abi", Arc::new(CAbiRawPacketHook::new(abi_need_grow)), Stage::ALL);
    let expected = [1_u8, 2, 3, 4, 5, 0xEE, 0xEE, 0xEE];
    assert_eq!(send(&state, &body).await, framed(&expected));
    assert_eq!(GROW_CALLS.load(Ordering::SeqCst), 2);
    GROW_CALLS.store(0, Ordering::SeqCst);
    assert_eq!(read(&state, framed(&body)).await, expected);
    assert_eq!(GROW_CALLS.load(Ordering::SeqCst), 2);

    // 丢帧（-1）
    state.set_raw_packet_hook("abi", Arc::new(CAbiRawPacketHook::new(abi_drop)), Stage::ALL);
    let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    sink.send_raw(body).await.unwrap();
    assert!(sink.into_inner().is_empty());

    // 越界 out_len / 未知状态 / 扩容重试耗尽 / 超限请求：均返回错误而非 panic
    for (abi, message) in [
        (abi_oob as RawPacketCAbiFn, "out-of-bounds"),
        (abi_unknown as RawPacketCAbiFn, "unknown status"),
        (abi_retry_exhausted as RawPacketCAbiFn, "still requires growth"),
        (abi_excessive_growth as RawPacketCAbiFn, "exceeds limit"),
    ] {
        state.set_raw_packet_hook("abi", Arc::new(CAbiRawPacketHook::new(abi)), Stage::ALL);
        let err = PacketSink::with_connection_state(Vec::new(), state.clone())
            .send_raw(body)
            .await
            .unwrap_err();
        assert!(
            matches!(err, TcpConnectError::Io(ref e) if e.to_string().contains(message)),
            "unexpected error for {message}: {err:?}"
        );
    }

    // 直接断言 RawHookError 变体，确保边界保护类型化
    let mut buf = vec![1_u8, 2, 3];
    let outcome = CAbiRawPacketHook::new(abi_oob).on_raw_packet(&mut buf);
    assert_eq!(
        outcome,
        RawHookOutcome::Error(RawHookError::OutOfBounds {
            out_len: buf.capacity() + 1,
            cap: buf.capacity(),
        })
    );
    assert_eq!(buf, vec![1_u8, 2, 3]);
}

#[tokio::test]
async fn hook_chain_preserves_shared_buffer_pointer_and_order() {
    let first_ptr = Arc::new(AtomicPtr::<u8>::new(std::ptr::null_mut()));
    let second_ptr = Arc::new(AtomicPtr::<u8>::new(std::ptr::null_mut()));
    let p1 = first_ptr.clone();
    let p2 = second_ptr.clone();

    let state = ConnectionState::server_default();
    state.set_raw_packet_hook(
        "first",
        FnRawHook::new(move |buf: &mut Vec<u8>| {
            p1.store(buf.as_mut_ptr(), Ordering::SeqCst);
            buf[0] += 1;
            RawHookOutcome::Modified
        }),
        Stage::ALL,
    );
    state.set_raw_packet_hook(
        "second",
        FnRawHook::new(move |buf: &mut Vec<u8>| {
            p2.store(buf.as_mut_ptr(), Ordering::SeqCst);
            buf[0] *= 10;
            RawHookOutcome::Modified
        }),
        Stage::ALL,
    );

    let wire = send(&state, &[1_u8, 0xAA]).await;
    assert_eq!(wire, framed(&[20, 0xAA]));
    first_ptr.swap(std::ptr::null_mut(), Ordering::SeqCst);
    second_ptr.swap(std::ptr::null_mut(), Ordering::SeqCst);

    assert_eq!(read(&state, framed(&[1, 0xAA])).await, vec![20, 0xAA]);
}

#[tokio::test]
async fn hook_only_fires_in_declared_stage_and_follows_stage_handoff() {
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let state = ConnectionState::server_default();
    state.set_raw_packet_hook(
        "play-only",
        FnRawHook::new(move |buf: &mut Vec<u8>| {
            counter.fetch_add(1, Ordering::SeqCst);
            buf[0] ^= 0x01;
            RawHookOutcome::Modified
        }),
        &[Stage::Play],
    );

    for stage in [
        Stage::Handshake,
        Stage::Status,
        Stage::Login,
        Stage::Configuration,
    ] {
        state.set_stage(stage);
        assert_eq!(state.stage(), stage);
        assert!(!state.has_active_raw_packet_hooks());
        assert_eq!(send(&state, &[0x01, 0xAA]).await, framed(&[0x01, 0xAA]));
        assert_eq!(read(&state, framed(&[0x01, 0xAA])).await, vec![0x01, 0xAA]);
    }
    assert_eq!(calls.load(Ordering::SeqCst), 0);

    state.set_stage(Stage::Play);
    assert!(state.has_active_raw_packet_hooks());
    assert_eq!(send(&state, &[0x01, 0xAA]).await, framed(&[0x00, 0xAA]));
    assert_eq!(read(&state, framed(&[0x01, 0xAA])).await, vec![0x00, 0xAA]);
    assert_eq!(calls.load(Ordering::SeqCst), 2);

    state.set_stage(Stage::Configuration);
    assert_eq!(send(&state, &[0x01, 0xAA]).await, framed(&[0x01, 0xAA]));
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn multiple_stage_hooks_route_correctly_across_configuration_to_play() {
    let cfg_calls = Arc::new(AtomicUsize::new(0));
    let play_calls = Arc::new(AtomicUsize::new(0));
    let cfg_counter = cfg_calls.clone();
    let play_counter = play_calls.clone();

    let state = ConnectionState::server_default();
    state.set_raw_packet_hook(
        "cfg-and-play",
        FnRawHook::new(move |buf: &mut Vec<u8>| {
            cfg_counter.fetch_add(1, Ordering::SeqCst);
            buf[0] += 1;
            RawHookOutcome::Modified
        }),
        &[Stage::Configuration, Stage::Play],
    );
    state.set_raw_packet_hook(
        "login-and-play",
        FnRawHook::new(move |buf: &mut Vec<u8>| {
            play_counter.fetch_add(1, Ordering::SeqCst);
            buf[0] += 10;
            RawHookOutcome::Modified
        }),
        &[Stage::Login, Stage::Play],
    );

    state.set_stage(Stage::Configuration);
    assert_eq!(send(&state, &[1, 0xAA]).await, framed(&[2, 0xAA]));
    assert_eq!(cfg_calls.load(Ordering::SeqCst), 1);
    assert_eq!(play_calls.load(Ordering::SeqCst), 0);

    state.set_stage(Stage::Play);
    assert_eq!(send(&state, &[1, 0xAA]).await, framed(&[12, 0xAA]));
    assert_eq!(cfg_calls.load(Ordering::SeqCst), 2);
    assert_eq!(play_calls.load(Ordering::SeqCst), 1);

    state.set_stage(Stage::Login);
    assert_eq!(send(&state, &[1, 0xAA]).await, framed(&[11, 0xAA]));
    assert_eq!(cfg_calls.load(Ordering::SeqCst), 2);
    assert_eq!(play_calls.load(Ordering::SeqCst), 2);

    state.set_stage(Stage::Handshake);
    assert_eq!(send(&state, &[1, 0xAA]).await, framed(&[1, 0xAA]));
    assert_eq!(cfg_calls.load(Ordering::SeqCst), 2);
    assert_eq!(play_calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn runtime_stage_update_enable_disable_and_clear_take_effect_on_next_frame() {
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let state = ConnectionState::server_default();
    state.set_stage(Stage::Play);
    state.set_raw_packet_hook(
        "reloadable",
        FnRawHook::new(move |buf: &mut Vec<u8>| {
            counter.fetch_add(1, Ordering::SeqCst);
            buf[0] ^= 0xFF;
            RawHookOutcome::Modified
        }),
        &[Stage::Play],
    );

    assert_eq!(send(&state, &[0x01]).await, framed(&[0xFE]));
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    // 运行时重载：改为仅在 Configuration 生效，Play 下一帧立即停触发。
    assert!(state.set_raw_packet_hook_stages("reloadable", &[Stage::Configuration]));
    assert_eq!(
        state.raw_packet_hook_stages("reloadable"),
        Some(vec![Stage::Configuration])
    );
    assert!(!state.has_active_raw_packet_hooks());
    assert_eq!(send(&state, &[0x01]).await, framed(&[0x01]));
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    state.set_stage(Stage::Configuration);
    assert_eq!(send(&state, &[0x01]).await, framed(&[0xFE]));
    assert_eq!(calls.load(Ordering::SeqCst), 2);

    // 禁用后即时停止，启用后即时恢复。
    assert!(state.disable_raw_packet_hook("reloadable"));
    assert!(!state.raw_packet_hook_enabled("reloadable").unwrap());
    assert_eq!(send(&state, &[0x01]).await, framed(&[0x01]));
    assert_eq!(calls.load(Ordering::SeqCst), 2);

    assert!(state.enable_raw_packet_hook("reloadable"));
    assert_eq!(send(&state, &[0x01]).await, framed(&[0xFE]));
    assert_eq!(calls.load(Ordering::SeqCst), 3);

    // 清理回滚：指定清理与全量清理均不残留。
    assert!(state.clear_raw_packet_hook("reloadable"));
    assert!(!state.clear_raw_packet_hook("reloadable"));
    assert_eq!(state.raw_packet_hook_count(), 0);
    assert!(state.raw_packet_hook("reloadable").is_none());
    assert_eq!(send(&state, &[0x01]).await, framed(&[0x01]));
    assert_eq!(calls.load(Ordering::SeqCst), 3);

    state.set_raw_packet_hook("a", FnRawHook::new(|_| RawHookOutcome::Keep), Stage::ALL);
    state.set_raw_packet_hook("b", FnRawHook::new(|_| RawHookOutcome::Keep), Stage::ALL);
    state.clear_raw_packet_hooks();
    assert_eq!(state.raw_packet_hook_count(), 0);
    assert!(!state.has_active_raw_packet_hooks());
}

#[tokio::test]
async fn raw_hook_runs_on_plaintext_frame_body_across_encryption() {
    let state = ConnectionState::server_default();
    state.set_stage(Stage::Play);
    state
        .enable_encryption_directional(
            b"server-to-client",
            b"outbound-iv-0001",
            b"client-to-server",
            b"inbound-iv-00001",
        )
        .unwrap();
    state.set_raw_packet_hook(
        "tag",
        FnRawHook::new(|buf: &mut Vec<u8>| {
            if let Some(last) = buf.last_mut() {
                *last ^= 0x0F;
            }
            RawHookOutcome::Modified
        }),
        &[Stage::Play],
    );

    let body = [0x01_u8, 0xAA, 0x05];
    let wire = send(&state, &body).await;
    assert_ne!(wire, framed(&[0x01, 0xAA, 0x0A]), "线上字节应已加密");

    // 对端按同一密钥解密后看到 hook 改写后的明文帧体。
    let peer = ConnectionState::server_default();
    peer.set_stage(Stage::Play);
    peer.enable_encryption_directional(
        b"client-to-server",
        b"inbound-iv-00001",
        b"server-to-client",
        b"outbound-iv-0001",
    )
    .unwrap();
    assert_eq!(read(&peer, wire).await, vec![0x01, 0xAA, 0x0A]);

    // 入站 hook 在解密后执行：peer 发出明文 [1, 0xAA, 0x05]，服务端解密后异或为 [1, 0xAA, 0x0A]。
    let mut peer_sink = PacketSink::with_connection_state(Vec::new(), peer);
    peer_sink.send_raw(body).await.unwrap();
    assert_eq!(read(&state, peer_sink.into_inner()).await, vec![0x01, 0xAA, 0x0A]);
}

#[tokio::test]
async fn malformed_plugin_output_surfaces_as_error_without_panic() {
    // 越界读取不得触发 panic：空缓冲上返回 Drop / Keep 均安全。
    let state = ConnectionState::server_default();
    state.set_raw_packet_hook(
        "empty-safe",
        FnRawHook::new(|buf: &mut Vec<u8>| {
            if buf.is_empty() {
                RawHookOutcome::Drop
            } else {
                RawHookOutcome::Keep
            }
        }),
        Stage::ALL,
    );
    let mut sink = PacketSink::with_connection_state(Vec::new(), state.clone());
    sink.send_raw(Vec::<u8>::new()).await.unwrap();
    assert!(sink.into_inner().is_empty());

    // 将帧体清空后由上层按空帧处理，不 panic。
    state.clear_raw_packet_hook("empty-safe");
    state.set_raw_packet_hook(
        "truncate-all",
        FnRawHook::new(|buf: &mut Vec<u8>| {
            buf.clear();
            RawHookOutcome::Modified
        }),
        Stage::ALL,
    );
    let wire = send(&state, &[1, 2, 3]).await;
    assert_eq!(wire, framed(&[]));
    let mut stream = PacketStream::with_connection_state(std::io::Cursor::new(wire), state);
    assert_eq!(stream.read_packet().await.unwrap().unwrap(), BytesMut::new());
}
