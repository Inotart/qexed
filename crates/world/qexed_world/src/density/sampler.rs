//! Compiled density function samplers (26.4.1 semantics).

use std::collections::HashMap;
use std::fmt::Debug;
use std::sync::Arc;

use crate::data::VanillaData;
use crate::density::ast::*;
use crate::density::upscale::{AxisPlan, Upscaler, UpscalerParameters, plan_upsample};
use crate::error::{WorldError, WorldResult};
use crate::math::{self, lerp_f};
use crate::noise::blended::{BlendedNoise, BlendedNoiseSampler};
use crate::noise::normal::{NormalNoise, NormalNoiseParameters, Normalization};
use crate::noise::perlin::Noise;
use crate::noise::random::{PositionalRandomFactory, RandomSource};
use crate::noise::simplex::SimplexNoise;
use crate::volume::DensityVolume;

/// Per-chunk sampling context holding cache cells (`SamplerContext`).
#[derive(Debug, Default)]
pub struct SamplerContext {
    cells: Vec<CacheCell>,
}

#[derive(Debug, Default, Clone)]
struct CacheCell {
    volume: Option<DensityVolume>,
    buffer: Vec<f32>,
    value_key: i64,
    value: f32,
}

impl SamplerContext {
    pub fn new() -> Self {
        Self::default()
    }

    fn ensure_cell(&mut self, id: usize) -> &mut CacheCell {
        if self.cells.len() <= id {
            self.cells.resize_with(id + 1, CacheCell::default);
            for c in self.cells.iter_mut().skip(id) {
                c.value = f32::NAN;
            }
        }
        &mut self.cells[id]
    }

    fn sample_volume_cached(
        &mut self,
        cache_id: usize,
        input: &dyn Sampler,
        out: &mut [f32],
        volume: &DensityVolume,
    ) {
        let hit = {
            let cell = self.ensure_cell(cache_id);
            cell.volume == Some(*volume) && cell.buffer.len() == volume.size()
        };
        if !hit {
            let size = volume.size();
            let mut buffer = vec![0.0f32; size];
            input.sample_volume(self, &mut buffer, volume);
            let cell = self.ensure_cell(cache_id);
            cell.volume = Some(*volume);
            cell.buffer = buffer;
        }
        let cell = self.ensure_cell(cache_id);
        out[..volume.size()].copy_from_slice(&cell.buffer[..volume.size()]);
    }

    fn sample_value_cached(
        &mut self,
        cache_id: usize,
        input: &dyn Sampler,
        x: i32,
        y: i32,
        z: i32,
    ) -> f32 {
        let key = block_pos_as_long(x, y, z);
        {
            let cell = self.ensure_cell(cache_id);
            if cell.value_key == key && !cell.value.is_nan() {
                return cell.value;
            }
            if let Some(volume) = &cell.volume {
                let index = volume.index_of_block(x, y, z);
                if index != -1 {
                    return cell.buffer[index as usize];
                }
            }
        }
        let value = input.sample_value(self, x, y, z);
        let cell = self.ensure_cell(cache_id);
        cell.value_key = key;
        cell.value = value;
        value
    }
}

#[inline]
fn block_pos_as_long(x: i32, y: i32, z: i32) -> i64 {
    ((x as i64 & 0x3FF_FFFF) << 38) | ((z as i64 & 0x3FF_FFFF) << 12) | (y as i64 & 0xFFF)
}

#[inline]
fn java_min_f(a: f32, b: f32) -> f32 {
    if a.is_nan() || b.is_nan() {
        f32::NAN
    } else if a < b {
        a
    } else {
        b
    }
}

#[inline]
fn java_max_f(a: f32, b: f32) -> f32 {
    if a.is_nan() || b.is_nan() {
        f32::NAN
    } else if a > b {
        a
    } else {
        b
    }
}

#[inline]
fn java_clamp_f(v: f32, min: f32, max: f32) -> f32 {
    if v < min {
        min
    } else if v > max {
        max
    } else {
        v
    }
}

/// A compiled density function sampler.
pub trait Sampler: Send + Sync + Debug {
    fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume);

    fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32;
}

/// Naive volume sampling in vanilla index order (x, z, y).
pub fn sample_volume_naive(
    sampler: &dyn Sampler,
    ctx: &mut SamplerContext,
    out: &mut [f32],
    volume: &DensityVolume,
) {
    let mut index = 0usize;
    for ix in 0..volume.size_x {
        let bx = volume.block_x(ix);
        for iz in 0..volume.size_z {
            let bz = volume.block_z(iz);
            for iy in 0..volume.size_y {
                let by = volume.block_y(iy);
                out[index] = sampler.sample_value(ctx, bx, by, bz);
                index += 1;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Simple samplers
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub struct ConstantSampler(pub f32);

impl Sampler for ConstantSampler {
    fn sample_volume(&self, _ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        out[..volume.size()].fill(self.0);
    }
    fn sample_value(&self, _ctx: &mut SamplerContext, _x: i32, _y: i32, _z: i32) -> f32 {
        self.0
    }
}

#[derive(Debug)]
pub struct NoiseSampler {
    pub noise: Arc<dyn Noise>,
    pub xz_scale: f64,
    pub y_scale: f64,
}

impl Sampler for NoiseSampler {
    fn sample_volume(&self, _ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        let n = volume.size();
        out[..n].fill(0.0);
        self.noise
            .add_to_volume(&mut out[..n], volume, self.xz_scale, self.y_scale, 1.0);
    }
    fn sample_value(&self, _ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        self.noise.get(
            x as f64 * self.xz_scale,
            y as f64 * self.y_scale,
            z as f64 * self.xz_scale,
        )
    }
}

#[derive(Debug)]
pub struct ShiftedXzNoiseSampler {
    pub shift_x: Arc<dyn Sampler>,
    pub shift_z: Arc<dyn Sampler>,
    pub noise: Arc<dyn Noise>,
    pub xz_scale: f64,
    pub y_scale: f64,
}

impl Sampler for ShiftedXzNoiseSampler {
    fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        let n = volume.size();
        self.shift_x.sample_volume(ctx, out, volume);
        let mut shift_z_buf = vec![0.0f32; n];
        self.shift_z.sample_volume(ctx, &mut shift_z_buf, volume);
        let mut index = 0usize;
        for ix in 0..volume.size_x {
            let base_x = volume.block_x(ix) as f64 * self.xz_scale;
            for iz in 0..volume.size_z {
                let base_z = volume.block_z(iz) as f64 * self.xz_scale;
                for iy in 0..volume.size_y {
                    let nx = base_x + out[index] as f64;
                    let ny = volume.block_y(iy) as f64 * self.y_scale;
                    let nz = base_z + shift_z_buf[index] as f64;
                    out[index] = self.noise.get(nx, ny, nz);
                    index += 1;
                }
            }
        }
    }
    fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        let sx = self.shift_x.sample_value(ctx, x, y, z);
        let sz = self.shift_z.sample_value(ctx, x, y, z);
        let nx = x as f64 * self.xz_scale + sx as f64;
        let ny = y as f64 * self.y_scale;
        let nz = z as f64 * self.xz_scale + sz as f64;
        self.noise.get(nx, ny, nz)
    }
}

#[derive(Debug)]
pub struct ShiftedXyzNoiseSampler {
    pub shift_x: Arc<dyn Sampler>,
    pub shift_y: Arc<dyn Sampler>,
    pub shift_z: Arc<dyn Sampler>,
    pub noise: Arc<dyn Noise>,
    pub xz_scale: f64,
    pub y_scale: f64,
}

impl Sampler for ShiftedXyzNoiseSampler {
    fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        let n = volume.size();
        self.shift_x.sample_volume(ctx, out, volume);
        let mut shift_y_buf = vec![0.0f32; n];
        self.shift_y.sample_volume(ctx, &mut shift_y_buf, volume);
        let mut shift_z_buf = vec![0.0f32; n];
        self.shift_z.sample_volume(ctx, &mut shift_z_buf, volume);
        let mut index = 0usize;
        for ix in 0..volume.size_x {
            let base_x = volume.block_x(ix) as f64 * self.xz_scale;
            for iz in 0..volume.size_z {
                let base_z = volume.block_z(iz) as f64 * self.xz_scale;
                for iy in 0..volume.size_y {
                    let nx = base_x + out[index] as f64;
                    let ny = volume.block_y(iy) as f64 * self.y_scale + shift_y_buf[index] as f64;
                    let nz = base_z + shift_z_buf[index] as f64;
                    out[index] = self.noise.get(nx, ny, nz);
                    index += 1;
                }
            }
        }
    }
    fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        let sx = self.shift_x.sample_value(ctx, x, y, z);
        let sy = self.shift_y.sample_value(ctx, x, y, z);
        let sz = self.shift_z.sample_value(ctx, x, y, z);
        let nx = x as f64 * self.xz_scale + sx as f64;
        let ny = y as f64 * self.y_scale + sy as f64;
        let nz = z as f64 * self.xz_scale + sz as f64;
        self.noise.get(nx, ny, nz)
    }
}

