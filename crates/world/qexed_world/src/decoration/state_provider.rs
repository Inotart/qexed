//! `BlockStateProvider` (10 types) and `NormalNoise` parameter JSON parsing.

use serde_json::Value;

use crate::data::VanillaData;
use crate::decoration::level_view::LevelView;
use crate::decoration::predicates::{BlockPredicate, parse_state_json};
use crate::decoration::providers::{IntProvider, weighted_entries, weighted_pick};
use crate::error::{WorldError, WorldResult};
use crate::noise::normal::{NormalNoise, NormalNoiseParameters, Normalization};
use crate::noise::perlin::Noise;
use crate::noise::random::{RandomSource, WorldgenRandom};

pub fn parse_normal_noise(v: &Value) -> WorldResult<NormalNoise> {
    let base_amplitude = v
        .get("base_amplitude")
        .and_then(Value::as_f64)
        .unwrap_or(1.0);
    let base_octave = v.get("base_octave").and_then(Value::as_i64).unwrap_or(0) as i32;
    let octave_count = v.get("octave_count").and_then(Value::as_i64).unwrap_or(1) as i32;
    let normalize = match v.get("normalize") {
        None => Normalization::Enabled,
        Some(Value::Bool(b)) => {
            if *b {
                Normalization::Enabled
            } else {
                Normalization::Disabled
            }
        }
        Some(Value::String(s)) if s == "legacy" => Normalization::Legacy,
        Some(Value::String(_)) => Normalization::Enabled,
        _ => Normalization::Enabled,
    };
    let amplitude_modifiers: Vec<f64> = v
        .get("amplitude_modifiers")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_default();
    Ok(NormalNoise::new(NormalNoiseParameters {
        base_amplitude,
        base_octave,
        octave_count,
        normalize,
        amplitude_modifiers,
    }))
}

#[derive(Debug)]
pub struct NoiseState {
    pub noise: crate::noise::perlin::NoiseStack,
}

#[derive(Debug)]
pub enum BlockStateProvider {
    Simple(u32),
    CopyProperties {
        source: Box<BlockStateProvider>,
    },
    Noise {
        noise: NoiseState,
        scale: f32,
        states: Vec<u32>,
    },
    DualNoise {
        variety_min: i32,
        variety_max: i32,
        slow_noise: NoiseState,
        slow_scale: f32,
        noise: NoiseState,
        scale: f32,
        states: Vec<u32>,
    },
    NoiseThreshold {
        noise: NoiseState,
        scale: f32,
        threshold: f32,
        high_chance: f32,
        default_state: u32,
        low_states: Vec<u32>,
        high_states: Vec<u32>,
    },
    RandomBlock {
        blocks: crate::decoration::predicates::HolderSet,
    },
    RandomizedInt {
        source: Box<BlockStateProvider>,
        property: String,
        values: IntProvider,
    },
    Rotated {
        state: Box<BlockStateProvider>,
        direction: Option<usize>,
    },
    RuleBased {
        fallback: Option<Box<BlockStateProvider>>,
        rules: Vec<(BlockPredicate, BlockStateProvider)>,
    },
    Weighted {
        entries: Vec<(i32, BlockStateProvider)>,
    },
}

fn parse_states(data: &VanillaData, v: &Value) -> WorldResult<Vec<u32>> {
    let mut out = Vec::new();
    if let Some(arr) = v.as_array() {
        for e in arr {
            out.push(parse_state_json(data, e)?);
        }
    }
    Ok(out)
}

fn make_noise(seed: i64, params: &NormalNoise) -> NoiseState {
    let mut source = RandomSource::legacy(seed);
    NoiseState {
        noise: params.create(&mut source),
    }
}

