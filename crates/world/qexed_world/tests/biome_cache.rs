//! `compute_biomes` 的 quart 缓存必须与逐方块 Voronoi 缩放结果完全一致。

use std::collections::HashMap;

use qexed_world::chunk::Chunk;
use qexed_world::data::VanillaData;
use qexed_world::density::sampler::SamplerContext;
use qexed_world::density::ParsedDensityFunctions;
use qexed_world::generator::biome::biome_zoom_seed;
use qexed_world::World;

#[test]
fn cached_quart_biomes_match_per_block_reference() {
    let cases = [(12345, 1, 0), (12345, -1, -1), (-579, 0, 0), (-579, 3, -2)];
    let mut varied = false;
    for (seed, cx, cz) in cases {
        let data = VanillaData::bundled().expect("bundled vanilla data");
        let parsed = ParsedDensityFunctions::load(&data).expect("density functions");
        let mut world = World::new(&data, &parsed, seed, "minecraft:normal", "minecraft:overworld")
            .expect("world");
        let mut chunk = Chunk::new(&mut world.generator, cx, cz);
        chunk.compute_biomes(&mut world.generator, &mut SamplerContext::new());

        let mut ctx = SamplerContext::new();
        let zoom_seed = biome_zoom_seed(world.generator.seed);
        let min_x = cx << 4;
        let min_z = cz << 4;
        let min_section_y = chunk.min_y >> 4;
        let sections = chunk.sections.len() as i32;
        for y in 0..chunk.height {
            let block_y = chunk.min_y + y;
            for z in 0..16 {
                for x in 0..16 {
                    let expected = world.generator.biome_source.get_biome_at_block_clamped(
                        min_x + x,
                        block_y,
                        min_z + z,
                        zoom_seed,
                        min_section_y,
                        sections,
                        &world.generator.climate,
                        &mut ctx,
                    );
                    let actual = chunk.get_biome_index((y as usize * 16 + z as usize) * 16 + x as usize);
                    assert_eq!(actual, expected, "mismatch at {seed} ({cx},{cz}) ({x},{block_y},{z})");
                }
            }
        }
        // quart 缓存应显著减少调色板条目之外的重复计算，但调色板本身应正常 populated。
        let mut palette = HashMap::new();
        for i in 0..chunk.biome_cells.len() {
            *palette.entry(chunk.get_biome_index(i)).or_insert(0) += 1;
        }
        if palette.len() >= 2 {
            varied = true;
        }
    }
    assert!(varied, "expected at least one chunk with multiple biomes");
}
