//! `(632,91)` seed 12345：NBT → 779 客户端区块编码链路逐方块还原回归。
//!
//! 链路：`qexed_world::World::generate_chunks` → `chunk_to_nbt` →
//! `qexed_play_world::ChunkData::from_nbt` → `level_chunk_with_light_payload` →
//! 779 线格式逐节/逐方块解码；同时对比 `VanillaChunkSource` 单块与批量路径。
//!
//! 运行：`cargo test -p qexed_play_world --test chunk_632_91_codec --offline --locked`

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::PathBuf;

use qexed_kernel::ChunkSource;
use qexed_nbt::{Tag, to_vec_canonical};
use qexed_play_world::codec::{SECTION_COUNT, SECTION_VOLUME, read_varint};
use qexed_play_world::{ChunkData, Registry};
use qexed_world::chunk::nbt::{chunk_to_nbt, decode_chunk_blocks};
use qexed_world::data::VanillaData;
use qexed_world::density::ParsedDensityFunctions;
use qexed_world::World;
use qexed_world_plugin::{VanillaChunkSource, WorldConfig};

const CX: i32 = 632;
const CZ: i32 = 91;
const SEED: i64 = 12345;
const MIN_Y: i32 = -64;
const HEIGHT: i32 = 384;
const BLOCK_STATE_COUNT: usize = 37_840;

#[derive(Debug, Clone, Default)]
struct Stats {
    non_air: usize,
    grass: usize,
    flower: usize,
    grass_block: usize,
    dirt: usize,
    out_of_registry_state_ids: usize,
    top_names: BTreeMap<String, usize>,
}

fn is_grass(name: &str) -> bool {
    let base = name.split('[').next().unwrap_or(name);
    matches!(
        base,
        "minecraft:short_grass"
            | "minecraft:tall_grass"
            | "minecraft:fern"
            | "minecraft:large_fern"
            | "minecraft:dead_bush"
    )
}

fn is_flower(name: &str) -> bool {
    let base = name.split('[').next().unwrap_or(name);
    matches!(
        base,
        "minecraft:dandelion"
            | "minecraft:golden_dandelion"
            | "minecraft:poppy"
            | "minecraft:blue_orchid"
            | "minecraft:allium"
            | "minecraft:azure_bluet"
            | "minecraft:red_tulip"
            | "minecraft:orange_tulip"
            | "minecraft:white_tulip"
            | "minecraft:pink_tulip"
            | "minecraft:oxeye_daisy"
            | "minecraft:cornflower"
            | "minecraft:lily_of_the_valley"
            | "minecraft:wither_rose"
            | "minecraft:sunflower"
            | "minecraft:lilac"
            | "minecraft:rose_bush"
            | "minecraft:peony"
            | "minecraft:pink_petals"
            | "minecraft:torchflower"
            | "minecraft:wildflowers"
    )
}

/// 用 `qexed_play_world::Registry`（779 官方状态表）的口径统计方块。
fn stats_from_registry(blocks: &[u32], registry: &Registry) -> Stats {
    let mut stats = Stats::default();
    for &id in blocks {
        let Some(name) = registry.block_state_name(id) else {
            stats.out_of_registry_state_ids += 1;
            continue;
        };
        if id != 0 {
            stats.non_air += 1;
            *stats.top_names.entry(name.to_string()).or_default() += 1;
        }
        if is_grass(name) {
            stats.grass += 1;
        }
        if is_flower(name) {
            stats.flower += 1;
        }
        if name.starts_with("minecraft:grass_block[") || name == "minecraft:grass_block" {
            stats.grass_block += 1;
        }
        if name == "minecraft:dirt" {
            stats.dirt += 1;
        }
    }
    stats
}

/// 用 `qexed_world::VanillaData`（26.4.1 数据包状态表）的口径统计方块。
fn stats_from_data(blocks: &[u32], data: &VanillaData) -> Stats {
    let mut stats = Stats::default();
    for &id in blocks {
        if (id as usize) >= data.blocks.max_state_id as usize {
            stats.out_of_registry_state_ids += 1;
            continue;
        }
        let name = data.blocks.name(id);
        if name != "minecraft:air" {
            stats.non_air += 1;
            *stats.top_names.entry(name.to_string()).or_default() += 1;
        }
        if is_grass(name) {
            stats.grass += 1;
        }
        if is_flower(name) {
            stats.flower += 1;
        }
        if name.starts_with("minecraft:grass_block[") || name == "minecraft:grass_block" {
            stats.grass_block += 1;
        }
        if name == "minecraft:dirt" {
            stats.dirt += 1;
        }
    }
    stats
}

