//! Folia 式区域划分与区域所有权锁。
//!
//! 世界按 `(dimension, rx, rz)` 划分为固定大小的区域（默认 8×8 区块 = 128×128 方块），
//! 每个区域拥有独立所有权；不同区域的区块读/写、方块实体推进与 tick 可并发执行，
//! 只在跨区域访问时按区域坐标稳定顺序获取锁，避免死锁。

use std::collections::{HashSet, VecDeque};
use std::sync::{Mutex, MutexGuard};

/// 一个区域包含的区块数（每轴）；8 区块 = 128 方块。
pub const REGION_CHUNKS: i32 = 8;
/// 默认区块缓存分片数（与区域哈希配合，降低跨区域锁争用）。
pub const CHUNK_SHARDS: usize = 64;
/// 区域所有权 striped 锁数量（2 的幂，减少锁表内存与分配）。
pub const REGION_LOCK_STRIPES: usize = 256;

/// 区块所在区域坐标。
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RegionCoord {
    pub dimension: String,
    pub rx: i32,
    pub rz: i32,
}

impl RegionCoord {
    pub fn of(dimension: &str, cx: i32, cz: i32) -> Self {
        Self {
            dimension: dimension.to_string(),
            rx: cx.div_euclid(REGION_CHUNKS),
            rz: cz.div_euclid(REGION_CHUNKS),
        }
    }
}

/// 稳定 FNV-1a 64 位混合，用于把 `(dimension, x, z)` 映射到固定分片/锁条。
pub fn hash_coord(dimension: &str, x: i32, z: i32) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for byte in dimension.bytes() {
        h ^= u64::from(byte);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h ^= x as i64 as u64;
    h = h.wrapping_mul(0x0100_0000_01b3);
    h ^= z as i64 as u64;
    h.wrapping_mul(0x0100_0000_01b3)
}

pub fn chunk_shard_index(dimension: &str, cx: i32, cz: i32, shards: usize) -> usize {
    (hash_coord(dimension, cx, cz) as usize) % shards
}

/// 区域所有权锁表：按区域坐标映射到 striped 锁；同一区域互斥，不同区域可并发。
#[derive(Debug)]
pub struct RegionLocks {
    stripes: Vec<Mutex<()>>,
}

impl Default for RegionLocks {
    fn default() -> Self {
        Self::new(REGION_LOCK_STRIPES)
    }
}

impl RegionLocks {
    pub fn new(stripes: usize) -> Self {
        Self {
            stripes: (0..stripes.max(1)).map(|_| Mutex::new(())).collect(),
        }
    }

    pub fn stripe_of(&self, coord: &RegionCoord) -> usize {
        (hash_coord(&coord.dimension, coord.rx, coord.rz) as usize) % self.stripes.len()
    }

    /// 按锁条升序获取多个区域的所有权后执行 `f`，避免多区域操作互相等待死锁。
    pub fn with_regions<R>(&self, coords: &[RegionCoord], f: impl FnOnce() -> R) -> R {
        let mut indices: Vec<usize> = coords.iter().map(|c| self.stripe_of(c)).collect();
        indices.sort_unstable();
        indices.dedup();
        let mut guards: Vec<MutexGuard<'_, ()>> = Vec::with_capacity(indices.len());
        for index in indices {
            guards.push(
                self.stripes[index]
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()),
            );
        }
        let result = f();
        drop(guards);
        result
    }

    /// 尝试对指定区域执行 `f`；若任一区域锁已被占用则返回 `None`（不阻塞）。
    pub fn try_with_regions<R>(&self, coords: &[RegionCoord], f: impl FnOnce() -> R) -> Option<R> {
        let mut indices: Vec<usize> = coords.iter().map(|c| self.stripe_of(c)).collect();
        indices.sort_unstable();
        indices.dedup();
        let mut guards: Vec<MutexGuard<'_, ()>> = Vec::with_capacity(indices.len());
        for index in indices {
            guards.push(self.stripes[index].try_lock().ok()?);
        }
        Some(f())
    }
}

/// Folia 式区域任务调度器：有界工作线程池按区域并行执行独立任务，
/// 并按区域坐标顺序汇总结果以保证确定性输出。
#[derive(Debug)]
pub struct RegionScheduler {
    threads: usize,
}

impl Default for RegionScheduler {
    fn default() -> Self {
        let cpus = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(2);
        Self::new(cpus.clamp(1, 8))
    }
}

impl RegionScheduler {
    pub fn new(threads: usize) -> Self {
        Self {
            threads: threads.clamp(1, 16),
        }
    }

    pub fn threads(&self) -> usize {
        self.threads
    }

