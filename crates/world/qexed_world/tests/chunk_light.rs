//! qexed_world 26.4.1 光照与区块 NBT 语义验收（不依赖 Java oracle）。
//!
//! 直接调用 qexed_world::chunk::nbt::light 与 chunk_to_nbt_with_light API，
//! 断言每节 2048 字节、全空气天空光 15、实心方块遮挡与邻格衰减，
//! 以及 5x5 padding 邻域光照；默认 chunk_to_nbt 的无光照规范输出保持不变。

use std::collections::HashMap;

use qexed_nbt::Tag;
use qexed_world::chunk::nbt::light::{
    LIGHT_SECTION_BYTES, LIGHT_SECTION_CELLS, compute_chunk_light, compute_neighborhood_light,
    light_dampening, light_emission, pack_section_nibbles,
};
use qexed_world::chunk::nbt::{
    chunk_to_nbt, chunk_to_nbt_with_light, chunk_to_nbt_with_neighborhood,
};
use qexed_world::chunk::{Chunk, SECTION_SIZE};
use qexed_world::data::qexed_bridge;
use qexed_world::data::VanillaData;

const MIN_Y: i32 = -64;
const HEIGHT: i32 = 384;
const SECTIONS: usize = (HEIGHT / 16) as usize;

fn empty_chunk(cx: i32, cz: i32) -> Chunk {
    Chunk {
        chunk_x: cx,
        chunk_z: cz,
        min_y: MIN_Y,
        height: HEIGHT,
        sections: vec![vec![0u32; SECTION_SIZE]; SECTIONS],
        biome_palette: vec!["minecraft:plains".into()],
        biome_cells: vec![0u16; (HEIGHT as usize) * 256],
        heightmaps: std::array::from_fn(|_| None),
    }
}

fn set_block(chunk: &mut Chunk, x: usize, y: i32, z: usize, state: u32) {
    let sy = ((y - MIN_Y) >> 4) as usize;
    let ly = ((y - MIN_Y) & 15) as usize;
    chunk.sections[sy][(ly << 8) | (z << 4) | x] = state;
}

fn level(levels: &[Vec<u8>], x: usize, y: i32, z: usize) -> u8 {
    let sy = ((y - MIN_Y) >> 4) as usize;
    let ly = ((y - MIN_Y) & 15) as usize;
    levels[sy][(ly << 8) | (z << 4) | x]
}

fn section_bytes(sec: &HashMap<String, Tag>, key: &str) -> Vec<u8> {
    match sec.get(key) {
        Some(Tag::ByteArray(v)) => v.iter().map(|&b| b as u8).collect(),
        other => panic!("section missing {key}: {other:?}"),
    }
}

fn nth_section(nbt: &Tag, index: usize) -> &HashMap<String, Tag> {
    let Tag::Compound(root) = nbt else {
        panic!("NBT root is not compound");
    };
    let Some(Tag::List(_, sections)) = root.get("sections") else {
        panic!("NBT missing sections");
    };
    let Tag::Compound(sec) = &sections[index] else {
        panic!("section is not compound");
    };
    sec.as_ref()
}

fn root_byte(nbt: &Tag, key: &str) -> i8 {
    let Tag::Compound(root) = nbt else {
        panic!("NBT root is not compound");
    };
    match root.get(key) {
        Some(Tag::Byte(v)) => *v,
        other => panic!("NBT missing {key}: {other:?}"),
    }
}

