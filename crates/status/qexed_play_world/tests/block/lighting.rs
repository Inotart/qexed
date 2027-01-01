//! 26.4.1（779）光照引擎与协议载荷回归测试。

use std::collections::HashMap;
use std::sync::Arc;

use qexed_kernel::{ChunkSource, EngineMode, PluginId};
use qexed_nbt::{Tag, to_vec};
use qexed_play_world::codec::{
    MIN_Y, PACKET_LIGHT_UPDATE, chunk_index, read_varint,
};
use qexed_play_world::light::LIGHT_SECTION_COUNT;
use qexed_play_world::{ChunkData, PlayWorld, Registry};
use qexed_sdk_core::CoreSdk;
use uuid::Uuid;

const LIGHT_SECTION_BYTES: usize = 2048;

fn state(reg: &Registry, name: &str) -> u32 {
    reg.block_state_id(name)
        .unwrap_or_else(|| panic!("missing block state {name}"))
}

fn local_level(levels: &[u8], x: i32, y: i32, z: i32) -> u8 {
    let index = chunk_index(x.rem_euclid(16), y, z.rem_euclid(16)).expect("chunk index");
    levels[index]
}

fn chunk_level(chunk: &ChunkData, sky: bool, x: i32, y: i32, z: i32) -> u8 {
    if sky {
        local_level(&chunk.sky_light, x, y, z)
    } else {
        local_level(&chunk.block_light, x, y, z)
    }
}

fn flat_stone_chunk() -> ChunkData {
    let reg = Registry::get();
    let stone = state(reg, "minecraft:stone");
    let mut chunk = ChunkData::void(0, 0, reg);
    let mut edits = Vec::with_capacity(16 * 16 * 128);
    for y in MIN_Y..=63 {
        for z in 0..16 {
            for x in 0..16 {
                edits.push((x, y, z, stone));
            }
        }
    }
    chunk.set_blocks(&edits);
    chunk
}

fn fill_edits(state_id: u32, y0: i32, y1: i32) -> Vec<(i32, i32, i32, u32)> {
    let mut edits = Vec::new();
    for y in y0..=y1 {
        for z in 0..16 {
            for x in 0..16 {
                edits.push((x, y, z, state_id));
            }
        }
    }
    edits
}

#[test]
fn sky_light_matches_vanilla_surface_roof_and_water_attenuation() {
    let reg = Registry::get();
    let mut flat = flat_stone_chunk();
    // 平坦露天石头地形：地表上方 15，石头内部与地下 0。
    assert_eq!(chunk_level(&flat, true, 8, 64, 8), 15);
    assert_eq!(chunk_level(&flat, true, 8, 63, 8), 0);
    assert_eq!(chunk_level(&flat, true, 8, -10, 8), 0);
    assert!(flat.block_light.iter().all(|&level| level == 0));

    // 整片石屋顶覆盖整个区块：屋顶上方 15，屋顶下方封闭空间 0。
    let stone = state(reg, "minecraft:stone");
    let roof_edits = fill_edits(stone, 80, 80);
    flat.set_blocks(&roof_edits);
    assert_eq!(chunk_level(&flat, true, 8, 81, 8), 15);
    assert_eq!(chunk_level(&flat, true, 8, 80, 8), 0);
    assert_eq!(chunk_level(&flat, true, 8, 79, 8), 0);
    assert_eq!(chunk_level(&flat, true, 0, 79, 0), 0);

    // 单个悬浮石块：正下方由邻列直射天空光横向衰减 1 得到 14。
    let mut single_roof = ChunkData::void(0, 0, reg);
    single_roof.set_blocks(&[
        (8, 80, 8, stone),
        (8, 79, 8, state(reg, "minecraft:air")),
    ]);
    // 先放置石块时下方 air 列被遮挡，邻列直射 15 横向传播一步为 14。
    assert_eq!(chunk_level(&single_roof, true, 8, 79, 8), 14);

    // 整层水：dampening=1，直射天空光被阻断，顶格由上方空气传播得 14，下一格 13。
    let mut water_chunk = flat_stone_chunk();
    let water = state(reg, "minecraft:water[level=0]");
    water_chunk.set_blocks(&fill_edits(water, 64, 65));
    assert_eq!(chunk_level(&water_chunk, true, 8, 66, 8), 15);
    assert_eq!(chunk_level(&water_chunk, true, 8, 65, 8), 14);
    assert_eq!(chunk_level(&water_chunk, true, 8, 64, 8), 13);
    assert_eq!(chunk_level(&water_chunk, true, 8, 63, 8), 0);

    // 整层树叶：dampening=1，顶格 14，其下石面 0。
    let leaves = state(reg, "minecraft:oak_leaves[distance=1,persistent=false,waterlogged=false]");
    let mut leaf_chunk = flat_stone_chunk();
    leaf_chunk.set_blocks(&fill_edits(leaves, 64, 64));
    assert_eq!(chunk_level(&leaf_chunk, true, 8, 65, 8), 15);
    assert_eq!(chunk_level(&leaf_chunk, true, 8, 64, 8), 14);
    assert_eq!(chunk_level(&leaf_chunk, true, 8, 63, 8), 0);

    // 玻璃 dampening=0：直射天空光 15 原样透过。
    let glass = state(reg, "minecraft:glass");
    let mut glass_chunk = ChunkData::void(0, 0, reg);
    let lower_stone = fill_edits(stone, 60, 60);
    glass_chunk.set_blocks(&lower_stone);
    glass_chunk.set_blocks(&fill_edits(glass, 64, 64));
    assert_eq!(chunk_level(&glass_chunk, true, 8, 64, 8), 15);
    assert_eq!(chunk_level(&glass_chunk, true, 8, 63, 8), 15);
    assert_eq!(chunk_level(&glass_chunk, true, 8, 60, 8), 0);
}

