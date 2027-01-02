//! 树/植被特征 RNG 流与落块回归（Minecraft 26.4.1）。
//!
//! 根因结论（Java 26.4.1 ASM 探针 + 字节码）：
//! - step 9 idx=20 `minecraft:dark_forest_vegetation` 在 seed=42、装饰中心 (-2,-2)
//!   的 `feature_seed = 4256195126344729614`，Rust 消耗 3958 次 RNG（5809 -> 9767）。
//! - 原 Java oracle `VanillaChunkDump.java` 的 `WorldGenLevel` 代理缺少
//!   `isStateAtPosition`（以及 `getHeightmapPos` / `isWaterAt` / `isFluidAtPosition`）：
//!   `TreeFeature.validTreePos` 经 `isStateAtPosition` 恒返回 false，导致所有树
//!   在 `getMaxFreeTreeHeight` 早退（每次仅 2 次 RNG），因而测得 102 次 RNG。
//!   在临时 oracle 副本补齐该代理后，Java 侧该特征消耗 7780 / 13589 次 RNG；
//!   与 Rust 的 3958 次仍有残余差异（待主会话验证），不能把 102 当作 Rust 分叉真值。
//! - 本文件锁定 Rust 侧 golden 向量与「树/植被确实落块」回归，防止把
//!   单区块流式入口（`VanillaChunkSource::generate_chunk_in` 仅调用
//!   `World::generate_chunk` 地形路径）误判为 `tree.rs` / `vegetation_features.rs` 缺陷。

use std::collections::BTreeMap;
use std::sync::Arc;

use qexed_world::data::VanillaData;
use qexed_world::decoration::features::Feature;
use qexed_world::decoration::level_view::{HeightmapType, LevelView};
use qexed_world::decoration::pipeline::{FeatureRngEvent, collect_feature_rng_trace};
use qexed_world::density::ParsedDensityFunctions;
use qexed_world::noise::random::WorldgenRandom;
use qexed_world::World;

/// Java 26.4.1 已确认一致（中心 (-2,-2) step 9 idx=0 `glow_lichen`），
/// 以及 Rust 侧首个树/植被特征向量（step 9 idx=20 `dark_forest_vegetation`）。
const GOLDEN_STEP9_NEG2_NEG2: &[(usize, i64, i32, i32, bool)] = &[
    (0, 4256195126344729594, 5452, 5809, true),
    (20, 4256195126344729614, 5809, 9767, true),
];

fn assert_step9_golden(events: &[FeatureRngEvent]) {
    let actual: Vec<(usize, i64, i32, i32, bool)> = events
        .iter()
        .filter(|e| e.center == (-2, -2) && e.step == 9)
        .map(|e| (e.index, e.feature_seed, e.count_before, e.count_after, e.placed))
        .collect();
    for &(idx, seed, before, after, placed) in GOLDEN_STEP9_NEG2_NEG2 {
        assert!(
            actual.contains(&(idx, seed, before, after, placed)),
            "step 9 idx={idx} diverged; actual={actual:?}"
        );
    }
}

#[test]
fn dark_forest_vegetation_rng_vector_matches_locked_trace() {
    let data = Arc::new(VanillaData::bundled().expect("bundled vanilla data"));
    let parsed = Arc::new(ParsedDensityFunctions::load(&data).expect("density functions"));
    let mut world = World::new(&data, &parsed, 42, "normal", "overworld").expect("World::new");
    let events = collect_feature_rng_trace(&mut world, (0, 0));
    assert_step9_golden(&events);
}

/// 判别测试：当前仓库 `qexed_world` 完整流水线确实落树/植被；
/// 单区块地形入口 `generate_chunk` 不执行装饰（0 植被）。
#[test]
fn full_pipeline_places_trees_and_vegetation_while_terrain_only_does_not() {
    let data = Arc::new(VanillaData::bundled().expect("bundled vanilla data"));
    let parsed = Arc::new(ParsedDensityFunctions::load(&data).expect("density functions"));

    let mut world = World::new(&data, &parsed, 42, "normal", "overworld").expect("World::new");
    let forest = world.generate_chunks(&[(-5, 7)]).expect("generate_chunks").remove(0);
    let counts = vegetation_counts(&data, &forest);
    assert!(counts.get("log").copied().unwrap_or(0) > 0, "dark_forest must place logs: {counts:?}");
    assert!(counts.get("leaves").copied().unwrap_or(0) > 0, "dark_forest must place leaves: {counts:?}");
    assert!(
        counts.get("leaf_litter").copied().unwrap_or(0) > 0,
        "dark_forest must place leaf litter: {counts:?}"
    );

    let mut world = World::new(&data, &parsed, 12345, "normal", "overworld").expect("World::new");
    let meadow = world.generate_chunks(&[(632, 91)]).expect("generate_chunks").remove(0);
    let counts = vegetation_counts(&data, &meadow);
    assert!(counts.get("flower").copied().unwrap_or(0) > 0, "meadow must place flowers: {counts:?}");
    assert!(
        counts.get("grass_plant").copied().unwrap_or(0) > 0,
        "meadow must place grass plants: {counts:?}"
    );
    let terrain_only = world.generate_chunk(632, 91).expect("generate_chunk terrain only");
    assert_eq!(vegetation_counts(&data, &terrain_only).len(), 0);
}

