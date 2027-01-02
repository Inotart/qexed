//! MC Wiki / vanilla 26.4.1 bytecode kernel audit regression vectors.
//!
//! Golden values in this file were produced by running a Java probe against
//! `joined-26.4.1.jar` (official Mojang mappings) with `Bootstrap.bootStrap()`.
//! Each test pins one audited formula so future refactors cannot silently
//! reintroduce float/double rounding or quantization drift.

use qexed_world::density::upscale::{Coefficients, compute_table};
use qexed_world::generator::aquifer::{floodedness_threshold, quantize_fluid_spread};
use qexed_world::generator::climate::{
    Parameter, ParameterPoint, TargetPoint, quantize_coord,
};
use qexed_world::noise::blended::{BlendedNoise, BlendedNoiseSampler};
use qexed_world::noise::random::RandomSource;

/// `BlendedNoise.compileSampler(WorldgenRandom.Algorithm.XOROSHIRO.newInstance(12345L))`
/// with `(xz_scale, y_scale, xz_factor, y_factor, smear_scale_multiplier) = (1,1,1,1,1)`.
/// Pins the exact `LIMIT_FACTOR = 0.9999847412109375` (32767/32768) constant.
#[test]
fn blended_noise_limit_factor_matches_vanilla() {
    let mut r = RandomSource::xoroshiro(12345);
    let sampler = BlendedNoiseSampler::new(
        &BlendedNoise {
            xz_scale: 1.0,
            y_scale: 1.0,
            xz_factor: 1.0,
            y_factor: 1.0,
            smear_scale_multiplier: 1.0,
        },
        &mut r,
    );
    let golden: &[(i32, i32, i32, u32)] = &[
        (0, 0, 0, 0xbdc6_c600),
        (1, 2, 3, 0x3e5f_7964),
        (17, -31, 43, 0xbdc9_2b40),
        (-64, 12, -90, 0x3c0a_8948),
    ];
    for &(x, y, z, bits) in golden {
        assert_eq!(
            sampler.sample_value(x, y, z).to_bits(),
            bits,
            "BlendedNoise at ({x}, {y}, {z})"
        );
    }
}

/// `Climate.quantizeCoord(float)` codec conversion of `ParameterPoint.offset`
/// uses float multiplication by `10000.0f`, not double multiplication.
#[test]
fn climate_offset_quantization_matches_vanilla() {
    let golden: &[(f64, i64)] = &[
        (0.174999997, 1750),
        (0.375, 3750),
        (0.175, 1750),
        (0.3, 3000),
        (0.7, 7000),
        (0.1, 1000),
        (0.29, 2900),
    ];
    for &(json_offset, expected) in golden {
        assert_eq!(
            quantize_coord(json_offset as f32),
            expected,
            "offset {json_offset}"
        );
    }
    // The JSON float 0.174999997 is quantized to 1750 by `Climate.quantizeCoord(float)`,
    // while a double multiplication by 10000.0 would truncate to 1749.
    assert_eq!((0.174999997f64 * 10000.0) as i64, 1749);
    // Verbatim Java probe / JSON golden literal; its f32 bits equal `0.175_f32`,
    // but keeping the original decimal form preserves traceability to the probe.
    #[allow(clippy::excessive_precision)]
    let golden_f32: f32 = 0.174999997;
    assert_eq!(quantize_coord(golden_f32), 1750);
}

/// `Parameter.distance(long)` and `ParameterPoint.fitness(TargetPoint)`.
#[test]
fn climate_parameter_fitness_matches_vanilla() {
    let p = Parameter::from_f32(0.1, 0.2);
    assert_eq!(p.distance(3000), 1001);
    assert_eq!(p.distance(1999), 0);
    assert_eq!(p.distance(1000), 0);

    let zero = Parameter::from_f32(0.0, 0.0);
    let point = ParameterPoint {
        temperature: p,
        humidity: zero,
        continentalness: zero,
        erosion: zero,
        depth: zero,
        weirdness: zero,
        offset: quantize_coord(0.001f32),
    };
    let target = TargetPoint {
        temperature: quantize_coord(0.15f32),
        humidity: 0,
        continentalness: 0,
        erosion: 0,
        depth: 0,
        weirdness: 0,
    };
    assert_eq!(point.fitness(&target), 105);
}

/// `Mth.quantize(fluidLevelSpreadNoise.sampleValue(...) * 10.0f, 3)` from
/// `Aquifer.NoiseBasedAquifer.computeRandomizedFluidSurfaceLevel`.
#[test]
fn aquifer_spread_quantization_matches_vanilla() {
    let golden: &[(f32, i32)] = &[
        (0.9, 9),
        (-0.9, -9),
        (0.3, 3),
        (-0.3, -3),
        (0.6, 6),
        (0.5, 3),
    ];
    for &(noise, expected) in golden {
        assert_eq!(
            quantize_fluid_spread(noise),
            expected,
            "spread noise {noise}"
        );
    }
    // 0.9f as f64 * 10.0 -> floor(8.99999976158142 / 3) * 3 = 6 (vanilla: 9).
    assert_ne!(
        quantize_fluid_spread(0.9f32),
        ((0.9f32 as f64 * 10.0) / 3.0).floor() as i32 * 3
    );
}

/// `Mth.map(floodednessFactor, 1.0, 0.0, -0.3, 0.8)` and `(-0.8, 0.4)`,
/// compared bit-for-bit against the Java probe.
#[test]
fn aquifer_floodedness_thresholds_match_vanilla() {
    let golden: &[(f64, u64, u64)] = &[
        (0.0, 0x3fe9_9999_9999_999a, 0x3fd9_9999_9999_999c),
        (0.05, 0x3fe7_d70a_3d70_a3d6, 0x3fd5_c28f_5c28_f5c4),
        (0.1, 0x3fe6_147a_e147_ae16, 0x3fd1_eb85_1eb8_51f0),
        (0.25, 0x3fe0_cccc_cccc_ccce, 0x3fb9_9999_9999_99a0),
        (0.5, 0x3fd0_0000_0000_0001, 0xbfc9_9999_9999_9998),
        (0.75, 0xbf99_9999_9999_9990, 0xbfe0_0000_0000_0000),
        (1.0, 0xbfd3_3333_3333_3333, 0xbfe9_9999_9999_999a),
    ];
    for &(factor, full_bits, partial_bits) in golden {
        assert_eq!(
            floodedness_threshold(factor, true).to_bits(),
            full_bits,
            "full threshold at {factor}"
        );
        assert_eq!(
            floodedness_threshold(factor, false).to_bits(),
            partial_bits,
            "partial threshold at {factor}"
        );
    }
}

/// `Upscaler.Coefficients.compute` for cubic and cubic B-spline modes.
#[test]
fn upscaler_coefficients_match_vanilla() {
    use qexed_world::density::ast::UpscaleMode;
    let table = compute_table(4, UpscaleMode::InterpolateCubic);
    let Some(Coefficients::Cubic(c1, c2, c3, c4)) = table.get(1).copied() else {
        panic!("expected cubic coefficients");
    };
    assert_eq!((c1, c2, c3, c4), (-0.0703125, 0.8671875, 0.2265625, -0.0234375));

    let table = compute_table(4, UpscaleMode::BSplineCubic);
    let Some(Coefficients::Cubic(c1, c2, c3, c4)) = table.get(1).copied() else {
        panic!("expected cubic B-spline coefficients");
    };
    assert_eq!(
        (c1, c2, c3, c4),
        (0.0703125, 0.6119792, 0.31510416, 0.0026041667)
    );
}
