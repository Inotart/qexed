//! Custom Payload hook 与 `qexed_brand` 顶替语义进程内集成测试（无 TCP、虚拟玩家身份）。
//!
//! 以自造 779 `VarInt(22) + channel(String) + payload` 帧驱动
//! [`PlayWorld::handle_inbound_for`]，验证：
//! - 默认兜底 `qexed.brand` 回显恰好 1 帧 `"qexed"`；
//! - 第三方 `minecraft:brand` hook 顶替兜底（仅 1 帧 `"third-party"`，无 `"qexed"`）；
//! - 第三方注销后默认 `"qexed"` 自动恢复；
//! - `Continue` / `Handled` / `Reply` / `Frames` 语义、优先级与后注册确定性顺序；
//! - 未知通道、畸形 payload 不 panic；
//! - 顶层 API 与 `HookRegistry::remove_plugin` 清理路径不残留 hook；
//! - Configuration 阶段默认品牌为 `"qexed"`，第三方后注册品牌插件可覆盖。

use std::borrow::Cow;
use std::sync::Arc;

use bytes::BytesMut;
use qexed_brand::{
    ConfigurationHooks, QexedBrandPlugin, decode_payload, default_brand_hook, encode_payload,
};
use qexed_kernel::PluginId;
use qexed_play_world::codec::{
    PACKET_CUSTOM_PAYLOAD, SERVERBOUND_CUSTOM_PAYLOAD, custom_payload_payload, parse_custom_payload,
    write_string, write_varint,
};
use qexed_play_world::{
    CustomPayloadContext, CustomPayloadHook, CustomPayloadOutcome, MINECRAFT_BRAND_CHANNEL,
    PlayWorld, ReplyFrames,
};
use qexed_plugin::HookRegistry;
use uuid::Uuid;

/// 构造 779 入站 `custom_payload` 帧。
fn inbound_frame(channel: &str, data: &[u8]) -> BytesMut {
    let mut frame = Vec::new();
    write_varint(&mut frame, SERVERBOUND_CUSTOM_PAYLOAD);
    write_string(&mut frame, channel);
    frame.extend_from_slice(data);
    BytesMut::from(&frame[..])
}

fn brand_frame(client_brand: &str) -> BytesMut {
    inbound_frame(MINECRAFT_BRAND_CHANNEL, &encode_payload(client_brand))
}

fn virtual_world(uuid: Uuid) -> Arc<PlayWorld> {
    let world = PlayWorld::with_view_radius(qexed_sdk_core::CoreSdk::default(), 0);
    world.reset_plugin_message_state();
    world.clear_custom_payload_hooks();
    world.spawn_frames_for(&uuid, "VirtualPlayer");
    world
}

fn brand_values(frames: &ReplyFrames) -> Vec<String> {
    PlayWorld::custom_payload_frames(frames)
        .into_iter()
        .filter(|(channel, _)| channel == MINECRAFT_BRAND_CHANNEL)
        .filter_map(|(_, data)| decode_payload(&data))
        .collect()
}

struct StubConfigurationBrand(&'static str);

impl ConfigurationHooks for StubConfigurationBrand {
    fn server_brand(&self) -> Cow<'_, str> {
        Cow::Borrowed(self.0)
    }
}

#[test]
fn default_brand_plugin_emits_exactly_one_qexed_frame() {
    let uuid = Uuid::from_u128(0x8801);
    let world = virtual_world(uuid);
    let registry = HookRegistry::default();
    registry.bind_play_world(world.clone());
    registry.register_default_custom_payload_hook(
        PluginId::new(QexedBrandPlugin::ID),
        MINECRAFT_BRAND_CHANNEL,
        default_brand_hook("qexed"),
    );
    assert_eq!(world.custom_payload_hook_count(), 1);

    for client_brand in ["Vanilla", "Fabric", ""] {
        let frames = world.handle_inbound_for(&uuid, &brand_frame(client_brand));
        assert_eq!(frames.len(), 1, "client_brand={client_brand}");
        assert_eq!(frames[0].0, PACKET_CUSTOM_PAYLOAD);
        assert_eq!(brand_values(&frames), vec!["qexed".to_string()]);
        PlayWorld::assert_custom_payload_frame(
            &frames,
            MINECRAFT_BRAND_CHANNEL,
            &encode_payload("qexed"),
        );
    }
}

