//! 26.4.1 原版配置特征族：`vegetation_patch`、`waterlogged_vegetation_patch`、
//! `vines`、`fossil`、`bamboo`、`huge_fungus`、`huge_brown_mushroom`、
//! `huge_red_mushroom`、`root_system`。
//!
//! 算法逐条对照 `joined-26.4.1.jar` 官方映射字节码：
//! - `net.minecraft.world.level.levelgen.feature.VegetationPatchFeature`
//! - `net.minecraft.world.level.levelgen.feature.WaterloggedVegetationPatchFeature`
//! - `net.minecraft.world.level.levelgen.feature.VinesFeature`
//! - `net.minecraft.world.level.levelgen.feature.FossilFeature`
//! - `net.minecraft.world.level.levelgen.feature.BambooFeature`
//! - `net.minecraft.world.level.levelgen.feature.HugeFungusFeature`
//! - `net.minecraft.world.level.levelgen.feature.AbstractHugeMushroomFeature`
//! - `net.minecraft.world.level.levelgen.feature.HugeBrownMushroomFeature`
//! - `net.minecraft.world.level.levelgen.feature.HugeRedMushroomFeature`
//! - `net.minecraft.world.level.levelgen.feature.RootSystemFeature`
//!
//! 同时对照了 `StructureTemplate` / `StructurePlaceSettings` / `Rotation` /
//! `Mirror` / `BlockRotProcessor` / `RuleProcessor` / `ProtectedBlockProcessor`
//! 的字节码（化石特征依赖结构模板 NBT 与处理器列表）。

use std::collections::HashMap;

use qexed_nbt::Tag;
use serde_json::Value;

use crate::data::VanillaData;
use crate::decoration::features::FeatureRegistry;
use crate::decoration::level_view::{HeightmapType, LevelView, fluid_id_of_state};
use crate::decoration::placement::place_no_biome_check;
use crate::decoration::predicates::{
    BlockPredicate, DIR_OFFSETS, HolderSet, can_survive, parse_state_json,
};
use crate::decoration::providers::IntProvider;
use crate::decoration::state_provider::BlockStateProvider;
use crate::error::{WorldError, WorldResult};
use crate::noise::random::{RandomSource, WorldgenRandom};

fn provider(data: &VanillaData, v: &Value, what: &str) -> WorldResult<BlockStateProvider> {
    BlockStateProvider::from_json(data, v).map_err(|e| WorldError::Data(format!("{what}: {e}")))
}

fn req_value<'a>(config: &'a Value, key: &str, what: &str) -> WorldResult<&'a Value> {
    config
        .get(key)
        .ok_or_else(|| WorldError::Data(format!("{what} missing {key}")))
}

fn req_f32(config: &Value, key: &str, what: &str, min: f32, max: f32) -> WorldResult<f32> {
    let v = config
        .get(key)
        .and_then(Value::as_f64)
        .ok_or_else(|| WorldError::Data(format!("{what} missing {key}")))? as f32;
    if !(min..=max).contains(&v) {
        return Err(WorldError::Data(format!(
            "{what} {key}={v} outside [{min}, {max}]"
        )));
    }
    Ok(v)
}

fn req_i32(config: &Value, key: &str, what: &str, min: i32, max: i32) -> WorldResult<i32> {
    let v = config
        .get(key)
        .and_then(Value::as_i64)
        .ok_or_else(|| WorldError::Data(format!("{what} missing {key}")))? as i32;
    if !(min..=max).contains(&v) {
        return Err(WorldError::Data(format!(
            "{what} {key}={v} outside [{min}, {max}]"
        )));
    }
    Ok(v)
}

fn req_state(data: &VanillaData, config: &Value, key: &str, what: &str) -> WorldResult<u32> {
    parse_state_json(data, req_value(config, key, what)?)
        .map_err(|e| WorldError::Data(format!("{what} {key}: {e}")))
}

fn req_int_provider(
    config: &Value,
    key: &str,
    what: &str,
    min: i32,
    max: i32,
) -> WorldResult<IntProvider> {
    let p = IntProvider::from_json(req_value(config, key, what)?)?;
    if p.min_inclusive() < min || p.max_inclusive() > max {
        return Err(WorldError::Data(format!(
            "{what} {key} range [{}, {}] outside [{min}, {max}]",
            p.min_inclusive(),
            p.max_inclusive()
        )));
    }
    Ok(p)
}

fn req_predicate(
    data: &VanillaData,
    config: &Value,
    key: &str,
    what: &str,
) -> WorldResult<BlockPredicate> {
    BlockPredicate::from_json(data, req_value(config, key, what)?)
        .map_err(|e| WorldError::Data(format!("{what} {key}: {e}")))
}

fn try_set_bool(data: &VanillaData, state: u32, key: &str, value: bool) -> u32 {
    let name = data.blocks.name(state);
    let has_prop = data
        .blocks
        .block_properties(name)
        .iter()
        .any(|(k, _)| k == key);
    if has_prop {
        data.blocks
            .with_property(state, key, if value { "true" } else { "false" })
    } else {
        state
    }
}

// ---------------------------------------------------------------------------
// VinesFeature (26.4.1)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Default)]
pub struct VinesConfig;

pub fn parse_vines(_data: &VanillaData, _config: &Value) -> WorldResult<VinesConfig> {
    Ok(VinesConfig)
}

/// `VineBlock.isAcceptableNeighbour` -> `MultifaceBlock.canAttachTo`。
///
/// `canAttachTo` 检查邻居的支撑形状或碰撞形状在朝向面的反面上是否满格；
/// `LevelView` 只有逐面 `isFaceSturdy`（支撑形状）与整格碰撞满格标记，
/// 因此以 `isFaceSturdy(opposite) || collisionFullBlock` 近似。
fn vines_acceptable_neighbour(level: &dyn LevelView, x: i32, y: i32, z: i32, dir: usize) -> bool {
    let off = DIR_OFFSETS[dir];
    let neighbor = level.get_block(x + off[0], y + off[1], z + off[2]);
    let data = level.data();
    data.blocks.is_face_sturdy(neighbor, dir ^ 1) || data.blocks.collision_full_block(neighbor)
}

/// `VinesFeature#place`（26.4.1 字节码）。
pub fn place_vines(level: &mut dyn LevelView, pos: (i32, i32, i32)) -> bool {
    if !level.is_empty_block(pos.0, pos.1, pos.2) {
        return false;
    }
    const PROPS: [&str; 6] = ["down", "up", "north", "south", "west", "east"];
    let vine = level
        .data()
        .blocks
        .default_state("minecraft:vine")
        .unwrap_or(0);
    // Direction.values() 顺序：DOWN, UP, NORTH, SOUTH, WEST, EAST；跳过 DOWN。
    for dir in 1..6 {
        if vines_acceptable_neighbour(level, pos.0, pos.1, pos.2, dir) {
            let state = level.data().blocks.with_property(vine, PROPS[dir], "true");
            level.set_block(pos.0, pos.1, pos.2, state);
            return true;
        }
    }
    false
}

// ---------------------------------------------------------------------------
// BambooFeature (26.4.1)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub struct BambooConfig {
    pub probability: f32,
}

pub fn parse_bamboo(_data: &VanillaData, config: &Value) -> WorldResult<BambooConfig> {
    Ok(BambooConfig {
        probability: req_f32(config, "probability", "bamboo", 0.0, 1.0)?,
    })
}

