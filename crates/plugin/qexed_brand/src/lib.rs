//! `qexed_brand`：默认内建 MIT 品牌插件。
//!
//! - Configuration 阶段通过 [`ConfigurationHooks::server_brand`] 提供默认品牌 `"qexed"`；
//!   后注册的第三方插件可覆盖该品牌（[`HookRegistry`] 的 brand 聚合为后注册非空覆盖）。
//! - Play 阶段以**默认/最低优先级（fallback）**在 `minecraft:brand` 注册
//!   [`CustomPayloadHook`]：收到客户端品牌帧后回显 VarInt 长度 + UTF-8 品牌串 `"qexed"`。
//! - 第三方插件在同一通道注册常规 hook 即顶替兜底（不叠加、不重复回显品牌帧）；
//!   第三方注销后默认回显无需重启即自动恢复。
//! - 品牌字符串可通过 [`QexedBrandPlugin::with_brand`] 或服务端 `QEXED_BRAND` 配置；
//!   默认与协议 779 口径一致，不改变既有 Configuration 流程。
//! - 清单声明依赖 `qexed.example`，使内核依赖拓扑保证 `ExamplePlugin` 先于本插件启用，
//!   从而 `HookRegistry` 的后注册品牌聚合确定性地以 `"qexed"` 作为默认品牌；
//!   第三方插件仍可通过后注册或 [`HookRegistry::register_configuration_with_priority`] 覆盖。

use std::borrow::Cow;
use std::sync::Arc;

pub use qexed_configuration::ConfigurationHooks;
use qexed_kernel::{KernelError, Plugin, PluginContext, PluginManifest};
use qexed_play_world::{
    CustomPayloadContext, CustomPayloadHook, CustomPayloadOutcome, MINECRAFT_BRAND_CHANNEL,
    decode_brand_payload, encode_brand_payload,
};
use qexed_plugin::HookRegistry;

/// 默认服务端品牌串。
pub const DEFAULT_BRAND: &str = "qexed";

/// 插件 id（与 `plugin.toml` 一致）。
pub const PLUGIN_ID: &str = "qexed.brand";

/// `minecraft:brand` 载荷编解码（VarInt 长度前缀 UTF-8 品牌串）。
pub use qexed_play_world::{decode_brand_payload as decode_payload, encode_brand_payload as encode_payload};

/// Configuration 阶段品牌钩子实现。
#[derive(Debug, Clone)]
pub struct BrandConfigurationHooks {
    brand: String,
}

impl BrandConfigurationHooks {
    /// 使用指定品牌串创建钩子。
    pub fn new(brand: impl Into<String>) -> Self {
        Self { brand: brand.into() }
    }

    /// 当前品牌串。
    pub fn brand(&self) -> &str {
        &self.brand
    }
}

impl ConfigurationHooks for BrandConfigurationHooks {
    fn server_brand(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.brand)
    }
}

/// 构造 `minecraft:brand` 的默认兜底 hook。
///
/// 只接受可解析的客户端品牌帧；畸形帧安全忽略（`Continue`，不回显）。
/// 有效帧以 [`CustomPayloadOutcome::Reply`] 回显编码后的品牌串。
pub fn default_brand_hook(brand: impl Into<String>) -> CustomPayloadHook {
    let brand = Arc::new(brand.into());
    Arc::new(move |ctx: &CustomPayloadContext<'_>| {
        if ctx.channel != MINECRAFT_BRAND_CHANNEL || decode_brand_payload(ctx.data).is_none() {
            return CustomPayloadOutcome::Continue;
        }
        CustomPayloadOutcome::Reply(encode_brand_payload(&brand))
    })
}

/// 默认内建品牌插件（MIT）。
pub struct QexedBrandPlugin {
    brand: String,
}

impl Default for QexedBrandPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl QexedBrandPlugin {
    /// 插件 id（与 [`PLUGIN_ID`] / `plugin.toml` 一致）。
    pub const ID: &'static str = PLUGIN_ID;

    /// 使用默认品牌 `"qexed"` 创建插件。
    pub fn new() -> Self {
        Self::with_brand(DEFAULT_BRAND)
    }

    /// 使用自定义品牌串创建插件（空串视为无配置，回退 [`DEFAULT_BRAND`]）。
    pub fn with_brand(brand: impl Into<String>) -> Self {
        let brand = brand.into();
        let brand = if brand.is_empty() {
            DEFAULT_BRAND.to_string()
        } else {
            brand
        };
        Self { brand }
    }

    /// 当前品牌串。
    pub fn brand(&self) -> &str {
        &self.brand
    }

    /// 内嵌清单（来自本 crate 的 `plugin.toml`）。
    pub fn manifest() -> PluginManifest {
        PluginManifest::parse_toml(include_str!("../plugin.toml"))
            .expect("embedded qexed_brand manifest is valid")
    }
}

