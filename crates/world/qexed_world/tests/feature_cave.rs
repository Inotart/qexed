//! 26.4.1 原版洞穴/冰山配置特征回归：`speleothem_cluster`、`large_speleothem`、
//! `delta_feature`、`crevasse`、`spike`、`iceberg`、`blue_ice`。
//!
//! 测试直接调用 `parse_*` / `place_*`（不依赖 `features/mod.rs` 的主会话接线），
//! 并通过 `#[path]` 把实现文件编入测试 crate。

#![allow(dead_code)]

mod data {
    pub use qexed_world::data::*;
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
mod error {
    pub use qexed_world::error::*;
}
mod noise {
    pub mod random {
        pub use qexed_world::noise::random::*;
    }
}

#[path = "../src/decoration/features/cave_features.rs"]
mod cave_features;

use std::collections::HashMap;

use cave_features::*;
use qexed_world::data::VanillaData;
use qexed_world::decoration::level_view::{HeightmapType, LevelView};
use qexed_world::noise::random::{RandomSource, WorldgenRandom};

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

    fn fill(
        &mut self,
        x0: i32,
        x1: i32,
        y0: i32,
        y1: i32,
        z0: i32,
        z1: i32,
        state: u32,
    ) {
        for x in x0..=x1 {
            for y in y0..=y1 {
                for z in z0..=z1 {
                    self.blocks.insert((x, y, z), state);
                }
            }
        }
    }

    fn count_name(&self, name: &str) -> usize {
        self.blocks
            .values()
            .filter(|&&s| self.data.blocks.name(s) == name)
            .count()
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
        120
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

fn feature_json<'a>(data: &'a VanillaData, id: &str) -> &'a serde_json::Value {
    data.raw("feature", id)
        .unwrap_or_else(|| panic!("missing feature {id}"))
}

fn random(seed: i64) -> WorldgenRandom {
    WorldgenRandom::new(RandomSource::xoroshiro(seed))
}

