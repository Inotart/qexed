//! 分层配方注册表与 `RecipeProvider` 服务接口。
//!
//! 分层优先级（从高到低）：
//! 1. `plugin`：其他插件经 [`RecipeRegistry::register`] / `register_with_priority` 注册；
//!    同 ID 多插件按 `(priority, seq)` 决定胜者，数值越大越优先、同优先级后注册优先；
//! 2. `json`：运行期数据包/插件 JSON 增补或覆盖；
//! 3. `vanilla_static`：`build.rs` 生成的 26.4.1 只读静态表。
//!
//! 卸载/禁用按 `plugin_id` 回滚：移除该插件的顶层声明后，同 ID 自动落到下层
//! （其他插件 → JSON → 静态原版），静态层数据始终只读。

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock, RwLock};

use qexed_kernel::ServiceRegistry;

use crate::config::{ConfigHandle, RecipeConfig};
use crate::matcher::match_grid_recipe;
use crate::model::{
    CookingKind, Recipe, RecipeCategory, RecipeData, RecipeError, RecipeKind, ResourceLocation,
    TagMatcher,
};
use crate::parse::parse_recipe_bundle;
use crate::validator::{ItemValidator, TagIndex};
use crate::vanilla::{VanillaTable, vanilla_table};

/// 配方生效来源层（用于冲突诊断与回滚断言）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RecipeLayer {
    VanillaStatic,
    Json,
    Plugin,
}

impl RecipeLayer {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::VanillaStatic => "vanilla_static",
            Self::Json => "json",
            Self::Plugin => "plugin",
        }
    }
}

/// 单条配方 ID 上的分层冲突诊断。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipeConflict {
    pub id: ResourceLocation,
    pub vanilla_exists: bool,
    pub json_exists: bool,
    /// `(plugin_id, priority)`，按优先级升序排列。
    pub plugin_claims: Vec<(String, i32)>,
    pub active_layer: RecipeLayer,
}

#[derive(Debug, Clone)]
struct JsonClaim {
    owner: Option<String>,
    recipe: Recipe,
}

#[derive(Debug, Clone)]
struct PluginClaim {
    owner: String,
    priority: i32,
    seq: u64,
    recipe: Recipe,
}

#[derive(Debug, Default)]
struct Overlay {
    json: BTreeMap<ResourceLocation, JsonClaim>,
    plugins: BTreeMap<ResourceLocation, Vec<PluginClaim>>,
    next_seq: u64,
}

impl Overlay {
    fn active_plugin_claim(&self, id: &ResourceLocation) -> Option<&PluginClaim> {
        self.plugins.get(id).and_then(|claims| {
            claims.iter().max_by(|a, b| {
                a.priority
                    .cmp(&b.priority)
                    .then_with(|| a.seq.cmp(&b.seq))
            })
        })
    }
}

#[derive(Debug)]
struct RegistryInner {
    vanilla: &'static VanillaTable,
    tags: TagIndex,
    validator: ItemValidator,
    config: ConfigHandle,
    overlay: RwLock<Overlay>,
}

/// 分层配方注册表（`Send + Sync + Clone`，可直接经 `ctx.provide` 发布到内核服务表）。
#[derive(Debug, Clone)]
pub struct RecipeRegistry {
    inner: Arc<RegistryInner>,
}

impl Default for RecipeRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl RecipeRegistry {
    /// 创建注册表：加载编译期静态原版层，overlay 初始为空。
    #[must_use]
    pub fn new() -> Self {
        Self::with_config(ConfigHandle::default())
    }

    #[must_use]
    pub fn with_config(config: ConfigHandle) -> Self {
        Self {
            inner: Arc::new(RegistryInner {
                vanilla: vanilla_table(),
                tags: TagIndex::new(),
                validator: ItemValidator::new(),
                config,
                overlay: RwLock::new(Overlay::default()),
            }),
        }
    }

