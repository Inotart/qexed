//! 26.4.1 原版配置特征：`end_island`、`end_spike`、`end_platform`、
//! `end_gateway`、`chorus_plant`、`void_start_platform`。
//!
//! 算法逐条对照 `joined-26.4.1.jar` 官方映射字节码：
//! - `net.minecraft.world.level.levelgen.feature.EndIslandFeature#place`
//! - `net.minecraft.world.level.levelgen.feature.EndSpikeFeature#place` /
//!   `placeSpike` / `EndSpikeFeature$SpikeCacheLoader#load`
//! - `net.minecraft.world.level.levelgen.feature.EndPlatformFeature#place` /
//!   `createEndPlatform`
//! - `net.minecraft.world.level.levelgen.feature.EndGatewayFeature#place`
//! - `net.minecraft.world.level.levelgen.feature.ChorusPlantFeature#place` +
//!   `ChorusFlowerBlock#generatePlant` / `growTreeRecursive` /
//!   `ChorusPlantBlock#getStateWithConnections`
//! - `net.minecraft.world.level.levelgen.feature.VoidStartPlatformFeature#place`
//!
//! 适配说明：
//! - 原版 `EndSpikeFeature.getSpikesForLevel` 通过 `WorldGenLevel.getSeed()`
//!   生成 10 根黑曜石柱；`LevelView` 未暴露世界种子，因此 `place_end_spike`
//!   显式接收 `level_seed` 参数（调用方传入 `Region.seed`）。
//! - `LevelView` 没有方块实体/实体写入接口：`end_gateway` 只写入方块状态，
//!   不写 `TheEndGatewayBlockEntity` 的 `exit_pos` / `exact_exit`；`end_spike`
//!   不生成末影水晶实体，但为保持随机序列一致仍消费原版 `snapTo` 的
//!   `nextFloat()`。配置中的 `exit`、`exact`、`crystal_invulnerable`、
//!   `crystal_beam_target` 均如实解析并保留在配置结构里。
//! - `end_spike` 的火方块按原版 `BaseFireBlock.getState` 语义放置：紧邻其下
//!   已放置基岩，因此非灵魂火基座且顶面坚固，得到默认 `fire` 状态。

use serde_json::Value;

use crate::data::VanillaData;
use crate::decoration::level_view::LevelView;
use crate::error::{WorldError, WorldResult};
use crate::noise::random::{RandomSource, WorldgenRandom};

const END_STONE: &str = "minecraft:end_stone";
const OBSIDIAN: &str = "minecraft:obsidian";
const AIR: &str = "minecraft:air";
const BEDROCK: &str = "minecraft:bedrock";
const FIRE: &str = "minecraft:fire";
const SOUL_FIRE: &str = "minecraft:soul_fire";
const END_GATEWAY: &str = "minecraft:end_gateway";
const IRON_BARS: &str = "minecraft:iron_bars";
const COBBLESTONE: &str = "minecraft:cobblestone";
const STONE: &str = "minecraft:stone";
const CHORUS_PLANT: &str = "minecraft:chorus_plant";
const CHORUS_FLOWER: &str = "minecraft:chorus_flower";
const TAG_SOUL_FIRE_BASE: &str = "minecraft:soul_fire_base_blocks";
const TAG_SUPPORTS_CHORUS_PLANT: &str = "minecraft:supports_chorus_plant";

/// `Direction.Plane.HORIZONTAL` 的迭代顺序：NORTH, EAST, SOUTH, WEST。
const HORIZONTAL: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn data_err(msg: impl Into<String>) -> WorldError {
    WorldError::Data(msg.into())
}

fn default_state(level: &dyn LevelView, name: &str) -> u32 {
    level.data().blocks.default_state(name).unwrap_or(0)
}

fn parse_block_pos(v: &Value, ctx: &str) -> WorldResult<(i32, i32, i32)> {
    let arr = v
        .as_array()
        .ok_or_else(|| data_err(format!("{ctx} must be an int array [x, y, z]")))?;
    if arr.len() != 3 {
        return Err(data_err(format!(
            "{ctx} must contain exactly 3 ints, got {}",
            arr.len()
        )));
    }
    let mut out = [0i32; 3];
    for (i, item) in arr.iter().enumerate() {
        let n = item
            .as_i64()
            .ok_or_else(|| data_err(format!("{ctx}[{i}] must be an integer")))?;
        out[i] = n as i32;
    }
    Ok((out[0], out[1], out[2]))
}

