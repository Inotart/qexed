//! 26.4.1 基础红石信号传播（电源 → 红石粉 → 受电方块）。
//!
//! 覆盖拉杆、按钮、压力板、红石火把、红石块、中继器/比较器（作为电源）、
//! `redstone_wire[east|north|south|west=none|side|up,power=0..15]` 连接属性与衰减传播，
//! 以及带 `powered`/`lit` 属性的受电方块（红石灯、铁门、木门、活板门、栅栏门等）。
//! 简化边界：仅考虑 6 邻域与相邻一格的爬坡连接、不含对角线与垂直线形连接、
//! 不含活塞推拉；红石火把 2 tick 延迟/60 tick 8 次烧毁与中继器档位×2 游戏刻
//! 已按 26.4.1 字节码对齐；每 tick 最多迭代若干轮并去重，保证不会因环路震荡卡死。

use std::collections::{HashMap, HashSet, VecDeque};

use crate::registry::Registry;

/// 单 tick 红石队列处理上限（工程上界，非原版 `CollectingNeighborUpdater` 语义）。
pub const MAX_REDSTONE_UPDATES_PER_TICK: usize = 256;
/// 红石更新队列硬容量上限，防止异常回路无限堆积导致连接超时。
/// （放置热路径每个方块入队自身+6 邻域，批量重建时需要更大余量。）
pub const MAX_REDSTONE_QUEUE_LEN: usize = 16384;
/// Wiki "Redstone comparator"：比较器后沿/侧沿信号传播固定延迟 2 game tick。
pub const COMPARATOR_DELAY_TICKS: u64 = 2;
/// 26.4.1 `RepeaterBlock.getDelay` = `DELAY * 2`（1 档 = 2 游戏刻）。
pub const REPEATER_TICKS_PER_DELAY: u64 = 2;
/// 26.4.1 `RedstoneTorchBlock.TOGGLE_DELAY` = 2 游戏刻。
pub const TORCH_TOGGLE_DELAY_TICKS: u64 = 2;
/// 26.4.1 `RedstoneTorchBlock.RECENT_TOGGLE_TIMER` = 60 游戏刻。
pub const TORCH_RECENT_TOGGLE_WINDOW_TICKS: u64 = 60;
/// 26.4.1 `RedstoneTorchBlock.MAX_RECENT_TOGGLES` = 8 次熄灭烧毁。
pub const TORCH_MAX_RECENT_TOGGLES: usize = 8;
/// 26.4.1 `RedstoneTorchBlock.RESTART_DELAY` = 160 游戏刻。
pub const TORCH_RESTART_DELAY_TICKS: u64 = 160;
/// 26.4.1 `DispenserBlock.TRIGGER_DURATION` = 4 游戏刻。
pub const DISPENSER_TRIGGER_TICKS: u64 = 4;

/// 6 邻域偏移。
pub const NEIGHBORS: [(i32, i32, i32); 6] = [
    (1, 0, 0),
    (-1, 0, 0),
    (0, 1, 0),
    (0, -1, 0),
    (0, 0, 1),
    (0, 0, -1),
];

/// 拆分为 `(基础名, 属性键值)`。
pub fn parse_state_name(name: &str) -> (&str, HashMap<&str, &str>) {
    let Some((base, props)) = name.split_once('[') else {
        return (name, HashMap::new());
    };
    let props = props.trim_end_matches(']');
    let mut out = HashMap::new();
    for part in props.split(',') {
        if let Some((key, value)) = part.split_once('=') {
            out.insert(key.trim(), value.trim());
        }
    }
    (base, out)
}

/// 修改方块状态的若干属性并查询新状态 ID（属性必须存在于原状态名中）。
pub fn state_id_with_props(
    registry: &Registry,
    name: &str,
    changes: &[(&str, &str)],
) -> Option<u32> {
    let (base, props) = parse_state_name(name);
    let exists = changes.iter().all(|(key, _)| props.contains_key(*key));
    if !exists {
        return None;
    }
    rebuild_state_id(registry, base, props, changes)
}

/// 与 [`state_id_with_props`] 相同，但允许插入原状态名中缺失的属性键
/// （例如从无属性基名 `minecraft:redstone_wire` 构造完整 26.4.1 状态）。
pub fn state_id_with_props_or_insert(
    registry: &Registry,
    name: &str,
    changes: &[(&str, &str)],
) -> Option<u32> {
    let (base, props) = parse_state_name(name);
    rebuild_state_id(registry, base, props, changes)
}

fn rebuild_state_id(
    registry: &Registry,
    base: &str,
    props: HashMap<&str, &str>,
    changes: &[(&str, &str)],
) -> Option<u32> {
    let mut map: HashMap<String, String> = props
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    for &(key, value) in changes {
        map.insert(key.to_string(), value.to_string());
    }
    let mut keys: Vec<(&str, &str)> = map
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    keys.sort_unstable_by_key(|(k, _)| *k);
    let mut rebuilt = String::from(base);
    if !keys.is_empty() {
        rebuilt.push('[');
        for (i, (key, value)) in keys.iter().enumerate() {
            if i > 0 {
                rebuilt.push(',');
            }
            rebuilt.push_str(key);
            rebuilt.push('=');
            rebuilt.push_str(value);
        }
        rebuilt.push(']');
    }
    registry.block_state_id(&rebuilt)
}

/// 属性布尔翻转（`powered` / `lit` / `open` 等）。
pub fn toggle_bool_prop(registry: &Registry, name: &str, key: &str) -> Option<u32> {
    let (_, props) = parse_state_name(name);
    let current = props.get(key).copied()?;
    let next = if current == "true" { "false" } else { "true" };
    state_id_with_props(registry, name, &[(key, next)])
}

/// 设置布尔属性。
pub fn set_bool_prop(registry: &Registry, name: &str, key: &str, value: bool) -> Option<u32> {
    state_id_with_props(registry, name, &[(key, if value { "true" } else { "false" })])
}

pub fn is_redstone_wire(base: &str) -> bool {
    base == "minecraft:redstone_wire"
}

pub fn is_redstone_torch(base: &str) -> bool {
    base == "minecraft:redstone_torch" || base == "minecraft:redstone_wall_torch"
}

pub fn is_repeater(base: &str) -> bool {
    base == "minecraft:repeater"
}

pub fn is_comparator(base: &str) -> bool {
    base == "minecraft:comparator"
}

/// 26.4.1 `redstone_wire` 四向连接属性取值。
pub const WIRE_CONNECTION_NONE: &str = "none";
pub const WIRE_CONNECTION_SIDE: &str = "side";
pub const WIRE_CONNECTION_UP: &str = "up";

/// 水平朝向向量（与 26.4.1 方块状态 `facing=north|south|east|west` 一致）。
/// 中继器/比较器的 `facing` 指向输出方向，因此输入来自 `facing_offset` 的反方向。
pub fn facing_offset(facing: &str) -> (i32, i32, i32) {
    match facing {
        "north" => (0, 0, -1),
        "south" => (0, 0, 1),
        "east" => (1, 0, 0),
        "west" => (-1, 0, 0),
        _ => (0, 0, -1),
    }
}