#[test]
fn parses_real_vanilla_cave_feature_configs() {
    let data = VanillaData::bundled().expect("bundled vanilla data");

    let dripstone = parse_speleothem_cluster(
        &data,
        feature_json(&data, "minecraft:dripstone_cluster"),
    )
    .expect("parse dripstone_cluster");
    assert_eq!(dripstone.base_block, "minecraft:dripstone_block");
    assert_eq!(dripstone.pointed_block, "minecraft:pointed_dripstone");
    assert_eq!(dripstone.floor_to_ceiling_search_range, 12);
    assert_eq!(dripstone.height.min_inclusive(), 3);
    assert_eq!(dripstone.height.max_inclusive(), 6);
    assert_eq!(dripstone.radius.min_inclusive(), 2);
    assert_eq!(dripstone.radius.max_inclusive(), 8);
    assert_eq!(dripstone.max_stalagmite_stalactite_height_diff, 1);
    assert_eq!(dripstone.height_deviation, 3);
    assert_eq!(dripstone.placement_mode, PlacementMode::FloorAndCeiling);
    assert_eq!(dripstone.base_block_transformer, BaseBlockTransformer::None);
    assert!(dripstone.allow_water_placement);
    assert!((dripstone.chance_of_speleothem_at_max_distance_from_center - 0.1).abs() < 1e-6);

    let icicle = parse_speleothem_cluster(
        &data,
        feature_json(&data, "minecraft:icicle_cluster"),
    )
    .expect("parse icicle_cluster");
    assert_eq!(icicle.base_block, "minecraft:packed_ice");
    assert_eq!(icicle.pointed_block, "minecraft:icicle");
    assert_eq!(icicle.radius.min_inclusive(), 6);
    assert_eq!(icicle.radius.max_inclusive(), 6);
    assert_eq!(icicle.placement_mode, PlacementMode::CeilingOnly);
    assert_eq!(icicle.base_block_transformer, BaseBlockTransformer::SetAttached);
    assert!(!icicle.allow_water_placement);

    let large =
        parse_large_speleothem(&data, feature_json(&data, "minecraft:large_dripstone"))
            .expect("parse large_dripstone");
    assert_eq!(large.base_block, "minecraft:dripstone_block");
    assert_eq!(large.floor_to_ceiling_search_range, 30);
    assert_eq!(large.column_radius.min_inclusive(), 3);
    assert_eq!(large.column_radius.max_inclusive(), 16);
    assert_eq!(large.min_radius_for_wind, 4);
    assert!((large.min_bluntness_for_wind - 0.6).abs() < 1e-6);
    assert!((large.max_column_radius_to_cave_height_ratio - 0.33).abs() < 1e-6);

    let delta = parse_delta_feature(&data, feature_json(&data, "minecraft:delta"))
        .expect("parse delta");
    assert_eq!(data.blocks.name(delta.contents), "minecraft:lava");
    assert_eq!(data.blocks.name(delta.rim), "minecraft:magma_block");
    assert_eq!(delta.size.min_inclusive(), 3);
    assert_eq!(delta.size.max_inclusive(), 7);
    assert_eq!(delta.rim_size.min_inclusive(), 0);
    assert_eq!(delta.rim_size.max_inclusive(), 2);

    let crevasse =
        parse_crevasse(&data, feature_json(&data, "minecraft:ice_crevasse"))
            .expect("parse ice_crevasse");
    assert_eq!(crevasse.max_width, 4);
    assert_eq!(crevasse.max_length, 16);
    assert_eq!(crevasse.min_footprint, 10);
    assert_eq!(crevasse.cursor_surface_search_range, 8);
    assert_eq!(crevasse.column_surface_search_range, 8);
    assert!((crevasse.twistiness - 4.0).abs() < 1e-6);
    assert!((crevasse.tapering - 0.6).abs() < 1e-6);
    assert!((crevasse.turn_factor - 0.05).abs() < 1e-6);
    assert_eq!(crevasse.carve_depth.min_inclusive(), 6);
    assert_eq!(crevasse.carve_depth.max_inclusive(), 10);
    assert_eq!(crevasse.fill_depth.min_inclusive(), 4);
    assert_eq!(crevasse.fill_depth.max_inclusive(), 6);
    let surface_state = crevasse
        .surface_block
        .get_optional_state(&MockLevel::new(&data, 0), &mut random(1), 0, 0, 0)
        .expect("surface_block simple state");
    assert_eq!(data.blocks.name(surface_state), "minecraft:brittle_ice");
    assert_eq!(data.blocks.prop_str(surface_state, "age"), Some("0"));
    let fill_state = crevasse
        .fill_block
        .get_optional_state(&MockLevel::new(&data, 0), &mut random(1), 0, 0, 0)
        .expect("fill_block simple state");
    assert_eq!(data.blocks.name(fill_state), "minecraft:water");
    assert_eq!(data.blocks.prop_str(fill_state, "level"), Some("0"));

    let spike = parse_spike(&data, feature_json(&data, "minecraft:ice_spike"))
        .expect("parse ice_spike");
    assert_eq!(data.blocks.name(spike.state), "minecraft:packed_ice");

    let iceberg_blue =
        parse_iceberg(&data, feature_json(&data, "minecraft:iceberg_blue"))
            .expect("parse iceberg_blue");
    assert_eq!(data.blocks.name(iceberg_blue.state), "minecraft:blue_ice");
    let iceberg_packed =
        parse_iceberg(&data, feature_json(&data, "minecraft:iceberg_packed"))
            .expect("parse iceberg_packed");
    assert_eq!(
        data.blocks.name(iceberg_packed.state),
        "minecraft:packed_ice"
    );

    parse_blue_ice(&data, feature_json(&data, "minecraft:blue_ice"))
        .expect("parse blue_ice");
}

#[test]
fn delta_feature_places_contents_and_rim_on_flat_surface() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let air = data.blocks.state_from_string("minecraft:air").unwrap();
    let stone = data.blocks.state_from_string("minecraft:stone").unwrap();
    let cfg = parse_delta_feature(&data, feature_json(&data, "minecraft:delta")).unwrap();
    let mut level = MockLevel::new(&data, air);
    level.fill(-15, 15, 38, 40, -15, 15, stone);
    let mut rng = random(20260101);
    assert!(place_delta_feature(&mut level, &mut rng, (0, 40, 0), &cfg));
    assert!(level.count_name("minecraft:lava") > 0, "delta contents lava placed");
    assert!(level.count_name("minecraft:magma_block") > 0, "delta rim magma placed");
}