/// `BambooFeature#place`（26.4.1 字节码）。
pub fn place_bamboo(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    cfg: &BambooConfig,
) -> bool {
    let (trunk, final_large, top_large, top_small, podzol) = {
        let data = level.data();
        let trunk = data
            .blocks
            .state(
                "minecraft:bamboo",
                &[("age", "1"), ("leaves", "none"), ("stage", "0")],
            )
            .unwrap_or(0);
        let final_large = data
            .blocks
            .state(
                "minecraft:bamboo",
                &[("age", "1"), ("leaves", "large"), ("stage", "1")],
            )
            .unwrap_or(trunk);
        let top_large = data
            .blocks
            .state(
                "minecraft:bamboo",
                &[("age", "1"), ("leaves", "large"), ("stage", "0")],
            )
            .unwrap_or(trunk);
        let top_small = data
            .blocks
            .state(
                "minecraft:bamboo",
                &[("age", "1"), ("leaves", "small"), ("stage", "0")],
            )
            .unwrap_or(trunk);
        let podzol = data.blocks.default_state("minecraft:podzol").unwrap_or(0);
        (trunk, final_large, top_large, top_small, podzol)
    };
    let mut placed_any = 0;

    let (ox, oy, oz) = pos;
    if level.is_empty_block(ox, oy, oz) {
        // BambooStalkBlock.canSurvive: below state is in #minecraft:supports_bamboo.
        let below = level.get_block(ox, oy - 1, oz);
        let can_survive = level
            .data()
            .block_tags
            .contains("minecraft:supports_bamboo", level.data().blocks.name(below));
        if can_survive {
            let height = random.next_int_bound(12) + 5;
            if random.next_float() < cfg.probability {
                let radius = random.next_int_bound(4) + 1;
                for x in (ox - radius)..=(ox + radius) {
                    for z in (oz - radius)..=(oz + radius) {
                        let dx = x - ox;
                        let dz = z - oz;
                        if dx * dx + dz * dz > radius * radius {
                            continue;
                        }
                        let sy = level.get_height(HeightmapType::WorldSurface, x, z) - 1;
                        let surface = level.get_block(x, sy, z);
                        let replaceable = level.data().block_tags.contains(
                            "minecraft:beneath_bamboo_podzol_replaceable",
                            level.data().blocks.name(surface),
                        );
                        if replaceable {
                            level.set_block(x, sy, z, podzol);
                        }
                    }
                }
            }
            let mut y = oy;
            let mut i = 0;
            while i < height {
                if level.is_empty_block(ox, y, oz) {
                    level.set_block(ox, y, oz, trunk);
                    y += 1;
                    i += 1;
                } else {
                    break;
                }
            }
            if y - oy >= 3 {
                level.set_block(ox, y, oz, final_large);
                y -= 1;
                level.set_block(ox, y, oz, top_large);
                y -= 1;
                level.set_block(ox, y, oz, top_small);
            }
            placed_any += 1;
        }
    }
    placed_any > 0
}

// ---------------------------------------------------------------------------
// HugeFungusFeature (26.4.1)
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub struct HugeFungusConfig {
    pub valid_base_state: u32,
    pub stem_state: u32,
    pub hat_state: u32,
    pub decor_state: u32,
    pub replaceable_blocks: BlockPredicate,
    pub planted: bool,
}

