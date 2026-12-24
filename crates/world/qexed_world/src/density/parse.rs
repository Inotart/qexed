//! Parser: vanilla 26.4.1 density function JSON -> [`Df`] AST.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::Value;

use crate::data::VanillaData;
use crate::density::ast::*;
use crate::error::{WorldError, WorldResult};

/// All density functions of a data pack, parsed once and shared across seeds.
#[derive(Debug, Default)]
pub struct ParsedDensityFunctions {
    entries: HashMap<String, Arc<Df>>,
}

impl ParsedDensityFunctions {
    pub fn load(data: &VanillaData) -> WorldResult<Self> {
        let mut parser = Parser {
            data,
            entries: HashMap::new(),
            in_progress: Vec::new(),
        };
        let ids: Vec<String> = data
            .ids("density_function")
            .into_iter()
            .map(str::to_string)
            .collect();
        for id in ids {
            parser.parse_registry(&id)?;
        }
        Ok(Self {
            entries: parser.entries,
        })
    }

    pub fn get(&self, id: &str) -> Option<&Arc<Df>> {
        self.entries.get(id)
    }

    /// Parse an inline density function value (e.g. from `noise_settings/*.json`'s
    /// `noise_router`), reusing the already-parsed registry entries for references.
    pub fn parse_value(&self, data: &VanillaData, value: &Value) -> WorldResult<Arc<Df>> {
        let mut parser = Parser {
            data,
            entries: self.entries.clone(),
            in_progress: Vec::new(),
        };
        parser.parse(value)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

struct Parser<'a> {
    data: &'a VanillaData,
    entries: HashMap<String, Arc<Df>>,
    in_progress: Vec<String>,
}

impl Parser<'_> {
    fn parse_registry(&mut self, id: &str) -> WorldResult<Arc<Df>> {
        if let Some(df) = self.entries.get(id) {
            return Ok(df.clone());
        }
        if self.in_progress.iter().any(|x| x == id) {
            return Err(WorldError::Data(format!(
                "cyclic density function reference: {} -> {id}",
                self.in_progress.join(" -> ")
            )));
        }
        let value = self
            .data
            .require_raw("density_function", id)
            .map_err(|_| WorldError::UnknownEntry {
                kind: "density_function".into(),
                id: id.into(),
            })?
            .clone();
        self.in_progress.push(id.to_string());
        let df = self.parse(&value)?;
        self.in_progress.pop();
        self.entries.insert(id.to_string(), df.clone());
        Ok(df)
    }

