//! 插件加载器抽象与 T0 静态加载器、T1 原生加载器、T1/D 动态库加载器、T2 内核态 WASM 加载器。
//!
//! - [`PluginLoader`]：按运行时分层（[`PluginRuntime`]）负责发现与实例化插件；
//! - [`StaticLoader`]：T0 静态 Rust 插件加载器，支持
//!   - 磁盘清单：`<plugins_dir>/<dir>/plugin.toml` + 按插件 id 注册的工厂；
//!   - 内建插件：清单内嵌于代码（[`StaticLoader::register_builtin`]），无需磁盘清单。
//! - [`NativeLoader`]（位于 [`crate::native`]）：T1 原生 `cdylib` 加载器；
//! - [`DylibLoader`]：T1/D 内核进程内动态库加载器，由 [`qexed_dylib_host`] 加载并支持安全卸载/热重载；
//! - [`WasmLoader`]：T2 内核态 WASM 加载器，由 [`qexed_wasm_host`] 在宿主进程内实例化。
//!
//! 发现阶段的清单解析/校验/缺失工厂等错误不会中断其他插件的加载，而是收集为
//! [`LoadFailure`] 供上层记录日志与展示。

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use qexed_dylib_host::{DylibEventHub, DylibPlugin};
use qexed_kernel::{KernelError, Plugin, PluginManifest, PluginRuntime};

/// 插件工厂：按需构造新的插件实例。
pub type PluginFactory = Arc<dyn Fn() -> Box<dyn Plugin> + Send + Sync>;

/// 候选插件来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginSource {
    /// 由 `plugins/<dir>/plugin.toml` 发现。
    Directory,
    /// 内建清单（代码内嵌）。
    Builtin,
}

/// 发现阶段的候选插件。
#[derive(Debug, Clone)]
pub struct PluginCandidate {
    /// 已解析并校验的清单。
    pub manifest: PluginManifest,
    /// 插件所在目录（磁盘清单为 `plugins/<dir>`；内建插件为 `None`）。
    pub dir: Option<PathBuf>,
    /// 来源。
    pub source: PluginSource,
}

/// 加载/发现失败记录（不致命，记录后继续加载其他插件）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadFailure {
    /// 关联插件 id（清单解析失败时可能未知）。
    pub plugin: Option<String>,
    /// 关联文件/目录。
    pub path: Option<PathBuf>,
    /// 失败描述。
    pub message: String,
}

impl LoadFailure {
    /// 构造失败记录。
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            plugin: None,
            path: None,
            message: message.into(),
        }
    }

    /// 设置插件 id。
    pub fn with_plugin(mut self, plugin: impl Into<String>) -> Self {
        self.plugin = Some(plugin.into());
        self
    }

    /// 设置关联路径。
    pub fn with_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.path = Some(path.into());
        self
    }
}

impl fmt::Display for LoadFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (&self.plugin, &self.path) {
            (Some(plugin), Some(path)) => {
                write!(f, "plugin `{plugin}` ({}): {}", path.display(), self.message)
            }
            (Some(plugin), None) => write!(f, "plugin `{plugin}`: {}", self.message),
            (None, Some(path)) => write!(f, "{}: {}", path.display(), self.message),
            (None, None) => f.write_str(&self.message),
        }
    }
}

impl std::error::Error for LoadFailure {}

/// 单个加载器的发现结果。
#[derive(Debug, Default)]
pub struct Discovery {
    /// 可加载候选。
    pub candidates: Vec<PluginCandidate>,
    /// 发现阶段错误。
    pub failures: Vec<LoadFailure>,
}

/// 插件加载器：按运行时分层发现与实例化插件。
pub trait PluginLoader: Send + Sync {
    /// 负责的运行时分层。
    fn runtime(&self) -> PluginRuntime;

    /// 扫描插件目录，返回该加载器负责的候选插件与错误。
    ///
    /// 目录不存在视为无磁盘插件（非错误）；其他运行时分层的清单应忽略。
    fn discover(&self, plugins_dir: &Path) -> Discovery;

    /// 按候选清单构造插件实例。
    fn load(&self, candidate: &PluginCandidate) -> Result<Box<dyn Plugin>, KernelError>;
}

/// T0 静态插件加载器。
#[derive(Default)]
pub struct StaticLoader {
    factories: RwLock<HashMap<String, PluginFactory>>,
    builtins: RwLock<Vec<PluginManifest>>,
}

impl StaticLoader {
    /// 创建空加载器。
    pub fn new() -> Self {
        Self::default()
    }

