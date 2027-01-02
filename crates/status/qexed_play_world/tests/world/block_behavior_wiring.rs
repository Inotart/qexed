//! `qexed_block_behavior` 接入 `qexed_play_world` 的接线与零回归测试。
//!
//! 覆盖：注册/顶替/卸载恢复、放置/破坏/计划刻分发、空注册表零回归、
//! `BlockAddress` 越界拒绝、静态状态表只读不变。

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use qexed_block_behavior::{
    BehaviorAction, BehaviorContext, BehaviorOutcome, BlockAddress, BlockBehavior, BrokenEvent,
    ContextError, Direction, Hand, ItemSlotRef, OutputEvent, PlaceSource, PlacedEvent, PowerQuery,
    ScheduledTick, ScheduledTickEvent, StateUpdateFlags, UseEvent, static_facts, STATE_COUNT,
};
use qexed_play_world::{
    dimension::OVERWORLD,
    nbt_chunk::ChunkData,
    registry::AIR_STATE_ID,
    world::{actor_handle_for, item_slot_handle_for},
    PlayWorld, BlockEntity, PlayerSession, Registry,
};
use qexed_sdk_core::CoreSdk;
use bytes::BytesMut;

fn air_chunk_nbt(cx: i32, cz: i32) -> Vec<u8> {
    let mut root = std::collections::HashMap::new();
    root.insert("xPos".to_string(), qexed_nbt::Tag::Int(cx));
    root.insert("zPos".to_string(), qexed_nbt::Tag::Int(cz));
    root.insert(
        "sections".to_string(),
        qexed_nbt::Tag::List(
            qexed_nbt::ListHeader {
                tag_id: 0x0a,
                length: 0,
            },
            Vec::new().into(),
        ),
    );
    qexed_nbt::named::to_vec("", &qexed_nbt::Tag::Compound(root.into())).unwrap()
}

fn test_world() -> Arc<PlayWorld> {
    let world = PlayWorld::with_view_radius(CoreSdk::default(), 0);
    for cx in -1..=1 {
        for cz in -1..=1 {
            let data = ChunkData::from_nbt(&air_chunk_nbt(cx, cz), world.registry()).unwrap();
            world.insert_chunk_for_tests(OVERWORLD, cx, cz, data);
        }
    }
    world
}

fn stone_state(world: &PlayWorld) -> u32 {
    world.registry().block_state_id("minecraft:stone").unwrap()
}

fn dirt_state(world: &PlayWorld) -> u32 {
    world.registry().block_state_id("minecraft:dirt").unwrap()
}

#[derive(Default)]
struct RecordingState {
    placed: AtomicUsize,
    broken: AtomicUsize,
    scheduled: AtomicUsize,
    used: AtomicUsize,
    payloads: Mutex<Vec<u32>>,
}

struct RecordingBehavior {
    tag: &'static str,
    state: Arc<RecordingState>,
    next_state: u32,
    schedule_tick: u64,
}

impl BlockBehavior for RecordingBehavior {
    fn on_placed(
        &self,
        _ctx: &dyn qexed_block_behavior::BlockContext,
        event: &PlacedEvent,
    ) -> BehaviorOutcome {
        self.state.placed.fetch_add(1, Ordering::Relaxed);
        BehaviorOutcome::default()
            .with_action(BehaviorAction::SetState {
                address: event.base.address,
                state_id: self.next_state,
                flags: StateUpdateFlags::ALL,
            })
            .with_tick(ScheduledTick::new(
                self.schedule_tick,
                0,
                0,
                event.base.address,
                event.base.state_id,
                42,
            ))
    }

    fn on_broken(
        &self,
        _ctx: &dyn qexed_block_behavior::BlockContext,
        _event: &BrokenEvent,
    ) -> BehaviorOutcome {
        self.state.broken.fetch_add(1, Ordering::Relaxed);
        BehaviorOutcome::handled()
    }

    fn on_use(
        &self,
        _ctx: &dyn qexed_block_behavior::BlockContext,
        _event: &UseEvent,
    ) -> BehaviorOutcome {
        self.state.used.fetch_add(1, Ordering::Relaxed);
        BehaviorOutcome::handled()
    }

