//! 真实 PlayWorld 链路基准场景①–⑤（对应 `playworld-benchmark-plan.md` §2.1）。
//!
//! 口径：`chunk-encode` 为直接 codec 调用；其余场景经 `PlayWorld` 公开 API + `MockPacketSink` /
//! `MockRemoteService` 模拟驱动，不含真实 TCP 压缩/加密、慢客户端背压与子进程管道开销。

use std::collections::{HashMap, HashSet};
use std::fs;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use qexed_play_world::codec::{
    PACKET_ADD_ENTITY, PACKET_BLOCK_UPDATE, PACKET_LEVEL_CHUNK_WITH_LIGHT, PACKET_REMOVE_ENTITIES,
    PACKET_SET_TIME, PACKET_TELEPORT_ENTITY, read_varint,
};
use qexed_play_world::external_bridge;
use qexed_play_world::{ChunkData, PlayWorld, Registry};
use qexed_plugin_api::{EventBatch, ExternalAction, ExternalEvent};
use qexed_world::region::{self, RegionWriteMode};
use serde_json::{Value, json};
use uuid::Uuid;

use super::alloc;
use super::bridge::MockRemoteService;
use super::fast_chunk::{ChunkVariant, chunk_nbt};
use qexed_play_world::dimension::{OVERWORLD, THE_END, THE_NETHER};
use qexed_play_world::spawning::SPAWN_INTERVAL_TICKS;

use super::harness::{
    AIR, STONE, Samples, attack_frame, block_state, drain_background, fast_core, inbound_frame,
    move_step_frame, player_action_frame, player_name, player_uuid, surrounding, use_item_frame,
    use_item_on_frame,
};
use super::options::Options;
use super::report::{ScenarioReport, base_meta};

const SERVICE_NAME: &str = "bench.play.events";

/// 严格 p99 门禁（ms）：release 维持 10ms 硬件验收线。
/// debug 构建带 `debug_assertions` 与诊断日志开销，且 CI 常并发执行多组测试，
/// 因此放宽到 20ms 避免纯性能抖动掩盖正确性结果；不变量与 reload 校验完全不变。
fn strict_limit_ms() -> f64 {
    if cfg!(debug_assertions) {
        20.0
    } else {
        10.0
    }
}

fn meta_with(base: &Value, params: Value) -> Value {
    let mut meta = base.clone();
    if let Some(obj) = meta.as_object_mut() {
        obj.insert("params".to_string(), params);
    }
    meta
}

#[allow(clippy::too_many_arguments)]
fn sample_report(
    scenario: &'static str,
    elements: usize,
    ticks: u64,
    samples: &Samples,
    strict_limit_ms: Option<f64>,
    invariants_ok: bool,
    counters: Value,
    detail: impl Into<String>,
    meta: Value,
) -> ScenarioReport {
    ScenarioReport::from_packed_samples(
        scenario,
        elements,
        ticks,
        samples,
        strict_limit_ms,
        invariants_ok,
        counters,
        detail,
        meta,
    )
}

/// 场景①：`ChunkData::from_nbt` → `level_chunk_with_light_payload` 编码（4 种典型区块）。
pub fn chunk_encode(opt: &Options, base_meta: &Value) -> Result<Vec<ScenarioReport>, String> {
    let registry = Registry::get();
    let total = opt.count.max(4);
    let per_variant = total / 4;
    let mut chunks: Vec<(ChunkVariant, ChunkData)> = Vec::with_capacity(total);
    let mut variant_sanity = true;
    for (vi, variant) in ChunkVariant::ALL.iter().enumerate() {
        let count = per_variant + usize::from(vi < total % 4);
        for k in 0..count {
            let nbt = chunk_nbt(k as i32, vi as i32, *variant)?;
            let data = ChunkData::from_nbt(&nbt, registry)?;
            if *variant == ChunkVariant::Fluid {
                let water = registry.block_state_id("minecraft:water[level=0]").unwrap_or(u32::MAX);
                if !data.blocks.contains(&water) {
                    variant_sanity = false;
                }
            } else if data.blocks.iter().any(|&b| registry.is_fluid(b)) {
                variant_sanity = false;
            }
            chunks.push((*variant, data));
        }
    }
    let chunk_count = chunks.len();
    for _ in 0..opt.warmup {
        for (_, data) in &chunks {
            let _ = data.level_chunk_with_light_payload();
        }
    }
    let mut first_payloads: Vec<Vec<u8>> = Vec::with_capacity(chunk_count);
    let mut samples = Samples::default();
    let mut encoded_bytes_total = 0_u64;
    let mut encodes = 0_u64;
    let mut golden_ok = true;
    alloc::reset();
    alloc::enable();
    for iteration in 0..opt.iterations.max(1) {
        for (idx, (_, data)) in chunks.iter().enumerate() {
            let started = Instant::now();
            let payload = data.level_chunk_with_light_payload();
            samples.record(started.elapsed());
            encodes += 1;
            encoded_bytes_total += payload.len() as u64;
            if iteration == 0 {
                first_payloads.push(payload);
            } else if payload != first_payloads[idx] {
                golden_ok = false;
            }
        }
    }
    alloc::disable();
    let (alloc_count, alloc_bytes) = alloc::snapshot();
    let stats = samples.summary();
    let invariants_ok = golden_ok && variant_sanity && encodes == (chunk_count * opt.iterations.max(1)) as u64;
    let counters = json!({
        "variants": ChunkVariant::ALL.iter().map(|v| v.name()).collect::<Vec<_>>(),
        "chunks": chunk_count,
        "iterations": opt.iterations.max(1),
        "encodes": encodes,
        "alloc_count": alloc_count,
        "alloc_bytes": alloc_bytes,
        "allocs_per_encode": alloc_count as f64 / encodes.max(1) as f64,
        "bytes_per_encode": alloc_bytes as f64 / encodes.max(1) as f64,
        "ns_per_chunk": stats.avg_ms * 1_000_000.0,
        "encoded_bytes_total": encoded_bytes_total,
        "bytes_per_chunk": encoded_bytes_total as f64 / encodes.max(1) as f64,
        "golden_match": golden_ok,
        "variant_sanity": variant_sanity,
    });
    Ok(vec![sample_report(
        "chunk-encode",
        chunk_count,
        encodes,
        &samples,
        // 调试构建下 8 区块 × 3 轮编码的宽松 smoke 门禁（release 实测远低于该值）。
        Some(20.0),
        invariants_ok,
        counters,
        format!("codec=level_chunk_with_light_payload variants=4 golden={golden_ok}"),
        meta_with(base_meta, json!({"count": chunk_count, "iterations": opt.iterations.max(1)})),
    )])
}

