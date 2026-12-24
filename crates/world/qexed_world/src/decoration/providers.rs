//! `IntProvider`, `FloatProvider`, `VerticalAnchor` and `HeightProvider` ports.

use serde_json::Value;

use crate::error::{WorldError, WorldResult};
use crate::noise::random::WorldgenRandom;

fn j_i64(v: &Value, key: &str, default: i64) -> i64 {
    v.get(key).and_then(Value::as_i64).unwrap_or(default)
}
fn j_f32(v: &Value, key: &str, default: f64) -> f32 {
    v.get(key).and_then(Value::as_f64).unwrap_or(default) as f32
}
fn j_i32(v: &Value, key: &str, default: i32) -> i32 {
    j_i64(v, key, default as i64) as i32
}

/// Returns `(weight, value)` pairs from a `WeightedList` JSON array (`{weight, data}` or `{weight, element}`).
pub fn weighted_entries(v: &Value) -> Vec<(i32, &Value)> {
    let arr = v
        .get("distribution")
        .and_then(Value::as_array)
        .or_else(|| v.get("entries").and_then(Value::as_array))
        .or_else(|| v.as_array());
    let mut out = Vec::new();
    if let Some(arr) = arr {
        for e in arr {
            let w = j_i32(e, "weight", 1);
            if w <= 0 {
                continue;
            }
            let val = e
                .get("data")
                .or_else(|| e.get("value"))
                .or_else(|| e.get("element"))
                .unwrap_or(e);
            out.push((w, val));
        }
    }
    out
}

pub fn weighted_pick<'a>(entries: &[(i32, &'a Value)], r: &mut WorldgenRandom) -> &'a Value {
    let total: i32 = entries.iter().map(|(w, _)| *w).sum();
    let mut sel = r.next_int_bound(total.max(1));
    for (w, val) in entries {
        sel -= *w;
        if sel < 0 {
            return val;
        }
    }
    entries.last().map(|(_, v)| *v).unwrap_or(&Value::Null)
}

#[derive(Debug, Clone)]
pub enum IntProvider {
    Constant(i32),
    Uniform {
        min: i32,
        max: i32,
    },
    BiasedToBottom {
        min: i32,
        max: i32,
    },
    VeryBiasedToBottom {
        min: i32,
        max: i32,
    },
    Clamped {
        source: Box<IntProvider>,
        min: i32,
        max: i32,
    },
    ClampedNormal {
        mean: f32,
        deviation: f32,
        min: i32,
        max: i32,
    },
    Trapezoid {
        min: i32,
        max: i32,
        plateau: i32,
    },
    WeightedList {
        entries: Vec<(i32, IntProvider)>,
        min: i32,
        max: i32,
    },
}

impl IntProvider {
    pub fn from_json(v: &Value) -> WorldResult<Self> {
        if let Some(n) = v.as_i64() {
            return Ok(IntProvider::Constant(n as i32));
        }
        let ty = v
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("minecraft:constant");
        let short = ty.strip_prefix("minecraft:").unwrap_or(ty);
        match short {
            "constant" => Ok(IntProvider::Constant(j_i32(v, "value", 0))),
            "uniform" => Ok(IntProvider::Uniform {
                min: j_i32(v, "min_inclusive", 0),
                max: j_i32(v, "max_inclusive", 0),
            }),
            "biased_to_bottom" => Ok(IntProvider::BiasedToBottom {
                min: j_i32(v, "min_inclusive", 0),
                max: j_i32(v, "max_inclusive", 0),
            }),
            "very_biased_to_bottom" => Ok(IntProvider::VeryBiasedToBottom {
                min: j_i32(v, "min_inclusive", 0),
                max: j_i32(v, "max_inclusive", 0),
            }),
            "clamped" => Ok(IntProvider::Clamped {
                source: Box::new(IntProvider::from_json(
                    v.get("source").unwrap_or(&Value::Null),
                )?),
                min: j_i32(v, "min_inclusive", i32::MIN),
                max: j_i32(v, "max_inclusive", i32::MAX),
            }),
            "clamped_normal" => Ok(IntProvider::ClampedNormal {
                mean: j_f32(v, "mean", 0.0),
                deviation: j_f32(v, "deviation", 1.0),
                min: j_i32(v, "min_inclusive", 0),
                max: j_i32(v, "max_inclusive", 0),
            }),
            "trapezoid" => Ok(IntProvider::Trapezoid {
                min: j_i32(v, "min", 0),
                max: j_i32(v, "max", 0),
                plateau: j_i32(v, "plateau", 0),
            }),
            "weighted_list" => {
                let raw = weighted_entries(v);
                let mut entries = Vec::with_capacity(raw.len());
                let mut min = i32::MAX;
                let mut max = i32::MIN;
                for (w, val) in raw {
                    let p = IntProvider::from_json(val)?;
                    min = min.min(p.min_inclusive());
                    max = max.max(p.max_inclusive());
                    entries.push((w, p));
                }
                if entries.is_empty() {
                    return Ok(IntProvider::Constant(min_or_zero(min)));
                }
                Ok(IntProvider::WeightedList { entries, min, max })
            }
            other => Err(WorldError::Unsupported(format!("IntProvider {other}"))),
        }
    }

