//! 26.4.1 原版补遗配置特征回归：`bonus_chest`、`end_podium_active`、
//! `end_podium_inactive` 与 6 个 `fallen_*_tree`。
//!
//! 直接包含 `misc_features.rs` 并调用 `parse_*` / `place_*`，不依赖
//! `features/mod.rs` 的主会话接线。

#![allow(dead_code)]

mod data {
    pub use qexed_world::data::*;
}
mod decoration {
    pub mod direction {
        pub use qexed_world::decoration::direction::*;
    }
    pub mod level_view {
        pub use qexed_world::decoration::level_view::*;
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

#[path = "../src/decoration/features/misc_features.rs"]
mod misc_features;

use std::collections::HashMap;

use misc_features::*;
use qexed_world::data::VanillaData;
use qexed_world::decoration::level_view::{HeightmapType, LevelView};
use qexed_world::decoration::state_provider::BlockStateProvider;
use qexed_world::noise::random::{RandomSource, WorldgenRandom};
use serde_json::{Value, json};

struct MockLevel<'a> {
    data: &'a VanillaData,
    blocks: HashMap<(i32, i32, i32), u32>,
    default: u32,
    random: WorldgenRandom,
    height: i32,
}

impl<'a> MockLevel<'a> {
    fn new(data: &'a VanillaData, default: u32, height: i32) -> Self {
        Self {
            data,
            blocks: HashMap::new(),
            default,
            random: WorldgenRandom::new(RandomSource::xoroshiro(12345)),
            height,
        }
    }
    fn fill(&mut self, x0: i32, x1: i32, y0: i32, y1: i32, z0: i32, z1: i32, state: u32) {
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
    fn name_at(&self, x: i32, y: i32, z: i32) -> &str {
        self.data.blocks.name(self.get_block(x, y, z))
    }
    fn prop_at(&self, x: i32, y: i32, z: i32, key: &str) -> Option<&str> {
        self.data.blocks.prop_str(self.get_block(x, y, z), key)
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
        self.height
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

fn raw_feature(data: &VanillaData, id: &str) -> Value {
    data.raw("feature", id)
        .unwrap_or_else(|| panic!("missing feature {id}"))
        .clone()
}

fn parsed_bonus(data: &VanillaData, raw: &Value) -> BonusChestConfig {
    parse_bonus_chest(data, raw).expect("bonus_chest config")
}

fn parsed_podium(data: &VanillaData, raw: &Value) -> EndPodiumConfig {
    parse_end_podium(data, raw).expect("end_podium config")
}

fn parsed_fallen(data: &VanillaData, raw: &Value) -> FallenTreeConfig {
    parse_fallen_tree(data, raw).expect("fallen_tree config")
}

const FALLEN_IDS: [(&str, &str); 6] = [
    ("minecraft:fallen_oak_tree", "minecraft:oak_log"),
    ("minecraft:fallen_birch_tree", "minecraft:birch_log"),
    ("minecraft:fallen_spruce_tree", "minecraft:spruce_log"),
    ("minecraft:fallen_jungle_tree", "minecraft:jungle_log"),
    ("minecraft:fallen_poplar_tree", "minecraft:poplar_log"),
    ("minecraft:fallen_super_birch_tree", "minecraft:birch_log"),
];

#[test]
fn all_nine_misc_configured_features_parse() {
    let data = VanillaData::bundled().expect("bundled vanilla data");

    // 1. bonus_chest
    let bonus_raw = raw_feature(&data, "minecraft:bonus_chest");
    assert_eq!(bonus_raw["type"], "minecraft:bonus_chest");
    assert_eq!(parsed_bonus(&data, &bonus_raw), BonusChestConfig);

    // 2-3. end_podium_active / end_podium_inactive
    let active_raw = raw_feature(&data, "minecraft:end_podium_active");
    assert_eq!(active_raw["type"], "minecraft:end_podium");
    assert!(parsed_podium(&data, &active_raw).active);
    let inactive_raw = raw_feature(&data, "minecraft:end_podium_inactive");
    assert_eq!(inactive_raw["type"], "minecraft:end_podium");
    assert!(!parsed_podium(&data, &inactive_raw).active);

    // 4-9. 数据包中真实的 6 个 fallen_tree 配置
    for (id, log_name) in FALLEN_IDS {
        let raw = raw_feature(&data, id);
        assert_eq!(raw["type"], "minecraft:fallen_tree", "config {id}");
        let cfg = parsed_fallen(&data, &raw);
        let expected_trunk = data
            .blocks
            .state(log_name, &[("axis", "y")])
            .unwrap_or_else(|| panic!("missing trunk state {log_name}[axis=y]"));
        match &cfg.trunk_provider {
            BlockStateProvider::Simple(s) => assert_eq!(*s, expected_trunk, "trunk of {id}"),
            other => panic!("{id} trunk provider should be Simple, got {other:?}"),
        }
        assert!(
            cfg.log_length.min_inclusive() >= 4 && cfg.log_length.max_inclusive() <= 15,
            "unexpected log_length for {id}"
        );
        assert!(
            cfg.log_decorators
                .iter()
                .any(|d| matches!(d, FallenTreeDecorator::AttachedToLogs { .. })),
            "{id} should keep attached_to_logs decorator"
        );
        let has_vines = matches!(id, "minecraft:fallen_oak_tree" | "minecraft:fallen_jungle_tree");
        assert_eq!(
            cfg.stump_decorators
                .iter()
                .any(|d| matches!(d, FallenTreeDecorator::TrunkVine)),
            has_vines,
            "stump decorators of {id}"
        );
        assert_eq!(
            cfg.log_decorators
                .iter()
                .any(|d| matches!(d, FallenTreeDecorator::ShelfMushroom { .. })),
            id == "minecraft:fallen_poplar_tree",
            "shelf_mushroom decorator of {id}"
        );
    }

    // 数据包中不存在 acacia/dark_oak 版倒木，真实名称以上述 6 个为准。
    assert!(data.raw("feature", "minecraft:fallen_acacia_tree").is_none());
    assert!(data.raw("feature", "minecraft:fallen_dark_oak_tree").is_none());
}

#[test]
fn bonus_chest_places_chest_and_four_torches() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let mut level = MockLevel::new(&data, state(&data, "minecraft:air"), 64);
    level.fill(-32, 32, 63, 63, -32, 32, state(&data, "minecraft:grass_block"));

    let cfg = parsed_bonus(&data, &raw_feature(&data, "minecraft:bonus_chest"));
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(42));
    assert!(place_bonus_chest(&mut level, &mut random, (0, 64, 0), &cfg));

    assert_eq!(level.count_name("minecraft:chest"), 1);
    assert_eq!(level.count_name("minecraft:torch"), 4);
    let chest_pos = level
        .blocks
        .iter()
        .find(|&(_, &s)| data.blocks.name(s) == "minecraft:chest")
        .map(|(p, _)| *p)
        .expect("chest position");
    assert!((0..=15).contains(&chest_pos.0));
    assert!((0..=15).contains(&chest_pos.2));
    assert_eq!(chest_pos.1, 64);
    assert_eq!(level.name_at(chest_pos.0, 63, chest_pos.2), "minecraft:grass_block");
    for (dx, dz) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
        assert_eq!(
            level.name_at(chest_pos.0 + dx, 64, chest_pos.2 + dz),
            "minecraft:torch"
        );
    }
    // 2 次 16 元素 shuffle（各至少 15 次 next） + 1 次 nextLong（2 次 next）。
    assert!(random.count >= 32);
}

#[test]
fn end_podium_active_and_inactive_block_states() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let active = parsed_podium(&data, &raw_feature(&data, "minecraft:end_podium_active"));
    let inactive = parsed_podium(&data, &raw_feature(&data, "minecraft:end_podium_inactive"));
    let bedrock = state(&data, "minecraft:bedrock");
    let end_stone = state(&data, "minecraft:end_stone");
    let end_portal = state(&data, "minecraft:end_portal");
    let air = state(&data, "minecraft:air");

