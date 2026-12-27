//! 插件管理器：发现 → 加载 → 依赖拓扑启用 → 钩子接入 → 退出清理。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use qexed_kernel::{KernelError, KernelShared, PluginHost, PluginId, PluginState, TickReport};
use qexed_sdk_core::CoreSdk;

use crate::hooks::HookRegistry;
use crate::loader::{LoadFailure, PluginCandidate, PluginLoader};

/// 一次加载/启用过程报告。
#[derive(Debug, Default, Clone)]
pub struct LoadReport {
    /// 发现的插件 id（去重后，按发现顺序）。
    pub discovered: Vec<PluginId>,
    /// 成功启用的插件 id（按依赖拓扑顺序）。
    pub enabled: Vec<PluginId>,
    /// 发现/加载/启用失败记录。
    pub failures: Vec<LoadFailure>,
}

impl LoadReport {
    /// 是否存在失败项。
    pub fn has_errors(&self) -> bool {
        !self.failures.is_empty()
    }

    /// 是否有插件被启用。
    pub fn has_enabled(&self) -> bool {
        !self.enabled.is_empty()
    }

    /// 插件是否成功启用。
    pub fn is_enabled(&self, id: &str) -> bool {
        self.enabled.iter().any(|plugin| plugin.as_str() == id)
    }
}

/// 插件管理器：持有内核宿主、钩子聚合表与加载器列表。
pub struct PluginManager {
    host: PluginHost,
    hooks: HookRegistry,
    core: CoreSdk,
    loaders: Vec<Box<dyn PluginLoader>>,
    report: LoadReport,
}

