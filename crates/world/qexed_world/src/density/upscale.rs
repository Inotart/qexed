//! Upscalers for `minecraft:upscale` (26.4.1): nearest neighbour, linear,
//! cosine, cubic and cubic B-spline interpolation on a cell lattice.
//!
//! Mirrors `UpscaleFunction`, `Upscaler`, `PolymorphicUpscaler` including the
//! float rounding of the specialised linear fast paths.

use crate::density::ast::{UpscaleAxis, UpscaleMode};
use crate::math::{ease_in_out_sine, lerp_f};
use crate::volume::DensityVolume;

#[derive(Debug, Clone, Copy)]
pub struct AxisPlan {
    pub mode: UpscaleMode,
    pub exactly_aligned: bool,
    pub cell_sample_count: i32,
    pub cell_sample_min_block: i32,
    pub cell_sample_step: i32,
    pub cell_output_count: i32,
    pub min_cell_output: i32,
    pub cell_size: i32,
}

impl AxisPlan {
    fn exactly_aligned(output_min_block: i32, output_size: i32, output_step_blocks: i32) -> Self {
        Self {
            mode: UpscaleMode::NearestNeighbor,
            exactly_aligned: true,
            cell_sample_count: output_size,
            cell_sample_min_block: output_min_block,
            cell_sample_step: output_step_blocks,
            cell_output_count: output_size,
            min_cell_output: 0,
            cell_size: 1,
        }
    }
}

/// `UpscaleFunction.Axis.planUpsample`.
pub fn plan_upsample(
    axis: UpscaleAxis,
    output_min_block: i32,
    output_size: i32,
    mut output_step_blocks: i32,
) -> Option<AxisPlan> {
    if output_size == 1 {
        output_step_blocks = axis.cell_size;
    }
    let output_max_block = output_min_block + (output_size - 1) * output_step_blocks;
    let min_vertex_aligned = output_min_block % axis.cell_size == 0;
    let max_vertex_aligned = output_max_block % axis.cell_size == 0;
    let cell_divides_output = output_step_blocks % axis.cell_size == 0;
    if cell_divides_output && min_vertex_aligned && axis.mode.exact_value_on_vertex() {
        return Some(AxisPlan::exactly_aligned(
            output_min_block,
            output_size,
            output_step_blocks,
        ));
    }
    let output_divides_cell = axis.cell_size % output_step_blocks == 0;
    if !output_divides_cell {
        return None;
    }
    let min_cell = output_min_block.div_euclid(axis.cell_size);
    let max_cell = output_max_block.div_euclid(axis.cell_size);
    let min_sample_cell = min_cell - axis.mode.samples_before();
    let max_sample_cell = max_cell
        + (axis.mode.samples_after()
            - if axis.mode.exact_value_on_vertex() && max_vertex_aligned {
                1
            } else {
                0
            })
        .max(0);
    let min_cell_block_relative = min_cell * axis.cell_size - output_min_block;
    let (min_cell_output, cell_size_output) = if output_step_blocks != 1 && output_size != 1 {
        if min_cell_block_relative % output_step_blocks != 0 {
            return None;
        }
        (
            min_cell_block_relative / output_step_blocks,
            axis.cell_size / output_step_blocks,
        )
    } else {
        (min_cell_block_relative, axis.cell_size)
    };
    Some(AxisPlan {
        mode: axis.mode,
        exactly_aligned: false,
        cell_sample_count: max_sample_cell - min_sample_cell + 1,
        cell_sample_min_block: min_sample_cell * axis.cell_size,
        cell_sample_step: axis.cell_size,
        cell_output_count: max_cell - min_cell + 1,
        min_cell_output,
        cell_size: cell_size_output,
    })
}

#[derive(Debug, Clone, Copy)]
pub enum Coefficients {
    Nearest,
    Linear(f32, f32),
    Cubic(f32, f32, f32, f32),
}