    let mut level = MockLevel::new(&data, air, 64);
    assert!(place_end_podium(&mut level, (0, 64, 0), &active));
    // 中心基岩柱（y..y+3）在末地传送门之后写入，因此中心 (0,64,0) 最终为基岩；
    // active 与 inactive 的差异体现在中心环（dist_sq < 6.25，除中心格）的 end_portal。
    assert_eq!(level.get_block(0, 64, 0), bedrock);
    assert_eq!(level.get_block(1, 64, 0), end_portal);
    assert_eq!(level.get_block(2, 64, 0), end_portal);
    assert_eq!(level.get_block(0, 64, 2), end_portal);
    assert_eq!(level.get_block(0, 63, 0), bedrock);
    assert_eq!(level.get_block(0, 65, 0), bedrock);
    assert_eq!(level.get_block(0, 66, 0), bedrock);
    assert_eq!(level.get_block(0, 67, 0), bedrock);
    assert_eq!(level.get_block(0, 68, 0), air);
    assert_eq!(level.get_block(3, 63, 0), end_stone);
    assert_eq!(level.get_block(2, 63, 0), bedrock);
    assert_eq!(level.get_block(0, 64, 3), bedrock);
    assert_eq!(level.get_block(0, 64, 4), air);
    assert_eq!(level.get_block(0, 65, 4), air);
    assert!(level.count_name("minecraft:end_stone") >= 16);

