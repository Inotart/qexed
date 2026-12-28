//! 进程内 Anvil `.mca` 区域文件缓存与扇区级增量写入。
//!
//! 设计要点（与 `region.rs` 的公开 API 配合）：
//! - 全局缓存按规范化的区域文件路径持有 `Arc<Mutex<RegionFile>>`，缓存锁只用于查找/淘汰，
//!   实际文件 I/O 在每区域独立锁内完成，不阻塞其它区域。
//! - `RegionFile` 持有打开的文件句柄、完整的内存镜像与扇区分配状态；首次加载时从磁盘重建
//!   分配表，不依赖额外的持久化元数据。
//! - 写入单个区块只写「目标扇区（4KiB 对齐）」与头表中的 4 字节位置 + 4 字节时间戳，
//!   其余扇区完全不动；数据扇区先写、头表后写，降低崩溃时破损概率。
//! - 每次访问用 `metadata()` 的 (长度, 修改时间, 文件标识) 校验缓存有效性；外部修改或
//!   写入失败时丢弃缓存条目，下次调用从磁盘重新加载。
//! - 缓存有文件数与总字节上限，按 LRU 淘汰；淘汰只释放内存镜像，不重写文件。

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;

use crate::error::{WorldError, WorldResult};

pub(crate) const SECTOR: usize = 4096;
pub(crate) const HEADER: usize = SECTOR * 2;
const CHUNKS: usize = 1024;
const MAX_CACHED_REGIONS: usize = 64;
const MAX_CACHED_BYTES: u64 = 128 * 1024 * 1024;

static WRITE_BYTES: AtomicU64 = AtomicU64::new(0);
static WRITE_CALLS: AtomicU64 = AtomicU64::new(0);
static LRU_CLOCK: AtomicU64 = AtomicU64::new(0);

/// 本进程通过 `region` 写入区域文件的累计字节数（含 `set_len` 扩展与头表更新）。
pub(crate) fn region_write_bytes() -> u64 {
    WRITE_BYTES.load(Ordering::Relaxed)
}

pub(crate) fn reset_region_write_bytes() -> u64 {
    WRITE_BYTES.swap(0, Ordering::Relaxed)
}

pub(crate) fn record_write_bytes(bytes: u64) {
    WRITE_BYTES.fetch_add(bytes, Ordering::Relaxed);
    WRITE_CALLS.fetch_add(1, Ordering::Relaxed);
}

pub(crate) fn region_write_calls() -> u64 {
    WRITE_CALLS.load(Ordering::Relaxed)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileIdentity {
    len: u64,
    modified: Option<SystemTime>,
    #[cfg(unix)]
    dev_ino: (u64, u64),
    // Windows 稳定版没有稳定的文件索引 API（`windows_by_handle` 不稳定），
    // 因此仅依赖 len + modified() 做缓存失效校验：若外部进程在同一 mtime 粒度内
    // 等长覆写文件，可能无法自动检出，需显式调用 invalidate_region/invalidate_all。
}

fn identity(meta: &fs::Metadata) -> FileIdentity {
    FileIdentity {
        len: meta.len(),
        modified: meta.modified().ok(),
        #[cfg(unix)]
        dev_ino: {
            use std::os::unix::fs::MetadataExt;
            (meta.dev(), meta.ino())
        },
    }
}

fn index(lx: i32, lz: i32) -> usize {
    ((lz & 31) * 32 + (lx & 31)) as usize
}

/// 将 NBT 压缩为 4KiB 对齐的扇区镜像（含 4 字节长度头、压缩类型与零填充），
/// 并校验单区块 255 扇区上限；在触碰磁盘前调用，避免非法载荷创建空文件。
pub(crate) fn encode_sector_bytes(nbt: &[u8]) -> WorldResult<Vec<u8>> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(nbt)?;
    let compressed = encoder.finish()?;
    let total = compressed.len() + 1; // 压缩类型字节 + zlib 载荷
    let sectors_needed = (total + 4).div_ceil(SECTOR);
    if sectors_needed > 255 {
        return Err(WorldError::Data("chunk too large for region".into()));
    }
    let mut sector_bytes = vec![0u8; sectors_needed * SECTOR];
    sector_bytes[..4].copy_from_slice(&(total as u32).to_be_bytes());
    sector_bytes[4] = 2; // zlib
    sector_bytes[5..4 + total].copy_from_slice(&compressed);
    Ok(sector_bytes)
}

