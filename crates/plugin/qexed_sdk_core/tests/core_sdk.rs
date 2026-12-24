//! `CoreSdk` 门面集成测试：行为拍平/回滚、注册表能力校验、引擎中间件与差分、熔炉批处理。

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use qexed_kernel::{
    BlockPos, Capabilities, EngineMode, EntityState, PluginId, RawId, RedstoneChange,
    RedstoneEngine, RedstoneMiddleware, RedstoneRegion, ScheduledRedstoneTick, SignalChange,
};
use qexed_sdk_core::{
    Behavior, BehaviorCtx, BehaviorOp, BlockEntityBatch, BlockRecord, CommandBuffer, CoreCommand,
    CoreError, CoreSdk, FurnaceState, FurnaceTickStats, RegistryKind, SlotKind,
    encode_blocks, decode_blocks, priority,
};

struct CountingBehavior {
    calls: AtomicUsize,
}

impl Behavior for CountingBehavior {
    fn tick_batch(&self, _ctx: &mut BehaviorCtx<'_>, entities: &mut [EntityState]) {
        self.calls.fetch_add(1, Ordering::SeqCst);
        for entity in entities {
            entity.yaw += 1.0;
        }
    }

    fn on_spawn(&self, _ctx: &mut BehaviorCtx<'_>, _state: &mut EntityState) {
        self.calls.fetch_add(1, Ordering::SeqCst);
    }
}

struct DedupMiddleware {
    seen: AtomicUsize,
}

impl RedstoneMiddleware for DedupMiddleware {
    fn filter_scheduled_ticks(&self, ticks: &mut Vec<ScheduledRedstoneTick>) {
        ticks.sort_by_key(|tick| (tick.pos.x, tick.pos.y, tick.pos.z, tick.delay));
        ticks.dedup_by(|a, b| a.pos == b.pos);
        self.seen.fetch_add(ticks.len(), Ordering::SeqCst);
    }

    fn filter_signal_changes(&self, changes: &mut Vec<SignalChange>) {
        changes.sort_by_key(|change| (change.pos.x, change.pos.y, change.pos.z));
        changes.dedup_by(|a, b| a.pos == b.pos);
    }
}

struct PowerEngine(u8);

impl RedstoneEngine for PowerEngine {
    fn tick_region(&self, region: &mut RedstoneRegion) {
        region.signals.push(SignalChange {
            pos: BlockPos { x: 0, y: 0, z: 0 },
            power: self.0,
        });
    }
}

struct CustomFurnaceBatch;

impl BlockEntityBatch for CustomFurnaceBatch {
    fn tick_batch(
        &self,
        _ctx: &mut BehaviorCtx<'_>,
        _states: &mut [FurnaceState],
    ) -> FurnaceTickStats {
        FurnaceTickStats {
            processed: 42,
            ..FurnaceTickStats::default()
        }
    }
}

fn entity(id: u64) -> EntityState {
    EntityState {
        entity_id: id,
        type_raw_id: RawId::new(0),
        pos: [0.0; 3],
        yaw: 0.0,
        pitch: 0.0,
        alive: true,
    }
}

