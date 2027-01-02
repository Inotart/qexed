//! `qexed_recipe`：默认内建 MIT 配方插件（26.4.1 静态原版表 + 运行期分层注册/顶替）。
//!
//! - **编译期静态层**：`build.rs` 读取由 `tools/gen_recipes.py` 从官方
//!   `joined-26.4.1.jar` 导出的 2107 条 `data/minecraft/recipe/*.json` 与
//!   241 条物品标签，生成强类型静态表/稠密索引到 `$OUT_DIR`（生成物不入库）；
//!   与 `src/parse.rs` 共享解析规则，运行期只读加载。
//! - **运行期动态层**：[`RecipeRegistry`] 以 `plugin > json > vanilla_static`
//!   分层优先级叠加 JSON 增补/覆盖与其他插件声明；按 `plugin_id` 卸载自动回滚。
//! - **服务发布**：`on_register` 经 `ctx.provide` 注册 [`RecipeRegistry`] 与
//!   [`RecipeProvider`] 服务，核心配置经 `PluginConfigRead` 热更新。
//!
//! 详细类型、API 示例、接线点与限制见 `crates/plugin/qexed_recipe/README.md`。

pub mod config;
pub mod matcher;
pub mod model;
pub mod parse;
pub mod plugin;
pub mod registry;
pub mod validator;
pub mod vanilla;

pub use config::{
    CONFIG_NAME, DEFAULT_CONFIG_TOML, RecipeConfig, apply_config_event, publish_config_save,
    subscribe_config_read,
};
pub use model::{
    CookingKind, Ingredient, Recipe, RecipeCategory, RecipeData, RecipeError, RecipeKind,
    ResourceLocation, ResultItem, TagMatcher,
};
pub use parse::{parse_ingredient, parse_recipe_bundle, parse_recipe_json};
pub use plugin::{
    QexedRecipePlugin, register_json_for_context, register_recipe, register_recipe_with_priority,
};
pub use registry::{
    RecipeConflict, RecipeLayer, RecipeProvider, RecipeRegistry, active_registry,
    bound_registry_instance, provider_from_services, registry_from_services,
};
pub use validator::{ItemValidator, TagIndex};
pub use vanilla::{VanillaManifest, vanilla_manifest, vanilla_table};

use std::sync::Arc;

/// 插件 id（与 `plugin.toml` 一致）。
pub const PLUGIN_ID: &str = "qexed.recipe";
/// 内核服务名（与 `plugin.toml` 的 `[provides] services` 一致）。
pub const SERVICE_NAME: &str = "qexed:recipe_registry";
/// `RecipeProvider` 服务名。
pub const PROVIDER_SERVICE_NAME: &str = "qexed:recipe_provider";
/// 数据源 26.4.1 官方配方清单 sha256（与 `tools/gen_recipes.py --check` 一致）。
pub const VANILLA_SHA256: &str = vanilla::VANILLA_MANIFEST.sha256;
/// 编译期静态表配方总数。
pub const VANILLA_RECIPE_COUNT: usize = vanilla::VANILLA_MANIFEST.recipe_count;
/// 编译期静态表标签总数。
pub const VANILLA_TAG_COUNT: usize = vanilla::VANILLA_MANIFEST.tag_count;

#[must_use]
pub fn active_provider() -> Arc<dyn RecipeProvider> {
    Arc::new(active_registry())
}

#[must_use]
pub fn registry() -> Option<RecipeRegistry> {
    bound_registry_instance()
}
