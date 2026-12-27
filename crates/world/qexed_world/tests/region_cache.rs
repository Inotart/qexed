//! `qexed_world::region` 进程内区域缓存与扇区级增量写入集成测试。
//!
//! 覆盖：多次 write/read 往返、chunk 增长/缩小、多区块/跨 region、损坏恢复、
//! 外部修改导致的缓存失效、并发读写、大区块上限、真实写盘字节计数。

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::thread;

use qexed_world::region::{
    self, RegionWriteMode, invalidate_all, invalidate_region, read_chunk, region_path,
    region_write_bytes, region_write_calls, reset_region_write_bytes, roundtrip, write_chunk,
    write_chunk_legacy,
};

const SECTOR: usize = 4096;
const HEADER: usize = SECTOR * 2;

/// 全局写计数与写入模式是进程级状态，本文件测试串行执行以避免互相干扰。
fn serial() -> MutexGuard<'static, ()> {
    static SERIAL: Mutex<()> = Mutex::new(());
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

fn test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qexed_region_it_{tag}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn payload(len: usize, seed: u8) -> Vec<u8> {
    (0..len)
        .map(|v| ((v as u64 * 131 + seed as u64 * 17) % 251) as u8)
        .collect()
}

/// 忽略时间戳表后比较两份 `.mca` 文件的字节内容。
fn assert_same_region_bytes(a: &PathBuf, b: &PathBuf) {
    let mut da = fs::read(a).unwrap();
    let mut db = fs::read(b).unwrap();
    assert_eq!(da.len(), db.len(), "region length differs");
    for buf in [&mut da, &mut db] {
        for byte in buf.iter_mut().take(HEADER).skip(SECTOR) {
            *byte = 0;
        }
    }
    assert_eq!(da, db, "region sector/location bytes differ");
}

