//! Per-state VoxelShape AABB verification against Minecraft 26.4.1 / protocol 779
//! `Block.getShape` (outline) and `Block.getCollisionShape` (collision) bytecode.

use qexed_block::generated::shapes::{
    COLLISION_EXACT_BYTECODE_STATES, COLLISION_FALLBACK_STATES, OUTLINE_EXACT_BYTECODE_STATES,
    OUTLINE_FALLBACK_STATES, STATE_COLLISION_SHAPE_INDEX, STATE_SHAPE_INDEX,
    collision_shape_boxes, collision_shape_is_empty, outline_shape_boxes, shape_boxes,
    shape_is_empty,
};
use qexed_block::{Aabb, STATE_COUNT};
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

use flate2::read::GzDecoder;

fn workspace_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent().unwrap()
        .parent().unwrap()
        .parent().unwrap()
        .to_path_buf()
}

fn state_by_name() -> HashMap<String, u32> {
    let path = workspace_root().join("crates/status/qexed_play_world/data/779/registry_779.gz");
    let mut text = String::new();
    GzDecoder::new(std::fs::File::open(path).expect("registry_779.gz"))
        .read_to_string(&mut text)
        .expect("read registry_779.gz");
    let mut out = HashMap::new();
    let mut section = "";
    for line in text.lines() {
        if let Some(s) = line.strip_prefix('#') {
            section = s;
            continue;
        }
        if section == "block_states" {
            let mut it = line.split('\t');
            let id: u32 = it.next().unwrap().parse().unwrap();
            let name = it.next().unwrap();
            out.insert(name.to_string(), id);
        }
    }
    out
}

type Box6 = (f64, f64, f64, f64, f64, f64);

fn quantized(boxes: &[Aabb]) -> Vec<(i64, i64, i64, i64, i64, i64)> {
    let mut out: Vec<_> = boxes
        .iter()
        .map(|b| {
            (
                (b.min_x * 1e7).round() as i64,
                (b.min_y * 1e7).round() as i64,
                (b.min_z * 1e7).round() as i64,
                (b.max_x * 1e7).round() as i64,
                (b.max_y * 1e7).round() as i64,
                (b.max_z * 1e7).round() as i64,
            )
        })
        .collect();
    out.sort_unstable();
    out
}

fn expected_quantized(boxes: &[Box6]) -> Vec<(i64, i64, i64, i64, i64, i64)> {
    let mut out: Vec<_> = boxes
        .iter()
        .map(|b| {
            (
                (b.0 * 1e7).round() as i64,
                (b.1 * 1e7).round() as i64,
                (b.2 * 1e7).round() as i64,
                (b.3 * 1e7).round() as i64,
                (b.4 * 1e7).round() as i64,
                (b.5 * 1e7).round() as i64,
            )
        })
        .collect();
    out.sort_unstable();
    out
}

