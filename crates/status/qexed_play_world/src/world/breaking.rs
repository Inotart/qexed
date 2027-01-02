//! 死亡事件、方块破坏两阶段与挖掘速度/掉落事件（`PlayWorld` 分片实现，零行为变更）。

use super::*;
use crate::player::BREAK_EARLY_TOLERANCE;
use qexed_block_behavior::BrokenEvent;

/// r1 世界 tick 间隔为 40ms（25 TPS）。挖掘时长按 tick 量化，不按墙钟提前完成。
pub(super) const SERVER_TICK_DURATION: Duration = Duration::from_millis(40);
const SERVER_TICKS_PER_SECOND: f64 = 25.0;
/// 原版破坏时间系数：`hardness * 1.5 / speed` 秒。
const VANILLA_BREAK_FACTOR: f64 = 1.5;

/// 按 25 TPS 计算原版挖掘所需 tick 数（至少 1 tick）。
/// 徒手或工具不匹配时 `tool_speed` 为 `None`（速度 1.0）；插件速度作为倍率叠加。
pub(super) fn required_dig_ticks(
    hardness: f32,
    tool_speed: Option<f32>,
    plugin_speed: Option<f32>,
) -> u64 {
    let hardness = hardness.max(0.0) as f64;
    if !hardness.is_finite() {
        return 1;
    }
    if hardness <= 0.0 {
        // 原版：硬度 0 的方块（火把、红石粉、花等）瞬时破坏。
        return 0;
    }
    let tool = tool_speed
        .filter(|speed| speed.is_finite() && *speed > 0.0)
        .unwrap_or(1.0) as f64;
    let plugin = plugin_speed
        .filter(|speed| speed.is_finite() && *speed > 0.0)
        .unwrap_or(1.0) as f64;
    let speed = (tool * plugin).max(0.01);
    (hardness * VANILLA_BREAK_FACTOR * SERVER_TICKS_PER_SECOND / speed)
        .ceil()
        .max(1.0) as u64
}

/// 构造 `PendingDig.required`：按 40ms/tick 对齐，并补偿 `PendingDig::can_finish`
/// 的 75ms 容差，使实际完成恰好落在应有 tick 数上，不会一两 tick 就挖掉石头。
pub(super) fn tick_aligned_dig_duration(
    hardness: f32,
    tool_speed: Option<f32>,
    plugin_speed: Option<f32>,
) -> Duration {
    if !hardness.is_finite() {
        return SERVER_TICK_DURATION + BREAK_EARLY_TOLERANCE;
    }
    if hardness <= 0.0 {
        // 原版：零硬度方块在 START_DESTROY 当帧瞬时破坏。
        return Duration::ZERO;
    }
    SERVER_TICK_DURATION.saturating_mul(required_dig_ticks(hardness, tool_speed, plugin_speed) as u32)
        + BREAK_EARLY_TOLERANCE
}

/// 按 tick 判定挖掘进度是否已到（不叠加 `PendingDig::can_finish` 的容差）。
pub(super) fn dig_complete(dig: &PendingDig, now: Instant) -> bool {
    now.saturating_duration_since(dig.started)
        >= dig.required.saturating_sub(BREAK_EARLY_TOLERANCE)
}

impl PlayWorld {
    /// 在释放 `players` 锁之后派发死亡事件，并将插件动作落地到当前玩家帧。
    pub(super) fn apply_death_event(
        &self,
        uuid: &Uuid,
        event: Option<ExternalEvent>,
        out: &mut ReplyFrames,
    ) {
        if let Some(event) = event
            && external_bridge::has_sink() {
                let actions = external_bridge::dispatch(event);
                out.extend(self.apply_external_actions(uuid, actions));
            }
    }

