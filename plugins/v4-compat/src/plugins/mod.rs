use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, RwLock, Weak, atomic::Ordering},
};

use serde::{Serialize, de::DeserializeOwned};
use wasmtime::Engine;

mod economy;
mod event;
mod files;
pub(crate) mod host;
mod instance;
pub mod sandbox;
mod structured_storage;

pub use sandbox::{Capabilities, Capability, SandboxConfig};

pub use qexed_plugin_api::{
    AdvancementGrantQuery, AdvancementGrantResponse, BedrockFormResponsePayload, BlockDropPosition,
    BlockDropQuery, BlockDropResponse, BlockStepPayload, BlockStepPosition, ClickDetectedPayload,
    CraftItemQuery, CraftItemResponse, CraftingRecipeQuery, CraftingRecipeResponse,
    CustomEntityDefinition, CustomEntityRegistryResponse, EnchantingOption, EnchantingQuery,
    EnchantingResponse, EntityAiEntityPayload, EntityAiOperation, EntityAiPlayerPayload,
    EntityAiTickQuery, EntityAiTickResponse, FurnaceRecipeQuery, FurnaceRecipeResponse,
    FurnaceTickPayload, ItemDurabilityQuery, ItemDurabilityResponse, ItemEnchantment,
    ItemStackPayload, MiningSpeedQuery, MiningSpeedResponse, NpcEntityPayload, NpcInteractPayload,
    NpcMutationOp, NpcMutationQuery, NpcMutationResponse, PlaceholderContext, PlaceholderQuery,
    PlaceholderReplacement, PlaceholderResponse, PlayerAction, PlayerAttackQuery,
    PlayerAttackResponse, PlayerBlockInteractPayload, PlayerClientPayload, PlayerDeathQuery,
    PlayerDeathResponse, PlayerInputPayload, PlayerInputState, PlayerItemPickupQuery,
    PlayerItemPickupResponse, PlayerMovePayload, PlayerOxygenTickQuery, PlayerOxygenTickResponse,
    PlayerPayloadOwned, PlayerTickPayload, PlayerUseItemPayload, PluginCommandDefinition,
    PluginCommandQuery, PluginCommandResponse, PluginEnchantment, PotionEffectTickQuery,
    PotionEffectTickResponse, ProjectileHitPlayerPayload, ProxyConnectResultPayload, SoundPayload,
    SoundResponse,
};

use event::PluginEvent;
use files::{PLUGIN_DIR, plugin_files};
use instance::PluginInstance;
use qexed_plugin_api::{ChunkPayload, ConfigReloadPayload, LanguagePayload};

use crate::players::{
    DroppedItemEntity, EntityPosition, OnlinePlayer, player_input_state, player_payload,
    player_payload_owned, player_position_payload,
};

#[derive(Debug, Clone, Default)]
pub struct PlayerBlockHitPayload {
    pub sequence: i32,
    pub face: String,
    pub face_id: i32,
    pub cursor_x: f32,
    pub cursor_y: f32,
    pub cursor_z: f32,
    pub inside_block: bool,
    pub world_border_hit: bool,
}

/// 事件兴趣索引与派发统计快照。
///
/// `candidate_plugins` 为旧实现逐插件遍历的候选数，`selected_subscribers`
/// 为按 `supports_event` 缓存后实际检查的订阅者数。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DispatchStats {
    pub event_dispatches: u64,
    pub candidate_plugins: u64,
    pub selected_subscribers: u64,
    pub plugin_errors: u64,
    pub capability_denials: u64,
    pub reloads: u64,
    pub reload_failures: u64,
}

/// 热重载结果摘要。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReloadReport {
    pub changed: bool,
    pub loaded: usize,
    pub preserved: usize,
    pub removed: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FileStamp {
    len: u64,
    modified: Option<std::time::SystemTime>,
}

#[derive(Default)]
struct PluginRegistry {
    plugins: Vec<Arc<Mutex<PluginInstance>>>,
    /// 按 `supports_event` 缓存每个 `PluginEvent` 的订阅者在 `plugins` 中的下标。
    subscribers: HashMap<PluginEvent, Vec<usize>>,
}

impl PluginRegistry {
    fn from_instances(instances: Vec<Arc<Mutex<PluginInstance>>>) -> Self {
        let mut subscribers: HashMap<PluginEvent, Vec<usize>> = HashMap::new();
        for (index, plugin) in instances.iter().enumerate() {
            let Ok(plugin) = plugin.lock() else {
                continue;
            };
            for &event in plugin.supported_events() {
                subscribers.entry(event).or_default().push(index);
            }
        }
        Self {
            plugins: instances,
            subscribers,
        }
    }

    fn subscribers(&self, event: PluginEvent) -> &[usize] {
        self.subscribers
            .get(&event)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }
}

pub struct PluginManager {
    registry: Arc<RwLock<Option<Arc<PluginRegistry>>>>,
    initialized: Mutex<bool>,
    path: std::path::PathBuf,
    sandbox: SandboxConfig,
    services: Arc<host::PluginHostServices>,
    bridge_state: Arc<crate::bridge::BridgeState>,
    file_stamps: Mutex<Option<HashMap<PathBuf, FileStamp>>>,
}

impl PluginManager {
    pub fn load_default() -> Self {
        Self::from_dir(PLUGIN_DIR)
    }

    pub fn from_dir(path: impl AsRef<Path>) -> Self {
        Self::with_sandbox(path, SandboxConfig::from_env())
    }

    /// 以显式沙箱配置创建管理器（用于自定义 fuel/epoch/能力白名单与测试）。
    pub fn with_sandbox(path: impl AsRef<Path>, sandbox: SandboxConfig) -> Self {
        let registry = Arc::new(RwLock::new(None));
        let services = Arc::new(host::PluginHostServices::default());
        services.set_plugin_api(Arc::new(PluginApiRouter {
            registry: Arc::downgrade(&registry),
        }));
        Self {
            registry,
            initialized: Mutex::new(false),
            path: path.as_ref().to_path_buf(),
            sandbox,
            services,
            bridge_state: Arc::new(crate::bridge::BridgeState::default()),
            file_stamps: Mutex::new(None),
        }
    }

    /// 进程插件生命周期内共享的桥接状态（世界编辑/实体控制排队，跨批持久化）。
    pub fn bridge_state(&self) -> Arc<crate::bridge::BridgeState> {
        self.bridge_state.clone()
    }

    pub fn sandbox(&self) -> &SandboxConfig {
        &self.sandbox
    }

