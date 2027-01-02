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

/// 26.4.1 `BlockSetType` 的门音效资源名映射（`DoorBlock.playSound`）。
pub(super) fn door_sound_event(base: &str, open: bool) -> &'static str {
    match base {
        "minecraft:iron_door" => {
            if open {
                "minecraft:block.iron_door.open"
            } else {
                "minecraft:block.iron_door.close"
            }
        }
        b if b.contains("copper_door") => {
            if open {
                "minecraft:block.copper_door.open"
            } else {
                "minecraft:block.copper_door.close"
            }
        }
        b if b.contains("cherry") => {
            if open {
                "minecraft:block.cherry_wood_door.open"
            } else {
                "minecraft:block.cherry_wood_door.close"
            }
        }
        b if b.contains("bamboo") => {
            if open {
                "minecraft:block.bamboo_wood_door.open"
            } else {
                "minecraft:block.bamboo_wood_door.close"
            }
        }
        b if b.contains("crimson") || b.contains("warped") => {
            if open {
                "minecraft:block.nether_wood_door.open"
            } else {
                "minecraft:block.nether_wood_door.close"
            }
        }
        _ => {
            if open {
                "minecraft:block.wooden_door.open"
            } else {
                "minecraft:block.wooden_door.close"
            }
        }
    }
}

/// 熔炉类方块基础名（已被 `redstone::parse_state_name` 拆掉属性）。
fn is_furnace_block_base(base: &str) -> bool {
    matches!(
        base,
        "minecraft:furnace" | "minecraft:blast_furnace" | "minecraft:smoker"
    )
}

/// 透光/非遮挡方块：项目 `tools::is_full_cube_block` 只按完整碰撞形状分类，
/// 会把玻璃、树叶、冰等仍判为完整立方体；这里按原版 `canOcclude`/`isSolidRender`
/// 额外排除这些不遮挡光线的方块，避免把可见熔炉误判为“封闭”。
fn is_light_transparent_block(block_name: &str) -> bool {
    let base = block_name.split('[').next().unwrap_or(block_name);
    let short = base.strip_prefix("minecraft:").unwrap_or(base);
    short == "barrier"
        || short == "glass"
        || short.ends_with("_glass")
        || short == "leaves"
        || short.ends_with("_leaves")
        || matches!(
            short,
            "ice" | "packed_ice" | "blue_ice" | "frosted_ice" | "slime_block" | "honey_block"
        )
}

/// 熔炉性能特例判据：邻居必须是完整方块（与项目已有 `tools::is_full_cube_block`
/// 的完整碰撞形状判定保持一致），且不是透光/非遮挡方块。
fn is_opaque_full_cube_block(block_name: &str) -> bool {
    tools::is_full_cube_block(block_name) && !is_light_transparent_block(block_name)
}

/// 26.4.1 `Item.getCraftingRemainder()`：由 `Item.Properties.craftRemainder(...)` 设置；
/// 原版岩浆桶 `Properties.craftRemainder(Items.BUCKET)`，熔炉 `consumeFuel` 消耗燃料后
/// 读取该剩余物。项目燃料表中仅岩浆桶带剩余物（空桶）。
fn furnace_fuel_remainder_item(registry: &Registry, fuel_item: u32) -> Option<u32> {
    let info = registry.item(fuel_item)?;
    if info.name == "minecraft:lava_bucket" {
        registry.item_id("minecraft:bucket")
    } else {
        None
    }
}

