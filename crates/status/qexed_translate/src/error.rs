//! 转译层统一错误类型。

use thiserror::Error;

/// `qexed_translate` 在拆帧、查表、组链与策略检查过程中产生的错误。
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum TranslateError {
    /// 帧首 VarInt 不完整或超过 5 字节。
    #[error("无法解码包帧 VarInt: {0}")]
    FrameDecode(String),

    /// 指定协议 / 阶段 / 方向下不存在该包 ID。
    #[error("协议 {0} 中未知包 ID: {1}")]
    UnknownPacketId(i32, i32),

    /// 指定协议 / 阶段 / 方向下不存在该包名。
    #[error("协议 {0} 中未知包名: {1}")]
    UnknownPacketName(i32, String),

    /// 相邻版本图中无法从 `from` 到达 `to`。
    #[error("无法从协议 {from} 找到到 {to} 的转译路径")]
    NoPath { from: i32, to: i32 },

    /// 命中有损策略表中的显式 Reject 项。
    #[error("包被有损策略拒绝: {0}")]
    RejectedByPolicy(String),

    /// 某跳需要的映射槽位尚未被填充（待各跳填充）。
    #[error("缺少映射数据: {0}")]
    MappingMissing(String),
}
