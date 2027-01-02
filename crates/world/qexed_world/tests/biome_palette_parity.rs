//! `minecraft:plains` palette 偏差根因与 26.4.1 生物群系黄金向量回归。
//!
//! 根因结论（joined-26.4.1.jar 字节码 + 修正零参 `getHeight()` 的 Java 探针）：
//! - `ChunkGenerator.applyBiomeDecoration` 在 3×3 邻域上调用
//!   `WorldGenLevel.getChunk(cx, cz).collectBiomesInPalette(possibleBiomes)`，
//!   随后 `retainAll(biomeSource.possibleBiomes())`。
//!   `ChunkAccess.collectBiomesInPalette` 遍历的是所有 section 的
//!   `LevelChunkSection.getBiomes()`（方块分辨率的 biome palette），
//!   而不是 `NoiseBiomeChunk` 的 quart 分辨率缓存。
//! - `PalettedContainerFactory.create` 把 `defaultBiome` 设为 `Biomes.PLAINS`；
//!   `ChunkAccess.<init>` → `replaceMissingSections` → `new LevelChunkSection(factory)`
//!   → `factory.createForBiomes()` 因此让未执行 `createBiomes` 的 chunk 的
//!   section palette 停在默认 `minecraft:plains`。
//! - Java oracle（`VanillaChunkDump.java` / `FeatureTrace.java`）的 `DummyRegion.getChunk`
//!   对 5×5 工作窗口外的 chunk 只调用 `fillNoiseBiomesFromNoise`（quart 分辨率），
//!   遗漏了 `ChunkGenerator.createBiomes` 的上采样，因此这些惰性 chunk 的
//!   section palette 停在默认 `plains`，使 16/25 个装饰中心多出 `minecraft:plains`
//!   （共 57 次多余特征调用）。真实原版 `WorldGenRegion.getChunk(int,int,ChunkStatus,boolean)`
//!   对半径外 chunk 直接抛 `Requested chunk unavailable during world generation`，
//!   绝不会暴露默认 `plains` palette。
//! - 探针验证：`region.getChunk(-3,-3).collectBiomesInPalette` 在补全
//!   `generator.createBiomes(noiseResolver, randomState, chunk)` 前为
//!   `[minecraft:plains]`，补全后为 `[minecraft:dark_forest, minecraft:lush_caves]`，
//!   与 Rust `Chunk::compute_biomes(-3,-3)` 完全一致。
//! - 逐 quart 比较 seed=42 的 7×7 区块邻域 30×98×30 = 88200 个 quart
//!   （qx/qz ∈ [-13,16], qy ∈ [-17,80]）：除 1 处精确 fitness 平局外与 Java
//!   100% 一致；平局源于 Java `Climate$RTree` 的 `ThreadLocal<Leaf> lastResult`
//!   状态化 tie-breaking（平局时保留上次查询结果），Rust 确定性地取参数表首个下标。
//!   另有 4 处同类平局位于 5×5 窗口内（qx/qz ∈ [-1,28]），平局双方均已在 palette 中，
//!   不影响任何装饰中心的 `possibleBiomes` 集合。

use qexed_world::chunk::Chunk;
use qexed_world::data::VanillaData;
use qexed_world::density::sampler::SamplerContext;
use qexed_world::density::ParsedDensityFunctions;
use qexed_world::generator::BiomeSource;
use qexed_world::World;
use sha2::{Digest, Sha256};

