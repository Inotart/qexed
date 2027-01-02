//! `chunk_for_client` 失败回退回归：
//! - 存档模式、无区块引擎（`CoreSdk::default()`）时，已缓存/已读盘的残缺主世界区块
//!   不得被静默丢弃，`cached_chunk_frames` 与 `build_chunk_payload` 均应下发完整帧；
//! - 生产引擎存在时，残缺磁盘区块仍会被自愈为原版地形并标脏覆写 `.mca`。

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use qexed_kernel::{ChunkSource, EngineMode, PluginId};
use qexed_play_world::codec::{
    PACKET_LEVEL_CHUNK_WITH_LIGHT, SECTION_VOLUME, chunk_index, read_varint,
};
use qexed_play_world::dimension;
use qexed_play_world::{ChunkData, OVERWORLD, PlayWorld, Registry};
use qexed_sdk_core::CoreSdk;
use qexed_world_plugin::{VanillaChunkSource, WorldConfig};
use uuid::Uuid;

const PARTIAL_BLOCK_COUNT: usize = 10;
const TARGET: (i32, i32) = (1, 0);
const SPAWN: (i32, i32) = (0, 0);

fn temp_save_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qexed_chunk_for_client_fallback_{tag}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("create temp save dir");
    dir
}

/// 低于 `MIN_VANILLA_TERRAIN_BLOCKS` 且高度图全空的残缺区块：
/// 会触发 `chunk_for_client` 的引擎重生成分支。
fn partial_chunk(cx: i32, cz: i32, registry: &Registry) -> ChunkData {
    let mut chunk = ChunkData::void(cx, cz, registry);
    let stone = registry
        .block_state_id("minecraft:stone")
        .expect("stone block state");
    for i in 0..PARTIAL_BLOCK_COUNT {
        let y = 60 + i as i32;
        chunk.blocks[chunk_index(1, y, 1).expect("in-chunk index")] = stone;
    }
    assert!(!chunk.has_vanilla_terrain());
    assert!(!chunk.has_valid_client_heightmaps());
    chunk
}

fn vanilla_core() -> (CoreSdk, Arc<VanillaChunkSource>) {
    let source = Arc::new(VanillaChunkSource::new(WorldConfig::default()));
    let core = CoreSdk::new();
    core.install_chunk(
        &PluginId::new("qexed.world.vanilla.fallback.test"),
        source.clone() as Arc<dyn ChunkSource>,
        EngineMode::Compatibility,
    );
    (core, source)
}

fn skip_blocks(buf: &[u8], pos: &mut usize) {
    let bits = buf[*pos] as u32;
    *pos += 1;
    if bits == 0 {
        let _ = read_varint(buf, pos).expect("single block palette id");
        return;
    }
    if bits != 16 {
        let len = read_varint(buf, pos).expect("block palette length") as usize;
        for _ in 0..len {
            let _ = read_varint(buf, pos).expect("block palette entry");
        }
    }
    let per_long = 64 / bits;
    *pos += SECTION_VOLUME.div_ceil(per_long as usize) * 8;
}

fn skip_biomes(buf: &[u8], pos: &mut usize) {
    let bits = buf[*pos] as u32;
    *pos += 1;
    if bits == 0 {
        let _ = read_varint(buf, pos).expect("single biome id");
        return;
    }
    if bits == 7 {
        let words = SECTION_VOLUME.div_ceil((64 / bits) as usize);
        *pos += words * 8;
        return;
    }
    let len = read_varint(buf, pos).expect("biome palette length") as usize;
    for _ in 0..len {
        let _ = read_varint(buf, pos).expect("biome palette entry");
    }
    let per_long = 64 / bits;
    *pos += SECTION_VOLUME.div_ceil(per_long as usize) * 8;
}

/// 从 779 `level_chunk_with_light` 载荷解析 `(cx, cz, 非空气方块总数)`。
fn decode_chunk_summary(payload: &[u8]) -> (i32, i32, usize) {
    let cx = i32::from_be_bytes(payload[0..4].try_into().expect("chunk x"));
    let cz = i32::from_be_bytes(payload[4..8].try_into().expect("chunk z"));
    let mut pos = 8;
    let hm_count = read_varint(payload, &mut pos).expect("heightmaps count") as usize;
    for _ in 0..hm_count {
        let _ordinal = read_varint(payload, &mut pos).expect("heightmap ordinal");
        let longs = read_varint(payload, &mut pos).expect("heightmap longs") as usize;
        pos += longs * 8;
    }
    let sections_len = read_varint(payload, &mut pos).expect("sections length") as usize;
    let sections_end = pos + sections_len;
    let mut non_air = 0usize;
    while pos < sections_end {
        let section_non_air =
            u16::from_be_bytes(payload[pos..pos + 2].try_into().expect("non_air")) as usize;
        pos += 4;
        non_air += section_non_air;
        skip_blocks(payload, &mut pos);
        skip_biomes(payload, &mut pos);
    }
    assert_eq!(pos, sections_end, "sections byte length mismatch");
    (cx, cz, non_air)
}

fn find_chunk_frame(frames: &[(&str, Vec<u8>)], coord: (i32, i32)) -> Option<Vec<u8>> {
    frames.iter().find_map(|(name, payload)| {
        if *name != PACKET_LEVEL_CHUNK_WITH_LIGHT || payload.len() < 8 {
            return None;
        }
        let cx = i32::from_be_bytes(payload[0..4].try_into().expect("chunk x"));
        let cz = i32::from_be_bytes(payload[4..8].try_into().expect("chunk z"));
        ((cx, cz) == coord).then(|| payload.clone())
    })
}

