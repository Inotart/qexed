//! `/locate` 建筑查询集成测试：固定 seed 确定性、随机 seed 重复性、
//! 玩家位置无关性，以及与 joined-26.4.1.jar 原版候选公式的一致性。

use qexed_play_world::locate::{
    BiomeQuery, DEFAULT_SEARCH_RADIUS, Placement, apply_additional_chunk_restrictions,
    concentric_ring_positions, locate_structure, locate_structure_with_biome_filter,
    normalize_structure_set_id, potential_structure_chunk, structure_set,
};

const SEED: i64 = 12_345;
const DIMENSION: &str = "minecraft:overworld";
const RADIUS: i32 = 30;

#[test]
fn fixed_seed_locate_is_deterministic() {
    for command in [
        "village",
        "pillager_outpost",
        "desert_pyramid",
        "igloo",
        "stronghold",
        "mineshaft",
    ] {
        let first = locate_structure(SEED, DIMENSION, command, 0, 0, RADIUS);
        let second = locate_structure(SEED, DIMENSION, command, 0, 0, RADIUS);
        assert_eq!(first, second, "determinism failed for {command}");
        assert!(first.is_some(), "expected {command} to be located");
    }
}

#[test]
fn random_seeds_are_repeatable() {
    let mut state = 0xD1B5_4A32_D192_ED03u64;
    for _ in 0..8 {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let seed = (state >> 11) as i64;
        let a = locate_structure(seed, DIMENSION, "village", 0, 0, 24);
        let b = locate_structure(seed, DIMENSION, "minecraft:villages", 0, 0, 24);
        assert_eq!(a, b, "repeatability failed for seed {seed}");
    }
}

#[test]
fn different_origins_return_same_structure_coordinate() {
    let origins = [(0, 0), (123_456, -654_321), (-9_999_999, 8_888_888)];
    for command in [
        "village",
        "pillager_outpost",
        "desert_pyramid",
        "igloo",
        "stronghold",
        "mineshaft",
    ] {
        let expected = locate_structure(SEED, DIMENSION, command, 0, 0, DEFAULT_SEARCH_RADIUS);
        assert!(expected.is_some(), "expected {command} for seed {SEED}");
        for (ox, oz) in origins {
            assert_eq!(
                locate_structure(SEED, DIMENSION, command, ox, oz, DEFAULT_SEARCH_RADIUS),
                expected,
                "origin ({ox},{oz}) changed result for {command}"
            );
        }
    }
}

#[test]
fn candidate_formula_matches_joined_26_4_1_jar() {
    // 直接调用 joined-26.4.1.jar `RandomSpreadStructurePlacement#getPotentialStructureChunk`
    // 得到的参考值（seed=12345, spacing=34, separation=8, salt=10387312, linear）。
    let villages = structure_set("minecraft:villages").expect("villages structure set");
    let Placement::RandomSpread(placement) = &villages.placement else {
        panic!("villages must use random_spread");
    };
    assert_eq!(potential_structure_chunk(SEED, placement, 0, 0), (21, 5));
    assert_eq!(potential_structure_chunk(SEED, placement, -1, -1), (-22, -32));
    assert_eq!(potential_structure_chunk(SEED, placement, 3, -2), (113, -51));
    assert!(apply_additional_chunk_restrictions(SEED, placement, 21, 5));

    // 原版 frequency_reduction_method=legacy_type_1 + exclusion_zone(minecraft:villages, 10)
    let outposts = structure_set("minecraft:pillager_outposts").expect("outposts");
    let Placement::RandomSpread(outpost_placement) = &outposts.placement else {
        panic!("pillager_outposts must use random_spread");
    };
    assert_eq!(potential_structure_chunk(SEED, outpost_placement, 0, 0), (5, 2));
    assert_eq!(potential_structure_chunk(SEED, outpost_placement, 3, -2), (113, -48));
    assert!(apply_additional_chunk_restrictions(SEED, outpost_placement, 5, 2));
    assert!(!apply_additional_chunk_restrictions(SEED, outpost_placement, 21, 5));

    // concentric_rings：`ChunkGeneratorStructureState#generateRingPositions` 前 8 项
    let strongholds = structure_set("minecraft:strongholds").expect("strongholds");
    let Placement::ConcentricRings(rings) = &strongholds.placement else {
        panic!("strongholds must use concentric_rings");
    };
    let first8: Vec<(i32, i32)> = concentric_ring_positions(SEED, rings)
        .into_iter()
        .take(8)
        .map(|(x, z, _)| (x, z))
        .collect();
    assert_eq!(
        first8,
        vec![
            (-105, 124),
            (-39, -107),
            (114, 21),
            (293, 0),
            (178, 308),
            (-172, 299),
            (-307, 0),
            (-177, -306),
        ]
    );
}

#[test]
fn locate_output_aligns_with_potential_structure_chunk() {
    let villages = structure_set("minecraft:villages").expect("villages");
    let Placement::RandomSpread(placement) = &villages.placement else {
        panic!("expected random_spread");
    };
    let (x, z) = locate_structure_with_biome_filter(
        SEED,
        DIMENSION,
        "village",
        0,
        0,
        RADIUS,
        None,
    )
    .expect("village located");
    let cx = x / 16;
    let cz = z / 16;
    assert_eq!(x % 16, 0);
    assert_eq!(z % 16, 0);
    assert_eq!(
        potential_structure_chunk(SEED, placement, cx.div_euclid(placement.spacing), cz.div_euclid(placement.spacing)),
        (cx, cz),
        "located position must be a vanilla potential structure chunk"
    );
}

#[test]
fn biome_filter_interface_and_command_aliases() {
    for command in [
        "village",
        "minecraft:village_plains",
        "pillager_outpost",
        "desert_pyramid",
        "igloo",
        "stronghold",
        "mineshaft",
    ] {
        assert!(normalize_structure_set_id(command).is_some(), "{command}");
        assert!(
            locate_structure(SEED, DIMENSION, command, 0, 0, DEFAULT_SEARCH_RADIUS).is_some(),
            "{command} should be locatable"
        );
    }
    let never: &dyn Fn(&BiomeQuery<'_>) -> bool = &|_| false;
    assert_eq!(
        locate_structure_with_biome_filter(
            SEED,
            DIMENSION,
            "village",
            0,
            0,
            RADIUS,
            Some(never),
        ),
        None
    );
}
