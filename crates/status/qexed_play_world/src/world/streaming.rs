//! 出生帧、区块帧、实体帧与维度查询（`PlayWorld` 分片实现，零行为变更）。

use super::*;
use paintings::HangingEntityStore;

impl PlayWorld {
    /// 将 v4 WASM 插件的世界编辑广播给当前维度在线玩家（不回环给插件）。
    pub fn broadcast_external_block_update(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        state_id: u32,
    ) {
        let Some(dimension) = crate::dimension::normalize(dimension) else {
            return;
        };
        let frame = (
            PACKET_BLOCK_UPDATE,
            crate::codec::block_update_payload((x, y, z), state_id),
        );
        self.broadcast_except_in(&Uuid::nil(), Some(&dimension), &[frame]);
    }

    /// 主世界出生点地面高度。
    pub fn spawn_y(&self, x: i32, z: i32) -> i32 {
        self.spawn_y_in(OVERWORLD, x, z)
    }

    /// 指定维度出生点地面高度（384 层自顶向下扫描，逐坐标与方块状态一致）。
    pub fn spawn_y_in(&self, dimension: &str, x: i32, z: i32) -> i32 {
        let Some(normalized) = dimension::normalize(dimension) else {
            return MIN_Y + 1;
        };
        let mut surface = MIN_Y + 1;
        for y in (MIN_Y..MIN_Y + 384).rev() {
            if self
                .get_block_in(&normalized, x, y, z)
                .is_some_and(|state| state != AIR_STATE_ID as u32)
            {
                surface = y + 1;
                break;
            }
        }
        surface
    }

    /// 按切比雪夫距离由近及远枚举以 `(cx, cz)` 为中心的方形视距区块。
    pub(super) fn surrounding(cx: i32, cz: i32, radius: i32) -> Vec<(i32, i32)> {
        let mut coords = Vec::new();
        for r in 0..=radius {
            for dz in -r..=r {
                for dx in -r..=r {
                    if dx.abs().max(dz.abs()) == r {
                        coords.push((cx + dx, cz + dz));
                    }
                }
            }
        }
        coords
    }

    /// 为已缓存区块构造 `level_chunk_with_light` 帧；未缓存坐标返回空。
    /// 多区块时按区域并行编码，仍按输入坐标顺序输出，保证客户端顺序确定。
    pub(super) fn cached_chunk_frames(
        &self,
        dimension: &str,
        coords: &[(i32, i32)],
    ) -> (ReplyFrames, Vec<(i32, i32)>) {
        let entries: Vec<(i32, i32, Arc<ChunkData>)> = coords
            .iter()
            .filter_map(|&coord| {
                let chunk = self
                    .chunk_for_client(dimension, coord.0, coord.1)
                    .or_else(|| self.chunk_arc(dimension, coord.0, coord.1))?;
                Some((coord.0, coord.1, chunk))
            })
            .collect();
        if entries.len() <= 1 {
            let mut frames = ReplyFrames::new();
            let mut loaded = Vec::new();
            for (cx, cz, chunk) in entries {
                frames.push((
                    PACKET_LEVEL_CHUNK_WITH_LIGHT,
                    chunk.level_chunk_with_light_payload(),
                ));
                loaded.push((cx, cz));
                frames.extend(chunk.block_entities.iter().map(block_entity_data_frame));
            }
            return (frames, loaded);
        }
        let tasks = entries
            .into_iter()
            .map(|(cx, cz, chunk)| {
                (
                    region::RegionCoord::of(dimension, cx, cz),
                    move || (cx, cz, chunk.level_chunk_with_light_payload()),
                )
            })
            .collect();
        let mut encoded = self.region_scheduler.run_regions(tasks);
        encoded.sort_by_key(|(_, (cx, cz, _))| (*cx, *cz));
        let mut frames = ReplyFrames::new();
        let mut loaded = Vec::new();
        for (_, (cx, cz, payload)) in encoded {
            frames.push((PACKET_LEVEL_CHUNK_WITH_LIGHT, payload));
            loaded.push((cx, cz));
            if let Some(chunk) = self.chunk_arc(dimension, cx, cz) {
                frames.extend(chunk.block_entities.iter().map(block_entity_data_frame));
            }
        }
        (frames, loaded)
    }

