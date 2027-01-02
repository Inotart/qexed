//! `qexed_wasm_host`：内核进程内的 T2 WASM 插件运行时（核心模块 ABI）。
//!
//! 优先选型为纯 Rust、MIT/Apache-2.0 双许可的 `wasmi`；但当前离线 cargo 缓存与
//! `Cargo.lock` 均无 `wasmi`（缓存仅有 `wasmtime` 41.0.4 / 48.0.7 / 50.0.1），
//! 因此当前使用离线可用的 `wasmtime` 48.0.7（Apache-2.0 WITH LLVM-exception）
//! 实现同一套内核态 ABI。切换到 `wasmi` 需联网补齐 crate 后替换运行时后端。
//!
//! 本 crate 直接在宿主进程内编译并实例化 `.wasm` 插件模块，不启动外部进程、不经过
//! IPC 帧协议；宿主函数供 WASM 读写方块工作区与提交区块生成结果，[`WasmPlugin`]
//! 实现内核 [`Plugin`] trait，并在 `on_register` 中把 [`WasmChunkSource`] 注册为
//! 主区块源（等价于原 `ChunkSource` 契约，支持多维度）。
//!
//! # 模块 ABI v1（核心模块，整数均为小端；导入模块名 [`ABI_IMPORT_MODULE`]）
//!
//! 必需导出：
//! - `memory`：线性内存；
//! - `qexed_generate_chunk(x: i32, z: i32) -> i32`：生成区块。返回 `0` 表示成功，
//!   非 `0` 表示失败；成功结果通过 [`HOST_CHUNK_OUTPUT_WRITE`] 写入宿主输出缓冲。
//!
//! 可选生命周期导出（签名均为 `() -> i32`，返回 `0` 成功；缺失则视为空操作）：
//! - `qexed_plugin_register`、`qexed_plugin_enable`、`qexed_plugin_disable`、
//!   `qexed_plugin_unload`。
//!
//! 宿主导入函数（`qexed` 模块）：
//! - [`HOST_BLOCK_GET`]`(x, y, z) -> i32`：读取当前区块工作区方块状态（未设置返回 `-1`）；
//! - [`HOST_BLOCK_SET`]`(x, y, z, state) -> i32`：写入方块状态，返回 `0` 成功或负错误码；
//! - [`HOST_CHUNK_OUTPUT_WRITE`]`(ptr, len) -> i32`：把 WASM 内存 `[ptr, ptr+len)` 追加到
//!   当前区块生成结果，返回 `0` 成功或负错误码（`-1` 内存越界，`-2` 超出输出上限）；
//! - [`HOST_SEED`]`() -> i64`：当前世界种子；
//! - [`HOST_DIMENSION_LEN`]`() -> i32`：当前维度 id 的 UTF-8 字节长度；
//! - [`HOST_DIMENSION_COPY`]`(ptr, len) -> i32`：把维度 id 复制到 WASM 内存（最多 `len`
//!   字节），返回实际复制字节数或 `-1` 越界；
//! - [`HOST_LOG`]`(level, ptr, len)`：通过 `log` 宏输出插件日志（`0` 错误 / `1` 警告 /
//!   `2` 信息 / 其他调试）。
//!
//! 约束：每个插件实例的线性内存受 [`WasmPluginConfig::max_memory_bytes`] 限制，单次
//! 调用消耗的 fuel 受 [`WasmPluginConfig::fuel_per_call`] 限制；区块工作区大小与单次
//! 输出字节数同样有上限，防止恶意/异常模块耗尽宿主资源。

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use qexed_kernel::{
    ChunkSource, EngineMode, KernelError, Plugin, PluginContext,
};
use qexed_sdk_core::CoreSdk;
use wasmtime::{
    Caller, Config, Engine, Instance, Linker, Memory, Module, Store, StoreLimits,
    StoreLimitsBuilder, TypedFunc,
};

