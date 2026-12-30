//! 高速实体（末影珍珠/箭/TNT/鞘翅玩家）的瞬态稀疏碰撞切片缓存。
//! 只保存目标高度段与原始 NBT 字节，TTL 数秒，避免为瞬态路过区块构造 393KB 完整区块与 779 客户端帧。

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::registry::Registry;
use crate::nbt_chunk::SparseSection;

pub(super) const SPARSE_TTL: Duration = Duration::from_secs(5);
pub(super) const SPARSE_MAX_CHUNKS: usize = 2048;

struct SparseChunk {
    nbt: Vec<u8>,
    sections: HashMap<i32, Arc<SparseSection>>,
    created: Instant,
}

#[derive(Default)]
pub(super) struct SparseChunkCache {
    entries: Mutex<HashMap<(String, i32, i32), SparseChunk>>,
}

impl SparseChunkCache {
    pub(super) fn section(
        &self,
        dimension: &str,
        cx: i32,
        cz: i32,
        section_y: i32,
        nbt_loader: impl FnOnce() -> Option<Vec<u8>>,
        registry: &'static Registry,
    ) -> Option<Arc<SparseSection>> {
        let now = Instant::now();
        let key = (dimension.to_string(), cx, cz);
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        // 惰性淘汰过期条目，控制瞬态缓存内存上限。
        if guard.len() >= SPARSE_MAX_CHUNKS {
            guard.retain(|_, entry| now.duration_since(entry.created) < SPARSE_TTL);
        }
        let chunk = match guard.get_mut(&key) {
            Some(entry) if now.duration_since(entry.created) < SPARSE_TTL => entry,
            _ => {
                let nbt = nbt_loader()?;
                guard.insert(key.clone(), SparseChunk {
                    nbt,
                    sections: HashMap::new(),
                    created: now,
                });
                guard.get_mut(&key)?
            }
        };
        if let Some(section) = chunk.sections.get(&section_y) {
            return Some(section.clone());
        }
        let section = Arc::new(SparseSection::from_slice(&chunk.nbt, section_y, registry).ok()?);
        chunk.sections.insert(section_y, section.clone());
        Some(section)
    }

    pub(super) fn len(&self) -> usize {
        self.entries.lock().unwrap_or_else(|e| e.into_inner()).len()
    }
}
