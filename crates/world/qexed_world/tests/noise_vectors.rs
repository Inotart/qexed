//! Golden vectors captured from the official Minecraft 26.4.1 server jar
//! (deobfuscated `net.minecraft.world.level.levelgen` classes) via a Java probe.

use qexed_world::noise::normal::NormalNoise;
use qexed_world::noise::perlin::{Noise, PerlinNoise};
use qexed_world::noise::random::RandomSource;
use qexed_world::noise::simplex::SimplexNoise;

#[test]
fn xoroshiro_and_legacy_vectors() {
    let mut r = RandomSource::xoroshiro(12345);
    assert_eq!(r.next_long(), -8118485274630516485);
    assert_eq!(r.next_int_bound(100), 81);
    assert_eq!(r.next_double(), 0.22463341054438923);

    let mut l = RandomSource::legacy(12345);
    assert_eq!(l.next_long(), 6674089274190705457);
    assert_eq!(l.next_int_bound(100), 41);
    assert_eq!(l.next_double(), 0.9171147023602031);
}

#[test]
fn perlin_vectors() {
    let mut r = RandomSource::xoroshiro(12345);
    let p = PerlinNoise::new(&mut r);
    assert_eq!(p.get(0.5, 0.25, 0.125), -0.21013093f32);
    assert_eq!(p.get(-12.3, 45.6, 78.9), -0.23661116f32);
}

#[test]
fn normal_noise_vectors() {
    let nn = NormalNoise::create_parity(-9, &[1.0, 1.0, 2.0, 2.0, 2.0, 1.0, 1.0, 1.0, 1.0]);
    let mut r = RandomSource::xoroshiro(12345);
    let noise = nn.create(&mut r);
    assert_eq!(noise.get(0.5, 0.25, 0.125), -0.073623426f32);
    assert_eq!(noise.get(123.5, -40.25, 999.125), -0.2078144f32);
}

#[test]
fn simplex_temperature_noise_vectors() {
    let mut frozen_random = RandomSource::legacy(3456);
    let f0 = SimplexNoise::new(&mut frozen_random, true);
    let f1 = SimplexNoise::new(&mut frozen_random, true);
    let f2 = SimplexNoise::new(&mut frozen_random, true);
    let mut iter_random = RandomSource::legacy(3456);
    let iter_noises: Vec<_> = [(1.0, 0.14285715f32), (0.5, 0.2857143), (0.25, 0.5714286)]
        .into_iter()
        .map(|(frequency, amplitude)| {
            (
                SimplexNoise::new(&mut iter_random, true),
                frequency,
                amplitude,
            )
        })
        .collect();
    assert_eq!(
        iter_noises[0].0.get2(123.0 * 0.05, -456.0 * 0.05),
        0.29938835f32
    );
    assert_eq!(f0.get2(123.0 * 0.05, -456.0 * 0.05), 0.29938835f32);
    assert_eq!(
        f1.get2(123.0 * 0.05 * 0.5, -456.0 * 0.05 * 0.5),
        0.1919652f32
    );
    assert_eq!(
        f2.get2(123.0 * 0.05 * 0.25, -456.0 * 0.05 * 0.25),
        -0.19622636f32
    );

    let mut info_random = RandomSource::legacy(2345);
    let info = SimplexNoise::new(&mut info_random, true);
    assert_eq!(info.get2(123.0 * 0.2, -456.0 * 0.2), -0.4202937f32);
    assert_eq!(info.get2(123.0 * 0.09, -456.0 * 0.09), -0.33426246f32);

    let mut temperature_random = RandomSource::legacy(1234);
    let temperature = SimplexNoise::new(&mut temperature_random, true);
    assert_eq!(
        temperature.get2((123.0f32 / 8.0) as f64, (-456.0f32 / 8.0) as f64),
        -0.51466316f32
    );
}
