//! 26.4.1 / 协议 779 命令方块 `block_state_id` → 行为属性的纯函数解码。
//!
//! 依据：`crates/block/qexed_block/src/generated/779/registry.rs` 的 `STATE_NAMES`
//! （由 `registry_779.gz` + `joined-26.4.1.jar` 生成）以及 `javap -c -p`
//! `net.minecraft.world.level.block.CommandBlock` / `CommandBlockEntity`：
//!
//! - `CommandBlock.FACING`：`Direction`（north/east/south/west/up/down，6 值）；
//! - `CommandBlock.CONDITIONAL`：`BooleanProperty`（true/false，2 值）；
//! - 三类方块各 12 个状态，布局为
//!   `[conditional=true, facing×6][conditional=false, facing×6]`；
//! - `CommandBlockEntity.Mode`：`REDSTONE`（脉冲）/ `AUTO`（循环）/ `SEQUENCE`（连锁）
//!   由方块种类决定，不占用状态位；`auto` 是方块实体 NBT 字段而非状态属性。
//!
//! 本模块**不持有、不修改**核心静态状态表：仅把 36 个已核实的 `state_id` 区间
//! 解码为行为属性；`tests/` 中以 `qexed_block::STATE_NAMES` 逐项校验一致性。

use qexed_block_behavior::Direction;

/// 脉冲命令方块（`minecraft:command_block`）的起始 `block_state_id`。
pub const IMPULSE_BASE_STATE_ID: u32 = 12_123;
/// 循环命令方块（`minecraft:repeating_command_block`）的起始 `block_state_id`。
pub const REPEATING_BASE_STATE_ID: u32 = 17_623;
/// 连锁命令方块（`minecraft:chain_command_block`）的起始 `block_state_id`。
pub const CHAIN_BASE_STATE_ID: u32 = 17_635;
/// 每类命令方块的状态数（`2 × 6`）。
pub const STATES_PER_KIND: u32 = 12;
/// 命令方块状态总数（`3 × 12`）。
pub const COMMAND_BLOCK_STATE_COUNT: usize =
    (STATES_PER_KIND * 3) as usize;

/// `CommandBlockEntity.Mode` 对应的三类行为语义。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CommandBlockKind {
    /// `command_block` / `Mode.REDSTONE`：红石上升沿触发一次，执行后调度 1 tick。
    Impulse,
    /// `repeating_command_block` / `Mode.AUTO`：每 tick 自调度，未通红石或 `auto` 时持续执行。
    Repeating,
    /// `chain_command_block` / `Mode.SEQUENCE`：仅由上游命令方块沿 `facing` 连锁触发。
    Chain,
}

impl CommandBlockKind {
    /// 26.4.1 `CommandBlockEntity.Mode` 名称（诊断用）。
    #[inline]
    pub const fn vanilla_mode(self) -> &'static str {
        match self {
            Self::Impulse => "REDSTONE",
            Self::Repeating => "AUTO",
            Self::Chain => "SEQUENCE",
        }
    }
}

/// 由 `block_state_id` 解码出的命令方块静态属性。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CommandBlockStateSpec {
    pub state_id: u32,
    pub kind: CommandBlockKind,
    pub conditional: bool,
    pub facing: Direction,
    /// 核心 `STATE_NAMES[state_id]` 中的原版状态串（诊断与测试用）。
    pub state_name: &'static str,
}