    /// 为磁盘清单插件注册工厂（按 `plugin.toml` 中的 `id` 匹配）。
    pub fn register<F>(&self, id: impl Into<String>, factory: F) -> &Self
    where
        F: Fn() -> Box<dyn Plugin> + Send + Sync + 'static,
    {
        self.factories
            .write()
            .unwrap_or_else(|err| err.into_inner())
            .insert(id.into(), Arc::new(factory));
        self
    }

    /// 注册内建插件：清单内嵌于代码，无需磁盘 `plugin.toml`。
    pub fn register_builtin<F>(
        &self,
        manifest: PluginManifest,
        factory: F,
    ) -> Result<&Self, KernelError>
    where
        F: Fn() -> Box<dyn Plugin> + Send + Sync + 'static,
    {
        manifest.validate()?;
        self.factories
            .write()
            .unwrap_or_else(|err| err.into_inner())
            .insert(manifest.id.clone(), Arc::new(factory));
        self.builtins
            .write()
            .unwrap_or_else(|err| err.into_inner())
            .push(manifest);
        Ok(self)
    }

    /// 已注册工厂数量（含内建插件）。
    pub fn factory_count(&self) -> usize {
        self.factories
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .len()
    }

    /// 内建清单列表。
    pub fn builtin_manifests(&self) -> Vec<PluginManifest> {
        self.builtins
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .clone()
    }
}

impl PluginLoader for StaticLoader {
    fn runtime(&self) -> PluginRuntime {
        PluginRuntime::Static
    }

    fn discover(&self, plugins_dir: &Path) -> Discovery {
        let mut discovery = Discovery::default();

        // 1) 内建插件候选。
        for manifest in self.builtin_manifests() {
            discovery.candidates.push(PluginCandidate {
                manifest,
                dir: None,
                source: PluginSource::Builtin,
            });
        }

        // 2) 磁盘目录：`plugins/<dir>/plugin.toml`。
        let read_dir = match std::fs::read_dir(plugins_dir) {
            Ok(read_dir) => read_dir,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return discovery,
            Err(err) => {
                discovery.failures.push(
                    LoadFailure::new(format!("cannot read plugins directory: {err}"))
                        .with_path(plugins_dir),
                );
                return discovery;
            }
        };
        let mut dirs: Vec<PathBuf> = read_dir
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .collect();
        dirs.sort();

        for dir in dirs {
            if !dir.is_dir() {
                continue;
            }
            let manifest_path = dir.join("plugin.toml");
            if !manifest_path.is_file() {
                continue;
            }
            let text = match std::fs::read_to_string(&manifest_path) {
                Ok(text) => text,
                Err(err) => {
                    discovery.failures.push(
                        LoadFailure::new(format!("cannot read manifest: {err}"))
                            .with_path(&manifest_path),
                    );
                    continue;
                }
            };
            let manifest = match PluginManifest::parse_toml(&text) {
                Ok(manifest) => manifest,
                Err(err) => {
                    // `runtime = "native"` / `"dylib"` / `"wasm"` 的清单由对应加载器解析并报错，避免重复记录。
                    if !raw_declares_runtime(&text, "native")
                        && !raw_declares_runtime(&text, "dylib")
                        && !raw_declares_runtime(&text, "wasm")
                    {
                        discovery.failures.push(
                            LoadFailure::new(err.to_string()).with_path(&manifest_path),
                        );
                    }
                    continue;
                }
            };
            if manifest.runtime != PluginRuntime::Static {
                // 其他运行时分层由对应加载器负责。
                continue;
            }
            if discovery
                .candidates
                .iter()
                .any(|candidate| candidate.manifest.id == manifest.id)
            {
                discovery.failures.push(
                    LoadFailure::new(format!("duplicate plugin id `{}`", manifest.id))
                        .with_plugin(manifest.id.clone())
                        .with_path(&manifest_path),
                );
                continue;
            }
            let has_factory = self
                .factories
                .read()
                .unwrap_or_else(|err| err.into_inner())
                .contains_key(&manifest.id);
            if !has_factory {
                discovery.failures.push(
                    LoadFailure::new(format!(
                        "no static plugin factory registered for `{}`",
                        manifest.id
                    ))
                    .with_plugin(manifest.id.clone())
                    .with_path(&manifest_path),
                );
                continue;
            }
            discovery.candidates.push(PluginCandidate {
                manifest,
                dir: Some(dir),
                source: PluginSource::Directory,
            });
        }

        discovery
    }

    fn load(&self, candidate: &PluginCandidate) -> Result<Box<dyn Plugin>, KernelError> {
        let factory = self
            .factories
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .get(&candidate.manifest.id)
            .cloned()
            .ok_or_else(|| {
                KernelError::Loader(format!(
                    "no static plugin factory registered for `{}`",
                    candidate.manifest.id
                ))
            })?;
        Ok(factory())
    }
}