    pub fn sample(&self, r: &mut WorldgenRandom) -> i32 {
        match self {
            IntProvider::Constant(c) => *c,
            IntProvider::Uniform { min, max } => r.next_int_between_inclusive(*min, *max),
            IntProvider::BiasedToBottom { min, max } => {
                // `min + random.nextInt(random.nextInt(max - min + 1) + 1)`
                let inner = r.next_int_bound(max - min + 1);
                let outer = r.next_int_bound(inner + 1);
                min + outer
            }
            IntProvider::VeryBiasedToBottom { min, max } => {
                let a = r.next_int_bound(max - min + 1);
                let b = r.next_int_bound(a + 1);
                let c = r.next_int_bound(b + 1);
                min + c
            }
            IntProvider::Clamped { source, min, max } => source.sample(r).clamp(*min, *max),
            IntProvider::ClampedNormal {
                mean,
                deviation,
                min,
                max,
            } => {
                let v = *mean + (r.next_gaussian() as f32) * *deviation;
                v.clamp(*min as f32, *max as f32) as i32
            }
            IntProvider::Trapezoid { min, max, plateau } => {
                if *plateau == 0 && *max == -*min {
                    r.next_int_bound(max + 1) - r.next_int_bound(max + 1)
                } else {
                    let range = max - min;
                    if *plateau == range {
                        r.next_int_between_inclusive(*min, *max)
                    } else {
                        let plateau_start = (range - plateau) / 2;
                        let plateau_end = range - plateau_start;
                        min + r.next_int_between_inclusive(0, plateau_end)
                            + r.next_int_between_inclusive(0, plateau_start)
                    }
                }
            }
            IntProvider::WeightedList { entries, .. } => {
                let total: i32 = entries.iter().map(|(w, _)| *w).sum();
                let mut sel = r.next_int_bound(total.max(1));
                for (w, p) in entries {
                    sel -= *w;
                    if sel < 0 {
                        return p.sample(r);
                    }
                }
                entries.last().map(|(_, p)| p.sample(r)).unwrap_or(0)
            }
        }
    }

    pub fn min_inclusive(&self) -> i32 {
        match self {
            IntProvider::Constant(v) => *v,
            IntProvider::Uniform { min, .. }
            | IntProvider::BiasedToBottom { min, .. }
            | IntProvider::VeryBiasedToBottom { min, .. }
            | IntProvider::Trapezoid { min, .. } => *min,
            IntProvider::Clamped { source, min, .. } => (*min).max(source.min_inclusive()),
            IntProvider::ClampedNormal { min, .. } => *min,
            IntProvider::WeightedList { min, .. } => *min,
        }
    }

    pub fn max_inclusive(&self) -> i32 {
        match self {
            IntProvider::Constant(v) => *v,
            IntProvider::Uniform { max, .. }
            | IntProvider::BiasedToBottom { max, .. }
            | IntProvider::VeryBiasedToBottom { max, .. }
            | IntProvider::Trapezoid { max, .. } => *max,
            IntProvider::Clamped { source, max, .. } => (*max).min(source.max_inclusive()),
            IntProvider::ClampedNormal { max, .. } => *max,
            IntProvider::WeightedList { max, .. } => *max,
        }
    }
}

fn min_or_zero(min: i32) -> i32 {
    if min == i32::MAX { 0 } else { min }
}

#[derive(Debug, Clone)]
pub enum FloatProvider {
    Constant(f32),
    Uniform {
        min: f32,
        max: f32,
    },
    ClampedNormal {
        mean: f32,
        deviation: f32,
        min: f32,
        max: f32,
    },
    Trapezoid {
        min: f32,
        max: f32,
        plateau: f32,
    },
}