/// 玩家 yaw → 水平方块朝向（26.4.1 `Direction.fromYRot`：0=south(+Z)、90=west(-X)、180=north(-Z)、270=east(+X)）。
pub fn horizontal_facing_from_yaw(yaw: f32) -> &'static str {
    let deg = yaw.rem_euclid(360.0);
    if deg < 45.0 || deg >= 315.0 {
        "south"
    } else if deg < 135.0 {
        "west"
    } else if deg < 225.0 {
        "north"
    } else {
        "east"
    }
}

pub fn opposite_horizontal_facing(facing: &str) -> &'static str {
    match facing {
        "north" => "south",
        "south" => "north",
        "east" => "west",
        "west" => "east",
        _ => "north",
    }
}

/// 按玩家朝向修正可旋转红石方块放置状态（中继器/比较器/观察器等取视线方向，
/// 壁挂火把/拉杆取视线反方向）。不涉及旋转时返回 `None`。
pub fn placement_state_for_yaw(registry: &Registry, name: &str, yaw: f32) -> Option<u32> {
    let (base, props) = parse_state_name(name);
    if !props.contains_key("facing") {
        return None;
    }
    let look = horizontal_facing_from_yaw(yaw);
    let facing = match base {
        "minecraft:lever"
        | "minecraft:redstone_wall_torch"
        | "minecraft:wall_torch"
        | "minecraft:wall_sign"
        | "minecraft:redstone_wall_sign" => opposite_horizontal_facing(look),
        "minecraft:repeater"
        | "minecraft:comparator"
        | "minecraft:observer"
        | "minecraft:dispenser"
        | "minecraft:dropper"
        | "minecraft:piston"
        | "minecraft:sticky_piston" => look,
        _ => return None,
    };
    state_id_with_props(registry, name, &[("facing", facing)])
}

/// 中继器档位（1..4，对应 `RepeaterBlock.DELAY` 属性）。
pub fn repeater_delay(props: &HashMap<&str, &str>) -> u32 {
    props
        .get("delay")
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(1)
        .clamp(1, 4)
}

/// 26.4.1 `RepeaterBlock.getDelay` = `DELAY * 2` 游戏刻。
pub fn repeater_delay_game_ticks(props: &HashMap<&str, &str>) -> u64 {
    u64::from(repeater_delay(props)) * REPEATER_TICKS_PER_DELAY
}

/// 右键切换中继器延迟：1 → 2 → 3 → 4 → 1。
pub fn next_repeater_delay(current: u32) -> u32 {
    let current = current.clamp(1, 4);
    if current >= 4 { 1 } else { current + 1 }
}

/// 返回中继器延迟 +1 后的 26.4.1 方块状态 ID；非中继器返回 `None`。
pub fn next_repeater_delay_state(registry: &Registry, name: &str) -> Option<u32> {
    let (base, props) = parse_state_name(name);
    if !is_repeater(base) || !props.contains_key("delay") {
        return None;
    }
    let next = next_repeater_delay(repeater_delay(&props)).to_string();
    state_id_with_props(registry, name, &[("delay", &next)])
}

/// 原版 `BlockState.isRedstoneConductor` 的近似：26.4.1 默认谓词为 `isCollisionShapeFullBlock`
/// （`BlockBehaviour$Properties` invokedynamic #5），即完整碰撞立方体均可传导强红石信号；
/// **玻璃 / 着色玻璃 / 观察者 / 靶子**均使用该默认谓词（Blocks 字节码 `4100-4119`、
/// `27997-28016`、`20519-20524`、`25817-25843`），是红石导体；
/// 非完整方块（空气/流体、台阶、楼梯、墙、栅栏、门、按钮、压力板、漏斗、箱子、
/// 耕地 `FarmLandBlock`、堆肥桶、讲台、钟、蛋糕、红石粉等）不导电。
pub fn is_redstone_conductor(base: &str) -> bool {
    let short = base.strip_prefix("minecraft:").unwrap_or(base);
    !matches!(
        short,
        "air"
            | "cave_air"
            | "void_air"
            | "water"
            | "lava"
            | "bubble_column"
            | "fire"
            | "soul_fire"
            | "redstone_wire"
            | "lever"
            | "repeater"
            | "comparator"
            | "daylight_detector"
            | "hopper"
            | "chest"
            | "trapped_chest"
            | "ender_chest"
            | "brewing_stand"
            | "cauldron"
            | "water_cauldron"
            | "lava_cauldron"
            | "powder_snow_cauldron"
            | "beacon"
            | "anvil"
            | "chipped_anvil"
            | "damaged_anvil"
            | "grindstone"
            | "chain"
            | "snow"
            | "end_rod"
            | "lightning_rod"
            | "bamboo"
            | "cactus"
            | "scaffolding"
            | "farmland"
            | "composter"
            | "lectern"
            | "bell"
            | "cake"
    ) && !short.ends_with("_slab")
        && !short.ends_with("_stairs")
        && !short.ends_with("_wall")
        && !short.ends_with("_fence")
        && !short.ends_with("_fence_gate")
        && !short.ends_with("_door")
        && !short.ends_with("_trapdoor")
        && !short.ends_with("_button")
        && !short.ends_with("_pressure_plate")
        && !short.ends_with("_sign")
        && !short.ends_with("_hanging_sign")
        && !short.ends_with("_banner")
        && !short.ends_with("_bed")
        && !short.ends_with("_candle")
        && !short.ends_with("_carpet")
        && !short.ends_with("_rail")
        && !short.ends_with("_torch")
        && !short.ends_with("_pane")
        && !short.ends_with("_bars")
        && !short.ends_with("_skull")
        && !short.ends_with("_head")
        && !short.ends_with("_coral")
        && !short.ends_with("_vine")
        && !short.ends_with("_roots")
        && !short.ends_with("_sapling")
        && !short.ends_with("_flower")
        && !short.ends_with("_grass")
        && !short.ends_with("_fern")
        && !short.ends_with("_mushroom")
        && !short.ends_with("_cluster")
        && !short.ends_with("_dripstone")
}

/// Wiki "Trapped Chest" / "Redstone comparator"：可通过比较器测量填充度的容器方块。
pub fn is_comparator_readable_container(base: &str) -> bool {
    matches!(
        base,
        "minecraft:chest"
            | "minecraft:trapped_chest"
            | "minecraft:ender_chest"
            | "minecraft:barrel"
            | "minecraft:shulker_box"
            | "minecraft:hopper"
            | "minecraft:dispenser"
            | "minecraft:dropper"
            | "minecraft:furnace"
            | "minecraft:blast_furnace"
            | "minecraft:smoker"
            | "minecraft:brewing_stand"
            | "minecraft:crafter"
    ) || base.starts_with("minecraft:shulker_box_")
        || base.starts_with("minecraft:colored_shulker_box_")
}

