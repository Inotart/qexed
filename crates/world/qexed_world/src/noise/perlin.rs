//! Vanilla noise primitives (26.4.1): `GradientNoise` / `PerlinNoise`,
//! `SmearedPerlinNoise` and `NoiseStack`.
//!
//! The arithmetic intentionally mirrors the Java source instruction-for-
//! instruction (including float/double mixing and evaluation order) so that
//! sampled values are bit-identical to the vanilla server.

use crate::math::{self, lerp3_f, smoothstep};
use crate::noise::random::RandomSource;
use crate::volume::DensityVolume;

pub const GRADIENT: [[i32; 3]; 16] = [
    [1, 1, 0],
    [-1, 1, 0],
    [1, -1, 0],
    [-1, -1, 0],
    [1, 0, 1],
    [-1, 0, 1],
    [1, 0, -1],
    [-1, 0, -1],
    [0, 1, 1],
    [0, -1, 1],
    [0, 1, -1],
    [0, -1, -1],
    [1, 1, 0],
    [0, -1, 1],
    [-1, 1, 0],
    [0, -1, -1],
];

const ROUND_OFF: f64 = 33554432.0;
/// `Math.nextDown(1.6777216E7)`.
fn half_round_off() -> f64 {
    16777216.0f64.next_down()
}

#[inline]
pub fn wrap(x: f64) -> f64 {
    if x >= -half_round_off() && x < half_round_off() {
        x
    } else {
        x - math::floor_d(x / ROUND_OFF + 0.5) * ROUND_OFF
    }
}

pub trait Noise: Send + Sync + std::fmt::Debug {
    fn get2(&self, x: f64, y: f64) -> f32;
    fn get(&self, x: f64, y: f64, z: f64) -> f32;

    fn add_to_volume(
        &self,
        buffer: &mut [f32],
        volume: &DensityVolume,
        xz_scale: f64,
        y_scale: f64,
        amplitude: f32,
    ) {
        let mut index = 0usize;
        for ix in 0..volume.size_x {
            let x = volume.block_x(ix) as f64 * xz_scale;
            for iz in 0..volume.size_z {
                let z = volume.block_z(iz) as f64 * xz_scale;
                for iy in 0..volume.size_y {
                    let y = volume.block_y(iy) as f64 * y_scale;
                    buffer[index] = buffer[index] + amplitude * self.get(x, y, z);
                    index += 1;
                }
            }
        }
    }
}

/// `GradientNoise` / `PerlinNoise`.
#[derive(Debug, Clone)]
pub struct PerlinNoise {
    perms: [u8; 256],
    /// `GRADIENT[perms[i] & 15]`, precomputed as floats so the volume hot loop
    /// avoids double indirection and integer-to-float conversions.
    grads: [[f32; 3]; 256],
    pub offset_x: f64,
    pub offset_y: f64,
    pub offset_z: f64,
}

impl PerlinNoise {
    pub fn new(random: &mut RandomSource) -> Self {
        let offset_x = random.next_double() * 256.0;
        let offset_y = random.next_double() * 256.0;
        let offset_z = random.next_double() * 256.0;
        let mut perms = [0u8; 256];
        for (i, p) in perms.iter_mut().enumerate() {
            *p = i as u8;
        }
        for i in 0..256 {
            let offset = random.next_int_bound(256 - i as i32) as usize;
            perms.swap(i, offset + i);
        }
        let mut grads = [[0.0f32; 3]; 256];
        for (i, g) in grads.iter_mut().enumerate() {
            let src = GRADIENT[(perms[i] & 15) as usize];
            *g = [src[0] as f32, src[1] as f32, src[2] as f32];
        }
        Self {
            perms,
            grads,
            offset_x,
            offset_y,
            offset_z,
        }
    }

    #[inline]
    pub fn permute(&self, x: i32) -> i32 {
        (self.perms[(x & 0xFF) as usize] & 0xFF) as i32
    }

    #[inline]
    fn grad(&self, idx: i32) -> &[f32; 3] {
        &self.grads[(idx & 0xFF) as usize]
    }

    #[inline]
    fn grad_dot_idx(&self, idx: i32, x: f32, y: f32, z: f32) -> f32 {
        let g = self.grad(idx);
        g[0] * x + g[1] * y + g[2] * z
    }