    pub(super) fn join_tail_frames(&self, snap: &SpawnSnapshot, spawn_y: i32) -> ReplyFrames {
        let time = self.world_time.load(Ordering::Relaxed);
        let border_frame = self.world_border_snapshot().initialize_frame();
        let commands_payload = commands::command_tree_payload();
        let mut frames = vec![
            (
                PACKET_PLAYER_POSITION,
                player_position_payload(
                    snap.position.0,
                    snap.position.1,
                    snap.position.2,
                    snap.yaw,
                    snap.pitch,
                ),
            ),
            (
                PACKET_SET_DEFAULT_SPAWN_POSITION,
                set_default_spawn_position_payload(8, spawn_y, 8),
            ),
            (
                PACKET_PLAYER_ABILITIES,
                player_abilities_payload_for(snap.mode.as_u8()),
            ),
            (
                PACKET_SET_HEALTH,
                set_health_payload_values(snap.health.0, snap.health.1, snap.health.2),
            ),
            (
                PACKET_SET_EXPERIENCE,
                set_experience_payload(snap.xp.0, snap.xp.1, snap.xp.2),
            ),
            (
                PACKET_SET_TIME,
                set_time_payload(time, Some((0, time, 0.0, 1.0))),
            ),
            (PACKET_GAME_EVENT, game_event_payload(13, 0.0)),
            (
                PACKET_CONTAINER_SET_CONTENT,
                container_set_content_payload(&snap.inventory),
            ),
            (PACKET_COMMANDS, commands_payload),
            border_frame,
            (PACKET_SET_HELD_SLOT, set_held_slot_payload(snap.selected)),
        ];
        frames.extend(self.weather_frames_for());
        frames
    }

    /// 生成进入 Play 的初始世界帧（视距、出生区块、出生点、背包、游戏模式）。
    pub fn spawn_frames(&self) -> ReplyFrames {
        self.spawn_frames_for(&Uuid::nil(), "")
    }

    /// 为指定玩家生成入服帧；若启用存档则从 `<save>/playerdata` 恢复状态
    /// （含维度）。存档维度非主世界时先附加 `respawn` 帧切换客户端维度。
    pub fn spawn_frames_for(&self, uuid: &Uuid, username: &str) -> ReplyFrames {
        self.spawn_frames_with(uuid, username, true, true)
    }

    /// 携带正版 GameProfile 属性（皮肤 textures 等）的入服帧。
    pub fn spawn_frames_with_properties_for(
        &self,
        uuid: &Uuid,
        username: &str,
        properties: &[qexed_packet::net_types::ProfileProperty],
    ) -> ReplyFrames {
        {
            let mut players = self.players.lock_shard(uuid);
            if let Some(session) = players.get_mut(uuid) {
                session.profile_properties = properties.to_vec();
            }
        }
        let frames = self.spawn_frames_with(uuid, username, true, true);
        // 新插入的 session 在 spawn_frames_with 内创建，此处再补一次属性。
        {
            let mut players = self.players.lock_shard(uuid);
            if let Some(session) = players.get_mut(uuid) {
                session.profile_properties = properties.to_vec();
            }
        }
        frames
    }

    pub(super) fn spawn_frames_with(
        &self,
        uuid: &Uuid,
        username: &str,
        emit_dimension_respawn: bool,
        emit_join: bool,
    ) -> ReplyFrames {
        self.spawn_frames_with_spawn_y(uuid, username, emit_dimension_respawn, emit_join, None)
    }

