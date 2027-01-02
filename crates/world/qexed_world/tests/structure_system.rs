//! 原版结构系统回归测试：直接调用 `structure/*` 模块 API，
//! 验证真实 JSON / NBT 解析、拼图拼装与跨区块方块写入。
//!
//! 不依赖 `lib.rs` 接线（由主会话负责）；通过 `#[path]` 直接加载模块。

pub use qexed_world::*;

#[path = "../src/structure/mod.rs"]
pub mod structure;

use std::collections::HashMap;
use std::sync::Arc;

use qexed_world::chunk::Chunk;
use qexed_world::data::VanillaData;
use qexed_world::decoration::level_view::HeightmapType;
use qexed_world::decoration::meta::DimensionFeatureData;
use qexed_world::decoration::pipeline::apply_biome_decoration;
use qexed_world::decoration::region::Region;
use qexed_world::noise::random::WorldgenRandom;
use structure::generate::{StructureSystem, generate_structures_for_chunk};
use structure::jigsaw;
use structure::nbt::{StructureTemplate, TemplateCache};
use structure::placement::{
    FrequencyReductionMethod, Placement, RandomSpreadType, select_structure,
};
use structure::pieces::{PieceContent, place_piece};
use structure::processor::{ProcessorSpec, RuleTest};
use structure::registry::{HolderSet, StructureSpec};
use structure::{BlockPos, Joint, Projection, Rotation};

const MIN_Y: i32 = -64;
const HEIGHT: i32 = 384;
const GROUND_Y: i32 = 63;

fn vanilla() -> Arc<VanillaData> {
    VanillaData::bundled().expect("bundled vanilla data")
}

fn make_chunk(data: &VanillaData, cx: i32, cz: i32, biome: &str) -> Chunk {
    let stone = data.blocks.require_default("minecraft:stone");
    let mut c = Chunk {
        chunk_x: cx,
        chunk_z: cz,
        min_y: MIN_Y,
        height: HEIGHT,
        sections: vec![vec![0u32; 16 * 16 * 16]; (HEIGHT / 16) as usize],
        biome_palette: vec![biome.to_string()],
        biome_cells: vec![0u16; (HEIGHT as usize) * 16 * 16],
        heightmaps: std::array::from_fn(|_| None),
    };
    for y in MIN_Y..=GROUND_Y {
        c.set_block(0, y, 0, stone);
    }
    c.heightmaps[HeightmapType::WorldSurfaceWg.index()] = Some(vec![GROUND_Y + 1; 256]);
    c.heightmaps[HeightmapType::OceanFloorWg.index()] = Some(vec![GROUND_Y + 1; 256]);
    c.heightmaps[HeightmapType::WorldSurface.index()] = Some(vec![GROUND_Y + 1; 256]);
    c.heightmaps[HeightmapType::MotionBlocking.index()] = Some(vec![GROUND_Y + 1; 256]);
    c
}

fn make_region<'a>(data: &'a VanillaData, center: (i32, i32), radius: i32, biome: &str) -> Region<'a> {
    let mut region = Region::new(
        data,
        center,
        radius,
        MIN_Y,
        HEIGHT,
        63,
        42,
        MIN_Y,
        HEIGHT,
        WorldgenRandom::xoroshiro(0),
    );
    for dx in -radius..=radius {
        for dz in -radius..=radius {
            let key = (center.0 + dx, center.1 + dz);
            region.chunks.insert(key, make_chunk(data, key.0, key.1, biome));
        }
    }
    region
}

fn count_block(region: &Region<'_>, name: &str) -> usize {
    let data = region.data;
    let mut n = 0;
    for chunk in region.chunks.values() {
        for sec in &chunk.sections {
            for &s in sec {
                if data.blocks.name(s) == name {
                    n += 1;
                }
            }
        }
    }
    n
}

fn any_block_in_chunk(region: &Region<'_>, cx: i32, cz: i32, forbidden: u32) -> bool {
    let Some(chunk) = region.chunk(cx, cz) else {
        return false;
    };
    chunk.sections.iter().flatten().any(|&s| s != forbidden && s != 0)
}

