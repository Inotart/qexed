//! 远处坐标新生成区块的 779 编码与流式下发回归测试（实测 Minecraft 26.4.1 空地形 bug）。

use std::sync::Arc;

use qexed_kernel::{ChunkSource, EngineMode, PluginId};
use qexed_play_world::codec::{
    CHUNK_HEIGHT, MIN_Y, PACKET_LEVEL_CHUNK_WITH_LIGHT, SECTION_COUNT, SECTION_VOLUME, read_varint,
};
use qexed_play_world::nbt_chunk::ChunkData;
use qexed_play_world::{OVERWORLD, PlayWorld, Registry};
use qexed_sdk_core::CoreSdk;
use qexed_world_plugin::{VanillaChunkSource, WorldConfig};

const AIR_STATE_ID: u32 = 0;

/// 序列化本测试二进制内对 `QEXED_TEST_WORLD_EDITOR` 等进程环境变量的访问，
/// 避免回归用例切换调试开关时与其他用例并发冲突。
static EDITOR_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct EnvRestore(Vec<(&'static str, Option<std::ffi::OsString>)>);

impl EnvRestore {
    fn override_vars(pairs: &[(&'static str, &str)]) -> Self {
        let mut saved = Vec::with_capacity(pairs.len());
        for &(key, value) in pairs {
            saved.push((key, std::env::var_os(key)));
            unsafe { std::env::set_var(key, value) };
        }
        Self(saved)
    }

    fn remove(key: &'static str) {
        unsafe { std::env::remove_var(key) };
    }
}

impl Drop for EnvRestore {
    fn drop(&mut self) {
        for (key, prev) in &self.0 {
            match prev {
                Some(value) => unsafe { std::env::set_var(key, value) },
                None => unsafe { std::env::remove_var(key) },
            }
        }
    }
}

fn decode_paletted_blocks(buf: &[u8], pos: &mut usize) -> Vec<u32> {
    let bits = buf[*pos] as u32;
    *pos += 1;
    let mut out = Vec::with_capacity(SECTION_VOLUME);
    if bits == 0 {
        let id = read_varint(buf, pos).expect("single value palette id") as u32;
        out.resize(SECTION_VOLUME, id);
        return out;
    }
    let palette: Vec<u32> = if bits == 16 {
        Vec::new()
    } else {
        let len = read_varint(buf, pos).expect("palette length") as usize;
        (0..len)
            .map(|_| read_varint(buf, pos).expect("palette entry") as u32)
            .collect()
    };
    let per_long = 64 / bits;
    let mask = if bits == 64 { u64::MAX } else { (1u64 << bits) - 1 };
    let words = SECTION_VOLUME.div_ceil(per_long as usize);
    for _ in 0..words {
        let word = u64::from_be_bytes(buf[*pos..*pos + 8].try_into().expect("packed long"));
        *pos += 8;
        for k in 0..per_long as usize {
            let index = ((word >> (k as u32 * bits)) & mask) as usize;
            let id = if bits == 16 {
                index as u32
            } else {
                palette[index]
            };
            out.push(id);
        }
    }
    out.truncate(SECTION_VOLUME);
    out
}

fn skip_paletted_biomes(buf: &[u8], pos: &mut usize) {
    let bits = buf[*pos] as u32;
    *pos += 1;
    if bits == 0 {
        let _ = read_varint(buf, pos).expect("single biome id");
        return;
    }
    if bits == 7 {
        // 26.4.1 生物群系 Global 策略（>8 distinct 时线格式 7 bits，无调色板前缀）。
        let words = SECTION_VOLUME.div_ceil((64 / bits) as usize);
        *pos += words * 8;
        return;
    }
    let len = read_varint(buf, pos).expect("biome palette length") as usize;
    for _ in 0..len {
        let _ = read_varint(buf, pos).expect("biome palette entry");
    }
    let words = SECTION_VOLUME.div_ceil((64 / bits) as usize);
    *pos += words * 8;
}

/// 按官方 779 `ClientboundLevelChunkWithLightPacket` 口径解码区块载荷，
/// 返回 `(chunk_x, chunk_z, 每 section 非空气方块数, 载荷内非空气总数)`。
pub fn decode_level_chunk(payload: &[u8]) -> (i32, i32, Vec<usize>, usize) {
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
    let mut per_section = Vec::with_capacity(SECTION_COUNT);
    while pos < sections_end {
        let non_air = u16::from_be_bytes(payload[pos..pos + 2].try_into().expect("non_air"));
        let _fluid = u16::from_be_bytes(payload[pos + 2..pos + 4].try_into().expect("fluid"));
        pos += 4;
        let blocks = decode_paletted_blocks(payload, &mut pos);
        skip_paletted_biomes(payload, &mut pos);
        let counted = blocks.iter().filter(|&&id| id != AIR_STATE_ID).count();
        assert_eq!(
            counted, non_air as usize,
            "section nonEmptyBlockCount mismatch at ({cx}, {cz})"
        );
        per_section.push(counted);
    }
    assert_eq!(
        pos, sections_end,
        "sections byte length mismatch at ({cx}, {cz})"
    );
    let total = per_section.iter().sum();
    (cx, cz, per_section, total)
}

fn vanilla_source() -> Arc<VanillaChunkSource> {
    Arc::new(VanillaChunkSource::new(WorldConfig::default()))
}

fn assert_full_terrain(label: &str, source: &VanillaChunkSource, cx: i32, cz: i32) -> usize {
    let registry = Registry::get();
    let nbt = source
        .generate_chunk_in("minecraft:overworld", cx, cz)
        .unwrap_or_else(|err| panic!("{label} generate_chunk_in({cx}, {cz}) failed: {err}"));
    let data = ChunkData::from_nbt(&nbt, registry)
        .unwrap_or_else(|err| panic!("{label} from_nbt({cx}, {cz}) failed: {err}"));
    assert_eq!((data.x, data.z), (cx, cz), "{label} xPos/zPos mismatch");
    let nbt_non_air = data
        .blocks
        .iter()
        .filter(|&&id| id != AIR_STATE_ID)
        .count();
    let payload = data.level_chunk_with_light_payload();
    if let Ok(dir) = std::env::var("QEXED_PLAY_WORLD_DUMP_DIR") {
        let path = std::path::PathBuf::from(dir)
            .join(format!("level_chunk_with_light_far_{cx}_{cz}.bin"));
        std::fs::write(path, &payload).expect("dump level_chunk_with_light payload");
    }
    let (px, pz, per_section, payload_non_air) = decode_level_chunk(&payload);
    assert_eq!((px, pz), (cx, cz), "{label} payload coords mismatch");
    assert_eq!(
        payload_non_air, nbt_non_air,
        "{label} 779 payload lost blocks vs NBT at ({cx}, {cz})"
    );
    assert!(
        payload_non_air > 1000,
        "{label} ({cx}, {cz}) has only {payload_non_air} non-air blocks, expected > 1000 (NBT={nbt_non_air})"
    );
    assert_eq!(per_section.len(), SECTION_COUNT);
    let nonempty_sections = per_section.iter().filter(|&&n| n > 0).count();
    assert!(
        nonempty_sections >= 8,
        "{label} ({cx}, {cz}) has only {nonempty_sections} non-empty sections: {per_section:?}"
    );
    let max_distinct = data
        .blocks
        .chunks(SECTION_VOLUME)
        .map(|sec| {
            let mut v = sec.to_vec();
            v.sort_unstable();
            v.dedup();
            v.len()
        })
        .max()
        .unwrap_or(0);
    assert!(
        max_distinct > 0,
        "no distinct blocks in ({cx}, {cz})"
    );
    payload_non_air
}

#[test]
fn far_chunk_nbt_and_779_payload_have_full_terrain() {
    let _env_lock = EDITOR_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let source = vanilla_source();
    let origin = assert_full_terrain("origin", &source, 0, 0);
    for (cx, cz) in [(714, 7), (713, 7), (714, 6), (715, 8), (714, -2), (-70455, -35)] {
        let count = assert_full_terrain("far", &source, cx, cz);
        assert!(
            count > 1000,
            "far chunk ({cx}, {cz}) count {count} too small vs origin {origin}"
        );
    }
}

/// 复现实测故障：主世界 `.mca` 中存在历史 void 空区块（如测试世界编辑器落盘的
/// 仅 2 个玩家方块区块）时，走到该坐标必须重新生成完整原版地形，而非下发空区块。
#[test]
fn saved_void_chunk_in_overworld_is_regenerated_on_stream() {
    let _env_lock = EDITOR_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let registry = Registry::get();
    let save_dir = std::env::temp_dir().join(format!(
        "qexed_empty_chunk_stream_save_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&save_dir);
    std::fs::create_dir_all(&save_dir).expect("create save dir");

    let (cx, cz) = (714, 7);
    let stone = registry.block_state_id("minecraft:stone").unwrap();
    let mut void_chunk = ChunkData::void(cx, cz, registry);
    assert!(void_chunk.set_block(5, -22, 11, stone));
    assert!(void_chunk.set_block(6, -22, 11, stone));
    let bytes = void_chunk.to_nbt_bytes(registry).expect("encode void chunk");
    let region = qexed_world::region::region_path(
        &qexed_play_world::dimension::region_dir(&save_dir, "minecraft:overworld"),
        cx,
        cz,
    );
    qexed_world::region::write_chunk(&region, cx.rem_euclid(32), cz.rem_euclid(32), &bytes)
        .expect("write void chunk to .mca");

    let source = vanilla_source();
    let core = CoreSdk::new();
    core.install_chunk(
        &PluginId::new("qexed.world.vanilla.test"),
        source.clone() as Arc<dyn ChunkSource>,
        EngineMode::Compatibility,
    );
    assert!(
        std::env::var_os("QEXED_TEST_WORLD_EDITOR").is_none(),
        "test world editor env must be unset"
    );
    let world = PlayWorld::with_save_dir(core, 1, Some(save_dir.clone()));
    let _ = world.spawn_frames();
    let frames = world.update_center(cx, cz);
    let mut received = Vec::new();
    for (name, payload) in &frames {
        if *name == PACKET_LEVEL_CHUNK_WITH_LIGHT {
            received.push(decode_level_chunk(payload));
        }
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while world.pending_count() > 0 || world.ready_len() > 0 {
        assert!(
            std::time::Instant::now() < deadline,
            "background chunk streaming timed out"
        );
        for (name, payload) in world.poll_ready() {
            if name == PACKET_LEVEL_CHUNK_WITH_LIGHT {
                received.push(decode_level_chunk(&payload));
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let center_entries: Vec<_> = received
        .iter()
        .filter(|&&(x, z, _, _)| (x, z) == (cx, cz))
        .collect();
    let min_center = center_entries.iter().map(|e| e.3).min().unwrap_or(0);
    assert!(
        center_entries.len() == 1 && min_center > 1000,
        "saved void chunk ({cx}, {cz}) streamed entries={} counts={:?} (expected one full terrain chunk > 1000 non-air)",
        center_entries.len(),
        center_entries.iter().map(|e| e.3).collect::<Vec<_>>()
    );
    let _ = std::fs::remove_dir_all(&save_dir);
}

#[test]
fn from_nbt_matches_qexed_world_chunk_blocks_at_far_coords() {
    let _env_lock = EDITOR_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let data = qexed_world::data::VanillaData::bundled().expect("bundled vanilla data");
    let parsed = qexed_world::density::ParsedDensityFunctions::load(&data)
        .expect("parsed density functions");
    let mut world = qexed_world::World::new(&data, &parsed, 12345, "minecraft:normal", "minecraft:overworld")
        .expect("vanilla world");
    let chunk = world.generate_chunk(714, 7).expect("generate far chunk");
    let nbt = qexed_world::chunk::nbt::chunk_to_nbt(&data, &chunk);
    let bytes = qexed_nbt::to_vec_canonical("", &nbt).expect("encode chunk NBT");
    let decoded = ChunkData::from_nbt(&bytes, Registry::get()).expect("decode chunk NBT");
    assert_eq!((decoded.x, decoded.z), (714, 7));
    for (sec_idx, section) in chunk.sections.iter().enumerate() {
        let base = sec_idx * SECTION_VOLUME;
        for (i, &expected) in section.iter().enumerate() {
            assert_eq!(
                decoded.blocks[base + i], expected,
                "block state mismatch at section {sec_idx} index {i} in (714, 7)"
            );
        }
    }
}

#[test]
fn play_world_streams_far_center_full_chunks() {
    let _env_lock = EDITOR_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let source = vanilla_source();
    let core = CoreSdk::new();
    core.install_chunk(
        &PluginId::new("qexed.world.vanilla.test"),
        source.clone() as Arc<dyn ChunkSource>,
        EngineMode::Compatibility,
    );
    let world = PlayWorld::with_view_radius(core, 2);
    let spawn = world.spawn_frames();
    let spawn_chunks = spawn
        .iter()
        .filter(|(name, _)| *name == PACKET_LEVEL_CHUNK_WITH_LIGHT)
        .count();
    assert_eq!(spawn_chunks, 1, "spawn radius 2 sends center chunk only");

    let frames = world.update_center(714, 7);
    assert_eq!(world.center(), (714, 7));
    let mut received = Vec::new();
    for (name, payload) in &frames {
        if *name == PACKET_LEVEL_CHUNK_WITH_LIGHT {
            received.push(decode_level_chunk(payload));
        }
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while world.pending_count() > 0 || world.ready_len() > 0 {
        assert!(
            std::time::Instant::now() < deadline,
            "background chunk streaming timed out; pending={} ready={} received={}",
            world.pending_count(),
            world.ready_len(),
            received.len()
        );
        for (name, payload) in world.poll_ready() {
            if name == PACKET_LEVEL_CHUNK_WITH_LIGHT {
                received.push(decode_level_chunk(&payload));
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(
        received.len() >= 20,
        "expected 25 chunks around (714, 7), got {}",
        received.len()
    );
    let center = received
        .iter()
        .find(|&&(cx, cz, _, _)| (cx, cz) == (714, 7))
        .expect("center chunk (714, 7) must be streamed");
    assert!(
        center.3 > 1000,
        "streamed center chunk (714, 7) has only {} non-air blocks",
        center.3
    );
    let total_non_air: usize = received.iter().map(|entry| entry.3).sum();
    assert!(
        total_non_air > 20_000,
        "streamed chunks around (714, 7) have only {total_non_air} non-air blocks across {} chunks",
        received.len()
    );
    let _ = (MIN_Y, CHUNK_HEIGHT);
}

/// 端到端回归：`QEXED_TEST_WORLD_EDITOR=1` 启动 → 编辑空白区块并落盘 →
/// 关闭调试模式 → 同一存档正式进服，断言正式主世界仍是完整原版地形。
/// 覆盖用户实测触发链：调试 void 区块不得写入正式 `world/region/r.x.z.mca`。
#[test]
fn debug_editor_void_edits_never_pollute_production_save() {
    let _env_lock = EDITOR_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let root = std::env::temp_dir().join(format!(
        "qexed_debug_editor_isolation_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let save_dir = root.join("world");
    let debug_root = root.join("world_debug_editor");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&save_dir).expect("create official save dir");

    let _env = EnvRestore::override_vars(&[
        ("QEXED_TEST_WORLD_EDITOR", "1"),
        ("QEXED_PLAY_SAVE_DIR", save_dir.to_string_lossy().as_ref()),
        ("QEXED_PLAY_VIEW_RADIUS", "0"),
        ("QEXED_PLAY_PERSIST_INTERVAL_SECS", "3600"),
        ("QEXED_PLAY_CHUNK_WORKERS", "1"),
    ]);
    EnvRestore::remove("QEXED_ROOT");

    let source = vanilla_source();
    let core = CoreSdk::new();
    core.install_chunk(
        &PluginId::new("qexed.world.vanilla.editor.isolation.test"),
        source.clone() as Arc<dyn ChunkSource>,
        EngineMode::Compatibility,
    );
    let registry = Registry::get();
    let stone = registry.block_state_id("minecraft:stone").unwrap();

    // 1) 调试模式：与 `PlayWorldPlugin::on_register` 等价的构造 + void 区块注入。
    let editor = PlayWorld::new(core.clone());
    assert_eq!(
        editor.save_dir(),
        Some(debug_root.as_path()),
        "editor mode must redirect save_dir to isolated debug root"
    );
    editor.set_chunk_source(Some(Arc::new(|dimension, cx, cz| {
        let _ = dimension;
        let registry = Registry::get();
        Ok(Some(
            ChunkData::void(cx, cz, registry)
                .to_nbt_bytes(registry)
                .unwrap_or_default(),
        ))
    })));
    editor.chunk_in(OVERWORLD, 0, 0).expect("editor chunk_in");
    assert_eq!(
        editor.get_block_in(OVERWORLD, 5, -22, 11),
        Some(AIR_STATE_ID),
        "editor mode must start from a blank overworld chunk"
    );
    // 2) 玩家在空白区块放置少量方块并刷盘。
    assert_eq!(
        editor.set_block_in(OVERWORLD, 5, -22, 11, stone),
        Some(AIR_STATE_ID)
    );
    assert_eq!(editor.flush_dirty_chunks(), 1, "editor chunk must flush");
    drop(editor);

    let official_region = qexed_world::region::region_path(
        &qexed_play_world::dimension::region_dir(&save_dir, OVERWORLD),
        0,
        0,
    );
    assert!(
        !official_region.exists(),
        "debug editor must never write {} into the official save",
        official_region.display()
    );
    let debug_region = qexed_world::region::region_path(
        &qexed_play_world::dimension::region_dir(&debug_root, OVERWORLD),
        0,
        0,
    );
    let debug_bytes = qexed_world::region::read_chunk(&debug_region, 0, 0)
        .expect("read debug .mca")
        .expect("debug .mca chunk must exist");
    let debug_chunk = ChunkData::from_nbt(&debug_bytes, registry).expect("decode debug chunk");
    assert!(!debug_chunk.has_vanilla_terrain());
    assert_eq!(debug_chunk.block(5, -22, 11), Some(stone));

    // 3) 关闭调试模式，同一正式存档进服：必须收到完整原版地形。
    EnvRestore::remove("QEXED_TEST_WORLD_EDITOR");
    let production = PlayWorld::new(core);
    assert_eq!(
        production.save_dir(),
        Some(save_dir.as_path()),
        "production mode must use the official save dir"
    );
    let uuid = uuid::Uuid::from_u128(0xDEB0_0000_0000_0001);
    let frames = production.spawn_frames_for(&uuid, "ProductionPlayer");
    let payload = frames
        .iter()
        .find(|(name, _)| *name == PACKET_LEVEL_CHUNK_WITH_LIGHT)
        .map(|(_, payload)| payload.as_slice())
        .expect("production spawn must send level chunk");
    let (px, pz, _, total) = decode_level_chunk(payload);
    assert_eq!((px, pz), (0, 0));
    assert!(
        total > 1000,
        "production overworld (0, 0) received only {total} non-air blocks after debug editor run"
    );
    // 正式世界编辑触发落盘后，正式 `.mca` 中仍为完整地形。
    assert_eq!(production.set_block(8, 300, 8, stone), Some(AIR_STATE_ID));
    assert_eq!(production.flush_dirty_chunks(), 1);
    let official_bytes = qexed_world::region::read_chunk(&official_region, 0, 0)
        .expect("read official .mca")
        .expect("official .mca chunk must exist");
    let official_chunk = ChunkData::from_nbt(&official_bytes, registry).expect("decode official");
    assert!(
        official_chunk.has_vanilla_terrain() && official_chunk.has_valid_client_heightmaps(),
        "official .mca must contain full vanilla terrain, not a void platform"
    );
    drop(production);
    let _ = std::fs::remove_dir_all(&root);
}