    /// 事件派发与沙箱门禁的可观测统计快照。
    pub fn stats(&self) -> DispatchStats {
        let counters = self.services.counters();
        DispatchStats {
            event_dispatches: counters.event_dispatches.load(Ordering::Relaxed),
            candidate_plugins: counters.candidate_plugins.load(Ordering::Relaxed),
            selected_subscribers: counters.selected_subscribers.load(Ordering::Relaxed),
            plugin_errors: counters.plugin_errors.load(Ordering::Relaxed),
            capability_denials: counters.capability_denials.load(Ordering::Relaxed),
            reloads: counters.reloads.load(Ordering::Relaxed),
            reload_failures: counters.reload_failures.load(Ordering::Relaxed),
        }
    }

    pub fn load_from_dir(path: impl AsRef<Path>) -> Self {
        let manager = Self::from_dir(path);
        manager.ensure_loaded();
        manager
    }

    pub fn load_from_dir_with_sandbox(path: impl AsRef<Path>, sandbox: SandboxConfig) -> Self {
        let manager = Self::with_sandbox(path, sandbox);
        manager.ensure_loaded();
        manager
    }

    pub fn ensure_initialized(&self, language: &str) -> bool {
        let mut initialized = self
            .initialized
            .lock()
            .expect("plugin manager initialization state poisoned");
        if *initialized {
            return false;
        }
        self.ensure_loaded();
        self.emit_init();
        self.emit_config_reload("config/qexed.toml");
        self.emit_language_change(language);
        *initialized = true;
        true
    }

    pub fn is_loaded(&self) -> bool {
        self.registry
            .read()
            .expect("plugin registry poisoned")
            .is_some()
    }

    pub fn plugin_count(&self) -> usize {
        self.ensure_loaded().plugins.len()
    }

    pub fn plugin_summaries(&self) -> Vec<String> {
        self.ensure_loaded()
            .plugins
            .iter()
            .map(|plugin| {
                let plugin = plugin.lock().expect("plugin manager poisoned");
                plugin.manifest.id.clone()
            })
            .collect()
    }

    fn ensure_loaded(&self) -> Arc<PluginRegistry> {
        if let Some(registry) = self
            .registry
            .read()
            .expect("plugin registry poisoned")
            .as_ref()
        {
            return Arc::clone(registry);
        }
        let registry = Arc::new(self.build_registry(&self.path));
        let mut guard = self.registry.write().expect("plugin registry poisoned");
        if let Some(existing) = guard.as_ref() {
            return Arc::clone(existing);
        }
        *guard = Some(Arc::clone(&registry));
        registry
    }

    /// 仅加载/热重载路径调用；事件派发热路径只读取 `registry`，零磁盘访问。
    fn build_registry(&self, path: &Path) -> PluginRegistry {
        let stamps = scan_stamps(path);
        let instances = match self.sandbox.engine() {
            Ok(engine) => load_plugins(path, &engine, self.services.clone(), &self.sandbox, None),
            Err(err) => {
                log::warn!("WASM sandbox engine create failed: {err:#}");
                Vec::new()
            }
        };
        *self
            .file_stamps
            .lock()
            .expect("plugin file stamps poisoned") = Some(stamps);
        PluginRegistry::from_instances(instances)
    }

    /// 是否有插件声明支持该事件（基于加载期兴趣缓存）。
    pub fn supports_event(&self, event: PluginEvent) -> bool {
        !self.ensure_loaded().subscribers(event).is_empty()
    }

    /// 重新扫描 `QEXED_V4_WASM_DIR`（或构造时传入的目录）并重建插件实例。
    ///
    /// 文件指纹（`len` + `modified`）未变化时直接返回 `changed: false`；重建时单个插件
    /// 编译/能力校验失败会保留该文件的旧实例，且只有全部构建成功才原子切换注册表。
    pub fn reload_changed(&self) -> ReloadReport {
        let previous = self.ensure_loaded();
        let stamps = scan_stamps(&self.path);
        if self
            .file_stamps
            .lock()
            .expect("plugin file stamps poisoned")
            .as_ref()
            == Some(&stamps)
        {
            return ReloadReport::default();
        }
        if let Err(err) = fs::create_dir_all(&self.path) {
            log::warn!(
                "WASM plugin reload failed: cannot access {}, error={err}",
                self.path.display()
            );
            self.services
                .counters()
                .reload_failures
                .fetch_add(1, Ordering::Relaxed);
            return ReloadReport::default();
        }
        let engine = match self.sandbox.engine() {
            Ok(engine) => engine,
            Err(err) => {
                log::warn!("WASM plugin reload failed: engine create error={err:#}");
                self.services
                    .counters()
                    .reload_failures
                    .fetch_add(1, Ordering::Relaxed);
                return ReloadReport::default();
            }
        };
        let old_by_path: HashMap<PathBuf, Arc<Mutex<PluginInstance>>> = previous
            .plugins
            .iter()
            .map(|plugin| {
                let path = plugin
                    .lock()
                    .expect("plugin manager poisoned")
                    .path
                    .clone();
                (path, Arc::clone(plugin))
            })
            .collect();
        let instances = load_plugins(
            &self.path,
            &engine,
            self.services.clone(),
            &self.sandbox,
            Some(&old_by_path),
        );
        let preserved = instances
            .iter()
            .filter(|plugin| {
                old_by_path
                    .values()
                    .any(|old| Arc::ptr_eq(old, plugin))
            })
            .count();
        let loaded = instances.len() - preserved;
        let removed = previous.plugins.len().saturating_sub(instances.len());
        let registry = Arc::new(PluginRegistry::from_instances(instances));
        *self.registry.write().expect("plugin registry poisoned") = Some(Arc::clone(&registry));
        *self
            .file_stamps
            .lock()
            .expect("plugin file stamps poisoned") = Some(stamps);
        self.services
            .counters()
            .reloads
            .fetch_add(1, Ordering::Relaxed);
        log::info!(
            "WASM plugins reloaded: loaded={loaded}, preserved={preserved}, removed={removed}"
        );
        // 仅对新加载的实例派发 Init，避免保留实例重复初始化。
        for (index, plugin) in registry.plugins.iter().enumerate() {
            let is_preserved = old_by_path
                .values()
                .any(|old| Arc::ptr_eq(old, plugin));
            if !is_preserved && registry.subscribers(PluginEvent::Init).contains(&index) {
                self.call_event_on(&registry, index, PluginEvent::Init, &[]);
            }
        }
        ReloadReport {
            changed: true,
            loaded,
            preserved,
            removed,
        }
    }
}

fn scan_stamps(path: &Path) -> HashMap<PathBuf, FileStamp> {
    plugin_files(path)
        .into_iter()
        .map(|file| {
            let stamp = fs::metadata(&file)
                .ok()
                .map(|meta| FileStamp {
                    len: meta.len(),
                    modified: meta.modified().ok(),
                })
                .unwrap_or(FileStamp {
                    len: 0,
                    modified: None,
                });
            (file, stamp)
        })
        .collect()
}

