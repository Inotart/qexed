//! 复现 Minecraft 26.4.1 远处新生成区块为空的问题。
//!
//! 以默认种子 12345 对近处、截图坐标与极端远距离区块分别调用
//! `World::generate_chunks` 与 `World::generate_chunk`，统计非空气方块数与
//! 每 Y 层分布，并检查 `chunk_to_nbt` 与 `.mca` 区域往返后的方块数。

use qexed_world::chunk::nbt::{chunk_to_nbt, decode_chunk_blocks};
use qexed_world::chunk::Chunk;
use qexed_world::data::VanillaData;
use qexed_world::density::ParsedDensityFunctions;
use qexed_world::{World, region};

const SEED: i64 = 12345;
const PRESET: &str = "normal";
const DIMENSION: &str = "overworld";
const CASES: [(i32, i32); 3] = [(0, 0), (714, 7), (-70455, -35)];

struct ChunkStats {
    label: String,
    decorated: usize,
    decorated_y: Vec<(i32, usize)>,
    terrain: usize,
    terrain_y: Vec<(i32, usize)>,
    nbt: usize,
    coords: ((i32, i32), (i32, i32)),
    min_y: i32,
    height: i32,
}

impl ChunkStats {
    fn describe(&self) -> String {
        format!(
            "{}: generate_chunks={} (y={:?}), generate_chunk={} (y={:?}), nbt={}, \
             decorated_coords={:?} terrain_coords={:?} min_y={} height={}",
            self.label,
            self.decorated,
            self.decorated_y,
            self.terrain,
            self.terrain_y,
            self.nbt,
            self.coords.0,
            self.coords.1,
            self.min_y,
            self.height
        )
    }
}

fn non_air(chunk: &Chunk) -> usize {
    chunk
        .sections
        .iter()
        .map(|s| s.iter().filter(|&&v| v != 0).count())
        .sum()
}

fn y_histogram(chunk: &Chunk) -> Vec<(i32, usize)> {
    chunk
        .sections
        .iter()
        .enumerate()
        .map(|(i, s)| (chunk.section_y(i), s.iter().filter(|&&v| v != 0).count()))
        .filter(|&(_, n)| n > 0)
        .collect()
}

#[test]
fn distant_chunks_are_not_empty() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let parsed = ParsedDensityFunctions::load(&data).expect("parsed density functions");
    let mut world = World::new(&data, &parsed, SEED, PRESET, DIMENSION).expect("World::new");
    let air = data
        .blocks
        .default_state("minecraft:air")
        .unwrap_or_else(qexed_world::data::qexed_bridge::air_state_id);

    let mut stats = Vec::new();
    for &(cx, cz) in &CASES {
        let mut batch = world
            .generate_chunks(&[(cx, cz)])
            .unwrap_or_else(|e| panic!("generate_chunks ({cx},{cz}) failed: {e}"));
        let decorated = batch.remove(0);
        let terrain = world
            .generate_chunk(cx, cz)
            .unwrap_or_else(|e| panic!("generate_chunk ({cx},{cz}) failed: {e}"));
        let nbt = chunk_to_nbt(&data, &decorated);
        let blocks = decode_chunk_blocks(&data, &nbt, decorated.min_y, decorated.height)
            .unwrap_or_else(|e| panic!("decode_chunk_blocks ({cx},{cz}) failed: {e}"));
        stats.push(ChunkStats {
            label: format!("chunk ({cx},{cz})"),
            decorated: non_air(&decorated),
            decorated_y: y_histogram(&decorated),
            terrain: non_air(&terrain),
            terrain_y: y_histogram(&terrain),
            nbt: blocks.iter().filter(|&&s| s != air).count(),
            coords: (
                (decorated.chunk_x, decorated.chunk_z),
                (terrain.chunk_x, terrain.chunk_z),
            ),
            min_y: decorated.min_y,
            height: decorated.height,
        });
    }
    let summary = stats
        .iter()
        .map(ChunkStats::describe)
        .collect::<Vec<_>>()
        .join("\n");

    assert!(
        stats.iter().all(|s| s.terrain > 0),
        "terrain-only chunk empty:\n{summary}"
    );
    assert!(
        stats.iter().all(|s| s.decorated > 0),
        "generate_chunks produced empty chunk:\n{summary}"
    );
    assert!(
        stats.iter().all(|s| s.nbt == s.decorated),
        "chunk_to_nbt changed non-air count:\n{summary}"
    );
    assert!(
        stats.iter().all(|s| s.coords.0 == s.coords.1),
        "chunk coordinate mismatch:\n{summary}"
    );
    // 装饰/结构只应增删少量方块，不能清空已有地形层。
    for s in &stats {
        for &(y, count) in &s.terrain_y {
            let got = s
                .decorated_y
                .iter()
                .find(|&&(dy, _)| dy == y)
                .map(|&(_, n)| n)
                .unwrap_or(0);
            assert!(
                got > count / 2,
                "decoration emptied section y={y} of {}: {got} vs {count}\n{summary}",
                s.label
            );
        }
    }
}

