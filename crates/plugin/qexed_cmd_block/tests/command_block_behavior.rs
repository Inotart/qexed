//! `qexed_cmd_block` 集成测试：26.4.1 三类命令方块行为、NBT、红石、配置与顶替恢复。
//!
//! 模拟核心宿主实现 `&dyn BlockContext`（不可变门面 + 内部可变性），
//! 不触碰生产路径、不连接运行中服务器。

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use qexed_block::STATE_NAMES;
use qexed_block_behavior::{
    ActorRef, BehaviorAction, BehaviorContext, BehaviorOutcome, BlockAddress, BlockBehavior,
    BlockBehaviorRegistry, BlockContext, BrokenEvent, CommandSource, ContextError, Direction,
    FrameChannel, Hand, ItemSlotRef, NeighborChangedEvent, OutputEvent, PlaceSource, PlacedEvent,
    PowerQuery, ScheduledTick, ScheduledTickEvent, StateUpdateFlags, UseEvent, is_valid_state_id,
};
use qexed_cmd_block::{
    CHAIN_DEPTH_SHIFT, COMMAND_BLOCK_PRIORITY, COMMAND_BLOCK_STATE_COUNT, COMMAND_BLOCK_STATE_NAMES,
    CommandBlockBehavior, CommandBlockConfig, CommandBlockKind, CommandBlockNbt, ConfigHandle,
    IMPULSE_BASE_STATE_ID, PLUGIN_ID, REPEATING_BASE_STATE_ID, TRIGGER_CONDITION_MET,
    TRIGGER_POWERED, apply_config_event, command_block_state_ids, decode_command_block_nbt,
    decode_state_id, encode_command_block_nbt, is_command_block_state, register_default_behavior,
    subscribe_config_read,
};
use qexed_kernel::{EventBus, PluginConfigRead};

/// 模拟核心宿主：仅接受核心签发的地址，按 `BehaviorOutcome` 顺序执行动作。
#[derive(Default)]
struct TestHost {
    allowed: Mutex<HashSet<BlockAddress>>,
    states: Mutex<HashMap<BlockAddress, u32>>,
    nbt: Mutex<HashMap<BlockAddress, Vec<u8>>>,
    commands: Mutex<Vec<(BlockAddress, String, CommandSource)>>,
    outputs: Mutex<Vec<OutputEvent>>,
    scheduled: Mutex<Vec<ScheduledTick>>,
}

impl TestHost {
    fn new() -> Self {
        Self::default()
    }

    fn validate(&self, address: BlockAddress) {
        self.allowed.lock().unwrap().insert(address);
    }

    fn place(&self, address: BlockAddress, state_id: u32) {
        self.validate(address);
        self.states.lock().unwrap().insert(address, state_id);
    }

    fn set_nbt(&self, address: BlockAddress, data: &CommandBlockNbt) {
        let bytes = encode_command_block_nbt(address, data).expect("encode nbt");
        self.nbt.lock().unwrap().insert(address, bytes);
    }

    fn nbt_data(&self, address: BlockAddress) -> Option<CommandBlockNbt> {
        self.nbt
            .lock()
            .unwrap()
            .get(&address)
            .and_then(|bytes| decode_command_block_nbt(bytes))
    }

    fn apply(&self, outcome: &BehaviorOutcome) {
        for action in &outcome.actions {
            match action {
                BehaviorAction::SetBlockEntityNbt { address, nbt } => {
                    self.nbt.lock().unwrap().insert(*address, nbt.clone());
                }
                BehaviorAction::EmitCommand {
                    address,
                    command,
                    source,
                } => {
                    self.commands
                        .lock()
                        .unwrap()
                        .push((*address, command.clone(), *source));
                }
                BehaviorAction::Output(event) => {
                    self.outputs.lock().unwrap().push(event.clone());
                }
                BehaviorAction::SetState {
                    address, state_id, ..
                } => {
                    self.states.lock().unwrap().insert(*address, *state_id);
                }
                BehaviorAction::DeductItem { .. } | BehaviorAction::DropItem { .. } => {}
            }
        }
    }
}

impl BlockContext for TestHost {
    fn state_id(&self, address: BlockAddress) -> Option<u32> {
        if !self.allowed.lock().unwrap().contains(&address) {
            return None;
        }
        self.states.lock().unwrap().get(&address).copied()
    }