#[derive(Clone)]
struct PluginMeta {
    id: String,
    priority: i32,
    depends: Vec<qexed_plugin_api::PluginDependency>,
    optional_depends: Vec<qexed_plugin_api::PluginDependency>,
    load_after: Vec<String>,
    services: Vec<qexed_plugin_api::PluginServiceDefinition>,
}

fn snapshot_plugins(plugins: &[Arc<Mutex<PluginInstance>>]) -> Vec<PluginMeta> {
    plugins
        .iter()
        .map(|plugin| {
            let plugin = plugin.lock().expect("plugin manager poisoned");
            PluginMeta {
                id: plugin.manifest.id.clone(),
                priority: plugin.priority,
                depends: plugin.manifest.depends.clone(),
                optional_depends: plugin.manifest.optional_depends.clone(),
                load_after: plugin.manifest.load_after.clone(),
                services: plugin.manifest.services.clone(),
            }
        })
        .collect()
}

fn load_plugins(
    path: &Path,
    engine: &Engine,
    services: Arc<host::PluginHostServices>,
    sandbox: &SandboxConfig,
    preserved: Option<&HashMap<PathBuf, Arc<Mutex<PluginInstance>>>>,
) -> Vec<Arc<Mutex<PluginInstance>>> {
    if let Err(err) = fs::create_dir_all(path) {
        log::warn!(
            "plugin directory create failed: path={}, error={err}",
            path.display()
        );
        return Vec::new();
    }

    let mut plugins = Vec::new();
    for file in plugin_files(path) {
        match PluginInstance::load(engine, file.clone(), services.clone(), sandbox) {
            Ok(plugin) => plugins.push(Arc::new(Mutex::new(plugin))),
            Err(err) => {
                log::warn!("WASM plugin load failed: {err:#}");
                if let Some(old) = preserved.and_then(|map| map.get(&file)) {
                    log::warn!(
                        "WASM plugin reload preserved previous instance: file={}",
                        file.display()
                    );
                    plugins.push(Arc::clone(old));
                }
            }
        }
    }

    let meta = snapshot_plugins(&plugins);
    let (mut plugins, meta) = filter_plugins_with_dependencies(plugins, meta);
    plugins = topological_sort_plugins(plugins, &meta);

    if !plugins.is_empty() {
        let summary = snapshot_plugins(&plugins)
            .iter()
            .map(|plugin| plugin.id.as_str())
            .collect::<Vec<_>>()
            .join(" -> ");
        log::info!("WASM plugins load order: {summary}");
    }

    let plugin_ids = meta.iter().map(|plugin| plugin.id.clone()).collect::<Vec<_>>();
    let services_by_id = meta
        .iter()
        .flat_map(|plugin| {
            plugin
                .services
                .iter()
                .map(|service| (service.id.clone(), plugin.id.clone()))
                .collect::<Vec<_>>()
        })
        .filter(|(service, _)| !service.trim().is_empty())
        .collect::<Vec<_>>();
    services.set_plugin_services(plugin_ids, services_by_id);

    plugins
}

/// Filters out plugins whose hard dependencies are missing, cascading removal.
fn filter_plugins_with_dependencies(
    plugins: Vec<Arc<Mutex<PluginInstance>>>,
    meta: Vec<PluginMeta>,
) -> (Vec<Arc<Mutex<PluginInstance>>>, Vec<PluginMeta>) {
    let mut available: HashSet<String> = meta.iter().map(|p| p.id.clone()).collect();
    let mut keep = vec![true; plugins.len()];

    loop {
        let before = available.len();
        for (index, plugin) in meta.iter().enumerate() {
            if !keep[index] {
                continue;
            }
            if let Some(dep) = plugin
                .depends
                .iter()
                .find(|dep| !available.contains(dep.id.trim()))
            {
                log::warn!(
                    "WASM plugin disabled (missing dependency): plugin={}, dependency={}",
                    plugin.id,
                    dep.id
                );
                keep[index] = false;
            }
        }
        available = meta
            .iter()
            .enumerate()
            .filter(|(index, _)| keep[*index])
            .map(|(_, p)| p.id.clone())
            .collect();
        if available.len() == before {
            break;
        }
    }

    let mut kept_plugins = Vec::with_capacity(plugins.len());
    let mut kept_meta = Vec::with_capacity(meta.len());
    for ((plugin, meta), retain) in plugins.into_iter().zip(meta).zip(keep) {
        if retain {
            kept_plugins.push(plugin);
            kept_meta.push(meta);
        }
    }
    (kept_plugins, kept_meta)
}

