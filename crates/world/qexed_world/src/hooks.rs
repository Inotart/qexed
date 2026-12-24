//! 区块生成插件钩子。
//!
//! 默认无钩子时生成结果与未安装钩子前逐字节一致。插件可在：
//! - [`ChunkGenerationHook::on_chunk_generated`]：地形生成完成后改写区块（例如自定义
//!   装饰、结构、替换方块）；
//! - [`ChunkGenerationHook::on_chunk_decorated`]：`generate_chunks` 完成全流程装饰后、
//!   返回目标区块前调用。
//!
//! 钩子返回 `Err` 可中止当前区块生成（错误向上传播）。

use crate::chunk::Chunk;
use crate::error::WorldResult;

/// 区块生成钩子。
pub trait ChunkGenerationHook: Send + Sync {
    /// 单个区块地形生成完成后调用（`generate_chunk` 与 `generate_chunks` 的地形阶段）。
    fn on_chunk_generated(
        &self,
        _chunk_x: i32,
        _chunk_z: i32,
        _chunk: &mut Chunk,
    ) -> WorldResult<()> {
        Ok(())
    }

    /// `generate_chunks` 完成特征装饰后、返回目标区块前调用。
    fn on_chunk_decorated(
        &self,
        _chunk_x: i32,
        _chunk_z: i32,
        _chunk: &mut Chunk,
    ) -> WorldResult<()> {
        Ok(())
    }
}

/// 空操作钩子。
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopChunkGenerationHook;

impl ChunkGenerationHook for NoopChunkGenerationHook {}
