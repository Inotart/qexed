//! 合成入口、骨粉、床与信标（`PlayWorld` 分片实现，零行为变更）。

use super::*;

impl PlayWorld {
    /// 玩家合成网格快照（`table=false` 为背包 2×2，`true` 为工作台 3×3）。
    pub fn crafting_grid(&self, uuid: &Uuid, table: bool) -> CraftingGrid {
        let grids = self.crafting_grids.lock().unwrap_or_else(|e| e.into_inner());
        let entry = grids
            .get(uuid)
            .map(|(inv, work)| if table { work } else { inv });
        entry
            .cloned()
            .unwrap_or_else(|| CraftingGrid::new(if table { 3 } else { 2 }, if table { 3 } else { 2 }))
    }

    pub fn set_crafting_grid_slot(
        &self,
        uuid: &Uuid,
        table: bool,
        index: usize,
        stack: ItemStack,
    ) -> bool {
        let mut grids = self.crafting_grids.lock().unwrap_or_else(|e| e.into_inner());
        let (inv, work) = grids
            .entry(*uuid)
            .or_insert_with(|| (CraftingGrid::new(2, 2), CraftingGrid::new(3, 3)));
        let grid = if table { work } else { inv };
        grid.set_slot(index, stack)
    }

    /// 公开合成入口（供菜单与后续事件桥调用）：匹配当前网格、消耗原料并将产物加入背包。
    pub fn craft(&self, uuid: &Uuid, width: usize, height: usize) -> Option<ItemStack> {
        let table = width >= 3 && height >= 3;
        let hooks = self.gameplay_hooks();
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let session = players.get_mut(uuid)?;
        let mut grids = self.crafting_grids.lock().unwrap_or_else(|e| e.into_inner());
        let (inv, work) = grids
            .entry(*uuid)
            .or_insert_with(|| (CraftingGrid::new(2, 2), CraftingGrid::new(3, 3)));
        let grid = if table { work } else { inv };
        if grid.result.is_empty() {
            return None;
        }
        if let Some(allow) = hooks.craft_item.as_ref() {
            let ingredients = grid
                .slots
                .iter()
                .filter(|slot| !slot.is_empty())
                .cloned()
                .collect();
            let ctx = CraftItemContext {
                player: *uuid,
                recipe_id: grid.recipe_id.unwrap_or_default().to_string(),
                result: grid.result.clone(),
                ingredients,
            };
            if !allow(ctx) {
                return None;
            }
        }
        grid.take_result(&mut session.inventory)
    }

    /// 合成并返回需要下发的背包/网格同步帧。
    pub fn craft_frames(&self, uuid: &Uuid, width: usize, height: usize) -> ReplyFrames {
        let table = width >= 3 && height >= 3;
        let crafted = self.craft(uuid, width, height);
        if crafted.is_none() {
            return Vec::new();
        }
        let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = players.get(uuid) else {
            return Vec::new();
        };
        let grid = self.crafting_grid(uuid, table);
        let content = if table {
            table_crafting_content_payload(&grid, &session.inventory)
        } else {
            crafting::inventory_crafting_content_payload(&grid, &session.inventory)
        };
        vec![
            (PACKET_CONTAINER_SET_CONTENT, content),
            (PACKET_SET_CURSOR_ITEM, set_cursor_item_payload(&session.inventory.cursor)),
        ]
    }

    /// 打开 3×3 工作台窗口（供菜单与后续事件桥调用）。
    pub fn open_crafting_table_for(&self, uuid: &Uuid) -> ReplyFrames {
        let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = players.get(uuid) else {
            return Vec::new();
        };
        let grid = self.crafting_grid(uuid, true);
        let mut out = crafting::crafting_open_frames(CRAFTING_TABLE_WINDOW_ID, "Crafting Table");
        out.push((
            PACKET_CONTAINER_SET_CONTENT,
            table_crafting_content_payload(&grid, &session.inventory),
        ));
        out
    }

