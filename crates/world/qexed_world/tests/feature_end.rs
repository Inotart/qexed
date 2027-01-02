//! `end_island`、`end_spike`、`end_platform`、`end_gateway`、`chorus_plant`、
//! `void_start_platform` 配置解析与放置回归。
//!
//! 直接引用 `end_features.rs` 的 `parse_*` / `place_*`（通过 `#[path]` 独立
//! 编译，不依赖 `features/mod.rs` 的接线与 `ParsedFeature` 变体）。

mod data {
    pub use qexed_world::data::*;
}

mod error {
    pub use qexed_world::error::*;
}

mod noise {
    pub mod random {
        pub use qexed_world::noise::random::*;
    }
}

mod decoration {
    pub mod level_view {
        pub use qexed_world::decoration::level_view::*;
    }
}

#[path = "../src/decoration/features/end_features.rs"]
mod end_features;

use std::collections::HashMap;

use qexed_world::data::VanillaData;
use qexed_world::decoration::level_view::{HeightmapType, LevelView};
use qexed_world::noise::random::{RandomSource, WorldgenRandom};
use serde_json::json;

use end_features::{
    ChorusPlantConfig, EndGatewayConfig, EndIslandConfig, EndPlatformConfig, EndSpike,
    EndSpikeConfig, VoidStartPlatformConfig, generate_chorus_plant, get_spikes_for_level,
    parse_chorus_plant, parse_end_gateway, parse_end_island, parse_end_platform, parse_end_spike,
    parse_void_start_platform, place_chorus_plant, place_end_gateway, place_end_island,
    place_end_platform, place_end_spike, place_void_start_platform,
};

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
        "minecraft:the_end".to_string()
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

fn state(data: &VanillaData, name: &str) -> u32 {
    data.blocks
        .state_from_string(name)
        .unwrap_or_else(|| panic!("missing block state {name}"))
}

#[test]
fn end_feature_configs_parse_vanilla_json() {
    let data = VanillaData::bundled().expect("bundled vanilla data");

    let island_raw = data.require_raw("feature", "minecraft:end_island").unwrap();
    let _island = parse_end_island(&data, island_raw).expect("isolated island config");

    let platform_raw = data
        .require_raw("feature", "minecraft:end_platform")
        .unwrap();
    let _platform = parse_end_platform(&data, platform_raw).expect("end platform config");

    let chorus_raw = data
        .require_raw("feature", "minecraft:chorus_plant")
        .unwrap();
    let _chorus = parse_chorus_plant(&data, chorus_raw).expect("chorus plant config");

    let void_raw = data
        .require_raw("feature", "minecraft:void_start_platform")
        .unwrap();
    let _void = parse_void_start_platform(&data, void_raw).expect("void start platform config");

    let spike_raw = data.require_raw("feature", "minecraft:end_spike").unwrap();
    let spike_cfg = parse_end_spike(&data, spike_raw).expect("end spike config");
    assert!(spike_cfg.spikes.is_empty());
    assert!(!spike_cfg.crystal_invulnerable);
    assert!(spike_cfg.crystal_beam_target.is_none());

    let gateway_return_raw = data
        .require_raw("feature", "minecraft:end_gateway_return")
        .unwrap();
    let gateway_return =
        parse_end_gateway(&data, gateway_return_raw).expect("end gateway return config");
    assert!(gateway_return.exact);
    assert_eq!(gateway_return.exit, Some((100, 50, 0)));

    let gateway_delayed_raw = data
        .require_raw("feature", "minecraft:end_gateway_delayed")
        .unwrap();
    let gateway_delayed =
        parse_end_gateway(&data, gateway_delayed_raw).expect("end gateway delayed config");
    assert!(!gateway_delayed.exact);
    assert!(gateway_delayed.exit.is_none());

    let custom = json!({
        "type": "minecraft:end_spike",
        "spikes": [
            {"centerX": 1, "centerZ": -2, "radius": 3, "height": 90, "guarded": true},
            {"height": 80}
        ],
        "crystal_invulnerable": true,
        "crystal_beam_target": [7, 8, 9]
    });
    let parsed = parse_end_spike(&data, &custom).expect("custom end spike config");
    assert_eq!(parsed.spikes.len(), 2);
    assert_eq!(
        parsed.spikes[0],
        EndSpike {
            center_x: 1,
            center_z: -2,
            radius: 3,
            height: 90,
            guarded: true,
        }
    );
    assert_eq!(
        parsed.spikes[1],
        EndSpike {
            center_x: 0,
            center_z: 0,
            radius: 0,
            height: 80,
            guarded: false,
        }
    );
    assert!(parsed.crystal_invulnerable);
    assert_eq!(parsed.crystal_beam_target, Some((7, 8, 9)));

    assert!(parse_end_gateway(&data, &json!({"exit": [1, 2]})).is_err());
    assert!(parse_end_gateway(&data, &json!({})).is_err());
}