/// 26.4.1 物品最大堆叠数（原版栈尺寸，用于比较器容器填充度计算）。
pub fn max_stack_size_for_item(item_name: &str) -> u32 {
    let short = item_name.strip_prefix("minecraft:").unwrap_or(item_name);
    // 非可堆叠物品（单格视为 1/64 满栈等价，即贡献 64 FSE）。
    if short.ends_with("_minecart")
        || short == "minecart"
        || short == "chest_minecart"
        || short == "hopper_minecart"
        || short == "furnace_minecart"
        || short == "tnt_minecart"
        || short.ends_with("_boat")
        || short == "boat"
        || short == "saddle"
        || short == "elytra"
        || short == "shield"
        || short == "totem_of_undying"
        || short == "trident"
        || short == "flint_and_steel"
        || short.ends_with("_bucket")
        || short == "bucket"
        || short == "clock"
        || short == "compass"
        || short == "spyglass"
        || short == "brush"
        || short == "goat_horn"
        || short.ends_with("_record")
        || short.ends_with("_armor_stand")
        || short.ends_with("_banner_pattern")
        || short.ends_with("_smithing_template")
    {
        return 1;
    }
    // 16 个/栈物品（末影珍珠、雪球、鸡蛋、 hitchhiking 等）。
    if matches!(
        short,
        "ender_pearl"
            | "snowball"
            | "egg"
            | "breeze_rod"
            | "wind_charge"
            | "firework_rocket"
            | "oak_sign"
            | "spruce_sign"
            | "birch_sign"
            | "jungle_sign"
            | "acacia_sign"
            | "dark_oak_sign"
            | "mangrove_sign"
            | "cherry_sign"
            | "pale_oak_sign"
            | "oak_hanging_sign"
            | "spruce_hanging_sign"
            | "birch_hanging_sign"
            | "jungle_hanging_sign"
            | "acacia_hanging_sign"
            | "dark_oak_hanging_sign"
            | "mangrove_hanging_sign"
            | "cherry_hanging_sign"
            | "pale_oak_hanging_sign"
            | "bamboo_sign"
            | "bamboo_hanging_sign"
            | "sculk_velocity_shrieker"
    ) {
        return 16;
    }
    64
}

/// Wiki "Redstone comparator § Calculating signal strength from items"：
/// `floor(1 + (Σ(slot.count / max_stack_size) / slots) * 14)`，空容器为 0，非空钳制在 1..=15。
pub fn container_analog_signal(slots: &[u32], max_stacks: &[u32]) -> u8 {
    if slots.is_empty() || slots.iter().all(|&count| count == 0) {
        return 0;
    }
    let slot_count = slots.len() as f64;
    let fullness: f64 = slots
        .iter()
        .zip(max_stacks.iter())
        .map(|(&count, &max_stack)| {
            f64::from(count) / f64::from(max_stack.max(1))
        })
        .sum();
    let signal = (1.0 + (fullness / slot_count) * 14.0).floor();
    signal.clamp(1.0, 15.0) as u8
}

/// Wiki "Redstone comparator"：比较/相减模式的输出信号强度（0..=15）。
pub fn comparator_output_signal(rear: u8, side_max: u8, mode: &str) -> u8 {
    if rear == 0 || side_max > rear {
        return 0;
    }
    if mode == "subtract" {
        rear - side_max
    } else {
        rear
    }
}

/// 红石粉连接属性 `side`/`up` 是否视为已连接（26.4.1 `RedstoneSide.isConnected`）。
fn wire_side_connected(props: &HashMap<&str, &str>, key: &str) -> bool {
    matches!(props.get(key).copied(), Some("side" | "up"))
}

/// 输入红石状态是否为“孤立点”（四向均未连接；用于 `getConnectionState` 的 isDot 早退）。
pub fn wire_is_dot(props: &HashMap<&str, &str>) -> bool {
    ["east", "north", "south", "west"]
        .iter()
        .all(|key| !wire_side_connected(props, key))
}

/// 26.4.1 `BlockBehaviour.isSignalSource`（`BlockState.isSignalSource()`）。
/// 用于 `shouldRedstoneWireConnectTo`、`SignalGetter.getControlInputSignal` 等方向化判定。
pub fn is_signal_source(base: &str) -> bool {
    match base {
        "minecraft:redstone_block"
        | "minecraft:redstone_torch"
        | "minecraft:redstone_wall_torch"
        | "minecraft:comparator"
        | "minecraft:repeater"
        | "minecraft:observer"
        | "minecraft:lever"
        | "minecraft:trapped_chest"
        | "minecraft:daylight_detector"
        | "minecraft:target"
        | "minecraft:detector_rail"
        | "minecraft:sculk_sensor"
        | "minecraft:calibrated_sculk_sensor"
        | "minecraft:jukebox"
        | "minecraft:lightning_rod"
        | "minecraft:lectern"
        | "minecraft:tripwire_hook" => true,
        _ => base.ends_with("_button") || base.ends_with("_pressure_plate"),
    }
}

/// 26.4.1 `BlockBehaviour.shouldRedstoneWireConnectTo`：
/// 默认 `isSignalSource() && direction != null`；中继器仅沿 facing 轴连接
/// （`RepeaterBlock.shouldRedstoneWireConnectTo`）；观察者仅正面连接
/// （`ObserverBlock.shouldRedstoneWireConnectTo`）。
/// `direction=None` 对应 `RedstoneWireBlock.shouldConnectTo(level, pos)` 的无方向版本，
/// 按字节码 994–1017 只有红石粉本身返回 `true`。
fn wire_connects_to_base_dir(
    base: &str,
    props: &HashMap<&str, &str>,
    dir: Option<&str>,
) -> bool {
    if is_redstone_wire(base) {
        return true;
    }
    let Some(dir) = dir else {
        return false;
    };
    match base {
        "minecraft:repeater" => {
            let facing = props.get("facing").copied().unwrap_or("north");
            let opposite = opposite_horizontal_facing(facing);
            dir == facing || dir == opposite
        }
        "minecraft:observer" => props.get("facing").copied() == Some(dir),
        _ => is_signal_source(base),
    }
}

fn wire_should_connect_to_dir(base: &str, props: &HashMap<&str, &str>, dir: &str) -> bool {
    wire_connects_to_base_dir(base, props, Some(dir))
}

/// 26.4.1 `RedstoneWireBlock.shouldConnectTo(level, pos)`（direction=null）：
/// 等价于 `BlockState.isSignalSource()`，用于爬坡邻格上方与下坡邻格下方的判定。
fn wire_is_signal_source(name: &str) -> bool {
    let (base, props) = parse_state_name(name);
    wire_connects_to_base_dir(base, &props, None)
}

fn wire_should_connect_to_name_dir(name: &str, dir: &str) -> bool {
    let (base, props) = parse_state_name(name);
    wire_should_connect_to_dir(base, &props, dir)
}