    #[must_use]
    pub fn vanilla(&self) -> &'static VanillaTable {
        self.inner.vanilla
    }

    #[must_use]
    pub fn tags(&self) -> &TagIndex {
        &self.inner.tags
    }

    #[must_use]
    pub fn validator(&self) -> ItemValidator {
        self.inner.validator
    }

    #[must_use]
    pub fn config(&self) -> RecipeConfig {
        self.inner.config.read().unwrap_or_else(|err| err.into_inner()).clone()
    }

    #[must_use]
    pub fn same_as(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }

    /// 校验配方：所有精确物品 ID 必须存在于 779 `Registry`（`data/779/items.tsv`）。
    pub fn validate_recipe(&self, recipe: &Recipe) -> Result<(), RecipeError> {
        if !self.config().strict_item_validation {
            return Ok(());
        }
        for item in recipe.referenced_items() {
            self.inner.validator.validate(&item)?;
        }
        Ok(())
    }

    /// 插件注册新配方或覆盖同 ID 原版配方（默认优先级 0）。
    pub fn register(
        &self,
        plugin_id: impl Into<String>,
        recipe: Recipe,
    ) -> Result<(), RecipeError> {
        self.register_with_priority(plugin_id, 0, recipe)
    }

    /// 插件按优先级注册/覆盖配方；同 ID 多插件以 `(priority, seq)` 决胜。
    pub fn register_with_priority(
        &self,
        plugin_id: impl Into<String>,
        priority: i32,
        recipe: Recipe,
    ) -> Result<(), RecipeError> {
        self.validate_recipe(&recipe)?;
        let owner = plugin_id.into();
        let mut guard = self.inner.overlay.write().unwrap_or_else(|err| err.into_inner());
        guard.next_seq += 1;
        let seq = guard.next_seq;
        let claims = guard.plugins.entry(recipe.id.clone()).or_default();
        claims.retain(|claim| claim.owner != owner);
        claims.push(PluginClaim {
            owner,
            priority,
            seq,
            recipe,
        });
        Ok(())
    }

    /// 注册 JSON 层配方：支持单条配方对象、ID→配方映射或配方数组。
    pub fn register_json(&self, json: &str) -> Result<usize, RecipeError> {
        self.register_json_for_plugin(None::<String>, json)
    }

    /// 以插件归属注册 JSON 层配方；卸载该插件时一并回滚。
    pub fn register_json_for_plugin(
        &self,
        owner: Option<impl Into<String>>,
        json: &str,
    ) -> Result<usize, RecipeError> {
        let recipes = parse_recipe_bundle(json)?;
        let owner = owner.map(Into::into);
        self.register_json_recipes(recipes, owner)
    }

    /// 批量注册 JSON 层配方（全量校验成功后才提交，避免部分写入）。
    pub fn register_json_recipes(
        &self,
        recipes: impl IntoIterator<Item = Recipe>,
        owner: Option<String>,
    ) -> Result<usize, RecipeError> {
        let recipes: Vec<Recipe> = recipes.into_iter().collect();
        for recipe in &recipes {
            self.validate_recipe(recipe)?;
        }
        let count = recipes.len();
        let mut guard = self.inner.overlay.write().unwrap_or_else(|err| err.into_inner());
        for recipe in recipes {
            guard.json.insert(
                recipe.id.clone(),
                JsonClaim {
                    owner: owner.clone(),
                    recipe,
                },
            );
        }
        Ok(count)
    }

    /// 注册/顶替物品标签成员；`None` 归属表示常驻 JSON 层标签。
    pub fn register_tag(
        &self,
        owner: Option<&str>,
        tag: impl Into<String>,
        items: impl IntoIterator<Item = impl Into<String>>,
        priority: i32,
    ) {
        let owner = owner.unwrap_or("json");
        self.inner.tags.register_tag(owner, tag, items, priority);
    }

    fn config_allows_vanilla(&self) -> bool {
        self.config().vanilla_enabled
    }

    fn config_allows_json(&self) -> bool {
        self.config().json_layer_enabled
    }

    /// 查询某 ID 的当前生效配方及其来源层。
    #[must_use]
    pub fn effective_with_layer(&self, id: &ResourceLocation) -> Option<(Recipe, RecipeLayer)> {
        let guard = self.inner.overlay.read().unwrap_or_else(|err| err.into_inner());
        if let Some(claim) = guard.active_plugin_claim(id) {
            return Some((claim.recipe.clone(), RecipeLayer::Plugin));
        }
        if self.config_allows_json()
            && let Some(claim) = guard.json.get(id)
        {
            return Some((claim.recipe.clone(), RecipeLayer::Json));
        }
        drop(guard);
        if self.config_allows_vanilla() {
            return self.inner.vanilla.get(id).cloned().map(|r| (r, RecipeLayer::VanillaStatic));
        }
        None
    }

    #[must_use]
    pub fn effective(&self, id: &ResourceLocation) -> Option<Recipe> {
        self.effective_with_layer(id).map(|(recipe, _)| recipe)
    }

    /// 按 `ResourceLocation` 查询当前生效配方。
    #[must_use]
    pub fn get(&self, id: &str) -> Option<Recipe> {
        self.effective(&ResourceLocation::parse(id).ok()?)
    }

    /// 移除某 ID 的全部运行期声明（JSON + 所有插件），恢复静态原版层。
    pub fn remove(&self, id: &ResourceLocation) -> bool {
        let mut guard = self.inner.overlay.write().unwrap_or_else(|err| err.into_inner());
        let json_removed = guard.json.remove(id).is_some();
        let plugin_removed = guard.plugins.remove(id).is_some();
        json_removed || plugin_removed
    }

    /// [`Self::remove`] 的语义别名：显式恢复静态原版配方。
    pub fn restore_vanilla(&self, id: &ResourceLocation) -> bool {
        self.remove(id)
    }

    /// 仅移除 JSON 层声明。
    pub fn remove_json(&self, id: &ResourceLocation) -> bool {
        self.inner
            .overlay
            .write()
            .unwrap_or_else(|err| err.into_inner())
            .json
            .remove(id)
            .is_some()
    }

    /// 仅移除指定插件在某 ID 上的声明，可能暴露下层声明。
    pub fn remove_plugin_recipe(&self, plugin_id: &str, id: &ResourceLocation) -> bool {
        let mut guard = self.inner.overlay.write().unwrap_or_else(|err| err.into_inner());
        let Some(claims) = guard.plugins.get_mut(id) else {
            return false;
        };
        let before = claims.len();
        claims.retain(|claim| claim.owner != plugin_id);
        let removed = claims.len() != before;
        if claims.is_empty() {
            guard.plugins.remove(id);
        }
        if let Some(json) = guard.json.get(id)
            && json.owner.as_deref() == Some(plugin_id)
        {
            guard.json.remove(id);
            return true;
        }
        removed
    }

    /// 按 `plugin_id` 回滚该插件的全部配方与标签声明，返回移除的声明条数。
    pub fn remove_plugin(&self, plugin_id: &str) -> usize {
        let mut guard = self.inner.overlay.write().unwrap_or_else(|err| err.into_inner());
        let mut removed = 0;
        for claims in guard.plugins.values_mut() {
            let before = claims.len();
            claims.retain(|claim| claim.owner != plugin_id);
            removed += before - claims.len();
        }
        guard.plugins.retain(|_, claims| !claims.is_empty());
        let before = guard.json.len();
        guard
            .json
            .retain(|_, claim| claim.owner.as_deref() != Some(plugin_id));
        removed += before - guard.json.len();
        drop(guard);
        removed += usize::from(self.inner.tags.remove_tag(plugin_id, None));
        removed
    }

    /// [`Self::remove_plugin`] 的语义别名。
    pub fn unregister_plugin(&self, plugin_id: &str) -> bool {
        self.remove_plugin(plugin_id) > 0
    }

    /// 全部生效配方（按 ID 升序，确定性顺序）。
    #[must_use]
    pub fn all(&self) -> Vec<Recipe> {
        let guard = self.inner.overlay.read().unwrap_or_else(|err| err.into_inner());
        let mut ids: BTreeSet<ResourceLocation> = BTreeSet::new();
        if self.config_allows_vanilla() {
            ids.extend(self.inner.vanilla.all().iter().map(|recipe| recipe.id.clone()));
        }
        if self.config_allows_json() {
            ids.extend(guard.json.keys().cloned());
        }
        ids.extend(guard.plugins.keys().cloned());
        drop(guard);
        ids.iter()
            .filter_map(|id| self.effective(id))
            .collect()
    }

    #[must_use]
    pub fn count(&self) -> usize {
        self.all().len()
    }

    #[must_use]
    pub fn vanilla_count(&self) -> usize {
        self.inner.vanilla.len()
    }

    #[must_use]
    pub fn json_count(&self) -> usize {
        self.inner
            .overlay
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .json
            .len()
    }

    #[must_use]
    pub fn plugin_claim_count(&self) -> usize {
        self.inner
            .overlay
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .plugins
            .values()
            .map(Vec::len)
            .sum()
    }

    /// 按产物物品 ID 查全部生效配方。
    #[must_use]
    pub fn by_output(&self, item: &str) -> Vec<Recipe> {
        self.all()
            .into_iter()
            .filter(|recipe| recipe.output_item() == Some(item))
            .collect()
    }

    /// 按 26.4.1 配方书分类查全部生效配方。
    #[must_use]
    pub fn by_category(&self, category: RecipeCategory) -> Vec<Recipe> {
        self.all()
            .into_iter()
            .filter(|recipe| recipe.category == Some(category))
            .collect()
    }

    #[must_use]
    pub fn by_kind(&self, kind: RecipeKind) -> Vec<Recipe> {
        self.all()
            .into_iter()
            .filter(|recipe| recipe.kind == kind)
            .collect()
    }

    /// 对任意合成网格做配方匹配（shape / shapeless），返回首个匹配（按 ID 升序确定性）。
    #[must_use]
    pub fn match_crafting_grid(
        &self,
        grid: &[&str],
        width: usize,
        height: usize,
    ) -> Option<Recipe> {
        self.all().into_iter().find(|recipe| {
            recipe.kind.is_crafting_grid()
                && match_grid_recipe(recipe, grid, width, height, &self.inner.tags)
        })
    }

    /// 查询指定炉型与输入物品对应的烧炼配方（cooking_time / experience 来自原版 JSON）。
    #[must_use]
    pub fn cooking_recipe_for(&self, input: &str, kind: CookingKind) -> Option<Recipe> {
        self.all().into_iter().find(|recipe| match &recipe.data {
            RecipeData::Cooking {
                kind: recipe_kind,
                ingredient,
                ..
            } if *recipe_kind == kind => ingredient.matches(input, &self.inner.tags),
            _ => false,
        })
    }

    /// 与 `qexed_play_world::furnace::smelting_recipes()` 对位的普通熔炉配方集合。
    #[must_use]
    pub fn smelting_recipes(&self) -> Vec<Recipe> {
        self.by_kind(RecipeKind::Smelting)
    }

    /// 生成当前所有分层冲突诊断（至少两层声明同一 ID）。
    #[must_use]
    pub fn conflicts(&self) -> Vec<RecipeConflict> {
        let guard = self.inner.overlay.read().unwrap_or_else(|err| err.into_inner());
        let mut ids: BTreeSet<ResourceLocation> = guard.json.keys().cloned().collect();
        ids.extend(guard.plugins.keys().cloned());
        ids.into_iter()
            .filter_map(|id| self.diagnose_with_overlay(&id, &guard))
            .collect()
    }

    /// 查询单个 ID 的分层冲突诊断。
    #[must_use]
    pub fn diagnose(&self, id: &ResourceLocation) -> Option<RecipeConflict> {
        let guard = self.inner.overlay.read().unwrap_or_else(|err| err.into_inner());
        self.diagnose_with_overlay(id, &guard)
    }

    fn diagnose_with_overlay(&self, id: &ResourceLocation, guard: &Overlay) -> Option<RecipeConflict> {
        let vanilla_exists = self.inner.vanilla.get(id).is_some();
        let json_exists = guard.json.contains_key(id);
        let plugin_claims: Vec<(String, i32)> = guard
            .plugins
            .get(id)
            .map(|claims| {
                let mut list: Vec<_> = claims
                    .iter()
                    .map(|claim| (claim.owner.clone(), claim.priority))
                    .collect();
                list.sort();
                list
            })
            .unwrap_or_default();
        let layers = usize::from(vanilla_exists)
            + usize::from(json_exists)
            + usize::from(!plugin_claims.is_empty());
        if layers < 2 {
            return None;
        }
        let active_layer = if guard.active_plugin_claim(id).is_some() {
            RecipeLayer::Plugin
        } else if json_exists && self.config_allows_json() {
            RecipeLayer::Json
        } else {
            RecipeLayer::VanillaStatic
        };
        Some(RecipeConflict {
            id: id.clone(),
            vanilla_exists,
            json_exists,
            plugin_claims,
            active_layer,
        })
    }

    /// 将本注册表绑定到进程级服务桥（供 `PlayWorld` 等无 `PluginContext` 的路径查询）。
    pub fn bind(&self) {
        *bound_registry().write().unwrap_or_else(|err| err.into_inner()) = Some(self.clone());
    }

    /// 仅当当前绑定的正是本注册表时解绑，避免多实例测试互相误清。
    pub fn unbind(&self) -> bool {
        let mut guard = bound_registry().write().unwrap_or_else(|err| err.into_inner());
        if guard.as_ref().is_some_and(|bound| bound.same_as(self)) {
            *guard = None;
            true
        } else {
            false
        }
    }
}

