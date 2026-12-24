//! `qexed-world` CLI: data validation, parity checks, selfcheck and region roundtrip.

use std::collections::HashMap;
use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use qexed_world::chunk::nbt::{
    chunk_to_nbt, decode_chunk_biomes, decode_chunk_blocks, decode_chunk_heightmaps,
};
use qexed_world::data::{VanillaData, WORLDSGEN_KINDS};
use qexed_world::density::ParsedDensityFunctions;
use qexed_world::region;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    let cmd = args.get(1).map(String::as_str).unwrap_or("");
    let opts = parse_opts(&args[2..]);
    let result = match cmd {
        "vanilla-data" => cmd_vanilla_data(&opts),
        "parity" => cmd_parity(&opts),
        "selfcheck" => cmd_selfcheck(&opts),
        "region-roundtrip" => cmd_region_roundtrip(&opts),
        other => Err(format!(
            "unknown command `{other}`; expected vanilla-data|parity|selfcheck|region-roundtrip"
        )),
    };
    match result {
        Ok(msg) => {
            println!("{msg}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("ERROR: {e}");
            ExitCode::FAILURE
        }
    }
}

fn parse_opts(args: &[String]) -> HashMap<String, Vec<String>> {
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    let mut i = 0;
    while i < args.len() {
        if let Some(key) = args[i].strip_prefix("--") {
            if key == "chunks" {
                i += 1;
                let values = out.entry(key.to_string()).or_default();
                while i < args.len() && !args[i].starts_with("--") {
                    values.push(args[i].clone());
                    i += 1;
                }
                continue;
            }
            if let Some(val) = args.get(i + 1) {
                if !val.starts_with("--") {
                    out.entry(key.to_string()).or_default().push(val.clone());
                    i += 2;
                    continue;
                }
            }
            out.entry(key.to_string()).or_default().push("true".into());
            i += 1;
        } else {
            out.entry("positional".into())
                .or_default()
                .push(args[i].clone());
            i += 1;
        }
    }
    out
}

fn opt<'a>(opts: &'a HashMap<String, Vec<String>>, key: &str) -> Option<&'a str> {
    opts.get(key).and_then(|v| v.first()).map(String::as_str)
}

fn flag(opts: &HashMap<String, Vec<String>>, key: &str) -> bool {
    opts.get(key).is_some()
}

fn load_data(opts: &HashMap<String, Vec<String>>) -> Result<std::sync::Arc<VanillaData>, String> {
    let root = match opt(opts, "root") {
        Some(r) => PathBuf::from(r),
        None => std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/vanilla"),
    };
    VanillaData::load(root).map_err(|e| format!("load data: {e}"))
}

fn cmd_vanilla_data(opts: &HashMap<String, Vec<String>>) -> Result<String, String> {
    let data = load_data(opts)?;
    let parsed =
        ParsedDensityFunctions::load(&data).map_err(|e| format!("parse density functions: {e}"))?;
    let mut lines = Vec::new();
    lines.push(format!(
        "block_states: {} blocks, {} max_state_id",
        data.blocks.blocks.len(),
        data.blocks.max_state_id
    ));
    for kind in WORLDSGEN_KINDS {
        lines.push(format!("  {kind}: {}", data.count(kind)));
    }
    lines.push(format!("  density_function AST: {}", parsed.len()));
    if flag(opts, "expect") {
        let checks = [
            ("biome", 68usize),
            ("noise", 65),
            ("noise_settings", 7),
            ("material_rule", 44),
            ("material_condition", 8),
            ("density_function", 55),
            ("world_preset", 7),
            ("multi_noise_biome_source_parameter_list", 4),
        ];
        for (kind, expected) in checks {
            let actual = data.count(kind);
            if actual < expected {
                return Err(format!(
                    "registry `{kind}` has {actual} entries, expected >= {expected}"
                ));
            }
        }
        lines.push("EXPECT OK".into());
    }
    Ok(lines.join("\n"))
}

