//! 26.4.1 原版配置特征：`amethyst_geode`（`GeodeFeature`）。
//!
//! 算法逐条对照 `joined-26.4.1.jar` 官方映射字节码
//! `net.minecraft.world.level.levelgen.feature.GeodeFeature#place` 以及
//! `GeodeBlockSettings` / `GeodeLayerSettings` / `GeodeCrackSettings` 的 CODEC：
//! 外层 smooth_basalt、中间 calcite、内层 amethyst_block（8.3% 概率替换为
//! budding_amethyst）、内部空气填充与晶芽/晶簇、crack 空洞生成、
//! `invalid_blocks_threshold` 早期中止以及 `outer_wall_distance` 归一化半径。
//!
//! 说明：原版 `worldGenLevel.getSeed()` 用于初始化晶洞噪声；`LevelView` 未暴露
//! 世界种子，因此 `place_geode` 显式接收 `level_seed` 参数（调用方传入
//! `Region.seed`）。

use serde_json::Value;

use crate::data::VanillaData;
use crate::decoration::level_view::{LevelView, fluid_is_source};
use crate::decoration::predicates::{HolderSet, parse_state_json};
use crate::decoration::providers::IntProvider;
use crate::decoration::state_provider::BlockStateProvider;
use crate::error::{WorldError, WorldResult};
use crate::noise::normal::NormalNoise;
use crate::noise::perlin::Noise;
use crate::noise::random::{RandomSource, WorldgenRandom};

const LAYER_RANGE_MIN: f64 = 0.01;
const LAYER_RANGE_MAX: f64 = 50.0;
const CRACK_SIZE_MIN: f64 = 0.0;
const CRACK_SIZE_MAX: f64 = 5.0;
const CRACK_POINT_OFFSET_MIN: i32 = 0;
const CRACK_POINT_OFFSET_MAX: i32 = 10;

/// `Direction.values()` 顺序：DOWN, UP, NORTH, SOUTH, WEST, EAST。
const DIRECTIONS: [(&str, i32, i32, i32); 6] = [
    ("down", 0, -1, 0),
    ("up", 0, 1, 0),
    ("north", 0, 0, -1),
    ("south", 0, 0, 1),
    ("west", -1, 0, 0),
    ("east", 1, 0, 0),
];

#[derive(Debug)]
pub struct GeodeBlockSettings {
    pub filling_provider: BlockStateProvider,
    pub inner_layer_provider: BlockStateProvider,
    pub alternate_inner_layer_provider: BlockStateProvider,
    pub middle_layer_provider: BlockStateProvider,
    pub outer_layer_provider: BlockStateProvider,
    pub inner_placements: Vec<u32>,
    pub cannot_replace: HolderSet,
    pub invalid_blocks: HolderSet,
}

#[derive(Debug)]
pub struct GeodeLayerSettings {
    pub filling: f64,
    pub inner_layer: f64,
    pub middle_layer: f64,
    pub outer_layer: f64,
}

#[derive(Debug)]
pub struct GeodeCrackSettings {
    pub generate_crack_chance: f64,
    pub base_crack_size: f64,
    pub crack_point_offset: i32,
}

#[derive(Debug)]
pub struct GeodeConfig {
    pub blocks: GeodeBlockSettings,
    pub layers: GeodeLayerSettings,
    pub crack: GeodeCrackSettings,
    pub use_potential_placements_chance: f64,
    pub use_alternate_layer0_chance: f64,
    pub placements_require_layer0_alternate: bool,
    pub outer_wall_distance: IntProvider,
    pub distribution_points: IntProvider,
    pub point_offset: IntProvider,
    pub min_gen_offset: i32,
    pub max_gen_offset: i32,
    pub noise_multiplier: f64,
    pub invalid_blocks_threshold: i32,
}

fn data_err(msg: impl Into<String>) -> WorldError {
    WorldError::Data(msg.into())
}

fn required<'a>(obj: &'a Value, key: &str, ctx: &str) -> WorldResult<&'a Value> {
    obj.get(key)
        .filter(|v| !v.is_null())
        .ok_or_else(|| data_err(format!("geode {ctx} missing {key}")))
}

