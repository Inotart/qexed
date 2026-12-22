//! 网络层可选的包转译插件接口。
//!
//! 帧形态为去掉包长前缀、保留 `VarInt(id) + body` 的明文 [`bytes::BytesMut`]：
//! - `translate_outbound`：写侧在压缩与加密**之前**调用，输入 779 语义帧，输出客户端协议帧；
//! - `translate_inbound`：读侧在解密与解压**之后**调用，输入客户端协议帧，输出 779 语义帧。
//!
//! 两个方法返回 `Ok(None)` 表示「跳过该帧」：写侧不写任何字节，读侧继续解析下一帧。
//!
//! 默认 `ConnectionState` 不注册 translator，零行为变化；是否启用完全由上层控制
//! （在 Configuration 入口 `set_translator`，进入 Play 时保持注册，退 Play 时 `clear_translator`）。

/// 由上层实现的明文帧转译钩子（如 `qexed_translate::NetworkTranslator`）。
pub trait PacketTranslator: Send + Sync {
    /// 出站转译：服务端权威帧 → 客户端协议帧；`Ok(None)` 表示丢弃该帧。
    fn translate_outbound(
        &self,
        frame: bytes::BytesMut,
    ) -> Result<Option<bytes::BytesMut>, Box<dyn std::error::Error + Send + Sync>>;

    /// 入站转译：客户端协议帧 → 服务端权威帧；`Ok(None)` 表示丢弃该帧。
    fn translate_inbound(
        &self,
        frame: bytes::BytesMut,
    ) -> Result<Option<bytes::BytesMut>, Box<dyn std::error::Error + Send + Sync>>;
}