/// 宿主函数导入模块名。
pub const ABI_IMPORT_MODULE: &str = "qexed";
/// 必需导出：线性内存。
pub const EXPORT_MEMORY: &str = "memory";
/// 必需导出：区块生成入口。
pub const EXPORT_GENERATE_CHUNK: &str = "qexed_generate_chunk";
/// 可选导出：生命周期 register。
pub const EXPORT_PLUGIN_REGISTER: &str = "qexed_plugin_register";
/// 可选导出：生命周期 enable。
pub const EXPORT_PLUGIN_ENABLE: &str = "qexed_plugin_enable";
/// 可选导出：生命周期 disable。
pub const EXPORT_PLUGIN_DISABLE: &str = "qexed_plugin_disable";
/// 可选导出：生命周期 unload。
pub const EXPORT_PLUGIN_UNLOAD: &str = "qexed_plugin_unload";

/// 宿主函数：读取当前区块工作区方块状态。
pub const HOST_BLOCK_GET: &str = "host_block_get";
/// 宿主函数：写入当前区块工作区方块状态。
pub const HOST_BLOCK_SET: &str = "host_block_set";
/// 宿主函数：提交区块生成结果字节。
pub const HOST_CHUNK_OUTPUT_WRITE: &str = "host_chunk_output_write";
/// 宿主函数：读取世界种子。
pub const HOST_SEED: &str = "host_seed";
/// 宿主函数：读取当前维度 id 的字节长度。
pub const HOST_DIMENSION_LEN: &str = "host_dimension_len";
/// 宿主函数：复制当前维度 id 到 WASM 内存。
pub const HOST_DIMENSION_COPY: &str = "host_dimension_copy";
/// 宿主函数：输出插件日志。
pub const HOST_LOG: &str = "host_log";

/// 默认世界种子（与服务器默认配置一致）。
pub const DEFAULT_SEED: i64 = 12345;
/// 默认维度 id。
pub const DEFAULT_DIMENSION: &str = "minecraft:overworld";
/// 世界种子环境变量名。
pub const ENV_SEED: &str = "QEXED_WORLD_SEED";
/// 维度环境变量名。
pub const ENV_DIMENSION: &str = "QEXED_WORLD_DIMENSION";
/// 单次 WASM 调用默认 fuel 上限。
pub const DEFAULT_FUEL_PER_CALL: u64 = 100_000_000;
/// 单实例默认线性内存上限（256 MiB）。
pub const DEFAULT_MAX_MEMORY_BYTES: usize = 256 * 1024 * 1024;
/// 单次区块生成结果默认字节上限（64 MiB）。
pub const DEFAULT_MAX_OUTPUT_BYTES: usize = 64 * 1024 * 1024;
/// 单次生成方块工作区默认条目上限。
pub const DEFAULT_MAX_BLOCK_ENTRIES: usize = 1_000_000;

/// WASM 插件实例配置。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WasmPluginConfig {
    /// 插件 id（用于日志与错误信息）。
    pub id: String,
    /// 传给插件宿主函数的世界种子。
    pub seed: i64,
    /// 默认维度 id（`generate_chunk` 旧接口使用）。
    pub dimension: String,
    /// 单次导出调用的 fuel 上限。
    pub fuel_per_call: u64,
    /// 单实例线性内存上限（字节）。
    pub max_memory_bytes: usize,
    /// 单次区块生成结果上限（字节）。
    pub max_output_bytes: usize,
    /// 单次生成方块工作区条目上限。
    pub max_block_entries: usize,
}

