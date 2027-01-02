//! 26.4.1 原版配置特征：`speleothem_cluster`、`large_speleothem`、
//! `delta_feature`、`crevasse`、`spike`、`iceberg`、`blue_ice`。
//!
//! 算法逐条对照 `joined-26.4.1.jar` 官方映射字节码（`javap -c -p`）：
//! - `net.minecraft.world.level.levelgen.feature.SpeleothemClusterFeature#place`
//! - `net.minecraft.world.level.levelgen.feature.LargeSpeleothemFeature#place`
//! - `net.minecraft.world.level.levelgen.feature.DeltaFeature#place`
//! - `net.minecraft.world.level.levelgen.feature.CrevasseFeature#place`
//! - `net.minecraft.world.level.levelgen.feature.SpikeFeature#place`
//! - `net.minecraft.world.level.levelgen.feature.IcebergFeature#place`
//! - `net.minecraft.world.level.levelgen.feature.BlueIceFeature#place`
//!   - `SpeleothemUtils`、`Column`、`BlockPos.withinBoxByManhattanDistance`、
//!     `Direction.Plane.HORIZONTAL`、`Mth` 等辅助类。
//!
//! 限制说明：
//! - `LevelView` 无刻调度/流体后处理队列；`pointed_dripstone` 的含水状态按放置
//!   当刻的 `isWaterAt` 写入 `waterlogged`，不安排后续流体刻。
//! - `LargeSpeleothemFeature` 的 `SharedConstants.DEBUG_LARGE_SPELEOTHEM` 调试
//!   标记分支不参与生产生成，未实现（与正式服务端一致始终为 false）。
//! - `SpikeFeature` 不涉及方块实体或刻调度，完整移植。

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use serde_json::Value;

use crate::data::VanillaData;
use crate::decoration::level_view::{HeightmapType, LevelView, fluid_id_of_state};
use crate::decoration::predicates::{BlockPredicate, DIR_OFFSETS, HolderSet, parse_state_json};
use crate::decoration::providers::{FloatProvider, IntProvider};
use crate::decoration::state_provider::BlockStateProvider;
use crate::error::{WorldError, WorldResult};
use crate::noise::random::WorldgenRandom;

// ---------------------------------------------------------------------------
// 通用辅助：Mth / Direction / BlockState / Column
// ---------------------------------------------------------------------------

/// `Direction.Plane.HORIZONTAL` 顺序：NORTH, EAST, SOUTH, WEST。
const HORIZONTAL_OFFSETS: [[i32; 3]; 4] = [[0, 0, -1], [1, 0, 0], [0, 0, 1], [-1, 0, 0]];

/// `Mth.sin(double)` 的 65536 项量化表。
fn mth_sin_table() -> &'static [f32; 65536] {
    static TABLE: OnceLock<[f32; 65536]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = [0.0f32; 65536];
        for (i, slot) in table.iter_mut().enumerate() {
            *slot = ((i as f64) / 10430.378350470453).sin() as f32;
        }
        table[0] = 0.0;
        table[16384] = 1.0;
        table[32768] = 0.0;
        table[49152] = -1.0;
        table
    })
}

fn mth_sin(i: f64) -> f32 {
    const SCALE: f64 = 10430.378350470453;
    let table = mth_sin_table();
    if i >= 0.0 {
        let idx = ((i * SCALE + 0.5) as i64 & 0xFFFF) as usize;
        table[idx]
    } else {
        let idx = ((-i * SCALE + 0.5) as i64 & 0xFFFF) as usize;
        -table[idx]
    }
}

fn mth_cos(i: f64) -> f32 {
    const SCALE: f64 = 10430.378350470453;
    let table = mth_sin_table();
    if i >= 0.0 {
        let idx = ((i * SCALE + 16384.0 + 0.5) as i64 & 0xFFFF) as usize;
        table[idx]
    } else {
        let idx = ((-i * SCALE + 16384.0 + 0.5) as i64 & 0xFFFF) as usize;
        table[idx]
    }
}

fn mth_ceil_f32(v: f32) -> i32 {
    v.ceil() as i32
}

fn mth_floor_f64(v: f64) -> i32 {
    v.floor() as i32
}

fn mth_random_between(random: &mut WorldgenRandom, min: f32, max_exclusive: f32) -> f32 {
    random.next_float() * (max_exclusive - min) + min
}

fn random_between_inclusive(random: &mut WorldgenRandom, min: i32, max: i32) -> i32 {
    random.next_int_bound(max - min + 1) + min
}

fn mth_clamped_map_f32(value: f32, from_min: f32, from_max: f32, to_min: f32, to_max: f32) -> f32 {
    let factor = (value - from_min) / (from_max - from_min);
    if factor < 0.0 {
        to_min
    } else if factor > 1.0 {
        to_max
    } else {
        to_min + factor * (to_max - to_min)
    }
}

fn mth_normal(random: &mut WorldgenRandom, mean: f32, deviation: f32) -> f32 {
    mean + (random.next_gaussian() as f32) * deviation
}

fn clamped_normal_float_sample(
    random: &mut WorldgenRandom,
    mean: f32,
    deviation: f32,
    min: f32,
    max: f32,
) -> f32 {
    mth_normal(random, mean, deviation).clamp(min, max)
}

#[allow(dead_code)]
fn block_name(data: &VanillaData, state: u32) -> &str {
    data.blocks.name(state)
}

fn is_air(data: &VanillaData, state: u32) -> bool {
    data.blocks.is_air(state)
}

fn is_water_block(data: &VanillaData, state: u32) -> bool {
    data.blocks.name(state) == "minecraft:water"
}

fn is_lava_block(data: &VanillaData, state: u32) -> bool {
    data.blocks.name(state) == "minecraft:lava"
}

fn is_empty_or_water(data: &VanillaData, state: u32) -> bool {
    is_air(data, state) || is_water_block(data, state)
}

fn is_empty_or_water_or_lava(data: &VanillaData, state: u32) -> bool {
    is_air(data, state) || is_water_block(data, state) || is_lava_block(data, state)
}

fn is_neither_empty_nor_water(data: &VanillaData, state: u32) -> bool {
    !is_air(data, state) && !is_water_block(data, state)
}

fn is_water_fluid(data: &VanillaData, state: u32) -> bool {
    fluid_id_of_state(data, state) == "water"
}

fn state_in_holder_set(data: &VanillaData, state: u32, set: &HolderSet) -> bool {
    set.matches(data.blocks.name(state), &data.block_tags)
}

fn set_prop_if_present(data: &VanillaData, state: u32, key: &str, value: &str) -> u32 {
    let name = data.blocks.name(state);
    let has_prop = data
        .blocks
        .block_properties(name)
        .iter()
        .any(|(k, _)| k == key);
    if has_prop {
        data.blocks.with_property(state, key, value)
    } else {
        state
    }
}

fn default_state(data: &VanillaData, name: &str) -> u32 {
    data.blocks.default_state(name).unwrap_or(0)
}

fn require<'a>(config: &'a Value, key: &str, ctx: &str) -> WorldResult<&'a Value> {
    config
        .get(key)
        .filter(|v| !v.is_null())
        .ok_or_else(|| WorldError::Data(format!("{ctx} missing {key}")))
}

fn req_i32(config: &Value, key: &str, ctx: &str) -> WorldResult<i32> {
    require(config, key, ctx)?
        .as_i64()
        .map(|v| v as i32)
        .ok_or_else(|| WorldError::Data(format!("{ctx} invalid integer {key}")))
}

fn req_f32(config: &Value, key: &str, ctx: &str) -> WorldResult<f32> {
    require(config, key, ctx)?
        .as_f64()
        .map(|v| v as f32)
        .ok_or_else(|| WorldError::Data(format!("{ctx} invalid number {key}")))
}

fn opt_i32(config: &Value, key: &str, default: i32) -> i32 {
    config
        .get(key)
        .and_then(Value::as_i64)
        .map(|v| v as i32)
        .unwrap_or(default)
}

/// `Column`（`net.minecraft.world.level.levelgen.Column`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Column {
    Range { floor: i32, ceiling: i32 },
    Above { floor: i32 },
    Below { ceiling: i32 },
    Line,
}

impl Column {
    fn create(floor: Option<i32>, ceiling: Option<i32>) -> Self {
        match (floor, ceiling) {
            (Some(f), Some(c)) => Column::Range {
                floor: f,
                ceiling: c,
            },
            (Some(f), None) => Column::Above { floor: f },
            (None, Some(c)) => Column::Below { ceiling: c },
            (None, None) => Column::Line,
        }
    }

    fn get_floor(&self) -> Option<i32> {
        match *self {
            Column::Range { floor, .. } | Column::Above { floor } => Some(floor),
            _ => None,
        }
    }

    fn get_ceiling(&self) -> Option<i32> {
        match *self {
            Column::Range { ceiling, .. } | Column::Below { ceiling } => Some(ceiling),
            _ => None,
        }
    }

    fn get_height(&self) -> Option<i32> {
        match *self {
            Column::Range { floor, ceiling } => Some(ceiling - floor - 1),
            _ => None,
        }
    }

    fn with_floor(self, floor: Option<i32>) -> Self {
        Column::create(floor, self.get_ceiling())
    }
}

/// `Column.scan`。
fn column_scan<F, G>(
    level: &dyn LevelView,
    pos: (i32, i32, i32),
    search_range: i32,
    inside_column: F,
    valid_edge: G,
) -> Option<Column>
where
    F: Fn(u32) -> bool,
    G: Fn(u32) -> bool,
{
    if !inside_column(level.get_block(pos.0, pos.1, pos.2)) {
        return None;
    }
    let nearest_empty_y = pos.1;
    let scan_direction = |dir_y: i32| -> Option<i32> {
        let mut y = nearest_empty_y;
        let mut i = 1;
        while i < search_range && inside_column(level.get_block(pos.0, y, pos.2)) {
            y += dir_y;
            i += 1;
        }
        if valid_edge(level.get_block(pos.0, y, pos.2)) {
            Some(y)
        } else {
            None
        }
    };
    let ceiling = scan_direction(1);
    let floor = scan_direction(-1);
    Some(Column::create(floor, ceiling))
}

// ---------------------------------------------------------------------------
// delta_feature
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct DeltaConfig {
    pub contents: u32,
    pub rim: u32,
    pub size: IntProvider,
    pub rim_size: IntProvider,
}

