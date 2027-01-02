//! `disk` / `block_pile` / `spring_feature` 与 `BlockPredicate` 家族的原版对齐回归。
//!
//! 黄金向量来自原版 26.4.1 (`joined-26.4.1.jar`) 字节码与 Java 当场探针
//! （`DiskFeature` / `BlockPileFeature` / `SpringFeature` / `BlockPredicate` codec），
//! 包括真实 `disk_*.json` 配置解析与逐坐标落块 + RNG 消耗断言。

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
    pub mod features {
        pub use qexed_world::decoration::features::ParsedFeature;
        #[allow(dead_code)]
        #[path = "../../../src/decoration/features/pile_spring_disk.rs"]
        pub mod pile_spring_disk;
    }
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

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::Arc;

use qexed_world::chunk::nbt::{decode_chunk_blocks, generate_chunks_with_light};
use qexed_world::data::VanillaData;
use qexed_world::decoration::level_view::{HeightmapType, LevelView};
use qexed_world::decoration::predicates::{
    BlockPredicate, HolderSet, RuleTest, parse_state_json,
};
use qexed_world::decoration::providers::IntProvider;
use qexed_world::decoration::state_provider::BlockStateProvider;
use qexed_world::noise::random::{RandomSource, WorldgenRandom};
use qexed_world::World;

use crate::decoration::features::pile_spring_disk::{
    parse_disk, parse_spring, place_block_pile, place_disk, place_spring,
};

struct MockLevel<'a> {
    data: &'a VanillaData,
    blocks: BTreeMap<(i32, i32, i32), u32>,
    attempts: BTreeSet<(i32, i32, i32, String)>,
    default: u32,
    random: WorldgenRandom,
}

impl<'a> MockLevel<'a> {
    fn new(data: &'a VanillaData, default: u32) -> Self {
        Self {
            data,
            blocks: BTreeMap::new(),
            attempts: BTreeSet::new(),
            default,
            random: WorldgenRandom::new(RandomSource::legacy(42)),
        }
    }

    fn put(&mut self, x: i32, y: i32, z: i32, name: &str) {
        let state = self
            .data
            .blocks
            .state_from_string(name)
            .unwrap_or_else(|| panic!("unknown block state `{name}`"));
        self.blocks.insert((x, y, z), state);
    }