    fn parse(&mut self, value: &Value) -> WorldResult<Arc<Df>> {
        match value {
            Value::Number(n) => {
                let v = n.as_f64().unwrap_or(0.0) as f32;
                Ok(Arc::new(Df::Constant(v)))
            }
            Value::String(s) => self.parse_registry(s),
            Value::Object(obj) => {
                let ty = obj.get("type").and_then(Value::as_str).ok_or_else(|| {
                    WorldError::Data(format!("density function without type: {value}"))
                })?;
                let ty = ty.strip_prefix("minecraft:").unwrap_or(ty);
                let df = match ty {
                    "constant" => Df::Constant(req_f32(obj, "value")?),
                    "noise" => {
                        let noise = req_str(obj, "noise")?;
                        let xz_scale = req_f64(obj, "xz_scale")?;
                        let y_scale = req_f64(obj, "y_scale")?;
                        let shift_x = opt_df(self, obj, "shift_x")?;
                        let shift_y = opt_df(self, obj, "shift_y")?;
                        let shift_z = opt_df(self, obj, "shift_z")?;
                        Df::Noise {
                            noise,
                            xz_scale,
                            y_scale,
                            shift_x,
                            shift_y,
                            shift_z,
                        }
                    }
                    "shift_a" => Df::ShiftA {
                        noise: req_str(obj, "noise")?,
                    },
                    "shift_b" => Df::ShiftB {
                        noise: req_str(obj, "noise")?,
                    },
                    "shift" => Df::Shift {
                        noise: req_str(obj, "noise")?,
                    },
                    "blend_alpha" => Df::BlendAlpha,
                    "blend_offset" => Df::BlendOffset,
                    "beardifier" => Df::Beardifier,
                    "end_outer_islands" => Df::EndOuterIslands,
                    "distance_to_point" => {
                        let point =
                            obj.get("point").and_then(Value::as_array).ok_or_else(|| {
                                WorldError::Data("distance_to_point: missing point".into())
                            })?;
                        if point.len() != 3 {
                            return Err(WorldError::Data(
                                "distance_to_point: point must have 3 elements".into(),
                            ));
                        }
                        let p = [
                            point[0].as_i64().unwrap_or(0) as i32,
                            point[1].as_i64().unwrap_or(0) as i32,
                            point[2].as_i64().unwrap_or(0) as i32,
                        ];
                        let metric = DistanceMetric::parse(req_str(obj, "metric")?.as_str())
                            .ok_or_else(|| {
                                WorldError::Data("distance_to_point: bad metric".into())
                            })?;
                        Df::DistanceToPoint { point: p, metric }
                    }
                    "gradient" => {
                        let axis = Axis::parse(req_str(obj, "axis")?.as_str())
                            .ok_or_else(|| WorldError::Data("gradient: bad axis".into()))?;
                        let tiling = match obj.get("tiling").and_then(Value::as_str) {
                            Some(s) => TilingMode::parse(s)
                                .ok_or_else(|| WorldError::Data("gradient: bad tiling".into()))?,
                            None => TilingMode::ClampToEdge,
                        };
                        let from_coordinate = parse_gradient_coord(obj.get("from_coordinate"))?;
                        let to_coordinate = parse_gradient_coord(obj.get("to_coordinate"))?;
                        Df::Gradient {
                            axis,
                            tiling,
                            from_coordinate,
                            to_coordinate,
                            from_value: req_f32(obj, "from_value")?,
                            to_value: req_f32(obj, "to_value")?,
                        }
                    }
                    "old_blended_noise" => Df::OldBlendedNoise {
                        xz_scale: req_f64(obj, "xz_scale")?,
                        y_scale: req_f64(obj, "y_scale")?,
                        xz_factor: req_f64(obj, "xz_factor")?,
                        y_factor: req_f64(obj, "y_factor")?,
                        smear_scale_multiplier: req_f64(obj, "smear_scale_multiplier")?,
                    },
                    "abs" => unary(self, obj, UnaryOp::Abs)?,
                    "square" => unary(self, obj, UnaryOp::Square)?,
                    "cube" => unary(self, obj, UnaryOp::Cube)?,
                    "sqrt" => unary(self, obj, UnaryOp::Sqrt)?,
                    "half_negative" => unary(self, obj, UnaryOp::HalfNegative)?,
                    "quarter_negative" => unary(self, obj, UnaryOp::QuarterNegative)?,
                    "reciprocal" => unary(self, obj, UnaryOp::Reciprocal)?,
                    "negate" => unary(self, obj, UnaryOp::Negate)?,
                    "squeeze" => unary(self, obj, UnaryOp::Squeeze)?,
                    "log" => unary(self, obj, UnaryOp::Log)?,
                    "sign" => unary(self, obj, UnaryOp::Sign)?,
                    "add" => binary(self, obj, BinaryOp::Add)?,
                    "sub" => binary(self, obj, BinaryOp::Sub)?,
                    "mul" => binary(self, obj, BinaryOp::Mul)?,
                    "div" => binary(self, obj, BinaryOp::Div)?,
                    "min" => binary(self, obj, BinaryOp::Min)?,
                    "max" => binary(self, obj, BinaryOp::Max)?,
                    "clamp" => Df::Clamp {
                        input: req_df(self, obj, "input")?,
                        min: req_f32(obj, "min")?,
                        max: req_f32(obj, "max")?,
                    },
                    "lerp" => Df::Lerp {
                        alpha: req_df(self, obj, "alpha")?,
                        first: req_df(self, obj, "first")?,
                        second: req_df(self, obj, "second")?,
                    },
                    "range_choice" => Df::RangeChoice {
                        input: req_df(self, obj, "input")?,
                        min_inclusive: req_f32(obj, "min_inclusive")?,
                        max_exclusive: req_f32(obj, "max_exclusive")?,
                        when_in_range: req_df(self, obj, "when_in_range")?,
                        when_out_of_range: req_df(self, obj, "when_out_of_range")?,
                    },
                    "interval_select" => {
                        let input = req_df(self, obj, "input")?;
                        let thresholds = obj
                            .get("thresholds")
                            .and_then(Value::as_array)
                            .ok_or_else(|| {
                                WorldError::Data("interval_select: missing thresholds".into())
                            })?
                            .iter()
                            .map(|v| v.as_f64().unwrap_or(0.0) as f32)
                            .collect();
                        let functions = obj
                            .get("functions")
                            .and_then(Value::as_array)
                            .ok_or_else(|| {
                                WorldError::Data("interval_select: missing functions".into())
                            })?
                            .iter()
                            .map(|v| self.parse(v))
                            .collect::<WorldResult<Vec<_>>>()?;
                        Df::IntervalSelect {
                            input,
                            thresholds,
                            functions,
                        }
                    }
                    "spline" => {
                        let spline = obj
                            .get("spline")
                            .ok_or_else(|| WorldError::Data("spline: missing spline".into()))?;
                        Df::Spline(Arc::new(self.parse_spline(spline)?))
                    }
                    "cache" => Df::Cache {
                        input: req_df(self, obj, "input")?,
                    },
                    "upscale" => Df::Upscale {
                        input: req_df(self, obj, "input")?,
                        x: parse_upscale_axis(obj.get("x"))?,
                        y: parse_upscale_axis(obj.get("y"))?,
                        z: parse_upscale_axis(obj.get("z"))?,
                    },
                    "slice" => Df::Slice {
                        axis: Axis::parse(req_str(obj, "axis")?.as_str())
                            .ok_or_else(|| WorldError::Data("slice: bad axis".into()))?,
                        coordinate: req_i32(obj, "coordinate")?,
                        input: req_df(self, obj, "input")?,
                    },
                    "find_top_surface" => Df::FindTopSurface {
                        density: req_df(self, obj, "density")?,
                        upper_bound: req_df(self, obj, "upper_bound")?,
                        lower_bound: req_i32(obj, "lower_bound")?,
                        cell_height: req_i32(obj, "cell_height")?,
                    },
                    "blend_density" => Df::BlendDensity {
                        input: req_df(self, obj, "input")?,
                    },
                    "pow" => Df::Pow {
                        base: req_df(self, obj, "base")?,
                        exponent: req_df(self, obj, "exponent")?,
                    },
                    "floor" | "ceil" | "round" => Df::Round {
                        input: req_df(self, obj, "input")?,
                        multiple: match obj.get("multiple") {
                            Some(v) => self.parse(v)?,
                            None => Df::constant(1.0),
                        },
                        kind: match ty {
                            "floor" => RoundKind::Floor,
                            "ceil" => RoundKind::Ceil,
                            _ => RoundKind::Round,
                        },
                    },
                    other => {
                        return Err(WorldError::Unsupported(format!(
                            "density function type `{other}`"
                        )));
                    }
                };
                Ok(Arc::new(df))
            }
            _ => Err(WorldError::Data(format!(
                "invalid density function JSON: {value}"
            ))),
        }
    }

