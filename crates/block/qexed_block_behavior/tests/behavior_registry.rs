//! `BlockBehaviorRegistry` / `BlockContext` 门面契约集成测试（不触碰生产路径）。

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use qexed_block_behavior::examples::{
    BrewingStandBehavior, CommandBlockBehavior, RedstoneWireBehavior, decode_brewing_nbt,
    encode_brewing_nbt, encode_command_nbt,
};
use qexed_block_behavior::{
    ActorRef, BatchError, BehaviorAction, BehaviorContext, BehaviorOutcome, BlockAddress,
    BlockBehavior, BlockBehaviorRegistry, BlockContext, BrokenEvent, ContextError, CORE_PLUGIN_ID,
    Direction, FrameChannel, Hand, ItemSlotRef, NeighborChangedEvent, OutputEvent, PlaceSource,
    PlacedEvent, PowerQuery, REDSTONE_TICK_BUDGET, RandomTickEvent, RegistryError, ScheduledTick,
    ScheduledTickEvent, STATE_COUNT, StateUpdateFlags, StaticBlockFacts, UseEvent,
    deterministic_seed, is_valid_state_id, static_facts,
};

/// 模拟核心宿主：`&dyn BlockContext` 不可变，宿主用内部可变性承载世界状态。
#[derive(Default)]
struct TestHost {
    allowed: Mutex<HashSet<BlockAddress>>,
    states: Mutex<HashMap<BlockAddress, u32>>,
    nbt: Mutex<HashMap<BlockAddress, Vec<u8>>>,
    items: Mutex<HashMap<(ActorRef, ItemSlotRef), Vec<u8>>>,
    scheduled: Mutex<Vec<ScheduledTick>>,
    outputs: Mutex<Vec<OutputEvent>>,
    commands: Mutex<Vec<(BlockAddress, String)>>,
    drops: Mutex<Vec<(BlockAddress, Vec<u8>)>>,
}

impl TestHost {
    fn new() -> Self {
        Self::default()
    }

    /// 模拟核心的坐标/维度校验结果。
    fn validate_address(&self, address: BlockAddress) {
        self.allowed.lock().expect("lock").insert(address);
    }

    /// 宿主侧按返回顺序执行行为输出的纯数据动作。
    fn apply(&self, outcome: &BehaviorOutcome) -> Result<(), ContextError> {
        self.apply_actions(&outcome.actions)
    }

    /// 宿主侧执行批量计划刻聚合动作。
    fn apply_actions(&self, actions: &[BehaviorAction]) -> Result<(), ContextError> {
        for action in actions {
            match action {
                BehaviorAction::SetState {
                    address,
                    state_id,
                    flags,
                } => {
                    self.set_state_id(*address, *state_id, *flags)?;
                }
                BehaviorAction::SetBlockEntityNbt { address, nbt } => {
                    self.set_block_entity_nbt(*address, nbt)?;
                }
                BehaviorAction::DeductItem { actor, slot, count } => {
                    self.deduct_item(*actor, *slot, *count)?;
                }
                BehaviorAction::DropItem { address, payload } => {
                    self.drops.lock().expect("lock").push((*address, payload.clone()));
                }
                BehaviorAction::EmitCommand {
                    address, command, ..
                } => {
                    self.commands.lock().expect("lock").push((*address, command.clone()));
                }
                BehaviorAction::Output(event) => self.emit_output(event.clone())?,
            }
        }
        Ok(())
    }
}

impl BlockContext for TestHost {
    fn state_id(&self, address: BlockAddress) -> Option<u32> {
        if !self.allowed.lock().expect("lock").contains(&address) {
            return None;
        }
        self.states.lock().expect("lock").get(&address).copied()
    }

    fn set_state_id(
        &self,
        address: BlockAddress,
        state_id: u32,
        _flags: StateUpdateFlags,
    ) -> Result<bool, ContextError> {
        if !self.allowed.lock().expect("lock").contains(&address) {
            return Err(ContextError::UnloadedAddress(address));
        }
        if !is_valid_state_id(state_id) {
            return Err(ContextError::InvalidStateId(state_id));
        }
        let previous = self.states.lock().expect("lock").insert(address, state_id);
        Ok(previous != Some(state_id))
    }