    fn on_scheduled_tick(
        &self,
        _ctx: &dyn qexed_block_behavior::BlockContext,
        event: &ScheduledTickEvent,
    ) -> BehaviorOutcome {
        self.state.scheduled.fetch_add(1, Ordering::Relaxed);
        self.state
            .payloads
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(event.payload);
        BehaviorOutcome::default()
            .with_action(BehaviorAction::Output(OutputEvent::particles(
                event.base.address,
                "minecraft:smoke",
                3,
            )))
            .with_action(BehaviorAction::EmitCommand {
                address: event.base.address,
                command: format!("say {} tick", self.tag),
                source: qexed_block_behavior::CommandSource::Script,
            })
    }
}

fn placed_event(address: BlockAddress, state_id: u32, tick: u64) -> PlacedEvent {
    PlacedEvent {
        base: BehaviorContext {
            address,
            state_id,
            tick,
            seed: 0,
        },
        previous_state_id: AIR_STATE_ID as u32,
        source: PlaceSource::World,
    }
}

fn broken_event(address: BlockAddress, state_id: u32) -> BrokenEvent {
    BrokenEvent {
        base: BehaviorContext {
            address,
            state_id,
            tick: 1,
            seed: 0,
        },
        breaker: None,
        tool_slot: None,
    }
}

fn power_query(address: BlockAddress, state_id: u32) -> PowerQuery {
    PowerQuery {
        base: BehaviorContext {
            address,
            state_id,
            tick: 1,
            seed: 0,
        },
        from: Direction::North,
    }
}

fn use_event(address: BlockAddress, state_id: u32) -> UseEvent {
    UseEvent {
        base: BehaviorContext {
            address,
            state_id,
            tick: 1,
            seed: 0,
        },
        actor: qexed_block_behavior::ActorRef::from_core_handle(1),
        hand: Hand::Main,
        face: Direction::Up,
        held_slot: ItemSlotRef::from_core_handle(1),
    }
}

#[test]
fn empty_registry_is_zero_regression() {
    let world = test_world();
    let stone = stone_state(&world);
    let addr = world.core_block_address(OVERWORLD, 8, 64, 8).unwrap();
    assert_eq!(world.registered_block_behavior_ids(), Vec::<u32>::new());

    let prev = world.set_block_in(OVERWORLD, 8, 64, 8, stone);
    assert_eq!(prev, Some(AIR_STATE_ID as u32));
    assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(stone));

    assert!(world.dispatch_block_placed(&placed_event(addr, stone, 1)).is_empty());
    assert!(world.dispatch_block_broken(&broken_event(addr, stone)).is_empty());
    assert!(world.dispatch_neighbor_changed(&qexed_block_behavior::NeighborChangedEvent {
        base: BehaviorContext {
            address: addr,
            state_id: stone,
            tick: 1,
            seed: 0,
        },
        neighbor: addr,
        neighbor_state_id: stone,
        from: Direction::Up,
    })
    .is_empty());
    assert!(world.dispatch_block_use(&use_event(addr, stone)).is_empty());
    assert!(world.dispatch_random_tick(&qexed_block_behavior::RandomTickEvent {
        base: BehaviorContext {
            address: addr,
            state_id: stone,
            tick: 1,
            seed: 0,
        },
    })
    .is_empty());
    assert!(world
        .dispatch_scheduled_tick(&ScheduledTickEvent {
            base: BehaviorContext {
                address: addr,
                state_id: stone,
                tick: 1,
                seed: 0,
            },
            priority: 0,
            payload: 1,
        })
        .is_empty());
    assert_eq!(world.dispatch_strong_power(&power_query(addr, stone)), Some(0));
    assert_eq!(world.dispatch_weak_power(&power_query(addr, stone)), Some(0));

    world.flush_block_behavior_ticks();
    assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(stone));
    assert!(world.block_behavior_outputs().is_empty());
    assert!(world.block_behavior_command_requests().is_empty());
    assert!(world.block_behavior_action_log().is_empty());
}

