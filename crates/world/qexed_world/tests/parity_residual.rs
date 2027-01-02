//! 原版区块逐方块 / 逐光照残差根因回归（Java 26.4.1 真值）。
//!
//! 与 `vanilla_chunk_parity_gate` 使用同一条 Rust 生成管线
//! （`generate_chunks_with_light`），但不放宽任何判定口径：
//! - `#[ignore]` 诊断用例只在显式提供 `QEXED_RESIDUAL_VANILLA` 时运行，用于输出
//!   结构化迁移矩阵 / Y 层分布 / 光照 nibble 差异，辅助定位根因；
//! - 普通 `#[test]` 用例为离线黄金向量回归，锁定已核实的 26.4.1 根因修正。

use std::collections::{BTreeMap, HashMap};
use std::io::Write as _;
use std::sync::Arc;

use qexed_world::chunk::nbt::{
    chunk_to_nbt_with_light, decode_chunk_blocks, generate_chunks_with_light,
};
use qexed_world::data::VanillaData;
use qexed_world::decoration::features::overworld::{
    MultifaceGrowthConfig, parse_multiface_growth, place_multiface_growth,
};
use qexed_world::decoration::level_view::{HeightmapType, LevelView};
use qexed_world::decoration::predicates::HolderSet;
use qexed_world::density::ParsedDensityFunctions;
use qexed_world::noise::random::WorldgenRandom;
use qexed_world::World;

fn report(text: &str) {
    let mut err = std::io::stderr();
    let _ = err.write_all(format!("[parity_residual] {text}\n").as_bytes());
}

fn state_label(data: &VanillaData, id: u32) -> String {
    let mut props: Vec<String> = data
        .blocks
        .props(id)
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect();
    props.sort();
    if props.is_empty() {
        data.blocks.name(id).to_string()
    } else {
        format!("{}[{}]", data.blocks.name(id), props.join(","))
    }
}

fn sections_by_y(tag: &qexed_nbt::Tag) -> BTreeMap<i32, &std::collections::HashMap<String, qexed_nbt::Tag>> {
    let qexed_nbt::Tag::Compound(root) = tag else {
        panic!("root not compound");
    };
    let Some(qexed_nbt::Tag::List(_, sections)) = root.get("sections") else {
        panic!("no sections");
    };
    let mut out = BTreeMap::new();
    for sec in sections.iter() {
        let qexed_nbt::Tag::Compound(map) = sec else { continue };
        let sy = match map.get("Y") {
            Some(qexed_nbt::Tag::Byte(v)) => *v as i32,
            Some(qexed_nbt::Tag::Int(v)) => *v,
            _ => continue,
        };
        out.insert(sy, map.as_ref());
    }
    out
}

fn light_bytes(sec: &std::collections::HashMap<String, qexed_nbt::Tag>, key: &str) -> Option<Vec<u8>> {
    match sec.get(key) {
        Some(qexed_nbt::Tag::ByteArray(bytes)) => Some(bytes.iter().map(|&b| b as u8).collect()),
        _ => None,
    }
}

/// 针对已由修正 oracle 生成的真值 NBT 输出结构化残差诊断（不改判定口径）。
/// 最小 `LevelView`：空气背景 + 少量人工放置的支撑方块。
struct GrowthView<'a> {
    data: &'a VanillaData,
    blocks: HashMap<(i32, i32, i32), u32>,
    random: WorldgenRandom,
}

impl<'a> GrowthView<'a> {
    fn new(data: &'a VanillaData) -> Self {
        Self {
            data,
            blocks: HashMap::new(),
            random: WorldgenRandom::xoroshiro(0),
        }
    }
}

impl LevelView for GrowthView<'_> {
    fn data(&self) -> &VanillaData { self.data }
    fn get_block(&self, x: i32, y: i32, z: i32) -> u32 {
        self.blocks.get(&(x, y, z)).copied().unwrap_or(0)
    }
    fn set_block(&mut self, x: i32, y: i32, z: i32, state: u32) -> bool {
        self.blocks.insert((x, y, z), state);
        true
    }
    fn biome_at(&self, _x: i32, _y: i32, _z: i32) -> String { "minecraft:plains".into() }
    fn get_height(&self, _htype: HeightmapType, _x: i32, _z: i32) -> i32 { 63 }
    fn min_y(&self) -> i32 { -64 }
    fn max_y(&self) -> i32 { 319 }
    fn sea_level(&self) -> i32 { 63 }
    fn level_random(&mut self) -> &mut WorldgenRandom { &mut self.random }
}