/// 场景①：`FastChunkSource` + 视距 3，多玩家沿同一路径连续移动 100 步。
pub fn chunk_stream(opt: &Options, base_meta: &Value) -> Result<Vec<ScenarioReport>, String> {
    let radius = opt.view_radius.clamp(0, 3);
    let steps = 100_usize;
    let mut reports = Vec::new();
    for &players in &opt.scenario_players(&[1, 4]) {
        let (core, source) = fast_core(ChunkVariant::Uniform);
        let world = PlayWorld::with_view_radius(core, radius);
        let uuids: Vec<Uuid> = (0..players).map(player_uuid).collect();
        let mut sink = super::harness::MockPacketSink::default();
        let mut setup_ms = 0.0;
        for (i, uuid) in uuids.iter().enumerate() {
            let t = Instant::now();
            let frames = world.spawn_frames_for(uuid, &player_name(i));
            setup_ms += t.elapsed().as_secs_f64() * 1000.0;
            sink.record(&frames);
        }
        let spawn_drain = drain_background(&world, &uuids);
        sink.record(&spawn_drain.frames);
        if spawn_drain.timed_out {
            return Err("chunk-stream spawn drain timed out".into());
        }
        let mut expected_unique: HashSet<(i32, i32)> = HashSet::new();
        for uuid in &uuids {
            let c = world.center_for(uuid);
            expected_unique.extend(surrounding(c.0, c.1, radius));
        }
        let mut step_samples = Samples::default();
        let mut handle_samples = Samples::default();
        let mut poll_samples = Samples::default();
        let mut timeouts = 0_usize;
        for step in 1..=steps {
            let cx = step as i32;
            let step_start = Instant::now();
            for uuid in &uuids {
                let frame = move_step_frame(8.5 + (cx * 16) as f64, 64.0, 8.5);
                let t = Instant::now();
                let frames = world.handle_inbound_for(uuid, &frame);
                handle_samples.record(t.elapsed());
                sink.record(&frames);
                expected_unique.extend(surrounding(cx, 0, radius));
            }
            let poll_start = Instant::now();
            let drained = drain_background(&world, &uuids);
            poll_samples.record(poll_start.elapsed());
            sink.record(&drained.frames);
            if drained.timed_out {
                timeouts += 1;
            }
            step_samples.record(step_start.elapsed());
        }
        let generated = source.generated();
        let unique_needed = expected_unique.len() as u64;
        let dedup_ok = generated == unique_needed;
        let sent_ok = uuids.iter().all(|uuid| {
            let c = world.center_for(uuid);
            world.sent_chunks_for(uuid) == surrounding(c.0, c.1, radius)
        });
        let invariants_ok = dedup_ok && sent_ok && timeouts == 0;
        let counters = json!({
            "players": players,
            "steps": steps,
            "view_radius": radius,
            "generated": generated,
            "unique_needed": unique_needed,
            "dedup_ok": dedup_ok,
            "sent_chunks_ok": sent_ok,
            "timeouts": timeouts,
            "frames": sink.frames,
            "bytes": sink.bytes,
            "level_chunks": sink.count(PACKET_LEVEL_CHUNK_WITH_LIGHT),
            "setup_ms": setup_ms,
            "drain_polls": spawn_drain.polls,
            "handle_p99_ms": handle_samples.summary().p99_ms,
            "poll_p99_ms": poll_samples.summary().p99_ms,
        });
        reports.push(sample_report(
            "chunk-stream",
            players,
            steps as u64,
            &step_samples,
            Some(50.0),
            invariants_ok,
            counters,
            format!("generated={generated} unique={unique_needed} dedup={dedup_ok} sent_ok={sent_ok}"),
            meta_with(base_meta, json!({"players": players, "view_radius": radius, "steps": steps})),
        ));
        for uuid in &uuids {
            world.on_exit(uuid);
        }
    }
    Ok(reports)
}

fn region_dir_bytes(dir: &std::path::Path) -> u64 {
    fs::read_dir(dir)
        .ok()
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .filter(|e| e.path().extension().is_some_and(|ext| ext == "mca"))
                .filter_map(|e| fs::metadata(e.path()).ok())
                .map(|m| m.len())
                .sum()
        })
        .unwrap_or(0)
}

const WRITE_AMPLIFICATION_LIMIT: f64 = 2.0;

/// 保护 `qexed_world::region` 的全局写入模式，作用域结束自动恢复并清缓存。
struct WriteModeGuard(RegionWriteMode);

impl WriteModeGuard {
    fn enter(mode: RegionWriteMode) -> Self {
        region::invalidate_all();
        region::set_write_mode(mode);
        Self(region::write_mode())
    }
}

impl Drop for WriteModeGuard {
    fn drop(&mut self) {
        region::set_write_mode(self.0);
        region::invalidate_all();
    }
}

