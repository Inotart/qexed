//! 流体/随机刻/红石/受管实体行为 tick（`PlayWorld` 分片实现，零行为变更）。

use super::*;

impl PlayWorld {
    /// 世界流体推进：每 5 tick 至多处理 64 个排队位置；
    /// 源/流动方块按重力优先、水平 level 衰减扩散，无上游支撑的流动方块消散为空气。
    pub fn tick_fluids_for(&self, actor: &Uuid, tick: u64) -> ReplyFrames {
        let last = self.last_fluid_tick.swap(tick, Ordering::Relaxed);
        if last != u64::MAX && tick.saturating_sub(last) < 5 {
            return Vec::new();
        }
        let batch: Vec<(String, i32, i32, i32)> = {
            let mut queue = self.fluid_queue.lock().unwrap_or_else(|e| e.into_inner());
            let taken: Vec<_> = queue.iter().take(64).cloned().collect();
            for item in &taken {
                queue.remove(item);
            }
            taken
        };
        if batch.is_empty() {
            return Vec::new();
        }
        let air = AIR_STATE_ID as u32;
        let mut out: HashMap<String, ReplyFrames> = HashMap::new();
        for (dimension, x, y, z) in batch {
            let Some(state) = self.get_block_in(&dimension, x, y, z) else {
                continue;
            };
            let Some(name) = self.registry.block_state_name(state) else {
                continue;
            };
            let Some((kind, level)) = fluid::fluid_at(name) else {
                continue;
            };
            let neighbor_states: Vec<(u8, &str)> = fluid::NEIGHBORS
                .into_iter()
                .filter_map(|(dx, dy, dz)| {
                    self.get_block_in(&dimension, x + dx, y + dy, z + dz)
                        .and_then(|id| self.registry.block_state_name(id))
                        .map(|n| (1_u8, n))
                })
                .collect();
            if level > 0 && !fluid::has_flow_support(kind, level, &neighbor_states) {
                if self.set_block_in(&dimension, x, y, z, air).is_some() {
                    out.entry(dimension.clone())
                        .or_default()
                        .push((PACKET_BLOCK_UPDATE, block_update_payload((x, y, z), air)));
                    self.enqueue_fluid(&dimension, x, y, z);
                }
                continue;
            }
            if !tick.is_multiple_of(kind.tick_interval()) {
                continue;
            }
            let below_replaceable = self
                .get_block_in(&dimension, x, y - 1, z)
                .and_then(|id| self.registry.block_state_name(id))
                .is_some_and(|n| fluid::is_replaceable(n, kind));
            for ((dx, dy, dz), new_level) in fluid::flow_targets(kind, level, below_replaceable) {
                let (tx, ty, tz) = (x + dx, y + dy, z + dz);
                let Some(target_state) = self.get_block_in(&dimension, tx, ty, tz) else {
                    continue;
                };
                let Some(target_name) = self.registry.block_state_name(target_state) else {
                    continue;
                };
                if !fluid::is_replaceable(target_name, kind) {
                    continue;
                }
                let Some(new_state) = fluid::fluid_state_id(self.registry, kind, new_level) else {
                    continue;
                };
                if new_state != target_state
                    && self.set_block_in(&dimension, tx, ty, tz, new_state).is_some()
                {
                    out.entry(dimension.clone()).or_default().push((
                        PACKET_BLOCK_UPDATE,
                        block_update_payload((tx, ty, tz), new_state),
                    ));
                    self.enqueue_fluid(&dimension, tx, ty, tz);
                }
            }
        }
        if out.is_empty() {
            return Vec::new();
        }
        let mut delivered = ReplyFrames::new();
        for (dimension, frames) in out {
            self.deliver_frames_in_dimension(actor, &dimension, &frames, &mut delivered);
        }
        delivered
    }

    /// 已加载区块的确定性随机刻：每 tick 最多采样 32 个区块 × `speed` 个水平位置 × 5 个高度，
    /// 命中的未成熟作物按 1/4 概率推进 1 个 age，返回 `block_update` 帧。
    pub fn tick_random_ticks_for(&self, actor: &Uuid, tick: u64) -> ReplyFrames {
        self.tick_random_ticks_for_bucket(actor, tick, None)
    }