/// `ConstMulSampler` wrapper.
#[derive(Debug)]
pub struct ConstMulSampler {
    pub input: Arc<dyn Sampler>,
    pub factor: f32,
}

impl Sampler for ConstMulSampler {
    fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        let n = volume.size();
        self.input.sample_volume(ctx, out, volume);
        for v in &mut out[..n] {
            *v *= self.factor;
        }
    }
    fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        self.input.sample_value(ctx, x, y, z) * self.factor
    }
}

#[derive(Debug)]
pub struct ShiftBSampler {
    pub noise: Arc<dyn Noise>,
}

impl Sampler for ShiftBSampler {
    fn sample_volume(&self, _ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        let transposed = DensityVolume::with_step(
            volume.size_z,
            volume.size_x,
            1,
            volume.min_block_z,
            volume.min_block_x,
            0,
            volume.step_block_z,
            volume.step_block_x,
            1,
        );
        let mut buffer = vec![0.0f32; transposed.size()];
        self.noise
            .add_to_volume(&mut buffer, &transposed, 0.25, 0.25, 4.0);
        for ix in 0..volume.size_x {
            for iz in 0..volume.size_z {
                let value = buffer[transposed.index_unchecked(iz, ix, 0)];
                let start = volume.index_unchecked(ix, 0, iz);
                for iy in 0..volume.size_y {
                    out[start + iy as usize] = value;
                }
            }
        }
    }
    fn sample_value(&self, _ctx: &mut SamplerContext, x: i32, _y: i32, z: i32) -> f32 {
        self.noise.get(z as f64 * 0.25, x as f64 * 0.25, 0.0) * 4.0
    }
}

#[derive(Debug)]
pub struct EndIslandSampler {
    pub island_noise: SimplexNoise,
}

impl EndIslandSampler {
    fn height_value(&self, section_x: i32, section_z: i32) -> f32 {
        let chunk_x = section_x / 2;
        let chunk_z = section_z / 2;
        let sub_x = section_x % 2;
        let sub_z = section_z % 2;
        let mut doffs = -100.0f32;
        for xo in -12..=12 {
            for zo in -12..=12 {
                let total_x = chunk_x + xo;
                let total_z = chunk_z + zo;
                if (total_x as i64) * (total_x as i64) + (total_z as i64) * (total_z as i64) > 4096
                    && self.island_noise.get2(total_x as f64, total_z as f64) < -0.9
                {
                    let island_size = ((total_x.unsigned_abs() as f32) * 3439.0
                        + (total_z.unsigned_abs() as f32) * 147.0)
                        % 13.0
                        + 9.0;
                    let xd = (sub_x - xo * 2) as f32;
                    let zd = (sub_z - zo * 2) as f32;
                    let mut new_doffs = 100.0 - (xd * xd + zd * zd).sqrt() * island_size;
                    new_doffs = java_clamp_f(new_doffs, -100.0, 80.0);
                    doffs = doffs.max(new_doffs);
                }
            }
        }
        doffs
    }
}

impl Sampler for EndIslandSampler {
    fn sample_volume(&self, _ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        for ix in 0..volume.size_x {
            let bx = volume.block_x(ix);
            for iz in 0..volume.size_z {
                let bz = volume.block_z(iz);
                let value = (self.height_value(bx / 8, bz / 8) - 8.0) / 128.0;
                let start = volume.index_unchecked(ix, 0, iz);
                for iy in 0..volume.size_y {
                    out[start + iy as usize] = value;
                }
            }
        }
    }
    fn sample_value(&self, _ctx: &mut SamplerContext, block_x: i32, _y: i32, block_z: i32) -> f32 {
        (self.height_value(block_x / 8, block_z / 8) - 8.0) / 128.0
    }
}

#[derive(Debug)]
pub struct DistanceToPointSampler {
    pub point: [i32; 3],
    pub metric: DistanceMetric,
}

impl Sampler for DistanceToPointSampler {
    fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        sample_volume_naive(self, ctx, out, volume);
    }
    fn sample_value(&self, _ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        self.metric.compute(
            (self.point[0] - x) as f32,
            (self.point[1] - y) as f32,
            (self.point[2] - z) as f32,
        )
    }
}

#[derive(Debug)]
pub struct GradientSampler {
    pub axis: Axis,
    pub tiling: TilingMode,
    pub from_coordinate: i32,
    pub coordinate_range: i32,
    pub min_coordinate: i32,
    pub max_coordinate: i32,
    pub from_value: f32,
    pub coordinate_factor: f32,
}

impl GradientSampler {
    #[inline]
    fn compute(&self, coordinate: i32) -> f32 {
        match self.tiling {
            TilingMode::ClampToEdge => {
                let clamped = (coordinate as i64)
                    .clamp(self.min_coordinate as i64, self.max_coordinate as i64)
                    as i32;
                let relative = clamped - self.from_coordinate;
                self.from_value + relative as f32 * self.coordinate_factor
            }
            TilingMode::Repeat => {
                let relative = coordinate - self.from_coordinate;
                self.from_value
                    + relative.rem_euclid(self.coordinate_range) as f32 * self.coordinate_factor
            }
            TilingMode::MirroredRepeat => {
                let relative = coordinate - self.from_coordinate;
                let tile_index = relative.div_euclid(self.coordinate_range);
                let local = relative - tile_index * self.coordinate_range;
                if tile_index & 1 == 0 {
                    self.from_value + local as f32 * self.coordinate_factor
                } else {
                    self.from_value
                        + (self.coordinate_range - local) as f32 * self.coordinate_factor
                }
            }
        }
    }
}

impl Sampler for GradientSampler {
    fn sample_volume(&self, _ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        match self.axis {
            Axis::X => {
                let stride = volume.stride_x();
                for ix in 0..volume.size_x {
                    let value = self.compute(volume.block_x(ix));
                    let start = volume.index_unchecked(ix, 0, 0);
                    for v in &mut out[start..start + stride] {
                        *v = value;
                    }
                }
            }
            Axis::Y => {
                for iy in 0..volume.size_y {
                    let value = self.compute(volume.block_y(iy));
                    for ix in 0..volume.size_x {
                        for iz in 0..volume.size_z {
                            out[volume.index_unchecked(ix, iy, iz)] = value;
                        }
                    }
                }
            }
            Axis::Z => {
                for iz in 0..volume.size_z {
                    let value = self.compute(volume.block_z(iz));
                    for ix in 0..volume.size_x {
                        let start = volume.index_unchecked(ix, 0, iz);
                        for iy in 0..volume.size_y {
                            out[start + iy as usize] = value;
                        }
                    }
                }
            }
        }
    }
    fn sample_value(&self, _ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        self.compute(self.axis.choose(x, y, z))
    }
}

#[derive(Debug)]
pub struct OldBlendedNoiseSampler {
    pub sampler: BlendedNoiseSampler,
}

impl Sampler for OldBlendedNoiseSampler {
    fn sample_volume(&self, _ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        let n = volume.size();
        let s = &self.sampler;
        let main_xz = s.xz_multiplier / s.xz_factor;
        let main_y = s.y_multiplier / s.y_factor;
        // choice = clamp(mainNoise + 0.5, 0, 1)
        out[..n].fill(0.0);
        s.main_noise
            .add_to_volume(&mut out[..n], volume, main_xz, main_y, 1.0);
        for v in &mut out[..n] {
            *v = java_clamp_f(*v + 0.5, 0.0, 1.0);
        }
        let mut first = vec![0.0f32; n];
        s.min_limit_noise
            .add_to_volume(&mut first, volume, s.xz_multiplier, s.y_multiplier, 1.0);
        let mut second = vec![0.0f32; n];
        s.max_limit_noise
            .add_to_volume(&mut second, volume, s.xz_multiplier, s.y_multiplier, 1.0);
        for i in 0..n {
            let alpha = out[i];
            let f = first[i];
            let sec = second[i];
            out[i] = if alpha == 0.0 {
                f
            } else if alpha == 1.0 {
                sec
            } else {
                lerp_f(alpha, f, sec)
            };
        }
    }
    fn sample_value(&self, _ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        let s = &self.sampler;
        let fx = x as f64;
        let fy = y as f64;
        let fz = z as f64;
        let main_xz = s.xz_multiplier / s.xz_factor;
        let main_y = s.y_multiplier / s.y_factor;
        let main = s.main_noise.get(fx * main_xz, fy * main_y, fz * main_xz);
        let alpha = java_clamp_f(main + 0.5, 0.0, 1.0);
        if alpha == 0.0 {
            return s.min_limit_noise.get(
                fx * s.xz_multiplier,
                fy * s.y_multiplier,
                fz * s.xz_multiplier,
            );
        }
        let second = s.max_limit_noise.get(
            fx * s.xz_multiplier,
            fy * s.y_multiplier,
            fz * s.xz_multiplier,
        );
        if alpha == 1.0 {
            return second;
        }
        let first = s.min_limit_noise.get(
            fx * s.xz_multiplier,
            fy * s.y_multiplier,
            fz * s.xz_multiplier,
        );
        lerp_f(alpha, first, second)
    }
}