fn growth_config(data: &VanillaData, block: &str, can_be_placed_on: Vec<&str>) -> MultifaceGrowthConfig {
    let default_state = data.blocks.default_state(block).expect("default state");
    MultifaceGrowthConfig {
        block_name: block.to_string(),
        default_state,
        sculk_vein: block == "minecraft:sculk_vein",
        search_range: 1,
        can_place_on_floor: false,
        can_place_on_ceiling: true,
        can_place_on_wall: false,
        chance_of_spreading: 0.0,
        can_be_placed_on: HolderSet::Values(can_be_placed_on.into_iter().map(str::to_string).collect()),
    }
}

/// 26.4.1 `MultifaceBlock.canAttachTo` 是 `supportShape` 与 `collisionShape` 两个
/// 满面判定的析取。树叶 `collisionFullBlock=true` 但 `faceSturdy` 全 0，
/// 因此 `glow_lichen` / `sculk_vein` 必须能附着在树叶的整方块碰撞面上。
#[test]
fn multiface_growth_attaches_to_full_collision_leaves() {
    let data = Arc::new(VanillaData::bundled().expect("bundled vanilla data"));
    let leaves = data.blocks.default_state("minecraft:oak_leaves").expect("oak_leaves");
    assert!(data.blocks.collision_full_block(leaves));
    assert!(!data.blocks.is_face_sturdy(leaves, 0)); // DOWN 方向 faceSturdy 为 false

    let cfg = growth_config(&data, "minecraft:glow_lichen", vec!["minecraft:oak_leaves"]);
    let mut view = GrowthView::new(&data);
    view.blocks.insert((0, 1, 0), leaves);
    let mut random = WorldgenRandom::xoroshiro(1);
    assert!(place_multiface_growth(&mut view, &mut random, (0, 0, 0), &cfg));
    let placed = view.get_block(0, 0, 0);
    assert_eq!(data.blocks.name(placed), "minecraft:glow_lichen");
    assert_eq!(data.blocks.prop_bool(placed, "up"), Some(true));
}

/// `feature/sculk_vein.json` 原版配置回归：静止水源上放置的 `sculk_vein` 必须
/// 带 `waterlogged=true`，且 `SculkVeinSpreaderConfig` 不把 `sculk` 视为可替换支撑。
#[test]
fn sculk_vein_parses_vanilla_config_and_waterlogs_in_water_source() {
    let data = Arc::new(VanillaData::bundled().expect("bundled vanilla data"));
    let json = data.require_raw("feature", "minecraft:sculk_vein").expect("sculk_vein json");
    let cfg = parse_multiface_growth(&data, json).expect("parse sculk_vein");
    assert!(cfg.sculk_vein);
    assert_eq!(cfg.block_name, "minecraft:sculk_vein");
    assert_eq!(cfg.search_range, 20);
    assert!((cfg.chance_of_spreading - 1.0).abs() < 1e-6);

    let stone = data.blocks.default_state("minecraft:stone").expect("stone");
    let water = data.blocks.default_state("minecraft:water").expect("water");
    let mut view = GrowthView::new(&data);
    view.blocks.insert((0, 1, 0), stone);
    view.blocks.insert((0, 0, 0), water);
    let mut random = WorldgenRandom::xoroshiro(7);
    assert!(place_multiface_growth(&mut view, &mut random, (0, 0, 0), &cfg));
    let placed = view.get_block(0, 0, 0);
    assert_eq!(data.blocks.name(placed), "minecraft:sculk_vein");
    assert_eq!(data.blocks.prop_bool(placed, "waterlogged"), Some(true));
    assert_eq!(data.blocks.prop_bool(placed, "up"), Some(true));
}

