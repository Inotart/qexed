//! 26.4.1 原版配置特征向量回归：`lake`、`freeze_top_layer`。
//!
//! 对照 `joined-26.4.1.jar` 官方映射字节码实现，避免 Unsupported 导致原版地形缺失。

use std::collections::HashMap;

use qexed_world::data::VanillaData;
use qexed_world::decoration::features::overworld::{parse_lake, place_lake};
use qexed_world::decoration::features::{FeatureRegistry, ParsedFeature};
use qexed_world::decoration::level_view::{HeightmapType, LevelView};
use qexed_world::noise::random::{RandomSource, WorldgenRandom};

struct MockLevel<'a> {
    data: &'a VanillaData,
    blocks: HashMap<(i32, i32, i32), u32>,
    default: u32,
    biome: String,
    random: WorldgenRandom,
}

impl<'a> MockLevel<'a> {
    fn new(data: &'a VanillaData, default: u32) -> Self {
        Self {
            data,
            blocks: HashMap::new(),
            default,
            biome: "minecraft:plains".to_string(),
            random: WorldgenRandom::new(RandomSource::xoroshiro(12345)),
        }
    }
}

impl LevelView for MockLevel<'_> {
    fn data(&self) -> &VanillaData { self.data }
    fn get_block(&self, x: i32, y: i32, z: i32) -> u32 {
        *self.blocks.get(&(x, y, z)).unwrap_or(&self.default)
    }
    fn set_block(&mut self, x: i32, y: i32, z: i32, state: u32) -> bool {
        self.blocks.insert((x, y, z), state);
        true
    }
    fn biome_at(&self, _x: i32, _y: i32, _z: i32) -> String {
        self.biome.clone()
    }
    fn get_height(&self, _htype: HeightmapType, _x: i32, _z: i32) -> i32 { 64 }
    fn min_y(&self) -> i32 { -64 }
    fn max_y(&self) -> i32 { 319 }
    fn sea_level(&self) -> i32 { 63 }
    fn level_random(&mut self) -> &mut WorldgenRandom { &mut self.random }
}

fn make_lake_config(fluid: serde_json::Value, barrier: serde_json::Value) -> qexed_world::decoration::features::overworld::LakeConfig {
    let cfg = serde_json::json!({
        "fluid": fluid,
        "barrier": barrier,
        "can_place_feature": { "type": "minecraft:true" },
        "can_replace_with_air_or_fluid": { "type": "minecraft:true" },
        "can_replace_with_barrier": { "type": "minecraft:true" }
    });
    let data = VanillaData::bundled().expect("bundled vanilla data");
    parse_lake(&data, &cfg).expect("parse lake config")
}

#[test]
fn lake_and_freeze_top_layer_are_parsed_not_unsupported() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let reg = FeatureRegistry::load(&data).expect("feature registry");
    for id in [
        "minecraft:lake_lava",
        "minecraft:freeze_top_layer",
        "minecraft:monster_room",
    ] {
        let f = reg.configured.get(id).unwrap_or_else(|| panic!("missing {id}"));
        assert!(
            !matches!(f.parsed(), ParsedFeature::Unsupported | ParsedFeature::Invalid(_)),
            "{id} must be supported, got {:?}",
            f.parsed()
        );
    }
}

#[test]
fn lake_lava_places_lava_fluid_and_stone_barrier() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let reg = FeatureRegistry::load(&data).expect("feature registry");
    let stone = data.blocks.state_from_string("minecraft:stone").unwrap();
    let lava = data.blocks.state_from_string("minecraft:lava[level=0]").unwrap();
    let cave_air = data.blocks.state_from_string("minecraft:cave_air").unwrap();
    let mut level = MockLevel::new(&data, stone);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(12345));
    let feature = reg.configured.get("minecraft:lake_lava").unwrap();
    assert!(feature.place(&mut level, &reg, &mut random, 0, 40, 0));
    let placed: Vec<u32> = level.blocks.values().copied().collect();
    assert!(placed.contains(&lava), "lava lake fluid must be placed");
    assert!(placed.contains(&cave_air), "lake air pocket must be placed");
}

#[test]
fn monster_room_carves_cobblestone_dungeon() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let reg = FeatureRegistry::load(&data).expect("feature registry");
    let stone = data.blocks.state_from_string("minecraft:stone").unwrap();
    let cobble = data.blocks.state_from_string("minecraft:cobblestone").unwrap();
    let mossy = data.blocks.state_from_string("minecraft:mossy_cobblestone").unwrap();
    let mut level = MockLevel::new(&data, stone);
    // 原版要求房间内 1..=5 个空腔格（且上方为空），模拟已有洞穴空隙。
    level.blocks.insert((0, 40, 0), 0);
    level.blocks.insert((0, 41, 0), 0);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(42));
    let feature = reg.configured.get("minecraft:monster_room").unwrap();
    assert!(feature.place(&mut level, &reg, &mut random, 0, 40, 0));
    let placed: Vec<u32> = level.blocks.values().copied().collect();
    assert!(
        placed.contains(&cobble) || placed.contains(&mossy),
        "monster room must replace stone with cobblestone/mossy_cobblestone"
    );
}