fn decode_paletted(buf: &[u8], pos: &mut usize, global_bits: u32) -> Vec<u32> {
    let bits = buf[*pos] as u32;
    *pos += 1;
    if bits == 0 {
        let id = read_varint(buf, pos).expect("single value palette id") as u32;
        return vec![id; SECTION_VOLUME];
    }
    let palette: Option<Vec<u32>> = if bits == global_bits {
        None
    } else {
        let len = read_varint(buf, pos).expect("palette length") as usize;
        Some(
            (0..len)
                .map(|_| read_varint(buf, pos).expect("palette entry") as u32)
                .collect(),
        )
    };
    let per_long = (64 / bits) as usize;
    let mask = if bits >= 64 { u64::MAX } else { (1u64 << bits) - 1 };
    let words = SECTION_VOLUME.div_ceil(per_long);
    let mut out = Vec::with_capacity(SECTION_VOLUME);
    for _ in 0..words {
        let word = u64::from_be_bytes(buf[*pos..*pos + 8].try_into().expect("packed long"));
        *pos += 8;
        for k in 0..per_long {
            if out.len() == SECTION_VOLUME {
                break;
            }
            let index = ((word >> (k as u32 * bits)) & mask) as usize;
            let id = match &palette {
                Some(p) => *p.get(index).unwrap_or(&0),
                None => index as u32,
            };
            out.push(id);
        }
    }
    assert_eq!(out.len(), SECTION_VOLUME, "section decoded entries");
    out
}

fn skip_light_data(buf: &[u8], pos: &mut usize) {
    for _ in 0..4 {
        let len = read_varint(buf, pos).expect("light bitset length") as usize;
        *pos += len;
    }
    for _ in 0..2 {
        let arrays = read_varint(buf, pos).expect("light arrays count") as usize;
        for _ in 0..arrays {
            let len = read_varint(buf, pos).expect("light array length") as usize;
            *pos += len;
        }
    }
}

/// 按 779 `ClientboundLevelChunkWithLightPacket` 线格式逐节解码整个载荷。
fn decode_779_payload(payload: &[u8]) -> (i32, i32, Vec<u32>, usize) {
    let x = i32::from_be_bytes(payload[0..4].try_into().expect("chunk x"));
    let z = i32::from_be_bytes(payload[4..8].try_into().expect("chunk z"));
    let mut pos = 8;
    let hm_count = read_varint(payload, &mut pos).expect("heightmaps count") as usize;
    for _ in 0..hm_count {
        let _ordinal = read_varint(payload, &mut pos).expect("heightmap ordinal");
        let longs = read_varint(payload, &mut pos).expect("heightmap longs") as usize;
        pos += longs * 8;
    }
    let sections_len = read_varint(payload, &mut pos).expect("sections length") as usize;
    let sections_end = pos + sections_len;
    let mut blocks = vec![0u32; SECTION_COUNT * SECTION_VOLUME];
    let mut sections = 0usize;
    while pos < sections_end {
        let declared_non_air =
            u16::from_be_bytes(payload[pos..pos + 2].try_into().expect("non_air")) as usize;
        let _fluid = u16::from_be_bytes(payload[pos + 2..pos + 4].try_into().expect("fluid"));
        pos += 4;
        let sec_blocks = decode_paletted(payload, &mut pos, 16);
        // 26.4.1 生物群系 global 策略为 7 bits（68 个生物群系），局部调色板为 0..=8 bits。
        let _sec_biomes = decode_paletted(payload, &mut pos, 7);
        let counted = sec_blocks.iter().filter(|&&id| id != 0).count();
        assert_eq!(
            counted, declared_non_air,
            "section {sections} nonEmptyBlockCount mismatch at ({x},{z})"
        );
        blocks[sections * SECTION_VOLUME..(sections + 1) * SECTION_VOLUME]
            .copy_from_slice(&sec_blocks);
        sections += 1;
    }
    assert_eq!(pos, sections_end, "sections byte length mismatch");
    assert_eq!(sections, SECTION_COUNT, "section count mismatch");
    let block_entities = read_varint(payload, &mut pos).expect("block_entities count") as usize;
    assert_eq!(block_entities, 0, "unexpected block entities in ({x},{z})");
    skip_light_data(payload, &mut pos);
    assert_eq!(pos, payload.len(), "trailing bytes in 779 payload for ({x},{z})");
    (x, z, blocks, sections)
}

fn reference_data() -> std::sync::Arc<VanillaData> {
    VanillaData::bundled().expect("bundled vanilla data")
}