    fn changed(&self) -> BTreeSet<(i32, i32, i32, String)> {
        self.attempts.clone()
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
        self.attempts
            .insert((x, y, z, self.data.blocks.name(state).to_string()));
        true
    }
    fn biome_at(&self, _x: i32, _y: i32, _z: i32) -> String {
        "minecraft:plains".to_string()
    }
    fn get_height(&self, _htype: HeightmapType, _x: i32, _z: i32) -> i32 {
        80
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

fn probe_disk_gravel_axis() -> Vec<(i32, i32)> {
    // Java DiskFeature probe: seed=42, target=[dirt,grass_block], provider=gravel,
    // radius=uniform(2..5), half_height=2, origin=(0,63,0), y=62 & 63.
    let z_by_x: &[(i32, &[i32])] = &[
        (-4, &[0]),
        (-3, &[-2, -1, 0, 1, 2]),
        (-2, &[-3, -2, -1, 0, 1, 2, 3]),
        (-1, &[-3, -2, -1, 0, 1, 2, 3]),
        (0, &[-4, -3, -2, -1, 0, 1, 2, 3, 4]),
        (1, &[-3, -2, -1, 0, 1, 2, 3]),
        (2, &[-3, -2, -1, 0, 1, 2, 3]),
        (3, &[-2, -1, 0, 1, 2]),
        (4, &[0]),
    ];
    let mut out = Vec::new();
    for &(x, zs) in z_by_x {
        for &z in zs {
            out.push((x, z));
        }
    }
    assert_eq!(out.len(), 49);
    out
}

fn probe_disk_gravel_cells() -> BTreeSet<(i32, i32, i32, String)> {
    probe_disk_gravel_axis()
        .into_iter()
        .flat_map(|(x, z)| {
            [
                (x, 62, z, "minecraft:gravel".to_string()),
                (x, 63, z, "minecraft:gravel".to_string()),
            ]
        })
        .collect()
}

#[test]
fn real_disk_configs_parse_all_fields() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    for (id, half_height, radius_min, radius_max) in [
        ("minecraft:disk_clay", 1, 2, 3),
        ("minecraft:disk_grass", 2, 2, 6),
        ("minecraft:disk_gravel", 2, 2, 5),
        ("minecraft:disk_sand", 2, 2, 6),
    ] {
        let raw = data.require_raw("feature", id).expect("disk feature json");
        let parsed = parse_disk(&data, raw).expect("parse disk config");
        let crate::decoration::features::ParsedFeature::Disk {
            half_height: hh,
            radius,
            ..
        } = parsed
        else {
            panic!("expected ParsedFeature::Disk for {id}");
        };
        assert_eq!(hh, half_height, "{id} half_height");
        assert_eq!(radius.min_inclusive(), radius_min, "{id} radius min");
        assert_eq!(radius.max_inclusive(), radius_max, "{id} radius max");
    }
    let raw = data
        .require_raw("feature", "minecraft:disk_gravel")
        .expect("disk_gravel json");
    let crate::decoration::features::ParsedFeature::Disk { target, provider, .. } =
        parse_disk(&data, raw).expect("parse disk_gravel")
    else {
        unreachable!()
    };
    assert!(matches!(provider, BlockStateProvider::Simple(s) if data.blocks.name(s) == "minecraft:gravel"));
    assert!(!target.test(&MockLevel::new(&data, 0), 0, 0, 0));
    let mut lvl = MockLevel::new(&data, 0);
    lvl.put(0, 0, 0, "minecraft:dirt");
    assert!(target.test(&lvl, 0, 0, 0));
    lvl.put(0, 0, 0, "minecraft:grass_block");
    assert!(target.test(&lvl, 0, 0, 0));
    lvl.put(0, 0, 0, "minecraft:deepslate");
    assert!(!target.test(&lvl, 0, 0, 0));

    for id in [
        "minecraft:disk_clay",
        "minecraft:disk_gravel",
        "minecraft:disk_sand",
    ] {
        let placed = data.require_raw("placed_feature", id).expect("placed disk json");
        let mods = placed
            .get("placement")
            .and_then(serde_json::Value::as_array)
            .expect("placement modifiers");
        let filter = mods
            .iter()
            .find(|m| m.get("type").and_then(serde_json::Value::as_str)
                == Some("minecraft:block_predicate_filter"))
            .and_then(|m| m.get("predicate"))
            .expect("disk placed_feature block_predicate_filter");
        assert_eq!(
            filter.get("type").and_then(serde_json::Value::as_str),
            Some("minecraft:matching_fluids"),
            "{id} filter type"
        );
        assert_eq!(
            filter.get("state").and_then(|s| s.get("source")).and_then(serde_json::Value::as_str),
            Some("true"),
            "{id} source predicate"
        );
    }
    let disk_grass_placed = data
        .require_raw("placed_feature", "minecraft:disk_grass")
        .expect("placed disk_grass");
    let mud_filter = disk_grass_placed
        .get("placement")
        .and_then(serde_json::Value::as_array)
        .expect("disk_grass placement")
        .iter()
        .find(|m| m.get("type").and_then(serde_json::Value::as_str)
            == Some("minecraft:block_predicate_filter"))
        .and_then(|m| m.get("predicate"))
        .expect("disk_grass filter");
    assert_eq!(
        mud_filter.get("type").and_then(serde_json::Value::as_str),
        Some("minecraft:matching_blocks")
    );
    assert_eq!(
        mud_filter.get("blocks").and_then(serde_json::Value::as_str),
        Some("minecraft:mud")
    );
}

#[test]
fn java_probe_disk_gravel_matches_coords_and_rng() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let mut lvl = MockLevel::new(&data, data.blocks.state_from_string("minecraft:air").unwrap());
    for x in -8..=8 {
        for z in -8..=8 {
            for y in 58..=66 {
                lvl.put(x, y, z, "minecraft:stone");
            }
            lvl.put(x, 62, z, "minecraft:dirt");
            lvl.put(x, 63, z, "minecraft:grass_block");
        }
    }
    let provider = BlockStateProvider::Simple(
        data.blocks.state_from_string("minecraft:gravel").unwrap(),
    );
    let target = BlockPredicate::MatchingBlocks {
        offset: [0, 0, 0],
        blocks: HolderSet::Values(vec![
            "minecraft:dirt".into(),
            "minecraft:grass_block".into(),
        ]),
    };
    let radius = IntProvider::from_json(&serde_json::json!({
        "type": "minecraft:uniform", "min_inclusive": 2, "max_inclusive": 5
    }))
    .expect("radius");
    let mut random = WorldgenRandom::new(RandomSource::legacy(42));
    assert!(place_disk(
        &provider,
        &target,
        &radius,
        2,
        &mut lvl,
        &mut random,
        0,
        63,
        0
    ));
    assert_eq!(lvl.changed(), probe_disk_gravel_cells());
    assert_eq!(random.next_int_bound(1_000_000), 392_763, "RNG parity");
}

