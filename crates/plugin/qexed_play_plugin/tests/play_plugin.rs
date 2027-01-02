//! `qexed_play_plugin` 集成测试：26.4.1 Play 插件注册、主版本门控、清理回滚与退化。

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use bytes::BytesMut;
use qexed_kernel::{
    EventBus, KernelError, Plugin, PluginContext, PluginId, PluginManifest,
};
use qexed_hand::ConnectionHooks;
use qexed_packet::net_types::GameProfile;
use qexed_play_world::codec::{
    BUNGEECORD_CHANNEL_MODERN, SERVERBOUND_CUSTOM_PAYLOAD, write_string, write_varint,
};
use qexed_plugin::{HookRegistry, LoginHooks, PluginManager, StaticLoader};
use qexed_play_plugin::{PLAY_PROTOCOL, PlayWorldPlugin, WorldLoginGate};
use qexed_play_world::PlayWorld;
use qexed_protocol::{MAX_PROTOCOL, MIN_PROTOCOL, PROTOCOL_COUNT};
use qexed_sdk_core::{CoreError, CoreSdk};

fn temp_root(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "qexed_play_plugin_{label}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}

fn version_plugin_manifest(id: &str) -> PluginManifest {
    PluginManifest::parse_toml(&format!(
        r#"
id = "{id}"
version = "0.1.0"
api = "0.1"
runtime = "static"
"#
    ))
    .unwrap()
}

#[derive(Clone, Copy)]
enum VersionTarget {
    Protocol(i32),
}

/// 测试插件：在 `on_register` 中设置服务端主版本并记录结果；清理时回滚。
struct VersionPlugin {
    target: VersionTarget,
    outcome: Arc<Mutex<Option<Result<i32, CoreError>>>>,
}

/// 创建 `VersionPlugin` 工厂（每次加载新建实例，共享同一结果槽）。
fn version_plugin_factory(
    target: VersionTarget,
) -> (
    impl Fn() -> Box<dyn Plugin> + Send + Sync + 'static,
    Arc<Mutex<Option<Result<i32, CoreError>>>>,
) {
    let outcome = Arc::new(Mutex::new(None));
    let captured = outcome.clone();
    let factory = move || -> Box<dyn Plugin> {
        Box::new(VersionPlugin {
            target,
            outcome: captured.clone(),
        })
    };
    (factory, outcome)
}

impl Plugin for VersionPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let core: CoreSdk = (*ctx.require::<CoreSdk>()?).clone();
        let id = ctx.id().clone();
        let VersionTarget::Protocol(protocol) = self.target;
        let result = core.set_primary_protocol(&id, protocol);
        *self.outcome.lock().unwrap() = Some(result);
        let cleanup_core = core;
        let cleanup_id = id;
        ctx.on_cleanup(move || {
            cleanup_core.reset_primary_protocol(&cleanup_id);
        });
        Ok(())
    }
}

fn manager_with_play_plugin(label: &str) -> PluginManager {
    let root = temp_root(label);
    let loader = StaticLoader::new();
    loader
        .register_builtin(PlayWorldPlugin::manifest(), || {
            Box::new(PlayWorldPlugin::new())
        })
        .unwrap();
    let mut manager = PluginManager::new(&root);
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&root.join("plugins")).clone();
    assert!(!report.has_errors(), "unexpected failures: {:?}", report.failures);
    assert!(report.is_enabled(PlayWorldPlugin::ID), "report: {report:?}");
    manager
}

#[test]
fn manifest_id_matches_embedded_plugin_id() {
    let manifest = PlayWorldPlugin::manifest();
    assert_eq!(manifest.id, PlayWorldPlugin::ID);
    assert_eq!(manifest.id, "qexed.play.26_4_1");
    assert_eq!(PLAY_PROTOCOL, 779);
    assert!(manifest.validate().is_ok());
}

#[test]
fn login_gate_enforces_admin_rules_on_native_protocols() {
    let core = CoreSdk::new();
    let world = PlayWorld::with_admin(core.clone(), 0, None, None, true);
    let gate = WorldLoginGate::new(core.clone(), world.clone());
    let profile = GameProfile {
        username: "Alice".to_string(),
        ..GameProfile::default()
    };
    assert_eq!(gate.on_profile_ready(779, &profile), Err("You are not white-listed on this server!".to_string()));
    assert!(world.add_whitelist_for(&profile.uuid, "Alice"));
    assert!(gate.on_profile_ready(779, &profile).is_ok());
    assert!(world.ban_for(&profile.uuid, "Alice", "cheating", "console"));
    assert_eq!(
        gate.on_profile_ready(779, &profile),
        Err("You are banned from this server.\nReason: cheating".to_string())
    );

    // 主版本切到非原生世界家族（763）后闸门停用，不干扰旧协议登录。
    let owner = PluginId::new("test.version");
    assert_eq!(core.set_primary_protocol(&owner, 763).unwrap(), 763);
    assert!(gate.on_profile_ready(763, &profile).is_ok());
}

