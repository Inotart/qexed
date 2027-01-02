//! `TitleService` / `TitleHook` / `TitleRegistry`：标题状态服务、帧输出订阅与优先级顶替。
//!
//! - [`TitleService`] 持有每玩家权威 [`TitleStateMachine`] 与 [`TitleConfig`] 热更新句柄，
//!   可直接被其他插件调用 `show_title` / `set_times` / `clear` / `reset` / `tick`；
//! - [`TitleHook`] 为可顶替扩展点，[`DefaultTitleHook`] 包装 [`TitleService`] 作为内置兜底；
//! - [`TitleRegistry`] 以 `default → overrides(priority, seq)` 选择唯一生效 hook，
//!   第三方按 `plugin_id` + `priority` 注册顶替（数值越大越优先，同优先级后注册优先），
//!   `on_cleanup` 自动卸载并恢复次高优先级或内置默认；
//! - 所有产生的 779 [`TitleFrame`] 既通知 [`TitleListener`] 也进入待广播队列，
//!   供主会话 `drain_frames()` 下发客户端。

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, RwLock};

use qexed_kernel::{KernelError, PluginContext, PluginId};
use serde_json::Value;

use crate::codec::TitleFrame;
use crate::command::TitleCommand;
use crate::config::{ConfigHandle, TitleConfig};
use crate::title::{PlayerTitleState, TitleKind, TitleStateMachine, TitleTimes};

/// 标题帧监听器；回调在锁外调用，可安全重入服务/注册表。
pub trait TitleListener: Send + Sync + 'static {
    /// 目标玩家产生新标题帧时回调。
    fn on_title_frames(&self, target: &str, frames: &[TitleFrame]);
}

impl<F> TitleListener for F
where
    F: Fn(&str, &[TitleFrame]) + Send + Sync + 'static,
{
    fn on_title_frames(&self, target: &str, frames: &[TitleFrame]) {
        self(target, frames);
    }
}

/// 监听器订阅 ID。
pub type TitleListenerId = u64;

/// 标题扩展点：第三方插件实现本 trait 即可接管标题语义与帧输出。
pub trait TitleHook: Send + Sync + 'static {
    /// 显示标题 / 副标题 / actionbar。
    fn show_title(&self, target: &str, kind: TitleKind, component: Value) -> Vec<TitleFrame>;

    /// 设置动画时长。
    fn set_times(&self, target: &str, times: TitleTimes) -> Vec<TitleFrame>;

    /// 清屏（`ClientboundClearTitlesPacket(false)`）。
    fn clear(&self, target: &str) -> Vec<TitleFrame>;

    /// 重置（`ClientboundClearTitlesPacket(true)`）。
    fn reset(&self, target: &str) -> Vec<TitleFrame>;

    /// 逐 tick 推进，返回带目标名的帧（默认状态机到期不产生帧）。
    fn tick(&self) -> Vec<(String, TitleFrame)>;

    /// 构造玩家入服同步帧。
    fn frames_for_join(&self, target: &str) -> Vec<TitleFrame>;

    /// 查询玩家标题状态。
    fn state(&self, target: &str) -> Option<PlayerTitleState>;

    /// 可选：接管 `/title` 命令的响应文案；`None` 表示使用 26.4.1 原版文案。
    fn command_response(&self, _target: &str, _command: &TitleCommand) -> Option<String> {
        None
    }
}

struct TitleServiceInner {
    titles: TitleStateMachine,
    config: ConfigHandle,
    listeners: Vec<(TitleListenerId, Arc<dyn TitleListener>)>,
    next_listener: TitleListenerId,
}

/// 标题状态服务（`Clone` 共享内部状态，注册为内核服务 `qexed:title_service`）。
#[derive(Clone)]
pub struct TitleService {
    inner: Arc<RwLock<TitleServiceInner>>,
    pending: Arc<Mutex<Vec<(String, TitleFrame)>>>,
}

impl Default for TitleService {
    fn default() -> Self {
        Self::new(Arc::new(RwLock::new(TitleConfig::default())))
    }
}