impl FloatProvider {
    pub fn from_json(v: &Value) -> WorldResult<Self> {
        if let Some(n) = v.as_f64() {
            return Ok(FloatProvider::Constant(n as f32));
        }
        let ty = v
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("minecraft:constant");
        let short = ty.strip_prefix("minecraft:").unwrap_or(ty);
        match short {
            "constant" => Ok(FloatProvider::Constant(j_f32(v, "value", 0.0))),
            "uniform" => Ok(FloatProvider::Uniform {
                min: j_f32(v, "min_inclusive", 0.0),
                max: j_f32(v, "max_exclusive", 1.0),
            }),
            "clamped_normal" => Ok(FloatProvider::ClampedNormal {
                mean: j_f32(v, "mean", 0.0),
                deviation: j_f32(v, "deviation", 1.0),
                min: j_f32(v, "min", 0.0),
                max: j_f32(v, "max", 1.0),
            }),
            "trapezoid" => Ok(FloatProvider::Trapezoid {
                min: j_f32(v, "min", 0.0),
                max: j_f32(v, "max", 1.0),
                plateau: j_f32(v, "plateau", 0.0),
            }),
            other => Err(WorldError::Unsupported(format!("FloatProvider {other}"))),
        }
    }

    pub fn sample(&self, r: &mut WorldgenRandom) -> f32 {
        match self {
            FloatProvider::Constant(v) => *v,
            FloatProvider::Uniform { min, max } => r.next_float() * (max - min) + min,
            FloatProvider::ClampedNormal {
                mean,
                deviation,
                min,
                max,
            } => {
                let v = *mean + (r.next_gaussian() as f32) * *deviation;
                v.clamp(*min, *max)
            }
            FloatProvider::Trapezoid { min, max, plateau } => {
                let range = max - min;
                let plateau_start = (range - plateau) / 2.0;
                let plateau_end = range - plateau_start;
                min + r.next_float() * plateau_end + r.next_float() * plateau_start
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum VerticalAnchor {
    Absolute(i32),
    AboveBottom(i32),
    BelowTop(i32),
    RelativeToSeaLevel(i32),
}

impl VerticalAnchor {
    pub fn from_json(v: &Value) -> WorldResult<Self> {
        if let Some(n) = v.as_i64() {
            return Ok(VerticalAnchor::Absolute(n as i32));
        }
        if let Some(obj) = v.as_object() {
            // `ExtraCodecs.singleKeyDispatch` form: `{"above_bottom": 10}` or
            // `{"type": "minecraft:above_bottom", "offset": 10}` / `"value"`
            if let Some(ty) = obj.get("type").and_then(Value::as_str) {
                let short = ty.strip_prefix("minecraft:").unwrap_or(ty);
                let off = v
                    .get("offset")
                    .or_else(|| v.get("value"))
                    .and_then(Value::as_i64)
                    .unwrap_or(0) as i32;
                return Self::make(short, off);
            }
            if obj.len() == 1 {
                let (k, val) = obj.iter().next().unwrap();
                let short = k.strip_prefix("minecraft:").unwrap_or(k);
                if let Some(off) = val.as_i64() {
                    return Self::make(short, off as i32);
                }
            }
        }
        Err(WorldError::Data(format!("invalid VerticalAnchor: {v}")))
    }

    fn make(short: &str, off: i32) -> WorldResult<Self> {
        match short {
            "absolute" => Ok(VerticalAnchor::Absolute(off)),
            "above_bottom" => Ok(VerticalAnchor::AboveBottom(off)),
            "below_top" => Ok(VerticalAnchor::BelowTop(off)),
            "relative_to_sea_level" => Ok(VerticalAnchor::RelativeToSeaLevel(off)),
            other => Err(WorldError::Unsupported(format!("VerticalAnchor {other}"))),
        }
    }

    pub fn resolve(&self, min_y: i32, height: i32, sea_level: i32) -> i32 {
        let max_y = min_y + height - 1;
        match self {
            VerticalAnchor::Absolute(v) => *v,
            VerticalAnchor::AboveBottom(v) => min_y + *v,
            VerticalAnchor::BelowTop(v) => max_y - *v,
            VerticalAnchor::RelativeToSeaLevel(v) => sea_level + *v,
        }
    }
}

#[derive(Debug, Clone)]
pub enum HeightProvider {
    Constant(VerticalAnchor),
    Uniform {
        min: VerticalAnchor,
        max: VerticalAnchor,
    },
    BiasedToBottom {
        min: VerticalAnchor,
        max: VerticalAnchor,
        inner: i32,
    },
    VeryBiasedToBottom {
        min: VerticalAnchor,
        max: VerticalAnchor,
        inner: i32,
    },
    Trapezoid {
        min: VerticalAnchor,
        max: VerticalAnchor,
        plateau: i32,
    },
    WeightedList(Vec<(i32, HeightProvider)>),
}

fn va_field(v: &Value, key: &str) -> WorldResult<VerticalAnchor> {
    VerticalAnchor::from_json(v.get(key).unwrap_or(&Value::Null))
}

/// `Mth.nextInt(random, minInclusive, maxInclusive)`: returns min when `min >= max` without drawing.
fn mth_next_int(r: &mut WorldgenRandom, min: i32, max: i32) -> i32 {
    if min >= max {
        min
    } else {
        r.next_int_between_inclusive(min, max)
    }
}

impl HeightProvider {
    pub fn from_json(v: &Value) -> WorldResult<Self> {
        let ty = v
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("minecraft:constant");
        let short = ty.strip_prefix("minecraft:").unwrap_or(ty);
        match short {
            "constant" => Ok(HeightProvider::Constant(va_field(v, "value")?)),
            "uniform" => Ok(HeightProvider::Uniform {
                min: va_field(v, "min_inclusive")?,
                max: va_field(v, "max_inclusive")?,
            }),
            "biased_to_bottom" => Ok(HeightProvider::BiasedToBottom {
                min: va_field(v, "min_inclusive")?,
                max: va_field(v, "max_inclusive")?,
                inner: j_i32(v, "inner", 1),
            }),
            "very_biased_to_bottom" => Ok(HeightProvider::VeryBiasedToBottom {
                min: va_field(v, "min_inclusive")?,
                max: va_field(v, "max_inclusive")?,
                inner: j_i32(v, "inner", 1),
            }),
            "trapezoid" => Ok(HeightProvider::Trapezoid {
                min: va_field(v, "min_inclusive")?,
                max: va_field(v, "max_inclusive")?,
                plateau: j_i32(v, "plateau", 0),
            }),
            "weighted_list" => {
                let mut out = Vec::new();
                for (w, val) in weighted_entries(v) {
                    out.push((w, HeightProvider::from_json(val)?));
                }
                Ok(HeightProvider::WeightedList(out))
            }
            other => Err(WorldError::Unsupported(format!("HeightProvider {other}"))),
        }
    }

    pub fn sample(&self, r: &mut WorldgenRandom, min_y: i32, height: i32, sea_level: i32) -> i32 {
        match self {
            HeightProvider::Constant(va) => va.resolve(min_y, height, sea_level),
            HeightProvider::Uniform { min, max } => {
                let a = min.resolve(min_y, height, sea_level);
                let b = max.resolve(min_y, height, sea_level);
                if a > b {
                    a
                } else {
                    r.next_int_between_inclusive(a, b)
                }
            }
            HeightProvider::BiasedToBottom { min, max, inner } => {
                let a = min.resolve(min_y, height, sea_level);
                let b = max.resolve(min_y, height, sea_level);
                if b - a - inner + 1 <= 0 {
                    a
                } else {
                    let limit = r.next_int_bound(b - a - inner + 1);
                    r.next_int_bound(limit + inner) + a
                }
            }
            HeightProvider::VeryBiasedToBottom { min, max, inner } => {
                let a = min.resolve(min_y, height, sea_level);
                let b = max.resolve(min_y, height, sea_level);
                if b - a - inner + 1 <= 0 {
                    a
                } else {
                    let upper = mth_next_int(r, a + inner, b);
                    let biased = mth_next_int(r, a, upper - 1);
                    mth_next_int(r, a, biased - 1 + inner)
                }
            }
            HeightProvider::Trapezoid { min, max, plateau } => {
                let a = min.resolve(min_y, height, sea_level);
                let b = max.resolve(min_y, height, sea_level);
                if a > b {
                    a
                } else {
                    let range = b - a;
                    if *plateau >= range {
                        r.next_int_between_inclusive(a, b)
                    } else {
                        let ps = (range - plateau) / 2;
                        let pe = range - ps;
                        a + r.next_int_between_inclusive(0, pe)
                            + r.next_int_between_inclusive(0, ps)
                    }
                }
            }
            HeightProvider::WeightedList(entries) => {
                let total: i32 = entries.iter().map(|(w, _)| *w).sum();
                let mut sel = r.next_int_bound(total.max(1));
                for (w, p) in entries {
                    sel -= *w;
                    if sel < 0 {
                        return p.sample(r, min_y, height, sea_level);
                    }
                }
                a_default(entries, r, min_y, height, sea_level)
            }
        }
    }
}

fn a_default(
    entries: &[(i32, HeightProvider)],
    r: &mut WorldgenRandom,
    min_y: i32,
    height: i32,
    sea: i32,
) -> i32 {
    entries
        .last()
        .map(|(_, p)| p.sample(r, min_y, height, sea))
        .unwrap_or_else(|| r.next_int_bound(1))
}

/// Evaluates a `VerticalAnchor` using `VerticalAnchor.Context` from level & generator.
pub fn anchor_in_context(v: &Value, min_y: i32, height: i32, sea_level: i32) -> WorldResult<i32> {
    Ok(VerticalAnchor::from_json(v)?.resolve(min_y, height, sea_level))
}