/// 26.4.1 `AbstractFurnaceBlockEntity.consumeFuel` 对齐：
/// `stack.shrink(1)` 后，若燃料带 `getCraftingRemainder()`：
/// - 消耗后燃料槽为空 → 把剩余物（1 个空桶）放回燃料槽；
/// - 消耗后燃料槽仍剩同种燃料（如异常堆叠数 >1）→ 燃料槽保留剩余燃料，
///   额外剩余物按原版 `Containers.dropItemStack` 掉落到熔炉坐标，避免覆盖/复制/丢失。
///
/// 返回需掉落的额外剩余物；仅在实际消耗了 1 个燃料时触发。
fn apply_furnace_fuel_remainder(
    registry: &Registry,
    fuel_before: &ItemStack,
    state: &mut FurnaceState,
) -> Option<ItemStack> {
    if fuel_before.is_empty() {
        return None;
    }
    let consumed = state.fuel.is_empty()
        || (state.fuel.item == fuel_before.item && state.fuel.count < fuel_before.count);
    if !consumed {
        return None;
    }
    let remainder_item = furnace_fuel_remainder_item(registry, fuel_before.item)?;
    let remainder = ItemStack::new(remainder_item, 1);
    if state.fuel.is_empty() {
        state.fuel = remainder;
        None
    } else {
        Some(remainder)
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

    /// 6 个正交方向邻居是否全部为非透明完整方块。
    /// 使用只读缓存查询（不触发邻区块同步加载/生成）；任一方向缺失或未加载按“可见”处理。
    fn furnace_neighbors_fully_occluded(&self, dimension: &str, x: i32, y: i32, z: i32) -> bool {
        redstone::NEIGHBORS.iter().all(|&(dx, dy, dz)| {
            self.get_block_cached(dimension, x + dx, y + dy, z + dz)
                .and_then(|state| self.registry.block_state_name(state))
                .is_some_and(is_opaque_full_cube_block)
        })
    }

    /// 按原版 `AbstractFurnaceBlockEntity` 同步熔炉方块状态的 `lit` 属性。
    ///
    /// 若目标与当前一致、当前方块不是熔炉类、或 6 邻域完全被非透明完整方块遮挡
    /// （用户指定的性能特例），则不写世界并返回 `None`；否则写入新方块状态并返回新状态 ID。
    /// 仅影响方块状态展示，调用方仍照常推进 `FurnaceState`/BlockEntity 数据。
    fn sync_furnace_lit_state(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        lit: bool,
    ) -> Option<u32> {
        let state = self.get_block_cached(dimension, x, y, z)?;
        let name = self.registry.block_state_name(state)?;
        let (base, props) = redstone::parse_state_name(name);
        if !is_furnace_block_base(base) {
            return None;
        }
        let target = if lit { "true" } else { "false" };
        if props.get("lit").copied() == Some(target) {
            return None;
        }
        if self.furnace_neighbors_fully_occluded(dimension, x, y, z) {
            return None;
        }
        let next = redstone::set_bool_prop(self.registry, name, "lit", lit)?;
        self.set_block_in(dimension, x, y, z, next)?;
        Some(next)
    }

    /// 在熔炉坐标生成额外燃料剩余物掉落物（原版 `Containers.dropItemStack`）。
    fn spawn_furnace_remainder_drop(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        stack: ItemStack,
    ) -> ReplyFrames {
        let entity_id = self.dropped_items.allocate_id();
        let drop = drops::DroppedItem {
            entity_id,
            uuid: DropStore::stable_uuid(entity_id),
            dimension: dimension.to_string(),
            stack,
            x: f64::from(x) + 0.5,
            y: f64::from(y) + 0.5,
            z: f64::from(z) + 0.5,
            age_ticks: 0,
            on_ground: false,
            motion: (0.0, 0.2, 0.0),
        };
        let frames = drop.spawn_frames();
        self.dropped_items.insert(drop);
        frames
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
        let fuel_before = state.fuel.clone();
        if !state.input.is_empty()
            && let Some(override_fn) = hooks.furnace_recipe.as_ref()
            && let Some((result, cook_time)) = override_fn(state.input.clone())
        {
            let _ = state.tick_with_override(&result, cook_time);
        } else {
            let _ = furnace::active_tick_furnace(furnace::FurnaceKind::Furnace, &mut state);
        }
        let dropped_remainder =
            apply_furnace_fuel_remainder(self.registry, &fuel_before, &mut state);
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
        let is_burning = state.is_burning();
        let before = entity.clone();
        entity.set_furnace_state(&state, self.registry);
        if entity == before {
            return false;
        }
        let _ = self.set_block_entity(dimension, entity);
        if let Some(next) = self.sync_furnace_lit_state(dimension, x, y, z, is_burning) {
            let frame = (
                PACKET_BLOCK_UPDATE,
                block_update_payload((x, y, z), next),
            );
            self.broadcast_except_in(&Uuid::nil(), Some(dimension), std::slice::from_ref(&frame));
        }
        if let Some(stack) = dropped_remainder {
            let drop_frames = self.spawn_furnace_remainder_drop(dimension, x, y, z, stack);
            self.broadcast_except_in(&Uuid::nil(), Some(dimension), &drop_frames);
        }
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
        let mut changed_entities: Vec<(String, (i32, i32), BlockEntity, Option<u32>)> =
            Vec::new();
        for (dimension, cx, cz, chunk_arc) in self.active_block_entity_entries() {
            if !buckets.contains(&region_tick_bucket(&dimension, cx, cz)) {
                continue;
            }
            // 先只读扫描：没有熔炉变化时不触发写时复制克隆。
            let mut pending: Vec<(usize, FurnaceState, ItemStack)> = Vec::new();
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
                let fuel_before = state.fuel.clone();
                let kind = furnace::FurnaceKind::from_entity_type(entity.entity_type);
                let cook_speed = kind.cook_speed();
                let changed = if !state.input.is_empty()
                    && let Some(override_fn) = hooks.furnace_recipe.as_ref()
                    && let Some((result, cook_time)) = override_fn(state.input.clone())
                {
                    state.tick_with_override_speed(&result, cook_time, cook_speed)
                } else {
                    furnace::active_tick_furnace(kind, &mut state)
                };
                if changed {
                    pending.push((index, state, fuel_before));
                }
            }
            drop(chunk_arc);
            if pending.is_empty() {
                continue;
            }
            let mut emitted: Vec<(BlockEntity, (i32, i32), bool)> = Vec::new();
            let mut dropped_remainders: Vec<(i32, i32, i32, ItemStack)> = Vec::new();
            let Some(()) = self.with_chunk_mut(&dimension, cx, cz, |chunk| {
                for (index, mut state, fuel_before) in pending {
                    let Some(entity) = chunk.block_entities.get_mut(index) else {
                        continue;
                    };
                    if let Some(stack) =
                        apply_furnace_fuel_remainder(self.registry, &fuel_before, &mut state)
                    {
                        dropped_remainders.push((entity.x, entity.y, entity.z, stack));
                    }
                    entity.set_furnace_state(&state, self.registry);
                    emitted.push((entity.clone(), (cx, cz), state.is_burning()));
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
            for (dx, dy, dz, stack) in dropped_remainders {
                let drop_frames = self.spawn_furnace_remainder_drop(&dimension, dx, dy, dz, stack);
                self.broadcast_except_in(&Uuid::nil(), Some(&dimension), &drop_frames);
            }
            for (entity, coord, lit) in emitted {
                // 区块锁已释放后再写方块状态，避免 set_block_in 重入同一分片锁。
                let lit_state = self.sync_furnace_lit_state(
                    &dimension,
                    entity.x,
                    entity.y,
                    entity.z,
                    lit,
                );
                changed_entities.push((dimension.clone(), coord, entity, lit_state));
            }
        }
        let mut frames = ReplyFrames::new();
        let (viewer_uuid, viewer_dim, viewer_sent) = match viewer {
            Some(v) => v,
            None => return frames,
        };
        let mut lit_broadcasts: Vec<(String, ReplyFrames)> = Vec::new();
        for (dimension, coord, entity, lit_state) in changed_entities {
            let block_frame = lit_state.map(|next| {
                (
                    PACKET_BLOCK_UPDATE,
                    block_update_payload((entity.x, entity.y, entity.z), next),
                )
            });
            if let Some(frame) = &block_frame {
                if let Some((_, list)) =
                    lit_broadcasts.iter_mut().find(|(dim, _)| dim == &dimension)
                {
                    list.push(frame.clone());
                } else {
                    lit_broadcasts.push((dimension.clone(), vec![frame.clone()]));
                }
            }
            if dimension != viewer_dim || !viewer_sent.contains(&coord) {
                continue;
            }
            frames.push(block_entity_data_frame(&entity));
            if let Some(frame) = block_frame {
                frames.push(frame);
            }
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
        for (dimension, broadcasts) in lit_broadcasts {
            self.broadcast_except_in(&viewer_uuid, Some(&dimension), &broadcasts);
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
                            let mut state = below.furnace_state(self.registry);
                            let kind = furnace::FurnaceKind::from_entity_type(below.entity_type);
                            let moving = take_one(&mut items[source_index]);
                            let report = if let Some(provider) = furnace::effective_smelting_provider() {
                                let input = provider.insert_input(kind, &mut state, moving.clone());
                                if input.accepted > 0 {
                                    input
                                } else {
                                    provider.insert_fuel(&mut state, moving.clone())
                                }
                            } else {
                                let source_item = moving.item;
                                let smeltable = furnace::recipe_for_input(source_item)
                                    .is_some_and(|recipe| kind.allows(recipe.input));
                                let to_input = smeltable
                                    && (state.input.is_empty()
                                        || (state.input.item == source_item
                                            && state.input.count < crate::player::MAX_STACK));
                                let fuel = furnace::fuel_ticks(&moving) > 0;
                                let to_fuel = !to_input
                                    && fuel
                                    && (state.fuel.is_empty()
                                        || (state.fuel.item == source_item
                                            && state.fuel.count < crate::player::MAX_STACK));
                                if to_input || to_fuel {
                                    if to_input {
                                        put_one(&mut state.input, moving.clone());
                                    } else {
                                        put_one(&mut state.fuel, moving.clone());
                                    }
                                    furnace::InsertResult {
                                        accepted: 1,
                                        remainder: ItemStack::empty(),
                                    }
                                } else {
                                    furnace::InsertResult::default()
                                }
                            };
                            if report.accepted > 0 {
                                if !report.remainder.is_empty() {
                                    put_one(&mut items[source_index], report.remainder);
                                }
                                below.set_furnace_state(&state, self.registry);
                                changed.push((snapshot.dimension.clone(), below));
                                moved = true;
                            } else {
                                put_one(&mut items[source_index], moving);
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
                            && stackable_slot(&items, state.output.item).is_some()
                        {
                            let taken = match furnace::effective_smelting_provider() {
                                Some(provider) => provider.extract_output(&mut state, 1).taken,
                                None => take_one(&mut state.output),
                            };
                            if !taken.is_empty() {
                                if let Some(target) = stackable_slot(&items, taken.item) {
                                    put_one(&mut items[target], taken);
                                } else {
                                    // 顶替 provider 改变了产物类型且漏斗无匹配槽：退回产物槽。
                                    put_one(&mut state.output, taken);
                                }
                                above.set_furnace_state(&state, self.registry);
                                changed.push((snapshot.dimension.clone(), above));
                                moved = true;
                            }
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

    /// 26.4.1 `DoorBlock.updateShape`：双格门相邻半格同步为变更半格的完整属性
    /// （保留同伴自身的 `half`），因此 `open`/`powered`/`facing`/`hinge` 两半格一致。
    /// 返回实际写入的 `(同伴坐标, 新状态)`；无同伴、同半格或状态未变返回 `None`。
    pub(super) fn sync_door_companion(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        changed_state: u32,
    ) -> Option<((i32, i32, i32), u32)> {
        let changed_name = self.registry.block_state_name(changed_state)?;
        let (base, props) = redstone::parse_state_name(changed_name);
        if !base.ends_with("_door") {
            return None;
        }
        let half = props.get("half").copied()?;
        let (companion_y, companion_half) = match half {
            "lower" => (y + 1, "upper"),
            "upper" => (y - 1, "lower"),
            _ => return None,
        };
        let companion_state = self.get_block_in(dimension, x, companion_y, z)?;
        let companion_name = self.registry.block_state_name(companion_state)?;
        let (companion_base, companion_props) = redstone::parse_state_name(companion_name);
        if !companion_base.ends_with("_door") || companion_props.get("half").copied() == Some(half)
        {
            return None;
        }
        let synced = redstone::state_id_with_props(
            self.registry,
            changed_name,
            &[("half", companion_half)],
        )?;
        if synced == companion_state {
            return None;
        }
        self.set_block_in(dimension, x, companion_y, z, synced)?;
        Some(((x, companion_y, z), synced))
    }

    /// 红石源交互：右键拉杆切换 `powered`，右键按钮置 `powered=true` 并计划自动复位。
    /// 返回 `(block_update 帧, 是否命中)`；命中时由调用方追加 `block_changed_ack`。
    /// 右键木门/铜门/活板门/栅栏门切换 `open` 属性并广播 `block_update`；
    /// 双格门同时同步另一半格（26.4.1 `DoorBlock.useWithoutItem` + `updateShape`）。
    pub(super) fn toggle_openable_for(
        &self,
        actor: &Uuid,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
    ) -> Option<ReplyFrames> {
        let state = self.get_block_in(dimension, x, y, z)?;
        let name = self.registry.block_state_name(state)?;
        let (base, _) = redstone::parse_state_name(name);
        let is_door = base.ends_with("_door");
        let openable = is_door
            || base.ends_with("_trapdoor")
            || base.ends_with("_fence_gate");
        if !openable {
            return None;
        }
        // 26.4.1 `DoorBlock.useWithoutItem` 先判 `BlockSetType.canOpenByHand()`：
        // 铁门无法手动开关（仅红石/爆炸可改变），铜门与木门可手动开关。
        if base == "minecraft:iron_door" {
            return None;
        }
        let next = redstone::toggle_bool_prop(self.registry, name, "open")?;
        self.set_block_in(dimension, x, y, z, next)?;
        let mut frames: ReplyFrames = vec![(
            PACKET_BLOCK_UPDATE,
            block_update_payload((x, y, z), next),
        )];
        if is_door
            && let Some(((cx, cy, cz), synced)) =
                self.sync_door_companion(dimension, x, y, z, next)
        {
            frames.push((
                PACKET_BLOCK_UPDATE,
                block_update_payload((cx, cy, cz), synced),
            ));
        }
        if is_door {
            let next_name = self.registry.block_state_name(next)?;
            let open = redstone::parse_state_name(next_name).1.get("open").copied()
                == Some("true");
            frames.push(crate::sound::sound_frame(
                door_sound_event(base, open),
                crate::sound::SOURCE_BLOCK,
                (f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5),
                1.0,
                0.9,
                i64::from(x) * 31 + i64::from(y) * 17 + i64::from(z),
            ));
        }
        // actor 的帧由 interact.rs 作为返回值直接下发；这里只发给其他同维度玩家，
        // 避免开关门音效/block_update 对操作者重复播放或重复投递。
        self.broadcast_except_in(actor, Some(dimension), &frames);
        Some(frames)
    }

    pub(super) fn toggle_redstone_input(
        &self,
        actor: &Uuid,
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
            // 26.4.1 `RepeaterBlock.useWithoutItem`（39–56）：无条件 `state.cycle(DELAY)`，
            // 锁定状态不阻止右键换档（B14）。
            redstone::next_repeater_delay_state(self.registry, name)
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
        // 26.4.1 `RepeaterBlock.updateShape`：侧向二极管状态变化时立即刷新相邻中继器的 LOCKED（B14）。
        let mut extra_frames = ReplyFrames::new();
        self.refresh_repeater_locks_around(dimension, x, y, z, &mut extra_frames);
        self.enqueue_redstone(dimension, x, y, z);
        // Wiki "Lever § Behavior"：其他同维度玩家也需收到权威 block_update（actor 由 interact.rs 返回）。
        let frame = (PACKET_BLOCK_UPDATE, block_update_payload((x, y, z), next));
        let mut frames = vec![frame.clone()];
        frames.extend(extra_frames.iter().cloned());
        self.broadcast_except_in(actor, Some(dimension), &frames);
        self.propagate_redstone_now();
        Some(frames)
    }

    pub(super) fn enqueue_redstone(&self, dimension: &str, x: i32, y: i32, z: i32) {
        let mut queue = self
            .redstone_queue
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        queue.enqueue(dimension, (x, y, z));
        for (dx, dy, dz) in redstone::NEIGHBORS {
            queue.enqueue(dimension, (x + dx, y + dy, z + dz));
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
