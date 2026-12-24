//! `block_pile`, `spring_feature`, `disk`, `netherrack_replace_blobs` and
//! `block_blob` features.

use serde_json::Value;

use crate::data::VanillaData;
use crate::decoration::features::ParsedFeature;
use crate::decoration::level_view::LevelView;
use crate::decoration::predicates::{BlockPredicate, HolderSet, parse_state_json};
use crate::decoration::providers::IntProvider;
use crate::decoration::state_provider::BlockStateProvider;
use crate::error::{WorldError, WorldResult};
use crate::noise::random::WorldgenRandom;

pub fn parse_block_pile(data: &VanillaData, config: &Value) -> WorldResult<ParsedFeature> {
    let provider =
        BlockStateProvider::from_json(data, config.get("state_provider").unwrap_or(&Value::Null))?;
    Ok(ParsedFeature::BlockPile { provider })
}

fn parse_spring_state(data: &VanillaData, v: &Value) -> WorldResult<u32> {
    let fluid = v
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| WorldError::Data(format!("spring state missing id: {v}")))?;
    let props = v.get("properties").and_then(Value::as_object);
    let source = props
        .and_then(|p| p.get("source"))
        .map(|s| s.as_str() == Some("true") || s.as_bool() == Some(true))
        .unwrap_or(false);
    let level = props
        .and_then(|p| p.get("level"))
        .map(|l| {
            l.as_i64()
                .or_else(|| l.as_str().and_then(|s| s.parse().ok()))
                .unwrap_or(8) as i32
        })
        .unwrap_or(8);
    let legacy_level = if source {
        0
    } else {
        let falling = level == 8;
        8 - level.min(8) + if falling { 8 } else { 0 }
    };
    let legacy = legacy_level.to_string();
    data.blocks
        .state(fluid, &[("level", legacy.as_str())])
        .ok_or_else(|| WorldError::Data(format!("unknown fluid block state `{fluid}`")))
}

pub fn parse_spring(data: &VanillaData, config: &Value) -> WorldResult<ParsedFeature> {
    let state = parse_spring_state(data, config.get("state").unwrap_or(&Value::Null))?;
    let requires_block_below = config
        .get("requires_block_below")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let rock_count = config
        .get("rock_count")
        .and_then(Value::as_i64)
        .unwrap_or(4) as i32;
    let hole_count = config
        .get("hole_count")
        .and_then(Value::as_i64)
        .unwrap_or(1) as i32;
    let valid_blocks = HolderSet::from_json(config.get("valid_blocks").unwrap_or(&Value::Null))?;
    Ok(ParsedFeature::Spring {
        state,
        requires_block_below,
        rock_count,
        hole_count,
        valid_blocks,
    })
}

pub fn parse_disk(data: &VanillaData, config: &Value) -> WorldResult<ParsedFeature> {
    let provider =
        BlockStateProvider::from_json(data, config.get("state_provider").unwrap_or(&Value::Null))?;
    let target = BlockPredicate::from_json(data, config.get("target").unwrap_or(&Value::Null))?;
    let radius = IntProvider::from_json(config.get("radius").unwrap_or(&Value::Null))?;
    let half_height = config
        .get("half_height")
        .and_then(Value::as_i64)
        .unwrap_or(0) as i32;
    Ok(ParsedFeature::Disk {
        provider,
        target,
        radius,
        half_height,
    })
}

pub fn parse_replace_blobs(data: &VanillaData, config: &Value) -> WorldResult<ParsedFeature> {
    let target_state = parse_state_json(data, config.get("target").unwrap_or(&Value::Null))?;
    let replace_state = parse_state_json(data, config.get("state").unwrap_or(&Value::Null))?;
    let radius = IntProvider::from_json(config.get("radius").unwrap_or(&Value::Null))?;
    Ok(ParsedFeature::ReplaceBlobs {
        target_state,
        replace_state,
        radius,
    })
}

pub fn parse_block_blob(data: &VanillaData, config: &Value) -> WorldResult<ParsedFeature> {
    let state = parse_state_json(data, config.get("state").unwrap_or(&Value::Null))?;
    let can_place_on =
        BlockPredicate::from_json(data, config.get("can_place_on").unwrap_or(&Value::Null))?;
    Ok(ParsedFeature::BlockBlob {
        state,
        can_place_on,
    })
}

