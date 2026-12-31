//! 微型世界插件集选择器与区块卸载前后世界观察测试。
//!
//! 验证：
//! 1. 默认启用全部测试集插件，可按 ID 选择「不启用」；
//! 2. 禁用 `main_player` / `world_tick` / `void_chunks` 的真实行为差异；
//! 3. `unload_chunk_roundtrip` 对比区块卸载前、卸载后、重载后的世界状态与 `forget_level_chunk` 帧。

use qexed_play_world::micro_plugins::{MicroPluginSet, MicroTestPlugin, TEST_PLUGIN_IDS};
use qexed_play_world::micro_world::MicroWorld;
use qexed_play_world::micro_players::use_item_on_body;
use qexed_play_world::codec::SERVERBOUND_USE_ITEM_ON;

fn temp_save_dir(name: &str) -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "qexed_micro_plugins_{}_{}_{}",
        name,
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn default_plugin_set_enables_all_and_opt_out_disables_only_selected() {
    let world = MicroWorld::with_plugins(MicroPluginSet::default());
    assert_eq!(world.plugin_set().enabled_plugins().len(), TEST_PLUGIN_IDS.len());
    assert!(world.has_main_player());
    assert!(world.plugin_set().is_enabled(MicroTestPlugin::VoidChunks));
    assert!(world.plugin_set().is_enabled(MicroTestPlugin::ChunkStreaming));
    assert!(world.plugin_set().is_enabled(MicroTestPlugin::WorldTick));

    let no_void = MicroWorld::with_plugins(MicroPluginSet::without([
        "qexed.test.void_chunks",
    ]));
    assert!(!no_void.plugin_set().is_enabled(MicroTestPlugin::VoidChunks));
    assert_eq!(no_void.plugin_set().disabled_plugins(), vec![MicroTestPlugin::VoidChunks]);
}

#[test]
fn disabling_main_player_requires_virtual_player_packets() {
    let world = MicroWorld::with_plugins(MicroPluginSet::without([
        "qexed.test.main_player",
    ]));
    assert!(!world.has_main_player());
    let frames = world.place((0, 0, 0), 1, (0.5, 1.0, 0.5), "minecraft:stone");
    assert!(frames.is_empty(), "place without main player must not act");

    // 虚拟玩家仍可自造包驱动真实世界。
    let alice = world.spawn_player("Alice");
    world.set_selected_slot_item_by(&alice, "minecraft:stone");
    world.load_chunk(0, 0);
    let frames = world.send_packet(
        &alice,
        SERVERBOUND_USE_ITEM_ON,
        &use_item_on_body((0, 0, 0), 1, (0.5, 1.0, 0.5), 1),
    );
    assert!(
        qexed_play_world::micro_world::frames::block_updates(&frames)
            .iter()
            .any(|(x, y, z, name)| (*x, *y, *z) == (0, 1, 0) && name.starts_with("minecraft:stone")),
        "virtual player placement must work without default main player"
    );
}

#[test]
fn disabling_chunk_streaming_omits_forget_frames_on_unload() {
    let world = MicroWorld::with_plugins(MicroPluginSet::without([
        "qexed.test.chunk_streaming",
    ]));
    world.load_chunk(0, 0);
    assert!(world.set_block(0, 0, 0, "minecraft:stone"));
    let report = world.unload_chunk_roundtrip(0, 0);
    assert!(report.unloaded);
    assert!(!report.forgot(0, 0), "disabled chunk streaming must not emit forget_level_chunk");
    assert!(report.after_reload.is_empty(), "in-memory world without save_dir regenerates void chunk");
}

#[test]
fn disabling_world_tick_makes_tick_noop() {
    let world = MicroWorld::with_plugins(MicroPluginSet::without([
        "qexed.test.world_tick",
    ]));
    world.set_block(0, 0, 0, "minecraft:stone");
    assert!(world.ticks(3).is_empty());
}

#[test]
fn manual_tick_stream_20_ticks_within_5ms() {
    let world = MicroWorld::with_plugins(MicroPluginSet::all());
    world.load_chunk(0, 0);
    world.set_block(0, 0, 0, "minecraft:stone");
    let alice = world.spawn_player("Alice");
    world.move_player(&alice, 8.5, 64.0, 8.5, 0.0, 0.0, true);

    let mut stream = world.tick_stream();
    // 预热首帧的区块流送/会话初始化一次性成本，再测稳定手动驱动。
    let _ = stream.advance_20();
    assert_eq!(stream.ticks_driven(), 20);

    let mut samples = Vec::new();
    for _ in 0..7 {
        let start = std::time::Instant::now();
        let frames = stream.advance_20();
        samples.push(start.elapsed());
        assert_eq!(stream.ticks_driven() % 20, 0);
        let _ = frames;
    }
    samples.sort();
    let median = samples[samples.len() / 2];
    let max = samples[samples.len() - 1];
    assert!(
        median <= std::time::Duration::from_millis(5),
        "manual 20-tick stream median {median:?} (max {max:?}) exceeded 5ms budget"
    );

    // 流模式逐 tick 交付：20 次回调且 tick 序号连续递增。
    let before = stream.ticks_driven();
    let mut seen = Vec::new();
    stream.drive(20, |tick, frames| {
        seen.push((tick - before, frames.is_empty()));
    });
    assert_eq!(seen.len(), 20);
    assert_eq!(seen[0].0, 1);
    assert_eq!(seen[19].0, 20);
    assert_eq!(stream.ticks_driven(), before + 20);
}

#[test]
fn unload_roundtrip_without_save_dir_regenerates_void_chunk_and_forgets_it() {
    let world = MicroWorld::with_plugins(MicroPluginSet::all());
    world.load_chunk(0, 0);
    assert!(world.set_block(0, 0, 0, "minecraft:stone"));

    let report = world.unload_chunk_roundtrip(0, 0);
    assert!(report.unloaded);
    assert!(report.reloaded);
    assert!(report.before.iter().any(|(x, y, z, n)| (*x, *y, *z) == (0, 0, 0) && n == "minecraft:stone"));
    assert!(report.after_unload.is_empty(), "unloaded chunk must have no cached state");
    assert!(report.after_reload.is_empty(), "void source regenerates empty chunk without save_dir");
    assert!(!report.preserved());
    assert!(report.forgot(0, 0), "chunk streaming plugin must emit forget_level_chunk");
}

#[test]
fn unload_roundtrip_with_save_dir_preserves_edits() {
    let dir = temp_save_dir("persist");
    let world = MicroWorld::with_plugins_and_save_dir(MicroPluginSet::all(), 0, Some(dir.clone()));
    world.load_chunk(0, 0);
    assert!(world.set_block(0, 0, 0, "minecraft:stone"));
    // 确保标脏区块在卸载前已落盘路径可用（persist_chunk_now 在 unload 中调用）。
    let report = world.unload_chunk_roundtrip(0, 0);
    assert!(report.unloaded);
    assert!(report.reloaded);
    assert!(
        report.before.iter().any(|(x, y, z, n)| (*x, *y, *z) == (0, 0, 0) && n == "minecraft:stone"),
        "before={:?}",
        report.before
    );
    assert!(report.after_unload.is_empty());
    assert!(
        report.preserved(),
        "save_dir must restore edits after unload/reload; before={:?} after_reload={:?}",
        report.before,
        report.after_reload
    );
    let _ = std::fs::remove_dir_all(&dir);
}
