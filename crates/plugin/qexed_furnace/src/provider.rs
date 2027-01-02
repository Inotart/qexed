//! `DefaultSmeltingProvider`：`qexed_play_world::furnace` 26.4.1 默认实现的 provider 适配。
//!
//! 所有配方/燃料/经验表、200 tick 推进与 `OpenScreen`/`ContainerSetContent`/
//! `ContainerSetData` 线格式均委托给 `qexed_play_world::furnace`，
//! 与拆插件前的逐字节输出完全等价；无额外配置与全局可变状态。

use qexed_play_world::furnace::{
    DEFAULT_SMELTING_PRIORITY, ExtractResult, FurnaceKind, FurnaceState, InsertResult,
    SmeltingOutcome, SmeltingProvider, default_extract_output, default_insert_fuel,
    default_insert_input, default_recipe_for_input, experience_for_output, fuel_ticks,
    furnace_content_frame, furnace_data_frames, furnace_open_frames,
};
use qexed_play_world::{Inventory, ItemStack};

/// 26.4.1 原版烧制行为的内置 provider（最低/兜底优先级）。
#[derive(Debug, Clone, Copy, Default)]
pub struct DefaultSmeltingProvider;

impl DefaultSmeltingProvider {
    /// 构造默认 provider。
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl SmeltingProvider for DefaultSmeltingProvider {
    fn provider_id(&self) -> &str {
        crate::PLUGIN_ID
    }

    fn priority(&self) -> i32 {
        DEFAULT_SMELTING_PRIORITY
    }

    fn recipe_for_input(&self, kind: FurnaceKind, item_id: u32) -> Option<SmeltingOutcome> {
        default_recipe_for_input(kind, item_id)
    }

    fn fuel_ticks(&self, stack: &ItemStack) -> i32 {
        fuel_ticks(stack)
    }

    fn experience_for_output(&self, output_id: u32) -> f32 {
        experience_for_output(output_id)
    }

    fn tick_furnace(&self, kind: FurnaceKind, state: &mut FurnaceState) -> bool {
        state.tick_with_kind(kind)
    }

    fn insert_input(
        &self,
        kind: FurnaceKind,
        state: &mut FurnaceState,
        stack: ItemStack,
    ) -> InsertResult {
        default_insert_input(kind, state, stack)
    }

    fn insert_fuel(&self, state: &mut FurnaceState, stack: ItemStack) -> InsertResult {
        default_insert_fuel(state, stack)
    }

    fn extract_output(&self, state: &mut FurnaceState, max_count: i32) -> ExtractResult {
        default_extract_output(state, max_count)
    }

    fn open_frames(&self, _kind: FurnaceKind) -> Vec<(&'static str, Vec<u8>)> {
        furnace_open_frames()
    }

    fn content_frame(
        &self,
        state: &FurnaceState,
        inventory: &Inventory,
    ) -> (&'static str, Vec<u8>) {
        furnace_content_frame(state, inventory)
    }

    fn data_frames(&self, state: &FurnaceState) -> Vec<(&'static str, Vec<u8>)> {
        furnace_data_frames(state)
    }
}