#[test]
fn random_neighbor_spread_places_glowstone_near_accepted_neighbors() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let reg = FeatureRegistry::load(&data).expect("feature registry");
    let glowstone = data.blocks.state_from_string("minecraft:glowstone").unwrap();
    let mut level = MockLevel::new(&data, 0);
    level.blocks.insert((0, 40, 0), glowstone);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(7));
    let feature = reg.configured.get("minecraft:glowstone_extra").unwrap();
    assert!(feature.place(&mut level, &reg, &mut random, 0, 40, 0));
    assert_eq!(level.get_block(0, 40, 0), glowstone);
    assert!(
        level.blocks.values().any(|&s| s == glowstone && level.blocks.len() > 1),
        "glowstone_extra must spread to at least one neighbor"
    );
}

#[test]
fn freeze_top_layer_converts_surface_water_to_ice() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let reg = FeatureRegistry::load(&data).expect("feature registry");
    let water = data.blocks.state_from_string("minecraft:water[level=0]").unwrap();
    let ice = data.blocks.state_from_string("minecraft:ice").unwrap();
    let mut level = MockLevel::new(&data, 0);
    level.blocks.insert((0, 63, 0), water);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(12345));
    let feature = reg.configured.get("minecraft:freeze_top_layer").unwrap();
    assert!(feature.place(&mut level, &reg, &mut random, 0, 63, 0));
    assert_eq!(level.get_block(0, 63, 0), ice);
}

#[test]
fn underwater_magma_and_multiface_growth_are_parsed_not_unsupported() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let reg = FeatureRegistry::load(&data).expect("feature registry");
    for id in [
        "minecraft:underwater_magma",
        "minecraft:glow_lichen",
        "minecraft:sculk_vein",
    ] {
        let f = reg.configured.get(id).unwrap_or_else(|| panic!("missing {id}"));
        assert!(
            !matches!(f.parsed(), ParsedFeature::Unsupported | ParsedFeature::Invalid(_)),
            "{id} must be supported, got {:?}",
            f.parsed()
        );
    }
    match reg.configured.get("minecraft:underwater_magma").unwrap().parsed() {
        ParsedFeature::UnderwaterMagma(cfg) => {
            assert_eq!(cfg.floor_search_range, 5);
            assert_eq!(cfg.placement_radius_around_floor, 1);
            assert!((cfg.placement_probability_per_valid_position - 0.5).abs() < 1e-6);
        }
        other => panic!("expected UnderwaterMagma, got {other:?}"),
    }
    match reg.configured.get("minecraft:glow_lichen").unwrap().parsed() {
        ParsedFeature::MultifaceGrowth(cfg) => {
            assert_eq!(cfg.block_name, "minecraft:glow_lichen");
            assert_eq!(cfg.search_range, 20);
            assert!(cfg.can_place_on_ceiling && cfg.can_place_on_wall && !cfg.can_place_on_floor);
            assert!((cfg.chance_of_spreading - 0.5).abs() < 1e-6);
        }
        other => panic!("expected MultifaceGrowth, got {other:?}"),
    }
    match reg.configured.get("minecraft:sculk_vein").unwrap().parsed() {
        ParsedFeature::MultifaceGrowth(cfg) => {
            assert_eq!(cfg.block_name, "minecraft:sculk_vein");
            assert_eq!(cfg.search_range, 20);
            assert!(cfg.can_place_on_floor && cfg.can_place_on_ceiling && cfg.can_place_on_wall);
            assert!((cfg.chance_of_spreading - 1.0).abs() < 1e-6);
        }
        other => panic!("expected MultifaceGrowth, got {other:?}"),
    }
}

