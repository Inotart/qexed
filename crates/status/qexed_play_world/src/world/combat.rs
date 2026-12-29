//! 可见性、攻击/交互、聊天/重生/游戏模式（`PlayWorld` 分片实现，零行为变更）。

use super::*;

impl PlayWorld {
    /// 隐藏/显示其他玩家：隐藏时移除其 PlayerInfo，显示时重新 ADD_LOAD。
    pub(super) fn set_players_visible(&self, uuid: &Uuid, visible: bool) -> ReplyFrames {
        {
            let mut hidden = self
                .hidden_players
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if visible {
                hidden.remove(uuid);
            } else {
                hidden.insert(*uuid);
            }
        }
        let online: Vec<(Uuid, [u8; 16], String)> = {
            let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            players
                .iter()
                .filter(|(u, _)| **u != *uuid)
                .map(|(u, session)| {
                    let mut bytes = [0u8; 16];
                    bytes.copy_from_slice(u.as_bytes());
                    (*u, bytes, session.username.clone())
                })
                .collect()
        };
        if visible {
            online
                .into_iter()
                .map(|(_, bytes, name)| {
                    (
                        PACKET_PLAYER_INFO_UPDATE,
                        player_info_latency_payload(&bytes, &name, 0),
                    )
                })
                .collect()
        } else {
            let uuids: Vec<[u8; 16]> = online.into_iter().map(|(_, bytes, _)| bytes).collect();
            if uuids.is_empty() {
                Vec::new()
            } else {
                vec![(
                    PACKET_PLAYER_INFO_REMOVE,
                    player_info_remove_payload(&uuids),
                )]
            }
        }
    }