fn optional_i32(obj: &Value, key: &str, default: i32, ctx: &str) -> WorldResult<i32> {
    match obj.get(key) {
        Some(v) if !v.is_null() => v
            .as_i64()
            .map(|n| n as i32)
            .ok_or_else(|| data_err(format!("{ctx}.{key} must be an integer"))),
        _ => Ok(default),
    }
}

fn optional_bool(obj: &Value, key: &str, default: bool, ctx: &str) -> WorldResult<bool> {
    match obj.get(key) {
        Some(v) if !v.is_null() => v
            .as_bool()
            .ok_or_else(|| data_err(format!("{ctx}.{key} must be a boolean"))),
        _ => Ok(default),
    }
}

// ---------------------------------------------------------------------------
// end_island
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
pub struct EndIslandConfig;

pub fn parse_end_island(_data: &VanillaData, _config: &Value) -> WorldResult<EndIslandConfig> {
    Ok(EndIslandConfig)
}

/// `EndIslandFeature#place`（26.4.1 字节码）。
///
/// 以整数格为单位生成逐层收缩的圆盘：每层半径为 `f32`，比较
/// `(float)(dx*dx + dz*dz) <= (radius + 1.0F) * (radius + 1.0F)`。
pub fn place_end_island(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    _cfg: &EndIslandConfig,
) -> bool {
    let end_stone = default_state(level, END_STONE);
    let mut radius = random.next_int_bound(3) as f32 + 4.0f32;
    let mut y_offset = 0i32;
    while radius > 0.5f32 {
        let min_x = (-radius).floor() as i32; // Mth.floor(-radius)
        let max_x = radius.ceil() as i32; // Mth.ceil(radius)
        let min_z = (-radius).floor() as i32;
        let max_z = radius.ceil() as i32;
        let limit = (radius + 1.0f32) * (radius + 1.0f32);
        for dx in min_x..=max_x {
            for dz in min_z..=max_z {
                let dist = (dx * dx + dz * dz) as f32;
                if dist <= limit {
                    level.set_block(pos.0 + dx, pos.1 + y_offset, pos.2 + dz, end_stone);
                }
            }
        }
        radius -= random.next_int_bound(2) as f32 + 0.5f32;
        y_offset -= 1;
    }
    true
}

// ---------------------------------------------------------------------------
// end_spike
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndSpike {
    pub center_x: i32,
    pub center_z: i32,
    pub radius: i32,
    pub height: i32,
    pub guarded: bool,
}

impl EndSpike {
    /// `EndSpike#isCenterWithinChunk(BlockPos)`。
    fn is_center_within_chunk(&self, pos: (i32, i32, i32)) -> bool {
        (pos.0 >> 4) == (self.center_x >> 4) && (pos.2 >> 4) == (self.center_z >> 4)
    }
}

#[derive(Debug, Default)]
pub struct EndSpikeConfig {
    pub spikes: Vec<EndSpike>,
    pub crystal_invulnerable: bool,
    pub crystal_beam_target: Option<(i32, i32, i32)>,
}

pub fn parse_end_spike(_data: &VanillaData, config: &Value) -> WorldResult<EndSpikeConfig> {
    // EndSpikeFeature.CODEC: spikes（必填列表）、crystal_invulnerable（默认 false）、
    // crystal_beam_target（可选 BlockPos）。
    let spikes_arr = config
        .get("spikes")
        .ok_or_else(|| data_err("end_spike missing spikes"))?
        .as_array()
        .ok_or_else(|| data_err("end_spike spikes must be a list"))?;
    let mut spikes = Vec::with_capacity(spikes_arr.len());
    for (idx, item) in spikes_arr.iter().enumerate() {
        let ctx = format!("end_spike.spikes[{idx}]");
        if !item.is_object() {
            return Err(data_err(format!("{ctx} must be an object")));
        }
        spikes.push(EndSpike {
            center_x: optional_i32(item, "centerX", 0, &ctx)?,
            center_z: optional_i32(item, "centerZ", 0, &ctx)?,
            radius: optional_i32(item, "radius", 0, &ctx)?,
            height: optional_i32(item, "height", 0, &ctx)?,
            guarded: optional_bool(item, "guarded", false, &ctx)?,
        });
    }
    let crystal_invulnerable = optional_bool(config, "crystal_invulnerable", false, "end_spike")?;
    let crystal_beam_target = match config.get("crystal_beam_target") {
        Some(v) if !v.is_null() => Some(parse_block_pos(v, "end_spike.crystal_beam_target")?),
        _ => None,
    };
    Ok(EndSpikeConfig {
        spikes,
        crystal_invulnerable,
        crystal_beam_target,
    })
}

