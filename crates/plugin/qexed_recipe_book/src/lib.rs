//! `qexed_recipe_book`：默认内建 MIT 配方之书插件（26.4.1 协议 779）。
//!
//! - [`codec`] 提供 `update_recipes` / `recipe_book_add` / `recipe_book_settings` /
//!   `place_recipe` / `recipe_book_remove` 四类核心帧的严格纯函数编解码；
//! - [`book`] 提供 [`RecipeBook`](book::RecipeBook) 状态机：按 26.4.1 `CATEGORY_*`
//!   分类、按产物查询、已发现物品解锁、点击填充网格原料布局与配方刷新；
//! - [`service`] 提供 [`RecipeBookService`](book::RecipeBookService) 默认实现、
//!   按优先级顶替注册表与 `RecipesChanged` 事件；
//! - [`plugin`] 提供静态内建插件 [`QexedRecipeBookPlugin`]（`id = "qexed.recipe.book"`）。
//!
//! 数据源契约：可选 `Arc<dyn qexed_recipe::RecipeProvider>`（由 `qexed_recipe` 发布）；
//! 缺失时安全降级为空书并 `log::warn!`，始终输出合法 26.4.1 帧。
//! 本插件不实现 GUI 本体，配方执行仍由核心工作台/熔炉处理。

pub mod book;
pub mod codec;
pub mod config;
pub mod plugin;
pub mod service;

pub use book::{
    BookEntry, BookGroup, BookSnapshot, PlacedRecipe, RecipeBook, RecipeBookService, RecipeLayout,
    normalize_item, roundtrip_check,
};
pub use codec::{
    CATEGORY_BLAST_FURNACE_BLOCKS, CATEGORY_BLAST_FURNACE_MISC, CATEGORY_CAMPFIRE, CATEGORY_COUNT,
    CATEGORY_CRAFTING_BUILDING_BLOCKS, CATEGORY_CRAFTING_EQUIPMENT, CATEGORY_CRAFTING_MISC,
    CATEGORY_CRAFTING_REDSTONE, CATEGORY_FURNACE_BLOCKS, CATEGORY_FURNACE_FOOD,
    CATEGORY_FURNACE_MISC, CATEGORY_SMITHING, CATEGORY_SMOKER_FOOD, CATEGORY_STONECUTTER,
    CodecError, FLAG_HIGHLIGHT, FLAG_NOTIFICATION, HolderSet, ItemSetEntry, PACKET_RECIPE_BOOK_ADD,
    PACKET_RECIPE_BOOK_REMOVE, PACKET_RECIPE_BOOK_SETTINGS, PACKET_UPDATE_RECIPES,
    PlaceRecipePacket, RECIPE_DISPLAY_FURNACE, RECIPE_DISPLAY_SHAPED, RECIPE_DISPLAY_SHAPELESS,
    RECIPE_DISPLAY_SMITHING, RECIPE_DISPLAY_STONECUTTER, RecipeBookAdd, RecipeBookAddEntry,
    RecipeBookSettings, RecipeDisplay, RecipeDisplayEntry, SERVERBOUND_PLACE_RECIPE,
    SLOT_DISPLAY_ANY_FUEL, SLOT_DISPLAY_EMPTY, SLOT_DISPLAY_ITEM, SLOT_DISPLAY_ITEM_STACK,
    SLOT_DISPLAY_TAG, SlotDisplay, StonecutterSelectableEntry, TypeSettings, UpdateRecipes,
    decode_place_recipe, decode_recipe_book_add, decode_recipe_book_remove,
    decode_recipe_book_settings, decode_update_recipes, encode_place_recipe,
    encode_recipe_book_add, encode_recipe_book_remove, encode_recipe_book_settings,
    encode_update_recipes, valid_identifier,
};
pub use config::{
    CONFIG_NAME, ConfigHandle, DEFAULT_CONFIG_TOML, MAX_DISPLAY_ENTRIES_CAP, RecipeBookConfig,
    apply_config_event, publish_config_save, subscribe_config_read,
};
pub use plugin::{QexedRecipeBookPlugin, provider_from_context};
pub use service::{
    BuiltinRecipeBookService, DelegatingBookService, RecipeBookRegistry, RecipesChanged,
    bound_registry_instance, publish_recipes_changed, register_service_with_priority,
    registry_from_services, service_from_services,
};

/// 插件 id（与 `plugin.toml` 一致）。
pub const PLUGIN_ID: &str = "qexed.recipe.book";
/// 内核服务名（与 `plugin.toml` 的 `[provides] services` 一致）。
pub const SERVICE_NAME: &str = "qexed:recipe_book_service";
