//! 流体/氧气/随机刻/红石/受管实体行为 tick（`PlayWorld` 分片实现）。

use std::cell::Cell;
use std::sync::{OnceLock, RwLock};

use super::*;
use crate::codec::{ENTITY_DATA_INT, set_entity_data_payload, write_varint};

/// 26.4.1 `Entity.DATA_AIR_SUPPLY_ID`：entity data index=1，INT(VarInt) 序列化器。
/// 协议 779 无独立 `minecraft:set_air` 包，客户端气泡条由该实体数据字段驱动。
const ENTITY_DATA_AIR_INDEX: u8 = 1;
const MAX_AIR: i32 = 300;
const AIR_RECOVERY_PER_TICK: i32 = 4;
const DROWN_DAMAGE_INTERVAL_TICKS: u64 = 20;
const DROWN_DAMAGE: f32 = 2.0;
const PLAYER_EYE_HEIGHT: f64 = 1.62;
const MAX_FLUID_POSITIONS_PER_TICK: usize = 512;

#[derive(Debug, Clone, Copy)]
struct AirState {
    air: i32,
    drown_ticks: u64,
    last_tick: Option<u64>,
    was_dead: bool,
}

impl Default for AirState {
    fn default() -> Self {
        Self {
            air: MAX_AIR,
            drown_ticks: 0,
            last_tick: None,
            was_dead: false,
        }
    }
}

/// 氧气状态按 `(PlayWorld 实例地址, UUID)` 隔离，避免在 core.rs/session.rs 增字段。
/// 使用 RwLock：稳态（非水下且空气已满）走共享读锁，消除每 tick 60K 次写锁争用。
static PLAYER_AIR_STATES: OnceLock<[RwLock<HashMap<(usize, Uuid), AirState>>; 16]> =
    OnceLock::new();

fn air_states(uuid: &Uuid) -> &'static RwLock<HashMap<(usize, Uuid), AirState>> {
    let shards = PLAYER_AIR_STATES
        .get_or_init(|| std::array::from_fn(|_| RwLock::new(HashMap::new())));
    &shards[uuid.as_u128() as usize % 16]
}

/// 构造 779 `minecraft:set_entity_data` 氧气同步帧（等价于旧版 `ClientboundSetAirPacket`）。
pub(super) fn entity_air_payload(entity_id: i32, air: i32) -> Vec<u8> {
    let mut value = Vec::with_capacity(2);
    write_varint(&mut value, air);
    set_entity_data_payload(entity_id, &[(ENTITY_DATA_AIR_INDEX, ENTITY_DATA_INT, value)])
}

// 防止 `step_redstone_queue` 内的 `set_block_in` 递归触发同步传播。
thread_local! {
    static REDSTONE_PROPAGATING: Cell<bool> = const { Cell::new(false) };
}

impl PlayWorld {
    fn requeue_fluid_pos(&self, dimension: &str, x: i32, y: i32, z: i32) {
        self.fluid_queue
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert((dimension.to_string(), x, y, z));
    }