/// 粗略判断原始 TOML 是否声明了指定 `runtime`，供各加载器去重错误报告。
pub(crate) fn raw_declares_runtime(text: &str, runtime: &str) -> bool {
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() != "runtime" {
            continue;
        }
        if value.trim().trim_matches('"').trim_matches('\'').trim() == runtime {
            return true;
        }
    }
    false
}

/// T2 内核态 WASM 插件加载器（`runtime = "wasm"`，默认注册于 [`crate::PluginManager::new`]）。
///
/// 清单 `entry` 指向 `.wasm` 模块文件（相对插件目录或绝对路径），由
/// [`qexed_wasm_host::WasmPlugin`] 在内核进程内直接编译实例化，不经过 IPC 进程桥。
#[derive(Debug, Default)]
pub struct WasmLoader;

impl WasmLoader {
    /// 创建加载器。
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl PluginLoader for WasmLoader {
    fn runtime(&self) -> PluginRuntime {
        PluginRuntime::Wasm
    }

    fn discover(&self, plugins_dir: &Path) -> Discovery {
        let mut discovery = Discovery::default();
        let read_dir = match std::fs::read_dir(plugins_dir) {
            Ok(read_dir) => read_dir,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return discovery,
            Err(err) => {
                discovery.failures.push(
                    LoadFailure::new(format!("cannot read plugins directory: {err}"))
                        .with_path(plugins_dir),
                );
                return discovery;
            }
        };
        let mut dirs: Vec<PathBuf> = read_dir
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.is_dir())
            .collect();
        dirs.sort();

        for dir in dirs {
            let manifest_path = dir.join("plugin.toml");
            if !manifest_path.is_file() {
                continue;
            }
            let text = match std::fs::read_to_string(&manifest_path) {
                Ok(text) => text,
                Err(err) => {
                    discovery.failures.push(
                        LoadFailure::new(format!("cannot read manifest: {err}"))
                            .with_path(&manifest_path),
                    );
                    continue;
                }
            };
            if !raw_declares_runtime(&text, "wasm") {
                continue;
            }
            let manifest = match PluginManifest::parse_toml(&text) {
                Ok(manifest) => manifest,
                Err(err) => {
                    discovery
                        .failures
                        .push(LoadFailure::new(err.to_string()).with_path(&manifest_path));
                    continue;
                }
            };
            if manifest.runtime != PluginRuntime::Wasm {
                continue;
            }
            discovery.candidates.push(PluginCandidate {
                manifest,
                dir: Some(dir),
                source: PluginSource::Directory,
            });
        }
        discovery
    }

    fn load(&self, candidate: &PluginCandidate) -> Result<Box<dyn Plugin>, KernelError> {
        let dir = candidate.dir.as_deref().ok_or_else(|| {
            KernelError::Loader(format!(
                "wasm plugin `{}` has no directory",
                candidate.manifest.id
            ))
        })?;
        let entry = candidate
            .manifest
            .entry
            .as_deref()
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
            .ok_or_else(|| KernelError::InvalidManifest("wasm plugin missing entry".into()))?;
        let entry_path = Path::new(entry);
        let module_path = if entry_path.is_absolute() {
            entry_path.to_path_buf()
        } else {
            dir.join(entry_path)
        };
        if !module_path.is_file() {
            return Err(KernelError::Loader(format!(
                "wasm plugin `{}` module not found: {}",
                candidate.manifest.id,
                module_path.display()
            )));
        }
        let config = qexed_wasm_host::WasmPluginConfig::from_env(candidate.manifest.id.clone());
        let plugin = qexed_wasm_host::WasmPlugin::from_file(config, &module_path)
            .map_err(KernelError::Plugin)?;
        Ok(Box::new(plugin))
    }
}

/// T1/D 内核进程内动态库插件加载器（`runtime = "dylib"`，默认注册于 [`crate::PluginManager::new`]）。
///
/// 清单 `entry` 指向 `.dll`/`.so`/`.dylib`（相对插件目录或绝对路径），经
/// [`qexed_dylib_host::resolve_library_candidates`] 校验目录隔离后，由
/// [`qexed_dylib_host::DylibPlugin::from_file`] 按 MIT T1 ABI v1 加载；
/// 插件在 `on_register` 中通过 `CoreSdk` 注册 [`qexed_sdk_core::RemoteService`]，
/// 并自动绑定到 [`DylibEventHub`] 以支持多消费者事件扇出。
#[derive(Default)]
pub struct DylibLoader {
    event_hub: DylibEventHub,
    bridge: Option<Arc<dyn qexed_dylib_host::HostBridge>>,
}