    pub(super) fn tick_random_ticks_for_bucket(
        &self,
        actor: &Uuid,
        tick: u64,
        buckets: Option<Vec<usize>>,
    ) -> ReplyFrames {
        let buckets: Vec<usize> = buckets
            .unwrap_or_else(|| (0..TICK_BUCKETS).collect())
            .into_iter()
            .filter(|&b| self.last_random_tick[b].swap(tick, Ordering::Relaxed) != tick)
            .collect();
        if buckets.is_empty() {
            return Vec::new();
        }
        let speed = self.rules_snapshot().random_tick_speed;
        if speed <= 0 {
            return Vec::new();
        }
        let chunks: Vec<(String, i32, i32)> = self
            .all_chunk_entries()
            .into_iter()
            .filter(|(dimension, cx, cz, _)| {
                buckets.contains(&region_tick_bucket(dimension, *cx, *cz))
            })
            .map(|(dimension, cx, cz, _)| (dimension, cx, cz))
            .collect();
        if chunks.is_empty() {
            return Vec::new();
        }
        let chunks_len = chunks.len();
        let offset = (tick as usize).wrapping_mul(7) % chunks_len;
        let chunks: Vec<(String, i32, i32)> = chunks
            .into_iter()
            .cycle()
            .skip(offset)
            .take(32.min(chunks_len))
            .collect();
        let mut out: HashMap<String, ReplyFrames> = HashMap::new();
        for (dimension, cx, cz) in chunks {
            for (index, (x, y, z)) in
                random_ticks::sample_positions(tick, cx, cz, self.seed, speed)
                    .into_iter()
                    .enumerate()
            {
                let Some(state) = self.get_block_in(&dimension, x, y, z) else {
                    continue;
                };
                let Some(name) = self.registry.block_state_name(state) else {
                    continue;
                };
                if random_ticks::crop_max_age(redstone::parse_state_name(name).0).is_none() {
                    continue;
                }
                let roll = random_ticks::pseudo_rand(
                    tick ^ ((x as u64) << 32) ^ ((z as u64) << 16) ^ (index as u64) ^ (self.seed as u64),
                );
                if (roll & 3) != 0 {
                    continue;
                }
                if self.grow_crop_at(&dimension, x, y, z) {
                    out.entry(dimension.clone()).or_default().push((
                        PACKET_BLOCK_UPDATE,
                        block_update_payload((x, y, z), self.get_block_in(&dimension, x, y, z).unwrap()),
                    ));
                }
            }
        }
        if out.is_empty() {
            return Vec::new();
        }
        let mut delivered = ReplyFrames::new();
        for (dimension, frames) in out {
            self.deliver_frames_in_dimension(actor, &dimension, &frames, &mut delivered);
        }
        delivered
    }