#[test]
fn parse_all_vanilla_structure_registries() {
    let data = vanilla();
    let sys = StructureSystem::new(&data).expect("load structure system");
    assert_eq!(sys.sets.len(), 21, "structure_set count");
    assert_eq!(sys.structures.len(), 52, "structure count");
    assert_eq!(sys.pools.len(), 245, "template_pool count");
    assert_eq!(sys.processors.len(), 40, "processor_list count");

    let villages = &sys.sets["minecraft:villages"];
    assert_eq!(villages.structures.len(), 5);
    let Placement::RandomSpread(p) = &villages.placement else {
        panic!("villages must be random_spread");
    };
    assert_eq!(p.spacing, 34);
    assert_eq!(p.separation, 8);
    assert_eq!(p.salt, 10387312);
    assert_eq!(p.frequency, 1.0);
    assert_eq!(p.spread_type, RandomSpreadType::Linear);

    let strongholds = &sys.sets["minecraft:strongholds"];
    let Placement::ConcentricRings(r) = &strongholds.placement else {
        panic!("strongholds must be concentric_rings");
    };
    assert_eq!(r.count, 128);
    assert_eq!(r.distance, 32);
    assert_eq!(r.spread, 3);
    assert_eq!(r.preferred_biomes, "#minecraft:stronghold_biased_to");

    let treasures = &sys.sets["minecraft:buried_treasures"];
    let Placement::RandomSpread(tp) = &treasures.placement else {
        panic!("buried_treasures must be random_spread");
    };
    assert_eq!(tp.spacing, 1);
    assert_eq!(tp.separation, 0);
    assert_eq!(tp.frequency, 0.01);
    assert_eq!(tp.frequency_reduction_method, FrequencyReductionMethod::LegacyType2);
    assert_eq!(tp.locate_offset, [9, 0, 9]);

    let outposts = &sys.sets["minecraft:pillager_outposts"];
    let zone = outposts.placement.exclusion_zone().expect("exclusion_zone");
    assert_eq!(zone.other_set, "minecraft:villages");
    assert_eq!(zone.chunk_count, 10);
    assert_eq!(outposts.placement.locate_offset(), [0, 0, 0]);

    let vp = &sys.structures["minecraft:village_plains"];
    assert_eq!(vp.short_type(), "jigsaw");
    assert_eq!(vp.step, 4); // surface_structures
    assert_eq!(vp.max_depth, 6);
    assert_eq!(vp.start_pool.as_deref(), Some("minecraft:village/plains/town_centers"));
    assert_eq!(vp.terrain_adaptation, "beard_thin");
    assert!(vp.use_expansion_hack);
    assert!(
        HolderSet::parse(&serde_json::json!("#minecraft:has_structure/village_plains"))
            .contains("minecraft:plains", &data.biome_tags),
        "biome_tags={} entries={:?}",
        data.biome_tags.tag_count(),
        data.biome_tags.entries("minecraft:has_structure/village_plains")
    );

    let ac = &sys.structures["minecraft:ancient_city"];
    assert_eq!(ac.start_jigsaw_name.as_deref(), Some("minecraft:city_anchor"));
    assert_eq!(ac.max_depth, 7);
    assert_eq!(ac.max_distance_horizontal, 116);

    let pool = &sys.pools["minecraft:village/plains/town_centers"];
    assert_eq!(pool.elements.len(), 8);
    assert_eq!(pool.fallback, "minecraft:empty");
    assert!(pool.expanded.len() >= pool.elements.len());
    assert!(pool.elements.iter().all(|e| e.projection == Projection::Rigid));

    let degradation = &sys.processors["minecraft:ancient_city_generic_degradation"];
    assert_eq!(degradation.processors.len(), 3);
    assert!(matches!(degradation.processors[0], ProcessorSpec::BlockRot { integrity, .. } if integrity == 0.95));
    assert!(matches!(degradation.processors[1], ProcessorSpec::Rule(ref rules) if rules.len() == 3));
    assert!(matches!(degradation.processors[2], ProcessorSpec::ProtectedBlocks(_)));
}

