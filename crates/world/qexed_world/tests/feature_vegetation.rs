//! 26.4.1 原版植被/化石配置特征族回归：`vegetation_patch`、
//! `waterlogged_vegetation_patch`、`vines`、`fossil`、`bamboo`、`huge_fungus`、
//! `huge_brown_mushroom`、`huge_red_mushroom`、`root_system`。
//!
//! 直接包含源文件并调用 `parse_*` / `place_*`，不依赖 `features/mod.rs` 接线。

pub use qexed_world::*;

#[path = "../src/decoration/features/vegetation_features.rs"]
mod vegetation_features;

use std::collections::HashMap;

use qexed_world::data::VanillaData;
use qexed_world::decoration::features::FeatureRegistry;
use qexed_world::decoration::level_view::{HeightmapType, LevelView};
use qexed_world::noise::random::{RandomSource, WorldgenRandom};
use serde_json::Value;
use vegetation_features::*;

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
    fn fill_air(&mut self, air: u32, x0: i32, x1: i32, y0: i32, y1: i32, z0: i32, z1: i32) {
        for x in x0..=x1 {
            for y in y0..=y1 {
                for z in z0..=z1 {
                    self.blocks.insert((x, y, z), air);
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

fn raw_feature(data: &VanillaData, id: &str) -> Value {
    data.raw("feature", id)
        .unwrap_or_else(|| panic!("missing feature {id}"))
        .clone()
}

fn registry(data: &VanillaData) -> FeatureRegistry {
    FeatureRegistry::load(data).expect("feature registry")
}

#[test]
fn all_vegetation_family_configured_features_parse() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let ids = [
        "minecraft:bamboo_no_podzol",
        "minecraft:bamboo_some_podzol",
        "minecraft:clay_pool_with_dripleaves",
        "minecraft:clay_with_dripleaves",
        "minecraft:crimson_fungus",
        "minecraft:crimson_fungus_planted",
        "minecraft:fossil_coal",
        "minecraft:fossil_diamonds",
        "minecraft:huge_brown_mushroom",
        "minecraft:huge_red_mushroom",
        "minecraft:moss_patch",
        "minecraft:moss_patch_bonemeal",
        "minecraft:moss_patch_ceiling",
        "minecraft:pale_moss_patch",
        "minecraft:pale_moss_patch_bonemeal",
        "minecraft:rooted_azalea_tree",
        "minecraft:rooted_sulfur_spring",
        "minecraft:vines",
        "minecraft:warped_fungus",
        "minecraft:warped_fungus_planted",
    ];
    for id in ids {
        let cfg = raw_feature(&data, id);
        let ty = cfg.get("type").and_then(Value::as_str).unwrap();
        let res: Result<(), String> = match ty {
            "minecraft:vegetation_patch" => parse_vegetation_patch(&data, &cfg)
                .map(|_| ())
                .map_err(|e| e.to_string()),
            "minecraft:waterlogged_vegetation_patch" => {
                parse_waterlogged_vegetation_patch(&data, &cfg)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }
            "minecraft:vines" => parse_vines(&data, &cfg).map(|_| ()).map_err(|e| e.to_string()),
            "minecraft:fossil" => parse_fossil(&data, &cfg).map(|_| ()).map_err(|e| e.to_string()),
            "minecraft:bamboo" => parse_bamboo(&data, &cfg).map(|_| ()).map_err(|e| e.to_string()),
            "minecraft:huge_fungus" => parse_huge_fungus(&data, &cfg)
                .map(|_| ())
                .map_err(|e| e.to_string()),
            "minecraft:huge_brown_mushroom" => parse_huge_brown_mushroom(&data, &cfg)
                .map(|_| ())
                .map_err(|e| e.to_string()),
            "minecraft:huge_red_mushroom" => parse_huge_red_mushroom(&data, &cfg)
                .map(|_| ())
                .map_err(|e| e.to_string()),
            "minecraft:root_system" => parse_root_system(&data, &cfg)
                .map(|_| ())
                .map_err(|e| e.to_string()),
            other => Err(format!("unexpected type {other}")),
        };
        assert!(res.is_ok(), "{id} parse failed: {:?}", res.err());
    }
}

#[test]
fn parsed_fields_match_vanilla_json() {
    let data = VanillaData::bundled().expect("bundled vanilla data");

    let moss = parse_vegetation_patch(&data, &raw_feature(&data, "minecraft:moss_patch")).unwrap();
    assert_eq!(moss.surface, PatchSurface::Floor);
    assert!(!moss.waterlogged);
    assert!((moss.vegetation_chance - 0.8).abs() < 1e-6);
    assert_eq!(moss.vertical_range, 5);
    assert!((moss.extra_edge_column_chance - 0.3).abs() < 1e-6);

    let ceiling =
        parse_vegetation_patch(&data, &raw_feature(&data, "minecraft:moss_patch_ceiling")).unwrap();
    assert_eq!(ceiling.surface, PatchSurface::Ceiling);
    assert!((ceiling.vegetation_chance - 0.08).abs() < 1e-6);

    let pool = parse_waterlogged_vegetation_patch(
        &data,
        &raw_feature(&data, "minecraft:clay_pool_with_dripleaves"),
    )
    .unwrap();
    assert!(pool.waterlogged);
    assert!((pool.extra_bottom_block_chance - 0.8).abs() < 1e-6);
    assert!((pool.vegetation_chance - 0.1).abs() < 1e-6);

    let bamboo = parse_bamboo(&data, &raw_feature(&data, "minecraft:bamboo_some_podzol")).unwrap();
    assert!((bamboo.probability - 0.2).abs() < 1e-6);
    let bamboo0 = parse_bamboo(&data, &raw_feature(&data, "minecraft:bamboo_no_podzol")).unwrap();
    assert_eq!(bamboo0.probability, 0.0);

    let crimson =
        parse_huge_fungus(&data, &raw_feature(&data, "minecraft:crimson_fungus")).unwrap();
    assert!(!crimson.planted);
    assert_eq!(data.blocks.name(crimson.valid_base_state), "minecraft:crimson_nylium");
    assert_eq!(data.blocks.name(crimson.hat_state), "minecraft:nether_wart_block");
    assert_eq!(data.blocks.name(crimson.decor_state), "minecraft:shroomlight");
    let planted =
        parse_huge_fungus(&data, &raw_feature(&data, "minecraft:crimson_fungus_planted")).unwrap();
    assert!(planted.planted);

    let brown =
        parse_huge_brown_mushroom(&data, &raw_feature(&data, "minecraft:huge_brown_mushroom"))
            .unwrap();
    assert_eq!(brown.foliage_radius, 3);
    let red =
        parse_huge_red_mushroom(&data, &raw_feature(&data, "minecraft:huge_red_mushroom")).unwrap();
    // huge_red_mushroom.json 未显式写 foliage_radius -> Codec 默认 2。
    assert_eq!(red.foliage_radius, 2);

    let azalea =
        parse_root_system(&data, &raw_feature(&data, "minecraft:rooted_azalea_tree")).unwrap();
    assert_eq!(azalea.required_vertical_space_for_tree, 3);
    assert_eq!(azalea.root_radius, 3);
    assert_eq!(azalea.hanging_root_placement_attempts, 20);
    assert_eq!(azalea.root_column_max_height, 100);
    assert_eq!(azalea.allowed_vertical_water_for_tree, 2);

    let sulfur =
        parse_root_system(&data, &raw_feature(&data, "minecraft:rooted_sulfur_spring")).unwrap();
    assert_eq!(sulfur.level_test_distance, 8);
    assert_eq!(sulfur.max_level_deviation, 2);
    assert_eq!(sulfur.required_vertical_space_for_tree, 5);
    assert_eq!(sulfur.root_column_max_height, 184);

    let fossil =
        parse_fossil(&data, &raw_feature(&data, "minecraft:fossil_coal")).unwrap();
    assert_eq!(fossil.fossil_structures.len(), 8);
    assert_eq!(fossil.overlay_structures.len(), 8);
    assert_eq!(fossil.max_empty_corners_allowed, 4);
    assert_eq!(fossil.fossil_processors.len(), 2);
    assert_eq!(fossil.overlay_processors.len(), 2);
}

#[test]
fn vines_attach_to_acceptable_neighbour() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let air = data.blocks.default_state("minecraft:air").unwrap();
    let stone = data.blocks.default_state("minecraft:stone").unwrap();
    let cfg = parse_vines(&data, &raw_feature(&data, "minecraft:vines")).unwrap();
    let _ = cfg;

    // 原点非空气 -> false。
    let mut solid = MockLevel::new(&data, stone, 64);
    assert!(!place_vines(&mut solid, (0, 40, 0)));

    // 北侧有石头 -> 放置 north=true 的藤蔓。
    let mut level = MockLevel::new(&data, air, 64);
    level.blocks.insert((0, 40, -1), stone);
    assert!(place_vines(&mut level, (0, 40, 0)));
    let state = level.get_block(0, 40, 0);
    assert_eq!(data.blocks.name(state), "minecraft:vine");
    assert_eq!(data.blocks.prop_bool(state, "north"), Some(true));

    // 无任何可附着邻居 -> false 且不放置。
    let mut empty = MockLevel::new(&data, air, 64);
    assert!(!place_vines(&mut empty, (0, 40, 0)));
    assert!(empty.blocks.is_empty());
}

#[test]
fn bamboo_grows_stalk_with_large_leaves() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let air = data.blocks.default_state("minecraft:air").unwrap();
    let grass = data.blocks.default_state("minecraft:grass_block").unwrap();
    let mut level = MockLevel::new(&data, air, 64);
    level.blocks.insert((0, 63, 0), grass);
    let cfg = parse_bamboo(&data, &raw_feature(&data, "minecraft:bamboo_some_podzol")).unwrap();
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(12345));
    assert!(place_bamboo(&mut level, &mut random, (0, 64, 0), &cfg));
    let base = level.get_block(0, 64, 0);
    assert_eq!(data.blocks.name(base), "minecraft:bamboo");
    assert_eq!(data.blocks.prop_str(base, "age"), Some("1"));
    assert_eq!(data.blocks.prop_str(base, "leaves"), Some("none"));
    assert_eq!(data.blocks.prop_str(base, "stage"), Some("0"));
    assert!(level.count_name("minecraft:bamboo") >= 5);
}

