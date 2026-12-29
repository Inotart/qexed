//! 死亡事件、方块破坏两阶段与挖掘速度/掉落事件（`PlayWorld` 分片实现，零行为变更）。

use super::*;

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

    /// 破坏方块第一阶段（持 `players` 锁）：更新区块、写入方块更新帧，并收集待派发事件。
    /// 返回 `BreakOutcome`，由调用者在释放锁后调用 [`PlayWorld::finish_break`] 完成派发与掉落结算。
    pub(super) fn apply_break(
        &self,
        uuid: &Uuid,
        session: &mut PlayerSession,
        x: i32,
        y: i32,
        z: i32,
        state_id: u32,
        out: &mut ReplyFrames,
    ) -> BreakOutcome {
        let dimension = session.dimension.clone();
        let mut block_break_event = None;
        let mut tool_worn = false;
        if self
            .set_block_in(&dimension, x, y, z, AIR_STATE_ID as u32)
            .is_some()
        {
            out.push((
                PACKET_BLOCK_UPDATE,
                block_update_payload((x, y, z), AIR_STATE_ID as u32),
            ));
            block_break_event = self.block_break_event(uuid, session, x, y, z, state_id);
            tool_worn = durability::wear_selected_tool(self.registry, session);
        }
        if tool_worn {
            out.push((
                PACKET_CONTAINER_SET_CONTENT,
                container_set_content_payload(&session.inventory.slots),
            ));
        }
        let default_drop_item = if session.game_mode.is_survival_like() {
            drop_item_for_block_state(self.registry, state_id)
        } else {
            None
        };
        let drops_event = if session.game_mode.is_survival_like() && external_bridge::has_sink() {
            self.block_drops_event(uuid, session, x, y, z, state_id, default_drop_item)
        } else {
            None
        };
        BreakOutcome {
            block_break_event,
            drops_event,
            default_drop_item,
        }
    }

    /// 破坏方块第二阶段（不持 `players` 锁）：派发 `BlockBreak`/`BlockDrops`，
    /// 应用插件掉落并同步背包帧。无外部桥接时完全保持内置掉落行为。
    pub(super) fn finish_break(&self, uuid: &Uuid, outcome: BreakOutcome, out: &mut ReplyFrames) {
        if let Some(event) = outcome.block_break_event {
            self.dispatch_block_break_events(uuid, vec![event], out);
        }
        let mut drops = outcome.default_drop_item.map(|item| vec![(item, 1)]);
        let mut has_plugin_result = false;
        let mut cancel = false;
        let mut plugin_drops: Vec<(u32, i32)> = Vec::new();
        if let Some(event) = outcome.drops_event {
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
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = players.get_mut(uuid) else {
            return;
        };
        if !session.game_mode.is_survival_like() {
            return;
        }
        let mut changed = false;
        for (item, count) in drops {
            if session.inventory.add_item(item, count) < count {
                changed = true;
            }
        }
        if changed {
            out.push((
                PACKET_CONTAINER_SET_CONTENT,
                container_set_content_payload(&session.inventory.slots),
            ));
        }
    }

    /// 生存 START_DESTROY_BLOCK 的实际落地：按插件修正后的所需时长建立/结算挖掘。
    pub(super) fn apply_start_destroy(
        &self,
        uuid: &Uuid,
        session: &mut PlayerSession,
        x: i32,
        y: i32,
        z: i32,
        state_id: u32,
        now: Instant,
        required: Duration,
        out: &mut ReplyFrames,
        block_broadcast: &mut ReplyFrames,
        break_outcome: &mut Option<BreakOutcome>,
    ) {
        let dig = PendingDig::with_required((x, y, z), state_id, now, required);
        if dig.can_finish(now) {
            session.pending_dig = None;
            let before = out.len();
            *break_outcome = Some(self.apply_break(uuid, session, x, y, z, state_id, out));
            block_broadcast.extend(out[before..].iter().cloned());
        } else {
            session.pending_dig = Some(dig);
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
            speed: 1.0,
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
