//! 玩家动作、物品使用、桶/打火石与方块交互（`PlayWorld` 分片实现）。

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::sync::Mutex;

use super::*;
use super::breaking::{dig_complete, tick_aligned_dig_duration};

/// 原版按住右键进食计时：单玩家进度按 `(world 地址, UUID)` 隔离。
#[derive(Debug, Clone)]
struct EatingState {
    item_name: String,
    complete_at_tick: u64,
}

const EATING_SHARDS: usize = 16;

static EATING_STATES: OnceLock<[Mutex<HashMap<(usize, Uuid), EatingState>>; EATING_SHARDS]> =
    OnceLock::new();
/// 进食活跃计数：无进食时热路径免锁跳过。
static EATING_ACTIVE: OnceLock<[AtomicU64; EATING_SHARDS]> = OnceLock::new();

fn eating_shard(uuid: &Uuid) -> usize {
    uuid.as_u128() as usize % EATING_SHARDS
}

fn eating_states(uuid: &Uuid) -> &'static Mutex<HashMap<(usize, Uuid), EatingState>> {
    &EATING_STATES.get_or_init(|| std::array::from_fn(|_| Mutex::new(HashMap::new())))[eating_shard(uuid)]
}

fn eating_active(uuid: &Uuid) -> &'static AtomicU64 {
    &EATING_ACTIVE.get_or_init(|| std::array::from_fn(|_| AtomicU64::new(0)))[eating_shard(uuid)]
}

impl PlayWorld {
    #[cfg(test)]
    pub(super) fn eating_complete_at(&self, uuid: &Uuid) -> Option<u64> {
        eating_states(uuid)
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&(self.world_addr(), *uuid))
            .map(|state| state.complete_at_tick)
    }
}

/// 饮用返还空瓶：优先叠加/放入非选中槽；背包无空位时返回 false（改由实体掉落）。
fn add_returned_container_item(inventory: &mut Inventory, item_id: u32, selected: usize) -> bool {
    let max_stack = 64;
    for slot in 0..inventory.slots.len() {
        if slot == selected {
            continue;
        }
        let stack = inventory.get(slot);
        if stack.item == item_id && stack.count > 0 && stack.count < max_stack {
            let mut merged = stack;
            merged.count += 1;
            inventory.set(slot, merged);
            return true;
        }
    }
    for slot in 0..inventory.slots.len() {
        if slot == selected {
            continue;
        }
        if inventory.get(slot).is_empty() {
            inventory.set(slot, ItemStack::new(item_id, 1));
            return true;
        }
    }
    false
}

