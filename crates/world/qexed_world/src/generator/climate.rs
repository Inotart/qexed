//! Port of vanilla 26.4.1 `Climate` parameter/fitness and `Climate.Sampler`.

use std::sync::Arc;

use crate::density::Sampler;
use crate::math;

pub const QUANTIZATION_FACTOR: f32 = 10000.0;

#[inline]
pub fn quantize_coord(coord: f32) -> i64 {
    (coord * QUANTIZATION_FACTOR) as i64
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parameter {
    pub min: i64,
    pub max: i64,
}

impl Parameter {
    pub fn from_f32(min: f32, max: f32) -> Self {
        Self {
            min: quantize_coord(min),
            max: quantize_coord(max),
        }
    }

    #[inline]
    pub fn distance(&self, target: i64) -> i64 {
        let above = target - self.max + 1;
        let below = self.min - target;
        if above > 0 { above } else { below.max(0) }
    }
}

#[derive(Debug, Clone)]
pub struct ParameterPoint {
    pub temperature: Parameter,
    pub humidity: Parameter,
    pub continentalness: Parameter,
    pub erosion: Parameter,
    pub depth: Parameter,
    pub weirdness: Parameter,
    pub offset: i64,
}

impl ParameterPoint {
    pub fn fitness(&self, target: &TargetPoint) -> i64 {
        sq(self.temperature.distance(target.temperature))
            .wrapping_add(sq(self.humidity.distance(target.humidity)))
            .wrapping_add(sq(self.continentalness.distance(target.continentalness)))
            .wrapping_add(sq(self.erosion.distance(target.erosion)))
            .wrapping_add(sq(self.depth.distance(target.depth)))
            .wrapping_add(sq(self.weirdness.distance(target.weirdness)))
            .wrapping_add(sq(self.offset))
    }
}

#[inline]
fn sq(v: i64) -> i64 {
    v.wrapping_mul(v)
}

#[derive(Debug, Clone, Copy)]
pub struct TargetPoint {
    pub temperature: i64,
    pub humidity: i64,
    pub continentalness: i64,
    pub erosion: i64,
    pub depth: i64,
    pub weirdness: i64,
}

pub struct ClimateSampler {
    pub temperature: Arc<dyn Sampler>,
    pub humidity: Arc<dyn Sampler>,
    pub continentalness: Arc<dyn Sampler>,
    pub erosion: Arc<dyn Sampler>,
    pub depth: Arc<dyn Sampler>,
    pub weirdness: Arc<dyn Sampler>,
}

impl ClimateSampler {
    pub fn sample(
        &self,
        ctx: &mut crate::density::SamplerContext,
        quart_x: i32,
        quart_y: i32,
        quart_z: i32,
    ) -> TargetPoint {
        let x = quart_x << 2;
        let y = quart_y << 2;
        let z = quart_z << 2;
        TargetPoint {
            temperature: quantize_coord(self.temperature.sample_value(ctx, x, y, z)),
            humidity: quantize_coord(self.humidity.sample_value(ctx, x, y, z)),
            continentalness: quantize_coord(self.continentalness.sample_value(ctx, x, y, z)),
            erosion: quantize_coord(self.erosion.sample_value(ctx, x, y, z)),
            depth: quantize_coord(self.depth.sample_value(ctx, x, y, z)),
            weirdness: quantize_coord(self.weirdness.sample_value(ctx, x, y, z)),
        }
    }
}

pub struct ParameterList<T> {
    entries: Vec<(ParameterPoint, T)>,
}

impl<T> ParameterList<T> {
    pub fn new(entries: Vec<(ParameterPoint, T)>) -> Self {
        Self { entries }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn entries(&self) -> &[(ParameterPoint, T)] {
        &self.entries
    }

    /// Finds the entry with minimum fitness (equivalent to `RTree.search`).
    pub fn find_value(&self, target: &TargetPoint) -> &T {
        let mut best: Option<(&T, i64)> = None;
        for (point, value) in &self.entries {
            let fitness = point.fitness(target);
            if best.as_ref().is_none_or(|(_, bf)| fitness < *bf) {
                best = Some((value, fitness));
            }
        }
        best.expect("empty climate parameter list").0
    }
}

pub fn clamped_map(value: f64, old_min: f64, old_max: f64, new_min: f64, new_max: f64) -> f64 {
    let inv = (value - old_min) / (old_max - old_min);
    math::clamped_lerp_d(inv, new_min, new_max)
}
