//! `qexed_world_plugin`：默认原版世界生成 T0 静态插件。
//!
//! 把 `qexed_world` 的官方 26.4.1 JSON 驱动地形生成器包装为内核
//! [`ChunkSource`] 服务，并作为 [`CoreSdk`] 的默认/回退区块引擎安装：
//!
//! - 默认配置：`minecraft:normal` 世界预设、`minecraft:overworld` 维度、
//!   seed `12345`、随 crate 内嵌的官方 26.4.1 数据包（`VanillaData::bundled`）；
//! - 多维度：`ChunkSource::generate_chunk` 保留 terrain-only 语义（基准/CLI），
//!   `ChunkSource::generate_chunk_in` 对原版维度走完整装饰管线（Play 流式加载路径），
//!   按 `(dimension, x, z)` 缓存已装饰 NBT；合法 `namespace:path` 自定义维度直接生成
//!   纯空气 void 区块 NBT（插件自建场馆，不走 Overworld 地形生成）；`worlds()` 声明三维度描述；
//! - 可通过 `QEXED_WORLD_SEED` / `QEXED_WORLD_PRESET` / `QEXED_WORLD_DIMENSION` /
//!   `QEXED_WORLD_DATA` 覆盖；
//! - 生成的区块载荷为 26.4.1 命名 NBT（`DataVersion=5141`，`status=minecraft:full`），
//!   可直接用 `qexed_nbt::from_slice` 解码；
//! - 惰性初始化：插件注册不加载数据包，首次生成区块时才编译地形规则；
//! - 其他插件可通过 `CoreSdk::switch_chunk` 热替换区块引擎，禁用/卸载后自动回退到
//!   本插件提供的原版地形；本插件也可通过 [`VanillaChunkSource::set_hook`] 安装
//!   `qexed_world::ChunkGenerationHook`。

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use qexed_kernel::{
    ChunkSource, EngineMode, KernelError, Plugin, PluginContext, PluginManifest, WorldDescriptor,
};
use qexed_nbt::{Tag, to_vec_canonical};
use qexed_sdk_core::CoreSdk;
use qexed_world::chunk::Chunk;
use qexed_world::chunk::nbt::{DATA_VERSION, chunk_to_nbt};
use qexed_world::data::VanillaData;
use qexed_world::decoration::level_view::HeightmapType;
use qexed_world::density::ParsedDensityFunctions;
use qexed_world::{ChunkGenerationHook, World};

/// 默认世界种子（与 `qexed-world` CLI 一致）。
pub const DEFAULT_SEED: i64 = 12345;
/// 默认世界预设（原版地形）。
pub const DEFAULT_PRESET: &str = "minecraft:normal";
/// 默认维度。
pub const DEFAULT_DIMENSION: &str = "minecraft:overworld";

/// 原版世界配置。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldConfig {
    /// 世界种子。
    pub seed: i64,
    /// 世界预设 id（默认 `minecraft:normal`）。
    pub preset: String,
    /// 默认维度 id（默认 `minecraft:overworld`），供 `ChunkSource::generate_chunk` 使用；
    /// `ChunkSource::generate_chunk_in` 可按请求切换到其他维度。
    pub dimension: String,
    /// 覆盖数据包根目录（默认使用 `VanillaData::bundled()`）。
    pub data_root: Option<PathBuf>,
}

impl Default for WorldConfig {
    fn default() -> Self {
        Self {
            seed: DEFAULT_SEED,
            preset: DEFAULT_PRESET.to_string(),
            dimension: DEFAULT_DIMENSION.to_string(),
            data_root: None,
        }
    }
}