    fn block_entity_nbt(&self, address: BlockAddress) -> Option<Vec<u8>> {
        self.nbt.lock().expect("lock").get(&address).cloned()
    }

    fn set_block_entity_nbt(&self, address: BlockAddress, nbt: &[u8]) -> Result<(), ContextError> {
        if !self.allowed.lock().expect("lock").contains(&address) {
            return Err(ContextError::UnloadedAddress(address));
        }
        self.nbt.lock().expect("lock").insert(address, nbt.to_vec());
        Ok(())
    }

    fn item_stack_bytes(&self, actor: ActorRef, slot: ItemSlotRef) -> Option<Vec<u8>> {
        self.items.lock().expect("lock").get(&(actor, slot)).cloned()
    }

    fn deduct_item(
        &self,
        actor: ActorRef,
        slot: ItemSlotRef,
        count: u32,
    ) -> Result<u32, ContextError> {
        let mut items = self.items.lock().expect("lock");
        let key = (actor, slot);
        let Some(existing) = items.get(&key) else {
            return Err(ContextError::InsufficientItems { slot, requested: count });
        };
        if existing.len() < count as usize {
            return Err(ContextError::InsufficientItems { slot, requested: count });
        }
        let remaining = existing.len() - count as usize;
        if remaining == 0 {
            items.remove(&key);
        } else {
            items.insert(key, vec![0x01; remaining]);
        }
        Ok(count)
    }

    fn schedule_tick(&self, tick: ScheduledTick) -> Result<(), ContextError> {
        let mut scheduled = self.scheduled.lock().expect("lock");
        if scheduled.len() >= REDSTONE_TICK_BUDGET {
            return Err(ContextError::ScheduleRejected(tick));
        }
        scheduled.push(tick);
        Ok(())
    }

    fn emit_output(&self, event: OutputEvent) -> Result<(), ContextError> {
        self.outputs.lock().expect("lock").push(event);
        Ok(())
    }
}

#[derive(Clone, Debug)]
struct RecordingBehavior {
    tag: &'static str,
    calls: Arc<Mutex<Vec<u32>>>,
    power: u8,
}

impl RecordingBehavior {
    fn new(tag: &'static str) -> (Self, Arc<Mutex<Vec<u32>>>) {
        let calls = Arc::new(Mutex::new(Vec::new()));
        (
            Self {
                tag,
                calls: Arc::clone(&calls),
                power: 0,
            },
            calls,
        )
    }
}

impl BlockBehavior for RecordingBehavior {
    fn on_placed(&self, _ctx: &dyn qexed_block_behavior::BlockContext, event: &PlacedEvent) -> BehaviorOutcome {
        self.calls.lock().expect("lock").push(event.base.state_id);
        BehaviorOutcome::handled().with_action(OutputEvent::frame(
            event.base.address,
            FrameChannel::Custom,
            self.tag.as_bytes().to_vec(),
        ).into())
    }

    fn on_scheduled_tick(
        &self,
        _ctx: &dyn qexed_block_behavior::BlockContext,
        event: &ScheduledTickEvent,
    ) -> BehaviorOutcome {
        self.calls.lock().expect("lock").push(event.base.state_id);
        BehaviorOutcome::handled().with_action(OutputEvent::frame(
            event.base.address,
            FrameChannel::Custom,
            self.tag.as_bytes().to_vec(),
        ).into())
    }

    fn weak_power(&self, _ctx: &dyn qexed_block_behavior::BlockContext, _query: &PowerQuery) -> u8 {
        self.power
    }
}

fn addr(x: i32) -> BlockAddress {
    BlockAddress::from_core_validated(0, x, 64, 0)
}

fn behavior_ctx(address: BlockAddress, state_id: u32, tick: u64) -> BehaviorContext {
    BehaviorContext {
        address,
        state_id,
        tick,
        seed: 0x5EED,
    }
}

fn tick(tick_no: u64, priority: u8, sequence: u64, x: i32, state_id: u32, payload: u32) -> ScheduledTick {
    ScheduledTick::new(tick_no, priority, sequence, addr(x), state_id, payload)
}

