//! 容器/合成/熔炉/铁砧/改名/告示牌/锻造/砂轮点击（`PlayWorld` 分片实现，零行为变更）。

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use super::*;

/// 熔炉菜单上次同步给玩家的快照，避免每 tick 重复下发完整 39 槽内容。
/// 以 `(PlayWorld 地址, 玩家 UUID)` 隔离，兼容测试中的多 world 实例。
struct FurnaceMenuSnapshot {
    key: (String, i32, i32, i32),
    slots: [ItemStack; 3],
    properties: [(i32, i16); 4],
}

fn furnace_menu_snapshots(
    uuid: &Uuid,
) -> &'static Mutex<HashMap<(usize, Uuid), FurnaceMenuSnapshot>> {
    static SNAPSHOTS: OnceLock<[Mutex<HashMap<(usize, Uuid), FurnaceMenuSnapshot>>; 16]> =
        OnceLock::new();
    let shards = SNAPSHOTS.get_or_init(|| std::array::from_fn(|_| Mutex::new(HashMap::new())));
    &shards[uuid.as_u128() as usize % 16]
}

impl PlayWorld {
    /// 主会话在 `on_tick_for` 的 `tick_furnaces_for_bucket` 之后调用：
    /// 熔炉 tick 产生产物/消耗燃料/输入时，向打开该熔炉界面的玩家推送
    /// `ClientboundContainerSetContentPacket` 与 `ClientboundContainerSetDataPacket`，
    /// 无需关闭再打开界面。
    pub fn furnace_menu_sync_frames(&self, uuid: &Uuid) -> ReplyFrames {
        let active = {
            let guard = self.active_furnace.lock().unwrap_or_else(|e| e.into_inner());
            guard.get(uuid).cloned()
        };
        let key = (self as *const Self as usize, *uuid);
        let Some((dimension, x, y, z)) = active else {
            furnace_menu_snapshots(uuid)
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&key);
            return Vec::new();
        };
        let Some(entity) = self.block_entity(&dimension, x, y, z) else {
            return Vec::new();
        };
        let state = entity.furnace_state(self.registry);
        let inventory = {
            let players = self.players.lock_shard(uuid);
            let Some(session) = players.get(uuid) else {
                return Vec::new();
            };
            session.inventory.clone()
        };
        let snapshot = FurnaceMenuSnapshot {
            key: (dimension, x, y, z),
            slots: state.content_slots(),
            properties: state.container_properties(),
        };
        let previous = furnace_menu_snapshots(uuid)
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key, FurnaceMenuSnapshot {
                key: snapshot.key.clone(),
                slots: snapshot.slots.clone(),
                properties: snapshot.properties,
            });
        let mut out = Vec::new();
        let key_changed = previous
            .as_ref()
            .is_none_or(|prev| prev.key != snapshot.key);
        if key_changed
            || previous
                .as_ref()
                .is_some_and(|prev| prev.slots != snapshot.slots)
        {
            out.push(furnace_content_frame(&state, &inventory));
        }
        if key_changed
            || previous
                .as_ref()
                .is_some_and(|prev| prev.properties != snapshot.properties)
        {
            out.extend(furnace_data_frames(&state));
        }
        out
    }

    fn record_furnace_menu_snapshot(
        &self,
        uuid: &Uuid,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        state: &FurnaceState,
    ) {
        furnace_menu_snapshots(uuid)
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(
                (self as *const Self as usize, *uuid),
                FurnaceMenuSnapshot {
                    key: (dimension.to_string(), x, y, z),
                    slots: state.content_slots(),
                    properties: state.container_properties(),
                },
            );
    }

    /// `ServerboundPlaceRecipePacket`（779 id 39）：配方书点击后按配方填充
    /// 2×2/3×3 合成网格或熔炉输入槽（原版 `ServerPlaceRecipe` 语义）。
    pub fn handle_place_recipe_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(container_id) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(recipe_index) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        let use_max = payload.get(idx).copied().unwrap_or(0) != 0;
        let Ok(recipe_index) = usize::try_from(recipe_index) else {
            return Vec::new();
        };
        let Some(entry) = crafting::recipe_book_entries().get(recipe_index).copied() else {
            return Vec::new();
        };
        if container_id == 0 || container_id == CRAFTING_TABLE_WINDOW_ID {
            let Some((pat_w, pat_h, ingredients)) = crafting::recipe_book_ingredients(entry)
            else {
                return Vec::new();
            };
            let table = container_id == CRAFTING_TABLE_WINDOW_ID;
            let mut players = self.players.lock_shard(uuid);
            let Some(session) = players.get_mut(uuid) else {
                return Vec::new();
            };
            let mut grids = self.crafting_grids.lock().unwrap_or_else(|e| e.into_inner());
            let (inv_grid, table_grid) = grids
                .entry(*uuid)
                .or_insert_with(|| (CraftingGrid::new(2, 2), CraftingGrid::new(3, 3)));
            let grid = if table { table_grid } else { inv_grid };
            let grid_width = grid.width;
            // 原版 ServerPlaceRecipe：先清空合成格并把原有物品退回背包。
            for slot in 0..grid.slot_count() {
                let stack = grid.slot(slot);
                if !stack.is_empty() {
                    session.inventory.add_stack(stack);
                    grid.set_slot(slot, ItemStack::empty());
                }
            }
            if pat_w == 1 && pat_h == 1 {
                for (slot, ingredient) in ingredients
                    .iter()
                    .enumerate()
                    .take(grid.slot_count())
                {
                    let Some(ingredient) = ingredient else {
                        continue;
                    };
                    if let Some(stack) =
                        take_ingredient_from_inventory(&mut session.inventory, *ingredient, 1)
                    {
                        grid.set_slot(slot, stack);
                    }
                }
            } else {
                for y in 0..pat_h.min(grid.height) {
                    for x in 0..pat_w.min(grid_width) {
                        let Some(ingredient) =
                            ingredients.get(y * pat_w + x).copied().flatten()
                        else {
                            continue;
                        };
                        if let Some(stack) =
                            take_ingredient_from_inventory(&mut session.inventory, ingredient, 1)
                        {
                            grid.set_slot(y * grid_width + x, stack);
                        }
                    }
                }
            }
            let content = if table {
                table_crafting_content_payload(grid, &session.inventory)
            } else {
                crafting::inventory_crafting_content_payload(grid, &session.inventory)
            };
            return vec![
                (PACKET_CONTAINER_SET_CONTENT, content),
                (
                    PACKET_SET_CURSOR_ITEM,
                    set_cursor_item_payload(&session.inventory.cursor),
                ),
            ];
        }
        if container_id == FURNACE_WINDOW_ID {
            let Some(input_name) = crafting::recipe_book_smelting_input(entry) else {
                return Vec::new();
            };
            let Some((dimension, x, y, z)) = self
                .active_furnace
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(uuid)
                .cloned()
            else {
                return Vec::new();
            };
            let Some(entity) = self.block_entity(&dimension, x, y, z) else {
                return Vec::new();
            };
            let mut state = entity.furnace_state(self.registry);
            let mut players = self.players.lock_shard(uuid);
            let Some(session) = players.get_mut(uuid) else {
                return Vec::new();
            };
            let amount = if use_max { 64 } else { 1 };
            let Some(stack) = take_ingredient_from_inventory(
                &mut session.inventory,
                crafting::Ingredient::Item(input_name),
                amount,
            ) else {
                return Vec::new();
            };
            let leftover = quick_move_into(std::slice::from_mut(&mut state.input), stack);
            if !leftover.is_empty() {
                let _ = session.inventory.add_stack(leftover);
            }
            let content_frame = furnace_content_frame(&state, &session.inventory);
            let cursor_frame = set_cursor_item_payload(&session.inventory.cursor);
            drop(players);
            self.record_furnace_menu_snapshot(uuid, &dimension, x, y, z, &state);
            let mut entity = entity;
            entity.set_furnace_state(&state, self.registry);
            let mut out = self.set_block_entity(&dimension, entity);
            out.push(content_frame);
            out.extend(furnace_data_frames(&state));
            out.push((PACKET_SET_CURSOR_ITEM, cursor_frame));
            return out;
        }
        Vec::new()
    }

    /// `ServerboundContainerClickPacket`：只解析到 `input`（其后预测槽位与 carried 忽略）。
    pub(super) fn handle_container_click_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(container_id) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        if !(container_id == 0
            || container_id == menu_window_id()
            || container_id == CRAFTING_TABLE_WINDOW_ID
            || container_id == FURNACE_WINDOW_ID
            || container_id == ANVIL_WINDOW_ID
            || container_id == ENCHANTING_WINDOW_ID
            || container_id == GRINDSTONE_WINDOW_ID
            || container_id == SMITHING_WINDOW_ID
            || container_id == BREWING_WINDOW_ID
            || container_id == ENDER_CHEST_WINDOW_ID
            || container_id == BEACON_WINDOW_ID
            || container_id == CONTAINER_WINDOW_ID)
        {
            return Vec::new();
        }
        let Some(_state_id) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(slot) = read_i16_be(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(button) = read_u8(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(input) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        if container_id == menu_window_id() {
            return self.handle_menu_click_for(uuid, slot, button);
        }
        if container_id == CRAFTING_TABLE_WINDOW_ID {
            return self.handle_crafting_table_click_for(uuid, slot, button, input);
        }
        if container_id == FURNACE_WINDOW_ID {
            return self.handle_furnace_click_for(uuid, slot, button, input);
        }
        if container_id == ANVIL_WINDOW_ID {
            return self.handle_anvil_click_for(uuid, slot, button, input);
        }
        if container_id == ENCHANTING_WINDOW_ID {
            return self.handle_enchanting_click_for(uuid, slot, button, input);
        }
        if container_id == GRINDSTONE_WINDOW_ID {
            return self.handle_grindstone_click_for(uuid, slot, button, input);
        }
        if container_id == SMITHING_WINDOW_ID {
            return self.handle_smithing_click_for(uuid, slot, button, input);
        }
        if container_id == BREWING_WINDOW_ID {
            return self.handle_brewing_click_for(uuid, slot, button, input);
        }
        if container_id == ENDER_CHEST_WINDOW_ID {
            return self.handle_ender_chest_click_for(uuid, slot, button, input);
        }
        if container_id == BEACON_WINDOW_ID {
            return self.handle_beacon_click_for(uuid, slot, button, input);
        }
        if container_id == CONTAINER_WINDOW_ID {
            return self.handle_block_container_click_for(uuid, slot, button, input);
        }
        if (0..=4).contains(&slot) {
            return self.handle_inventory_crafting_click_for(uuid, slot, button, input);
        }
        if container_id == 0 && slot == super::combat::OFFHAND_MENU_SLOT {
            let mut players = self.players.lock_shard(uuid);
            let Some(session) = players.get_mut(uuid) else {
                return Vec::new();
            };
            let mut offhand = self.offhand_stack(uuid);
            let mut cursor = session.inventory.cursor.clone();
            if button == 0 {
                std::mem::swap(&mut offhand, &mut cursor);
            } else if button == 1 {
                if cursor.is_empty() && !offhand.is_empty() {
                    cursor = offhand.with_count(1);
                    offhand.count -= 1;
                    if offhand.count <= 0 {
                        offhand = ItemStack::empty();
                    }
                } else if !cursor.is_empty()
                    && (offhand.is_empty()
                        || (offhand.item == cursor.item && offhand.count < crate::player::MAX_STACK))
                {
                    if offhand.is_empty() {
                        offhand = cursor.with_count(1);
                    } else {
                        offhand.count += 1;
                    }
                    cursor.count -= 1;
                    if cursor.count <= 0 {
                        cursor = ItemStack::empty();
                    }
                }
            }
            session.inventory.cursor = cursor;
            self.set_offhand_stack(uuid, offhand.clone());
            return vec![
                (
                    PACKET_SET_CURSOR_ITEM,
                    set_cursor_item_payload(&session.inventory.cursor),
                ),
                (
                    PACKET_CONTAINER_SET_SLOT,
                    container_set_slot_payload(slot, &offhand),
                ),
            ];
        }
        let mut players = self.players.lock_shard(uuid);
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        let creative = session.game_mode.is_creative();
        if !session.inventory.click(slot, button as i8, input, creative) {
            return Vec::new();
        }
        let mut out = Self::inventory_frames(&session.inventory);
        drop(players);
        if external_bridge::has_sink()
            && let Some(player) = self.external_player(uuid) {
                let actions = external_bridge::dispatch(ExternalEvent::ContainerClick {
                    player,
                    slot,
                    button: button as i8,
                });
                out.extend(self.apply_external_actions(uuid, actions));
            }
        out
    }

    pub(super) fn hooks_allow_craft(&self, uuid: &Uuid, grid: &CraftingGrid) -> bool {
        let hooks = self.gameplay_hooks();
        let Some(allow) = hooks.craft_item.as_ref() else {
            return true;
        };
        allow(CraftItemContext {
            player: *uuid,
            recipe_id: grid.recipe_id.unwrap_or_default().to_string(),
            result: grid.result.clone(),
            ingredients: grid
                .slots
                .iter()
                .filter(|slot| !slot.is_empty())
                .cloned()
                .collect(),
        })
    }

    /// 玩家背包 46 槽窗口内 0..=4 的 2×2 合成交互。
    pub(super) fn handle_inventory_crafting_click_for(
        &self,
        uuid: &Uuid,
        slot: i16,
        button: u8,
        input: i32,
    ) -> ReplyFrames {
        let mut players = self.players.lock_shard(uuid);
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        {
            let mut grids = self.crafting_grids.lock().unwrap_or_else(|e| e.into_inner());
            let (grid, _) = grids
                .entry(*uuid)
                .or_insert_with(|| (CraftingGrid::new(2, 2), CraftingGrid::new(3, 3)));
            match slot {
                0 => {
                    if self.hooks_allow_craft(uuid, grid) {
                        if input == 1 {
                            let _ = grid.take_result_batch(&mut session.inventory, 64);
                        } else {
                            let _ = grid.take_result(&mut session.inventory);
                        }
                    }
                }
                1..=4 => apply_grid_cursor_click(
                    grid,
                    (slot - 1) as usize,
                    &mut session.inventory.cursor,
                    button == 1,
                ),
                _ => {}
            }
            vec![
                (
                    PACKET_CONTAINER_SET_CONTENT,
                    crafting::inventory_crafting_content_payload(grid, &session.inventory),
                ),
                (
                    PACKET_SET_CURSOR_ITEM,
                    set_cursor_item_payload(&session.inventory.cursor),
                ),
            ]
        }
    }

    /// 3×3 工作台窗口点击（0 结果、1..9 网格、10..45 玩家背包）。
    pub(super) fn handle_crafting_table_click_for(
        &self,
        uuid: &Uuid,
        slot: i16,
        button: u8,
        input: i32,
    ) -> ReplyFrames {
        let mut players = self.players.lock_shard(uuid);
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        {
            let mut grids = self.crafting_grids.lock().unwrap_or_else(|e| e.into_inner());
            let (_, grid) = grids
                .entry(*uuid)
                .or_insert_with(|| (CraftingGrid::new(2, 2), CraftingGrid::new(3, 3)));
            match slot {
                0 => {
                    if self.hooks_allow_craft(uuid, grid) {
                        if input == 1 {
                            let _ = grid.take_result_batch(&mut session.inventory, 64);
                        } else {
                            let _ = grid.take_result(&mut session.inventory);
                        }
                    }
                }
                1..=9 => apply_grid_cursor_click(
                    grid,
                    (slot - 1) as usize,
                    &mut session.inventory.cursor,
                    button == 1,
                ),
                _ => {
                    if let Some(index) = table_slot_to_inventory(slot) {
                        let creative = session.game_mode.is_creative();
                        let menu_slot = inventory_to_menu_slot(index);
                        let _ = session.inventory.click(menu_slot, button as i8, input, creative);
                    }
                }
            }
            vec![
                (
                    PACKET_CONTAINER_SET_CONTENT,
                    table_crafting_content_payload(grid, &session.inventory),
                ),
                (
                    PACKET_SET_CURSOR_ITEM,
                    set_cursor_item_payload(&session.inventory.cursor),
                ),
            ]
        }
    }

    /// 方块容器窗口点击（`0..size` 容器格，随后 27 主背包 + 9 快捷栏）。
    pub(super) fn handle_block_container_click_for(
        &self,
        uuid: &Uuid,
        slot: i16,
        button: u8,
        input: i32,
    ) -> ReplyFrames {
        let Some((dimension, x, y, z)) = self
            .active_container
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(uuid)
            .cloned()
        else {
            return Vec::new();
        };
        let Some(mut entity) = self.block_entity(&dimension, x, y, z) else {
            return Vec::new();
        };
        if !containers::is_container_block_entity(&entity) {
            return Vec::new();
        }
        let size = entity.container_size();
        let mut items = entity.items(self.registry);
        let mut players = self.players.lock_shard(uuid);
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        if input == 1 {
            // Shift 点击：容器 ↔ 玩家背包整组转移。
            if slot >= 0 && (slot as usize) < size {
                let stack = std::mem::replace(&mut items[slot as usize], ItemStack::empty());
                let leftover = quick_move_into(&mut session.inventory.slots, stack);
                items[slot as usize] = leftover;
            } else if let Some(index) = containers::container_slot_to_inventory(slot, size) {
                let stack = std::mem::replace(
                    &mut session.inventory.slots[index],
                    ItemStack::empty(),
                );
                let leftover = quick_move_into(&mut items, stack);
                session.inventory.slots[index] = leftover;
            } else {
                return Vec::new();
            }
        } else if slot >= 0 && (slot as usize) < size {
            apply_furnace_slot_click(
                &mut items[slot as usize],
                &mut session.inventory.cursor,
                button == 1,
            );
        } else if let Some(index) = containers::container_slot_to_inventory(slot, size) {
            let creative = session.game_mode.is_creative();
            let menu_slot = inventory_to_menu_slot(index);
            let _ = session.inventory.click(menu_slot, (button as i8) & 1, 0, creative);
        } else {
            return Vec::new();
        }
        let content = containers::container_content_payload(&items, &session.inventory);
        let cursor = set_cursor_item_payload(&session.inventory.cursor);
        drop(players);
        entity.set_items(&items, self.registry);
        let _ = self.set_block_entity(&dimension, entity);
        vec![
            (PACKET_CONTAINER_SET_CONTENT, content),
            (PACKET_SET_CURSOR_ITEM, cursor),
        ]
    }

    /// 熔炉窗口点击（0 输入、1 燃料、2 产物、3..38 玩家背包）。
    pub(super) fn handle_furnace_click_for(
        &self,
        uuid: &Uuid,
        slot: i16,
        button: u8,
        input: i32,
    ) -> ReplyFrames {
        let active = self
            .active_furnace
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(uuid)
            .cloned();
        let Some((dimension, x, y, z)) = active else {
            return Vec::new();
        };
        let Some(entity) = self.block_entity(&dimension, x, y, z) else {
            return Vec::new();
        };
        let mut state = entity.furnace_state(self.registry);
        let mut players = self.players.lock_shard(uuid);
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        let cursor = &mut session.inventory.cursor;
        let mut xp_frames = ReplyFrames::new();
        if input == 1 {
            // Shift 点击：槽位 ↔ 玩家背包。
            match slot {
                0..=2 => {
                    let target = match slot {
                        0 => &mut state.input,
                        1 => &mut state.fuel,
                        _ => &mut state.output,
                    };
                    let stack = std::mem::replace(target, ItemStack::empty());
                    *target = quick_move_into(&mut session.inventory.slots, stack);
                }
                _ => {
                    let inv_index = match slot {
                        3..=29 => Some((slot - 3) as usize + 9),
                        30..=38 => Some((slot - 30) as usize),
                        _ => None,
                    };
                    if let Some(index) = inv_index {
                        let stack = std::mem::replace(
                            &mut session.inventory.slots[index],
                            ItemStack::empty(),
                        );
                        let leftover = if let Some(provider) = furnace::effective_smelting_provider() {
                            let kind = furnace::FurnaceKind::from_entity_type(entity.entity_type);
                            let input = provider.insert_input(kind, &mut state, stack.clone());
                            if input.accepted > 0 {
                                input.remainder
                            } else {
                                provider.insert_fuel(&mut state, stack.clone()).remainder
                            }
                        } else {
                            let kind = furnace::FurnaceKind::from_entity_type(entity.entity_type);
                            let smeltable = furnace::recipe_for_input(stack.item)
                                .is_some_and(|recipe| kind.allows(recipe.input));
                            let fuel = furnace::fuel_ticks(&stack) > 0;
                            let input_fits = state.input.is_empty()
                                || (state.input.item == stack.item
                                    && state.input.count < crate::player::MAX_STACK);
                            let fuel_fits = state.fuel.is_empty()
                                || (state.fuel.item == stack.item
                                    && state.fuel.count < crate::player::MAX_STACK);
                            if smeltable && input_fits {
                                quick_move_into(std::slice::from_mut(&mut state.input), stack)
                            } else if fuel && fuel_fits {
                                quick_move_into(std::slice::from_mut(&mut state.fuel), stack)
                            } else {
                                stack
                            }
                        };
                        session.inventory.slots[index] = leftover;
                    }
                }
            }
        } else {
        match slot {
            0 | 1 => {
                let target = if slot == 0 {
                    &mut state.input
                } else {
                    &mut state.fuel
                };
                apply_furnace_slot_click(target, cursor, button == 1);
            }
            2 => {
                if !state.output.is_empty() && (cursor.is_empty() || cursor.item == state.output.item) {
                    let take = if button == 1 { 1 } else { state.output.count };
                    let remaining = state.output.count - take;
                    let output_item = state.output.item;
                    cursor.count += take;
                    cursor.name = state.output.name.clone();
                    cursor.lore = state.output.lore.clone();
                    cursor.enchantments = state.output.enchantments.clone();
                    cursor.custom_model_data = state.output.custom_model_data;
                    cursor.damage = state.output.damage;
                    cursor.potion = state.output.potion.clone();
                    cursor.item = state.output.item;
                    state.output = if remaining > 0 {
                        state.output.with_count(remaining)
                    } else {
                        ItemStack::empty()
                    };
                    if session.game_mode.is_survival_like() {
                        let xp = furnace::active_experience_for_output(output_item);
                        if xp > 0.0 {
                            let gain = (xp * take as f32).round().max(1.0) as i32;
                            let total = session.xp_total.saturating_add(gain);
                            let (progress, level, total) = xp_state_for_total(total);
                            session.xp_progress = progress;
                            session.xp_level = level;
                            session.xp_total = total;
                            session.last_xp_sent = (progress, level, total);
                            xp_frames.push((
                                PACKET_SET_EXPERIENCE,
                                set_experience_payload(progress, level, total),
                            ));
                        }
                    }
                }
            }
            _ => {
                let inv_index = match slot {
                    3..=29 => Some((slot - 3) as usize + 9),
                    30..=38 => Some((slot - 30) as usize),
                    _ => None,
                };
                if let Some(index) = inv_index {
                    let creative = session.game_mode.is_creative();
                    let menu_slot = inventory_to_menu_slot(index);
                    let _ = session.inventory.click(menu_slot, (button as i8) & 1, 0, creative);
                }
            }
        }
        }
        let content_frame = furnace_content_frame(&state, &session.inventory);
        let cursor_frame = set_cursor_item_payload(&session.inventory.cursor);
        drop(players);
        self.record_furnace_menu_snapshot(uuid, &dimension, x, y, z, &state);
        let mut entity = entity;
        entity.set_furnace_state(&state, self.registry);
        let mut out = self.set_block_entity(&dimension, entity);
        out.push(content_frame);
        out.extend(furnace_data_frames(&state));
        out.push((PACKET_SET_CURSOR_ITEM, cursor_frame));
        out.extend(xp_frames);
        out
    }

    /// 铁砧改名包（`minecraft:rename_item`）：更新重命名文本并刷新产物预览。
    pub(super) fn handle_rename_item_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(name) = read_string(payload, &mut idx) else {
            return Vec::new();
        };
        let session = {
            let mut anvils = self.anvils.lock().unwrap_or_else(|e| e.into_inner());
            let Some(session) = anvils.get_mut(uuid) else {
                return Vec::new();
            };
            session.rename = Some(name);
            session.clone()
        };
        let players = self.players.lock_shard(uuid);
        let Some(player) = players.get(uuid) else {
            return Vec::new();
        };
        vec![
            anvil::anvil_content_frame(&session, &player.inventory),
            anvil::anvil_cost_frame(&session),
        ]
    }

    /// 告示牌文本提交（`minecraft:sign_update`）：BlockPos + 4 行文本 + 正反面槽位。
    pub(super) fn handle_sign_update_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(packed) = read_i64_be(payload, &mut idx) else {
            return Vec::new();
        };
        let mut lines: [String; 4] = std::array::from_fn(|_| String::new());
        for line in &mut lines {
            let Some(raw) = read_string(payload, &mut idx) else {
                return Vec::new();
            };
            *line = raw
                .replace(['\r', '\n'], " ")
                .chars()
                .take(384)
                .collect();
        }
        let Some(slot) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        if slot != 1 {
            return Vec::new();
        }
        let dimension = {
            let players = self.players.lock_shard(uuid);
            let Some(session) = players.get(uuid) else {
                return Vec::new();
            };
            session.dimension.clone()
        };
        let (x, y, z) = unpack_block_pos(packed);
        let Some(mut entity) = self.block_entity(&dimension, x, y, z) else {
            return Vec::new();
        };
        if !matches!(
            entity.entity_type,
            block_entities::TYPE_SIGN | block_entities::TYPE_HANGING_SIGN
        ) {
            return Vec::new();
        }
        entity.set_sign_lines(lines);
        let frames = self.set_block_entity(&dimension, entity);
        let mut out = ReplyFrames::new();
        self.deliver_frames_in_dimension(uuid, &dimension, &frames, &mut out);
        out
    }

    /// 锻造台窗口点击（0 模板、1 基础、2 附加、3 产物、4..39 玩家背包）。
    pub(super) fn handle_smithing_click_for(
        &self,
        uuid: &Uuid,
        slot: i16,
        button: u8,
        input: i32,
    ) -> ReplyFrames {
        let mut players = self.players.lock_shard(uuid);
        let Some(player) = players.get_mut(uuid) else {
            return Vec::new();
        };
        let mut sessions = self
            .smithing_sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let Some(session) = sessions.get_mut(uuid) else {
            return Vec::new();
        };
        let inv_index = match slot {
            4..=30 => Some((slot - 4) as usize + 9),
            31..=39 => Some((slot - 31) as usize),
            _ => None,
        };
        if input == 1 {
            if (0..=2).contains(&slot) {
                let target = match slot {
                    0 => &mut session.template,
                    1 => &mut session.base,
                    _ => &mut session.addition,
                };
                let stack = std::mem::replace(target, ItemStack::empty());
                *target = quick_move_into(&mut player.inventory.slots, stack);
            } else if slot == 3 {
                if let Some(result) =
                    smithing::smith(&session.template, &session.base, &session.addition)
                {
                    let leftover = quick_move_into(&mut player.inventory.slots, result);
                    if leftover.is_empty() {
                        for input in [
                            &mut session.template,
                            &mut session.base,
                            &mut session.addition,
                        ] {
                            input.count -= 1;
                            if input.count <= 0 {
                                *input = ItemStack::empty();
                            }
                        }
                    }
                }
            } else if let Some(index) = inv_index {
                let stack = std::mem::replace(
                    &mut player.inventory.slots[index],
                    ItemStack::empty(),
                );
                let leftover = if session.template.is_empty()
                    && self
                        .registry
                        .item(stack.item)
                        .is_some_and(|info| info.name == "minecraft:netherite_upgrade_smithing_template")
                {
                    quick_move_into(std::slice::from_mut(&mut session.template), stack)
                } else if session.base.is_empty() {
                    quick_move_into(std::slice::from_mut(&mut session.base), stack)
                } else if session.addition.is_empty()
                    && self
                        .registry
                        .item(stack.item)
                        .is_some_and(|info| info.name == "minecraft:netherite_ingot")
                {
                    quick_move_into(std::slice::from_mut(&mut session.addition), stack)
                } else {
                    stack
                };
                player.inventory.slots[index] = leftover;
            }
        } else {
        match slot {
            0..=2 => {
                let target = match slot {
                    0 => &mut session.template,
                    1 => &mut session.base,
                    _ => &mut session.addition,
                };
                apply_furnace_slot_click(target, &mut player.inventory.cursor, button == 1);
            }
            3 => {
                if let Some(result) =
                    smithing::smith(&session.template, &session.base, &session.addition)
                {
                    let cursor = &mut player.inventory.cursor;
                    let cursor_fits = cursor.is_empty()
                        || (cursor.item == result.item
                            && cursor.name == result.name
                            && cursor.lore == result.lore
                            && cursor.enchantments == result.enchantments
                            && cursor.custom_model_data == result.custom_model_data
                            && cursor.damage == result.damage
                            && cursor.potion == result.potion
                            && cursor.count < crate::player::MAX_STACK);
                    if cursor_fits {
                        if cursor.is_empty() {
                            *cursor = result;
                        } else {
                            cursor.count += 1;
                        }
                        for input in [
                            &mut session.template,
                            &mut session.base,
                            &mut session.addition,
                        ] {
                            input.count -= 1;
                            if input.count <= 0 {
                                *input = ItemStack::empty();
                            }
                        }
                    }
                }
            }
            _ => {
                if let Some(index) = inv_index {
                    let creative = player.game_mode.is_creative();
                    let menu_slot = inventory_to_menu_slot(index);
                    let _ = player.inventory.click(menu_slot, (button as i8) & 1, 0, creative);
                }
            }
        }
        }
        let content_frame = smithing::smithing_content_frame(session, &player.inventory);
        let cursor_frame = set_cursor_item_payload(&player.inventory.cursor);
        drop(sessions);
        drop(players);
        vec![
            content_frame,
            (PACKET_SET_CURSOR_ITEM, cursor_frame),
        ]
    }

    /// 砂轮窗口点击（0/1 输入、2 产物、3..38 玩家背包）。
    pub(super) fn handle_grindstone_click_for(
        &self,
        uuid: &Uuid,
        slot: i16,
        button: u8,
        input: i32,
    ) -> ReplyFrames {
        let mut players = self.players.lock_shard(uuid);
        let Some(player) = players.get_mut(uuid) else {
            return Vec::new();
        };
        let mut sessions = self.grindstones.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = sessions.get_mut(uuid) else {
            return Vec::new();
        };
        let mut xp_frames = ReplyFrames::new();
        let inv_index = match slot {
            3..=29 => Some((slot - 3) as usize + 9),
            30..=38 => Some((slot - 30) as usize),
            _ => None,
        };
        if input == 1 {
            if slot == 0 || slot == 1 {
                let target = if slot == 0 {
                    &mut session.left
                } else {
                    &mut session.right
                };
                let stack = std::mem::replace(target, ItemStack::empty());
                *target = quick_move_into(&mut player.inventory.slots, stack);
            } else if slot == 2 {
                if let Some(result) = grindstone::grind(&session.left, &session.right) {
                    let leftover = quick_move_into(&mut player.inventory.slots, result.stack);
                    if leftover.is_empty() {
                        session.left.count -= 1;
                        if session.left.count <= 0 {
                            session.left = ItemStack::empty();
                        }
                        if !session.right.is_empty() {
                            session.right.count -= 1;
                            if session.right.count <= 0 {
                                session.right = ItemStack::empty();
                            }
                        }
                        if player.game_mode.is_survival_like() && result.xp > 0 {
                            let total = player.xp_total.saturating_add(result.xp);
                            let (progress, level, total) = xp_state_for_total(total);
                            player.xp_progress = progress;
                            player.xp_level = level;
                            player.xp_total = total;
                            player.last_xp_sent = (progress, level, total);
                            xp_frames.push((
                                PACKET_SET_EXPERIENCE,
                                set_experience_payload(progress, level, total),
                            ));
                        }
                    }
                }
            } else if let Some(index) = inv_index {
                let stack = std::mem::replace(
                    &mut player.inventory.slots[index],
                    ItemStack::empty(),
                );
                let leftover = if session.left.is_empty() {
                    quick_move_into(std::slice::from_mut(&mut session.left), stack)
                } else if session.right.is_empty()
                    && session.left.item == stack.item
                    && session.left.potion == stack.potion
                {
                    quick_move_into(std::slice::from_mut(&mut session.right), stack)
                } else {
                    stack
                };
                player.inventory.slots[index] = leftover;
            }
        } else {
        match slot {
            0 | 1 => {
                let target = if slot == 0 {
                    &mut session.left
                } else {
                    &mut session.right
                };
                apply_furnace_slot_click(target, &mut player.inventory.cursor, button == 1);
            }
            2 => {
                if let Some(result) = grindstone::grind(&session.left, &session.right) {
                    let cursor = &mut player.inventory.cursor;
                    let cursor_fits = cursor.is_empty()
                        || (cursor.item == result.stack.item
                            && cursor.name == result.stack.name
                            && cursor.lore == result.stack.lore
                            && cursor.enchantments == result.stack.enchantments
                            && cursor.custom_model_data == result.stack.custom_model_data
                            && cursor.damage == result.stack.damage
                            && cursor.potion == result.stack.potion
                            && cursor.count + result.stack.count
                                <= crate::player::MAX_STACK);
                    if cursor_fits {
                        if cursor.is_empty() {
                            *cursor = result.stack.clone();
                        } else {
                            cursor.count += result.stack.count;
                        }
                        session.left.count -= 1;
                        if session.left.count <= 0 {
                            session.left = ItemStack::empty();
                        }
                        if !session.right.is_empty() {
                            session.right.count -= 1;
                            if session.right.count <= 0 {
                                session.right = ItemStack::empty();
                            }
                        }
                        if player.game_mode.is_survival_like() && result.xp > 0 {
                            let total = player.xp_total.saturating_add(result.xp);
                            let (progress, level, total) = xp_state_for_total(total);
                            player.xp_progress = progress;
                            player.xp_level = level;
                            player.xp_total = total;
                            player.last_xp_sent = (progress, level, total);
                            xp_frames.push((
                                PACKET_SET_EXPERIENCE,
                                set_experience_payload(progress, level, total),
                            ));
                        }
                    }
                }
            }
            _ => {
                if let Some(index) = inv_index {
                    let creative = player.game_mode.is_creative();
                    let menu_slot = inventory_to_menu_slot(index);
                    let _ = player.inventory.click(menu_slot, (button as i8) & 1, 0, creative);
                }
            }
        }
        }
        let content_frame = grindstone::grindstone_content_frame(session, &player.inventory);
        let cursor_frame = set_cursor_item_payload(&player.inventory.cursor);
        drop(sessions);
        drop(players);
        let mut out = vec![content_frame];
        out.push((PACKET_SET_CURSOR_ITEM, cursor_frame));
        out.extend(xp_frames);
        out
    }

    /// 铁砧窗口点击（0 左输入、1 右输入、2 产物、3..38 玩家背包）。
    pub(super) fn handle_anvil_click_for(
        &self,
        uuid: &Uuid,
        slot: i16,
        button: u8,
        input: i32,
    ) -> ReplyFrames {
        let mut players = self.players.lock_shard(uuid);
        let Some(player) = players.get_mut(uuid) else {
            return Vec::new();
        };
        let mut anvils = self.anvils.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = anvils.get_mut(uuid) else {
            return Vec::new();
        };
        let inv_index = match slot {
            3..=29 => Some((slot - 3) as usize + 9),
            30..=38 => Some((slot - 30) as usize),
            _ => None,
        };
        let mut xp_frames = ReplyFrames::new();
        if input == 1 {
            if slot == 0 || slot == 1 {
                let target = if slot == 0 {
                    &mut session.left
                } else {
                    &mut session.right
                };
                let stack = std::mem::replace(target, ItemStack::empty());
                *target = quick_move_into(&mut player.inventory.slots, stack);
            } else if slot == 2 {
                if let Ok(result) = anvil::combine(
                    &session.left,
                    &session.right,
                    session.rename.as_deref(),
                ) {
                    let can_afford = !player.game_mode.is_survival_like()
                        || player.xp_level >= result.cost;
                    let leftover = quick_move_into(&mut player.inventory.slots, result.stack);
                    if can_afford && leftover.is_empty() {
                        session.left = ItemStack::empty();
                        if result.consume_right {
                            session.right.count -= 1;
                            if session.right.count <= 0 {
                                session.right = ItemStack::empty();
                            }
                        }
                        if player.game_mode.is_survival_like() && result.cost > 0 {
                            let new_level = (player.xp_level - result.cost).max(0);
                            let total = xp_total_for_level_progress(
                                new_level,
                                player.xp_progress,
                            );
                            let (progress, level, total) = xp_state_for_total(total);
                            player.xp_progress = progress;
                            player.xp_level = level;
                            player.xp_total = total;
                            player.last_xp_sent = (progress, level, total);
                            xp_frames.push((
                                PACKET_SET_EXPERIENCE,
                                set_experience_payload(progress, level, total),
                            ));
                        }
                    }
                }
            } else if let Some(index) = inv_index {
                let stack = std::mem::replace(
                    &mut player.inventory.slots[index],
                    ItemStack::empty(),
                );
                let leftover = if session.left.is_empty() {
                    quick_move_into(std::slice::from_mut(&mut session.left), stack)
                } else if session.right.is_empty() {
                    quick_move_into(std::slice::from_mut(&mut session.right), stack)
                } else {
                    stack
                };
                player.inventory.slots[index] = leftover;
            }
        } else {
        match slot {
            0 | 1 => {
                let target = if slot == 0 {
                    &mut session.left
                } else {
                    &mut session.right
                };
                apply_furnace_slot_click(target, &mut player.inventory.cursor, button == 1);
            }
            2 => {
                if let Ok(result) = anvil::combine(
                    &session.left,
                    &session.right,
                    session.rename.as_deref(),
                ) {
                    let survival = player.game_mode.is_survival_like();
                    let can_afford = !survival || player.xp_level >= result.cost;
                    let cursor = &mut player.inventory.cursor;
                    let cursor_fits = cursor.is_empty()
                        || (cursor.item == result.stack.item
                            && cursor.name == result.stack.name
                            && cursor.lore == result.stack.lore
                            && cursor.enchantments == result.stack.enchantments
                            && cursor.custom_model_data == result.stack.custom_model_data
                            && cursor.damage == result.stack.damage
                            && cursor.potion == result.stack.potion
                            && cursor.count + result.stack.count
                                <= crate::player::MAX_STACK);
                    if can_afford && cursor_fits {
                        if cursor.is_empty() {
                            *cursor = result.stack.clone();
                        } else {
                            cursor.count += result.stack.count;
                        }
                        session.left = ItemStack::empty();
                        if result.consume_right {
                            session.right.count -= 1;
                            if session.right.count <= 0 {
                                session.right = ItemStack::empty();
                            }
                        }
                        if survival && result.cost > 0 {
                            let new_level = (player.xp_level - result.cost).max(0);
                            let total = xp_total_for_level_progress(
                                new_level,
                                player.xp_progress,
                            );
                            let (progress, level, total) = xp_state_for_total(total);
                            player.xp_progress = progress;
                            player.xp_level = level;
                            player.xp_total = total;
                            player.last_xp_sent = (progress, level, total);
                            xp_frames.push((
                                PACKET_SET_EXPERIENCE,
                                set_experience_payload(progress, level, total),
                            ));
                        }
                    }
                }
            }
            _ => {
                if let Some(index) = inv_index {
                    let creative = player.game_mode.is_creative();
                    let menu_slot = inventory_to_menu_slot(index);
                    let _ = player.inventory.click(menu_slot, (button as i8) & 1, 0, creative);
                }
            }
        }
        }
        let content_frame = anvil::anvil_content_frame(session, &player.inventory);
        let cost_frame = anvil::anvil_cost_frame(session);
        let cursor_frame = set_cursor_item_payload(&player.inventory.cursor);
        drop(anvils);
        drop(players);
        let mut out = vec![content_frame, cost_frame];
        out.push((PACKET_SET_CURSOR_ITEM, cursor_frame));
        out.extend(xp_frames);
        out
    }

}

