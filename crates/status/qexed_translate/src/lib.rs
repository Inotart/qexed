//! `qexed_translate`：Qexed 的相邻版本增量转译层。
//!
//! 架构定位：`26.4.1 权威语义层（协议 779） → 每客户端投影视图 → 代际锚点 + 相邻增量降级链 → 客户端 v 的 Play 包`。
//! 本 crate 只提供**骨架与核心机制**，不实现任何具体跳的业务改写。
//!
//! 与周边 crate 的关系：
//! - 上游 `qexed_network` 只负责收发 `BytesMut`（VarInt id + body）并提供
//!   [`qexed_network::PacketTranslator`] 插件接口；本层用
//!   [`TranslatedPacket::from_frame`] / [`TranslatedPacket::to_frame`] 直接对接，
//!   并由 [`NetworkTranslator`] 实现该 trait，不改动网络层方向语义。
//! - 接入点：`NetworkTranslator`（供上层注册到 `ConnectionState`）；入站对客户端包调用
//!   [`TranslationChain::translate_serverbound`]（v → 779 升级），出站调用
//!   [`TranslationChain::translate_clientbound`]（779 → v 降级）。
//! - 包名 ↔ ID 由 `qexed_packet_id_table` 的 54 协议全版本表提供。
//!
//! 插件扩展点：自定义协议跳通过 [`TranslationChain::register`] /
//! [`TranslationChain::replace_step_shared`] 注入，再经
//! [`NetworkTranslator::with_chain_for_stage`] 注册到连接；连接级包改写/丢帧
//! 走 `qexed_network::PacketHook`（见各阶段 hook crate）。

pub mod chain;
pub mod context;
pub mod mappings_generated;
pub mod error;
pub mod network;
pub mod packet;
pub mod step;
pub mod steps;

pub use chain::{ChainBuilder, TranslationChain};
pub use network::NetworkTranslator;
pub use context::{
    LossBehavior, LossKey, LossPolicy, MappingData, MappingKind, TranslationContext,
    TranslationStats,
};
pub use error::TranslateError;
pub use packet::TranslatedPacket;
pub use step::{IdentityStep, ProtocolStep, StepRegistry};
pub use steps::{
    CLIENTBOUND_PROJECTORS, DROP_CONFIGURATION_CLIENTBOUND, DROP_PLAY_CLIENTBOUND,
    DROP_PLAY_SERVERBOUND, G1_G2_SERVERBOUND_UPGRADERS, LEGACY_PLAY_CLIENTBOUND_PROJECTORS,
    LEGACY_PLAY_PROTOCOLS, LEGACY_PLAY_SERVERBOUND_UPGRADERS, LEGACY_PROTOCOLS, ProtocolStep340,
    ProtocolStep772To773, ProtocolStepLegacy, ProtocolStepLegacyPlay, SERVERBOUND_UPGRADERS,
    pack_version_for_protocol, registries_doc, tags_doc,
};

/// 权威语义层协议号（Minecraft 26.4.1）。
pub const TARGET_PROTOCOL: i32 = 779;