    /// 从已持有的 `PlayerSession` 构造外部玩家快照（避免重入 `players` 锁）。
    pub(super) fn external_player_snapshot(&self, uuid: &Uuid, session: &PlayerSession) -> ExternalPlayer {
        ExternalPlayer {
            uuid: uuid.to_string(),
            username: session.username.clone(),
            entity_id: self.player_entity_id(uuid),
            dimension: session.dimension.clone(),
            language: "zh-CN".to_string(),
            game_mode: session.game_mode.as_u8() as i32,
            x: session.position.0,
            y: session.position.1,
            z: session.position.2,
            yaw: session.yaw,
            pitch: session.pitch,
            on_ground: self
                .on_ground
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(uuid)
                .copied()
                .unwrap_or(false),
        }
    }

    pub(super) fn block_break_event(
        &self,
        uuid: &Uuid,
        session: &PlayerSession,
        x: i32,
        y: i32,
        z: i32,
        state_id: u32,
    ) -> Option<ExternalEvent> {
        if !external_bridge::has_sink() {
            return None;
        }
        let block_name = self
            .registry
            .block_state_name(state_id)
            .unwrap_or("minecraft:stone")
            .to_string();
        Some(ExternalEvent::BlockBreak {
            player: self.external_player_snapshot(uuid, session),
            x,
            y,
            z,
            block_state: state_id,
            block_name,
        })
    }

    pub(super) fn dispatch_block_break_events(
        &self,
        uuid: &Uuid,
        events: Vec<ExternalEvent>,
        out: &mut ReplyFrames,
    ) {
        for event in events {
            if external_bridge::has_sink() {
                let actions = external_bridge::dispatch(event);
                out.extend(self.apply_external_actions(uuid, actions));
            }
        }
    }

    /// 在锁外派发方块行为 `on_broken`：不持 `players` 锁，空注册表时 AtomicBool 零开销早退。
    pub(super) fn dispatch_block_broken_for(
        &self,
        uuid: &Uuid,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        state_id: u32,
    ) {
        if !self.has_block_behaviors()
            || super::interact::BehaviorDispatchGuard::enter().is_none()
        {
            return;
        }
        let tick = self.world_tick.load(Ordering::Relaxed);
        let Some(base) = super::interact::behavior_context(
            self,
            dimension,
            x,
            y,
            z,
            state_id,
            tick,
            tick ^ ((x as u64) << 32) ^ ((z as u64) << 16),
        ) else {
            return;
        };
        let holder = {
            let players = self.players.lock_shard(uuid);
            players
                .get(uuid)
                .map(|session| session.inventory.selected_index())
        };
        let actor = holder.map(|_| actor_handle_for(uuid));
        let tool_slot = holder.map(|index| item_slot_handle_for(actor_handle_for(uuid), index));
        let frames = self.dispatch_block_broken(&BrokenEvent {
            base,
            breaker: actor,
            tool_slot,
        });
        super::interact::broadcast_behavior_frames(self, dimension, &frames);
    }

    /// 不持 `players` 锁的破坏第一阶段：先改世界并广播方块更新，再短暂加锁结算工具磨损与掉落实体事件。
    /// 持锁调用 `set_block_in` 会经 `refresh_shape_neighbors` 重入 `players.fold_shards` 自死锁。
    pub(super) fn apply_break_unlocked(
        &self,
        uuid: &Uuid,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        state_id: u32,
        out: &mut ReplyFrames,
    ) -> Option<BreakOutcome> {
        self.set_block_in(dimension, x, y, z, AIR_STATE_ID as u32)?;
        out.push((
            PACKET_BLOCK_UPDATE,
            block_update_payload((x, y, z), AIR_STATE_ID as u32),
        ));
        // 生存破坏：方块行为 `on_broken` 分发入口（创造破坏在 interact.rs 同入口分发）。
        self.dispatch_block_broken_for(uuid, dimension, x, y, z, state_id);
        let (block_break_event, default_drop_item, drops_event) = {
            let mut players = self.players.lock_shard(uuid);
            let Some(session) = players.get_mut(uuid) else {
                return Some(BreakOutcome {
                    block_break_event: None,
                    drops_event: None,
                    default_drop_item: None,
                });
            };
            let block_break_event = self.block_break_event(uuid, session, x, y, z, state_id);
            if durability::wear_selected_tool(self.registry, session) {
                out.push((
                    PACKET_CONTAINER_SET_CONTENT,
                    container_set_content_payload(&session.inventory.slots),
                ));
            }
            if session.game_mode.is_survival_like() {
                let default_drop_item = drop_item_for_block_state(self.registry, state_id);
                let drops_event = self.block_drops_event(
                    uuid,
                    session,
                    x,
                    y,
                    z,
                    state_id,
                    default_drop_item,
                );
                (block_break_event, default_drop_item, drops_event)
            } else {
                (block_break_event, None, None)
            }
        };
        Some(BreakOutcome {
            block_break_event,
            drops_event,
            default_drop_item,
        })
    }

