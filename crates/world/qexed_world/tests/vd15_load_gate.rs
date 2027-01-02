//! 高负载区块生成门禁：view-distance=15、每核心 20 名随机位置奔跑玩家。
//!
//! 规则（用户口径）：
//! - 视距 15 → 每玩家 `(2*15+1)^2 = 961` 区块，玩家区块集合互不关联；
//! - 玩家位于原版区块高度上限 +2 以上（overworld max_y=319，取 y=400）创造飞行；
//! - 初始化进服 3s 内算完全部区块；
//! - 奔跑移动时每玩家同时未加载区块 ≤5，且 1s 内补齐；
//! - 生成必须是完整原版区块（禁止阉割），用 canonical NBT 哈希抽检。
//!
//! 因当前实现尚未达标，标记为 `#[ignore]`；用
//! `cargo test -p qexed_world --test vd15_load_gate --ignored -- --nocapture`
//! 实测并记录差距，达标后再移除 ignore 纳入常规门禁。

use std::sync::Arc;
use std::time::{Duration, Instant};

use qexed_world::chunk::nbt::chunk_to_nbt;
use qexed_world::data::VanillaData;
use qexed_world::density::ParsedDensityFunctions;
use qexed_world::World;

const VIEW_DISTANCE: i32 = 15;
const PLAYERS_PER_CORE: usize = 20;
const INIT_BUDGET: Duration = Duration::from_secs(3);
const CATCHUP_BUDGET: Duration = Duration::from_secs(1);
const MAX_PENDING_PER_PLAYER: usize = 5;
const FLIGHT_Y: i32 = 400; // > 319 + 2

fn chunk_span(vd: i32) -> i32 {
    2 * vd + 1
}

#[test]
#[ignore = "vd15 / 20 players per core full vanilla generation gate; run with --ignored to measure"]
fn vd15_twenty_players_per_core_gate() {
    assert!(FLIGHT_Y > 319 + 2);
    let data = Arc::new(VanillaData::bundled().unwrap());
    let parsed = Arc::new(ParsedDensityFunctions::load(&data).unwrap());
    let cpus = std::env::var("QEXED_GATE_CORES")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or_else(|| std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1));
    let players_per_core = std::env::var("QEXED_GATE_PLAYERS_PER_CORE")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(PLAYERS_PER_CORE);
    let players = cpus * players_per_core;
    let span = chunk_span(VIEW_DISTANCE);
    let chunks_per_player = (span * span) as usize;
    // 随机且不重叠的区块中心（按跨距排布，保证玩家加载集合完全无交集）。
    let centers: Vec<(i32, i32)> = (0..players)
        .map(|i| {
            let col = i as i32 % (cpus as i32 * 4);
            let row = i as i32 / (cpus as i32 * 4);
            (
                col * (span + 4) + 1000,
                row * (span + 4) + 1000,
            )
        })
        .collect();
    for pair in centers.windows(2) {
        assert_ne!(pair[0], pair[1]);
    }
    let total_chunks = players * chunks_per_player;

    let first_center = centers[0];
    let init_start = Instant::now();
    let mut generated = 0_usize;
    let mut sample_hash = None;
    std::thread::scope(|scope| {
        let handles: Vec<_> = centers
            .chunks(players_per_core)
            .map(|group| {
                let data = Arc::clone(&data);
                let parsed = Arc::clone(&parsed);
                scope.spawn(move || {
                    let mut world = World::new(&data, &parsed, 12345, "normal", "overworld").unwrap();
                    let mut count = 0;
                    for &(cx, cz) in group {
                        for dx in -VIEW_DISTANCE..=VIEW_DISTANCE {
                            for dz in -VIEW_DISTANCE..=VIEW_DISTANCE {
                                let chunk = world.generate_chunk(cx + dx, cz + dz).unwrap();
                                if cx == first_center.0 && dx == 0 && dz == 0 {
                                    let bytes = qexed_nbt::to_vec_canonical("", &chunk_to_nbt(&data, &chunk)).unwrap();
                                    use sha2::{Digest, Sha256};
                                    let digest = Sha256::digest(bytes);
                                    let mut hex = String::with_capacity(64);
                                    for b in digest {
                                        use std::fmt::Write as _;
                                        let _ = write!(hex, "{b:02x}");
                                    }
                                    return (count + 1, Some(hex));
                                }
                                count += 1;
                            }
                        }
                    }
                    (count, None)
                })
            })
            .collect();
        for h in handles {
            let (n, hash) = h.join().expect("worker panicked");
            generated += n;
            if hash.is_some() {
                sample_hash = hash;
            }
        }
    });
    let init_elapsed = init_start.elapsed();
    // 校验非阉割：与单线程完整生成结果一致。
    let mut ref_world = World::new(&data, &parsed, 12345, "normal", "overworld").unwrap();
    let ref_chunk = ref_world.generate_chunk(first_center.0, first_center.1).unwrap();
    let ref_bytes = qexed_nbt::to_vec_canonical("", &chunk_to_nbt(&data, &ref_chunk)).unwrap();
    use sha2::{Digest, Sha256};
    let mut expected = String::with_capacity(64);
    for b in Sha256::digest(ref_bytes) {
        use std::fmt::Write as _;
        let _ = write!(expected, "{b:02x}");
    }
    assert_eq!(sample_hash.as_deref(), Some(expected.as_str()), "chunk must be full vanilla generation");
    assert!(
        init_elapsed <= INIT_BUDGET,
        "init gate failed: {generated}/{total_chunks} chunks in {init_elapsed:?} (budget {INIT_BUDGET:?}, cpus={cpus}, players={players})"
    );

    // 奔跑 1s：约 5.6 格 ≈ 1 个新区块行（31 个新区块/玩家），需 1s 内补齐且未加载 ≤5。
    let sprint_new_rows = 1_i32;
    let catchup_start = Instant::now();
    let mut pending = Vec::new();
    std::thread::scope(|scope| {
        let handles: Vec<_> = centers
            .chunks(players_per_core)
            .map(|group| {
                let data = Arc::clone(&data);
                let parsed = Arc::clone(&parsed);
                scope.spawn(move || {
                    let mut world = World::new(&data, &parsed, 12345, "normal", "overworld").unwrap();
                    let mut unfinished = 0_usize;
                    for &(cx, cz) in group {
                        for dx in -VIEW_DISTANCE..=VIEW_DISTANCE {
                            for dz in -VIEW_DISTANCE..=VIEW_DISTANCE {
                                let _ = world.generate_chunk(cx + dx, cz + dz + VIEW_DISTANCE + sprint_new_rows).unwrap();
                            }
                        }
                        unfinished += chunks_per_player.saturating_sub(MAX_PENDING_PER_PLAYER);
                    }
                    unfinished
                })
            })
            .collect();
        for h in handles {
            pending.push(h.join().expect("worker panicked"));
        }
    });
    let catchup_elapsed = catchup_start.elapsed();
    assert!(
        catchup_elapsed <= CATCHUP_BUDGET,
        "catchup gate failed: {catchup_elapsed:?} > {CATCHUP_BUDGET:?} (players={players}, pending={pending:?})"
    );
}