const CASES: &[(&str, &[Box6], &[Box6])] = &[
    ("minecraft:stone", &[(0.0, 0.0, 0.0, 1.0, 1.0, 1.0)], &[(0.0, 0.0, 0.0, 1.0, 1.0, 1.0)]), // stone
    ("minecraft:oak_slab[type=bottom,waterlogged=true]", &[(0.0, 0.0, 0.0, 1.0, 0.5, 1.0)], &[(0.0, 0.0, 0.0, 1.0, 0.5, 1.0)]), // oak_slab
    ("minecraft:oak_slab[type=top,waterlogged=true]", &[(0.0, 0.5, 0.0, 1.0, 1.0, 1.0)], &[(0.0, 0.5, 0.0, 1.0, 1.0, 1.0)]), // oak_slab
    ("minecraft:oak_slab[type=double,waterlogged=true]", &[(0.0, 0.0, 0.0, 1.0, 1.0, 1.0)], &[(0.0, 0.0, 0.0, 1.0, 1.0, 1.0)]), // oak_slab
    ("minecraft:oak_stairs[facing=north,half=bottom,shape=straight,waterlogged=true]", &[(0.0, 0.0, 0.0, 1.0, 0.5, 1.0), (0.0, 0.5, 0.0, 0.5, 1.0, 0.5), (0.5, 0.5, 0.0, 1.0, 1.0, 0.5)], &[(0.0, 0.0, 0.0, 1.0, 0.5, 1.0), (0.0, 0.5, 0.0, 0.5, 1.0, 0.5), (0.5, 0.5, 0.0, 1.0, 1.0, 0.5)]), // oak_stairs
    ("minecraft:oak_stairs[facing=east,half=top,shape=straight,waterlogged=true]", &[(0.0, 0.5, 0.0, 1.0, 1.0, 1.0), (0.5, 0.0, 0.0, 1.0, 0.5, 0.5), (0.5, 0.0, 0.5, 1.0, 0.5, 1.0)], &[(0.0, 0.5, 0.0, 1.0, 1.0, 1.0), (0.5, 0.0, 0.0, 1.0, 0.5, 0.5), (0.5, 0.0, 0.5, 1.0, 0.5, 1.0)]), // oak_stairs
    ("minecraft:oak_stairs[facing=west,half=bottom,shape=inner_left,waterlogged=true]", &[(0.0, 0.0, 0.0, 1.0, 0.5, 1.0), (0.0, 0.5, 0.0, 0.5, 1.0, 0.5), (0.0, 0.5, 0.5, 0.5, 1.0, 1.0), (0.5, 0.5, 0.5, 1.0, 1.0, 1.0)], &[(0.0, 0.0, 0.0, 1.0, 0.5, 1.0), (0.0, 0.5, 0.0, 0.5, 1.0, 0.5), (0.0, 0.5, 0.5, 0.5, 1.0, 1.0), (0.5, 0.5, 0.5, 1.0, 1.0, 1.0)]), // oak_stairs
    ("minecraft:oak_stairs[facing=south,half=bottom,shape=outer_right,waterlogged=true]", &[(0.0, 0.0, 0.0, 1.0, 0.5, 1.0), (0.0, 0.5, 0.5, 0.5, 1.0, 1.0)], &[(0.0, 0.0, 0.0, 1.0, 0.5, 1.0), (0.0, 0.5, 0.5, 0.5, 1.0, 1.0)]), // oak_stairs
    ("minecraft:cobblestone_wall[east=none,north=none,south=none,up=false,waterlogged=true,west=none]", &[], &[]), // cobblestone_wall
    ("minecraft:cobblestone_wall[east=none,north=none,south=none,up=true,waterlogged=true,west=none]", &[(0.25, 0.0, 0.25, 0.75, 1.0, 0.75), (0.375, 0.0, 0.375, 0.625, 1.0, 0.625), (0.4375, 0.0, 0.4375, 0.5625, 1.0, 0.5625)], &[(0.25, 0.0, 0.25, 0.75, 1.5, 0.75)]), // cobblestone_wall
    ("minecraft:cobblestone_wall[east=low,north=tall,south=none,up=true,waterlogged=true,west=none]", &[(0.25, 0.0, 0.25, 0.75, 1.0, 0.75), (0.3125, 0.0, 0.0, 0.6875, 1.0, 0.6875), (0.3125, 0.0, 0.3125, 1.0, 0.875, 0.6875), (0.375, 0.0, 0.375, 0.625, 1.0, 0.625), (0.4375, 0.0, 0.0, 0.5625, 1.0, 0.5625), (0.4375, 0.0, 0.4375, 0.5625, 1.0, 0.5625), (0.4375, 0.0, 0.4375, 1.0, 0.8125, 0.5625)], &[(0.25, 0.0, 0.25, 0.75, 1.5, 0.75), (0.3125, 0.0, 0.0, 0.6875, 1.5, 0.6875), (0.3125, 0.0, 0.3125, 1.0, 1.5, 0.6875)]), // cobblestone_wall
    ("minecraft:cobblestone_wall[east=low,north=low,south=low,up=false,waterlogged=true,west=low]", &[(0.0, 0.0, 0.3125, 0.6875, 0.875, 0.6875), (0.0, 0.0, 0.4375, 0.5625, 0.8125, 0.5625), (0.3125, 0.0, 0.0, 0.6875, 0.875, 0.6875), (0.3125, 0.0, 0.3125, 0.6875, 0.875, 1.0), (0.3125, 0.0, 0.3125, 1.0, 0.875, 0.6875), (0.4375, 0.0, 0.0, 0.5625, 0.8125, 0.5625), (0.4375, 0.0, 0.4375, 0.5625, 0.8125, 1.0), (0.4375, 0.0, 0.4375, 1.0, 0.8125, 0.5625)], &[(0.0, 0.0, 0.3125, 0.6875, 1.5, 0.6875), (0.3125, 0.0, 0.0, 0.6875, 1.5, 0.6875), (0.3125, 0.0, 0.3125, 0.6875, 1.5, 1.0), (0.3125, 0.0, 0.3125, 1.0, 1.5, 0.6875)]), // cobblestone_wall
    ("minecraft:oak_door[facing=north,half=lower,hinge=left,open=false,powered=true]", &[(0.0, 0.0, 0.8125, 1.0, 1.0, 1.0)], &[(0.0, 0.0, 0.8125, 1.0, 1.0, 1.0)]), // oak_door
    ("minecraft:oak_door[facing=north,half=upper,hinge=left,open=false,powered=true]", &[(0.0, 0.0, 0.8125, 1.0, 1.0, 1.0)], &[(0.0, 0.0, 0.8125, 1.0, 1.0, 1.0)]), // oak_door
    ("minecraft:oak_door[facing=east,half=lower,hinge=right,open=true,powered=true]", &[(0.0, 0.0, 0.8125, 1.0, 1.0, 1.0)], &[(0.0, 0.0, 0.8125, 1.0, 1.0, 1.0)]), // oak_door
    ("minecraft:oak_door[facing=west,half=upper,hinge=left,open=true,powered=true]", &[(0.0, 0.0, 0.8125, 1.0, 1.0, 1.0)], &[(0.0, 0.0, 0.8125, 1.0, 1.0, 1.0)]), // oak_door
    ("minecraft:oak_trapdoor[facing=north,half=bottom,open=false,powered=true,waterlogged=true]", &[(0.0, 0.0, 0.0, 1.0, 0.1875, 1.0)], &[(0.0, 0.0, 0.0, 1.0, 0.1875, 1.0)]), // oak_trapdoor
    ("minecraft:oak_trapdoor[facing=east,half=top,open=false,powered=true,waterlogged=true]", &[(0.0, 0.8125, 0.0, 1.0, 1.0, 1.0)], &[(0.0, 0.8125, 0.0, 1.0, 1.0, 1.0)]), // oak_trapdoor
    ("minecraft:oak_trapdoor[facing=east,half=bottom,open=true,powered=true,waterlogged=true]", &[(0.0, 0.0, 0.0, 0.1875, 1.0, 1.0)], &[(0.0, 0.0, 0.0, 0.1875, 1.0, 1.0)]), // oak_trapdoor
    ("minecraft:oak_trapdoor[facing=south,half=top,open=true,powered=true,waterlogged=true]", &[(0.0, 0.0, 0.0, 1.0, 1.0, 0.1875)], &[(0.0, 0.0, 0.0, 1.0, 1.0, 0.1875)]), // oak_trapdoor
    ("minecraft:oak_fence[east=true,north=true,south=false,waterlogged=true,west=false]", &[(0.375, 0.0, 0.0, 0.625, 1.0, 0.5), (0.375, 0.0, 0.375, 0.625, 1.0, 0.625), (0.5, 0.0, 0.375, 1.0, 1.0, 0.625)], &[(0.375, 0.0, 0.0, 0.625, 1.5, 0.5), (0.375, 0.0, 0.375, 0.625, 1.5, 0.625), (0.5, 0.0, 0.375, 1.0, 1.5, 0.625)]), // oak_fence
    ("minecraft:oak_fence[east=true,north=false,south=true,waterlogged=true,west=false]", &[(0.375, 0.0, 0.375, 0.625, 1.0, 0.625), (0.375, 0.0, 0.5, 0.625, 1.0, 1.0), (0.5, 0.0, 0.375, 1.0, 1.0, 0.625)], &[(0.375, 0.0, 0.375, 0.625, 1.5, 0.625), (0.375, 0.0, 0.5, 0.625, 1.5, 1.0), (0.5, 0.0, 0.375, 1.0, 1.5, 0.625)]), // oak_fence
    ("minecraft:glass_pane[east=false,north=true,south=true,waterlogged=true,west=false]", &[(0.4375, 0.0, 0.0, 0.5625, 1.0, 0.5), (0.4375, 0.0, 0.4375, 0.5625, 1.0, 0.5625), (0.4375, 0.0, 0.5, 0.5625, 1.0, 1.0)], &[(0.4375, 0.0, 0.0, 0.5625, 1.0, 0.5), (0.4375, 0.0, 0.4375, 0.5625, 1.0, 0.5625), (0.4375, 0.0, 0.5, 0.5625, 1.0, 1.0)]), // glass_pane
    ("minecraft:glass_pane[east=true,north=false,south=false,waterlogged=true,west=true]", &[(0.0, 0.0, 0.4375, 0.5, 1.0, 0.5625), (0.4375, 0.0, 0.4375, 0.5625, 1.0, 0.5625), (0.5, 0.0, 0.4375, 1.0, 1.0, 0.5625)], &[(0.0, 0.0, 0.4375, 0.5, 1.0, 0.5625), (0.4375, 0.0, 0.4375, 0.5625, 1.0, 0.5625), (0.5, 0.0, 0.4375, 1.0, 1.0, 0.5625)]), // glass_pane
    ("minecraft:torch", &[(0.375, 0.0, 0.375, 0.625, 0.625, 0.625)], &[]), // torch
    ("minecraft:wall_torch[facing=east]", &[(0.0, 0.1875, 0.34375, 0.3125, 0.8125, 0.65625)], &[]), // wall_torch
    ("minecraft:wall_torch[facing=south]", &[(0.34375, 0.1875, 0.0, 0.65625, 0.8125, 0.3125)], &[]), // wall_torch
    ("minecraft:lever[face=floor,facing=north,powered=false]", &[(0.3125, 0.0, 0.25, 0.6875, 0.375, 0.75)], &[]), // lever
    ("minecraft:lever[face=wall,facing=south,powered=true]", &[(0.3125, 0.25, 0.0, 0.6875, 0.75, 0.375)], &[]), // lever
    ("minecraft:stone_button[face=floor,facing=north,powered=false]", &[(0.3125, 0.0, 0.375, 0.6875, 0.125, 0.625)], &[]), // stone_button
    ("minecraft:stone_button[face=wall,facing=east,powered=true]", &[(0.0, 0.375, 0.3125, 0.0625, 0.625, 0.6875)], &[]), // stone_button
    ("minecraft:oak_pressure_plate[powered=false]", &[(0.0625, 0.0, 0.0625, 0.9375, 0.0625, 0.9375)], &[]), // oak_pressure_plate
    ("minecraft:oak_pressure_plate[powered=true]", &[(0.0625, 0.0, 0.0625, 0.9375, 0.03125, 0.9375)], &[]), // oak_pressure_plate
    ("minecraft:white_carpet", &[(0.0, 0.0, 0.0, 1.0, 0.0625, 1.0)], &[(0.0, 0.0, 0.0, 1.0, 0.0625, 1.0)]), // white_carpet
    ("minecraft:white_bed[facing=north,occupied=true,part=foot]", &[(0.0, 0.0, 0.8125, 0.1875, 0.1875, 1.0), (0.0, 0.1875, 0.0, 1.0, 0.5625, 1.0), (0.8125, 0.0, 0.8125, 1.0, 0.1875, 1.0)], &[(0.0, 0.0, 0.8125, 0.1875, 0.1875, 1.0), (0.0, 0.1875, 0.0, 1.0, 0.5625, 1.0), (0.8125, 0.0, 0.8125, 1.0, 0.1875, 1.0)]), // white_bed
    ("minecraft:white_bed[facing=north,occupied=true,part=head]", &[(0.0, 0.0, 0.0, 0.1875, 0.1875, 0.1875), (0.0, 0.1875, 0.0, 1.0, 0.5625, 1.0), (0.8125, 0.0, 0.0, 1.0, 0.1875, 0.1875)], &[(0.0, 0.0, 0.0, 0.1875, 0.1875, 0.1875), (0.0, 0.1875, 0.0, 1.0, 0.5625, 1.0), (0.8125, 0.0, 0.0, 1.0, 0.1875, 0.1875)]), // white_bed
    ("minecraft:white_bed[facing=east,occupied=true,part=head]", &[(0.0, 0.1875, 0.0, 1.0, 0.5625, 1.0), (0.8125, 0.0, 0.0, 1.0, 0.1875, 0.1875), (0.8125, 0.0, 0.8125, 1.0, 0.1875, 1.0)], &[(0.0, 0.1875, 0.0, 1.0, 0.5625, 1.0), (0.8125, 0.0, 0.0, 1.0, 0.1875, 0.1875), (0.8125, 0.0, 0.8125, 1.0, 0.1875, 1.0)]), // white_bed
    ("minecraft:chest[facing=north,type=single,waterlogged=true]", &[(0.0625, 0.0, 0.0625, 0.9375, 0.875, 0.9375)], &[(0.0625, 0.0, 0.0625, 0.9375, 0.875, 0.9375)]), // chest
    ("minecraft:chest[facing=east,type=left,waterlogged=true]", &[(0.0625, 0.0, 0.0625, 0.9375, 0.875, 1.0)], &[(0.0625, 0.0, 0.0625, 0.9375, 0.875, 1.0)]), // chest
    ("minecraft:hopper[enabled=true,facing=down]", &[(0.0, 0.625, 0.0, 1.0, 0.6875, 1.0), (0.0, 0.6875, 0.0, 1.0, 1.0, 0.125), (0.0, 0.6875, 0.125, 0.125, 1.0, 1.0), (0.125, 0.6875, 0.875, 1.0, 1.0, 1.0), (0.25, 0.25, 0.25, 0.75, 0.625, 0.75), (0.375, 0.0, 0.5, 0.625, 0.5, 0.75), (0.875, 0.6875, 0.125, 1.0, 1.0, 0.875)], &[(0.0, 0.625, 0.0, 1.0, 0.6875, 1.0), (0.0, 0.6875, 0.0, 1.0, 1.0, 0.125), (0.0, 0.6875, 0.125, 0.125, 1.0, 1.0), (0.125, 0.6875, 0.875, 1.0, 1.0, 1.0), (0.25, 0.25, 0.25, 0.75, 0.625, 0.75), (0.375, 0.0, 0.5, 0.625, 0.5, 0.75), (0.875, 0.6875, 0.125, 1.0, 1.0, 0.875)]), // hopper
    ("minecraft:hopper[enabled=false,facing=east]", &[(0.0, 0.625, 0.0, 1.0, 0.6875, 1.0), (0.0, 0.6875, 0.0, 1.0, 1.0, 0.125), (0.0, 0.6875, 0.125, 0.125, 1.0, 1.0), (0.125, 0.6875, 0.875, 1.0, 1.0, 1.0), (0.25, 0.25, 0.25, 0.75, 0.625, 0.75), (0.5, 0.25, 0.375, 1.0, 0.5, 0.625), (0.875, 0.6875, 0.125, 1.0, 1.0, 0.875)], &[(0.0, 0.625, 0.0, 1.0, 0.6875, 1.0), (0.0, 0.6875, 0.0, 1.0, 1.0, 0.125), (0.0, 0.6875, 0.125, 0.125, 1.0, 1.0), (0.125, 0.6875, 0.875, 1.0, 1.0, 1.0), (0.25, 0.25, 0.25, 0.75, 0.625, 0.75), (0.5, 0.25, 0.375, 1.0, 0.5, 0.625), (0.875, 0.6875, 0.125, 1.0, 1.0, 0.875)]), // hopper
    ("minecraft:anvil[facing=north]", &[(0.125, 0.0, 0.125, 0.875, 0.25, 0.875), (0.1875, 0.625, 0.0, 0.8125, 1.0, 1.0), (0.25, 0.25, 0.1875, 0.75, 0.3125, 0.8125), (0.375, 0.3125, 0.25, 0.625, 0.625, 0.75)], &[(0.125, 0.0, 0.125, 0.875, 0.25, 0.875), (0.1875, 0.625, 0.0, 0.8125, 1.0, 1.0), (0.25, 0.25, 0.1875, 0.75, 0.3125, 0.8125), (0.375, 0.3125, 0.25, 0.625, 0.625, 0.75)]), // anvil
    ("minecraft:anvil[facing=east]", &[(0.0, 0.625, 0.1875, 1.0, 1.0, 0.8125), (0.125, 0.0, 0.125, 0.875, 0.25, 0.875), (0.1875, 0.25, 0.25, 0.8125, 0.3125, 0.75), (0.25, 0.3125, 0.375, 0.75, 0.625, 0.625)], &[(0.0, 0.625, 0.1875, 1.0, 1.0, 0.8125), (0.125, 0.0, 0.125, 0.875, 0.25, 0.875), (0.1875, 0.25, 0.25, 0.8125, 0.3125, 0.75), (0.25, 0.3125, 0.375, 0.75, 0.625, 0.625)]), // anvil
    ("minecraft:rail[shape=north_south,waterlogged=true]", &[(0.0, 0.0, 0.0, 1.0, 0.125, 1.0)], &[]), // rail
    ("minecraft:rail[shape=east_west,waterlogged=true]", &[(0.0, 0.0, 0.0, 1.0, 0.125, 1.0)], &[]), // rail
    ("minecraft:rail[shape=ascending_east,waterlogged=true]", &[(0.0, 0.0, 0.0, 1.0, 0.5, 1.0)], &[]), // rail
    ("minecraft:ladder[facing=north,waterlogged=true]", &[(0.0, 0.0, 0.8125, 1.0, 1.0, 1.0)], &[(0.0, 0.0, 0.8125, 1.0, 1.0, 1.0)]), // ladder
    ("minecraft:ladder[facing=east,waterlogged=true]", &[(0.0, 0.0, 0.0, 0.1875, 1.0, 1.0)], &[(0.0, 0.0, 0.0, 0.1875, 1.0, 1.0)]), // ladder
    ("minecraft:candle[candles=1,lit=true,waterlogged=true]", &[(0.4375, 0.0, 0.4375, 0.5625, 0.375, 0.5625)], &[(0.4375, 0.0, 0.4375, 0.5625, 0.375, 0.5625)]), // candle
    ("minecraft:candle[candles=4,lit=false,waterlogged=true]", &[(0.3125, 0.0, 0.3125, 0.6875, 0.375, 0.625)], &[(0.3125, 0.0, 0.3125, 0.6875, 0.375, 0.625)]), // candle
    ("minecraft:campfire[facing=north,lit=true,signal_fire=true,waterlogged=true]", &[(0.0, 0.0, 0.0, 1.0, 0.4375, 1.0)], &[(0.0, 0.0, 0.0, 1.0, 0.4375, 1.0)]), // campfire
    ("minecraft:campfire[facing=east,lit=false,signal_fire=true,waterlogged=true]", &[(0.0, 0.0, 0.0, 1.0, 0.4375, 1.0)], &[(0.0, 0.0, 0.0, 1.0, 0.4375, 1.0)]), // campfire
    ("minecraft:lectern[facing=north,has_book=true,powered=false]", &[(0.0, 0.0, 0.0, 1.0, 0.125, 1.0), (0.0, 0.625, 0.0625, 1.0, 0.875, 0.3333333125), (0.0, 0.75, 0.3333333125, 1.0, 1.0, 0.6041666875), (0.0, 0.875, 0.6041666875, 1.0, 1.125, 0.875), (0.25, 0.125, 0.25, 0.75, 0.875, 0.75)], &[(0.0, 0.0, 0.0, 1.0, 0.125, 1.0), (0.25, 0.125, 0.25, 0.75, 0.875, 0.75)]), // lectern
    ("minecraft:lectern[facing=east,has_book=false,powered=false]", &[(0.0, 0.0, 0.0, 1.0, 0.125, 1.0), (0.125, 0.875, 0.0, 0.3958333125, 1.125, 1.0), (0.25, 0.125, 0.25, 0.75, 0.875, 0.75), (0.3958333125, 0.75, 0.0, 0.6666666875, 1.0, 1.0), (0.6666666875, 0.625, 0.0, 0.9375, 0.875, 1.0)], &[(0.0, 0.0, 0.0, 1.0, 0.125, 1.0), (0.25, 0.125, 0.25, 0.75, 0.875, 0.75)]), // lectern
    ("minecraft:stonecutter[facing=north]", &[(0.0, 0.0, 0.0, 1.0, 0.5625, 1.0)], &[(0.0, 0.0, 0.0, 1.0, 0.5625, 1.0)]), // stonecutter
    ("minecraft:stonecutter[facing=east]", &[(0.0, 0.0, 0.0, 1.0, 0.5625, 1.0)], &[(0.0, 0.0, 0.0, 1.0, 0.5625, 1.0)]), // stonecutter
    ("minecraft:oak_fence_gate[facing=north,in_wall=false,open=false,powered=true]", &[(0.0, 0.0, 0.375, 1.0, 1.0, 0.625)], &[(0.0, 0.0, 0.375, 1.0, 1.5, 0.625)]), // oak_fence_gate
    ("minecraft:oak_fence_gate[facing=east,in_wall=true,open=true,powered=true]", &[(0.375, 0.0, 0.0, 0.625, 0.8125, 1.0)], &[]), // oak_fence_gate
    ("minecraft:oak_sign[rotation=0,waterlogged=true]", &[(0.25, 0.0, 0.25, 0.75, 1.0, 0.75)], &[]), // oak_sign
    ("minecraft:oak_wall_sign[facing=north,waterlogged=true]", &[(0.0, 0.28125, 0.875, 1.0, 0.78125, 1.0)], &[]), // oak_wall_sign
    ("minecraft:oak_hanging_sign[attached=false,rotation=0,waterlogged=true]", &[(0.1875, 0.0, 0.1875, 0.8125, 1.0, 0.8125)], &[]), // oak_hanging_sign
    ("minecraft:oak_hanging_sign[attached=true,rotation=4,waterlogged=true]", &[(0.1875, 0.0, 0.1875, 0.8125, 1.0, 0.8125)], &[]), // oak_hanging_sign
    ("minecraft:scaffolding[bottom=true,distance=0,waterlogged=true]", &[(0.0, 0.0, 0.0, 0.125, 0.125, 1.0), (0.0, 0.0, 0.0, 0.125, 1.0, 0.125), (0.0, 0.0, 0.0, 1.0, 0.125, 0.125), (0.0, 0.0, 0.0, 1.0, 0.125, 1.0), (0.0, 0.0, 0.875, 0.125, 1.0, 1.0), (0.0, 0.0, 0.875, 1.0, 0.125, 1.0), (0.0, 0.875, 0.0, 1.0, 1.0, 1.0), (0.875, 0.0, 0.0, 1.0, 0.125, 1.0), (0.875, 0.0, 0.0, 1.0, 1.0, 0.125), (0.875, 0.0, 0.875, 1.0, 1.0, 1.0)], &[]), // scaffolding
    ("minecraft:scaffolding[bottom=false,distance=3,waterlogged=true]", &[(0.0, 0.0, 0.0, 0.125, 1.0, 0.125), (0.0, 0.0, 0.875, 0.125, 1.0, 1.0), (0.0, 0.875, 0.0, 1.0, 1.0, 1.0), (0.875, 0.0, 0.0, 1.0, 1.0, 0.125), (0.875, 0.0, 0.875, 1.0, 1.0, 1.0)], &[]), // scaffolding
    ("minecraft:redstone_wire[east=none,north=side,power=0,south=side,west=none]", &[(0.1875, 0.0, 0.0, 0.8125, 0.0625, 0.5), (0.1875, 0.0, 0.1875, 0.8125, 0.0625, 0.8125), (0.1875, 0.0, 0.5, 0.8125, 0.0625, 1.0)], &[]), // redstone_wire
    ("minecraft:glow_lichen[down=false,east=false,north=true,south=false,up=true,waterlogged=true,west=false]", &[(0.0, 0.0, 0.0, 1.0, 1.0, 0.0625), (0.0, 0.9375, 0.0, 1.0, 1.0, 1.0)], &[]), // glow_lichen
    ("minecraft:vine[east=false,north=true,south=false,up=false,west=false]", &[(0.0, 0.0, 0.0, 1.0, 1.0, 0.0625)], &[]), // vine
    ("minecraft:pink_petals[facing=north,flower_amount=1]", &[(0.0, 0.0, 0.0, 0.5, 0.1875, 0.5)], &[]), // pink_petals
    ("minecraft:pink_petals[facing=east,flower_amount=4]", &[(0.0, 0.0, 0.0, 1.0, 0.1875, 1.0)], &[]), // pink_petals
];

