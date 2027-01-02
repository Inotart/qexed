//! `qexed_enchanting`：默认内建 MIT 附魔插件（26.4.1 附魔台 + 可替换 `EnchantingProvider`）。
//!
//! - 接口契约与共享注册表位于 `qexed_play_world::enchanting`，避免反向依赖：
//!   [`EnchantingProvider`] 区分「附魔台选项/结算」与「物品附魔应用」两组能力；
//!   [`EnchantingRegistry`] 提供默认兜底 + 第三方按 `plugin_id` / `priority` 顶替与卸载恢复；
//! - 本插件 `on_register` 经 `ctx.provide` 将 [`EnchantingRegistry`] 发布至内核服务表，
//!   并绑定至 `PlayWorld` 查询桥，既有附魔台与物品附魔路径零回归；
//! - 其他插件可直接调用本 crate 的纯 API（[`options_for`]、[`enchant_item`]、
//!   [`register_provider`] 等），或经 [`EnchantingRegistry`] 按优先级顶替。
//!
//! 详细调用方式与顶替语义见 `crates/plugin/qexed_enchanting/README.md`。

pub mod config;
pub mod plugin;
pub mod provider;

pub use config::{
    CONFIG_NAME, DEFAULT_CONFIG_TOML, EnchantingConfig, VANILLA_MAX_BOOKSHELVES,
    publish_config_save, subscribe_config_read,
};
pub use plugin::{QexedEnchantingPlugin, register_provider, register_provider_with_priority};
pub use provider::{BuiltinEnchantingProvider, VanillaEnchantingProvider, provider_from_services};
pub use qexed_play_world::enchanting::{
    DefaultEnchantingProvider, EnchantOption, EnchantOptions, EnchantingProvider,
    EnchantingRegistry, EnchantingSession, OPTION_COUNT,
    active_provider as active_enchanting_provider, active_provider_plugin,
    bound_enchanting_registry, fallback_provider,
};

use std::sync::Arc;

use qexed_kernel::ServiceRegistry;
use qexed_play_world::enchantment::EnchantmentDef;
use qexed_play_world::{ItemStack, enchanting};

/// 插件 id（与 `plugin.toml` 一致）。
pub const PLUGIN_ID: &str = "qexed.enchanting";
/// 内核服务名（与 `plugin.toml` 的 `[provides] services` 一致）。
pub const SERVICE_NAME: &str = "qexed:enchanting_provider";

/// 当前生效的附魔提供者（无注册时回退内置 26.4.1 默认）。
#[must_use]
pub fn active_provider() -> Arc<dyn EnchantingProvider> {
    enchanting::active_provider()
}

/// 当前通过内核服务表绑定的附魔注册表（`None` 表示无插件注册）。
#[must_use]
pub fn registry() -> Option<EnchantingRegistry> {
    enchanting::bound_enchanting_registry()
}

/// 从内核服务表取附魔注册表。
#[must_use]
pub fn registry_from_services(services: &ServiceRegistry) -> Option<EnchantingRegistry> {
    services
        .get::<EnchantingRegistry>()
        .map(|arc| (*arc).clone())
}

/// 纯 API：按当前生效提供者计算附魔台三档选项。
#[must_use]
pub fn options_for(session: &EnchantingSession) -> EnchantOptions {
    active_provider().options_for(session)
}

/// 纯 API：按当前生效提供者计算指定槽位的附魔台选项。
#[must_use]
pub fn option_for_slot(session: &EnchantingSession, index: usize) -> Option<EnchantOption> {
    active_provider().option_for_slot(session, index)
}

/// 纯 API：按当前生效提供者计算指定槽位的提示 `(附魔注册表 ID, 等级)`。
#[must_use]
pub fn option_clue(session: &EnchantingSession, index: usize) -> Option<(i32, i32)> {
    active_provider().clue_for_slot(session, index)
}

/// 纯 API：按当前生效提供者结算指定槽位的附魔后物品。
#[must_use]
pub fn roll_option(session: &EnchantingSession, index: usize) -> Option<ItemStack> {
    active_provider().roll_option(session, index)
}

/// 纯 API：按当前生效提供者给物品栈附加/覆盖一个附魔。
pub fn enchant_item(stack: &mut ItemStack, raw: &str, level: i32) -> bool {
    active_provider().apply_enchantment(stack, raw, level)
}

/// 纯 API：按当前生效提供者检查附魔是否适用于指定物品。
#[must_use]
pub fn enchantment_for_item(raw: &str, item_name: &str) -> Option<&'static EnchantmentDef> {
    active_provider().enchantment_for_item(raw, item_name)
}

/// 纯 API：按当前生效提供者检查两个附魔是否互斥。
#[must_use]
pub fn enchantments_conflict(a: &str, b: &str) -> bool {
    active_provider().enchantments_conflict(a, b)
}
