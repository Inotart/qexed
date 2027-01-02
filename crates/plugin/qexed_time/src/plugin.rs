//! 静态内建时间插件 `qexed_time`（MIT，`id = "qexed.time"`）。
//!
//! `Plugin::on_register` 中：
//! - 通过 `ctx.provide` 提供 [`TimeService`]（服务名 `qexed:time`；若宿主已提供则复用）；
//! - 消费核心 `PluginConfigRead` 的规范化 JSON（无配置事件时保持原版默认：
//!   `game_time = 0`、`tick_rate = 1.0`、`doDaylightCycle = true`），并订阅热更新；
//! - 以 [`DefaultTimeHook`] 注册默认兜底，供第三方按优先级顶替；
//! - 通过 `CoreSdk::register_server_command` 注册 `time`（含 Tab 候选 `set|add|query`
//!   与 `day|noon|night|midnight`）；
//! - `on_cleanup` 注销命令、移除默认 hook、取消配置订阅并恢复核心兜底。

use std::sync::{Arc, RwLock};

use qexed_kernel::{KernelError, Plugin, PluginContext, PluginId, PluginManifest};
use qexed_sdk_core::{CoreSdk, ServerCommand};

use crate::command::{COMMAND_NAME, DESCRIPTION, USAGE, arg_candidates, parse_args};
use crate::config::{
    CONFIG_NAME, TimeConfig, TimeConfigHandle, apply_runtime_config, subscribe_config_read,
};
use crate::hook::{DefaultTimeHook, TimeHook, TimeService};

/// 默认内建时间插件（MIT）。
pub struct QexedTimePlugin {
    /// `None` 表示使用核心 `PluginConfigRead` / 缓存，缺失则保持原版语义。
    initial_config: Option<TimeConfig>,
    /// 与默认 hook 共享的运行时配置句柄。
    config: TimeConfigHandle,
    /// 与内核服务表共享的时间服务。
    service: TimeService,
}

impl Default for QexedTimePlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl QexedTimePlugin {
    /// 插件 id（与 [`crate::PLUGIN_ID`] / `plugin.toml` 一致）。
    pub const ID: &'static str = crate::PLUGIN_ID;

    /// 使用默认配置创建插件；启用后响应核心配置事件，无事件时保持原版默认。
    #[must_use]
    pub fn new() -> Self {
        Self {
            initial_config: None,
            config: Arc::new(RwLock::new(TimeConfig::default())),
            service: TimeService::default(),
        }
    }

    /// 使用显式配置创建插件（仍会响应后续核心配置事件）。
    #[must_use]
    pub fn with_config(config: TimeConfig) -> Self {
        let shared = Arc::new(RwLock::new(config.clone()));
        Self {
            initial_config: Some(config),
            config: shared,
            service: TimeService::default(),
        }
    }

    /// 注入宿主提供的时间服务句柄（例如与真实世界 tick 共享时钟）。
    #[must_use]
    pub fn with_service(mut self, service: TimeService) -> Self {
        self.service = service;
        self
    }

    /// 共享运行时配置句柄。
    #[must_use]
    pub fn config_handle(&self) -> TimeConfigHandle {
        self.config.clone()
    }

    /// 共享时间服务句柄（在 `on_register` 之前为初始实例）。
    #[must_use]
    pub fn service(&self) -> TimeService {
        self.service.clone()
    }

    /// 内嵌清单（来自本 crate 的 `plugin.toml`）。
    #[must_use]
    pub fn manifest() -> PluginManifest {
        PluginManifest::parse_toml(include_str!("../plugin.toml"))
            .expect("embedded qexed_time manifest is valid")
    }

    /// 构造 `/time` 服务端命令；行为由 `service` 的 active hook 决定。
    #[must_use]
    pub fn command(service: TimeService) -> ServerCommand {
        ServerCommand::new(COMMAND_NAME, DESCRIPTION, move |args| {
            service.execute(parse_args(args))
        })
        .with_usage(USAGE)
        .with_arg_candidates(arg_candidates)
    }
}

impl Plugin for QexedTimePlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let service = match ctx.require::<TimeService>() {
            Ok(existing) => (*existing).clone(),
            Err(_) => {
                ctx.provide(Arc::new(self.service.clone()))?;
                self.service.clone()
            }
        };
        self.service = service.clone();

        let config = self.initial_config.clone().unwrap_or_else(|| {
            ctx.cached_config(CONFIG_NAME)
                .flatten()
                .and_then(|json| match TimeConfig::from_core_json(&json) {
                    Ok(parsed) => Some(parsed),
                    Err(err) => {
                        log::warn!(target: "qexed_time", "{err}; using vanilla default");
                        None
                    }
                })
                .unwrap_or_default()
        });
        *self.config.write().unwrap_or_else(|err| err.into_inner()) = config.clone();
        if config.game_time > 0 {
            service.set_game_time(config.game_time);
        }
        apply_runtime_config(&service, &config);
        if self.initial_config.is_none() {
            ctx.request_config_read(CONFIG_NAME);
        }

        let sub = subscribe_config_read(
            ctx.events(),
            ctx.id().as_str(),
            self.config.clone(),
            service.clone(),
        );
        let cleanup_events = ctx.events().clone();
        ctx.on_cleanup(move || {
            cleanup_events.unsubscribe(sub);
        });

        let default_hook: Arc<dyn TimeHook> = Arc::new(DefaultTimeHook::new(service.clone()));
        let default_id = PluginId::new(crate::PLUGIN_ID);
        service.register_default(default_id.clone(), default_hook);
        let cleanup_hooks = service.clone();
        ctx.on_cleanup(move || {
            cleanup_hooks.remove_plugin(&default_id);
        });

        let core: Arc<CoreSdk> = ctx.require::<CoreSdk>()?;
        let id = ctx.id().clone();
        core.register_server_command(&id, Self::command(service.clone()))
            .map_err(|err| KernelError::Plugin(err.to_string()))?;
        let cleanup_core = core;
        ctx.on_cleanup(move || {
            cleanup_core.unregister_server_command(&id, COMMAND_NAME);
        });
        Ok(())
    }
}
