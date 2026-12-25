//! Play 阶段插件钩子。
//!
//! 默认 [`NoopPlayHooks`] 零行为变化（不驱动 tick、不改写帧）。
//! 插件可通过 [`PlayHooks::tick_interval`] 启用周期 tick，在 [`PlayHooks::on_tick`]
//! 返回本 tick 要发送的 779 权威帧；通过 [`PlayHooks::on_clientbound`] /
//! [`PlayHooks::on_serverbound`] 观察或过滤双向 Play 帧。

use std::time::Duration;

use bytes::BytesMut;
use qexed_packet::net_types::GameProfile;

/// Play 阶段钩子；默认实现全部为空操作。
pub trait PlayHooks: Send + Sync {
    /// 基线帧发出前调用；可改写/追加/删除基线帧（779 权威语义：包名 + 载荷）。
    fn on_play_enter(
        &self,
        _protocol: i32,
        _profile: &GameProfile,
        _baseline: &mut Vec<(&'static str, Vec<u8>)>,
    ) {
    }

    /// tick 间隔；默认 `None` 表示不启用 tick（保持原有阻塞读取直到断开/超时）。
    fn tick_interval(&self) -> Option<Duration> {
        None
    }

    /// 每 tick 调用；返回本 tick 要发送的出站帧（779 权威包名 + 载荷）。
    fn on_tick(
        &self,
        _protocol: i32,
        _tick: u64,
        _profile: &GameProfile,
    ) -> Vec<(&'static str, Vec<u8>)> {
        Vec::new()
    }

    /// 是否存在尚未下发的后台产出（如地形生成），用于避免后台工作期间被空闲超时断开。
    fn pending_work(&self) -> bool {
        false
    }

    /// 出站 Play 帧发送前调用（779 权威语义，版本转译之前）；返回 `false` 丢弃该帧。
    fn on_clientbound(&self, _protocol: i32, _name: &str, _payload: &mut Vec<u8>) -> bool {
        true
    }

    /// 收到客户端入站 Play 帧时调用（779 权威语义，版本转译之后）；返回 `false` 忽略该帧。
    fn on_serverbound(&self, _protocol: i32, _frame: &mut BytesMut) -> bool {
        true
    }

    /// 收到入站 Play 帧后返回需要**立即**发出的 779 权威出站帧（默认空，零行为变化）。
    ///
    /// 与 [`Self::on_tick`] 不同，此钩子在入站帧处理完成的同一 poll 内由 `qexed_play`
    /// 立即发送并 flush，用于低延迟交互（如方块破坏/放置确认）；仍保持同步签名以维持
    /// 54 协议热路径的时序与确定性。
    fn on_serverbound_reply(
        &self,
        _protocol: i32,
        _profile: &GameProfile,
        _frame: &mut BytesMut,
    ) -> Vec<(&'static str, Vec<u8>)> {
        Vec::new()
    }

    /// 携带玩家资料的离开钩子：在 [`Self::on_play_exit`] 前调用，用于按 UUID 保存会话状态。
    fn on_play_exit_profile(&self, _protocol: i32, _profile: &GameProfile) {}

    /// 离开 Play（连接结束/超时/错误）时调用一次。
    fn on_play_exit(&self, _protocol: i32) {}
}

/// 空操作钩子（[`crate::handle_play`] 默认使用）。
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopPlayHooks;

impl PlayHooks for NoopPlayHooks {}
