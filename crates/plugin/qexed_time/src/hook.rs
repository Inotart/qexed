//! `TimeHook` 时间扩展点、变化订阅与 `TimeService` 共享注册服务。
//!
//! 顶替语义与 `qexed_brand` / `qexed_permission` 一致：
//! - `qexed_time` 通过 `register_default("qexed.time", DefaultTimeHook)` 注册**默认兜底**；
//! - 第三方插件通过 `register` / `register_with_priority` / `install` 注册常规 hook
//!   即短路顶替（数值越大越优先，同优先级后注册优先）；
//! - 第三方禁用/卸载后，`on_cleanup` 自动注销，默认实现无需重启即恢复；
//! - 其他插件可通过 `TimeService` 查询/修改时间或订阅 [`TimeListener`] 变化通知。

use std::sync::{Arc, OnceLock, RwLock};

use qexed_kernel::{KernelError, PluginContext, PluginId};

use crate::clock::{TimePreset, TimeQuery, TimeSnapshot, WorldClock};
use crate::codec::SetTimePacket;
use crate::command::{TimeAction, USAGE};

/// 时间扩展点：第三方插件实现本 trait 即可接管 `/time` 语义与时间快照。
pub trait TimeHook: Send + Sync + 'static {
    /// 当前生效的时间快照。
    fn snapshot(&self) -> TimeSnapshot;

    /// 执行 `/time` 动作并返回响应文本。
    fn execute(&self, action: TimeAction) -> String;

    /// 查询指定维度的值（默认由 [`Self::snapshot`] 派生）。
    fn query(&self, kind: TimeQuery) -> i64 {
        self.snapshot().query(kind)
    }
}

/// 时间变化监听器；`on_time_change` 在锁外调用，可安全重入 `TimeService`。
pub trait TimeListener: Send + Sync + 'static {
    /// 时间快照发生变化时回调（变化前 / 变化后）。
    fn on_time_change(&self, before: TimeSnapshot, after: TimeSnapshot);
}

impl<F> TimeListener for F
where
    F: Fn(TimeSnapshot, TimeSnapshot) + Send + Sync + 'static,
{
    fn on_time_change(&self, before: TimeSnapshot, after: TimeSnapshot) {
        self(before, after);
    }
}

/// 监听器订阅 ID。
pub type TimeListenerId = u64;

/// 默认兜底 `TimeHook`：直接读写共享 [`WorldClock`] 并输出原版响应文案。
#[derive(Clone)]
pub struct DefaultTimeHook {
    service: TimeService,
}

impl DefaultTimeHook {
    /// 构造默认 hook。
    #[must_use]
    pub fn new(service: TimeService) -> Self {
        Self { service }
    }
}

impl TimeHook for DefaultTimeHook {
    fn snapshot(&self) -> TimeSnapshot {
        self.service.clock().read().unwrap_or_else(|err| err.into_inner()).snapshot()
    }

    fn execute(&self, action: TimeAction) -> String {
        match action {
            TimeAction::Set(preset) => {
                let day_time = self.service.set(preset);
                format!("Set the time to {day_time}")
            }
            TimeAction::Add(delta) => {
                self.service.add(delta);
                format!("Added {delta} to the time")
            }
            TimeAction::Query(kind) => {
                let value = self
                    .service
                    .clock()
                    .read()
                    .unwrap_or_else(|err| err.into_inner())
                    .query(kind);
                format!("The time is {value}")
            }
            TimeAction::Usage => USAGE.to_string(),
        }
    }
}

#[derive(Default)]
struct Inner {
    default: Option<(PluginId, Arc<dyn TimeHook>)>,
    overrides: Vec<(PluginId, i32, Arc<dyn TimeHook>)>,
    listeners: Vec<(TimeListenerId, Arc<dyn TimeListener>)>,
    next_listener: TimeListenerId,
}

/// 时间服务与 hook 注册表（`Clone` 共享内部状态，注册为内核服务 `qexed:time`）。
#[derive(Clone)]
pub struct TimeService {
    clock: Arc<RwLock<WorldClock>>,
    inner: Arc<RwLock<Inner>>,
}

impl Default for TimeService {
    fn default() -> Self {
        Self::new(Arc::new(RwLock::new(WorldClock::default())))
    }
}

impl TimeService {
    /// 以指定共享时钟构造服务。
    #[must_use]
    pub fn new(clock: Arc<RwLock<WorldClock>>) -> Self {
        Self {
            clock,
            inner: Arc::new(RwLock::new(Inner::default())),
        }
    }

    /// 共享的权威世界时钟句柄。
    #[must_use]
    pub fn clock(&self) -> Arc<RwLock<WorldClock>> {
        self.clock.clone()
    }