    /// 破坏方块第二阶段（不持 `players` 锁）：派发 `BlockBreak`/`BlockDrops`，
    /// 应用插件掉落并生成物理掉落物实体（重力 + 20 tick 冷却后自然拾取）。
    pub(super) fn finish_break(&self, uuid: &Uuid, outcome: BreakOutcome, out: &mut ReplyFrames) {
        if let Some(event) = outcome.block_break_event {
            self.dispatch_block_break_events(uuid, vec![event], out);
        }
        // 先取出方块坐标/维度，供物理掉落实体在方块中心生成。
        let drop_origin = outcome.drops_event.as_ref().and_then(|event| match event {
            ExternalEvent::BlockDrops {
                dimension,
                x,
                y,
                z,
                ..
            } => Some((dimension.clone(), (*x, *y, *z))),
            _ => None,
        });
        let mut drops = outcome.default_drop_item.map(|item| vec![(item, 1)]);
        let mut has_plugin_result = false;
        let mut cancel = false;
        let mut plugin_drops: Vec<(u32, i32)> = Vec::new();
        if let Some(event) = outcome.drops_event
            && external_bridge::has_sink()
        {
            let actions = external_bridge::dispatch(event);
            for action in actions {
                if let ExternalAction::BlockDropsResult {
                    cancel: replace,
                    items,
                    ..
                } = action
                {
                    has_plugin_result = true;
                    // 对齐 v4 `BlockDropResponse.replace`：true 替换内置掉落，false 追加。
                    if replace {
                        cancel = true;
                        plugin_drops.clear();
                    }
                    for item in items {
                        let count = item.count.min(64);
                        if count <= 0 {
                            continue;
                        }
                        if let Some(id) =
                            resolve_external_drop_item(self.registry, &item.item_name, item.item_id)
                        {
                            plugin_drops.push((id, count));
                        } else {
                            log::warn!(
                                "[qexed_play_world] unknown plugin block drop item: {}",
                                item.item_name
                            );
                        }
                    }
                }
            }
        }
        if has_plugin_result {
            let mut resolved = if cancel {
                Vec::new()
            } else {
                drops.take().unwrap_or_default()
            };
            resolved.extend(plugin_drops);
            drops = Some(resolved);
        }
        let Some(drops) = drops.filter(|drops| !drops.is_empty()) else {
            return;
        };
        let Some((dimension, pos)) = drop_origin else {
            return;
        };
        self.spawn_block_drops(uuid, &dimension, pos, drops, out);
    }

