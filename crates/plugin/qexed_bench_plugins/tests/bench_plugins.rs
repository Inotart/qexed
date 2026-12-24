//! 基准插件集成测试：经 `PluginManager` 加载/启用/清理，验证 CoreSdk 服务与三个基准生效。

use std::sync::Arc;

use qexed_bench_plugins::{
    CUSTOM_BLOCK_KEY, RedstonePlugin, ZOMBIE_TYPE_RAW_ID, ZombiePlugin,
    build_furnaces, build_region, build_zombies, furnace_manifest, redstone_manifest,
    register_builtins, run_furnace_ticks, run_zombie_ticks, zombie_manifest,
};
use qexed_kernel::{
    DamageContext, EngineMode, EntityState, PluginId, RawId, RegistrySnapshot,
};
use qexed_plugin::{PluginManager, StaticLoader};
use qexed_sdk_core::{
    BehaviorCtx, CommandBuffer, CoreSdk, RegistryEntry, RegistryKind, SlotKind,
    decode_entities_into, encode_entities_into,
};

fn setup() -> PluginManager {
    let loader = StaticLoader::new();
    register_builtins(&loader).unwrap();
    let mut manager = PluginManager::new(std::env::temp_dir().join("qexed_bench_plugins_test"));
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&manager.shared().root().join("plugins")).clone();
    assert!(
        report.is_enabled(&zombie_manifest().id)
            && report.is_enabled(&furnace_manifest().id)
            && report.is_enabled(&redstone_manifest().id),
        "report: {report:?}"
    );
    manager
}

#[test]
fn manager_exposes_core_sdk_and_benchmark_plugins_register_their_capabilities() {
    let mut manager = setup();
    let core = manager.shared().services().require::<CoreSdk>().unwrap();
    assert!(core.flat_behaviors().populated_count() >= 4);
    assert_eq!(core.registry_raw_id(RegistryKind::Block, CUSTOM_BLOCK_KEY), Some(RawId(0)));
    assert_eq!(core.redstone_mode(), EngineMode::Optimized);
    assert_eq!(core.redstone_middleware_count(), 1);
    assert_eq!(core.redstone_generation(), 2);

    // 示例插件未加载时 HookRegistry 为空，CoreSdk 已由基准插件填充。
    assert!(manager.hooks().is_empty());
    assert_eq!(manager.core().redstone_middleware_count(), 1);

    let errors = manager.shutdown();
    assert!(errors.is_empty(), "shutdown errors: {errors:?}");
    assert!(core.flat_behaviors().is_empty());
    assert_eq!(core.redstone_middleware_count(), 0);
    assert_eq!(core.redstone_mode(), EngineMode::Compatibility);
    assert_eq!(core.redstone_fallback_activations(), 1);
    // 注册表条目按只追加语义保留。
    assert_eq!(core.registry_len(RegistryKind::Block), 1);
}