pub fn parse_delta_feature(data: &VanillaData, config: &Value) -> WorldResult<DeltaConfig> {
    Ok(DeltaConfig {
        contents: parse_state_json(data, require(config, "contents", "delta_feature")?)?,
        rim: parse_state_json(data, require(config, "rim", "delta_feature")?)?,
        size: IntProvider::from_json(require(config, "size", "delta_feature")?)?,
        rim_size: IntProvider::from_json(require(config, "rim_size", "delta_feature")?)?,
    })
}

/// `BlockPos.withinBoxByManhattanDistance(origin, reachX, reachY, reachZ)` 的
/// 顺次输出（`manhattanOrdered` 的迭代器行为）。
fn within_box_by_manhattan_distance(
    origin: (i32, i32, i32),
    reach_x: i32,
    reach_y: i32,
    reach_z: i32,
) -> Vec<(i32, i32, i32)> {
    let max_depth = reach_x + reach_y + reach_z;
    let (origin_x, origin_y, origin_z) = origin;
    let mut out = Vec::new();
    let mut cursor = (origin_x, origin_y, origin_z);
    let mut current_depth = 0;
    let mut max_x = 0;
    let mut max_y = 0;
    let mut x = 0;
    let mut y = 0;
    let mut z_mirror = false;
    loop {
        if z_mirror {
            z_mirror = false;
            cursor.2 = origin_z - (cursor.2 - origin_z);
            out.push(cursor);
            continue;
        }
        let mut found = None;
        while found.is_none() {
            if y > max_y {
                x += 1;
                if x > max_x {
                    current_depth += 1;
                    if current_depth > max_depth {
                        return out;
                    }
                    max_x = reach_x.min(current_depth);
                    x = -max_x;
                }
                max_y = reach_y.min(current_depth - x.abs());
                y = -max_y;
            }
            let xx = x;
            let yy = y;
            let zz = current_depth - xx.abs() - yy.abs();
            if zz <= reach_z {
                z_mirror = zz != 0;
                cursor = (origin_x + xx, origin_y + yy, origin_z + zz);
                found = Some(cursor);
            }
            y += 1;
        }
        if let Some(p) = found {
            out.push(p);
        }
    }
}

fn delta_is_clear(level: &dyn LevelView, pos: (i32, i32, i32), cfg: &DeltaConfig) -> bool {
    let data = level.data();
    let state = level.get_block(pos.0, pos.1, pos.2);
    let name = data.blocks.name(state);
    if name == data.blocks.name(cfg.contents) {
        return false;
    }
    if matches!(
        name,
        "minecraft:bedrock"
            | "minecraft:nether_bricks"
            | "minecraft:nether_brick_fence"
            | "minecraft:nether_brick_stairs"
            | "minecraft:nether_wart"
            | "minecraft:chest"
            | "minecraft:spawner"
    ) {
        return false;
    }
    for (idx, off) in DIR_OFFSETS.iter().enumerate() {
        let neighbor = level.get_block(pos.0 + off[0], pos.1 + off[1], pos.2 + off[2]);
        let neighbor_air = data.blocks.is_air(neighbor);
        let is_up = idx == 1; // Direction.UP
        let continue_dir = if is_up { neighbor_air } else { !neighbor_air };
        if !continue_dir {
            return false;
        }
    }
    true
}

/// `DeltaFeature#place`（26.4.1 字节码）。
pub fn place_delta_feature(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    cfg: &DeltaConfig,
) -> bool {
    let mut any_placed = false;
    let spawn_rim = random.next_double() < 0.9;
    let rim_x = if spawn_rim {
        cfg.rim_size.sample(random)
    } else {
        0
    };
    let rim_z = if spawn_rim {
        cfg.rim_size.sample(random)
    } else {
        0
    };
    let has_rim = spawn_rim && rim_x != 0 && rim_z != 0;
    let radius_x = cfg.size.sample(random);
    let radius_z = cfg.size.sample(random);
    let radius_limit = radius_x.max(radius_z);
    for p in within_box_by_manhattan_distance(pos, radius_x, 0, radius_z) {
        let dist = (p.0 - pos.0).abs() + (p.1 - pos.1).abs() + (p.2 - pos.2).abs();
        if dist > radius_limit {
            break;
        }
        if !delta_is_clear(level, p, cfg) {
            continue;
        }
        if has_rim {
            any_placed = true;
            level.set_block(p.0, p.1, p.2, cfg.rim);
        }
        let offset = (p.0 + rim_x, p.1, p.2 + rim_z);
        if !delta_is_clear(level, offset, cfg) {
            continue;
        }
        any_placed = true;
        level.set_block(offset.0, offset.1, offset.2, cfg.contents);
    }
    any_placed
}

// ---------------------------------------------------------------------------
// spike
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct SpikeConfig {
    pub state: u32,
    pub can_place_on: BlockPredicate,
    pub can_replace: BlockPredicate,
}

pub fn parse_spike(data: &VanillaData, config: &Value) -> WorldResult<SpikeConfig> {
    Ok(SpikeConfig {
        state: parse_state_json(data, require(config, "state", "spike")?)?,
        can_place_on: BlockPredicate::from_json(data, require(config, "can_place_on", "spike")?)?,
        can_replace: BlockPredicate::from_json(data, require(config, "can_replace", "spike")?)?,
    })
}

/// `SpikeFeature#place`（26.4.1 字节码）。
pub fn place_spike(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    cfg: &SpikeConfig,
) -> bool {
    let mut origin = pos;
    while level
        .data()
        .blocks
        .is_air(level.get_block(origin.0, origin.1, origin.2))
        && origin.1 > level.min_y() + 2
    {
        origin.1 -= 1;
    }
    if !cfg.can_place_on.test(level, origin.0, origin.1, origin.2) {
        return false;
    }
    origin.1 += random.next_int_bound(4);
    let height = random.next_int_bound(4) + 7;
    let width = height / 4 + random.next_int_bound(2);
    if width > 1 && random.next_int_bound(60) == 0 {
        origin.1 += 10 + random.next_int_bound(30);
    }
    for y_off in 0..height {
        let scale = (1.0f32 - y_off as f32 / height as f32) * width as f32;
        let new_width = mth_ceil_f32(scale);
        for xo in -new_width..=new_width {
            let dx = xo.abs() as f32 - 0.25f32;
            for zo in -new_width..=new_width {
                let dz = zo.abs() as f32 - 0.25f32;
                let inner_skip = (xo != 0 || zo != 0) && dx * dx + dz * dz > scale * scale;
                let edge =
                    xo == -new_width || xo == new_width || zo == -new_width || zo == new_width;
                if inner_skip || (edge && random.next_float() > 0.75f32) {
                    continue;
                }
                let positive = (origin.0 + xo, origin.1 + y_off, origin.2 + zo);
                let state = level.get_block(positive.0, positive.1, positive.2);
                let is_air = level.data().blocks.is_air(state);
                if is_air
                    || cfg
                        .can_replace
                        .test(level, positive.0, positive.1, positive.2)
                {
                    level.set_block(positive.0, positive.1, positive.2, cfg.state);
                }
                if y_off == 0 || new_width <= 1 {
                    continue;
                }
                let negative = (origin.0 + xo, origin.1 - y_off, origin.2 + zo);
                let neg_state = level.get_block(negative.0, negative.1, negative.2);
                if !level.data().blocks.is_air(neg_state)
                    && !cfg
                        .can_replace
                        .test(level, negative.0, negative.1, negative.2)
                {
                    continue;
                }
                level.set_block(negative.0, negative.1, negative.2, cfg.state);
            }
        }
    }
    let pillar_width = (width - 1).clamp(0, 1);
    for xo in -pillar_width..=pillar_width {
        for zo in -pillar_width..=pillar_width {
            let mut cursor = (origin.0 + xo, origin.1 - 1, origin.2 + zo);
            let mut run_length = 50;
            if xo.abs() == 1 && zo.abs() == 1 {
                run_length = random.next_int_bound(5);
            }
            while cursor.1 > 50 {
                let state = level.get_block(cursor.0, cursor.1, cursor.2);
                let condition = level.data().blocks.is_air(state)
                    || cfg.can_replace.test(level, cursor.0, cursor.1, cursor.2)
                    || state == cfg.state;
                if !condition {
                    break;
                }
                level.set_block(cursor.0, cursor.1, cursor.2, cfg.state);
                cursor.1 -= 1;
                run_length -= 1;
                if run_length > 0 {
                    continue;
                }
                cursor.1 -= random.next_int_bound(5) + 1;
                run_length = random.next_int_bound(5);
            }
        }
    }
    true
}

// ---------------------------------------------------------------------------
// blue_ice
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Default)]
pub struct BlueIceConfig;

pub fn parse_blue_ice(_data: &VanillaData, _config: &Value) -> WorldResult<BlueIceConfig> {
    Ok(BlueIceConfig)
}

/// `BlueIceFeature#place`（26.4.1 字节码）。
pub fn place_blue_ice(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    _cfg: &BlueIceConfig,
) -> bool {
    if pos.1 > level.sea_level() - 1 {
        return false;
    }
    let origin_state = level.get_block(pos.0, pos.1, pos.2);
    let below_state = level.get_block(pos.0, pos.1 - 1, pos.2);
    if !is_water_block(level.data(), origin_state) && !is_water_block(level.data(), below_state) {
        return false;
    }
    let mut found_packed_ice = false;
    for (idx, off) in DIR_OFFSETS.iter().enumerate() {
        if idx == 0 {
            continue; // Direction.DOWN
        }
        let s = level.get_block(pos.0 + off[0], pos.1 + off[1], pos.2 + off[2]);
        if level.data().blocks.name(s) == "minecraft:packed_ice" {
            found_packed_ice = true;
            break;
        }
    }
    if !found_packed_ice {
        return false;
    }
    let blue_ice = default_state(level.data(), "minecraft:blue_ice");
    level.set_block(pos.0, pos.1, pos.2, blue_ice);
    'outer: for _ in 0..200 {
        let y_off = random.next_int_bound(5) - random.next_int_bound(6);
        let mut xz_diff = 3;
        if y_off < 2 {
            xz_diff += y_off / 2;
        }
        if xz_diff < 1 {
            continue;
        }
        let dx = random.next_int_bound(xz_diff) - random.next_int_bound(xz_diff);
        let dz = random.next_int_bound(xz_diff) - random.next_int_bound(xz_diff);
        let place_pos = (pos.0 + dx, pos.1 + y_off, pos.2 + dz);
        let place_state = level.get_block(place_pos.0, place_pos.1, place_pos.2);
        let place_name = level.data().blocks.name(place_state);
        let replaceable = level.data().blocks.is_air(place_state)
            || matches!(
                place_name,
                "minecraft:water" | "minecraft:packed_ice" | "minecraft:ice"
            );
        if !replaceable {
            continue;
        }
        for off in DIR_OFFSETS.iter() {
            let neighbor = level.get_block(
                place_pos.0 + off[0],
                place_pos.1 + off[1],
                place_pos.2 + off[2],
            );
            if level.data().blocks.name(neighbor) == "minecraft:blue_ice" {
                level.set_block(place_pos.0, place_pos.1, place_pos.2, blue_ice);
                continue 'outer;
            }
        }
    }
    true
}

