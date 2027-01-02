//! 静态内建行为准则插件 `qexed_code_of_conduct`（MIT，`id = "qexed.code_of_conduct"`）。
//!
//! 在 `Plugin::on_register` 中：
//! - 订阅核心 [`qexed_kernel::PluginConfigRead`] 定向推送的规范化 JSON
//!   （`enable-code-of-conduct` 与核心读取 `<root>/codeofconduct/<lang>.txt` 后的内容表），
//!   本插件不直接读盘；
//! - 通过 [`qexed_configuration::ConfigurationHooks::on_client_information`] 与
//!   [`qexed_configuration::client_locales()`] 订阅获取客户端语言；
//! - 向 [`qexed_plugin::HookRegistry`] 注册 [`ConfigurationHooks`] 适配器，并把
//!   [`CodeOfConductRuntime`] 作为类型化服务暴露给宿主与第三方插件；
//! - `ctx.on_cleanup` 时注销自身钩子与语言订阅。

use std::sync::Arc;

use qexed_configuration::{
    ClientLocaleKey, ConfigurationHooks, client_locales,
};
use qexed_kernel::{KernelError, Plugin, PluginConfigRead, PluginContext, PluginManifest};
use qexed_language::LanguageService;
use qexed_plugin::HookRegistry;
use uuid::Uuid;

use crate::conduct::{
    AcceptedVersionStore, CodeOfConductProvider, EmptyCodeOfConductProvider,
    MemoryAcceptedVersionStore,
};
use crate::config::{CONFIG_NAME, ConductCoreConfig, SERVER_CONFIG_NAMES};
use crate::runtime::CodeOfConductRuntime;

/// 插件 id（与 `plugin.toml` 一致）。
pub const PLUGIN_ID: &str = "qexed.code_of_conduct";

/// 将核心 `on_client_information` 回调转发到准则运行时的 `ConfigurationHooks` 适配器。
#[derive(Debug, Clone)]
pub struct CodeOfConductConfigurationHooks {
    runtime: Arc<CodeOfConductRuntime>,
}

impl CodeOfConductConfigurationHooks {
    /// 用给定运行时构造适配器。
    #[must_use]
    pub fn new(runtime: Arc<CodeOfConductRuntime>) -> Self {
        Self { runtime }
    }
}

impl ConfigurationHooks for CodeOfConductConfigurationHooks {
    fn on_client_information(&self, locale: &str) {
        self.runtime.on_client_information(locale);
    }
}

/// 默认内建行为准则插件（MIT）。
pub struct QexedCodeOfConductPlugin {
    initial_config: Option<ConductCoreConfig>,
    provider: Arc<dyn CodeOfConductProvider>,
    store: Arc<dyn AcceptedVersionStore>,
    runtime: Arc<CodeOfConductRuntime>,
}

impl Default for QexedCodeOfConductPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl QexedCodeOfConductPlugin {
    /// 插件 id（与 [`PLUGIN_ID`] / `plugin.toml` 一致）。
    pub const ID: &'static str = PLUGIN_ID;

    /// 使用空提供方与内存版本存储创建插件（默认禁用，等待核心配置事件）。
    #[must_use]
    pub fn new() -> Self {
        Self::with_components(
            Arc::new(EmptyCodeOfConductProvider),
            Arc::new(MemoryAcceptedVersionStore::new()),
            None,
        )
    }

    /// 注入宿主内容提供方（核心/宿主按 `<lang>` 返回 `<root>/codeofconduct/<lang>.txt` 文本）。
    #[must_use]
    pub fn with_provider(provider: Arc<dyn CodeOfConductProvider>) -> Self {
        Self::with_components(provider, Arc::new(MemoryAcceptedVersionStore::new()), None)
    }

    /// 注入可持久化的已接受版本存储。
    #[must_use]
    pub fn with_store(store: Arc<dyn AcceptedVersionStore>) -> Self {
        Self::with_components(Arc::new(EmptyCodeOfConductProvider), store, None)
    }

    /// 使用显式初始配置创建插件（仍响应后续核心配置事件）。
    #[must_use]
    pub fn with_config(config: ConductCoreConfig) -> Self {
        Self::with_components(
            Arc::new(EmptyCodeOfConductProvider),
            Arc::new(MemoryAcceptedVersionStore::new()),
            Some(config),
        )
    }