#[test]
fn facade_behavior_registry_and_remove_plugin_rollback() {
    let sdk = CoreSdk::new();
    let plugin = PluginId::new("acme.ai");
    let base = Arc::new(CountingBehavior {
        calls: AtomicUsize::new(0),
    });
    let wrap = Arc::new(CountingBehavior {
        calls: AtomicUsize::new(0),
    });
    let target = RawId::new(4);

    sdk.register_behavior(
        &plugin,
        target,
        SlotKind::Tick,
        BehaviorOp::Replace,
        priority::PLUGIN_DEFAULT,
        base.clone(),
    )
    .unwrap();
    sdk.register_behavior(
        &plugin,
        target,
        SlotKind::Tick,
        BehaviorOp::Wrap,
        priority::PLUGIN_DEFAULT + 1,
        wrap.clone(),
    )
    .unwrap();
    assert!(sdk.flat_behaviors().is_empty());

    let resolution = sdk.resolve_behaviors();
    assert!(resolution.diagnostics.is_empty());
    assert_eq!(resolution.table.populated_count(), 1);
    let flat = sdk.flat_behaviors();
    assert_eq!(flat.generation(), resolution.table.generation());

    let mut commands = CommandBuffer::new();
    let mut ctx = BehaviorCtx::new(0, &mut commands);
    let mut entities = vec![entity(1), entity(2)];
    assert!(flat.dispatch_tick(target, &mut ctx, &mut entities));
    assert_eq!(base.calls.load(Ordering::SeqCst), 1);
    assert_eq!(wrap.calls.load(Ordering::SeqCst), 1);
    assert_eq!(entities[0].yaw, 2.0);

    // 能力清单校验注册表写入。
    let denied = Capabilities::default();
    assert!(matches!(
        sdk.register_entry(&plugin, RegistryKind::Entity, "acme:zombie", &denied),
        Err(CoreError::RegistryWriteDenied(_))
    ));
    let allowed = Capabilities {
        registry_write: vec!["acme:*".to_string()],
        ..Capabilities::default()
    };
    let raw_id = sdk
        .register_entry(&plugin, RegistryKind::Entity, "acme:zombie", &allowed)
        .unwrap();
    assert_eq!(raw_id, RawId(0));
    assert_eq!(
        sdk.registry_entry(RegistryKind::Entity, raw_id).unwrap().key,
        "acme:zombie"
    );
    assert_eq!(sdk.registry_raw_id(RegistryKind::Entity, "acme:zombie"), Some(raw_id));
    sdk.freeze_registries();
    assert!(sdk.registries_frozen());

    // 回滚：移除行为槽并重新拍平；注册表条目按只追加语义保留。
    assert_eq!(sdk.remove_plugin(&plugin), 2);
    assert!(sdk.flat_behaviors().is_empty());
    let mut ctx = BehaviorCtx::new(1, &mut commands);
    assert!(!sdk.flat_behaviors().dispatch_tick(target, &mut ctx, &mut entities));
    assert_eq!(sdk.registry_len(RegistryKind::Entity), 1);
}

#[test]
fn facade_engine_middleware_differential_fallback_and_furnace_rollback() {
    let sdk = CoreSdk::new();
    let plugin = PluginId::new("acme.redstone");
    let middleware = Arc::new(DedupMiddleware {
        seen: AtomicUsize::new(0),
    });
    sdk.add_redstone_middleware(&plugin, middleware.clone());

    // 默认引擎是 Noop；切换优化引擎并进入差分/优化档。
    sdk.switch_redstone_engine(&plugin, Arc::new(PowerEngine(15)), EngineMode::Optimized);
    let mut region = RedstoneRegion {
        changes: vec![RedstoneChange {
            pos: BlockPos { x: 1, y: 2, z: 3 },
            old_state: 0,
            new_state: 1,
        }],
        scheduled: vec![
            ScheduledRedstoneTick {
                pos: BlockPos { x: 1, y: 0, z: 0 },
                delay: 1,
                priority: 0,
            },
            ScheduledRedstoneTick {
                pos: BlockPos { x: 1, y: 0, z: 0 },
                delay: 1,
                priority: 0,
            },
        ],
        signals: Vec::new(),
    };
    sdk.tick_redstone(&mut region);
    assert_eq!(region.scheduled.len(), 1);
    assert_eq!(middleware.seen.load(Ordering::SeqCst), 1);
    assert_eq!(region.signals.len(), 1);
    assert_eq!(region.signals[0].power, 15);
    assert_eq!(sdk.redstone_mode(), EngineMode::Optimized);
    assert_eq!(sdk.redstone_generation(), 2);
    assert_eq!(sdk.redstone_middleware_count(), 1);

    let diff = sdk.differential_redstone(&region);
    // 参考引擎为 Noop，因此差分应报告 Mismatch。
    assert!(matches!(diff, qexed_kernel::DifferentialOutcome::Mismatch { .. }));

    // 替换熔炉批处理器。
    sdk.set_furnace_batch(&plugin, Arc::new(CustomFurnaceBatch));
    let mut commands = CommandBuffer::new();
    let mut ctx = BehaviorCtx::new(0, &mut commands);
    let mut furnaces = vec![FurnaceState::default(); 1];
    let stats = sdk.tick_furnaces(&mut ctx, &mut furnaces);
    assert_eq!(stats.processed, 42);

    // 回滚：中间件移除 + 引擎回退 + 熔炉批处理器恢复默认。
    assert_eq!(sdk.remove_plugin(&plugin), 3);
    assert_eq!(sdk.redstone_middleware_count(), 0);
    assert_eq!(sdk.redstone_mode(), EngineMode::Compatibility);
    assert_eq!(sdk.redstone_fallback_activations(), 1);
    let mut ctx = BehaviorCtx::new(1, &mut commands);
    let stats = sdk.tick_furnaces(&mut ctx, &mut furnaces);
    assert_eq!(stats.processed, 0);

    // ABI 与命令缓冲的常规组合。
    let bytes = encode_blocks(&[qexed_sdk_core::BlockState {
        pos: BlockPos { x: 1, y: 2, z: 3 },
        state: 7,
        active: true,
    }]);
    let decoded = decode_blocks(&bytes).unwrap();
    assert_eq!(decoded.len(), 1);
    assert_eq!(
        BlockRecord::from_state(&decoded[0]).to_state(),
        decoded[0]
    );
    commands.push(CoreCommand::SetBlock {
        pos: BlockPos { x: 1, y: 2, z: 3 },
        state: 7,
    });
    assert_eq!(commands.len(), 1);
    assert_eq!(commands.apply(|_, _| {}), 1);
}