// ---------------------------------------------------------------------------
// iceberg
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub struct IcebergConfig {
    pub state: u32,
}

pub fn parse_iceberg(data: &VanillaData, config: &Value) -> WorldResult<IcebergConfig> {
    Ok(IcebergConfig {
        state: parse_state_json(data, require(config, "state", "iceberg")?)?,
    })
}

fn is_iceberg_state(data: &VanillaData, state: u32) -> bool {
    matches!(
        data.blocks.name(state),
        "minecraft:packed_ice" | "minecraft:snow_block" | "minecraft:blue_ice"
    )
}

fn signed_distance_circle(
    random: &mut WorldgenRandom,
    xo: i32,
    zo: i32,
    origin_x: i32,
    origin_z: i32,
    radius: i32,
) -> f64 {
    let off = 10.0f32 * random.next_float().clamp(0.2, 0.8) / radius as f32;
    let dx = (xo - origin_x) as f64;
    let dz = (zo - origin_z) as f64;
    let r = radius as f64;
    off as f64 + dx * dx + dz * dz - r * r
}

fn signed_distance_ellipse(
    xo: i32,
    zo: i32,
    origin_x: i32,
    origin_z: i32,
    a: i32,
    c: i32,
    angle: f64,
) -> f64 {
    let dx = (xo - origin_x) as f64;
    let dz = (zo - origin_z) as f64;
    let cos = angle.cos();
    let sin = angle.sin();
    let u = (dx * cos - dz * sin) / a as f64;
    let v = (dx * sin + dz * cos) / c as f64;
    u * u + v * v - 1.0
}

fn height_dependent_radius_round(
    random: &mut WorldgenRandom,
    y_off: i32,
    height: i32,
    width: i32,
) -> i32 {
    let k = 3.5f32 - random.next_float();
    let mut scale =
        (1.0f32 - ((y_off as f64).powf(2.0) as f32) / (height as f32 * k)) * width as f32;
    if height > 15 + random.next_int_bound(5) {
        let temp_y_off = if y_off < 3 + random.next_int_bound(6) {
            y_off / 2
        } else {
            y_off
        };
        scale = (1.0f32 - temp_y_off as f32 / (height as f32 * k * 0.4f32)) * width as f32;
    }
    mth_ceil_f32(scale / 2.0f32)
}

fn height_dependent_radius_ellipse(y_off: i32, height: i32, width: i32) -> i32 {
    let scale =
        (1.0f32 - ((y_off as f64).powf(2.0) as f32) / (height as f32 * 1.0f32)) * width as f32;
    mth_ceil_f32(scale / 2.0f32)
}

fn height_dependent_radius_steep(
    random: &mut WorldgenRandom,
    y_off: i32,
    height: i32,
    width: i32,
) -> i32 {
    let k = 1.0f32 + random.next_float() / 2.0f32;
    let scale = (1.0f32 - y_off as f32 / (height as f32 * k)) * width as f32;
    mth_ceil_f32(scale / 2.0f32)
}

fn iceberg_get_ellipse_c(y_off: i32, height: i32, shape_ellipse_c: i32) -> i32 {
    let mut c = shape_ellipse_c;
    if y_off > 0 && height - y_off <= 3 {
        c -= 4 - (height - y_off);
    }
    c
}

#[allow(clippy::too_many_arguments)]
fn set_iceberg_block(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    h_diff: i32,
    height: i32,
    is_ellipse: bool,
    snow_on_top: bool,
    main_state: u32,
) {
    let state = level.get_block(pos.0, pos.1, pos.2);
    let replaceable = {
        let data = level.data();
        let name = data.blocks.name(state);
        data.blocks.is_air(state)
            || matches!(
                name,
                "minecraft:snow_block" | "minecraft:ice" | "minecraft:water"
            )
    };
    if !replaceable {
        return;
    }
    let is_water = level.data().blocks.name(state) == "minecraft:water";
    let randomness = !is_ellipse || random.next_double() > 0.05;
    let divisor = if is_ellipse { 3 } else { 2 };
    let use_snow = if snow_on_top && !is_water {
        let bound = (height / divisor).max(1);
        let limit = random.next_int_bound(bound) as f64 + height as f64 * 0.6;
        (h_diff as f64) <= limit && randomness
    } else {
        false
    };
    let target = if use_snow {
        default_state(level.data(), "minecraft:snow_block")
    } else {
        main_state
    };
    level.set_block(pos.0, pos.1, pos.2, target);
}

#[allow(clippy::too_many_arguments)]
fn generate_iceberg_block(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    origin: (i32, i32, i32),
    height: i32,
    xo: i32,
    y_off: i32,
    zo: i32,
    radius: i32,
    a: i32,
    is_ellipse: bool,
    shape_ellipse_c: i32,
    shape_angle: f64,
    snow_on_top: bool,
    main_state: u32,
) {
    let signed_dist = if is_ellipse {
        signed_distance_ellipse(
            xo,
            zo,
            0,
            0,
            a,
            iceberg_get_ellipse_c(y_off, height, shape_ellipse_c),
            shape_angle,
        )
    } else {
        signed_distance_circle(random, xo, zo, 0, 0, radius)
    };
    if signed_dist >= 0.0 {
        return;
    }
    let pos = (origin.0 + xo, origin.1 + y_off, origin.2 + zo);
    let compare_val = if is_ellipse {
        -0.5
    } else {
        -(6 + random.next_int_bound(3)) as f64
    };
    if signed_dist > compare_val && random.next_double() > 0.9 {
        return;
    }
    set_iceberg_block(
        level,
        random,
        pos,
        height - y_off,
        height,
        is_ellipse,
        snow_on_top,
        main_state,
    );
}