#[test]
fn end_island_places_shrinking_end_stone_layers() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let end_stone = state(&data, "minecraft:end_stone");
    let cfg = EndIslandConfig;

    let mut level = MockLevel::new(&data, 0);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(12345));
    assert!(place_end_island(&mut level, &mut random, (0, 40, 0), &cfg));

    assert_eq!(level.get_block(0, 40, 0), end_stone);
    assert_eq!(level.get_block(0, 39, 0), end_stone);
    assert_eq!(level.get_block(0, 41, 0), 0);
    assert!(level.blocks.values().all(|&s| s == end_stone || s == 0));
    assert!(level.blocks.keys().all(|&(_, y, _)| y <= 40));
    assert!(level.blocks.len() > 9, "island must have multiple layers");

    // 同一随机种子必须得到完全一致的形状。
    let mut level2 = MockLevel::new(&data, 0);
    let mut random2 = WorldgenRandom::new(RandomSource::xoroshiro(12345));
    assert!(place_end_island(
        &mut level2,
        &mut random2,
        (0, 40, 0),
        &cfg
    ));
    assert_eq!(level.blocks, level2.blocks);
}

#[test]
fn end_spike_places_obsidian_column_guard_bedrock_and_fire() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let cfg = EndSpikeConfig {
        spikes: vec![EndSpike {
            center_x: 0,
            center_z: 0,
            radius: 2,
            height: 80,
            guarded: true,
        }],
        crystal_invulnerable: true,
        crystal_beam_target: Some((1, 2, 3)),
    };
    let mut level = MockLevel::new(&data, 0);
    let stone = state(&data, "minecraft:stone");
    // 柱体上方 10 格范围内的非黑曜石方块必须被清成空气。
    level.blocks.insert((2, 85, 1), stone);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(99));
    assert!(place_end_spike(
        &mut level,
        &mut random,
        (0, 64, 0),
        &cfg,
        12345
    ));

    let name = |x: i32, y: i32, z: i32| data.blocks.name(level.get_block(x, y, z));
    assert_eq!(name(0, 79, 0), "minecraft:obsidian");
    assert_eq!(name(2, 79, 0), "minecraft:obsidian");
    assert_eq!(name(0, 80, 0), "minecraft:bedrock");
    assert_eq!(name(0, 81, 0), "minecraft:fire");
    assert_eq!(name(2, 85, 1), "minecraft:air");

    // 守卫笼：铁栏杆连接属性按原版 xRing/zRing 计算。
    let bars = level.get_block(2, 80, 0);
    assert_eq!(data.blocks.name(bars), "minecraft:iron_bars");
    assert_eq!(data.blocks.prop_bool(bars, "north"), Some(true));
    assert_eq!(data.blocks.prop_bool(bars, "south"), Some(true));
    assert_eq!(data.blocks.prop_bool(bars, "west"), Some(false));
    assert_eq!(data.blocks.prop_bool(bars, "east"), Some(false));

    let top_bars = level.get_block(0, 83, 0);
    assert_eq!(data.blocks.name(top_bars), "minecraft:iron_bars");
    for prop in ["north", "south", "west", "east"] {
        assert_eq!(data.blocks.prop_bool(top_bars, prop), Some(true));
    }

    // 中心内部 dy=1..2 不应被铁栏杆覆盖。
    assert_eq!(name(0, 81, 0), "minecraft:fire");
    assert_eq!(name(0, 82, 0), "minecraft:air");
}

