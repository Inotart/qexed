//! `RecipeBookService` 默认实现、按优先级顶替注册表与变更通知。
//!
//! - [`BuiltinRecipeBookService`] 为 26.4.1 默认实现，内部持有 [`RecipeBook`] 与
//!   可选的 `Arc<dyn RecipeProvider>`；缺失 provider 时输出合法空书并 `log::warn!`。
//! - [`RecipeBookRegistry`] 按 `(priority, 注册序)` 仲裁多个 `RecipeBookService`；
//!   第三方注册更高优先级即可顶替内置书，卸载后自动恢复。
//! - [`DelegatingBookService`] 发布到内核服务表，所有 `ctx.require::<dyn RecipeBookService>()`
//!   调用方始终拿到当前生效实现，无需感知顶替。

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, RwLock};

use qexed_kernel::{Event, EventBus, KernelError, PluginContext, ServiceRegistry};
use qexed_recipe::RecipeProvider;

use crate::book::{
    BookEntry, BookGroup, BookSnapshot, PlacedRecipe, RecipeBook, RecipeBookService,
};
use crate::codec::{PlaceRecipePacket, RecipeBookSettings};
use crate::config::{ConfigHandle, RecipeBookConfig};

/// 配方注册/覆盖后由第三方或主会话发布的冷事件，触发配方之书 `refresh_recipes`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipesChanged {
    /// 触发方插件 id。
    pub plugin_id: String,
    /// 触发方自定义修订号（仅供诊断）。
    pub revision: u64,
}

impl Event for RecipesChanged {}

/// 发布 [`RecipesChanged`] 事件，返回命中订阅者数量。
pub fn publish_recipes_changed(
    events: &EventBus,
    plugin_id: impl Into<String>,
    revision: u64,
) -> usize {
    let mut event = RecipesChanged {
        plugin_id: plugin_id.into(),
        revision,
    };
    events.publish(&mut event)
}

/// 26.4.1 内置配方之书服务（MIT 默认实现）。
pub struct BuiltinRecipeBookService {
    state: RwLock<RecipeBook>,
    provider: RwLock<Option<Arc<dyn RecipeProvider>>>,
    config: ConfigHandle,
    revision: AtomicU64,
}

impl std::fmt::Debug for BuiltinRecipeBookService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BuiltinRecipeBookService")
            .field(
                "has_provider",
                &self.provider.read().is_ok_and(|p| p.is_some()),
            )
            .field("revision", &self.revision.load(Ordering::Relaxed))
            .finish()
    }
}

impl BuiltinRecipeBookService {
    /// 创建默认实现并立即按当前 `RecipeProvider` 构建条目。
    #[must_use]
    pub fn new(provider: Option<Arc<dyn RecipeProvider>>, config: ConfigHandle) -> Self {
        let mut state = RecipeBook::new();
        state.rebuild(
            provider.as_deref(),
            &config.read().unwrap_or_else(|e| e.into_inner()),
        );
        Self {
            state: RwLock::new(state),
            provider: RwLock::new(provider),
            config,
            revision: AtomicU64::new(0),
        }
    }

    /// 替换 `RecipeProvider` 并重建书（供主会话接线/测试）。
    pub fn set_provider(&self, provider: Option<Arc<dyn RecipeProvider>>) {
        *self.provider.write().unwrap_or_else(|e| e.into_inner()) = provider;
        self.refresh_recipes(&self.current_config());
    }

    /// 当前配置快照。
    #[must_use]
    pub fn current_config(&self) -> RecipeBookConfig {
        self.config
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn read_state(&self) -> std::sync::RwLockReadGuard<'_, RecipeBook> {
        self.state.read().unwrap_or_else(|e| e.into_inner())
    }

