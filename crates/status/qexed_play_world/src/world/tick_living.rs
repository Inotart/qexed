//! 天气/火焰/自然生成/掉落/投射物/经验球/TNT/生物 AI tick（`PlayWorld` 分片实现，零行为变更）。

use super::*;

impl PlayWorld {
    pub(super) fn weather_event_frames(events: &[i32]) -> ReplyFrames {
        events
            .iter()
            .map(|&event| {
                (
                    PACKET_LEVEL_EVENT,
                    level_event_payload(event, (0, 0, 0), 0, true),
                )
            })
            .collect()
    }

    pub(super) fn emit_weather_events(&self, actor: &Uuid, events: &[i32]) -> ReplyFrames {
        let frames = Self::weather_event_frames(events);
        let mut out = ReplyFrames::new();
        self.broadcast_global_frames(actor, &frames, &mut out);
        out
    }

    /// 玩家入服/切维度/重生时同步当前天气。
    pub fn weather_frames_for(&self) -> ReplyFrames {
        let state = self.weather.lock().unwrap_or_else(|e| e.into_inner());
        Self::weather_event_frames(&weather::current_events(state.kind))
    }

    /// 设置天气与持续时间，向全部在线玩家广播 `level_event`。
    pub fn set_weather_for(
        &self,
        actor: &Uuid,
        kind: weather::Weather,
        duration_ticks: Option<u64>,
    ) -> ReplyFrames {
        let events = {
            let mut state = self.weather.lock().unwrap_or_else(|e| e.into_inner());
            state.set(kind, duration_ticks)
        };
        self.emit_weather_events(actor, &events)
    }

    /// 推进天气（到期与 `doWeatherCycle` 自然周期），同一 tick 只推进一次。
    pub fn tick_weather_for(&self, actor: &Uuid, tick: u64) -> ReplyFrames {
        if self.last_weather_tick.swap(tick, Ordering::Relaxed) == tick {
            return Vec::new();
        }
        let do_cycle = self
            .rules
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .do_weather_cycle;
        let events = {
            let mut state = self.weather.lock().unwrap_or_else(|e| e.into_inner());
            state.tick(tick, do_cycle, self.seed)
        };
        self.emit_weather_events(actor, &events)
    }

    /// 推进活跃火焰（age 递增、支撑/雨天熄灭、向邻近可燃方块蔓延）。
    pub fn tick_fires_for(&self, actor: &Uuid, tick: u64) -> ReplyFrames {
        self.tick_fires_for_bucket(actor, tick, None)
    }