/// 场景②：单方块编辑 → 同步 NBT 编码 + `.mca` 扇区级增量写盘，退出后重载一致性校验。
pub fn block_edit_persist(opt: &Options, base_meta: &Value) -> Result<Vec<ScenarioReport>, String> {
    let _mode_guard = WriteModeGuard::enter(if opt.vanilla {
        RegionWriteMode::Legacy
    } else {
        RegionWriteMode::Cached
    });
    let dirt = block_state("minecraft:dirt");
    let gravel = block_state("minecraft:gravel");
    let mut reports = Vec::new();
    for &chunk_count in &opt.chunks {
        let chunk_count = chunk_count.max(1);
        let tmp = std::env::temp_dir().join(format!(
            "qexed-bench-playworld-{}-{}",
            std::process::id(),
            Uuid::new_v4().simple()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).map_err(|e| format!("create temp save dir: {e}"))?;
        let run = || -> Result<ScenarioReport, String> {
            let (core, _) = fast_core(ChunkVariant::Uniform);
            let world = PlayWorld::with_save_dir(core, 0, Some(tmp.clone()));
            let uuid = player_uuid(0);
            let frames = world.spawn_frames_for(&uuid, "bench_0");
            let _ = frames;
            let drain = drain_background(&world, &[uuid]);
            if drain.timed_out {
                return Err("block-edit-persist spawn drain timed out".into());
            }
            let grid = (chunk_count as f64).sqrt().ceil() as i32;
            let coords: Vec<(i32, i32)> = (0..chunk_count)
                .map(|k| (k as i32 % grid, k as i32 / grid))
                .collect();
            let region_path = tmp.join("region");
            let region_start = region_dir_bytes(&region_path);
            // 单块 NBT 字节数（真实 `ChunkData::to_nbt_bytes` 口径）。
            let sample_nbt = chunk_nbt(coords[0].0, coords[0].1, ChunkVariant::Uniform)?;
            let nbt_bytes_per_chunk = ChunkData::from_nbt(&sample_nbt, Registry::get())?
                .to_nbt_bytes(Registry::get())?
                .len() as u64;
            let mut samples = Samples::default();
            let mut expected: HashMap<(i32, i32, i32), u32> = HashMap::new();
            let mut failed_edits = 0_usize;
            let write_calls_before = region::region_write_calls();
            let _ = region::reset_region_write_bytes();
            for i in 0..opt.edits {
                let (cx, cz) = coords[i % chunk_count];
                // 每区块内按 (x,z,y) 递增枚举唯一下标；单区块容量 16*16*384 = 98304。
                let per_chunk = i / chunk_count;
                let local_x = (per_chunk % 16) as i32;
                let local_z = ((per_chunk / 16) % 16) as i32;
                let y = (per_chunk / 256) as i32;
                let x = cx * 16 + local_x;
                let z = cz * 16 + local_z;
                // Uniform 区块源 y<16 为石头、y>=16 为空气；交替写入泥土/沙砾，
                // 两者都与原地形不同，确保每次编辑都是真实状态变更而非空操作。
                let state = if i % 2 == 0 { dirt } else { gravel };
                let t = Instant::now();
                let prev = world.set_block_in(OVERWORLD, x, y, z, state);
                samples.record(t.elapsed());
                if prev.is_none() {
                    failed_edits += 1;
                }
                expected.insert((x, y, z), state);
            }
            // 异步批持久化在 on_exit/每 20 tick 刷盘；需在退出后采集真实写盘字节。
            world.on_exit(&uuid);
            drop(world);
            let written_bytes = region::region_write_bytes();
            let write_calls = region::region_write_calls() - write_calls_before;
            let region_end = region_dir_bytes(&region_path);

            let (reload_core, _) = fast_core(ChunkVariant::Uniform);
            let reloaded = PlayWorld::with_save_dir(reload_core, 0, Some(tmp.clone()));
            let _ = reloaded.spawn_frames_for(&uuid, "bench_0");
            let reload_drain = drain_background(&reloaded, &[uuid]);
            let mut mismatches = 0_usize;
            for (&(x, y, z), &want) in &expected {
                if reloaded.get_block_in(OVERWORLD, x, y, z) != Some(want) {
                    mismatches += 1;
                }
            }
            let reload_ok = mismatches == 0 && !reload_drain.timed_out;
            let logical_bytes = opt.edits as u64 * nbt_bytes_per_chunk;
            let write_amplification = written_bytes as f64 / logical_bytes.max(1) as f64;
            let amp_ok = opt.vanilla || write_amplification <= WRITE_AMPLIFICATION_LIMIT;
            let invariants_ok =
                failed_edits == 0 && reload_ok && expected.len() == opt.edits && amp_ok;
            let mode = if opt.vanilla { "vanilla" } else { "cached" };
            let counters = json!({
                "edits": opt.edits,
                "chunks": chunk_count,
                "mode": mode,
                "failed_edits": failed_edits,
                "reload_checked": expected.len(),
                "reload_mismatches": mismatches,
                "reload_ok": reload_ok,
                "region_bytes_start": region_start,
                "region_bytes_end": region_end,
                "region_delta_bytes": region_end as i64 - region_start as i64,
                "nbt_bytes_per_chunk": nbt_bytes_per_chunk,
                "written_bytes": written_bytes,
                "written_bytes_estimate": written_bytes,
                "write_calls": write_calls,
                "bytes_per_edit": written_bytes as f64 / opt.edits.max(1) as f64,
                "logical_nbt_bytes": logical_bytes,
                "write_amplification": write_amplification,
                "write_amplification_limit": if opt.vanilla { Value::Null } else { json!(WRITE_AMPLIFICATION_LIMIT) },
                "write_amplification_ok": amp_ok,
            });
            let report = sample_report(
                "block-edit-persist",
                opt.edits,
                opt.edits as u64,
                &samples,
                Some(strict_limit_ms()),
                invariants_ok,
                counters,
                format!(
                    "mode={mode} chunks={chunk_count} edits={} failed={failed_edits} reload_mismatches={mismatches} amp={:.2}x",
                    opt.edits, write_amplification
                ),
                meta_with(base_meta, json!({"edits": opt.edits, "chunks": chunk_count, "vanilla": opt.vanilla})),
            );
            Ok(report)
        };
        reports.push(run()?);
        let _ = fs::remove_dir_all(&tmp);
    }
    Ok(reports)
}

/// 场景③：N 玩家 × 600 tick 移动/方块编辑/广播/`on_tick_for`。
pub fn play_tick(opt: &Options, base_meta: &Value) -> Result<Vec<ScenarioReport>, String> {
    let radius = if opt.view_radius_set {
        opt.view_radius.clamp(0, 3)
    } else {
        0
    };
    let ticks = opt.scenario_ticks(600);
    let stone = block_state(STONE);
    let air = block_state(AIR);
    let mut reports = Vec::new();
    for &players in &opt.scenario_players(&[1, 8, 20]) {
        let (core, source) = fast_core(ChunkVariant::Uniform);
        let world = PlayWorld::with_view_radius(core, radius);
        let uuids: Vec<Uuid> = (0..players).map(player_uuid).collect();
        let mut sink = super::harness::MockPacketSink::default();
        for (i, uuid) in uuids.iter().enumerate() {
            sink.record(&world.spawn_frames_for(uuid, &player_name(i)));
            if opt.spread {
                // 分散到 12×12 区块网格（间隔 6 区块），验证 64 格追踪距离的兴趣裁剪效果。
                let cx = (i as i32 % 12) * 6;
                let cz = (i as i32 / 12) * 6;
                sink.record(&world.update_center_for(uuid, cx, cz));
            }
        }
        let drain = drain_background(&world, &uuids);
        if drain.timed_out {
            return Err("play-tick spawn drain timed out".into());
        }
        sink.record(&drain.frames);
        // 模拟服务端在玩家活动前预热区块缓存：仅填充 chunks，不发帧、不改会话 sent。
        // --cold-start 可关闭预热以复现首批区块同步生成的冷启动峰值。
        let mut prewarmed = 0_usize;
        if !opt.cold_start {
            let mut coords = Vec::new();
            for t in 0..ticks {
                if t % 10 == 0 {
                    let step = (t / 10) as i32;
                    for i in 0..players {
                        let cx = step + (i as i32 % 3);
                        let cz = i as i32 / 3;
                        let wx = 8.5 + (cx * 16) as f64;
                        let wz = 8.5 + (cz * 16) as f64;
                        coords.push((
                            (wx.floor() as i64).div_euclid(16) as i32,
                            (wz.floor() as i64).div_euclid(16) as i32,
                        ));
                    }
                }
                if t % 20 == 0 {
                    for i in 0..players {
                        let x = i as i32 * 3 + ((t / 20) % 4) as i32;
                        coords.push((x.div_euclid(16), 0));
                    }
                }
            }
            prewarmed = world.prewarm_chunks_parallel(
                OVERWORLD,
                &coords,
                opt.workers.max(std::thread::available_parallelism().map_or(4, |n| n.get())),
            );
        }
        let mut player_samples = Samples::default();
        let mut input_samples = Samples::default();
        let mut sink_samples = Samples::default();
        let mut tick_samples = Samples::default();
        let mut tick_durations: Vec<(u64, f64)> = Vec::new();
        let mut edits = 0_u64;
        let mut moves = 0_u64;
        let workers = opt.workers.max(1).min(players);
        if workers > 1 {
            // Folia 式多连接线程分摊：按玩家索引轮转分配至 worker，帧按玩家原序合并。
            let per_worker = players.div_ceil(workers);
            let groups: Vec<Vec<(usize, Uuid)>> = (0..workers)
                .map(|w| {
                    uuids
                        .iter()
                        .enumerate()
                        .skip(w * per_worker)
                        .take(per_worker)
                        .map(|(i, uuid)| (i, *uuid))
                        .collect()
                })
                .filter(|group: &Vec<(usize, Uuid)>| !group.is_empty())
                .collect();
            for tick in 0..ticks {
                let tick_start = Instant::now();
                let mut merged: Vec<(usize, Vec<(&'static str, Vec<u8>)>)> =
                    std::thread::scope(|scope| {
                        let handles: Vec<_> = groups
                            .iter()
                            .map(|group| {
                                scope.spawn(|| {
                                    group
                                        .iter()
                                        .map(|&(i, uuid)| {
                                            let mut frames: Vec<(&'static str, Vec<u8>)> = Vec::new();
                                            if tick % 10 == 0 {
                                                let step = (tick / 10) as i32;
                                                let cx = step + (i as i32 % 3);
                                                let cz = i as i32 / 3;
                                                let frame = move_step_frame(
                                                    8.5 + (cx * 16) as f64,
                                                    64.0,
                                                    8.5 + (cz * 16) as f64,
                                                );
                                                frames.extend(world.handle_inbound_for(&uuid, &frame));
                                            }
                                            if tick % 20 == 0 {
                                                let x = i as i32 * 3 + ((tick / 20) % 4) as i32;
                                                let state = if tick % 40 == 0 { air } else { stone };
                                                let _ = world.set_block_in(OVERWORLD, x, 0, 0, state);
                                            }
                                            frames.extend(world.on_tick_for(&uuid, tick));
                                            (i, frames)
                                        })
                                        .collect::<Vec<_>>()
                                })
                            })
                            .collect();
                        handles
                            .into_iter()
                            .flat_map(|handle| handle.join().expect("play-tick worker panicked"))
                            .collect()
                    });
                merged.sort_by_key(|(i, _)| *i);
                let t_sink = Instant::now();
                for (_, frames) in merged {
                    sink.record(&frames);
                }
                sink_samples.record(t_sink.elapsed());
                let elapsed = tick_start.elapsed();
                tick_samples.record(elapsed);
                tick_durations.push((tick, elapsed.as_secs_f64() * 1000.0));
            }
            let move_ticks = (0..ticks).filter(|t| t % 10 == 0).count() as u64;
            let edit_ticks = (0..ticks).filter(|t| t % 20 == 0).count() as u64;
            moves = move_ticks * players as u64;
            edits = edit_ticks * players as u64;
        } else {
            for tick in 0..ticks {
                let tick_start = Instant::now();
                for (i, uuid) in uuids.iter().enumerate() {
                    let t_in = Instant::now();
                    if tick % 10 == 0 {
                        let step = (tick / 10) as i32;
                        let cx = step + (i as i32 % 3);
                        let cz = i as i32 / 3;
                        let frame = move_step_frame(
                            8.5 + (cx * 16) as f64,
                            64.0,
                            8.5 + (cz * 16) as f64,
                        );
                        sink.record(&world.handle_inbound_for(uuid, &frame));
                        moves += 1;
                    }
                    if tick % 20 == 0 {
                        let x = i as i32 * 3 + ((tick / 20) % 4) as i32;
                        let z = 0;
                        let state = if tick % 40 == 0 { air } else { stone };
                        if world.set_block_in(OVERWORLD, x, 0, z, state).is_some() {
                            edits += 1;
                        }
                    }
                    input_samples.record(t_in.elapsed());
                    let t = Instant::now();
                    let frames = world.on_tick_for(uuid, tick);
                    player_samples.record(t.elapsed());
                    let t_sink = Instant::now();
                    sink.record(&frames);
                    sink_samples.record(t_sink.elapsed());
                }
                let elapsed = tick_start.elapsed();
                tick_samples.record(elapsed);
                tick_durations.push((tick, elapsed.as_secs_f64() * 1000.0));
            }
        }
        let mut slowest = tick_durations.clone();
        slowest.sort_by(|a, b| b.1.total_cmp(&a.1));
        let slowest_ticks: Vec<serde_json::Value> = slowest
            .into_iter()
            .take(3)
            .map(|(tick, ms)| serde_json::json!({"tick": tick, "ms": ms}))
            .collect();
        let tail = drain_background(&world, &uuids);
        sink.record(&tail.frames);
        let stats = tick_samples.summary();
        let mspt = stats.p99_ms;
        let tps = (20.0_f64).min(1000.0 / mspt.max(50.0));
        let sent_ok = uuids.iter().all(|uuid| {
            let c = world.center_for(uuid);
            world.sent_chunks_for(uuid) == surrounding(c.0, c.1, radius)
        });
        let invariants_ok = sent_ok && !tail.timed_out;
        let counters = json!({
            "players": players,
            "ticks": ticks,
            "view_radius": radius,
            "frames": sink.frames,
            "bytes": sink.bytes,
            "level_chunks": sink.count(PACKET_LEVEL_CHUNK_WITH_LIGHT),
            "block_updates": sink.count(PACKET_BLOCK_UPDATE),
            "set_time_frames": sink.count(PACKET_SET_TIME),
            "edits": edits,
            "moves": moves,
            "generated": source.generated(),
            "prewarmed_chunks": prewarmed,
            "player_on_tick_p50_ms": player_samples.summary().p50_ms,
            "player_on_tick_p99_ms": player_samples.summary().p99_ms,
            "player_on_tick_p999_ms": player_samples.summary().p999_ms,
            "mspt_p99": mspt,
            "tps_estimate": tps,
            "sent_chunks_ok": sent_ok,
            "tick_p50_ms": stats.p50_ms,
            "tick_avg_ms": stats.avg_ms,
            "tick_max_ms": stats.max_ms,
            "slowest_ticks": slowest_ticks,
            "input_p99_ms": input_samples.summary().p99_ms,
            "sink_p99_ms": sink_samples.summary().p99_ms,
            "top_frames": sink.top_frames(6),
        });
        reports.push(sample_report(
            "play-tick",
            players,
            ticks,
            &tick_samples,
            Some(strict_limit_ms()),
            invariants_ok,
            counters,
            format!("mspt_p99={mspt:.3}ms tps~{tps:.2} frames={} edits={edits}", sink.frames),
            meta_with(base_meta, json!({"players": players, "ticks": ticks, "view_radius": radius})),
        ));
        for uuid in &uuids {
            world.on_exit(uuid);
        }
    }
    Ok(reports)
}

fn entity_upsert(e: usize, _call_no: u64) -> ExternalAction {
    ExternalAction::EntityUpsert {
        key: format!("bench-e{e}"),
        dimension: OVERWORLD.to_string(),
        entity_type: "minecraft:zombie".to_string(),
        x: 8.5 + (e % 16) as f64,
        y: 64.0,
        z: 8.5 + ((e / 16) % 16) as f64,
        yaw: 0.0,
        pitch: 0.0,
        display_name: String::new(),
        main_hand_event: String::new(),
        off_hand_event: String::new(),
        attack_event: String::new(),
    }
}

fn entity_move(e: usize, call_no: u64) -> ExternalAction {
    ExternalAction::EntityMove {
        key: format!("bench-e{e}"),
        dimension: OVERWORLD.to_string(),
        x: 8.5 + (e % 16) as f64 + ((call_no % 4) as f64 * 0.25),
        y: 64.0,
        z: 8.5 + ((e / 16) % 16) as f64,
        yaw: 0.0,
        pitch: 0.0,
    }
}

/// 场景④：受管实体 Upsert/Move 经 `external_bridge` 注入后的广播与移动包去重。
pub fn entity_sync(opt: &Options, base_meta: &Value) -> Result<Vec<ScenarioReport>, String> {
    let players = opt.scenario_players(&[20]).into_iter().max().unwrap_or(20);
    let ticks = opt.scenario_ticks(200);
    let radius = if opt.view_radius_set {
        opt.view_radius.clamp(0, 3)
    } else {
        0
    };
    let mut reports = Vec::new();
    for &entity_count in &opt.entities {
        let (core, _) = fast_core(ChunkVariant::Uniform);
        let world = PlayWorld::with_view_radius(core.clone(), radius);
        let uuids: Vec<Uuid> = (0..players).map(player_uuid).collect();
        let mut sink = super::harness::MockPacketSink::default();
        for (i, uuid) in uuids.iter().enumerate() {
            sink.record(&world.spawn_frames_for(uuid, &player_name(i)));
        }
        let drain = drain_background(&world, &uuids);
        if drain.timed_out {
            return Err("entity-sync spawn drain timed out".into());
        }
        sink.record(&drain.frames);
        external_bridge::uninstall();
        let upserted = Arc::new(Mutex::new(false));
        let flag = upserted.clone();
        let service = MockRemoteService::new(0, 0, move |call_no, batch: &EventBatch| {
            let mut actions = Vec::new();
            let mut did_upsert = flag.lock().unwrap_or_else(|e| e.into_inner());
            if !*did_upsert {
                *did_upsert = true;
                for e in 0..entity_count {
                    actions.push(entity_upsert(e, call_no));
                }
                return actions;
            }
            drop(did_upsert);
            for event in &batch.events {
                if let ExternalEvent::PlayerTick { player, .. } = event {
                    let idx: usize = player
                        .username
                        .rsplit('_')
                        .next()
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0);
                    for e in (idx..entity_count).step_by(players.max(1)) {
                        actions.push(entity_move(e, call_no));
                    }
                }
            }
            actions
        });
        let installed = service.register(&core, SERVICE_NAME)
            && external_bridge::install(core.clone(), Some(SERVICE_NAME));
        if !installed {
            external_bridge::uninstall();
            return Err("entity-sync failed to install mock bridge".into());
        }
        let mut player_samples = Samples::default();
        let mut tick_samples = Samples::default();
        let mut duplicates = 0_usize;
        let mut teleport_entity_ids = HashSet::new();
        let mut tick_frame_counts = 0_u64;
        for tick in 0..ticks {
            let tick_start = Instant::now();
            for (i, uuid) in uuids.iter().enumerate() {
                let t = Instant::now();
                let frames = world.on_tick_for(uuid, tick);
                player_samples.record(t.elapsed());
                tick_frame_counts += frames.len() as u64;
                for (name, payload) in &frames {
                    if *name == PACKET_TELEPORT_ENTITY {
                        let mut pos = 0;
                        if let Some(id) = read_varint(payload, &mut pos)
                            && !teleport_entity_ids.insert((i, id))
                        {
                            duplicates += 1;
                        }
                    }
                }
                sink.record(&frames);
            }
            teleport_entity_ids.clear();
            tick_samples.record(tick_start.elapsed());
        }
        external_bridge::uninstall();
        let invariants_ok = duplicates == 0 && service.calls() == players as u64 * ticks;
        let counters = json!({
            "players": players,
            "entities": entity_count,
            "ticks": ticks,
            "rpc_calls": service.calls(),
            "events": service.events(),
            "avg_batch_events": service.events() as f64 / service.calls().max(1) as f64,
            "request_bytes": service.request_bytes(),
            "response_bytes": service.response_bytes(),
            "frames": sink.frames,
            "bytes": sink.bytes,
            "add_entity": sink.count(PACKET_ADD_ENTITY),
            "teleport_entity": sink.count(PACKET_TELEPORT_ENTITY),
            "remove_entities": sink.count(PACKET_REMOVE_ENTITIES),
            "teleport_duplicates_per_player_tick": duplicates,
            "player_on_tick_p50_ms": player_samples.summary().p50_ms,
            "player_on_tick_p99_ms": player_samples.summary().p99_ms,
            "player_on_tick_p999_ms": player_samples.summary().p999_ms,
            "tick_frame_counts": tick_frame_counts,
        });
        reports.push(sample_report(
            "entity-sync",
            entity_count,
            ticks,
            &tick_samples,
            Some(20.0),
            invariants_ok,
            counters,
            format!("entities={entity_count} players={players} teleports={} duplicates={duplicates}", sink.count(PACKET_TELEPORT_ENTITY)),
            meta_with(base_meta, json!({"players": players, "entities": entity_count, "ticks": ticks})),
        ));
        for uuid in &uuids {
            world.on_exit(uuid);
        }
    }
    Ok(reports)
}

/// 场景⑤：mock `RemoteService` 走真实 `EventBatch`/`ActionBatch` JSON 往返，含零开销对照。
pub fn external_bridge_bench(opt: &Options, base_meta: &Value) -> Result<Vec<ScenarioReport>, String> {
    let players = opt.scenario_players(&[20]).into_iter().max().unwrap_or(20);
    let ticks = opt.scenario_ticks(200);
    let radius = if opt.view_radius_set {
        opt.view_radius.clamp(0, 3)
    } else {
        0
    };
    let (core, _) = fast_core(ChunkVariant::Uniform);
    let world = PlayWorld::with_view_radius(core.clone(), radius);
    let uuids: Vec<Uuid> = (0..players).map(player_uuid).collect();
    let mut sink = super::harness::MockPacketSink::default();
    for (i, uuid) in uuids.iter().enumerate() {
        sink.record(&world.spawn_frames_for(uuid, &player_name(i)));
    }
    let drain = drain_background(&world, &uuids);
    if drain.timed_out {
        return Err("external-bridge spawn drain timed out".into());
    }
    sink.record(&drain.frames);
    external_bridge::uninstall();

    let service = MockRemoteService::new(opt.latency_ms, opt.error_every, |_call_no, _batch| Vec::new());
    let has_sink_before = external_bridge::has_sink();
    // 零开销对照组：未安装桥接时 on_tick_for 不产生 RPC。
    for tick in 0..10 {
        for uuid in &uuids {
            sink.record(&world.on_tick_for(uuid, tick));
        }
    }
    let rpc_before = service.calls();
    let installed = service.register(&core, SERVICE_NAME)
        && external_bridge::install(core.clone(), Some(SERVICE_NAME));
    if !installed {
        external_bridge::uninstall();
        return Err("external-bridge failed to install mock bridge".into());
    }
    let has_sink_after = external_bridge::has_sink();
    let mut player_samples = Samples::default();
    let mut tick_samples = Samples::default();
    let wall_start = Instant::now();
    for tick in 0..ticks {
        let tick_start = Instant::now();
        for uuid in &uuids {
            let t = Instant::now();
            let frames = world.on_tick_for(uuid, tick);
            player_samples.record(t.elapsed());
            sink.record(&frames);
        }
        tick_samples.record(tick_start.elapsed());
    }
    let wall_s = wall_start.elapsed().as_secs_f64();
    external_bridge::uninstall();
    let expected_rpc = players as u64 * ticks;
    let actual_rpc = service.calls();
    let invariants_ok = !has_sink_before
        && has_sink_after
        && rpc_before == 0
        && actual_rpc == expected_rpc
        && !external_bridge::has_sink();
    let counters = json!({
        "players": players,
        "ticks": ticks,
        "latency_ms": opt.latency_ms,
        "error_every": opt.error_every,
        "errors": service.errors(),
        "rpc_calls": actual_rpc,
        "expected_rpc_calls": expected_rpc,
        "rpc_before_install": rpc_before,
        "events": service.events(),
        "avg_events_per_rpc": service.events() as f64 / actual_rpc.max(1) as f64,
        "request_bytes": service.request_bytes(),
        "response_bytes": service.response_bytes(),
        "rpc_per_sec": actual_rpc as f64 / wall_s.max(0.0001),
        "frames": sink.frames,
        "bytes": sink.bytes,
        "has_sink_before": has_sink_before,
        "has_sink_after": has_sink_after,
        "player_on_tick_p50_ms": player_samples.summary().p50_ms,
        "player_on_tick_p99_ms": player_samples.summary().p99_ms,
        "player_on_tick_p999_ms": player_samples.summary().p999_ms,
    });
    let limit = opt.latency_ms as f64 + 10.0;
    let report = sample_report(
        "external-bridge",
        players,
        ticks,
        &player_samples,
        Some(limit),
        invariants_ok,
        counters,
        format!("rpc={actual_rpc}/{expected_rpc} latency={}ms errors={}", opt.latency_ms, service.errors()),
        meta_with(base_meta, json!({"players": players, "ticks": ticks, "latency_ms": opt.latency_ms})),
    );
    for uuid in &uuids {
        world.on_exit(uuid);
    }
    Ok(vec![report])
}


/// 场景⑥：1000 玩家持续真实活动（PvP / 挖掘 / 放置 / 使用物品 / 小幅移动）下的 MSPT 压测。
/// 与 `play-tick` 的稀疏编辑不同，本场景每个玩家每 4 tick 都执行一种真实交互动作。
pub fn active_play(opt: &Options, base_meta: &Value) -> Result<Vec<ScenarioReport>, String> {
    let radius = if opt.view_radius_set {
        opt.view_radius.clamp(0, 3)
    } else {
        0
    };
    let ticks = opt.scenario_ticks(60);
    let mut reports = Vec::new();
    for &players in &opt.scenario_players(&[8, 1000]) {
        let (core, source) = fast_core(ChunkVariant::Uniform);
        let world = PlayWorld::with_view_radius(core, radius);
        let uuids: Vec<Uuid> = (0..players).map(player_uuid).collect();
        let mut sink = super::harness::MockPacketSink::default();
        let mut positions = Vec::with_capacity(players);
        for (i, uuid) in uuids.iter().enumerate() {
            let group = i / 4;
            let cx = ((group % 12) * 6) as i32;
            let cz = ((group / 12) * 6) as i32;
            let x = (cx * 16) as f64 + 8.5 + (i % 2) as f64;
            let z = (cz * 16) as f64 + 8.5 + ((i / 2) % 2) as f64;
            positions.push((x, 64.0, z, cx, cz));
            sink.record(&world.spawn_frames_for(uuid, &player_name(i)));
            sink.record(&world.update_center_for(uuid, cx, cz));
            sink.record(&world.handle_inbound_for(uuid, &move_step_frame(x, 64.0, z)));
        }
        let drain = drain_background(&world, &uuids);
        if drain.timed_out {
            return Err("active-play spawn drain timed out".into());
        }
        sink.record(&drain.frames);
        let mut prewarmed = 0_usize;
        if !opt.cold_start {
            let coords: Vec<(i32, i32)> = positions
                .iter()
                .map(|&(x, _, z, _, _)| {
                    ((x.floor() as i64).div_euclid(16) as i32, (z.floor() as i64).div_euclid(16) as i32)
                })
                .collect();
            prewarmed = world.prewarm_chunks_parallel(
                OVERWORLD,
                &coords,
                opt.workers.max(std::thread::available_parallelism().map_or(4, |n| n.get())),
            );
        }

        let workers = opt.workers.max(1).min(players);
        let per_worker = players.div_ceil(workers);
        let groups: Vec<Vec<(usize, Uuid)>> = (0..workers)
            .map(|w| {
                uuids
                    .iter()
                    .enumerate()
                    .skip(w * per_worker)
                    .take(per_worker)
                    .map(|(i, uuid)| (i, *uuid))
                    .collect()
            })
            .filter(|g: &Vec<(usize, Uuid)>| !g.is_empty())
            .collect();
        let mut tick_samples = Samples::default();
        let mut tick_durations: Vec<(u64, f64)> = Vec::new();
        let mut totals = [0_u64; 5];
        for tick in 0..ticks {
            let tick_start = Instant::now();
            let (mut merged, tick_counts) = std::thread::scope(|scope| {
                    let handles: Vec<_> = groups
                        .iter()
                        .map(|group| {
                            scope.spawn(|| {
                                let mut counts = [0_u64; 5];
                                let rows = group
                                    .iter()
                                    .map(|&(i, uuid)| {
                                        let (x, y, z, _, _) = positions[i];
                                        let mut frames: Vec<(&'static str, Vec<u8>)> = Vec::new();
                                        match (tick as usize + i) % 4 {
                                            0 => {
                                                let target = uuids[(i & !3) + ((i + 1) & 3)];
                                                frames.extend(world.handle_inbound_for(
                                                    &uuid,
                                                    &attack_frame(world.player_entity_id(&target)),
                                                ));
                                                counts[0] += 1;
                                            }
                                            1 => {
                                                let pos = (x.floor() as i32 + 1, 63, z.floor() as i32);
                                                frames.extend(world.handle_inbound_for(
                                                    &uuid,
                                                    &player_action_frame(0, pos, tick as i32),
                                                ));
                                                if tick % 6 == 0 {
                                                    frames.extend(world.handle_inbound_for(
                                                        &uuid,
                                                        &player_action_frame(2, pos, tick as i32),
                                                    ));
                                                }
                                                counts[1] += 1;
                                            }
                                            2 => {
                                                let pos = (x.floor() as i32 + 1, 63, z.floor() as i32);
                                                frames.extend(world.handle_inbound_for(
                                                    &uuid,
                                                    &use_item_on_frame(0, pos, 1, tick as i32),
                                                ));
                                                counts[2] += 1;
                                            }
                                            _ => {
                                                frames.extend(world.handle_inbound_for(
                                                    &uuid,
                                                    &use_item_frame(0, tick as i32),
                                                ));
                                                counts[3] += 1;
                                            }
                                        }
                                        if tick % 5 == 0 {
                                            let wobble = ((tick / 5) % 2) as f64 * 0.25;
                                            frames.extend(world.handle_inbound_for(
                                                &uuid,
                                                &move_step_frame(x + wobble, y, z),
                                            ));
                                            counts[4] += 1;
                                        }
                                        frames.extend(world.on_tick_for(&uuid, tick));
                                        (i, frames)
                                    })
                                    .collect::<Vec<_>>();
                                (rows, counts)
                            })
                        })
                        .collect();
                    let mut rows = Vec::new();
                    let mut sum = [0_u64; 5];
                    for handle in handles {
                        let (r, c) = handle.join().expect("active-play worker panicked");
                        rows.extend(r);
                        for k in 0..5 {
                            sum[k] += c[k];
                        }
                    }
                    (rows, sum)
                });
            merged.sort_by_key(|(i, _)| *i);
            for k in 0..5 {
                totals[k] += tick_counts[k];
            }
            let t_sink = Instant::now();
            for (_, frames) in merged {
                sink.record(&frames);
            }
            let _ = t_sink.elapsed();
            let elapsed = tick_start.elapsed();
            tick_samples.record(elapsed);
            tick_durations.push((tick, elapsed.as_secs_f64() * 1000.0));
        }
        let mut slowest = tick_durations.clone();
        slowest.sort_by(|a, b| b.1.total_cmp(&a.1));
        let slowest_ticks: Vec<Value> = slowest
            .into_iter()
            .take(3)
            .map(|(tick, ms)| json!({"tick": tick, "ms": ms}))
            .collect();
        let tail = drain_background(&world, &uuids);
        sink.record(&tail.frames);
        let sent_ok = uuids.iter().all(|uuid| {
            let c = world.center_for(uuid);
            world.sent_chunks_for(uuid) == surrounding(c.0, c.1, radius)
        });
        let actions_ok = totals[0] > 0 && totals[1] > 0 && totals[2] > 0 && totals[3] > 0;
        let invariants_ok = sent_ok && actions_ok && !tail.timed_out;
        let stats = tick_samples.summary();
        let mspt = stats.p99_ms;
        let counters = json!({
            "players": players,
            "ticks": ticks,
            "workers": workers,
            "view_radius": radius,
            "frames": sink.frames,
            "bytes": sink.bytes,
            "level_chunks": sink.count(PACKET_LEVEL_CHUNK_WITH_LIGHT),
            "block_updates": sink.count(PACKET_BLOCK_UPDATE),
            "pvp_attacks": totals[0],
            "mine_actions": totals[1],
            "place_actions": totals[2],
            "item_uses": totals[3],
            "moves": totals[4],
            "generated": source.generated(),
            "prewarmed_chunks": prewarmed,
            "mspt_p99": mspt,
            "tick_p50_ms": stats.p50_ms,
            "tick_avg_ms": stats.avg_ms,
            "tick_max_ms": stats.max_ms,
            "slowest_ticks": slowest_ticks,
            "sent_chunks_ok": sent_ok,
            "top_frames": sink.top_frames(6),
        });
        reports.push(sample_report(
            "active-play",
            players,
            ticks,
            &tick_samples,
            Some(strict_limit_ms()),
            invariants_ok,
            counters,
            format!("mspt_p99={mspt:.3}ms p50={:.3}ms pvp={} mine={} place={} item={}",
                stats.p50_ms, totals[0], totals[1], totals[2], totals[3]),
            meta_with(base_meta, json!({"players": players, "ticks": ticks, "view_radius": radius})),
        ));
        for uuid in &uuids {
            world.on_exit(uuid);
        }
        external_bridge::uninstall();
    }
    Ok(reports)
}


/// 场景⑦：混沌真实玩家行为压测（随机移速、出生点群架、鞘翅跑图、跑酷打村民、
/// 珍珠炮/超远传送、地狱传送门跨维度、滞留药水区域效果、正常刷怪与自然生物 AI）。
pub fn chaos_play(opt: &Options, base_meta: &Value) -> Result<Vec<ScenarioReport>, String> {
    use qexed_play_world::codec::SERVERBOUND_MOVE_PLAYER_STATUS_ONLY;

    let radius = if opt.view_radius_set {
        opt.view_radius.clamp(0, 3)
    } else {
        0
    };
    let ticks = opt.scenario_ticks(60);
    let mut reports = Vec::new();
    for &players in &opt.scenario_players(&[6, 1000]) {
        let (core, source) = fast_core(ChunkVariant::Uniform);
        let world = PlayWorld::with_view_radius(core, radius);
        let uuids: Vec<Uuid> = (0..players).map(player_uuid).collect();
        let mut sink = super::harness::MockPacketSink::default();
        // 每个角色有独立移速（0.5..=3.0×），位置按角色分配。
        let mut positions = Vec::with_capacity(players);
        let mut speeds = Vec::with_capacity(players);
        for (i, uuid) in uuids.iter().enumerate() {
            let role = i % 6;
            let (x, z, cx, cz) = if role == 0 {
                // 出生点群架（集中在 8×8 区域，彼此 0.8 格内）
                (8.5 + (i % 4) as f64 * 0.8, 8.5 + ((i / 4) % 4) as f64 * 0.8, 0, 0)
            } else if role == 2 {
                // 跑酷打村民：出生点周边自然刷怪区
                (8.5 + (i % 20) as f64 * 0.6, 8.5 + ((i / 20) % 20) as f64 * 0.6, 0, 0)
            } else {
                let group = i / 4;
                let cx = ((group % 12) * 6) as i32;
                let cz = ((group / 12) * 6) as i32;
                (
                    (cx * 16) as f64 + 8.5 + (i % 2) as f64,
                    (cz * 16) as f64 + 8.5 + ((i / 2) % 2) as f64,
                    cx,
                    cz,
                )
            };
            positions.push((x, 64.0, z, cx, cz));
            speeds.push(0.5 + ((i * 37) % 26) as f64 / 10.0);
            sink.record(&world.spawn_frames_for(uuid, &player_name(i)));
            sink.record(&world.update_center_for(uuid, cx, cz));
            sink.record(&world.handle_inbound_for(uuid, &move_step_frame(x, 64.0, z)));
        }
        let drain = drain_background(&world, &uuids);
        if drain.timed_out {
            return Err("chaos-play spawn drain timed out".into());
        }
        sink.record(&drain.frames);
        // 正常刷怪：初始化触发一轮自然生成，并记录自然生物/村民目标。
        sink.record(&world.tick_natural_spawns_for(&uuids[0], SPAWN_INTERVAL_TICKS));
        let mobs = world.natural_mob_snapshot();
        let mob_count = mobs.len();
        let mut prewarmed = 0_usize;
        if !opt.cold_start {
            let coords: Vec<(i32, i32)> = positions
                .iter()
                .map(|&(x, _, z, _, _)| {
                    ((x.floor() as i64).div_euclid(16) as i32, (z.floor() as i64).div_euclid(16) as i32)
                })
                .collect();
            prewarmed = world.prewarm_chunks_parallel(
                OVERWORLD,
                &coords,
                opt.workers.max(std::thread::available_parallelism().map_or(4, |n| n.get())),
            );
        }
        // 并行 worker 与各角色行为
        let workers = opt.workers.max(1).min(players);
        let per_worker = players.div_ceil(workers);
        let groups: Vec<Vec<(usize, Uuid)>> = (0..workers)
            .map(|w| {
                uuids.iter().enumerate().skip(w * per_worker).take(per_worker)
                    .map(|(i, uuid)| (i, *uuid)).collect()
            })
            .filter(|g: &Vec<(usize, Uuid)>| !g.is_empty())
            .collect();

        let mut tick_samples = Samples::default();
        let mut tick_durations: Vec<(u64, f64)> = Vec::new();
        let mut totals = [0_u64; 8];
        let dims = [OVERWORLD, THE_NETHER, THE_END];
        for tick in 0..ticks {
            let tick_start = Instant::now();
            if tick > 0 && tick.is_multiple_of(SPAWN_INTERVAL_TICKS) {
                sink.record(&world.tick_natural_spawns_for(&uuids[0], tick));
            }
            let (mut merged, tick_counts) = std::thread::scope(|scope| {
                let handles: Vec<_> = groups.iter().map(|group| {
                    scope.spawn(|| {
                        let mut counts = [0_u64; 8];
                        let rows = group.iter().map(|&(i, uuid)| {
                            let role = i % 6;
                            let (cur_x, y, cur_z, _, _) = positions[i];
                            let speed = speeds[i];
                            let mut frames: Vec<(&'static str, Vec<u8>)> = Vec::new();
                            match role {
                                0 => {
                                    // 出生点主动打人 + 小范围随机移动
                                    let target = uuids[((i / 4) * 4) + ((i + 1) % 4)];
                                    frames.extend(world.handle_inbound_for(
                                        &uuid, &attack_frame(world.player_entity_id(&target))));
                                    counts[0] += 1;
                                    let jitter = (((tick + i as u64) % 3) as f64 - 1.0) * 0.4 * speed;
                                    frames.extend(world.handle_inbound_for(
                                        &uuid, &move_step_frame(cur_x + jitter, y, cur_z + jitter)));
                                    counts[7] += 1;
                                }
                                1 => {
                                    // 鞘翅高速跑图：gliding 标志 + 跨区块跳跃位移
                                    frames.extend(world.handle_inbound_for(
                                        &uuid, &inbound_frame(SERVERBOUND_MOVE_PLAYER_STATUS_ONLY, &[0x02])));
                                    let step = (8.0 + speed * 10.0) * (((tick + i as u64) % 4) as f64 + 1.0);
                                    let nx = cur_x + step;
                                    let nz = cur_z + step * 0.6;
                                    frames.extend(world.handle_inbound_for(
                                        &uuid, &move_step_frame(nx, y + 8.0, nz)));
                                    counts[1] += 1;
                                }
                                2 => {
                                    // 变跑酷变打村民/自然生物
                                    let jump_y = y + (((tick / 3 + i as u64) % 2) as f64 * 0.9);
                                    let nx = cur_x + (speed * 0.35) * (((tick + i as u64) % 3) as f64 - 1.0);
                                    frames.extend(world.handle_inbound_for(
                                        &uuid, &move_step_frame(nx, jump_y, cur_z)));
                                    counts[7] += 1;
                                    let target_id = if tick % 3 == 0 && !mobs.is_empty() {
                                        // 优先攻击附近自然生物/村民
                                        mobs[(i + tick as usize) % mobs.len()].1
                                    } else {
                                        world.player_entity_id(&uuids[(i + 1) % players])
                                    };
                                    frames.extend(world.handle_inbound_for(
                                        &uuid, &attack_frame(target_id)));
                                    counts[2] += 1;
                                }
                                3 => {
                                    // 珍珠炮 / 超距离传送
                                    if tick % 5 == 0 {
                                        frames.extend(world.launch_projectile(
                                            &uuid, OVERWORLD, "minecraft:ender_pearl",
                                            cur_x, y + 1.6, cur_z,
                                            (i % 360) as f32, -35.0));
                                        counts[3] += 1;
                                    }
                                    if tick % 7 == 0 {
                                        let far = (40 + (i % 12) * 8) as f64;
                                        let nx = cur_x + far * (((tick / 7 + i as u64) % 2) as f64 * 2.0 - 1.0);
                                        let nz = cur_z + far * 0.5;
                                        frames.extend(world.handle_inbound_for(
                                            &uuid, &move_step_frame(nx, y, nz)));
                                        counts[4] += 1;
                                    }
                                }
                                4 => {
                                    // 地狱传送门不断跨维度
                                    if tick % 4 == 0 {
                                        let dim = dims[((tick / 4 + i as u64) % 3) as usize];
                                        frames.extend(world.switch_dimension_for(&uuid, dim));
                                        counts[5] += 1;
                                    }
                                    let nx = cur_x + speed * 0.5;
                                    frames.extend(world.handle_inbound_for(
                                        &uuid, &move_step_frame(nx, y, cur_z)));
                                    counts[7] += 1;
                                }
                                _ => {
                                    // 滞留型药水区域效果（等效范围效果）+ 随机移速漫步
                                    if tick % 4 == 0 {
                                        let effect = [1_u32, 3, 8, 9][(i + tick as usize) % 4];
                                        frames.extend(world.apply_effect(&uuid, effect, 0, 200));
                                        counts[6] += 1;
                                    }
                                    let jitter = (((tick * 3 + i as u64) % 5) as f64 - 2.0) * 0.3 * speed;
                                    frames.extend(world.handle_inbound_for(
                                        &uuid, &move_step_frame(cur_x + jitter, y, cur_z + jitter)));
                                    counts[7] += 1;
                                }
                            }
                            frames.extend(world.on_tick_for(&uuid, tick));
                            (i, frames)
                        }).collect::<Vec<_>>();
                        (rows, counts)
                    })
                }).collect();
                let mut rows = Vec::new();
                let mut sum = [0_u64; 8];
                for h in handles {
                    let (r, c) = h.join().expect("chaos-play worker panicked");
                    rows.extend(r);
                    for k in 0..8 { sum[k] += c[k]; }
                }
                (rows, sum)
            });
            for k in 0..8 { totals[k] += tick_counts[k]; }
            merged.sort_by_key(|(i, _)| *i);
            for (_, frames) in merged { sink.record(&frames); }
            let elapsed = tick_start.elapsed();
            tick_samples.record(elapsed);
            tick_durations.push((tick, elapsed.as_secs_f64() * 1000.0));
        }
        let mut slowest = tick_durations.clone();
        slowest.sort_by(|a, b| b.1.total_cmp(&a.1));
        let slowest_ticks: Vec<Value> = slowest.into_iter().take(3)
            .map(|(tick, ms)| json!({"tick": tick, "ms": ms})).collect();
        let tail = drain_background(&world, &uuids);
        sink.record(&tail.frames);
        let sent_ok = uuids.iter().all(|uuid| {
            let c = world.center_for(uuid);
            world.sent_chunks_for(uuid) == surrounding(c.0, c.1, radius)
        });
        let actions_ok = totals[0] > 0 && totals[1] > 0 && totals[2] > 0
            && totals[3] > 0 && totals[4] > 0 && totals[5] > 0 && totals[6] > 0;
        let invariants_ok = actions_ok && !tail.timed_out;
        let stats = tick_samples.summary();
        let mspt = stats.p99_ms;
        let counters = json!({
            "players": players,
            "ticks": ticks,
            "workers": workers,
            "view_radius": radius,
            "frames": sink.frames,
            "bytes": sink.bytes,
            "level_chunks": sink.count(PACKET_LEVEL_CHUNK_WITH_LIGHT),
            "block_updates": sink.count(PACKET_BLOCK_UPDATE),
            "spawn_area_pvp": totals[0],
            "elytra_dash": totals[1],
            "parkour_mob_attack": totals[2],
            "pearl_launches": totals[3],
            "long_range_teleports": totals[4],
            "dimension_switches": totals[5],
            "lingering_effects": totals[6],
            "random_moves": totals[7],
            "natural_mobs_spawned": mob_count,
            "generated": source.generated(),
            "prewarmed_chunks": prewarmed,
            "sent_chunks_ok": sent_ok,
            "mspt_p99": mspt,
            "tick_p50_ms": stats.p50_ms,
            "tick_avg_ms": stats.avg_ms,
            "tick_max_ms": stats.max_ms,
            "slowest_ticks": slowest_ticks,
            "top_frames": sink.top_frames(6),
        });
        reports.push(sample_report(
            "chaos-play",
            players,
            ticks,
            &tick_samples,
            Some(strict_limit_ms()),
            invariants_ok,
            counters,
            format!("mspt_p99={mspt:.3}ms p50={:.3}ms pvp={} elytra={} mob={} pearl={} dim={}",
                stats.p50_ms, totals[0], totals[1], totals[2], totals[3], totals[5]),
            meta_with(base_meta, json!({"players": players, "ticks": ticks, "view_radius": radius})),
        ));
        for uuid in &uuids { world.on_exit(uuid); }
        external_bridge::uninstall();
    }
    Ok(reports)
}

pub fn run_all(opt: &Options) -> Result<Vec<ScenarioReport>, String> {
    let meta = base_meta(opt.seed, &opt.argv);
    let mut all = Vec::new();
    for scenario in &opt.scenarios {
        let reports = match scenario.as_str() {
            "all" => {
                let mut out = Vec::new();
                out.extend(chunk_encode(opt, &meta)?);
                out.extend(chunk_stream(opt, &meta)?);
                out.extend(block_edit_persist(opt, &meta)?);
                out.extend(play_tick(opt, &meta)?);
                out.extend(active_play(opt, &meta)?);
                out.extend(entity_sync(opt, &meta)?);
                out.extend(external_bridge_bench(opt, &meta)?);
                out
            }
            "chunk-encode" => chunk_encode(opt, &meta)?,
            "chunk-stream" => chunk_stream(opt, &meta)?,
            "block-edit-persist" => block_edit_persist(opt, &meta)?,
            "play-tick" => play_tick(opt, &meta)?,
            "active-play" => active_play(opt, &meta)?,
            "chaos-play" => chaos_play(opt, &meta)?,
            "entity-sync" => entity_sync(opt, &meta)?,
            "external-bridge" => external_bridge_bench(opt, &meta)?,
            other => {
                qexed_log::stderr_line(&format!("unknown scenario: {other}"));
                std::process::exit(2);
            }
        };
        all.extend(reports);
    }
    Ok(all)
}