    #[allow(clippy::too_many_arguments)]
    fn sample_and_lerp(
        &self,
        x: i32,
        y: i32,
        z: i32,
        rx: f32,
        ry: f32,
        rz: f32,
        original_ry: f32,
    ) -> f32 {
        let x0 = self.permute(x);
        let x1 = self.permute(x + 1);
        let xy00 = self.permute(x0 + y);
        let xy01 = self.permute(x0 + y + 1);
        let xy10 = self.permute(x1 + y);
        let xy11 = self.permute(x1 + y + 1);
        let d000 = self.grad_dot_idx(xy00 + z, rx, ry, rz);
        let d100 = self.grad_dot_idx(xy10 + z, rx - 1.0, ry, rz);
        let d010 = self.grad_dot_idx(xy01 + z, rx, ry - 1.0, rz);
        let d110 = self.grad_dot_idx(xy11 + z, rx - 1.0, ry - 1.0, rz);
        let d001 = self.grad_dot_idx(xy00 + z + 1, rx, ry, rz - 1.0);
        let d101 = self.grad_dot_idx(xy10 + z + 1, rx - 1.0, ry, rz - 1.0);
        let d011 = self.grad_dot_idx(xy01 + z + 1, rx, ry - 1.0, rz - 1.0);
        let d111 = self.grad_dot_idx(xy11 + z + 1, rx - 1.0, ry - 1.0, rz - 1.0);
        let x_alpha = smoothstep(rx);
        let y_alpha = smoothstep(original_ry);
        let z_alpha = smoothstep(rz);
        lerp3_f(
            x_alpha, y_alpha, z_alpha, d000, d100, d010, d110, d001, d101, d011, d111,
        )
    }

    /// Precomputes the Y-dependent terms of `add_to_volume`. They are identical
    /// for every (x, z) column of the volume, so computing them once per Y
    /// sample instead of once per cell removes repeated `wrap`/`floor`/
    /// `smoothstep` work without changing any arithmetic.
    pub fn add_to_volume_impl(
        &self,
        buffer: &mut [f32],
        volume: &DensityVolume,
        xz_scale: f64,
        y_scale: f64,
        amplitude: f32,
    ) {
        const STACK_Y: usize = 64;
        let size_y = volume.size_y as usize;
        let make = |iy: usize| -> YSample {
            let y = wrap(volume.block_y(iy as i32) as f64 * y_scale) + self.offset_y;
            let floor_y = math::floor_i(y);
            let ry = (y - floor_y as f64) as f32;
            let alpha_y = smoothstep(ry);
            YSample {
                floor_y,
                ry,
                alpha_y,
            }
        };
        let mut y_stack = [YSample {
            floor_y: 0,
            ry: 0.0,
            alpha_y: 0.0,
        }; STACK_Y];
        let y_heap: Vec<YSample>;
        let y_samples: &[YSample] = if size_y <= STACK_Y {
            for (iy, slot) in y_stack[..size_y].iter_mut().enumerate() {
                *slot = make(iy);
            }
            &y_stack[..size_y]
        } else {
            y_heap = (0..size_y).map(make).collect();
            &y_heap
        };
        self.add_with_y_samples(buffer, volume, xz_scale, y_samples, amplitude);
    }

