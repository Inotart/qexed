//! 流体/氧气/随机刻/红石/受管实体行为 tick（`PlayWorld` 分片实现）。

use std::cell::Cell;
use std::sync::{OnceLock, RwLock};

use qexed_block_behavior::{PowerQuery, RandomTickEvent, ScheduledTickEvent};

use super::*;
use crate::codec::{ENTITY_DATA_INT, set_entity_data_payload, write_varint};

/// 26.4.1 `Entity.DATA_AIR_SUPPLY_ID`：entity data index=1，INT(VarInt) 序列化器。
/// 协议 779 无独立 `minecraft:set_air` 包，客户端气泡条由该实体数据字段驱动。
const ENTITY_DATA_AIR_INDEX: u8 = 1;
const MAX_AIR: i32 = 300;
const AIR_RECOVERY_PER_TICK: i32 = 4;
const DROWN_DAMAGE_INTERVAL_TICKS: u64 = 20;
const DROWN_DAMAGE: f32 = 2.0;
const PLAYER_EYE_HEIGHT: f64 = 1.62;
const MAX_FLUID_POSITIONS_PER_TICK: usize = 512;

#[derive(Debug, Clone, Copy)]
struct AirState {
    air: i32,
    drown_ticks: u64,
    last_tick: Option<u64>,
    was_dead: bool,
}

impl Default for AirState {
    fn default() -> Self {
        Self {
            air: MAX_AIR,
            drown_ticks: 0,
            last_tick: None,
            was_dead: false,
        }
    }
}

/// 氧气状态按 `(PlayWorld 实例地址, UUID)` 隔离，避免在 core.rs/session.rs 增字段。
/// 使用 RwLock：稳态（非水下且空气已满）走共享读锁，消除每 tick 60K 次写锁争用。
static PLAYER_AIR_STATES: OnceLock<[RwLock<HashMap<(usize, Uuid), AirState>>; 16]> =
    OnceLock::new();

fn air_states(uuid: &Uuid) -> &'static RwLock<HashMap<(usize, Uuid), AirState>> {
    let shards = PLAYER_AIR_STATES
        .get_or_init(|| std::array::from_fn(|_| RwLock::new(HashMap::new())));
    &shards[uuid.as_u128() as usize % 16]
}

/// 构造 779 `minecraft:set_entity_data` 氧气同步帧（等价于旧版 `ClientboundSetAirPacket`）。
pub(super) fn entity_air_payload(entity_id: i32, air: i32) -> Vec<u8> {
    let mut value = Vec::with_capacity(2);
    write_varint(&mut value, air);
    set_entity_data_payload(entity_id, &[(ENTITY_DATA_AIR_INDEX, ENTITY_DATA_INT, value)])
}

// 防止 `step_redstone_queue` 内的 `set_block_in` 递归触发同步传播。
thread_local! {
    static REDSTONE_PROPAGATING: Cell<bool> = const { Cell::new(false) };
}

/// 红石导体强充能快照：`direct_signal_into` 变化时向邻域传播更新
/// （26.4.1 方块更新穿过实体方块的链式传播语义）。按世界实例+坐标键控。
static STRONG_POWER_CACHE: OnceLock<std::sync::Mutex<std::collections::HashMap<(usize, String, i32, i32, i32), u8>>> = OnceLock::new();

fn strong_power_cache() -> &'static std::sync::Mutex<std::collections::HashMap<(usize, String, i32, i32, i32), u8>> {
    STRONG_POWER_CACHE.get_or_init(std::sync::Mutex::default)
}

/// 26.4.1 计划刻（`Level.scheduleTick`）在独占文件内的最小落地：
/// 红石火把 2 tick 翻转 / 160 tick 复燃，发射器/投掷器 4 tick 触发刻，
/// 观察者 2 tick 脉冲，比较器 2 tick 模拟强度输出，靶子 20/8 tick 衰减。
/// 按世界实例+坐标键控，不改动共享 `PlayWorld` 结构。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScheduledRedstoneEvent {
    TorchTick,
    DispenserDispense,
    ObserverTick,
    ComparatorTick,
    TargetDecay,
}

static SCHEDULED_REDSTONE_EVENTS: OnceLock<
    std::sync::Mutex<Vec<(u64, String, i32, i32, i32, ScheduledRedstoneEvent)>>,
> = OnceLock::new();

fn scheduled_redstone_events(
) -> &'static std::sync::Mutex<Vec<(u64, String, i32, i32, i32, ScheduledRedstoneEvent)>> {
    SCHEDULED_REDSTONE_EVENTS.get_or_init(std::sync::Mutex::default)
}

/// 26.4.1 `RedstoneTorchBlock.RECENT_TOGGLES`：同一火把在 60 游戏刻内的熄灭时刻。
static TORCH_TOGGLES: OnceLock<
    std::sync::Mutex<std::collections::HashMap<(usize, String, i32, i32, i32), Vec<u64>>>,
> = OnceLock::new();

fn torch_toggles(
) -> &'static std::sync::Mutex<std::collections::HashMap<(usize, String, i32, i32, i32), Vec<u64>>> {
    TORCH_TOGGLES.get_or_init(std::sync::Mutex::default)
}

/// 26.4.1 `ComparatorBlockEntity.outputSignal`：比较器当前已发射的模拟输出缓存，
/// 所有模拟强度变化（8→5、15→10 等）均经 `ComparatorBlock.getDelay()` = 2 游戏刻后才写入。
static COMPARATOR_OUTPUT_CACHE: OnceLock<
    std::sync::Mutex<std::collections::HashMap<(usize, String, i32, i32, i32), u8>>,
> = OnceLock::new();

fn comparator_output_cache(
) -> &'static std::sync::Mutex<std::collections::HashMap<(usize, String, i32, i32, i32), u8>> {
    COMPARATOR_OUTPUT_CACHE.get_or_init(std::sync::Mutex::default)
}

/// 26.4.1 `ObserverBlock.updateShape` 的输入面状态快照：仅当侦测面邻格状态确实变化
/// 且观察者未通电时添加 2 tick 计划刻（边沿检测）。
static OBSERVER_INPUT_CACHE: OnceLock<
    std::sync::Mutex<std::collections::HashMap<(usize, String, i32, i32, i32), String>>,
> = OnceLock::new();

fn observer_input_cache(
) -> &'static std::sync::Mutex<std::collections::HashMap<(usize, String, i32, i32, i32), String>> {
    OBSERVER_INPUT_CACHE.get_or_init(std::sync::Mutex::default)
}

fn schedule_redstone_event(
    dimension: &str,
    x: i32,
    y: i32,
    z: i32,
    at_tick: u64,
    event: ScheduledRedstoneEvent,
) {
    let mut events = scheduled_redstone_events()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if !events
        .iter()
        .any(|e| e.1 == dimension && e.2 == x && e.3 == y && e.4 == z && e.5 == event)
    {
        events.push((at_tick, dimension.to_string(), x, y, z, event));
    }
}

/// 单个方块在流体判定中的缓存信息（等价原版 `BlockState` + `FluidState` 查询）。
#[derive(Debug, Clone, Copy)]
struct FluidCellInfo {
    /// 液体方块（water/lava）的 `(类型, level)`；其它方块为 None。
    liquid: Option<(fluid::FluidKind, u8)>,
    /// `BlockState.getFluidState()`（含水方块视为水 source level=0）。
    fluid: Option<(fluid::FluidKind, u8)>,
    full_collision: bool,
    can_hold_any: bool,
    liquid_container: bool,
    solid: bool,
}

impl FluidCellInfo {
    fn from_name(name: &str) -> Self {
        let liquid = fluid::fluid_at(name);
        let fluid = liquid.or_else(|| fluid::waterlogged_fluid_at(name).map(|kind| (kind, 0)));
        Self {
            liquid,
            fluid,
            full_collision: fluid::is_full_collision_block(name),
            can_hold_any: fluid::can_hold_any_fluid(name),
            liquid_container: fluid::has_waterlogged_property(name),
            solid: fluid::is_solid_block_name(name),
        }
    }
}

#[derive(Default)]
struct FluidCaches {
    cells: HashMap<(i32, i32, i32), FluidCellInfo>,
    holes: HashMap<(i32, i32, i32), bool>,
}

const HORIZONTAL_DIRS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