/// 供工作台 / 熔炉 / 配方之书插件调用的服务接口。
pub trait RecipeProvider: Send + Sync {
    fn recipe(&self, id: &ResourceLocation) -> Option<Recipe>;
    fn by_output(&self, item: &str) -> Vec<Recipe>;
    fn by_category(&self, category: RecipeCategory) -> Vec<Recipe>;
    fn match_crafting_grid(&self, grid: &[&str], width: usize, height: usize) -> Option<Recipe>;
    fn cooking_recipe_for(&self, input: &str, kind: CookingKind) -> Option<Recipe>;
    fn smelting_recipes(&self) -> Vec<Recipe>;
    fn all_recipes(&self) -> Vec<Recipe>;
    fn recipe_count(&self) -> usize;
}

impl RecipeProvider for RecipeRegistry {
    fn recipe(&self, id: &ResourceLocation) -> Option<Recipe> {
        RecipeRegistry::effective(self, id)
    }

    fn by_output(&self, item: &str) -> Vec<Recipe> {
        RecipeRegistry::by_output(self, item)
    }

    fn by_category(&self, category: RecipeCategory) -> Vec<Recipe> {
        RecipeRegistry::by_category(self, category)
    }

    fn match_crafting_grid(&self, grid: &[&str], width: usize, height: usize) -> Option<Recipe> {
        RecipeRegistry::match_crafting_grid(self, grid, width, height)
    }

