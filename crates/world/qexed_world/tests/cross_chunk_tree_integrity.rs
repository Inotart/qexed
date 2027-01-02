//! 通用跨区块完整性不变量专项门禁（覆盖全部特征，不枚举白名单）。
//!
//! 判据：对任意批次 `generate_chunks(&targets)`，其中每个目标区块的 canonical
//! NBT 必须与单独 `generate_chunks(&[该目标])`（完整 5×5 邻域）逐字节一致。
//! 若成立，则任何跨区块特征（树冠/原木、leaf_litter、海草/海带、矿石/矿脉、
//! 紫晶洞、disk/sand/gravel/clay、结构件、藤蔓、花、冰/雪等经 Region 共享写入
//! 邻块的特征）都不可能被切割或缺失，包括 >64 目标 O(N) tile 的 union 外沿 2 圈。
//!
//! 场景 26.4.1 seed=12345：
//! - (100..115, 200..215) 16×16 = 256 目标（>64 批量），内含大量跨
//!   x=15/x=16、z=15/z=16 边界的 spruce 树（原木 + 树冠 + leaf_litter）；
//! - (100..103, 200..203) 4×4 小批量（≤64）；
//! - (300..308, 400..408) 非矩形 80 目标批次（L 形，含不规则 union 外沿）。

use std::collections::BTreeMap;
use std::sync::Mutex;

use qexed_world::chunk::{Chunk, nbt::chunk_to_nbt};
use qexed_world::data::VanillaData;
use qexed_world::density::ParsedDensityFunctions;
use qexed_world::World;

static HEAVY_LOCK: Mutex<()> = Mutex::new(());

const SEED: i64 = 12345;
const MIN_Y: i32 = -64;
const HEIGHT: i32 = 384;

fn canonical_nbt(data: &VanillaData, chunk: &Chunk) -> Vec<u8> {
    qexed_nbt::to_vec_canonical("", &chunk_to_nbt(data, chunk)).unwrap()
}