/// 等待后台 `build_chunk_payload` 产出目标坐标的 779 帧。
fn wait_for_chunk_frame(world: &PlayWorld, uuid: &Uuid, coord: (i32, i32)) -> Vec<u8> {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let frames = world.poll_ready_for(uuid);
        if let Some(payload) = find_chunk_frame(&frames, coord) {
            return payload;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for background chunk frame {coord:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn non_air_count(chunk: &ChunkData) -> usize {
    chunk.blocks.iter().filter(|&&id| id != 0).count()
}

/// 无区块引擎时，两条调用路径（`cached_chunk_frames` 与 `build_chunk_payload`）
/// 都必须返回已缓存残缺区块的完整下发帧，而不是 `None` 静默丢弃。
#[test]
fn cached_incomplete_chunk_is_delivered_without_chunk_engine() {
    let dir = temp_save_dir("no_engine");
    let world = PlayWorld::with_save_dir(CoreSdk::default(), 1, Some(dir.clone()));
    let registry = world.registry();
    world.insert_chunk_for_tests(OVERWORLD, SPAWN.0, SPAWN.1, partial_chunk(SPAWN.0, SPAWN.1, registry));
    world.insert_chunk_for_tests(OVERWORLD, TARGET.0, TARGET.1, partial_chunk(TARGET.0, TARGET.1, registry));

    let uuid = Uuid::from_u128(0xCB00_0000_0000_0001);
    let spawn_frames = world.spawn_frames_for(&uuid, "FallbackPlayer");
    let spawn_payload = find_chunk_frame(&spawn_frames, SPAWN)
        .expect("cached_chunk_frames must deliver cached spawn chunk without engine");
    assert_eq!(decode_chunk_summary(&spawn_payload), (SPAWN.0, SPAWN.1, PARTIAL_BLOCK_COUNT));

    // 非出生周边区块经后台 `build_chunk_payload` -> `chunk_for_client` 下发。
    let target_payload = wait_for_chunk_frame(&world, &uuid, TARGET);
    assert_eq!(decode_chunk_summary(&target_payload), (TARGET.0, TARGET.1, PARTIAL_BLOCK_COUNT));

    let cached = world
        .strict_chunk_snapshot_for_tests(OVERWORLD, TARGET.0, TARGET.1)
        .expect("cached chunk must stay in memory");
    assert_eq!(
        cached.states.iter().filter(|&&id| id != 0).count(),
        PARTIAL_BLOCK_COUNT,
        "cached chunk must not be corrupted when regeneration is unavailable"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 有引擎且磁盘/缓存为残缺区块时，`chunk_for_client` 仍按生产语义自愈：
/// 替换为完整原版地形、标脏并覆写 `.mca`。
#[test]
fn engine_self_heals_incomplete_cached_disk_chunk() {
    let dir = temp_save_dir("self_heal");
    let (core, source) = vanilla_core();
    let reference_registry = Registry::get();
    let reference_nbt = source
        .generate_chunk_in(OVERWORLD, TARGET.0, TARGET.1)
        .expect("reference vanilla generation");
    let reference = ChunkData::from_nbt(&reference_nbt, reference_registry)
        .expect("parse reference chunk NBT");
    let expected_non_air = non_air_count(&reference);
    assert!(expected_non_air >= 100, "reference chunk must be full vanilla terrain");

    // 预置残缺 `.mca` 区块。
    let region_dir = dimension::region_dir(&dir, OVERWORLD);
    let region_file = qexed_world::region::region_path(&region_dir, TARGET.0, TARGET.1);
    let incomplete_nbt = partial_chunk(TARGET.0, TARGET.1, reference_registry)
        .to_nbt_bytes(reference_registry)
        .expect("serialize incomplete chunk");
    qexed_world::region::write_chunk(
        &region_file,
        TARGET.0.rem_euclid(32),
        TARGET.1.rem_euclid(32),
        &incomplete_nbt,
    )
    .expect("write incomplete .mca chunk");

    let world = PlayWorld::with_save_dir(core, 1, Some(dir.clone()));
    // 模拟已缓存（且未标脏）的残缺读盘区块，强制走 `chunk_for_client` 自愈分支。
    let partial = partial_chunk(TARGET.0, TARGET.1, world.registry());
    assert!(!partial.dirty);
    world.insert_chunk_for_tests(OVERWORLD, TARGET.0, TARGET.1, partial);

    let uuid = Uuid::from_u128(0xCB00_0000_0000_0002);
    let _ = world.spawn_frames_for(&uuid, "HealPlayer");
    let payload = wait_for_chunk_frame(&world, &uuid, TARGET);
    let (cx, cz, non_air) = decode_chunk_summary(&payload);
    assert_eq!((cx, cz), TARGET);
    assert_eq!(
        non_air, expected_non_air,
        "self-healed chunk payload must match engine vanilla terrain"
    );

    let cached = world
        .strict_chunk_snapshot_for_tests(OVERWORLD, TARGET.0, TARGET.1)
        .expect("healed chunk in cache");
    assert_eq!(cached.states.iter().filter(|&&id| id != 0).count(), expected_non_air);

    assert!(world.flush_dirty_chunks() > 0, "healed chunk must be marked dirty");
    let repaired = qexed_world::region::read_chunk(
        &region_file,
        TARGET.0.rem_euclid(32),
        TARGET.1.rem_euclid(32),
    )
    .expect("read repaired .mca chunk")
    .expect("repaired chunk present");
    let repaired = ChunkData::from_nbt(&repaired, world.registry()).expect("parse repaired NBT");
    assert!(repaired.has_vanilla_terrain(), "repaired .mca must hold vanilla terrain");
    assert_eq!(non_air_count(&repaired), expected_non_air);
    let _ = std::fs::remove_dir_all(&dir);
}