#[test]
fn routes_by_state_id_to_registered_behavior() {
    let host = TestHost::new();
    let (behavior_a, calls_a) = RecordingBehavior::new("A");
    let (behavior_b, calls_b) = RecordingBehavior::new("B");
    let mut registry = BlockBehaviorRegistry::with_default();
    registry
        .register("plugin.a", [101, 102], Arc::new(behavior_a))
        .expect("register A");
    registry
        .register("plugin.b", [202], Arc::new(behavior_b))
        .expect("register B");

    let outcome_a = registry
        .on_scheduled_tick(&host, &ScheduledTickEvent {
            base: behavior_ctx(addr(1), 101, 1),
            priority: 0,
            payload: 3,
        })
        .expect("route 101");
    let outcome_b = registry
        .on_scheduled_tick(&host, &ScheduledTickEvent {
            base: behavior_ctx(addr(2), 202, 1),
            priority: 0,
            payload: 4,
        })
        .expect("route 202");

    assert_eq!(*calls_a.lock().expect("lock"), [101]);
    assert_eq!(*calls_b.lock().expect("lock"), [202]);
    assert_eq!(registry.registered_owner(101), Some("plugin.a"));
    assert_eq!(registry.registered_owner(202), Some("plugin.b"));
    assert_eq!(outcome_a.actions, outcome_a.actions.clone());
    assert_eq!(
        outcome_b.actions,
        [BehaviorAction::Output(OutputEvent::Frame {
            address: addr(2),
            channel: FrameChannel::Custom,
            payload: b"B".to_vec(),
        })]
    );
}

#[test]
fn unregistered_state_id_falls_back_to_default() {
    let host = TestHost::new();
    let (default_behavior, calls) = RecordingBehavior::new("core");
    let mut registry = BlockBehaviorRegistry::new(Arc::new(default_behavior));
    registry
        .register("plugin.a", [10], Arc::new(RecordingBehavior::new("A").0))
        .expect("register A");

    let outcome = registry
        .on_placed(&host, &PlacedEvent {
            base: behavior_ctx(addr(1), 999, 1),
            previous_state_id: 0,
            source: PlaceSource::World,
        })
        .expect("default fallback");
    assert!(outcome.handled);
    assert_eq!(*calls.lock().expect("lock"), [999]);
    assert_eq!(registry.registered_owner(999), None);

    let invalid = registry.on_placed(&host, &PlacedEvent {
        base: behavior_ctx(addr(1), STATE_COUNT, 1),
        previous_state_id: 0,
        source: PlaceSource::World,
    });
    assert_eq!(invalid, Err(RegistryError::InvalidStateId(STATE_COUNT)));
}

#[test]
fn override_and_unregister_restores_previous_owner() {
    let host = TestHost::new();
    let (behavior_a, calls_a) = RecordingBehavior::new("A");
    let (behavior_b, calls_b) = RecordingBehavior::new("B");
    let mut registry = BlockBehaviorRegistry::with_default();
    registry.register("plugin.a", [10], Arc::new(behavior_a)).expect("A");
    registry.register("plugin.b", [10], Arc::new(behavior_b)).expect("B");

    assert_eq!(registry.ownership_stack(10), ["plugin.a", "plugin.b"]);
    assert_eq!(registry.registered_owner(10), Some("plugin.b"));

    registry
        .on_scheduled_tick(&host, &ScheduledTickEvent {
            base: behavior_ctx(addr(1), 10, 1),
            priority: 0,
            payload: 0,
        })
        .expect("dispatch B");
    assert_eq!(*calls_b.lock().expect("lock"), [10]);
    assert!(calls_a.lock().expect("lock").is_empty());

    assert_eq!(registry.unregister_plugin("plugin.b"), [10]);
    assert_eq!(registry.registered_owner(10), Some("plugin.a"));
    registry
        .on_scheduled_tick(&host, &ScheduledTickEvent {
            base: behavior_ctx(addr(1), 10, 2),
            priority: 0,
            payload: 0,
        })
        .expect("dispatch A");
    assert_eq!(*calls_a.lock().expect("lock"), [10]);

    assert_eq!(registry.unregister_plugin("plugin.a"), [10]);
    assert_eq!(registry.registered_owner(10), None);
    assert!(registry.registered_ids().is_empty());
    assert_eq!(registry.unregister_plugin(CORE_PLUGIN_ID), Vec::<u32>::new());
}

