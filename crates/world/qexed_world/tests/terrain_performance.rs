use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use qexed_world::World;
use qexed_world::chunk::nbt::chunk_to_nbt;
use qexed_world::data::VanillaData;
use qexed_world::density::{ParsedDensityFunctions, Sampler, SamplerContext};
use qexed_world::volume::DensityVolume;
use sha2::{Digest, Sha256};

#[derive(Debug)]
struct CountSamples(Arc<dyn Sampler>, AtomicUsize);

impl Sampler for CountSamples {
    fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], volume: &DensityVolume) {
        self.1.fetch_add(volume.size(), Ordering::Relaxed);
        self.0.sample_volume(ctx, out, volume);
    }

    fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        self.1.fetch_add(1, Ordering::Relaxed);
        self.0.sample_value(ctx, x, y, z)
    }
}

#[test]
fn preliminary_surface_is_sampled_at_most_once_per_column() {
    let data = VanillaData::bundled().unwrap();
    let parsed = ParsedDensityFunctions::load(&data).unwrap();
    let mut world = World::new(&data, &parsed, 12345, "normal", "overworld").unwrap();
    let samples = Arc::new(CountSamples(world.system.preliminary_surface.clone(), AtomicUsize::new(0)));
    world.system.preliminary_surface = samples.clone();
    world.generate_chunk(1, 0).unwrap();
    let count = samples.1.load(Ordering::Relaxed);
    assert!((1..=256).contains(&count), "sampled {count} times for 256 columns");
}

#[test]
fn canonical_chunks_match_before_optimisation() {
    // 26.4.1 terrain-only golden hashes (no FEATURES decoration): Java ground
    // truth generated on the spot by VanillaChunkDump.java with
    // `generator.applyBiomeDecoration` disabled, then hashed with the same
    // canonical NBT encoding as Rust (default properties expanded, no lighting /
    // LastUpdate / InhabitedTime, isLightOn=0). All three samples match Java
    // byte-for-byte (55163 / 53767 / 66880 B), with identical heightmaps and
    // biomes. The former constants for (-579,-321,187) and (12345,1500,-2300)
    // were anchored to release `4dae2f4e4` and became stale as terrain evolved;
    // full Java truth including FEATURES differs and must not be used here.
    let data = VanillaData::bundled().unwrap();
    let parsed = ParsedDensityFunctions::load(&data).unwrap();
    for (seed,x,z,expected) in [
        (12345,-8,-1,"c5d9e722477eef1ba7de0cf3eadd91c81b66cfb013f0b9c9a556797a92ee4801"),
        (-579,-321,187,"ea928c286e148e899a39b34171c65a4c256f18101b000f13be036102f22e03b9"),
        (12345,1500,-2300,"57e72fd5feafcfd11f3b32d2749418725156c935c39dedfd23299b0981fade5e"),
    ] {
        let mut world = World::new(&data, &parsed, seed, "normal", "overworld").unwrap();
        let chunk = world.generate_chunk(x,z).unwrap();
        let bytes = qexed_nbt::to_vec_canonical("", &chunk_to_nbt(&data,&chunk)).unwrap();
        let hex = sha256_hex_lower(&Sha256::digest(bytes));
        assert_eq!(hex,expected,"{seed}: {x},{z}");
    }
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