#[test]
fn bamboo_podzol_radius_replaces_surface() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let air = data.blocks.default_state("minecraft:air").unwrap();
    let grass = data.blocks.default_state("minecraft:grass_block").unwrap();
    let mut level = MockLevel::new(&data, air, 64);
    // get_height = 64 -> 地表 y=63。竹子原点下方放草方块以通过 canSurvive。
    for x in -6..=6 {
        for z in -6..=6 {
            level.blocks.insert((x, 63, z), grass);
        }
    }
    let cfg_json = serde_json::json!({
        "type": "minecraft:bamboo",
        "probability": 1.0
    });
    let cfg = parse_bamboo(&data, &cfg_json).unwrap();
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(7));
    assert!(place_bamboo(&mut level, &mut random, (0, 64, 0), &cfg));
    assert!(
        level.count_name("minecraft:podzol") > 0,
        "probability=1.0 must replace surface blocks with podzol"
    );
}

#[test]
fn huge_brown_mushroom_places_cap_and_stem() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let air = data.blocks.default_state("minecraft:air").unwrap();
    let dirt = data.blocks.default_state("minecraft:dirt").unwrap();
    let mut level = MockLevel::new(&data, air, 64);
    level.blocks.insert((0, 63, 0), dirt);
    let cfg = parse_huge_brown_mushroom(
        &data,
        &raw_feature(&data, "minecraft:huge_brown_mushroom"),
    )
    .unwrap();
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(42));
    assert!(place_huge_brown_mushroom(&mut level, &mut random, (0, 64, 0), &cfg));
    assert!(level.count_name("minecraft:mushroom_stem") > 0);
    assert!(level.count_name("minecraft:brown_mushroom_block") > 0);
    // 原版方块属性：棕色蘑菇顶盖仅东西南北，不含 down/up 面；茎 up/down=false。
    let stem = level.get_block(0, 64, 0);
    assert_eq!(data.blocks.prop_bool(stem, "up"), Some(false));
    assert_eq!(data.blocks.prop_bool(stem, "down"), Some(false));

    // 不可放置的基底 -> 失败。
    let mut bad = MockLevel::new(&data, air, 64);
    bad.blocks.insert((0, 63, 0), data.blocks.default_state("minecraft:stone").unwrap());
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(42));
    assert!(!place_huge_brown_mushroom(&mut bad, &mut random, (0, 64, 0), &cfg));
}