#[test]
fn incremental_block_light_edit_crosses_chunk_boundary() {
    use qexed_play_world::light::recompute_block_light_edit;
    let reg = Registry::get();
    let torch = state(reg, "minecraft:torch");
    let air = state(reg, "minecraft:air");
    let (torch_x, torch_y, torch_z) = (15, 100, 8);
    let get_block = |x: i32, y: i32, z: i32| -> u32 {
        if (x, y, z) == (torch_x, torch_y, torch_z) {
            torch
        } else {
            air
        }
    };
    let get_light = |_x: i32, _y: i32, _z: i32| -> u8 { 0 };
    let changes = recompute_block_light_edit(
        torch_x,
        torch_y,
        torch_z,
        air,
        torch,
        get_block,
        get_light,
    );
    let level_at = |x: i32, y: i32, z: i32| -> u8 {
        changes
            .iter()
            .find(|change| (change.x, change.y, change.z) == (x, y, z))
            .map_or(0, |change| change.level)
    };
    assert_eq!(level_at(torch_x, torch_y, torch_z), 14);
    assert_eq!(level_at(16, 100, 8), 13); // 跨入区块 (1,0)
    assert_eq!(level_at(16, 100, 9), 12);
    assert_eq!(level_at(17, 100, 8), 12);
    assert_eq!(level_at(29, 100, 8), 0); // 距离 14 -> 0
    assert_eq!(level_at(28, 100, 8), 1);
}

#[test]
fn block_light_matches_vanilla_sources_distance_and_blocking() {
    let reg = Registry::get();
    let glowstone = state(reg, "minecraft:glowstone");
    let mut chunk = ChunkData::void(0, 0, reg);
    chunk.set_blocks(&[(0, 100, 0, glowstone)]);
    // 萤石 15：旁格 14，曼哈顿距离 14 为 1，距离 15 为 0。
    assert_eq!(chunk_level(&chunk, false, 0, 100, 0), 15);
    assert_eq!(chunk_level(&chunk, false, 1, 100, 0), 14);
    assert_eq!(chunk_level(&chunk, false, 14, 100, 0), 1);
    assert_eq!(chunk_level(&chunk, false, 15, 100, 0), 0);
    assert_eq!(chunk_level(&chunk, false, 0, 86, 0), 1);
    assert_eq!(chunk_level(&chunk, false, 0, 85, 0), 0);
    // 天空光在虚空仍为 15，与方块光独立存储。
    assert_eq!(chunk_level(&chunk, true, 14, 100, 0), 15);

    // 火把 14：紧邻 13，距离 13 为 1，距离 14 为 0。
    let torch = state(reg, "minecraft:torch");
    let mut torch_chunk = ChunkData::void(0, 0, reg);
    torch_chunk.set_blocks(&[(0, 100, 0, torch)]);
    assert_eq!(chunk_level(&torch_chunk, false, 0, 100, 0), 14);
    assert_eq!(chunk_level(&torch_chunk, false, 1, 100, 0), 13);
    assert_eq!(chunk_level(&torch_chunk, false, 13, 100, 0), 1);
    assert_eq!(chunk_level(&torch_chunk, false, 14, 100, 0), 0);

    // 蜡烛等级：1 支点燃为 3，紧邻 2，距离 2 为 1，距离 3 为 0。
    let candle1 = state(reg, "minecraft:candle[candles=1,lit=true,waterlogged=false]");
    let candle2 = state(reg, "minecraft:candle[candles=2,lit=true,waterlogged=false]");
    let candle_unlit = state(reg, "minecraft:candle[candles=4,lit=false,waterlogged=false]");
    let mut candle_chunk = ChunkData::void(0, 0, reg);
    candle_chunk.set_blocks(&[(0, 100, 0, candle1)]);
    assert_eq!(chunk_level(&candle_chunk, false, 0, 100, 0), 3);
    assert_eq!(chunk_level(&candle_chunk, false, 1, 100, 0), 2);
    assert_eq!(chunk_level(&candle_chunk, false, 2, 100, 0), 1);
    assert_eq!(chunk_level(&candle_chunk, false, 3, 100, 0), 0);
    candle_chunk.set_blocks(&[(0, 100, 0, candle2)]);
    assert_eq!(chunk_level(&candle_chunk, false, 0, 100, 0), 6);
    candle_chunk.set_blocks(&[(0, 100, 0, candle_unlit)]);
    assert_eq!(chunk_level(&candle_chunk, false, 0, 100, 0), 0);

    // 不透明墙阻断传播：火焰 15 在墙后为 0。
    let fire = state(reg, "minecraft:fire[age=0,east=false,north=false,south=false,up=false,west=false]");
    let stone = state(reg, "minecraft:stone");
    let mut walled = ChunkData::void(0, 0, reg);
    let mut edits = vec![(4, 100, 4, fire)];
    for z in 0..16 {
        for y in 80..=120 {
            edits.push((5, y, z, stone));
        }
    }
    walled.set_blocks(&edits);
    assert_eq!(chunk_level(&walled, false, 4, 100, 4), 15);
    assert_eq!(chunk_level(&walled, false, 5, 100, 4), 0);
    assert_eq!(chunk_level(&walled, false, 6, 100, 4), 0);
}

