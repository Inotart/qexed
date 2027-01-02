//! `QexedFurnacePlugin`：默认内建熔炼插件（`id = "qexed.smelting"`, `runtime = "static"`）。

use std::sync::Arc;

use qexed_kernel::{KernelError, Plugin, PluginContext, PluginManifest};
use qexed_play_world::furnace::{DEFAULT_SMELTING_PRIORITY, SmeltingProvider, SmeltingRegistry};

use crate::provider::DefaultSmeltingProvider;

/// 默认内建熔炼插件（MIT）。
///
/// `on_register` 经核心 `ctx.provide` 发布 [`SmeltingRegistry`] 与默认
/// [`dyn SmeltingProvider`]，并以兜底优先级把 [`DefaultSmeltingProvider`]
/// 注册进生效注册表；`on_cleanup` 注销本插件的条目，使无第三方覆盖时
/// `PlayWorld` 自动恢复原有 26.4.1 默认行为。
pub struct QexedFurnacePlugin {
    priority: i32,
}

impl Default for QexedFurnacePlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl QexedFurnacePlugin {
    /// 插件 id（与 `plugin.toml` 一致）。
    pub const ID: &'static str = crate::PLUGIN_ID;

    /// 以默认兜底优先级创建插件。
    #[must_use]
    pub fn new() -> Self {
        Self::with_priority(DEFAULT_SMELTING_PRIORITY)
    }

    /// 以指定注册优先级创建插件（嵌入式宿主/测试使用）。
    #[must_use]
    pub fn with_priority(priority: i32) -> Self {
        Self { priority }
    }

    /// 本插件注册条目使用的优先级。
    #[must_use]
    pub fn priority(&self) -> i32 {
        self.priority
    }

    /// 内嵌清单（来自本 crate 的 `plugin.toml`）。
    #[must_use]
    pub fn manifest() -> PluginManifest {
        PluginManifest::parse_toml(include_str!("../plugin.toml"))
            .expect("embedded qexed_furnace manifest is valid")
    }
}

impl Plugin for QexedFurnacePlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let registry = SmeltingRegistry::global();
        let provider: Arc<dyn SmeltingProvider> = Arc::new(DefaultSmeltingProvider::new());

        // 核心服务注册表提供可消费的注册表与默认 provider 服务；
        // 第三方顶替走 `SmeltingRegistry::register`（按 plugin_id + priority 仲裁）。
        ctx.provide::<SmeltingRegistry>(Arc::new(registry.clone()))?;
        ctx.provide::<dyn SmeltingProvider>(provider.clone())?;
        registry.register(crate::PLUGIN_ID, self.priority, provider);

        ctx.on_cleanup(move || {
            registry.unregister(crate::PLUGIN_ID);
        });
        Ok(())
    }
}