impl BlockStateProvider {
    pub fn from_json(data: &VanillaData, v: &Value) -> WorldResult<Self> {
        // Registry reference string or inline block state string.
        if let Some(s) = v.as_str() {
            if let Some(raw) = data.raw("block_state_provider", s) {
                return Self::from_json(data, raw);
            }
            let state = data
                .blocks
                .state_from_string(s)
                .ok_or_else(|| WorldError::Data(format!("unknown block state/provider `{s}`")))?;
            return Ok(BlockStateProvider::Simple(state));
        }
        if let Some(o) = v.as_object() {
            if o.contains_key("id") || o.contains_key("Name") {
                return Ok(BlockStateProvider::Simple(parse_state_json(data, v)?));
            }
            let ty = o
                .get("type")
                .and_then(Value::as_str)
                .ok_or_else(|| WorldError::Data(format!("state provider missing type: {v}")))?;
            let short = ty.strip_prefix("minecraft:").unwrap_or(ty);
            return match short {
                "simple_state_provider" | "simple" => {
                    let state = parse_state_json(data, v.get("state").unwrap_or(&Value::Null))?;
                    Ok(BlockStateProvider::Simple(state))
                }
                "copy_properties" => Ok(BlockStateProvider::CopyProperties {
                    source: Box::new(Self::from_json(
                        data,
                        v.get("source").unwrap_or(&Value::Null),
                    )?),
                }),
                "noise" => {
                    let seed = v.get("seed").and_then(Value::as_i64).unwrap_or(0);
                    let params = parse_normal_noise(v.get("noise").unwrap_or(&Value::Null))?;
                    let scale = v.get("scale").and_then(Value::as_f64).unwrap_or(1.0) as f32;
                    let states = parse_states(data, v.get("states").unwrap_or(&Value::Null))?;
                    Ok(BlockStateProvider::Noise {
                        noise: make_noise(seed, &params),
                        scale,
                        states,
                    })
                }
                "dual_noise" => {
                    let seed = v.get("seed").and_then(Value::as_i64).unwrap_or(0);
                    let params = parse_normal_noise(v.get("noise").unwrap_or(&Value::Null))?;
                    let scale = v.get("scale").and_then(Value::as_f64).unwrap_or(1.0) as f32;
                    let states = parse_states(data, v.get("states").unwrap_or(&Value::Null))?;
                    let slow_params =
                        parse_normal_noise(v.get("slow_noise").unwrap_or(&Value::Null))?;
                    let slow_scale =
                        v.get("slow_scale").and_then(Value::as_f64).unwrap_or(1.0) as f32;
                    let variety = v.get("variety").unwrap_or(&Value::Null);
                    let variety_min = variety
                        .get("min_inclusive")
                        .and_then(Value::as_i64)
                        .unwrap_or(1) as i32;
                    let variety_max = variety
                        .get("max_inclusive")
                        .and_then(Value::as_i64)
                        .unwrap_or(1) as i32;
                    Ok(BlockStateProvider::DualNoise {
                        variety_min,
                        variety_max,
                        slow_noise: make_noise(seed, &slow_params),
                        slow_scale,
                        noise: make_noise(seed, &params),
                        scale,
                        states,
                    })
                }
                "noise_threshold" => {
                    let seed = v.get("seed").and_then(Value::as_i64).unwrap_or(0);
                    let params = parse_normal_noise(v.get("noise").unwrap_or(&Value::Null))?;
                    let scale = v.get("scale").and_then(Value::as_f64).unwrap_or(1.0) as f32;
                    let threshold =
                        v.get("threshold").and_then(Value::as_f64).unwrap_or(0.0) as f32;
                    let high_chance =
                        v.get("high_chance").and_then(Value::as_f64).unwrap_or(0.0) as f32;
                    let default_state =
                        parse_state_json(data, v.get("default_state").unwrap_or(&Value::Null))?;
                    let low_states =
                        parse_states(data, v.get("low_states").unwrap_or(&Value::Null))?;
                    let high_states =
                        parse_states(data, v.get("high_states").unwrap_or(&Value::Null))?;
                    Ok(BlockStateProvider::NoiseThreshold {
                        noise: make_noise(seed, &params),
                        scale,
                        threshold,
                        high_chance,
                        default_state,
                        low_states,
                        high_states,
                    })
                }
                "random_block_state_provider" | "random_block" => {
                    Ok(BlockStateProvider::RandomBlock {
                        blocks: crate::decoration::predicates::HolderSet::from_json(
                            v.get("blocks").unwrap_or(&Value::Null),
                        )?,
                    })
                }
                "randomized_int_state_provider" | "randomized_int" => {
                    let source = Box::new(Self::from_json(
                        data,
                        v.get("source").unwrap_or(&Value::Null),
                    )?);
                    let property = v
                        .get("property")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let values = IntProvider::from_json(v.get("values").unwrap_or(&Value::Null))?;
                    Ok(BlockStateProvider::RandomizedInt {
                        source,
                        property,
                        values,
                    })
                }
                "rotated_block_provider" | "rotated" => {
                    let state = Box::new(Self::from_json(
                        data,
                        v.get("state").unwrap_or(&Value::Null),
                    )?);
                    let direction = v
                        .get("direction")
                        .and_then(Value::as_str)
                        .map(crate::decoration::predicates::parse_direction);
                    Ok(BlockStateProvider::Rotated { state, direction })
                }
                "rule_based_state_provider" | "rule_based" => {
                    let fallback = match v.get("fallback") {
                        Some(f) if !f.is_null() => Some(Box::new(Self::from_json(data, f)?)),
                        _ => None,
                    };
                    let mut rules = Vec::new();
                    if let Some(arr) = v.get("rules").and_then(Value::as_array) {
                        for r in arr {
                            let pred = BlockPredicate::from_json(
                                data,
                                r.get("if_true").unwrap_or(&Value::Null),
                            )?;
                            let then =
                                Self::from_json(data, r.get("then").unwrap_or(&Value::Null))?;
                            rules.push((pred, then));
                        }
                    }
                    Ok(BlockStateProvider::RuleBased { fallback, rules })
                }
                "weighted_state_provider" | "weighted" => {
                    let mut entries = Vec::new();
                    for (w, val) in weighted_entries(v) {
                        entries.push((w, Self::from_json(data, val)?));
                    }
                    Ok(BlockStateProvider::Weighted { entries })
                }
                other => Err(WorldError::Unsupported(format!(
                    "BlockStateProvider {other}"
                ))),
            };
        }
        Err(WorldError::Data(format!(
            "invalid block state provider: {v}"
        )))
    }

