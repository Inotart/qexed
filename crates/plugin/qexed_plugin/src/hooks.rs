//! 多插件钩子聚合：把多个 T0 插件注册的钩子合成为单个 [`ConnectionHooks`]。
//!
//! 聚合语义：
//! - 顺序：同一钩子按插件注册顺序依次调用（通常等于依赖拓扑启用顺序）；
//! - Status / Configuration / Play 观测与改写：依次调用，前一个插件的修改对后一个可见；
//! - Login：`on_login_begin` 遇到首个 `Err(reason)` 立即拒绝；其余依次调用；
//! - Configuration 品牌：后注册非空品牌覆盖前者（无覆盖时保持 `"qexed"`）；
//! - Custom Payload hook：按通道注册，默认兜底最后，常规 hook 按优先级/后注册优先并顶替兜底；
//!   `bind_play_world` 后与 `PlayWorld` 同步，插件移除时自动回滚；
//! - Chat hook：默认兜底（`qexed.chat`）最后，常规 hook 按优先级/后注册优先并顶替兜底；
//!   `bind_play_world` 后与 `PlayWorld` 同步，插件移除时自动恢复默认聊天；
//! - PacketHook：按注册顺序链式处理，任一返回 `Ok(None)` 即丢帧；
//! - Play tick：间隔取所有插件的最小值；`on_tick` 帧按插件顺序拼接；
//! - `on_clientbound` / `on_serverbound` 返回 `false`：任一插件丢弃即丢弃（仍通知其余插件观测）；
//! - 统一冷事件：连接 open/handshake/close、登录成功/失败、Play enter/exit 发布到
//!   [`EventBus`]，供插件通过 `PluginContext::subscribe_cold` 订阅。
//!
//! 热路径约束：本聚合层仅用于连接/阶段级钩子（每连接或每 tick 一次），不在实体热循环中。

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::error::Error;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::Duration;

use bytes::BytesMut;
use uuid::Uuid;
use qexed_configuration::ConfigurationHooks;
use qexed_hand::ConnectionHooks;
use qexed_kernel::{
    ConnectionClosed, ConnectionOpened, EventBus, HandshakeReceived, LoginFailed, LoginSucceeded,
    PlayEntered, PlayExited, PluginId,
};
use qexed_login::{LoginError, LoginHooks, LoginOutcome};
use qexed_network::PacketHook;
use qexed_packet::net_types::GameProfile;
use qexed_play::PlayHooks;
use qexed_play_world::{ChatHook, CustomPayloadHook, PlayWorld};
use qexed_status::StatusHooks;
use serde_json::Value;

/// 默认服务器品牌（与 `NoopConfigurationHooks` 一致）。
const DEFAULT_BRAND: &str = "qexed";

/// 单个插件在单个通道上的自定义载荷 hook 登记项（含默认/优先级与归属）。
#[derive(Clone)]
struct CustomPayloadHookRegistration {
    plugin: PluginId,
    channel: String,
    priority: i32,
    is_default: bool,
    hook: CustomPayloadHook,
}

impl CustomPayloadHookRegistration {
    fn apply(&self, world: &PlayWorld) {
        if self.is_default {
            world.register_default_custom_payload_hook(&self.channel, self.plugin.as_str(), self.hook.clone());
        } else {
            world.register_custom_payload_hook_with_priority(
                &self.channel,
                self.plugin.as_str(),
                self.priority,
                self.hook.clone(),
            );
        }
    }

    fn remove(&self, world: &PlayWorld) {
        world.unregister_custom_payload_hook_on(&self.channel, self.plugin.as_str());
    }
}

/// 单个插件的 chat hook 登记项（含默认兜底与优先级归属）。
#[derive(Clone)]
struct ChatHookRegistration {
    plugin: PluginId,
    priority: i32,
    is_default: bool,
    hook: ChatHook,
}

impl ChatHookRegistration {
    fn apply(&self, world: &PlayWorld) {
        if self.is_default {
            world.register_default_chat_hook(self.plugin.as_str(), self.hook.clone());
        } else {
            world.register_chat_hook(self.plugin.as_str(), self.priority, self.hook.clone());
        }
    }