    /// 打开熔炉窗口并绑定方块实体坐标。
    pub fn open_furnace_for(
        &self,
        uuid: &Uuid,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
    ) -> ReplyFrames {
        let Some(dimension) = dimension::normalize(dimension) else {
            return Vec::new();
        };
        self.active_furnace
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(*uuid, (dimension.clone(), x, y, z));
        let mut out = furnace::furnace_open_frames();
        if let Some(state) = self.furnace_state_at(&dimension, x, y, z) {
            let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(session) = players.get(uuid) {
                out.push(furnace_content_frame(&state, &session.inventory));
            }
            out.extend(furnace_data_frames(&state));
        }
        out
    }

    /// 骨粉催熟：推进目标作物 age（确定性 2..=5），生存消耗 1 个骨粉并广播方块更新。
    pub(super) fn apply_bone_meal_for(
        &self,
        uuid: &Uuid,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        sequence: i32,
    ) -> ReplyFrames {
        let mut out = ReplyFrames::new();
        let Some(current) = self.get_block_in(dimension, x, y, z) else {
            return Vec::new();
        };
        let Some(name) = self.registry.block_state_name(current) else {
            return Vec::new();
        };
        let seed = self.world_tick.load(Ordering::Relaxed)
            ^ (x as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (y as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
            ^ (z as i64 as u64).wrapping_mul(0x94D0_49BB_1331_11EB)
            ^ (uuid.as_u128() as u64);
        let Some(next) = random_ticks::bone_meal_crop(self.registry, name, seed) else {
            out.push((
                PACKET_BLOCK_CHANGED_ACK,
                block_changed_ack_payload(sequence),
            ));
            return out;
        };
        if self.set_block_in(dimension, x, y, z, next).is_none() {
            out.push((
                PACKET_BLOCK_CHANGED_ACK,
                block_changed_ack_payload(sequence),
            ));
            return out;
        }
        let block_frame = (
            PACKET_BLOCK_UPDATE,
            block_update_payload((x, y, z), next),
        );
        self.broadcast_except_in(uuid, Some(dimension), std::slice::from_ref(&block_frame));
        out.push(block_frame);
        let mut inventory_frames = ReplyFrames::new();
        {
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(session) = players.get_mut(uuid)
                && session.game_mode.is_survival_like()
                && !session.survival.dead
            {
                let slot_index = session.inventory.selected_index();
                let mut stack = session.inventory.get(slot_index);
                if !stack.is_empty() {
                    stack.count -= 1;
                    if stack.count <= 0 {
                        stack = ItemStack::empty();
                    }
                    session.inventory.set(slot_index, stack);
                    inventory_frames = Self::inventory_frames(&session.inventory);
                }
            }
        }
        out.extend(inventory_frames);
        out.push((
            PACKET_BLOCK_CHANGED_ACK,
            block_changed_ack_payload(sequence),
        ));
        out
    }

    /// 右键床设置个人重生点（维度 + 方块坐标）。
    pub fn set_bed_spawn_for(
        &self,
        uuid: &Uuid,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
    ) -> ReplyFrames {
        let Some(dimension) = dimension::normalize(dimension) else {
            return Vec::new();
        };
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        if session.survival.dead {
            return Vec::new();
        }
        session.spawn_point = Some((dimension, x, y, z));
        let mut out = ReplyFrames::new();
        Self::system_msg(&mut out, &format!("已将重生点设置为 ({x}, {y}, {z})"));
        let time = self.world_time.load(Ordering::Relaxed);
        let day_time = time.rem_euclid(24_000);
        if (12_542..23_460).contains(&day_time) {
            let next_day = (time.div_euclid(24_000) + 1) * 24_000;
            self.world_time.store(next_day, Ordering::Relaxed);
            out.push((
                PACKET_SET_TIME,
                set_time_payload(next_day, Some((0, next_day, 0.0, 1.0))),
            ));
            Self::system_msg(&mut out, "已跳过夜晚");
        }
        out
    }

    /// 扫描信标金字塔层级（1..=4）：每层 (2t+1)^2 均为矿物块。
    pub(super) fn beacon_levels_at(&self, dimension: &str, x: i32, y: i32, z: i32) -> i32 {
        let mut levels = 0;
        for tier in 1..=4 {
            let layer_y = y - tier;
            let mut complete = true;
            'layer: for dx in -tier..=tier {
                for dz in -tier..=tier {
                    let Some(state) = self.get_block_in(dimension, x + dx, layer_y, z + dz)
                    else {
                        complete = false;
                        break 'layer;
                    };
                    let name = self
                        .registry
                        .block_state_name(state)
                        .map(|raw| raw.split('[').next().unwrap_or(raw))
                        .unwrap_or("");
                    if !matches!(
                        name,
                        "minecraft:iron_block"
                            | "minecraft:gold_block"
                            | "minecraft:diamond_block"
                            | "minecraft:emerald_block"
                            | "minecraft:netherite_block"
                    ) {
                        complete = false;
                        break 'layer;
                    }
                }
            }
            if !complete {
                break;
            }
            levels = tier;
        }
        levels
    }

    /// 打开信标窗口（窗口 30 / 菜单类型 10），刷新金字塔层级并下发状态。
    pub fn open_beacon_for(
        &self,
        uuid: &Uuid,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
    ) -> ReplyFrames {
        let Some(dimension) = dimension::normalize(dimension) else {
            return Vec::new();
        };
        let mut entity = match self.block_entity(&dimension, x, y, z) {
            Some(entity) if entity.entity_type == block_entities::TYPE_BEACON => entity,
            _ => BlockEntity::beacon(x, y, z),
        };
        let mut state = entity.beacon_state();
        state.levels = self.beacon_levels_at(&dimension, x, y, z);
        if state.levels == 0 {
            state.primary = None;
            state.secondary = None;
        } else if state.levels < beacon::SECONDARY_LEVEL {
            state.secondary = None;
        }
        let payment = entity.items(self.registry).into_iter().next().unwrap_or_default();
        entity.set_beacon_state(&state, &payment, self.registry);
        self.active_beacon
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(*uuid, (dimension.clone(), x, y, z));
        let _ = self.set_block_entity(&dimension, entity);
        let mut out = beacon::beacon_open_frames();
        let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(player) = players.get(uuid) {
            out.push(beacon::beacon_content_frame(&payment, &player.inventory));
        }
        out.extend(beacon::beacon_data_frames(&state));
        out
    }

    /// 信标窗口点击（0 支付物品、1..36 玩家背包）。
    pub(super) fn handle_beacon_click_for(
        &self,
        uuid: &Uuid,
        slot: i16,
        button: u8,
        input: i32,
    ) -> ReplyFrames {
        let active = self
            .active_beacon
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(uuid)
            .cloned();
        let Some((dimension, x, y, z)) = active else {
            return Vec::new();
        };
        let Some(mut entity) = self.block_entity(&dimension, x, y, z) else {
            return Vec::new();
        };
        let state = entity.beacon_state();
        let mut payment = entity.items(self.registry).into_iter().next().unwrap_or_default();
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        if input == 1 {
            if slot == 0 {
                let stack = std::mem::replace(&mut payment, ItemStack::empty());
                payment = quick_move_into(&mut session.inventory.slots, stack);
            } else {
                let inv_index = match slot {
                    1..=27 => Some((slot - 1) as usize + 9),
                    28..=36 => Some((slot - 28) as usize),
                    _ => None,
                };
                if let Some(index) = inv_index {
                    let stack = std::mem::replace(
                        &mut session.inventory.slots[index],
                        ItemStack::empty(),
                    );
                    let leftover = if beacon::is_payment_stack(&stack)
                        && (payment.is_empty()
                            || (payment.item == stack.item
                                && payment.count < crate::player::MAX_STACK))
                    {
                        quick_move_into(std::slice::from_mut(&mut payment), stack)
                    } else {
                        stack
                    };
                    session.inventory.slots[index] = leftover;
                }
            }
        } else if slot == 0 {
            let cursor = &session.inventory.cursor;
            let cursor_ok = cursor.is_empty() || beacon::is_payment_stack(cursor);
            if cursor_ok {
                apply_furnace_slot_click(
                    &mut payment,
                    &mut session.inventory.cursor,
                    button == 1,
                );
            }
        } else {
            let inv_index = match slot {
                1..=27 => Some((slot - 1) as usize + 9),
                28..=36 => Some((slot - 28) as usize),
                _ => None,
            };
            if let Some(index) = inv_index {
                let creative = session.game_mode.is_creative();
                let menu_slot = inventory_to_menu_slot(index);
                let _ = session.inventory.click(menu_slot, (button as i8) & 1, 0, creative);
            }
        }
        let content_frame = beacon::beacon_content_frame(&payment, &session.inventory);
        let data_frames = beacon::beacon_data_frames(&state);
        let cursor_frame = set_cursor_item_payload(&session.inventory.cursor);
        drop(players);
        entity.set_beacon_state(&state, &payment, self.registry);
        let mut out = self.set_block_entity(&dimension, entity);
        out.push(content_frame);
        out.extend(data_frames);
        out.push((PACKET_SET_CURSOR_ITEM, cursor_frame));
        out
    }

    /// `ServerboundSetBeaconPacket`：optional primary + optional secondary（各 bool + VarInt 效果 ID）。
    pub(super) fn handle_set_beacon_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let active = self
            .active_beacon
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(uuid)
            .cloned();
        let Some((dimension, x, y, z)) = active else {
            return Vec::new();
        };
        let mut idx = 0;
        let Some(has_primary) = read_u8(payload, &mut idx) else {
            return Vec::new();
        };
        let primary = if has_primary != 0 {
            read_varint(payload, &mut idx)
        } else {
            Some(-1)
        };
        let Some(has_secondary) = read_u8(payload, &mut idx) else {
            return Vec::new();
        };
        let secondary = if has_secondary != 0 {
            read_varint(payload, &mut idx)
        } else {
            Some(-1)
        };
        let (Some(primary), Some(secondary)) = (primary, secondary) else {
            return Vec::new();
        };
        let Some(mut entity) = self.block_entity(&dimension, x, y, z) else {
            return Vec::new();
        };
        let mut state = entity.beacon_state();
        if state.levels <= 0 {
            return Vec::new();
        }
        state.primary = (primary >= 0 && beacon::effect_allowed(primary)).then_some(primary);
        state.secondary = (state.levels >= beacon::SECONDARY_LEVEL
            && secondary >= 0
            && beacon::effect_allowed(secondary)
            && state.primary != Some(secondary))
        .then_some(secondary);
        let mut payment = entity.items(self.registry).into_iter().next().unwrap_or_default();
        if !beacon::is_payment_stack(&payment) || state.primary.is_none() {
            state.primary = None;
            state.secondary = None;
        } else {
            payment.count -= 1;
            if payment.count <= 0 {
                payment = ItemStack::empty();
            }
        }
        entity.set_beacon_state(&state, &payment, self.registry);
        let mut out = self.set_block_entity(&dimension, entity);
        let content_frame = {
            let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            players
                .get(uuid)
                .map(|session| beacon::beacon_content_frame(&payment, &session.inventory))
        };
        if let Some(frame) = content_frame {
            out.push(frame);
        }
        out.extend(beacon::beacon_data_frames(&state));

        // 对范围内同维度玩家应用信标效果。
        let mut targets: Vec<(Uuid, bool)> = Vec::new();
        let (cx, cz) = (x as f64 + 0.5, z as f64 + 0.5);
        let radius = beacon::range(state.levels);
        {
            let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            for (player_uuid, session) in players.iter() {
                if session.dimension != dimension || session.survival.dead {
                    continue;
                }
                let dx = session.position.0 - cx;
                let dz = session.position.2 - cz;
                if dx * dx + dz * dz <= radius * radius {
                    targets.push((*player_uuid, player_uuid == uuid));
                }
            }
        }
        for (target, is_actor) in targets {
            let mut effects = Vec::new();
            if let Some(primary) = state.primary {
                let amplifier = i32::from(state.secondary == Some(primary));
                effects.push((primary, amplifier));
            }
            if let Some(secondary) = state.secondary {
                effects.push((secondary, 0));
            }
            for (effect_id, amplifier) in effects {
                let frames = self.apply_effect(
                    &target,
                    effect_id as u32,
                    amplifier,
                    beacon::EFFECT_DURATION_TICKS,
                );
                if is_actor {
                    out.extend(frames);
                } else {
                    self.deliver_to_player(uuid, &target, &frames, &mut out);
                }
            }
        }
        out
    }

}
