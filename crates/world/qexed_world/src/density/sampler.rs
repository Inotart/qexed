//! Compiled density function samplers (26.4.1 semantics).

use std::collections::HashMap;
use std::fmt::Debug;
use std::sync::Arc;

use crate::data::VanillaData;
use crate::density::ast::*;
use crate::density::upscale::{
    AxisPlan, Upscaler, UpscalerParameters, linear_484_cell_volume, plan_upsample,
};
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
    /// Reusable scratch buffers for volume sampling temporaries.
    scratch: Vec<Vec<f32>>,
}

#[derive(Debug, Default, Clone)]
struct CacheCell {
    volume: Option<DensityVolume>,
    buffer: Vec<f32>,
    value_key: i64,
    value: f32,
    /// `LinearLattice` grid currently held in `buffer` (`(gx, gz)` block origin).
    lattice_ready: bool,
    lattice_grid_x: i32,
    lattice_grid_z: i32,
    /// Per-column interpolation cache for the current `(x, z, y_cell)`.
    lc_valid: bool,
    lc_x: i32,
    lc_z: i32,
    lc_iy: i32,
    lc_b0: f32,
    lc_b1: f32,
}

impl SamplerContext {
    pub fn new() -> Self {
        Self::default()
    }

    #[inline]
    fn take_buf(&mut self, n: usize) -> Vec<f32> {
        let mut buf = self.scratch.pop().unwrap_or_default();
        // Pooled buffers are reused: always return a zero-filled buffer because
        // noise `add_to_volume` implementations accumulate into it.
        buf.clear();
        buf.resize(n, 0.0);
        buf
    }

    #[inline]
    fn give_buf(&mut self, buf: Vec<f32>) {
        if self.scratch.len() < 16 {
            self.scratch.push(buf);
        }
    }

    fn ensure_cell(&mut self, id: usize) -> &mut CacheCell {
        if self.cells.len() <= id {
            self.cells.resize_with(id + 1, || CacheCell {
                value: f32::NAN,
                ..Default::default()
            });
        }
        &mut self.cells[id]
    }

    fn cached_volume(
        &mut self,
        cache_id: usize,
        input: &dyn Sampler,
        volume: &DensityVolume,
    ) -> &[f32] {
        let size = volume.size();
        let hit = match self.cells.get(cache_id) {
            Some(cell) => cell.volume == Some(*volume) && cell.buffer.len() == size,
            None => false,
        };
        if !hit {
            let cell = self.ensure_cell(cache_id);
            let mut buffer = std::mem::take(&mut cell.buffer);
            buffer.clear();
            buffer.resize(size, 0.0);
            input.sample_volume(self, &mut buffer, volume);
            let cell = self.ensure_cell(cache_id);
            cell.volume = Some(*volume);
            cell.buffer = buffer;
        }
        &self.cells[cache_id].buffer
    }