impl WasmPluginConfig {
    /// 使用默认值创建配置。
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            seed: DEFAULT_SEED,
            dimension: DEFAULT_DIMENSION.to_string(),
            fuel_per_call: DEFAULT_FUEL_PER_CALL,
            max_memory_bytes: DEFAULT_MAX_MEMORY_BYTES,
            max_output_bytes: DEFAULT_MAX_OUTPUT_BYTES,
            max_block_entries: DEFAULT_MAX_BLOCK_ENTRIES,
        }
    }

    /// 从宿主环境变量读取种子与维度（`QEXED_WORLD_SEED` / `QEXED_WORLD_DIMENSION`）。
    #[must_use]
    pub fn from_env(id: impl Into<String>) -> Self {
        let seed = std::env::var(ENV_SEED)
            .ok()
            .and_then(|value| value.trim().parse::<i64>().ok())
            .unwrap_or(DEFAULT_SEED);
        let dimension = std::env::var(ENV_DIMENSION)
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| DEFAULT_DIMENSION.to_string());
        Self {
            id: id.into(),
            seed,
            dimension,
            ..Self::default_limits()
        }
    }

    fn default_limits() -> Self {
        Self::new(String::new())
    }

    /// 设置世界种子。
    #[must_use]
    pub fn with_seed(mut self, seed: i64) -> Self {
        self.seed = seed;
        self
    }

    /// 设置默认维度 id。
    #[must_use]
    pub fn with_dimension(mut self, dimension: impl Into<String>) -> Self {
        self.dimension = dimension.into();
        self
    }

    /// 设置单次调用 fuel 上限。
    #[must_use]
    pub fn with_fuel_per_call(mut self, fuel: u64) -> Self {
        self.fuel_per_call = fuel.max(1);
        self
    }

    /// 设置单实例线性内存上限（字节）。
    #[must_use]
    pub fn with_max_memory_bytes(mut self, bytes: usize) -> Self {
        self.max_memory_bytes = bytes.max(64 * 1024);
        self
    }

    /// 设置单次输出字节上限。
    #[must_use]
    pub fn with_max_output_bytes(mut self, bytes: usize) -> Self {
        self.max_output_bytes = bytes;
        self
    }
}

struct WasmHostState {
    plugin_id: String,
    seed: i64,
    dimension: String,
    blocks: HashMap<(i32, i32, i32), u32>,
    max_block_entries: usize,
    output: Vec<u8>,
    max_output_bytes: usize,
    limits: StoreLimits,
}

impl WasmHostState {
    fn memory(caller: &mut Caller<'_, Self>) -> Option<Memory> {
        caller
            .get_export(EXPORT_MEMORY)
            .and_then(wasmtime::Extern::into_memory)
    }
}

struct WasmRuntime {
    store: Store<WasmHostState>,
    generate: TypedFunc<(i32, i32), i32>,
    register: Option<TypedFunc<(), i32>>,
    enable: Option<TypedFunc<(), i32>>,
    disable: Option<TypedFunc<(), i32>>,
    unload: Option<TypedFunc<(), i32>>,
    fuel_per_call: u64,
}