/// `EndSpikeFeature$SpikeCacheLoader#load`（26.4.1 字节码）。
///
/// `load(Long)` 接收的 key 是 `RandomSource.createThreadLocalInstance(levelSeed)
/// .nextLong() & 0xFFFFL`；内部再用 `RandomSource.createThreadLocalInstance(key)`
/// 对 `0..10` 做 `Util.toShuffledList`（从尾到头的 Fisher-Yates）。
pub fn get_spikes_for_level(seed: i64) -> Vec<EndSpike> {
    let mut seed_random = RandomSource::legacy(seed);
    let key = seed_random.next_long() & 0xFFFF;
    let mut shuffle_random = RandomSource::legacy(key);
    let mut order: Vec<i32> = (0..10).collect();
    let mut i = order.len();
    while i > 1 {
        let j = shuffle_random.next_int_bound(i as i32) as usize;
        i -= 1;
        order.swap(i, j);
    }
    let mut spikes = Vec::with_capacity(10);
    for index in 0..10usize {
        let angle = -std::f64::consts::PI + (std::f64::consts::PI / 10.0) * index as f64;
        // 字节码：Mth.floor(42.0 * cos(2.0 * angle))，sin 同理。
        let center_x = (42.0f64 * (2.0f64 * angle).cos()).floor() as i32;
        let center_z = (42.0f64 * (2.0f64 * angle).sin()).floor() as i32;
        let n = order[index];
        let radius = 2 + n / 3;
        let height = 76 + n * 3;
        let guarded = n == 1 || n == 2;
        spikes.push(EndSpike {
            center_x,
            center_z,
            radius,
            height,
            guarded,
        });
    }
    spikes
}

/// `EndSpikeFeature#placeSpike`（26.4.1 字节码）。
fn place_spike(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    spike: &EndSpike,
    _cfg: &EndSpikeConfig,
) {
    let radius = spike.radius;
    let obsidian = default_state(level, OBSIDIAN);
    let air = default_state(level, AIR);
    let min_x = spike.center_x - radius;
    let max_x = spike.center_x + radius;
    let min_z = spike.center_z - radius;
    let max_z = spike.center_z + radius;
    let min_y = level.min_y();
    let max_y = spike.height + 10;
    let limit = radius * radius + 1;
    // BlockPos.betweenClosed(...) 包含两端；distToLowCornerSqr(centerX, pos.y,
    // centerZ) 中 y 分量被 `pos.y - pos.y` 抵消，等价于水平圆柱距离。
    for x in min_x..=max_x {
        for y in min_y..=max_y {
            for z in min_z..=max_z {
                let dx = x as f64 - spike.center_x as f64;
                let dz = z as f64 - spike.center_z as f64;
                let dist_sq = dx * dx + dz * dz;
                if dist_sq <= limit as f64 && y < spike.height {
                    level.set_block(x, y, z, obsidian);
                } else if y > 65 {
                    level.set_block(x, y, z, air);
                }
            }
        }
    }
    if spike.guarded {
        for dx in -2..=2i32 {
            for dz in -2..=2i32 {
                for dy in 0..=3i32 {
                    let abs_x_2 = dx.abs() == 2;
                    let abs_z_2 = dz.abs() == 2;
                    let top = dy == 3;
                    if !(abs_x_2 || abs_z_2 || top) {
                        continue;
                    }
                    let x_ring = dx == -2 || dx == 2 || top;
                    let z_ring = dz == -2 || dz == 2 || top;
                    let state = level
                        .data()
                        .blocks
                        .state(
                            IRON_BARS,
                            &[
                                ("north", if x_ring && dz != -2 { "true" } else { "false" }),
                                ("south", if x_ring && dz != 2 { "true" } else { "false" }),
                                ("west", if z_ring && dx != -2 { "true" } else { "false" }),
                                ("east", if z_ring && dx != 2 { "true" } else { "false" }),
                            ],
                        )
                        .unwrap_or_else(|| default_state(level, IRON_BARS));
                    level.set_block(
                        spike.center_x + dx,
                        spike.height + dy,
                        spike.center_z + dz,
                        state,
                    );
                }
            }
        }
    }
    // 末影水晶位于 (centerX + 0.5, height + 1, centerZ + 0.5)，其 blockPosition
    // 为 (centerX, height + 1, centerZ)。
    let crystal_x = spike.center_x;
    let crystal_y = spike.height + 1;
    let crystal_z = spike.center_z;
    // LevelView 无实体接口：不生成 EndCrystal，但原版 snapTo 会消耗一次
    // random.nextFloat()（旋转角），这里保留该随机消耗以保持后续序列一致。
    let _ = random.next_float();
    level.set_block(
        crystal_x,
        crystal_y - 1,
        crystal_z,
        default_state(level, BEDROCK),
    );
    let below_name = level
        .data()
        .blocks
        .name(level.get_block(crystal_x, crystal_y - 1, crystal_z))
        .to_string();
    let fire_state = if level
        .data()
        .block_tags
        .contains(TAG_SOUL_FIRE_BASE, &below_name)
    {
        default_state(level, SOUL_FIRE)
    } else {
        default_state(level, FIRE)
    };
    level.set_block(crystal_x, crystal_y, crystal_z, fire_state);
}

