//! Density function AST (parsed from vanilla JSON) and cubic spline model.

use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    pub fn choose(self, x: i32, y: i32, z: i32) -> i32 {
        match self {
            Axis::X => x,
            Axis::Y => y,
            Axis::Z => z,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "x" => Some(Axis::X),
            "y" => Some(Axis::Y),
            "z" => Some(Axis::Z),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TilingMode {
    ClampToEdge,
    Repeat,
    MirroredRepeat,
}

impl TilingMode {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "clamp_to_edge" => Some(Self::ClampToEdge),
            "repeat" => Some(Self::Repeat),
            "mirrored_repeat" => Some(Self::MirroredRepeat),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UpscaleMode {
    NearestNeighbor,
    InterpolateLinear,
    InterpolateCosine,
    InterpolateCubic,
    BSplineCubic,
}

impl UpscaleMode {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "nearest_neighbor" => Some(Self::NearestNeighbor),
            "interpolate_linear" => Some(Self::InterpolateLinear),
            "interpolate_cosine" => Some(Self::InterpolateCosine),
            "interpolate_cubic" => Some(Self::InterpolateCubic),
            "b_spline_cubic" => Some(Self::BSplineCubic),
            _ => None,
        }
    }

    pub fn samples_before(self) -> i32 {
        match self {
            Self::InterpolateCubic | Self::BSplineCubic => 1,
            _ => 0,
        }
    }

    pub fn samples_after(self) -> i32 {
        match self {
            Self::InterpolateLinear | Self::InterpolateCosine => 1,
            Self::InterpolateCubic | Self::BSplineCubic => 2,
            Self::NearestNeighbor => 0,
        }
    }

    pub fn exact_value_on_vertex(self) -> bool {
        !matches!(self, Self::BSplineCubic)
    }

    pub fn sample_count(self) -> i32 {
        self.samples_before() + 1 + self.samples_after()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpscaleAxis {
    pub mode: UpscaleMode,
    pub cell_size: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DistanceMetric {
    Euclidean,
    EuclideanSquared,
    Manhattan,
    Chebyshev,
}

impl DistanceMetric {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "euclidean" => Some(Self::Euclidean),
            "euclidean_squared" => Some(Self::EuclideanSquared),
            "manhattan" => Some(Self::Manhattan),
            "chebyshev" => Some(Self::Chebyshev),
            _ => None,
        }
    }

    pub fn compute(self, dx: f32, dy: f32, dz: f32) -> f32 {
        match self {
            DistanceMetric::Euclidean => (dx * dx + dy * dy + dz * dz).sqrt(),
            DistanceMetric::EuclideanSquared => dx * dx + dy * dy + dz * dz,
            DistanceMetric::Manhattan => dx.abs() + dy.abs() + dz.abs(),
            DistanceMetric::Chebyshev => dx.abs().max(dy.abs()).max(dz.abs()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerticalAnchorKind {
    Absolute,
    AboveBottom,
    BelowTop,
    RelativeToSeaLevel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GradientCoord {
    Absolute(i32),
    Anchor {
        kind: VerticalAnchorKind,
        offset: i32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Abs,
    Square,
    Cube,
    Sqrt,
    HalfNegative,
    QuarterNegative,
    Reciprocal,
    Negate,
    Squeeze,
    Log,
    Sign,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Min,
    Max,
}

/// A parsed cubic spline (`net.minecraft.util.CubicSpline`).
#[derive(Debug, Clone)]
pub enum CubicSpline {
    Constant(f32),
    Multipoint {
        coordinate: Arc<Df>,
        points: Vec<SplinePoint>,
    },
}

#[derive(Debug, Clone)]
pub struct SplinePoint {
    pub location: f32,
    pub value: CubicSpline,
    pub derivative: f32,
}

/// Parsed density function node.  Shared subtrees are reference counted.
#[derive(Debug)]
pub enum Df {
    Constant(f32),
    Noise {
        noise: String,
        xz_scale: f64,
        y_scale: f64,
        shift_x: Option<Arc<Df>>,
        shift_y: Option<Arc<Df>>,
        shift_z: Option<Arc<Df>>,
    },
    ShiftA {
        noise: String,
    },
    ShiftB {
        noise: String,
    },
    Shift {
        noise: String,
    },
    BlendAlpha,
    BlendOffset,
    Beardifier,
    EndOuterIslands,
    DistanceToPoint {
        point: [i32; 3],
        metric: DistanceMetric,
    },
    Gradient {
        axis: Axis,
        tiling: TilingMode,
        from_coordinate: GradientCoord,
        to_coordinate: GradientCoord,
        from_value: f32,
        to_value: f32,
    },
    OldBlendedNoise {
        xz_scale: f64,
        y_scale: f64,
        xz_factor: f64,
        y_factor: f64,
        smear_scale_multiplier: f64,
    },
    Unary {
        op: UnaryOp,
        input: Arc<Df>,
    },
    Binary {
        op: BinaryOp,
        left: Arc<Df>,
        right: Arc<Df>,
    },
    Clamp {
        input: Arc<Df>,
        min: f32,
        max: f32,
    },
    Lerp {
        alpha: Arc<Df>,
        first: Arc<Df>,
        second: Arc<Df>,
    },
    RangeChoice {
        input: Arc<Df>,
        min_inclusive: f32,
        max_exclusive: f32,
        when_in_range: Arc<Df>,
        when_out_of_range: Arc<Df>,
    },
    IntervalSelect {
        input: Arc<Df>,
        thresholds: Vec<f32>,
        functions: Vec<Arc<Df>>,
    },
    Spline(Arc<CubicSpline>),
    Cache {
        input: Arc<Df>,
    },
    Upscale {
        input: Arc<Df>,
        x: UpscaleAxis,
        y: UpscaleAxis,
        z: UpscaleAxis,
    },
    Slice {
        axis: Axis,
        coordinate: i32,
        input: Arc<Df>,
    },
    FindTopSurface {
        density: Arc<Df>,
        upper_bound: Arc<Df>,
        lower_bound: i32,
        cell_height: i32,
    },
    BlendDensity {
        input: Arc<Df>,
    },
    Pow {
        base: Arc<Df>,
        exponent: Arc<Df>,
    },
    Round {
        input: Arc<Df>,
        multiple: Arc<Df>,
        kind: RoundKind,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoundKind {
    Floor,
    Ceil,
    Round,
}

impl Df {
    pub fn constant(value: f32) -> Arc<Df> {
        Arc::new(Df::Constant(value))
    }

    pub fn is_zero(&self) -> bool {
        matches!(self, Df::Constant(v) if *v == 0.0)
    }
}
