//! 插件生命周期、上下文与宿主（依赖拓扑 + 状态机 + 失败回滚）。

use std::any::TypeId;
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::budget::PluginBudget;
use crate::error::KernelError;
use crate::event::{Event, EventBus, EventPriority, SubscriptionId};
use crate::manifest::PluginManifest;
use crate::paths::PluginPaths;
use crate::schedule::{
    Phase, Scheduler, System, SystemContext, SystemDescriptor, SystemId, TickReport,
};
use crate::service::ServiceRegistry;

/// 插件唯一标识（如 `acme.zombies`）。
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PluginId(pub String);

impl PluginId {
    /// 创建插件 id。
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// 字符串视图。
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PluginId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for PluginId {
    fn from(value: &str) -> Self {
        Self(value.to_string())
    }
}

impl From<String> for PluginId {
    fn from(value: String) -> Self {
        Self(value)
    }
}

/// 插件生命周期状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PluginState {
    /// 已发现/已加入宿主，尚未解析依赖。
    Discovered,
    /// 依赖已解析。
    Resolved,
    /// 已调用 `on_register`。
    Registered,
    /// 已启用。
    Enabled,
    /// 已禁用。
    Disabled,
    /// 生命周期某一步失败（可重试）。
    Failed,
}

/// 插件契约：T0 内置插件与后续动态插件统一实现此 trait。
///
/// 生命周期：`resolve → register → enable → [tick…] → disable → unload`；
/// `register` 失败或 `enable` 失败时宿主回滚已提供的服务并标记 [`PluginState::Failed`]。
pub trait Plugin: Send {
    /// 注册服务、系统、事件订阅、注册表条目（失败回滚）。
    fn on_register(&mut self, _ctx: &mut PluginContext) -> Result<(), KernelError> {
        Ok(())
    }

    /// 启用插件（依赖已启用）。
    fn on_enable(&mut self, _ctx: &mut PluginContext) -> Result<(), KernelError> {
        Ok(())
    }

    /// 禁用插件（所有依赖它的插件已先禁用）。
    fn on_disable(&mut self, _ctx: &mut PluginContext) -> Result<(), KernelError> {
        Ok(())
    }

    /// 卸载插件（禁用之后调用）。
    fn on_unload(&mut self, _ctx: &mut PluginContext) -> Result<(), KernelError> {
        Ok(())
    }
}

/// 内核共享组件：服务注册表、事件总线、调度器、服务器根目录。
pub struct KernelShared {
    services: ServiceRegistry,
    events: EventBus,
    scheduler: Mutex<Scheduler>,
    root: PathBuf,
}

impl KernelShared {
    /// 创建共享内核组件。
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            services: ServiceRegistry::new(),
            events: EventBus::new(),
            scheduler: Mutex::new(Scheduler::new()),
            root: root.into(),
        }
    }

    /// 服务注册表。
    pub fn services(&self) -> &ServiceRegistry {
        &self.services
    }

    /// 冷事件总线。
    pub fn events(&self) -> &EventBus {
        &self.events
    }

    /// 服务器根目录。
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 注册 tick 系统。
    pub fn register_system(
        &self,
        phase: Phase,
        descriptor: SystemDescriptor,
        system: Box<dyn System>,
    ) -> SystemId {
        self.lock_scheduler().register(phase, descriptor, system)
    }

    /// 以闭包注册 tick 系统。
    pub fn register_system_fn<F>(
        &self,
        phase: Phase,
        descriptor: SystemDescriptor,
        run: F,
    ) -> SystemId
    where
        F: FnMut(&mut SystemContext) + Send + 'static,
    {
        self.lock_scheduler().register_fn(phase, descriptor, run)
    }

    /// 注销 tick 系统（插件回滚使用）。
    pub fn unregister_system(&self, id: SystemId) -> bool {
        self.lock_scheduler().unregister(id)
    }

    /// 指定阶段系统数量。
    pub fn system_count(&self, phase: Phase) -> usize {
        self.lock_scheduler().system_count(phase)
    }

    /// 执行一次完整 tick。
    pub fn run_tick(&self, ctx: &mut SystemContext) -> TickReport {
        self.lock_scheduler().run_tick(ctx)
    }

    /// 已完成的 tick 数量（`run_tick` / `run_live_tick` 累加）。
    pub fn scheduler_tick(&self) -> u64 {
        self.lock_scheduler().tick()
    }

    /// 执行一次实时服务器 tick：运行调度器全部阶段，随后发布冷事件
    /// [`crate::events::TickEvent`]（携带本次 tick 编号）。
    ///
    /// 服务端实时循环（默认 20 TPS）每个 tick 调用一次；发布事件前已释放
    /// 调度器锁，订阅者不会与系统注册互相阻塞。空调度且无订阅时开销约亚微秒
    /// （对照 `qexed_bench empty-tick`）。
    pub fn run_live_tick(&self) -> TickReport {
        let report = {
            let mut scheduler = self.lock_scheduler();
            let mut ctx = SystemContext::new(scheduler.tick());
            scheduler.run_tick(&mut ctx)
        };
        let mut event = crate::events::TickEvent { tick: report.tick };
        self.events.publish(&mut event);
        report
    }

    fn lock_scheduler(&self) -> MutexGuard<'_, Scheduler> {
        self.scheduler.lock().unwrap_or_else(|err| err.into_inner())
    }
}

