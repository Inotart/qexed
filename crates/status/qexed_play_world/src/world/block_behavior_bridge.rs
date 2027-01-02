//! `qexed_play_world` 宿主侧 `BlockContext` 实现与方块行为分发入口。
//!
//! 分层边界：
//! - 核心签发 [`BlockAddress`]（维度存在、世界高度边界、区块已加载）并校验
//!   `state_id < STATE_COUNT`；行为插件只能拿到 `&dyn BlockContext`，
//!   无法修改核心静态方块状态表（`static_facts` 只读委托 `qexed_block::meta`）。
//! - 注册表为空时所有分发入口与计划刻排空经 `block_behavior_active` 原子读早退，
//!   零堆分配、零锁竞争、原逻辑完全不变。
//! - 本桥仅搭好生产接线与动作按序执行，不迁移红石/命令方块/酿造台具体行为。

use super::*;
use qexed_block_behavior::{
    ActorRef, BehaviorOutcome, BlockContext, BrokenEvent, ContextError, FrameChannel,
    ItemSlotRef, NeighborChangedEvent, PlacedEvent, PowerQuery, RandomTickEvent,
    ScheduledTickEvent, StateUpdateFlags, UseEvent, is_valid_state_id,
};

/// 行为插件同步计划刻队列的宿主上限，防止单次异常行为无限入队。
const MAX_PENDING_BEHAVIOR_TICKS: usize = 4096;
const ITEM_SLOT_INDEX_BITS: u32 = 8;
const ITEM_SLOT_MASK: u64 = (1_u64 << ITEM_SLOT_INDEX_BITS) - 1;
/// `ActorRef` 保留 UUID 前 56 位（低 8 位清零），以便与 8 位槽位号无损打包到 `ItemSlotRef`。
const ACTOR_PREFIX_MASK: u64 = !0_u64 << ITEM_SLOT_INDEX_BITS;
const ACTOR_PACKED_MASK: u64 = ACTOR_PREFIX_MASK >> ITEM_SLOT_INDEX_BITS;
const CURSOR_SLOT_INDEX: usize = 36;

#[inline]
fn behavior_dimension(address: BlockAddress) -> Option<&'static str> {
    match address.dimension() {
        0 => Some(OVERWORLD),
        1 => Some(dimension::THE_NETHER),
        2 => Some(dimension::THE_END),
        _ => None,
    }
}

#[inline]
fn output_event_address(event: &OutputEvent) -> BlockAddress {
    match event {
        OutputEvent::Sound { address, .. }
        | OutputEvent::Particles { address, .. }
        | OutputEvent::Frame { address, .. } => *address,
    }
}

/// 由玩家 UUID 派生核心签发的不可变参与者句柄。
#[inline]
pub fn actor_handle_for(uuid: &Uuid) -> ActorRef {
    let bytes = uuid.as_bytes();
    let raw = u64::from_be_bytes([
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
    ]) & ACTOR_PREFIX_MASK;
    ActorRef::from_core_handle(raw)
}

/// 由参与者句柄与槽位编号派生核心签发的不可变槽位句柄（可逆校验）。
#[inline]
pub fn item_slot_handle_for(actor: ActorRef, index: usize) -> ItemSlotRef {
    let slot = (index as u64) & ITEM_SLOT_MASK;
    ItemSlotRef::from_core_handle(
        (slot << (64 - ITEM_SLOT_INDEX_BITS)) | ((actor.raw() >> ITEM_SLOT_INDEX_BITS) & ACTOR_PACKED_MASK),
    )
}

#[inline]
fn decode_item_slot(actor: ActorRef, slot: ItemSlotRef) -> Option<usize> {
    let raw = slot.raw();
    let index = (raw >> (64 - ITEM_SLOT_INDEX_BITS)) as usize;
    let prefix = (raw & ACTOR_PACKED_MASK) << ITEM_SLOT_INDEX_BITS;
    if prefix != actor.raw() || index > CURSOR_SLOT_INDEX {
        return None;
    }
    Some(index)
}

impl PlayWorld {
    fn find_actor_uuid(&self, actor: ActorRef) -> Option<Uuid> {
        self.players.fold_shards(None, |found: Option<Uuid>, map| {
            if found.is_some() {
                return found;
            }
            map.keys()
                .copied()
                .find(|uuid| actor_handle_for(uuid) == actor)
        })
    }

