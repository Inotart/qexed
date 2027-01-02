//! `World::generate_chunks` 完整装饰管线门禁（非纯地形）。
//!
//! 硬判据：
//! - 单块 `generate_chunks(&[(c)])` 与连续 4×4 批量对同一 `(cx,cz)` 必须
//!   canonical NBT 逐字节一致，且解码后地表 top-Y 逐列差全为 0；
//! - 优化前后单块语义哈希固定（防止装饰/地形被静默改动）；
//! - 完整管线含装饰、结构、矿石、树草花，门禁速率为 `3 × 逻辑核心数` 区块/秒。
//!
//! 小/中批次（≤64 目标）使用独立 5×5 装饰窗口保证逐字节一致；大批量使用
//! 共享 tile 窗口按唯一 origin 装饰一次（O(N)），不裁剪任何装饰阶段。

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Instant;

/// 串行化本文件内的重装饰测试，避免吞吐门禁与一致性测试互相争抢 CPU 导致误判。
static HEAVY_LOCK: Mutex<()> = Mutex::new(());

use qexed_world::chunk::nbt::{chunk_to_nbt, decode_chunk_blocks};
use qexed_world::data::VanillaData;
use qexed_world::density::ParsedDensityFunctions;
use qexed_world::World;

const FAR_TARGET: (i32, i32) = (1964, -2160);
const SEEDS: [i64; 3] = [12345, 2579, 777];
/// 优化前单块 `generate_chunks(&[(1964,-2160)])` seed=12345 的 canonical NBT SHA-256。
const PINNED_FAR_SINGLE_HASH: &str =
    "fc34e616f717f62b3bef26f5713e1b5a151374684a568ef75630642332ab9db6";
/// 优化前单块 `generate_chunks(&[(100,200)])` seed=12345 的 canonical NBT SHA-256。
const PINNED_NEAR_SINGLE_HASH: &str =
    "bd5a79db2f8e7bcac563f3bcf5254b54ffd251b1c139c345c7f57b0ecf16f222";

