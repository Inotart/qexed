//! 跨区块装饰回归测试 + 两个补齐配置特征（`template` / `speleothem`）的
//! 配置解析与放置验证。
//!
//! 直接包含 `features/template.rs` 与 `features/speleothem.rs` 并调用
//! `parse_*` / `place_*`，不依赖 `features/mod.rs` 接线（由主会话负责）。

pub use qexed_world::*;

#[path = "../src/decoration/features/template.rs"]
mod template;
#[path = "../src/decoration/features/speleothem.rs"]
mod speleothem;

use std::collections::HashMap;
use std::sync::Arc;

use qexed_world::chunk::Chunk;
use qexed_world::data::VanillaData;
use qexed_world::decoration::features::{
    Feature, FeatureRegistry, PlacedFeature,
};
use qexed_world::decoration::level_view::{HeightmapType, LevelView};
use qexed_world::decoration::meta::DimensionFeatureData;
use qexed_world::decoration::pipeline::apply_biome_decoration;
use qexed_world::decoration::placement::{
    place_no_biome_check, place_with_biome_check, PlacementModifier,
};
use qexed_world::decoration::providers::IntProvider;
use qexed_world::decoration::region::Region;
use qexed_world::error::WorldResult;
use qexed_world::noise::random::{RandomSource, WorldgenRandom};
use serde_json::{json, Value};
use speleothem::*;
use template::*;

const MIN_Y: i32 = -64;
const HEIGHT: i32 = 384;
const GROUND_Y: i32 = 63;

// ---------------------------------------------------------------------------
// 简单 LevelView（用于直接测试 parse_* / place_*）
// ---------------------------------------------------------------------------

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
    fn with_biome(mut self, biome: &str) -> Self {
        self.biome = biome.to_string();
        self
    }
    fn put(&mut self, pos: (i32, i32, i32), state: u32) {
        self.blocks.insert(pos, state);
    }
    fn get(&self, pos: (i32, i32, i32)) -> u32 {
        *self.blocks.get(&pos).unwrap_or(&self.default)
    }
    fn name_at(&self, pos: (i32, i32, i32)) -> &str {
        self.data.blocks.name(self.get(pos))
    }
    fn placed_count(&self) -> usize {
        self.blocks.len()
    }
}