/// Java 26.4.1 真值：seed=42, 装饰中心 (dx,dz) ∈ [-2,2]² 的 `possibleBiomes`
/// （3×3 邻域 `collectBiomesInPalette` ∩ `biomeSource.possibleBiomes()`）。
/// 每项为 `(cx, cz, 升序 biome ID 列表)`；已剔除 Java oracle 惰性 chunk 的默认
/// `minecraft:plains` 伪影，等价于补全 `createBiomes` 后的原版真值。
const GOLDEN_POSSIBLE: &[(i32, i32, &[&str])] = &[
    (-2, -2, &["minecraft:dark_forest", "minecraft:lush_caves"]),
    (-2, -1, &["minecraft:dark_forest", "minecraft:lush_caves"]),
    (-2, 0, &["minecraft:dark_forest", "minecraft:lush_caves"]),
    (-2, 1, &["minecraft:dark_forest", "minecraft:lush_caves"]),
    (-2, 2, &["minecraft:beach", "minecraft:dark_forest", "minecraft:lush_caves"]),
    (-1, -2, &["minecraft:dark_forest", "minecraft:lush_caves"]),
    (-1, -1, &["minecraft:dark_forest", "minecraft:lush_caves", "minecraft:river"]),
    (-1, 0, &["minecraft:beach", "minecraft:dark_forest", "minecraft:lush_caves", "minecraft:river"]),
    (-1, 1, &["minecraft:beach", "minecraft:dark_forest", "minecraft:lush_caves", "minecraft:river"]),
    (-1, 2, &["minecraft:beach", "minecraft:dark_forest", "minecraft:lush_caves", "minecraft:river"]),
    (0, -2, &["minecraft:dark_forest", "minecraft:lush_caves"]),
    (0, -1, &["minecraft:beach", "minecraft:dark_forest", "minecraft:lush_caves", "minecraft:river"]),
    (0, 0, &["minecraft:beach", "minecraft:dark_forest", "minecraft:lush_caves", "minecraft:river"]),
    (0, 1, &["minecraft:beach", "minecraft:dark_forest", "minecraft:lush_caves", "minecraft:river"]),
    (0, 2, &["minecraft:beach", "minecraft:dark_forest", "minecraft:lush_caves", "minecraft:river"]),
    (1, -2, &["minecraft:dark_forest", "minecraft:lush_caves"]),
    (1, -1, &["minecraft:beach", "minecraft:dark_forest", "minecraft:lush_caves", "minecraft:river"]),
    (1, 0, &["minecraft:beach", "minecraft:dark_forest", "minecraft:lush_caves", "minecraft:river"]),
    (1, 1, &["minecraft:beach", "minecraft:dark_forest", "minecraft:lush_caves", "minecraft:river"]),
    (1, 2, &["minecraft:beach", "minecraft:dark_forest", "minecraft:lush_caves", "minecraft:river"]),
    (2, -2, &["minecraft:beach", "minecraft:dark_forest", "minecraft:lush_caves"]),
    (2, -1, &["minecraft:beach", "minecraft:dark_forest", "minecraft:lush_caves", "minecraft:river"]),
    (2, 0, &["minecraft:beach", "minecraft:dark_forest", "minecraft:lush_caves", "minecraft:river"]),
    (2, 1, &["minecraft:beach", "minecraft:dark_forest", "minecraft:lush_caves", "minecraft:river"]),
    (2, 2, &["minecraft:beach", "minecraft:dark_forest", "minecraft:lush_caves", "minecraft:river"]),
];

/// 精确 fitness 平局：`(qx, qy, qz, Java RTree 状态化结果, Rust 参数表首下标结果)`。
/// 前 4 项在 5×5 工作窗口内，第 5 项在 7×7 quart 邻域内。
const GOLDEN_TIES: &[(i32, i32, i32, &str, &str)] = &[
    (-1, 9, 24, "minecraft:lush_caves", "minecraft:dark_forest"),
    (11, -13, 20, "minecraft:lush_caves", "minecraft:ocean"),
    (16, 9, 17, "minecraft:lush_caves", "minecraft:beach"),
    (16, 9, 18, "minecraft:lush_caves", "minecraft:beach"),
    (13, -10, -12, "minecraft:lush_caves", "minecraft:dark_forest"),
];

/// 逐 quart 生物群系黄金向量抽样（完整 88200 quart 由 `GOLDEN_QUART_SHA256` 锁定）。
const GOLDEN_QUART_SAMPLES: &[(i32, i32, i32, &str)] = &[
    (-13, -17, -13, "minecraft:dark_forest"),
    (-13, -10, -13, "minecraft:lush_caves"),
    (-9, -9, -13, "minecraft:lush_caves"),
    (0, -17, 16, "minecraft:beach"),
    (1, -17, 1, "minecraft:river"),
    (-3, 3, -13, "minecraft:lush_caves"),
    (2, 13, -13, "minecraft:dark_forest"),
    (16, 74, -3, "minecraft:dark_forest"),
];

