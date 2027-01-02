//! 静态内建聊天控制台扩展插件 `qexed_chat_console`（MIT，`id = "qexed.chat.console"`）。
//!
//! 在 `Plugin::on_register` 中：
//! - 从 [`qexed_plugin::HookRegistry`] 以**默认兜底**注册 console chat hook 与
//!   Play 出站系统聊天观测器，不阻断游戏内广播、不产生双发；
//! - 订阅核心 [`qexed_kernel::PluginConfigRead`] 定向推送的规范化 JSON，
//!   经 `serde_json` 热更新 `enabled` / `prefix`；
//! - 第三方插件注册常规 chat hook 即顶替本兜底 chat hook；`ctx.on_cleanup`
//!   移除本插件全部钩子，游戏内广播零回归。

use std::sync::{Arc, RwLock};

use qexed_kernel::{KernelError, Plugin, PluginContext, PluginManifest};
use qexed_plugin::HookRegistry;

use crate::config::{ChatConsoleConfig, CONFIG_NAME};
use crate::hook::{ConsolePlayHooks, default_console_chat_hook};
use crate::mirror::{ConsoleMirror, LogSink, default_log_sink};

/// 默认内建聊天控制台扩展插件（MIT）。
pub struct QexedChatConsolePlugin {
    /// `None` 表示使用核心 `PluginConfigRead` / 缓存，缺失则用内嵌默认。
    initial_config: Option<ChatConsoleConfig>,
    sink: LogSink,
    mirror: Option<Arc<ConsoleMirror>>,
}

impl Default for QexedChatConsolePlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl QexedChatConsolePlugin {
    /// 插件 id（与内嵌清单一致）。
    pub const ID: &'static str = crate::PLUGIN_ID;

    /// 使用默认配置与 `log::info!` 输出通道创建插件。
    #[must_use]
    pub fn new() -> Self {
        Self {
            initial_config: None,
            sink: default_log_sink(),
            mirror: None,
        }
    }

    /// 使用显式配置创建插件（测试/嵌入式宿主；仍响应后续核心配置事件）。
    #[must_use]
    pub fn with_config(config: ChatConsoleConfig) -> Self {
        Self {
            initial_config: Some(config),
            sink: default_log_sink(),
            mirror: None,
        }
    }

    /// 指定日志输出通道（测试用内存收集器；默认 `log::info!`）。
    #[must_use]
    pub fn with_sink(mut self, sink: LogSink) -> Self {
        self.sink = sink;
        self
    }

    /// 共享控制台镜像句柄（`on_register` 后可用）。
    #[must_use]
    pub fn mirror(&self) -> Option<Arc<ConsoleMirror>> {
        self.mirror.clone()
    }

    /// 内嵌清单（来自本 crate 的 `plugin.toml`）。
    #[must_use]
    pub fn manifest() -> PluginManifest {
        PluginManifest::parse_toml(include_str!("../plugin.toml"))
            .expect("embedded qexed_chat_console manifest is valid")
    }
}

impl Plugin for QexedChatConsolePlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let hooks: HookRegistry = (*ctx.require::<HookRegistry>()?).clone();
        let id = ctx.id().clone();
        let config = Arc::new(RwLock::new(
            self.initial_config.clone().unwrap_or_else(|| {
                ctx.cached_config(CONFIG_NAME)
                    .flatten()
                    .and_then(|json| ChatConsoleConfig::from_core_json(&json).ok())
                    .unwrap_or_default()
            }).normalized(),
        ));
        let mirror = Arc::new(ConsoleMirror::new(config.clone(), self.sink.clone()));
        let event_mirror = mirror.clone();
        let event_config = config.clone();
        // 订阅由 PluginContext 在 on_cleanup 时自动取消。
        ctx.subscribe_config_read(move |event| {
            if event.plugin_id != crate::PLUGIN_ID || event.name != CONFIG_NAME {
                return;
            }
            if let Some(err) = &event.error {
                log::warn!(target: "qexed_chat_console", "config read failed: {err}");
                return;
            }
            if let Some(json) = &event.content {
                match ChatConsoleConfig::from_core_json(json) {
                    Ok(next) => {
                        *event_config
                            .write()
                            .unwrap_or_else(|err| err.into_inner()) = next.clone();
                        event_mirror.set_config(next);
                    }
                    Err(err) => {
                        log::warn!(
                            target: "qexed_chat_console",
                            "invalid PluginConfigRead JSON for `{CONFIG_NAME}`: {err}; keeping previous config"
                        );
                    }
                }
            }
        });
        if self.initial_config.is_none() {
            ctx.request_config_read(CONFIG_NAME);
        }

        hooks.register_default_chat_hook(id.clone(), default_console_chat_hook(mirror.clone()));
        hooks.register_play(id.clone(), Arc::new(ConsolePlayHooks::new(mirror.clone())));
        self.mirror = Some(mirror);

        let cleanup_hooks = hooks;
        let cleanup_id = id;
        ctx.on_cleanup(move || {
            cleanup_hooks.remove_plugin(&cleanup_id);
        });
        Ok(())
    }
}