#[test]
fn end_spike_generated_spikes_follow_vanilla_seed_shuffle() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let spikes = get_spikes_for_level(42);
    assert_eq!(spikes.len(), 10);
    assert_eq!(spikes, get_spikes_for_level(42));
    for spike in &spikes {
        assert!((2..=5).contains(&spike.radius));
        assert!((76..=103).contains(&spike.height));
        assert!((-42..=42).contains(&spike.center_x));
        assert!((-42..=42).contains(&spike.center_z));
    }
    assert_eq!(spikes.iter().filter(|s| s.guarded).count(), 2);

    let spike = &spikes[0];
    let cfg = EndSpikeConfig::default();
    let mut level = MockLevel::new(&data, 0);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(7));
    assert!(place_end_spike(
        &mut level,
        &mut random,
        (spike.center_x, 64, spike.center_z),
        &cfg,
        42
    ));
    assert_eq!(
        data.blocks
            .name(level.get_block(spike.center_x, spike.height - 1, spike.center_z)),
        "minecraft:obsidian"
    );
    assert_eq!(
        data.blocks
            .name(level.get_block(spike.center_x, spike.height + 1, spike.center_z)),
        "minecraft:fire"
    );
}

#[test]
fn end_platform_builds_5x5_obsidian_and_clears_3_air_layers() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let stone = state(&data, "minecraft:stone");
    let mut level = MockLevel::new(&data, stone);
    let cfg = EndPlatformConfig;
    assert!(place_end_platform(&mut level, (0, 64, 0), &cfg));

    let name = |x: i32, y: i32, z: i32| data.blocks.name(level.get_block(x, y, z));
    for dz in -2..=2 {
        for dx in -2..=2 {
            assert_eq!(name(dx, 63, dz), "minecraft:obsidian");
            assert_eq!(name(dx, 64, dz), "minecraft:air");
            assert_eq!(name(dx, 65, dz), "minecraft:air");
            assert_eq!(name(dx, 66, dz), "minecraft:air");
        }
    }
    assert_eq!(name(3, 63, 0), "minecraft:stone");
    assert_eq!(name(0, 67, 0), "minecraft:stone");
    assert_eq!(name(0, 62, 0), "minecraft:stone");
}

#[test]
fn end_gateway_builds_bedrock_shell_and_air_clearance() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let stone = state(&data, "minecraft:stone");
    let mut level = MockLevel::new(&data, stone);
    let cfg = EndGatewayConfig {
        exit: Some((100, 50, 0)),
        exact: true,
    };
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(5));
    assert!(place_end_gateway(&mut level, &mut random, (0, 50, 0), &cfg));

    let name = |x: i32, y: i32, z: i32| data.blocks.name(level.get_block(x, y, z));
    assert_eq!(name(0, 50, 0), "minecraft:end_gateway");
    assert_eq!(name(1, 50, 0), "minecraft:air");
    assert_eq!(name(0, 52, 0), "minecraft:bedrock");
    assert_eq!(name(0, 48, 0), "minecraft:bedrock");
    assert_eq!(name(0, 51, 0), "minecraft:bedrock");
    assert_eq!(name(0, 49, 0), "minecraft:bedrock");
    assert_eq!(name(1, 51, 0), "minecraft:bedrock");
    assert_eq!(name(1, 51, 1), "minecraft:air");
    assert_eq!(name(1, 52, 1), "minecraft:air");
    assert_eq!(name(1, 52, 0), "minecraft:air");
    assert_eq!(name(2, 50, 0), "minecraft:stone");
    assert_eq!(name(0, 47, 0), "minecraft:stone");
}

#[test]
fn chorus_plant_grows_connected_plant_and_age5_flower() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let end_stone = state(&data, "minecraft:end_stone");
    let mut level = MockLevel::new(&data, 0);
    level.blocks.insert((0, 39, 0), end_stone);
    let cfg = ChorusPlantConfig;
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(12345));
    assert!(place_chorus_plant(
        &mut level,
        &mut random,
        (0, 40, 0),
        &cfg
    ));

    let origin = level.get_block(0, 40, 0);
    assert_eq!(data.blocks.name(origin), "minecraft:chorus_plant");
    assert_eq!(data.blocks.prop_bool(origin, "down"), Some(true));
    assert_eq!(data.blocks.prop_bool(origin, "up"), Some(true));

    let flowers: Vec<u32> = level
        .blocks
        .values()
        .copied()
        .filter(|&s| data.blocks.name(s) == "minecraft:chorus_flower")
        .collect();
    assert!(!flowers.is_empty(), "chorus plant must end with a flower");
    for flower in flowers {
        assert_eq!(data.blocks.prop_str(flower, "age"), Some("5"));
    }
    for &(x, _, z) in level.blocks.keys() {
        assert!(
            x.abs() < 8 && z.abs() < 8,
            "must respect max horizontal distance 8"
        );
    }
}