    /// 世界每 tick 推进基础红石信号传播：电源 → 红石粉衰减 → 受电方块，
    /// 结果经 `set_block_in` 落盘并广播 `block_update`。每 tick 上限 256 个方块，防震荡。
    pub fn tick_redstone_for(&self, actor: &Uuid, tick: u64) -> ReplyFrames {
        self.world_tick.store(tick, Ordering::Relaxed);
        let due: Vec<(String, i32, i32, i32)> = {
            let mut releases = self.button_releases.lock().unwrap_or_else(|e| e.into_inner());
            let mut due = Vec::new();
            let mut keep = Vec::with_capacity(releases.len());
            for entry in releases.drain(..) {
                if entry.0 <= tick {
                    due.push((entry.1, entry.2, entry.3, entry.4));
                } else {
                    keep.push(entry);
                }
            }
            *releases = keep;
            due
        };
        for (dimension, x, y, z) in due {
            if let Some(state) = self.get_block_in(&dimension, x, y, z)
                && let Some(name) = self.registry.block_state_name(state)
                && let Some(off) = redstone::set_bool_prop(self.registry, name, "powered", false)
            {
                self.set_block_in(&dimension, x, y, z, off);
                self.enqueue_redstone(&dimension, x, y, z);
            }
        }
        let mut out: HashMap<String, ReplyFrames> = HashMap::new();
        let due_repeaters: Vec<(String, i32, i32, i32, bool)> = {
            let mut schedule = self
                .repeater_schedule
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let mut due = Vec::new();
            let mut keep = Vec::with_capacity(schedule.len());
            for entry in schedule.drain(..) {
                if entry.0 <= tick {
                    due.push((entry.1, entry.2, entry.3, entry.4, entry.5));
                } else {
                    keep.push(entry);
                }
            }
            *schedule = keep;
            due
        };
        for (dimension, x, y, z, powered) in due_repeaters {
            if let Some(state) = self.get_block_in(&dimension, x, y, z)
                && let Some(name) = self.registry.block_state_name(state)
                && let Some(next) = redstone::set_bool_prop(self.registry, name, "powered", powered)
                && next != state
                && self.set_block_in(&dimension, x, y, z, next).is_some()
            {
                out.entry(dimension.clone())
                    .or_default()
                    .push((PACKET_BLOCK_UPDATE, block_update_payload((x, y, z), next)));
                self.enqueue_redstone(&dimension, x, y, z);
            }
        }
        let mut processed = 0_usize;
        loop {
            let pos = {
                let mut queue = self.redstone_queue.lock().unwrap_or_else(|e| e.into_inner());
                queue.pop()
            };
            let Some((queue_dimension, x, y, z)) = pos else {
                break;
            };
            if processed >= 256 {
                self.redstone_queue
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .enqueue(&queue_dimension, (x, y, z));
                break;
            }
            processed += 1;
            let dimension = queue_dimension;
            let Some(state) = self.get_block_in(&dimension, x, y, z) else {
                continue;
            };
            let Some(name) = self.registry.block_state_name(state) else {
                continue;
            };
            let (base, props) = redstone::parse_state_name(name);
            // 读取 6 邻域（含上下）的方块状态名与信号强度。
            let mut signals: Vec<(u8, &str)> = Vec::new();
            for (dx, dy, dz) in redstone::NEIGHBORS {
                let Some(neighbor_state) =
                    self.get_block_in(&dimension, x + dx, y + dy, z + dz)
                else {
                    continue;
                };
                let Some(neighbor_name) = self.registry.block_state_name(neighbor_state) else {
                    continue;
                };
                signals.push((redstone::strong_signal(neighbor_name), neighbor_name));
            }
            let max_signal = signals
                .iter()
                .map(|&(power, neighbor_name)| {
                    let (nb_base, _) = redstone::parse_state_name(neighbor_name);
                    if redstone::is_redstone_wire(nb_base) {
                        power.saturating_sub(1)
                    } else {
                        power
                    }
                })
                .max()
                .unwrap_or(0);
            let back_input = |facing: &str| -> u8 {
                let (dx, dy, dz) = redstone::facing_offset(facing);
                self.get_block_in(&dimension, x - dx, y - dy, z - dz)
                    .and_then(|state| self.registry.block_state_name(state))
                    .map(redstone::strong_signal)
                    .unwrap_or(0)
            };
            let next_state = if redstone::is_redstone_wire(base) {
                let current = props
                    .get("power")
                    .and_then(|value| value.parse::<u8>().ok())
                    .unwrap_or(0);
                if current == max_signal {
                    None
                } else {
                    let power = max_signal.to_string();
                    redstone::state_id_with_props(self.registry, name, &[("power", &power)])
                }
            } else if redstone::is_redstone_torch(base) {
                // 火把被相邻强电源（不含红石粉/火把自身反馈）关闭，否则点亮。
                let powered = signals.iter().any(|&(power, neighbor_name)| {
                    let (nb_base, _) = redstone::parse_state_name(neighbor_name);
                    power > 0
                        && !redstone::is_redstone_wire(nb_base)
                        && !redstone::is_redstone_torch(nb_base)
                });
                if (props.get("lit") == Some(&"true")) == powered {
                    redstone::set_bool_prop(self.registry, name, "lit", !powered)
                } else {
                    None
                }
            } else if redstone::is_repeater(base) {
                if props.get("locked") == Some(&"true") {
                    None
                } else {
                    let facing = props.get("facing").copied().unwrap_or("north");
                    let want = back_input(facing) > 0;
                    let current = props.get("powered") == Some(&"true");
                    if current != want {
                        let delay = redstone::repeater_delay(&props) as u64;
                        self.schedule_repeater(
                            &dimension,
                            x,
                            y,
                            z,
                            self.world_tick.load(Ordering::Relaxed) + delay,
                            want,
                        );
                    }
                    None
                }
            } else if redstone::is_comparator(base) {
                let facing = props.get("facing").copied().unwrap_or("north");
                let want = back_input(facing) > 0;
                let current = props.get("powered") == Some(&"true");
                if current == want {
                    None
                } else {
                    redstone::set_bool_prop(self.registry, name, "powered", want)
                }
            } else if redstone::is_powered_consumer(base) {
                let key = if props.contains_key("lit") {
                    "lit"
                } else if props.contains_key("powered") {
                    "powered"
                } else {
                    ""
                };
                if key.is_empty() {
                    None
                } else {
                    let active = max_signal > 0;
                    let current = props.get(key) == Some(&"true");
                    if current == active {
                        None
                    } else {
                        let mut changes: Vec<(&str, &str)> = vec![(
                            key,
                            if active { "true" } else { "false" },
                        )];
                        if active
                            && props.contains_key("open")
                            && (base.contains("_door")
                                || base.contains("_trapdoor")
                                || base.contains("_fence_gate"))
                        {
                            changes.push(("open", "true"));
                        }
                        redstone::state_id_with_props(self.registry, name, &changes)
                    }
                }
            } else {
                None
            };
            if let Some(next_state) = next_state
                && next_state != state
                && self.set_block_in(&dimension, x, y, z, next_state).is_some()
            {
                out.entry(dimension.clone())
                    .or_default()
                    .push((
                        PACKET_BLOCK_UPDATE,
                        block_update_payload((x, y, z), next_state),
                    ));
                self.enqueue_redstone(&dimension, x, y, z);
            }
        }
        if out.is_empty() {
            return Vec::new();
        }
        let mut delivered = ReplyFrames::new();
        for (dimension, frames) in out {
            self.deliver_frames_in_dimension(actor, &dimension, &frames, &mut delivered);
        }
        delivered
    }

