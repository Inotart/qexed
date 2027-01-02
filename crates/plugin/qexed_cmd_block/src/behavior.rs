//! 26.4.1 命令方块行为实现（`BlockBehavior`）。
//!
//! 依据 `javap -c -p` 反编译 `CommandBlock` / `CommandBlockEntity` / `BaseCommandBlock`：
//! - `neighborChanged` → `setPoweredAndUpdate`：仅脉冲（`Mode.REDSTONE`）在红石上升沿
//!   且 `!auto` 时 `markConditionMet()` 并 `scheduleTick(..., 1)`；
//! - `tick`：`Mode.AUTO`（循环）每 tick 自调度并条件执行，
//!   `Mode.REDSTONE`（脉冲）单次执行，`Mode.SEQUENCE`（连锁）由上游 `executeChain` 驱动；
//! - `execute` / `executeChain`：`performCommand` 后沿 `FACING` 传播连锁，
//!   受 `MAX_COMMAND_SEQUENCE_LENGTH` 限制；条件模式读取后方方块 `SuccessCount > 0`；
//! - `getAnalogOutputSignal` → `SuccessCount`，强信号为 0。
//!
//! 命令解析、权限与执行始终归核心命令树：插件只经 [`BehaviorAction::EmitCommand`]
//! 提交命令字符串，并通过 [`CommandBlockBehavior::record_execution_result`]
//! 供核心回写真实成功计数。

use std::sync::Mutex;

use qexed_block_behavior::{
    BehaviorAction, BehaviorContext, BehaviorOutcome, BlockBehavior, BlockContext, BrokenEvent,
    CommandSource, FrameChannel, NeighborChangedEvent, OutputEvent, PlacedEvent, PowerQuery,
    ScheduledTick, ScheduledTickEvent, StateUpdateFlags,
};

use crate::config::{CommandBlockConfig, ConfigHandle, current_config};
use crate::nbt::{
    ChainPulse, CommandBlockNbt, decode_command_block_nbt, encode_command_block_nbt,
};
use crate::state::{CommandBlockKind, CommandBlockStateSpec, decode_state_id, is_command_block_state};

/// 命令方块计划刻优先级（大于默认红石相位 0，确保红石信号先稳定）。
pub const COMMAND_BLOCK_PRIORITY: u8 = 2;

/// 计划刻 `payload` 位 0：红石供电有效（现实信号由核心红石求值器最终判定）。
pub const TRIGGER_POWERED: u32 = 1 << 0;
/// 计划刻 `payload` 位 1：条件模式判定通过（上游 `SuccessCount > 0`）。
pub const TRIGGER_CONDITION_MET: u32 = 1 << 1;
/// 计划刻 `payload` 位 8..32：连锁深度（`max_command_sequence_length`）。
pub const CHAIN_DEPTH_SHIFT: u32 = 8;
pub const CHAIN_DEPTH_MASK: u32 = 0x00FF_FFFF;

/// 仅保存当前 tick 的已用命令数的确定性预算门（tick 变化即重置，无跨帧累积状态）。
#[derive(Debug, Default)]
struct TickBudget {
    tick: u64,
    used: usize,
}

/// 命令方块行为插件主体；无跨帧可变全局状态，可安全由 `Arc<dyn BlockBehavior>` 共享。
#[derive(Debug)]
pub struct CommandBlockBehavior {
    config: ConfigHandle,
    budget: Mutex<TickBudget>,
}

impl CommandBlockBehavior {
    /// 使用默认配置构造行为。
    #[must_use]
    pub fn new() -> Self {
        Self::with_config_handle(crate::config::ConfigHandle::default())
    }

    /// 使用共享配置句柄构造（核心 `PluginConfigRead` 热更新即时生效）。
    #[must_use]
    pub fn with_config_handle(config: ConfigHandle) -> Self {
        Self {
            config,
            budget: Mutex::new(TickBudget::default()),
        }
    }

    /// 使用固定配置构造（便于嵌入与测试）。
    #[must_use]
    pub fn with_config(config: CommandBlockConfig) -> Self {
        Self::with_config_handle(std::sync::Arc::new(std::sync::RwLock::new(config)))
    }

    /// 当前生效配置。
    #[must_use]
    pub fn config(&self) -> CommandBlockConfig {
        current_config(&self.config)
    }

