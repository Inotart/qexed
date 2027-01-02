//! `PermissionHook` 扩展点与按插件 ID 登记的 `PermissionRegistry`。
//!
//! 顶替语义与 `qexed_brand` / `qexed_chat` / `qexed_pvp` 一致：
//! - `qexed_permission` 以 `register_default("qexed.permission", ...)` 注册默认兜底，
//!   对应服务 `qexed.permission`；
//! - 第三方插件通过 `register` / `register_with_priority` / `install` 注册常规 hook
//!   即短路顶替（数值越大越优先，同优先级后注册优先）；
//! - 第三方禁用/卸载后，默认实现无需重启即自动恢复。

use std::sync::{Arc, OnceLock, RwLock};

use qexed_kernel::{KernelError, PluginContext, PluginId};

use crate::config::{DEFAULT_DENIED_MESSAGE, PermissionConfig, PermissionConfigHandle};
use crate::engine::{PermissionDecision, PermissionMode, PermissionRequest, check_request};
use crate::levels::{UNKNOWN_COMMAND_LEVEL, command_root, default_command_levels};
use crate::store::{MemoryPermissionStore, PermissionStore};

/// 权限判定扩展点；第三方插件实现本 trait 即可完全接管命令/节点门控。
pub trait PermissionHook: Send + Sync + 'static {
    /// 检查一次玩家权限请求。
    fn check(&self, request: &PermissionRequest) -> PermissionDecision;

    /// 控制台命令始终放行（与 v4 `check_console` 一致），第三方可覆写。
    fn check_console(&self, _command: &str) -> bool {
        true
    }

    /// 当前生效模式（供诊断与第三方组合使用）。
    fn mode(&self) -> PermissionMode {
        PermissionMode::Vanilla
    }

    /// 当前拒绝文案模板。
    fn denied_message(&self) -> String {
        DEFAULT_DENIED_MESSAGE.to_string()
    }

    /// 查询命令所需 OP level（默认按 Wiki 表）。
    fn required_op_level(&self, command: &str) -> u8 {
        command_root(command).map_or(UNKNOWN_COMMAND_LEVEL, |root| {
            default_command_levels()
                .get(&root)
                .copied()
                .unwrap_or(UNKNOWN_COMMAND_LEVEL)
        })
    }

    /// 当前使用的数据存储后端（可选，供第三方复用）。
    fn store(&self) -> Option<Arc<dyn PermissionStore>> {
        None
    }
}

/// 默认兜底 `PermissionHook`：由核心 `PluginConfigRead` 热更新共享配置句柄，
/// 由 [`PermissionStore`] 提供 OP level 与玩家覆盖记录。
#[derive(Clone)]
pub struct DefaultPermissionHook {
    config: PermissionConfigHandle,
    store: Arc<dyn PermissionStore>,
}

impl std::fmt::Debug for DefaultPermissionHook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DefaultPermissionHook")
            .field("mode", &self.mode())
            .field("backend", &self.store.backend_name())
            .finish_non_exhaustive()
    }
}

impl DefaultPermissionHook {
    /// 构造默认 hook。
    #[must_use]
    pub fn new(config: PermissionConfigHandle, store: Arc<dyn PermissionStore>) -> Self {
        Self { config, store }
    }

    /// 当前配置快照。
    #[must_use]
    pub fn config_snapshot(&self) -> PermissionConfig {
        self.config
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .clone()
    }

    /// 当前存储后端。
    #[must_use]
    pub fn store(&self) -> Arc<dyn PermissionStore> {
        self.store.clone()
    }
}

impl PermissionHook for DefaultPermissionHook {
    fn check(&self, request: &PermissionRequest) -> PermissionDecision {
        let config = self.config_snapshot();
        check_request(&config, self.store.as_ref(), request)
    }

    fn mode(&self) -> PermissionMode {
        let config = self.config_snapshot();
        if config.is_fine_grained() {
            PermissionMode::FineGrained
        } else {
            PermissionMode::Vanilla
        }
    }

    fn denied_message(&self) -> String {
        self.config_snapshot().denied_message
    }

    fn required_op_level(&self, command: &str) -> u8 {
        let config = self.config_snapshot();
        command_root(command).map_or(UNKNOWN_COMMAND_LEVEL, |root| {
            config.required_op_level(&root)
        })
    }

    fn store(&self) -> Option<Arc<dyn PermissionStore>> {
        Some(self.store.clone())
    }
}

#[derive(Default)]
struct Inner {
    default: Option<(PluginId, Arc<dyn PermissionHook>)>,
    overrides: Vec<(PluginId, i32, Arc<dyn PermissionHook>)>,
}

