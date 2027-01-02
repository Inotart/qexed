//! 26.4.1 原版配置特征：`lake`、`freeze_top_layer`、`monster_room`、
//! `random_neighbor_spread`、`underwater_magma`、`multiface_growth`。
//!
//! 算法逐条对照 `joined-26.4.1.jar` 官方映射字节码：
//! - `net.minecraft.world.level.levelgen.feature.LakeFeature#place`
//! - `net.minecraft.world.level.levelgen.feature.MonsterRoomFeature#place`
//! - `net.minecraft.world.level.levelgen.feature.FreezeTopLayerFeature`（内联于 feature 注册表）
//! - `net.minecraft.world.level.levelgen.feature.UnderwaterMagmaFeature#place`
//! - `net.minecraft.world.level.levelgen.feature.MultifaceGrowthFeature#place`

use serde_json::Value;

use crate::data::VanillaData;
use crate::decoration::level_view::{HeightmapType, LevelView, fluid_id_of_state, fluid_is_source};
use crate::decoration::predicates::{BlockPredicate, DIR_OFFSETS, HolderSet};
use crate::decoration::providers::IntProvider;
use crate::decoration::state_provider::BlockStateProvider;
use crate::error::{WorldError, WorldResult};
use crate::noise::random::WorldgenRandom;

#[derive(Debug)]
pub struct LakeConfig {
    pub fluid: BlockStateProvider,
    pub barrier: BlockStateProvider,
    pub can_place_feature: BlockPredicate,
    pub can_replace_with_air_or_fluid: BlockPredicate,
    pub can_replace_with_barrier: BlockPredicate,
}

fn provider(data: &VanillaData, v: &Value) -> WorldResult<BlockStateProvider> {
    BlockStateProvider::from_json(data, v)
}

fn pred(data: &VanillaData, v: Option<&Value>) -> WorldResult<BlockPredicate> {
    match v {
        Some(v) if !v.is_null() => BlockPredicate::from_json(data, v),
        _ => Ok(BlockPredicate::True),
    }
}

pub fn parse_lake(data: &VanillaData, config: &Value) -> WorldResult<LakeConfig> {
    Ok(LakeConfig {
        fluid: provider(
            data,
            config
                .get("fluid")
                .ok_or_else(|| WorldError::Data("lake missing fluid".into()))?,
        )?,
        barrier: provider(
            data,
            config
                .get("barrier")
                .ok_or_else(|| WorldError::Data("lake missing barrier".into()))?,
        )?,
        can_place_feature: pred(data, config.get("can_place_feature"))?,
        can_replace_with_air_or_fluid: pred(data, config.get("can_replace_with_air_or_fluid"))?,
        can_replace_with_barrier: pred(data, config.get("can_replace_with_barrier"))?,
    })
}

/// `Biome.shouldFreeze(level, pos, false)`：温度 < 0.15 的群系水面结冰。
fn biome_should_freeze(data: &VanillaData, biome: &str) -> bool {
    data.raw("biome", biome)
        .and_then(|v| v.get("temperature"))
        .and_then(Value::as_f64)
        .is_some_and(|temp| temp < 0.15)
}

