//! 映射槽位、有损策略与并发约束测试。

use bytes::BytesMut;
use qexed_packet_id_table::{Direction, Stage};
use qexed_translate::{
    IdentityStep, LossBehavior, LossKey, LossPolicy, MappingData, MappingKind, TranslateError,
    TranslatedPacket, TranslationChain, TranslationContext,
};

fn assert_send_sync<T: Send + Sync>() {}

#[test]
fn context_and_slots_are_send_sync() {
    assert_send_sync::<TranslationContext>();
    assert_send_sync::<MappingData>();
    assert_send_sync::<LossPolicy>();
    assert_send_sync::<TranslationChain>();
}

#[test]
fn mapping_data_insert_and_get() {
    let mut mappings = MappingData::new();
    assert!(mappings.is_empty());

    assert_eq!(mappings.insert(MappingKind::Block, 10, 20), None);
    assert_eq!(mappings.get(MappingKind::Block, 10), Some(20));
    assert_eq!(mappings.insert_block(10, 30), Some(20));
    assert_eq!(mappings.get_block(10), Some(30));

    assert_eq!(mappings.get_item(10), None);
    mappings.insert_item(10, 40);
    assert_eq!(mappings.get_item(10), Some(40));

    mappings.insert_entity(1, 2);
    assert_eq!(mappings.get_entity(1), Some(2));

    mappings.insert_registry(3, 4);
    assert_eq!(mappings.get_registry(3), Some(4));

    mappings.insert_component(5, 6);
    assert_eq!(mappings.get_component(5), Some(6));

    assert_eq!(mappings.len(), 5);
}

#[test]
fn loss_policy_reject_returns_error_and_updates_stats() {
    let mut chain = TranslationChain::new();
    chain.register(IdentityStep::new(4, 779));

    let mut ctx = TranslationContext::new(4);
    ctx.loss_policy = LossPolicy::new().reject_packet("minecraft:disconnect");
    let mut packet = TranslatedPacket::new(
        "minecraft:disconnect",
        Stage::Play,
        Direction::Clientbound,
        BytesMut::new(),
    );

    let err = chain.translate_clientbound(&mut packet, &mut ctx).unwrap_err();
    assert!(
        matches!(err, TranslateError::RejectedByPolicy(name) if name == "minecraft:disconnect")
    );
    assert_eq!(ctx.stats.packets_rejected, 1);
    assert_eq!(ctx.stats.packets_translated, 0);
}

#[test]
fn loss_policy_approximate_updates_stats_and_continues() {
    let mut chain = TranslationChain::new();
    chain.register(IdentityStep::new(4, 779));

    let mut ctx = TranslationContext::new(4);
    ctx.loss_policy = LossPolicy::new().set(
        LossKey::Packet("minecraft:disconnect".to_string()),
        LossBehavior::Approximate,
    );
    let mut packet = TranslatedPacket::new(
        "minecraft:disconnect",
        Stage::Play,
        Direction::Clientbound,
        BytesMut::new(),
    );

    chain.translate_clientbound(&mut packet, &mut ctx).unwrap();
    assert_eq!(ctx.stats.packets_approximated, 1);
    assert_eq!(ctx.stats.packets_translated, 1);
    assert_eq!(ctx.stats.packets_rejected, 0);
    assert_eq!(
        ctx.loss_policy.behavior_for_field("nbt"),
        LossBehavior::KeepBestEffort
    );
}

#[test]
fn default_context_targets_779() {
    let ctx = TranslationContext::new(764);
    assert_eq!(ctx.client_protocol, 764);
    assert_eq!(ctx.target_protocol, 779);
    assert_eq!(ctx.loss_policy.behavior_for_packet("minecraft:any"), LossBehavior::KeepBestEffort);
}