pub fn parse_huge_fungus(data: &VanillaData, config: &Value) -> WorldResult<HugeFungusConfig> {
    Ok(HugeFungusConfig {
        valid_base_state: req_state(data, config, "valid_base_block", "huge_fungus")?,
        stem_state: req_state(data, config, "stem_state", "huge_fungus")?,
        hat_state: req_state(data, config, "hat_state", "huge_fungus")?,
        decor_state: req_state(data, config, "decor_state", "huge_fungus")?,
        replaceable_blocks: req_predicate(data, config, "replaceable_blocks", "huge_fungus")?,
        planted: config
            .get("planted")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

fn huge_fungus_is_replaceable(
    level: &dyn LevelView,
    pos: (i32, i32, i32),
    allow_replaceable: bool,
    cfg: &HugeFungusConfig,
) -> bool {
    if level.is_empty_block(pos.0, pos.1, pos.2) {
        return true;
    }
    if !allow_replaceable {
        return false;
    }
    cfg.replaceable_blocks.test(level, pos.0, pos.1, pos.2)
}

fn huge_fungus_destroy_block(level: &mut dyn LevelView, pos: (i32, i32, i32)) {
    let air = level
        .data()
        .blocks
        .default_state("minecraft:air")
        .unwrap_or(0);
    level.set_block(pos.0, pos.1, pos.2, air);
}

fn huge_fungus_place_stem(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    origin: (i32, i32, i32),
    height: i32,
    big: bool,
    cfg: &HugeFungusConfig,
) {
    let radius: i32 = if big { 1 } else { 0 };
    for dx in -radius..=radius {
        for dz in -radius..=radius {
            let corner = big && dx.abs() == radius && dz.abs() == radius;
            for y in 0..height {
                let p = (origin.0 + dx, origin.1 + y, origin.2 + dz);
                if huge_fungus_is_replaceable(level, p, true, cfg) {
                    if cfg.planted {
                        if !level.is_empty_block(p.0, p.1 - 1, p.2) {
                            huge_fungus_destroy_block(level, p);
                        }
                        level.set_block(p.0, p.1, p.2, cfg.stem_state);
                    } else if corner {
                        if random.next_float() < 0.1f32 {
                            level.set_block(p.0, p.1, p.2, cfg.stem_state);
                        }
                    } else {
                        level.set_block(p.0, p.1, p.2, cfg.stem_state);
                    }
                }
            }
        }
    }
}

fn huge_fungus_place_hat_block(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    p: (i32, i32, i32),
    decor_chance: f32,
    hat_chance: f32,
    vine_chance: f32,
    cfg: &HugeFungusConfig,
) {
    if random.next_float() < decor_chance {
        level.set_block(p.0, p.1, p.2, cfg.decor_state);
    } else if random.next_float() < hat_chance {
        level.set_block(p.0, p.1, p.2, cfg.hat_state);
        if random.next_float() < vine_chance {
            huge_fungus_try_place_weeping_vines(level, random, p);
        }
    }
}

fn huge_fungus_place_hat_drop_block(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    p: (i32, i32, i32),
    vine: bool,
    cfg: &HugeFungusConfig,
) {
    let below = level.get_block(p.0, p.1 - 1, p.2);
    let hat_block = level.data().blocks.name(cfg.hat_state);
    if level.data().blocks.name(below) == hat_block {
        level.set_block(p.0, p.1, p.2, cfg.hat_state);
    } else if (random.next_float() as f64) < 0.15f64 {
        level.set_block(p.0, p.1, p.2, cfg.hat_state);
        if vine && random.next_int_bound(11) == 0 {
            huge_fungus_try_place_weeping_vines(level, random, p);
        }
    }
}

fn huge_fungus_place_weeping_vines_column(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    start: (i32, i32, i32),
    length: i32,
    min_age: i32,
    max_age: i32,
) {
    let head = level
        .data()
        .blocks
        .default_state("minecraft:weeping_vines")
        .unwrap_or(0);
    let plant = level
        .data()
        .blocks
        .default_state("minecraft:weeping_vines_plant")
        .unwrap_or(0);
    let mut p = start;
    let mut i = 0;
    while i <= length {
        if level.is_empty_block(p.0, p.1, p.2) {
            if i == length || !level.is_empty_block(p.0, p.1 - 1, p.2) {
                let age = random.next_int_between_inclusive(min_age, max_age);
                let state = level
                    .data()
                    .blocks
                    .with_property(head, "age", &age.to_string());
                level.set_block(p.0, p.1, p.2, state);
                break;
            }
            level.set_block(p.0, p.1, p.2, plant);
        }
        p.1 -= 1;
        i += 1;
    }
}

fn huge_fungus_try_place_weeping_vines(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
) {
    let below = (pos.0, pos.1 - 1, pos.2);
    if !level.is_empty_block(below.0, below.1, below.2) {
        return;
    }
    let mut length = random.next_int_between_inclusive(1, 5);
    if random.next_int_bound(7) == 0 {
        length *= 2;
    }
    huge_fungus_place_weeping_vines_column(level, random, below, length, 23, 25);
}

fn huge_fungus_place_hat(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    origin: (i32, i32, i32),
    height: i32,
    big: bool,
    cfg: &HugeFungusConfig,
) {
    let is_nether_wart = level.data().blocks.name(cfg.hat_state) == "minecraft:nether_wart_block";
    let hat_height = height.min(random.next_int_bound(1 + height / 3) + 5);
    let start_y = height - hat_height;
    for y in start_y..=height {
        let mut radius = if y < height - random.next_int_bound(3) {
            2
        } else {
            1
        };
        if hat_height > 8 && y < start_y + 4 {
            radius = 3;
        }
        if big {
            radius += 1;
        }
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                let x_edge = dx == -radius || dx == radius;
                let z_edge = dz == -radius || dz == radius;
                let is_inner = !x_edge && !z_edge && y != height;
                let is_corner = x_edge && z_edge;
                let is_bottom = y < start_y + 3;
                let p = (origin.0 + dx, origin.1 + y, origin.2 + dz);
                if huge_fungus_is_replaceable(level, p, false, cfg) {
                    if cfg.planted && !level.is_empty_block(p.0, p.1 - 1, p.2) {
                        huge_fungus_destroy_block(level, p);
                    }
                    if is_bottom {
                        if !is_inner {
                            huge_fungus_place_hat_drop_block(level, random, p, is_nether_wart, cfg);
                        }
                    } else if is_inner {
                        huge_fungus_place_hat_block(
                            level,
                            random,
                            p,
                            0.1f32,
                            0.2f32,
                            if is_nether_wart { 0.1f32 } else { 0.0f32 },
                            cfg,
                        );
                    } else if is_corner {
                        huge_fungus_place_hat_block(
                            level,
                            random,
                            p,
                            0.01f32,
                            0.7f32,
                            if is_nether_wart { 0.083f32 } else { 0.0f32 },
                            cfg,
                        );
                    } else {
                        huge_fungus_place_hat_block(
                            level,
                            random,
                            p,
                            5.0e-4f32,
                            0.98f32,
                            if is_nether_wart { 0.07f32 } else { 0.0f32 },
                            cfg,
                        );
                    }
                }
            }
        }
    }
}

/// `HugeFungusFeature#place`（26.4.1 字节码）。
pub fn place_huge_fungus(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    cfg: &HugeFungusConfig,
) -> bool {
    let base_name = level.data().blocks.name(cfg.valid_base_state).to_string();
    let below = level.get_block(pos.0, pos.1 - 1, pos.2);
    if level.data().blocks.name(below) != base_name {
        return false;
    }
    let mut height = random.next_int_between_inclusive(4, 13);
    if random.next_int_bound(12) == 0 {
        height *= 2;
    }
    if !cfg.planted {
        let gen_depth = level.gen_height();
        if pos.1 + height + 1 >= gen_depth {
            return false;
        }
    }
    let big = !cfg.planted && random.next_float() < 0.06f32;
    let air = level
        .data()
        .blocks
        .default_state("minecraft:air")
        .unwrap_or(0);
    level.set_block(pos.0, pos.1, pos.2, air);
    huge_fungus_place_stem(level, random, pos, height, big, cfg);
    huge_fungus_place_hat(level, random, pos, height, big, cfg);
    true
}

// ---------------------------------------------------------------------------
// HugeBrownMushroomFeature / HugeRedMushroomFeature (26.4.1)
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub struct HugeMushroomConfig {
    pub cap_provider: BlockStateProvider,
    pub stem_provider: BlockStateProvider,
    pub foliage_radius: i32,
    pub can_place_on: BlockPredicate,
}

fn parse_huge_mushroom(
    data: &VanillaData,
    config: &Value,
    what: &str,
) -> WorldResult<HugeMushroomConfig> {
    Ok(HugeMushroomConfig {
        cap_provider: provider(data, req_value(config, "cap_provider", what)?, what)?,
        stem_provider: provider(data, req_value(config, "stem_provider", what)?, what)?,
        foliage_radius: config
            .get("foliage_radius")
            .and_then(Value::as_i64)
            .unwrap_or(2) as i32,
        can_place_on: req_predicate(data, config, "can_place_on", what)?,
    })
}

pub fn parse_huge_brown_mushroom(
    data: &VanillaData,
    config: &Value,
) -> WorldResult<HugeMushroomConfig> {
    parse_huge_mushroom(data, config, "huge_brown_mushroom")
}

pub fn parse_huge_red_mushroom(
    data: &VanillaData,
    config: &Value,
) -> WorldResult<HugeMushroomConfig> {
    parse_huge_mushroom(data, config, "huge_red_mushroom")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MushroomKind {
    Brown,
    Red,
}

fn mushroom_tree_height(random: &mut WorldgenRandom) -> i32 {
    let mut h = random.next_int_bound(3) + 4;
    if random.next_int_bound(12) == 0 {
        h *= 2;
    }
    h
}

/// `HugeBrownMushroomFeature#getTreeRadiusForHeight`。
fn brown_radius_for_height(foliage_radius: i32, y: i32) -> i32 {
    if y > 3 { foliage_radius } else { 0 }
}

/// `HugeRedMushroomFeature#getTreeRadiusForHeight`。
fn red_radius_for_height(foliage_radius: i32, min_height: i32, max_height: i32, y: i32) -> i32 {
    if (y < max_height && y >= max_height - 3) || y == max_height {
        let _ = min_height;
        foliage_radius
    } else {
        0
    }
}

fn mushroom_radius_for_height(kind: MushroomKind, foliage_radius: i32, y: i32) -> i32 {
    match kind {
        MushroomKind::Brown => brown_radius_for_height(foliage_radius, y),
        // AbstractHugeMushroomFeature.isValidPosition 调用 getTreeRadiusForHeight(-1, -1, radius, y)。
        MushroomKind::Red => red_radius_for_height(foliage_radius, -1, -1, y),
    }
}

fn mushroom_is_valid_position(
    level: &dyn LevelView,
    pos: (i32, i32, i32),
    height: i32,
    kind: MushroomKind,
    cfg: &HugeMushroomConfig,
) -> bool {
    let y = pos.1;
    if y < level.min_y() + 1 || y + height + 1 > level.max_y() {
        return false;
    }
    if !cfg.can_place_on.test(level, pos.0, pos.1 - 1, pos.2) {
        return false;
    }
    for dy in 0..=height {
        let r = mushroom_radius_for_height(kind, cfg.foliage_radius, dy);
        for dx in -r..=r {
            for dz in -r..=r {
                let state = level.get_block(pos.0 + dx, pos.1 + dy, pos.2 + dz);
                let data = level.data();
                if !data.blocks.is_air(state)
                    && !data
                        .block_tags
                        .contains("minecraft:leaves", data.blocks.name(state))
                {
                    return false;
                }
            }
        }
    }
    true
}

fn mushroom_place_block(level: &mut dyn LevelView, p: (i32, i32, i32), state: u32) {
    let existing = level.get_block(p.0, p.1, p.2);
    let data = level.data();
    let can_place = data.blocks.is_air(existing)
        || data.block_tags.contains(
            "minecraft:replaceable_by_mushrooms",
            data.blocks.name(existing),
        );
    if can_place {
        level.set_block(p.0, p.1, p.2, state);
    }
}

fn mushroom_place_trunk(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    height: i32,
    cfg: &HugeMushroomConfig,
) {
    for i in 0..height {
        let p = (pos.0, pos.1 + i, pos.2);
        let state = cfg
            .stem_provider
            .get_state(level, random, pos.0, pos.1, pos.2);
        mushroom_place_block(level, p, state);
    }
}

fn brown_make_cap(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    height: i32,
    cfg: &HugeMushroomConfig,
) {
    let r = cfg.foliage_radius;
    for dx in -r..=r {
        for dz in -r..=r {
            let x_min = dx == -r;
            let x_max = dx == r;
            let z_min = dz == -r;
            let z_max = dz == r;
            let x_edge = x_min || x_max;
            let z_edge = z_min || z_max;
            if x_edge && z_edge {
                continue;
            }
            let p = (pos.0 + dx, pos.1 + height, pos.2 + dz);
            let mut state = cfg
                .cap_provider
                .get_state(level, random, pos.0, pos.1, pos.2);
            let data = level.data();
            state = try_set_bool(data, state, "west", x_min || (z_edge && dx == 1 - r));
            state = try_set_bool(data, state, "east", x_max || (z_edge && dx == r - 1));
            state = try_set_bool(data, state, "north", z_min || (x_edge && dz == 1 - r));
            state = try_set_bool(data, state, "south", z_max || (x_edge && dz == r - 1));
            mushroom_place_block(level, p, state);
        }
    }
}

fn red_make_cap(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    height: i32,
    cfg: &HugeMushroomConfig,
) {
    let foliage_radius = cfg.foliage_radius;
    for y in (height - 3)..=height {
        let r = if y < height {
            foliage_radius
        } else {
            foliage_radius - 1
        };
        let r2 = foliage_radius - 2;
        for dx in -r..=r {
            for dz in -r..=r {
                let x_min = dx == -r;
                let x_max = dx == r;
                let z_min = dz == -r;
                let z_max = dz == r;
                let x_edge = x_min || x_max;
                let z_edge = z_min || z_max;
                if y < height && x_edge && z_edge {
                    continue;
                }
                let p = (pos.0 + dx, y, pos.2 + dz);
                let mut state = cfg
                    .cap_provider
                    .get_state(level, random, pos.0, pos.1, pos.2);
                let data = level.data();
                state = try_set_bool(data, state, "up", y >= height - 1);
                state = try_set_bool(data, state, "west", dx < -r2);
                state = try_set_bool(data, state, "east", dx > r2);
                state = try_set_bool(data, state, "north", dz < -r2);
                state = try_set_bool(data, state, "south", dz > r2);
                mushroom_place_block(level, p, state);
            }
        }
    }
}

fn place_huge_mushroom(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    cfg: &HugeMushroomConfig,
    kind: MushroomKind,
) -> bool {
    let height = mushroom_tree_height(random);
    if !mushroom_is_valid_position(level, pos, height, kind, cfg) {
        return false;
    }
    match kind {
        MushroomKind::Brown => brown_make_cap(level, random, pos, height, cfg),
        MushroomKind::Red => red_make_cap(level, random, pos, height, cfg),
    }
    mushroom_place_trunk(level, random, pos, height, cfg);
    true
}

/// `HugeBrownMushroomFeature#place`（26.4.1 字节码）。
pub fn place_huge_brown_mushroom(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    cfg: &HugeMushroomConfig,
) -> bool {
    place_huge_mushroom(level, random, pos, cfg, MushroomKind::Brown)
}

/// `HugeRedMushroomFeature#place`（26.4.1 字节码）。
pub fn place_huge_red_mushroom(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    cfg: &HugeMushroomConfig,
) -> bool {
    place_huge_mushroom(level, random, pos, cfg, MushroomKind::Red)
}

// ---------------------------------------------------------------------------
// VegetationPatchFeature / WaterloggedVegetationPatchFeature (26.4.1)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchSurface {
    Floor,
    Ceiling,
}

impl PatchSurface {
    /// `CaveSurface.getDirection()`: FLOOR -> DOWN(0), CEILING -> UP(1)。
    fn direction(self) -> usize {
        match self {
            PatchSurface::Floor => 0,
            PatchSurface::Ceiling => 1,
        }
    }
}

#[derive(Debug)]
pub struct VegetationPatchConfig {
    pub replaceable: HolderSet,
    pub ground_state: BlockStateProvider,
    pub vegetation_feature: Value,
    pub surface: PatchSurface,
    pub depth: IntProvider,
    pub extra_bottom_block_chance: f32,
    pub vertical_range: i32,
    pub vegetation_chance: f32,
    pub xz_radius: IntProvider,
    pub extra_edge_column_chance: f32,
    pub waterlogged: bool,
}

fn parse_vegetation_patch_inner(
    data: &VanillaData,
    config: &Value,
    waterlogged: bool,
) -> WorldResult<VegetationPatchConfig> {
    let what = if waterlogged {
        "waterlogged_vegetation_patch"
    } else {
        "vegetation_patch"
    };
    let surface = match req_value(config, "surface", what)?.as_str() {
        Some("floor") => PatchSurface::Floor,
        Some("ceiling") => PatchSurface::Ceiling,
        other => {
            return Err(WorldError::Data(format!(
                "{what} invalid surface {other:?}"
            )));
        }
    };
    let replaceable = HolderSet::from_json(req_value(config, "replaceable", what)?)?;
    let ground_state = provider(data, req_value(config, "ground_state", what)?, what)?;
    let vegetation_feature = req_value(config, "vegetation_feature", what)?.clone();
    if vegetation_feature.get("feature").is_none() {
        return Err(WorldError::Data(format!(
            "{what} vegetation_feature missing feature"
        )));
    }
    Ok(VegetationPatchConfig {
        replaceable,
        ground_state,
        vegetation_feature,
        surface,
        depth: req_int_provider(config, "depth", what, 1, 128)?,
        extra_bottom_block_chance: req_f32(config, "extra_bottom_block_chance", what, 0.0, 1.0)?,
        vertical_range: req_i32(config, "vertical_range", what, 1, 256)?,
        vegetation_chance: req_f32(config, "vegetation_chance", what, 0.0, 1.0)?,
        xz_radius: req_int_provider(config, "xz_radius", what, i32::MIN, i32::MAX)?,
        extra_edge_column_chance: req_f32(config, "extra_edge_column_chance", what, 0.0, 1.0)?,
        waterlogged,
    })
}

pub fn parse_vegetation_patch(
    data: &VanillaData,
    config: &Value,
) -> WorldResult<VegetationPatchConfig> {
    parse_vegetation_patch_inner(data, config, false)
}

pub fn parse_waterlogged_vegetation_patch(
    data: &VanillaData,
    config: &Value,
) -> WorldResult<VegetationPatchConfig> {
    parse_vegetation_patch_inner(data, config, true)
}

fn vegetation_patch_place_ground(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    start: (i32, i32, i32),
    depth: i32,
    dir_y: i32,
    cfg: &VegetationPatchConfig,
) -> bool {
    let mut p = start;
    let mut i = 0;
    while i < depth {
        let state = cfg.ground_state.get_state(level, random, p.0, p.1, p.2);
        let existing = level.get_block(p.0, p.1, p.2);
        let same_block = level.data().blocks.name(state) == level.data().blocks.name(existing);
        if same_block {
            i += 1;
            continue;
        }
        let replaceable = cfg
            .replaceable
            .matches(level.data().blocks.name(existing), &level.data().block_tags);
        if !replaceable {
            return i != 0;
        }
        level.set_block(p.0, p.1, p.2, state);
        p.1 += dir_y;
        i += 1;
    }
    true
}

fn vegetation_patch_place_ground_patch(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    origin: (i32, i32, i32),
    radius_x: i32,
    radius_z: i32,
    cfg: &VegetationPatchConfig,
) -> Vec<(i32, i32, i32)> {
    let dir = cfg.surface.direction();
    let opposite = dir ^ 1;
    let dir_y = DIR_OFFSETS[dir][1];
    let opposite_y = DIR_OFFSETS[opposite][1];
    let mut placed_positions = Vec::new();
    for dx in -radius_x..=radius_x {
        let x_edge = dx == -radius_x || dx == radius_x;
        for dz in -radius_z..=radius_z {
            let z_edge = dz == -radius_z || dz == radius_z;
            let is_edge = x_edge || z_edge;
            let is_corner = x_edge && z_edge;
            let is_side_edge = is_edge && !is_corner;
            if is_corner {
                continue;
            }
            if is_side_edge
                && cfg.extra_edge_column_chance != 0.0f32
                && random.next_float() > cfg.extra_edge_column_chance
            {
                continue;
            }
            let mut p = (origin.0 + dx, origin.1, origin.2 + dz);
            let mut i = 0;
            while level.is_empty_block(p.0, p.1, p.2) && i < cfg.vertical_range {
                p.1 += dir_y;
                i += 1;
            }
            i = 0;
            while !level.is_empty_block(p.0, p.1, p.2) && i < cfg.vertical_range {
                p.1 += opposite_y;
                i += 1;
            }
            let p2 = (
                p.0 + DIR_OFFSETS[dir][0],
                p.1 + dir_y,
                p.2 + DIR_OFFSETS[dir][2],
            );
            let state = level.get_block(p2.0, p2.1, p2.2);
            if level.is_empty_block(p.0, p.1, p.2)
                && level.data().blocks.is_face_sturdy(state, opposite)
            {
                let mut depth = cfg.depth.sample(random);
                if cfg.extra_bottom_block_chance > 0.0f32
                    && random.next_float() < cfg.extra_bottom_block_chance
                {
                    depth += 1;
                }
                if vegetation_patch_place_ground(level, random, p2, depth, dir_y, cfg) {
                    placed_positions.push(p2);
                }
            }
        }
    }
    placed_positions
}

fn vegetation_patch_place_vegetation(
    level: &mut dyn LevelView,
    reg: &FeatureRegistry,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    cfg: &VegetationPatchConfig,
) -> bool {
    let opposite = cfg.surface.direction() ^ 1;
    let off = DIR_OFFSETS[opposite];
    let target = (pos.0 + off[0], pos.1 + off[1], pos.2 + off[2]);
    let placed = {
        let data = level.data();
        reg.resolve_placed(data, &cfg.vegetation_feature, "vegetation_patch#vegetation")
    };
    match placed {
        Some(pf) => place_no_biome_check(level, reg, &pf, random, [target.0, target.1, target.2]),
        None => false,
    }
}

fn waterlogged_patch_place_vegetation(
    level: &mut dyn LevelView,
    reg: &FeatureRegistry,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    cfg: &VegetationPatchConfig,
) -> bool {
    let below = (pos.0, pos.1 - 1, pos.2);
    if !vegetation_patch_place_vegetation(level, reg, random, below, cfg) {
        return false;
    }
    let state = level.get_block(pos.0, pos.1, pos.2);
    let data = level.data();
    if data.blocks.prop_bool(state, "waterlogged") == Some(false) {
        let new_state = data.blocks.with_property(state, "waterlogged", "true");
        level.set_block(pos.0, pos.1, pos.2, new_state);
    }
    true
}

fn waterlogged_patch_is_exposed(level: &dyn LevelView, pos: (i32, i32, i32)) -> bool {
    // isExposed 检查 NORTH, EAST, SOUTH, WEST, DOWN。
    for dir in [2usize, 5, 3, 4, 0] {
        let off = DIR_OFFSETS[dir];
        let neighbor = level.get_block(pos.0 + off[0], pos.1 + off[1], pos.2 + off[2]);
        if !level.data().blocks.is_face_sturdy(neighbor, dir ^ 1) {
            return true;
        }
    }
    false
}

/// `VegetationPatchFeature#place`（26.4.1 字节码）。
pub fn place_vegetation_patch(
    level: &mut dyn LevelView,
    reg: &FeatureRegistry,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    cfg: &VegetationPatchConfig,
) -> bool {
    if cfg.waterlogged {
        return place_waterlogged_vegetation_patch(level, reg, random, pos, cfg);
    }
    let radius_x = cfg.xz_radius.sample(random) + 1;
    let radius_z = cfg.xz_radius.sample(random) + 1;
    let placed = vegetation_patch_place_ground_patch(level, random, pos, radius_x, radius_z, cfg);
    for &p in &placed {
        if cfg.vegetation_chance > 0.0f32 && random.next_float() < cfg.vegetation_chance {
            vegetation_patch_place_vegetation(level, reg, random, p, cfg);
        }
    }
    !placed.is_empty()
}

/// `WaterloggedVegetationPatchFeature#place`（26.4.1 字节码）。
pub fn place_waterlogged_vegetation_patch(
    level: &mut dyn LevelView,
    reg: &FeatureRegistry,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    cfg: &VegetationPatchConfig,
) -> bool {
    let radius_x = cfg.xz_radius.sample(random) + 1;
    let radius_z = cfg.xz_radius.sample(random) + 1;
    let placed = vegetation_patch_place_ground_patch(level, random, pos, radius_x, radius_z, cfg);
    let mut enclosed = Vec::new();
    for &p in &placed {
        if !waterlogged_patch_is_exposed(level, p) {
            enclosed.push(p);
        }
    }
    let water = level
        .data()
        .blocks
        .default_state("minecraft:water")
        .unwrap_or(0);
    for &p in &enclosed {
        level.set_block(p.0, p.1, p.2, water);
    }
    for &p in &enclosed {
        if cfg.vegetation_chance > 0.0f32 && random.next_float() < cfg.vegetation_chance {
            waterlogged_patch_place_vegetation(level, reg, random, p, cfg);
        }
    }
    !enclosed.is_empty()
}

// ---------------------------------------------------------------------------
// FossilFeature + StructureTemplate / processors (26.4.1)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rotation {
    None,
    Clockwise90,
    Clockwise180,
    CounterClockwise90,
}