/// `LakeFeature#place`（26.4.1 字节码）。
pub fn place_lake(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    cfg: &LakeConfig,
    cave_air: u32,
    ice: u32,
) -> bool {
    if pos.1 <= level.min_y() + 4 {
        return false;
    }
    let bx = pos.0 - 8;
    let by = pos.1 - 4;
    let bz = pos.2 - 8;
    let mut mask = [false; 2048];
    let radius_y = random.next_int_bound(4) + 4;
    for _ in 0..radius_y {
        let rx = random.next_double() * 6.0 + 3.0;
        let ry = random.next_double() * 4.0 + 2.0;
        let rz = random.next_double() * 6.0 + 3.0;
        let cx = random.next_double() * (16.0 - rx - 2.0) + 1.0 + rx / 2.0;
        let cy = random.next_double() * (8.0 - ry - 4.0) + 2.0 + ry / 2.0;
        let cz = random.next_double() * (16.0 - rz - 2.0) + 1.0 + rz / 2.0;
        for x in 1..15 {
            for z in 1..15 {
                for y in 1..7 {
                    let dx = (x as f64 - cx) / (rx / 2.0);
                    let dy = (y as f64 - cy) / (ry / 2.0);
                    let dz = (z as f64 - cz) / (rz / 2.0);
                    if dx * dx + dy * dy + dz * dz < 1.0 {
                        mask[(x * 16 + z) * 8 + y] = true;
                    }
                }
            }
        }
    }
    let fluid_state = cfg.fluid.get_state(level, random, bx, by, bz);
    // 校验环：y>=4 不得覆盖液体，y<4 必须实心，且满足 can_place_feature。
    let neighbors = [
        (1, 0, 0),
        (-1, 0, 0),
        (0, 1, 0),
        (0, -1, 0),
        (0, 0, 1),
        (0, 0, -1),
    ];
    let any_neighbor = |mask: &[bool; 2048], x: usize, z: usize, y: usize| -> bool {
        neighbors.iter().any(|&(dx, dy, dz)| {
            let nx = x as i32 + dx;
            let nz = z as i32 + dz;
            let ny = y as i32 + dy;
            if !(0..16).contains(&nx) || !(0..16).contains(&nz) || !(0..8).contains(&ny) {
                return false;
            }
            mask[(nx as usize * 16 + nz as usize) * 8 + ny as usize]
        })
    };
    for x in 0..16 {
        for z in 0..16 {
            for y in 0..8 {
                let inside = mask[(x * 16 + z) * 8 + y];
                if !inside && !any_neighbor(&mask, x, z, y) {
                    continue;
                }
                let px = bx + x as i32;
                let py = by + y as i32;
                let pz = bz + z as i32;
                let state = level.get_block(px, py, pz);
                if y >= 4 && (level.data().blocks.is_liquid(state)) {
                    return false;
                }
                if y < 4 && !level.data().blocks.is_solid(state) && state != fluid_state {
                    return false;
                }
                if !cfg.can_place_feature.test(level, px, py, pz) {
                    return false;
                }
            }
        }
    }
    // 主写入：mask 内部 y<4 放流体，y>=4 放 CAVE_AIR。
    for x in 0..16 {
        for z in 0..16 {
            for y in 0..8 {
                let idx = (x * 16 + z) * 8 + y;
                if !mask[idx] {
                    continue;
                }
                let px = bx + x as i32;
                let py = by + y as i32;
                let pz = bz + z as i32;
                if !cfg.can_replace_with_air_or_fluid.test(level, px, py, pz) {
                    continue;
                }
                let is_air_pocket = y >= 4;
                level.set_block(
                    px,
                    py,
                    pz,
                    if is_air_pocket { cave_air } else { fluid_state },
                );
            }
        }
    }
    // 外围屏障壳：仅与 mask 相邻的一圈，y<4 或 50% 概率（y>=4）。
    let barrier_state = cfg.barrier.get_state(level, random, bx, by, bz);
    for x in 0..16 {
        for z in 0..16 {
            for y in 0..8 {
                if mask[(x * 16 + z) * 8 + y] || !any_neighbor(&mask, x, z, y) {
                    continue;
                }
                if y >= 4 && random.next_int_bound(2) != 0 {
                    continue;
                }
                let px = bx + x as i32;
                let py = by + y as i32;
                let pz = bz + z as i32;
                let state = level.get_block(px, py, pz);
                if !level.data().blocks.is_solid(state)
                    || !cfg.can_replace_with_barrier.test(level, px, py, pz)
                {
                    continue;
                }
                level.set_block(px, py, pz, barrier_state);
            }
        }
    }
    // 水面冻结：原版仅在流体状态为水（`FluidState.is(FluidTags.WATER)`）时，
    // 对 y=4 且生物群系 shouldFreeze 的格放冰。
    if fluid_id_of_state(level.data(), fluid_state) == "water" {
        for x in 0..16 {
            for z in 0..16 {
                let (px, py, pz) = (bx + x, by + 4, bz + z);
                let biome = level.biome_at(px, py, pz);
                if biome_should_freeze(level.data(), &biome)
                    && cfg.can_replace_with_air_or_fluid.test(level, px, py, pz)
                {
                    level.set_block(px, py, pz, ice);
                }
            }
        }
    }
    true
}

#[derive(Debug)]
pub struct RandomNeighborSpreadConfig {
    pub block: BlockStateProvider,
    pub accepted_neighbors: HolderSet,
    pub attempts: IntProvider,
    pub xz_offset: IntProvider,
    pub y_offset: IntProvider,
    pub can_replace: BlockPredicate,
}

