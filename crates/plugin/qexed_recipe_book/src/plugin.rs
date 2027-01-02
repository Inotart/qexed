//! 静态内建配方之书插件 `qexed_recipe_book`（MIT，`id = "qexed.recipe.book"`）。
//!
//! `on_register` 中：
//! - 取可选的 `Arc<dyn qexed_recipe::RecipeProvider>`（缺失时安全降级为空书 + `log::warn!`）；
//! - 通过 `ctx.provide` 发布 [`RecipeBookRegistry`] 与 [`dyn RecipeBookService`](crate::book::RecipeBookService)，
//!   并以默认优先级注册 [`BuiltinRecipeBookService`]；
//! - 订阅核心 `PluginConfigRead` 与 [`RecipesChanged`] 冷事件；
//! - 挂接 `ctx.on_cleanup` 回滚默认实现与服务桥绑定。
//!
//! 第三方插件通过 [`register_service_with_priority`] 按优先级顶替；禁用/卸载后内置实现自动恢复。

use std::sync::{Arc, RwLock};

use qexed_kernel::{EventPriority, KernelError, Plugin, PluginContext, PluginManifest};
use qexed_recipe::{RecipeProvider, RecipeRegistry};

use crate::book::RecipeBookService;
use crate::config::{CONFIG_NAME, ConfigHandle, RecipeBookConfig, apply_config_event};
use crate::service::{
    BuiltinRecipeBookService, DelegatingBookService, RecipeBookRegistry, RecipesChanged,
};

/// 默认内建配方之书插件（MIT）。
pub struct QexedRecipeBookPlugin {
    initial_config: Option<RecipeBookConfig>,
    config: ConfigHandle,
}

impl Default for QexedRecipeBookPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl QexedRecipeBookPlugin {
    /// 插件 id（与 `plugin.toml` 一致）。
    pub const ID: &'static str = crate::PLUGIN_ID;

    #[must_use]
    pub fn new() -> Self {
        Self {
            initial_config: None,
            config: Arc::new(RwLock::new(RecipeBookConfig::default())),
        }
    }

    #[must_use]
    pub fn with_config(config: RecipeBookConfig) -> Self {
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
            .expect("embedded qexed_recipe_book manifest is valid")
    }

    /// 从内核服务表取配方之书注册表。
    #[must_use]
    pub fn registry_from_context(ctx: &PluginContext) -> Option<RecipeBookRegistry> {
        ctx.require::<RecipeBookRegistry>()
            .ok()
            .map(|arc| (*arc).clone())
    }
}

/// 解析可选的 `RecipeProvider` 服务；优先 `dyn RecipeProvider`，兼容 `RecipeRegistry`。
#[must_use]
pub fn provider_from_context(ctx: &PluginContext) -> Option<Arc<dyn RecipeProvider>> {
    if let Ok(provider) = ctx.require::<dyn RecipeProvider>() {
        return Some(provider);
    }
    if let Ok(registry) = ctx.require::<RecipeRegistry>() {
        return Some(registry as Arc<dyn RecipeProvider>);
    }
    log::warn!(
        target: "qexed_recipe_book",
        "qexed:recipe_provider service is absent; recipe book degrades to an empty valid 26.4.1 book"
    );
    None
}

impl Plugin for QexedRecipeBookPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        if let Some(config) = self.initial_config.clone() {
            *self.config.write().unwrap_or_else(|err| err.into_inner()) = config;
        }
        ctx.subscribe_config_read({
            let config = self.config.clone();
            move |event| {
                apply_config_event(&config, event);
            }
        });
        ctx.request_config_read(CONFIG_NAME);

        let provider = provider_from_context(ctx);
        let builtin = Arc::new(BuiltinRecipeBookService::new(provider, self.config.clone()));
        let registry = match ctx.require::<RecipeBookRegistry>() {
            Ok(existing) => (*existing).clone(),
            Err(_) => {
                let created = Arc::new(RecipeBookRegistry::new());
                ctx.provide(created.clone())?;
                (*created).clone()
            }
        };
        if !ctx.services().contains::<dyn RecipeBookService>() {
            ctx.provide::<dyn RecipeBookService>(Arc::new(DelegatingBookService))?;
        }
        registry.register_default(crate::PLUGIN_ID, builtin.clone());
        registry.bind();

        // 订阅配方变更：主会话/第三方注册或覆盖配方后发布 `RecipesChanged`，
        // 重新枚举并缓存 replace=true 的 recipe_book_add 帧供主会话下发。
        ctx.subscribe_cold::<RecipesChanged, _>(EventPriority::Normal, {
            let config = self.config.clone();
            let builtin = builtin.clone();
            let registry = registry.clone();
            move |_event| {
                let config = config.read().unwrap_or_else(|err| err.into_inner()).clone();
                let frames = builtin.refresh_recipes(&config);
                registry.push_pending_frames(frames);
            }
        });

        ctx.on_cleanup(move || {
            registry.unregister(crate::PLUGIN_ID);
            registry.unbind();
        });
        Ok(())
    }
}