impl Plugin for QexedBrandPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let hooks: HookRegistry = (*ctx.require::<HookRegistry>()?).clone();
        let id = ctx.id().clone();
        let brand = self.brand.clone();

        let configuration: Arc<dyn ConfigurationHooks> =
            Arc::new(BrandConfigurationHooks::new(brand.clone()));
        hooks.register_configuration(id.clone(), configuration);
        hooks.register_default_custom_payload_hook(
            id.clone(),
            MINECRAFT_BRAND_CHANNEL,
            default_brand_hook(brand),
        );

        let cleanup = hooks.clone();
        let cleanup_id = id;
        ctx.on_cleanup(move || {
            cleanup.remove_plugin(&cleanup_id);
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use bytes::BytesMut;
    use qexed_kernel::PluginId;
    use qexed_play_world::codec::{
        PACKET_CUSTOM_PAYLOAD, SERVERBOUND_CUSTOM_PAYLOAD, parse_custom_payload, write_string,
        write_varint,
    };
    use qexed_play_world::{CustomPayloadOutcome, PlayWorld};
    use qexed_plugin::{HookRegistry, PluginManager, StaticLoader};
    use uuid::Uuid;

    use super::*;

    fn brand_frame(channel: &str, data: &[u8]) -> BytesMut {
        let mut frame = Vec::new();
        write_varint(&mut frame, SERVERBOUND_CUSTOM_PAYLOAD);
        write_string(&mut frame, channel);
        frame.extend_from_slice(data);
        BytesMut::from(&frame[..])
    }

    fn test_world() -> Arc<PlayWorld> {
        let world = PlayWorld::with_view_radius(qexed_sdk_core::CoreSdk::default(), 0);
        world.reset_plugin_message_state();
        world.clear_custom_payload_hooks();
        world
    }

    #[test]
    fn brand_payload_codec_roundtrips_and_rejects_malformed_frames() {
        let encoded = encode_brand_payload("qexed");
        assert_eq!(encoded, b"\x05qexed");
        assert_eq!(decode_brand_payload(&encoded).as_deref(), Some("qexed"));
        assert_eq!(decode_brand_payload(&encode_brand_payload("")).as_deref(), Some(""));
        assert_eq!(decode_brand_payload(&encode_brand_payload("第三方")).as_deref(), Some("第三方"));

        // 截断长度、长度越界、尾随字节、非法 UTF-8、控制字符均安全拒绝。
        for bad in [
            &b""[..],
            &b"\x05qex"[..],
            &b"\x05qexed\x00"[..],
            &b"\x02\xff\xfe"[..],
            &encode_brand_payload("a\nb")[..],
        ] {
            assert_eq!(decode_brand_payload(bad), None, "bad={bad:?}");
        }
    }

    #[test]
    fn manifest_and_configuration_brand_default_to_qexed() {
        let manifest = QexedBrandPlugin::manifest();
        assert_eq!(manifest.id, "qexed.brand");
        assert_eq!(manifest.runtime, qexed_kernel::PluginRuntime::Static);
        assert_eq!(manifest.version, "0.1.0");

        let hooks = BrandConfigurationHooks::new(DEFAULT_BRAND);
        assert_eq!(hooks.brand(), "qexed");
        assert_eq!(hooks.server_brand(), "qexed");
    }

    #[test]
    fn plugin_manager_registers_and_cleans_up_brand_hooks() {
        let root = std::env::temp_dir().join(format!(
            "qexed_brand_test_{}_{}",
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
            .register_builtin(QexedBrandPlugin::manifest(), || Box::new(QexedBrandPlugin::new()))
            .expect("valid builtin manifest");
        let mut manager = PluginManager::new(&root);
        manager.add_loader(Box::new(loader));
        let report = manager.load_all(&root.join("plugins")).clone();
        assert!(report.is_enabled(QexedBrandPlugin::ID), "{:?}", report.failures);
        assert!(!report.has_errors(), "{:?}", report.failures);

        let registry = manager.hooks();
        let config = &registry as &dyn ConfigurationHooks;
        assert_eq!(config.server_brand(), "qexed");

        let world = test_world();
        let uuid = Uuid::from_u128(0x1001);
        world.spawn_frames_for(&uuid, "Virtual");
        registry.bind_play_world(world.clone());
        assert_eq!(world.custom_payload_hook_count(), 1);

        let frames = world.handle_inbound_for(&uuid, &brand_frame(MINECRAFT_BRAND_CHANNEL, &encode_brand_payload("Vanilla")));
        PlayWorld::assert_custom_payload_frame(&frames, MINECRAFT_BRAND_CHANNEL, &encode_brand_payload("qexed"));
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].0, PACKET_CUSTOM_PAYLOAD);
        assert_eq!(world.player_brand(&uuid).as_deref(), None); // hook 短路，不进入内置记录路径

        manager.shutdown();
        assert_eq!(world.custom_payload_hook_count(), 0);
        assert_eq!(registry.hook_count(), 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn repeated_inbound_is_idempotent_and_malformed_frames_never_panic() {
        let world = test_world();
        let uuid = Uuid::from_u128(0x1002);
        world.spawn_frames_for(&uuid, "Virtual");
        let hook = default_brand_hook("qexed");
        assert!(world.register_default_custom_payload_hook(MINECRAFT_BRAND_CHANNEL, QexedBrandPlugin::ID, hook));

        let valid = brand_frame(MINECRAFT_BRAND_CHANNEL, &encode_brand_payload("Fabric"));
        for _ in 0..3 {
            let frames = world.handle_inbound_for(&uuid, &valid);
            assert_eq!(frames.len(), 1);
            PlayWorld::assert_custom_payload_frame(&frames, MINECRAFT_BRAND_CHANNEL, &encode_brand_payload("qexed"));
        }

        for bad in [
            brand_frame(MINECRAFT_BRAND_CHANNEL, &[0x05, b'q', b'e']),
            brand_frame(MINECRAFT_BRAND_CHANNEL, b"\x05qexed\x00"),
            brand_frame(MINECRAFT_BRAND_CHANNEL, b"\xff\xff\xff"),
            brand_frame("minecraft:unknown", b"payload"),
            BytesMut::from(&[0x80, 0x80, 0x80, 0x80][..]),
        ] {
            assert!(world.handle_inbound_for(&uuid, &bad).is_empty());
        }
        assert_eq!(world.custom_payload_hook_count(), 1);
    }

    #[test]
    fn third_party_replaces_default_and_unregister_restores_fallback() {
        let world = test_world();
        let uuid = Uuid::from_u128(0x1003);
        world.spawn_frames_for(&uuid, "Virtual");
        assert!(world.register_default_custom_payload_hook(
            MINECRAFT_BRAND_CHANNEL,
            QexedBrandPlugin::ID,
            default_brand_hook("qexed"),
        ));

        let inbound = brand_frame(MINECRAFT_BRAND_CHANNEL, &encode_brand_payload("Vanilla"));
        let frames = world.handle_inbound_for(&uuid, &inbound);
        assert_eq!(frames.len(), 1);
        PlayWorld::assert_custom_payload_frame(&frames, MINECRAFT_BRAND_CHANNEL, &encode_brand_payload("qexed"));

        let third_party: CustomPayloadHook = Arc::new(|ctx| {
            if decode_brand_payload(ctx.data).is_some() {
                CustomPayloadOutcome::Reply(encode_brand_payload("third-party"))
            } else {
                CustomPayloadOutcome::Continue
            }
        });
        assert!(world.register_custom_payload_hook(
            MINECRAFT_BRAND_CHANNEL,
            "third.party",
            third_party.clone(),
        ));
        assert_eq!(world.custom_payload_hook_count(), 2);

        let frames = world.handle_inbound_for(&uuid, &inbound);
        assert_eq!(frames.len(), 1);
        assert_eq!(
            parse_custom_payload(&frames[0].1),
            Some((MINECRAFT_BRAND_CHANNEL.to_string(), &encode_brand_payload("third-party")[..]))
        );

        assert_eq!(world.unregister_custom_payload_hook("third.party"), 1);
        let frames = world.handle_inbound_for(&uuid, &inbound);
        assert_eq!(frames.len(), 1);
        PlayWorld::assert_custom_payload_frame(&frames, MINECRAFT_BRAND_CHANNEL, &encode_brand_payload("qexed"));
        assert_eq!(world.custom_payload_hook_count(), 1);
    }

    #[test]
    fn hook_registry_remove_plugin_leaves_no_hooks() {
        let registry = HookRegistry::default();
        let world = test_world();
        let uuid = Uuid::from_u128(0x1004);
        world.spawn_frames_for(&uuid, "Virtual");
        registry.bind_play_world(world.clone());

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
            Arc::new(|_| CustomPayloadOutcome::Reply(encode_brand_payload("third-party"))),
        );
        assert_eq!(world.custom_payload_hook_count(), 2);
        assert_eq!(registry.hook_count(), 2);

        assert_eq!(registry.remove_plugin(&third_id), 1);
        assert_eq!(world.custom_payload_hook_count(), 1);
        let frames = world.handle_inbound_for(
            &uuid,
            &brand_frame(MINECRAFT_BRAND_CHANNEL, &encode_brand_payload("Vanilla")),
        );
        PlayWorld::assert_custom_payload_frame(&frames, MINECRAFT_BRAND_CHANNEL, &encode_brand_payload("qexed"));

        registry.clear();
        assert_eq!(world.custom_payload_hook_count(), 0);
        assert_eq!(registry.hook_count(), 0);
        assert!(registry.plugin_ids().is_empty());
        let _ = brand_id;
    }
}