    pub(super) fn tick_fires_for_bucket(
        &self,
        actor: &Uuid,
        tick: u64,
        buckets: Option<Vec<usize>>,
    ) -> ReplyFrames {
        let buckets: Vec<usize> = buckets
            .unwrap_or_else(|| (0..TICK_BUCKETS).collect())
            .into_iter()
            .filter(|&b| self.last_fire_tick[b].swap(tick, Ordering::Relaxed) != tick)
            .collect();
        if buckets.is_empty() {
            return Vec::new();
        }
        let (random_tick_speed, raining, seed) = {
            let rules = self.rules.lock().unwrap_or_else(|e| e.into_inner());
            let weather = self.weather.lock().unwrap_or_else(|e| e.into_inner());
            (
                rules.random_tick_speed,
                weather.kind != weather::Weather::Clear,
                self.seed,
            )
        };
        let interval = fire::interval_for(random_tick_speed);
        if !tick.is_multiple_of(interval) {
            return Vec::new();
        }
        let positions: Vec<(String, i32, i32, i32)> = {
            let fires = self.fires.lock().unwrap_or_else(|e| e.into_inner());
            fires.iter().cloned().collect()
        };
        let mut frames = ReplyFrames::new();
        let mut broadcast = ReplyFrames::new();
        for (dim, x, y, z) in positions {
            if !buckets.contains(&region_tick_bucket(&dim, x, z)) {
                continue;
            }
            let Some(state) = self.get_block_in(&dim, x, y, z) else {
                self.fires
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&(dim.clone(), x, y, z));
                continue;
            };
            let Some(name) = self.registry.block_state_name(state) else {
                continue;
            };
            let Some(age) = fire::fire_age(name) else {
                self.fires
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&(dim.clone(), x, y, z));
                continue;
            };
            let support = self
                .get_block_in(&dim, x, y - 1, z)
                .and_then(|id| self.registry.block_state_name(id))
                .is_some_and(fire::is_flammable);
            let covered = self
                .get_block_in(&dim, x, y + 1, z)
                .and_then(|id| self.registry.block_state_name(id))
                .is_some_and(|above| !fire::is_air(above));
            if !support || age >= fire::FIRE_AGE_MAX || (raining && !covered) {
                if self
                    .set_block_in(&dim, x, y, z, u32::from(AIR_STATE_ID))
                    .is_some()
                {
                    let frame = (
                        PACKET_BLOCK_UPDATE,
                        block_update_payload((x, y, z), u32::from(AIR_STATE_ID)),
                    );
                    frames.push(frame.clone());
                    broadcast.push(frame);
                }
                continue;
            }
            let roll = fire::roll(tick, seed, x, y, z);
            let next_age = if roll < 334 { age + 1 } else { age };
            let neighbors: Vec<bool> = fire::SPREAD_OFFSETS
                .iter()
                .map(|(dx, dy, dz, _)| {
                    self.get_block_in(&dim, x + dx, y + dy, z + dz)
                        .and_then(|id| self.registry.block_state_name(id))
                        .is_some_and(fire::is_flammable)
                })
                .collect();
            let next_state = fire::fire_state_id(
                self.registry,
                next_age,
                neighbors[0],
                neighbors[2],
                neighbors[3],
                neighbors[4],
                neighbors[1],
            );
            if let Some(next_state) = next_state
                && next_state != state
                && self.set_block_in(&dim, x, y, z, next_state).is_some()
            {
                let frame = (PACKET_BLOCK_UPDATE, block_update_payload((x, y, z), next_state));
                frames.push(frame.clone());
                broadcast.push(frame);
            }
            if roll >= 250 {
                continue;
            }
            for (dx, dy, dz, _) in fire::SPREAD_OFFSETS {
                let (nx, ny, nz) = (x + dx, y + dy, z + dz);
                let flammable = self
                    .get_block_in(&dim, nx, ny, nz)
                    .and_then(|id| self.registry.block_state_name(id))
                    .is_some_and(fire::is_flammable);
                if !flammable || !self.player_can_place(&dim, nx, ny + 1, nz) {
                    continue;
                }
                let (sx, sy, sz) = (nx, ny + 1, nz);
                let air = self
                    .get_block_in(&dim, sx, sy, sz)
                    .and_then(|id| self.registry.block_state_name(id))
                    .is_some_and(fire::is_air);
                if air
                    && fire::roll(tick, seed, sx, sy, sz) < 334
                    && let Some(fire_state) =
                        fire::fire_state_id(self.registry, 0, false, false, false, false, false)
                    && self.set_block_in(&dim, sx, sy, sz, fire_state).is_some()
                {
                    let frame = (
                        PACKET_BLOCK_UPDATE,
                        block_update_payload((sx, sy, sz), fire_state),
                    );
                    frames.push(frame.clone());
                    broadcast.push(frame);
                    break;
                }
            }
        }
        self.broadcast_near_actor(actor, &broadcast);
        frames
    }

    /// 每 `SPAWN_INTERVAL_TICKS` 在主世界按区域桶尝试自然生成生物，向同维度玩家广播 `add_entity`。
    pub fn tick_natural_spawns_for(&self, actor: &Uuid, tick: u64) -> ReplyFrames {
        if !tick.is_multiple_of(spawning::SPAWN_INTERVAL_TICKS)
            || tick == 0
            || self.natural_mobs.last_spawn_tick() == tick
        {
            return Vec::new();
        }
        self.natural_mobs.set_last_spawn_tick(tick);
        let (rules, raining) = {
            let rules = self.rules_snapshot();
            let weather = self
                .weather
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            (rules, spawning::is_raining(weather.kind))
        };
        let chunks = self.all_chunk_coords();
        let mut frames = ReplyFrames::new();
        for bucket in 0..TICK_BUCKETS {
            if self.natural_mobs.count_in_bucket(bucket) >= spawning::MAX_MOBS_PER_BUCKET {
                continue;
            }
            let bucket_chunks: Vec<(i32, i32)> = chunks
                .iter()
                .filter(|(dim, cx, cz)| {
                    dim == OVERWORLD && region_tick_bucket(dim, *cx, *cz) == bucket
                })
                .map(|(_, cx, cz)| (*cx, *cz))
                .collect();
            if bucket_chunks.is_empty() {
                continue;
            }
            let hostile_roll = spawning::roll(tick, self.seed, bucket, 11) % 100;
            let hostile = hostile_roll < 45;
            if !spawning::spawn_allowed(hostile, tick, raining, &rules) {
                continue;
            }
            let pick = spawning::roll(tick, self.seed, bucket, 23) % bucket_chunks.len() as u64;
            let (cx, cz) = &bucket_chunks[pick as usize];
            let x = (*cx * 16 + 2 + (spawning::roll(tick, self.seed, bucket, 31) % 12) as i32) as f64 + 0.5;
            let z = (*cz * 16 + 2 + (spawning::roll(tick, self.seed, bucket, 47) % 12) as i32) as f64 + 0.5;
            let bx = x.floor() as i32;
            let bz = z.floor() as i32;
            let start_y = self.spawn_y_in(OVERWORLD, bx, bz);
            let mut placed = None;
            for y in (start_y..(start_y + 12).min(crate::codec::MIN_Y + crate::codec::CHUNK_HEIGHT - 3))
                .rev()
            {
                let support = self.get_block_in(OVERWORLD, bx, y - 1, bz);
                let above = self.get_block_in(OVERWORLD, bx, y, bz);
                let head = self.get_block_in(OVERWORLD, bx, y + 1, bz);
                let name = |id: Option<u32>| id.and_then(|v| self.registry.block_state_name(v));
                if spawning::is_spawn_position_valid(
                    self.registry,
                    name(support),
                    name(above),
                    name(head),
                    hostile,
                ) {
                    placed = Some(y);
                    break;
                }
            }
            let Some(y) = placed else {
                continue;
            };
            if !self.player_can_place(OVERWORLD, bx, y, bz) {
                continue;
            }
            let Some((entity_type, hostile, max_health)) =
                spawning::pick_mob_kind(tick, self.seed, bucket, hostile)
            else {
                continue;
            };
            let entity_id = self.natural_mobs.allocate_id();
            let yaw = (spawning::roll(tick, self.seed, bucket, 59) % 360) as f32;
            let mob = spawning::NaturalMob {
                entity_id,
                uuid: spawning::NaturalMobStore::stable_uuid(entity_id),
                dimension: OVERWORLD.to_string(),
                entity_type,
                hostile,
                x,
                y: y as f64,
                z,
                yaw,
                pitch: 0.0,
                health: max_health,
                max_health,
                bucket,
            };
            let spawn_frames = mob.spawn_frames();
            self.natural_mobs.insert(mob);
            self.broadcast_global_frames(actor, &spawn_frames, &mut frames);
        }
        frames
    }

    /// 推进物理掉落物实体：重力下落与冷却后玩家拾取。
    pub fn tick_dropped_items_for(&self, actor: &Uuid, tick: u64) -> ReplyFrames {
        if self.last_drop_tick.swap(tick, Ordering::Relaxed) == tick {
            return Vec::new();
        }
        let snapshots = self.dropped_items.snapshot();
        if snapshots.is_empty() {
            return Vec::new();
        }
        let mut frames = ReplyFrames::new();
        let mut broadcast = ReplyFrames::new();
        for mut drop in snapshots {
            drop.age_ticks = drop.age_ticks.saturating_add(1);
            let bx = drop.x.floor() as i32;
            let bz = drop.z.floor() as i32;
            let below_y = drop.y.floor() as i32 - 1;
            let solid = self
                .get_block_in(&drop.dimension, bx, below_y, bz)
                .and_then(|id| self.registry.block_state_name(id))
                .is_some_and(|name| {
                    !matches!(name.split('[').next().unwrap_or(name), "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
                        && crate::fluid::fluid_at(name).is_none()
                });
            if solid {
                let rest_y = below_y as f64 + 1.5;
                if (drop.y - rest_y).abs() > 0.001 {
                    drop.y = rest_y;
                    drop.on_ground = true;
                    let tp = (
                        PACKET_TELEPORT_ENTITY,
                        teleport_entity_payload(
                            drop.entity_id,
                            drop.x,
                            drop.y,
                            drop.z,
                            0.0,
                            0.0,
                            true,
                        ),
                    );
                    frames.push(tp.clone());
                    broadcast.push(tp);
                } else {
                    drop.on_ground = true;
                }
            } else {
                drop.y -= drops::GRAVITY_PER_TICK;
                let tp = (
                    PACKET_TELEPORT_ENTITY,
                    teleport_entity_payload(
                        drop.entity_id,
                        drop.x,
                        drop.y,
                        drop.z,
                        0.0,
                        0.0,
                        false,
                    ),
                );
                frames.push(tp.clone());
                broadcast.push(tp);
            }
            let picker = if drop.age_ticks >= drops::PICKUP_DELAY_TICKS {
                self.players
                    .fold_shards(None::<(f64, f64, Uuid)>, |best, players| {
                        let candidate = players
                            .iter()
                            .filter(|(_, session)| {
                                session.dimension == drop.dimension && !session.survival.dead
                            })
                            .map(|(id, session)| {
                                let dx = session.position.0 - drop.x;
                                let dz = session.position.2 - drop.z;
                                (dx * dx + dz * dz, (session.position.1 - drop.y).abs(), *id)
                            })
                            .filter(|(d2, dy, _)| {
                                *d2 <= drops::PICKUP_RADIUS.powi(2) && *dy <= 2.0
                            })
                            .min_by(|a, b| a.0.total_cmp(&b.0));
                        match (best, candidate) {
                            (Some(a), Some(b)) => Some(if b.0 < a.0 { b } else { a }),
                            (a, b) => a.or(b),
                        }
                    })
                    .map(|(_, _, id)| id)
            } else {
                None
            };
            if let Some(picker_uuid) = picker {
                self.dropped_items.remove(&drop.dimension, drop.entity_id);
                let mut players = self.players.lock_shard(&picker_uuid);
                if let Some(session) = players.get_mut(&picker_uuid) {
                    session.inventory.add_item(drop.stack.item, drop.stack.count);
                    let inv = Self::inventory_frames(&session.inventory);
                    self.deliver_to_player(actor, &picker_uuid, &inv, &mut frames);
                }
                let rem = vec![(
                    PACKET_REMOVE_ENTITIES,
                    remove_entities_payload(&[drop.entity_id]),
                )];
                frames.extend(rem.iter().cloned());
                broadcast.extend(rem);
            } else {
                self.dropped_items.insert(drop);
            }
        }
        self.broadcast_near_actor(actor, &broadcast);
        frames
    }

    /// 推进投射物弹道：重力、地形碰撞、命中生物/玩家与末影珍珠传送。
    pub fn tick_projectiles_for(&self, actor: &Uuid, tick: u64) -> ReplyFrames {
        if self.last_projectile_tick.swap(tick, Ordering::Relaxed) == tick {
            return Vec::new();
        }
        let snapshots = self.projectiles.snapshot();
        if snapshots.is_empty() {
            return Vec::new();
        }
        let mut frames = ReplyFrames::new();
        let mut broadcast = ReplyFrames::new();
        let mut player_hits: Vec<(Uuid, f32)> = Vec::new();
        for mut p in snapshots {
            // 不可见非关键投掷物剔除：雪球/鸡蛋飞经未加载（未存档）区块且 64 格内无玩家可见时，
            // 直接删除，避免为不可见区域生成完整区块、执行碰撞查询与广播实体帧。
            if matches!(p.kind, ProjectileKind::Snowball | ProjectileKind::Egg) {
                let pcx = p.x.floor() as i32;
                let pcz = p.z.floor() as i32;
                let loaded = self
                    .chunk_arc(&p.dimension, pcx.div_euclid(16), pcz.div_euclid(16))
                    .is_some();
                if !loaded {
                    let visible = self.players.fold_shards(false, |found, map| {
                        found || map.values().any(|session| {
                            session.dimension == p.dimension
                                && (session.center.0 - pcx.div_euclid(16)).abs()
                                    <= PLAYER_TRACKING_CHUNKS
                                && (session.center.1 - pcz.div_euclid(16)).abs()
                                    <= PLAYER_TRACKING_CHUNKS
                        })
                    });
                    if !visible {
                        self.projectiles.remove(&p.dimension, p.entity_id);
                        continue;
                    }
                }
            }
            let alive = p.step();
            let bx = p.x.floor() as i32;
            let by = p.y.floor() as i32;
            let bz = p.z.floor() as i32;
            let solid = self
                .collision_block(&p.dimension, bx, by, bz)
                .and_then(|id| self.registry.block_state_name(id))
                .is_some_and(|name| {
                    !matches!(name.split('[').next().unwrap_or(name), "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
                });
            let hit_mob = if solid || !alive {
                None
            } else {
                self.natural_mobs.snapshot_all().into_iter().find(|mob| {
                    mob.dimension == p.dimension
                        && mob.entity_id != p.entity_id
                        && (mob.x - p.x).powi(2) + (mob.y + 0.9 - p.y).powi(2)
                            + (mob.z - p.z).powi(2)
                            <= 1.44
                })
            };
            let hit_player = if solid || !alive || hit_mob.is_some() {
                None
            } else {
                let pvp = self.rules_snapshot().pvp;
                if !pvp {
                    None
                } else {
                    self.players.fold_shards(None, |found, players| {
                        found.or_else(|| {
                            players
                                .iter()
                                .filter(|(id, s)| {
                                    **id != p.owner
                                        && s.dimension == p.dimension
                                        && !s.survival.dead
                                        && (s.position.0 - p.x).powi(2)
                                            + (s.position.1 + 1.0 - p.y).powi(2)
                                            + (s.position.2 - p.z).powi(2)
                                            <= 2.25
                                })
                                .map(|(id, _)| *id)
                                .next()
                        })
                    })
                }
            };
            let impact = !alive || solid || hit_mob.is_some() || hit_player.is_some();
            if impact {
                self.projectiles.remove(&p.dimension, p.entity_id);
                let rem = vec![(
                    PACKET_REMOVE_ENTITIES,
                    remove_entities_payload(&[p.entity_id]),
                )];
                frames.extend(rem.iter().cloned());
                broadcast.extend(rem);
                if p.kind == ProjectileKind::EnderPearl {
                    let (tx, ty, tz) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
                    let ground_y = self.spawn_y_in(&p.dimension, tx, tz);
                    let safe_y = if ty <= ground_y { ground_y } else { ty + 1 };
                    self.teleport_for(&p.owner, tx as f64 + 0.5, safe_y as f64, tz as f64 + 0.5);
                    let mut players = self.players.lock_shard(&p.owner);
                    if let Some(session) = players.get_mut(&p.owner) {
                        session.survival.damage(5.0);
                    }
                }
                if let Some(mut mob) = hit_mob {
                    let damage = p.kind.damage();
                    if damage > 0.0 {
                        mob.health -= damage;
                        if mob.health <= 0.0 {
                            self.natural_mobs.remove(&mob.dimension, mob.entity_id);
                            let rem_mob = vec![(
                                PACKET_REMOVE_ENTITIES,
                                remove_entities_payload(&[mob.entity_id]),
                            )];
                            frames.extend(rem_mob.iter().cloned());
                            broadcast.extend(rem_mob);
                            if let Some((drop, xp)) = spawning::mob_drop(
                                self.registry,
                                mob.entity_type,
                                tick,
                                self.seed,
                            ) {
                                {
                                    let mut players =
                                        self.players.lock_shard(&p.owner);
                                    if let Some(session) = players.get_mut(&p.owner) {
                                        session.inventory.add_item(drop.item, drop.count);
                                        let inv = Self::inventory_frames(&session.inventory);
                                        self.deliver_to_player(actor, &p.owner, &inv, &mut frames);
                                    }
                                }
                                self.spawn_xp_orb_for(
                                    &p.owner,
                                    &mob.dimension,
                                    mob.x,
                                    mob.y,
                                    mob.z,
                                    xp,
                                    &mut frames,
                                );
                            }
                        } else {
                            self.natural_mobs.insert(mob.clone());
                            let hp = (
                                PACKET_SET_ENTITY_DATA,
                                entity_health_payload(mob.entity_id, mob.health),
                            );
                            frames.push(hp.clone());
                            broadcast.push(hp);
                        }
                    }
                }
                if let Some(target_uuid) = hit_player {
                    player_hits.push((target_uuid, p.kind.damage()));
                }
            } else {
                self.projectiles.insert(p.clone());
                let tp = (
                    PACKET_TELEPORT_ENTITY,
                    teleport_entity_payload(p.entity_id, p.x, p.y, p.z, 0.0, 0.0, false),
                );
                frames.push(tp.clone());
                broadcast.push(tp);
            }
        }
        for (uuid, damage) in player_hits {
            let (sync, death) = {
                let mut players = self.players.lock_shard(&uuid);
                let Some(session) = players.get_mut(&uuid) else {
                    continue;
                };
                if session.survival.dead {
                    continue;
                }
                session.survival.damage(damage);
                self.prepare_survival_sync(&uuid, session)
            };
            let mut others = sync.clone();
            others.retain(|(name, _)| {
                *name != PACKET_SET_HEALTH && *name != PACKET_CONTAINER_SET_CONTENT
            });
            self.broadcast_except(&uuid, &others);
            self.deliver_to_player(actor, &uuid, &sync, &mut frames);
            self.apply_death_event(&uuid, death, &mut frames);
        }
        self.broadcast_near_actor(actor, &broadcast);
        frames
    }

    /// 在击杀位置生成经验球实体（替代直接加经验），并广播给同维度玩家。
    pub(super) fn spawn_xp_orb_for(
        &self,
        actor: &Uuid,
        dimension: &str,
        x: f64,
        y: f64,
        z: f64,
        amount: i32,
        out: &mut ReplyFrames,
    ) {
        if amount <= 0 {
            return;
        }
        let entity_id = self.xp_orbs.allocate_id();
        let orb = orbs::XpOrb {
            entity_id,
            uuid: OrbStore::stable_uuid(entity_id),
            dimension: dimension.to_string(),
            amount,
            x: x + 0.5,
            y: y + 0.8,
            z: z + 0.5,
            age_ticks: 0,
        };
        let spawn = orb.spawn_frames();
        self.xp_orbs.insert(orb);
        out.extend(spawn.iter().cloned());
        self.broadcast_except_in(actor, Some(dimension), &spawn);
    }

    /// 推进 TNT 引信并在到期时按球形半径破坏方块、伤害生物与玩家。
    pub fn tick_tnt_fuses_for(&self, actor: &Uuid, tick: u64) -> ReplyFrames {
        if self.last_tnt_tick.swap(tick, Ordering::Relaxed) == tick {
            return Vec::new();
        }
        let pending: Vec<((String, i32, i32, i32), bool)> = {
            let mut fuses = self
                .tnt_fuses
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let keys: Vec<_> = fuses.keys().cloned().collect();
            keys.into_iter()
                .filter_map(|key| {
                    let left = fuses.get_mut(&key)?;
                    *left = left.saturating_sub(1);
                    let detonate = *left == 0;
                    if detonate {
                        fuses.remove(&key);
                    }
                    Some((key, detonate))
                })
                .collect()
        };
        if pending.is_empty() {
            return Vec::new();
        }
        let mut frames = ReplyFrames::new();
        let mut broadcast = ReplyFrames::new();
        let mut player_damage: Vec<(Uuid, f32)> = Vec::new();
        for ((dim, x, y, z), detonate) in pending {
            if !detonate {
                continue;
            }
            let air = u32::from(AIR_STATE_ID);
            if self.set_block_in(&dim, x, y, z, air).is_some() {
                let f = (PACKET_BLOCK_UPDATE, block_update_payload((x, y, z), air));
                frames.push(f.clone());
                broadcast.push(f);
            }
            for (dx, dy, dz) in explosions::blast_offsets(explosions::EXPLOSION_RADIUS) {
                if dx == 0 && dy == 0 && dz == 0 {
                    continue;
                }
                let (bx, by, bz) = (x + dx, y + dy, z + dz);
                if !self.player_can_break(&dim, bx, by, bz) {
                    continue;
                }
                let Some(state) = self.get_block_in(&dim, bx, by, bz) else {
                    continue;
                };
                if explosions::is_blast_resistant(self.registry, state) {
                    continue;
                }
                let dist = (dx * dx + dy * dy + dz * dz) as f64;
                // 距中心太近或抗性方块保留一定概率（简单确定性遮蔽）。
                if explosions::explosion_damage(
                    dist.sqrt(),
                    explosions::EXPLOSION_RADIUS,
                ) <= 0.0
                {
                    continue;
                }
                if self.set_block_in(&dim, bx, by, bz, air).is_some() {
                    let f = (PACKET_BLOCK_UPDATE, block_update_payload((bx, by, bz), air));
                    frames.push(f.clone());
                    broadcast.push(f);
                }
            }
            for mut mob in self.natural_mobs.snapshot_all() {
                if mob.dimension != dim {
                    continue;
                }
                let dist = ((mob.x - x as f64).powi(2)
                    + (mob.y - y as f64).powi(2)
                    + (mob.z - z as f64).powi(2))
                .sqrt();
                let dmg = explosions::explosion_damage(dist, explosions::EXPLOSION_RADIUS + 1.0);
                if dmg <= 0.0 {
                    continue;
                }
                mob.health -= dmg;
                if mob.health <= 0.0 {
                    self.natural_mobs.remove(&mob.dimension, mob.entity_id);
                    let rem = vec![(
                        PACKET_REMOVE_ENTITIES,
                        remove_entities_payload(&[mob.entity_id]),
                    )];
                    frames.extend(rem.iter().cloned());
                    broadcast.extend(rem);
                    if let Some((drop, xp)) =
                        spawning::mob_drop(self.registry, mob.entity_type, tick, self.seed)
                    {
                        self.spawn_xp_orb_for(actor, &dim, mob.x, mob.y, mob.z, xp, &mut frames);
                        let mut players = self.players.lock_shard(actor);
                        if let Some(session) = players.get_mut(actor) {
                            session.inventory.add_item(drop.item, drop.count);
                        }
                    }
                } else {
                    self.natural_mobs.insert(mob.clone());
                    let hp = (
                        PACKET_SET_ENTITY_DATA,
                        entity_health_payload(mob.entity_id, mob.health),
                    );
                    frames.push(hp.clone());
                    broadcast.push(hp);
                }
            }
            player_damage = self.players.fold_shards(player_damage, |mut out, players| {
                for (id, session) in players.iter() {
                    if session.dimension != dim || session.survival.dead {
                        continue;
                    }
                    let dist = ((session.position.0 - x as f64).powi(2)
                        + (session.position.1 - y as f64).powi(2)
                        + (session.position.2 - z as f64).powi(2))
                    .sqrt();
                    let dmg = explosions::explosion_damage(dist, explosions::EXPLOSION_RADIUS + 1.0);
                    if dmg > 0.0 {
                        out.push((*id, dmg));
                    }
                }
                out
            });
        }
        for (uuid, damage) in player_damage {
            let (sync, death) = {
                let mut players = self.players.lock_shard(&uuid);
                let Some(session) = players.get_mut(&uuid) else {
                    continue;
                };
                if session.survival.dead {
                    continue;
                }
                session.survival.damage(damage);
                self.prepare_survival_sync(&uuid, session)
            };
            let mut others = sync.clone();
            others.retain(|(name, _)| {
                *name != PACKET_SET_HEALTH && *name != PACKET_CONTAINER_SET_CONTENT
            });
            self.broadcast_except(&uuid, &others);
            self.deliver_to_player(actor, &uuid, &sync, &mut frames);
            self.apply_death_event(&uuid, death, &mut frames);
        }
        self.broadcast_near_actor(actor, &broadcast);
        frames
    }

    /// 推进经验球重力、玩家吸附与拾取结算。
    pub fn tick_xp_orbs_for(&self, actor: &Uuid, tick: u64) -> ReplyFrames {
        if self.last_orb_tick.swap(tick, Ordering::Relaxed) == tick {
            return Vec::new();
        }
        let snapshots = self.xp_orbs.snapshot();
        if snapshots.is_empty() {
            return Vec::new();
        }
        let mut frames = ReplyFrames::new();
        let mut broadcast = ReplyFrames::new();
        for mut orb in snapshots {
            orb.age_ticks = orb.age_ticks.saturating_add(1);
            let bx = orb.x.floor() as i32;
            let bz = orb.z.floor() as i32;
            let below = orb.y.floor() as i32 - 1;
            let solid = self
                .get_block_in(&orb.dimension, bx, below, bz)
                .and_then(|id| self.registry.block_state_name(id))
                .is_some_and(|name| {
                    !matches!(name.split('[').next().unwrap_or(name), "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
                        && crate::fluid::fluid_at(name).is_none()
                });
            if solid {
                let rest = below as f64 + 1.3;
                if (orb.y - rest).abs() > 0.001 {
                    orb.y = rest;
                    let tp = (
                        PACKET_TELEPORT_ENTITY,
                        teleport_entity_payload(orb.entity_id, orb.x, orb.y, orb.z, 0.0, 0.0, true),
                    );
                    frames.push(tp.clone());
                    broadcast.push(tp);
                }
            } else {
                orb.y -= orbs::GRAVITY_PER_TICK;
                let tp = (
                    PACKET_TELEPORT_ENTITY,
                    teleport_entity_payload(orb.entity_id, orb.x, orb.y, orb.z, 0.0, 0.0, false),
                );
                frames.push(tp.clone());
                broadcast.push(tp);
            }
            let owner = if orb.age_ticks >= orbs::PICKUP_DELAY_TICKS {
                self.players
                    .fold_shards(None::<(f64, f64, Uuid)>, |best, players| {
                        let candidate = players
                            .iter()
                            .filter(|(_, s)| s.dimension == orb.dimension && !s.survival.dead)
                            .map(|(id, s)| {
                                let dx = s.position.0 - orb.x;
                                let dz = s.position.2 - orb.z;
                                (dx * dx + dz * dz, (s.position.1 - orb.y).abs(), *id)
                            })
                            .filter(|(d2, dy, _)| {
                                *d2 <= orbs::PICKUP_RADIUS.powi(2) && *dy <= 2.0
                            })
                            .min_by(|a, b| a.0.total_cmp(&b.0));
                        match (best, candidate) {
                            (Some(a), Some(b)) => Some(if b.0 < a.0 { b } else { a }),
                            (a, b) => a.or(b),
                        }
                    })
                    .map(|(_, _, id)| id)
            } else {
                None
            };
            if let Some(picker) = owner {
                self.xp_orbs.remove(&orb.dimension, orb.entity_id);
                let mut players = self.players.lock_shard(&picker);
                if let Some(session) = players.get_mut(&picker) {
                    let total = xp_total_for_level_progress(session.xp_level, session.xp_progress)
                        + orb.amount;
                    let (progress, level, total) = xp_state_for_total(total);
                    session.xp_progress = progress;
                    session.xp_level = level;
                    session.xp_total = total;
                    session.last_xp_sent = (progress, level, total);
                    let xp = (
                        PACKET_SET_EXPERIENCE,
                        set_experience_payload(progress, level, total),
                    );
                    frames.push(xp.clone());
                    self.deliver_to_player(actor, &picker, &vec![xp], &mut frames);
                }
                let rem = vec![(
                    PACKET_REMOVE_ENTITIES,
                    remove_entities_payload(&[orb.entity_id]),
                )];
                frames.extend(rem.iter().cloned());
                broadcast.extend(rem);
            } else {
                // 3 格内吸附靠近玩家。
                {
                    if let Some((dx, dz)) = self.players.fold_shards(None, |found, players| {
                        found.or_else(|| {
                            players
                                .values()
                                .filter(|s| s.dimension == orb.dimension && !s.survival.dead)
                                .map(|s| (s.position.0 - orb.x, s.position.2 - orb.z))
                                .find(|(dx, dz)| {
                                    dx * dx + dz * dz <= orbs::ATTRACT_RADIUS.powi(2)
                                })
                        })
                    }) {
                        let dist = dx.hypot(dz).max(0.001);
                        orb.x += dx * 0.08 / dist;
                        orb.z += dz * 0.08 / dist;
                        let tp = (
                            PACKET_TELEPORT_ENTITY,
                            teleport_entity_payload(
                                orb.entity_id,
                                orb.x,
                                orb.y,
                                orb.z,
                                0.0,
                                0.0,
                                true,
                            ),
                        );
                        frames.push(tp.clone());
                        broadcast.push(tp);
                    }
                }
                self.xp_orbs.insert(orb);
            }
        }
        self.broadcast_near_actor(actor, &broadcast);
        frames
    }

    /// 按 Folia 区域桶推进自然生物 AI：敌对追击/攻击玩家、被动游荡、白天灼烧。
    pub fn tick_natural_mob_ai_for(
        &self,
        actor: &Uuid,
        tick: u64,
        buckets: Option<Vec<usize>>,
    ) -> ReplyFrames {
        if !tick.is_multiple_of(20) {
            return Vec::new();
        }
        let bucket_list = buckets.unwrap_or_else(|| (0..TICK_BUCKETS).collect());
        let (daytime, do_daylight_cycle, raining) = {
            let rules = self.rules_snapshot();
            let weather = self.weather.lock().unwrap_or_else(|e| e.into_inner());
            (
                spawning::is_daytime(tick),
                rules.do_daylight_cycle,
                spawning::is_raining(weather.kind),
            )
        };
        let mut frames = ReplyFrames::new();
        let mut broadcast = ReplyFrames::new();
        let mut player_damage: Vec<(Uuid, f32)> = Vec::new();
        for bucket in bucket_list {
            if !self.natural_mobs.claim_ai_tick(bucket, tick) {
                continue;
            }
            for mut mob in self.natural_mobs.snapshot(bucket) {
                let mut remove = false;
                // 白天露天灼烧（下雨与关闭昼夜循环时豁免）。
                if mob.hostile
                    && spawning::burns_in_daylight(mob.entity_type)
                    && daytime
                    && do_daylight_cycle
                    && !raining
                    && mob.y as i32 >= self.spawn_y_in(&mob.dimension, mob.x.floor() as i32, mob.z.floor() as i32) - 1
                {
                    mob.health -= 1.0;
                    if mob.health <= 0.0 {
                        remove = true;
                    }
                }
                let target = if mob.hostile {
                    self.players
                        .fold_shards(None::<(f64, (f64, f64, f64))>, |best, players| {
                            let candidate = players
                                .iter()
                                .filter(|(_, session)| {
                                    session.dimension == mob.dimension && !session.survival.dead
                                })
                                .map(|(_, session)| {
                                    let dx = session.position.0 - mob.x;
                                    let dz = session.position.2 - mob.z;
                                    (dx * dx + dz * dz, session.position)
                                })
                                .filter(|(d2, _)| *d2 <= 24.0 * 24.0)
                                .min_by(|a, b| a.0.total_cmp(&b.0));
                            match (best, candidate) {
                                (Some(a), Some(b)) => Some(if b.0 < a.0 { b } else { a }),
                                (a, b) => a.or(b),
                            }
                        })
                        .map(|(_, pos)| pos)
                } else {
                    None
                };
                let (nx, nz, yaw, attack) = spawning::ai_step(&mob, tick, self.seed, target);
                if attack
                    && let Some((uuid, ..)) = {
                        self.players
                            .fold_shards(None::<(f64, Uuid)>, |best, players| {
                                let candidate = players
                                    .iter()
                                    .filter(|(_, s)| {
                                        s.dimension == mob.dimension && !s.survival.dead
                                    })
                                    .map(|(id, s)| {
                                        let dx = s.position.0 - mob.x;
                                        let dz = s.position.2 - mob.z;
                                        (dx * dx + dz * dz, *id)
                                    })
                                    .filter(|(d2, _)| *d2 <= 2.0 * 2.0)
                                    .min_by(|a, b| a.0.total_cmp(&b.0));
                                match (best, candidate) {
                                    (Some(a), Some(b)) => Some(if b.0 < a.0 { b } else { a }),
                                    (a, b) => a.or(b),
                                }
                            })
                            .map(|(_, id)| (id, (), ()))
                    } {
                        player_damage.push((uuid, spawning::mob_attack_damage(mob.entity_type)));
                    }
                let bx = nx.floor() as i32;
                let bz = nz.floor() as i32;
                let by = mob.y.floor() as i32;
                let moved = (nx - mob.x).abs() > 0.001 || (nz - mob.z).abs() > 0.001;
                if moved
                    && self.player_can_place(&mob.dimension, bx, by, bz)
                    && self
                        .get_block_in(&mob.dimension, bx, by, bz)
                        .and_then(|id| self.registry.block_state_name(id))
                        .is_some_and(|name| crate::fluid::fluid_at(name).is_none())
                    && self.get_block_in(&mob.dimension, bx, by - 1, bz).is_some_and(|id| {
                        self.registry
                            .block_state_name(id)
                            .is_some_and(|name| !crate::fluid::fluid_at(name).is_some())
                    })
                {
                    mob.x = nx;
                    mob.z = nz;
                    mob.yaw = yaw;
                    let tp = (
                        PACKET_TELEPORT_ENTITY,
                        teleport_entity_payload(
                            mob.entity_id,
                            mob.x,
                            mob.y,
                            mob.z,
                            mob.yaw,
                            mob.pitch,
                            true,
                        ),
                    );
                    frames.push(tp.clone());
                    broadcast.push(tp);
                }
                if remove {
                    self.natural_mobs.remove(&mob.dimension, mob.entity_id);
                    let rem = vec![(
                        PACKET_REMOVE_ENTITIES,
                        remove_entities_payload(&[mob.entity_id]),
                    )];
                    frames.extend(rem.iter().cloned());
                    broadcast.extend(rem);
                } else {
                    self.natural_mobs.insert(mob.clone());
                    if mob.health < mob.max_health {
                        let hp = (
                            PACKET_SET_ENTITY_DATA,
                            entity_health_payload(mob.entity_id, mob.health),
                        );
                        frames.push(hp.clone());
                        broadcast.push(hp);
                    }
                }
            }
        }
        for (uuid, damage) in player_damage {
            let (sync, death) = {
                let mut players = self.players.lock_shard(&uuid);
                let Some(session) = players.get_mut(&uuid) else {
                    continue;
                };
                if session.survival.dead {
                    continue;
                }
                session.survival.damage(damage);
                self.prepare_survival_sync(&uuid, session)
            };
            let mut others = sync.clone();
            others.retain(|(name, _)| {
                *name != PACKET_SET_HEALTH && *name != PACKET_CONTAINER_SET_CONTENT
            });
            self.broadcast_except(&uuid, &others);
            self.deliver_to_player(actor, &uuid, &sync, &mut frames);
            self.apply_death_event(&uuid, death, &mut frames);
        }
        self.broadcast_near_actor(actor, &broadcast);
        frames
    }

    /// 当前自然生物的只读快照 `(dimension, entity_id, x, y, z)`，供宿主/压测选择攻击目标。
    pub fn natural_mob_snapshot(&self) -> Vec<(String, i32, f64, f64, f64)> {
        self.natural_mobs
            .snapshot_all()
            .into_iter()
            .map(|mob| (mob.dimension, mob.entity_id, mob.x, mob.y, mob.z))
            .collect()
    }

    /// 按物品名发射投掷物（如 `minecraft:ender_pearl` / `minecraft:snowball`），
    /// 命中后由 `tick_projectiles_for` 执行末影珍珠传送等原版效果。
    pub fn launch_projectile(
        &self,
        owner: &Uuid,
        dimension: &str,
        item_name: &str,
        x: f64,
        y: f64,
        z: f64,
        yaw: f32,
        pitch: f32,
    ) -> ReplyFrames {
        let Some(kind) = crate::projectiles::ProjectileKind::from_item(item_name) else {
            return Vec::new();
        };
        let Some(dim) = crate::dimension::normalize(dimension) else {
            return Vec::new();
        };
        let id = self.projectiles.allocate_id();
        let projectile = crate::projectiles::Projectile::launch(
            id, *owner, &dim, kind, x, y, z, yaw, pitch,
        );
        let frames = projectile.spawn_frames();
        self.projectiles.insert(projectile);
        frames
    }

}
