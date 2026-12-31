//! Java Edition 26.4.1 (protocol 779) redstone signal evaluation, analog output,
//! wire power convergence, piston push/pull resolution and scheduled-tick dispatch.
//!
//! Sources cross-checked:
//! - `joined-26.4.1.jar`: `net/minecraft/world/level/block/{RedstoneWireBlock,
//!   DiodeBlock,RepeaterBlock,ComparatorBlock,ObserverBlock,RedstoneTorchBlock,
//!   RedstoneWallTorchBlock,ButtonBlock,LeverBlock,BasePressurePlateBlock,
//!   WeightedPressurePlateBlock,DetectorRailBlock,TripWireHookBlock,TrappedChestBlock,
//!   LecternBlock,JukeboxBlock,DaylightDetectorBlock,TargetBlock,SculkSensorBlock,
//!   CalibratedSculkSensorBlock,RedstoneLampBlock,CopperBulbBlock,DoorBlock,
//!   TrapDoorBlock,FenceGateBlock,BellBlock,NoteBlock,CommandBlock,DispenserBlock,
//!   DropperBlock,HopperBlock,CrafterBlock,LightningRodBlock,piston/PistonBaseBlock,
//!   piston/PistonStructureResolver}.class`, `net/minecraft/world/level/redstone/
//!   {RedstoneWireEvaluator,DefaultRedstoneWireEvaluator}.class`,
//!   `net/minecraft/world/level/SignalGetter.class`,
//!   `net/minecraft/world/inventory/AbstractContainerMenu.class`.
//! - English Wiki ZIM (`minecraft.wiki_en_all_full_2026-11.zim`):
//!   `Redstone mechanics`, `Redstone mechanics/Redstone signal (technical)`,
//!   `Redstone comparator`, `Signal strength`, `Redstone circuits`.
//! - Chinese Wiki ZIM (`zh.minecraft.wiki_zh_all_2026-03.zim`): `红石信号`,
//!   `红石电路/充能与激活`, `红石电路/中继器`.
//!
//! Bedrock Edition directed-graph / adjacency-list rules and Bedrock-only
//! comparator sources (note block, target, farmland moisture, snow layers,
//! chorus flower, piston, boat, minecart analog output) are deliberately excluded.

pub mod analog;
pub mod classify;
pub mod piston;
pub mod signal;
pub mod ticking;
pub mod wire;

pub use analog::{
    AnalogBlockEntityView, NoEntitySignal, analog_output_signal, analog_output_signal_clamped,
    container_fill_signal, has_analog_output_signal, lectern_page_signal,
};
pub use classify::{RedstoneRole, REDSTONE_ROLES, classify_kind, role_counts};
pub use piston::{
    MAX_PUSH_DEPTH, PistonAction, PistonMovePlan, piston_neighbor_signal, is_pushable,
    resolve_piston,
};
pub use signal::{
    SignalView, diode_alternate_signal, diode_input_signal, get_best_neighbor_signal,
    get_control_input_signal, get_direct_signal, get_direct_signal_to, get_signal,
    get_signal_from, has_neighbor_signal, is_generated_signal_source, is_signal_source,
    own_signal, should_redstone_wire_connect_to, wire_block_signal,
};
pub use ticking::{
    RedstoneEvaluator, RedstoneTickDispatcher, ScheduledTickEvent, StateUpdate, TickOutcome,
    TorchToggleHistory, button_release_delay, comparator_output_signal, neighbor_update,
    plate_release_delay, scheduled_tick,
};
pub use wire::{
    WireUpdate, can_survive_on, converge_wire_power, is_face_sturdy, update_power_strength,
    wire_connection_state, wire_connection_side, wire_incoming_signal,
    wire_own_signal, wire_emitted_signal, wire_should_connect_to,
};

/// Block-space coordinate used by all evaluation functions (x, y, z).
pub type BlockPos = (i32, i32, i32);

/// Signal strength of a redstone wire is always in `0..=15` for valid states.
pub const MAX_SIGNAL: u8 = 15;

#[inline]
pub(crate) fn add(pos: BlockPos, dir: crate::generated::Facing) -> BlockPos {
    let (dx, dy, dz) = dir.offset();
    (pos.0 + dx, pos.1 + dy, pos.2 + dz)
}

#[inline]
pub(crate) fn prop_u8(state: crate::generated::BlockState, prop: crate::generated::Prop) -> u8 {
    state.get(prop).and_then(|v| v.as_u8()).unwrap_or(0)
}

#[inline]
pub(crate) fn prop_bool(state: crate::generated::BlockState, prop: crate::generated::Prop) -> bool {
    matches!(state.get(prop), Some(crate::generated::Value::True))
}

#[inline]
pub(crate) fn prop_facing(state: crate::generated::BlockState) -> crate::generated::Facing {
    state
        .get(crate::generated::Prop::Facing)
        .and_then(crate::generated::Facing::from_value)
        .unwrap_or(crate::generated::Facing::North)
}

