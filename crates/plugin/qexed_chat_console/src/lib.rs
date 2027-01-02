//! `qexed_chat_console`：默认内建 MIT 聊天控制台扩展插件（`id = "qexed.chat.console"`,
//! `runtime = "static"`），作为 `qexed_chat` 的扩展内置插件随服务端注册，可由配置禁用。
//!
//! - 通过默认兜底 chat hook 与 Play `on_clientbound` 观测器，把游戏内聊天
//!   （`<name> text`）与系统消息（Fame / 广播 / `/say`）镜像到终端控制台，
//!   以原版普通系统消息形式 `System chat: ...` 经 `log::info!` 输出（无 `[console]` 专用标签）；
//! - 两个观测点均**只读**：chat hook 恒返回 [`qexed_play_world::chat::ChatOutcome::Continue`]、
//!   `on_clientbound` 恒返回 `true`，不修改、不丢弃、不增发任何游戏内广播帧；
//! - 共享去重窗口消除「chat hook + 系统聊天帧」及「多在线连接重复下发同一广播」的重复行；
//! - 配置由核心 `PluginConfigRead` 事件定向推送规范化 JSON，本插件仅用 `serde_json` 消费；
//! - 第三方注册常规 chat hook 即顶替本兜底 chat hook，禁用本插件（或 `enabled = false`）
//!   即刻静默，不阻断游戏内广播。

pub mod config;
pub mod hook;
pub mod mirror;
pub mod plugin;

pub use config::{ChatConsoleConfig, CONFIG_NAME, CONFIG_PATH, DEDUP_WINDOW, DEFAULT_PREFIX};
pub use hook::{ConsolePlayHooks, decode_system_chat, default_console_chat_hook};
pub use mirror::{ConsoleMirror, LogSink, default_log_sink};
pub use plugin::QexedChatConsolePlugin;

/// 插件 id（与内嵌清单一致）。
pub const PLUGIN_ID: &str = "qexed.chat.console";
