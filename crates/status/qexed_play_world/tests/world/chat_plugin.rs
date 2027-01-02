//! `qexed_chat` 默认兜底、chat hook 链与签名策略进程内集成测试（无 TCP、虚拟玩家身份）。
//!
//! 覆盖：默认 `<name> text` 广播与长度限制、`Modify` 文本改写、
//! `SignDecision`（`Reject` / `StripSignature` / `RequireValid`）、
//! 第三方顶替与注销恢复、命令与聊天分流、未知/畸形帧不 panic。

use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

use bytes::BytesMut;
use qexed_chat::{default_chat_hook, ChatConfig, QexedChatPlugin};
use qexed_kernel::PluginId;
use qexed_play_world::chat::{ChatContext, ChatOutcome, SignPolicy, MESSAGE_SIGNATURE_BYTES};
use qexed_play_world::codec::{
    write_string, write_varint, PACKET_SYSTEM_CHAT, SERVERBOUND_CHAT, SERVERBOUND_CHAT_COMMAND,
};
use qexed_play_world::{PlayWorld, ReplyFrames};
use qexed_plugin::HookRegistry;
use uuid::Uuid;

fn world_with_players(seed: u128) -> (Arc<PlayWorld>, Uuid, Uuid) {
    let alice = Uuid::from_u128(seed);
    let bob = Uuid::from_u128(seed + 1);
    let world = PlayWorld::with_view_radius(qexed_sdk_core::CoreSdk::default(), 0);
    world.clear_chat_hooks();
    world.spawn_frames_for(&alice, "Alice");
    world.spawn_frames_for(&bob, "Bob");
    (world, alice, bob)
}

fn inbound(packet_id: i32, body: &[u8]) -> BytesMut {
    let mut frame = Vec::new();
    write_varint(&mut frame, packet_id);
    frame.extend_from_slice(body);
    BytesMut::from(&frame[..])
}

fn chat_frame(message: &str) -> BytesMut {
    let mut body = Vec::new();
    write_string(&mut body, message);
    inbound(SERVERBOUND_CHAT, &body)
}

/// 26.4.1 `ServerboundChatPacket`：message + timestamp(i64) + salt(i64)
/// + Optional<MessageSignature>(bool + 256 bytes) + LastSeenMessages.Update。
fn signed_chat_frame(message: &str, signature: Option<[u8; MESSAGE_SIGNATURE_BYTES]>) -> BytesMut {
    let mut body = Vec::new();
    write_string(&mut body, message);
    body.extend_from_slice(&1_700_000_000_000_i64.to_be_bytes());
    body.extend_from_slice(&42_i64.to_be_bytes());
    match signature {
        Some(bytes) => {
            body.push(1);
            body.extend_from_slice(&bytes);
        }
        None => body.push(0),
    }
    write_varint(&mut body, 2); // offset
    body.extend_from_slice(&[0x05, 0x00, 0x00]); // 20-bit acknowledged bits
    body.push(7_i8 as u8); // checksum
    inbound(SERVERBOUND_CHAT, &body)
}

fn system_texts(frames: &ReplyFrames) -> Vec<String> {
    frames
        .iter()
        .filter(|(name, _)| *name == PACKET_SYSTEM_CHAT)
        .filter_map(|(_, payload)| {
            // Component.literal("..."): 08(tag) + u16 BE 字节长度 + UTF-8 + overlay
            if payload.first() != Some(&0x08) {
                return None;
            }
            let len = u16::from_be_bytes([*payload.get(1)?, *payload.get(2)?]) as usize;
            std::str::from_utf8(payload.get(3..3 + len)?)
                .ok()
                .map(str::to_string)
        })
        .collect()
}

fn default_registry(world: &Arc<PlayWorld>) -> (HookRegistry, PluginId) {
    let registry = HookRegistry::default();
    registry.bind_play_world(world.clone());
    let id = PluginId::new(QexedChatPlugin::ID);
    registry.register_default_chat_hook(
        id.clone(),
        default_chat_hook(
            Arc::new(std::sync::RwLock::new(ChatConfig::default())),
            Arc::new(std::sync::Mutex::new(qexed_chat::ChatRateLimiter::default())),
        ),
    );
    (registry, id)
}

