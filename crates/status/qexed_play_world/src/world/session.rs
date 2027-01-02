//! 维度切换、区块流送轮询、入站分发、tick 与退出（`PlayWorld` 分片实现，零行为变更）。

use super::*;

// Velocity/BungeeCord 插件消息：779 `SERVERBOUND_PLUGIN_MESSAGE` 即 `SERVERBOUND_CUSTOM_PAYLOAD`（id 22）。
#[path = "plugin_messages.rs"]
pub mod plugin_messages;

impl PlayWorld {
    /// 取出后台已生成（nil UUID 玩家）的区块并批量下发。
    pub fn poll_ready(&self) -> ReplyFrames {
        self.poll_ready_for(&Uuid::nil())
    }

    /// 取出指定玩家后台已生成的区块并批量下发；过滤已离开视距/已切换维度的区块。
    pub fn poll_ready_for(&self, uuid: &Uuid) -> ReplyFrames {
        let mut out = self.poll_ready_chunks_for(uuid);
        // 全局死亡聊天批次按水位拉取：保证每条死亡聊天每名玩家恰好 1 条（含死者/击杀者）。
        if !uuid.is_nil() {
            out.extend(self.broadcasts.drain_global_chat_for(uuid));
        }
        out
    }

    fn poll_ready_chunks_for(&self, uuid: &Uuid) -> ReplyFrames {
        let (center, dimension) = {
            let players = self.players.lock_shard(uuid);
            match players.get(uuid) {
                Some(session) => (session.center, session.dimension.clone()),
                None => return Vec::new(),
            }
        };
        // 先取走本玩家的就绪区块，再按视距盒过滤；
        // 视距盒直接用范围判断，消除每 tick 60K 次 surrounding Vec + HashSet 堆分配。
        let mut mine = {
            let mut ready = self.ready.lock().unwrap_or_else(|e| e.into_inner());
            ready.remove(uuid).unwrap_or_default()
        };
        mine.retain(|(ready_dimension, _, _)| ready_dimension == &dimension);
        let radius = self.view_radius;

        let mut chunk_frames = ReplyFrames::new();
        let mut mine_payload_coords = Vec::new();
        let mut missing = Vec::new();
        {
            let mut players = self.players.lock_shard(uuid);
            let Some(session) = players.get_mut(uuid) else {
                return Vec::new();
            };
            for (_, coord, payload) in mine {
                if (coord.0 - center.0).abs() <= radius
                    && (coord.1 - center.1).abs() <= radius
                    && session.sent.insert(coord)
                {
                    chunk_frames.push((PACKET_LEVEL_CHUNK_WITH_LIGHT, payload));
                    mine_payload_coords.push(coord);
                }
            }
            // 并行区块 worker 下 ready 到达时刻可能早于玩家中心更新；
            // 未下发且未排队的视距区块重新入队，由后台 worker 编码（不阻塞 tick 线程）。
            // 与 `surrounding` 相同的切比雪夫环枚举顺序，保证入队顺序完全不变。
            for r in 0..=radius {
                for dz in -r..=r {
                    for dx in -r..=r {
                        if dx.abs().max(dz.abs()) == r {
                            let coord = (center.0 + dx, center.1 + dz);
                            if !session.sent.contains(&coord) {
                                missing.push(coord);
                            }
                        }
                    }
                }
            }
        }
        if !missing.is_empty() {
            self.enqueue_for(uuid, &dimension, &missing);
        }
        if chunk_frames.is_empty() {
            return Vec::new();
        }
        let count = chunk_frames.len() as i32;
        let mut out = ReplyFrames::with_capacity(chunk_frames.len() + 2);
        out.push((PACKET_CHUNK_BATCH_START, chunk_batch_start_payload()));
        out.extend(chunk_frames);
        let mut entity_frames = ReplyFrames::new();
        for coord in &mine_payload_coords {
            entity_frames.extend(self.block_entity_frames_for(&dimension, *coord));
        }
        out.push((PACKET_CHUNK_BATCH_FINISHED, chunk_batch_finished_payload(count)));
        out.extend(entity_frames);
        out
    }

    /// 玩家中心区块变化时增量卸载离开视距的区块、立即下发已缓存的新区块，
    /// 其余新区块交给后台线程异步生成（nil UUID 玩家）。
    pub fn update_center(&self, cx: i32, cz: i32) -> ReplyFrames {
        self.update_center_for(&Uuid::nil(), cx, cz)
    }

