//! 26.4.1 原版配置特征补遗：`bonus_chest`、`end_podium`（active / inactive）、
//! `fallen_tree`（6 个原版配置：`fallen_oak_tree`、`fallen_birch_tree`、
//! `fallen_spruce_tree`、`fallen_jungle_tree`、`fallen_poplar_tree`、
//! `fallen_super_birch_tree`）。
//!
//! 算法逐条对照 `joined-26.4.1.jar` 官方映射字节码：
//! - `net.minecraft.world.level.levelgen.feature.BonusChestFeature#place`
//! - `net.minecraft.world.level.levelgen.feature.EndPodiumFeature#place` /
//!   `dropPreviousAndSetBlock`
//! - `net.minecraft.world.level.levelgen.feature.FallenTreeFeature#place` /
//!   `placeFallenTree` / `setGroundHeightForFallenLogStartPos` / `placeStump` /
//!   `canPlaceEntireFallenLog` / `placeFallenLog` / `placeLogBlock` /
//!   `decorateLogs` / `lambda$getSidewaysStateModifier$0`
//! - `net.minecraft.world.level.levelgen.feature.treedecorators.AttachedToLogDecorator` /
//!   `TrunkVineDecorator` / `ShelfMushroomDecorator`
//! - `net.minecraft.world.level.levelgen.feature.TreeFeature#validTreePos`
//! - `net.minecraft.world.RandomizableContainer#setBlockEntityLootTable`
//! - `net.minecraft.world.level.block.BaseTorchBlock#canSurvive`
//!
//! 适配与限制：
//! - `LevelView` 无方块实体通道：`bonus_chest` 无法写入 `minecraft:chest`
//!   的 `LootTable` / `LootTableSeed` NBT（`BuiltInLootTables.SPAWN_BONUS_CHEST`），
//!   但为保持随机序列一致仍消费原版 `random.nextLong()`；箱子与火把方块状态
//!   按原版放置。`end_podium` 的 `dropPreviousAndSetBlock` 涉及
//!   `WorldGenLevel.destroyBlock`（掉落物与音效），`LevelView` 无对应接口，
//!   故只写最终方块状态；`active` 与 `inactive` 的状态差异仅在于中心末地传送门
//!   方块（`end_portal` vs `air`），因此结果状态一致。
//! - `LevelView` 无逐格 `VoxelShape`：`getCollisionShape(...).isEmpty()` 以
//!   `!data.blocks.is_solid(state)` 近似（对非满格碰撞形状如台阶有偏差）。
//! - `FallenTreeFeature` 装饰阶段在原版使用 `HashSet<BlockPos>` 迭代，这里保留
//!   放置顺序的 `Vec`，因此装饰器的随机消耗顺序可能与原版不同，但方块集与规则
//!   保持一致。

use serde_json::Value;

use crate::data::VanillaData;
use crate::decoration::direction::{Direction, HORIZONTAL};
use crate::decoration::level_view::{HeightmapType, LevelView, is_water_state};
use crate::decoration::providers::IntProvider;
use crate::decoration::state_provider::BlockStateProvider;
use crate::error::{WorldError, WorldResult};
use crate::noise::random::WorldgenRandom;

type Pos = [i32; 3];

const CHEST: &str = "minecraft:chest";
const TORCH: &str = "minecraft:torch";
const WALL_TORCH: &str = "minecraft:wall_torch";
const BEDROCK: &str = "minecraft:bedrock";
const END_STONE: &str = "minecraft:end_stone";
const END_PORTAL: &str = "minecraft:end_portal";
const AIR: &str = "minecraft:air";
const VINE: &str = "minecraft:vine";
const SHELF_MUSHROOM: &str = "minecraft:shelf_mushroom";
const TAG_REPLACEABLE_BY_TREES: &str = "minecraft:replaceable_by_trees";