/// 36 个命令方块状态在核心 26.4.1 静态状态表中的精确名称（升序 state_id）。
pub const COMMAND_BLOCK_STATE_NAMES: [&str; COMMAND_BLOCK_STATE_COUNT] = [
    "minecraft:command_block[conditional=true,facing=north]",
    "minecraft:command_block[conditional=true,facing=east]",
    "minecraft:command_block[conditional=true,facing=south]",
    "minecraft:command_block[conditional=true,facing=west]",
    "minecraft:command_block[conditional=true,facing=up]",
    "minecraft:command_block[conditional=true,facing=down]",
    "minecraft:command_block[conditional=false,facing=north]",
    "minecraft:command_block[conditional=false,facing=east]",
    "minecraft:command_block[conditional=false,facing=south]",
    "minecraft:command_block[conditional=false,facing=west]",
    "minecraft:command_block[conditional=false,facing=up]",
    "minecraft:command_block[conditional=false,facing=down]",
    "minecraft:repeating_command_block[conditional=true,facing=north]",
    "minecraft:repeating_command_block[conditional=true,facing=east]",
    "minecraft:repeating_command_block[conditional=true,facing=south]",
    "minecraft:repeating_command_block[conditional=true,facing=west]",
    "minecraft:repeating_command_block[conditional=true,facing=up]",
    "minecraft:repeating_command_block[conditional=true,facing=down]",
    "minecraft:repeating_command_block[conditional=false,facing=north]",
    "minecraft:repeating_command_block[conditional=false,facing=east]",
    "minecraft:repeating_command_block[conditional=false,facing=south]",
    "minecraft:repeating_command_block[conditional=false,facing=west]",
    "minecraft:repeating_command_block[conditional=false,facing=up]",
    "minecraft:repeating_command_block[conditional=false,facing=down]",
    "minecraft:chain_command_block[conditional=true,facing=north]",
    "minecraft:chain_command_block[conditional=true,facing=east]",
    "minecraft:chain_command_block[conditional=true,facing=south]",
    "minecraft:chain_command_block[conditional=true,facing=west]",
    "minecraft:chain_command_block[conditional=true,facing=up]",
    "minecraft:chain_command_block[conditional=true,facing=down]",
    "minecraft:chain_command_block[conditional=false,facing=north]",
    "minecraft:chain_command_block[conditional=false,facing=east]",
    "minecraft:chain_command_block[conditional=false,facing=south]",
    "minecraft:chain_command_block[conditional=false,facing=west]",
    "minecraft:chain_command_block[conditional=false,facing=up]",
    "minecraft:chain_command_block[conditional=false,facing=down]",
];

#[inline]
const fn facing_from_index(index: u32) -> Direction {
    match index {
        0 => Direction::North,
        1 => Direction::East,
        2 => Direction::South,
        3 => Direction::West,
        4 => Direction::Up,
        _ => Direction::Down,
    }
}

/// 解码命令方块 `block_state_id`；非命令方块状态返回 `None`。
#[inline]
pub const fn decode_state_id(state_id: u32) -> Option<CommandBlockStateSpec> {
    let (kind, base) = if state_id >= IMPULSE_BASE_STATE_ID
        && state_id < IMPULSE_BASE_STATE_ID + STATES_PER_KIND
    {
        (CommandBlockKind::Impulse, IMPULSE_BASE_STATE_ID)
    } else if state_id >= REPEATING_BASE_STATE_ID
        && state_id < REPEATING_BASE_STATE_ID + STATES_PER_KIND
    {
        (CommandBlockKind::Repeating, REPEATING_BASE_STATE_ID)
    } else if state_id >= CHAIN_BASE_STATE_ID
        && state_id < CHAIN_BASE_STATE_ID + STATES_PER_KIND
    {
        (CommandBlockKind::Chain, CHAIN_BASE_STATE_ID)
    } else {
        return None;
    };
    let offset = state_id - base;
    let conditional = offset < 6;
    let facing = facing_from_index(offset % 6);
    let name_index = match kind {
        CommandBlockKind::Impulse => offset as usize,
        CommandBlockKind::Repeating => STATES_PER_KIND as usize + offset as usize,
        CommandBlockKind::Chain => (STATES_PER_KIND * 2) as usize + offset as usize,
    };
    Some(CommandBlockStateSpec {
        state_id,
        kind,
        conditional,
        facing,
        state_name: COMMAND_BLOCK_STATE_NAMES[name_index],
    })
}

/// 判断 `state_id` 是否为三类命令方块之一。
#[inline]
pub const fn is_command_block_state(state_id: u32) -> bool {
    decode_state_id(state_id).is_some()
}

/// 按升序返回全部 36 个命令方块 `block_state_id`，供 `BlockBehaviorRegistry::register` 使用。
#[must_use]
pub fn command_block_state_ids() -> Vec<u32> {
    (IMPULSE_BASE_STATE_ID..IMPULSE_BASE_STATE_ID + STATES_PER_KIND)
        .chain(REPEATING_BASE_STATE_ID..REPEATING_BASE_STATE_ID + STATES_PER_KIND)
        .chain(CHAIN_BASE_STATE_ID..CHAIN_BASE_STATE_ID + STATES_PER_KIND)
        .collect()
}