impl WasmRuntime {
    fn instantiate(config: &WasmPluginConfig, wasm: &[u8]) -> Result<Self, String> {
        let mut wasm_config = Config::new();
        wasm_config.consume_fuel(true);
        let engine = Engine::new(&wasm_config)
            .map_err(|err| format!("create wasm engine failed: {err}"))?;
        let module = Module::new(&engine, wasm)
            .map_err(|err| format!("compile wasm module failed: {err}"))?;

        let limits = StoreLimitsBuilder::new()
            .memory_size(config.max_memory_bytes)
            .build();
        let state = WasmHostState {
            plugin_id: config.id.clone(),
            seed: config.seed,
            dimension: config.dimension.clone(),
            blocks: HashMap::new(),
            max_block_entries: config.max_block_entries,
            output: Vec::new(),
            max_output_bytes: config.max_output_bytes,
            limits,
        };
        let mut store = Store::new(&engine, state);
        store.limiter(|state| &mut state.limits);
        store
            .set_fuel(config.fuel_per_call)
            .map_err(|err| format!("initialize wasm fuel failed: {err}"))?;

        let mut linker: Linker<WasmHostState> = Linker::new(&engine);
        // 方块工作区读取。
        linker
            .func_wrap(
                ABI_IMPORT_MODULE,
                HOST_BLOCK_GET,
                |caller: Caller<'_, WasmHostState>, x: i32, y: i32, z: i32| -> i32 {
                    caller
                        .data()
                        .blocks
                        .get(&(x, y, z))
                        .copied()
                        .map_or(-1, |state| state as i32)
                },
            )
            .map_err(|err| format!("define host function {HOST_BLOCK_GET} failed: {err}"))?;
        // 方块工作区写入（带条目上限）。
        linker
            .func_wrap(
                ABI_IMPORT_MODULE,
                HOST_BLOCK_SET,
                |mut caller: Caller<'_, WasmHostState>,
                 x: i32,
                 y: i32,
                 z: i32,
                 state: i32|
                 -> i32 {
                    let data = caller.data_mut();
                    let key = (x, y, z);
                    if !data.blocks.contains_key(&key) && data.blocks.len() >= data.max_block_entries
                    {
                        return -2;
                    }
                    data.blocks.insert(key, state as u32);
                    0
                },
            )
            .map_err(|err| format!("define host function {HOST_BLOCK_SET} failed: {err}"))?;
        // 区块生成结果提交。
        linker
            .func_wrap(
                ABI_IMPORT_MODULE,
                HOST_CHUNK_OUTPUT_WRITE,
                |mut caller: Caller<'_, WasmHostState>, ptr: i32, len: i32| -> i32 {
                    let (Ok(ptr), Ok(len)) = (usize::try_from(ptr), usize::try_from(len)) else {
                        return -1;
                    };
                    if len == 0 {
                        return 0;
                    }
                    let Some(memory) = WasmHostState::memory(&mut caller) else {
                        return -1;
                    };
                    let Some(new_len) = caller.data().output.len().checked_add(len) else {
                        return -2;
                    };
                    if new_len > caller.data().max_output_bytes {
                        return -2;
                    }
                    let mut buffer = vec![0u8; len];
                    if memory.read(&caller, ptr, &mut buffer).is_err() {
                        return -1;
                    }
                    caller.data_mut().output.extend_from_slice(&buffer);
                    0
                },
            )
            .map_err(|err| {
                format!("define host function {HOST_CHUNK_OUTPUT_WRITE} failed: {err}")
            })?;
        // 世界种子。
        linker
            .func_wrap(
                ABI_IMPORT_MODULE,
                HOST_SEED,
                |caller: Caller<'_, WasmHostState>| -> i64 { caller.data().seed },
            )
            .map_err(|err| format!("define host function {HOST_SEED} failed: {err}"))?;
        // 当前维度长度。
        linker
            .func_wrap(
                ABI_IMPORT_MODULE,
                HOST_DIMENSION_LEN,
                |caller: Caller<'_, WasmHostState>| -> i32 {
                    i32::try_from(caller.data().dimension.len()).unwrap_or(i32::MAX)
                },
            )
            .map_err(|err| format!("define host function {HOST_DIMENSION_LEN} failed: {err}"))?;
        // 当前维度复制到 WASM 内存。
        linker
            .func_wrap(
                ABI_IMPORT_MODULE,
                HOST_DIMENSION_COPY,
                |mut caller: Caller<'_, WasmHostState>, ptr: i32, len: i32| -> i32 {
                    let (Ok(ptr), Ok(len)) = (usize::try_from(ptr), usize::try_from(len)) else {
                        return -1;
                    };
                    let Some(memory) = WasmHostState::memory(&mut caller) else {
                        return -1;
                    };
                    let bytes = {
                        let dimension = caller.data().dimension.as_bytes();
                        let copy = len.min(dimension.len());
                        dimension[..copy].to_vec()
                    };
                    if bytes.is_empty() {
                        return 0;
                    }
                    if memory.write(&mut caller, ptr, &bytes).is_err() {
                        return -1;
                    }
                    i32::try_from(bytes.len()).unwrap_or(i32::MAX)
                },
            )
            .map_err(|err| {
                format!("define host function {HOST_DIMENSION_COPY} failed: {err}")
            })?;
        // 插件日志（经 log facade，不使用 stdout 打印宏）。
        linker
            .func_wrap(
                ABI_IMPORT_MODULE,
                HOST_LOG,
                |mut caller: Caller<'_, WasmHostState>, level: i32, ptr: i32, len: i32| {
                    let (Ok(ptr), Ok(len)) = (usize::try_from(ptr), usize::try_from(len)) else {
                        return;
                    };
                    if len == 0 {
                        return;
                    }
                    let Some(memory) = WasmHostState::memory(&mut caller) else {
                        return;
                    };
                    let mut buffer = vec![0u8; len];
                    if memory.read(&caller, ptr, &mut buffer).is_err() {
                        return;
                    }
                    let message = String::from_utf8_lossy(&buffer);
                    let plugin_id = caller.data().plugin_id.clone();
                    match level {
                        0 => log::error!(target: "qexed_wasm", "[wasm:{plugin_id}] {message}"),
                        1 => log::warn!(target: "qexed_wasm", "[wasm:{plugin_id}] {message}"),
                        2 => log::info!(target: "qexed_wasm", "[wasm:{plugin_id}] {message}"),
                        _ => log::debug!(target: "qexed_wasm", "[wasm:{plugin_id}] {message}"),
                    }
                },
            )
            .map_err(|err| format!("define host function {HOST_LOG} failed: {err}"))?;

        let instance = linker
            .instantiate(&mut store, &module)
            .map_err(|err| format!("instantiate wasm module failed: {err}"))?;
        validate_exports(&mut store, &instance, &config.id)?;

        let generate = instance
            .get_typed_func::<(i32, i32), i32>(&mut store, EXPORT_GENERATE_CHUNK)
            .map_err(|err| {
                format!(
                    "wasm plugin `{}` export `{EXPORT_GENERATE_CHUNK}` signature invalid: {err}",
                    config.id
                )
            })?;
        let optional = |instance: &Instance,
                        store: &mut Store<WasmHostState>,
                        name: &str|
         -> Result<Option<TypedFunc<(), i32>>, String> {
            let Some(func) = instance.get_func(&mut *store, name) else {
                return Ok(None);
            };
            let typed = func
                .typed::<(), i32>(&*store)
                .map_err(|err| format!("wasm plugin `{}` export `{name}` signature invalid: {err}", config.id))?;
            Ok(Some(typed))
        };
        let register = optional(&instance, &mut store, EXPORT_PLUGIN_REGISTER)?;
        let enable = optional(&instance, &mut store, EXPORT_PLUGIN_ENABLE)?;
        let disable = optional(&instance, &mut store, EXPORT_PLUGIN_DISABLE)?;
        let unload = optional(&instance, &mut store, EXPORT_PLUGIN_UNLOAD)?;

        Ok(Self {
            store,
            generate,
            register,
            enable,
            disable,
            unload,
            fuel_per_call: config.fuel_per_call,
        })
    }

    fn reset_fuel(&mut self) -> Result<(), String> {
        self.store
            .set_fuel(self.fuel_per_call)
            .map_err(|err| format!("reset wasm fuel failed: {err}"))
    }

    fn call_generate(&mut self, dimension: &str, x: i32, z: i32) -> Result<Vec<u8>, String> {
        {
            let data = self.store.data_mut();
            data.dimension.clear();
            data.dimension.push_str(dimension);
            data.blocks.clear();
            data.output.clear();
        }
        self.reset_fuel()?;
        let code = self
            .generate
            .call(&mut self.store, (x, z))
            .map_err(|err| format!("wasm generate_chunk trapped: {err}"))?;
        if code != 0 {
            return Err(format!("wasm generate_chunk returned error code {code}"));
        }
        Ok(self.store.data().output.clone())
    }

    fn call_lifecycle(&mut self, kind: LifecycleExport) -> Result<(), String> {
        self.reset_fuel()?;
        let (name, func) = match kind {
            LifecycleExport::Register => (EXPORT_PLUGIN_REGISTER, &self.register),
            LifecycleExport::Enable => (EXPORT_PLUGIN_ENABLE, &self.enable),
            LifecycleExport::Disable => (EXPORT_PLUGIN_DISABLE, &self.disable),
            LifecycleExport::Unload => (EXPORT_PLUGIN_UNLOAD, &self.unload),
        };
        let Some(func) = func else {
            return Ok(());
        };
        let code = func
            .call(&mut self.store, ())
            .map_err(|err| format!("wasm export `{name}` trapped: {err}"))?;
        if code != 0 {
            return Err(format!("wasm export `{name}` returned error code {code}"));
        }
        Ok(())
    }
}

