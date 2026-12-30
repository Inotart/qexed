//! 玩家动作、物品使用、桶/打火石与方块交互（`PlayWorld` 分片实现，零行为变更）。

use super::*;
use super::breaking::{dig_complete, tick_aligned_dig_duration};

impl PlayWorld {
    /// `ServerboundPlayerActionPacket`：
    /// `action:VarInt + pos:i64 + direction:u8 + sequence:VarInt`。
    pub(super) fn handle_player_action_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut pos_idx = 0;
        let Some(action) = read_varint(payload, &mut pos_idx) else {
            return Vec::new();
        };
        let Some(packed) = read_i64_be(payload, &mut pos_idx) else {
            return Vec::new();
        };
        if read_u8(payload, &mut pos_idx).is_none() {
            return Vec::new();
        }
        let Some(sequence) = read_varint(payload, &mut pos_idx) else {
            return Vec::new();
        };
        let (x, y, z) = unpack_block_pos(packed);
        let now = Instant::now();
        let effect_speed = self.mining_speed_multiplier(uuid);
        let mut out = ReplyFrames::new();
        let mut block_broadcast: ReplyFrames = Vec::new();
        let mut block_break_events: Vec<ExternalEvent> = Vec::new();
        let mut break_outcome: Option<BreakOutcome> = None;
        // 生存 START_DESTROY_BLOCK 需要在释放 players 锁后派发 MiningSpeed；
        // 收集查询并暂缓 PendingDig 计算，避免持锁跨进程调用。
        let mut mining_request: Option<(ExternalEvent, u32, f32, Option<f32>)> = None;