fn optional_f64(obj: &Value, key: &str, default: f64, min: f64, max: f64) -> WorldResult<f64> {
    let v = match obj.get(key) {
        Some(v) if !v.is_null() => v
            .as_f64()
            .ok_or_else(|| data_err(format!("geode {key} must be a number")))?,
        _ => default,
    };
    if v < min || v > max {
        return Err(data_err(format!("geode {key}={v} outside [{min}, {max}]")));
    }
    Ok(v)
}

fn optional_i32(obj: &Value, key: &str, default: i32) -> WorldResult<i32> {
    match obj.get(key) {
        Some(v) if !v.is_null() => v
            .as_i64()
            .map(|n| n as i32)
            .ok_or_else(|| data_err(format!("geode {key} must be an integer"))),
        _ => Ok(default),
    }
}

fn optional_int_provider(
    obj: &Value,
    key: &str,
    default: IntProvider,
    min: i32,
    max: i32,
) -> WorldResult<IntProvider> {
    let provider = match obj.get(key) {
        Some(v) if !v.is_null() => IntProvider::from_json(v)?,
        _ => default,
    };
    let lo = provider.min_inclusive();
    let hi = provider.max_inclusive();
    if lo < min || hi > max || lo > hi {
        return Err(data_err(format!(
            "geode {key} range [{lo}, {hi}] outside [{min}, {max}]"
        )));
    }
    Ok(provider)
}

fn parse_block_settings(data: &VanillaData, v: &Value) -> WorldResult<GeodeBlockSettings> {
    if !v.is_object() {
        return Err(data_err("geode blocks must be an object".to_string()));
    }
    let provider = |key: &str| -> WorldResult<BlockStateProvider> {
        BlockStateProvider::from_json(data, required(v, key, "blocks")?)
    };
    let placements_arr = required(v, "inner_placements", "blocks")?
        .as_array()
        .ok_or_else(|| data_err("geode blocks.inner_placements must be an array"))?;
    if placements_arr.is_empty() {
        return Err(data_err(
            "geode blocks.inner_placements must be a non-empty list",
        ));
    }
    let mut inner_placements = Vec::with_capacity(placements_arr.len());
    for e in placements_arr {
        inner_placements.push(parse_state_json(data, e)?);
    }
    Ok(GeodeBlockSettings {
        filling_provider: provider("filling_provider")?,
        inner_layer_provider: provider("inner_layer_provider")?,
        alternate_inner_layer_provider: provider("alternate_inner_layer_provider")?,
        middle_layer_provider: provider("middle_layer_provider")?,
        outer_layer_provider: provider("outer_layer_provider")?,
        inner_placements,
        cannot_replace: HolderSet::from_json(required(v, "cannot_replace", "blocks")?)?,
        invalid_blocks: HolderSet::from_json(required(v, "invalid_blocks", "blocks")?)?,
    })
}

fn parse_layer_settings(v: &Value) -> WorldResult<GeodeLayerSettings> {
    if !v.is_object() {
        return Err(data_err("geode layers must be an object".to_string()));
    }
    Ok(GeodeLayerSettings {
        filling: optional_f64(v, "filling", 1.7, LAYER_RANGE_MIN, LAYER_RANGE_MAX)?,
        inner_layer: optional_f64(v, "inner_layer", 2.2, LAYER_RANGE_MIN, LAYER_RANGE_MAX)?,
        middle_layer: optional_f64(v, "middle_layer", 3.2, LAYER_RANGE_MIN, LAYER_RANGE_MAX)?,
        outer_layer: optional_f64(v, "outer_layer", 4.2, LAYER_RANGE_MIN, LAYER_RANGE_MAX)?,
    })
}

fn parse_crack_settings(v: &Value) -> WorldResult<GeodeCrackSettings> {
    if !v.is_object() {
        return Err(data_err("geode crack must be an object".to_string()));
    }
    let generate_crack_chance = optional_f64(v, "generate_crack_chance", 1.0, 0.0, 1.0)?;
    let base_crack_size = optional_f64(v, "base_crack_size", 2.0, CRACK_SIZE_MIN, CRACK_SIZE_MAX)?;
    let crack_point_offset = optional_i32(v, "crack_point_offset", 2)?;
    if !(CRACK_POINT_OFFSET_MIN..=CRACK_POINT_OFFSET_MAX).contains(&crack_point_offset) {
        return Err(data_err(format!(
            "geode crack.crack_point_offset={crack_point_offset} outside [{CRACK_POINT_OFFSET_MIN}, {CRACK_POINT_OFFSET_MAX}]"
        )));
    }
    Ok(GeodeCrackSettings {
        generate_crack_chance,
        base_crack_size,
        crack_point_offset,
    })
}