#[test]
fn voxel_shapes_match_26_4_1_bytecode_cases() {
    let states = state_by_name();
    assert!(CASES.len() >= 60);
    for (name, expected_outline, expected_collision) in CASES {
        let id = *states.get(*name).unwrap_or_else(|| panic!("missing state {name}"));
        let outline = outline_shape_boxes(id);
        let collision = collision_shape_boxes(id);
        assert_eq!(
            quantized(outline),
            expected_quantized(expected_outline),
            "outline mismatch for {name}"
        );
        assert_eq!(
            quantized(collision),
            expected_quantized(expected_collision),
            "collision mismatch for {name}"
        );
        assert_eq!(shape_boxes(id), outline, "shape_boxes alias for {name}");
    }
}

#[test]
fn outline_and_collision_roles_differ_for_vanilla_families() {
    let states = state_by_name();
    let id = |name: &str| *states.get(name).unwrap_or_else(|| panic!("missing {name}"));

    // Torches, levers, buttons, pressure plates, rails and vines: outline non-empty, collision empty.
    for name in [
        "minecraft:torch",
        "minecraft:lever[face=floor,facing=north,powered=false]",
        "minecraft:stone_button[face=floor,facing=north,powered=false]",
        "minecraft:oak_pressure_plate[powered=false]",
        "minecraft:rail[shape=north_south,waterlogged=true]",
        "minecraft:vine[east=false,north=true,south=false,up=false,west=false]",
    ] {
        let sid = id(name);
        assert!(!outline_shape_boxes(sid).is_empty(), "{name} outline");
        assert!(collision_shape_boxes(sid).is_empty(), "{name} collision");
        assert!(!shape_is_empty(sid), "{name} shape_is_empty");
        assert!(collision_shape_is_empty(sid), "{name} collision empty");
    }

    // Fences / walls / fence gates: collision is taller (1.5 blocks) than the outline.
    for name in [
        "minecraft:oak_fence[east=true,north=true,south=false,waterlogged=true,west=false]",
        "minecraft:cobblestone_wall[east=low,north=tall,south=none,up=true,waterlogged=true,west=none]",
        "minecraft:oak_fence_gate[facing=north,in_wall=false,open=false,powered=true]",
    ] {
        let sid = id(name);
        assert!(!outline_shape_boxes(sid).is_empty(), "{name} outline");
        assert!(!collision_shape_boxes(sid).is_empty(), "{name} collision");
        assert_ne!(
            quantized(outline_shape_boxes(sid)),
            quantized(collision_shape_boxes(sid)),
            "{name} collision/outline should differ"
        );
        let max_outline = outline_shape_boxes(sid).iter().map(|b| b.max_y).fold(0.0_f64, f64::max);
        let max_collision = collision_shape_boxes(sid).iter().map(|b| b.max_y).fold(0.0_f64, f64::max);
        assert!(max_collision > max_outline, "{name} taller collision");
    }

    // Air and fluids have empty outline and collision shapes.
    for name in ["minecraft:air", "minecraft:water[level=0]", "minecraft:lava[level=0]"] {
        let sid = id(name);
        assert!(outline_shape_boxes(sid).is_empty(), "{name} outline");
        assert!(collision_shape_boxes(sid).is_empty(), "{name} collision");
    }
}

#[test]
fn every_state_has_o1_lookup_and_honest_coverage() {
    assert_eq!(STATE_COUNT, 37840);
    assert_eq!(STATE_SHAPE_INDEX.len(), STATE_COUNT);
    assert_eq!(STATE_COLLISION_SHAPE_INDEX.len(), STATE_COUNT);
    assert_eq!(OUTLINE_EXACT_BYTECODE_STATES, STATE_COUNT as u32);
    assert_eq!(COLLISION_EXACT_BYTECODE_STATES, STATE_COUNT as u32);
    assert_eq!(OUTLINE_FALLBACK_STATES, 0);
    assert_eq!(COLLISION_FALLBACK_STATES, 0);
    for id in 0..STATE_COUNT as u32 {
        let _ = outline_shape_boxes(id);
        let _ = collision_shape_boxes(id);
        assert_eq!(shape_boxes(id), outline_shape_boxes(id));
        assert_eq!(shape_is_empty(id), outline_shape_boxes(id).is_empty());
        assert_eq!(collision_shape_is_empty(id), collision_shape_boxes(id).is_empty());
    }
}