#[allow(clippy::too_many_arguments)]
fn iceberg_carve(
    radius: i32,
    y_off: i32,
    global_origin: (i32, i32, i32),
    level: &mut dyn LevelView,
    under_water: bool,
    angle: f64,
    local_origin: (i32, i32),
    shape_ellipse_a: i32,
    shape_ellipse_c: i32,
) {
    let a = radius + 1 + shape_ellipse_a / 3;
    let c = (radius - 3).min(3) + shape_ellipse_c / 2 - 1;
    let air_state = default_state(level.data(), "minecraft:air");
    let water_state = default_state(level.data(), "minecraft:water");
    for xo in -a..a {
        for zo in -a..a {
            let signed_dist =
                signed_distance_ellipse(xo, zo, local_origin.0, local_origin.1, a, c, angle);
            if signed_dist >= 0.0 {
                continue;
            }
            let pos = (
                global_origin.0 + xo,
                global_origin.1 + y_off,
                global_origin.2 + zo,
            );
            let state = level.get_block(pos.0, pos.1, pos.2);
            let data = level.data();
            if !is_iceberg_state(data, state) && data.blocks.name(state) != "minecraft:snow_block" {
                continue;
            }
            if under_water {
                level.set_block(pos.0, pos.1, pos.2, water_state);
            } else {
                level.set_block(pos.0, pos.1, pos.2, air_state);
                // removeFloatingSnowLayer
                let above = level.get_block(pos.0, pos.1 + 1, pos.2);
                if level.data().blocks.name(above) == "minecraft:snow" {
                    level.set_block(pos.0, pos.1 + 1, pos.2, air_state);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn generate_iceberg_cut_out(
    random: &mut WorldgenRandom,
    level: &mut dyn LevelView,
    width: i32,
    height: i32,
    global_origin: (i32, i32, i32),
    is_ellipse: bool,
    shape_ellipse_a: i32,
    shape_angle: f64,
    shape_ellipse_c: i32,
) {
    let random_sign_x = if random.next_bool() { -1 } else { 1 };
    let random_sign_z = if random.next_bool() { -1 } else { 1 };
    let mut x_off = random.next_int_bound((width / 2 - 2).max(1));
    if random.next_bool() {
        x_off = width / 2 + 1 - random.next_int_bound((width - width / 2 - 1).max(1));
    }
    let mut z_off = random.next_int_bound((width / 2 - 2).max(1));
    if random.next_bool() {
        z_off = width / 2 + 1 - random.next_int_bound((width - width / 2 - 1).max(1));
    }
    if is_ellipse {
        let off = random.next_int_bound((shape_ellipse_a - 5).max(1));
        x_off = off;
        z_off = off;
    }
    let local_origin = (random_sign_x * x_off, random_sign_z * z_off);
    let angle = if is_ellipse {
        shape_angle + std::f64::consts::FRAC_PI_2
    } else {
        random.next_double() * 2.0 * std::f64::consts::PI
    };
    for y_off in 0..(height - 3) {
        let radius = height_dependent_radius_round(random, y_off, height, width);
        iceberg_carve(
            radius,
            y_off,
            global_origin,
            level,
            false,
            angle,
            local_origin,
            shape_ellipse_a,
            shape_ellipse_c,
        );
    }
    let mut y_off = -1;
    while y_off > -height + random.next_int_bound(5) {
        let radius = height_dependent_radius_steep(random, -y_off, height, width);
        iceberg_carve(
            radius,
            y_off,
            global_origin,
            level,
            true,
            angle,
            local_origin,
            shape_ellipse_a,
            shape_ellipse_c,
        );
        y_off -= 1;
    }
}

fn iceberg_smooth(
    level: &mut dyn LevelView,
    origin: (i32, i32, i32),
    width: i32,
    height: i32,
    is_ellipse: bool,
    shape_ellipse_a: i32,
) {
    let a = if is_ellipse {
        shape_ellipse_a
    } else {
        width / 2
    };
    let air_state = default_state(level.data(), "minecraft:air");
    for x in -a..=a {
        for z in -a..=a {
            for y_off in 0..=height {
                let pos = (origin.0 + x, origin.1 + y_off, origin.2 + z);
                let state = level.get_block(pos.0, pos.1, pos.2);
                let data = level.data();
                let is_snow = data.blocks.name(state) == "minecraft:snow";
                if !is_iceberg_state(data, state) && !is_snow {
                    continue;
                }
                let below = level.get_block(pos.0, pos.1 - 1, pos.2);
                if level.data().blocks.is_air(below) {
                    level.set_block(pos.0, pos.1, pos.2, air_state);
                    level.set_block(pos.0, pos.1 + 1, pos.2, air_state);
                    continue;
                }
                if !is_iceberg_state(data, state) {
                    continue;
                }
                let sides = [
                    level.get_block(pos.0 - 1, pos.1, pos.2),
                    level.get_block(pos.0 + 1, pos.1, pos.2),
                    level.get_block(pos.0, pos.1, pos.2 - 1),
                    level.get_block(pos.0, pos.1, pos.2 + 1),
                ];
                let mut counter = 0;
                for side in sides {
                    let d = level.data();
                    if !is_iceberg_state(d, side) {
                        counter += 1;
                    }
                }
                if counter < 3 {
                    continue;
                }
                level.set_block(pos.0, pos.1, pos.2, air_state);
            }
        }
    }
}

/// `IcebergFeature#place`（26.4.1 字节码）。
pub fn place_iceberg(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    cfg: &IcebergConfig,
) -> bool {
    let origin = (pos.0, level.sea_level(), pos.2);
    let snow_on_top = random.next_double() > 0.7;
    let main_block_state = cfg.state;
    let shape_angle = random.next_double() * 2.0 * std::f64::consts::PI;
    let shape_ellipse_a = 11 - random.next_int_bound(5);
    let shape_ellipse_c = 3 + random.next_int_bound(3);
    let is_ellipse = random.next_double() > 0.7;
    let mut over_water_height = if is_ellipse {
        random.next_int_bound(6) + 6
    } else {
        random.next_int_bound(15) + 3
    };
    if !is_ellipse && random.next_double() > 0.9 {
        over_water_height += random.next_int_bound(19) + 7;
    }
    let under_water_height = (over_water_height + random.next_int_bound(11)).min(18);
    let width = (over_water_height + random.next_int_bound(7) - random.next_int_bound(5)).min(11);
    let a = if is_ellipse { shape_ellipse_a } else { 11 };
    for xo in -a..a {
        for zo in -a..a {
            for y_off in 0..over_water_height {
                let radius = if is_ellipse {
                    height_dependent_radius_ellipse(y_off, over_water_height, width)
                } else {
                    height_dependent_radius_round(random, y_off, over_water_height, width)
                };
                if !is_ellipse && xo >= radius {
                    continue;
                }
                generate_iceberg_block(
                    level,
                    random,
                    origin,
                    over_water_height,
                    xo,
                    y_off,
                    zo,
                    radius,
                    a,
                    is_ellipse,
                    shape_ellipse_c,
                    shape_angle,
                    snow_on_top,
                    main_block_state,
                );
            }
        }
    }
    iceberg_smooth(
        level,
        origin,
        width,
        over_water_height,
        is_ellipse,
        shape_ellipse_a,
    );
    for xo in -a..a {
        for zo in -a..a {
            let mut y_off = -1;
            while y_off > -under_water_height {
                let new_a = if is_ellipse {
                    mth_ceil_f32(
                        a as f32
                            * (1.0f32
                                - ((y_off as f64).powf(2.0) as f32)
                                    / (under_water_height as f32 * 8.0f32)),
                    )
                } else {
                    a
                };
                let radius =
                    height_dependent_radius_steep(random, -y_off, under_water_height, width);
                if xo >= radius {
                    y_off -= 1;
                    continue;
                }
                generate_iceberg_block(
                    level,
                    random,
                    origin,
                    under_water_height,
                    xo,
                    y_off,
                    zo,
                    radius,
                    new_a,
                    is_ellipse,
                    shape_ellipse_c,
                    shape_angle,
                    snow_on_top,
                    main_block_state,
                );
                y_off -= 1;
            }
        }
    }
    let do_cut_out = if is_ellipse {
        random.next_double() > 0.1
    } else {
        random.next_double() > 0.7
    };
    if do_cut_out {
        generate_iceberg_cut_out(
            random,
            level,
            width,
            over_water_height,
            origin,
            is_ellipse,
            shape_ellipse_a,
            shape_angle,
            shape_ellipse_c,
        );
    }
    true
}

// ---------------------------------------------------------------------------
// speleothem 工具（SpeleothemUtils）
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlacementMode {
    FloorAndCeiling,
    FloorOnly,
    CeilingOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BaseBlockTransformer {
    None,
    SetAttached,
}

fn is_base(
    data: &VanillaData,
    state: u32,
    base_block: &str,
    replaceable_blocks: &HolderSet,
) -> bool {
    data.blocks.name(state) == base_block || state_in_holder_set(data, state, replaceable_blocks)
}

fn is_base_or_lava(
    data: &VanillaData,
    state: u32,
    base_block: &str,
    replaceable_blocks: &HolderSet,
) -> bool {
    is_base(data, state, base_block, replaceable_blocks) || is_lava_block(data, state)
}

fn create_pointed_block(
    data: &VanillaData,
    pointed_block: &str,
    tip_direction: usize,
    thickness: &str,
) -> u32 {
    let direction_name = match tip_direction {
        0 => "down",
        1 => "up",
        2 => "north",
        3 => "south",
        4 => "west",
        _ => "east",
    };
    let base = default_state(data, pointed_block);
    let with_dir = set_prop_if_present(data, base, "vertical_direction", direction_name);
    set_prop_if_present(data, with_dir, "thickness", thickness)
}

fn transform_base_state(data: &VanillaData, state: u32, transformer: BaseBlockTransformer) -> u32 {
    match transformer {
        BaseBlockTransformer::None => state,
        BaseBlockTransformer::SetAttached => set_prop_if_present(data, state, "attached", "true"),
    }
}

fn place_base_block_if_possible(
    level: &mut dyn LevelView,
    pos: (i32, i32, i32),
    base_block: &str,
    replaceable_blocks: &HolderSet,
) -> bool {
    let state = level.get_block(pos.0, pos.1, pos.2);
    if state_in_holder_set(level.data(), state, replaceable_blocks) {
        let base_state = default_state(level.data(), base_block);
        level.set_block(pos.0, pos.1, pos.2, base_state);
        true
    } else {
        false
    }
}

#[allow(clippy::too_many_arguments)]
fn grow_speleothem(
    level: &mut dyn LevelView,
    start_pos: (i32, i32, i32),
    tip_direction: usize,
    height: i32,
    merged_tip: bool,
    base_block: &str,
    pointed_block: &str,
    replaceable_blocks: &HolderSet,
    transformer: BaseBlockTransformer,
) {
    let opposite = tip_direction ^ 1;
    let off_opp = DIR_OFFSETS[opposite];
    let below_base = level.get_block(
        start_pos.0 + off_opp[0],
        start_pos.1 + off_opp[1],
        start_pos.2 + off_opp[2],
    );
    if !is_base(level.data(), below_base, base_block, replaceable_blocks) {
        return;
    }
    let off = DIR_OFFSETS[tip_direction];
    let mut pos = start_pos;
    for remaining in (1..=height).rev() {
        let is_column_base = remaining == height;
        let thickness = if remaining == 2 {
            "frustum"
        } else if remaining == 1 {
            if merged_tip { "tip_merge" } else { "tip" }
        } else if is_column_base {
            "base"
        } else {
            "middle"
        };
        let state = {
            let data = level.data();
            let created = create_pointed_block(data, pointed_block, tip_direction, thickness);
            if is_column_base {
                transform_base_state(data, created, transformer)
            } else {
                created
            }
        };
        let is_pointed = level.data().blocks.name(state) == pointed_block;
        let mut final_state = state;
        if is_pointed {
            let here = level.get_block(pos.0, pos.1, pos.2);
            let water = is_water_fluid(level.data(), here);
            final_state = set_prop_if_present(
                level.data(),
                state,
                "waterlogged",
                if water { "true" } else { "false" },
            );
        }
        level.set_block(pos.0, pos.1, pos.2, final_state);
        pos = (pos.0 + off[0], pos.1 + off[1], pos.2 + off[2]);
    }
}

fn speleothem_height(
    xz_distance_from_center: f64,
    speleothem_radius: f64,
    scale: f64,
    bluntness: f64,
) -> f64 {
    let mut xz = xz_distance_from_center;
    if xz < bluntness {
        xz = bluntness;
    }
    let r = xz / speleothem_radius * 0.384;
    let part1 = 0.75 * r.powf(1.3333333333333333);
    let part2 = r.powf(0.6666666666666666);
    let part3 = 0.3333333333333333 * r.ln();
    let mut height_relative_to_max_radius = scale * (part1 - part2 - part3);
    if height_relative_to_max_radius < 0.0 {
        height_relative_to_max_radius = 0.0;
    }
    height_relative_to_max_radius / 0.384 * speleothem_radius
}

fn is_circle_mostly_embedded_in_stone(
    level: &dyn LevelView,
    center: (i32, i32, i32),
    xz_radius: i32,
) -> bool {
    if is_empty_or_water_or_lava(level.data(), level.get_block(center.0, center.1, center.2)) {
        return false;
    }
    let angle_increment = 6.0f32 / xz_radius as f32;
    let mut angle = 0.0f32;
    let limit = std::f32::consts::PI * 2.0f32;
    while angle < limit {
        let dx = (mth_cos(angle as f64) * xz_radius as f32) as i32;
        let dz = (mth_sin(angle as f64) * xz_radius as f32) as i32;
        let state = level.get_block(center.0 + dx, center.1, center.2 + dz);
        if is_empty_or_water_or_lava(level.data(), state) {
            return false;
        }
        angle += angle_increment;
    }
    true
}

// ---------------------------------------------------------------------------
// speleothem_cluster
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct SpeleothemClusterConfig {
    pub base_block: String,
    pub pointed_block: String,
    pub replaceable_blocks: HolderSet,
    pub floor_to_ceiling_search_range: i32,
    pub height: IntProvider,
    pub radius: IntProvider,
    pub max_stalagmite_stalactite_height_diff: i32,
    pub height_deviation: i32,
    pub speleothem_block_layer_thickness: IntProvider,
    pub density: FloatProvider,
    pub wetness: FloatProvider,
    pub chance_of_speleothem_at_max_distance_from_center: f32,
    pub max_distance_from_edge_affecting_chance_of_speleothem: i32,
    pub max_distance_from_center_affecting_height_bias: i32,
    pub placement_mode: PlacementMode,
    pub base_block_transformer: BaseBlockTransformer,
    pub allow_water_placement: bool,
}

pub fn parse_speleothem_cluster(
    data: &VanillaData,
    config: &Value,
) -> WorldResult<SpeleothemClusterConfig> {
    let ctx = "speleothem_cluster";
    let base_state = parse_state_json(data, require(config, "base_block", ctx)?)?;
    let pointed_state = parse_state_json(data, require(config, "pointed_block", ctx)?)?;
    let mut placement_mode = PlacementMode::FloorAndCeiling;
    let mut base_block_transformer = BaseBlockTransformer::None;
    let mut allow_water_placement = true;
    if let Some(opts) = config.get("placement_options").filter(|v| v.is_object()) {
        if let Some(m) = opts.get("placement_mode").and_then(Value::as_str) {
            placement_mode = match m {
                "floor_only" => PlacementMode::FloorOnly,
                "ceiling_only" => PlacementMode::CeilingOnly,
                "floor_and_ceiling" => PlacementMode::FloorAndCeiling,
                other => {
                    return Err(WorldError::Data(format!(
                        "speleothem_cluster invalid placement_mode {other}"
                    )));
                }
            };
        }
        if let Some(t) = opts.get("base_block_transformer").and_then(Value::as_str) {
            base_block_transformer = match t {
                "none" => BaseBlockTransformer::None,
                "set_attached" => BaseBlockTransformer::SetAttached,
                other => {
                    return Err(WorldError::Data(format!(
                        "speleothem_cluster invalid base_block_transformer {other}"
                    )));
                }
            };
        }
        if let Some(b) = opts.get("allow_water_placement").and_then(Value::as_bool) {
            allow_water_placement = b;
        }
    }
    Ok(SpeleothemClusterConfig {
        base_block: data.blocks.name(base_state).to_string(),
        pointed_block: data.blocks.name(pointed_state).to_string(),
        replaceable_blocks: HolderSet::from_json(require(config, "replaceable_blocks", ctx)?)?,
        floor_to_ceiling_search_range: req_i32(config, "floor_to_ceiling_search_range", ctx)?,
        height: IntProvider::from_json(require(config, "height", ctx)?)?,
        radius: IntProvider::from_json(require(config, "radius", ctx)?)?,
        max_stalagmite_stalactite_height_diff: req_i32(
            config,
            "max_stalagmite_stalactite_height_diff",
            ctx,
        )?,
        height_deviation: req_i32(config, "height_deviation", ctx)?,
        speleothem_block_layer_thickness: IntProvider::from_json(require(
            config,
            "speleothem_block_layer_thickness",
            ctx,
        )?)?,
        density: FloatProvider::from_json(require(config, "density", ctx)?)?,
        wetness: FloatProvider::from_json(require(config, "wetness", ctx)?)?,
        chance_of_speleothem_at_max_distance_from_center: req_f32(
            config,
            "chance_of_speleothem_at_max_distance_from_center",
            ctx,
        )?,
        max_distance_from_edge_affecting_chance_of_speleothem: req_i32(
            config,
            "max_distance_from_edge_affecting_chance_of_speleothem",
            ctx,
        )?,
        max_distance_from_center_affecting_height_bias: req_i32(
            config,
            "max_distance_from_center_affecting_height_bias",
            ctx,
        )?,
        placement_mode,
        base_block_transformer,
        allow_water_placement,
    })
}

fn cluster_can_place_at(data: &VanillaData, state: u32, allow_water: bool) -> bool {
    if allow_water {
        is_empty_or_water(data, state)
    } else {
        is_air(data, state)
    }
}

fn cluster_get_chance(
    cfg: &SpeleothemClusterConfig,
    x_radius: i32,
    z_radius: i32,
    dx: i32,
    dz: i32,
) -> f64 {
    let x_distance_from_edge = x_radius - dx.abs();
    let z_distance_from_edge = z_radius - dz.abs();
    let distance_from_edge = x_distance_from_edge.min(z_distance_from_edge);
    mth_clamped_map_f32(
        distance_from_edge as f32,
        0.0f32,
        cfg.max_distance_from_edge_affecting_chance_of_speleothem as f32,
        cfg.chance_of_speleothem_at_max_distance_from_center,
        1.0f32,
    ) as f64
}

fn cluster_get_speleothem_height(
    random: &mut WorldgenRandom,
    cfg: &SpeleothemClusterConfig,
    dx: i32,
    dz: i32,
    density: f32,
    max_height: i32,
) -> i32 {
    if random.next_float() > density {
        return 0;
    }
    let distance_from_center = dx.abs() + dz.abs();
    let max_distance = cfg.max_distance_from_center_affecting_height_bias as f64;
    let factor = (distance_from_center as f64 - 0.0) / (max_distance - 0.0);
    let height_mean_double = if factor < 0.0 {
        max_height as f64 / 2.0
    } else if factor > 1.0 {
        0.0
    } else {
        (max_height as f64 / 2.0) + factor * (0.0 - max_height as f64 / 2.0)
    };
    let height_mean = height_mean_double as f32;
    clamped_normal_float_sample(
        random,
        height_mean,
        cfg.height_deviation as f32,
        0.0f32,
        max_height as f32,
    ) as i32
}

fn cluster_get_max_height_for_this_column(
    cfg: &SpeleothemClusterConfig,
    scanned_column: Column,
    cluster_height: i32,
) -> i32 {
    if cfg.placement_mode != PlacementMode::FloorAndCeiling
        && let Some(h) = scanned_column.get_height()
    {
        return cluster_height.min(h);
    }
    cluster_height
}

fn cluster_filter_placement_column(cfg: &SpeleothemClusterConfig, scanned: Column) -> Column {
    let floor = if cfg.placement_mode != PlacementMode::CeilingOnly {
        scanned.get_floor()
    } else {
        None
    };
    let ceiling = if cfg.placement_mode != PlacementMode::FloorOnly {
        scanned.get_ceiling()
    } else {
        None
    };
    Column::create(floor, ceiling)
}

fn cluster_can_be_adjacent_to_water(data: &VanillaData, state: u32) -> bool {
    data.block_tags
        .contains("minecraft:base_stone_overworld", data.blocks.name(state))
        || is_water_fluid(data, state)
}

fn cluster_can_place_pool(
    level: &dyn LevelView,
    cfg: &SpeleothemClusterConfig,
    pos: (i32, i32, i32),
) -> bool {
    let state = level.get_block(pos.0, pos.1, pos.2);
    let data = level.data();
    let name = data.blocks.name(state);
    if name == "minecraft:water" || name == cfg.base_block || name == cfg.pointed_block {
        return false;
    }
    let above = level.get_block(pos.0, pos.1 + 1, pos.2);
    if is_water_fluid(data, above) {
        return false;
    }
    for off in HORIZONTAL_OFFSETS.iter() {
        let neighbor = level.get_block(pos.0 + off[0], pos.1 + off[1], pos.2 + off[2]);
        if !cluster_can_be_adjacent_to_water(level.data(), neighbor) {
            return false;
        }
    }
    let below = level.get_block(pos.0, pos.1 - 1, pos.2);
    cluster_can_be_adjacent_to_water(level.data(), below)
}

fn cluster_replace_blocks_with_base_blocks(
    level: &mut dyn LevelView,
    cfg: &SpeleothemClusterConfig,
    first_pos: (i32, i32, i32),
    max_count: i32,
    direction: usize,
) {
    let off = DIR_OFFSETS[direction];
    let mut pos = first_pos;
    for _ in 0..max_count {
        if !place_base_block_if_possible(level, pos, &cfg.base_block, &cfg.replaceable_blocks) {
            return;
        }
        pos = (pos.0 + off[0], pos.1 + off[1], pos.2 + off[2]);
    }
}

fn cluster_available_speleothem_height(
    level: &dyn LevelView,
    base_pos: (i32, i32, i32),
    direction: usize,
    desired_height: i32,
    allow_water: bool,
) -> i32 {
    let off = DIR_OFFSETS[direction];
    let mut pos = base_pos;
    let mut available = 0;
    while available < desired_height
        && cluster_can_place_at(
            level.data(),
            level.get_block(pos.0, pos.1, pos.2),
            allow_water,
        )
    {
        available += 1;
        pos = (pos.0 + off[0], pos.1 + off[1], pos.2 + off[2]);
    }
    available
}

#[allow(clippy::too_many_arguments)]
fn cluster_place_column(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    cfg: &SpeleothemClusterConfig,
    pos: (i32, i32, i32),
    dx: i32,
    dz: i32,
    chance_of_water: f32,
    chance_of_stalagmite_or_stalactite: f64,
    cluster_height: i32,
    density: f32,
) {
    let base_column = {
        let data = level.data();
        column_scan(
            level,
            pos,
            cfg.floor_to_ceiling_search_range,
            |s| cluster_can_place_at(data, s, cfg.allow_water_placement),
            |s| is_neither_empty_nor_water(data, s),
        )
    };
    let Some(scanned_column) = base_column else {
        return;
    };
    let placement_column = cluster_filter_placement_column(cfg, scanned_column);
    let ceiling = placement_column.get_ceiling();
    let base_floor = placement_column.get_floor();
    if ceiling.is_none() && base_floor.is_none() {
        return;
    }
    let want_pool = random.next_float() < chance_of_water;
    let column = if want_pool
        && let Some(floor_y) = base_floor
        && cluster_can_place_pool(level, cfg, (pos.0, floor_y, pos.2))
    {
        let water_state = default_state(level.data(), "minecraft:water");
        level.set_block(pos.0, floor_y, pos.2, water_state);
        placement_column.with_floor(Some(floor_y - 1))
    } else {
        placement_column
    };
    let floor = column.get_floor();
    let want_stalactite = random.next_double() < chance_of_stalagmite_or_stalactite;
    let stalactite_height = if let Some(ceiling_y) = ceiling
        && want_stalactite
        && !is_lava_block(level.data(), level.get_block(pos.0, ceiling_y, pos.2))
    {
        let ceiling_thickness = cfg.speleothem_block_layer_thickness.sample(random);
        cluster_replace_blocks_with_base_blocks(
            level,
            cfg,
            (pos.0, ceiling_y, pos.2),
            ceiling_thickness,
            1, // Direction.UP
        );
        let mut max_height =
            cluster_get_max_height_for_this_column(cfg, scanned_column, cluster_height);
        if cfg.placement_mode == PlacementMode::FloorAndCeiling
            && let Some(floor_y) = floor
        {
            max_height = cluster_height.min(ceiling_y - floor_y);
        }
        cluster_get_speleothem_height(random, cfg, dx, dz, density, max_height)
    } else {
        0
    };
    let want_stalagmite = random.next_double() < chance_of_stalagmite_or_stalactite;
    let stalagmite_height = if let Some(floor_y) = floor
        && want_stalagmite
        && !is_lava_block(level.data(), level.get_block(pos.0, floor_y, pos.2))
    {
        let floor_thickness = cfg.speleothem_block_layer_thickness.sample(random);
        cluster_replace_blocks_with_base_blocks(
            level,
            cfg,
            (pos.0, floor_y, pos.2),
            floor_thickness,
            0, // Direction.DOWN
        );
        if ceiling.is_some() {
            let diff = cfg.max_stalagmite_stalactite_height_diff;
            let jitter = random_between_inclusive(random, -diff, diff);
            (stalactite_height + jitter).max(0)
        } else {
            let max_height =
                cluster_get_max_height_for_this_column(cfg, scanned_column, cluster_height);
            cluster_get_speleothem_height(random, cfg, dx, dz, density, max_height)
        }
    } else {
        0
    };
    let (actual_stalactite_height, actual_stalagmite_height) =
        if let (Some(ceiling_y), Some(floor_y)) = (ceiling, floor) {
            if ceiling_y - stalactite_height <= floor_y + stalagmite_height {
                let lowest_stalactite_bottom = (ceiling_y - stalactite_height).max(floor_y + 1);
                let highest_stalagmite_top = (floor_y + stalagmite_height).min(ceiling_y - 1);
                let actual_stalactite_bottom = random_between_inclusive(
                    random,
                    lowest_stalactite_bottom,
                    highest_stalagmite_top + 1,
                );
                let actual_stalagmite_top = actual_stalactite_bottom - 1;
                (
                    ceiling_y - actual_stalactite_bottom,
                    actual_stalagmite_top - floor_y,
                )
            } else {
                (stalactite_height, stalagmite_height)
            }
        } else {
            (stalactite_height, stalagmite_height)
        };
    let actual_stalactite_height = if let Some(ceiling_y) = ceiling {
        cluster_available_speleothem_height(
            level,
            (pos.0, ceiling_y - 1, pos.2),
            0, // Direction.DOWN
            actual_stalactite_height,
            cfg.allow_water_placement,
        )
    } else {
        actual_stalactite_height
    };
    let actual_stalagmite_height = if let Some(floor_y) = floor {
        cluster_available_speleothem_height(
            level,
            (pos.0, floor_y + 1, pos.2),
            1, // Direction.UP
            actual_stalagmite_height,
            cfg.allow_water_placement,
        )
    } else {
        actual_stalagmite_height
    };
    let merge_tips = random.next_bool()
        && actual_stalactite_height > 0
        && actual_stalagmite_height > 0
        && column.get_height().is_some()
        && actual_stalactite_height + actual_stalagmite_height == column.get_height().unwrap();
    if let Some(ceiling_y) = ceiling {
        grow_speleothem(
            level,
            (pos.0, ceiling_y - 1, pos.2),
            0, // Direction.DOWN
            actual_stalactite_height,
            merge_tips,
            &cfg.base_block,
            &cfg.pointed_block,
            &cfg.replaceable_blocks,
            cfg.base_block_transformer,
        );
    }
    if let Some(floor_y) = floor {
        grow_speleothem(
            level,
            (pos.0, floor_y + 1, pos.2),
            1, // Direction.UP
            actual_stalagmite_height,
            merge_tips,
            &cfg.base_block,
            &cfg.pointed_block,
            &cfg.replaceable_blocks,
            cfg.base_block_transformer,
        );
    }
}

/// `SpeleothemClusterFeature#place`（26.4.1 字节码）。
pub fn place_speleothem_cluster(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    cfg: &SpeleothemClusterConfig,
) -> bool {
    let origin_state = level.get_block(pos.0, pos.1, pos.2);
    if !is_empty_or_water(level.data(), origin_state) {
        return false;
    }
    let height = cfg.height.sample(random);
    let wetness = cfg.wetness.sample(random);
    let density = cfg.density.sample(random);
    let x_radius = cfg.radius.sample(random);
    let z_radius = cfg.radius.sample(random);
    for dx in -x_radius..=x_radius {
        for dz in -z_radius..=z_radius {
            let chance = cluster_get_chance(cfg, x_radius, z_radius, dx, dz);
            let p = (pos.0 + dx, pos.1, pos.2 + dz);
            cluster_place_column(
                level, random, cfg, p, dx, dz, wetness, chance, height, density,
            );
        }
    }
    true
}

// ---------------------------------------------------------------------------
// large_speleothem
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct LargeSpeleothemConfig {
    pub base_block: String,
    pub replaceable_blocks: HolderSet,
    pub floor_to_ceiling_search_range: i32,
    pub column_radius: IntProvider,
    pub height_scale: FloatProvider,
    pub max_column_radius_to_cave_height_ratio: f32,
    pub stalactite_bluntness: FloatProvider,
    pub stalagmite_bluntness: FloatProvider,
    pub wind_speed: FloatProvider,
    pub min_radius_for_wind: i32,
    pub min_bluntness_for_wind: f32,
}

pub fn parse_large_speleothem(
    data: &VanillaData,
    config: &Value,
) -> WorldResult<LargeSpeleothemConfig> {
    let ctx = "large_speleothem";
    let base_state = parse_state_json(data, require(config, "base_block", ctx)?)?;
    Ok(LargeSpeleothemConfig {
        base_block: data.blocks.name(base_state).to_string(),
        replaceable_blocks: HolderSet::from_json(require(config, "replaceable_blocks", ctx)?)?,
        floor_to_ceiling_search_range: opt_i32(config, "floor_to_ceiling_search_range", 30),
        column_radius: IntProvider::from_json(require(config, "column_radius", ctx)?)?,
        height_scale: FloatProvider::from_json(require(config, "height_scale", ctx)?)?,
        max_column_radius_to_cave_height_ratio: req_f32(
            config,
            "max_column_radius_to_cave_height_ratio",
            ctx,
        )?,
        stalactite_bluntness: FloatProvider::from_json(require(
            config,
            "stalactite_bluntness",
            ctx,
        )?)?,
        stalagmite_bluntness: FloatProvider::from_json(require(
            config,
            "stalagmite_bluntness",
            ctx,
        )?)?,
        wind_speed: FloatProvider::from_json(require(config, "wind_speed", ctx)?)?,
        min_radius_for_wind: req_i32(config, "min_radius_for_wind", ctx)?,
        min_bluntness_for_wind: req_f32(config, "min_bluntness_for_wind", ctx)?,
    })
}

struct WindOffsetter {
    origin_y: i32,
    wind_speed: Option<(f64, f64)>,
    max_offset: i32,
}

impl WindOffsetter {
    fn new(
        origin_y: i32,
        random: &mut WorldgenRandom,
        wind_speed_range: &FloatProvider,
        max_offset: i32,
    ) -> Self {
        let speed = wind_speed_range.sample(random);
        let direction = mth_random_between(random, 0.0f32, std::f32::consts::PI);
        let wind_x = (mth_cos(direction as f64) * speed) as f64;
        let wind_z = (mth_sin(direction as f64) * speed) as f64;
        Self {
            origin_y,
            wind_speed: Some((wind_x, wind_z)),
            max_offset,
        }
    }

    fn no_wind() -> Self {
        Self {
            origin_y: 0,
            wind_speed: None,
            max_offset: 0,
        }
    }

    fn offset(&self, pos: (i32, i32, i32)) -> (i32, i32, i32) {
        let Some((wx, wz)) = self.wind_speed else {
            return pos;
        };
        let dy = (self.origin_y - pos.1) as f64;
        let dx = (mth_floor_f64(wx * dy) as i64)
            .clamp(-(self.max_offset as i64), self.max_offset as i64) as i32;
        let dz = (mth_floor_f64(wz * dy) as i64)
            .clamp(-(self.max_offset as i64), self.max_offset as i64) as i32;
        (pos.0 + dx, pos.1, pos.2 + dz)
    }
}

struct LargeSpeleothemState {
    base_block: String,
    root: (i32, i32, i32),
    pointing_up: bool,
    radius: i32,
    bluntness: f64,
    scale: f64,
}

impl LargeSpeleothemState {
    fn new(
        base_block: &str,
        root: (i32, i32, i32),
        pointing_up: bool,
        radius: i32,
        bluntness: f64,
        scale: f64,
    ) -> Self {
        Self {
            base_block: base_block.to_string(),
            root,
            pointing_up,
            radius,
            bluntness,
            scale,
        }
    }

    fn get_height(&self) -> i32 {
        self.get_height_at_radius(0.0f32)
    }

    fn get_height_at_radius(&self, check_radius: f32) -> i32 {
        speleothem_height(
            check_radius as f64,
            self.radius as f64,
            self.scale,
            self.bluntness,
        ) as i32
    }

    fn is_suitable_for_wind(&self, min_radius_for_wind: i32, min_bluntness_for_wind: f32) -> bool {
        self.radius >= min_radius_for_wind && self.bluntness >= min_bluntness_for_wind as f64
    }

    fn move_back_until_base_is_inside_stone_and_shrink_radius_if_necessary(
        &mut self,
        level: &dyn LevelView,
        wind: &WindOffsetter,
    ) -> bool {
        while self.radius > 1 {
            let mut new_root = self.root;
            let max_tries = 10.min(self.get_height());
            for _ in 0..max_tries {
                let state = level.get_block(new_root.0, new_root.1, new_root.2);
                if is_lava_block(level.data(), state) {
                    return false;
                }
                let wind_pos = wind.offset(new_root);
                if is_circle_mostly_embedded_in_stone(level, wind_pos, self.radius) {
                    self.root = new_root;
                    return true;
                }
                if self.pointing_up {
                    new_root.1 -= 1;
                } else {
                    new_root.1 += 1;
                }
            }
            self.radius /= 2;
        }
        false
    }

    fn place_blocks(
        &self,
        level: &mut dyn LevelView,
        random: &mut WorldgenRandom,
        wind: &WindOffsetter,
    ) {
        for dx in -self.radius..=self.radius {
            for dz in -self.radius..=self.radius {
                let current_radius = ((dx * dx + dz * dz) as f32).sqrt();
                if current_radius > self.radius as f32 {
                    continue;
                }
                let mut height = self.get_height_at_radius(current_radius);
                if height <= 0 {
                    continue;
                }
                if (random.next_float() as f64) < 0.2 {
                    height = (height as f32 * mth_random_between(random, 0.8f32, 1.0f32)) as i32;
                }
                let mut pos = (self.root.0 + dx, self.root.1, self.root.2 + dz);
                let mut has_been_out_of_stone = false;
                let max_y = if self.pointing_up {
                    level.get_height(HeightmapType::WorldSurfaceWg, pos.0, pos.2)
                } else {
                    i32::MAX
                };
                let mut skip_column = false;
                for _ in 0..height {
                    if pos.1 >= max_y {
                        break;
                    }
                    let wind_adjusted = wind.offset(pos);
                    let state = level.get_block(wind_adjusted.0, wind_adjusted.1, wind_adjusted.2);
                    if is_empty_or_water_or_lava(level.data(), state) {
                        has_been_out_of_stone = true;
                        let base_state = default_state(level.data(), &self.base_block);
                        level.set_block(
                            wind_adjusted.0,
                            wind_adjusted.1,
                            wind_adjusted.2,
                            base_state,
                        );
                    } else if has_been_out_of_stone {
                        let is_base_stone = level.data().block_tags.contains(
                            "minecraft:base_stone_overworld",
                            level.data().blocks.name(state),
                        );
                        if is_base_stone {
                            skip_column = true;
                            break;
                        }
                    }
                    if self.pointing_up {
                        pos.1 += 1;
                    } else {
                        pos.1 -= 1;
                    }
                }
                if skip_column {
                    continue;
                }
            }
        }
    }
}

/// `LargeSpeleothemFeature#place`（26.4.1 字节码）。
pub fn place_large_speleothem(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    cfg: &LargeSpeleothemConfig,
) -> bool {
    let origin_state = level.get_block(pos.0, pos.1, pos.2);
    if !is_empty_or_water(level.data(), origin_state) {
        return false;
    }
    let column = {
        let data = level.data();
        column_scan(
            level,
            pos,
            cfg.floor_to_ceiling_search_range,
            |s| is_empty_or_water(data, s),
            |s| is_base_or_lava(data, s, &cfg.base_block, &cfg.replaceable_blocks),
        )
    };
    let Some(Column::Range {
        floor: column_floor,
        ceiling: column_ceiling,
    }) = column
    else {
        return false;
    };
    let column_height = column_ceiling - column_floor - 1;
    if column_height < 4 {
        return false;
    }
    let max_column_radius_based_on_column_height =
        (column_height as f32 * cfg.max_column_radius_to_cave_height_ratio) as i32;
    let max_column_radius = max_column_radius_based_on_column_height.clamp(
        cfg.column_radius.min_inclusive(),
        cfg.column_radius.max_inclusive(),
    );
    let radius =
        random_between_inclusive(random, cfg.column_radius.min_inclusive(), max_column_radius);
    let stalactite_bluntness = cfg.stalactite_bluntness.sample(random) as f64;
    let stalactite_scale = cfg.height_scale.sample(random) as f64;
    let mut stalactite = LargeSpeleothemState::new(
        &cfg.base_block,
        (pos.0, column_ceiling - 1, pos.2),
        false,
        radius,
        stalactite_bluntness,
        stalactite_scale,
    );
    let stalagmite_bluntness = cfg.stalagmite_bluntness.sample(random) as f64;
    let stalagmite_scale = cfg.height_scale.sample(random) as f64;
    let mut stalagmite = LargeSpeleothemState::new(
        &cfg.base_block,
        (pos.0, column_floor + 1, pos.2),
        true,
        radius,
        stalagmite_bluntness,
        stalagmite_scale,
    );
    let wind = if stalactite
        .is_suitable_for_wind(cfg.min_radius_for_wind, cfg.min_bluntness_for_wind)
        && stalagmite.is_suitable_for_wind(cfg.min_radius_for_wind, cfg.min_bluntness_for_wind)
    {
        WindOffsetter::new(pos.1, random, &cfg.wind_speed, 16 - radius)
    } else {
        WindOffsetter::no_wind()
    };
    let stalactite_embedded = stalactite
        .move_back_until_base_is_inside_stone_and_shrink_radius_if_necessary(level, &wind);
    let stalagmite_embedded = stalagmite
        .move_back_until_base_is_inside_stone_and_shrink_radius_if_necessary(level, &wind);
    if stalactite_embedded {
        stalactite.place_blocks(level, random, &wind);
    }
    if stalagmite_embedded {
        stalagmite.place_blocks(level, random, &wind);
    }
    true
}

// ---------------------------------------------------------------------------
// crevasse
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub struct CrevasseConfig {
    pub max_width: i32,
    pub max_length: i32,
    pub min_footprint: i32,
    pub cursor_surface_search_range: i32,
    pub column_surface_search_range: i32,
    pub twistiness: f32,
    pub tapering: f32,
    pub turn_factor: f32,
    pub carve_depth: IntProvider,
    pub fill_depth: IntProvider,
    pub surface_block: BlockStateProvider,
    pub fill_block: BlockStateProvider,
    pub carvable_blocks: BlockPredicate,
    pub acceptable_barrier: BlockPredicate,
}

pub fn parse_crevasse(data: &VanillaData, config: &Value) -> WorldResult<CrevasseConfig> {
    let ctx = "crevasse";
    Ok(CrevasseConfig {
        max_width: req_i32(config, "max_width", ctx)?,
        max_length: req_i32(config, "max_length", ctx)?,
        min_footprint: req_i32(config, "min_footprint", ctx)?,
        cursor_surface_search_range: req_i32(config, "cursor_surface_search_range", ctx)?,
        column_surface_search_range: req_i32(config, "column_surface_search_range", ctx)?,
        twistiness: req_f32(config, "twistiness", ctx)?,
        tapering: req_f32(config, "tapering", ctx)?,
        turn_factor: req_f32(config, "turn_factor", ctx)?,
        carve_depth: IntProvider::from_json(require(config, "carve_depth", ctx)?)?,
        fill_depth: IntProvider::from_json(require(config, "fill_depth", ctx)?)?,
        surface_block: BlockStateProvider::from_json(data, require(config, "surface_block", ctx)?)?,
        fill_block: BlockStateProvider::from_json(data, require(config, "fill_block", ctx)?)?,
        carvable_blocks: BlockPredicate::from_json(data, require(config, "carvable_blocks", ctx)?)?,
        acceptable_barrier: BlockPredicate::from_json(
            data,
            require(config, "acceptable_barrier", ctx)?,
        )?,
    })
}

#[derive(Debug, Clone, Copy)]
struct CrevasseSurface {
    pos: (i32, i32, i32),
    block: u32,
}

#[derive(Debug, Clone, Copy)]
struct CarveColumn {
    surface_pos: (i32, i32, i32),
    original_surface_block: u32,
    depth: i32,
}

impl CarveColumn {
    fn bottom_y(&self) -> i32 {
        self.surface_pos.1 - self.depth
    }

    fn contains_y(&self, y: i32) -> bool {
        y >= self.bottom_y() && y <= self.surface_pos.1
    }
}

fn crevasse_find_carvable_surface(
    level: &dyn LevelView,
    center: (i32, i32, i32),
    search_range: i32,
    cfg: &CrevasseConfig,
) -> Option<CrevasseSurface> {
    let pos = (center.0, center.1 + search_range / 2, center.2);
    let mut is_block_above_empty =
        level
            .data()
            .blocks
            .is_air(level.get_block(pos.0, pos.1 + 1, pos.2));
    let min_y = level.min_y().max(pos.1 - search_range);
    let mut y = pos.1;
    while y >= min_y {
        let block = level.get_block(pos.0, y, pos.2);
        if cfg.carvable_blocks.test(level, pos.0, y, pos.2) && is_block_above_empty {
            return Some(CrevasseSurface {
                pos: (pos.0, y, pos.2),
                block,
            });
        }
        is_block_above_empty = level.data().blocks.is_air(block);
        y -= 1;
    }
    None
}

fn crevasse_find_column(
    columns: &HashMap<(i32, i32), CarveColumn>,
    x: i32,
    z: i32,
) -> Option<CarveColumn> {
    columns.get(&(x, z)).copied()
}

fn crevasse_get_fill_level(
    columns: &HashMap<(i32, i32), CarveColumn>,
    origin_surface_y: i32,
    fill_depth: i32,
) -> i32 {
    let lowest_y = columns
        .values()
        .map(|c| c.surface_pos.1)
        .min()
        .unwrap_or(origin_surface_y);
    (origin_surface_y - fill_depth).min(lowest_y - 1)
}

fn crevasse_has_steep_neighbor(
    columns: &HashMap<(i32, i32), CarveColumn>,
    column: &CarveColumn,
) -> bool {
    for off in HORIZONTAL_OFFSETS.iter() {
        let neighbor_pos = (
            column.surface_pos.0 + off[0],
            column.surface_pos.1,
            column.surface_pos.2 + off[2],
        );
        if let Some(neighbor) = crevasse_find_column(columns, neighbor_pos.0, neighbor_pos.2)
            && (column.surface_pos.1 - neighbor.surface_pos.1).abs() > 1
        {
            return true;
        }
    }
    false
}

fn crevasse_remove_disconnected_columns(
    columns: &mut HashMap<(i32, i32), CarveColumn>,
    origin_surface_pos: (i32, i32, i32),
) {
    let Some(origin_column) =
        crevasse_find_column(columns, origin_surface_pos.0, origin_surface_pos.2)
    else {
        columns.clear();
        return;
    };
    if crevasse_has_steep_neighbor(columns, &origin_column) {
        columns.clear();
        return;
    }
    let mut connected_columns = vec![origin_column];
    let mut processed_columns: HashSet<(i32, i32)> =
        HashSet::from([(origin_surface_pos.0, origin_surface_pos.2)]);
    let mut index = 0;
    while index < connected_columns.len() {
        let column = connected_columns[index];
        for off in HORIZONTAL_OFFSETS.iter() {
            let neighbor_pos = (
                column.surface_pos.0 + off[0],
                column.surface_pos.1,
                column.surface_pos.2 + off[2],
            );
            let Some(neighbor) = crevasse_find_column(columns, neighbor_pos.0, neighbor_pos.2)
            else {
                continue;
            };
            let key = (neighbor_pos.0, neighbor_pos.2);
            if processed_columns.contains(&key) {
                continue;
            }
            if crevasse_has_steep_neighbor(columns, &neighbor) {
                continue;
            }
            connected_columns.push(neighbor);
            processed_columns.insert(key);
        }
        index += 1;
    }
    columns.clear();
    for column in connected_columns {
        columns.insert((column.surface_pos.0, column.surface_pos.2), column);
    }
}

#[allow(clippy::too_many_arguments)]
fn crevasse_append_branch_columns(
    columns: &mut HashMap<(i32, i32), CarveColumn>,
    level: &dyn LevelView,
    origin_surface_pos: (i32, i32, i32),
    branch_length: i32,
    carve_depth: i32,
    yaw: f32,
    random: &mut WorldgenRandom,
    cfg: &CrevasseConfig,
) {
    let mut cursor_x = origin_surface_pos.0 as f64;
    let mut cursor_z = origin_surface_pos.2 as f64;
    let mut previous_surface_y = origin_surface_pos.1;
    let mut yaw_acceleration = 0.0f32;
    let mut yaw = yaw;
    for step in 0..branch_length {
        cursor_x += (yaw as f64).cos();
        cursor_z += (yaw as f64).sin();
        let turn_direction = random.next_gaussian() as f32;
        let turn_magnitude = random.next_float();
        yaw_acceleration *= 0.5f32;
        yaw_acceleration += turn_direction * turn_magnitude * cfg.twistiness;
        yaw += yaw_acceleration * cfg.turn_factor;
        let block_x = mth_floor_f64(cursor_x);
        let block_z = mth_floor_f64(cursor_z);
        let Some(surface) = crevasse_find_carvable_surface(
            level,
            (block_x, previous_surface_y, block_z),
            cfg.cursor_surface_search_range,
            cfg,
        ) else {
            continue;
        };
        let progress = step as f32 / branch_length as f32;
        let taper = 1.0f32 - progress * cfg.tapering;
        let radius = (cfg.max_width as f32 * 0.5f32 * taper).max(0.5f32);
        let radius_squared = radius * radius;
        let max_depth = ((carve_depth as f32 * taper) as i32).max(1);
        let expanded_radius = mth_ceil_f32(radius);
        for x in (block_x - expanded_radius)..=(block_x + expanded_radius) {
            for z in (block_z - expanded_radius)..=(block_z + expanded_radius) {
                let dx = x - block_x;
                let dz = z - block_z;
                let length_squared = (dx as f32) * (dx as f32) + (dz as f32) * (dz as f32);
                if length_squared > radius_squared {
                    continue;
                }
                let key = (x, z);
                if columns.contains_key(&key) {
                    continue;
                }
                let Some(column_surface) = crevasse_find_carvable_surface(
                    level,
                    (x, surface.pos.1, z),
                    cfg.column_surface_search_range,
                    cfg,
                ) else {
                    continue;
                };
                let mut test_pos = (
                    column_surface.pos.0,
                    column_surface.pos.1 - 1,
                    column_surface.pos.2,
                );
                let mut depth = 1;
                while depth < max_depth
                    && cfg
                        .carvable_blocks
                        .test(level, test_pos.0, test_pos.1, test_pos.2)
                {
                    test_pos.1 -= 1;
                    depth += 1;
                }
                columns.insert(
                    key,
                    CarveColumn {
                        surface_pos: column_surface.pos,
                        original_surface_block: column_surface.block,
                        depth: depth - 1,
                    },
                );
            }
        }
        previous_surface_y = surface.pos.1;
    }
}

fn crevasse_would_expose_side_liquid(level: &dyn LevelView, pos: (i32, i32, i32)) -> bool {
    for off in HORIZONTAL_OFFSETS.iter() {
        let state = level.get_block(pos.0 + off[0], pos.1 + off[1], pos.2 + off[2]);
        if fluid_id_of_state(level.data(), state) != "empty" {
            return true;
        }
    }
    false
}

fn crevasse_seal_external_sides(
    level: &mut dyn LevelView,
    columns: &HashMap<(i32, i32), CarveColumn>,
    column: &CarveColumn,
    pos: (i32, i32, i32),
    placement_block: &str,
    cfg: &CrevasseConfig,
) {
    for off in HORIZONTAL_OFFSETS.iter() {
        let neighbor_pos = (pos.0 + off[0], pos.1 + off[1], pos.2 + off[2]);
        if cfg
            .acceptable_barrier
            .test(level, neighbor_pos.0, neighbor_pos.1, neighbor_pos.2)
        {
            continue;
        }
        if let Some(neighbor_column) = crevasse_find_column(columns, neighbor_pos.0, neighbor_pos.2)
            && neighbor_column.contains_y(pos.1)
        {
            continue;
        }
        let neighbor_block = level.get_block(neighbor_pos.0, neighbor_pos.1, neighbor_pos.2);
        if level.data().blocks.name(neighbor_block) == placement_block {
            continue;
        }
        level.set_block(
            neighbor_pos.0,
            neighbor_pos.1,
            neighbor_pos.2,
            column.original_surface_block,
        );
    }
}

fn crevasse_seal_filled_bottom(
    level: &mut dyn LevelView,
    column: &CarveColumn,
    pos: (i32, i32, i32),
    fill_block: &str,
    cfg: &CrevasseConfig,
) {
    let below_pos = (pos.0, pos.1 - 1, pos.2);
    if cfg
        .acceptable_barrier
        .test(level, below_pos.0, below_pos.1, below_pos.2)
    {
        return;
    }
    let below_block = level.get_block(below_pos.0, below_pos.1, below_pos.2);
    if level.data().blocks.name(below_block) == fill_block {
        return;
    }
    level.set_block(
        below_pos.0,
        below_pos.1,
        below_pos.2,
        column.original_surface_block,
    );
}

fn crevasse_carve_column(
    level: &mut dyn LevelView,
    columns: &HashMap<(i32, i32), CarveColumn>,
    column: &CarveColumn,
    fill_level: i32,
    random: &mut WorldgenRandom,
    cfg: &CrevasseConfig,
) {
    let air_state = default_state(level.data(), "minecraft:air");
    let carve_min_y = column.bottom_y();
    let mut carved_any_block = false;
    let mut carve_pos = column.surface_pos;
    while carve_pos.1 >= carve_min_y {
        let fill_state =
            cfg.fill_block
                .get_optional_state(level, random, carve_pos.0, carve_pos.1, carve_pos.2);
        let should_fill = fill_state.is_some() && carve_pos.1 <= fill_level;
        if !should_fill && crevasse_would_expose_side_liquid(level, carve_pos) {
            break;
        }
        let placement_block = if should_fill {
            let s = fill_state.unwrap();
            level.data().blocks.name(s).to_string()
        } else {
            "minecraft:air".to_string()
        };
        crevasse_seal_external_sides(level, columns, column, carve_pos, &placement_block, cfg);
        let placement_state = if should_fill {
            fill_state.unwrap()
        } else {
            air_state
        };
        level.set_block(carve_pos.0, carve_pos.1, carve_pos.2, placement_state);
        if should_fill && carve_pos.1 == carve_min_y {
            crevasse_seal_filled_bottom(level, column, carve_pos, &placement_block, cfg);
        }
        carved_any_block = true;
        carve_pos.1 -= 1;
    }
    if carved_any_block
        && let Some(surface_state) = cfg.surface_block.get_optional_state(
            level,
            random,
            column.surface_pos.0,
            column.surface_pos.1,
            column.surface_pos.2,
        )
    {
        level.set_block(
            column.surface_pos.0,
            column.surface_pos.1,
            column.surface_pos.2,
            surface_state,
        );
    }
}

/// `CrevasseFeature#place`（26.4.1 字节码）。
pub fn place_crevasse(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    cfg: &CrevasseConfig,
) -> bool {
    let carve_depth = cfg.carve_depth.sample(random);
    if pos.1 <= level.min_y() + carve_depth {
        return false;
    }
    let branch_length = cfg.max_length / 2;
    let yaw = random.next_float() * (std::f32::consts::PI * 2.0);
    let fill_depth = cfg.fill_depth.sample(random);
    let mut columns: HashMap<(i32, i32), CarveColumn> = HashMap::new();
    for direction in 0..2 {
        let branch_yaw = yaw + (direction as f32) * std::f32::consts::PI;
        crevasse_append_branch_columns(
            &mut columns,
            level,
            pos,
            branch_length,
            carve_depth,
            branch_yaw,
            random,
            cfg,
        );
    }
    crevasse_remove_disconnected_columns(&mut columns, pos);
    if (columns.len() as i32) < cfg.min_footprint {
        return false;
    }
    let fill_level = crevasse_get_fill_level(&columns, pos.1, fill_depth);
    let mut ordered: Vec<CarveColumn> = columns.values().copied().collect();
    ordered.sort_by_key(|c| (c.surface_pos.0, c.surface_pos.2));
    for column in ordered {
        crevasse_carve_column(level, &columns, &column, fill_level, random, cfg);
    }
    true
}
