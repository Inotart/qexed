//! 玩家动作、物品使用、桶/打火石与方块交互（`PlayWorld` 分片实现）。

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::sync::Mutex;

use qexed_block_behavior::{
    BehaviorContext, Direction as BehaviorDirection, Hand as BehaviorHand, PlaceSource, PlacedEvent,
    UseEvent,
};

use super::*;
use super::breaking::{dig_complete, tick_aligned_dig_duration};

/// 弓/弩/钓鱼竿 26.4.1 使用状态机（本文件子模块，避免改动 `world/mod.rs` 模块声明）。
#[path = "ranged_items.rs"]
pub mod ranged_items;

/// 方块行为分发重入上限：行为动作写回方块会再次进入 `set_block_in` 邻块分发，
/// 达上限时跳过嵌套分发，防止无限递归与注册表读锁重入。
const MAX_BEHAVIOR_DISPATCH_DEPTH: usize = 8;
thread_local! {
    static BEHAVIOR_DISPATCH_DEPTH: Cell<usize> = const { Cell::new(0) };
}

pub(super) struct BehaviorDispatchGuard;

impl BehaviorDispatchGuard {
    #[inline]
    pub(super) fn enter() -> Option<Self> {
        BEHAVIOR_DISPATCH_DEPTH.with(|depth| {
            if depth.get() >= MAX_BEHAVIOR_DISPATCH_DEPTH {
                return None;
            }
            depth.set(depth.get() + 1);
            Some(Self)
        })
    }
}

impl Drop for BehaviorDispatchGuard {
    fn drop(&mut self) {
        BEHAVIOR_DISPATCH_DEPTH.with(|depth| depth.set(depth.get().saturating_sub(1)));
    }
}

/// 核心签发 `BehaviorContext`：校验维度、世界高度与区块加载状态。
#[inline]
pub(super) fn behavior_context(
    world: &PlayWorld,
    dimension: &str,
    x: i32,
    y: i32,
    z: i32,
    state_id: u32,
    tick: u64,
    seed: u64,
) -> Option<BehaviorContext> {
    let address = world.core_block_address(dimension, x, y, z)?;
    Some(BehaviorContext {
        address,
        state_id,
        tick,
        seed,
    })
}

/// 将方块行为分发产出的帧按维度广播给同维度在线玩家（与帧出口排空一致）。
#[inline]
pub(super) fn broadcast_behavior_frames(
    world: &PlayWorld,
    dimension: &str,
    frames: &ReplyFrames,
) {
    if !frames.is_empty() {
        world.broadcast_except_in(&Uuid::nil(), Some(dimension), frames);
    }
}

/// 26.4.1 `Direction` 枚举顺序（`DOWN, UP, NORTH, SOUTH, WEST, EAST`）→ 行为方向。
#[inline]
pub(super) fn behavior_face(direction: u8) -> BehaviorDirection {
    match direction {
        0 => BehaviorDirection::Down,
        1 => BehaviorDirection::Up,
        2 => BehaviorDirection::North,
        3 => BehaviorDirection::South,
        4 => BehaviorDirection::West,
        5 => BehaviorDirection::East,
        _ => BehaviorDirection::Up,
    }
}

#[path = "jukebox.rs"]
mod jukebox;

/// 原版按住右键进食计时：单玩家进度按 `(world 地址, UUID)` 隔离。
#[derive(Debug, Clone)]
struct EatingState {
    item_name: String,
    complete_at_tick: u64,
}

const EATING_SHARDS: usize = 16;

/// 26.4.1 `Attributes.BLOCK_INTERACTION_RANGE` 默认值（`Player.blockInteractionRange()`）。
const BUCKET_INTERACTION_RANGE: f64 = 4.5;
/// 玩家眼睛相对脚部高度（`Player.getEyeHeight()` / `Entity.getEyePosition()`）。
const BUCKET_PLAYER_EYE_HEIGHT: f64 = 1.62;

/// 射线检测中的空气方块（不阻挡射线）。
fn bucket_air_block(state_name: &str) -> bool {
    let (base, _) = crate::redstone::parse_state_name(state_name);
    matches!(
        base,
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
    )
}

static EATING_STATES: OnceLock<[Mutex<HashMap<(usize, Uuid), EatingState>>; EATING_SHARDS]> =
    OnceLock::new();
/// 进食活跃计数：无进食时热路径免锁跳过。
static EATING_ACTIVE: OnceLock<[AtomicU64; EATING_SHARDS]> = OnceLock::new();

fn eating_shard(uuid: &Uuid) -> usize {
    uuid.as_u128() as usize % EATING_SHARDS
}

fn eating_states(uuid: &Uuid) -> &'static Mutex<HashMap<(usize, Uuid), EatingState>> {
    &EATING_STATES.get_or_init(|| std::array::from_fn(|_| Mutex::new(HashMap::new())))[eating_shard(uuid)]
}

/// 轴对齐碰撞体（世界坐标）。
#[derive(Clone, Copy)]
struct CollisionAabb {
    min_x: f64,
    min_y: f64,
    min_z: f64,
    max_x: f64,
    max_y: f64,
    max_z: f64,
}

impl CollisionAabb {
    fn intersects(&self, other: &Self) -> bool {
        self.min_x < other.max_x
            && self.max_x > other.min_x
            && self.min_y < other.max_y
            && self.max_y > other.min_y
            && self.min_z < other.max_z
            && self.max_z > other.min_z
    }

    fn translated(&self, x: i32, y: i32, z: i32) -> Self {
        Self {
            min_x: self.min_x + f64::from(x),
            min_y: self.min_y + f64::from(y),
            min_z: self.min_z + f64::from(z),
            max_x: self.max_x + f64::from(x),
            max_y: self.max_y + f64::from(y),
            max_z: self.max_z + f64::from(z),
        }
    }

    fn full() -> Self {
        Self { min_x: 0.0, min_y: 0.0, min_z: 0.0, max_x: 1.0, max_y: 1.0, max_z: 1.0 }
    }

    fn column(height: f64) -> Self {
        Self { min_x: 0.0, min_y: 0.0, min_z: 0.0, max_x: 1.0, max_y: height, max_z: 1.0 }
    }
}

fn entity_collision_aabb(x: f64, y: f64, z: f64, width: f64, height: f64) -> CollisionAabb {
    let half = width / 2.0;
    CollisionAabb {
        min_x: x - half,
        min_y: y,
        min_z: z - half,
        max_x: x + half,
        max_y: y + height,
        max_z: z + half,
    }
}

/// 26.4.1 方块碰撞形状（局部 0..1），覆盖 `BlockItem.canPlace` 的 `isUnobstructed` 主要族：
/// 完整方块、栅栏/墙/栅栏门、门、活板门/台阶/楼梯/床/地毯；无碰撞植物/火把/铁轨等为空。
fn block_collision_shapes(state_name: &str) -> Vec<CollisionAabb> {
    let (base, props) = crate::redstone::parse_state_name(state_name);
    let short = base.strip_prefix("minecraft:").unwrap_or(base);
    if matches!(
        short,
        "air" | "cave_air" | "void_air" | "water" | "lava" | "bubble_column"
    ) {
        return Vec::new();
    }
    let prop = |key: &str| props.get(key).copied().unwrap_or("");
    let mut shapes = Vec::new();
    if short.ends_with("_fence") {
        let node = 6.0 / 16.0;
        let arm = 4.0 / 16.0;
        shapes.push(CollisionAabb {
            min_x: node,
            min_y: 0.0,
            min_z: node,
            max_x: 1.0 - node,
            max_y: 1.5,
            max_z: 1.0 - node,
        });
        if prop("north") == "true" {
            shapes.push(CollisionAabb { min_x: node, min_y: 0.0, min_z: 0.0, max_x: 1.0 - node, max_y: 1.5, max_z: arm });
        }
        if prop("south") == "true" {
            shapes.push(CollisionAabb { min_x: node, min_y: 0.0, min_z: 1.0 - arm, max_x: 1.0 - node, max_y: 1.5, max_z: 1.0 });
        }
        if prop("west") == "true" {
            shapes.push(CollisionAabb { min_x: 0.0, min_y: 0.0, min_z: node, max_x: arm, max_y: 1.5, max_z: 1.0 - node });
        }
        if prop("east") == "true" {
            shapes.push(CollisionAabb { min_x: 1.0 - arm, min_y: 0.0, min_z: node, max_x: 1.0, max_y: 1.5, max_z: 1.0 - node });
        }
        return shapes;
    }
    if short.ends_with("_fence_gate") {
        if prop("open") == "true" {
            return Vec::new();
        }
        let facing = prop("facing");
        shapes.push(if matches!(facing, "east" | "west") {
            CollisionAabb { min_x: 0.375, min_y: 0.0, min_z: 0.0, max_x: 0.625, max_y: 1.5, max_z: 1.0 }
        } else {
            CollisionAabb { min_x: 0.0, min_y: 0.0, min_z: 0.375, max_x: 1.0, max_y: 1.5, max_z: 0.625 }
        });
        return shapes;
    }
    if short.ends_with("_wall") {
        let post = 0.25;
        shapes.push(CollisionAabb {
            min_x: post,
            min_y: 0.0,
            min_z: post,
            max_x: 1.0 - post,
            max_y: 1.5,
            max_z: 1.0 - post,
        });
        let mut add_arm = |dir: &str, aabb: CollisionAabb| {
            if !matches!(prop(dir), "none" | "") {
                shapes.push(aabb);
            }
        };
        add_arm("north", CollisionAabb { min_x: post, min_y: 0.0, min_z: 0.0, max_x: 1.0 - post, max_y: 1.5, max_z: 0.5 });
        add_arm("south", CollisionAabb { min_x: post, min_y: 0.0, min_z: 0.5, max_x: 1.0 - post, max_y: 1.5, max_z: 1.0 });
        add_arm("west", CollisionAabb { min_x: 0.0, min_y: 0.0, min_z: post, max_x: 0.5, max_y: 1.5, max_z: 1.0 - post });
        add_arm("east", CollisionAabb { min_x: 0.5, min_y: 0.0, min_z: post, max_x: 1.0, max_y: 1.5, max_z: 1.0 - post });
        return shapes;
    }
    if short.ends_with("_door") {
        if prop("open") == "true" {
            return Vec::new();
        }
        let t = 3.0 / 16.0;
        let facing = prop("facing");
        shapes.push(match facing {
            "north" => CollisionAabb { min_x: 0.0, min_y: 0.0, min_z: 0.0, max_x: 1.0, max_y: 1.0, max_z: t },
            "south" => CollisionAabb { min_x: 0.0, min_y: 0.0, min_z: 1.0 - t, max_x: 1.0, max_y: 1.0, max_z: 1.0 },
            "west" => CollisionAabb { min_x: 0.0, min_y: 0.0, min_z: 0.0, max_x: t, max_y: 1.0, max_z: 1.0 },
            _ => CollisionAabb { min_x: 1.0 - t, min_y: 0.0, min_z: 0.0, max_x: 1.0, max_y: 1.0, max_z: 1.0 },
        });
        return shapes;
    }
    if short.ends_with("_trapdoor") {
        let t = 3.0 / 16.0;
        if prop("open") == "true" {
            let facing = prop("facing");
            shapes.push(match facing {
                "north" => CollisionAabb { min_x: 0.0, min_y: 0.0, min_z: 0.0, max_x: 1.0, max_y: 1.0, max_z: t },
                "south" => CollisionAabb { min_x: 0.0, min_y: 0.0, min_z: 1.0 - t, max_x: 1.0, max_y: 1.0, max_z: 1.0 },
                "west" => CollisionAabb { min_x: 0.0, min_y: 0.0, min_z: 0.0, max_x: t, max_y: 1.0, max_z: 1.0 },
                _ => CollisionAabb { min_x: 1.0 - t, min_y: 0.0, min_z: 0.0, max_x: 1.0, max_y: 1.0, max_z: 1.0 },
            });
        } else if prop("half") == "top" {
            shapes.push(CollisionAabb { min_x: 0.0, min_y: 1.0 - t, min_z: 0.0, max_x: 1.0, max_y: 1.0, max_z: 1.0 });
        } else {
            shapes.push(CollisionAabb { min_x: 0.0, min_y: 0.0, min_z: 0.0, max_x: 1.0, max_y: t, max_z: 1.0 });
        }
        return shapes;
    }
    if short.ends_with("_slab") {
        return match prop("type") {
            "double" => vec![CollisionAabb::full()],
            "top" => vec![CollisionAabb { min_x: 0.0, min_y: 0.5, min_z: 0.0, max_x: 1.0, max_y: 1.0, max_z: 1.0 }],
            _ => vec![CollisionAabb { min_x: 0.0, min_y: 0.0, min_z: 0.0, max_x: 1.0, max_y: 0.5, max_z: 1.0 }],
        };
    }
    if short.ends_with("_stairs") {
        return vec![CollisionAabb { min_x: 0.0, min_y: 0.0, min_z: 0.0, max_x: 1.0, max_y: 0.5, max_z: 1.0 }];
    }
    if short.ends_with("_bed") {
        return vec![CollisionAabb::column(9.0 / 16.0)];
    }
    if short.ends_with("_carpet") {
        return vec![CollisionAabb { min_x: 0.0, min_y: 0.0, min_z: 0.0, max_x: 1.0, max_y: 1.0 / 16.0, max_z: 1.0 }];
    }
    if matches!(short, "chest" | "trapped_chest" | "ender_chest" | "copper_chest") {
        return vec![CollisionAabb::column(14.0 / 16.0)];
    }
    if short == "snow" {
        let layers = props.get("layers").and_then(|v| v.parse::<u32>().ok()).unwrap_or(1).clamp(1, 8);
        return vec![CollisionAabb::column(f64::from(layers) * 2.0 / 16.0)];
    }
    if short == "lily_pad" {
        return vec![CollisionAabb::column(1.0 / 16.0)];
    }
    if crate::tools::is_full_cube_block(base) {
        return vec![CollisionAabb::full()];
    }
    if crate::fluid::is_replaceable_non_full_block(base) {
        return Vec::new();
    }
    // 未知非完整方块：保守退回完整碰撞（主要影响冷门装饰方块）。
    shapes.push(CollisionAabb::full());
    shapes
}

