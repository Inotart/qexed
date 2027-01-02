//! 可替换经验 hook：`XpHook` trait 与按插件 ID 登记的 `XpHookRegistry`。
//!
//! 顶替语义与 `qexed_brand` 的 `CustomPayloadHook` 一致：
//! - `qexed_xp` 以 `register_default(PLUGIN_ID, ...)` 注册默认/兜底实现；
//! - 任何第三方插件以 `register` / `register_with_priority` 注册常规 hook 即短路顶替，
//!   按优先级（数值越大优先；同优先级后注册优先）选择唯一主提供者；
//! - 第三方插件被禁用/卸载（调用 `unregister` / `remove_plugin`，或使用 [`XpHookRegistry::install`]
//!   自动挂接 `PluginContext::on_cleanup`）后，默认实现无需重启即自动恢复；
//! - 若尚未有默认实现，`active()` 仍返回内置 `Now` 公式，保证经验系统永不为空。

use std::sync::{Arc, OnceLock, RwLock};

use qexed_kernel::{KernelError, PluginContext, PluginId};

use crate::config::{BuiltinFormula, XpConfig};
use crate::formula::{
    XpState, default_add_experience, default_give_experience_levels_with_cap,
    default_state_for_total,
};

/// 经验计算/发放扩展点。第三方插件实现本 trait 即可完全代替经验系统。
///
/// 最小实现只需提供 [`needed_for_next_level`](Self::needed_for_next_level) 与
/// [`total_xp_for_level`](Self::total_xp_for_level)；其余方法提供与 Wiki 公式一致的默认演算，
/// 需要自定义发放/扣回语义时可单独覆写。
pub trait XpHook: Send + Sync + 'static {
    /// 当前经验公式标签（与配置的 `empirical_formula` 对应，供诊断与接线汇报）。
    fn formula_label(&self) -> String;

    /// 升下一级所需经验（对齐 `Player.getXpNeededForNextLevel`）。
    fn needed_for_next_level(&self, level: i32) -> i32;

    /// 到达 `level` 级所需累计经验（必须随 `level` 单调递增，供逆公式与等级发放使用）。
    fn total_xp_for_level(&self, level: i32) -> i32;

    /// 累计经验 → `(progress, level, total)`。
    fn state_for_total(&self, total: i32) -> XpState {
        default_state_for_total(self, total)
    }

    /// 发放/扣除经验（对齐 `Player.addExperience`）。
    fn add_experience(
        &self,
        total: i32,
        level: i32,
        progress: f32,
        amount: i32,
    ) -> XpState {
        default_add_experience(self, total, level, progress, amount)
    }

    /// 直接增减等级（对齐 `Player.giveExperienceLevels` 的饱和加）。
    fn give_experience_levels(
        &self,
        total: i32,
        level: i32,
        progress: f32,
        levels: i32,
    ) -> XpState {
        default_give_experience_levels_with_cap(
            self,
            total,
            level,
            progress,
            levels,
            i32::MAX,
        )
    }
}

/// `qexed_xp` 的默认/兜底 `XpHook` 实现。
///
/// 内置 `empirical_formula` 三个字面值分别选用对应 Wiki 公式；
/// 其他任何值作为 Label 原样保留（由第三方 `XpHook` 消费），在未顶替时
/// **如实回退**到 `Now` 公式，不伪造自定义计算。
#[derive(Debug, Clone)]
pub struct DefaultXpHook {
    config: Arc<RwLock<XpConfig>>,
}

impl DefaultXpHook {
    /// 由核心配置事件维护的共享配置句柄构造默认 hook。
    #[must_use]
    pub fn new(config: Arc<RwLock<XpConfig>>) -> Self {
        Self { config }
    }

    /// 当前配置快照。
    #[must_use]
    pub fn config_snapshot(&self) -> XpConfig {
        self.config.read().unwrap_or_else(|err| err.into_inner()).clone()
    }

    /// 实际生效的内置兜底公式（Label 时为 `Now`）。
    #[must_use]
    pub fn effective_formula(&self) -> BuiltinFormula {
        self.config_snapshot().resolution().effective
    }

    /// 配置中的原始公式标签（内置公式返回规范字面值，Label 返回原值）。
    #[must_use]
    pub fn configured_label(&self) -> String {
        self.config_snapshot().empirical_formula
    }

    /// `totalExperience` 上限。
    #[must_use]
    pub fn max_total_experience(&self) -> i32 {
        self.config_snapshot().max_total_experience
    }
}

impl XpHook for DefaultXpHook {
    fn formula_label(&self) -> String {
        self.configured_label()
    }

    fn needed_for_next_level(&self, level: i32) -> i32 {
        self.effective_formula().needed_for_next_level(level)
    }

    fn total_xp_for_level(&self, level: i32) -> i32 {
        self.effective_formula().total_xp_for_level(level)
    }

    fn state_for_total(&self, total: i32) -> XpState {
        let config = self.config_snapshot();
        config
            .resolution()
            .effective
            .state_for_total_with_cap(total, config.max_total_experience)
    }

    fn add_experience(
        &self,
        total: i32,
        level: i32,
        progress: f32,
        amount: i32,
    ) -> XpState {
        let config = self.config_snapshot();
        config.resolution().effective.add_experience_with_cap(
            total,
            level,
            progress,
            amount,
            config.max_total_experience,
        )
    }

    fn give_experience_levels(
        &self,
        total: i32,
        level: i32,
        progress: f32,
        levels: i32,
    ) -> XpState {
        let config = self.config_snapshot();
        config.resolution().effective.give_experience_levels_with_cap(
            total,
            level,
            progress,
            levels,
            config.max_total_experience,
        )
    }
}

