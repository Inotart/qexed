//! 多世界契约：世界/维度描述、区块操作模式与插件自定义世界源。
//!
//! - [`WorldDescriptor`]：维度标识、世界预设、高度范围、海平面、是否自定义与区块操作模式；
//! - [`WorldChunkMode`]：区分「全区块操作同步」（调用返回即数据就绪）与异步/后台调度；
//! - [`WorldSource`]：插件自定义世界实现的同步区块操作契约（生成、读取、保存、卸载）。
//!
//! 默认原版/进程区块引擎只需实现 [`crate::ChunkSource`]；声明多维度时覆盖
//! `ChunkSource::generate_chunk_in` / `generate_chunks_in` / `worlds`；需要提供自定义
//! 世界的插件实现 [`WorldSource`] 并通过 `CoreSdk::register_world` 注册。

/// 世界的区块操作模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorldChunkMode {
    /// 所有区块操作同步完成：生成/读取/保存/卸载在调用返回前完成，无后台队列。
    Synchronous,
    /// 区块操作由引擎自行调度（可异步或后台队列）。
    Asynchronous,
}

/// 世界/维度描述（插件与内核层多世界元数据）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldDescriptor {
    /// 维度/世界标识（如 `minecraft:overworld`、`acme:arena`）。
    pub dimension: String,
    /// 世界预设标识（原版 `minecraft:normal`；自定义世界可自定）。
    pub preset: String,
    /// 最低建筑高度。
    pub min_y: i32,
    /// 建筑高度（方块数）。
    pub height: i32,
    /// 海平面。
    pub sea_level: i32,
    /// 是否插件自定义世界（非当前区块引擎内置维度）。
    pub custom: bool,
    /// 区块操作模式。
    pub chunk_mode: WorldChunkMode,
}

impl WorldDescriptor {
    /// 原版/内置维度描述：非自定义、默认 -64..320、海平面 63、同步生成契约。
    #[must_use]
    pub fn vanilla(
        dimension: impl Into<String>,
        preset: impl Into<String>,
        min_y: i32,
        height: i32,
        sea_level: i32,
    ) -> Self {
        Self {
            dimension: dimension.into(),
            preset: preset.into(),
            min_y,
            height,
            sea_level,
            custom: false,
            chunk_mode: WorldChunkMode::Synchronous,
        }
    }

    /// 插件自定义世界描述：`custom = true`，默认 -64..320、海平面 63、
    /// `WorldChunkMode::Synchronous`（与 [`WorldSource`] 的同步契约一致）。
    #[must_use]
    pub fn custom(dimension: impl Into<String>, preset: impl Into<String>) -> Self {
        Self {
            dimension: dimension.into(),
            preset: preset.into(),
            min_y: -64,
            height: 384,
            sea_level: 63,
            custom: true,
            chunk_mode: WorldChunkMode::Synchronous,
        }
    }

    /// 设置高度范围与海平面。
    #[must_use]
    pub fn with_bounds(mut self, min_y: i32, height: i32, sea_level: i32) -> Self {
        self.min_y = min_y;
        self.height = height;
        self.sea_level = sea_level;
        self
    }

    /// 设置区块操作模式。
    #[must_use]
    pub fn with_chunk_mode(mut self, chunk_mode: WorldChunkMode) -> Self {
        self.chunk_mode = chunk_mode;
        self
    }

    /// 是否为全区块操作同步世界。
    #[must_use]
    pub fn is_synchronous(&self) -> bool {
        self.chunk_mode == WorldChunkMode::Synchronous
    }
}

/// 插件自定义世界的区块操作契约（同步语义）。
///
/// 实现者必须保证每个方法在返回前完成对应操作（无后台队列/延迟写入）；
/// 宿主可能在任意线程调用，实现需自行保证线程安全。
/// `dimension` 为注册时的维度标识，同一实现的实例可注册到多个维度。
pub trait WorldSource: Send + Sync {
    /// 生成一个区块的序列化载荷（26.4.1 命名 NBT，同步完成）。
    fn generate_chunk(&self, dimension: &str, x: i32, z: i32) -> Result<Vec<u8>, String>;

    /// 批量生成区块；默认逐个调用 [`Self::generate_chunk`]。
    fn generate_chunks(
        &self,
        dimension: &str,
        targets: &[(i32, i32)],
    ) -> Result<Vec<Vec<u8>>, String> {
        targets
            .iter()
            .map(|&(x, z)| self.generate_chunk(dimension, x, z))
            .collect()
    }

    /// 读取已保存/缓存的世界区块载荷；`Ok(None)` 表示无现成数据（宿主可回退生成）。
    fn load_chunk(&self, _dimension: &str, _x: i32, _z: i32) -> Result<Option<Vec<u8>>, String> {
        Ok(None)
    }

    /// 保存/覆盖区块载荷（同步完成）。
    fn save_chunk(
        &self,
        _dimension: &str,
        _x: i32,
        _z: i32,
        _data: &[u8],
    ) -> Result<(), String> {
        Ok(())
    }

    /// 卸载区块（释放内存/状态，同步完成）。
    fn unload_chunk(&self, _dimension: &str, _x: i32, _z: i32) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptor_constructors_and_builders() {
        let vanilla = WorldDescriptor::vanilla("minecraft:overworld", "minecraft:normal", -64, 384, 63);
        assert!(!vanilla.custom);
        assert!(vanilla.is_synchronous());
        assert_eq!((vanilla.min_y, vanilla.height, vanilla.sea_level), (-64, 384, 63));

        let custom = WorldDescriptor::custom("acme:arena", "acme:arena")
            .with_bounds(0, 256, 64)
            .with_chunk_mode(WorldChunkMode::Asynchronous);
        assert!(custom.custom);
        assert_eq!((custom.min_y, custom.height, custom.sea_level), (0, 256, 64));
        assert_eq!(custom.chunk_mode, WorldChunkMode::Asynchronous);
        assert!(!custom.is_synchronous());
    }
}