fn dim_min_max(data: &VanillaData, dimension: &str, preset_id: &str) -> (i32, i32) {
    let id = if dimension.contains(':') {
        dimension.to_string()
    } else {
        format!("minecraft:{dimension}")
    };
    let dim_type = data
        .raw("world_preset", preset_id)
        .and_then(|preset| preset.get("dimensions"))
        .and_then(|dims| dims.get(&id))
        .and_then(|dim| dim.get("type"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("minecraft:overworld");
    let raw = data.raw("dimension_type", dim_type);
    let min_y = raw
        .and_then(|v| v.get("min_y"))
        .and_then(|x| x.as_i64())
        .unwrap_or(-64) as i32;
    let height = raw
        .and_then(|v| v.get("height"))
        .and_then(|x| x.as_i64())
        .unwrap_or(384) as i32;
    (min_y, height)
}

fn cmd_parity(opts: &HashMap<String, Vec<String>>) -> Result<String, String> {
    let data = load_data(opts)?;
    let parsed =
        ParsedDensityFunctions::load(&data).map_err(|e| format!("parse density functions: {e}"))?;
    let seed: i64 = opt(opts, "seed")
        .unwrap_or("12345")
        .parse()
        .map_err(|_| "bad seed")?;
    let dimension = opt(opts, "dimension").unwrap_or("minecraft:overworld");
    let preset = opt(opts, "preset").unwrap_or("minecraft:normal");
    let preset_id = if preset.contains(':') {
        preset.to_string()
    } else {
        format!("minecraft:{preset}")
    };
    let reference = PathBuf::from(opt(opts, "reference").ok_or("parity requires --reference")?);
    let manifest_path = if reference.join("manifest.json").is_file() {
        reference.join("manifest.json")
    } else {
        reference
            .parent()
            .unwrap_or(&reference)
            .join("manifest.json")
    };
    let manifest: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&manifest_path).map_err(|e| format!("manifest: {e}"))?,
    )
    .map_err(|e| format!("manifest json: {e}"))?;
    let dims = manifest
        .get("dimensions")
        .and_then(|v| v.as_object())
        .ok_or("manifest missing dimensions")?;
    let entries = dims
        .get(dimension)
        .and_then(|v| v.as_array())
        .ok_or("manifest missing dimension")?;

    let mut world = qexed_world::World::new(&data, &parsed, seed, &preset_id, dimension)
        .map_err(|e| format!("world init: {e}"))?;
    let (min_y, height) = dim_min_max(&data, dimension, &preset_id);
    let mut total_blocks = 0usize;
    let mut total_mismatch = 0usize;
    let mut total_biome_cells = 0usize;
    let mut total_biome_mismatch = 0usize;
    let mut total_heightmap_columns = 0usize;
    let mut total_heightmap_mismatch = 0usize;
    let mut diff_pairs: HashMap<(String, String), usize> = HashMap::new();
    let mut report = Vec::new();

    let t0 = std::time::Instant::now();
    let targets: Vec<(i32, i32)> = entries
        .iter()
        .map(|entry| {
            (
                entry["x"].as_i64().unwrap() as i32,
                entry["z"].as_i64().unwrap() as i32,
            )
        })
        .collect();
    let generated = world
        .generate_chunks(&targets)
        .map_err(|e| format!("generate chunks: {e}"))?;
    let elapsed = t0.elapsed();
    eprintln!(
        "generated {} chunks in {:.2}s",
        generated.len(),
        elapsed.as_secs_f64()
    );
    let mut generated_iter = generated.into_iter();

    for entry in entries {
        let cx: i32 = entry["x"].as_i64().unwrap() as i32;
        let cz: i32 = entry["z"].as_i64().unwrap() as i32;
        let file = entry["file"].as_str().unwrap();
        let raw = std::fs::read(reference.join(file)).map_err(|e| format!("read {file}: {e}"))?;
        let nbt_bytes = if file.ends_with(".z") {
            use std::io::Read;
            let mut out = Vec::new();
            flate2::read::ZlibDecoder::new(raw.as_slice())
                .read_to_end(&mut out)
                .map_err(|e| format!("zlib {file}: {e}"))?;
            out
        } else {
            raw
        };
        let (_, nbt) = qexed_nbt::from_slice(&nbt_bytes).map_err(|e| format!("nbt {file}: {e}"))?;
        let expected = decode_chunk_blocks(&data, &nbt, min_y, height)
            .map_err(|e| format!("decode {file}: {e}"))?;
        let expected_biomes = decode_chunk_biomes(&nbt, min_y, height)
            .map_err(|e| format!("decode biomes {file}: {e}"))?;
        let chunk = generated_iter
            .next()
            .ok_or_else(|| format!("missing generated chunk ({cx},{cz})"))?;
        let got = chunk_to_nbt(&data, &chunk);
        if let Ok(dir) = std::env::var("QEXED_DUMP_DIR") {
            let _ = std::fs::create_dir_all(&dir);
            let bytes = qexed_nbt::to_vec("", &got).map_err(|e| e.to_string())?;
            let _ = std::fs::write(
                std::path::Path::new(&dir).join(format!("c.{cx}.{cz}.nbt")),
                bytes,
            );
        }
        let actual = decode_chunk_blocks(&data, &got, min_y, height).map_err(|e| e.to_string())?;
        if std::env::var_os("QEXED_PROGRESS").is_some() {
            let mut h: HashMap<&str, usize> = HashMap::new();
            for &s in &actual {
                *h.entry(data.blocks.name(s)).or_insert(0) += 1;
            }
            let mut v: Vec<_> = h.into_iter().collect();
            v.sort_by(|a, b| b.1.cmp(&a.1));
            eprintln!("got hist: {:?}", &v[..v.len().min(15)]);
        }
        let actual_biomes = decode_chunk_biomes(&got, min_y, height).map_err(|e| e.to_string())?;
        let expected_heightmaps = decode_chunk_heightmaps(&nbt, height)
            .map_err(|e| format!("decode heightmaps {file}: {e}"))?;
        let actual_heightmaps = decode_chunk_heightmaps(&got, height)
            .map_err(|e| format!("decode generated heightmaps {file}: {e}"))?;
        let mut heightmap_mismatch = 0usize;
        for name in [
            "WORLD_SURFACE",
            "OCEAN_FLOOR",
            "MOTION_BLOCKING",
            "MOTION_BLOCKING_NO_LEAVES",
        ] {
            let expected_values = &expected_heightmaps[name];
            let actual_values = &actual_heightmaps[name];
            let hm_diff = expected_values
                .iter()
                .zip(actual_values)
                .filter(|(e, a)| e != a)
                .count();
            heightmap_mismatch += hm_diff;
        }
        total_heightmap_columns += 4 * 256;
        total_heightmap_mismatch += heightmap_mismatch;
        let mut biome_diff_samples = Vec::new();
        let mut biome_mismatch = 0usize;
        for (i, (e, a)) in expected_biomes.iter().zip(&actual_biomes).enumerate() {
            if e != a {
                biome_mismatch += 1;
                if biome_diff_samples.len() < 6 {
                    let y = min_y + (i / 256) as i32;
                    let z = (i % 256) / 16;
                    let x = i % 16;
                    biome_diff_samples.push(format!("({x},{y},{z}) exp={e} got={a}"));
                }
            }
        }
        total_biome_cells += expected_biomes.len();
        total_biome_mismatch += biome_mismatch;
        let mut mismatch = 0usize;
        let mut first_diff = String::new();
        let mut diff_samples = Vec::new();
        for (i, (&e, &a)) in expected.iter().zip(actual.iter()).enumerate() {
            if e != a {
                mismatch += 1;
                *diff_pairs
                    .entry((data.blocks.name(e).into(), data.blocks.name(a).into()))
                    .or_insert(0) += 1;
                if first_diff.is_empty() {
                    let y = min_y + (i / 256) as i32;
                    let z = (i % 256) / 16;
                    let x = i % 16;
                    first_diff = format!(
                        "first diff at ({x},{y},{z}) expected={} got={}",
                        data.blocks.name(e),
                        data.blocks.name(a)
                    );
                }
                if diff_samples.len() < 6 {
                    let y = min_y + (i / 256) as i32;
                    let z = (i % 256) / 16;
                    let x = i % 16;
                    diff_samples.push(format!(
                        "({x},{y},{z}) exp={} got={}",
                        data.blocks.name(e),
                        data.blocks.name(a)
                    ));
                }
            }
        }
        total_blocks += expected.len();
        total_mismatch += mismatch;
        report.push(format!(
            "chunk ({cx},{cz}) {file}: blocks {mismatch}/{}; biomes {biome_mismatch}/{}; heightmaps {heightmap_mismatch}/1024 {}",
            expected.len(),
            expected_biomes.len(),
            if mismatch == 0 && biome_mismatch == 0 && heightmap_mismatch == 0 {
                "OK".into()
            } else {
                format!(
                    "block: {} | samples: {}; biome samples: {}",
                    first_diff,
                    diff_samples.join("; "),
                    biome_diff_samples.join("; ")
                )
            }
        ));
    }
    let summary = format!(
        "PARITY {dimension}: {}/{} blocks match ({:.4}%); {} block mismatches; {}/{} biome cells match; {} biome mismatches; {}/{} heightmap columns match; {} heightmap mismatches",
        total_blocks - total_mismatch,
        total_blocks,
        100.0 * (total_blocks - total_mismatch) as f64 / total_blocks.max(1) as f64,
        total_mismatch,
        total_biome_cells - total_biome_mismatch,
        total_biome_cells,
        total_biome_mismatch,
        total_heightmap_columns - total_heightmap_mismatch,
        total_heightmap_columns,
        total_heightmap_mismatch
    );
    report.push(summary.clone());
    let mut pairs: Vec<_> = diff_pairs.into_iter().collect();
    pairs.sort_by(|a, b| b.1.cmp(&a.1));
    report.push("DIFF PAIRS (expected -> got):".into());
    for ((e, a), n) in pairs.iter().take(100) {
        report.push(format!("  {n:6}  {e} -> {a}"));
    }
    let text = report.join("\n");
    if total_mismatch > 0 || total_biome_mismatch > 0 {
        Err(text)
    } else {
        Ok(text)
    }
}

