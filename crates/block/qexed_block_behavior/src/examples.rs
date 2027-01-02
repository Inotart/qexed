//! 红石 / 命令方块 / 酿造台的最小行为示例。
//!
//! 仅用于说明「插件只给纯数据结果 + 受控门面调用」的迁移范式，
//! 不追求 26.4.1 全量玩法 parity；生产实现由宿主在 `PlayWorld` 接线后替换。

use crate::behavior::{
    BehaviorAction, BehaviorOutcome, BlockBehavior, BrokenEvent, NeighborChangedEvent, PlacedEvent,
    PowerQuery, RandomTickEvent, ScheduledTick, ScheduledTickEvent, UseEvent,
};
use crate::context::{
    ActorRef, BlockContext, FrameChannel, ItemSlotRef, OutputEvent, StateUpdateFlags,
};

/// 红石传播的默认计划刻优先级。
pub const REDSTONE_DEFAULT_PRIORITY: u8 = 0;

/// 红石线行为示例：同步、确定性、按状态强度衰减传播。
///
/// `state_by_power` 由宿主根据 `qexed_block` 静态状态表只读注入，
/// 插件本身不处理也不修改 37,840 条静态状态定义。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RedstoneWireBehavior {
    pub state_by_power: [u32; 16],
}

impl RedstoneWireBehavior {
    #[inline]
    pub fn new(state_by_power: [u32; 16]) -> Self {
        Self { state_by_power }
    }

    #[inline]
    pub fn power_of_state(&self, state_id: u32) -> Option<u8> {
        self.state_by_power
            .iter()
            .position(|&id| id == state_id)
            .map(|power| power as u8)
    }

    fn schedule_recompute(&self, base: &crate::BehaviorContext) -> BehaviorOutcome {
        let payload = self.power_of_state(base.state_id).unwrap_or(0) as u32;
        BehaviorOutcome::empty().with_tick(ScheduledTick::new(
            base.tick + 1,
            REDSTONE_DEFAULT_PRIORITY,
            base.seed,
            base.address,
            base.state_id,
            payload,
        ))
    }
}

impl BlockBehavior for RedstoneWireBehavior {
    fn on_placed(
        &self,
        _ctx: &dyn BlockContext,
        event: &PlacedEvent,
    ) -> BehaviorOutcome {
        self.schedule_recompute(&event.base)
    }

    fn on_neighbor_changed(
        &self,
        _ctx: &dyn BlockContext,
        event: &NeighborChangedEvent,
    ) -> BehaviorOutcome {
        self.schedule_recompute(&event.base)
    }

    fn on_scheduled_tick(
        &self,
        _ctx: &dyn BlockContext,
        event: &ScheduledTickEvent,
    ) -> BehaviorOutcome {
        // 每跳衰减 1，纯函数计算，无跨帧可变缓存。
        let next_power = (event.payload.min(15) as u8).saturating_sub(1);
        let target_state = self.state_by_power[next_power as usize];
        let address = event.base.address;
        let mut outcome = BehaviorOutcome::handled();

        if target_state != event.base.state_id {
            outcome = outcome
                .with_action(BehaviorAction::SetState {
                    address,
                    state_id: target_state,
                    flags: StateUpdateFlags::NEIGHBORS | StateUpdateFlags::CLIENTS,
                })
                .with_action(BehaviorAction::Output(OutputEvent::sound(
                    address,
                    "block.redstone_wire.click",
                )));
        }
        if next_power > 0 {
            outcome = outcome.with_tick(ScheduledTick::new(
                event.base.tick + 1,
                REDSTONE_DEFAULT_PRIORITY,
                event.base.seed,
                address,
                target_state,
                next_power as u32,
            ));
        }
        outcome
    }

    fn strong_power(&self, _ctx: &dyn BlockContext, _query: &PowerQuery) -> u8 {
        0
    }

