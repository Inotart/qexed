//! Java-compatible random sources used by the vanilla world generator:
//! `XoroshiroRandomSource`, `LegacyRandomSource`, `WorldgenRandom`,
//! `PositionalRandomFactory` and `RandomSupport` seed mixing.

use md5::{Digest, Md5};

pub const GOLDEN_RATIO_64: i64 = -7046029254386353131;
pub const SILVER_RATIO_64: i64 = 7640891576956012809;

#[inline]
pub fn mix_stafford13(mut z: i64) -> i64 {
    z = (z ^ ((z as u64) >> 30) as i64).wrapping_mul(-4658895280553007687);
    z = (z ^ ((z as u64) >> 27) as i64).wrapping_mul(-7723592293110705685);
    z ^ ((z as u64) >> 31) as i64
}

/// `RandomSupport.Seed128bit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seed128bit {
    pub lo: i64,
    pub hi: i64,
}

impl Seed128bit {
    pub fn xor(self, lo: i64, hi: i64) -> Self {
        Self {
            lo: self.lo ^ lo,
            hi: self.hi ^ hi,
        }
    }

    pub fn mixed(self) -> Self {
        Self {
            lo: mix_stafford13(self.lo),
            hi: mix_stafford13(self.hi),
        }
    }
}

pub fn upgrade_seed_to_128bit_unmixed(seed: i64) -> Seed128bit {
    let lo = seed ^ SILVER_RATIO_64;
    let hi = lo.wrapping_add(GOLDEN_RATIO_64);
    Seed128bit { lo, hi }
}

pub fn upgrade_seed_to_128bit(seed: i64) -> Seed128bit {
    upgrade_seed_to_128bit_unmixed(seed).mixed()
}

/// `RandomSupport.seedFromHashOf`: MD5 of the UTF-8 string, split into two
/// big-endian longs.
pub fn seed_from_hash_of(input: &str) -> Seed128bit {
    let digest = Md5::digest(input.as_bytes());
    let lo = i64::from_be_bytes(digest[0..8].try_into().unwrap());
    let hi = i64::from_be_bytes(digest[8..16].try_into().unwrap());
    Seed128bit { lo, hi }
}

/// `Xoroshiro128PlusPlus`.
#[derive(Debug, Clone, Copy)]
pub struct Xoroshiro128PlusPlus {
    seed_lo: i64,
    seed_hi: i64,
}

impl Xoroshiro128PlusPlus {
    pub fn new(seed_lo: i64, seed_hi: i64) -> Self {
        if (seed_lo | seed_hi) == 0 {
            Self {
                seed_lo: GOLDEN_RATIO_64,
                seed_hi: SILVER_RATIO_64,
            }
        } else {
            Self { seed_lo, seed_hi }
        }
    }

    pub fn from_seed128(seed: Seed128bit) -> Self {
        Self::new(seed.lo, seed.hi)
    }

    #[inline]
    pub fn next_long(&mut self) -> i64 {
        let s0 = self.seed_lo;
        let s1 = self.seed_hi;
        let result = s0.wrapping_add(s1).rotate_left(17).wrapping_add(s0);
        let s1x = s1 ^ s0;
        self.seed_lo = s0.rotate_left(49) ^ s1x ^ (s1x << 21);
        self.seed_hi = s1x.rotate_left(28);
        result
    }
}

/// `LegacyRandomSource` (48-bit Java LCG).
#[derive(Debug, Clone)]
pub struct LegacyRandomSource {
    seed: i64,
    gauss_next: f64,
    gauss_have: bool,
}

const LEGACY_MULTIPLIER: i64 = 25214903917;
const LEGACY_MASK: i64 = 281474976710655;

impl LegacyRandomSource {
    pub fn new(seed: i64) -> Self {
        let mut s = Self {
            seed: 0,
            gauss_next: 0.0,
            gauss_have: false,
        };
        s.set_seed(seed);
        s
    }

    pub fn set_seed(&mut self, seed: i64) {
        self.seed = (seed ^ LEGACY_MULTIPLIER) & LEGACY_MASK;
        self.gauss_have = false;
    }

