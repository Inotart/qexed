//! `ConnectionHooks` 端到端测试：连接生命周期事件、PacketHook 安装、Status/Login/
//! Configuration/Play 各阶段钩子经 `Hand` 生效，且默认行为零变化。

mod common;

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{decode, run_offline_protocol, send_handshake, Client, TEST_USERNAME};
use qexed_auth::{AuthConfig, Authenticator};
use qexed_configuration::ConfigurationHooks;
use qexed_hand::{ConnectionHooks, Hand};
use qexed_login::{LoginHooks, LoginOutcome};
use qexed_network::{Direction, PacketHook, Stage};
use qexed_packet::net_types::GameProfile;
use qexed_play::PlayHooks;
use qexed_protocol::packets::ping_request::PingRequestLayout1;
use qexed_protocol::packets::pong_response::PongResponseLayout1;
use qexed_protocol::packets::status_request::StatusRequestLayout1;
use qexed_protocol::packets::status_response::StatusResponseLayout1;
use qexed_status::{ServerSettings, StatusHooks};
use tokio::sync::watch;
use tokio::task::JoinHandle;

#[derive(Default)]
struct Counters {
    outbound: AtomicUsize,
    inbound: AtomicUsize,
}

struct CountingPacketHook(Arc<Counters>);

impl PacketHook for CountingPacketHook {
    fn on_outbound(
        &self,
        frame: bytes::BytesMut,
    ) -> Result<Option<bytes::BytesMut>, Box<dyn std::error::Error + Send + Sync>> {
        self.0.outbound.fetch_add(1, Ordering::SeqCst);
        Ok(Some(frame))
    }

    fn on_inbound(
        &self,
        frame: bytes::BytesMut,
    ) -> Result<Option<bytes::BytesMut>, Box<dyn std::error::Error + Send + Sync>> {
        self.0.inbound.fetch_add(1, Ordering::SeqCst);
        Ok(Some(frame))
    }
}

#[derive(Default)]
struct TestHooks {
    events: Mutex<Vec<String>>,
    counters: Arc<Counters>,
    seen_profile: Mutex<Option<GameProfile>>,
    login_success: AtomicBool,
    config_outbound: Mutex<Vec<String>>,
    play_entered: AtomicBool,
    play_baseline_len: AtomicUsize,
    play_exited: AtomicBool,
}

impl TestHooks {
    fn new() -> Self {
        Self::default()
    }

    fn has_event(&self, event: &str) -> bool {
        self.events.lock().unwrap().iter().any(|e| e == event)
    }
}

impl ConnectionHooks for TestHooks {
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

    fn packet_hook(&self) -> Option<Arc<dyn PacketHook>> {
        Some(Arc::new(CountingPacketHook(self.counters.clone())))
    }

    fn status_hooks(&self) -> Option<&dyn StatusHooks> {
        Some(self)
    }

    fn login_hooks(&self) -> Option<&dyn LoginHooks> {
        Some(self)
    }

    fn configuration_hooks(&self) -> Option<&dyn ConfigurationHooks> {
        Some(self)
    }

    fn play_hooks(&self) -> Option<&dyn PlayHooks> {
        Some(self)
    }
}

impl StatusHooks for TestHooks {
    fn on_status_response(&self, _protocol: i32, response: &mut serde_json::Value) {
        response["plugin"] = serde_json::json!("hook-test");
    }
}

impl LoginHooks for TestHooks {
    fn on_profile(&self, _protocol: i32, profile: &mut GameProfile) {
        *self.seen_profile.lock().unwrap() = Some(profile.clone());
    }

    fn on_login_success(&self, _protocol: i32, _outcome: &LoginOutcome) {
        self.login_success.store(true, Ordering::SeqCst);
    }
}

impl ConfigurationHooks for TestHooks {
    fn on_outbound_frame(&self, name: &str, _payload: &mut Vec<u8>) {
        self.config_outbound.lock().unwrap().push(name.to_string());
    }
}