/// `EndSpikeFeature#place`（26.4.1 字节码）。
///
/// `cfg.spikes` 非空时直接使用；否则按 `level_seed` 生成原版 10 根黑曜石柱。
pub fn place_end_spike(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    cfg: &EndSpikeConfig,
    level_seed: i64,
) -> bool {
    let generated;
    let spikes: &[EndSpike] = if cfg.spikes.is_empty() {
        generated = get_spikes_for_level(level_seed);
        &generated
    } else {
        &cfg.spikes
    };
    for spike in spikes {
        if spike.is_center_within_chunk(pos) {
            place_spike(level, random, spike, cfg);
        }
    }
    true
}

// ---------------------------------------------------------------------------
// end_platform
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
pub struct EndPlatformConfig;

pub fn parse_end_platform(_data: &VanillaData, _config: &Value) -> WorldResult<EndPlatformConfig> {
    Ok(EndPlatformConfig)
}

/// `EndPlatformFeature#createEndPlatform(ServerLevelAccessor, BlockPos, boolean)`。
///
/// 以 `pos` 为中心：y = pos.y - 1 放置 5×5 黑曜石，y = pos.y ..= pos.y + 2
/// 清空 5×5 空气；`state.is(targetBlock)` 按方块身份比较，已是目标方块时跳过。
pub fn create_end_platform(level: &mut dyn LevelView, pos: (i32, i32, i32), replace: bool) {
    let obsidian = default_state(level, OBSIDIAN);
    let air = default_state(level, AIR);
    let _ = replace; // 原版 replace=true 先 destroyBlock 再写入相同目标方块，最终状态一致。
    for dz in -2..=2i32 {
        for dx in -2..=2i32 {
            for dy in -1..3i32 {
                let (target_state, target_name) = if dy == -1 {
                    (obsidian, OBSIDIAN)
                } else {
                    (air, AIR)
                };
                let (px, py, pz) = (pos.0 + dx, pos.1 + dy, pos.2 + dz);
                let current = level.get_block(px, py, pz);
                if level.data().blocks.name(current) == target_name {
                    continue;
                }
                level.set_block(px, py, pz, target_state);
            }
        }
    }
}

/// `EndPlatformFeature#place`（26.4.1 字节码）。
pub fn place_end_platform(
    level: &mut dyn LevelView,
    pos: (i32, i32, i32),
    _cfg: &EndPlatformConfig,
) -> bool {
    create_end_platform(level, pos, false);
    true
}

// ---------------------------------------------------------------------------
// end_gateway
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
pub struct EndGatewayConfig {
    pub exit: Option<(i32, i32, i32)>,
    pub exact: bool,
}

pub fn parse_end_gateway(_data: &VanillaData, config: &Value) -> WorldResult<EndGatewayConfig> {
    // EndGatewayFeature.CODEC: exit（optional BlockPos）、exact（必填 bool）。
    let exact = config
        .get("exact")
        .and_then(Value::as_bool)
        .ok_or_else(|| data_err("end_gateway missing boolean exact"))?;
    let exit = match config.get("exit") {
        Some(v) if !v.is_null() => Some(parse_block_pos(v, "end_gateway.exit")?),
        _ => None,
    };
    Ok(EndGatewayConfig { exit, exact })
}

