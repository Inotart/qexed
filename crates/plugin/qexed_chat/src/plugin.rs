//! 静态内建聊天插件 `qexed_chat`（MIT，`id = "qexed.chat"`）。
//!
//! 在 `Plugin::on_register` 中：
//! - 从 [`qexed_plugin::HookRegistry`] 以**默认/兜底**（`register_default_chat_hook`）
//!   注册 [`default_chat_hook`]；
//! - 订阅核心 [`qexed_kernel::PluginConfigRead`] 定向推送的规范化 JSON，
//!   经 `serde_json` 更新共享配置句柄；`PluginConfigSave` 由核心负责转换与写盘；
//! - 第三方插件在同一 `PlayWorld` 注册常规 chat hook 即顶替本兜底，
//!   卸载/禁用后 `HookRegistry::remove_plugin` 自动恢复默认聊天；
//! - `ctx.on_cleanup` 注销本插件的全部 hook。

use std::sync::{Arc, Mutex, RwLock};

use qexed_kernel::{KernelError, Plugin, PluginContext, PluginId, PluginManifest};
use qexed_language::LanguageService;
use qexed_plugin::HookRegistry;

use crate::config::{ChatConfig, CONFIG_NAME};
use crate::hook::{default_chat_hook_with_language, ChatLanguage, ChatRateLimiter, SharedChatConfig};

/// 默认内建聊天插件（MIT）。
pub struct QexedChatPlugin {
    /// `None` 表示使用核心 `PluginConfigRead` / 缓存，缺失则用内嵌默认。
    initial_config: Option<ChatConfig>,
    config: SharedChatConfig,
}

impl Default for QexedChatPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl QexedChatPlugin {
    /// 插件 id（与内嵌清单一致）。
    pub const ID: &'static str = crate::PLUGIN_ID;

    /// 使用默认配置创建插件；启用后响应核心配置事件。
    #[must_use]
    pub fn new() -> Self {
        Self {
            initial_config: None,
            config: Arc::new(RwLock::new(ChatConfig::default())),
        }
    }

    /// 使用显式配置创建插件（测试/嵌入式宿主；仍响应后续核心配置事件）。
    #[must_use]
    pub fn with_config(config: ChatConfig) -> Self {
        let shared = Arc::new(RwLock::new(config.clone()));
        Self {
            initial_config: Some(config),
            config: shared,
        }
    }

    /// 共享配置句柄。
    #[must_use]
    pub fn config_handle(&self) -> SharedChatConfig {
        self.config.clone()
    }

    /// 内嵌清单（与 `plugin` 清单文件保持一致）。
    #[must_use]
    pub fn manifest() -> PluginManifest {
        PluginManifest {
            id: crate::PLUGIN_ID.to_string(),
            version: "0.1.0".to_string(),
            api: qexed_kernel::KERNEL_API_VERSION.to_string(),
            runtime: qexed_kernel::PluginRuntime::Static,
            entry: Some("qexed_chat::QexedChatPlugin".to_string()),
            dependencies: Default::default(),
            provides: Default::default(),
            requires: Default::default(),
            capabilities: Default::default(),
        }
    }
}

impl Plugin for QexedChatPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let hooks: HookRegistry = (*ctx.require::<HookRegistry>()?).clone();
        let id = PluginId::new(crate::PLUGIN_ID);

        let initial = self.initial_config.clone().unwrap_or_else(|| {
            ctx.cached_config(CONFIG_NAME)
                .flatten()
                .and_then(|json| ChatConfig::from_core_json(&json).ok())
                .unwrap_or_default()
        });
        *self.config.write().unwrap_or_else(|err| err.into_inner()) = initial.normalized();

        let event_config = self.config.clone();
        let event_limiter: Arc<Mutex<ChatRateLimiter>> =
            Arc::new(Mutex::new(ChatRateLimiter::default()));
        let limiter_for_event = event_limiter.clone();
        // 订阅由 PluginContext 在 on_cleanup 时自动取消。
        ctx.subscribe_config_read(move |event| {
            if event.plugin_id != crate::PLUGIN_ID || event.name != CONFIG_NAME {
                return;
            }
            if let Some(err) = &event.error {
                log::warn!(target: "qexed_chat", "config read failed: {err}");
                return;
            }
            if let Some(json) = &event.content {
                match ChatConfig::from_core_json(json) {
                    Ok(config) => {
                        *event_config.write().unwrap_or_else(|err| err.into_inner()) =
                            config.normalized();
                        limiter_for_event
                            .lock()
                            .unwrap_or_else(|err| err.into_inner())
                            .clear();
                    }
                    Err(err) => {
                        log::warn!(
                            target: "qexed_chat",
                            "invalid PluginConfigRead JSON for `{CONFIG_NAME}`: {err}; keeping previous config"
                        );
                    }
                }
            }
        });
        if self.initial_config.is_none() {
            ctx.request_config_read(CONFIG_NAME);
        }

        // 可选语言服务：`qexed.language` 可能晚于本插件启用，故挂载服务注册表按需解析。
        let _ = ctx.require::<dyn LanguageService>().ok();
        let language = ChatLanguage::new(ctx.services().clone());
        let hook = default_chat_hook_with_language(self.config.clone(), event_limiter, Some(language));
        hooks.register_default_chat_hook(id.clone(), hook);

        let cleanup_hooks = hooks;
        let cleanup_id = id;
        ctx.on_cleanup(move || {
            cleanup_hooks.remove_plugin(&cleanup_id);
        });
        Ok(())
    }
}