#[test]
fn play_plugin_registers_26_4_1_hooks_and_gates_on_primary_version() {
    let manager = manager_with_play_plugin("gate");
    let id = PluginId::new(PlayWorldPlugin::ID);
    let hooks = manager.hooks();
    let core = manager.core();

    // 默认主版本 779（未显式覆盖）：Play 钩子已注册并启用 40ms tick。
    assert_eq!(core.primary_protocol(), 779);
    assert_eq!(core.primary_game_version(), Some("26.4.1"));
    assert!(!core.primary_protocol_is_explicit());
    assert_eq!(core.primary_protocol_owner(), None);
    let play = ConnectionHooks::play_hooks(&hooks).expect("play hooks registered");
    assert_eq!(play.tick_interval(), Some(std::time::Duration::from_millis(40)));
    assert!(!play.pending_work());
    assert!(ConnectionHooks::login_hooks(&hooks).is_some(), "login gate registered");
    assert_eq!(hooks.plugin_ids(), vec![id]);

    // 777（26.3）与 769（1.21.4）属于经 qexed_translate 投影到 779 权威层的
    // 原生世界转译家族（764..=779）：主版本改为它们时插件保持激活。
    let other = PluginId::new("test.version");
    for protocol in [777, 769] {
        assert_eq!(core.set_primary_protocol(&other, protocol).unwrap(), protocol);
        assert_eq!(core.primary_protocol(), protocol);
        assert!(core.primary_protocol_is_explicit());
        assert_eq!(core.primary_protocol_owner(), Some(other.clone()));
        let play = ConnectionHooks::play_hooks(&hooks).expect("play hooks registered");
        assert_eq!(
            play.tick_interval(),
            Some(std::time::Duration::from_millis(40)),
            "protocol {protocol} should keep native world hooks active"
        );
    }

    // 合法主版本覆盖（协议号 4 = 1.7.2，非原生转译家族）：26.4.1 插件自动停用。
    assert_eq!(core.set_primary_protocol(&other, 4).unwrap(), 4);
    assert_eq!(core.primary_protocol(), 4);
    assert_eq!(
        core.primary_game_version(),
        qexed_protocol::game_version_of_protocol(4)
    );
    assert!(core.primary_protocol_is_explicit());
    assert_eq!(core.primary_protocol_owner(), Some(other.clone()));
    let play = ConnectionHooks::play_hooks(&hooks).expect("play hooks still registered");
    assert_eq!(play.tick_interval(), None);

    // 非法协议号/版本名：拒绝且不改变当前主版本。
    assert!(matches!(
        core.set_primary_protocol(&other, 780),
        Err(CoreError::UnsupportedProtocol(780))
    ));
    assert!(matches!(
        core.set_primary_protocol(&other, 0),
        Err(CoreError::UnsupportedProtocol(0))
    ));
    assert!(matches!(
        core.set_primary_protocol(&other, 6),
        Err(CoreError::UnsupportedProtocol(6))
    ));
    assert_eq!(core.primary_protocol(), 4);
    assert!(matches!(
        core.set_primary_game_version(&other, "9.9.9"),
        Err(CoreError::UnknownMinecraftVersion(ref v)) if v == "9.9.9"
    ));
    assert_eq!(core.primary_protocol(), 4);

    // 合法版本名（含 779 对应版本）：恢复 26.4.1 后插件重新激活。
    assert_eq!(core.set_primary_game_version(&other, "26.4.1").unwrap(), 779);
    assert_eq!(core.primary_protocol(), 779);
    let play = ConnectionHooks::play_hooks(&hooks).expect("play hooks registered");
    assert_eq!(play.tick_interval(), Some(std::time::Duration::from_millis(40)));

    // 受支持目录与解析 API。
    let supported = core.supported_protocols();
    assert_eq!(supported.len(), PROTOCOL_COUNT);
    assert_eq!(supported.first(), Some(&MIN_PROTOCOL));
    assert_eq!(supported.last(), Some(&MAX_PROTOCOL));
    assert!(CoreSdk::is_protocol_supported(779));
    assert!(!CoreSdk::is_protocol_supported(780));
    assert_eq!(CoreSdk::resolve_protocol("1.21.4"), Some(769));
    assert_eq!(CoreSdk::resolve_protocol("26_4_1"), Some(779));
    assert_eq!(CoreSdk::resolve_protocol("26.3"), Some(777));

    // 归属校验：非归属插件无法回滚；归属插件回滚后恢复默认 779。
    let owner = core.primary_protocol_owner().unwrap();
    assert_eq!(owner, other);
    let intruder = PluginId::new("test.intruder");
    assert!(!core.reset_primary_protocol(&intruder));
    assert_eq!(core.primary_protocol(), 779);
    assert!(core.reset_primary_protocol(&owner));
    assert_eq!(core.primary_protocol(), 779);
    assert!(!core.primary_protocol_is_explicit());
    assert_eq!(core.primary_protocol_owner(), None);
    let play = ConnectionHooks::play_hooks(&hooks).expect("play hooks registered");
    assert_eq!(play.tick_interval(), Some(std::time::Duration::from_millis(40)));
}