pub fn parse_random_neighbor_spread(
    data: &VanillaData,
    config: &Value,
) -> WorldResult<RandomNeighborSpreadConfig> {
    Ok(RandomNeighborSpreadConfig {
        block: provider(
            data,
            config
                .get("block")
                .ok_or_else(|| WorldError::Data("random_neighbor_spread missing block".into()))?,
        )?,
        accepted_neighbors: HolderSet::from_json(config.get("accepted_neighbors").ok_or_else(
            || WorldError::Data("random_neighbor_spread missing accepted_neighbors".into()),
        )?)?,
        attempts: IntProvider::from_json(
            config.get("attempts").ok_or_else(|| {
                WorldError::Data("random_neighbor_spread missing attempts".into())
            })?,
        )?,
        xz_offset: IntProvider::from_json(
            config.get("xz_offset").ok_or_else(|| {
                WorldError::Data("random_neighbor_spread missing xz_offset".into())
            })?,
        )?,
        y_offset: IntProvider::from_json(
            config.get("y_offset").ok_or_else(|| {
                WorldError::Data("random_neighbor_spread missing y_offset".into())
            })?,
        )?,
        can_replace: pred(data, config.get("can_replace"))?,
    })
}

/// `RandomNeighborSpreadFeature#place`（26.4.1 字节码）。
pub fn place_random_neighbor_spread(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    cfg: &RandomNeighborSpreadConfig,
) -> bool {
    let block_state = cfg.block.get_state(level, random, pos.0, pos.1, pos.2);
    level.set_block(pos.0, pos.1, pos.2, block_state);
    let dirs = [
        (1, 0, 0),
        (-1, 0, 0),
        (0, 1, 0),
        (0, -1, 0),
        (0, 0, 1),
        (0, 0, -1),
    ];
    let attempts = cfg.attempts.sample(random);
    for _ in 0..attempts {
        let dx = cfg.xz_offset.sample(random);
        let dy = cfg.y_offset.sample(random);
        let dz = cfg.xz_offset.sample(random);
        let (cx, cy, cz) = (pos.0 + dx, pos.1 + dy, pos.2 + dz);
        if !cfg.can_replace.test(level, cx, cy, cz) {
            continue;
        }
        let mut accepted = 0;
        for (nx, ny, nz) in dirs {
            let name = level
                .data()
                .blocks
                .name(level.get_block(cx + nx, cy + ny, cz + nz));
            if cfg
                .accepted_neighbors
                .matches(name, &level.data().block_tags)
            {
                accepted += 1;
                if accepted > 1 {
                    break;
                }
            }
        }
        if accepted == 1 {
            level.set_block(cx, cy, cz, block_state);
        }
    }
    true
}

/// `MonsterRoomFeature#place`（26.4.1 字节码，地牢主体挖掘与砌墙）。
///
/// 限制：`LevelView` 无方块实体写入接口，因此箱子战利品表与刷怪笼实体类型 NBT
/// 暂不写入；房间几何、空腔数约束、圆石/苔石替换与 chest/spawner 摆放按原版执行。
pub fn place_monster_room(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    air: u32,
    cobblestone: u32,
    mossy_cobblestone: u32,
    chest: u32,
    spawner: u32,
) -> bool {
    let half_x = random.next_int_bound(2) + 2;
    let (x0, x1) = (-half_x - 1, half_x + 1);
    let half_z = random.next_int_bound(2) + 2;
    let (z0, z1) = (-half_z - 1, half_z + 1);
    let (y0, y1) = (-1, 4);
    let is_wall =
        |x: i32, y: i32, z: i32| x == x0 || x == x1 || y == y0 || y == y1 || z == z0 || z == z1;
    let mut air_count = 0;
    for x in x0..=x1 {
        for y in y0..=y1 {
            for z in z0..=z1 {
                let (px, py, pz) = (pos.0 + x, pos.1 + y, pos.2 + z);
                if is_wall(x, y, z) {
                    if !level.data().blocks.is_solid(level.get_block(px, py, pz)) {
                        return false;
                    }
                } else if level.is_empty_block(px, py, pz) && level.is_empty_block(px, py + 1, pz) {
                    air_count += 1;
                }
            }
        }
    }
    if !(1..=5).contains(&air_count) {
        return false;
    }
    // 主循环：先挖空腔与顶壁，再按原版随机替换苔石/圆石。
    for x in x0..=x1 {
        for y in (y0..=3).rev() {
            for z in z0..=z1 {
                let (px, py, pz) = (pos.0 + x, pos.1 + y, pos.2 + z);
                let state = level.get_block(px, py, pz);
                if is_wall(x, y, z) {
                    if py > level.min_y() + 1
                        && level
                            .data()
                            .blocks
                            .is_solid(level.get_block(px, py - 1, pz))
                    {
                        level.set_block(px, py, pz, air);
                    }
                } else if !level.data().blocks.is_solid(state) && state != chest {
                    let replace = if random.next_int_bound(2) == 0 {
                        mossy_cobblestone
                    } else {
                        cobblestone
                    };
                    level.set_block(px, py, pz, replace);
                } else if state != chest && state != spawner {
                    level.set_block(px, py, pz, air);
                }
            }
        }
    }
    // 箱子与刷怪笼块（原版房间内随机选择空位）。
    let cx = pos.0 + random.next_int_bound(half_x * 2 + 1) - half_x;
    let cz = pos.2 + random.next_int_bound(half_z * 2 + 1) - half_z;
    let cy = pos.1 - 1;
    let dirs = [(1, 0), (-1, 0), (0, 1), (0, -1)];
    for &(dx, dz) in &dirs {
        if level
            .data()
            .blocks
            .is_solid(level.get_block(cx + dx, cy, cz + dz))
        {
            level.set_block(cx, cy, cz, chest);
            level.set_block(cx + dx, cy + 1, cz + dz, spawner);
            return true;
        }
    }
    true
}