#[test]
fn java_probe_block_pile_matches_coords_and_rng() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let mut lvl = MockLevel::new(&data, data.blocks.state_from_string("minecraft:air").unwrap());
    for x in -8..=8 {
        for z in -8..=8 {
            lvl.put(x, 62, z, "minecraft:stone");
        }
    }
    let provider = BlockStateProvider::Simple(
        data.blocks.state_from_string("minecraft:gravel").unwrap(),
    );
    let mut random = WorldgenRandom::new(RandomSource::legacy(42));
    assert!(place_block_pile(&provider, &mut lvl, &mut random, 0, 63, 0));
    let golden: BTreeSet<(i32, i32, i32, String)> = [
        (-1, 63, -1), (-1, 63, -2), (-1, 63, 0), (-1, 63, 1), (-1, 63, 2),
        (-1, 64, -1), (-1, 64, -2), (-1, 64, 0),
        (-2, 63, -1),
        (0, 63, -2), (0, 63, 0), (0, 63, 1), (0, 63, 2), (0, 64, 0), (0, 64, 2),
        (1, 63, -1), (1, 63, 2), (1, 64, -1),
        (2, 63, 0),
    ]
    .into_iter()
    .map(|(x, y, z)| (x, y, z, "minecraft:gravel".to_string()))
    .collect();
    assert_eq!(lvl.changed(), golden);
    assert_eq!(random.next_int_bound(1_000_000), 195_866, "RNG parity");
}

#[test]
fn java_probe_matching_fluids_and_blocks_rules() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let fluid_source = BlockPredicate::from_json(
        &data,
        &serde_json::json!({
            "type": "minecraft:matching_fluids",
            "fluids": "minecraft:water",
            "state": {"source": "true"}
        }),
    )
    .expect("parse matching_fluids source");
    let fluid_level_1 = BlockPredicate::from_json(
        &data,
        &serde_json::json!({
            "type": "minecraft:matching_fluids",
            "fluids": "minecraft:water",
            "state": {"level": "1"}
        }),
    )
    .expect("parse matching_fluids level=1");
    let matching_blocks = BlockPredicate::from_json(
        &data,
        &serde_json::json!({
            "type": "minecraft:matching_blocks",
            "blocks": ["minecraft:dirt", "minecraft:grass_block"]
        }),
    )
    .expect("parse matching_blocks");

    let states = [
        "minecraft:water[level=0]",
        "minecraft:water[level=1]",
        "minecraft:water[level=3]",
        "minecraft:water[level=7]",
        "minecraft:dirt",
        "minecraft:grass_block",
        "minecraft:stone",
        "minecraft:deepslate",
        "minecraft:air",
        "minecraft:gravel",
        "minecraft:oak_stairs[facing=north,half=bottom,shape=straight,waterlogged=true]",
        "minecraft:oak_stairs[facing=north,half=bottom,shape=straight,waterlogged=false]",
    ];
    let test = |pred: &BlockPredicate| -> Vec<usize> {
        states
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                let mut lvl = MockLevel::new(&data, 0);
                lvl.put(0, 0, 0, s);
                pred.test(&lvl, 0, 0, 0)
            })
            .map(|(i, _)| i)
            .collect()
    };
    // Java probe: source=true=[0,10], level="1"=[3], matching_blocks=[4,5], tag=[6,7]
    assert_eq!(test(&fluid_source), vec![0, 10]);
    assert_eq!(test(&fluid_level_1), vec![3]);
    assert_eq!(test(&matching_blocks), vec![4, 5]);

    let fluid_level_range = BlockPredicate::from_json(
        &data,
        &serde_json::json!({
            "type": "minecraft:matching_fluids",
            "fluids": "minecraft:water",
            "state": {"level": {"min": "2", "max": "6"}}
        }),
    )
    .expect("parse matching_fluids ranged level");
    assert_eq!(test(&fluid_level_range), vec![2]);

    let tag_pred = BlockPredicate::from_json(
        &data,
        &serde_json::json!({
            "type": "minecraft:matching_block_tag",
            "tag": "minecraft:base_stone_overworld"
        }),
    )
    .expect("parse matching_block_tag");
    assert_eq!(test(&tag_pred), vec![6, 7]);

    let rule = RuleTest::from_json(
        &data,
        &serde_json::json!({
            "predicate_type": "minecraft:tag_match",
            "tag": "minecraft:base_stone_overworld"
        }),
    )
    .expect("parse tag_match");
    let mut r = WorldgenRandom::new(RandomSource::legacy(42));
    for (i, s) in states.iter().enumerate() {
        let state = parse_state_json(&data, &serde_json::Value::String((*s).into())).unwrap();
        assert_eq!(rule.test(&data, state, 0, 0, 0, &mut r), i == 6 || i == 7, "{s}");
    }
}