// FallenTreeFeature 常量（26.4.1 字节码）。
const STUMP_HEIGHT_PLUS_EMPTY_SPACE: i32 = 2;
const FALLEN_LOG_MAX_FALL_HEIGHT_TO_GROUND: i32 = 5;
const FALLEN_LOG_MAX_GROUND_GAP: i32 = 2;
const FALLEN_LOG_MAX_SPACE_FROM_STUMP: i32 = 2;
const SHELF_PER_SIDE_PLACEMENT_CHANCE: f32 = 0.25;

// EndPodiumFeature 常量（PODIUM_RADIUS = 4, CORNER_ROUNDING = 0.5）。
const PODIUM_RADIUS: i32 = 4;
const PODIUM_PILLAR_HEIGHT: i32 = 4;

fn default_state(level: &dyn LevelView, name: &str) -> u32 {
    level.data().blocks.default_state(name).unwrap_or(0)
}

fn j_f32(v: &Value, key: &str, default: f32) -> f32 {
    v.get(key)
        .and_then(Value::as_f64)
        .map(|n| n as f32)
        .unwrap_or(default)
}

/// `Util.shuffle` / `Util.toShuffledList` 的 Fisher-Yates 顺序（从尾到头）。
fn shuffle<T>(list: &mut [T], random: &mut WorldgenRandom) {
    let mut i = list.len();
    while i > 1 {
        let j = random.next_int_bound(i as i32) as usize;
        i -= 1;
        list.swap(i, j);
    }
}

fn rel(p: Pos, dir: Direction) -> Pos {
    [
        p[0] + dir.step_x(),
        p[1] + dir.step_y(),
        p[2] + dir.step_z(),
    ]
}

fn is_air(level: &dyn LevelView, p: Pos) -> bool {
    level
        .data()
        .blocks
        .is_air(level.get_block(p[0], p[1], p[2]))
}

// ---------------------------------------------------------------------------
// bonus_chest
// ---------------------------------------------------------------------------

/// `BonusChestFeature.CODEC` 为 `MapCodec.unit`（仅 `type` 字段，无配置字段）。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct BonusChestConfig;

pub fn parse_bonus_chest(_data: &VanillaData, config: &Value) -> WorldResult<BonusChestConfig> {
    if !config.is_object() {
        return Err(WorldError::Data(
            "bonus_chest config must be an object".into(),
        ));
    }
    Ok(BonusChestConfig)
}

/// `BonusChestFeature#place`（26.4.1 字节码）。
///
/// 在 `pos` 所在区块内打乱 X/Z 坐标，取第一个
/// `MOTION_BLOCKING_NO_LEAVES` 表面可放置的位置，放箱子与周围 4 支火把；
/// `RandomizableContainer.setBlockEntityLootTable` 仅消费 `random.nextLong()`
/// 以对齐随机序列（方块实体 NBT 无法写入）。
pub fn place_bonus_chest(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    _cfg: &BonusChestConfig,
) -> bool {
    let pos = [pos.0, pos.1, pos.2];
    let chunk_min_x = (pos[0] >> 4) << 4;
    let chunk_min_z = (pos[2] >> 4) << 4;
    let mut xs: Vec<i32> = (chunk_min_x..=chunk_min_x + 15).collect();
    let mut zs: Vec<i32> = (chunk_min_z..=chunk_min_z + 15).collect();
    shuffle(&mut xs, random);
    shuffle(&mut zs, random);

    let chest = default_state(level, CHEST);
    let torch = default_state(level, TORCH);

    for x in xs {
        for z in &zs {
            let sy = level.get_height(HeightmapType::MotionBlockingNoLeaves, x, *z);
            let surface = level.get_block(x, sy, *z);
            // `isEmptyBlock(surface) || getCollisionShape(surface).isEmpty()`
            // 这里用 `!is_solid` 近似空碰撞形状。
            if !level.data().blocks.is_air(surface) && level.data().blocks.is_solid(surface) {
                continue;
            }
            level.set_block(x, sy, *z, chest);
            // `RandomizableContainer.setBlockEntityLootTable` 在箱子方块实体存在时
            // 调用 `random.nextLong()` 写入 LootTableSeed；LevelView 无方块实体通道。
            let _ = random.next_long();

            for dir in HORIZONTAL {
                let tp = rel([x, sy, *z], dir);
                let below = level.get_block(tp[0], tp[1] - 1, tp[2]);
                // `TorchBlock.canSurvive` -> `canSupportCenter(below, UP)`。
                if level
                    .data()
                    .blocks
                    .is_face_sturdy(below, Direction::Up.index())
                {
                    level.set_block(tp[0], tp[1], tp[2], torch);
                }
            }
            return true;
        }
    }
    false
}