/// 截图坐标 XYZ=(11413, -22.49, 123) 落在区块 (713, 7)，y=-22 处应为实心。
#[test]
fn screenshot_position_is_solid() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let parsed = ParsedDensityFunctions::load(&data).expect("parsed density functions");
    let mut world = World::new(&data, &parsed, SEED, PRESET, DIMENSION).expect("World::new");
    let terrain = world.generate_chunk(713, 7).expect("generate_chunk");
    assert_ne!(
        terrain.get_block_world(11413, -22, 123),
        0,
        "terrain at screenshot position is air"
    );
    let mut decorated = world.generate_chunks(&[(713, 7)]).expect("generate_chunks");
    assert_ne!(
        decorated.remove(0).get_block_world(11413, -22, 123),
        0,
        "decorated chunk at screenshot position is air"
    );
}

#[test]
fn distant_chunk_batch_and_walking_never_empties_targets() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let parsed = ParsedDensityFunctions::load(&data).expect("parsed density functions");
    let mut world = World::new(&data, &parsed, SEED, PRESET, DIMENSION).expect("World::new");

    let mut batches: Vec<Vec<(i32, i32)>> = Vec::new();
    // 从出生点逐步走到 (714,7)，模拟客户端视野分批请求。
    for center in [(0, 0), (100, 0), (300, 2), (600, 5), (714, 7)] {
        let mut targets = Vec::new();
        for dx in -2..=2 {
            for dz in -2..=2 {
                targets.push((center.0 + dx, center.1 + dz));
            }
        }
        batches.push(targets);
    }
    for (bi, targets) in batches.iter().enumerate() {
        let chunks = world
            .generate_chunks(targets)
            .unwrap_or_else(|e| panic!("batch {bi} generate_chunks failed: {e}"));
        assert_eq!(chunks.len(), targets.len(), "batch {bi} length");
        let mut empties = Vec::new();
        for (&target, chunk) in targets.iter().zip(&chunks) {
            let count = non_air(chunk);
            if count == 0 || (chunk.chunk_x, chunk.chunk_z) != target {
                empties.push(format!(
                    "({},{})->({},{}) non_air={}",
                    target.0,
                    target.1,
                    chunk.chunk_x,
                    chunk.chunk_z,
                    count
                ));
            }
        }
        assert!(
            empties.is_empty(),
            "batch {bi} empty/mismatched chunks: {empties:?}"
        );
    }
}

#[test]
fn distant_chunk_region_roundtrip() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let parsed = ParsedDensityFunctions::load(&data).expect("parsed density functions");
    let mut world = World::new(&data, &parsed, SEED, PRESET, DIMENSION).expect("World::new");
    let dir = std::env::temp_dir().join(format!("qexed_empty_chunk_repro_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");

    for &(cx, cz) in &CASES {
        let mut batch = world.generate_chunks(&[(cx, cz)]).expect("generate_chunks");
        let nbt = chunk_to_nbt(&data, &batch.remove(0));
        let bytes = qexed_nbt::to_vec_canonical("", &nbt).expect("encode chunk NBT");
        let path = region::region_path(&dir, cx, cz);
        let lx = cx & 31;
        let lz = cz & 31;
        let got = region::roundtrip(&path, lx, lz, &bytes)
            .unwrap_or_else(|e| panic!("region roundtrip ({cx},{cz}) failed: {e}"));
        assert_eq!(got, bytes, "region roundtrip bytes ({cx},{cz})");
        assert_eq!(
            region::region_path(&dir, cx, cz),
            path,
            "region path unstable ({cx},{cz})"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
