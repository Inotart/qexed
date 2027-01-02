//! `HookRegistry` 聚合测试：多插件顺序、拒绝/丢帧/合并、品牌覆盖、包钩子链、冷事件。

use std::borrow::Cow;
use std::error::Error;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::BytesMut;
use qexed_configuration::ConfigurationHooks;
use qexed_hand::ConnectionHooks;
use qexed_kernel::{
    ConnectionClosed, ConnectionOpened, EventBus, EventPriority, HandshakeReceived, LoginFailed,
    LoginSucceeded, PlayEntered, PlayExited, PluginId,
};
use qexed_login::{LoginError, LoginHooks, LoginOutcome};
use qexed_network::PacketHook;
use qexed_packet::net_types::GameProfile;
use qexed_play::PlayHooks;
use qexed_plugin::HookRegistry;
use qexed_status::StatusHooks;
use serde_json::Value;

struct PluginHooks {
    tag: &'static str,
    brand: Option<&'static str>,
    tick: Option<Duration>,
    reject_login: bool,
    drop_clientbound: Option<&'static str>,
}

impl PluginHooks {
    fn new(tag: &'static str) -> Self {
        Self {
            tag,
            brand: None,
            tick: None,
            reject_login: false,
            drop_clientbound: None,
        }
    }
}

impl StatusHooks for PluginHooks {
    fn on_status_response(&self, _protocol: i32, response: &mut Value) {
        let entry = response
            .as_object_mut()
            .unwrap()
            .entry("order")
            .or_insert_with(|| Value::Array(Vec::new()));
        entry.as_array_mut().unwrap().push(Value::String(self.tag.to_string()));
    }

    fn on_ping(&self, _protocol: i32, time: &mut i64) {
        *time += 1;
    }
}

impl LoginHooks for PluginHooks {
    fn on_login_begin(&self, _protocol: i32) -> Result<(), String> {
        if self.reject_login {
            Err(format!("{} denied", self.tag))
        } else {
            Ok(())
        }
    }

    fn on_username(&self, _protocol: i32, username: &mut String) {
        username.push_str(&format!("+{}", self.tag));
    }

    fn on_profile(&self, _protocol: i32, profile: &mut GameProfile) {
        profile.username.push_str(&format!("+{}", self.tag));
    }
}

impl ConfigurationHooks for PluginHooks {
    fn server_brand(&self) -> Cow<'_, str> {
        match self.brand {
            Some(brand) => Cow::Borrowed(brand),
            None => Cow::Borrowed("qexed"),
        }
    }

    fn on_outbound_frame(&self, _name: &str, payload: &mut Vec<u8>) {
        payload.extend_from_slice(self.tag.as_bytes());
    }

    fn on_inbound_frame(&self, _name: &str, payload: &[u8]) {
        if payload == self.tag.as_bytes() {
            // 仅观测；聚合测试通过 outbound 负载确认顺序。
        }
    }
}

impl PlayHooks for PluginHooks {
    fn on_play_enter(
        &self,
        _protocol: i32,
        _profile: &GameProfile,
        baseline: &mut Vec<(&'static str, Vec<u8>)>,
    ) {
        baseline.push(("minecraft:tag", self.tag.as_bytes().to_vec()));
    }

    fn tick_interval(&self) -> Option<Duration> {
        self.tick
    }

    fn on_tick(
        &self,
        _protocol: i32,
        tick: u64,
        _profile: &GameProfile,
    ) -> Vec<(&'static str, Vec<u8>)> {
        vec![("minecraft:tick", format!("{}:{tick}", self.tag).into_bytes())]
    }

    fn on_clientbound(&self, _protocol: i32, name: &str, _payload: &mut Vec<u8>) -> bool {
        Some(name) != self.drop_clientbound
    }

    fn on_serverbound(&self, _protocol: i32, frame: &mut BytesMut) -> bool {
        !frame.is_empty() && frame[0] != 0xff
    }
}

struct AppendByte {
    byte: u8,
    drop_outbound: bool,
}

impl PacketHook for AppendByte {
    fn on_outbound(
        &self,
        mut frame: BytesMut,
    ) -> Result<Option<BytesMut>, Box<dyn Error + Send + Sync>> {
        if self.drop_outbound {
            return Ok(None);
        }
        frame.extend_from_slice(&[self.byte]);
        Ok(Some(frame))
    }