// ---------------------------------------------------------------------------
// end_podium
// ---------------------------------------------------------------------------

/// `EndPodiumFeature.CODEC`：`active` 可选布尔，默认 `false`。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct EndPodiumConfig {
    pub active: bool,
}

pub fn parse_end_podium(_data: &VanillaData, config: &Value) -> WorldResult<EndPodiumConfig> {
    let active = match config.get("active") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => {
            return Err(WorldError::Data(
                "end_podium.active must be a boolean".into(),
            ));
        }
    };
    Ok(EndPodiumConfig { active })
}

/// `EndPodiumFeature#place`（26.4.1 字节码）。
///
/// `closerThan(pos, 2.5)` 为严格小于（`4 * dist_sq < 25`），
/// `closerThan(pos, 3.5)` 为 `4 * dist_sq < 49`，其中距离是 3D 平方距离。
/// 中心基岩柱 `y..y+3` 与 `y+2` 四个壁挂火把最后写入。
pub fn place_end_podium(
    level: &mut dyn LevelView,
    pos: (i32, i32, i32),
    cfg: &EndPodiumConfig,
) -> bool {
    let pos = [pos.0, pos.1, pos.2];
    let bedrock = default_state(level, BEDROCK);
    let end_stone = default_state(level, END_STONE);
    let air = default_state(level, AIR);
    let end_portal = default_state(level, END_PORTAL);

    for dx in -PODIUM_RADIUS..=PODIUM_RADIUS {
        for dy in -1..=32 {
            for dz in -PODIUM_RADIUS..=PODIUM_RADIUS {
                let dist_sq = dx * dx + dy * dy + dz * dz;
                let center = 4 * dist_sq < 25;
                let rim = 4 * dist_sq < 49;
                if !center && !rim {
                    continue;
                }
                let (px, py, pz) = (pos[0] + dx, pos[1] + dy, pos[2] + dz);
                let state = if py < pos[1] {
                    if center { bedrock } else { end_stone }
                } else if py > pos[1] {
                    air
                } else if !center {
                    bedrock
                } else if cfg.active {
                    end_portal
                } else {
                    air
                };
                level.set_block(px, py, pz, state);
            }
        }
    }

    for i in 0..PODIUM_PILLAR_HEIGHT {
        level.set_block(pos[0], pos[1] + i, pos[2], bedrock);
    }

    let torch_pos: Pos = [pos[0], pos[1] + 2, pos[2]];
    for dir in HORIZONTAL {
        let tp = rel(torch_pos, dir);
        let state = level
            .data()
            .blocks
            .state(WALL_TORCH, &[("facing", dir.name())])
            .unwrap_or(0);
        level.set_block(tp[0], tp[1], tp[2], state);
    }
    true
}

// ---------------------------------------------------------------------------
// fallen_tree
// ---------------------------------------------------------------------------

/// 原版 `FallenTreeFeature` 使用的树装饰器子集（6 个原版配置仅含这三种）。
#[derive(Debug)]
pub enum FallenTreeDecorator {
    AttachedToLogs {
        probability: f32,
        block_provider: BlockStateProvider,
        directions: Vec<Direction>,
    },
    ShelfMushroom {
        probability: f32,
    },
    TrunkVine,
}

#[derive(Debug)]
pub struct FallenTreeConfig {
    pub trunk_provider: BlockStateProvider,
    pub log_length: IntProvider,
    pub stump_decorators: Vec<FallenTreeDecorator>,
    pub log_decorators: Vec<FallenTreeDecorator>,
}