fn location(data: &[u8], i: usize) -> (usize, usize) {
    let off = i * 4;
    let sector = ((data[off] as usize) << 16)
        | ((data[off + 1] as usize) << 8)
        | (data[off + 2] as usize);
    let count = data[off + 3] as usize;
    (sector, count)
}

fn cache_key(path: &Path) -> PathBuf {
    if let Ok(canon) = fs::canonicalize(path) {
        return canon;
    }
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let base = fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
    base.join(path.file_name().unwrap_or_default())
}

struct CacheEntry {
    file: Arc<Mutex<RegionFile>>,
    last_used: u64,
    bytes: usize,
}

struct CacheState {
    entries: HashMap<PathBuf, CacheEntry>,
    total_bytes: u64,
}

impl CacheState {
    fn new() -> Self {
        Self {
            entries: HashMap::new(),
            total_bytes: 0,
        }
    }

    fn touch(&mut self, key: &Path) -> Option<Arc<Mutex<RegionFile>>> {
        let stamp = LRU_CLOCK.fetch_add(1, Ordering::Relaxed);
        let entry = self.entries.get_mut(key)?;
        entry.last_used = stamp;
        Some(entry.file.clone())
    }

    fn insert(&mut self, key: PathBuf, file: RegionFile) -> Arc<Mutex<RegionFile>> {
        let stamp = LRU_CLOCK.fetch_add(1, Ordering::Relaxed);
        let bytes = file.data.len();
        let arc = Arc::new(Mutex::new(file));
        self.total_bytes = self.total_bytes.saturating_add(bytes as u64);
        self.entries.insert(
            key,
            CacheEntry {
                file: arc.clone(),
                last_used: stamp,
                bytes,
            },
        );
        self.evict();
        arc
    }

    fn remove(&mut self, key: &Path) {
        if let Some(entry) = self.entries.remove(key) {
            self.total_bytes = self.total_bytes.saturating_sub(entry.bytes as u64);
        }
    }

    fn evict(&mut self) {
        while self.entries.len() > MAX_CACHED_REGIONS || self.total_bytes > MAX_CACHED_BYTES {
            let victim = self
                .entries
                .iter()
                .min_by_key(|(_, e)| e.last_used)
                .map(|(k, _)| k.clone());
            match victim {
                Some(key) => self.remove(&key),
                None => break,
            }
        }
    }
}

fn cache() -> &'static Mutex<CacheState> {
    static CACHE: OnceLock<Mutex<CacheState>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(CacheState::new()))
}

pub(crate) fn invalidate_region(path: &Path) {
    let key = cache_key(path);
    if let Ok(mut state) = cache().lock() {
        state.remove(&key);
    }
}

pub(crate) fn invalidate_all() {
    if let Ok(mut state) = cache().lock() {
        state.entries.clear();
        state.total_bytes = 0;
    }
}

fn build_allocated(data: &[u8]) -> Vec<bool> {
    let sectors = (data.len() / SECTOR).max(2);
    let mut allocated = vec![false; sectors];
    for s in allocated.iter_mut().take(2) {
        *s = true;
    }
    for i in 0..CHUNKS {
        let (sector, count) = location(data, i);
        if sector == 0 || count == 0 {
            continue;
        }
        let end = sector.saturating_add(count).min(allocated.len());
        for flag in allocated.iter_mut().take(end).skip(sector) {
            *flag = true;
        }
    }
    allocated
}