#[test]
fn chorus_plant_connections_include_existing_flower_and_reject_invalid_origin() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let end_stone = state(&data, "minecraft:end_stone");
    let stone = state(&data, "minecraft:stone");
    let cfg = ChorusPlantConfig;

    // 预先存在的合唱花应参与初始连接属性计算。
    let mut level = MockLevel::new(&data, 0);
    level.blocks.insert((0, 39, 0), end_stone);
    let flower = data
        .blocks
        .state("minecraft:chorus_flower", &[("age", "5")])
        .unwrap();
    level.blocks.insert((0, 40, -1), flower);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(11));
    assert!(place_chorus_plant(
        &mut level,
        &mut random,
        (0, 40, 0),
        &cfg
    ));
    let origin = level.get_block(0, 40, 0);
    assert_eq!(data.blocks.prop_bool(origin, "north"), Some(true));
    assert_eq!(data.blocks.prop_bool(origin, "down"), Some(true));

    // 原点非空气：失败且不修改世界。
    let mut occupied = MockLevel::new(&data, 0);
    occupied.blocks.insert((0, 39, 0), end_stone);
    occupied.blocks.insert((0, 40, 0), stone);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(12));
    assert!(!place_chorus_plant(
        &mut occupied,
        &mut random,
        (0, 40, 0),
        &cfg
    ));
    assert_eq!(occupied.get_block(0, 40, 0), stone);
    assert_eq!(occupied.blocks.len(), 2);

    // 下方不是 supports_chorus_plant 标签方块：失败。
    let mut unsupported = MockLevel::new(&data, 0);
    unsupported.blocks.insert((0, 39, 0), stone);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(13));
    assert!(!place_chorus_plant(
        &mut unsupported,
        &mut random,
        (0, 40, 0),
        &cfg
    ));
    assert_eq!(unsupported.blocks.len(), 1);
    assert_eq!(
        data.blocks.name(unsupported.get_block(0, 40, 0)),
        "minecraft:air"
    );

    // generate_chorus_plant 是公开底层入口，同样从原点开始生长。
    let mut direct = MockLevel::new(&data, 0);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(14));
    generate_chorus_plant(&mut direct, &mut random, (0, 40, 0), 8);
    assert_eq!(
        data.blocks.name(direct.get_block(0, 40, 0)),
        "minecraft:chorus_plant"
    );
}

#[test]
fn void_start_platform_places_stone_ring_and_cobblestone_center() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let cfg = VoidStartPlatformConfig;
    let mut level = MockLevel::new(&data, 0);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(3));
    // 中心区块 (0,0)，特征调用位置 y=64 -> 平台 y=67，中心 (8,67,8)。
    assert!(place_void_start_platform(
        &mut level,
        &mut random,
        (0, 64, 0),
        &cfg
    ));
    let name = |x: i32, y: i32, z: i32| data.blocks.name(level.get_block(x, y, z));
    assert_eq!(name(8, 67, 8), "minecraft:cobblestone");
    assert_eq!(name(0, 67, 0), "minecraft:stone");
    assert_eq!(name(15, 67, 15), "minecraft:stone");
    assert_eq!(name(8, 66, 8), "minecraft:air");

    // 距离原点区块 > 1 的区块直接返回 true 且不放置方块。
    let mut far = MockLevel::new(&data, 0);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(4));
    assert!(place_void_start_platform(
        &mut far,
        &mut random,
        (32, 64, 0),
        &cfg
    ));
    assert!(far.blocks.is_empty());

    // 相邻区块 (-1,0)：只放置距 (8,8) 棋盘距离 <=16 的列。
    let mut edge = MockLevel::new(&data, 0);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(4));
    assert!(place_void_start_platform(
        &mut edge,
        &mut random,
        (-16, 64, 0),
        &cfg
    ));
    let name = |x: i32, y: i32, z: i32| data.blocks.name(edge.get_block(x, y, z));
    assert_eq!(name(-1, 67, 8), "minecraft:stone");
    assert_eq!(name(-16, 67, 8), "minecraft:air");
    assert_eq!(name(-1, 67, 15), "minecraft:stone");
    assert_eq!(name(-9, 67, 8), "minecraft:air");
    assert_eq!(name(-2, 67, 0), "minecraft:stone");
}