    fn sample_value_cached(
        &mut self,
        cache_id: usize,
        input: &dyn Sampler,
        x: i32,
        y: i32,
        z: i32,
    ) -> f32 {
        let key = if input.is_y_independent() {
            block_pos_as_long(x, 0, z)
        } else {
            block_pos_as_long(x, y, z)
        };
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
    let min = if a < b { a } else { b };
    if a.is_nan() | b.is_nan() {
        f32::NAN
    } else {
        min
    }
}

#[inline]
fn java_max_f(a: f32, b: f32) -> f32 {
    let max = if a > b { a } else { b };
    if a.is_nan() | b.is_nan() {
        f32::NAN
    } else {
        max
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

#[inline]
fn const_f32(df: &Df) -> Option<f32> {
    match df {
        Df::Constant(v) => Some(*v),
        _ => None,
    }
}

#[inline]
fn cache_inner(df: &Arc<Df>) -> &Arc<Df> {
    match df.as_ref() {
        Df::Cache { input } => input,
        _ => df,
    }
}

/// A compiled density function sampler.
pub trait Sampler: Send + Sync + Debug {
    fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume);

    fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32;

    /// True when `sample_value` ignores the Y coordinate. Used to widen scalar
    /// cache keys so column probes (e.g. `find_top_surface`) reuse 2D results.
    fn is_y_independent(&self) -> bool {
        false
    }

    /// Returns the inner upscale sampler when this sampler is (or directly
    /// forwards to) an `UpscaleSampler`, allowing fused block interpolation.
    fn as_upscale_sampler(&self) -> Option<&UpscaleSampler> {
        None
    }

    /// Returns the fused cave-noodle sampler when this is one, allowing the
    /// final-density pass to combine directly without an intermediate buffer.
    fn as_noodle_fused(&self) -> Option<&NoodleFused> {
        None
    }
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
        if self.y_scale == 0.0 && volume.size_y > 1 {
            let plane = DensityVolume { size_y: 1, ..*volume };
            let n = plane.size();
            out[..n].fill(0.0);
            self.noise.add_to_volume(&mut out[..n], &plane, self.xz_scale, 0.0, 1.0);
            let height = volume.stride_z();
            for i in (0..n).rev() {
                let value = out[i];
                out[i * height..(i + 1) * height].fill(value);
            }
            return;
        }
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
        let mut shift_z_buf = ctx.take_buf(n);
        self.shift_z.sample_volume(ctx, &mut shift_z_buf, volume);
        let mut index = 0usize;
        for ix in 0..volume.size_x {
            let base_x = volume.block_x(ix) as f64 * self.xz_scale;
            for iz in 0..volume.size_z {
                let base_z = volume.block_z(iz) as f64 * self.xz_scale;
                // A zero Y scale alone is insufficient: data packs may provide
                // Y-dependent shifts. Only broadcast identical inputs.
                let end = index + volume.size_y as usize;
                if self.y_scale == 0.0 && volume.size_y > 1
                    && out[index..end].iter().all(|v| v.to_bits() == out[index].to_bits())
                    && shift_z_buf[index..end].iter().all(|v| v.to_bits() == shift_z_buf[index].to_bits()) {
                    let value = self.noise.get(base_x + out[index] as f64, 0.0, base_z + shift_z_buf[index] as f64);
                    out[index..end].fill(value);
                    index = end;
                    continue;
                }
                for iy in 0..volume.size_y {
                    let nx = base_x + out[index] as f64;
                    let ny = volume.block_y(iy) as f64 * self.y_scale;
                    let nz = base_z + shift_z_buf[index] as f64;
                    out[index] = self.noise.get(nx, ny, nz);
                    index += 1;
                }
            }
        }
        ctx.give_buf(shift_z_buf);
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
        let mut shift_y_buf = ctx.take_buf(n);
        self.shift_y.sample_volume(ctx, &mut shift_y_buf, volume);
        let mut shift_z_buf = ctx.take_buf(n);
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
        ctx.give_buf(shift_y_buf);
        ctx.give_buf(shift_z_buf);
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
    fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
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
        let mut buffer = ctx.take_buf(transposed.size());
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
        ctx.give_buf(buffer);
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
    fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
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
        let mut first = ctx.take_buf(n);
        s.min_limit_noise
            .add_to_volume(&mut first, volume, s.xz_multiplier, s.y_multiplier, 1.0);
        let mut second = ctx.take_buf(n);
        s.max_limit_noise
            .add_to_volume(&mut second, volume, s.xz_multiplier, s.y_multiplier, 1.0);
        for ((o, &f), &sec) in out[..n].iter_mut().zip(&first[..n]).zip(&second[..n]) {
            let alpha = *o;
            *o = if alpha == 0.0 {
                f
            } else if alpha == 1.0 {
                sec
            } else {
                lerp_f(alpha, f, sec)
            };
        }
        ctx.give_buf(first);
        ctx.give_buf(second);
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

    fn apply_assign(&self, out: &mut [f32], right: &[f32]) {
        match self.op {
            BinaryOp::Add => {
                for (o, &r) in out.iter_mut().zip(right) {
                    *o += r;
                }
            }
            BinaryOp::Sub => {
                for (o, &r) in out.iter_mut().zip(right) {
                    *o -= r;
                }
            }
            BinaryOp::Mul => {
                for (o, &r) in out.iter_mut().zip(right) {
                    *o *= r;
                }
            }
            BinaryOp::Div => {
                for (o, &r) in out.iter_mut().zip(right) {
                    let l = *o;
                    *o = if l == 0.0 { 0.0 } else { l / r };
                }
            }
            BinaryOp::Min => {
                for (o, &r) in out.iter_mut().zip(right) {
                    *o = java_min_f(*o, r);
                }
            }
            BinaryOp::Max => {
                for (o, &r) in out.iter_mut().zip(right) {
                    *o = java_max_f(*o, r);
                }
            }
        }
    }

    fn apply_left_const(&self, out: &mut [f32], lc: f32) {
        match self.op {
            BinaryOp::Add => {
                for o in out.iter_mut() {
                    *o = lc + *o;
                }
            }
            BinaryOp::Sub => {
                for o in out.iter_mut() {
                    *o = lc - *o;
                }
            }
            BinaryOp::Mul => {
                for o in out.iter_mut() {
                    *o = lc * *o;
                }
            }
            BinaryOp::Div => {
                for o in out.iter_mut() {
                    *o = lc / *o;
                }
            }
            BinaryOp::Min => {
                for o in out.iter_mut() {
                    *o = java_min_f(lc, *o);
                }
            }
            BinaryOp::Max => {
                for o in out.iter_mut() {
                    *o = java_max_f(lc, *o);
                }
            }
        }
    }

    fn apply_right_const(&self, out: &mut [f32], rc: f32) {
        match self.op {
            BinaryOp::Add => {
                for o in out.iter_mut() {
                    *o += rc;
                }
            }
            BinaryOp::Sub => {
                for o in out.iter_mut() {
                    *o -= rc;
                }
            }
            BinaryOp::Mul => {
                for o in out.iter_mut() {
                    *o *= rc;
                }
            }
            BinaryOp::Div => {
                let inv = 1.0f32 / rc;
                for o in out.iter_mut() {
                    *o *= inv;
                }
            }
            BinaryOp::Min => {
                for o in out.iter_mut() {
                    *o = java_min_f(*o, rc);
                }
            }
            BinaryOp::Max => {
                for o in out.iter_mut() {
                    *o = java_max_f(*o, rc);
                }
            }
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
                let out = &mut out[..n];
                match self.op {
                    BinaryOp::Add => out.fill(lc + rc),
                    BinaryOp::Sub => out.fill(lc - rc),
                    BinaryOp::Mul => out.fill(lc * rc),
                    BinaryOp::Div => out.fill(lc * (1.0f32 / rc)),
                    BinaryOp::Min => out.fill(java_min_f(lc, rc)),
                    BinaryOp::Max => out.fill(java_max_f(lc, rc)),
                }
            }
            (Some(lc), None) => {
                let out = &mut out[..n];
                self.right.sample_volume(ctx, out, volume);
                self.apply_left_const(out, lc);
            }
            (None, Some(rc)) => {
                let out = &mut out[..n];
                self.left.sample_volume(ctx, out, volume);
                self.apply_right_const(out, rc);
            }
            (None, None) => {
                let out = &mut out[..n];
                self.left.sample_volume(ctx, out, volume);
                let mut right = ctx.take_buf(n);
                self.right.sample_volume(ctx, &mut right, volume);
                self.apply_assign(out, &right[..n]);
                ctx.give_buf(right);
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
        let min = self.min;
        let max = self.max;
        for v in &mut out[..n] {
            *v = java_clamp_f(*v, min, max);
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
        let mut first = ctx.take_buf(n);
        match self.first_const {
            Some(c) => first.fill(c),
            None => self.first.sample_volume(ctx, &mut first, volume),
        }
        let mut second = ctx.take_buf(n);
        match self.second_const {
            Some(c) => second.fill(c),
            None => self.second.sample_volume(ctx, &mut second, volume),
        }
        for ((o, &f), &sec) in out[..n].iter_mut().zip(&first[..n]).zip(&second[..n]) {
            let a = *o;
            *o = if a == 0.0 {
                f
            } else if a == 1.0 {
                sec
            } else {
                lerp_f(a, f, sec)
            };
        }
        ctx.give_buf(first);
        ctx.give_buf(second);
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
    pub in_const: Option<f32>,
    pub out_const: Option<f32>,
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
        let mut input = ctx.take_buf(n);
        self.input.sample_volume(ctx, &mut input, volume);
        let mut any_in = false;
        let mut any_out = false;
        for &v in &input[..n] {
            if self.is_in_range(v) {
                any_in = true;
            } else {
                any_out = true;
            }
            if any_in && any_out {
                break;
            }
        }
        if any_in && !any_out {
            match self.in_const {
                Some(c) => out[..n].fill(c),
                None => self.when_in_range.sample_volume(ctx, out, volume),
            }
        } else if any_out && !any_in {
            match self.out_const {
                Some(c) => out[..n].fill(c),
                None => self.when_out_of_range.sample_volume(ctx, out, volume),
            }
        } else {
            // Sample the in-range branch into `out` and the out-of-range branch
            // into a scratch buffer, then merge in place.
            match self.in_const {
                Some(c) => out[..n].fill(c),
                None => self.when_in_range.sample_volume(ctx, out, volume),
            }
            let mut alt = ctx.take_buf(n);
            match self.out_const {
                Some(c) => alt[..n].fill(c),
                None => self.when_out_of_range.sample_volume(ctx, &mut alt, volume),
            }
            let min_inclusive = self.min_inclusive;
            let max_exclusive = self.max_exclusive;
            let alt_slice = &alt[..n];
            for (i, (o, &inp)) in out[..n].iter_mut().zip(&input[..n]).enumerate() {
                if !(inp >= min_inclusive && inp < max_exclusive) {
                    *o = alt_slice[i];
                }
            }
            ctx.give_buf(alt);
        }
        ctx.give_buf(input);
    }
    fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        let input = self.input.sample_value(ctx, x, y, z);
        if self.is_in_range(input) {
            match self.in_const {
                Some(c) => c,
                None => self.when_in_range.sample_value(ctx, x, y, z),
            }
        } else {
            match self.out_const {
                Some(c) => c,
                None => self.when_out_of_range.sample_value(ctx, x, y, z),
            }
        }
    }
}

#[derive(Debug)]
pub struct IntervalSelectSampler {
    pub input: Arc<dyn Sampler>,
    pub thresholds: Vec<f32>,
    pub functions: Vec<Arc<dyn Sampler>>,
}

#[derive(Debug, Clone)]
struct FusedUpscaleInput {
    input: Arc<dyn Sampler>,
    x: UpscaleAxis,
    y: UpscaleAxis,
    z: UpscaleAxis,
}

struct FusedCells {
    cell_volume: DensityVolume,
    /// `[input, thickness, ridge_a, ridge_b]` cell lattices.
    data: [Vec<f32>; 4],
}

#[inline(always)]
fn linear_at(
    arr: &[f32],
    i: usize,
    sx: usize,
    sz: usize,
    one_minus_ax: f32,
    ax: f32,
    one_minus_az: f32,
    az: f32,
) -> f32 {
    let low = one_minus_ax * arr[i] + ax * arr[i + sx];
    let high = one_minus_ax * arr[i + sz] + ax * arr[i + sx + sz];
    one_minus_az * low + az * high
}

fn release_fused_cells(ctx: &mut SamplerContext, cells: FusedCells) {
    for buf in cells.data {
        ctx.give_buf(buf);
    }
}

/// Fused `overworld/final_density`:
/// `add(min(squeeze(main_upscale), noodle), beardifier)` with a constant-zero
/// beardifier. Evaluates squeeze/min/add in one pass over the volume.
#[derive(Debug)]
pub struct FinalDensityFused {
    pub main: Arc<dyn Sampler>,
    pub noodle: Arc<dyn Sampler>,
}

impl FinalDensityFused {
    #[inline]
    fn combine(main_value: f32, noodle_value: f32) -> f32 {
        let c = java_clamp_f(main_value, -1.0, 1.0);
        let squeezed = c / 2.0 - (c * c * c) / 24.0;
        java_min_f(squeezed, noodle_value) + 0.0
    }

    fn write_fused(
        &self,
        out: &mut [f32],
        volume: &DensityVolume,
        cell_volume: &DensityVolume,
        main_cell: &[f32],
        cells: &FusedCells,
    ) {
        let sx = cell_volume.stride_x();
        let sz = cell_volume.stride_z();
        let size_y = volume.size_y as usize;
        let noodle = self.noodle.as_noodle_fused().unwrap();
        let min_inclusive = noodle.min_inclusive;
        let max_exclusive = noodle.max_exclusive;
        let in_const = noodle.in_const;
        let mul_const = noodle.mul_const;
        let [input, thickness, a, b] = &cells.data;
        for x in 0..volume.size_x {
            let ax = (x & 3) as f32 * 0.25;
            let one_minus_ax = 1.0 - ax;
            for z in 0..volume.size_z {
                let az = (z & 3) as f32 * 0.25;
                let one_minus_az = 1.0 - az;
                let base = cell_volume.index_unchecked(x / 4, 0, z / 4);
                let start = volume.index_unchecked(x, 0, z);
                let mut first_m = linear_at(
                    main_cell, base, sx, sz, one_minus_ax, ax, one_minus_az, az,
                );
                let mut first_in = linear_at(
                    input, base, sx, sz, one_minus_ax, ax, one_minus_az, az,
                );
                let mut first_t = linear_at(
                    thickness, base, sx, sz, one_minus_ax, ax, one_minus_az, az,
                );
                let mut first_a =
                    linear_at(a, base, sx, sz, one_minus_ax, ax, one_minus_az, az);
                let mut first_b =
                    linear_at(b, base, sx, sz, one_minus_ax, ax, one_minus_az, az);
                let column = &mut out[start..start + size_y];
                for (gy, group) in column.chunks_exact_mut(8).enumerate() {
                    let next = base + gy + 1;
                    let next_m = linear_at(
                        main_cell, next, sx, sz, one_minus_ax, ax, one_minus_az, az,
                    );
                    let next_in = linear_at(
                        input, next, sx, sz, one_minus_ax, ax, one_minus_az, az,
                    );
                    let next_t = linear_at(
                        thickness, next, sx, sz, one_minus_ax, ax, one_minus_az, az,
                    );
                    let next_a =
                        linear_at(a, next, sx, sz, one_minus_ax, ax, one_minus_az, az);
                    let next_b =
                        linear_at(b, next, sx, sz, one_minus_ax, ax, one_minus_az, az);
                    let step_m = (next_m - first_m) * 0.125;
                    let step_in = (next_in - first_in) * 0.125;
                    let step_t = (next_t - first_t) * 0.125;
                    let step_a = (next_a - first_a) * 0.125;
                    let step_b = (next_b - first_b) * 0.125;
                    for (k, slot) in group.iter_mut().enumerate() {
                        let kf = k as f32;
                        let main_value = first_m + step_m * kf;
                        let in_value = first_in + step_in * kf;
                        let t_value = first_t + step_t * kf;
                        let a_value = first_a + step_a * kf;
                        let b_value = first_b + step_b * kf;
                        let noodle_value = if in_value >= min_inclusive && in_value < max_exclusive
                        {
                            in_const
                        } else {
                            let m = java_max_f(a_value.abs(), b_value.abs());
                            t_value + m * mul_const
                        };
                        *slot = Self::combine(main_value, noodle_value);
                    }
                    first_m = next_m;
                    first_in = next_in;
                    first_t = next_t;
                    first_a = next_a;
                    first_b = next_b;
                }
            }
        }
    }
}

impl Sampler for FinalDensityFused {
    fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        let n = volume.size();
        // Fully fused path: main upscale and noodle upscales all share the
        // same 4/8/4 linear cell lattice. Sample the five cell grids once and
        // emit the final density directly, avoiding 5 full-volume buffers.
        if let Some(noodle) = self.noodle.as_noodle_fused() {
            if let Some(main_up) = self.main.as_upscale_sampler() {
                if let (Some(noodle_cv), Some(main_cv)) = (
                    noodle.fused_cell_volume(volume),
                    linear_484_cell_volume(volume, main_up.x, main_up.y, main_up.z),
                ) {
                    if noodle_cv == main_cv {
                        let cell_volume = main_cv;
                        let nc = cell_volume.size();
                        let mut main_cell = ctx.take_buf(nc);
                        main_up
                            .input
                            .sample_volume(ctx, &mut main_cell, &cell_volume);
                        let cells = noodle.sample_fused_cells_at(ctx, &cell_volume);
                        self.write_fused(
                            &mut out[..n],
                            volume,
                            &cell_volume,
                            &main_cell[..nc],
                            &cells,
                        );
                        ctx.give_buf(main_cell);
                        release_fused_cells(ctx, cells);
                        return;
                    }
                }
            }
        }
        self.main.sample_volume(ctx, out, volume);
        if let Some(noodle) = self.noodle.as_noodle_fused() {
            if let Some(cells) = noodle.sample_fused_cells(ctx, volume) {
                noodle.write_fused::<true>(&mut out[..n], volume, &cells);
                release_fused_cells(ctx, cells);
                return;
            }
        }
        let mut noodle = ctx.take_buf(n);
        self.noodle.sample_volume(ctx, &mut noodle, volume);
        let out_slice = &mut out[..n];
        let noodle_slice = &noodle[..n];
        for i in 0..n {
            out_slice[i] = Self::combine(out_slice[i], noodle_slice[i]);
        }
        ctx.give_buf(noodle);
    }
    fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        let m = self.main.sample_value(ctx, x, y, z);
        let n = self.noodle.sample_value(ctx, x, y, z);
        Self::combine(m, n)
    }
}

/// Fused `overworld/caves/noodle`:
/// `range_choice(upscale(noise), [min, max), const, add(
///     upscale(thickness), mul(max(abs(upscale(a)), abs(upscale(b))), k)))`.
/// Combines the out-of-range branch and the range choice merge into one pass.
#[derive(Debug)]
pub struct NoodleFused {
    pub input: Arc<dyn Sampler>,
    pub thickness: Arc<dyn Sampler>,
    pub ridge_a: Arc<dyn Sampler>,
    pub ridge_b: Arc<dyn Sampler>,
    pub min_inclusive: f32,
    pub max_exclusive: f32,
    pub in_const: f32,
    pub mul_const: f32,
    fused_upscale_inputs: Option<[FusedUpscaleInput; 4]>,
}

impl NoodleFused {
    #[inline]
    fn out_value(&self, thickness: f32, a: f32, b: f32) -> f32 {
        let m = java_max_f(a.abs(), b.abs());
        thickness + m * self.mul_const
    }