impl Rotation {
    fn from_random(random: &mut WorldgenRandom) -> Self {
        match random.next_int_bound(4) {
            0 => Rotation::None,
            1 => Rotation::Clockwise90,
            2 => Rotation::Clockwise180,
            _ => Rotation::CounterClockwise90,
        }
    }

    fn swaps_xz(self) -> bool {
        matches!(self, Rotation::Clockwise90 | Rotation::CounterClockwise90)
    }

    fn rotate_offset(self, x: i32, y: i32, z: i32, pivot: (i32, i32, i32)) -> (i32, i32, i32) {
        let (px, _, pz) = pivot;
        match self {
            Rotation::None => (x, y, z),
            Rotation::Clockwise90 => (px + pz - z, y, pz - px + x),
            Rotation::Clockwise180 => (px + px - x, y, pz + pz - z),
            Rotation::CounterClockwise90 => (px - pz + z, y, px + pz - x),
        }
    }
}

#[derive(Debug, Clone)]
pub struct StructureBlockInfo {
    pub pos: [i32; 3],
    pub state: u32,
}

#[derive(Debug, Clone)]
pub struct StructureTemplate {
    pub size: [i32; 3],
    /// `palettes` 中每个元素为 `blocks` 列表（按 `(y, x, z)` 排序，同 buildInfoList）。
    pub palettes: Vec<Vec<StructureBlockInfo>>,
}

