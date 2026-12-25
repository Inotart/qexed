//! `qexed_plugin_example`：T0 静态示例插件。
//!
//! 演示插件系统 v1 的典型用法：
//! - 在 `on_register` 中通过 `ctx.require::<HookRegistry>()` 取得钩子注册表；
//! - 把自身共享状态注册为 Status / Login / Configuration / Play / Connection 钩子；
//! - 通过 `ctx.on_cleanup` 注册回滚回调，禁用/卸载/失败时自动移除钩子；
//! - 在 Status 响应 JSON 中追加 `qexed_example` 统计字段，并把服务器品牌改写为
//!   `"qexed-example"`（演示多插件钩子聚合）。
//!
//! 统计字段（均为累计值）：
//! `connections_opened` / `connections_closed` / `status_requests` /
//! `login_successes` / `login_failures` / `play_entries` / `play_exits`。

use std::borrow::Cow;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use bytes::BytesMut;
use qexed_configuration::ConfigurationHooks;
use qexed_door::ConnectionHooks;
use qexed_kernel::{EventPriority, KernelError, Plugin, PluginContext, PluginManifest, TickEvent};
use qexed_login::{LoginError, LoginHooks, LoginOutcome};
use qexed_packet::net_types::GameProfile;
use qexed_plugin::HookRegistry;
use qexed_play::PlayHooks;
use qexed_status::StatusHooks;
use serde_json::{Value, json};

/// 示例插件共享状态（同时实现各阶段钩子 trait）。
#[derive(Default)]
pub struct ExampleState {
    connections_opened: AtomicU64,
    connections_closed: AtomicU64,
    status_requests: AtomicU64,
    login_successes: AtomicU64,
    login_failures: AtomicU64,
    play_entries: AtomicU64,
    play_exits: AtomicU64,
    server_ticks: AtomicU64,
    usernames: Mutex<Vec<String>>,
}

impl ExampleState {
    /// 新建空状态。
    pub fn new() -> Self {
        Self::default()
    }

    /// 连接打开次数。
    pub fn connections_opened(&self) -> u64 {
        self.connections_opened.load(Ordering::Relaxed)
    }

    /// 连接关闭次数。
    pub fn connections_closed(&self) -> u64 {
        self.connections_closed.load(Ordering::Relaxed)
    }

    /// Status 响应次数。
    pub fn status_requests(&self) -> u64 {
        self.status_requests.load(Ordering::Relaxed)
    }

    /// 登录成功次数。
    pub fn login_successes(&self) -> u64 {
        self.login_successes.load(Ordering::Relaxed)
    }

    /// 登录失败次数。
    pub fn login_failures(&self) -> u64 {
        self.login_failures.load(Ordering::Relaxed)
    }

    /// 进入 Play 次数。
    pub fn play_entries(&self) -> u64 {
        self.play_entries.load(Ordering::Relaxed)
    }

    /// 离开 Play 次数。
    pub fn play_exits(&self) -> u64 {
        self.play_exits.load(Ordering::Relaxed)
    }

    /// 已完成的实时服务器 tick 数（订阅 TickEvent 累计）。
    pub fn server_ticks(&self) -> u64 {
        self.server_ticks.load(Ordering::Relaxed)
    }

    /// 已观测到的用户名（按登录顺序）。
    pub fn usernames(&self) -> Vec<String> {
        self.usernames.lock().unwrap_or_else(|err| err.into_inner()).clone()
    }
}

impl ConnectionHooks for ExampleState {
    fn on_connection_open(&self, _peer: SocketAddr) {
        self.connections_opened.fetch_add(1, Ordering::Relaxed);
    }

    fn on_connection_close(&self, _peer: SocketAddr) {
        self.connections_closed.fetch_add(1, Ordering::Relaxed);
    }
}

