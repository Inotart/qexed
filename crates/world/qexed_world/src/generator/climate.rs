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
    by_depth: Vec<Node>,
}

// For larger values the wrapping fitness need not be monotone. Use the
// original scan outside this range (7 * (2 * LIMIT + 1)^2 fits in i64).
const LIMIT: u64 = 500_000_000;

impl TargetPoint {
    fn indexable(&self) -> bool {
        [
            self.temperature,
            self.humidity,
            self.continentalness,
            self.erosion,
            self.depth,
            self.weirdness,
        ]
        .iter()
        .all(|v| v.unsigned_abs() <= LIMIT)
    }
}

struct Node {
    bounds: ParameterPoint,
    first: usize,
    children: Option<Box<[Node; 2]>>,
}

impl ParameterPoint {
    fn axes(&self) -> [Parameter; 6] {
        [
            self.temperature,
            self.humidity,
            self.continentalness,
            self.erosion,
            self.depth,
            self.weirdness,
        ]
    }
}

impl Node {
    fn build<T>(entries: &[(ParameterPoint, T)], indices: &mut [usize]) -> Self {
        if indices.len() == 1 {
            let first = indices[0];
            return Self {
                bounds: entries[first].0.clone(),
                first,
                children: None,
            };
        }
        // Split on the widest spread of interval centres, not interval width:
        // an unconstrained climate axis offers no useful separation.
        let mut low = [i64::MAX; 6];
        let mut high = [i64::MIN; 6];
        for &i in indices.iter() {
            for (d, p) in entries[i].0.axes().iter().enumerate() {
                low[d] = low[d].min(p.min + p.max);
                high[d] = high[d].max(p.min + p.max);
            }
        }
        let axis = (0..6).max_by_key(|&d| high[d] - low[d]).unwrap();
        let mid = indices.len() / 2;
        indices.select_nth_unstable_by_key(mid, |&i| {
            let p = entries[i].0.axes()[axis];
            p.min + p.max
        });
        let (a, b) = indices.split_at_mut(mid);
        let a = Self::build(entries, a);
        let b = Self::build(entries, b);
        let union = |p: Parameter, q: Parameter| Parameter {
            min: p.min.min(q.min),
            max: p.max.max(q.max),
        };
        let p = &a.bounds;
        let q = &b.bounds;
        let bounds = ParameterPoint {
            temperature: union(p.temperature, q.temperature),
            humidity: union(p.humidity, q.humidity),
            continentalness: union(p.continentalness, q.continentalness),
            erosion: union(p.erosion, q.erosion),
            depth: union(p.depth, q.depth),
            weirdness: union(p.weirdness, q.weirdness),
            offset: p.offset.abs().min(q.offset.abs()),
        };
        Self {
            bounds,
            first: a.first.min(b.first),
            children: Some(Box::new([a, b])),
        }
    }

    // The original scan picks the first entry on a tie. The lexicographic
    // lower bound accounts for both that index and the minimum offset cost.
    fn search(&self, target: &TargetPoint, best: &mut (i64, usize)) {
        let Some([a, b]) = self.children.as_deref() else {
            *best = (*best).min((self.bounds.fitness(target), self.first));
            return;
        };
        let key = |n: &Self| (n.bounds.fitness(target), n.first);
        let mut nodes = [(key(a), a), (key(b), b)];
        if nodes[1].0 < nodes[0].0 {
            nodes.swap(0, 1);
        }
        for (bound, child) in nodes {
            if bound >= *best {
                break;
            }
            if child.children.is_none() {
                *best = bound;
            } else {
                child.search(target, best);
            }
        }
    }
}