impl PluginManager {
    /// 创建管理器；`root` 为服务器根目录（插件目录默认为 `<root>/plugins`，
    /// 每插件数据/配置目录见 [`qexed_kernel::PluginPaths`]）。
    ///
    /// 同时把 [`HookRegistry`] 与 [`CoreSdk`] 注册为内核服务，插件在 `on_register` 中
    /// 可通过 `ctx.require::<HookRegistry>()` / `ctx.require::<CoreSdk>()` 取得。
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let host = PluginHost::new(root);
        let hooks = HookRegistry::new(host.shared().events().clone());
        let core = CoreSdk::new();
        // 服务注册失败仅可能是同类型重复提供（此处不可能），忽略返回值。
        let _ = host.shared().services().provide(Arc::new(hooks.clone()));
        let _ = host.shared().services().provide(Arc::new(core.clone()));
        let _ = host
            .shared()
            .services()
            .provide(core.server_version());
        Self {
            host,
            hooks,
            core,
            // 默认启用外部进程插件加载器与 T1 原生 cdylib 加载器：
            // 放入 `plugins/<dir>/plugin.toml` 即可插拔，无需修改服务端代码。
            loaders: vec![
                Box::new(crate::process::ProcessLoader::new()),
                Box::new(crate::native::NativeLoader::new()),
            ],
            report: LoadReport::default(),
        }
    }

    /// 追加加载器（按添加顺序发现）。
    pub fn add_loader(&mut self, loader: Box<dyn PluginLoader>) {
        self.loaders.push(loader);
    }

    /// 钩子聚合表（可交给 `Hand::bind_with_hooks`）。
    pub fn hooks(&self) -> HookRegistry {
        self.hooks.clone()
    }

    /// Core SDK 门面（已注册为内核服务）。
    pub fn core(&self) -> CoreSdk {
        self.core.clone()
    }

    /// 共享内核组件（服务注册表 / 事件总线 / 调度器）。
    pub fn shared(&self) -> Arc<KernelShared> {
        self.host.shared()
    }

    /// 驱动一次实时服务器 tick：运行全部阶段系统（按阶段顺序、批处理契约），
    /// 随后发布冷事件 [`qexed_kernel::TickEvent`]（`tick` 与系统 `ctx.tick` 一致）。
    ///
    /// 服务端实时循环（默认 20 TPS）调用；也可由测试或自定义 tick 循环驱动。
    /// 插件在 `on_register` 中经 `ctx.register_system` / `ctx.register_system_fn`
    /// 注册阶段系统，或 `ctx.subscribe_cold::<TickEvent, _>` 订阅每 tick 观测事件；
    /// 插件禁用/卸载时系统与订阅自动回滚。
    pub fn run_tick(&self) -> TickReport {
        self.shared().run_live_tick()
    }

    /// 已完成的 tick 数量。
    pub fn tick(&self) -> u64 {
        self.shared().scheduler_tick()
    }

    /// 插件宿主只读视图。
    pub fn host(&self) -> &PluginHost {
        &self.host
    }

    /// 插件宿主可变视图（运行期手动禁用/启用/重载）。
    pub fn host_mut(&mut self) -> &mut PluginHost {
        &mut self.host
    }

    /// 最近一次加载报告。
    pub fn report(&self) -> &LoadReport {
        &self.report
    }

    /// 从 `<root>/plugins` 发现、加载并启用插件。
    pub fn load_from_root(&mut self) -> &LoadReport {
        let plugins_dir = self.host.shared().root().join("plugins");
        self.load_all(&plugins_dir)
    }

    /// 从指定目录发现、加载并启用插件。
    ///
    /// 单个插件失败不影响其他插件：失败记录写入报告，独立插件继续启用。
    pub fn load_all(&mut self, plugins_dir: &Path) -> &LoadReport {
        self.report = LoadReport::default();

        // 1) 发现：汇总所有加载器的候选与失败。
        let mut candidates: Vec<PluginCandidate> = Vec::new();
        let mut seen: Vec<PluginId> = Vec::new();
        for loader in &self.loaders {
            let discovery = loader.discover(plugins_dir);
            self.report.failures.extend(discovery.failures);
            for candidate in discovery.candidates {
                let id = PluginId::new(candidate.manifest.id.clone());
                if seen.contains(&id) {
                    self.report.failures.push(
                        LoadFailure::new(format!("duplicate plugin id `{id}`"))
                            .with_plugin(id.0.clone())
                            .with_path_opt(candidate.dir.clone()),
                    );
                    continue;
                }
                seen.push(id.clone());
                self.report.discovered.push(id);
                candidates.push(candidate);
            }
        }
        candidates.sort_by(|a, b| a.manifest.id.cmp(&b.manifest.id));

        // 2) 加载并加入宿主。
        for candidate in &candidates {
            let id = PluginId::new(candidate.manifest.id.clone());
            let Some(loader) = self
                .loaders
                .iter()
                .find(|loader| loader.runtime() == candidate.manifest.runtime)
            else {
                self.report.failures.push(
                    LoadFailure::new(format!(
                        "no plugin loader for runtime {:?}",
                        candidate.manifest.runtime
                    ))
                    .with_plugin(id.0.clone())
                    .with_path_opt(candidate.dir.clone()),
                );
                continue;
            };
            let plugin = match loader.load(candidate) {
                Ok(plugin) => plugin,
                Err(err) => {
                    self.report.failures.push(
                        LoadFailure::new(err.to_string())
                            .with_plugin(id.0.clone())
                            .with_path_opt(candidate.dir.clone()),
                    );
                    continue;
                }
            };
            if let Err(err) = self.host.add_plugin(candidate.manifest.clone(), plugin) {
                self.report.failures.push(
                    LoadFailure::new(err.to_string())
                        .with_plugin(id.0.clone())
                        .with_path_opt(candidate.dir.clone()),
                );
            }
        }

        // 3) 按依赖拓扑顺序启用；单个失败不阻断独立插件。
        let order = match self.host.topological_order() {
            Ok(order) => order,
            Err(err) => {
                self.report
                    .failures
                    .push(LoadFailure::new(err.to_string()));
                // 拓扑不可用（缺依赖/环）：按 id 顺序尽力启用，依赖不满足者会单独失败。
                let mut ids = self.host.list();
                ids.sort();
                ids
            }
        };
        for id in order {
            if self.host.plugin_state(&id) == Some(PluginState::Enabled) {
                if !self.report.enabled.contains(&id) {
                    self.report.enabled.push(id);
                }
                continue;
            }
            match self.host.enable(&id) {
                Ok(()) => self.report.enabled.push(id),
                Err(err) => self
                    .report
                    .failures
                    .push(LoadFailure::new(err.to_string()).with_plugin(id.0.clone())),
            }
        }

        &self.report
    }

    /// 逆依赖拓扑顺序禁用并卸载全部插件，并清空钩子聚合表（退出清理使用）。
    pub fn shutdown(&mut self) -> Vec<(PluginId, KernelError)> {
        let errors = self.host.unload_all();
        // 正常情况下插件的 cleanup 已移除自身钩子；这里兜底清理残留（如卸载失败的插件）。
        self.hooks.clear();
        self.core.clear_runtime();
        errors
    }
}

/// 小型辅助：`Option` 路径写入失败记录。
trait WithPathOpt {
    fn with_path_opt(self, path: Option<PathBuf>) -> Self;
}

impl WithPathOpt for LoadFailure {
    fn with_path_opt(mut self, path: Option<PathBuf>) -> Self {
        self.path = path;
        self
    }
}