#[test]
fn default_chat_broadcast_format_and_length_limit() {
    let (world, alice, bob) = world_with_players(0x3001);
    let (_registry, _id) = default_registry(&world);
    assert_eq!(world.chat_hook_count(), 1);

    let frames = world.handle_inbound_for(&alice, &chat_frame("  hello world  "));
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].0, PACKET_SYSTEM_CHAT);
    assert_eq!(system_texts(&frames), vec!["<Alice> hello world"]);
    assert_eq!(
        system_texts(&world.on_tick_for(&bob, 1)),
        vec!["<Alice> hello world"]
    );
    assert!(system_texts(&world.on_tick_for(&alice, 1)).is_empty());

    // 空消息、全空白、超过 256 字符均丢弃（核心入口长度门禁 + 兜底 hook 门禁）。
    assert!(world
        .handle_inbound_for(&alice, &chat_frame("   "))
        .is_empty());
    assert!(world
        .handle_inbound_for(&alice, &chat_frame(&"x".repeat(257)))
        .is_empty());
    let exact = "x".repeat(256);
    assert_eq!(
        system_texts(&world.handle_inbound_for(&alice, &chat_frame(&exact))),
        vec![format!("<Alice> {exact}")]
    );
}

#[test]
fn hook_modify_broadcasts_new_text() {
    let (world, alice, bob) = world_with_players(0x3003);
    let (registry, _id) = default_registry(&world);
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = Arc::new(std::sync::Mutex::new(String::new()));
    let seen_hook = seen.clone();
    let calls_hook = calls.clone();
    registry.register_chat_hook(
        PluginId::new("third.modifier"),
        Arc::new(move |ctx: &ChatContext<'_>| {
            calls_hook.fetch_add(1, Ordering::Relaxed);
            *seen_hook.lock().unwrap_or_else(|e| e.into_inner()) = ctx.message.to_string();
            ChatOutcome::Modify("rewritten by hook".to_string())
        }),
    );

    let frames = world.handle_inbound_for(&alice, &chat_frame("original text"));
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert_eq!(
        &*seen.lock().unwrap_or_else(|e| e.into_inner()),
        "original text"
    );
    assert_eq!(system_texts(&frames), vec!["<Alice> rewritten by hook"]);
    assert_eq!(
        system_texts(&world.on_tick_for(&bob, 1)),
        vec!["<Alice> rewritten by hook"]
    );
}

#[test]
fn sign_decision_reject_and_strip_signature_affect_pipeline() {
    let signature = [0x5A_u8; MESSAGE_SIGNATURE_BYTES];
    let signed = signed_chat_frame("signed hello", Some(signature));

    // Reject：完全丢弃，不给发送者回帧、不给其他玩家广播。
    let (world, alice, bob) = world_with_players(0x3005);
    let (registry, _id) = default_registry(&world);
    registry.register_chat_hook(
        PluginId::new("third.reject"),
        Arc::new(|_| ChatOutcome::SignDecision(SignPolicy::Reject)),
    );
    assert!(world.handle_inbound_for(&alice, &signed).is_empty());
    assert!(system_texts(&world.on_tick_for(&bob, 1)).is_empty());

    // StripSignature：后续 hook 观察到 signed 被剥离，但聊天仍走默认广播。
    let (world, alice, bob) = world_with_players(0x3011);
    let (registry, _id) = default_registry(&world);
    registry.register_chat_hook_with_priority(
        PluginId::new("third.strip"),
        10,
        Arc::new(|_| ChatOutcome::SignDecision(SignPolicy::StripSignature)),
    );
    let observed = Arc::new(std::sync::Mutex::new(None));
    let observed_hook = observed.clone();
    registry.register_chat_hook_with_priority(
        PluginId::new("third.observe"),
        5,
        Arc::new(move |ctx: &ChatContext<'_>| {
            *observed_hook.lock().unwrap_or_else(|e| e.into_inner()) = ctx.signed.clone();
            ChatOutcome::Continue
        }),
    );
    let frames = world.handle_inbound_for(&alice, &signed);
    assert_eq!(
        *observed.lock().unwrap_or_else(|e| e.into_inner()),
        None,
        "StripSignature must clear ctx.signed for downstream hooks"
    );
    assert_eq!(system_texts(&frames), vec!["<Alice> signed hello"]);
    assert_eq!(
        system_texts(&world.on_tick_for(&bob, 1)),
        vec!["<Alice> signed hello"]
    );

    // RequireValid：结构门禁，无签名帧被拒，携带签名字段帧放行（非 RSA 验签）。
    let (world, alice, bob) = world_with_players(0x3017);
    let (registry, _id) = default_registry(&world);
    registry.register_chat_hook(
        PluginId::new("third.require"),
        Arc::new(|_| ChatOutcome::SignDecision(SignPolicy::RequireValid)),
    );
    assert!(world
        .handle_inbound_for(&alice, &chat_frame("unsigned"))
        .is_empty());
    assert!(system_texts(&world.on_tick_for(&bob, 1)).is_empty());
    assert_eq!(
        system_texts(&world.handle_inbound_for(&alice, &signed)),
        vec!["<Alice> signed hello"]
    );
}