#[test]
fn java_probe_disk_grass_rule_based_matches_coords_and_rng() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let raw = data
        .require_raw("feature", "minecraft:disk_grass")
        .expect("disk_grass json");
    let crate::decoration::features::ParsedFeature::Disk {
        provider, target, radius, half_height,
    } = parse_disk(&data, raw).expect("parse disk_grass")
    else {
        unreachable!()
    };
    let mut lvl = MockLevel::new(&data, data.blocks.state_from_string("minecraft:air").unwrap());
    for x in -8..=8 {
        for z in -8..=8 {
            for y in 58..=66 {
                lvl.put(x, y, z, "minecraft:stone");
            }
            lvl.put(x, 62, z, "minecraft:dirt");
            lvl.put(x, 63, z, "minecraft:mud");
        }
    }
    let mut random = WorldgenRandom::new(RandomSource::legacy(42));
    assert!(place_disk(
        &provider, &target, &radius, half_height,
        &mut lvl, &mut random, 0, 63, 0
    ));
    let golden: BTreeSet<(i32, i32, i32, String)> = [
        (-1, 62, -1), (-1, 62, 0), (-1, 62, 1),
        (-1, 63, -1), (-1, 63, 0), (-1, 63, 1),
        (-2, 62, 0), (-2, 63, 0),
        (0, 62, -1), (0, 62, -2), (0, 62, 0), (0, 62, 1), (0, 62, 2),
        (0, 63, -1), (0, 63, -2), (0, 63, 0), (0, 63, 1), (0, 63, 2),
        (1, 62, -1), (1, 62, 0), (1, 62, 1),
        (1, 63, -1), (1, 63, 0), (1, 63, 1),
        (2, 62, 0), (2, 63, 0),
    ]
    .into_iter()
    .map(|(x, y, z)| (x, y, z, "minecraft:dirt".to_string()))
    .collect();
    assert_eq!(lvl.changed(), golden);
    assert_eq!(random.next_int_bound(1_000_000), 392_763, "RNG parity");
}

#[test]
fn java_probe_spring_water_requires_surrounded_by_stone() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let raw = data
        .require_raw("feature", "minecraft:spring_water")
        .expect("spring_water json");
    let crate::decoration::features::ParsedFeature::Spring {
        state,
        requires_block_below,
        rock_count,
        hole_count,
        valid_blocks,
    } = parse_spring(&data, raw).expect("parse spring_water")
    else {
        unreachable!()
    };
    let mut lvl = MockLevel::new(&data, data.blocks.state_from_string("minecraft:air").unwrap());
    for x in -3..=3 {
        for z in -3..=3 {
            for y in 58..=68 {
                lvl.put(x, y, z, "minecraft:stone");
            }
        }
    }
    lvl.put(0, 63, 0, "minecraft:air");
    lvl.put(-1, 63, 0, "minecraft:air");
    let mut random = WorldgenRandom::new(RandomSource::legacy(42));
    assert!(place_spring(
        state,
        requires_block_below,
        rock_count,
        hole_count,
        &valid_blocks,
        &mut lvl,
        0,
        63,
        0
    ));
    assert_eq!(
        lvl.get_block(0, 63, 0),
        data.blocks.state_from_string("minecraft:water[level=0]").unwrap()
    );
    assert_eq!(random.next_int_bound(1_000_000), 431_130, "RNG parity");
}