    fn fused_cell_volume(&self, volume: &DensityVolume) -> Option<DensityVolume> {
        let inputs = self.fused_upscale_inputs.as_ref()?;
        let cell_volume =
            linear_484_cell_volume(volume, inputs[0].x, inputs[0].y, inputs[0].z)?;
        for input in &inputs[1..] {
            if linear_484_cell_volume(volume, input.x, input.y, input.z)? != cell_volume {
                return None;
            }
        }
        Some(cell_volume)
    }

    fn sample_fused_cells_at(
        &self,
        ctx: &mut SamplerContext,
        cell_volume: &DensityVolume,
    ) -> FusedCells {
        let inputs = self.fused_upscale_inputs.as_ref().unwrap();
        let n = cell_volume.size();
        let mut input = ctx.take_buf(n);
        let mut thickness = ctx.take_buf(n);
        let mut a = ctx.take_buf(n);
        let mut b = ctx.take_buf(n);
        inputs[0]
            .input
            .sample_volume(ctx, &mut input, cell_volume);
        inputs[1]
            .input
            .sample_volume(ctx, &mut thickness, cell_volume);
        inputs[2].input.sample_volume(ctx, &mut a, cell_volume);
        inputs[3].input.sample_volume(ctx, &mut b, cell_volume);
        FusedCells {
            cell_volume: *cell_volume,
            data: [input, thickness, a, b],
        }
    }