/// Topological sort of plugins based on dependency declarations.
///
/// Ordering rules (in priority):
/// 1. Hard `depends`: A → B  (B loads before A, A requires B)
/// 2. `optional_depends`: A → B when B is present (B loads before A, but A
///    survives without B)
/// 3. `load_after`: A → B when B is present (B loads before A, soft ordering)
/// 4. Within same topological depth, sort by `qexed_plugin_priority()` (high
///    first) then by plugin name (alphabetical).
///
/// Cycles in hard dependencies are broken by removing the edge with the lowest
/// `dep.priority`, logging a warning.
fn topological_sort_plugins(
    plugins: Vec<Arc<Mutex<PluginInstance>>>,
    meta: &[PluginMeta],
) -> Vec<Arc<Mutex<PluginInstance>>> {
    if plugins.len() <= 1 {
        return plugins;
    }

    let id_to_idx: HashMap<String, usize> = meta
        .iter()
        .enumerate()
        .map(|(i, p)| (p.id.clone(), i))
        .collect();
    let n = plugins.len();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut indegree: Vec<usize> = vec![0; n];

    // Build edges from dependency declarations
    for (i, plugin) in meta.iter().enumerate() {
        let mut add_edges = |deps: &[qexed_plugin_api::PluginDependency]| {
            for dep in deps {
                if let Some(&from) = id_to_idx.get(dep.id.trim())
                    && from != i
                    && !adj[from].contains(&i)
                {
                    adj[from].push(i);
                    indegree[i] = indegree[i].saturating_add(1);
                }
            }
        };
        add_edges(&plugin.depends);
        add_edges(&plugin.optional_depends);
        for after_id in &plugin.load_after {
            if let Some(&from) = id_to_idx.get(after_id.trim())
                && from != i
                && !adj[from].contains(&i)
            {
                adj[from].push(i);
                indegree[i] = indegree[i].saturating_add(1);
            }
        }
    }

    // Kahn's algorithm with priority-based queue
    // Use a queue that pops the highest priority first
    let mut queue: VecDeque<usize> = indegree
        .iter()
        .enumerate()
        .filter(|(_, deg)| **deg == 0)
        .map(|(i, _)| i)
        .collect();

    // Sort initial queue by priority (high first), then name
    queue.make_contiguous().sort_by(|&a, &b| {
        meta[b]
            .priority
            .cmp(&meta[a].priority)
            .then_with(|| meta[a].id.cmp(&meta[b].id))
    });

    let mut sorted = Vec::with_capacity(n);

    while let Some(u) = queue.pop_front() {
        sorted.push(u);
        // Collect neighbors, sort them after decreasing their indegree
        let neighbors = std::mem::take(&mut adj[u]);
        for &v in &neighbors {
            indegree[v] = indegree[v].saturating_sub(1);
            if indegree[v] == 0 {
                // Insert in priority order
                let pos = queue
                    .iter()
                    .position(|&x| {
                        meta[v].priority > meta[x].priority
                            || (meta[v].priority == meta[x].priority && meta[v].id < meta[x].id)
                    })
                    .unwrap_or(queue.len());
                queue.insert(pos, v);
            }
        }
    }

    if sorted.len() < n {
        // Cycle detected — report and break cycles
        let unsorted: Vec<&str> = (0..n)
            .filter(|i| !sorted.contains(i))
            .map(|i| meta[i].id.as_str())
            .collect();
        log::warn!(
            "WASM plugin dependency cycle detected (involving deps or load_after), \
             breaking arbitrarily. Affected plugins: {}",
            unsorted.join(", ")
        );
        // Append unsorted plugins sorted by priority+name as fallback
        let mut remaining: Vec<usize> = (0..n).filter(|i| !sorted.contains(i)).collect();
        remaining.sort_by(|&a, &b| {
            meta[b]
                .priority
                .cmp(&meta[a].priority)
                .then_with(|| meta[a].id.cmp(&meta[b].id))
        });
        sorted.extend(remaining);
    }

    // Reorder: drain original vec into Option slots, then collect in sorted order
    let mut items: Vec<Option<Arc<Mutex<PluginInstance>>>> = plugins.into_iter().map(Some).collect();
    sorted
        .into_iter()
        .map(|idx| {
            items[idx]
                .take()
                .expect("topological sort index is duplicate")
        })
        .collect()
}

#[derive(Debug)]
struct PluginApiRouter {
    registry: Weak<RwLock<Option<Arc<PluginRegistry>>>>,
}

impl host::PluginApiService for PluginApiRouter {
    fn call(&self, caller: &str, service: &str, method: &str, payload: &[u8]) -> Option<Vec<u8>> {
        let registry = self.registry.upgrade()?;
        let registry = Arc::clone(registry.read().ok()?.as_ref()?);
        let query = qexed_plugin_api::PluginApiCallQuery {
            service: service.to_string(),
            method: method.to_string(),
            payload: payload.to_vec(),
            caller: caller.to_string(),
        };
        let encoded = encode_plugin_payload(&query).ok()?;

        for &index in registry.subscribers(PluginEvent::ApiCall) {
            let Ok(mut plugin) = registry.plugins[index].try_lock() else {
                continue;
            };
            if plugin.manifest.id == caller {
                continue;
            }
            let provides_service = plugin
                .manifest
                .services
                .iter()
                .any(|definition| definition.id == service);
            if !provides_service {
                continue;
            }
            let response = plugin.call_query(PluginEvent::ApiCall, &encoded).ok()??;
            let response: qexed_plugin_api::PluginApiCallResponse =
                decode_plugin_response(&response).ok()?;
            if response.ok {
                return Some(response.payload);
            }
            if !response.error.trim().is_empty() {
                log::warn!(
                    "WASM plugin API call failed: caller={caller}, service={service}, method={method}, provider={}, error={}",
                    plugin.manifest.id,
                    response.error
                );
            }
            return None;
        }
        None
    }
}

impl PluginManager {
    pub fn emit_init(&self) {
        self.emit_empty(PluginEvent::Init);
    }

    pub fn emit_player_join(&self, player: &OnlinePlayer) {
        self.emit_encoded(PluginEvent::PlayerJoin, &player_payload(player));
    }

    pub fn emit_player_leave(&self, player: &OnlinePlayer) {
        self.emit_encoded(PluginEvent::PlayerLeave, &player_payload(player));
    }

    pub fn emit_chunk_load(&self, dimension: &str, chunk_x: i32, chunk_z: i32) {
        self.emit_encoded(
            PluginEvent::ChunkLoad,
            &ChunkPayload {
                dimension: dimension.to_string(),
                chunk_x,
                chunk_z,
            },
        );
    }

    pub fn emit_chunk_unload(&self, dimension: &str, chunk_x: i32, chunk_z: i32) {
        self.emit_encoded(
            PluginEvent::ChunkUnload,
            &ChunkPayload {
                dimension: dimension.to_string(),
                chunk_x,
                chunk_z,
            },
        );
    }

    pub fn emit_config_reload(&self, path: &str) {
        self.emit_encoded(
            PluginEvent::ConfigReload,
            &ConfigReloadPayload {
                path: path.to_string(),
            },
        );
    }

    pub fn emit_language_change(&self, language: &str) {
        self.emit_encoded(
            PluginEvent::LanguageChange,
            &LanguagePayload {
                language: language.to_string(),
            },
        );
    }

    pub fn apply_mining_speed(&self, query: MiningSpeedQuery) -> f32 {
        let mut speed = query.speed;
        for response in
            self.query_encoded::<_, MiningSpeedResponse>(PluginEvent::MiningSpeed, &query)
        {
            if let Some(value) = response
                .speed
                .filter(|value| value.is_finite() && *value > 0.0)
            {
                speed = value;
            }
            if let Some(multiplier) = response
                .multiplier
                .filter(|value| value.is_finite() && *value > 0.0)
            {
                speed *= multiplier;
            }
            if let Some(add) = response.add.filter(|value| value.is_finite()) {
                speed += add;
            }
            speed = speed.max(0.01);
        }
        speed
    }

    pub fn apply_block_drops(&self, query: BlockDropQuery) -> Option<BlockDropResponse> {
        let mut result = None;
        for response in self.query_encoded::<_, BlockDropResponse>(PluginEvent::BlockDrops, &query)
        {
            let current = result.get_or_insert_with(|| BlockDropResponse {
                replace: false,
                items: Vec::new(),
                break_positions: Vec::new(),
            });
            if response.replace {
                current.replace = true;
                current.items.clear();
            }
            current.items.extend(response.items);
            current.break_positions.extend(response.break_positions);
        }
        result
    }

