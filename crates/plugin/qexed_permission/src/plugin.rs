//! 静态内建权限插件 `qexed_permission`（MIT，`id = "qexed.permission"`）。
//!
//! 在 `Plugin::on_register` 中：
//! - 通过 `ctx.provide` 提供 [`PermissionRegistry`]（若已有则复用），
//!   并以 `register_default` 注册 [`DefaultPermissionHook`] 作为兜底；
//! - 订阅核心 [`qexed_kernel::PluginConfigRead`] 定向推送的规范化 JSON，热更新共享配置句柄，
//!   并挂接 `ctx.on_cleanup` 取消订阅；
//! - 若服务表中检测到 `qexed.database` 服务，构造 [`HybridPermissionStore`] 桥接数据库；
//!   否则使用 [`MemoryPermissionStore`]，无数据库插件时独立工作；
//! - 第三方插件注册常规 [`PermissionHook`] 即短路顶替，卸载/禁用后默认实现自动恢复。

use std::sync::{Arc, RwLock};

use qexed_kernel::{KernelError, Plugin, PluginContext, PluginId, PluginManifest};

use crate::config::{CONFIG_NAME, PermissionConfig, PermissionConfigHandle, subscribe_config_read};
use crate::database::{HybridPermissionStore, detect_database_bridge};
use crate::hook::{DefaultPermissionHook, PermissionHook, PermissionRegistry};
use crate::store::PermissionStore;

/// 默认内建权限插件（MIT）。
pub struct QexedPermissionPlugin {
    /// `None` 表示使用核心 `PluginConfigRead` / 缓存，缺失则保持原版语义。
    initial_config: Option<PermissionConfig>,
    /// 与默认 hook 共享的运行时配置句柄。
    config: PermissionConfigHandle,
    /// 宿主可注入真实 `ops.json` 存储；缺省使用内存 + 可选 `qexed.database` 桥接。
    store: Option<Arc<dyn PermissionStore>>,
}

impl Default for QexedPermissionPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl QexedPermissionPlugin {
    /// 插件 id（与 [`crate::PLUGIN_ID`] / `plugin.toml` 一致）。
    pub const ID: &'static str = crate::PLUGIN_ID;

    /// 使用默认配置创建插件；启用后响应核心配置事件。
    #[must_use]
    pub fn new() -> Self {
        Self {
            initial_config: None,
            config: Arc::new(RwLock::new(PermissionConfig::default())),
            store: None,
        }
    }

    /// 使用显式配置创建插件（仍会响应后续核心配置事件）。
    #[must_use]
    pub fn with_config(config: PermissionConfig) -> Self {
        let shared = Arc::new(RwLock::new(config.clone()));
        Self {
            initial_config: Some(config),
            config: shared,
            store: None,
        }
    }

    /// 注入宿主提供的 [`PermissionStore`]（例如 `ops.json` 文件后端）。
    #[must_use]
    pub fn with_store(mut self, store: Arc<dyn PermissionStore>) -> Self {
        self.store = Some(store);
        self
    }

    /// 共享运行时配置句柄。
    #[must_use]
    pub fn config_handle(&self) -> PermissionConfigHandle {
        self.config.clone()
    }

    /// 内嵌清单（来自本 crate 的 `plugin.toml`）。
    #[must_use]
    pub fn manifest() -> PluginManifest {
        PluginManifest::parse_toml(include_str!("../plugin.toml"))
            .expect("embedded qexed_permission manifest is valid")
    }
}

impl Plugin for QexedPermissionPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let registry = match ctx.require::<PermissionRegistry>() {
            Ok(existing) => (*existing).clone(),
            Err(_) => {
                let created = Arc::new(PermissionRegistry::default());
                ctx.provide(created.clone())?;
                (*created).clone()
            }
        };

        let initial = self.initial_config.clone().unwrap_or_else(|| {
            ctx.cached_config(CONFIG_NAME)
                .flatten()
                .and_then(|json| match PermissionConfig::from_core_json(&json) {
                    Ok(config) => Some(config),
                    Err(err) => {
                        log::warn!(target: "qexed_permission", "{err}; using vanilla default");
                        None
                    }
                })
                .unwrap_or_default()
        });
        *self.config.write().unwrap_or_else(|err| err.into_inner()) = initial;
        if self.initial_config.is_none() {
            ctx.request_config_read(CONFIG_NAME);
        }

        let sub = subscribe_config_read(ctx.events(), ctx.id().as_str(), self.config.clone());
        let cleanup_events = ctx.events().clone();
        ctx.on_cleanup(move || {
            cleanup_events.unsubscribe(sub);
        });

        let store: Arc<dyn PermissionStore> = self.store.clone().unwrap_or_else(|| {
            Arc::new(HybridPermissionStore::new(
                self.config.clone(),
                detect_database_bridge(ctx.services()),
            ))
        });
        let default_hook: Arc<dyn PermissionHook> =
            Arc::new(DefaultPermissionHook::new(self.config.clone(), store));
        let id = PluginId::new(crate::PLUGIN_ID);
        registry.register_default(id.clone(), default_hook);

        let cleanup = registry;
        ctx.on_cleanup(move || {
            cleanup.remove_plugin(&id);
        });
        Ok(())
    }
}
