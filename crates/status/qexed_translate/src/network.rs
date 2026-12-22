//! `qexed_translate` 与 `qexed_network::PacketTranslator` 的适配层。

use std::sync::Mutex;

use bytes::BytesMut;
use qexed_network::PacketTranslator;
use qexed_packet_id_table::{Direction, Stage};

use crate::chain::TranslationChain;
use crate::context::TranslationContext;
use crate::packet::TranslatedPacket;
use crate::TARGET_PROTOCOL;

/// 将 [`TranslationChain`] 适配到网络层 [`PacketTranslator`]。
///
/// `stage` 决定当前解析/生成包 ID 所属的协议阶段（Configuration / Play），
/// 可在配置阶段结束后由 [`Self::set_stage`] 切换到 Play，复用同一条跳链与上下文。
/// 默认构造（`new` / `with_default_chain`）保持 `Stage::Play`，与既有调用兼容。
///
/// 内部用 `Mutex<TranslationContext>` 适配 `&self` 签名，保存每连接的映射槽位、
/// 有损策略与统计；锁仅在单次同步转译期间持有，不跨 `.await`。
/// 通过 `ConnectionState::set_translator(Some(Arc::new(translator)))` 注册到网络层。
pub struct NetworkTranslator {
    chain: TranslationChain,
    ctx: Mutex<TranslationContext>,
    stage: Mutex<Stage>,
}

impl NetworkTranslator {
    /// 使用指定客户端协议与跳链构造适配器（默认 `Stage::Play`）。
    pub fn new(client_protocol: i32, chain: TranslationChain) -> Self {
        Self::with_stage(client_protocol, chain, Stage::Play)
    }

    /// 使用指定客户端协议、跳链与协议阶段构造适配器。
    pub fn with_stage(client_protocol: i32, chain: TranslationChain, stage: Stage) -> Self {
        Self {
            chain,
            ctx: Mutex::new(TranslationContext::new(client_protocol)),
            stage: Mutex::new(stage),
        }
    }

    /// 注入自定义跳链（如含真实 `ProtocolStep` 覆盖段）并指定初始阶段。
    pub fn with_chain_for_stage(
        client_protocol: i32,
        chain: TranslationChain,
        stage: Stage,
    ) -> Self {
        Self::with_stage(client_protocol, chain, stage)
    }

    /// 使用默认 53 跳 `IdentityStep` 链构造适配器（默认 `Stage::Play`）。
    pub fn with_default_chain(client_protocol: i32) -> Self {
        Self::with_default_chain_for_stage(client_protocol, Stage::Play)
    }

    /// 使用默认 53 跳 `IdentityStep` 链与指定阶段构造适配器。
    pub fn with_default_chain_for_stage(client_protocol: i32, stage: Stage) -> Self {
        Self::with_stage(
            client_protocol,
            TranslationChain::with_default_identity_chain(),
            stage,
        )
    }

    /// 当前生效的协议阶段。
    pub fn stage(&self) -> Stage {
        *self.stage.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 切换当前协议阶段（配置结束进入 Play 时调用）。
    pub fn set_stage(&self, stage: Stage) {
        *self.stage.lock().unwrap_or_else(|e| e.into_inner()) = stage;
    }

    /// 当前客户端协议号。
    pub fn client_protocol(&self) -> i32 {
        self.lock_context().client_protocol
    }

    /// 观测当前上下文快照（映射槽位、统计等）。
    pub fn context(&self) -> TranslationContext {
        self.lock_context().clone()
    }

    /// 允许上层在构造后调整有损策略（例如注入 Reject / Drop 列表）。
    pub fn set_loss_policy(&self, policy: crate::LossPolicy) {
        self.lock_context().loss_policy = policy;
    }

    fn lock_context(&self) -> std::sync::MutexGuard<'_, TranslationContext> {
        self.ctx.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl PacketTranslator for NetworkTranslator {
    /// 出站（Clientbound）：`779 -> client_protocol` 降级；`Ok(None)` 表示跳过该帧。
    fn translate_outbound(
        &self,
        frame: BytesMut,
    ) -> Result<Option<BytesMut>, Box<dyn std::error::Error + Send + Sync>> {
        let mut ctx = self.lock_context();
        if ctx.client_protocol == TARGET_PROTOCOL {
            return Ok(Some(frame));
        }
        let mut packet = TranslatedPacket::from_frame(
            frame,
            TARGET_PROTOCOL,
            self.stage(),
            Direction::Clientbound,
        )?;
        self.chain.translate_clientbound(&mut packet, &mut ctx)?;
        if packet.skipped {
            return Ok(None);
        }
        Ok(Some(packet.to_frame(ctx.client_protocol)?))
    }

    /// 入站（Serverbound）：`client_protocol -> 779` 升级；`Ok(None)` 表示跳过该帧。
    fn translate_inbound(
        &self,
        frame: BytesMut,
    ) -> Result<Option<BytesMut>, Box<dyn std::error::Error + Send + Sync>> {
        let mut ctx = self.lock_context();
        if ctx.client_protocol == TARGET_PROTOCOL {
            return Ok(Some(frame));
        }
        let mut packet = TranslatedPacket::from_frame(
            frame,
            ctx.client_protocol,
            self.stage(),
            Direction::Serverbound,
        )?;
        self.chain.translate_serverbound(&mut packet, &mut ctx)?;
        if packet.skipped {
            return Ok(None);
        }
        Ok(Some(packet.to_frame(TARGET_PROTOCOL)?))
    }
}
