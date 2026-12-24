use qexed_world::World;
use qexed_world::data::VanillaData;
use qexed_world::density::ParsedDensityFunctions;

#[test]
fn biome_temperature_conditions_match_vanilla_26_4_1() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let parsed = ParsedDensityFunctions::load(&data).expect("parse density functions");
    let world = World::new(
        &data,
        &parsed,
        12345,
        "minecraft:normal",
        "minecraft:overworld",
    )
    .expect("create overworld");

    let samples = [
        ("minecraft:plains", 0, 63, 0, false),
        ("minecraft:plains", 0, 81, 0, false),
        ("minecraft:plains", 123, 120, -456, false),
        ("minecraft:snowy_plains", 0, 63, 0, true),
        ("minecraft:snowy_plains", 0, 120, 0, true),
        ("minecraft:snowy_plains", 123, 120, -456, true),
        ("minecraft:frozen_ocean", 0, 63, 0, false),
        ("minecraft:frozen_ocean", 123, 120, -456, false),
        ("minecraft:frozen_ocean", 1000, 64, -1000, false),
        ("minecraft:deep_frozen_ocean", -203, 140, 78, true),
    ];
    for (biome, x, y, z, expected) in samples {
        assert_eq!(
            world.system.cold_enough_to_snow(biome, x, y, z),
            expected,
            "biome={biome} pos=({x},{y},{z})"
        );
    }
}
