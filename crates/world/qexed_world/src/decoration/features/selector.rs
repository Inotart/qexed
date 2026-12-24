//! Selector/sequence features (`random_selector`, `simple_random_selector`,
//! `weighted_random_selector`, `sequence`, `random_boolean_selector`).

use serde_json::Value;

use crate::decoration::features::{FeatureRegistry, ParsedFeature};
use crate::decoration::level_view::LevelView;
use crate::decoration::placement::place_no_biome_check;
use crate::decoration::providers::weighted_entries;
use crate::error::{WorldError, WorldResult};
use crate::noise::random::WorldgenRandom;

pub fn parse_random_selector(config: &Value) -> WorldResult<ParsedFeature> {
    let mut features = Vec::new();
    if let Some(arr) = config.get("features").and_then(Value::as_array) {
        for e in arr {
            let chance = e.get("chance").and_then(Value::as_f64).unwrap_or(0.0) as f32;
            let f = e.get("feature").cloned().unwrap_or(Value::Null);
            features.push((f, chance));
        }
    }
    let default = config.get("default").cloned().unwrap_or(Value::Null);
    if default.is_null() {
        return Err(WorldError::Data("random_selector missing default".into()));
    }
    Ok(ParsedFeature::RandomSelector { features, default })
}

pub fn parse_simple_random_selector(config: &Value) -> WorldResult<ParsedFeature> {
    let features = config
        .get("features")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    Ok(ParsedFeature::SimpleRandomSelector { features })
}

pub fn parse_weighted_random_selector(config: &Value) -> WorldResult<ParsedFeature> {
    let fv = config.get("features").unwrap_or(config);
    let entries = weighted_entries(fv)
        .into_iter()
        .map(|(w, v)| (v.clone(), w))
        .collect();
    Ok(ParsedFeature::WeightedRandomSelector { entries })
}

pub fn parse_sequence(config: &Value) -> WorldResult<ParsedFeature> {
    let features = config
        .get("features")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    Ok(ParsedFeature::Sequence { features })
}

pub fn parse_random_boolean_selector(config: &Value) -> WorldResult<ParsedFeature> {
    let feature_true = config.get("feature_true").cloned().unwrap_or(Value::Null);
    let feature_false = config.get("feature_false").cloned().unwrap_or(Value::Null);
    Ok(ParsedFeature::RandomBooleanSelector {
        feature_true,
        feature_false,
    })
}

fn place_ref(
    level: &mut dyn LevelView,
    reg: &FeatureRegistry,
    v: &Value,
    hint: &str,
    random: &mut WorldgenRandom,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    let data = level.data();
    match reg.resolve_placed(data, v, hint) {
        Some(pf) => place_no_biome_check(level, reg, &pf, random, [x, y, z]),
        None => false,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn place_random_selector(
    features: &[(Value, f32)],
    default: &Value,
    level: &mut dyn LevelView,
    reg: &FeatureRegistry,
    random: &mut WorldgenRandom,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    for (i, (f, chance)) in features.iter().enumerate() {
        if random.next_float() < *chance {
            return place_ref(
                level,
                reg,
                f,
                &format!("random_selector#{i}"),
                random,
                x,
                y,
                z,
            );
        }
    }
    place_ref(
        level,
        reg,
        default,
        "random_selector#default",
        random,
        x,
        y,
        z,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn place_simple_random_selector(
    features: &[Value],
    level: &mut dyn LevelView,
    reg: &FeatureRegistry,
    random: &mut WorldgenRandom,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    if features.is_empty() {
        return false;
    }
    let index = random.next_int_bound(features.len() as i32) as usize;
    place_ref(
        level,
        reg,
        &features[index],
        &format!("simple_random_selector#{index}"),
        random,
        x,
        y,
        z,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn place_weighted_random_selector(
    entries: &[(Value, i32)],
    level: &mut dyn LevelView,
    reg: &FeatureRegistry,
    random: &mut WorldgenRandom,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    if entries.is_empty() {
        return false;
    }
    let total: i32 = entries.iter().map(|(_, w)| *w).sum();
    if total <= 0 {
        return false;
    }
    let mut selection = random.next_int_bound(total);
    let mut chosen = None;
    for (i, (v, w)) in entries.iter().enumerate() {
        selection -= *w;
        if selection < 0 {
            chosen = Some((i, v));
            break;
        }
    }
    match chosen {
        Some((i, v)) => place_ref(
            level,
            reg,
            v,
            &format!("weighted_random_selector#{i}"),
            random,
            x,
            y,
            z,
        ),
        None => false,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn place_sequence(
    features: &[Value],
    level: &mut dyn LevelView,
    reg: &FeatureRegistry,
    random: &mut WorldgenRandom,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    for (i, f) in features.iter().enumerate() {
        if !place_ref(level, reg, f, &format!("sequence#{i}"), random, x, y, z) {
            return false;
        }
    }
    true
}

#[allow(clippy::too_many_arguments)]
pub fn place_random_boolean_selector(
    feature_true: &Value,
    feature_false: &Value,
    level: &mut dyn LevelView,
    reg: &FeatureRegistry,
    random: &mut WorldgenRandom,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    let v = if random.next_bool() {
        feature_true
    } else {
        feature_false
    };
    place_ref(level, reg, v, "random_boolean_selector", random, x, y, z)
}