#[test]
fn huge_red_mushroom_places_cap_and_stem() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let air = data.blocks.default_state("minecraft:air").unwrap();
    let mycelium = data.blocks.default_state("minecraft:mycelium").unwrap();
    let mut level = MockLevel::new(&data, air, 64);
    level.blocks.insert((0, 63, 0), mycelium);
    let cfg =
        parse_huge_red_mushroom(&data, &raw_feature(&data, "minecraft:huge_red_mushroom")).unwrap();
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(42));
    assert!(place_huge_red_mushroom(&mut level, &mut random, (0, 64, 0), &cfg));
    assert!(level.count_name("minecraft:mushroom_stem") > 0);
    assert!(level.count_name("minecraft:red_mushroom_block") > 0);
}

#[test]
fn huge_fungus_places_stem_hat_and_weeping_vines() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let air = data.blocks.default_state("minecraft:air").unwrap();
    let nylium = data.blocks.default_state("minecraft:crimson_nylium").unwrap();
    let stone = data.blocks.default_state("minecraft:stone").unwrap();
    let cfg = parse_huge_fungus(&data, &raw_feature(&data, "minecraft:crimson_fungus")).unwrap();

    let mut level = MockLevel::new(&data, air, 64);
    level.blocks.insert((0, 63, 0), nylium);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(11));
    assert!(place_huge_fungus(&mut level, &mut random, (0, 64, 0), &cfg));
    assert!(level.count_name("minecraft:crimson_stem") > 0);
    assert!(level.count_name("minecraft:nether_wart_block") > 0);
    assert!(
        level.count_name("minecraft:weeping_vines") > 0
            || level.count_name("minecraft:weeping_vines_plant") > 0,
        "crimson huge fungus should hang weeping vines"
    );

    // planted 变体：茎从 y=64 起、下方非空气时 destroyBlock 后放置。
    let planted_cfg = parse_huge_fungus(
        &data,
        &raw_feature(&data, "minecraft:crimson_fungus_planted"),
    )
    .unwrap();
    let mut planted_level = MockLevel::new(&data, air, 64);
    planted_level.blocks.insert((0, 63, 0), nylium);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(11));
    assert!(place_huge_fungus(
        &mut planted_level,
        &mut random,
        (0, 64, 0),
        &planted_cfg
    ));
    assert_eq!(data.blocks.name(planted_level.get_block(0, 64, 0)), "minecraft:crimson_stem");

    // 基底不是 crimson_nylium -> false。
    let mut wrong = MockLevel::new(&data, air, 64);
    wrong.blocks.insert((0, 63, 0), stone);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(11));
    assert!(!place_huge_fungus(&mut wrong, &mut random, (0, 64, 0), &cfg));
}