    /// 同时注入内容提供方、版本存储与可选初始配置。
    #[must_use]
    pub fn with_components(
        provider: Arc<dyn CodeOfConductProvider>,
        store: Arc<dyn AcceptedVersionStore>,
        initial_config: Option<ConductCoreConfig>,
    ) -> Self {
        let runtime = Arc::new(CodeOfConductRuntime::new(provider.clone(), store.clone()));
        if let Some(config) = &initial_config {
            runtime.apply_core_config(config.clone());
        }
        Self {
            initial_config,
            provider,
            store,
            runtime,
        }
    }

    /// 准则运行时句柄（宿主接线与测试可直接使用）。
    #[must_use]
    pub fn runtime(&self) -> Arc<CodeOfConductRuntime> {
        self.runtime.clone()
    }

    /// 内容提供方句柄。
    #[must_use]
    pub fn provider(&self) -> Arc<dyn CodeOfConductProvider> {
        self.provider.clone()
    }

    /// 已接受版本存储句柄。
    #[must_use]
    pub fn accepted_store(&self) -> Arc<dyn AcceptedVersionStore> {
        self.store.clone()
    }

    /// 内嵌清单（来自本 crate 的 `plugin.toml`）。
    #[must_use]
    pub fn manifest() -> PluginManifest {
        PluginManifest::parse_toml(include_str!("../plugin.toml"))
            .expect("embedded qexed_code_of_conduct manifest is valid")
    }

    fn cached_core_config(ctx: &PluginContext) -> Option<ConductCoreConfig> {
        let mut names = vec![CONFIG_NAME];
        names.extend_from_slice(SERVER_CONFIG_NAMES);
        for name in names {
            if let Some(Some(json)) = ctx.cached_config(name)
                && let Ok(config) = ConductCoreConfig::from_core_json(&json)
            {
                return Some(config);
            }
        }
        None
    }
}

impl Plugin for QexedCodeOfConductPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let hooks: HookRegistry = (*ctx.require::<HookRegistry>()?).clone();
        let id = ctx.id().clone();
        // 可选语言服务：缺失或晚于本插件启用时回退既有英文提示文案。
        let _ = ctx.require::<dyn LanguageService>().ok();
        self.runtime.set_language_services(ctx.services().clone());

        if self.initial_config.is_none()
            && let Some(config) = Self::cached_core_config(ctx)
        {
            self.runtime.apply_core_config(config);
        }

        let runtime_for_config = self.runtime.clone();
        ctx.subscribe_config_read(move |event: &mut PluginConfigRead| {
            if event.plugin_id != PLUGIN_ID || !ConductCoreConfig::accepts_name(&event.name) {
                return;
            }
            if let Some(err) = &event.error {
                log::warn!(target: "qexed_code_of_conduct", "config read failed: {err}");
                return;
            }
            if let Some(json) = &event.content {
                match ConductCoreConfig::from_core_json(json) {
                    Ok(config) => runtime_for_config.apply_core_config(config),
                    Err(err) => {
                        log::warn!(
                            target: "qexed_code_of_conduct",
                            "invalid PluginConfigRead JSON for `{}`: {err}; keeping previous config",
                            event.name
                        );
                    }
                }
            }
        });
        if self.initial_config.is_none() {
            let mut names = vec![CONFIG_NAME];
            names.extend_from_slice(SERVER_CONFIG_NAMES);
            for name in names {
                ctx.request_config_read(name);
            }
        }

        let config_hooks: Arc<dyn ConfigurationHooks> =
            Arc::new(CodeOfConductConfigurationHooks::new(self.runtime.clone()));
        hooks.register_configuration(id.clone(), config_hooks);

        let runtime_for_locale = self.runtime.clone();
        let subscription = client_locales().subscribe(move |key, locale| {
            if let ClientLocaleKey::Uuid(raw) = key
                && let Ok(uuid) = Uuid::parse_str(raw)
            {
                runtime_for_locale.set_player_locale(uuid, locale);
            }
        });

        ctx.provide::<CodeOfConductRuntime>(self.runtime.clone())?;

        let cleanup_hooks = hooks;
        let cleanup_id = id;
        ctx.on_cleanup(move || {
            cleanup_hooks.remove_plugin(&cleanup_id);
            client_locales().unsubscribe(subscription);
        });
        Ok(())
    }
}