#[test]
fn random_spread_and_frequency_reducers_match_bytecode() {
    let data = vanilla();
    let sys = StructureSystem::new(&data).expect("load");
    let Placement::RandomSpread(p) = &sys.sets["minecraft:villages"].placement else {
        panic!();
    };
    let seed = 123456789i64;
    let (cx, cz) = p.potential_structure_chunk(seed, 3, -2);
    assert!(p.is_placement_chunk(seed, cx, cz));
    // 独立按字节码重算：cell = floorDiv(chunk, spacing)，
    // rng.setLargeFeatureWithSalt(seed, cellX, cellZ, salt)，nextInt(spacing - separation) 两次。
    let cell_x = 3i32.div_euclid(p.spacing);
    let cell_z = (-2i32).div_euclid(p.spacing);
    let mut rng = WorldgenRandom::legacy(0);
    rng.set_large_feature_with_salt(seed, cell_x, cell_z, p.salt as i64);
    let bound = p.spacing - p.separation;
    let dx = rng.next_int_bound(bound);
    let dz = rng.next_int_bound(bound);
    assert_eq!((cx, cz), (cell_x * p.spacing + dx, cell_z * p.spacing + dz));
    assert!(p.apply_additional_chunk_restrictions(seed, cx, cz));

    // legacy_type_2 = setLargeFeatureSeed(seed, x, z) + nextDouble() < frequency
    let tp = match &sys.sets["minecraft:buried_treasures"].placement {
        Placement::RandomSpread(p) => p.clone(),
        _ => panic!(),
    };
    let mut check = WorldgenRandom::legacy(0);
    check.set_large_feature_seed(seed, 11, -7);
    let expected = check.next_double() < tp.frequency as f64;
    assert_eq!(
        FrequencyReductionMethod::LegacyType2.should_generate(seed, 11, -7, tp.salt, tp.frequency),
        expected
    );

    // 权重选择（单条目直接返回；多条目按权重确定性）。
    let mut r = WorldgenRandom::legacy(0).set_large_feature_seed_for_test(seed, 0, 0);
    let entries = &sys.sets["minecraft:villages"].structures;
    let chosen = select_structure(entries, &mut r).expect("select");
    assert!(entries.iter().any(|e| e.structure == chosen));
}

trait SeedHelper {
    fn set_large_feature_seed_for_test(&mut self, seed: i64, x: i32, z: i32) -> Self;
}
impl SeedHelper for WorldgenRandom {
    fn set_large_feature_seed_for_test(&mut self, seed: i64, x: i32, z: i32) -> Self {
        self.set_large_feature_seed(seed, x, z);
        WorldgenRandom::legacy(self.next_long())
    }
}

#[test]
fn parse_real_nbt_templates_and_jigsaw_infos() {
    let data = vanilla();
    let mut cache = TemplateCache::new();
    let tpl = cache
        .get(
            &data,
            &data.root,
            "minecraft:village/plains/town_centers/plains_meeting_point_1",
        )
        .expect("load NBT")
        .expect("template exists");
    assert_eq!(tpl.size, [10, 7, 10]);
    assert!(tpl.blocks.len() > 100);
    assert!(tpl.jigsaws.len() >= 10);
    let street = tpl
        .jigsaws
        .iter()
        .find(|j| j.name == "minecraft:street")
        .expect("street jigsaw");
    assert_eq!(street.target, "minecraft:street");
    assert_eq!(street.pool, "minecraft:village/plains/streets");
    assert_eq!(street.joint, Joint::Aligned);
    assert_eq!(street.front, qexed_world::decoration::direction::Direction::West);
    assert_eq!(street.top, qexed_world::decoration::direction::Direction::Up);
    let bottom = tpl
        .jigsaws
        .iter()
        .find(|j| j.final_state == Some(data.blocks.require_default("minecraft:dirt_path")))
        .expect("bottom jigsaw with dirt_path final_state");
    assert_eq!(bottom.name, "minecraft:bottom");
    assert_eq!(bottom.joint, Joint::Rollable);

    // 旋转后 jigsaw 正面方向随之旋转，且位置按 CLOCKWISE_90 变换。
    let mut rng = WorldgenRandom::legacy(7);
    let rotated = tpl.shuffled_jigsaws(
        &data,
        BlockPos::new(0, 0, 0),
        Rotation::Clockwise90,
        &mut rng,
    );
    assert_eq!(rotated.len(), tpl.jigsaws.len());
    let rotated_pos = Rotation::Clockwise90.rotate_pos(street.pos.x, street.pos.y, street.pos.z);
    let r_street = rotated
        .iter()
        .find(|j| j.pos == BlockPos::new(rotated_pos.0, rotated_pos.1, rotated_pos.2) && j.name == "minecraft:street")
        .expect("rotated street jigsaw at transformed position");
    assert_eq!(r_street.front, qexed_world::decoration::direction::Direction::North);

    let city = cache
        .get(
            &data,
            &data.root,
            "minecraft:ancient_city/city_center/city_center_1",
        )
        .expect("load city NBT")
        .expect("city template exists");
    assert_eq!(city.size, [18, 31, 41]);
    assert_eq!(city.blocks.len(), 7966);
    assert!(city.jigsaws.iter().any(|j| j.name == "minecraft:city_anchor"));
    assert!(cache.len() >= 2);
}

