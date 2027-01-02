//! `amethyst_geode`（`GeodeFeature`）配置解析与放置回归。
//!
//! 直接引用 `geode.rs` 的 `parse_geode` / `place_geode`（通过 `#[path]` 独立
//! 编译，不依赖 `features/mod.rs` 的接线与 `ParsedFeature::Geode`）。

mod data {
    pub use qexed_world::data::*;
}

mod error {
    pub use qexed_world::error::*;
}

mod noise {
    pub mod normal {
        pub use qexed_world::noise::normal::*;
    }
    pub mod perlin {
        pub use qexed_world::noise::perlin::*;
    }
    pub mod random {
        pub use qexed_world::noise::random::*;
    }
}

mod decoration {
    pub mod level_view {
        pub use qexed_world::decoration::level_view::*;
    }
    pub mod predicates {
        pub use qexed_world::decoration::predicates::*;
    }
    pub mod providers {
        pub use qexed_world::decoration::providers::*;
    }
    pub mod state_provider {
        pub use qexed_world::decoration::state_provider::*;
    }
}

#[path = "../src/decoration/features/geode.rs"]
mod geode;

use std::collections::{HashMap, HashSet};

use qexed_world::data::VanillaData;
use qexed_world::decoration::level_view::{HeightmapType, LevelView};
use qexed_world::noise::random::{RandomSource, WorldgenRandom};

use crate::geode::{parse_geode, place_geode};
use crate::decoration::state_provider::BlockStateProvider;

struct MockLevel<'a> {
    data: &'a VanillaData,
    blocks: HashMap<(i32, i32, i32), u32>,
    default: u32,
    random: WorldgenRandom,
}

impl<'a> MockLevel<'a> {
    fn new(data: &'a VanillaData, default: u32) -> Self {
        Self {
            data,
            blocks: HashMap::new(),
            default,
            random: WorldgenRandom::new(RandomSource::xoroshiro(12345)),
        }
    }
}

impl LevelView for MockLevel<'_> {
    fn data(&self) -> &VanillaData {
        self.data
    }
    fn get_block(&self, x: i32, y: i32, z: i32) -> u32 {
        *self.blocks.get(&(x, y, z)).unwrap_or(&self.default)
    }
    fn set_block(&mut self, x: i32, y: i32, z: i32, state: u32) -> bool {
        self.blocks.insert((x, y, z), state);
        true
    }
    fn biome_at(&self, _x: i32, _y: i32, _z: i32) -> String {
        "minecraft:plains".to_string()
    }
    fn get_height(&self, _htype: HeightmapType, _x: i32, _z: i32) -> i32 {
        64
    }
    fn min_y(&self) -> i32 {
        -64
    }
    fn max_y(&self) -> i32 {
        319
    }
    fn sea_level(&self) -> i32 {
        63
    }
    fn level_random(&mut self) -> &mut WorldgenRandom {
        &mut self.random
    }
}

fn state_name(data: &VanillaData, state: u32) -> &str {
    data.blocks.name(state)
}