/// `EndGatewayFeature#place`（26.4.1 字节码）。
pub fn place_end_gateway(
    level: &mut dyn LevelView,
    _random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    _cfg: &EndGatewayConfig,
) -> bool {
    let data = level.data();
    let gateway = data.blocks.default_state(END_GATEWAY).unwrap_or(0);
    let air = data.blocks.default_state(AIR).unwrap_or(0);
    let bedrock = data.blocks.default_state(BEDROCK).unwrap_or(0);
    for x in (pos.0 - 1)..=(pos.0 + 1) {
        for y in (pos.1 - 2)..=(pos.1 + 2) {
            for z in (pos.2 - 1)..=(pos.2 + 1) {
                let is_x_center = x == pos.0;
                let is_y_center = y == pos.1;
                let is_z_center = z == pos.2;
                let is_vertical_edge2 = (y - pos.1).abs() == 2;
                let state = if is_x_center && is_y_center && is_z_center {
                    // 原版同时写入 TheEndGatewayBlockEntity 的 exit/exact；LevelView
                    // 无方块实体接口，此处仅放置方块状态。
                    gateway
                } else if is_y_center {
                    air
                } else if is_vertical_edge2 && is_x_center && is_z_center {
                    bedrock
                } else if (!is_x_center && !is_z_center) || is_vertical_edge2 {
                    air
                } else {
                    bedrock
                };
                level.set_block(x, y, z, state);
            }
        }
    }
    true
}

// ---------------------------------------------------------------------------
// chorus_plant
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
pub struct ChorusPlantConfig;

pub fn parse_chorus_plant(_data: &VanillaData, _config: &Value) -> WorldResult<ChorusPlantConfig> {
    Ok(ChorusPlantConfig)
}

/// `ChorusPlantBlock#getStateWithConnections`（26.4.1 字节码）。
fn chorus_state_with_connections(level: &dyn LevelView, pos: (i32, i32, i32), state: u32) -> u32 {
    let data = level.data();
    let block_name = data.blocks.name(state).to_string();
    let connects = |nx: i32, ny: i32, nz: i32, allow_support_tag: bool| -> bool {
        let neighbor = level.get_block(nx, ny, nz);
        let name = data.blocks.name(neighbor);
        name == block_name
            || name == CHORUS_FLOWER
            || (allow_support_tag && data.block_tags.contains(TAG_SUPPORTS_CHORUS_PLANT, name))
    };
    let (x, y, z) = pos;
    let mut out = state;
    let down = connects(x, y - 1, z, true);
    let up = connects(x, y + 1, z, false);
    let north = connects(x, y, z - 1, false);
    let east = connects(x + 1, y, z, false);
    let south = connects(x, y, z + 1, false);
    let west = connects(x - 1, y, z, false);
    out = data
        .blocks
        .with_property(out, "down", if down { "true" } else { "false" });
    out = data
        .blocks
        .with_property(out, "up", if up { "true" } else { "false" });
    out = data
        .blocks
        .with_property(out, "north", if north { "true" } else { "false" });
    out = data
        .blocks
        .with_property(out, "east", if east { "true" } else { "false" });
    out = data
        .blocks
        .with_property(out, "south", if south { "true" } else { "false" });
    out = data
        .blocks
        .with_property(out, "west", if west { "true" } else { "false" });
    out
}

fn set_chorus_plant_state(level: &mut dyn LevelView, pos: (i32, i32, i32), default_plant: u32) {
    let state = chorus_state_with_connections(level, pos, default_plant);
    level.set_block(pos.0, pos.1, pos.2, state);
}

/// `ChorusFlowerBlock#allNeighborsEmpty(LevelReader, BlockPos, Direction)`。
fn all_neighbors_empty(
    level: &dyn LevelView,
    pos: (i32, i32, i32),
    except_dir: Option<usize>,
) -> bool {
    for (idx, &(dx, dz)) in HORIZONTAL.iter().enumerate() {
        if Some(idx) == except_dir {
            continue;
        }
        if !level.is_empty_block(pos.0 + dx, pos.1, pos.2 + dz) {
            return false;
        }
    }
    true
}