    pub fn apply_crafting_recipe(
        &self,
        query: CraftingRecipeQuery,
    ) -> Option<CraftingRecipeResponse> {
        let mut result = None;
        for response in
            self.query_encoded::<_, CraftingRecipeResponse>(PluginEvent::CraftingRecipe, &query)
        {
            let current = result.get_or_insert_with(CraftingRecipeResponse::default);
            if response.replace {
                current.replace = true;
                current.result = response.result;
            } else if response.result.is_some() {
                current.result = response.result;
            }
        }
        result
    }

    pub fn handle_craft_item(&self, query: CraftItemQuery) -> CraftItemResponse {
        let mut result = CraftItemResponse::default();
        for response in self.query_encoded::<_, CraftItemResponse>(PluginEvent::CraftItem, &query) {
            result.cancel |= response.cancel;
            if response.result.is_some() {
                result.result = response.result;
            }
            result.actions.extend(response.actions);
        }
        result
    }

    pub fn apply_enchanting_options(&self, query: EnchantingQuery) -> Option<EnchantingResponse> {
        let mut result = None;
        for response in
            self.query_encoded::<_, EnchantingResponse>(PluginEvent::EnchantingOptions, &query)
        {
            let current = result.get_or_insert_with(EnchantingResponse::default);
            if response.replace {
                current.replace = true;
                current.options.clear();
            }
            current.options.extend(response.options);
        }
        result
    }

    pub fn apply_furnace_recipe(&self, query: FurnaceRecipeQuery) -> Option<FurnaceRecipeResponse> {
        let mut result = None;
        for response in
            self.query_encoded::<_, FurnaceRecipeResponse>(PluginEvent::FurnaceRecipe, &query)
        {
            let current = result.get_or_insert_with(FurnaceRecipeResponse::default);
            if response.replace {
                current.replace = true;
                current.result = response.result;
            } else if response.result.is_some() {
                current.result = response.result;
            }
            if response.cook_time.is_some() {
                current.cook_time = response.cook_time;
            }
            if response.experience.is_some() {
                current.experience = response.experience;
            }
        }
        result
    }

    pub fn emit_furnace_tick(&self, payload: &FurnaceTickPayload) {
        self.emit_encoded(PluginEvent::FurnaceTick, payload);
    }

    pub fn apply_item_durability(&self, query: ItemDurabilityQuery) -> ItemDurabilityResponse {
        let mut result = ItemDurabilityResponse::default();
        for response in
            self.query_encoded::<_, ItemDurabilityResponse>(PluginEvent::ItemDurability, &query)
        {
            result.cancel |= response.cancel;
            if response.amount.is_some() {
                result.amount = response.amount;
            }
        }
        result
    }

    pub fn apply_player_attack(&self, query: PlayerAttackQuery) -> PlayerAttackResponse {
        let mut result = PlayerAttackResponse::default();
        for response in
            self.query_encoded::<_, PlayerAttackResponse>(PluginEvent::PlayerAttack, &query)
        {
            result.cancel |= response.cancel;
            if response.damage.is_some() {
                result.damage = response.damage;
            }
            if response.knockback.is_some() {
                result.knockback = response.knockback;
            }
            if response.fire_ticks.is_some() {
                result.fire_ticks = response.fire_ticks;
            }
            result.actions.extend(response.actions);
        }
        result
    }

    pub fn apply_player_oxygen(&self, query: PlayerOxygenTickQuery) -> PlayerOxygenTickResponse {
        let mut result = PlayerOxygenTickResponse::default();
        for response in
            self.query_encoded::<_, PlayerOxygenTickResponse>(PluginEvent::PlayerOxygenTick, &query)
        {
            result.cancel |= response.cancel;
            if response.air.is_some() {
                result.air = response.air;
            }
            result.actions.extend(response.actions);
        }
        result
    }

    pub fn apply_sound(&self, payload: SoundPayload) -> SoundResponse {
        let mut result = SoundResponse::default();
        for response in self.query_encoded::<_, SoundResponse>(PluginEvent::Sound, &payload) {
            result.cancel |= response.cancel;
            if response.sound.is_some() {
                result.sound = response.sound;
            }
            if response.volume.is_some() {
                result.volume = response.volume;
            }
            if response.pitch.is_some() {
                result.pitch = response.pitch;
            }
        }
        result
    }

    pub fn apply_advancement_grant(
        &self,
        query: AdvancementGrantQuery,
    ) -> AdvancementGrantResponse {
        let mut result = AdvancementGrantResponse::default();
        for response in
            self.query_encoded::<_, AdvancementGrantResponse>(PluginEvent::AdvancementGrant, &query)
        {
            result.cancel |= response.cancel;
        }
        result
    }

    pub fn apply_potion_effect_tick(
        &self,
        query: PotionEffectTickQuery,
    ) -> PotionEffectTickResponse {
        let mut result = PotionEffectTickResponse::default();
        for response in
            self.query_encoded::<_, PotionEffectTickResponse>(PluginEvent::PotionEffectTick, &query)
        {
            result.cancel |= response.cancel;
            if response.duration_ticks.is_some() {
                result.duration_ticks = response.duration_ticks;
            }
            if response.amplifier.is_some() {
                result.amplifier = response.amplifier;
            }
            result.actions.extend(response.actions);
        }
        result
    }

    pub fn plugin_commands(&self) -> Vec<PluginCommandDefinition> {
        // 兼容单条 `PluginCommandDefinition` 与 `Vec<PluginCommandDefinition>` 两种响应。
        let mut commands = Vec::new();
        for (plugin_name, encoded) in self.query_raw(PluginEvent::Commands, &()) {
            if let Ok(definition) = decode_plugin_response::<PluginCommandDefinition>(&encoded) {
                commands.push(definition);
            } else if let Ok(list) = decode_plugin_response::<Vec<PluginCommandDefinition>>(&encoded)
            {
                commands.extend(list);
            } else {
                log::warn!("WASM plugin commands response decode failed: plugin={plugin_name}");
            }
        }
        commands.retain(|command| {
            let name = command.name.trim();
            !name.is_empty() && !name.chars().any(char::is_whitespace)
        });
        commands.sort_by(|left, right| left.name.cmp(&right.name));
        commands.dedup_by(|left, right| left.name == right.name);
        commands
    }

