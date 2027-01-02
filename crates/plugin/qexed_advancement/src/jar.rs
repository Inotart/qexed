//! 最小 ZIP 读取器：无需新增 zip 依赖，从官方 `joined-26.4.1.jar` 读取成就 JSON。
//!
//! 支持 ZIP Stored(0) 与 Deflate(8)，由 `build.rs` 与 `--check` 等价性测试共用同一实现。

use std::collections::BTreeMap;
use std::fmt;
use std::io::Read;
use std::path::Path;

use flate2::read::DeflateDecoder;

/// 单个 ZIP 条目上限（防止畸形中央目录导致大内存分配）。
pub const MAX_ENTRY_SIZE: u32 = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JarError {
    NotFound(String),
    InvalidZip(String),
    UnsupportedCompression(u16),
    TooLarge(u32),
}

impl fmt::Display for JarError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound(name) => write!(f, "zip entry not found: {name}"),
            Self::InvalidZip(reason) => write!(f, "invalid zip: {reason}"),
            Self::UnsupportedCompression(method) => write!(f, "unsupported zip compression method: {method}"),
            Self::TooLarge(size) => write!(f, "zip entry too large: {size}"),
        }
    }
}

impl std::error::Error for JarError {}

#[derive(Debug, Clone, Copy)]
struct Entry {
    method: u16,
    compressed_size: u32,
    uncompressed_size: u32,
    local_offset: u32,
}

/// 只读官方 jar 视图。
#[derive(Debug)]
pub struct Jar {
    bytes: Vec<u8>,
    entries: BTreeMap<String, Entry>,
}