/// `ChorusFlowerBlock#growTreeRecursive`（26.4.1 字节码）。
fn grow_tree_recursive(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    origin: (i32, i32, i32),
    max_horizontal_distance: i32,
    depth: i32,
) {
    let plant_default = default_state(level, CHORUS_PLANT);
    let mut height = random.next_int_bound(4) + 1;
    if depth == 0 {
        height += 1;
    }
    for i in 0..height {
        let target = (pos.0, pos.1 + i + 1, pos.2);
        if !all_neighbors_empty(level, target, None) {
            return;
        }
        set_chorus_plant_state(level, target, plant_default);
        let below = (target.0, target.1 - 1, target.2);
        set_chorus_plant_state(level, below, plant_default);
    }
    let mut branched = false;
    if depth < 4 {
        let mut branches = random.next_int_bound(4);
        if depth == 0 {
            branches += 1;
        }
        for _ in 0..branches {
            let dir_idx = random.next_int_bound(4) as usize;
            let (dx, dz) = HORIZONTAL[dir_idx];
            let branch = (pos.0 + dx, pos.1 + height, pos.2 + dz);
            if (branch.0 - origin.0).abs() < max_horizontal_distance
                && (branch.2 - origin.2).abs() < max_horizontal_distance
                && level.is_empty_block(branch.0, branch.1, branch.2)
                && level.is_empty_block(branch.0, branch.1 - 1, branch.2)
                && all_neighbors_empty(level, branch, Some((dir_idx + 2) % 4))
            {
                branched = true;
                set_chorus_plant_state(level, branch, plant_default);
                let attach = (branch.0 - dx, branch.1, branch.2 - dz);
                set_chorus_plant_state(level, attach, plant_default);
                grow_tree_recursive(
                    level,
                    random,
                    branch,
                    origin,
                    max_horizontal_distance,
                    depth + 1,
                );
            }
        }
    }
    if !branched {
        let flower = level
            .data()
            .blocks
            .state(CHORUS_FLOWER, &[("age", "5")])
            .unwrap_or_else(|| default_state(level, CHORUS_FLOWER));
        level.set_block(pos.0, pos.1 + height, pos.2, flower);
    }
}

/// `ChorusFlowerBlock#generatePlant(LevelAccessor, BlockPos, RandomSource, int)`。
pub fn generate_chorus_plant(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    max_horizontal_distance: i32,
) {
    let plant_default = default_state(level, CHORUS_PLANT);
    set_chorus_plant_state(level, pos, plant_default);
    grow_tree_recursive(level, random, pos, pos, max_horizontal_distance, 0);
}

/// `ChorusPlantFeature#place`（26.4.1 字节码）。
pub fn place_chorus_plant(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    _cfg: &ChorusPlantConfig,
) -> bool {
    if !level.is_empty_block(pos.0, pos.1, pos.2) {
        return false;
    }
    let below = level.get_block(pos.0, pos.1 - 1, pos.2);
    if !level
        .data()
        .block_tags
        .contains(TAG_SUPPORTS_CHORUS_PLANT, level.data().blocks.name(below))
    {
        return false;
    }
    generate_chorus_plant(level, random, pos, 8);
    true
}

// ---------------------------------------------------------------------------
// void_start_platform
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
pub struct VoidStartPlatformConfig;

pub fn parse_void_start_platform(
    _data: &VanillaData,
    _config: &Value,
) -> WorldResult<VoidStartPlatformConfig> {
    Ok(VoidStartPlatformConfig)
}

/// `VoidStartPlatformFeature#checkerboardDistance`。
fn checkerboard_distance(x1: i32, z1: i32, x2: i32, z2: i32) -> i32 {
    (x1 - x2).abs().max((z1 - z2).abs())
}

/// `VoidStartPlatformFeature#place`（26.4.1 字节码）。
///
/// `PLATFORM_OFFSET = (8, 3, 8)`，`PLATFORM_ORIGIN_CHUNK = (0, 0)`。
pub fn place_void_start_platform(
    level: &mut dyn LevelView,
    _random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    _cfg: &VoidStartPlatformConfig,
) -> bool {
    let chunk_x = pos.0 >> 4;
    let chunk_z = pos.2 >> 4;
    if checkerboard_distance(chunk_x, chunk_z, 0, 0) > 1 {
        return true;
    }
    let platform_y = pos.1 + 3;
    let center_x = 8;
    let center_z = 8;
    let cobble = default_state(level, COBBLESTONE);
    let stone = default_state(level, STONE);
    let min_z = chunk_z << 4;
    let max_z = min_z + 15;
    let min_x = chunk_x << 4;
    let max_x = min_x + 15;
    for z in min_z..=max_z {
        for x in min_x..=max_x {
            if checkerboard_distance(center_x, center_z, x, z) > 16 {
                continue;
            }
            let state = if x == center_x && z == center_z {
                cobble
            } else {
                stone
            };
            level.set_block(x, platform_y, z, state);
        }
    }
    true
}
