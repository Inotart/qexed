//! `qexed_chat_console` 与内核插件管理器 / HookRegistry / 核心配置事件的接线测试。
//!
//! 全部使用内存输出通道与虚拟玩家，不启动真实服务端进程、不触碰运行中的服务器。

use std::sync::{Arc, Mutex};

use bytes::BytesMut;
use qexed_chat::QexedChatPlugin;
use qexed_chat_console::{
    CONFIG_NAME, ChatConsoleConfig, PLUGIN_ID, QexedChatConsolePlugin, decode_system_chat,
};
use qexed_kernel::{PluginConfigRead, PluginId, PluginRuntime};
use qexed_play::PlayHooks;
use qexed_play_world::chat::{ChatContext, ChatOutcome};
use qexed_play_world::codec::{PACKET_SYSTEM_CHAT, SERVERBOUND_CHAT, write_string, write_varint};
use qexed_play_world::PlayWorld;
use qexed_plugin::{HookRegistry, PluginManager, StaticLoader};
use qexed_sdk_core::CoreSdk;
use uuid::Uuid;

type Sink = Arc<Mutex<Vec<String>>>;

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
        .filter_map(|(_, payload)| decode_system_chat(payload).map(|(text, _)| text))
        .collect()
}

fn send_to_clients(registry: &HookRegistry, frames: &[(&'static str, Vec<u8>)], recipients: usize) {
    for _ in 0..recipients {
        for (name, payload) in frames {
            let mut payload = payload.clone();
            assert!(registry.on_clientbound(779, name, &mut payload));
        }
    }
}

struct Rig {
    manager: PluginManager,
    registry: HookRegistry,
    world: Arc<PlayWorld>,
    alice: Uuid,
    console: Sink,
    root: std::path::PathBuf,
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.manager.shutdown();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn setup(initial_config: Option<ChatConsoleConfig>) -> Rig {
    let root = std::env::temp_dir().join(format!(
        "qexed_chat_console_test_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let console: Sink = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::new({
        let console = console.clone();
        move |line: &str| console.lock().unwrap().push(line.to_string())
    });
    let loader = StaticLoader::new();
    loader
        .register_builtin(QexedChatPlugin::manifest(), || Box::new(QexedChatPlugin::new()))
        .expect("valid chat manifest");
    loader
        .register_builtin(QexedChatConsolePlugin::manifest(), move || {
            let plugin = match &initial_config {
                Some(config) => QexedChatConsolePlugin::with_config(config.clone()),
                None => QexedChatConsolePlugin::new(),
            };
            Box::new(plugin.with_sink(sink.clone()))
        })
        .expect("valid console manifest");
    let mut manager = PluginManager::new(&root);
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&root.join("plugins")).clone();
    assert!(report.is_enabled(PLUGIN_ID), "{:?}", report.failures);
    assert!(!report.has_errors(), "{:?}", report.failures);

    let alice = Uuid::from_u128(0x5001);
    let world = PlayWorld::with_view_radius(CoreSdk::default(), 0);
    world.clear_chat_hooks();
    world.spawn_frames_for(&alice, "Alice");
    let registry = manager.hooks();
    registry.bind_play_world(world.clone());
    Rig { manager, registry, world, alice, console, root }
}

#[test]
fn manifest_is_static_extension_of_qexed_chat() {
    let manifest = QexedChatConsolePlugin::manifest();
    assert_eq!(manifest.id, PLUGIN_ID);
    assert_eq!(manifest.runtime, PluginRuntime::Static);
    assert_eq!(manifest.dependencies.get("qexed.chat").map(String::as_str), Some("^0.1"));
    assert_eq!(ChatConsoleConfig::default().prefix, "System chat: ");
    assert!(ChatConsoleConfig::default().enabled);
}

#[test]
fn chat_and_system_messages_mirror_once_without_touching_game_broadcasts() {
    let rig = setup(None);

    // 玩家聊天：游戏内 `<Alice> hello` 广播原样保留，控制台只输出一次。
    let frames = rig.world.handle_inbound_for(&rig.alice, &chat_frame("hello"));
    assert_eq!(system_texts(&frames), vec!["<Alice> hello"]);
    send_to_clients(&rig.registry, &frames, 3);
    assert_eq!(*rig.console.lock().unwrap(), vec!["System chat: <Alice> hello"]);

    // Fame / 广播等系统消息：多个在线连接重复下发也只输出一次，游戏帧不变。
    let fame = rig.world.broadcast_system_chat(None, "Fame: +10");
    assert_eq!(system_texts(&fame), vec!["Fame: +10"]);
    send_to_clients(&rig.registry, &fame, 3);
    assert_eq!(
        *rig.console.lock().unwrap(),
        vec!["System chat: <Alice> hello", "System chat: Fame: +10"]
    );
    assert_eq!(system_texts(&fame), vec!["Fame: +10"]);
}

#[test]
fn disabled_plugin_silences_console_but_keeps_game_broadcasts() {
    let rig = setup(Some(ChatConsoleConfig {
        enabled: false,
        ..ChatConsoleConfig::default()
    }));

    let frames = rig.world.handle_inbound_for(&rig.alice, &chat_frame("hi"));
    assert_eq!(system_texts(&frames), vec!["<Alice> hi"]);
    send_to_clients(&rig.registry, &frames, 2);
    let fame = rig.world.broadcast_system_chat(None, "Fame: +10");
    send_to_clients(&rig.registry, &fame, 2);
    assert!(rig.console.lock().unwrap().is_empty());
    assert_eq!(system_texts(&fame), vec!["Fame: +10"]);
}

#[test]
fn third_party_chat_hook_replaces_default_and_unregister_restores() {
    let rig = setup(None);
    let third = PluginId::new("third.chat");
    rig.registry.register_chat_hook(
        third.clone(),
        Arc::new(|ctx: &ChatContext<'_>| {
            ChatOutcome::ReplyFrames(
                ctx.world
                    .broadcast_system_chat(None, &format!("[third] {}", ctx.message)),
            )
        }),
    );

    let frames = rig.world.handle_inbound_for(&rig.alice, &chat_frame("hi"));
    assert_eq!(system_texts(&frames), vec!["[third] hi"]);
    send_to_clients(&rig.registry, &frames, 2);
    assert_eq!(*rig.console.lock().unwrap(), vec!["System chat: [third] hi"]);

    assert_eq!(rig.registry.remove_plugin(&third), 1);
    let frames = rig.world.handle_inbound_for(&rig.alice, &chat_frame("restored"));
    assert_eq!(system_texts(&frames), vec!["<Alice> restored"]);
    send_to_clients(&rig.registry, &frames, 2);
    assert_eq!(
        *rig.console.lock().unwrap(),
        vec!["System chat: [third] hi", "System chat: <Alice> restored"]
    );
}

#[test]
fn core_config_event_toggles_console_mirror_at_runtime() {
    let rig = setup(None);
    let frames = rig.world.handle_inbound_for(&rig.alice, &chat_frame("before"));
    send_to_clients(&rig.registry, &frames, 1);
    assert_eq!(*rig.console.lock().unwrap(), vec!["System chat: <Alice> before"]);

    let publish = |enabled: bool| {
        let mut event = PluginConfigRead {
            plugin_id: PLUGIN_ID.to_string(),
            name: CONFIG_NAME.to_string(),
            content: Some(format!(r#"{{"enabled":{enabled}}}"#)),
            error: None,
        };
        assert_eq!(
            rig.manager.hooks().event_bus().publish_to_plugin(PLUGIN_ID, &mut event),
            1
        );
    };
    publish(false);
    let frames = rig.world.handle_inbound_for(&rig.alice, &chat_frame("during"));
    assert_eq!(system_texts(&frames), vec!["<Alice> during"]);
    send_to_clients(&rig.registry, &frames, 1);
    assert_eq!(*rig.console.lock().unwrap(), vec!["System chat: <Alice> before"]);

    publish(true);
    let frames = rig.world.handle_inbound_for(&rig.alice, &chat_frame("after"));
    send_to_clients(&rig.registry, &frames, 1);
    assert_eq!(
        *rig.console.lock().unwrap(),
        vec!["System chat: <Alice> before", "System chat: <Alice> after"]
    );
}
