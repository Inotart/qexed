//! Status 阶段插件钩子（服务器列表 ping）。
//!
//! 默认 [`NoopStatusHooks`] 零行为变化；插件可在 [`StatusHooks::on_status_response`]
//! 改写响应 JSON（追加版本信息、在线人数、插件自定义字段等）。

use serde_json::Value;

/// Status 阶段钩子；默认实现全部为空操作。
pub trait StatusHooks: Send + Sync {
    /// 发送 `status_response` 前调用，可修改响应 JSON。
    fn on_status_response(&self, _protocol: i32, _response: &mut Value) {}

    /// 收到 `ping_request` 后、回复 `pong_response` 前调用，可改写回显时间。
    fn on_ping(&self, _protocol: i32, _time: &mut i64) {}
}

/// 空操作钩子（[`crate::handle_status`] 默认使用）。
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopStatusHooks;

impl StatusHooks for NoopStatusHooks {}