    fn set_state_id(
        &self,
        address: BlockAddress,
        state_id: u32,
        _flags: StateUpdateFlags,
    ) -> Result<bool, ContextError> {
        if !self.allowed.lock().unwrap().contains(&address) {
            return Err(ContextError::UnloadedAddress(address));
        }
        if !is_valid_state_id(state_id) {
            return Err(ContextError::InvalidStateId(state_id));
        }
        let prev = self.states.lock().unwrap().insert(address, state_id);
        Ok(prev != Some(state_id))
    }

    fn block_entity_nbt(&self, address: BlockAddress) -> Option<Vec<u8>> {
        self.nbt.lock().unwrap().get(&address).cloned()
    }

    fn set_block_entity_nbt(&self, address: BlockAddress, nbt: &[u8]) -> Result<(), ContextError> {
        if !self.allowed.lock().unwrap().contains(&address) {
            return Err(ContextError::UnloadedAddress(address));
        }
        self.nbt.lock().unwrap().insert(address, nbt.to_vec());
        Ok(())
    }

    fn item_stack_bytes(&self, _actor: ActorRef, _slot: ItemSlotRef) -> Option<Vec<u8>> {
        None
    }

    fn deduct_item(
        &self,
        _actor: ActorRef,
        slot: ItemSlotRef,
        count: u32,
    ) -> Result<u32, ContextError> {
        Err(ContextError::InsufficientItems { slot, requested: count })
    }

    fn schedule_tick(&self, tick: ScheduledTick) -> Result<(), ContextError> {
        self.scheduled.lock().unwrap().push(tick);
        Ok(())
    }

    fn emit_output(&self, event: OutputEvent) -> Result<(), ContextError> {
        self.outputs.lock().unwrap().push(event);
        Ok(())
    }
}

fn addr(x: i32) -> BlockAddress {
    BlockAddress::from_core_validated(0, x, 64, 0)
}

fn ctx(address: BlockAddress, state_id: u32, tick: u64) -> BehaviorContext {
    BehaviorContext {
        address,
        state_id,
        tick,
        seed: 0x5EED,
    }
}

fn impulse_state(conditional: bool, facing: Direction) -> u32 {
    decode_state_id(IMPULSE_BASE_STATE_ID + (if conditional { 0 } else { 6 }) + facing as u32)
        .unwrap()
        .state_id
}

fn repeating_state(conditional: bool, facing: Direction) -> u32 {
    decode_state_id(REPEATING_BASE_STATE_ID + (if conditional { 0 } else { 6 }) + facing as u32)
        .unwrap()
        .state_id
}

fn chain_state(conditional: bool, facing: Direction) -> u32 {
    decode_state_id(qexed_cmd_block::CHAIN_BASE_STATE_ID + (if conditional { 0 } else { 6 }) + facing as u32)
        .unwrap()
        .state_id
}

fn placed_event(address: BlockAddress, state_id: u32, tick: u64) -> PlacedEvent {
    PlacedEvent {
        base: ctx(address, state_id, tick),
        previous_state_id: 0,
        source: PlaceSource::World,
    }
}

fn neighbor_event(
    address: BlockAddress,
    state_id: u32,
    tick: u64,
    neighbor: BlockAddress,
    neighbor_state_id: u32,
    from: Direction,
) -> NeighborChangedEvent {
    NeighborChangedEvent {
        base: ctx(address, state_id, tick),
        neighbor,
        neighbor_state_id,
        from,
    }
}

fn tick_event(address: BlockAddress, state_id: u32, tick: u64, payload: u32) -> ScheduledTickEvent {
    ScheduledTickEvent {
        base: ctx(address, state_id, tick),
        priority: COMMAND_BLOCK_PRIORITY,
        payload,
    }
}

fn power_query(address: BlockAddress, state_id: u32, tick: u64) -> PowerQuery {
    PowerQuery {
        base: ctx(address, state_id, tick),
        from: Direction::North,
    }
}

