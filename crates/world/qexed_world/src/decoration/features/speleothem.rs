//! 26.4.1 原版配置特征：`minecraft:speleothem`（`pointed_dripstone` /
//! `sulfur_spike` 使用）。
//!
//! 算法逐条对照 `joined-26.4.1.jar` 官方映射字节码：
//! - `net.minecraft.world.level.levelgen.feature.SpeleothemFeature#place`
//! - `net.minecraft.world.level.levelgen.feature.SpeleothemUtils`
//!   （`getTipDirection`、`createPatchOfBaseBlocks`、`growSpeleothem`、
//!   `buildBaseToTipColumn`、`placeBaseBlockIfPossible`、`isBase`、
//!   `isEmptyOrWater`）
//!
//! `pointed_dripstone` / `sulfur_spike` 是 `simple_random_selector` 包装的
//! 两个内联 `speleothem` 配置（分别向下扫描地板与向上扫描天花板），
//! 由 `placement` 的 `environment_scan` + `offset` 决定生长起点。
//!
//! 限制说明：`LevelView` 无刻调度接口，含水状态按放置当刻的
//! `isWaterAt`（流体为 water）写入 `waterlogged` 属性，不安排后续流体刻。

use serde_json::Value;

use crate::data::VanillaData;
use crate::decoration::level_view::{LevelView, fluid_id_of_state};
use crate::decoration::predicates::{DIR_OFFSETS, HolderSet, parse_state_json};
use crate::error::{WorldError, WorldResult};
use crate::noise::random::WorldgenRandom;

/// `Direction` 顺序与 `DIR_OFFSETS` 一致：DOWN=0, UP=1, NORTH=2,
/// SOUTH=3, WEST=4, EAST=5。
const DOWN: usize = 0;
const UP: usize = 1;
/// `Direction.Plane.HORIZONTAL`：NORTH, EAST, SOUTH, WEST。
const HORIZONTAL: [usize; 4] = [2, 5, 3, 4];

#[derive(Debug, Clone)]
pub struct SpeleothemConfig {
    pub base_state: u32,
    pub base_block: String,
    pub pointed_state: u32,
    pub pointed_block: String,
    pub replaceable_blocks: HolderSet,
    pub chance_of_taller_generation: f32,
    pub chance_of_directional_spread: f32,
    pub chance_of_spread_radius2: f32,
    pub chance_of_spread_radius3: f32,
}

fn require<'a>(config: &'a Value, key: &str, ctx: &str) -> WorldResult<&'a Value> {
    config
        .get(key)
        .filter(|v| !v.is_null())
        .ok_or_else(|| WorldError::Data(format!("{ctx} missing {key}")))
}

fn opt_chance(config: &Value, key: &str, default: f32, ctx: &str) -> WorldResult<f32> {
    match config.get(key).filter(|v| !v.is_null()) {
        Some(v) => {
            let f = v
                .as_f64()
                .ok_or_else(|| WorldError::Data(format!("{ctx} invalid number {key}")))?
                as f32;
            if !(0.0..=1.0).contains(&f) {
                return Err(WorldError::Data(format!("{ctx} {key}={f} outside [0, 1]")));
            }
            Ok(f)
        }
        None => Ok(default),
    }
}

/// `SpeleothemFeature.CODEC`（26.4.1）：
/// `base_block`, `pointed_block`, `replaceable_blocks` 必填，
/// 四个 `chance_of_*` 分别默认 `0.2`, `0.7`, `0.5`, `0.5`。
pub fn parse_speleothem(data: &VanillaData, config: &Value) -> WorldResult<SpeleothemConfig> {
    let ctx = "speleothem";
    let base_state = parse_state_json(data, require(config, "base_block", ctx)?)?;
    let pointed_state = parse_state_json(data, require(config, "pointed_block", ctx)?)?;
    Ok(SpeleothemConfig {
        base_state,
        base_block: data.blocks.name(base_state).to_string(),
        pointed_state,
        pointed_block: data.blocks.name(pointed_state).to_string(),
        replaceable_blocks: HolderSet::from_json(require(config, "replaceable_blocks", ctx)?)?,
        chance_of_taller_generation: opt_chance(config, "chance_of_taller_generation", 0.2, ctx)?,
        chance_of_directional_spread: opt_chance(config, "chance_of_directional_spread", 0.7, ctx)?,
        chance_of_spread_radius2: opt_chance(config, "chance_of_spread_radius2", 0.5, ctx)?,
        chance_of_spread_radius3: opt_chance(config, "chance_of_spread_radius3", 0.5, ctx)?,
    })
}

fn offset(pos: (i32, i32, i32), dir: usize) -> (i32, i32, i32) {
    let d = DIR_OFFSETS[dir];
    (pos.0 + d[0], pos.1 + d[1], pos.2 + d[2])
}

fn is_empty_or_water(data: &VanillaData, state: u32) -> bool {
    data.blocks.is_air(state) || data.blocks.name(state) == "minecraft:water"
}

fn is_in_replaceable(data: &VanillaData, state: u32, cfg: &SpeleothemConfig) -> bool {
    cfg.replaceable_blocks
        .matches(data.blocks.name(state), &data.block_tags)
}

/// `SpeleothemUtils.isBase(state, baseBlock, replaceableBlocks)`：
/// `state.is(baseBlock) || state.is(replaceableBlocks)`。
fn is_base(data: &VanillaData, state: u32, cfg: &SpeleothemConfig) -> bool {
    data.blocks.name(state) == cfg.base_block || is_in_replaceable(data, state, cfg)
}