fn parse_decorators(
    data: &VanillaData,
    key: &str,
    config: &Value,
) -> WorldResult<Vec<FallenTreeDecorator>> {
    let mut out = Vec::new();
    let Some(arr) = config.get(key).and_then(Value::as_array) else {
        return Ok(out);
    };
    for (i, v) in arr.iter().enumerate() {
        let ty = v.get("type").and_then(Value::as_str).unwrap_or("");
        let short = ty.strip_prefix("minecraft:").unwrap_or(ty);
        match short {
            "attached_to_logs" => {
                let provider_v = v.get("block_provider").ok_or_else(|| {
                    WorldError::Data(format!("fallen_tree.{key}[{i}] missing block_provider"))
                })?;
                let dirs_v = v
                    .get("directions")
                    .and_then(Value::as_array)
                    .ok_or_else(|| {
                        WorldError::Data(format!("fallen_tree.{key}[{i}] missing directions list"))
                    })?;
                if dirs_v.is_empty() {
                    return Err(WorldError::Data(format!(
                        "fallen_tree.{key}[{i}] directions must be non-empty"
                    )));
                }
                let mut directions = Vec::with_capacity(dirs_v.len());
                for d in dirs_v {
                    let s = d.as_str().ok_or_else(|| {
                        WorldError::Data(format!(
                            "fallen_tree.{key}[{i}] direction must be a string"
                        ))
                    })?;
                    directions.push(Direction::from_name(s));
                }
                out.push(FallenTreeDecorator::AttachedToLogs {
                    probability: j_f32(v, "probability", 0.0),
                    block_provider: BlockStateProvider::from_json(data, provider_v)?,
                    directions,
                });
            }
            "shelf_mushroom" => out.push(FallenTreeDecorator::ShelfMushroom {
                probability: j_f32(v, "probability", 0.0),
            }),
            "trunk_vine" => out.push(FallenTreeDecorator::TrunkVine),
            other => {
                return Err(WorldError::Unsupported(format!(
                    "fallen_tree decorator {other}"
                )));
            }
        }
    }
    Ok(out)
}

/// `FallenTreeFeature.CODEC`：
/// `trunk_provider`、`log_length`、`stump_decorators`、`log_decorators`。
pub fn parse_fallen_tree(data: &VanillaData, config: &Value) -> WorldResult<FallenTreeConfig> {
    let trunk_v = config
        .get("trunk_provider")
        .ok_or_else(|| WorldError::Data("fallen_tree missing trunk_provider".into()))?;
    let trunk_provider = BlockStateProvider::from_json(data, trunk_v)?;
    let length_v = config
        .get("log_length")
        .ok_or_else(|| WorldError::Data("fallen_tree missing log_length".into()))?;
    let log_length = IntProvider::from_json(length_v)?;
    let stump_decorators = parse_decorators(data, "stump_decorators", config)?;
    let log_decorators = parse_decorators(data, "log_decorators", config)?;
    Ok(FallenTreeConfig {
        trunk_provider,
        log_length,
        stump_decorators,
        log_decorators,
    })
}

/// `TreeFeature.validTreePos`：空气或 `#minecraft:replaceable_by_trees`。
fn valid_tree_pos(level: &dyn LevelView, p: Pos) -> bool {
    let data = level.data();
    let state = level.get_block(p[0], p[1], p[2]);
    data.blocks.is_air(state)
        || data
            .block_tags
            .contains(TAG_REPLACEABLE_BY_TREES, data.blocks.name(state))
}

fn is_over_solid_ground(level: &dyn LevelView, p: Pos) -> bool {
    let below: Pos = [p[0], p[1] - 1, p[2]];
    level.data().blocks.is_face_sturdy(
        level.get_block(below[0], below[1], below[2]),
        Direction::Up.index(),
    )
}

fn may_place_on(level: &dyn LevelView, p: Pos) -> bool {
    valid_tree_pos(level, p) && is_over_solid_ground(level, p)
}