impl WorldConfig {
    /// 从环境变量读取配置，缺省项回退到原版默认。
    ///
    /// - `QEXED_WORLD_SEED`: `i64` 种子（非法值忽略并回退默认）
    /// - `QEXED_WORLD_PRESET`: 世界预设 id（空字符串忽略）
    /// - `QEXED_WORLD_DIMENSION`: 维度 id（空字符串忽略）
    /// - `QEXED_WORLD_DATA`: 数据包根目录（由 `VanillaData::bundled()` 读取）
    pub fn from_env() -> Self {
        let mut config = Self::default();
        if let Ok(raw) = std::env::var("QEXED_WORLD_SEED")
            && let Ok(seed) = raw.trim().parse::<i64>() {
                config.seed = seed;
            }
        if let Ok(preset) = std::env::var("QEXED_WORLD_PRESET") {
            let preset = preset.trim();
            if !preset.is_empty() {
                config.preset = if preset.contains(':') {
                    preset.to_string()
                } else {
                    format!("minecraft:{preset}")
                };
            }
        }
        if let Ok(dimension) = std::env::var("QEXED_WORLD_DIMENSION") {
            let dimension = dimension.trim();
            if !dimension.is_empty() {
                config.dimension = if dimension.contains(':') {
                    dimension.to_string()
                } else {
                    format!("minecraft:{dimension}")
                };
            }
        }
        if let Ok(root) = std::env::var("QEXED_WORLD_DATA") {
            let root = root.trim();
            if !root.is_empty() {
                config.data_root = Some(PathBuf::from(root));
            }
        }
        config
    }
}

/// 惰性初始化的原版地形状态（按维度缓存 `World`）。
struct VanillaState {
    /// 数据包以 `Box::leak` 固定为 `'static`，供 `World<'static>` 安全持有。
    data: &'static VanillaData,
    /// 解析后的密度函数，首次创建任意维度 `World` 时复用。
    parsed: ParsedDensityFunctions,
    /// 维度 id -> 该维度的原版世界生成器（首次请求时创建；仅原版三维度）。
    worlds: Mutex<HashMap<String, World<'static>>>,
    /// 已请求过的合法自定义维度键（void 区块，不创建 `World` 实例）。
    void_dimensions: Mutex<HashSet<String>>,
    /// 已装饰区块 NBT 缓存：键 `(dimension, x, z)`，避免单块流式请求重复跑完整装饰；
    /// 每次调用 `World::generate_chunks(&[(x,z)])` 会应用 5×5 装饰中心并复用该批次 25 块地形。
    decorated: Mutex<HashMap<(String, i32, i32), Arc<Vec<u8>>>>,
}

/// `qexed_world` 的 `ChunkSource` 适配器（`Clone` 共享同一份世界状态）。
pub struct VanillaChunkSource {
    config: WorldConfig,
    state: OnceLock<Result<VanillaState, String>>,
    hook: RwLock<Option<Arc<dyn ChunkGenerationHook>>>,
}

impl std::fmt::Debug for VanillaChunkSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VanillaChunkSource")
            .field("config", &self.config)
            .field("initialized", &self.state.get().is_some())
            .finish()
    }
}

impl VanillaChunkSource {
    /// 按配置创建惰性初始化的原版区块源。
    pub fn new(config: WorldConfig) -> Self {
        Self {
            config,
            state: OnceLock::new(),
            hook: RwLock::new(None),
        }
    }

    /// 配置只读视图。
    pub fn config(&self) -> &WorldConfig {
        &self.config
    }

    /// 输出 NBT 的 DataVersion（26.4.1 = 5141）。
    pub fn data_version(&self) -> i32 {
        DATA_VERSION
    }

    /// 立即初始化数据包、密度函数与默认维度地形规则（默认首次生成区块时惰性完成）。
    pub fn initialize(&self) -> Result<(), String> {
        self.with_world(&self.config.dimension, |_, _| Ok(()))
    }

