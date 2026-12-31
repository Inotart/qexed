//! 天气/火焰/自然生成/掉落/投射物/经验球/TNT/生物 AI tick（`PlayWorld` 分片实现，零行为变更）。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Mutex;

use super::*;
use super::combat::{
    DAMAGE_TYPE_ARROW, DAMAGE_TYPE_EXPLOSION, DAMAGE_TYPE_MOB_ATTACK, DAMAGE_TYPE_MOB_PROJECTILE,
    DAMAGE_TYPE_PLAYER_EXPLOSION, ENTITY_EVENT_START_ATTACKING, ENTITY_EVENT_STOP_ATTACKING,
    PACKET_DAMAGE_EVENT, damage_event_payload,
};

/// 生物挥臂动画状态：`(world_addr, entity_id) -> START_ATTACKING tick`。
/// 原版 `EntityEvent.START_ATTACKING=4` / `STOP_ATTACKING=5`，挥臂约 5 tick（0.25 秒）。
static ATTACKING_MOBS: Mutex<BTreeMap<(usize, i32), u64>> = Mutex::new(BTreeMap::new());
pub const MOB_ATTACK_ANIM_TICKS: u64 = 5;

/// 引燃 TNT 实体：`(world_addr, entity_id) -> PrimedTntEntity`。
/// 与原版 `PrimedTnt` 一致：fuse 从 80 每 tick 递减，客户端按 DATA_FUSE_ID 闪烁膨胀。
#[derive(Debug, Clone)]
struct PrimedTntEntity {
    dimension: String,
    x: i32,
    y: i32,
    z: i32,
    fuse: u64,
}

static PRIMED_TNT_ENTITIES: Mutex<BTreeMap<(usize, i32), PrimedTntEntity>> =
    Mutex::new(BTreeMap::new());
static PRIMED_TNT_NEXT_ID: AtomicI32 = AtomicI32::new(0x7800_0000);

/// 流体汇合生源/下界熔岩规则最近推进的世界 tick（每 tick 至多一次）。
static LAST_FLUID_CONVERSION_TICK: AtomicU64 = AtomicU64::new(0);

/// 按实体自身 `(维度, 16 格区块)` 分桶累积实体物理广播帧。
/// 桶级复用 `broadcast_near_position`（保持 64 格/同维度兴趣裁剪），
/// actor 自身回传帧按同一 4 区块门禁判定，避免每颗实体各扫一次 16 路玩家分片锁。
struct EntityPositionBroadcast {
    actor_dim: Option<String>,
    actor_center: Option<(i32, i32)>,
    buckets: HashMap<(String, i32, i32), ReplyFrames>,
}

/// actor 是否追踪给定实体坐标（与 `broadcast_near_position` 的 4 区块同维度口径一致）。
fn actor_tracks_position(
    world: &PlayWorld,
    actor: &Uuid,
    dimension: &str,
    x: f64,
    z: f64,
) -> bool {
    let bcx = (x.floor() as i32).div_euclid(16);
    let bcz = (z.floor() as i32).div_euclid(16);
    world.players.lock_shard(actor).get(actor).is_some_and(|s| {
        s.dimension == dimension
            && (s.center.0 - bcx).abs() <= PLAYER_TRACKING_CHUNKS
            && (s.center.1 - bcz).abs() <= PLAYER_TRACKING_CHUNKS
    })
}

impl EntityPositionBroadcast {
    fn new(world: &PlayWorld, actor: &Uuid) -> Self {
        let (actor_dim, actor_center) = world
            .players
            .lock_shard(actor)
            .get(actor)
            .map(|s| (Some(s.dimension.clone()), Some(s.center)))
            .unwrap_or((None, None));
        Self {
            actor_dim,
            actor_center,
            buckets: HashMap::new(),
        }
    }

    #[inline]
    fn track_chunk(&self, dimension: &str, bcx: i32, bcz: i32) -> bool {
        self.actor_dim.as_deref() == Some(dimension)
            && self.actor_center.is_some_and(|(ax, az)| {
                (ax - bcx).abs() <= PLAYER_TRACKING_CHUNKS
                    && (az - bcz).abs() <= PLAYER_TRACKING_CHUNKS
            })
    }

    /// 记录一帧：actor 可见则按原顺序追加到 `actor_out`，其他观众按实体区块入桶。
    fn push(
        &mut self,
        dimension: &str,
        x: f64,
        z: f64,
        frame: (&'static str, Vec<u8>),
        actor_out: &mut ReplyFrames,
    ) {
        let bcx = (x.floor() as i32).div_euclid(16);
        let bcz = (z.floor() as i32).div_euclid(16);
        if self.track_chunk(dimension, bcx, bcz) {
            actor_out.push(frame.clone());
        }
        self.buckets
            .entry((dimension.to_string(), bcx, bcz))
            .or_default()
            .push(frame);
    }

    fn push_all(
        &mut self,
        dimension: &str,
        x: f64,
        z: f64,
        frames: &ReplyFrames,
        actor_out: &mut ReplyFrames,
    ) {
        for frame in frames {
            self.push(dimension, x, z, frame.clone(), actor_out);
        }
    }

    fn flush(self, world: &PlayWorld, actor: &Uuid, tick: u64) {
        if self.buckets.is_empty() {
            return;
        }
        // 每 tick 首次广播构建一次 16 路共享观众索引，后续逐桶 O(1) 查表。
        let state = tick_state(world, tick);
        for ((dimension, bcx, bcz), bucket_frames) in self.buckets {
            world.broadcast_near_position_with_viewers(
                actor,
                &state.viewers,
                &dimension,
                (bcx * 16) as f64,
                (bcz * 16) as f64,
                &bucket_frames,
            );
        }
    }
}

/// 整数格候选索引：命中半径 1.2/1.5 格，floor 跨格最多 2 格，取 ±2 格窗口不漏候选。
struct CellIndex {
    cells: HashMap<String, HashMap<(i32, i32), Vec<usize>>>,
}

impl CellIndex {
    fn new() -> Self {
        Self {
            cells: HashMap::new(),
        }
    }

    fn insert(&mut self, dimension: &str, x: f64, z: f64, idx: usize) {
        self.cells
            .entry(dimension.to_string())
            .or_default()
            .entry((x.floor() as i32, z.floor() as i32))
            .or_default()
            .push(idx);
    }

    /// 返回按原快照顺序排序的候选下标，保证「最近/首个」选择与线性扫描完全一致。
    fn nearby(&self, dimension: &str, x: f64, z: f64) -> Vec<usize> {
        let bx = x.floor() as i32;
        let bz = z.floor() as i32;
        let Some(map) = self.cells.get(dimension) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for dx in -2..=2 {
            for dz in -2..=2 {
                if let Some(bucket) = map.get(&(bx + dx, bz + dz)) {
                    out.extend_from_slice(bucket);
                }
            }
        }
        out.sort_unstable();
        out
    }
}

#[derive(Clone)]
struct ProjectilePlayerTarget {
    uuid: Uuid,
    dimension: String,
    position: (f64, f64, f64),
    dead: bool,
}

/// 循环外一次的投射物命中判定快照：避免每颗珍珠克隆全部自然生物并遍历 16 把玩家分片锁。
struct ProjectileHitSnapshot {
    pvp: bool,
    mobs: Vec<spawning::NaturalMob>,
    mob_cells: CellIndex,
    players: Vec<ProjectilePlayerTarget>,
    player_cells: CellIndex,
    player_index: HashMap<Uuid, usize>,
}

/// 原版会禁用盾牌的近战生物（斧类/重击：vindicator、piglin brute、warden、zombie 系）。
pub fn mob_attack_disables_shield(entity_type: i32) -> bool {
    matches!(
        entity_type,
        39 | 69 | 105 | 146 | 148 | spawning::ENTITY_ZOMBIE
    )
}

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