    /// 核心签发 [`BlockAddress`]：仅当维度为原版三维度、坐标在世界高度内且区块已缓存时返回。
    /// 行为插件不得自行拼装坐标，所有事件地址均须经此入口或同等核心校验。
    pub fn core_block_address(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
    ) -> Option<BlockAddress> {
        let dim = dimension::normalize(dimension)?;
        let dim_id = match dim.as_str() {
            OVERWORLD => 0,
            dimension::THE_NETHER => 1,
            dimension::THE_END => 2,
            _ => return None,
        };
        if !(MIN_Y..MIN_Y + crate::codec::CHUNK_HEIGHT).contains(&y) {
            return None;
        }
        self.chunk_arc(&dim, x.div_euclid(16), z.div_euclid(16))?;
        Some(BlockAddress::from_core_validated(dim_id, x, y, z))
    }

    #[inline]
    fn validated_behavior_address(&self, address: BlockAddress) -> Option<&'static str> {
        let dim = behavior_dimension(address)?;
        if !(MIN_Y..MIN_Y + crate::codec::CHUNK_HEIGHT).contains(&address.y()) {
            return None;
        }
        self.chunk_arc(dim, address.x().div_euclid(16), address.z().div_euclid(16))?;
        Some(dim)
    }

    /// 注册表非空快路径标志；空注册表时所有行为分发入口零开销直通。
    #[inline]
    pub(super) fn has_block_behaviors(&self) -> bool {
        self.block_behavior_active.load(Ordering::Acquire)
    }

    #[inline]
    fn next_behavior_sequence(&self) -> u64 {
        self.block_behavior_seq.fetch_add(1, Ordering::Relaxed)
    }

    /// 行为插件输出的只读事件快照（音效/粒子/发帧声明），供核心输出通道消费。
    pub fn block_behavior_outputs(&self) -> Vec<OutputEvent> {
        self.block_behavior_outputs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// 行为插件提出的声明式命令请求；解析与权限判定始终归核心命令树。
    pub fn block_behavior_command_requests(&self) -> Vec<(BlockAddress, String, CommandSource)> {
        self.block_behavior_commands
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// 行为动作执行日志（当前记录 SetState / SetBlockEntityNbt，供回放与测试观测）。
    pub fn block_behavior_action_log(&self) -> Vec<BehaviorAction> {
        self.block_behavior_actions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// 由宿主入队一条同步计划刻并赋予单调 `sequence`。
    pub fn schedule_behavior_tick(&self, mut tick: ScheduledTick) -> Result<(), ContextError> {
        if !is_valid_state_id(tick.state_id) {
            return Err(ContextError::InvalidStateId(tick.state_id));
        }
        if self.validated_behavior_address(tick.address).is_none() {
            return Err(ContextError::UnloadedAddress(tick.address));
        }
        tick.sequence = self.next_behavior_sequence();
        let mut queue = self
            .block_behavior_ticks
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if queue.len() >= MAX_PENDING_BEHAVIOR_TICKS {
            return Err(ContextError::ScheduleRejected(tick));
        }
        queue.push(tick);
        Ok(())
    }

    /// 按 `BehaviorOutcome.actions` 声明顺序执行动作，并将下级计划刻交还宿主队列；
    /// 返回需要下发给客户端的帧。
    fn apply_behavior_outcome(&self, outcome: BehaviorOutcome) -> ReplyFrames {
        let mut frames = ReplyFrames::new();
        for action in outcome.actions {
            match action {
                BehaviorAction::SetState {
                    address,
                    state_id,
                    flags,
                } => {
                    if let Ok(changed) = self.set_state_id(address, state_id, flags)
                        && changed
                    {
                        frames.push((
                            PACKET_BLOCK_UPDATE,
                            block_update_payload(
                                (address.x(), address.y(), address.z()),
                                state_id,
                            ),
                        ));
                    }
                    self.block_behavior_actions
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push(BehaviorAction::SetState {
                            address,
                            state_id,
                            flags,
                        });
                }
                BehaviorAction::SetBlockEntityNbt { address, nbt } => {
                    if self.set_block_entity_nbt(address, &nbt).is_ok() {
                        self.block_behavior_actions
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .push(BehaviorAction::SetBlockEntityNbt {
                                address,
                                nbt,
                            });
                    }
                }
                BehaviorAction::DeductItem { actor, slot, count } => {
                    let _ = self.deduct_item(actor, slot, count);
                }
                BehaviorAction::DropItem { address, payload } => {
                    frames.extend(self.spawn_behavior_drop(address, &payload));
                }
                BehaviorAction::EmitCommand {
                    address,
                    command,
                    source,
                } => {
                    self.block_behavior_commands
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push((address, command, source));
                }
                BehaviorAction::Output(event) => {
                    frames.extend(self.handle_behavior_output(event));
                }
            }
        }
        for tick in outcome.schedule_ticks {
            let _ = self.schedule_behavior_tick(tick);
        }
        frames
    }

    fn handle_behavior_output(&self, event: OutputEvent) -> ReplyFrames {
        if self.emit_output(event.clone()).is_err() {
            return Vec::new();
        }
        match event {
            OutputEvent::Frame {
                address,
                channel,
                payload,
            } => match channel {
                FrameChannel::BlockState if payload.len() == 5 => {
                    let state_id = u32::from_be_bytes([
                        payload[1], payload[2], payload[3], payload[4],
                    ]);
                    vec![(
                        PACKET_BLOCK_UPDATE,
                        block_update_payload((address.x(), address.y(), address.z()), state_id),
                    )]
                }
                FrameChannel::BlockState
                | FrameChannel::BlockEntity
                | FrameChannel::Effect
                | FrameChannel::Custom => Vec::new(),
            },
            OutputEvent::Sound { .. } | OutputEvent::Particles { .. } => Vec::new(),
        }
    }

    /// 将行为输出的不透明物品栈字节解析为宿主物品并生成物理掉落物。
    fn spawn_behavior_drop(&self, address: BlockAddress, payload: &[u8]) -> ReplyFrames {
        if self.validated_behavior_address(address).is_none() {
            return Vec::new();
        }
        let Ok((_, tag)) = qexed_nbt::named::from_slice(payload) else {
            return Vec::new();
        };
        let Some((_, stack)) = block_entities::item_from_nbt(&tag, self.registry) else {
            return Vec::new();
        };
        if stack.is_empty() {
            return Vec::new();
        }
        let entity_id = self.dropped_items.allocate_id();
        let drop = drops::DroppedItem {
            entity_id,
            uuid: DropStore::stable_uuid(entity_id),
            dimension: behavior_dimension(address)
                .unwrap_or(OVERWORLD)
                .to_string(),
            stack,
            x: address.x() as f64 + 0.5,
            y: address.y() as f64 + 0.5,
            z: address.z() as f64 + 0.5,
            age_ticks: 0,
            on_ground: false,
            motion: (0.0, 0.05, 0.0),
        };
        let frames = drop.spawn_frames();
        self.dropped_items.insert(drop);
        frames
    }

    /// 帧出口按当前世界 tick 排空到期行为计划刻；注册表为空时零开销直通。
    pub fn flush_block_behavior_ticks(&self) {
        if !self.has_block_behaviors() {
            return;
        }
        let now = self.world_tick.load(Ordering::Relaxed);
        let budget = self
            .block_behavior_registry
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .budget();
        let due = {
            let mut queue = self
                .block_behavior_ticks
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if queue.is_empty() {
                return;
            }
            let mut due = Vec::new();
            let mut remaining = Vec::with_capacity(queue.len());
            for tick in queue.drain(..) {
                if due.len() < budget && tick.tick <= now {
                    due.push(tick);
                } else {
                    remaining.push(tick);
                }
            }
            *queue = remaining;
            due
        };
        if due.is_empty() {
            return;
        }
        let outcome = match self
            .block_behavior_registry
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .process_scheduled_ticks(self, due)
        {
            Ok(outcome) => outcome,
            Err(_) => return,
        };
        let frames = self.apply_behavior_outcome(BehaviorOutcome {
            actions: outcome.actions,
            schedule_ticks: outcome.schedule_ticks,
            handled: outcome.handled_count > 0,
        });
        if !frames.is_empty() {
            self.broadcast_except_in_now(&Uuid::nil(), None, &frames);
        }
    }

    /// 放置分发入口：空注册表零开销直通，原逻辑完全不变。
    #[inline]
    pub fn dispatch_block_placed(&self, event: &PlacedEvent) -> ReplyFrames {
        if !self.has_block_behaviors() {
            return Vec::new();
        }
        let outcome = match self
            .block_behavior_registry
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .on_placed(self, event)
        {
            Ok(outcome) => outcome,
            Err(_) => return Vec::new(),
        };
        self.apply_behavior_outcome(outcome)
    }

    /// 破坏分发入口：空注册表零开销直通。
    #[inline]
    pub fn dispatch_block_broken(&self, event: &BrokenEvent) -> ReplyFrames {
        if !self.has_block_behaviors() {
            return Vec::new();
        }
        let outcome = match self
            .block_behavior_registry
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .on_broken(self, event)
        {
            Ok(outcome) => outcome,
            Err(_) => return Vec::new(),
        };
        self.apply_behavior_outcome(outcome)
    }

    /// 邻块更新分发入口：空注册表零开销直通。
    #[inline]
    pub fn dispatch_neighbor_changed(&self, event: &NeighborChangedEvent) -> ReplyFrames {
        if !self.has_block_behaviors() {
            return Vec::new();
        }
        let outcome = match self
            .block_behavior_registry
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .on_neighbor_changed(self, event)
        {
            Ok(outcome) => outcome,
            Err(_) => return Vec::new(),
        };
        self.apply_behavior_outcome(outcome)
    }

    /// 方块交互分发入口：空注册表零开销直通。
    #[inline]
    pub fn dispatch_block_use(&self, event: &UseEvent) -> ReplyFrames {
        if !self.has_block_behaviors() {
            return Vec::new();
        }
        let outcome = match self
            .block_behavior_registry
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .on_use(self, event)
        {
            Ok(outcome) => outcome,
            Err(_) => return Vec::new(),
        };
        self.apply_behavior_outcome(outcome)
    }

    /// 随机刻分发入口：空注册表零开销直通。
    #[inline]
    pub fn dispatch_random_tick(&self, event: &RandomTickEvent) -> ReplyFrames {
        if !self.has_block_behaviors() {
            return Vec::new();
        }
        let outcome = match self
            .block_behavior_registry
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .on_random_tick(self, event)
        {
            Ok(outcome) => outcome,
            Err(_) => return Vec::new(),
        };
        self.apply_behavior_outcome(outcome)
    }

    /// 单条计划刻分发入口：空注册表零开销直通。
    #[inline]
    pub fn dispatch_scheduled_tick(&self, event: &ScheduledTickEvent) -> ReplyFrames {
        if !self.has_block_behaviors() {
            return Vec::new();
        }
        let outcome = match self
            .block_behavior_registry
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .on_scheduled_tick(self, event)
        {
            Ok(outcome) => outcome,
            Err(_) => return Vec::new(),
        };
        self.apply_behavior_outcome(outcome)
    }

    /// 红石强信号查询：空注册表零开销直通并返回核心默认 0。
    #[inline]
    pub fn dispatch_strong_power(&self, query: &PowerQuery) -> Option<u8> {
        if !self.has_block_behaviors() {
            return Some(0);
        }
        self.block_behavior_registry
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .strong_power(self, query)
            .ok()
    }

    /// 红石弱信号查询：空注册表零开销直通并返回核心默认 0。
    #[inline]
    pub fn dispatch_weak_power(&self, query: &PowerQuery) -> Option<u8> {
        if !self.has_block_behaviors() {
            return Some(0);
        }
        self.block_behavior_registry
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .weak_power(self, query)
            .ok()
    }
}

impl BlockContext for PlayWorld {
    fn state_id(&self, address: BlockAddress) -> Option<u32> {
        let dim = self.validated_behavior_address(address)?;
        self.get_block_cached(dim, address.x(), address.y(), address.z())
    }

    fn set_state_id(
        &self,
        address: BlockAddress,
        state_id: u32,
        _flags: StateUpdateFlags,
    ) -> Result<bool, ContextError> {
        if !is_valid_state_id(state_id) {
            return Err(ContextError::InvalidStateId(state_id));
        }
        let dim = self
            .validated_behavior_address(address)
            .ok_or(ContextError::UnloadedAddress(address))?;
        let prev = self
            .set_block_in(dim, address.x(), address.y(), address.z(), state_id)
            .ok_or(ContextError::UnloadedAddress(address))?;
        Ok(prev != state_id)
    }

    fn block_entity_nbt(&self, address: BlockAddress) -> Option<Vec<u8>> {
        let dim = self.validated_behavior_address(address)?;
        let entity = self.block_entity(dim, address.x(), address.y(), address.z())?;
        qexed_nbt::named::to_vec("", &entity.to_nbt()).ok()
    }

    fn set_block_entity_nbt(&self, address: BlockAddress, nbt: &[u8]) -> Result<(), ContextError> {
        let dim = self
            .validated_behavior_address(address)
            .ok_or(ContextError::UnloadedAddress(address))?;
        let (_, tag) = qexed_nbt::named::from_slice(nbt)
            .map_err(|_| ContextError::InvalidNbt(address))?;
        let entity = BlockEntity::from_nbt(&tag).ok_or(ContextError::InvalidNbt(address))?;
        if (entity.x, entity.y, entity.z) != (address.x(), address.y(), address.z()) {
            return Err(ContextError::InvalidNbt(address));
        }
        let frames = self.set_block_entity(dim, entity);
        if !frames.is_empty() {
            self.broadcast_except_in(&Uuid::nil(), Some(dim), &frames);
        }
        Ok(())
    }

    fn item_stack_bytes(&self, actor: ActorRef, slot: ItemSlotRef) -> Option<Vec<u8>> {
        let index = decode_item_slot(actor, slot)?;
        let uuid = self.find_actor_uuid(actor)?;
        let players = self.players.lock_shard(&uuid);
        let session = players.get(&uuid)?;
        let stack = if index == CURSOR_SLOT_INDEX {
            &session.inventory.cursor
        } else {
            session.inventory.slots.get(index)?
        };
        if stack.is_empty() {
            return None;
        }
        qexed_nbt::named::to_vec(
            "Item",
            &block_entities::item_to_nbt(stack, index as i32, self.registry),
        )
        .ok()
    }

    fn deduct_item(
        &self,
        actor: ActorRef,
        slot: ItemSlotRef,
        count: u32,
    ) -> Result<u32, ContextError> {
        let index = decode_item_slot(actor, slot)
            .ok_or(ContextError::InvalidItemHandle(slot))?;
        let uuid = self
            .find_actor_uuid(actor)
            .ok_or(ContextError::InvalidItemHandle(slot))?;
        let frames = {
            let mut players = self.players.lock_shard(&uuid);
            let session = players
                .get_mut(&uuid)
                .ok_or(ContextError::InvalidItemHandle(slot))?;
            let target = if index == CURSOR_SLOT_INDEX {
                &mut session.inventory.cursor
            } else {
                session
                    .inventory
                    .slots
                    .get_mut(index)
                    .ok_or(ContextError::InvalidItemHandle(slot))?
            };
            if count == 0 {
                return Ok(0);
            }
            let available = u32::try_from(target.count.max(0)).unwrap_or(0);
            if available < count {
                return Err(ContextError::InsufficientItems {
                    slot,
                    requested: count,
                });
            }
            target.count -= count as i32;
            if target.count <= 0 {
                *target = ItemStack::empty();
            }
            vec![(
                PACKET_CONTAINER_SET_CONTENT,
                container_set_content_payload(&session.inventory.slots),
            )]
        };
        self.broadcasts.push_broadcast(uuid, frames);
        Ok(count)
    }

    fn schedule_tick(&self, tick: ScheduledTick) -> Result<(), ContextError> {
        self.schedule_behavior_tick(tick)
    }

    fn emit_output(&self, event: OutputEvent) -> Result<(), ContextError> {
        if self
            .validated_behavior_address(output_event_address(&event))
            .is_none()
        {
            return Err(ContextError::OutputRejected);
        }
        self.block_behavior_outputs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(event);
        Ok(())
    }
}
