//! 引擎服务集合：可替换引擎槽（ChunkSource / RedstoneEngine / PathPlanner）、
//! 红石中间件链与热切换/回退/差分比较（设计文档 §16）。
//!
//! 热切换只在启用/重载期（tick 边界）调用；tick 热路径直接读取当前引擎 `Arc`。

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use qexed_kernel::{
    BlockPos, ChunkSource, DifferentialOutcome, EngineMode, EngineSlot, PathPlanner, PathRequest,
    PluginId, RedstoneEngine, RedstoneMiddleware, RedstoneRegion, WorldCreateRequest,
    WorldDescriptor, WorldPersistence, WorldSource,
};

use crate::error::CoreError;

/// 默认区块生成引擎（未安装真实实现时返回错误）。
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopChunkSource;

impl ChunkSource for NoopChunkSource {
    fn generate_chunk(&self, _x: i32, _z: i32) -> Result<Vec<u8>, String> {
        Err("no chunk source installed".to_string())
    }
}

/// 默认红石引擎（空操作）。
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopRedstoneEngine;

impl RedstoneEngine for NoopRedstoneEngine {
    fn tick_region(&self, _region: &mut RedstoneRegion) {}
}

/// 默认寻路器（无路径）。
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopPathPlanner;

impl PathPlanner for NoopPathPlanner {
    fn plan(&self, _request: &PathRequest) -> Option<Vec<BlockPos>> {
        None
    }
}

/// 插件注册的自定义/临时世界（同步区块操作契约）。
#[derive(Clone)]
pub(crate) struct RegisteredWorld {
    owner: PluginId,
    descriptor: WorldDescriptor,
    source: Option<Arc<dyn WorldSource>>,
    generator_dimension: Option<String>,
    /// 临时世界的宿主内存区块存储（`(x, z) -> NBT 载荷`）。
    temporary_chunks: Option<Arc<Mutex<HashMap<(i32, i32), Vec<u8>>>>>,
}

impl RegisteredWorld {
    pub(crate) fn descriptor(&self) -> &WorldDescriptor {
        &self.descriptor
    }

    pub(crate) fn generate_chunk(
        &self,
        engine: &dyn ChunkSource,
        x: i32,
        z: i32,
    ) -> Result<Vec<u8>, String> {
        match &self.source {
            Some(source) => source.generate_chunk(&self.descriptor.dimension, x, z),
            None => {
                let dimension = self
                    .generator_dimension
                    .as_deref()
                    .unwrap_or(&self.descriptor.dimension);
                engine.generate_chunk_in(dimension, x, z)
            }
        }
    }

    pub(crate) fn generate_chunks(
        &self,
        engine: &dyn ChunkSource,
        targets: &[(i32, i32)],
    ) -> Result<Vec<Vec<u8>>, String> {
        match &self.source {
            Some(source) => source.generate_chunks(&self.descriptor.dimension, targets),
            None => {
                let dimension = self
                    .generator_dimension
                    .as_deref()
                    .unwrap_or(&self.descriptor.dimension);
                engine.generate_chunks_in(dimension, targets)
            }
        }
    }

    pub(crate) fn load_chunk(&self, x: i32, z: i32) -> Result<Option<Vec<u8>>, String> {
        if let Some(chunks) = &self.temporary_chunks {
            let stored = chunks
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .get(&(x, z))
                .cloned();
            if stored.is_some() {
                return Ok(stored);
            }
        }
        match &self.source {
            Some(source) => source.load_chunk(&self.descriptor.dimension, x, z),
            None => Ok(None),
        }
    }

    pub(crate) fn save_chunk(&self, x: i32, z: i32, data: &[u8]) -> Result<(), String> {
        if let Some(chunks) = &self.temporary_chunks {
            chunks
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .insert((x, z), data.to_vec());
            return Ok(());
        }
        match &self.source {
            Some(source) => source.save_chunk(&self.descriptor.dimension, x, z, data),
            None => Err(format!(
                "world `{}` has no world source for saving",
                self.descriptor.dimension
            )),
        }
    }