/// 从玩家背包取一份与配方原料匹配的最小可用堆（原版 `ServerPlaceRecipe` 取原料语义）。
fn take_ingredient_from_inventory(
    inventory: &mut Inventory,
    ingredient: crafting::Ingredient,
    max: i32,
) -> Option<ItemStack> {
    let registry = Registry::get();
    let index = inventory.slots.iter().position(|stack| {
        !stack.is_empty()
            && ingredient.matches(crate::furnace::item_name(registry, stack.item))
    })?;
    let take = max.min(inventory.slots[index].count);
    let mut stack = inventory.slots[index].with_count(take);
    inventory.slots[index].count -= take;
    if inventory.slots[index].count <= 0 {
        inventory.slots[index] = ItemStack::empty();
    }
    stack.count = take;
    Some(stack)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::{PACKET_CONTAINER_SET_DATA, read_i16_be, read_item_stack, write_varint};
    use crate::world::tests_common::{TEST_LOCK, container_click, frame_count, test_world, use_item_on};

    fn place_recipe_body(container_id: i32, recipe_index: i32, use_max: bool) -> Vec<u8> {
        let mut body = Vec::new();
        write_varint(&mut body, container_id);
        write_varint(&mut body, recipe_index);
        body.push(u8::from(use_max));
        body
    }

    fn furnace_content_slots(payload: &[u8]) -> [Option<(u32, i32)>; 3] {
        let mut pos = 0;
        assert_eq!(read_varint(payload, &mut pos), Some(FURNACE_WINDOW_ID));
        assert_eq!(read_varint(payload, &mut pos), Some(0));
        assert_eq!(read_varint(payload, &mut pos), Some(39));
        [
            read_item_stack(payload, &mut pos),
            read_item_stack(payload, &mut pos),
            read_item_stack(payload, &mut pos),
        ]
    }

    #[test]
    fn furnace_menu_sync_frames_pushes_output_to_open_player_without_reopening() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(1717);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let raw_iron = registry.item_id("minecraft:raw_iron").unwrap();
        let coal = registry.item_id("minecraft:coal").unwrap();
        let iron_ingot = registry.item_id("minecraft:iron_ingot").unwrap();
        let furnace_state = registry
            .item(registry.item_id("minecraft:furnace").unwrap())
            .unwrap()
            .block_state_id as u32;
        world.set_block_in(OVERWORLD, 8, 64, 8, furnace_state);
        let state = FurnaceState {
            input: ItemStack::new(raw_iron, 1),
            fuel: ItemStack::new(coal, 1),
            ..FurnaceState::default()
        };
        world.set_furnace_state_at(OVERWORLD, 8, 64, 8, &state);
        let opened = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 1));
        assert_eq!(frame_count(&opened, crate::codec::PACKET_OPEN_SCREEN), 1);
        assert_eq!(frame_count(&opened, PACKET_CONTAINER_SET_CONTENT), 1);
        // 建立同步快照基线。
        let _ = world.furnace_menu_sync_frames(&alice);

        // 原版煤 1600 tick、普通熔炉 200 tick 烧完 1 粗铁 → 1 铁锭。
        for _ in 0..furnace::COOK_TIME_TICKS {
            assert!(world.tick_furnace_at(OVERWORLD, 8, 64, 8));
        }
        assert_eq!(
            world.furnace_state_at(OVERWORLD, 8, 64, 8).unwrap().output,
            ItemStack::new(iron_ingot, 1)
        );

        let frames = world.furnace_menu_sync_frames(&alice);
        let content: Vec<&Vec<u8>> = frames
            .iter()
            .filter(|(name, _)| *name == PACKET_CONTAINER_SET_CONTENT)
            .map(|(_, payload)| payload)
            .collect();
        assert_eq!(content.len(), 1, "产出出现时立刻下发容器内容帧");
        assert_eq!(
            furnace_content_slots(content[0]),
            [Some((0, 0)), Some((0, 0)), Some((iron_ingot, 1))]
        );
        let data: Vec<&Vec<u8>> = frames
            .iter()
            .filter(|(name, _)| *name == PACKET_CONTAINER_SET_DATA)
            .map(|(_, payload)| payload)
            .collect();
        assert_eq!(data.len(), 4);
        let property = |payload: &Vec<u8>| {
            let mut pos = 0;
            assert_eq!(read_varint(payload, &mut pos), Some(FURNACE_WINDOW_ID));
            let prop = read_i16_be(payload, &mut pos).unwrap();
            let value = read_i16_be(payload, &mut pos).unwrap();
            (prop, value)
        };
        assert_eq!(
            data.iter().map(|p| property(p)).collect::<Vec<_>>(),
            vec![(0, 1400), (1, 1600), (2, 0), (3, 200)]
        );

        // 无状态变化时不重复下发；点击取走产物后快照同步也不重复下发。
        assert!(world.furnace_menu_sync_frames(&alice).is_empty());
        let clicked = world.handle_inbound_for(&alice, &container_click(FURNACE_WINDOW_ID, 2, 0));
        assert_eq!(frame_count(&clicked, PACKET_CONTAINER_SET_CONTENT), 1);
        assert!(world.furnace_menu_sync_frames(&alice).is_empty());
        assert!(world.furnace_state_at(OVERWORLD, 8, 64, 8).unwrap().output.is_empty());
    }

    #[test]
    fn place_recipe_from_recipe_book_fills_crafting_grid_and_furnace_input() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let bob = Uuid::from_u128(1718);
        world.spawn_frames_for(&bob, "Bob");
        let registry = Registry::get();
        let oak_log = registry.item_id("minecraft:oak_log").unwrap();
        let oak_planks = registry.item_id("minecraft:oak_planks").unwrap();
        let stick = registry.item_id("minecraft:stick").unwrap();
        let raw_iron = registry.item_id("minecraft:raw_iron").unwrap();
        {
            let mut players = world.players.lock_shard(&bob);
            let session = players.get_mut(&bob).unwrap();
            session.inventory.set(0, ItemStack::new(oak_log, 2));
            session.inventory.set(1, ItemStack::new(oak_planks, 4));
            session.inventory.set(2, ItemStack::new(raw_iron, 3));
        }
        let entries = crafting::recipe_book_entries();
        let index = |predicate: &dyn Fn(crafting::RecipeBookEntry) -> bool| {
            entries.iter().position(|e| predicate(*e)).unwrap() as i32
        };
        let oak_planks_index = index(&|entry| match entry {
            crafting::RecipeBookEntry::Crafting(i) => {
                crafting::recipe_id_at(i) == Some("minecraft:oak_planks")
            }
            _ => false,
        });
        let stick_index = index(&|entry| match entry {
            crafting::RecipeBookEntry::Crafting(i) => {
                crafting::recipe_id_at(i) == Some("minecraft:stick")
            }
            _ => false,
        });
        let raw_iron_index = index(&|entry| match entry {
            crafting::RecipeBookEntry::Smelting(i) => {
                furnace::smelting_recipes()[i].input == "minecraft:raw_iron"
            }
            _ => false,
        });

        // 工作台 3×3：配方书点击 oak_planks（shapeless）→ 网格格 0 放橡木原木，结果槽 4 橡木木板。
        let frames = world.handle_place_recipe_for(
            &bob,
            &place_recipe_body(CRAFTING_TABLE_WINDOW_ID, oak_planks_index, false),
        );
        let content = frames
            .iter()
            .find(|(name, _)| *name == PACKET_CONTAINER_SET_CONTENT)
            .map(|(_, payload)| payload)
            .unwrap();
        let mut pos = 0;
        assert_eq!(read_varint(content, &mut pos), Some(CRAFTING_TABLE_WINDOW_ID));
        assert_eq!(read_varint(content, &mut pos), Some(0));
        assert_eq!(read_varint(content, &mut pos), Some(46));
        assert_eq!(read_item_stack(content, &mut pos), Some((oak_planks, 4))); // result
        assert_eq!(read_item_stack(content, &mut pos), Some((oak_log, 1))); // grid slot 0
        assert_eq!(world.crafting_grid(&bob, true).result.item, oak_planks);
        assert_eq!(world.crafting_grid(&bob, true).result.count, 4);
        assert_eq!(world.players.lock_shard(&bob).get(&bob).unwrap().inventory.get(0).count, 1);

        // 配方书点击 stick（shaped 1×2）→ 先退回上一网格物品，再在 (0,0)/(0,1) 放木板。
        let frames = world.handle_place_recipe_for(
            &bob,
            &place_recipe_body(CRAFTING_TABLE_WINDOW_ID, stick_index, false),
        );
        let content = frames
            .iter()
            .find(|(name, _)| *name == PACKET_CONTAINER_SET_CONTENT)
            .map(|(_, payload)| payload)
            .unwrap();
        let mut pos = 0;
        assert_eq!(read_varint(content, &mut pos), Some(CRAFTING_TABLE_WINDOW_ID));
        assert_eq!(read_varint(content, &mut pos), Some(0));
        assert_eq!(read_varint(content, &mut pos), Some(46));
        assert_eq!(read_item_stack(content, &mut pos), Some((stick, 4)));
        assert_eq!(read_item_stack(content, &mut pos), Some((oak_planks, 1)));
        assert_eq!(read_item_stack(content, &mut pos), Some((0, 0)));
        assert_eq!(read_item_stack(content, &mut pos), Some((0, 0)));
        assert_eq!(read_item_stack(content, &mut pos), Some((oak_planks, 1)));
        assert_eq!(world.crafting_grid(&bob, true).result.item, stick);

        // 熔炉界面点击熔炼配方（shift）→ 输入槽填充背包中的 3 个粗铁。
        let furnace_state = registry
            .item(registry.item_id("minecraft:furnace").unwrap())
            .unwrap()
            .block_state_id as u32;
        world.set_block_in(OVERWORLD, 8, 64, 8, furnace_state);
        let opened = world.handle_inbound_for(&bob, &use_item_on(0, (8, 64, 8), 1, 1));
        assert_eq!(frame_count(&opened, crate::codec::PACKET_OPEN_SCREEN), 1);
        let frames = world.handle_place_recipe_for(
            &bob,
            &place_recipe_body(FURNACE_WINDOW_ID, raw_iron_index, true),
        );
        let content = frames
            .iter()
            .find(|(name, _)| *name == PACKET_CONTAINER_SET_CONTENT)
            .map(|(_, payload)| payload)
            .unwrap();
        assert_eq!(
            furnace_content_slots(content),
            [Some((raw_iron, 3)), Some((0, 0)), Some((0, 0))]
        );
        assert_eq!(
            world.furnace_state_at(OVERWORLD, 8, 64, 8).unwrap().input,
            ItemStack::new(raw_iron, 3)
        );
    }
}
