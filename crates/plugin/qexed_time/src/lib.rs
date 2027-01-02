//! `qexed_time`：默认内建 MIT 时间插件（26.4.1 / 协议 779）。
//!
//! - 原版语义时间模型：[`clock::WorldClock`]（game_time / day_time / day、
//!   `/time set|add|query`、`doDaylightCycle`、`ClockNetworkState.rate`）。
//! - 779 帧纯函数编解码：[`codec::SetTimePacket`]（含可选 `world_clock`）。
//! - `/time` 指令解析与响应：[`command`]。
//! - 核心配置经 `PluginConfigRead` JSON 消费，无配置事件时完全保持原版默认。
//! - 服务 [`hook::TimeService`] / 扩展点 [`hook::TimeHook`] 支持查询、修改、订阅与按优先级顶替；
//!   默认 hook 被顶替或插件清理后自动恢复兜底。

pub mod clock;
pub mod codec;
pub mod command;
pub mod config;
pub mod hook;
pub mod plugin;

pub use plugin::QexedTimePlugin;

/// 插件 id（与 `plugin.toml` 一致）。
pub const PLUGIN_ID: &str = "qexed.time";