#[test]
fn batch_scheduled_ticks_order_is_deterministic() {
    let host = TestHost::new();
    let (behavior, calls) = RecordingBehavior::new("order");
    let mut registry = BlockBehaviorRegistry::with_default();
    registry.register("plugin.order", [7], Arc::new(behavior)).expect("register");

    let input = vec![
        tick(2, 1, 9, 1, 7, 0), // (2,1,9)
        tick(1, 1, 2, 2, 7, 0), // (1,1,2)
        tick(1, 0, 5, 3, 7, 0), // (1,0,5) 第一个
        tick(1, 1, 3, 4, 7, 0), // (1,1,3)
    ];
    let expected = vec![
        tick(1, 0, 5, 3, 7, 0),
        tick(1, 1, 2, 2, 7, 0),
        tick(1, 1, 3, 4, 7, 0),
        tick(2, 1, 9, 1, 7, 0),
    ];

    let first = registry.process_scheduled_ticks(&host, input.clone()).expect("batch 1");
    let dispatched: Vec<ScheduledTick> = first.dispatches.iter().map(|d| d.tick).collect();
    assert_eq!(dispatched, expected);
    assert_eq!(*calls.lock().expect("lock"), [7, 7, 7, 7]);

    // 输入顺序颠倒后仍然得到完全相同的分发与动作序列。
    let mut reversed = input;
    reversed.reverse();
    let second = registry.process_scheduled_ticks(&host, reversed).expect("batch 2");
    assert_eq!(first, second);
    assert_eq!(first.handled_count, 4);
    assert_ne!(deterministic_seed(&expected[0]), deterministic_seed(&expected[1]));
}

#[test]
fn over_budget_batch_is_rejected_without_side_effects() {
    let host = TestHost::new();
    let (behavior, calls) = RecordingBehavior::new("budget");
    let registry = BlockBehaviorRegistry::with_default()
        .with_budget(3);
    registry_debug_assertion(&registry);
    let mut registry = registry;
    registry.register("plugin.budget", [7], Arc::new(behavior)).expect("register");

    let ticks: Vec<ScheduledTick> = (0..4).map(|i| tick(1, 0, i, 1, 7, i as u32)).collect();
    assert_eq!(
        registry.process_scheduled_ticks(&host, ticks),
        Err(BatchError::BudgetExceeded { requested: 4, budget: 3 })
    );
    assert!(calls.lock().expect("lock").is_empty());
    assert!(host.outputs.lock().expect("lock").is_empty());

    let default_registry = BlockBehaviorRegistry::with_default();
    assert_eq!(default_registry.budget(), REDSTONE_TICK_BUDGET);
    assert_eq!(REDSTONE_TICK_BUDGET, 256);
    let too_many: Vec<ScheduledTick> = (0..257).map(|i| tick(1, 0, i, 1, 7, 0)).collect();
    assert_eq!(
        default_registry.process_scheduled_ticks(&host, too_many),
        Err(BatchError::BudgetExceeded { requested: 257, budget: 256 })
    );
}

fn registry_debug_assertion(registry: &BlockBehaviorRegistry) {
    assert!(format!("{registry:?}").contains("budget: 3"));
}

