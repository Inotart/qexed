//! 相邻版本增量跳：`ProtocolStep` 契约、`IdentityStep` 直通实现与注册表接口。

use crate::context::TranslationContext;
use crate::error::TranslateError;
use crate::packet::TranslatedPacket;

/// 相邻协议版本之间的增量改写跳。
///
/// 一个跳只负责 `from_version -> to_version` 这一段：
/// - [`ProtocolStep::translate_clientbound`] 处理 **Clientbound**（服务端 → 客户端，
///   779 → v 降级）包在该段上的改写；
/// - [`ProtocolStep::translate_serverbound`] 处理 **Serverbound**（客户端 → 服务端，
///   v → 779 升级）包在该段上的改写。
///
/// 所有涉及 block/item/entity/registry/component 的跳都必须通过
/// [`TranslationContext::mappings`](crate::context::TranslationContext::mappings)
/// 读写有状态映射，不能在跳内持有跨连接状态。
pub trait ProtocolStep: Send + Sync {
    #[allow(clippy::wrong_self_convention)]
    fn from_version(&self) -> i32;
    fn to_version(&self) -> i32;

    fn translate_clientbound(
        &self,
        packet: &mut TranslatedPacket,
        ctx: &mut TranslationContext,
    ) -> Result<(), TranslateError>;

    fn translate_serverbound(
        &self,
        packet: &mut TranslatedPacket,
        ctx: &mut TranslationContext,
    ) -> Result<(), TranslateError>;
}

/// 直通跳：包名与 payload 均不变，仅声明相邻版本关系。
///
/// 用于相邻协议间无差异的包，以及作为骨架默认链的占位；
/// 后续真实改写跳可按 `from_version`/`to_version` 覆盖对应段。
#[derive(Debug, Clone, Copy)]
pub struct IdentityStep {
    from: i32,
    to: i32,
}

impl IdentityStep {
    pub fn new(from: i32, to: i32) -> Self {
        Self { from, to }
    }
}

impl ProtocolStep for IdentityStep {
    fn from_version(&self) -> i32 {
        self.from
    }

    fn to_version(&self) -> i32 {
        self.to
    }

    fn translate_clientbound(
        &self,
        _packet: &mut TranslatedPacket,
        _ctx: &mut TranslationContext,
    ) -> Result<(), TranslateError> {
        Ok(())
    }

    fn translate_serverbound(
        &self,
        _packet: &mut TranslatedPacket,
        _ctx: &mut TranslationContext,
    ) -> Result<(), TranslateError> {
        Ok(())
    }
}

/// 注册表视图：由 [`TranslationChain`](crate::TranslationChain) 持有。
///
/// 对外暴露的文件接口是 `TranslationChain::register` / `TranslationChain::register_shared`，
/// 按 `from_version -> to_version` 建索引，供 BFS 组链使用。
pub trait StepRegistry {
    fn register<S: ProtocolStep + 'static>(&mut self, step: S);
}
