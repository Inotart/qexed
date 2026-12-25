//! Math helpers mirroring `net.minecraft.util.Mth` used by the world generator.

#[inline]
pub fn lerp_f(alpha: f32, p0: f32, p1: f32) -> f32 {
    p0 + alpha * (p1 - p0)
}

#[inline]
pub fn lerp_d(alpha: f64, p0: f64, p1: f64) -> f64 {
    p0 + alpha * (p1 - p0)
}

#[inline]
pub fn lerp2_f(a1: f32, a2: f32, x00: f32, x10: f32, x01: f32, x11: f32) -> f32 {
    lerp_f(a2, lerp_f(a1, x00, x10), lerp_f(a1, x01, x11))
}

#[inline]
pub fn lerp3_f(
    a1: f32,
    a2: f32,
    a3: f32,
    x000: f32,
    x100: f32,
    x010: f32,
    x110: f32,
    x001: f32,
    x101: f32,
    x011: f32,
    x111: f32,
) -> f32 {
    lerp_f(
        a3,
        lerp2_f(a1, a2, x000, x100, x010, x110),
        lerp2_f(a1, a2, x001, x101, x011, x111),
    )
}

#[inline]
pub fn smoothstep(x: f32) -> f32 {
    x * x * x * (x * (x * 6.0 - 15.0) + 10.0)
}

#[inline]
pub fn smoothstep_derivative(x: f32) -> f32 {
    30.0 * x * x * (x - 1.0) * (x - 1.0)
}

#[inline]
pub fn square_f(x: f32) -> f32 {
    x * x
}

#[inline]
pub fn cube_f(x: f32) -> f32 {
    x * x * x
}

/// `Mth.getSeed(x, y, z)`.
#[inline]
pub fn seed(x: i32, y: i32, z: i32) -> i64 {
    let mut s = (x as i64).wrapping_mul(3129871) ^ (z as i64).wrapping_mul(116129781) ^ (y as i64);
    s = s
        .wrapping_mul(s)
        .wrapping_mul(42317861)
        .wrapping_add(s.wrapping_mul(11));
    s >> 16
}

/// `Mth.clampedLerp(f32, f32, f32)`.
#[inline]
pub fn clamped_lerp_f(factor: f32, min: f32, max: f32) -> f32 {
    if factor < 0.0 {
        min
    } else if factor > 1.0 {
        max
    } else {
        lerp_f(factor, min, max)
    }
}

#[inline]
pub fn clamped_lerp_d(factor: f64, min: f64, max: f64) -> f64 {
    if factor < 0.0 {
        min
    } else if factor > 1.0 {
        max
    } else {
        lerp_d(factor, min, max)
    }
}

/// `Mth.inverseLerp(f32, f32, f32)`.
#[inline]
pub fn inverse_lerp_f(value: f32, min: f32, max: f32) -> f32 {
    (value - min) / (max - min)
}

/// Java `(int) Math.floor(v)`.
///
/// Implemented without `f64::floor` so it inlines into integer truncation +
/// compare (the baseline x86-64 target otherwise emits a libm `floor` call).
/// Matches Rust's saturating `floor(v) as i32` for all inputs, including
/// out-of-range values and NaN.
#[inline]
pub fn floor_i(v: f64) -> i32 {
    let t = v as i32;
    if (t as f64) > v {
        t.saturating_sub(1)
    } else {
        t
    }
}

#[inline]
pub fn floor_f(v: f32) -> i32 {
    let t = v as i32;
    if (t as f32) > v {
        t.saturating_sub(1)
    } else {
        t
    }
}

/// `Math.floor(double)` returning `f64` (inlined; no libm call).
#[inline]
pub fn floor_d(v: f64) -> f64 {
    if !(v.abs() < 4.503599627370496e15) {
        return v;
    }
    let t = v as i64;
    let tf = t as f64;
    if tf > v {
        tf - 1.0
    } else {
        tf
    }
}

/// `Math.ceil(double)` returning `f64` (inlined; no libm call).
#[inline]
pub fn ceil_d(v: f64) -> f64 {
    if !(v.abs() < 4.503599627370496e15) {
        return v;
    }
    let t = v as i64;
    let tf = t as f64;
    if tf < v {
        tf + 1.0
    } else {
        tf
    }
}

/// `Math.floorDiv(a, b)` for positive/negative ints.
#[inline]
pub fn floor_div(a: i32, b: i32) -> i32 {
    a.div_euclid(b)
}

#[inline]
pub fn floor_mod(a: i32, b: i32) -> i32 {
    a.rem_euclid(b)
}

const SIN_SCALE: f64 = 10430.378350470453;

fn sin_table() -> &'static [f32; 65536] {
    static TABLE: std::sync::OnceLock<Box<[f32; 65536]>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let mut sin = vec![0.0f32; 65536];
        for (i, slot) in sin.iter_mut().enumerate() {
            *slot = (i as f64 / SIN_SCALE).sin() as f32;
        }
        sin[0] = 0.0;
        sin[16384] = 1.0;
        sin[32768] = 0.0;
        sin[49152] = -1.0;
        sin.into_boxed_slice().try_into().ok().unwrap()
    })
}

/// `Mth.sin(double)`.
pub fn mth_sin(i: f64) -> f32 {
    let table = sin_table();
    if i >= 0.0 {
        table[((i * SIN_SCALE + 0.5) as i64 & 65535) as usize]
    } else {
        -table[((-i * SIN_SCALE + 0.5) as i64 & 65535) as usize]
    }
}

/// `Mth.cos(double)`.
pub fn mth_cos(i: f64) -> f32 {
    let table = sin_table();
    if i >= 0.0 {
        table[((i * SIN_SCALE + 16384.0 + 0.5) as i64 & 65535) as usize]
    } else {
        table[((-i * SIN_SCALE + 16384.0 + 0.5) as i64 & 65535) as usize]
    }
}

/// `Ease.inOutSine(x)`.
#[inline]
pub fn ease_in_out_sine(x: f32) -> f32 {
    let angle = std::f32::consts::PI * x;
    -(mth_cos(angle as f64) - 1.0) / 2.0
}

/// `Mth.floor(double)`.
#[inline]
pub fn mth_floor(v: f64) -> i32 {
    floor_i(v)
}

/// `Mth.ceil(double)`.
#[inline]
pub fn mth_ceil(v: f64) -> i32 {
    let t = v as i32;
    if (t as f64) < v {
        t.saturating_add(1)
    } else {
        t
    }
}

/// `Mth.length(double, double, double)`.
#[inline]
pub fn mth_length3(x: f64, y: f64, z: f64) -> f64 {
    (x * x + y * y + z * z).sqrt()
}
