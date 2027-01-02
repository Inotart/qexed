//! 静态内建标题插件 `qexed_title`（MIT，`id = "qexed.title"`）。
//!
//! `Plugin::on_register` 中：
//! - 经 `ctx.provide` 提供 [`TitleService`]（`qexed:title_service`）与
//!   [`TitleRegistry`]（`qexed:title_registry`）；若宿主已提供则复用；
//! - 消费核心 `PluginConfigRead` 的规范化 JSON（无配置事件时保持原版默认
//!   `10/70/20` 与 `enable_title_command = true`），并订阅热更新；
//! - 以 [`DefaultTitleHook`] 注册默认兜底，供第三方按优先级顶替；
//! - 通过 `CoreSdk::register_server_command` 注册 `title`（含 `.with_arg_candidates`）；
//! - `on_cleanup` 注销命令、移除默认 hook、取消配置订阅并回滚服务状态。

use std::sync::{Arc, RwLock};

use qexed_kernel::{KernelError, Plugin, PluginContext, PluginId, PluginManifest};
use qexed_sdk_core::{CoreSdk, ServerCommand};

use crate::command::{
    COMMAND_NAME, DESCRIPTION, PlaceholderTargetResolver, TargetResolver, TitleCommand, USAGE,
    arg_candidates, parse_args, response_text,
};
use crate::config::{CONFIG_NAME, ConfigHandle, TitleConfig, subscribe_config_read};
use crate::service::{DefaultTitleHook, TitleHook, TitleRegistry, TitleService};

/// 默认内建标题插件（MIT）。
pub struct QexedTitlePlugin {
    initial_config: Option<TitleConfig>,
    config: ConfigHandle,
    service: TitleService,
    registry: TitleRegistry,
    resolver: Arc<dyn TargetResolver>,
}

impl Default for QexedTitlePlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl QexedTitlePlugin {
    /// 插件 id（与 [`crate::PLUGIN_ID`] / `plugin.toml` 一致）。
    pub const ID: &'static str = crate::PLUGIN_ID;

    /// 使用默认配置与占位目标解析器创建插件。
    #[must_use]
    pub fn new() -> Self {
        let config = Arc::new(RwLock::new(TitleConfig::default()));
        Self {
            initial_config: None,
            config: config.clone(),
            service: TitleService::new(config),
            registry: TitleRegistry::default(),
            resolver: Arc::new(PlaceholderTargetResolver),
        }
    }

    /// 使用显式配置创建插件（仍会响应后续核心配置事件）。
    #[must_use]
    pub fn with_config(config: TitleConfig) -> Self {
        let mut plugin = Self::new();
        let handle = Arc::new(RwLock::new(config.clone()));
        plugin.config = handle.clone();
        plugin.service = TitleService::new(handle);
        plugin.initial_config = Some(config);
        plugin
    }

    /// 注入宿主提供的标题服务句柄。
    #[must_use]
    pub fn with_service(mut self, service: TitleService) -> Self {
        self.service = service;
        self
    }

    /// 注入宿主提供的标题注册表句柄。
    #[must_use]
    pub fn with_registry(mut self, registry: TitleRegistry) -> Self {
        self.registry = registry;
        self
    }

    /// 注入核心目标选择器解析器（默认占位解析器直接返回目标 token）。
    #[must_use]
    pub fn with_resolver(mut self, resolver: Arc<dyn TargetResolver>) -> Self {
        self.resolver = resolver;
        self
    }

    /// 共享运行时配置句柄。
    #[must_use]
    pub fn config_handle(&self) -> ConfigHandle {
        self.config.clone()
    }

    /// 共享标题服务句柄（在 `on_register` 之前为初始实例）。
    #[must_use]
    pub fn service(&self) -> TitleService {
        self.service.clone()
    }

    /// 共享标题注册表句柄（在 `on_register` 之前为初始实例）。
    #[must_use]
    pub fn registry(&self) -> TitleRegistry {
        self.registry.clone()
    }

    /// 内嵌清单（来自本 crate 的 `plugin.toml`）。
    #[must_use]
    pub fn manifest() -> PluginManifest {
        PluginManifest::parse_toml(include_str!("../plugin.toml"))
            .expect("embedded qexed_title manifest is valid")
    }

    /// 构造 `/title` 服务端命令；行为由 `registry` 的 active hook 决定。
    #[must_use]
    pub fn title_command(
        registry: TitleRegistry,
        resolver: Arc<dyn TargetResolver>,
    ) -> ServerCommand {
        ServerCommand::new(COMMAND_NAME, DESCRIPTION, move |args| {
            apply_title_command(&registry, args, resolver.as_ref())
        })
        .with_usage(USAGE)
        .with_arg_candidates(arg_candidates)
    }

    /// 从内核服务表获取标题注册表。
    #[must_use]
    pub fn registry_from_context(ctx: &PluginContext) -> Option<TitleRegistry> {
        ctx.require::<TitleRegistry>().ok().map(|r| (*r).clone())
    }

    /// 从内核服务表获取内置标题服务。
    #[must_use]
    pub fn service_from_context(ctx: &PluginContext) -> Option<TitleService> {
        ctx.require::<TitleService>().ok().map(|s| (*s).clone())
    }
}