/// `FreezeTopLayerFeature`：海平面附近地表水冻结为冰。
pub fn place_freeze_top_layer(
    level: &mut dyn LevelView,
    origin: (i32, i32, i32),
    water: u32,
    ice: u32,
) -> bool {
    let sea = level.sea_level();
    for lx in 0..16 {
        for lz in 0..16 {
            let (px, pz) = (origin.0 + lx, origin.2 + lz);
            let y = level.get_height(HeightmapType::WorldSurfaceWg, px, pz) - 1;
            if y < sea || y >= sea + 6 {
                continue;
            }
            if level.get_block(px, y, pz) == water {
                level.set_block(px, y, pz, ice);
            }
        }
    }
    true
}

// ---------------------------------------------------------------------------
// UnderwaterMagmaFeature (26.4.1)
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub struct UnderwaterMagmaConfig {
    pub floor_search_range: i32,
    pub placement_radius_around_floor: i32,
    pub placement_probability_per_valid_position: f32,
}

pub fn parse_underwater_magma(config: &Value) -> WorldResult<UnderwaterMagmaConfig> {
    let range_i = |key: &str, min: i32, max: i32| -> WorldResult<i32> {
        let v = config
            .get(key)
            .and_then(Value::as_i64)
            .ok_or_else(|| WorldError::Data(format!("underwater_magma missing {key}")))?
            as i32;
        if !(min..=max).contains(&v) {
            return Err(WorldError::Data(format!(
                "underwater_magma {key}={v} outside [{min}, {max}]"
            )));
        }
        Ok(v)
    };
    let probability = config
        .get("placement_probability_per_valid_position")
        .and_then(Value::as_f64)
        .ok_or_else(|| {
            WorldError::Data(
                "underwater_magma missing placement_probability_per_valid_position".into(),
            )
        })? as f32;
    if !(0.0..=1.0).contains(&probability) {
        return Err(WorldError::Data(format!(
            "underwater_magma placement_probability_per_valid_position={probability} outside [0, 1]"
        )));
    }
    Ok(UnderwaterMagmaConfig {
        floor_search_range: range_i("floor_search_range", 0, 512)?,
        placement_radius_around_floor: range_i("placement_radius_around_floor", 0, 64)?,
        placement_probability_per_valid_position: probability,
    })
}

/// `BlockState.is(Blocks.WATER)`：只匹配 `minecraft:water` 方块（不含水logged）。
fn is_water_block(data: &crate::data::VanillaData, state: u32) -> bool {
    data.blocks.name(state) == "minecraft:water"
}

fn is_water_or_air(data: &crate::data::VanillaData, state: u32) -> bool {
    is_water_block(data, state) || data.blocks.is_air(state)
}

/// `UnderwaterMagmaFeature#isVisibleFromOutside`。
///
/// 限制：`LevelView` 只导出 `isCollisionShapeFullBlock`（physics bit4），没有逐面
/// `getFaceOcclusionShape` 数据。默认 `getOcclusionShape` 与碰撞形状一致，故以
/// `collision_full_block` 近似；对玻璃/树叶等「碰撞满格但遮挡形状为空」的方块
/// 会与原版有偏差（原版视为可见、允许放岩浆块，此处视为不可见）。
fn is_visible_from_outside(data: &crate::data::VanillaData, state: u32) -> bool {
    !data.blocks.collision_full_block(state)
}