/// 红石信号源状态（lever[powered=true]）用于模拟邻块供电。
fn powered_lever_state() -> u32 {
    (0..STATE_NAMES.len())
        .find(|&id| STATE_NAMES[id].starts_with("minecraft:lever[") && STATE_NAMES[id].ends_with("powered=true]"))
        .expect("powered lever state exists") as u32
}

#[test]
fn state_ids_match_core_26_4_1_static_table() {
    let ids = command_block_state_ids();
    assert_eq!(ids.len(), COMMAND_BLOCK_STATE_COUNT);
    assert_eq!(ids.len(), 36);
    assert_eq!(ids, {
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        sorted
    });
    for (index, &id) in ids.iter().enumerate() {
        assert!(is_valid_state_id(id));
        assert!(is_command_block_state(id));
        assert_eq!(STATE_NAMES[id as usize], COMMAND_BLOCK_STATE_NAMES[index]);
        let spec = decode_state_id(id).expect("decode");
        assert_eq!(spec.state_name, STATE_NAMES[id as usize]);
        let expected_kind = match index / 12 {
            0 => CommandBlockKind::Impulse,
            1 => CommandBlockKind::Repeating,
            _ => CommandBlockKind::Chain,
        };
        assert_eq!(spec.kind, expected_kind);
        assert_eq!(spec.conditional, (index % 12) < 6);
        assert_eq!(spec.facing as u32, (index % 6) as u32);
    }
    assert!(!is_command_block_state(0));
    assert!(!is_command_block_state(STATE_NAMES.len() as u32));
    assert_eq!(decode_state_id(impulse_invalid_id()), None);
}

fn impulse_invalid_id() -> u32 {
    IMPULSE_BASE_STATE_ID - 1
}

#[test]
fn impulse_triggers_only_on_rising_redstone_edge_with_one_tick_delay() {
    let host = TestHost::new();
    let address = addr(1);
    let state_id = impulse_state(false, Direction::North);
    host.place(address, state_id);
    let behavior = CommandBlockBehavior::new();

    let placed = behavior.on_placed(&host, &placed_event(address, state_id, 1));
    host.apply(&placed);
    assert!(placed.schedule_ticks.is_empty(), "impulse does not self-schedule");

    let lever = powered_lever_state();
    let rising = behavior.on_neighbor_changed(&host, &neighbor_event(
        address, state_id, 10, addr(2), lever, Direction::East,
    ));
    assert_eq!(rising.schedule_ticks.len(), 1);
    let tick = rising.schedule_ticks[0];
    assert_eq!(tick.tick, 11, "vanilla schedules 1 game tick later");
    assert_eq!(tick.priority, COMMAND_BLOCK_PRIORITY);
    assert_eq!(tick.address, address);
    assert_eq!(tick.state_id, state_id);
    assert_eq!(tick.payload & TRIGGER_POWERED, TRIGGER_POWERED);
    assert_eq!(tick.payload & TRIGGER_CONDITION_MET, TRIGGER_CONDITION_MET);
    host.apply(&rising);
    assert!(host.nbt_data(address).unwrap().powered);

    // 持续供电与下降沿不再调度。
    let held = behavior.on_neighbor_changed(&host, &neighbor_event(
        address, state_id, 11, addr(2), lever, Direction::East,
    ));
    assert!(held.is_noop());
    let falling = behavior.on_neighbor_changed(&host, &neighbor_event(
        address, state_id, 12, addr(2), 0, Direction::East,
    ));
    assert!(falling.is_noop(), "falling edge does not schedule");

    // auto = true 的脉冲方块在 setPoweredAndUpdate 中直接返回。
    let auto_addr = addr(3);
    host.place(auto_addr, state_id);
    let mut auto_data = host.nbt_data(auto_addr).unwrap_or_else(|| CommandBlockNbt::new(false, false));
    auto_data.command = "say auto".to_owned();
    auto_data.auto = true;
    host.set_nbt(auto_addr, &auto_data);
    let auto_result = behavior.on_neighbor_changed(&host, &neighbor_event(
        auto_addr, state_id, 20, addr(4), lever, Direction::East,
    ));
    assert!(auto_result.schedule_ticks.is_empty());
    host.apply(&auto_result);
    assert!(host.nbt_data(auto_addr).unwrap().powered);
}