    fn on_inbound(
        &self,
        mut frame: BytesMut,
    ) -> Result<Option<BytesMut>, Box<dyn Error + Send + Sync>> {
        frame.extend_from_slice(&[self.byte]);
        Ok(Some(frame))
    }
}

fn register_all(registry: &HookRegistry, id: &str, hooks: Arc<PluginHooks>) {
    let plugin = PluginId::new(id);
    let status: Arc<dyn StatusHooks> = hooks.clone();
    registry.register_status(plugin.clone(), status);
    let login: Arc<dyn LoginHooks> = hooks.clone();
    registry.register_login(plugin.clone(), login);
    let configuration: Arc<dyn ConfigurationHooks> = hooks.clone();
    registry.register_configuration(plugin.clone(), configuration);
    let play: Arc<dyn PlayHooks> = hooks;
    registry.register_play(plugin, play);
}

#[test]
fn aggregates_hooks_in_registration_order_and_removes_per_plugin() {
    let registry = HookRegistry::default();
    assert!(registry.is_empty());
    assert!(registry.status_hooks().is_none());
    assert!(registry.login_hooks().is_none());
    assert!(registry.configuration_hooks().is_none());
    assert!(registry.play_hooks().is_none());
    assert!(registry.packet_hook().is_none());

    let a = Arc::new(PluginHooks {
        brand: Some("brand-a"),
        tick: Some(Duration::from_millis(100)),
        ..PluginHooks::new("a")
    });
    let b = Arc::new(PluginHooks {
        brand: Some("brand-b"),
        tick: Some(Duration::from_millis(50)),
        drop_clientbound: Some("minecraft:drop"),
        ..PluginHooks::new("b")
    });
    register_all(&registry, "plugin.a", a.clone());
    register_all(&registry, "plugin.b", b.clone());
    assert_eq!(registry.hook_count(), 8);
    assert_eq!(
        registry.plugin_ids(),
        vec![PluginId::new("plugin.a"), PluginId::new("plugin.b")]
    );

    let status = registry.status_hooks().expect("status hooks");
    let mut response = serde_json::json!({"version": "test"});
    status.on_status_response(779, &mut response);
    assert_eq!(response["order"], serde_json::json!(["a", "b"]));
    let mut time = 10;
    status.on_ping(779, &mut time);
    assert_eq!(time, 12);

    let login = registry.login_hooks().expect("login hooks");
    assert!(login.on_login_begin(779).is_ok());
    let mut username = "Steve".to_string();
    login.on_username(779, &mut username);
    assert_eq!(username, "Steve+a+b");
    let mut profile = GameProfile::default();
    login.on_profile(779, &mut profile);
    assert_eq!(profile.username, "+a+b");

    let configuration = registry.configuration_hooks().expect("configuration hooks");
    assert_eq!(configuration.server_brand(), "brand-b");
    let mut payload = Vec::new();
    configuration.on_outbound_frame("minecraft:test", &mut payload);
    assert_eq!(payload, b"ab");

    let play = registry.play_hooks().expect("play hooks");
    assert_eq!(play.tick_interval(), Some(Duration::from_millis(50)));
    let frames = play.on_tick(779, 7, &profile);
    assert_eq!(frames.len(), 2);
    assert_eq!(frames[0].1, b"a:7");
    assert_eq!(frames[1].1, b"b:7");
    let mut baseline = Vec::new();
    play.on_play_enter(779, &profile, &mut baseline);
    assert_eq!(baseline.len(), 2);
    assert_eq!(baseline[0].1, b"a");
    assert_eq!(baseline[1].1, b"b");

    let mut keep = Vec::new();
    assert!(play.on_clientbound(779, "minecraft:keep", &mut keep));
    let mut dropped = Vec::new();
    assert!(!play.on_clientbound(779, "minecraft:drop", &mut dropped));
    let mut inbound = BytesMut::from(&[1_u8][..]);
    assert!(play.on_serverbound(779, &mut inbound));
    let mut blocked = BytesMut::from(&[0xff_u8][..]);
    assert!(!play.on_serverbound(779, &mut blocked));

    // 移除 plugin.b 后仅剩 plugin.a 的钩子。
    assert_eq!(registry.remove_plugin(&PluginId::new("plugin.b")), 4);
    assert_eq!(registry.hook_count(), 4);
    assert_eq!(configuration.server_brand(), "brand-a");
    assert_eq!(play.tick_interval(), Some(Duration::from_millis(100)));
    assert_eq!(registry.remove_plugin(&PluginId::new("plugin.a")), 4);
    assert!(registry.is_empty());
    assert!(registry.status_hooks().is_none());
}

#[test]
fn login_begin_rejection_stops_chain_and_reports_first_reason() {
    let registry = HookRegistry::default();
    register_all(&registry, "plugin.ok", Arc::new(PluginHooks::new("ok")));
    let mut reject = PluginHooks::new("reject");
    reject.reject_login = true;
    register_all(&registry, "plugin.reject", Arc::new(reject));
    register_all(&registry, "plugin.after", Arc::new(PluginHooks::new("after")));
    let login = registry.login_hooks().expect("login hooks");
    assert_eq!(login.on_login_begin(779), Err("reject denied".to_string()));
}

#[test]
fn packet_hook_chain_applies_in_order_and_any_drop_discards_frame() {
    let registry = HookRegistry::default();
    registry.register_packet_hook(
        "plugin.one",
        Arc::new(AppendByte {
            byte: 1,
            drop_outbound: false,
        }),
    );
    registry.register_packet_hook(
        "plugin.two",
        Arc::new(AppendByte {
            byte: 2,
            drop_outbound: false,
        }),
    );
    let hook = ConnectionHooks::packet_hook(&registry).expect("packet hook installed");
    let out = hook
        .on_outbound(BytesMut::from(&[0_u8][..]))
        .expect("outbound ok")
        .expect("frame kept");
    assert_eq!(&out[..], &[0, 1, 2]);
    let inbound = hook
        .on_inbound(BytesMut::from(&[9_u8][..]))
        .expect("inbound ok")
        .expect("frame kept");
    assert_eq!(&inbound[..], &[9, 1, 2]);

    // 注册丢帧钩子（替换 plugin.two）：出站直接丢弃，后续钩子不再执行。
    let calls = Arc::new(AtomicUsize::new(0));
    struct CountingDrop(Arc<AtomicUsize>);
    impl PacketHook for CountingDrop {
        fn on_outbound(
            &self,
            _frame: BytesMut,
        ) -> Result<Option<BytesMut>, Box<dyn Error + Send + Sync>> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(None)
        }
    }
    registry.register_packet_hook(
        "plugin.two",
        Arc::new(AppendByte {
            byte: 2,
            drop_outbound: true,
        }),
    );
    assert!(hook
        .on_outbound(BytesMut::from(&[0_u8][..]))
        .expect("outbound ok")
        .is_none());