#[test]
fn third_party_hook_replaces_default_without_stacking_and_unregister_restores() {
    let uuid = Uuid::from_u128(0x8802);
    let world = virtual_world(uuid);
    let registry = HookRegistry::default();
    registry.bind_play_world(world.clone());
    registry.register_default_custom_payload_hook(
        PluginId::new(QexedBrandPlugin::ID),
        MINECRAFT_BRAND_CHANNEL,
        default_brand_hook("qexed"),
    );

    let third_party: CustomPayloadHook = Arc::new(|ctx: &CustomPayloadContext<'_>| {
        if decode_payload(ctx.data).is_some() {
            CustomPayloadOutcome::Reply(encode_payload("third-party"))
        } else {
            CustomPayloadOutcome::Continue
        }
    });
    let third_id = PluginId::new("third.party");
    registry.register_custom_payload_hook(third_id.clone(), MINECRAFT_BRAND_CHANNEL, third_party);
    assert_eq!(world.custom_payload_hook_count(), 2);

    let frames = world.handle_inbound_for(&uuid, &brand_frame("Vanilla"));
    assert_eq!(frames.len(), 1);
    assert_eq!(brand_values(&frames), vec!["third-party".to_string()]);
    assert!(!brand_values(&frames).contains(&"qexed".to_string()));

    // 第三方注销（或经 remove_plugin 回滚）后，默认兜底自动恢复，无需重启。
    assert_eq!(registry.remove_plugin(&third_id), 1);
    assert_eq!(world.custom_payload_hook_count(), 1);
    let frames = world.handle_inbound_for(&uuid, &brand_frame("Vanilla"));
    assert_eq!(frames.len(), 1);
    assert_eq!(brand_values(&frames), vec!["qexed".to_string()]);
}