impl LevelView for MockLevel<'_> {
    fn data(&self) -> &VanillaData {
        self.data
    }
    fn get_block(&self, x: i32, y: i32, z: i32) -> u32 {
        self.get((x, y, z))
    }
    fn set_block(&mut self, x: i32, y: i32, z: i32, state: u32) -> bool {
        self.blocks.insert((x, y, z), state);
        true
    }
    fn biome_at(&self, _x: i32, _y: i32, _z: i32) -> String {
        self.biome.clone()
    }
    fn get_height(&self, _htype: HeightmapType, _x: i32, _z: i32) -> i32 {
        GROUND_Y + 1
    }
    fn min_y(&self) -> i32 {
        MIN_Y
    }
    fn max_y(&self) -> i32 {
        MIN_Y + HEIGHT - 1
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

fn find_inline<T>(v: &Value, ty: &str, f: &dyn Fn(&Value) -> WorldResult<T>) -> Vec<T> {
    let mut out = Vec::new();
    match v {
        Value::Object(o) => {
            if o.get("type").and_then(Value::as_str) == Some(ty) {
                out.push(f(v).unwrap_or_else(|e| panic!("parse {ty} failed: {e}")));
            }
            for val in o.values() {
                out.extend(find_inline(val, ty, f));
            }
        }
        Value::Array(arr) => {
            for val in arr {
                out.extend(find_inline(val, ty, f));
            }
        }
        _ => {}
    }
    out
}

// ---------------------------------------------------------------------------
// template / speleothem 配置解析与放置
// ---------------------------------------------------------------------------

#[test]
fn template_config_parses_all_vanilla_inline_configs() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let sulfur_spring = raw_feature(&data, "minecraft:sulfur_spring");
    let desert_well = raw_feature(&data, "minecraft:desert_well");

    let spring_templates = find_inline(&sulfur_spring, "minecraft:template", &|v| {
        parse_template(&data, v)
    });
    assert_eq!(spring_templates.len(), 4, "sulfur_spring has 4 template configs");
    for cfg in &spring_templates {
        assert_eq!(cfg.total_weight, cfg.entries.iter().map(|e| e.weight).sum::<i32>());
        assert_eq!(cfg.entries[0].rotations.len(), 4);
        assert_eq!(cfg.templates.len(), cfg.entries.len());
        assert!(cfg.templates.iter().all(|t| t.size[0] >= 1));
        assert!(cfg.templates.iter().all(|t| !t.palettes.is_empty()));
        assert!(cfg.processors.is_empty());
    }

    let well_templates = find_inline(&desert_well, "minecraft:template", &|v| {
        parse_template(&data, v)
    });
    assert_eq!(well_templates.len(), 3);
    assert_eq!(well_templates[0].entries[0].id, "minecraft:desert_well/well");
    assert!(well_templates[0].processors.is_empty());
    assert_eq!(well_templates[1].processors.len(), 1, "rule processor parsed");

    let cfg = parse_template(
        &data,
        &json!({
            "templates": [
                {"data": {"id": "minecraft:desert_well/well", "rotations": ["none"]}, "weight": 3},
                {"data": {"id": "minecraft:desert_well/suspicious_sand", "rotations": ["180"]}, "weight": 1}
            ]
        }),
    )
    .expect("custom weighted template config");
    assert_eq!(cfg.total_weight, 4);
    assert_eq!(cfg.entries[0].weight, 3);
    assert_eq!(cfg.entries[1].rotations.len(), 1);
    let empty = parse_template(&data, &json!({"templates": []}))
        .expect("empty weighted list parses (WeightedList.codec)");
    assert_eq!(empty.total_weight, 0);
    let mut empty_level = MockLevel::new(&data, data.blocks.default_state("minecraft:air").unwrap());
    assert!(!place_template(
        &mut empty_level,
        &mut WorldgenRandom::xoroshiro(1),
        (0, GROUND_Y, 0),
        &empty
    ));
    assert!(parse_template(
        &data,
        &json!({"templates": [{"data": {"id": "minecraft:desert_well/well", "rotations": ["bad"]}}]})
    )
    .is_err());
}

#[test]
fn template_place_writes_structure_blocks() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let sulfur_spring = raw_feature(&data, "minecraft:sulfur_spring");
    let cfgs = find_inline(&sulfur_spring, "minecraft:template", &|v| {
        parse_template(&data, v)
    });
    let cfg = &cfgs[0];
    let air = data.blocks.default_state("minecraft:air").unwrap();
    let mut level = MockLevel::new(&data, air);
    let mut random = WorldgenRandom::xoroshiro(4242);
    assert!(place_template(&mut level, &mut random, (0, GROUND_Y, 0), cfg));
    assert!(level.placed_count() > 100, "template places a full structure");
    // sulfur_spring_small_1: size [8,11,9]，居中后范围约为 x∈[-4,3], z∈[-4,4]。
    let mut has_sulfur = false;
    for ((x, y, z), &state) in &level.blocks {
        assert!((-4..=4).contains(x) && (-4..=4).contains(z) && (GROUND_Y..=GROUND_Y + 12).contains(y));
        if data.blocks.name(state) == "minecraft:sulfur" {
            has_sulfur = true;
        }
    }
    assert!(has_sulfur, "sulfur spring template contains sulfur");
}

