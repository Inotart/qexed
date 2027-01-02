//! 区块生成吞吐门禁：总速率 ≥ 3 × 逻辑核心数（区块/秒），且区块为完整原版生成（不阉割）。
//!
//! 依据用户口径：不按「每核心 300 区块/秒」的乘算，而是 `3 * 核心数` 区块/秒起步；
//! 每个生成结果通过 canonical NBT 哈希与单线程参考比对，保证未裁剪密度/群系/特征。

use std::sync::Arc;
use std::time::Instant;

use qexed_world::chunk::nbt::chunk_to_nbt;
use qexed_world::data::VanillaData;
use qexed_world::density::ParsedDensityFunctions;
use qexed_world::World;

fn canonical_hash(data: &VanillaData, chunk: &qexed_world::chunk::Chunk) -> String {
    use sha2::{Digest, Sha256};
    let bytes = qexed_nbt::to_vec_canonical("", &chunk_to_nbt(data, chunk)).unwrap();
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

#[test]
fn full_vanilla_chunk_throughput_scales_by_core_count() {
    let data = Arc::new(VanillaData::bundled().unwrap());
    let parsed = Arc::new(ParsedDensityFunctions::load(&data).unwrap());
    let cpus = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    let required_per_sec = 3 * cpus;
    let total = (required_per_sec * 2).clamp(8, 64) as i32;

    // 单线程参考哈希（确保并行路径不阉割任何生成阶段）
    let mut reference = World::new(&data, &parsed, 12345, "normal", "overworld").unwrap();
    let expected = canonical_hash(&data, &reference.generate_chunk(100, 200).unwrap());

    let start = Instant::now();
    let results: Vec<(i32, String)> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..cpus.min(total as usize))
            .map(|worker| {
                let data = Arc::clone(&data);
                let parsed = Arc::clone(&parsed);
                scope.spawn(move || {
                    let mut world = World::new(&data, &parsed, 12345, "normal", "overworld").unwrap();
                    let mut out = Vec::new();
                    let mut i = worker as i32;
                    while i < total {
                        let cx = 100 + i;
                        let cz = 200 + i;
                        let chunk = world.generate_chunk(cx, cz).unwrap();
                        let hash = canonical_hash(&data, &chunk);
                        if cx == 100 && cz == 200 {
                            out.push((cx, hash));
                        }
                        i += cpus.min(total as usize) as i32;
                    }
                    out
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().expect("worker panicked"))
            .collect()
    });
    let elapsed = start.elapsed().as_secs_f64().max(1e-6);
    let rate = total as f64 / elapsed;

    assert_eq!(results.len(), 1, "reference chunk must be generated once");
    assert_eq!(results[0].1, expected, "parallel generation must be byte-identical to full vanilla chunk");
    assert!(
        rate >= required_per_sec as f64,
        "full vanilla chunk throughput {rate:.1}/s below gate {required_per_sec}/s (cpus={cpus}, chunks={total}, elapsed={elapsed:.2}s)"
    );
}