    fn write_state(&self) -> std::sync::RwLockWriteGuard<'_, RecipeBook> {
        self.state.write().unwrap_or_else(|e| e.into_inner())
    }

    /// 当前 `RecipeProvider` 句柄。
    #[must_use]
    pub fn provider(&self) -> Option<Arc<dyn RecipeProvider>> {
        self.provider
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

impl RecipeBookService for BuiltinRecipeBookService {
    fn snapshot(&self) -> BookSnapshot {
        self.read_state().snapshot()
    }

    fn generation(&self) -> u64 {
        self.read_state().generation()
    }

    fn has_provider(&self) -> bool {
        self.read_state().provider_attached()
    }

    fn entry(&self, index: i32) -> Option<BookEntry> {
        self.read_state().entry(index).cloned()
    }

    fn entry_by_id(&self, recipe_id: &str) -> Option<BookEntry> {
        self.read_state().entry_by_id(recipe_id).cloned()
    }

    fn by_output(&self, item: &str) -> Vec<BookEntry> {
        self.read_state()
            .by_output(item)
            .into_iter()
            .cloned()
            .collect()
    }

    fn by_category(&self, category: i32) -> Vec<BookEntry> {
        self.read_state()
            .by_category(category)
            .into_iter()
            .cloned()
            .collect()
    }

    fn unlocked_entries(&self) -> Vec<BookEntry> {
        self.read_state()
            .unlocked_entries()
            .into_iter()
            .cloned()
            .collect()
    }

    fn settings(&self) -> RecipeBookSettings {
        self.read_state().settings()
    }

    fn set_settings(&self, settings: RecipeBookSettings) {
        self.write_state().set_settings(settings);
        self.revision.fetch_add(1, Ordering::Relaxed);
    }

    fn set_group(&self, group: BookGroup, open: bool, filtering: bool) {
        self.write_state().set_group(group, open, filtering);
        self.revision.fetch_add(1, Ordering::Relaxed);
    }

    fn unlock_all(&self) {
        self.write_state().unlock_all();
    }

    fn discover_items(&self, items: &[String]) -> Vec<(&'static str, Vec<u8>)> {
        let names: Vec<&str> = items.iter().map(String::as_str).collect();
        let config = self.current_config();
        let newly = self.write_state().discover_items(names, &config);
        if newly.is_empty() {
            return Vec::new();
        }
        self.read_state()
            .unlock_frames(&newly, config.max_display_entries)
    }

    fn place_recipe(&self, packet: PlaceRecipePacket) -> Option<PlacedRecipe> {
        self.read_state().place_recipe(packet)
    }

    fn join_frames(&self, config: &RecipeBookConfig) -> Vec<(&'static str, Vec<u8>)> {
        self.read_state().join_frames(config)
    }

    fn refresh_recipes(&self, config: &RecipeBookConfig) -> Vec<(&'static str, Vec<u8>)> {
        let provider = self.provider();
        self.revision.fetch_add(1, Ordering::Relaxed);
        self.write_state()
            .refresh_frames(provider.as_deref(), config)
    }

    fn update_recipes_payload(&self) -> Vec<u8> {
        self.read_state().update_recipes_payload()
    }

    fn settings_payload(&self) -> Vec<u8> {
        self.read_state().settings_payload()
    }

    fn add_payload(&self, replace: bool, max_entries: usize) -> Vec<u8> {
        let config = self.current_config();
        self.read_state()
            .add_payload(replace, max_entries, config.max_display_entries)
    }

    fn remove_payload(&self, indices: &[i32]) -> Vec<u8> {
        self.read_state().remove_payload(indices)
    }
}

/// 按 `(priority, 注册序)` 仲裁多个配方之书实现的注册表。
#[derive(Clone, Default)]
pub struct RecipeBookRegistry {
    inner: Arc<RwLock<RegistryInner>>,
}

#[derive(Default)]
struct RegistryInner {
    services: HashMap<String, (i32, u64, Arc<dyn RecipeBookService>)>,
    next_seq: u64,
    pending_frames: VecDeque<(&'static str, Vec<u8>)>,
}

impl std::fmt::Debug for RecipeBookRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        f.debug_struct("RecipeBookRegistry")
            .field("service_count", &guard.services.len())
            .field("pending_frames", &guard.pending_frames.len())
            .finish()
    }
}