    fn sample_fused_cells(
        &self,
        ctx: &mut SamplerContext,
        volume: &DensityVolume,
    ) -> Option<FusedCells> {
        let cell_volume = self.fused_cell_volume(volume)?;
        Some(self.sample_fused_cells_at(ctx, &cell_volume))
    }

    fn write_fused<const COMBINE: bool>(
        &self,
        out: &mut [f32],
        volume: &DensityVolume,
        cells: &FusedCells,
    ) {
        let cell_volume = &cells.cell_volume;
        let sx = cell_volume.stride_x();
        let sz = cell_volume.stride_z();
        let size_y = volume.size_y as usize;
        let min_inclusive = self.min_inclusive;
        let max_exclusive = self.max_exclusive;
        let in_const = self.in_const;
        let mul_const = self.mul_const;
        let [input, thickness, a, b] = &cells.data;
        for x in 0..volume.size_x {
            let ax = (x & 3) as f32 * 0.25;
            let one_minus_ax = 1.0 - ax;
            for z in 0..volume.size_z {
                let az = (z & 3) as f32 * 0.25;
                let one_minus_az = 1.0 - az;
                let base = cell_volume.index_unchecked(x / 4, 0, z / 4);
                let start = volume.index_unchecked(x, 0, z);
                let mut first_in = linear_at(
                    input, base, sx, sz, one_minus_ax, ax, one_minus_az, az,
                );
                let mut first_t = linear_at(
                    thickness, base, sx, sz, one_minus_ax, ax, one_minus_az, az,
                );
                let mut first_a =
                    linear_at(a, base, sx, sz, one_minus_ax, ax, one_minus_az, az);
                let mut first_b =
                    linear_at(b, base, sx, sz, one_minus_ax, ax, one_minus_az, az);
                let column = &mut out[start..start + size_y];
                for (gy, group) in column.chunks_exact_mut(8).enumerate() {
                    let next = base + gy + 1;
                    let next_in = linear_at(
                        input, next, sx, sz, one_minus_ax, ax, one_minus_az, az,
                    );
                    let next_t = linear_at(
                        thickness, next, sx, sz, one_minus_ax, ax, one_minus_az, az,
                    );
                    let next_a =
                        linear_at(a, next, sx, sz, one_minus_ax, ax, one_minus_az, az);
                    let next_b =
                        linear_at(b, next, sx, sz, one_minus_ax, ax, one_minus_az, az);
                    let step_in = (next_in - first_in) * 0.125;
                    let step_t = (next_t - first_t) * 0.125;
                    let step_a = (next_a - first_a) * 0.125;
                    let step_b = (next_b - first_b) * 0.125;
                    for (k, slot) in group.iter_mut().enumerate() {
                        let kf = k as f32;
                        let in_value = first_in + step_in * kf;
                        let noodle_value = if in_value >= min_inclusive && in_value < max_exclusive
                        {
                            in_const
                        } else {
                            let t_value = first_t + step_t * kf;
                            let a_value = first_a + step_a * kf;
                            let b_value = first_b + step_b * kf;
                            let m = java_max_f(a_value.abs(), b_value.abs());
                            t_value + m * mul_const
                        };
                        if COMBINE {
                            *slot = FinalDensityFused::combine(*slot, noodle_value);
                        } else {
                            *slot = noodle_value;
                        }
                    }
                    first_in = next_in;
                    first_t = next_t;
                    first_a = next_a;
                    first_b = next_b;
                }
            }
        }
    }
}

impl Sampler for NoodleFused {
    fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        let n = volume.size();
        if let Some(cells) = self.sample_fused_cells(ctx, volume) {
            self.write_fused::<false>(&mut out[..n], volume, &cells);
            release_fused_cells(ctx, cells);
            return;
        }
        let mut input = ctx.take_buf(n);
        self.input.sample_volume(ctx, &mut input, volume);
        let min_inclusive = self.min_inclusive;
        let max_exclusive = self.max_exclusive;
        let mut any_in = false;
        let mut any_out = false;
        for &v in &input[..n] {
            if v >= min_inclusive && v < max_exclusive {
                any_in = true;
            } else {
                any_out = true;
            }
            if any_in && any_out {
                break;
            }
        }
        if any_in && !any_out {
            out[..n].fill(self.in_const);
        } else {
            let mut thickness = ctx.take_buf(n);
            self.thickness.sample_volume(ctx, &mut thickness, volume);
            let mut a = ctx.take_buf(n);
            self.ridge_a.sample_volume(ctx, &mut a, volume);
            let mut b = ctx.take_buf(n);
            self.ridge_b.sample_volume(ctx, &mut b, volume);
            let t = &thickness[..n];
            let a_s = &a[..n];
            let b_s = &b[..n];
            if any_in {
                let inp = &input[..n];
                for i in 0..n {
                    let v = inp[i];
                    if v >= min_inclusive && v < max_exclusive {
                        out[i] = self.in_const;
                    } else {
                        let m = java_max_f(a_s[i].abs(), b_s[i].abs());
                        out[i] = t[i] + m * self.mul_const;
                    }
                }
            } else {
                for i in 0..n {
                    let m = java_max_f(a_s[i].abs(), b_s[i].abs());
                    out[i] = t[i] + m * self.mul_const;
                }
            }
            ctx.give_buf(thickness);
            ctx.give_buf(a);
            ctx.give_buf(b);
        }
        ctx.give_buf(input);
    }
    fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        let inp = self.input.sample_value(ctx, x, y, z);
        if inp >= self.min_inclusive && inp < self.max_exclusive {
            return self.in_const;
        }
        let thickness = self.thickness.sample_value(ctx, x, y, z);
        let a = self.ridge_a.sample_value(ctx, x, y, z);
        let b = self.ridge_b.sample_value(ctx, x, y, z);
        self.out_value(thickness, a, b)
    }
    fn as_noodle_fused(&self) -> Option<&NoodleFused> {
        Some(self)
    }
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
        let mut input = ctx.take_buf(n);
        self.input.sample_volume(ctx, &mut input, volume);
        let count = self.functions.len();
        let mut seen = vec![false; count];
        let mut used = 0usize;
        let mut first_idx = 0usize;
        for &v in &input[..n] {
            let idx = self.select(v);
            first_idx = idx;
            if !seen[idx] {
                seen[idx] = true;
                used += 1;
            }
        }
        if used == 1 {
            self.functions[first_idx].sample_volume(ctx, out, volume);
        } else if used == count {
            // Every interval is represented: sample each function once and merge.
            let mut buffers: Vec<Vec<f32>> = Vec::with_capacity(count);
            for f in &self.functions {
                let mut b = ctx.take_buf(n);
                f.sample_volume(ctx, &mut b, volume);
                buffers.push(b);
            }
            for i in 0..n {
                out[i] = buffers[self.select(input[i])][i];
            }
            for b in buffers {
                ctx.give_buf(b);
            }
        } else {
            let mut buffers: Vec<Option<Vec<f32>>> = (0..count).map(|_| None).collect();
            for i in 0..count {
                if seen[i] {
                    let mut b = ctx.take_buf(n);
                    self.functions[i].sample_volume(ctx, &mut b, volume);
                    buffers[i] = Some(b);
                }
            }
            for i in 0..n {
                let idx = self.select(input[i]);
                out[i] = buffers[idx].as_ref().unwrap()[i];
            }
            for b in buffers.into_iter().flatten() {
                ctx.give_buf(b);
            }
        }
        ctx.give_buf(input);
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

    fn sample_at(
        &self,
        coords: &[Arc<dyn Sampler>],
        coordinate_values: &[Vec<f32>],
        index: usize,
    ) -> f32 {
        match self {
            CompiledSpline::Constant(v) => *v,
            CompiledSpline::Multipoint {
                coordinate,
                locations,
                derivatives,
                values,
            } => {
                let key = Arc::as_ptr(coordinate) as *const () as usize;
                let pos = coords
                    .iter()
                    .position(|c| Arc::as_ptr(c) as *const () as usize == key)
                    .unwrap();
                let input = coordinate_values[pos][index];
                if input.is_nan() {
                    return f32::NAN;
                }
                let last = locations.len() - 1;
                if input <= locations[0] {
                    let v = values[0].sample_at(coords, coordinate_values, index);
                    return Self::linear_extend(input, locations, v, derivatives, 0);
                }
                if input >= locations[last] {
                    let v = values[last].sample_at(coords, coordinate_values, index);
                    return Self::linear_extend(input, locations, v, derivatives, last);
                }
                let mut i2 = 1usize;
                while i2 < locations.len() - 1 && !(input < locations[i2]) {
                    i2 += 1;
                }
                let i1 = i2 - 1;
                let x1 = locations[i1];
                let x2 = locations[i2];
                let y1 = values[i1].sample_at(coords, coordinate_values, index);
                let y2 = values[i2].sample_at(coords, coordinate_values, index);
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
        let mut buffers: Vec<Vec<f32>> = Vec::with_capacity(coords.len());
        for c in &coords {
            let mut b = ctx.take_buf(n);
            c.sample_volume(ctx, &mut b, volume);
            buffers.push(b);
        }
        // Most overworld splines depend on X/Z only. Test the actual inputs
        // so data packs with Y-dependent coordinates still use full 3D sampling.
        let height = volume.stride_z().max(1);
        for (i, column) in out[..n].chunks_mut(height).enumerate() {
            let start = i * height;
            if buffers.iter().all(|v| {
                v[start..start + height]
                    .iter()
                    .all(|a| a.to_bits() == v[start].to_bits())
            }) {
                column.fill(self.spline.sample_at(&coords, &buffers, start));
            } else {
                for (y, value) in column.iter_mut().enumerate() {
                    *value = self.spline.sample_at(&coords, &buffers, start + y);
                }
            }
        }
        for b in buffers {
            ctx.give_buf(b);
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
        let cached = ctx.cached_volume(self.cache_id, self.input.as_ref(), volume);
        out[..volume.size()].copy_from_slice(cached);
    }
    fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        ctx.sample_value_cached(self.cache_id, self.input.as_ref(), x, y, z)
    }
}

/// For scalar interpolation (notably ore veins), neighbouring columns reuse
/// the same lattice vertices. Cache the input, not interpolated values: the
/// scalar and volume upscalers deliberately round the Y interpolation differently.
#[derive(Debug)]
pub(crate) struct LinearLattice {
    cache_id: usize,
    sampler: UpscaleSampler,
    min_y: i32,
    height: i32,
    grid: DensityVolume,
    grid_size: usize,
    stride_x: usize,
    stride_z: usize,
}

impl LinearLattice {
    #[inline]
    pub(crate) fn sample_impl(
        &self,
        ctx: &mut SamplerContext,
        x: i32,
        y: i32,
        z: i32,
    ) -> f32 {
        if y < self.min_y || y >= self.min_y + self.height || (x & 3 | y & 7 | z & 3) == 0 {
            return self.sampler.sample_value(ctx, x, y, z);
        }
        let gx = x & !15;
        let gz = z & !15;
        let hit = match ctx.cells.get(self.cache_id) {
            Some(cell) => {
                cell.lattice_ready
                    && cell.lattice_grid_x == gx
                    && cell.lattice_grid_z == gz
                    && cell.buffer.len() == self.grid_size
            }
            None => false,
        };
        if !hit {
            let grid = DensityVolume {
                min_block_x: gx,
                min_block_z: gz,
                ..self.grid
            };
            let _ = ctx.cached_volume(self.cache_id, self.sampler.input.as_ref(), &grid);
            let cell = ctx.ensure_cell(self.cache_id);
            cell.lattice_ready = true;
            cell.lattice_grid_x = gx;
            cell.lattice_grid_z = gz;
            cell.lc_valid = false;
        }
        let ix = ((x & 15) >> 2) as usize;
        let iy = ((y - self.min_y) >> 3) as i32;
        let iz = ((z & 15) >> 2) as usize;
        let ax = (x & 3) as f32 * 0.25;
        let az = (z & 3) as f32 * 0.25;
        let ay = (y & 7) as f32 * 0.125;
        let cell = &mut ctx.cells[self.cache_id];
        if cell.lc_valid && cell.lc_x == x && cell.lc_z == z && cell.lc_iy == iy {
            return (1.0 - ay) * cell.lc_b0 + ay * cell.lc_b1;
        }
        let start = iy as usize + (iz + ix * 5) * self.stride_z;
        let sx = self.stride_x;
        let sz = self.stride_z;
        let (b0, b1) = {
            let vertices = &cell.buffer;
            let v00 = vertices[start];
            let v10 = vertices[start + sx];
            let v01 = vertices[start + sz];
            let v11 = vertices[start + sz + sx];
            let b0 = (1.0 - az) * ((1.0 - ax) * v00 + ax * v10)
                + az * ((1.0 - ax) * v01 + ax * v11);
            let s1 = start + 1;
            let v00 = vertices[s1];
            let v10 = vertices[s1 + sx];
            let v01 = vertices[s1 + sz];
            let v11 = vertices[s1 + sz + sx];
            let b1 = (1.0 - az) * ((1.0 - ax) * v00 + ax * v10)
                + az * ((1.0 - ax) * v01 + ax * v11);
            (b0, b1)
        };
        cell.lc_valid = true;
        cell.lc_x = x;
        cell.lc_z = z;
        cell.lc_iy = iy;
        cell.lc_b0 = b0;
        cell.lc_b1 = b1;
        (1.0 - ay) * b0 + ay * b1
    }
}

impl Sampler for LinearLattice {
    fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], v: &DensityVolume) {
        self.sampler.sample_volume(ctx, out, v);
    }

    fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        self.sample_impl(ctx, x, y, z)
    }

    fn as_upscale_sampler(&self) -> Option<&UpscaleSampler> {
        Some(&self.sampler)
    }
}