/// 26.4.1 `getConnectingSide`：邻格可承载红石粉（`isFaceSturdy(UP)`/漏斗/活板门），
/// 非完整方块但能提供支撑面时也视为可承接爬坡连接。
/// 26.4.1 `RedstoneWireBlock.canSurviveOn`：邻格顶面坚固（`isFaceSturdy(UP)`）或漏斗或活板门。
/// 顶/双层台阶与完整方块（含玻璃）的顶面为完整面；楼梯与底台阶的顶面不完整。
fn wire_support_survive(name: &str) -> bool {
    let (base, props) = parse_state_name(name);
    if base.ends_with("_trapdoor") {
        return true;
    }
    let short = base.strip_prefix("minecraft:").unwrap_or(base);
    crate::tools::is_full_cube_block(base)
        || base == "minecraft:hopper"
        || (short.ends_with("_slab") && matches!(props.get("type").copied(), Some("top" | "double")))
}

/// `BlockState.isFaceSturdy(level, pos, direction.getOpposite())`（SupportType.FULL）：
/// 仅完整碰撞方块的侧面为完整面（台阶/楼梯/漏斗侧面只有半高 → 不坚固）。
fn wire_face_sturdy_back(name: &str) -> bool {
    let (base, _) = parse_state_name(name);
    crate::tools::is_full_cube_block(base)
}

/// 单方向 `getConnectingSide` 计算（26.4.1 字节码逐分支对齐）。
fn wire_connect_side(
    dir: &str,
    neighbor: Option<&str>,
    neighbor_above: Option<&str>,
    neighbor_below: Option<&str>,
    can_climb: bool,
) -> &'static str {
    if can_climb
        && neighbor.is_some_and(wire_support_survive)
        && neighbor_above.is_some_and(wire_is_signal_source)
    {
        return if neighbor.is_some_and(wire_face_sturdy_back) {
            WIRE_CONNECTION_UP
        } else {
            WIRE_CONNECTION_SIDE
        };
    }
    if let Some(name) = neighbor {
        if wire_should_connect_to_name_dir(name, dir) {
            return WIRE_CONNECTION_SIDE;
        }
        let (base, _) = parse_state_name(name);
        if !is_redstone_conductor(base)
            && neighbor_below.is_some_and(wire_is_signal_source)
        {
            return WIRE_CONNECTION_SIDE;
        }
    }
    WIRE_CONNECTION_NONE
}

/// 红石粉是否与相邻方块建立视觉连接（对应原版 `RedstoneWireBlock.shouldConnectTo`，
/// 不含方向约束；带方向的判定见 [`wire_should_connect_to_dir`]）。
pub fn wire_connects_to(base: &str, props: &HashMap<&str, &str>) -> bool {
    wire_connects_to_base_dir(base, props, None)
}

/// 某一方向的红石粉连接值（对应 26.4.1 `RedStoneWireBlock.getConnectingSide`）：
/// `side`（邻格可连接）、`up`（邻格上方一格是红石粉，爬坡）、`none`。
pub fn wire_connection_value(neighbor: Option<&str>, neighbor_above: Option<&str>) -> &'static str {
    wire_connection_value_detailed(neighbor, neighbor_above, None, true)
}

/// 完整版连接判定，增加邻格下方红石粉（下坡）与当前红石粉上方方块是否导电的判定。
pub fn wire_connection_value_detailed(
    neighbor: Option<&str>,
    neighbor_above: Option<&str>,
    neighbor_below: Option<&str>,
    can_survive_on_above: bool,
) -> &'static str {
    wire_connect_side("east", neighbor, neighbor_above, neighbor_below, can_survive_on_above)
}

/// 计算红石粉四向连接属性，顺序与 26.4.1 状态名字典序一致：`east/north/south/west`。
#[derive(Debug, Clone, Copy, Default)]
pub struct WireNeighbors<'a> {
    /// 当前红石粉上方一格（导电时阻止爬坡连接）。
    pub above: Option<&'a str>,
    pub east: Option<&'a str>,
    pub east_above: Option<&'a str>,
    pub east_below: Option<&'a str>,
    pub north: Option<&'a str>,
    pub north_above: Option<&'a str>,
    pub north_below: Option<&'a str>,
    pub south: Option<&'a str>,
    pub south_above: Option<&'a str>,
    pub south_below: Option<&'a str>,
    pub west: Option<&'a str>,
    pub west_above: Option<&'a str>,
    pub west_below: Option<&'a str>,
}

pub fn wire_connection_props(neighbors: &WireNeighbors<'_>) -> [(&'static str, &'static str); 4] {
    wire_connection_props_with_dot(neighbors, false)
}

/// 26.4.1 `RedstoneWireBlock.getConnectionState` 四向属性计算：
/// 1) 按 `getConnectingSide` 逐向计算；
/// 2) 输入状态与结果均为孤立点时保持孤立点；
/// 3) 否则应用角连接规则（NS 轴无连接时补齐 E/W，EW 轴无连接时补齐 N/S）。
pub fn wire_connection_props_with_dot(
    neighbors: &WireNeighbors<'_>,
    input_is_dot: bool,
) -> [(&'static str, &'static str); 4] {
    let can_climb = neighbors
        .above
        .map(|name| !is_redstone_conductor(parse_state_name(name).0))
        .unwrap_or(true);
    let east = wire_connect_side(
        "east",
        neighbors.east,
        neighbors.east_above,
        neighbors.east_below,
        can_climb,
    );
    let north = wire_connect_side(
        "north",
        neighbors.north,
        neighbors.north_above,
        neighbors.north_below,
        can_climb,
    );
    let south = wire_connect_side(
        "south",
        neighbors.south,
        neighbors.south_above,
        neighbors.south_below,
        can_climb,
    );
    let west = wire_connect_side(
        "west",
        neighbors.west,
        neighbors.west_above,
        neighbors.west_below,
        can_climb,
    );
    let mut east = east;
    let mut north = north;
    let mut south = south;
    let mut west = west;
    let connected = |side: &str| side != WIRE_CONNECTION_NONE;
    if input_is_dot && !connected(east) && !connected(north) && !connected(south) && !connected(west)
    {
        return [
            ("east", WIRE_CONNECTION_NONE),
            ("north", WIRE_CONNECTION_NONE),
            ("south", WIRE_CONNECTION_NONE),
            ("west", WIRE_CONNECTION_NONE),
        ];
    }
    let no_ns = !connected(north) && !connected(south);
    let no_ew = !connected(east) && !connected(west);
    if !connected(west) && no_ns {
        west = WIRE_CONNECTION_SIDE;
    }
    if !connected(east) && no_ns {
        east = WIRE_CONNECTION_SIDE;
    }
    if !connected(north) && no_ew {
        north = WIRE_CONNECTION_SIDE;
    }
    if !connected(south) && no_ew {
        south = WIRE_CONNECTION_SIDE;
    }
    [
        ("east", east),
        ("north", north),
        ("south", south),
        ("west", west),
    ]
}

