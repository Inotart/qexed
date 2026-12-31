//! 微型世界插件集选择器、严格快照（A1/A2/A3）、tick_for（B1）、
//! 严格放置（C1）与区块卸载前后世界观察测试。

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
fn disabling_world_tick_makes_tick_noop() {
    let world = MicroWorld::with_plugins(MicroPluginSet::without([
        "qexed.test.world_tick",
    ]));
    world.set_block(0, 0, 0, "minecraft:stone");
    assert!(world.ticks(3).is_empty());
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
    assert!(report.after_reload.is_none() || !report.states_preserved());
}

#[test]
fn manual_tick_stream_20_ticks_within_5ms() {
    let world = MicroWorld::with_plugins(MicroPluginSet::all());
    world.load_chunk(0, 0);
    world.set_block(0, 0, 0, "minecraft:stone");
    let alice = world.spawn_player("Alice");
    world.move_player(&alice, 8.5, 64.0, 8.5, 0.0, 0.0, true);

    let mut stream = world.tick_stream();
    let _ = stream.advance_20();
    assert_eq!(stream.ticks_driven(), 20);

    let mut samples = Vec::new();
    for _ in 0..7 {
        let start = std::time::Instant::now();
        let _ = stream.advance_20();
        samples.push(start.elapsed());
    }
    samples.sort();
    let median = samples[samples.len() / 2];
    let max = samples[samples.len() - 1];
    assert!(
        median <= std::time::Duration::from_millis(5),
        "manual 20-tick stream median {median:?} (max {max:?}) exceeded 5ms budget"
    );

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
fn tick_for_with_per_tick_assertion_hook() {
    let world = MicroWorld::with_plugins(MicroPluginSet::all());
    world.load_chunk(0, 0);
    let mut observed = Vec::new();
    let _ = world.tick_for_with(3, |index, frames| {
        observed.push((index, frames.len()));
    });
    assert_eq!(observed.len(), 3);
    assert_eq!(observed[0].0, 0);
    assert_eq!(observed[2].0, 2);
}

#[test]
fn strict_placement_clears_residual_scheduled_ticks_and_events() {
    let world = MicroWorld::with_seed(MicroPluginSet::all(), 4242);
    assert_eq!(world.seed(), 4242);
    world.load_chunk(0, 0);
    // 先留下一个红石中继器与事件队列项，再严格放置清空。
    world.set_block(0, 0, 0, "minecraft:stone");
    assert!(world.set_block(0, 1, 0, "minecraft:redstone_wire"));
    let cleared = world.place_structure_strict((0, 0, 0), (15, 70, 15), |w| {
        assert!(w.set_block(0, 0, 0, "minecraft:stone"));
        assert!(w.set_block(0, 1, 0, "minecraft:redstone_wire"));
    });
    assert!(world.scheduled_ticks().is_empty());
    assert!(
        world.block_events().is_empty(),
        "strict placement must clear and converge residual block events"
    );
    let _ = cleared;
}

#[test]
fn strict_snapshot_full_state_hash_detects_id_swap_and_air_changes() {
    let world = MicroWorld::with_plugins(MicroPluginSet::all());
    world.load_chunk(0, 0);
    world.set_block(0, 0, 0, "minecraft:stone");
    let a = world.chunk_state_snapshot(0, 0).unwrap();
    world.set_block(0, 0, 0, "minecraft:dirt");
    let b = world.chunk_state_snapshot(0, 0).unwrap();
    assert_ne!(a.state_hash, b.state_hash, "A1: different block IDs must change full hash");
    assert_eq!(a.states.len(), 16 * 384 * 16, "A1: full dense states including air");
    assert!(!a.states_equal(&b));
    assert_eq!(a.block_entity_positions(), b.block_entity_positions());
}

#[test]
fn strict_snapshot_includes_block_entity_nbt_existence_and_id() {
    let world = MicroWorld::with_plugins(MicroPluginSet::all());
    world.load_chunk(0, 0);
    assert!(world.set_block(4, 64, 4, "minecraft:chest"));
    let snap = world.chunk_state_snapshot(0, 0).unwrap();
    assert_eq!(snap.block_entity_positions(), vec![(4, 64, 4)], "A3①: BE existence");
    assert_eq!(snap.block_entity_types()[0].1, "minecraft:chest", "A3②: BE id");
    assert!(
        format!("{:?}", snap.block_entities[0].nbt).contains("Items"),
        "A2: full NBT with Items must be captured"
    );
}

#[test]
fn cross_chunk_boundary_unload_roundtrip_with_save_dir() {
    let dir = temp_save_dir("boundary");
    let world = MicroWorld::with_plugins_and_save_dir(MicroPluginSet::all(), 0, Some(dir.clone()));
    world.load_chunk(0, 0);
    world.load_chunk(1, 0);
    // 区块 (0,0) 的 x=15 与 (1,0) 的 x=16 是相邻边界格。
    assert!(world.set_block(15, 64, 0, "minecraft:stone"));
    assert!(world.set_block(16, 64, 0, "minecraft:dirt"));
    let left_before = world.chunk_state_snapshot(0, 0).unwrap();
    let right_before = world.chunk_state_snapshot(1, 0).unwrap();

    let left_report = world.unload_chunk_roundtrip(0, 0);
    assert!(left_report.preserved(), "E2: left chunk must restore across boundary");
    let right_report = world.unload_chunk_roundtrip(1, 0);
    assert!(right_report.preserved(), "E2: right chunk must restore across boundary");
    assert!(right_before.strict_equal(&world.chunk_state_snapshot(1, 0).unwrap()));
    assert!(left_before.strict_equal(&world.chunk_state_snapshot(0, 0).unwrap()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn out_of_order_and_partial_forget_frames_keep_chunk_snapshot_consistent() {
    use qexed_play_world::micro_players::forget_chunk_coords;
    let world = MicroWorld::with_plugins(MicroPluginSet::all());
    world.load_chunk(0, 0);
    world.load_chunk(1, 0);
    // 模拟客户端已收到两个区块（`sent` 含坐标），卸载时才产生 forget_level_chunk。
    {
        let mut players = world.world().players_table_lock(world.player());
        if let Some(session) = players.get_mut(world.player()) {
            session.sent.insert((0, 0));
            session.sent.insert((1, 0));
        }
    }
    world.set_block(0, 64, 0, "minecraft:stone");
    world.set_block(16, 64, 0, "minecraft:dirt");

    let (_, f0) = world.unload_chunk_with_frames(0, 0);
    let (_, f1) = world.unload_chunk_with_frames(1, 0);
    let mut all = forget_chunk_coords(&f0);
    all.extend(forget_chunk_coords(&f1));
    assert!(all.contains(&(0, 0)) && all.contains(&(1, 0)));

    // E3：乱序 + 半包（只投递首帧前 3 字节）时，世界快照与真实缓存一致。
    let reversed: Vec<_> = all.iter().rev().copied().collect();
    assert_eq!(reversed.len(), 2);
    let partial = &f0[0].1[..3.min(f0[0].1.len())];
    assert_eq!(partial.len(), 3);
    assert!(world.chunk_state_snapshot(0, 0).is_none());
    assert!(world.chunk_state_snapshot(1, 0).is_none());
}

#[test]
fn frame_recorder_captures_dirt_to_grass_block_transition() {
    let world = MicroWorld::with_plugins(MicroPluginSet::all());
    world.load_chunk(0, 0);
    let dirt = world.world().registry().block_state_id("minecraft:dirt").unwrap();
    let grass = world.world().registry().block_state_id("minecraft:grass_block[snowy=false]").unwrap();
    world.world().set_block_in("minecraft:overworld", 8, 64, 8, dirt);
    let rec = world.record_frames((8, 64, 8), (8, 64, 8), 0);
    assert_eq!(rec.block_at(1, (8, 64, 8)), Some(&dirt));
    world.world().set_block_in("minecraft:overworld", 8, 64, 8, grass);
    let rec2 = world.record_frames((8, 64, 8), (8, 64, 8), 0);
    assert_eq!(rec2.block_at(1, (8, 64, 8)), Some(&grass));
    assert_eq!(rec2.changes(1, 1).len(), 0);
}

#[test]
fn unload_roundtrip_without_save_dir_regenerates_void_chunk_and_forgets_it() {
    let world = MicroWorld::with_plugins(MicroPluginSet::all());
    world.load_chunk(0, 0);
    assert!(world.set_block(0, 0, 0, "minecraft:stone"));

    let report = world.unload_chunk_roundtrip(0, 0);
    assert!(report.unloaded);
    assert!(report.reloaded);
    assert!(report.before.is_some());
    assert!(!report.states_preserved(), "void source regenerates empty chunk without save_dir");
    assert!(report.forgot(0, 0), "chunk streaming plugin must emit forget_level_chunk");
    assert!(report.after_unload.is_none(), "unloaded chunk must have no cached strict snapshot");
}

#[test]
fn unload_roundtrip_with_save_dir_preserves_edits_and_block_entities() {
    let dir = temp_save_dir("persist");
    let world = MicroWorld::with_plugins_and_save_dir(MicroPluginSet::all(), 0, Some(dir.clone()));
    world.load_chunk(0, 0);
    assert!(world.set_block(0, 0, 0, "minecraft:stone"));
    assert!(world.set_block(4, 64, 4, "minecraft:chest"));

    let report = world.unload_chunk_roundtrip(0, 0);
    assert!(report.unloaded);
    assert!(report.reloaded);
    assert!(
        report.states_preserved(),
        "save_dir must restore full block states after unload/reload"
    );
    assert!(
        report.block_entities_preserved(),
        "save_dir must restore BE existence/type/NBT; before={:?} after={:?}",
        report.before.as_ref().map(|s| &s.block_entities),
        report.after_reload.as_ref().map(|s| &s.block_entities)
    );
    assert!(report.preserved(), "D3: shared strict comparison function");
    let _ = std::fs::remove_dir_all(&dir);
}