fn validate_exports(
    store: &mut Store<WasmHostState>,
    instance: &Instance,
    id: &str,
) -> Result<(), String> {
    let has_memory = instance
        .get_export(&mut *store, EXPORT_MEMORY)
        .and_then(wasmtime::Extern::into_memory)
        .is_some();
    if !has_memory {
        return Err(format!(
            "wasm plugin `{id}` is missing required `{EXPORT_MEMORY}` export"
        ));
    }
    let has_generate = instance
        .get_func(&mut *store, EXPORT_GENERATE_CHUNK)
        .is_some();
    if !has_generate {
        return Err(format!(
            "wasm plugin `{id}` is missing required `{EXPORT_GENERATE_CHUNK}` export"
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LifecycleExport {
    Register,
    Enable,
    Disable,
    Unload,
}

/// 内核态 WASM 区块源：实现 [`ChunkSource`]，串行化对 WASM 实例的调用。
pub struct WasmChunkSource {
    id: String,
    default_dimension: String,
    runtime: Mutex<WasmRuntime>,
}

impl WasmChunkSource {
    /// 插件 id。
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    fn lock_runtime(&self) -> MutexGuard<'_, WasmRuntime> {
        self.runtime
            .lock()
            .unwrap_or_else(|err| err.into_inner())
    }

    fn call_lifecycle(&self, kind: LifecycleExport) -> Result<(), String> {
        self.lock_runtime()
            .call_lifecycle(kind)
            .map_err(|err| format!("wasm plugin `{}`: {err}", self.id))
    }
}

impl ChunkSource for WasmChunkSource {
    fn generate_chunk(&self, x: i32, z: i32) -> Result<Vec<u8>, String> {
        self.generate_chunk_in(&self.default_dimension, x, z)
    }

    fn generate_chunk_in(&self, dimension: &str, x: i32, z: i32) -> Result<Vec<u8>, String> {
        self.lock_runtime()
            .call_generate(dimension, x, z)
            .map_err(|err| format!("wasm plugin `{}` generate ({x}, {z}): {err}", self.id))
    }
}

/// 内核态 WASM 插件：实现 [`Plugin`]，`on_register` 时切换主区块源。
pub struct WasmPlugin {
    id: String,
    source: Arc<WasmChunkSource>,
}

impl WasmPlugin {
    /// 从 WASM 字节构造插件实例（立即编译并实例化模块）。
    pub fn new(config: WasmPluginConfig, wasm: &[u8]) -> Result<Self, String> {
        let id = config.id.clone();
        let default_dimension = config.dimension.clone();
        let runtime = WasmRuntime::instantiate(&config, wasm)
            .map_err(|err| format!("wasm plugin `{id}`: {err}"))?;
        let source = Arc::new(WasmChunkSource {
            id: id.clone(),
            default_dimension,
            runtime: Mutex::new(runtime),
        });
        Ok(Self { id, source })
    }

    /// 从 `.wasm` 文件构造插件实例。
    pub fn from_file(config: WasmPluginConfig, path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|err| {
            format!(
                "wasm plugin `{}` cannot read module {}: {err}",
                config.id,
                path.display()
            )
        })?;
        Self::new(config, &bytes)
    }

    /// 插件 id。
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// 共享区块源句柄（供测试/健康检查）。
    #[must_use]
    pub fn source(&self) -> Arc<WasmChunkSource> {
        self.source.clone()
    }
}

impl Plugin for WasmPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let id = ctx.id().clone();
        let core = ctx.require::<CoreSdk>()?;
        self.source
            .call_lifecycle(LifecycleExport::Register)
            .map_err(KernelError::Plugin)?;

        let source: Arc<dyn ChunkSource> = self.source.clone();
        core.switch_chunk(&id, source, EngineMode::Optimized);

        let cleanup_core = core.clone();
        let cleanup_id = id.clone();
        ctx.on_cleanup(move || {
            cleanup_core.remove_plugin(&cleanup_id);
        });
        Ok(())
    }

    fn on_enable(&mut self, _ctx: &mut PluginContext) -> Result<(), KernelError> {
        self.source
            .call_lifecycle(LifecycleExport::Enable)
            .map_err(KernelError::Plugin)
    }

    fn on_disable(&mut self, _ctx: &mut PluginContext) -> Result<(), KernelError> {
        let disable_result = self.source.call_lifecycle(LifecycleExport::Disable);
        let unload_result = self.source.call_lifecycle(LifecycleExport::Unload);
        match disable_result {
            Ok(()) => unload_result.map_err(KernelError::Plugin),
            Err(err) => Err(KernelError::Plugin(err)),
        }
    }

    fn on_unload(&mut self, _ctx: &mut PluginContext) -> Result<(), KernelError> {
        self.source
            .call_lifecycle(LifecycleExport::Unload)
            .map_err(KernelError::Plugin)
    }
}
