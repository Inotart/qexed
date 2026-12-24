//! `SimplexNoise` (2D used by `end_outer_islands`).

use crate::math;
use crate::noise::perlin::{GRADIENT, Noise};
use crate::noise::random::RandomSource;

const SQRT_3: f64 = 1.7320508075688772;
const F2: f64 = 0.5 * (SQRT_3 - 1.0);
const G2: f64 = (3.0 - SQRT_3) / 6.0;

#[derive(Debug, Clone)]
pub struct SimplexNoise {
    perms: [u8; 256],
    offset_x: f64,
    offset_y: f64,
    offset_z: f64,
}

impl SimplexNoise {
    pub fn new(random: &mut RandomSource, discard_noise_offset: bool) -> Self {
        let scale = if discard_noise_offset { 0.0 } else { 256.0 };
        let offset_x = random.next_double() * scale;
        let offset_y = random.next_double() * scale;
        // Vanilla's GradientNoise always consumes all three offset draws even
        // when SimplexNoise only samples in 2D or the offsets are discarded.
        let offset_z = random.next_double() * scale;
        let mut perms = [0u8; 256];
        for (i, p) in perms.iter_mut().enumerate() {
            *p = i as u8;
        }
        for i in 0..256 {
            let offset = random.next_int_bound(256 - i as i32) as usize;
            perms.swap(i, offset + i);
        }
        Self {
            perms,
            offset_x,
            offset_y,
            offset_z,
        }
    }

    #[inline]
    fn permute(&self, x: i32) -> i32 {
        (self.perms[(x & 0xFF) as usize] & 0xFF) as i32
    }

    fn corner_noise3d(index: i32, x: f64, y: f64, z: f64, base: f64) -> f64 {
        let mut t0 = base - x * x - y * y - z * z;
        if t0 < 0.0 {
            0.0
        } else {
            t0 *= t0;
            let g = GRADIENT[(index % 12) as usize];
            t0 * t0 * (g[0] as f64 * x + g[1] as f64 * y + g[2] as f64 * z)
        }
    }

    /// 2D simplex noise (`get(double xin, double yin)`).
    pub fn get2(&self, xin: f64, yin: f64) -> f32 {
        let xin = xin + self.offset_x;
        let yin = yin + self.offset_y;
        let s = (xin + yin) * F2;
        let i = math::floor_i(xin + s);
        let j = math::floor_i(yin + s);
        let t = (i + j) as f64 * G2;
        let x0_origin = i as f64 - t;
        let y0_origin = j as f64 - t;
        let x0 = xin - x0_origin;
        let y0 = yin - y0_origin;
        let (i1, j1) = if x0 > y0 { (1, 0) } else { (0, 1) };
        let x1 = x0 - i1 as f64 + G2;
        let y1 = y0 - j1 as f64 + G2;
        let x2 = x0 - 1.0 + 2.0 * G2;
        let y2 = y0 - 1.0 + 2.0 * G2;
        let ii = i & 0xFF;
        let jj = j & 0xFF;
        let gi0 = self.permute(ii + self.permute(jj)) % 12;
        let gi1 = self.permute(ii + i1 + self.permute(jj + j1)) % 12;
        let gi2 = self.permute(ii + 1 + self.permute(jj + 1)) % 12;
        let n0 = Self::corner_noise3d(gi0, x0, y0, 0.0, 0.5);
        let n1 = Self::corner_noise3d(gi1, x1, y1, 0.0, 0.5);
        let n2 = Self::corner_noise3d(gi2, x2, y2, 0.0, 0.5);
        (70.0 * (n0 + n1 + n2)) as f32
    }

    /// 3D simplex noise (`get(double xin, double yin, double zin)`).
    pub fn get3(&self, xin: f64, yin: f64, zin: f64) -> f32 {
        let xin = xin + self.offset_x;
        let yin = yin + self.offset_y;
        let zin = zin + self.offset_z;
        let s = (xin + yin + zin) * 0.3333333333333333;
        let i = math::floor_i(xin + s);
        let j = math::floor_i(yin + s);
        let k = math::floor_i(zin + s);
        let t = (i + j + k) as f64 * 0.16666666666666666;
        let x0 = xin - (i as f64 - t);
        let y0 = yin - (j as f64 - t);
        let z0 = zin - (k as f64 - t);

        let (i1, j1, k1, i2, j2, k2) = if x0 >= y0 {
            if y0 >= z0 {
                (1, 0, 0, 1, 1, 0)
            } else if x0 >= z0 {
                (1, 0, 0, 1, 0, 1)
            } else {
                (0, 0, 1, 1, 0, 1)
            }
        } else if y0 < z0 {
            (0, 0, 1, 0, 1, 1)
        } else if x0 < z0 {
            (0, 1, 0, 0, 1, 1)
        } else {
            (0, 1, 0, 1, 1, 0)
        };

        let x1 = x0 - i1 as f64 + 0.16666666666666666;
        let y1 = y0 - j1 as f64 + 0.16666666666666666;
        let z1 = z0 - k1 as f64 + 0.16666666666666666;
        let x2 = x0 - i2 as f64 + 0.3333333333333333;
        let y2 = y0 - j2 as f64 + 0.3333333333333333;
        let z2 = z0 - k2 as f64 + 0.3333333333333333;
        let x3 = x0 - 1.0 + 0.5;
        let y3 = y0 - 1.0 + 0.5;
        let z3 = z0 - 1.0 + 0.5;
        let ii = i & 0xFF;
        let jj = j & 0xFF;
        let kk = k & 0xFF;
        let gi0 = self.permute(ii + self.permute(jj + self.permute(kk))) % 12;
        let gi1 = self.permute(ii + i1 + self.permute(jj + j1 + self.permute(kk + k1))) % 12;
        let gi2 = self.permute(ii + i2 + self.permute(jj + j2 + self.permute(kk + k2))) % 12;
        let gi3 = self.permute(ii + 1 + self.permute(jj + 1 + self.permute(kk + 1))) % 12;
        let n0 = Self::corner_noise3d(gi0, x0, y0, z0, 0.6);
        let n1 = Self::corner_noise3d(gi1, x1, y1, z1, 0.6);
        let n2 = Self::corner_noise3d(gi2, x2, y2, z2, 0.6);
        let n3 = Self::corner_noise3d(gi3, x3, y3, z3, 0.6);
        (32.0 * (n0 + n1 + n2 + n3)) as f32
    }
}

impl Noise for SimplexNoise {
    fn get2(&self, x: f64, y: f64) -> f32 {
        SimplexNoise::get2(self, x, y)
    }

    fn get(&self, x: f64, y: f64, z: f64) -> f32 {
        self.get3(x, y, z)
    }
}