    /// 按区域并行执行 `work`，返回按 `RegionCoord` 排序的结果（确定性）。
    pub fn run_regions<T, F>(&self, tasks: Vec<(RegionCoord, F)>) -> Vec<(RegionCoord, T)>
    where
        T: Send + 'static,
        F: FnOnce() -> T + Send + 'static,
    {
        if tasks.is_empty() {
            return Vec::new();
        }
        if self.threads <= 1 || tasks.len() == 1 {
            let mut out: Vec<(RegionCoord, T)> = tasks
                .into_iter()
                .map(|(coord, work)| (coord, work()))
                .collect();
            out.sort_by(|a, b| a.0.cmp(&b.0));
            return out;
        }
        let workers = self.threads.min(tasks.len());
        let queue = std::sync::Arc::new(Mutex::new(VecDeque::from(tasks)));
        let mut handles = Vec::with_capacity(workers);
        for _ in 0..workers {
            let queue = queue.clone();
            handles.push(std::thread::spawn(move || {
                let mut local = Vec::new();
                loop {
                    let task = {
                        let mut guard = queue.lock().unwrap_or_else(|e| e.into_inner());
                        guard.pop_front()
                    };
                    let Some((coord, work)) = task else {
                        break;
                    };
                    local.push((coord, work()));
                }
                local
            }));
        }
        let mut out = Vec::new();
        for handle in handles {
            if let Ok(mut results) = handle.join() {
                out.append(&mut results);
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }
}

/// 收集区块坐标所属的全部唯一区域（供并行 tick 调度）。
pub fn unique_regions<'a>(
    coords: impl IntoIterator<Item = (&'a str, i32, i32)>,
) -> Vec<RegionCoord> {
    let mut set: HashSet<RegionCoord> = HashSet::new();
    for (dim, cx, cz) in coords {
        set.insert(RegionCoord::of(dim, cx, cz));
    }
    let mut out: Vec<RegionCoord> = set.into_iter().collect();
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_coords_and_shards_are_deterministic() {
        assert_eq!(RegionCoord::of("minecraft:overworld", 0, 0), RegionCoord {
            dimension: "minecraft:overworld".to_string(),
            rx: 0,
            rz: 0,
        });
        assert_eq!(RegionCoord::of("minecraft:overworld", 7, -1), RegionCoord {
            dimension: "minecraft:overworld".to_string(),
            rx: 0,
            rz: -1,
        });
        assert_eq!(RegionCoord::of("minecraft:overworld", 8, -9), RegionCoord {
            dimension: "minecraft:overworld".to_string(),
            rx: 1,
            rz: -2,
        });
        assert_ne!(
            RegionCoord::of("minecraft:overworld", 0, 0),
            RegionCoord::of("minecraft:the_nether", 0, 0)
        );
        assert_eq!(
            chunk_shard_index("minecraft:overworld", 3, -4, CHUNK_SHARDS),
            chunk_shard_index("minecraft:overworld", 3, -4, CHUNK_SHARDS)
        );
        // 连续区块分布在多个分片上，而非全部落到同一把锁。
        let distinct: HashSet<usize> = (0..32)
            .map(|x| chunk_shard_index("minecraft:overworld", x, 0, CHUNK_SHARDS))
            .collect();
        assert!(distinct.len() >= 8, "distinct shards={}", distinct.len());
    }

    #[test]
    fn region_locks_serialize_same_region_and_allow_distinct_regions() {
        let locks = RegionLocks::default();
        let a = RegionCoord::of("minecraft:overworld", 0, 0);
        let b = RegionCoord::of("minecraft:overworld", 100, 100);
        let count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        std::thread::scope(|scope| {
            for _ in 0..8 {
                let locks = &locks;
                let a = a.clone();
                let b = b.clone();
                let count = count.clone();
                scope.spawn(move || {
                    locks.with_regions(&[a, b], || {
                        count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    });
                });
            }
        });
        assert_eq!(count.load(std::sync::atomic::Ordering::Relaxed), 8);
        assert!(locks.try_with_regions(&[RegionCoord::of("minecraft:overworld", 16, 16)], || 42) == Some(42));
    }

    #[test]
    fn region_scheduler_runs_in_parallel_with_deterministic_order() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let scheduler = RegionScheduler::new(4);
        assert_eq!(scheduler.threads(), 4);
        let active = std::sync::Arc::new(AtomicUsize::new(0));
        let peak = std::sync::Arc::new(AtomicUsize::new(0));
        let mut tasks = Vec::new();
        for rx in 0..8 {
            let active = active.clone();
            let peak = peak.clone();
            tasks.push((
                RegionCoord::of("minecraft:overworld", rx * 8, 0),
                move || {
                    let now = active.fetch_add(1, Ordering::SeqCst) + 1;
                    peak.fetch_max(now, Ordering::SeqCst);
                    std::thread::sleep(std::time::Duration::from_millis(15));
                    active.fetch_sub(1, Ordering::SeqCst);
                    now
                },
            ));
        }
        let results = scheduler.run_regions(tasks);
        assert_eq!(results.len(), 8);
        assert!(results.windows(2).all(|w| w[0].0 <= w[1].0));
        assert!(peak.load(Ordering::SeqCst) >= 2, "tasks should overlap");
    }

    #[test]
    fn unique_regions_deduplicates_within_same_region() {
        let regions = unique_regions([
            ("minecraft:overworld", 0, 0),
            ("minecraft:overworld", 3, 7),
            ("minecraft:the_nether", 0, 0),
        ]);
        assert_eq!(regions.len(), 2);
        assert_eq!(regions[0].dimension, "minecraft:overworld");
        assert_eq!(regions[1].dimension, "minecraft:the_nether");
    }
}