    /// 与 [`Self::spawn_frames_with`] 帧内容与顺序完全一致；
    /// `spawn_y_override` 由切维调用方复用已算出的出生高度，消除第二次 384 层扫描。
    pub(super) fn spawn_frames_with_spawn_y(
        &self,
        uuid: &Uuid,
        username: &str,
        emit_dimension_respawn: bool,
        emit_join: bool,
        spawn_y_override: Option<i32>,
    ) -> ReplyFrames {
        let mut frames = ReplyFrames::new();
        frames.push((
            PACKET_SET_CHUNK_CACHE_RADIUS,
            set_chunk_cache_radius_payload(self.view_radius),
        ));
        let (fresh_unpositioned, dimension) = {
            let mut players = self.players.lock_shard(uuid);
            if let Some(session) = players.get_mut(uuid) {
                if !username.is_empty() {
                    session.username = username.to_string();
                }
                (false, session.dimension.clone())
            } else {
                let mut session = PlayerSession::new(username, self.registry);
                let loaded = match self.effective_save_dir() {
                    Some(save) => load_player_data(&save, uuid, self.registry, &mut session),
                    None => false,
                };
                session.username = username.to_string();
                let dimension = session.dimension.clone();
                players.insert(*uuid, session);
                self.online_players.fetch_add(1, Ordering::Relaxed);
                let mut slots = self
                    .player_tick_slots
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                claim_player_slot(&mut slots, uuid);
                (!loaded, dimension)
            }
        };
        let spawn_y = spawn_y_override
            .unwrap_or_else(|| self.spawn_y_in(&dimension, 8, 8));
        let snap = {
            let mut players = self.players.lock_shard(uuid);
            let session = players.get_mut(uuid).expect("session inserted");
            if fresh_unpositioned {
                session.position = (8.5, spawn_y as f64, 8.5);
                if self.test_world_editor.load(std::sync::atomic::Ordering::Relaxed)
                    && let Some(stick) = self.registry.item_id("minecraft:debug_stick")
                {
                    session.game_mode = crate::player::GameMode::Creative;
                    let slot = session.inventory.selected_index();
                    session.inventory.set(slot, crate::player::ItemStack::new(stick, 1));
                }
            }
            let cx = i32::try_from((session.position.0.floor() as i64).div_euclid(16))
                .unwrap_or(0);
            let cz = i32::try_from((session.position.2.floor() as i64).div_euclid(16))
                .unwrap_or(0);
            session.center = (cx, cz);
            session.sent.clear();
            session.pending_dig = None;
            session.spawned = true;
            session.death_notified = false;
            session.survival.fall_start_y = None;
            session.last_health_sent = session.survival.snapshot();
            session.last_xp_sent = (session.xp_progress, session.xp_level, session.xp_total);
            SpawnSnapshot {
                dimension: session.dimension.clone(),
                cx,
                cz,
                position: session.position,
                yaw: session.yaw,
                pitch: session.pitch,
                selected: session.inventory.selected,
                mode: session.game_mode,
                health: session.survival.snapshot(),
                xp: (session.xp_progress, session.xp_level, session.xp_total),
                inventory: session.inventory.slots.clone(),
            }
        };
        if emit_dimension_respawn && snap.dimension != OVERWORLD {
            frames.push((
                PACKET_RESPAWN,
                respawn_payload_in(&snap.dimension, snap.mode.as_u8(), 0),
            ));
        }
        frames.push((
            PACKET_SET_CHUNK_CACHE_CENTER,
            set_chunk_cache_center_payload(snap.cx, snap.cz),
        ));
        if let Err(err) = self.chunk_in(&snap.dimension, snap.cx, snap.cz) {
            log::warn!(
                "[qexed_play_world] generate spawn chunk {} ({}, {}) failed: {err}",
                snap.dimension,
                snap.cx,
                snap.cz
            );
        }
        let (chunk_frames, loaded) =
            self.cached_chunk_frames(&snap.dimension, &[(snap.cx, snap.cz)]);
        frames.push((PACKET_CHUNK_BATCH_START, chunk_batch_start_payload()));
        frames.extend(chunk_frames);
        frames.push((
            PACKET_CHUNK_BATCH_FINISHED,
            chunk_batch_finished_payload(loaded.len() as i32),
        ));
        {
            let mut players = self.players.lock_shard(uuid);
            if let Some(session) = players.get_mut(uuid) {
                session.sent.clear();
                session.sent.extend(loaded);
            }
        }
        let pending: Vec<(i32, i32)> = Self::surrounding(snap.cx, snap.cz, self.view_radius)
            .into_iter()
            .filter(|c| !(c.0 == snap.cx && c.1 == snap.cz))
            .collect();
        self.enqueue_for(uuid, &snap.dimension, &pending);
        frames.extend(self.join_tail_frames(&snap, spawn_y));
        // 客户端 respawn 会清空实体表，因此入服/切维度/重生仅补发新位置 64 格追踪范围内已有实体。
        frames.extend(self.entity_spawn_frames_in(&snap.dimension, snap.cx, snap.cz));
        if emit_join {
            // 兴趣管理：仅交换同维度 64 格追踪范围内的玩家实体（多玩家时避免 O(N²) 全网广播）。
            let (other_ids, targets) = {
                let shards = self.players.lock_all();
                match shards.iter().find_map(|map| map.get(uuid)) {
                    None => (Vec::new(), Vec::new()),
                    Some(self_session) => {
                        let dim = self_session.dimension.clone();
                        let (cx, cz) = self_session.center;
                        let hidden = self
                            .hidden_players
                            .lock()
                            .unwrap_or_else(|e| e.into_inner());
                        let in_range = |session: &PlayerSession| {
                            session.dimension == dim
                                && (session.center.0 - cx).abs() <= PLAYER_TRACKING_CHUNKS
                                && (session.center.1 - cz).abs() <= PLAYER_TRACKING_CHUNKS
                        };
                        let mut others = Vec::new();
                        let mut targets = Vec::new();
                        for (id, session) in shards.iter().flat_map(|map| map.iter()) {
                            if id != uuid && in_range(session) {
                                targets.push(*id);
                                if !hidden.contains(id) {
                                    others.push(*id);
                                }
                            }
                        }
                        (others, targets)
                    }
                }
            };
            for other in other_ids {
                frames.extend(self.player_spawn_entity_frames(&other));
            }
            let self_frames = self.player_spawn_entity_frames(uuid);
            if !self_frames.is_empty() {
                // 入服互见大扇出：在入队处按目标分摊物化，避免 ~500K 帧集中压在 tick 0 深拷贝；
                // 小扇出继续走单 Arc<Bytes> 共享批次，保持低入队开销。
                if targets.len() > 16 {
                    self.broadcasts
                        .broadcast_to_targets_materialized(&targets, &self_frames);
                } else {
                    self.broadcasts
                        .broadcast_to_targets(&targets, self_frames);
                }
            }
        }
        if emit_join
            && external_bridge::has_sink()
            && let Some(player) = self.external_player(uuid) {
                let actions = external_bridge::dispatch(ExternalEvent::PlayerJoin { player });
                frames.extend(self.apply_external_actions(uuid, actions));
            }
        frames
    }