#[test]
fn third_party_replaces_default_and_unregister_restores_fallback() {
    let (world, alice, bob) = world_with_players(0x3023);
    let (registry, default_id) = default_registry(&world);
    assert_eq!(
        system_texts(&world.handle_inbound_for(&alice, &chat_frame("hi"))),
        vec!["<Alice> hi"]
    );
    let _ = world.on_tick_for(&bob, 1);

    let third_id = PluginId::new("third.replace");
    registry.register_chat_hook(
        third_id.clone(),
        Arc::new(|ctx: &ChatContext<'_>| {
            let line = format!("[third] {} says: {}", ctx.name, ctx.message);
            ChatOutcome::ReplyFrames(ctx.world.broadcast_system_chat(Some(ctx.uuid), &line))
        }),
    );
    assert_eq!(world.chat_hook_count(), 2);

    // 默认 `<name> text` 不叠加；第三方广播到达 Bob，发送者收到返回帧。
    let frames = world.handle_inbound_for(&alice, &chat_frame("hi"));
    assert_eq!(system_texts(&frames), vec!["[third] Alice says: hi"]);
    assert_eq!(
        system_texts(&world.on_tick_for(&bob, 2)),
        vec!["[third] Alice says: hi"]
    );

    // 第三方注销：默认兜底自动恢复，HookRegistry::remove_plugin 同步生效。
    assert_eq!(registry.remove_plugin(&third_id), 1);
    assert_eq!(world.chat_hook_count(), 1);
    assert_eq!(
        system_texts(&world.handle_inbound_for(&alice, &chat_frame("hi"))),
        vec!["<Alice> hi"]
    );

    // 默认兜底移除后完全无 hook 时仍沿用核心默认广播（既有测试零回归）。
    assert_eq!(registry.remove_plugin(&default_id), 1);
    assert_eq!(world.chat_hook_count(), 0);
    assert_eq!(
        system_texts(&world.handle_inbound_for(&alice, &chat_frame("hi"))),
        vec!["<Alice> hi"]
    );
}

#[test]
fn commands_and_chat_split_and_malformed_frames_never_panic() {
    let (world, alice, bob) = world_with_players(0x3029);
    let (_registry, _id) = default_registry(&world);
    let seen = Arc::new(AtomicUsize::new(0));
    let seen_hook = seen.clone();
    registry_chat_counter(&world, seen_hook);

    // 聊天进入 hook；命令帧直接走 execute_command_for，不触发聊天 hook。
    let _ = world.handle_inbound_for(&alice, &chat_frame("plain chat"));
    assert_eq!(seen.load(Ordering::Relaxed), 1);
    let mut command_body = Vec::new();
    write_string(&mut command_body, "list");
    let command_frames =
        world.handle_inbound_for(&alice, &inbound(SERVERBOUND_CHAT_COMMAND, &command_body));
    assert_eq!(seen.load(Ordering::Relaxed), 1);
    assert!(system_texts(&command_frames)
        .iter()
        .any(|line| line.contains("Alice")));
    assert!(system_texts(&world.on_tick_for(&bob, 1))
        .iter()
        .all(|line| line == "<Alice> plain chat"));

    // 未知包、畸形帧、截断签名尾部、非法 UTF-8 均安全返回空帧。
    for bad in [
        inbound(0x7FFF_FFFF, b"unknown"),
        BytesMut::from(&[0x80, 0x80, 0x80, 0x80][..]),
        BytesMut::from(&[][..]),
        inbound(SERVERBOUND_CHAT, b"\x05abc"), // 截断字符串
        inbound(SERVERBOUND_CHAT, b"\x02\xff\xfe"), // 非法 UTF-8
        inbound(SERVERBOUND_CHAT_COMMAND, b"\x05abc"),
    ] {
        assert!(world.handle_inbound_for(&alice, &bad).is_empty());
    }
    assert_eq!(seen.load(Ordering::Relaxed), 1);

    // 省略/截断签名尾部的聊天帧安全降级为无签名（无 panic），与既有仅 message 的聊天帧兼容。
    let frames = world.handle_inbound_for(&alice, &signed_but_truncated("half"));
    assert_eq!(system_texts(&frames), vec!["<Alice> half"]);
    assert_eq!(seen.load(Ordering::Relaxed), 2);
}

fn registry_chat_counter(world: &Arc<PlayWorld>, counter: Arc<AtomicUsize>) {
    world.register_chat_hook(
        "third.counter",
        100,
        Arc::new(move |_| {
            counter.fetch_add(1, Ordering::Relaxed);
            ChatOutcome::Continue
        }),
    );
}

fn signed_but_truncated(message: &str) -> BytesMut {
    let mut body = Vec::new();
    write_string(&mut body, message);
    body.extend_from_slice(&1_i64.to_be_bytes());
    body.push(1); // 声明有签名，但缺少 256 字节
    inbound(SERVERBOUND_CHAT, &body)
}