impl StatusHooks for ExampleState {
    fn on_status_response(&self, _protocol: i32, response: &mut Value) {
        self.status_requests.fetch_add(1, Ordering::Relaxed);
        if let Some(object) = response.as_object_mut() {
            object.insert(
                "qexed_example".to_string(),
                json!({
                    "connections_opened": self.connections_opened(),
                    "connections_closed": self.connections_closed(),
                    "status_requests": self.status_requests(),
                    "login_successes": self.login_successes(),
                    "login_failures": self.login_failures(),
                    "play_entries": self.play_entries(),
                    "play_exits": self.play_exits(),
                    "server_ticks": self.server_ticks(),
                }),
            );
        }
    }
}

impl LoginHooks for ExampleState {
    fn on_username(&self, _protocol: i32, username: &mut String) {
        self.usernames
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .push(username.clone());
    }

    fn on_login_success(&self, _protocol: i32, _outcome: &LoginOutcome) {
        self.login_successes.fetch_add(1, Ordering::Relaxed);
    }

    fn on_login_error(&self, _protocol: i32, _error: &LoginError) {
        self.login_failures.fetch_add(1, Ordering::Relaxed);
    }
}

impl ConfigurationHooks for ExampleState {
    fn server_brand(&self) -> Cow<'_, str> {
        Cow::Borrowed("qexed-example")
    }
}

impl PlayHooks for ExampleState {
    fn on_play_enter(
        &self,
        _protocol: i32,
        _profile: &GameProfile,
        _baseline: &mut Vec<(&'static str, Vec<u8>)>,
    ) {
        self.play_entries.fetch_add(1, Ordering::Relaxed);
    }

    fn on_tick(
        &self,
        _protocol: i32,
        _tick: u64,
        _profile: &GameProfile,
    ) -> Vec<(&'static str, Vec<u8>)> {
        Vec::new()
    }

    fn on_serverbound(&self, _protocol: i32, _frame: &mut BytesMut) -> bool {
        true
    }

    fn on_play_exit(&self, _protocol: i32) {
        self.play_exits.fetch_add(1, Ordering::Relaxed);
    }
}

/// 示例 T0 插件。
pub struct ExamplePlugin {
    state: Arc<ExampleState>,
}

impl Default for ExamplePlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl ExamplePlugin {
    /// 插件 id。
    pub const ID: &'static str = "qexed.example";

    /// 创建插件实例。
    pub fn new() -> Self {
        Self::with_state(Arc::new(ExampleState::new()))
    }

    /// 使用给定共享状态创建实例（测试/外部观测使用）。
    pub fn with_state(state: Arc<ExampleState>) -> Self {
        Self { state }
    }

    /// 内嵌清单（来自本 crate 的 `plugin.toml`）。
    pub fn manifest() -> PluginManifest {
        PluginManifest::parse_toml(include_str!("../plugin.toml"))
            .expect("embedded example plugin manifest is valid")
    }

    /// 共享状态句柄（测试/观测使用）。
    pub fn state(&self) -> Arc<ExampleState> {
        self.state.clone()
    }
}

impl Plugin for ExamplePlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let hooks = ctx.require::<HookRegistry>()?;
        let id = ctx.id().clone();
        let state = self.state.clone();

        let status: Arc<dyn StatusHooks> = state.clone();
        hooks.register_status(id.clone(), status);
        let login: Arc<dyn LoginHooks> = state.clone();
        hooks.register_login(id.clone(), login);
        let configuration: Arc<dyn ConfigurationHooks> = state.clone();
        hooks.register_configuration(id.clone(), configuration);
        let play: Arc<dyn PlayHooks> = state.clone();
        hooks.register_play(id.clone(), play);
        let connection: Arc<dyn ConnectionHooks> = state;
        hooks.register_connection(id.clone(), connection);

        // 实时服务器 tick 观测：每个全局 tick 发布一次 TickEvent（禁用时自动取消订阅）。
        let tick_state = self.state.clone();
        ctx.subscribe_cold::<TickEvent, _>(EventPriority::Normal, move |event| {
            tick_state
                .server_ticks
                .store(event.tick.saturating_add(1), Ordering::Relaxed);
        });

        let cleanup = hooks.clone();
        let cleanup_id = id;
        ctx.on_cleanup(move || {
            cleanup.remove_plugin(&cleanup_id);
        });
        Ok(())
    }
}