#[test]
fn repeating_self_schedules_every_tick_and_stops_when_powered_non_auto() {
    let host = TestHost::new();
    let address = addr(5);
    let state_id = repeating_state(false, Direction::South);
    host.place(address, state_id);
    let behavior = CommandBlockBehavior::new();

    let placed = behavior.on_placed(&host, &placed_event(address, state_id, 1));
    assert_eq!(placed.schedule_ticks.len(), 1);
    assert_eq!(placed.schedule_ticks[0].tick, 2);
    host.apply(&placed);

    let mut data = host.nbt_data(address).unwrap();
    assert!(data.auto, "repeating defaults to auto=true");
    data.command = "say loop".to_owned();
    host.set_nbt(address, &data);

    let tick1 = behavior.on_scheduled_tick(&host, &tick_event(address, state_id, 2, 0));
    host.apply(&tick1);
    assert_eq!(
        tick1.actions.iter().find_map(|a| match a {
            BehaviorAction::EmitCommand { command, .. } => Some(command.as_str()),
            _ => None,
        }),
        Some("say loop")
    );
    assert_eq!(tick1.schedule_ticks.len(), 1, "AUTO mode reschedules every tick");
    assert_eq!(tick1.schedule_ticks[0].tick, 3);

    // 通红石且 auto=false 时按原版 `!powered || isAutomatic()` 停止自调度。
    let mut data = host.nbt_data(address).unwrap();
    data.auto = false;
    data.powered = true;
    host.set_nbt(address, &data);
    let tick2 = behavior.on_scheduled_tick(&host, &tick_event(address, state_id, 3, TRIGGER_POWERED));
    assert!(tick2.schedule_ticks.is_empty());
}

#[test]
fn chain_obeys_upstream_facing_condition_mode_and_depth() {
    let host = TestHost::new();
    let address = addr(7);
    let state_id = chain_state(true, Direction::West);
    host.place(address, state_id);
    let behavior = CommandBlockBehavior::new();

    let placed = behavior.on_placed(&host, &placed_event(address, state_id, 1));
    host.apply(&placed);
    assert!(placed.schedule_ticks.is_empty(), "chain never self-schedules");
    assert!(behavior.on_neighbor_changed(&host, &neighbor_event(
        address, state_id, 2, addr(8), powered_lever_state(), Direction::East,
    )).schedule_ticks.is_empty(), "Mode.SEQUENCE ignores neighborChanged");

    let mut data = host.nbt_data(address).unwrap();
    assert!(data.conditional);
    assert!(data.auto);
    data.command = "say chained".to_owned();
    host.set_nbt(address, &data);

    // 条件未满足：不提交命令，SuccessCount 归零，但脉冲仍沿 FACING 传播。
    let blocked = behavior.on_scheduled_tick(&host, &tick_event(address, state_id, 3, 1 << CHAIN_DEPTH_SHIFT));
    host.apply(&blocked);
    assert!(host.commands.lock().unwrap().is_empty());
    assert_eq!(host.nbt_data(address).unwrap().success_count, 0);
    let pulse = blocked.actions.iter().find_map(|action| match action {
        BehaviorAction::Output(event) => qexed_cmd_block::ChainPulse::from_frame(event),
        _ => None,
    }).expect("chain pulse emitted");
    assert_eq!(pulse.facing, Direction::West);
    assert_eq!(pulse.depth, 2);
    assert!(!pulse.condition_met && !pulse.submitted);

    // 上游成功（TRIGGER_CONDITION_MET）后条件通过，提交命令并置 SuccessCount = 1。
    let payload = TRIGGER_CONDITION_MET | (2 << CHAIN_DEPTH_SHIFT);
    let fired = behavior.on_scheduled_tick(&host, &tick_event(address, state_id, 4, payload));
    host.apply(&fired);
    assert_eq!(host.commands.lock().unwrap().as_slice(), &[(
        address,
        "say chained".to_owned(),
        CommandSource::CommandBlock(address),
    )]);
    assert_eq!(host.nbt_data(address).unwrap().success_count, 1);
    let pulse = fired.actions.iter().find_map(|action| match action {
        BehaviorAction::Output(event) => qexed_cmd_block::ChainPulse::from_frame(event),
        _ => None,
    }).expect("chain pulse emitted");
    assert!(pulse.condition_met && pulse.submitted);
    assert_eq!(pulse.depth, 3);
    assert_eq!(pulse.facing, Direction::West);
}

