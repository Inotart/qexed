//! `qexed_chat` 与内核插件管理器 / HookRegistry / 核心配置事件的接线测试。

use std::sync::Arc;

use bytes::BytesMut;
use qexed_chat::{ChatConfig, QexedChatPlugin, PLUGIN_ID};
use qexed_kernel::{PluginConfigRead, PluginId};
use qexed_play_world::chat::{ChatContext, ChatOutcome, SignPolicy};
use qexed_play_world::codec::{write_string, write_varint, PACKET_SYSTEM_CHAT, SERVERBOUND_CHAT};
use qexed_play_world::PlayWorld;
use qexed_plugin::{PluginManager, StaticLoader};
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

fn test_world(uuid: Uuid) -> Arc<PlayWorld> {
    let world = PlayWorld::with_view_radius(qexed_sdk_core::CoreSdk::default(), 0);
    world.clear_chat_hooks();
    world.spawn_frames_for(&uuid, "Alice");
    world
}

#[test]
fn plugin_manager_binds_default_chat_hook_and_restores_on_shutdown() {
    let root = std::env::temp_dir().join(format!(
        "qexed_chat_test_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let loader = StaticLoader::new();
    loader
        .register_builtin(qexed_plugin_example::ExamplePlugin::manifest(), || {
            Box::new(qexed_plugin_example::ExamplePlugin::new())
        })
        .expect("valid example manifest");
    loader
        .register_builtin(QexedChatPlugin::manifest(), || {
            Box::new(QexedChatPlugin::new())
        })
        .expect("valid chat manifest");
    let mut manager = PluginManager::new(&root);
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&root.join("plugins")).clone();
    assert!(report.is_enabled(PLUGIN_ID), "{:?}", report.failures);
    assert!(!report.has_errors(), "{:?}", report.failures);

    let alice = Uuid::from_u128(0x4001);
    let world = test_world(alice);
    let registry = manager.hooks();
    registry.bind_play_world(world.clone());
    assert_eq!(world.chat_hook_count(), 1);
    assert_eq!(
        system_texts(&world.handle_inbound_for(&alice, &chat_frame("hi"))),
        vec!["<Alice> hi"]
    );

    // 核心定向配置推送后立即生效（不重注册 hook）。
    let mut read = PluginConfigRead {
        plugin_id: PLUGIN_ID.to_string(),
        name: qexed_chat::CONFIG_NAME.to_string(),
        content: Some(
            serde_json::to_string(&ChatConfig {
                format: "[{name}] {message}".to_string(),
                max_length: 64,
                rate_limit_per_10s: 0,
                sign_policy: SignPolicy::AllowUnsigned,
            })
            .unwrap(),
        ),
        error: None,
    };
    assert_eq!(
        manager
            .hooks()
            .event_bus()
            .publish_to_plugin(PLUGIN_ID, &mut read),
        1
    );
    assert_eq!(
        system_texts(&world.handle_inbound_for(&alice, &chat_frame("hi"))),
        vec!["[Alice] hi"]
    );
    assert!(world
        .handle_inbound_for(&alice, &chat_frame(&"y".repeat(65)))
        .is_empty());

    // 第三方顶替默认聊天；卸载后默认聊天自动恢复。
    let third = PluginId::new("third.chat");
    registry.register_chat_hook(
        third.clone(),
        Arc::new(|ctx: &ChatContext<'_>| {
            ChatOutcome::ReplyFrames(
                ctx.world
                    .broadcast_system_chat(Some(ctx.uuid), &format!("third: {}", ctx.message)),
            )
        }),
    );
    assert_eq!(
        system_texts(&world.handle_inbound_for(&alice, &chat_frame("hi"))),
        vec!["third: hi"]
    );
    assert_eq!(registry.remove_plugin(&third), 1);
    assert_eq!(
        system_texts(&world.handle_inbound_for(&alice, &chat_frame("hi"))),
        vec!["[Alice] hi"]
    );

    manager.shutdown();
    assert_eq!(world.chat_hook_count(), 0);
    assert_eq!(registry.hook_count(), 0);
    let _ = std::fs::remove_dir_all(&root);
}