impl Coefficients {
    pub fn compute(mode: UpscaleMode, alpha: f32) -> Self {
        match mode {
            UpscaleMode::NearestNeighbor => Coefficients::Nearest,
            UpscaleMode::InterpolateLinear => Self::linear(alpha),
            UpscaleMode::InterpolateCosine => Self::linear(ease_in_out_sine(alpha)),
            UpscaleMode::InterpolateCubic => {
                let a2 = alpha * alpha;
                let a3 = alpha * alpha * alpha;
                Coefficients::Cubic(
                    -0.5f32 * a3 + a2 - 0.5f32 * alpha,
                    1.5f32 * a3 - 2.5f32 * a2 + 1.0f32,
                    -1.5f32 * a3 + 2.0f32 * a2 + 0.5f32 * alpha,
                    0.5f32 * a3 - 0.5f32 * a2,
                )
            }
            UpscaleMode::BSplineCubic => {
                let a2 = alpha * alpha;
                let a3 = alpha * alpha * alpha;
                let one_minus = 1.0f32 - alpha;
                let c1 = one_minus * one_minus * one_minus / 6.0f32;
                let c2 = (3.0f32 * a3 - 6.0f32 * a2 + 4.0f32) / 6.0f32;
                let c3 = (-3.0f32 * a3 + 3.0f32 * a2 + 3.0f32 * alpha + 1.0f32) / 6.0f32;
                let c4 = a3 / 6.0f32;
                Coefficients::Cubic(c1, c2, c3, c4)
            }
        }
    }

    fn linear(alpha: f32) -> Self {
        Coefficients::Linear(1.0f32 - alpha, alpha)
    }

    #[inline]
    pub fn multiply(&self, samples: &[f32], start: usize, stride: usize) -> f32 {
        match *self {
            Coefficients::Nearest => samples[start],
            Coefficients::Linear(c1, c2) => c1 * samples[start] + c2 * samples[start + stride],
            Coefficients::Cubic(c1, c2, c3, c4) => {
                c1 * samples[start]
                    + c2 * samples[start + stride]
                    + c3 * samples[start + 2 * stride]
                    + c4 * samples[start + 3 * stride]
            }
        }
    }
}

pub fn compute_table(cell_size: i32, mode: UpscaleMode) -> Vec<Coefficients> {
    (0..cell_size)
        .map(|i| Coefficients::compute(mode, i as f32 / cell_size as f32))
        .collect()
}

/// Parameters of one upscaler instance (`Upscaler.Parameters`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UpscalerParameters {
    pub mode_x: UpscaleMode,
    pub mode_y: UpscaleMode,
    pub mode_z: UpscaleMode,
    pub cell_size_x: i32,
    pub cell_size_y: i32,
    pub cell_size_z: i32,
}

impl UpscalerParameters {
    pub fn mode_of(&self, axis: usize) -> UpscaleMode {
        match axis {
            0 => self.mode_x,
            1 => self.mode_y,
            _ => self.mode_z,
        }
    }
    pub fn cell_size_of(&self, axis: usize) -> i32 {
        match axis {
            0 => self.cell_size_x,
            1 => self.cell_size_y,
            _ => self.cell_size_z,
        }
    }
}

/// Returns the cell-grid volume for the aligned 4/8/4 linear upscale fast path
/// (`Upscaler::linear_columns`) when `volume` matches its preconditions.
pub fn linear_484_cell_volume(
    volume: &DensityVolume,
    x: UpscaleAxis,
    y: UpscaleAxis,
    z: UpscaleAxis,
) -> Option<DensityVolume> {
    if [x.mode, y.mode, z.mode] != [UpscaleMode::InterpolateLinear; 3]
        || (x.cell_size, y.cell_size, z.cell_size) != (4, 8, 4)
    {
        return None;
    }
    let px = plan_upsample(x, volume.min_block_x, volume.size_x, volume.step_block_x)?;
    let py = plan_upsample(y, volume.min_block_y, volume.size_y, volume.step_block_y)?;
    let pz = plan_upsample(z, volume.min_block_z, volume.size_z, volume.step_block_z)?;
    if px.exactly_aligned
        || py.exactly_aligned
        || pz.exactly_aligned
        || (px.min_cell_output, py.min_cell_output, pz.min_cell_output) != (0, 0, 0)
        || volume.size_x != (px.cell_sample_count - 1) * 4
        || volume.size_y != (py.cell_sample_count - 1) * 8
        || volume.size_z != (pz.cell_sample_count - 1) * 4
    {
        return None;
    }
    Some(DensityVolume::with_step(
        px.cell_sample_count,
        py.cell_sample_count,
        pz.cell_sample_count,
        px.cell_sample_min_block,
        py.cell_sample_min_block,
        pz.cell_sample_min_block,
        px.cell_sample_step,
        py.cell_sample_step,
        pz.cell_sample_step,
    ))
}

