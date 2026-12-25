//! Port of vanilla 26.4.1 legacy carvers (`WorldCarver`, `CaveWorldCarver`,
//! `CanyonWorldCarver`, `CarvingMask`, `WorldgenRandom.setLargeFeatureSeed`,
//! value/height providers and `VerticalAnchor`).
//!
//! These carvers produce the `CarvingMask` consumed by `ChunkTerrainBuilder.fillColumn`.
//! Unlike the density-function caves, they are computed from `biome.carvers` using a
//! `WorldgenRandom` seeded with `randomState.seed() + carverIndex`.

use serde_json::Value;

use crate::data::VanillaData;
use crate::error::{WorldError, WorldResult};
use crate::noise::random::{LegacyRandomSource, RandomSource};

#[derive(Debug, Clone, Copy)]
pub struct VerticalAnchorContext {
    pub min_y: i32,
    pub height: i32,
    pub sea_level: i32,
}

impl VerticalAnchorContext {
    pub fn max_y(&self) -> i32 {
        self.min_y + self.height - 1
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
    pub fn resolve_y(&self, ctx: &VerticalAnchorContext) -> i32 {
        match *self {
            VerticalAnchor::Absolute(v) => v,
            VerticalAnchor::AboveBottom(v) => ctx.min_y + v,
            VerticalAnchor::BelowTop(v) => ctx.max_y() - v,
            VerticalAnchor::RelativeToSeaLevel(v) => ctx.sea_level + v,
        }
    }

    pub fn from_json(v: &Value) -> Option<Self> {
        if let Some(n) = v.as_i64() {
            return Some(VerticalAnchor::Absolute(n as i32));
        }
        let obj = v.as_object()?;
        let (key, val) = obj.iter().next()?;
        let off = val.as_i64()? as i32;
        match key.as_str() {
            "absolute" => Some(VerticalAnchor::Absolute(off)),
            "above_bottom" => Some(VerticalAnchor::AboveBottom(off)),
            "below_top" => Some(VerticalAnchor::BelowTop(off)),
            "relative_to_sea_level" => Some(VerticalAnchor::RelativeToSeaLevel(off)),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum FloatProvider {
    Constant(f32),
    Uniform { min: f32, max: f32 },
    Trapezoid { min: f32, max: f32, plateau: f32 },
}

impl FloatProvider {
    pub fn sample(&self, r: &mut RandomSource) -> f32 {
        match *self {
            FloatProvider::Constant(v) => v,
            FloatProvider::Uniform { min, max } => min + (max - min) * r.next_float(),
            FloatProvider::Trapezoid { min, max, plateau } => {
                let range = max - min;
                let plateau_width = (range - plateau) / 2.0;
                let tail_width = range - plateau_width;
                min + r.next_float() * tail_width + r.next_float() * plateau_width
            }
        }
    }

    pub fn from_json(v: &Value) -> Option<Self> {
        if let Some(n) = v.as_f64() {
            return Some(FloatProvider::Constant(n as f32));
        }
        let obj = v.as_object()?;
        match obj.get("type")?.as_str()? {
            "minecraft:uniform" | "uniform" => {
                let min = float_field(obj, "min_inclusive", "min")?;
                let max = float_field(obj, "max_exclusive", "max")
                    .or_else(|| float_field(obj, "max_inclusive", "max"))?;
                Some(FloatProvider::Uniform { min, max })
            }
            "minecraft:trapezoid" | "trapezoid" => Some(FloatProvider::Trapezoid {
                min: float_field(obj, "min", "min")?,
                max: float_field(obj, "max", "max")?,
                plateau: float_field(obj, "plateau", "plateau")?,
            }),
            _ => None,
        }
    }
}

fn float_field(obj: &serde_json::Map<String, Value>, a: &str, b: &str) -> Option<f32> {
    obj.get(a)
        .or_else(|| obj.get(b))
        .and_then(|v| v.as_f64())
        .map(|v| v as f32)
}

#[derive(Debug, Clone, Copy)]
pub enum IntProvider {
    Constant(i32),
    Uniform { min: i32, max: i32 },
    VeryBiasedToBottom { min: i32, max: i32 },
}

impl IntProvider {
    pub fn sample(&self, r: &mut RandomSource) -> i32 {
        match *self {
            IntProvider::Constant(v) => v,
            IntProvider::Uniform { min, max } => r.next_int_between_inclusive(min, max),
            IntProvider::VeryBiasedToBottom { min, max } => {
                let bound = max - min + 1;
                let a = r.next_int_bound(bound);
                let b = r.next_int_bound(a + 1);
                let c = r.next_int_bound(b + 1);
                min + c
            }
        }
    }

    pub fn from_json(v: &Value) -> Option<Self> {
        if let Some(n) = v.as_i64() {
            return Some(IntProvider::Constant(n as i32));
        }
        let obj = v.as_object()?;
        let min = int_field(obj, "min_inclusive", "min")?;
        let max = int_field(obj, "max_inclusive", "max")?;
        match obj.get("type")?.as_str()? {
            "minecraft:uniform" | "uniform" => Some(IntProvider::Uniform { min, max }),
            "minecraft:very_biased_to_bottom" | "very_biased_to_bottom" => {
                Some(IntProvider::VeryBiasedToBottom { min, max })
            }
            _ => None,
        }
    }
}

fn int_field(obj: &serde_json::Map<String, Value>, a: &str, b: &str) -> Option<i32> {
    obj.get(a)
        .or_else(|| obj.get(b))
        .and_then(|v| v.as_i64())
        .map(|v| v as i32)
}

#[derive(Debug, Clone, Copy)]
pub enum HeightProvider {
    Constant(VerticalAnchor),
    Uniform {
        min: VerticalAnchor,
        max: VerticalAnchor,
    },
}

impl HeightProvider {
    pub fn sample(&self, r: &mut RandomSource, ctx: &VerticalAnchorContext) -> i32 {
        match *self {
            HeightProvider::Constant(a) => a.resolve_y(ctx),
            HeightProvider::Uniform { min, max } => {
                let lo = min.resolve_y(ctx);
                let hi = max.resolve_y(ctx);
                if lo > hi {
                    lo
                } else {
                    r.next_int_between_inclusive(lo, hi)
                }
            }
        }
    }

    pub fn from_json(v: &Value) -> Option<Self> {
        if let Some(a) = VerticalAnchor::from_json(v) {
            return Some(HeightProvider::Constant(a));
        }
        let obj = v.as_object()?;
        match obj.get("type")?.as_str()? {
            "minecraft:uniform" | "uniform" => Some(HeightProvider::Uniform {
                min: VerticalAnchor::from_json(obj.get("min_inclusive")?)?,
                max: VerticalAnchor::from_json(obj.get("max_inclusive")?)?,
            }),
            "minecraft:constant" | "constant" => Some(HeightProvider::Constant(
                VerticalAnchor::from_json(obj.get("value")?)?,
            )),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CaveCarver {
    pub probability: f32,
    pub y: HeightProvider,
    pub count: IntProvider,
    pub thickness: FloatProvider,
    pub weird_thickness_bias: bool,
    pub room_vertical_radius_multiplier: FloatProvider,
    pub horizontal_radius_multiplier: FloatProvider,
    pub vertical_radius_multiplier: FloatProvider,
    pub start_vertical_radius_multiplier: FloatProvider,
    pub floor_level: FloatProvider,
}

#[derive(Debug, Clone)]
pub struct CanyonShape {
    pub distance_factor: FloatProvider,
    pub thickness: FloatProvider,
    pub width_smoothness: i32,
    pub horizontal_radius_factor: FloatProvider,
    pub vertical_radius_default_factor: f32,
    pub vertical_radius_center_factor: f32,
    pub y_scale: FloatProvider,
}

#[derive(Debug, Clone)]
pub struct CanyonCarver {
    pub probability: f32,
    pub y: HeightProvider,
    pub vertical_rotation: FloatProvider,
    pub shape: CanyonShape,
}

#[derive(Debug, Clone)]
pub enum CarverConfig {
    Cave(CaveCarver),
    Canyon(CanyonCarver),
}

impl CarverConfig {
    pub fn load(data: &VanillaData, id: &str) -> WorldResult<Option<Self>> {
        let full = if id.contains(':') {
            id.to_string()
        } else {
            format!("minecraft:{id}")
        };
        let Some(v) = data.raw("carver", &full).or_else(|| data.raw("carver", id)) else {
            return Ok(None);
        };
        let c = Self::from_json(v)
            .ok_or_else(|| WorldError::Data(format!("unsupported carver config `{id}`")))?;
        Ok(Some(c))
    }

    pub fn from_json(v: &Value) -> Option<Self> {
        let ty = v.get("type")?.as_str()?;
        let prob = float_field(v.as_object()?, "probability", "probability")?;
        let y = HeightProvider::from_json(v.get("y")?)?;
        match ty {
            "minecraft:cave" | "cave" => {
                let o = v.as_object()?;
                Some(CarverConfig::Cave(CaveCarver {
                    probability: prob,
                    y,
                    count: IntProvider::from_json(o.get("count")?)?,
                    thickness: FloatProvider::from_json(o.get("thickness")?)?,
                    weird_thickness_bias: o
                        .get("weird_thickness_bias")
                        .and_then(|x| x.as_bool())
                        .unwrap_or(false),
                    room_vertical_radius_multiplier: FloatProvider::from_json(
                        o.get("room_vertical_radius_multiplier")?,
                    )?,
                    horizontal_radius_multiplier: FloatProvider::from_json(
                        o.get("horizontal_radius_multiplier")?,
                    )?,
                    vertical_radius_multiplier: FloatProvider::from_json(
                        o.get("vertical_radius_multiplier")?,
                    )?,
                    start_vertical_radius_multiplier: o
                        .get("start_vertical_radius_multiplier")
                        .and_then(FloatProvider::from_json)
                        .unwrap_or(FloatProvider::Constant(1.0)),
                    floor_level: FloatProvider::from_json(o.get("floor_level")?)?,
                }))
            }
            "minecraft:canyon" | "canyon" => {
                let o = v.as_object()?;
                let shape = o.get("shape")?.as_object()?;
                Some(CarverConfig::Canyon(CanyonCarver {
                    probability: prob,
                    y,
                    vertical_rotation: FloatProvider::from_json(o.get("vertical_rotation")?)?,
                    shape: CanyonShape {
                        distance_factor: FloatProvider::from_json(shape.get("distance_factor")?)?,
                        thickness: FloatProvider::from_json(shape.get("thickness")?)?,
                        width_smoothness: shape.get("width_smoothness")?.as_i64()? as i32,
                        horizontal_radius_factor: FloatProvider::from_json(
                            shape.get("horizontal_radius_factor")?,
                        )?,
                        vertical_radius_default_factor: float_field(
                            shape,
                            "vertical_radius_default_factor",
                            "vertical_radius_default_factor",
                        )?,
                        vertical_radius_center_factor: float_field(
                            shape,
                            "vertical_radius_center_factor",
                            "vertical_radius_center_factor",
                        )?,
                        y_scale: FloatProvider::from_json(shape.get("y_scale")?)?,
                    },
                }))
            }
            _ => None,
        }
    }

    pub fn is_start_chunk(&self, r: &mut RandomSource) -> bool {
        let p = match self {
            CarverConfig::Cave(c) => c.probability,
            CarverConfig::Canyon(c) => c.probability,
        };
        r.next_float() <= p
    }

    pub fn carve(
        &self,
        ctx: &VerticalAnchorContext,
        r: &mut RandomSource,
        chunk_x: i32,
        chunk_z: i32,
        source_x: i32,
        source_z: i32,
        mask: &mut CarvingMask,
    ) {
        match self {
            CarverConfig::Cave(c) => c.carve(ctx, r, chunk_x, chunk_z, source_x, source_z, mask),
            CarverConfig::Canyon(c) => c.carve(ctx, r, chunk_x, chunk_z, source_x, source_z, mask),
        }
    }
}

/// Bitmask of carved blocks in a chunk; `256 * height` bits, indexed
/// `(z + (x << 4)) * height + (y - min_y)`.
pub struct CarvingMask {
    min_y: i32,
    max_y: i32,
    height: i32,
    mask: Vec<bool>,
}

impl CarvingMask {
    pub fn new(min_y: i32, max_y: i32) -> Self {
        let height = max_y - min_y + 1;
        Self {
            min_y,
            max_y,
            height,
            mask: vec![false; (256 * height) as usize],
        }
    }

    #[inline]
    pub fn min_y(&self) -> i32 {
        self.min_y
    }

    #[inline]
    pub fn max_y(&self) -> i32 {
        self.max_y
    }

    #[inline]
    pub fn carve(&mut self, x: usize, y: i32, z: usize) {
        let idx = (y - self.min_y) as usize + (z + (x << 4)) * self.height as usize;
        if idx < self.mask.len() {
            self.mask[idx] = true;
        }
    }

    #[inline]
    pub fn is_carved(&self, x: usize, y: i32, z: usize) -> bool {
        let iy = y - self.min_y;
        if iy < 0 || iy >= self.height {
            return false;
        }
        let idx = iy as usize + (z + (x << 4)) * self.height as usize;
        self.mask.get(idx).copied().unwrap_or(false)
    }

    /// Precomputed per-column base index for repeated `is_carved_at` probes.
    #[inline]
    pub fn column_base(&self, x: usize, z: usize) -> usize {
        (z + (x << 4)) * self.height as usize
    }

    #[inline]
    pub fn is_carved_at(&self, base: usize, y: i32) -> bool {
        let iy = y - self.min_y;
        if iy < 0 || iy >= self.height {
            return false;
        }
        self.mask.get(base + iy as usize).copied().unwrap_or(false)
    }

    pub fn is_empty(&self) -> bool {
        !self.mask.iter().any(|b| *b)
    }
}

/// Exact port of `Mth.SIN` (65536-entry lookup table) and `Mth.sin(double)` / `Mth.cos(double)`.
const MTH_SIN_SCALE: f64 = 10430.378350470453;
static MTH_SIN_TABLE: std::sync::LazyLock<Vec<f32>> = std::sync::LazyLock::new(|| {
    let mut t = vec![0.0f32; 65536];
    for i in 0..65536 {
        t[i] = (i as f64 / MTH_SIN_SCALE).sin() as f32;
    }
    t[0] = 0.0;
    t[16384] = 1.0;
    t[32768] = 0.0;
    t[49152] = -1.0;
    t
});

#[inline]
fn mth_sin(v: f64) -> f32 {
    let idx = ((v.abs() * MTH_SIN_SCALE + 0.5) as i64) & 65535;
    let s = MTH_SIN_TABLE[idx as usize];
    if v < 0.0 { -s } else { s }
}

#[inline]
fn mth_cos(v: f64) -> f32 {
    let idx = ((v.abs() * MTH_SIN_SCALE + 16384.0 + 0.5) as i64) & 65535;
    MTH_SIN_TABLE[idx as usize]
}

#[inline]
fn sin_f(v: f32) -> f32 {
    mth_sin(v as f64)
}

#[inline]
fn cos_f(v: f32) -> f32 {
    mth_cos(v as f64)
}

/// `WorldCarver.carveEllipsoid`.
#[allow(clippy::too_many_arguments)]
fn carve_ellipsoid(
    chunk_x: i32,
    chunk_z: i32,
    x: f64,
    y: f64,
    z: f64,
    horizontal_radius: f64,
    vertical_radius: f64,
    mask: &mut CarvingMask,
    skip: &dyn Fn(f64, f64, f64, i32) -> bool,
) {
    let center_x = (chunk_x << 4) + 8;
    let center_z = (chunk_z << 4) + 8;
    let max_delta = 16.0 + horizontal_radius * 2.0;
    if (x - center_x as f64).abs() > max_delta || (z - center_z as f64).abs() > max_delta {
        return;
    }
    let chunk_min_x = chunk_x << 4;
    let chunk_min_z = chunk_z << 4;
    let min_x = ((x - horizontal_radius).floor() as i32 - chunk_min_x - 1).max(0);
    let max_x = ((x + horizontal_radius).floor() as i32 - chunk_min_x).min(15);
    let min_y = ((y - vertical_radius).floor() as i32 - 1).max(mask.min_y());
    let max_y = ((y + vertical_radius).floor() as i32 + 1).min(mask.max_y());
    let min_z = ((z - horizontal_radius).floor() as i32 - chunk_min_z - 1).max(0);
    let max_z = ((z + horizontal_radius).floor() as i32 - chunk_min_z).min(15);
    if min_x > max_x || min_z > max_z || min_y > max_y {
        return;
    }
    for xi in min_x..=max_x {
        let world_x = chunk_min_x + xi;
        let xd = (world_x as f64 + 0.5 - x) / horizontal_radius;
        for zi in min_z..=max_z {
            let world_z = chunk_min_z + zi;
            let zd = (world_z as f64 + 0.5 - z) / horizontal_radius;
            if xd * xd + zd * zd >= 1.0 {
                continue;
            }
            for world_y in (min_y + 1..=max_y).rev() {
                let yd = (world_y as f64 - 0.5 - y) / vertical_radius;
                if !skip(xd, yd, zd, world_y) {
                    mask.carve(xi as usize, world_y, zi as usize);
                }
            }
        }
    }
}

#[inline]
fn can_reach(
    chunk_x: i32,
    chunk_z: i32,
    x: f64,
    z: f64,
    current_step: i32,
    total_steps: i32,
    thickness: f32,
) -> bool {
    let x_mid = (chunk_x << 4) + 8;
    let z_mid = (chunk_z << 4) + 8;
    let xd = x - x_mid as f64;
    let zd = z - z_mid as f64;
    let remaining = (total_steps - current_step) as f64;
    let rr = thickness as f64 + 2.0 + 16.0;
    xd * xd + zd * zd - remaining * remaining <= rr * rr
}

impl CaveCarver {
    #[allow(clippy::too_many_arguments)]
    fn carve(
        &self,
        ctx: &VerticalAnchorContext,
        r: &mut RandomSource,
        chunk_x: i32,
        chunk_z: i32,
        source_x: i32,
        source_z: i32,
        mask: &mut CarvingMask,
    ) {
        let max_distance = (4 * 2 - 1) << 4; // SectionPos.sectionToBlockCoord(getRange()*2-1) = 112
        let cave_count = self.count.sample(r);
        for _ in 0..cave_count {
            let x = ((source_x << 4) + r.next_int_bound(16)) as f64;
            let y = self.y.sample(r, ctx) as f64;
            let z = ((source_z << 4) + r.next_int_bound(16)) as f64;
            let horizontal_radius_multiplier = self.horizontal_radius_multiplier.sample(r) as f64;
            let vertical_radius_multiplier = self.vertical_radius_multiplier.sample(r) as f64;
            let start_vertical_radius_multiplier =
                self.start_vertical_radius_multiplier.sample(r) as f64;
            let floor_level = self.floor_level.sample(r) as f64;
            let skip = |xd: f64, yd: f64, zd: f64, _: i32| -> bool {
                yd <= floor_level || xd * xd + yd * yd + zd * zd >= 1.0
            };
            let mut tunnels = 1;
            if r.next_int_bound(4) == 0 {
                let y_scale = self.room_vertical_radius_multiplier.sample(r) as f64;
                let thickness = 1.0 + r.next_float() * 6.0;
                let horizontal_radius =
                    1.5 + sin_f(std::f32::consts::FRAC_PI_2) as f64 * thickness as f64;
                let vertical_radius = horizontal_radius * y_scale;
                carve_ellipsoid(
                    chunk_x,
                    chunk_z,
                    x + 1.0,
                    y,
                    z,
                    horizontal_radius,
                    vertical_radius,
                    mask,
                    &skip,
                );
                tunnels += r.next_int_bound(4);
            }
            for _ in 0..tunnels {
                let horizontal_rotation = r.next_float() * (std::f32::consts::PI * 2.0);
                let vertical_rotation = (r.next_float() - 0.5) / 4.0;
                let thickness = self.get_thickness(r);
                let distance = max_distance - r.next_int_bound(max_distance / 4);
                self.create_tunnel(
                    chunk_x,
                    chunk_z,
                    r.next_long(),
                    x,
                    y,
                    z,
                    horizontal_radius_multiplier,
                    vertical_radius_multiplier,
                    thickness,
                    horizontal_rotation,
                    vertical_rotation,
                    0,
                    distance,
                    start_vertical_radius_multiplier,
                    mask,
                    &skip,
                );
            }
        }
    }

    fn get_thickness(&self, r: &mut RandomSource) -> f32 {
        let mut thickness = self.thickness.sample(r);
        if self.weird_thickness_bias && r.next_int_bound(10) == 0 {
            thickness *= r.next_float() * r.next_float() * 3.0 + 1.0;
        }
        thickness
    }

    #[allow(clippy::too_many_arguments)]
    fn create_tunnel(
        &self,
        chunk_x: i32,
        chunk_z: i32,
        tunnel_seed: i64,
        mut x: f64,
        mut y: f64,
        mut z: f64,
        horizontal_radius_multiplier: f64,
        vertical_radius_multiplier: f64,
        thickness: f32,
        horizontal_rotation: f32,
        vertical_rotation: f32,
        step: i32,
        dist: i32,
        y_scale: f64,
        mask: &mut CarvingMask,
        skip: &dyn Fn(f64, f64, f64, i32) -> bool,
    ) {
        let mut r = RandomSource::legacy(tunnel_seed);
        let split_point = r.next_int_bound(dist / 2) + dist / 4;
        let steep = r.next_int_bound(6) == 0;
        let mut y_rota = 0.0f32;
        let mut x_rota = 0.0f32;
        let mut h_rot = horizontal_rotation;
        let mut v_rot = vertical_rotation;
        for current_step in step..dist {
            let horizontal_radius = 1.5
                + (sin_f(std::f32::consts::PI * current_step as f32 / dist as f32) * thickness)
                    as f64;
            let vertical_radius = horizontal_radius * y_scale;
            let cos_x = cos_f(v_rot);
            x += (cos_f(h_rot) * cos_x) as f64;
            y += sin_f(v_rot) as f64;
            z += (sin_f(h_rot) * cos_x) as f64;
            v_rot *= if steep { 0.92 } else { 0.7 };
            v_rot += x_rota * 0.1;
            h_rot += y_rota * 0.1;
            x_rota *= 0.9;
            y_rota *= 0.75;
            x_rota += (r.next_float() - r.next_float()) * r.next_float() * 2.0;
            y_rota += (r.next_float() - r.next_float()) * r.next_float() * 4.0;
            if current_step == split_point && thickness > 1.0 {
                let seed1 = r.next_long();
                let nt1 = r.next_float() * 0.5 + 0.5;
                self.create_tunnel(
                    chunk_x,
                    chunk_z,
                    seed1,
                    x,
                    y,
                    z,
                    horizontal_radius_multiplier,
                    vertical_radius_multiplier,
                    nt1,
                    h_rot - std::f32::consts::FRAC_PI_2,
                    v_rot / 3.0,
                    current_step,
                    dist,
                    1.0,
                    mask,
                    skip,
                );
                let seed2 = r.next_long();
                let nt2 = r.next_float() * 0.5 + 0.5;
                self.create_tunnel(
                    chunk_x,
                    chunk_z,
                    seed2,
                    x,
                    y,
                    z,
                    horizontal_radius_multiplier,
                    vertical_radius_multiplier,
                    nt2,
                    h_rot + std::f32::consts::FRAC_PI_2,
                    v_rot / 3.0,
                    current_step,
                    dist,
                    1.0,
                    mask,
                    skip,
                );
                return;
            }
            if r.next_int_bound(4) != 0 {
                if !can_reach(chunk_x, chunk_z, x, z, current_step, dist, thickness) {
                    return;
                }
                carve_ellipsoid(
                    chunk_x,
                    chunk_z,
                    x,
                    y,
                    z,
                    horizontal_radius * horizontal_radius_multiplier,
                    vertical_radius * vertical_radius_multiplier,
                    mask,
                    skip,
                );
            }
        }
    }
}

impl CanyonCarver {
    #[allow(clippy::too_many_arguments)]
    fn carve(
        &self,
        ctx: &VerticalAnchorContext,
        r: &mut RandomSource,
        chunk_x: i32,
        chunk_z: i32,
        source_x: i32,
        source_z: i32,
        mask: &mut CarvingMask,
    ) {
        let max_distance = (4 * 2 - 1) * 16; // (getRange()*2-1)*16 = 112
        let x = ((source_x << 4) + r.next_int_bound(16)) as f64;
        let y = self.y.sample(r, ctx);
        let z = ((source_z << 4) + r.next_int_bound(16)) as f64;
        let horizontal_rotation = r.next_float() * (std::f32::consts::PI * 2.0);
        let vertical_rotation = self.vertical_rotation.sample(r);
        let y_scale = self.shape.y_scale.sample(r) as f64;
        let thickness = self.shape.thickness.sample(r);
        let distance = (max_distance as f32 * self.shape.distance_factor.sample(r)) as i32;
        self.do_carve(
            ctx,
            chunk_x,
            chunk_z,
            r.next_long(),
            x,
            y as f64,
            z,
            thickness,
            horizontal_rotation,
            vertical_rotation,
            0,
            distance,
            y_scale,
            mask,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn do_carve(
        &self,
        ctx: &VerticalAnchorContext,
        chunk_x: i32,
        chunk_z: i32,
        tunnel_seed: i64,
        mut x: f64,
        mut y: f64,
        mut z: f64,
        thickness: f32,
        horizontal_rotation: f32,
        vertical_rotation: f32,
        step: i32,
        distance: i32,
        y_scale: f64,
        mask: &mut CarvingMask,
    ) {
        let mut r = RandomSource::legacy(tunnel_seed);
        let width_factor_per_height = self.init_width_factors(ctx, &mut r);
        let mut y_rota = 0.0f32;
        let mut x_rota = 0.0f32;
        let mut h_rot = horizontal_rotation;
        let mut v_rot = vertical_rotation;
        for current_step in step..distance {
            let base1 = 1.5
                + (sin_f(current_step as f32 * std::f32::consts::PI / distance as f32) * thickness)
                    as f64;
            let horizontal_radius =
                base1 * self.shape.horizontal_radius_factor.sample(&mut r) as f64;
            let base_vertical_radius = base1 * y_scale;
            let vertical_radius = self.update_vertical_radius(
                &mut r,
                base_vertical_radius,
                distance as f32,
                current_step as f32,
            );
            let xc = cos_f(v_rot);
            let xs = sin_f(v_rot);
            x += (cos_f(h_rot) * xc) as f64;
            y += xs as f64;
            z += (sin_f(h_rot) * xc) as f64;
            v_rot *= 0.7;
            v_rot += x_rota * 0.05;
            h_rot += y_rota * 0.05;
            x_rota *= 0.8;
            y_rota *= 0.5;
            x_rota += (r.next_float() - r.next_float()) * r.next_float() * 2.0;
            y_rota += (r.next_float() - r.next_float()) * r.next_float() * 4.0;
            if r.next_int_bound(4) != 0 {
                if !can_reach(chunk_x, chunk_z, x, z, current_step, distance, thickness) {
                    return;
                }
                let wf = &width_factor_per_height;
                let shape = &self.shape;
                let skip = |xd: f64, yd: f64, zd: f64, y1: i32| -> bool {
                    let y_index = (y1 - ctx.min_y()) as usize;
                    if y_index == 0 || y_index > wf.len() {
                        return true;
                    }
                    (xd * xd + zd * zd) * wf[y_index - 1] as f64 + yd * yd / 6.0 >= 1.0
                };
                let _ = shape;
                carve_ellipsoid(
                    chunk_x,
                    chunk_z,
                    x,
                    y,
                    z,
                    horizontal_radius,
                    vertical_radius,
                    mask,
                    &skip,
                );
            }
        }
    }

    fn init_width_factors(&self, ctx: &VerticalAnchorContext, r: &mut RandomSource) -> Vec<f32> {
        let depth = ctx.height as usize;
        let mut factors = vec![0.0f32; depth];
        let mut width_factor = 1.0f32;
        for y_index in 0..depth {
            if y_index == 0 || r.next_int_bound(self.shape.width_smoothness) == 0 {
                width_factor = 1.0 + r.next_float() * r.next_float();
            }
            factors[y_index] = width_factor * width_factor;
        }
        factors
    }

    fn update_vertical_radius(
        &self,
        r: &mut RandomSource,
        vertical_radius: f64,
        distance: f32,
        current_step: f32,
    ) -> f64 {
        let vertical_multiplier = 1.0 - ((0.5 - current_step / distance).abs() * 2.0);
        let factor = self.shape.vertical_radius_default_factor
            + self.shape.vertical_radius_center_factor * vertical_multiplier;
        let rand = 0.75 + (1.0 - 0.75) * r.next_float();
        factor as f64 * vertical_radius * rand as f64
    }
}

/// `WorldgenRandom.setLargeFeatureSeed`.
pub fn set_large_feature_seed(r: &mut LegacyRandomSource, seed: i64, chunk_x: i32, chunk_z: i32) {
    r.set_seed(seed);
    let x_scale = r.next_long();
    let z_scale = r.next_long();
    let result =
        (chunk_x as i64).wrapping_mul(x_scale) ^ (chunk_z as i64).wrapping_mul(z_scale) ^ seed;
    r.set_seed(result);
}

/// Loads the ordered `carvers` list for a biome id.
pub fn biome_carvers(data: &VanillaData, biome_id: &str) -> WorldResult<Vec<CarverConfig>> {
    let full = if biome_id.contains(':') {
        biome_id.to_string()
    } else {
        format!("minecraft:{biome_id}")
    };
    let Some(v) = data
        .raw("biome", &full)
        .or_else(|| data.raw("biome", biome_id))
    else {
        return Ok(Vec::new());
    };
    let Some(carvers) = v.get("carvers") else {
        return Ok(Vec::new());
    };
    let ids: Vec<&str> = if let Some(id) = carvers.as_str() {
        vec![id]
    } else if let Some(arr) = carvers.as_array() {
        arr.iter().filter_map(Value::as_str).collect()
    } else {
        Vec::new()
    };
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(c) = CarverConfig::load(data, id)? {
            out.push(c);
        }
    }
    Ok(out)
}

/// `NoiseBasedChunkGenerator.generateCarvingMask`.
///
/// `biome_id_for_source` returns the biome at `(sourceChunkX << 2, 0, sourceChunkZ << 2)`.
pub fn generate_carving_mask(
    data: &VanillaData,
    seed: i64,
    chunk_x: i32,
    chunk_z: i32,
    anchor_ctx: &VerticalAnchorContext,
    accessor_min_y: i32,
    accessor_height: i32,
    mut biome_id_for_source: impl FnMut(i32, i32) -> String,
) -> WorldResult<Option<CarvingMask>> {
    let min_y = anchor_ctx.min_y().max(accessor_min_y) + 1;
    let max_y = anchor_ctx.max_y().min(accessor_min_y + accessor_height - 1) - 7;
    let mut mask = CarvingMask::new(min_y, max_y);
    let mut r = LegacyRandomSource::new(0);
    let mut configs = std::collections::HashMap::new();
    for dx in -8..=8 {
        for dz in -8..=8 {
            let sx = chunk_x + dx;
            let sz = chunk_z + dz;
            let biome_id = biome_id_for_source(sx, sz);
            let carvers = match configs.entry(biome_id) {
                std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::hash_map::Entry::Vacant(e) => {
                    let carvers = biome_carvers(data, e.key())?;
                    e.insert(carvers)
                }
            };
            for (index, carver) in carvers.iter().enumerate() {
                set_large_feature_seed(&mut r, seed.wrapping_add(index as i64), sx, sz);
                let mut rs = RandomSource::Legacy(r.clone());
                if carver.is_start_chunk(&mut rs) {
                    carver.carve(anchor_ctx, &mut rs, chunk_x, chunk_z, sx, sz, &mut mask);
                }
            }
        }
    }
    if mask.is_empty() {
        Ok(None)
    } else {
        Ok(Some(mask))
    }
}

trait AnchorMinY {
    fn min_y(&self) -> i32;
}
impl AnchorMinY for VerticalAnchorContext {
    fn min_y(&self) -> i32 {
        self.min_y
    }
}