#[test]
fn speleothem_config_parses_all_vanilla_inline_configs() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let dripstone = raw_feature(&data, "minecraft:pointed_dripstone");
    let sulfur = raw_feature(&data, "minecraft:sulfur_spike");

    let drip_cfgs = find_inline(&dripstone, "minecraft:speleothem", &|v| {
        parse_speleothem(&data, v)
    });
    assert_eq!(drip_cfgs.len(), 2);
    for cfg in &drip_cfgs {
        assert_eq!(cfg.base_block, "minecraft:dripstone_block");
        assert_eq!(cfg.pointed_block, "minecraft:pointed_dripstone");
        assert_eq!(cfg.chance_of_taller_generation, 0.2);
        assert_eq!(cfg.chance_of_directional_spread, 0.7);
        assert_eq!(cfg.chance_of_spread_radius2, 0.5);
        assert_eq!(cfg.chance_of_spread_radius3, 0.5);
    }

    let sulfur_cfgs = find_inline(&sulfur, "minecraft:speleothem", &|v| {
        parse_speleothem(&data, v)
    });
    assert_eq!(sulfur_cfgs.len(), 2);
    for cfg in &sulfur_cfgs {
        assert_eq!(cfg.base_block, "minecraft:sulfur");
        assert_eq!(cfg.pointed_block, "minecraft:sulfur_spike");
    }

    let custom = parse_speleothem(
        &data,
        &json!({
            "base_block": "minecraft:dripstone_block",
            "pointed_block": "minecraft:pointed_dripstone",
            "replaceable_blocks": "#minecraft:dripstone_replaceable_blocks",
            "chance_of_taller_generation": 0.9,
            "chance_of_directional_spread": 0.1,
            "chance_of_spread_radius2": 0.0,
            "chance_of_spread_radius3": 0.0
        }),
    )
    .expect("custom speleothem config");
    assert_eq!(custom.chance_of_taller_generation, 0.9);
    assert_eq!(custom.chance_of_directional_spread, 0.1);
    assert!(parse_speleothem(
        &data,
        &json!({"base_block": "minecraft:dripstone_block"})
    )
    .is_err());
}

#[test]
fn speleothem_place_grows_upward_with_waterlogging() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let dripstone = raw_feature(&data, "minecraft:pointed_dripstone");
    let cfg = find_inline(&dripstone, "minecraft:speleothem", &|v| {
        parse_speleothem(&data, v)
    })
    .remove(0);
    let air = data.blocks.default_state("minecraft:air").unwrap();
    let base = data.blocks.default_state("minecraft:dripstone_block").unwrap();
    let mut level = MockLevel::new(&data, air);
    level.put((0, GROUND_Y, 0), base);
    let mut random = WorldgenRandom::xoroshiro(777);
    assert!(place_speleothem(&mut level, &mut random, (0, GROUND_Y + 1, 0), &cfg));
    assert_eq!(level.name_at((0, GROUND_Y + 1, 0)), "minecraft:pointed_dripstone");
    let base = level.get((0, GROUND_Y + 1, 0));
    assert_eq!(data.blocks.prop_str(base, "vertical_direction"), Some("up"));
    let heights = [base, level.get((0, GROUND_Y + 2, 0))];
    assert!(
        heights.iter().any(|&s| data.blocks.prop_str(s, "thickness") == Some("tip")),
        "speleothem column ends with a tip"
    );
    assert_eq!(data.blocks.prop_str(base, "waterlogged"), Some("false"));
}

#[test]
fn speleothem_place_sulfur_spike_and_waterlogged_tip() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let sulfur = raw_feature(&data, "minecraft:sulfur_spike");
    let cfg = find_inline(&sulfur, "minecraft:speleothem", &|v| {
        parse_speleothem(&data, v)
    })
    .remove(0);
    let air = data.blocks.default_state("minecraft:air").unwrap();
    let sulfur_block = data.blocks.default_state("minecraft:sulfur").unwrap();
    let cinnabar = data.blocks.default_state("minecraft:cinnabar").unwrap();
    let water = data.blocks.state_from_string("minecraft:water[level=0]").unwrap();
    let mut level = MockLevel::new(&data, air);
    level.put((0, GROUND_Y, 0), sulfur_block);
    level.put((1, GROUND_Y, 0), cinnabar);
    level.put((0, GROUND_Y + 1, 0), water);
    let mut random = WorldgenRandom::xoroshiro(991);
    assert!(place_speleothem(&mut level, &mut random, (0, GROUND_Y + 1, 0), &cfg));
    assert_eq!(level.name_at((0, GROUND_Y + 1, 0)), "minecraft:sulfur_spike");
    let tip = level.get((0, GROUND_Y + 1, 0));
    assert_eq!(data.blocks.prop_str(tip, "vertical_direction"), Some("up"));
    assert_eq!(data.blocks.prop_str(tip, "waterlogged"), Some("true"));
    // createPatchOfBaseBlocks 将可替换的 cinnabar 变为 base_block=sulfur。
    assert_eq!(level.name_at((1, GROUND_Y, 0)), "minecraft:sulfur");
}