#[test]
fn registered_behavior_dispatches_placed_broken_and_scheduled_ticks() {
    let world = test_world();
    let stone = stone_state(&world);
    let dirt = dirt_state(&world);
    let addr = world.core_block_address(OVERWORLD, 8, 64, 8).unwrap();
    let state = Arc::new(RecordingState::default());
    world
        .register_block_behavior(
            "test:recording",
            [stone],
            Arc::new(RecordingBehavior {
                tag: "test:recording",
                state: Arc::clone(&state),
                next_state: dirt,
                schedule_tick: 2,
            }),
        )
        .expect("valid registration");
    assert_eq!(world.registered_block_behavior_ids(), vec![stone]);

    // 放置：分发并记录动作，SetState 按序真实落盘到 PlayWorld。
    let frames = world.dispatch_block_placed(&placed_event(addr, stone, 1));
    assert_eq!(state.placed.load(Ordering::Relaxed), 1);
    assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(dirt));
    assert!(!frames.is_empty());
    assert_eq!(world.block_behavior_action_log().len(), 1);

    // 破坏与交互分发。
    assert!(world.dispatch_block_broken(&broken_event(addr, stone)).is_empty());
    assert_eq!(state.broken.load(Ordering::Relaxed), 1);
    assert!(world.dispatch_block_use(&use_event(addr, stone)).is_empty());
    assert_eq!(state.used.load(Ordering::Relaxed), 1);

    // 计划刻：直接分发 + 经生产 tick 入口排空宿主队列（BroadcastFlushGuard::drop）。
    assert!(world
        .dispatch_scheduled_tick(&ScheduledTickEvent {
            base: BehaviorContext {
                address: addr,
                state_id: stone,
                tick: 2,
                seed: 0,
            },
            priority: 0,
            payload: 7,
        })
        .is_empty());
    assert_eq!(state.scheduled.load(Ordering::Relaxed), 1);
    world.schedule_behavior_tick(ScheduledTick::new(2, 0, 0, addr, stone, 99)).unwrap();
    let _ = world.on_tick_for(&uuid::Uuid::nil(), 2);
    assert_eq!(state.scheduled.load(Ordering::Relaxed), 3);
    assert_eq!(
        *state.payloads.lock().unwrap_or_else(|e| e.into_inner()),
        vec![7, 42, 99]
    );
    assert_eq!(world.block_behavior_outputs().len(), 3);
    assert_eq!(world.block_behavior_command_requests().len(), 3);
}

#[test]
fn override_and_unregister_restore_fallback() {
    let world = test_world();
    let stone = stone_state(&world);
    let dirt = dirt_state(&world);
    let addr = world.core_block_address(OVERWORLD, 8, 64, 8).unwrap();
    let lower = Arc::new(RecordingState::default());
    let upper = Arc::new(RecordingState::default());

    world
        .register_block_behavior(
            "test:lower",
            [stone],
            Arc::new(RecordingBehavior {
                tag: "test:lower",
                state: Arc::clone(&lower),
                next_state: dirt,
                schedule_tick: 2,
            }),
        )
        .unwrap();
    world
        .register_block_behavior(
            "test:upper",
            [stone],
            Arc::new(RecordingBehavior {
                tag: "test:upper",
                state: Arc::clone(&upper),
                next_state: dirt,
                schedule_tick: 2,
            }),
        )
        .unwrap();

    let _ = world.dispatch_block_placed(&placed_event(addr, stone, 1));
    assert_eq!(upper.placed.load(Ordering::Relaxed), 1);
    assert_eq!(lower.placed.load(Ordering::Relaxed), 0);

    assert_eq!(world.unregister_block_behaviors("test:upper"), vec![stone]);
    world.set_block_in(OVERWORLD, 8, 64, 8, stone);
    let _ = world.dispatch_block_placed(&placed_event(addr, stone, 1));
    assert_eq!(lower.placed.load(Ordering::Relaxed), 1);
    assert_eq!(upper.placed.load(Ordering::Relaxed), 1);

    assert_eq!(world.unregister_block_behaviors("test:lower"), vec![stone]);
    assert_eq!(world.registered_block_behavior_ids(), Vec::<u32>::new());
    world.set_block_in(OVERWORLD, 8, 64, 8, stone);
    let _ = world.dispatch_block_placed(&placed_event(addr, stone, 1));
    assert_eq!(lower.placed.load(Ordering::Relaxed), 1);
    assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(stone));
}

