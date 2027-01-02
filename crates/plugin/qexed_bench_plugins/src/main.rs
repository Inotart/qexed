//! `qexed_bench`：Core SDK 批量基准工具（设计文档 §5.7/§8.3/§11）。
//!
//! 用法：
//! ```text
//! qexed_bench [all|zombies|furnaces|redstone|hot-events|registry|tick|empty-tick|plugin-call] [选项]
//!   选项：--count N  僵尸/热事件实体数（默认 10000）
//!         --ticks N  模拟 tick 数（默认 600）
//!         --active N 活跃熔炉数（默认 100000）
//!         --idle N   空闲熔炉数（默认 1000000）
//!         --regions N 红石区域数（默认 100，每区域 128 条计划刻）
//!         --entries N 自定义注册表条目数（默认 1000）
//!         --strict   按 smoke 门禁阈值检查（超限返回非零退出码）
//!         --json     输出 JSON 行（便于记录/回归对比）
//! ```
//!
//! 注意：`--strict` 使用保守的 smoke 门禁阈值，用于回归报警，不等同于设计文档 §5.7
//! 中在 8 核基准机上的 20 TPS / P99 ≤ 10ms 硬件验收目标。

use std::env;
use std::io::{self, Write};
use std::process;
use std::sync::Arc;
use std::time::Instant;

use qexed_bench_plugins::{
    DedupMiddleware, OptimizedSignalEngine, build_furnaces, build_region, build_zombies,
    furnace_manifest, redstone_manifest, register_builtins, run_furnace_ticks, run_zombie_ticks,
    zombie_manifest,
};
use qexed_kernel::{
    Capabilities, ChunkSource, EngineMode, EntityState, HotEventTable, Phase, PluginId, RawId,
    RegistrySnapshot, Scheduler, ServiceRegistry, SystemContext, SystemDescriptor,
};
use qexed_plugin::{PluginManager, StaticLoader};
use qexed_sdk_core::{
    BehaviorCtx, BlockEntityBatch, CommandBuffer, CoreSdk, RegistryEntry, RegistryKind,
    decode_entities_into, encode_entities_into,
};

struct Options {
    scenario: String,
    count: usize,
    ticks: u64,
    active: usize,
    idle: usize,
    regions: usize,
    entries: usize,
    strict: bool,
    json: bool,
}

impl Options {
    fn parse() -> Result<Self, String> {
        let args: Vec<String> = env::args().skip(1).collect();
        let mut options = Self {
            scenario: "all".to_string(),
            count: 10_000,
            ticks: 600,
            active: 100_000,
            idle: 1_000_000,
            regions: 100,
            entries: 1_000,
            strict: false,
            json: false,
        };
        let mut index = 0;
        while index < args.len() {
            let arg = args[index].as_str();
            match arg {
                "--strict" => options.strict = true,
                "--json" => options.json = true,
                "--count" | "--ticks" | "--active" | "--idle" | "--regions" | "--entries" => {
                    index += 1;
                    let value = args
                        .get(index)
                        .and_then(|raw| raw.parse::<usize>().ok())
                        .ok_or_else(|| format!("invalid value for {arg}"))?;
                    match arg {
                        "--count" => options.count = value,
                        "--ticks" => options.ticks = value as u64,
                        "--active" => options.active = value,
                        "--idle" => options.idle = value,
                        "--regions" => options.regions = value,
                        "--entries" => options.entries = value,
                        _ => unreachable!(),
                    }
                }
                _ if !arg.starts_with('-') => options.scenario = arg.to_string(),
                _ => return Err(format!("unknown option: {arg}")),
            }
            index += 1;
        }
        Ok(options)
    }
}

struct ScenarioResult {
    name: &'static str,
    elements: usize,
    ticks: u64,
    total_ms: f64,
    avg_ms: f64,
    p99_ms: f64,
    detail: String,
    strict_limit_ms: Option<f64>,
}

