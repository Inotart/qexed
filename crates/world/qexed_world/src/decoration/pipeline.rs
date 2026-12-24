//! `ChunkGenerator.applyBiomeDecoration` for one center chunk on a
//! multi-chunk `Region` (the `WorldGenRegion` equivalent with write radius 1).

use std::collections::HashMap;

use crate::data::VanillaData;
use crate::decoration::features::FeatureRegistry;
use crate::decoration::meta::DimensionFeatureData;
use crate::decoration::placement::place_with_biome_check;
use crate::decoration::region::Region;
use crate::noise::random::WorldgenRandom;

/// Runs all decoration steps for `region.center` (structures + features per
/// `GenerationStep.Decoration`). `structures` is invoked per step before the
/// features of that step.
pub fn apply_biome_decoration(
    level: &mut Region,
    reg: &FeatureRegistry,
    dim: &DimensionFeatureData,
    mut structures: impl FnMut(&mut Region, &mut WorldgenRandom, i64, i32),
) {
    let data = level.data;
    let center = level.center;
    let origin = [center.0 << 4, level.min_y, center.1 << 4];
    let mut random = WorldgenRandom::xoroshiro(0);
    let decoration_seed = random.set_decoration_seed(level.seed, origin[0], origin[2]);

    // possibleBiomes: 3x3 chunk `collectBiomesInPalette`, insertion ordered,
    // then retainAll(biomeSource.possibleBiomes()).
    let mut possible: Vec<String> = Vec::new();
    for dx in -1..=1i32 {
        for dz in -1..=1i32 {
            if let Some(chunk) = level.chunks.get(&(center.0 + dx, center.1 + dz)) {
                for b in &chunk.biome_palette {
                    if dim.possible_biomes.iter().any(|p| p == b)
                        && !possible.iter().any(|p| p == b)
                    {
                        possible.push(b.clone());
                    }
                }
            }
        }
    }

    let steps = &dim.steps;
    let feature_step_count = steps.len();
    let generation_steps = 11usize.max(feature_step_count);

    // placed feature id -> global index within each step
    let mut step_indices: Vec<HashMap<&str, usize>> = Vec::with_capacity(feature_step_count);
    for step in steps {
        let mut m = HashMap::new();
        for (i, id) in step.iter().enumerate() {
            m.insert(id.as_str(), i);
        }
        step_indices.push(m);
    }

    let debug = std::env::var_os("QEXED_PROGRESS").is_some();
    if debug {
        eprintln!(
            "decoration center={:?} origin={:?} seed={} biomes={} steps={}",
            center,
            origin,
            decoration_seed,
            possible.len(),
            feature_step_count
        );
        eprintln!("  biomes={:?}", possible);
        for b in &possible {
            eprintln!(
                "  biome {} step6={:?}",
                b,
                reg.biome_features().features_for_step(b, 6).len()
            );
        }
    }
    let mut indices: Vec<usize> = Vec::new();
    for step_index in 0..generation_steps {
        // Structures of this step (in registry order).
        structures(level, &mut random, decoration_seed, step_index as i32);

        if step_index >= feature_step_count {
            continue;
        }
        indices.clear();
        {
            let map = &step_indices[step_index];
            for biome in &possible {
                for pf_id in reg.biome_features().features_for_step(biome, step_index) {
                    if let Some(&idx) = map.get(pf_id.as_str()) {
                        indices.push(idx);
                    }
                }
            }
        }
        indices.sort_unstable();
        indices.dedup();
        for &global_index in &indices {
            let Some(pf_id) = steps[step_index].get(global_index) else {
                continue;
            };
            let Some(pf) = reg.placed(pf_id) else {
                continue;
            };
            random.set_feature_seed(decoration_seed, global_index as i32, step_index as i32);
            let ok = place_with_biome_check(level, reg, pf, &mut random, origin);
            if debug {
                eprintln!(
                    "  step {} idx {} {} -> {}",
                    step_index, global_index, pf_id, ok
                );
            }
        }
    }
    let _ = data;
}

/// Helper to look up the feature index map for a step (unused externally).
#[allow(dead_code)]
pub fn step_index_map<'a>(dim: &'a DimensionFeatureData, step: usize) -> HashMap<&'a str, usize> {
    let mut m = HashMap::new();
    if let Some(list) = dim.steps.get(step) {
        for (i, id) in list.iter().enumerate() {
            m.insert(id.as_str(), i);
        }
    }
    m
}

#[allow(dead_code)]
fn _keep_data(_: &VanillaData) {}
