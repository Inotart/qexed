//! `qexed_title`：默认内建 MIT 标题插件（26.4.1 / 协议 779）。
//!
//! - 779 帧纯函数编解码：[`codec::TitleFrame`]（5 类真实包，见 `codec.rs` 字节码依据）；
//! - 每玩家标题状态机：[`title::TitleStateMachine`]（时长、逐 tick 过期、clear/reset）；
//! - `/title` 指令解析与 26.4.1 原版响应：[`command`]；
//! - 核心配置经 `PluginConfigRead` JSON 消费，无配置事件时完全保持原版默认（10/70/20）；
//! - 服务 [`service::TitleService`] / 扩展点 [`service::TitleHook`] 与
//!   [`service::TitleRegistry`] 支持显示、设置时长、清屏、重置、逐 tick、订阅帧输出与优先级顶替；
//! - 纯 API：[`encode_title_frames`]、[`apply_title_command`]、[`title_service`]。

pub mod codec;
pub mod command;
pub mod config;
pub mod plugin;
pub mod service;
pub mod title;

pub use codec::{TitleFrame, encode_frames, encode_join_frames, join_frames};
pub use plugin::{QexedTitlePlugin, apply_title_command, register_title_hook, register_title_hook_with_priority};
pub use service::{DefaultTitleHook, TitleHook, TitleListener, TitleRegistry, TitleService};
pub use title::{PlayerTitleState, TitleKind, TitleStateMachine, TitleTimes};

/// 插件 id（与 `plugin.toml` 一致）。
pub const PLUGIN_ID: &str = "qexed.title";

/// 纯 API：编码标题帧序列为 779 字节流（`VarInt(packet_id) + STREAM_CODEC 载荷`）。
#[must_use]
pub fn encode_title_frames(frames: &[TitleFrame]) -> Vec<u8> {
    codec::encode_frames(frames)
}

/// 纯 API：创建默认原版语义的标题服务（10/70/20，无配置事件依赖）。
#[must_use]
pub fn title_service() -> TitleService {
    TitleService::default()
}