    /// 确定性预算预约；仅统计当前 tick，超限不提交命令。
    fn try_reserve(&self, tick: u64, limit: usize) -> bool {
        let mut state = self.budget.lock().unwrap_or_else(|err| err.into_inner());
        if state.tick != tick {
            state.tick = tick;
            state.used = 0;
        }
        if state.used >= limit {
            return false;
        }
        state.used += 1;
        true
    }

    /// 核心命令树执行完毕后回写权威 `SuccessCount`（`1` 成功 / `0` 失败）。
    #[must_use]
    pub fn record_execution_result(
        &self,
        ctx: &dyn BlockContext,
        address: qexed_block_behavior::BlockAddress,
        success: bool,
    ) -> BehaviorOutcome {
        if !self.config().enable_command_blocks {
            return BehaviorOutcome::empty();
        }
        let Some(mut data) = ctx.block_entity_nbt(address).as_deref().and_then(decode_command_block_nbt) else {
            return BehaviorOutcome::empty();
        };
        data.success_count = i32::from(success);
        data.condition_met = success;
        nbt_write_outcome(address, &data)
    }

    /// 对齐 `CommandBlockEntity.markConditionMet()`：
    /// 条件方块读取后方命令方块 `SuccessCount > 0` 后由宿主调用本方法更新 `conditionMet`。
    #[must_use]
    pub fn mark_condition_met_from_upstream(
        &self,
        ctx: &dyn BlockContext,
        address: qexed_block_behavior::BlockAddress,
        upstream_success: bool,
    ) -> BehaviorOutcome {
        if !self.config().enable_command_blocks {
            return BehaviorOutcome::empty();
        }
        let state_id = ctx.state_id(address);
        let spec = state_id.and_then(decode_state_id);
        let Some(spec) = spec else {
            return BehaviorOutcome::empty();
        };
        let Some(mut data) = ctx.block_entity_nbt(address).as_deref().and_then(decode_command_block_nbt) else {
            return BehaviorOutcome::empty();
        };
        if spec.conditional {
            data.condition_met = upstream_success;
            data.success_count = 0;
        } else {
            data.condition_met = true;
        }
        nbt_write_outcome(address, &data)
    }

    fn schedule_tick(&self, base: &BehaviorContext, spec: CommandBlockStateSpec, payload: u32) -> ScheduledTick {
        ScheduledTick::new(
            base.tick + 1,
            COMMAND_BLOCK_PRIORITY,
            base.seed,
            base.address,
            spec.state_id,
            payload,
        )
    }

    fn on_neighbor_changed_impl(
        &self,
        ctx: &dyn BlockContext,
        event: &NeighborChangedEvent,
        spec: CommandBlockStateSpec,
        cfg: &CommandBlockConfig,
    ) -> BehaviorOutcome {
        let mut data = read_or_default(ctx, event.base.address, spec, cfg);
        let neighbor_signal = neighbor_emits_signal(ctx, event.neighbor_state_id);
        let powered_now = data.powered || neighbor_signal;
        let rising = powered_now && !data.powered;

        match spec.kind {
            CommandBlockKind::Impulse => {
                if !rising {
                    return BehaviorOutcome::empty();
                }
                // 对齐 setPoweredAndUpdate：先写 powered，再判断 auto；auto=true 时脉冲不调度。
                data.powered = true;
                if data.auto {
                    return nbt_write_outcome(event.base.address, &data);
                }
                if !spec.conditional {
                    data.condition_met = true;
                }
                let payload = TRIGGER_POWERED
                    | if data.condition_met { TRIGGER_CONDITION_MET } else { 0 };
                let mut outcome = nbt_write_outcome(event.base.address, &data);
                outcome = outcome.with_tick(self.schedule_tick(&event.base, spec, payload));
                outcome
            }
            // 对齐 setPoweredAndUpdate：`isAutomatic() || Mode.SEQUENCE` → 直接返回，不调度。
            CommandBlockKind::Repeating | CommandBlockKind::Chain => {
                if data.powered == powered_now {
                    return BehaviorOutcome::empty();
                }
                data.powered = powered_now;
                nbt_write_outcome(event.base.address, &data)
            }
        }
    }