// ---------------------------------------------------------------------------
// Unary / binary / clamp / lerp / range / interval
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub struct UnarySampler {
    pub op: UnaryOp,
    pub input: Arc<dyn Sampler>,
}

impl UnarySampler {
    #[inline]
    fn apply(&self, v: f32) -> f32 {
        match self.op {
            UnaryOp::Abs => v.abs(),
            UnaryOp::Square => v * v,
            UnaryOp::Cube => v * v * v,
            UnaryOp::Sqrt => (v as f64).sqrt() as f32,
            UnaryOp::HalfNegative => {
                if v > 0.0 {
                    v
                } else {
                    v * 0.5
                }
            }
            UnaryOp::QuarterNegative => {
                if v > 0.0 {
                    v
                } else {
                    v * 0.25
                }
            }
            UnaryOp::Reciprocal => 1.0 / v,
            UnaryOp::Negate => -v,
            UnaryOp::Squeeze => {
                let c = java_clamp_f(v, -1.0, 1.0);
                c / 2.0 - (c * c * c) / 24.0
            }
            UnaryOp::Log => (v as f64).ln() as f32,
            UnaryOp::Sign => {
                if v.is_nan() {
                    f32::NAN
                } else if v > 0.0 {
                    1.0
                } else if v < 0.0 {
                    -1.0
                } else {
                    0.0
                }
            }
        }
    }
}

impl Sampler for UnarySampler {
    fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        let n = volume.size();
        self.input.sample_volume(ctx, out, volume);
        for i in 0..n {
            out[i] = self.apply(out[i]);
        }
    }
    fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        self.apply(self.input.sample_value(ctx, x, y, z))
    }
}

#[derive(Debug)]
pub struct BinarySampler {
    pub op: BinaryOp,
    pub left: Arc<dyn Sampler>,
    pub right: Arc<dyn Sampler>,
    pub left_const: Option<f32>,
    pub right_const: Option<f32>,
}

impl BinarySampler {
    #[inline]
    fn apply(&self, l: f32, r: f32) -> f32 {
        match self.op {
            BinaryOp::Add => l + r,
            BinaryOp::Sub => l - r,
            BinaryOp::Mul => l * r,
            BinaryOp::Div => {
                if self.right_const.is_some() {
                    // Java compiles `div` by a constant to `left * (1 / c)`.
                    l * (1.0f32 / r)
                } else if self.left_const.is_some() {
                    l / r
                } else if l == 0.0 {
                    0.0
                } else {
                    l / r
                }
            }
            BinaryOp::Min => java_min_f(l, r),
            BinaryOp::Max => java_max_f(l, r),
        }
    }

    fn left_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        match self.left_const {
            Some(c) => c,
            None => self.left.sample_value(ctx, x, y, z),
        }
    }
    fn right_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        match self.right_const {
            Some(c) => c,
            None => self.right.sample_value(ctx, x, y, z),
        }
    }
}

impl Sampler for BinarySampler {
    fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        let n = volume.size();
        match (self.left_const, self.right_const) {
            (Some(lc), Some(rc)) => {
                let v = self.apply(lc, rc);
                out[..n].fill(v);
            }
            (Some(lc), None) => {
                let mut right = vec![0.0f32; n];
                self.right.sample_volume(ctx, &mut right, volume);
                for i in 0..n {
                    out[i] = self.apply(lc, right[i]);
                }
            }
            (None, Some(rc)) => {
                self.left.sample_volume(ctx, out, volume);
                for i in 0..n {
                    out[i] = self.apply(out[i], rc);
                }
            }
            (None, None) => {
                self.left.sample_volume(ctx, out, volume);
                let mut right = vec![0.0f32; n];
                self.right.sample_volume(ctx, &mut right, volume);
                for i in 0..n {
                    out[i] = self.apply(out[i], right[i]);
                }
            }
        }
    }
    fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        let l = self.left_value(ctx, x, y, z);
        let r = self.right_value(ctx, x, y, z);
        self.apply(l, r)
    }
}

#[derive(Debug)]
pub struct ClampSampler {
    pub input: Arc<dyn Sampler>,
    pub min: f32,
    pub max: f32,
}

impl Sampler for ClampSampler {
    fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        let n = volume.size();
        self.input.sample_volume(ctx, out, volume);
        for i in 0..n {
            out[i] = java_clamp_f(out[i], self.min, self.max);
        }
    }
    fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        java_clamp_f(self.input.sample_value(ctx, x, y, z), self.min, self.max)
    }
}

#[derive(Debug)]
pub struct LerpSampler {
    pub alpha: Arc<dyn Sampler>,
    pub first: Arc<dyn Sampler>,
    pub second: Arc<dyn Sampler>,
    pub first_const: Option<f32>,
    pub second_const: Option<f32>,
}

impl LerpSampler {
    #[inline]
    fn first_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        match self.first_const {
            Some(c) => c,
            None => self.first.sample_value(ctx, x, y, z),
        }
    }
    #[inline]
    fn second_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        match self.second_const {
            Some(c) => c,
            None => self.second.sample_value(ctx, x, y, z),
        }
    }
}

impl Sampler for LerpSampler {
    fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        let n = volume.size();
        self.alpha.sample_volume(ctx, out, volume);
        let mut first = vec![0.0f32; n];
        match self.first_const {
            Some(c) => first.fill(c),
            None => self.first.sample_volume(ctx, &mut first, volume),
        }
        let mut second = vec![0.0f32; n];
        match self.second_const {
            Some(c) => second.fill(c),
            None => self.second.sample_volume(ctx, &mut second, volume),
        }
        for i in 0..n {
            let a = out[i];
            out[i] = if a == 0.0 {
                first[i]
            } else if a == 1.0 {
                second[i]
            } else {
                lerp_f(a, first[i], second[i])
            };
        }
    }
    fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        let a = self.alpha.sample_value(ctx, x, y, z);
        if a == 0.0 {
            self.first_value(ctx, x, y, z)
        } else if a == 1.0 {
            self.second_value(ctx, x, y, z)
        } else {
            let f = self.first_value(ctx, x, y, z);
            let s = self.second_value(ctx, x, y, z);
            lerp_f(a, f, s)
        }
    }
}

#[derive(Debug)]
pub struct RangeChoiceSampler {
    pub input: Arc<dyn Sampler>,
    pub min_inclusive: f32,
    pub max_exclusive: f32,
    pub when_in_range: Arc<dyn Sampler>,
    pub when_out_of_range: Arc<dyn Sampler>,
}

impl RangeChoiceSampler {
    #[inline]
    fn is_in_range(&self, v: f32) -> bool {
        v >= self.min_inclusive && v < self.max_exclusive
    }
}

impl Sampler for RangeChoiceSampler {
    fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        let n = volume.size();
        let mut input = vec![0.0f32; n];
        self.input.sample_volume(ctx, &mut input, volume);
        let mut first_in: Option<Vec<f32>> = None;
        let mut first_out: Option<Vec<f32>> = None;
        for i in 0..n {
            if self.is_in_range(input[i]) {
                if first_in.is_none() {
                    let mut b = vec![0.0f32; n];
                    self.when_in_range.sample_volume(ctx, &mut b, volume);
                    first_in = Some(b);
                }
                out[i] = first_in.as_ref().unwrap()[i];
            } else {
                if first_out.is_none() {
                    let mut b = vec![0.0f32; n];
                    self.when_out_of_range.sample_volume(ctx, &mut b, volume);
                    first_out = Some(b);
                }
                out[i] = first_out.as_ref().unwrap()[i];
            }
        }
    }
    fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        let input = self.input.sample_value(ctx, x, y, z);
        if self.is_in_range(input) {
            self.when_in_range.sample_value(ctx, x, y, z)
        } else {
            self.when_out_of_range.sample_value(ctx, x, y, z)
        }
    }
}

#[derive(Debug)]
pub struct IntervalSelectSampler {
    pub input: Arc<dyn Sampler>,
    pub thresholds: Vec<f32>,
    pub functions: Vec<Arc<dyn Sampler>>,
}

impl IntervalSelectSampler {
    #[inline]
    fn select(&self, input: f32) -> usize {
        for (i, t) in self.thresholds.iter().enumerate() {
            if input < *t {
                return i;
            }
        }
        self.functions.len() - 1
    }
}

