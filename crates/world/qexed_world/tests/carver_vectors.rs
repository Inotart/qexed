use qexed_world::data::VanillaData;
use qexed_world::generator::carver::{self, CarvingMask, VerticalAnchorContext};
use qexed_world::noise::random::{LegacyRandomSource, RandomSource};

fn count_mask(mask: &CarvingMask) -> usize {
    let mut count = 0;
    for x in 0..16 {
        for z in 0..16 {
            for y in mask.min_y()..=mask.max_y() {
                count += usize::from(mask.is_carved(x, y, z));
            }
        }
    }
    count
}

#[test]
fn overworld_carver_masks_match_vanilla_26_4_1() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let carvers = carver::biome_carvers(&data, "minecraft:plains").expect("parse carvers");
    assert_eq!(carvers.len(), 3);
    let context = VerticalAnchorContext {
        min_y: -64,
        height: 384,
        sea_level: 63,
    };
    let chunks = [(-12, -12), (0, -12), (6, -2), (9, -2), (0, 0)];
    let expected = [
        [171, 2043, 0, 1611, 1841],
        [598, 466, 0, 0, 0],
        [357, 0, 0, 0, 0],
    ];

    for (carver_index, config) in carvers.iter().enumerate() {
        for (chunk_index, &(chunk_x, chunk_z)) in chunks.iter().enumerate() {
            let mut mask = CarvingMask::new(-63, 312);
            let mut base_random = LegacyRandomSource::new(0);
            for dx in -8..=8 {
                for dz in -8..=8 {
                    let (source_x, source_z) = (chunk_x + dx, chunk_z + dz);
                    carver::set_large_feature_seed(
                        &mut base_random,
                        12345 + carver_index as i64,
                        source_x,
                        source_z,
                    );
                    let mut random = RandomSource::Legacy(base_random.clone());
                    if config.is_start_chunk(&mut random) {
                        config.carve(
                            &context,
                            &mut random,
                            chunk_x,
                            chunk_z,
                            source_x,
                            source_z,
                            &mut mask,
                        );
                    }
                }
            }
            assert_eq!(
                count_mask(&mask),
                expected[carver_index][chunk_index],
                "carver {carver_index}, chunk ({chunk_x},{chunk_z})"
            );
        }
    }
}

#[test]
fn nether_biome_string_carver_reference_is_loaded() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let carvers =
        carver::biome_carvers(&data, "minecraft:nether_wastes").expect("parse nether carver");
    assert_eq!(carvers.len(), 1);
}