#[test]
fn amethyst_geode_config_parses_all_fields() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let raw = data
        .require_raw("feature", "minecraft:amethyst_geode")
        .expect("amethyst_geode feature json");
    let cfg = parse_geode(&data, raw).expect("parse geode config");

    let provider_name = |p: &BlockStateProvider| -> String {
        match p {
            BlockStateProvider::Simple(s) => state_name(&data, *s).to_string(),
            other => panic!("expected simple provider, got {other:?}"),
        }
    };
    assert_eq!(provider_name(&cfg.blocks.filling_provider), "minecraft:air");
    assert_eq!(
        provider_name(&cfg.blocks.inner_layer_provider),
        "minecraft:amethyst_block"
    );
    assert_eq!(
        provider_name(&cfg.blocks.alternate_inner_layer_provider),
        "minecraft:budding_amethyst"
    );
    assert_eq!(
        provider_name(&cfg.blocks.middle_layer_provider),
        "minecraft:calcite"
    );
    assert_eq!(
        provider_name(&cfg.blocks.outer_layer_provider),
        "minecraft:smooth_basalt"
    );

    let placement_names: HashSet<&str> = cfg
        .blocks
        .inner_placements
        .iter()
        .map(|&s| state_name(&data, s))
        .collect();
    assert_eq!(placement_names.len(), 4);
    for expected in [
        "minecraft:small_amethyst_bud",
        "minecraft:medium_amethyst_bud",
        "minecraft:large_amethyst_bud",
        "minecraft:amethyst_cluster",
    ] {
        assert!(placement_names.contains(expected), "missing {expected}");
    }

    assert!(matches!(
        &cfg.blocks.cannot_replace,
        qexed_world::decoration::predicates::HolderSet::Tag(t)
            if t == "minecraft:features_cannot_replace"
    ));
    assert!(matches!(
        &cfg.blocks.invalid_blocks,
        qexed_world::decoration::predicates::HolderSet::Tag(t)
            if t == "minecraft:geode_invalid_blocks"
    ));

    // `layers: {}` -> GeodeLayerSettings 默认值。
    assert!((cfg.layers.filling - 1.7).abs() < 1e-9);
    assert!((cfg.layers.inner_layer - 2.2).abs() < 1e-9);
    assert!((cfg.layers.middle_layer - 3.2).abs() < 1e-9);
    assert!((cfg.layers.outer_layer - 4.2).abs() < 1e-9);

    // `crack: {"generate_crack_chance": 0.95}` + 其余默认值。
    assert!((cfg.crack.generate_crack_chance - 0.95).abs() < 1e-9);
    assert!((cfg.crack.base_crack_size - 2.0).abs() < 1e-9);
    assert_eq!(cfg.crack.crack_point_offset, 2);

    assert!((cfg.use_potential_placements_chance - 0.35).abs() < 1e-9);
    assert!((cfg.use_alternate_layer0_chance - 0.083).abs() < 1e-9);
    assert!(cfg.placements_require_layer0_alternate);
    assert_eq!(cfg.outer_wall_distance.min_inclusive(), 4);
    assert_eq!(cfg.outer_wall_distance.max_inclusive(), 6);
    assert_eq!(cfg.distribution_points.min_inclusive(), 3);
    assert_eq!(cfg.distribution_points.max_inclusive(), 4);
    assert_eq!(cfg.point_offset.min_inclusive(), 1);
    assert_eq!(cfg.point_offset.max_inclusive(), 2);
    assert_eq!(cfg.min_gen_offset, -16);
    assert_eq!(cfg.max_gen_offset, 16);
    assert!((cfg.noise_multiplier - 0.05).abs() < 1e-9);
    assert_eq!(cfg.invalid_blocks_threshold, 1);
}

#[test]
fn amethyst_geode_places_layered_geode() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let raw = data
        .require_raw("feature", "minecraft:amethyst_geode")
        .expect("amethyst_geode feature json");
    let cfg = parse_geode(&data, raw).expect("parse geode config");
    let stone = data.blocks.state_from_string("minecraft:stone").unwrap();
    let mut level = MockLevel::new(&data, stone);
    let mut random = WorldgenRandom::xoroshiro(12345);
    assert!(
        place_geode(&mut level, &mut random, (0, 48, 0), &cfg, 12345),
        "geode place must succeed in stone"
    );
    assert!(!level.blocks.is_empty(), "geode must write blocks");

    let mut counts: HashMap<&str, usize> = HashMap::new();
    for &state in level.blocks.values() {
        *counts.entry(state_name(&data, state)).or_default() += 1;
    }
    for layer in [
        "minecraft:smooth_basalt",
        "minecraft:calcite",
        "minecraft:amethyst_block",
        "minecraft:budding_amethyst",
        "minecraft:air",
    ] {
        assert!(
            counts.get(layer).copied().unwrap_or(0) > 0,
            "missing {layer}: {counts:?}"
        );
    }
    let bud_count: usize = [
        "minecraft:small_amethyst_bud",
        "minecraft:medium_amethyst_bud",
        "minecraft:large_amethyst_bud",
        "minecraft:amethyst_cluster",
    ]
    .iter()
    .map(|n| counts.get(n).copied().unwrap_or(0))
    .sum();
    assert!(bud_count > 0, "geode must place at least one bud/cluster: {counts:?}");

    // 晶芽必须带有合法的 facing/waterlogged 状态属性。
    for &state in level.blocks.values() {
        let name = state_name(&data, state);
        if name.contains("amethyst_bud") || name == "minecraft:amethyst_cluster" {
            let facing = data.blocks.prop_str(state, "facing").unwrap_or("");
            assert!(
                ["down", "up", "north", "south", "west", "east"].contains(&facing),
                "bud state {name} has invalid facing `{facing}`"
            );
            assert!(data.blocks.prop_bool(state, "waterlogged").is_some());
        }
    }

    // 外层必须包裹内层：每个方解石/紫晶/空气格在某个方向上存在更外层的玄武岩，
    // 或至少玄武岩与内层共享/相邻于整体范围（简单验证三层空间共存）。
    let positions = |name: &str| -> Vec<(i32, i32, i32)> {
        level
            .blocks
            .iter()
            .filter(|(_, s)| state_name(&data, **s) == name)
            .map(|(&p, _)| p)
            .collect()
    };
    let basalt = positions("minecraft:smooth_basalt");
    let calcite = positions("minecraft:calcite");
    let amethyst = positions("minecraft:amethyst_block");
    let air = positions("minecraft:air");
    // 三种壳层在 y 轴上都覆盖连续区间，且空气空腔位于中心附近。
    let y_span = |v: &[(i32, i32, i32)]| -> (i32, i32) {
        let mut min = i32::MAX;
        let mut max = i32::MIN;
        for p in v {
            min = min.min(p.1);
            max = max.max(p.1);
        }
        (min, max)
    };
    let (b_min, b_max) = y_span(&basalt);
    let (c_min, c_max) = y_span(&calcite);
    let (a_min, a_max) = y_span(&amethyst);
    let (air_min, air_max) = y_span(&air);
    assert!(b_min <= c_min && b_max >= c_max, "basalt shell must enclose calcite");
    assert!(c_min <= a_min && c_max >= a_max, "calcite shell must enclose amethyst");
    assert!(
        a_min <= air_min && a_max >= air_max,
        "amethyst/air cavity must be inside inner layer"
    );
}

