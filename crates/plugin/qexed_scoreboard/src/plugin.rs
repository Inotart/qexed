//! 静态内建计分板插件 `qexed_scoreboard`（MIT，`id = "qexed.scoreboard"`）。
//!
//! 在 `Plugin::on_register` 中：
//! - 通过 `PluginContext::provide` 暴露 [`ScoreboardHookRegistry`]（已有则复用），
//!   并以 `register_default` 注册 [`DefaultScoreboardHook`] 作为默认/低优先级提供者；
//! - 配置由核心通过 `PluginConfigRead` 定向推送（规范化 JSON）：
//!   订阅 [`qexed_kernel::config_events::PluginConfigRead`]，以 `serde_json` 消费后
//!   更新共享配置句柄；`ctx.cached_config("scoreboard")` 可预取核心缓存；
//!   显式 [`QexedScoreboardPlugin::with_config`] 仅用于测试/嵌入式构造；
//! - 保存配置经 [`save_config`] 发布 `PluginConfigSave`，核心负责 TOML 转换与写盘；
//! - 第三方插件通过 [`ScoreboardHookRegistry::install`] 注册 [`ScoreboardHook`] 顶替，
//!   禁用/卸载后默认提供者自动恢复；
//! - 本插件**不直接发包到 PlayWorld**：779 帧构造见 [`crate::action`] / [`crate::codec`]，
//!   宿主接线点见 `README.md`。

use std::sync::{Arc, RwLock};

use qexed_kernel::{KernelError, Plugin, PluginContext, PluginManifest, PluginId};

use crate::config::{CONFIG_NAME, ScoreboardConfig};
use crate::hook::{DefaultScoreboardHook, ScoreboardHook, ScoreboardHookRegistry};

/// 共享配置句柄类型（核心事件热更新用）。
pub type SharedScoreboardConfig = Arc<RwLock<ScoreboardConfig>>;

/// 向核心请求保存本插件配置（发布 `PluginConfigSave`）；返回是否有核心宿主处理。
pub fn save_config(ctx: &PluginContext, config: &ScoreboardConfig) -> Result<bool, KernelError> {
    let json = config
        .to_core_json()
        .map_err(|err| KernelError::Plugin(format!("serialize scoreboard config: {err}")))?;
    Ok(ctx.send_config_save(CONFIG_NAME, json))
}

/// 默认内建计分板插件（MIT）。
pub struct QexedScoreboardPlugin {
    /// `None` 表示从核心 `PluginConfigRead` / 缓存获取，缺失则使用内嵌默认。
    config: Option<ScoreboardConfig>,
}

impl Default for QexedScoreboardPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl QexedScoreboardPlugin {
    /// 插件 id（与 [`crate::PLUGIN_ID`] / `plugin.toml` 一致）。
    pub const ID: &'static str = crate::PLUGIN_ID;

    /// 使用默认配置创建插件（启用时优先消费核心配置事件）。
    #[must_use]
    pub fn new() -> Self {
        Self { config: None }
    }

    /// 使用显式配置创建插件（仅用于测试/嵌入式宿主，不从核心事件读取）。
    #[must_use]
    pub fn with_config(config: ScoreboardConfig) -> Self {
        Self {
            config: Some(config),
        }
    }

    /// 显式配置视图。
    #[must_use]
    pub const fn config(&self) -> Option<&ScoreboardConfig> {
        self.config.as_ref()
    }

    /// 内嵌清单（来自本 crate 的 `plugin.toml`）。
    #[must_use]
    pub fn manifest() -> PluginManifest {
        PluginManifest::parse_toml(include_str!("../plugin.toml"))
            .expect("embedded qexed_scoreboard manifest is valid")
    }
}

impl Plugin for QexedScoreboardPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let registry = match ctx.require::<ScoreboardHookRegistry>() {
            Ok(existing) => (*existing).clone(),
            Err(_) => {
                let created = Arc::new(ScoreboardHookRegistry::default());
                ctx.provide(created.clone())?;
                (*created).clone()
            }
        };

        let initial = self.config.clone().unwrap_or_else(|| {
            ctx.cached_config(CONFIG_NAME)
                .flatten()
                .and_then(|json| ScoreboardConfig::from_core_json(&json).ok())
                .unwrap_or_default()
        });
        let shared_config: SharedScoreboardConfig =
            Arc::new(RwLock::new(initial.normalized()));

        // 订阅核心定向配置推送：仅接收本插件 `scoreboard` 配置的规范化 JSON。
        let event_config = shared_config.clone();
        ctx.subscribe_config_read(move |event| {
            if event.name != CONFIG_NAME || event.plugin_id != crate::PLUGIN_ID {
                return;
            }
            if let Some(err) = &event.error {
                log::warn!(target: "qexed_scoreboard", "config read failed: {err}");
                return;
            }
            match &event.content {
                Some(json) => match ScoreboardConfig::from_core_json(json) {
                    Ok(config) => {
                        *event_config
                            .write()
                            .unwrap_or_else(|err| err.into_inner()) = config;
                    }
                    Err(err) => {
                        log::warn!(
                            target: "qexed_scoreboard",
                            "invalid PluginConfigRead JSON for `{CONFIG_NAME}`: {err}; keeping previous config"
                        );
                    }
                },
                None => {
                    // 配置文件不存在：保留内嵌默认，不做文件 I/O。
                }
            }
        });

        // 主动请求核心推送一次当前配置（核心宿主未挂载时返回 false，安全无副作用）。
        if self.config.is_none() {
            ctx.request_config_read(CONFIG_NAME);
        }

        let default_hook: Arc<dyn ScoreboardHook> =
            Arc::new(DefaultScoreboardHook::with_shared(shared_config));
        let id = PluginId::new(crate::PLUGIN_ID);
        registry.register_default(id.clone(), default_hook);

        let cleanup = registry;
        ctx.on_cleanup(move || {
            cleanup.remove_plugin(&id);
        });
        Ok(())
    }
}