    pub(crate) fn unload_chunk(&self, x: i32, z: i32) -> Result<(), String> {
        if let Some(chunks) = &self.temporary_chunks {
            chunks
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .remove(&(x, z));
        }
        if let Some(source) = &self.source {
            source.unload_chunk(&self.descriptor.dimension, x, z)?;
        }
        Ok(())
    }

    pub(crate) fn clear_temporary_chunks(&self) -> Result<usize, String> {
        match &self.temporary_chunks {
            Some(chunks) => {
                let mut chunks = chunks.lock().unwrap_or_else(|err| err.into_inner());
                let removed = chunks.len();
                chunks.clear();
                Ok(removed)
            }
            None => Err(format!(
                "world `{}` is not a temporary world",
                self.descriptor.dimension
            )),
        }
    }
}

/// 引擎服务集合。
pub struct EngineHub {
    chunk: EngineSlot<dyn ChunkSource>,
    redstone: EngineSlot<dyn RedstoneEngine>,
    path: EngineSlot<dyn PathPlanner>,
    chunk_owner: Option<PluginId>,
    chunk_fallback_owner: Option<PluginId>,
    redstone_middlewares: Vec<(PluginId, Arc<dyn RedstoneMiddleware>)>,
    redstone_owner: Option<PluginId>,
    worlds: Vec<RegisteredWorld>,
}

impl EngineHub {
    /// 由主/回退引擎构造（默认兼容档）。
    pub fn new(
        chunk_active: Arc<dyn ChunkSource>,
        chunk_fallback: Arc<dyn ChunkSource>,
        redstone_active: Arc<dyn RedstoneEngine>,
        redstone_fallback: Arc<dyn RedstoneEngine>,
        path_active: Arc<dyn PathPlanner>,
        path_fallback: Arc<dyn PathPlanner>,
    ) -> Self {
        Self {
            chunk: EngineSlot::new(chunk_active, chunk_fallback),
            redstone: EngineSlot::new(redstone_active, redstone_fallback),
            path: EngineSlot::new(path_active, path_fallback),
            chunk_owner: None,
            chunk_fallback_owner: None,
            redstone_middlewares: Vec::new(),
            redstone_owner: None,
            worlds: Vec::new(),
        }
    }

    /// 全部使用空操作默认引擎。
    pub fn with_defaults() -> Self {
        Self::new(
            Arc::new(NoopChunkSource),
            Arc::new(NoopChunkSource),
            Arc::new(NoopRedstoneEngine),
            Arc::new(NoopRedstoneEngine),
            Arc::new(NoopPathPlanner),
            Arc::new(NoopPathPlanner),
        )
    }

    /// 区块引擎槽。
    pub fn chunk(&self) -> &EngineSlot<dyn ChunkSource> {
        &self.chunk
    }

    /// 红石引擎槽。
    pub fn redstone(&self) -> &EngineSlot<dyn RedstoneEngine> {
        &self.redstone
    }

    /// 寻路引擎槽。
    pub fn path(&self) -> &EngineSlot<dyn PathPlanner> {
        &self.path
    }

    /// 已安装红石中间件（按安装顺序）。
    pub fn redstone_middlewares(&self) -> &[(PluginId, Arc<dyn RedstoneMiddleware>)] {
        &self.redstone_middlewares
    }

    /// 安装红石中间件（可重复；同一插件多条按安装顺序执行）。
    pub fn add_redstone_middleware(&mut self, plugin: PluginId, middleware: Arc<dyn RedstoneMiddleware>) {
        self.redstone_middlewares.push((plugin, middleware));
    }

    /// 热切换红石主引擎并记录归属插件。
    pub fn switch_redstone(
        &mut self,
        plugin: PluginId,
        engine: Arc<dyn RedstoneEngine>,
        mode: EngineMode,
    ) {
        self.redstone.switch(engine, mode);
        self.redstone_owner = Some(plugin);
    }

    /// 立即回退到红石参考/兼容引擎。
    pub fn fallback_redstone(&mut self) -> Arc<dyn RedstoneEngine> {
        self.redstone_owner = None;
        self.redstone.activate_fallback()
    }