#[test]
fn spike_places_packed_ice_and_requires_snow_block() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let air = data.blocks.state_from_string("minecraft:air").unwrap();
    let snow_block = data.blocks.state_from_string("minecraft:snow_block").unwrap();
    let cfg = parse_spike(&data, feature_json(&data, "minecraft:ice_spike")).unwrap();

    let mut air_level = MockLevel::new(&data, air);
    let mut rng = random(11);
    assert!(
        !place_spike(&mut air_level, &mut rng, (0, 40, 0), &cfg),
        "spike must fail when can_place_on (snow_block) is absent"
    );

    let mut level = MockLevel::new(&data, air);
    level.fill(-8, 8, 40, 40, -8, 8, snow_block);
    let mut rng = random(11);
    assert!(place_spike(&mut level, &mut rng, (0, 40, 0), &cfg));
    assert!(level.count_name("minecraft:packed_ice") > 0);
}

#[test]
fn blue_ice_spreads_from_packed_ice_under_sea_level() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let air = data.blocks.state_from_string("minecraft:air").unwrap();
    let water = data.blocks.state_from_string("minecraft:water[level=0]").unwrap();
    let packed_ice = data.blocks.state_from_string("minecraft:packed_ice").unwrap();
    let blue_ice = data.blocks.state_from_string("minecraft:blue_ice").unwrap();
    let cfg = parse_blue_ice(&data, feature_json(&data, "minecraft:blue_ice")).unwrap();

    let mut level = MockLevel::new(&data, air);
    level.blocks.insert((0, 60, 0), water);
    level.blocks.insert((0, 60, 1), packed_ice);
    let mut rng = random(5);
    assert!(place_blue_ice(&mut level, &mut rng, (0, 60, 0), &cfg));
    assert_eq!(level.get_block(0, 60, 0), blue_ice);

    let mut high = MockLevel::new(&data, water);
    high.blocks.insert((0, 60, 1), packed_ice);
    let mut rng = random(5);
    assert!(
        !place_blue_ice(&mut high, &mut rng, (0, 63, 0), &cfg),
        "blue_ice requires y <= sea_level - 1"
    );

    let mut no_ice = MockLevel::new(&data, water);
    let mut rng = random(5);
    assert!(!place_blue_ice(&mut no_ice, &mut rng, (0, 60, 0), &cfg));
}

#[test]
fn iceberg_places_configured_ice_state_around_sea_level() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let air = data.blocks.state_from_string("minecraft:air").unwrap();
    let cfg = parse_iceberg(&data, feature_json(&data, "minecraft:iceberg_blue")).unwrap();
    let mut level = MockLevel::new(&data, air);
    let mut rng = random(12345);
    assert!(place_iceberg(&mut level, &mut rng, (0, 40, 0), &cfg));
    assert!(level.count_name("minecraft:blue_ice") > 0);
    // 特征把起点 y 重置为海平面。
    assert!(
        level
            .blocks
            .iter()
            .any(|(&(_, y, _), _)| y >= 63),
        "iceberg must build upward from sea level"
    );

    let packed = parse_iceberg(&data, feature_json(&data, "minecraft:iceberg_packed")).unwrap();
    let mut level = MockLevel::new(&data, air);
    let mut rng = random(12345);
    assert!(place_iceberg(&mut level, &mut rng, (0, 40, 0), &packed));
    assert!(level.count_name("minecraft:packed_ice") > 0);
}