impl RecipeBookRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 进程级默认注册表（供无 `PluginContext` 的路径查询）。
    #[must_use]
    pub fn global() -> Self {
        static GLOBAL: OnceLock<RecipeBookRegistry> = OnceLock::new();
        GLOBAL.get_or_init(Self::new).clone()
    }

    #[must_use]
    pub fn same_as(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }

    /// 注册默认实现（优先级 0；同 ID 已存在时不覆盖第三方声明）。
    pub fn register_default(
        &self,
        plugin_id: impl Into<String>,
        service: Arc<dyn RecipeBookService>,
    ) {
        let plugin_id = plugin_id.into();
        let mut guard = self.inner.write().unwrap_or_else(|e| e.into_inner());
        if guard.services.contains_key(&plugin_id) {
            return;
        }
        guard.next_seq += 1;
        let seq = guard.next_seq;
        guard.services.insert(plugin_id, (0, seq, service));
    }

    /// 按优先级注册/顶替实现（数值越大越优先；同优先级后注册优先）。
    pub fn register_with_priority(
        &self,
        plugin_id: impl Into<String>,
        priority: i32,
        service: Arc<dyn RecipeBookService>,
    ) {
        let plugin_id = plugin_id.into();
        let mut guard = self.inner.write().unwrap_or_else(|e| e.into_inner());
        guard.next_seq += 1;
        let seq = guard.next_seq;
        guard.services.insert(plugin_id, (priority, seq, service));
    }

    /// 移除某插件注册的实现，返回是否移除。
    pub fn unregister(&self, plugin_id: &str) -> bool {
        self.inner
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .services
            .remove(plugin_id)
            .is_some()
    }

    /// 当前生效实现（`None` 表示无注册）。
    #[must_use]
    pub fn effective(&self) -> Option<Arc<dyn RecipeBookService>> {
        self.inner
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .services
            .values()
            .max_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
            .map(|entry| entry.2.clone())
    }

    #[must_use]
    pub fn service_count(&self) -> usize {
        self.inner
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .services
            .len()
    }

    /// 将本注册表绑定到进程级服务桥。
    pub fn bind(&self) {
        *bound_registry().write().unwrap_or_else(|e| e.into_inner()) = Some(self.clone());
    }

    /// 仅当当前绑定的是本实例时解绑。
    pub fn unbind(&self) -> bool {
        let mut guard = bound_registry().write().unwrap_or_else(|e| e.into_inner());
        if guard.as_ref().is_some_and(|bound| bound.same_as(self)) {
            *guard = None;
            true
        } else {
            false
        }
    }

    /// 缓存待由主会话下发的配方书帧（配置变更/配方刷新时使用）。
    pub fn push_pending_frames(&self, frames: impl IntoIterator<Item = (&'static str, Vec<u8>)>) {
        let mut guard = self.inner.write().unwrap_or_else(|e| e.into_inner());
        guard.pending_frames.extend(frames);
    }

    /// 取走全部待下发帧。
    #[must_use]
    pub fn take_pending_frames(&self) -> Vec<(&'static str, Vec<u8>)> {
        self.inner
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .pending_frames
            .drain(..)
            .collect()
    }
}

fn bound_registry() -> &'static RwLock<Option<RecipeBookRegistry>> {
    static BOUND: OnceLock<RwLock<Option<RecipeBookRegistry>>> = OnceLock::new();
    BOUND.get_or_init(|| RwLock::new(None))
}