    /// Shared volume sampler for plain and smeared Perlin noise. The caller
    /// supplies the already-computed Y lattice samples.
    fn add_with_y_samples(
        &self,
        buffer: &mut [f32],
        volume: &DensityVolume,
        xz_scale: f64,
        y_samples: &[YSample],
        amplitude: f32,
    ) {
        const STACK_Y: usize = 64;
        const STACK_Z: usize = 64;
        let size_y = y_samples.len();
        // When every consecutive Y sample moves to a different lattice cell the
        // per-column branch is always taken and would only mispredict.
        let branchless = y_samples.windows(2).all(|w| w[0].floor_y != w[1].floor_y);
        let mut xy_stack = [[0i32; 4]; STACK_Y];
        let mut xy_heap: Vec<[i32; 4]>;
        let xy_cache: &mut [[i32; 4]] = if size_y <= STACK_Y {
            &mut xy_stack[..size_y]
        } else {
            xy_heap = vec![[0; 4]; size_y];
            &mut xy_heap
        };

        let size_z = volume.size_z as usize;
        let mut z_stack = [XZSample {
            floor: 0,
            frac: 0.0,
            alpha: 0.0,
        }; STACK_Z];
        let z_heap: Vec<XZSample>;
        let z_samples: &[XZSample] = if size_z <= STACK_Z {
            for (iz, slot) in z_stack[..size_z].iter_mut().enumerate() {
                let z = wrap(volume.block_z(iz as i32) as f64 * xz_scale) + self.offset_z;
                let floor_z = math::floor_i(z);
                let rz = (z - floor_z as f64) as f32;
                let alpha_z = smoothstep(rz);
                *slot = XZSample {
                    floor: floor_z,
                    frac: rz,
                    alpha: alpha_z,
                };
            }
            &z_stack[..size_z]
        } else {
            z_heap = (0..size_z)
                .map(|iz| {
                    let z = wrap(volume.block_z(iz as i32) as f64 * xz_scale) + self.offset_z;
                    let floor_z = math::floor_i(z);
                    let rz = (z - floor_z as f64) as f32;
                    let alpha_z = smoothstep(rz);
                    XZSample {
                        floor: floor_z,
                        frac: rz,
                        alpha: alpha_z,
                    }
                })
                .collect();
            &z_heap
        };

        let mut index = 0usize;
        for ix in 0..volume.size_x {
            let x = wrap(volume.block_x(ix) as f64 * xz_scale) + self.offset_x;
            let floor_x = math::floor_i(x);
            let rx = (x - floor_x as f64) as f32;
            let x0 = self.permute(floor_x);
            let x1 = self.permute(floor_x + 1);
            let alpha_x = smoothstep(rx);
            for (slot, ys) in xy_cache.iter_mut().zip(y_samples.iter()) {
                slot[0] = self.permute(x0 + ys.floor_y);
                slot[1] = self.permute(x0 + ys.floor_y + 1);
                slot[2] = self.permute(x1 + ys.floor_y);
                slot[3] = self.permute(x1 + ys.floor_y + 1);
            }
            for zs in z_samples {
                let end = index + size_y;
                let column = &mut buffer[index..end];
                if branchless {
                    self.add_column::<false>(
                        rx, alpha_x, zs.floor, zs.frac, zs.alpha, y_samples, xy_cache, column,
                        amplitude,
                    );
                } else {
                    self.add_column::<true>(
                        rx, alpha_x, zs.floor, zs.frac, zs.alpha, y_samples, xy_cache, column,
                        amplitude,
                    );
                }
                index = end;
            }
        }
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn add_column<const CHECK_FLOOR: bool>(
        &self,
        rx: f32,
        alpha_x: f32,
        floor_z: i32,
        rz: f32,
        alpha_z: f32,
        y_samples: &[YSample],
        xy_cache: &[[i32; 4]],
        column: &mut [f32],
        amplitude: f32,
    ) {
        let mut last_floor_y = i32::MIN;
        let mut d000xz = 0.0f32;
        let mut d100xz = 0.0f32;
        let mut d010xz = 0.0f32;
        let mut d110xz = 0.0f32;
        let mut d001xz = 0.0f32;
        let mut d101xz = 0.0f32;
        let mut d011xz = 0.0f32;
        let mut d111xz = 0.0f32;
        let mut g000y = 0.0f32;
        let mut g100y = 0.0f32;
        let mut g010y = 0.0f32;
        let mut g110y = 0.0f32;
        let mut g001y = 0.0f32;
        let mut g101y = 0.0f32;
        let mut g011y = 0.0f32;
        let mut g111y = 0.0f32;
        let rx_m1 = rx - 1.0;
        let rz_m1 = rz - 1.0;
        let floor_z1 = floor_z + 1;

        for ((slot, ys), xy) in column
            .iter_mut()
            .zip(y_samples.iter())
            .zip(xy_cache.iter())
        {
            let floor_y = ys.floor_y;
            let ry = ys.ry;
            let alpha_y = ys.alpha_y;
            let ry_m1 = ry - 1.0;
            if !CHECK_FLOOR || last_floor_y != floor_y {
                let [xy00, xy01, xy10, xy11] = *xy;
                let g = self.grad(xy00 + floor_z);
                d000xz = g[0] * rx + g[2] * rz;
                g000y = g[1];
                let g = self.grad(xy10 + floor_z);
                d100xz = g[0] * rx_m1 + g[2] * rz;
                g100y = g[1];
                let g = self.grad(xy01 + floor_z);
                d010xz = g[0] * rx + g[2] * rz;
                g010y = g[1];
                let g = self.grad(xy11 + floor_z);
                d110xz = g[0] * rx_m1 + g[2] * rz;
                g110y = g[1];
                let g = self.grad(xy00 + floor_z1);
                d001xz = g[0] * rx + g[2] * rz_m1;
                g001y = g[1];
                let g = self.grad(xy10 + floor_z1);
                d101xz = g[0] * rx_m1 + g[2] * rz_m1;
                g101y = g[1];
                let g = self.grad(xy01 + floor_z1);
                d011xz = g[0] * rx + g[2] * rz_m1;
                g011y = g[1];
                let g = self.grad(xy11 + floor_z1);
                d111xz = g[0] * rx_m1 + g[2] * rz_m1;
                g111y = g[1];
                last_floor_y = floor_y;
            }
            let value = amplitude
                * lerp3_f(
                    alpha_x,
                    alpha_y,
                    alpha_z,
                    d000xz + g000y * ry,
                    d100xz + g100y * ry,
                    d010xz + g010y * ry_m1,
                    d110xz + g110y * ry_m1,
                    d001xz + g001y * ry,
                    d101xz + g101y * ry,
                    d011xz + g011y * ry_m1,
                    d111xz + g111y * ry_m1,
                );
            *slot = *slot + value;
        }
    }
}

#[derive(Clone, Copy)]
struct YSample {
    floor_y: i32,
    ry: f32,
    alpha_y: f32,
}

#[derive(Clone, Copy)]
struct XZSample {
    floor: i32,
    frac: f32,
    alpha: f32,
}



impl Noise for PerlinNoise {
    fn get2(&self, x: f64, y: f64) -> f32 {
        self.get(wrap(x), 0.0, wrap(y))
    }