/// 插件上下文：生命周期回调中注册服务/系统/事件订阅并访问自身目录与预算。
///
/// 所有通过上下文注册的服务、系统、冷事件订阅与清理回调都会被宿主记录：
/// 插件启用失败、禁用或卸载时自动回滚，避免残留服务/系统/订阅。
pub struct PluginContext {
    id: PluginId,
    manifest: Arc<PluginManifest>,
    shared: Arc<KernelShared>,
    paths: PluginPaths,
    budget: Arc<Mutex<PluginBudget>>,
    provided: Vec<TypeId>,
    systems: Vec<SystemId>,
    subscriptions: Vec<SubscriptionId>,
    cleanups: Vec<Box<dyn FnOnce() + Send>>,
}

impl PluginContext {
    fn new(
        id: PluginId,
        manifest: Arc<PluginManifest>,
        shared: Arc<KernelShared>,
        budget: Arc<Mutex<PluginBudget>>,
    ) -> Self {
        let paths = PluginPaths::new(shared.root(), id.as_str());
        Self {
            id,
            manifest,
            shared,
            paths,
            budget,
            provided: Vec::new(),
            systems: Vec::new(),
            subscriptions: Vec::new(),
            cleanups: Vec::new(),
        }
    }

    /// 当前插件 id。
    pub fn id(&self) -> &PluginId {
        &self.id
    }

    /// 当前插件清单。
    pub fn manifest(&self) -> &PluginManifest {
        &self.manifest
    }

    /// 当前插件目录约定。
    pub fn paths(&self) -> &PluginPaths {
        &self.paths
    }

    /// 服务注册表。
    pub fn services(&self) -> &ServiceRegistry {
        &self.shared.services
    }

    /// 冷事件总线。
    pub fn events(&self) -> &EventBus {
        &self.shared.events
    }

    /// 本插件预算句柄。
    pub fn budget(&self) -> Arc<Mutex<PluginBudget>> {
        self.budget.clone()
    }