    fn remove(&self, world: &PlayWorld) {
        world.unregister_chat_hook(self.plugin.as_str());
    }
}

#[derive(Default)]
struct Inner {
    status: Vec<(PluginId, Arc<dyn StatusHooks>)>,
    login: Vec<(PluginId, Arc<dyn LoginHooks>)>,
    configuration: Vec<(PluginId, i32, Arc<dyn ConfigurationHooks>)>,
    play: Vec<(PluginId, Arc<dyn PlayHooks>)>,
    connection: Vec<(PluginId, Arc<dyn ConnectionHooks>)>,
    packet_hooks: Vec<(PluginId, Arc<dyn PacketHook>)>,
    custom_payload_hooks: Vec<CustomPayloadHookRegistration>,
    chat_hooks: Vec<ChatHookRegistration>,
    play_world: Option<Arc<PlayWorld>>,
}

impl Inner {
    fn total_hooks(&self) -> usize {
        self.status.len()
            + self.login.len()
            + self.configuration.len()
            + self.play.len()
            + self.connection.len()
            + self.packet_hooks.len()
            + self.custom_payload_hooks.len()
            + self.chat_hooks.len()
    }
}

fn upsert<T: ?Sized>(list: &mut Vec<(PluginId, Arc<T>)>, plugin: PluginId, hook: Arc<T>) {
    list.retain(|(id, _)| *id != plugin);
    list.push((plugin, hook));
}

fn upsert_configuration(
    list: &mut Vec<(PluginId, i32, Arc<dyn ConfigurationHooks>)>,
    plugin: PluginId,
    priority: i32,
    hook: Arc<dyn ConfigurationHooks>,
) {
    list.retain(|(id, _, _)| *id != plugin);
    list.push((plugin, priority, hook));
}

fn remove_entries<T: ?Sized>(list: &mut Vec<(PluginId, Arc<T>)>, plugin: &PluginId) -> usize {
    let before = list.len();
    list.retain(|(id, _)| id != plugin);
    before - list.len()
}

/// 在线玩家条目（由进入/离开 Play 的钩子维护，供 RCON `list`/`tps` 等查询）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnlinePlayer {
    /// 玩家 UUID。
    pub uuid: Uuid,
    /// 玩家名。
    pub name: String,
    /// 进入 Play 时的客户端协议号。
    pub protocol: i32,
}

/// 多插件钩子聚合表（`Clone` 共享同一份内部表，可安全跨连接/线程使用）。
#[derive(Clone)]
pub struct HookRegistry {
    inner: Arc<RwLock<Inner>>,
    events: EventBus,
    players: Arc<Mutex<BTreeMap<Uuid, OnlinePlayer>>>,
}

impl Default for HookRegistry {
    fn default() -> Self {
        Self::new(EventBus::new())
    }
}

impl HookRegistry {
    /// 创建空钩子注册表；生命周期事件发布到 `events`。
    pub fn new(events: EventBus) -> Self {
        Self {
            inner: Arc::new(RwLock::new(Inner::default())),
            events,
            players: Arc::new(Mutex::new(BTreeMap::new())),
        }
    }

    /// 当前在线玩家快照（按 UUID 排序）。
    pub fn online_players(&self) -> Vec<OnlinePlayer> {
        self.players
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .values()
            .cloned()
            .collect()
    }

    /// 当前在线玩家数量。
    pub fn online_player_count(&self) -> usize {
        self.players
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .len()
    }

    /// 记录玩家进入 Play。
    fn track_play_enter(&self, protocol: i32, profile: &GameProfile) {
        self.players
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .insert(
                profile.uuid,
                OnlinePlayer {
                    uuid: profile.uuid,
                    name: profile.username.clone(),
                    protocol,
                },
            );
    }

    /// 记录玩家离开 Play。
    fn track_play_exit(&self, profile: &GameProfile) {
        self.players
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .remove(&profile.uuid);
    }

