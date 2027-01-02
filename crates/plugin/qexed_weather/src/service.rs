//! `WeatherService` / `WeatherHook` 与默认兜底 + 优先级顶替注册表。
//!
//! 顶替语义与 `qexed_brand` / `qexed_permission` / `qexed_enchanting` 一致：
//! 内置默认兜底 → 第三方按 `priority`（数值越大越优先，同优先级后注册优先）顶替 →
//! `on_cleanup` 自动恢复次高优先级或内置默认。

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, RwLock};

use crate::codec::WeatherFrame;
use crate::config::{ConfigHandle, WeatherConfig};
use crate::weather::{Weather, WeatherRng, WeatherSnapshot, WeatherState, WeatherTransition};

/// 可供宿主/第三方插件实现的天气钩子。
pub trait WeatherHook: Send + Sync + 'static {
    /// 当前天气快照。
    fn snapshot(&self) -> WeatherSnapshot;
    /// 设置天气与持续时间（tick），返回 779 帧与最新状态。
    fn set_weather(&self, kind: Weather, ticks: Option<u64>) -> WeatherTransition;
    /// 推进 1 tick（倒计时、自然切换与强度插值）。
    fn tick(&self) -> WeatherTransition;
    /// 玩家入服同步当前天气所需的帧。
    fn frames_for_join(&self) -> Vec<WeatherFrame>;
    /// 立即停雨（等价于 `/weather clear`，不等待淡出）。
    fn clear_immediately(&self) -> WeatherTransition {
        self.set_weather(Weather::Clear, Some(0))
    }
}

struct WeatherServiceInner {
    state: WeatherState,
    rng: WeatherRng,
    config: ConfigHandle,
}

/// 内置 26.4.1 天气服务（线程安全共享句柄；与核心 `PluginConfigRead` 联动）。
#[derive(Clone)]
pub struct WeatherService {
    inner: Arc<RwLock<WeatherServiceInner>>,
}

impl Default for WeatherService {
    fn default() -> Self {
        Self::new(Arc::new(RwLock::new(WeatherConfig::default())))
    }
}

impl WeatherService {
    /// 以共享配置句柄创建服务。
    #[must_use]
    pub fn new(config: ConfigHandle) -> Self {
        let snapshot = config.read().unwrap_or_else(|err| err.into_inner()).clone();
        let rng = WeatherRng::new(snapshot.seed);
        let state = WeatherState::new(snapshot.clone());
        Self {
            inner: Arc::new(RwLock::new(WeatherServiceInner { state, rng, config })),
        }
    }

    /// 以显式固定种子创建服务（测试用）。
    #[must_use]
    pub fn with_seed(config: WeatherConfig, seed: u64) -> Self {
        let mut rng = WeatherRng::new(seed);
        let mut state = WeatherState::new(config.clone());
        state.set_remaining_ticks(rng.uniform(
            crate::weather::RAIN_DELAY_MIN,
            crate::weather::RAIN_DELAY_MAX,
        ));
        Self {
            inner: Arc::new(RwLock::new(WeatherServiceInner {
                state,
                rng,
                config: Arc::new(RwLock::new(config)),
            })),
        }
    }

    /// 当前天气快照。
    #[must_use]
    pub fn snapshot(&self) -> WeatherSnapshot {
        let guard = self.inner.read().unwrap_or_else(|err| err.into_inner());
        guard.state.snapshot()
    }

    /// 当前配置快照。
    #[must_use]
    pub fn config(&self) -> WeatherConfig {
        let guard = self.inner.read().unwrap_or_else(|err| err.into_inner());
        guard.config.read().unwrap_or_else(|err| err.into_inner()).clone()
    }

    /// 同步核心配置到状态机。
    fn sync_config(inner: &mut WeatherServiceInner) {
        let config = inner.config.read().unwrap_or_else(|err| err.into_inner()).clone();
        if inner.state.config() != &config {
            inner.state.set_config(config);
        }
    }

    /// 设置天气与持续时间（tick）。
    pub fn set_weather(&self, kind: Weather, ticks: Option<u64>) -> WeatherTransition {
        let mut guard = self.inner.write().unwrap_or_else(|err| err.into_inner());
        Self::sync_config(&mut guard);
        let WeatherServiceInner { state, rng, .. } = &mut *guard;
        state.set_weather(kind, ticks, rng)
    }