    /// 提供类型化服务（失败时由宿主回滚）。
    pub fn provide<T: ?Sized + Send + Sync + 'static>(
        &mut self,
        service: Arc<T>,
    ) -> Result<(), KernelError> {
        self.shared.services.provide(service)?;
        self.provided.push(ServiceRegistry::service_type_id::<T>());
        Ok(())
    }

    /// 取用类型化服务。
    pub fn require<T: ?Sized + Send + Sync + 'static>(&self) -> Result<Arc<T>, KernelError> {
        self.shared.services.require::<T>()
    }

    /// 订阅冷事件（失败/禁用时由宿主自动取消订阅）。
    pub fn subscribe_cold<E, F>(&mut self, priority: EventPriority, handler: F) -> SubscriptionId
    where
        E: Event,
        F: Fn(&mut E) + Send + Sync + 'static,
    {
        let id = self.shared.events.subscribe(priority, handler);
        self.subscriptions.push(id);
        id
    }

    /// 订阅核心定向推送给本插件的 [`crate::config_events::PluginConfigRead`]。
    ///
    /// 仅接收 `plugin_id` 等于本插件的事件；禁用/卸载/失败回滚时自动取消订阅。
    pub fn subscribe_config_read<F>(&mut self, handler: F) -> SubscriptionId
    where
        F: Fn(&mut crate::config_events::PluginConfigRead) + Send + Sync + 'static,
    {
        let id = self
            .shared
            .events
            .subscribe_for_plugin(self.id.as_str(), EventPriority::Normal, handler);
        self.subscriptions.push(id);
        id
    }

    /// 向核心发送 [`crate::config_events::PluginConfigSave`] 请求持久化本插件配置。
    ///
    /// `plugin_id` 由上下文强制为本插件，防止越权写其他插件配置；返回是否有核心宿主处理。
    pub fn send_config_save(&self, name: impl Into<String>, content: impl Into<String>) -> bool {
        let mut event = crate::config_events::PluginConfigSave {
            plugin_id: self.id.as_str().to_string(),
            name: name.into(),
            content: content.into(),
        };
        self.shared.events.publish(&mut event) > 0
    }

    /// 请求核心读取并定向推送本插件指定配置的 [`crate::config_events::PluginConfigRead`]。
    pub fn request_config_read(&self, name: &str) -> bool {
        let Ok(host) = self.require::<crate::config_host::PluginConfigHost>() else {
            return false;
        };
        host.publish_read(self.id.as_str(), name);
        true
    }

    /// 查询核心事件缓存中本插件已收到的配置 JSON。
    pub fn cached_config(&self, name: &str) -> Option<Option<String>> {
        self.require::<crate::config_host::PluginConfigHost>()
            .ok()
            .and_then(|host| host.cached(self.id.as_str(), name))
    }

    /// 注册 tick 系统（失败/禁用时由宿主自动注销）。
    pub fn register_system(
        &mut self,
        phase: Phase,
        descriptor: SystemDescriptor,
        system: Box<dyn System>,
    ) -> SystemId {
        let id = self.shared.register_system(phase, descriptor, system);
        self.systems.push(id);
        id
    }

    /// 以闭包注册 tick 系统（失败/禁用时由宿主自动注销）。
    pub fn register_system_fn<F>(
        &mut self,
        phase: Phase,
        descriptor: SystemDescriptor,
        run: F,
    ) -> SystemId
    where
        F: FnMut(&mut SystemContext) + Send + 'static,
    {
        let id = self.shared.register_system_fn(phase, descriptor, run);
        self.systems.push(id);
        id
    }

    /// 注册清理回调；插件失败/禁用/卸载时按注册顺序调用（用于自定义扩展点回滚，
    /// 例如从 `qexed_plugin::HookRegistry` 移除钩子）。
    pub fn on_cleanup<F>(&mut self, cleanup: F)
    where
        F: FnOnce() + Send + 'static,
    {
        self.cleanups.push(Box::new(cleanup));
    }
}

/// 生命周期回调期间通过 [`PluginContext`] 产生的注册项（用于失败/禁用/卸载回滚）。
#[derive(Default)]
struct Registrations {
    provided: Vec<TypeId>,
    systems: Vec<SystemId>,
    subscriptions: Vec<SubscriptionId>,
    cleanups: Vec<Box<dyn FnOnce() + Send>>,
}

impl Registrations {
    fn take_from(ctx: &mut PluginContext) -> Self {
        Self {
            provided: std::mem::take(&mut ctx.provided),
            systems: std::mem::take(&mut ctx.systems),
            subscriptions: std::mem::take(&mut ctx.subscriptions),
            cleanups: std::mem::take(&mut ctx.cleanups),
        }
    }