    /// 绑定的冷事件总线。
    pub fn event_bus(&self) -> &EventBus {
        &self.events
    }

    /// 注册（或替换）Status 钩子。
    pub fn register_status(&self, plugin: impl Into<PluginId>, hook: Arc<dyn StatusHooks>) {
        upsert(&mut self.write().status, plugin.into(), hook);
    }

    /// 注册（或替换）Login 钩子。
    pub fn register_login(&self, plugin: impl Into<PluginId>, hook: Arc<dyn LoginHooks>) {
        upsert(&mut self.write().login, plugin.into(), hook);
    }

    /// 注册（或替换）Configuration 钩子（默认优先级 0；同优先级后注册覆盖）。
    pub fn register_configuration(
        &self,
        plugin: impl Into<PluginId>,
        hook: Arc<dyn ConfigurationHooks>,
    ) {
        upsert_configuration(&mut self.write().configuration, plugin.into(), 0, hook);
    }

    /// 注册带显式优先级的 Configuration 钩子（数值越大越晚聚合，可覆盖低优先级品牌）。
    pub fn register_configuration_with_priority(
        &self,
        plugin: impl Into<PluginId>,
        priority: i32,
        hook: Arc<dyn ConfigurationHooks>,
    ) {
        upsert_configuration(&mut self.write().configuration, plugin.into(), priority, hook);
    }

    /// 注册（或替换）Play 钩子。
    pub fn register_play(&self, plugin: impl Into<PluginId>, hook: Arc<dyn PlayHooks>) {
        upsert(&mut self.write().play, plugin.into(), hook);
    }

    /// 注册（或替换）连接生命周期观测器（仅调用 open/handshake/close，不递归阶段钩子）。
    pub fn register_connection(
        &self,
        plugin: impl Into<PluginId>,
        hook: Arc<dyn ConnectionHooks>,
    ) {
        upsert(&mut self.write().connection, plugin.into(), hook);
    }

    /// 注册（或替换）连接级包钩子（链式调用）。
    pub fn register_packet_hook(&self, plugin: impl Into<PluginId>, hook: Arc<dyn PacketHook>) {
        upsert(&mut self.write().packet_hooks, plugin.into(), hook);
    }

    /// 绑定 779 原生 PlayWorld：把已登记的全部 custom_payload hook 同步到该世界。
    /// 重复绑定同一世界为空操作；绑定新世界前先从旧世界注销。
    pub fn bind_play_world(&self, world: Arc<PlayWorld>) {
        let mut guard = self.write();
        if guard.play_world.as_ref().is_some_and(|current| Arc::ptr_eq(current, &world)) {
            return;
        }
        if let Some(old) = guard.play_world.take() {
            for reg in &guard.custom_payload_hooks {
                reg.remove(&old);
            }
            for reg in &guard.chat_hooks {
                reg.remove(&old);
            }
        }
        for reg in &guard.custom_payload_hooks {
            reg.apply(&world);
        }
        for reg in &guard.chat_hooks {
            reg.apply(&world);
        }
        guard.play_world = Some(world);
    }

    /// 解绑 PlayWorld 并注销本注册表登记的全部 custom_payload / chat hook。
    pub fn unbind_play_world(&self) {
        let mut guard = self.write();
        if let Some(world) = guard.play_world.take() {
            for reg in &guard.custom_payload_hooks {
                reg.remove(&world);
            }
            for reg in &guard.chat_hooks {
                reg.remove(&world);
            }
        }
    }

    /// 注册常规（非默认）自定义载荷 hook；同 `(plugin, channel)` 重复注册即替换。
    pub fn register_custom_payload_hook(
        &self,
        plugin: impl Into<PluginId>,
        channel: impl Into<String>,
        hook: CustomPayloadHook,
    ) {
        self.register_custom_payload_hook_inner(plugin.into(), channel.into(), 0, false, hook);
    }

    /// 注册带优先级的常规自定义载荷 hook（数值越大越先调用）。
    pub fn register_custom_payload_hook_with_priority(
        &self,
        plugin: impl Into<PluginId>,
        channel: impl Into<String>,
        priority: i32,
        hook: CustomPayloadHook,
    ) {
        self.register_custom_payload_hook_inner(plugin.into(), channel.into(), priority, false, hook);
    }