fn cmd_selfcheck(opts: &HashMap<String, Vec<String>>) -> Result<String, String> {
    let data = load_data(opts)?;
    let parsed =
        ParsedDensityFunctions::load(&data).map_err(|e| format!("parse density functions: {e}"))?;
    let seed: i64 = opt(opts, "seed")
        .unwrap_or("12345")
        .parse()
        .map_err(|_| "bad seed")?;
    let mut w1 = qexed_world::World::new(
        &data,
        &parsed,
        seed,
        "minecraft:normal",
        "minecraft:overworld",
    )
    .map_err(|e| format!("world: {e}"))?;
    let mut w2 = qexed_world::World::new(
        &data,
        &parsed,
        seed,
        "minecraft:normal",
        "minecraft:overworld",
    )
    .map_err(|e| format!("world: {e}"))?;
    let c1 = w1.generate_chunk(0, 0).map_err(|e| format!("gen: {e}"))?;
    let c2 = w2.generate_chunk(0, 0).map_err(|e| format!("gen: {e}"))?;
    let nbt1 = chunk_to_nbt(&data, &c1);
    let nbt2 = chunk_to_nbt(&data, &c2);
    if nbt1 != nbt2 {
        return Err("determinism check failed: same seed produced different chunks".into());
    }
    let mut data2_data = data
        .clone_for_selfcheck()
        .map_err(|e| format!("clone data: {e}"))?;
    data2_data.set_sea_level("minecraft:overworld", 120);
    let parsed2 = ParsedDensityFunctions::load(&data2_data).map_err(|e| format!("parse: {e}"))?;
    let mut w3 = qexed_world::World::new(
        &data2_data,
        &parsed2,
        seed,
        "minecraft:normal",
        "minecraft:overworld",
    )
    .map_err(|e| format!("world: {e}"))?;
    let c3 = w3.generate_chunk(0, 0).map_err(|e| format!("gen: {e}"))?;
    let b1 = decode_chunk_blocks(&data, &nbt1, c1.min_y, c1.height).map_err(|e| e.to_string())?;
    let nbt3 = chunk_to_nbt(&data2_data, &c3);
    let b3 =
        decode_chunk_blocks(&data2_data, &nbt3, c3.min_y, c3.height).map_err(|e| e.to_string())?;
    let diff = b1.iter().zip(b3.iter()).filter(|(a, b)| a != b).count();
    if diff == 0 {
        return Err("JSON-driven check failed: sea_level change did not alter output".into());
    }
    Ok(format!(
        "SELFCHECK OK: determinism exact, sea_level change altered {diff} blocks"
    ))
}