/// `Column.scanDirection`（26.4.1）：从 `origin_y` 起沿 `dir_y` 最多检查
/// `range` 格，前 `range - 1` 格必须 `!WATER`，末格必须是 `WATER`。
fn column_scan_direction(
    level: &dyn LevelView,
    x: i32,
    origin_y: i32,
    z: i32,
    range: i32,
    dir_y: i32,
) -> Option<i32> {
    let steps = (range - 1).max(0);
    for step in 0..steps {
        let y = origin_y + step * dir_y;
        if is_water_block(level.data(), level.get_block(x, y, z)) {
            return None;
        }
    }
    let end_y = origin_y + steps * dir_y;
    if is_water_block(level.data(), level.get_block(x, end_y, z)) {
        Some(end_y)
    } else {
        None
    }
}

/// `UnderwaterMagmaFeature#getFloorY`（`Column.scan(...).map(Column::getFloor)`）。
fn underwater_magma_floor_y(
    level: &dyn LevelView,
    pos: (i32, i32, i32),
    range: i32,
) -> Option<i32> {
    if is_water_block(level.data(), level.get_block(pos.0, pos.1, pos.2)) {
        return None;
    }
    let ceiling = column_scan_direction(level, pos.0, pos.1, pos.2, range, 1);
    let down = column_scan_direction(level, pos.0, pos.1, pos.2, range, -1);
    match (down, ceiling) {
        // Column.create(floor, ceiling) -> Range(floor, ceiling) / above(floor) / below(ceiling)
        (Some(f), Some(c)) if c > f => Some(f),
        (Some(f), None) => Some(f + 1), // Column.above(f).getFloor() == f + 1
        // Column.below(c).getFloor() 与 Column.line().getFloor() 均为 empty
        _ => None,
    }
}

/// `UnderwaterMagmaFeature#isValidPlacement`。
fn underwater_magma_valid_placement(level: &dyn LevelView, x: i32, y: i32, z: i32) -> bool {
    let data = level.data();
    if is_water_or_air(data, level.get_block(x, y, z)) {
        return false;
    }
    // pos.below() 的 UP 面必须被完全遮挡
    if is_visible_from_outside(data, level.get_block(x, y - 1, z)) {
        return false;
    }
    // 四个水平邻居朝向 growth 位置的面必须被完全遮挡
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        if is_visible_from_outside(data, level.get_block(x + dx, y, z + dz)) {
            return false;
        }
    }
    true
}

/// `UnderwaterMagmaFeature#place`（26.4.1 字节码）。
pub fn place_underwater_magma(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    cfg: &UnderwaterMagmaConfig,
    magma_block: u32,
) -> bool {
    let Some(floor_y) = underwater_magma_floor_y(level, pos, cfg.floor_search_range) else {
        return false;
    };
    let r = cfg.placement_radius_around_floor;
    // BlockPos.betweenClosedStream 的迭代顺序：x 最内、y 次之、z 最外。
    let mut placed = 0;
    for z in (pos.2 - r)..=(pos.2 + r) {
        for y in (floor_y - r)..=(floor_y + r) {
            for x in (pos.0 - r)..=(pos.0 + r) {
                if random.next_float() >= cfg.placement_probability_per_valid_position {
                    continue;
                }
                if !underwater_magma_valid_placement(level, x, y, z) {
                    continue;
                }
                level.set_block(x, y, z, magma_block);
                placed += 1;
            }
        }
    }
    placed > 0
}

// ---------------------------------------------------------------------------
// MultifaceGrowthFeature (26.4.1)
// ---------------------------------------------------------------------------

/// 方向索引与 `DIR_OFFSETS` 一致（0=down,1=up,2=north,3=south,4=west,5=east），
/// `dir ^ 1` 即 `Direction.getOpposite()`，`dir / 2` 即 `Direction.Axis` 的 Y/Z/X。
const FACE_PROPS: [&str; 6] = ["down", "up", "north", "south", "west", "east"];

#[derive(Debug)]
pub struct MultifaceGrowthConfig {
    pub block_name: String,
    /// 默认状态（所有面布尔属性为 false，waterlogged=false）。
    pub default_state: u32,
    /// `SculkVeinBlock` 使用专用 `SculkVeinSpreaderConfig`。
    pub sculk_vein: bool,
    pub search_range: i32,
    pub can_place_on_floor: bool,
    pub can_place_on_ceiling: bool,
    pub can_place_on_wall: bool,
    pub chance_of_spreading: f32,
    pub can_be_placed_on: HolderSet,
}

