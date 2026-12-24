//! 连接级包钩子（[`PacketHook`]）：插件在权威语义帧上观察/改写/丢弃数据包。
//!
//! 与 [`crate::PacketTranslator`] 的分工与顺序：
//! - 出站：`PacketHook::on_outbound` → `PacketTranslator::translate_outbound` → 压缩 → 加密；
//! - 入站：解密 → 解压 → `PacketTranslator::translate_inbound` → `PacketHook::on_inbound`。
//!
//! 即 hook 始终看到服务端权威（默认 779）语义的明文帧（`VarInt(id) + body`），
//! 版本差异由 translator 处理。默认未安装 hook 时为零行为变化的直通路径。

use std::error::Error;

use bytes::BytesMut;

/// 由上层/插件实现的连接级包钩子。
///
/// 两个方法默认原样返回；返回 `Ok(None)` 表示丢弃该帧（写侧不写出，读侧继续读下一帧）。
pub trait PacketHook: Send + Sync {
    /// 出站帧（权威语义，版本转译之前）。
    fn on_outbound(
        &self,
        frame: BytesMut,
    ) -> Result<Option<BytesMut>, Box<dyn Error + Send + Sync>> {
        Ok(Some(frame))
    }

    /// 入站帧（权威语义，版本转译之后）。
    fn on_inbound(
        &self,
        frame: BytesMut,
    ) -> Result<Option<BytesMut>, Box<dyn Error + Send + Sync>> {
        Ok(Some(frame))
    }
}