impl PlayWorld {
    /// 原版 `BlockItem.canPlace` → `Level.isUnobstructed(state, pos, context)`：
    /// 将待放置方块的碰撞形状与同维度所有 `blocksBuilding` 实体 AABB 做相交判定。
    /// 玩家与自然生物（LivingEntity）参与阻挡；掉落物/经验球/投射物 `blocksBuilding=false` 不阻挡；
    /// 水/岩浆、植物等自身无碰撞形状，不构成额外阻挡。
    pub(super) fn placement_entity_obstruction(
        &self,
        dimension: &str,
        state_name: &str,
        pos: (i32, i32, i32),
    ) -> bool {
        let local = block_collision_shapes(state_name);
        if local.is_empty() {
            return false;
        }
        let shapes: Vec<CollisionAabb> = local
            .iter()
            .map(|shape| shape.translated(pos.0, pos.1, pos.2))
            .collect();
        let player_hit = self.players.fold_shards(false, |hit, players| {
            hit || players.iter().any(|(_, session)| {
                session.dimension == dimension
                    && session.game_mode != GameMode::Spectator
                    && !session.survival.dead
                    && shapes.iter().any(|shape| {
                        shape.intersects(&entity_collision_aabb(
                            session.position.0,
                            session.position.1,
                            session.position.2,
                            0.6,
                            1.8,
                        ))
                    })
            })
        });
        if player_hit {
            return true;
        }
        self.natural_mobs.alive_snapshot_all().iter().any(|mob| {
            if mob.dimension != dimension {
                return false;
            }
            let (width, height) = spawning::mob_dimensions(mob.entity_type);
            let aabb = entity_collision_aabb(mob.x, mob.y, mob.z, width, height);
            shapes.iter().any(|shape| shape.intersects(&aabb))
        })
    }
}

fn eating_active(uuid: &Uuid) -> &'static AtomicU64 {
    &EATING_ACTIVE.get_or_init(|| std::array::from_fn(|_| AtomicU64::new(0)))[eating_shard(uuid)]
}

impl PlayWorld {
    #[cfg(test)]
    pub(super) fn eating_complete_at(&self, uuid: &Uuid) -> Option<u64> {
        eating_states(uuid)
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&(self.world_addr(), *uuid))
            .map(|state| state.complete_at_tick)
    }
}

/// 饮用返还空瓶：优先叠加/放入非选中槽；背包无空位时返回 false（改由实体掉落）。
fn add_returned_container_item(inventory: &mut Inventory, item_id: u32, selected: usize) -> bool {
    let max_stack = 64;
    for slot in 0..inventory.slots.len() {
        if slot == selected {
            continue;
        }
        let stack = inventory.get(slot);
        if stack.item == item_id && stack.count > 0 && stack.count < max_stack {
            let mut merged = stack;
            merged.count += 1;
            inventory.set(slot, merged);
            return true;
        }
    }
    for slot in 0..inventory.slots.len() {
        if slot == selected {
            continue;
        }
        if inventory.get(slot).is_empty() {
            inventory.set(slot, ItemStack::new(item_id, 1));
            return true;
        }
    }
    false
}

impl PlayWorld {
    /// 背包满时把返还的空瓶作为 `minecraft:item` 实体掉在玩家脚边（原版满背包行为）。
    /// 调用方负责在释放玩家分片锁后广播 `broadcast`。
    fn spawn_returned_container_drop(
        &self,
        dimension: &str,
        position: (f64, f64, f64),
        item_id: u32,
        out: &mut ReplyFrames,
        broadcast: &mut ReplyFrames,
    ) {
        let entity_id = self.dropped_items.allocate_id();
        let drop = drops::DroppedItem {
            entity_id,
            uuid: DropStore::stable_uuid(entity_id),
            dimension: dimension.to_string(),
            stack: ItemStack::new(item_id, 1),
            x: position.0,
            y: position.1 + 1.2,
            z: position.2,
            age_ticks: 0,
            on_ground: false,
            motion: (0.0, 0.05, 0.0),
        };
        let spawn = drop.spawn_frames();
        out.extend(spawn.iter().cloned());
        broadcast.extend(spawn);
        self.dropped_items.insert(drop);
    }

    /// `ServerboundPlayerActionPacket`：
    /// `action:VarInt + pos:i64 + direction:u8 + sequence:VarInt`。
    pub(super) fn handle_player_action_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut pos_idx = 0;
        let Some(action) = read_varint(payload, &mut pos_idx) else {
            return Vec::new();
        };
        let Some(packed) = read_i64_be(payload, &mut pos_idx) else {
            return Vec::new();
        };
        if read_u8(payload, &mut pos_idx).is_none() {
            return Vec::new();
        }
        let Some(sequence) = read_varint(payload, &mut pos_idx) else {
            return Vec::new();
        };
        let (x, y, z) = unpack_block_pos(packed);
        // 原版调试棒左键敲击：切换选中的方块状态键（仅创造模式）。
        {
            let mut players = self.players.lock_shard(uuid);
            if let Some(session) = players.get_mut(uuid)
                && action == 0
                && session.game_mode == GameMode::Creative
                && crate::debug_stick::is_debug_stick(
                    self.registry,
                    session.inventory.selected_stack().item,
                )
                && let Some(state) = self.get_block_in(&session.dimension, x, y, z)
            {
                let current = session.debug_stick_state.selected.clone();
                if let Some((base, _key)) =
                    crate::debug_stick::next_property_key(self.registry, state, None, false)
                {
                    let cur = current.get(&base).map(String::as_str);
                    if let Some((_, key)) =
                        crate::debug_stick::next_property_key(self.registry, state, cur, false)
                    {
                        session.debug_stick_state.select(base, key.clone());
                        return vec![(
                            PACKET_SYSTEM_CHAT,
                            system_chat_payload(&format!("Debug Stick: {key}"), false),
                        )];
                    }
                }
            }
        }
        let now = Instant::now();
        let effect_speed = self.mining_speed_multiplier(uuid);
        let mut out = ReplyFrames::new();
        let mut block_broadcast: ReplyFrames = Vec::new();
        let mut block_break_events: Vec<ExternalEvent> = Vec::new();
        let mut break_outcome: Option<BreakOutcome> = None;
        // 生存 START_DESTROY_BLOCK 需要在释放 players 锁后派发 MiningSpeed；
        // 收集查询并暂缓 PendingDig 计算，避免持锁跨进程调用。
        let mut mining_request: Option<(ExternalEvent, u32, f32, Option<f32>)> = None;
        let mut deferred_breaks: Vec<(i32, i32, i32, u32)> = Vec::new();
        let mut creative_break: Option<(i32, i32, i32, u32)> = None;
        let mut creative_break_event: Option<ExternalEvent> = None;
        let mut defer_ack = false;