#[test]
fn combined_sky_and_block_light_in_dark_roofed_room() {
    let reg = Registry::get();
    let stone = state(reg, "minecraft:stone");
    let torch = state(reg, "minecraft:torch");
    let mut chunk = flat_stone_chunk();
    let mut edits = fill_edits(stone, 80, 80);
    edits.push((8, 75, 8, torch));
    chunk.set_blocks(&edits);
    // 屋顶下天空光为 0，方块光独立照明：火把格 14、旁格 13，取 max 后为 14/13。
    let sky_source = chunk_level(&chunk, true, 8, 75, 8);
    let block_source = chunk_level(&chunk, false, 8, 75, 8);
    assert_eq!(sky_source, 0);
    assert_eq!(block_source, 14);
    assert_eq!(sky_source.max(block_source), 14);
    assert_eq!(chunk_level(&chunk, true, 9, 75, 8), 0);
    assert_eq!(chunk_level(&chunk, false, 9, 75, 8), 13);
    assert_eq!(chunk_level(&chunk, false, 12, 75, 8), 10);
}

#[test]
fn official_26_4_1_light_properties_for_common_families() {
    use qexed_play_world::light::{light_dampening, light_emission};
    let reg = Registry::get();
    let emission = |name: &str| light_emission(state(reg, name));
    let damp = |name: &str| light_dampening(state(reg, name));

    assert_eq!(emission("minecraft:air"), 0);
    assert_eq!(emission("minecraft:stone"), 0);
    assert_eq!(emission("minecraft:torch"), 14);
    assert_eq!(emission("minecraft:wall_torch[facing=north]"), 14);
    assert_eq!(emission("minecraft:copper_torch"), 14);
    assert_eq!(emission("minecraft:soul_torch"), 10);
    assert_eq!(emission("minecraft:redstone_torch[lit=true]"), 7);
    assert_eq!(emission("minecraft:redstone_torch[lit=false]"), 0);
    assert_eq!(emission("minecraft:glowstone"), 15);
    assert_eq!(emission("minecraft:sea_lantern"), 15);
    assert_eq!(emission("minecraft:beacon"), 15);
    assert_eq!(emission("minecraft:shroomlight"), 15);
    assert_eq!(emission("minecraft:ochre_froglight[axis=y]"), 15);
    assert_eq!(emission("minecraft:verdant_froglight[axis=y]"), 15);
    assert_eq!(emission("minecraft:pearlescent_froglight[axis=y]"), 15);
    assert_eq!(emission("minecraft:jack_o_lantern[facing=north]"), 15);
    assert_eq!(emission("minecraft:lava[level=0]"), 15);
    assert_eq!(emission("minecraft:magma_block"), 3);
    assert_eq!(emission("minecraft:end_rod[facing=up]"), 14);
    assert_eq!(emission("minecraft:fire[age=0,east=false,north=false,south=false,up=false,west=false]"), 15);
    assert_eq!(emission("minecraft:soul_fire"), 10);
    assert_eq!(emission("minecraft:redstone_lamp[lit=true]"), 15);
    assert_eq!(emission("minecraft:redstone_lamp[lit=false]"), 0);
    assert_eq!(emission("minecraft:copper_bulb[lit=true,powered=false]"), 15);
    assert_eq!(emission("minecraft:copper_bulb[lit=false,powered=false]"), 0);
    assert_eq!(emission("minecraft:exposed_copper_bulb[lit=true,powered=false]"), 12);
    assert_eq!(emission("minecraft:weathered_copper_bulb[lit=true,powered=false]"), 8);
    assert_eq!(emission("minecraft:oxidized_copper_bulb[lit=true,powered=false]"), 4);
    assert_eq!(emission("minecraft:lantern[hanging=false,waterlogged=false]"), 15);
    assert_eq!(emission("minecraft:soul_lantern[hanging=false,waterlogged=false]"), 10);
    assert_eq!(emission("minecraft:copper_lantern[hanging=false,waterlogged=false]"), 15);
    assert_eq!(emission("minecraft:candle[candles=1,lit=true,waterlogged=false]"), 3);
    assert_eq!(emission("minecraft:candle[candles=2,lit=true,waterlogged=false]"), 6);
    assert_eq!(emission("minecraft:candle[candles=3,lit=true,waterlogged=false]"), 9);
    assert_eq!(emission("minecraft:candle[candles=4,lit=true,waterlogged=false]"), 12);
    assert_eq!(emission("minecraft:candle[candles=4,lit=false,waterlogged=false]"), 0);
    assert_eq!(emission("minecraft:sea_pickle[pickles=1,waterlogged=true]"), 6);
    assert_eq!(emission("minecraft:sea_pickle[pickles=4,waterlogged=true]"), 15);
    assert_eq!(emission("minecraft:respawn_anchor[charges=0]"), 0);
    assert_eq!(emission("minecraft:respawn_anchor[charges=4]"), 15);
    assert_eq!(emission("minecraft:crying_obsidian"), 10);
    assert_eq!(emission("minecraft:enchanting_table"), 7);
    assert_eq!(emission("minecraft:ender_chest[facing=north,waterlogged=false]"), 7);
    assert_eq!(emission("minecraft:brewing_stand[has_bottle_0=false,has_bottle_1=false,has_bottle_2=false]"), 1);
    assert_eq!(emission("minecraft:campfire[facing=north,lit=true,signal_fire=false,waterlogged=false]"), 15);
    assert_eq!(emission("minecraft:campfire[facing=north,lit=false,signal_fire=false,waterlogged=false]"), 0);
    assert_eq!(emission("minecraft:soul_campfire[facing=north,lit=true,signal_fire=false,waterlogged=false]"), 10);
    assert_eq!(emission("minecraft:redstone_ore[lit=true]"), 9);
    assert_eq!(emission("minecraft:redstone_ore[lit=false]"), 0);
    assert_eq!(emission("minecraft:deepslate_redstone_ore[lit=true]"), 9);
    assert_eq!(emission("minecraft:amethyst_cluster[facing=up,waterlogged=false]"), 5);
    assert_eq!(emission("minecraft:large_amethyst_bud[facing=up,waterlogged=false]"), 4);
    assert_eq!(emission("minecraft:medium_amethyst_bud[facing=up,waterlogged=false]"), 2);
    assert_eq!(emission("minecraft:small_amethyst_bud[facing=up,waterlogged=false]"), 1);
    assert_eq!(emission("minecraft:glow_lichen[down=true,east=true,north=true,south=true,up=true,waterlogged=false,west=true]"), 7);
    assert_eq!(emission("minecraft:light[level=7,waterlogged=false]"), 7);
    assert_eq!(emission("minecraft:light[level=15,waterlogged=false]"), 15);
    assert_eq!(emission("minecraft:cake[bites=0]"), 0);
    assert_eq!(emission("minecraft:spawner"), 0);
    assert_eq!(emission("minecraft:sculk"), 0);
    assert_eq!(emission("minecraft:sculk_catalyst[bloom=false]"), 6);
    assert_eq!(emission("minecraft:sculk_sensor[power=0,sculk_sensor_phase=inactive,waterlogged=false]"), 1);
    assert_eq!(emission("minecraft:calibrated_sculk_sensor[facing=north,power=0,sculk_sensor_phase=inactive,waterlogged=false]"), 1);
    assert_eq!(emission("minecraft:sculk_shrieker[can_summon=false,shrieking=false,waterlogged=false]"), 0);
    assert_eq!(emission("minecraft:trial_spawner[ominous=false,trial_spawner_state=waiting_for_players]"), 4);
    assert_eq!(emission("minecraft:trial_spawner[ominous=false,trial_spawner_state=active]"), 8);
    assert_eq!(emission("minecraft:vault[facing=north,ominous=false,vault_state=inactive]"), 6);
    assert_eq!(emission("minecraft:vault[facing=north,ominous=false,vault_state=active]"), 12);

    assert_eq!(damp("minecraft:air"), 0);
    assert_eq!(damp("minecraft:stone"), 15);
    assert_eq!(damp("minecraft:glass"), 0);
    assert_eq!(damp("minecraft:water[level=0]"), 1);
    assert_eq!(damp("minecraft:lava[level=0]"), 1);
    assert_eq!(damp("minecraft:ice"), 1);
    assert_eq!(damp("minecraft:packed_ice"), 15);
    assert_eq!(damp("minecraft:oak_leaves[distance=1,persistent=false,waterlogged=false]"), 1);
    assert_eq!(damp("minecraft:honey_block"), 1);
    assert_eq!(damp("minecraft:slime_block"), 1);
    assert_eq!(damp("minecraft:cobweb"), 1);
    assert_eq!(damp("minecraft:oak_slab[type=bottom,waterlogged=false]"), 0);
    assert_eq!(damp("minecraft:oak_slab[type=double,waterlogged=false]"), 15);
    assert_eq!(damp("minecraft:oak_slab[type=bottom,waterlogged=true]"), 1);
    assert_eq!(damp("minecraft:oak_stairs[facing=north,half=bottom,shape=straight,waterlogged=false]"), 0);
    assert_eq!(damp("minecraft:snow[layers=1]"), 0);
    assert_eq!(damp("minecraft:snow[layers=8]"), 15);
    assert_eq!(damp("minecraft:piston[extended=false,facing=north]"), 15);
    assert_eq!(damp("minecraft:piston[extended=true,facing=north]"), 0);
    assert_eq!(damp("minecraft:barrier[waterlogged=false]"), 0);
}