    /// 世界每 tick 推进已注册行为槽的受管实体（`CoreSdk::flat_behaviors` 批量 AI）：
    /// 同一 tick 只推进一次；无行为注册（`flat.is_empty()`）时零开销跳过。
    /// 行为对位置的修改转为 `teleport_entity`，`Damage`/`RemoveEntity`/`alive=false`
    /// 使实体死亡并广播 `remove_entities`。
    pub fn tick_entity_behaviors_for(&self, actor: &Uuid, tick: u64) -> ReplyFrames {
        let flat = self.core.flat_behaviors();
        if flat.is_empty() {
            return Vec::new();
        }
        if self.last_entity_tick.swap(tick, Ordering::Relaxed) == tick {
            return Vec::new();
        }
        type Group = (Vec<String>, Vec<EntityState>);
        let mut grouped: HashMap<(String, RawId), Group> = HashMap::new();
        {
            let entities = self.entities.lock().unwrap_or_else(|e| e.into_inner());
            for record in entities.values() {
                let Some(type_id) = self.registry.entity_type_id(&record.entity_type) else {
                    continue;
                };
                let Ok(type_id) = u32::try_from(type_id) else {
                    continue;
                };
                let raw = RawId::new(type_id);
                let entry = grouped
                    .entry((record.dimension.clone(), raw))
                    .or_default();
                entry.0.push(record.key.clone());
                entry.1.push(EntityState {
                    entity_id: record.entity_id as u32 as u64,
                    type_raw_id: raw,
                    pos: [record.x, record.y, record.z],
                    yaw: record.yaw,
                    pitch: record.pitch,
                    alive: record.health > 0.0,
                });
            }
        }
        if grouped.is_empty() {
            return Vec::new();
        }
        let mut out = ReplyFrames::new();
        for ((dimension, raw_id), (keys, mut states)) in grouped {
            let mut commands = CommandBuffer::with_capacity(16);
            let mut ctx = BehaviorCtx::new(tick, &mut commands);
            if !flat.dispatch_tick(raw_id, &mut ctx, &mut states) {
                continue;
            }
            let mut damage: Vec<(u64, f32)> = Vec::new();
            let mut removals: Vec<u64> = Vec::new();
            commands.apply(|_, command| match command {
                CoreCommand::Damage {
                    entity_id, amount, ..
                } => damage.push((entity_id, amount)),
                CoreCommand::RemoveEntity { entity_id } => removals.push(entity_id),
                _ => {}
            });
            let mut frames = ReplyFrames::new();
            {
                let mut entities = self.entities.lock().unwrap_or_else(|e| e.into_inner());
                for (key, state) in keys.iter().zip(states.iter()) {
                    let Some(record) = entities.get_mut(key) else {
                        continue;
                    };
                    let entity_id = u64::from(record.entity_id as u32);
                    let mut dead = !state.alive || removals.contains(&entity_id);
                    let mut damaged = false;
                    if let Some((_, amount)) = damage.iter().find(|(id, _)| *id == entity_id) {
                        record.health = (record.health - amount.max(0.0)).max(0.0);
                        damaged = *amount > 0.0;
                        if record.health <= 0.0 {
                            dead = true;
                        }
                    }
                    if dead {
                        if let Some(removed) = entities.remove(key) {
                            frames.push((
                                PACKET_REMOVE_ENTITIES,
                                remove_entities_payload(&[removed.entity_id]),
                            ));
                        }
                        continue;
                    }
                    if damaged {
                        frames.push((
                            PACKET_SET_ENTITY_DATA,
                            entity_health_payload(record.entity_id, record.health),
                        ));
                    }
                    if record.x != state.pos[0]
                        || record.y != state.pos[1]
                        || record.z != state.pos[2]
                        || record.yaw != state.yaw
                        || record.pitch != state.pitch
                    {
                        record.x = state.pos[0];
                        record.y = state.pos[1];
                        record.z = state.pos[2];
                        record.yaw = state.yaw;
                        record.pitch = state.pitch;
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
                }
            }
            self.deliver_frames_in_dimension(actor, &dimension, &frames, &mut out);
        }
        out
    }

}