/// `FallenTreeFeature#lambda$getSidewaysStateModifier$0`：
/// 横倒的原木将 `RotatedPillarBlock.AXIS` 设为倒伏方向的轴。
fn sideways_state(data: &VanillaData, state: u32, dir: Direction) -> u32 {
    let name = data.blocks.name(state);
    let has_axis = data
        .blocks
        .block_properties(name)
        .iter()
        .any(|(k, _)| k == "axis");
    if has_axis {
        data.blocks.with_property(state, "axis", dir.axis().name())
    } else {
        state
    }
}

fn place_log_block(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    cfg: &FallenTreeConfig,
    p: Pos,
    sideways: Option<Direction>,
) -> u32 {
    let mut state = cfg
        .trunk_provider
        .get_state(level, random, p[0], p[1], p[2]);
    if let Some(dir) = sideways {
        state = sideways_state(level.data(), state, dir);
    }
    level.set_block(p[0], p[1], p[2], state);
    state
}

fn shelf_replaceable(level: &dyn LevelView, p: Pos) -> bool {
    let data = level.data();
    let state = level.get_block(p[0], p[1], p[2]);
    if !data.blocks.can_be_replaced(state) {
        return false;
    }
    for dir in HORIZONTAL {
        let n = rel(p, dir);
        let ns = level.get_block(n[0], n[1], n[2]);
        if is_water_state(data, ns) {
            return false;
        }
    }
    !is_water_state(data, state)
}

fn shelf_has_mushroom_at(level: &dyn LevelView, p: Pos) -> bool {
    level.data().blocks.name(level.get_block(p[0], p[1], p[2])) == SHELF_MUSHROOM
}

fn shelf_has_adjacent_mushroom(level: &dyn LevelView, p: Pos) -> bool {
    HORIZONTAL
        .iter()
        .any(|&dir| shelf_has_mushroom_at(level, rel(p, dir)))
}

fn shelf_place_mushroom(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    p: Pos,
    facing: Direction,
) {
    let age = random.next_int_bound(2).to_string();
    let state = level
        .data()
        .blocks
        .state(SHELF_MUSHROOM, &[("age", &age), ("facing", facing.name())])
        .unwrap_or(0);
    level.set_block(p[0], p[1], p[2], state);
}

fn shelf_try_place_fallen(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    log_pos: Pos,
    facing: Direction,
) {
    let mp = rel(log_pos, facing);
    if shelf_replaceable(level, mp)
        && !shelf_has_adjacent_mushroom(level, mp)
        && !shelf_has_adjacent_mushroom(level, log_pos)
    {
        shelf_place_mushroom(level, random, mp, facing);
    }
}

fn shelf_try_place_standing(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    log_pos: Pos,
    facing: Direction,
) -> bool {
    let mp = rel(log_pos, facing);
    if !shelf_replaceable(level, mp) {
        return false;
    }
    if shelf_has_mushroom_at(level, [mp[0], mp[1] - 1, mp[2]]) {
        return false;
    }
    shelf_place_mushroom(level, random, mp, facing);
    true
}