    fn parse_spline(&mut self, value: &Value) -> WorldResult<CubicSpline> {
        match value {
            Value::Number(n) => Ok(CubicSpline::Constant(n.as_f64().unwrap_or(0.0) as f32)),
            Value::Object(obj) => {
                let coordinate = self.parse(
                    obj.get("coordinate")
                        .ok_or_else(|| WorldError::Data("spline: missing coordinate".into()))?,
                )?;
                let points = obj
                    .get("points")
                    .and_then(Value::as_array)
                    .ok_or_else(|| WorldError::Data("spline: missing points".into()))?;
                let mut out = Vec::with_capacity(points.len());
                for p in points {
                    let location =
                        p.get("location").and_then(Value::as_f64).ok_or_else(|| {
                            WorldError::Data("spline point: missing location".into())
                        })? as f32;
                    let derivative =
                        p.get("derivative").and_then(Value::as_f64).unwrap_or(0.0) as f32;
                    let v = p
                        .get("value")
                        .ok_or_else(|| WorldError::Data("spline point: missing value".into()))?;
                    out.push(SplinePoint {
                        location,
                        value: self.parse_spline(v)?,
                        derivative,
                    });
                }
                Ok(CubicSpline::Multipoint {
                    coordinate,
                    points: out,
                })
            }
            _ => Err(WorldError::Data("invalid spline JSON".into())),
        }
    }
}