    #[inline]
    pub fn next_bits(&mut self, bits: i32) -> i32 {
        self.seed = self.seed.wrapping_mul(LEGACY_MULTIPLIER).wrapping_add(11) & LEGACY_MASK;
        (self.seed >> (48 - bits)) as i32
    }

    pub fn next_int(&mut self, bound: i32) -> i32 {
        if bound <= 0 {
            panic!("Bound must be positive");
        }
        if (bound & (bound - 1)) == 0 {
            return (((bound as i64) * (self.next_bits(31) as i64)) >> 31) as i32;
        }
        loop {
            let sample = self.next_bits(31);
            let modulo = sample % bound;
            if sample.wrapping_sub(modulo).wrapping_add(bound - 1) >= 0 {
                return modulo;
            }
        }
    }

    pub fn next_long(&mut self) -> i64 {
        let upper = self.next_bits(32) as i64;
        let lower = self.next_bits(32) as i64;
        (upper << 32).wrapping_add(lower)
    }

    pub fn next_double(&mut self) -> f64 {
        let upper = self.next_bits(26) as i64;
        let lower = self.next_bits(27) as i64;
        let combined = (upper << 27).wrapping_add(lower);
        combined as f64 * (1.110223e-16f32 as f64)
    }

    pub fn next_float(&mut self) -> f32 {
        self.next_bits(24) as f32 * 5.9604645e-8f32
    }

    /// Java `LegacyRandomSource` inherits `BitRandomSource.nextBoolean()` = `next(1) != 0`,
    /// i.e. bit 47 of the 48-bit LCG state (one LCG step per call).
    #[inline]
    pub fn next_bool(&mut self) -> bool {
        self.next_bits(1) != 0
    }

    /// `RandomSource.consumeCount`: `nextInt()` called `rounds` times.
    pub fn consume_count(&mut self, rounds: usize) {
        for _ in 0..rounds {
            self.next_bits(32);
        }
    }

    /// Marsaglia polar method (`MarsagliaPolarGaussian`).
    pub fn next_gaussian(&mut self) -> f64 {
        if self.gauss_have {
            self.gauss_have = false;
            return self.gauss_next;
        }
        loop {
            let x = 2.0 * self.next_double() - 1.0;
            let y = 2.0 * self.next_double() - 1.0;
            let r2 = x * x + y * y;
            if r2 < 1.0 && r2 != 0.0 {
                let mult = (-2.0 * r2.ln() / r2).sqrt();
                self.gauss_next = y * mult;
                self.gauss_have = true;
                return x * mult;
            }
        }
    }

    pub fn fork_positional(&mut self) -> PositionalRandomFactory {
        PositionalRandomFactory::Legacy {
            seed: self.next_long(),
        }
    }
}

/// `XoroshiroRandomSource`.
#[derive(Debug, Clone)]
pub struct XoroshiroRandomSource {
    rng: Xoroshiro128PlusPlus,
    gauss_next: f64,
    gauss_have: bool,
}

impl XoroshiroRandomSource {
    pub fn new(seed: i64) -> Self {
        Self {
            rng: Xoroshiro128PlusPlus::from_seed128(upgrade_seed_to_128bit(seed)),
            gauss_next: 0.0,
            gauss_have: false,
        }
    }

    pub fn from_seed128(seed: Seed128bit) -> Self {
        Self {
            rng: Xoroshiro128PlusPlus::from_seed128(seed),
            gauss_next: 0.0,
            gauss_have: false,
        }
    }

    pub fn from_halves(lo: i64, hi: i64) -> Self {
        Self {
            rng: Xoroshiro128PlusPlus::new(lo, hi),
            gauss_next: 0.0,
            gauss_have: false,
        }
    }

    pub fn set_seed(&mut self, seed: i64) {
        self.rng = Xoroshiro128PlusPlus::from_seed128(upgrade_seed_to_128bit(seed));
        self.gauss_have = false;
    }

    #[inline]
    pub fn next_int(&mut self) -> i32 {
        self.rng.next_long() as i32
    }

    #[inline]
    pub fn next_long(&mut self) -> i64 {
        self.rng.next_long()
    }