impl Sampler for IntervalSelectSampler {
    fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        let n = volume.size();
        let mut input = vec![0.0f32; n];
        self.input.sample_volume(ctx, &mut input, volume);
        let mut buffers: Vec<Option<Vec<f32>>> = (0..self.functions.len()).map(|_| None).collect();
        for i in 0..n {
            let idx = self.select(input[i]);
            if buffers[idx].is_none() {
                let mut b = vec![0.0f32; n];
                self.functions[idx].sample_volume(ctx, &mut b, volume);
                buffers[idx] = Some(b);
            }
            out[i] = buffers[idx].as_ref().unwrap()[i];
        }
    }
    fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        let input = self.input.sample_value(ctx, x, y, z);
        self.functions[self.select(input)].sample_value(ctx, x, y, z)
    }
}

// ---------------------------------------------------------------------------
// Spline
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub enum CompiledSpline {
    Constant(f32),
    Multipoint {
        coordinate: Arc<dyn Sampler>,
        locations: Vec<f32>,
        derivatives: Vec<f32>,
        values: Vec<CompiledSpline>,
    },
}

impl CompiledSpline {
    fn linear_extend(
        input: f32,
        locations: &[f32],
        value: f32,
        derivatives: &[f32],
        index: usize,
    ) -> f32 {
        let derivative = derivatives[index];
        if derivative == 0.0 {
            value
        } else {
            value + derivative * (input - locations[index])
        }
    }

    fn sample(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        match self {
            CompiledSpline::Constant(v) => *v,
            CompiledSpline::Multipoint {
                coordinate,
                locations,
                derivatives,
                values,
            } => {
                let input = coordinate.sample_value(ctx, x, y, z);
                if input.is_nan() {
                    return f32::NAN;
                }
                let last = locations.len() - 1;
                if input <= locations[0] {
                    let v = values[0].sample(ctx, x, y, z);
                    return Self::linear_extend(input, locations, v, derivatives, 0);
                }
                if input >= locations[last] {
                    let v = values[last].sample(ctx, x, y, z);
                    return Self::linear_extend(input, locations, v, derivatives, last);
                }
                let mut i2 = 1usize;
                while i2 < locations.len() - 1 && !(input < locations[i2]) {
                    i2 += 1;
                }
                let i1 = i2 - 1;
                let x1 = locations[i1];
                let x2 = locations[i2];
                let y1 = values[i1].sample(ctx, x, y, z);
                let y2 = values[i2].sample(ctx, x, y, z);
                let dx = x2 - x1;
                let dy = y2 - y1;
                let t = (input - x1) / dx;
                let a = derivatives[i1] * dx - dy;
                let b = -derivatives[i2] * dx + dy;
                lerp_f(t, y1, y2) + t * (1.0 - t) * lerp_f(t, a, b)
            }
        }
    }

    fn sample_at(&self, coordinate_values: &HashMap<usize, Vec<f32>>, index: usize) -> f32 {
        match self {
            CompiledSpline::Constant(v) => *v,
            CompiledSpline::Multipoint {
                coordinate,
                locations,
                derivatives,
                values,
            } => {
                let key = Arc::as_ptr(coordinate) as *const () as usize;
                let input = coordinate_values[&key][index];
                if input.is_nan() {
                    return f32::NAN;
                }
                let last = locations.len() - 1;
                if input <= locations[0] {
                    let v = values[0].sample_at(coordinate_values, index);
                    return Self::linear_extend(input, locations, v, derivatives, 0);
                }
                if input >= locations[last] {
                    let v = values[last].sample_at(coordinate_values, index);
                    return Self::linear_extend(input, locations, v, derivatives, last);
                }
                let mut i2 = 1usize;
                while i2 < locations.len() - 1 && !(input < locations[i2]) {
                    i2 += 1;
                }
                let i1 = i2 - 1;
                let x1 = locations[i1];
                let x2 = locations[i2];
                let y1 = values[i1].sample_at(coordinate_values, index);
                let y2 = values[i2].sample_at(coordinate_values, index);
                let dx = x2 - x1;
                let dy = y2 - y1;
                let t = (input - x1) / dx;
                let a = derivatives[i1] * dx - dy;
                let b = -derivatives[i2] * dx + dy;
                lerp_f(t, y1, y2) + t * (1.0 - t) * lerp_f(t, a, b)
            }
        }
    }

    fn collect_coordinates(&self, out: &mut Vec<Arc<dyn Sampler>>) {
        if let CompiledSpline::Multipoint {
            coordinate, values, ..
        } = self
        {
            if !out.iter().any(|c| Arc::ptr_eq(c, coordinate)) {
                out.push(coordinate.clone());
            }
            for v in values {
                v.collect_coordinates(out);
            }
        }
    }
}

#[derive(Debug)]
pub struct SplineSampler {
    pub spline: CompiledSpline,
}

impl Sampler for SplineSampler {
    fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        if let CompiledSpline::Constant(v) = &self.spline {
            out[..volume.size()].fill(*v);
            return;
        }
        let n = volume.size();
        let mut coords = Vec::new();
        self.spline.collect_coordinates(&mut coords);
        let mut buffers: HashMap<usize, Vec<f32>> = HashMap::new();
        for c in &coords {
            let mut b = vec![0.0f32; n];
            c.sample_volume(ctx, &mut b, volume);
            buffers.insert(Arc::as_ptr(c) as *const () as usize, b);
        }
        for i in 0..n {
            out[i] = self.spline.sample_at(&buffers, i);
        }
    }
    fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        self.spline.sample(ctx, x, y, z)
    }
}

// ---------------------------------------------------------------------------
// Cache / Slice / FindTopSurface / Upscale / BlendDensity / Pow / Round
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub struct CacheSampler {
    pub cache_id: usize,
    pub input: Arc<dyn Sampler>,
}

impl Sampler for CacheSampler {
    fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        ctx.sample_volume_cached(self.cache_id, self.input.as_ref(), out, volume);
    }
    fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        ctx.sample_value_cached(self.cache_id, self.input.as_ref(), x, y, z)
    }
}

#[derive(Debug)]
pub struct SliceSampler {
    pub axis: Axis,
    pub coordinate: i32,
    pub input: Arc<dyn Sampler>,
}

impl Sampler for SliceSampler {
    fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        match self.axis {
            Axis::X => {
                if volume.size_x == 1 && volume.min_block_x == self.coordinate {
                    self.input.sample_volume(ctx, out, volume);
                    return;
                }
                let input_volume = DensityVolume::with_step(
                    1,
                    volume.size_y,
                    volume.size_z,
                    self.coordinate,
                    volume.min_block_y,
                    volume.min_block_z,
                    volume.step_block_x,
                    volume.step_block_y,
                    volume.step_block_z,
                );
                let slice_size = input_volume.size();
                let mut buf = vec![0.0f32; slice_size];
                self.input.sample_volume(ctx, &mut buf, &input_volume);
                for i in (0..volume.size()).step_by(slice_size) {
                    out[i..i + slice_size].copy_from_slice(&buf);
                }
            }
            Axis::Z => {
                if volume.size_z == 1 && volume.min_block_z == self.coordinate {
                    self.input.sample_volume(ctx, out, volume);
                    return;
                }
                let input_volume = DensityVolume::with_step(
                    volume.size_x,
                    volume.size_y,
                    1,
                    volume.min_block_x,
                    volume.min_block_y,
                    self.coordinate,
                    volume.step_block_x,
                    volume.step_block_y,
                    volume.step_block_z,
                );
                let mut buf = vec![0.0f32; input_volume.size()];
                self.input.sample_volume(ctx, &mut buf, &input_volume);
                let mut input_index = 0usize;
                for ix in 0..volume.size_x {
                    let output_index = volume.index_unchecked(ix, 0, 0);
                    for iy in 0..volume.size_y {
                        let value = buf[input_index];
                        input_index += 1;
                        for iz in 0..volume.size_z {
                            out[output_index + volume.index_unchecked(0, iy, iz)] = value;
                        }
                    }
                }
            }
            Axis::Y => {
                if volume.size_y == 1 && volume.min_block_y == self.coordinate {
                    self.input.sample_volume(ctx, out, volume);
                    return;
                }
                let input_volume = DensityVolume::with_step(
                    volume.size_x,
                    1,
                    volume.size_z,
                    volume.min_block_x,
                    self.coordinate,
                    volume.min_block_z,
                    volume.step_block_x,
                    volume.step_block_y,
                    volume.step_block_z,
                );
                let mut buf = vec![0.0f32; input_volume.size()];
                self.input.sample_volume(ctx, &mut buf, &input_volume);
                for i in 0..input_volume.size() {
                    let value = buf[i];
                    let start = i * volume.size_y as usize;
                    for v in &mut out[start..start + volume.size_y as usize] {
                        *v = value;
                    }
                }
            }
        }
    }
    fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        match self.axis {
            Axis::X => self.input.sample_value(ctx, self.coordinate, y, z),
            Axis::Y => self.input.sample_value(ctx, x, self.coordinate, z),
            Axis::Z => self.input.sample_value(ctx, x, y, self.coordinate),
        }
    }
}