fn diag(line: &str) {
    let path = std::env::temp_dir().join("qexed_chunk_632_91_codec").join("stats.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}

#[test]
fn full_pipeline_nbt_to_779_restores_grass_flowers_and_surface() {
    let data = reference_data();
    let parsed = ParsedDensityFunctions::load(&data).expect("density functions");
    let mut world = World::new(&data, &parsed, SEED, "minecraft:normal", "minecraft:overworld")
        .expect("World::new");
    let chunks = world.generate_chunks(&[(CX, CZ)]).expect("World::generate_chunks");
    assert_eq!(chunks.len(), 1);
    let chunk = &chunks[0];

    let flat_chunk: Vec<u32> = chunk.sections.iter().flat_map(|sec| sec.iter().copied()).collect();
    let base_data = stats_from_data(&flat_chunk, &data);
    let nbt = chunk_to_nbt(&data, chunk);
    let nbt_bytes = to_vec_canonical("", &nbt).expect("canonical NBT bytes");
    let (_, nbt_tag) = qexed_nbt::from_slice(&nbt_bytes).expect("decode NBT");
    assert!(matches!(nbt_tag, Tag::Compound(_)), "chunk NBT root is not compound");
    let decoded_nbt = decode_chunk_blocks(&data, &nbt_tag, MIN_Y, HEIGHT).expect("decode_chunk_blocks");
    let nbt_stats = stats_from_data(&decoded_nbt, &data);

    let registry = Registry::get();
    let chunk_data = ChunkData::from_nbt(&nbt_bytes, registry).expect("ChunkData::from_nbt");
    let from_nbt_stats = stats_from_registry(&chunk_data.blocks, registry);
    let payload = chunk_data.level_chunk_with_light_payload();
    let (px, pz, decoded_779, sections) = decode_779_payload(&payload);
    let decoded_stats = stats_from_registry(&decoded_779, registry);

    diag(&format!(
        "BASE non_air={} grass={} flower={} grass_block={} dirt={} oor={}",
        base_data.non_air, base_data.grass, base_data.flower,
        base_data.grass_block, base_data.dirt, base_data.out_of_registry_state_ids
    ));
    diag(&format!(
        "NBT non_air={} grass={} flower={} grass_block={} dirt={} oor={}",
        nbt_stats.non_air, nbt_stats.grass, nbt_stats.flower,
        nbt_stats.grass_block, nbt_stats.dirt, nbt_stats.out_of_registry_state_ids
    ));
    diag(&format!(
        "FROM_NBT non_air={} grass={} flower={} grass_block={} dirt={} oor={}",
        from_nbt_stats.non_air, from_nbt_stats.grass, from_nbt_stats.flower,
        from_nbt_stats.grass_block, from_nbt_stats.dirt, from_nbt_stats.out_of_registry_state_ids
    ));
    diag(&format!(
        "PAYLOAD779 sections={sections} ({px},{pz}) non_air={} grass={} flower={} grass_block={} dirt={} oor={}",
        decoded_stats.non_air, decoded_stats.grass, decoded_stats.flower,
        decoded_stats.grass_block, decoded_stats.dirt, decoded_stats.out_of_registry_state_ids
    ));
    diag(&format!("TOP {:?}", decoded_stats.top_names));

    assert_eq!((px, pz), (CX, CZ), "779 payload chunk coords");
    assert_eq!(decoded_nbt, base_data_ids(&flat_chunk, &data));
    assert_eq!(decoded_779, chunk_data.blocks, "779 payload must match ChunkData::from_nbt");
    assert_eq!(from_nbt_stats.grass, base_data.grass, "from_nbt grass");
    assert_eq!(from_nbt_stats.flower, base_data.flower, "from_nbt flower");
    assert_eq!(decoded_stats.grass, base_data.grass, "779 grass");
    assert_eq!(decoded_stats.flower, base_data.flower, "779 flower");
    assert_eq!(decoded_stats.grass_block, base_data.grass_block, "779 grass_block");
    assert_eq!(decoded_stats.dirt, base_data.dirt, "779 dirt");
    assert_eq!(decoded_stats.non_air, base_data.non_air, "779 non_air");
    assert_eq!(decoded_stats.out_of_registry_state_ids, 0, "out_of_registry_state_ids");
    assert_eq!(decoded_stats.grass, 29, "779 grass expected 29");
    assert_eq!(decoded_stats.flower, 58, "779 flower expected 58");
    assert_eq!(decoded_stats.grass_block, 277, "779 grass_block expected 277");
    assert_eq!(decoded_stats.dirt, 1183, "779 dirt expected 1183");
}

fn base_data_ids(flat: &[u32], data: &VanillaData) -> Vec<u32> {
    let air = data.blocks.default_state("minecraft:air").unwrap_or(0);
    flat.iter().map(|&id| if (id as usize) < data.blocks.max_state_id as usize { id } else { air }).collect()
}

#[test]
fn vanilla_chunk_source_single_vs_batch_flora_at_632_91() {
    let data = reference_data();
    let source = VanillaChunkSource::new(WorldConfig::default());
    let registry = Registry::get();

    let single_nbt = source.generate_chunk(CX, CZ).expect("generate_chunk(632,91)");
    let batch_nbt = source.generate_chunks(&[(CX, CZ)]).expect("generate_chunks(&[(632,91)])");
    assert_eq!(batch_nbt.len(), 1);
    let play_path_nbt = source
        .generate_chunk_in(qexed_world_plugin::DEFAULT_DIMENSION, CX, CZ)
        .expect("generate_chunk_in(632,91)");
    assert_eq!(
        play_path_nbt, batch_nbt[0],
        "VanillaChunkSource::generate_chunk_in must run full decoration like generate_chunks"
    );

    let single_tag = VanillaChunkSource::decode_chunk_nbt(&single_nbt).expect("decode single NBT");
    let batch_tag = VanillaChunkSource::decode_chunk_nbt(&batch_nbt[0]).expect("decode batch NBT");
    let single_ids = decode_chunk_blocks(&data, &single_tag, MIN_Y, HEIGHT).expect("decode single blocks");
    let batch_ids = decode_chunk_blocks(&data, &batch_tag, MIN_Y, HEIGHT).expect("decode batch blocks");
    let mut migrations: BTreeMap<String, usize> = BTreeMap::new();
    for (&a, &b) in single_ids.iter().zip(batch_ids.iter()) {
        if a != b {
            *migrations.entry(format!("{} -> {}", data.blocks.name(a), data.blocks.name(b))).or_default() += 1;
        }
    }
    let mut top_migrations: Vec<(usize, String)> = migrations.into_iter().map(|(k, v)| (v, k)).collect();
    top_migrations.sort_by_key(|(count, _)| std::cmp::Reverse(*count));
    top_migrations.truncate(20);
    diag(&format!("SINGLE_TO_BATCH_TOP_MIGRATIONS {top_migrations:?}"));

    for (label, nbt) in [("SINGLE", single_nbt.as_slice()), ("BATCH", batch_nbt[0].as_slice())] {
        let tag = VanillaChunkSource::decode_chunk_nbt(nbt).expect("decode_chunk_nbt");
        let ids = decode_chunk_blocks(&data, &tag, MIN_Y, HEIGHT).expect("decode_chunk_blocks");
        let nbt_stats = stats_from_data(&ids, &data);
        let chunk_data = ChunkData::from_nbt(nbt, registry).expect("ChunkData::from_nbt");
        let payload = chunk_data.level_chunk_with_light_payload();
        let (_, _, payload_ids, _) = decode_779_payload(&payload);
        let payload_stats = stats_from_registry(&payload_ids, registry);
        diag(&format!(
            "{label} NBT non_air={} grass={} flower={} grass_block={} dirt={} oor={} | 779 non_air={} grass={} flower={} grass_block={} dirt={} oor={}",
            nbt_stats.non_air, nbt_stats.grass, nbt_stats.flower, nbt_stats.grass_block, nbt_stats.dirt, nbt_stats.out_of_registry_state_ids,
            payload_stats.non_air, payload_stats.grass, payload_stats.flower, payload_stats.grass_block, payload_stats.dirt, payload_stats.out_of_registry_state_ids
        ));
        assert_eq!(payload_ids, ids, "{label} 779 payload differs from source NBT");
        assert_eq!(payload_stats.out_of_registry_state_ids, 0, "{label} out_of_registry_state_ids");
        if label == "BATCH" {
            assert_eq!(payload_stats.grass, nbt_stats.grass);
            assert_eq!(payload_stats.flower, nbt_stats.flower);
            assert_eq!(payload_stats.grass, 29, "batch grass expected 29");
            assert_eq!(payload_stats.flower, 58, "batch flower expected 58");
            assert_eq!(payload_stats.grass_block, 277, "batch grass_block expected 277");
            assert_eq!(payload_stats.dirt, 1183, "batch dirt expected 1183");
        }
        if label == "SINGLE" {
            assert_eq!(payload_stats.grass, 0, "single path grass");
            assert_eq!(payload_stats.flower, 0, "single path flower");
        }
    }
}

/// 通过 PlayWorld 实际调用的 `CoreSdk::generate_chunk_in` 验证装饰管线生效，
/// 并与 `World::generate_chunks` 逐字节一致（含 3×3 预取缓存命中一致性）。
#[test]
fn play_core_sdk_generate_chunk_in_runs_full_decoration() {
    use qexed_plugin::{PluginManager, StaticLoader};
    use qexed_world_plugin::{DEFAULT_DIMENSION, DEFAULT_PRESET, VanillaWorldPlugin};

    let data = reference_data();
    let parsed = ParsedDensityFunctions::load(&data).expect("density functions");
    let registry = Registry::get();

    let loader = StaticLoader::new();
    loader
        .register_builtin(VanillaWorldPlugin::manifest(), || {
            Box::new(VanillaWorldPlugin::with_config(WorldConfig::default()))
        })
        .expect("valid builtin manifest");
    let root = std::env::temp_dir().join(format!("qexed_chunk_632_91_codec_core_{}", std::process::id()));
    let plugins = root.join("plugins");
    let mut manager = PluginManager::new(&root);
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&plugins).clone();
    assert!(!report.has_errors(), "plugin load failures: {:?}", report.failures);
    assert!(report.is_enabled(VanillaWorldPlugin::ID));
    let core = manager.core();

    for (x, z) in [(CX, CZ), (0, 0)] {
        let mut world = World::new(&data, &parsed, SEED, DEFAULT_PRESET, DEFAULT_DIMENSION)
            .expect("World::new");
        let reference = &world.generate_chunks(&[(x, z)]).expect("World::generate_chunks")[0];
        let expected = to_vec_canonical("", &chunk_to_nbt(&data, reference)).expect("canonical NBT");
        let expected_ids = decode_chunk_blocks(
            &data,
            &VanillaChunkSource::decode_chunk_nbt(&expected).expect("decode reference NBT"),
            MIN_Y,
            HEIGHT,
        )
        .expect("decode reference blocks");
        let expected_stats = stats_from_registry(&expected_ids, registry);

        let actual = core
            .generate_chunk_in(DEFAULT_DIMENSION, x, z)
            .unwrap_or_else(|err| panic!("CoreSdk::generate_chunk_in({x},{z}) failed: {err}"));
        assert!(
            actual == expected,
            "CoreSdk::generate_chunk_in({x},{z}) must equal World::generate_chunks (len {} vs {})",
            actual.len(),
            expected.len()
        );
        let cached = core
            .generate_chunk_in(DEFAULT_DIMENSION, x, z)
            .expect("cached generate_chunk_in");
        assert_eq!(cached, expected, "cached decorated chunk must match ({x},{z})");
        let actual_ids = decode_chunk_blocks(
            &data,
            &VanillaChunkSource::decode_chunk_nbt(&actual).expect("decode actual NBT"),
            MIN_Y,
            HEIGHT,
        )
        .expect("decode actual blocks");
        let actual_stats = stats_from_registry(&actual_ids, registry);
        diag(&format!(
            "CORE_SDK ({x},{z}) non_air={} grass={} flower={} grass_block={} dirt={} oor={}",
            actual_stats.non_air, actual_stats.grass, actual_stats.flower,
            actual_stats.grass_block, actual_stats.dirt, actual_stats.out_of_registry_state_ids
        ));
        assert!(
            actual_stats.grass + actual_stats.flower > 0,
            "CoreSdk::generate_chunk_in lost vegetation at ({x},{z})"
        );
        assert_eq!(actual_stats.grass, expected_stats.grass);
        assert_eq!(actual_stats.flower, expected_stats.flower);
        if (x, z) == (CX, CZ) {
            assert_eq!(actual_stats.grass, 29);
            assert_eq!(actual_stats.flower, 58);
        }
    }
    manager.shutdown();
}

#[test]
fn dump_779_payloads_for_official_verify_chunk_section() {
    if let Ok(dir) = std::env::var("QEXED_PLAY_WORLD_DUMP_DIR") {
        let source = VanillaChunkSource::new(WorldConfig::default());
        let batch = source.generate_chunks(&[(CX, CZ)]).expect("batch generate_chunks");
        let registry = Registry::get();
        let chunk = ChunkData::from_nbt(&batch[0], registry).expect("ChunkData::from_nbt");
        let path = PathBuf::from(dir).join(format!("level_chunk_with_light_{CX}_{CZ}_batch.bin"));
        std::fs::write(path, chunk.level_chunk_with_light_payload()).expect("dump 779 payload");
    }
    assert_eq!(BLOCK_STATE_COUNT, 37_840);
}
