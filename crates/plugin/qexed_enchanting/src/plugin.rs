//! 静态内建附魔插件 `qexed_enchanting`（MIT，`id = "qexed.enchanting"`）。
//!
//! `on_register` 中：
//! - 通过 `ctx.provide` 在内核服务表发布 [`EnchantingRegistry`]（若已有则复用），
//!   并同步绑定到 `qexed_play_world::enchanting` 的服务桥供 `PlayWorld` 查询；
//! - 以 `register_default` 注册 [`BuiltinEnchantingProvider`] 作为 26.4.1 兜底实现；
//! - 订阅核心 `PluginConfigRead` 更新共享配置句柄；
//! - 挂接 `ctx.on_cleanup` 回滚配置订阅、默认注册与服务桥绑定。
//!
//! 第三方插件通过 [`register_provider`] / [`register_provider_with_priority`]
//! 按 `plugin_id` 与 `priority` 注册顶替；禁用/卸载后默认实现自动恢复。

use std::sync::{Arc, RwLock};

use qexed_kernel::{KernelError, Plugin, PluginContext, PluginManifest};
use qexed_play_world::enchanting::EnchantingProvider;
use qexed_play_world::enchanting::EnchantingRegistry;

use crate::config::{ConfigHandle, EnchantingConfig, subscribe_config_read};
use crate::provider::BuiltinEnchantingProvider;

/// 默认内建附魔插件（MIT）。
pub struct QexedEnchantingPlugin {
    initial_config: Option<EnchantingConfig>,
    config: ConfigHandle,
}

impl Default for QexedEnchantingPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl QexedEnchantingPlugin {
    /// 插件 id（与 [`crate::PLUGIN_ID`] / `plugin.toml` 一致）。
    pub const ID: &'static str = crate::PLUGIN_ID;

    /// 使用默认配置创建插件；启用后由核心 `PluginConfigRead` 事件更新。
    #[must_use]
    pub fn new() -> Self {
        Self {
            initial_config: None,
            config: Arc::new(RwLock::new(EnchantingConfig::default())),
        }
    }

    /// 使用显式配置创建插件（仍会响应后续核心配置事件）。
    #[must_use]
    pub fn with_config(config: EnchantingConfig) -> Self {
        Self {
            initial_config: Some(config.clone()),
            config: Arc::new(RwLock::new(config)),
        }
    }

    /// 共享运行时配置句柄。
    #[must_use]
    pub fn config_handle(&self) -> ConfigHandle {
        self.config.clone()
    }

    /// 内嵌清单（来自本 crate 的 `plugin.toml`）。
    #[must_use]
    pub fn manifest() -> PluginManifest {
        PluginManifest::parse_toml(include_str!("../plugin.toml"))
            .expect("embedded qexed_enchanting manifest is valid")
    }

    /// 从内核服务表获取附魔提供者注册表（未注册时返回 `None`）。
    #[must_use]
    pub fn registry_from_context(ctx: &PluginContext) -> Option<EnchantingRegistry> {
        ctx.require::<EnchantingRegistry>()
            .ok()
            .map(|r| (*r).clone())
    }
}

/// 供任意插件从内核服务表获取或创建 [`EnchantingRegistry`] 并发布到服务表。
fn ensure_registry(ctx: &mut PluginContext) -> Result<EnchantingRegistry, KernelError> {
    match ctx.require::<EnchantingRegistry>() {
        Ok(existing) => Ok((*existing).clone()),
        Err(_) => {
            let created = Arc::new(EnchantingRegistry::default());
            ctx.provide(created.clone())?;
            Ok((*created).clone())
        }
    }
}

/// 第三方插件在 `on_register` 中注册附魔提供者（默认优先级 0），
/// 并自动挂接 `on_cleanup` 卸载恢复；注册后即短路顶替内置默认实现。
pub fn register_provider(
    ctx: &mut PluginContext,
    provider: Arc<dyn EnchantingProvider>,
) -> Result<(), KernelError> {
    register_provider_with_priority(ctx, 0, provider)
}

/// 第三方插件按优先级注册附魔提供者（数值越大越优先；同优先级后注册优先），
/// 并自动挂接 `on_cleanup` 卸载恢复。
pub fn register_provider_with_priority(
    ctx: &mut PluginContext,
    priority: i32,
    provider: Arc<dyn EnchantingProvider>,
) -> Result<(), KernelError> {
    let registry = ensure_registry(ctx)?;
    let plugin = ctx.id().as_str().to_string();
    registry.register_with_priority(plugin.clone(), priority, provider);
    registry.bind();
    ctx.on_cleanup(move || {
        registry.unregister(&plugin);
    });
    Ok(())
}

impl Plugin for QexedEnchantingPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let registry = ensure_registry(ctx)?;
        registry.bind();

        if let Some(config) = self.initial_config.clone() {
            *self.config.write().unwrap_or_else(|err| err.into_inner()) = config;
        }

        let sub = subscribe_config_read(ctx.events(), ctx.id().as_str(), self.config.clone());
        let cleanup_events = ctx.events().clone();
        ctx.on_cleanup(move || {
            cleanup_events.unsubscribe(sub);
        });

        let default_provider: Arc<dyn EnchantingProvider> =
            Arc::new(BuiltinEnchantingProvider::new(self.config.clone()));
        registry.register_default(crate::PLUGIN_ID, default_provider);

        let cleanup = registry;
        let cleanup_id = crate::PLUGIN_ID.to_string();
        ctx.on_cleanup(move || {
            cleanup.remove_plugin(&cleanup_id);
            if !cleanup.is_overridden() {
                cleanup.unbind();
            }
        });
        Ok(())
    }
}
