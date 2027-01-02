//! `qexed_chat` 多语言接入测试：按客户端语言渲染拒绝/限速提示，聊天广播零回归。

use std::sync::{Arc, Mutex, RwLock};

use bytes::BytesMut;
use qexed_chat::{
    ChatConfig, ChatLanguage, ChatRateLimiter, default_chat_hook, default_chat_hook_with_language,
};
use qexed_language::{ClientLocaleLookup, LanguageService, LocalLanguageService, QexedLanguagePlugin};
use qexed_play_world::chat::SignPolicy;
use qexed_play_world::codec::{write_string, write_varint, PACKET_SYSTEM_CHAT, SERVERBOUND_CHAT};
use qexed_play_world::PlayWorld;
use qexed_kernel::PluginHost;
use uuid::Uuid;

fn chat_frame(message: &str) -> BytesMut {
    let mut body = Vec::new();
    write_string(&mut body, message);
    let mut frame = Vec::new();
    write_varint(&mut frame, SERVERBOUND_CHAT);
    frame.extend_from_slice(&body);
    BytesMut::from(&frame[..])
}

fn system_texts(frames: &[(&'static str, Vec<u8>)]) -> Vec<String> {
    frames
        .iter()
        .filter(|(name, _)| *name == PACKET_SYSTEM_CHAT)
        .filter_map(|(_, payload)| {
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

fn language_registry(zh_client: &str) -> (qexed_kernel::ServiceRegistry, Arc<LocalLanguageService>) {
    let mut host = PluginHost::new(std::env::temp_dir());
    let service = Arc::new(LocalLanguageService::new());
    let zh = zh_client.to_string();
    service.attach_client_locales(Arc::new(move |client: &str| {
        (client == zh).then(|| "zh_cn".to_string())
    }) as Arc<dyn ClientLocaleLookup>);
    let id = host
        .add_plugin(
            QexedLanguagePlugin::manifest(),
            Box::new(QexedLanguagePlugin::with_service(service.clone())),
        )
        .unwrap();
    host.enable(&id).unwrap();
    let services = host.shared().services().clone();
    assert!(services.get::<dyn qexed_language::LanguageService>().is_some());
    (services, service)
}

fn world_with_hook(hook: qexed_play_world::chat::ChatHook, uuid: Uuid) -> (Arc<PlayWorld>, Uuid) {
    let world = PlayWorld::with_view_radius(qexed_sdk_core::CoreSdk::default(), 0);
    world.clear_chat_hooks();
    world.spawn_frames_for(&uuid, "Alice");
    world.register_default_chat_hook("qexed.chat", hook);
    (world, uuid)
}

#[test]
fn rejection_and_rate_limit_follow_client_language_without_changing_broadcast() {
    let zh_client = "11111111-1111-1111-1111-111111111111";
    let (services, _) = language_registry(zh_client);
    let cfg = Arc::new(RwLock::new(ChatConfig {
        format: "<{name}> {message}".to_string(),
        max_length: 32,
        rate_limit_per_10s: 1,
        sign_policy: SignPolicy::AllowUnsigned,
    }));
    let limiter = Arc::new(Mutex::new(ChatRateLimiter::default()));
    let hook = default_chat_hook_with_language(
        cfg.clone(),
        limiter.clone(),
        Some(ChatLanguage::new(services.clone())),
    );
    let (world, uuid) = world_with_hook(hook, Uuid::parse_str(zh_client).unwrap());

    // 客户端语言 zh_cn：超长提示中文化，仅回给发信人。
    assert_eq!(
        system_texts(&world.handle_inbound_for(&uuid, &chat_frame(&"y".repeat(33)))),
        vec!["聊天消息过长（最多 32 个字符）"]
    );
    // 默认聊天格式与广播零回归。
    assert_eq!(
        system_texts(&world.handle_inbound_for(&uuid, &chat_frame("hi"))),
        vec!["<Alice> hi"]
    );
    // 限速提示中文化。
    assert_eq!(
        system_texts(&world.handle_inbound_for(&uuid, &chat_frame("again"))),
        vec!["消息发送过快（每 10 秒最多 1 条）"]
    );
    // 空消息在核心入口即被丢弃，不派发到 hook；直接调用 hook 验证本地化提示。
    assert!(world
        .handle_inbound_for(&uuid, &chat_frame("   "))
        .is_empty());
    let hook_for_empty = default_chat_hook_with_language(
        Arc::new(RwLock::new(ChatConfig::default())),
        Arc::new(Mutex::new(ChatRateLimiter::default())),
        Some(ChatLanguage::new(services.clone())),
    );
    let ctx = qexed_play_world::chat::ChatContext {
        uuid: &uuid,
        name: "Alice",
        message: "   ",
        signed: None,
        dimension: "minecraft:overworld",
        world: &world,
    };
    match hook_for_empty(&ctx) {
        qexed_play_world::chat::ChatOutcome::ReplyFrames(frames) => {
            assert_eq!(system_texts(&frames), vec!["聊天消息不能为空"]);
        }
        other => panic!("expected localized empty-message frame, got {other:?}"),
    }

    // en_us 客户端与英文回退。
    let other = Uuid::from_u128(0x4002);
    world.spawn_frames_for(&other, "Bob");
    assert_eq!(
        system_texts(&world.handle_inbound_for(&other, &chat_frame(&"y".repeat(33)))),
        vec!["Chat message is too long (max 32 characters)"]
    );
}

#[test]
fn without_language_service_chat_broadcast_and_silent_drops_are_unchanged() {
    let cfg = Arc::new(RwLock::new(ChatConfig {
        format: "<{name}> {message}".to_string(),
        max_length: 8,
        rate_limit_per_10s: 1,
        sign_policy: SignPolicy::AllowUnsigned,
    }));
    let hook = default_chat_hook(cfg, Arc::new(Mutex::new(ChatRateLimiter::default())));
    let (world, uuid) = world_with_hook(hook, Uuid::from_u128(0x4001));
    assert_eq!(
        system_texts(&world.handle_inbound_for(&uuid, &chat_frame("hi"))),
        vec!["<Alice> hi"]
    );
    assert!(world
        .handle_inbound_for(&uuid, &chat_frame(&"y".repeat(9)))
        .is_empty());
    assert!(world.handle_inbound_for(&uuid, &chat_frame("second")).is_empty());
    assert!(world.handle_inbound_for(&uuid, &chat_frame("  ")).is_empty());
}

#[test]
fn chat_format_key_and_unknown_key_fallback() {
    let zh_client = "11111111-1111-1111-1111-111111111111";
    let (services, service) = language_registry(zh_client);
    let cfg = Arc::new(RwLock::new(ChatConfig::default()));
    let hook = default_chat_hook_with_language(
        cfg,
        Arc::new(Mutex::new(ChatRateLimiter::default())),
        Some(ChatLanguage::new(services.clone())),
    );
    let (world, uuid) = world_with_hook(hook, Uuid::parse_str(zh_client).unwrap());

    // chat.format 默认模板保持 <name> text。
    assert_eq!(
        system_texts(&world.handle_inbound_for(&uuid, &chat_frame("hi"))),
        vec!["<Alice> hi"]
    );
    // 语言表注入自定义格式后按客户端语言生效。
    service
        .set_translations("zh-CN", r#"{"chat.format":"[{name}] {message}"}"#)
        .unwrap();
    assert_eq!(
        system_texts(&world.handle_inbound_for(&uuid, &chat_frame("hi"))),
        vec!["[Alice] hi"]
    );
    // 未知 key 回退英文文案且无服务时静默丢弃。
    let lang = ChatLanguage::new(services);
    assert_eq!(
        lang.t_for_client("chat.nonexistent", zh_client, "English fallback"),
        "English fallback"
    );
    let plain = default_chat_hook(
        Arc::new(RwLock::new(ChatConfig::default())),
        Arc::new(Mutex::new(ChatRateLimiter::default())),
    );
    let (plain_world, plain_uuid) = world_with_hook(plain, Uuid::from_u128(0x4002));
    assert!(plain_world
        .handle_inbound_for(&plain_uuid, &chat_frame("  "))
        .is_empty());
}
