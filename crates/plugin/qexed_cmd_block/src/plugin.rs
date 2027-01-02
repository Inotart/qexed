//! 静态内建命令方块行为插件 `qexed_cmd_block`（MIT，`id = "qexed.cmd.block"`）。
//!
//! 在 `Plugin::on_register` 中：
//! - 从核心服务注册表取用 [`SharedBehaviorRegistry`]（由 `qexed_server` 提供并与
//!   `PlayWorld` 共用同一句柄）；
//! - 将 [`CommandBlockBehavior`] 以 `qexed.cmd.block` 归属注册到全部 36 个
//!   26.4.1 命令方块 `block_state_id`；
//! - 订阅核心 `PluginConfigRead` JSON 热更新，并挂接 `ctx.on_cleanup` 卸载恢复；
//! - 第三方插件以其他 `plugin_id` 注册同一批 ID 即顶替，卸载后自动回落到本插件。

use std::sync::{Arc, RwLock};

use qexed_block_behavior::{BlockBehavior, BlockBehaviorRegistry, RegistryError};
use qexed_kernel::{KernelError, Plugin, PluginContext, PluginManifest};

use crate::behavior::CommandBlockBehavior;
use crate::config::{
    CONFIG_NAME, CommandBlockConfig, ConfigHandle, apply_config_event, current_config,
};
use crate::state::command_block_state_ids;

/// 核心服务注册表类型：宿主在 `qexed_server` 以 `Arc<SharedBehaviorRegistry>` 提供，
/// 并与 `PlayWorld` 共用同一句柄（`ctx.require::<SharedBehaviorRegistry>()` 返回 `Arc<Self>`）。
pub type SharedBehaviorRegistry = RwLock<BlockBehaviorRegistry>;

/// 插件 id（与 `plugin.toml` 一致，也是 `BlockBehaviorRegistry` 的归属名）。
pub const PLUGIN_ID: &str = "qexed.cmd.block";

/// 直接把默认兜底命令方块行为注册到 `BlockBehaviorRegistry`（供宿主测试/接线）。
pub fn register_default_behavior(
    registry: &mut BlockBehaviorRegistry,
    config: ConfigHandle,
) -> Result<(), RegistryError> {
    let behavior: Arc<dyn BlockBehavior> = Arc::new(CommandBlockBehavior::with_config_handle(config));
    registry.register(PLUGIN_ID, command_block_state_ids(), behavior)
}

/// 默认内建命令方块行为插件（MIT）。
pub struct QexedCmdBlockPlugin {
    initial_config: Option<CommandBlockConfig>,
    config: ConfigHandle,
}

impl Default for QexedCmdBlockPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl QexedCmdBlockPlugin {
    /// 插件 id（与 [`PLUGIN_ID`] / `plugin.toml` 一致）。
    pub const ID: &'static str = PLUGIN_ID;

    /// 使用默认配置创建插件；启用后由核心 `PluginConfigRead` 更新。
    #[must_use]
    pub fn new() -> Self {
        Self {
            initial_config: None,
            config: Arc::new(RwLock::new(CommandBlockConfig::default())),
        }
    }

    /// 使用显式配置创建插件（仍响应后续核心配置事件）。
    #[must_use]
    pub fn with_config(config: CommandBlockConfig) -> Self {
        let shared = Arc::new(RwLock::new(config.clone()));
        Self {
            initial_config: Some(config),
            config: shared,
        }
    }

    /// 与行为共享的运行时配置句柄。
    #[must_use]
    pub fn config_handle(&self) -> ConfigHandle {
        Arc::clone(&self.config)
    }

    /// 内嵌清单（来自本 crate 的 `plugin.toml`）。
    #[must_use]
    pub fn manifest() -> PluginManifest {
        PluginManifest::parse_toml(include_str!("../plugin.toml"))
            .expect("embedded qexed_cmd_block manifest is valid")
    }
}

impl Plugin for QexedCmdBlockPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        // 宿主必须提供与 PlayWorld 共用的行为注册表句柄。
        let shared = ctx.require::<SharedBehaviorRegistry>()?;

        if let Some(config) = self.initial_config.clone() {
            *self.config.write().unwrap_or_else(|err| err.into_inner()) = config;
        }
        // 启动加载时若核心已缓存配置 JSON，立即应用。
        if let Some(Some(json)) = ctx.cached_config(CONFIG_NAME)
            && let Ok(parsed) = CommandBlockConfig::from_json(&json)
        {
            *self.config.write().unwrap_or_else(|err| err.into_inner()) = parsed;
        }

        let config = Arc::clone(&self.config);
        ctx.subscribe_config_read(move |event| {
            apply_config_event(&config, event);
        });

        let behavior: Arc<dyn BlockBehavior> =
            Arc::new(CommandBlockBehavior::with_config_handle(Arc::clone(&self.config)));
        {
            let mut registry = shared.write().unwrap_or_else(|err| err.into_inner());
            registry
                .register(PLUGIN_ID, command_block_state_ids(), behavior)
                .map_err(|err| KernelError::Plugin(format!("register command block behavior: {err}")))?;
        }

        let cleanup = Arc::clone(&shared);
        ctx.on_cleanup(move || {
            let mut registry = cleanup.write().unwrap_or_else(|err| err.into_inner());
            registry.unregister_plugin(PLUGIN_ID);
        });

        // 若核心 PluginConfigHost 可用，请求定向推送本插件配置。
        let _ = ctx.request_config_read(CONFIG_NAME);
        Ok(())
    }
}

/// 读取当前生效配置（诊断/宿主接线用）。
#[must_use]
pub fn plugin_config(plugin: &QexedCmdBlockPlugin) -> CommandBlockConfig {
    current_config(&plugin.config_handle())
}