    /// 流体汇合生源与下界熔岩水平扩散（Wiki `Fluid#Self-generation` / `Fluid#Spread`）：
    /// 每 tick 有界扫描至多 512 个排队流体位置，避免 O(N²) 或随玩家数增长。
    pub(super) fn tick_fluid_source_conversion_for(
        &self,
        actor: &Uuid,
        tick: u64,
    ) -> ReplyFrames {
        if !tick.is_multiple_of(fluid::FluidKind::Water.tick_interval())
            || LAST_FLUID_CONVERSION_TICK.swap(tick, Ordering::Relaxed) == tick
        {
            return Vec::new();
        }
        let batch: Vec<(String, i32, i32, i32)> = {
            let queue = self.fluid_queue.lock().unwrap_or_else(|e| e.into_inner());
            queue.iter().take(512).cloned().collect()
        };
        if batch.is_empty() {
            return Vec::new();
        }
        let mut frames = ReplyFrames::new();
        let mut out: std::collections::HashMap<String, ReplyFrames> = std::collections::HashMap::new();
        let name_at = |world: &Self, dim: &str, x: i32, y: i32, z: i32| -> String {
            world
                .get_block_in(dim, x, y, z)
                .and_then(|id| world.registry.block_state_name(id))
                .unwrap_or("minecraft:air")
                .to_string()
        };
        for (dim, x, y, z) in batch {
            let current = name_at(self, &dim, x, y, z);
            let Some((kind, level)) = fluid::fluid_at(&current) else {
                continue;
            };
            // 两股及以上同高度/上方水流汇入且下方不可替换 → 生成 water[level=0]。
            if kind == fluid::FluidKind::Water
                && fluid::is_replaceable(&current, kind)
                && !fluid::is_replaceable(&name_at(self, &dim, x, y - 1, z), kind)
            {
                let offsets = [(1, 0), (-1, 0), (0, 1), (0, -1)];
                let same: Vec<String> = offsets
                    .iter()
                    .map(|(dx, dz)| name_at(self, &dim, x + dx, y, z + dz))
                    .collect();
                let above: Vec<String> = offsets
                    .iter()
                    .map(|(dx, dz)| name_at(self, &dim, x + dx, y + 1, z + dz))
                    .collect();
                if fluid::should_form_source_from_neighbors(
                    kind,
                    &same.iter().map(String::as_str).collect::<Vec<_>>(),
                    &above.iter().map(String::as_str).collect::<Vec<_>>(),
                ) && let Some(source) = fluid::fluid_state_id(self.registry, kind, 0)
                    && source != self.get_block_in(&dim, x, y, z).unwrap_or(0)
                    && self.set_block_in(&dim, x, y, z, source).is_some()
                {
                    let frame = (PACKET_BLOCK_UPDATE, block_update_payload((x, y, z), source));
                    out.entry(dim.clone()).or_default().push(frame);
                    self.enqueue_fluid(&dim, x, y, z);
                }
            }
            // 下界熔岩：30 tick 节奏、水平 7 格（level=1..7）。
            if kind == fluid::FluidKind::Lava
                && fluid::FluidKind::is_nether(&dim)
                && level == 0
                && tick.is_multiple_of(fluid::FluidKind::Lava.tick_interval_for_dimension(&dim))
            {
                for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    for next_level in 1..=fluid::FluidKind::Lava
                        .max_horizontal_level_for_dimension(&dim)
                    {
                        let (tx, ty, tz) = (
                            x + dx * next_level as i32,
                            y,
                            z + dz * next_level as i32,
                        );
                        let target = name_at(self, &dim, tx, ty, tz);
                        if !fluid::is_replaceable(&target, fluid::FluidKind::Lava) {
                            break;
                        }
                        let Some(state) =
                            fluid::fluid_state_id(self.registry, fluid::FluidKind::Lava, next_level)
                        else {
                            break;
                        };
                        if self.set_block_in(&dim, tx, ty, tz, state).is_some() {
                            out.entry(dim.clone()).or_default().push((
                                PACKET_BLOCK_UPDATE,
                                block_update_payload((tx, ty, tz), state),
                            ));
                            self.enqueue_fluid(&dim, tx, ty, tz);
                        }
                    }
                }
            }
        }
        for (dimension, dim_frames) in out {
            self.deliver_frames_in_dimension(actor, &dimension, &dim_frames, &mut frames);
        }
        frames
    }

    /// 有界合并同类可堆叠掉落物：按 0.5×0.25×0.5 空间单元建索引，仅检查 27 个相邻桶，
    /// 避免 O(N²) 全表遍历；原版每 40 tick 尝试一次，大堆叠吸收小堆叠且不超 64。
    fn merge_dropped_items(
        survivors: &mut Vec<(drops::DroppedItem, drops::DropMeta)>,
        frames: &mut ReplyFrames,
        near: &mut EntityPositionBroadcast,
    ) {
        let mut cells: std::collections::HashMap<(String, i32, i32, i32), Vec<usize>> =
            std::collections::HashMap::new();
        for (index, (drop, _)) in survivors.iter().enumerate() {
            cells.entry(drops::DroppedItem::merge_cell(drop)).or_default().push(index);
        }
        let mut dead = vec![false; survivors.len()];
        for i in 0..survivors.len() {
            if dead[i] {
                continue;
            }
            let (cell_dim, cx, cy, cz) = drops::DroppedItem::merge_cell(&survivors[i].0);
            let mut merged_into: Option<usize> = None;
            'neighbors: for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        let Some(bucket) = cells.get(&(cell_dim.clone(), cx + dx, cy + dy, cz + dz))
                        else {
                            continue;
                        };
                        for &j in bucket {
                            if j == i || dead[j] {
                                continue;
                            }
                            let (a, _) = &survivors[i];
                            let (b, _) = &survivors[j];
                            if a.stack.item != b.stack.item
                                || a.stack.potion != b.stack.potion
                                || a.stack.count.saturating_add(b.stack.count)
                                    > drops::MAX_STACK_COUNT
                                || !drops::DroppedItem::within_merge_box(a, b)
                            {
                                continue;
                            }
                            let target = if a.stack.count >= b.stack.count { i } else { j };
                            let source = if target == i { j } else { i };
                            let target_count = survivors[target].0.stack.count;
                            let source_count = survivors[source].0.stack.count;
                            survivors[target].0.stack.count = target_count + source_count;
                            survivors[target].0.age_ticks =
                                survivors[target].0.age_ticks.min(survivors[source].0.age_ticks);
                            dead[source] = true;
                            let rem = (
                                PACKET_REMOVE_ENTITIES,
                                remove_entities_payload(&[survivors[source].0.entity_id]),
                            );
                            near.push(
                                &survivors[source].0.dimension,
                                survivors[source].0.x,
                                survivors[source].0.z,
                                rem,
                                frames,
                            );
                            let data = (
                                PACKET_SET_ENTITY_DATA,
                                crate::codec::entity_item_payload(
                                    survivors[target].0.entity_id,
                                    &survivors[target].0.stack,
                                ),
                            );
                            near.push(
                                &survivors[target].0.dimension,
                                survivors[target].0.x,
                                survivors[target].0.z,
                                data,
                                frames,
                            );
                            merged_into = Some(target);
                            break 'neighbors;
                        }
                    }
                }
            }
            if merged_into == Some(i) && !dead[i] {
                // 合并后重新评估当前目标是否还能吸收相邻堆叠（有界，最多 MAX_STACK_COUNT 轮）。
                let mut guard = 0;
                while guard < drops::MAX_STACK_COUNT {
                    guard += 1;
                    let target = i;
                    let (cell_dim, cx, cy, cz) = drops::DroppedItem::merge_cell(&survivors[target].0);
                    let mut next_source = None;
                    'scan: for dx in -1..=1 {
                        for dy in -1..=1 {
                            for dz in -1..=1 {
                                let Some(bucket) =
                                    cells.get(&(cell_dim.clone(), cx + dx, cy + dy, cz + dz))
                                else {
                                    continue;
                                };
                                for &j in bucket {
                                    if j == target || dead[j] {
                                        continue;
                                    }
                                    let (a, _) = &survivors[target];
                                    let (b, _) = &survivors[j];
                                    if a.stack.item == b.stack.item
                                        && a.stack.potion == b.stack.potion
                                        && a.stack.count + b.stack.count <= drops::MAX_STACK_COUNT
                                        && drops::DroppedItem::within_merge_box(a, b)
                                    {
                                        next_source = Some(j);
                                        break 'scan;
                                    }
                                }
                            }
                        }
                    }
                    let Some(source) = next_source else {
                        break;
                    };
                    let target_count = survivors[target].0.stack.count;
                    let source_count = survivors[source].0.stack.count;
                    survivors[target].0.stack.count = target_count + source_count;
                    survivors[target].0.age_ticks =
                        survivors[target].0.age_ticks.min(survivors[source].0.age_ticks);
                    dead[source] = true;
                    let rem = (
                        PACKET_REMOVE_ENTITIES,
                        remove_entities_payload(&[survivors[source].0.entity_id]),
                    );
                    near.push(
                        &survivors[source].0.dimension,
                        survivors[source].0.x,
                        survivors[source].0.z,
                        rem,
                        frames,
                    );
                    let data = (
                        PACKET_SET_ENTITY_DATA,
                        crate::codec::entity_item_payload(
                            survivors[target].0.entity_id,
                            &survivors[target].0.stack,
                        ),
                    );
                    near.push(
                        &survivors[target].0.dimension,
                        survivors[target].0.x,
                        survivors[target].0.z,
                        data,
                        frames,
                    );
                }
            }
        }
        let mut index = 0;
        survivors.retain(|_| {
            let keep = !dead[index];
            index += 1;
            keep
        });
    }

    /// 推进物理掉落物实体：重力下落、原版拾取冷却（自然 10 / 抛出 40 tick）、
    /// 6000 tick 后广播 `remove_entities` 消失、每 40 tick 有界合并同类可堆叠物品。
    pub fn tick_dropped_items_for(&self, actor: &Uuid, tick: u64) -> ReplyFrames {
        let mut frames = self.tick_fluid_source_conversion_for(actor, tick);
        if self.last_drop_tick.swap(tick, Ordering::Relaxed) == tick {
            return frames;
        }
        let entries = self.dropped_items.snapshot_with_meta();
        if entries.is_empty() {
            return frames;
        }
        // 按整数格建立玩家位置索引，避免每个掉落物都遍历全部玩家分片（O(掉落物 × 玩家)）。
        let mut player_cells: std::collections::HashMap<(String, i32, i32), Vec<(Uuid, f64, f64, f64)>> =
            std::collections::HashMap::new();
        self.players.fold_shards((), |_, players| {
            for (id, session) in players.iter() {
                if session.survival.dead {
                    continue;
                }
                let cx = session.position.0.floor() as i32;
                let cz = session.position.2.floor() as i32;
                player_cells
                    .entry((session.dimension.clone(), cx, cz))
                    .or_default()
                    .push((*id, session.position.0, session.position.1, session.position.2));
            }
        });
        let mut near = EntityPositionBroadcast::new(self, actor);
        let mut survivors: Vec<(drops::DroppedItem, drops::DropMeta)> = Vec::with_capacity(entries.len());
        for (mut drop, meta) in entries {
            drop.age_ticks = drop.age_ticks.saturating_add(1);
            // 原版 6000 tick 后消失，或掉出世界最低点 -64 立即消失。
            if drop.age_ticks >= drops::DESPAWN_TICKS
                || drop.y < crate::codec::MIN_Y as f64 - 64.0
            {
                near.push(
                    &drop.dimension,
                    drop.x,
                    drop.z,
                    (
                        PACKET_REMOVE_ENTITIES,
                        remove_entities_payload(&[drop.entity_id]),
                    ),
                    &mut frames,
                );
                continue;
            }
            // 水平抛射：按初速度推进，受空气阻力衰减，撞到固体则停止。
            let solid_at = |world: &Self, x: f64, y: i32, z: f64| -> bool {
                world
                    .get_block_in(&drop.dimension, x.floor() as i32, y, z.floor() as i32)
                    .and_then(|id| world.registry.block_state_name(id))
                    .is_some_and(|name| {
                        !matches!(
                            name.split('[').next().unwrap_or(name),
                            "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
                        ) && crate::fluid::fluid_at(name).is_none()
                    })
            };
            let before = (drop.x, drop.y, drop.z, drop.on_ground);
            if !drop.on_ground && (drop.motion.0.abs() > 0.001 || drop.motion.2.abs() > 0.001) {
                let nx = drop.x + drop.motion.0;
                let nz = drop.z + drop.motion.2;
                if !solid_at(self, nx, drop.y.floor() as i32, nz) {
                    drop.x = nx;
                    drop.z = nz;
                } else {
                    drop.motion.0 = 0.0;
                    drop.motion.2 = 0.0;
                }
                drop.motion.0 *= 0.90;
                drop.motion.2 *= 0.90;
                if drop.motion.0.abs() < 0.005 {
                    drop.motion.0 = 0.0;
                }
                if drop.motion.2.abs() < 0.005 {
                    drop.motion.2 = 0.0;
                }
            }
            let below_y = drop.y.floor() as i32 - 1;
            let solid = solid_at(self, drop.x, below_y, drop.z);
            if solid {
                let rest_y = below_y as f64 + 1.5;
                if (drop.y - rest_y).abs() > 0.001 {
                    drop.y = rest_y;
                }
                drop.on_ground = true;
                drop.motion = (0.0, 0.0, 0.0);
            } else {
                drop.motion.1 = (drop.motion.1 - drops::GRAVITY_PER_TICK).max(-0.6);
                drop.y += drop.motion.1;
                drop.on_ground = false;
            }
            let changed = (drop.x - before.0).abs() > 0.001
                || (drop.y - before.1).abs() > 0.001
                || (drop.z - before.2).abs() > 0.001
                || (drop.on_ground && !before.3);
            if changed {
                near.push(
                    &drop.dimension,
                    drop.x,
                    drop.z,
                    (
                        PACKET_TELEPORT_ENTITY,
                        teleport_entity_payload(
                            drop.entity_id,
                            drop.x,
                            drop.y,
                            drop.z,
                            0.0,
                            0.0,
                            drop.on_ground,
                        ),
                    ),
                    &mut frames,
                );
            }
            let picker = if drop.age_ticks >= meta.pickup_delay_ticks {
                let bx = drop.x.floor() as i32;
                let bz = drop.z.floor() as i32;
                let radius_sq = drops::PICKUP_RADIUS * drops::PICKUP_RADIUS;
                let mut best: Option<(f64, Uuid)> = None;
                for cx in (bx - 1)..=(bx + 1) {
                    for cz in (bz - 1)..=(bz + 1) {
                        let Some(candidates) =
                            player_cells.get(&(drop.dimension.clone(), cx, cz))
                        else {
                            continue;
                        };
                        for (id, px, py, pz) in candidates {
                            let dx = *px - drop.x;
                            let dz = *pz - drop.z;
                            let d2 = dx * dx + dz * dz;
                            if d2 <= radius_sq
                                && (*py - drop.y).abs() <= 2.0
                                && best.is_none_or(|(best_d2, _)| d2 < best_d2)
                            {
                                best = Some((d2, *id));
                            }
                        }
                    }
                }
                best.map(|(_, id)| id)
            } else {
                None
            };
            if let Some(picker_uuid) = picker {
                let inv = {
                    let mut players = self.players.lock_shard(&picker_uuid);
                    players.get_mut(&picker_uuid).map(|session| {
                        session.inventory.add_stack(drop.stack.clone());
                        Self::inventory_frames(&session.inventory)
                    })
                };
                if let Some(inv) = inv {
                    self.deliver_to_player(actor, &picker_uuid, &inv, &mut frames);
                }
                near.push(
                    &drop.dimension,
                    drop.x,
                    drop.z,
                    (
                        PACKET_REMOVE_ENTITIES,
                        remove_entities_payload(&[drop.entity_id]),
                    ),
                    &mut frames,
                );
            } else {
                survivors.push((drop, meta));
            }
        }
        if tick.is_multiple_of(drops::MERGE_INTERVAL_TICKS) && survivors.len() > 1 {
            Self::merge_dropped_items(&mut survivors, &mut frames, &mut near);
        }
        self.dropped_items.replace_all(survivors);
        near.flush(self, actor, tick);
        frames
    }

    /// 循环外一次的投射物命中判定快照 + 整数格空间预筛索引。
    fn projectile_hit_snapshot(&self) -> ProjectileHitSnapshot {
        let pvp = self.rules_snapshot().pvp;
        let mobs = self.natural_mobs.snapshot_all();
        let mut mob_cells = CellIndex::new();
        for (idx, mob) in mobs.iter().enumerate() {
            mob_cells.insert(&mob.dimension, mob.x, mob.z, idx);
        }
        let mut players = Vec::new();
        let mut player_cells = CellIndex::new();
        let mut player_index = HashMap::new();
        self.players.fold_shards((), |_, map| {
            for (id, session) in map.iter() {
                let idx = players.len();
                player_index.insert(*id, idx);
                player_cells.insert(
                    &session.dimension,
                    session.position.0,
                    session.position.2,
                    idx,
                );
                players.push(ProjectilePlayerTarget {
                    uuid: *id,
                    dimension: session.dimension.clone(),
                    position: session.position,
                    dead: session.survival.dead,
                });
            }
        });
        ProjectileHitSnapshot {
            pvp,
            mobs,
            mob_cells,
            players,
            player_cells,
            player_index,
        }
    }

    /// 末影珍珠落点的有限向下探测：单次取得区块 `Arc` 后在连续方块列上操作。
    /// 先排除 `ty` 上方更高的非空气，再从 `ty` 向下有限探测；探测窗口无固体时
    /// 继续扫完剩余列，结果恒等于 `spawn_y_in` 的 384 层线性扫描（不漏地面）。
    fn pearl_ground_y_in(&self, dimension: &str, tx: i32, tz: i32, ty: i32) -> i32 {
        const PEARL_GROUND_PROBE: i32 = 16;
        let Some(dim) = dimension::normalize(dimension) else {
            return MIN_Y + 1;
        };
        let cx = tx.div_euclid(16);
        let cz = tz.div_euclid(16);
        if self.chunk_in(&dim, cx, cz).is_err() {
            return MIN_Y + 1;
        }
        let Some(chunk) = self.chunk_arc(&dim, cx, cz) else {
            return MIN_Y + 1;
        };
        let col = (tz.rem_euclid(16) as usize) * 16 + (tx.rem_euclid(16) as usize);
        let blocks = &chunk.blocks;
        let air = AIR_STATE_ID as u32;
        let idx = |y: i32| ((y - MIN_Y) as usize) * 256 + col;
        let top = MIN_Y + crate::codec::CHUNK_HEIGHT - 1;
        let ty = ty.clamp(MIN_Y, top);
        // 1) 自顶向下确认 ty 之上有无更高地面；命中即为全列最高非空气。
        for y in (ty + 1..=top).rev() {
            if blocks.get(idx(y)).copied().unwrap_or(air) != air {
                return y + 1;
            }
        }
        // 2) 有限向下探测：从 ty 起至多 16 层。
        let probe_bottom = (ty - PEARL_GROUND_PROBE + 1).max(MIN_Y);
        for y in (probe_bottom..=ty).rev() {
            if blocks.get(idx(y)).copied().unwrap_or(air) != air {
                return y + 1;
            }
        }
        // 3) 探测窗口无固体时扫完剩余列，与 384 层线性扫描逐坐标一致。
        for y in (MIN_Y..probe_bottom).rev() {
            if blocks.get(idx(y)).copied().unwrap_or(air) != air {
                return y + 1;
            }
        }
        MIN_Y + 1
    }

    /// 推进投射物弹道：重力、地形碰撞、命中生物/玩家与末影珍珠传送。
    pub fn tick_projectiles_for(&self, actor: &Uuid, tick: u64) -> ReplyFrames {
        self.tick_projectiles_for_bucket(actor, tick, None)
    }

    /// 按 Folia 区域 tick 桶并行推进投射物：每桶独立去重（`claim_projectile_buckets`），
    /// 使 8 个 worker 可同时推进不同区域的弹道；`None` 表示一次推进全部桶（兼容直接调用）。
    pub(super) fn tick_projectiles_for_bucket(
        &self,
        actor: &Uuid,
        tick: u64,
        buckets: Option<Vec<usize>>,
    ) -> ReplyFrames {
        let claimed = claim_projectile_buckets(self, tick, buckets);
        if claimed.is_empty() {
            return Vec::new();
        }
        // 持锁原地按已认领桶筛选，只克隆本桶投射物，避免每个 on_tick_for 全量 snapshot。
        let mut snapshots = Vec::new();
        self.projectiles.for_each(|p| {
            let cx = (p.x.floor() as i32).div_euclid(16);
            let cz = (p.z.floor() as i32).div_euclid(16);
            if claimed.contains(&region_tick_bucket(&p.dimension, cx, cz)) {
                snapshots.push(p.clone());
            }
        });
        if snapshots.is_empty() {
            return Vec::new();
        }
        let tick_shared = tick_state(self, tick);
        let killed_mobs: HashSet<i32> = tick_shared
            .killed_mobs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let mut frames = ReplyFrames::new();
        let mut near = EntityPositionBroadcast::new(self, actor);
        // 循环外一次快照：避免每颗珍珠克隆自然生物并逐把遍历 16 路玩家分片锁。
        let mut hit_world = self.projectile_hit_snapshot();
        struct ProjectilePlayerHit {
            uuid: Uuid,
            damage: f32,
            position: (f64, f64, f64),
            damage_type: i32,
            cause_id: i32,
            direct_id: i32,
        }
        let mut player_hits: Vec<ProjectilePlayerHit> = Vec::new();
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
                hit_world
                    .mob_cells
                    .nearby(&p.dimension, p.x, p.z)
                    .into_iter()
                    .filter(|&idx| !killed_mobs.contains(&hit_world.mobs[idx].entity_id))
                    .find(|&idx| {
                        let mob = &hit_world.mobs[idx];
                        mob.dimension == p.dimension
                            && mob.entity_id != p.entity_id
                            && (mob.x - p.x).powi(2) + (mob.y + 0.9 - p.y).powi(2)
                                + (mob.z - p.z).powi(2)
                                <= 1.44
                    })
                    .map(|idx| (idx, hit_world.mobs[idx].clone()))
            };
            let hit_player = if solid || !alive || hit_mob.is_some() || !hit_world.pvp {
                None
            } else {
                hit_world
                    .player_cells
                    .nearby(&p.dimension, p.x, p.z)
                    .into_iter()
                    .find(|&idx| {
                        let target = &hit_world.players[idx];
                        target.uuid != p.owner
                            && target.dimension == p.dimension
                            && !target.dead
                            && (target.position.0 - p.x).powi(2)
                                + (target.position.1 + 1.0 - p.y).powi(2)
                                + (target.position.2 - p.z).powi(2)
                                <= 2.25
                    })
                    .map(|idx| hit_world.players[idx].uuid)
            };
            let impact = !alive || solid || hit_mob.is_some() || hit_player.is_some();
            if impact {
                self.projectiles.remove(&p.dimension, p.entity_id);
                near.push(
                    &p.dimension,
                    p.x,
                    p.z,
                    (
                        PACKET_REMOVE_ENTITIES,
                        remove_entities_payload(&[p.entity_id]),
                    ),
                    &mut frames,
                );
                if p.kind == ProjectileKind::EnderPearl {
                    let (tx, ty, tz) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
                    let ground_y = self.pearl_ground_y_in(&p.dimension, tx, tz, ty);
                    let safe_y = if ty <= ground_y { ground_y } else { ty + 1 };
                    self.teleport_for(&p.owner, tx as f64 + 0.5, safe_y as f64, tz as f64 + 0.5);
                    let mut players = self.players.lock_shard(&p.owner);
                    if let Some(session) = players.get_mut(&p.owner) {
                        session.survival.damage(5.0);
                        if let Some(&idx) = hit_world.player_index.get(&p.owner) {
                            hit_world.players[idx].position = session.position;
                            hit_world.players[idx].dead = session.survival.dead;
                        }
                    }
                }
                if let Some((mob_idx, mut mob)) = hit_mob {
                    let damage = p.kind.damage();
                    if damage > 0.0 {
                        // 原版 ClientboundDamageEventPacket：投射物命中生物触发红闪与受伤音效。
                        let damage_type = if p.kind == ProjectileKind::Arrow {
                            DAMAGE_TYPE_ARROW
                        } else {
                            DAMAGE_TYPE_MOB_PROJECTILE
                        };
                        let cause_id = self.player_entity_id(&p.owner);
                        near.push(
                            &mob.dimension,
                            mob.x,
                            mob.z,
                            (
                                PACKET_DAMAGE_EVENT,
                                damage_event_payload(
                                    mob.entity_id,
                                    damage_type,
                                    cause_id,
                                    p.entity_id,
                                    Some((p.x, p.y, p.z)),
                                ),
                            ),
                            &mut frames,
                        );
                        mob.health -= damage;
                        if mob.health <= 0.0 {
                            self.natural_mobs.remove(&mob.dimension, mob.entity_id);
                            tick_shared
                                .killed_mobs
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .insert(mob.entity_id);
                            near.push(
                                &mob.dimension,
                                mob.x,
                                mob.z,
                                (
                                    PACKET_REMOVE_ENTITIES,
                                    remove_entities_payload(&[mob.entity_id]),
                                ),
                                &mut frames,
                            );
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
                            hit_world.mobs[mob_idx].health = mob.health;
                            self.natural_mobs.insert(mob.clone());
                            near.push(
                                &mob.dimension,
                                mob.x,
                                mob.z,
                                (
                                    PACKET_SET_ENTITY_DATA,
                                    entity_health_payload(mob.entity_id, mob.health),
                                ),
                                &mut frames,
                            );
                        }
                    }
                }
                if let Some(target_uuid) = hit_player {
                    player_hits.push(ProjectilePlayerHit {
                        uuid: target_uuid,
                        damage: p.kind.damage(),
                        position: (p.x, p.y, p.z),
                        damage_type: if p.kind == ProjectileKind::Arrow {
                            DAMAGE_TYPE_ARROW
                        } else {
                            DAMAGE_TYPE_MOB_PROJECTILE
                        },
                        cause_id: self.player_entity_id(&p.owner),
                        direct_id: p.entity_id,
                    });
                }
            } else {
                self.projectiles.insert(p.clone());
                near.push(
                    &p.dimension,
                    p.x,
                    p.z,
                    (
                        PACKET_TELEPORT_ENTITY,
                        teleport_entity_payload(p.entity_id, p.x, p.y, p.z, 0.0, 0.0, false),
                    ),
                    &mut frames,
                );
            }
        }
        for hit in player_hits {
            // 非穿透投射物可被正面盾牌完全格挡；否则发 damage_event 触发红闪/受伤音效。
            let (actor_frames, broadcast_frames, death) = self.resolve_player_hit(
                actor,
                &hit.uuid,
                hit.damage,
                Some(hit.position),
                hit.damage_type,
                hit.cause_id,
                hit.direct_id,
                false,
                tick,
            );
            frames.extend(actor_frames);
            self.broadcast_except(&hit.uuid, &broadcast_frames);
            self.apply_death_event(&hit.uuid, death, &mut frames);
        }
        near.flush(self, actor, tick);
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
        // 大服（>32 在线）死亡经验球归属唯一拾取者：其他人无法拾取，
        // 只给拾取者及其 r=4 格内玩家播放吸取动画，避免 O(N) 实体帧风暴。
        let claimant = (self.online_players.load(Ordering::Relaxed) > 32
            && self.players.lock_shard(actor).get(actor).is_some_and(|s| {
                !s.survival.dead && s.dimension == dimension
            }))
        .then_some(*actor);
        let orb = orbs::XpOrb {
            entity_id,
            uuid: OrbStore::stable_uuid(entity_id),
            dimension: dimension.to_string(),
            amount,
            x: x + 0.5,
            y: y + 0.8,
            z: z + 0.5,
            age_ticks: 0,
            claimant,
        };
        let spawn = orb.spawn_frames();
        let (orb_x, orb_z) = (orb.x, orb.z);
        self.xp_orbs.insert(orb);
        if let Some(claimer) = claimant {
            if claimer == *actor {
                out.extend(spawn.iter().cloned());
            }
            self.broadcast_orb_frames(&claimer, dimension, (claimer == *actor).then_some(actor), &spawn);
        } else {
            if actor_tracks_position(self, actor, dimension, orb_x, orb_z) {
                out.extend(spawn.iter().cloned());
            }
            self.broadcast_near_position(actor, dimension, orb_x, orb_z, &spawn);
        }
    }

    /// 原版 `TntBlock.prime`：TNT 方块立即变为空气并生成 `minecraft:primed_tnt` 实体，
    /// fuse=80 tick（4 秒）。客户端凭 `add_entity` + `set_entity_data(DATA_FUSE_ID)` 播放闪烁膨胀。
    /// 主会话在 `interact.rs::apply_bucket_or_flint_for` 中接线此方法。
    pub fn prime_tnt_for(
        &self,
        actor: &Uuid,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
    ) -> ReplyFrames {
        let air = u32::from(AIR_STATE_ID);
        let Some(state) = self.get_block_in(dimension, x, y, z) else {
            return Vec::new();
        };
        if self
            .registry
            .block_state_name(state)
            .is_none_or(|name| !name.starts_with("minecraft:tnt["))
        {
            return Vec::new();
        }
        if self.set_block_in(dimension, x, y, z, air).is_none() {
            return Vec::new();
        }
        self.tnt_fuses
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&(dimension.to_string(), x, y, z));
        let entity_id = PRIMED_TNT_NEXT_ID.fetch_add(1, Ordering::Relaxed);
        PRIMED_TNT_ENTITIES
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(
                (self.world_addr(), entity_id),
                PrimedTntEntity {
                    dimension: dimension.to_string(),
                    x,
                    y,
                    z,
                    fuse: explosions::FUSE_TICKS,
                },
            );
        let mut out = vec![(PACKET_BLOCK_UPDATE, block_update_payload((x, y, z), air))];
        let spawn = explosions::primed_tnt_spawn_frames(
            entity_id,
            x,
            y,
            z,
            explosions::FUSE_TICKS as u32,
        );
        out.extend(spawn.iter().cloned());
        // 原版 TntBlock.useItemOn：生存模式打火石消耗 1 点耐久。
        {
            let mut players = self.players.lock_shard(actor);
            if let Some(session) = players.get_mut(actor)
                && session.game_mode == GameMode::Survival
                && self
                    .registry
                    .item(session.inventory.selected_stack().item)
                    .is_some_and(|info| info.name == "minecraft:flint_and_steel")
                && durability::wear_selected_tool(self.registry, session)
            {
                out.push((
                    PACKET_CONTAINER_SET_SLOT,
                    container_set_slot_payload(
                        inventory_to_menu_slot(session.inventory.selected_index()),
                        &session.inventory.selected_stack(),
                    ),
                ));
            }
        }
        self.broadcast_except_in(actor, Some(dimension), &[out[0].clone()]);
        self.broadcast_except_in(actor, Some(dimension), &spawn);
        out
    }

    /// 推进引燃 TNT 实体：每 tick 递减 fuse 并同步 `set_entity_data`（客户端闪烁/膨胀），
    /// fuse 归零时发送 `explode` + 音效、移除实体并结算方块/生物/玩家伤害。
    fn tick_primed_tnt_entities_for(&self, actor: &Uuid, tick: u64) -> ReplyFrames {
        let mut guard = PRIMED_TNT_ENTITIES
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let addr = self.world_addr();
        let mut due: Vec<(i32, PrimedTntEntity)> = Vec::new();
        let mut frames = ReplyFrames::new();
        let mut broadcast = ReplyFrames::new();
        let keys: Vec<(usize, i32)> = guard.keys().copied().collect();
        for key in keys {
            if key.0 != addr {
                continue;
            }
            let Some(entity) = guard.get_mut(&key) else {
                continue;
            };
            entity.fuse = entity.fuse.saturating_sub(1);
            if entity.fuse == 0 {
                if let Some(removed) = guard.remove(&key) {
                    due.push((key.1, removed));
                }
            } else {
                let frame = (
                    PACKET_SET_ENTITY_DATA,
                    explosions::primed_tnt_data_payload(key.1, entity.fuse as u32),
                );
                frames.push(frame.clone());
                broadcast.push(frame);
            }
        }
        drop(guard);
        for (entity_id, entity) in due {
            let remove = vec![(
                PACKET_REMOVE_ENTITIES,
                remove_entities_payload(&[entity_id]),
            )];
            frames.extend(remove.iter().cloned());
            broadcast.extend(remove);
            let (own, near) = self.detonate_explosion_at(
                actor,
                &entity.dimension,
                entity.x,
                entity.y,
                entity.z,
                tick,
            );
            frames.extend(own);
            broadcast.extend(near);
        }
        self.broadcast_near_actor(actor, &broadcast);
        frames
    }

    /// 结算一次 TNT 爆炸：破坏球形半径内非抗性方块、伤害生物与玩家。
    /// 返回 `(actor_frames, broadcast_frames)`；其中玩家伤害经盾牌判定并带 damage_event。
    fn detonate_explosion_at(
        &self,
        actor: &Uuid,
        dim: &str,
        x: i32,
        y: i32,
        z: i32,
        tick: u64,
    ) -> (ReplyFrames, ReplyFrames) {
        let mut frames = ReplyFrames::new();
        let mut broadcast = ReplyFrames::new();
        let air = u32::from(AIR_STATE_ID);
        if self.set_block_in(dim, x, y, z, air).is_some() {
            let f = (PACKET_BLOCK_UPDATE, block_update_payload((x, y, z), air));
            frames.push(f.clone());
            broadcast.push(f);
        }
        let mut destroyed = 0;
        for (dx, dy, dz) in explosions::blast_offsets(explosions::EXPLOSION_RADIUS) {
            if dx == 0 && dy == 0 && dz == 0 {
                continue;
            }
            let (bx, by, bz) = (x + dx, y + dy, z + dz);
            if !self.player_can_break(dim, bx, by, bz) {
                continue;
            }
            let Some(state) = self.get_block_in(dim, bx, by, bz) else {
                continue;
            };
            if explosions::is_blast_resistant(self.registry, state) {
                continue;
            }
            let dist = (dx * dx + dy * dy + dz * dz) as f64;
            // 距中心太近或抗性方块保留一定概率（简单确定性遮蔽）。
            if explosions::explosion_damage(dist.sqrt(), explosions::EXPLOSION_RADIUS) <= 0.0 {
                continue;
            }
            if self.set_block_in(dim, bx, by, bz, air).is_some() {
                destroyed += 1;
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
            let hit_event = (
                PACKET_DAMAGE_EVENT,
                damage_event_payload(
                    mob.entity_id,
                    DAMAGE_TYPE_EXPLOSION,
                    -1,
                    -1,
                    Some((x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5)),
                ),
            );
            frames.push(hit_event.clone());
            broadcast.push(hit_event);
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
                    self.spawn_xp_orb_for(actor, dim, mob.x, mob.y, mob.z, xp, &mut frames);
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
        let player_damage: Vec<(Uuid, f32)> = self.players.fold_shards(
            Vec::new(),
            |mut out, players| {
                for (id, session) in players.iter() {
                    if session.dimension != dim || session.survival.dead {
                        continue;
                    }
                    let dist = ((session.position.0 - x as f64).powi(2)
                        + (session.position.1 - y as f64).powi(2)
                        + (session.position.2 - z as f64).powi(2))
                    .sqrt();
                    let dmg =
                        explosions::explosion_damage(dist, explosions::EXPLOSION_RADIUS + 1.0);
                    if dmg > 0.0 {
                        out.push((*id, dmg));
                    }
                }
                out
            },
        );
        let center = (x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5);
        for (uuid, damage) in player_damage {
            let (actor_frames, damage_broadcast, death) = self.resolve_player_hit(
                actor,
                &uuid,
                damage,
                Some(center),
                DAMAGE_TYPE_PLAYER_EXPLOSION,
                -1,
                -1,
                false,
                tick,
            );
            frames.extend(actor_frames);
            broadcast.extend(damage_broadcast);
            self.apply_death_event(&uuid, death, &mut frames);
        }
        let visual = explosions::explosion_visual_frames_with_count(x, y, z, destroyed);
        frames.extend(visual.iter().cloned());
        broadcast.extend(visual);
        (frames, broadcast)
    }

    /// 推进 TNT 引信并在到期时按球形半径破坏方块、伤害生物与玩家。
    pub fn tick_tnt_fuses_for(&self, actor: &Uuid, tick: u64) -> ReplyFrames {
        if self.last_tnt_tick.swap(tick, Ordering::Relaxed) == tick {
            return Vec::new();
        }
        let mut frames = self.tick_primed_tnt_entities_for(actor, tick);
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
            return frames;
        }
        let mut broadcast = ReplyFrames::new();
        for ((dim, x, y, z), detonate) in pending {
            if !detonate {
                continue;
            }
            let (own, near) = self.detonate_explosion_at(actor, &dim, x, y, z, tick);
            frames.extend(own);
            broadcast.extend(near);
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
        let mut near = EntityPositionBroadcast::new(self, actor);
        for mut orb in snapshots {
            let claimed = orb.claimant;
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
                    if let Some(claimer) = claimed {
                        if claimer == *actor {
                            frames.push(tp.clone());
                        }
                        self.broadcast_orb_frames(&claimer, &orb.dimension, (claimer == *actor).then_some(actor), &[tp]);
                    } else {
                        near.push(&orb.dimension, orb.x, orb.z, tp, &mut frames);
                    }
                }
            } else {
                orb.y -= orbs::GRAVITY_PER_TICK;
                let tp = (
                    PACKET_TELEPORT_ENTITY,
                    teleport_entity_payload(orb.entity_id, orb.x, orb.y, orb.z, 0.0, 0.0, false),
                );
                if let Some(claimer) = claimed {
                    if claimer == *actor {
                        frames.push(tp.clone());
                    }
                    self.broadcast_orb_frames(&claimer, &orb.dimension, (claimer == *actor).then_some(actor), &[tp]);
                } else {
                    near.push(&orb.dimension, orb.x, orb.z, tp, &mut frames);
                }
            }
            let owner = if let Some(claimer) = claimed {
                (orb.age_ticks >= orbs::PICKUP_DELAY_TICKS).then_some(claimer)
            } else if orb.age_ticks >= orbs::PICKUP_DELAY_TICKS {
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
                // 先在玩家分片锁内更新经验，释放锁后再 deliver_to_player（避免重入同一分片自死锁）。
                let xp = {
                    let mut players = self.players.lock_shard(&picker);
                    players.get_mut(&picker).map(|session| {
                        let total = xp_total_for_level_progress(session.xp_level, session.xp_progress)
                            + orb.amount;
                        let (progress, level, total) = xp_state_for_total(total);
                        session.xp_progress = progress;
                        session.xp_level = level;
                        session.xp_total = total;
                        session.last_xp_sent = (progress, level, total);
                        (
                            PACKET_SET_EXPERIENCE,
                            set_experience_payload(progress, level, total),
                        )
                    })
                };
                if let Some(xp) = xp {
                    frames.push(xp.clone());
                    self.deliver_to_player(actor, &picker, &vec![xp], &mut frames);
                }
                let rem = vec![(
                    PACKET_REMOVE_ENTITIES,
                    remove_entities_payload(&[orb.entity_id]),
                )];
                frames.extend(rem.iter().cloned());
                if let Some(claimer) = claimed {
                    self.broadcast_orb_frames(&claimer, &orb.dimension, (claimer == *actor).then_some(actor), &rem);
                } else {
                    near.push_all(&orb.dimension, orb.x, orb.z, &rem, &mut frames);
                }
            } else {
                // 3 格内吸附靠近玩家。
                {
                    let attract = if let Some(claimer) = claimed {
                        self.players
                            .lock_shard(&claimer)
                            .get(&claimer)
                            .filter(|s| s.dimension == orb.dimension && !s.survival.dead)
                            .map(|s| (s.position.0 - orb.x, s.position.2 - orb.z))
                    } else {
                        self.players.fold_shards(None, |found, players| {
                        found.or_else(|| {
                            players
                                .values()
                                .filter(|s| s.dimension == orb.dimension && !s.survival.dead)
                                .map(|s| (s.position.0 - orb.x, s.position.2 - orb.z))
                                .find(|(dx, dz)| {
                                    dx * dx + dz * dz <= orbs::ATTRACT_RADIUS.powi(2)
                                })
                        })
                    })
                    };
                    if let Some((dx, dz)) = attract {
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
                        if claimed.is_none() || claimed == Some(*actor) {
                            frames.push(tp.clone());
                        }
                        if let Some(claimer) = claimed {
                            self.broadcast_orb_frames(&claimer, &orb.dimension, (claimer == *actor).then_some(actor), &[tp]);
                        } else {
                            near.push(&orb.dimension, orb.x, orb.z, tp, &mut frames);
                        }
                    }
                }
                self.xp_orbs.insert(orb);
            }
        }
        near.flush(self, actor, tick);
        frames
    }

    /// 按 Folia 区域桶推进自然生物 AI：敌对追击/攻击玩家、被动游荡、白天灼烧。
    pub fn tick_natural_mob_ai_for(
        &self,
        actor: &Uuid,
        tick: u64,
        buckets: Option<Vec<usize>>,
    ) -> ReplyFrames {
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
        struct MobPlayerHit {
            uuid: Uuid,
            damage: f32,
            origin: (f64, f64, f64),
            disabling_axe: bool,
        }
        let mut player_hits: Vec<MobPlayerHit> = Vec::new();
        // 原版 EntityEvent.STOP_ATTACKING(5)：不足 5 tick 的挥臂结束后复位客户端攻击姿态。
        {
            let mut attacking = ATTACKING_MOBS
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let addr = self.world_addr();
            let alive_ids: std::collections::HashSet<i32> = self
                .natural_mobs
                .snapshot_all()
                .into_iter()
                .map(|mob| mob.entity_id)
                .collect();
            let due: Vec<(usize, i32)> = attacking
                .iter()
                .filter(|((world_addr, entity_id), started)| {
                    *world_addr == addr
                        && (tick.saturating_sub(**started) >= MOB_ATTACK_ANIM_TICKS
                            || !alive_ids.contains(entity_id))
                })
                .map(|(key, _)| *key)
                .collect();
            for key in due {
                attacking.remove(&key);
                let stop = (
                    PACKET_ENTITY_EVENT,
                    entity_event_payload(key.1, ENTITY_EVENT_STOP_ATTACKING),
                );
                frames.push(stop.clone());
                broadcast.push(stop);
            }
        }
        for bucket in bucket_list {
            if !self.natural_mobs.claim_ai_tick(bucket, tick) {
                continue;
            }
            for mut mob in self.natural_mobs.snapshot(bucket) {
                let mut remove = false;
                // 白天露天灼烧（下雨与关闭昼夜循环时豁免）。
                if mob.hostile
                    && tick.is_multiple_of(20)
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
                    && tick.is_multiple_of(20)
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
                        let resist = self.incoming_damage_multiplier(&uuid);
                        player_hits.push(MobPlayerHit {
                            uuid,
                            damage: spawning::mob_attack_damage(mob.entity_type) * resist,
                            origin: (mob.x, mob.y + 0.9, mob.z),
                            disabling_axe: mob_attack_disables_shield(mob.entity_type),
                        });
                        // 原版 EntityEvent.START_ATTACKING(4)：客户端播放怪物挥臂攻击动画。
                        let swing = (
                            PACKET_ENTITY_EVENT,
                            entity_event_payload(mob.entity_id, ENTITY_EVENT_START_ATTACKING),
                        );
                        frames.push(swing.clone());
                        broadcast.push(swing);
                        ATTACKING_MOBS
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .insert((self.world_addr(), mob.entity_id), tick);
                    }
                // 生物碰撞体高 2 格：逐轴移动并阻挡穿墙，允许沿墙滑行。
                let solid_at = |world: &Self, x: f64, y: i32, z: f64| -> bool {
                    world
                        .get_block_in(&mob.dimension, x.floor() as i32, y, z.floor() as i32)
                        .and_then(|id| world.registry.block_state_name(id))
                        .is_some_and(|name| {
                            !matches!(
                                name.split('[').next().unwrap_or(name),
                                "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
                            ) && crate::fluid::fluid_at(name).is_none()
                        })
                };
                let by = mob.y.floor() as i32;
                let can_stand = |world: &Self, x: f64, z: f64| {
                    !solid_at(world, x, by, z) && !solid_at(world, x, by + 1, z)
                };
                let mut new_x = mob.x;
                let mut new_z = mob.z;
                if can_stand(self, nx, new_z) && self.player_can_place(&mob.dimension, nx.floor() as i32, by, new_z.floor() as i32) {
                    new_x = nx;
                }
                if can_stand(self, new_x, nz) && self.player_can_place(&mob.dimension, new_x.floor() as i32, by, nz.floor() as i32) {
                    new_z = nz;
                }
                // 重力与落地：脚下无支撑时下落，落到固体顶面停住。
                let ground_below = solid_at(self, new_x, by - 1, new_z);
                let mut new_y = mob.y;
                if ground_below {
                    let rest = (by - 1) as f64 + 1.0;
                    if new_y > rest {
                        new_y = rest;
                    }
                } else {
                    new_y -= 0.08;
                }
                let moved = (new_x - mob.x).abs() > 0.001
                    || (new_y - mob.y).abs() > 0.001
                    || (new_z - mob.z).abs() > 0.001;
                let turned = (yaw - mob.yaw).abs() > 1.0;
                if moved || turned {
                    mob.x = new_x;
                    mob.y = new_y;
                    mob.z = new_z;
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
                    // 仅当驱动 tick 的玩家确实在实体追踪范围内时回传帧，避免给未知实体发更新。
                    let actor_tracks = self
                        .players
                        .lock_shard(actor)
                        .get(actor)
                        .is_some_and(|s| {
                            s.dimension == mob.dimension
                                && (s.center.0 - (mob.x.floor() as i32).div_euclid(16)).abs()
                                    <= PLAYER_TRACKING_CHUNKS
                                && (s.center.1 - (mob.z.floor() as i32).div_euclid(16)).abs()
                                    <= PLAYER_TRACKING_CHUNKS
                        });
                    if actor_tracks {
                        frames.push(tp.clone());
                    }
                    self.broadcast_near_position(actor, &mob.dimension, mob.x, mob.z, &[tp]);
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
        for hit in player_hits {
            let (actor_frames, damage_broadcast, death) = self.resolve_player_hit(
                actor,
                &hit.uuid,
                hit.damage,
                Some(hit.origin),
                DAMAGE_TYPE_MOB_ATTACK,
                -1,
                -1,
                hit.disabling_axe,
                tick,
            );
            frames.extend(actor_frames);
            self.broadcast_except(&hit.uuid, &damage_broadcast);
            self.apply_death_event(&hit.uuid, death, &mut frames);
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

#[cfg(test)]
mod p2_tests {
    use super::*;
    use super::tests_common::*;

    fn place_viewer(world: &Arc<PlayWorld>, uuid: Uuid, dimension: &str, cx: i32, cz: i32) {
        world.spawn_frames_for(&uuid, &format!("p2_{}", uuid.as_u128()));
        {
            let mut players = world.players.lock_shard(&uuid);
            let session = players.get_mut(&uuid).unwrap();
            session.dimension = dimension.to_string();
            session.center = (cx, cz);
            session.position = ((cx * 16 + 8) as f64 + 0.5, 64.0, (cz * 16 + 8) as f64 + 0.5);
        }
        // 排空入服产生的广播，确保后续计数只来自被测 tick。
        let _ = world.on_tick_for(&uuid, 0);
    }

    fn drain_tick(world: &Arc<PlayWorld>, uuid: &Uuid, tick: u64) -> ReplyFrames {
        world.on_tick_for(uuid, tick)
    }

    #[test]
    fn projectile_broadcasts_by_own_chunk_and_gates_actor_frames() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        world.insert_chunk(
            OVERWORLD,
            20,
            0,
            ChunkData::void(20, 0, world.registry()),
        );
        let alice = Uuid::from_u128(9101);
        let bob = Uuid::from_u128(9102);
        let near = Uuid::from_u128(9103);
        let carol = Uuid::from_u128(9104);
        let dave = Uuid::from_u128(9105);
        let erin = Uuid::from_u128(9106);
        place_viewer(&world, alice, OVERWORLD, 0, 0); // 驱动者：距珍珠 20 区块
        place_viewer(&world, bob, OVERWORLD, 16, 0); // 恰好 4 区块边界：可见
        place_viewer(&world, near, OVERWORLD, 20, 0); // 与珍珠同区块：可见
        place_viewer(&world, carol, OVERWORLD, 1, 0); // 驱动者附近但距珍珠 19 区块：0 帧
        place_viewer(&world, dave, OVERWORLD, 25, 0); // 距珍珠 5 区块：0 帧
        place_viewer(&world, erin, crate::dimension::THE_NETHER, 20, 0); // 异维度：0 帧

        let id = world.projectiles.allocate_id();
        let mut p = Projectile::launch(
            id,
            alice,
            OVERWORLD,
            ProjectileKind::EnderPearl,
            20.0 * 16.0 + 8.5,
            70.0,
            8.5,
            0.0,
            0.0,
        );
        p.vx = 0.0;
        p.vy = 0.0;
        p.vz = 0.0;
        world.projectiles.insert(p.clone());

        let own = world.tick_projectiles_for(&alice, 1);
        assert_eq!(frame_count(&own, PACKET_TELEPORT_ENTITY), 0);
        assert_eq!(
            frame_count(&drain_tick(&world, &bob, 1), PACKET_TELEPORT_ENTITY),
            1,
            "4 区块边界上的同维度观众必须每 tick 收到 1 帧"
        );
        assert_eq!(
            frame_count(&drain_tick(&world, &near, 1), PACKET_TELEPORT_ENTITY),
            1
        );
        assert_eq!(
            frame_count(&drain_tick(&world, &carol, 1), PACKET_TELEPORT_ENTITY),
            0,
            "驱动者附近但实体 64 格外必须 0 帧"
        );
        assert_eq!(
            frame_count(&drain_tick(&world, &dave, 1), PACKET_TELEPORT_ENTITY),
            0
        );
        assert_eq!(
            frame_count(&drain_tick(&world, &erin, 1), PACKET_TELEPORT_ENTITY),
            0,
            "异维度观众必须 0 帧"
        );

        // 超时移除同样按珍珠自身坐标裁剪。
        let mut aged = world.projectiles.remove(OVERWORLD, id).unwrap();
        aged.age_ticks = 199;
        world.projectiles.insert(aged);
        let own2 = world.tick_projectiles_for(&alice, 2);
        assert_eq!(frame_count(&own2, PACKET_REMOVE_ENTITIES), 0);
        assert_eq!(
            frame_count(&drain_tick(&world, &bob, 2), PACKET_REMOVE_ENTITIES),
            1
        );
        assert_eq!(
            frame_count(&drain_tick(&world, &carol, 2), PACKET_REMOVE_ENTITIES),
            0
        );
        assert_eq!(
            frame_count(&drain_tick(&world, &dave, 2), PACKET_REMOVE_ENTITIES),
            0
        );
    }

    #[test]
    fn viewer_index_matches_direct_near_position_filter() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let actor = Uuid::from_u128(9500);
        place_viewer(&world, actor, OVERWORLD, 0, 0);
        place_viewer(&world, Uuid::from_u128(9501), OVERWORLD, 4, 0); // 4 区块边界
        place_viewer(&world, Uuid::from_u128(9502), OVERWORLD, 5, 0); // 5 区块外
        place_viewer(&world, Uuid::from_u128(9503), crate::dimension::THE_NETHER, 0, 0);
        let index = ViewerIndex::build(&world);
        for (dim, bcx, bcz) in [
            (OVERWORLD, 0, 0),
            (OVERWORLD, 4, 0),
            (OVERWORLD, -4, 0),
            (OVERWORLD, 5, 0),
            (crate::dimension::THE_NETHER, 0, 0),
        ] {
            let mut expected: Vec<Uuid> = world.players.fold_shards(Vec::new(), |mut out, map| {
                out.extend(
                    map.iter()
                        .filter(|(id, s)| {
                            **id != actor
                                && s.dimension == dim
                                && (s.center.0 - bcx).abs() <= PLAYER_TRACKING_CHUNKS
                                && (s.center.1 - bcz).abs() <= PLAYER_TRACKING_CHUNKS
                        })
                        .map(|(id, _)| *id),
                );
                out
            });
            expected.sort();
            let mut actual: Vec<Uuid> = index.viewers_for(dim, bcx, bcz, &actor).into_owned();
            actual.sort();
            assert_eq!(actual, expected, "viewers for ({dim}, {bcx}, {bcz})");
        }
    }

    #[test]
    fn projectile_region_buckets_advance_independently_and_dedup_per_tick() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let actor = Uuid::from_u128(9600);
        place_viewer(&world, actor, OVERWORLD, 0, 0);
        let bucket_a = region_tick_bucket(OVERWORLD, 0, 0);
        let (bucket_b, coord_b) = (1..64)
            .map(|cx| (region_tick_bucket(OVERWORLD, cx, 0), cx))
            .find(|(bucket, _)| *bucket != bucket_a)
            .unwrap();
        let id_a = world.projectiles.allocate_id();
        let id_b = world.projectiles.allocate_id();
        world.projectiles.insert(Projectile::launch(
            id_a,
            actor,
            OVERWORLD,
            ProjectileKind::EnderPearl,
            8.5,
            70.0,
            8.5,
            0.0,
            0.0,
        ));
        world.projectiles.insert(Projectile::launch(
            id_b,
            actor,
            OVERWORLD,
            ProjectileKind::EnderPearl,
            coord_b as f64 * 16.0 + 8.5,
            70.0,
            8.5,
            0.0,
            0.0,
        ));
        let age = |world: &Arc<PlayWorld>, id: i32| {
            world
                .projectiles
                .snapshot()
                .into_iter()
                .find(|p| p.entity_id == id)
                .unwrap()
                .age_ticks
        };
        let before_a = age(&world, id_a);
        let before_b = age(&world, id_b);
        world.tick_projectiles_for_bucket(&actor, 1, Some(vec![bucket_a]));
        assert_eq!(age(&world, id_a), before_a + 1);
        assert_eq!(age(&world, id_b), before_b, "未认领桶不应推进");
        // 同一 tick 重复认领同一桶不重复推进。
        world.tick_projectiles_for_bucket(&actor, 1, Some(vec![bucket_a]));
        assert_eq!(age(&world, id_a), before_a + 1);
        // 另一区域桶在同一 tick 可由另一 worker 独立推进。
        world.tick_projectiles_for_bucket(&actor, 1, Some(vec![bucket_b]));
        assert_eq!(age(&world, id_b), before_b + 1);
        assert_eq!(age(&world, id_a), before_a + 1);
    }

    #[test]
    fn viewer_index_rebuilds_on_new_tick() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let actor = Uuid::from_u128(9700);
        let bob = Uuid::from_u128(9701);
        place_viewer(&world, actor, OVERWORLD, 0, 0);
        place_viewer(&world, bob, OVERWORLD, 10, 0);
        let id = world.projectiles.allocate_id();
        let mut p = Projectile::launch(
            id,
            actor,
            OVERWORLD,
            ProjectileKind::EnderPearl,
            8.5,
            70.0,
            8.5,
            0.0,
            0.0,
        );
        p.vx = 0.0;
        p.vy = 0.0;
        p.vz = 0.0;
        world.projectiles.insert(p);
        world.tick_projectiles_for(&actor, 1);
        assert_eq!(
            frame_count(&drain_tick(&world, &bob, 1), PACKET_TELEPORT_ENTITY),
            0
        );
        {
            let mut players = world.players.lock_shard(&bob);
            players.get_mut(&bob).unwrap().center = (0, 0);
        }
        world.tick_projectiles_for(&actor, 2);
        assert_eq!(
            frame_count(&drain_tick(&world, &bob, 2), PACKET_TELEPORT_ENTITY),
            1,
            "新 tick 观众索引必须反映玩家中心变化"
        );
    }

    #[test]
    fn pearl_ground_probe_matches_full_384_layer_scan() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let stone = Registry::get().block_state_id("minecraft:stone").unwrap();
        // 混合地形：低地面、缺失列、悬顶、高柱。
        for x in 4..=12 {
            for z in 4..=12 {
                if (x + z) % 3 != 0 {
                    world.set_block_in(OVERWORLD, x, 16, z, stone).unwrap();
                }
            }
        }
        world.set_block_in(OVERWORLD, 8, 40, 8, stone).unwrap();
        world.set_block_in(OVERWORLD, 9, 63, 9, stone).unwrap();
        world.set_block_in(OVERWORLD, 7, 30, 7, stone).unwrap();

        for (tx, tz) in [(8, 8), (9, 9), (7, 7), (5, 5), (12, 12), (0, 0)] {
            let full = (MIN_Y..MIN_Y + crate::codec::CHUNK_HEIGHT)
                .rev()
                .find(|&y| {
                    world
                        .get_block_in(OVERWORLD, tx, y, tz)
                        .is_some_and(|state| state != AIR_STATE_ID as u32)
                })
                .map(|y| y + 1)
                .unwrap_or(MIN_Y + 1);
            assert_eq!(world.spawn_y_in(OVERWORLD, tx, tz), full);
            for ty in [MIN_Y, -63, 15, 16, 17, 30, 40, 41, 63, 64, 70, 319] {
                let probe = world.pearl_ground_y_in(OVERWORLD, tx, tz, ty);
                assert_eq!(probe, full, "column ({tx},{tz}) ty={ty}");
                let probe_safe = if ty <= probe { probe } else { ty + 1 };
                let full_safe = if ty <= full { full } else { ty + 1 };
                assert_eq!(probe_safe, full_safe, "safe_y ({tx},{tz}) ty={ty}");
            }
        }
    }

    #[test]
    fn unclaimed_drops_and_xp_orbs_use_entity_chunk_broadcast() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        world.insert_chunk(
            OVERWORLD,
            20,
            0,
            ChunkData::void(20, 0, world.registry()),
        );
        let alice = Uuid::from_u128(9201);
        let bob = Uuid::from_u128(9202);
        let carol = Uuid::from_u128(9203);
        place_viewer(&world, alice, OVERWORLD, 0, 0);
        place_viewer(&world, bob, OVERWORLD, 16, 0);
        place_viewer(&world, carol, OVERWORLD, 1, 0);

        // 未认领经验球（在线 <32）。
        world.spawn_xp_orb_for(&alice, OVERWORLD, 328.0, 70.0, 8.0, 5, &mut Vec::new());
        let orb = world.xp_orbs.snapshot()[0].clone();
        assert_eq!(orb.claimant, None);
        let own = world.tick_xp_orbs_for(&alice, 1);
        assert_eq!(frame_count(&own, PACKET_TELEPORT_ENTITY), 0);
        assert_eq!(
            frame_count(&drain_tick(&world, &bob, 1), PACKET_TELEPORT_ENTITY),
            1
        );
        assert_eq!(
            frame_count(&drain_tick(&world, &carol, 1), PACKET_TELEPORT_ENTITY),
            0
        );

        // 普通掉落物沿用同一实体坐标裁剪（先移除经验球，避免叠加其下落帧）。
        world.xp_orbs.remove(OVERWORLD, orb.entity_id);
        let item = Registry::get().item_id("minecraft:apple").unwrap();
        let drop_id = world.dropped_items.allocate_id();
        world.dropped_items.insert(drops::DroppedItem {
            entity_id: drop_id,
            uuid: DropStore::stable_uuid(drop_id),
            dimension: OVERWORLD.to_string(),
            stack: ItemStack::new(item, 1),
            x: 328.5,
            y: 64.5,
            z: 8.5,
            age_ticks: 0,
            on_ground: true,
            motion: (0.0, 0.0, 0.0),
        });
        let own2 = world.tick_dropped_items_for(&alice, 2);
        assert_eq!(frame_count(&own2, PACKET_TELEPORT_ENTITY), 0);
        assert_eq!(
            frame_count(&drain_tick(&world, &bob, 2), PACKET_TELEPORT_ENTITY),
            1
        );
        assert_eq!(
            frame_count(&drain_tick(&world, &carol, 2), PACKET_TELEPORT_ENTITY),
            0
        );
    }
}