impl PlayWorld {
    /// 背包满时把返还的空瓶作为 `minecraft:item` 实体掉在玩家脚边（原版满背包行为）。
    /// 调用方负责在释放玩家分片锁后广播 `broadcast`。
    fn spawn_returned_container_drop(
        &self,
        dimension: &str,
        position: (f64, f64, f64),
        item_id: u32,
        out: &mut ReplyFrames,
        broadcast: &mut ReplyFrames,
    ) {
        let entity_id = self.dropped_items.allocate_id();
        let drop = drops::DroppedItem {
            entity_id,
            uuid: DropStore::stable_uuid(entity_id),
            dimension: dimension.to_string(),
            stack: ItemStack::new(item_id, 1),
            x: position.0,
            y: position.1 + 1.2,
            z: position.2,
            age_ticks: 0,
            on_ground: false,
            motion: (0.0, 0.05, 0.0),
        };
        let spawn = drop.spawn_frames();
        out.extend(spawn.iter().cloned());
        broadcast.extend(spawn);
        self.dropped_items.insert(drop);
    }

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
                        self.dropped_items.insert_thrown(drop);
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
        let mut broadcast = ReplyFrames::new();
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
                // Wiki Potion#Usage：饮用后返还空玻璃瓶（优先非选中槽，背包满则掉落实体）。
                if let Some(bottle) = self.registry.item_id("minecraft:glass_bottle")
                    && !add_returned_container_item(&mut session.inventory, bottle, slot_index)
                {
                    self.spawn_returned_container_drop(
                        &session.dimension,
                        session.position,
                        bottle,
                        &mut out,
                        &mut broadcast,
                    );
                }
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
                } else if (session.survival.food < crate::player::MAX_FOOD
                    || food::is_always_edible(item.name))
                    && food::food_properties(item.name).is_some()
                {
                    // Wiki Food#Consumption time：按住右键 32 tick（干海带 16 / 蜂蜜瓶 40）才消耗。
                    // 兼容说明：从未推进过世界 tick 的旧宿主测试夹具直接结算，进入 tick 循环后严格按原版计时。
                    let now_tick = self.current_effect_tick();
                    let complete_at_tick = if now_tick == 0 {
                        0
                    } else {
                        now_tick + food::eat_ticks(item.name)
                    };
                    let inserted = eating_states(uuid)
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .insert(
                            (self.world_addr(), *uuid),
                            EatingState {
                                item_name: item.name.to_string(),
                                complete_at_tick,
                            },
                        )
                        .is_none();
                    if inserted {
                        eating_active(uuid).fetch_add(1, Ordering::Relaxed);
                    }
                    out.push((
                        PACKET_BLOCK_CHANGED_ACK,
                        block_changed_ack_payload(sequence),
                    ));
                }
                // 满饥饿且非特殊食物：不可食用，不消耗物品也不产生回复帧。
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
        if !broadcast.is_empty() {
            self.broadcast_except(uuid, &broadcast);
        }
        // 兼容从未推进世界 tick 的旧宿主夹具：立刻完成本次进食结算。
        if eating_active(uuid).load(Ordering::Relaxed) > 0
            && eating_states(uuid)
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(&(self.world_addr(), *uuid))
                .is_some_and(|state| state.complete_at_tick == 0)
        {
            out.extend(self.tick_food_eating_for(uuid, 0));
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
        let Some(hit_x) = read_f32_be(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(hit_y) = read_f32_be(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(hit_z) = read_f32_be(payload, &mut idx) else {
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
                let is_door = self
                    .registry
                    .block_state_name(state_id)
                    .is_some_and(|name| name.split('[').next().unwrap_or(name).ends_with("_door"));
                let door_states = if is_door {
                    let getter = |gx: i32, gy: i32, gz: i32| -> Option<String> {
                        self.get_block_in(&dimension, gx, gy, gz)
                            .and_then(|id| self.registry.block_state_name(id))
                            .map(str::to_string)
                    };
                    tools::door_place_states(
                        self.registry,
                        state_id,
                        yaw,
                        (tx, ty, tz),
                        x as f64 + hit_x as f64,
                        z as f64 + hit_z as f64,
                        getter,
                    )
                } else {
                    None
                };
                let oriented = match door_states {
                    Some((lower, _)) => lower,
                    None if is_door => state_id, // 支撑/空间不合格：禁止放置
                    None => tools::oriented_place_state(self.registry, state_id, yaw, false),
                };
                let upper = door_states.map(|(_, upper)| upper);
                let can_place_upper = upper.is_some()
                    && self.get_block_in(&dimension, tx, ty + 1, tz) == Some(AIR_STATE_ID as u32)
                    && self.player_can_place(&dimension, tx, ty + 1, tz);
                if (!is_door || door_states.is_some())
                    && self.get_block_in(&dimension, tx, ty, tz) == Some(AIR_STATE_ID as u32)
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

    /// 进食计时到期时消耗 1 个食物并结算饥饿/饱和/食物效果与容器同步。
    /// 由 `status_effects.rs::tick_effects_for` 每 tick 驱动。
    pub(super) fn tick_food_eating_for(&self, uuid: &Uuid, tick: u64) -> ReplyFrames {
        if eating_active(uuid).load(Ordering::Relaxed) == 0 {
            return Vec::new();
        }
        let pending = {
            let mut states = eating_states(uuid).lock().unwrap_or_else(|e| e.into_inner());
            let key = (self.world_addr(), *uuid);
            if states
                .get(&key)
                .is_some_and(|state| tick >= state.complete_at_tick)
            {
                eating_active(uuid).fetch_sub(1, Ordering::Relaxed);
                states.remove(&key)
            } else {
                None
            }
        };
        let Some(pending) = pending else {
            return Vec::new();
        };
        let Some((nutrition, saturation)) = food::food_properties(&pending.item_name) else {
            return Vec::new();
        };
        let mut out = ReplyFrames::new();
        let mut broadcast = ReplyFrames::new();
        let mut food_effects: Vec<(u32, i32, i32)> = Vec::new();
        let mut clear_poison = false;
        let mut chorus_position = None;
        let mut returned_bottle_drop = None;
        {
            let mut players = self.players.lock_shard(uuid);
            let Some(session) = players.get_mut(uuid) else {
                return Vec::new();
            };
            if session.survival.dead {
                return Vec::new();
            }
            let slot = session.inventory.selected_index();
            let stack = session.inventory.get(slot);
            if stack.is_empty()
                || self
                    .registry
                    .item(stack.item)
                    .is_none_or(|info| info.name != pending.item_name)
            {
                return Vec::new();
            }
            let mut updated = stack;
            updated.count -= 1;
            if updated.count <= 0 {
                updated = ItemStack::empty();
            }
            session.inventory.set(slot, updated);
            // 蜂蜜瓶饮用后返还空玻璃瓶，并清除 poison。
            if pending.item_name == "minecraft:honey_bottle"
                && let Some(bottle) = self.registry.item_id("minecraft:glass_bottle")
            {
                if !add_returned_container_item(&mut session.inventory, bottle, slot) {
                    returned_bottle_drop = Some((session.dimension.clone(), session.position, bottle));
                }
                clear_poison = true;
            }
            session.survival.food =
                (session.survival.food + nutrition).min(crate::player::MAX_FOOD);
            session.survival.saturation = (session.survival.saturation + saturation)
                .clamp(0.0, session.survival.food as f32);
            out.extend(Self::inventory_frames(&session.inventory));
            let (sync, _) = self.prepare_survival_sync(uuid, session);
            out.extend(sync);
            if pending.item_name == "minecraft:chorus_fruit" {
                chorus_position = Some(session.position);
            }
            for effect in food::food_effects(&pending.item_name) {
                if let Some(effect_id) = effects::effect_id(effect.effect) {
                    food_effects.push((effect_id, effect.amplifier, effect.duration_ticks));
                }
            }
        }
        if let Some((dim, position, bottle)) = returned_bottle_drop {
            self.spawn_returned_container_drop(&dim, position, bottle, &mut out, &mut broadcast);
            self.broadcast_except(uuid, &broadcast);
        }
        if clear_poison {
            out.extend(self.remove_effect(uuid, effects::effect_id("poison").unwrap_or(18)));
        }
        for (effect_id, amplifier, duration) in food_effects {
            out.extend(self.apply_effect(uuid, effect_id, amplifier, duration));
        }
        if let Some((px, py, pz)) = chorus_position {
            // 紫颂果随机短距传送（wiki Food#Effects）：有界候选，优先落在固体支撑的安全空格。
            let (tx, ty, tz) = (px.floor() as i32, py.floor() as i32, pz.floor() as i32);
            let dim = self.dimension_of(uuid).unwrap_or_else(|| OVERWORLD.to_string());
            let seed = (tick as i64)
                ^ ((tx as i64).wrapping_mul(0x9E37_79B9))
                ^ ((tz as i64).wrapping_mul(0xBF58_476D));
            for offset in 0..16 {
                let dx = ((seed.wrapping_mul(offset + 1).rotate_left(13)) % 9) as i32 - 4;
                let dz = ((seed.wrapping_mul(offset + 7).rotate_left(19)) % 9) as i32 - 4;
                let (nx, nz) = (tx + dx, tz + dz);
                let support = self
                    .get_block_in(&dim, nx, ty - 1, nz)
                    .and_then(|id| self.registry.block_state_name(id))
                    .is_some_and(|name| {
                        name.split('[').next().unwrap_or(name) != "minecraft:air"
                            && fluid::fluid_at(name).is_none()
                    });
                let head = self
                    .get_block_in(&dim, nx, ty, nz)
                    .and_then(|id| self.registry.block_state_name(id))
                    .is_some_and(|name| matches!(name.split('[').next().unwrap_or(name), "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"));
                if support && head {
                    out.extend(self.teleport_for(uuid, nx as f64 + 0.5, ty as f64, nz as f64 + 0.5));
                    break;
                }
            }
        }
        out.push(crate::sound::sound_frame(
            "minecraft:entity.player.eat",
            crate::sound::SOURCE_PLAYER,
            self.players.lock_shard(uuid).get(uuid).map_or((0.0, 0.0, 0.0), |s| s.position),
            0.5,
            1.0,
            tick as i64,
        ));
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