struct TaggedChunkSource(&'static str);

impl qexed_kernel::ChunkSource for TaggedChunkSource {
    fn generate_chunk(&self, x: i32, z: i32) -> Result<Vec<u8>, String> {
        Ok(format!("{}:{x},{z}", self.0).into_bytes())
    }
}

#[test]
fn facade_chunk_engine_install_switch_and_fallback() {
    let sdk = CoreSdk::new();
    let vanilla = PluginId::new("qexed.world.vanilla");
    let optimizer = PluginId::new("acme.fast_chunk");

    sdk.install_chunk(
        &vanilla,
        Arc::new(TaggedChunkSource("vanilla")),
        EngineMode::Compatibility,
    );
    assert_eq!(sdk.chunk_mode(), EngineMode::Compatibility);
    assert_eq!(sdk.generate_chunk(1, 2).unwrap(), b"vanilla:1,2");
    assert_eq!(sdk.generate_chunks(&[(0, 0)]).unwrap(), vec![b"vanilla:0,0".to_vec()]);
    assert_eq!(sdk.chunk_fallback().generate_chunk(0, 0).unwrap(), b"vanilla:0,0");

    // 优化插件热切换主引擎，回退仍为原版。
    sdk.switch_chunk(
        &optimizer,
        Arc::new(TaggedChunkSource("optimized")),
        EngineMode::Optimized,
    );
    assert_eq!(sdk.chunk_mode(), EngineMode::Optimized);
    assert_eq!(sdk.generate_chunk(1, 2).unwrap(), b"optimized:1,2");
    assert_eq!(sdk.chunk_fallback().generate_chunk(1, 2).unwrap(), b"vanilla:1,2");

    // 优化插件卸载 → 自动回退原版地形。
    assert_eq!(sdk.remove_plugin(&optimizer), 1);
    assert_eq!(sdk.chunk_mode(), EngineMode::Compatibility);
    assert_eq!(sdk.chunk_fallback_activations(), 1);
    assert_eq!(sdk.generate_chunk(1, 2).unwrap(), b"vanilla:1,2");

    // 默认原版插件自身卸载 → 引擎回到空操作默认。
    assert_eq!(sdk.remove_plugin(&vanilla), 1);
    assert!(sdk.generate_chunk(1, 2).is_err());
}