#[test]
fn conditional_mode_uses_upstream_success_count_marker() {
    let host = TestHost::new();
    let address = addr(9);
    let state_id = impulse_state(true, Direction::North);
    host.place(address, state_id);
    let behavior = CommandBlockBehavior::new();
    let placed = behavior.on_placed(&host, &placed_event(address, state_id, 1));
    host.apply(&placed);

    let mut data = host.nbt_data(address).unwrap();
    assert!(data.conditional);
    assert!(!data.condition_met, "conditional block starts with conditionMet=false");
    data.command = "tp @s 0 64 0".to_owned();
    host.set_nbt(address, &data);

    // 后方上游 SuccessCount = 0 → markConditionMet(false) → 执行时不发命令。
    let fail = behavior.mark_condition_met_from_upstream(&host, address, false);
    host.apply(&fail);
    let tick_fail = behavior.on_scheduled_tick(&host, &tick_event(address, state_id, 2, TRIGGER_POWERED));
    host.apply(&tick_fail);
    assert!(host.commands.lock().unwrap().is_empty());
    assert_eq!(host.nbt_data(address).unwrap().success_count, 0);

    // 后方上游 SuccessCount > 0 → 条件通过。
    let ok = behavior.mark_condition_met_from_upstream(&host, address, true);
    host.apply(&ok);
    let tick_ok = behavior.on_scheduled_tick(&host, &tick_event(address, state_id, 3, TRIGGER_POWERED));
    host.apply(&tick_ok);
    assert_eq!(host.commands.lock().unwrap().len(), 1);
    assert_eq!(host.nbt_data(address).unwrap().success_count, 1);

    // 核心命令树回写失败结果后成功计数归零。
    let result = behavior.record_execution_result(&host, address, false);
    host.apply(&result);
    assert_eq!(host.nbt_data(address).unwrap().success_count, 0);
    assert_eq!(behavior.weak_power(&host, &power_query(address, state_id, 4)), 0);
}

#[test]
fn scheduled_tick_emits_command_and_updates_success_count() {
    let host = TestHost::new();
    let address = addr(11);
    let state_id = impulse_state(false, Direction::Up);
    host.place(address, state_id);
    let behavior = CommandBlockBehavior::new();
    host.apply(&behavior.on_placed(&host, &placed_event(address, state_id, 1)));

    let mut data = host.nbt_data(address).unwrap();
    data.command = "scoreboard players set #cb test 1".to_owned();
    host.set_nbt(address, &data);

    let outcome = behavior.on_scheduled_tick(&host, &tick_event(address, state_id, 5, TRIGGER_POWERED));
    assert!(outcome.handled);
    assert_eq!(outcome.schedule_ticks.len(), 0, "impulse is one-shot");
    assert_eq!(
        outcome.actions.iter().find_map(|a| match a {
            BehaviorAction::EmitCommand { command, source, address: a } =>
                Some((command.clone(), *source, *a)),
            _ => None,
        }),
        Some((
            "scoreboard players set #cb test 1".to_owned(),
            CommandSource::CommandBlock(address),
            address,
        ))
    );
    host.apply(&outcome);
    assert_eq!(host.nbt_data(address).unwrap().success_count, 1);
    assert!(host.outputs.lock().unwrap().iter().any(|event| matches!(
        event,
        OutputEvent::Frame { address: a, channel: FrameChannel::BlockEntity, .. } if *a == address
    )));

    let result = behavior.record_execution_result(&host, address, true);
    host.apply(&result);
    assert_eq!(host.nbt_data(address).unwrap().success_count, 1);
    assert_eq!(behavior.strong_power(&host, &power_query(address, state_id, 6)), 0);
    assert_eq!(behavior.weak_power(&host, &power_query(address, state_id, 6)), 1);
}