    /// 数据包只读引用（初始化后可用）。
    pub fn vanilla_data(&self) -> Result<&'static VanillaData, String> {
        Ok(self.state()?.data)
    }

    /// 安装区块生成钩子（替换已有钩子）；已缓存的装饰区块随之失效。
    pub fn set_hook(&self, hook: Arc<dyn ChunkGenerationHook>) {
        *self.hook.write().unwrap_or_else(|err| err.into_inner()) = Some(hook);
        self.clear_decorated_cache();
    }

    /// 移除区块生成钩子，恢复默认原版地形；已缓存的装饰区块随之失效。
    pub fn clear_hook(&self) {
        *self.hook.write().unwrap_or_else(|err| err.into_inner()) = None;
        self.clear_decorated_cache();
    }

    fn clear_decorated_cache(&self) {
        if let Some(Ok(state)) = self.state.get() {
            state
                .decorated
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .clear();
        }
    }

    /// 已惰性创建的维度生成器键（只读诊断；含原版维度与 void 自定义维度）。
    pub fn cached_dimensions(&self) -> Vec<String> {
        let Ok(state) = self.state() else {
            return Vec::new();
        };
        let mut dims: Vec<String> = state
            .worlds
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .keys()
            .cloned()
            .collect();
        dims.extend(
            state
                .void_dimensions
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .iter()
                .cloned(),
        );
        dims.sort();
        dims.dedup();
        dims
    }

    /// 解码 `ChunkSource` 输出的 26.4.1 命名 NBT 载荷。
    pub fn decode_chunk_nbt(bytes: &[u8]) -> Result<Tag, String> {
        let (_, tag) = qexed_nbt::from_slice(bytes).map_err(|err| format!("decode chunk NBT: {err}"))?;
        Ok(tag)
    }

    fn state(&self) -> Result<&VanillaState, String> {
        self.state
            .get_or_init(|| {
                let data = match &self.config.data_root {
                    Some(root) => VanillaData::load(root),
                    None => VanillaData::bundled(),
                }
                .map_err(|err| format!("load vanilla world data: {err}"))?;
                // 数据包在插件实例生命周期内唯一；泄漏一次以避免自引用结构。
                let data: &'static VanillaData = Box::leak(Box::new(
                    Arc::try_unwrap(data).unwrap_or_else(|arc| (*arc).clone()),
                ));
                let parsed = ParsedDensityFunctions::load(data)
                    .map_err(|err| format!("parse density functions: {err}"))?;
                Ok(VanillaState {
                    data,
                    parsed,
                    worlds: Mutex::new(HashMap::new()),
                    void_dimensions: Mutex::new(HashSet::new()),
                    decorated: Mutex::new(HashMap::new()),
                })
            })
            .as_ref()
            .map_err(|err| err.clone())
    }

    /// 把 `overworld` 等短名规范化为 `minecraft:overworld`。
    fn normalize_dimension(dimension: &str) -> String {
        let dimension = dimension.trim();
        if dimension.contains(':') {
            dimension.to_string()
        } else {
            format!("minecraft:{dimension}")
        }
    }

    /// 按维度取（或惰性创建）原版世界生成器并在同一把锁内执行生成。
    /// 仅用于原版三维度/配置默认维度；合法自定义维度在 `generate_chunk_in` 前
    /// 分流到 [`Self::void_chunk`]，不在此处构造 Overworld `World`。
    fn with_world<R>(
        &self,
        dimension: &str,
        f: impl FnOnce(&mut World<'static>, &'static VanillaData) -> Result<R, String>,
    ) -> Result<R, String> {
        let state = self.state()?;
        let dimension = Self::normalize_dimension(dimension);
        let mut worlds = state.worlds.lock().unwrap_or_else(|err| err.into_inner());
        if !worlds.contains_key(&dimension) {
            let world = World::new(
                state.data,
                &state.parsed,
                self.config.seed,
                &self.config.preset,
                &dimension,
            )
            .map_err(|err| format!("init vanilla world `{dimension}`: {err}"))?;
            worlds.insert(dimension.clone(), world);
        }
        let world = worlds
            .get_mut(&dimension)
            .expect("world was inserted immediately above");
        self.apply_hook(world);
        f(world, state.data)
    }

    /// 合法 `namespace:path` 自定义维度（未在原版数据包注册）生成纯空气 void 区块 NBT。
    /// 不构造 `World`，避免为插件自建场馆付出地形生成与缓存开销。
    fn void_chunk(&self, dimension: &str, x: i32, z: i32) -> Result<Vec<u8>, String> {
        let state = self.state()?;
        let mut chunk = Chunk {
            chunk_x: x,
            chunk_z: z,
            min_y: -64,
            height: 384,
            sections: vec![vec![0u32; 4096]; 24],
            biome_palette: vec!["minecraft:plains".to_string()],
            biome_cells: vec![0u16; 384 * 256],
            heightmaps: std::array::from_fn(|_| None),
        };
        chunk.prime_heightmaps(
            state.data,
            &[
                HeightmapType::WorldSurface,
                HeightmapType::OceanFloor,
                HeightmapType::MotionBlocking,
                HeightmapType::MotionBlockingNoLeaves,
            ],
        );
        state
            .void_dimensions
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .insert(dimension.to_string());
        encode_chunk(state.data, &chunk)
    }

    /// 是否属于合法 `namespace:path` 自定义维度（排除原版三维度）。
    fn is_valid_custom_dimension(dimension: &str) -> bool {
        let raw = dimension.trim();
        let normalized = Self::normalize_dimension(raw);
        !matches!(
            normalized.as_str(),
            "minecraft:overworld" | "minecraft:the_nether" | "minecraft:the_end"
        ) && raw.contains(':')
            && is_valid_dimension_key(&normalized)
    }

    /// 按 `(dimension, x, z)` 缓存已装饰 NBT：只对未命中目标调用 `World::generate_chunks`
    /// 完整装饰管线，并按传入顺序返回（允许重复目标）。
    fn generate_decorated_chunks_in(
        &self,
        dimension: &str,
        targets: &[(i32, i32)],
    ) -> Result<Vec<Vec<u8>>, String> {
        let state = self.state()?;
        let mut cache = state
            .decorated
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        let mut missing: Vec<(i32, i32)> = Vec::new();
        let mut seen = HashSet::new();
        for &(x, z) in targets {
            let key = (dimension.to_string(), x, z);
            if !cache.contains_key(&key) && seen.insert((x, z)) {
                missing.push((x, z));
            }
        }
        if !missing.is_empty() {
            let generated: Vec<Vec<u8>> = self.with_world(dimension, |world, data| {
                let chunks = world
                    .generate_chunks(&missing)
                    .map_err(|err| err.to_string())?;
                chunks
                    .iter()
                    .map(|chunk| encode_chunk(data, chunk))
                    .collect::<Result<Vec<Vec<u8>>, String>>()
            })?;
            for ((x, z), bytes) in missing.into_iter().zip(generated) {
                cache.insert((dimension.to_string(), x, z), Arc::new(bytes));
            }
        }
        Ok(targets
            .iter()
            .map(|&(x, z)| {
                cache
                    .get(&(dimension.to_string(), x, z))
                    .expect("decorated chunk was inserted above")
                    .as_ref()
                    .clone()
            })
            .collect())
    }

    fn apply_hook(&self, world: &mut World<'_>) {
        let hook = self.hook.read().unwrap_or_else(|err| err.into_inner()).clone();
        if let Some(hook) = hook {
            world.set_hook(hook);
        } else {
            world.clear_hook();
        }
    }
}

