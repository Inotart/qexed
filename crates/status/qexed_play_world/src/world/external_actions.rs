//! 外部事件快照、动作落地与方块编辑刷盘（`PlayWorld` 分片实现，零行为变更）。

use super::*;

impl PlayWorld {
    /// 当前玩家快照（供 v4 WASM 插件事件载荷使用）。
    pub(super) fn external_player(&self, uuid: &Uuid) -> Option<ExternalPlayer> {
        let players = self.players.lock_shard(uuid);
        let session = players.get(uuid)?;
        Some(self.external_player_snapshot(uuid, session))
    }

    /// 将外部事件插件返回的动作在 r1 PlayWorld 中落地。
    ///
    /// `SetBlock`/`BreakBlock` 按连续批次收集并按区块批量写入，遇到其他动作前先 flush，
    /// 保证“先铺棋盘再传送”这类顺序语义。
    pub(super) fn apply_external_actions(&self, uuid: &Uuid, actions: Vec<ExternalAction>) -> ReplyFrames {
        let mut out = ReplyFrames::new();
        let mut edits: Vec<BlockEdit> = Vec::new();
        for action in actions {
            match action {
                ExternalAction::SetBlock {
                    dimension,
                    x,
                    y,
                    z,
                    block,
                } => {
                    let state = self
                        .registry
                        .block_state_id(&block)
                        .unwrap_or(u32::from(AIR_STATE_ID));
                    if let Some(dimension) = dimension::normalize(&dimension) {
                        edits.push(BlockEdit {
                            dimension,
                            x,
                            y,
                            z,
                            state,
                        });
                    }
                }
                ExternalAction::BreakBlock {
                    dimension,
                    x,
                    y,
                    z,
                } => {
                    if let Some(dimension) = dimension::normalize(&dimension) {
                        edits.push(BlockEdit {
                            dimension,
                            x,
                            y,
                            z,
                            state: u32::from(AIR_STATE_ID),
                        });
                    }
                }
                other => {
                    self.flush_block_edits(uuid, &mut edits, &mut out);
                    self.apply_single_external_action(uuid, other, &mut out);
                }
            }
        }
        self.flush_block_edits(uuid, &mut edits, &mut out);
        out
    }

    /// 按 `(dimension, cx, cz)` 去重加载/落盘，并把 `block_update` 按维度投递。
    pub(super) fn flush_block_edits(&self, uuid: &Uuid, edits: &mut Vec<BlockEdit>, out: &mut ReplyFrames) {
        if edits.is_empty() {
            return;
        }
        let edits = std::mem::take(edits);
        let mut grouped: HashMap<(String, i32, i32), Vec<(i32, i32, i32, u32)>> = HashMap::new();
        let mut order: Vec<(String, i32, i32)> = Vec::new();
        for edit in edits {
            if !self.plugin_can_write(&edit.dimension, edit.x, edit.y, edit.z) {
                continue;
            }
            let key = (edit.dimension, edit.x.div_euclid(16), edit.z.div_euclid(16));
            if !grouped.contains_key(&key) {
                order.push(key.clone());
            }
            grouped.entry(key).or_default().push((
                edit.x.rem_euclid(16),
                edit.y,
                edit.z.rem_euclid(16),
                edit.state,
            ));
        }
        let mut by_dimension: HashMap<String, ReplyFrames> = HashMap::new();
        for (dimension, cx, cz) in order {
            let Some(local_edits) = grouped.remove(&(dimension.clone(), cx, cz)) else {
                continue;
            };
            if self.chunk_in(&dimension, cx, cz).is_err() {
                continue;
            }
            let Some(changed) = self.with_chunk_mut(&dimension, cx, cz, |chunk| {
                Some(chunk.set_blocks(&local_edits))
            }) else {
                continue;
            };
            if changed.iter().any(|c| *c) {
                self.persist_chunk_in(&dimension, cx, cz);
            }
            for (&did_change, &(lx, y, lz, state)) in changed.iter().zip(local_edits.iter()) {
                if did_change {
                    by_dimension.entry(dimension.clone()).or_default().push((
                        PACKET_BLOCK_UPDATE,
                        block_update_payload((cx * 16 + lx, y, cz * 16 + lz), state),
                    ));
                }
            }
        }
        for (dimension, frames) in by_dimension {
            self.deliver_frames_in_dimension(uuid, &dimension, &frames, out);
        }
    }

