//! `qexed_world_plugin`：默认原版世界生成 T0 静态插件。
//!
//! 把 `qexed_world` 的官方 26.4.1 JSON 驱动地形生成器包装为内核
//! [`ChunkSource`] 服务，并作为 [`CoreSdk`] 的默认/回退区块引擎安装：
//!
//! - 默认配置：`minecraft:normal` 世界预设、`minecraft:overworld` 维度、
//!   seed `12345`、随 crate 内嵌的官方 26.4.1 数据包（`VanillaData::bundled`）；
//! - 可通过 `QEXED_WORLD_SEED` / `QEXED_WORLD_PRESET` / `QEXED_WORLD_DIMENSION` /
//!   `QEXED_WORLD_DATA` 覆盖；
//! - 生成的区块载荷为 26.4.1 命名 NBT（`DataVersion=5141`，`status=minecraft:full`），
//!   可直接用 `qexed_nbt::from_slice` 解码；
//! - 惰性初始化：插件注册不加载数据包，首次生成区块时才编译地形规则；
//! - 其他插件可通过 `CoreSdk::switch_chunk` 热替换区块引擎，禁用/卸载后自动回退到
//!   本插件提供的原版地形；本插件也可通过 [`VanillaChunkSource::set_hook`] 安装
//!   `qexed_world::ChunkGenerationHook`。

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use qexed_kernel::{
    ChunkSource, EngineMode, KernelError, Plugin, PluginContext, PluginManifest,
};
use qexed_nbt::{Tag, to_vec_canonical};
use qexed_sdk_core::CoreSdk;
use qexed_world::chunk::Chunk;
use qexed_world::chunk::nbt::{DATA_VERSION, chunk_to_nbt};
use qexed_world::data::VanillaData;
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
    /// 维度 id（默认 `minecraft:overworld`）。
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
        if let Ok(raw) = std::env::var("QEXED_WORLD_SEED") {
            if let Ok(seed) = raw.trim().parse::<i64>() {
                config.seed = seed;
            }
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

/// 惰性初始化的原版地形状态。
struct VanillaState {
    /// 数据包以 `Box::leak` 固定为 `'static`，供 `World<'static>` 安全持有。
    data: &'static VanillaData,
    world: Mutex<World<'static>>,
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

    /// 立即初始化数据包与地形规则（默认首次生成区块时惰性完成）。
    pub fn initialize(&self) -> Result<(), String> {
        self.state().map(|_| ())
    }

    /// 数据包只读引用（初始化后可用）。
    pub fn vanilla_data(&self) -> Result<&'static VanillaData, String> {
        Ok(self.state()?.data)
    }

    /// 安装区块生成钩子（替换已有钩子）。
    pub fn set_hook(&self, hook: Arc<dyn ChunkGenerationHook>) {
        *self.hook.write().unwrap_or_else(|err| err.into_inner()) = Some(hook);
    }

    /// 移除区块生成钩子，恢复默认原版地形。
    pub fn clear_hook(&self) {
        *self.hook.write().unwrap_or_else(|err| err.into_inner()) = None;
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
                let world = World::new(
                    data,
                    &parsed,
                    self.config.seed,
                    &self.config.preset,
                    &self.config.dimension,
                )
                .map_err(|err| format!("init vanilla world: {err}"))?;
                Ok(VanillaState { data, world: Mutex::new(world) })
            })
            .as_ref()
            .map_err(|err| err.clone())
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
    fn generate_chunk(&self, x: i32, z: i32) -> Result<Vec<u8>, String> {
        let state = self.state()?;
        let mut world = state.world.lock().unwrap_or_else(|err| err.into_inner());
        self.apply_hook(&mut world);
        let chunk = world.generate_chunk(x, z).map_err(|err| err.to_string())?;
        encode_chunk(state.data, &chunk)
    }

    /// 走完整原版流水线：目标及其 3×3 邻域地形 + 生物群系特征装饰。
    fn generate_chunks(&self, targets: &[(i32, i32)]) -> Result<Vec<Vec<u8>>, String> {
        let state = self.state()?;
        let mut world = state.world.lock().unwrap_or_else(|err| err.into_inner());
        self.apply_hook(&mut world);
        let chunks = world
            .generate_chunks(targets)
            .map_err(|err| err.to_string())?;
        chunks
            .iter()
            .map(|chunk| encode_chunk(state.data, chunk))
            .collect()
    }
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
