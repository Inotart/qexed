//! `qexed_world` → `VanillaChunkSource` → `CoreSdk` 真实调用链硬证据：
//! - PlayWorld 链路 `CoreSdk::generate_chunk_in` → `VanillaChunkSource::generate_chunk_in`
//!   与批量链路 `CoreSdk::generate_chunks_in` → `VanillaChunkSource::generate_chunks_in`
//!   均调用 `qexed_world::World::generate_chunks`（含 5×5 邻域特征装饰），
//!   按 `(dimension, x, z)` 缓存已装饰 NBT，单块与批量逐字节一致；
//! - 旧接口 `ChunkSource::generate_chunk` 保持 terrain-only（基准/CLI），不含装饰。
//!
//! 本测试比较 `(632,91)` 与 `(0,0)` 的 NBT 与草花/树叶数量，
//! 并验证 Play 链路与 `qexed_world::World::generate_chunks` 逐字节一致。
//!
//! 运行：`cargo test -p qexed_world_plugin --test generator_callchain_evidence --offline --locked`

use qexed_kernel::ChunkSource;
use qexed_nbt::to_vec_canonical;
use qexed_plugin::{PluginManager, StaticLoader};
use qexed_world::chunk::nbt::{chunk_to_nbt, decode_chunk_blocks};
use qexed_world::data::VanillaData;
use qexed_world::density::ParsedDensityFunctions;
use qexed_world::World;
use qexed_world_plugin::{
    DEFAULT_DIMENSION, DEFAULT_PRESET, DEFAULT_SEED, VanillaChunkSource, VanillaWorldPlugin,
    WorldConfig,
};

const CHUNKS: [(i32, i32); 2] = [(632, 91), (0, 0)];
const MIN_Y: i32 = -64;
const HEIGHT: i32 = 384;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TerrainStats {
    bytes: usize,
    non_air: usize,
    flora: usize,
    wood_leaves: usize,
}

fn reference_nbt(x: i32, z: i32) -> Vec<u8> {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let parsed = ParsedDensityFunctions::load(&data).expect("density functions");
    let mut world = World::new(&data, &parsed, DEFAULT_SEED, DEFAULT_PRESET, DEFAULT_DIMENSION)
        .expect("vanilla World::new");
    let chunks = world.generate_chunks(&[(x, z)]).expect("World::generate_chunks");
    assert_eq!(chunks.len(), 1);
    to_vec_canonical("", &chunk_to_nbt(&data, &chunks[0])).expect("canonical NBT")
}

fn stats(nbt_bytes: &[u8], label: &str) -> TerrainStats {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let tag = VanillaChunkSource::decode_chunk_nbt(nbt_bytes)
        .unwrap_or_else(|err| panic!("{label}: decode NBT failed: {err}"));
    let blocks = decode_chunk_blocks(&data, &tag, MIN_Y, HEIGHT)
        .unwrap_or_else(|err| panic!("{label}: decode blocks failed: {err}"));
    let mut non_air = 0;
    let mut flora = 0;
    let mut wood_leaves = 0;
    for &id in &blocks {
        if id == 0 {
            continue;
        }
        non_air += 1;
        let name = data.blocks.name(id);
        if matches!(
            name,
            "minecraft:short_grass"
                | "minecraft:tall_grass"
                | "minecraft:fern"
                | "minecraft:large_fern"
                | "minecraft:sunflower"
                | "minecraft:lilac"
                | "minecraft:rose_bush"
                | "minecraft:peony"
        ) || ["flower", "tulip", "poppy", "dandelion", "orchid", "allium", "daisy"]
            .iter()
            .any(|needle| name.contains(needle))
        {
            flora += 1;
        }
        if name.contains("_log") || name.contains("_leaves") || name.contains("_wood") {
            wood_leaves += 1;
        }
    }
    assert!(non_air > 1000, "{label}: expected >1000 non-air blocks, got {non_air}");
    TerrainStats {
        bytes: nbt_bytes.len(),
        non_air,
        flora,
        wood_leaves,
    }
}

fn assert_bytes_equal(actual: &[u8], expected: &[u8], label: &str) {
    assert_eq!(
        actual.len(),
        expected.len(),
        "{label}: NBT length differs ({} vs {})",
        actual.len(),
        expected.len()
    );
    let pos = actual
        .iter()
        .zip(expected.iter())
        .position(|(a, b)| a != b)
        .unwrap_or(actual.len());
    assert_eq!(pos, actual.len(), "{label}: first differing NBT byte at offset {pos}");
}