#[derive(Debug)]
pub struct FindTopSurfaceSampler {
    pub density: Arc<dyn Sampler>,
    pub upper_bound: Arc<dyn Sampler>,
    pub lower_bound: i32,
    pub cell_height: i32,
}

impl FindTopSurfaceSampler {
    fn find_surface_from(&self, ctx: &mut SamplerContext, x: i32, z: i32, upper_bound: f32) -> i32 {
        let top_y = math::floor_f(upper_bound / self.cell_height as f32) * self.cell_height;
        if top_y <= self.lower_bound {
            return self.lower_bound;
        }
        let mut probe_y = top_y;
        while probe_y >= self.lower_bound {
            if self.density.sample_value(ctx, x, probe_y, z) > 0.0 {
                return probe_y;
            }
            probe_y -= self.cell_height;
        }
        self.lower_bound
    }
}

impl Sampler for FindTopSurfaceSampler {
    fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        assert_eq!(volume.size_y, 1, "FindTopSurface requires sizeY == 1");
        self.upper_bound.sample_volume(ctx, out, volume);
        let mut index = 0usize;
        for ix in 0..volume.size_x {
            let bx = volume.block_x(ix);
            for iz in 0..volume.size_z {
                let bz = volume.block_z(iz);
                let upper = out[index];
                let surface = self.find_surface_from(ctx, bx, bz, upper);
                out[index] = surface as f32;
                index += 1;
            }
        }
    }
    fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        let upper = self.upper_bound.sample_value(ctx, x, y, z);
        self.find_surface_from(ctx, x, z, upper) as f32
    }
}

#[derive(Debug)]
pub struct BlendDensitySampler {
    pub input: Arc<dyn Sampler>,
}

impl Sampler for BlendDensitySampler {
    fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        self.input.sample_volume(ctx, out, volume);
    }
    fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        self.input.sample_value(ctx, x, y, z)
    }
}

#[derive(Debug)]
pub struct PowSampler {
    pub base: Arc<dyn Sampler>,
    pub exponent: Arc<dyn Sampler>,
}

impl Sampler for PowSampler {
    fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        sample_volume_naive(self, ctx, out, volume);
    }
    fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        let b = self.base.sample_value(ctx, x, y, z) as f64;
        let e = self.exponent.sample_value(ctx, x, y, z) as f64;
        b.powf(e) as f32
    }
}

#[derive(Debug)]
pub struct RoundSampler {
    pub input: Arc<dyn Sampler>,
    pub multiple: Arc<dyn Sampler>,
    pub kind: RoundKind,
}

impl RoundSampler {
    fn round_to_integer(input: f32, kind: RoundKind) -> f32 {
        match kind {
            RoundKind::Floor => input.floor(),
            RoundKind::Ceil => input.ceil(),
            RoundKind::Round => (input + 0.5).floor(),
        }
    }
}

impl Sampler for RoundSampler {
    fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        sample_volume_naive(self, ctx, out, volume);
    }
    fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        let input = self.input.sample_value(ctx, x, y, z);
        let multiple = self.multiple.sample_value(ctx, x, y, z);
        if multiple == 0.0 {
            input
        } else {
            Self::round_to_integer(input / multiple, self.kind) * multiple
        }
    }
}

// ---------------------------------------------------------------------------
// Upscale samplers
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub struct NearestNeighborUpscaleSampler {
    pub input: Arc<dyn Sampler>,
    pub cell_size_x: i32,
    pub cell_size_y: i32,
    pub cell_size_z: i32,
}

impl Sampler for NearestNeighborUpscaleSampler {
    fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        if volume.fits_on_grid(self.cell_size_x, self.cell_size_y, self.cell_size_z) {
            self.input.sample_volume(ctx, out, volume);
            return;
        }
        let min_cell_x = volume.min_block_x.div_euclid(self.cell_size_x);
        let min_cell_y = volume.min_block_y.div_euclid(self.cell_size_y);
        let min_cell_z = volume.min_block_z.div_euclid(self.cell_size_z);
        let max_cell_x = volume.max_block_x().div_euclid(self.cell_size_x);
        let max_cell_y = volume.max_block_y().div_euclid(self.cell_size_y);
        let max_cell_z = volume.max_block_z().div_euclid(self.cell_size_z);
        let cell_volume = DensityVolume::with_step(
            max_cell_x - min_cell_x + 1,
            max_cell_y - min_cell_y + 1,
            max_cell_z - min_cell_z + 1,
            min_cell_x * self.cell_size_x,
            min_cell_y * self.cell_size_y,
            min_cell_z * self.cell_size_z,
            self.cell_size_x,
            self.cell_size_y,
            self.cell_size_z,
        );
        let mut cell_buffer = vec![0.0f32; cell_volume.size()];
        self.input
            .sample_volume(ctx, &mut cell_buffer, &cell_volume);

        let first_x = volume.min_block_x.rem_euclid(self.cell_size_x);
        let first_y = volume.min_block_y.rem_euclid(self.cell_size_y);
        let first_z = volume.min_block_z.rem_euclid(self.cell_size_z);
        let mut index = 0usize;
        let mut cell_x = 0i32;
        let mut x_in_cell = first_x;
        for _ in 0..volume.size_x {
            let mut cell_z = 0i32;
            let mut z_in_cell = first_z;
            for _ in 0..volume.size_z {
                let mut y_in_cell = first_y;
                let mut cell_index = cell_volume.index_unchecked(cell_x, 0, cell_z);
                let mut cell_value = cell_buffer[cell_index];
                for _ in 0..volume.size_y {
                    if y_in_cell >= self.cell_size_y {
                        let step = y_in_cell / self.cell_size_y;
                        cell_index += step as usize;
                        y_in_cell -= step * self.cell_size_y;
                        cell_value = cell_buffer[cell_index];
                    }
                    out[index] = cell_value;
                    index += 1;
                    y_in_cell += volume.step_block_y;
                }
                z_in_cell += volume.step_block_z;
                if z_in_cell >= self.cell_size_z {
                    let step = z_in_cell / self.cell_size_z;
                    cell_z += step;
                    z_in_cell -= step * self.cell_size_z;
                }
            }
            x_in_cell += volume.step_block_x;
            if x_in_cell >= self.cell_size_x {
                let step = x_in_cell / self.cell_size_x;
                cell_x += step;
                x_in_cell -= step * self.cell_size_x;
            }
        }
    }
    fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        let cx = x.div_euclid(self.cell_size_x);
        let cy = y.div_euclid(self.cell_size_y);
        let cz = z.div_euclid(self.cell_size_z);
        self.input.sample_value(
            ctx,
            cx * self.cell_size_x,
            cy * self.cell_size_y,
            cz * self.cell_size_z,
        )
    }
}

#[derive(Debug)]
pub struct UpscaleSampler {
    pub input: Arc<dyn Sampler>,
    pub x: UpscaleAxis,
    pub y: UpscaleAxis,
    pub z: UpscaleAxis,
    pub upscaler: Upscaler,
}

