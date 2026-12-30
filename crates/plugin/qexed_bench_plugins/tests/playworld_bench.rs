//! 真实 PlayWorld 基准工具的轻量不变量集成测试（小参数，秒级完成）。

use qexed_bench_plugins::playworld_bench::fast_chunk::{ChunkVariant, chunk_nbt};
use qexed_bench_plugins::playworld_bench::options::Options;
use qexed_bench_plugins::playworld_bench::report::base_meta;
use qexed_bench_plugins::playworld_bench::scenarios;
use qexed_play_world::{ChunkData, Registry, external_bridge};

fn opts() -> Options {
    Options {
        scenarios: vec!["all".into()],
        players: vec![2],
        players_set: true,
        entities: vec![4],
        entities_set: true,
        chunks: vec![2],
        chunks_set: true,
        ticks: 5,
        ticks_set: true,
        edits: 12,
        count: 8,
        iterations: 3,
        warmup: 1,
        view_radius: 1,
        view_radius_set: true,
        latency_ms: 0,
        error_every: 0,
        vanilla: false,
        spread: false,
        workers: 1,
        cold_start: false,
        json: true,
        strict: true,
        out: None,
        seed: 12345,
        argv: vec!["playworld_bench_test".into()],
    }
}

#[test]
fn fast_chunk_variants_are_valid_and_deterministic() {
    let registry = Registry::get();
    let water = registry
        .block_state_id("minecraft:water[level=0]")
        .expect("water state");
    for variant in ChunkVariant::ALL {
        let nbt = chunk_nbt(1, 2, variant).expect("valid chunk NBT");
        let data = ChunkData::from_nbt(&nbt, registry).expect("decode chunk NBT");
        let first = data.level_chunk_with_light_payload();
        let second = data.level_chunk_with_light_payload();
        assert_eq!(first, second, "deterministic encoding for {variant:?}");
        assert!(!first.is_empty());
        let has_fluid = data.blocks.iter().any(|&b| registry.is_fluid(b));
        assert_eq!(has_fluid, variant == ChunkVariant::Fluid, "fluid for {variant:?}");
        if variant == ChunkVariant::Fluid {
            assert!(data.blocks.contains(&water));
        }
    }
}

#[test]
fn playworld_bench_scenarios_hold_count_invariants() {
    external_bridge::uninstall();
    let opt = opts();
    let meta = base_meta(opt.seed, &opt.argv);
    let reports = scenarios::chunk_encode(&opt, &meta).expect("chunk-encode");
    assert_eq!(reports.len(), 1);
    assert!(reports[0].pass, "{}", reports[0].json_line());
    assert!(serde_json::from_str::<serde_json::Value>(&reports[0].json_line()).is_ok());
    assert!(reports[0].counters["golden_match"].as_bool().unwrap_or(false));

    let reports = scenarios::chunk_stream(&opt, &meta).expect("chunk-stream");
    assert_eq!(reports.len(), 1);
    assert!(reports[0].pass, "{}", reports[0].json_line());
    assert_eq!(
        reports[0].counters["generated"].as_u64(),
        reports[0].counters["unique_needed"].as_u64()
    );

    let reports = scenarios::block_edit_persist(&opt, &meta).expect("block-edit-persist");
    assert_eq!(reports.len(), 1);
    assert!(reports[0].pass, "{}", reports[0].json_line());
    assert_eq!(reports[0].counters["reload_mismatches"].as_u64(), Some(0));

    let reports = scenarios::play_tick(&opt, &meta).expect("play-tick");
    assert_eq!(reports.len(), 1);
    assert!(reports[0].pass, "{}", reports[0].json_line());

    let reports = scenarios::entity_sync(&opt, &meta).expect("entity-sync");
    assert_eq!(reports.len(), 1);
    assert!(reports[0].pass, "{}", reports[0].json_line());
    assert_eq!(
        reports[0].counters["teleport_duplicates_per_player_tick"].as_u64(),
        Some(0)
    );

    let reports = scenarios::external_bridge_bench(&opt, &meta).expect("external-bridge");
    assert_eq!(reports.len(), 1);
    assert!(reports[0].pass, "{}", reports[0].json_line());
    assert_eq!(
        reports[0].counters["rpc_calls"].as_u64(),
        reports[0].counters["expected_rpc_calls"].as_u64()
    );
    assert!(!external_bridge::has_sink());
}

#[test]
fn play_tick_parallel_workers_preserve_invariants() {
    external_bridge::uninstall();
    let mut opt = opts();
    opt.players = vec![4];
    opt.ticks = 5;
    opt.spread = true;
    opt.workers = 4;
    let meta = base_meta(opt.seed, &opt.argv);
    let reports = scenarios::play_tick(&opt, &meta).expect("parallel play-tick");
    assert_eq!(reports.len(), 1);
    assert!(reports[0].invariants_ok, "{}", reports[0].json_line());
    let counters = &reports[0].counters;
    assert_eq!(counters["sent_chunks_ok"].as_bool(), Some(true));
    assert_eq!(counters["moves"].as_u64(), Some(4));
    assert_eq!(counters["edits"].as_u64(), Some(4));
}
