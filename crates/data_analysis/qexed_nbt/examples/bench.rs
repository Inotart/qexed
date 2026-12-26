//! Rough throughput benchmark for qexed_nbt (run with `--release`).
//!
//! Usage: cargo run --release --example bench -p qexed_nbt
use qexed_nbt::named::{from_slice, to_vec};
use qexed_nbt::net::NetNbtIo;
use qexed_nbt::nbt_serde::{from_tag, to_tag};
use qexed_nbt::Tag;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;

fn chunk_like() -> Tag {
    let mut root = HashMap::new();
    for i in 0..24 {
        let data: Vec<i64> = (0..4096)
            .map(|x| (x as i64).wrapping_mul(i * 7919 + 13))
            .collect();
        root.insert(format!("section_{i}"), Tag::LongArray(Arc::from(data)));
    }
    let mut bytes = Vec::with_capacity(1 << 20);
    let mut x = 0x1234_5678u32;
    for _ in 0..(1 << 20) {
        x = x.wrapping_mul(1664525).wrapping_add(1013904223);
        bytes.push((x >> 24) as u8);
    }
    root.insert("biomes".into(), Tag::byte_array_from_u8_slice(&bytes));
    Tag::Compound(Arc::new(root))
}

fn compound_heavy() -> Tag {
    let mut root = HashMap::new();
    for i in 0..20_000 {
        let mut m = HashMap::new();
        m.insert("id".into(), Tag::Int(i));
        m.insert("name".into(), Tag::String(Arc::from("entity_name")));
        m.insert("x".into(), Tag::Double(i as f64 * 0.5));
        root.insert(format!("e_{i}"), Tag::Compound(Arc::new(m)));
    }
    Tag::Compound(Arc::new(root))
}

#[derive(Serialize, Deserialize)]
struct Entity {
    id: i32,
    name: String,
    x: f64,
}

fn bench<F: FnMut()>(name: &str, size: usize, iters: u32, mut f: F) {
    for _ in 0..3 {
        f();
    }
    let t = Instant::now();
    for _ in 0..iters {
        f();
    }
    let per = t.elapsed() / iters;
    let mib_s = (size as f64 / (1024.0 * 1024.0)) / per.as_secs_f64();
    qexed_log::stdout_line(&format!("{name:40} {:>10.2} ms   {:>8.1} MiB/s",
        per.as_secs_f64() * 1000.0,
        mib_s));
}

fn main() {
    let chunk = chunk_like();
    let chunk_bytes = to_vec("", &chunk).unwrap();
    qexed_log::stdout_line(&format!("chunk-like payload: {} bytes", chunk_bytes.len()));
    bench("named encode (to_vec)", chunk_bytes.len(), 50, || {
        black_box(to_vec("", black_box(&chunk)).unwrap());
    });
    bench("named decode (from_slice)", chunk_bytes.len(), 50, || {
        black_box(from_slice(black_box(&chunk_bytes)).unwrap());
    });
    bench("net encode (to_writer)", chunk_bytes.len(), 50, || {
        let mut v = Vec::with_capacity(chunk_bytes.len());
        NetNbtIo::to_writer(&mut v, black_box(&chunk), false).unwrap();
        black_box(v);
    });
    let mut net_bytes = Vec::with_capacity(chunk_bytes.len());
    NetNbtIo::to_writer(&mut net_bytes, &chunk, false).unwrap();
    bench("net decode (from_reader)", net_bytes.len(), 50, || {
        black_box(
            NetNbtIo::from_reader(std::io::Cursor::new(black_box(&net_bytes)), false).unwrap(),
        );
    });

    let heavy = compound_heavy();
    let heavy_bytes = to_vec("", &heavy).unwrap();
    qexed_log::stdout_line(&format!("\ncompound-heavy payload: {} bytes", heavy_bytes.len()));
    bench("named encode (to_vec)", heavy_bytes.len(), 10, || {
        black_box(to_vec("", black_box(&heavy)).unwrap());
    });
    bench("named decode (from_slice)", heavy_bytes.len(), 10, || {
        black_box(from_slice(black_box(&heavy_bytes)).unwrap());
    });

    let entities: Vec<Entity> = (0..20_000)
        .map(|id| Entity {
            id,
            name: "entity_name".into(),
            x: id as f64 * 0.5,
        })
        .collect();
    let entity_tag = to_tag(&entities).unwrap();
    let mut wrapper = HashMap::new();
    wrapper.insert("entities".to_string(), entity_tag.clone());
    let entity_bytes = to_vec("", &Tag::Compound(Arc::new(wrapper))).unwrap();
    qexed_log::stdout_line(&format!("\nserde entities payload: {} bytes", entity_bytes.len()));
    bench("serde to_tag", entity_bytes.len(), 20, || {
        black_box(to_tag(black_box(&entities)).unwrap());
    });
    bench("serde from_tag", entity_bytes.len(), 20, || {
        let v: Vec<Entity> = from_tag(black_box(&entity_tag)).unwrap();
        black_box(v);
    });
}