impl<T> ParameterList<T> {
    pub fn new(entries: Vec<(ParameterPoint, T)>) -> Self {
        let mut by_depth = Vec::new();
        if entries.len() > 8
            && entries.iter().all(|(p, _)| {
                p.offset.unsigned_abs() <= LIMIT
                    && p.axes().iter().all(|a| {
                        a.min <= a.max
                            && a.min.unsigned_abs() <= LIMIT
                            && a.max.unsigned_abs() <= LIMIT
                    })
            })
        {
            let mut groups = std::collections::BTreeMap::new();
            for (i, (p, _)) in entries.iter().enumerate() {
                groups
                    .entry((p.depth.min, p.depth.max))
                    .or_insert_with(Vec::new)
                    .push(i);
            }
            for mut indices in groups.into_values() {
                by_depth.push(Node::build(&entries, &mut indices));
            }
        }
        Self { entries, by_depth }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entries(&self) -> &[(ParameterPoint, T)] {
        &self.entries
    }

    /// Finds the entry with minimum fitness (equivalent to `RTree.search`).
    pub fn find_value(&self, target: &TargetPoint) -> &T {
        if !self.by_depth.is_empty() && target.indexable() {
            let mut best = (i64::MAX, usize::MAX);
            for tree in &self.by_depth {
                if tree.bounds.fitness(target) <= best.0 {
                    tree.search(target, &mut best);
                }
            }
            return &self.entries[best.1].1;
        }
        &self
            .entries
            .iter()
            .min_by_key(|(p, _)| p.fitness(target))
            .expect("empty climate parameter list")
            .1
    }

    /// Within a depth group the Y penalty is identical for every entry. When
    /// only depth changes we need one winner per group, not one search per Y.
    pub(super) fn resolve_column(&self, column: &[TargetPoint], mut emit: impl FnMut(&T)) {
        let first = &column[0];
        if self.by_depth.is_empty()
            || !column.iter().all(|t| {
                t.indexable()
                    && t.temperature == first.temperature
                    && t.humidity == first.humidity
                    && t.continentalness == first.continentalness
                    && t.erosion == first.erosion
                    && t.weirdness == first.weirdness
            })
        {
            for t in column {
                emit(self.find_value(t));
            }
            return;
        }
        let candidates: Vec<_> = self
            .by_depth
            .iter()
            .map(|tree| {
                let mut best = (i64::MAX, usize::MAX);
                tree.search(first, &mut best);
                let depth = tree.bounds.depth;
                (best.0 - sq(depth.distance(first.depth)), depth, best.1)
            })
            .collect();
        for t in column {
            let (_, i) = candidates
                .iter()
                .map(|&(base, depth, i)| (base + sq(depth.distance(t.depth)), i))
                .min()
                .unwrap();
            emit(&self.entries[i].1);
        }
    }
}

pub fn clamped_map(value: f64, old_min: f64, old_max: f64, new_min: f64, new_max: f64) -> f64 {
    let inv = (value - old_min) / (old_max - old_min);
    math::clamped_lerp_d(inv, new_min, new_max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{data::VanillaData, generator::BiomeSource};

    fn check_column(list: &ParameterList<usize>, targets: &[TargetPoint]) {
        let expected: Vec<_> = targets
            .iter()
            .map(|t| {
                list.entries()
                    .iter()
                    .min_by_key(|(p, _)| p.fitness(t))
                    .unwrap()
                    .1
            })
            .collect();
        let mut actual = Vec::new();
        list.resolve_column(targets, |&i| actual.push(i));
        assert_eq!(actual, expected);
        for (target, index) in targets.iter().zip(expected) {
            assert_eq!(*list.find_value(target), index, "{target:?}");
        }
    }

    #[test]
    fn index_keeps_first_tie_across_depth_groups_and_offsets() {
        let zero = Parameter { min: 0, max: 1 };
        let point = ParameterPoint {
            temperature: zero,
            humidity: zero,
            continentalness: zero,
            erosion: zero,
            depth: zero,
            weirdness: zero,
            offset: 0,
        };
        let list = ParameterList::new(
            (0..19)
                .map(|i| {
                    let mut p = point.clone();
                    if i == 0 {
                        p.depth = Parameter { min: 5, max: 6 };
                    } else {
                        p.offset = if i % 2 == 0 { -5 } else { 5 };
                    }
                    (p, i)
                })
                .collect(),
        );
        let mut targets = [-1, 0, 1, 4, 5, 6].map(|depth| TargetPoint {
            temperature: 0,
            humidity: 0,
            continentalness: 0,
            erosion: 0,
            depth,
            weirdness: 0,
        });
        assert_eq!(*list.find_value(&targets[1]), 0);
        check_column(&list, &targets);
        targets[2].humidity = 20;
        check_column(&list, &targets);
        targets[3].temperature = 4_000_000_000;
        check_column(&list, &targets);
    }

    #[test]
    fn indexed_overworld_matches_linear_scan_including_interval_edges() {
        let data = VanillaData::bundled().unwrap();
        let BiomeSource::MultiNoise { params } =
            BiomeSource::from_world_preset(&data, "normal", "overworld").unwrap()
        else {
            panic!()
        };
        // Compare indices (not names): many distinct entries name the same biome.
        let list = ParameterList::new(
            params
                .entries
                .into_iter()
                .enumerate()
                .map(|(i, (p, _))| (p, i))
                .collect(),
        );
        assert!(!list.by_depth.is_empty());
        for (p, _) in list.entries().iter().step_by(97) {
            for end in [false, true] {
                let [
                    temperature,
                    humidity,
                    continentalness,
                    erosion,
                    _,
                    weirdness,
                ] = p.axes().map(|a| if end { a.max } else { a.min });
                let column = [
                    -12000, -1, 0, 1, 2000, 5000, 8999, 9000, 9999, 10000, 11000, 19000,
                ]
                .map(|depth| TargetPoint {
                    temperature,
                    humidity,
                    continentalness,
                    erosion,
                    depth,
                    weirdness,
                });
                check_column(&list, &column);
            }
        }
    }
}