#[derive(Debug)]
struct DecodedLight {
    sky_present: [bool; LIGHT_SECTION_COUNT],
    block_present: [bool; LIGHT_SECTION_COUNT],
    sky_empty: [bool; LIGHT_SECTION_COUNT],
    block_empty: [bool; LIGHT_SECTION_COUNT],
    sky_sections: Vec<Option<Vec<u8>>>,
    block_sections: Vec<Option<Vec<u8>>>,
}

fn read_bitset(bytes: &[u8], pos: &mut usize) -> [bool; LIGHT_SECTION_COUNT] {
    let len = read_varint(bytes, pos).expect("bitset length") as usize;
    let raw = &bytes[*pos..*pos + len];
    *pos += len;
    let mut bits = [false; LIGHT_SECTION_COUNT];
    for (index, bit) in bits.iter_mut().enumerate() {
        if index / 8 < len {
            *bit = raw[index / 8] & (1 << (index % 8)) != 0;
        }
    }
    bits
}

fn read_light_arrays(bytes: &[u8], pos: &mut usize) -> Vec<Vec<u8>> {
    let count = read_varint(bytes, pos).expect("array count") as usize;
    let mut arrays = Vec::with_capacity(count);
    for _ in 0..count {
        let len = read_varint(bytes, pos).expect("array length") as usize;
        assert_eq!(len, LIGHT_SECTION_BYTES);
        arrays.push(bytes[*pos..*pos + len].to_vec());
        *pos += len;
    }
    arrays
}