/// 根据四向邻居与功率构造完整的 26.4.1 `redstone_wire` 状态 ID。
/// 客户端依赖 `east/north/south/west` 连接属性渲染红石粉连线，只改 `power` 会显示为孤立红点。
pub fn wire_state_id(
    registry: &Registry,
    name: &str,
    power: u8,
    neighbors: &WireNeighbors<'_>,
) -> Option<u32> {
    if !is_redstone_wire(parse_state_name(name).0) {
        return None;
    }
    let input_is_dot = wire_is_dot(&parse_state_name(name).1);
    let [(_, east), (_, north), (_, south), (_, west)] =
        wire_connection_props_with_dot(neighbors, input_is_dot);
    let power = power.min(15).to_string();
    state_id_with_props_or_insert(
        registry,
        name,
        &[
            ("power", &power),
            ("east", east),
            ("north", north),
            ("south", south),
            ("west", west),
        ],
    )
}

/// 从坐标读取器构造 [`wire_state_id`]；`get` 返回相邻方块状态名（不存在时为 `None`）。
pub fn wire_state_from_getter<F>(
    registry: &Registry,
    name: &str,
    power: u8,
    x: i32,
    y: i32,
    z: i32,
    get: F,
) -> Option<u32>
where
    F: Fn(i32, i32, i32) -> Option<String>,
{
    let input_is_dot = wire_is_dot(&parse_state_name(name).1);
    wire_state_from_getter_with_dot(registry, name, power, input_is_dot, x, y, z, get)
}

/// 放置路径：`getStateForPlacement` 以 `crossState`（四向均 side，非 dot）作为输入。
pub fn wire_state_for_placement<F>(
    registry: &Registry,
    name: &str,
    x: i32,
    y: i32,
    z: i32,
    get: F,
) -> Option<u32>
where
    F: Fn(i32, i32, i32) -> Option<String>,
{
    wire_state_from_getter_with_dot(registry, name, 0, false, x, y, z, get)
}

fn wire_state_from_getter_with_dot<F>(
    registry: &Registry,
    name: &str,
    power: u8,
    input_is_dot: bool,
    x: i32,
    y: i32,
    z: i32,
    get: F,
) -> Option<u32>
where
    F: Fn(i32, i32, i32) -> Option<String>,
{
    let above = get(x, y + 1, z);
    let east = get(x + 1, y, z);
    let east_above = get(x + 1, y + 1, z);
    let east_below = get(x + 1, y - 1, z);
    let west = get(x - 1, y, z);
    let west_above = get(x - 1, y + 1, z);
    let west_below = get(x - 1, y - 1, z);
    let south = get(x, y, z + 1);
    let south_above = get(x, y + 1, z + 1);
    let south_below = get(x, y - 1, z + 1);
    let north = get(x, y, z - 1);
    let north_above = get(x, y + 1, z - 1);
    let north_below = get(x, y - 1, z - 1);
    let neighbors = WireNeighbors {
        above: above.as_deref(),
        east: east.as_deref(),
        east_above: east_above.as_deref(),
        east_below: east_below.as_deref(),
        north: north.as_deref(),
        north_above: north_above.as_deref(),
        north_below: north_below.as_deref(),
        south: south.as_deref(),
        south_above: south_above.as_deref(),
        south_below: south_below.as_deref(),
        west: west.as_deref(),
        west_above: west_above.as_deref(),
        west_below: west_below.as_deref(),
    };
    if !is_redstone_wire(parse_state_name(name).0) {
        return None;
    }
    let [(_, east), (_, north), (_, south), (_, west)] =
        wire_connection_props_with_dot(&neighbors, input_is_dot);
    let power = power.min(15).to_string();
    state_id_with_props_or_insert(
        registry,
        name,
        &[
            ("power", &power),
            ("east", east),
            ("north", north),
            ("south", south),
            ("west", west),
        ],
    )
}

/// 二极管判定（中继器/比较器）。
fn redstone_is_diode(base: &str) -> bool {
    base == "minecraft:repeater" || base == "minecraft:comparator"
}

/// 26.4.1 `RedstoneWireBlock.getSignal`：给定源坐标相对目标坐标的偏移事件方向
/// （0=DOWN,1=UP,2=NORTH,3=SOUTH,4=WEST,5=EAST），返回该方块向目标方向发射的信号强度。
/// 非红石粉按 [`strong_signal`] 处理（与所有方向一致）。
pub fn signal_toward(name: &str, offset_dir: u8) -> u8 {
    let (base, props) = parse_state_name(name);
    if base == "minecraft:redstone_torch" {
        // 26.4.1 `RedstoneTorchBlock.getSignal`：direction == UP 时不输出信号。
        if offset_dir == 1 {
            return 0;
        }
        return if props.get("lit") == Some(&"true") { 15 } else { 0 };
    }
    if base == "minecraft:redstone_wall_torch" {
        let facing = props.get("facing").copied().unwrap_or("north");
        let dir_name = match offset_dir {
            0 => "down",
            1 => "up",
            2 => "north",
            3 => "south",
            4 => "west",
            5 => "east",
            _ => "",
        };
        if facing == dir_name {
            return 0;
        }
        return if props.get("lit") == Some(&"true") { 15 } else { 0 };
    }
    if base == "minecraft:observer" {
        // 26.4.1 `ObserverBlock.getSignal`：仅 `direction == FACING` 时输出 ownSignal。
        let facing = props.get("facing").copied().unwrap_or("north");
        let dir_name = match offset_dir {
            2 => "north",
            3 => "south",
            4 => "west",
            5 => "east",
            _ => "",
        };
        if facing == dir_name && props.get("powered") == Some(&"true") {
            return 15;
        }
        return 0;
    }
    // 26.4.1 `DiodeBlock.getSignal`：二极管仅在 `direction == FACING` 时输出
    // ownSignal（facing=输入侧，输出在 `FACING.getOpposite()`；接收方读取时
    // 传入的 direction 为「接收方→源」，故接收方位于 `pos.relative(FACING)`）。
    if redstone_is_diode(base) {
        let facing = props.get("facing").copied().unwrap_or("north");
        let dir_name = match offset_dir {
            2 => "north",
            3 => "south",
            4 => "west",
            5 => "east",
            _ => "",
        };
        if facing == dir_name && props.get("powered") == Some(&"true") {
            return 15;
        }
        return 0;
    }
    if is_redstone_wire(base) {
        let power = props
            .get("power")
            .and_then(|value| value.parse::<u8>().ok())
            .unwrap_or(0)
            .min(15);
        return match offset_dir {
            0 => 0,
            1 => power,
            dir => {
                let toward = match dir {
                    2 => "south",
                    3 => "north",
                    4 => "east",
                    5 => "west",
                    _ => return 0,
                };
                if matches!(props.get(toward).copied(), Some("side" | "up")) {
                    power
                } else {
                    0
                }
            }
        };
    }
    strong_signal(name)
}

pub fn is_wire_or_source(base: &str, props: &HashMap<&str, &str>) -> bool {
    match base {
        "minecraft:redstone_wire"
        | "minecraft:redstone_block"
        | "minecraft:redstone_torch"
        | "minecraft:redstone_wall_torch" => true,
        "minecraft:lever"
        | "minecraft:repeater"
        | "minecraft:comparator"
        | "minecraft:daylight_detector"
        | "minecraft:target" => true,
        _ if base.ends_with("_button") || base.ends_with("_pressure_plate") => true,
        _ => {
            props.contains_key("power")
                || (props.get("powered") == Some(&"true") && is_powered_consumer(base))
        }
    }
}