#[test]
fn vegetation_patch_places_moss_ground() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let air = data.blocks.default_state("minecraft:air").unwrap();
    let stone = data.blocks.default_state("minecraft:stone").unwrap();
    let reg = registry(&data);
    let cfg = parse_vegetation_patch(&data, &raw_feature(&data, "minecraft:moss_patch")).unwrap();
    let mut level = MockLevel::new(&data, stone, 64);
    level.fill_air(air, -12, 12, 64, 72, -12, 12);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(12345));
    assert!(place_vegetation_patch(
        &mut level,
        &reg,
        &mut random,
        (0, 64, 0),
        &cfg
    ));
    assert!(
        level.count_name("minecraft:moss_block") > 0,
        "moss_patch must replace stone with moss_block"
    );
    assert_eq!(
        data.blocks.name(level.get_block(0, 62, 0)),
        "minecraft:stone",
        "non-patch deep stone must remain"
    );
}

#[test]
fn vegetation_patch_ceiling_places_ground_on_ceiling() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let air = data.blocks.default_state("minecraft:air").unwrap();
    let stone = data.blocks.default_state("minecraft:stone").unwrap();
    let reg = registry(&data);
    let cfg = parse_vegetation_patch(
        &data,
        &raw_feature(&data, "minecraft:moss_patch_ceiling"),
    )
    .unwrap();
    // 原点上方为石头天花板，下方为空气。
    let mut level = MockLevel::new(&data, air, 64);
    for x in -12..=12 {
        for z in -12..=12 {
            for y in 65..=72 {
                level.blocks.insert((x, y, z), stone);
            }
        }
    }
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(12345));
    assert!(place_vegetation_patch(
        &mut level,
        &reg,
        &mut random,
        (0, 64, 0),
        &cfg
    ));
    assert!(level.count_name("minecraft:moss_block") > 0);
    // 天花板 patch 向 UP 方向替换，y=65 层出现 moss_block。
    assert_eq!(
        data.blocks.name(level.get_block(0, 65, 0)),
        "minecraft:moss_block"
    );
}