    pub fn update_center_for(&self, uuid: &Uuid, cx: i32, cz: i32) -> ReplyFrames {
        let async_stream = self.online_players.load(Ordering::Relaxed) > 32;
        let mut players = self.players.lock_shard(uuid);
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        if session.center == (cx, cz) {
            return Vec::new();
        }
        let dimension = session.dimension.clone();
        let target_vec = Self::surrounding(cx, cz, self.view_radius);
        let target_set: HashSet<(i32, i32)> = target_vec.iter().copied().collect();
        let mut unload: Vec<(i32, i32)> = session.sent.difference(&target_set).copied().collect();
        // 先卸载离新中心最远的区块。
        unload.sort_by_key(|&(x, z)| std::cmp::Reverse((x - cx).abs().max((z - cz).abs())));

        let mut out = ReplyFrames::new();
        // 仅卸载客户端缓存帧并从 sent 移除；干净区块由周期性 prune_dimension_chunks 统一回收，
        // 避免移动热路径逐次获取 chunk_shard 锁与后台区块 worker 争用。
        for (x, z) in unload {
            out.push((PACKET_FORGET_LEVEL_CHUNK, forget_level_chunk_payload(x, z)));
            session.sent.remove(&(x, z));
        }

        // 防止区块缓存无限增长：超限时淘汰该维度离当前中心最远的非已发送区块。
        self.prune_dimension_chunks(&dimension, (cx, cz), &session.sent, MAX_DIRTY_CHUNKS);

        out.push((
            PACKET_SET_CHUNK_CACHE_CENTER,
            set_chunk_cache_center_payload(cx, cz),
        ));
        let load: Vec<(i32, i32)> = target_vec
            .into_iter()
            .filter(|coord| !session.sent.contains(coord))
            .collect();
        // 小服同步下发已缓存区块以最小化延迟；大服（>32 在线）统一走后台多区域 worker，
        // 避免 tick 线程同步编码 50KB 区块帧造成单 tick 峰值。
        if !async_stream {
            let (chunk_frames, loaded) = self.cached_chunk_frames(&dimension, &load);
            if !chunk_frames.is_empty() {
                out.push((PACKET_CHUNK_BATCH_START, chunk_batch_start_payload()));
                out.extend(chunk_frames);
                out.push((
                    PACKET_CHUNK_BATCH_FINISHED,
                    chunk_batch_finished_payload(loaded.len() as i32),
                ));
                session.sent.extend(loaded);
            }
        }
        let jump = (cx - session.center.0).abs().max((cz - session.center.1).abs());
        session.center = (cx, cz);
        // 超高速位移（鞘翅/末影珍珠/超远传送，单 tick 跨 >2 区块）时只下发缓存中心与卸载帧，
        // 不生成/编码瞬态区块帧；玩家减速稳定后再由正常视距流送补全完整区块。
        let skip_stream = async_stream && jump > 2;
        let still_needed: Vec<(i32, i32)> = if skip_stream {
            Vec::new()
        } else if async_stream {
            load
        } else {
            load.into_iter()
                .filter(|coord| !session.sent.contains(coord))
                .collect()
        };
        drop(players);
        if !still_needed.is_empty() {
            self.enqueue_for(uuid, &dimension, &still_needed);
        }
        out
    }

    /// 处理 779 入站帧（nil UUID 玩家）；返回需要立即发出的 779 权威出站帧。
    pub fn handle_inbound(&self, frame: &BytesMut) -> ReplyFrames {
        self.handle_inbound_for(&Uuid::nil(), frame)
    }