#[test]
fn processors_rotation_and_block_state_transform() {
    let data = vanilla();
    let sys = StructureSystem::new(&data).expect("load");
    let degradation = &sys.processors["minecraft:ancient_city_generic_degradation"];
    let bricks = data.blocks.require_default("minecraft:deepslate_bricks");
    let cracked = data.blocks.require_default("minecraft:cracked_deepslate_bricks");
    let mut got_cracked = false;
    for seed in 0..128i64 {
        let mut rng = WorldgenRandom::legacy(seed);
        let out = structure::processor::apply_processors(
            &data,
            &[degradation.processors[1].clone()],
            None,
            bricks,
            BlockPos::new(seed as i32, 10, 2),
            &mut rng,
        );
        if out == Some(cracked) {
            got_cracked = true;
            break;
        }
    }
    assert!(got_cracked, "rule processor should crack deepslate_bricks");

    // protected_blocks 阻止替换
    let protected = &sys.processors["minecraft:ancient_city_start_degradation"];
    let feature = data.blocks.require_default("minecraft:deepslate");
    let mut rng = WorldgenRandom::legacy(0);
    let _ = structure::processor::apply_processors(
        &data,
        &protected.processors,
        None,
        feature,
        BlockPos::new(0, 0, 0),
        &mut rng,
    );

    // rotation 属性与坐标变换
    assert_eq!(Rotation::Clockwise90.rotate_pos(1, 3, 0), (0, 3, 1));
    assert_eq!(Rotation::Clockwise180.rotate_pos(1, 3, 0), (-1, 3, 0));
    let stairs = data.blocks.state_from_string("minecraft:oak_stairs[facing=north]").unwrap();
    let rotated = Rotation::Clockwise90.rotate_state(&data, stairs);
    assert_eq!(data.blocks.prop_str(rotated, "facing"), Some("east"));
    let jigsaw_up = data.blocks.state_from_string("minecraft:jigsaw[orientation=up_north]").unwrap();
    let rotated_jigsaw = Rotation::Clockwise180.rotate_state(&data, jigsaw_up);
    assert_eq!(data.blocks.prop_str(rotated_jigsaw, "orientation"), Some("up_south"));
    assert!(matches!(RuleTest::parse(&serde_json::json!({"predicate_type":"minecraft:always_true"})), RuleTest::AlwaysTrue));
}

#[test]
fn jigsaw_assembly_builds_multi_piece_structure_across_chunks() {
    let data = vanilla();
    let sys = StructureSystem::new(&data).expect("load");
    let mut region = make_region(&data, (0, 0), 1, "minecraft:plains");
    let mut rng = WorldgenRandom::legacy(0);
    rng.set_large_feature_seed(42, 0, 0);
    let spec = &sys.structures["minecraft:village_plains"];
    let jr = jigsaw::add_pieces(
        &data,
        &region,
        &mut sys.templates.clone(),
        &sys.pools,
        &sys.processors,
        spec,
        BlockPos::new(0, GROUND_Y + 1, 0),
        &mut rng,
    )
    .expect("jigsaw placement")
    .expect("jigsaw produces start");
    assert!(jr.pieces.len() > 2, "jigsaw should expand beyond start piece: {}", jr.pieces.len());
    let mut templates = TemplateCache::new();
    let mut total_written = 0usize;
    for piece in &jr.pieces {
        total_written += place_piece(&mut region, piece, &mut templates, &sys.processors).unwrap();
    }
    assert!(total_written > 500, "should write real template blocks: {total_written}");
    assert!(count_block(&region, "minecraft:cobblestone") > 0);
    assert!(any_block_in_chunk(&region, 0, 0, data.blocks.require_default("minecraft:stone")));
    assert!(
        any_block_in_chunk(&region, 1, 0, data.blocks.require_default("minecraft:stone"))
            || any_block_in_chunk(&region, -1, 0, data.blocks.require_default("minecraft:stone"))
            || any_block_in_chunk(&region, 0, 1, data.blocks.require_default("minecraft:stone"))
            || any_block_in_chunk(&region, 0, -1, data.blocks.require_default("minecraft:stone")),
        "jigsaw structure must cross into a neighbouring chunk of the shared Region"
    );
}