/// Recognized fast-path ore vein density (overworld copper/iron shape):
/// `range_choice(y band, range_choice(mask, range_choice(expr, positive, -1), -1))`.
/// Bypasses the generic sampler tree (caches, range choices, unary/binary
/// wrappers) while preserving the exact arithmetic and evaluation order.
#[derive(Debug)]
pub struct OreVeinDensity {
    toggle: Arc<LinearLattice>,
    a: Arc<LinearLattice>,
    b: Arc<LinearLattice>,
    negate_toggle: bool,
    band_hi: f32,
    band_lo: f32,
    positive: f32,
    y_min: i32,
    y_max: i32,
}

impl OreVeinDensity {
    #[inline]
    fn sample(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        if y < self.y_min || y >= self.y_max {
            return -1.0;
        }
        let toggle = self.toggle.sample_impl(ctx, x, y, z);
        if toggle >= -0.4f32 && toggle < 0.4f32 {
            return -1.0;
        }
        // The expression only depends on `toggle` and `y`, while the mask
        // requires sampling the two ridge lattices. Evaluate the cheap test
        // first: both must pass and neither has side effects, so the result
        // is identical while most positions skip the ridge samples.
        let tv = if self.negate_toggle { -toggle } else { toggle };
        let yv = y as f32;
        let hi = self.band_hi - yv;
        let lo = yv - self.band_lo;
        let v = java_min_f(hi, lo);
        let c = java_clamp_f(v, 0.0f32, 20.0f32);
        let t = c * 0.01f32;
        let r = t + (-0.2f32);
        let expr = (tv - 0.4f32) + r;
        if !(expr >= 0.0f32 && expr < 1_000_000.0f32) {
            return -1.0;
        }
        let a = self.a.sample_impl(ctx, x, y, z);
        let b = self.b.sample_impl(ctx, x, y, z);
        let m = java_max_f(a.abs(), b.abs());
        let mask = 0.08f32 - m;
        if mask >= 0.0f32 && mask < 1_000_000.0f32 {
            self.positive
        } else {
            -1.0
        }
    }
}