pub fn parse_multiface_growth(
    data: &crate::data::VanillaData,
    config: &Value,
) -> WorldResult<MultifaceGrowthConfig> {
    let block_name = config
        .get("block")
        .and_then(Value::as_str)
        .ok_or_else(|| WorldError::Data("multiface_growth missing block".into()))?
        .to_string();
    let class =
        data.blocks
            .class_name(data.blocks.default_state(&block_name).ok_or_else(|| {
                WorldError::Data(format!("multiface_growth unknown block {block_name}"))
            })?);
    // CODEC 的 validateBlock：仅 MultifaceSpreadeableBlock 子类有效（26.4.1 中为
    // GlowLichenBlock 与 SculkVeinBlock；resin_clump 是纯 MultifaceBlock，无 spreader）。
    let sculk_vein = match class {
        "GlowLichenBlock" => false,
        "SculkVeinBlock" => true,
        other => {
            return Err(WorldError::Unsupported(format!(
                "multiface_growth block {block_name} is {other}, not MultifaceSpreadeableBlock"
            )));
        }
    };
    let default_state = data.blocks.default_state(&block_name).unwrap();
    let bool_field =
        |key: &str| -> bool { config.get(key).and_then(Value::as_bool).unwrap_or(false) };
    let search_range = config
        .get("search_range")
        .and_then(Value::as_i64)
        .unwrap_or(10) as i32;
    if !(1..=64).contains(&search_range) {
        return Err(WorldError::Data(format!(
            "multiface_growth search_range={search_range} outside [1, 64]"
        )));
    }
    let chance_of_spreading = config
        .get("chance_of_spreading")
        .and_then(Value::as_f64)
        .unwrap_or(0.5) as f32;
    if !(0.0..=1.0).contains(&chance_of_spreading) {
        return Err(WorldError::Data(format!(
            "multiface_growth chance_of_spreading={chance_of_spreading} outside [0, 1]"
        )));
    }
    let can_be_placed_on =
        HolderSet::from_json(config.get("can_be_placed_on").ok_or_else(|| {
            WorldError::Data("multiface_growth missing can_be_placed_on".into())
        })?)?;
    Ok(MultifaceGrowthConfig {
        block_name,
        default_state,
        sculk_vein,
        search_range,
        can_place_on_floor: bool_field("can_place_on_floor"),
        can_place_on_ceiling: bool_field("can_place_on_ceiling"),
        can_place_on_wall: bool_field("can_place_on_wall"),
        chance_of_spreading,
        can_be_placed_on,
    })
}

/// `MultifaceSpreader.spreadFromFaceTowardDirection` 的三种 SpreadType 之一。
#[derive(Clone, Copy)]
enum SpreadType {
    SamePosition,
    SamePlane,
    WrapAround,
}
const SPREAD_ORDER: [SpreadType; 3] = [
    SpreadType::SamePosition,
    SpreadType::SamePlane,
    SpreadType::WrapAround,
];

/// `Util.shuffle`（Fisher-Yates 从尾到头，与 Java `nextInt(i+1)` 调用序列一致）。
fn shuffled(mut list: Vec<usize>, random: &mut WorldgenRandom) -> Vec<usize> {
    let mut i = list.len();
    while i > 1 {
        let j = random.next_int_bound(i as i32) as usize;
        i -= 1;
        list.swap(i, j);
    }
    list
}

/// `MultifaceGrowthFeature#validDirections`。
fn multiface_valid_directions(cfg: &MultifaceGrowthConfig) -> Vec<usize> {
    let mut dirs = Vec::with_capacity(6);
    if cfg.can_place_on_ceiling {
        dirs.push(1); // UP
    }
    if cfg.can_place_on_floor {
        dirs.push(0); // DOWN
    }
    if cfg.can_place_on_wall {
        // Direction.Plane.HORIZONTAL = NORTH, EAST, SOUTH, WEST
        dirs.extend_from_slice(&[2, 5, 3, 4]);
    }
    dirs
}

/// `MultifaceBlock.hasFace`。
fn has_face(data: &crate::data::VanillaData, state: u32, dir: usize) -> bool {
    data.blocks
        .prop_bool(state, FACE_PROPS[dir])
        .unwrap_or(false)
}

