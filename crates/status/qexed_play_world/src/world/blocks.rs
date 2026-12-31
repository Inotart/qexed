//! 方块实体、熔炉/酿造/漏斗、红石源、门与作物（`PlayWorld` 分片实现，零行为变更）。

use super::*;

/// 26.4.1 `ButtonBlock.ticksToStayPressed`（`Blocks` 静态注册常量）：
/// 石按钮与抛光黑石按钮使用 `BlockSetType.STONE` 的 20 tick（1 秒）；
/// 其余木质/竹质/绯红/诡异按钮均为 30 tick（1.5 秒）。
pub(super) fn button_press_ticks(base: &str) -> u64 {
    match base {
        "minecraft:stone_button" | "minecraft:polished_blackstone_button" => 20,
        _ if base.ends_with("_button") => 30,
        _ => 20,
    }
}

impl PlayWorld {
    /// 安装宿主玩法钩子（供后续 `ExternalEvent::CraftingRecipe/CraftItem/FurnaceTick` 桥接）。
    pub fn install_gameplay_hooks(&self, hooks: GameplayHooks) {
        *self.gameplay_hooks.lock().unwrap_or_else(|e| e.into_inner()) = hooks;
    }

    pub fn gameplay_hooks(&self) -> GameplayHooks {
        self.gameplay_hooks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// 读取指定坐标的方块实体（不触发区块生成以外的副作用）。
    pub fn block_entity(&self, dimension: &str, x: i32, y: i32, z: i32) -> Option<BlockEntity> {
        let dimension = dimension::normalize(dimension)?;
        let cx = x.div_euclid(16);
        let cz = z.div_euclid(16);
        self.chunk_in(&dimension, cx, cz).ok()?;
        self.chunk_arc(&dimension, cx, cz)?
            .block_entity_at(x, y, z)
            .cloned()
    }

    /// 写入方块实体并立即持久化；返回需下发的 `minecraft:block_entity_data` 帧。
    pub fn set_block_entity(&self, dimension: &str, entity: BlockEntity) -> ReplyFrames {
        let Some(dimension) = dimension::normalize(dimension) else {
            return Vec::new();
        };
        let cx = entity.x.div_euclid(16);
        let cz = entity.z.div_euclid(16);
        if self.chunk_in(&dimension, cx, cz).is_err() {
            return Vec::new();
        }
        let _ = self.with_chunk_mut(&dimension, cx, cz, |chunk| {
            chunk.set_block_entity(entity.clone());
            Some(())
        });
        self.persist_chunk_in(&dimension, cx, cz);
        if redstone::is_comparator_readable_container(
            redstone::parse_state_name(entity.id).0,
        ) {
            self.enqueue_redstone(&dimension, entity.x, entity.y, entity.z);
            self.propagate_redstone_now();
        }
        vec![block_entity_data_frame(&entity)]
    }

    /// 指定区块内所有方块实体的 779 `block_entity_data` 同步帧。
    pub fn block_entity_frames_for(&self, dimension: &str, coord: (i32, i32)) -> ReplyFrames {
        let Some(chunk) = self.chunk_arc(dimension, coord.0, coord.1) else {
            return Vec::new();
        };
        chunk
            .block_entities
            .iter()
            .map(block_entity_data_frame)
            .collect()
    }

    pub fn furnace_state_at(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
    ) -> Option<FurnaceState> {
        let entity = self.block_entity(dimension, x, y, z)?;
        if !matches!(entity.entity_type, block_entities::TYPE_FURNACE | block_entities::TYPE_BLAST_FURNACE | block_entities::TYPE_SMOKER) {
            return None;
        }
        Some(entity.furnace_state(self.registry))
    }

    pub fn set_furnace_state_at(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        state: &FurnaceState,
    ) -> ReplyFrames {
        let Some(mut entity) = self.block_entity(dimension, x, y, z) else {
            return Vec::new();
        };
        entity.set_furnace_state(state, self.registry);
        self.set_block_entity(dimension, entity)
    }

    /// 推进指定坐标熔炉 1 tick（含 `FurnaceRecipe`/`FurnaceTick` 钩子），返回是否变化。
    pub fn tick_furnace_at(&self, dimension: &str, x: i32, y: i32, z: i32) -> bool {
        let Some(mut entity) = self.block_entity(dimension, x, y, z) else {
            return false;
        };
        if !matches!(entity.entity_type, block_entities::TYPE_FURNACE | block_entities::TYPE_BLAST_FURNACE | block_entities::TYPE_SMOKER) {
            return false;
        }
        let hooks = self.gameplay_hooks();
        let mut state = entity.furnace_state(self.registry);
        if !state.input.is_empty()
            && let Some(override_fn) = hooks.furnace_recipe.as_ref()
            && let Some((result, cook_time)) = override_fn(state.input.clone())
        {
            let _ = state.tick_with_override(&result, cook_time);
        } else {
            let _ = state.tick();
        }
        if let Some(notify) = hooks.furnace_tick.as_ref() {
            notify(FurnaceTickContext {
                player: None,
                dimension: dimension.to_string(),
                x,
                y,
                z,
                input: (!state.input.is_empty()).then(|| state.input.clone()),
                fuel: (!state.fuel.is_empty()).then(|| state.fuel.clone()),
                output: (!state.output.is_empty()).then(|| state.output.clone()),
                burn_time: state.burn_time,
                cook_time: state.cook_time,
                cook_time_total: state.cook_time_total,
            });
        }
        let before = entity.clone();
        entity.set_furnace_state(&state, self.registry);
        if entity == before {
            return false;
        }
        let _ = self.set_block_entity(dimension, entity);
        true
    }

    /// 世界每 tick 推进已加载区块中的熔炉；同一 `tick` 只推进一次。
    pub fn tick_furnaces_for(&self, tick: u64) -> ReplyFrames {
        self.tick_furnaces_for_bucket(tick, None)
    }

    pub(super) fn tick_furnaces_for_bucket(
        &self,
        tick: u64,
        buckets: Option<Vec<usize>>,
    ) -> ReplyFrames {
        let buckets: Vec<usize> = buckets
            .unwrap_or_else(|| (0..TICK_BUCKETS).collect())
            .into_iter()
            .filter(|&b| self.last_furnace_tick[b].swap(tick, Ordering::Relaxed) != tick)
            .collect();
        if buckets.is_empty() {
            return Vec::new();
        }
        let hooks = self.gameplay_hooks();
        let viewer = self.players.fold_shards(None, |found, players| {
            found.or_else(|| {
                players
                    .iter()
                    .next()
                    .map(|(uuid, session)| (*uuid, session.dimension.clone(), session.sent.clone()))
            })
        });
        let mut changed_entities: Vec<(String, (i32, i32), BlockEntity)> = Vec::new();
        let mut dirty_chunks: Vec<(String, i32, i32)> = Vec::new();
        for (dimension, cx, cz, chunk_arc) in self.active_block_entity_entries() {
            if !buckets.contains(&region_tick_bucket(&dimension, cx, cz)) {
                continue;
            }
            // 先只读扫描：没有熔炉变化时不触发写时复制克隆。
            let mut pending: Vec<(usize, FurnaceState)> = Vec::new();
            for (index, entity) in chunk_arc.block_entities.iter().enumerate() {
                if !matches!(
                    entity.entity_type,
                    block_entities::TYPE_FURNACE
                        | block_entities::TYPE_BLAST_FURNACE
                        | block_entities::TYPE_SMOKER
                ) {
                    continue;
                }
                let mut state = entity.furnace_state(self.registry);
                let kind = furnace::FurnaceKind::from_entity_type(entity.entity_type);
                let cook_speed = kind.cook_speed();
                let changed = if !state.input.is_empty()
                    && let Some(override_fn) = hooks.furnace_recipe.as_ref()
                    && let Some((result, cook_time)) = override_fn(state.input.clone())
                {
                    state.tick_with_override_speed(&result, cook_time, cook_speed)
                } else {
                    state.tick_with_kind(kind)
                };
                if changed {
                    pending.push((index, state));
                }
            }
            drop(chunk_arc);
            if pending.is_empty() {
                continue;
            }
            let mut emitted: Vec<(BlockEntity, (i32, i32))> = Vec::new();
            let Some(()) = self.with_chunk_mut(&dimension, cx, cz, |chunk| {
                for (index, state) in pending {
                    let Some(entity) = chunk.block_entities.get_mut(index) else {
                        continue;
                    };
                    entity.set_furnace_state(&state, self.registry);
                    emitted.push((entity.clone(), (cx, cz)));
                    if let Some(notify) = hooks.furnace_tick.as_ref() {
                        notify(FurnaceTickContext {
                            player: viewer.as_ref().map(|(uuid, _, _)| *uuid),
                            dimension: dimension.clone(),
                            x: entity.x,
                            y: entity.y,
                            z: entity.z,
                            input: (!state.input.is_empty()).then(|| state.input.clone()),
                            fuel: (!state.fuel.is_empty()).then(|| state.fuel.clone()),
                            output: (!state.output.is_empty()).then(|| state.output.clone()),
                            burn_time: state.burn_time,
                            cook_time: state.cook_time,
                            cook_time_total: state.cook_time_total,
                        });
                    }
                }
                chunk.dirty = true;
                Some(())
            }) else {
                continue;
            };
            changed_entities.extend(emitted.into_iter().map(|(e, coord)| (dimension.clone(), coord, e)));
            dirty_chunks.push((dimension.clone(), cx, cz));
        }
        for (dimension, cx, cz) in dirty_chunks {
            self.persist_chunk_in(&dimension, cx, cz);
        }
        let mut frames = ReplyFrames::new();
        let (viewer_uuid, viewer_dim, viewer_sent) = match viewer {
            Some(v) => v,
            None => return frames,
        };
        for (dimension, coord, entity) in changed_entities {
            if dimension != viewer_dim || !viewer_sent.contains(&coord) {
                continue;
            }
            frames.push(block_entity_data_frame(&entity));
            let active = self
                .active_furnace
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(&viewer_uuid)
                .cloned();
            if active.as_ref().is_some_and(|(dim, x, y, z)| {
                dim == &dimension && *x == entity.x && *y == entity.y && *z == entity.z
            }) {
                frames.extend(furnace_data_frames(&entity.furnace_state(self.registry)));
            }
        }
        frames
    }

    /// 世界每 tick 推进已加载区块中的酿造台（400 tick 完成、消耗烈焰粉燃料与原料）。
    pub fn tick_brewing_for(&self, tick: u64) -> ReplyFrames {
        self.tick_brewing_for_bucket(tick, None)
    }

    pub(super) fn tick_brewing_for_bucket(
        &self,
        tick: u64,
        buckets: Option<Vec<usize>>,
    ) -> ReplyFrames {
        let buckets: Vec<usize> = buckets
            .unwrap_or_else(|| (0..TICK_BUCKETS).collect())
            .into_iter()
            .filter(|&b| self.last_brewing_tick[b].swap(tick, Ordering::Relaxed) != tick)
            .collect();
        if buckets.is_empty() {
            return Vec::new();
        }
        let viewer = self.players.fold_shards(None, |found, players| {
            found.or_else(|| {
                players
                    .iter()
                    .next()
                    .map(|(uuid, session)| (*uuid, session.dimension.clone(), session.sent.clone()))
            })
        });
        let mut changed_entities: Vec<(String, (i32, i32), BlockEntity)> = Vec::new();
        let mut dirty_chunks: Vec<(String, i32, i32)> = Vec::new();
        for (dimension, cx, cz, chunk_arc) in self.active_block_entity_entries() {
            if !buckets.contains(&region_tick_bucket(&dimension, cx, cz)) {
                continue;
            }
            let mut pending: Vec<(usize, BrewingState)> = Vec::new();
            for (index, entity) in chunk_arc.block_entities.iter().enumerate() {
                if entity.entity_type != block_entities::TYPE_BREWING_STAND {
                    continue;
                }
                let mut state = entity.brewing_state(self.registry);
                if state.tick() {
                    pending.push((index, state));
                }
            }
            drop(chunk_arc);
            if pending.is_empty() {
                continue;
            }
            let mut emitted = Vec::new();
            let Some(()) = self.with_chunk_mut(&dimension, cx, cz, |chunk| {
                for (index, state) in pending {
                    if let Some(entity) = chunk.block_entities.get_mut(index) {
                        entity.set_brewing_state(&state, self.registry);
                        emitted.push(entity.clone());
                    }
                }
                chunk.dirty = true;
                Some(())
            }) else {
                continue;
            };
            changed_entities.extend(
                emitted
                    .into_iter()
                    .map(|entity| (dimension.clone(), (cx, cz), entity)),
            );
            dirty_chunks.push((dimension.clone(), cx, cz));
        }
        for (dimension, cx, cz) in dirty_chunks {
            self.persist_chunk_in(&dimension, cx, cz);
        }
        let mut frames = ReplyFrames::new();
        let Some((viewer_uuid, viewer_dim, viewer_sent)) = viewer else {
            return frames;
        };
        for (dimension, coord, entity) in changed_entities {
            if dimension != viewer_dim || !viewer_sent.contains(&coord) {
                continue;
            }
            frames.push(block_entity_data_frame(&entity));
            let active = self
                .active_brewing
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(&viewer_uuid)
                .cloned();
            if active.as_ref().is_some_and(|(dim, x, y, z)| {
                dim == &dimension && *x == entity.x && *y == entity.y && *z == entity.z
            }) {
                frames.extend(brewing::brewing_data_frames(
                    &entity.brewing_state(self.registry),
                ));
            }
        }
        frames
    }

    /// 世界每 tick 推进已加载区块中的漏斗：冷却递减，归零时先向下方容器输出 1 个物品，
    /// 否则从上方容器抽取 1 个；成功传输后冷却重置为 8 tick。同一 tick 只推进一次。
    pub fn tick_hoppers_for(&self, tick: u64) -> ReplyFrames {
        self.tick_hoppers_for_bucket(tick, None)
    }

    pub(super) fn tick_hoppers_for_bucket(
        &self,
        tick: u64,
        buckets: Option<Vec<usize>>,
    ) -> ReplyFrames {
        let buckets: Vec<usize> = buckets
            .unwrap_or_else(|| (0..TICK_BUCKETS).collect())
            .into_iter()
            .filter(|&b| self.last_hopper_tick[b].swap(tick, Ordering::Relaxed) != tick)
            .collect();
        if buckets.is_empty() {
            return Vec::new();
        }
        struct HopperSnapshot {
            dimension: String,
            hopper: BlockEntity,
            above: Option<BlockEntity>,
            below: Option<BlockEntity>,
        }
        let mut snapshots = Vec::new();
        for (dimension, cx, cz, chunk) in self.active_block_entity_entries() {
            if !buckets.contains(&region_tick_bucket(&dimension, cx, cz)) {
                continue;
            }
            for entity in &chunk.block_entities {
                if entity.entity_type == block_entities::TYPE_HOPPER {
                    snapshots.push((dimension.clone(), entity.clone()));
                }
            }
        }
        let lookup = |dimension: &str, x: i32, y: i32, z: i32| -> Option<BlockEntity> {
            let cx = x.div_euclid(16);
            let cz = z.div_euclid(16);
            self.chunk_arc(dimension, cx, cz)?
                .block_entity_at(x, y, z)
                .cloned()
        };
        let snapshots: Vec<HopperSnapshot> = snapshots
            .into_iter()
            .map(|(dimension, hopper)| HopperSnapshot {
                above: lookup(&dimension, hopper.x, hopper.y + 1, hopper.z),
                below: lookup(&dimension, hopper.x, hopper.y - 1, hopper.z),
                dimension,
                hopper,
            })
            .collect();
        if snapshots.is_empty() {
            return Vec::new();
        }
        let mut changed: Vec<(String, BlockEntity)> = Vec::new();
        for snapshot in snapshots {
            let mut hopper = snapshot.hopper;
            let cooldown = hopper.hopper_cooldown();
            let ready = if cooldown > 0 {
                let next = cooldown - 1;
                hopper.set_hopper_cooldown(next);
                next == 0
            } else {
                true
            };
            let mut moved = false;
            let mut items = hopper.items(self.registry);
            if ready {
                // 1) 先尝试向下方容器/熔炉输出 1 个物品。
                if let Some(mut below) = snapshot.below {
                    if is_furnace_entity(&below) {
                        if let Some(source_index) = items.iter().position(|s| !s.is_empty()) {
                            let source_item = items[source_index].item;
                            let mut state = below.furnace_state(self.registry);
                            let kind = furnace::FurnaceKind::from_entity_type(below.entity_type);
                            let smeltable = furnace::recipe_for_input(source_item)
                                .is_some_and(|recipe| kind.allows(recipe.input));
                            let to_input = smeltable
                                && (state.input.is_empty()
                                    || (state.input.item == source_item
                                        && state.input.count < crate::player::MAX_STACK));
                            let fuel = furnace::fuel_ticks(&items[source_index]) > 0;
                            let to_fuel = !to_input
                                && fuel
                                && (state.fuel.is_empty()
                                    || (state.fuel.item == source_item
                                        && state.fuel.count < crate::player::MAX_STACK));
                            if to_input || to_fuel {
                                let moving = take_one(&mut items[source_index]);
                                if to_input {
                                    put_one(&mut state.input, moving);
                                } else {
                                    put_one(&mut state.fuel, moving);
                                }
                                below.set_furnace_state(&state, self.registry);
                                changed.push((snapshot.dimension.clone(), below));
                                moved = true;
                            }
                        }
                    } else if is_brewing_stand_entity(&below) {
                        if let Some(source_index) = items.iter().position(|s| !s.is_empty()) {
                            let source = items[source_index].clone();
                            let source_name = self
                                .registry
                                .item(source.item)
                                .map(|info| info.name)
                                .unwrap_or("");
                            let mut state = below.brewing_state(self.registry);
                            let can_stack = |slot: &ItemStack, item: &ItemStack| {
                                slot.is_empty()
                                    || (slot.item == item.item
                                        && slot.potion == item.potion
                                        && slot.count < crate::player::MAX_STACK)
                            };
                            let mut dest: Option<usize> = None;
                            if brewing::is_potion_item_name(source_name) {
                                dest = (0..3).find(|&index| can_stack(&state.bottles[index], &source));
                            } else if brewing::is_blaze_powder(&source)
                                && can_stack(&state.fuel, &source)
                            {
                                dest = Some(3);
                            } else if brewing::is_brewing_ingredient(source_name)
                                && can_stack(&state.ingredient, &source)
                            {
                                dest = Some(4);
                            }
                            if let Some(dest) = dest {
                                let moving = take_one(&mut items[source_index]);
                                match dest {
                                    0..=2 => put_one(&mut state.bottles[dest], moving),
                                    3 => put_one(&mut state.fuel, moving),
                                    _ => put_one(&mut state.ingredient, moving),
                                }
                                below.set_brewing_state(&state, self.registry);
                                changed.push((snapshot.dimension.clone(), below));
                                moved = true;
                            }
                        }
                    } else if is_item_container(&below)
                        && let Some(source_index) = items.iter().position(|s| !s.is_empty())
                    {
                        let source_item = items[source_index].item;
                        let mut target_items = below.items(self.registry);
                        if let Some(dest_index) = stackable_slot(&target_items, source_item) {
                            let moving = take_one(&mut items[source_index]);
                            put_one(&mut target_items[dest_index], moving);
                            below.set_items(&target_items, self.registry);
                            changed.push((snapshot.dimension.clone(), below));
                            moved = true;
                        }
                    }
                }
                // 2) 否则从上方容器/熔炉抽取 1 个物品（熔炉仅取产物槽）。
                if !moved
                    && let Some(mut above) = snapshot.above
                {
                    if is_furnace_entity(&above) {
                        let mut state = above.furnace_state(self.registry);
                        if !state.output.is_empty()
                            && let Some(dest_index) = stackable_slot(&items, state.output.item)
                        {
                            let moving = take_one(&mut state.output);
                            put_one(&mut items[dest_index], moving);
                            above.set_furnace_state(&state, self.registry);
                            changed.push((snapshot.dimension.clone(), above));
                            moved = true;
                        }
                    } else if is_brewing_stand_entity(&above) {
                        let mut state = above.brewing_state(self.registry);
                        if let Some(bottle_index) =
                            (0..3).find(|&index| !state.bottles[index].is_empty())
                            && let Some(dest_index) = items.iter().position(|slot| {
                                slot.is_empty()
                                    || (slot.item == state.bottles[bottle_index].item
                                        && slot.potion == state.bottles[bottle_index].potion
                                        && slot.count < crate::player::MAX_STACK)
                            })
                        {
                            let moving = take_one(&mut state.bottles[bottle_index]);
                            put_one(&mut items[dest_index], moving);
                            above.set_brewing_state(&state, self.registry);
                            changed.push((snapshot.dimension.clone(), above));
                            moved = true;
                        }
                    } else if is_item_container(&above) {
                        let mut source_items = above.items(self.registry);
                        if let Some(source_index) =
                            source_items.iter().position(|stack| !stack.is_empty())
                        {
                            let source_item = source_items[source_index].item;
                            if let Some(dest_index) = stackable_slot(&items, source_item) {
                                let moving = take_one(&mut source_items[source_index]);
                                put_one(&mut items[dest_index], moving);
                                above.set_items(&source_items, self.registry);
                                changed.push((snapshot.dimension.clone(), above));
                                moved = true;
                            }
                        }
                    }
                }
            }
            if moved {
                hopper.set_items(&items, self.registry);
                hopper.set_hopper_cooldown(8);
            }
            if moved || cooldown > 0 {
                changed.push((snapshot.dimension, hopper));
            }
        }
        for (dimension, entity) in changed {
            let _ = self.set_block_entity(&dimension, entity);
        }
        Vec::new()
    }

    /// 红石源交互：右键拉杆切换 `powered`，右键按钮置 `powered=true` 并计划自动复位。
    /// 返回 `(block_update 帧, 是否命中)`；命中时由调用方追加 `block_changed_ack`。
    /// 右键木门/活板门/栅栏门切换 `open` 属性，并广播 `block_update`。
    pub(super) fn toggle_openable_for(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
    ) -> Option<ReplyFrames> {
        let state = self.get_block_in(dimension, x, y, z)?;
        let name = self.registry.block_state_name(state)?;
        let (base, _) = redstone::parse_state_name(name);
        let openable = base.ends_with("_door")
            || base.ends_with("_trapdoor")
            || base.ends_with("_fence_gate");
        if !openable {
            return None;
        }
        let next = redstone::toggle_bool_prop(self.registry, name, "open")?;
        self.set_block_in(dimension, x, y, z, next)?;
        let frame = (PACKET_BLOCK_UPDATE, block_update_payload((x, y, z), next));
        self.broadcast_except_in(&Uuid::nil(), Some(dimension), std::slice::from_ref(&frame));
        Some(vec![frame])
    }

    pub(super) fn toggle_redstone_input(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        tick: u64,
    ) -> Option<ReplyFrames> {
        let state = self.get_block_in(dimension, x, y, z)?;
        let name = self.registry.block_state_name(state)?;
        let (base, _) = redstone::parse_state_name(name);
        let next = if base == "minecraft:lever" {
            redstone::toggle_bool_prop(self.registry, name, "powered")
        } else if base.ends_with("_button") {
            let pressed = redstone::set_bool_prop(self.registry, name, "powered", true);
            if pressed.is_some() {
                // 26.4.1 `Blocks` / `ButtonBlock`：石质与抛光黑石按钮 20 tick（1s），
                // 木质/竹/下界木按钮 30 tick（1.5s）后自动复位。
                let release_ticks = button_press_ticks(base);
                self.button_releases
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push((tick + release_ticks, dimension.to_string(), x, y, z));
            }
            pressed
        } else if redstone::is_repeater(base) {
            // 原版：右键未锁定的中继器循环切换延迟 1→2→3→4→1 tick。
            let (_, props) = redstone::parse_state_name(name);
            (props.get("locked").copied().unwrap_or("false") == "false")
                .then(|| redstone::next_repeater_delay_state(self.registry, name))
                .flatten()
        } else if redstone::is_comparator(base) {
            // Wiki "Redstone comparator"：右键切换 compare ↔ subtract 模式。
            let (_, props) = redstone::parse_state_name(name);
            let next_mode = if props.get("mode").copied().unwrap_or("compare") == "subtract" {
                "compare"
            } else {
                "subtract"
            };
            redstone::state_id_with_props(self.registry, name, &[("mode", next_mode)])
        } else {
            None
        }?;
        self.set_block_in(dimension, x, y, z, next)?;
        self.enqueue_redstone(dimension, x, y, z);
        // Wiki "Lever § Behavior"：其他同维度玩家也需收到权威 block_update（actor 由 interact.rs 返回）。
        let frame = (PACKET_BLOCK_UPDATE, block_update_payload((x, y, z), next));
        self.broadcast_except_in(&Uuid::nil(), Some(dimension), std::slice::from_ref(&frame));
        self.propagate_redstone_now();
        Some(vec![frame])
    }

    pub(super) fn enqueue_redstone(&self, dimension: &str, x: i32, y: i32, z: i32) {
        for (dx, dy, dz) in std::iter::once((0, 0, 0)).chain(redstone::NEIGHBORS) {
            self.redstone_queue
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .enqueue(dimension, (x + dx, y + dy, z + dz));
        }
    }

    /// 仅入队 6 邻域（不含自身），用于比较器模拟输出变化时驱动下游而不造成自循环重入。
    pub(super) fn enqueue_redstone_neighbors(&self, dimension: &str, x: i32, y: i32, z: i32) {
        let mut queue = self
            .redstone_queue
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        for (dx, dy, dz) in redstone::NEIGHBORS {
            queue.enqueue(dimension, (x + dx, y + dy, z + dz));
        }
    }

    pub(super) fn schedule_repeater(&self, dimension: &str, x: i32, y: i32, z: i32, at_tick: u64, powered: bool) {
        let mut schedule = self
            .repeater_schedule
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = schedule
            .iter_mut()
            .find(|entry| entry.1 == dimension && entry.2 == x && entry.3 == y && entry.4 == z)
        {
            // 输入未变化时保留既有到期 tick，避免重复入队导致计时器反复后移而永不收敛。
            if entry.5 == powered {
                return;
            }
            entry.0 = at_tick;
            entry.5 = powered;
            return;
        }
        schedule.push((at_tick, dimension.to_string(), x, y, z, powered));
    }

    /// 直接推进一格作物生长（供插件/随机刻使用）；返回是否发生状态变化。
    pub fn grow_crop_at(&self, dimension: &str, x: i32, y: i32, z: i32) -> bool {
        let Some(dimension) = dimension::normalize(dimension) else {
            return false;
        };
        let Some(state) = self.get_block_in(&dimension, x, y, z) else {
            return false;
        };
        let Some(name) = self.registry.block_state_name(state) else {
            return false;
        };
        let Some(next) = random_ticks::next_crop_state(self.registry, name) else {
            return false;
        };
        self.set_block_in(&dimension, x, y, z, next).is_some()
    }

    pub(super) fn enqueue_fluid(&self, dimension: &str, x: i32, y: i32, z: i32) {
        let mut queue = self.fluid_queue.lock().unwrap_or_else(|e| e.into_inner());
        queue.insert((dimension.to_string(), x, y, z));
        for (dx, dy, dz) in fluid::NEIGHBORS {
            queue.insert((dimension.to_string(), x + dx, y + dy, z + dz));
        }
    }

    pub(super) fn enqueue_fluid_neighbors(&self, dimension: &str, x: i32, y: i32, z: i32) {
        let mut queue = self.fluid_queue.lock().unwrap_or_else(|e| e.into_inner());
        for (dx, dy, dz) in fluid::NEIGHBORS {
            queue.insert((dimension.to_string(), x + dx, y + dy, z + dz));
        }
    }

}