impl Sampler for OreVeinDensity {
    fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        sample_volume_naive(self, ctx, out, volume);
    }
    fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        self.sample(ctx, x, y, z)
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
                let mut buf = ctx.take_buf(slice_size);
                self.input.sample_volume(ctx, &mut buf, &input_volume);
                for i in (0..volume.size()).step_by(slice_size) {
                    out[i..i + slice_size].copy_from_slice(&buf);
                }
                ctx.give_buf(buf);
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
                let mut buf = ctx.take_buf(input_volume.size());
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
                ctx.give_buf(buf);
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
                let mut buf = ctx.take_buf(input_volume.size());
                self.input.sample_volume(ctx, &mut buf, &input_volume);
                for i in 0..input_volume.size() {
                    let value = buf[i];
                    let start = i * volume.size_y as usize;
                    for v in &mut out[start..start + volume.size_y as usize] {
                        *v = value;
                    }
                }
                ctx.give_buf(buf);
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
        let mut cell_buffer = ctx.take_buf(cell_volume.size());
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
        ctx.give_buf(cell_buffer);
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
        let mut block_buffer = ctx.take_buf(block_volume.size());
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
        ctx.give_buf(block_buffer);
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
        let mut cell_buffer = ctx.take_buf(cell_volume.size());
        self.input
            .sample_volume(ctx, &mut cell_buffer, &cell_volume);
        self.upscaler
            .do_upscale(x, y, z, out, volume, &cell_buffer, &cell_volume);
        ctx.give_buf(cell_buffer);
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
        // All interpolation kernels have at most four samples per axis.
        let mut buffer = [0.0f32; 4 * 4 * 4];
        let cell = &mut buffer[..volume.size()];
        self.input.sample_volume(ctx, cell, &volume);
        self.upscaler.upscale_value_fast(x_in, y_in, z_in, cell)
    }

    fn as_upscale_sampler(&self) -> Option<&UpscaleSampler> {
        Some(self)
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
    linear_lattices: HashMap<usize, Arc<LinearLattice>>,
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
            linear_lattices: HashMap::new(),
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

    /// True when `input` evaluates to exactly `y` for every valid world Y.
    fn is_exact_y_gradient(&self, input: &Df) -> bool {
        let Df::Gradient {
            axis: Axis::Y,
            tiling: TilingMode::ClampToEdge,
            from_coordinate,
            to_coordinate,
            from_value,
            to_value,
        } = input
        else {
            return false;
        };
        let from = self.vertical.resolve(*from_coordinate);
        let to = self.vertical.resolve(*to_coordinate);
        if from == to {
            return false;
        }
        let min_c = from.min(to);
        let max_c = from.max(to);
        if self.vertical.min_y < min_c || self.vertical.max_y() > max_c {
            return false;
        }
        // compile() derives factor = (to_value - from_value) / (to - from);
        // matching endpoint values give factor 1.0 and value == y exactly.
        *from_value == from as f32 && *to_value == to as f32
    }

    /// Specializes a density root of the form
    /// `range_choice(y, [min, max), in, const<=0)` used by ore veins.
    /// Returns the compiled in-range branch and the integer Y band where
    /// `min <= y as f32 < max`. Outside the band the full function would
    /// return a non-positive constant, which callers treat as "no contribution".
    pub fn compile_y_range_choice(
        &mut self,
        df: &Arc<Df>,
    ) -> WorldResult<(Arc<dyn Sampler>, i32, i32)> {
        if let Df::RangeChoice {
            input,
            min_inclusive,
            max_exclusive,
            when_in_range,
            when_out_of_range,
        } = df.as_ref()
        {
            if self.is_exact_y_gradient(input) {
                if let Df::Constant(v) = when_out_of_range.as_ref() {
                    if *v <= 0.0 {
                        let world_lo = self.vertical.min_y as i64;
                        let world_hi = (self.vertical.max_y() as i64) + 1;
                        let lo = if *min_inclusive == f32::NEG_INFINITY {
                            world_lo
                        } else {
                            (*min_inclusive as f64).ceil() as i64
                        };
                        let hi = if *max_exclusive == f32::INFINITY {
                            world_hi
                        } else {
                            (*max_exclusive as f64).ceil() as i64
                        };
                        let lo = lo.clamp(world_lo, world_hi) as i32;
                        let hi = hi.clamp(world_lo, world_hi) as i32;
                        let sampler = self.compile(when_in_range)?;
                        return Ok((sampler, lo, hi));
                    }
                }
            }
        }
        Ok((self.compile(df)?, i32::MIN, i32::MAX))
    }

    /// Linear 4/8/4 upscale cells used by the overworld terrain density tree.
    fn is_linear_upscale_484(x: &UpscaleAxis, y: &UpscaleAxis, z: &UpscaleAxis) -> bool {
        [x.mode, y.mode, z.mode] == [UpscaleMode::InterpolateLinear; 3]
            && (x.cell_size, y.cell_size, z.cell_size) == (4, 8, 4)
    }

    /// Returns the shared `LinearLattice` for a 4/8/4 linear upscale of a
    /// `range_choice`, compiling and registering it if needed. Registered in
    /// `compiled` so later generic compiles of the same node reuse it.
    fn get_or_compile_linear_lattice(
        &mut self,
        df: &Arc<Df>,
    ) -> WorldResult<Option<Arc<LinearLattice>>> {
        let key = Arc::as_ptr(df) as *const () as usize;
        if let Some(l) = self.linear_lattices.get(&key) {
            return Ok(Some(l.clone()));
        }
        let Df::Upscale { input, x, y, z } = df.as_ref() else {
            return Ok(None);
        };
        if !Self::is_linear_upscale_484(x, y, z)
            || !matches!(input.as_ref(), Df::RangeChoice { .. })
        {
            return Ok(None);
        }
        if self.compiled.contains_key(&key) {
            return Ok(None);
        }
        let compiled = self.compile(input)?;
        let params = UpscalerParameters {
            mode_x: x.mode,
            mode_y: y.mode,
            mode_z: z.mode,
            cell_size_x: x.cell_size,
            cell_size_y: y.cell_size,
            cell_size_z: z.cell_size,
        };
        let cache_id = self.next_cache_id;
        self.next_cache_id += 1;
        let sampler = UpscaleSampler {
            input: compiled,
            x: *x,
            y: *y,
            z: *z,
            upscaler: Upscaler::new(params),
        };
        let min_y = self.vertical.min_y & !7;
        let height = (self.vertical.height + (self.vertical.min_y & 7) + 7) & !7;
        let grid = DensityVolume::with_step(5, height / 8 + 1, 5, 0, min_y, 0, 4, 8, 4);
        let lattice = Arc::new(LinearLattice {
            cache_id,
            sampler,
            min_y,
            height,
            grid_size: grid.size(),
            stride_x: grid.stride_x(),
            stride_z: grid.stride_z(),
            grid,
        });
        self.linear_lattices.insert(key, lattice.clone());
        let as_dyn: Arc<dyn Sampler> = lattice.clone();
        self.compiled.insert(key, as_dyn);
        Ok(Some(lattice))
    }

    /// Specializes the overworld ore vein density expression
    /// `range_choice(y band, range_choice(mask, range_choice(expr, positive, -1), -1))`
    /// where `mask` and `toggle` are cached 4/8/4 linear lattices. Returns the
    /// compiled fast evaluator and the integer Y band (same bounds as
    /// [`Self::compile_y_range_choice`]).
    pub fn try_compile_ore_density(
        &mut self,
        df: &Arc<Df>,
    ) -> WorldResult<Option<(OreVeinDensity, i32, i32)>> {
        let Df::RangeChoice {
            input: outer_input,
            min_inclusive,
            max_exclusive,
            when_in_range,
            when_out_of_range,
        } = df.as_ref()
        else {
            return Ok(None);
        };
        if !self.is_exact_y_gradient(outer_input) {
            return Ok(None);
        }
        let Df::Constant(out_const) = when_out_of_range.as_ref() else {
            return Ok(None);
        };
        if !(*out_const <= 0.0) {
            return Ok(None);
        }
        let Df::RangeChoice {
            input: mask_input,
            min_inclusive: m1_min,
            max_exclusive: m1_max,
            when_in_range: inner_rc,
            when_out_of_range: m1_out,
        } = when_in_range.as_ref()
        else {
            return Ok(None);
        };
        if *m1_min != 0.0 || *m1_max != 1_000_000.0 || const_f32(m1_out) != Some(-1.0) {
            return Ok(None);
        }
        let Df::RangeChoice {
            input: expr_input,
            min_inclusive: m2_min,
            max_exclusive: m2_max,
            when_in_range: m2_in,
            when_out_of_range: m2_out,
        } = inner_rc.as_ref()
        else {
            return Ok(None);
        };
        let Some(positive) = const_f32(m2_in) else {
            return Ok(None);
        };
        if *m2_min != 0.0
            || *m2_max != 1_000_000.0
            || const_f32(m2_out) != Some(-1.0)
            || !(positive > 0.0)
        {
            return Ok(None);
        }

        // mask = cache(range_choice(toggle, [-0.4, 0.4), -1, 0.08 - max(|a|, |b|)))
        let Df::RangeChoice {
            input: toggle_input,
            min_inclusive: t_min,
            max_exclusive: t_max,
            when_in_range: t_in,
            when_out_of_range: mask_expr,
        } = cache_inner(mask_input).as_ref()
        else {
            return Ok(None);
        };
        if *t_min != -0.4 || *t_max != 0.4 || const_f32(t_in) != Some(-1.0) {
            return Ok(None);
        }
        let Df::Binary {
            op: BinaryOp::Sub,
            left: mask_left,
            right: mask_right,
        } = mask_expr.as_ref()
        else {
            return Ok(None);
        };
        if const_f32(mask_left) != Some(0.08) {
            return Ok(None);
        }
        let Df::Binary {
            op: BinaryOp::Max,
            left: a_abs,
            right: b_abs,
        } = mask_right.as_ref()
        else {
            return Ok(None);
        };
        let Df::Unary {
            op: UnaryOp::Abs,
            input: a_input,
        } = a_abs.as_ref()
        else {
            return Ok(None);
        };
        let Df::Unary {
            op: UnaryOp::Abs,
            input: b_input,
        } = b_abs.as_ref()
        else {
            return Ok(None);
        };
        let toggle_upscale = cache_inner(toggle_input);

        // expr = add(sub(toggle|negate(toggle), 0.4), add(mul(clamp(min(hi - y, y - lo), 0, 20), 0.01), -0.2))
        let Df::Binary {
            op: BinaryOp::Add,
            left: expr_left,
            right: expr_right,
        } = expr_input.as_ref()
        else {
            return Ok(None);
        };
        let Df::Binary {
            op: BinaryOp::Sub,
            left: toggle_ref,
            right: sub_const,
        } = expr_left.as_ref()
        else {
            return Ok(None);
        };
        if const_f32(sub_const) != Some(0.4) {
            return Ok(None);
        }
        let negate_toggle = match toggle_ref.as_ref() {
            Df::Unary {
                op: UnaryOp::Negate,
                input: inner,
            } => {
                if !Arc::ptr_eq(inner, toggle_input) {
                    return Ok(None);
                }
                true
            }
            _ => {
                if !Arc::ptr_eq(toggle_ref, toggle_input) {
                    return Ok(None);
                }
                false
            }
        };
        let Df::Binary {
            op: BinaryOp::Add,
            left: mul_expr,
            right: bias_const,
        } = expr_right.as_ref()
        else {
            return Ok(None);
        };
        if const_f32(bias_const) != Some(-0.2) {
            return Ok(None);
        }
        let Df::Binary {
            op: BinaryOp::Mul,
            left: clamp_expr,
            right: scale_const,
        } = mul_expr.as_ref()
        else {
            return Ok(None);
        };
        if const_f32(scale_const) != Some(0.01) {
            return Ok(None);
        }
        let Df::Clamp {
            input: min_expr,
            min: cmin,
            max: cmax,
        } = clamp_expr.as_ref()
        else {
            return Ok(None);
        };
        if *cmin != 0.0 || *cmax != 20.0 {
            return Ok(None);
        }
        let Df::Binary {
            op: BinaryOp::Min,
            left: hi_expr,
            right: lo_expr,
        } = min_expr.as_ref()
        else {
            return Ok(None);
        };
        let Df::Binary {
            op: BinaryOp::Sub,
            left: hi_const,
            right: hi_y,
        } = hi_expr.as_ref()
        else {
            return Ok(None);
        };
        let Df::Binary {
            op: BinaryOp::Sub,
            left: lo_y,
            right: lo_const,
        } = lo_expr.as_ref()
        else {
            return Ok(None);
        };
        let Some(band_hi) = const_f32(hi_const) else {
            return Ok(None);
        };
        let Some(band_lo) = const_f32(lo_const) else {
            return Ok(None);
        };
        if !self.is_exact_y_gradient(hi_y) || !self.is_exact_y_gradient(lo_y) {
            return Ok(None);
        }

        let world_lo = self.vertical.min_y as i64;
        let world_hi = (self.vertical.max_y() as i64) + 1;
        let lo = if *min_inclusive == f32::NEG_INFINITY {
            world_lo
        } else {
            (*min_inclusive as f64).ceil() as i64
        };
        let hi = if *max_exclusive == f32::INFINITY {
            world_hi
        } else {
            (*max_exclusive as f64).ceil() as i64
        };
        let lo = lo.clamp(world_lo, world_hi) as i32;
        let hi = hi.clamp(world_lo, world_hi) as i32;

        let Some(toggle) = self.get_or_compile_linear_lattice(toggle_upscale)? else {
            return Ok(None);
        };
        let Some(a) = self.get_or_compile_linear_lattice(a_input)? else {
            return Ok(None);
        };
        let Some(b) = self.get_or_compile_linear_lattice(b_input)? else {
            return Ok(None);
        };
        Ok(Some((
            OreVeinDensity {
                toggle,
                a,
                b,
                negate_toggle,
                band_hi,
                band_lo,
                positive,
                y_min: lo,
                y_max: hi,
            },
            lo,
            hi,
        )))
    }

    /// Recognizes `add(min(squeeze(upscale(main)), noodle), beardifier)`.
    fn try_compile_final_density(
        &mut self,
        df: &Arc<Df>,
    ) -> WorldResult<Option<Arc<dyn Sampler>>> {
        let Df::Binary {
            op: BinaryOp::Add,
            left,
            right,
        } = df.as_ref()
        else {
            return Ok(None);
        };
        if !matches!(right.as_ref(), Df::Beardifier) {
            return Ok(None);
        }
        let Df::Binary {
            op: BinaryOp::Min,
            left: min_left,
            right: noodle,
        } = left.as_ref()
        else {
            return Ok(None);
        };
        let Df::Unary {
            op: UnaryOp::Squeeze,
            input: squeeze_input,
        } = min_left.as_ref()
        else {
            return Ok(None);
        };
        let Df::Upscale { input, x, y, z } = squeeze_input.as_ref() else {
            return Ok(None);
        };
        if !Self::is_linear_upscale_484(x, y, z) {
            return Ok(None);
        }
        let _ = input;
        let main = self.compile(squeeze_input)?;
        let noodle = self.compile(noodle)?;
        Ok(Some(Arc::new(FinalDensityFused { main, noodle })))
    }

    /// Recognizes the overworld `caves/noodle` range choice expression.
    fn try_compile_noodle(&mut self, df: &Arc<Df>) -> WorldResult<Option<Arc<dyn Sampler>>> {
        let Df::RangeChoice {
            input,
            min_inclusive,
            max_exclusive,
            when_in_range,
            when_out_of_range,
        } = df.as_ref()
        else {
            return Ok(None);
        };
        let Df::Constant(in_const) = when_in_range.as_ref() else {
            return Ok(None);
        };
        let Df::Binary {
            op: BinaryOp::Add,
            left: thickness,
            right: ridge,
        } = when_out_of_range.as_ref()
        else {
            return Ok(None);
        };
        let Df::Upscale {
            x: tx,
            y: ty,
            z: tz,
            ..
        } = thickness.as_ref()
        else {
            return Ok(None);
        };
        if !Self::is_linear_upscale_484(tx, ty, tz) {
            return Ok(None);
        }
        let Df::Binary {
            op: BinaryOp::Mul,
            left: max_node,
            right: mul_const,
        } = ridge.as_ref()
        else {
            return Ok(None);
        };
        let Df::Constant(mul_const) = mul_const.as_ref() else {
            return Ok(None);
        };
        let Df::Binary {
            op: BinaryOp::Max,
            left: abs_a,
            right: abs_b,
        } = max_node.as_ref()
        else {
            return Ok(None);
        };
        let Df::Unary {
            op: UnaryOp::Abs,
            input: up_a,
        } = abs_a.as_ref()
        else {
            return Ok(None);
        };
        let Df::Unary {
            op: UnaryOp::Abs,
            input: up_b,
        } = abs_b.as_ref()
        else {
            return Ok(None);
        };
        let Df::Upscale {
            x: ax,
            y: ay,
            z: az,
            ..
        } = up_a.as_ref()
        else {
            return Ok(None);
        };
        let Df::Upscale {
            x: bx,
            y: by,
            z: bz,
            ..
        } = up_b.as_ref()
        else {
            return Ok(None);
        };
        if !Self::is_linear_upscale_484(ax, ay, az) || !Self::is_linear_upscale_484(bx, by, bz) {
            return Ok(None);
        }
        let _ = (input, mul_const);
        let input = self.compile(input)?;
        let thickness = self.compile(thickness)?;
        let ridge_a = self.compile(up_a)?;
        let ridge_b = self.compile(up_b)?;
        let fuse = |s: &Arc<dyn Sampler>| {
            s.as_upscale_sampler().map(|u| FusedUpscaleInput {
                input: u.input.clone(),
                x: u.x,
                y: u.y,
                z: u.z,
            })
        };
        let fused_upscale_inputs = match (
            fuse(&input),
            fuse(&thickness),
            fuse(&ridge_a),
            fuse(&ridge_b),
        ) {
            (Some(a), Some(b), Some(c), Some(d)) => Some([a, b, c, d]),
            _ => None,
        };
        Ok(Some(Arc::new(NoodleFused {
            input,
            thickness,
            ridge_a,
            ridge_b,
            min_inclusive: *min_inclusive,
            max_exclusive: *max_exclusive,
            in_const: *in_const,
            mul_const: *mul_const,
            fused_upscale_inputs,
        })))
    }

    fn compile_inner(&mut self, df: &Arc<Df>) -> WorldResult<Arc<dyn Sampler>> {
        if let Some(fused) = self.try_compile_final_density(df)? {
            return Ok(fused);
        }
        if let Some(fused) = self.try_compile_noodle(df)? {
            return Ok(fused);
        }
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
            } => {
                let in_const = match when_in_range.as_ref() {
                    Df::Constant(v) => Some(*v),
                    _ => None,
                };
                let out_const = match when_out_of_range.as_ref() {
                    Df::Constant(v) => Some(*v),
                    _ => None,
                };
                Arc::new(RangeChoiceSampler {
                    input: self.compile(input)?,
                    min_inclusive: *min_inclusive,
                    max_exclusive: *max_exclusive,
                    when_in_range: self.compile(when_in_range)?,
                    when_out_of_range: self.compile(when_out_of_range)?,
                    in_const,
                    out_const,
                })
            }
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
                    // Material rules query nearby blocks in the same lattice cell.
                    // Keep the source vertices in this chunk's SamplerContext.
                    let cache_id = self.next_cache_id;
                    self.next_cache_id += 1;
                    let mut sampler = UpscaleSampler {
                        input: compiled,
                        x: *x,
                        y: *y,
                        z: *z,
                        upscaler: Upscaler::new(params),
                    };
                    let min_y = self.vertical.min_y & !7;
                    let height = (self.vertical.height + (self.vertical.min_y & 7) + 7) & !7;
                    if (x.cell_size, y.cell_size, z.cell_size) == (4, 8, 4)
                        && [x.mode,y.mode,z.mode] == [UpscaleMode::InterpolateLinear;3]
                        && matches!(input.as_ref(), Df::RangeChoice { .. })
                    {
                        let grid = DensityVolume::with_step(
                            5, height / 8 + 1, 5, 0, min_y, 0, 4, 8, 4,
                        );
                        Arc::new(LinearLattice {
                            cache_id,
                            sampler,
                            min_y,
                            height,
                            grid_size: grid.size(),
                            stride_x: grid.stride_x(),
                            stride_z: grid.stride_z(),
                            grid,
                        })
                    } else {
                        sampler.input = Arc::new(CacheSampler {cache_id, input: sampler.input});
                        Arc::new(sampler)
                    }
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