/// 解析并执行 `/title` 参数，返回 26.4.1 原版响应文案。
///
/// 目标选择器经 [`TargetResolver`] 展开；产生的 779 帧进入 [`TitleRegistry`]
/// 的待广播队列并通知监听器，由主会话 `drain_frames()` 下发客户端。
#[must_use]
pub fn apply_title_command(
    registry: &TitleRegistry,
    args: &[&str],
    resolver: &dyn TargetResolver,
) -> String {
    let (target, command) = match parse_args(args) {
        Ok(parsed) => parsed,
        Err(err) => return err.to_string(),
    };
    let custom = registry.command_response(target.as_str(), &command);
    let targets = resolver.resolve(&target);
    for player in &targets {
        match &command {
            TitleCommand::Show { kind, component } => {
                registry.show_title(player, *kind, component.clone());
            }
            TitleCommand::Times { times } => {
                registry.set_times(player, *times);
            }
            TitleCommand::Clear => {
                registry.clear_title(player);
            }
            TitleCommand::Reset => {
                registry.reset_title(player);
            }
        }
    }
    custom.unwrap_or_else(|| response_text(&command, &targets))
}

/// 第三方插件在 `on_register` 中按优先级注册标题钩子（默认优先级 0）。
///
/// 注册后即短路顶替内置默认实现；`on_cleanup` 自动卸载恢复。
pub fn register_title_hook(
    ctx: &mut PluginContext,
    hook: Arc<dyn TitleHook>,
) -> Result<(), KernelError> {
    register_title_hook_with_priority(ctx, 0, hook)
}

/// 第三方插件按优先级注册标题钩子（数值越大越优先；同优先级后注册优先），
/// 并自动挂接 `on_cleanup` 卸载恢复。
pub fn register_title_hook_with_priority(
    ctx: &mut PluginContext,
    priority: i32,
    hook: Arc<dyn TitleHook>,
) -> Result<(), KernelError> {
    TitleRegistry::install_with_priority(ctx, priority, hook)
}

fn ensure_service(ctx: &mut PluginContext, plugin: &QexedTitlePlugin) -> Result<TitleService, KernelError> {
    match ctx.require::<TitleService>() {
        Ok(existing) => Ok((*existing).clone()),
        Err(_) => {
            let created = Arc::new(plugin.service.clone());
            ctx.provide(created)?;
            Ok(plugin.service.clone())
        }
    }
}

fn ensure_registry(ctx: &mut PluginContext, plugin: &QexedTitlePlugin) -> Result<TitleRegistry, KernelError> {
    match ctx.require::<TitleRegistry>() {
        Ok(existing) => Ok((*existing).clone()),
        Err(_) => {
            let created = Arc::new(plugin.registry.clone());
            ctx.provide(created)?;
            Ok(plugin.registry.clone())
        }
    }
}

impl Plugin for QexedTitlePlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let service = ensure_service(ctx, self)?;
        let registry = ensure_registry(ctx, self)?;
        self.service = service.clone();
        self.registry = registry.clone();

        let config = self.initial_config.clone().unwrap_or_else(|| {
            ctx.cached_config(CONFIG_NAME)
                .flatten()
                .and_then(|json| match TitleConfig::from_core_json(&json) {
                    Ok(parsed) => Some(parsed),
                    Err(err) => {
                        log::warn!(target: "qexed_title", "{err}; using vanilla default");
                        None
                    }
                })
                .unwrap_or_default()
        });
        *self.config.write().unwrap_or_else(|err| err.into_inner()) = config.clone();
        service.set_config(config.clone());
        if self.initial_config.is_none() {
            ctx.request_config_read(CONFIG_NAME);
        }

        let core: Arc<CoreSdk> = ctx.require::<CoreSdk>()?;
        let id = ctx.id().clone();
        let resolver = self.resolver.clone();
        let make_command: Arc<dyn Fn() -> ServerCommand + Send + Sync> = Arc::new({
            let registry = registry.clone();
            let resolver = resolver.clone();
            move || QexedTitlePlugin::title_command(registry.clone(), resolver.clone())
        });
        let sub = subscribe_config_read(
            ctx.events(),
            ctx.id().as_str(),
            self.config.clone(),
            service.clone(),
            (*core).clone(),
            make_command.clone(),
        );
        let cleanup_events = ctx.events().clone();
        ctx.on_cleanup(move || {
            cleanup_events.unsubscribe(sub);
        });

        let default_hook: Arc<dyn TitleHook> = Arc::new(DefaultTitleHook::new(service.clone()));
        let default_id = PluginId::new(crate::PLUGIN_ID);
        registry.register_default(default_id.clone(), default_hook);
        let cleanup_registry = registry.clone();
        let cleanup_service = service.clone();
        ctx.on_cleanup(move || {
            cleanup_registry.remove_plugin(&default_id);
            let _ = cleanup_registry.drain_frames();
            cleanup_service.reset_all();
        });

        if config.enable_title_command {
            core.register_server_command(&id, make_command())
                .map_err(|err| KernelError::Plugin(err.to_string()))?;
        }
        let cleanup_core = core;
        ctx.on_cleanup(move || {
            cleanup_core.unregister_server_command(&id, COMMAND_NAME);
        });
        Ok(())
    }
}