    pub(super) fn meta_key(namespace: &str, key: &str) -> String {
        format!("{}:{}", namespace.trim(), key.trim())
    }

    pub(super) fn find_entity_key(entities: &HashMap<String, EntityRecord>, id: &str) -> Option<String> {
        let id = id.trim();
        if entities.contains_key(id) {
            return Some(id.to_string());
        }
        let target = Uuid::parse_str(id).ok()?;
        let bytes = *target.as_bytes();
        entities
            .values()
            .find(|record| {
                record.uuid == bytes
                    || Uuid::from_bytes(record.uuid)
                        .to_string()
                        .eq_ignore_ascii_case(id)
            })
            .map(|record| record.key.clone())
    }

    pub(super) fn resolve_player_uuid(actor: &Uuid, uuid_str: &str) -> Uuid {
        if uuid_str.trim().is_empty() {
            *actor
        } else {
            Uuid::parse_str(uuid_str.trim()).unwrap_or(*actor)
        }
    }

    pub(super) fn apply_set_entity_meta(
        &self,
        entity_uuid: &str,
        namespace: &str,
        key: &str,
        value: Option<serde_json::Value>,
    ) {
        let key = Self::meta_key(namespace, key);
        if key == ":" {
            return;
        }
        let mut entities = self.entities.lock().unwrap_or_else(|e| e.into_inner());
        let Some(entity_key) = Self::find_entity_key(&entities, entity_uuid) else {
            return;
        };
        if let Some(record) = entities.get_mut(&entity_key) {
            match value {
                Some(value) => {
                    record.meta.insert(key, value);
                }
                None => {
                    record.meta.remove(&key);
                }
            }
        }
    }