impl ScenarioResult {
    fn from_timings(
        name: &'static str,
        elements: usize,
        timings_ms: &[f64],
        detail: impl Into<String>,
        strict_limit_ms: Option<f64>,
    ) -> Self {
        let total_ms = timings_ms.iter().sum();
        let ticks = timings_ms.len() as u64;
        let avg_ms = if ticks == 0 { 0.0 } else { total_ms / ticks as f64 };
        let mut sorted = timings_ms.to_vec();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let p99 = sorted
            .get(((sorted.len().saturating_sub(1)) as f64 * 0.99).ceil() as usize)
            .copied()
            .unwrap_or(0.0);
        Self {
            name,
            elements,
            ticks,
            total_ms,
            avg_ms,
            p99_ms: p99,
            detail: detail.into(),
            strict_limit_ms,
        }
    }

    fn format_line(&self, json: bool) -> String {
        let pass = self
            .strict_limit_ms
            .is_none_or(|limit| self.p99_ms <= limit);
        if json {
            format!("{{\"scenario\":\"{}\",\"elements\":{},\"ticks\":{},\"total_ms\":{:.3},\"avg_ms\":{:.4},\"p99_ms\":{:.4},\"strict_limit_ms\":{},\"pass\":{},\"detail\":\"{}\"}}",
                self.name,
                self.elements,
                self.ticks,
                self.total_ms,
                self.avg_ms,
                self.p99_ms,
                self.strict_limit_ms
                    .map(|limit| format!("{limit:.3}"))
                    .unwrap_or_else(|| "null".to_string()),
                pass,
                self.detail)
        } else {
            format!("[{}] elements={} ticks={} total={:.2}ms avg={:.4}ms/tick p99={:.4}ms/tick {} {}",
                self.name,
                self.elements,
                self.ticks,
                self.total_ms,
                self.avg_ms,
                self.p99_ms,
                self.detail,
                if self.strict_limit_ms.is_some() {
                    if pass { "STRICT_OK" } else { "STRICT_FAIL" }
                } else {
                    ""
                })
        }
    }
}

/// 独立 CLI 的结构化输出直通标准流（无日志前缀），保持 `--json` 机器可解析。
fn emit_stdout(line: &str) {
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn emit_stderr(msg: &str) {
    let mut err = io::stderr().lock();
    let _ = writeln!(err, "{msg}");
    let _ = err.flush();
}

fn setup_manager() -> PluginManager {
    let loader = StaticLoader::new();
    register_builtins(&loader).expect("register builtins");
    let mut manager = PluginManager::new(std::env::temp_dir().join("qexed_bench_runtime"));
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&manager.shared().root().join("plugins")).clone();
    assert!(
        report.is_enabled(&zombie_manifest().id)
            && report.is_enabled(&furnace_manifest().id)
            && report.is_enabled(&redstone_manifest().id),
        "benchmark plugins failed to load: {:?}",
        report.failures
    );
    manager
}