fn cmd_region_roundtrip(opts: &HashMap<String, Vec<String>>) -> Result<String, String> {
    let data = load_data(opts)?;
    let parsed =
        ParsedDensityFunctions::load(&data).map_err(|e| format!("parse density functions: {e}"))?;
    let seed: i64 = opt(opts, "seed")
        .unwrap_or("12345")
        .parse()
        .map_err(|_| "bad seed")?;
    let dimension = opt(opts, "dimension").unwrap_or("minecraft:overworld");
    let chunks = opts
        .get("chunks")
        .map(|values| values.join(" "))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "0,0".into());
    let out_dir = PathBuf::from(opt(opts, "out").unwrap_or("target/qexed_world_region_check"));
    let mut world = qexed_world::World::new(&data, &parsed, seed, "minecraft:normal", dimension)
        .map_err(|e| format!("world: {e}"))?;
    let mut lines = Vec::new();
    for spec in chunks.split_whitespace() {
        let mut it = spec.split(',');
        let cx: i32 = it
            .next()
            .ok_or("bad chunk spec")?
            .parse()
            .map_err(|_| "bad cx")?;
        let cz: i32 = it
            .next()
            .ok_or("bad chunk spec")?
            .parse()
            .map_err(|_| "bad cz")?;
        let chunk = world
            .generate_chunk(cx, cz)
            .map_err(|e| format!("gen: {e}"))?;
        let nbt = chunk_to_nbt(&data, &chunk);
        let bytes = qexed_nbt::to_vec("Level", &nbt).map_err(|e| format!("nbt encode: {e}"))?;
        let rp = region::region_path(&out_dir, cx, cz);
        let readback =
            region::roundtrip(&rp, cx & 31, cz & 31, &bytes).map_err(|e| e.to_string())?;
        let (_, nbt2) =
            qexed_nbt::from_slice(&readback).map_err(|e| format!("readback nbt: {e}"))?;
        if nbt2 != nbt {
            return Err(format!("region roundtrip mismatch for ({cx},{cz})"));
        }
        lines.push(format!(
            "chunk ({cx},{cz}) -> {} roundtrip OK",
            rp.display()
        ));
    }
    lines.push("REGION ROUNDTRIP OK".into());
    Ok(lines.join("\n"))
}