#[test]
fn crevasse_carves_filled_trench_and_resurfaces() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let air = data.blocks.state_from_string("minecraft:air").unwrap();
    let stone = data.blocks.state_from_string("minecraft:stone").unwrap();
    let cfg = parse_crevasse(&data, feature_json(&data, "minecraft:ice_crevasse")).unwrap();
    let mut level = MockLevel::new(&data, air);
    level.fill(-24, 24, 0, 40, -24, 24, stone);
    let mut rng = random(20260101);
    assert!(place_crevasse(&mut level, &mut rng, (0, 40, 0), &cfg));
    assert!(level.count_name("minecraft:water") > 0, "crevasse fill water placed");
    assert!(level.count_name("minecraft:brittle_ice") > 0, "crevasse surface block placed");
    assert!(level.count_name("minecraft:air") > 0, "crevasse carved air pocket");
}

#[test]
fn speleothem_cluster_grows_dripstone_in_cave_column() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let air = data.blocks.state_from_string("minecraft:air").unwrap();
    let stone = data.blocks.state_from_string("minecraft:stone").unwrap();
    let cfg = parse_speleothem_cluster(
        &data,
        feature_json(&data, "minecraft:dripstone_cluster"),
    )
    .unwrap();
    let mut level = MockLevel::new(&data, stone);
    level.fill(-12, 12, 40, 45, -12, 12, air);
    let mut rng = random(12345);
    assert!(place_speleothem_cluster(&mut level, &mut rng, (0, 42, 0), &cfg));
    let pointed: Vec<u32> = level
        .blocks
        .values()
        .copied()
        .filter(|&s| data.blocks.name(s) == "minecraft:pointed_dripstone")
        .collect();
    assert!(!pointed.is_empty(), "dripstone cluster must grow pointed_dripstone");
    assert!(level.count_name("minecraft:dripstone_block") > 0);
    for s in pointed {
        let thickness = data.blocks.prop_str(s, "thickness").unwrap();
        assert!(
            ["tip_merge", "tip", "frustum", "middle", "base"].contains(&thickness),
            "unexpected thickness {thickness}"
        );
    }
}

#[test]
fn icicle_cluster_places_ceiling_icicles_with_attached_base() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let air = data.blocks.state_from_string("minecraft:air").unwrap();
    let stone = data.blocks.state_from_string("minecraft:stone").unwrap();
    let packed_ice = data.blocks.state_from_string("minecraft:packed_ice").unwrap();
    let cfg = parse_speleothem_cluster(
        &data,
        feature_json(&data, "minecraft:icicle_cluster"),
    )
    .unwrap();
    let mut level = MockLevel::new(&data, stone);
    level.fill(-8, 8, 40, 45, -8, 8, air);
    level.fill(-8, 8, 46, 46, -8, 8, packed_ice);
    let mut rng = random(12345);
    assert!(place_speleothem_cluster(&mut level, &mut rng, (0, 42, 0), &cfg));
    let icicles: Vec<u32> = level
        .blocks
        .values()
        .copied()
        .filter(|&s| data.blocks.name(s) == "minecraft:icicle")
        .collect();
    assert!(!icicles.is_empty(), "icicle cluster must place icicles");
    assert!(icicles.iter().any(|&s| {
        data.blocks.prop_str(s, "vertical_direction") == Some("down")
    }));
    assert!(icicles.iter().any(|&s| {
        data.blocks.prop_bool(s, "attached") == Some(true)
    }));
}

#[test]
fn large_speleothem_places_large_dripstone_column() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let air = data.blocks.state_from_string("minecraft:air").unwrap();
    let stone = data.blocks.state_from_string("minecraft:stone").unwrap();
    let cfg =
        parse_large_speleothem(&data, feature_json(&data, "minecraft:large_dripstone")).unwrap();
    let mut level = MockLevel::new(&data, stone);
    level.fill(-25, 25, 31, 59, -25, 25, air);
    let mut rng = random(12345);
    assert!(place_large_speleothem(&mut level, &mut rng, (0, 45, 0), &cfg));
    assert!(level.count_name("minecraft:dripstone_block") > 0);

    // 高度不足 4 的洞穴柱必须直接失败。
    let mut short = MockLevel::new(&data, stone);
    short.fill(-10, 10, 41, 43, -10, 10, air);
    let mut rng = random(12345);
    assert!(!place_large_speleothem(&mut short, &mut rng, (0, 42, 0), &cfg));
}