impl UpscaleSampler {
    fn sample_and_upscale_fallback(
        &self,
        ctx: &mut SamplerContext,
        out: &mut [f32],
        volume: &DensityVolume,
    ) {
        let block_volume = DensityVolume::with_step(
            (volume.size_x - 1) * volume.step_block_x + 1,
            (volume.size_y - 1) * volume.step_block_y + 1,
            (volume.size_z - 1) * volume.step_block_z + 1,
            volume.min_block_x,
            volume.min_block_y,
            volume.min_block_z,
            1,
            1,
            1,
        );
        let mut block_buffer = vec![0.0f32; block_volume.size()];
        let px = plan_upsample(self.x, block_volume.min_block_x, block_volume.size_x, 1).unwrap();
        let py = plan_upsample(self.y, block_volume.min_block_y, block_volume.size_y, 1).unwrap();
        let pz = plan_upsample(self.z, block_volume.min_block_z, block_volume.size_z, 1).unwrap();
        self.sample_and_upscale(ctx, &mut block_buffer, &block_volume, &px, &py, &pz);
        for ix in 0..volume.size_x {
            for iz in 0..volume.size_z {
                for iy in 0..volume.size_y {
                    let src = block_volume.index_unchecked(
                        ix * volume.step_block_x,
                        iy * volume.step_block_y,
                        iz * volume.step_block_z,
                    );
                    out[volume.index_unchecked(ix, iy, iz)] = block_buffer[src];
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn sample_and_upscale(
        &self,
        ctx: &mut SamplerContext,
        out: &mut [f32],
        volume: &DensityVolume,
        x: &AxisPlan,
        y: &AxisPlan,
        z: &AxisPlan,
    ) {
        if x.exactly_aligned && y.exactly_aligned && z.exactly_aligned {
            self.input.sample_volume(ctx, out, volume);
            return;
        }
        let cell_volume = DensityVolume::with_step(
            x.cell_sample_count,
            y.cell_sample_count,
            z.cell_sample_count,
            x.cell_sample_min_block,
            y.cell_sample_min_block,
            z.cell_sample_min_block,
            x.cell_sample_step,
            y.cell_sample_step,
            z.cell_sample_step,
        );
        let mut cell_buffer = vec![0.0f32; cell_volume.size()];
        self.input
            .sample_volume(ctx, &mut cell_buffer, &cell_volume);
        self.upscaler
            .do_upscale(x, y, z, out, volume, &cell_buffer, &cell_volume);
    }
}

impl Sampler for UpscaleSampler {
    fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        let px = plan_upsample(
            self.x,
            volume.min_block_x,
            volume.size_x,
            volume.step_block_x,
        );
        let py = plan_upsample(
            self.y,
            volume.min_block_y,
            volume.size_y,
            volume.step_block_y,
        );
        let pz = plan_upsample(
            self.z,
            volume.min_block_z,
            volume.size_z,
            volume.step_block_z,
        );
        match (px, py, pz) {
            (Some(px), Some(py), Some(pz)) => {
                self.sample_and_upscale(ctx, out, volume, &px, &py, &pz)
            }
            _ => self.sample_and_upscale_fallback(ctx, out, volume),
        }
    }
    fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        let x_in = x.rem_euclid(self.x.cell_size);
        let y_in = y.rem_euclid(self.y.cell_size);
        let z_in = z.rem_euclid(self.z.cell_size);
        if x_in == 0
            && self.x.mode.exact_value_on_vertex()
            && y_in == 0
            && self.y.mode.exact_value_on_vertex()
            && z_in == 0
            && self.z.mode.exact_value_on_vertex()
        {
            return self.input.sample_value(ctx, x, y, z);
        }
        let volume = DensityVolume::with_step(
            self.x.mode.sample_count(),
            self.y.mode.sample_count(),
            self.z.mode.sample_count(),
            x - x_in - self.x.mode.samples_before() * self.x.cell_size,
            y - y_in - self.y.mode.samples_before() * self.y.cell_size,
            z - z_in - self.z.mode.samples_before() * self.z.cell_size,
            self.x.cell_size,
            self.y.cell_size,
            self.z.cell_size,
        );
        let mut buffer = vec![0.0f32; volume.size()];
        self.input.sample_volume(ctx, &mut buffer, &volume);
        self.upscaler.upscale_value_fast(x_in, y_in, z_in, &buffer)
    }
}

// ---------------------------------------------------------------------------
// Compilation context
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub struct VerticalAnchors {
    pub min_y: i32,
    pub height: i32,
    pub sea_level: i32,
}

impl VerticalAnchors {
    pub fn max_y(&self) -> i32 {
        self.min_y + self.height - 1
    }

    pub fn resolve(&self, coord: GradientCoord) -> i32 {
        match coord {
            GradientCoord::Absolute(v) => v,
            GradientCoord::Anchor { kind, offset } => match kind {
                VerticalAnchorKind::Absolute => offset,
                VerticalAnchorKind::AboveBottom => self.min_y + offset,
                VerticalAnchorKind::BelowTop => self.max_y() - offset,
                VerticalAnchorKind::RelativeToSeaLevel => self.sea_level + offset,
            },
        }
    }
}

/// Shared compile context for one seed / one noise generator settings.
pub struct CompileContext<'a> {
    pub data: &'a VanillaData,
    pub seed: i64,
    pub legacy_random: bool,
    pub random: PositionalRandomFactory,
    pub noises: HashMap<String, Arc<dyn Noise>>,
    pub vertical: VerticalAnchors,
    cache_ids: HashMap<(u64, u64), usize>,
    next_cache_id: usize,
    compiled: HashMap<usize, Arc<dyn Sampler>>,
    pub end_island_noise: Option<Arc<SimplexNoise>>,
    random_factories: HashMap<String, PositionalRandomFactory>,
}

impl<'a> CompileContext<'a> {
    pub fn new(
        data: &'a VanillaData,
        seed: i64,
        legacy_random: bool,
        vertical: VerticalAnchors,
    ) -> Self {
        let mut root = RandomSource::new(legacy_random, seed);
        let random = root.fork_positional();
        Self {
            data,
            seed,
            legacy_random,
            random,
            noises: HashMap::new(),
            vertical,
            cache_ids: HashMap::new(),
            next_cache_id: 0,
            compiled: HashMap::new(),
            end_island_noise: None,
            random_factories: HashMap::new(),
        }
    }

    /// The root positional random factory (`RandomState.random`).
    pub fn root_positional_factory(&self) -> PositionalRandomFactory {
        self.random.clone()
    }

    /// `RandomState.getOrCreateRandomFactory(Identifier)`.
    pub fn get_or_create_random_factory(&mut self, name: &str) -> PositionalRandomFactory {
        if let Some(f) = self.random_factories.get(name) {
            return f.clone();
        }
        let mut r = self.random.from_hash_of(name);
        let f = r.fork_positional();
        self.random_factories.insert(name.to_string(), f.clone());
        f
    }

    pub fn create_noise_sampler(&mut self, noise_id: &str) -> WorldResult<Arc<dyn Noise>> {
        if let Some(n) = self.noises.get(noise_id) {
            return Ok(n.clone());
        }
        let raw = self
            .data
            .raw("noise", noise_id)
            .ok_or_else(|| WorldError::UnknownEntry {
                kind: "noise".into(),
                id: noise_id.into(),
            })?
            .clone();
        let params = parse_normal_noise_parameters(&raw)?;
        let normal = NormalNoise::new(params);
        // `RandomState$1.createNoiseSampler` special-cases the two legacy nether
        // biome noises; all others use `Noises.instantiate`.
        let noise: Arc<dyn Noise> = if noise_id == "minecraft:nether/temperature" {
            let mut r = RandomSource::legacy(self.seed);
            Arc::new(normal.create_for_legacy_nether_biome(&mut r))
        } else if noise_id == "minecraft:nether/vegetation" {
            let mut r = RandomSource::legacy(self.seed + 1);
            Arc::new(normal.create_for_legacy_nether_biome(&mut r))
        } else {
            let mut r = self.random.from_hash_of(noise_id);
            Arc::new(normal.create(&mut r))
        };
        self.noises.insert(noise_id.to_string(), noise.clone());
        Ok(noise)
    }

    fn create_random(&self, seed_name: &str) -> RandomSource {
        if self.legacy_random && seed_name == "minecraft:terrain" {
            RandomSource::legacy(self.seed)
        } else {
            self.random.from_hash_of(seed_name)
        }
    }

    fn end_island_noise(&mut self) -> Arc<SimplexNoise> {
        if let Some(n) = &self.end_island_noise {
            return n.clone();
        }
        let mut r = RandomSource::legacy(self.seed);
        r.consume_count(17292);
        let noise = Arc::new(SimplexNoise::new(&mut r, true));
        self.end_island_noise = Some(noise.clone());
        noise
    }

    pub fn compile(&mut self, df: &Arc<Df>) -> WorldResult<Arc<dyn Sampler>> {
        let key = Arc::as_ptr(df) as *const () as usize;
        if let Some(s) = self.compiled.get(&key) {
            return Ok(s.clone());
        }
        let sampler = self.compile_inner(df)?;
        self.compiled.insert(key, sampler.clone());
        Ok(sampler)
    }