#[test]
fn waterlogged_vegetation_patch_fills_enclosed_columns_with_water() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let air = data.blocks.default_state("minecraft:air").unwrap();
    let stone = data.blocks.default_state("minecraft:stone").unwrap();
    let reg = registry(&data);
    let cfg = parse_waterlogged_vegetation_patch(
        &data,
        &raw_feature(&data, "minecraft:clay_pool_with_dripleaves"),
    )
    .unwrap();
    let mut level = MockLevel::new(&data, stone, 64);
    level.fill_air(air, -12, 12, 64, 72, -12, 12);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(12345));
    assert!(place_waterlogged_vegetation_patch(
        &mut level,
        &reg,
        &mut random,
        (0, 64, 0),
        &cfg
    ));
    assert!(level.count_name("minecraft:clay") > 0);
    assert!(
        level.count_name("minecraft:water") > 0,
        "enclosed patch columns must be waterlogged into water"
    );
}

#[test]
fn fossil_rejects_too_many_empty_corners_and_places_template() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let air = data.blocks.default_state("minecraft:air").unwrap();
    let stone = data.blocks.default_state("minecraft:stone").unwrap();
    let cfg = parse_fossil(&data, &raw_feature(&data, "minecraft:fossil_coal")).unwrap();

    // 全空气世界：8 个角落全为空 -> countEmptyCorners=8 > 4 -> false。
    let mut empty = MockLevel::new(&data, air, 40);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(1));
    assert!(!place_fossil(&mut empty, &mut random, (0, 40, 0), &cfg));
    assert!(empty.blocks.is_empty());

    // 石头世界：模板应放置骨块 / 煤炭矿石（按种子寻找有方块保留的一次）。
    let mut placed = false;
    for seed in 0..64i64 {
        let mut level = MockLevel::new(&data, stone, 40);
        let mut random = WorldgenRandom::new(RandomSource::xoroshiro(seed));
        if place_fossil(&mut level, &mut random, (0, 40, 0), &cfg)
            && level.count_name("minecraft:bone_block") > 0
            && level.count_name("minecraft:coal_ore") > 0
        {
            placed = true;
            break;
        }
    }
    assert!(
        placed,
        "fossil_coal must place bone_block and overlay coal_ore in stone"
    );
}

#[test]
fn root_system_places_tree_roots_and_hanging_roots() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let air = data.blocks.default_state("minecraft:air").unwrap();
    let stone = data.blocks.default_state("minecraft:stone").unwrap();
    let grass = data.blocks.default_state("minecraft:grass_block").unwrap();
    let reg = registry(&data);
    let cfg = parse_root_system(&data, &raw_feature(&data, "minecraft:rooted_azalea_tree")).unwrap();

    // 原点位于地下空气腔（y=50），向上穿过石头，在 y=64 表面空气处放置杜鹃树；
    // 树下方 y=63 为草方块（azalea_grows_on），上方 3 格为空气。
    let mut level = MockLevel::new(&data, stone, 64);
    level.blocks.insert((0, 50, 0), air);
    // 原点周围留出地下空气腔，供 hanging_roots 在根柱旁生成。
    for x in -3..=3 {
        for z in -3..=3 {
            level.blocks.insert((x, 50, z), air);
        }
    }
    level.fill_air(air, -8, 8, 64, 80, -8, 8);
    level.blocks.insert((0, 63, 0), grass);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(12345));
    assert!(place_root_system(
        &mut level,
        &reg,
        &mut random,
        (0, 50, 0),
        &cfg
    ));
    assert!(
        level.count_name("minecraft:rooted_dirt") > 0,
        "root_system must convert root column to rooted_dirt"
    );
    let log_count = level
        .blocks
        .values()
        .filter(|&&s| data.blocks.name(s) == "minecraft:oak_log")
        .count();
    assert!(log_count > 0, "azalea tree trunk must be placed");
    let leaves_count = level
        .blocks
        .values()
        .filter(|&&s| {
            let n = data.blocks.name(s);
            n == "minecraft:azalea_leaves" || n == "minecraft:flowering_azalea_leaves"
        })
        .count();
    assert!(leaves_count > 0, "azalea tree foliage must be placed");
    assert!(
        level.count_name("minecraft:hanging_roots") > 0,
        "root_system must place hanging_roots in nearby air pockets"
    );

    // 原点非空气 -> false。
    let mut solid = MockLevel::new(&data, stone, 64);
    let mut random = WorldgenRandom::new(RandomSource::xoroshiro(12345));
    assert!(!place_root_system(&mut solid, &reg, &mut random, (0, 50, 0), &cfg));
}