    pub fn next_int_bound(&mut self, bound: i32) -> i32 {
        if bound <= 0 {
            panic!("Bound must be positive");
        }
        let mut random_bits = self.next_int() as u32 as u64;
        let mut multiplied = random_bits.wrapping_mul(bound as u64);
        let mut fractional = multiplied & 0xFFFF_FFFF;
        if fractional < bound as u64 {
            let threshold = ((!(bound as u32)).wrapping_add(1)) % (bound as u32);
            while fractional < threshold as u64 {
                random_bits = self.next_int() as u32 as u64;
                multiplied = random_bits.wrapping_mul(bound as u64);
                fractional = multiplied & 0xFFFF_FFFF;
            }
        }
        (multiplied >> 32) as i32
    }

    #[inline]
    fn next_bits(&mut self, bits: u32) -> i64 {
        ((self.rng.next_long() as u64) >> (64 - bits)) as i64
    }

    pub fn next_double(&mut self) -> f64 {
        self.next_bits(53) as f64 * (1.110223e-16f32 as f64)
    }

    pub fn next_float(&mut self) -> f32 {
        self.next_bits(24) as f32 * 5.9604645e-8f32
    }

    /// Java `XoroshiroRandomSource.nextBoolean()` = `(nextLong() & 1L) != 0` (LSB).
    pub fn next_bool(&mut self) -> bool {
        (self.rng.next_long() & 1) != 0
    }

    /// `RandomSource.consumeCount`: `nextInt()` called `rounds` times.
    pub fn consume_count(&mut self, rounds: usize) {
        for _ in 0..rounds {
            self.next_int();
        }
    }

    /// Marsaglia polar method (`MarsagliaPolarGaussian`).
    pub fn next_gaussian(&mut self) -> f64 {
        if self.gauss_have {
            self.gauss_have = false;
            return self.gauss_next;
        }
        loop {
            let x = 2.0 * self.next_double() - 1.0;
            let y = 2.0 * self.next_double() - 1.0;
            let r2 = x * x + y * y;
            if r2 < 1.0 && r2 != 0.0 {
                let mult = (-2.0 * r2.ln() / r2).sqrt();
                self.gauss_next = y * mult;
                self.gauss_have = true;
                return x * mult;
            }
        }
    }

    pub fn fork_positional(&mut self) -> PositionalRandomFactory {
        PositionalRandomFactory::Xoroshiro {
            lo: self.rng.next_long(),
            hi: self.rng.next_long(),
        }
    }
}

/// Uniform facade over the two vanilla random sources.
#[derive(Debug, Clone)]
pub enum RandomSource {
    Xoroshiro(XoroshiroRandomSource),
    Legacy(LegacyRandomSource),
}

impl RandomSource {
    pub fn xoroshiro(seed: i64) -> Self {
        RandomSource::Xoroshiro(XoroshiroRandomSource::new(seed))
    }

    pub fn legacy(seed: i64) -> Self {
        RandomSource::Legacy(LegacyRandomSource::new(seed))
    }

    pub fn new(legacy: bool, seed: i64) -> Self {
        if legacy {
            Self::legacy(seed)
        } else {
            Self::xoroshiro(seed)
        }
    }

    pub fn next_int(&mut self) -> i32 {
        match self {
            RandomSource::Xoroshiro(r) => r.next_int(),
            RandomSource::Legacy(r) => r.next_bits(32),
        }
    }

    pub fn next_int_bound(&mut self, bound: i32) -> i32 {
        match self {
            RandomSource::Xoroshiro(r) => r.next_int_bound(bound),
            RandomSource::Legacy(r) => r.next_int(bound),
        }
    }

    /// `RandomSource.nextIntBetweenInclusive(origin, bound)`.
    pub fn next_int_between_inclusive(&mut self, origin: i32, bound: i32) -> i32 {
        origin + self.next_int_bound(bound - origin + 1)
    }

    pub fn next_long(&mut self) -> i64 {
        match self {
            RandomSource::Xoroshiro(r) => r.next_long(),
            RandomSource::Legacy(r) => r.next_long(),
        }
    }

    pub fn next_bool(&mut self) -> bool {
        match self {
            RandomSource::Xoroshiro(r) => r.next_bool(),
            RandomSource::Legacy(r) => r.next_bool(),
        }
    }