    /// `BlockStateProvider.getState` (falls back to the block at pos).
    pub fn get_state(
        &self,
        level: &dyn LevelView,
        random: &mut WorldgenRandom,
        x: i32,
        y: i32,
        z: i32,
    ) -> u32 {
        match self.get_optional_state(level, random, x, y, z) {
            Some(s) => s,
            None => level.get_block(x, y, z),
        }
    }

    /// `BlockStateProvider.getOptionalState`.
    pub fn get_optional_state(
        &self,
        level: &dyn LevelView,
        random: &mut WorldgenRandom,
        x: i32,
        y: i32,
        z: i32,
    ) -> Option<u32> {
        let data = level.data();
        match self {
            BlockStateProvider::Simple(s) => Some(*s),
            BlockStateProvider::CopyProperties { source } => {
                let base = source.get_state(level, random, x, y, z);
                let target = level.get_block(x, y, z);
                Some(copy_properties(data, base, target))
            }
            BlockStateProvider::Noise {
                noise,
                scale,
                states,
            } => {
                let nv = noise.noise.get(
                    x as f64 * *scale as f64,
                    y as f64 * *scale as f64,
                    z as f64 * *scale as f64,
                );
                Some(random_state(states, nv))
            }
            BlockStateProvider::DualNoise {
                variety_min,
                variety_max,
                slow_noise,
                slow_scale,
                noise,
                scale,
                states,
            } => {
                let variety_noise = slow_noise.noise.get(
                    x as f64 * *slow_scale as f64,
                    y as f64 * *slow_scale as f64,
                    z as f64 * *slow_scale as f64,
                );
                let local_variety = clamped_map(
                    variety_noise as f64,
                    -1.0,
                    1.0,
                    *variety_min as f64,
                    (*variety_max + 1) as f64,
                ) as i32;
                let mut possible = Vec::with_capacity(local_variety.max(0) as usize);
                for i in 0..local_variety {
                    let ox = x + i * 54545;
                    let oz = z + i * 34234;
                    let sn = slow_noise.noise.get(
                        ox as f64 * *slow_scale as f64,
                        y as f64 * *slow_scale as f64,
                        oz as f64 * *slow_scale as f64,
                    );
                    possible.push(random_state(states, sn));
                }
                let nv = noise.noise.get(
                    x as f64 * *scale as f64,
                    y as f64 * *scale as f64,
                    z as f64 * *scale as f64,
                );
                Some(random_state(&possible, nv))
            }
            BlockStateProvider::NoiseThreshold {
                noise,
                scale,
                threshold,
                high_chance,
                default_state,
                low_states,
                high_states,
            } => {
                let local = noise.noise.get(
                    x as f64 * *scale as f64,
                    y as f64 * *scale as f64,
                    z as f64 * *scale as f64,
                );
                if local < *threshold {
                    let idx = random.next_int_bound(low_states.len() as i32) as usize;
                    Some(low_states[idx])
                } else if random.next_float() < *high_chance {
                    let idx = random.next_int_bound(high_states.len() as i32) as usize;
                    Some(high_states[idx])
                } else {
                    Some(*default_state)
                }
            }
            BlockStateProvider::RandomBlock { blocks } => {
                let entries: Vec<String> = match blocks {
                    crate::decoration::predicates::HolderSet::Tag(t) => {
                        data.block_tags.entries(t).to_vec()
                    }
                    crate::decoration::predicates::HolderSet::Values(v) => v.clone(),
                };
                if entries.is_empty() {
                    return None;
                }
                let idx = random.next_int_bound(entries.len() as i32) as usize;
                data.blocks.default_state(&entries[idx])
            }
            BlockStateProvider::RandomizedInt {
                source,
                property,
                values,
            } => {
                let base = source.get_state(level, random, x, y, z);
                let name = data.blocks.name(base);
                let Some((_, allowed)) = data
                    .blocks
                    .block_properties(name)
                    .iter()
                    .find(|(k, _)| k == property)
                else {
                    return Some(base);
                };
                let min = values.min_inclusive();
                let max = values.max_inclusive();
                for i in min..=max {
                    let s = i.to_string();
                    if !allowed.contains(&s) {
                        return Some(base);
                    }
                }
                let v = values.sample(random).to_string();
                Some(data.blocks.with_property(base, property, &v))
            }
            BlockStateProvider::Rotated { state, direction } => {
                let dir = match direction {
                    Some(d) => *d,
                    None => random.next_int_bound(6) as usize,
                };
                let mut s = state.get_state(level, random, x, y, z);
                let name = data.blocks.name(s);
                let props = data.blocks.block_properties(name);
                let has = |k: &str| props.iter().any(|(pk, _)| pk == k);
                let axis = match dir {
                    0 | 1 => "y",
                    2 | 3 => "z",
                    _ => "x",
                };
                if has("axis") {
                    s = data.blocks.with_property(s, "axis", axis);
                }
                let facing = match dir {
                    0 => "down",
                    1 => "up",
                    2 => "north",
                    3 => "south",
                    4 => "west",
                    _ => "east",
                };
                if has("facing") {
                    s = data.blocks.with_property(s, "facing", facing);
                }
                if dir >= 2 && has("horizontal_facing") {
                    s = data.blocks.with_property(s, "horizontal_facing", facing);
                }
                Some(s)
            }
            BlockStateProvider::RuleBased { fallback, rules } => {
                for (pred, then) in rules {
                    if pred.test(level, x, y, z) {
                        if let Some(s) = then.get_optional_state(level, random, x, y, z) {
                            return Some(s);
                        }
                    }
                }
                match fallback {
                    Some(f) => f.get_optional_state(level, random, x, y, z),
                    None => None,
                }
            }
            BlockStateProvider::Weighted { entries } => {
                let total: i32 = entries.iter().map(|(w, _)| *w).sum();
                let mut sel = random.next_int_bound(total.max(1));
                for (w, p) in entries {
                    sel -= *w;
                    if sel < 0 {
                        return p.get_optional_state(level, random, x, y, z);
                    }
                }
                entries
                    .last()
                    .and_then(|(_, p)| p.get_optional_state(level, random, x, y, z))
            }
        }
    }
}