    fn on_scheduled_tick_impl(
        &self,
        ctx: &dyn BlockContext,
        event: &ScheduledTickEvent,
        spec: CommandBlockStateSpec,
        cfg: &CommandBlockConfig,
    ) -> BehaviorOutcome {
        let address = event.base.address;
        let payload = event.payload;
        let mut data = read_or_default(ctx, address, spec, cfg);
        if payload & TRIGGER_POWERED != 0 {
            data.powered = true;
        }
        let condition_met = !spec.conditional
            || data.condition_met
            || payload & TRIGGER_CONDITION_MET != 0;
        data.condition_met = condition_met;

        let mut outcome = BehaviorOutcome::handled();
        let submitted = if condition_met && !data.command.is_empty() {
            if self.try_reserve(event.base.tick, cfg.max_commands_per_tick) {
                data.success_count = 1;
                outcome = outcome.with_action(BehaviorAction::EmitCommand {
                    address,
                    command: data.command.clone(),
                    source: CommandSource::CommandBlock(address),
                });
                true
            } else {
                // 预算耗尽：不提交命令，成功计数归零。
                data.success_count = 0;
                false
            }
        } else {
            // 对齐 `CommandBlock.execute`：无命令或条件未通过时 `setSuccessCount(0)`。
            data.success_count = 0;
            false
        };

        if let Some(nbt) = encode_command_block_nbt(address, &data) {
            outcome = outcome
                .with_action(BehaviorAction::SetBlockEntityNbt {
                    address,
                    nbt: nbt.clone(),
                })
                .with_action(BehaviorAction::Output(OutputEvent::Frame {
                    address,
                    channel: FrameChannel::BlockEntity,
                    payload: nbt,
                }));
        }

        // 对齐 `CommandBlock.tick` 的 Mode.AUTO 自调度：`!isPowered() || isAutomatic()`。
        if spec.kind == CommandBlockKind::Repeating && (!data.powered || data.auto) {
            outcome = outcome.with_tick(self.schedule_tick(
                &event.base,
                spec,
                TRIGGER_POWERED,
            ));
        }

        // 对齐 `CommandBlock.executeChain`：沿 FACING 传播，受序列长度上限约束。
        let depth = (payload >> CHAIN_DEPTH_SHIFT) & CHAIN_DEPTH_MASK;
        if depth < cfg.max_chain_length as u32 {
            let pulse = ChainPulse {
                facing: spec.facing,
                condition_met: data.success_count > 0,
                submitted,
                depth: depth + 1,
            };
            outcome = outcome.with_action(BehaviorAction::Output(pulse.to_frame(address)));
        }
        outcome
    }
}

impl Default for CommandBlockBehavior {
    fn default() -> Self {
        Self::new()
    }
}

fn read_or_default(
    ctx: &dyn BlockContext,
    address: qexed_block_behavior::BlockAddress,
    spec: CommandBlockStateSpec,
    cfg: &CommandBlockConfig,
) -> CommandBlockNbt {
    let auto = default_auto(spec.kind, cfg);
    ctx.block_entity_nbt(address)
        .as_deref()
        .and_then(decode_command_block_nbt)
        .unwrap_or_else(|| CommandBlockNbt::new(spec.conditional, auto))
}

fn default_auto(kind: CommandBlockKind, cfg: &CommandBlockConfig) -> bool {
    kind != CommandBlockKind::Impulse && cfg.auto_default
}

fn nbt_write_outcome(
    address: qexed_block_behavior::BlockAddress,
    data: &CommandBlockNbt,
) -> BehaviorOutcome {
    let Some(nbt) = encode_command_block_nbt(address, data) else {
        return BehaviorOutcome::empty();
    };
    BehaviorOutcome::handled()
        .with_action(BehaviorAction::SetBlockEntityNbt {
            address,
            nbt: nbt.clone(),
        })
        .with_action(BehaviorAction::Output(OutputEvent::Frame {
            address,
            channel: FrameChannel::BlockEntity,
            payload: nbt,
        }))
}

/// 邻块是否发出红石信号：只读核心静态事实门面，不猜测邻块红石线功率。
fn neighbor_emits_signal(ctx: &dyn BlockContext, neighbor_state_id: u32) -> bool {
    ctx.static_facts(neighbor_state_id)
        .is_some_and(|facts| facts.is_signal_source)
        || is_command_block_state(neighbor_state_id)
}