#[derive(Default)]
struct Inner {
    default: Option<(PluginId, Arc<dyn XpHook>)>,
    overrides: Vec<(PluginId, i32, Arc<dyn XpHook>)>,
}

/// 按插件 ID 管理 `XpHook` 的共享注册表（与 `HookRegistry` 同样为 `Clone` 共享内部表）。
#[derive(Clone, Default)]
pub struct XpHookRegistry {
    inner: Arc<RwLock<Inner>>,
}

impl XpHookRegistry {
    /// 注册默认/兜底 hook（仅当无常规 hook 时生效；同插件重复注册即替换）。
    pub fn register_default(&self, plugin: impl Into<PluginId>, hook: Arc<dyn XpHook>) {
        let mut guard = self.write();
        guard.default = Some((plugin.into(), hook));
    }

    /// 注册常规 hook（默认优先级 0），注册后即顶替兜底实现。
    pub fn register(&self, plugin: impl Into<PluginId>, hook: Arc<dyn XpHook>) {
        self.register_with_priority(plugin, 0, hook);
    }

    /// 注册带优先级的常规 hook（数值越大越优先；同优先级后注册优先）。
    pub fn register_with_priority(
        &self,
        plugin: impl Into<PluginId>,
        priority: i32,
        hook: Arc<dyn XpHook>,
    ) {
        let plugin = plugin.into();
        let mut guard = self.write();
        guard.overrides.retain(|(id, _, _)| id != &plugin);
        guard.overrides.push((plugin, priority, hook));
    }

    /// 在插件 `on_register` 中安装自身 `XpHook`，并自动登记 `on_cleanup` 回滚；
    /// 插件禁用/卸载后默认实现自动恢复。
    pub fn install(ctx: &mut PluginContext, hook: Arc<dyn XpHook>) -> Result<(), KernelError> {
        let registry = match ctx.require::<XpHookRegistry>() {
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

    /// 当前生效的唯一 `XpHook`（常规最高优先级 → 默认兜底 → 内置 `Now`）。
    #[must_use]
    pub fn active(&self) -> Arc<dyn XpHook> {
        static FALLBACK: OnceLock<Arc<dyn XpHook>> = OnceLock::new();
        let guard = self.read();
        if let Some(hook) = select_override(&guard.overrides) {
            return hook;
        }
        if let Some((_, hook)) = guard.default.as_ref() {
            return hook.clone();
        }
        drop(guard);
        FALLBACK
            .get_or_init(|| Arc::new(BuiltinFormula::Now))
            .clone()
    }

    /// 当前生效 hook 的插件 ID（`None` 表示内核内置 `Now` 兜底）。
    #[must_use]
    pub fn active_provider(&self) -> Option<PluginId> {
        let guard = self.read();
        select_provider(&guard.overrides).or_else(|| guard.default.as_ref().map(|(id, _)| id.clone()))
    }

    /// 是否存在顶替默认实现的第三方 hook。
    #[must_use]
    pub fn is_overridden(&self) -> bool {
        self.read().overrides.iter().any(|(id, _, _)| id.as_str() != crate::PLUGIN_ID)
    }

    /// 已登记条目总数（含默认兜底）。
    #[must_use]
    pub fn hook_count(&self) -> usize {
        let guard = self.read();
        guard.overrides.len() + usize::from(guard.default.is_some())
    }

    /// 当前生效 hook 的公式标签。
    #[must_use]
    pub fn active_formula_label(&self) -> String {
        self.active().formula_label()
    }

    /// 便捷转发：升下一级所需经验。
    #[must_use]
    pub fn needed_for_next_level(&self, level: i32) -> i32 {
        self.active().needed_for_next_level(level)
    }

    /// 便捷转发：到达 `level` 级所需累计经验。
    #[must_use]
    pub fn total_xp_for_level(&self, level: i32) -> i32 {
        self.active().total_xp_for_level(level)
    }

    /// 便捷转发：累计经验 → `(progress, level, total)`。
    #[must_use]
    pub fn state_for_total(&self, total: i32) -> XpState {
        self.active().state_for_total(total)
    }

    /// 便捷转发：发放/扣除经验。
    #[must_use]
    pub fn add_experience(
        &self,
        total: i32,
        level: i32,
        progress: f32,
        amount: i32,
    ) -> XpState {
        self.active().add_experience(total, level, progress, amount)
    }

    /// 便捷转发：增减等级（饱和加）。
    #[must_use]
    pub fn give_experience_levels(
        &self,
        total: i32,
        level: i32,
        progress: f32,
        levels: i32,
    ) -> XpState {
        self.active()
            .give_experience_levels(total, level, progress, levels)
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, Inner> {
        self.inner.read().unwrap_or_else(|err| err.into_inner())
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, Inner> {
        self.inner.write().unwrap_or_else(|err| err.into_inner())
    }
}

fn select_override(overrides: &[(PluginId, i32, Arc<dyn XpHook>)]) -> Option<Arc<dyn XpHook>> {
    let mut best: Option<&(PluginId, i32, Arc<dyn XpHook>)> = None;
    for entry in overrides {
        if best.is_none_or(|current| entry.1 >= current.1) {
            best = Some(entry);
        }
    }
    best.map(|(_, _, hook)| hook.clone())
}

fn select_provider(overrides: &[(PluginId, i32, Arc<dyn XpHook>)]) -> Option<PluginId> {
    let mut best: Option<&(PluginId, i32, Arc<dyn XpHook>)> = None;
    for entry in overrides {
        if best.is_none_or(|current| entry.1 >= current.1) {
            best = Some(entry);
        }
    }
    best.map(|(id, _, _)| id.clone())
}
