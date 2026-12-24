//! BFS 组链与双向跳应用顺序测试。

use std::sync::{Arc, Mutex};

use bytes::BytesMut;
use qexed_packet_id_table::{Direction, Stage, all_protocols};
use qexed_translate::{
    ProtocolStep, TranslatedPacket, TranslateError, TranslationChain, TranslationContext,
};

#[test]
fn default_chain_links_every_protocol_to_779() {
    let chain = TranslationChain::with_default_identity_chain();
    let protocols = all_protocols();
    assert_eq!(protocols.len(), 54);
    assert_eq!(chain.step_count(), protocols.len() - 1);

    let target_index = protocols.iter().position(|&p| p == 779).unwrap();
    for (index, &protocol) in protocols.iter().enumerate() {
        let path = chain
            .find_path(protocol as i32, 779)
            .unwrap_or_else(|e| panic!("protocol {protocol}: {e}"));
        assert_eq!(path.len(), target_index - index, "protocol {protocol}");

        let mut cursor = protocol as i32;
        for step in &path {
            assert_eq!(step.from_version(), cursor, "protocol {protocol}");
            cursor = step.to_version();
        }
        assert_eq!(cursor, 779, "protocol {protocol}");
    }
}

#[test]
fn unreachable_version_returns_no_path() {
    let chain = TranslationChain::with_default_identity_chain();
    assert!(matches!(
        chain.find_path(123_456, 779),
        Err(TranslateError::NoPath {
            from: 123_456,
            to: 779
        })
    ));
    // 默认链只有低版本 -> 高版本的有向边，反向不可达。
    assert!(matches!(
        chain.find_path(779, 4),
        Err(TranslateError::NoPath { .. })
    ));
}

#[test]
fn identical_versions_yield_empty_path() {
    let chain = TranslationChain::with_default_identity_chain();
    assert!(chain.find_path(779, 779).unwrap().is_empty());
}

#[derive(Debug)]
struct RecordingStep {
    from: i32,
    to: i32,
    log: Arc<Mutex<Vec<String>>>,
}

impl RecordingStep {
    fn new(from: i32, to: i32, log: Arc<Mutex<Vec<String>>>) -> Self {
        Self { from, to, log }
    }
}

impl ProtocolStep for RecordingStep {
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
        self.log
            .lock()
            .unwrap()
            .push(format!("cb:{}->{}", self.from, self.to));
        Ok(())
    }

    fn translate_serverbound(
        &self,
        _packet: &mut TranslatedPacket,
        _ctx: &mut TranslationContext,
    ) -> Result<(), TranslateError> {
        self.log
            .lock()
            .unwrap()
            .push(format!("sb:{}->{}", self.from, self.to));
        Ok(())
    }
}

#[test]
fn clientbound_applies_reverse_and_serverbound_forward() {
    // Minecraft 标准方向：Clientbound = 服务端 → 客户端（779 → v 降级，反序）；
    // Serverbound = 客户端 → 服务端（v → 779 升级，正序）。
    let log = Arc::new(Mutex::new(Vec::new()));
    let mut chain = TranslationChain::new();
    for (from, to) in [(100, 200), (200, 300), (300, 400)] {
        chain.register(RecordingStep::new(from, to, log.clone()));
    }

    let mut ctx = TranslationContext::new(100);
    ctx.target_protocol = 400;
    let mut packet = TranslatedPacket::new(
        "minecraft:probe",
        Stage::Play,
        Direction::Clientbound,
        BytesMut::new(),
    );

    chain.translate_clientbound(&mut packet, &mut ctx).unwrap();
    assert_eq!(
        *log.lock().unwrap(),
        vec!["cb:300->400", "cb:200->300", "cb:100->200"]
    );
    assert_eq!(ctx.stats.packets_translated, 1);

    log.lock().unwrap().clear();
    chain.translate_serverbound(&mut packet, &mut ctx).unwrap();
    assert_eq!(
        *log.lock().unwrap(),
        vec!["sb:100->200", "sb:200->300", "sb:300->400"]
    );
    assert_eq!(ctx.stats.packets_translated, 2);
}