pub(crate) struct RegionFile {
    key: PathBuf,
    file: File,
    data: Vec<u8>,
    identity: FileIdentity,
    allocated: Vec<bool>,
}

impl RegionFile {
    fn open(path: &Path, key: PathBuf, create: bool) -> WorldResult<Self> {
        let mut file = match OpenOptions::new()
            .read(true)
            .write(true)
            .create(create)
            .open(path)
        {
            Ok(file) => file,
            Err(err) if !create && err.kind() == std::io::ErrorKind::PermissionDenied => {
                OpenOptions::new().read(true).open(path)?
            }
            Err(err) => return Err(err.into()),
        };
        let mut data = Vec::new();
        file.seek(SeekFrom::Start(0))?;
        file.read_to_end(&mut data)?;
        // 内存镜像至少包含 8KiB 头表；磁盘文件在首次写入时才扩展。
        data.resize(data.len().max(HEADER), 0);
        let allocated = build_allocated(&data);
        let identity = identity(&file.metadata()?);
        Ok(Self {
            key,
            file,
            data,
            identity,
            allocated,
        })
    }

    fn sync_identity(&mut self) -> WorldResult<()> {
        let current = identity(&self.file.metadata()?);
        if current != self.identity {
            self.file.seek(SeekFrom::Start(0))?;
            self.data.clear();
            self.file.read_to_end(&mut self.data)?;
            self.data.resize(self.data.len().max(HEADER), 0);
            self.allocated = build_allocated(&self.data);
            self.identity = identity(&self.file.metadata()?);
        }
        Ok(())
    }

    fn find_free_contiguous(&self, needed: usize, keep: (usize, usize)) -> Option<usize> {
        let len = self.allocated.len();
        let mut start = 2;
        while start + needed <= len {
            if self.allocated[start..start + needed].iter().all(|&b| !b)
                && (keep.1 <= start || keep.0 >= start + needed)
            {
                return Some(start);
            }
            start += 1;
        }
        None
    }

    pub(crate) fn read_chunk(&mut self, local_x: i32, local_z: i32) -> WorldResult<Option<Vec<u8>>> {
        self.sync_identity()?;
        let i = index(local_x, local_z);
        if i * 4 + 4 > self.data.len() {
            return Ok(None);
        }
        let (offset, _) = location(&self.data, i);
        if offset == 0 {
            return Ok(None);
        }
        let start = offset * SECTOR;
        if start + 5 > self.data.len() {
            return Err(WorldError::Data("region chunk header out of bounds".into()));
        }
        let length = u32::from_be_bytes([
            self.data[start],
            self.data[start + 1],
            self.data[start + 2],
            self.data[start + 3],
        ]) as usize;
        let comp = self.data[start + 4] & 0x7F;
        if length == 0 {
            return Ok(None);
        }
        let end = start + 4 + length.min(self.data.len() - start - 4);
        let payload = &self.data[start + 5..end];
        match comp {
            1 => Ok(Some(payload.to_vec())),
            2 => {
                let mut out = Vec::new();
                ZlibDecoder::new(payload).read_to_end(&mut out)?;
                Ok(Some(out))
            }
            3 => {
                let mut out = Vec::new();
                flate2::read::GzDecoder::new(payload).read_to_end(&mut out)?;
                Ok(Some(out))
            }
            other => Err(WorldError::Data(format!(
                "unsupported region compression {other}"
            ))),
        }
    }