#[test]
fn redstone_signals_follow_vanilla_success_count() {
    let host = TestHost::new();
    let address = addr(13);
    let state_id = impulse_state(false, Direction::Down);
    host.place(address, state_id);
    let behavior = CommandBlockBehavior::new();
    host.apply(&behavior.on_placed(&host, &placed_event(address, state_id, 1)));

    let query = power_query(address, state_id, 2);
    assert_eq!(behavior.strong_power(&host, &query), 0);
    assert_eq!(behavior.weak_power(&host, &query), 0);

    for (success_count, expected) in [(1, 1), (9, 9), (15, 15), (42, 15), (-5, 0)] {
        let mut data = host.nbt_data(address).unwrap();
        data.success_count = success_count;
        host.set_nbt(address, &data);
        assert_eq!(behavior.weak_power(&host, &query), expected);
        assert_eq!(behavior.strong_power(&host, &query), 0);
    }
    // 非命令方块状态不输出信号。
    assert_eq!(behavior.weak_power(&host, &power_query(address, 0, 2)), 0);
}

#[test]
fn nbt_roundtrip_preserves_all_fields_and_broken_reads_nbt() {
    let host = TestHost::new();
    let address = addr(15);
    let state_id = repeating_state(true, Direction::East);
    host.place(address, state_id);
    let behavior = CommandBlockBehavior::new();

    let data = CommandBlockNbt {
        command: "say 中文命令 \"quoted\"".to_owned(),
        success_count: 7,
        auto: true,
        powered: false,
        condition_met: true,
        conditional: true,
    };
    let bytes = encode_command_block_nbt(address, &data).expect("encode");
    let text = String::from_utf8(bytes.clone()).expect("named NBT bytes are UTF-8-safe header");
    assert!(text.contains("SuccessCount"));
    assert!(text.contains("Command"));
    assert!(text.contains("auto"));
    assert_eq!(decode_command_block_nbt(&bytes), Some(data.clone()));
    assert_eq!(decode_command_block_nbt(b"not-nbt"), None);

    host.set_nbt(address, &data);
    assert_eq!(host.nbt_data(address), Some(data.clone()));
    assert_eq!(host.nbt_data(address).unwrap().signal_strength(), 7);

    let broken = behavior.on_broken(&host, &BrokenEvent {
        base: ctx(address, state_id, 3),
        breaker: None,
        tool_slot: None,
    });
    assert!(broken.handled);
    assert_eq!(broken.actions.len(), 1);
    assert_eq!(
        broken.actions[0],
        BehaviorAction::Output(OutputEvent::Frame {
            address,
            channel: FrameChannel::Custom,
            payload: bytes,
        })
    );
    // on_use 不绕过核心 GameMasterBlock 权限。
    assert!(behavior.on_use(&host, &UseEvent {
        base: ctx(address, state_id, 4),
        actor: ActorRef::from_core_handle(1),
        hand: Hand::Main,
        face: Direction::North,
        held_slot: ItemSlotRef::from_core_handle(0),
    }).is_noop());
}

#[test]
fn registry_override_and_unregister_restore_default() {
    let host = TestHost::new();
    let address = addr(17);
    let state_id = impulse_state(false, Direction::North);
    host.place(address, state_id);
    let mut registry = BlockBehaviorRegistry::with_default();
    let config: ConfigHandle = Arc::new(std::sync::RwLock::new(CommandBlockConfig::default()));
    register_default_behavior(&mut registry, Arc::clone(&config)).expect("register builtin");

    let ids = command_block_state_ids();
    assert_eq!(registry.registered_owner(state_id), Some(PLUGIN_ID));
    assert!(ids.iter().all(|&id| registry.registered_owner(id) == Some(PLUGIN_ID)));

    host.apply(&registry.on_placed(&host, &placed_event(address, state_id, 1)).unwrap());
    let mut data = host.nbt_data(address).unwrap();
    data.command = "say via-builtin".to_owned();
    host.set_nbt(address, &data);

    struct OverrideBehavior;
    impl BlockBehavior for OverrideBehavior {
        fn on_scheduled_tick(
            &self,
            _ctx: &dyn BlockContext,
            event: &ScheduledTickEvent,
        ) -> BehaviorOutcome {
            BehaviorOutcome::handled().with_action(BehaviorAction::EmitCommand {
                address: event.base.address,
                command: "say third-party".to_owned(),
                source: CommandSource::Script,
            })
        }
    }
    registry.register("third.party", ids.clone(), Arc::new(OverrideBehavior)).expect("override");
    assert_eq!(registry.ownership_stack(state_id), [PLUGIN_ID, "third.party"]);

    let overridden = registry.on_scheduled_tick(&host, &tick_event(address, state_id, 2, TRIGGER_POWERED)).unwrap();
    host.apply(&overridden);
    assert_eq!(host.commands.lock().unwrap()[0].1, "say third-party");

    assert_eq!(registry.unregister_plugin("third.party"), ids);
    assert_eq!(registry.registered_owner(state_id), Some(PLUGIN_ID));
    let restored = registry.on_scheduled_tick(&host, &tick_event(address, state_id, 3, TRIGGER_POWERED)).unwrap();
    host.apply(&restored);
    assert_eq!(host.commands.lock().unwrap()[1].1, "say via-builtin");
    assert_eq!(host.commands.lock().unwrap()[1].2, CommandSource::CommandBlock(address));

    assert_eq!(registry.unregister_plugin(PLUGIN_ID), ids);
    assert_eq!(registry.registered_owner(state_id), None);
    assert!(registry.on_scheduled_tick(&host, &tick_event(address, state_id, 4, TRIGGER_POWERED))
        .unwrap().is_noop());
}