impl TitleService {
    /// 以共享配置句柄构造服务。
    #[must_use]
    pub fn new(config: ConfigHandle) -> Self {
        let times = config
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .times();
        Self {
            inner: Arc::new(RwLock::new(TitleServiceInner {
                titles: TitleStateMachine::new(times),
                config,
                listeners: Vec::new(),
                next_listener: 0,
            })),
            pending: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, TitleServiceInner> {
        self.inner.read().unwrap_or_else(|err| err.into_inner())
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, TitleServiceInner> {
        self.inner.write().unwrap_or_else(|err| err.into_inner())
    }

    /// 当前配置快照。
    #[must_use]
    pub fn config(&self) -> TitleConfig {
        self.read().config.read().unwrap_or_else(|err| err.into_inner()).clone()
    }

    /// 同步配置并应用默认时长（核心配置事件热更新入口）。
    pub fn set_config(&self, config: TitleConfig) {
        let normalized = config.normalized();
        *self.read().config.write().unwrap_or_else(|err| err.into_inner()) = normalized.clone();
        self.set_default_times(normalized.times());
    }

    /// 设置默认时长并应用到所有已登记玩家。
    pub fn set_default_times(&self, times: TitleTimes) -> Vec<(String, TitleFrame)> {
        let frames = self.write().titles.set_default_times(times);
        self.record(&frames);
        frames
    }

    /// 查询玩家状态。
    #[must_use]
    pub fn state(&self, target: &str) -> Option<PlayerTitleState> {
        self.read().titles.state(target).cloned()
    }

    /// 显示标题 / 副标题 / actionbar；非法组件返回 `None`。
    pub fn show_title(
        &self,
        target: &str,
        kind: TitleKind,
        component: Value,
    ) -> Option<TitleFrame> {
        let frame = self.write().titles.player_mut(target).show(kind, component)?;
        self.record(&[(target.to_string(), frame.clone())]);
        Some(frame)
    }

    /// 设置动画时长。
    pub fn set_times(&self, target: &str, times: TitleTimes) -> TitleFrame {
        let frame = self.write().titles.player_mut(target).set_times(times);
        self.record(&[(target.to_string(), frame.clone())]);
        frame
    }

    /// 清屏（不重置时长）。
    pub fn clear(&self, target: &str) -> TitleFrame {
        let frame = self.write().titles.player_mut(target).clear();
        self.record(&[(target.to_string(), frame.clone())]);
        frame
    }

    /// 重置（清屏并恢复 10/70/20 默认时长）。
    pub fn reset(&self, target: &str) -> TitleFrame {
        let frame = self.write().titles.player_mut(target).reset();
        self.record(&[(target.to_string(), frame.clone())]);
        frame
    }

    /// 推进 1 tick，到期自动清空对应组件；返回产生的帧（通常为空）。
    pub fn tick(&self) -> Vec<(String, TitleFrame)> {
        self.write().titles.tick();
        Vec::new()
    }

    /// 构造玩家入服同步帧。
    #[must_use]
    pub fn frames_for_join(&self, target: &str) -> Vec<TitleFrame> {
        self.read().titles.frames_for_join(target)
    }

    /// 移除玩家（退出登录）。
    pub fn remove_player(&self, target: &str) -> bool {
        self.write().titles.remove_player(target)
    }

    /// 已登记玩家数量。
    #[must_use]
    pub fn player_count(&self) -> usize {
        self.read().titles.player_count()
    }

    /// 清空全部状态并恢复原版默认时长（插件清理回滚）。
    pub fn reset_all(&self) {
        self.write().titles.clear_all();
        self.pending.lock().unwrap_or_else(|err| err.into_inner()).clear();
    }

    /// 订阅标题帧输出，返回订阅 ID；先注册先通知。
    pub fn subscribe<L: TitleListener + 'static>(&self, listener: L) -> TitleListenerId {
        let mut guard = self.write();
        let id = guard.next_listener;
        guard.next_listener = guard.next_listener.wrapping_add(1);
        guard.listeners.push((id, Arc::new(listener)));
        id
    }

    /// 以闭包订阅标题帧输出。
    pub fn subscribe_fn<F>(&self, listener: F) -> TitleListenerId
    where
        F: Fn(&str, &[TitleFrame]) + Send + Sync + 'static,
    {
        self.subscribe(listener)
    }

    /// 取消标题帧订阅。
    pub fn unsubscribe(&self, id: TitleListenerId) -> bool {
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

    /// 取出并清空待广播帧（供主会话下发客户端）。
    #[must_use]
    pub fn drain_frames(&self) -> Vec<(String, TitleFrame)> {
        std::mem::take(&mut *self.pending.lock().unwrap_or_else(|err| err.into_inner()))
    }

    /// 当前待广播帧数量。
    #[must_use]
    pub fn pending_frame_count(&self) -> usize {
        self.pending.lock().unwrap_or_else(|err| err.into_inner()).len()
    }

    fn record(&self, frames: &[(String, TitleFrame)]) {
        if frames.is_empty() {
            return;
        }
        self.pending
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .extend_from_slice(frames);
        let listeners = self.read().listeners.clone();
        for (_, listener) in listeners {
            let mut batch = Vec::new();
            let mut current_target: Option<&str> = None;
            for (target, frame) in frames {
                if current_target != Some(target.as_str()) {
                    if let Some(prev) = current_target {
                        listener.on_title_frames(prev, &batch);
                    }
                    batch.clear();
                    current_target = Some(target.as_str());
                }
                batch.push(frame.clone());
            }
            if let Some(prev) = current_target {
                listener.on_title_frames(prev, &batch);
            }
        }
    }
}

impl TitleHook for TitleService {
    fn show_title(&self, target: &str, kind: TitleKind, component: Value) -> Vec<TitleFrame> {
        TitleService::show_title(self, target, kind, component).into_iter().collect()
    }

    fn set_times(&self, target: &str, times: TitleTimes) -> Vec<TitleFrame> {
        vec![TitleService::set_times(self, target, times)]
    }

    fn clear(&self, target: &str) -> Vec<TitleFrame> {
        vec![TitleService::clear(self, target)]
    }

    fn reset(&self, target: &str) -> Vec<TitleFrame> {
        vec![TitleService::reset(self, target)]
    }

    fn tick(&self) -> Vec<(String, TitleFrame)> {
        TitleService::tick(self)
    }

    fn frames_for_join(&self, target: &str) -> Vec<TitleFrame> {
        TitleService::frames_for_join(self, target)
    }

    fn state(&self, target: &str) -> Option<PlayerTitleState> {
        TitleService::state(self, target)
    }
}

/// 内置默认兜底 `TitleHook`，包装 [`TitleService`]。
#[derive(Clone)]
pub struct DefaultTitleHook {
    service: TitleService,
}

impl DefaultTitleHook {
    /// 构造默认钩子。
    #[must_use]
    pub const fn new(service: TitleService) -> Self {
        Self { service }
    }

    /// 底层标题服务。
    #[must_use]
    pub const fn service(&self) -> &TitleService {
        &self.service
    }
}

impl TitleHook for DefaultTitleHook {
    fn show_title(&self, target: &str, kind: TitleKind, component: Value) -> Vec<TitleFrame> {
        TitleHook::show_title(&self.service, target, kind, component)
    }

    fn set_times(&self, target: &str, times: TitleTimes) -> Vec<TitleFrame> {
        TitleHook::set_times(&self.service, target, times)
    }

    fn clear(&self, target: &str) -> Vec<TitleFrame> {
        TitleHook::clear(&self.service, target)
    }

    fn reset(&self, target: &str) -> Vec<TitleFrame> {
        TitleHook::reset(&self.service, target)
    }

    fn tick(&self) -> Vec<(String, TitleFrame)> {
        self.service.tick()
    }

    fn frames_for_join(&self, target: &str) -> Vec<TitleFrame> {
        self.service.frames_for_join(target)
    }

    fn state(&self, target: &str) -> Option<PlayerTitleState> {
        self.service.state(target)
    }
}

#[derive(Default)]
struct TitleRegistryInner {
    default: Option<(PluginId, Arc<dyn TitleHook>)>,
    overrides: BTreeMap<PluginId, (i32, u64, Arc<dyn TitleHook>)>,
    next_seq: u64,
    listeners: Vec<(TitleListenerId, Arc<dyn TitleListener>)>,
    next_listener: TitleListenerId,
}

/// 标题 hook 注册表（`Clone` 共享内部表，注册为内核服务 `qexed:title_registry`）。
#[derive(Clone, Default)]
pub struct TitleRegistry {
    inner: Arc<RwLock<TitleRegistryInner>>,
    pending: Arc<Mutex<Vec<(String, TitleFrame)>>>,
}

impl TitleRegistry {
    /// 空注册表。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 注册内置默认兜底钩子（仅当无常规顶替时生效；同插件重复注册即替换）。
    pub fn register_default(&self, plugin: impl Into<PluginId>, hook: Arc<dyn TitleHook>) {
        self.write().default = Some((plugin.into(), hook));
    }

    /// 注册常规顶替钩子（默认优先级 0）；注册后即短路顶替兜底实现。
    pub fn register(&self, plugin: impl Into<PluginId>, hook: Arc<dyn TitleHook>) {
        self.register_with_priority(plugin, 0, hook);
    }

    /// 按优先级注册顶替钩子（数值越大越优先；同优先级后注册优先）。
    pub fn register_with_priority(
        &self,
        plugin: impl Into<PluginId>,
        priority: i32,
        hook: Arc<dyn TitleHook>,
    ) {
        let mut guard = self.write();
        let seq = guard.next_seq;
        guard.next_seq = guard.next_seq.wrapping_add(1);
        guard.overrides.insert(plugin.into(), (priority, seq, hook));
    }

    /// 在插件 `on_register` 中安装自身 `TitleHook`，并自动挂接 `on_cleanup` 回滚。
    pub fn install(ctx: &mut PluginContext, hook: Arc<dyn TitleHook>) -> Result<(), KernelError> {
        Self::install_with_priority(ctx, 0, hook)
    }

    /// 在插件 `on_register` 中按优先级安装自身 `TitleHook`，`on_cleanup` 自动卸载。
    pub fn install_with_priority(
        ctx: &mut PluginContext,
        priority: i32,
        hook: Arc<dyn TitleHook>,
    ) -> Result<(), KernelError> {
        let registry = match ctx.require::<TitleRegistry>() {
            Ok(existing) => (*existing).clone(),
            Err(_) => {
                let created = Arc::new(Self::default());
                ctx.provide(created.clone())?;
                (*created).clone()
            }
        };
        let id = ctx.id().clone();
        registry.register_with_priority(id.clone(), priority, hook);
        ctx.on_cleanup(move || {
            registry.unregister(&id);
        });
        Ok(())
    }

    /// 注销某插件的顶替钩子，返回是否移除。
    pub fn unregister(&self, plugin: &PluginId) -> bool {
        self.write().overrides.remove(plugin).is_some()
    }

    /// 移除某插件的默认与顶替注册，返回移除条目数。
    pub fn remove_plugin(&self, plugin: &PluginId) -> usize {
        let mut guard = self.write();
        let removed = usize::from(guard.overrides.remove(plugin).is_some());
        let default_removed = usize::from(
            guard
                .default
                .as_ref()
                .is_some_and(|(id, _)| id == plugin),
        );
        if default_removed > 0 {
            guard.default = None;
        }
        removed + default_removed
    }

    /// 是否存在任何顶替钩子。
    #[must_use]
    pub fn is_overridden(&self) -> bool {
        !self.read().overrides.is_empty()
    }

    /// 是否存在除内置插件之外的顶替钩子。
    #[must_use]
    pub fn has_third_party_override(&self) -> bool {
        self.read()
            .overrides
            .keys()
            .any(|id| id.as_str() != crate::PLUGIN_ID)
    }

    /// 顶替注册数量。
    #[must_use]
    pub fn override_count(&self) -> usize {
        self.read().overrides.len()
    }

    /// 当前生效的唯一 `TitleHook`（常规最高优先级 → 默认兜底 → 内核级空兜底）。
    #[must_use]
    pub fn active_hook(&self) -> Arc<dyn TitleHook> {
        let guard = self.read();
        guard
            .overrides
            .values()
            .max_by_key(|(priority, seq, _)| (*priority, *seq))
            .map(|(_, _, hook)| hook.clone())
            .or_else(|| guard.default.as_ref().map(|(_, hook)| hook.clone()))
            .unwrap_or_else(|| Arc::new(TitleService::default()))
    }

    /// 当前生效钩子归属插件 id。
    #[must_use]
    pub fn active_provider(&self) -> Option<PluginId> {
        let guard = self.read();
        guard
            .overrides
            .iter()
            .max_by_key(|(_, (priority, seq, _))| (*priority, *seq))
            .map(|(id, _)| id.clone())
            .or_else(|| guard.default.as_ref().map(|(id, _)| id.clone()))
    }

    /// 清空全部注册（不影响监听器）。
    pub fn clear(&self) {
        let mut guard = self.write();
        guard.default = None;
        guard.overrides.clear();
    }

    /// 经当前生效钩子显示标题并记录/广播帧。
    pub fn show_title(
        &self,
        target: &str,
        kind: TitleKind,
        component: Value,
    ) -> Vec<TitleFrame> {
        let frames = self.active_hook().show_title(target, kind, component);
        self.record(target, &frames);
        frames
    }

    /// 经当前生效钩子设置时长并记录/广播帧。
    pub fn set_times(&self, target: &str, times: TitleTimes) -> Vec<TitleFrame> {
        let frames = self.active_hook().set_times(target, times);
        self.record(target, &frames);
        frames
    }

    /// 经当前生效钩子清屏并记录/广播帧。
    pub fn clear_title(&self, target: &str) -> Vec<TitleFrame> {
        let frames = self.active_hook().clear(target);
        self.record(target, &frames);
        frames
    }

    /// 经当前生效钩子重置并记录/广播帧。
    pub fn reset_title(&self, target: &str) -> Vec<TitleFrame> {
        let frames = self.active_hook().reset(target);
        self.record(target, &frames);
        frames
    }

    /// 经当前生效钩子推进 1 tick 并记录/广播产生的帧。
    pub fn tick(&self) -> Vec<(String, TitleFrame)> {
        let frames = self.active_hook().tick();
        for (target, batch) in &frames {
            self.record(target, std::slice::from_ref(batch));
        }
        frames
    }

    /// 经当前生效钩子构造入服同步帧。
    #[must_use]
    pub fn frames_for_join(&self, target: &str) -> Vec<TitleFrame> {
        self.active_hook().frames_for_join(target)
    }

    /// 经当前生效钩子查询玩家状态。
    #[must_use]
    pub fn state(&self, target: &str) -> Option<PlayerTitleState> {
        self.active_hook().state(target)
    }

    /// 经当前生效钩子查询自定义命令响应（`None` 表示使用原版文案）。
    #[must_use]
    pub fn command_response(&self, target: &str, command: &TitleCommand) -> Option<String> {
        self.active_hook().command_response(target, command)
    }

    /// 订阅标题帧输出，返回订阅 ID；先注册先通知。
    pub fn subscribe<L: TitleListener + 'static>(&self, listener: L) -> TitleListenerId {
        let mut guard = self.write();
        let id = guard.next_listener;
        guard.next_listener = guard.next_listener.wrapping_add(1);
        guard.listeners.push((id, Arc::new(listener)));
        id
    }

    /// 以闭包订阅标题帧输出。
    pub fn subscribe_fn<F>(&self, listener: F) -> TitleListenerId
    where
        F: Fn(&str, &[TitleFrame]) + Send + Sync + 'static,
    {
        self.subscribe(listener)
    }

    /// 取消标题帧订阅。
    pub fn unsubscribe(&self, id: TitleListenerId) -> bool {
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

    /// 取出并清空待广播帧（供主会话下发客户端）。
    #[must_use]
    pub fn drain_frames(&self) -> Vec<(String, TitleFrame)> {
        std::mem::take(&mut *self.pending.lock().unwrap_or_else(|err| err.into_inner()))
    }

    /// 当前待广播帧数量。
    #[must_use]
    pub fn pending_frame_count(&self) -> usize {
        self.pending.lock().unwrap_or_else(|err| err.into_inner()).len()
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, TitleRegistryInner> {
        self.inner.read().unwrap_or_else(|err| err.into_inner())
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, TitleRegistryInner> {
        self.inner.write().unwrap_or_else(|err| err.into_inner())
    }

    fn record(&self, target: &str, frames: &[TitleFrame]) {
        if frames.is_empty() {
            return;
        }
        let mut pending = self.pending.lock().unwrap_or_else(|err| err.into_inner());
        pending.extend(frames.iter().cloned().map(|frame| (target.to_string(), frame)));
        drop(pending);
        let listeners = self.read().listeners.clone();
        for (_, listener) in listeners {
            listener.on_title_frames(target, frames);
        }
    }
}