#[test]
fn amethyst_geode_matches_vanilla_layer_counts_on_stone() {
    // 与 `joined-26.4.1.jar` 的 `GeodeFeature#place`（Java 独立探针，
    // LegacyRandomSource(12345)、WorldGenLevel.getSeed()=42、原点 (0,64,0)、纯石头）
    // 逐坐标一致：共写入 1168 格。
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let raw = data
        .require_raw("feature", "minecraft:amethyst_geode")
        .expect("amethyst_geode feature json");
    let cfg = parse_geode(&data, raw).expect("parse geode config");
    let stone = data.blocks.state_from_string("minecraft:stone").unwrap();
    let mut level = MockLevel::new(&data, stone);
    let mut random = WorldgenRandom::legacy(12345);
    assert!(place_geode(&mut level, &mut random, (0, 64, 0), &cfg, 42));
    assert_eq!(level.blocks.len(), 1168, "exact geode write count");

    let mut counts: HashMap<&str, usize> = HashMap::new();
    for &state in level.blocks.values() {
        *counts.entry(state_name(&data, state)).or_default() += 1;
    }
    for (name, expected) in [
        ("minecraft:smooth_basalt", 283),
        ("minecraft:calcite", 265),
        ("minecraft:amethyst_block", 208),
        ("minecraft:budding_amethyst", 22),
        ("minecraft:air", 384),
        ("minecraft:large_amethyst_bud", 2),
        ("minecraft:amethyst_cluster", 2),
        ("minecraft:medium_amethyst_bud", 1),
        ("minecraft:small_amethyst_bud", 1),
    ] {
        assert_eq!(
            counts.get(name).copied().unwrap_or(0),
            expected,
            "vanilla layer count mismatch for {name}"
        );
    }
}

#[test]
fn amethyst_geode_aborts_when_invalid_blocks_exceed_threshold() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let raw = data
        .require_raw("feature", "minecraft:amethyst_geode")
        .expect("amethyst_geode feature json");
    let cfg = parse_geode(&data, raw).expect("parse geode config");
    let bedrock = data.blocks.state_from_string("minecraft:bedrock").unwrap();
    let mut level = MockLevel::new(&data, bedrock);
    let mut random = WorldgenRandom::xoroshiro(12345);
    assert!(
        !place_geode(&mut level, &mut random, (0, 48, 0), &cfg, 12345),
        "geode must abort when > invalid_blocks_threshold distribution points are invalid"
    );
    assert!(level.blocks.is_empty(), "aborted geode must not write any block");
}