pub fn place_block_pile(
    provider: &BlockStateProvider,
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    origin_x: i32,
    origin_y: i32,
    origin_z: i32,
) -> bool {
    if origin_y < level.min_y() + 5 {
        return false;
    }
    let xr = 2 + random.next_int_bound(2);
    let zr = 2 + random.next_int_bound(2);
    for z in (origin_z - zr)..=(origin_z + zr) {
        for y in origin_y..=(origin_y + 1) {
            for x in (origin_x - xr)..=(origin_x + xr) {
                let xd = origin_x - x;
                let zd = origin_z - z;
                let dist = (xd * xd + zd * zd) as f32;
                if dist <= random.next_float() * 10.0 - random.next_float() * 6.0 {
                    try_place_pile_block(provider, level, random, x, y, z);
                } else if random.next_float() < 0.031 {
                    try_place_pile_block(provider, level, random, x, y, z);
                }
            }
        }
    }
    true
}

fn try_place_pile_block(
    provider: &BlockStateProvider,
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    x: i32,
    y: i32,
    z: i32,
) {
    let data = level.data();
    if !data.blocks.is_air(level.get_block(x, y, z)) {
        return;
    }
    let below = level.get_block(x, y - 1, z);
    let below_name = data.blocks.name(below);
    let may_place = if below_name == "minecraft:dirt_path" {
        random.next_bool()
    } else {
        data.blocks.is_face_sturdy(below, 1)
    };
    if may_place {
        let state = provider.get_state(level, random, x, y, z);
        level.set_block(x, y, z, state);
    }
}

fn holder_contains(data: &VanillaData, set: &HolderSet, state: u32) -> bool {
    set.matches(data.blocks.name(state), &data.block_tags)
}

#[allow(clippy::too_many_arguments)]
pub fn place_spring(
    state: u32,
    requires_block_below: bool,
    rock_count: i32,
    hole_count: i32,
    valid_blocks: &HolderSet,
    level: &mut dyn LevelView,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    let data = level.data();
    let is_valid = |s: u32| holder_contains(data, valid_blocks, s);
    if !is_valid(level.get_block(x, y + 1, z)) {
        return false;
    }
    if requires_block_below && !is_valid(level.get_block(x, y - 1, z)) {
        return false;
    }
    let current = level.get_block(x, y, z);
    if !data.blocks.is_air(current) && !is_valid(current) {
        return false;
    }
    let mut rocks = 0;
    if is_valid(level.get_block(x - 1, y, z)) {
        rocks += 1;
    }
    if is_valid(level.get_block(x + 1, y, z)) {
        rocks += 1;
    }
    if is_valid(level.get_block(x, y, z - 1)) {
        rocks += 1;
    }
    if is_valid(level.get_block(x, y, z + 1)) {
        rocks += 1;
    }
    if is_valid(level.get_block(x, y - 1, z)) {
        rocks += 1;
    }
    let mut holes = 0;
    if data.blocks.is_air(level.get_block(x - 1, y, z)) {
        holes += 1;
    }
    if data.blocks.is_air(level.get_block(x + 1, y, z)) {
        holes += 1;
    }
    if data.blocks.is_air(level.get_block(x, y, z - 1)) {
        holes += 1;
    }
    if data.blocks.is_air(level.get_block(x, y, z + 1)) {
        holes += 1;
    }
    if data.blocks.is_air(level.get_block(x, y - 1, z)) {
        holes += 1;
    }
    if rocks == rock_count && holes == hole_count {
        level.set_block(x, y, z, state);
        true
    } else {
        false
    }
}

#[allow(clippy::too_many_arguments)]
pub fn place_disk(
    provider: &BlockStateProvider,
    target: &BlockPredicate,
    radius: &IntProvider,
    half_height: i32,
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    origin_x: i32,
    origin_y: i32,
    origin_z: i32,
) -> bool {
    let top = origin_y + half_height;
    let bottom = origin_y - half_height - 1;
    let r = radius.sample(random);
    let mut placed_any = false;
    for z in (origin_z - r)..=(origin_z + r) {
        for x in (origin_x - r)..=(origin_x + r) {
            let xd = x - origin_x;
            let zd = z - origin_z;
            if xd * xd + zd * zd <= r * r {
                let mut placed_column = false;
                let mut placed_above = false;
                for y in ((bottom + 1)..=top).rev() {
                    if target.test(level, x, y, z) {
                        if let Some(state) = provider.get_optional_state(level, random, x, y, z) {
                            level.set_block(x, y, z, state);
                            let _ = placed_above;
                            placed_above = true;
                            placed_column = true;
                        }
                    } else {
                        placed_above = false;
                    }
                }
                placed_any |= placed_column;
            }
        }
    }
    placed_any
}

