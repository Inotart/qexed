//! 静态内建成就插件 `qexed_advancement`（MIT，`id = "qexed.advancement"`, `runtime = "static"`）。
//!
//! `Plugin::on_register`：
//! - 以默认/最低优先级注册 [`ConfiguredVanillaProvider`]（1919 条编译期原版静态表）；
//! - 通过 `ctx.provide` 暴露 [`AdvancementRegistry`] 与 [`AdvancementEngine`]；
//! - 订阅核心 `PluginConfigRead` 定向 JSON 热更新，并挂接 `ctx.on_cleanup` 取消订阅与回滚；
//! - 进度持久化由可注入 [`AdvancementStore`] 提供（缺省内存），不直接写任意文件；
//! - 第三方注册常规 provider / 自定义成就 / 覆盖即顶替或叠加，卸载后自动恢复默认。

use std::sync::{Arc, RwLock};

use qexed_kernel::{KernelError, Plugin, PluginContext, PluginId, PluginManifest};

use crate::advancement::{AdvancementEngine, AdvancementStore};
use crate::config::{
    AdvancementConfig, AdvancementConfigHandle, CONFIG_NAME, publish_config_save, subscribe_config_read,
};
use crate::registration::{AdvancementProvider, AdvancementRegistry};
use crate::triggers::TagLookup;

/// 默认内建成就插件（MIT）。
pub struct QexedAdvancementPlugin {
    initial_config: Option<AdvancementConfig>,
    config: AdvancementConfigHandle,
    store: Option<Arc<dyn AdvancementStore>>,
    tags: Option<Arc<dyn TagLookup>>,
}

impl Default for QexedAdvancementPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl QexedAdvancementPlugin {
    /// 插件 id（与 [`crate::PLUGIN_ID`] / `plugin.toml` 一致）。
    pub const ID: &'static str = crate::PLUGIN_ID;

    #[must_use]
    pub fn new() -> Self {
        Self {
            initial_config: None,
            config: Arc::new(RwLock::new(AdvancementConfig::default())),
            store: None,
            tags: None,
        }
    }

    #[must_use]
    pub fn with_config(config: AdvancementConfig) -> Self {
        let shared = Arc::new(RwLock::new(config.clone()));
        Self {
            initial_config: Some(config),
            config: shared,
            store: None,
            tags: None,
        }
    }

    /// 注入宿主持久化后端。
    #[must_use]
    pub fn with_store(mut self, store: Arc<dyn AdvancementStore>) -> Self {
        self.store = Some(store);
        self
    }

    /// 注入标签查询后端（用于 `#tag` 条件求值）。
    #[must_use]
    pub fn with_tag_lookup(mut self, tags: Arc<dyn TagLookup>) -> Self {
        self.tags = Some(tags);
        self
    }

    /// 共享运行时配置句柄。
    #[must_use]
    pub fn config_handle(&self) -> AdvancementConfigHandle {
        self.config.clone()
    }

    /// 内嵌清单（来自本 crate 的 `plugin.toml`）。
    #[must_use]
    pub fn manifest() -> PluginManifest {
        PluginManifest::parse_toml(include_str!("../plugin.toml"))
            .expect("embedded qexed_advancement manifest is valid")
    }
}

/// 由运行时配置决定默认原版静态表是否启用的 provider。
#[derive(Clone)]
pub struct ConfiguredVanillaProvider {
    config: AdvancementConfigHandle,
}

impl ConfiguredVanillaProvider {
    #[must_use]
    pub fn new(config: AdvancementConfigHandle) -> Self {
        Self { config }
    }
}

impl AdvancementProvider for ConfiguredVanillaProvider {
    fn id(&self) -> &str {
        crate::PLUGIN_ID
    }

    fn advancements(&self) -> Vec<crate::model::Advancement> {
        let cfg = self.config.read().unwrap_or_else(|e| e.into_inner());
        if cfg.enabled && cfg.vanilla_enabled {
            crate::static_table::vanilla_advancements().into_values().collect()
        } else {
            Vec::new()
        }
    }
}

impl Plugin for QexedAdvancementPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let registry = match ctx.require::<AdvancementRegistry>() {
            Ok(existing) => (*existing).clone(),
            Err(_) => {
                let created = Arc::new(AdvancementRegistry::default());
                ctx.provide(created.clone())?;
                (*created).clone()
            }
        };

        let initial = self.initial_config.clone().unwrap_or_else(|| {
            ctx.cached_config(CONFIG_NAME)
                .flatten()
                .and_then(|json| match AdvancementConfig::from_core_json(&json) {
                    Ok(config) => Some(config),
                    Err(err) => {
                        log::warn!(target: "qexed_advancement", "{err}; using vanilla default");
                        None
                    }
                })
                .unwrap_or_default()
        });
        *self.config.write().unwrap_or_else(|e| e.into_inner()) = initial;
        if self.initial_config.is_none() {
            ctx.request_config_read(CONFIG_NAME);
        }

        let sub = subscribe_config_read(ctx.events(), ctx.id().as_str(), self.config.clone());
        let cleanup_events = ctx.events().clone();
        ctx.on_cleanup(move || {
            cleanup_events.unsubscribe(sub);
        });

        let provider: Arc<dyn AdvancementProvider> =
            Arc::new(ConfiguredVanillaProvider::new(self.config.clone()));
        let id = ctx.id().clone();
        registry.register_default(id.clone(), provider);

        let mut engine = AdvancementEngine::new(registry.clone());
        if let Some(store) = self.store.clone() {
            engine = engine.with_store(store);
        }
        if let Some(tags) = self.tags.clone() {
            engine = engine.with_tag_lookup(tags);
        }
        let engine = Arc::new(engine);
        ctx.provide(engine)?;

        let cleanup = registry;
        let cleanup_id = id;
        ctx.on_cleanup(move || {
            cleanup.remove_plugin(&cleanup_id);
        });
        Ok(())
    }
}

/// 便捷入口：发布当前配置保存事件。
pub fn save_config(events: &qexed_kernel::EventBus, plugin_id: &str, config: &AdvancementConfig) {
    publish_config_save(events, plugin_id, config);
}

/// 便捷入口：按插件 ID 查询注册表中的默认 provider 是否仍生效。
#[must_use]
pub fn is_default_active(registry: &AdvancementRegistry) -> bool {
    registry.active_provider().as_ref().map(PluginId::as_str) == Some(crate::PLUGIN_ID)
        && !registry.is_overridden()
}