    /// 注册默认/兜底 hook（仅当无常规 hook 时生效；同插件重复注册即替换）。
    pub fn register_default(&self, plugin: impl Into<PluginId>, hook: Arc<dyn TimeHook>) {
        self.write().default = Some((plugin.into(), hook));
    }

    /// 注册常规 hook（默认优先级 0），注册后即顶替兜底实现。
    pub fn register(&self, plugin: impl Into<PluginId>, hook: Arc<dyn TimeHook>) {
        self.register_with_priority(plugin, 0, hook);
    }

    /// 注册带优先级的常规 hook（数值越大越优先；同优先级后注册优先）。
    pub fn register_with_priority(
        &self,
        plugin: impl Into<PluginId>,
        priority: i32,
        hook: Arc<dyn TimeHook>,
    ) {
        let plugin = plugin.into();
        let mut guard = self.write();
        guard.overrides.retain(|(id, _, _)| id != &plugin);
        guard.overrides.push((plugin, priority, hook));
    }

    /// 在插件 `on_register` 中安装自身 `TimeHook`，并自动登记 `on_cleanup` 回滚。
    pub fn install(
        ctx: &mut PluginContext,
        hook: Arc<dyn TimeHook>,
    ) -> Result<(), KernelError> {
        let service = match ctx.require::<TimeService>() {
            Ok(existing) => (*existing).clone(),
            Err(_) => {
                let created = Self::default();
                ctx.provide(Arc::new(created.clone()))?;
                created
            }
        };
        let id = ctx.id().clone();
        service.register(id.clone(), hook);
        ctx.on_cleanup(move || {
            service.unregister(&id);
        });
        Ok(())
    }

    /// 注销某插件的全部常规与默认 hook，返回移除条目数。
    pub fn remove_plugin(&self, plugin: &PluginId) -> usize {
        let mut guard = self.write();
        let before = guard.overrides.len();
        guard.overrides.retain(|(id, _, _)| id != plugin);
        let removed = before - guard.overrides.len();
        let default_removed = usize::from(guard.default.as_ref().is_some_and(|(id, _)| id == plugin));
        if default_removed > 0 {
            guard.default = None;
        }
        removed + default_removed
    }

    /// 注销某插件的 hook，返回是否移除成功。
    pub fn unregister(&self, plugin: &PluginId) -> bool {
        self.remove_plugin(plugin) > 0
    }

    /// 清空全部 hook（不影响监听器）。
    pub fn clear_hooks(&self) {
        let mut guard = self.write();
        guard.default = None;
        guard.overrides.clear();
    }

    /// 当前生效的唯一 `TimeHook`（常规最高优先级 → 默认兜底 → 内核级默认兜底）。
    #[must_use]
    pub fn active(&self) -> Arc<dyn TimeHook> {
        static FALLBACK: OnceLock<Arc<dyn TimeHook>> = OnceLock::new();
        let guard = self.read();
        if let Some(hook) = select_override(&guard.overrides) {
            return hook;
        }
        if let Some((_, hook)) = guard.default.as_ref() {
            return hook.clone();
        }
        drop(guard);
        FALLBACK
            .get_or_init(|| Arc::new(DefaultTimeHook::new(Self::default())))
            .clone()
    }

    /// 当前生效 hook 的插件 ID（`None` 表示内核级兜底）。
    #[must_use]
    pub fn active_provider(&self) -> Option<PluginId> {
        let guard = self.read();
        select_provider(&guard.overrides)
            .or_else(|| guard.default.as_ref().map(|(id, _)| id.clone()))
    }

    /// 是否存在顶替默认实现的第三方 hook。
    #[must_use]
    pub fn is_overridden(&self) -> bool {
        self.read()
            .overrides
            .iter()
            .any(|(id, _, _)| id.as_str() != crate::PLUGIN_ID)
    }

    /// 已登记 hook 条目总数（含默认兜底）。
    #[must_use]
    pub fn hook_count(&self) -> usize {
        let guard = self.read();
        guard.overrides.len() + usize::from(guard.default.is_some())
    }