    /// 推进 1 tick。
    pub fn tick(&self) -> WeatherTransition {
        let mut guard = self.inner.write().unwrap_or_else(|err| err.into_inner());
        Self::sync_config(&mut guard);
        let WeatherServiceInner { state, rng, .. } = &mut *guard;
        state.tick(rng)
    }

    /// 入服同步帧。
    #[must_use]
    pub fn frames_for_join(&self) -> Vec<WeatherFrame> {
        let guard = self.inner.read().unwrap_or_else(|err| err.into_inner());
        guard.state.frames_for_join()
    }

    /// 恢复默认晴天状态（插件清理回滚用）。
    pub fn reset(&self) {
        let mut guard = self.inner.write().unwrap_or_else(|err| err.into_inner());
        let config = guard.config.read().unwrap_or_else(|err| err.into_inner()).clone();
        let rng = WeatherRng::new(config.seed);
        guard.state = WeatherState::new(config);
        guard.rng = rng;
    }
}

impl WeatherHook for WeatherService {
    fn snapshot(&self) -> WeatherSnapshot {
        WeatherService::snapshot(self)
    }

    fn set_weather(&self, kind: Weather, ticks: Option<u64>) -> WeatherTransition {
        WeatherService::set_weather(self, kind, ticks)
    }

    fn tick(&self) -> WeatherTransition {
        WeatherService::tick(self)
    }

    fn frames_for_join(&self) -> Vec<WeatherFrame> {
        WeatherService::frames_for_join(self)
    }
}

/// 内置默认兜底钩子，包装 [`WeatherService`]。
#[derive(Clone)]
pub struct DefaultWeatherHook {
    service: WeatherService,
}

impl DefaultWeatherHook {
    /// 以服务构造默认钩子。
    #[must_use]
    pub const fn new(service: WeatherService) -> Self {
        Self { service }
    }

    /// 底层服务。
    #[must_use]
    pub const fn service(&self) -> &WeatherService {
        &self.service
    }
}

impl WeatherHook for DefaultWeatherHook {
    fn snapshot(&self) -> WeatherSnapshot {
        self.service.snapshot()
    }

    fn set_weather(&self, kind: Weather, ticks: Option<u64>) -> WeatherTransition {
        self.service.set_weather(kind, ticks)
    }

    fn tick(&self) -> WeatherTransition {
        self.service.tick()
    }

    fn frames_for_join(&self) -> Vec<WeatherFrame> {
        self.service.frames_for_join()
    }
}

#[derive(Default)]
struct WeatherRegistryInner {
    default: Option<(String, Arc<dyn WeatherHook>)>,
    overrides: BTreeMap<String, (i32, u64, Arc<dyn WeatherHook>)>,
    next_seq: u64,
}

/// 天气钩子注册表（`Clone` 共享内部表）。
#[derive(Clone, Default)]
pub struct WeatherRegistry {
    inner: Arc<RwLock<WeatherRegistryInner>>,
    pending_frames: Arc<Mutex<Vec<WeatherFrame>>>,
}

impl WeatherRegistry {
    /// 空注册表。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 注册内置默认兜底钩子（仅当无常规顶替时生效）。
    pub fn register_default(&self, plugin_id: impl Into<String>, hook: Arc<dyn WeatherHook>) {
        let mut guard = self.inner.write().unwrap_or_else(|err| err.into_inner());
        guard.default = Some((plugin_id.into(), hook));
    }

    /// 注册常规顶替钩子，默认优先级 0。
    pub fn register(&self, plugin_id: impl Into<String>, hook: Arc<dyn WeatherHook>) {
        self.register_with_priority(plugin_id, 0, hook);
    }

    /// 按优先级注册顶替钩子（数值越大越优先；同优先级后注册优先）。
    pub fn register_with_priority(
        &self,
        plugin_id: impl Into<String>,
        priority: i32,
        hook: Arc<dyn WeatherHook>,
    ) {
        let mut guard = self.inner.write().unwrap_or_else(|err| err.into_inner());
        let seq = guard.next_seq;
        guard.next_seq = guard.next_seq.wrapping_add(1);
        guard
            .overrides
            .insert(plugin_id.into(), (priority, seq, hook));
    }