    registry.remove_plugin(&PluginId::new("plugin.two"));
    registry.register_packet_hook("plugin.two", Arc::new(CountingDrop(calls.clone())));
    assert!(hook
        .on_outbound(BytesMut::from(&[0_u8][..]))
        .expect("outbound ok")
        .is_none());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn lifecycle_events_are_published_to_cold_event_bus() {
    let bus = EventBus::new();
    let seen = Arc::new(Mutex::new(Vec::new()));
    {
        let seen = seen.clone();
        bus.subscribe::<ConnectionOpened, _>(EventPriority::Normal, move |_| {
            seen.lock().unwrap().push("open".to_string());
        });
    }
    {
        let seen = seen.clone();
        bus.subscribe::<HandshakeReceived, _>(EventPriority::Normal, move |event| {
            seen.lock()
                .unwrap()
                .push(format!("handshake:{}:{}", event.protocol, event.next_state));
        });
    }
    {
        let seen = seen.clone();
        bus.subscribe::<ConnectionClosed, _>(EventPriority::Normal, move |_| {
            seen.lock().unwrap().push("close".to_string());
        });
    }
    {
        let seen = seen.clone();
        bus.subscribe::<LoginSucceeded, _>(EventPriority::Normal, move |event| {
            seen.lock()
                .unwrap()
                .push(format!("login_ok:{}", event.protocol));
        });
    }
    {
        let seen = seen.clone();
        bus.subscribe::<LoginFailed, _>(EventPriority::Normal, move |event| {
            seen.lock()
                .unwrap()
                .push(format!("login_err:{}:{}", event.protocol, event.reason));
        });
    }
    {
        let seen = seen.clone();
        bus.subscribe::<PlayEntered, _>(EventPriority::Normal, move |event| {
            seen.lock()
                .unwrap()
                .push(format!("play_enter:{}", event.protocol));
        });
    }
    {
        let seen = seen.clone();
        bus.subscribe::<PlayExited, _>(EventPriority::Normal, move |event| {
            seen.lock()
                .unwrap()
                .push(format!("play_exit:{}", event.protocol));
        });
    }

    let registry = HookRegistry::new(bus.clone());
    let peer: SocketAddr = "127.0.0.1:25565".parse().unwrap();
    ConnectionHooks::on_connection_open(&registry, peer);
    ConnectionHooks::on_handshake(&registry, peer, 779, 2);
    // 即使没有插件注册 Login/Play 钩子，HookRegistry 仍在生命周期节点发布事件。
    LoginHooks::on_login_success(&registry, 779, &LoginOutcome::Disconnected);
    LoginHooks::on_login_error(&registry, 779, &LoginError::Rejected("denied".to_string()));
    PlayHooks::on_play_enter(&registry, 779, &GameProfile::default(), &mut Vec::new());
    PlayHooks::on_play_exit(&registry, 779);
    ConnectionHooks::on_connection_close(&registry, peer);

    assert_eq!(
        *seen.lock().unwrap(),
        vec![
            "open".to_string(),
            "handshake:779:2".to_string(),
            "login_ok:779".to_string(),
            "login_err:779:login rejected: denied".to_string(),
            "play_enter:779".to_string(),
            "play_exit:779".to_string(),
            "close".to_string(),
        ]
    );
}

#[test]
fn connection_observers_receive_lifecycle_callbacks() {
    #[derive(Default)]
    struct Observer {
        events: Mutex<Vec<String>>,
    }
    impl ConnectionHooks for Observer {
        fn on_connection_open(&self, _peer: SocketAddr) {
            self.events.lock().unwrap().push("open".to_string());
        }
        fn on_handshake(&self, _peer: SocketAddr, protocol: i32, next_state: i32) {
            self.events
                .lock()
                .unwrap()
                .push(format!("handshake:{protocol}:{next_state}"));
        }
        fn on_connection_close(&self, _peer: SocketAddr) {
            self.events.lock().unwrap().push("close".to_string());
        }
    }
    let registry = HookRegistry::default();
    let observer = Arc::new(Observer::default());
    registry.register_connection("plugin.observer", observer.clone());
    let peer: SocketAddr = "127.0.0.1:25565".parse().unwrap();
    ConnectionHooks::on_connection_open(&registry, peer);
    ConnectionHooks::on_handshake(&registry, peer, 779, 1);
    ConnectionHooks::on_connection_close(&registry, peer);
    assert_eq!(
        *observer.events.lock().unwrap(),
        vec!["open", "handshake:779:1", "close"]
    );
}

#[test]
fn aggregates_forwarded_address_to_login_hooks() {
    struct AddressHooks {
        tag: &'static str,
        seen: Arc<Mutex<Vec<String>>>,
    }
    impl LoginHooks for AddressHooks {
        fn on_forwarded_address(&self, protocol: i32, profile: &GameProfile, address: &str) {
            self.seen.lock().unwrap().push(format!(
                "{}:{protocol}:{}:{address}",
                self.tag, profile.username
            ));
        }
    }

    let registry = HookRegistry::default();
    let seen = Arc::new(Mutex::new(Vec::new()));
    registry.register_login(
        "plugin.a",
        Arc::new(AddressHooks {
            tag: "a",
            seen: seen.clone(),
        }),
    );
    registry.register_login(
        "plugin.b",
        Arc::new(AddressHooks {
            tag: "b",
            seen: seen.clone(),
        }),
    );
    let profile = GameProfile {
        username: "ProxyPlayer".to_string(),
        ..GameProfile::default()
    };
    registry
        .login_hooks()
        .expect("login hooks")
        .on_forwarded_address(779, &profile, "203.0.113.7:54321");
    assert_eq!(
        *seen.lock().unwrap(),
        vec![
            "a:779:ProxyPlayer:203.0.113.7:54321",
            "b:779:ProxyPlayer:203.0.113.7:54321",
        ]
    );
}