/// 是否为可受电方块（修改 `powered` 或 `lit` 属性）。
pub fn is_powered_consumer(base: &str) -> bool {
    matches!(
        base,
        "minecraft:redstone_lamp"
            | "minecraft:iron_door"
            | "minecraft:oak_door"
            | "minecraft:spruce_door"
            | "minecraft:birch_door"
            | "minecraft:jungle_door"
            | "minecraft:acacia_door"
            | "minecraft:dark_oak_door"
            | "minecraft:mangrove_door"
            | "minecraft:cherry_door"
            | "minecraft:pale_oak_door"
            | "minecraft:iron_trapdoor"
            | "minecraft:oak_trapdoor"
            | "minecraft:spruce_trapdoor"
            | "minecraft:birch_trapdoor"
            | "minecraft:jungle_trapdoor"
            | "minecraft:acacia_trapdoor"
            | "minecraft:dark_oak_trapdoor"
            | "minecraft:mangrove_trapdoor"
            | "minecraft:cherry_trapdoor"
            | "minecraft:pale_oak_trapdoor"
            | "minecraft:oak_fence_gate"
            | "minecraft:spruce_fence_gate"
            | "minecraft:birch_fence_gate"
            | "minecraft:jungle_fence_gate"
            | "minecraft:acacia_fence_gate"
            | "minecraft:dark_oak_fence_gate"
            | "minecraft:mangrove_fence_gate"
            | "minecraft:cherry_fence_gate"
            | "minecraft:pale_oak_fence_gate"
            | "minecraft:dispenser"
            | "minecraft:dropper"
            | "minecraft:note_block"
            | "minecraft:piston"
            | "minecraft:sticky_piston"
            | "minecraft:bell"
            | "minecraft:hopper"
    ) || base.ends_with("copper_bulb")
}

/// 26.4.1 `BlockState.hasAnalogOutputSignal`：容器与铜灯（lit ? 15 : 0）。
pub fn has_analog_output_signal(base: &str) -> bool {
    is_comparator_readable_container(base) || base.ends_with("copper_bulb")
}

/// 方块状态输出的强信号强度（0..=15）。
pub fn strong_signal(state_name: &str) -> u8 {
    let (base, props) = parse_state_name(state_name);
    // 26.4.1 中 daylight_detector / target / redstone_wire 均带 `power=0..15`，按实际功率输出。
    if let Some(power) = props.get("power").and_then(|value| value.parse::<u8>().ok()) {
        return power.min(15);
    }
    match base {
        "minecraft:redstone_block" => 15,
        // 26.4.1 `JukeboxBlock.ownSignal` / `getAnalogOutputSignal`：有唱片（播放中）输出 15。
        "minecraft:jukebox" => {
            if props.get("has_record") == Some(&"true") {
                15
            } else {
                0
            }
        }
        "minecraft:redstone_torch" | "minecraft:redstone_wall_torch" => {
            if props.get("lit") == Some(&"true") {
                15
            } else {
                0
            }
        }
        "minecraft:repeater" | "minecraft:comparator" | "minecraft:observer" => {
            if props.get("powered") == Some(&"true") {
                15
            } else {
                0
            }
        }
        "minecraft:lever"
        | "minecraft:lectern"
        | "minecraft:tripwire_hook" => {
            if props.get("powered") == Some(&"true") {
                15
            } else {
                0
            }
        }
        _ if (base.ends_with("_button") || base.ends_with("_pressure_plate"))
            && props.get("powered") == Some(&"true") =>
        {
            15
        }
        _ => 0,
    }
}

/// 红石更新队列（按坐标去重，限制每 tick 迭代轮数防震荡）。
#[derive(Debug, Default)]
pub struct RedstoneQueue {
    pending: VecDeque<(String, i32, i32, i32)>,
    queued: HashSet<(String, i32, i32, i32)>,
}

impl RedstoneQueue {
    pub fn enqueue(&mut self, dimension: &str, pos: (i32, i32, i32)) -> bool {
        if self.queued.len() >= MAX_REDSTONE_QUEUE_LEN {
            return false;
        }
        let key = (dimension.to_string(), pos.0, pos.1, pos.2);
        if self.queued.insert(key.clone()) {
            self.pending.push_back(key);
        }
        true
    }