#[test]
#[ignore = "diagnostic: requires QEXED_RESIDUAL_VANILLA pointing to a vanilla 26.4.1 chunk NBT"]
fn diagnose_residual_against_vanilla_nbt() {
    let path = std::env::var("QEXED_RESIDUAL_VANILLA")
        .expect("QEXED_RESIDUAL_VANILLA required");
    let seed: i64 = std::env::var("QEXED_RESIDUAL_SEED").unwrap_or_else(|_| "42".into()).parse().unwrap();
    let cx: i32 = std::env::var("QEXED_RESIDUAL_CX").unwrap_or_else(|_| "0".into()).parse().unwrap();
    let cz: i32 = std::env::var("QEXED_RESIDUAL_CZ").unwrap_or_else(|_| "0".into()).parse().unwrap();

    let data = Arc::new(VanillaData::bundled().expect("bundled vanilla data"));
    let parsed = Arc::new(ParsedDensityFunctions::load(&data).expect("parsed density functions"));
    let mut world = World::new(&data, &parsed, seed, "normal", "overworld").expect("World::new");
    let mut chunks = generate_chunks_with_light(&mut world, &[(cx, cz)]).expect("generate_chunks_with_light");
    let (chunk, light) = chunks.remove(0);
    let ours = chunk_to_nbt_with_light(&data, &chunk, &light);
    let ours_bytes = qexed_nbt::to_vec_canonical("", &ours).expect("encode ours");
    let ours_tag = qexed_nbt::named::from_slice(&ours_bytes).expect("decode ours").1;
    let vanilla_bytes = std::fs::read(&path).expect("read vanilla NBT");
    let vanilla_tag = qexed_nbt::named::from_slice(&vanilla_bytes).expect("decode vanilla NBT").1;

    let bo = decode_chunk_blocks(&data, &ours_tag, chunk.min_y, chunk.height).expect("decode ours blocks");
    let bv = decode_chunk_blocks(&data, &vanilla_tag, chunk.min_y, chunk.height).expect("decode vanilla blocks");
    let mut migration: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_y: BTreeMap<i32, usize> = BTreeMap::new();
    let mut samples: Vec<String> = Vec::new();
    let mut total = 0usize;
    for (idx, (&o, &v)) in bo.iter().zip(bv.iter()).enumerate() {
        if o == v {
            continue;
        }
        total += 1;
        let local = idx % 256;
        let x = local % 16;
        let z = local / 16;
        let y = chunk.min_y + (idx / 256) as i32;
        *migration.entry(format!("{} -> {}", data.blocks.name(o), data.blocks.name(v))).or_insert(0) += 1;
        *by_y.entry(y).or_insert(0) += 1;
        if samples.len() < 25 {
            samples.push(format!("    ({x},{y},{z}) qexed={} vanilla={}", state_label(&data, o), state_label(&data, v)));
        }
    }
    report(&format!("seed={seed} chunk=({cx},{cz}) block_mismatches={total}"));
    let mut mig: Vec<_> = migration.iter().map(|(k, &v)| (k.clone(), v)).collect();
    mig.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    report("[1] migration matrix:");
    for (k, v) in mig.iter().take(30) {
        report(&format!("    {k}: {v}"));
    }
    report("[2] Y distribution (top 20):");
    let mut yv: Vec<_> = by_y.iter().map(|(&y, &c)| (y, c)).collect();
    yv.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    for (y, c) in yv.iter().take(20) {
        report(&format!("    y={y}: {c}"));
    }
    report("[3] samples:");
    for s in &samples {
        report(s);
    }

    // 诊断：列出 5x5 光照邻域内、与 `EMISSION_STATES` 匹配的发光方块及其坐标。
    {
        let light_src = include_str!("../src/chunk/light.rs");
        let emission_block = light_src
            .split("const EMISSION_STATES: &[(u32, u8)] = &[")
            .nth(1)
            .and_then(|s| s.split("];").next())
            .unwrap_or("");
        let emitting: std::collections::HashSet<u32> = emission_block
            .split(',')
            .filter_map(|tok| {
                let t = tok.trim().trim_start_matches('(').split(',').next()?.trim();
                t.parse::<u32>().ok()
            })
            .collect();
        let padded: Vec<(i32, i32)> = (-2..=2)
            .flat_map(|dx| (-2..=2).map(move |dz| (cx + dx, cz + dz)))
            .collect();
        let mut pad_world =
            World::new(&data, &parsed, seed, "normal", "overworld").expect("World::new pad");
        let pad_chunks = pad_world.generate_chunks(&padded).expect("pad chunks");
        let mut found = Vec::new();
        for pc in &pad_chunks {
            let x0 = pc.chunk_x * 16;
            let z0 = pc.chunk_z * 16;
            for sy in 0..pc.sections.len() {
                let y0 = pc.min_y + sy as i32 * 16;
                if y0 > 8 || y0 + 16 < -4 {
                    continue;
                }
                for (i, &s) in pc.sections[sy].iter().enumerate() {
                    if s == 0 || !emitting.contains(&s) {
                        continue;
                    }
                    let lx = i & 15;
                    let lz = (i >> 4) & 15;
                    let ly = i >> 8;
                    let x = x0 + lx as i32;
                    let y = y0 + ly as i32;
                    let z = z0 + lz as i32;
                    if (x - cx * 16).abs() <= 18 && (z - cz * 16).abs() <= 18 && (-4..=8).contains(&y) {
                        found.push(format!("({x},{y},{z}) {}", state_label(&data, s)));
                    }
                }
            }
        }
        report(&format!("[5] emitting states near center (y in [-4,8], xz within +-18): {}", found.len()));
        for s in found.iter().take(30) {
            report(s);
        }
    }

    if let Ok(neighbor_path) = std::env::var("QEXED_RESIDUAL_NEIGHBOR_VANILLA") {
        let ncx: i32 = std::env::var("QEXED_RESIDUAL_NEIGHBOR_CX").unwrap().parse().unwrap();
        let ncz: i32 = std::env::var("QEXED_RESIDUAL_NEIGHBOR_CZ").unwrap().parse().unwrap();
        let mut nworld = World::new(&data, &parsed, seed, "normal", "overworld").expect("neighbor world");
        let mut nchunks = nworld.generate_chunks(&[(ncx, ncz)]).expect("neighbor chunk");
        let nchunk = nchunks.remove(0);
        let n_ours = chunk_to_nbt_with_light(&data, &nchunk, &{
            generate_chunks_with_light(&mut nworld, &[(ncx, ncz)]).unwrap().remove(0).1
        });
        let nbo = decode_chunk_blocks(&data, &n_ours, nchunk.min_y, nchunk.height).unwrap();
        let nbv = decode_chunk_blocks(
            &data,
            &qexed_nbt::named::from_slice(&std::fs::read(&neighbor_path).unwrap()).unwrap().1,
            nchunk.min_y,
            nchunk.height,
        ).unwrap();
        let mut nmig: BTreeMap<String, usize> = BTreeMap::new();
        let mut ntotal = 0usize;
        let mut nglow_samples: Vec<String> = Vec::new();
        let mut nglow_all_o: Vec<String> = Vec::new();
        let mut nglow_all_v: Vec<String> = Vec::new();
        for (idx, (&o, &v)) in nbo.iter().zip(nbv.iter()).enumerate() {
            if o == v { continue; }
            ntotal += 1;
            let on = data.blocks.name(o);
            let vn = data.blocks.name(v);
            *nmig.entry(format!("{on} -> {vn}")).or_insert(0) += 1;
            if (on.contains("glow_lichen") || vn.contains("glow_lichen")) && nglow_samples.len() < 20 {
                let local = idx % 256;
                let x = ncx * 16 + (local % 16) as i32;
                let z = ncz * 16 + (local / 16) as i32;
                let y = nchunk.min_y + (idx / 256) as i32;
                nglow_samples.push(format!("    ({x},{y},{z}) qexed={} vanilla={}", state_label(&data, o), state_label(&data, v)));
            }
        }
        for (idx, (&o, &v)) in nbo.iter().zip(nbv.iter()).enumerate() {
            let local = idx % 256;
            let x = ncx * 16 + (local % 16) as i32;
            let z = ncz * 16 + (local / 16) as i32;
            let y = nchunk.min_y + (idx / 256) as i32;
            if data.blocks.name(o).ends_with("glow_lichen") && nglow_all_o.len() < 40 {
                nglow_all_o.push(format!("({x},{y},{z}) {}", state_label(&data, o)));
            }
            if data.blocks.name(v).ends_with("glow_lichen") && nglow_all_v.len() < 40 {
                nglow_all_v.push(format!("({x},{y},{z}) {}", state_label(&data, v)));
            }
        }
        report(&format!("[6b] neighbor glow_lichen ours={} vanilla={}", nglow_all_o.len(), nglow_all_v.len()));
        for s in &nglow_all_o { report(&format!("    Q {s}")); }
        for s in &nglow_all_v { report(&format!("    V {s}")); }
        report(&format!("[6] neighbor chunk ({ncx},{ncz}) block_mismatches={ntotal}"));
        let mut sorted: Vec<_> = nmig.iter().map(|(k, &v)| (k.clone(), v)).collect();
        sorted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        for (k, v) in sorted.iter().take(15) {
            report(&format!("    {k}: {v}"));
        }
        report(&format!("[6b] glow_lichen related samples ({}):", nglow_samples.len()));
        for s in &nglow_samples { report(s); }
    }

    let mut glow_o: Vec<String> = Vec::new();
    let mut glow_v: Vec<String> = Vec::new();
    for (idx, (&o, &v)) in bo.iter().zip(bv.iter()).enumerate() {
        let local = idx % 256;
        let x = cx * 16 + (local % 16) as i32;
        let z = cz * 16 + (local / 16) as i32;
        let y = chunk.min_y + (idx / 256) as i32;
        if data.blocks.name(o).ends_with("glow_lichen") && glow_o.len() < 40 {
            glow_o.push(format!("({x},{y},{z}) {}", state_label(&data, o)));
        }
        if data.blocks.name(v).ends_with("glow_lichen") && glow_v.len() < 40 {
            glow_v.push(format!("({x},{y},{z}) {}", state_label(&data, v)));
        }
    }
    report(&format!("[5a] center glow_lichen ours={} vanilla={}", glow_o.len(), glow_v.len()));
    for s in glow_o.iter().take(20) { report(&format!("    Q {s}")); }
    for s in glow_v.iter().take(20) { report(&format!("    V {s}")); }

    let so = sections_by_y(&ours_tag);
    let sv = sections_by_y(&vanilla_tag);
    for label in ["BlockLight", "SkyLight"] {
        let mut nibs = 0usize;
        let mut sec_diff: BTreeMap<i32, usize> = BTreeMap::new();
        let mut light_samples: Vec<String> = Vec::new();
        let mut context_light_samples: Vec<String> = Vec::new();
        for (sy, vsec) in &sv {
            let Some(vb) = light_bytes(vsec, label) else { continue };
            let Some(ob) = so.get(sy).and_then(|s| light_bytes(s, label)) else { continue };
            for (i, (&o, &v)) in ob.iter().zip(vb.iter()).enumerate() {
                for half in 0..2 {
                    let ov = if half == 0 { o & 0x0f } else { (o >> 4) & 0x0f };
                    let vv = if half == 0 { v & 0x0f } else { (v >> 4) & 0x0f };
                    if ov != vv {
                        nibs += 1;
                        *sec_diff.entry(*sy).or_insert(0) += 1;
                        if light_samples.len() < 12 {
                            let ni = i * 2 + half;
                            let ly = (ni >> 8) & 15;
                            let lz = (ni >> 4) & 15;
                            let lx = ni & 15;
                            light_samples.push(format!(
                                "    sy={sy} local=({lx},{ly},{lz}) qexed={ov} vanilla={vv}"
                            ));
                        }
                        if label == "BlockLight" && ov > vv && context_light_samples.len() < 12 {
                            let ni = i * 2 + half;
                            let ly = (ni >> 8) & 15;
                            let lz = (ni >> 4) & 15;
                            let lx = ni & 15;
                            let world_y = (sy << 4) + ly as i32;
                            let idx = ((world_y - chunk.min_y) as usize) * 256
                                + (lz << 4) + lx;
                            let o = bo.get(idx).copied().unwrap_or(0);
                            let v = bv.get(idx).copied().unwrap_or(0);
                            context_light_samples.push(format!(
                                "    sy={sy} local=({lx},{ly},{lz}) qexed_state={} [id={o}] vanilla_state={} [id={v}]",
                                state_label(&data, o),
                                state_label(&data, v),
                            ));
                        }
                    }
                }
            }
        }
        report(&format!("[4] {label}: nibble_mismatches={nibs} by_section={sec_diff:?}"));
        for s in &light_samples {
            report(s);
        }
        for s in &context_light_samples {
            report(s);
        }
    }
}