    pub fn next_float(&mut self) -> f32 {
        match self {
            RandomSource::Xoroshiro(r) => r.next_float(),
            RandomSource::Legacy(r) => r.next_float(),
        }
    }

    pub fn next_double(&mut self) -> f64 {
        match self {
            RandomSource::Xoroshiro(r) => r.next_double(),
            RandomSource::Legacy(r) => r.next_double(),
        }
    }

    pub fn consume_count(&mut self, rounds: usize) {
        match self {
            RandomSource::Xoroshiro(r) => r.consume_count(rounds),
            RandomSource::Legacy(r) => r.consume_count(rounds),
        }
    }

    pub fn set_seed(&mut self, seed: i64) {
        match self {
            RandomSource::Xoroshiro(r) => r.set_seed(seed),
            RandomSource::Legacy(r) => r.set_seed(seed),
        }
    }

    pub fn next_gaussian(&mut self) -> f64 {
        match self {
            RandomSource::Xoroshiro(r) => r.next_gaussian(),
            RandomSource::Legacy(r) => r.next_gaussian(),
        }
    }

    pub fn fork_positional(&mut self) -> PositionalRandomFactory {
        match self {
            RandomSource::Xoroshiro(r) => r.fork_positional(),
            RandomSource::Legacy(r) => r.fork_positional(),
        }
    }
}

/// `PositionalRandomFactory`.
#[derive(Debug, Clone, Copy)]
pub enum PositionalRandomFactory {
    Xoroshiro { lo: i64, hi: i64 },
    Legacy { seed: i64 },
}

/// `Mth.getSeed(int, int, int)` in vanilla 26.4.1 bytecode:
/// `x * 3129871` is a 32-bit `imul` sign-extended via `i2l` *before* the XOR,
/// whereas `z * 116129781L` is a 64-bit `lmul`. For `|x| > 686` the 32-bit
/// product overflows and differs from `((x as i64) * 3129871)`.
#[inline]
fn vanilla_pos_seed(x: i32, y: i32, z: i32) -> i64 {
    let mut s = (x.wrapping_mul(3129871) as i64) ^ (z as i64).wrapping_mul(116129781) ^ (y as i64);
    s = s
        .wrapping_mul(s)
        .wrapping_mul(42317861)
        .wrapping_add(s.wrapping_mul(11));
    s >> 16
}

impl PositionalRandomFactory {
    pub fn at(&self, x: i32, y: i32, z: i32) -> RandomSource {
        let pos_seed = vanilla_pos_seed(x, y, z);
        match *self {
            PositionalRandomFactory::Xoroshiro { lo, hi } => {
                RandomSource::Xoroshiro(XoroshiroRandomSource::from_halves(pos_seed ^ lo, hi))
            }
            PositionalRandomFactory::Legacy { seed } => {
                RandomSource::Legacy(LegacyRandomSource::new(pos_seed ^ seed))
            }
        }
    }

    /// Equivalent to `self.at(x, y, z).next_float()` without constructing a
    /// `RandomSource`; hot path for rejected ore vein rolls.
    #[inline]
    pub fn next_float_at(&self, x: i32, y: i32, z: i32) -> f32 {
        let pos_seed = vanilla_pos_seed(x, y, z);
        match *self {
            PositionalRandomFactory::Xoroshiro { lo, hi } => {
                let mut rng = Xoroshiro128PlusPlus::new(pos_seed ^ lo, hi);
                let bits = ((rng.next_long() as u64) >> 40) as i64;
                bits as f32 * 5.9604645e-8f32
            }
            PositionalRandomFactory::Legacy { seed } => {
                let mut r = LegacyRandomSource::new(pos_seed ^ seed);
                r.next_float()
            }
        }
    }