#[test]
fn direction_semantics_match_minecraft_standard_for_779_target() {
    // 默认图只有 v -> v+1 正向边：779 -> 764 不可达，clientbound 必须复用 find_path(v, 779).rev()。
    let chain = TranslationChain::with_default_identity_chain();
    assert!(matches!(
        chain.find_path(779, 764),
        Err(TranslateError::NoPath { .. })
    ));
    let forward = chain.find_path(764, 779).unwrap();
    assert_eq!(forward.len(), 15);
    assert_eq!(forward[0].from_version(), 764);
    assert_eq!(forward.last().unwrap().to_version(), 779);

    // 直接以 764 / 779 构造上下文，验证两个入口各自走出标准方向。
    let log = Arc::new(Mutex::new(Vec::new()));
    let mut custom = TranslationChain::new();
    for (from, to) in [(764, 775), (775, 777), (777, 779)] {
        custom.register(RecordingStep::new(from, to, log.clone()));
    }
    let mut ctx = TranslationContext::new(764);
    let mut packet = TranslatedPacket::new(
        "minecraft:probe",
        Stage::Play,
        Direction::Clientbound,
        BytesMut::new(),
    );

    // clientbound: 779 -> 777 -> 775 -> 764（降级）
    custom.translate_clientbound(&mut packet, &mut ctx).unwrap();
    assert_eq!(
        *log.lock().unwrap(),
        vec!["cb:777->779", "cb:775->777", "cb:764->775"]
    );

    log.lock().unwrap().clear();
    // serverbound: 764 -> 775 -> 777 -> 779（升级）
    custom.translate_serverbound(&mut packet, &mut ctx).unwrap();
    assert_eq!(
        *log.lock().unwrap(),
        vec!["sb:764->775", "sb:775->777", "sb:777->779"]
    );
}

#[test]
fn recorded_steps_are_reusable_via_register_shared() {
    let log = Arc::new(Mutex::new(Vec::new()));
    let step = Arc::new(RecordingStep::new(10, 20, log.clone()));
    let mut chain = TranslationChain::new();
    chain.register_shared(step);

    let mut ctx = TranslationContext::new(10);
    ctx.target_protocol = 20;
    let mut packet = TranslatedPacket::new(
        "minecraft:probe",
        Stage::Play,
        Direction::Clientbound,
        BytesMut::new(),
    );
    chain.translate_clientbound(&mut packet, &mut ctx).unwrap();
    assert_eq!(*log.lock().unwrap(), vec!["cb:10->20"]);
}

#[test]
fn replace_step_overrides_default_identity_step_without_registration_order_trick() {
    let log = Arc::new(Mutex::new(Vec::new()));
    let mut chain = TranslationChain::with_default_identity_chain();
    assert_eq!(chain.step_count(), 53);
    chain.replace_step(772, 773, RecordingStep::new(772, 773, log.clone()));
    assert_eq!(chain.step_count(), 53);

    let path = chain.find_path(772, 779).unwrap();
    assert_eq!(path.len(), 7);
    assert_eq!((path[0].from_version(), path[0].to_version()), (772, 773));
    let mut ctx = TranslationContext::new(772);
    let mut packet = TranslatedPacket::new(
        "minecraft:probe",
        Stage::Play,
        Direction::Serverbound,
        BytesMut::new(),
    );
    path[0].translate_serverbound(&mut packet, &mut ctx).unwrap();
    assert_eq!(
        *log.lock().unwrap(),
        vec!["sb:772->773"],
        "首跳必须是真实 ProtocolStep 而非 IdentityStep"
    );

    // 54 协议全可达仍保持通过。
    let protocols = all_protocols();
    assert_eq!(protocols.len(), 54);
    let target_index = protocols.iter().position(|&p| p == 779).unwrap();
    for (index, &protocol) in protocols.iter().enumerate() {
        let p = chain.find_path(protocol as i32, 779).unwrap_or_else(|e| panic!("protocol {protocol}: {e}"));
        assert_eq!(p.len(), target_index - index, "protocol {protocol}");
    }
}

#[test]
fn replace_step_shared_accepts_plugin_arc_step() {
    let log = Arc::new(Mutex::new(Vec::new()));
    let step: Arc<dyn ProtocolStep> = Arc::new(RecordingStep::new(772, 773, log.clone()));
    let mut chain = TranslationChain::with_default_identity_chain();
    chain.replace_step_shared(772, 773, step);
    assert_eq!(chain.step_count(), 53);
    let path = chain.find_path(772, 779).unwrap();
    assert_eq!((path[0].from_version(), path[0].to_version()), (772, 773));
    let mut ctx = TranslationContext::new(772);
    let mut packet = TranslatedPacket::new(
        "minecraft:probe",
        Stage::Play,
        Direction::Serverbound,
        BytesMut::new(),
    );
    path[0].translate_serverbound(&mut packet, &mut ctx).unwrap();
    assert_eq!(*log.lock().unwrap(), vec!["sb:772->773"]);
}

#[test]
fn builder_excluding_identity_pairs_accepts_real_step() {
    let log = Arc::new(Mutex::new(Vec::new()));
    let chain = TranslationChain::builder()
        .with_default_identity_chain_excluding(&[(772, 773)])
        .step(RecordingStep::new(772, 773, log.clone()))
        .build();
    assert_eq!(chain.step_count(), 53);
    let path = chain.find_path(772, 779).unwrap();
    assert_eq!((path[0].from_version(), path[0].to_version()), (772, 773));
    let mut ctx = TranslationContext::new(772);
    let mut packet = TranslatedPacket::new(
        "minecraft:probe",
        Stage::Play,
        Direction::Serverbound,
        BytesMut::new(),
    );
    path[0].translate_serverbound(&mut packet, &mut ctx).unwrap();
    assert_eq!(*log.lock().unwrap(), vec!["sb:772->773"]);
}