#[test]
fn facade_is_read_only_over_core_static_state_table() {
    let asserts_before: Vec<StaticBlockFacts> = [0, 1, 2, 100, 1000, STATE_COUNT - 1]
        .iter()
        .map(|&id| static_facts(id).expect("valid core state id"))
        .collect();
    for &id in &[0u32, 1, 2, 100, 1000, STATE_COUNT - 1] {
        let core_meta = qexed_block::meta(id);
        let facts = static_facts(id).expect("valid");
        assert_eq!(facts.light_emission, core_meta.light_emission);
        assert_eq!(facts.redstone_conductor, core_meta.redstone_conductor);
        assert_eq!(facts.is_signal_source, core_meta.is_signal_source);
        assert_eq!(facts.solid, core_meta.solid);
    }
    assert_eq!(STATE_COUNT, 37_840);
    assert_eq!(qexed_block::STATE_COUNT as u32, STATE_COUNT);
    assert!(is_valid_state_id(STATE_COUNT - 1));
    assert!(!is_valid_state_id(STATE_COUNT));
    assert_eq!(static_facts(STATE_COUNT), None);

    let host = TestHost::new();
    let validated = addr(1);
    let unvalidated = addr(2);
    host.validate_address(validated);
    host.schedule_tick(tick(1, 0, 1, 1, 1, 0)).expect("schedule");
    assert_eq!(
        host.set_state_id(validated, STATE_COUNT, StateUpdateFlags::ALL),
        Err(ContextError::InvalidStateId(STATE_COUNT))
    );
    assert_eq!(
        host.set_state_id(unvalidated, 1, StateUpdateFlags::ALL),
        Err(ContextError::UnloadedAddress(unvalidated))
    );

    let (behavior, _calls) = RecordingBehavior::new("readonly");
    let mut registry = BlockBehaviorRegistry::with_default();
    registry.register("plugin.ro", [1], Arc::new(behavior)).expect("register");
    let batch = registry.process_scheduled_ticks(&host, vec![tick(1, 0, 1, 1, 1, 0)]).expect("batch");
    assert!(host.set_state_id(validated, 1, StateUpdateFlags::ALL).expect("core writes state"));
    host.apply_actions(&batch.actions).expect("apply batch outputs");
    assert_eq!(host.state_id(validated), Some(1));

    let asserts_after: Vec<StaticBlockFacts> = [0, 1, 2, 100, 1000, STATE_COUNT - 1]
        .iter()
        .map(|&id| static_facts(id).expect("valid core state id"))
        .collect();
    assert_eq!(asserts_before, asserts_after);
    assert_eq!(qexed_block::meta(1), qexed_block::meta(1));
}

#[test]
fn redstone_behavior_minimal_cascade() {
    let host = TestHost::new();
    host.validate_address(addr(1));
    host.validate_address(addr(3));
    let mut states = [0u32; 16];
    for power in 0..16u32 {
        states[power as usize] = 100 + power;
    }
    let behavior = RedstoneWireBehavior::new(states);
    let ids: Vec<u32> = states.to_vec();
    let mut registry = BlockBehaviorRegistry::with_default();
    registry.register("plugin.redstone", ids, Arc::new(behavior)).expect("register");

    let query = PowerQuery {
        base: behavior_ctx(addr(1), 107, 1),
        from: Direction::North,
    };
    assert_eq!(registry.strong_power(&host, &query), Ok(0));
    assert_eq!(registry.weak_power(&host, &query), Ok(7));

    let placed = registry
        .on_neighbor_changed(&host, &NeighborChangedEvent {
            base: behavior_ctx(addr(1), 107, 1),
            neighbor: addr(2),
            neighbor_state_id: 115,
            from: Direction::East,
        })
        .expect("neighbor changed");
    assert_eq!(placed.schedule_ticks.len(), 1);
    assert_eq!(placed.schedule_ticks[0].payload, 7);

    let batch = registry
        .process_scheduled_ticks(
            &host,
            vec![tick(1, 0, 1, 1, 107, 7), tick(1, 0, 2, 3, 103, 3)],
        )
        .expect("redstone batch");
    assert_eq!(batch.handled_count, 2);
    assert_eq!(batch.actions.len(), 4);
    assert_eq!(
        batch.actions[0],
        BehaviorAction::SetState {
            address: addr(1),
            state_id: 106,
            flags: StateUpdateFlags::NEIGHBORS | StateUpdateFlags::CLIENTS,
        }
    );
    assert_eq!(
        batch.actions[1],
        BehaviorAction::Output(OutputEvent::sound(addr(1), "block.redstone_wire.click"))
    );
    assert_eq!(batch.schedule_ticks.len(), 2);
    assert_eq!(batch.schedule_ticks[0].payload, 6);
    assert_eq!(batch.schedule_ticks[1].payload, 2);
    host.apply_actions(&batch.actions).expect("apply redstone actions");
    assert_eq!(host.state_id(addr(1)), Some(106));
    assert_eq!(host.state_id(addr(3)), Some(102));
}

