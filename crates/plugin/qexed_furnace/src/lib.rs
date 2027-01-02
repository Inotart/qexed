//! `qexed_furnace`：默认内建 MIT 熔炼插件（`id = "qexed.smelting"`, `runtime = "static"`）。
//!
//! 把普通熔炉 / 高炉 / 烟熏炉的烧制逻辑拆为独立内置插件，并通过
//! `qexed_play_world::furnace` 的 [`SmeltingProvider`] / [`SmeltingRegistry`]
//! 共享契约供 `PlayWorld` 与未来的「物品传输插件」调用：
//!
//! - [`DefaultSmeltingProvider`] 完全复用 26.4.1 配方/燃料/经验表、200 tick 推进与
//!   `OpenScreen`/`ContainerSetContent`/`ContainerSetData` 线格式，逐字节零回归；
//! - [`QexedFurnacePlugin::on_register`] 经核心 `ctx.provide` 发布服务，并以
//!   `DEFAULT_SMELTING_PRIORITY` 作为兜底注册；第三方按更高 `priority` 顶替，
//!   卸载后 `on_cleanup` 自动恢复；
//! - [`api`] 提供纯函数 API，不依赖 `PlayWorld` 内部状态。
//!
//! 新规遵守：不依赖 `toml`/`toml_edit`/`qexed_toml`；如未来引入配置，一律经核心
//! `PluginConfigRead` 读取规范化 JSON；禁止 `println` 系宏（诊断用 `log::*`）。

pub mod api;
pub mod plugin;
pub mod provider;

pub use api::{
    content_frame, data_frames, experience_for_output, extract_output, fuel_ticks, insert_fuel,
    insert_input, open_frames, recipe_for_input, tick_all, tick_furnace, transfer_into_furnace,
};
pub use plugin::QexedFurnacePlugin;
pub use provider::DefaultSmeltingProvider;
pub use qexed_play_world::furnace::{
    DEFAULT_SMELTING_PRIORITY, ExtractResult, FurnaceKind, FurnaceState, InsertResult,
    SmeltingOutcome, SmeltingProvider, SmeltingRegistry, THIRD_PARTY_SMELTING_PRIORITY,
};

/// 插件 id（与 `plugin.toml` 一致）。
pub const PLUGIN_ID: &str = "qexed.smelting";