    /// 注册默认/兜底自定义载荷 hook：仅当同通道无常规 hook 时生效。
    pub fn register_default_custom_payload_hook(
        &self,
        plugin: impl Into<PluginId>,
        channel: impl Into<String>,
        hook: CustomPayloadHook,
    ) {
        self.register_custom_payload_hook_inner(plugin.into(), channel.into(), 0, true, hook);
    }

    fn register_custom_payload_hook_inner(
        &self,
        plugin: PluginId,
        channel: String,
        priority: i32,
        is_default: bool,
        hook: CustomPayloadHook,
    ) {
        let mut guard = self.write();
        guard
            .custom_payload_hooks
            .retain(|reg| reg.plugin != plugin || reg.channel != channel);
        if let Some(world) = guard.play_world.as_ref() {
            world.unregister_custom_payload_hook_on(&channel, plugin.as_str());
        }
        let reg = CustomPayloadHookRegistration {
            plugin,
            channel,
            priority,
            is_default,
            hook,
        };
        if let Some(world) = guard.play_world.as_ref() {
            reg.apply(world);
        }
        guard.custom_payload_hooks.push(reg);
    }

    /// 注册常规（非默认）chat hook；同 `plugin` 重复注册即替换并抑制默认兜底 hook。
    pub fn register_chat_hook(&self, plugin: impl Into<PluginId>, hook: ChatHook) {
        self.register_chat_hook_inner(plugin.into(), 0, false, hook);
    }

    /// 注册带优先级的常规 chat hook（数值越大越先调用）。
    pub fn register_chat_hook_with_priority(
        &self,
        plugin: impl Into<PluginId>,
        priority: i32,
        hook: ChatHook,
    ) {
        self.register_chat_hook_inner(plugin.into(), priority, false, hook);
    }

    /// 注册默认/兜底 chat hook：仅当无常规 chat hook 时生效（供 `qexed.chat` 使用）。
    pub fn register_default_chat_hook(&self, plugin: impl Into<PluginId>, hook: ChatHook) {
        self.register_chat_hook_inner(plugin.into(), 0, true, hook);
    }

    fn register_chat_hook_inner(
        &self,
        plugin: PluginId,
        priority: i32,
        is_default: bool,
        hook: ChatHook,
    ) {
        let mut guard = self.write();
        guard.chat_hooks.retain(|reg| reg.plugin != plugin);
        if let Some(world) = guard.play_world.as_ref() {
            world.unregister_chat_hook(plugin.as_str());
        }
        let reg = ChatHookRegistration {
            plugin,
            priority,
            is_default,
            hook,
        };
        if let Some(world) = guard.play_world.as_ref() {
            reg.apply(world);
        }
        guard.chat_hooks.push(reg);
    }

    /// 移除某插件的全部钩子；返回移除的钩子数量（插件禁用/卸载/失败回滚使用）。
    pub fn remove_plugin(&self, plugin: &PluginId) -> usize {
        let mut guard = self.write();
        let before = guard.custom_payload_hooks.len();
        let world = guard.play_world.clone();
        guard.custom_payload_hooks.retain(|reg| {
            if &reg.plugin == plugin {
                if let Some(world) = world.as_ref() {
                    reg.remove(world);
                }
                false
            } else {
                true
            }
        });
        let custom_removed = before - guard.custom_payload_hooks.len();
        let chat_before = guard.chat_hooks.len();
        let world = guard.play_world.clone();
        guard.chat_hooks.retain(|reg| {
            if &reg.plugin == plugin {
                if let Some(world) = world.as_ref() {
                    reg.remove(world);
                }
                false
            } else {
                true
            }
        });
        let chat_removed = chat_before - guard.chat_hooks.len();
        let config_before = guard.configuration.len();
        guard.configuration.retain(|(id, _, _)| id != plugin);
        let config_removed = config_before - guard.configuration.len();
        remove_entries(&mut guard.status, plugin)
            + remove_entries(&mut guard.login, plugin)
            + config_removed
            + remove_entries(&mut guard.play, plugin)
            + remove_entries(&mut guard.connection, plugin)
            + remove_entries(&mut guard.packet_hooks, plugin)
            + custom_removed
            + chat_removed
    }