#[allow(clippy::too_many_arguments)]
pub fn place_replace_blobs(
    target_state: u32,
    replace_state: u32,
    radius: &IntProvider,
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    origin_x: i32,
    origin_y: i32,
    origin_z: i32,
) -> bool {
    let target_block = level.data().blocks.name(target_state).to_string();
    let mut cursor_y = origin_y.clamp(level.min_y() + 1, level.max_y());
    let mut center: Option<[i32; 3]> = None;
    while cursor_y > level.min_y() + 1 {
        if level
            .data()
            .blocks
            .name(level.get_block(origin_x, cursor_y, origin_z))
            == target_block
        {
            center = Some([origin_x, cursor_y, origin_z]);
            break;
        }
        cursor_y -= 1;
    }
    let Some(center) = center else {
        return false;
    };
    let rx = radius.sample(random);
    let ry = radius.sample(random);
    let rz = radius.sample(random);
    let max_radius = rx.max(ry.max(rz));
    let mut replaced_any = false;
    for (dx, dy, dz) in manhattan_order(rx, ry, rz) {
        let pos = [center[0] + dx, center[1] + dy, center[2] + dz];
        let dist = dx.abs() + dy.abs() + dz.abs();
        if dist > max_radius {
            break;
        }
        if level
            .data()
            .blocks
            .name(level.get_block(pos[0], pos[1], pos[2]))
            == target_block
        {
            level.set_block(pos[0], pos[1], pos[2], replace_state);
            replaced_any = true;
        }
    }
    replaced_any
}

/// `BlockPos.withinBoxByManhattanDistance` iteration order.
fn manhattan_order(reach_x: i32, reach_y: i32, reach_z: i32) -> Vec<(i32, i32, i32)> {
    let max_depth = reach_x + reach_y + reach_z;
    let mut out = Vec::new();
    let mut depth = 0;
    let mut max_x = 0;
    let mut max_y = 0;
    let mut x = 0;
    let mut y = 0;
    loop {
        if y > max_y {
            x += 1;
            if x > max_x {
                depth += 1;
                if depth > max_depth {
                    break;
                }
                max_x = reach_x.min(depth);
                x = -max_x;
            }
            max_y = reach_y.min(depth - x.abs());
            y = -max_y;
        }
        let z = depth - x.abs() - y.abs();
        if z <= reach_z {
            out.push((x, y, z));
            if z != 0 {
                out.push((x, y, -z));
            }
        }
        y += 1;
    }
    out
}

pub fn place_block_blob(
    state: u32,
    can_place_on: &BlockPredicate,
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    origin_x: i32,
    origin_y: i32,
    origin_z: i32,
) -> bool {
    let mut ox = origin_x;
    let mut oy = origin_y;
    let mut oz = origin_z;
    while oy > level.min_y() + 3 && !can_place_on.test(level, ox, oy - 1, oz) {
        oy -= 1;
    }
    if oy <= level.min_y() + 3 {
        return false;
    }
    for _ in 0..3 {
        let xr = random.next_int_bound(2);
        let yr = random.next_int_bound(2);
        let zr = random.next_int_bound(2);
        let tr = (xr + yr + zr) as f32 * 0.333 + 0.5;
        for z in (oz - zr)..=(oz + zr) {
            for y in (oy - yr)..=(oy + yr) {
                for x in (ox - xr)..=(ox + xr) {
                    let dx = x - ox;
                    let dy = y - oy;
                    let dz = z - oz;
                    if (dx * dx + dy * dy + dz * dz) as f64 <= (tr * tr) as f64 {
                        level.set_block(x, y, z, state);
                    }
                }
            }
        }
        ox += -1 + random.next_int_bound(2);
        oy -= random.next_int_bound(2);
        oz += -1 + random.next_int_bound(2);
    }
    true
}