    pub fn execute_command(
        &self,
        player: &OnlinePlayer,
        command: &str,
        argument: &str,
    ) -> PluginCommandResponse {
        let query = PluginCommandQuery {
            command: command.to_string(),
            argument: argument.to_string(),
            player: player_payload_owned(player),
        };
        let mut result = PluginCommandResponse {
            handled: false,
            actions: Vec::new(),
        };
        for response in
            self.query_encoded::<_, PluginCommandResponse>(PluginEvent::CommandExecute, &query)
        {
            result.handled |= response.handled;
            result.actions.extend(response.actions);
        }
        result
    }

    pub fn query_npc_mutations(&self, reason: &str) -> Vec<NpcMutationOp> {
        let query = NpcMutationQuery {
            reason: reason.to_string(),
        };
        let mut operations = Vec::new();
        for response in
            self.query_encoded::<_, NpcMutationResponse>(PluginEvent::NpcMutations, &query)
        {
            operations.extend(response.operations);
        }
        operations
    }

    pub fn custom_entities(&self) -> Vec<CustomEntityDefinition> {
        let mut definitions = Vec::new();
        for response in
            self.query_empty_encoded::<CustomEntityRegistryResponse>(PluginEvent::CustomEntities)
        {
            definitions.extend(response.entities);
        }
        definitions.retain(|definition| !definition.id.trim().is_empty());
        definitions.sort_by(|left, right| left.id.cmp(&right.id));
        definitions.dedup_by(|left, right| left.id == right.id);
        definitions
    }

    pub fn handle_entity_ai_tick(&self, query: EntityAiTickQuery) -> Vec<EntityAiOperation> {
        let mut operations = Vec::new();
        for response in
            self.query_encoded::<_, EntityAiTickResponse>(PluginEvent::EntityAiTick, &query)
        {
            operations.extend(response.operations);
        }
        operations
    }

    pub fn emit_proxy_connect_result(&self, payload: &ProxyConnectResultPayload) {
        self.emit_encoded(PluginEvent::ProxyConnectResult, payload);
    }

    pub fn emit_bedrock_form_response(&self, payload: &BedrockFormResponsePayload) {
        self.emit_encoded(PluginEvent::BedrockFormResponse, payload);
    }

    pub fn placeholder_replacements(&self, query: PlaceholderQuery) -> Vec<PlaceholderReplacement> {
        let mut replacements = Vec::new();
        for response in
            self.query_encoded::<_, PlaceholderResponse>(PluginEvent::Placeholders, &query)
        {
            replacements.extend(response.replacements);
        }
        replacements
    }

    pub fn handle_player_block_step(
        &self,
        player: &OnlinePlayer,
        block_state: i32,
        block_name: String,
        position: BlockStepPosition,
    ) -> PluginCommandResponse {
        let query = BlockStepPayload {
            player: player_payload_owned(player),
            dimension: player.dimension.clone(),
            block_state,
            block_name,
            position,
            player_position: player_position_payload(player.position),
        };
        let mut result = PluginCommandResponse {
            handled: false,
            actions: Vec::new(),
        };
        for response in
            self.query_encoded::<_, PluginCommandResponse>(PluginEvent::PlayerBlockStep, &query)
        {
            result.handled |= response.handled;
            result.actions.extend(response.actions);
        }
        result
    }

    pub fn handle_player_block_interact(
        &self,
        player: &OnlinePlayer,
        block_state: i32,
        block_name: String,
        position: BlockDropPosition,
        hand: String,
        hit: PlayerBlockHitPayload,
        input: PlayerInputState,
        client: PlayerClientPayload,
    ) -> PluginCommandResponse {
        let query = PlayerBlockInteractPayload {
            player: player_payload_owned(player),
            dimension: player.dimension.clone(),
            block_state,
            block_name,
            position,
            player_position: player_position_payload(player.position),
            hand,
            sequence: hit.sequence,
            face: hit.face,
            face_id: hit.face_id,
            cursor_x: hit.cursor_x,
            cursor_y: hit.cursor_y,
            cursor_z: hit.cursor_z,
            inside_block: hit.inside_block,
            world_border_hit: hit.world_border_hit,
            input,
            client,
        };
        let mut result = PluginCommandResponse {
            handled: false,
            actions: Vec::new(),
        };
        for response in
            self.query_encoded::<_, PluginCommandResponse>(PluginEvent::PlayerBlockInteract, &query)
        {
            result.handled |= response.handled;
            result.actions.extend(response.actions);
        }
        result
    }

    pub fn handle_player_move(
        &self,
        player: &OnlinePlayer,
        previous_position: EntityPosition,
    ) -> PluginCommandResponse {
        let query = PlayerMovePayload {
            player: player_payload_owned(player),
            dimension: player.dimension.clone(),
            previous_position: player_position_payload(previous_position),
            position: player_position_payload(player.position),
        };
        let mut result = PluginCommandResponse {
            handled: false,
            actions: Vec::new(),
        };
        for response in
            self.query_encoded::<_, PluginCommandResponse>(PluginEvent::PlayerMove, &query)
        {
            result.handled |= response.handled;
            result.actions.extend(response.actions);
        }
        result
    }

    pub fn handle_player_tick(
        &self,
        player: &OnlinePlayer,
        tick_millis: u64,
    ) -> PluginCommandResponse {
        let query = PlayerTickPayload {
            player: player_payload_owned(player),
            dimension: player.dimension.clone(),
            position: player_position_payload(player.position),
            tick_millis,
        };
        let mut result = PluginCommandResponse {
            handled: false,
            actions: Vec::new(),
        };
        for response in
            self.query_encoded::<_, PluginCommandResponse>(PluginEvent::PlayerTick, &query)
        {
            result.handled |= response.handled;
            result.actions.extend(response.actions);
        }
        result
    }

    pub fn handle_player_input(
        &self,
        player: &OnlinePlayer,
        previous_flags: u8,
        flags: u8,
        client: PlayerClientPayload,
    ) -> PluginCommandResponse {
        let query = PlayerInputPayload {
            player: player_payload_owned(player),
            dimension: player.dimension.clone(),
            position: player_position_payload(player.position),
            previous_input: player_input_state(previous_flags),
            input: player_input_state(flags),
            client,
        };
        let mut result = PluginCommandResponse {
            handled: false,
            actions: Vec::new(),
        };
        for response in
            self.query_encoded::<_, PluginCommandResponse>(PluginEvent::PlayerInput, &query)
        {
            result.handled |= response.handled;
            result.actions.extend(response.actions);
        }
        result
    }