    fn cooking_recipe_for(&self, input: &str, kind: CookingKind) -> Option<Recipe> {
        RecipeRegistry::cooking_recipe_for(self, input, kind)
    }

    fn smelting_recipes(&self) -> Vec<Recipe> {
        RecipeRegistry::smelting_recipes(self)
    }

    fn all_recipes(&self) -> Vec<Recipe> {
        RecipeRegistry::all(self)
    }

    fn recipe_count(&self) -> usize {
        RecipeRegistry::count(self)
    }
}

impl TagMatcher for RecipeRegistry {
    fn contains(&self, tag: &str, item: &str) -> bool {
        self.inner.tags.contains(tag, item)
    }
}

fn bound_registry() -> &'static RwLock<Option<RecipeRegistry>> {
    static BOUND: OnceLock<RwLock<Option<RecipeRegistry>>> = OnceLock::new();
    BOUND.get_or_init(|| RwLock::new(None))
}

/// 当前绑定到服务桥的注册表（未绑定时回退新建默认注册表）。
#[must_use]
pub fn active_registry() -> RecipeRegistry {
    bound_registry()
        .read()
        .unwrap_or_else(|err| err.into_inner())
        .as_ref()
        .cloned()
        .unwrap_or_default()
}

#[must_use]
pub fn bound_registry_instance() -> Option<RecipeRegistry> {
    bound_registry()
        .read()
        .unwrap_or_else(|err| err.into_inner())
        .clone()
}

#[must_use]
pub fn registry_from_services(services: &ServiceRegistry) -> Option<RecipeRegistry> {
    services.get::<RecipeRegistry>().map(|arc| (*arc).clone())
}

#[must_use]
pub fn provider_from_services(services: &ServiceRegistry) -> Option<Arc<dyn RecipeProvider>> {
    services
        .get::<RecipeRegistry>()
        .map(|arc| arc as Arc<dyn RecipeProvider>)
}