    /// 清空全部钩子（服务退出清理使用）。
    pub fn clear(&self) {
        let mut guard = self.write();
        if let Some(world) = guard.play_world.take() {
            for reg in &guard.custom_payload_hooks {
                reg.remove(&world);
            }
            for reg in &guard.chat_hooks {
                reg.remove(&world);
            }
        }
        guard.custom_payload_hooks.clear();
        guard.chat_hooks.clear();
        guard.status.clear();
        guard.login.clear();
        guard.configuration.clear();
        guard.play.clear();
        guard.connection.clear();
        guard.packet_hooks.clear();
        self.players
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .clear();
    }

    /// 当前已注册钩子总数（所有类型合计）。
    pub fn hook_count(&self) -> usize {
        self.read().total_hooks()
    }

    /// 是否未注册任何钩子。
    pub fn is_empty(&self) -> bool {
        self.hook_count() == 0
    }

    /// 已注册钩子的插件 id（去重、按首次出现顺序）。
    pub fn plugin_ids(&self) -> Vec<PluginId> {
        let guard = self.read();
        let mut ids: Vec<PluginId> = Vec::new();
        let mut push = |id: &PluginId| {
            if !ids.contains(id) {
                ids.push(id.clone());
            }
        };
        for (id, _) in &guard.status {
            push(id);
        }
        for (id, _) in &guard.login {
            push(id);
        }
        for (id, _, _) in &guard.configuration {
            push(id);
        }
        for (id, _) in &guard.play {
            push(id);
        }
        for (id, _) in &guard.connection {
            push(id);
        }
        for (id, _) in &guard.packet_hooks {
            push(id);
        }
        for reg in &guard.custom_payload_hooks {
            push(&reg.plugin);
        }
        for reg in &guard.chat_hooks {
            push(&reg.plugin);
        }
        ids
    }

    fn read(&self) -> RwLockReadGuard<'_, Inner> {
        self.inner.read().unwrap_or_else(|err| err.into_inner())
    }

    fn write(&self) -> RwLockWriteGuard<'_, Inner> {
        self.inner.write().unwrap_or_else(|err| err.into_inner())
    }

    fn status_snapshot(&self) -> Vec<Arc<dyn StatusHooks>> {
        self.read().status.iter().map(|(_, hook)| hook.clone()).collect()
    }

    fn login_snapshot(&self) -> Vec<Arc<dyn LoginHooks>> {
        self.read().login.iter().map(|(_, hook)| hook.clone()).collect()
    }

    fn configuration_snapshot(&self) -> Vec<Arc<dyn ConfigurationHooks>> {
        let mut list = self.read().configuration.to_vec();
        // 稳定排序：同优先级保持注册顺序，数值越大越晚聚合（可覆盖品牌）。
        list.sort_by_key(|(_, priority, _)| *priority);
        list.into_iter().map(|(_, _, hook)| hook).collect()
    }

    fn play_snapshot(&self) -> Vec<Arc<dyn PlayHooks>> {
        self.read().play.iter().map(|(_, hook)| hook.clone()).collect()
    }

    fn connection_snapshot(&self) -> Vec<Arc<dyn ConnectionHooks>> {
        self.read()
            .connection
            .iter()
            .map(|(_, hook)| hook.clone())
            .collect()
    }

    fn publish<E: qexed_kernel::Event>(&self, event: &mut E) -> usize {
        self.events.publish(event)
    }
}

impl ConnectionHooks for HookRegistry {
    fn on_connection_open(&self, peer: SocketAddr) {
        let mut event = ConnectionOpened { peer };
        self.publish(&mut event);
        for hook in self.connection_snapshot() {
            hook.on_connection_open(peer);
        }
    }