fn expand_sections(
    present: &[bool; LIGHT_SECTION_COUNT],
    arrays: Vec<Vec<u8>>,
) -> Vec<Option<Vec<u8>>> {
    let mut iter = arrays.into_iter();
    let mut out = Vec::with_capacity(LIGHT_SECTION_COUNT);
    for &bit in present {
        out.push(if bit { Some(iter.next().expect("present array")) } else { None });
    }
    assert!(iter.next().is_none(), "unexpected extra light arrays");
    out
}

fn decode_light_data(bytes: &[u8], pos: &mut usize) -> DecodedLight {
    let sky_present = read_bitset(bytes, pos);
    let block_present = read_bitset(bytes, pos);
    let sky_empty = read_bitset(bytes, pos);
    let block_empty = read_bitset(bytes, pos);
    let sky_arrays = read_light_arrays(bytes, pos);
    let block_arrays = read_light_arrays(bytes, pos);
    let sky_sections = expand_sections(&sky_present, sky_arrays);
    let block_sections = expand_sections(&block_present, block_arrays);
    DecodedLight {
        sky_present,
        block_present,
        sky_empty,
        block_empty,
        sky_sections,
        block_sections,
    }
}

fn nibble_at(section: &[u8], lx: usize, y: i32, lz: usize) -> u8 {
    let ly = (y - MIN_Y).rem_euclid(16) as usize;
    let index = ly * 256 + lz.rem_euclid(16) * 16 + lx.rem_euclid(16);
    let byte = section[index / 2];
    if index.is_multiple_of(2) {
        byte & 0x0f
    } else {
        byte >> 4
    }
}


