//! Single-flight, uncached terrain benchmark. See tools/TerrainBench.java.
use qexed_world::World;
use qexed_world::chunk::nbt::chunk_to_nbt;
use qexed_world::data::VanillaData;
use qexed_world::density::ParsedDensityFunctions;
use sha2::{Digest, Sha256};
use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let seed: i64 = args.next().unwrap().parse().unwrap();
    let warmup: i32 = args.next().unwrap().parse().unwrap();
    let count: i32 = args.next().unwrap().parse().unwrap();
    let x: i32 = args.next().unwrap().parse().unwrap();
    let z: i32 = args.next().unwrap().parse().unwrap();
    let fingerprints = args.next().as_deref() == Some("--hash");
    assert!(warmup >= 0 && count > 0);
    let data = VanillaData::bundled().unwrap();
    let parsed = ParsedDensityFunctions::load(&data).unwrap();
    let mut world = World::new(&data, &parsed, seed, "minecraft:normal", "minecraft:overworld").unwrap();
    let mut elapsed = Vec::new();
    let mut heights = 0i64;
    for i in -warmup..count {
        let cx = x + i.rem_euclid(16);
        let cz = z + i.div_euclid(16);
        let start = Instant::now();
        let chunk = world.generate_chunk(cx, cz).unwrap();
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        if i >= 0 {
            elapsed.push(ms);
            heights += i64::from(chunk.heightmaps[1].as_ref().unwrap()[0] - 1);
            if fingerprints {
                let tag = chunk_to_nbt(&data, &chunk);
                let bytes = qexed_nbt::to_vec_canonical("", &tag).unwrap();
                let digest = Sha256::digest(bytes);
                let hex = sha256_hex_lower(&digest);
                qexed_log::stdout_line(&format!("{cx} {cz} {hex}"));
            }
        }
    }
    elapsed.sort_by(f64::total_cmp);
    let mean = elapsed.iter().sum::<f64>() / elapsed.len() as f64;
    qexed_log::stdout_line(&format!("Rust n={count} mean={mean:.3}ms p50={:.3}ms p95={:.3}ms chunks/s={:.2} heights={heights}",
        elapsed[elapsed.len()/2], elapsed[elapsed.len()*95/100], 1000.0/mean));
}


/// sha2 0.11 的 `Output`（GenericArray）不再实现 `LowerHex`；
/// 与旧 `format!("{:x}", digest)` 输出逐字节一致的 64 字符小写十六进制。
pub(crate) fn sha256_hex_lower(digest: &[u8]) -> String {
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}