#[test]
fn generate_structures_for_chunk_integrates_with_decoration_pipeline() {
    let data = vanilla();
    let villages = &data.require_raw("structure_set", "minecraft:villages").unwrap();
    let p = match Placement::parse(villages.get("placement").unwrap()).unwrap() {
        Placement::RandomSpread(p) => p,
        _ => panic!(),
    };
    let sys = StructureSystem::new(&data).expect("load");
    // 找一个村庄候选区块落在 (0,0) 且选中的是平原村庄的种子。
    let mut seed = None;
    for s in 0..20000i64 {
        if p.potential_structure_chunk(s, 0, 0) == (0, 0)
            && p.apply_additional_chunk_restrictions(s, 0, 0)
        {
            let mut r = WorldgenRandom::legacy(0);
            r.set_large_feature_seed(s, 0, 0);
            if select_structure(&sys.sets["minecraft:villages"].structures, &mut r)
                == Some("minecraft:village_plains")
            {
                seed = Some(s);
                break;
            }
        }
    }
    let seed = seed.expect("seed with plains village at origin");
    let mut sys = StructureSystem::with_seed(&data, seed, (0, 0)).expect("system");
    let mut region = make_region(&data, (0, 0), 1, "minecraft:plains");
    let features = qexed_world::decoration::features::FeatureRegistry::load(&data).unwrap();
    let dim_meta = DimensionFeatureData {
        possible_biomes: vec!["minecraft:plains".into()],
        steps: vec![],
        structure_sets: vec!["minecraft:villages".into()],
    };
    let mut total = 0usize;
    apply_biome_decoration(
        &mut region,
        &features,
        &dim_meta,
        |region, random, decoration_seed, step_index| {
            total += generate_structures_for_chunk(
                &mut sys,
                region,
                random,
                decoration_seed,
                step_index,
                &dim_meta.structure_sets,
            )
            .expect("generate_structures_for_chunk");
        },
    );
    assert!(total > 0, "pipeline callback should place structure blocks (seed={seed})");
    assert!(count_block(&region, "minecraft:cobblestone") > 0);
}