#[test]
fn light_properties_match_vanilla_26_4_1_export() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    assert_eq!(light_emission(0), 0);
    assert_eq!(light_dampening(0), 0, "air propagates skylight down");
    for (name, expected_dampening) in [
        ("minecraft:stone", 15),
        ("minecraft:water", 1),
        ("minecraft:glass", 0),
        ("minecraft:oak_leaves", 1),
        ("minecraft:glowstone", 15),
        ("minecraft:lava", 1),
        ("minecraft:torch", 0),
    ] {
        let id = data.blocks.require_default(name);
        assert_eq!(
            light_dampening(id),
            expected_dampening,
            "dampening mismatch for {name}"
        );
    }
    assert_eq!(
        light_emission(data.blocks.require_default("minecraft:glowstone")),
        15
    );
    assert_eq!(
        light_emission(data.blocks.require_default("minecraft:lava")),
        15
    );
    assert_eq!(
        light_emission(data.blocks.require_default("minecraft:torch")),
        14
    );

    // 与 qexed_block (F2) 全量 37,840 状态核对发射表：
    // F2 的 light_emission 是部分导出（遗漏 candle / sea_pickle / light 等），
    // 且误标 glow_lichen 无面状态 / 未点亮 copper_bulb；本表以 joined-26.4.1.jar 导出为准。
    assert_eq!(data.blocks.max_state_id as usize + 1, qexed_block::STATE_COUNT);
    let mut lower_than_f2: Vec<(u32, u8, u8)> = Vec::new();
    let mut higher_than_f2 = 0usize;
    for id in 0..qexed_block::STATE_COUNT as u32 {
        let block_emission = qexed_bridge::light_emission(id);
        let ours = light_emission(id);
        if ours < block_emission {
            lower_than_f2.push((id, ours, block_emission));
        } else if ours > block_emission {
            higher_than_f2 += 1;
        }
    }
    let unexpected_lower: Vec<_> = lower_than_f2
        .iter()
        .filter(|&&(id, _, _)| {
            let name = qexed_block::STATE_NAMES[id as usize];
            !name.contains("glow_lichen") && !name.contains("copper_bulb")
        })
        .collect();
    assert!(
        unexpected_lower.is_empty(),
        "emission unexpectedly lower than qexed_block: {:?}",
        unexpected_lower.iter().take(16).collect::<Vec<_>>()
    );
    assert_eq!(
        lower_than_f2.len(),
        9,
        "F2 over-report states: {:?}",
        lower_than_f2
    );
    assert!(higher_than_f2 >= 100, "F2 partial export should miss many states");
    // 原版 26.4.1 代表性发射值（joined-26.4.1.jar BlockState.getLightEmission）。
    assert_eq!(light_emission(10537), 7, "vanilla glow_lichen with face emits 7");
    assert_eq!(light_emission(10664), 0, "vanilla glow_lichen without face emits 0");
    assert_eq!(
        light_emission(data.blocks.require_default("minecraft:sea_pickle")),
        6,
        "vanilla waterlogged sea_pickle[pickles=1] emits 6 (3 + 3*1)"
    );
    assert_eq!(light_emission(14797), 1, "vanilla light[level=1] emits 1");
    assert_eq!(light_emission(14825), 15, "vanilla light[level=15] emits 15");
    assert_eq!(light_emission(27298), 3, "vanilla lit white candle emits 3");
    assert_eq!(light_emission(27602), 5, "vanilla amethyst_cluster emits 5");
    assert_eq!(light_emission(34970), 15, "vanilla lit copper_bulb emits 15");
    assert_eq!(light_emission(34972), 0, "vanilla unlit copper_bulb emits 0");
}

#[test]
fn all_air_chunk_has_full_sky_and_zero_block_light_in_nbt() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let chunk = empty_chunk(3, -7);

    // 默认 chunk_to_nbt 保持无光照规范输出（黄金哈希 / 吞吐门禁不变）。
    let plain = chunk_to_nbt(&data, &chunk);
    assert_eq!(root_byte(&plain, "isLightOn"), 0, "plain NBT has no light");
    let Tag::Compound(plain_root) = &plain else {
        panic!("root");
    };
    let Some(Tag::List(_, plain_sections)) = plain_root.get("sections") else {
        panic!("sections");
    };
    let Tag::Compound(plain_sec) = &plain_sections[0] else {
        panic!("section");
    };
    assert!(!plain_sec.contains_key("BlockLight"));
    assert!(!plain_sec.contains_key("SkyLight"));

    let light = compute_chunk_light(&chunk);
    let nbt = chunk_to_nbt_with_light(&data, &chunk, &light);
    assert_eq!(root_byte(&nbt, "isLightOn"), 1, "isLightOn must be true");

    let Tag::Compound(root) = &nbt else {
        panic!("root");
    };
    let Some(Tag::List(_, sections)) = root.get("sections") else {
        panic!("sections");
    };
    assert_eq!(sections.len(), SECTIONS);
    for (i, sec) in sections.iter().enumerate() {
        let Tag::Compound(sec) = sec else {
            panic!("section");
        };
        assert_eq!(sec.get("Y"), Some(&Tag::Byte(MIN_Y as i8 / 16 + i as i8)));
        let bl = section_bytes(sec, "BlockLight");
        let sl = section_bytes(sec, "SkyLight");
        assert_eq!(bl.len(), LIGHT_SECTION_BYTES, "BlockLight section {i}");
        assert_eq!(sl.len(), LIGHT_SECTION_BYTES, "SkyLight section {i}");
        assert!(bl.iter().all(|&b| b == 0), "BlockLight section {i}");
        assert!(sl.iter().all(|&b| b == 0xff), "SkyLight section {i}");
    }
}