#[inline]
pub(crate) fn prop_horizontal_facing(
    state: crate::generated::BlockState,
) -> crate::generated::Facing {
    use crate::generated::Facing;
    match prop_facing(state) {
        Facing::North | Facing::South | Facing::West | Facing::East => prop_facing(state),
        _ => Facing::North,
    }
}

/// Vanilla `FaceAttachedHorizontalDirectionalBlock.getConnectedDirection`.
/// Note: `CEILING` -> `DOWN`, `FLOOR` -> `UP` (the generated `redstone.rs`
/// example adapter uses the opposite mapping; this module follows bytecode).
#[inline]
pub(crate) fn connected_direction(state: crate::generated::BlockState) -> crate::generated::Facing {
    use crate::generated::{Facing, Prop};
    match state.get(Prop::Face) {
        Some(Value::Ceiling) => Facing::Down,
        Some(Value::Floor) => Facing::Up,
        _ => prop_horizontal_facing(state),
    }
}

use crate::generated::Value;

/// Update flags used whenever a redstone-driven state transition is applied.
pub const REDSTONE_FLAGS: crate::traits::UpdateFlags = crate::traits::UpdateFlags::NEIGHBORS
    .with(crate::traits::UpdateFlags::CLIENTS)
    .with(crate::traits::UpdateFlags::REDSTONE_NO_PROPAGATE);

// ===========================================================================
// 覆盖范围与未精确建模项（如实列出，不伪装完整）
// ===========================================================================
// 精确逐字节对齐的族（26.4.1 Java 默认特性集）：
//   - 49 个静态 is_signal_source 类别 + getSignal/getDirectSignal/ownSignal 全部 19/15/18
//     个 Java 覆盖类（含 DiodeBlock/ObserverBlock/Torch/Button/Lever/PressurePlate/
//     DetectorRail/TripWireHook/TrappedChest/Lectern/Jukebox/DaylightDetector/Target/
//     SculkSensor/CalibratedSculkSensor/LightningRod/TestBlock/RedstoneWire）；
//   - 红石粉 getConnectionState / getBlockSignal / getIncomingWireSignal /
//     DefaultRedstoneWireEvaluator.updatePowerStrength（含同层、上下爬升、衰减、无 side↔up 震荡）；
//   - 26 个 Java hasAnalogOutputSignal 方块类的状态类公式（容器填充、蛋糕、炼药锅、
//     蜂巢、堆肥箱、铜灯、铜傀儡像、末地门框、重生锚、雕书柜、书架、抑制箱等）
//     与 ItemFrame 模拟信号（共 27 个模拟源）；
//   - 计划刻延迟与菱形防抖、比较器比较/减法、中继器锁、活塞 isPushable 与
//     PistonStructureResolver（12 格上限、黏液块/蜂蜜块分离）。
//
// 仍需宿主提供数据或存在近似的边界（未精确覆盖）：
//   1. BlockEntity/实体数据：`AnalogBlockEntityView` 的容器格子、命令方块 success count、
//      物品展示框旋转、讲台页码、合成器禁用槽、诡异之心距离、幽匿传感器振动频率、
//      唱片机曲目、矿车容器 / 命令矿车等默认返回 0/None，需要宿主按实际实体状态覆写。
//   2. 火把 burnout：`TorchToggleHistory` 实现 60 tick / 8 次 / 160 tick 规则，
//      但游戏刻时间戳与近期切换次数需宿主经 scheduled_tick 的 payload 提供。
//   3. `is_face_sturdy` 采用生成碰撞箱 16×16 面覆盖近似 `getBlockSupportShape`，
//      对完整立方体、台阶、楼梯、墙、栅栏、活板门精确；个别特殊支持面覆写（如头颅）
//      可能与 forge/特殊情况有细微差异。
//   4. 红石粉网络终态由 `converge_wire_power` 迭代至不动点；vanilla 的
//      `TickPriority` / CollectingNeighborUpdater 传播顺序由宿主调度器负责，
//      瞬态更新顺序可能不同但终态一致。
//   5. 活塞实际多格移动、`MovingPistonBlockEntity` 动画刻与 block-event 队列由宿主执行；
//      本模块仅输出 `PistonAction` 与 `PistonMovePlan`。
//   6. `REDSTONE_EXPERIMENTS` 实验特性开关下的 `ExperimentalRedstoneWireEvaluator`
//      未实现（仅默认原版评估器）。
//   7. 基岩版独有模拟源（音符盒、靶子、耕地水分、雪层、紫颂花、活塞、船、矿车）
//      与基岩版有向图邻接链表规则按任务要求排除。
//   8. `is_signal_source` 严格等于生成的 49 个 `BlockKind`；字节码中
//      `LightningRodBlock.isSignalSource=true` 与 `TestBlock.ownSignal`
//      已在 get_signal/get_direct_signal/should_redstone_wire_connect_to 中处理，
//      但不改变静态 49 集合。