impl BlockBehavior for CommandBlockBehavior {
    fn on_placed(&self, _ctx: &dyn BlockContext, event: &PlacedEvent) -> BehaviorOutcome {
        let Some(spec) = decode_state_id(event.base.state_id) else {
            return BehaviorOutcome::empty();
        };
        let cfg = self.config();
        if !cfg.enable_command_blocks {
            return BehaviorOutcome::empty();
        }
        let data = CommandBlockNbt::new(spec.conditional, default_auto(spec.kind, &cfg));
        let mut outcome = nbt_write_outcome(event.base.address, &data);
        // 26.4.1 CommandBlockEntity.setAutomatic(true) 对 Mode.AUTO 立即调度首 tick。
        if spec.kind == CommandBlockKind::Repeating && data.auto {
            outcome = outcome.with_tick(self.schedule_tick(&event.base, spec, TRIGGER_POWERED));
        }
        outcome
    }

    fn on_broken(&self, ctx: &dyn BlockContext, event: &BrokenEvent) -> BehaviorOutcome {
        if !self.config().enable_command_blocks {
            return BehaviorOutcome::empty();
        }
        if decode_state_id(event.base.state_id).is_none() {
            return BehaviorOutcome::empty();
        }
        // 读取最终不透明 NBT 字节并以纯数据帧交还宿主（命令方块无生存掉落）。
        match ctx.block_entity_nbt(event.base.address) {
            Some(payload) => BehaviorOutcome::handled().with_action(BehaviorAction::Output(
                OutputEvent::Frame {
                    address: event.base.address,
                    channel: FrameChannel::Custom,
                    payload,
                },
            )),
            None => BehaviorOutcome::empty(),
        }
    }

    fn on_neighbor_changed(
        &self,
        ctx: &dyn BlockContext,
        event: &NeighborChangedEvent,
    ) -> BehaviorOutcome {
        let Some(spec) = decode_state_id(event.base.state_id) else {
            return BehaviorOutcome::empty();
        };
        let cfg = self.config();
        if !cfg.enable_command_blocks {
            return BehaviorOutcome::empty();
        }
        self.on_neighbor_changed_impl(ctx, event, spec, &cfg)
    }

    fn on_scheduled_tick(
        &self,
        ctx: &dyn BlockContext,
        event: &ScheduledTickEvent,
    ) -> BehaviorOutcome {
        let Some(spec) = decode_state_id(event.base.state_id) else {
            return BehaviorOutcome::empty();
        };
        let cfg = self.config();
        if !cfg.enable_command_blocks {
            return BehaviorOutcome::empty();
        }
        self.on_scheduled_tick_impl(ctx, event, spec, &cfg)
    }

    /// 打开命令方块 GUI 需要 `GameMasterBlock` 权限，UI 与权限判定始终归核心。
    fn on_use(&self, _ctx: &dyn BlockContext, _event: &qexed_block_behavior::UseEvent) -> BehaviorOutcome {
        BehaviorOutcome::empty()
    }

    /// 26.4.1 `CommandBlock` 未覆写 `getStrongPower`，强信号恒为 0。
    fn strong_power(&self, _ctx: &dyn BlockContext, _query: &PowerQuery) -> u8 {
        0
    }

    /// 26.4.1 `CommandBlock.getAnalogOutputSignal` 返回 `SuccessCount`（钳制到 0..=15）。
    fn weak_power(&self, ctx: &dyn BlockContext, query: &PowerQuery) -> u8 {
        if !self.config().enable_command_blocks || decode_state_id(query.base.state_id).is_none() {
            return 0;
        }
        ctx.block_entity_nbt(query.base.address)
            .as_deref()
            .and_then(decode_command_block_nbt)
            .map_or(0, |data| data.signal_strength())
    }
}

/// 宿主侧将 `SetBlockEntityNbt` 动作按序落盘后，可调用此断言确认 `state_id` 属命令方块。
#[inline]
pub fn is_command_block(state_id: u32) -> bool {
    is_command_block_state(state_id)
}

/// 辅助：`StateUpdateFlags::CLIENTS | StateUpdateFlags::NEIGHBORS` 供宿主更新输出信号。
#[inline]
pub const fn output_signal_flags() -> StateUpdateFlags {
    StateUpdateFlags::NEIGHBORS.union(StateUpdateFlags::CLIENTS)
}