impl DylibLoader {
    /// 创建加载器（附带独立的事件枢纽）。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 注入自定义宿主业务桥接（默认 `None` 时由插件在 `on_register` 装配 `CoreSdkBridge`）。
    #[must_use]
    pub fn with_bridge(mut self, bridge: Arc<dyn qexed_dylib_host::HostBridge>) -> Self {
        self.bridge = Some(bridge);
        self
    }

    /// 当前加载器持有的多消费者事件枢纽，可注册为 `qexed.play.events` 远程服务。
    #[must_use]
    pub fn event_hub(&self) -> DylibEventHub {
        self.event_hub.clone()
    }

    /// 按候选清单校验并加载动态库，返回具体 [`DylibPlugin`] 类型
    /// （供需要 `health_check` / `dispatch_event` / `entity_behavior` 的宿主与测试使用）。
    pub fn load_dylib(&self, candidate: &PluginCandidate) -> Result<DylibPlugin, KernelError> {
        let id = qexed_kernel::PluginId::new(candidate.manifest.id.clone());
        let dir = candidate.dir.as_deref().ok_or_else(|| {
            KernelError::Loader(format!("dylib plugin `{id}` has no directory"))
        })?;
        let entry = candidate
            .manifest
            .entry
            .as_deref()
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
            .ok_or_else(|| {
                KernelError::Loader(format!(
                    "dylib plugin `{id}` missing `entry` in plugin.toml"
                ))
            })?;
        let paths = qexed_dylib_host::resolve_library_candidates(Path::new(entry), dir)
            .map_err(|err| {
                KernelError::Loader(format!(
                    "dylib plugin `{id}` invalid entry `{entry}`: {err}"
                ))
            })?;
        // `<root>/plugins/<dir>` → root 用于 `<root>/plugins/<id>/config` 的隔离路径。
        let root = dir.parent().and_then(Path::parent).unwrap_or(dir);
        let mut config = qexed_dylib_host::DylibPluginConfig::new(id.clone(), root)
            .with_capabilities(candidate.manifest.capabilities.clone())
            .with_event_hub(self.event_hub.clone());
        if let Some(bridge) = &self.bridge {
            config = config.with_bridge(bridge.clone());
        }
        let mut last_error = None;
        for path in paths {
            match qexed_dylib_host::DylibPlugin::from_file(config.clone(), &path) {
                Ok(plugin) => return Ok(plugin),
                Err(err) => last_error = Some(format!("{}: {err}", path.display())),
            }
        }
        Err(KernelError::Loader(format!(
            "dylib plugin `{id}` cannot load entry `{entry}`: {}",
            last_error.unwrap_or_else(|| "no matching dynamic library".to_string())
        )))
    }
}

impl PluginLoader for DylibLoader {
    fn runtime(&self) -> PluginRuntime {
        PluginRuntime::Dylib
    }

    fn discover(&self, plugins_dir: &Path) -> Discovery {
        let mut discovery = Discovery::default();
        let read_dir = match std::fs::read_dir(plugins_dir) {
            Ok(read_dir) => read_dir,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return discovery,
            Err(err) => {
                discovery.failures.push(
                    LoadFailure::new(format!("cannot read plugins directory: {err}"))
                        .with_path(plugins_dir),
                );
                return discovery;
            }
        };
        let mut dirs: Vec<PathBuf> = read_dir
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.is_dir())
            .collect();
        dirs.sort();

        for dir in dirs {
            let manifest_path = dir.join("plugin.toml");
            if !manifest_path.is_file() {
                continue;
            }
            let text = match std::fs::read_to_string(&manifest_path) {
                Ok(text) => text,
                Err(err) => {
                    discovery.failures.push(
                        LoadFailure::new(format!("cannot read manifest: {err}"))
                            .with_path(&manifest_path),
                    );
                    continue;
                }
            };
            if !raw_declares_runtime(&text, "dylib") {
                continue;
            }
            let manifest = match PluginManifest::parse_toml(&text) {
                Ok(manifest) => manifest,
                Err(err) => {
                    discovery
                        .failures
                        .push(LoadFailure::new(err.to_string()).with_path(&manifest_path));
                    continue;
                }
            };
            if manifest.runtime != PluginRuntime::Dylib {
                continue;
            }
            discovery.candidates.push(PluginCandidate {
                manifest,
                dir: Some(dir),
                source: PluginSource::Directory,
            });
        }
        discovery
    }

    fn load(&self, candidate: &PluginCandidate) -> Result<Box<dyn Plugin>, KernelError> {
        Ok(Box::new(self.load_dylib(candidate)?))
    }
}