fn clamped_map(value: f64, from_min: f64, from_max: f64, to_min: f64, to_max: f64) -> f64 {
    let t = ((value - from_min) / (from_max - from_min)).clamp(0.0, 1.0);
    to_min + t * (to_max - to_min)
}

fn random_state(states: &[u32], noise_value: f32) -> u32 {
    let placement = ((1.0 + noise_value) / 2.0).clamp(0.0, 0.9999);
    let idx = (placement * states.len() as f32) as usize;
    states[idx.min(states.len().saturating_sub(1))]
}

/// `BlockState.withPropertiesOf(target)`: copy property values supported by the
/// base block from `target`.
pub fn copy_properties(data: &VanillaData, base: u32, target: u32) -> u32 {
    let target_name = data.blocks.name(target);
    let base_name = data.blocks.name(base);
    let target_props = data.blocks.props(target);
    let base_props = data.blocks.block_properties(base_name);
    let mut cur = base;
    for (k, allowed) in base_props {
        if let Some((_, tv)) = target_props.iter().find(|(tk, _)| tk == k) {
            if allowed.contains(tv) {
                cur = data.blocks.with_property(cur, k, tv);
            }
        }
    }
    let _ = target_name;
    cur
}

/// Helper: `weighted_pick` used by `Weighted` list of states? Kept for parity.
pub fn _unused(_: &Value) -> Option<&Value> {
    let _ = weighted_pick;
    None
}
