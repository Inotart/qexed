//! 面向其他插件（尤其是未来「物品传输插件」）的纯 API。
//!
//! 全部操作以 `qexed_play_world::furnace` 的生效 provider 为准：
//! 无注册时回退 26.4.1 默认实现，有第三方高优先级 provider 时自动走顶替实现。
//! 物品交互仅使用不透明 [`ItemStack`] 句柄，不暴露任何协议字节。

use qexed_play_world::furnace::{
    ExtractResult, FurnaceKind, FurnaceState, InsertResult, SmeltingOutcome, active_content_frame,
    active_data_frames, active_experience_for_output, active_extract_output, active_fuel_ticks,
    active_insert_fuel, active_insert_input, active_open_frames, active_recipe_for_input,
    active_tick_furnace, default_insert_fuel, default_insert_input, effective_smelting_provider,
};
use qexed_play_world::{Inventory, ItemStack};

/// 按炉型查询输入物品对应的配方结果（产物、烹饪刻数、经验）。
#[must_use]
pub fn recipe_for_input(kind: FurnaceKind, item_id: u32) -> Option<SmeltingOutcome> {
    active_recipe_for_input(kind, item_id)
}

/// 查询燃料可提供的燃烧刻数；不可燃返回 0。
#[must_use]
pub fn fuel_ticks(stack: &ItemStack) -> i32 {
    active_fuel_ticks(stack)
}

/// 查询产出物品对应的最高熔炼经验。
#[must_use]
pub fn experience_for_output(output_id: u32) -> f32 {
    active_experience_for_output(output_id)
}

/// 向指定炉型的输入槽插入物品，返回实际装入量与未装入的剩余栈。
pub fn insert_input(kind: FurnaceKind, state: &mut FurnaceState, stack: ItemStack) -> InsertResult {
    active_insert_input(kind, state, stack)
}

/// 向燃料槽插入物品，返回实际装入量与未装入的剩余栈。
pub fn insert_fuel(state: &mut FurnaceState, stack: ItemStack) -> InsertResult {
    active_insert_fuel(state, stack)
}

/// 从产物槽取走至多 `max_count` 个物品，返回取出栈与槽内剩余栈。
pub fn extract_output(state: &mut FurnaceState, max_count: i32) -> ExtractResult {
    active_extract_output(state, max_count)
}

/// 物品传输联动入口：优先投料（输入槽），不可熔炼/输入槽满时回退燃料槽。
///
/// 返回 [`InsertResult`]：`accepted` 为实际转移数量，`remainder` 为未装入的剩余栈，
/// 调用方据此决定把剩余部分留在漏斗/管道或继续投递到下一容器。
pub fn transfer_into_furnace(
    kind: FurnaceKind,
    state: &mut FurnaceState,
    stack: ItemStack,
) -> InsertResult {
    match effective_smelting_provider() {
        Some(provider) => {
            let input = provider.insert_input(kind, state, stack.clone());
            if input.accepted > 0 {
                input
            } else {
                provider.insert_fuel(state, stack)
            }
        }
        None => {
            let input = default_insert_input(kind, state, stack.clone());
            if input.accepted > 0 {
                input
            } else {
                default_insert_fuel(state, stack)
            }
        }
    }
}

/// 推进指定炉型 1 tick，返回状态是否变化。
pub fn tick_furnace(kind: FurnaceKind, state: &mut FurnaceState) -> bool {
    active_tick_furnace(kind, state)
}

/// 批量推进一批 `(炉型, 熔炉状态)` 1 tick，返回发生状态变化的熔炉数量。
pub fn tick_all<'a>(
    entries: impl IntoIterator<Item = &'a mut (FurnaceKind, FurnaceState)>,
) -> usize {
    let provider = effective_smelting_provider();
    let mut changed = 0;
    for (kind, state) in entries {
        let did_change = match provider.as_deref() {
            Some(provider) => provider.tick_furnace(*kind, state),
            None => state.tick_with_kind(*kind),
        };
        if did_change {
            changed += 1;
        }
    }
    changed
}

/// 打开熔炉菜单的初始帧。
#[must_use]
pub fn open_frames(kind: FurnaceKind) -> Vec<(&'static str, Vec<u8>)> {
    active_open_frames(kind)
}

/// 熔炉 39 槽容器内容帧。
#[must_use]
pub fn content_frame(state: &FurnaceState, inventory: &Inventory) -> (&'static str, Vec<u8>) {
    active_content_frame(state, inventory)
}

/// 熔炉 4 条进度条属性帧。
#[must_use]
pub fn data_frames(state: &FurnaceState) -> Vec<(&'static str, Vec<u8>)> {
    active_data_frames(state)
}
