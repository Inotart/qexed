//! 默认区块读取插件契约与 Anvil `.mca` 实现（`qexed.chunk.reader`）。
//!
//! # 交付范围
//!
//! 本 crate 交付 **单主接口 `qexed.chunk_reader` 的公开 trait、默认实现与静态插件清单**，
//! 使区块读取/存档读取能力可被第三方插件顶替（通过 `QEXED_PRIMARY_QEXED_CHUNK_READER`
//! 或交互选择）。**本次不接入 `PlayWorld::load_chunk_in`**；接线由主会话在并行 actor
//! 收尾后统一完成，本 crate 不伪造已接入。
//!
//! 对话/交互提示不写 stdout/stderr：终端输出通道由宿主注入。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use qexed_kernel::{KernelError, Plugin, PluginContext, PluginManifest};
use qexed_play_env::dimension::{normalize, region_dir};
use thiserror::Error;

/// 插件 ID（与 `plugin.toml` 一致）。
pub const PLUGIN_ID: &str = "qexed.chunk.reader";
/// 声明提供的单主接口 ID。
pub const INTERFACE: &str = "qexed.chunk_reader";
/// 内嵌清单文本。
pub const MANIFEST_TOML: &str = include_str!("../plugin.toml");

/// 区块读取错误。
#[derive(Debug, Error)]
pub enum ChunkReaderError {
    /// 维度名非法（空、含路径穿越或未规范化）。
    #[error("invalid dimension `{0}`")]
    InvalidDimension(String),
    /// 存档根目录非法（空、含 NUL 字节或 `..`）。
    #[error("invalid save root `{0}`")]
    InvalidSaveRoot(String),
    /// 目标区域文件越出存档目录。
    #[error("region path escapes save root: {0}")]
    PathEscape(String),
    /// Anvil `.mca` 读取失败。
    #[error("anvil region read failed: {0}")]
    Region(String),
}

/// 按维度与区块坐标读取已持久化区块 NBT 字节的契约。
///
/// 第三方提供 `qexed.chunk_reader` 接口时实现该 trait，并通过内核服务注册表
/// 以 `Arc<dyn ChunkReader>` 提供服务即可顶替默认实现。
pub trait ChunkReader: Send + Sync + 'static {
    /// 读取解压后的区块 NBT 字节；`Ok(None)` 表示该坐标尚未存档。
    fn read_chunk(
        &self,
        dimension: &str,
        cx: i32,
        cz: i32,
    ) -> Result<Option<Vec<u8>>, ChunkReaderError>;

    /// 该坐标是否已有持久化区块。
    fn exists(&self, dimension: &str, cx: i32, cz: i32) -> Result<bool, ChunkReaderError> {
        Ok(self.read_chunk(dimension, cx, cz)?.is_some())
    }

    /// 该区块所属 Anvil `.mca` 区域文件路径（不要求文件已存在）。
    fn region_path(&self, dimension: &str, cx: i32, cz: i32) -> Result<PathBuf, ChunkReaderError>;
}

/// 默认 Anvil `.mca` 区块读取器：复用 `qexed_play_env::dimension` 的存档布局与
/// `qexed_world::region::read_chunk` / `region_path`，只读引用，不修改这两处实现。
#[derive(Debug, Clone)]
pub struct AnvilChunkReader {
    save_root: PathBuf,
}