fn parallel_singles<'a>(
    data: &'a VanillaData,
    parsed: &'a ParsedDensityFunctions,
    keys: &[(i32, i32)],
) -> BTreeMap<(i32, i32), Chunk> {
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .min(16);
    let size = keys.len().div_ceil(workers);
    let results: Vec<Vec<Chunk>> = std::thread::scope(|scope| {
        let handles: Vec<_> = keys
            .chunks(size)
            .map(|group| {
                scope.spawn(move || {
                    let mut w = World::new(data, parsed, SEED, "normal", "overworld").unwrap();
                    group
                        .iter()
                        .map(|&key| w.generate_chunks(&[key]).unwrap().remove(0))
                        .collect()
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    results
        .into_iter()
        .flatten()
        .map(|c| ((c.chunk_x, c.chunk_z), c))
        .collect()
}

fn first_block_diff(data: &VanillaData, a: &Chunk, b: &Chunk) -> Option<(i32, i32, i32, String, String)> {
    for y in MIN_Y..MIN_Y + HEIGHT {
        for lz in 0..16 {
            for lx in 0..16 {
                let sa = a.get_block(lx, y, lz);
                let sb = b.get_block(lx, y, lz);
                if sa != sb {
                    return Some((
                        (a.chunk_x << 4) + lx as i32,
                        y,
                        (a.chunk_z << 4) + lz as i32,
                        data.blocks.name(sa).to_string(),
                        data.blocks.name(sb).to_string(),
                    ));
                }
            }
        }
    }
    None
}

fn assert_batch_equals_singles(
    data: &VanillaData,
    parsed: &ParsedDensityFunctions,
    label: &str,
    keys: &[(i32, i32)],
) {
    let mut world = World::new(data, parsed, SEED, "normal", "overworld").unwrap();
    let batch = world.generate_chunks(keys).unwrap();
    assert_eq!(batch.len(), keys.len(), "{label}: batch length");
    let singles = parallel_singles(data, parsed, keys);
    for chunk in &batch {
        let key = (chunk.chunk_x, chunk.chunk_z);
        let single = &singles[&key];
        let batch_bytes = canonical_nbt(data, chunk);
        let single_bytes = canonical_nbt(data, single);
        if batch_bytes != single_bytes {
            let first = first_block_diff(data, single, chunk);
            panic!(
                "{label}: cross-chunk invariant violated at {key:?}; first block diff={first:?}"
            );
        }
        assert_eq!(
            chunk.heightmaps, single.heightmaps,
            "{label}: heightmaps differ at {key:?}"
        );
    }
    log::info!("{label}: {}/{} targets byte-identical to singles", keys.len(), keys.len());
}

#[test]
fn general_cross_chunk_invariant_all_features() {
    let _guard = HEAVY_LOCK.lock().unwrap();
    let data = VanillaData::bundled().unwrap();
    let parsed = ParsedDensityFunctions::load(&data).unwrap();

    let small: Vec<(i32, i32)> = (0..4)
        .flat_map(|z| (0..4).map(move |x| (100 + x, 200 + z)))
        .collect();
    assert_batch_equals_singles(&data, &parsed, "small_4x4", &small);

    // 16×16 = 256 > 64 目标：重点覆盖 union 外沿 2 圈与全部内部边界。
    let big: Vec<(i32, i32)> = (0..16)
        .flat_map(|z| (0..16).map(move |x| (100 + x, 200 + z)))
        .collect();
    assert_batch_equals_singles(&data, &parsed, "big_16x16", &big);

    // 非矩形批量（L 形 80 目标），验证不规则 union 外沿 2 圈。
    let nonrect: Vec<(i32, i32)> = (0..9)
        .flat_map(|z| (0..9).map(move |x| (300 + x, 400 + z)))
        .filter(|&(x, z)| (x - 300) + (z - 400) < 16)
        .collect();
    assert_batch_equals_singles(&data, &parsed, "nonrect_80", &nonrect);
}

/// 确认上述场景包含真实跨 x=15/x=16 与 z=15/z=16 边界的树（原木/树叶/leaf_litter），
/// 防止未来数据或种子变动使跨边界树回归场景失效。
#[test]
fn cross_boundary_tree_scenario_present() {
    let _guard = HEAVY_LOCK.lock().unwrap();
    let data = VanillaData::bundled().unwrap();
    let parsed = ParsedDensityFunctions::load(&data).unwrap();
    let keys: Vec<(i32, i32)> = (0..16)
        .flat_map(|z| (0..16).map(move |x| (100 + x, 200 + z)))
        .collect();
    let mut world = World::new(&data, &parsed, SEED, "normal", "overworld").unwrap();
    let chunks = world.generate_chunks(&keys).unwrap();
    let mut cross_x = 0usize;
    let mut cross_z = 0usize;
    for c in &chunks {
        for y in MIN_Y..MIN_Y + HEIGHT {
            for lz in 0..16 {
                for lx in 0..16 {
                    let name = data.blocks.name(c.get_block(lx, y, lz));
                    let is_tree = ((name.ends_with("_log") || name.ends_with("_log_away"))
                        && !name.contains("dripleaf"))
                        || name.contains("_leaves");
                    if !is_tree {
                        continue;
                    }
                    if (lx == 15 || lx == 0) && c.chunk_x > 100 && c.chunk_x < 115 {
                        cross_x += 1;
                    }
                    if (lz == 15 || lz == 0) && c.chunk_z > 200 && c.chunk_z < 215 {
                        cross_z += 1;
                    }
                }
            }
        }
    }
    assert!(cross_x >= 100, "cross-x boundary tree blocks: {cross_x}");
    assert!(cross_z >= 100, "cross-z boundary tree blocks: {cross_z}");
    log::info!("cross_x={cross_x} cross_z={cross_z}");
}