    /// 受管实体 `add_entity` + `set_entity_data` 帧。
    pub fn player_entity_id(&self, uuid: &Uuid) -> i32 {
        let mut ids = self.player_entity_ids.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(id) = ids.get(uuid) {
            return *id;
        }
        let id = self
            .next_player_entity_id
            .fetch_add(1, Ordering::Relaxed);
        ids.insert(*uuid, id);
        id
    }

    /// 单个玩家的 `add_entity` + 自定义名 + Tab 列表帧。
    pub(super) fn player_spawn_entity_frames(&self, uuid: &Uuid) -> ReplyFrames {
        let players = self.players.lock_shard(uuid);
        let Some(session) = players.get(uuid) else {
            return Vec::new();
        };
        if self
            .hidden_players
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(uuid)
        {
            return Vec::new();
        }
        let mut bytes = [0u8; 16];
        bytes.copy_from_slice(uuid.as_bytes());
        let name = if session.username.is_empty() {
            "Player"
        } else {
            session.username.as_str()
        };
        let entity_id = self.player_entity_id(uuid);
        vec![
            (
                PACKET_PLAYER_INFO_UPDATE,
                player_info_update_payload(&bytes, name, &session.profile_properties, 0),
            ),
            (
                PACKET_ADD_ENTITY,
                add_entity_payload(
                    entity_id,
                    &bytes,
                    161, // minecraft:player
                    session.position.0,
                    session.position.1,
                    session.position.2,
                    session.yaw,
                    session.pitch,
                    session.yaw,
                ),
            ),
            (
                PACKET_SET_ENTITY_DATA,
                entity_custom_name_payload(entity_id, name),
            ),
        ]
    }