    /// 安装默认区块引擎：同时作为主实现与兼容回退实现（默认原版地形）。
    pub fn install_chunk(
        &mut self,
        plugin: PluginId,
        engine: Arc<dyn ChunkSource>,
        mode: EngineMode,
    ) {
        self.chunk = EngineSlot::with_mode(engine.clone(), engine, mode);
        self.chunk_owner = Some(plugin.clone());
        self.chunk_fallback_owner = Some(plugin);
    }

    /// 热切换区块主引擎并记录归属插件；回退实现保持不变。
    pub fn switch_chunk(
        &mut self,
        plugin: PluginId,
        engine: Arc<dyn ChunkSource>,
        mode: EngineMode,
    ) {
        self.chunk.switch(engine, mode);
        self.chunk_owner = Some(plugin);
    }

    /// 回退区块引擎。
    pub fn fallback_chunk(&mut self) -> Arc<dyn ChunkSource> {
        self.chunk_owner = None;
        self.chunk.activate_fallback()
    }

    /// 热切换寻路器。
    pub fn switch_path(&mut self, planner: Arc<dyn PathPlanner>, mode: EngineMode) {
        self.path.switch(planner, mode);
    }

    /// 回退寻路器。
    pub fn fallback_path(&mut self) -> Arc<dyn PathPlanner> {
        self.path.activate_fallback()
    }

    // ── 插件自定义世界 ──

    /// 注册插件自定义世界：要求维度非空、未重复注册且为同步区块操作模式。
    pub fn register_world(
        &mut self,
        plugin: PluginId,
        descriptor: WorldDescriptor,
        source: Arc<dyn WorldSource>,
    ) -> Result<(), CoreError> {
        self.create_world(plugin, WorldCreateRequest::custom(descriptor, source))
            .map(|_| ())
    }

    /// 按请求创建世界（持久自定义世界或临时世界）。
    ///
    /// 校验：维度非空、未重复注册、描述符为同步区块模式；
    /// 持久世界必须提供 `WorldSource`；临时世界无 `source` 时使用当前区块引擎
    /// 按 `generator_dimension`（缺省为世界维度）生成，并由宿主内存保存区块。
    pub fn create_world(
        &mut self,
        plugin: PluginId,
        request: WorldCreateRequest,
    ) -> Result<WorldDescriptor, CoreError> {
        let descriptor = request.descriptor;
        if descriptor.dimension.trim().is_empty() {
            return Err(CoreError::InvalidWorld(
                "world dimension must not be empty".to_string(),
            ));
        }
        if !descriptor.is_synchronous() {
            return Err(CoreError::InvalidWorld(format!(
                "custom world `{}` must use WorldChunkMode::Synchronous",
                descriptor.dimension
            )));
        }
        if self
            .worlds
            .iter()
            .any(|world| world.descriptor.dimension == descriptor.dimension)
        {
            return Err(CoreError::InvalidWorld(format!(
                "world `{}` is already registered",
                descriptor.dimension
            )));
        }
        if descriptor.persistence == WorldPersistence::Persistent && request.source.is_none() {
            return Err(CoreError::InvalidWorld(format!(
                "persistent world `{}` requires a WorldSource",
                descriptor.dimension
            )));
        }
        let temporary_chunks = descriptor
            .is_temporary()
            .then(|| Arc::new(Mutex::new(HashMap::new())));
        self.worlds.push(RegisteredWorld {
            owner: plugin,
            descriptor: descriptor.clone(),
            source: request.source,
            generator_dimension: request.generator_dimension,
            temporary_chunks,
        });
        Ok(descriptor)
    }

    /// 注销指定维度的自定义/临时世界；返回是否存在并已移除（临时世界内存区块随之丢弃）。
    pub fn unregister_world(&mut self, dimension: &str) -> bool {
        let before = self.worlds.len();
        self.worlds.retain(|world| world.descriptor.dimension != dimension);
        self.worlds.len() != before
    }