    /// `ServerboundAttackPacket`：entityId VarInt。
    /// 先派发完整 `PlayerAttack`（对齐 v4 战斗/插件事件链），再保留 r1 小游戏棋子的
    /// `NpcInteract(action="attack")` 行为，合并两路帧。
    pub(super) fn handle_attack_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(entity_id) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        let mut frames = Vec::new();
        // 玩家 vs 玩家：校验 /gamerule pvp、按武器计算伤害并同步目标血量/死亡。
        let target_uuid = {
            let ids = self.player_entity_ids.lock().unwrap_or_else(|e| e.into_inner());
            ids.iter()
                .find(|(id, entity)| **id != *uuid && **entity == entity_id)
                .map(|(id, _)| *id)
        };
        if let Some(target_uuid) = target_uuid {
            let (pvp, attack, attacker_dead) = {
                let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                let pvp = self.rules_snapshot().pvp;
                let attack = players
                    .get(uuid)
                    .map(|session| durability::attack_damage(&session.inventory.selected_stack(), self.registry))
                    .unwrap_or(1.0);
                (pvp, attack, players.get(uuid).is_some_and(|s| s.survival.dead))
            };
            if pvp && !attacker_dead {
                let (target_frames, death_event) = {
                    let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                    let Some(session) = players.get_mut(&target_uuid) else {
                        return Vec::new();
                    };
                    if !session.survival.dead {
                        session.survival.damage(attack);
                    }
                    self.prepare_survival_sync(&target_uuid, session)
                };
                self.deliver_to_player(uuid, &target_uuid, &target_frames, &mut frames);
                let mut others = target_frames.clone();
                others.retain(|(name, _)| {
                    *name != PACKET_SET_HEALTH && *name != PACKET_CONTAINER_SET_CONTENT
                });
                self.broadcast_except_in(uuid, None, &others);
                self.apply_death_event(&target_uuid, death_event, &mut frames);
            }
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(session) = players.get_mut(uuid)
                && durability::wear_selected_tool(self.registry, session)
            {
                frames.push((
                    PACKET_CONTAINER_SET_CONTENT,
                    container_set_content_payload(&session.inventory.slots),
                ));
            }
            return frames;
        }
        if external_bridge::has_sink() {
            let record = {
                let entities = self
                    .entities
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                entities
                    .values()
                    .find(|record| record.entity_id == entity_id)
                    .cloned()
            };
            if let Some(record) = record {
                let player = self.external_player(uuid);
                let (weapon_item, weapon_count) = {
                    let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                    players
                        .get(uuid)
                        .map(|session| {
                            let stack = session.inventory.selected_stack();
                            let name = self
                                .registry
                                .item(stack.item)
                                .map(|info| info.name.to_string())
                                .unwrap_or_else(|| "minecraft:air".to_string());
                            (name, stack.count)
                        })
                        .unwrap_or_else(|| ("minecraft:air".to_string(), 0))
                };
                if let Some(player) = player {
                    let actions = external_bridge::dispatch(ExternalEvent::PlayerAttack {
                        player,
                        target: record.entity_type,
                        target_entity_id: entity_id,
                        target_uuid: record.uuid,
                        target_player: None,
                        weapon_item,
                        weapon_count,
                        damage: 1.0,
                        knockback: 0.0,
                        fire_ticks: 0,
                    });
                    frames.extend(self.apply_external_actions(uuid, actions));
                }
            }
        }
        // 自然生成生物：计算武器伤害、同步血量或击杀并掉落战利品与经验。
        let dimension = self.dimension_of(uuid);
        let mob = dimension
            .as_deref()
            .and_then(|dim| self.natural_mobs.get(dim, entity_id));
        if let Some(mob) = mob {
            let attack = {
                let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                players
                    .get(uuid)
                    .map(|session| {
                        durability::attack_damage(&session.inventory.selected_stack(), self.registry)
                    })
                    .unwrap_or(1.0)
            };
            let mut out = ReplyFrames::new();
            if attack > 0.0 {
                let remaining = (mob.health - attack).max(0.0);
                if remaining <= 0.0 {
                    self.natural_mobs.remove(&mob.dimension, entity_id);
                    let remove = vec![(
                        PACKET_REMOVE_ENTITIES,
                        remove_entities_payload(&[entity_id]),
                    )];
                    self.broadcast_except_in(uuid, Some(&mob.dimension), &remove);
                    out.extend(remove);
                    if let Some((drop, xp)) = spawning::mob_drop(
                        self.registry,
                        mob.entity_type,
                        self.world_tick.load(Ordering::Relaxed),
                        self.seed,
                    ) {
                        {
                            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                            if let Some(session) = players.get_mut(uuid) {
                                session.inventory.add_item(drop.item, drop.count);
                                out.extend(Self::inventory_frames(&session.inventory));
                            }
                        }
                        self.spawn_xp_orb_for(uuid, &mob.dimension, mob.x, mob.y, mob.z, xp, &mut out);
                    }
                } else {
                    let mut updated = mob;
                    updated.health = remaining;
                    self.natural_mobs.insert(updated.clone());
                    let health = vec![(
                        PACKET_SET_ENTITY_DATA,
                        entity_health_payload(entity_id, remaining),
                    )];
                    self.broadcast_except_in(uuid, Some(&updated.dimension), &health);
                    out.extend(health);
                }
            }
            {
                let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(session) = players.get_mut(uuid)
                    && durability::wear_selected_tool(self.registry, session)
                {
                    out.push((
                        PACKET_CONTAINER_SET_CONTENT,
                        container_set_content_payload(&session.inventory.slots),
                    ));
                }
            }
            return out;
        }
        frames.extend(self.handle_npc_interact_for(uuid, entity_id, "attack"));
        {
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(session) = players.get_mut(uuid)
                && entity_id > 0
                && durability::wear_selected_tool(self.registry, session)
            {
                frames.push((
                    PACKET_CONTAINER_SET_CONTENT,
                    container_set_content_payload(&session.inventory.slots),
                ));
            }
        }
        frames
    }

    /// `ServerboundInteractPacket`：entityId VarInt + hand VarInt + 其余忽略。
    pub(super) fn handle_interact_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(entity_id) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(hand_id) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        let hand = if hand_id == 1 { "off_hand" } else { "main_hand" };
        self.handle_npc_interact_for(uuid, entity_id, hand)
    }

    /// 反查受管实体并按配置事件派发 `NpcInteract`。
    pub(super) fn handle_npc_interact_for(&self, uuid: &Uuid, entity_id: i32, hand: &str) -> ReplyFrames {
        if !external_bridge::has_sink() {
            return Vec::new();
        }
        let Some(player) = self.external_player(uuid) else {
            return Vec::new();
        };
        let record = {
            let entities = self
                .entities
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            entities
                .values()
                .find(|record| record.entity_id == entity_id)
                .cloned()
        };
        let Some(record) = record else {
            return Vec::new();
        };
        let configured_event = match hand {
            "main_hand" => record.main_hand_event.clone(),
            "off_hand" => record.off_hand_event.clone(),
            _ => record.attack_event.clone(),
        };
        if configured_event.trim().is_empty() {
            return Vec::new();
        }
        let actions = external_bridge::dispatch(ExternalEvent::NpcInteract {
            player,
            key: record.key,
            entity_id,
            dimension: record.dimension,
            x: record.x,
            y: record.y,
            z: record.z,
            yaw: record.yaw,
            pitch: record.pitch,
            action: configured_event.clone(),
            hand: hand.to_string(),
            configured_event,
        });
        self.apply_external_actions(uuid, actions)
    }

    /// `ServerboundSetCreativeModeSlotPacket`：slot i16 BE + ItemStack（count VarInt...）。
    pub(super) fn handle_set_creative_mode_slot_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(slot) = read_i16_be(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(count) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        let mut stack = ItemStack::empty();
        if count > 0 {
            let Some(item) = read_varint(payload, &mut idx) else {
                return Vec::new();
            };
            let Some(_added) = read_varint(payload, &mut idx) else {
                return Vec::new();
            };
            let Some(_removed) = read_varint(payload, &mut idx) else {
                return Vec::new();
            };
            if item >= 0 && self.registry.item(item as u32).is_some() {
                stack = ItemStack::new(item as u32, count.min(crate::player::MAX_STACK));
            }
        }
        if slot < 0 {
            return Vec::new();
        }
        let Some(index) = menu_slot_to_inventory(slot) else {
            return Vec::new();
        };
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        if !session.game_mode.is_creative() {
            return Vec::new();
        }
        session.inventory.set(index, stack);
        let current = session.inventory.get(index);
        vec![(
            PACKET_CONTAINER_SET_SLOT,
            container_set_slot_payload(slot, &current),
        )]
    }

    /// `ServerboundChatPacket`：message 字符串（其后签名/时间戳忽略）。
    pub(super) fn handle_chat_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(message) = read_string(payload, &mut idx) else {
            return Vec::new();
        };
        let text = message.trim();
        if text.is_empty() || text.chars().count() > 256 {
            return Vec::new();
        }
        let username = {
            let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            players
                .get(uuid)
                .map(|session| session.username.clone())
                .unwrap_or_default()
        };
        let display = if username.is_empty() {
            "Player"
        } else {
            username.as_str()
        };
        let actions = if external_bridge::has_sink() {
            self.external_player(uuid)
                .map(|player| {
                    external_bridge::dispatch(ExternalEvent::Chat {
                        player,
                        message: text.to_string(),
                    })
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        if !actions.is_empty() {
            return self.apply_external_actions(uuid, actions);
        }
        let line = format!("<{display}> {text}");
        let frame = (PACKET_SYSTEM_CHAT, system_chat_payload(&line, false));
        self.broadcast_except(uuid, std::slice::from_ref(&frame));
        vec![frame]
    }

    /// `ServerboundClientCommandPacket`：action VarInt；0 = PERFORM_RESPAWN。
    pub(super) fn handle_client_command_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(action) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        if action == 0 {
            self.respawn_for(uuid)
        } else {
            Vec::new()
        }
    }

    pub(super) fn respawn_for(&self, uuid: &Uuid) -> ReplyFrames {
        let dimension = match self.dimension_of(uuid) {
            Some(dimension) => dimension,
            None => return Vec::new(),
        };
        let spawn_y = self.spawn_y_in(&dimension, 8, 8);
        let (mode, username, respawn_dimension) = {
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            let Some(session) = players.get_mut(uuid) else {
                return Vec::new();
            };
            if !session.survival.dead {
                return Vec::new();
            }
            session.survival.reset();
            session.pending_dig = None;
            let (respawn_dimension, position) = match session.spawn_point.clone() {
                Some((dim, x, y, z)) => (
                    dim,
                    (x as f64 + 0.5, y as f64 + 1.0, z as f64 + 0.5),
                ),
                None => (dimension, (8.5, spawn_y as f64, 8.5)),
            };
            session.dimension = respawn_dimension.clone();
            session.position = position;
            session.yaw = 0.0;
            session.pitch = 0.0;
            session.death_notified = false;
            session.last_health_sent = session.survival.snapshot();
            (session.game_mode, session.username.clone(), respawn_dimension)
        };
        let mut frames = vec![(
            PACKET_RESPAWN,
            respawn_payload_in(&respawn_dimension, mode.as_u8(), 3),
        )];
        frames.extend(self.spawn_frames_with(uuid, &username, false, false));
        frames
    }

    /// `ServerboundChangeGameModePacket`：GameType VarInt。
    pub(super) fn handle_change_game_mode_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(raw) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(mode) = GameMode::from_id(raw) else {
            return Vec::new();
        };
        self.set_game_mode_for(uuid, mode)
    }

    pub(super) fn set_game_mode_for(&self, uuid: &Uuid, mode: GameMode) -> ReplyFrames {
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        session.game_mode = mode;
        session.pending_dig = None;
        session.survival.fall_start_y = None;
        vec![
            (
                PACKET_PLAYER_ABILITIES,
                player_abilities_payload_for(mode.as_u8()),
            ),
            (PACKET_GAME_EVENT, game_event_payload(3, mode.as_u8() as f32)),
        ]
    }

}