#[test]
fn plugin_manager_registers_shared_server_version_service() {
    let manager = manager_with_play_plugin("service");
    let service = manager
        .shared()
        .services()
        .require::<qexed_protocol::ServerVersion>()
        .expect("ServerVersion service registered");
    assert_eq!(service.primary(), 779);
    assert!(!service.is_explicit());

    let core = manager.core();
    let other = PluginId::new("test.service");
    assert_eq!(core.set_primary_protocol(&other, 4).unwrap(), 4);
    assert_eq!(service.primary(), 4);
    assert!(service.is_explicit());
    assert_eq!(
        service.primary_game_version(),
        qexed_protocol::game_version_of_protocol(4)
    );

    assert!(core.reset_primary_protocol(&other));
    assert_eq!(service.primary(), 779);
    assert!(!service.is_explicit());
}

#[test]
fn unregistered_play_plugin_degrades_to_minimal_baseline() {
    let root = temp_root("minimal");
    let mut manager = PluginManager::new(&root);
    let report = manager.load_all(&root.join("plugins")).clone();
    assert!(!report.has_errors(), "unexpected failures: {:?}", report.failures);
    let hooks = manager.hooks();
    assert!(ConnectionHooks::play_hooks(&hooks).is_none());
    assert!(hooks.is_empty());
}

#[test]
fn disabling_play_plugin_removes_hooks_and_shutdown_resets_version_owner() {
    let root = temp_root("cleanup");
    let (version_factory, outcome) = version_plugin_factory(VersionTarget::Protocol(4));
    let version_id = PluginId::new("test.version_setter");
    let loader = StaticLoader::new();
    loader
        .register_builtin(PlayWorldPlugin::manifest(), || {
            Box::new(PlayWorldPlugin::new())
        })
        .unwrap();
    let manifest = version_plugin_manifest(version_id.as_str());
    loader
        .register_builtin(manifest, version_factory)
        .unwrap();
    let mut manager = PluginManager::new(&root);
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&root.join("plugins")).clone();
    assert!(!report.has_errors(), "unexpected failures: {:?}", report.failures);
    assert!(report.is_enabled(PlayWorldPlugin::ID));
    assert!(report.is_enabled(version_id.as_str()));

    // 测试插件把主版本设为 4（1.7.2，非原生转译家族）：26.4.1 插件自动停用。
    assert!(matches!(*outcome.lock().unwrap(), Some(Ok(4))));
    assert_eq!(manager.core().primary_protocol(), 4);
    assert_eq!(manager.core().primary_protocol_owner(), Some(version_id.clone()));
    let hooks = manager.hooks();
    let play = ConnectionHooks::play_hooks(&hooks).expect("play hooks registered");
    assert_eq!(play.tick_interval(), None);

    // 禁用版本插件：其 cleanup 回滚主版本到默认 779，26.4.1 插件重新激活。
    manager.host_mut().disable(&version_id).unwrap();
    assert_eq!(manager.core().primary_protocol(), 779);
    assert!(!manager.core().primary_protocol_is_explicit());
    assert_eq!(manager.core().primary_protocol_owner(), None);
    let play = ConnectionHooks::play_hooks(&hooks).expect("play hooks registered");
    assert_eq!(play.tick_interval(), Some(std::time::Duration::from_millis(40)));

    // 退出清理：全部插件钩子移除、主版本恢复默认。
    assert!(manager.shutdown().is_empty());
    assert!(manager.hooks().is_empty());
    assert_eq!(manager.core().primary_protocol(), 779);
    assert!(!manager.core().primary_protocol_is_explicit());
}