    for (dx, dz, facing) in [
        (0, -1, "north"),
        (1, 0, "east"),
        (0, 1, "south"),
        (-1, 0, "west"),
    ] {
        assert_eq!(level.name_at(dx, 66, dz), "minecraft:wall_torch");
        assert_eq!(level.prop_at(dx, 66, dz, "facing"), Some(facing));
    }

    let mut inactive_level = MockLevel::new(&data, air, 64);
    assert!(place_end_podium(&mut inactive_level, (0, 64, 0), &inactive));
    assert_eq!(inactive_level.get_block(0, 64, 0), bedrock);
    assert_eq!(inactive_level.get_block(1, 64, 0), air);
    assert_eq!(inactive_level.get_block(0, 63, 0), bedrock);
    assert_eq!(inactive_level.get_block(0, 65, 0), bedrock);
    assert_eq!(
        inactive_level.get_block(3, 63, 0),
        end_stone,
        "inactive rim stays end stone"
    );
    assert_eq!(inactive_level.count_name("minecraft:wall_torch"), 4);
    assert_eq!(inactive_level.count_name("minecraft:end_portal"), 0);

    assert!(parse_end_podium(&data, &json!({"active": "yes"})).is_err());
}

#[test]
fn all_fallen_tree_configs_place_with_expected_log_axes() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let grass = state(&data, "minecraft:grass_block");
    let air = state(&data, "minecraft:air");

    for (idx, (id, log_name)) in FALLEN_IDS.iter().enumerate() {
        let cfg = parsed_fallen(&data, &raw_feature(&data, id));
        let mut level = MockLevel::new(&data, air, 64);
        level.fill(-32, 32, 63, 63, -32, 32, grass);
        let mut random = WorldgenRandom::new(RandomSource::xoroshiro(1000 + idx as i64));
        assert!(place_fallen_tree(&mut level, &mut random, (8, 64, 8), &cfg), "{id}");

        assert_eq!(level.get_block(8, 64, 8), cfg.trunk_provider.get_state(&level, &mut random, 8, 64, 8));
        assert_eq!(level.name_at(8, 64, 8), *log_name);
        assert_eq!(level.prop_at(8, 64, 8, "axis"), Some("y"), "stump axis of {id}");

        let mut horizontal_axes = std::collections::HashSet::new();
        let mut log_count = 0;
        for (&(x, y, z), &s) in &level.blocks {
            if data.blocks.name(s) != *log_name {
                continue;
            }
            log_count += 1;
            let axis = data.blocks.prop_str(s, "axis").unwrap_or("");
            if (x, y, z) != (8, 64, 8) {
                assert_eq!(y, 64, "fallen log should lie flat at y=64 for {id}");
                assert!(axis == "x" || axis == "z", "fallen log axis for {id}");
                horizontal_axes.insert(axis.to_string());
            }
        }
        assert!(log_count >= 2, "{id} should place stump plus at least 1 log");
        assert_eq!(horizontal_axes.len(), 1, "{id} fallen logs share one axis");
    }
}

#[test]
fn fallen_tree_parse_rejects_broken_configs() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    assert!(parse_fallen_tree(&data, &json!({"log_length": {"type": "minecraft:constant", "value": 5}})).is_err());
    assert!(parse_fallen_tree(&data, &json!({"trunk_provider": {"id": "minecraft:oak_log"}})).is_err());
    assert!(parse_fallen_tree(
        &data,
        &json!({
            "trunk_provider": {"id": "minecraft:oak_log"},
            "log_length": {"type": "minecraft:uniform", "min_inclusive": 4, "max_inclusive": 7},
            "stump_decorators": [{"type": "minecraft:unknown_decorator"}],
            "log_decorators": []
        })
    )
    .is_err());
}
