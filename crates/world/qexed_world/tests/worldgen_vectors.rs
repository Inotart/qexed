use qexed_world::chunk::{
    Chunk,
    nbt::{chunk_to_nbt, decode_chunk_biomes},
};
use qexed_world::data::VanillaData;
use qexed_world::density::{ParsedDensityFunctions, SamplerContext};
use qexed_world::generator::WorldGenerator;
use qexed_world::generator::biome::biome_zoom_seed;

#[test]
fn biome_manager_zoom_and_section_nbt_match_vanilla_26_4_1() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let parsed = ParsedDensityFunctions::load(&data).expect("parse density functions");
    let mut generator = WorldGenerator::new(
        &data,
        &parsed,
        12345,
        "minecraft:normal",
        "minecraft:overworld",
    )
    .expect("create overworld generator");

    let zoom_seed = biome_zoom_seed(12345);
    assert_eq!(zoom_seed, 293_737_985_876_514_017);

    let mut ctx = SamplerContext::new();
    let raw_biome =
        generator
            .biome_source
            .get_noise_biome(3, 15, -48, &generator.climate, &mut ctx);
    assert_eq!(raw_biome, "minecraft:stony_shore");
    let zoomed_biome = generator.biome_source.get_biome_at_block(
        15,
        61,
        -192,
        zoom_seed,
        &generator.climate,
        &mut ctx,
    );
    assert_eq!(zoomed_biome, "minecraft:dark_forest");

    let mut chunk = Chunk::new(&generator, 0, -12);
    chunk.compute_biomes(&mut generator, &mut ctx);
    let target = ((61 - chunk.min_y) as usize) * 256 + 15;
    assert_eq!(chunk.get_biome_index(target), "minecraft:dark_forest");
    let nbt = chunk_to_nbt(&data, &chunk);
    let decoded = decode_chunk_biomes(&nbt, chunk.min_y, chunk.height)
        .expect("decode upscaled biome section palette");
    assert_eq!(decoded[target], "minecraft:dark_forest");
}