/// `MultifaceBlock.canAttachTo(level, direction, pos.relative(direction), state)`。
///
/// 26.4.1 原版字节码为两个析取：
/// `Block.isFaceFull(state.getBlockSupportShape(level, pos), direction.getOpposite())
///  || Block.isFaceFull(state.getCollisionShape(level, pos), direction.getOpposite())`。
/// 物理标志 `faceSturdy` 对应第一项；`collisionFullBlock` 对应第二项在整方块
/// 碰撞形状下的情形（树叶/ chorus_flower 等 supportShape 为空但碰撞形状为整方块，
/// 此前仅用 `isFaceSturdy` 会漏判，导致 glow_lichen / sculk_vein 附着位置偏移并
/// 进一步造成 BlockLight 差异）。
fn multiface_can_attach(level: &dyn LevelView, x: i32, y: i32, z: i32, dir: usize) -> bool {
    let off = DIR_OFFSETS[dir];
    let neighbor = level.get_block(x + off[0], y + off[1], z + off[2]);
    let data = level.data();
    data.blocks.is_face_sturdy(neighbor, dir ^ 1)
        || data.blocks.collision_full_block(neighbor)
}

/// `MultifaceBlock#getStateForPlacement(BlockState, BlockGetter, BlockPos, Direction)`。
fn multiface_state_for_placement(
    level: &dyn LevelView,
    cfg: &MultifaceGrowthConfig,
    x: i32,
    y: i32,
    z: i32,
    current: u32,
    dir: usize,
) -> Option<u32> {
    let data = level.data();
    if !multiface_can_attach(level, x, y, z, dir) {
        return None;
    }
    let same_block = is_same_block(data, current, &cfg.block_name);
    if same_block && has_face(data, current, dir) {
        return None;
    }
    let base = if same_block {
        current
    } else if fluid_id_of_state(data, current) == "water" && fluid_is_source(data, current) {
        data.blocks
            .with_property(cfg.default_state, "waterlogged", "true")
    } else {
        cfg.default_state
    };
    Some(data.blocks.with_property(base, FACE_PROPS[dir], "true"))
}

/// `MultifaceSpreader.DefaultSpreaderConfig#canSpreadInto` 与
/// `SculkVeinBlock$SculkVeinSpreaderConfig#stateCanBeReplaced`。
fn multiface_can_spread_into(
    level: &dyn LevelView,
    cfg: &MultifaceGrowthConfig,
    origin: (i32, i32, i32),
    target: (i32, i32, i32),
    face: usize,
) -> Option<u32> {
    let data = level.data();
    let existing = level.get_block(target.0, target.1, target.2);
    let off = DIR_OFFSETS[face];
    if cfg.sculk_vein {
        let support = level.get_block(target.0 + off[0], target.1 + off[1], target.2 + off[2]);
        if matches!(
            data.blocks.name(support),
            "minecraft:sculk" | "minecraft:sculk_catalyst" | "minecraft:moving_piston"
        ) {
            return None;
        }
        let dist =
            (origin.0 - target.0).abs() + (origin.1 - target.1).abs() + (origin.2 - target.2).abs();
        if dist == 2 {
            let opp = DIR_OFFSETS[face ^ 1];
            let check = (origin.0 + opp[0], origin.1 + opp[1], origin.2 + opp[2]);
            if data
                .blocks
                .is_face_sturdy(level.get_block(check.0, check.1, check.2), face)
            {
                return None;
            }
        }
        let fluid = fluid_id_of_state(data, existing);
        if fluid != "empty" && !(fluid == "water" && fluid_is_source(data, existing)) {
            return None;
        }
        if data
            .block_tags
            .contains("minecraft:fire", data.blocks.name(existing))
        {
            return None;
        }
    }
    let default_replacable = data.blocks.is_air(existing)
        || is_same_block(data, existing, &cfg.block_name)
        || (is_water_block(data, existing) && fluid_is_source(data, existing));
    if !(default_replacable || (cfg.sculk_vein && data.blocks.can_be_replaced(existing))) {
        return None;
    }
    multiface_state_for_placement(level, cfg, target.0, target.1, target.2, existing, face)
}