fn req_str(obj: &serde_json::Map<String, Value>, key: &str) -> WorldResult<String> {
    obj.get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| WorldError::Data(format!("missing string field `{key}`")))
}

fn req_f64(obj: &serde_json::Map<String, Value>, key: &str) -> WorldResult<f64> {
    obj.get(key)
        .and_then(Value::as_f64)
        .ok_or_else(|| WorldError::Data(format!("missing number field `{key}`")))
}

fn req_f32(obj: &serde_json::Map<String, Value>, key: &str) -> WorldResult<f32> {
    Ok(req_f64(obj, key)? as f32)
}

fn req_i32(obj: &serde_json::Map<String, Value>, key: &str) -> WorldResult<i32> {
    obj.get(key)
        .and_then(Value::as_i64)
        .map(|v| v as i32)
        .ok_or_else(|| WorldError::Data(format!("missing integer field `{key}`")))
}

fn req_df(
    parser: &mut Parser<'_>,
    obj: &serde_json::Map<String, Value>,
    key: &str,
) -> WorldResult<Arc<Df>> {
    let v = obj
        .get(key)
        .ok_or_else(|| WorldError::Data(format!("missing density function field `{key}`")))?;
    parser.parse(v)
}

fn opt_df(
    parser: &mut Parser<'_>,
    obj: &serde_json::Map<String, Value>,
    key: &str,
) -> WorldResult<Option<Arc<Df>>> {
    match obj.get(key) {
        Some(v) => Ok(Some(parser.parse(v)?)),
        None => Ok(None),
    }
}

fn unary(
    parser: &mut Parser<'_>,
    obj: &serde_json::Map<String, Value>,
    op: UnaryOp,
) -> WorldResult<Df> {
    Ok(Df::Unary {
        op,
        input: req_df(parser, obj, "input")?,
    })
}

fn binary(
    parser: &mut Parser<'_>,
    obj: &serde_json::Map<String, Value>,
    op: BinaryOp,
) -> WorldResult<Df> {
    Ok(Df::Binary {
        op,
        left: req_df(parser, obj, "left")?,
        right: req_df(parser, obj, "right")?,
    })
}

pub fn parse_gradient_coord(value: Option<&Value>) -> WorldResult<GradientCoord> {
    let v = value.ok_or_else(|| WorldError::Data("gradient: missing coordinate".into()))?;
    match v {
        Value::Number(n) => Ok(GradientCoord::Absolute(n.as_i64().unwrap_or(0) as i32)),
        Value::Object(obj) => {
            if obj.len() != 1 {
                return Err(WorldError::Data(format!("bad vertical anchor: {v}")));
            }
            let (key, val) = obj.iter().next().unwrap();
            let offset = val.as_i64().unwrap_or(0) as i32;
            let kind = match key.as_str() {
                "absolute" => VerticalAnchorKind::Absolute,
                "above_bottom" => VerticalAnchorKind::AboveBottom,
                "below_top" => VerticalAnchorKind::BelowTop,
                "relative_to_sea_level" => VerticalAnchorKind::RelativeToSeaLevel,
                other => {
                    return Err(WorldError::Data(format!(
                        "bad vertical anchor type `{other}`"
                    )));
                }
            };
            Ok(GradientCoord::Anchor { kind, offset })
        }
        _ => Err(WorldError::Data(format!("bad gradient coordinate: {v}"))),
    }
}

fn parse_upscale_axis(value: Option<&Value>) -> WorldResult<UpscaleAxis> {
    let v = value.ok_or_else(|| WorldError::Data("upscale: missing axis".into()))?;
    let mode = v
        .get("mode")
        .and_then(Value::as_str)
        .and_then(UpscaleMode::parse)
        .ok_or_else(|| WorldError::Data("upscale: bad mode".into()))?;
    let cell_size =
        v.get("cell_size")
            .and_then(Value::as_i64)
            .ok_or_else(|| WorldError::Data("upscale: missing cell_size".into()))? as i32;
    Ok(UpscaleAxis { mode, cell_size })
}