    /// Equivalent to creating `self.at(x, y, z)` and consuming one
    /// `next_float()` draw, yielding the same subsequent state.
    #[inline]
    pub fn at_after_one_float(&self, x: i32, y: i32, z: i32) -> RandomSource {
        let pos_seed = vanilla_pos_seed(x, y, z);
        match *self {
            PositionalRandomFactory::Xoroshiro { lo, hi } => {
                let mut rng = Xoroshiro128PlusPlus::new(pos_seed ^ lo, hi);
                let _ = rng.next_long();
                RandomSource::Xoroshiro(XoroshiroRandomSource {
                    rng,
                    gauss_next: 0.0,
                    gauss_have: false,
                })
            }
            PositionalRandomFactory::Legacy { seed } => {
                let mut r = LegacyRandomSource::new(pos_seed ^ seed);
                let _ = r.next_float();
                RandomSource::Legacy(r)
            }
        }
    }

    pub fn from_hash_of(&self, name: &str) -> RandomSource {
        match *self {
            PositionalRandomFactory::Xoroshiro { lo, hi } => {
                let s = seed_from_hash_of(name).xor(lo, hi);
                RandomSource::Xoroshiro(XoroshiroRandomSource::from_seed128(s))
            }
            PositionalRandomFactory::Legacy { seed } => {
                // String.hashCode() (Java) then XOR
                let hash = java_string_hash(name);
                RandomSource::Legacy(LegacyRandomSource::new((hash as i64) ^ seed))
            }
        }
    }

    pub fn from_seed(&self, seed: i64) -> RandomSource {
        match *self {
            PositionalRandomFactory::Xoroshiro { lo, hi } => {
                RandomSource::Xoroshiro(XoroshiroRandomSource::from_halves(seed ^ lo, seed ^ hi))
            }
            PositionalRandomFactory::Legacy { .. } => {
                RandomSource::Legacy(LegacyRandomSource::new(seed))
            }
        }
    }
}

/// Java `String.hashCode()`.
pub fn java_string_hash(s: &str) -> i32 {
    let mut h: i32 = 0;
    for c in s.encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(c as i32);
    }
    h
}

/// `WorldgenRandom` (vanilla 26.4.1): extends `LegacyRandomSource` wrapping a
/// `RandomSource` and overriding `next(int bits)` and `setSeed`.
///
/// Consequently all `BitRandomSource` default methods (`nextInt(bound)`,
/// `nextLong`, `nextFloat`, `nextDouble`, `nextBoolean`) run through `next(bits)`
/// which draws from the wrapped source. Its Gaussian cache belongs to the outer
/// `LegacyRandomSource` parent and is NOT reset by `setSeed`.
#[derive(Debug, Clone)]
pub struct WorldgenRandom {
    pub source: RandomSource,
    pub count: i32,
    gauss_next: f64,
    gauss_have: bool,
}

impl WorldgenRandom {
    pub fn new(source: RandomSource) -> Self {
        Self {
            source,
            count: 0,
            gauss_next: 0.0,
            gauss_have: false,
        }
    }

    pub fn xoroshiro(seed: i64) -> Self {
        Self::new(RandomSource::xoroshiro(seed))
    }

    pub fn legacy(seed: i64) -> Self {
        Self::new(RandomSource::legacy(seed))
    }

    /// `WorldgenRandom.setSeed` delegates to the wrapped source only.
    pub fn set_seed(&mut self, seed: i64) {
        self.source.set_seed(seed);
    }

    /// `WorldgenRandom.next(int bits)`.
    pub fn next(&mut self, bits: i32) -> i32 {
        self.count += 1;
        match &mut self.source {
            RandomSource::Legacy(r) => r.next_bits(bits),
            RandomSource::Xoroshiro(r) => {
                ((r.next_long() as u64) >> (64 - bits as u32)) as u32 as i32
            }
        }
    }

    pub fn next_int(&mut self) -> i32 {
        self.next(32)
    }

    /// `BitRandomSource.nextInt(bound)` (not `LegacyRandomSource` nor inner source directly).
    pub fn next_int_bound(&mut self, bound: i32) -> i32 {
        if bound <= 0 {
            panic!("Bound must be positive");
        }
        if (bound & (bound - 1)) == 0 {
            return (((bound as i64) * (self.next(31) as i64)) >> 31) as i32;
        }
        loop {
            let sample = self.next(31);
            let modulo = sample % bound;
            if sample.wrapping_sub(modulo).wrapping_add(bound - 1) >= 0 {
                return modulo;
            }
        }
    }

