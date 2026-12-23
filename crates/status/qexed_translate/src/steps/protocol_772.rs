//! 772（1.21.7）→ 779（26.4.1）兼容入口。
//!
//! 实际投影实现已泛化为 [`ProtocolStepLegacy`]（见 `protocol_legacy.rs`）；
//! 本模块保留 `ProtocolStep772To773` 原有 API 与常量，全部委托给
//! `ProtocolStepLegacy::for_772()`，不破坏既有 772 测试与调用方。

use crate::chain::TranslationChain;
use crate::context::TranslationContext;
use crate::error::TranslateError;
use crate::packet::TranslatedPacket;
use crate::step::ProtocolStep;

pub use super::protocol_legacy::{
    DROP_CONFIGURATION_CLIENTBOUND, DROP_PLAY_CLIENTBOUND, DROP_PLAY_SERVERBOUND,
};

/// 兼容构造：等价于 `ProtocolStepLegacy::for_772()`。
#[derive(Debug, Clone, Copy, Default)]
pub struct ProtocolStep772To773;

impl ProtocolStep772To773 {
    pub fn new() -> Self {
        Self
    }

    fn inner(&self) -> super::ProtocolStepLegacy {
        super::ProtocolStepLegacy::for_772()
    }

    /// 构造一条默认 53 跳并把 `(772, 773)` 替换为真实本跳的链。
    pub fn chain() -> TranslationChain {
        super::ProtocolStepLegacy::for_772().chain()
    }

    pub fn project_registry_data(
        &self,
        packet: &mut TranslatedPacket,
        ctx: &TranslationContext,
    ) -> Result<(), TranslateError> {
        self.inner().project_registry_data(packet, ctx)
    }

    pub fn project_update_tags(
        &self,
        packet: &mut TranslatedPacket,
        ctx: &TranslationContext,
    ) -> Result<(), TranslateError> {
        self.inner().project_update_tags(packet, ctx)
    }
}

impl ProtocolStep for ProtocolStep772To773 {
    fn from_version(&self) -> i32 {
        772
    }

    fn to_version(&self) -> i32 {
        773
    }

    fn translate_clientbound(
        &self,
        packet: &mut TranslatedPacket,
        ctx: &mut TranslationContext,
    ) -> Result<(), TranslateError> {
        self.inner().translate_clientbound(packet, ctx)
    }

    fn translate_serverbound(
        &self,
        packet: &mut TranslatedPacket,
        ctx: &mut TranslationContext,
    ) -> Result<(), TranslateError> {
        self.inner().translate_serverbound(packet, ctx)
    }
}