#[test]
fn hook_outcomes_priority_and_register_order_are_deterministic() {
    let uuid = Uuid::from_u128(0x8803);
    let world = virtual_world(uuid);
    let channel = "demo:hook";

    let trace = Arc::new(std::sync::Mutex::new(Vec::<&'static str>::new()));
    let make_hook = |tag: &'static str, outcome: CustomPayloadOutcome| -> CustomPayloadHook {
        let trace = trace.clone();
        Arc::new(move |_| {
            trace.lock().unwrap_or_else(|e| e.into_inner()).push(tag);
            outcome.clone()
        })
    };

    // 低优先级、高优先级、同优先级后注册：期望顺序 later > high > low。
    world.register_custom_payload_hook_with_priority(
        channel,
        "low",
        -1,
        make_hook("low", CustomPayloadOutcome::Continue),
    );
    world.register_custom_payload_hook_with_priority(
        channel,
        "high",
        10,
        make_hook("high", CustomPayloadOutcome::Continue),
    );
    world.register_custom_payload_hook(
        channel,
        "later",
        make_hook("later", CustomPayloadOutcome::Reply(b"pong".to_vec())),
    );
    assert_eq!(world.custom_payload_hook_count(), 3);

    let frames = world.handle_inbound_for(&uuid, &inbound_frame(channel, b"ping"));
    // 高优先级（10）先于同优先级后注册（0）执行，Reply 短路低优先级（-1）。
    assert_eq!(
        *trace.lock().unwrap_or_else(|e| e.into_inner()),
        vec!["high", "later"]
    );
    PlayWorld::assert_custom_payload_frame(&frames, channel, b"pong");
    assert_eq!(frames.len(), 1);

    // Handled 短路：不产生帧且后续 hook 不被调用。
    trace.lock().unwrap_or_else(|e| e.into_inner()).clear();
    world.unregister_custom_payload_hook("later");
    world.register_custom_payload_hook_with_priority(
        channel,
        "blocker",
        100,
        make_hook("blocker", CustomPayloadOutcome::Handled),
    );
    let frames = world.handle_inbound_for(&uuid, &inbound_frame(channel, b"ping"));
    assert!(frames.is_empty());
    assert_eq!(
        *trace.lock().unwrap_or_else(|e| e.into_inner()),
        vec!["blocker"]
    );

    // 全部 Continue 时回落到既有白名单/内置处理（echo_brand 配置生效）。
    let brand_uuid = Uuid::from_u128(0x8804);
    let brand_world = virtual_world(brand_uuid);
    let mut config = brand_world.plugin_message_config();
    config.echo_brand = true;
    config.server_brand = "builtin".to_string();
    brand_world.set_plugin_message_config(config);
    brand_world.register_custom_payload_hook(
        MINECRAFT_BRAND_CHANNEL,
        "observer",
        Arc::new(|_| CustomPayloadOutcome::Continue),
    );
    let frames = brand_world.handle_inbound_for(&brand_uuid, &brand_frame("Vanilla"));
    assert_eq!(brand_values(&frames), vec!["builtin".to_string()]);
    assert_eq!(brand_world.player_brand(&brand_uuid).as_deref(), Some("Vanilla"));
}

#[test]
fn unknown_channel_and_malformed_payloads_never_panic() {
    let uuid = Uuid::from_u128(0x8805);
    let world = virtual_world(uuid);
    world.register_default_custom_payload_hook(
        MINECRAFT_BRAND_CHANNEL,
        QexedBrandPlugin::ID,
        default_brand_hook("qexed"),
    );
    world.register_custom_payload_hook(
        "demo:custom",
        "third.party",
        Arc::new(|ctx| CustomPayloadOutcome::Reply(ctx.data.to_vec())),
    );

    // 自定义通道 hook 生效（即便不在白名单）。
    let frames = world.handle_inbound_for(&uuid, &inbound_frame("demo:custom", b"hello"));
    PlayWorld::assert_custom_payload_frame(&frames, "demo:custom", b"hello");

    // 未知通道安全忽略。
    assert!(world
        .handle_inbound_for(&uuid, &inbound_frame("unknown:channel", b"payload"))
        .is_empty());

    // 畸形帧：截断品牌、尾随字节、非法 UTF-8、非法 VarInt、超长通道名、截断 channel 长度。
    let cases = vec![
        inbound_frame(MINECRAFT_BRAND_CHANNEL, &[0x05, b'q', b'e']),
        inbound_frame(MINECRAFT_BRAND_CHANNEL, b"\x05qexed\x00"),
        inbound_frame(MINECRAFT_BRAND_CHANNEL, b"\x02\xff\xfe"),
        inbound_frame(MINECRAFT_BRAND_CHANNEL, b"\x80\x80\x80\x80\x80"),
        inbound_frame(&"a".repeat(300), b"payload"),
        BytesMut::from(&[0x16, 0xff, 0xff, 0xff, 0xff][..]),
        BytesMut::from(&[0x80, 0x80, 0x80, 0x80][..]),
    ];
    for frame in cases {
        assert!(world.handle_inbound_for(&uuid, &frame).is_empty());
    }
    assert_eq!(world.player_brand(&uuid), None);
}

#[test]
fn top_level_api_and_hook_registry_remove_plugin_leave_no_hooks() {
    let uuid = Uuid::from_u128(0x8806);
    let world = virtual_world(uuid);
    let registry = HookRegistry::default();
    registry.bind_play_world(world.clone());

    // 顶层 API：send_brand_payload / custom_payload_frames / 帧断言助手。
    let outbound = world.send_brand_payload("qexed");
    assert_eq!(outbound.len(), 1);
    PlayWorld::assert_custom_payload_frame(&outbound, MINECRAFT_BRAND_CHANNEL, &encode_payload("qexed"));
    assert_eq!(
        parse_custom_payload(&outbound[0].1),
        Some((MINECRAFT_BRAND_CHANNEL.to_string(), &encode_payload("qexed")[..]))
    );
    assert_eq!(PlayWorld::custom_payload_frames(&outbound).len(), 1);

    let brand_id = PluginId::new(QexedBrandPlugin::ID);
    let third_id = PluginId::new("third.party");
    registry.register_default_custom_payload_hook(
        brand_id.clone(),
        MINECRAFT_BRAND_CHANNEL,
        default_brand_hook("qexed"),
    );
    registry.register_custom_payload_hook(
        third_id.clone(),
        MINECRAFT_BRAND_CHANNEL,
        Arc::new(|_| CustomPayloadOutcome::Frames(world_frames())),
    );
    assert_eq!(world.custom_payload_hook_count(), 2);
    assert_eq!(registry.hook_count(), 2);

    // HookRegistry::remove_plugin 清理第三方 hook。
    assert_eq!(registry.remove_plugin(&third_id), 1);
    assert_eq!(world.custom_payload_hook_count(), 1);
    assert_eq!(registry.hook_count(), 1);
    let frames = world.handle_inbound_for(&uuid, &brand_frame("Vanilla"));
    assert_eq!(brand_values(&frames), vec!["qexed".to_string()]);

    // HookRegistry::clear 清理默认兜底 hook，零残留。
    registry.clear();
    assert_eq!(world.custom_payload_hook_count(), 0);
    assert_eq!(registry.hook_count(), 0);
    assert!(registry.plugin_ids().is_empty());
    assert!(world
        .handle_inbound_for(&uuid, &brand_frame("Vanilla"))
        .is_empty());

    // 顶层 unregister_custom_payload_hook(plugin_id) 回滚验证。
    let direct_hook: CustomPayloadHook = Arc::new(|_| CustomPayloadOutcome::Handled);
    assert!(world.register_custom_payload_hook("demo:cleanup", "plugin.x", direct_hook));
    assert_eq!(world.custom_payload_hook_count(), 1);
    assert_eq!(world.unregister_custom_payload_hook("plugin.x"), 1);
    assert_eq!(world.custom_payload_hook_count(), 0);
    assert_eq!(world.unregister_custom_payload_hook("plugin.x"), 0);
}

fn world_frames() -> Vec<(&'static str, Vec<u8>)> {
    vec![(PACKET_CUSTOM_PAYLOAD, custom_payload_payload("demo:frames", b"raw"))]
}

#[test]
fn configuration_brand_defaults_to_qexed_and_third_party_can_override() {
    let registry = HookRegistry::default();
    assert_eq!(
        (&registry as &dyn ConfigurationHooks).server_brand(),
        "qexed"
    );

    // ExamplePlugin 语义的示例品牌先注册，qexed.brand 后注册覆盖为 "qexed"。
    registry.register_configuration(
        PluginId::new("qexed.example"),
        Arc::new(StubConfigurationBrand("qexed-example")),
    );
    registry.register_configuration(
        PluginId::new(QexedBrandPlugin::ID),
        Arc::new(qexed_brand::BrandConfigurationHooks::new("qexed")),
    );
    let configuration = &registry as &dyn ConfigurationHooks;
    assert_eq!(configuration.server_brand(), "qexed");

    // 第三方在 Configuration 阶段后注册可再次覆盖，注销后恢复 "qexed"。
    let third_id = PluginId::new("third.party.brand");
    registry.register_configuration(third_id.clone(), Arc::new(StubConfigurationBrand("custom-brand")));
    assert_eq!(configuration.server_brand(), "custom-brand");
    assert_eq!(registry.remove_plugin(&third_id), 1);
    assert_eq!(configuration.server_brand(), "qexed");

    // 显式优先级覆盖（priority 20 > 10），remove_plugin 后恢复兜底 "qexed"。
    registry.register_configuration_with_priority(
        PluginId::new(QexedBrandPlugin::ID),
        10,
        Arc::new(qexed_brand::BrandConfigurationHooks::new("qexed")),
    );
    registry.register_configuration_with_priority(
        third_id.clone(),
        20,
        Arc::new(StubConfigurationBrand("priority-brand")),
    );
    assert_eq!(configuration.server_brand(), "priority-brand");
    assert_eq!(registry.remove_plugin(&third_id), 1);
    assert_eq!(configuration.server_brand(), "qexed");
}