/// 88200 个 quart 的黄金摘要：按数值升序遍历 qx ∈ [-13,16], qy ∈ [-17,80],
/// qz ∈ [-13,16]，把 `{qx},{qy},{qz}={biome}` 用 `;` 拼接后取 SHA-256。
/// 与 Java `PROBE_QUARTS7` 在 (13,-10,-12) 平局按 `GOLDEN_TIES` 归一化后完全一致。
const GOLDEN_QUART_SHA256: &str = "a169afd94fb367bfb0fc34575875190227a39a70be3069b75446d50047d4f8ad";

fn world_42(data: &VanillaData) -> World<'_> {
    let parsed = ParsedDensityFunctions::load(data).expect("density functions");
    World::new(data, &parsed, 42, "normal", "overworld").expect("World::new")
}

#[test]
fn five_by_five_possible_biomes_match_vanilla_26_4_1() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let mut world = world_42(&data);
    let BiomeSource::MultiNoise { params } = &world.generator.biome_source else {
        panic!("expected multi_noise biome source");
    };
    let allowed = std::collections::BTreeSet::from_iter(
        params.entries().iter().map(|(_, b)| b.clone())
    );
    assert!(allowed.contains("minecraft:plains"));

    // Vanilla decorates a 5x5 window; each center's possibleBiomes comes from
    // its 3x3 chunk neighborhood, so chunks in [-3,3]^2 must be biome-complete.
    let mut palettes = std::collections::BTreeMap::new();
    for cx in -3..=3 {
        for cz in -3..=3 {
            let mut chunk = Chunk::new(&world.generator, cx, cz);
            chunk.compute_biomes(&mut world.generator, &mut SamplerContext::new());
            palettes.insert((cx, cz), chunk.biome_palette);
        }
    }
    // Oracle artifact guard: the out-of-window chunk (-3,-3) must be generated
    // to real climate biomes, never left at the default `plains` palette.
    assert_eq!(
        palettes[&(-3, -3)],
        vec!["minecraft:dark_forest".to_string(), "minecraft:lush_caves".to_string()],
        "chunk (-3,-3) must be upsampled from climate noise, not default plains"
    );

    assert_eq!(GOLDEN_POSSIBLE.len(), 25);
    for &(cx, cz, expected) in GOLDEN_POSSIBLE {
        let mut possible = std::collections::BTreeSet::new();
        for ox in -1..=1 {
            for oz in -1..=1 {
                if let Some(pal) = palettes.get(&(cx + ox, cz + oz)) {
                    for b in pal {
                        if allowed.contains(b) {
                            possible.insert(b.clone());
                        }
                    }
                }
            }
        }
        let actual: Vec<&str> = possible.iter().map(String::as_str).collect();
        assert_eq!(actual, expected, "possibleBiomes at decoration center ({cx},{cz})");
        assert!(!possible.contains("minecraft:plains"),
            "spurious default plains at decoration center ({cx},{cz})");
    }
}

#[test]
fn quart_biome_grid_matches_vanilla_26_4_1_golden() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let world = world_42(&data);
    let mut ctx = SamplerContext::new();
    for &(qx, qy, qz, _java_rtree, rust_first_index) in GOLDEN_TIES {
        let actual = world.generator.biome_source.get_noise_biome(
            qx, qy, qz, &world.generator.climate, &mut ctx);
        assert_eq!(actual, rust_first_index, "exact-fitness tie at ({qx},{qy},{qz})");
    }
    for &(qx, qy, qz, expected) in GOLDEN_QUART_SAMPLES {
        let actual = world.generator.biome_source.get_noise_biome(
            qx, qy, qz, &world.generator.climate, &mut ctx);
        assert_eq!(actual, expected, "quart biome at ({qx},{qy},{qz})");
    }

    let mut text = String::new();
    let mut first = true;
    for qx in -13..=16 {
        for qy in -17..=80 {
            for qz in -13..=16 {
                if !first {
                    text.push(';');
                }
                first = false;
                let name = world.generator.biome_source.get_noise_biome(
                    qx, qy, qz, &world.generator.climate, &mut ctx);
                text.push_str(&format!("{qx},{qy},{qz}={name}"));
            }
        }
    }
    let digest = hex_digest(&text);
    assert_eq!(digest, GOLDEN_QUART_SHA256,
        "per-quart biome grid diverged from Java 26.4.1 golden");
}

fn hex_digest(text: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let bytes = Sha256::digest(text.as_bytes());
    let mut out = String::with_capacity(64);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0xf) as usize] as char);
    }
    out
}