#[test]
fn underwater_magma_places_magma_near_detected_water_floor() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let reg = FeatureRegistry::load(&data).expect("feature registry");
    let stone = data.blocks.state_from_string("minecraft:stone").unwrap();
    let water = data.blocks.state_from_string("minecraft:water[level=0]").unwrap();
    let magma = data.blocks.state_from_string("minecraft:magma_block").unwrap();
    let mut level = MockLevel::new(&data, stone);
    // Column.scan: 起点 40 非水，向下 4 格非水，y=36 为水 -> floor=36+1=37。
    level.blocks.insert((0, 36, 0), water);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(12345));
    let feature = reg.configured.get("minecraft:underwater_magma").unwrap();
    assert!(feature.place(&mut level, &reg, &mut random, 0, 40, 0));
    let placed: Vec<&(i32, i32, i32)> = level
        .blocks
        .iter()
        .filter(|(_, s)| **s == magma)
        .map(|(p, _)| p)
        .collect();
    assert!(!placed.is_empty(), "underwater_magma must place magma blocks");
    for (x, y, z) in placed {
        assert!((-1..=1).contains(x) && (36..=38).contains(y) && (-1..=1).contains(z));
    }
    assert_eq!(level.get_block(0, 36, 0), water, "water floor must stay water");
}

#[test]
fn underwater_magma_uses_lower_floor_when_water_above_and_below() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let reg = FeatureRegistry::load(&data).expect("feature registry");
    let stone = data.blocks.state_from_string("minecraft:stone").unwrap();
    let water = data.blocks.state_from_string("minecraft:water[level=0]").unwrap();
    let magma = data.blocks.state_from_string("minecraft:magma_block").unwrap();
    let mut level = MockLevel::new(&data, stone);
    level.blocks.insert((0, 36, 0), water);
    level.blocks.insert((0, 44, 0), water);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(42));
    let feature = reg.configured.get("minecraft:underwater_magma").unwrap();
    assert!(feature.place(&mut level, &reg, &mut random, 0, 40, 0));
    let placed: Vec<&(i32, i32, i32)> = level
        .blocks
        .iter()
        .filter(|(_, s)| **s == magma)
        .map(|(p, _)| p)
        .collect();
    assert!(!placed.is_empty());
    // Column.create(Some(36), Some(44)).getFloor() == 36，半径 1 -> y 仅 35..=37。
    assert!(placed.iter().all(|(_, y, _)| (35..=37).contains(y)));
    assert_eq!(level.get_block(0, 44, 0), water);
}

#[test]
fn glow_lichen_grows_on_configured_faces_only() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let reg = FeatureRegistry::load(&data).expect("feature registry");
    let stone = data.blocks.state_from_string("minecraft:stone").unwrap();
    let air = data.blocks.state_from_string("minecraft:air").unwrap();
    let feature = reg.configured.get("minecraft:glow_lichen").unwrap();

    // 默认石头：原点非空气/水，特征直接失败。
    let mut solid = MockLevel::new(&data, stone);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(1));
    assert!(!feature.place(&mut solid, &reg, &mut random, 0, 40, 0));
    assert!(solid.blocks.is_empty());

    // 原点空气，四周石头：ceiling/wall 允许，floor 禁止。
    let mut level = MockLevel::new(&data, stone);
    level.blocks.insert((0, 40, 0), air);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(7));
    assert!(feature.place(&mut level, &reg, &mut random, 0, 40, 0));
    let state = level.get_block(0, 40, 0);
    assert_eq!(data.blocks.name(state), "minecraft:glow_lichen");
    assert_eq!(data.blocks.prop_bool(state, "down"), Some(false));
    let faces = ["down", "up", "north", "south", "west", "east"]
        .iter()
        .filter(|&&p| data.blocks.prop_bool(state, p) == Some(true))
        .count();
    assert_eq!(faces, 1, "initial placement sets exactly one face");

    // 仅有地板石头：can_place_on_floor=false，必须不放置。
    let mut floor_only = MockLevel::new(&data, air);
    floor_only.blocks.insert((0, 39, 0), stone);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(9));
    assert!(!feature.place(&mut floor_only, &reg, &mut random, 0, 40, 0));
    assert!(floor_only.blocks.values().all(|&s| data.blocks.name(s) != "minecraft:glow_lichen"));
}

#[test]
fn sculk_vein_searches_along_ray_and_places_on_wall_or_floor() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let reg = FeatureRegistry::load(&data).expect("feature registry");
    let stone = data.blocks.state_from_string("minecraft:stone").unwrap();
    let air = data.blocks.state_from_string("minecraft:air").unwrap();
    let mut level = MockLevel::new(&data, air);
    level.blocks.insert((0, 40, 0), stone);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(11));
    let feature = reg.configured.get("minecraft:sculk_vein").unwrap();
    // 原点 50 与石头相距 10，search_range=20 覆盖；沿 DOWN 射线在 y=41 找到地板支撑。
    assert!(feature.place(&mut level, &reg, &mut random, 0, 50, 0));
    let state = level.get_block(0, 41, 0);
    assert_eq!(data.blocks.name(state), "minecraft:sculk_vein");
    assert_eq!(data.blocks.prop_bool(state, "down"), Some(true));
    assert_eq!(level.get_block(0, 50, 0), air, "origin must stay air");
}

