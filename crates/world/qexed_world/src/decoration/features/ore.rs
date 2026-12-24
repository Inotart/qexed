//! `ore` and `scattered_ore` features.

use serde_json::Value;

use crate::data::VanillaData;
use crate::decoration::features::{BlockReplacement, ParsedFeature};
use crate::decoration::level_view::{HeightmapType, LevelView};
use crate::decoration::predicates::{RuleTest, parse_state_json};
use crate::error::{WorldError, WorldResult};
use crate::math::{mth_ceil, mth_floor, mth_length3, mth_sin};
use crate::noise::random::WorldgenRandom;

pub fn parse(data: &VanillaData, config: &Value, scattered: bool) -> WorldResult<ParsedFeature> {
    let mut targets = Vec::new();
    let arr = config
        .get("targets")
        .and_then(Value::as_array)
        .ok_or_else(|| WorldError::Data("ore missing targets".into()))?;
    for t in arr {
        let rule = RuleTest::from_json(data, t.get("target").unwrap_or(&Value::Null))?;
        let state = parse_state_json(data, t.get("state").unwrap_or(&Value::Null))?;
        targets.push(BlockReplacement {
            target: rule,
            state,
        });
    }
    let size = config.get("size").and_then(Value::as_i64).unwrap_or(0) as i32;
    let discard_chance = config
        .get("discard_chance_on_air_exposure")
        .and_then(Value::as_f64)
        .unwrap_or(0.0) as f32;
    if scattered {
        Ok(ParsedFeature::ScatteredOre {
            targets,
            size,
            discard_chance,
        })
    } else {
        Ok(ParsedFeature::Ore {
            targets,
            size,
            discard_chance,
        })
    }
}

fn should_skip_air_check(random: &mut WorldgenRandom, discard: f32) -> bool {
    if discard <= 0.0 {
        true
    } else if discard >= 1.0 {
        false
    } else {
        random.next_float() >= discard
    }
}

fn is_adjacent_to_air(level: &dyn LevelView, x: i32, y: i32, z: i32) -> bool {
    let data = level.data();
    for off in crate::decoration::predicates::DIR_OFFSETS {
        if data
            .blocks
            .is_air(level.get_block(x + off[0], y + off[1], z + off[2]))
        {
            return true;
        }
    }
    false
}