    fn on_handshake(&self, peer: SocketAddr, protocol: i32, next_state: i32) {
        let mut event = HandshakeReceived {
            peer,
            protocol,
            next_state,
        };
        self.publish(&mut event);
        for hook in self.connection_snapshot() {
            hook.on_handshake(peer, protocol, next_state);
        }
    }

    fn on_connection_close(&self, peer: SocketAddr) {
        for hook in self.connection_snapshot() {
            hook.on_connection_close(peer);
        }
        let mut event = ConnectionClosed { peer };
        self.publish(&mut event);
    }

    fn packet_hook(&self) -> Option<Arc<dyn PacketHook>> {
        if self.read().packet_hooks.is_empty() {
            None
        } else {
            Some(Arc::new(CompositePacketHook {
                inner: self.inner.clone(),
            }))
        }
    }

    fn status_hooks(&self) -> Option<&dyn StatusHooks> {
        if self.read().status.is_empty() {
            None
        } else {
            Some(self as &dyn StatusHooks)
        }
    }

    fn login_hooks(&self) -> Option<&dyn LoginHooks> {
        if self.read().login.is_empty() {
            None
        } else {
            Some(self as &dyn LoginHooks)
        }
    }

    fn configuration_hooks(&self) -> Option<&dyn ConfigurationHooks> {
        if self.read().configuration.is_empty() {
            None
        } else {
            Some(self as &dyn ConfigurationHooks)
        }
    }

    fn play_hooks(&self) -> Option<&dyn PlayHooks> {
        if self.read().play.is_empty() {
            None
        } else {
            Some(self as &dyn PlayHooks)
        }
    }
}

impl StatusHooks for HookRegistry {
    fn on_status_response(&self, protocol: i32, response: &mut Value) {
        for hook in self.status_snapshot() {
            hook.on_status_response(protocol, response);
        }
    }

    fn on_ping(&self, protocol: i32, time: &mut i64) {
        for hook in self.status_snapshot() {
            hook.on_ping(protocol, time);
        }
    }
}

impl LoginHooks for HookRegistry {
    fn on_login_begin(&self, protocol: i32) -> Result<(), String> {
        for hook in self.login_snapshot() {
            hook.on_login_begin(protocol)?;
        }
        Ok(())
    }

    fn on_username(&self, protocol: i32, username: &mut String) {
        for hook in self.login_snapshot() {
            hook.on_username(protocol, username);
        }
    }

    fn on_profile(&self, protocol: i32, profile: &mut GameProfile) {
        for hook in self.login_snapshot() {
            hook.on_profile(protocol, profile);
        }
    }

    fn on_profile_ready(&self, protocol: i32, profile: &GameProfile) -> Result<(), String> {
        for hook in self.login_snapshot() {
            hook.on_profile_ready(protocol, profile)?;
        }
        Ok(())
    }

    fn on_forwarded_address(&self, protocol: i32, profile: &GameProfile, address: &str) {
        for hook in self.login_snapshot() {
            hook.on_forwarded_address(protocol, profile, address);
        }
    }

    fn on_login_success(&self, protocol: i32, outcome: &LoginOutcome) {
        for hook in self.login_snapshot() {
            hook.on_login_success(protocol, outcome);
        }
        let mut event = LoginSucceeded { protocol };
        self.publish(&mut event);
    }

    fn on_login_error(&self, protocol: i32, error: &LoginError) {
        for hook in self.login_snapshot() {
            hook.on_login_error(protocol, error);
        }
        let mut event = LoginFailed {
            protocol,
            reason: error.to_string(),
        };
        self.publish(&mut event);
    }
}