#[test]
fn sculk_vein_merges_faces_on_existing_growth() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let reg = FeatureRegistry::load(&data).expect("feature registry");
    let stone = data.blocks.state_from_string("minecraft:stone").unwrap();
    let air = data.blocks.state_from_string("minecraft:air").unwrap();
    let vein = data
        .blocks
        .state("minecraft:sculk_vein", &[("north", "true"), ("east", "true")])
        .unwrap();
    let mut level = MockLevel::new(&data, air);
    level.blocks.insert((0, 40, 0), stone);
    level.blocks.insert((0, 41, -1), stone);
    level.blocks.insert((1, 41, 0), stone);
    level.blocks.insert((0, 41, 0), vein);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(17));
    let feature = reg.configured.get("minecraft:sculk_vein").unwrap();
    assert!(feature.place(&mut level, &reg, &mut random, 0, 50, 0));
    let merged = level.get_block(0, 41, 0);
    assert_eq!(data.blocks.name(merged), "minecraft:sculk_vein");
    assert_eq!(data.blocks.prop_bool(merged, "down"), Some(true));
    assert_eq!(data.blocks.prop_bool(merged, "north"), Some(true));
    assert_eq!(data.blocks.prop_bool(merged, "east"), Some(true));
}

#[test]
fn lake_barrier_requires_solid_existing_state() {
    // `LakeFeature#place` 字节码：屏障写入前必须 `state.isSolid()` 且
    // `canReplaceWithBarrier.test(level, pos)` 同时成立（两者是独立的 continue）。
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let cfg = make_lake_config(
        serde_json::json!({ "id": "minecraft:water", "properties": { "level": "0" } }),
        serde_json::json!({ "id": "minecraft:cobblestone" }),
    );
    let stone = data.blocks.state_from_string("minecraft:stone").unwrap();
    let cave_air = data.blocks.state_from_string("minecraft:cave_air").unwrap();
    let cobble = data.blocks.state_from_string("minecraft:cobblestone").unwrap();
    let mut level = MockLevel::new(&data, stone);
    // 校验环 y<4 保持实心，y>=4 全部为非实心 cave_air（非液体，可通过校验）。
    for x in -8..8 {
        for z in -8..8 {
            for y in 44..48 {
                level.blocks.insert((x, y, z), cave_air);
            }
        }
    }
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(12345));
    assert!(place_lake(&mut level, &mut random, (0, 44, 0), &cfg, cave_air, 0));
    assert!(
        level
            .blocks
            .iter()
            .all(|(&(_, y, _), &s)| y < 44 || s != cobble),
        "barrier must not overwrite non-solid cave_air at y>=44"
    );
}

#[test]
fn lake_validation_ring_accepts_existing_same_fluid() {
    // 字节码：`y < 4 && !state.isSolid() && state != fluidState` 才返回 false。
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let cfg = make_lake_config(
        serde_json::json!({ "id": "minecraft:water", "properties": { "level": "0" } }),
        serde_json::json!({ "id": "minecraft:cobblestone" }),
    );
    let stone = data.blocks.state_from_string("minecraft:stone").unwrap();
    let cave_air = data.blocks.state_from_string("minecraft:cave_air").unwrap();
    let water = data.blocks.state_from_string("minecraft:water[level=0]").unwrap();
    let mut level = MockLevel::new(&data, stone);
    for x in -8..8 {
        for z in -8..8 {
            for y in 36..40 {
                level.blocks.insert((x, y, z), water);
            }
        }
    }
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(12345));
    assert!(
        place_lake(&mut level, &mut random, (0, 44, 0), &cfg, cave_air, 0),
        "same fluid state in y<4 validation ring must be accepted"
    );
}

#[test]
fn lake_freeze_only_applies_to_water_fluid() {
    // 字节码：`fluidState.is(FluidTags.WATER)`；熔岩湖不得结冰。
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let cfg = make_lake_config(
        serde_json::json!({ "id": "minecraft:lava", "properties": { "level": "0" } }),
        serde_json::json!({ "id": "minecraft:stone" }),
    );
    let stone = data.blocks.state_from_string("minecraft:stone").unwrap();
    let cave_air = data.blocks.state_from_string("minecraft:cave_air").unwrap();
    let ice = data.blocks.state_from_string("minecraft:ice").unwrap();
    let mut level = MockLevel::new(&data, stone);
    level.biome = "minecraft:snowy_plains".to_string();
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(12345));
    assert!(place_lake(&mut level, &mut random, (0, 44, 0), &cfg, cave_air, ice));
    assert!(
        !level.blocks.values().any(|&s| s == ice),
        "lava lake must never freeze into ice"
    );
}