#[test]
fn chunk_packet_light_masks_arrays_and_nibbles_match_779_layout() {
    let mut chunk = flat_stone_chunk();
    let reg = Registry::get();
    // 放置火把使方块光段非空，验证 blockLightMask + 数组 nibble。
    let torch = state(reg, "minecraft:torch");
    chunk.set_blocks(&[(8, 70, 8, torch)]);
    let payload = chunk.level_chunk_with_light_payload();
    let mut pos = 8; // chunkX f32? 不，i32 BE x2
    let heightmaps = read_varint(&payload, &mut pos).unwrap();
    assert_eq!(heightmaps, 3);
    for _ in 0..heightmaps {
        let _ordinal = read_varint(&payload, &mut pos).unwrap();
        let count = read_varint(&payload, &mut pos).unwrap();
        pos += count as usize * 8;
    }
    let sections_len = read_varint(&payload, &mut pos).unwrap() as usize;
    pos += sections_len;
    let block_entities = read_varint(&payload, &mut pos).unwrap();
    assert_eq!(block_entities, 0);
    let light = decode_light_data(&payload, &mut pos);
    assert_eq!(pos, payload.len());

    // 26 个光照段：0 下 padding 空；1..=8（y<=63 石头内部）天空光空；
    // 9..=24（y>=64 露天/火把层以上）天空光非空；25 上 padding 天空光 15。
    assert!(light.sky_empty[0]);
    assert!(!light.sky_present[0]);
    for light_index in 1..=8 {
        assert!(light.sky_empty[light_index], "sky section {light_index} empty");
        assert!(!light.sky_present[light_index]);
    }
    for light_index in 9..=24 {
        assert!(light.sky_present[light_index], "sky section {light_index} present");
        assert!(!light.sky_empty[light_index]);
    }
    assert!(light.sky_present[25]);
    assert!(light.sky_sections[25].as_ref().unwrap().iter().all(|&b| b == 0xff));
    assert!(light.block_empty[0]);
    // 火把 y=70（14）向上到 y=83 跨 section 8..9（light index 9..10）；向下被地表石头阻断。
    for light_index in 9..=10 {
        assert!(light.block_present[light_index]);
        assert!(!light.block_empty[light_index]);
    }
    let block_section = light.block_sections[9].as_ref().expect("block section 9");
    assert_eq!(nibble_at(block_section, 8, 70, 8), 14);
    assert_eq!(nibble_at(block_section, 9, 70, 8), 13);
    assert_eq!(nibble_at(block_section, 15, 70, 8), 7);
    assert_eq!(nibble_at(block_section, 15, 70, 1), 0);
    // 其余方块光段全空，不发送 0 数组。
    for light_index in 1..=24 {
        if !(9..=10).contains(&light_index) {
            assert!(light.block_empty[light_index]);
            assert!(!light.block_present[light_index]);
            assert!(light.block_sections[light_index].is_none());
        }
    }
    // 天空光 nibble 解包：地表上方 15、地表石头内部空段为 0；不再全 0xff 假天空光。
    let sky_surface = light.sky_sections[9].as_ref().expect("sky section 8 index 9");
    assert_eq!(nibble_at(sky_surface, 8, 64, 8), 15);
    assert!(light.sky_sections[8].is_none());
    assert_eq!(chunk_level(&chunk, true, 8, 63, 8), 0);
}

#[test]
fn light_update_payload_delta_masks_and_block_removal() {
    let reg = Registry::get();
    let torch = state(reg, "minecraft:torch");
    let mut chunk = ChunkData::void(0, 0, reg);
    chunk.set_blocks(&[(4, 100, 4, torch)]);
    let before_sky = chunk.sky_light.clone();
    let before_block = chunk.block_light.clone();
    chunk.set_blocks(&[(4, 100, 4, state(reg, "minecraft:air"))]);
    let mut changed_sky = [false; 24];
    let mut changed_block = [false; 24];
    for section in 0..24 {
        let start = section * 4096;
        let end = start + 4096;
        changed_sky[section] = before_sky[start..end] != chunk.sky_light[start..end];
        changed_block[section] = before_block[start..end] != chunk.block_light[start..end];
    }
    assert!(changed_block.iter().any(|&changed| changed));
    assert!(changed_sky.iter().all(|&changed| !changed));
    let payload = qexed_play_world::codec::light_update_payload(
        -2,
        3,
        &chunk.sky_light,
        &chunk.block_light,
        &changed_sky,
        &changed_block,
    )
    .expect("light update payload");
    let mut pos = 0;
    assert_eq!(read_varint(&payload, &mut pos), Some(-2));
    assert_eq!(read_varint(&payload, &mut pos), Some(3));
    let light = decode_light_data(&payload, &mut pos);
    assert_eq!(pos, payload.len());
    assert!(light.sky_present.iter().all(|&bit| !bit));
    assert!(light.sky_empty.iter().all(|&bit| !bit));
    assert!(light.block_present.iter().all(|&bit| !bit));
    let empty_bit = light.block_empty[11]; // y=100 -> section 10 -> light index 11
    assert!(empty_bit);
    assert!(light.block_sections[11].is_none());
    // 移除所有变化后不发送帧。
    let none_sky = [false; 24];
    let none_block = [false; 24];
    assert!(
        qexed_play_world::codec::light_update_payload(
            0,
            0,
            &chunk.sky_light,
            &chunk.block_light,
            &none_sky,
            &none_block,
        )
        .is_none()
    );
}