#[test]
fn repeated_roundtrips_and_growth_shrink_match_legacy_bytes() {
    let _g = serial();
    let dir = test_dir("compat");
    let cached = region_path(&dir, 0, 0);
    let legacy = dir.join("legacy.mca");
    let sizes = [128, 64, 9000, 32, 16_000, 10, 4096, 24_000, 8, 300];
    let mut expected: HashMap<(i32, i32), Vec<u8>> = HashMap::new();
    for (step, &size) in sizes.iter().enumerate() {
        let (lx, lz) = ((step % 3) as i32, (step % 2) as i32);
        let data = payload(size, step as u8);
        write_chunk(&cached, lx, lz, &data).unwrap();
        write_chunk_legacy(&legacy, lx, lz, &data).unwrap();
        expected.insert((lx, lz), data);
        assert_same_region_bytes(&cached, &legacy);
        for (&(x, z), want) in &expected {
            assert_eq!(read_chunk(&cached, x, z).unwrap().unwrap(), *want);
        }
    }
    // 冷加载（清缓存后）依然完全一致。
    invalidate_region(&cached);
    assert_same_region_bytes(&cached, &legacy);
    for (&(x, z), want) in &expected {
        assert_eq!(read_chunk(&cached, x, z).unwrap().unwrap(), *want);
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn roundtrip_api_and_multiple_chunks_and_cross_region_are_isolated() {
    let _g = serial();
    let dir = test_dir("regions");
    let sample = payload(2000, 7);
    assert_eq!(roundtrip(&region_path(&dir, 0, 0), 2, 30, &sample).unwrap(), sample);
    let r0 = region_path(&dir, 0, 0);
    let r1 = region_path(&dir, 32, 0);
    let mut expected: Vec<(PathBuf, i32, i32, Vec<u8>)> = Vec::new();
    for rx in [0, 32] {
        for lx in 0..32 {
            for lz in [0, 17, 31] {
                let path = region_path(&dir, rx, 0);
                let data = payload(64 + (lx as usize * 37 + lz as usize), (rx + lx) as u8);
                write_chunk(&path, lx, lz, &data).unwrap();
                expected.push((path, lx, lz, data));
            }
        }
    }
    assert_ne!(r0, r1);
    for (path, lx, lz, want) in expected {
        assert_eq!(read_chunk(&path, lx, lz).unwrap().unwrap(), want);
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn corrupt_header_and_sector_recover_on_overwrite() {
    let _g = serial();
    let dir = test_dir("corrupt");
    let path = region_path(&dir, 0, 0);
    let keep = payload(400, 1);
    let victim = payload(800, 2);
    write_chunk(&path, 0, 0, &keep).unwrap();
    write_chunk(&path, 1, 0, &victim).unwrap();

    // 将区块 1 的位置表指向越界扇区，模拟头表损坏。
    let mut bytes = fs::read(&path).unwrap();
    bytes[4..8].copy_from_slice(&0x00FF_FFFFu32.to_be_bytes());
    bytes[7] = 1;
    fs::write(&path, &bytes).unwrap();
    invalidate_region(&path);
    assert!(read_chunk(&path, 1, 0).is_err());
    assert_eq!(read_chunk(&path, 0, 0).unwrap().unwrap(), keep);

    let repaired = payload(250, 3);
    write_chunk(&path, 1, 0, &repaired).unwrap();
    invalidate_region(&path);
    assert_eq!(read_chunk(&path, 1, 0).unwrap().unwrap(), repaired);
    assert_eq!(read_chunk(&path, 0, 0).unwrap().unwrap(), keep);

    // 模拟数据扇区内容损坏，覆盖写入后应恢复。
    let mut bytes = fs::read(&path).unwrap();
    let sector = ((bytes[4] as usize) << 16) | ((bytes[5] as usize) << 8) | (bytes[6] as usize);
    let off = sector * SECTOR;
    bytes[off + 8] ^= 0xFF;
    fs::write(&path, &bytes).unwrap();
    invalidate_region(&path);
    let fixed = payload(1200, 4);
    write_chunk(&path, 1, 0, &fixed).unwrap();
    invalidate_region(&path);
    assert_eq!(read_chunk(&path, 1, 0).unwrap().unwrap(), fixed);
    assert_eq!(read_chunk(&path, 0, 0).unwrap().unwrap(), keep);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn external_modification_invalidates_cache() {
    let _g = serial();
    let dir = test_dir("external");
    let path = region_path(&dir, 0, 0);
    let first = payload(300, 1);
    let second = payload(900, 2);
    write_chunk(&path, 0, 0, &first).unwrap();
    assert_eq!(read_chunk(&path, 0, 0).unwrap().unwrap(), first);
    // 绕过缓存直接写磁盘，模拟外部进程修改。
    write_chunk_legacy(&path, 0, 0, &second).unwrap();
    assert_eq!(read_chunk(&path, 0, 0).unwrap().unwrap(), second);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn concurrent_writes_to_shared_and_separate_regions() {
    let _g = serial();
    let dir = test_dir("concurrent");
    let threads: Vec<_> = (0..8i32)
        .map(|tid| {
            let dir = dir.clone();
            thread::spawn(move || {
                let path = region_path(&dir, (tid / 4) * 32, 0);
                let lx = tid % 4;
                let lz = tid / 4;
                for round in 0..40usize {
                    let data = payload(100 + round * 97, (tid * 7 + round as i32) as u8);
                    write_chunk(&path, lx, lz, &data).unwrap();
                    assert_eq!(read_chunk(&path, lx, lz).unwrap().unwrap(), data);
                }
            })
        })
        .collect();
    for handle in threads {
        handle.join().unwrap();
    }
    invalidate_all();
    for tid in 0..8i32 {
        let path = region_path(&dir, (tid / 4) * 32, 0);
        assert!(read_chunk(&path, tid % 4, tid / 4).unwrap().is_some());
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn oversized_chunk_rejected_and_incremental_write_bytes_are_small() {
    let _g = serial();
    let dir = test_dir("limits");
    let path = region_path(&dir, 0, 0);
    // 不可压缩随机数据 > 255 扇区。
    let mut state = 0x1234_5678u32;
    let huge: Vec<u8> = (0..1_100_000u32)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state >> 16) as u8
        })
        .collect();
    assert!(write_chunk(&path, 0, 0, &huge).is_err());
    assert!(!path.exists());

    let small = payload(300, 1);
    write_chunk(&path, 0, 0, &small).unwrap();
    let _ = reset_region_write_bytes();
    let small2 = payload(450, 2);
    write_chunk(&path, 0, 0, &small2).unwrap();
    let delta = region_write_bytes();
    assert!(delta >= SECTOR as u64, "expected sector write, got {delta}");
    assert!(delta < 2 * SECTOR as u64, "whole-file rewrite detected: {delta}");
    assert_eq!(read_chunk(&path, 0, 0).unwrap().unwrap(), small2);
    assert!(region_write_calls() >= 1);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn legacy_write_mode_rewrites_whole_file() {
    let _g = serial();
    let dir = test_dir("legacy");
    let path = region_path(&dir, 0, 0);
    let first = payload(200, 1);
    region::set_write_mode(RegionWriteMode::Legacy);
    write_chunk(&path, 0, 0, &first).unwrap();
    region::set_write_mode(RegionWriteMode::Cached);
    assert_eq!(read_chunk(&path, 0, 0).unwrap().unwrap(), first);

    let second = payload(220, 2);
    let _ = reset_region_write_bytes();
    region::set_write_mode(RegionWriteMode::Legacy);
    write_chunk(&path, 0, 0, &second).unwrap();
    region::set_write_mode(RegionWriteMode::Cached);
    assert_eq!(region_write_bytes(), 3 * SECTOR as u64);
    assert_eq!(read_chunk(&path, 0, 0).unwrap().unwrap(), second);
    let _ = fs::remove_dir_all(&dir);
}
