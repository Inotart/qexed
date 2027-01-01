//! 26.4.1 原版配置特征向量回归：`lake`、`freeze_top_layer`。
//!
//! 对照 `joined-26.4.1.jar` 官方映射字节码实现，避免 Unsupported 导致原版地形缺失。

use std::collections::HashMap;

use qexed_world::data::VanillaData;
use qexed_world::decoration::features::{FeatureRegistry, ParsedFeature};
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
        "minecraft:plains".to_string()
    }
    fn get_height(&self, _htype: HeightmapType, _x: i32, _z: i32) -> i32 { 64 }
    fn min_y(&self) -> i32 { -64 }
    fn max_y(&self) -> i32 { 319 }
    fn sea_level(&self) -> i32 { 63 }
    fn level_random(&mut self) -> &mut WorldgenRandom { &mut self.random }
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
