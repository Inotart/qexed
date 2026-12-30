//! 实体/玩家元数据、属性与生命值（`PlayWorld` 分片实现，零行为变更）。

use super::*;

impl PlayWorld {
    pub(super) fn apply_single_external_action(
        &self,
        uuid: &Uuid,
        action: ExternalAction,
        out: &mut ReplyFrames,
    ) {
        match action {
            ExternalAction::SystemMessage(text) => Self::system_msg(out, &text),
            ExternalAction::Teleport {
                dimension,
                x,
                y,
                z,
                yaw,
                pitch,
            } => {
                let normalized = if dimension.trim().is_empty() {
                    None
                } else {
                    dimension::normalize(&dimension)
                };
                let cross_dimension = normalized
                    .as_deref()
                    .is_some_and(|target| self.dimension_of(uuid).as_deref() != Some(target));
                if cross_dimension {
                    // 跨维度传送直接在目标坐标切维度并生成初始区块，
                    // 避免先发默认出生点区块再二次切中心导致客户端 30s 加载超时。
                    if let Some(target) = normalized.as_deref() {
                        out.extend(self.switch_dimension_at_for(
                            uuid, target, x, y, z, yaw, pitch,
                        ));
                    }
                } else {
                    if (yaw.is_some() || pitch.is_some())
                        && let Ok(mut players) = self.players.shard(uuid).lock()
                            && let Some(session) = players.get_mut(uuid) {
                                if let Some(yaw) = yaw {
                                    session.yaw = yaw;
                                }
                                if let Some(pitch) = pitch {
                                    session.pitch = pitch;
                                }
                            }
                    out.extend(self.teleport_for(uuid, x, y, z));
                }
            }
            ExternalAction::RegisterEditRegion {
                id,
                dimension,
                min_x,
                max_x,
                min_y,
                max_y,
                min_z,
                max_z,
                allow_player_break,
                allow_player_place,
                allow_plugin_write,
                runtime_only,
            } => self.register_edit_region(EditRegion {
                id,
                dimension,
                min_x,
                max_x,
                min_y,
                max_y,
                min_z,
                max_z,
                allow_player_break,
                allow_player_place,
                allow_plugin_write,
                runtime_only,
            }),
            // 应用物品扩展数据（name/lore/enchantments/custom_model_data/damage）并同步背包。
            ExternalAction::GiveItem {
                item,
                count,
                name,
                lore,
                enchantments,
                custom_model_data,
                damage,
            } => {
                    let item_name = commands::normalize_item_name(&item);
                    if let Some(id) = self.registry.item_id(&item_name) {
                        let mut stack = ItemStack::new(id, count.max(1));
                        stack.name = name;
                        stack.lore = lore;
                        stack.enchantments = enchantments;
                        stack.custom_model_data = custom_model_data;
                        stack.damage = damage;
                        if let Ok(mut players) = self.players.shard(uuid).lock()
                            && let Some(session) = players.get_mut(uuid) {
                                session.inventory.add_stack(stack);
                                out.extend(Self::inventory_frames(&session.inventory));
                            }
                    }
            }
            ExternalAction::ResetInventory => {
                if let Ok(mut players) = self.players.shard(uuid).lock()
                    && let Some(session) = players.get_mut(uuid) {
                        session.inventory.clear();
                        out.extend(Self::inventory_frames(&session.inventory));
                    }
            }
            ExternalAction::Velocity { x, y, z, additive } => {
                let base = self
                    .external_player(uuid)
                    .map(|p| (p.x, p.y, p.z))
                    .unwrap_or((8.5, 64.0, 8.5));
                let (nx, ny, nz) = if additive {
                    (base.0 + x, base.1 + y, base.2 + z)
                } else {
                    (x, y, z)
                };
                out.extend(self.teleport_for(uuid, nx, ny, nz));
            }
            ExternalAction::DamagePlayer(amount) => {
                let mut death_event = None;
                if let Ok(mut players) = self.players.shard(uuid).lock()
                    && let Some(session) = players.get_mut(uuid)
                        && session.survival.damage(amount) {
                            Self::system_msg(out, &format!("{} died", session.username));
                            let (sync, death) = self.prepare_survival_sync(uuid, session);
                            out.extend(sync);
                            death_event = death;
                        }
                self.apply_death_event(uuid, death_event, out);
            }
            ExternalAction::SetTitle(text) => Self::title_frames(
                out,
                &text,
                "",
                10,
                70,
                20,
                false,
            ),
            ExternalAction::SetTitleFull {
                title,
                subtitle,
                fade_in,
                stay,
                fade_out,
                clear,
            } => Self::title_frames(
                out,
                &title,
                &subtitle,
                fade_in,
                stay,
                fade_out,
                clear,
            ),
            ExternalAction::SetActionBar { text } => {
                out.push((
                    PACKET_SET_ACTION_BAR_TEXT,
                    set_action_bar_text_payload(&text),
                ));
            }
            ExternalAction::OpenMenu(menu) => {
                self.open_menu_for(uuid, &menu, out);
            }
            ExternalAction::BossBar {
                id,
                title,
                progress,
                color,
                overlay,
            } => {
                let uuid_bytes = stable_uuid_bytes(&id);
                out.push((
                    PACKET_BOSS_EVENT,
                    boss_event_add_payload(&uuid_bytes, &title, progress, &color, &overlay),
                ));
            }
            ExternalAction::RemoveBossBar { id } => {
                let uuid_bytes = stable_uuid_bytes(&id);
                out.push((
                    PACKET_BOSS_EVENT,
                    boss_event_remove_payload(&uuid_bytes),
                ));
            }
            ExternalAction::SetPlayersVisible { visible } => {
                out.extend(self.set_players_visible(uuid, visible));
            }
            ExternalAction::Transfer { host, port, message } => {
                if !message.trim().is_empty() {
                    Self::system_msg(out, message.trim());
                }
                if !host.trim().is_empty() {
                    out.push((PACKET_TRANSFER, transfer_payload(host.trim(), port)));
                }
            }
            ExternalAction::ProxyConnect { server, message } => {
                if !message.trim().is_empty() {
                    Self::system_msg(out, message.trim());
                }
                let target = server.trim();
                if commands::validate_server_name(target).is_ok() {
                    out.push((
                        PACKET_CUSTOM_PAYLOAD,
                        custom_payload_payload(
                            BUNGEECORD_CHANNEL_MODERN,
                            &bungeecord_connect_payload(target),
                        ),
                    ));
                }
            }
            ExternalAction::SendPluginMessage {
                channel,
                data,
                viewer,
            } => self.deliver_plugin_message(
                uuid,
                &channel,
                &data,
                viewer.as_deref(),
                out,
            ),
            ExternalAction::SetEntityMeta {
                entity_uuid,
                namespace,
                key,
                value,
            } => self.apply_set_entity_meta(
                &entity_uuid,
                &namespace,
                &key,
                value.and_then(|v| serde_json::to_value(v).ok()),
            ),
            ExternalAction::SetPlayerMeta {
                player_uuid,
                namespace,
                key,
                value,
            } => self.apply_set_player_meta(
                uuid,
                &player_uuid,
                &namespace,
                &key,
                value.and_then(|v| serde_json::to_value(v).ok()),
            ),
            ExternalAction::SetEntityAttributes {
                entity_uuid,
                max_health,
                health,
                attack_damage,
                armor,
                heal_to_max,
                keep_health_ratio,
            } => self.apply_set_entity_attributes(
                uuid,
                &entity_uuid,
                max_health,
                health,
                attack_damage,
                armor,
                heal_to_max,
                keep_health_ratio,
                out,
            ),
            ExternalAction::SetPlayerAttributes {
                player_uuid,
                max_health,
                attack_damage,
                health,
                keep_health_ratio,
            } => self.apply_set_player_attributes(
                uuid,
                &player_uuid,
                max_health,
                attack_damage,
                health,
                keep_health_ratio,
                out,
            ),
            ExternalAction::SetHealth {
                entity_uuid,
                player_uuid,
                health,
            } => self.apply_set_health(uuid, &entity_uuid, &player_uuid, health, out),
            ExternalAction::EntityUpsert {
                key,
                dimension,
                entity_type,
                x,
                y,
                z,
                yaw,
                pitch,
                display_name,
                main_hand_event,
                off_hand_event,
                attack_event,
            } => {
                let Some(dimension) = dimension::normalize(&dimension) else {
                    return;
                };
                let record = EntityRecord {
                    entity_id: entity_id_for_key(&key),
                    uuid: stable_uuid_bytes(&key),
                    key,
                    dimension,
                    entity_type,
                    x,
                    y,
                    z,
                    yaw,
                    pitch,
                    display_name,
                    main_hand_event,
                    off_hand_event,
                    attack_event,
                    health: 20.0,
                    max_health: 20.0,
                    attack_damage: 1.0,
                    armor: 0.0,
                    meta: BTreeMap::new(),
                };
                self.apply_entity_upsert(uuid, record, out);
            }
            ExternalAction::EntityMove {
                key,
                dimension,
                x,
                y,
                z,
                yaw,
                pitch,
            } => {
                let Some(dimension) = dimension::normalize(&dimension) else {
                    return;
                };
                let updated = {
                    let mut entities = self
                        .entities
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    let Some(record) = entities.get_mut(&key) else {
                        return;
                    };
                    let previous = record.clone();
                    record.dimension = dimension;
                    record.x = x;
                    record.y = y;
                    record.z = z;
                    record.yaw = yaw;
                    record.pitch = pitch;
                    Some((previous, record.clone()))
                };
                if let Some((previous, record)) = updated {
                    if previous.dimension != record.dimension {
                        let remove = vec![(
                            PACKET_REMOVE_ENTITIES,
                            remove_entities_payload(&[record.entity_id]),
                        )];
                        self.deliver_frames_in_dimension(uuid, &previous.dimension, &remove, out);
                        let add = self.entity_add_frames(&record);
                        self.deliver_frames_in_dimension(uuid, &record.dimension, &add, out);
                    } else {
                        let frames = vec![(
                            PACKET_TELEPORT_ENTITY,
                            teleport_entity_payload(
                                record.entity_id,
                                x,
                                y,
                                z,
                                yaw,
                                pitch,
                                true,
                            ),
                        )];
                        self.deliver_frames_in_dimension(uuid, &record.dimension, &frames, out);
                    }
                }
            }
            ExternalAction::EntityRemove { key } => {
                let removed = {
                    let mut entities = self
                        .entities
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    entities.remove(&key)
                };
                if let Some(record) = removed {
                    let frames = vec![(
                        PACKET_REMOVE_ENTITIES,
                        remove_entities_payload(&[record.entity_id]),
                    )];
                    self.deliver_frames_in_dimension(uuid, &record.dimension, &frames, out);
                }
            }
            ExternalAction::EntityAttackResult {
                entity_id,
                cancel,
                damage,
                knockback: _,
                fire_ticks: _,
            } => {
                // r1 受管实体暂无速度/燃烧状态同步，knockback 与 fire_ticks 暂不落地。
                // 不提前 return：cancel 或实体不存在都只跳过本次扣血，保证同一批后续动作继续处理。
                if !cancel {
                    let amount = damage.unwrap_or(1.0).max(0.0);
                    let damaged = {
                        let mut entities = self
                            .entities
                            .lock()
                            .unwrap_or_else(|e| e.into_inner());
                        entities
                            .values_mut()
                            .find(|record| record.entity_id == entity_id)
                            .map(|record| {
                                record.health = (record.health - amount).max(0.0);
                                (record.key.clone(), record.dimension.clone(), record.health)
                            })
                    };
                    if let Some((key, dimension, health)) = damaged {
                        if health <= 0.0 {
                            let removed = {
                                let mut entities = self
                                    .entities
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner());
                                entities.remove(&key)
                            };
                            if removed.is_some() {
                                let frames = vec![(
                                    PACKET_REMOVE_ENTITIES,
                                    remove_entities_payload(&[entity_id]),
                                )];
                                self.deliver_frames_in_dimension(uuid, &dimension, &frames, out);
                            }
                        } else if amount > 0.0 {
                            let frames = vec![(
                                PACKET_SET_ENTITY_DATA,
                                entity_health_payload(entity_id, health),
                            )];
                            self.deliver_frames_in_dimension(uuid, &dimension, &frames, out);
                        }
                    }
                }
            }
            ExternalAction::SetBlock { .. }
            | ExternalAction::BreakBlock { .. }
            | ExternalAction::MiningSpeedResult { .. }
            | ExternalAction::BlockDropsResult { .. } => {}
        }
    }

    pub(super) fn entity_add_frames(&self, record: &EntityRecord) -> ReplyFrames {
        let type_id = self
            .registry
            .entity_type_id(&record.entity_type)
            .unwrap_or(145);
        vec![
            (
                PACKET_ADD_ENTITY,
                add_entity_payload(
                    record.entity_id,
                    &record.uuid,
                    type_id,
                    record.x,
                    record.y,
                    record.z,
                    record.yaw,
                    record.pitch,
                    record.yaw,
                ),
            ),
            (
                PACKET_SET_ENTITY_DATA,
                entity_custom_name_payload(record.entity_id, &record.display_name),
            ),
        ]
    }

    pub(super) fn apply_entity_upsert(&self, uuid: &Uuid, record: EntityRecord, out: &mut ReplyFrames) {
        let previous = {
            let mut entities = self
                .entities
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            entities.insert(record.key.clone(), record.clone())
        };
        let Some(previous) = previous else {
            let add = self.entity_add_frames(&record);
            self.deliver_frames_in_dimension(uuid, &record.dimension, &add, out);
            return;
        };
        let respawn = previous.dimension != record.dimension
            || previous.entity_type != record.entity_type;
        if respawn {
            let remove = vec![(
                PACKET_REMOVE_ENTITIES,
                remove_entities_payload(&[previous.entity_id]),
            )];
            self.deliver_frames_in_dimension(uuid, &previous.dimension, &remove, out);
            let add = self.entity_add_frames(&record);
            self.deliver_frames_in_dimension(uuid, &record.dimension, &add, out);
            return;
        }
        let mut frames = ReplyFrames::new();
        if previous.x != record.x
            || previous.y != record.y
            || previous.z != record.z
            || previous.yaw != record.yaw
            || previous.pitch != record.pitch
        {
            frames.push((
                PACKET_TELEPORT_ENTITY,
                teleport_entity_payload(
                    record.entity_id,
                    record.x,
                    record.y,
                    record.z,
                    record.yaw,
                    record.pitch,
                    true,
                ),
            ));
        }
        if previous.display_name != record.display_name {
            frames.push((
                PACKET_SET_ENTITY_DATA,
                entity_custom_name_payload(record.entity_id, &record.display_name),
            ));
        }
        self.deliver_frames_in_dimension(uuid, &record.dimension, &frames, out);
    }

}