#[test]
fn solid_block_occludes_sky_and_attenuates_neighboring_cells() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let stone = data.blocks.require_default("minecraft:stone");
    let mut chunk = empty_chunk(0, 0);
    set_block(&mut chunk, 8, 100, 8, stone);
    let light = compute_chunk_light(&chunk);
    assert_eq!(light.sky.len(), SECTIONS);
    assert_eq!(light.block.len(), SECTIONS);
    for sy in 0..SECTIONS {
        assert_eq!(light.sky[sy].len(), LIGHT_SECTION_CELLS);
        assert_eq!(light.block[sy].len(), LIGHT_SECTION_CELLS);
    }

    // 单块石头：自身天空光 0；其所在列上方 15；相邻列无遮挡为直射 15；
    // 石头正下方由相邻直射列绕射进入，衰减 1 得 14。
    assert_eq!(level(&light.sky, 8, 100, 8), 0, "stone sky");
    assert_eq!(level(&light.sky, 8, 101, 8), 15, "air above stone");
    assert_eq!(level(&light.sky, 7, 100, 8), 15, "air beside stone");
    assert_eq!(level(&light.sky, 7, 99, 8), 15, "unobstructed column stays 15");
    for y in 84..=99 {
        assert_eq!(
            level(&light.sky, 8, y, 8),
            14,
            "sky under single stone attenuated by 1 at y={y}"
        );
    }
    assert!(light.block.iter().flatten().all(|&v| v == 0), "no emitters");
}

#[test]
fn packed_nibble_order_matches_data_layer_index() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let stone = data.blocks.require_default("minecraft:stone");
    assert_eq!(data.blocks.name(stone), "minecraft:stone");
    let mut chunk = empty_chunk(0, 0);
    set_block(&mut chunk, 6, 100, 6, stone);
    let light = compute_chunk_light(&chunk);

    let sy = ((100 - MIN_Y) >> 4) as usize;
    let packed = light.packed_sky(sy);
    assert_eq!(packed.len(), LIGHT_SECTION_BYTES);
    let ly = ((100 - MIN_Y) & 15) as usize;
    let ni: usize = (ly << 8) | (6 << 4) | 6; // (6,100,6) 为偶数格 -> 低 nibble
    assert_eq!(ni % 2, 0);
    assert_eq!(packed[ni / 2] & 0x0f, 0, "stone at even nibble");
    assert_eq!((packed[ni / 2] >> 4) & 0x0f, 15, "air at odd nibble");
}

#[test]
fn glowstone_emission_decays_and_opaque_block_stops_block_light() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let stone = data.blocks.require_default("minecraft:stone");
    let glowstone = data.blocks.require_default("minecraft:glowstone");
    let mut chunk = empty_chunk(0, 0);
    set_block(&mut chunk, 8, 100, 8, glowstone);
    set_block(&mut chunk, 9, 100, 8, stone);
    let light = compute_chunk_light(&chunk);

    assert_eq!(level(&light.block, 8, 100, 8), 15, "glowstone emission");
    assert_eq!(level(&light.block, 8, 101, 8), 14, "air above glowstone");
    assert_eq!(level(&light.block, 7, 100, 8), 14, "air beside glowstone");
    assert_eq!(level(&light.block, 9, 100, 8), 0, "stone gets 15-15=0");
    // 绕过石头经 (9,101,8) 的最短路径为 15 -> 14 -> 13 -> 12 -> 11。
    assert_eq!(level(&light.block, 10, 100, 8), 11, "behind stone via longer path");
    assert_eq!(level(&light.block, 8, 98, 8), 13, "two blocks below emitter");
    assert_eq!(level(&light.block, 8, 86, 8), 1, "14 blocks from emitter");
    assert_eq!(level(&light.block, 8, 85, 8), 0, "15 blocks from emitter");
}