#[must_use]
pub fn bound_registry_instance() -> Option<RecipeBookRegistry> {
    bound_registry()
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

#[must_use]
pub fn registry_from_services(services: &ServiceRegistry) -> Option<RecipeBookRegistry> {
    services
        .get::<RecipeBookRegistry>()
        .map(|arc| (*arc).clone())
}

/// 空书兜底（无 `RecipeProvider` 时仍输出合法 26.4.1 空帧）。
fn empty_service() -> Arc<dyn RecipeBookService> {
    static EMPTY: OnceLock<Arc<dyn RecipeBookService>> = OnceLock::new();
    EMPTY
        .get_or_init(|| {
            Arc::new(BuiltinRecipeBookService::new(
                None,
                Arc::new(RwLock::new(RecipeBookConfig::default())),
            )) as Arc<dyn RecipeBookService>
        })
        .clone()
}

/// 内核服务表发布的代理服务：始终转发到当前生效实现。
#[derive(Debug, Clone, Copy, Default)]
pub struct DelegatingBookService;

impl DelegatingBookService {
    fn active(&self) -> Arc<dyn RecipeBookService> {
        bound_registry_instance()
            .unwrap_or_else(RecipeBookRegistry::global)
            .effective()
            .unwrap_or_else(empty_service)
    }
}

impl RecipeBookService for DelegatingBookService {
    fn snapshot(&self) -> BookSnapshot {
        self.active().snapshot()
    }

    fn generation(&self) -> u64 {
        self.active().generation()
    }

    fn has_provider(&self) -> bool {
        self.active().has_provider()
    }

    fn entry(&self, index: i32) -> Option<BookEntry> {
        self.active().entry(index)
    }

    fn entry_by_id(&self, recipe_id: &str) -> Option<BookEntry> {
        self.active().entry_by_id(recipe_id)
    }

    fn by_output(&self, item: &str) -> Vec<BookEntry> {
        self.active().by_output(item)
    }

    fn by_category(&self, category: i32) -> Vec<BookEntry> {
        self.active().by_category(category)
    }

    fn unlocked_entries(&self) -> Vec<BookEntry> {
        self.active().unlocked_entries()
    }

    fn settings(&self) -> RecipeBookSettings {
        self.active().settings()
    }

    fn set_settings(&self, settings: RecipeBookSettings) {
        self.active().set_settings(settings);
    }

    fn set_group(&self, group: BookGroup, open: bool, filtering: bool) {
        self.active().set_group(group, open, filtering);
    }

    fn unlock_all(&self) {
        self.active().unlock_all();
    }

    fn discover_items(&self, items: &[String]) -> Vec<(&'static str, Vec<u8>)> {
        self.active().discover_items(items)
    }

    fn place_recipe(&self, packet: PlaceRecipePacket) -> Option<PlacedRecipe> {
        self.active().place_recipe(packet)
    }

    fn join_frames(&self, config: &RecipeBookConfig) -> Vec<(&'static str, Vec<u8>)> {
        self.active().join_frames(config)
    }

    fn refresh_recipes(&self, config: &RecipeBookConfig) -> Vec<(&'static str, Vec<u8>)> {
        self.active().refresh_recipes(config)
    }

    fn update_recipes_payload(&self) -> Vec<u8> {
        self.active().update_recipes_payload()
    }

    fn settings_payload(&self) -> Vec<u8> {
        self.active().settings_payload()
    }

    fn add_payload(&self, replace: bool, max_entries: usize) -> Vec<u8> {
        self.active().add_payload(replace, max_entries)
    }

    fn remove_payload(&self, indices: &[i32]) -> Vec<u8> {
        self.active().remove_payload(indices)
    }
}

/// 第三方插件按优先级顶替配方之书服务，并自动挂接 `on_cleanup` 恢复。
pub fn register_service_with_priority(
    ctx: &mut PluginContext,
    priority: i32,
    service: Arc<dyn RecipeBookService>,
) -> Result<(), KernelError> {
    let registry = match ctx.require::<RecipeBookRegistry>() {
        Ok(existing) => (*existing).clone(),
        Err(_) => {
            let created = Arc::new(RecipeBookRegistry::new());
            ctx.provide(created.clone())?;
            (*created).clone()
        }
    };
    let plugin = ctx.id().as_str().to_string();
    registry.register_with_priority(plugin.clone(), priority, service);
    registry.bind();
    ctx.on_cleanup(move || {
        registry.unregister(&plugin);
    });
    Ok(())
}

/// 从内核服务表取当前生效的配方之书服务（未注册时返回空书代理）。
#[must_use]
pub fn service_from_services(services: &ServiceRegistry) -> Arc<dyn RecipeBookService> {
    services
        .get::<dyn RecipeBookService>()
        .unwrap_or_else(|| Arc::new(DelegatingBookService))
}