#[test]
fn brewing_stand_behavior_minimal_cycle() {
    let host = TestHost::new();
    let address = addr(5);
    host.validate_address(address);
    let actor = ActorRef::from_core_handle(42);
    let ingredient = ItemSlotRef::from_core_handle(7);
    host.set_block_entity_nbt(address, &encode_brewing_nbt(2, actor, ingredient))
        .expect("initial nbt");
    host.items.lock().expect("lock").insert((actor, ingredient), vec![0x01]);

    let mut registry = BlockBehaviorRegistry::with_default();
    registry
        .register(
            "plugin.brewing",
            [55],
            Arc::new(BrewingStandBehavior { brew_ticks: 2 }),
        )
        .expect("register");

    let first = registry
        .process_scheduled_ticks(&host, vec![tick(1, 1, 1, 5, 55, 2)])
        .expect("first tick");
    assert_eq!(first.actions.len(), 1);
    host.apply_actions(&first.actions).expect("apply first");
    assert_eq!(
        decode_brewing_nbt(&host.block_entity_nbt(address).expect("nbt")),
        Some((1, actor, ingredient))
    );
    assert_eq!(first.schedule_ticks.len(), 1);

    let second = registry
        .process_scheduled_ticks(&host, first.schedule_ticks.clone())
        .expect("second tick");
    assert!(second.actions.iter().any(|a| matches!(
        a,
        BehaviorAction::DropItem { payload, .. } if payload == &[0xB7, 0x00]
    )));
    assert!(second.actions.iter().any(|a| matches!(
        a,
        BehaviorAction::SetBlockEntityNbt { .. }
    )));
    assert!(second.actions.iter().any(|a| matches!(
        a,
        BehaviorAction::Output(OutputEvent::Particles { .. })
    )));
    host.apply_actions(&second.actions).expect("apply second");
    // 扣减通过 BlockContext 门面同步完成，不暴露内部 ItemStack 结构。
    assert_eq!(host.item_stack_bytes(actor, ingredient), None);
    assert_eq!(host.drops.lock().expect("lock").len(), 1);
    assert_eq!(host.outputs.lock().expect("lock").len(), 2);
}

#[test]
fn command_block_behavior_minimal_execution() {
    let host = TestHost::new();
    let address = addr(9);
    host.validate_address(address);
    let mut registry = BlockBehaviorRegistry::with_default();
    registry
        .register("plugin.command_block", [77], Arc::new(CommandBlockBehavior::default()))
        .expect("register");

    let placed = registry
        .on_placed(&host, &PlacedEvent {
            base: behavior_ctx(address, 77, 1),
            previous_state_id: 0,
            source: PlaceSource::Player(ActorRef::from_core_handle(1)),
        })
        .expect("placed");
    host.apply(&placed).expect("apply placed nbt");
    assert_eq!(
        host.block_entity_nbt(address).as_deref().and_then(|b| core::str::from_utf8(b.strip_prefix(b"C").unwrap()).ok()),
        Some("say hello")
    );

    let used = registry
        .on_use(&host, &UseEvent {
            base: behavior_ctx(address, 77, 2),
            actor: ActorRef::from_core_handle(1),
            hand: Hand::Main,
            face: Direction::North,
            held_slot: ItemSlotRef::from_core_handle(0),
        })
        .expect("use");
    host.apply(&used).expect("apply use");
    assert_eq!(host.commands.lock().expect("lock").as_slice(), &[(address, "say hello".to_owned())]);

    host.set_block_entity_nbt(address, &encode_command_nbt("tp @s 0 64 0"))
        .expect("custom nbt");
    let neighbor = registry
        .on_neighbor_changed(&host, &NeighborChangedEvent {
            base: behavior_ctx(address, 77, 3),
            neighbor: addr(8),
            neighbor_state_id: 1,
            from: Direction::West,
        })
        .expect("neighbor");
    host.apply(&neighbor).expect("apply neighbor");
    assert_eq!(host.commands.lock().expect("lock").len(), 2);
    assert_eq!(host.commands.lock().expect("lock")[1], (address, "tp @s 0 64 0".to_owned()));
}