#[test]
fn neighborhood_padding_propagates_light_across_chunk_border() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let glowstone = data.blocks.require_default("minecraft:glowstone");
    let mut left = empty_chunk(-1, 0);
    set_block(&mut left, 15, 100, 8, glowstone);
    let center = empty_chunk(0, 0);
    let chunks = [left, center];
    let get = |cx: i32, cz: i32| chunks.iter().find(|c| (c.chunk_x, c.chunk_z) == (cx, cz));

    let light = compute_neighborhood_light((0, 0), MIN_Y, HEIGHT, get);
    assert_eq!(level(&light.block, 0, 100, 8), 14, "cross-border emission decay");
    assert_eq!(level(&light.block, 15, 100, 8), 0, "far side unaffected");

    // 与 chunk_to_nbt_with_light / chunk_to_nbt_with_neighborhood 输出一致。
    let target = get(0, 0).unwrap();
    let nbt = chunk_to_nbt_with_neighborhood(&data, target, get);
    assert_eq!(root_byte(&nbt, "isLightOn"), 1);
    let sy = ((100 - MIN_Y) >> 4) as usize;
    let bl = section_bytes(nth_section(&nbt, sy), "BlockLight");
    let ni: usize = (((100 - MIN_Y) & 15) as usize) << 8 | (8 << 4);
    assert_eq!(bl[ni / 2] & 0x0f, 14, "NBT BlockLight at (0,100,8)");
    let light2 = compute_neighborhood_light((0, 0), MIN_Y, HEIGHT, get);
    let nbt2 = chunk_to_nbt_with_light(&data, target, &light2);
    assert_eq!(
        nth_section(&nbt, sy).get("BlockLight"),
        nth_section(&nbt2, sy).get("BlockLight")
    );
}

#[test]
fn pack_section_nibbles_is_low_nibble_first() {
    let mut levels = vec![0u8; LIGHT_SECTION_CELLS];
    levels[0] = 15;
    levels[1] = 7;
    levels[4094] = 3;
    levels[4095] = 9;
    let packed = pack_section_nibbles(&levels);
    assert_eq!(packed.len(), LIGHT_SECTION_BYTES);
    assert_eq!(packed[0], 0x7f);
    assert_eq!(packed[2047], 0x93);
}