    /// 实体坐标是否落在以 `(cx, cz)` 为中心、`PLAYER_TRACKING_CHUNKS` 区块为半径的追踪盒内。
    /// 与 `spawn_frames_with` 中玩家间兴趣判定（session.rs:317-321）保持同一口径。
    #[inline]
    fn entity_in_tracking_box(
        dimension: &str,
        center_dimension: &str,
        cx: i32,
        cz: i32,
        x: f64,
        z: f64,
    ) -> bool {
        if dimension != center_dimension {
            return false;
        }
        let Ok(ecx) = i32::try_from((x.floor() as i64).div_euclid(16)) else {
            return false;
        };
        let Ok(ecz) = i32::try_from((z.floor() as i64).div_euclid(16)) else {
            return false;
        };
        ecx.abs_diff(cx) <= PLAYER_TRACKING_CHUNKS as u32
            && ecz.abs_diff(cz) <= PLAYER_TRACKING_CHUNKS as u32
    }

    /// 玩家当前维度新中心 64 格追踪范围内已有受管实体的 `add_entity` + `set_entity_data` 帧。
    /// 先做纯整数坐标预筛，避免为范围外实体编码 payload。
    pub(super) fn entity_spawn_frames_in(
        &self,
        dimension: &str,
        cx: i32,
        cz: i32,
    ) -> ReplyFrames {
        let mut frames = ReplyFrames::new();
        let in_range = |entity_dim: &str, x: f64, z: f64| {
            Self::entity_in_tracking_box(entity_dim, dimension, cx, cz, x, z)
        };
        {
            let entities = self
                .entities
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            for record in entities
                .values()
                .filter(|e| in_range(&e.dimension, e.x, e.z))
            {
                let type_id = self
                    .registry
                    .entity_type_id(&record.entity_type)
                    .unwrap_or(145);
                frames.push((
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
                ));
                frames.push((
                    PACKET_SET_ENTITY_DATA,
                    entity_custom_name_payload(record.entity_id, &record.display_name),
                ));
            }
        }
        // 四类实体持锁原地迭代，仅对 4 区块盒内实体编码 payload，避免全量 snapshot 克隆；
        // 回调只做整数坐标预筛与纯编解码，不调用任何会重入同一 store 锁的方法。
        self.natural_mobs.for_each(|mob| {
            if in_range(&mob.dimension, mob.x, mob.z) {
                frames.extend(mob.spawn_frames());
            }
        });
        self.dropped_items.for_each(|item| {
            if in_range(&item.dimension, item.x, item.z) {
                frames.extend(item.spawn_frames());
            }
        });
        self.projectiles.for_each(|p| {
            if in_range(&p.dimension, p.x, p.z) {
                frames.extend(p.spawn_frames());
            }
        });
        self.xp_orbs.for_each(|o| {
            if in_range(&o.dimension, o.x, o.z) {
                frames.extend(o.spawn_frames());
            }
        });
        // 挂墙装饰实体（画 / 物品展示框 / 发光展示框）：与受管实体使用同一 4 区块追踪盒，
        // 重连 / 入服 / 切维度时按区块补发 HangingEntity 专用 add_entity(data=朝向) + set_entity_data。
        for dcx in -PLAYER_TRACKING_CHUNKS..=PLAYER_TRACKING_CHUNKS {
            for dcz in -PLAYER_TRACKING_CHUNKS..=PLAYER_TRACKING_CHUNKS {
                frames.extend(self.hanging_spawn_frames_in(dimension, cx + dcx, cz + dcz));
            }
        }
        frames
    }