    pub(crate) fn write_chunk(&mut self, i: usize, sector_bytes: &[u8]) -> WorldResult<()> {
        self.sync_identity()?;
        let sectors_needed = sector_bytes.len() / SECTOR;
        if sectors_needed == 0 || sectors_needed > 255 {
            return Err(WorldError::Data("chunk too large for region".into()));
        }
        let (old_sector, old_count) = location(&self.data, i);
        let old_valid = old_sector >= 2
            && old_count > 0
            && old_sector.saturating_add(old_count) <= self.allocated.len();
        let overwrite = old_valid && old_count >= sectors_needed;
        let (sector, keep) = if overwrite {
            (old_sector, (0, 0))
        } else {
            let keep = if old_valid {
                (old_sector, old_sector.saturating_add(old_count))
            } else {
                (0, 0)
            };
            match self.find_free_contiguous(sectors_needed, keep) {
                Some(s) => (s, keep),
                None => {
                    let s = self.allocated.len();
                    if s >= (1 << 24) {
                        return Err(WorldError::Data("region file sector limit reached".into()));
                    }
                    (s, keep)
                }
            }
        };
        let start = sector * SECTOR;
        let sector_span = sector_bytes.len();
        let new_len = (start + sector_span).max(self.data.len());
        let file_len = self.identity.len as usize;

        let off = i * 4;
        let mut loc = [0u8; 4];
        loc[0] = ((sector >> 16) & 0xFF) as u8;
        loc[1] = ((sector >> 8) & 0xFF) as u8;
        loc[2] = (sector & 0xFF) as u8;
        loc[3] = sectors_needed as u8;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as u32;
        let stamp = now.to_be_bytes();

        let mut written = 0_u64;
        let io_result = (|| -> WorldResult<()> {
            if new_len > file_len {
                self.file.set_len(new_len as u64)?;
                written += (new_len as u64).saturating_sub(file_len as u64);
            }
            // 先写数据扇区，再提交头表，保证崩溃时旧头表仍指向完整的旧数据。
            self.file.seek(SeekFrom::Start(start as u64))?;
            self.file.write_all(sector_bytes)?;
            written += sector_bytes.len() as u64;
            self.file.seek(SeekFrom::Start(off as u64))?;
            self.file.write_all(&loc)?;
            written += 4;
            self.file.seek(SeekFrom::Start((SECTOR + off) as u64))?;
            self.file.write_all(&stamp)?;
            written += 4;
            self.file.flush()?;
            Ok(())
        })();
        if let Err(err) = io_result {
            invalidate_region(&self.key);
            return Err(err);
        }

        if self.data.len() < new_len {
            self.data.resize(new_len, 0);
        }
        self.data[start..start + sector_span].copy_from_slice(sector_bytes);
        self.data[off..off + 4].copy_from_slice(&loc);
        self.data[SECTOR + off..SECTOR + off + 4].copy_from_slice(&stamp);
        if self.allocated.len() < new_len / SECTOR {
            self.allocated.resize(new_len / SECTOR, false);
        }
        for flag in self
            .allocated
            .iter_mut()
            .skip(sector)
            .take(sectors_needed)
        {
            *flag = true;
        }
        if !overwrite && old_valid && keep != (0, 0) {
            for flag in self
                .allocated
                .iter_mut()
                .enumerate()
                .take(keep.1)
                .skip(keep.0)
                .map(|(_, flag)| flag)
            {
                *flag = false;
            }
        }
        self.identity = identity(&self.file.metadata()?);
        WRITE_BYTES.fetch_add(written, Ordering::Relaxed);
        WRITE_CALLS.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }
}

/// 读取（或创建并缓存）区域文件句柄；`create=false` 且文件不存在时返回 `None`。
/// 缓存锁在整个冷加载期间持有，保证同一路径不会并发打开出两个独立句柄。
pub(crate) fn get_region(path: &Path, create: bool) -> WorldResult<Option<Arc<Mutex<RegionFile>>>> {
    if !create && !path.is_file() {
        return Ok(None);
    }
    let key = cache_key(path);
    let mut state = cache()
        .lock()
        .map_err(|_| WorldError::Data("region cache lock poisoned".into()))?;
    if let Some(file) = state.touch(&key) {
        return Ok(Some(file));
    }
    let file = RegionFile::open(path, key.clone(), create)?;
    Ok(Some(state.insert(key, file)))
}