fn u16_at(data: &[u8], pos: usize) -> Option<u16> {
    let slice = data.get(pos..pos + 2)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn u32_at(data: &[u8], pos: usize) -> Option<u32> {
    let slice = data.get(pos..pos + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

impl Jar {
    /// 打开并索引 ZIP 中央目录。
    pub fn open(path: &Path) -> Result<Self, JarError> {
        let bytes = std::fs::read(path)
            .map_err(|err| JarError::InvalidZip(format!("{}: {err}", path.display())))?;
        Self::from_bytes(bytes)
    }

    /// 从内存字节索引 ZIP 中央目录。
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, JarError> {
        let eocd = (bytes.len().saturating_sub(22 + u16::MAX as usize)..bytes.len())
            .rev()
            .find(|&pos| {
                pos + 22 <= bytes.len()
                    && u32_at(&bytes, pos) == Some(0x0605_4b50)
            })
            .ok_or_else(|| JarError::InvalidZip("end of central directory not found".into()))?;
        let total = u16_at(&bytes, eocd + 10).unwrap_or(0) as usize;
        let cd_size = u32_at(&bytes, eocd + 12).unwrap_or(0) as usize;
        let cd_offset = u32_at(&bytes, eocd + 16).unwrap_or(0) as usize;
        let cd_end = cd_offset
            .checked_add(cd_size)
            .ok_or_else(|| JarError::InvalidZip("central directory overflow".into()))?;
        if cd_end > bytes.len() {
            return Err(JarError::InvalidZip("central directory out of bounds".into()));
        }

        let mut entries = BTreeMap::new();
        let mut pos = cd_offset;
        for _ in 0..total {
            if pos + 46 > cd_end || u32_at(&bytes, pos) != Some(0x0201_4b50) {
                return Err(JarError::InvalidZip("bad central directory entry".into()));
            }
            let method = u16_at(&bytes, pos + 10).unwrap_or(0);
            let compressed_size = u32_at(&bytes, pos + 20).unwrap_or(0);
            let uncompressed_size = u32_at(&bytes, pos + 24).unwrap_or(0);
            let name_len = u16_at(&bytes, pos + 28).unwrap_or(0) as usize;
            let extra_len = u16_at(&bytes, pos + 30).unwrap_or(0) as usize;
            let comment_len = u16_at(&bytes, pos + 32).unwrap_or(0) as usize;
            let local_offset = u32_at(&bytes, pos + 42).unwrap_or(0);
            let name_start = pos + 46;
            let name_end = name_start
                .checked_add(name_len)
                .ok_or_else(|| JarError::InvalidZip("name overflow".into()))?;
            if name_end > cd_end {
                return Err(JarError::InvalidZip("name out of bounds".into()));
            }
            let name = std::str::from_utf8(&bytes[name_start..name_end])
                .map_err(|_| JarError::InvalidZip("non-UTF8 entry name".into()))?
                .to_string();
            entries.insert(
                name,
                Entry { method, compressed_size, uncompressed_size, local_offset },
            );
            pos = name_end
                .checked_add(extra_len)
                .and_then(|p| p.checked_add(comment_len))
                .ok_or_else(|| JarError::InvalidZip("entry advance overflow".into()))?;
        }
        Ok(Self { bytes, entries })
    }

    /// 按条目名解压字节。
    pub fn read(&self, name: &str) -> Result<Vec<u8>, JarError> {
        let entry = self.entries.get(name).ok_or_else(|| JarError::NotFound(name.to_string()))?;
        let offset = entry.local_offset as usize;
        if offset + 30 > self.bytes.len() || u32_at(&self.bytes, offset) != Some(0x0403_4b50) {
            return Err(JarError::InvalidZip(format!("bad local header for {name}")));
        }
        let name_len = u16_at(&self.bytes, offset + 26).unwrap_or(0) as usize;
        let extra_len = u16_at(&self.bytes, offset + 28).unwrap_or(0) as usize;
        let data_start = offset
            .checked_add(30)
            .and_then(|p| p.checked_add(name_len))
            .and_then(|p| p.checked_add(extra_len))
            .ok_or_else(|| JarError::InvalidZip("local header overflow".into()))?;
        let data_end = data_start
            .checked_add(entry.compressed_size as usize)
            .ok_or_else(|| JarError::InvalidZip("compressed data overflow".into()))?;
        if data_end > self.bytes.len() {
            return Err(JarError::InvalidZip(format!("compressed data out of bounds for {name}")));
        }
        if entry.uncompressed_size > MAX_ENTRY_SIZE {
            return Err(JarError::TooLarge(entry.uncompressed_size));
        }
        let compressed = &self.bytes[data_start..data_end];
        let mut out = Vec::with_capacity(entry.uncompressed_size as usize);
        match entry.method {
            0 => out.extend_from_slice(compressed),
            8 => {
                let decoder = DeflateDecoder::new(compressed);
                decoder
                    .take(MAX_ENTRY_SIZE as u64 + 1)
                    .read_to_end(&mut out)
                    .map_err(|err| JarError::InvalidZip(format!("deflate {name}: {err}")))?;
                if out.len() > MAX_ENTRY_SIZE as usize {
                    return Err(JarError::TooLarge(out.len() as u32));
                }
            }
            other => return Err(JarError::UnsupportedCompression(other)),
        }
        if out.len() != entry.uncompressed_size as usize {
            return Err(JarError::InvalidZip(format!("size mismatch for {name}")));
        }
        Ok(out)
    }

    /// 返回 `data/minecraft/advancement/*.json` 的 `(资源 ID, 原始字节)`，按 ID 排序。
    pub fn advancement_files(&self) -> Result<Vec<(String, Vec<u8>)>, JarError> {
        const PREFIX: &str = "data/minecraft/advancement/";
        let mut names: Vec<String> = self
            .entries
            .keys()
            .filter(|name| name.starts_with(PREFIX) && name.ends_with(".json"))
            .cloned()
            .collect();
        names.sort();
        let mut result = Vec::with_capacity(names.len());
        for name in names {
            let id = format!("minecraft:{}", &name[PREFIX.len()..name.len() - ".json".len()]);
            let bytes = self.read(&name)?;
            result.push((id, bytes));
        }
        Ok(result)
    }

    /// 条目总数（诊断用）。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