fn vegetation_counts(data: &VanillaData, chunk: &qexed_world::chunk::Chunk) -> BTreeMap<&'static str, usize> {
    let mut counts = BTreeMap::new();
    for section in &chunk.sections {
        for &state in section {
            let name = data.blocks.name(state);
            let cat = if name.contains("_log") || name.contains("_wood") {
                "log"
            } else if name.contains("_leaves") {
                "leaves"
            } else if name == "minecraft:short_grass"
                || name == "minecraft:grass"
                || name == "minecraft:fern"
                || name.contains("tall_grass")
            {
                "grass_plant"
            } else if name != "minecraft:grass_block"
                && (name.contains("flower")
                    || name == "minecraft:poppy"
                    || name == "minecraft:dandelion"
                    || name.contains("orchid")
                    || name.contains("tulip"))
            {
                "flower"
            } else if name.contains("leaf_litter") {
                "leaf_litter"
            } else {
                continue;
            };
            *counts.entry(cat).or_default() += 1;
        }
    }
    counts
}

/// 最小 `LevelView`，用于验证 `StraightTrunkPlacer` 偶数宽度的 NW/SE 偏移。
struct ProbeLevel<'a> {
    data: &'a VanillaData,
    blocks: BTreeMap<[i32; 3], u32>,
    random: WorldgenRandom,
}

impl<'a> LevelView for ProbeLevel<'a> {
    fn data(&self) -> &VanillaData { self.data }
    fn get_block(&self, x: i32, y: i32, z: i32) -> u32 {
        self.blocks.get(&[x, y, z]).copied().unwrap_or_else(|| self.data.blocks.require_default("minecraft:air"))
    }
    fn set_block(&mut self, x: i32, y: i32, z: i32, state: u32) -> bool {
        self.blocks.insert([x, y, z], state);
        true
    }
    fn biome_at(&self, _x: i32, _y: i32, _z: i32) -> String { "minecraft:plains".into() }
    fn get_height(&self, _h: HeightmapType, _x: i32, _z: i32) -> i32 { 64 }
    fn min_y(&self) -> i32 { -64 }
    fn max_y(&self) -> i32 { 319 }
    fn sea_level(&self) -> i32 { 63 }
    fn level_random(&mut self) -> &mut WorldgenRandom { &mut self.random }
}

/// `StraightTrunkPlacer#placeTrunk` 26.4.1：`j=(width-1)/2, k=width/2`，
/// `nw=origin.offset(-j,0,-k)`、`se=origin.offset(k,0,j)`；
/// width=2 时 trunk 占 x∈{0,1}, z∈{-1,0}（此前误用 z∈{0,1}）。
#[test]
fn straight_trunk_even_width_matches_vanilla_offsets() {
    let data = Arc::new(VanillaData::bundled().expect("bundled vanilla data"));
    let parsed = Arc::new(ParsedDensityFunctions::load(&data).expect("density functions"));
    let world = World::new(&data, &parsed, 42, "normal", "overworld").expect("World::new");
    let config = serde_json::json!({
        "type": "minecraft:tree",
        "trunk_provider": {"type": "minecraft:simple_state_provider", "state": "minecraft:oak_log"},
        "foliage_provider": {"type": "minecraft:simple_state_provider", "state": "minecraft:oak_leaves"},
        "below_trunk_provider": {"type": "minecraft:simple_state_provider", "state": "minecraft:dirt"},
        "trunk_placer": {
            "type": "minecraft:straight_trunk_placer",
            "base_height": 2, "height_rand_a": 0, "height_rand_b": 0,
            "trunk_width": 2
        },
        "foliage_placer": {"type": "minecraft:blob_foliage_placer", "height": 1, "offset": 0, "radius": 1},
        "minimum_size": {"type": "minecraft:two_layers_feature_size"}
    });
    let feature = Feature::from_json(&data, &config).expect("parse tree feature");
    let mut level = ProbeLevel {
        data: &data,
        blocks: BTreeMap::new(),
        random: WorldgenRandom::xoroshiro(0),
    };
    let mut random = WorldgenRandom::xoroshiro(0);
    assert!(feature.place(&mut level, &world.features, &mut random, 0, 64, 0));
    let log = data.blocks.require_default("minecraft:oak_log");
    let logs: Vec<[i32; 3]> = level
        .blocks
        .iter()
        .filter(|&(_, &s)| s == log)
        .map(|(&p, _)| p)
        .collect();
    assert_eq!(logs.len(), 8, "width=2, height=2 must place 8 logs: {logs:?}");
    for p in &logs {
        assert!(
            (p[0] == 0 || p[0] == 1) && (p[2] == -1 || p[2] == 0),
            "unexpected log position: {p:?}"
        );
    }
    assert!(logs.contains(&[0, 64, -1]) && logs.contains(&[1, 64, 0]));
    assert!(!logs.iter().any(|p| p[2] == 1), "unexpected +z offset: {logs:?}");
}
