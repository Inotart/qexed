//! `CoreSdk` 门面集成测试：行为拍平/回滚、注册表能力校验、引擎中间件与差分、熔炉批处理。

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use qexed_kernel::{
    BlockPos, Capabilities, EngineMode, EntityState, PluginId, RawId, RedstoneChange,
    RedstoneEngine, RedstoneMiddleware, RedstoneRegion, ScheduledRedstoneTick, SignalChange,
    WorldChunkMode, WorldCreateRequest, WorldDescriptor, WorldPersistence, WorldSource,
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

struct MultiDimChunkSource;

impl qexed_kernel::ChunkSource for MultiDimChunkSource {
    fn generate_chunk(&self, x: i32, z: i32) -> Result<Vec<u8>, String> {
        Ok(format!("default:{x},{z}").into_bytes())
    }

    fn generate_chunk_in(&self, dimension: &str, x: i32, z: i32) -> Result<Vec<u8>, String> {
        Ok(format!("{dimension}:{x},{z}").into_bytes())
    }

    fn worlds(&self) -> Vec<WorldDescriptor> {
        vec![
            WorldDescriptor::vanilla("minecraft:overworld", "minecraft:normal", -64, 384, 63),
            WorldDescriptor::vanilla("minecraft:the_nether", "minecraft:normal", 0, 256, 32),
        ]
    }
}

struct SyncWorldSource {
    chunks: Mutex<HashMap<(String, i32, i32), Vec<u8>>>,
    unloaded: Mutex<Vec<(String, i32, i32)>>,
}

impl SyncWorldSource {
    fn new() -> Self {
        Self {
            chunks: Mutex::new(HashMap::new()),
            unloaded: Mutex::new(Vec::new()),
        }
    }

    fn unloaded_count(&self) -> usize {
        self.unloaded.lock().unwrap().len()
    }
}

impl WorldSource for SyncWorldSource {
    fn generate_chunk(&self, dimension: &str, x: i32, z: i32) -> Result<Vec<u8>, String> {
        Ok(format!("custom:{dimension}:{x},{z}").into_bytes())
    }

    fn generate_chunks(
        &self,
        dimension: &str,
        targets: &[(i32, i32)],
    ) -> Result<Vec<Vec<u8>>, String> {
        Ok(targets
            .iter()
            .map(|&(x, z)| format!("batch:{dimension}:{x},{z}").into_bytes())
            .collect())
    }

    fn load_chunk(&self, dimension: &str, x: i32, z: i32) -> Result<Option<Vec<u8>>, String> {
        Ok(self
            .chunks
            .lock()
            .unwrap()
            .get(&(dimension.to_string(), x, z))
            .cloned())
    }

    fn save_chunk(
        &self,
        dimension: &str,
        x: i32,
        z: i32,
        data: &[u8],
    ) -> Result<(), String> {
        self.chunks
            .lock()
            .unwrap()
            .insert((dimension.to_string(), x, z), data.to_vec());
        Ok(())
    }

    fn unload_chunk(&self, dimension: &str, x: i32, z: i32) -> Result<(), String> {
        self.chunks
            .lock()
            .unwrap()
            .remove(&(dimension.to_string(), x, z));
        self.unloaded
            .lock()
            .unwrap()
            .push((dimension.to_string(), x, z));
        Ok(())
    }
}

#[test]
fn facade_multi_world_routing_and_custom_world_rollback() {
    let sdk = CoreSdk::new();
    let vanilla = PluginId::new("qexed.world.vanilla");
    let custom_plugin = PluginId::new("acme.worlds");

    // 区块引擎声明多维度：按维度路由，旧接口保持默认维度。
    sdk.install_chunk(
        &vanilla,
        Arc::new(MultiDimChunkSource),
        EngineMode::Compatibility,
    );
    assert_eq!(sdk.generate_chunk(1, 2).unwrap(), b"default:1,2");
    assert_eq!(
        sdk.generate_chunk_in("minecraft:the_nether", 1, 2).unwrap(),
        b"minecraft:the_nether:1,2"
    );
    assert_eq!(
        sdk.generate_chunks_in("minecraft:overworld", &[(0, 0), (2, 2)]).unwrap(),
        vec![b"minecraft:overworld:0,0".to_vec(), b"minecraft:overworld:2,2".to_vec()]
    );
    let worlds = sdk.worlds();
    assert_eq!(worlds.len(), 2);
    assert_eq!(sdk.world("minecraft:the_nether").unwrap().min_y, 0);
    assert_eq!(sdk.world("minecraft:the_nether").unwrap().sea_level, 32);
    assert!(sdk.supports_dimension("minecraft:the_nether"));
    assert!(!sdk.supports_dimension("acme:arena"));
    assert!(sdk.load_chunk("minecraft:overworld", 0, 0).is_err());

    // 插件自定义同步世界：生成/批量/保存/读取/卸载全部同步完成。
    let source = Arc::new(SyncWorldSource::new());
    let arena = WorldDescriptor::custom("acme:arena", "acme:arena").with_bounds(0, 256, 64);
    assert!(arena.is_synchronous());
    sdk.register_world(&custom_plugin, arena.clone(), source.clone())
        .unwrap();
    assert_eq!(sdk.registered_worlds(), vec![arena.clone()]);
    assert!(sdk
        .worlds()
        .iter()
        .any(|world| world.dimension == "acme:arena" && world.custom));
    assert_eq!(sdk.world("acme:arena").unwrap(), arena);
    assert!(sdk.supports_dimension("acme:arena"));
    assert_eq!(
        sdk.generate_chunk_in("acme:arena", 3, 4).unwrap(),
        b"custom:acme:arena:3,4"
    );
    assert_eq!(
        sdk.generate_chunks_in("acme:arena", &[(0, 0), (1, 1)]).unwrap(),
        vec![b"batch:acme:arena:0,0".to_vec(), b"batch:acme:arena:1,1".to_vec()]
    );
    assert_eq!(sdk.load_chunk("acme:arena", 3, 4).unwrap(), None);
    sdk.save_chunk("acme:arena", 3, 4, b"saved").unwrap();
    assert_eq!(
        sdk.load_chunk("acme:arena", 3, 4).unwrap(),
        Some(b"saved".to_vec())
    );
    sdk.unload_chunk("acme:arena", 3, 4).unwrap();
    assert_eq!(sdk.load_chunk("acme:arena", 3, 4).unwrap(), None);
    assert_eq!(source.unloaded_count(), 1);

    // 校验：重复维度、非同步模式、空维度被拒绝。
    assert!(matches!(
        sdk.register_world(&custom_plugin, arena.clone(), source.clone()),
        Err(CoreError::InvalidWorld(_))
    ));
    let async_world = WorldDescriptor::custom("acme:async", "acme:async")
        .with_chunk_mode(WorldChunkMode::Asynchronous);
    assert!(matches!(
        sdk.register_world(&custom_plugin, async_world, source.clone()),
        Err(CoreError::InvalidWorld(_))
    ));
    let empty = WorldDescriptor::custom("  ", "acme:empty");
    assert!(matches!(
        sdk.register_world(&custom_plugin, empty, source.clone()),
        Err(CoreError::InvalidWorld(_))
    ));

    // 显式注销后回落到区块引擎。
    assert!(sdk.unregister_world("acme:arena"));
    assert!(!sdk.unregister_world("acme:arena"));
    assert!(!sdk.supports_dimension("acme:arena"));
    assert_eq!(
        sdk.generate_chunk_in("acme:arena", 3, 4).unwrap(),
        b"acme:arena:3,4"
    );

    // 插件清理自动注销归属自定义世界。
    sdk.register_world(&custom_plugin, arena.clone(), source.clone())
        .unwrap();
    assert_eq!(sdk.remove_plugin(&custom_plugin), 1);
    assert!(sdk.registered_worlds().is_empty());
    assert_eq!(
        sdk.generate_chunk_in("acme:arena", 3, 4).unwrap(),
        b"acme:arena:3,4"
    );

    // 退出清理兜底清空自定义世界。
    sdk.register_world(&custom_plugin, arena, source).unwrap();
    sdk.clear_runtime();
    assert!(sdk.registered_worlds().is_empty());
    assert!(sdk.load_chunk("acme:arena", 0, 0).is_err());
}

#[test]
fn facade_temporary_world_lifecycle_and_host_memory_storage() {
    let sdk = CoreSdk::new();
    let vanilla = PluginId::new("qexed.world.vanilla");
    let minigame = PluginId::new("acme.minigame");
    sdk.install_chunk(
        &vanilla,
        Arc::new(MultiDimChunkSource),
        EngineMode::Compatibility,
    );

    // 临时世界无自定义源：生成复用区块引擎的 overworld 维度，保存只进宿主内存。
    let descriptor = sdk
        .create_world(
            &minigame,
            WorldCreateRequest::temporary(WorldDescriptor::temporary(
                "acme:arena",
                "minecraft:normal",
            ))
            .generated_from("minecraft:overworld"),
        )
        .unwrap();
    assert!(descriptor.is_temporary());
    assert_eq!(
        sdk.world("acme:arena").unwrap().persistence,
        WorldPersistence::Temporary
    );
    assert!(sdk.supports_dimension("acme:arena"));
    assert_eq!(
        sdk.generate_chunk_in("acme:arena", 1, 2).unwrap(),
        b"minecraft:overworld:1,2"
    );
    assert_eq!(
        sdk.generate_chunks_in("acme:arena", &[(0, 0), (1, 1)]).unwrap(),
        vec![b"minecraft:overworld:0,0".to_vec(), b"minecraft:overworld:1,1".to_vec()]
    );
    assert_eq!(sdk.load_chunk("acme:arena", 1, 2).unwrap(), None);
    sdk.save_chunk("acme:arena", 1, 2, b"edited").unwrap();
    assert_eq!(
        sdk.load_chunk("acme:arena", 1, 2).unwrap(),
        Some(b"edited".to_vec())
    );
    // 生成仍返回引擎地形；读取返回内存覆盖。
    assert_eq!(
        sdk.generate_chunk_in("acme:arena", 1, 2).unwrap(),
        b"minecraft:overworld:1,2"
    );
    assert_eq!(sdk.reset_temporary_world("acme:arena").unwrap(), 1);
    assert_eq!(sdk.load_chunk("acme:arena", 1, 2).unwrap(), None);

    sdk.save_chunk("acme:arena", 0, 0, b"a1").unwrap();
    sdk.save_chunk("acme:arena", 1, 1, b"a2").unwrap();
    sdk.unload_chunk("acme:arena", 0, 0).unwrap();
    assert_eq!(sdk.load_chunk("acme:arena", 0, 0).unwrap(), None);
    assert_eq!(
        sdk.load_chunk("acme:arena", 1, 1).unwrap(),
        Some(b"a2".to_vec())
    );

    // 删除临时世界：注销并丢弃内存区块，维度回落到区块引擎。
    assert!(sdk.delete_world("acme:arena"));
    assert!(!sdk.delete_world("acme:arena"));
    assert!(sdk.world("acme:arena").is_none());
    assert!(sdk.load_chunk("acme:arena", 1, 1).is_err());
    assert_eq!(
        sdk.generate_chunk_in("acme:arena", 1, 2).unwrap(),
        b"acme:arena:1,2"
    );

    // 临时世界 + 自定义源：save 只写宿主内存，不落源；unload 同步通知源。
    let source = Arc::new(SyncWorldSource::new());
    let with_source = sdk
        .create_world(
            &minigame,
            WorldCreateRequest::temporary(WorldDescriptor::temporary(
                "acme:temp",
                "acme:temp",
            ))
            .with_source(source.clone()),
        )
        .unwrap();
    assert!(with_source.is_temporary());
    assert_eq!(
        sdk.generate_chunk_in("acme:temp", 2, 3).unwrap(),
        b"custom:acme:temp:2,3"
    );
    sdk.save_chunk("acme:temp", 2, 3, b"memory").unwrap();
    assert_eq!(
        sdk.load_chunk("acme:temp", 2, 3).unwrap(),
        Some(b"memory".to_vec())
    );
    assert_eq!(source.unloaded_count(), 0);
    assert_eq!(sdk.reset_temporary_world("acme:temp").unwrap(), 1);
    sdk.unload_chunk("acme:temp", 2, 3).unwrap();
    assert_eq!(source.unloaded_count(), 1);
    assert_eq!(sdk.reset_temporary_world("acme:temp").unwrap(), 0);

    // create_temporary_world 便捷入口（默认以自身维度请求引擎生成）。
    let second = sdk
        .create_temporary_world(
            &minigame,
            WorldDescriptor::temporary("acme:reset", "minecraft:normal"),
        )
        .unwrap();
    assert!(second.is_temporary());
    assert_eq!(
        sdk.generate_chunk_in("acme:reset", 0, 0).unwrap(),
        b"acme:reset:0,0"
    );
    assert_eq!(sdk.reset_temporary_world("acme:reset").unwrap(), 0);

    // 校验：持久世界缺源、非同步、重复维度、非临时描述符走临时入口、非临时 reset。
    assert!(matches!(
        sdk.create_world(
            &minigame,
            WorldCreateRequest::temporary(WorldDescriptor::custom("acme:persist", "x"))
        ),
        Err(CoreError::InvalidWorld(_))
    ));
    let async_temp = WorldDescriptor::temporary("acme:async_temp", "x")
        .with_chunk_mode(WorldChunkMode::Asynchronous);
    assert!(matches!(
        sdk.create_world(&minigame, WorldCreateRequest::temporary(async_temp)),
        Err(CoreError::InvalidWorld(_))
    ));
    assert!(matches!(
        sdk.create_temporary_world(&minigame, WorldDescriptor::custom("acme:not_temp", "x")),
        Err(CoreError::InvalidWorld(_))
    ));
    assert!(matches!(
        sdk.create_temporary_world(
            &minigame,
            WorldDescriptor::temporary("acme:temp", "x")
        ),
        Err(CoreError::InvalidWorld(_))
    ));
    assert!(sdk.reset_temporary_world("minecraft:overworld").is_err());
    assert!(sdk.reset_temporary_world("acme:missing").is_err());

    // 插件清理自动注销其全部临时世界。
    assert_eq!(sdk.remove_plugin(&minigame), 2);
    assert!(sdk.registered_worlds().is_empty());
    assert!(sdk.world("acme:temp").is_none());
    assert!(sdk.load_chunk("acme:temp", 2, 3).is_err());
}

#[test]
fn facade_remote_service_routing_and_cleanup() {
    use qexed_sdk_core::RemoteService;

    struct EchoService {
        calls: AtomicUsize,
        events: Mutex<Vec<String>>,
    }

    impl RemoteService for EchoService {
        fn call(&self, method: &str, payload: &[u8]) -> Result<Vec<u8>, String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            match method {
                "echo" => Ok(payload.to_vec()),
                "hello" => {
                    let mut out = b"hello:".to_vec();
                    out.extend_from_slice(payload);
                    Ok(out)
                }
                "fail" => Err("boom".to_string()),
                other => Err(format!("unknown method `{other}`")),
            }
        }

        fn notify(&self, event: &str, payload: &[u8]) -> Result<(), String> {
            self.events
                .lock()
                .unwrap()
                .push(format!("{event}:{}", String::from_utf8_lossy(payload)));
            Ok(())
        }

        fn methods(&self) -> Vec<String> {
            vec!["echo".to_string(), "hello".to_string(), "fail".to_string()]
        }
    }

    let sdk = CoreSdk::new();
    let provider = PluginId::new("acme.remote");
    let other = PluginId::new("acme.other");
    let service = Arc::new(EchoService {
        calls: AtomicUsize::new(0),
        events: Mutex::new(Vec::new()),
    });

    sdk.register_remote_service(&provider, "acme.remote", service.clone())
        .unwrap();
    assert_eq!(sdk.registered_remote_services(), vec!["acme.remote".to_string()]);
    assert_eq!(
        sdk.remote_methods("acme.remote").unwrap(),
        vec!["echo".to_string(), "hello".to_string(), "fail".to_string()]
    );
    assert_eq!(sdk.call_remote("acme.remote", "echo", b"ping").unwrap(), b"ping");
    assert_eq!(
        sdk.call_remote("acme.remote", "hello", b"world").unwrap(),
        b"hello:world"
    );
    assert_eq!(sdk.call_remote("acme.remote", "fail", b"").unwrap_err(), "boom");
    assert!(sdk.call_remote("acme.remote", "missing", b"").is_err());
    assert!(sdk.call_remote("acme.missing", "echo", b"").is_err());
    sdk.notify_remote("acme.remote", "tick", b"1").unwrap();
    assert_eq!(*service.events.lock().unwrap(), vec!["tick:1".to_string()]);
    assert_eq!(service.calls.load(Ordering::SeqCst), 4);

    // 校验：空名称、重复名称。
    assert!(matches!(
        sdk.register_remote_service(&other, "  ", service.clone()),
        Err(CoreError::InvalidRemoteService(_))
    ));
    assert!(matches!(
        sdk.register_remote_service(&other, "acme.remote", service.clone()),
        Err(CoreError::InvalidRemoteService(_))
    ));
    let second = Arc::new(EchoService {
        calls: AtomicUsize::new(0),
        events: Mutex::new(Vec::new()),
    });
    sdk.register_remote_service(&other, "acme.second", second).unwrap();
    assert_eq!(sdk.registered_remote_services().len(), 2);

    // 插件清理只注销归属服务；名称释放后可重新注册。
    sdk.unregister_remote_service("acme.nothing");
    assert!(sdk.unregister_remote_service("acme.second"));
    assert!(sdk.remote_service("acme.second").is_err());
    assert_eq!(sdk.registered_remote_services(), vec!["acme.remote".to_string()]);
    sdk.register_remote_service(&other, "acme.second", service.clone())
        .unwrap();
    assert_eq!(sdk.remove_plugin(&other), 1);
    assert_eq!(sdk.registered_remote_services(), vec!["acme.remote".to_string()]);
    assert!(sdk.call_remote("acme.second", "echo", b"").is_err());

    // 退出清理兜底清空远程服务。
    sdk.clear_runtime();
    assert!(sdk.registered_remote_services().is_empty());
    assert!(sdk.call_remote("acme.remote", "echo", b"x").is_err());
}