/// `MultifaceSpreader#spreadFromFaceTowardRandomDirection`（26.4.1）。
fn multiface_spread_from_face(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    cfg: &MultifaceGrowthConfig,
    pos: (i32, i32, i32),
    state: u32,
    face: usize,
) -> bool {
    let data = level.data();
    // SculkVeinSpreaderConfig.isOtherBlockValidAsSource 对 sculk_vein 返回 false，
    // 因此与默认配置一样要求源状态同时具备 face 与 target_dir 两个面。
    let other_valid_source = cfg.sculk_vein && !is_same_block(data, state, &cfg.block_name);
    for target_dir in shuffled(vec![0, 1, 2, 3, 4, 5], random) {
        if target_dir / 2 == face / 2 {
            continue;
        }
        if !other_valid_source
            && !(has_face(data, state, face) && has_face(data, state, target_dir))
        {
            continue;
        }
        let t_off = DIR_OFFSETS[target_dir];
        let f_off = DIR_OFFSETS[face];
        for spread_type in SPREAD_ORDER {
            let (target, spread_face) = match spread_type {
                SpreadType::SamePosition => (pos, target_dir),
                SpreadType::SamePlane => {
                    ((pos.0 + t_off[0], pos.1 + t_off[1], pos.2 + t_off[2]), face)
                }
                SpreadType::WrapAround => (
                    (
                        pos.0 + t_off[0] + f_off[0],
                        pos.1 + t_off[1] + f_off[1],
                        pos.2 + t_off[2] + f_off[2],
                    ),
                    target_dir ^ 1,
                ),
            };
            if let Some(new_state) = multiface_can_spread_into(level, cfg, pos, target, spread_face)
            {
                level.set_block(target.0, target.1, target.2, new_state);
                return true;
            }
        }
    }
    false
}

/// `MultifaceGrowthFeature#placeGrowthIfPossible`（26.4.1）。
#[allow(clippy::too_many_arguments)]
fn multiface_place_growth_if_possible(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    cfg: &MultifaceGrowthConfig,
    pos: (i32, i32, i32),
    current: u32,
    dirs: &[usize],
) -> bool {
    for &dir in dirs {
        let off = DIR_OFFSETS[dir];
        let neighbor = level.get_block(pos.0 + off[0], pos.1 + off[1], pos.2 + off[2]);
        if !cfg
            .can_be_placed_on
            .matches(level.data().blocks.name(neighbor), &level.data().block_tags)
        {
            continue;
        }
        let Some(new_state) =
            multiface_state_for_placement(level, cfg, pos.0, pos.1, pos.2, current, dir)
        else {
            // 原版 `MultifaceGrowthFeature#placeGrowthIfPossible` 在
            // `getStateForPlacement(...) == null` 时立即返回 false（而非继续遍历方向）。
            return false;
        };
        level.set_block(pos.0, pos.1, pos.2, new_state);
        // `ChunkAccess.markPosForPostProcessing` 仅用于水logged 流体计划刻，
        // LevelView 无 chunk 后处理队列，静态世界生成无需此步骤。
        if random.next_float() < cfg.chance_of_spreading {
            multiface_spread_from_face(level, random, cfg, pos, new_state, dir);
        }
        return true;
    }
    false
}

/// 按方块基名比对（忽略方块状态属性），对应原版 `BlockState.is(Block)`。
fn is_same_block(data: &crate::data::VanillaData, state: u32, base: &str) -> bool {
    data.blocks.name(state).split('[').next().unwrap_or("") == base
}

/// `MultifaceGrowthFeature#place`（26.4.1 字节码）。
pub fn place_multiface_growth(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    cfg: &MultifaceGrowthConfig,
) -> bool {
    let initial = level.get_block(pos.0, pos.1, pos.2);
    if !is_water_or_air(level.data(), initial) {
        return false;
    }
    let dirs = shuffled(multiface_valid_directions(cfg), random);
    if multiface_place_growth_if_possible(level, random, cfg, pos, initial, &dirs) {
        return true;
    }
    for &dir in &dirs {
        let other_dirs: Vec<usize> = shuffled(
            multiface_valid_directions(cfg)
                .into_iter()
                .filter(|&d| d != (dir ^ 1))
                .collect(),
            random,
        );
        let off = DIR_OFFSETS[dir];
        // `BlockPos.MutableBlockPos.setWithOffset(pos, dir)` 每轮都从 pos 出发，
        // 即依次访问 pos + (i + 1) * dir。
        for step in 1..=cfg.search_range {
            let cur = (
                pos.0 + off[0] * step,
                pos.1 + off[1] * step,
                pos.2 + off[2] * step,
            );
            let state = level.get_block(cur.0, cur.1, cur.2);
            if !is_water_or_air(level.data(), state)
                && !is_same_block(level.data(), state, &cfg.block_name)
            {
                break;
            }
            if multiface_place_growth_if_possible(level, random, cfg, cur, state, &other_dirs) {
                return true;
            }
        }
    }
    false
}