impl ConfigurationHooks for HookRegistry {
    fn server_brand(&self) -> Cow<'_, str> {
        let mut brand: Option<String> = None;
        for hook in self.configuration_snapshot() {
            let candidate = hook.server_brand();
            if !candidate.is_empty() {
                brand = Some(candidate.into_owned());
            }
        }
        match brand {
            Some(brand) => Cow::Owned(brand),
            None => Cow::Borrowed(DEFAULT_BRAND),
        }
    }

    fn on_outbound_frame(&self, name: &str, payload: &mut Vec<u8>) {
        for hook in self.configuration_snapshot() {
            hook.on_outbound_frame(name, payload);
        }
    }

    fn on_inbound_frame(&self, name: &str, payload: &[u8]) {
        for hook in self.configuration_snapshot() {
            hook.on_inbound_frame(name, payload);
        }
    }
}

impl PlayHooks for HookRegistry {
    fn on_play_enter(
        &self,
        protocol: i32,
        profile: &GameProfile,
        baseline: &mut Vec<(&'static str, Vec<u8>)>,
    ) {
        for hook in self.play_snapshot() {
            hook.on_play_enter(protocol, profile, baseline);
        }
        self.track_play_enter(protocol, profile);
        let mut event = PlayEntered { protocol };
        self.publish(&mut event);
    }

    fn tick_interval(&self) -> Option<Duration> {
        self.play_snapshot()
            .iter()
            .filter_map(|hook| hook.tick_interval())
            .min()
    }

    fn on_tick(
        &self,
        protocol: i32,
        tick: u64,
        profile: &GameProfile,
    ) -> Vec<(&'static str, Vec<u8>)> {
        let mut frames = Vec::new();
        for hook in self.play_snapshot() {
            frames.extend(hook.on_tick(protocol, tick, profile));
        }
        frames
    }

    fn on_clientbound(&self, protocol: i32, name: &str, payload: &mut Vec<u8>) -> bool {
        let mut keep = true;
        for hook in self.play_snapshot() {
            keep &= hook.on_clientbound(protocol, name, payload);
        }
        keep
    }

    fn on_serverbound(&self, protocol: i32, frame: &mut BytesMut) -> bool {
        let mut keep = true;
        for hook in self.play_snapshot() {
            keep &= hook.on_serverbound(protocol, frame);
        }
        keep
    }

    fn on_serverbound_reply(
        &self,
        protocol: i32,
        profile: &GameProfile,
        frame: &mut BytesMut,
    ) -> Vec<(&'static str, Vec<u8>)> {
        let mut frames = Vec::new();
        for hook in self.play_snapshot() {
            frames.extend(hook.on_serverbound_reply(protocol, profile, frame));
        }
        frames
    }

    fn on_play_exit_profile(&self, protocol: i32, profile: &GameProfile) {
        for hook in self.play_snapshot() {
            hook.on_play_exit_profile(protocol, profile);
        }
        self.track_play_exit(profile);
    }

    fn on_play_exit(&self, protocol: i32) {
        for hook in self.play_snapshot() {
            hook.on_play_exit(protocol);
        }
        let mut event = PlayExited { protocol };
        self.publish(&mut event);
    }
}

/// 链式连接级包钩子：按插件注册顺序处理，任一返回 `Ok(None)` 即丢弃该帧。
struct CompositePacketHook {
    inner: Arc<RwLock<Inner>>,
}

impl CompositePacketHook {
    fn snapshot(&self) -> Vec<Arc<dyn PacketHook>> {
        let guard = self.inner.read().unwrap_or_else(|err| err.into_inner());
        guard
            .packet_hooks
            .iter()
            .map(|(_, hook)| hook.clone())
            .collect()
    }
}

impl PacketHook for CompositePacketHook {
    fn on_outbound(
        &self,
        mut frame: BytesMut,
    ) -> Result<Option<BytesMut>, Box<dyn Error + Send + Sync>> {
        for hook in self.snapshot() {
            match hook.on_outbound(frame)? {
                Some(next) => frame = next,
                None => return Ok(None),
            }
        }
        Ok(Some(frame))
    }

    fn on_inbound(
        &self,
        mut frame: BytesMut,
    ) -> Result<Option<BytesMut>, Box<dyn Error + Send + Sync>> {
        for hook in self.snapshot() {
            match hook.on_inbound(frame)? {
                Some(next) => frame = next,
                None => return Ok(None),
            }
        }
        Ok(Some(frame))
    }
}
