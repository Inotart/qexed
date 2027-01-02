//! `qexed_chat`：默认内建 MIT 聊天插件（`id = "qexed.chat"`, `runtime = "static"`）。
//!
//! - 通过 [`qexed_plugin::HookRegistry`] 以**默认兜底**注册 chat hook，实现现有
//!   `<name> text` 广播、trim、≤256 字符、可配置格式/最大长度/速率限制/签名策略；
//! - 配置由核心 `PluginConfigRead` 事件定向推送规范化 JSON（`serde_json` 消费），
//!   插件不直接读盘、不依赖任何配置解析库；
//! - 第三方插件注册常规 chat hook 即顶替本插件，注销/禁用后自动恢复；
//! - 与 Mojang 26.4.1 聊天签名的边界见 `README.md`。

pub mod config;
pub mod hook;
pub mod plugin;

pub use config::{ChatConfig, CONFIG_NAME, CONFIG_PATH};
pub use hook::{default_chat_hook, default_chat_hook_with_language, ChatLanguage, ChatRateLimiter, SharedChatConfig};
pub use plugin::QexedChatPlugin;

/// 插件 id（与内嵌清单一致）。
pub const PLUGIN_ID: &str = "qexed.chat";

pub use qexed_play_world::chat::{SignPolicy, DEFAULT_CHAT_FORMAT, DEFAULT_MAX_CHAT_LENGTH};