fn check_air_exposure(
    level: &dyn LevelView,
    random: &mut WorldgenRandom,
    discard: f32,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    if should_skip_air_check(random, discard) {
        true
    } else {
        !is_adjacent_to_air(level, x, y, z)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn place_ore(
    targets: &[BlockReplacement],
    size: i32,
    discard: f32,
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    origin_x: i32,
    origin_y: i32,
    origin_z: i32,
) -> bool {
    let dir = (random.next_float() * std::f32::consts::PI) as f64;
    let spread_xy = size as f32 / 8.0;
    let max_radius = ((size as f32 / 16.0 * 2.0 + 1.0) / 2.0).ceil() as i32;
    let sin_dir = dir.sin();
    let cos_dir = dir.cos();
    let x0 = origin_x as f64 + sin_dir * spread_xy as f64;
    let x1 = origin_x as f64 - sin_dir * spread_xy as f64;
    let z0 = origin_z as f64 + cos_dir * spread_xy as f64;
    let z1 = origin_z as f64 - cos_dir * spread_xy as f64;
    let y0 = (origin_y + random.next_int_bound(3) - 2) as f64;
    let y1 = (origin_y + random.next_int_bound(3) - 2) as f64;
    let spread_ceil = mth_ceil(spread_xy as f64);
    let x_start = origin_x - spread_ceil - max_radius;
    let y_start = origin_y - 2 - max_radius;
    let z_start = origin_z - spread_ceil - max_radius;
    let size_xz = 2 * (spread_ceil + max_radius);
    if !level.any_height_matches(
        HeightmapType::OceanFloorWg,
        x_start,
        z_start,
        x_start + size_xz - 1,
        z_start + size_xz - 1,
        y_start,
        i32::MAX,
    ) {
        if std::env::var_os("QEXED_ORE_DEBUG").is_some() {
            eprintln!(
                "ore skip origin=({origin_x},{origin_y},{origin_z}) y_start={y_start} h=({},{},{})",
                level.get_height(HeightmapType::OceanFloorWg, origin_x, origin_z),
                level.get_height(HeightmapType::MotionBlocking, origin_x, origin_z),
                level.get_height(HeightmapType::WorldSurface, origin_x, origin_z)
            );
        }
        return false;
    }
    do_place_ore(
        level, targets, size, discard, random, x0, x1, z0, z1, y0, y1, x_start, z_start, size_xz,
    )
}

#[allow(clippy::too_many_arguments)]
fn do_place_ore(
    level: &mut dyn LevelView,
    targets: &[BlockReplacement],
    size: i32,
    discard: f32,
    random: &mut WorldgenRandom,
    x0: f64,
    x1: f64,
    z0: f64,
    z1: f64,
    y0: f64,
    y1: f64,
    x_start: i32,
    z_start: i32,
    size_xz: i32,
) -> bool {
    let mut placed = 0;
    let mut data_pts = vec![0.0f64; (size as usize) * 4];
    let mut max_radius = 0.0f64;

    for i in 0..size {
        let step = i as f32 / size as f32;
        let xx = crate::math::lerp_d(step as f64, x0, x1);
        let yy = crate::math::lerp_d(step as f64, y0, y1);
        let zz = crate::math::lerp_d(step as f64, z0, z1);
        let ss = random.next_double() * size as f64 / 16.0;
        let sin_val = mth_sin((std::f32::consts::PI * step) as f64) as f64;
        let r = ((sin_val + 1.0) * ss + 1.0) / 2.0;
        let idx = (i as usize) * 4;
        data_pts[idx] = xx;
        data_pts[idx + 1] = yy;
        data_pts[idx + 2] = zz;
        data_pts[idx + 3] = r;
        max_radius = max_radius.max(r);
    }

    let step_dist = mth_length3(x1 - x0, y1 - y0, z1 - z0) / size as f64;
    for i in 0..(size - 1) {
        let idx = (i as usize) * 4;
        if data_pts[idx + 3] <= 0.0 {
            continue;
        }
        let radius = data_pts[idx + 3];
        for j in (i + 1)..size {
            let jdx = (j as usize) * 4;
            let other_radius = data_pts[jdx + 3];
            if other_radius <= 0.0 {
                continue;
            }
            let dist = (j - i) as f64 * step_dist;
            let dr = radius - other_radius;
            if dr * dr > dist * dist {
                if dr <= 0.0 {
                    data_pts[idx + 3] = -1.0;
                    break;
                }
                data_pts[jdx + 3] = -1.0;
            }
            if dist > max_radius {
                break;
            }
        }
    }

    let lowest_allowed_y = level.min_y();
    let highest_allowed_y = level.max_y();
    let grid_max_x = x_start + size_xz - 1;
    let grid_max_z = z_start + size_xz - 1;
    let n = (size_xz as usize) * (size_xz as usize);
    let mut column_min_y = vec![i32::MAX; n];
    let mut column_max_y = vec![i32::MIN; n];
    let mut touched_min_x = size_xz;
    let mut touched_max_x = -1;
    let mut touched_min_z = size_xz;
    let mut touched_max_z = -1;

    for ix in 0..size {
        let idx = (ix as usize) * 4;
        let r = data_pts[idx + 3];
        if r < 0.0 {
            continue;
        }
        let r_sq = r * r;
        let xx = data_pts[idx];
        let yy = data_pts[idx + 1];
        let zz = data_pts[idx + 2];
        let x_min = mth_floor(xx - r).max(x_start);
        let z_min = mth_floor(zz - r).max(z_start);
        let x_max = mth_floor(xx + r).clamp(x_min, grid_max_x);
        let z_max = mth_floor(zz + r).clamp(z_min, grid_max_z);
        touched_min_x = touched_min_x.min(x_min - x_start);
        touched_max_x = touched_max_x.max(x_max - x_start);
        touched_min_z = touched_min_z.min(z_min - z_start);
        touched_max_z = touched_max_z.max(z_max - z_start);
        for x in x_min..=x_max {
            let dx = x as f64 + 0.5 - xx;
            let remaining_after_x_sqr = r_sq - dx * dx;
            if remaining_after_x_sqr <= 0.0 {
                continue;
            }
            let row_offset = (x - x_start) * size_xz - z_start;
            for z in z_min..=z_max {
                let dz = z as f64 + 0.5 - zz;
                let remaining_sqr = remaining_after_x_sqr - dz * dz;
                if remaining_sqr <= 0.0 {
                    continue;
                }
                let half_span = remaining_sqr.sqrt();
                let y_low = (mth_floor(yy - 0.5 - half_span) + 1).max(lowest_allowed_y);
                let y_high = (mth_ceil(yy - 0.5 + half_span) - 1).min(highest_allowed_y);
                if y_low <= y_high {
                    let index = (row_offset + z) as usize;
                    column_min_y[index] = column_min_y[index].min(y_low);
                    column_max_y[index] = column_max_y[index].max(y_high);
                }
            }
        }
    }

    for grid_x in touched_min_x..=touched_max_x {
        let xx = x_start + grid_x;
        let row_offset = grid_x * size_xz;
        for grid_z in touched_min_z..=touched_max_z {
            let index = (row_offset + grid_z) as usize;
            let y_min = column_min_y[index];
            if y_min == i32::MAX {
                continue;
            }
            let y_max = column_max_y[index];
            let zx = z_start + grid_z;
            let can_write_whole_column = level.ensure_can_write(xx, y_min, zx)
                && (y_max == y_min || level.ensure_can_write(xx, y_max, zx));
            for y in y_min..=y_max {
                if !(can_write_whole_column || level.ensure_can_write(xx, y, zx)) {
                    continue;
                }
                let block_state = level.get_block(xx, y, zx);
                let mut matched = None;
                {
                    let data = level.data();
                    for target_state in targets {
                        if target_state
                            .target
                            .test(data, block_state, xx, y, zx, random)
                        {
                            matched = Some(target_state.state);
                            break;
                        }
                    }
                }
                if let Some(new_state) = matched {
                    if check_air_exposure(level, random, discard, xx, y, zx) {
                        level.set_block(xx, y, zx, new_state);
                        placed += 1;
                    }
                }
            }
        }
    }
    if std::env::var_os("QEXED_ORE_DEBUG").is_some() {
        eprintln!(
            "ore state={} origin=({x0:.1},{y0:.1},{z0:.1}) size={size} placed={placed} touched=({touched_min_x}..{touched_max_x},{touched_min_z}..{touched_max_z}) grid={size_xz}",
            level.data().blocks.name(targets[0].state)
        );
    }
    placed > 0
}

pub fn place_scattered_ore(
    targets: &[BlockReplacement],
    size: i32,
    discard: f32,
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    origin_x: i32,
    origin_y: i32,
    origin_z: i32,
) -> bool {
    let number_of_tries = random.next_int_bound(size + 1);
    for i in 0..number_of_tries {
        let max_dist = i.min(7);
        let xd = ((random.next_float() - random.next_float()) * max_dist as f32).round() as i32;
        let yd = ((random.next_float() - random.next_float()) * max_dist as f32).round() as i32;
        let zd = ((random.next_float() - random.next_float()) * max_dist as f32).round() as i32;
        let tx = origin_x + xd;
        let ty = origin_y + yd;
        let tz = origin_z + zd;
        let block_state = level.get_block(tx, ty, tz);
        let mut matched = None;
        {
            let data = level.data();
            for target_state in targets {
                if target_state
                    .target
                    .test(data, block_state, tx, ty, tz, random)
                {
                    matched = Some(target_state.state);
                    break;
                }
            }
        }
        if let Some(new_state) = matched {
            if check_air_exposure(level, random, discard, tx, ty, tz) {
                level.set_block(tx, ty, tz, new_state);
            }
        }
    }
    true
}