    fn get(&self, x_in: f64, y_in: f64, z_in: f64) -> f32 {
        let x = wrap(x_in) + self.offset_x;
        let y = wrap(y_in) + self.offset_y;
        let z = wrap(z_in) + self.offset_z;
        let floor_x = math::floor_i(x);
        let floor_y = math::floor_i(y);
        let floor_z = math::floor_i(z);
        let rx = (x - floor_x as f64) as f32;
        let ry = (y - floor_y as f64) as f32;
        let rz = (z - floor_z as f64) as f32;
        self.sample_and_lerp(floor_x, floor_y, floor_z, rx, ry, rz, ry)
    }

    fn add_to_volume(
        &self,
        buffer: &mut [f32],
        volume: &DensityVolume,
        xz_scale: f64,
        y_scale: f64,
        amplitude: f32,
    ) {
        self.add_to_volume_impl(buffer, volume, xz_scale, y_scale, amplitude)
    }
}

/// `SmearedPerlinNoise` (used by `old_blended_noise`).
#[derive(Debug, Clone)]
pub struct SmearedPerlinNoise {
    inner: PerlinNoise,
    fudge_y_scale: f64,
}

impl SmearedPerlinNoise {
    pub fn new(random: &mut RandomSource, fudge_y_scale: f64) -> Self {
        Self {
            inner: PerlinNoise::new(random),
            fudge_y_scale,
        }
    }

    #[inline]
    fn compute_fudge_y(&self, original_y: f64, relative_y: f64) -> f64 {
        let fudge_limit = if original_y >= 0.0 && original_y < relative_y {
            original_y
        } else {
            relative_y
        };
        math::floor_d(fudge_limit / self.fudge_y_scale + 1.0e-7f32 as f64) * self.fudge_y_scale
    }
}

impl Noise for SmearedPerlinNoise {
    fn get2(&self, x: f64, y: f64) -> f32 {
        self.get(wrap(x), 0.0, wrap(y))
    }

    fn get(&self, x_in: f64, y_in: f64, z_in: f64) -> f32 {
        let x = wrap(x_in) + self.inner.offset_x;
        let y = wrap(y_in) + self.inner.offset_y;
        let z = wrap(z_in) + self.inner.offset_z;
        let floor_x = math::floor_i(x);
        let floor_y = math::floor_i(y);
        let floor_z = math::floor_i(z);
        let rx = (x - floor_x as f64) as f32;
        let relative_y = y - floor_y as f64;
        let rz = (z - floor_z as f64) as f32;
        let fudged_ry = (relative_y - self.compute_fudge_y(y_in, relative_y)) as f32;
        self.inner.sample_and_lerp(
            floor_x,
            floor_y,
            floor_z,
            rx,
            fudged_ry,
            rz,
            relative_y as f32,
        )
    }