fn air_chunk_nbt(x: i32, z: i32) -> Result<Vec<u8>, String> {
    let string_list = |items: &[&str]| -> Tag {
        Tag::List(
            qexed_nbt::ListHeader {
                tag_id: 8,
                length: items.len() as i32,
            },
            Arc::from(
                items
                    .iter()
                    .map(|s| Tag::String(Arc::from(*s)))
                    .collect::<Vec<_>>(),
            ),
        )
    };
    let mut sections = Vec::new();
    for sy in -4..20i8 {
        let mut sm = HashMap::new();
        sm.insert("Y".to_string(), Tag::Byte(sy));
        let mut bs = HashMap::new();
        bs.insert("palette".to_string(), string_list(&["minecraft:air"]));
        sm.insert("block_states".to_string(), Tag::Compound(Arc::new(bs)));
        let mut bio = HashMap::new();
        bio.insert("palette".to_string(), string_list(&["minecraft:plains"]));
        sm.insert("biomes".to_string(), Tag::Compound(Arc::new(bio)));
        sections.push(Tag::Compound(Arc::new(sm)));
    }
    let mut hms = HashMap::new();
    for name in ["WORLD_SURFACE", "MOTION_BLOCKING", "MOTION_BLOCKING_NO_LEAVES"] {
        hms.insert(name.to_string(), Tag::LongArray(Arc::from(vec![0i64; 36])));
    }
    let mut root = HashMap::new();
    root.insert("DataVersion".to_string(), Tag::Int(5141));
    root.insert("xPos".to_string(), Tag::Int(x));
    root.insert("zPos".to_string(), Tag::Int(z));
    root.insert("status".to_string(), Tag::String(Arc::from("minecraft:full")));
    root.insert("Heightmaps".to_string(), Tag::Compound(Arc::new(hms)));
    root.insert(
        "sections".to_string(),
        Tag::List(
            qexed_nbt::ListHeader {
                tag_id: 10,
                length: sections.len() as i32,
            },
            Arc::from(sections),
        ),
    );
    to_vec("", &Tag::Compound(Arc::new(root))).map_err(|e| e.to_string())
}

struct AirChunkSource;

impl ChunkSource for AirChunkSource {
    fn generate_chunk(&self, x: i32, z: i32) -> Result<Vec<u8>, String> {
        air_chunk_nbt(x, z)
    }
}

fn air_world() -> (Arc<PlayWorld>, Uuid) {
    let core = CoreSdk::new();
    core.install_chunk(
        &PluginId::new("test.light_air_chunks"),
        Arc::new(AirChunkSource),
        EngineMode::Compatibility,
    );
    let world = PlayWorld::with_view_radius(core, 0);
    let uuid = Uuid::from_u128(0x11);
    let frames = world.spawn_frames_for(&uuid, "LightTester");
    assert!(
        frames.iter().any(|(name, _)| *name == "minecraft:level_chunk_with_light"),
        "spawn must send spawn chunk"
    );
    (world, uuid)
}

