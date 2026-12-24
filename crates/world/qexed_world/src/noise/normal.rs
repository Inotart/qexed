//! `NormalNoise` and `LegacyFbmInitializer` (26.4.1).

use crate::noise::perlin::{LayerNoise, NoiseStack, PerlinNoise};
use crate::noise::random::RandomSource;

const INPUT_FACTOR: f64 = 1.0181268882175227;
const TARGET_DEVIATION: f64 = 0.3333333333333333;
const STANDARD_DEVIATION: f64 = 0.2702247831245211;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Normalization {
    Disabled,
    Enabled,
    Legacy,
}

#[derive(Debug, Clone)]
pub struct NormalNoiseParameters {
    pub base_amplitude: f64,
    pub base_octave: i32,
    pub octave_count: i32,
    pub normalize: Normalization,
    pub amplitude_modifiers: Vec<f64>,
}

impl Default for NormalNoiseParameters {
    fn default() -> Self {
        Self {
            base_amplitude: 1.0,
            base_octave: 0,
            octave_count: 1,
            normalize: Normalization::Enabled,
            amplitude_modifiers: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
struct OctaveInfo {
    octave_index: i32,
    frequency: f64,
    amplitude: f64,
}

impl OctaveInfo {
    fn seed(&self) -> String {
        format!("octave_{}", self.octave_index)
    }
    fn abs_amplitude(&self) -> f64 {
        self.amplitude.abs()
    }
}

#[derive(Debug, Clone)]
pub struct NormalNoise {
    pub parameters: NormalNoiseParameters,
    octaves: Vec<OctaveInfo>,
    normalization_factor: f64,
}

impl NormalNoise {
    pub fn new(parameters: NormalNoiseParameters) -> Self {
        let octaves = build_octaves(
            parameters.base_octave,
            parameters.base_amplitude,
            parameters.octave_count,
            parameters.normalize != Normalization::Disabled,
            &parameters.amplitude_modifiers,
        );
        let target_amplitude: f64 = octaves.iter().map(|o| o.abs_amplitude()).sum();
        let mut normalization_factor = compute_normalization_factor(target_amplitude, &octaves);
        if parameters.normalize == Normalization::Legacy && normalization_factor != 0.0 {
            let parity = compute_parity_normalization_factor(
                parameters.base_amplitude,
                parameters.octave_count,
                &parameters.amplitude_modifiers,
            );
            normalization_factor = parity;
        }
        Self {
            parameters,
            octaves,
            normalization_factor,
        }
    }

    /// `NormalNoise.create(RandomSource)`.
    pub fn create(&self, random: &mut RandomSource) -> NoiseStack {
        let first_random = random.fork_positional();
        let second_random = random.fork_positional();
        let mut stack = NoiseStack::builder();
        for octave in &self.octaves {
            let seed = octave.seed();
            let mut first = first_random.from_hash_of(&seed);
            let mut second = second_random.from_hash_of(&seed);
            let first_noise = PerlinNoise::new(&mut first);
            let second_noise = PerlinNoise::new(&mut second);
            let value_factor = (self.normalization_factor * octave.amplitude) as f32;
            stack = stack
                .add(
                    LayerNoise::Perlin(first_noise),
                    octave.frequency,
                    value_factor,
                )
                .add(
                    LayerNoise::Perlin(second_noise),
                    octave.frequency * INPUT_FACTOR,
                    value_factor,
                );
        }
        stack.build()
    }

    /// Deprecated `NormalNoise.createForLegacyNetherBiome`.
    pub fn create_for_legacy_nether_biome(&self, random: &mut RandomSource) -> NoiseStack {
        let amplitudes: Vec<f64> = if self.parameters.amplitude_modifiers.is_empty() {
            vec![1.0; self.parameters.octave_count as usize]
        } else {
            self.parameters.amplitude_modifiers.clone()
        };
        let first =
            create_for_legacy_nether_biome(random, self.parameters.base_octave, &amplitudes);
        let second =
            create_for_legacy_nether_biome(random, self.parameters.base_octave, &amplitudes);
        let value_factor = (self.normalization_factor * self.parameters.base_amplitude) as f32;
        NoiseStack::builder()
            .add_stack(&first, 1.0, value_factor)
            .add_stack(&second, INPUT_FACTOR, value_factor)
            .build()
    }
}

fn get_amplitude_modifier(amplitude_modifiers: &[f64], index: i32) -> f64 {
    if amplitude_modifiers.is_empty() {
        1.0
    } else {
        amplitude_modifiers[index as usize]
    }
}

fn build_octaves(
    base_octave: i32,
    base_amplitude: f64,
    octave_count: i32,
    normalize: bool,
    amplitude_modifiers: &[f64],
) -> Vec<OctaveInfo> {
    let mut frequency = 2.0f64.powf(base_octave as f64);
    let mut amplitude = base_amplitude;
    if normalize {
        amplitude = base_amplitude
            * (0.5f64.powf(-(octave_count as f64 - 1.0))
                / (0.5f64.powf(-(octave_count as f64)) - 1.0));
    }
    let mut octaves = Vec::with_capacity(octave_count as usize);
    for i in 0..octave_count {
        let modifier = get_amplitude_modifier(amplitude_modifiers, i);
        if modifier != 0.0 {
            octaves.push(OctaveInfo {
                octave_index: base_octave + i,
                frequency,
                amplitude: amplitude * modifier,
            });
        }
        frequency *= 2.0;
        amplitude *= 0.5;
    }
    octaves
}

fn compute_normalization_factor(target_amplitude: f64, octaves: &[OctaveInfo]) -> f64 {
    let mut variance = 0.0;
    for octave in octaves {
        let layer_deviation = STANDARD_DEVIATION * octave.abs_amplitude();
        variance += layer_deviation * layer_deviation;
    }
    let input_deviation = variance.sqrt();
    if input_deviation == 0.0 {
        return 0.0;
    }
    let input_sum_deviation = input_deviation * 2.0f64.sqrt();
    let target_deviation = target_amplitude * TARGET_DEVIATION;
    target_deviation / input_sum_deviation
}

fn compute_parity_normalization_factor(
    base_amplitude: f64,
    octave_count: i32,
    amplitude_modifiers: &[f64],
) -> f64 {
    let mut min_octave = i32::MAX;
    let mut max_octave = i32::MIN;
    for i in 0..octave_count {
        let modifier = get_amplitude_modifier(amplitude_modifiers, i);
        if modifier != 0.0 {
            min_octave = min_octave.min(i);
            max_octave = max_octave.max(i);
        }
    }
    let octave_span = max_octave - min_octave;
    let parity_expected_deviation = 0.1 * (1.0 + 1.0 / (octave_span as f64 + 1.0));
    base_amplitude * 0.5 * TARGET_DEVIATION / parity_expected_deviation
}

/// `LegacyFbmInitializer.createForLegacyNetherBiome`.
pub fn create_for_legacy_nether_biome(
    random: &mut RandomSource,
    first_octave: i32,
    amplitudes: &[f64],
) -> NoiseStack {
    let octaves = amplitudes.len() as i32;
    let zero_octave_index = -first_octave;
    let mut noise_levels: Vec<Option<PerlinNoise>> = vec![None; octaves as usize];
    let zero_octave = PerlinNoise::new(random);
    if zero_octave_index >= 0
        && zero_octave_index < octaves
        && amplitudes[zero_octave_index as usize] != 0.0
    {
        noise_levels[zero_octave_index as usize] = Some(zero_octave);
    }
    for i in (0..zero_octave_index).rev() {
        if i < octaves {
            if amplitudes[i as usize] != 0.0 {
                noise_levels[i as usize] = Some(PerlinNoise::new(random));
            } else {
                random.consume_count(262);
            }
        } else {
            random.consume_count(262);
        }
    }
    let non_null = noise_levels.iter().filter(|n| n.is_some()).count();
    let non_zero = amplitudes.iter().filter(|a| **a != 0.0).count();
    assert_eq!(
        non_null, non_zero,
        "Failed to create correct number of noise levels"
    );
    assert!(
        zero_octave_index >= octaves - 1,
        "Positive octaves are temporarily disabled"
    );
    let mut factor = 2.0f64.powf(-(zero_octave_index as f64));
    let mut value_factor = 2.0f64.powf((octaves - 1) as f64) / (2.0f64.powf(octaves as f64) - 1.0);
    let mut stack = NoiseStack::builder();
    for (ix, level) in noise_levels.into_iter().enumerate() {
        if let Some(noise) = level {
            stack = stack.add(
                LayerNoise::Perlin(noise),
                factor,
                (value_factor * amplitudes[ix]) as f32,
            );
        }
        factor *= 2.0;
        value_factor /= 2.0;
    }
    stack.build()
}

impl NormalNoise {
    /// `NormalNoise.createParity(int firstOctave, double... amplitudes)`.
    pub fn create_parity(first_octave: i32, amplitudes: &[f64]) -> Self {
        assert!(!amplitudes.is_empty(), "Need at least 1 amplitude");
        let mut params = NormalNoiseParameters {
            base_amplitude: compute_parity_base_amplitude(first_octave, amplitudes),
            base_octave: first_octave,
            octave_count: amplitudes.len() as i32,
            normalize: Normalization::Enabled,
            amplitude_modifiers: Vec::new(),
        };
        for (i, m) in amplitudes.iter().enumerate() {
            if *m != 1.0 {
                if params.amplitude_modifiers.is_empty() {
                    params.amplitude_modifiers = vec![1.0; amplitudes.len()];
                }
                params.amplitude_modifiers[i] = *m;
            }
        }
        Self::new(params)
    }
}

fn compute_parity_base_amplitude(base_octave: i32, amplitudes: &[f64]) -> f64 {
    let octaves = build_octaves(base_octave, 1.0, amplitudes.len() as i32, true, amplitudes);
    let target_amplitude: f64 = octaves.iter().map(|o| o.abs_amplitude()).sum();
    let new_norm = compute_normalization_factor(target_amplitude, &octaves);
    if new_norm == 0.0 {
        1.0
    } else {
        let old_norm =
            compute_parity_normalization_factor(1.0, amplitudes.len() as i32, amplitudes);
        old_norm / new_norm
    }
}