    /// 订阅时间变化，返回订阅 ID；先注册先通知。
    pub fn subscribe<L: TimeListener + 'static>(&self, listener: L) -> TimeListenerId {
        let mut guard = self.write();
        let id = guard.next_listener;
        guard.next_listener = guard.next_listener.wrapping_add(1);
        guard.listeners.push((id, Arc::new(listener)));
        id
    }

    /// 以闭包订阅时间变化（参数类型可直接推导）。
    pub fn subscribe_fn<F>(&self, listener: F) -> TimeListenerId
    where
        F: Fn(TimeSnapshot, TimeSnapshot) + Send + Sync + 'static,
    {
        self.subscribe(listener)
    }

    /// 取消时间变化订阅。
    pub fn unsubscribe(&self, id: TimeListenerId) -> bool {
        let mut guard = self.write();
        let before = guard.listeners.len();
        guard.listeners.retain(|(listener_id, _)| *listener_id != id);
        before != guard.listeners.len()
    }

    /// 清空全部监听器。
    pub fn clear_listeners(&self) {
        self.write().listeners.clear();
    }

    /// 当前监听器数量。
    #[must_use]
    pub fn listener_count(&self) -> usize {
        self.read().listeners.len()
    }

    /// 当前生效的时间快照（经 active hook）。
    #[must_use]
    pub fn snapshot(&self) -> TimeSnapshot {
        self.active().snapshot()
    }

    /// 执行 `/time` 动作（经 active hook）。
    #[must_use]
    pub fn execute(&self, action: TimeAction) -> String {
        self.active().execute(action)
    }

    /// 查询指定维度（经 active hook）。
    #[must_use]
    pub fn query(&self, kind: TimeQuery) -> i64 {
        self.active().query(kind)
    }

    /// 设置时间预设（保持天数），通知监听器并返回新的 `day_time`。
    pub fn set(&self, preset: TimePreset) -> i64 {
        self.mutate(|clock| clock.set(preset))
    }

    /// 累加 delta tick（可跨天），通知监听器并返回新的 `game_time`。
    pub fn add(&self, delta: i64) -> i64 {
        self.mutate(|clock| clock.add(delta))
    }

    /// 自然推进 1 tick（受 `advance_time` 门控）。
    pub fn tick(&self) -> i64 {
        self.mutate(|clock| clock.tick())
    }

    /// 自然推进 `delta` tick（受 `advance_time` 门控）。
    pub fn advance(&self, delta: i64) -> i64 {
        self.mutate(|clock| clock.advance(delta))
    }

    /// 直接设置总 `game_time`（存档恢复/初始化）。
    pub fn set_game_time(&self, game_time: i64) -> i64 {
        self.mutate(|clock| clock.set_game_time(game_time))
    }

    /// 更新时钟速率（配置热更新）。
    pub fn set_tick_rate(&self, rate: f32) -> f32 {
        self.mutate(|clock| clock.set_tick_rate(rate))
    }

    /// 更新 `doDaylightCycle` gamerule（配置热更新）。
    pub fn set_advance_time(&self, advance_time: bool) {
        self.mutate(|clock| clock.set_advance_time(advance_time));
    }

    /// 依据当前生效快照构造 779 `ClientboundSetTimePacket`。
    #[must_use]
    pub fn packet(&self) -> SetTimePacket {
        let snap = self.snapshot();
        SetTimePacket::overworld(
            snap.game_time,
            snap.game_time,
            0.0,
            if snap.advance_time { snap.tick_rate } else { 0.0 },
        )
    }

    fn mutate<R>(&self, change: impl FnOnce(&mut WorldClock) -> R) -> R {
        let before = self.clock().read().unwrap_or_else(|err| err.into_inner()).snapshot();
        let result = change(&mut self.clock().write().unwrap_or_else(|err| err.into_inner()));
        let after = self.clock().read().unwrap_or_else(|err| err.into_inner()).snapshot();
        if before != after {
            self.notify(before, after);
        }
        result
    }

    fn notify(&self, before: TimeSnapshot, after: TimeSnapshot) {
        let listeners = self.read().listeners.clone();
        for (_, listener) in listeners {
            listener.on_time_change(before, after);
        }
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, Inner> {
        self.inner.read().unwrap_or_else(|err| err.into_inner())
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, Inner> {
        self.inner.write().unwrap_or_else(|err| err.into_inner())
    }
}

fn select_override(
    overrides: &[(PluginId, i32, Arc<dyn TimeHook>)],
) -> Option<Arc<dyn TimeHook>> {
    let mut best: Option<&(PluginId, i32, Arc<dyn TimeHook>)> = None;
    for entry in overrides {
        if best.is_none_or(|current| entry.1 >= current.1) {
            best = Some(entry);
        }
    }
    best.map(|(_, _, hook)| hook.clone())
}

fn select_provider(overrides: &[(PluginId, i32, Arc<dyn TimeHook>)]) -> Option<PluginId> {
    let mut best: Option<&(PluginId, i32, Arc<dyn TimeHook>)> = None;
    for entry in overrides {
        if best.is_none_or(|current| entry.1 >= current.1) {
            best = Some(entry);
        }
    }
    best.map(|(id, _, _)| id.clone())
}