/// 真实 Java 26.4.1 对照（VanillaChunkDump 5x5 padding 光照）。
///
/// 运行方式：
/// ```text
/// set QEXED_LIGHT_ORACLE_NBT=<VanillaChunkDump 输出的 .nbt>
/// set QEXED_LIGHT_ORACLE_SEED=<seed>
/// set QEXED_LIGHT_ORACLE_CX=<cx>
/// set QEXED_LIGHT_ORACLE_CZ=<cz>
/// cargo test -p qexed_world --test chunk_light --offline --locked -- --ignored --nocapture
/// ```
#[test]
#[ignore = "requires QEXED_LIGHT_ORACLE_NBT from VanillaChunkDump (JDK 25)"]
fn vanilla_oracle_light_bytes_match() {
    use qexed_world::chunk::nbt::generate_chunks_with_light;
    use qexed_world::density::ParsedDensityFunctions;
    use qexed_world::World;

    let path = std::env::var_os("QEXED_LIGHT_ORACLE_NBT")
        .expect("QEXED_LIGHT_ORACLE_NBT must point to a VanillaChunkDump .nbt");
    let seed: i64 = std::env::var("QEXED_LIGHT_ORACLE_SEED")
        .expect("QEXED_LIGHT_ORACLE_SEED")
        .parse()
        .expect("valid seed");
    let cx: i32 = std::env::var("QEXED_LIGHT_ORACLE_CX")
        .unwrap_or_else(|_| "0".into())
        .parse()
        .expect("valid cx");
    let cz: i32 = std::env::var("QEXED_LIGHT_ORACLE_CZ")
        .unwrap_or_else(|_| "0".into())
        .parse()
        .expect("valid cz");

    let vanilla_bytes = std::fs::read(&path).expect("read vanilla NBT");
    let vanilla = qexed_nbt::named::from_slice(&vanilla_bytes)
        .expect("parse vanilla NBT")
        .1;

    let data = VanillaData::bundled().expect("bundled vanilla data");
    let parsed = ParsedDensityFunctions::load(&data).expect("parsed density functions");
    let mut world = World::new(&data, &parsed, seed, "normal", "overworld").expect("World::new");
    let mut generated = generate_chunks_with_light(&mut world, &[(cx, cz)])
        .expect("generate_chunks_with_light");
    let (chunk, light) = generated.remove(0);
    let ours = chunk_to_nbt_with_light(&data, &chunk, &light);
    let ours_bytes = qexed_nbt::to_vec_canonical("", &ours).expect("encode ours NBT");
    let ours = qexed_nbt::named::from_slice(&ours_bytes).expect("decode ours NBT").1;

    let Tag::Compound(v_root) = &vanilla else {
        panic!("vanilla root is not compound");
    };
    let Tag::Compound(o_root) = &ours else {
        panic!("ours root is not compound");
    };
    assert_eq!(o_root.get("isLightOn"), Some(&Tag::Byte(1)));
    let Some(Tag::List(_, v_sections)) = v_root.get("sections") else {
        panic!("vanilla sections missing");
    };
    let Some(Tag::List(_, o_sections)) = o_root.get("sections") else {
        panic!("ours sections missing");
    };
    let mut by_y = HashMap::new();
    for sec in o_sections.iter() {
        let Tag::Compound(sec) = sec else { continue };
        if let Some(Tag::Byte(sy)) = sec.get("Y") {
            by_y.insert(*sy, sec.as_ref());
        }
    }
    let mut checked_bytes = 0usize;
    let mut sky_mismatches = Vec::new();
    let mut block_mismatches = Vec::new();
    for sec in v_sections.iter() {
        let Tag::Compound(sec) = sec else { continue };
        let Some(Tag::Byte(sy)) = sec.get("Y") else { continue };
        for key in ["BlockLight", "SkyLight"] {
            let Some(Tag::ByteArray(v)) = sec.get(key) else {
                continue;
            };
            let osec = by_y.get(sy).unwrap_or_else(|| panic!("missing section Y={sy}"));
            let Tag::ByteArray(o) = osec.get(key).unwrap_or_else(|| panic!("missing {key} in Y={sy}"))
            else {
                panic!("{key} in Y={sy} is not ByteArray");
            };
            assert_eq!(o.len(), v.len(), "{key} Y={sy} byte length");
            checked_bytes += v.len();
            for (i, (&ov, &vv)) in o.iter().zip(v.iter()).enumerate() {
                if ov != vv {
                    let ni = i * 2;
                    for half in 0..2 {
                        let ol = (ov >> (half * 4)) & 0x0f;
                        let vl = (vv >> (half * 4)) & 0x0f;
                        if ol != vl {
                            let idx = ni + half;
                            let entry = (*sy, (idx >> 8) & 15, (idx >> 4) & 15, idx & 15, ol, vl);
                            if key == "SkyLight" {
                                sky_mismatches.push(entry);
                            } else {
                                block_mismatches.push(entry);
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(checked_bytes > 0, "vanilla NBT had no light arrays");
    assert!(
        sky_mismatches.is_empty(),
        "SkyLight byte parity failed: {} nibble mismatches, first 8: {:?}",
        sky_mismatches.len(),
        &sky_mismatches[..sky_mismatches.len().min(8)]
    );
    let ours_blocks = qexed_world::chunk::nbt::decode_chunk_blocks(&data, &ours, -64, 384)
        .expect("decode ours blocks");
    let vanilla_blocks = qexed_world::chunk::nbt::decode_chunk_blocks(&data, &vanilla, -64, 384)
        .expect("decode vanilla blocks");
    let state_mismatches = ours_blocks
        .iter()
        .zip(vanilla_blocks.iter())
        .filter(|(o, v)| o != v)
        .count();
    assert!(
        state_mismatches == 0 || block_mismatches.is_empty(),
        "BlockLight parity pending worldgen parity: {} block-state mismatches, {} BlockLight nibble mismatches (checked {} light bytes); first 8: {:?}",
        state_mismatches,
        block_mismatches.len(),
        checked_bytes,
        &block_mismatches[..block_mismatches.len().min(8)]
    );
}