fn bench_zombies(core: &CoreSdk, options: &Options) -> ScenarioResult {
    let mut entities = build_zombies(options.count);
    let mut timings = Vec::with_capacity(options.ticks as usize);
    let mut applied = 0;
    for _ in 0..options.ticks {
        let started = Instant::now();
        applied += run_zombie_ticks(core, 1, &mut entities);
        timings.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    let _ = applied;
    ScenarioResult::from_timings(
        "zombies",
        options.count,
        &timings,
        format!("abi={}B/entity", qexed_sdk_core::ENTITY_RECORD_SIZE),
        Some(150.0),
    )
}

fn bench_furnaces(core: &CoreSdk, options: &Options) -> ScenarioResult {
    let (mut states, local_batch) = build_furnaces(options.active, options.idle);
    let batch = Arc::new(local_batch);
    // 将带活跃位图的批处理器安装为 CoreSdk 当前处理器（模拟 FurnacePlugin 注册）。
    core.set_furnace_batch(
        &qexed_kernel::PluginId::new(furnace_manifest().id),
        batch.clone() as Arc<dyn BlockEntityBatch>,
    );
    let mut timings = Vec::with_capacity(options.ticks as usize);
    let mut processed = 0;
    let mut produced = 0;
    for _ in 0..options.ticks {
        let started = Instant::now();
        let stats = run_furnace_ticks(core, 1, &mut states);
        processed += stats.processed;
        produced += stats.produced;
        timings.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    ScenarioResult::from_timings(
        "furnaces",
        options.active + options.idle,
        &timings,
        format!(
            "processed={processed} produced={produced} active_now={} idle={}",
            batch.active_len(),
            options.idle
        ),
        Some(200.0),
    )
}

fn bench_redstone(core: &CoreSdk, options: &Options) -> ScenarioResult {
    // 先移除加载期插件的中间件/引擎，避免双层中间件掩盖去重统计。
    let redstone_id = qexed_kernel::PluginId::new(redstone_manifest().id);
    core.remove_plugin(&redstone_id);
    let middleware = Arc::new(DedupMiddleware::new(4096));
    let engine = Arc::new(OptimizedSignalEngine::default());
    core.add_redstone_middleware(&redstone_id, middleware.clone());
    core.switch_redstone_engine(
        &redstone_id,
        engine.clone(),
        qexed_kernel::EngineMode::Optimized,
    );
    let mut timings = Vec::with_capacity(options.ticks as usize);
    let mut signals = 0;
    for _ in 0..options.ticks {
        let mut region = build_region(options.regions * 128);
        let started = Instant::now();
        core.tick_redstone(&mut region);
        signals += region.signals.len();
        timings.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    ScenarioResult::from_timings(
        "redstone",
        options.regions * 128,
        &timings,
        format!(
            "regions={} signals={} deduped={} engine_ticks={}",
            options.regions,
            signals,
            middleware.deduped(),
            engine.ticks_processed()
        ),
        Some(60.0),
    )
}

fn bench_hot_events(options: &Options) -> ScenarioResult {
    let mut table: HotEventTable<EntityState> = HotEventTable::new();
    for raw in 0..16_u32 {
        table.register(
            RawId::new(raw),
            std::sync::Arc::new(|batch: &mut [EntityState]| {
                for entity in batch {
                    entity.yaw += 0.1;
                }
            }),
        );
    }
    let mut batch = build_zombies(options.count);
    let mut timings = Vec::with_capacity(options.ticks as usize);
    for tick in 0..options.ticks {
        let started = Instant::now();
        table.dispatch(RawId::new((tick % 16) as u32), &mut batch);
        timings.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    ScenarioResult::from_timings(
        "hot-events",
        options.count,
        &timings,
        "batch callback, zero per-entity FFI".to_string(),
        Some(60.0),
    )
}

fn bench_registry(core: &CoreSdk, options: &Options) -> (ScenarioResult, ScenarioResult) {
    let capabilities = Capabilities {
        registry_write: vec!["bench:*".to_string()],
        ..Capabilities::default()
    };
    let plugin = qexed_kernel::PluginId::new("qexed.bench.registry");
    let write_started = Instant::now();
    for index in 0..options.entries {
        core.register_entry(
            &plugin,
            RegistryKind::Block,
            format!("bench:block_{index}"),
            &capabilities,
        )
        .expect("register bench entry");
    }
    let write_us = write_started.elapsed().as_secs_f64() * 1e6 / options.entries.max(1) as f64;

    let snapshot: RegistrySnapshot<RegistryEntry> = core.registry_snapshot(RegistryKind::Block);
    let reads = 100_000;
    let read_started = Instant::now();
    let mut found = 0;
    for index in 0..reads {
        let raw = index % options.entries.max(1);
        if snapshot.get(RawId::new(raw as u32)).is_some() {
            found += 1;
        }
    }
    let read_ns = read_started.elapsed().as_secs_f64() * 1e9 / reads as f64;
    let write_result = ScenarioResult::from_timings(
        "registry-write",
        options.entries,
        &[write_us / 1000.0],
        format!("{:.3}us/entry", write_us),
        Some(1000.0),
    );
    let read_result = ScenarioResult::from_timings(
        "registry-read",
        found,
        &[read_ns / 1e6],
        format!("{:.2}ns/lookup (RawId direct)", read_ns),
        Some(50.0),
    );
    (write_result, read_result)
}

fn bench_tick(core: &CoreSdk, options: &Options) -> ScenarioResult {
    let mut scheduler = Scheduler::new();
    let mut entities = build_zombies(options.count);
    let (mut furnaces, batch) = build_furnaces(10_000, 0);
    let flat = core.flat_behaviors();
    let zombie_raw = qexed_bench_plugins::ZOMBIE_TYPE_RAW_ID;

    scheduler.register_fn(
        Phase::Entities,
        SystemDescriptor::new("bench.zombie_ai"),
        move |ctx: &mut SystemContext| {
            let mut commands = CommandBuffer::with_capacity(512);
            let mut behavior_ctx = BehaviorCtx::new(ctx.tick, &mut commands);
            flat.dispatch_tick(zombie_raw, &mut behavior_ctx, &mut entities);
            let _ = commands.apply(|_, _| {});
        },
    );
    scheduler.register_fn(
        Phase::BlockTicks,
        SystemDescriptor::new("bench.furnace_batch"),
        move |ctx: &mut SystemContext| {
            let mut commands = CommandBuffer::new();
            let mut behavior_ctx = BehaviorCtx::new(ctx.tick, &mut commands);
            batch.tick_batch(&mut behavior_ctx, &mut furnaces);
        },
    );
    scheduler.register_fn(
        Phase::Sync,
        SystemDescriptor::new("bench.abi_encode"),
        |_| {},
    );

    let mut encode_buf = Vec::new();
    let mut decode_buf = Vec::new();
    let snapshot_entities = build_zombies(1024);
    let mut timings = Vec::with_capacity(options.ticks as usize);
    let mut ctx = SystemContext::new(0);
    for _ in 0..options.ticks {
        let started = Instant::now();
        let _report = scheduler.run_tick(&mut ctx);
        encode_entities_into(&mut encode_buf, &snapshot_entities);
        decode_entities_into(&encode_buf, &mut decode_buf).expect("decode abi");
        timings.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    ScenarioResult::from_timings(
        "tick",
        options.count,
        &timings,
        "6-phase scheduler + batch AI + 10k active furnaces + 1024 ABI roundtrip".to_string(),
        Some(200.0),
    )
}

fn bench_empty_tick(core: &CoreSdk, options: &Options) -> ScenarioResult {
    // Stage 0 门禁：插件空 tick 开销 < 1µs（无系统注册 + 未订阅类型零查表分发）。
    let mut scheduler = Scheduler::new();
    let flat = core.flat_behaviors();
    let mut commands = CommandBuffer::new();
    let mut timings = Vec::with_capacity(options.ticks as usize);
    let mut ctx = SystemContext::new(0);
    for _ in 0..options.ticks {
        let started = Instant::now();
        let _report = scheduler.run_tick(&mut ctx);
        let mut behavior_ctx = BehaviorCtx::new(ctx.tick, &mut commands);
        flat.dispatch_tick(RawId::new(u32::MAX - 1), &mut behavior_ctx, &mut []);
        timings.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    ScenarioResult::from_timings(
        "empty-tick",
        0,
        &timings,
        "Stage 0: empty scheduler + unregistered RawId dispatch, budget < 1us".to_string(),
        Some(0.001),
    )
}

fn bench_plugin_call(core: &CoreSdk, options: &Options) -> Vec<ScenarioResult> {
    struct BenchChunkSource;
    impl ChunkSource for BenchChunkSource {
        fn generate_chunk(&self, _x: i32, _z: i32) -> Result<Vec<u8>, String> {
            Ok(Vec::new())
        }

        fn generate_chunk_in(&self, _dimension: &str, _x: i32, _z: i32) -> Result<Vec<u8>, String> {
            Ok(Vec::new())
        }
    }

    let cached: Arc<dyn ChunkSource> = Arc::new(BenchChunkSource);
    let services = ServiceRegistry::new();
    services
        .provide::<dyn ChunkSource>(cached.clone())
        .expect("provide chunk source");
    let bench_plugin = PluginId::new("bench.chunk");
    core.install_chunk(&bench_plugin, cached.clone(), EngineMode::Optimized);

    // 调用路径基准：每个样本批量调用以摊薄计时开销，报告按单次调用折算的 ns/call。
    let samples = options.ticks.clamp(10, 2000) as usize;
    let calls_per_sample = 1000usize;
    let run_path = |mut invoke: Box<dyn FnMut()>| -> ScenarioResult {
        let mut timings = Vec::with_capacity(samples);
        for _ in 0..samples {
            let started = Instant::now();
            for _ in 0..calls_per_sample {
                invoke();
            }
            let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
            timings.push(elapsed_ms / calls_per_sample as f64);
        }
        let total_calls = samples * calls_per_sample;
        let total_ms: f64 = timings.iter().sum();
        let avg_ns = total_ms * 1e6 / samples as f64;
        ScenarioResult::from_timings(
            "plugin-call",
            total_calls,
            &timings,
            format!("{avg_ns:.1}ns/call"),
            Some(0.001),
        )
    };

    let cached_clone = cached.clone();
    let direct = run_path(Box::new(move || {
        let _ = cached_clone.generate_chunk_in("minecraft:overworld", 0, 0);
    }));

    let core_clone = core.clone();
    let mut routed = run_path(Box::new(move || {
        let _ = core_clone.generate_chunk_in("minecraft:overworld", 0, 0);
    }));
    routed.name = "plugin-call-sdk";

    let services_inner = services.clone();
    let mut resolved = run_path(Box::new(move || {
        if let Ok(source) = services_inner.require::<dyn ChunkSource>() {
            let _ = source.generate_chunk_in("minecraft:overworld", 0, 0);
        }
    }));
    resolved.name = "plugin-call-require";

    core.remove_plugin(&bench_plugin);
    vec![direct, routed, resolved]
}

fn main() {
    let options = match Options::parse() {
        Ok(options) => options,
        Err(err) => {
            emit_stderr(&err);
            process::exit(2);
        }
    };
    let mut manager = setup_manager();
    let core = manager.core();
    let mut results = Vec::new();

    let run = |name: &str| options.scenario == "all" || options.scenario == name;

    if run("zombies") {
        results.push(bench_zombies(&core, &options));
    }
    if run("furnaces") {
        results.push(bench_furnaces(&core, &options));
    }
    if run("redstone") {
        results.push(bench_redstone(&core, &options));
    }
    if run("hot-events") {
        results.push(bench_hot_events(&options));
    }
    if run("registry") {
        let (write, read) = bench_registry(&core, &options);
        results.push(write);
        results.push(read);
    }
    if run("tick") {
        results.push(bench_tick(&core, &options));
    }
    if run("empty-tick") {
        results.push(bench_empty_tick(&core, &options));
    }
    if run("plugin-call") {
        results.extend(bench_plugin_call(&core, &options));
    }
    if results.is_empty() {
        emit_stderr(&format!("unknown scenario: {}", options.scenario));
        process::exit(2);
    }

    let mut ok = true;
    for result in &results {
        emit_stdout(&result.format_line(options.json));
        ok &= result
            .strict_limit_ms
            .is_none_or(|limit| result.p99_ms <= limit);
    }
    let shutdown_errors = manager.shutdown();
    if !shutdown_errors.is_empty() {
        emit_stderr(&format!("shutdown errors: {shutdown_errors:?}"));
        ok = false;
    }
    if !ok {
        process::exit(1);
    }
}