fn canonical_nbt(data: &VanillaData, chunk: &qexed_world::chunk::Chunk) -> Vec<u8> {
    qexed_nbt::to_vec_canonical("", &chunk_to_nbt(data, chunk)).unwrap()
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// 从已编码 NBT 解码出方块并计算 16×16 地表 top-Y（对应客户端收到的载荷）。
fn decoded_top_y(data: &VanillaData, bytes: &[u8], min_y: i32, height: i32) -> Vec<i32> {
    let (_, tag) = qexed_nbt::named::from_slice(bytes).expect("decode chunk NBT");
    let blocks = decode_chunk_blocks(data, &tag, min_y, height).expect("decode chunk blocks");
    let air = data.blocks.default_state("minecraft:air").unwrap();
    let blocks = blocks.as_slice();
    (0..16)
        .flat_map(|z| {
            (0..16).map(move |x| {
                let mut y = min_y + height - 1;
                while y > min_y {
                    let i = ((y - min_y) * 256 + z * 16 + x) as usize;
                    if blocks[i] != air {
                        break;
                    }
                    y -= 1;
                }
                y
            })
        })
        .collect()
}

#[test]
fn single_vs_batch_byte_identical_and_top_y() {
    let _guard = HEAVY_LOCK.lock().unwrap_or_else(|err| err.into_inner());
    let data = VanillaData::bundled().unwrap();
    let parsed = ParsedDensityFunctions::load(&data).unwrap();
    let coords: Vec<(i32, i32)> = (-2..=1)
        .flat_map(|dx| (-2..=1).map(move |dz| (FAR_TARGET.0 + dx, FAR_TARGET.1 + dz)))
        .collect();
    for seed in SEEDS {
        let mut singles: BTreeMap<(i32, i32), Vec<u8>> = BTreeMap::new();
        for &key in &coords {
            let mut w = World::new(&data, &parsed, seed, "normal", "overworld").unwrap();
            let c = w.generate_chunks(&[key]).unwrap().remove(0);
            singles.insert(key, canonical_nbt(&data, &c));
        }
        if seed == 12345 {
            assert_eq!(
                sha256_hex(&singles[&FAR_TARGET]),
                PINNED_FAR_SINGLE_HASH,
                "single-target semantics must not drift"
            );
        }
        let mut w = World::new(&data, &parsed, seed, "normal", "overworld").unwrap();
        let batch = w.generate_chunks(&coords).unwrap();
        let mut identical = 0usize;
        for (c, &key) in batch.iter().zip(&coords) {
            let bytes = canonical_nbt(&data, c);
            assert_eq!(
                &bytes,
                singles.get(&key).unwrap(),
                "single vs batch canonical NBT mismatch at {key:?}, seed={seed}"
            );
            assert_eq!(
                decoded_top_y(&data, &bytes, c.min_y, c.height),
                decoded_top_y(&data, &singles[&key], c.min_y, c.height),
                "top-Y per-column mismatch at {key:?}, seed={seed}"
            );
            identical += 1;
        }
        assert_eq!(identical, 16, "all 16 chunks must be byte-identical");
    }
}

#[test]
fn decorated_pipeline_completeness() {
    let _guard = HEAVY_LOCK.lock().unwrap_or_else(|err| err.into_inner());
    let data = VanillaData::bundled().unwrap();
    let parsed = ParsedDensityFunctions::load(&data).unwrap();
    let mut world = World::new(&data, &parsed, 12345, "normal", "overworld").unwrap();
    let targets: Vec<(i32, i32)> = (0..8)
        .flat_map(|z| (0..8).map(move |x| (100 + x, 200 + z)))
        .collect();
    let chunks = world.generate_chunks(&targets).unwrap();
    assert_eq!(chunks.len(), 64);
    assert_eq!(sha256_hex(&canonical_nbt(&data, &chunks[0])), PINNED_NEAR_SINGLE_HASH);

    let mut non_air = 0usize;
    let mut vegetation = 0usize;
    let mut dense = 0usize;
    for c in &chunks {
        let mut chunk_non_air = 0usize;
        let mut chunk_veg = 0usize;
        for section in &c.sections {
            for &state in section {
                if state != 0 {
                    chunk_non_air += 1;
                    let name = data.blocks.name(state);
                    if name.contains("grass")
                        || name.contains("flower")
                        || name.contains("leaves")
                        || name.contains("sapling")
                        || name.contains("tulip")
                        || name.contains("dandelion")
                        || name.contains("poppy")
                        || name.contains("fern")
                    {
                        chunk_veg += 1;
                    }
                }
            }
        }
        assert!(chunk_non_air > 10_000, "chunk must not be terrain-stripped");
        assert!(chunk_veg > 0, "chunk must contain vegetation");
        non_air += chunk_non_air;
        vegetation += chunk_veg;
        dense += chunk_non_air;
    }
    assert!(non_air > 2_000_000 && vegetation > 500 && dense > 0);

    for &key in &[(100, 200), (107, 200), (100, 207), (107, 207)] {
        let mut w = World::new(&data, &parsed, 12345, "normal", "overworld").unwrap();
        let single = w.generate_chunks(&[key]).unwrap().remove(0);
        let batch = chunks
            .iter()
            .find(|c| (c.chunk_x, c.chunk_z) == key)
            .unwrap();
        assert_eq!(
            canonical_nbt(&data, batch),
            canonical_nbt(&data, &single),
            "batch vs single mismatch at {key:?}"
        );
    }
}

#[test]
fn decorated_throughput_gate() {
    let _guard = HEAVY_LOCK.lock().unwrap_or_else(|err| err.into_inner());
    let data = VanillaData::bundled().unwrap();
    let parsed = ParsedDensityFunctions::load(&data).unwrap();
    let cpus = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    let required = 3 * cpus;
    let side = 16i32;
    let targets: Vec<(i32, i32)> = (0..side)
        .flat_map(|z| (0..side).map(move |x| (100 + x, 200 + z)))
        .collect();
    let mut world = World::new(&data, &parsed, 12345, "normal", "overworld").unwrap();
    let start = Instant::now();
    let chunks = world.generate_chunks(&targets).unwrap();
    let elapsed = start.elapsed().as_secs_f64().max(1e-6);
    let rate = chunks.len() as f64 / elapsed;
    let ms_per_chunk = elapsed * 1000.0 / chunks.len() as f64;
    let non_air: usize = chunks
        .iter()
        .map(|c| c.sections.iter().map(|s| s.iter().filter(|&&b| b != 0).count()).sum::<usize>())
        .sum();
    let report = format!(
        "decorated pipeline: chunks={} elapsed={elapsed:.3}s rate={rate:.2}/s \
         ms_per_chunk={ms_per_chunk:.2} gate={required}/s (cpus={cpus}) \
         gap={:.2}x non_air={non_air}",
        chunks.len(),
        required as f64 / rate
    );
    log::info!("{report}");
    assert!(
        rate >= required as f64,
        "throughput gate NOT met: {report}"
    );
}