impl AnvilChunkReader {
    /// 以存档根目录（如 `<server>/world`）构造读取器。
    pub fn new(save_root: impl Into<PathBuf>) -> Result<Self, ChunkReaderError> {
        let save_root = save_root.into();
        let raw = save_root.to_string_lossy();
        if raw.trim().is_empty() || raw.contains('\0') {
            return Err(ChunkReaderError::InvalidSaveRoot(raw.into_owned()));
        }
        if save_root
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err(ChunkReaderError::InvalidSaveRoot(raw.into_owned()));
        }
        Ok(Self { save_root })
    }

    /// 存档根目录。
    #[must_use]
    pub fn save_root(&self) -> &Path {
        &self.save_root
    }

    /// 校验维度名并返回规范化维度 ID；拒绝空、空白、NUL、`..` 与反斜杠。
    fn canonical_dimension(dimension: &str) -> Result<String, ChunkReaderError> {
        if dimension.trim().is_empty()
            || dimension.contains('\0')
            || dimension.contains("..")
            || dimension.contains('\\')
            || dimension.chars().any(char::is_whitespace)
        {
            return Err(ChunkReaderError::InvalidDimension(dimension.to_string()));
        }
        normalize(dimension)
            .ok_or_else(|| ChunkReaderError::InvalidDimension(dimension.to_string()))
    }

    /// 计算并校验区域文件路径，确保位于存档根目录内。
    fn checked_region_path(
        &self,
        dimension: &str,
        cx: i32,
        cz: i32,
    ) -> Result<PathBuf, ChunkReaderError> {
        let canonical = Self::canonical_dimension(dimension)?;
        let dir = region_dir(&self.save_root, &canonical);
        let path = qexed_world::region::region_path(&dir, cx, cz);
        if !path.starts_with(&self.save_root) {
            return Err(ChunkReaderError::PathEscape(path.display().to_string()));
        }
        Ok(path)
    }
}

impl ChunkReader for AnvilChunkReader {
    fn read_chunk(
        &self,
        dimension: &str,
        cx: i32,
        cz: i32,
    ) -> Result<Option<Vec<u8>>, ChunkReaderError> {
        let path = self.checked_region_path(dimension, cx, cz)?;
        qexed_world::region::read_chunk(&path, cx & 31, cz & 31)
            .map_err(|err| ChunkReaderError::Region(err.to_string()))
    }

    fn region_path(&self, dimension: &str, cx: i32, cz: i32) -> Result<PathBuf, ChunkReaderError> {
        self.checked_region_path(dimension, cx, cz)
    }
}

/// 默认静态区块读取插件：在 `on_register` 中以 `Arc<dyn ChunkReader>` 提供服务。
///
/// `save_root` 优先取 `QEXED_SAVE_DIR`，否则为 `<server_root>/world`；
/// 也可以 [`ChunkReaderPlugin::with_reader`] 注入自定义读取器。
pub struct ChunkReaderPlugin {
    reader: Option<Arc<dyn ChunkReader>>,
}

impl ChunkReaderPlugin {
    /// 默认构造（注册时按 `QEXED_SAVE_DIR` / `<root>/world` 解析读取器）。
    #[must_use]
    pub fn new() -> Self {
        Self { reader: None }
    }

    /// 注入自定义读取器。
    #[must_use]
    pub fn with_reader(reader: Arc<dyn ChunkReader>) -> Self {
        Self {
            reader: Some(reader),
        }
    }

    fn resolve_reader(&mut self, ctx: &PluginContext) -> Result<Arc<dyn ChunkReader>, KernelError> {
        if let Some(reader) = &self.reader {
            return Ok(Arc::clone(reader));
        }
        let root = std::env::var_os("QEXED_SAVE_DIR")
            .map(PathBuf::from)
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or_else(|| ctx.paths().root().join("world"));
        let reader =
            AnvilChunkReader::new(root).map_err(|err| KernelError::Plugin(err.to_string()))?;
        let reader: Arc<dyn ChunkReader> = Arc::new(reader);
        self.reader = Some(Arc::clone(&reader));
        Ok(reader)
    }
}

impl Default for ChunkReaderPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl Plugin for ChunkReaderPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let reader = self.resolve_reader(ctx)?;
        ctx.provide::<dyn ChunkReader>(reader)
    }
}

/// 解析内嵌 `plugin.toml` 清单（校验 `provides = ["qexed.chunk_reader"]`）。
pub fn manifest() -> Result<PluginManifest, KernelError> {
    PluginManifest::parse_toml(MANIFEST_TOML)
}