    pub fn handle_player_use_item(
        &self,
        player: &OnlinePlayer,
        hand: String,
        action: String,
        item: ItemStackPayload,
        sequence: i32,
        yaw: f32,
        pitch: f32,
        input: PlayerInputState,
        client: PlayerClientPayload,
    ) -> PluginCommandResponse {
        let query = PlayerUseItemPayload {
            player: player_payload_owned(player),
            dimension: player.dimension.clone(),
            position: player_position_payload(player.position),
            hand,
            action,
            item,
            sequence,
            yaw,
            pitch,
            input,
            client,
        };
        let mut result = PluginCommandResponse {
            handled: false,
            actions: Vec::new(),
        };
        for response in
            self.query_encoded::<_, PluginCommandResponse>(PluginEvent::PlayerUseItem, &query)
        {
            result.handled |= response.handled;
            result.actions.extend(response.actions);
        }
        result
    }

    pub fn handle_projectile_hit_player(
        &self,
        query: ProjectileHitPlayerPayload,
    ) -> PluginCommandResponse {
        let mut result = PluginCommandResponse {
            handled: false,
            actions: Vec::new(),
        };
        for response in
            self.query_encoded::<_, PluginCommandResponse>(PluginEvent::ProjectileHitPlayer, &query)
        {
            result.handled |= response.handled;
            result.actions.extend(response.actions);
        }
        result
    }

    pub fn emit_click_detected(
        &self,
        player: &OnlinePlayer,
        action: String,
        clicks: u32,
        window_ms: u64,
    ) {
        self.emit_encoded(
            PluginEvent::ClickDetected,
            &ClickDetectedPayload {
                player: player_payload_owned(player),
                dimension: player.dimension.clone(),
                position: player_position_payload(player.position),
                action,
                clicks,
                window_ms,
            },
        );
    }

    pub fn handle_player_item_pickup(
        &self,
        player: &OnlinePlayer,
        item: &DroppedItemEntity,
    ) -> PlayerItemPickupResponse {
        let item_id = item.item_id;
        let item_name = String::new();
        let query = PlayerItemPickupQuery {
            player: player_payload_owned(player),
            dimension: item.dimension.clone(),
            position: player_position_payload(player.position),
            item_entity_id: item.entity_id,
            item_id,
            item_name,
            count: item.item_count,
        };
        let mut result = PlayerItemPickupResponse {
            cancel: false,
            consume: false,
            actions: Vec::new(),
        };
        for response in
            self.query_encoded::<_, PlayerItemPickupResponse>(PluginEvent::PlayerItemPickup, &query)
        {
            result.cancel |= response.cancel;
            result.consume |= response.consume;
            result.actions.extend(response.actions);
        }
        result
    }

    pub fn handle_player_death(
        &self,
        player: &OnlinePlayer,
        cause: String,
        source_entity_id: i32,
    ) -> PlayerDeathResponse {
        let query = PlayerDeathQuery {
            player: player_payload_owned(player),
            dimension: player.dimension.clone(),
            position: player_position_payload(player.position),
            cause,
            source_entity_id,
        };
        let mut result = PlayerDeathResponse {
            cancel: false,
            message: String::new(),
            overlay: false,
        };
        for response in
            self.query_encoded::<_, PlayerDeathResponse>(PluginEvent::PlayerDeath, &query)
        {
            result.cancel |= response.cancel;
            if !response.message.trim().is_empty() {
                result.message = response.message;
                result.overlay = response.overlay;
            }
        }
        result
    }

    pub fn set_pathfinding_service(&self, service: Arc<dyn host::PathfindingService>) {
        self.services.set_pathfinding(service);
    }

    pub fn set_world_edit_service(&self, service: Arc<dyn host::WorldEditService>) {
        self.services.set_world_edit(service);
    }

    pub fn set_entity_control_service(&self, service: Arc<dyn host::EntityControlService>) {
        self.services.set_entity_control(service);
    }

    pub fn upsert_geyser_player_info(&self, info: qexed_plugin_api::GeyserPlayerInfoResponse) {
        self.services.upsert_geyser_player(info);
    }

    pub fn remove_geyser_player_info(&self, player: &OnlinePlayer) {
        self.services
            .remove_geyser_player(&player.profile.uuid.to_string(), &player.profile.username);
    }

    pub fn configure_economy(&self, config: &crate::config::Economy) {
        self.services.configure_economy(config);
    }

    pub fn configure_structured_storage(
        &self,
        config: &crate::config::PluginStructuredStorage,
    ) {
        self.services.configure_structured_storage(config);
    }

    pub fn handle_npc_interact(
        &self,
        player: &OnlinePlayer,
        entity: NpcEntityPayload,
        action: &str,
        hand: &str,
        configured_event: &str,
    ) -> PluginCommandResponse {
        let registry = self.ensure_loaded();
        let subscribers = registry.subscribers(PluginEvent::NpcInteract);
        if subscribers.is_empty() {
            return PluginCommandResponse {
                handled: false,
                actions: Vec::new(),
            };
        }
        let payload = match encode_plugin_payload(&NpcInteractPayload {
            player: player_payload_owned(player),
            entity,
            action: action.to_string(),
            hand: hand.to_string(),
            configured_event: configured_event.to_string(),
        }) {
            Ok(payload) => payload,
            Err(err) => {
                log::warn!("plugin NPC interact payload encode failed: error={err}");
                return PluginCommandResponse {
                    handled: false,
                    actions: Vec::new(),
                };
            }
        };

        let mut result = PluginCommandResponse {
            handled: false,
            actions: Vec::new(),
        };
        self.record_dispatch(&registry, subscribers.len());
        for &index in subscribers {
            let Ok(mut plugin) = registry.plugins[index].lock() else {
                log::warn!("WASM plugin NPC interact skipped: plugin instance poisoned");
                self.services
                    .counters()
                    .plugin_errors
                    .fetch_add(1, Ordering::Relaxed);
                continue;
            };
            let plugin_name = plugin.name.clone();
            let response = match catch_unwind(AssertUnwindSafe(|| {
                plugin.call_event_or_query(PluginEvent::NpcInteract, &payload)
            })) {
                Err(_) => {
                    self.services
                        .counters()
                        .plugin_errors
                        .fetch_add(1, Ordering::Relaxed);
                    log::warn!("WASM plugin NPC interact panicked: plugin={plugin_name}");
                    continue;
                }
                Ok(Ok(Some(response))) => response,
                Ok(Ok(None)) => continue,
                Ok(Err(err)) => {
                    self.services
                        .counters()
                        .plugin_errors
                        .fetch_add(1, Ordering::Relaxed);
                    log::warn!(
                        "WASM plugin NPC interact failed: plugin={}, error={err:#}",
                        plugin_name
                    );
                    continue;
                }
            };
            match decode_plugin_response::<PluginCommandResponse>(&response) {
                Ok(response) => {
                    result.handled |= response.handled;
                    result.actions.extend(response.actions);
                }
                Err(err) => log::warn!(
                    "WASM plugin NPC interact response decode failed: plugin={}, error={err}",
                    plugin_name
                ),
            }
        }
        result
    }