    /// `BitRandomSource.nextLong()` via two `next(32)` calls (lower signed-extended).
    pub fn next_long(&mut self) -> i64 {
        let upper = self.next(32);
        let lower = self.next(32);
        ((upper as i64) << 32).wrapping_add(lower as i64)
    }

    /// Inherited `BitRandomSource.nextBoolean()` = `next(1) != 0`, which yields
    /// the sign bit of `nextLong()` for a wrapped Xoroshiro source.
    pub fn next_bool(&mut self) -> bool {
        self.next(1) != 0
    }

    pub fn next_float(&mut self) -> f32 {
        self.next(24) as f32 * 5.9604645e-8f32
    }

    pub fn next_double(&mut self) -> f64 {
        let upper = self.next(26) as i64;
        let lower = self.next(27) as i64;
        let combined = (upper << 27) + lower;
        combined as f64 * (1.110223e-16f32 as f64)
    }

    pub fn next_gaussian(&mut self) -> f64 {
        if self.gauss_have {
            self.gauss_have = false;
            return self.gauss_next;
        }
        loop {
            let x = 2.0 * self.next_double() - 1.0;
            let y = 2.0 * self.next_double() - 1.0;
            let r2 = x * x + y * y;
            if r2 < 1.0 && r2 != 0.0 {
                let mult = (-2.0 * r2.ln() / r2).sqrt();
                self.gauss_next = y * mult;
                self.gauss_have = true;
                return x * mult;
            }
        }
    }

    /// `RandomSource.nextIntBetweenInclusive(origin, bound)` via `nextInt(max - min + 1)`.
    pub fn next_int_between_inclusive(&mut self, origin: i32, bound: i32) -> i32 {
        origin + self.next_int_bound(bound - origin + 1)
    }

    /// `RandomSource.triangle(mean, spread)`: `mean + spread * (nextDouble() - nextDouble())`.
    pub fn triangle(&mut self, mean: f64, spread: f64) -> f64 {
        mean + spread * (self.next_double() - self.next_double())
    }

    pub fn triangle_f32(&mut self, mean: f32, spread: f32) -> f32 {
        mean + spread * (self.next_float() - self.next_float())
    }

    pub fn consume_count(&mut self, rounds: usize) {
        for _ in 0..rounds {
            self.next_int();
        }
    }

    /// `WorldgenRandom.fork()` delegates to `this.randomSource.fork()` (uses inner `nextLong`).
    pub fn fork(&mut self) -> RandomSource {
        match &mut self.source {
            RandomSource::Xoroshiro(r) => RandomSource::xoroshiro(r.next_long()),
            RandomSource::Legacy(r) => RandomSource::legacy(r.next_long()),
        }
    }

    pub fn set_decoration_seed(&mut self, seed: i64, chunk_x: i32, chunk_z: i32) -> i64 {
        self.set_seed(seed);
        let x_scale = self.next_long() | 1;
        let z_scale = self.next_long() | 1;
        let result = (chunk_x as i64)
            .wrapping_mul(x_scale)
            .wrapping_add((chunk_z as i64).wrapping_mul(z_scale))
            ^ seed;
        self.set_seed(result);
        result
    }

    pub fn set_feature_seed(&mut self, seed: i64, index: i32, step: i32) {
        let result = seed
            .wrapping_add(index as i64)
            .wrapping_add(10000i64.wrapping_mul(step as i64));
        self.set_seed(result);
    }

    pub fn set_large_feature_seed(&mut self, seed: i64, chunk_x: i32, chunk_z: i32) {
        self.set_seed(seed);
        let x_scale = self.next_long();
        let z_scale = self.next_long();
        let result =
            (chunk_x as i64).wrapping_mul(x_scale) ^ (chunk_z as i64).wrapping_mul(z_scale) ^ seed;
        self.set_seed(result);
    }

    pub fn set_large_feature_with_salt(&mut self, seed: i64, x: i32, z: i32, blend: i64) {
        let result = (x as i64)
            .wrapping_mul(341873128712)
            .wrapping_add((z as i64).wrapping_mul(132897987541))
            .wrapping_add(seed)
            .wrapping_add(blend);
        self.set_seed(result);
    }
}