#[test]
fn config_disable_and_command_budget_cap() {
    let host = TestHost::new();
    let state_id = impulse_state(false, Direction::North);
    let config: ConfigHandle = Arc::new(std::sync::RwLock::new(CommandBlockConfig {
        enable_command_blocks: false,
        max_commands_per_tick: 2,
        ..CommandBlockConfig::default()
    }));
    let behavior = CommandBlockBehavior::with_config_handle(Arc::clone(&config));
    let address = addr(19);
    host.place(address, state_id);
    assert!(behavior.on_placed(&host, &placed_event(address, state_id, 1)).is_noop());
    assert!(behavior.on_neighbor_changed(&host, &neighbor_event(
        address, state_id, 2, addr(20), powered_lever_state(), Direction::East,
    )).is_noop());
    assert!(behavior.on_scheduled_tick(&host, &tick_event(address, state_id, 3, TRIGGER_POWERED)).is_noop());
    assert_eq!(behavior.strong_power(&host, &power_query(address, state_id, 3)), 0);
    assert_eq!(behavior.weak_power(&host, &power_query(address, state_id, 3)), 0);

    // 重新启用并把预算设为 2/tick：同 tick 三个方块只有 2 条 EmitCommand。
    *config.write().unwrap() = CommandBlockConfig {
        enable_command_blocks: true,
        max_commands_per_tick: 2,
        ..CommandBlockConfig::default()
    };
    for x in 21..=23 {
        let a = addr(x);
        host.place(a, state_id);
        host.apply(&behavior.on_placed(&host, &placed_event(a, state_id, 4)));
        let mut data = host.nbt_data(a).unwrap();
        data.command = "say budget".to_owned();
        host.set_nbt(a, &data);
    }
    for x in 21..=23 {
        let outcome = behavior.on_scheduled_tick(&host, &tick_event(addr(x), state_id, 5, TRIGGER_POWERED));
        host.apply(&outcome);
    }
    assert_eq!(host.commands.lock().unwrap().len(), 2);
    // 下一 tick 预算重置。
    let next = behavior.on_scheduled_tick(&host, &tick_event(addr(23), state_id, 6, TRIGGER_POWERED));
    host.apply(&next);
    assert_eq!(host.commands.lock().unwrap().len(), 3);
}