fn drain_light_updates(frames: &[(&'static str, Vec<u8>)]) -> Vec<Vec<u8>> {
    frames
        .iter()
        .filter(|(name, _)| *name == PACKET_LIGHT_UPDATE)
        .map(|(_, payload)| payload.clone())
        .collect()
}

#[test]
fn playworld_block_edits_emit_light_update_frames() {
    let reg = Registry::get();
    let (world, uuid) = air_world();
    let torch = state(reg, "minecraft:torch");
    let air = state(reg, "minecraft:air");
    let stone = state(reg, "minecraft:stone");
    // 虚空区块初始天空光 15、方块光 0。
    let initial = world.get_block_cached("minecraft:overworld", 8, 100, 8);
    assert!(initial.is_some());

    // 放置火把：产生方块光 light_update 帧并通知发起编辑的玩家。
    assert!(world.set_block(8, 100, 8, torch).is_some());
    let frames = world.on_tick_for(&uuid, 1);
    let updates = drain_light_updates(&frames);
    assert!(!updates.is_empty(), "torch placement must emit light_update");
    let mut pos = 0;
    assert_eq!(read_varint(&updates[0], &mut pos), Some(0));
    assert_eq!(read_varint(&updates[0], &mut pos), Some(0));
    assert_eq!(read_varint(&updates[0], &mut pos), Some(0));
    let mask_len = read_varint(&updates[0], &mut pos).unwrap() as usize;
    let block_mask = updates[0][pos..pos + mask_len].to_vec();
    assert!(!block_mask.iter().all(|&byte| byte == 0));
    // block light 变化段包含火把所在 section 10（light index 11 -> bit 11）。
    assert_eq!(block_mask.len(), 2);
    assert_eq!(block_mask[1] & 0x08, 0x08);

    // 移除火把：再产生 light_update，且该段变为 emptyBlockMask（无数组）。
    assert!(world.set_block(8, 100, 8, air).is_some());
    let frames = world.on_tick_for(&uuid, 2);
    let updates = drain_light_updates(&frames);
    assert!(!updates.is_empty(), "torch removal must emit light_update");
    let mut pos = 0;
    let _x = read_varint(&updates[0], &mut pos).unwrap();
    let _z = read_varint(&updates[0], &mut pos).unwrap();
    let sky_present = read_bitset(&updates[0], &mut pos);
    let block_present = read_bitset(&updates[0], &mut pos);
    let sky_empty = read_bitset(&updates[0], &mut pos);
    let block_empty = read_bitset(&updates[0], &mut pos);
    assert!(sky_present.iter().all(|&bit| !bit));
    assert!(block_present.iter().all(|&bit| !bit));
    assert!(sky_empty.iter().all(|&bit| !bit));
    assert!(block_empty[11], "section 10 becomes empty block light");
    let sky_count = read_varint(&updates[0], &mut pos).unwrap();
    let block_count = read_varint(&updates[0], &mut pos).unwrap();
    assert_eq!((sky_count, block_count), (0, 0));

    // 放置遮挡石块（虚空全空气）：整列天空光 15->14/石块处 0，产生 sky light_update。
    assert!(world.set_block(8, 80, 8, stone).is_some());
    let frames = world.on_tick_for(&uuid, 3);
    let updates = drain_light_updates(&frames);
    assert!(!updates.is_empty(), "stone placement must emit sky light_update");
    let mut pos = 0;
    let _x = read_varint(&updates[0], &mut pos).unwrap();
    let _z = read_varint(&updates[0], &mut pos).unwrap();
    let light = decode_light_data(&updates[0], &mut pos);
    assert_eq!(pos, updates[0].len());
    assert!(light.sky_present[9], "section 8 (y=64..79) sky light changed");
    assert!(light.sky_present[10], "section 9 (y=80..95) sky light changed");
    assert!(light.block_present.iter().all(|&bit| !bit));
    assert!(light.block_empty.iter().all(|&bit| !bit));
    let sky_section8 = light.sky_sections[9].as_ref().expect("sky section 8 data");
    assert_eq!(nibble_at(sky_section8, 8, 79, 8), 14);
    assert_eq!(nibble_at(sky_section8, 8, 64, 8), 14);
    assert_eq!(nibble_at(sky_section8, 9, 79, 8), 15);
    let sky_section9 = light.sky_sections[10].as_ref().expect("sky section 9 data");
    assert_eq!(nibble_at(sky_section9, 8, 80, 8), 0);
    assert_eq!(nibble_at(sky_section9, 9, 80, 8), 15);

    // 移除屋顶石块：天空光恢复 15，仍产生 light_update。
    assert!(world.set_block(8, 80, 8, air).is_some());
    let frames = world.on_tick_for(&uuid, 4);
    let updates = drain_light_updates(&frames);
    assert!(!updates.is_empty(), "stone removal must emit sky light_update");
    let mut pos = 0;
    let _x = read_varint(&updates[0], &mut pos).unwrap();
    let _z = read_varint(&updates[0], &mut pos).unwrap();
    let light = decode_light_data(&updates[0], &mut pos);
    assert_eq!(pos, updates[0].len());
    assert!(light.sky_present[9]);
    let sky_section8 = light.sky_sections[9].as_ref().expect("sky section 8 data");
    assert_eq!(nibble_at(sky_section8, 8, 79, 8), 15);
    assert_eq!(nibble_at(sky_section8, 8, 64, 8), 15);

    // 同光照属性方块替换（石头->泥土）不得产生 light_update。
    assert!(world.set_block(8, 80, 8, stone).is_some());
    let _ = world.on_tick_for(&uuid, 5);
    let dirt = state(reg, "minecraft:dirt");
    assert!(world.set_block(8, 80, 8, dirt).is_some());
    let frames = world.on_tick_for(&uuid, 6);
    assert!(
        drain_light_updates(&frames).is_empty(),
        "opaque-to-opaque edit must not emit light_update"
    );

    // 红石灯 lit 切换：发光属性变化必须发送方块光 light_update。
    let lamp_off = state(reg, "minecraft:redstone_lamp[lit=false]");
    let lamp_on = state(reg, "minecraft:redstone_lamp[lit=true]");
    assert!(world.set_block(2, 100, 2, lamp_off).is_some());
    let _ = world.on_tick_for(&uuid, 7);
    assert!(world.set_block(2, 100, 2, lamp_on).is_some());
    let frames = world.on_tick_for(&uuid, 8);
    assert!(
        !drain_light_updates(&frames).is_empty(),
        "redstone lamp lit switch must emit light_update"
    );
    let chunk = world
        .session_snapshot(&uuid)
        .expect("session snapshot");
    assert_eq!(chunk.dimension, "minecraft:overworld");
}

// 保持未使用的测试导入显式（避免编译期常量被误用）。