#[test]
fn block_address_bounds_and_static_table_are_read_only() {
    assert_eq!(STATE_COUNT, 37840);
    let world = test_world();
    let stone = stone_state(&world);
    let addr = world.core_block_address(OVERWORLD, 8, 64, 8).unwrap();
    let ctx: &dyn qexed_block_behavior::BlockContext = world.as_ref();
    let facts_before = ctx.static_facts(stone);
    assert_eq!(facts_before, static_facts(stone));
    assert!(ctx.static_facts(STATE_COUNT).is_none());

    // 越界高度、非法维度、未加载区块均被核心拒绝。
    for forged in [
        BlockAddress::from_core_validated(0, 8, 10_000, 8),
        BlockAddress::from_core_validated(99, 8, 64, 8),
        BlockAddress::from_core_validated(0, 8000, 64, 8000),
    ] {
        assert!(ctx.state_id(forged).is_none());
        assert_eq!(
            ctx.set_state_id(forged, stone, StateUpdateFlags::ALL),
            Err(ContextError::UnloadedAddress(forged))
        );
        assert_eq!(ctx.block_entity_nbt(forged), None);
        assert_eq!(
            ctx.set_block_entity_nbt(forged, b""),
            Err(ContextError::UnloadedAddress(forged))
        );
        assert_eq!(
            ctx.emit_output(OutputEvent::sound(forged, "minecraft:click")),
            Err(ContextError::OutputRejected)
        );
    }

    // 静态状态表容量外 state_id 被拒绝。
    for invalid_id in [STATE_COUNT, STATE_COUNT + 100] {
        assert_eq!(
            ctx.set_state_id(addr, invalid_id, StateUpdateFlags::ALL),
            Err(ContextError::InvalidStateId(invalid_id))
        );
        assert_eq!(
            world.schedule_behavior_tick(ScheduledTick::new(1, 0, 0, addr, invalid_id, 0)),
            Err(ContextError::InvalidStateId(invalid_id))
        );
    }

    // 通过受控上下文写入合法状态后，静态事实与状态名仍保持不变。
    assert_eq!(ctx.set_state_id(addr, stone, StateUpdateFlags::ALL), Ok(true));
    assert_eq!(ctx.state_id(addr), Some(stone));
    assert_eq!(ctx.static_facts(stone), facts_before);
    assert_eq!(Registry::get().block_state_name(stone), Some("minecraft:stone"));
}

#[test]
fn item_slot_handles_and_block_entity_nbt_are_opaque_and_bounded() {
    let world = test_world();
    let stone = stone_state(&world);
    let addr = world.core_block_address(OVERWORLD, 8, 64, 8).unwrap();
    let ctx: &dyn qexed_block_behavior::BlockContext = world.as_ref();

    // 物品栈字节与原子扣减仅经核心签发的不可变句柄访问。
    let uuid = uuid::Uuid::new_v4();
    let actor = actor_handle_for(&uuid);
    let slot = item_slot_handle_for(actor, 0);
    {
        let mut players = world.players_table_lock(&uuid);
        let mut session = PlayerSession::new("tester", world.registry());
        session.inventory.slots[0] = qexed_play_world::ItemStack::new(stone, 5);
        players.insert(uuid, session);
    }
    let bytes = ctx.item_stack_bytes(actor, slot).expect("opaque item nbt bytes");
    assert!(bytes.starts_with(b"\x0a")); // NBT Compound tag
    assert_eq!(ctx.deduct_item(actor, slot, 2), Ok(2));
    assert_eq!(
        ctx.deduct_item(actor, slot, 99),
        Err(ContextError::InsufficientItems {
            slot,
            requested: 99,
        })
    );
    let forged_actor = qexed_block_behavior::ActorRef::from_core_handle(actor.raw() ^ 1);
    assert_eq!(
        ctx.deduct_item(forged_actor, slot, 1),
        Err(ContextError::InvalidItemHandle(slot))
    );

    // 方块实体 NBT 以不透明字节往返，且坐标必须与核心签发地址一致。
    assert_eq!(ctx.set_state_id(addr, stone, StateUpdateFlags::ALL), Ok(true));
    let mut chest = BlockEntity::chest(addr.x(), addr.y(), addr.z(), 27, None);
    chest.nbt = qexed_nbt::Tag::Compound(
        std::collections::HashMap::from([(
            "CustomNote".to_string(),
            qexed_nbt::Tag::String(std::sync::Arc::from("bridge-test")),
        )])
        .into(),
    );
    let nbt = qexed_nbt::named::to_vec("", &chest.to_nbt()).unwrap();
    assert_eq!(ctx.set_block_entity_nbt(addr, &nbt), Ok(()));
    let readback = ctx.block_entity_nbt(addr).expect("block entity nbt");
    assert!(
        readback
            .windows(b"bridge-test".len())
            .any(|w| w == b"bridge-test"),
        "readback nbt missing CustomNote"
    );
    assert_eq!(
        ctx.set_block_entity_nbt(addr, b"not-nbt"),
        Err(ContextError::InvalidNbt(addr))
    );
}