#[derive(Debug, Clone)]
pub struct Upscaler {
    pub params: UpscalerParameters,
    sample_count_x: i32,
    sample_count_y: i32,
    sample_count_z: i32,
    sample_stride_y: i32,
    sample_stride_z: i32,
    sample_stride_x: i32,
    cell_size_y_inv: f32,
    cell_size_z_inv: f32,
    coeff_x: Vec<Coefficients>,
    coeff_y: Vec<Coefficients>,
    coeff_z: Vec<Coefficients>,
}

impl Upscaler {
    pub fn new(params: UpscalerParameters) -> Self {
        let sample_count_x = params.mode_x.sample_count();
        let sample_count_y = params.mode_y.sample_count();
        let sample_count_z = params.mode_z.sample_count();
        Self {
            params,
            sample_count_x,
            sample_count_y,
            sample_count_z,
            sample_stride_y: 1,
            sample_stride_z: sample_count_y,
            sample_stride_x: sample_count_z * sample_count_y,
            cell_size_y_inv: 1.0f32 / params.cell_size_y as f32,
            cell_size_z_inv: 1.0f32 / params.cell_size_z as f32,
            coeff_x: compute_table(params.cell_size_x, params.mode_x),
            coeff_y: compute_table(params.cell_size_y, params.mode_y),
            coeff_z: compute_table(params.cell_size_z, params.mode_z),
        }
    }

    /// `Upscaler.upscale` / `PolymorphicUpscaler.doUpscale`.
    #[allow(clippy::too_many_arguments)]
    pub fn do_upscale(
        &self,
        x: &AxisPlan,
        y: &AxisPlan,
        z: &AxisPlan,
        output: &mut [f32],
        output_volume: &DensityVolume,
        cell_buffer: &[f32],
        cell_volume: &DensityVolume,
    ) {
        assert!(
            x.mode == self.params.mode_x
                && y.mode == self.params.mode_y
                && z.mode == self.params.mode_z
                && x.cell_size == self.params.cell_size_x
                && y.cell_size == self.params.cell_size_y
                && z.cell_size == self.params.cell_size_z,
            "unsupported upscaler axis plans"
        );
        let sample_count_x = self.sample_count_x as usize;
        let sample_count_y = self.sample_count_y as usize;
        let sample_count_z = self.sample_count_z as usize;
        // Full, aligned terrain volumes: emit contiguous columns directly,
        // preserving the generic X/Z weighted sums and Y step rounding.
        if [x.mode, y.mode, z.mode] == [UpscaleMode::InterpolateLinear; 3]
            && (x.cell_size, y.cell_size, z.cell_size) == (4, 8, 4)
            && (x.min_cell_output, y.min_cell_output, z.min_cell_output) == (0, 0, 0)
            && output_volume.size_x == (cell_volume.size_x-1)*4
            && output_volume.size_y == (cell_volume.size_y-1)*8
            && output_volume.size_z == (cell_volume.size_z-1)*4
        {
            Self::linear_columns(output, output_volume, cell_buffer, cell_volume);
            return;
        }
        let mut samples = vec![0.0f32; sample_count_x * sample_count_y * sample_count_z];
        let mut scratch_x = vec![0.0f32; self.sample_stride_x as usize];
        let mut scratch_z = vec![0.0f32; self.sample_stride_z as usize];

        let stride_x = self.sample_stride_x as usize;
        let stride_y = self.sample_stride_y as usize;
        let stride_z = self.sample_stride_z as usize;
        for cell_z in 0..z.cell_output_count {
            let cell_output_z = z.min_cell_output + cell_z * self.params.cell_size_z;
            for cell_x in 0..x.cell_output_count {
                let cell_output_x = x.min_cell_output + cell_x * self.params.cell_size_x;
                for sox in 0..sample_count_x {
                    let sample_x = (cell_x + sox as i32).min(cell_volume.size_x - 1);
                    for soz in 0..sample_count_z {
                        let sample_z = (cell_z + soz as i32).min(cell_volume.size_z - 1);
                        for soy in 0..sample_count_y {
                            let sample_y = (soy as i32).min(cell_volume.size_y - 1);
                            let sample_index = sox * stride_x + soy * stride_y + soz * stride_z;
                            samples[sample_index] = cell_buffer
                                [cell_volume.index_unchecked(sample_x, sample_y, sample_z)];
                        }
                    }
                }
                self.fill_cell(
                    output,
                    output_volume,
                    cell_output_x,
                    y.min_cell_output,
                    cell_output_z,
                    &mut samples,
                    &mut scratch_x,
                    &mut scratch_z,
                );
                for cell_y in 1..y.cell_output_count {
                    let cell_output_y = y.min_cell_output + cell_y * self.params.cell_size_y;
                    let new_soy = (self.sample_count_y - 1) as usize;
                    let new_sample_y = (cell_y + new_soy as i32).min(cell_volume.size_y - 1);
                    for sox in 0..sample_count_x {
                        let sample_x = (cell_x + sox as i32).min(cell_volume.size_x - 1);
                        for soz in 0..sample_count_z {
                            let sample_z = (cell_z + soz as i32).min(cell_volume.size_z - 1);
                            let column_index = sox * stride_x + soz * stride_z;
                            for soy in 1..sample_count_y {
                                let idx = column_index + soy * stride_y;
                                samples[idx - stride_y] = samples[idx];
                            }
                            samples[column_index + new_soy * stride_y] = cell_buffer
                                [cell_volume.index_unchecked(sample_x, new_sample_y, sample_z)];
                        }
                    }
                    self.fill_cell(
                        output,
                        output_volume,
                        cell_output_x,
                        cell_output_y,
                        cell_output_z,
                        &mut samples,
                        &mut scratch_x,
                        &mut scratch_z,
                    );
                }
            }
        }
    }

