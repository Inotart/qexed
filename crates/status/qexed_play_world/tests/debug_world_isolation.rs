//! 调试世界（QEXED_TEST_WORLD_EDITOR=1）与正式 PlayWorld 的隔离回归验证。
//!
//! 本文件只验证隔离边界，不改动生产代码：
//! - 进程内：`chunk_source` / `test_world_editor` / 调试棒发放是否严格按 PlayWorld 实例隔离；
//! - 磁盘上：编辑器模式与正式世界共用 `save_dir` 时是否会通过 `.mca` 与
//!   `playerdata/<uuid>.dat` 相互污染（两条 `#[ignore]` 用例复现真实隔离缺口，
//!   修复生产代码后去掉 ignore 即可作为回归门禁）。

use std::sync::Arc;
use uuid::Uuid;

use qexed_kernel::{ChunkSource, EngineMode, PluginId};
use qexed_play_world::codec::{
    PACKET_SYSTEM_CHAT, SERVERBOUND_CHAT_COMMAND, write_string, write_varint,
};
use qexed_play_world::{ChunkData, OVERWORLD, PlayWorld, Registry, world::ChunkSourceFn};
use qexed_sdk_core::CoreSdk;
use qexed_world_plugin::{VanillaChunkSource, WorldConfig};

const FAR_CHUNK: (i32, i32) = (714, 7);

fn vanilla_core() -> (CoreSdk, Arc<VanillaChunkSource>) {
    let source = Arc::new(VanillaChunkSource::new(WorldConfig::default()));
    let core = CoreSdk::new();
    core.install_chunk(
        &PluginId::new("qexed.world.vanilla.isolation.test"),
        source.clone() as Arc<dyn ChunkSource>,
        EngineMode::Compatibility,
    );
    (core, source)
}

/// 与 `qexed_play_plugin::PlayWorldPlugin::on_register` 在编辑器模式下注入的源等价。
fn editor_void_source() -> ChunkSourceFn {
    Arc::new(|_dimension, cx, cz| {
        let registry = Registry::get();
        Ok(Some(
            ChunkData::void(cx, cz, registry)
                .to_nbt_bytes(registry)
                .unwrap_or_default(),
        ))
    })
}

fn non_air_count(states: &[u32]) -> usize {
    states.iter().filter(|&&id| id != 0).count()
}

fn temp_save_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qexed_debug_world_isolation_{tag}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("create temp save dir");
    dir
}

fn chat_frame(text: &str) -> bytes::BytesMut {
    let mut cmd = Vec::new();
    write_string(&mut cmd, text);
    let mut frame = Vec::new();
    write_varint(&mut frame, SERVERBOUND_CHAT_COMMAND);
    frame.extend_from_slice(&cmd);
    bytes::BytesMut::from(&frame[..])
}

