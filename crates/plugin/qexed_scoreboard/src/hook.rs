//! 可替换计分板 hook：`ScoreboardHook` trait 与按插件 ID 登记的 `ScoreboardHookRegistry`。
//!
//! 顶替语义与 `qexed_brand` / `qexed_xp` 完全一致：
//! - `qexed.scoreboard` 通过 `register_default` 注册默认/低优先级提供者；
//! - 第三方插件通过 `register` / `register_with_priority` 或 [`ScoreboardHookRegistry::install`]
//!   注册常规 hook 即顶替默认实现（数值越大越优先；同优先级后注册优先）；
//! - 第三方插件禁用/卸载（调用 `unregister` / `remove_plugin`，或 `on_cleanup` 自动回滚），
//!   默认提供者无需重启即自动恢复；
//! - `ScoreboardHookRegistry` 通过 `PluginContext::provide` 作为共享服务暴露给其他插件。

use std::sync::{Arc, RwLock};

use qexed_kernel::{KernelError, PluginContext, PluginId};

use crate::action::{ClearSidebar, SetSidebar};
use crate::config::{DEFAULT_REFRESH_SECS, ScoreboardConfig};
use crate::render::PlaceholderContext;

/// 侧栏内容提供者扩展点；第三方插件实现本 trait 即可完全顶替默认侧栏。
pub trait ScoreboardHook: Send + Sync + 'static {
    /// 提供者标签（供诊断/接线汇报）。
    fn provider_name(&self) -> &str;

    /// 建议刷新周期（秒），供宿主 tick 调度；默认 5 秒。
    fn refresh_secs(&self) -> u64 {
        DEFAULT_REFRESH_SECS
    }

    /// 按玩家上下文生成 `SetSidebar` 动作；`None` 表示当前不展示侧栏。
    fn sidebar(&self, ctx: &PlaceholderContext<'_>) -> Option<SetSidebar>;

    /// 生成 `ClearSidebar` 动作（顶替/卸载时供宿主清理旧侧栏）；默认 `None`。
    fn clear(&self) -> Option<ClearSidebar> {
        None
    }
}

/// `qexed.scoreboard` 的默认/低优先级 `ScoreboardHook` 实现。
///
/// 内部持有共享配置快照，核心 `PluginConfigRead` 事件到达后无需重注册 hook 即生效。
#[derive(Debug, Clone)]
pub struct DefaultScoreboardHook {
    config: Arc<RwLock<ScoreboardConfig>>,
}

impl DefaultScoreboardHook {
    /// 由配置构造默认 hook（内部先做安全降级）。
    #[must_use]
    pub fn new(config: ScoreboardConfig) -> Self {
        Self {
            config: Arc::new(RwLock::new(config.normalized())),
        }
    }

    /// 由共享配置句柄构造（供核心配置事件热更新）。
    #[must_use]
    pub fn with_shared(config: Arc<RwLock<ScoreboardConfig>>) -> Self {
        Self { config }
    }

    /// 当前生效配置快照（已规范化）。
    #[must_use]
    pub fn config(&self) -> ScoreboardConfig {
        self.config
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .clone()
    }

    fn read(&self) -> ScoreboardConfig {
        self.config()
    }
}

impl Default for DefaultScoreboardHook {
    fn default() -> Self {
        Self::new(ScoreboardConfig::default())
    }
}

impl ScoreboardHook for DefaultScoreboardHook {
    fn provider_name(&self) -> &str {
        crate::PLUGIN_ID
    }

    fn refresh_secs(&self) -> u64 {
        self.read().refresh_secs
    }

    fn sidebar(&self, _ctx: &PlaceholderContext<'_>) -> Option<SetSidebar> {
        let config = self.read();
        if !config.enable {
            return None;
        }
        // 动作中保留行模板；按玩家渲染在 `SetSidebar::frames(ctx)` 阶段完成。
        Some(SetSidebar::from_config(&config))
    }

    fn clear(&self) -> Option<ClearSidebar> {
        let config = self.read();
        Some(ClearSidebar::new(&config.objective).with_slot(config.display_slot()))
    }
}

#[derive(Default)]
struct Inner {
    default: Option<(PluginId, Arc<dyn ScoreboardHook>)>,
    overrides: Vec<(PluginId, i32, Arc<dyn ScoreboardHook>)>,
}

/// 按插件 ID 管理 `ScoreboardHook` 的共享注册表（`Clone` 共享内部表）。
#[derive(Clone, Default)]
pub struct ScoreboardHookRegistry {
    inner: Arc<RwLock<Inner>>,
}

impl ScoreboardHookRegistry {
    /// 注册默认/兜底 hook（仅无常规 hook 时生效；同插件重复注册即替换）。
    pub fn register_default(&self, plugin: impl Into<PluginId>, hook: Arc<dyn ScoreboardHook>) {
        let mut guard = self.write();
        guard.default = Some((plugin.into(), hook));
    }