    /// 逆序执行清理回调，然后取消订阅、注销系统、移除服务。
    fn rollback(self, shared: &KernelShared) {
        for cleanup in self.cleanups.into_iter().rev() {
            cleanup();
        }
        for id in self.subscriptions {
            shared.events.unsubscribe(id);
        }
        for id in self.systems {
            shared.unregister_system(id);
        }
        for type_id in self.provided {
            shared.services.remove_by_type(type_id);
        }
    }
}

struct PluginEntry {
    manifest: Arc<PluginManifest>,
    plugin: Box<dyn Plugin>,
    state: PluginState,
    /// `on_register` 是否已成功执行且注册项当前生效（决定是否调用 `on_unload`、
    /// 以及禁用后重新启用时是否重新执行 `on_register`）。
    registered: bool,
    /// 当前生效的注册项。
    registrations: Registrations,
    budget: Arc<Mutex<PluginBudget>>,
}

/// 插件宿主：负责依赖拓扑、生命周期状态机、失败回滚与代际计数。
pub struct PluginHost {
    shared: Arc<KernelShared>,
    plugins: BTreeMap<PluginId, PluginEntry>,
    generation: u64,
}

impl PluginHost {
    /// 创建插件宿主（服务器根目录用于 [`PluginPaths`]）。
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            shared: Arc::new(KernelShared::new(root)),
            plugins: BTreeMap::new(),
            generation: 0,
        }
    }

    /// 共享内核组件。
    pub fn shared(&self) -> Arc<KernelShared> {
        self.shared.clone()
    }

    /// 生命周期代际（每次成功启用/禁用/卸载递增）。
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// 已加入宿主的插件列表（按 id 排序）。
    pub fn list(&self) -> Vec<PluginId> {
        self.plugins.keys().cloned().collect()
    }

    /// 插件状态。
    pub fn plugin_state(&self, id: &PluginId) -> Option<PluginState> {
        self.plugins.get(id).map(|entry| entry.state)
    }

    /// 插件清单。
    pub fn manifest(&self, id: &PluginId) -> Option<&PluginManifest> {
        self.plugins.get(id).map(|entry| entry.manifest.as_ref())
    }

    /// 加入插件（静态校验清单；不自动启用）。
    pub fn add_plugin(
        &mut self,
        manifest: PluginManifest,
        plugin: Box<dyn Plugin>,
    ) -> Result<PluginId, KernelError> {
        manifest.validate()?;
        let id = PluginId::new(manifest.id.clone());
        if self.plugins.contains_key(&id) {
            return Err(KernelError::PluginAlreadyRegistered(id.0));
        }
        let budget = Arc::new(Mutex::new(PluginBudget::new(
            manifest.capabilities.tick_budget_ms,
            manifest.capabilities.hot_event_budget,
        )));
        self.plugins.insert(
            id.clone(),
            PluginEntry {
                manifest: Arc::new(manifest),
                plugin,
                state: PluginState::Discovered,
                registered: false,
                registrations: Registrations::default(),
                budget,
            },
        );
        Ok(id)
    }

    /// 解析插件依赖（依赖必须已加入宿主）。
    pub fn resolve(&mut self, id: &PluginId) -> Result<(), KernelError> {
        let (state, deps) = {
            let entry = self
                .plugins
                .get(id)
                .ok_or_else(|| KernelError::PluginNotFound(id.0.clone()))?;
            (
                entry.state,
                entry
                    .manifest
                    .dependencies
                    .keys()
                    .cloned()
                    .collect::<Vec<_>>(),
            )
        };
        if state != PluginState::Discovered {
            return Ok(());
        }
        for dep in deps {
            let dep_id = PluginId::new(dep.clone());
            if !self.plugins.contains_key(&dep_id) {
                return Err(KernelError::DependencyNotFound {
                    plugin: id.0.clone(),
                    dependency: dep,
                });
            }
        }
        if let Some(entry) = self.plugins.get_mut(id) {
            entry.state = PluginState::Resolved;
        }
        Ok(())
    }

    /// 启用插件；要求所有依赖已启用。失败时回滚并标记 [`PluginState::Failed`]。
    pub fn enable(&mut self, id: &PluginId) -> Result<(), KernelError> {
        let shared = self.shared.clone();
        {
            let entry = self
                .plugins
                .get(id)
                .ok_or_else(|| KernelError::PluginNotFound(id.0.clone()))?;
            if entry.state == PluginState::Enabled {
                return Ok(());
            }
        }

        // 解析依赖存在性（Failed 状态允许重试）。
        let (state, manifest, budget) = {
            let entry = self
                .plugins
                .get(id)
                .ok_or_else(|| KernelError::PluginNotFound(id.0.clone()))?;
            (entry.state, entry.manifest.clone(), entry.budget.clone())
        };
        if state == PluginState::Failed || state == PluginState::Discovered {
            for dep in manifest.dependencies.keys() {
                if !self.plugins.contains_key(&PluginId::new(dep.clone())) {
                    return Err(KernelError::DependencyNotFound {
                        plugin: id.0.clone(),
                        dependency: dep.clone(),
                    });
                }
            }
            let entry = self.plugins.get_mut(id).unwrap();
            if entry.state == PluginState::Failed {
                entry.state = PluginState::Discovered;
                entry.registered = false;
            }
            if entry.state == PluginState::Discovered {
                entry.state = PluginState::Resolved;
            }
        }

        // 依赖必须已启用。
        let deps: Vec<String> = manifest.dependencies.keys().cloned().collect();
        for dep in deps {
            let dep_id = PluginId::new(dep.clone());
            let dep_state = self
                .plugins
                .get(&dep_id)
                .map(|entry| entry.state)
                .ok_or_else(|| KernelError::DependencyNotFound {
                    plugin: id.0.clone(),
                    dependency: dep.clone(),
                })?;
            if dep_state != PluginState::Enabled {
                return Err(KernelError::DependencyNotEnabled {
                    plugin: id.0.clone(),
                    dependency: dep,
                });
            }
        }

        let mut ctx = PluginContext::new(id.clone(), manifest, shared.clone(), budget);
        let entry = self
            .plugins
            .get_mut(id)
            .ok_or_else(|| KernelError::PluginNotFound(id.0.clone()))?;

        if !entry.registered {
            if let Err(err) = entry.plugin.on_register(&mut ctx) {
                Registrations::take_from(&mut ctx).rollback(&shared);
                entry.registered = false;
                entry.state = PluginState::Failed;
                return Err(err);
            }
            entry.registered = true;
            entry.state = PluginState::Registered;
        }

        if let Err(err) = entry.plugin.on_enable(&mut ctx) {
            let _ = entry.plugin.on_disable(&mut ctx);
            // 回滚本次 `on_register` 与 `on_enable` 期间的全部注册项。
            Registrations::take_from(&mut ctx).rollback(&shared);
            entry.registered = false;
            entry.state = PluginState::Failed;
            return Err(err);
        }

        entry.registrations = Registrations::take_from(&mut ctx);
        entry.state = PluginState::Enabled;
        self.generation += 1;
        Ok(())
    }

    /// 禁用插件；若仍有已启用的依赖方则拒绝（先禁用依赖者）。
    pub fn disable(&mut self, id: &PluginId) -> Result<(), KernelError> {
        let shared = self.shared.clone();
        let dependents: Vec<PluginId> = self
            .plugins
            .values()
            .filter(|entry| {
                entry.state == PluginState::Enabled
                    && entry.manifest.dependencies.contains_key(id.as_str())
            })
            .map(|entry| PluginId::new(entry.manifest.id.clone()))
            .collect();
        if let Some(dependent) = dependents.first() {
            return Err(KernelError::DependentPluginEnabled(dependent.0.clone()));
        }

        let entry = self
            .plugins
            .get_mut(id)
            .ok_or_else(|| KernelError::PluginNotFound(id.0.clone()))?;
        if entry.state != PluginState::Enabled {
            return Ok(());
        }
        let manifest = entry.manifest.clone();
        let budget = entry.budget.clone();
        let mut ctx = PluginContext::new(id.clone(), manifest, shared.clone(), budget);
        let result = entry.plugin.on_disable(&mut ctx);
        Registrations::take_from(&mut ctx).rollback(&shared);
        // 禁用后撤销注册项并重置 `registered`：重新启用时重新执行 `on_register`。
        std::mem::take(&mut entry.registrations).rollback(&shared);
        entry.registered = false;
        match result {
            Ok(()) => {
                entry.state = PluginState::Disabled;
                self.generation += 1;
                Ok(())
            }
            Err(err) => {
                entry.state = PluginState::Failed;
                Err(err)
            }
        }
    }

    /// 卸载插件（必要时先禁用）。
    pub fn unload(&mut self, id: &PluginId) -> Result<(), KernelError> {
        if self.plugin_state(id) == Some(PluginState::Enabled) {
            self.disable(id)?;
        }
        let shared = self.shared.clone();
        let entry = self
            .plugins
            .get_mut(id)
            .ok_or_else(|| KernelError::PluginNotFound(id.0.clone()))?;
        if entry.registered {
            let manifest = entry.manifest.clone();
            let budget = entry.budget.clone();
            let mut ctx = PluginContext::new(id.clone(), manifest, shared.clone(), budget);
            let result = entry.plugin.on_unload(&mut ctx);
            Registrations::take_from(&mut ctx).rollback(&shared);
            std::mem::take(&mut entry.registrations).rollback(&shared);
            entry.registered = false;
            result?;
        }
        self.plugins.remove(id);
        self.generation += 1;
        Ok(())
    }

    /// 计算依赖拓扑顺序（依赖在前）；未知依赖或环返回错误。
    pub fn topological_order(&self) -> Result<Vec<PluginId>, KernelError> {
        let mut state: HashMap<&PluginId, u8> = HashMap::new();
        let mut out = Vec::new();
        for id in self.plugins.keys() {
            visit(id, &self.plugins, &mut state, &mut out)?;
        }
        Ok(out)
    }

    /// 按依赖拓扑顺序启用全部插件。
    pub fn enable_all(&mut self) -> Result<Vec<PluginId>, KernelError> {
        let order = self.topological_order()?;
        for id in &order {
            self.enable(id)?;
        }
        Ok(order)
    }

    /// 按逆依赖拓扑顺序禁用全部已启用插件；返回失败项（退出清理使用）。
    pub fn disable_all(&mut self) -> Vec<(PluginId, KernelError)> {
        let mut order = self.topological_order().unwrap_or_else(|_| {
            let mut ids: Vec<PluginId> = self.plugins.keys().cloned().collect();
            ids.reverse();
            ids
        });
        order.reverse();
        let mut errors = Vec::new();
        for id in order {
            if self.plugin_state(&id) != Some(PluginState::Enabled) {
                continue;
            }
            if let Err(err) = self.disable(&id) {
                errors.push((id, err));
            }
        }
        errors
    }

    /// 按逆依赖拓扑顺序禁用并卸载全部插件；返回失败项（退出清理使用）。
    pub fn unload_all(&mut self) -> Vec<(PluginId, KernelError)> {
        let mut order = self.topological_order().unwrap_or_else(|_| {
            let mut ids: Vec<PluginId> = self.plugins.keys().cloned().collect();
            ids.reverse();
            ids
        });
        order.reverse();
        let mut errors = Vec::new();
        for id in order {
            if let Err(err) = self.unload(&id) {
                errors.push((id, err));
            }
        }
        errors
    }
}