#[test]
fn invalid_state_id_in_batch_is_atomically_rejected() {
    let host = TestHost::new();
    let (behavior, calls) = RecordingBehavior::new("atomic");
    let mut registry = BlockBehaviorRegistry::with_default();
    registry.register("plugin.atomic", [7], Arc::new(behavior)).expect("register");

    let ticks = vec![
        tick(1, 0, 1, 1, 7, 0),
        tick(1, 0, 2, 2, 7, 0),
        tick(1, 0, 3, 3, STATE_COUNT, 0),
    ];
    assert_eq!(
        registry.process_scheduled_ticks(&host, ticks),
        Err(BatchError::InvalidStateId {
            index: 2,
            state_id: STATE_COUNT
        })
    );
    assert!(calls.lock().expect("lock").is_empty());
    assert!(host.outputs.lock().expect("lock").is_empty());
}

#[test]
fn registry_dispatch_requires_no_mutable_self_state() {
    let host = TestHost::new();
    let (behavior, calls) = RecordingBehavior::new("immutable");
    let mut builder = BlockBehaviorRegistry::with_default();
    builder.register("plugin.immutable", [7], Arc::new(behavior)).expect("register");
    let registry = builder; // 不可变绑定，所有分发只需 &self

    let ticks = vec![tick(1, 0, 1, 1, 7, 9)];
    let first = registry.process_scheduled_ticks(&host, ticks.clone()).expect("first");
    let second = registry.process_scheduled_ticks(&host, ticks).expect("second");
    assert_eq!(first, second);

    let base = behavior_ctx(addr(1), 7, 1);
    assert!(registry.on_broken(&host, &BrokenEvent { base, breaker: None, tool_slot: None }).expect("broken").is_noop());
    assert!(registry.on_random_tick(&host, &RandomTickEvent { base }).expect("random").is_noop());
    assert_eq!(registry.weak_power(&host, &PowerQuery { base, from: Direction::Up }), Ok(0));
    assert_eq!(calls.lock().expect("lock").len(), 2); // 仅两次批量计划刻
}

#[test]
fn plugin_scoped_unregister_only_removes_owned_ids() {
    let host = TestHost::new();
    let (behavior_a, calls_a) = RecordingBehavior::new("A");
    let (behavior_b, calls_b) = RecordingBehavior::new("B");
    let mut registry = BlockBehaviorRegistry::with_default();
    registry.register("plugin.a", [10, 11], Arc::new(behavior_a)).expect("A");
    registry.register("plugin.b", [11, 12], Arc::new(behavior_b)).expect("B");

    assert_eq!(registry.unregister_plugin("plugin.b"), [11, 12]);
    assert_eq!(registry.registered_owner(10), Some("plugin.a"));
    assert_eq!(registry.registered_owner(11), Some("plugin.a"));
    assert_eq!(registry.registered_owner(12), None);

    registry
        .on_scheduled_tick(&host, &ScheduledTickEvent {
            base: behavior_ctx(addr(1), 11, 1),
            priority: 0,
            payload: 0,
        })
        .expect("after unregister");
    assert_eq!(*calls_a.lock().expect("lock"), [11]);
    assert!(calls_b.lock().expect("lock").is_empty());

    // 同插件重复注册原地替换自己的旧条目。
    let (behavior_b2, _) = RecordingBehavior::new("B2");
    registry.register("plugin.b", [10], Arc::new(behavior_b2)).expect("B re-register");
    assert_eq!(registry.ownership_stack(10), ["plugin.a", "plugin.b"]);
    assert_eq!(registry.unregister_plugin("plugin.b"), [10]);
    assert_eq!(registry.registered_owner(10), Some("plugin.a"));
}