/// 纯计数观测行为：不发出写回动作，用于验证生产调用点确实触达注册表。
#[derive(Default)]
struct ProductionCounters {
    placed: AtomicUsize,
    broken: AtomicUsize,
    neighbor: AtomicUsize,
    used: AtomicUsize,
    scheduled: AtomicUsize,
    strong: AtomicUsize,
}

struct ProductionBehavior(Arc<ProductionCounters>);

impl BlockBehavior for ProductionBehavior {
    fn on_placed(&self, _ctx: &dyn qexed_block_behavior::BlockContext, _event: &PlacedEvent) -> BehaviorOutcome {
        self.0.placed.fetch_add(1, Ordering::Relaxed);
        BehaviorOutcome::handled()
    }

    fn on_broken(&self, _ctx: &dyn qexed_block_behavior::BlockContext, _event: &BrokenEvent) -> BehaviorOutcome {
        self.0.broken.fetch_add(1, Ordering::Relaxed);
        BehaviorOutcome::handled()
    }

    fn on_neighbor_changed(
        &self,
        _ctx: &dyn qexed_block_behavior::BlockContext,
        _event: &qexed_block_behavior::NeighborChangedEvent,
    ) -> BehaviorOutcome {
        self.0.neighbor.fetch_add(1, Ordering::Relaxed);
        BehaviorOutcome::handled()
    }

    fn on_use(&self, _ctx: &dyn qexed_block_behavior::BlockContext, _event: &UseEvent) -> BehaviorOutcome {
        self.0.used.fetch_add(1, Ordering::Relaxed);
        BehaviorOutcome::handled()
    }

    fn on_scheduled_tick(
        &self,
        _ctx: &dyn qexed_block_behavior::BlockContext,
        _event: &ScheduledTickEvent,
    ) -> BehaviorOutcome {
        self.0.scheduled.fetch_add(1, Ordering::Relaxed);
        BehaviorOutcome::handled()
    }

    fn strong_power(&self, _ctx: &dyn qexed_block_behavior::BlockContext, _query: &PowerQuery) -> u8 {
        self.0.strong.fetch_add(1, Ordering::Relaxed);
        0
    }
}

fn inbound_frame(packet: i32, body: &[u8]) -> BytesMut {
    use qexed_play_world::codec::write_varint;
    let mut out = Vec::new();
    write_varint(&mut out, packet);
    out.extend_from_slice(body);
    BytesMut::from(&out[..])
}

fn creative_stone_frame(stone_item: u32) -> BytesMut {
    use qexed_play_world::codec::{SERVERBOUND_SET_CREATIVE_MODE_SLOT, write_varint};
    let mut body = Vec::new();
    body.extend_from_slice(&36_i16.to_be_bytes());
    write_varint(&mut body, 64);
    write_varint(&mut body, stone_item as i32);
    write_varint(&mut body, 0);
    write_varint(&mut body, 0);
    inbound_frame(SERVERBOUND_SET_CREATIVE_MODE_SLOT, &body)
}

fn move_frame(x: f64, y: f64, z: f64) -> BytesMut {
    use qexed_play_world::codec::{SERVERBOUND_MOVE_PLAYER_POS, write_varint};
    let mut body = Vec::new();
    write_varint(&mut body, SERVERBOUND_MOVE_PLAYER_POS);
    body.extend_from_slice(&x.to_be_bytes());
    body.extend_from_slice(&y.to_be_bytes());
    body.extend_from_slice(&z.to_be_bytes());
    body.push(1);
    BytesMut::from(&body[..])
}

fn player_action_frame(action: i32, pos: (i32, i32, i32), sequence: i32) -> BytesMut {
    use qexed_play_world::codec::{
        SERVERBOUND_PLAYER_ACTION, pack_block_pos, write_varint,
    };
    let mut body = Vec::new();
    write_varint(&mut body, action);
    body.extend_from_slice(&pack_block_pos(pos.0, pos.1, pos.2).to_be_bytes());
    body.push(1);
    write_varint(&mut body, sequence);
    inbound_frame(SERVERBOUND_PLAYER_ACTION, &body)
}