fn system_texts(frames: &[(&str, Vec<u8>)]) -> String {
    frames
        .iter()
        .filter(|(name, _)| *name == PACKET_SYSTEM_CHAT)
        .map(|(_, payload)| String::from_utf8_lossy(payload).to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn void_chunk_source_and_editor_flag_are_instance_scoped() {
    let (core, _) = vanilla_core();
    let editor = PlayWorld::with_view_radius(core.clone(), 0);
    editor.set_chunk_source(Some(editor_void_source()));
    editor.set_test_world_editor_mode_for_tests(true);
    let production = PlayWorld::with_view_radius(core, 0);

    editor
        .chunk_in(OVERWORLD, FAR_CHUNK.0, FAR_CHUNK.1)
        .expect("editor chunk_in");
    production
        .chunk_in(OVERWORLD, FAR_CHUNK.0, FAR_CHUNK.1)
        .expect("production chunk_in");

    let editor_chunk = editor
        .strict_chunk_snapshot_for_tests(OVERWORLD, FAR_CHUNK.0, FAR_CHUNK.1)
        .expect("editor snapshot");
    let production_chunk = production
        .strict_chunk_snapshot_for_tests(OVERWORLD, FAR_CHUNK.0, FAR_CHUNK.1)
        .expect("production snapshot");
    assert_eq!(
        non_air_count(&editor_chunk.states),
        0,
        "editor chunk_source must produce void terrain"
    );
    assert!(
        non_air_count(&production_chunk.states) > 1000,
        "editor chunk_source must not leak into a production PlayWorld"
    );
}

#[test]
fn normal_world_does_not_auto_grant_debug_stick_or_export() {
    let (core, _) = vanilla_core();
    let production = PlayWorld::with_view_radius(core, 0);
    let uuid = Uuid::from_u128(0xD3B0_0000_0000_0001);
    production.spawn_frames_for(&uuid, "NormalPlayer");

    let session = production
        .session_snapshot(&uuid)
        .expect("normal player session");
    let stick = Registry::get()
        .item_id("minecraft:debug_stick")
        .expect("debug_stick item id");
    assert_ne!(
        session.inventory.selected_stack().item,
        stick,
        "non-editor mode must not auto-grant debug_stick"
    );

    let frames = production.handle_inbound_for(&uuid, &chat_frame("/testworld_export clock"));
    assert!(
        system_texts(&frames).contains("仅在测试世界编辑器模式或 OP"),
        "non-OP /testworld_export must be refused outside editor mode"
    );
}

#[test]
#[ignore = "reproduces isolation gap: save_dir/.mca takes precedence over editor void chunk_source"]
fn editor_mode_must_not_load_production_mca_chunk() {
    let save_dir = temp_save_dir("mca");
    let (core, source) = vanilla_core();
    let nbt = source
        .generate_chunk_in(OVERWORLD, FAR_CHUNK.0, FAR_CHUNK.1)
        .expect("generate production chunk");
    let region = qexed_world::region::region_path(
        &qexed_play_world::dimension::region_dir(&save_dir, OVERWORLD),
        FAR_CHUNK.0,
        FAR_CHUNK.1,
    );
    qexed_world::region::write_chunk(
        &region,
        FAR_CHUNK.0.rem_euclid(32),
        FAR_CHUNK.1.rem_euclid(32),
        &nbt,
    )
    .expect("write production .mca chunk");

    let editor = PlayWorld::with_save_dir(core, 0, Some(save_dir.clone()));
    editor.set_chunk_source(Some(editor_void_source()));
    editor.set_test_world_editor_mode_for_tests(true);
    editor
        .chunk_in(OVERWORLD, FAR_CHUNK.0, FAR_CHUNK.1)
        .expect("editor chunk_in");

    let snapshot = editor
        .strict_chunk_snapshot_for_tests(OVERWORLD, FAR_CHUNK.0, FAR_CHUNK.1)
        .expect("editor snapshot");
    assert_eq!(
        non_air_count(&snapshot.states),
        0,
        "editor mode with QEXED_TEST_WORLD_EDITOR=1 must not load production .mca terrain"
    );
    let _ = std::fs::remove_dir_all(&save_dir);
}

#[test]
#[ignore = "reproduces isolation gap: editor writes playerdata/<uuid>.dat into shared save_dir"]
fn editor_playerdata_must_not_pollute_production_world() {
    let save_dir = temp_save_dir("playerdata");
    let (core, _) = vanilla_core();
    let uuid = Uuid::from_u128(0xD3B0_0000_0000_0002);

    let editor = PlayWorld::with_save_dir(core.clone(), 0, Some(save_dir.clone()));
    editor.set_chunk_source(Some(editor_void_source()));
    editor.set_test_world_editor_mode_for_tests(true);
    editor.spawn_frames_for(&uuid, "EditorTester");
    let stick = Registry::get()
        .item_id("minecraft:debug_stick")
        .expect("debug_stick item id");
    assert_eq!(
        editor
            .session_snapshot(&uuid)
            .expect("editor session")
            .inventory
            .selected_stack()
            .item,
        stick,
        "editor mode must grant debug_stick for this reproduction"
    );
    editor.on_exit(&uuid);

    assert!(
        save_dir.join("playerdata").join(format!("{uuid}.dat")).exists(),
        "editor must isolate its playerdata from the production save dir"
    );

    let production = PlayWorld::with_save_dir(core, 0, Some(save_dir.clone()));
    production.spawn_frames_for(&uuid, "RealPlayer");
    let session = production
        .session_snapshot(&uuid)
        .expect("production player session");
    assert_ne!(
        session.inventory.selected_stack().item,
        stick,
        "editor playerdata must not inject debug_stick into production player"
    );
    let _ = std::fs::remove_dir_all(&save_dir);
}

#[test]
#[ignore = "reproduces isolation gap: editor void chunk edits flush into shared region/r.x.z.mca"]
fn editor_void_chunk_must_not_overwrite_production_mca() {
    let save_dir = temp_save_dir("void_mca");
    let (core, _) = vanilla_core();
    let editor = PlayWorld::with_save_dir(core, 0, Some(save_dir.clone()));
    editor.set_chunk_source(Some(editor_void_source()));
    editor.set_test_world_editor_mode_for_tests(true);
    editor
        .chunk_in(OVERWORLD, FAR_CHUNK.0, FAR_CHUNK.1)
        .expect("editor chunk_in");

    let stone = Registry::get()
        .block_state_id("minecraft:stone")
        .expect("stone state id");
    assert!(editor
        .set_block(
            FAR_CHUNK.0 * 16 + 8,
            64,
            FAR_CHUNK.1 * 16 + 8,
            stone
        )
        .is_some());
    let flushed = editor.flush_dirty_chunks();
    assert_eq!(flushed, 0, "editor must not persist void chunks into shared .mca");
    let _ = std::fs::remove_dir_all(&save_dir);
}

#[test]
#[ignore = "reproduces isolation gap: production reads persisted editor void .mca and streams blank chunk"]
fn production_reads_persisted_editor_void_chunk() {
    let save_dir = temp_save_dir("void_readback");
    let registry = Registry::get();
    let stone = registry
        .block_state_id("minecraft:stone")
        .expect("stone state id");
    let mut void_chunk = ChunkData::void(FAR_CHUNK.0, FAR_CHUNK.1, registry);
    assert!(void_chunk.set_block(8, 64, 8, stone));
    let bytes = void_chunk
        .to_nbt_bytes(registry)
        .expect("encode editor void chunk");
    let region = qexed_world::region::region_path(
        &qexed_play_world::dimension::region_dir(&save_dir, OVERWORLD),
        FAR_CHUNK.0,
        FAR_CHUNK.1,
    );
    qexed_world::region::write_chunk(
        &region,
        FAR_CHUNK.0.rem_euclid(32),
        FAR_CHUNK.1.rem_euclid(32),
        &bytes,
    )
    .expect("write editor void chunk into .mca");

    let production = PlayWorld::with_save_dir(CoreSdk::default(), 0, Some(save_dir.clone()));
    let frames = production.spawn_frames();
    let chunk_frames = frames
        .iter()
        .filter(|(name, _)| *name == qexed_play_world::codec::PACKET_LEVEL_CHUNK_WITH_LIGHT)
        .count();
    assert_eq!(
        chunk_frames, 1,
        "production world must stream a full chunk from shared save dir, got {chunk_frames} frames"
    );
    let _ = std::fs::remove_dir_all(&save_dir);
}