    fn compile_inner(&mut self, df: &Arc<Df>) -> WorldResult<Arc<dyn Sampler>> {
        let sampler: Arc<dyn Sampler> = match df.as_ref() {
            Df::Constant(v) => Arc::new(ConstantSampler(*v)),
            Df::Noise {
                noise,
                xz_scale,
                y_scale,
                shift_x,
                shift_y,
                shift_z,
            } => {
                let n = self.create_noise_sampler(noise)?;
                let has_x = shift_x.as_ref().is_some_and(|d| !d.is_zero());
                let has_y = shift_y.as_ref().is_some_and(|d| !d.is_zero());
                let has_z = shift_z.as_ref().is_some_and(|d| !d.is_zero());
                let sx = shift_x.as_ref().map(|d| self.compile(d)).transpose()?;
                let sy = shift_y.as_ref().map(|d| self.compile(d)).transpose()?;
                let sz = shift_z.as_ref().map(|d| self.compile(d)).transpose()?;
                if !has_x && !has_y && !has_z {
                    Arc::new(NoiseSampler {
                        noise: n,
                        xz_scale: *xz_scale,
                        y_scale: *y_scale,
                    })
                } else if !has_y {
                    Arc::new(ShiftedXzNoiseSampler {
                        shift_x: sx.unwrap_or_else(|| Arc::new(ConstantSampler(0.0))),
                        shift_z: sz.unwrap_or_else(|| Arc::new(ConstantSampler(0.0))),
                        noise: n,
                        xz_scale: *xz_scale,
                        y_scale: *y_scale,
                    })
                } else {
                    Arc::new(ShiftedXyzNoiseSampler {
                        shift_x: sx.unwrap_or_else(|| Arc::new(ConstantSampler(0.0))),
                        shift_y: sy.unwrap_or_else(|| Arc::new(ConstantSampler(0.0))),
                        shift_z: sz.unwrap_or_else(|| Arc::new(ConstantSampler(0.0))),
                        noise: n,
                        xz_scale: *xz_scale,
                        y_scale: *y_scale,
                    })
                }
            }
            Df::ShiftA { noise } | Df::Shift { noise } => {
                let n = self.create_noise_sampler(noise)?;
                let y_scale = if matches!(df.as_ref(), Df::Shift { .. }) {
                    0.25
                } else {
                    0.0
                };
                Arc::new(ConstMulSampler {
                    input: Arc::new(NoiseSampler {
                        noise: n,
                        xz_scale: 0.25,
                        y_scale,
                    }),
                    factor: 4.0,
                })
            }
            Df::ShiftB { noise } => {
                let n = self.create_noise_sampler(noise)?;
                Arc::new(ShiftBSampler { noise: n })
            }
            Df::BlendAlpha => Arc::new(ConstantSampler(1.0)),
            Df::BlendOffset => Arc::new(ConstantSampler(0.0)),
            Df::Beardifier => Arc::new(ConstantSampler(0.0)),
            Df::EndOuterIslands => Arc::new(EndIslandSampler {
                island_noise: (*self.end_island_noise()).clone(),
            }),
            Df::DistanceToPoint { point, metric } => Arc::new(DistanceToPointSampler {
                point: *point,
                metric: *metric,
            }),
            Df::Gradient {
                axis,
                tiling,
                from_coordinate,
                to_coordinate,
                from_value,
                to_value,
            } => {
                let from = self.vertical.resolve(*from_coordinate);
                let mut to = self.vertical.resolve(*to_coordinate);
                if from == to {
                    to = from + 1;
                }
                let range = to - from;
                let factor = (*to_value - *from_value) / range as f32;
                Arc::new(GradientSampler {
                    axis: *axis,
                    tiling: *tiling,
                    from_coordinate: from,
                    coordinate_range: range,
                    min_coordinate: from.min(to),
                    max_coordinate: from.max(to),
                    from_value: *from_value,
                    coordinate_factor: factor,
                })
            }
            Df::OldBlendedNoise {
                xz_scale,
                y_scale,
                xz_factor,
                y_factor,
                smear_scale_multiplier,
            } => {
                let noise = BlendedNoise {
                    xz_scale: *xz_scale,
                    y_scale: *y_scale,
                    xz_factor: *xz_factor,
                    y_factor: *y_factor,
                    smear_scale_multiplier: *smear_scale_multiplier,
                };
                let mut r = self.create_random("minecraft:terrain");
                let sampler = BlendedNoiseSampler::new(&noise, &mut r);
                Arc::new(OldBlendedNoiseSampler { sampler })
            }
            Df::Unary { op, input } => Arc::new(UnarySampler {
                op: *op,
                input: self.compile(input)?,
            }),
            Df::Binary { op, left, right } => {
                let l_const = match left.as_ref() {
                    Df::Constant(v) => Some(*v),
                    _ => None,
                };
                let r_const = match right.as_ref() {
                    Df::Constant(v) => Some(*v),
                    _ => None,
                };
                Arc::new(BinarySampler {
                    op: *op,
                    left: self.compile(left)?,
                    right: self.compile(right)?,
                    left_const: l_const,
                    right_const: r_const,
                })
            }
            Df::Clamp { input, min, max } => Arc::new(ClampSampler {
                input: self.compile(input)?,
                min: *min,
                max: *max,
            }),
            Df::Lerp {
                alpha,
                first,
                second,
            } => {
                let first_const = match first.as_ref() {
                    Df::Constant(v) => Some(*v),
                    _ => None,
                };
                let second_const = match second.as_ref() {
                    Df::Constant(v) => Some(*v),
                    _ => None,
                };
                Arc::new(LerpSampler {
                    alpha: self.compile(alpha)?,
                    first: self.compile(first)?,
                    second: self.compile(second)?,
                    first_const,
                    second_const,
                })
            }
            Df::RangeChoice {
                input,
                min_inclusive,
                max_exclusive,
                when_in_range,
                when_out_of_range,
            } => Arc::new(RangeChoiceSampler {
                input: self.compile(input)?,
                min_inclusive: *min_inclusive,
                max_exclusive: *max_exclusive,
                when_in_range: self.compile(when_in_range)?,
                when_out_of_range: self.compile(when_out_of_range)?,
            }),
            Df::IntervalSelect {
                input,
                thresholds,
                functions,
            } => {
                let compiled_functions = functions
                    .iter()
                    .map(|f| self.compile(f))
                    .collect::<WorldResult<Vec<_>>>()?;
                Arc::new(IntervalSelectSampler {
                    input: self.compile(input)?,
                    thresholds: thresholds.clone(),
                    functions: compiled_functions,
                })
            }
            Df::Spline(spline) => Arc::new(SplineSampler {
                spline: self.compile_spline(spline)?,
            }),
            Df::Cache { input } => {
                let fp = fingerprint_df(input);
                let cache_id = *self.cache_ids.entry(fp).or_insert_with(|| {
                    let id = self.next_cache_id;
                    self.next_cache_id += 1;
                    id
                });
                Arc::new(CacheSampler {
                    cache_id,
                    input: self.compile(input)?,
                })
            }
            Df::Upscale { input, x, y, z } => {
                let compiled = self.compile(input)?;
                if x.mode == UpscaleMode::NearestNeighbor
                    && y.mode == UpscaleMode::NearestNeighbor
                    && z.mode == UpscaleMode::NearestNeighbor
                {
                    Arc::new(NearestNeighborUpscaleSampler {
                        input: compiled,
                        cell_size_x: x.cell_size,
                        cell_size_y: y.cell_size,
                        cell_size_z: z.cell_size,
                    })
                } else {
                    let params = UpscalerParameters {
                        mode_x: x.mode,
                        mode_y: y.mode,
                        mode_z: z.mode,
                        cell_size_x: x.cell_size,
                        cell_size_y: y.cell_size,
                        cell_size_z: z.cell_size,
                    };
                    Arc::new(UpscaleSampler {
                        input: compiled,
                        x: *x,
                        y: *y,
                        z: *z,
                        upscaler: Upscaler::new(params),
                    })
                }
            }
            Df::Slice {
                axis,
                coordinate,
                input,
            } => Arc::new(SliceSampler {
                axis: *axis,
                coordinate: *coordinate,
                input: self.compile(input)?,
            }),
            Df::FindTopSurface {
                density,
                upper_bound,
                lower_bound,
                cell_height,
            } => {
                let inner: Arc<dyn Sampler> = Arc::new(FindTopSurfaceSampler {
                    density: self.compile(density)?,
                    upper_bound: self.compile(upper_bound)?,
                    lower_bound: *lower_bound,
                    cell_height: *cell_height,
                });
                // Wrapped in SliceFunction.YSampler(sampler, 0)
                Arc::new(SliceSampler {
                    axis: Axis::Y,
                    coordinate: 0,
                    input: inner,
                })
            }
            Df::BlendDensity { input } => Arc::new(BlendDensitySampler {
                input: self.compile(input)?,
            }),
            Df::Pow { base, exponent } => Arc::new(PowSampler {
                base: self.compile(base)?,
                exponent: self.compile(exponent)?,
            }),
            Df::Round {
                input,
                multiple,
                kind,
            } => Arc::new(RoundSampler {
                input: self.compile(input)?,
                multiple: self.compile(multiple)?,
                kind: *kind,
            }),
        };
        Ok(sampler)
    }