#[test]
fn zombie_behavior_batch_and_abi_zero_copy_roundtrip() {
    let mut manager = setup();
    let core = manager.core();
    let flat = core.flat_behaviors();
    assert!(flat.slot(ZOMBIE_TYPE_RAW_ID, SlotKind::Spawn).unwrap().is_enabled());
    assert!(flat.slot(ZOMBIE_TYPE_RAW_ID, SlotKind::Tick).unwrap().is_enabled());
    assert!(flat.slot(ZOMBIE_TYPE_RAW_ID, SlotKind::Damage).unwrap().is_enabled());
    assert!(flat.slot(ZOMBIE_TYPE_RAW_ID, SlotKind::TargetSelect).unwrap().is_enabled());

    let mut zombies = build_zombies(100);
    let mut commands = CommandBuffer::new();
    let mut ctx = BehaviorCtx::new(0, &mut commands);
    flat.dispatch_spawn(ZOMBIE_TYPE_RAW_ID, &mut ctx, &mut zombies[0]);
    assert!(zombies[0].alive);
    flat.dispatch_target_select(ZOMBIE_TYPE_RAW_ID, &mut ctx, &mut zombies[0]);

    let mut damage = DamageContext {
        amount: 4.0,
        source_raw_id: RawId(0),
        flags: 0,
        cancelled: false,
    };
    flat.dispatch_damage(ZOMBIE_TYPE_RAW_ID, &mut ctx, &mut zombies[1], &mut damage);
    assert!(!zombies[1].alive);
    zombies[1].alive = true;

    let distance_before = (zombies[0].pos[0] - 0.0).abs() + (zombies[0].pos[2] - 0.0).abs();
    let applied = run_zombie_ticks(&core, 600, &mut zombies[..99]);
    let distance_after = (zombies[0].pos[0] - 0.0).abs() + (zombies[0].pos[2] - 0.0).abs();
    assert!(distance_after < distance_before, "zombies should move toward target");
    assert!(applied > 0, "some zombies should reach attack range");

    // 10k 实体批量 ABI 往返 + 缓冲复用。
    let batch = build_zombies(10_000);
    let mut bytes = Vec::new();
    let mut decoded: Vec<EntityState> = Vec::new();
    encode_entities_into(&mut bytes, &batch);
    assert_eq!(bytes.len(), 16 + 10_000 * 96);
    decode_entities_into(&bytes, &mut decoded).unwrap();
    assert_eq!(decoded, batch);
    let capacity = decoded.capacity();
    encode_entities_into(&mut bytes, &batch);
    decode_entities_into(&bytes, &mut decoded).unwrap();
    assert_eq!(decoded.capacity(), capacity);

    manager.shutdown();
}

#[test]
fn furnace_and_redstone_benchmark_plugins_process_batches() {
    let mut manager = setup();
    let core = manager.core();

    // 熔炉：1000 活跃 + 1000 空闲；用带活跃位图的批处理器替换 CoreSdk 默认处理器。
    let (mut states, local_batch) = build_furnaces(1_000, 1_000);
    let batch = Arc::new(local_batch);
    core.set_furnace_batch(
        &PluginId::new(furnace_manifest().id),
        batch.clone() as Arc<dyn qexed_sdk_core::BlockEntityBatch>,
    );
    let stats = run_furnace_ticks(&core, 1, &mut states);
    assert_eq!(stats.processed, 1_000);
    assert_eq!(batch.active_len(), 1_000);
    assert!(!states[1_000].dirty);

    // 红石：中间件去重 + 优化引擎输出信号 + 差分对比 Noop 参考引擎。
    let redstone_plugin = RedstonePlugin::new();
    let owner = PluginId::new(redstone_manifest().id);
    core.add_redstone_middleware(&owner, redstone_plugin.middleware());
    core.switch_redstone_engine(&owner, redstone_plugin.engine(), EngineMode::Optimized);
    let mut region = build_region(64);
    assert_eq!(region.scheduled.len(), 64);
    core.tick_redstone(&mut region);
    assert!(region.scheduled.is_empty());
    assert_eq!(region.signals.len(), 32);
    // 2 个中间件：插件加载时注册的 DedupMiddleware + 此处追加的实例。
    assert_eq!(core.redstone_middleware_count(), 2);
    assert_eq!(core.redstone_mode(), EngineMode::Optimized);
    assert!(matches!(
        core.differential_redstone(&build_region(16)),
        qexed_kernel::DifferentialOutcome::Mismatch { .. }
    ));

    // 注册表快照与 RawId 直接查表。
    let snapshot: RegistrySnapshot<RegistryEntry> = core.registry_snapshot(RegistryKind::Block);
    assert_eq!(
        snapshot.get(RawId(0)).unwrap().key,
        CUSTOM_BLOCK_KEY
    );

    let errors = manager.shutdown();
    assert!(errors.is_empty());
    // 退出清理恢复默认引擎/中间件/熔炉批处理器。
    assert_eq!(core.redstone_middleware_count(), 0);
    assert_eq!(core.redstone_mode(), EngineMode::Compatibility);
    let mut commands = CommandBuffer::new();
    let mut ctx = BehaviorCtx::new(0, &mut commands);
    let stats = core.tick_furnaces(&mut ctx, &mut states);
    assert_eq!(stats.processed, 0);

    let _ = ZombiePlugin::new();
    let _ = RedstonePlugin::new();
}