fn decorate_logs(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    logs: &[Pos],
    decorators: &[FallenTreeDecorator],
) {
    if decorators.is_empty() {
        return;
    }
    for dec in decorators {
        match dec {
            FallenTreeDecorator::AttachedToLogs {
                probability,
                block_provider,
                directions,
            } => {
                if directions.is_empty() {
                    continue;
                }
                let mut order = logs.to_vec();
                shuffle(&mut order, random);
                for log_pos in order {
                    let dir = directions[random.next_int_bound(directions.len() as i32) as usize];
                    let np = rel(log_pos, dir);
                    if random.next_float() <= *probability && is_air(level, np) {
                        let state = block_provider.get_state(level, random, np[0], np[1], np[2]);
                        level.set_block(np[0], np[1], np[2], state);
                    }
                }
            }
            FallenTreeDecorator::TrunkVine => {
                for &log_pos in logs {
                    for (dx, dz, prop) in [
                        (-1, 0, "east"),
                        (1, 0, "west"),
                        (0, -1, "south"),
                        (0, 1, "north"),
                    ] {
                        if random.next_int_bound(3) > 0 {
                            let np = [log_pos[0] + dx, log_pos[1], log_pos[2] + dz];
                            if is_air(level, np) {
                                let state = level
                                    .data()
                                    .blocks
                                    .default_state(VINE)
                                    .map(|s| level.data().blocks.with_property(s, prop, "true"))
                                    .unwrap_or(0);
                                level.set_block(np[0], np[1], np[2], state);
                            }
                        }
                    }
                }
            }
            FallenTreeDecorator::ShelfMushroom { probability } => {
                if random.next_float() >= *probability || logs.is_empty() {
                    continue;
                }
                let first = logs[0];
                let last = logs[logs.len() - 1];
                if first[1] == last[1] {
                    let dirs = if first[0] != last[0] {
                        [Direction::North, Direction::South]
                    } else {
                        [Direction::East, Direction::West]
                    };
                    for &log_pos in logs {
                        for dir in dirs {
                            if random.next_float() <= SHELF_PER_SIDE_PLACEMENT_CHANCE {
                                shelf_try_place_fallen(level, random, log_pos, dir);
                            }
                        }
                    }
                } else {
                    let first_dir = HORIZONTAL[random.next_int_bound(4) as usize];
                    let dirs = [first_dir, first_dir.clockwise_around_y()];
                    let base_y = first[1];
                    for &log_pos in logs {
                        let dy = log_pos[1] - base_y;
                        if (1..=4).contains(&dy) {
                            for dir in dirs {
                                if random.next_float() <= SHELF_PER_SIDE_PLACEMENT_CHANCE
                                    && shelf_try_place_standing(level, random, log_pos, dir)
                                {
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// `FallenTreeFeature#place`（恒返回 `true`）。
pub fn place_fallen_tree(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    cfg: &FallenTreeConfig,
) -> bool {
    let pos = [pos.0, pos.1, pos.2];
    // placeStump
    place_log_block(level, random, cfg, pos, None);
    decorate_logs(level, random, &[pos], &cfg.stump_decorators);

    let dir = HORIZONTAL[random.next_int_bound(4) as usize];
    let length = cfg.log_length.sample(random) - 2;
    let distance =
        STUMP_HEIGHT_PLUS_EMPTY_SPACE + random.next_int_bound(FALLEN_LOG_MAX_SPACE_FROM_STUMP);
    let offset = distance - 1;
    let mut start: Pos = [
        pos[0] + dir.step_x() * offset,
        pos[1],
        pos[2] + dir.step_z() * offset,
    ];

    // setGroundHeightForFallenLogStartPos：从 start.y + 1 起向下最多 6 次尝试
    // 找到满足 mayPlaceOn 的高度（FALLEN_LOG_MAX_FALL_HEIGHT_TO_GROUND + 1）。
    start[1] += 1;
    for _ in 0..(FALLEN_LOG_MAX_FALL_HEIGHT_TO_GROUND + 1) {
        if may_place_on(level, start) {
            break;
        }
        start[1] -= 1;
    }

    // canPlaceEntireFallenLog：每段必须 validTreePos，且连续悬空不超过 2 格。
    let mut ground_gaps = 0;
    let mut can_place = true;
    for i in 0..length {
        let p: Pos = [
            start[0] + dir.step_x() * i,
            start[1],
            start[2] + dir.step_z() * i,
        ];
        if !valid_tree_pos(level, p) {
            can_place = false;
            break;
        }
        if !is_over_solid_ground(level, p) {
            ground_gaps += 1;
            if ground_gaps > FALLEN_LOG_MAX_GROUND_GAP {
                can_place = false;
                break;
            }
        } else {
            ground_gaps = 0;
        }
    }
    if can_place && length > 0 {
        let mut logs = Vec::with_capacity(length as usize);
        for i in 0..length {
            let p: Pos = [
                start[0] + dir.step_x() * i,
                start[1],
                start[2] + dir.step_z() * i,
            ];
            place_log_block(level, random, cfg, p, Some(dir));
            logs.push(p);
        }
        decorate_logs(level, random, &logs, &cfg.log_decorators);
    }
    true
}