#[test]
fn config_event_hot_reload_and_bounds_clamping() {
    let config: ConfigHandle = Arc::new(std::sync::RwLock::new(CommandBlockConfig::default()));
    let events = EventBus::new();
    let sub = subscribe_config_read(&events, PLUGIN_ID, Arc::clone(&config));

    let good = PluginConfigRead {
        plugin_id: PLUGIN_ID.to_owned(),
        name: qexed_cmd_block::CONFIG_NAME.to_owned(),
        content: Some(r#"{"enable_command_blocks":false,"max_commands_per_tick":9999,"max_chain_length":3,"auto_default":false}"#.to_owned()),
        error: None,
    };
    let mut event = good.clone();
    events.publish_to_plugin(PLUGIN_ID, &mut event);
    let current = qexed_cmd_block::current_config(&config);
    assert!(!current.enable_command_blocks);
    assert_eq!(current.max_commands_per_tick, 256, "clamped to registry budget");
    assert_eq!(current.max_chain_length, 3);
    assert!(!current.auto_default);

    // 非法 JSON、错误事件、其他插件/配置名均不覆盖当前配置。
    for bad in [
        PluginConfigRead { content: Some("{bad json".to_owned()), ..good.clone() },
        PluginConfigRead { error: Some("core parse failed".to_owned()), ..good.clone() },
        PluginConfigRead { plugin_id: "other.plugin".to_owned(), ..good.clone() },
        PluginConfigRead { name: "other_config".to_owned(), ..good },
    ] {
        let mut e = bad;
        events.publish_to_plugin(PLUGIN_ID, &mut e);
        assert_eq!(qexed_cmd_block::current_config(&config), current);
    }
    assert!(!apply_config_event(&config, &PluginConfigRead {
        content: None,
        ..current_event()
    }));
    events.unsubscribe(sub);
}

fn current_event() -> PluginConfigRead {
    PluginConfigRead {
        plugin_id: PLUGIN_ID.to_owned(),
        name: qexed_cmd_block::CONFIG_NAME.to_owned(),
        content: None,
        error: None,
    }
}

#[test]
fn batch_scheduled_ticks_are_deterministic_and_respect_chain_depth_limit() {
    let host = TestHost::new();
    let state_id = impulse_state(false, Direction::East);
    let config: ConfigHandle = Arc::new(std::sync::RwLock::new(CommandBlockConfig {
        max_chain_length: 3,
        ..CommandBlockConfig::default()
    }));
    let behavior = CommandBlockBehavior::with_config_handle(Arc::clone(&config));
    let mut registry = BlockBehaviorRegistry::with_default();
    registry.register(PLUGIN_ID, command_block_state_ids(), Arc::new(behavior)).expect("register");

    for x in [1, 2] {
        let a = addr(x);
        host.place(a, state_id);
        host.apply(&registry.on_placed(&host, &placed_event(a, state_id, 1)).unwrap());
        let mut data = host.nbt_data(a).unwrap();
        data.command = format!("say batch-{x}");
        host.set_nbt(a, &data);
    }
    let ticks = vec![
        ScheduledTick::new(4, COMMAND_BLOCK_PRIORITY, 9, addr(2), state_id, TRIGGER_POWERED),
        ScheduledTick::new(4, COMMAND_BLOCK_PRIORITY, 2, addr(1), state_id, TRIGGER_POWERED | (2 << CHAIN_DEPTH_SHIFT)),
        ScheduledTick::new(4, COMMAND_BLOCK_PRIORITY, 3, addr(3), state_id, TRIGGER_POWERED | (3 << CHAIN_DEPTH_SHIFT)),
    ];
    host.place(addr(3), state_id);
    host.apply(&registry.on_placed(&host, &placed_event(addr(3), state_id, 1)).unwrap());
    let mut data = host.nbt_data(addr(3)).unwrap();
    data.command = "say capped".to_owned();
    host.set_nbt(addr(3), &data);

    let outcome = registry.process_scheduled_ticks(&host, ticks.clone()).expect("batch");
    assert_eq!(outcome.handled_count, 3);
    let mut reversed = ticks;
    reversed.reverse();
    assert_eq!(outcome, registry.process_scheduled_ticks(&host, reversed).expect("batch reversed"));

    host.apply(&BehaviorOutcome {
        actions: outcome.actions,
        schedule_ticks: outcome.schedule_ticks,
        handled: outcome.handled_count > 0,
    });
    assert_eq!(host.commands.lock().unwrap().len(), 3);
    let pulses: Vec<_> = host.outputs.lock().unwrap().iter()
        .filter_map(qexed_cmd_block::ChainPulse::from_frame)
        .collect();
    // 深度 0 和 2 各发 1 个脉冲；深度 3 达到 max_chain_length=3 上限不再传播。
    assert_eq!(pulses.len(), 2);
    assert_eq!(pulses[0].depth, 3, "addr(1) depth 2 -> pulse depth 3");
    assert_eq!(pulses[1].depth, 1, "addr(2) depth 0 -> pulse depth 1");
}