    #[cfg(test)]
    pub fn empty_for_tests() -> Self {
        Self::empty()
    }

    #[cfg(test)]
    fn empty() -> Self {
        let registry = Arc::new(RwLock::new(Some(Arc::new(PluginRegistry::default()))));
        let services = Arc::new(host::PluginHostServices::default());
        services.set_plugin_api(Arc::new(PluginApiRouter {
            registry: Arc::downgrade(&registry),
        }));
        Self {
            registry,
            initialized: Mutex::new(true),
            path: std::path::PathBuf::new(),
            sandbox: SandboxConfig::compat_default(),
            services,
            bridge_state: Arc::new(crate::bridge::BridgeState::default()),
            file_stamps: Mutex::new(None),
        }
    }

    fn emit_empty(&self, event: PluginEvent) {
        self.emit(event, &[]);
    }

    fn emit_encoded<T: Serialize>(&self, event: PluginEvent, payload: &T) {
        let payload = match encode_plugin_payload(payload) {
            Ok(payload) => payload,
            Err(err) => {
                log::warn!("plugin event payload encode failed: event={event:?}, error={err}");
                return;
            }
        };
        self.emit(event, &payload);
    }

    fn record_dispatch(&self, registry: &PluginRegistry, subscriber_count: usize) {
        let counters = self.services.counters();
        counters.event_dispatches.fetch_add(1, Ordering::Relaxed);
        counters
            .candidate_plugins
            .fetch_add(registry.plugins.len() as u64, Ordering::Relaxed);
        counters
            .selected_subscribers
            .fetch_add(subscriber_count as u64, Ordering::Relaxed);
    }

    fn call_event_on(
        &self,
        registry: &PluginRegistry,
        index: usize,
        event: PluginEvent,
        payload: &[u8],
    ) {
        let Ok(mut plugin) = registry.plugins[index].lock() else {
            log::warn!("WASM plugin event skipped: event={event:?}, plugin instance poisoned");
            self.services
                .counters()
                .plugin_errors
                .fetch_add(1, Ordering::Relaxed);
            return;
        };
        let plugin_name = plugin.name.clone();
        match catch_unwind(AssertUnwindSafe(|| plugin.call_event(event, payload))) {
            Ok(Ok(())) => {}
            Ok(Err(err)) => {
                self.services
                    .counters()
                    .plugin_errors
                    .fetch_add(1, Ordering::Relaxed);
                log::warn!(
                    "WASM plugin event failed: plugin={plugin_name}, event={event:?}, error={err:#}"
                );
            }
            Err(_) => {
                self.services
                    .counters()
                    .plugin_errors
                    .fetch_add(1, Ordering::Relaxed);
                log::warn!("WASM plugin event panicked: plugin={plugin_name}, event={event:?}");
            }
        }
    }

    fn call_query_on(
        &self,
        registry: &PluginRegistry,
        index: usize,
        event: PluginEvent,
        payload: &[u8],
    ) -> Option<(String, Vec<u8>)> {
        let Ok(mut plugin) = registry.plugins[index].lock() else {
            log::warn!("WASM plugin query skipped: event={event:?}, plugin instance poisoned");
            self.services
                .counters()
                .plugin_errors
                .fetch_add(1, Ordering::Relaxed);
            return None;
        };
        let plugin_name = plugin.name.clone();
        let response = match catch_unwind(AssertUnwindSafe(|| plugin.call_query(event, payload))) {
            Err(_) => {
                self.services
                    .counters()
                    .plugin_errors
                    .fetch_add(1, Ordering::Relaxed);
                log::warn!("WASM plugin query panicked: plugin={plugin_name}, event={event:?}");
                return None;
            }
            Ok(Ok(Some(response))) => response,
            Ok(Ok(None)) => return None,
            Ok(Err(err)) => {
                self.services
                    .counters()
                    .plugin_errors
                    .fetch_add(1, Ordering::Relaxed);
                log::warn!(
                    "WASM plugin query failed: plugin={plugin_name}, event={event:?}, error={err:#}"
                );
                return None;
            }
        };
        Some((plugin_name, response))
    }

    fn emit(&self, event: PluginEvent, payload: &[u8]) {
        let registry = self.ensure_loaded();
        let subscribers = registry.subscribers(event);
        if subscribers.is_empty() {
            return;
        }
        self.record_dispatch(&registry, subscribers.len());
        for &index in subscribers {
            self.call_event_on(&registry, index, event, payload);
        }
    }

    /// 原始查询响应 `(plugin_name, bytes)`，供同一事件允许多种响应格式时复用。
    fn query_raw<T: Serialize>(&self, event: PluginEvent, payload: &T) -> Vec<(String, Vec<u8>)> {
        let registry = self.ensure_loaded();
        let subscribers = registry.subscribers(event);
        if subscribers.is_empty() {
            return Vec::new();
        }
        let payload = match encode_plugin_payload(payload) {
            Ok(payload) => payload,
            Err(err) => {
                log::warn!("plugin query payload encode failed: event={event:?}, error={err}");
                return Vec::new();
            }
        };
        self.record_dispatch(&registry, subscribers.len());
        subscribers
            .iter()
            .filter_map(|&index| self.call_query_on(&registry, index, event, &payload))
            .collect()
    }

    fn query_encoded<T, R>(&self, event: PluginEvent, payload: &T) -> Vec<R>
    where
        T: Serialize,
        R: DeserializeOwned,
    {
        let mut responses = Vec::new();
        for (plugin_name, response) in self.query_raw(event, payload) {
            match decode_plugin_response(&response) {
                Ok(response) => responses.push(response),
                Err(err) => log::warn!(
                    "WASM plugin query response decode failed: plugin={}, event={event:?}, error={err}",
                    plugin_name
                ),
            }
        }
        responses
    }

    fn query_empty_encoded<R>(&self, event: PluginEvent) -> Vec<R>
    where
        R: DeserializeOwned,
    {
        self.query_encoded(event, &())
    }
}

fn encode_plugin_payload<T: Serialize>(payload: &T) -> Result<Vec<u8>, postcard::Error> {
    postcard::to_allocvec(payload)
}

fn decode_plugin_response<R: DeserializeOwned>(response: &[u8]) -> Result<R, postcard::Error> {
    postcard::from_bytes(response)
}

pub(crate) struct PluginState {
    name: String,
    services: Arc<host::PluginHostServices>,
    capabilities: Arc<Capabilities>,
    denied_warnings: Mutex<std::collections::BTreeSet<Capability>>,
    counters: Arc<host::DispatchCounters>,
}

#[cfg(test)]
mod tests;