impl PlayWorld {
    /// 从待处理队列移除已转换/失效的流体位置，避免遗留无效流体 tick。
    fn remove_fluid_pos(&self, dimension: &str, x: i32, y: i32, z: i32) {
        self.fluid_queue
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&(dimension.to_string(), x, y, z));
    }

    /// 26.4.1 `LiquidBlock.onPlace`/`neighborChanged` → `shouldSpreadLiquid`：
    /// 仅评估 `(x, y, z)` 当前液体方块自身（熔岩→黑曜石/圆石/玄武岩，水→脆冰），
    /// 转换时写入方块、移除该格队列并记录 `block_update` + `level_event 1501`。
    fn resolve_liquid_mix_at(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        out: &mut HashMap<String, ReplyFrames>,
    ) -> bool {
        let Some(state) = self.get_block_in(dimension, x, y, z) else {
            return false;
        };
        let Some(name) = self.registry.block_state_name(state) else {
            return false;
        };
        let Some((kind, level)) = fluid::fluid_at(name) else {
            return false;
        };
        let neighbor_at = |dx: i32, dy: i32, dz: i32| -> Option<&str> {
            self.get_block_in(dimension, x + dx, y + dy, z + dz)
                .and_then(|id| self.registry.block_state_name(id))
        };
        let neighbors = fluid::LIQUID_MIX_NEIGHBORS.map(|(dx, dy, dz)| {
            let neighbor_name = neighbor_at(dx, dy, dz);
            fluid::LiquidMixNeighbor {
                water: neighbor_name.is_some_and(fluid::is_water_state),
                blue_ice: neighbor_name.is_some_and(fluid::is_blue_ice),
            }
        });
        let below_is_soul_soil = neighbor_at(0, -1, 0).is_some_and(fluid::is_soul_soil);
        let Some(result_name) =
            fluid::liquid_mix_result(kind, level, below_is_soul_soil, neighbors)
        else {
            return false;
        };
        let Some(result_state) = self.registry.block_state_id(result_name) else {
            return false;
        };
        if result_state == state
            || self
                .set_block_in(dimension, x, y, z, result_state)
                .is_none()
        {
            return false;
        }
        let frames = out.entry(dimension.to_string()).or_default();
        frames.push((
            PACKET_BLOCK_UPDATE,
            block_update_payload((x, y, z), result_state),
        ));
        frames.push((
            PACKET_LEVEL_EVENT,
            level_event_payload(1501, (x, y, z), 0, false),
        ));
        self.remove_fluid_pos(dimension, x, y, z);
        true
    }

    /// 新液体放置/邻居变化后立即评估该格及其 6 邻域（原版同步 neighborChanged 语义），
    /// 使水与熔岩接触在当 tick 转换，而非等待下一次 5/20/30 tick 扩散。
    fn resolve_liquid_mix_around(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        out: &mut HashMap<String, ReplyFrames>,
    ) {
        self.resolve_liquid_mix_at(dimension, x, y, z, out);
        for (dx, dy, dz) in fluid::NEIGHBORS {
            self.resolve_liquid_mix_at(dimension, x + dx, y + dy, z + dz, out);
        }
    }

    fn block_name_at(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
    ) -> Option<&str> {
        self.get_block_in(dimension, x, y, z)
            .and_then(|id| self.registry.block_state_name(id))
    }

    fn fluid_cell_info(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        caches: &mut FluidCaches,
    ) -> FluidCellInfo {
        if let Some(info) = caches.cells.get(&(x, y, z)) {
            return *info;
        }
        let info = FluidCellInfo::from_name(
            self.block_name_at(dimension, x, y, z)
                .unwrap_or("minecraft:air"),
        );
        caches.cells.insert((x, y, z), info);
        info
    }

    /// 26.4.1 `canPassThroughWall` 近似：任一碰撞形状为整格 `Shapes.block()` 即阻挡，
    /// 否则非完整形状（台阶/楼梯/栅栏/门等）其合并面不完全遮挡时可通过。
    fn can_pass_through_wall_info(a: &FluidCellInfo, b: &FluidCellInfo) -> bool {
        !(a.full_collision || b.full_collision)
    }

    /// 26.4.1 `canHoldSpecificFluid`（`getFlowing(8)` 非源；`source` 由调用方给出）：
    /// 液体方块直接返回 true；`LiquidBlockContainer` 仅允许 water source（`SimpleWaterloggedBlock`）；
    /// 其余空气/可冲走方块由 `canHoldAnyFluid` 决定。
    fn can_hold_specific_fluid(
        info: &FluidCellInfo,
        kind: fluid::FluidKind,
        incoming_is_source: bool,
    ) -> bool {
        if info.liquid.is_some() {
            return true;
        }
        if info.liquid_container {
            return kind == fluid::FluidKind::Water
                && incoming_is_source
                && info.fluid.is_none();
        }
        info.can_hold_any
    }

    /// 26.4.1 `canMaybePassThrough`：目标不能是同类流体源，且目标可容纳流体、壁面可穿过。
    fn can_maybe_pass_through(
        kind: fluid::FluidKind,
        current: &FluidCellInfo,
        target: &FluidCellInfo,
    ) -> bool {
        if target
            .fluid
            .is_some_and(|(target_kind, target_level)| {
                target_kind == kind && fluid::fluid_is_source_level(target_level)
            })
        {
            return false;
        }
        if !target.can_hold_any {
            return false;
        }
        Self::can_pass_through_wall_info(current, target)
    }

    /// `FluidState.canBeReplacedWith`（26.4.1 `WaterFluid`/`LavaFluid`）：
    /// 同类流体在水平/向下均不被覆盖（自身 tick 重算）；水仅允许向下替换熔岩；
    /// 熔岩仅当其高度 >= 4/9（amount >= 4）时可被水替换；空流体可替换。
    fn can_fluid_replace_target(
        kind: fluid::FluidKind,
        target: &FluidCellInfo,
        direction: (i32, i32, i32),
    ) -> bool {
        let Some((target_kind, target_level)) = target.fluid else {
            return true;
        };
        if target_kind == kind {
            return false;
        }
        match (kind, target_kind) {
            (fluid::FluidKind::Water, fluid::FluidKind::Lava) => {
                fluid::fluid_amount(target_level) >= 4
            }
            (fluid::FluidKind::Lava, fluid::FluidKind::Water) => direction == (0, -1, 0),
            _ => false,
        }
    }

    /// 26.4.1 `FlowingFluid.getNewLiquid`：计算 `(x,y,z)` 目标格应得到的流体 level。
    /// 返回 `None` 表示 `Fluids.EMPTY`；`Some(8)` 为下落，`Some(0)` 为源。
    fn new_fluid_level(
        &self,
        dimension: &str,
        kind: fluid::FluidKind,
        x: i32,
        y: i32,
        z: i32,
        info: &FluidCellInfo,
        caches: &mut FluidCaches,
    ) -> Option<u8> {
        let mut max_amount = 0_u8;
        let mut source_count = 0_u8;
        for (dx, dz) in HORIZONTAL_DIRS {
            let neighbor = self.fluid_cell_info(dimension, x + dx, y, z + dz, caches);
            let Some((neighbor_kind, neighbor_level)) = neighbor.fluid else {
                continue;
            };
            if neighbor_kind != kind || !Self::can_pass_through_wall_info(info, &neighbor) {
                continue;
            }
            if fluid::fluid_is_source_level(neighbor_level) {
                source_count += 1;
            }
            max_amount = max_amount.max(fluid::fluid_amount(neighbor_level));
        }
        if source_count >= 2 && kind.can_convert_to_source() {
            let below = self.fluid_cell_info(dimension, x, y - 1, z, caches);
            if below.solid
                || below.fluid.is_some_and(|(below_kind, below_level)| {
                    below_kind == kind && fluid::fluid_is_source_level(below_level)
                })
            {
                return Some(0);
            }
        }
        let above = self.fluid_cell_info(dimension, x, y + 1, z, caches);
        if above
            .fluid
            .is_some_and(|(above_kind, _)| above_kind == kind)
            && Self::can_pass_through_wall_info(info, &above)
        {
            return Some(8);
        }
        let amount = max_amount.saturating_sub(kind.drop_off_for_dimension(dimension));
        fluid::flow_level_for_amount(amount)
    }

    /// 26.4.1 `isWaterHole`：下方可通过且下方为同类流体或可容纳下落流体。
    fn is_water_hole_at(
        &self,
        dimension: &str,
        kind: fluid::FluidKind,
        pos: (i32, i32, i32),
        info: &FluidCellInfo,
        caches: &mut FluidCaches,
    ) -> bool {
        if let Some(&hole) = caches.holes.get(&pos) {
            return hole;
        }
        let below = self.fluid_cell_info(dimension, pos.0, pos.1 - 1, pos.2, caches);
        let hole = Self::can_pass_through_wall_info(info, &below)
            && (below.fluid.is_some_and(|(below_kind, _)| below_kind == kind)
                || (below.can_hold_any
                    && Self::can_hold_specific_fluid(&below, kind, false)));
        caches.holes.insert(pos, hole);
        hole
    }

    fn can_pass_through_for_slope(
        kind: fluid::FluidKind,
        current: &FluidCellInfo,
        neighbor: &FluidCellInfo,
    ) -> bool {
        Self::can_maybe_pass_through(kind, current, neighbor)
            && Self::can_hold_specific_fluid(neighbor, kind, false)
    }

    /// 26.4.1 `FlowingFluid.getSlopeDistance`：在 `getSlopeFindDistance` 范围内搜索
    /// 最近落水洞距离；找不到返回 1000。
    #[allow(clippy::too_many_arguments)]
    fn slope_distance(
        &self,
        dimension: &str,
        kind: fluid::FluidKind,
        pos: (i32, i32, i32),
        info: &FluidCellInfo,
        distance: u16,
        from_dir: (i32, i32),
        caches: &mut FluidCaches,
    ) -> u16 {
        let mut best = 1000_u16;
        let slope_find = u16::from(kind.slope_find_distance_for_dimension(dimension));
        for (dx, dz) in HORIZONTAL_DIRS {
            if (dx, dz) == from_dir {
                continue;
            }
            let neighbor_pos = (pos.0 + dx, pos.1, pos.2 + dz);
            let neighbor = self.fluid_cell_info(
                dimension,
                neighbor_pos.0,
                neighbor_pos.1,
                neighbor_pos.2,
                caches,
            );
            if !Self::can_pass_through_for_slope(kind, info, &neighbor) {
                continue;
            }
            if self.is_water_hole_at(dimension, kind, neighbor_pos, &neighbor, caches) {
                return distance;
            }
            if distance < slope_find {
                let candidate = self.slope_distance(
                    dimension,
                    kind,
                    neighbor_pos,
                    &neighbor,
                    distance + 1,
                    (-dx, -dz),
                    caches,
                );
                if candidate < best {
                    best = candidate;
                }
            }
        }
        best
    }

    /// 26.4.1 `FlowingFluid.getSpread`：仅保留最近落水洞方向的水平扩散目标。
    fn compute_spread_targets(
        &self,
        dimension: &str,
        kind: fluid::FluidKind,
        x: i32,
        y: i32,
        z: i32,
        current: &FluidCellInfo,
        caches: &mut FluidCaches,
    ) -> Vec<((i32, i32, i32), u8)> {
        let mut chosen: Vec<((i32, i32, i32), u8)> = Vec::new();
        let mut best = 1000_u16;
        for (dx, dz) in HORIZONTAL_DIRS {
            let target_pos = (x + dx, y, z + dz);
            let target = self.fluid_cell_info(
                dimension,
                target_pos.0,
                target_pos.1,
                target_pos.2,
                caches,
            );
            if !Self::can_maybe_pass_through(kind, current, &target) {
                continue;
            }
            let Some(new_level) = self.new_fluid_level(
                dimension,
                kind,
                target_pos.0,
                target_pos.1,
                target_pos.2,
                &target,
                caches,
            ) else {
                continue;
            };
            if !Self::can_hold_specific_fluid(&target, kind, fluid::fluid_is_source_level(new_level))
            {
                continue;
            }
            let slope = if self.is_water_hole_at(dimension, kind, target_pos, &target, caches) {
                0
            } else {
                self.slope_distance(
                    dimension,
                    kind,
                    target_pos,
                    &target,
                    1,
                    (-dx, -dz),
                    caches,
                )
            };
            if slope < best {
                chosen.clear();
            }
            if slope <= best {
                if Self::can_fluid_replace_target(kind, &target, (dx, 0, dz)) {
                    chosen.push((target_pos, new_level));
                }
                best = slope;
            }
        }
        chosen
    }

    fn horizontal_source_count(
        &self,
        dimension: &str,
        kind: fluid::FluidKind,
        x: i32,
        y: i32,
        z: i32,
    ) -> u8 {
        let mut count = 0_u8;
        for (dx, dz) in HORIZONTAL_DIRS {
            if self
                .block_name_at(dimension, x + dx, y, z + dz)
                .and_then(fluid::fluid_state_at)
                .is_some_and(|(neighbor_kind, neighbor_level)| {
                    neighbor_kind == kind && fluid::fluid_is_source_level(neighbor_level)
                })
            {
                count += 1;
            }
        }
        count
    }

    fn set_block_with_update(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        state_id: u32,
        out: &mut HashMap<String, ReplyFrames>,
    ) -> bool {
        if self.set_block_in(dimension, x, y, z, state_id).is_none() {
            return false;
        }
        out.entry(dimension.to_string())
            .or_default()
            .push((PACKET_BLOCK_UPDATE, block_update_payload((x, y, z), state_id)));
        true
    }

    /// 26.4.1 `FlowingFluid.spreadTo`：写入目标流体（含特殊水岩浆/含水方块处理）。
    #[allow(clippy::too_many_arguments)]
    fn spread_to_target(
        &self,
        dimension: &str,
        kind: fluid::FluidKind,
        x: i32,
        y: i32,
        z: i32,
        new_level: u8,
        direction: (i32, i32, i32),
        out: &mut HashMap<String, ReplyFrames>,
    ) {
        let Some(target_state) = self.get_block_in(dimension, x, y, z) else {
            return;
        };
        let Some(target_name) = self.registry.block_state_name(target_state) else {
            return;
        };
        let target_info = FluidCellInfo::from_name(target_name);
        // LavaFluid.spreadTo(DOWN) 覆盖：向下流入 Water tag 时液体方块变石头并 fizz，
        // 熔岩不进入该格；非液体含水方块不替换（由 canHoldSpecificFluid 挡住，不会走到这里）。
        if direction == (0, -1, 0)
            && kind == fluid::FluidKind::Lava
            && target_info
                .fluid
                .is_some_and(|(fluid_kind, _)| fluid_kind == fluid::FluidKind::Water)
        {
            if target_info.liquid.is_some()
                && let Some(stone) = self.registry.block_state_id("minecraft:stone")
            {
                self.set_block_with_update(dimension, x, y, z, stone, out);
                self.remove_fluid_pos(dimension, x, y, z);
            }
            out.entry(dimension.to_string()).or_default().push((
                PACKET_LEVEL_EVENT,
                level_event_payload(1501, (x, y, z), 0, false),
            ));
            return;
        }
        // 水流入/接触熔岩：等价原版水放置触发熔岩格 `shouldSpreadLiquid`，
        // 熔岩源变成黑曜石、流动熔岩变成圆石（替换熔岩自身而非水）。
        if kind == fluid::FluidKind::Water
            && let Some((target_kind, target_level)) = target_info.liquid
            && target_kind == fluid::FluidKind::Lava
        {
            let result_name = if fluid::fluid_is_source_level(target_level) {
                "minecraft:obsidian"
            } else {
                "minecraft:cobblestone"
            };
            if let Some(result_state) = self.registry.block_state_id(result_name)
                && self.set_block_with_update(dimension, x, y, z, result_state, out)
            {
                let frames = out.entry(dimension.to_string()).or_default();
                frames.push((
                    PACKET_LEVEL_EVENT,
                    level_event_payload(1501, (x, y, z), 0, false),
                ));
                self.remove_fluid_pos(dimension, x, y, z);
            }
            return;
        }
        // SimpleWaterloggedBlock.placeLiquid：仅水 source 可把干燥可含水方块设为 waterlogged=true。
        if target_info.liquid_container
            && target_info.fluid.is_none()
            && kind == fluid::FluidKind::Water
            && fluid::fluid_is_source_level(new_level)
        {
            if let Some(waterlogged_id) = crate::redstone::state_id_with_props(
                self.registry,
                target_name,
                &[("waterlogged", "true")],
            ) && self.set_block_with_update(dimension, x, y, z, waterlogged_id, out)
            {
                self.resolve_liquid_mix_around(dimension, x, y, z, out);
            }
            return;
        }
        let Some(new_state) = fluid::fluid_state_id(self.registry, kind, new_level) else {
            return;
        };
        if self.set_block_with_update(dimension, x, y, z, new_state, out) {
            // 新流体放置会向 6 邻域发送 NC 更新：立即处理接触转换。
            self.resolve_liquid_mix_around(dimension, x, y, z, out);
        }
    }

    /// 26.4.1 `FlowingFluid.spreadToSides`：仅当当前流体仍有扩散余量时，
    /// 按 `getSpread` 的最近落水洞优先级向水平方向扩散。
    #[allow(clippy::too_many_arguments)]
    fn spread_to_sides(
        &self,
        dimension: &str,
        kind: fluid::FluidKind,
        x: i32,
        y: i32,
        z: i32,
        current: &FluidCellInfo,
        level: u8,
        caches: &mut FluidCaches,
        out: &mut HashMap<String, ReplyFrames>,
    ) {
        let spread_amount = if fluid::fluid_is_falling_level(level) {
            7
        } else {
            fluid::fluid_amount(level).saturating_sub(kind.drop_off_for_dimension(dimension))
        };
        if spread_amount == 0 {
            return;
        }
        let targets = self.compute_spread_targets(dimension, kind, x, y, z, current, caches);
        for ((tx, ty, tz), new_level) in targets {
            self.spread_to_target(
                dimension,
                kind,
                tx,
                ty,
                tz,
                new_level,
                (tx - x, 0, tz - z),
                out,
            );
        }
    }

    /// 26.4.1 `FlowingFluid.spread`：向下优先（下落 level=8），下方为同类流体时
    /// 不重复覆盖；非源方块下方为落水洞时不再水平扩散；否则按 spreadToSides 扩散。
    fn spread_fluid_at(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        kind: fluid::FluidKind,
        level: u8,
        out: &mut HashMap<String, ReplyFrames>,
    ) {
        let mut caches = FluidCaches::default();
        let current = self.fluid_cell_info(dimension, x, y, z, &mut caches);
        let below_pos = (x, y - 1, z);
        let below = self.fluid_cell_info(dimension, below_pos.0, below_pos.1, below_pos.2, &mut caches);
        if Self::can_maybe_pass_through(kind, &current, &below)
            && let Some(new_level) = self.new_fluid_level(
                dimension,
                kind,
                below_pos.0,
                below_pos.1,
                below_pos.2,
                &below,
                &mut caches,
            )
            && Self::can_fluid_replace_target(kind, &below, (0, -1, 0))
            && Self::can_hold_specific_fluid(
                &below,
                kind,
                fluid::fluid_is_source_level(new_level),
            )
        {
            self.spread_to_target(
                dimension,
                kind,
                below_pos.0,
                below_pos.1,
                below_pos.2,
                new_level,
                (0, -1, 0),
                out,
            );
            if self.horizontal_source_count(dimension, kind, x, y, z) >= 3 {
                self.spread_to_sides(
                    dimension,
                    kind,
                    x,
                    y,
                    z,
                    &current,
                    level,
                    &mut caches,
                    out,
                );
            }
            return;
        }
        if !fluid::fluid_is_source_level(level)
            && self.is_water_hole_at(dimension, kind, (x, y, z), &current, &mut caches)
        {
            return;
        }
        self.spread_to_sides(
            dimension,
            kind,
            x,
            y,
            z,
            &current,
            level,
            &mut caches,
            out,
        );
    }

    /// 处理单个到期的流体位置：先同步液体混合，再按 `getNewLiquid` 更新状态，
    /// 最后执行原版 `spread`。
    fn tick_fluid_position(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        out: &mut HashMap<String, ReplyFrames>,
    ) {
        self.resolve_liquid_mix_around(dimension, x, y, z, out);
        let Some(name) = self.block_name_at(dimension, x, y, z) else {
            return;
        };
        let (kind, mut level, is_liquid_block) = if let Some((kind, level)) = fluid::fluid_at(name)
        {
            (kind, level, true)
        } else if let Some(kind) = fluid::waterlogged_fluid_at(name) {
            (kind, 0, false)
        } else {
            return;
        };
        if is_liquid_block && !fluid::fluid_is_source_level(level) {
            let mut caches = FluidCaches::default();
            let info = self.fluid_cell_info(dimension, x, y, z, &mut caches);
            let new_level =
                self.new_fluid_level(dimension, kind, x, y, z, &info, &mut caches);
            if new_level != Some(level) {
                match new_level {
                    None => {
                        let air = u32::from(AIR_STATE_ID);
                        if self.set_block_with_update(dimension, x, y, z, air, out) {
                            self.resolve_liquid_mix_around(dimension, x, y, z, out);
                        }
                        return;
                    }
                    Some(new_level) => {
                        let Some(new_state) = fluid::fluid_state_id(self.registry, kind, new_level)
                        else {
                            return;
                        };
                        if !self.set_block_with_update(dimension, x, y, z, new_state, out) {
                            return;
                        }
                        self.resolve_liquid_mix_around(dimension, x, y, z, out);
                        // 状态更新/邻域混合可能已把当前格转换（如水接触蓝冰→脆冰）。
                        let still_same = self
                            .block_name_at(dimension, x, y, z)
                            .and_then(fluid::fluid_at)
                            .is_some_and(|(current_kind, current_level)| {
                                current_kind == kind && current_level == new_level
                            });
                        if !still_same {
                            return;
                        }
                        level = new_level;
                    }
                }
            }
        }
        self.spread_fluid_at(dimension, x, y, z, kind, level, out);
    }

    /// 世界流体推进：每 tick 至多处理 512 个受影响位置，队列去重且稳定后清空，
    /// 不保留无效流体/每 tick 全服扫描。到期位置按原版延迟（水 5、下界熔岩 10、
    /// 主世界熔岩 30 tick）推进；未到期位置仍做同步液体混合检查并留在队列等待到期。
    pub fn tick_fluids_for(&self, actor: &Uuid, tick: u64) -> ReplyFrames {
        let last = self.last_fluid_tick.swap(tick, Ordering::Relaxed);
        if last == tick {
            return Vec::new();
        }
        let snapshot: Vec<(String, i32, i32, i32)> = {
            let queue = self.fluid_queue.lock().unwrap_or_else(|e| e.into_inner());
            if queue.is_empty() {
                return Vec::new();
            }
            let mut snapshot: Vec<_> = queue.iter().cloned().collect();
            snapshot.sort();
            snapshot
        };
        let mut due_batch: Vec<(String, i32, i32, i32)> = Vec::new();
        let mut cleanup_batch: Vec<(String, i32, i32, i32)> = Vec::new();
        let mut deferred_mix: Vec<(String, i32, i32, i32)> = Vec::new();
        for item in &snapshot {
            let (dimension, x, y, z) = (&item.0, item.1, item.2, item.3);
            let Some(name) = self.block_name_at(dimension, x, y, z) else {
                if cleanup_batch.len() < MAX_FLUID_POSITIONS_PER_TICK {
                    cleanup_batch.push(item.clone());
                }
                continue;
            };
            match fluid::fluid_state_at(name) {
                Some((kind, _)) => {
                    let interval = kind.tick_interval_for_dimension(dimension);
                    if tick.is_multiple_of(interval) {
                        if due_batch.len() < MAX_FLUID_POSITIONS_PER_TICK {
                            due_batch.push(item.clone());
                        }
                    } else if deferred_mix.len() < MAX_FLUID_POSITIONS_PER_TICK {
                        deferred_mix.push(item.clone());
                    }
                }
                None => {
                    if cleanup_batch.len() < MAX_FLUID_POSITIONS_PER_TICK {
                        cleanup_batch.push(item.clone());
                    }
                }
            }
        }
        if due_batch.is_empty() && cleanup_batch.is_empty() && deferred_mix.is_empty() {
            return Vec::new();
        }
        if let Some(remaining) = MAX_FLUID_POSITIONS_PER_TICK.checked_sub(due_batch.len()) {
            cleanup_batch.truncate(remaining);
        } else {
            cleanup_batch.clear();
        }
        {
            let mut queue = self.fluid_queue.lock().unwrap_or_else(|e| e.into_inner());
            for item in due_batch.iter().chain(cleanup_batch.iter()) {
                queue.remove(item);
            }
        }
        // 大量未到期位置时轮转混合检查窗口，避免固定窗口外的位置长期得不到同步混合。
        let deferred_window: Vec<(String, i32, i32, i32)> = if deferred_mix.len() > 1 {
            let len = deferred_mix.len();
            let offset = (tick as usize).wrapping_mul(131) % len;
            deferred_mix
                .into_iter()
                .cycle()
                .skip(offset)
                .take(MAX_FLUID_POSITIONS_PER_TICK)
                .collect()
        } else {
            deferred_mix
        };
        let mut out: HashMap<String, ReplyFrames> = HashMap::new();
        for (dimension, x, y, z) in due_batch {
            self.tick_fluid_position(&dimension, x, y, z, &mut out);
        }
        // 非流体位置（邻域排队的空气/被替换方块）无需处理，已从队列移除。
        drop(cleanup_batch);
        for (dimension, x, y, z) in deferred_window {
            self.resolve_liquid_mix_around(&dimension, x, y, z, &mut out);
        }
        if out.is_empty() {
            return Vec::new();
        }
        let mut delivered = ReplyFrames::new();
        for (dimension, frames) in out {
            self.deliver_frames_in_dimension(actor, &dimension, &frames, &mut delivered);
        }
        delivered
    }

    fn position_is_underwater(&self, dimension: &str, position: (f64, f64, f64)) -> bool {
        let eye_y = (position.1 + PLAYER_EYE_HEIGHT).floor() as i32;
        self.get_block_in(dimension, position.0.floor() as i32, eye_y, position.2.floor() as i32)
            .and_then(|id| self.registry.block_state_name(id))
            .is_some_and(fluid::is_water_state)
    }

    /// 玩家眼睛所在方块是否浸没在水中（含水logged 方块）。
    pub fn is_underwater(&self, uuid: &Uuid) -> bool {
        let players = self.players.lock_shard(uuid);
        let Some(session) = players.get(uuid) else {
            return false;
        };
        self.position_is_underwater(&session.dimension, session.position)
    }

    pub fn player_air(&self, uuid: &Uuid) -> i32 {
        let key = (self as *const Self as usize, *uuid);
        air_states(uuid)
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
            .map_or(MAX_AIR, |state| state.air)
    }

    /// 生成/重生时主动下发一次当前氧气值，确保客户端气泡条初始化。
    pub fn air_sync_frame(&self, uuid: &Uuid) -> ReplyFrames {
        let key = (self as *const Self as usize, *uuid);
        {
            let mut states = air_states(uuid)
                .write()
                .unwrap_or_else(|e| e.into_inner());
            states.insert(key, AirState::default());
        }
        vec![(
            PACKET_SET_ENTITY_DATA,
            entity_air_payload(self.player_entity_id(uuid), MAX_AIR),
        )]
    }

    /// 玩家氧气系统：水下每 tick -1，离水每 tick +4（上限 300）；
    /// 归零后每 20 tick 造成 2 点溺水伤害，氧气变化时发送 `set_entity_data` 同步气泡条。
    pub fn tick_air_for(&self, actor: &Uuid, tick: u64) -> ReplyFrames {
        // 红石推进由 `tick_redstone_for`（每 tick 按分桶恰好一次）承担，避免 1000 玩家重复收敛。
        let (underwater, survival_like, dead) = {
            let players = self.players.lock_shard(actor);
            let Some(session) = players.get(actor) else {
                air_states(actor)
                    .write()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&(self as *const Self as usize, *actor));
                return Vec::new();
            };
            // 与 `is_underwater` 一致的 players -> chunk 锁序，避免克隆 dimension String。
            (
                self.position_is_underwater(&session.dimension, session.position),
                session.game_mode.is_survival_like(),
                session.survival.dead,
            )
        };

        let key = (self as *const Self as usize, *actor);
        // 稳态快速路径：非水下且空气/溺水计数/死亡标记均无变化时不抢写锁，
        // 仅保留每 20 tick 的气泡条同步帧（与原版 should_sync 判定一致）。
        if !underwater {
            let states = air_states(actor);
            let steady = {
                let guard = states.read().unwrap_or_else(|e| e.into_inner());
                guard.get(&key).is_some_and(|state| {
                    state.air == MAX_AIR
                        && state.drown_ticks == 0
                        && state.was_dead == dead
                        && state.last_tick.is_none_or(|last| tick >= last)
                })
            };
            if steady {
                return if tick.is_multiple_of(20) {
                    vec![(
                        PACKET_SET_ENTITY_DATA,
                        entity_air_payload(self.player_entity_id(actor), MAX_AIR),
                    )]
                } else {
                    Vec::new()
                };
            }
        }
        let (air, should_damage, should_sync) = {
            let mut states = air_states(actor)
                .write()
                .unwrap_or_else(|e| e.into_inner());
            let state = states.entry(key).or_default();
            if state.last_tick.is_none_or(|last| tick < last) || (state.was_dead && !dead) {
                *state = AirState::default();
            }
            state.last_tick = Some(tick);
            state.was_dead = dead;
            let previous = state.air;
            let mut damage = false;
            if dead {
                state.air = MAX_AIR;
                state.drown_ticks = 0;
            } else if underwater {
                state.air = (state.air - 1).max(0);
                if state.air == 0 && survival_like {
                    state.drown_ticks += 1;
                    if state.drown_ticks >= DROWN_DAMAGE_INTERVAL_TICKS {
                        state.drown_ticks = 0;
                        damage = true;
                    }
                } else {
                    state.drown_ticks = 0;
                }
            } else {
                state.air = (state.air + AIR_RECOVERY_PER_TICK).min(MAX_AIR);
                state.drown_ticks = 0;
            }
            let sync = previous != state.air || tick.is_multiple_of(20);
            (state.air, damage, sync)
        };
        if should_damage {
            let mut players = self.players.lock_shard(actor);
            if let Some(session) = players.get_mut(actor)
                && session.game_mode.is_survival_like()
                && !session.survival.dead
            {
                session.survival.damage(DROWN_DAMAGE);
            }
        }
        if should_sync {
            return vec![(
                PACKET_SET_ENTITY_DATA,
                entity_air_payload(self.player_entity_id(actor), air),
            )];
        }
        Vec::new()
    }

    /// 已加载区块的确定性随机刻：每 tick 最多采样 32 个区块 × `speed` 个水平位置 × 5 个高度，
    /// 命中的未成熟作物按 1/4 概率推进 1 个 age，返回 `block_update` 帧。
    pub fn tick_random_ticks_for(&self, actor: &Uuid, tick: u64) -> ReplyFrames {
        self.tick_random_ticks_for_bucket(actor, tick, None)
    }

    pub(super) fn tick_random_ticks_for_bucket(
        &self,
        actor: &Uuid,
        tick: u64,
        buckets: Option<Vec<usize>>,
    ) -> ReplyFrames {
        let buckets: Vec<usize> = buckets
            .unwrap_or_else(|| (0..TICK_BUCKETS).collect())
            .into_iter()
            .filter(|&b| self.last_random_tick[b].swap(tick, Ordering::Relaxed) != tick)
            .collect();
        if buckets.is_empty() {
            return Vec::new();
        }
        let speed = self.rules_snapshot_fast().random_tick_speed;
        if speed <= 0 {
            return Vec::new();
        }
        let chunks: Vec<(String, i32, i32)> = self
            .all_chunk_coords()
            .into_iter()
            .filter(|(dimension, cx, cz)| {
                buckets.contains(&region_tick_bucket(dimension, *cx, *cz))
            })
            .collect();
        if chunks.is_empty() {
            return Vec::new();
        }
        let chunks_len = chunks.len();
        let offset = (tick as usize).wrapping_mul(7) % chunks_len;
        let chunks: Vec<(String, i32, i32)> = chunks
            .into_iter()
            .cycle()
            .skip(offset)
            .take(32.min(chunks_len))
            .collect();
        let mut out: HashMap<String, ReplyFrames> = HashMap::new();
        for (dimension, cx, cz) in chunks {
            for (index, (x, y, z)) in
                random_ticks::sample_positions(tick, cx, cz, self.seed, speed)
                    .into_iter()
                    .enumerate()
            {
                let Some(state) = self.get_block_in(&dimension, x, y, z) else {
                    continue;
                };
                let Some(name) = self.registry.block_state_name(state) else {
                    continue;
                };
                // 方块行为 `on_random_tick` 分发入口：空注册表时 AtomicBool 早退。
                if self.has_block_behaviors()
                    && let Some(_guard) = super::interact::BehaviorDispatchGuard::enter()
                    && let Some(base) = super::interact::behavior_context(
                        self,
                        &dimension,
                        x,
                        y,
                        z,
                        state,
                        tick,
                        tick ^ ((x as u64) << 32) ^ ((z as u64) << 16) ^ (index as u64),
                    )
                {
                    let frames = self.dispatch_random_tick(&RandomTickEvent { base });
                    super::interact::broadcast_behavior_frames(self, &dimension, &frames);
                }
                if random_ticks::crop_max_age(redstone::parse_state_name(name).0).is_none() {
                    continue;
                }
                let roll = random_ticks::pseudo_rand(
                    tick ^ ((x as u64) << 32) ^ ((z as u64) << 16) ^ (index as u64) ^ (self.seed as u64),
                );
                if (roll & 3) != 0 {
                    continue;
                }
                if self.grow_crop_at(&dimension, x, y, z) {
                    out.entry(dimension.clone()).or_default().push((
                        PACKET_BLOCK_UPDATE,
                        block_update_payload((x, y, z), self.get_block_in(&dimension, x, y, z).unwrap()),
                    ));
                }
            }
        }
        if out.is_empty() {
            return Vec::new();
        }
        let mut delivered = ReplyFrames::new();
        for (dimension, frames) in out {
            self.deliver_frames_in_dimension(actor, &dimension, &frames, &mut delivered);
        }
        delivered
    }

    fn state_name_at(&self, dimension: &str, x: i32, y: i32, z: i32) -> Option<String> {
        self.get_block_in(dimension, x, y, z)
            .and_then(|id| self.registry.block_state_name(id))
            .map(str::to_string)
    }

    /// Wiki "Redstone comparator § Fullness of containers"：按容器内物品填充度计算 0..=15 模拟信号。
    fn container_signal_at(&self, dimension: &str, x: i32, y: i32, z: i32, base: &str) -> u8 {
        if !redstone::is_comparator_readable_container(base) {
            return 0;
        }
        let Some(entity) = self.block_entity(dimension, x, y, z) else {
            return 0;
        };
        let items = entity.items(self.registry);
        let counts: Vec<u32> = items.iter().map(|slot| slot.count.max(0) as u32).collect();
        let max_stacks: Vec<u32> = items
            .iter()
            .map(|slot| {
                let name = self
                    .registry
                    .item(slot.item)
                    .map(|info| info.name)
                    .unwrap_or("");
                redstone::max_stack_size_for_item(name)
            })
            .collect();
        redstone::container_analog_signal(&counts, &max_stacks)
    }

    /// 陷阱箱访问数信号（Wiki "Trapped Chest"）：被玩家/铜傀儡打开时输出访问者数（0..=15）。
    /// 当方块实体携带 `OpenCount`/`open_count` 字段时按该值输出；未打开时为 0。
    /// 注意：此数字信号不会用于比较器后沿输入（比较器只读取容器填充度）。
    fn trapped_chest_open_signal(&self, dimension: &str, x: i32, y: i32, z: i32) -> u8 {
        let Some(entity) = self.block_entity(dimension, x, y, z) else {
            return 0;
        };
        if entity.id != "minecraft:trapped_chest" {
            return 0;
        }
        let qexed_nbt::Tag::Compound(map) = &entity.nbt else {
            return 0;
        };
        let value = map
            .get("OpenCount")
            .or_else(|| map.get("open_count"))
            .and_then(|tag| match tag {
                qexed_nbt::Tag::Int(v) => Some(*v),
                qexed_nbt::Tag::Short(v) => Some(i32::from(*v)),
                qexed_nbt::Tag::Byte(v) => Some(i32::from(*v)),
                _ => None,
            })
            .unwrap_or(0);
        value.clamp(0, 15) as u8
    }

    /// 26.4.1 `Direction` 水平方向名 → Qexed 偏移方向索引（0=DOWN..5=EAST）。
    fn facing_offset_dir(facing: &str) -> u8 {
        match facing {
            "north" => 2,
            "south" => 3,
            "west" => 4,
            "east" => 5,
            _ => 2,
        }
    }

    /// 水平偏移 `(dx, dz)` → 26.4.1 方向名。
    fn horizontal_dir_name(dx: i32, dz: i32) -> &'static str {
        match (dx, dz) {
            (0, -1) => "north",
            (0, 1) => "south",
            (-1, 0) => "west",
            (1, 0) => "east",
            _ => "north",
        }
    }

    /// 26.4.1 `BlockState.hasAnalogOutputSignal` 的当前模拟输出（容器填充度 / 铜灯亮灭）。
    fn analog_output_at(&self, dimension: &str, x: i32, y: i32, z: i32, base: &str) -> u8 {
        if base.ends_with("copper_bulb") {
            // 26.4.1 `CopperBulbBlock.getAnalogOutputSignal`：lit ? 15 : 0。
            return self
                .state_name_at(dimension, x, y, z)
                .and_then(|name| {
                    let (_, props) = redstone::parse_state_name(&name);
                    props.get("lit").copied().map(|v| if v == "true" { 15 } else { 0 })
                })
                .unwrap_or(0);
        }
        self.container_signal_at(dimension, x, y, z, base)
    }

    /// 比较器后沿输入信号：比较器模式用容器填充度（原版 `hasAnalogOutputSignal`
    /// 无条件覆盖数字信号，故陷阱箱打开时不激活背朝它的比较器），
    /// 中继器模式用数字强信号（陷阱箱打开时以访问数激活背朝它的中继器）。
    /// 26.4.1 `DiodeBlock.getInputSignal`：输入位于 `pos.relative(FACING)`
    /// （facing=输入侧，输出在反方向）；若输入侧为红石导体，
    /// 再与导体同一方向再后一格信号取最大。
    fn diode_rear_input(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        facing: &str,
        analog: bool,
    ) -> u8 {
        let (dx, dy, dz) = redstone::facing_offset(facing);
        let (bx, by, bz) = (x + dx, y + dy, z + dz);
        let Some(back_name) = self.state_name_at(dimension, bx, by, bz) else {
            return 0;
        };
        let (back_base, _) = redstone::parse_state_name(&back_name);
        if analog && redstone::has_analog_output_signal(back_base) {
            return self.analog_output_at(dimension, bx, by, bz, back_base);
        }
        let dir = Self::facing_offset_dir(facing);
        // 26.4.1 `DiodeBlock.getInputSignal` → `level.getSignal(pos.relative(FACING), FACING)`，
        // 方向化读取含导体弱充能，不接收背向二极管输出。
        let mut input = self.neighbor_signal(dimension, bx, by, bz, dir);
        if input < 15 && redstone::is_redstone_conductor(back_base) {
            let behind = self.neighbor_signal(dimension, bx + dx, by + dy, bz + dz, dir);
            input = input.max(behind);
        }
        input
    }

    /// 26.4.1 `DiodeBlock.getAlternateSignal` → `SignalGetter.getControlInputSignal(pos, sideDir, false)`：
    /// 比较器侧输入只接受红石块、红石粉与定向 `isSignalSource` 的 `getDirectSignal`，
    /// 弱充能导体（非信号源）不作为侧输入。
    fn comparator_side_input(&self, dimension: &str, x: i32, y: i32, z: i32, facing: &str) -> u8 {
        let (dx, _, dz) = redstone::facing_offset(facing);
        let side_signal = |sx: i32, sz: i32| -> u8 {
            let Some(name) = self.state_name_at(dimension, sx, y, sz) else {
                return 0;
            };
            let (base, _) = redstone::parse_state_name(&name);
            if base == "minecraft:redstone_block" {
                return 15;
            }
            if redstone::is_redstone_wire(base) {
                return redstone::strong_signal(&name);
            }
            if !redstone::is_signal_source(base) {
                return 0;
            }
            let dir = Self::facing_offset_dir(Self::horizontal_dir_name(sx - x, sz - z));
            self.signal_toward_at(dimension, sx, y, sz, dir, true)
        };
        side_signal(x - dz, z + dx).max(side_signal(x + dz, z - dx))
    }

    /// 比较器当前目标输出（0..=15），与 `powered` 状态无关，用于计算 2 tick 后的状态更新。
    fn comparator_target_output(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        props: &std::collections::HashMap<&str, &str>,
    ) -> u8 {
        let facing = props.get("facing").copied().unwrap_or("north");
        let mode = props.get("mode").copied().unwrap_or("compare");
        let rear = self.diode_rear_input(dimension, x, y, z, facing, true);
        let side = self.comparator_side_input(dimension, x, y, z, facing);
        redstone::comparator_output_signal(rear, side, mode)
    }

    /// 26.4.1 `ComparatorBlock.getOutputSignal` → `ComparatorBlockEntity.outputSignal`：
    /// 读取已延迟 2 游戏刻落地并缓存的模拟输出强度（而非实时输入计算结果）。
    fn comparator_emitted_output(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        powered: bool,
        props: &std::collections::HashMap<&str, &str>,
    ) -> u8 {
        let key = (
            self as *const PlayWorld as usize,
            dimension.to_string(),
            x,
            y,
            z,
        );
        if let Some(value) = comparator_output_cache()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
            .copied()
        {
            return value;
        }
        // 尚未建立输出缓存（例如加载已有通电比较器）：按当前状态初始化。
        if powered {
            self.comparator_target_output(dimension, x, y, z, props)
        } else {
            0
        }
    }

    /// 26.4.1 `SignalGetter.getSignal(neighborPos, offsetDir)`：方向化信号强度
    /// （能读取比较器模拟输出、陷阱箱访问数与红石导体弱充能）。
    fn neighbor_signal(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        offset_dir: u8,
    ) -> u8 {
        let Some(name) = self.state_name_at(dimension, x, y, z) else {
            return 0;
        };
        let (base, props) = redstone::parse_state_name(&name);
        if base == "minecraft:trapped_chest" {
            return self.trapped_chest_open_signal(dimension, x, y, z);
        }
        if redstone::is_comparator(base) {
            // 原版 `ComparatorBlock.getSignal` 仅沿 FACING 方向输出 `outputSignal`
            // （由 ComparatorBlockEntity 缓存，2 游戏刻延迟）。
            let powered = props.get("powered") == Some(&"true");
            if !powered
                || offset_dir != Self::facing_offset_dir(props.get("facing").copied().unwrap_or("north"))
            {
                return 0;
            }
            return self.comparator_emitted_output(dimension, x, y, z, powered, &props);
        }
        self.signal_toward_at(dimension, x, y, z, offset_dir, true)
    }

    /// 26.4.1 `SignalGetter.getDirectSignalTo(pos)`：各方向邻居向 `pos` 提供的
    /// 直接（强充能/弱充能来源）信号最大值。
    /// `should_signal` 对应 `RedstoneWireBlock.shouldSignal`：红石粉自身求值期间为 false
    /// （避免粉→导体→粉反馈自持），其它消费者求值时为 true（粉→上方导体提供弱充能）。
    fn direct_signal_into(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        should_signal: bool,
    ) -> u8 {
        const DIRS: [(u8, i32, i32, i32); 6] = [
            (0, 0, -1, 0),
            (1, 0, 1, 0),
            (2, 0, 0, -1),
            (3, 0, 0, 1),
            (4, -1, 0, 0),
            (5, 1, 0, 0),
        ];
        let mut strong = 0_u8;
        for &(dir, dx, dy, dz) in &DIRS {
            let Some(name) = self.state_name_at(dimension, x + dx, y + dy, z + dz) else {
                continue;
            };
            let (base, props) = redstone::parse_state_name(&name);
            // 26.4.1 `RedstoneWireBlock.getDirectSignal` = shouldSignal ? getSignal : 0；
            // `getSignal(dir=UP)` 无条件返回 ownSignal，水平方向按朝向目标侧连接属性门控。
            let mut direct = if redstone::is_redstone_wire(base) {
                if should_signal {
                    redstone::signal_toward(&name, dir)
                } else {
                    0
                }
            } else if base == "minecraft:redstone_torch" {
                if dir == 0 && props.get("lit") == Some(&"true") {
                    15
                } else {
                    0
                }
            } else if base == "minecraft:redstone_wall_torch" {
                // 26.4.1 `RedstoneWallTorchBlock` 继承 `RedstoneTorchBlock.getDirectSignal`：
                // 仅 `direction == DOWN` 才返回 `getSignal`（与 `facing` 水平侧无关）。
                if dir == 0 && props.get("lit") == Some(&"true") {
                    15
                } else {
                    0
                }
            } else if base == "minecraft:redstone_block" {
                15
            } else if base == "minecraft:lever"
                || base.ends_with("_button")
                || base.ends_with("_pressure_plate")
            {
                if props.get("powered") == Some(&"true") {
                    15
                } else {
                    0
                }
            } else if redstone::is_repeater(base) || redstone::is_comparator(base) {
                let facing = props.get("facing").copied().unwrap_or("north");
                let dir_name = match dir {
                    2 => "north",
                    3 => "south",
                    4 => "west",
                    5 => "east",
                    _ => "",
                };
                if facing == dir_name && props.get("powered") == Some(&"true") {
                    if redstone::is_comparator(base) {
                        self.comparator_emitted_output(
                            dimension,
                            x + dx,
                            y + dy,
                            z + dz,
                            true,
                            &props,
                        )
                    } else {
                        15
                    }
                } else {
                    0
                }
            } else {
                0
            };
            // 方块行为弱信号查询：空注册表时 AtomicBool 早退并返回核心默认 0。
            if self.has_block_behaviors()
                && let Some(_guard) = super::interact::BehaviorDispatchGuard::enter()
                && let Some(state_id) =
                    self.get_block_in(dimension, x + dx, y + dy, z + dz)
                && let Some(base) = super::interact::behavior_context(
                    self,
                    dimension,
                    x + dx,
                    y + dy,
                    z + dz,
                    state_id,
                    self.world_tick.load(Ordering::Relaxed),
                    0,
                )
            {
                direct = direct.max(
                    self.dispatch_weak_power(&PowerQuery {
                        base,
                        from: redstone::behavior_direction_for_offset(dir),
                    })
                    .unwrap_or(0),
                );
            }
            strong = strong.max(direct);
            if strong >= 15 {
                return 15;
            }
        }
        strong
    }

    /// 26.4.1 `SignalGetter.getSignal(neighborPos, offsetDir)`：
    /// 红石粉按 `getSignal` 连接属性定向输出；比较器按模拟输出、陷阱箱按访问数；
    /// 红石导体按 `getSignal` 叠加 `getDirectSignalTo` 强/弱充能信号。
    fn signal_toward_at(
        &self,
        dimension: &str,
        sx: i32,
        sy: i32,
        sz: i32,
        offset_dir: u8,
        should_signal: bool,
    ) -> u8 {
        let Some(name) = self.state_name_at(dimension, sx, sy, sz) else {
            return 0;
        };
        let (base, props) = redstone::parse_state_name(&name);
        if base == "minecraft:trapped_chest" {
            return self.trapped_chest_open_signal(dimension, sx, sy, sz);
        }
        if redstone::is_comparator(base) {
            let powered = props.get("powered") == Some(&"true");
            if !powered
                || offset_dir != Self::facing_offset_dir(props.get("facing").copied().unwrap_or("north"))
            {
                return 0;
            }
            return self.comparator_emitted_output(dimension, sx, sy, sz, powered, &props);
        }
        let own = redstone::signal_toward(&name, offset_dir);
        // 方块行为强信号查询：空注册表时 AtomicBool 早退并返回核心默认 0。
        let own = if self.has_block_behaviors()
            && let Some(_guard) = super::interact::BehaviorDispatchGuard::enter()
            && let Some(state_id) = self.get_block_in(dimension, sx, sy, sz)
            && let Some(base) = super::interact::behavior_context(
                self,
                dimension,
                sx,
                sy,
                sz,
                state_id,
                self.world_tick.load(Ordering::Relaxed),
                0,
            )
        {
            own.max(
                self.dispatch_strong_power(&PowerQuery {
                    base,
                    from: redstone::behavior_direction_for_offset(offset_dir),
                })
                .unwrap_or(0),
            )
        } else {
            own
        };
        if own >= 15 || !redstone::is_redstone_conductor(base) {
            return own;
        }
        // 26.4.1 `SignalGetter.getSignal`：红石导体额外叠加 `getDirectSignalTo` 强充能。
        own.max(self.direct_signal_into(dimension, sx, sy, sz, should_signal))
    }

    /// Wiki "Redstone dust" / 26.4.1 `DefaultRedstoneWireEvaluator.calculateTargetStrength`：
    /// `max(block_signal, incoming_wire_signal - 1)`，强信号为 15 时直接取 15；
    /// `block_signal` 来自非红石粉邻居的定向建议信号（`shouldSignal=false` 时红石粉不参与）；
    /// `incoming_wire_signal` 取水平相邻红石粉以及上/下坡邻格红石粉的最大功率。
    fn wire_target_power(&self, dimension: &str, x: i32, y: i32, z: i32) -> u8 {
        const DIRS: [(u8, i32, i32, i32); 6] = [
            (0, 0, -1, 0),
            (1, 0, 1, 0),
            (2, 0, 0, -1),
            (3, 0, 0, 1),
            (4, -1, 0, 0),
            (5, 1, 0, 0),
        ];
        let mut block_signal = 0_u8;
        for &(dir, dx, dy, dz) in &DIRS {
            let (nx, ny, nz) = (x + dx, y + dy, z + dz);
            let Some(nb_name) = self.state_name_at(dimension, nx, ny, nz) else {
                continue;
            };
            if redstone::is_redstone_wire(redstone::parse_state_name(&nb_name).0) {
                continue;
            }
            // 26.4.1 `RedstoneWireBlock.getBlockSignal`：求值期间 shouldSignal=false，
            // 屏蔽所有红石粉的 direct signal，仅非粉邻居参与 `getBestNeighborSignal`。
            block_signal = block_signal.max(self.signal_toward_at(
                dimension,
                nx,
                ny,
                nz,
                dir,
                false,
            ));
            if block_signal >= 15 {
                return 15;
            }
        }
        let wire_power = |name: &str| -> u8 {
            if redstone::is_redstone_wire(redstone::parse_state_name(name).0) {
                redstone::strong_signal(name)
            } else {
                0
            }
        };
        let mut incoming_wire = 0_u8;
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let (nx, nz) = (x + dx, z + dz);
            // 邻格缺失（空气）按非导体处理：原版 getIncomingWireSignal 对空气邻居
            // 仍检查其下方一格的下坡红石粉（DefaultRedstoneWireEvaluator）。
            let nb_name = self.state_name_at(dimension, nx, y, nz);
            if let Some(nb) = &nb_name {
                incoming_wire = incoming_wire.max(wire_power(nb));
            }
            let nb_conductor = nb_name.as_deref().is_some_and(|nb| {
                redstone::is_redstone_conductor(redstone::parse_state_name(nb).0)
            });
            // 26.4.1 `RedstoneWireEvaluator.getIncomingWireSignal`（字节码 61–96）：
            // neighbor 是导体时，检查**当前粉正上方** `(x, y+1, z)` 是否非导体，
            // 才允许从 `(nx, y+1, nz)` 取上坡粉信号；否则禁止穿过导体斜上取信号。
            let above_center = self.state_name_at(dimension, x, y + 1, z);
            let center_conductor = above_center.as_deref().is_some_and(|name| {
                redstone::is_redstone_conductor(redstone::parse_state_name(name).0)
            });
            if nb_conductor && !center_conductor {
                let above = self.state_name_at(dimension, nx, y + 1, nz);
                if let Some(up_name) = above {
                    incoming_wire = incoming_wire.max(wire_power(&up_name));
                }
            } else if !nb_conductor
                && let Some(down) = self.state_name_at(dimension, nx, y - 1, nz)
            {
                incoming_wire = incoming_wire.max(wire_power(&down));
            }
        }
        let from_wire = incoming_wire.saturating_sub(1);
        if block_signal >= 15 {
            15
        } else {
            block_signal.max(from_wire)
        }
    }

    /// 26.4.1 `SignalGetter.hasNeighborSignal(pos)`：6 邻域 `getSignal > 0`。
    fn has_neighbor_signal(&self, dimension: &str, x: i32, y: i32, z: i32) -> bool {
        const DIRS: [(u8, i32, i32, i32); 6] = [
            (0, 0, -1, 0),
            (1, 0, 1, 0),
            (2, 0, 0, -1),
            (3, 0, 0, 1),
            (4, -1, 0, 0),
            (5, 1, 0, 0),
        ];
        DIRS.iter().any(|&(dir, dx, dy, dz)| {
            self.signal_toward_at(dimension, x + dx, y + dy, z + dz, dir, true) > 0
        })
    }

    /// 26.4.1 `RedstoneTorchBlock.hasNeighborSignal` /
    /// `RedstoneWallTorchBlock.hasNeighborSignal`：
    /// 落地火把检查下方方块向 DOWN 的信号；墙挂火把检查支撑墙沿 facing 反方向的信号。
    fn torch_has_neighbor_signal(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        base: &str,
        props: &std::collections::HashMap<&str, &str>,
    ) -> bool {
        if base == "minecraft:redstone_wall_torch" {
            let facing = props.get("facing").copied().unwrap_or("north");
            let (dx, dy, dz) = redstone::facing_offset(facing);
            let back = (x - dx, y - dy, z - dz);
            let offset_dir = Self::facing_offset_dir(Self::horizontal_dir_name(-dx, -dz));
            self.signal_toward_at(dimension, back.0, back.1, back.2, offset_dir, true) > 0
        } else {
            self.signal_toward_at(dimension, x, y - 1, z, 0, true) > 0
        }
    }

    /// 26.4.1 `RedstoneTorchBlock.tick`（96–184）中的 `isToggledTooFrequently`（330–375）：
    /// 60 游戏刻内同一坐标 ≥ 8 次熄灭即烧毁。`record_extinguish=true` 时登记一次熄灭。
    fn torch_toggled_too_frequently(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        tick: u64,
        record_extinguish: bool,
    ) -> bool {
        let key = (self as *const PlayWorld as usize, dimension.to_string(), x, y, z);
        let mut map = torch_toggles().lock().unwrap_or_else(|e| e.into_inner());
        let times = map.entry(key).or_default();
        while let Some(&first) = times.first() {
            if tick.saturating_sub(first) > redstone::TORCH_RECENT_TOGGLE_WINDOW_TICKS {
                times.remove(0);
            } else {
                break;
            }
        }
        if record_extinguish {
            times.push(tick);
        }
        times.len() >= redstone::TORCH_MAX_RECENT_TOGGLES
    }

    /// 26.4.1 `RedstoneTorchBlock.tick`：2 tick 计划刻到期后按 `hasNeighborSignal`
    /// 翻转，并在 60 tick 内 8 次熄灭时烧毁（levelEvent 1502 + 160 tick 后复燃尝试）。
    fn torch_block_tick(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        tick: u64,
        out: &mut HashMap<String, ReplyFrames>,
    ) {
        let Some(state) = self.get_block_in(dimension, x, y, z) else {
            return;
        };
        let Some(name) = self.registry.block_state_name(state) else {
            return;
        };
        let (base, props) = redstone::parse_state_name(name);
        if !redstone::is_redstone_torch(base) {
            return;
        }
        let signal = self.torch_has_neighbor_signal(dimension, x, y, z, base, &props);
        let lit = props.get("lit") == Some(&"true");
        let next_lit = if lit {
            if signal {
                if self.torch_toggled_too_frequently(dimension, x, y, z, tick, true) {
                    out.entry(dimension.to_string()).or_default().push((
                        crate::codec::PACKET_LEVEL_EVENT,
                        crate::codec::level_event_payload(1502, (x, y, z), 0, false),
                    ));
                    schedule_redstone_event(
                        dimension,
                        x,
                        y,
                        z,
                        tick + redstone::TORCH_RESTART_DELAY_TICKS,
                        ScheduledRedstoneEvent::TorchTick,
                    );
                }
                Some(false)
            } else {
                None
            }
        } else if !signal {
            if self.torch_toggled_too_frequently(dimension, x, y, z, tick, false) {
                None
            } else {
                Some(true)
            }
        } else {
            None
        };
        if let Some(lit) = next_lit
            && let Some(next) = redstone::set_bool_prop(self.registry, name, "lit", lit)
            && next != state
            && self.set_block_in(dimension, x, y, z, next).is_some()
        {
            out.entry(dimension.to_string())
                .or_default()
                .push((PACKET_BLOCK_UPDATE, block_update_payload((x, y, z), next)));
            self.enqueue_redstone(dimension, x, y, z);
        }
    }

    /// 26.4.1 `ObserverBlock.tick`：2 tick 计划刻到期后翻转 `POWERED`，
    /// 亮起时再调度 2 tick 关闭刻；每次变化都向输出面邻域发送方块更新。
    fn observer_tick(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        tick: u64,
        out: &mut HashMap<String, ReplyFrames>,
    ) {
        let Some(state) = self.get_block_in(dimension, x, y, z) else {
            return;
        };
        let Some(name) = self.registry.block_state_name(state) else {
            return;
        };
        let (base, props) = redstone::parse_state_name(name);
        if base != "minecraft:observer" {
            return;
        }
        let powered = props.get("powered") == Some(&"true");
        if powered {
            if let Some(next) = redstone::set_bool_prop(self.registry, name, "powered", false)
                && next != state
                && self.set_block_with_update(dimension, x, y, z, next, out)
            {
                self.enqueue_redstone(dimension, x, y, z);
            }
        } else {
            if let Some(next) = redstone::set_bool_prop(self.registry, name, "powered", true)
                && next != state
                && self.set_block_with_update(dimension, x, y, z, next, out)
            {
                schedule_redstone_event(
                    dimension,
                    x,
                    y,
                    z,
                    tick + redstone::OBSERVER_PULSE_TICKS,
                    ScheduledRedstoneEvent::ObserverTick,
                );
                self.enqueue_redstone(dimension, x, y, z);
            }
        }
    }

    /// 26.4.1 `ComparatorBlock.tick` → `refreshOutputState`：
    /// 计划刻到期后才把 `calculateOutputSignal()` 写入 `ComparatorBlockEntity.outputSignal`
    /// 并同步 `POWERED`，因此**所有模拟强度变化均延迟 2 游戏刻**（B8）。
    fn comparator_tick(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        out: &mut HashMap<String, ReplyFrames>,
    ) {
        let Some(state) = self.get_block_in(dimension, x, y, z) else {
            return;
        };
        let Some(name) = self.registry.block_state_name(state) else {
            return;
        };
        let (base, props) = redstone::parse_state_name(name);
        if !redstone::is_comparator(base) {
            return;
        }
        let want = self.comparator_target_output(dimension, x, y, z, &props);
        let key = (
            self as *const PlayWorld as usize,
            dimension.to_string(),
            x,
            y,
            z,
        );
        comparator_output_cache()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key, want);
        let powered = props.get("powered") == Some(&"true");
        if powered != (want > 0)
            && let Some(next) = redstone::set_bool_prop(self.registry, name, "powered", want > 0)
            && next != state
            && self.set_block_with_update(dimension, x, y, z, next, out)
        {
            self.enqueue_redstone(dimension, x, y, z);
        }
        // 26.4.1 `refreshOutputState` 无条件 `updateNeighborsInFront`，
        // 让下游红石粉/元件读取新的模拟强度。
        self.enqueue_redstone_neighbors(dimension, x, y, z);
    }

    /// 26.4.1 `TargetBlock.tick`：衰减刻到期把 `OUTPUT_POWER` 归零并更新前方邻域。
    fn target_decay_tick(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        out: &mut HashMap<String, ReplyFrames>,
    ) {
        let Some(state) = self.get_block_in(dimension, x, y, z) else {
            return;
        };
        let Some(name) = self.registry.block_state_name(state) else {
            return;
        };
        if redstone::parse_state_name(name).0 != "minecraft:target" {
            return;
        }
        if let Some(next) = redstone::state_id_with_props(self.registry, name, &[("power", "0")])
            && next != state
            && self.set_block_with_update(dimension, x, y, z, next, out)
        {
            self.enqueue_redstone(dimension, x, y, z);
        }
    }

    /// 26.4.1 `TargetBlock.onProjectileHit` → `updateRedstoneOutput`：
    /// 命中写 `power=1..15` 并调度衰减刻（箭 20 tick，其它弹丸 8 tick），
    /// 已有衰减刻时保持既有计时不变（`hasScheduledTick` 去重）。
    pub fn hit_target_at(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        hit: (f64, f64, f64),
        face: &str,
        is_arrow: bool,
    ) -> ReplyFrames {
        let Some(dim) = dimension::normalize(dimension) else {
            return Vec::new();
        };
        let Some(state) = self.get_block_in(&dim, x, y, z) else {
            return Vec::new();
        };
        let Some(name) = self.registry.block_state_name(state) else {
            return Vec::new();
        };
        if redstone::parse_state_name(name).0 != "minecraft:target" {
            return Vec::new();
        }
        let strength = redstone::target_signal_for_hit(hit, face);
        let tick = self.world_tick.load(Ordering::Relaxed).max(1);
        let mut out: HashMap<String, ReplyFrames> = HashMap::new();
        let already = scheduled_redstone_events()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .any(|e| {
                e.1 == dim && e.2 == x && e.3 == y && e.4 == z && e.5 == ScheduledRedstoneEvent::TargetDecay
            });
        if !already {
            let duration = if is_arrow {
                redstone::TARGET_ARROW_TICKS
            } else {
                redstone::TARGET_OTHER_TICKS
            };
            schedule_redstone_event(
                &dim,
                x,
                y,
                z,
                tick + duration,
                ScheduledRedstoneEvent::TargetDecay,
            );
            if let Some(next) =
                redstone::state_id_with_props(self.registry, name, &[("power", &strength.to_string())])
                && next != state
                && self.set_block_with_update(&dim, x, y, z, next, &mut out)
            {
                self.enqueue_redstone(&dim, x, y, z);
            }
        }
        let frames = out.remove(&dim).unwrap_or_default();
        if !frames.is_empty() {
            self.broadcast_except_in(&Uuid::nil(), Some(&dim), &frames);
        }
        frames
    }

    /// 26.4.1 `PistonBaseBlock.triggerEvent` / `moveBlocks`：
    /// 依据 `PistonStructureResolver` 计划推动/拉回方块，维护 `extended` 与 `piston_head`。
    fn piston_step(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        name: &str,
        props: &std::collections::HashMap<&str, &str>,
        out: &mut HashMap<String, ReplyFrames>,
    ) -> Option<u32> {
        let (base, _) = redstone::parse_state_name(name);
        let sticky = base == "minecraft:sticky_piston";
        if base != "minecraft:piston" && !sticky {
            return None;
        }
        let facing = props.get("facing").copied()?;
        let extended = props.get("extended") == Some(&"true");
        let piston_index = redstone::dir_index_from_name(facing);
        let powered = redstone::piston_neighbor_powered((x, y, z), facing, |nx, ny, nz| {
            self.state_name_at(dimension, nx, ny, nz)
        });
        if powered && !extended {
            let plan = redstone::resolve_piston_plan(
                (x, y, z),
                facing,
                true,
                -64,
                319,
                |nx, ny, nz| self.state_name_at(dimension, nx, ny, nz),
            )?;
            self.apply_piston_plan(
                dimension,
                (x, y, z),
                piston_index,
                true,
                &plan,
                out,
            );
            out.entry(dimension.to_string()).or_default().push(crate::sound::sound_frame(
                "minecraft:block.piston.extend",
                crate::sound::SOURCE_BLOCK,
                (f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5),
                0.5,
                0.75,
                i64::from(x) * 31 + i64::from(y) * 17 + i64::from(z),
            ));
            let head_pos = redstone::offset_pos((x, y, z), piston_index, 1);
            let head_name = format!(
                "minecraft:piston_head[facing={facing},short=false,type={}]",
                if sticky { "sticky" } else { "normal" }
            );
            if let Some(head_id) = self.registry.block_state_id(&head_name) {
                self.set_block_with_update(dimension, head_pos.0, head_pos.1, head_pos.2, head_id, out);
            }
            redstone::set_bool_prop(self.registry, name, "extended", true)
        } else if !powered && extended {
            let head_pos = redstone::offset_pos((x, y, z), piston_index, 1);
            // 26.4.1 `PistonBaseBlock.triggerEvent`（209–317）缩回时先移除/替换活塞头，
            // 再从 `pos.relative(facing, 2)` 沿反方向解析粘性拉回，避免活塞头阻断拉回链。
            self.set_block_with_update(
                dimension,
                head_pos.0,
                head_pos.1,
                head_pos.2,
                u32::from(AIR_STATE_ID),
                out,
            );
            if sticky {
                // 26.4.1 `PistonBaseBlock.triggerEvent` bytecode 427–532：
                // 仅 PUSH_PULL 或另一活塞会被粘性活塞拉回；其余不再拉回。
                let front_pos = redstone::offset_pos((x, y, z), piston_index, 2);
                let back_facing = redstone::dir_name_from_index(redstone::opposite_dir_index(piston_index));
                let should_pull = self
                    .state_name_at(dimension, front_pos.0, front_pos.1, front_pos.2)
                    .is_some_and(|front| {
                        let (fb, _) = redstone::parse_state_name(&front);
                        !matches!(fb, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
                            && redstone::piston_is_pushable(
                                &front,
                                front_pos.1,
                                -64,
                                319,
                                back_facing,
                                false,
                                facing,
                            )
                            && (redstone::piston_push_reaction(fb) == "push_pull"
                                || fb == "minecraft:piston"
                                || fb == "minecraft:sticky_piston")
                    });
                if should_pull
                    && let Some(plan) = redstone::resolve_piston_plan(
                        (x, y, z),
                        facing,
                        false,
                        -64,
                        319,
                        |nx, ny, nz| self.state_name_at(dimension, nx, ny, nz),
                    )
                {
                    self.apply_piston_plan(
                        dimension,
                        (x, y, z),
                        piston_index,
                        false,
                        &plan,
                        out,
                    );
                }
            }
            out.entry(dimension.to_string()).or_default().push(crate::sound::sound_frame(
                "minecraft:block.piston.contract",
                crate::sound::SOURCE_BLOCK,
                (f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5),
                0.5,
                0.75,
                i64::from(x) * 31 + i64::from(y) * 17 + i64::from(z),
            ));
            redstone::set_bool_prop(self.registry, name, "extended", false)
        } else {
            None
        }
    }

    fn apply_piston_plan(
        &self,
        dimension: &str,
        piston_pos: (i32, i32, i32),
        piston_index: u8,
        extending: bool,
        plan: &redstone::PistonMovePlan,
        out: &mut HashMap<String, ReplyFrames>,
    ) {
        let move_index = if extending {
            piston_index
        } else {
            redstone::opposite_dir_index(piston_index)
        };
        let air = u32::from(AIR_STATE_ID);
        for &(dx, dy, dz) in &plan.to_destroy {
            self.set_block_with_update(dimension, dx, dy, dz, air, out);
        }
        // 从最前端向后端依次读出旧状态，避免同一列连锁搬运互相覆盖。
        let mut moved: Vec<((i32, i32, i32), u32)> = Vec::new();
        for &pos in plan.to_push.iter().rev() {
            if let Some(state) = self.get_block_in(dimension, pos.0, pos.1, pos.2)
                && state != air
            {
                moved.push((redstone::offset_pos(pos, move_index, 1), state));
            }
        }
        for &pos in &plan.to_push {
            let dst = redstone::offset_pos(pos, move_index, 1);
            if !moved.iter().any(|(d, _)| *d == pos) && pos != piston_pos {
                self.set_block_with_update(dimension, pos.0, pos.1, pos.2, air, out);
            }
            let _ = dst;
        }
        for (dst, state) in moved {
            self.set_block_with_update(dimension, dst.0, dst.1, dst.2, state, out);
        }
    }

    /// 26.4.1 `NoteBlock.neighborChanged` / `playNote` / `triggerEvent`：
    /// 上升沿发声（`block.note_block.<instrument>`，RECORDS 音源，音量 3.0，
    /// 可调音乐器音高 `2^((note-12)/12)`）并同步 `powered` 属性；
    /// 同时下发 `levelEvent 1005` 音符事件帧（兼容审计口径）。
    fn note_block_step(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        name: &str,
        props: &std::collections::HashMap<&str, &str>,
        out: &mut HashMap<String, ReplyFrames>,
    ) -> Option<u32> {
        let active = self.has_neighbor_signal(dimension, x, y, z);
        let powered = props.get("powered") == Some(&"true");
        if active && !powered {
            let instrument = props.get("instrument").copied().unwrap_or("harp");
            let note = props
                .get("note")
                .and_then(|v| v.parse::<u8>().ok())
                .unwrap_or(0);
            let sound = redstone::note_block_sound_name(instrument);
            let pitch = redstone::note_block_pitch(instrument, note);
            let seed = i64::from(x) * 31 + i64::from(y) * 17 + i64::from(z);
            let frames = out.entry(dimension.to_string()).or_default();
            frames.push(crate::sound::sound_frame(
                &sound,
                2,
                (f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5),
                3.0,
                pitch,
                seed,
            ));
            frames.push((
                crate::codec::PACKET_LEVEL_EVENT,
                crate::codec::level_event_payload(1005, (x, y, z), i32::from(note), false),
            ));
        }
        if active == powered {
            None
        } else {
            redstone::set_bool_prop(self.registry, name, "powered", active)
        }
    }

    /// 26.4.1 `DispenserBlock.tick` → `dispenseFrom` / `DispenseBehavior.dispense`：
    /// 4 tick 触发刻复位 `triggered`，按 `DispenseBehaviorIds` 核心条目执行弹射/灌桶/点火/掉落。
    fn dispenser_tick(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        out: &mut HashMap<String, ReplyFrames>,
    ) {
        let Some(state) = self.get_block_in(dimension, x, y, z) else {
            return;
        };
        let Some(name) = self.registry.block_state_name(state) else {
            return;
        };
        let (base, props) = redstone::parse_state_name(name);
        let is_dropper = base == "minecraft:dropper";
        if base != "minecraft:dispenser" && !is_dropper {
            return;
        }
        if let Some(next) = redstone::set_bool_prop(self.registry, name, "triggered", false)
            && next != state
            && self.set_block_with_update(dimension, x, y, z, next, out)
        {
            self.enqueue_redstone(dimension, x, y, z);
        }
        let Some(mut entity) = self.block_entity(dimension, x, y, z) else {
            out.entry(dimension.to_string()).or_default().push((
                crate::codec::PACKET_LEVEL_EVENT,
                crate::codec::level_event_payload(
                    redstone::EVENT_DISPENSER_FAIL,
                    (x, y, z),
                    0,
                    false,
                ),
            ));
            return;
        };
        let mut items = entity.items(self.registry);
        let Some(slot) = items.iter().position(|stack| !stack.is_empty()) else {
            out.entry(dimension.to_string()).or_default().push((
                crate::codec::PACKET_LEVEL_EVENT,
                crate::codec::level_event_payload(
                    redstone::EVENT_DISPENSER_FAIL,
                    (x, y, z),
                    0,
                    false,
                ),
            ));
            return;
        };
        let item_name = self
            .registry
            .item(items[slot].item)
            .map(|info| info.name)
            .unwrap_or("")
            .to_string();
        let behavior = redstone::dispense_behavior_for_item(&item_name, is_dropper);
        let facing = props.get("facing").copied().unwrap_or("north");
        let (dx, dy, dz) = redstone::facing_offset(facing);
        let front = (x + dx, y + dy, z + dz);
        let spawn_pos = (
            f64::from(x) + 0.5 + f64::from(dx) * 0.7,
            f64::from(y) + 0.5 + f64::from(dy) * 0.7,
            f64::from(z) + 0.5 + f64::from(dz) * 0.7,
        );
        let yaw = match facing {
            "north" => 180.0_f32,
            "south" => 0.0,
            "west" => 90.0,
            "east" => 270.0,
            _ => 0.0,
        };
        let pitch = match facing {
            "up" => -90.0_f32,
            "down" => 90.0,
            _ => 0.0,
        };
        let air = u32::from(AIR_STATE_ID);
        let mut success = false;
        match behavior {
            redstone::DispenseBehavior::ShootProjectile | redstone::DispenseBehavior::FireworkRocket => {
                let firework = behavior == redstone::DispenseBehavior::FireworkRocket;
                let power = if firework { 0.5_f64 } else { 1.1_f64 };
                if firework {
                    // `firework_rocket.json`：power=0.5、sound=entity.firework_rocket.shoot
                    let id = self.projectiles.allocate_id();
                    let mut bytes = [0_u8; 16];
                    bytes[..4].copy_from_slice(&id.to_be_bytes());
                    bytes[4..8].copy_from_slice(&0x5A1B_3C4D_u32.to_be_bytes());
                    bytes[15] = 0x03;
                    let frames = out.entry(dimension.to_string()).or_default();
                    frames.push((
                        crate::codec::PACKET_ADD_ENTITY,
                        crate::codec::add_entity_payload(
                            id,
                            &bytes,
                            54,
                            spawn_pos.0,
                            spawn_pos.1,
                            spawn_pos.2,
                            (f64::from(dx) * power) as f32,
                            yaw,
                            pitch,
                        ),
                    ));
                    frames.push(crate::sound::sound_frame(
                        "minecraft:entity.firework_rocket.shoot",
                        crate::sound::SOURCE_BLOCK,
                        spawn_pos,
                        1.0,
                        1.2,
                        i64::from(x) * 31 + i64::from(z),
                    ));
                    success = true;
                } else {
                    let frames = self.launch_projectile(
                        &Uuid::nil(),
                        dimension,
                        &item_name,
                        spawn_pos.0,
                        spawn_pos.1,
                        spawn_pos.2,
                        yaw,
                        pitch,
                    );
                    if !frames.is_empty() {
                        out.entry(dimension.to_string()).or_default().extend(frames);
                        success = true;
                    }
                }
            }
            redstone::DispenseBehavior::EmptyBucket => {
                let fluid = if item_name == "minecraft:lava_bucket" {
                    "minecraft:lava[level=0]"
                } else if item_name == "minecraft:water_bucket" {
                    "minecraft:water[level=0]"
                } else {
                    ""
                };
                if !fluid.is_empty()
                    && self.state_name_at(dimension, front.0, front.1, front.2).is_some_and(
                        |front_name| {
                            matches!(
                                redstone::parse_state_name(&front_name).0,
                                "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
                            )
                        },
                    )
                    && let Some(fluid_id) = self.registry.block_state_id(fluid)
                {
                    self.set_block_with_update(dimension, front.0, front.1, front.2, fluid_id, out);
                    if let Some(bucket_id) = self.registry.item_id("minecraft:bucket") {
                        items[slot].item = bucket_id;
                        items[slot].count = 1;
                        items[slot].name = "minecraft:bucket".to_string();
                    }
                    success = true;
                }
            }
            redstone::DispenseBehavior::FillBucket => {
                let front_name =
                    self.state_name_at(dimension, front.0, front.1, front.2).unwrap_or_default();
                let bucket_item = match redstone::parse_state_name(&front_name).0 {
                    "minecraft:water" => Some("minecraft:water_bucket"),
                    "minecraft:lava" => Some("minecraft:lava_bucket"),
                    _ => None,
                };
                if let Some(bucket_item) = bucket_item
                    && let Some(bucket_id) = self.registry.item_id(bucket_item)
                {
                    self.set_block_with_update(dimension, front.0, front.1, front.2, air, out);
                    items[slot].item = bucket_id;
                    items[slot].count = 1;
                    items[slot].name = bucket_item.to_string();
                    success = true;
                }
            }
            redstone::DispenseBehavior::Ignite => {
                let front_name =
                    self.state_name_at(dimension, front.0, front.1, front.2).unwrap_or_default();
                if matches!(
                    redstone::parse_state_name(&front_name).0,
                    "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
                ) && let Some(fire_id) = self.registry.block_state_id(
                    "minecraft:fire[age=0,east=true,north=true,south=true,up=true,west=true]",
                )
                {
                    self.set_block_with_update(dimension, front.0, front.1, front.2, fire_id, out);
                    items[slot].count -= 1;
                    if items[slot].count <= 0 {
                        items[slot] = ItemStack::empty();
                    }
                    success = true;
                }
            }
            redstone::DispenseBehavior::DropItem
            | redstone::DispenseBehavior::SpawnTnt
            | redstone::DispenseBehavior::SpawnEgg
            | redstone::DispenseBehavior::Shears => {
                // 26.4.1 `DropItemDispenseBehavior`；TNT/刷怪蛋/剪刀的完整行为仍需
                // 对应实体/世界钩子（此处如实降级为物品掉落）。
                let mut stack = items[slot].clone();
                stack.count = 1;
                items[slot].count -= 1;
                if items[slot].count <= 0 {
                    items[slot] = ItemStack::empty();
                }
                let entity_id = self.dropped_items.allocate_id();
                let drop = drops::DroppedItem {
                    entity_id,
                    uuid: DropStore::stable_uuid(entity_id),
                    dimension: dimension.to_string(),
                    stack,
                    x: spawn_pos.0,
                    y: spawn_pos.1,
                    z: spawn_pos.2,
                    age_ticks: 0,
                    on_ground: false,
                    motion: (f64::from(dx) * 0.12, f64::from(dy) * 0.12 + 0.05, f64::from(dz) * 0.12),
                };
                let frames = drop.spawn_frames();
                self.dropped_items.insert(drop);
                out.entry(dimension.to_string()).or_default().extend(frames);
                success = true;
            }
        }
        if success {
            entity.set_items(&items, self.registry);
            let entity_frames = self.set_block_entity(dimension, entity);
            let frames = out.entry(dimension.to_string()).or_default();
            frames.extend(entity_frames);
            frames.push((
                crate::codec::PACKET_LEVEL_EVENT,
                crate::codec::level_event_payload(
                    redstone::EVENT_DISPENSER_DISPENSE,
                    (x, y, z),
                    0,
                    false,
                ),
            ));
        } else {
            out.entry(dimension.to_string()).or_default().push((
                crate::codec::PACKET_LEVEL_EVENT,
                crate::codec::level_event_payload(
                    redstone::EVENT_DISPENSER_FAIL,
                    (x, y, z),
                    0,
                    false,
                ),
            ));
        }
    }

    /// 26.4.1 `RepeaterBlock.isLocked` → `DiodeBlock.getAlternateSignal` →
    /// `SignalGetter.getControlInputSignal(pos, sideDir, true)`：
    /// 仅左右侧的输出指向本中继器的二极管（`DiodeBlock`，直接强供）可锁定。
    /// `updateShape` 在侧向邻格状态变化时立即刷新 LOCKED（B14）。
    fn repeater_side_locked(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        facing: &str,
    ) -> bool {
        let (dx, _, dz) = redstone::facing_offset(facing);
        let side_dir = |sx: i32, sz: i32| -> &'static str {
            match (sx - x, sz - z) {
                (1, 0) => "east",
                (-1, 0) => "west",
                (0, 1) => "south",
                _ => "north",
            }
        };
        [(x - dz, y, z + dx), (x + dz, y, z - dx)]
            .into_iter()
            .any(|(sx, sy, sz)| {
                let expected_dir = side_dir(sx, sz);
                self.state_name_at(dimension, sx, sy, sz)
                    .is_some_and(|side_name| {
                        let (side_base, side_props) = redstone::parse_state_name(&side_name);
                        (redstone::is_repeater(side_base) || redstone::is_comparator(side_base))
                            && side_props.get("facing") == Some(&expected_dir)
                            && side_props.get("powered") == Some(&"true")
                    })
            })
    }

    /// 26.4.1 `RepeaterBlock.updateShape`（89–135）：侧向邻格变化后即时重算相邻中继器
    /// 的 `locked` 属性并广播 `block_update`，不等到下一次红石队列轮到（B14）。
    pub(super) fn refresh_repeater_locks_around(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        out: &mut ReplyFrames,
    ) {
        for (dx, dy, dz) in redstone::NEIGHBORS {
            let (nx, ny, nz) = (x + dx, y + dy, z + dz);
            let Some(state) = self.get_block_in(dimension, nx, ny, nz) else {
                continue;
            };
            let Some(name) = self.registry.block_state_name(state) else {
                continue;
            };
            let (base, props) = redstone::parse_state_name(name);
            if !redstone::is_repeater(base) {
                continue;
            }
            let facing = props.get("facing").copied().unwrap_or("north");
            let locked = self.repeater_side_locked(dimension, nx, ny, nz, facing);
            if (props.get("locked") == Some(&"true")) == locked {
                continue;
            }
            if let Some(next) = redstone::set_bool_prop(self.registry, name, "locked", locked)
                && next != state
                && self.set_block_in(dimension, nx, ny, nz, next).is_some()
            {
                out.push((PACKET_BLOCK_UPDATE, block_update_payload((nx, ny, nz), next)));
                self.enqueue_redstone(dimension, nx, ny, nz);
            }
        }
    }

    /// 处理红石队列；每 tick 至多 `max_updates` 个位置，去重且无界循环不可能发生。
    fn step_redstone_queue(
        &self,
        max_updates: usize,
        out: &mut HashMap<String, ReplyFrames>,
    ) -> usize {
        let mut processed = 0_usize;
        loop {
            let pos = {
                let mut queue = self
                    .redstone_queue
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                queue.pop()
            };
            let Some((queue_dimension, x, y, z)) = pos else {
                break;
            };
            if processed >= max_updates {
                self.redstone_queue
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .enqueue(&queue_dimension, (x, y, z));
                break;
            }
            processed += 1;
            let dimension = queue_dimension;
            let Some(state) = self.get_block_in(&dimension, x, y, z) else {
                continue;
            };
            let Some(name) = self.registry.block_state_name(state) else {
                continue;
            };
            let (base, props) = redstone::parse_state_name(name);
            let next_state = if redstone::is_redstone_wire(base) {
                // 同时重算 power 与 east/north/south/west 连接属性：
                // 26.4.1 客户端依赖四向属性渲染红石粉连线，只改 power 会显示为孤立红点。
                let target = self.wire_target_power(&dimension, x, y, z);
                redstone::wire_state_from_getter(self.registry, name, target, x, y, z, |nx, ny, nz| {
                    self.state_name_at(&dimension, nx, ny, nz)
                })
            } else if redstone::is_redstone_torch(base) {
                // 26.4.1 `RedstoneTorchBlock.neighborChanged`（186–210）：
                // 状态与 `hasNeighborSignal` 不一致时仅 `scheduleTick(pos, this, 2)`，
                // 2 游戏刻后在 `tick` 中按信号重算并处理 60 tick / 8 次烧毁。
                let powered = self.torch_has_neighbor_signal(&dimension, x, y, z, base, &props);
                if (props.get("lit") == Some(&"true")) == powered {
                    let due = self.world_tick.load(Ordering::Relaxed).max(1)
                        + redstone::TORCH_TOGGLE_DELAY_TICKS;
                    schedule_redstone_event(
                        &dimension,
                        x,
                        y,
                        z,
                        due,
                        ScheduledRedstoneEvent::TorchTick,
                    );
                }
                None
            } else if redstone::is_repeater(base) {
                let facing = props.get("facing").copied().unwrap_or("north");
                let side_locked = self.repeater_side_locked(&dimension, x, y, z, facing);
                let current_locked = props.get("locked") == Some(&"true");
                if current_locked != side_locked {
                    redstone::set_bool_prop(self.registry, name, "locked", side_locked)
                } else if side_locked {
                    None
                } else {
                    let want = self.diode_rear_input(&dimension, x, y, z, facing, false) > 0;
                    let current = props.get("powered") == Some(&"true");
                    if current != want {
                        // 26.4.1 `RepeaterBlock.getDelay` = `DELAY * 2` 游戏刻。
                        let delay = redstone::repeater_delay_game_ticks(&props);
                        self.schedule_repeater(
                            &dimension,
                            x,
                            y,
                            z,
                            self.world_tick.load(Ordering::Relaxed).max(1) + delay,
                            want,
                        );
                    }
                    None
                }
            } else if base == "minecraft:observer" {
                // 26.4.1 `ObserverBlock.updateShape`（113–159）/ `startSignal`（143–159）：
                // 仅当侦测面（FACING 侧）邻格状态确实变化、且观察者未通电时调度 2 tick 计划刻。
                let facing = props.get("facing").copied().unwrap_or("north");
                let (dx, dy, dz) = redstone::facing_offset(facing);
                let input = self
                    .state_name_at(&dimension, x + dx, y + dy, z + dz)
                    .unwrap_or_else(|| "minecraft:air".to_string());
                let key = (
                    self as *const PlayWorld as usize,
                    dimension.to_string(),
                    x,
                    y,
                    z,
                );
                let changed = observer_input_cache()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(key, input.clone())
                    .is_some_and(|prev| prev != input);
                if changed && props.get("powered") != Some(&"true") {
                    let due = self.world_tick.load(Ordering::Relaxed).max(1)
                        + redstone::OBSERVER_PULSE_TICKS;
                    schedule_redstone_event(
                        &dimension,
                        x,
                        y,
                        z,
                        due,
                        ScheduledRedstoneEvent::ObserverTick,
                    );
                }
                None
            } else if base == "minecraft:piston" || base == "minecraft:sticky_piston" {
                self.piston_step(&dimension, x, y, z, name, &props, out)
            } else if redstone::is_comparator(base) {
                // 26.4.1 `ComparatorBlock.checkTickOnNeighbor`（329–389）与
                // `ComparatorBlockEntity.outputSignal`（B8）：
                // 任意模拟输出强度变化（含 8→5、15→10）均延迟 2 游戏刻写入输出缓存。
                let target = self.comparator_target_output(&dimension, x, y, z, &props);
                let cached =
                    self.comparator_emitted_output(&dimension, x, y, z, props.get("powered") == Some(&"true"), &props);
                if target != cached || (target > 0) != (props.get("powered") == Some(&"true")) {
                    let due = self.world_tick.load(Ordering::Relaxed).max(1)
                        + redstone::COMPARATOR_DELAY_TICKS;
                    schedule_redstone_event(
                        &dimension,
                        x,
                        y,
                        z,
                        due,
                        ScheduledRedstoneEvent::ComparatorTick,
                    );
                }
                self.enqueue_redstone_neighbors(&dimension, x, y, z);
                None
            } else if base.ends_with("copper_bulb") {
                // 26.4.1 `CopperBulbBlock.checkAndFlip`（63–114）：仅上升沿翻转 LIT，
                // POWERED 跟随 hasNeighborSignal。
                let active = self.has_neighbor_signal(&dimension, x, y, z);
                let powered = props.get("powered") == Some(&"true");
                if active == powered {
                    None
                } else if active {
                    let lit = props.get("lit") == Some(&"true");
                    redstone::state_id_with_props(
                        self.registry,
                        name,
                        &[("powered", "true"), ("lit", if lit { "false" } else { "true" })],
                    )
                } else {
                    redstone::set_bool_prop(self.registry, name, "powered", false)
                }
            } else if base == "minecraft:hopper" {
                // 26.4.1 `HopperBlock.checkPoweredState`（223–251）：enabled = !hasNeighborSignal。
                let enabled = !self.has_neighbor_signal(&dimension, x, y, z);
                if (props.get("enabled") == Some(&"true")) == enabled {
                    None
                } else {
                    redstone::set_bool_prop(self.registry, name, "enabled", enabled)
                }
            } else if base == "minecraft:dispenser" || base == "minecraft:dropper" {
                // 26.4.1 `DispenserBlock.neighborChanged`（156–213）：
                // 自身或上方有邻居信号且未触发时，调度 4 tick 触发刻并置 triggered=true。
                let active = self.has_neighbor_signal(&dimension, x, y, z)
                    || self.has_neighbor_signal(&dimension, x, y + 1, z);
                let triggered = props.get("triggered") == Some(&"true");
                if active && !triggered {
                    schedule_redstone_event(
                        &dimension,
                        x,
                        y,
                        z,
                        self.world_tick.load(Ordering::Relaxed).max(1)
                            + redstone::DISPENSER_TRIGGER_TICKS,
                        ScheduledRedstoneEvent::DispenserDispense,
                    );
                    redstone::set_bool_prop(self.registry, name, "triggered", true)
                } else if !active && triggered {
                    redstone::set_bool_prop(self.registry, name, "triggered", false)
                } else {
                    None
                }
            } else if base == "minecraft:note_block" {
                self.note_block_step(&dimension, x, y, z, name, &props, out)
            } else if redstone::is_powered_consumer(base)
                || base.ends_with("_door")
                || base.ends_with("_trapdoor")
                || base.ends_with("_fence_gate")
            {
                let key = if props.contains_key("lit") {
                    "lit"
                } else if props.contains_key("powered") {
                    "powered"
                } else {
                    ""
                };
                if key.is_empty() {
                    None
                } else {
                    // 弱信号：红石粉以其功率直接驱动相邻机构，不再额外衰减（按连接方向）。
                    const DIRS: [(u8, i32, i32, i32); 6] = [
                        (0, 0, -1, 0),
                        (1, 0, 1, 0),
                        (2, 0, 0, -1),
                        (3, 0, 0, 1),
                        (4, -1, 0, 0),
                        (5, 1, 0, 0),
                    ];
                    let mut active = DIRS.iter().any(|&(dir, dx, dy, dz)| {
                        self.signal_toward_at(&dimension, x + dx, y + dy, z + dz, dir, true) > 0
                    });
                    // 26.4.1 `DoorBlock.neighborChanged`：同时检查另一半格位置邻居信号，
                    // 使信号源贴在任意半格旁都能驱动整扇门。
                    if base.ends_with("_door") {
                        let other_y = match props.get("half").copied() {
                            Some("lower") => y + 1,
                            Some("upper") => y - 1,
                            _ => y,
                        };
                        active = active
                            || DIRS.iter().any(|&(dir, dx, dy, dz)| {
                                self.signal_toward_at(
                                    &dimension,
                                    x + dx,
                                    other_y + dy,
                                    z + dz,
                                    dir,
                                    true,
                                ) > 0
                            });
                    }
                    let current = props.get(key) == Some(&"true");
                    if current == active {
                        None
                    } else {
                        let mut changes: Vec<(&str, &str)> = vec![(
                            key,
                            if active { "true" } else { "false" },
                        )];
                        if props.contains_key("open")
                            && (base.ends_with("_door")
                                || base.ends_with("_trapdoor")
                                || base.ends_with("_fence_gate"))
                        {
                            // 26.4.1 DoorBlock / TrapDoorBlock / FenceGateBlock.neighborChanged：
                            // `open` 与 `powered` 均直接跟随红石信号（断电时门关闭）。
                            changes.push(("open", if active { "true" } else { "false" }));
                        }
                        redstone::state_id_with_props(self.registry, name, &changes)
                    }
                }
            } else {
                None
            };
            // 26.4.1：方块更新会穿过红石导体继续传播（强充能状态变化驱动
            // 相邻机构，如拉杆→石块→火把）。导体无自身状态，用强充能快照
            // 检测变化后再入队邻域，避免无限乒乓。
            if redstone::is_redstone_conductor(base) {
                let now = self.direct_signal_into(&dimension, x, y, z, true);
                let key = (
                    self as *const PlayWorld as usize,
                    dimension.to_string(),
                    x,
                    y,
                    z,
                );
                let changed = strong_power_cache()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(key, now)
                    .map(|prev| prev != now)
                    .unwrap_or(true);
                if changed {
                    self.enqueue_redstone_neighbors(&dimension, x, y, z);
                }
            }
            if let Some(next_state) = next_state
                && next_state != state
                && self.set_block_in(&dimension, x, y, z, next_state).is_some()
            {
                let frames = out.entry(dimension.clone()).or_default();
                frames.push((
                    PACKET_BLOCK_UPDATE,
                    block_update_payload((x, y, z), next_state),
                ));
                if let Some(((cx, cy, cz), synced)) =
                    self.sync_door_companion(&dimension, x, y, z, next_state)
                {
                    frames.push((
                        PACKET_BLOCK_UPDATE,
                        block_update_payload((cx, cy, cz), synced),
                    ));
                }
                let is_door = base.ends_with("_door");
                let old_open = props.get("open").copied() == Some("true");
                let new_open = self
                    .registry
                    .block_state_name(next_state)
                    .is_some_and(|next_name| {
                        redstone::parse_state_name(next_name)
                            .1
                            .get("open")
                            .copied()
                            == Some("true")
                    });
                if is_door && old_open != new_open {
                    frames.push(crate::sound::sound_frame(
                        super::blocks::door_sound_event(base, new_open),
                        crate::sound::SOURCE_BLOCK,
                        (f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5),
                        1.0,
                        0.9,
                        i64::from(x) * 31 + i64::from(y) * 17 + i64::from(z),
                    ));
                }
                self.enqueue_redstone(&dimension, x, y, z);
            }
        }
        processed
    }

    /// 在拉杆/按钮/容器变化后同步推进有界红石收敛，并把结果广播给同维度玩家，
    /// 避免等待下一个 tick 才看到红石粉连线与功率变化。
    pub(super) fn propagate_redstone_now(&self) {
        if REDSTONE_PROPAGATING.with(|flag| flag.replace(true)) {
            return;
        }
        let mut out: HashMap<String, ReplyFrames> = HashMap::new();
        self.step_redstone_queue(
            self.redstone_budget
                .load(std::sync::atomic::Ordering::Relaxed),
            &mut out,
        );
        REDSTONE_PROPAGATING.with(|flag| flag.set(false));
        for (dimension, frames) in out {
            self.broadcast_except_in(&Uuid::nil(), Some(&dimension), &frames);
        }
    }

    /// 世界每 tick 推进基础红石信号传播：电源 → 红石粉衰减 → 受电方块，
    /// 结果经 `set_block_in` 落盘并广播 `block_update`。每 tick 上限 256 个方块，防震荡。
    pub fn tick_redstone_for(&self, actor: &Uuid, tick: u64) -> ReplyFrames {
        self.world_tick.store(tick, Ordering::Relaxed);
        let mut out: HashMap<String, ReplyFrames> = HashMap::new();
        let due: Vec<(String, i32, i32, i32)> = {
            let mut releases = self.button_releases.lock().unwrap_or_else(|e| e.into_inner());
            let mut due = Vec::new();
            let mut keep = Vec::with_capacity(releases.len());
            for entry in releases.drain(..) {
                if entry.0 <= tick {
                    due.push((entry.1, entry.2, entry.3, entry.4));
                } else {
                    keep.push(entry);
                }
            }
            *releases = keep;
            due
        };
        for (dimension, x, y, z) in due {
            if let Some(state) = self.get_block_in(&dimension, x, y, z)
                && let Some(name) = self.registry.block_state_name(state)
                && let Some(off) = redstone::set_bool_prop(self.registry, name, "powered", false)
                && off != state
                && self.set_block_in(&dimension, x, y, z, off).is_some()
            {
                out.entry(dimension.clone())
                    .or_default()
                    .push((PACKET_BLOCK_UPDATE, block_update_payload((x, y, z), off)));
                self.enqueue_redstone(&dimension, x, y, z);
            }
        }
        let due_repeaters: Vec<(String, i32, i32, i32, bool)> = {
            let mut schedule = self
                .repeater_schedule
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let mut due = Vec::new();
            let mut keep = Vec::with_capacity(schedule.len());
            for entry in schedule.drain(..) {
                if entry.0 <= tick {
                    due.push((entry.1, entry.2, entry.3, entry.4, entry.5));
                } else {
                    keep.push(entry);
                }
            }
            *schedule = keep;
            due
        };
        for (dimension, x, y, z, powered) in due_repeaters {
            if let Some(state) = self.get_block_in(&dimension, x, y, z)
                && let Some(name) = self.registry.block_state_name(state)
                && let (_, props) = redstone::parse_state_name(name)
                && props.get("locked") != Some(&"true")
                && let Some(next) = redstone::set_bool_prop(self.registry, name, "powered", powered)
                && next != state
                && self.set_block_in(&dimension, x, y, z, next).is_some()
            {
                out.entry(dimension.clone())
                    .or_default()
                    .push((PACKET_BLOCK_UPDATE, block_update_payload((x, y, z), next)));
                self.enqueue_redstone(&dimension, x, y, z);
            }
        }
        let due_events: Vec<(String, i32, i32, i32, ScheduledRedstoneEvent)> = {
            let mut events = scheduled_redstone_events()
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let mut due = Vec::new();
            let mut keep = Vec::with_capacity(events.len());
            for entry in events.drain(..) {
                if entry.0 <= tick {
                    due.push((entry.1, entry.2, entry.3, entry.4, entry.5));
                } else {
                    keep.push(entry);
                }
            }
            *events = keep;
            due
        };
        for (dimension, x, y, z, event) in due_events {
            // 方块行为 `on_scheduled_tick` 分发入口：空注册表时 AtomicBool 早退。
            if self.has_block_behaviors()
                && let Some(_guard) = super::interact::BehaviorDispatchGuard::enter()
                && let Some(state_id) = self.get_block_in(&dimension, x, y, z)
                && let Some(base) = super::interact::behavior_context(
                    self,
                    &dimension,
                    x,
                    y,
                    z,
                    state_id,
                    tick,
                    tick ^ ((x as u64) << 32) ^ ((z as u64) << 16),
                )
            {
                let payload = match event {
                    ScheduledRedstoneEvent::TorchTick => 1,
                    ScheduledRedstoneEvent::DispenserDispense => 2,
                    ScheduledRedstoneEvent::ObserverTick => 3,
                    ScheduledRedstoneEvent::ComparatorTick => 4,
                    ScheduledRedstoneEvent::TargetDecay => 5,
                };
                let frames = self.dispatch_scheduled_tick(&ScheduledTickEvent {
                    base,
                    priority: 0,
                    payload,
                });
                super::interact::broadcast_behavior_frames(self, &dimension, &frames);
            }
            match event {
                ScheduledRedstoneEvent::TorchTick => {
                    self.torch_block_tick(&dimension, x, y, z, tick, &mut out);
                }
                ScheduledRedstoneEvent::DispenserDispense => {
                    self.dispenser_tick(&dimension, x, y, z, &mut out);
                }
                ScheduledRedstoneEvent::ObserverTick => {
                    self.observer_tick(&dimension, x, y, z, tick, &mut out);
                }
                ScheduledRedstoneEvent::ComparatorTick => {
                    self.comparator_tick(&dimension, x, y, z, &mut out);
                }
                ScheduledRedstoneEvent::TargetDecay => {
                    self.target_decay_tick(&dimension, x, y, z, &mut out);
                }
            }
        }
        if REDSTONE_PROPAGATING.with(|flag| flag.replace(true)) {
            return Vec::new();
        }
        self.step_redstone_queue(
            self.redstone_budget
                .load(std::sync::atomic::Ordering::Relaxed),
            &mut out,
        );
        REDSTONE_PROPAGATING.with(|flag| flag.set(false));
        if out.is_empty() {
            return Vec::new();
        }
        let mut delivered = ReplyFrames::new();
        for (dimension, frames) in out {
            self.deliver_frames_in_dimension(actor, &dimension, &frames, &mut delivered);
        }
        delivered
    }

    /// 世界每 tick 推进已注册行为槽的受管实体（`CoreSdk::flat_behaviors` 批量 AI）：
    /// 同一 tick 只推进一次；无行为注册（`flat.is_empty()`）时零开销跳过。
    /// 行为对位置的修改转为 `teleport_entity`，`Damage`/`RemoveEntity`/`alive=false`
    /// 使实体死亡并广播 `remove_entities`。
    pub fn tick_entity_behaviors_for(&self, actor: &Uuid, tick: u64) -> ReplyFrames {
        let flat = self.core.flat_behaviors();
        if flat.is_empty() {
            return Vec::new();
        }
        if self.last_entity_tick.swap(tick, Ordering::Relaxed) == tick {
            return Vec::new();
        }
        type Group = (Vec<String>, Vec<EntityState>);
        let mut grouped: HashMap<(String, RawId), Group> = HashMap::new();
        {
            let entities = self.entities.lock().unwrap_or_else(|e| e.into_inner());
            for record in entities.values() {
                let Some(type_id) = self.registry.entity_type_id(&record.entity_type) else {
                    continue;
                };
                let Ok(type_id) = u32::try_from(type_id) else {
                    continue;
                };
                let raw = RawId::new(type_id);
                let entry = grouped
                    .entry((record.dimension.clone(), raw))
                    .or_default();
                entry.0.push(record.key.clone());
                entry.1.push(EntityState {
                    entity_id: record.entity_id as u32 as u64,
                    type_raw_id: raw,
                    pos: [record.x, record.y, record.z],
                    yaw: record.yaw,
                    pitch: record.pitch,
                    alive: record.health > 0.0,
                });
            }
        }
        if grouped.is_empty() {
            return Vec::new();
        }
        let mut out = ReplyFrames::new();
        for ((dimension, raw_id), (keys, mut states)) in grouped {
            let mut commands = CommandBuffer::with_capacity(16);
            let mut ctx = BehaviorCtx::new(tick, &mut commands);
            if !flat.dispatch_tick(raw_id, &mut ctx, &mut states) {
                continue;
            }
            let mut damage: Vec<(u64, f32)> = Vec::new();
            let mut removals: Vec<u64> = Vec::new();
            commands.apply(|_, command| match command {
                CoreCommand::Damage {
                    entity_id, amount, ..
                } => damage.push((entity_id, amount)),
                CoreCommand::RemoveEntity { entity_id } => removals.push(entity_id),
                _ => {}
            });
            let mut frames = ReplyFrames::new();
            {
                let mut entities = self.entities.lock().unwrap_or_else(|e| e.into_inner());
                for (key, state) in keys.iter().zip(states.iter()) {
                    let Some(record) = entities.get_mut(key) else {
                        continue;
                    };
                    let entity_id = u64::from(record.entity_id as u32);
                    let mut dead = !state.alive || removals.contains(&entity_id);
                    let mut damaged = false;
                    if let Some((_, amount)) = damage.iter().find(|(id, _)| *id == entity_id) {
                        record.health = (record.health - amount.max(0.0)).max(0.0);
                        damaged = *amount > 0.0;
                        if record.health <= 0.0 {
                            dead = true;
                        }
                    }
                    if dead {
                        if let Some(removed) = entities.remove(key) {
                            frames.push((
                                PACKET_REMOVE_ENTITIES,
                                remove_entities_payload(&[removed.entity_id]),
                            ));
                        }
                        continue;
                    }
                    if damaged {
                        frames.push((
                            PACKET_SET_ENTITY_DATA,
                            entity_health_payload(record.entity_id, record.health),
                        ));
                    }
                    if record.x != state.pos[0]
                        || record.y != state.pos[1]
                        || record.z != state.pos[2]
                        || record.yaw != state.yaw
                        || record.pitch != state.pitch
                    {
                        record.x = state.pos[0];
                        record.y = state.pos[1];
                        record.z = state.pos[2];
                        record.yaw = state.yaw;
                        record.pitch = state.pitch;
                        frames.push((
                            PACKET_TELEPORT_ENTITY,
                            teleport_entity_payload(
                                record.entity_id,
                                record.x,
                                record.y,
                                record.z,
                                record.yaw,
                                record.pitch,
                                true,
                            ),
                        ));
                    }
                }
            }
            self.deliver_frames_in_dimension(actor, &dimension, &frames, &mut out);
        }
        out
    }

}