/// `SpeleothemUtils.getTipDirection`（26.4.1）。
fn get_tip_direction(
    level: &dyn LevelView,
    pos: (i32, i32, i32),
    random: &mut WorldgenRandom,
    cfg: &SpeleothemConfig,
) -> Option<usize> {
    let data = level.data();
    let above = is_base(data, level.get_block(pos.0, pos.1 + 1, pos.2), cfg);
    let below = is_base(data, level.get_block(pos.0, pos.1 - 1, pos.2), cfg);
    if above && below {
        Some(if random.next_bool() { DOWN } else { UP })
    } else if above {
        Some(DOWN)
    } else if below {
        Some(UP)
    } else {
        None
    }
}

/// `SpeleothemUtils.placeBaseBlockIfPossible`。
fn place_base_block_if_possible(
    level: &mut dyn LevelView,
    pos: (i32, i32, i32),
    cfg: &SpeleothemConfig,
) -> bool {
    let state = level.get_block(pos.0, pos.1, pos.2);
    if is_in_replaceable(level.data(), state, cfg) {
        level.set_block(pos.0, pos.1, pos.2, cfg.base_state);
        true
    } else {
        false
    }
}

/// `SpeleothemFeature.createPatchOfBaseBlocks`（26.4.1）。
fn create_patch_of_base_blocks(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    base_pos: (i32, i32, i32),
    cfg: &SpeleothemConfig,
) {
    place_base_block_if_possible(level, base_pos, cfg);
    for &dir in &HORIZONTAL {
        if random.next_float() > cfg.chance_of_directional_spread {
            continue;
        }
        let p1 = offset(base_pos, dir);
        place_base_block_if_possible(level, p1, cfg);
        if random.next_float() <= cfg.chance_of_spread_radius2 {
            let rand_dir = random.next_int_bound(6) as usize;
            let p2 = offset(p1, rand_dir);
            place_base_block_if_possible(level, p2, cfg);
            if random.next_float() <= cfg.chance_of_spread_radius3 {
                let rand_dir = random.next_int_bound(6) as usize;
                let p3 = offset(p2, rand_dir);
                place_base_block_if_possible(level, p3, cfg);
            }
        }
    }
}

fn set_prop_if_present(data: &VanillaData, state: u32, key: &str, value: &str) -> u32 {
    let name = data.blocks.name(state);
    if data
        .blocks
        .block_properties(name)
        .iter()
        .any(|(k, _)| k == key)
    {
        data.blocks.with_property(state, key, value)
    } else {
        state
    }
}

/// `SpeleothemUtils.createPointedBlock`：
/// `defaultBlockState(pointedBlock)` + `vertical_direction` + `thickness`。
fn create_pointed_block(
    data: &VanillaData,
    cfg: &SpeleothemConfig,
    tip_direction: usize,
    thickness: &str,
) -> u32 {
    let dir_name = match tip_direction {
        DOWN => "down",
        UP => "up",
        2 => "north",
        3 => "south",
        4 => "west",
        _ => "east",
    };
    let with_dir = set_prop_if_present(data, cfg.pointed_state, "vertical_direction", dir_name);
    set_prop_if_present(data, with_dir, "thickness", thickness)
}

/// `SpeleothemUtils.growSpeleothem` / `buildBaseToTipColumn`（`BaseBlockTransformer.NONE`）。
fn grow_speleothem(
    level: &mut dyn LevelView,
    start_pos: (i32, i32, i32),
    tip_direction: usize,
    height: i32,
    cfg: &SpeleothemConfig,
) {
    let opposite = tip_direction ^ 1;
    let below_base = offset(start_pos, opposite);
    let below_state = level.get_block(below_base.0, below_base.1, below_base.2);
    if !is_base(level.data(), below_state, cfg) {
        return;
    }
    let mut pos = start_pos;
    for remaining in (1..=height).rev() {
        let is_column_base = remaining == height;
        let thickness = if remaining == 2 {
            "frustum"
        } else if remaining == 1 {
            "tip"
        } else if is_column_base {
            "base"
        } else {
            "middle"
        };
        let state = create_pointed_block(level.data(), cfg, tip_direction, thickness);
        let is_pointed = level.data().blocks.name(state) == cfg.pointed_block;
        let final_state = if is_pointed {
            let here = level.get_block(pos.0, pos.1, pos.2);
            let waterlogged = fluid_id_of_state(level.data(), here) == "water";
            set_prop_if_present(
                level.data(),
                state,
                "waterlogged",
                if waterlogged { "true" } else { "false" },
            )
        } else {
            state
        };
        level.set_block(pos.0, pos.1, pos.2, final_state);
        pos = offset(pos, tip_direction);
    }
}

/// `SpeleothemFeature#place`（26.4.1 字节码）。
pub fn place_speleothem(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    cfg: &SpeleothemConfig,
) -> bool {
    let Some(tip_direction) = get_tip_direction(level, pos, random, cfg) else {
        return false;
    };
    let base_pos = offset(pos, tip_direction ^ 1);
    create_patch_of_base_blocks(level, random, base_pos, cfg);

    let taller = random.next_float() < cfg.chance_of_taller_generation;
    let next_pos = offset(pos, tip_direction);
    let next_state = level.get_block(next_pos.0, next_pos.1, next_pos.2);
    let height = if taller && is_empty_or_water(level.data(), next_state) {
        2
    } else {
        1
    };
    grow_speleothem(level, pos, tip_direction, height, cfg);
    true
}