    /// 指定区块内挂墙装饰实体的重连补发帧（`add_entity` + `set_entity_data`）。
    pub(super) fn hanging_spawn_frames_in(&self, dimension: &str, cx: i32, cz: i32) -> ReplyFrames {
        let mut frames = ReplyFrames::new();
        self.hangings.for_each_in_chunk(dimension, cx, cz, &mut |state| {
            debug_assert_eq!(state.chunk_coords(), (cx, cz));
            frames.extend(state.spawn_frames());
        });
        frames
    }

    /// 指定区块卸载时按 `state.chunk_coords()` 过滤并下发的 `remove_entities` 帧。
    pub(super) fn hanging_remove_frames_in(&self, dimension: &str, cx: i32, cz: i32) -> ReplyFrames {
        let mut frames = ReplyFrames::new();
        self.hangings.for_each_in_chunk(dimension, cx, cz, &mut |state| {
            debug_assert_eq!(state.chunk_coords(), (cx, cz));
            frames.push(state.remove_frame());
        });
        frames
    }

    /// 挂墙实体视距同步：区块卸载/离开追踪盒时发出 `remove_frame()`，
    /// 重新进入追踪盒时补发 `spawn_frames()`。实体表为空时快路径零开销。
    /// 由 `BroadcastFlushGuard` 在入站帧/tick 入口与出口驱动，避免直接改动
    /// 移动/会话流送分片。
    pub(super) fn flush_hanging_views(&self) {
        if self.hangings.is_empty() {
            return;
        }
        let addr = self.world_addr();
        let mut views = HANGING_VIEWS.with(|slot| std::mem::take(&mut *slot.borrow_mut()));
        views.retain(|&(world_addr, _), _| world_addr == addr);
        let mut online = HashSet::new();
        self.players.fold_shards((), |_, map| {
            for (&uuid, session) in map.iter() {
                online.insert(uuid);
                let mut view_chunks = Vec::new();
                let mut desired: HashMap<i32, paintings::HangingEntityState> = HashMap::new();
                for dcx in -PLAYER_TRACKING_CHUNKS..=PLAYER_TRACKING_CHUNKS {
                    for dcz in -PLAYER_TRACKING_CHUNKS..=PLAYER_TRACKING_CHUNKS {
                        let (cx, cz) = (session.center.0 + dcx, session.center.1 + dcz);
                        view_chunks.push((cx, cz));
                        self.hangings.for_each_in_chunk(&session.dimension, cx, cz, &mut |state| {
                            debug_assert_eq!(state.chunk_coords(), (cx, cz));
                            desired.insert(state.entity_id, state.clone());
                        });
                    }
                }
                let view_set: HashSet<(i32, i32)> = view_chunks.into_iter().collect();
                let key = (addr, uuid);
                let mut frames = ReplyFrames::new();
                if let Some((previous_dim, previous)) = views.get(&key) {
                    if previous_dim != &session.dimension {
                        for state in previous.values() {
                            frames.push(state.remove_frame());
                        }
                        for state in desired.values() {
                            frames.extend(state.spawn_frames());
                        }
                    } else {
                        // 离开追踪盒的区块：按 `state.chunk_coords()` 发 `remove_frame()`。
                        let mut removed_chunks: HashSet<(i32, i32)> = HashSet::new();
                        for state in previous.values() {
                            let coords = state.chunk_coords();
                            if !view_set.contains(&coords) {
                                removed_chunks.insert(coords);
                            }
                        }
                        for (cx, cz) in removed_chunks {
                            frames.extend(self.hanging_remove_frames_in(&session.dimension, cx, cz));
                        }
                        for state in previous.values() {
                            let coords = state.chunk_coords();
                            let needs_remove = if view_set.contains(&coords) {
                                // 仍在追踪盒但已从实体表移除（如被击落）。
                                !desired.contains_key(&state.entity_id)
                            } else {
                                // 区块卸载且实体已不在表中，补发最后一次 remove。
                                self.hangings.get(state.entity_id).is_none()
                            };
                            if needs_remove {
                                frames.push(state.remove_frame());
                            }
                        }
                        for state in desired.values() {
                            if !previous.contains_key(&state.entity_id) {
                                frames.extend(state.spawn_frames());
                            }
                        }
                    }
                }
                views.insert(key, (session.dimension.clone(), desired));
                self.broadcasts.push_broadcast(uuid, frames);
            }
        });
        views.retain(|&(_, uuid), _| online.contains(&uuid));
        HANGING_VIEWS.with(|slot| *slot.borrow_mut() = views);
    }