fn encode_chunk(data: &VanillaData, chunk: &Chunk) -> Result<Vec<u8>, String> {
    let tag = chunk_to_nbt(data, chunk);
    to_vec_canonical("", &tag).map_err(|err| format!("encode chunk NBT: {err}"))
}

impl ChunkSource for VanillaChunkSource {
    /// 旧单块接口保持 terrain-only 语义（基准/CLI）；Play 流式加载走 `generate_chunk_in`。
    fn generate_chunk(&self, x: i32, z: i32) -> Result<Vec<u8>, String> {
        let normalized = Self::normalize_dimension(&self.config.dimension);
        if Self::is_valid_custom_dimension(&self.config.dimension) {
            return self.void_chunk(&normalized, x, z);
        }
        self.with_world(&normalized, |world, data| {
            let chunk = world.generate_chunk(x, z).map_err(|err| err.to_string())?;
            encode_chunk(data, &chunk)
        })
    }

    /// 走完整原版流水线：目标及其 3×3 邻域地形 + 生物群系特征装饰。
    fn generate_chunks(&self, targets: &[(i32, i32)]) -> Result<Vec<Vec<u8>>, String> {
        self.generate_chunks_in(&self.config.dimension, targets)
    }

    /// 维度感知单块生成（PlayWorld `CoreSdk::generate_chunk_in` 实际路径）：
    /// 走完整 `World::generate_chunks` 装饰管线（5×5 装饰中心 + 邻域地形），
    /// 并按 `(dimension, x, z)` 缓存已装饰 NBT。
    /// 合法自定义维度直接生成纯空气 void 区块 NBT。
    fn generate_chunk_in(&self, dimension: &str, x: i32, z: i32) -> Result<Vec<u8>, String> {
        let normalized = Self::normalize_dimension(dimension);
        if Self::is_valid_custom_dimension(dimension) {
            return self.void_chunk(&normalized, x, z);
        }
        let mut chunks = self.generate_decorated_chunks_in(&normalized, &[(x, z)])?;
        Ok(chunks.remove(0))
    }