impl PlayHooks for TestHooks {
    fn on_play_enter(
        &self,
        _protocol: i32,
        _profile: &GameProfile,
        baseline: &mut Vec<(&'static str, Vec<u8>)>,
    ) {
        self.play_entered.store(true, Ordering::SeqCst);
        self.play_baseline_len.store(baseline.len(), Ordering::SeqCst);
    }

    fn on_play_exit(&self, _protocol: i32) {
        self.play_exited.store(true, Ordering::SeqCst);
    }
}

fn settings() -> ServerSettings {
    ServerSettings {
        motd: "Hook Test".to_string(),
        max_players: 42,
        online_mode: false,
        compression_threshold: 256,
        kick_message: "Kicked during configuration".to_string(),
        io_timeout: Duration::from_secs(4),
        session_verify_timeout: Duration::from_secs(4),
        ..ServerSettings::default()
    }
}

fn auth() -> Arc<Authenticator> {
    Arc::new(Authenticator::new_mojang(AuthConfig::default()).expect("mojang authenticator"))
}

async fn start_hand_with_hooks(
    settings: ServerSettings,
    hooks: Arc<TestHooks>,
) -> (SocketAddr, watch::Sender<bool>, JoinHandle<Result<(), qexed_hand::HandError>>) {
    let hand = Hand::bind_with_hooks("127.0.0.1:0", settings, auth(), hooks)
        .await
        .expect("bind_with_hooks");
    let addr = hand.local_addr().expect("local_addr");
    let (tx, rx) = watch::channel(false);
    let handle = tokio::spawn(async move { hand.run(rx).await });
    (addr, tx, handle)
}

async fn wait_until(what: &str, mut check: impl FnMut() -> bool) {
    for _ in 0..200 {
        if check() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("timed out waiting for {what}");
}

async fn stop_hand(
    tx: watch::Sender<bool>,
    handle: JoinHandle<Result<(), qexed_hand::HandError>>,
) {
    let _ = tx.send(true);
    let result = tokio::time::timeout(Duration::from_secs(3), handle)
        .await
        .expect("hand stop timeout")
        .expect("hand join");
    result.expect("hand run");
}

#[tokio::test]
async fn status_connection_hooks_apply_packet_and_status_hooks() {
    let hooks = Arc::new(TestHooks::new());
    let (addr, tx, handle) = start_hand_with_hooks(settings(), hooks.clone()).await;

    let mut client = Client::connect(addr, 779).await;
    send_handshake(&mut client, 1).await;

    client
        .send(
            "minecraft:status_request",
            Stage::Status,
            Direction::Serverbound,
            StatusRequestLayout1 {},
        )
        .await;
    let frame = client
        .recv("minecraft:status_response", Stage::Status, Direction::Clientbound)
        .await;
    let response: StatusResponseLayout1 = decode(&frame);
    let json: serde_json::Value = serde_json::from_str(&response.json_response).unwrap();
    assert_eq!(json["plugin"], "hook-test");

    client
        .send(
            "minecraft:ping_request",
            Stage::Status,
            Direction::Serverbound,
            PingRequestLayout1 { time: 42 },
        )
        .await;
    let frame = client
        .recv("minecraft:pong_response", Stage::Status, Direction::Clientbound)
        .await;
    let pong: PongResponseLayout1 = decode(&frame);
    assert_eq!(pong.time, 42);

    drop(client);
    wait_until("connection close hook", || hooks.has_event("close")).await;

    let events = hooks.events.lock().unwrap().clone();
    assert_eq!(events.first().map(String::as_str), Some("open"));
    assert!(events.iter().any(|e| e == "handshake:779:1"));
    assert_eq!(events.last().map(String::as_str), Some("close"));
    assert!(hooks.counters.inbound.load(Ordering::SeqCst) >= 2);
    assert!(hooks.counters.outbound.load(Ordering::SeqCst) >= 2);

    stop_hand(tx, handle).await;
}

#[tokio::test]
async fn login_configuration_play_hooks_run_through_hand() {
    let hooks = Arc::new(TestHooks::new());
    let settings = settings();
    let (addr, tx, handle) = start_hand_with_hooks(settings.clone(), hooks.clone()).await;

    run_offline_protocol(addr, 779, &settings, 2).await;
    wait_until("connection close hook", || hooks.has_event("close")).await;

    let events = hooks.events.lock().unwrap().clone();
    assert_eq!(events.first().map(String::as_str), Some("open"));
    assert!(events.iter().any(|e| e == "handshake:779:2"));
    assert_eq!(events.last().map(String::as_str), Some("close"));

    let profile = hooks.seen_profile.lock().unwrap().clone().expect("on_profile called");
    assert_eq!(profile.username, TEST_USERNAME);
    assert!(hooks.login_success.load(Ordering::SeqCst));

    {
        let config = hooks.config_outbound.lock().unwrap();
        assert!(config.iter().any(|n| n == "minecraft:custom_payload"));
        assert!(config.iter().any(|n| n == "minecraft:update_tags"));
        assert_eq!(
            config.iter().filter(|n| n.as_str() == "minecraft:registry_data").count(),
            34
        );
    }

    assert!(hooks.play_entered.load(Ordering::SeqCst));
    assert_eq!(hooks.play_baseline_len.load(Ordering::SeqCst), 1);
    wait_until("play exit hook", || hooks.play_exited.load(Ordering::SeqCst)).await;

    stop_hand(tx, handle).await;
}
