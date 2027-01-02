//! 静态内建天气插件 `qexed_weather`（MIT，`id = "qexed.weather"`）。
//!
//! `on_register` 中：
//! - 经 `ctx.provide` 发布 [`WeatherRegistry`] 与 [`WeatherService`] 到内核服务表；
//! - 以 `register_default` 注册 [`DefaultWeatherHook`] 作为 26.4.1 内置兜底；
//! - 订阅核心 `PluginConfigRead` 热更新共享配置句柄；
//! - 通过 `CoreSdk::register_server_command` 注册 `weather`（`.with_arg_candidates` 提供
//!   `clear|rain|thunder` Tab 补全）；
//! - 挂接 `ctx.on_cleanup` 注销命令、移除默认注册并回滚服务状态。
//!
//! 第三方插件通过 [`register_weather_hook_with_priority`] 按优先级顶替，禁用/卸载后
//! 内置默认自动恢复。

use std::sync::Arc;

use qexed_kernel::{KernelError, Plugin, PluginContext, PluginManifest};
use qexed_sdk_core::{CoreSdk, ServerCommand};

use crate::command::{
    COMMAND_NAME, USAGE, parse_weather_args, response_text, weather_arg_candidates,
};
use crate::config::{ConfigHandle, WeatherConfig, subscribe_config_read};
use crate::service::{DefaultWeatherHook, WeatherHook, WeatherRegistry, WeatherService};
use crate::weather::Weather;

/// 默认内建天气插件（MIT）。
pub struct QexedWeatherPlugin {
    initial_config: Option<WeatherConfig>,
    config: ConfigHandle,
}

impl Default for QexedWeatherPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl QexedWeatherPlugin {
    /// 插件 id（与 [`crate::PLUGIN_ID`] / `plugin.toml` 一致）。
    pub const ID: &'static str = crate::PLUGIN_ID;

    /// 使用默认配置创建插件；启用后由核心 `PluginConfigRead` 事件更新。
    #[must_use]
    pub fn new() -> Self {
        Self {
            initial_config: None,
            config: Arc::new(std::sync::RwLock::new(WeatherConfig::default())),
        }
    }

    /// 使用显式配置创建插件（仍会响应后续核心配置事件）。
    #[must_use]
    pub fn with_config(config: WeatherConfig) -> Self {
        Self {
            initial_config: Some(config.clone()),
            config: Arc::new(std::sync::RwLock::new(config)),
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
            .expect("embedded qexed_weather manifest is valid")
    }

    /// 构造 `/weather clear|rain|thunder [seconds]` 服务端命令。
    #[must_use]
    pub fn weather_command(registry: WeatherRegistry) -> ServerCommand {
        ServerCommand::new(COMMAND_NAME, "Set the weather", move |args| {
            match parse_weather_args(args) {
                Ok(parsed) => {
                    if parsed.kind == Weather::Clear {
                        registry.clear_immediately();
                    } else {
                        registry.set_weather(parsed.kind, parsed.duration_ticks);
                    }
                    response_text(parsed.kind).to_string()
                }
                Err(err) => err,
            }
        })
        .with_usage(USAGE)
        .with_arg_candidates(weather_arg_candidates)
    }

    /// 从内核服务表获取天气注册表。
    #[must_use]
    pub fn registry_from_context(ctx: &PluginContext) -> Option<WeatherRegistry> {
        ctx.require::<WeatherRegistry>().ok().map(|r| (*r).clone())
    }

    /// 从内核服务表获取内置天气服务。
    #[must_use]
    pub fn service_from_context(ctx: &PluginContext) -> Option<WeatherService> {
        ctx.require::<WeatherService>().ok().map(|s| (*s).clone())
    }
}

fn ensure_registry(ctx: &mut PluginContext) -> Result<WeatherRegistry, KernelError> {
    match ctx.require::<WeatherRegistry>() {
        Ok(existing) => Ok((*existing).clone()),
        Err(_) => {
            let created = Arc::new(WeatherRegistry::default());
            ctx.provide(created.clone())?;
            Ok((*created).clone())
        }
    }
}

fn ensure_service(ctx: &mut PluginContext, config: ConfigHandle) -> Result<WeatherService, KernelError> {
    match ctx.require::<WeatherService>() {
        Ok(existing) => Ok((*existing).clone()),
        Err(_) => {
            let created = Arc::new(WeatherService::new(config));
            ctx.provide(created.clone())?;
            Ok((*created).clone())
        }
    }
}

/// 第三方插件在 `on_register` 中按优先级注册天气钩子（默认优先级 0）。
///
/// 注册后即短路顶替内置默认实现；`on_cleanup` 自动卸载恢复。
pub fn register_weather_hook(
    ctx: &mut PluginContext,
    hook: Arc<dyn WeatherHook>,
) -> Result<(), KernelError> {
    register_weather_hook_with_priority(ctx, 0, hook)
}

/// 第三方插件按优先级注册天气钩子（数值越大越优先；同优先级后注册优先），
/// 并自动挂接 `on_cleanup` 卸载恢复。
pub fn register_weather_hook_with_priority(
    ctx: &mut PluginContext,
    priority: i32,
    hook: Arc<dyn WeatherHook>,
) -> Result<(), KernelError> {
    let registry = ensure_registry(ctx)?;
    let plugin = ctx.id().as_str().to_string();
    registry.register_with_priority(plugin.clone(), priority, hook);
    ctx.on_cleanup(move || {
        registry.unregister(&plugin);
    });
    Ok(())
}

impl Plugin for QexedWeatherPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let registry = ensure_registry(ctx)?;
        let service = ensure_service(ctx, self.config.clone())?;

        if let Some(config) = self.initial_config.clone() {
            *self.config.write().unwrap_or_else(|err| err.into_inner()) = config;
        }
        service.reset();

        let sub = subscribe_config_read(ctx.events(), ctx.id().as_str(), self.config.clone());
        let cleanup_events = ctx.events().clone();

        let default_hook: Arc<dyn WeatherHook> = Arc::new(DefaultWeatherHook::new(service.clone()));
        registry.register_default(crate::PLUGIN_ID, default_hook);

        let core: Arc<CoreSdk> = ctx.require::<CoreSdk>()?;
        let id = ctx.id().clone();
        core.register_server_command(&id, Self::weather_command(registry.clone()))
            .map_err(|err| KernelError::Plugin(err.to_string()))?;

        ctx.on_cleanup(move || {
            cleanup_events.unsubscribe(sub);
            core.unregister_server_command(&id, COMMAND_NAME);
            registry.remove_plugin(crate::PLUGIN_ID);
            let _ = registry.drain_frames();
            service.reset();
        });
        Ok(())
    }
}