    /// 注册常规 hook（默认优先级 0），注册后即顶替默认实现。
    pub fn register(&self, plugin: impl Into<PluginId>, hook: Arc<dyn ScoreboardHook>) {
        self.register_with_priority(plugin, 0, hook);
    }

    /// 注册带优先级的常规 hook（数值越大越优先；同优先级后注册优先）。
    pub fn register_with_priority(
        &self,
        plugin: impl Into<PluginId>,
        priority: i32,
        hook: Arc<dyn ScoreboardHook>,
    ) {
        let plugin = plugin.into();
        let mut guard = self.write();
        guard.overrides.retain(|(id, _, _)| id != &plugin);
        guard.overrides.push((plugin, priority, hook));
    }

    /// 在插件 `on_register` 中安装自身的 `ScoreboardHook` 并自动挂接 `on_cleanup` 回滚；
    /// 插件禁用/卸载后默认实现自动恢复。
    pub fn install(ctx: &mut PluginContext, hook: Arc<dyn ScoreboardHook>) -> Result<(), KernelError> {
        let registry = match ctx.require::<ScoreboardHookRegistry>() {
            Ok(existing) => (*existing).clone(),
            Err(_) => {
                let created = Arc::new(Self::default());
                ctx.provide(created.clone())?;
                (*created).clone()
            }
        };
        let id = ctx.id().clone();
        registry.register(id.clone(), hook);
        ctx.on_cleanup(move || {
            registry.unregister(&id);
        });
        Ok(())
    }

    /// 注销某插件的常规与默认 hook，返回移除条目数。
    pub fn remove_plugin(&self, plugin: &PluginId) -> usize {
        let mut guard = self.write();
        let before = guard.overrides.len();
        guard.overrides.retain(|(id, _, _)| id != plugin);
        let removed = before - guard.overrides.len();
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

    /// 注销某插件的 hook，返回是否移除成功。
    pub fn unregister(&self, plugin: &PluginId) -> bool {
        self.remove_plugin(plugin) > 0
    }

    /// 清空全部 hook。
    pub fn clear(&self) {
        let mut guard = self.write();
        guard.default = None;
        guard.overrides.clear();
    }

    /// 当前生效的唯一 `ScoreboardHook`（常规最高优先级 → 默认兜底 → 内置默认配置）。
    #[must_use]
    pub fn active(&self) -> Arc<dyn ScoreboardHook> {
        static FALLBACK: std::sync::OnceLock<Arc<dyn ScoreboardHook>> =
            std::sync::OnceLock::new();
        let guard = self.read();
        if let Some(hook) = select_override(&guard.overrides) {
            return hook;
        }
        if let Some((_, hook)) = guard.default.as_ref() {
            return hook.clone();
        }
        drop(guard);
        FALLBACK
            .get_or_init(|| Arc::new(DefaultScoreboardHook::default()))
            .clone()
    }

    /// 当前生效 hook 的插件 ID（`None` 表示内核内置兜底）。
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

    /// 已登记条目总数（含默认兜底）。
    #[must_use]
    pub fn hook_count(&self) -> usize {
        let guard = self.read();
        guard.overrides.len() + usize::from(guard.default.is_some())
    }

    /// 当前生效 hook 的刷新周期（秒）。
    #[must_use]
    pub fn refresh_secs(&self) -> u64 {
        self.active().refresh_secs()
    }

    /// 当前生效 hook 的 `SetSidebar` 动作。
    #[must_use]
    pub fn sidebar_for(&self, ctx: &PlaceholderContext<'_>) -> Option<SetSidebar> {
        self.active().sidebar(ctx)
    }

    /// 当前生效 hook 的 `ClearSidebar` 动作。
    #[must_use]
    pub fn clear_action(&self) -> Option<ClearSidebar> {
        self.active().clear()
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, Inner> {
        self.inner.read().unwrap_or_else(|err| err.into_inner())
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, Inner> {
        self.inner.write().unwrap_or_else(|err| err.into_inner())
    }
}

fn select_override(overrides: &[(PluginId, i32, Arc<dyn ScoreboardHook>)]) -> Option<Arc<dyn ScoreboardHook>> {
    let mut best: Option<&(PluginId, i32, Arc<dyn ScoreboardHook>)> = None;
    for entry in overrides {
        if best.is_none_or(|current| entry.1 >= current.1) {
            best = Some(entry);
        }
    }
    best.map(|(_, _, hook)| hook.clone())
}

fn select_provider(overrides: &[(PluginId, i32, Arc<dyn ScoreboardHook>)]) -> Option<PluginId> {
    let mut best: Option<&(PluginId, i32, Arc<dyn ScoreboardHook>)> = None;
    for entry in overrides {
        if best.is_none_or(|current| entry.1 >= current.1) {
            best = Some(entry);
        }
    }
    best.map(|(id, _, _)| id.clone())
}