    fn weak_power(&self, _ctx: &dyn BlockContext, query: &PowerQuery) -> u8 {
        self.power_of_state(query.base.state_id).unwrap_or(0)
    }
}

/// 命令方块行为示例：只读取 NBT 并声明 `EmitCommand`，
/// 权限校验与命令树执行始终由核心完成。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandBlockBehavior {
    pub default_command: String,
}

impl Default for CommandBlockBehavior {
    fn default() -> Self {
        Self {
            default_command: "say hello".to_owned(),
        }
    }
}

/// 示例最小 NBT 字节格式：`b'C' + UTF-8 命令`。
/// 生产宿主改用 `qexed_nbt` 序列化 `CommandBlockEntity`。
#[inline]
pub fn encode_command_nbt(command: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(command.len() + 1);
    bytes.push(b'C');
    bytes.extend_from_slice(command.as_bytes());
    bytes
}

#[inline]
pub fn decode_command_nbt(bytes: &[u8]) -> Option<&str> {
    core::str::from_utf8(bytes.strip_prefix(b"C")?).ok()
}

impl CommandBlockBehavior {
    fn emit_stored_command(
        &self,
        ctx: &dyn BlockContext,
        base: &crate::BehaviorContext,
    ) -> BehaviorOutcome {
        let command = ctx
            .block_entity_nbt(base.address)
            .and_then(|bytes| decode_command_nbt(&bytes).map(str::to_owned))
            .unwrap_or_else(|| self.default_command.clone());
        BehaviorOutcome::handled()
            .with_action(BehaviorAction::EmitCommand {
                address: base.address,
                command,
                source: crate::CommandSource::CommandBlock(base.address),
            })
            .with_action(BehaviorAction::Output(OutputEvent::frame(
                base.address,
                FrameChannel::Effect,
                vec![0],
            )))
    }
}

impl BlockBehavior for CommandBlockBehavior {
    fn on_placed(&self, _ctx: &dyn BlockContext, event: &PlacedEvent) -> BehaviorOutcome {
        BehaviorOutcome::handled()
            .with_action(BehaviorAction::SetBlockEntityNbt {
                address: event.base.address,
                nbt: encode_command_nbt(&self.default_command),
            })
            .with_action(BehaviorAction::Output(OutputEvent::frame(
                event.base.address,
                FrameChannel::BlockEntity,
                vec![0],
            )))
    }

    fn on_use(&self, ctx: &dyn BlockContext, event: &UseEvent) -> BehaviorOutcome {
        self.emit_stored_command(ctx, &event.base)
    }

    fn on_neighbor_changed(
        &self,
        ctx: &dyn BlockContext,
        event: &NeighborChangedEvent,
    ) -> BehaviorOutcome {
        self.emit_stored_command(ctx, &event.base)
    }

    fn on_scheduled_tick(
        &self,
        ctx: &dyn BlockContext,
        event: &ScheduledTickEvent,
    ) -> BehaviorOutcome {
        self.emit_stored_command(ctx, &event.base)
    }
}

/// 酿造台行为示例：通过门面读写不透明 NBT 字节、查询/扣减物品栈句柄。
///
/// 示例最小 NBT 字节格式（18 字节，小端）：
/// `[0..2) 剩余 tick | [2..10) 持有者 ActorRef | [10..18) 原料槽 ItemSlotRef`。
/// 生产宿主替换为真实方块实体 NBT 编码。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrewingStandBehavior {
    pub brew_ticks: u16,
}

/// 示例产物掉落的不透明物品栈字节（生产由核心 `qexed_item` 编码）。
pub const EXAMPLE_POTION_DROP: [u8; 2] = [0xB7, 0x00];

impl Default for BrewingStandBehavior {
    fn default() -> Self {
        Self { brew_ticks: 20 }
    }
}

#[inline]
pub fn encode_brewing_nbt(
    remaining_ticks: u16,
    actor: ActorRef,
    ingredient_slot: ItemSlotRef,
) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(18);
    bytes.extend_from_slice(&remaining_ticks.to_le_bytes());
    bytes.extend_from_slice(&actor.raw().to_le_bytes());
    bytes.extend_from_slice(&ingredient_slot.raw().to_le_bytes());
    bytes
}