    /// 世界流体推进：每 tick 至多处理 512 个排队位置；
    /// 源/流动方块按重力优先、水平 level 衰减扩散，无上游支撑的流动方块消散为空气。
    /// 未到推进间隔的位置重新入队，绝不因间隔判定而丢弃。
    pub fn tick_fluids_for(&self, actor: &Uuid, tick: u64) -> ReplyFrames {
        let last = self.last_fluid_tick.swap(tick, Ordering::Relaxed);
        if last == tick {
            return Vec::new();
        }
        let batch: Vec<(String, i32, i32, i32)> = {
            let mut queue = self.fluid_queue.lock().unwrap_or_else(|e| e.into_inner());
            let taken: Vec<_> = queue
                .iter()
                .take(MAX_FLUID_POSITIONS_PER_TICK)
                .cloned()
                .collect();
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
            let above_name = self
                .get_block_in(&dimension, x, y + 1, z)
                .and_then(|id| self.registry.block_state_name(id));
            let neighbor_states: Vec<(u8, &str)> = fluid::NEIGHBORS
                .into_iter()
                .filter_map(|(dx, dy, dz)| {
                    self.get_block_in(&dimension, x + dx, y + dy, z + dz)
                        .and_then(|id| self.registry.block_state_name(id))
                        .map(|n| (1_u8, n))
                })
                .collect();
            if level > 0
                && !fluid::has_flow_support_from_above(kind, level, above_name, &neighbor_states)
            {
                if self.set_block_in(&dimension, x, y, z, air).is_some() {
                    out.entry(dimension.clone())
                        .or_default()
                        .push((PACKET_BLOCK_UPDATE, block_update_payload((x, y, z), air)));
                    self.enqueue_fluid(&dimension, x, y, z);
                }
                continue;
            }
            if !tick.is_multiple_of(kind.tick_interval()) {
                self.requeue_fluid_pos(&dimension, x, y, z);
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
                    // 水/熔岩接触：源熔岩生成黑曜石，其余生成圆石。
                    if let Some((other, other_level)) = fluid::fluid_at(target_name)
                        && other != kind
                    {
                        let result_name = if (kind == fluid::FluidKind::Water && other_level == 0)
                            || (kind == fluid::FluidKind::Lava && level == 0)
                        {
                            "minecraft:obsidian"
                        } else {
                            "minecraft:cobblestone"
                        };
                        if let Some(result_state) = self.registry.block_state_id(result_name)
                            && result_state != target_state
                            && self.set_block_in(&dimension, tx, ty, tz, result_state).is_some()
                        {
                            out.entry(dimension.clone()).or_default().push((
                                PACKET_BLOCK_UPDATE,
                                block_update_payload((tx, ty, tz), result_state),
                            ));
                            self.enqueue_fluid(&dimension, tx, ty, tz);
                        }
                    }
                    continue;
                }
                // 原版 FluidState.canBeReplacedWith：同类流动水仅允许更低 level（更大流量）覆盖。
                if let Some((other_kind, target_level)) = fluid::fluid_at(target_name)
                    && other_kind == kind
                    && target_level > 0
                    && new_level >= target_level
                {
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
            // 源/有效流动方块保持排队，便于邻近方块被破坏后立即重新评估扩散。
            self.requeue_fluid_pos(&dimension, x, y, z);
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

    fn position_is_underwater(&self, dimension: &str, position: (f64, f64, f64)) -> bool {
        let eye_y = (position.1 + PLAYER_EYE_HEIGHT).floor() as i32;
        self.get_block_in(dimension, position.0.floor() as i32, eye_y, position.2.floor() as i32)
            .and_then(|id| self.registry.block_state_name(id))
            .is_some_and(fluid::is_water_state)
    }

    /// 玩家眼睛所在方块是否浸没在水中（含水logged 方块）。
    pub fn is_underwater(&self, uuid: &Uuid) -> bool {
        let players = self.players.lock_shard(uuid);
        let Some(session) = players.get(uuid) else {
            return false;
        };
        self.position_is_underwater(&session.dimension, session.position)
    }

    pub fn player_air(&self, uuid: &Uuid) -> i32 {
        let key = (self as *const Self as usize, *uuid);
        air_states(uuid)
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
            .map_or(MAX_AIR, |state| state.air)
    }

    /// 生成/重生时主动下发一次当前氧气值，确保客户端气泡条初始化。
    pub fn air_sync_frame(&self, uuid: &Uuid) -> ReplyFrames {
        let key = (self as *const Self as usize, *uuid);
        {
            let mut states = air_states(uuid)
                .write()
                .unwrap_or_else(|e| e.into_inner());
            states.insert(key, AirState::default());
        }
        vec![(
            PACKET_SET_ENTITY_DATA,
            entity_air_payload(self.player_entity_id(uuid), MAX_AIR),
        )]
    }

    /// 玩家氧气系统：水下每 tick -1，离水每 tick +4（上限 300）；
    /// 归零后每 20 tick 造成 2 点溺水伤害，氧气变化时发送 `set_entity_data` 同步气泡条。
    pub fn tick_air_for(&self, actor: &Uuid, tick: u64) -> ReplyFrames {
        // 红石推进由 `tick_redstone_for`（每 tick 按分桶恰好一次）承担，避免 1000 玩家重复收敛。
        let (underwater, survival_like, dead) = {
            let players = self.players.lock_shard(actor);
            let Some(session) = players.get(actor) else {
                air_states(actor)
                    .write()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&(self as *const Self as usize, *actor));
                return Vec::new();
            };
            // 与 `is_underwater` 一致的 players -> chunk 锁序，避免克隆 dimension String。
            (
                self.position_is_underwater(&session.dimension, session.position),
                session.game_mode.is_survival_like(),
                session.survival.dead,
            )
        };

        let key = (self as *const Self as usize, *actor);
        // 稳态快速路径：非水下且空气/溺水计数/死亡标记均无变化时不抢写锁，
        // 仅保留每 20 tick 的气泡条同步帧（与原版 should_sync 判定一致）。
        if !underwater {
            let states = air_states(actor);
            let steady = {
                let guard = states.read().unwrap_or_else(|e| e.into_inner());
                guard.get(&key).is_some_and(|state| {
                    state.air == MAX_AIR
                        && state.drown_ticks == 0
                        && state.was_dead == dead
                        && state.last_tick.is_none_or(|last| tick >= last)
                })
            };
            if steady {
                return if tick.is_multiple_of(20) {
                    vec![(
                        PACKET_SET_ENTITY_DATA,
                        entity_air_payload(self.player_entity_id(actor), MAX_AIR),
                    )]
                } else {
                    Vec::new()
                };
            }
        }
        let (air, should_damage, should_sync) = {
            let mut states = air_states(actor)
                .write()
                .unwrap_or_else(|e| e.into_inner());
            let state = states.entry(key).or_default();
            if state.last_tick.is_none_or(|last| tick < last) || (state.was_dead && !dead) {
                *state = AirState::default();
            }
            state.last_tick = Some(tick);
            state.was_dead = dead;
            let previous = state.air;
            let mut damage = false;
            if dead {
                state.air = MAX_AIR;
                state.drown_ticks = 0;
            } else if underwater {
                state.air = (state.air - 1).max(0);
                if state.air == 0 && survival_like {
                    state.drown_ticks += 1;
                    if state.drown_ticks >= DROWN_DAMAGE_INTERVAL_TICKS {
                        state.drown_ticks = 0;
                        damage = true;
                    }
                } else {
                    state.drown_ticks = 0;
                }
            } else {
                state.air = (state.air + AIR_RECOVERY_PER_TICK).min(MAX_AIR);
                state.drown_ticks = 0;
            }
            let sync = previous != state.air || tick.is_multiple_of(20);
            (state.air, damage, sync)
        };
        if should_damage {
            let mut players = self.players.lock_shard(actor);
            if let Some(session) = players.get_mut(actor)
                && session.game_mode.is_survival_like()
                && !session.survival.dead
            {
                session.survival.damage(DROWN_DAMAGE);
            }
        }
        if should_sync {
            return vec![(
                PACKET_SET_ENTITY_DATA,
                entity_air_payload(self.player_entity_id(actor), air),
            )];
        }
        Vec::new()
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
        let speed = self.rules_snapshot_fast().random_tick_speed;
        if speed <= 0 {
            return Vec::new();
        }
        let chunks: Vec<(String, i32, i32)> = self
            .all_chunk_coords()
            .into_iter()
            .filter(|(dimension, cx, cz)| {
                buckets.contains(&region_tick_bucket(dimension, *cx, *cz))
            })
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

    fn state_name_at(&self, dimension: &str, x: i32, y: i32, z: i32) -> Option<String> {
        self.get_block_in(dimension, x, y, z)
            .and_then(|id| self.registry.block_state_name(id))
            .map(str::to_string)
    }

    /// Wiki "Redstone comparator § Fullness of containers"：按容器内物品填充度计算 0..=15 模拟信号。
    fn container_signal_at(&self, dimension: &str, x: i32, y: i32, z: i32, base: &str) -> u8 {
        if !redstone::is_comparator_readable_container(base) {
            return 0;
        }
        let Some(entity) = self.block_entity(dimension, x, y, z) else {
            return 0;
        };
        let items = entity.items(self.registry);
        let counts: Vec<u32> = items.iter().map(|slot| slot.count.max(0) as u32).collect();
        let max_stacks: Vec<u32> = items
            .iter()
            .map(|slot| {
                let name = self
                    .registry
                    .item(slot.item)
                    .map(|info| info.name)
                    .unwrap_or("");
                redstone::max_stack_size_for_item(name)
            })
            .collect();
        redstone::container_analog_signal(&counts, &max_stacks)
    }

    /// 陷阱箱访问数信号（Wiki "Trapped Chest"）：被玩家/铜傀儡打开时输出访问者数（0..=15）。
    /// 当方块实体携带 `OpenCount`/`open_count` 字段时按该值输出；未打开时为 0。
    /// 注意：此数字信号不会用于比较器后沿输入（比较器只读取容器填充度）。
    fn trapped_chest_open_signal(&self, dimension: &str, x: i32, y: i32, z: i32) -> u8 {
        let Some(entity) = self.block_entity(dimension, x, y, z) else {
            return 0;
        };
        if entity.id != "minecraft:trapped_chest" {
            return 0;
        }
        let qexed_nbt::Tag::Compound(map) = &entity.nbt else {
            return 0;
        };
        let value = map
            .get("OpenCount")
            .or_else(|| map.get("open_count"))
            .and_then(|tag| match tag {
                qexed_nbt::Tag::Int(v) => Some(*v),
                qexed_nbt::Tag::Short(v) => Some(i32::from(*v)),
                qexed_nbt::Tag::Byte(v) => Some(i32::from(*v)),
                _ => None,
            })
            .unwrap_or(0);
        value.clamp(0, 15) as u8
    }

    /// 比较器后沿输入信号：比较器模式用容器填充度（原版 `hasAnalogOutputSignal`
    /// 无条件覆盖数字信号，故陷阱箱打开时不激活背朝它的比较器），
    /// 中继器模式用数字强信号（陷阱箱打开时以访问数激活背朝它的中继器）。
    /// 若后方为红石导体，再与导体后一格信号取最大（原版 `DiodeBlock.getInputSignal`）。
    fn diode_rear_input(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        facing: &str,
        analog: bool,
    ) -> u8 {
        let (dx, dy, dz) = redstone::facing_offset(facing);
        let (bx, by, bz) = (x - dx, y - dy, z - dz);
        let Some(back_name) = self.state_name_at(dimension, bx, by, bz) else {
            return 0;
        };
        let (back_base, _) = redstone::parse_state_name(&back_name);
        if analog && redstone::is_comparator_readable_container(back_base) {
            return self.container_signal_at(dimension, bx, by, bz, back_base);
        }
        let mut input = self.neighbor_signal(dimension, bx, by, bz);
        if input < 15 && redstone::is_redstone_conductor(back_base) {
            let behind = self.neighbor_signal(dimension, bx - dx, by - dy, bz - dz);
            input = input.max(behind);
        }
        input
    }

    /// 比较器两侧输入最大值（原版只接受强供电信号，红石粉按自身功率计入）。
    fn comparator_side_input(&self, dimension: &str, x: i32, y: i32, z: i32, facing: &str) -> u8 {
        let (dx, _, dz) = redstone::facing_offset(facing);
        // 左右两侧为水平朝向向量的垂直方向。
        let left = self.neighbor_signal(dimension, x - dz, y, z + dx);
        let right = self.neighbor_signal(dimension, x + dz, y, z - dx);
        left.max(right)
    }

    /// 比较器当前目标输出（0..=15），与 `powered` 状态无关，用于计算 2 tick 后的状态更新。
    fn comparator_target_output(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        props: &std::collections::HashMap<&str, &str>,
    ) -> u8 {
        let facing = props.get("facing").copied().unwrap_or("north");
        let mode = props.get("mode").copied().unwrap_or("compare");
        let rear = self.diode_rear_input(dimension, x, y, z, facing, true);
        let side = self.comparator_side_input(dimension, x, y, z, facing);
        redstone::comparator_output_signal(rear, side, mode)
    }

    /// 邻居方块向外提供的信号强度（与纯状态函数不同，能读取比较器模拟输出与容器物品）。
    fn neighbor_signal(&self, dimension: &str, x: i32, y: i32, z: i32) -> u8 {
        let Some(name) = self.state_name_at(dimension, x, y, z) else {
            return 0;
        };
        let (base, props) = redstone::parse_state_name(&name);
        if base == "minecraft:trapped_chest" {
            return self.trapped_chest_open_signal(dimension, x, y, z);
        }
        if redstone::is_comparator(base) {
            // 原版比较器 `powered` 为 false 时输出信号为 0，延迟到期后按 OutputSignal 发射。
            if props.get("powered") != Some(&"true") {
                return 0;
            }
            return self.comparator_target_output(dimension, x, y, z, &props);
        }
        redstone::strong_signal(&name)
    }

    /// Wiki "Redstone dust" / 26.4.1 `DefaultRedstoneWireEvaluator`：
    /// `max(block_signal, incoming_wire_signal - 1)`，强信号为 15 时直接取 15；
    /// 水平方向区分上坡（导体上方红石粉）与下坡（非导体下方红石粉）。
    fn wire_target_power(&self, dimension: &str, x: i32, y: i32, z: i32) -> u8 {
        let above_name = self
            .state_name_at(dimension, x, y + 1, z)
            .unwrap_or_default();
        let above_conductor =
            redstone::is_redstone_conductor(redstone::parse_state_name(&above_name).0);
        let mut block_signal = 0_u8;
        let mut incoming_wire = 0_u8;
        for (dx, dy, dz) in redstone::NEIGHBORS {
            let (nx, ny, nz) = (x + dx, y + dy, z + dz);
            let Some(nb_name) = self.state_name_at(dimension, nx, ny, nz) else {
                continue;
            };
            let (nb_base, _) = redstone::parse_state_name(&nb_name);
            if redstone::is_redstone_wire(nb_base) {
                if dy == 0 {
                    incoming_wire = incoming_wire.max(redstone::strong_signal(&nb_name));
                }
                continue;
            }
            block_signal = block_signal.max(self.neighbor_signal(dimension, nx, ny, nz));
            if dy != 0 {
                continue;
            }
            let nb_conductor = redstone::is_redstone_conductor(nb_base);
            if nb_conductor && !above_conductor {
                if let Some(up) = self.state_name_at(dimension, nx, ny + 1, nz)
                    && redstone::is_redstone_wire(redstone::parse_state_name(&up).0)
                {
                    incoming_wire = incoming_wire.max(redstone::strong_signal(&up));
                }
            } else if !nb_conductor
                && let Some(down) = self.state_name_at(dimension, nx, ny - 1, nz)
                && redstone::is_redstone_wire(redstone::parse_state_name(&down).0)
            {
                incoming_wire = incoming_wire.max(redstone::strong_signal(&down));
            }
        }
        let from_wire = incoming_wire.saturating_sub(1);
        if block_signal >= 15 {
            15
        } else {
            block_signal.max(from_wire)
        }
    }

    /// 处理红石队列；每 tick 至多 `max_updates` 个位置，去重且无界循环不可能发生。
    fn step_redstone_queue(
        &self,
        max_updates: usize,
        out: &mut HashMap<String, ReplyFrames>,
    ) -> usize {
        let mut processed = 0_usize;
        loop {
            let pos = {
                let mut queue = self
                    .redstone_queue
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                queue.pop()
            };
            let Some((queue_dimension, x, y, z)) = pos else {
                break;
            };
            if processed >= max_updates {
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
            let next_state = if redstone::is_redstone_wire(base) {
                // 同时重算 power 与 east/north/south/west 连接属性：
                // 26.4.1 客户端依赖四向属性渲染红石粉连线，只改 power 会显示为孤立红点。
                let target = self.wire_target_power(&dimension, x, y, z);
                redstone::wire_state_from_getter(self.registry, name, target, x, y, z, |nx, ny, nz| {
                    self.state_name_at(&dimension, nx, ny, nz)
                })
            } else if redstone::is_redstone_torch(base) {
                // 火把被相邻强电源（不含红石粉/火把自身反馈）关闭，否则点亮。
                let powered = redstone::NEIGHBORS.iter().any(|&(dx, dy, dz)| {
                    self.state_name_at(&dimension, x + dx, y + dy, z + dz)
                        .is_some_and(|nb| {
                            let (nb_base, _) = redstone::parse_state_name(&nb);
                            !redstone::is_redstone_wire(nb_base)
                                && !redstone::is_redstone_torch(nb_base)
                                && self.neighbor_signal(&dimension, x + dx, y + dy, z + dz) > 0
                        })
                });
                if (props.get("lit") == Some(&"true")) == powered {
                    redstone::set_bool_prop(self.registry, name, "lit", !powered)
                } else {
                    None
                }
            } else if redstone::is_repeater(base) {
                let facing = props.get("facing").copied().unwrap_or("north");
                let (dx, _, dz) = redstone::facing_offset(facing);
                // 26.4.1 `RepeaterBlock.isLocked` → `DiodeBlock.getAlternateSignal` →
                // `SignalGetter.getControlInputSignal(pos, sideDir, true)`：
                // 仅左右侧的输出中中继器/比较器（`DiodeBlock`，直接强供）可锁定。
                // 注：qexed 红石状态中 `facing` 表示输出方向（见 `facing_offset`），
                // 故侧向二极管的输出须指向本中继器（即 `facing == side_dir.getOpposite()`）。
                let side_dir = |sx: i32, sz: i32| -> &'static str {
                    match (sx - x, sz - z) {
                        (1, 0) => "east",
                        (-1, 0) => "west",
                        (0, 1) => "south",
                        _ => "north",
                    }
                };
                let side_locked = [(x - dz, y, z + dx), (x + dz, y, z - dx)]
                    .into_iter()
                    .any(|(sx, sy, sz)| {
                        let side = side_dir(sx, sz);
                        let expected_dir = match side {
                            "north" => "south",
                            "south" => "north",
                            "east" => "west",
                            _ => "east",
                        };
                        self.state_name_at(&dimension, sx, sy, sz)
                            .is_some_and(|side_name| {
                                let (side_base, side_props) = redstone::parse_state_name(&side_name);
                                (redstone::is_repeater(side_base)
                                    || redstone::is_comparator(side_base))
                                    && side_props.get("facing") == Some(&expected_dir)
                                    && side_props.get("powered") == Some(&"true")
                            })
                    });
                let current_locked = props.get("locked") == Some(&"true");
                if current_locked != side_locked {
                    redstone::set_bool_prop(self.registry, name, "locked", side_locked)
                } else if side_locked {
                    None
                } else {
                    let want = self.diode_rear_input(&dimension, x, y, z, facing, false) > 0;
                    let current = props.get("powered") == Some(&"true");
                    if current != want {
                        let delay = redstone::repeater_delay(&props) as u64;
                        self.schedule_repeater(
                            &dimension,
                            x,
                            y,
                            z,
                            self.world_tick.load(Ordering::Relaxed).max(1) + delay,
                            want,
                        );
                    }
                    None
                }
            } else if redstone::is_comparator(base) {
                let want = self.comparator_target_output(&dimension, x, y, z, &props) > 0;
                let current = props.get("powered") == Some(&"true");
                if current != want {
                    self.schedule_repeater(
                        &dimension,
                        x,
                        y,
                        z,
                        self.world_tick.load(Ordering::Relaxed).max(1)
                            + redstone::COMPARATOR_DELAY_TICKS,
                        want,
                    );
                }
                // 容器物品量变化时 `powered` 可能不变，但模拟输出强度会变，需驱动下游重新求值。
                self.enqueue_redstone_neighbors(&dimension, x, y, z);
                None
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
                    // 弱信号：红石粉以其功率直接驱动相邻机构，不再额外衰减。
                    let active = redstone::NEIGHBORS.iter().any(|&(dx, dy, dz)| {
                        self.neighbor_signal(&dimension, x + dx, y + dy, z + dz) > 0
                    });
                    let current = props.get(key) == Some(&"true");
                    if current == active {
                        None
                    } else {
                        let mut changes: Vec<(&str, &str)> =
                            vec![(key, if active { "true" } else { "false" })];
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
        processed
    }

    /// 在拉杆/按钮/容器变化后同步推进有界红石收敛，并把结果广播给同维度玩家，
    /// 避免等待下一个 tick 才看到红石粉连线与功率变化。
    pub(super) fn propagate_redstone_now(&self) {
        if REDSTONE_PROPAGATING.with(|flag| flag.replace(true)) {
            return;
        }
        let mut out: HashMap<String, ReplyFrames> = HashMap::new();
        self.step_redstone_queue(redstone::MAX_REDSTONE_UPDATES_PER_TICK, &mut out);
        REDSTONE_PROPAGATING.with(|flag| flag.set(false));
        for (dimension, frames) in out {
            self.broadcast_except_in(&Uuid::nil(), Some(&dimension), &frames);
        }
    }

    /// 世界每 tick 推进基础红石信号传播：电源 → 红石粉衰减 → 受电方块，
    /// 结果经 `set_block_in` 落盘并广播 `block_update`。每 tick 上限 256 个方块，防震荡。
    pub fn tick_redstone_for(&self, actor: &Uuid, tick: u64) -> ReplyFrames {
        self.world_tick.store(tick, Ordering::Relaxed);
        let mut out: HashMap<String, ReplyFrames> = HashMap::new();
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
                && off != state
                && self.set_block_in(&dimension, x, y, z, off).is_some()
            {
                out.entry(dimension.clone())
                    .or_default()
                    .push((PACKET_BLOCK_UPDATE, block_update_payload((x, y, z), off)));
                self.enqueue_redstone(&dimension, x, y, z);
            }
        }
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
                && let (_, props) = redstone::parse_state_name(name)
                && props.get("locked") != Some(&"true")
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
        if REDSTONE_PROPAGATING.with(|flag| flag.replace(true)) {
            return Vec::new();
        }
        self.step_redstone_queue(redstone::MAX_REDSTONE_UPDATES_PER_TICK, &mut out);
        REDSTONE_PROPAGATING.with(|flag| flag.set(false));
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