    /// 玩家当前维度键；未进入世界返回 `None`。
    pub fn dimension_of(&self, uuid: &Uuid) -> Option<String> {
        self.players.lock_shard(uuid)
            .get(uuid)
            .map(|session| session.dimension.clone())
    }

    /// 切换玩家维度：清空客户端区块状态、把玩家放到该维度出生点，并返回
    /// `respawn` 帧 + 新维度初始世界帧。维度名非法或未找到会话时返回空。
    pub fn switch_dimension_for(&self, uuid: &Uuid, dimension: &str) -> ReplyFrames {
        let Some(normalized) = dimension::normalize(dimension) else {
            return Vec::new();
        };
        let (mode, username, previous) = {
            let mut players = self.players.lock_shard(uuid);
            let Some(session) = players.get_mut(uuid) else {
                return Vec::new();
            };
            if session.dimension == normalized {
                return Vec::new();
            }
            let previous = std::mem::replace(&mut session.dimension, normalized.clone());
            session.sent.clear();
            session.center = (0, 0);
            session.pending_dig = None;
            session.survival.fall_start_y = None;
            (session.game_mode, session.username.clone(), previous)
        };
        let _ = previous;
        let spawn_y = self.spawn_y_in(&normalized, 8, 8);
        {
            let mut players = self.players.lock_shard(uuid);
            let Some(session) = players.get_mut(uuid) else {
                return Vec::new();
            };
            session.position = (8.5, spawn_y as f64, 8.5);
            session.yaw = 0.0;
            session.pitch = 0.0;
            session.death_notified = false;
            session.last_health_sent = session.survival.snapshot();
        }
        let mut frames = vec![(
            PACKET_RESPAWN,
            respawn_payload_in(&normalized, mode.as_u8(), 3),
        )];
        frames.extend(self.spawn_frames_with_spawn_y(uuid, &username, false, false, Some(spawn_y)));
        frames
    }

    /// 跨维度传送到指定坐标：切维度并直接以目标位置生成初始区块/玩家帧，
    /// 避免先落到默认出生点 `(8.5, spawn_y, 8.5)` 再二次切中心导致客户端等待区块超时。
    /// 与 [`Self::switch_dimension_for`] 相同，不重复派发 `PlayerJoin`。
    pub fn switch_dimension_at_for(
        &self,
        uuid: &Uuid,
        dimension: &str,
        x: f64,
        y: f64,
        z: f64,
        yaw: Option<f32>,
        pitch: Option<f32>,
    ) -> ReplyFrames {
        let Some(normalized) = dimension::normalize(dimension) else {
            return Vec::new();
        };
        let (mode, username) = {
            let mut players = self.players.lock_shard(uuid);
            let Some(session) = players.get_mut(uuid) else {
                return Vec::new();
            };
            if session.dimension == normalized {
                return Vec::new();
            }
            session.dimension = normalized.clone();
            session.position = (x, y, z);
            if let Some(yaw) = yaw.filter(|v| v.is_finite()) {
                session.yaw = yaw;
            }
            if let Some(pitch) = pitch.filter(|v| v.is_finite()) {
                session.pitch = pitch;
            }
            session.sent.clear();
            session.pending_dig = None;
            session.survival.fall_start_y = None;
            session.death_notified = false;
            session.last_health_sent = session.survival.snapshot();
            (session.game_mode, session.username.clone())
        };
        let mut frames = vec![(
            PACKET_RESPAWN,
            respawn_payload_in(&normalized, mode.as_u8(), 3),
        )];
        frames.extend(self.spawn_frames_with(uuid, &username, false, false));
        frames
    }

}