pub fn parse_geode(data: &VanillaData, config: &Value) -> WorldResult<GeodeConfig> {
    if !config.is_object() {
        return Err(data_err("geode config must be an object".to_string()));
    }
    let blocks = parse_block_settings(data, required(config, "blocks", "config")?)?;
    let layers = parse_layer_settings(required(config, "layers", "config")?)?;
    let crack = parse_crack_settings(required(config, "crack", "config")?)?;
    let use_potential_placements_chance =
        optional_f64(config, "use_potential_placements_chance", 0.35, 0.0, 1.0)?;
    let use_alternate_layer0_chance =
        optional_f64(config, "use_alternate_layer0_chance", 0.0, 0.0, 1.0)?;
    let placements_require_layer0_alternate =
        match config.get("placements_require_layer0_alternate") {
            Some(v) if !v.is_null() => v.as_bool().ok_or_else(|| {
                data_err("geode placements_require_layer0_alternate must be a boolean".to_string())
            })?,
            _ => true,
        };
    let outer_wall_distance = optional_int_provider(
        config,
        "outer_wall_distance",
        IntProvider::Uniform { min: 4, max: 5 },
        1,
        20,
    )?;
    let distribution_points = optional_int_provider(
        config,
        "distribution_points",
        IntProvider::Uniform { min: 3, max: 4 },
        1,
        20,
    )?;
    let point_offset = optional_int_provider(
        config,
        "point_offset",
        IntProvider::Uniform { min: 1, max: 2 },
        0,
        10,
    )?;
    let min_gen_offset = optional_i32(config, "min_gen_offset", -16)?;
    let max_gen_offset = optional_i32(config, "max_gen_offset", 16)?;
    let noise_multiplier = optional_f64(config, "noise_multiplier", 0.05, 0.0, 1.0)?;
    let invalid_blocks_threshold = required(config, "invalid_blocks_threshold", "config")?
        .as_i64()
        .ok_or_else(|| data_err("geode invalid_blocks_threshold must be an integer".to_string()))?
        as i32;
    Ok(GeodeConfig {
        blocks,
        layers,
        crack,
        use_potential_placements_chance,
        use_alternate_layer0_chance,
        placements_require_layer0_alternate,
        outer_wall_distance,
        distribution_points,
        point_offset,
        min_gen_offset,
        max_gen_offset,
        noise_multiplier,
        invalid_blocks_threshold,
    })
}

// ---------------------------------------------------------------------------
// 放置辅助
// ---------------------------------------------------------------------------

fn safe_set_block(
    level: &mut dyn LevelView,
    x: i32,
    y: i32,
    z: i32,
    state: u32,
    cannot_replace: &HolderSet,
) {
    let existing = level.get_block(x, y, z);
    let data = level.data();
    let existing_name = data.blocks.name(existing);
    if !cannot_replace.matches(existing_name, &data.block_tags) {
        level.set_block(x, y, z, state);
    }
}