        let dimension: String;
        {
            let mut players = self.players.lock_shard(uuid);
            let Some(session) = players.get_mut(uuid) else {
                return Vec::new();
            };
            dimension = session.dimension.clone();

            // 编辑区域保护：拒绝破坏时回滚客户端预测，不修改真实方块，也不保留挖掘进度。
            if matches!(action, 0 | 3) && !self.player_can_break(&dimension, x, y, z) {
                session.pending_dig = None;
                out.push((
                    PACKET_BLOCK_CHANGED_ACK,
                    block_changed_ack_payload(sequence),
                ));
                let state = self
                    .get_block_in(&dimension, x, y, z)
                    .unwrap_or(u32::from(AIR_STATE_ID));
                out.push((PACKET_BLOCK_UPDATE, block_update_payload((x, y, z), state)));
                return out;
            }

            match action {
                // START_DESTROY_BLOCK
                0 => {
                    if session.game_mode.is_survival_like() && !session.survival.dead {
                        if let Some(prev) = self.get_block_in(&dimension, x, y, z)
                            && prev != AIR_STATE_ID as u32 {
                                let name = self
                                    .registry
                                    .block_state_name(prev)
                                    .unwrap_or("minecraft:stone");
                                let hardness = block_hardness(name);
                                if hardness.is_finite() {
                                    if external_bridge::has_sink() {
                                        let tool_speed = Some(
                                            durability::dig_speed(
                                                self.registry,
                                                &session.inventory.selected_stack(),
                                                name,
                                            )
                                            .unwrap_or(1.0)
                                                * effect_speed,
                                        );
                                        mining_request = Some((
                                            self.mining_speed_event(
                                                uuid, session, x, y, z, prev, name, hardness,
                                            ),
                                            prev,
                                            hardness,
                                            tool_speed,
                                        ));
                                    } else {
                                        let speed = Some(
                                            durability::dig_speed(
                                                self.registry,
                                                &session.inventory.selected_stack(),
                                                name,
                                            )
                                            .unwrap_or(1.0)
                                                * effect_speed,
                                        );
                                        self.apply_start_destroy(
                                            uuid,
                                            session,
                                            x,
                                            y,
                                            z,
                                            prev,
                                            now,
                                            tick_aligned_dig_duration(hardness, speed, None),
                                            &mut out,
                                            &mut block_broadcast,
                                            &mut break_outcome,
                                        );
                                    }
                                } else {
                                    session.pending_dig = None;
                                }
                            }
                        out.push((
                            PACKET_BLOCK_CHANGED_ACK,
                            block_changed_ack_payload(sequence),
                        ));
                    } else if session.game_mode.is_creative() {
                        if let Some(prev) = self.get_block_in(&dimension, x, y, z)
                            && prev != AIR_STATE_ID as u32
                                && self
                                    .set_block_in(&dimension, x, y, z, AIR_STATE_ID as u32)
                                    .is_some()
                            {
                                out.push((
                                    PACKET_BLOCK_UPDATE,
                                    block_update_payload((x, y, z), AIR_STATE_ID as u32),
                                ));
                                if let Some(event) =
                                    self.block_break_event(uuid, session, x, y, z, prev)
                                {
                                    block_break_events.push(event);
                                }
                            }
                        out.push((
                            PACKET_BLOCK_CHANGED_ACK,
                            block_changed_ack_payload(sequence),
                        ));
                    } else {
                        out.push((
                            PACKET_BLOCK_CHANGED_ACK,
                            block_changed_ack_payload(sequence),
                        ));
                    }
                }
                // CHANGE_DESTROY_DIRECTION
                1 => {
                    out.push((
                        PACKET_BLOCK_CHANGED_ACK,
                        block_changed_ack_payload(sequence),
                    ));
                }
                // ABORT_DESTROY_BLOCK
                2 => {
                    session.pending_dig = None;
                    out.push((
                        PACKET_BLOCK_CHANGED_ACK,
                        block_changed_ack_payload(sequence),
                    ));
                }
                // STOP_DESTROY_BLOCK
                3 => {
                    if session.game_mode.is_creative() {
                        if let Some(prev) = self.get_block_in(&dimension, x, y, z)
                            && prev != AIR_STATE_ID as u32
                                && self
                                    .set_block_in(&dimension, x, y, z, AIR_STATE_ID as u32)
                                    .is_some()
                            {
                                out.push((
                                    PACKET_BLOCK_UPDATE,
                                    block_update_payload((x, y, z), AIR_STATE_ID as u32),
                                ));
                                if let Some(event) =
                                    self.block_break_event(uuid, session, x, y, z, prev)
                                {
                                    block_break_events.push(event);
                                }
                            }
                        out.push((
                            PACKET_BLOCK_CHANGED_ACK,
                            block_changed_ack_payload(sequence),
                        ));
                    } else if session.game_mode.is_survival_like() && !session.survival.dead {
                        let pending = session.pending_dig.take();
                        if let Some(dig) = pending
                            && dig.position == (x, y, z) && dig_complete(&dig, now)
                                && let Some(current) = self.get_block_in(&dimension, x, y, z)
                                    && current != AIR_STATE_ID as u32 && current == dig.state_id {
                                        let before = out.len();
                                        break_outcome = Some(self.apply_break(
                                            uuid, session, x, y, z, current, &mut out,
                                        ));
                                        block_broadcast.extend(out[before..].iter().cloned());
                                    }
                        out.push((
                            PACKET_BLOCK_CHANGED_ACK,
                            block_changed_ack_payload(sequence),
                        ));
                    } else {
                        out.push((
                            PACKET_BLOCK_CHANGED_ACK,
                            block_changed_ack_payload(sequence),
                        ));
                    }
                }
                // DROP_ALL_ITEMS / DROP_ITEM：扣减背包并生成物理掉落物实体。
                4 | 5 => {
                    let slot = session.inventory.selected_index();
                    let stack = session.inventory.get(slot);
                    if !stack.is_empty() {
                        let remove = if action == 4 { stack.count } else { 1 };
                        let left = stack.count - remove;
                        let mut thrown = stack.clone();
                        thrown.count = remove;
                        session.inventory.set(
                            slot,
                            if left > 0 {
                                stack.with_count(left)
                            } else {
                                ItemStack::empty()
                            },
                        );
                        let current = session.inventory.get(slot);
                        out.push((
                            PACKET_CONTAINER_SET_SLOT,
                            container_set_slot_payload(inventory_to_menu_slot(slot), &current),
                        ));
                        // 原版朝向：yaw=0 面向 +Z，look = (-sin(yaw)*cos(pitch), -sin(pitch), cos(yaw)*cos(pitch))。
                        let yaw_rad = (session.yaw as f64).to_radians();
                        let pitch_rad = (session.pitch as f64).to_radians();
                        let look_x = -yaw_rad.sin() * pitch_rad.cos();
                        let look_y = -pitch_rad.sin();
                        let look_z = yaw_rad.cos() * pitch_rad.cos();
                        let speed = 0.24; // 25 TPS 下约抛出 4 格，对齐原版手感
                        let entity_id = self.dropped_items.allocate_id();
                        let drop = drops::DroppedItem {
                            entity_id,
                            uuid: DropStore::stable_uuid(entity_id),
                            dimension: dimension.clone(),
                            stack: thrown,
                            x: session.position.0 + look_x * 0.6,
                            y: session.position.1 + 1.2,
                            z: session.position.2 + look_z * 0.6,
                            age_ticks: 0,
                            on_ground: false,
                            motion: (look_x * speed, look_y * speed + 0.08, look_z * speed),
                        };
                        let spawn = drop.spawn_frames();
                        out.extend(spawn.iter().cloned());
                        block_broadcast.extend(spawn);
                        self.dropped_items.insert(drop);
                    }
                }
                _ => {}
            }
        }
        // 锁外派发 MiningSpeed 并按结果落地 PendingDig；无结果时回退原版硬度公式。
        if let Some((event, prev_state, hardness, tool_speed)) = mining_request {
            let plugin_speed = external_bridge::dispatch(event).into_iter().find_map(|action| {
                match action {
                    ExternalAction::MiningSpeedResult { speed }
                        if speed.is_finite() && speed > 0.0 =>
                    {
                        Some(speed)
                    }
                    _ => None,
                }
            });
            let required = tick_aligned_dig_duration(hardness, tool_speed, plugin_speed);
            let mut players = self.players.lock_shard(uuid);
            if let Some(session) = players.get_mut(uuid)
                && session.game_mode.is_survival_like()
                    && !session.survival.dead
                    && self.get_block_in(&dimension, x, y, z) == Some(prev_state)
                {
                    self.apply_start_destroy(
                        uuid,
                        session,
                        x,
                        y,
                        z,
                        prev_state,
                        Instant::now(),
                        required,
                        &mut out,
                        &mut block_broadcast,
                        &mut break_outcome,
                    );
                }
        }
        self.broadcast_except_in(uuid, Some(&dimension), &block_broadcast);
        self.dispatch_block_break_events(uuid, block_break_events, &mut out);
        if let Some(outcome) = break_outcome {
            self.finish_break(uuid, outcome, &mut out);
        }
        out
    }

    /// `ServerboundUseItemOnPacket`：
    /// `hand:VarInt + BlockHitResult(pos:i64, direction:u8, 3×f32, 2×bool) + sequence:VarInt`。
    /// 入站 779 `use_item`：生存模式主手选中食物且饥饿值未满时消耗 1 个并同步生命/饥饿与背包。
    pub(super) fn handle_use_item_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(hand) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(sequence) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(yaw) = read_f32_be(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(pitch) = read_f32_be(payload, &mut idx) else {
            return Vec::new();
        };
        if hand != 0 {
            return Vec::new();
        }
        let mut out = ReplyFrames::new();
        let mut potion_effects: Vec<(u32, i32, i32)> = Vec::new();
        let mut clear_effects = false;
        {
            let mut players = self.players.lock_shard(uuid);
            let Some(session) = players.get_mut(uuid) else {
                return Vec::new();
            };
            if !session.game_mode.is_survival_like() || session.survival.dead {
                return Vec::new();
            }
            let slot_index = session.inventory.selected_index();
            let stack = session.inventory.get(slot_index);
            if stack.is_empty() || stack.count <= 0 {
                return Vec::new();
            }
            let Some(item) = self.registry.item(stack.item) else {
                return Vec::new();
            };
            if brewing::is_potion_item_name(item.name) {
                let Some(potion) = stack.potion.as_deref() else {
                    return Vec::new();
                };
                let effects = brewing::potion_effects(potion);
                if effects.is_empty() {
                    return Vec::new();
                }
                let mut updated = stack;
                updated.count -= 1;
                if updated.count <= 0 {
                    updated = ItemStack::empty();
                }
                session.inventory.set(slot_index, updated);
                out.push((
                    PACKET_BLOCK_CHANGED_ACK,
                    block_changed_ack_payload(sequence),
                ));
                out.extend(Self::inventory_frames(&session.inventory));
                for effect in effects {
                    if let Some(effect_id) = effects::effect_id(effect.effect) {
                        potion_effects.push((
                            effect_id,
                            effect.amplifier,
                            effect.duration_ticks,
                        ));
                    }
                }
            } else {
                if item.name == "minecraft:milk_bucket" {
                    let bucket = self.registry.item_id("minecraft:bucket");
                    let mut updated = stack;
                    updated.count -= 1;
                    if updated.count <= 0 {
                        updated = ItemStack::empty();
                    }
                    session.inventory.set(slot_index, updated);
                    if let Some(bucket) = bucket {
                        session.inventory.add_item(bucket, 1);
                    }
                    out.push((
                        PACKET_BLOCK_CHANGED_ACK,
                        block_changed_ack_payload(sequence),
                    ));
                    out.extend(Self::inventory_frames(&session.inventory));
                    clear_effects = true;
                } else {
                if session.survival.food < crate::player::MAX_FOOD
                    && let Some((nutrition, saturation)) = food::food_properties(item.name)
                {
                    let mut updated = stack;
                    updated.count -= 1;
                    if updated.count <= 0 {
                        updated = ItemStack::empty();
                    }
                    session.inventory.set(slot_index, updated);
                    session.survival.food =
                        (session.survival.food + nutrition).min(crate::player::MAX_FOOD);
                    session.survival.saturation = (session.survival.saturation + saturation)
                        .clamp(0.0, session.survival.food as f32);
                    out.push((
                        PACKET_BLOCK_CHANGED_ACK,
                        block_changed_ack_payload(sequence),
                    ));
                    out.extend(Self::inventory_frames(&session.inventory));
                    let (sync, _) = self.prepare_survival_sync(uuid, session);
                    out.extend(sync);
                    for effect in food::food_effects(item.name) {
                        if let Some(effect_id) = effects::effect_id(effect.effect) {
                            potion_effects.push((
                                effect_id,
                                effect.amplifier,
                                effect.duration_ticks,
                            ));
                        }
                    }
                }
                }
            }
        }
        // 弓/弩/雪球/鸡蛋/末影珍珠：按客户端 yaw/pitch 发射投射物。
        let launched = (|| -> Option<ReplyFrames> {
            let mut players = self.players.lock_shard(uuid);
            let session = players.get_mut(uuid)?;
            let slot_index = session.inventory.selected_index();
            let stack = session.inventory.selected_stack();
            let item_name = self
                .registry
                .item(stack.item)
                .map(|info| info.name)
                .unwrap_or("");
            let kind = projectiles::ProjectileKind::from_item(item_name)?;
            let yaw = if yaw.is_finite() { yaw } else { session.yaw };
            let pitch = if pitch.is_finite() { pitch } else { session.pitch };
            let entity_id = self.projectiles.allocate_id();
            let yaw_rad = (yaw as f64).to_radians();
            let p = Projectile::launch(
                entity_id,
                *uuid,
                &session.dimension,
                kind,
                session.position.0 + yaw_rad.sin() * 0.6,
                session.position.1 + 1.5,
                session.position.2 - yaw_rad.cos() * 0.6,
                yaw,
                pitch,
            );
            let frames = p.spawn_frames();
            self.projectiles.insert(p);
            if session.game_mode == GameMode::Survival && kind != ProjectileKind::Arrow {
                session.inventory.consume_selected(1);
            }
            out.push((
                PACKET_BLOCK_CHANGED_ACK,
                block_changed_ack_payload(sequence),
            ));
            out.push((
                PACKET_CONTAINER_SET_SLOT,
                container_set_slot_payload(
                    inventory_to_menu_slot(slot_index),
                    &session.inventory.selected_stack(),
                ),
            ));
            Some(frames)
        })();
        if let Some(spawn) = launched {
            let mut broadcast = spawn.clone();
            broadcast.push((
                PACKET_BLOCK_CHANGED_ACK,
                block_changed_ack_payload(sequence),
            ));
            out.extend(spawn);
            self.broadcast_except(uuid, &broadcast);
            return out;
        }
        if clear_effects {
            out.extend(self.clear_effects(uuid));
        }
        for (effect_id, amplifier, duration) in potion_effects {
            out.extend(self.apply_effect(uuid, effect_id, amplifier, duration));
        }
        out
    }

    /// 水桶/岩浆桶放置与收集、打火石点火；返回 `None` 表示未处理，继续默认放置流程。
    pub(super) fn apply_bucket_or_flint_for(
        &self,
        uuid: &Uuid,
        dimension: &str,
        clicked: (i32, i32, i32),
        target: (i32, i32, i32),
        sequence: i32,
    ) -> Option<ReplyFrames> {
        let clicked_name = self
            .get_block_in(dimension, clicked.0, clicked.1, clicked.2)
            .and_then(|id| self.registry.block_state_name(id))
            .unwrap_or("minecraft:air")
            .to_string();
        let clicked_base = clicked_name.split('[').next().unwrap_or(&clicked_name);
        let target_name = self
            .get_block_in(dimension, target.0, target.1, target.2)
            .and_then(|id| self.registry.block_state_name(id))
            .unwrap_or("minecraft:air")
            .to_string();
        enum Action {
            Place(u32, Option<&'static str>),
            Collect(u32, Option<&'static str>),
            Ignite(u32, bool),
        }
        let (action, slot_index) = {
            let players = self.players.lock_shard(uuid);
            let session = players.get(uuid)?;
            if session.survival.dead {
                return None;
            }
            let stack = session.inventory.selected_stack();
            let item_name = self.registry.item(stack.item)?.name;
            let survival = session.game_mode == GameMode::Survival;
            let slot_index = session.inventory.selected_index();
            let action = if let Some(kind) = tools::bucket_place_fluid(item_name)
                && fluid::is_replaceable(&target_name, kind)
                && self.player_can_place(dimension, target.0, target.1, target.2)
            {
                let state_id = fluid::fluid_state_id(self.registry, kind, 0)?;
                Action::Place(state_id, survival.then_some("minecraft:bucket"))
            } else if tools::is_empty_bucket(item_name)
                && let Some((kind, 0)) = fluid::fluid_at(&clicked_name)
                && self.player_can_break(dimension, clicked.0, clicked.1, clicked.2)
            {
                let bucket_name = match kind {
                    fluid::FluidKind::Water => "minecraft:water_bucket",
                    fluid::FluidKind::Lava => "minecraft:lava_bucket",
                };
                Action::Collect(u32::from(AIR_STATE_ID), survival.then_some(bucket_name))
            } else if item_name == "minecraft:flint_and_steel"
                && clicked_base == "minecraft:tnt"
                && self.player_can_place(dimension, clicked.0, clicked.1, clicked.2)
            {
                Action::Ignite(
                    self.registry
                        .block_state_id(explosions::TNT_UNSTABLE_STATE)?,
                    survival,
                )
            } else if item_name == "minecraft:flint_and_steel"
                && target_name == "minecraft:air"
                && tools::is_ignitable_support(&clicked_name)
                && self.player_can_place(dimension, target.0, target.1, target.2)
            {
                Action::Ignite(self.registry.block_state_id(tools::FIRE_STATE)?, survival)
            } else {
                return None;
            };
            (action, slot_index)
        };
        let (pos, state_id, ignited_tnt) = match &action {
            Action::Place(state, _) | Action::Ignite(state, _) => (
                if matches!(action, Action::Ignite(_, _) if clicked_base == "minecraft:tnt") {
                    clicked
                } else {
                    target
                },
                *state,
                matches!(action, Action::Ignite(_, _) if clicked_base == "minecraft:tnt"),
            ),
            Action::Collect(state, _) => (clicked, *state, false),
        };
        if ignited_tnt {
            return Some(self.prime_tnt_for(uuid, dimension, pos.0, pos.1, pos.2));
        }
        self.set_block_in(dimension, pos.0, pos.1, pos.2, state_id)?;
        let updated_stack = {
            let mut players = self.players.lock_shard(uuid);
            let session = players.get_mut(uuid)?;
            match &action {
                Action::Place(_, Some(name)) | Action::Collect(_, Some(name)) => {
                    if let Some(item_id) = self.registry.item_id(name) {
                        let mut stack = session.inventory.selected_stack();
                        stack.item = item_id;
                        session.inventory.set(slot_index, stack);
                        Some(session.inventory.selected_stack())
                    } else {
                        None
                    }
                }
                Action::Ignite(_, wear) => {
                    if *wear {
                        durability::wear_selected_tool(self.registry, session);
                        Some(session.inventory.selected_stack())
                    } else {
                        None
                    }
                }
                _ => None,
            }
        };
        let mut out = ReplyFrames::new();
        out.push((PACKET_BLOCK_UPDATE, block_update_payload(pos, state_id)));
        out.push((
            PACKET_BLOCK_CHANGED_ACK,
            block_changed_ack_payload(sequence),
        ));
        if let Some(stack) = updated_stack {
            out.push((
                PACKET_CONTAINER_SET_SLOT,
                container_set_slot_payload(inventory_to_menu_slot(slot_index), &stack),
            ));
        }
        self.broadcast_except_in(
            uuid,
            Some(dimension),
            &[(PACKET_BLOCK_UPDATE, block_update_payload(pos, state_id))],
        );
        Some(out)
    }

    pub(super) fn handle_use_item_on_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let hand_id = read_varint(payload, &mut idx);
        let hand = if hand_id == Some(1) {
            "off_hand"
        } else {
            "main_hand"
        };
        let Some(packed) = read_i64_be(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(direction) = read_u8(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(_hit_x) = read_f32_be(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(hit_y) = read_f32_be(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(_hit_z) = read_f32_be(payload, &mut idx) else {
            return Vec::new();
        };
        if read_u8(payload, &mut idx).is_none() || read_u8(payload, &mut idx).is_none() {
            return Vec::new();
        }
        let Some(sequence) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        let (x, y, z) = unpack_block_pos(packed);
        let Some((dx, dy, dz)) = direction_offset(direction) else {
            return Vec::new();
        };
        let (tx, ty, tz) = (x + dx, y + dy, z + dz);

        // 先派发 UseItemOn：插件返回动作时取消原版放置（对齐 v4 方块交互）。
        if external_bridge::has_sink()
            && let Some(player) = self.external_player(uuid) {
                let dimension = player.dimension.clone();
                let state = self
                    .get_block_in(&dimension, x, y, z)
                    .unwrap_or(u32::from(AIR_STATE_ID));
                let block_name = self
                    .registry
                    .block_state_name(state)
                    .map(str::to_string)
                    .unwrap_or_default();
                let actions = external_bridge::dispatch(ExternalEvent::UseItemOn {
                    player,
                    x,
                    y,
                    z,
                    block_state: state,
                    block_name,
                    hand: hand.to_string(),
                    sequence,
                });
                if !actions.is_empty() {
                    let mut out = self.apply_external_actions(uuid, actions);
                    out.push((
                        PACKET_BLOCK_CHANGED_ACK,
                        block_changed_ack_payload(sequence),
                    ));
                    return out;
                }
            }

        // 右键方块交互：工作台/熔炉/容器窗口优先打开，不触发放置。
        let dimension = {
            let players = self.players.lock_shard(uuid);
            let Some(session) = players.get(uuid) else {
                return Vec::new();
            };
            session.dimension.clone()
        };
        let base_block = self
            .get_block_in(&dimension, x, y, z)
            .and_then(|state| self.registry.block_state_name(state))
            .map(|name| name.split('[').next().unwrap_or(name).to_string())
            .unwrap_or_default();
        let interaction = if base_block == "minecraft:crafting_table" {
            Some(self.open_crafting_table_for(uuid))
        } else if matches!(
            base_block.as_str(),
            "minecraft:anvil" | "minecraft:chipped_anvil" | "minecraft:damaged_anvil"
        ) {
            Some(self.open_anvil_for(uuid, &dimension, x, y, z))
        } else if base_block == "minecraft:enchanting_table" {
            Some(self.open_enchanting_table_for(uuid, &dimension, x, y, z))
        } else if base_block == "minecraft:grindstone" {
            Some(self.open_grindstone_for(uuid, &dimension, x, y, z))
        } else if base_block == "minecraft:smithing_table" {
            Some(self.open_smithing_for(uuid, &dimension, x, y, z))
        } else if base_block == "minecraft:ender_chest" {
            Some(self.open_ender_chest_for(uuid))
        } else if base_block == "minecraft:beacon" {
            Some(self.open_beacon_for(uuid, &dimension, x, y, z))
        } else if matches!(
            base_block.as_str(),
            "minecraft:furnace" | "minecraft:blast_furnace" | "minecraft:smoker"
        ) {
            Some(self.open_furnace_for(uuid, &dimension, x, y, z))
        } else if base_block == "minecraft:brewing_stand" {
            Some(self.open_brewing_for(uuid, &dimension, x, y, z))
        } else if base_block.ends_with("_bed") {
            Some(self.set_bed_spawn_for(uuid, &dimension, x, y, z))
        } else if (base_block == "minecraft:sign" || base_block.ends_with("_sign"))
            && self.block_entity(&dimension, x, y, z).is_some()
        {
            Some(vec![(
                PACKET_OPEN_SIGN_EDITOR,
                open_sign_editor_payload((x, y, z), true),
            )])
        } else if let Some(entity) = self.block_entity(&dimension, x, y, z)
            && containers::is_container_block_entity(&entity)
        {
            Some(self.open_container_for(uuid, &dimension, x, y, z))
        } else {
            None
        };
        if let Some(mut opened) = interaction
            && !opened.is_empty()
        {
            opened.push((
                PACKET_BLOCK_CHANGED_ACK,
                block_changed_ack_payload(sequence),
            ));
            return opened;
        }
        // 右键木门/活板门/栅栏门：切换 open 状态。
        if let Some(mut open_frames) = self.toggle_openable_for(&dimension, x, y, z) {
            open_frames.push((
                PACKET_BLOCK_CHANGED_ACK,
                block_changed_ack_payload(sequence),
            ));
            return open_frames;
        }
        // 右键拉杆/按钮：切换输入信号并触发红石传播。
        if let Some(mut redstone_frames) = self.toggle_redstone_input(
            &dimension,
            x,
            y,
            z,
            self.world_tick.load(Ordering::Relaxed),
        ) {
            redstone_frames.push((
                PACKET_BLOCK_CHANGED_ACK,
                block_changed_ack_payload(sequence),
            ));
            return redstone_frames;
        }

        // 26.4.1 CakeBlock / CandleCakeBlock / CandleBlock 右键语义。
        if let Some(frames) = self.handle_cake_or_candle_use_item_on(
            uuid,
            &dimension,
            (x, y, z),
            hit_y as f64,
            sequence,
            hand,
        ) {
            return frames;
        }

        // 水桶/岩浆桶放置与收集、打火石点火。
        if let Some(frames) =
            self.apply_bucket_or_flint_for(uuid, &dimension, (x, y, z), (tx, ty, tz), sequence)
        {
            return frames;
        }

        // 骨粉催熟：右键作物且主手为骨粉时优先于方块放置。
        if random_ticks::crop_max_age(&base_block).is_some() {
            let uses_bone_meal = {
                let players = self.players.lock_shard(uuid);
                players.get(uuid).is_some_and(|session| {
                    let stack = session.inventory.selected_stack();
                    self.registry
                        .item(stack.item)
                        .is_some_and(|info| info.name == "minecraft:bone_meal")
                })
            };
            if uses_bone_meal {
                return self.apply_bone_meal_for(uuid, &dimension, x, y, z, sequence);
            }
        }

        let mut out = ReplyFrames::new();
        let mut block_broadcast: ReplyFrames = Vec::new();
        let mut players = self.players.lock_shard(uuid);
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        let dimension = session.dimension.clone();
        // 编辑区域保护：拒绝放置时回滚客户端预测，不消耗物品/不触发放置广播。
        if !self.player_can_place(&dimension, tx, ty, tz) {
            out.push((
                PACKET_BLOCK_CHANGED_ACK,
                block_changed_ack_payload(sequence),
            ));
            let state = self
                .get_block_in(&dimension, tx, ty, tz)
                .unwrap_or(u32::from(AIR_STATE_ID));
            out.push((
                PACKET_BLOCK_UPDATE,
                block_update_payload((tx, ty, tz), state),
            ));
            return out;
        }
        let can_place = !session.survival.dead
            && matches!(session.game_mode, GameMode::Creative | GameMode::Survival);
        if can_place {
            let stack = session.inventory.selected_stack();
            let state_id = if stack.is_empty() {
                None
            } else {
                self.registry
                    .item(stack.item)
                    .and_then(|info| u32::try_from(info.block_state_id).ok())
            };
            if let Some(state_id) = state_id {
                let yaw = session.yaw;
                let oriented = tools::oriented_place_state(self.registry, state_id, yaw, false);
                let is_door = self
                    .registry
                    .block_state_name(oriented)
                    .is_some_and(|name| name.split('[').next().unwrap_or(name).ends_with("_door"));
                let upper = is_door.then(|| {
                    tools::oriented_place_state(self.registry, state_id, yaw, true)
                });
                let can_place_upper = upper.is_some()
                    && self.get_block_in(&dimension, tx, ty + 1, tz) == Some(AIR_STATE_ID as u32)
                    && self.player_can_place(&dimension, tx, ty + 1, tz);
                if self.get_block_in(&dimension, tx, ty, tz) == Some(AIR_STATE_ID as u32)
                    && self
                        .set_block_in(&dimension, tx, ty, tz, oriented)
                        .is_some()
                {
                    out.push((
                        PACKET_BLOCK_UPDATE,
                        block_update_payload((tx, ty, tz), oriented),
                    ));
                    block_broadcast.push((
                        PACKET_BLOCK_UPDATE,
                        block_update_payload((tx, ty, tz), oriented),
                    ));
                    if let Some(upper_id) = upper.filter(|_| can_place_upper)
                        && self
                            .set_block_in(&dimension, tx, ty + 1, tz, upper_id)
                            .is_some()
                    {
                        out.push((
                            PACKET_BLOCK_UPDATE,
                            block_update_payload((tx, ty + 1, tz), upper_id),
                        ));
                        block_broadcast.push((
                            PACKET_BLOCK_UPDATE,
                            block_update_payload((tx, ty + 1, tz), upper_id),
                        ));
                    }
                    if session.game_mode == GameMode::Survival {
                        session.inventory.consume_selected(1);
                        let current = session.inventory.selected_stack();
                        out.push((
                            PACKET_CONTAINER_SET_SLOT,
                            container_set_slot_payload(
                                inventory_to_menu_slot(session.inventory.selected_index()),
                                &current,
                            ),
                        ));
                    }
                }
            }
        }
        out.push((
            PACKET_BLOCK_CHANGED_ACK,
            block_changed_ack_payload(sequence),
        ));
        drop(players);
        self.broadcast_except_in(uuid, Some(&dimension), &block_broadcast);
        if !block_broadcast.is_empty() && external_bridge::has_sink()
            && let Some(player) = self.external_player(uuid) {
                let state = self
                    .get_block_in(&dimension, tx, ty, tz)
                    .unwrap_or(u32::from(AIR_STATE_ID));
                let block_name = self
                    .registry
                    .block_state_name(state)
                    .map(str::to_string)
                    .unwrap_or_default();
                let actions = external_bridge::dispatch(ExternalEvent::BlockPlace {
                    player,
                    x: tx,
                    y: ty,
                    z: tz,
                    block_state: state,
                    block_name,
                });
                out.extend(self.apply_external_actions(uuid, actions));
            }
        out
    }

    /// `ServerboundSetCarriedItemPacket`：slot i16 BE。
    pub(super) fn handle_set_carried_item_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(slot) = read_i16_be(payload, &mut idx) else {
            return Vec::new();
        };
        if !(0..9).contains(&slot) {
            return Vec::new();
        }
        let mut players = self.players.lock_shard(uuid);
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        session.inventory.selected = slot as u8;
        vec![(PACKET_SET_HELD_SLOT, set_held_slot_payload(slot as u8))]
    }

}