#[derive(Debug, Clone)]
pub enum RuleTest {
    BlockMatch(String),
    AlwaysTrue,
}

impl RuleTest {
    fn matches(&self, data: &VanillaData, state: u32) -> bool {
        match self {
            RuleTest::BlockMatch(name) => data.blocks.name(state) == name,
            RuleTest::AlwaysTrue => true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProcessorRule {
    pub input: RuleTest,
    pub location: RuleTest,
    pub output: u32,
}

#[derive(Debug, Clone)]
pub enum FossilProcessor {
    BlockRot {
        integrity: f32,
        rottable_blocks: Option<HolderSet>,
    },
    Rule {
        rules: Vec<ProcessorRule>,
    },
    ProtectedBlocks {
        cannot_replace: HolderSet,
    },
}

#[derive(Debug)]
pub struct FossilConfig {
    pub fossil_structures: Vec<StructureTemplate>,
    pub overlay_structures: Vec<StructureTemplate>,
    pub fossil_processors: Vec<FossilProcessor>,
    pub overlay_processors: Vec<FossilProcessor>,
    pub max_empty_corners_allowed: i32,
}

fn nbt_compound(tag: &Tag) -> Option<&HashMap<String, Tag>> {
    match tag {
        Tag::Compound(m) => Some(m),
        _ => None,
    }
}

fn nbt_list(tag: &Tag) -> Option<&[Tag]> {
    match tag {
        Tag::List(_, items) => Some(items),
        _ => None,
    }
}

fn nbt_int(tag: &Tag) -> Option<i32> {
    match tag {
        Tag::Int(v) => Some(*v),
        Tag::Short(v) => Some(*v as i32),
        Tag::Byte(v) => Some(*v as i32),
        _ => None,
    }
}

fn nbt_string(tag: &Tag) -> Option<&str> {
    match tag {
        Tag::String(s) => Some(s),
        _ => None,
    }
}

fn nbt_int_list(tag: &Tag) -> Option<Vec<i32>> {
    Some(nbt_list(tag)?.iter().filter_map(nbt_int).collect())
}

fn nbt_tag_to_prop_string(tag: &Tag) -> Option<String> {
    match tag {
        Tag::String(s) => Some(s.to_string()),
        Tag::Int(v) => Some(v.to_string()),
        Tag::Short(v) => Some(v.to_string()),
        Tag::Byte(v) => Some(if *v != 0 {
            "true".to_string()
        } else {
            "false".to_string()
        }),
        Tag::Float(v) => Some(v.to_string()),
        Tag::Double(v) => Some(v.to_string()),
        _ => None,
    }
}

fn load_structure_template(data: &VanillaData, id: &str) -> WorldResult<StructureTemplate> {
    let (ns, path) = match id.split_once(':') {
        Some((ns, path)) => (ns, path),
        None => ("minecraft", id),
    };
    let file = data
        .root
        .join("data")
        .join(ns)
        .join("structure")
        .join(format!("{path}.nbt"));
    let (_name, tag) = qexed_nbt::from_file(&file)
        .map_err(|e| WorldError::Data(format!("fossil template {id}: {e}")))?;
    let root = nbt_compound(&tag)
        .ok_or_else(|| WorldError::Data(format!("fossil template {id}: root is not compound")))?;
    let mut size = [0i32; 3];
    if let Some(size_tag) = root.get("size")
        && let Some(vals) = nbt_int_list(size_tag)
    {
        for (i, v) in vals.into_iter().take(3).enumerate() {
            size[i] = v;
        }
    }
    let blocks: Vec<&HashMap<String, Tag>> = root
        .get("blocks")
        .and_then(nbt_list)
        .map(|items| items.iter().filter_map(nbt_compound).collect())
        .unwrap_or_default();
    let mut palette_lists: Vec<Vec<&HashMap<String, Tag>>> = Vec::new();
    if let Some(palettes) = root.get("palettes").and_then(nbt_list) {
        for p in palettes {
            if let Some(list) = nbt_list(p) {
                palette_lists.push(list.iter().filter_map(nbt_compound).collect());
            }
        }
    } else if let Some(palette) = root.get("palette").and_then(nbt_list) {
        palette_lists.push(palette.iter().filter_map(nbt_compound).collect());
    }
    let air = data.blocks.default_state("minecraft:air").unwrap_or(0);
    let mut palettes = Vec::with_capacity(palette_lists.len());
    for palette in palette_lists {
        let mut states = Vec::with_capacity(palette.len());
        for entry in palette {
            let name = entry
                .get("Name")
                .or_else(|| entry.get("id"))
                .and_then(nbt_string)
                .ok_or_else(|| {
                    WorldError::Data(format!("fossil template {id}: palette entry missing id"))
                })?;
            let mut props: Vec<(String, String)> = Vec::new();
            if let Some(properties) = entry
                .get("Properties")
                .or_else(|| entry.get("properties"))
                .and_then(nbt_compound)
            {
                for (k, v) in properties {
                    if let Some(s) = nbt_tag_to_prop_string(v) {
                        props.push((k.clone(), s));
                    }
                }
            }
            let prop_refs: Vec<(&str, &str)> = props
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect();
            states.push(data.blocks.state(name, &prop_refs).unwrap_or(air));
        }
        let mut infos = Vec::with_capacity(blocks.len());
        for block in &blocks {
            let pos_vals = block.get("pos").and_then(nbt_int_list).unwrap_or_default();
            let pos = [
                *pos_vals.first().unwrap_or(&0),
                *pos_vals.get(1).unwrap_or(&0),
                *pos_vals.get(2).unwrap_or(&0),
            ];
            let state_index = block.get("state").and_then(nbt_int).unwrap_or(0);
            let state = states
                .get(state_index.max(0) as usize)
                .copied()
                .unwrap_or(air);
            infos.push(StructureBlockInfo { pos, state });
        }
        // StructureTemplate.buildInfoList: 按 (y, x, z) 排序。
        infos.sort_by_key(|b| (b.pos[1], b.pos[0], b.pos[2]));
        palettes.push(infos);
    }
    Ok(StructureTemplate { size, palettes })
}

fn parse_rule_test(_data: &VanillaData, v: &Value, what: &str) -> WorldResult<RuleTest> {
    let ty = v
        .get("predicate_type")
        .and_then(Value::as_str)
        .ok_or_else(|| WorldError::Data(format!("{what} missing predicate_type")))?;
    match ty.strip_prefix("minecraft:").unwrap_or(ty) {
        "block_match" => Ok(RuleTest::BlockMatch(
            v.get("block")
                .and_then(Value::as_str)
                .ok_or_else(|| WorldError::Data(format!("{what} block_match missing block")))?
                .to_string(),
        )),
        "always_true" => Ok(RuleTest::AlwaysTrue),
        other => Err(WorldError::Unsupported(format!(
            "fossil processor rule test {other}"
        ))),
    }
}

fn parse_processor_list_value(
    data: &VanillaData,
    v: &Value,
    what: &str,
) -> WorldResult<Vec<FossilProcessor>> {
    let list_value: &Value = if let Some(id) = v.as_str() {
        data.raw("processor_list", id)
            .ok_or_else(|| WorldError::Data(format!("{what} unknown processor list {id}")))?
    } else {
        v
    };
    let entries = list_value
        .get("processors")
        .and_then(Value::as_array)
        .ok_or_else(|| WorldError::Data(format!("{what} processor list missing processors")))?;
    let mut out = Vec::with_capacity(entries.len());
    for entry in entries {
        let ty = entry
            .get("processor_type")
            .and_then(Value::as_str)
            .ok_or_else(|| WorldError::Data(format!("{what} processor missing processor_type")))?;
        match ty.strip_prefix("minecraft:").unwrap_or(ty) {
            "block_rot" => {
                let integrity = entry
                    .get("integrity")
                    .and_then(Value::as_f64)
                    .ok_or_else(|| {
                        WorldError::Data(format!("{what} block_rot missing integrity"))
                    })? as f32;
                if !(0.0..=1.0).contains(&integrity) {
                    return Err(WorldError::Data(format!(
                        "{what} block_rot integrity={integrity} outside [0, 1]"
                    )));
                }
                let rottable_blocks = match entry.get("rottable_blocks") {
                    Some(r) if !r.is_null() => Some(HolderSet::from_json(r)?),
                    _ => None,
                };
                out.push(FossilProcessor::BlockRot {
                    integrity,
                    rottable_blocks,
                });
            }
            "rule" => {
                let rules_v = entry
                    .get("rules")
                    .and_then(Value::as_array)
                    .ok_or_else(|| WorldError::Data(format!("{what} rule missing rules")))?;
                let mut rules = Vec::with_capacity(rules_v.len());
                for rule in rules_v {
                    let input = parse_rule_test(
                        data,
                        rule.get("input_predicate").unwrap_or(&Value::Null),
                        what,
                    )?;
                    let location = parse_rule_test(
                        data,
                        rule.get("location_predicate").unwrap_or(&Value::Null),
                        what,
                    )?;
                    let output =
                        parse_state_json(data, rule.get("output_state").unwrap_or(&Value::Null))?;
                    rules.push(ProcessorRule {
                        input,
                        location,
                        output,
                    });
                }
                out.push(FossilProcessor::Rule { rules });
            }
            "protected_blocks" => {
                let cannot_replace =
                    HolderSet::from_json(entry.get("value").ok_or_else(|| {
                        WorldError::Data(format!("{what} protected_blocks missing value"))
                    })?)?;
                out.push(FossilProcessor::ProtectedBlocks { cannot_replace });
            }
            other => {
                return Err(WorldError::Unsupported(format!("fossil processor {other}")));
            }
        }
    }
    Ok(out)
}

fn req_string_list(config: &Value, key: &str, what: &str) -> WorldResult<Vec<String>> {
    let arr = config
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| WorldError::Data(format!("{what} missing {key}")))?;
    let mut out = Vec::with_capacity(arr.len());
    for e in arr {
        let s = e
            .as_str()
            .ok_or_else(|| WorldError::Data(format!("{what} {key} entries must be strings")))?;
        out.push(s.to_string());
    }
    if out.is_empty() {
        return Err(WorldError::Data(format!("{what} {key} must be non-empty")));
    }
    Ok(out)
}

pub fn parse_fossil(data: &VanillaData, config: &Value) -> WorldResult<FossilConfig> {
    let fossil_ids = req_string_list(config, "fossil_structures", "fossil")?;
    let overlay_ids = req_string_list(config, "overlay_structures", "fossil")?;
    if fossil_ids.len() != overlay_ids.len() {
        return Err(WorldError::Data(
            "fossil: Fossil structure lists must be equal lengths".into(),
        ));
    }
    let mut fossil_structures = Vec::with_capacity(fossil_ids.len());
    for id in &fossil_ids {
        fossil_structures.push(load_structure_template(data, id)?);
    }
    let mut overlay_structures = Vec::with_capacity(overlay_ids.len());
    for id in &overlay_ids {
        overlay_structures.push(load_structure_template(data, id)?);
    }
    let fossil_processors = parse_processor_list_value(
        data,
        req_value(config, "fossil_processors", "fossil")?,
        "fossil.fossil_processors",
    )?;
    let overlay_processors = parse_processor_list_value(
        data,
        req_value(config, "overlay_processors", "fossil")?,
        "fossil.overlay_processors",
    )?;
    let max_empty_corners_allowed = req_i32(config, "max_empty_corners_allowed", "fossil", 0, 7)?;
    Ok(FossilConfig {
        fossil_structures,
        overlay_structures,
        fossil_processors,
        overlay_processors,
        max_empty_corners_allowed,
    })
}

#[derive(Debug, Clone, Copy)]
struct BoundingBox {
    min_x: i32,
    min_y: i32,
    min_z: i32,
    max_x: i32,
    max_y: i32,
    max_z: i32,
}

impl BoundingBox {
    fn from_corners(a: (i32, i32, i32), b: (i32, i32, i32)) -> Self {
        Self {
            min_x: a.0.min(b.0),
            min_y: a.1.min(b.1),
            min_z: a.2.min(b.2),
            max_x: a.0.max(b.0),
            max_y: a.1.max(b.1),
            max_z: a.2.max(b.2),
        }
    }

    fn is_inside(&self, pos: (i32, i32, i32)) -> bool {
        pos.0 >= self.min_x
            && pos.0 <= self.max_x
            && pos.1 >= self.min_y
            && pos.1 <= self.max_y
            && pos.2 >= self.min_z
            && pos.2 <= self.max_z
    }

    fn corners(&self) -> [(i32, i32, i32); 8] {
        [
            (self.max_x, self.max_y, self.max_z),
            (self.min_x, self.max_y, self.max_z),
            (self.max_x, self.min_y, self.max_z),
            (self.min_x, self.min_y, self.max_z),
            (self.max_x, self.max_y, self.min_z),
            (self.min_x, self.max_y, self.min_z),
            (self.max_x, self.min_y, self.min_z),
            (self.min_x, self.min_y, self.min_z),
        ]
    }
}

impl StructureTemplate {
    fn get_size(&self, rotation: Rotation) -> (i32, i32, i32) {
        if rotation.swaps_xz() {
            (self.size[2], self.size[1], self.size[0])
        } else {
            (self.size[0], self.size[1], self.size[2])
        }
    }

    /// `StructureTemplate.getZeroPositionWithTransform(pos, mirror=NONE, rotation)`。
    fn zero_position_with_transform(
        &self,
        pos: (i32, i32, i32),
        rotation: Rotation,
    ) -> (i32, i32, i32) {
        let size_x = self.size[0] - 1;
        let size_z = self.size[2] - 1;
        match rotation {
            Rotation::None => pos,
            Rotation::Clockwise90 => (pos.0 + size_z, pos.1, pos.2),
            Rotation::Clockwise180 => (pos.0 + size_x, pos.1, pos.2 + size_z),
            Rotation::CounterClockwise90 => (pos.0, pos.1, pos.2 + size_x),
        }
    }

    fn bounding_box(&self, rotation: Rotation, pos: (i32, i32, i32)) -> BoundingBox {
        let a = rotation.rotate_offset(0, 0, 0, (0, 0, 0));
        let b = rotation.rotate_offset(
            self.size[0] - 1,
            self.size[1] - 1,
            self.size[2] - 1,
            (0, 0, 0),
        );
        let moved_a = (a.0 + pos.0, a.1 + pos.1, a.2 + pos.2);
        let moved_b = (b.0 + pos.0, b.1 + pos.1, b.2 + pos.2);
        BoundingBox::from_corners(moved_a, moved_b)
    }
}

fn mth_get_seed(x: i32, y: i32, z: i32) -> i64 {
    let mut i = (x.wrapping_mul(3129871)) as i64;
    i ^= (z as i64).wrapping_mul(116129781);
    i ^= y as i64;
    i = i.wrapping_mul(i).wrapping_mul(42317861);
    i = i.wrapping_add(i.wrapping_mul(11));
    i >> 16
}

fn rotate_block_state(data: &VanillaData, state: u32, rotation: Rotation) -> u32 {
    if rotation == Rotation::None {
        return state;
    }
    let mut out = state;
    let name = data.blocks.name(state).to_string();
    // bone_block 等 axis 属性。
    if let Some(axis) = data.blocks.prop_str(state, "axis")
        && rotation.swaps_xz()
    {
        let rotated = match axis {
            "x" => "z",
            "z" => "x",
            other => other,
        };
        if rotated != axis {
            out = data.blocks.with_property(out, "axis", rotated);
        }
    }
    // 水平 facing 属性（north/east/south/west）。
    if let Some(facing) = data.blocks.prop_str(state, "facing") {
        let rotated = match (rotation, facing) {
            (Rotation::Clockwise90, "north") => "east",
            (Rotation::Clockwise90, "east") => "south",
            (Rotation::Clockwise90, "south") => "west",
            (Rotation::Clockwise90, "west") => "north",
            (Rotation::Clockwise180, "north") => "south",
            (Rotation::Clockwise180, "south") => "north",
            (Rotation::Clockwise180, "east") => "west",
            (Rotation::Clockwise180, "west") => "east",
            (Rotation::CounterClockwise90, "north") => "west",
            (Rotation::CounterClockwise90, "west") => "south",
            (Rotation::CounterClockwise90, "south") => "east",
            (Rotation::CounterClockwise90, "east") => "north",
            (_, other) => other,
        };
        if rotated != facing {
            out = data.blocks.with_property(out, "facing", rotated);
        }
    }
    // sign 等 rotation 属性 (0..15，每个 90 度 +4)。
    if let Some(rot_s) = data.blocks.prop_str(state, "rotation")
        && let Ok(rot) = rot_s.parse::<i32>()
    {
        let add = match rotation {
            Rotation::Clockwise90 => 4,
            Rotation::Clockwise180 => 8,
            Rotation::CounterClockwise90 => 12,
            Rotation::None => 0,
        };
        let new_rot = (rot + add).rem_euclid(16);
        if new_rot != rot {
            out = data
                .blocks
                .with_property(out, "rotation", &new_rot.to_string());
        }
    }
    let _ = name;
    out
}

fn process_block_infos(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos17: (i32, i32, i32),
    bbox: BoundingBox,
    rotation: Rotation,
    blocks: &[StructureBlockInfo],
    processors: &[FossilProcessor],
) -> Vec<StructureBlockInfo> {
    let mut processed = Vec::with_capacity(blocks.len());
    for info in blocks {
        let rel = rotation.rotate_offset(info.pos[0], info.pos[1], info.pos[2], (0, 0, 0));
        let world = (rel.0 + pos17.0, rel.1 + pos17.1, rel.2 + pos17.2);
        if !bbox.is_inside(world) {
            continue;
        }
        let mut current = Some(StructureBlockInfo {
            pos: [world.0, world.1, world.2],
            state: info.state,
        });
        for proc in processors {
            let Some(inf) = current else { break };
            current = match proc {
                FossilProcessor::BlockRot {
                    integrity,
                    rottable_blocks,
                } => {
                    let rot_ok = match rottable_blocks {
                        Some(set) => set.matches(
                            level.data().blocks.name(inf.state),
                            &level.data().block_tags,
                        ),
                        None => true,
                    };
                    if !rot_ok || random.next_float() <= *integrity {
                        Some(inf)
                    } else {
                        None
                    }
                }
                FossilProcessor::Rule { rules } => {
                    let seed = mth_get_seed(inf.pos[0], inf.pos[1], inf.pos[2]);
                    let mut rule_random = WorldgenRandom::new(RandomSource::legacy(seed));
                    let mut result = Some(inf.clone());
                    for rule in rules {
                        let input_ok = rule.input.matches(level.data(), inf.state);
                        let loc_ok = match &rule.location {
                            RuleTest::AlwaysTrue => true,
                            RuleTest::BlockMatch(name) => {
                                let s = level.get_block(inf.pos[0], inf.pos[1], inf.pos[2]);
                                level.data().blocks.name(s) == name
                            }
                        };
                        let _ = &mut rule_random;
                        if input_ok && loc_ok {
                            result = Some(StructureBlockInfo {
                                pos: inf.pos,
                                state: rule.output,
                            });
                            break;
                        }
                    }
                    result
                }
                FossilProcessor::ProtectedBlocks { cannot_replace } => {
                    let state = level.get_block(inf.pos[0], inf.pos[1], inf.pos[2]);
                    if cannot_replace
                        .matches(level.data().blocks.name(state), &level.data().block_tags)
                    {
                        None
                    } else {
                        Some(inf)
                    }
                }
            };
        }
        if let Some(inf) = current {
            processed.push(inf);
        }
    }
    processed
}

fn template_place_in_world(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    template: &StructureTemplate,
    pos17: (i32, i32, i32),
    bbox: BoundingBox,
    rotation: Rotation,
    processors: &[FossilProcessor],
) -> bool {
    if template.palettes.is_empty() {
        return false;
    }
    // StructurePlaceSettings.getRandomPalette: 消费一次 nextInt(palettes.size())。
    let palette_index = random.next_int_bound(template.palettes.len() as i32) as usize;
    let blocks = &template.palettes[palette_index];
    if blocks.is_empty() && (template.size[0] < 1 || template.size[1] < 1 || template.size[2] < 1) {
        return false;
    }
    let processed = process_block_infos(level, random, pos17, bbox, rotation, blocks, processors);
    for inf in processed {
        let pos = (inf.pos[0], inf.pos[1], inf.pos[2]);
        if !bbox.is_inside(pos) {
            continue;
        }
        let state = rotate_block_state(level.data(), inf.state, rotation);
        level.set_block(pos.0, pos.1, pos.2, state);
    }
    true
}

fn count_empty_corners(level: &dyn LevelView, bbox: &BoundingBox) -> i32 {
    let mut count = 0;
    for corner in bbox.corners() {
        let state = level.get_block(corner.0, corner.1, corner.2);
        let data = level.data();
        let name = data.blocks.name(state);
        if data.blocks.is_air(state) || name == "minecraft:lava" || name == "minecraft:water" {
            count += 1;
        }
    }
    count
}

/// `FossilFeature#place`（26.4.1 字节码）。
///
/// 限制：`LevelView` 无方块实体 / 邻居形状更新接口，因此模板中的方块实体 NBT
/// 与放置后的 `updateFromNeighbourShapes` 未执行；原版化石模板 `entities` 为空
/// 且只包含 `bone_block` / `coal_ore`，对实际生成结果无影响。
pub fn place_fossil(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    cfg: &FossilConfig,
) -> bool {
    let rotation = Rotation::from_random(random);
    let index = random.next_int_bound(cfg.fossil_structures.len() as i32) as usize;
    let template = &cfg.fossil_structures[index];
    let overlay = &cfg.overlay_structures[index];

    let chunk_x = pos.0 >> 4;
    let chunk_z = pos.2 >> 4;
    let min_block_x = chunk_x * 16;
    let max_block_x = min_block_x + 15;
    let min_block_z = chunk_z * 16;
    let max_block_z = min_block_z + 15;
    let bbox = BoundingBox {
        min_x: min_block_x - 16,
        min_y: level.min_y(),
        min_z: min_block_z - 16,
        max_x: max_block_x + 16,
        max_y: level.max_y(),
        max_z: max_block_z + 16,
    };

    let (size_x, _size_y, size_z) = template.get_size(rotation);
    let pos14 = (pos.0 + (-size_x) / 2, pos.1, pos.2 + (-size_z) / 2);
    let mut y = pos.1;
    for dx in 0..size_x {
        for dz in 0..size_z {
            let h = level.get_height(HeightmapType::OceanFloorWg, pos14.0 + dx, pos14.2 + dz);
            y = y.min(h);
        }
    }
    y = (y - 15 - random.next_int_bound(10)).max(level.min_y() + 10);
    let pos17 = template.zero_position_with_transform((pos14.0, y, pos14.2), rotation);

    let template_bbox = template.bounding_box(rotation, pos17);
    if count_empty_corners(level, &template_bbox) > cfg.max_empty_corners_allowed {
        return false;
    }
    template_place_in_world(
        level,
        random,
        template,
        pos17,
        bbox,
        rotation,
        &cfg.fossil_processors,
    );
    template_place_in_world(
        level,
        random,
        overlay,
        pos17,
        bbox,
        rotation,
        &cfg.overlay_processors,
    );
    true
}

// ---------------------------------------------------------------------------
// RootSystemFeature (26.4.1)
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub struct RootSystemConfig {
    pub feature: Value,
    pub required_vertical_space_for_tree: i32,
    pub level_test_distance: i32,
    pub max_level_deviation: i32,
    pub root_radius: i32,
    pub root_replaceable: HolderSet,
    pub root_state_provider: BlockStateProvider,
    pub root_placement_attempts: i32,
    pub root_column_max_height: i32,
    pub hanging_root_radius: i32,
    pub hanging_roots_vertical_span: i32,
    pub hanging_root_state_provider: BlockStateProvider,
    pub hanging_root_placement_attempts: i32,
    pub allowed_vertical_water_for_tree: i32,
    pub allowed_tree_position: BlockPredicate,
}

pub fn parse_root_system(data: &VanillaData, config: &Value) -> WorldResult<RootSystemConfig> {
    let what = "root_system";
    let feature = req_value(config, "feature", what)?.clone();
    if feature.get("feature").is_none() {
        return Err(WorldError::Data(
            "root_system feature missing feature".into(),
        ));
    }
    Ok(RootSystemConfig {
        feature,
        required_vertical_space_for_tree: req_i32(
            config,
            "required_vertical_space_for_tree",
            what,
            1,
            64,
        )?,
        level_test_distance: req_i32(config, "level_test_distance", what, 0, 16)?,
        max_level_deviation: req_i32(config, "max_level_deviation", what, 0, 64)?,
        root_radius: req_i32(config, "root_radius", what, 1, 64)?,
        root_replaceable: HolderSet::from_json(req_value(config, "root_replaceable", what)?)?,
        root_state_provider: provider(data, req_value(config, "root_state_provider", what)?, what)?,
        root_placement_attempts: req_i32(config, "root_placement_attempts", what, 1, 256)?,
        root_column_max_height: req_i32(config, "root_column_max_height", what, 1, 4096)?,
        hanging_root_radius: req_i32(config, "hanging_root_radius", what, 1, 64)?,
        hanging_roots_vertical_span: req_i32(config, "hanging_roots_vertical_span", what, 1, 16)?,
        hanging_root_state_provider: provider(
            data,
            req_value(config, "hanging_root_state_provider", what)?,
            what,
        )?,
        hanging_root_placement_attempts: req_i32(
            config,
            "hanging_root_placement_attempts",
            what,
            1,
            256,
        )?,
        allowed_vertical_water_for_tree: req_i32(
            config,
            "allowed_vertical_water_for_tree",
            what,
            1,
            64,
        )?,
        allowed_tree_position: req_predicate(data, config, "allowed_tree_position", what)?,
    })
}

/// `RootSystemFeature.isAllowedTreeSpace`。
fn root_system_is_allowed_tree_space(
    data: &VanillaData,
    state: u32,
    height_offset: i32,
    allowed_vertical_water: i32,
) -> bool {
    if data.blocks.is_air(state) {
        return true;
    }
    height_offset < allowed_vertical_water && fluid_id_of_state(data, state) == "water"
}

/// `RootSystemFeature.spaceForTree`。
fn root_system_space_for_tree(
    level: &dyn LevelView,
    origin: (i32, i32, i32),
    cfg: &RootSystemConfig,
) -> bool {
    let mut p = origin;
    for i in 1..=cfg.required_vertical_space_for_tree {
        p.1 += 1;
        let state = level.get_block(p.0, p.1, p.2);
        if !root_system_is_allowed_tree_space(
            level.data(),
            state,
            i,
            cfg.allowed_vertical_water_for_tree,
        ) {
            return false;
        }
    }
    if cfg.level_test_distance > 0 {
        // Direction.BY_2D_DATA: SOUTH, WEST, NORTH, EAST。
        const HORIZONTAL_2D: [[i32; 3]; 4] = [[0, 0, 1], [-1, 0, 0], [0, 0, -1], [1, 0, 0]];
        for dir in HORIZONTAL_2D {
            let px = origin.0 + dir[0] * cfg.level_test_distance;
            let pz = origin.2 + dir[2] * cfg.level_test_distance;
            let below = level.get_block(px, origin.1 - cfg.max_level_deviation, pz);
            let above = level.get_block(px, origin.1 + cfg.max_level_deviation, pz);
            let ok = !level.data().blocks.is_air(below) && level.data().blocks.is_air(above);
            if !ok {
                return false;
            }
        }
    }
    true
}

/// `RootSystemFeature.placeRootedDirt`。
fn root_system_place_rooted_dirt(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    center_x: i32,
    center_z: i32,
    y: i32,
    cfg: &RootSystemConfig,
) {
    for _ in 0..cfg.root_placement_attempts {
        let dx = random.next_int_bound(cfg.root_radius) - random.next_int_bound(cfg.root_radius);
        let dz = random.next_int_bound(cfg.root_radius) - random.next_int_bound(cfg.root_radius);
        let px = center_x + dx;
        let pz = center_z + dz;
        let state = level.get_block(px, y, pz);
        let replaceable = cfg
            .root_replaceable
            .matches(level.data().blocks.name(state), &level.data().block_tags);
        if replaceable {
            let new_state = cfg.root_state_provider.get_state(level, random, px, y, pz);
            level.set_block(px, y, pz, new_state);
        }
    }
}

/// `RootSystemFeature.placeDirt`。
fn root_system_place_dirt(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    origin: (i32, i32, i32),
    top_y: i32,
    cfg: &RootSystemConfig,
) {
    for y in origin.1..top_y {
        root_system_place_rooted_dirt(level, random, origin.0, origin.2, y, cfg);
    }
}

/// `RootSystemFeature.placeRoots`。
fn root_system_place_roots(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    origin: (i32, i32, i32),
    cfg: &RootSystemConfig,
) {
    for _ in 0..cfg.hanging_root_placement_attempts {
        let dx = random.next_int_bound(cfg.hanging_root_radius)
            - random.next_int_bound(cfg.hanging_root_radius);
        let dy = random.next_int_bound(cfg.hanging_roots_vertical_span)
            - random.next_int_bound(cfg.hanging_roots_vertical_span);
        let dz = random.next_int_bound(cfg.hanging_root_radius)
            - random.next_int_bound(cfg.hanging_root_radius);
        let p = (origin.0 + dx, origin.1 + dy, origin.2 + dz);
        if level.is_empty_block(p.0, p.1, p.2) {
            let state = cfg
                .hanging_root_state_provider
                .get_state(level, random, p.0, p.1, p.2);
            let survives = can_survive(level.data(), state, level, p.0, p.1, p.2);
            let above = level.get_block(p.0, p.1 + 1, p.2);
            if survives && level.data().blocks.is_face_sturdy(above, 0) {
                level.set_block(p.0, p.1, p.2, state);
            }
        }
    }
}

/// `RootSystemFeature.placeDirtAndTree`。
fn root_system_place_dirt_and_tree(
    level: &mut dyn LevelView,
    reg: &FeatureRegistry,
    random: &mut WorldgenRandom,
    origin: (i32, i32, i32),
    cfg: &RootSystemConfig,
) -> bool {
    let mut mutable = origin;
    for i in 0..cfg.root_column_max_height {
        mutable.1 += 1;
        let height = level.get_height(HeightmapType::WorldSurface, mutable.0, mutable.2);
        if height < mutable.1 {
            return false;
        }
        if cfg
            .allowed_tree_position
            .test(level, mutable.0, mutable.1, mutable.2)
            && root_system_space_for_tree(level, mutable, cfg)
        {
            let below = (mutable.0, mutable.1 - 1, mutable.2);
            let below_state = level.get_block(below.0, below.1, below.2);
            if fluid_id_of_state(level.data(), below_state) == "lava"
                || !level.data().blocks.is_solid(below_state)
            {
                return false;
            }
            let placed = {
                let pf = {
                    let data = level.data();
                    reg.resolve_placed(data, &cfg.feature, "root_system#feature")
                };
                match pf {
                    Some(pf) => place_no_biome_check(
                        level,
                        reg,
                        &pf,
                        random,
                        [mutable.0, mutable.1, mutable.2],
                    ),
                    None => false,
                }
            };
            if placed {
                root_system_place_dirt(level, random, origin, origin.1 + i, cfg);
                return true;
            }
        }
    }
    false
}

/// `RootSystemFeature#place`（26.4.1 字节码）。
pub fn place_root_system(
    level: &mut dyn LevelView,
    reg: &FeatureRegistry,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    cfg: &RootSystemConfig,
) -> bool {
    if !level.is_empty_block(pos.0, pos.1, pos.2) {
        return false;
    }
    if root_system_place_dirt_and_tree(level, reg, random, pos, cfg) {
        root_system_place_roots(level, random, pos, cfg);
    }
    true
}
