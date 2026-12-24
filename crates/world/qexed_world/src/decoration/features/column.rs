//! `block_column`, `overlay` and `single_block_pillar` features.

use serde_json::Value;

use crate::data::VanillaData;
use crate::decoration::features::{FeatureRegistry, ParsedFeature};
use crate::decoration::level_view::LevelView;
use crate::decoration::placement::place_no_biome_check;
use crate::decoration::predicates::{BlockPredicate, DIR_OFFSETS, parse_direction};
use crate::decoration::providers::IntProvider;
use crate::decoration::state_provider::BlockStateProvider;
use crate::error::{WorldError, WorldResult};
use crate::noise::random::WorldgenRandom;

pub fn parse_block_column(data: &VanillaData, config: &Value) -> WorldResult<ParsedFeature> {
    let mut layers = Vec::new();
    let arr = config
        .get("layers")
        .and_then(Value::as_array)
        .ok_or_else(|| WorldError::Data("block_column missing layers".into()))?;
    for l in arr {
        let height = IntProvider::from_json(l.get("height").unwrap_or(&Value::Null))?;
        let provider =
            BlockStateProvider::from_json(data, l.get("provider").unwrap_or(&Value::Null))?;
        layers.push((height, provider));
    }
    let direction = parse_direction(
        config
            .get("direction")
            .and_then(Value::as_str)
            .unwrap_or("up"),
    );
    let allowed_placement = BlockPredicate::from_json(
        data,
        config.get("allowed_placement").unwrap_or(&Value::Null),
    )?;
    let prioritize_tip = config
        .get("prioritize_tip")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    Ok(ParsedFeature::BlockColumn {
        layers,
        direction,
        allowed_placement,
        prioritize_tip,
    })
}

fn truncate(layer_heights: &mut [i32], total_height: i32, new_height: i32, prioritize_tip: bool) {
    let mut amount_to_remove = total_height - new_height;
    let direction: i32 = if prioritize_tip { 1 } else { -1 };
    let mut i: i32 = if prioritize_tip {
        0
    } else {
        layer_heights.len() as i32 - 1
    };
    let end: i32 = if prioritize_tip {
        layer_heights.len() as i32
    } else {
        -1
    };
    while i != end && amount_to_remove > 0 {
        let this_layer = layer_heights[i as usize];
        let to_remove = this_layer.min(amount_to_remove);
        amount_to_remove -= to_remove;
        layer_heights[i as usize] -= to_remove;
        i += direction;
    }
}

#[allow(clippy::too_many_arguments)]
pub fn place_block_column(
    layers: &[(IntProvider, BlockStateProvider)],
    direction: usize,
    allowed_placement: &BlockPredicate,
    prioritize_tip: bool,
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    origin_x: i32,
    origin_y: i32,
    origin_z: i32,
) -> bool {
    let layer_count = layers.len();
    let mut layer_heights = vec![0i32; layer_count];
    let mut total_height = 0;
    for (i, (height, _)) in layers.iter().enumerate() {
        layer_heights[i] = height.sample(random);
        total_height += layer_heights[i];
    }
    if total_height == 0 {
        return false;
    }
    let off = DIR_OFFSETS[direction];
    let mut place_pos = [origin_x, origin_y, origin_z];
    let mut next_pos = [origin_x + off[0], origin_y + off[1], origin_z + off[2]];
    for y in 0..total_height {
        if !allowed_placement.test(level, next_pos[0], next_pos[1], next_pos[2]) {
            truncate(&mut layer_heights, total_height, y, prioritize_tip);
            break;
        }
        next_pos = [
            next_pos[0] + off[0],
            next_pos[1] + off[1],
            next_pos[2] + off[2],
        ];
    }
    for (i, (_, provider)) in layers.iter().enumerate() {
        let count = layer_heights[i];
        if count == 0 {
            continue;
        }
        for _ in 0..count {
            let state = provider.get_state(level, random, place_pos[0], place_pos[1], place_pos[2]);
            level.set_block(place_pos[0], place_pos[1], place_pos[2], state);
            place_pos = [
                place_pos[0] + off[0],
                place_pos[1] + off[1],
                place_pos[2] + off[2],
            ];
        }
    }
    true
}

pub fn parse_overlay(config: &Value) -> WorldResult<ParsedFeature> {
    let features = config
        .get("features")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    Ok(ParsedFeature::Overlay { features })
}

#[allow(clippy::too_many_arguments)]
pub fn place_overlay(
    features: &[Value],
    level: &mut dyn LevelView,
    reg: &FeatureRegistry,
    random: &mut WorldgenRandom,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    let mut placed_any = false;
    for (i, f) in features.iter().enumerate() {
        let data = level.data();
        if let Some(pf) = reg.resolve_placed(data, f, &format!("overlay#{i}")) {
            placed_any |= place_no_biome_check(level, reg, &pf, random, [x, y, z]);
        }
    }
    placed_any
}

pub fn parse_single_block_pillar(data: &VanillaData, config: &Value) -> WorldResult<ParsedFeature> {
    let block = BlockStateProvider::from_json(data, config.get("block").unwrap_or(&Value::Null))?;
    let can_replace = match config.get("can_replace") {
        Some(v) if !v.is_null() => BlockPredicate::from_json(data, v)?,
        _ => BlockPredicate::True,
    };
    let direction = parse_direction(
        config
            .get("direction")
            .and_then(Value::as_str)
            .unwrap_or("up"),
    );
    let chance_to_continue = config
        .get("chance_to_continue")
        .and_then(Value::as_f64)
        .unwrap_or(1.0) as f32;
    let cap_feature = config.get("cap_feature").filter(|v| !v.is_null()).cloned();
    Ok(ParsedFeature::SingleBlockPillar {
        block,
        can_replace,
        direction,
        chance_to_continue,
        cap_feature,
    })
}

#[allow(clippy::too_many_arguments)]
pub fn place_single_block_pillar(
    block: &BlockStateProvider,
    can_replace: &BlockPredicate,
    direction: usize,
    chance_to_continue: f32,
    cap_feature: Option<&Value>,
    level: &mut dyn LevelView,
    reg: &FeatureRegistry,
    random: &mut WorldgenRandom,
    origin_x: i32,
    origin_y: i32,
    origin_z: i32,
) -> bool {
    let off = DIR_OFFSETS[direction];
    let mut pos = [origin_x, origin_y, origin_z];
    while can_replace.test(level, pos[0], pos[1], pos[2])
        && random.next_float() < chance_to_continue
        && !level.is_outside_build_height(pos[1])
    {
        let state = block.get_state(level, random, pos[0], pos[1], pos[2]);
        level.set_block(pos[0], pos[1], pos[2], state);
        pos = [pos[0] + off[0], pos[1] + off[1], pos[2] + off[2]];
    }
    pos = [pos[0] - off[0], pos[1] - off[1], pos[2] - off[2]];
    if let Some(cap) = cap_feature {
        let data = level.data();
        if let Some(pf) = reg.resolve_placed(data, cap, "single_block_pillar#cap") {
            place_no_biome_check(level, reg, &pf, random, pos);
        }
    }
    true
}
