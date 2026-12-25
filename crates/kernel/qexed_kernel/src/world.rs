//! 多世界契约：世界/维度描述、区块操作模式与插件自定义世界源。
//!
//! - [`WorldDescriptor`]：维度标识、世界预设、高度范围、海平面、是否自定义与区块操作模式；
//! - [`WorldChunkMode`]：区分「全区块操作同步」（调用返回即数据就绪）与异步/后台调度；
//! - [`WorldSource`]：插件自定义世界实现的同步区块操作契约（生成、读取、保存、卸载）。
//!
//! 默认原版/进程区块引擎只需实现 [`crate::ChunkSource`]；声明多维度时覆盖
//! `ChunkSource::generate_chunk_in` / `generate_chunks_in` / `worlds`；需要提供自定义
//! 世界的插件实现 [`WorldSource`] 并通过 `CoreSdk::register_world` 注册。

use std::sync::Arc;

/// 世界的区块操作模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorldChunkMode {
    /// 所有区块操作同步完成：生成/读取/保存/卸载在调用返回前完成，无后台队列。
    Synchronous,
    /// 区块操作由引擎自行调度（可异步或后台队列）。
    Asynchronous,
}

/// 世界的持久化/生命周期模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorldPersistence {
    /// 持久世界：数据由 `WorldSource` 或宿主存档负责。
    Persistent,
    /// 临时世界：仅存在于内存，删除/卸载后不保留任何宿主侧数据。
    Temporary,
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
    /// 持久化/生命周期模式。
    pub persistence: WorldPersistence,
}

impl WorldDescriptor {
    /// 原版/内置维度描述：非自定义、默认 -64..320、海平面 63、同步生成契约、持久。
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
            persistence: WorldPersistence::Persistent,
        }
    }

    /// 插件自定义世界描述：`custom = true`，默认 -64..320、海平面 63、
    /// `WorldChunkMode::Synchronous`（与 [`WorldSource`] 的同步契约一致）、持久。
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
            persistence: WorldPersistence::Persistent,
        }
    }

    /// 临时世界描述：`custom = true`、同步区块契约、仅驻留内存，
    /// 删除/卸载时不保留宿主侧区块数据（可由 `generator_dimension` 复用区块引擎生成）。
    #[must_use]
    pub fn temporary(dimension: impl Into<String>, preset: impl Into<String>) -> Self {
        Self {
            persistence: WorldPersistence::Temporary,
            ..Self::custom(dimension, preset)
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

    /// 设置持久化/生命周期模式。
    #[must_use]
    pub fn with_persistence(mut self, persistence: WorldPersistence) -> Self {
        self.persistence = persistence;
        self
    }

    /// 是否为全区块操作同步世界。
    #[must_use]
    pub fn is_synchronous(&self) -> bool {
        self.chunk_mode == WorldChunkMode::Synchronous
    }

    /// 是否为临时世界。
    #[must_use]
    pub fn is_temporary(&self) -> bool {
        self.persistence == WorldPersistence::Temporary
    }
}

/// 创建世界的请求（自定义持久世界或临时世界）。
///
/// - [`Self::custom`]：持久自定义世界，必须提供同步 [`WorldSource`]；
/// - [`Self::temporary`]：临时世界，可无 `source`（由当前区块引擎按
///   [`Self::generated_from`] 指定的维度生成，缺省用世界自身维度），
///   宿主把 `save_chunk` 写入内存并在删除/卸载时丢弃；
/// - 两者均要求描述符为 `WorldChunkMode::Synchronous`。
#[derive(Clone)]
pub struct WorldCreateRequest {
    /// 世界描述。
    pub descriptor: WorldDescriptor,
    /// 区块操作实现；临时世界可为 `None`。
    pub source: Option<Arc<dyn WorldSource>>,
    /// 无 `source` 的临时世界使用的区块引擎生成维度（缺省为 `descriptor.dimension`）。
    pub generator_dimension: Option<String>,
}

impl WorldCreateRequest {
    /// 持久自定义世界请求（必须提供 `WorldSource`）。
    #[must_use]
    pub fn custom(descriptor: WorldDescriptor, source: Arc<dyn WorldSource>) -> Self {
        Self {
            descriptor,
            source: Some(source),
            generator_dimension: None,
        }
    }

    /// 临时世界请求；`source` 为空时由当前区块引擎按生成维度提供地形。
    #[must_use]
    pub fn temporary(descriptor: WorldDescriptor) -> Self {
        Self {
            descriptor,
            source: None,
            generator_dimension: None,
        }
    }

    /// 指定生成维度（临时世界无 `source` 时复用区块引擎的该维度）。
    #[must_use]
    pub fn generated_from(mut self, dimension: impl Into<String>) -> Self {
        self.generator_dimension = Some(dimension.into());
        self
    }

    /// 指定自定义区块源（覆盖临时世界的宿主内存存储生成器）。
    #[must_use]
    pub fn with_source(mut self, source: Arc<dyn WorldSource>) -> Self {
        self.source = Some(source);
        self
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
        assert_eq!(vanilla.persistence, WorldPersistence::Persistent);
        assert_eq!((vanilla.min_y, vanilla.height, vanilla.sea_level), (-64, 384, 63));

        let custom = WorldDescriptor::custom("acme:arena", "acme:arena")
            .with_bounds(0, 256, 64)
            .with_chunk_mode(WorldChunkMode::Asynchronous);
        assert!(custom.custom);
        assert!(!custom.is_temporary());
        assert_eq!((custom.min_y, custom.height, custom.sea_level), (0, 256, 64));
        assert_eq!(custom.chunk_mode, WorldChunkMode::Asynchronous);
        assert!(!custom.is_synchronous());

        let temporary = WorldDescriptor::temporary("acme:temp", "minecraft:normal");
        assert!(temporary.custom);
        assert!(temporary.is_temporary());
        assert!(temporary.is_synchronous());
        assert_eq!(temporary.persistence, WorldPersistence::Temporary);
        assert_eq!(
            temporary.clone().with_persistence(WorldPersistence::Persistent).persistence,
            WorldPersistence::Persistent
        );
    }

    #[test]
    fn create_request_constructors_and_builders() {
        struct NoopWorld;
        impl WorldSource for NoopWorld {
            fn generate_chunk(&self, _dimension: &str, _x: i32, _z: i32) -> Result<Vec<u8>, String> {
                Ok(Vec::new())
            }
        }

        let source: Arc<dyn WorldSource> = Arc::new(NoopWorld);
        let custom = WorldCreateRequest::custom(
            WorldDescriptor::custom("acme:arena", "acme:arena"),
            source.clone(),
        );
        assert!(custom.source.is_some());
        assert!(custom.generator_dimension.is_none());

        let temp = WorldCreateRequest::temporary(WorldDescriptor::temporary(
            "acme:temp",
            "minecraft:normal",
        ))
        .generated_from("minecraft:overworld");
        assert!(temp.source.is_none());
        assert_eq!(temp.generator_dimension.as_deref(), Some("minecraft:overworld"));
        assert!(temp.descriptor.is_temporary());

        let temp_with_source = temp.with_source(source);
        assert!(temp_with_source.source.is_some());
        assert!(temp_with_source.descriptor.is_temporary());
    }
}
