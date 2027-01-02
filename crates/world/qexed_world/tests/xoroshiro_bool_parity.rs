//! `RandomSource::next_bool()` 与 Java 26.4.1 `nextBoolean()` 字节码语义对齐。
//!
//! 字节码依据（`joined-26.4.1.jar`，`javap -c -p`）：
//! - `net.minecraft.world.level.levelgen.XoroshiroRandomSource.nextBoolean()`：
//!   `randomNumberGenerator.nextLong() & 1L != 0`（取 `nextLong()` 的最低位 LSB）。
//! - `net.minecraft.world.level.levelgen.LegacyRandomSource` 未覆写 `nextBoolean()`，
//!   继承 `net.minecraft.world.level.levelgen.BitRandomSource.nextBoolean()`：
//!   `next(1) != 0`；`LegacyRandomSource.next(int)` 返回
//!   `(int)(nextSeed >>> (48 - bits))`，故每次 `nextBoolean()` 只消耗 1 次 LCG 步进，
//!   取 48 位状态的第 47 位（即 `next(1)` 的结果），**不是** `(nextLong() & 1) != 0`
//!   （后者会消耗 2 次 LCG 步进）。
//! - `net.minecraft.world.level.levelgen.WorldgenRandom` 同样继承
//!   `BitRandomSource.nextBoolean()`，其 `next(int)` 对 Xoroshiro 包装源返回
//!   `nextLong() >>> (64 - bits)`，故 `WorldgenRandom.nextBoolean()` 取符号位；
//!   这与 `XoroshiroRandomSource.nextBoolean()` 的 LSB 语义是两条不同路径，均须保留。
//!
//! 黄金向量由上述 26.4.1 字节码算法独立计算，并先用 `tests/noise_vectors.rs` 中
//! Java 探针采集的 `nextLong()` 黄金值校验种子混合与两条 PRNG 递推（
//! `xoroshiro(12345).next_long() == -8118485274630516485`、
//! `legacy(12345).next_long() == 6674089274190705457`）。
//! 每条字符串为前 100 次 `next_bool()` 的结果，`"1"` = `true`，`"0"` = `false`。

use qexed_world::noise::random::{RandomSource, WorldgenRandom};

const CASES: &[(i64, &str, &str)] = &[
    (
        0,
        concat!(
            "0001110110101101110110111",
            "1011011100110111101100111",
            "0101111010100101100101000",
            "0110111110001001001101000"
        ),
        concat!(
            "1101101011000111101000000",
            "1001011001000111101111110",
            "1011110100101110000001010",
            "1011111111000001000101111"
        ),
    ),
    (
        1,
        concat!(
            "0001010011000101010010100",
            "0100000010011010010011010",
            "0010001010011101011111000",
            "0001000110101001100000111"
        ),
        concat!(
            "1000000111001011111001000",
            "0110111100101011010011011",
            "0000111100100001000010100",
            "0010001011000101001111100"
        ),
    ),
    (
        -1,
        concat!(
            "1001110100010000100011110",
            "0100110011010000101000110",
            "0100110011001000001101001",
            "0000110001010011101001110"
        ),
        concat!(
            "0001110010100001111110101",
            "0000011000110100001100100",
            "1000100001001101011101110",
            "0110011001010011001000101"
        ),
    ),
    (
        42,
        concat!(
            "1110111011110001111101111",
            "1100010010011010001100111",
            "1111110100100110110100111",
            "1111100010100101101111100"
        ),
        concat!(
            "1010010110100001011110001",
            "1010010001000101110101100",
            "0010011011010011101000000",
            "1010101100011010100011001"
        ),
    ),
    (
        12345,
        concat!(
            "1011001000011111010000000",
            "1010100110011101100011110",
            "1000010000010100011110101",
            "0101011001001111011010001"
        ),
        concat!(
            "0111100000010110011010011",
            "0010011100101100110010111",
            "0000100000010100100000111",
            "0000110110110110101111110"
        ),
    ),
    (
        i64::MIN,
        concat!(
            "1100011001010111010111010",
            "1010010011000100011001010",
            "1100111011000010001011110",
            "0101100011111110010110111"
        ),
        concat!(
            "1101101011000111101000000",
            "1001011001000111101111110",
            "1011110100101110000001010",
            "1011111111000001000101111"
        ),
    ),
    (
        i64::MAX,
        concat!(
            "1011011010111101010101100",
            "1001111100100011111100100",
            "0011100100100010111100001",
            "1001000101011101000100100"
        ),
        concat!(
            "0001110010100001111110101",
            "0000011000110100001100100",
            "1000100001001101011101110",
            "0110011001010011001000101"
        ),
    ),
];

fn bool_bits(rng: &mut RandomSource, count: usize) -> String {
    (0..count)
        .map(|_| if rng.next_bool() { '1' } else { '0' })
        .collect()
}

#[test]
fn xoroshiro_next_bool_matches_java_lsb_golden() {
    for &(seed, golden, _) in CASES {
        let actual = bool_bits(&mut RandomSource::xoroshiro(seed), 100);
        assert_eq!(actual.len(), 100);
        assert_eq!(actual, golden, "xoroshiro seed={seed}");
    }
}

#[test]
fn legacy_next_bool_matches_java_next1_golden() {
    for &(seed, _, golden) in CASES {
        let actual = bool_bits(&mut RandomSource::legacy(seed), 100);
        assert_eq!(actual.len(), 100);
        assert_eq!(actual, golden, "legacy seed={seed}");
    }
}

#[test]
fn xoroshiro_next_bool_is_lsb_of_next_long_not_sign_bit() {
    for &(seed, golden, _) in CASES {
        let mut bools = RandomSource::xoroshiro(seed);
        let mut longs = RandomSource::xoroshiro(seed);
        let mut sign_bit_matches = 0usize;
        for (i, expected) in golden.chars().enumerate() {
            let b = bools.next_bool();
            let l = longs.next_long();
            assert_eq!(b, (l & 1) != 0, "seed={seed} draw={i}");
            assert_eq!(b, expected == '1', "seed={seed} draw={i}");
            if b == ((l as u64) >> 63 != 0) {
                sign_bit_matches += 1;
            }
        }
        // 符号位语义与 LSB 语义在 100 次采样中必然有分歧，否则测试无法区分二者。
        assert!(
            sign_bit_matches < 100,
            "seed={seed}: sign-bit and LSB semantics indistinguishable"
        );
    }
}

#[test]
fn worldgen_random_next_bool_keeps_next1_top_bit_semantics() {
    for &(seed, _, _) in CASES {
        let mut wr = WorldgenRandom::xoroshiro(seed);
        let mut longs = RandomSource::xoroshiro(seed);
        for i in 0..100 {
            let b = wr.next_bool();
            let l = longs.next_long();
            // WorldgenRandom.next(int) -> nextLong() >>> 63 当 bits = 1
            assert_eq!(b, ((l as u64) >> 63) != 0, "seed={seed} draw={i}");
        }
        assert_eq!(wr.count, 100);
    }
}
