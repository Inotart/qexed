//! `old_blended_noise` (BlendedNoise + FBM stacks).

use crate::noise::perlin::{LayerNoise, Noise, NoiseStack, SmearedPerlinNoise};
use crate::noise::random::RandomSource;

const BASE_SCALE: f64 = 684.412;
const LIMIT_FACTOR: f64 = 0.99998474;
const MAIN_FACTOR: f64 = 12.75;
const LIMIT_FIRST_OCTAVE: i32 = -15;
const MAIN_FIRST_OCTAVE: i32 = -7;

#[derive(Debug, Clone)]
pub struct BlendedNoise {
    pub xz_scale: f64,
    pub y_scale: f64,
    pub xz_factor: f64,
    pub y_factor: f64,
    pub smear_scale_multiplier: f64,
}

#[derive(Debug, Clone)]
pub struct BlendedNoiseFbmSet {
    pub min_limit_noise: NoiseStack,
    pub max_limit_noise: NoiseStack,
    pub main_noise: NoiseStack,
}

impl BlendedNoise {
    pub fn xz_multiplier(&self) -> f64 {
        BASE_SCALE * self.xz_scale
    }

    pub fn y_multiplier(&self) -> f64 {
        BASE_SCALE * self.y_scale
    }

    pub fn create_fbm_set(&self, random: &mut RandomSource) -> BlendedNoiseFbmSet {
        let limit_smear_scale_y = self.y_multiplier() * self.smear_scale_multiplier;
        let main_smear_scale_y = limit_smear_scale_y / self.y_factor;
        let min_limit_noise = create_fbm(
            random,
            LIMIT_FIRST_OCTAVE,
            limit_smear_scale_y,
            LIMIT_FACTOR,
        );
        let max_limit_noise = create_fbm(
            random,
            LIMIT_FIRST_OCTAVE,
            limit_smear_scale_y,
            LIMIT_FACTOR,
        );
        let main_noise = create_fbm(random, MAIN_FIRST_OCTAVE, main_smear_scale_y, MAIN_FACTOR);
        BlendedNoiseFbmSet {
            min_limit_noise,
            max_limit_noise,
            main_noise,
        }
    }
}

/// `BlendedNoise.createFbm`.
pub fn create_fbm(
    random: &mut RandomSource,
    first_octave: i32,
    smear_scale_y: f64,
    mut value_factor: f64,
) -> NoiseStack {
    assert!(first_octave <= 0, "firstOctave>0");
    let octaves = -first_octave + 1;
    let mut factor = 1.0f64;
    value_factor /= 2.0f64.powf(octaves as f64) - 1.0;
    let mut stack = NoiseStack::builder();
    for _ in (0..octaves).rev() {
        let noise = SmearedPerlinNoise::new(random, smear_scale_y * factor);
        stack = stack.add(LayerNoise::Smeared(noise), factor, value_factor as f32);
        factor /= 2.0;
        value_factor *= 2.0;
    }
    stack.build()
}

/// Compiled `old_blended_noise` sampler: lerp(clamp(main + 0.5, 0, 1), min_limit, max_limit).
#[derive(Debug, Clone)]
pub struct BlendedNoiseSampler {
    pub min_limit_noise: NoiseStack,
    pub max_limit_noise: NoiseStack,
    pub main_noise: NoiseStack,
    pub xz_multiplier: f64,
    pub y_multiplier: f64,
    pub xz_factor: f64,
    pub y_factor: f64,
}

impl BlendedNoiseSampler {
    pub fn new(noise: &BlendedNoise, random: &mut RandomSource) -> Self {
        let fbms = noise.create_fbm_set(random);
        Self {
            min_limit_noise: fbms.min_limit_noise,
            max_limit_noise: fbms.max_limit_noise,
            main_noise: fbms.main_noise,
            xz_multiplier: noise.xz_multiplier(),
            y_multiplier: noise.y_multiplier(),
            xz_factor: noise.xz_factor,
            y_factor: noise.y_factor,
        }
    }

    #[inline]
    pub fn sample_value(&self, x: i32, y: i32, z: i32) -> f32 {
        let fx = x as f64;
        let fy = y as f64;
        let fz = z as f64;
        let main = self.main_noise.get(
            fx * (self.xz_multiplier / self.xz_factor),
            fy * (self.y_multiplier / self.y_factor),
            fz * (self.xz_multiplier / self.xz_factor),
        );
        let choice = (main + 0.5f32).clamp(0.0, 1.0);
        let min = self.min_limit_noise.get(
            fx * self.xz_multiplier,
            fy * self.y_multiplier,
            fz * self.xz_multiplier,
        );
        let max = self.max_limit_noise.get(
            fx * self.xz_multiplier,
            fy * self.y_multiplier,
            fz * self.xz_multiplier,
        );
        // LerpFunction.Sampler: first + alpha * (second - first)
        min + choice * (max - min)
    }
}