fn use_item_on_frame(pos: (i32, i32, i32), direction: u8, sequence: i32) -> BytesMut {
    use qexed_play_world::codec::{
        SERVERBOUND_USE_ITEM_ON, pack_block_pos, write_varint,
    };
    let mut body = Vec::new();
    write_varint(&mut body, 0);
    body.extend_from_slice(&pack_block_pos(pos.0, pos.1, pos.2).to_be_bytes());
    body.push(direction);
    for _ in 0..3 {
        body.extend_from_slice(&0.5_f32.to_bits().to_be_bytes());
    }
    body.push(0);
    body.push(0);
    write_varint(&mut body, sequence);
    inbound_frame(SERVERBOUND_USE_ITEM_ON, &body)
}

#[test]
fn production_paths_dispatch_placed_broken_use_neighbor_and_scheduled_ticks() {
    let world = test_world();
    let stone = stone_state(&world);
    let stone_item = world.registry().item_id("minecraft:stone").unwrap();
    let target = world
        .registry()
        .block_state_id("minecraft:target[power=0]")
        .unwrap();
    let target_powered = world
        .registry()
        .block_state_id("minecraft:target[power=15]")
        .unwrap();
    let wire = world
        .registry()
        .block_state_id("minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]")
        .unwrap();
    let counters = Arc::new(ProductionCounters::default());
    world
        .register_block_behavior(
            "test:production",
            [stone, target, target_powered, wire],
            Arc::new(ProductionBehavior(Arc::clone(&counters))),
        )
        .unwrap();

    let alice = uuid::Uuid::from_u128(9401);
    let _ = world.spawn_frames_for(&alice, "Alice");
    let _ = world.handle_inbound_for(&alice, &creative_stone_frame(stone_item));
    assert_eq!(
        world.session_snapshot(&alice).unwrap().inventory.slots[0],
        qexed_play_world::ItemStack::new(stone_item, 64)
    );
    let _ = world.handle_inbound_for(&alice, &move_frame(8.5, 65.0, 8.5));

    // 邻块更新（chunks.rs::set_block_in）：先在 (8,64,8) 放石头，再改 (9,64,8) 通知其邻块。
    assert_eq!(world.set_block_in(OVERWORLD, 8, 64, 8, stone), Some(AIR_STATE_ID as u32));
    let neighbor_before = counters.neighbor.load(Ordering::Relaxed);
    assert_eq!(world.set_block_in(OVERWORLD, 9, 64, 8, stone), Some(AIR_STATE_ID as u32));
    assert!(
        counters.neighbor.load(Ordering::Relaxed) > neighbor_before,
        "set_block_in must dispatch on_neighbor_changed"
    );

    // 生产破坏链路（player_action START_DESTROY + STOP_DESTROY → breaking.rs）。
    let _ = world.handle_inbound_for(&alice, &player_action_frame(0, (8, 64, 8), 1));
    let _ = world.handle_inbound_for(&alice, &player_action_frame(3, (8, 64, 8), 2));
    assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(AIR_STATE_ID as u32));
    assert_eq!(counters.broken.load(Ordering::Relaxed), 1);

    // 生产放置与交互链路（use_item_on → interact.rs）。
    let _ = world.handle_inbound_for(&alice, &use_item_on_frame((8, 63, 8), 1, 3));
    assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(stone));
    assert_eq!(counters.placed.load(Ordering::Relaxed), 1);
    // 右键已放置的石头触发 `on_use`（点击块为已注册 stone 状态）。
    let _ = world.handle_inbound_for(&alice, &use_item_on_frame((8, 64, 8), 1, 4));
    assert_eq!(counters.used.load(Ordering::Relaxed), 1);

    // 生产计划刻与强信号链路（hit_target_at → tick_redstone_for → tick_environment.rs）。
    world.set_block_in(OVERWORLD, 5, 64, 5, target);
    world.set_block_in(OVERWORLD, 6, 64, 5, wire);
    let _ = world.tick_redstone_for(&alice, 1);
    let _ = world.hit_target_at(OVERWORLD, 5, 64, 5, (5.5, 64.5, 5.5), "north", true);
    let _ = world.tick_redstone_for(&alice, 21);
    assert!(
        counters.scheduled.load(Ordering::Relaxed) >= 1,
        "due redstone scheduled events must dispatch on_scheduled_tick"
    );
    assert!(
        counters.strong.load(Ordering::Relaxed) >= 1,
        "redstone signal queries must dispatch strong_power"
    );
}