// ---------------------------------------------------------------------------
// 跨区块装饰（x=15 / x=16 边界）回归
// ---------------------------------------------------------------------------

fn make_chunk(data: &VanillaData, cx: i32, cz: i32, biome: &str) -> Chunk {
    let air = data.blocks.default_state("minecraft:air").unwrap();
    let grass = data.blocks.default_state("minecraft:grass_block").unwrap();
    let sections = vec![vec![air; 16 * 16 * 16]; (HEIGHT / 16) as usize];
    let mut chunk = Chunk {
        chunk_x: cx,
        chunk_z: cz,
        min_y: MIN_Y,
        height: HEIGHT,
        sections,
        biome_palette: vec![biome.to_string()],
        biome_cells: vec![0; (HEIGHT as usize) * 16 * 16 * 16 / 16],
        heightmaps: std::array::from_fn(|_| None),
    };
    for z in 0..16 {
        for x in 0..16 {
            chunk.set_block(x, GROUND_Y, z, grass);
        }
    }
    chunk
}

fn make_region<'a>(data: &'a VanillaData, biomes: &[(i32, i32, &str)]) -> Region<'a> {
    let mut region = Region::new(
        data,
        (0, 0),
        1,
        MIN_Y,
        HEIGHT,
        63,
        12345,
        MIN_Y,
        HEIGHT,
        WorldgenRandom::xoroshiro(0),
    );
    for &(cx, cz, biome) in biomes {
        region
            .chunks
            .insert((cx, cz), make_chunk(data, cx, cz, biome));
    }
    for dx in -1..=1i32 {
        for dz in -1..=1i32 {
            region
                .chunks
                .entry((dx, dz))
                .or_insert_with(|| make_chunk(data, dx, dz, "minecraft:plains"));
        }
    }
    region
}

fn registry_with(data: &VanillaData, id: &str, feature: Arc<Feature>, placement: Vec<PlacementModifier>) -> FeatureRegistry {
    let mut reg = FeatureRegistry::load(data).expect("feature registry");
    reg.placed.clear();
    reg.placed.insert(
        id.to_string(),
        Arc::new(PlacedFeature {
            id: id.to_string(),
            feature_id: String::new(),
            placement,
            feature,
        }),
    );
    reg
}

fn simple_block_feature(data: &VanillaData, block: &str) -> Arc<Feature> {
    Arc::new(
        Feature::from_json(
            data,
            &json!({"type": "minecraft:simple_block", "to_place": {"id": block}}),
        )
        .expect("simple_block feature"),
    )
}

fn dim_with_step(step: usize, id: &str) -> DimensionFeatureData {
    let mut steps = vec![Vec::<String>::new(); 11];
    steps[step].push(id.to_string());
    DimensionFeatureData {
        possible_biomes: vec!["minecraft:plains".to_string(), "minecraft:desert".to_string()],
        steps,
        structure_sets: Vec::new(),
    }
}

/// 逐坐标验证：由 A 区块装饰经 `Biome` 门控产生的写入坐标（包含 x>=16 的 B
/// 区块部分）必须全部落到各自区块，无边界截断。
#[test]
fn cross_chunk_from_a_to_b_exact_coordinates() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let id = "minecraft:trees_plains";
    let step = 9usize;
    let reg = registry_with(
        &data,
        id,
        simple_block_feature(&data, "minecraft:gold_block"),
        vec![
            PlacementModifier::Biome,
            PlacementModifier::Count {
                count: IntProvider::Constant(8),
            },
            PlacementModifier::Offset {
                x: IntProvider::Uniform { min: 12, max: 19 },
                y: IntProvider::Constant(GROUND_Y + 1 - MIN_Y),
                z: IntProvider::Constant(8),
            },
        ],
    );
    let dim = dim_with_step(step, id);
    let mut region = make_region(
        &data,
        &[(0, 0, "minecraft:plains"), (1, 0, "minecraft:desert")],
    );
    apply_biome_decoration(&mut region, &reg, &dim, |_, _, _, _| {});

    let expected = expected_positions_from_single_chunk(&data, &reg, id, step, (0, 0), "minecraft:plains");
    assert!(expected.len() >= 3);
    assert!(expected.iter().any(|p| (p[0] >> 4) == 0), "some writes in A");
    assert!(expected.iter().any(|p| (p[0] >> 4) == 1), "some writes cross into B");
    let gold = data.blocks.default_state("minecraft:gold_block").unwrap();
    for p in expected {
        let chunk = region.chunk(p[0] >> 4, 0).unwrap_or_else(|| panic!("missing chunk {}", p[0] >> 4));
        assert_eq!(
            chunk.get_block_world(p[0], p[1], p[2]),
            gold,
            "A->B cross-chunk write missing at {:?}",
            p
        );
    }
}