/// `BlockState.trySetValue(Property, value)`：仅当方块声明了该属性时才修改。
fn try_set_property(data: &VanillaData, state: u32, key: &str, value: &str) -> u32 {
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

/// `BuddingAmethystBlock.canClusterGrowAtState`:
/// `state.isAir() || state.is(Blocks.WATER) && state.getFluidState().isFull()`。
fn can_cluster_grow_at_state(data: &VanillaData, state: u32) -> bool {
    if data.blocks.is_air(state) {
        return true;
    }
    if data.blocks.name(state) != "minecraft:water" {
        return false;
    }
    // `FluidState.isFull()` == `getAmount() == 8`；LiquidBlock 的流体状态缓存中
    // level 0（水源）与 level >= 8（下落满格）的 amount 为 8。
    let level = data
        .blocks
        .prop_str(state, "level")
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(0);
    level == 0 || level >= 8
}

/// `GeodeFeature#place`（26.4.1 字节码）。
///
/// 限制：`LevelView` 无 `scheduleTick` 接口，crack 挖空后邻居流体的
/// `level.scheduleTick(neighbor, fluidType, 0)` 未调用（不影响方块写入结果）。
pub fn place_geode(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    cfg: &GeodeConfig,
    level_seed: i64,
) -> bool {
    let point_count = cfg.distribution_points.sample(random);

    // `NOISE_PARAMETERS.create(new WorldgenRandom(new LegacyRandomSource(level.getSeed())))`,
    // 其中 `NOISE_PARAMETERS = NormalNoise.createParity(-4, {1.0})`。
    // `WorldgenRandom.forkPositional` 直接委托给内部 LegacyRandomSource。
    let mut seed_source = RandomSource::legacy(level_seed);
    let noise = NormalNoise::create_parity(-4, &[1.0]).create(&mut seed_source);

    let mut distribution_points: Vec<((i32, i32, i32), i32)> = Vec::new();
    let wall_distance_factor = point_count as f64 / cfg.outer_wall_distance.max_inclusive() as f64;
    let filling_threshold = 1.0 / cfg.layers.filling.sqrt();
    let inner_layer_threshold = 1.0 / (cfg.layers.inner_layer + wall_distance_factor).sqrt();
    let middle_layer_threshold = 1.0 / (cfg.layers.middle_layer + wall_distance_factor).sqrt();
    let outer_layer_threshold = 1.0 / (cfg.layers.outer_layer + wall_distance_factor).sqrt();
    let crack_size_threshold = 1.0
        / (cfg.crack.base_crack_size
            + random.next_double() / 2.0
            + if point_count > 3 {
                wall_distance_factor
            } else {
                0.0
            })
        .sqrt();
    let should_generate_crack = (random.next_float() as f64) < cfg.crack.generate_crack_chance;

    let mut invalid_count = 0i32;
    for _ in 0..point_count {
        let dx = cfg.outer_wall_distance.sample(random);
        let dy = cfg.outer_wall_distance.sample(random);
        let dz = cfg.outer_wall_distance.sample(random);
        let point = (pos.0 + dx, pos.1 + dy, pos.2 + dz);
        let state = level.get_block(point.0, point.1, point.2);
        let data = level.data();
        let block_name = data.blocks.name(state);
        let is_invalid = data.blocks.is_air(state)
            || cfg
                .blocks
                .invalid_blocks
                .matches(block_name, &data.block_tags);
        if is_invalid {
            invalid_count += 1;
            if invalid_count > cfg.invalid_blocks_threshold {
                return false;
            }
        }
        let point_offset = cfg.point_offset.sample(random);
        distribution_points.push((point, point_offset));
    }

    let mut crack_points: Vec<(i32, i32, i32)> = Vec::new();
    if should_generate_crack {
        let r = random.next_int_bound(4);
        let k = point_count * 2 + 1;
        if r == 0 {
            crack_points.push((pos.0 + k, pos.1 + 7, pos.2));
            crack_points.push((pos.0 + k, pos.1 + 5, pos.2));
            crack_points.push((pos.0 + k, pos.1 + 1, pos.2));
        } else if r == 1 {
            crack_points.push((pos.0, pos.1 + 7, pos.2 + k));
            crack_points.push((pos.0, pos.1 + 5, pos.2 + k));
            crack_points.push((pos.0, pos.1 + 1, pos.2 + k));
        } else if r == 2 {
            crack_points.push((pos.0 + k, pos.1 + 7, pos.2 + k));
            crack_points.push((pos.0 + k, pos.1 + 5, pos.2 + k));
            crack_points.push((pos.0 + k, pos.1 + 1, pos.2 + k));
        } else {
            crack_points.push((pos.0, pos.1 + 7, pos.2));
            crack_points.push((pos.0, pos.1 + 5, pos.2));
            crack_points.push((pos.0, pos.1 + 1, pos.2));
        }
    }

    let mut potential_placements: Vec<(i32, i32, i32)> = Vec::new();
    let cannot_replace = &cfg.blocks.cannot_replace;
    let min_x = (pos.0 + cfg.min_gen_offset).min(pos.0 + cfg.max_gen_offset);
    let max_x = (pos.0 + cfg.min_gen_offset).max(pos.0 + cfg.max_gen_offset);
    let min_y = (pos.1 + cfg.min_gen_offset).min(pos.1 + cfg.max_gen_offset);
    let max_y = (pos.1 + cfg.min_gen_offset).max(pos.1 + cfg.max_gen_offset);
    let min_z = (pos.2 + cfg.min_gen_offset).min(pos.2 + cfg.max_gen_offset);
    let max_z = (pos.2 + cfg.min_gen_offset).max(pos.2 + cfg.max_gen_offset);
    // `BlockPos.betweenClosed` 迭代顺序：x 最内、y 次之、z 最外。
    for z in min_z..=max_z {
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let noise_value =
                    noise.get(x as f64, y as f64, z as f64) as f64 * cfg.noise_multiplier;
                let mut density = 0.0f64;
                for &((px, py, pz), offset) in &distribution_points {
                    let dx = (x - px) as f64;
                    let dy = (y - py) as f64;
                    let dz = (z - pz) as f64;
                    let dist_sqr = dx * dx + dy * dy + dz * dz;
                    density += 1.0 / (dist_sqr + offset as f64).sqrt() + noise_value;
                }
                if density < outer_layer_threshold {
                    continue;
                }
                if density >= filling_threshold {
                    let state = cfg
                        .blocks
                        .filling_provider
                        .get_state(level, random, x, y, z);
                    safe_set_block(level, x, y, z, state, cannot_replace);
                    continue;
                }
                let mut crack_density = 0.0f64;
                for &(cx, cy, cz) in &crack_points {
                    let dx = (x - cx) as f64;
                    let dy = (y - cy) as f64;
                    let dz = (z - cz) as f64;
                    let dist_sqr = dx * dx + dy * dy + dz * dz;
                    crack_density +=
                        1.0 / (dist_sqr + cfg.crack.crack_point_offset as f64).sqrt() + noise_value;
                }
                if should_generate_crack && crack_density >= crack_size_threshold {
                    let air = level
                        .data()
                        .blocks
                        .state_from_string("minecraft:air")
                        .unwrap_or(0);
                    safe_set_block(level, x, y, z, air, cannot_replace);
                    // 原版此处对 6 个邻居非空流体调用 scheduleTick(pos, fluid, 0)；
                    // `LevelView` 无调度接口，该调用不影响方块写入结果。
                    continue;
                }
                if density >= inner_layer_threshold {
                    let alternate = (random.next_float() as f64) < cfg.use_alternate_layer0_chance;
                    let state = if alternate {
                        cfg.blocks
                            .alternate_inner_layer_provider
                            .get_state(level, random, x, y, z)
                    } else {
                        cfg.blocks
                            .inner_layer_provider
                            .get_state(level, random, x, y, z)
                    };
                    safe_set_block(level, x, y, z, state, cannot_replace);
                    if (!cfg.placements_require_layer0_alternate || alternate)
                        && (random.next_float() as f64) < cfg.use_potential_placements_chance
                    {
                        potential_placements.push((x, y, z));
                    }
                } else if density >= middle_layer_threshold {
                    let state = cfg
                        .blocks
                        .middle_layer_provider
                        .get_state(level, random, x, y, z);
                    safe_set_block(level, x, y, z, state, cannot_replace);
                } else if density >= outer_layer_threshold {
                    let state = cfg
                        .blocks
                        .outer_layer_provider
                        .get_state(level, random, x, y, z);
                    safe_set_block(level, x, y, z, state, cannot_replace);
                }
            }
        }
    }

    for &(x, y, z) in &potential_placements {
        let data = level.data();
        let inner = &cfg.blocks.inner_placements;
        let mut placement_state = inner[random.next_int_bound(inner.len() as i32) as usize];
        for &(facing, dx, dy, dz) in &DIRECTIONS {
            placement_state = try_set_property(data, placement_state, "facing", facing);
            let nx = x + dx;
            let ny = y + dy;
            let nz = z + dz;
            let neighbor_state = level.get_block(nx, ny, nz);
            let waterlogged = fluid_is_source(data, neighbor_state);
            placement_state = try_set_property(
                data,
                placement_state,
                "waterlogged",
                if waterlogged { "true" } else { "false" },
            );
            if can_cluster_grow_at_state(data, neighbor_state) {
                safe_set_block(level, nx, ny, nz, placement_state, cannot_replace);
                break;
            }
        }
    }
    true
}