fn plugin_manager() -> PluginManager {
    let loader = StaticLoader::new();
    loader
        .register_builtin(VanillaWorldPlugin::manifest(), || {
            Box::new(VanillaWorldPlugin::with_config(WorldConfig::default()))
        })
        .expect("valid builtin manifest");
    let root = std::env::temp_dir().join(format!("qexed_callchain_core_{}", std::process::id()));
    let plugins = root.join("plugins");
    let mut manager = PluginManager::new(&root);
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&plugins).clone();
    assert!(!report.has_errors(), "plugin load failures: {:?}", report.failures);
    assert!(report.is_enabled(VanillaWorldPlugin::ID));
    manager
}

#[test]
fn play_single_chunk_path_runs_full_decoration_like_batch() {
    let mut manager = plugin_manager();
    let core = manager.core();
    for (x, z) in CHUNKS {
        let expected = reference_nbt(x, z);
        let expected_stats = stats(&expected, &format!("World::generate_chunks({x},{z})"));

        // PlayWorld 实时流式加载调用的正是 generate_chunk_in（单块）：完整装饰管线。
        let label_single = format!("CoreSdk::generate_chunk_in({x},{z})");
        let single = core
            .generate_chunk_in(DEFAULT_DIMENSION, x, z)
            .unwrap_or_else(|err| panic!("{label_single} failed: {err}"));
        let single_stats = stats(&single, &label_single);
        assert_bytes_equal(&single, &expected, &label_single);
        assert_eq!(
            single_stats, expected_stats,
            "{label_single} stats must equal World::generate_chunks"
        );
        assert!(
            single_stats.flora > 0,
            "decoration lost on Play single-chunk path at ({x},{z}): {single_stats:?}"
        );

        // 批量接口同样走完整装饰管线，且与单块结果逐字节一致。
        let label_batch = format!("CoreSdk::generate_chunks_in({x},{z})");
        let batch = core
            .generate_chunks_in(DEFAULT_DIMENSION, &[(x, z)])
            .unwrap_or_else(|err| panic!("{label_batch} failed: {err}"));
        assert_eq!(batch.len(), 1);
        assert_bytes_equal(&batch[0], &expected, &label_batch);
        assert_bytes_equal(&batch[0], &single, &format!("single vs batch ({x},{z})"));
        let batch_stats = stats(&batch[0], &label_batch);
        assert_eq!(
            batch_stats, single_stats,
            "{label_batch} must equal {label_single} at ({x},{z})"
        );
        assert!(
            batch_stats.flora > 0,
            "decoration lost on batch path at ({x},{z}): {batch_stats:?}"
        );
    }
    manager.shutdown();
}

#[test]
fn vanilla_chunk_source_single_and_batch_share_full_decoration() {
    let source = VanillaChunkSource::new(WorldConfig::default());
    for (x, z) in CHUNKS {
        let label = format!("({x},{z})");
        let single = source
            .generate_chunk_in(DEFAULT_DIMENSION, x, z)
            .expect("VanillaChunkSource::generate_chunk_in");
        let batch = source
            .generate_chunks(&[(x, z)])
            .expect("VanillaChunkSource::generate_chunks");
        let expected = reference_nbt(x, z);
        assert_bytes_equal(&single, &expected, &format!("source single {label}"));
        assert_bytes_equal(&batch[0], &expected, &format!("source batch {label}"));
        assert_bytes_equal(&single, &batch[0], &format!("source single vs batch {label}"));
        let single_stats = stats(&single, &format!("source single {label}"));
        let batch_stats = stats(&batch[0], &format!("source batch {label}"));
        assert_eq!(single_stats, batch_stats, "source single vs batch stats {label}");
        assert!(
            single_stats.flora > 0,
            "source single-chunk path lost decoration at {label}: {single_stats:?}"
        );
        assert!(
            batch_stats.flora > 0,
            "source batch path lost decoration at {label}: {batch_stats:?}"
        );

        // 旧接口 generate_chunk 仍保持 terrain-only（基准/CLI），不含装饰。
        let terrain_only = source
            .generate_chunk(x, z)
            .expect("VanillaChunkSource::generate_chunk");
        let terrain_stats = stats(&terrain_only, &format!("source terrain-only {label}"));
        assert_ne!(
            terrain_only, single,
            "terrain-only baseline must differ from decorated Play path at {label}"
        );
        assert_eq!(
            terrain_stats.flora, 0,
            "terrain-only baseline unexpectedly contains decoration at {label}: {terrain_stats:?}"
        );
        assert!(
            single_stats.flora > terrain_stats.flora,
            "decoration lost on source single-chunk path at {label}: single={single_stats:?} baseline={terrain_stats:?}"
        );
    }
}