    fn compile_spline(&mut self, spline: &CubicSpline) -> WorldResult<CompiledSpline> {
        match spline {
            CubicSpline::Constant(v) => Ok(CompiledSpline::Constant(*v)),
            CubicSpline::Multipoint { coordinate, points } => {
                let coord = self.compile(coordinate)?;
                let mut locations = Vec::with_capacity(points.len());
                let mut derivatives = Vec::with_capacity(points.len());
                let mut values = Vec::with_capacity(points.len());
                for p in points {
                    locations.push(p.location);
                    derivatives.push(p.derivative);
                    values.push(self.compile_spline(&p.value)?);
                }
                Ok(CompiledSpline::Multipoint {
                    coordinate: coord,
                    locations,
                    derivatives,
                    values,
                })
            }
        }
    }
}

/// Parses a `NormalNoise` parameters JSON (`noise/*.json`).
pub fn parse_normal_noise_parameters(
    value: &serde_json::Value,
) -> WorldResult<NormalNoiseParameters> {
    let base_amplitude = value
        .get("base_amplitude")
        .and_then(|v| v.as_f64())
        .unwrap_or(1.0);
    let base_octave = value
        .get("base_octave")
        .and_then(|v| v.as_i64())
        .ok_or_else(|| WorldError::Data("noise: missing base_octave".into()))?
        as i32;
    let octave_count = value
        .get("octave_count")
        .and_then(|v| v.as_i64())
        .unwrap_or(1) as i32;
    let normalize = match value.get("normalize") {
        None => Normalization::Enabled,
        Some(serde_json::Value::Bool(true)) => Normalization::Enabled,
        Some(serde_json::Value::Bool(false)) => Normalization::Disabled,
        Some(serde_json::Value::String(s)) if s == "legacy" => Normalization::Legacy,
        Some(other) => return Err(WorldError::Data(format!("noise: bad normalize {other}"))),
    };
    let amplitude_modifiers = value
        .get("amplitude_modifiers")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_f64()).collect())
        .unwrap_or_default();
    Ok(NormalNoiseParameters {
        base_amplitude,
        base_octave,
        octave_count,
        normalize,
        amplitude_modifiers,
    })
}

/// Structural 128-bit fingerprint of a DF tree (used for cache deduplication).
pub fn fingerprint_df(df: &Df) -> (u64, u64) {
    let mut h1: u64 = 0xcbf29ce484222325;
    let mut h2: u64 = 0x84222325cbf29ce4;
    fn rec(df: &Df, h1: &mut u64, h2: &mut u64) {
        fn f(h1: &mut u64, h2: &mut u64, v: f64) {
            let b = v.to_bits().to_le_bytes();
            for x in b {
                *h1 ^= x as u64;
                *h1 = h1.wrapping_mul(0x100000001b3);
                *h2 = h2.rotate_left(7) ^ (x as u64).wrapping_mul(0x9e3779b97f4a7c15);
                *h2 = h2.wrapping_mul(0x100000001b3);
            }
        }
        fn s(h1: &mut u64, h2: &mut u64, v: &str) {
            for x in v.bytes() {
                *h1 ^= x as u64;
                *h1 = h1.wrapping_mul(0x100000001b3);
                *h2 = h2.rotate_left(7) ^ (x as u64).wrapping_mul(0x9e3779b97f4a7c15);
                *h2 = h2.wrapping_mul(0x100000001b3);
            }
        }
        match df {
            Df::Constant(v) => {
                s(h1, h2, "c");
                f(h1, h2, *v as f64);
            }
            Df::Noise {
                noise,
                xz_scale,
                y_scale,
                shift_x,
                shift_y,
                shift_z,
            } => {
                s(h1, h2, "n");
                s(h1, h2, noise);
                f(h1, h2, *xz_scale);
                f(h1, h2, *y_scale);
                for c in [shift_x, shift_y, shift_z] {
                    match c {
                        Some(d) => rec(d, h1, h2),
                        None => s(h1, h2, "-"),
                    }
                }
            }
            Df::ShiftA { noise } => {
                s(h1, h2, "sa");
                s(h1, h2, noise);
            }
            Df::ShiftB { noise } => {
                s(h1, h2, "sb");
                s(h1, h2, noise);
            }
            Df::Shift { noise } => {
                s(h1, h2, "sh");
                s(h1, h2, noise);
            }
            Df::BlendAlpha => s(h1, h2, "ba"),
            Df::BlendOffset => s(h1, h2, "bo"),
            Df::Beardifier => s(h1, h2, "bd"),
            Df::EndOuterIslands => s(h1, h2, "ei"),
            Df::DistanceToPoint { point, metric } => {
                s(h1, h2, "dp");
                s(h1, h2, &format!("{point:?}{metric:?}"));
            }
            Df::Gradient {
                axis,
                tiling,
                from_coordinate,
                to_coordinate,
                from_value,
                to_value,
            } => {
                s(h1, h2, "g");
                s(
                    h1,
                    h2,
                    &format!("{axis:?}{tiling:?}{from_coordinate:?}{to_coordinate:?}"),
                );
                f(h1, h2, *from_value as f64);
                f(h1, h2, *to_value as f64);
            }
            Df::OldBlendedNoise {
                xz_scale,
                y_scale,
                xz_factor,
                y_factor,
                smear_scale_multiplier,
            } => {
                s(h1, h2, "obn");
                for v in [
                    xz_scale,
                    y_scale,
                    xz_factor,
                    y_factor,
                    smear_scale_multiplier,
                ] {
                    f(h1, h2, *v);
                }
            }
            Df::Unary { op, input } => {
                s(h1, h2, "u");
                s(h1, h2, &format!("{op:?}"));
                rec(input, h1, h2);
            }
            Df::Binary { op, left, right } => {
                s(h1, h2, "b");
                s(h1, h2, &format!("{op:?}"));
                rec(left, h1, h2);
                rec(right, h1, h2);
            }
            Df::Clamp { input, min, max } => {
                s(h1, h2, "cl");
                rec(input, h1, h2);
                f(h1, h2, *min as f64);
                f(h1, h2, *max as f64);
            }
            Df::Lerp {
                alpha,
                first,
                second,
            } => {
                s(h1, h2, "le");
                rec(alpha, h1, h2);
                rec(first, h1, h2);
                rec(second, h1, h2);
            }
            Df::RangeChoice {
                input,
                min_inclusive,
                max_exclusive,
                when_in_range,
                when_out_of_range,
            } => {
                s(h1, h2, "rc");
                rec(input, h1, h2);
                f(h1, h2, *min_inclusive as f64);
                f(h1, h2, *max_exclusive as f64);
                rec(when_in_range, h1, h2);
                rec(when_out_of_range, h1, h2);
            }
            Df::IntervalSelect {
                input,
                thresholds,
                functions,
            } => {
                s(h1, h2, "is");
                rec(input, h1, h2);
                for t in thresholds {
                    f(h1, h2, *t as f64);
                }
                for func in functions {
                    rec(func, h1, h2);
                }
            }
            Df::Spline(spline) => {
                fn hash_spline(node: &CubicSpline, h1: &mut u64, h2: &mut u64) {
                    match node {
                        CubicSpline::Constant(v) => {
                            s(h1, h2, "sc");
                            f(h1, h2, *v as f64);
                        }
                        CubicSpline::Multipoint { coordinate, points } => {
                            s(h1, h2, "sm");
                            rec(coordinate, h1, h2);
                            for p in points {
                                f(h1, h2, p.location as f64);
                                f(h1, h2, p.derivative as f64);
                                hash_spline(&p.value, h1, h2);
                            }
                        }
                    }
                }
                hash_spline(spline, h1, h2);
            }
            Df::Cache { input } => {
                s(h1, h2, "ca");
                rec(input, h1, h2);
            }
            Df::Upscale { input, x, y, z } => {
                s(h1, h2, "up");
                rec(input, h1, h2);
                s(h1, h2, &format!("{x:?}{y:?}{z:?}"));
            }
            Df::Slice {
                axis,
                coordinate,
                input,
            } => {
                s(h1, h2, "sl");
                s(h1, h2, &format!("{axis:?}{coordinate}"));
                rec(input, h1, h2);
            }
            Df::FindTopSurface {
                density,
                upper_bound,
                lower_bound,
                cell_height,
            } => {
                s(h1, h2, "ft");
                rec(density, h1, h2);
                rec(upper_bound, h1, h2);
                s(h1, h2, &format!("{lower_bound}/{cell_height}"));
            }
            Df::BlendDensity { input } => {
                s(h1, h2, "bld");
                rec(input, h1, h2);
            }
            Df::Pow { base, exponent } => {
                s(h1, h2, "pw");
                rec(base, h1, h2);
                rec(exponent, h1, h2);
            }
            Df::Round {
                input,
                multiple,
                kind,
            } => {
                s(h1, h2, "rd");
                s(h1, h2, &format!("{kind:?}"));
                rec(input, h1, h2);
                rec(multiple, h1, h2);
            }
        }
    }
    rec(df, &mut h1, &mut h2);
    (h1, h2)
}