/// 按插件 ID 管理 `PermissionHook` 的共享注册表（`Clone` 共享内部表）。
#[derive(Clone, Default)]
pub struct PermissionRegistry {
    inner: Arc<RwLock<Inner>>,
}

impl PermissionRegistry {
    /// 注册默认/兜底 hook（仅当无常规 hook 时生效；同插件重复注册即替换）。
    pub fn register_default(&self, plugin: impl Into<PluginId>, hook: Arc<dyn PermissionHook>) {
        let mut guard = self.write();
        guard.default = Some((plugin.into(), hook));
    }

    /// 注册常规 hook（默认优先级 0），注册后即顶替兜底实现。
    pub fn register(&self, plugin: impl Into<PluginId>, hook: Arc<dyn PermissionHook>) {
        self.register_with_priority(plugin, 0, hook);
    }

    /// 注册带优先级的常规 hook（数值越大越优先；同优先级后注册优先）。
    pub fn register_with_priority(
        &self,
        plugin: impl Into<PluginId>,
        priority: i32,
        hook: Arc<dyn PermissionHook>,
    ) {
        let plugin = plugin.into();
        let mut guard = self.write();
        guard.overrides.retain(|(id, _, _)| id != &plugin);
        guard.overrides.push((plugin, priority, hook));
    }

    /// 在插件 `on_register` 中安装自身 `PermissionHook`，并自动登记 `on_cleanup` 回滚。
    pub fn install(
        ctx: &mut PluginContext,
        hook: Arc<dyn PermissionHook>,
    ) -> Result<(), KernelError> {
        let registry = match ctx.require::<PermissionRegistry>() {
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
        let default_removed =
            usize::from(guard.default.as_ref().is_some_and(|(id, _)| id == plugin));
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

    /// 当前生效的唯一 `PermissionHook`（常规最高优先级 → 默认兜底 → 内核级原版兜底）。
    #[must_use]
    pub fn active(&self) -> Arc<dyn PermissionHook> {
        static FALLBACK: OnceLock<Arc<dyn PermissionHook>> = OnceLock::new();
        let guard = self.read();
        if let Some(hook) = select_override(&guard.overrides) {
            return hook;
        }
        if let Some((_, hook)) = guard.default.as_ref() {
            return hook.clone();
        }
        drop(guard);
        FALLBACK
            .get_or_init(|| {
                Arc::new(DefaultPermissionHook::new(
                    Arc::new(RwLock::new(PermissionConfig::default())),
                    Arc::new(MemoryPermissionStore::new()),
                ))
            })
            .clone()
    }

    /// 当前生效 hook 的插件 ID（`None` 表示内核级原版兜底）。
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

    /// 当前生效 hook 的模式。
    #[must_use]
    pub fn active_mode(&self) -> PermissionMode {
        self.active().mode()
    }

    /// 当前生效 hook 的拒绝文案。
    #[must_use]
    pub fn denied_message(&self) -> String {
        self.active().denied_message()
    }

    /// 当前生效 hook 的命令所需 OP level。
    #[must_use]
    pub fn required_op_level(&self, command: &str) -> u8 {
        self.active().required_op_level(command)
    }

    /// 便捷转发：检查玩家权限请求。
    #[must_use]
    pub fn check(&self, request: &PermissionRequest) -> PermissionDecision {
        self.active().check(request)
    }

    /// 便捷转发：检查控制台命令。
    #[must_use]
    pub fn check_console(&self, command: &str) -> bool {
        self.active().check_console(command)
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, Inner> {
        self.inner.read().unwrap_or_else(|err| err.into_inner())
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, Inner> {
        self.inner.write().unwrap_or_else(|err| err.into_inner())
    }
}

fn select_override(
    overrides: &[(PluginId, i32, Arc<dyn PermissionHook>)],
) -> Option<Arc<dyn PermissionHook>> {
    let mut best: Option<&(PluginId, i32, Arc<dyn PermissionHook>)> = None;
    for entry in overrides {
        if best.is_none_or(|current| entry.1 >= current.1) {
            best = Some(entry);
        }
    }
    best.map(|(_, _, hook)| hook.clone())
}

fn select_provider(overrides: &[(PluginId, i32, Arc<dyn PermissionHook>)]) -> Option<PluginId> {
    let mut best: Option<&(PluginId, i32, Arc<dyn PermissionHook>)> = None;
    for entry in overrides {
        if best.is_none_or(|current| entry.1 >= current.1) {
            best = Some(entry);
        }
    }
    best.map(|(id, _, _)| id.clone())
}