    fn add_to_volume(
        &self,
        buffer: &mut [f32],
        volume: &DensityVolume,
        xz_scale: f64,
        y_scale: f64,
        amplitude: f32,
    ) {
        const STACK_Y: usize = 64;
        let size_y = volume.size_y as usize;
        let make = |iy: usize| -> YSample {
            let original_y = volume.block_y(iy as i32) as f64 * y_scale;
            let y = wrap(original_y) + self.inner.offset_y;
            let floor_y = math::floor_i(y);
            let relative_y = y - floor_y as f64;
            let alpha_y = smoothstep(relative_y as f32);
            let fudged_ry = (relative_y - self.compute_fudge_y(original_y, relative_y)) as f32;
            YSample {
                floor_y,
                ry: fudged_ry,
                alpha_y,
            }
        };
        let mut y_stack = [YSample {
            floor_y: 0,
            ry: 0.0,
            alpha_y: 0.0,
        }; STACK_Y];
        let y_heap: Vec<YSample>;
        let y_samples: &[YSample] = if size_y <= STACK_Y {
            for (iy, slot) in y_stack[..size_y].iter_mut().enumerate() {
                *slot = make(iy);
            }
            &y_stack[..size_y]
        } else {
            y_heap = (0..size_y).map(make).collect();
            &y_heap
        };
        self.inner
            .add_with_y_samples(buffer, volume, xz_scale, y_samples, amplitude);
    }
}

#[derive(Debug, Clone)]
pub enum LayerNoise {
    Perlin(PerlinNoise),
    Smeared(SmearedPerlinNoise),
}

impl LayerNoise {
    fn get(&self, x: f64, y: f64, z: f64) -> f32 {
        match self {
            LayerNoise::Perlin(n) => {
                n.get(x, y, z)
            }
            LayerNoise::Smeared(n) => {
                n.get(x, y, z)
            }
        }
    }

    fn add_to_volume(
        &self,
        buffer: &mut [f32],
        volume: &DensityVolume,
        xz_scale: f64,
        y_scale: f64,
        amplitude: f32,
    ) {
        match self {
            LayerNoise::Perlin(n) => {
                n.add_to_volume(buffer, volume, xz_scale, y_scale, amplitude);
            }
            LayerNoise::Smeared(n) => {
                n.add_to_volume(buffer, volume, xz_scale, y_scale, amplitude);
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct Layer {
    pub noise: LayerNoise,
    pub frequency: f64,
    pub amplitude: f32,
}

/// `NoiseStack`: sum of scaled noises.
#[derive(Debug, Clone, Default)]
pub struct NoiseStack {
    pub layers: Vec<Layer>,
}

impl NoiseStack {
    pub fn builder() -> NoiseStackBuilder {
        NoiseStackBuilder::default()
    }

    pub fn layer(&self, index: usize) -> &Layer {
        &self.layers[index]
    }
}

#[derive(Default)]
pub struct NoiseStackBuilder {
    layers: Vec<Layer>,
}

impl NoiseStackBuilder {
    pub fn add(mut self, noise: LayerNoise, frequency: f64, amplitude: f32) -> Self {
        self.layers.push(Layer {
            noise,
            frequency,
            amplitude,
        });
        self
    }

    pub fn add_stack(mut self, stack: &NoiseStack, frequency: f64, amplitude: f32) -> Self {
        for layer in &stack.layers {
            self.layers.push(Layer {
                noise: layer.noise.clone(),
                frequency: layer.frequency * frequency,
                amplitude: layer.amplitude * amplitude,
            });
        }
        self
    }

    pub fn build(self) -> NoiseStack {
        NoiseStack {
            layers: self.layers,
        }
    }
}

impl Noise for NoiseStack {
    fn get2(&self, x: f64, y: f64) -> f32 {
        let mut value = 0.0f32;
        for layer in &self.layers {
            let frequency = layer.frequency;
            let v = match &layer.noise {
                LayerNoise::Perlin(n) => n.get2(x * frequency, y * frequency),
                LayerNoise::Smeared(n) => n.get2(x * frequency, y * frequency),
            };
            value += layer.amplitude * v;
        }
        value
    }

    fn get(&self, x: f64, y: f64, z: f64) -> f32 {
        let mut value = 0.0f32;
        for layer in &self.layers {
            let frequency = layer.frequency;
            value += layer.amplitude * layer.noise.get(x * frequency, y * frequency, z * frequency);
        }
        value
    }

    fn add_to_volume(
        &self,
        buffer: &mut [f32],
        volume: &DensityVolume,
        xz_scale: f64,
        y_scale: f64,
        amplitude: f32,
    ) {
        for layer in &self.layers {
            let frequency = layer.frequency;
            layer.noise.add_to_volume(
                buffer,
                volume,
                xz_scale * frequency,
                y_scale * frequency,
                amplitude * layer.amplitude,
            );
        }
    }
}