    pub fn len(&self) -> usize {
        self.pending.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    pub fn pop(&mut self) -> Option<(String, i32, i32, i32)> {
        let key = self.pending.pop_front()?;
        self.queued.remove(&key);
        Some(key)
    }

    pub fn snapshot(&self) -> Vec<(String, i32, i32, i32)> {
        self.pending.iter().cloned().collect()
    }

    /// 按谓词移除队列项（严格放置前清除残留）。
    pub fn retain(&mut self, mut keep: impl FnMut(&(String, i32, i32, i32)) -> bool) {
        let before = self.pending.len();
        self.pending.retain(&mut keep);
        if self.pending.len() != before {
            self.queued = self.pending.iter().cloned().collect();
        }
    }

    pub fn clear(&mut self) {
        self.pending.clear();
        self.queued.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::Registry;

    #[test]
    fn parse_and_rebuild_state_names() {
        let (base, props) = parse_state_name("minecraft:lever[face=floor,facing=north,powered=true]");
        assert_eq!(base, "minecraft:lever");
        assert_eq!(props.get("powered"), Some(&"true"));
        let r = Registry::get();
        let off = toggle_bool_prop(r, "minecraft:lever[face=floor,facing=north,powered=true]", "powered")
            .expect("lever off state");
        assert_eq!(
            r.block_state_name(off),
            Some("minecraft:lever[face=floor,facing=north,powered=false]")
        );
        assert_eq!(
            strong_signal("minecraft:lever[face=floor,facing=north,powered=true]"),
            15
        );
        assert_eq!(strong_signal("minecraft:redstone_wire[east=up,north=up,power=7,south=up,west=up]"), 7);
        assert!(is_powered_consumer("minecraft:redstone_lamp"));
        assert!(!is_powered_consumer("minecraft:stone"));
        assert_eq!(facing_offset("east"), (1, 0, 0));
        assert_eq!(facing_offset("south"), (0, 0, 1));
        assert_eq!(repeater_delay(&parse_state_name("minecraft:repeater[delay=3,facing=north,locked=false,powered=false]").1), 3);
    }

    #[test]
    fn wire_connection_props_build_26_4_1_connected_dust() {
        let r = Registry::get();
        let wire = "minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]";
        let neighbor_wire = "minecraft:redstone_wire[east=none,north=none,power=5,south=none,west=none]";
        let repeater = "minecraft:repeater[delay=1,facing=north,locked=false,powered=false]";
        let lamp = "minecraft:redstone_lamp[lit=false]";
        let n = WireNeighbors {
            east: Some(neighbor_wire),
            north: Some(repeater),
            south: Some(lamp),
            south_above: Some(neighbor_wire),
            west: None,
            west_above: None,
            ..WireNeighbors::default()
        };
        assert_eq!(
            wire_connection_props(&n),
            [
                ("east", WIRE_CONNECTION_SIDE),
                ("north", WIRE_CONNECTION_SIDE),
                ("south", WIRE_CONNECTION_UP),
                ("west", WIRE_CONNECTION_NONE),
            ]
        );
        let id = wire_state_id(r, wire, 4, &n).expect("connected wire state");
        assert_eq!(
            r.block_state_name(id),
            Some("minecraft:redstone_wire[east=side,north=side,power=4,south=up,west=none]")
        );
        // 只改 power 不改连接属性的旧实现会产出孤立红点。
        assert_ne!(id, state_id_with_props(r, wire, &[("power", "4")]).unwrap());
        assert_eq!(strong_signal("minecraft:daylight_detector[inverted=false,power=0]"), 0);
        assert_eq!(strong_signal("minecraft:target[power=12]"), 12);
        assert_eq!(strong_signal("minecraft:observer[facing=north,powered=true]"), 15);
    }

    #[test]
    fn vanilla_wire_line_connections_and_power_attenuation_15_to_0() {
        // 模拟原版：红石块(强信号 15) → 16 格红石粉直线，每经过一格红石粉衰减 1。
        let r = Registry::get();
        let mut world: HashMap<(i32, i32, i32), String> = HashMap::new();
        world.insert((-1, 64, 0), "minecraft:redstone_block".to_string());
        for x in 0..16 {
            world.insert(
                (x, 64, 0),
                "minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]"
                    .to_string(),
            );
        }
        let get = |world: &HashMap<(i32, i32, i32), String>, x: i32, y: i32, z: i32| {
            world.get(&(x, y, z)).cloned()
        };
        // 迭代至稳定（与 tick_environment::tick_redstone_for 的收敛语义一致）。
        for _ in 0..32 {
            for x in 0..16 {
                let name = get(&world, x, 64, 0).expect("wire");
                let max_signal = NEIGHBORS
                    .iter()
                    .filter_map(|(dx, dy, dz)| {
                        let nb = get(&world, x + dx, 64 + dy, *dz)?;
                        let signal = strong_signal(&nb);
                        let (nb_base, _) = parse_state_name(&nb);
                        Some(if is_redstone_wire(nb_base) {
                            signal.saturating_sub(1)
                        } else {
                            signal
                        })
                    })
                    .max()
                    .unwrap_or(0);
                let next =
                    wire_state_from_getter(r, &name, max_signal, x, 64, 0, |nx, ny, nz| {
                        get(&world, nx, ny, nz)
                    })
                    .unwrap();
                world.insert((x, 64, 0), r.block_state_name(next).unwrap().to_string());
            }
        }
        for (i, x) in (0..16).enumerate() {
            let name = get(&world, x, 64, 0).unwrap();
            let (base, props) = parse_state_name(&name);
            assert_eq!(base, "minecraft:redstone_wire");
            let expected_power = (15 - i as i32).max(0) as u8;
            assert_eq!(
                props.get("power").copied(),
                Some(expected_power.to_string().as_str()),
                "wire x={x} power"
            );
            assert_eq!(strong_signal(&name), expected_power);
            assert_eq!(props.get("north"), Some(&"none"));
            assert_eq!(props.get("south"), Some(&"none"));
            // getConnectionState 角规则：N/S 轴无连接时 E/W 补 side stub（26.4.1
            // 直线端点同样向两端延伸），故整条直线的 east/west 均为 side。
            assert_eq!(props.get("west"), Some(&"side"), "x={x}");
            assert_eq!(props.get("east"), Some(&"side"), "x={x}");
        }
    }

    #[test]
    fn vanilla_wire_cross_climb_and_consumer_connection_rules() {
        let r = Registry::get();
        let mut world: HashMap<(i32, i32, i32), String> = HashMap::new();
        let wire = "minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]";
        world.insert((0, 64, 0), wire.to_string());
        // 十字四向红石粉。
        world.insert((-1, 64, 0), wire.to_string());
        world.insert((1, 64, 0), wire.to_string());
        world.insert((0, 64, -1), wire.to_string());
        world.insert((0, 64, 1), wire.to_string());
        // 受电方块（红石灯）不产生视觉连接；中继器/比较器产生 side 连接。
        world.insert(
            (0, 64, 2),
            "minecraft:redstone_lamp[lit=false]".to_string(),
        );
        world.insert(
            (2, 64, 0),
            "minecraft:repeater[delay=1,facing=east,locked=false,powered=false]".to_string(),
        );
        // 爬坡：东邻格为石头，石头上方一格是红石粉 → east=up。
        world.insert((1, 65, 0), wire.to_string());
        let get = |world: &HashMap<(i32, i32, i32), String>, x: i32, y: i32, z: i32| {
            world.get(&(x, y, z)).cloned()
        };
        let center =
            wire_state_from_getter(r, wire, 7, 0, 64, 0, |x, y, z| get(&world, x, y, z)).unwrap();
        assert_eq!(
            r.block_state_name(center),
            Some("minecraft:redstone_wire[east=side,north=side,power=7,south=side,west=side]")
        );
        // 把 (1,64,0) 换成石头，则东向从 side 变为 up（邻格上方有红石粉）。
        world.insert((1, 64, 0), "minecraft:stone".to_string());
        let climb =
            wire_state_from_getter(r, wire, 0, 0, 64, 0, |x, y, z| get(&world, x, y, z)).unwrap();
        assert_eq!(
            r.block_state_name(climb),
            Some("minecraft:redstone_wire[east=up,north=side,power=0,south=side,west=side]")
        );
        // 南向隔一格是红石灯：不连接，保持 none。
        let mut world2: HashMap<(i32, i32, i32), String> = HashMap::new();
        world2.insert((0, 64, 0), wire.to_string());
        world2.insert((0, 64, 1), "minecraft:redstone_lamp[lit=true]".to_string());
        let isolated = wire_state_from_getter(r, wire, 3, 0, 64, 0, |x, y, z| {
            get(&world2, x, y, z)
        })
        .unwrap();
        assert_eq!(
            r.block_state_name(isolated),
            Some("minecraft:redstone_wire[east=none,north=none,power=3,south=none,west=none]")
        );
    }

    #[test]
    fn vanilla_repeater_delay_cycles_and_respects_facing() {
        let r = Registry::get();
        let name = "minecraft:repeater[delay=1,facing=north,locked=false,powered=false]";
        let id2 = next_repeater_delay_state(r, name).unwrap();
        assert_eq!(
            r.block_state_name(id2),
            Some("minecraft:repeater[delay=2,facing=north,locked=false,powered=false]")
        );
        let id4 = next_repeater_delay_state(r, "minecraft:repeater[delay=4,facing=east,locked=false,powered=true]").unwrap();
        assert_eq!(
            r.block_state_name(id4),
            Some("minecraft:repeater[delay=1,facing=east,locked=false,powered=true]")
        );
        assert!(next_repeater_delay_state(r, "minecraft:lever[face=floor,facing=north,powered=false]").is_none());
        // 原版中继器 1→2→3→4 共 4 档，且输出方向 facing 决定背面输入坐标。
        let mut cycle = Vec::new();
        let mut current = name.to_string();
        for _ in 0..4 {
            let id = next_repeater_delay_state(r, &current).unwrap();
            current = r.block_state_name(id).unwrap().to_string();
            cycle.push(repeater_delay(&parse_state_name(&current).1));
        }
        assert_eq!(cycle, vec![2, 3, 4, 1]);
        let (dx, dy, dz) = facing_offset("north");
        assert_eq!((dx, dy, dz), (0, 0, -1));
        // 朝北中继器的背面输入来自南侧 (x - dx, y - dy, z - dz)。
        assert_eq!((-dx, -dy, -dz), (0, 0, 1));
        assert_eq!(strong_signal("minecraft:lever[face=floor,facing=south,powered=true]"), 15);
        assert_eq!(horizontal_facing_from_yaw(0.0), "south");
        assert_eq!(horizontal_facing_from_yaw(90.0), "west");
        assert_eq!(horizontal_facing_from_yaw(180.0), "north");
        assert_eq!(horizontal_facing_from_yaw(270.0), "east");
        let placed = placement_state_for_yaw(
            r,
            "minecraft:repeater[delay=1,facing=north,locked=false,powered=false]",
            270.0,
        )
        .unwrap();
        assert_eq!(
            r.block_state_name(placed),
            Some("minecraft:repeater[delay=1,facing=east,locked=false,powered=false]")
        );
    }

    #[test]
    fn state_id_with_props_matches_registry_779_alphabetical_order() {
        let r = Registry::get();
        // 26.4.1 registry_779.gz 的状态属性顺序为字典序；重建名必须与注册表逐字一致。
        let lever = "minecraft:lever[face=floor,facing=north,powered=false]";
        let on = state_id_with_props(r, lever, &[("powered", "true")]).expect("lever on");
        assert_eq!(
            r.block_state_name(on),
            Some("minecraft:lever[face=floor,facing=north,powered=true]")
        );
        assert_eq!(r.block_state_id("minecraft:lever[face=floor,facing=north,powered=true]"), Some(on));
        let comparator = "minecraft:comparator[facing=north,mode=compare,powered=false]";
        let subtract = state_id_with_props(r, comparator, &[("mode", "subtract")]).expect("subtract");
        assert_eq!(
            r.block_state_name(subtract),
            Some("minecraft:comparator[facing=north,mode=subtract,powered=false]")
        );
        let wire = "minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]";
        let connected = state_id_with_props(
            r,
            wire,
            &[("east", "side"), ("north", "none"), ("south", "up"), ("west", "side"), ("power", "11")],
        )
        .expect("wire");
        assert_eq!(
            r.block_state_name(connected),
            Some("minecraft:redstone_wire[east=side,north=none,power=11,south=up,west=side]")
        );
        assert_eq!(r.block_state_id("minecraft:redstone_wire[east=side,north=none,power=11,south=up,west=side]"), Some(connected));
    }

    #[test]
    fn comparator_container_fullness_and_modes_match_wiki() {
        // Wiki: floor(1 + (Σ(count / max_stack) / slots) * 14)，空=0，非空=1..=15。
        assert_eq!(container_analog_signal(&[0; 27], &[64; 27]), 0);
        assert_eq!(container_analog_signal(&[1, 0, 0, 0, 0], &[64; 5]), 1);
        // Hopper: 22 items → 1, 23 items → 2（Wiki 历史条目明确举例）。
        assert_eq!(container_analog_signal(&[22, 0, 0, 0, 0], &[64; 5]), 1);
        assert_eq!(container_analog_signal(&[23, 0, 0, 0, 0], &[64; 5]), 2);
        // 27 格陷阱箱：27 个满栈（27*64 FSE）→ 1 + 14 = 15。
        assert_eq!(container_analog_signal(&[64; 27], &[64; 27]), 15);
        // 3 个末影珍珠（每格 16 个满栈，3*4=12 FSE）于 9 格容器 → 1 + (12/576)*14 = 1。
        let mut slots = [0_u32; 9];
        slots[0] = 3;
        assert_eq!(container_analog_signal(&slots, &[16, 64, 64, 64, 64, 64, 64, 64, 64]), 1);
        // 比较模式 / 相减模式（Wiki 公式）。
        assert_eq!(comparator_output_signal(9, 3, "compare"), 9);
        assert_eq!(comparator_output_signal(9, 3, "subtract"), 6);
        assert_eq!(comparator_output_signal(4, 7, "subtract"), 0);
        assert_eq!(comparator_output_signal(4, 5, "compare"), 0);
        assert_eq!(comparator_output_signal(0, 0, "compare"), 0);
        assert_eq!(max_stack_size_for_item("minecraft:ender_pearl"), 16);
        assert_eq!(max_stack_size_for_item("minecraft:minecart"), 1);
        assert_eq!(max_stack_size_for_item("minecraft:dirt"), 64);
    }

    #[test]
    fn redstone_queue_is_bounded_and_deduplicated() {
        let mut queue = RedstoneQueue::default();
        for _ in 0..MAX_REDSTONE_QUEUE_LEN + 32 {
            queue.enqueue("minecraft:overworld", (1, 2, 3));
        }
        assert_eq!(queue.len(), 1);
        queue.clear();
        for i in 0..MAX_REDSTONE_QUEUE_LEN {
            assert!(queue.enqueue("minecraft:overworld", (i as i32, 64, 0)));
        }
        assert_eq!(queue.len(), MAX_REDSTONE_QUEUE_LEN);
        assert!(!queue.enqueue("minecraft:overworld", (999, 64, 0)));
        assert_eq!(queue.len(), MAX_REDSTONE_QUEUE_LEN);
        queue.clear();
        assert!(queue.is_empty());
    }
}

#[cfg(test)]
mod fixture_debug_tests {
    use super::*;
    use crate::registry::Registry;

    #[test]
    fn staircase_climb_matches_vanilla_fixture() {
        let r = Registry::get();
        let cross = "minecraft:redstone_wire[east=side,north=side,power=13,south=side,west=side]";
        let glass = "minecraft:glass";
        let upper = "minecraft:redstone_wire[east=none,north=up,power=12,south=side,west=none]";
        let get = |x: i32, y: i32, z: i32| -> Option<String> {
            match (x, y, z) {
                (0, 0, 1) => Some(glass.to_string()), // glass south of wire
                (0, 1, 1) => Some(upper.to_string()), // wire above south glass
                _ => None,
            }
        };
        let next = wire_state_from_getter(r, cross, 13, 0, 0, 0, get).unwrap();
        assert_eq!(
            r.block_state_name(next),
            Some("minecraft:redstone_wire[east=none,north=side,power=13,south=up,west=none]")
        );
    }
}