    pub(super) fn apply_set_player_meta(
        &self,
        actor: &Uuid,
        player_uuid: &str,
        namespace: &str,
        key: &str,
        value: Option<serde_json::Value>,
    ) {
        let key = Self::meta_key(namespace, key);
        if key == ":" {
            return;
        }
        let target = Self::resolve_player_uuid(actor, player_uuid);
        if let Ok(mut players) = self.players.shard(&target).lock()
            && let Some(session) = players.get_mut(&target)
        {
            match value {
                Some(value) => {
                    session.meta.insert(key, value);
                }
                None => {
                    session.meta.remove(&key);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn apply_set_entity_attributes(
        &self,
        actor: &Uuid,
        entity_uuid: &str,
        max_health: Option<f32>,
        health: Option<f32>,
        attack_damage: Option<f32>,
        armor: Option<f32>,
        heal_to_max: bool,
        keep_health_ratio: bool,
        out: &mut ReplyFrames,
    ) {
        let mut entities = self.entities.lock().unwrap_or_else(|e| e.into_inner());
        let Some(entity_key) = Self::find_entity_key(&entities, entity_uuid) else {
            return;
        };
        let (dead, frame) = {
            let Some(record) = entities.get_mut(&entity_key) else {
                return;
            };
            let ratio = if record.max_health > 0.0 {
                record.health / record.max_health
            } else {
                1.0
            };
            if let Some(max) = max_health.filter(|v| v.is_finite() && *v > 0.0) {
                record.max_health = max;
                if keep_health_ratio {
                    record.health = (ratio * max).clamp(0.0, max);
                }
            }
            if let Some(attack) = attack_damage.filter(|v| v.is_finite() && *v >= 0.0) {
                record.attack_damage = attack;
            }
            if let Some(armor) = armor.filter(|v| v.is_finite() && *v >= 0.0) {
                record.armor = armor;
            }
            if heal_to_max {
                record.health = record.max_health;
            } else if let Some(health) = health.filter(|v| v.is_finite()) {
                record.health = health.clamp(0.0, record.max_health);
            } else {
                record.health = record.health.clamp(0.0, record.max_health);
            }
            (
                record.health <= 0.0,
                (
                    record.entity_id,
                    record.dimension.clone(),
                    entity_health_payload(record.entity_id, record.health),
                ),
            )
        };
        let (entity_id, dimension, payload) = frame;
        if dead {
            entities.remove(&entity_key);
            let frames = vec![(
                PACKET_REMOVE_ENTITIES,
                remove_entities_payload(&[entity_id]),
            )];
            self.deliver_frames_in_dimension(actor, &dimension, &frames, out);
        } else {
            let frames = vec![(PACKET_SET_ENTITY_DATA, payload)];
            self.deliver_frames_in_dimension(actor, &dimension, &frames, out);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn apply_set_player_attributes(
        &self,
        actor: &Uuid,
        player_uuid: &str,
        max_health: Option<f32>,
        attack_damage: Option<f32>,
        health: Option<f32>,
        keep_health_ratio: bool,
        out: &mut ReplyFrames,
    ) {
        let target = Self::resolve_player_uuid(actor, player_uuid);
        let (frames, death_event) = {
            let Ok(mut players) = self.players.shard(&target).lock() else {
                return;
            };
            let Some(session) = players.get_mut(&target) else {
                return;
            };
            let old_max = session.survival.max_health;
            let ratio = if old_max > 0.0 {
                session.survival.health / old_max
            } else {
                1.0
            };
            if let Some(max) = max_health.filter(|v| v.is_finite() && *v > 0.0) {
                session.survival.max_health = max;
                if keep_health_ratio {
                    session.survival.set_health(ratio * max);
                }
            }
            if let Some(attack) = attack_damage.filter(|v| v.is_finite() && *v >= 0.0) {
                session.attack_damage = attack;
            }
            if let Some(health) = health.filter(|v| v.is_finite()) {
                session.survival.set_health(health);
            }
            self.prepare_survival_sync(&target, session)
        };
        self.deliver_to_player(actor, &target, &frames, out);
        self.dispatch_death_event_for(actor, &target, death_event, out);
    }

    pub(super) fn apply_set_health(
        &self,
        actor: &Uuid,
        entity_uuid: &str,
        player_uuid: &str,
        health: f32,
        out: &mut ReplyFrames,
    ) {
        if !entity_uuid.trim().is_empty() {
            let mut entities = self.entities.lock().unwrap_or_else(|e| e.into_inner());
            let Some(entity_key) = Self::find_entity_key(&entities, entity_uuid) else {
                return;
            };
            let result = {
                let Some(record) = entities.get_mut(&entity_key) else {
                    return;
                };
                record.health = if health.is_finite() {
                    health.clamp(0.0, record.max_health)
                } else {
                    record.health
                };
                (
                    record.health <= 0.0,
                    record.entity_id,
                    record.dimension.clone(),
                    entity_health_payload(record.entity_id, record.health),
                )
            };
            let (dead, entity_id, dimension, payload) = result;
            if dead {
                entities.remove(&entity_key);
                let frames = vec![(
                    PACKET_REMOVE_ENTITIES,
                    remove_entities_payload(&[entity_id]),
                )];
                self.deliver_frames_in_dimension(actor, &dimension, &frames, out);
            } else {
                let frames = vec![(PACKET_SET_ENTITY_DATA, payload)];
                self.deliver_frames_in_dimension(actor, &dimension, &frames, out);
            }
            return;
        }
        let target = Self::resolve_player_uuid(actor, player_uuid);
        let (frames, death_event) = {
            let Ok(mut players) = self.players.shard(&target).lock() else {
                return;
            };
            let Some(session) = players.get_mut(&target) else {
                return;
            };
            session.survival.set_health(health);
            self.prepare_survival_sync(&target, session)
        };
        self.deliver_to_player(actor, &target, &frames, out);
        self.dispatch_death_event_for(actor, &target, death_event, out);
    }

    /// 将死亡事件派发给插件，并把结果帧定向投递给死亡玩家。
    pub(super) fn dispatch_death_event_for(
        &self,
        actor: &Uuid,
        target: &Uuid,
        event: Option<ExternalEvent>,
        out: &mut ReplyFrames,
    ) {
        let Some(event) = event else {
            return;
        };
        if !external_bridge::has_sink() {
            return;
        }
        let actions = external_bridge::dispatch(event);
        let mut action_frames = self.apply_external_actions(target, actions);
        if target == actor {
            out.append(&mut action_frames);
        } else {
            self.deliver_to_player(actor, target, &action_frames, out);
        }
    }

}