    /// 已注册的插件自定义/临时世界描述（按注册顺序）。
    pub fn registered_worlds(&self) -> Vec<WorldDescriptor> {
        self.worlds
            .iter()
            .map(|world| world.descriptor.clone())
            .collect()
    }

    /// 查询指定维度的自定义/临时世界路由句柄（克隆后可在锁外执行操作）。
    pub(crate) fn world_entry(&self, dimension: &str) -> Option<RegisteredWorld> {
        self.worlds
            .iter()
            .find(|world| world.descriptor.dimension == dimension)
            .cloned()
    }

    /// 查询指定维度的插件自定义/临时世界源（临时世界无自定义源时返回 `None`）。
    pub fn world_source(&self, dimension: &str) -> Option<Arc<dyn WorldSource>> {
        self.world_entry(dimension).and_then(|world| world.source)
    }

    /// 推进一个红石区域：中间件过滤/观测 → 当前红石引擎。
    pub fn tick_redstone(&self, region: &mut RedstoneRegion) {
        for (_, middleware) in &self.redstone_middlewares {
            middleware.filter_scheduled_ticks(&mut region.scheduled);
            middleware.filter_signal_changes(&mut region.signals);
            middleware.on_scheduled_ticks(&mut region.scheduled);
            middleware.on_signal_changes(&mut region.signals);
        }
        self.redstone.active().tick_region(region);
    }

    /// 差分比较当前红石主引擎与回退引擎（不经过中间件；输入为区域副本）。
    pub fn differential_redstone(&self, region: &RedstoneRegion) -> DifferentialOutcome<RedstoneRegion> {
        let mut active = region.clone();
        self.redstone.active().tick_region(&mut active);
        let mut reference = region.clone();
        self.redstone.fallback().tick_region(&mut reference);
        if active == reference {
            DifferentialOutcome::Match(active)
        } else {
            DifferentialOutcome::Mismatch {
                active,
                reference,
            }
        }
    }

    /// 移除插件安装的中间件；若红石/区块主引擎或区块回退引擎归属该插件则回退到参考引擎。
    ///
    /// 返回移除的注册项数量（中间件条数 + 引擎归属数）。
    pub fn remove_plugin(&mut self, plugin: &PluginId) -> usize {
        let before = self.redstone_middlewares.len();
        self.redstone_middlewares
            .retain(|(owner, _)| owner != plugin);
        let mut removed = before - self.redstone_middlewares.len();
        if self.redstone_owner.as_ref() == Some(plugin) {
            self.redstone.activate_fallback();
            self.redstone_owner = None;
            removed += 1;
        }
        if self.chunk_owner.as_ref() == Some(plugin) {
            self.chunk.activate_fallback();
            self.chunk_owner = None;
            removed += 1;
        }
        if self.chunk_fallback_owner.as_ref() == Some(plugin) {
            self.chunk.set_fallback(Arc::new(NoopChunkSource));
            self.chunk_fallback_owner = None;
            if self.chunk_owner.is_none() {
                // 当前主实现即该插件安装的回退引擎，恢复空操作默认。
                self.chunk.activate_fallback();
            }
            removed += 1;
        }
        let before_worlds = self.worlds.len();
        self.worlds.retain(|world| &world.owner != plugin);
        removed += before_worlds - self.worlds.len();
        removed
    }

    /// 清空中间件并在存在插件引擎时回退到参考引擎（退出清理使用）。
    pub fn clear_runtime(&mut self) {
        self.redstone_middlewares.clear();
        if self.redstone_owner.take().is_some() {
            self.redstone.activate_fallback();
        }
        if self.chunk_owner.take().is_some() {
            self.chunk.activate_fallback();
        }
        if self.chunk_fallback_owner.take().is_some() {
            self.chunk.set_fallback(Arc::new(NoopChunkSource));
            if self.chunk.mode() == EngineMode::Compatibility {
                self.chunk.activate_fallback();
            }
        }
        self.worlds.clear();
    }
}

impl Default for EngineHub {
    fn default() -> Self {
        Self::with_defaults()
    }
}