        let dimension: String = {
            let mut players = self.players.lock_shard(uuid);
            let Some(session) = players.get_mut(uuid) else {
                return Vec::new();
            };
            let dimension = session.dimension.clone();

            // 编辑区域保护：拒绝破坏时回滚客户端预测，不修改真实方块，也不保留挖掘进度。
            if matches!(action, 0 | 3) && !self.player_can_break(&dimension, x, y, z) {
                session.pending_dig = None;
                out.push((
                    PACKET_BLOCK_CHANGED_ACK,
                    block_changed_ack_payload(sequence),
                ));
                let state = self
                    .get_block_in(&dimension, x, y, z)
                    .unwrap_or(u32::from(AIR_STATE_ID));
                out.push((PACKET_BLOCK_UPDATE, block_update_payload((x, y, z), state)));
                return out;
            }

            match action {
                // START_DESTROY_BLOCK
                0 => {
                    if session.game_mode.is_survival_like() && !session.survival.dead {
                        if let Some(prev) = self.get_block_in(&dimension, x, y, z)
                            && prev != AIR_STATE_ID as u32
                        {
                            let name = self
                                .registry
                                .block_state_name(prev)
                                .unwrap_or("minecraft:stone");
                            let hardness = block_hardness(name);
                            if hardness.is_finite() {
                                if external_bridge::has_sink() {
                                    let tool_speed = Some(
                                        durability::dig_speed(
                                            self.registry,
                                            &session.inventory.selected_stack(),
                                            name,
                                        )
                                        .unwrap_or(1.0)
                                            * effect_speed,
                                    );
                                    mining_request = Some((
                                        self.mining_speed_event(
                                            uuid, session, x, y, z, prev, name, hardness,
                                        ),
                                        prev,
                                        hardness,
                                        tool_speed,
                                    ));
                                    out.push((
                                        PACKET_BLOCK_CHANGED_ACK,
                                        block_changed_ack_payload(sequence),
                                    ));
                                } else {
                                    let speed = Some(
                                        durability::dig_speed(
                                            self.registry,
                                            &session.inventory.selected_stack(),
                                            name,
                                        )
                                        .unwrap_or(1.0)
                                            * effect_speed,
                                    );
                                    let required = tick_aligned_dig_duration(hardness, speed, None);
                                    if let Some(break_pos) = Self::apply_start_destroy(
                                        session, x, y, z, prev, now, required,
                                    ) {
                                        deferred_breaks.push(break_pos);
                                        defer_ack = true;
                                    } else {
                                        out.push((
                                            PACKET_BLOCK_CHANGED_ACK,
                                            block_changed_ack_payload(sequence),
                                        ));
                                    }
                                }
                            } else {
                                session.pending_dig = None;
                                out.push((
                                    PACKET_BLOCK_CHANGED_ACK,
                                    block_changed_ack_payload(sequence),
                                ));
                            }
                        } else {
                            out.push((
                                PACKET_BLOCK_CHANGED_ACK,
                                block_changed_ack_payload(sequence),
                            ));
                        }
                    } else if session.game_mode.is_creative() {
                        if let Some(prev) = self.get_block_in(&dimension, x, y, z)
                            && prev != AIR_STATE_ID as u32
                        {
                            creative_break_event =
                                self.block_break_event(uuid, session, x, y, z, prev);
                            creative_break = Some((x, y, z, prev));
                            defer_ack = true;
                        } else {
                            out.push((
                                PACKET_BLOCK_CHANGED_ACK,
                                block_changed_ack_payload(sequence),
                            ));
                        }
                    } else {
                        out.push((
                            PACKET_BLOCK_CHANGED_ACK,
                            block_changed_ack_payload(sequence),
                        ));
                    }
                }
                // CHANGE_DESTROY_DIRECTION
                1 => {
                    out.push((
                        PACKET_BLOCK_CHANGED_ACK,
                        block_changed_ack_payload(sequence),
                    ));
                }
                // ABORT_DESTROY_BLOCK
                2 => {
                    session.pending_dig = None;
                    out.push((
                        PACKET_BLOCK_CHANGED_ACK,
                        block_changed_ack_payload(sequence),
                    ));
                }
                // STOP_DESTROY_BLOCK
                3 => {
                    if session.game_mode.is_creative() {
                        if let Some(prev) = self.get_block_in(&dimension, x, y, z)
                            && prev != AIR_STATE_ID as u32
                        {
                            creative_break_event =
                                self.block_break_event(uuid, session, x, y, z, prev);
                            creative_break = Some((x, y, z, prev));
                            defer_ack = true;
                        } else {
                            out.push((
                                PACKET_BLOCK_CHANGED_ACK,
                                block_changed_ack_payload(sequence),
                            ));
                        }
                    } else if session.game_mode.is_survival_like() && !session.survival.dead {
                        let pending = session.pending_dig.take();
                        if let Some(dig) = pending
                            && dig.position == (x, y, z)
                            && dig_complete(&dig, now)
                            && let Some(current) = self.get_block_in(&dimension, x, y, z)
                            && current != AIR_STATE_ID as u32
                            && current == dig.state_id
                        {
                            deferred_breaks.push((x, y, z, current));
                            defer_ack = true;
                        } else {
                            out.push((
                                PACKET_BLOCK_CHANGED_ACK,
                                block_changed_ack_payload(sequence),
                            ));
                        }
                    } else {
                        out.push((
                            PACKET_BLOCK_CHANGED_ACK,
                            block_changed_ack_payload(sequence),
                        ));
                    }
                }
                // DROP_ALL_ITEMS / DROP_ITEM：扣减背包并生成物理掉落物实体。
                4 | 5 => {
                    let slot = session.inventory.selected_index();
                    let stack = session.inventory.get(slot);
                    if !stack.is_empty() {
                        let remove = if action == 4 { stack.count } else { 1 };
                        let left = stack.count - remove;
                        let mut thrown = stack.clone();
                        thrown.count = remove;
                        session.inventory.set(
                            slot,
                            if left > 0 {
                                stack.with_count(left)
                            } else {
                                ItemStack::empty()
                            },
                        );
                        let current = session.inventory.get(slot);
                        out.push((
                            PACKET_CONTAINER_SET_SLOT,
                            container_set_slot_payload(inventory_to_menu_slot(slot), &current),
                        ));
                        // 原版朝向：yaw=0 面向 +Z，look = (-sin(yaw)*cos(pitch), -sin(pitch), cos(yaw)*cos(pitch))。
                        let yaw_rad = (session.yaw as f64).to_radians();
                        let pitch_rad = (session.pitch as f64).to_radians();
                        let look_x = -yaw_rad.sin() * pitch_rad.cos();
                        let look_y = -pitch_rad.sin();
                        let look_z = yaw_rad.cos() * pitch_rad.cos();
                        let speed = 0.24; // 25 TPS 下约抛出 4 格，对齐原版手感
                        let entity_id = self.dropped_items.allocate_id();
                        let drop = drops::DroppedItem {
                            entity_id,
                            uuid: DropStore::stable_uuid(entity_id),
                            dimension: dimension.clone(),
                            stack: thrown,
                            x: session.position.0 + look_x * 0.6,
                            y: session.position.1 + 1.2,
                            z: session.position.2 + look_z * 0.6,
                            age_ticks: 0,
                            on_ground: false,
                            motion: (look_x * speed, look_y * speed + 0.08, look_z * speed),
                        };
                        let spawn = drop.spawn_frames();
                        out.extend(spawn.iter().cloned());
                        block_broadcast.extend(spawn);
                        self.dropped_items.insert_thrown(drop);
                    }
                }
                _ => {}
            }
            dimension
        };
        // 锁外派发 MiningSpeed 并按结果落地 PendingDig；无结果时回退原版硬度公式。
        if let Some((event, prev_state, hardness, tool_speed)) = mining_request {
            let plugin_speed = external_bridge::dispatch(event).into_iter().find_map(|action| {
                match action {
                    ExternalAction::MiningSpeedResult { speed }
                        if speed.is_finite() && speed > 0.0 =>
                    {
                        Some(speed)
                    }
                    _ => None,
                }
            });
            let required = tick_aligned_dig_duration(hardness, tool_speed, plugin_speed);
            let break_now = {
                let mut players = self.players.lock_shard(uuid);
                if let Some(session) = players.get_mut(uuid)
                    && session.game_mode.is_survival_like()
                    && !session.survival.dead
                    && self.get_block_in(&dimension, x, y, z) == Some(prev_state)
                {
                    Self::apply_start_destroy(
                        session,
                        x,
                        y,
                        z,
                        prev_state,
                        Instant::now(),
                        required,
                    )
                    .is_some()
                } else {
                    false
                }
            };
            if break_now {
                deferred_breaks.push((x, y, z, prev_state));
            }
        }
        // 锁外执行实际方块变更与广播，避免重入 players 分片锁。
        if let Some((bx, by, bz, prev_state)) = creative_break
            && self
                .set_block_in(&dimension, bx, by, bz, AIR_STATE_ID as u32)
                .is_some()
        {
            // 创造破坏：与生存破坏共用方块行为 `on_broken` 分发入口。
            self.dispatch_block_broken_for(uuid, &dimension, bx, by, bz, prev_state);
            let frame = (
                PACKET_BLOCK_UPDATE,
                block_update_payload((bx, by, bz), AIR_STATE_ID as u32),
            );
            out.push(frame.clone());
            block_broadcast.push(frame);
            if let Some(event) = creative_break_event.take() {
                block_break_events.push(event);
            }
        }
        for (bx, by, bz, state_id) in deferred_breaks {
            let before = out.len();
            if let Some(outcome) = self.apply_break_unlocked(
                uuid,
                &dimension,
                bx,
                by,
                bz,
                state_id,
                &mut out,
            ) {
                block_broadcast.extend(out[before..].iter().cloned());
                if break_outcome.is_none() {
                    break_outcome = Some(outcome);
                }
            }
        }
        if defer_ack {
            out.push((
                PACKET_BLOCK_CHANGED_ACK,
                block_changed_ack_payload(sequence),
            ));
        }
        self.broadcast_except_in(uuid, Some(&dimension), &block_broadcast);
        self.dispatch_block_break_events(uuid, block_break_events, &mut out);
        if let Some(outcome) = break_outcome {
            self.finish_break(uuid, outcome, &mut out);
        }
        out
    }

    /// `ServerboundUseItemOnPacket`：
    /// `hand:VarInt + BlockHitResult(pos:i64, direction:u8, 3×f32, 2×bool) + sequence:VarInt`。
    /// 入站 779 `use_item`：生存模式主手选中食物且饥饿值未满时消耗 1 个并同步生命/饥饿与背包。
    pub(super) fn handle_use_item_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(hand) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(sequence) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(yaw) = read_f32_be(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(pitch) = read_f32_be(payload, &mut idx) else {
            return Vec::new();
        };
        if hand != 0 {
            return Vec::new();
        }
        if let Some(frames) =
            self.handle_spawn_egg_use_item_for(uuid, hand, sequence, yaw, pitch)
        {
            return frames;
        }
        // 桶使用（空桶收集/满桶放置）走原版 `BucketItem.use` 语义；
        // 非桶物品返回 `None` 继续原有食物/药水/投射物流程。
        if let Some(frames) = self.handle_bucket_use_item_for(uuid, sequence, yaw, pitch) {
            return frames;
        }
        // 弓蓄力 / 弩装填与发射 / 钓鱼竿抛竿与收线（26.4.1 BowItem / CrossbowItem / FishingRodItem）。
        if let Some(frames) =
            self.handle_ranged_use_item_for(uuid, sequence, yaw, pitch)
        {
            return frames;
        }
        let mut out = ReplyFrames::new();
        let mut broadcast = ReplyFrames::new();
        let mut potion_effects: Vec<(u32, i32, i32)> = Vec::new();
        let mut clear_effects = false;
        {
            let mut players = self.players.lock_shard(uuid);
            let Some(session) = players.get_mut(uuid) else {
                return Vec::new();
            };
            if !session.game_mode.is_survival_like() || session.survival.dead {
                return Vec::new();
            }
            let slot_index = session.inventory.selected_index();
            let stack = session.inventory.get(slot_index);
            if stack.is_empty() || stack.count <= 0 {
                return Vec::new();
            }
            let Some(item) = self.registry.item(stack.item) else {
                return Vec::new();
            };
            if brewing::is_potion_item_name(item.name) {
                let Some(potion) = stack.potion.as_deref() else {
                    return Vec::new();
                };
                let effects = super::status_effects::potion_effects_26_4_1(potion);
                if brewing::potion_registry_id(potion).is_none() {
                    return Vec::new();
                }
                let mut updated = stack;
                updated.count -= 1;
                if updated.count <= 0 {
                    updated = ItemStack::empty();
                }
                session.inventory.set(slot_index, updated);
                // Wiki Potion#Usage：饮用后返还空玻璃瓶（优先非选中槽，背包满则掉落实体）。
                if let Some(bottle) = self.registry.item_id("minecraft:glass_bottle")
                    && !add_returned_container_item(&mut session.inventory, bottle, slot_index)
                {
                    self.spawn_returned_container_drop(
                        &session.dimension,
                        session.position,
                        bottle,
                        &mut out,
                        &mut broadcast,
                    );
                }
                out.push((
                    PACKET_BLOCK_CHANGED_ACK,
                    block_changed_ack_payload(sequence),
                ));
                out.extend(Self::inventory_frames(&session.inventory));
                for effect in effects {
                    if let Some(effect_id) = effects::effect_id(effect.effect) {
                        potion_effects.push((
                            effect_id,
                            effect.amplifier,
                            effect.duration_ticks,
                        ));
                    }
                }
            } else {
                if item.name == "minecraft:milk_bucket" {
                    let bucket = self.registry.item_id("minecraft:bucket");
                    let mut updated = stack;
                    updated.count -= 1;
                    if updated.count <= 0 {
                        updated = ItemStack::empty();
                    }
                    session.inventory.set(slot_index, updated);
                    if let Some(bucket) = bucket {
                        session.inventory.add_item(bucket, 1);
                    }
                    out.push((
                        PACKET_BLOCK_CHANGED_ACK,
                        block_changed_ack_payload(sequence),
                    ));
                    out.extend(Self::inventory_frames(&session.inventory));
                    clear_effects = true;
                } else if (session.survival.food < crate::player::MAX_FOOD
                    || food::is_always_edible(item.name))
                    && food::food_properties(item.name).is_some()
                {
                    // Wiki Food#Consumption time：按住右键 32 tick（干海带 16 / 蜂蜜瓶 40）才消耗。
                    // 兼容说明：从未推进过世界 tick 的旧宿主测试夹具直接结算，进入 tick 循环后严格按原版计时。
                    let now_tick = self.current_effect_tick();
                    let complete_at_tick = if now_tick == 0 {
                        0
                    } else {
                        now_tick + food::eat_ticks(item.name)
                    };
                    let inserted = eating_states(uuid)
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .insert(
                            (self.world_addr(), *uuid),
                            EatingState {
                                item_name: item.name.to_string(),
                                complete_at_tick,
                            },
                        )
                        .is_none();
                    if inserted {
                        eating_active(uuid).fetch_add(1, Ordering::Relaxed);
                    }
                    out.push((
                        PACKET_BLOCK_CHANGED_ACK,
                        block_changed_ack_payload(sequence),
                    ));
                }
                // 满饥饿且非特殊食物：不可食用，不消耗物品也不产生回复帧。
            }
        }
        // 弓/弩/雪球/鸡蛋/末影珍珠：按客户端 yaw/pitch 发射投射物。
        let launched = (|| -> Option<ReplyFrames> {
            let mut players = self.players.lock_shard(uuid);
            let session = players.get_mut(uuid)?;
            let slot_index = session.inventory.selected_index();
            let stack = session.inventory.selected_stack();
            let item_name = self
                .registry
                .item(stack.item)
                .map(|info| info.name)
                .unwrap_or("");
            let kind = projectiles::ProjectileKind::from_item(item_name)?;
            let yaw = if yaw.is_finite() { yaw } else { session.yaw };
            let pitch = if pitch.is_finite() { pitch } else { session.pitch };
            let entity_id = self.projectiles.allocate_id();
            let yaw_rad = (yaw as f64).to_radians();
            let p = Projectile::launch(
                entity_id,
                *uuid,
                &session.dimension,
                kind,
                session.position.0 + yaw_rad.sin() * 0.6,
                session.position.1 + 1.5,
                session.position.2 - yaw_rad.cos() * 0.6,
                yaw,
                pitch,
            );
            let frames = p.spawn_frames();
            self.projectiles.insert(p);
            if session.game_mode == GameMode::Survival && kind != ProjectileKind::Arrow {
                session.inventory.consume_selected(1);
            }
            out.push((
                PACKET_BLOCK_CHANGED_ACK,
                block_changed_ack_payload(sequence),
            ));
            out.push((
                PACKET_CONTAINER_SET_SLOT,
                container_set_slot_payload(
                    inventory_to_menu_slot(slot_index),
                    &session.inventory.selected_stack(),
                ),
            ));
            Some(frames)
        })();
        if let Some(spawn) = launched {
            let mut broadcast = spawn.clone();
            broadcast.push((
                PACKET_BLOCK_CHANGED_ACK,
                block_changed_ack_payload(sequence),
            ));
            out.extend(spawn);
            self.broadcast_except(uuid, &broadcast);
            return out;
        }
        if !broadcast.is_empty() {
            self.broadcast_except(uuid, &broadcast);
        }
        // 兼容从未推进世界 tick 的旧宿主夹具：立刻完成本次进食结算。
        if eating_active(uuid).load(Ordering::Relaxed) > 0
            && eating_states(uuid)
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(&(self.world_addr(), *uuid))
                .is_some_and(|state| state.complete_at_tick == 0)
        {
            out.extend(self.tick_food_eating_for(uuid, 0));
        }
        if clear_effects {
            out.extend(self.clear_effects(uuid));
        }
        for (effect_id, amplifier, duration) in potion_effects {
            out.extend(self.apply_effect(uuid, effect_id, amplifier, duration));
        }
        out
    }

    /// 原版 `Item.getPlayerPOVHitResult` 的方块/流体射线检测（DDA；交互距离 4.5 格，
    /// 对应 `Attributes.BLOCK_INTERACTION_RANGE` 默认值）。
    /// `source_only=true` 对应 `ClipContext.Fluid.SOURCE_ONLY`：仅源流体/水logged 方块命中，
    /// 流动流体与空气穿透；`false` 对应 `Fluid.NONE`：流体穿透、仅方块轮廓命中。
    fn bucket_raycast(
        &self,
        dimension: &str,
        origin: (f64, f64, f64),
        direction: (f64, f64, f64),
        max_distance: f64,
        source_only: bool,
    ) -> Option<((i32, i32, i32), u8)> {
        let len = (direction.0 * direction.0
            + direction.1 * direction.1
            + direction.2 * direction.2)
            .sqrt();
        if !len.is_finite() || len <= f64::EPSILON {
            return None;
        }
        let (dx, dy, dz) = (direction.0 / len, direction.1 / len, direction.2 / len);
        let (ox, oy, oz) = origin;
        let mut cell = (ox.floor() as i32, oy.floor() as i32, oz.floor() as i32);
        let step_x = if dx > 0.0 { 1 } else if dx < 0.0 { -1 } else { 0 };
        let step_y = if dy > 0.0 { 1 } else if dy < 0.0 { -1 } else { 0 };
        let step_z = if dz > 0.0 { 1 } else if dz < 0.0 { -1 } else { 0 };
        let t_delta = |d: f64| if d == 0.0 { f64::INFINITY } else { (1.0 / d).abs() };
        let first_t = |origin_axis: f64, cell_axis: i32, step: i32, d: f64| -> f64 {
            if step > 0 {
                (cell_axis as f64 + 1.0 - origin_axis) / d
            } else if step < 0 {
                (origin_axis - cell_axis as f64) / -d
            } else {
                f64::INFINITY
            }
        };
        let mut t_max_x = first_t(ox, cell.0, step_x, dx);
        let mut t_max_y = first_t(oy, cell.1, step_y, dy);
        let mut t_max_z = first_t(oz, cell.2, step_z, dz);
        let (t_delta_x, t_delta_y, t_delta_z) = (t_delta(dx), t_delta(dy), t_delta(dz));
        let mut t = 0.0_f64;
        // 起点位于方块内部时的默认面（SOURCE_ONLY 收集只用命中坐标，不使用面）。
        let mut face: u8 = 1;
        for _ in 0..256 {
            if t > max_distance + 1e-9 {
                break;
            }
            if let Some(state_id) = self.get_block_in(dimension, cell.0, cell.1, cell.2)
                && let Some(name) = self.registry.block_state_name(state_id)
            {
                if fluid::fluid_at(name).is_some() {
                    if source_only && fluid::source_fluid_at(name).is_some() {
                        return Some((cell, face));
                    }
                    // 非源流体（流动水/岩浆）在 SOURCE_ONLY 下不拾取；Fluid.NONE 下流体全部穿透。
                } else if fluid::waterlogged_fluid_at(name).is_some() {
                    // 水logged 方块：SOURCE_ONLY 可按 BucketPickup 拾取；Fluid.NONE 下按方块轮廓命中。
                    return Some((cell, face));
                } else if !bucket_air_block(name) {
                    return Some((cell, face));
                }
            }
            if t_max_x <= t_max_y && t_max_x <= t_max_z {
                if !t_max_x.is_finite() {
                    break;
                }
                t = t_max_x;
                if t > max_distance + 1e-9 {
                    break;
                }
                cell.0 += step_x;
                t_max_x += t_delta_x;
                face = if step_x > 0 { 4 } else { 5 };
            } else if t_max_y <= t_max_z {
                if !t_max_y.is_finite() {
                    break;
                }
                t = t_max_y;
                if t > max_distance + 1e-9 {
                    break;
                }
                cell.1 += step_y;
                t_max_y += t_delta_y;
                face = if step_y > 0 { 0 } else { 1 };
            } else {
                if !t_max_z.is_finite() {
                    break;
                }
                t = t_max_z;
                if t > max_distance + 1e-9 {
                    break;
                }
                cell.2 += step_z;
                t_max_z += t_delta_z;
                face = if step_z > 0 { 2 } else { 3 };
            }
        }
        None
    }

    /// 空桶在指定坐标可拾取的流体源（水/岩浆 `level=0` 或 waterlogged=true 方块）
    /// 及拾取后的替换状态 ID（源流体 → air；水logged → waterlogged=false）。
    fn bucket_pickup_state_at(
        &self,
        dimension: &str,
        pos: (i32, i32, i32),
    ) -> Option<(fluid::FluidKind, u32)> {
        let state = self.get_block_in(dimension, pos.0, pos.1, pos.2)?;
        let name = self.registry.block_state_name(state)?;
        if let Some(kind) = fluid::source_fluid_at(name) {
            return Some((kind, u32::from(AIR_STATE_ID)));
        }
        if fluid::waterlogged_fluid_at(name).is_some() {
            return fluid::clear_waterlogged_state_id(self.registry, name)
                .map(|cleared| (fluid::FluidKind::Water, cleared));
        }
        None
    }

    /// 桶成功使用后的背包更新（原版 `ItemUtils.createFilledResult` + `getEmptySuccessItem`）：
    /// - 生存/冒险：消耗选中槽 1 个；槽内耗尽时替换为产物，堆叠未耗尽时把产物加入背包，
    ///   背包满则返回掉落物请求（调用方在释放玩家锁后生成 `minecraft:item` 实体）。
    /// - 创造：不消耗原物品；收集时若背包不含满桶则加入（不重复添加），放置时不改变物品。
    ///
    /// 返回需要发给客户端的 `container_set_slot` 帧与待掉落的 `(dimension, position, item_id)`。
    fn bucket_inventory_after_action(
        &self,
        uuid: &Uuid,
        slot_index: usize,
        mode: GameMode,
        survival_reward: Option<u32>,
        creative_reward: Option<u32>,
        player_dimension: &str,
        player_position: (f64, f64, f64),
    ) -> (ReplyFrames, Option<(String, (f64, f64, f64), u32)>) {
        let mut frames = ReplyFrames::new();
        let mut drop = None;
        let mut players = self.players.lock_shard(uuid);
        let Some(session) = players.get_mut(uuid) else {
            return (frames, drop);
        };
        let before = session.inventory.slots.clone();
        if mode.is_survival_like() {
            if let Some(reward) = survival_reward {
                let stack = session.inventory.get(slot_index);
                if !stack.is_empty() {
                    if stack.count > 1 {
                        session
                            .inventory
                            .set(slot_index, stack.with_count(stack.count - 1));
                        if session.inventory.add_item(reward, 1) > 0 {
                            drop = Some((player_dimension.to_string(), player_position, reward));
                        }
                    } else {
                        session
                            .inventory
                            .set(slot_index, ItemStack::new(reward, 1));
                    }
                }
            }
        } else if mode.is_creative()
            && let Some(reward) = creative_reward
        {
            let already = session
                .inventory
                .slots
                .iter()
                .any(|slot| slot.item == reward && slot.count > 0);
            if !already {
                let _ = session.inventory.add_item(reward, 1);
            }
        }
        let slot_count = session.inventory.slots.len();
        for index in 0..slot_count {
            if index == slot_index || session.inventory.slots[index] != before[index] {
                let stack = &session.inventory.slots[index];
                frames.push((
                    PACKET_CONTAINER_SET_SLOT,
                    container_set_slot_payload(inventory_to_menu_slot(index), stack),
                ));
            }
        }
        (frames, drop)
    }

    /// 入站 779 `use_item` 的桶处理：原版 `BucketItem.use`（空桶 SOURCE_ONLY 射线收集；
    /// 满桶 Fluid.NONE 射线对命中方块相对面放置，下界水蒸发）。非桶物品返回 `None`。
    fn handle_bucket_use_item_for(
        &self,
        uuid: &Uuid,
        sequence: i32,
        yaw: f32,
        pitch: f32,
    ) -> Option<ReplyFrames> {
        let (dimension, position, session_yaw, session_pitch, slot_index, item_name, game_mode, dead) = {
            let players = self.players.lock_shard(uuid);
            let session = players.get(uuid)?;
            let stack = session.inventory.selected_stack();
            let item_name = self.registry.item(stack.item)?.name.to_string();
            (
                session.dimension.clone(),
                session.position,
                session.yaw,
                session.pitch,
                session.inventory.selected_index(),
                item_name,
                session.game_mode,
                session.survival.dead,
            )
        };
        let empty_bucket = tools::is_empty_bucket(&item_name);
        let place_kind = tools::bucket_place_fluid(&item_name);
        if !empty_bucket && place_kind.is_none() {
            return None;
        }
        if dead || game_mode == GameMode::Spectator {
            return Some(Vec::new());
        }
        let yaw_deg = if yaw.is_finite() { yaw } else { session_yaw };
        let pitch_deg = if pitch.is_finite() { pitch } else { session_pitch };
        let yaw_rad = (yaw_deg as f64).to_radians();
        let pitch_rad = (pitch_deg as f64).to_radians();
        let look = (
            -yaw_rad.sin() * pitch_rad.cos(),
            -pitch_rad.sin(),
            yaw_rad.cos() * pitch_rad.cos(),
        );
        let eye = (
            position.0,
            position.1 + BUCKET_PLAYER_EYE_HEIGHT,
            position.2,
        );

        let mut out = ReplyFrames::new();
        let mut broadcast_frames: ReplyFrames = Vec::new();

        let (changed_block, inventory_frames, drop_request, sound) = if empty_bucket {
            let Some((pos, _face)) = self.bucket_raycast(
                &dimension,
                eye,
                look,
                BUCKET_INTERACTION_RANGE,
                true,
            ) else {
                return Some(Vec::new());
            };
            let Some((kind, replacement)) = self.bucket_pickup_state_at(&dimension, pos) else {
                return Some(Vec::new());
            };
            if !self.player_can_break(&dimension, pos.0, pos.1, pos.2) {
                return Some(Vec::new());
            }
            let Some(full_id) = self.registry.item_id(tools::bucket_item_for_fluid(kind)) else {
                return Some(Vec::new());
            };
            if self
                .set_block_in(&dimension, pos.0, pos.1, pos.2, replacement)
                .is_none()
            {
                return Some(Vec::new());
            }
            let (frames, drop) = self.bucket_inventory_after_action(
                uuid,
                slot_index,
                game_mode,
                Some(full_id),
                Some(full_id),
                &dimension,
                position,
            );
            (
                Some((pos, replacement)),
                frames,
                drop,
                Some((
                    tools::bucket_fill_sound(kind),
                    crate::sound::SOURCE_PLAYER,
                    position,
                    1.0,
                    1.0,
                    position.0 as i64,
                )),
            )
        } else {
            let kind = place_kind?;
            let Some((clicked, face)) = self.bucket_raycast(
                &dimension,
                eye,
                look,
                BUCKET_INTERACTION_RANGE,
                false,
            ) else {
                return Some(Vec::new());
            };
            let Some((dx, dy, dz)) = direction_offset(face) else {
                return Some(Vec::new());
            };
            let target = (clicked.0 + dx, clicked.1 + dy, clicked.2 + dz);
            let target_name = self
                .get_block_in(&dimension, target.0, target.1, target.2)
                .and_then(|id| self.registry.block_state_name(id))
                .unwrap_or("minecraft:air")
                .to_string();
            if !fluid::is_replaceable(&target_name, kind)
                || !self.player_can_place(&dimension, target.0, target.1, target.2)
                || self
                    .block_entity(&dimension, target.0, target.1, target.2)
                    .is_some()
            {
                return Some(Vec::new());
            }
            let center = (
                target.0 as f64 + 0.5,
                target.1 as f64 + 0.5,
                target.2 as f64 + 0.5,
            );
            if kind == fluid::FluidKind::Water && fluid::FluidKind::is_nether(&dimension) {
                let Some(bucket_id) = self.registry.item_id("minecraft:bucket") else {
                    return Some(Vec::new());
                };
                let (frames, drop) = self.bucket_inventory_after_action(
                    uuid,
                    slot_index,
                    game_mode,
                    Some(bucket_id),
                    None,
                    &dimension,
                    position,
                );
                let tick = self.world_tick.load(Ordering::Relaxed);
                let seed = tick
                    ^ (target.0 as i64 as u64).wrapping_mul(0x9E37_79B9)
                    ^ (target.2 as i64 as u64).wrapping_mul(0xBF58_476D);
                let r1 = ((seed % 1000) as f32) / 999.0;
                let r2 = ((seed.rotate_left(17) % 1000) as f32) / 999.0;
                (
                    None,
                    frames,
                    drop,
                    Some((
                        "minecraft:block.fire.extinguish",
                        crate::sound::SOURCE_BLOCK,
                        center,
                        0.5,
                        2.6 + (r1 - r2) * 0.8,
                        target.0 as i64,
                    )),
                )
            } else {
                let Some(state_id) = fluid::fluid_state_id(self.registry, kind, 0) else {
                    return Some(Vec::new());
                };
                let Some(bucket_id) = self.registry.item_id("minecraft:bucket") else {
                    return Some(Vec::new());
                };
                if self
                    .set_block_in(&dimension, target.0, target.1, target.2, state_id)
                    .is_none()
                {
                    return Some(Vec::new());
                }
                let (frames, drop) = self.bucket_inventory_after_action(
                    uuid,
                    slot_index,
                    game_mode,
                    Some(bucket_id),
                    None,
                    &dimension,
                    position,
                );
                (
                    Some((target, state_id)),
                    frames,
                    drop,
                    Some((
                        tools::bucket_empty_sound(kind),
                        crate::sound::SOURCE_BLOCK,
                        center,
                        1.0,
                        1.0,
                        target.0 as i64,
                    )),
                )
            }
        };
        if let Some((pos, state_id)) = changed_block {
            let frame = (PACKET_BLOCK_UPDATE, block_update_payload(pos, state_id));
            out.push(frame.clone());
            broadcast_frames.push(frame);
        }
        out.push((
            PACKET_BLOCK_CHANGED_ACK,
            block_changed_ack_payload(sequence),
        ));
        out.extend(inventory_frames);
        if let Some((name, source, pos, volume, pitch, seed)) = sound {
            let frame = crate::sound::sound_frame(name, source, pos, volume, pitch, seed);
            out.push(frame.clone());
            broadcast_frames.push(frame);
        }
        if let Some((drop_dim, drop_pos, item_id)) = drop_request {
            self.spawn_returned_container_drop(
                &drop_dim,
                drop_pos,
                item_id,
                &mut out,
                &mut broadcast_frames,
            );
        }
        self.broadcast_except_in(uuid, Some(&dimension), &broadcast_frames);
        Some(out)
    }

    /// 水桶/岩浆桶放置与收集、打火石点火；返回 `None` 表示未处理，继续默认放置流程。
    pub(super) fn apply_bucket_or_flint_for(
        &self,
        uuid: &Uuid,
        dimension: &str,
        clicked: (i32, i32, i32),
        target: (i32, i32, i32),
        sequence: i32,
    ) -> Option<ReplyFrames> {
        let clicked_name = self
            .get_block_in(dimension, clicked.0, clicked.1, clicked.2)
            .and_then(|id| self.registry.block_state_name(id))
            .unwrap_or("minecraft:air")
            .to_string();
        let clicked_base = clicked_name.split('[').next().unwrap_or(&clicked_name);
        let target_name = self
            .get_block_in(dimension, target.0, target.1, target.2)
            .and_then(|id| self.registry.block_state_name(id))
            .unwrap_or("minecraft:air")
            .to_string();
        let (item_name, slot_index, game_mode, dead, player_position) = {
            let players = self.players.lock_shard(uuid);
            let session = players.get(uuid)?;
            let stack = session.inventory.selected_stack();
            let item_name = self.registry.item(stack.item)?.name.to_string();
            (
                item_name,
                session.inventory.selected_index(),
                session.game_mode,
                session.survival.dead,
                session.position,
            )
        };
        if dead || game_mode == GameMode::Spectator {
            return None;
        }
        enum Action {
            Place {
                pos: (i32, i32, i32),
                state_id: u32,
                kind: fluid::FluidKind,
            },
            Collect {
                pos: (i32, i32, i32),
                replacement: u32,
                kind: fluid::FluidKind,
            },
            Evaporate {
                pos: (i32, i32, i32),
            },
            Ignite {
                pos: (i32, i32, i32),
                state_id: u32,
                wear: bool,
            },
            PrimeTnt {
                pos: (i32, i32, i32),
            },
        }
        let survival = game_mode == GameMode::Survival;
        let action = if let Some(kind) = tools::bucket_place_fluid(&item_name) {
            if fluid::is_replaceable(&target_name, kind)
                && self.player_can_place(dimension, target.0, target.1, target.2)
                && self.block_entity(dimension, target.0, target.1, target.2).is_none()
            {
                if kind == fluid::FluidKind::Water && fluid::FluidKind::is_nether(dimension) {
                    Action::Evaporate { pos: target }
                } else {
                    let state_id = fluid::fluid_state_id(self.registry, kind, 0)?;
                    Action::Place {
                        pos: target,
                        state_id,
                        kind,
                    }
                }
            } else {
                return None;
            }
        } else if tools::is_empty_bucket(&item_name) {
            let clicked_pickup = self.bucket_pickup_state_at(dimension, clicked);
            let pickup = clicked_pickup
                .map(|(kind, replacement)| (clicked, kind, replacement))
                .or_else(|| {
                    let clicked_is_solid = !bucket_air_block(&clicked_name)
                        && fluid::fluid_at(&clicked_name).is_none()
                        && fluid::waterlogged_fluid_at(&clicked_name).is_none();
                    if clicked_is_solid {
                        self.bucket_pickup_state_at(dimension, target)
                            .map(|(kind, replacement)| (target, kind, replacement))
                    } else {
                        None
                    }
                });
            let (pos, kind, replacement) = pickup?;
            if !self.player_can_break(dimension, pos.0, pos.1, pos.2) {
                return None;
            }
            Action::Collect {
                pos,
                replacement,
                kind,
            }
        } else if item_name == "minecraft:flint_and_steel"
            && clicked_base == "minecraft:tnt"
            && self.player_can_place(dimension, clicked.0, clicked.1, clicked.2)
        {
            Action::PrimeTnt { pos: clicked }
        } else if item_name == "minecraft:flint_and_steel"
            && fire::is_air(&target_name)
            && (fire::is_flammable(&clicked_name)
                || fire::is_sturdy_support(&clicked_name)
                || tools::is_ignitable_support(&clicked_name))
            && self.player_can_place(dimension, target.0, target.1, target.2)
        {
            Action::Ignite {
                pos: target,
                state_id: self.registry.block_state_id(tools::FIRE_STATE)?,
                wear: survival,
            }
        } else {
            return None;
        };
        if let Action::PrimeTnt { pos } = action {
            return Some(self.prime_tnt_for(uuid, dimension, pos.0, pos.1, pos.2));
        }
        let mut out = ReplyFrames::new();
        let mut broadcast_frames: ReplyFrames = Vec::new();
        let mut inventory_frames = ReplyFrames::new();
        let mut drop_request: Option<(String, (f64, f64, f64), u32)> = None;
        let mut changed_block: Option<((i32, i32, i32), u32)> = None;
        let mut sound: Option<(&'static str, i32, (f64, f64, f64), f32, f32, i64)> = None;
        match action {
            Action::PrimeTnt { .. } => unreachable!(),
            Action::Place {
                pos,
                state_id,
                kind,
            } => {
                let bucket_id = self.registry.item_id("minecraft:bucket")?;
                self.set_block_in(dimension, pos.0, pos.1, pos.2, state_id)?;
                changed_block = Some((pos, state_id));
                let (frames, drop) = self.bucket_inventory_after_action(
                    uuid,
                    slot_index,
                    game_mode,
                    Some(bucket_id),
                    None,
                    dimension,
                    player_position,
                );
                inventory_frames = frames;
                drop_request = drop;
                let center = (
                    pos.0 as f64 + 0.5,
                    pos.1 as f64 + 0.5,
                    pos.2 as f64 + 0.5,
                );
                sound = Some((
                    tools::bucket_empty_sound(kind),
                    crate::sound::SOURCE_BLOCK,
                    center,
                    1.0,
                    1.0,
                    pos.0 as i64,
                ));
            }
            Action::Collect {
                pos,
                replacement,
                kind,
            } => {
                let full_id = self.registry.item_id(tools::bucket_item_for_fluid(kind))?;
                self.set_block_in(dimension, pos.0, pos.1, pos.2, replacement)?;
                changed_block = Some((pos, replacement));
                let (frames, drop) = self.bucket_inventory_after_action(
                    uuid,
                    slot_index,
                    game_mode,
                    Some(full_id),
                    Some(full_id),
                    dimension,
                    player_position,
                );
                inventory_frames = frames;
                drop_request = drop;
                sound = Some((
                    tools::bucket_fill_sound(kind),
                    crate::sound::SOURCE_PLAYER,
                    player_position,
                    1.0,
                    1.0,
                    player_position.0 as i64,
                ));
            }
            Action::Evaporate { pos } => {
                let bucket_id = self.registry.item_id("minecraft:bucket")?;
                let (frames, drop) = self.bucket_inventory_after_action(
                    uuid,
                    slot_index,
                    game_mode,
                    Some(bucket_id),
                    None,
                    dimension,
                    player_position,
                );
                inventory_frames = frames;
                drop_request = drop;
                let center = (
                    pos.0 as f64 + 0.5,
                    pos.1 as f64 + 0.5,
                    pos.2 as f64 + 0.5,
                );
                let tick = self.world_tick.load(Ordering::Relaxed);
                let seed = tick
                    ^ (pos.0 as i64 as u64).wrapping_mul(0x9E37_79B9)
                    ^ (pos.2 as i64 as u64).wrapping_mul(0xBF58_476D);
                let r1 = ((seed % 1000) as f32) / 999.0;
                let r2 = ((seed.rotate_left(17) % 1000) as f32) / 999.0;
                sound = Some((
                    "minecraft:block.fire.extinguish",
                    crate::sound::SOURCE_BLOCK,
                    center,
                    0.5,
                    2.6 + (r1 - r2) * 0.8,
                    pos.0 as i64,
                ));
            }
            Action::Ignite {
                pos,
                state_id,
                wear,
            } => {
                self.set_block_in(dimension, pos.0, pos.1, pos.2, state_id)?;
                changed_block = Some((pos, state_id));
                if wear {
                    let mut players = self.players.lock_shard(uuid);
                    if let Some(session) = players.get_mut(uuid) {
                        durability::wear_selected_tool(self.registry, session);
                        let stack = session.inventory.selected_stack();
                        inventory_frames.push((
                            PACKET_CONTAINER_SET_SLOT,
                            container_set_slot_payload(inventory_to_menu_slot(slot_index), &stack),
                        ));
                    }
                }
            }
        }
        if let Some((pos, state_id)) = changed_block {
            let frame = (PACKET_BLOCK_UPDATE, block_update_payload(pos, state_id));
            out.push(frame.clone());
            broadcast_frames.push(frame);
        }
        out.push((
            PACKET_BLOCK_CHANGED_ACK,
            block_changed_ack_payload(sequence),
        ));
        out.extend(inventory_frames);
        if let Some((name, source, pos, volume, pitch, seed)) = sound {
            let frame = crate::sound::sound_frame(name, source, pos, volume, pitch, seed);
            out.push(frame.clone());
            broadcast_frames.push(frame);
        }
        if let Some((drop_dim, drop_pos, item_id)) = drop_request {
            self.spawn_returned_container_drop(
                &drop_dim,
                drop_pos,
                item_id,
                &mut out,
                &mut broadcast_frames,
            );
        }
        self.broadcast_except_in(uuid, Some(dimension), &broadcast_frames);
        Some(out)
    }

    pub(super) fn handle_use_item_on_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let hand_id = read_varint(payload, &mut idx);
        let hand = if hand_id == Some(1) {
            "off_hand"
        } else {
            "main_hand"
        };
        let Some(packed) = read_i64_be(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(direction) = read_u8(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(hit_x) = read_f32_be(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(hit_y) = read_f32_be(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(hit_z) = read_f32_be(payload, &mut idx) else {
            return Vec::new();
        };
        if read_u8(payload, &mut idx).is_none() || read_u8(payload, &mut idx).is_none() {
            return Vec::new();
        }
        let Some(sequence) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        let (x, y, z) = unpack_block_pos(packed);
        // 26.4.1 画 / 物品展示框 / 发光展示框是非方块物品（items.tsv 中 block_state_id = -1），
        // 且 KEEP(255) 在 direction_offset 下会返回 None，因此必须在方块放置与朝向转换前
        // 独立走 HangingEntity 放置分支。
        {
            let selected_item = self
                .players
                .lock_shard(uuid)
                .get(uuid)
                .map(|session| session.inventory.selected_stack().item);
            if let Some(kind) = selected_item.and_then(paintings::DecorationKind::from_item_id) {
                let (dimension, yaw, survival, can_place) = {
                    let players = self.players.lock_shard(uuid);
                    let Some(session) = players.get(uuid) else {
                        return Vec::new();
                    };
                    (
                        session.dimension.clone(),
                        session.yaw,
                        session.game_mode == GameMode::Survival,
                        !session.survival.dead
                            && matches!(session.game_mode, GameMode::Creative | GameMode::Survival),
                    )
                };
                let rolled_back = vec![
                    (
                        PACKET_BLOCK_CHANGED_ACK,
                        block_changed_ack_payload(sequence),
                    ),
                    (
                        PACKET_BLOCK_UPDATE,
                        block_update_payload(
                            (x, y, z),
                            self.get_block_in(&dimension, x, y, z)
                                .unwrap_or(u32::from(AIR_STATE_ID)),
                        ),
                    ),
                ];
                if !can_place || !self.player_can_place(&dimension, x, y, z) {
                    return rolled_back;
                }
                let is_solid = |pos: &(i32, i32, i32)| {
                    self.get_block_in(&dimension, pos.0, pos.1, pos.2)
                        .and_then(|state| self.registry.block_state_name(state))
                        .is_some_and(paintings::is_supporting_surface)
                };
                let request = paintings::PlaceRequest {
                    kind,
                    clicked_pos: (x, y, z),
                    raw_facing: direction,
                    yaw_degrees: yaw,
                    painting_variant: None,
                    framed_item: None,
                    item_rotation: 0,
                    invisible: false,
                    dimension: &dimension,
                };
                match paintings::place_hanging(&request, is_solid, &self.hangings) {
                    Ok(outcome) => {
                        self.broadcast_except_in(uuid, Some(&dimension), &outcome.frames);
                        let mut out = outcome.frames;
                        out.push((
                            PACKET_BLOCK_CHANGED_ACK,
                            block_changed_ack_payload(sequence),
                        ));
                        if survival {
                            let mut players = self.players.lock_shard(uuid);
                            if let Some(session) = players.get_mut(uuid) {
                                session.inventory.consume_selected(1);
                                let current = session.inventory.selected_stack();
                                out.push((
                                    PACKET_CONTAINER_SET_SLOT,
                                    container_set_slot_payload(
                                        inventory_to_menu_slot(session.inventory.selected_index()),
                                        &current,
                                    ),
                                ));
                            }
                        }
                        return out;
                    }
                    Err(_) => return rolled_back,
                }
            }
        }
        let Some((dx, dy, dz)) = direction_offset(direction) else {
            return Vec::new();
        };
        let (tx, ty, tz) = (x + dx, y + dy, z + dz);

        // 先派发 UseItemOn：插件返回动作时取消原版放置（对齐 v4 方块交互）。
        if external_bridge::has_sink()
            && let Some(player) = self.external_player(uuid) {
                let dimension = player.dimension.clone();
                let state = self
                    .get_block_in(&dimension, x, y, z)
                    .unwrap_or(u32::from(AIR_STATE_ID));
                let block_name = self
                    .registry
                    .block_state_name(state)
                    .map(str::to_string)
                    .unwrap_or_default();
                let actions = external_bridge::dispatch(ExternalEvent::UseItemOn {
                    player,
                    x,
                    y,
                    z,
                    block_state: state,
                    block_name,
                    hand: hand.to_string(),
                    sequence,
                });
                if !actions.is_empty() {
                    let mut out = self.apply_external_actions(uuid, actions);
                    out.push((
                        PACKET_BLOCK_CHANGED_ACK,
                        block_changed_ack_payload(sequence),
                    ));
                    return out;
                }
            }

        // 方块行为 `on_use` 分发入口：空注册表时经 AtomicBool 零开销早退。
        let dimension = {
            let players = self.players.lock_shard(uuid);
            let Some(session) = players.get(uuid) else {
                return Vec::new();
            };
            session.dimension.clone()
        };
        if self.has_block_behaviors()
            && let Some(_guard) = BehaviorDispatchGuard::enter() {
                let tick = self.world_tick.load(Ordering::Relaxed);
                let state = self
                    .get_block_in(&dimension, x, y, z)
                    .unwrap_or(u32::from(AIR_STATE_ID));
                if let Some(base) = behavior_context(self, &dimension, x, y, z, state, tick, tick) {
                    let actor = actor_handle_for(uuid);
                    let held_slot = {
                        let players = self.players.lock_shard(uuid);
                        players
                            .get(uuid)
                            .map(|session| item_slot_handle_for(actor, session.inventory.selected_index()))
                    };
                    if let Some(held_slot) = held_slot {
                        let frames = self.dispatch_block_use(&UseEvent {
                            base,
                            actor,
                            hand: if hand == "main_hand" {
                                BehaviorHand::Main
                            } else {
                                BehaviorHand::Off
                            },
                            face: behavior_face(direction),
                            held_slot,
                        });
                        broadcast_behavior_frames(self, &dimension, &frames);
                    }
                }
            }

        // 右键方块交互：工作台/熔炉/容器窗口优先打开，不触发放置。
        // 调试棒右键：循环选中属性键的有效值（仅创造模式）。
        {
            let mut players = self.players.lock_shard(uuid);
            let mut result = None;
            if let Some(session) = players.get_mut(uuid)
                && session.game_mode == GameMode::Creative
                && crate::debug_stick::is_debug_stick(
                    self.registry,
                    session.inventory.selected_stack().item,
                )
                && let Some(state) = self.get_block_in(&dimension, x, y, z)
                && let Some((base, first_key)) =
                    crate::debug_stick::next_property_key(self.registry, state, None, false)
            {
                let key = session
                    .debug_stick_state
                    .selected_key(&base)
                    .map(str::to_string)
                    .unwrap_or(first_key);
                session.debug_stick_state.select(base, key.clone());
                result = crate::debug_stick::next_property_value(self.registry, state, &key, false);
            }
            drop(players);
            if let Some(next_state) = result {
                let _ = self.set_block_in(&dimension, x, y, z, next_state);
                return vec![
                    (PACKET_BLOCK_UPDATE, block_update_payload((x, y, z), next_state)),
                    (PACKET_BLOCK_CHANGED_ACK, block_changed_ack_payload(sequence)),
                ];
            }
        }
        let base_block = self
            .get_block_in(&dimension, x, y, z)
            .and_then(|state| self.registry.block_state_name(state))
            .map(|name| name.split('[').next().unwrap_or(name).to_string())
            .unwrap_or_default();
        let interaction = if base_block == "minecraft:crafting_table" {
            Some(self.open_crafting_table_for(uuid))
        } else if matches!(
            base_block.as_str(),
            "minecraft:anvil" | "minecraft:chipped_anvil" | "minecraft:damaged_anvil"
        ) {
            Some(self.open_anvil_for(uuid, &dimension, x, y, z))
        } else if base_block == "minecraft:enchanting_table" {
            Some(self.open_enchanting_table_for(uuid, &dimension, x, y, z))
        } else if base_block == "minecraft:grindstone" {
            Some(self.open_grindstone_for(uuid, &dimension, x, y, z))
        } else if base_block == "minecraft:smithing_table" {
            Some(self.open_smithing_for(uuid, &dimension, x, y, z))
        } else if base_block == "minecraft:ender_chest" {
            Some(self.open_ender_chest_for(uuid))
        } else if base_block == "minecraft:beacon" {
            Some(self.open_beacon_for(uuid, &dimension, x, y, z))
        } else if matches!(
            base_block.as_str(),
            "minecraft:furnace" | "minecraft:blast_furnace" | "minecraft:smoker"
        ) {
            Some(self.open_furnace_for(uuid, &dimension, x, y, z))
        } else if base_block == "minecraft:brewing_stand" {
            Some(self.open_brewing_for(uuid, &dimension, x, y, z))
        } else if base_block.ends_with("_bed") {
            Some(self.set_bed_spawn_for(uuid, &dimension, x, y, z))
        } else if (base_block == "minecraft:sign" || base_block.ends_with("_sign"))
            && self.block_entity(&dimension, x, y, z).is_some()
        {
            Some(vec![(
                PACKET_OPEN_SIGN_EDITOR,
                open_sign_editor_payload((x, y, z), true),
            )])
        } else if let Some(entity) = self.block_entity(&dimension, x, y, z)
            && containers::is_container_block_entity(&entity)
        {
            Some(self.open_container_for(uuid, &dimension, x, y, z))
        } else {
            None
        };
        if let Some(mut opened) = interaction
            && !opened.is_empty()
        {
            opened.push((
                PACKET_BLOCK_CHANGED_ACK,
                block_changed_ack_payload(sequence),
            ));
            return opened;
        }
        // 右键木门/活板门/栅栏门：切换 open 状态。
        if let Some(mut open_frames) = self.toggle_openable_for(uuid, &dimension, x, y, z) {
            open_frames.push((
                PACKET_BLOCK_CHANGED_ACK,
                block_changed_ack_payload(sequence),
            ));
            return open_frames;
        }
        // 右键拉杆/按钮：切换输入信号并触发红石传播。
        if let Some(mut redstone_frames) = self.toggle_redstone_input(
            uuid,
            &dimension,
            x,
            y,
            z,
            self.world_tick.load(Ordering::Relaxed),
        ) {
            redstone_frames.push((
                PACKET_BLOCK_CHANGED_ACK,
                block_changed_ack_payload(sequence),
            ));
            return redstone_frames;
        }

        // 26.4.1 JukeboxBlock.useItemOn / useWithoutItem：插入或弹出唱片。
        if let Some(frames) = self.handle_jukebox_use_item_on(
            uuid,
            &dimension,
            (x, y, z),
            hand,
            sequence,
        ) {
            return frames;
        }

        // 26.4.1 CakeBlock / CandleCakeBlock / CandleBlock 右键语义。
        if let Some(frames) = self.handle_cake_or_candle_use_item_on(
            uuid,
            &dimension,
            (x, y, z),
            hit_y as f64,
            sequence,
            hand,
        ) {
            return frames;
        }

        // 水桶/岩浆桶放置与收集、打火石点火。
        if let Some(frames) =
            self.apply_bucket_or_flint_for(uuid, &dimension, (x, y, z), (tx, ty, tz), sequence)
        {
            return frames;
        }

        // 骨粉催熟：右键作物且主手为骨粉时优先于方块放置。
        if random_ticks::crop_max_age(&base_block).is_some() {
            let uses_bone_meal = {
                let players = self.players.lock_shard(uuid);
                players.get(uuid).is_some_and(|session| {
                    let stack = session.inventory.selected_stack();
                    self.registry
                        .item(stack.item)
                        .is_some_and(|info| info.name == "minecraft:bone_meal")
                })
            };
            if uses_bone_meal {
                return self.apply_bone_meal_for(uuid, &dimension, x, y, z, sequence);
            }
        }

        // 26.4.1 SpawnEggItem.useOn：非刷怪蛋返回 None 继续默认放置/交互。
        if let Some(frames) = self.handle_spawn_egg_use_on_for(
            uuid,
            hand_id.unwrap_or(0),
            (x, y, z),
            direction,
            sequence,
        ) {
            return frames;
        }

        let mut out = ReplyFrames::new();
        let mut block_broadcast: ReplyFrames = Vec::new();
        // 先取会话快照并立刻释放分片锁：后续 set_block_in 会触发邻域连接广播，
        // 若持 players 锁调用会重入同一分片导致自死锁（开关门/放置断连根因）。
        let (dimension, can_place, yaw, pitch, selected_state_id, survival, selected_stack) = {
            let players = self.players.lock_shard(uuid);
            let Some(session) = players.get(uuid) else {
                return Vec::new();
            };
            let dim = session.dimension.clone();
            let can_place = !session.survival.dead
                && matches!(session.game_mode, GameMode::Creative | GameMode::Survival);
            let selected_stack = session.inventory.selected_stack();
            let state_id = self
                .registry
                .item(selected_stack.item)
                .and_then(|info| u32::try_from(info.block_state_id).ok());
            (
                dim,
                can_place,
                session.yaw,
                session.pitch,
                state_id,
                session.game_mode == GameMode::Survival,
                selected_stack,
            )
        };
        // 26.4.1 `BlockPlaceContext.replaceClicked`：点击可替换方块（空气/流体/植物/雪等），
        // 或点击同种非 double 台阶且点击面/命中高度满足 `SlabBlock.canBeReplaced` 几何条件时，
        // 目标是点击格自身，而不是点击面外侧的目标格。
        let mut replacing_clicked = false;
        if let Some(state_id) = selected_state_id
            && let Some(name) = self.registry.block_state_name(state_id)
            && let Some(clicked_id) = self.get_block_in(&dimension, x, y, z)
            && let Some(clicked_name) = self.registry.block_state_name(clicked_id)
        {
            let (item_base, _) = crate::redstone::parse_state_name(name);
            let (clicked_base, clicked_props) =
                crate::redstone::parse_state_name(clicked_name);
            if item_base.ends_with("_slab") && clicked_base == item_base {
                if clicked_props.get("type").copied() != Some("double") {
                    // SlabBlock.canBeReplaced：初始 replaceClicked=true 时按点击面与
                    // (clickLocation.y - clickedPos.y > 0.5) 决定是否合并。
                    let click_top = hit_y > 0.5;
                    let horizontal = (2..=5).contains(&direction);
                    replacing_clicked = match clicked_props.get("type").copied() {
                        Some("bottom") => direction == 1 || (click_top && horizontal),
                        _ => direction == 0 || (!click_top && horizontal),
                    };
                }
            } else if !matches!(
                clicked_base,
                "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
            ) && tools::can_be_replaced_clicked(clicked_name)
            {
                // 26.4.1 `BlockPlaceContext.replaceClicked()` 先排除空气：
                // 点击空气时目标仍是点击面外侧相邻格，只有水/植物等非空可替换方块
                // 才改为原位替换。
                replacing_clicked = true;
            }
        }
        let (tx, ty, tz) = if replacing_clicked {
            (x, y, z)
        } else {
            (tx, ty, tz)
        };
        // 编辑区域保护：拒绝放置时回滚客户端预测，不消耗物品/不触发放置广播。
        if !self.player_can_place(&dimension, tx, ty, tz) {
            out.push((
                PACKET_BLOCK_CHANGED_ACK,
                block_changed_ack_payload(sequence),
            ));
            let state = self
                .get_block_in(&dimension, tx, ty, tz)
                .unwrap_or(u32::from(AIR_STATE_ID));
            out.push((
                PACKET_BLOCK_UPDATE,
                block_update_payload((tx, ty, tz), state),
            ));
            return out;
        }
    if can_place
        && let Some(state_id) = selected_state_id
    {
        let getter = |gx: i32, gy: i32, gz: i32| -> Option<String> {
            self.get_block_in(&dimension, gx, gy, gz)
                .and_then(|id| self.registry.block_state_name(id))
                .map(str::to_string)
        };
        let is_door = self
            .registry
            .block_state_name(state_id)
            .is_some_and(|name| name.split('[').next().unwrap_or(name).ends_with("_door"));
        let door_states = if is_door {
            tools::door_place_states(
                self.registry,
                state_id,
                yaw,
                (tx, ty, tz),
                x as f64 + hit_x as f64,
                z as f64 + hit_z as f64,
                getter,
            )
        } else {
            None
        };
        let target_name = self
            .get_block_in(&dimension, tx, ty, tz)
            .and_then(|id| self.registry.block_state_name(id));
        let water_source = target_name
            .is_some_and(|name| matches!(fluid::fluid_at(name), Some((fluid::FluidKind::Water, 0))));
        let (click_rel_x, click_rel_y, click_rel_z) = if replacing_clicked {
            (hit_x, hit_y, hit_z)
        } else {
            (
                hit_x - dx as f32,
                hit_y - dy as f32,
                hit_z - dz as f32,
            )
        };
        let placement_ctx = tools::PlaceContext {
            clicked_face: direction,
            click_x: click_rel_x,
            click_y: click_rel_y,
            click_z: click_rel_z,
            yaw_degrees: yaw,
            pitch_degrees: pitch,
            replacing_clicked_on_block: replacing_clicked,
            sneaking: false,
            water_source,
        };
        let oriented_opt = if is_door {
            door_states.map(|(lower, _)| lower)
        } else {
            tools::oriented_place_state_with_context(
                self.registry,
                state_id,
                (tx, ty, tz),
                &placement_ctx,
                getter,
            )
        };
        let oriented_opt = oriented_opt.map(|oriented| {
            pick::apply_block_state_props(
                self.registry,
                oriented,
                &selected_stack.block_state,
            )
        });
        let upper = door_states.map(|(_, upper)| {
            pick::apply_block_state_props(
                self.registry,
                upper,
                &selected_stack.block_state,
            )
        });
        // 原版 `BlockItem.place` 可替换空气与流体（水/岩浆源及流动状态），避免水流入破洞后无法放置。
        let is_replaceable_state = |id: u32| {
            id == AIR_STATE_ID as u32
                || self.registry.block_state_name(id).is_some_and(|name| {
                    fluid::fluid_at(name).is_some() || tools::can_be_replaced_clicked(name)
                })
        };
        let target_replaceable = replacing_clicked
            || self
                .get_block_in(&dimension, tx, ty, tz)
                .is_none_or(is_replaceable_state);
        let upper_replaceable = self
            .get_block_in(&dimension, tx, ty + 1, tz)
            .is_none_or(is_replaceable_state);
        // 26.4.1 `StandingAndWallBlockItem.canPlace` / `BlockItem.canPlace`：
        // 放置状态 `canSurvive` 失败（浮空火把/无支撑铁轨/悬空门等）拒绝放置并回滚预测。
        let survive_ok = oriented_opt
            .and_then(|oriented| self.registry.block_state_name(oriented))
            .is_none_or(|name| {
                tools::can_survive_at(&getter, (tx, ty, tz), name)
                    // 门的上半格支撑（同门下半格）在下半格写入后才成立，跳过前置检查。
                    && (upper.is_none()
                        || is_door
                        || upper.is_none_or(|upper_id| {
                            self.registry
                                .block_state_name(upper_id)
                                .is_none_or(|upper_name| {
                                    tools::can_survive_at(&getter, (tx, ty + 1, tz), upper_name)
                                })
                        }))
            });
        if !survive_ok {
            out.push((
                PACKET_BLOCK_CHANGED_ACK,
                block_changed_ack_payload(sequence),
            ));
            let state = self
                .get_block_in(&dimension, tx, ty, tz)
                .unwrap_or(u32::from(AIR_STATE_ID));
            out.push((
                PACKET_BLOCK_UPDATE,
                block_update_payload((tx, ty, tz), state),
            ));
            if is_door {
                let upper_state = self
                    .get_block_in(&dimension, tx, ty + 1, tz)
                    .unwrap_or(u32::from(AIR_STATE_ID));
                out.push((
                    PACKET_BLOCK_UPDATE,
                    block_update_payload((tx, ty + 1, tz), upper_state),
                ));
            }
            return out;
        }
        let can_place_upper = upper.is_some()
            && upper_replaceable
            && self.player_can_place(&dimension, tx, ty + 1, tz);
        // 原版 `Level.isUnobstructed`：目标方块碰撞形状与玩家/生物实体 AABB 相交时禁止放置；
        // 液体（水/岩浆源与流动）可被替换但同样受实体阻挡约束，阻止时回滚客户端预测。
        if target_replaceable
            && let Some(oriented) = oriented_opt
        {
            let mut blocked = self
                .registry
                .block_state_name(oriented)
                .is_some_and(|name| self.placement_entity_obstruction(&dimension, name, (tx, ty, tz)));
            if !blocked
                && can_place_upper
                && let Some(upper_id) = upper
            {
                blocked = self
                    .registry
                    .block_state_name(upper_id)
                    .is_some_and(|name| {
                        self.placement_entity_obstruction(&dimension, name, (tx, ty + 1, tz))
                    });
            }
            if blocked {
                out.push((
                    PACKET_BLOCK_CHANGED_ACK,
                    block_changed_ack_payload(sequence),
                ));
                let state = self
                    .get_block_in(&dimension, tx, ty, tz)
                    .unwrap_or(u32::from(AIR_STATE_ID));
                out.push((
                    PACKET_BLOCK_UPDATE,
                    block_update_payload((tx, ty, tz), state),
                ));
                if is_door && upper.is_some() {
                    let upper_state = self
                        .get_block_in(&dimension, tx, ty + 1, tz)
                        .unwrap_or(u32::from(AIR_STATE_ID));
                    out.push((
                        PACKET_BLOCK_UPDATE,
                        block_update_payload((tx, ty + 1, tz), upper_state),
                    ));
                }
                return out;
            }
        }
        if let Some(oriented) = oriented_opt
            && target_replaceable
            && let Some(previous_state_id) = self
                .set_block_in(&dimension, tx, ty, tz, oriented)
        {
                // 回读 set_block_in 后的实际状态：邻域连接（栅栏/墙/玻璃板/楼梯等）已由
                // refresh_shape_neighbors 计算，避免把未连接的初始 predicted state 覆盖给客户端。
                let placed = self
                    .get_block_in(&dimension, tx, ty, tz)
                    .unwrap_or(oriented);
                out.push((
                    PACKET_BLOCK_UPDATE,
                    block_update_payload((tx, ty, tz), placed),
                ));
                block_broadcast.push((
                    PACKET_BLOCK_UPDATE,
                    block_update_payload((tx, ty, tz), placed),
                ));
                // 原版方块放置音效：仅在实际放置成功后按材质族发送一次（actor 直接返回帧，
                // 其他玩家经 block_broadcast 广播一次，替换旧的 UseItemOn 无条件 stone.place）。
                let placed_name = self
                    .registry
                    .block_state_name(placed)
                    .unwrap_or("minecraft:stone");
                let place_sound = crate::sound::sound_frame(
                    crate::sound::block_place_sound(placed_name),
                    crate::sound::SOURCE_BLOCK,
                    (f64::from(tx) + 0.5, f64::from(ty) + 0.5, f64::from(tz) + 0.5),
                    0.8,
                    1.0,
                    i64::from(tx) * 31 + i64::from(ty) * 17 + i64::from(tz),
                );
                out.push(place_sound.clone());
                block_broadcast.push(place_sound);
                if let Some(upper_id) = upper.filter(|_| can_place_upper)
                    && self
                        .set_block_in(&dimension, tx, ty + 1, tz, upper_id)
                        .is_some()
                {
                    let placed_upper = self
                        .get_block_in(&dimension, tx, ty + 1, tz)
                        .unwrap_or(upper_id);
                    out.push((
                        PACKET_BLOCK_UPDATE,
                        block_update_payload((tx, ty + 1, tz), placed_upper),
                    ));
                    block_broadcast.push((
                        PACKET_BLOCK_UPDATE,
                        block_update_payload((tx, ty + 1, tz), placed_upper),
                    ));
                }
                let be_frames = pick::apply_block_entity_data_on_place(
                    self,
                    &dimension,
                    tx,
                    ty,
                    tz,
                    &selected_stack,
                );
                if !be_frames.is_empty() {
                    out.extend(be_frames.iter().cloned());
                    block_broadcast.extend(be_frames);
                }
                // 方块行为 `on_placed` 分发入口：空注册表时经 AtomicBool 零开销早退。
                if self.has_block_behaviors()
                    && let Some(_guard) = BehaviorDispatchGuard::enter()
                {
                    let tick = self.world_tick.load(Ordering::Relaxed);
                    if let Some(base) =
                        behavior_context(self, &dimension, tx, ty, tz, placed, tick, tick ^ ((tx as u64) << 32) ^ ((tz as u64) << 16))
                    {
                        let frames = self.dispatch_block_placed(&PlacedEvent {
                            base,
                            previous_state_id,
                            source: PlaceSource::Player(actor_handle_for(uuid)),
                        });
                        broadcast_behavior_frames(self, &dimension, &frames);
                    }
                }
                if survival {
                    let mut players = self.players.lock_shard(uuid);
                    if let Some(session) = players.get_mut(uuid) {
                        session.inventory.consume_selected(1);
                        let current = session.inventory.selected_stack();
                        out.push((
                            PACKET_CONTAINER_SET_SLOT,
                            container_set_slot_payload(
                                inventory_to_menu_slot(session.inventory.selected_index()),
                                &current,
                            ),
                        ));
                    }
                }
            }
        }
        out.push((
            PACKET_BLOCK_CHANGED_ACK,
            block_changed_ack_payload(sequence),
        ));
        self.broadcast_except_in(uuid, Some(&dimension), &block_broadcast);
        if !block_broadcast.is_empty() && external_bridge::has_sink()
            && let Some(player) = self.external_player(uuid) {
                let state = self
                    .get_block_in(&dimension, tx, ty, tz)
                    .unwrap_or(u32::from(AIR_STATE_ID));
                let block_name = self
                    .registry
                    .block_state_name(state)
                    .map(str::to_string)
                    .unwrap_or_default();
                let actions = external_bridge::dispatch(ExternalEvent::BlockPlace {
                    player,
                    x: tx,
                    y: ty,
                    z: tz,
                    block_state: state,
                    block_name,
                });
                out.extend(self.apply_external_actions(uuid, actions));
            }
        out
    }

    /// 进食计时到期时消耗 1 个食物并结算饥饿/饱和/食物效果与容器同步。
    /// 由 `status_effects.rs::tick_effects_for` 每 tick 驱动。
    pub(super) fn tick_food_eating_for(&self, uuid: &Uuid, tick: u64) -> ReplyFrames {
        if eating_active(uuid).load(Ordering::Relaxed) == 0 {
            return Vec::new();
        }
        let pending = {
            let mut states = eating_states(uuid).lock().unwrap_or_else(|e| e.into_inner());
            let key = (self.world_addr(), *uuid);
            if states
                .get(&key)
                .is_some_and(|state| tick >= state.complete_at_tick)
            {
                eating_active(uuid).fetch_sub(1, Ordering::Relaxed);
                states.remove(&key)
            } else {
                None
            }
        };
        let Some(pending) = pending else {
            return Vec::new();
        };
        let Some((nutrition, saturation)) = food::food_properties(&pending.item_name) else {
            return Vec::new();
        };
        let mut out = ReplyFrames::new();
        let mut broadcast = ReplyFrames::new();
        let mut food_effects: Vec<(u32, i32, i32)> = Vec::new();
        let mut clear_poison = false;
        let mut chorus_position = None;
        let mut returned_bottle_drop = None;
        {
            let mut players = self.players.lock_shard(uuid);
            let Some(session) = players.get_mut(uuid) else {
                return Vec::new();
            };
            if session.survival.dead {
                return Vec::new();
            }
            let slot = session.inventory.selected_index();
            let stack = session.inventory.get(slot);
            if stack.is_empty()
                || self
                    .registry
                    .item(stack.item)
                    .is_none_or(|info| info.name != pending.item_name)
            {
                return Vec::new();
            }
            let mut updated = stack;
            updated.count -= 1;
            if updated.count <= 0 {
                updated = ItemStack::empty();
            }
            session.inventory.set(slot, updated);
            // 蜂蜜瓶饮用后返还空玻璃瓶，并清除 poison。
            if pending.item_name == "minecraft:honey_bottle"
                && let Some(bottle) = self.registry.item_id("minecraft:glass_bottle")
            {
                if !add_returned_container_item(&mut session.inventory, bottle, slot) {
                    returned_bottle_drop = Some((session.dimension.clone(), session.position, bottle));
                }
                clear_poison = true;
            }
            session.survival.food =
                (session.survival.food + nutrition).min(crate::player::MAX_FOOD);
            session.survival.saturation = (session.survival.saturation + saturation)
                .clamp(0.0, session.survival.food as f32);
            out.extend(Self::inventory_frames(&session.inventory));
            let (sync, _) = self.prepare_survival_sync(uuid, session);
            out.extend(sync);
            if pending.item_name == "minecraft:chorus_fruit" {
                chorus_position = Some(session.position);
            }
            for effect in food::food_effects(&pending.item_name) {
                if let Some(effect_id) = effects::effect_id(effect.effect) {
                    food_effects.push((effect_id, effect.amplifier, effect.duration_ticks));
                }
            }
        }
        if let Some((dim, position, bottle)) = returned_bottle_drop {
            self.spawn_returned_container_drop(&dim, position, bottle, &mut out, &mut broadcast);
            self.broadcast_except(uuid, &broadcast);
        }
        if clear_poison {
            out.extend(self.remove_effect(uuid, effects::effect_id("poison").unwrap_or(18)));
        }
        for (effect_id, amplifier, duration) in food_effects {
            out.extend(self.apply_effect(uuid, effect_id, amplifier, duration));
        }
        if let Some((px, py, pz)) = chorus_position {
            // 紫颂果随机短距传送（wiki Food#Effects）：有界候选，优先落在固体支撑的安全空格。
            let (tx, ty, tz) = (px.floor() as i32, py.floor() as i32, pz.floor() as i32);
            let dim = self.dimension_of(uuid).unwrap_or_else(|| OVERWORLD.to_string());
            let seed = (tick as i64)
                ^ ((tx as i64).wrapping_mul(0x9E37_79B9))
                ^ ((tz as i64).wrapping_mul(0xBF58_476D));
            for offset in 0..16 {
                let dx = ((seed.wrapping_mul(offset + 1).rotate_left(13)) % 9) as i32 - 4;
                let dz = ((seed.wrapping_mul(offset + 7).rotate_left(19)) % 9) as i32 - 4;
                let (nx, nz) = (tx + dx, tz + dz);
                let support = self
                    .get_block_in(&dim, nx, ty - 1, nz)
                    .and_then(|id| self.registry.block_state_name(id))
                    .is_some_and(|name| {
                        name.split('[').next().unwrap_or(name) != "minecraft:air"
                            && fluid::fluid_at(name).is_none()
                    });
                let head = self
                    .get_block_in(&dim, nx, ty, nz)
                    .and_then(|id| self.registry.block_state_name(id))
                    .is_some_and(|name| matches!(name.split('[').next().unwrap_or(name), "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"));
                if support && head {
                    out.extend(self.teleport_for(uuid, nx as f64 + 0.5, ty as f64, nz as f64 + 0.5));
                    break;
                }
            }
        }
        out.push(crate::sound::sound_frame(
            "minecraft:entity.player.eat",
            crate::sound::SOURCE_PLAYER,
            self.players.lock_shard(uuid).get(uuid).map_or((0.0, 0.0, 0.0), |s| s.position),
            0.5,
            1.0,
            tick as i64,
        ));
        out
    }

    /// `ServerboundSetCarriedItemPacket`：slot i16 BE。
    pub(super) fn handle_set_carried_item_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(slot) = read_i16_be(payload, &mut idx) else {
            return Vec::new();
        };
        if !(0..9).contains(&slot) {
            return Vec::new();
        }
        let mut players = self.players.lock_shard(uuid);
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        session.inventory.selected = slot as u8;
        // 原版 `ServerGamePacketListenerImpl.handleSetCarriedItem` 只更新服务端
        // `Inventory.selected` + `resetLastActionTime`，不回发任何包。此处若回发
        // `ClientboundSetHeldSlotPacket`，客户端会把本地滚轮选择覆盖回去（回弹）。
        Vec::new()
    }

}