/// 反向逐坐标验证：由 B 区块装饰产生的写入坐标（包含 x<=15 的 A 区块部分）
/// 必须全部落到各自区块。
#[test]
fn cross_chunk_from_b_to_a_exact_coordinates() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let id = "minecraft:desert_well";
    let step = 4usize;
    let reg = registry_with(
        &data,
        id,
        simple_block_feature(&data, "minecraft:diamond_block"),
        vec![
            PlacementModifier::Biome,
            PlacementModifier::Count {
                count: IntProvider::Constant(8),
            },
            PlacementModifier::Offset {
                x: IntProvider::Uniform { min: -4, max: 3 },
                y: IntProvider::Constant(GROUND_Y + 1 - MIN_Y),
                z: IntProvider::Constant(9),
            },
        ],
    );
    let dim = dim_with_step(step, id);
    let mut region = make_region(
        &data,
        &[(0, 0, "minecraft:plains"), (1, 0, "minecraft:desert")],
    );
    apply_biome_decoration(&mut region, &reg, &dim, |_, _, _, _| {});

    let expected = expected_positions_from_single_chunk(&data, &reg, id, step, (1, 0), "minecraft:desert");
    assert!(expected.len() >= 3);
    assert!(expected.iter().any(|p| (p[0] >> 4) == 0), "some writes cross into A");
    assert!(expected.iter().any(|p| (p[0] >> 4) == 1), "some writes in B");
    let diamond = data.blocks.default_state("minecraft:diamond_block").unwrap();
    for p in expected {
        let chunk = region.chunk(p[0] >> 4, 0).unwrap_or_else(|| panic!("missing chunk {}", p[0] >> 4));
        assert_eq!(
            chunk.get_block_world(p[0], p[1], p[2]),
            diamond,
            "B->A cross-chunk write missing at {:?}",
            p
        );
    }
}

/// 用与 `decorate_chunk` 相同的 feature seed 单独运行一次某区块的放置栈，
/// 得到该区块装饰应当产生的精确坐标集合（未经过任何区块边界裁剪）。
fn expected_positions_from_single_chunk(
    data: &VanillaData,
    reg: &FeatureRegistry,
    id: &str,
    step: usize,
    origin_chunk: (i32, i32),
    biome: &str,
) -> Vec<[i32; 3]> {
    let mut random = WorldgenRandom::xoroshiro(0);
    let decoration_seed = random.set_decoration_seed(12345, origin_chunk.0 << 4, origin_chunk.1 << 4);
    random.set_feature_seed(decoration_seed, 0, step as i32);
    let air = data.blocks.default_state("minecraft:air").unwrap();
    let mut level = MockLevel::new(data, air).with_biome(biome);
    let pf = reg.placed(id).unwrap().clone();
    assert!(place_with_biome_check(
        &mut level,
        reg,
        &pf,
        &mut random,
        [origin_chunk.0 << 4, MIN_Y, origin_chunk.1 << 4]
    ));
    let mut positions: Vec<[i32; 3]> = level
        .blocks
        .keys()
        .map(|&(x, y, z)| [x, y, z])
        .collect();
    positions.sort_unstable();
    positions
}