    /// 处理指定玩家的 779 入站帧。
    pub fn handle_inbound_for(&self, uuid: &Uuid, frame: &BytesMut) -> ReplyFrames {
        let _flush = super::BroadcastFlushGuard::new(self);
        let Some((id, payload)) = split_inbound(frame) else {
            return Vec::new();
        };
        match id {
            SERVERBOUND_MOVE_PLAYER_POS | SERVERBOUND_MOVE_PLAYER_POS_ROT => {
                self.handle_move_player_for(uuid, id, payload)
            }
            SERVERBOUND_MOVE_PLAYER_ROT => self.handle_move_rot_for(uuid, payload),
            SERVERBOUND_MOVE_PLAYER_STATUS_ONLY => self.handle_move_status_for(uuid, payload),
            SERVERBOUND_PLAYER_ACTION => {
                if payload.first().copied() == Some(5) {
                    self.end_shield_use(uuid);
                }
                // 26.4.1 `ServerboundPlayerActionPacket.Action.RELEASE_USE_ITEM = 6`
                // （兼容宿主既有约定 action=2）：仅当存在弓/弩蓄力状态时在此结算，
                // 避免影响 ABORT_DESTROY_BLOCK 等既有动作。
                let is_release = payload.first().copied() == Some(6)
                    || (payload.first().copied() == Some(2) && self.has_active_ranged_use(uuid));
                if is_release
                    && let Some(frames) = self.handle_ranged_release_use_item_for(uuid)
                {
                    return frames;
                }
                self.handle_player_action_for(uuid, payload)
            }
            crate::codec::SERVERBOUND_PICK_ITEM_FROM_BLOCK => {
                self.handle_pick_item_from_block_for(uuid, payload)
            }
            crate::codec::SERVERBOUND_PICK_ITEM_FROM_ENTITY => {
                self.handle_pick_item_from_entity_for(uuid, payload)
            }
            SERVERBOUND_USE_ITEM_ON => self.handle_use_item_on_for(uuid, payload),
            SERVERBOUND_USE_ITEM => {
                if payload.first().copied() == Some(0) && self.is_shield_equipped(uuid) {
                    self.begin_shield_use(uuid);
                }
                self.handle_use_item_for(uuid, payload)
            }
            SERVERBOUND_SET_CARRIED_ITEM => self.handle_set_carried_item_for(uuid, payload),
            SERVERBOUND_CONTAINER_CLICK => self.handle_container_click_for(uuid, payload),
            SERVERBOUND_CONTAINER_CLOSE => self.handle_container_close_for(uuid, payload),
            SERVERBOUND_CONTAINER_BUTTON_CLICK => {
                self.handle_container_button_click_for(uuid, payload)
            }
            SERVERBOUND_RENAME_ITEM => self.handle_rename_item_for(uuid, payload),
            SERVERBOUND_SIGN_UPDATE => self.handle_sign_update_for(uuid, payload),
            SERVERBOUND_SET_BEACON => self.handle_set_beacon_for(uuid, payload),
            crate::crafting::SERVERBOUND_PLACE_RECIPE => {
                self.handle_place_recipe_for(uuid, payload)
            }
            SERVERBOUND_ATTACK => self.handle_attack_for(uuid, payload),
            SERVERBOUND_INTERACT => self.handle_interact_for(uuid, payload),
            SERVERBOUND_SET_CREATIVE_MODE_SLOT => {
                self.handle_set_creative_mode_slot_for(uuid, payload)
            }
            // 聊天帧进入 chat hook 链（含签名上下文）；命令帧直接分流到命令执行，不走聊天广播。
            SERVERBOUND_CHAT => self.handle_chat_for(uuid, payload),
            SERVERBOUND_CHAT_COMMAND => {
                let mut idx = 0;
                let Some(command) = read_string(payload, &mut idx) else {
                    return Vec::new();
                };
                self.execute_command_for(uuid, &command)
            }
            SERVERBOUND_CHAT_COMMAND_SIGNED => {
                let mut idx = 0;
                let Some(command) = read_string(payload, &mut idx) else {
                    return Vec::new();
                };
                self.execute_command_for(uuid, &command)
            }
            SERVERBOUND_COMMAND_SUGGESTION => self.handle_command_suggestion_for(uuid, payload),
            SERVERBOUND_CLIENT_COMMAND => self.handle_client_command_for(uuid, payload),
            SERVERBOUND_CHANGE_GAME_MODE => self.handle_change_game_mode_for(uuid, payload),
            SERVERBOUND_CUSTOM_PAYLOAD => self.handle_custom_payload_for(uuid, payload),
            _ => Vec::new(),
        }
    }

    /// `ServerboundCommandSuggestionPacket`：transactionId VarInt + text String。
    pub(super) fn handle_command_suggestion_for(&self, _uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(transaction_id) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(text) = read_string(payload, &mut idx) else {
            return Vec::new();
        };
        let players: Vec<String> = self.players.fold_shards(Vec::new(), |mut out, players| {
            out.extend(players.values().map(|session| {
                if session.username.is_empty() {
                    "Player".to_string()
                } else {
                    session.username.clone()
                }
            }));
            out
        });
        let (start, length, matches) = commands::suggestions_for(&text, &players);
        vec![(
            PACKET_COMMAND_SUGGESTIONS,
            command_suggestions_payload(
                transaction_id,
                start as i32,
                length as i32,
                &matches,
            ),
        )]
    }