    fn linear_columns(out: &mut [f32], v: &DensityVolume, input: &[f32], grid: &DensityVolume) {
        let sx = grid.stride_x();
        let sz = grid.stride_z();
        for x in 0..v.size_x {
            let ax = (x & 3) as f32 * 0.25;
            for z in 0..v.size_z {
                let az = (z & 3) as f32 * 0.25;
                let base = grid.index_unchecked(x / 4, 0, z / 4);
                let at = |i: usize| {
                    let low = (1.0-ax)*input[i] + ax*input[i+sx];
                    let high = (1.0-ax)*input[i+sz] + ax*input[i+sx+sz];
                    (1.0-az)*low + az*high
                };
                let start = v.index_unchecked(x,0,z);
                let mut first = at(base);
                for (y, group) in out[start..start+v.stride_z()].chunks_exact_mut(8).enumerate() {
                    let next = at(base + y + 1);
                    let step = (next-first)*0.125;
                    for (k, value) in group.iter_mut().enumerate() {
                        *value = first + step * k as f32;
                    }
                    first = next;
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn fill_cell(
        &self,
        output: &mut [f32],
        output_volume: &DensityVolume,
        cell_output_x: i32,
        cell_output_y: i32,
        cell_output_z: i32,
        samples: &mut [f32],
        scratch_x: &mut [f32],
        scratch_z: &mut [f32],
    ) {
        let x0 = if self.params.cell_size_x == 1 {
            0
        } else {
            (-cell_output_x).max(0)
        };
        let y0 = if self.params.cell_size_y == 1 {
            0
        } else {
            (-cell_output_y).max(0)
        };
        let z0 = if self.params.cell_size_z == 1 {
            0
        } else {
            (-cell_output_z).max(0)
        };
        let x1 = if self.params.cell_size_x == 1 {
            0
        } else {
            self.params
                .cell_size_x
                .min(output_volume.size_x - cell_output_x)
                - 1
        };
        let y1 = if self.params.cell_size_y == 1 {
            0
        } else {
            self.params
                .cell_size_y
                .min(output_volume.size_y - cell_output_y)
                - 1
        };
        let z1 = if self.params.cell_size_z == 1 {
            0
        } else {
            self.params
                .cell_size_z
                .min(output_volume.size_z - cell_output_z)
                - 1
        };
        let stride_x = output_volume.stride_x() as i32;
        let stride_z = output_volume.stride_z() as i32;
        let mut output_index = output_volume.index_unchecked(
            cell_output_x + x0,
            cell_output_y + y0,
            cell_output_z + z0,
        ) as i32;

        for x in x0..=x1 {
            let coeff_x = self.coeff_x[x as usize];
            for i in 0..self.sample_stride_x as usize {
                scratch_x[i] = coeff_x.multiply(samples, i, self.sample_stride_x as usize);
            }
            self.fill_cell_zy(
                output,
                scratch_x,
                scratch_z,
                z0,
                z1,
                y0,
                y1,
                output_index,
                stride_z,
            );
            output_index += stride_x;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn fill_cell_zy(
        &self,
        output: &mut [f32],
        samples: &[f32],
        scratch_z: &mut [f32],
        z0: i32,
        z1: i32,
        y0: i32,
        y1: i32,
        mut output_index: i32,
        stride_z: i32,
    ) {
        if self.params.mode_z == UpscaleMode::InterpolateLinear
            && self.params.mode_y == UpscaleMode::NearestNeighbor
        {
            let v0 = samples[0];
            let v1 = samples[1];
            let value_step = (v1 - v0) * self.cell_size_z_inv;
            for z in z0..=z1 {
                scratch_z[0] = v0 + value_step * z as f32;
                self.fill_cell_y(output, scratch_z, y0, y1, output_index);
                output_index += stride_z;
            }
        } else {
            for z in z0..=z1 {
                let coeff_z = self.coeff_z[z as usize];
                for i in 0..self.sample_stride_z as usize {
                    scratch_z[i] = coeff_z.multiply(samples, i, self.sample_stride_z as usize);
                }
                self.fill_cell_y(output, scratch_z, y0, y1, output_index);
                output_index += stride_z;
            }
        }
    }

    fn fill_cell_y(
        &self,
        output: &mut [f32],
        samples: &[f32],
        y0: i32,
        y1: i32,
        mut output_index: i32,
    ) {
        if self.params.mode_y == UpscaleMode::NearestNeighbor {
            let value = samples[0];
            for _ in y0..=y1 {
                output[output_index as usize] = value;
                output_index += 1;
            }
        } else if self.params.mode_y == UpscaleMode::InterpolateLinear {
            let v0 = samples[0];
            let v1 = samples[self.sample_stride_y as usize];
            let value_step = (v1 - v0) * self.cell_size_y_inv;
            for y in y0..=y1 {
                output[output_index as usize] = v0 + value_step * y as f32;
                output_index += 1;
            }
        } else {
            for y in y0..=y1 {
                output[output_index as usize] =
                    self.coeff_y[y as usize].multiply(samples, 0, self.sample_stride_y as usize);
                output_index += 1;
            }
        }
    }

    /// `PolymorphicUpscaler.upscaleValue`.
    pub fn upscale_value(
        &self,
        x_in_cell: i32,
        y_in_cell: i32,
        z_in_cell: i32,
        cell_buffer: &[f32],
    ) -> f32 {
        let coeff_x = self.coeff_x[x_in_cell as usize];
        let mut samples_x = vec![0.0f32; self.sample_stride_x as usize];
        for i in 0..self.sample_stride_x as usize {
            samples_x[i] = coeff_x.multiply(cell_buffer, i, self.sample_stride_x as usize);
        }
        let coeff_z = self.coeff_z[z_in_cell as usize];
        let mut samples_z = vec![0.0f32; self.sample_stride_z as usize];
        for i in 0..self.sample_stride_z as usize {
            samples_z[i] = coeff_z.multiply(&samples_x, i, self.sample_stride_z as usize);
        }
        self.coeff_y[y_in_cell as usize].multiply(&samples_z, 0, self.sample_stride_y as usize)
    }

    pub fn upscale_value_fast(
        &self,
        x_in_cell: i32,
        y_in_cell: i32,
        z_in_cell: i32,
        cell_buffer: &[f32],
    ) -> f32 {
        // Avoid heap allocations in the hot path by using fixed small buffers.
        let mut samples_x = [0.0f32; 16];
        let mut samples_z = [0.0f32; 16];
        let coeff_x = self.coeff_x[x_in_cell as usize];
        for i in 0..self.sample_stride_x as usize {
            samples_x[i] = coeff_x.multiply(cell_buffer, i, self.sample_stride_x as usize);
        }
        let coeff_z = self.coeff_z[z_in_cell as usize];
        for i in 0..self.sample_stride_z as usize {
            samples_z[i] = coeff_z.multiply(&samples_x, i, self.sample_stride_z as usize);
        }
        self.coeff_y[y_in_cell as usize].multiply(&samples_z, 0, self.sample_stride_y as usize)
    }

    pub fn sample_count_x(&self) -> i32 {
        self.sample_count_x
    }
    pub fn sample_count_y(&self) -> i32 {
        self.sample_count_y
    }
    pub fn sample_count_z(&self) -> i32 {
        self.sample_count_z
    }
    pub fn sample_stride_y(&self) -> i32 {
        self.sample_stride_y
    }
    pub fn sample_stride_z(&self) -> i32 {
        self.sample_stride_z
    }
    pub fn sample_stride_x(&self) -> i32 {
        self.sample_stride_x
    }
}

/// Used by `lerp` helper path (kept for clarity in tests).
#[allow(dead_code)]
pub fn lerp_sample(alpha: f32, first: f32, second: f32) -> f32 {
    lerp_f(alpha, first, second)
}