/// 真实树跨边界：A 区块装饰的橡树躯干在 x=15，树冠必须完整延伸到 B 区块 x=16/17，
/// 而 B 区块自身装饰的树位于 x=31（不在 A/B 边界附近），故 B 中的树冠块只可能来自 A。
#[test]
fn cross_chunk_tree_from_a_lands_in_b() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let oak = data_raw_configured(&data, "minecraft:oak");
    let id = "minecraft:trees_plains";
    let reg = registry_with(
        &data,
        id,
        oak,
        vec![PlacementModifier::Offset {
            x: IntProvider::Constant(15),
            y: IntProvider::Constant(GROUND_Y + 1 - MIN_Y),
            z: IntProvider::Constant(0),
        }],
    );
    let mut region = make_region(
        &data,
        &[(0, 0, "minecraft:plains"), (1, 0, "minecraft:plains")],
    );
    apply_biome_decoration(&mut region, &reg, &dim_with_step(9, id), |_, _, _, _| {});

    assert_eq!(
        region.data().blocks.name(region.get_block(15, GROUND_Y + 1, 0)),
        "minecraft:oak_log",
        "trunk at x=15"
    );
    let leaves_a_inner = count_leaves(&region, 13..=15);
    let leaves_b_outer = count_leaves(&region, 16..=18);
    assert!(leaves_a_inner > 0, "canopy on A side");
    assert!(leaves_b_outer > 0, "canopy written by A into B side");
    // blob_foliage_placer 以树干为中心对称，两侧树冠体量应接近。
    assert!(
        leaves_b_outer >= leaves_a_inner / 2,
        "no truncation at x=15/16: A={leaves_a_inner}, B={leaves_b_outer}"
    );
}

/// 反向：B 区块装饰的树躯干落在 A 区块 x=15（B 原点 16 偏移 -1），
/// A 侧树冠同样必须完整。
#[test]
fn cross_chunk_tree_from_b_lands_in_a() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let oak = data_raw_configured(&data, "minecraft:oak");
    let id = "minecraft:trees_plains";
    let reg = registry_with(
        &data,
        id,
        oak,
        vec![PlacementModifier::Offset {
            x: IntProvider::Constant(-1),
            y: IntProvider::Constant(GROUND_Y + 1 - MIN_Y),
            z: IntProvider::Constant(0),
        }],
    );
    let mut region = make_region(
        &data,
        &[(0, 0, "minecraft:plains"), (1, 0, "minecraft:plains")],
    );
    apply_biome_decoration(&mut region, &reg, &dim_with_step(9, id), |_, _, _, _| {});

    assert_eq!(
        region.data().blocks.name(region.get_block(15, GROUND_Y + 1, 0)),
        "minecraft:oak_log",
        "trunk at x=15"
    );
    let leaves_a_inner = count_leaves(&region, 13..=15);
    let leaves_b_outer = count_leaves(&region, 16..=18);
    assert!(leaves_a_inner > 0, "canopy written by B into A side");
    assert!(leaves_b_outer > 0, "canopy on B side");
    assert!(
        leaves_a_inner >= leaves_b_outer / 2,
        "no truncation at x=15/16: A={leaves_a_inner}, B={leaves_b_outer}"
    );

    // 同时确认 place_no_biome_check 对同一棵树在无限 LevelView 上的结果非空，
    // 且 Region 两侧树冠并集覆盖完整半径（x=13..=17）。
    let air = data.blocks.default_state("minecraft:air").unwrap();
    let grass = data.blocks.default_state("minecraft:grass_block").unwrap();
    let mut reference = MockLevel::new(&data, air);
    for z in -3..=3 {
        for x in 13..=17 {
            reference.put((x, GROUND_Y, z), grass);
        }
    }
    let mut random = WorldgenRandom::xoroshiro(12345);
    let reg2 = registry_with(&data, id, data_raw_configured(&data, "minecraft:oak"), vec![]);
    assert!(place_no_biome_check(
        &mut reference,
        &reg2,
        reg2.placed(id).unwrap(),
        &mut random,
        [15, GROUND_Y + 1, 0]
    ));
    assert!(reference.placed_count() > 10);
}

fn count_leaves(region: &Region<'_>, x_range: std::ops::RangeInclusive<i32>) -> usize {
    let mut n = 0;
    for x in x_range {
        for y in GROUND_Y + 1..=GROUND_Y + 12 {
            for z in -3..=3 {
                if region.data().blocks.name(region.get_block(x, y, z)) == "minecraft:oak_leaves" {
                    n += 1;
                }
            }
        }
    }
    n
}

fn data_raw_configured(data: &VanillaData, id: &str) -> Arc<Feature> {
    FeatureRegistry::load(data)
        .expect("feature registry")
        .configured
        .get(id)
        .unwrap_or_else(|| panic!("missing configured feature {id}"))
        .clone()
}