    /// 生成物理 `minecraft:item` 掉落物：ID/UUID 来自 `DropStore`，
    /// 坐标在方块中心附近轻微散布，spawn 帧回发攻击者并广播给附近同维度玩家。
    fn spawn_block_drops(
        &self,
        uuid: &Uuid,
        dimension: &str,
        (x, y, z): (i32, i32, i32),
        drops: Vec<(u32, i32)>,
        out: &mut ReplyFrames,
    ) {
        for (index, (item, count)) in drops.into_iter().enumerate() {
            if item == 0 || count <= 0 {
                continue;
            }
            let entity_id = self.dropped_items.allocate_id();
            let seed = (entity_id as u64)
                ^ (x as u64).wrapping_mul(0x9E37_79B9).wrapping_shl(16)
                ^ (y as u64).wrapping_mul(0xBF58_476D).wrapping_shl(8)
                ^ (z as u64).wrapping_mul(0x94D0_49BB)
                ^ (index as u64).wrapping_mul(0x517C_C1B7);
            let jitter = |salt: u64| -> f64 {
                let value = seed.wrapping_mul(salt).rotate_left(17) ^ (seed >> 13);
                ((value % 1001) as f64 / 1000.0 - 0.5) * 0.2
            };
            let drop = drops::DroppedItem {
                entity_id,
                uuid: DropStore::stable_uuid(entity_id),
                dimension: dimension.to_string(),
                stack: ItemStack::new(item, count),
                x: x as f64 + 0.5 + jitter(0x2545_F491),
                y: y as f64 + 0.5 + jitter(0x7FEB_352D),
                z: z as f64 + 0.5 + jitter(0xA5A3_56C1),
                age_ticks: 0,
                on_ground: false,
                motion: (jitter(0x9E37_79B9) * 0.04, 0.05, jitter(0x85EB_CA6B) * 0.04),
            };
            let spawn = drop.spawn_frames();
            out.extend(spawn.iter().cloned());
            self.broadcast_near_actor(uuid, &spawn);
            self.dropped_items.insert(drop);
        }
    }

    /// 生存 START_DESTROY_BLOCK 的落点：瞬时破坏返回坐标交由调用方在释放 `players` 锁后执行，
    /// 否则记录 `PendingDig` 并返回 `None`。
    pub(super) fn apply_start_destroy(
        session: &mut PlayerSession,
        x: i32,
        y: i32,
        z: i32,
        state_id: u32,
        now: Instant,
        required: Duration,
    ) -> Option<(i32, i32, i32, u32)> {
        let dig = PendingDig::with_required((x, y, z), state_id, now, required);
        if dig_complete(&dig, now) {
            session.pending_dig = None;
            Some((x, y, z, state_id))
        } else {
            session.pending_dig = Some(dig);
            None
        }
    }

    pub(super) fn mining_speed_event(
        &self,
        uuid: &Uuid,
        session: &PlayerSession,
        x: i32,
        y: i32,
        z: i32,
        state_id: u32,
        block_name: &str,
        hardness: f32,
    ) -> ExternalEvent {
        let held = session.inventory.selected_stack();
        ExternalEvent::MiningSpeed {
            player: self.external_player_snapshot(uuid, session),
            dimension: session.dimension.clone(),
            x,
            y,
            z,
            block_state: state_id,
            block_name: block_name.to_string(),
            tool_item: self
                .registry
                .item(held.item)
                .map(|info| info.name.to_string())
                .unwrap_or_default(),
            tool_count: held.count,
            tool_item_id: (held.item != 0).then_some(held.item as i32),
            hardness,
            speed: durability::dig_speed(self.registry, &held, block_name).unwrap_or(1.0)
                * self.mining_speed_multiplier(uuid),
        }
    }

    pub(super) fn block_drops_event(
        &self,
        uuid: &Uuid,
        session: &PlayerSession,
        x: i32,
        y: i32,
        z: i32,
        state_id: u32,
        default_drop_item: Option<u32>,
    ) -> Option<ExternalEvent> {
        let held = session.inventory.selected_stack();
        let block_name = self
            .registry
            .block_state_name(state_id)
            .unwrap_or("minecraft:stone")
            .to_string();
        Some(ExternalEvent::BlockDrops {
            player: self.external_player_snapshot(uuid, session),
            dimension: session.dimension.clone(),
            x,
            y,
            z,
            block_state: state_id,
            block_name,
            tool_item: self
                .registry
                .item(held.item)
                .map(|info| info.name.to_string())
                .unwrap_or_default(),
            tool_count: held.count,
            tool_item_id: (held.item != 0).then_some(held.item as i32),
            default_item: default_drop_item
                .and_then(|id| self.registry.item(id))
                .map(|info| info.name.to_string())
                .unwrap_or_default(),
            default_item_id: default_drop_item.map(|id| id as i32),
        })
    }

}