    /// 按请求维度批量生成区块（原版维度走完整装饰管线；自定义维度逐块返回 void NBT）。
    fn generate_chunks_in(
        &self,
        dimension: &str,
        targets: &[(i32, i32)],
    ) -> Result<Vec<Vec<u8>>, String> {
        let normalized = Self::normalize_dimension(dimension);
        if Self::is_valid_custom_dimension(dimension) {
            return targets
                .iter()
                .map(|&(x, z)| self.void_chunk(&normalized, x, z))
                .collect();
        }
        self.generate_decorated_chunks_in(&normalized, targets)
    }

    /// 声明原版世界预设可生成的三主维度（以及配置中额外的默认维度）。
    fn worlds(&self) -> Vec<WorldDescriptor> {
        let preset = self.config.preset.clone();
        let mut worlds = vec![
            WorldDescriptor::vanilla("minecraft:overworld", preset.clone(), -64, 384, 63),
            WorldDescriptor::vanilla("minecraft:the_nether", preset.clone(), 0, 256, 32),
            WorldDescriptor::vanilla("minecraft:the_end", preset.clone(), 0, 256, 0),
        ];
        let default = Self::normalize_dimension(&self.config.dimension);
        if !worlds.iter().any(|world| world.dimension == default) {
            worlds.push(WorldDescriptor::vanilla(default, preset, -64, 384, 63));
        }
        worlds
    }

    /// 是否支持指定维度：原版三维度/配置默认维度，或合法 `namespace:path` 自定义维度。
    fn supports_dimension(&self, dimension: &str) -> bool {
        let raw = dimension.trim();
        let normalized = Self::normalize_dimension(raw);
        if self.worlds().iter().any(|world| world.dimension == normalized) {
            return true;
        }
        // 短名仅允许原版维度；自定义维度必须显式给出 `namespace:path`。
        raw.contains(':') && is_valid_dimension_key(&normalized)
    }
}

/// 合法资源位置键 `namespace:path`（小写字母/数字/`_`/`-`/`.`/`/`）。
fn is_valid_dimension_key(dimension: &str) -> bool {
    let Some((namespace, path)) = dimension.split_once(':') else {
        return false;
    };
    if namespace.is_empty() || path.is_empty() || path.starts_with('/') || path.ends_with('/') {
        return false;
    }
    let valid = |ch: char| {
        ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '_' | '-' | '.' | '/')
    };
    namespace.chars().all(valid) && path.chars().all(valid)
}

/// 默认原版世界生成插件（`qexed.world.vanilla`）。
pub struct VanillaWorldPlugin {
    source: Arc<VanillaChunkSource>,
}

impl Default for VanillaWorldPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl VanillaWorldPlugin {
    /// 插件 id。
    pub const ID: &'static str = "qexed.world.vanilla";

    /// 按环境变量配置创建插件实例。
    pub fn new() -> Self {
        Self::with_config(WorldConfig::from_env())
    }

    /// 按显式配置创建插件实例（测试/自定义种子使用）。
    pub fn with_config(config: WorldConfig) -> Self {
        Self {
            source: Arc::new(VanillaChunkSource::new(config)),
        }
    }

    /// 内嵌清单（来自本 crate 的 `plugin.toml`）。
    pub fn manifest() -> PluginManifest {
        PluginManifest::parse_toml(include_str!("../plugin.toml"))
            .expect("embedded vanilla world plugin manifest is valid")
    }

    /// 共享原版区块源句柄（供测试/其他插件观测与安装钩子）。
    pub fn source(&self) -> Arc<VanillaChunkSource> {
        self.source.clone()
    }
}

impl Plugin for VanillaWorldPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let id = ctx.id().clone();
        let core = ctx.require::<CoreSdk>()?;
        let source: Arc<dyn ChunkSource> = self.source.clone();

        // 类型化服务：热路径启用期取一次 `Arc<dyn ChunkSource>` 长期持有。
        ctx.provide::<dyn ChunkSource>(source.clone())?;
        // 同时作为默认主引擎与兼容回退引擎，供其他插件替换后回退。
        core.install_chunk(&id, source, EngineMode::Compatibility);

        let cleanup_id = id;
        let cleanup_core = core;
        ctx.on_cleanup(move || {
            cleanup_core.remove_plugin(&cleanup_id);
        });
        Ok(())
    }
}