fn report(text: &str) {
    let mut err = std::io::stderr();
    let _ = err.write_all(format!("[disk_predicate_parity] {text}\n").as_bytes());
}

fn vanilla_nbt_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("qexed-disk-parity-{name}.nbt"))
}

/// 诊断：用修正后的 Java oracle NBT 量化当前 Rust 生成的区块差异。
/// 仅在显式提供 `QEXED_DISK_DIAG_ORACLE` 时运行，不作为常规单测门禁。
#[test]
#[ignore = "requires pre-generated VanillaChunkDump.java NBT + QEXED_DISK_DIAG_ORACLE"]
fn diagnose_oracle_mismatches() {
    let oracle = match std::env::var_os("QEXED_DISK_DIAG_ORACLE") {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => return,
    };
    let seed: i64 = std::env::var("QEXED_DISK_DIAG_SEED")
        .unwrap_or_else(|_| "42".into())
        .parse()
        .expect("seed");
    let cx: i32 = std::env::var("QEXED_DISK_DIAG_CX")
        .unwrap_or_else(|_| "0".into())
        .parse()
        .expect("cx");
    let cz: i32 = std::env::var("QEXED_DISK_DIAG_CZ")
        .unwrap_or_else(|_| "0".into())
        .parse()
        .expect("cz");

    let data = Arc::new(VanillaData::bundled().expect("bundled vanilla data"));
    let parsed = Arc::new(qexed_world::density::ParsedDensityFunctions::load(&data).expect("parsed density functions"));
    let mut world = World::new(&data, &parsed, seed, "normal", "overworld").expect("World::new");
    let mut chunks = generate_chunks_with_light(&mut world, &[(cx, cz)]).expect("generate_chunks");
    let (chunk, light) = chunks.remove(0);
    let ours = qexed_world::chunk::nbt::chunk_to_nbt_with_light(&data, &chunk, &light);
    let ours_bytes = qexed_nbt::to_vec_canonical("", &ours).expect("encode ours");
    let ours_tag = qexed_nbt::named::from_slice(&ours_bytes).expect("decode ours").1;
    let vanilla_bytes = std::fs::read(&oracle).expect("read vanilla NBT");
    let vanilla_tag = qexed_nbt::named::from_slice(&vanilla_bytes).expect("decode vanilla").1;

    let blocks_o = decode_chunk_blocks(&data, &ours_tag, chunk.min_y, chunk.height).expect("ours blocks");
    let blocks_v = decode_chunk_blocks(&data, &vanilla_tag, chunk.min_y, chunk.height).expect("vanilla blocks");
    let mut mismatches = 0usize;
    let mut migration: BTreeMap<String, usize> = BTreeMap::new();
    let mut q_gravel = 0usize;
    let mut v_gravel = 0usize;
    for (&o, &v) in blocks_o.iter().zip(blocks_v.iter()) {
        let name_o = data.blocks.name(o);
        let name_v = data.blocks.name(v);
        if name_o == "minecraft:gravel" { q_gravel += 1; }
        if name_v == "minecraft:gravel" { v_gravel += 1; }
        if o == v { continue; }
        mismatches += 1;
        *migration.entry(format!("{name_o} -> {name_v}")).or_insert(0) += 1;
    }
    let mut lines = vec![format!(
        "seed={seed} chunk=({cx},{cz}) total_block_mismatches={mismatches} q_gravel={q_gravel} v_gravel={v_gravel}"
    )];
    let mut sorted: Vec<_> = migration.iter().collect();
    sorted.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
    for (k, v) in sorted.into_iter().take(20) {
        lines.push(format!("  {k}: {v}"));
    }
    let path = vanilla_nbt_path("diagnostic.txt.nbt");
    std::fs::write(&path, lines.join("\n")).expect("write diagnostic");
    report(&format!("wrote {}", path.display()));
}