#[test]
fn invalid_version_plugin_does_not_change_primary_version() {
    let root = temp_root("invalid");
    let (version_factory, outcome) = version_plugin_factory(VersionTarget::Protocol(780));
    let version_id = PluginId::new("test.bad_version");
    let loader = StaticLoader::new();
    loader
        .register_builtin(PlayWorldPlugin::manifest(), || {
            Box::new(PlayWorldPlugin::new())
        })
        .unwrap();
    loader
        .register_builtin(version_plugin_manifest(version_id.as_str()), version_factory)
        .unwrap();
    let mut manager = PluginManager::new(&root);
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&root.join("plugins")).clone();
    assert!(!report.has_errors(), "unexpected failures: {:?}", report.failures);
    assert!(matches!(
        *outcome.lock().unwrap(),
        Some(Err(CoreError::UnsupportedProtocol(780)))
    ));
    assert_eq!(manager.core().primary_protocol(), 779);
    assert!(!manager.core().primary_protocol_is_explicit());
    assert_eq!(manager.core().primary_protocol_owner(), None);
    let hooks = manager.hooks();
    let play = ConnectionHooks::play_hooks(&hooks).expect("play hooks registered");
    assert_eq!(play.tick_interval(), Some(std::time::Duration::from_millis(40)));
    assert!(manager.shutdown().is_empty());
}

#[test]
fn velocity_forwarded_address_reaches_play_world_ip_response() {
    let core = CoreSdk::new();
    let world = PlayWorld::with_view_radius(core.clone(), 0);
    world.reset_plugin_message_state();

    let registry = HookRegistry::new(EventBus::new());
    let gate: Arc<dyn LoginHooks> = Arc::new(WorldLoginGate::new(core.clone(), world.clone()));
    registry.register_login(PluginId::new(PlayWorldPlugin::ID), gate);

    let profile = GameProfile {
        username: "ProxyPlayer".to_string(),
        ..GameProfile::default()
    };
    let uuid = profile.uuid;
    world.spawn_frames_for(&uuid, &profile.username);

    // 未注入转发地址时 `IP` 回退到 loopback。
    assert_eq!(
        world.player_remote_address(&uuid),
        ("127.0.0.1".to_string(), 25565)
    );

    // 登录期 Velocity 验签通过后，经 HookRegistry -> WorldLoginGate 写入 PlayWorld。
    registry
        .login_hooks()
        .expect("login gate registered")
        .on_forwarded_address(779, &profile, "203.0.113.7:54321");
    assert_eq!(
        world.player_remote_address(&uuid),
        ("203.0.113.7".to_string(), 54321)
    );

    // `bungeecord:main` `IP` 子通道：Java writeUTF("IP") + writeUTF(host) + i32(port)。
    let mut body = Vec::new();
    body.extend_from_slice(&2_u16.to_be_bytes());
    body.extend_from_slice(b"IP");
    let mut frame = Vec::new();
    write_varint(&mut frame, SERVERBOUND_CUSTOM_PAYLOAD);
    write_string(&mut frame, BUNGEECORD_CHANNEL_MODERN);
    frame.extend_from_slice(&body);
    let frames = world.handle_inbound_for(&uuid, &BytesMut::from(&frame[..]));
    let expected_ip = b"\x00\x02IP\x00\x0b203.0.113.7\x00\x00\xd4\x31";
    PlayWorld::assert_plugin_message_frame(&frames, BUNGEECORD_CHANNEL_MODERN, expected_ip);

    // 主版本不在原生世界家族时闸门停用，不注入地址（保持旧协议零行为变化）。
    let owner = PluginId::new("test.version");
    assert_eq!(core.set_primary_protocol(&owner, 763).unwrap(), 763);
    world.clear_plugin_message_state_for(&uuid);
    registry
        .login_hooks()
        .expect("login gate registered")
        .on_forwarded_address(763, &profile, "198.51.100.9:1234");
    assert_eq!(
        world.player_remote_address(&uuid),
        ("127.0.0.1".to_string(), 25565)
    );
}
