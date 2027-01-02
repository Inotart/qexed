//! 插件管理器：发现 → 加载 → 依赖拓扑启用 → 钩子接入 → 退出清理。

use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use qexed_kernel::config_host::PluginConfigHost;
use qexed_kernel::primary::{
    PrimaryConfig, PrimarySlots, candidates_from_manifests, resolve_primary,
};
use qexed_kernel::{KernelError, KernelShared, PluginHost, PluginId, PluginRuntime, PluginState, TickReport};
use qexed_sdk_core::CoreSdk;

use crate::hooks::HookRegistry;
use crate::loader::{DylibLoader, LoadFailure, PluginCandidate, PluginLoader, WasmLoader};

/// 一次加载/启用过程报告。
#[derive(Debug, Default, Clone)]
pub struct LoadReport {
    /// 发现的插件 id（去重后，按发现顺序）。
    pub discovered: Vec<PluginId>,
    /// 成功启用的插件 id（按依赖拓扑顺序）。
    pub enabled: Vec<PluginId>,
    /// 发现/加载/启用失败记录。
    pub failures: Vec<LoadFailure>,
    /// 单主接口选择结果（接口 ID → 主提供者插件 ID）。
    pub primaries: BTreeMap<String, String>,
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

/// 插件管理器：持有内核宿主、钩子聚合表、加载器列表与单主接口选择结果。
pub struct PluginManager {
    host: PluginHost,
    hooks: HookRegistry,
    core: CoreSdk,
    loaders: Vec<Box<dyn PluginLoader>>,
    slots: PrimarySlots,
    primary_config: PrimaryConfig,
    primaries: BTreeMap<String, String>,
    report: LoadReport,
    config_host: Arc<PluginConfigHost>,
}

impl PluginManager {
    /// 创建管理器；`root` 为服务器根目录（插件目录默认为 `<root>/plugins`，
    /// 每插件数据/配置目录见 [`qexed_kernel::PluginPaths`]）。
    ///
    /// 同时把 [`HookRegistry`] 与 [`CoreSdk`] 注册为内核服务，插件在 `on_register` 中
    /// 可通过 `ctx.require::<HookRegistry>()` / `ctx.require::<CoreSdk>()` 取得。
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        let host = PluginHost::new(root.clone());
        let hooks = HookRegistry::new(host.shared().events().clone());
        let core = CoreSdk::new();
        // 核心配置宿主：独占插件配置 I/O 与 TOML 解析，按 plugin_id 定向发布事件。
        let config_host = Arc::new(PluginConfigHost::new(
            root,
            host.shared().events().clone(),
        ));
        // 服务注册失败仅可能是同类型重复提供（此处不可能），忽略返回值。
        let _ = host.shared().services().provide(Arc::new(hooks.clone()));
        let _ = host.shared().services().provide(Arc::new(core.clone()));
        let _ = host.shared().services().provide(config_host.clone());
        let _ = host
            .shared()
            .services()
            .provide(core.server_version());
        Self {
            host,
            hooks,
            core,
            // 默认启用 T2 内核态 WASM 插件加载器、T1 原生 cdylib 加载器与 T1/D 动态库加载器：
            // 放入 `plugins/<dir>/plugin.toml` 即可插拔，无需修改服务端代码。
            loaders: vec![
                Box::new(WasmLoader::new()),
                Box::new(crate::native::NativeLoader::new()),
                Box::new(DylibLoader::new()),
            ],
            slots: PrimarySlots::default(),
            primary_config: PrimaryConfig::from_process(),
            primaries: BTreeMap::new(),
            report: LoadReport::default(),
            config_host,
        }
    }

    /// 单主接口槽集合（可扩展或替换默认槽）。
    pub fn slots(&self) -> &PrimarySlots {
        &self.slots
    }

    /// 单主接口槽集合可变视图。
    pub fn slots_mut(&mut self) -> &mut PrimarySlots {
        &mut self.slots
    }

    /// 单主接口选择配置（环境变量读取器、交互选择器、TTY 判断）。
    pub fn primary_config(&self) -> &PrimaryConfig {
        &self.primary_config
    }

    /// 替换单主接口选择配置（供主会话接线控制台或测试注入）。
    pub fn set_primary_config(&mut self, config: PrimaryConfig) {
        self.primary_config = config;
    }

    /// 查询接口当前的主提供者插件 id。
    #[must_use]
    pub fn primary_provider(&self, interface: &str) -> Option<&str> {
        self.primaries.get(interface).map(String::as_str)
    }

    /// 全部单主接口选择结果（接口 ID → 主提供者插件 ID）。
    #[must_use]
    pub fn primary_selections(&self) -> &BTreeMap<String, String> {
        &self.primaries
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

    /// 核心配置宿主（独占插件配置文件 I/O 与 TOML 解析）。
    pub fn config_host(&self) -> &Arc<PluginConfigHost> {
        &self.config_host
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
        self.load_all_with_io(plugins_dir, &mut std::io::sink(), &mut std::io::empty())
    }

    /// 同 [`Self::load_all`]，但允许注入交互提示的输出/输入通道（库内不直写 stdout/stderr）。
    pub fn load_all_with_io(
        &mut self,
        plugins_dir: &Path,
        output: &mut dyn Write,
        input: &mut dyn BufRead,
    ) -> &LoadReport {
        self.report = LoadReport::default();
        self.primaries.clear();
        self.config_host.attach();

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

        // 1.5) 单主接口选择：按已发现清单的 `provides` 收集候选，每个接口只登记一个主提供者。
        // 其余候选仍作为普通插件加载，不阻断其生命周期。
        for slot in self.slots.iter() {
            let candidate_ids =
                candidates_from_manifests(candidates.iter().map(|c| &c.manifest), &slot.interface);
            if candidate_ids.is_empty() {
                continue;
            }
            match resolve_primary(slot, &candidate_ids, &self.primary_config, output, input) {
                Ok(resolution) => {
                    for warning in &resolution.warnings {
                        log::warn!("{warning}");
                    }
                    self.report.primaries.insert(
                        resolution.choice.interface.clone(),
                        resolution.choice.provider.clone(),
                    );
                    self.primaries
                        .insert(resolution.choice.interface, resolution.choice.provider);
                }
                Err(err) => self.report.failures.push(LoadFailure::new(err.to_string())),
            }
        }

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
            // 原生插件在 `on_register` 阶段即读取配置事件缓存：先预发布本插件配置，
            // 让 `native.rs` 能在 `register` 前把核心解析后的规范化 JSON 注入实例。
            if self
                .host
                .manifest(&id)
                .is_some_and(|manifest| manifest.runtime == PluginRuntime::Native)
            {
                self.config_host.publish_plugin_configs(id.as_str());
            }
            match self.host.enable(&id) {
                Ok(()) => {
                    self.config_host.publish_plugin_configs(id.as_str());
                    self.report.enabled.push(id);
                }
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
        self.primaries.clear();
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