fn visit<'a>(
    id: &'a PluginId,
    plugins: &'a BTreeMap<PluginId, PluginEntry>,
    state: &mut HashMap<&'a PluginId, u8>,
    out: &mut Vec<PluginId>,
) -> Result<(), KernelError> {
    match state.get(id).copied() {
        Some(2) => return Ok(()),
        Some(1) => return Err(KernelError::DependencyCycle(id.0.clone())),
        _ => {}
    }
    let entry = plugins
        .get(id)
        .ok_or_else(|| KernelError::PluginNotFound(id.0.clone()))?;
    state.insert(id, 1);
    for dep in entry.manifest.dependencies.keys() {
        let dep_id = PluginId::new(dep.clone());
        if !plugins.contains_key(&dep_id) {
            return Err(KernelError::DependencyNotFound {
                plugin: id.0.clone(),
                dependency: dep.clone(),
            });
        }
        // 通过 key 的稳定引用继续 DFS。
        let (dep_key, _) = plugins.get_key_value(&dep_id).unwrap();
        visit(dep_key, plugins, state, out)?;
    }
    state.insert(id, 2);
    out.push(id.clone());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::Capabilities;

    fn manifest(id: &str, deps: &[(&str, &str)]) -> PluginManifest {
        PluginManifest {
            id: id.to_string(),
            version: "1.0.0".to_string(),
            api: crate::manifest::KERNEL_API_VERSION.to_string(),
            runtime: crate::manifest::PluginRuntime::Static,
            entry: None,
            dependencies: deps
                .iter()
                .map(|(dep, version)| (dep.to_string(), version.to_string()))
                .collect(),
            provides: Default::default(),
            requires: Default::default(),
            capabilities: Capabilities::default(),
        }
    }

    struct Noop;
    impl Plugin for Noop {}

    #[test]
    fn topological_order_places_dependencies_first_and_detects_cycle() {
        let mut host = PluginHost::new(std::env::temp_dir());
        let base = host.add_plugin(manifest("base", &[]), Box::new(Noop)).unwrap();
        let mid = host
            .add_plugin(manifest("mid", &[("base", "^1")]), Box::new(Noop))
            .unwrap();
        let top = host
            .add_plugin(manifest("top", &[("mid", "^1")]), Box::new(Noop))
            .unwrap();
        assert_eq!(host.topological_order().unwrap(), vec![base.clone(), mid, top]);

        let mut cyclic = PluginHost::new(std::env::temp_dir());
        cyclic
            .add_plugin(manifest("a", &[("b", "^1")]), Box::new(Noop))
            .unwrap();
        cyclic
            .add_plugin(manifest("b", &[("a", "^1")]), Box::new(Noop))
            .unwrap();
        assert!(matches!(
            cyclic.topological_order(),
            Err(KernelError::DependencyCycle(_))
        ));
    }

    #[test]
    fn enable_requires_enabled_dependencies_and_disable_checks_dependents() {
        let mut host = PluginHost::new(std::env::temp_dir());
        let base = host.add_plugin(manifest("base", &[]), Box::new(Noop)).unwrap();
        let dependent = host
            .add_plugin(manifest("dep", &[("base", "^1")]), Box::new(Noop))
            .unwrap();
        assert!(matches!(
            host.enable(&dependent),
            Err(KernelError::DependencyNotEnabled { .. })
        ));
        let order = host.enable_all().unwrap();
        assert_eq!(order, vec![base.clone(), dependent.clone()]);
        assert_eq!(host.plugin_state(&base), Some(PluginState::Enabled));
        assert_eq!(host.plugin_state(&dependent), Some(PluginState::Enabled));
        assert!(matches!(
            host.disable(&base),
            Err(KernelError::DependentPluginEnabled(_))
        ));
        host.disable(&dependent).unwrap();
        host.disable(&base).unwrap();
        assert_eq!(host.plugin_state(&base), Some(PluginState::Disabled));
    }

    struct ProbeService;
    struct ProbeEvent;
    impl Event for ProbeEvent {}

    struct Registering {
        fail_enable: bool,
        register_calls: Arc<Mutex<u32>>,
        cleanup_calls: Arc<Mutex<u32>>,
    }

    impl Plugin for Registering {
        fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
            *self.register_calls.lock().unwrap() += 1;
            ctx.provide(Arc::new(ProbeService))?;
            ctx.subscribe_cold::<ProbeEvent, _>(EventPriority::Normal, |_| {});
            ctx.register_system_fn(
                Phase::PreTick,
                SystemDescriptor::new("probe"),
                |_| {},
            );
            let cleanup_calls = self.cleanup_calls.clone();
            ctx.on_cleanup(move || {
                *cleanup_calls.lock().unwrap() += 1;
            });
            Ok(())
        }

        fn on_enable(&mut self, _ctx: &mut PluginContext) -> Result<(), KernelError> {
            if self.fail_enable {
                return Err(KernelError::Plugin("enable failed".to_string()));
            }
            Ok(())
        }
    }

    #[test]
    fn failed_enable_rolls_back_services_systems_subscriptions_and_cleanups() {
        let register_calls = Arc::new(Mutex::new(0));
        let cleanup_calls = Arc::new(Mutex::new(0));
        let mut host = PluginHost::new(std::env::temp_dir());
        let id = host
            .add_plugin(
                manifest("rollback", &[]),
                Box::new(Registering {
                    fail_enable: true,
                    register_calls: register_calls.clone(),
                    cleanup_calls: cleanup_calls.clone(),
                }),
            )
            .unwrap();
        let shared = host.shared();
        assert!(host.enable(&id).is_err());
        assert_eq!(host.plugin_state(&id), Some(PluginState::Failed));
        assert!(shared.services().require::<ProbeService>().is_err());
        assert_eq!(shared.system_count(Phase::PreTick), 0);
        assert_eq!(shared.events().handler_count::<ProbeEvent>(), 0);
        assert_eq!(*cleanup_calls.lock().unwrap(), 1);

        // 重试：再次执行 on_register 并成功。
        let manifest = host.manifest(&id).cloned().unwrap();
        let retry_calls = Arc::new(Mutex::new(0));
        let retry_cleanup = Arc::new(Mutex::new(0));
        let mut retry_host = PluginHost::new(std::env::temp_dir());
        let retry_id = retry_host
            .add_plugin(
                manifest,
                Box::new(Registering {
                    fail_enable: false,
                    register_calls: retry_calls.clone(),
                    cleanup_calls: retry_cleanup.clone(),
                }),
            )
            .unwrap();
        retry_host.enable(&retry_id).unwrap();
        let retry_shared = retry_host.shared();
        assert_eq!(*retry_calls.lock().unwrap(), 1);
        assert!(retry_shared.services().require::<ProbeService>().is_ok());
        assert_eq!(retry_shared.system_count(Phase::PreTick), 1);
        assert_eq!(retry_shared.events().handler_count::<ProbeEvent>(), 1);

        // 禁用回滚全部注册项。
        retry_host.disable(&retry_id).unwrap();
        assert!(retry_shared.services().require::<ProbeService>().is_err());
        assert_eq!(retry_shared.system_count(Phase::PreTick), 0);
        assert_eq!(retry_shared.events().handler_count::<ProbeEvent>(), 0);
        assert_eq!(*retry_cleanup.lock().unwrap(), 1);

        // 重新启用重新执行 on_register。
        retry_host.enable(&retry_id).unwrap();
        assert_eq!(*retry_calls.lock().unwrap(), 2);
        assert!(retry_shared.services().require::<ProbeService>().is_ok());
        assert_eq!(retry_shared.system_count(Phase::PreTick), 1);

        // 卸载全部：逆依赖顺序清理并移除插件。
        let errors = retry_host.unload_all();
        assert!(errors.is_empty());
        assert!(retry_host.list().is_empty());
        assert!(retry_shared.services().require::<ProbeService>().is_err());
        assert_eq!(retry_shared.system_count(Phase::PreTick), 0);
        assert_eq!(*retry_cleanup.lock().unwrap(), 2);
    }

    #[test]
    fn disable_all_uses_reverse_dependency_order() {
        let mut host = PluginHost::new(std::env::temp_dir());
        let base = host.add_plugin(manifest("base", &[]), Box::new(Noop)).unwrap();
        let top = host
            .add_plugin(manifest("top", &[("base", "^1")]), Box::new(Noop))
            .unwrap();
        host.enable_all().unwrap();
        let errors = host.disable_all();
        assert!(errors.is_empty());
        assert_eq!(host.plugin_state(&base), Some(PluginState::Disabled));
        assert_eq!(host.plugin_state(&top), Some(PluginState::Disabled));
    }
}