#[inline]
pub fn decode_brewing_nbt(bytes: &[u8]) -> Option<(u16, ActorRef, ItemSlotRef)> {
    if bytes.len() != 18 {
        return None;
    }
    let remaining = u16::from_le_bytes([bytes[0], bytes[1]]);
    let actor = u64::from_le_bytes(bytes[2..10].try_into().ok()?);
    let slot = u64::from_le_bytes(bytes[10..18].try_into().ok()?);
    Some((
        remaining,
        ActorRef::from_core_handle(actor),
        ItemSlotRef::from_core_handle(slot),
    ))
}

impl BlockBehavior for BrewingStandBehavior {
    fn on_use(&self, _ctx: &dyn BlockContext, event: &UseEvent) -> BehaviorOutcome {
        let address = event.base.address;
        let nbt = encode_brewing_nbt(self.brew_ticks, event.actor, event.held_slot);
        BehaviorOutcome::handled()
            .with_action(BehaviorAction::SetBlockEntityNbt { address, nbt })
            .with_action(BehaviorAction::Output(OutputEvent::frame(
                address,
                FrameChannel::BlockEntity,
                vec![1],
            )))
            .with_tick(ScheduledTick::new(
                event.base.tick + 1,
                1,
                event.base.seed,
                address,
                event.base.state_id,
                self.brew_ticks as u32,
            ))
    }

    fn on_scheduled_tick(
        &self,
        ctx: &dyn BlockContext,
        event: &ScheduledTickEvent,
    ) -> BehaviorOutcome {
        let base = &event.base;
        let Some((remaining, actor, ingredient)) =
            ctx.block_entity_nbt(base.address)
                .as_deref()
                .and_then(decode_brewing_nbt)
        else {
            return BehaviorOutcome::empty();
        };

        if remaining > 1 {
            let next = remaining - 1;
            return BehaviorOutcome::handled()
                .with_action(BehaviorAction::SetBlockEntityNbt {
                    address: base.address,
                    nbt: encode_brewing_nbt(next, actor, ingredient),
                })
                .with_tick(ScheduledTick::new(
                    base.tick + 1,
                    1,
                    base.seed,
                    base.address,
                    base.state_id,
                    next as u32,
                ));
        }

        let mut outcome = BehaviorOutcome::handled();
        if ctx.item_stack_bytes(actor, ingredient).is_some()
            && ctx.deduct_item(actor, ingredient, 1).is_ok()
        {
            outcome = outcome
                .with_action(BehaviorAction::SetBlockEntityNbt {
                    address: base.address,
                    nbt: encode_brewing_nbt(0, actor, ingredient),
                })
                .with_action(BehaviorAction::DropItem {
                    address: base.address,
                    payload: EXAMPLE_POTION_DROP.to_vec(),
                })
                .with_action(BehaviorAction::Output(OutputEvent::particles(
                    base.address,
                    "minecraft:brewing",
                    4,
                )))
                .with_action(BehaviorAction::Output(OutputEvent::sound(
                    base.address,
                    "block.brewing_stand.brew",
                )));
        } else {
            // 原料不足：确定性失败帧，由核心决定后续处理。
            outcome = outcome.with_action(BehaviorAction::Output(OutputEvent::frame(
                base.address,
                FrameChannel::Effect,
                vec![1],
            )));
        }
        outcome
    }

    fn on_random_tick(
        &self,
        _ctx: &dyn BlockContext,
        _event: &RandomTickEvent,
    ) -> BehaviorOutcome {
        BehaviorOutcome::empty()
    }

    fn on_broken(&self, _ctx: &dyn BlockContext, _event: &BrokenEvent) -> BehaviorOutcome {
        BehaviorOutcome::empty()
    }
}