    /// 入站 779 `custom_payload`（`SERVERBOUND_PLUGIN_MESSAGE`）：
    /// 先派发按通道注册的自定义载荷 hook，再交由 Velocity/BungeeCord 兼容层解析；
    /// 未接管的通道仍派发 `PluginMessage` 外部事件。
    pub(super) fn handle_custom_payload_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        if let Some(frames) = self.dispatch_custom_payload_hook(uuid, payload) {
            return frames;
        }
        if let Some(frames) = self.handle_inbound_plugin_message(uuid, payload) {
            return frames;
        }
        let Some((channel, data)) = parse_custom_payload(payload) else {
            return Vec::new();
        };
        if !external_bridge::has_sink() {
            return Vec::new();
        }
        // 先取玩家快照并释放 players 锁，再执行跨进程派发。
        let Some(player) = self.external_player(uuid) else {
            return Vec::new();
        };
        let actions = external_bridge::dispatch(ExternalEvent::PluginMessage {
            player,
            channel,
            data: data.to_vec(),
        });
        self.apply_external_actions(uuid, actions)
    }

    /// 玩家每 tick 更新：下发区块/广播/时间/生存状态，并处理挖掘完成与周期存档。
    pub fn on_tick_for(&self, uuid: &Uuid, tick: u64) -> ReplyFrames {
        let _flush = super::BroadcastFlushGuard::new(self);
        let buckets = {
            let slots = self
                .player_tick_slots
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            owned_tick_buckets(&slots, uuid)
        };
        let mut frames = self.poll_ready_for(uuid);
        frames.extend(self.tick_furnaces_for_bucket(tick, Some(buckets.clone())));
        frames.extend(self.furnace_menu_sync_frames(uuid));
        frames.extend(self.tick_hoppers_for_bucket(tick, Some(buckets.clone())));
        frames.extend(self.tick_brewing_for_bucket(tick, Some(buckets.clone())));
        frames.extend(self.tick_world_border_for(tick));
        frames.extend(self.tick_weather_for(uuid, tick));
        frames.extend(self.tick_fires_for_bucket(uuid, tick, Some(buckets.clone())));
        frames.extend(self.tick_natural_spawns_for(uuid, tick));
        frames.extend(self.tick_natural_mob_ai_for(uuid, tick, Some(buckets.clone())));
        frames.extend(self.tick_dropped_items_for(uuid, tick));
        frames.extend(self.tick_projectiles_for_bucket(uuid, tick, Some(buckets.clone())));
        frames.extend(self.tick_xp_orbs_for(uuid, tick));
        frames.extend(self.tick_tnt_fuses_for(uuid, tick));
        frames.extend(self.tick_entity_behaviors_for(uuid, tick));
        // 全局队列型系统按 tick 轮换连接线程归属，避免所有玩家 tick 集中在单一连接上。
        if buckets.contains(&((tick as usize) % TICK_BUCKETS)) {
            frames.extend(self.tick_redstone_for(uuid, tick));
            frames.extend(self.tick_fluids_for(uuid, tick));
        }
        frames.extend(self.tick_random_ticks_for_bucket(uuid, tick, Some(buckets)));
        frames.extend(self.tick_effects_for(uuid, tick));
        frames.extend(self.tick_air_for(uuid, tick));
        frames.extend(self.broadcasts.drain_for(uuid));
        let mut broadcast_batch: ReplyFrames = Vec::new();
        let mut break_outcomes: Vec<BreakOutcome> = Vec::new();
        let mut pending_breaks: Vec<(i32, i32, i32, u32)> = Vec::new();
        let mut death_event: Option<ExternalEvent> = None;
        let block_dimension: Option<String>;
        {
            let mut players = self.players.lock_shard(uuid);
            let Some(session) = players.get_mut(uuid) else {
                return frames;
            };
            block_dimension = Some(session.dimension.clone());
            let dimension = block_dimension.as_deref().unwrap();
            if session.game_mode.is_survival_like() {
                if !session.survival.dead {
                    let rules = self.rules_snapshot_fast();
                    let (natural_regeneration, peaceful, damage_multiplier) = (
                        rules.natural_regeneration,
                        rules.is_peaceful(),
                        rules.damage_multiplier(),
                    );
                    session.survival.tick_with_difficulty(
                        session.position.1,
                        natural_regeneration,
                        peaceful,
                        damage_multiplier,
                    );
                    if !session.survival.dead && tick > 0 && tick.is_multiple_of(10) {
                        let damage = self.world_border_snapshot().damage_at(
                            session.position.0,
                            session.position.2,
                            damage_multiplier,
                        );
                        if damage > 0.0 {
                            session.survival.damage(damage);
                        }
                    }
                }
                let (sync, death) = self.prepare_survival_sync(uuid, session);
                frames.extend(sync);
                death_event = death;
                if !session.survival.dead
                    && let Some(dig) = session.pending_dig
                    && dig.can_finish(Instant::now())
                {
                    session.pending_dig = None;
                    if self.player_can_break(
                        dimension,
                        dig.position.0,
                        dig.position.1,
                        dig.position.2,
                    ) && let Some(current) = self.get_block_in(
                        dimension,
                        dig.position.0,
                        dig.position.1,
                        dig.position.2,
                    ) && current != AIR_STATE_ID as u32
                        && current == dig.state_id
                    {
                        pending_breaks.push((
                            dig.position.0,
                            dig.position.1,
                            dig.position.2,
                            current,
                        ));
                    }
                }
            }
            if let Some(save) = &self.save_dir
                && tick.is_multiple_of(100) {
                    let _ = save_player_data(save, uuid, self.registry, session);
                }
        }
        let break_dimension = block_dimension
            .as_deref()
            .unwrap_or(OVERWORLD)
            .to_string();
        for (bx, by, bz, state_id) in pending_breaks {
            let before = frames.len();
            if let Some(outcome) = self.apply_break_unlocked(
                uuid,
                &break_dimension,
                bx,
                by,
                bz,
                state_id,
                &mut frames,
            ) {
                broadcast_batch.extend(frames[before..].iter().cloned());
                break_outcomes.push(outcome);
            }
        }
        // 在释放 players 锁后再派发外部事件，避免跨进程阻塞与锁顺序风险。
        for outcome in break_outcomes {
            self.finish_break(uuid, outcome, &mut frames);
        }
        self.apply_death_event(uuid, death_event, &mut frames);
        // 仅把方块更新广播给同维度其他玩家（背包/血量帧与 actor 绑定）。
        let block_only: ReplyFrames = broadcast_batch
            .into_iter()
            .filter(|(name, _)| *name == PACKET_BLOCK_UPDATE)
            .collect();
        self.broadcast_except_in(uuid, block_dimension.as_deref(), &block_only);

        // 时间同步：每 25 tick（约 1s）发送一次包含 overworld clock 的 set_time（20 tick/s）。
        if tick > 0 && tick.is_multiple_of(25) {
            let daylight = self.rules_snapshot_fast().do_daylight_cycle;
            let time = if daylight {
                self.world_time.fetch_add(20, Ordering::Relaxed) + 20
            } else {
                self.world_time.load(Ordering::Relaxed)
            };
            frames.push((
                PACKET_SET_TIME,
                set_time_payload(time, Some((0, time, 0.0, 1.0))),
            ));
        }
        if external_bridge::has_sink()
            && let Some(player) = self.external_player(uuid) {
                let actions = external_bridge::dispatch(ExternalEvent::PlayerTick { tick, player });
                frames.extend(self.apply_external_actions(uuid, actions));
            }
        frames
    }
    /// 玩家退出：保存玩家数据与脏区块，并清理会话与广播队列。
    pub fn on_exit(&self, uuid: &Uuid) {
        let v4_leave = self.external_player(uuid);
        let session = {
            let mut players = self.players.lock_shard(uuid);
            let removed = players.remove(uuid);
            if removed.is_some() {
                self.online_players.fetch_sub(1, Ordering::Relaxed);
            }
            removed
        };
        if let (Some(save), Some(session)) = (&self.save_dir, &session) {
            let _ = save_player_data(save, uuid, self.registry, session);
        }
        // 退出前强制刷出全部标脏区块（含尚未被后台线程处理的编辑）。
        self.flush_dirty_chunks();
        {
            let mut ready = self.ready.lock().unwrap_or_else(|e| e.into_inner());
            ready.remove(uuid);
        }
        self.broadcasts.remove(uuid);
        remove_chat_seen(uuid, self.broadcasts.addr());
        if let Ok(mut active) = self.active_menu.lock() {
            active.remove(uuid);
        }
        if let Ok(mut active) = self.active_container.lock() {
            active.remove(uuid);
        }
        self.player_effects_map(uuid).remove(uuid);
        if let Ok(mut hidden) = self.hidden_players.lock() {
            hidden.remove(uuid);
        }
        if let Ok(mut last) = self.last_step.lock() {
            last.remove(uuid);
        }
        if let Ok(mut ground) = self.on_ground.lock() {
            ground.remove(uuid);
        }
        let entity_id = self.player_entity_id(uuid);
        if let Ok(mut ids) = self.player_entity_ids.lock() {
            ids.remove(uuid);
        }
        if let Ok(mut slots) = self.player_tick_slots.lock() {
            slots.remove(uuid);
        }
        let mut bytes = [0u8; 16];
        bytes.copy_from_slice(uuid.as_bytes());
        let leave_frames = vec![
            (
                PACKET_PLAYER_INFO_REMOVE,
                player_info_remove_payload(&[bytes]),
            ),
            (
                PACKET_REMOVE_ENTITIES,
                remove_entities_payload(&[entity_id]),
            ),
        ];
        self.broadcast_except(uuid, &leave_frames);
        if let Some(player) = v4_leave {
            let _ = external_bridge::dispatch(ExternalEvent::PlayerLeave { player });
        }
    }

    /// 实体位置/状态广播：按驱动玩家的维度与 64 格追踪距离裁剪（原版 tracking range）。
    pub(super) fn broadcast_near_actor(&self, actor: &Uuid, frames: &[(&'static str, Vec<u8>)]) {
        let dim = self
            .players
            .lock_shard(actor)
            .get(actor)
            .map(|session| session.dimension.clone());
        match dim {
            Some(d) => self.broadcast_except_in(actor, Some(&d), frames),
            None => self.broadcast_except(actor, frames),
        }
    }

    /// 经验球动画只投递给唯一拾取者及其周围 r=4 格内的同维度玩家；
    /// 其他玩家既不能拾取也无需接收 add_entity/teleport_entity/remove_entities 帧。
    pub(super) fn broadcast_orb_frames(
        &self,
        claimant: &Uuid,
        dimension: &str,
        exclude: Option<&Uuid>,
        frames: &[(&'static str, Vec<u8>)],
    ) {
        if frames.is_empty() {
            return;
        }
        const VIEW_RADIUS_SQ: f64 = 16.0;
        let center = self
            .players
            .lock_shard(claimant)
            .get(claimant)
            .filter(|s| s.dimension == dimension)
            .map(|s| (s.position.0, s.position.2));
        let Some((cx, cz)) = center else {
            return;
        };
        let viewers: Vec<Uuid> = self.players.fold_shards(Vec::new(), |mut out, map| {
            out.extend(
                map.iter()
                    .filter(|(id, s)| {
                        exclude.is_none_or(|ex| *id != ex)
                            && s.dimension == dimension
                            && (s.position.0 - cx).powi(2) + (s.position.2 - cz).powi(2)
                                <= VIEW_RADIUS_SQ
                    })
                    .map(|(id, _)| *id),
            );
            out
        });
        if viewers.is_empty() {
            return;
        }
        self.broadcasts
            .broadcast_to_targets(&viewers, frames.to_vec());
    }

    /// 按实体所在坐标与 64 格追踪距离广播（而非按驱动 tick 的玩家位置），
    /// 确保真正看得见该实体的客户端持续收到位置与朝向更新。
    pub(super) fn broadcast_near_position(
        &self,
        actor: &Uuid,
        dimension: &str,
        x: f64,
        z: f64,
        frames: &[(&'static str, Vec<u8>)],
    ) {
        if frames.is_empty() {
            return;
        }
        let cx = x.floor() as i32;
        let cz = z.floor() as i32;
        let targets: Vec<Uuid> = self.players.fold_shards(Vec::new(), |mut out, map| {
            out.extend(
                map.iter()
                    .filter(|(id, s)| {
                        **id != *actor
                            && s.dimension == dimension
                            && (s.center.0 - cx.div_euclid(16)).abs() <= PLAYER_TRACKING_CHUNKS
                            && (s.center.1 - cz.div_euclid(16)).abs() <= PLAYER_TRACKING_CHUNKS
                    })
                    .map(|(id, _)| *id),
            );
            out
        });
        if targets.is_empty() {
            return;
        }
        self.broadcasts
            .broadcast_to_targets(&targets, frames.to_vec());
    }

    /// 与 [`broadcast_near_position`] 相同的 64 格/同维度裁剪，并额外排除 `excluded`
    /// （让已通过定向 sync 收到帧的受害者不再收到同一份广播帧）。
    pub(super) fn broadcast_near_position_excluding(
        &self,
        actor: &Uuid,
        excluded: &Uuid,
        dimension: &str,
        x: f64,
        z: f64,
        frames: &[(&'static str, Vec<u8>)],
    ) {
        if frames.is_empty() {
            return;
        }
        let cx = x.floor() as i32;
        let cz = z.floor() as i32;
        let targets: Vec<Uuid> = self.players.fold_shards(Vec::new(), |mut out, map| {
            out.extend(
                map.iter()
                    .filter(|(id, s)| {
                        **id != *actor
                            && **id != *excluded
                            && s.dimension == dimension
                            && (s.center.0 - cx.div_euclid(16)).abs() <= PLAYER_TRACKING_CHUNKS
                            && (s.center.1 - cz.div_euclid(16)).abs() <= PLAYER_TRACKING_CHUNKS
                    })
                    .map(|(id, _)| *id),
            );
            out
        });
        if targets.is_empty() {
            return;
        }
        self.broadcasts
            .broadcast_to_targets(&targets, frames.to_vec());
    }

    /// 使用每 tick 一次构建的观众倒排索引按实体区块广播，逐桶 O(1) 查表，
    /// 过滤条件与 `broadcast_near_position` 完全一致（同维度、4 区块盒、排除 actor）。
    pub(super) fn broadcast_near_position_with_viewers(
        &self,
        actor: &Uuid,
        viewers: &ViewerIndex,
        dimension: &str,
        x: f64,
        z: f64,
        frames: &[(&'static str, Vec<u8>)],
    ) {
        if frames.is_empty() {
            return;
        }
        let bcx = (x.floor() as i32).div_euclid(16);
        let bcz = (z.floor() as i32).div_euclid(16);
        let targets = viewers.viewers_for(dimension, bcx, bcz, actor);
        if targets.is_empty() {
            return;
        }
        self.broadcasts
            .broadcast_to_targets(targets.as_ref(), frames.to_vec());
    }

    pub(super) fn broadcast_except(&self, actor: &Uuid, frames: &[(&'static str, Vec<u8>)]) {
        self.broadcast_except_in(actor, None, frames);
    }

    /// 广播给其他玩家；`dimension = Some(d)` 时只发给同维度玩家（方块更新），
    /// `None` 时发给所有在线玩家（聊天）。
    pub(super) fn broadcast_except_in(
        &self,
        actor: &Uuid,
        dimension: Option<&str>,
        frames: &[(&'static str, Vec<u8>)],
    ) {
        if frames.is_empty() {
            return;
        }
        if super::DEFERRED_BROADCAST_DEPTH.with(|d| d.get() > 0) {
            super::DEFERRED_BROADCASTS.with(|q| {
                q.borrow_mut()
                    .push((*actor, dimension.map(str::to_string), frames.to_vec()));
            });
            return;
        }
        self.broadcast_except_in_now(actor, dimension, frames);
    }

    /// 立即执行广播（仅在 `BroadcastFlushGuard` 出口或确保不持玩家分片锁时调用）。
    pub(super) fn broadcast_except_in_now(
        &self,
        actor: &Uuid,
        dimension: Option<&str>,
        frames: &[(&'static str, Vec<u8>)],
    ) {
        // 同维度实体/方块广播按 64 格玩家追踪距离裁剪（原版 tracking range），
        // 避免 1000 玩家场景下 O(N²) 全网广播；全局广播（dimension=None，如聊天）保持全量。
        let actor_origin = self
            .players
            .lock_shard(actor)
            .get(actor)
            .and_then(|session| {
                dimension
                    .filter(|dim| session.dimension == *dim)
                    .map(|_| session.center)
            });
        let targets: Vec<Uuid> = self.players.fold_shards(Vec::new(), |mut out, players| {
            out.extend(
                players
                    .iter()
                    .filter(|(u, session)| {
                        if *u == actor {
                            return false;
                        }
                        let Some(dim) = dimension else {
                            return true;
                        };
                        if session.dimension != dim {
                            return false;
                        }
                        match actor_origin {
                            Some((cx, cz)) => {
                                (session.center.0 - cx).abs() <= PLAYER_TRACKING_CHUNKS
                                    && (session.center.1 - cz).abs() <= PLAYER_TRACKING_CHUNKS
                            }
                            None => true,
                        }
                    })
                    .map(|(u, _)| *u),
            );
            out
        });
        if targets.is_empty() {
            return;
        }
        self.broadcasts
            .broadcast_to_targets(&targets, frames.to_vec());
    }

    /// 广播区块光照增量帧：只发给同维度且已接收该区块的客户端（含发起编辑的玩家）。
    pub(super) fn broadcast_light_updates(
        &self,
        dimension: &str,
        updates: &[((i32, i32), Vec<u8>)],
    ) {
        if updates.is_empty() {
            return;
        }
        if super::DEFERRED_BROADCAST_DEPTH.with(|d| d.get() > 0) {
            super::DEFERRED_LIGHT_UPDATES.with(|q| {
                q.borrow_mut().push((dimension.to_string(), updates.to_vec()));
            });
            return;
        }
        self.broadcast_light_updates_now(dimension, updates);
    }

    /// 立即把各区块 `light_update` 入队到对应观察者的广播队列。
    pub(super) fn broadcast_light_updates_now(
        &self,
        dimension: &str,
        updates: &[((i32, i32), Vec<u8>)],
    ) {
        for &(coord, ref payload) in updates {
            let targets: Vec<Uuid> = self.players.fold_shards(Vec::new(), |mut out, players| {
                out.extend(
                    players
                        .iter()
                        .filter(|(_, session)| {
                            session.dimension == dimension && session.sent.contains(&coord)
                        })
                        .map(|(target, _)| *target),
                );
                out
            });
            if targets.is_empty() {
                continue;
            }
            self.broadcasts.broadcast_to_targets(
                &targets,
                vec![(PACKET_LIGHT_UPDATE, payload.clone())],
            );
        }
    }

    /// 把帧投递给同维度玩家：actor 若在该维度则直接追加到 `out`，其余玩家入广播队列。
    pub(super) fn deliver_frames_in_dimension(
        &self,
        actor: &Uuid,
        dimension: &str,
        frames: &ReplyFrames,
        out: &mut ReplyFrames,
    ) {
        if frames.is_empty() {
            return;
        }
        let actor_center = self
            .players
            .lock_shard(actor)
            .get(actor)
            .and_then(|session| (session.dimension == dimension).then_some(session.center));
        let targets: Vec<Uuid> = self.players.fold_shards(Vec::new(), |mut out, players| {
            out.extend(
                players
                    .iter()
                    .filter(|(u, session)| {
                        if *u == actor || session.dimension != dimension {
                            return false;
                        }
                        match actor_center {
                            Some((cx, cz)) => {
                                (session.center.0 - cx).abs() <= PLAYER_TRACKING_CHUNKS
                                    && (session.center.1 - cz).abs() <= PLAYER_TRACKING_CHUNKS
                            }
                            None => true,
                        }
                    })
                    .map(|(u, _)| *u),
            );
            out
        });
        if actor_center.is_some() {
            out.extend(frames.iter().cloned());
        }
        if targets.is_empty() {
            return;
        }
        self.broadcasts
            .broadcast_to_targets(&targets, frames.to_vec());
    }

    /// 把帧定向投递给单个在线玩家；目标为 `actor` 时直接追加到 `out`。
    pub(super) fn deliver_to_player(
        &self,
        actor: &Uuid,
        target: &Uuid,
        frames: &ReplyFrames,
        out: &mut ReplyFrames,
    ) {
        if frames.is_empty() {
            return;
        }
        if target == actor {
            out.extend(frames.iter().cloned());
            return;
        }
        let online = self
            .players.lock_shard(target)
            .contains_key(target);
        if online {
            self.broadcasts.push_broadcast(*target, frames.to_vec());
        }
    }

    /// 把 `custom_payload` 帧投递给指定 `viewer`（UUID 字符串）；未解析成功时退化为广播。
    pub(super) fn deliver_plugin_message(
        &self,
        actor: &Uuid,
        channel: &str,
        data: &[u8],
        viewer: Option<&str>,
        out: &mut ReplyFrames,
    ) {
        let frames = vec![(
            PACKET_CUSTOM_PAYLOAD,
            custom_payload_payload(channel, data),
        )];
        if let Some(target) = viewer.and_then(|v| Uuid::parse_str(v.trim()).ok()) {
            self.deliver_to_player(actor, &target, &frames, out);
            return;
        }
        let targets: Vec<Uuid> = self.players.fold_shards(Vec::new(), |mut out, players| {
            out.extend(players.keys().copied());
            out
        });
        if targets.contains(actor) {
            out.extend(frames.iter().cloned());
        }
        let others: Vec<Uuid> = targets.into_iter().filter(|u| u != actor).collect();
        if others.is_empty() {
            return;
        }
        self.broadcasts
            .broadcast_to_targets(&others, frames.to_vec());
    }

    pub(super) fn prepare_survival_sync(
        &self,
        uuid: &Uuid,
        session: &mut PlayerSession,
    ) -> (ReplyFrames, Option<ExternalEvent>) {
        self.prepare_survival_sync_with_hurt(uuid, session, None)
    }

    /// 生成生存状态同步帧。`hurt_sound` 为 `Some` 时按调用方给定的受伤音效（如
    /// `DamageEffects.sound()`）且即使伤害被吸收/生命未变也播放；`None` 时仅在本次同步
    /// 检测到生命值下降且未死亡时回退 `entity.player.hurt`（覆盖摔落/溺水/中毒等路径）。
    /// 致命伤害只播放 `entity.player.death`，不重复播放受伤音效。
    pub(super) fn prepare_survival_sync_with_hurt(
        &self,
        uuid: &Uuid,
        session: &mut PlayerSession,
        hurt_sound: Option<(&'static str, f32)>,
    ) -> (ReplyFrames, Option<ExternalEvent>) {
        let mut out = Vec::new();
        let mut death_event = None;
        let previous_health = session.last_health_sent.0;
        if session.survival.dead && !session.death_notified {
            session.death_notified = true;
            let keep_inventory = self.rules_snapshot_fast().keep_inventory;
            if !keep_inventory
                && (session.inventory.slots.iter().any(|stack| !stack.is_empty())
                    || !session.inventory.cursor.is_empty())
            {
                session.inventory.clear();
                out.extend(Self::inventory_frames(&session.inventory));
            }
            let name = if session.username.is_empty() {
                "Player"
            } else {
                session.username.as_str()
            };
            let entity_id = self.player_entity_id(uuid);
            let message = format!("{name} died");
            out.push((
                PACKET_PLAYER_COMBAT_KILL,
                player_combat_kill_payload(entity_id, &message),
            ));
            Self::system_msg(&mut out, &format!("{name} died"));
            // 原版 ServerPlayer.die：send PlayerCombatKill + broadcastEntityEvent(this, 3)，
            // 客户端据此播放死亡动画/死亡音效与死亡界面（set_health 0 随下方同步下发）。
            out.push((
                PACKET_GAME_EVENT,
                game_event_payload(3, session.game_mode.as_u8() as f32),
            ));
            out.push((
                PACKET_ENTITY_EVENT,
                entity_event_payload(
                    entity_id,
                    super::combat::ENTITY_EVENT_DEATH,
                ),
            ));
            out.push(crate::entity_sounds::player_death_sound_frame(
                session.position,
                self.world_tick.load(Ordering::Relaxed) as i64,
            ));
            if external_bridge::has_sink() {
                death_event = Some(ExternalEvent::PlayerDeath {
                    player: self.external_player_snapshot(uuid, session),
                    cause: "unknown".to_string(),
                });
            }
        }
        if !session.survival.dead {
            let sound = hurt_sound.or_else(|| {
                (session.survival.health < previous_health).then_some((
                    crate::entity_sounds::player_hurt_sound(
                        super::combat::DAMAGE_TYPE_GENERIC,
                    ),
                    1.0,
                ))
            });
            if let Some((name, pitch)) = sound {
                out.push(crate::sound::sound_frame(
                    name,
                    crate::entity_sounds::SOURCE_PLAYERS,
                    session.position,
                    1.0,
                    pitch,
                    self.world_tick.load(Ordering::Relaxed) as i64,
                ));
            }
        }
        if session.health_changed() {
            let (health, food, saturation) = session.survival.snapshot();
            out.push((
                PACKET_SET_HEALTH,
                set_health_payload_values(health, food, saturation),
            ));
            session.last_health_sent = (health, food, saturation);
        }
        (out, death_event)
    }

    pub(super) fn inventory_frames(inventory: &Inventory) -> ReplyFrames {
        vec![
            (
                PACKET_CONTAINER_SET_CONTENT,
                container_set_content_payload(&inventory.slots),
            ),
            (
                PACKET_SET_CURSOR_ITEM,
                set_cursor_item_payload(&inventory.cursor),
            ),
        ]
    }

}
