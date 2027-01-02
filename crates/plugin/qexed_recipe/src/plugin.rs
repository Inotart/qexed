//! 静态内建配方插件 `qexed_recipe`（MIT，`id = "qexed.recipe"`）。
//!
//! `on_register` 中：
//! - 经 `ctx.provide` 发布 [`RecipeRegistry`] 与 `Arc<dyn RecipeProvider>` 到内核服务表；
//! - 绑定进程级服务桥供 `PlayWorld` / `crafting.rs` / `furnace.rs` 查询；
//! - 订阅核心 `PluginConfigRead` 热更新配置；
//! - 挂接 `ctx.on_cleanup` 回滚配置订阅、静态层绑定及归属声明。
//!
//! 第三方插件通过 [`register_recipe`] / [`register_recipe_with_priority`] /
//! [`register_json_for_context`] 按 `plugin_id` 与 `priority` 顶替同 ID 配方；
//! 禁用/卸载后自动回滚到下层（其他插件 → JSON → 编译期静态原版）。

use std::sync::Arc;

use qexed_kernel::{KernelError, Plugin, PluginContext, PluginManifest};

use crate::config::{ConfigHandle, RecipeConfig, subscribe_config_read};
use crate::model::Recipe;
use crate::registry::{RecipeProvider, RecipeRegistry};

/// 默认内建配方插件（MIT）。
pub struct QexedRecipePlugin {
    initial_config: Option<RecipeConfig>,
    config: ConfigHandle,
}

impl Default for QexedRecipePlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl QexedRecipePlugin {
    pub const ID: &'static str = crate::PLUGIN_ID;

    #[must_use]
    pub fn new() -> Self {
        Self {
            initial_config: None,
            config: Arc::new(std::sync::RwLock::new(RecipeConfig::default())),
        }
    }

    #[must_use]
    pub fn with_config(config: RecipeConfig) -> Self {
        Self {
            initial_config: Some(config.clone()),
            config: Arc::new(std::sync::RwLock::new(config)),
        }
    }

    #[must_use]
    pub fn config_handle(&self) -> ConfigHandle {
        self.config.clone()
    }

    #[must_use]
    pub fn manifest() -> PluginManifest {
        PluginManifest::parse_toml(include_str!("../plugin.toml"))
            .expect("embedded qexed_recipe manifest is valid")
    }

    #[must_use]
    pub fn registry_from_context(ctx: &PluginContext) -> Option<RecipeRegistry> {
        ctx.require::<RecipeRegistry>().ok().map(|arc| (*arc).clone())
    }
}

/// 从 `PluginContext` 取用或创建并发布 [`RecipeRegistry`]。
fn ensure_registry(ctx: &mut PluginContext, config: ConfigHandle) -> Result<RecipeRegistry, KernelError> {
    match ctx.require::<RecipeRegistry>() {
        Ok(existing) => Ok((*existing).clone()),
        Err(_) => {
            let created = Arc::new(RecipeRegistry::with_config(config));
            ctx.provide(created.clone())?;
            let provider: Arc<dyn RecipeProvider> = created.clone();
            ctx.provide(provider)?;
            Ok((*created).clone())
        }
    }
}

/// 第三方插件在 `on_register` 中注册/覆盖配方（默认优先级 0），并自动挂接 `on_cleanup` 回滚。
pub fn register_recipe(ctx: &mut PluginContext, recipe: Recipe) -> Result<(), KernelError> {
    register_recipe_with_priority(ctx, 0, recipe)
}

/// 第三方插件按优先级注册/覆盖配方（数值越大越优先；同优先级后注册优先），
/// 并自动挂接 `on_cleanup` 回滚本插件声明。
pub fn register_recipe_with_priority(
    ctx: &mut PluginContext,
    priority: i32,
    recipe: Recipe,
) -> Result<(), KernelError> {
    let plugin_id = ctx.id().as_str().to_string();
    let registry = ensure_registry(ctx, ConfigHandle::default())?;
    let id = recipe.id.clone();
    registry
        .register_with_priority(plugin_id.clone(), priority, recipe)
        .map_err(|err| KernelError::Plugin(err.to_string()))?;
    registry.bind();
    ctx.on_cleanup(move || {
        registry.remove_plugin_recipe(&plugin_id, &id);
    });
    Ok(())
}

/// 第三方插件经 JSON 注册/覆盖配方，并自动挂接 `on_cleanup` 回滚。
pub fn register_json_for_context(ctx: &mut PluginContext, json: &str) -> Result<usize, KernelError> {
    let plugin_id = ctx.id().as_str().to_string();
    let registry = ensure_registry(ctx, ConfigHandle::default())?;
    let count = registry
        .register_json_for_plugin(Some(plugin_id.clone()), json)
        .map_err(|err| KernelError::Plugin(err.to_string()))?;
    registry.bind();
    ctx.on_cleanup(move || {
        registry.remove_plugin(&plugin_id);
    });
    Ok(count)
}

impl Plugin for QexedRecipePlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        if let Some(config) = self.initial_config.clone() {
            *self.config.write().unwrap_or_else(|err| err.into_inner()) = config;
        }
        let registry = ensure_registry(ctx, self.config.clone())?;
        registry.bind();

        let sub = subscribe_config_read(ctx.events(), ctx.id().as_str(), self.config.clone());
        let cleanup_events = ctx.events().clone();
        ctx.on_cleanup(move || {
            cleanup_events.unsubscribe(sub);
        });

        let cleanup = registry;
        ctx.on_cleanup(move || {
            cleanup.remove_plugin(crate::PLUGIN_ID);
            cleanup.unbind();
        });
        Ok(())
    }
}