    /// 注销某插件的顶替钩子，返回是否移除。
    pub fn unregister(&self, plugin_id: &str) -> bool {
        self.inner
            .write()
            .unwrap_or_else(|err| err.into_inner())
            .overrides
            .remove(plugin_id)
            .is_some()
    }

    /// 移除某插件的默认与顶替注册，返回移除数量。
    pub fn remove_plugin(&self, plugin_id: &str) -> usize {
        let mut guard = self.inner.write().unwrap_or_else(|err| err.into_inner());
        let mut removed = usize::from(guard.overrides.remove(plugin_id).is_some());
        if guard.default.as_ref().is_some_and(|(id, _)| id == plugin_id) {
            guard.default = None;
            removed += 1;
        }
        removed
    }

    /// 是否存在常规顶替。
    #[must_use]
    pub fn is_overridden(&self) -> bool {
        !self
            .inner
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .overrides
            .is_empty()
    }

    /// 顶替注册数量。
    #[must_use]
    pub fn override_count(&self) -> usize {
        self.inner
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .overrides
            .len()
    }

    /// 当前生效钩子（按优先级 + 注册序；无顶替时回退内置默认）。
    #[must_use]
    pub fn active_hook(&self) -> Arc<dyn WeatherHook> {
        let guard = self.inner.read().unwrap_or_else(|err| err.into_inner());
        guard
            .overrides
            .values()
            .max_by_key(|(priority, seq, _)| (*priority, *seq))
            .map(|(_, _, hook)| hook.clone())
            .or_else(|| guard.default.as_ref().map(|(_, hook)| hook.clone()))
            .unwrap_or_else(|| Arc::new(WeatherService::default()))
    }

    /// 当前生效钩子归属插件 id（`None` 表示仅剩纯默认回退）。
    #[must_use]
    pub fn active_plugin(&self) -> Option<String> {
        let guard = self.inner.read().unwrap_or_else(|err| err.into_inner());
        guard
            .overrides
            .iter()
            .max_by_key(|(_, (priority, seq, _))| (*priority, *seq))
            .map(|(id, _)| id.clone())
            .or_else(|| guard.default.as_ref().map(|(id, _)| id.clone()))
    }

    /// 清空全部注册。
    pub fn clear(&self) {
        let mut guard = self.inner.write().unwrap_or_else(|err| err.into_inner());
        guard.default = None;
        guard.overrides.clear();
    }

    /// 当前生效天气快照。
    #[must_use]
    pub fn snapshot(&self) -> WeatherSnapshot {
        self.active_hook().snapshot()
    }

    /// 经当前生效钩子设置天气（产生的帧同时进入待广播队列）。
    pub fn set_weather(&self, kind: Weather, ticks: Option<u64>) -> WeatherTransition {
        let transition = self.active_hook().set_weather(kind, ticks);
        self.enqueue(&transition);
        transition
    }

    /// 经当前生效钩子推进 1 tick（产生的帧同时进入待广播队列）。
    pub fn tick(&self) -> WeatherTransition {
        let transition = self.active_hook().tick();
        self.enqueue(&transition);
        transition
    }

    /// 经当前生效钩子立即停雨（产生的帧同时进入待广播队列）。
    pub fn clear_immediately(&self) -> WeatherTransition {
        let transition = self.active_hook().clear_immediately();
        self.enqueue(&transition);
        transition
    }

    /// 经当前生效钩子生成入服同步帧。
    #[must_use]
    pub fn frames_for_join(&self) -> Vec<WeatherFrame> {
        self.active_hook().frames_for_join()
    }

    fn enqueue(&self, transition: &WeatherTransition) {
        if transition.frames.is_empty() {
            return;
        }
        let mut pending = self.pending_frames.lock().unwrap_or_else(|err| err.into_inner());
        pending.extend(transition.frames.iter().copied());
    }

    /// 取出并清空待广播 779 帧（供主机在命令/tick 后下发给客户端）。
    #[must_use]
    pub fn drain_frames(&self) -> Vec<WeatherFrame> {
        std::mem::take(&mut *self.pending_frames.lock().unwrap_or_else(|err| err.into_inner()))
    }

    /// 当前待广播帧数量。
    #[must_use]
    pub fn pending_frame_count(&self) -> usize {
        self.pending_frames.lock().unwrap_or_else(|err| err.into_inner()).len()
    }
}