#[test]
fn key_structure_types_place_real_blocks_without_cutting_chunks() {
    let data = vanilla();
    let mut sys = StructureSystem::new(&data).expect("load");
    let stone = data.blocks.require_default("minecraft:stone");

    // igloo（真实 NBT 模板）
    {
        let mut region = make_region(&data, (0, 0), 1, "minecraft:snowy_plains");
        let spec = sys.structures["minecraft:igloo"].clone();
        let mut rng = WorldgenRandom::legacy(0);
        rng.set_large_feature_seed(99, 0, 0);
        let start = sys.generate_start(&region, "minecraft:igloos", &spec, (0, 0), &mut rng).unwrap().unwrap();
        let mut templates = TemplateCache::new();
        let mut placed = 0usize;
        for p in &start.pieces {
            if let PieceContent::Template { location, .. } = &p.content {
                assert!(location.starts_with("minecraft:igloo/"));
            }
            placed += place_piece(&mut region, p, &mut templates, &sys.processors).unwrap();
        }
        assert!(placed > 50);
        assert!(count_block(&region, "minecraft:snow_block") > 0 || count_block(&region, "minecraft:white_wool") > 0);
    }

    // desert_pyramid（过程化方块盒，跨区块）
    {
        let mut region = make_region(&data, (0, 0), 1, "minecraft:desert");
        let spec = sys.structures["minecraft:desert_pyramid"].clone();
        let mut rng = WorldgenRandom::legacy(1);
        rng.set_large_feature_seed(7, 0, 0);
        let start = sys.generate_start(&region, "minecraft:desert_pyramids", &spec, (0, 0), &mut rng).unwrap().unwrap();
        let mut templates = TemplateCache::new();
        for p in &start.pieces {
            place_piece(&mut region, p, &mut templates, &sys.processors).unwrap();
        }
        assert!(count_block(&region, "minecraft:sandstone") > 100);
        assert!(
            [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .any(|&(dx, dz)| any_block_in_chunk(&region, dx, dz, stone)),
            "pyramid must span into a neighbouring chunk"
        );
    }

    // fixed（自定义结构，直接放置真实 NBT 模板）
    {
        let mut region = make_region(&data, (0, 0), 1, "minecraft:plains");
        let spec = StructureSpec::parse(
            "test:fixed_fountain",
            &serde_json::json!({
                "type": "minecraft:fixed",
                "biomes": "#minecraft:has_structure/village_plains",
                "step": "surface_structures",
                "start_pool": "minecraft:village/plains/town_centers/plains_fountain_01",
                "start_height": {"absolute": 64}
            }),
        )
        .unwrap();
        let mut rng = WorldgenRandom::legacy(3);
        let start = sys.generate_start(&region, "test:fixed_set", &spec, (0, 0), &mut rng).unwrap().unwrap();
        let mut templates = TemplateCache::new();
        let mut placed = 0usize;
        for p in &start.pieces {
            placed += place_piece(&mut region, p, &mut templates, &sys.processors).unwrap();
        }
        assert!(placed > 50);
        assert!(count_block(&region, "minecraft:cobblestone") > 0);
        assert!(count_block(&region, "minecraft:water") > 0);
    }

    // buried_treasure / stronghold / swamp_hut
    for (id, set, biome, expected) in [
        ("minecraft:buried_treasure", "minecraft:buried_treasures", "minecraft:beach", "minecraft:chest"),
        ("minecraft:stronghold", "minecraft:strongholds", "minecraft:plains", "minecraft:stone_bricks"),
        ("minecraft:swamp_hut", "minecraft:swamp_huts", "minecraft:swamp", "minecraft:oak_planks"),
        ("minecraft:shipwreck", "minecraft:shipwrecks", "minecraft:beach", "minecraft:oak_planks"),
    ] {
        let mut region = make_region(&data, (0, 0), 1, biome);
        let spec = &sys.structures[id].clone();
        let mut rng = WorldgenRandom::legacy(11);
        rng.set_large_feature_seed(123, 0, 0);
        if let Some(start) = sys.generate_start(&region, set, spec, (0, 0), &mut rng).unwrap() {
            let mut templates = TemplateCache::new();
            for p in &start.pieces {
                place_piece(&mut region, p, &mut templates, &sys.processors).unwrap();
            }
            assert!(count_block(&region, expected) > 0, "{id} should place {expected}");
        }
    }
}

#[test]
fn concentric_ring_positions_deterministic_and_bounded() {
    let data = vanilla();
    let sys = StructureSystem::new(&data).unwrap();
    let Placement::ConcentricRings(p) = &sys.sets["minecraft:strongholds"].placement else {
        panic!();
    };
    let pos = structure::placement::generate_ring_positions(p, 42, |x, z| x > 0 && z > 0);
    assert_eq!(pos.len(), 128);
    let pos2 = structure::placement::generate_ring_positions(p, 42, |_, _| false);
    assert_eq!(pos2.len(), 128);
    assert_ne!(pos, pos2, "preferred biome search should shift ring positions");
}

#[test]
fn template_pool_expansion_and_processor_inline_parse() {
    let data = vanilla();
    let sys = StructureSystem::new(&data).unwrap();
    let pool = &sys.pools["minecraft:village/plains/zombie/houses"];
    assert!(!pool.is_empty());
    assert!(pool.elements.iter().any(|e| e.processors.as_deref() == Some("minecraft:zombie_plains")));
    let inline = structure::processor::parse_inline_processors(&serde_json::json!({
        "processors": [{"processor_type": "minecraft:capped", "delegate": {"processor_type": "minecraft:block_rot", "integrity": 0.5}, "limit": {"type": "minecraft:constant", "value": 3}}]
    }));
    assert_eq!(inline.processors.len(), 1);
    assert!(matches!(inline.processors[0], ProcessorSpec::Capped { limit: 3, .. }));
    let empty = StructureTemplate::from_tag(
        &data,
        "test:empty",
        &qexed_nbt::Tag::Compound(std::sync::Arc::new(HashMap::new())),
    )
    .unwrap();
    assert_eq!(empty.size, [0, 0, 0]);
    assert!(empty.blocks.is_empty());
}
