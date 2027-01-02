//! Play 世界状态：按玩家 UUID 保存会话（背包/游戏模式/生存/位置/挖掘），
//! 共享区块缓存与后台流式加载队列，并持久化玩家数据与脏区块。
//!
//! 出生区块与已缓存区块同步下发以避免入服等待；其余区块由后台工作线程异步生成
//! 并经 [`PlayWorld::poll_ready_for`] 按玩家批量下发，移动/交互不阻塞在地形生成上。

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, RwLock, Weak};
#[cfg(test)]
use std::sync::LockResult;
use std::time::{Duration, Instant};

use bytes::{Bytes, BytesMut};
use qexed_block_behavior::{
    BehaviorAction, BlockAddress, BlockBehaviorRegistry, CommandSource, OutputEvent, ScheduledTick,
};
use qexed_sdk_core::{
    BehaviorCtx, CommandBuffer, CoreCommand, CoreSdk, EntityState, RawId,
};
use uuid::Uuid;

use crate::admin::ServerAdmin;
use crate::anvil::{self, ANVIL_WINDOW_ID, AnvilSession};
use crate::beacon::{self, BEACON_WINDOW_ID};
use crate::block_entities::{self, BlockEntity, block_entity_data_frame};
use crate::border::WorldBorder;
use crate::brewing::{self, BREWING_WINDOW_ID, BrewingState};
use crate::codec::{
    BUNGEECORD_CHANNEL_MODERN, MIN_Y, PACKET_ADD_ENTITY, PACKET_BLOCK_CHANGED_ACK,
    PACKET_BLOCK_UPDATE, PACKET_BOSS_EVENT, PACKET_CHUNK_BATCH_FINISHED, PACKET_CHUNK_BATCH_START,
    PACKET_COMMAND_SUGGESTIONS, PACKET_COMMANDS, PACKET_CONTAINER_CLOSE, PACKET_CONTAINER_SET_CONTENT,
    PACKET_CONTAINER_SET_SLOT,
    PACKET_CUSTOM_PAYLOAD, PACKET_DISCONNECT, PACKET_FORGET_LEVEL_CHUNK, PACKET_GAME_EVENT,
    PACKET_LEVEL_CHUNK_WITH_LIGHT, PACKET_LIGHT_UPDATE, PACKET_ENTITY_EVENT, PACKET_LEVEL_EVENT, PACKET_OPEN_SIGN_EDITOR,
    PACKET_PLAYER_ABILITIES, PACKET_SET_ACTION_BAR_TEXT,
    PACKET_PLAYER_COMBAT_KILL, PACKET_PLAYER_INFO_REMOVE, PACKET_PLAYER_INFO_UPDATE,
    PACKET_PLAYER_POSITION, PACKET_REMOVE_ENTITIES, PACKET_RESPAWN, PACKET_SET_CHUNK_CACHE_CENTER,
    PACKET_SET_CHUNK_CACHE_RADIUS, PACKET_SET_CURSOR_ITEM, PACKET_SET_DEFAULT_SPAWN_POSITION,
    PACKET_SET_ENTITY_DATA, PACKET_SET_EXPERIENCE, PACKET_SET_HEALTH, PACKET_SET_HELD_SLOT,
    PACKET_SET_SUBTITLE_TEXT, PACKET_SET_TITLE_TEXT, PACKET_SET_TITLES_ANIMATION,
    PACKET_CLEAR_TITLES, PACKET_SET_TIME, PACKET_SYSTEM_CHAT, PACKET_TELEPORT_ENTITY, PACKET_TRANSFER,
    PACKET_UPDATE_MOB_EFFECT, PACKET_REMOVE_MOB_EFFECT,
    SERVERBOUND_ATTACK, SERVERBOUND_CHANGE_GAME_MODE, SERVERBOUND_CHAT_COMMAND,
    SERVERBOUND_CHAT_COMMAND_SIGNED, SERVERBOUND_CHAT, SERVERBOUND_CLIENT_COMMAND,
    SERVERBOUND_COMMAND_SUGGESTION, SERVERBOUND_CONTAINER_BUTTON_CLICK,
    SERVERBOUND_CONTAINER_CLICK, SERVERBOUND_CONTAINER_CLOSE,
    SERVERBOUND_CUSTOM_PAYLOAD,
    SERVERBOUND_INTERACT,
    SERVERBOUND_MOVE_PLAYER_POS, SERVERBOUND_MOVE_PLAYER_POS_ROT, SERVERBOUND_MOVE_PLAYER_ROT,
    SERVERBOUND_MOVE_PLAYER_STATUS_ONLY, SERVERBOUND_PLAYER_ACTION, SERVERBOUND_RENAME_ITEM,
    SERVERBOUND_SET_BEACON, SERVERBOUND_SET_CARRIED_ITEM, SERVERBOUND_SIGN_UPDATE,
    SERVERBOUND_SET_CREATIVE_MODE_SLOT, SERVERBOUND_USE_ITEM, SERVERBOUND_USE_ITEM_ON,
    add_entity_payload,
    block_changed_ack_payload, block_update_payload, boss_event_add_payload,
    boss_event_remove_payload, bungeecord_connect_payload, chunk_batch_finished_payload,
    chunk_batch_start_payload, command_suggestions_payload, container_close_payload,
    container_set_content_payload,
    container_set_slot_payload, container_set_slot_payload_for, custom_payload_payload,
    disconnect_payload,
    entity_custom_name_payload, entity_event_payload, entity_health_payload, forget_level_chunk_payload, game_event_payload,
    level_event_payload,
    inventory_to_menu_slot, menu_slot_to_inventory, open_sign_editor_payload, parse_custom_payload,
    player_abilities_payload_for, player_combat_kill_payload,
    player_info_remove_payload, player_info_update_payload,
    player_position_payload, read_f32_be,
    read_f64_be, read_i16_be, read_i64_be, read_string, read_u8, read_varint, remove_entities_payload,
    remove_mob_effect_payload,
    respawn_payload_in, set_action_bar_text_payload, set_chunk_cache_center_payload,
    set_chunk_cache_radius_payload, set_cursor_item_payload, set_default_spawn_position_payload, set_experience_payload,
    set_health_payload_values, set_held_slot_payload, set_subtitle_text_payload,
    set_time_payload, set_title_text_payload, set_titles_animation_payload,
    clear_titles_payload, split_inbound,
    stable_uuid_bytes, system_chat_payload, teleport_entity_payload, transfer_payload,
    unpack_block_pos, update_mob_effect_payload, MenuItemStack,
};
use crate::commands::{self, Command, WorldBorderAction};
use crate::containers::{self, CONTAINER_WINDOW_ID, ENDER_CHEST_WINDOW_ID};
use crate::crafting::{
    self, CRAFTING_TABLE_WINDOW_ID, CraftingGrid, table_crafting_content_payload,
    table_slot_to_inventory,
};
use crate::dimension::{self, OVERWORLD};
use crate::drops::{self, DropStore};
use crate::explosions;
use crate::durability;
use crate::effects::{self, EffectSet};
use crate::enchanting::{self, ENCHANTING_WINDOW_ID, EnchantingSession};
use crate::enchantment;
use crate::food;
use crate::fire;
use crate::fluid;
use crate::furnace::{
    self, FURNACE_WINDOW_ID, FurnaceState,
    active_content_frame as furnace_content_frame,
    active_data_frames as furnace_data_frames,
};
use crate::grindstone::{self, GRINDSTONE_WINDOW_ID, GrindstoneSession};
use crate::smithing::{self, SMITHING_WINDOW_ID, SmithingSession};
use crate::spawning;
use crate::menus::{MenuAction, MenuActionKind, Menus, menu_window_id};
use crate::nbt_chunk::ChunkData;
use crate::orbs::{self, OrbStore};
use crate::projectiles::{self, Projectile, ProjectileKind, ProjectileStore};
use crate::player::{
    GameMode, Inventory, ItemStack, MAX_HEALTH, PendingDig, PlayerSession,
    block_hardness, drop_item_for_block_state, load_player_data, save_player_data,
    xp_needed_for_level, xp_state_for_total, xp_total_for_level_progress,
};
use crate::random_ticks;
use crate::redstone::{self, RedstoneQueue};
use crate::region;
use crate::registry::{AIR_STATE_ID, Registry};
use crate::rules::{self, ServerRules};
use crate::tools;
use crate::weather::{self, WeatherState};
use crate::external_bridge::{self, ExternalAction, ExternalEvent, ExternalPlayer, ExternalPose};

pub type ReplyFrames = Vec<(&'static str, Vec<u8>)>;
/// 单个区块缓存分片：按 `(规范化维度, cx, cz)` 索引，不同分片可并发读/写。
type ChunkShard = HashMap<(String, i32, i32), Arc<ChunkData>>;
/// Folia 式区域 tick 桶数：每个连接按 UUID 拥有固定桶，同桶区域仅在一个连接上推进。
pub(crate) const TICK_BUCKETS: usize = 16;
/// 玩家实体追踪半径（区块，4×16=64 方块，对齐原版 64 格 tracking range）。
pub const PLAYER_TRACKING_CHUNKS: i32 = 4;

fn uuid_tick_bucket(uuid: &Uuid) -> usize {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for byte in uuid.as_bytes() {
        h ^= u64::from(*byte);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    (h as usize) % TICK_BUCKETS
}

fn region_tick_bucket(dimension: &str, cx: i32, cz: i32) -> usize {
    let coord = region::RegionCoord::of(dimension, cx, cz);
    (region::hash_coord(&coord.dimension, coord.rx, coord.rz) as usize) % TICK_BUCKETS
}

/// 游戏规则的无堆分配值快照：所有字段均为 `Copy`，热路径避免全局 Mutex + `String` 克隆。
/// 字段与 `ServerRules` 一一对应，方法签名与语义保持一致。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RulesSnapshot {
    pub difficulty: &'static str,
    pub pvp: bool,
    pub keep_inventory: bool,
    pub natural_regeneration: bool,
    pub fall_damage: bool,
    pub do_daylight_cycle: bool,
    pub do_mob_spawning: bool,
    pub do_weather_cycle: bool,
    pub random_tick_speed: i32,
}

impl RulesSnapshot {
    #[inline]
    pub fn difficulty_name(&self) -> &'static str {
        self.difficulty
    }

    #[inline]
    pub fn is_peaceful(&self) -> bool {
        self.difficulty == "peaceful"
    }

    #[inline]
    pub fn damage_multiplier(&self) -> f32 {
        match self.difficulty {
            "peaceful" => 0.0,
            "easy" => 0.5,
            "hard" => 1.5,
            _ => 1.0,
        }
    }

    #[inline]
    pub fn get_gamerule(&self, name: &str) -> Option<bool> {
        match name.trim().to_ascii_lowercase().as_str() {
            "keepinventory" => Some(self.keep_inventory),
            "naturalregeneration" => Some(self.natural_regeneration),
            "falldamage" => Some(self.fall_damage),
            "dodaylightcycle" => Some(self.do_daylight_cycle),
            "domobspawning" => Some(self.do_mob_spawning),
            "doweathercycle" => Some(self.do_weather_cycle),
            _ => None,
        }
    }
}

/// 缓存区块总数提示（仅作无锁早退，多世界并存时取和）。
pub(crate) static CACHED_CHUNK_COUNT: AtomicUsize = AtomicUsize::new(0);
/// 可注入区块来源：`(dimension, cx, cz) -> Result<Option<NBT bytes>, String>`。
/// 测试/宿主扩展用它替换默认区块创建（存档/引擎之外的注入点）。
pub type ChunkSourceFn = std::sync::Arc<
    dyn Fn(&str, i32, i32) -> Result<Option<Vec<u8>>, String> + Send + Sync,
>;
/// 测试/工具用的缓存区块计数别名（与 CACHED_CHUNK_COUNT 同一计数，供 force_remove 调整）。
pub(crate) use CACHED_CHUNK_COUNT as CACHED_CHUNK_COUNT_FOR_TESTS;

/// 每 tick 一次的观众倒排索引：按玩家中心 `(dimension, cx, cz)` 向 9×9 区块展开，
/// 把实体位置广播的「逐桶 16 分片全表扫描」变为 O(1) 切片查询。
/// `(start, end)` 指向 `viewers` 平面数组；追加顺序与原 `fold_shards` 一致（分片升序 +
/// 分片内 HashMap 迭代序），因此每个目标的帧内容与顺序完全不变。
struct ViewerIndex {
    by_dimension: HashMap<String, HashMap<(i32, i32), Vec<Uuid>>>,
}

impl ViewerIndex {
    fn build(world: &PlayWorld) -> Self {
        let mut by_dimension: HashMap<String, HashMap<(i32, i32), Vec<Uuid>>> = HashMap::new();
        world.players.fold_shards((), |_, map| {
            for (id, session) in map.iter() {
                let dim_map = by_dimension
                    .entry(session.dimension.clone())
                    .or_default();
                let (pcx, pcz) = session.center;
                for cx in (pcx - PLAYER_TRACKING_CHUNKS)..=(pcx + PLAYER_TRACKING_CHUNKS) {
                    for cz in (pcz - PLAYER_TRACKING_CHUNKS)..=(pcz + PLAYER_TRACKING_CHUNKS) {
                        dim_map.entry((cx, cz)).or_default().push(*id);
                    }
                }
            }
        });
        Self { by_dimension }
    }

    /// 返回同维度、位于实体区块 4 区块追踪盒内的观众，并排除 `actor`。
    fn viewers_for(&self, dimension: &str, bcx: i32, bcz: i32, actor: &Uuid) -> Cow<'_, [Uuid]> {
        let Some(list) = self
            .by_dimension
            .get(dimension)
            .and_then(|map| map.get(&(bcx, bcz)))
        else {
            return Cow::Borrowed(&[]);
        };
        match list.iter().position(|&id| id == *actor) {
            None => Cow::Borrowed(list.as_slice()),
            Some(pos) => {
                let mut out = Vec::with_capacity(list.len() - 1);
                out.extend_from_slice(&list[..pos]);
                out.extend_from_slice(&list[pos + 1..]);
                Cow::Owned(out)
            }
        }
    }
}

/// 每 tick 共享只读状态：观众倒排索引 + 投射物跨桶击杀去重集合。
struct TickState {
    viewers: ViewerIndex,
    killed_mobs: Mutex<HashSet<i32>>,
}

struct TickStateSlot {
    tick: u64,
    state: Arc<TickState>,
}

/// `world_addr -> 最近 tick 的只读共享状态`，由每 tick 首个需要广播的 worker 构建一次；
/// 后续 worker 仅 `Arc::clone`，不引入全局写锁争用；世界 Drop 时清理以防地址复用残留。
static TICK_STATES: std::sync::OnceLock<Mutex<HashMap<usize, TickStateSlot>>> =
    std::sync::OnceLock::new();

fn tick_states() -> &'static Mutex<HashMap<usize, TickStateSlot>> {
    TICK_STATES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn tick_state(world: &PlayWorld, tick: u64) -> Arc<TickState> {
    let addr = world.world_addr();
    {
        let guard = tick_states().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(slot) = guard.get(&addr) && slot.tick == tick {
            return Arc::clone(&slot.state);
        }
    }
    // 索引构建需 16 路 players 分片锁，必须在 TICK_STATES 锁外执行，避免锁序反转。
    let state = Arc::new(TickState {
        viewers: ViewerIndex::build(world),
        killed_mobs: Mutex::new(HashSet::new()),
    });
    let mut guard = tick_states().lock().unwrap_or_else(|e| e.into_inner());
    match guard.get(&addr) {
        Some(slot) if slot.tick == tick => Arc::clone(&slot.state),
        _ => {
            guard.insert(
                addr,
                TickStateSlot {
                    tick,
                    state: Arc::clone(&state),
                },
            );
            state
        }
    }
}

/// 投射物按区域桶独立去重的最近推进 tick：`(world_addr, bucket) -> tick`。
/// 绝大多数 `on_tick_for` 调用只读命中，使用 `RwLock` 读锁共享，避免单写锁争用。
static LAST_PROJECTILE_BUCKET_TICK: std::sync::OnceLock<RwLock<HashMap<(usize, usize), u64>>> =
    std::sync::OnceLock::new();

fn last_projectile_bucket_tick() -> &'static RwLock<HashMap<(usize, usize), u64>> {
    LAST_PROJECTILE_BUCKET_TICK.get_or_init(|| RwLock::new(HashMap::new()))
}

fn claim_projectile_buckets(
    world: &PlayWorld,
    tick: u64,
    buckets: Option<Vec<usize>>,
) -> Vec<usize> {
    let buckets = buckets.unwrap_or_else(|| (0..TICK_BUCKETS).collect());
    let addr = world.world_addr();
    {
        let guard = last_projectile_bucket_tick()
            .read()
            .unwrap_or_else(|e| e.into_inner());
        if buckets.iter().all(|bucket| guard.get(&(addr, *bucket)) == Some(&tick)) {
            return Vec::new();
        }
    }
    let mut claimed = Vec::new();
    {
        let mut guard = last_projectile_bucket_tick()
            .write()
            .unwrap_or_else(|e| e.into_inner());
        for bucket in buckets {
            let entry = guard.entry((addr, bucket)).or_insert(u64::MAX);
            if *entry == tick {
                continue;
            }
            *entry = tick;
            claimed.push(bucket);
        }
    }
    if !claimed.is_empty() {
        world.last_projectile_tick.store(tick, Ordering::Relaxed);
    }
    claimed
}

/// 共享广播帧：字节负载在入队处由 `Vec<u8>` 零拷贝转为 `Bytes`，扇出时仅克隆指针。
pub(super) struct SharedBroadcastFrames {
    frames: Vec<(&'static str, Bytes)>,
    /// 既有测试直接通过 `BroadcastQueue::iter()/front()/back()` 检查入队帧；
    /// 仅在 `cfg(test)` 保留可读视图，release 不产生任何额外拷贝。
    #[cfg(test)]
    materialized: ReplyFrames,
}

/// 共享广播批次：
/// - `Shared`：同一批帧扇出给多个目标时只构造一次 `Bytes`，出队时按目标物化 `Vec<u8>`；
/// - `Owned`：大扇出（入服互见）在入队处按目标分摊物化，出队时 `Arc::try_unwrap` 零拷贝移入发送帧。
#[derive(Clone)]
pub(super) enum BroadcastBatch {
    Shared(Arc<SharedBroadcastFrames>),
    Owned(Arc<ReplyFrames>),
}

impl BroadcastBatch {
    #[inline]
    fn from_frames(frames: ReplyFrames) -> Self {
        #[cfg(test)]
        let materialized = frames
            .iter()
            .map(|(name, payload)| (*name, payload.clone()))
            .collect();
        let frames = frames
            .into_iter()
            .map(|(name, payload)| (name, Bytes::from(payload)))
            .collect();
        Self::Shared(Arc::new(SharedBroadcastFrames {
            frames,
            #[cfg(test)]
            materialized,
        }))
    }

    #[inline]
    fn from_owned_frames(frames: ReplyFrames) -> Self {
        Self::Owned(Arc::new(frames))
    }

    #[inline]
    fn frame_len(&self) -> usize {
        match self {
            Self::Shared(arc) => arc.frames.len(),
            Self::Owned(arc) => arc.len(),
        }
    }

    /// 兼容既有测试直接读取 `BroadcastQueue` 中的 `ReplyFrames` 视图。
    #[cfg(test)]
    #[inline]
    fn as_reply_frames(&self) -> &ReplyFrames {
        match self {
            Self::Shared(arc) => &arc.materialized,
            Self::Owned(arc) => arc.as_ref(),
        }
    }
}

thread_local! {
    pub(super) static DEFERRED_BROADCAST_DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(super) static DEFERRED_BROADCASTS: std::cell::RefCell<
        Vec<(uuid::Uuid, Option<String>, ReplyFrames)>,
    > = const { std::cell::RefCell::new(Vec::new()) };
    pub(super) static DEFERRED_LIGHT_UPDATES: std::cell::RefCell<
        Vec<(String, Vec<((i32, i32), Vec<u8>)>)>,
    > = const { std::cell::RefCell::new(Vec::new()) };
    /// 挂墙实体视距快照：仅当世界存在画/展示框时启用，按 `(world_addr, uuid)` 记录
    /// 玩家最近一次观察到的挂墙实体，用于在区块卸载/重入时补发 remove/add 帧。
    static HANGING_VIEWS: std::cell::RefCell<
        HashMap<
            (usize, uuid::Uuid),
            (String, HashMap<i32, paintings::HangingEntityState>),
        >,
    > = std::cell::RefCell::new(HashMap::new());
}

/// 在 `handle_inbound_for` / `on_tick_for` 入口创建：把期间的广播延迟到出口统一发送，
/// 避免 `set_block_in` 在持有 `players` 分片锁的调用链内重入 `players.fold_shards` 导致自死锁。
pub(super) struct BroadcastFlushGuard<'a> {
    world: &'a PlayWorld,
}

impl<'a> BroadcastFlushGuard<'a> {
    #[inline]
    pub(super) fn new(world: &'a PlayWorld) -> Self {
        world.flush_hanging_views();
        DEFERRED_BROADCAST_DEPTH.with(|d| d.set(d.get() + 1));
        Self { world }
    }
}

impl Drop for BroadcastFlushGuard<'_> {
    fn drop(&mut self) {
        let last = DEFERRED_BROADCAST_DEPTH.with(|d| {
            let next = d.get().saturating_sub(1);
            d.set(next);
            next == 0
        });
        if !last {
            return;
        }
        let batch = DEFERRED_BROADCASTS.with(|q| std::mem::take(&mut *q.borrow_mut()));
        for (actor, dimension, frames) in batch {
            self.world
                .broadcast_except_in_now(&actor, dimension.as_deref(), &frames);
        }
        let light_batch = DEFERRED_LIGHT_UPDATES.with(|q| std::mem::take(&mut *q.borrow_mut()));
        for (dimension, updates) in light_batch {
            self.world
                .broadcast_light_updates_now(&dimension, &updates);
        }
        self.world.flush_hanging_views();
        // 方块行为计划刻由宿主在帧出口按当前 tick 排空；空注册表时仅一次原子读早退。
        if self.world.has_block_behaviors() {
            self.world.flush_block_behavior_ticks();
        }
    }
}

fn next_broadcast_seq() -> u64 {
    static SEQ: AtomicU64 = AtomicU64::new(1);
    SEQ.fetch_add(1, Ordering::Relaxed)
}

/// 小扇出去重使用栈数组，避免每次广播分配 `HashSet`；大扇出回退 `HashSet`。
#[inline]
fn for_each_unique_target(targets: &[Uuid], mut visit: impl FnMut(Uuid)) {
    if targets.len() <= 16 {
        let mut seen = [Uuid::nil(); 16];
        let mut count = 0;
        for &target in targets {
            if !seen[..count].contains(&target) {
                seen[count] = target;
                count += 1;
                visit(target);
            }
        }
    } else {
        let mut seen = std::collections::HashSet::with_capacity(targets.len());
        for &target in targets {
            if seen.insert(target) {
                visit(target);
            }
        }
    }
}

/// 单目标广播队列；兼容 `VecDeque<ReplyFrames>` 的遍历与 `push_back(ReplyFrames)` 写入。
/// 第三项标记是否为分片入队的测试镜像：出队时只消费分片与 compat 原生写入，避免重复投递。
#[derive(Default)]
pub(super) struct BroadcastQueue {
    batches: VecDeque<(u64, BroadcastBatch, bool)>,
    /// 待发帧总数，仅用于出队时精确预分配输出容量。
    frames: usize,
}

impl BroadcastQueue {
    /// 供直接读取广播队列的测试与兼容视图使用（保持旧 `iter().flatten()` 语义）。
    #[cfg(test)]
    #[inline]
    pub(super) fn iter(&self) -> impl Iterator<Item = &ReplyFrames> + '_ {
        self.batches
            .iter()
            .map(|(_, batch, _)| batch.as_reply_frames())
    }

    #[cfg(test)]
    #[inline]
    pub(super) fn front(&self) -> Option<&ReplyFrames> {
        self.batches
            .front()
            .map(|(_, batch, _)| batch.as_reply_frames())
    }

    #[cfg(test)]
    #[inline]
    pub(super) fn back(&self) -> Option<&ReplyFrames> {
        self.batches
            .back()
            .map(|(_, batch, _)| batch.as_reply_frames())
    }

    #[inline]
    fn push_shared(&mut self, seq: u64, batch: &BroadcastBatch, mirrored: bool) {
        self.frames += batch.frame_len();
        self.batches.push_back((seq, batch.clone(), mirrored));
    }

    /// 兼容直接写入 `broadcasts` 锁的调用点（`admin.rs` / `streaming.rs`）。
    #[cfg(test)]
    pub(super) fn push_back(&mut self, frames: ReplyFrames) {
        if frames.is_empty() {
            return;
        }
        let batch = BroadcastBatch::from_frames(frames);
        self.push_shared(next_broadcast_seq(), &batch, false);
    }

    #[cfg(test)]
    #[inline]
    fn push_mirror(&mut self, seq: u64, batch: &BroadcastBatch) {
        self.push_shared(seq, batch, true);
    }
}

impl IntoIterator for BroadcastQueue {
    type Item = (u64, BroadcastBatch, bool);
    type IntoIter = std::collections::vec_deque::IntoIter<(u64, BroadcastBatch, bool)>;

    fn into_iter(self) -> Self::IntoIter {
        self.batches.into_iter()
    }
}

#[inline]
fn push_batch(out: &mut ReplyFrames, batch: BroadcastBatch) {
    match batch {
        BroadcastBatch::Owned(arc) => match Arc::try_unwrap(arc) {
            Ok(frames) => out.extend(frames),
            Err(shared) => out.extend(shared.iter().cloned()),
        },
        BroadcastBatch::Shared(arc) => match Arc::try_unwrap(arc) {
            Ok(shared) => out.extend(
                shared
                    .frames
                    .into_iter()
                    .map(|(name, payload)| (name, payload.to_vec())),
            ),
            Err(shared) => out.extend(
                shared
                    .frames
                    .iter()
                    .map(|(name, payload)| (*name, payload.to_vec())),
            ),
        },
    }
}

/// 16 路分片广播队列：按目标 UUID 固定分片，消除单一全局 Mutex 的入队/出队争用。
struct BroadcastQueues {
    shards: Vec<Mutex<HashMap<Uuid, BroadcastQueue>>>,
    /// 各分片的待发批次数：入队在锁内先增后 push，出队持锁按移除批次减，
    /// 使 `drain_for` 在稳态空队列时可仅凭原子读早退而不抢分片锁。
    shard_counts: Vec<AtomicUsize>,
    /// 兼容直接访问 `broadcasts` 锁的调用方；出队时与分片按全局单调序号归并，
    /// 保证两个来源交错的帧 FIFO 顺序与旧单队列完全一致。
    compat: Mutex<HashMap<Uuid, BroadcastQueue>>,
    /// 生产路径全部走分片队列；仅当 compat 视图被直接写入时置位，
    /// 让 `drain_for` 的稳态快路径跳过 compat 全局锁。
    compat_dirty: AtomicBool,
    /// 全局死亡聊天批次：每次死亡追加 1 条独立 `system_chat` 帧，
    /// 由各玩家在 `on_tick_for` / `poll_ready_for` 时按水位拉取，避免 O(死亡数 × 在线数) 分片入队。
    chat_batch: Mutex<Vec<(&'static str, Vec<u8>)>>,
    chat_len: AtomicU64,
}

/// 每玩家已消费的全局聊天水位，按 `(broadcasts_addr, uuid)` 隔离，16 路分片。
/// 首次访问登记当前水位，不回放入服前的历史聊天（与原版「仅在线玩家可见」一致）。
static CHAT_SEEN: std::sync::OnceLock<[RwLock<HashMap<(usize, Uuid), u64>>; 16]> =
    std::sync::OnceLock::new();

fn chat_shards() -> &'static [RwLock<HashMap<(usize, Uuid), u64>>; 16] {
    CHAT_SEEN.get_or_init(|| std::array::from_fn(|_| RwLock::new(HashMap::new())))
}

#[inline]
fn chat_shard(uuid: &Uuid) -> &'static RwLock<HashMap<(usize, Uuid), u64>> {
    &chat_shards()[uuid.as_u128() as usize % 16]
}

fn remove_chat_seen(uuid: &Uuid, broadcasts_addr: usize) {
    let mut guard = chat_shard(uuid)
        .write()
        .unwrap_or_else(|e| e.into_inner());
    guard.remove(&(broadcasts_addr, *uuid));
}

impl BroadcastQueues {
    fn new() -> Self {
        Self {
            shards: (0..TICK_BUCKETS)
                .map(|_| Mutex::new(HashMap::new()))
                .collect(),
            shard_counts: (0..TICK_BUCKETS)
                .map(|_| AtomicUsize::new(0))
                .collect(),
            compat: Mutex::new(HashMap::new()),
            compat_dirty: AtomicBool::new(false),
            chat_batch: Mutex::new(Vec::new()),
            chat_len: AtomicU64::new(0),
        }
    }

    #[inline]
    fn addr(&self) -> usize {
        self as *const Self as usize
    }

    /// 追加全局聊天帧：保留每条独立帧及其产生顺序，不裁剪、不限频、不合并文本。
    pub(super) fn enqueue_global_chat(&self, frames: &[(&'static str, Vec<u8>)]) {
        if frames.is_empty() {
            return;
        }
        let mut batch = self
            .chat_batch
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        batch.extend(frames.iter().cloned());
        self.chat_len.store(batch.len() as u64, Ordering::Release);
    }

    /// 取出玩家尚未消费的全局聊天帧（按产生顺序）；快路径仅读锁 + 原子水位比较。
    pub(super) fn drain_global_chat_for(&self, uuid: &Uuid) -> ReplyFrames {
        let len = self.chat_len.load(Ordering::Acquire);
        let addr = self.addr();
        let key = (addr, *uuid);
        let shard = chat_shard(uuid);
        {
            let guard = shard.read().unwrap_or_else(|e| e.into_inner());
            if guard.get(&key).is_some_and(|&seen| seen >= len) {
                return Vec::new();
            }
        }
        let mut guard = shard.write().unwrap_or_else(|e| e.into_inner());
        match guard.get(&key).copied() {
            None => {
                guard.insert(key, len);
                Vec::new()
            }
            Some(seen) if seen >= len => Vec::new(),
            Some(seen) => {
                let batch = self
                    .chat_batch
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                let frames = batch[seen as usize..len as usize].to_vec();
                guard.insert(key, len);
                frames
            }
        }
    }

    #[inline]
    fn shard_index(uuid: &Uuid) -> usize {
        uuid_tick_bucket(uuid)
    }

    /// 兼容 `.broadcasts.lock().unwrap()` / `.unwrap_or_else(|e| e.into_inner())`。
    #[cfg(test)]
    #[inline]
    pub(super) fn lock(&self) -> LockResult<MutexGuard<'_, HashMap<Uuid, BroadcastQueue>>> {
        self.compat_dirty.store(true, Ordering::Release);
        self.compat.lock()
    }

    /// 单目标入队：只锁目标 UUID 所属分片。
    pub(super) fn push_broadcast(&self, target: Uuid, frames: ReplyFrames) {
        if frames.is_empty() {
            return;
        }
        self.enqueue_shared(target, next_broadcast_seq(), BroadcastBatch::from_frames(frames));
    }

    /// 批量扇出：只构造 1 份 `Bytes` 共享批次，对 V 个目标仅克隆 V 个 `Arc` 指针。
    pub(super) fn broadcast_to_targets(&self, targets: &[Uuid], frames: ReplyFrames) {
        if frames.is_empty() || targets.is_empty() {
            return;
        }
        let seq = next_broadcast_seq();
        let batch = BroadcastBatch::from_frames(frames);
        for_each_unique_target(targets, |target| {
            self.enqueue_shared(target, seq, batch.clone());
        });
    }

    /// 大扇出增量物化：在入队处（各玩家入服时刻）按目标分摊 `Vec<u8>` 拷贝，
    /// 使集中排空的 tick 0 出队时 `Arc::try_unwrap` 成功、零拷贝移入发送帧。
    /// 帧集合、字节与顺序与共享批次完全一致，仅把拷贝成本从单 tick 分摊到各次入服。
    pub(super) fn broadcast_to_targets_materialized(&self, targets: &[Uuid], frames: &ReplyFrames) {
        if frames.is_empty() || targets.is_empty() {
            return;
        }
        let seq = next_broadcast_seq();
        for_each_unique_target(targets, |target| {
            let batch = BroadcastBatch::from_owned_frames(frames.to_vec());
            self.enqueue_shared(target, seq, batch);
        });
    }

    fn enqueue_shared(&self, target: Uuid, seq: u64, batch: BroadcastBatch) {
        let bucket = Self::shard_index(&target);
        {
            let mut map = self.shards[bucket]
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            // 先发布计数再 push：drain_for 读到 0 时不可能有已入队但未计数的批次。
            self.shard_counts[bucket].fetch_add(1, Ordering::Release);
            map.entry(target)
                .or_default()
                .push_shared(seq, &batch, false);
        }
        // 测试镜像：既有测试直接读取 `world.broadcasts.lock()` 检查入队帧；
        // 镜像带 `mirrored=true` 标记，出队时不会重复消费。
        #[cfg(test)]
        {
            let mut map = self.compat.lock().unwrap_or_else(|e| e.into_inner());
            map.entry(target).or_default().push_mirror(seq, &batch);
        }
    }

    /// 出队指定玩家的全部待发批次，按序号归并 compat 原生写入；独占负载零拷贝移动。
    pub(super) fn drain_for(&self, uuid: &Uuid) -> ReplyFrames {
        let bucket = Self::shard_index(uuid);
        // 稳态快路径：两把锁均无需触碰，零分配返回空帧。
        if self.shard_counts[bucket].load(Ordering::Acquire) == 0
            && !self.compat_dirty.load(Ordering::Acquire)
        {
            return Vec::new();
        }
        let shard_queue = {
            let mut map = self.shards[bucket]
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let queue = map.remove(uuid);
            if let Some(q) = &queue {
                self.shard_counts[bucket].fetch_sub(q.batches.len(), Ordering::Release);
            }
            queue
        };
        let explicit_compat = if self.compat_dirty.load(Ordering::Acquire) {
            let mut map = self
                .compat
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let queue = map.remove(uuid);
            if map.is_empty() {
                self.compat_dirty.store(false, Ordering::Release);
            }
            queue.map(|queue| {
                queue
                    .batches
                    .into_iter()
                    .filter(|(_, _, mirrored)| !*mirrored)
                    .map(|(seq, batch, _)| (seq, batch))
                    .collect::<Vec<_>>()
            })
        } else {
            None
        };
        let capacity = shard_queue.as_ref().map_or(0, |q| q.frames)
            + explicit_compat
                .as_ref()
                .map_or(0, |c| c.iter().map(|(_, batch)| batch.frame_len()).sum::<usize>());
        let mut out = ReplyFrames::with_capacity(capacity);
        match (shard_queue, explicit_compat) {
            (Some(shard), Some(compat)) if !compat.is_empty() => {
                let mut a = shard
                    .batches
                    .into_iter()
                    .map(|(seq, batch, _)| (seq, batch))
                    .peekable();
                let mut b = compat.into_iter().peekable();
                while a.peek().is_some() || b.peek().is_some() {
                    let take_a = match (a.peek(), b.peek()) {
                        (Some(x), Some(y)) => x.0 <= y.0,
                        (Some(_), None) => true,
                        _ => false,
                    };
                    let next = if take_a { a.next() } else { b.next() };
                    if let Some((_, batch)) = next {
                        push_batch(&mut out, batch);
                    }
                }
            }
            (Some(shard), _) => {
                for (_, batch, _) in shard {
                    push_batch(&mut out, batch);
                }
            }
            (None, Some(compat)) => {
                for (_, batch) in compat {
                    push_batch(&mut out, batch);
                }
            }
            (None, None) => {}
        }
        out
    }

    /// 玩家退出：清理两个来源的残留队列。
    pub(super) fn remove(&self, uuid: &Uuid) {
        let bucket = Self::shard_index(uuid);
        {
            let mut map = self.shards[bucket]
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if let Some(queue) = map.remove(uuid) {
                self.shard_counts[bucket].fetch_sub(queue.batches.len(), Ordering::Release);
            }
        }
        if self.compat_dirty.load(Ordering::Acquire) {
            self.compat
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(uuid);
        }
    }
}

/// 稳定槽位分配：为在线玩家分配 `0..TICK_BUCKETS` 槽位，
/// 使任意在线规模下全部区域桶都被覆盖且尽量互不重叠。
/// Folia 式玩家会话分片表：按 UUID 映射到与区域 tick 桶一致的 16 路 striped 锁，
/// 使不同连接线程的会话读写互不阻塞；跨玩家遍历按固定分片序加锁，避免死锁环。
pub(super) struct PlayerTable {
    shards: Vec<Mutex<HashMap<Uuid, PlayerSession>>>,
}

impl PlayerTable {
    pub(super) fn new() -> Self {
        Self {
            shards: (0..TICK_BUCKETS)
                .map(|_| Mutex::new(HashMap::new()))
                .collect(),
        }
    }

    #[inline]
    pub(super) fn shard(&self, uuid: &Uuid) -> &Mutex<HashMap<Uuid, PlayerSession>> {
        &self.shards[uuid_tick_bucket(uuid)]
    }

    #[inline]
    pub(super) fn lock_shard(&self, uuid: &Uuid) -> MutexGuard<'_, HashMap<Uuid, PlayerSession>> {
        self.shard(uuid).lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 按固定分片序归约全部在线玩家（只读），用于跨玩家查找/聚合。
    pub(super) fn fold_shards<R>(
        &self,
        init: R,
        mut f: impl FnMut(R, &HashMap<Uuid, PlayerSession>) -> R,
    ) -> R {
        let mut acc = init;
        for shard in &self.shards {
            acc = f(acc, &shard.lock().unwrap_or_else(|e| e.into_inner()));
        }
        acc
    }

    /// 按升序同时持有全部分片（仅在需要跨玩家一致视图时使用）。
    pub(super) fn lock_all(&self) -> Vec<MutexGuard<'_, HashMap<Uuid, PlayerSession>>> {
        self.shards
            .iter()
            .map(|shard| shard.lock().unwrap_or_else(|e| e.into_inner()))
            .collect()
    }
}

fn claim_player_slot(slots: &mut HashMap<Uuid, usize>, uuid: &Uuid) -> usize {
    if let Some(&slot) = slots.get(uuid) {
        return slot;
    }
    let Some(slot) = (0..TICK_BUCKETS)
        .find(|candidate| !slots.values().any(|used| used == candidate))
    else {
        // 已满 16 槽：玩家直接映射到对应区域桶，复用已有槽位的去重守卫。
        return uuid_tick_bucket(uuid);
    };
    slots.insert(*uuid, slot);
    slot
}

fn owned_tick_buckets(slots: &HashMap<Uuid, usize>, uuid: &Uuid) -> Vec<usize> {
    let Some(&slot) = slots.get(uuid) else {
        return vec![uuid_tick_bucket(uuid)];
    };
    let stride = slots.len().clamp(1, TICK_BUCKETS);
    (slot..TICK_BUCKETS).step_by(stride).collect()
}

/// 宿主玩法事件回调上下文（字段对齐 `qexed_plugin_api::payload` 的查询/动作类型）。
/// 后续接入 `ExternalEvent::CraftingRecipe/CraftItem/FurnaceTick` 时只需把这里转成对应 payload。
#[derive(Debug, Clone)]
pub struct CraftingRecipeContext {
    pub player: Uuid,
    pub width: usize,
    pub height: usize,
    pub ingredients: Vec<ItemStack>,
    pub vanilla_result: Option<ItemStack>,
}

#[derive(Debug, Clone)]
pub struct CraftItemContext {
    pub player: Uuid,
    pub recipe_id: String,
    pub result: ItemStack,
    pub ingredients: Vec<ItemStack>,
}

#[derive(Debug, Clone)]
pub struct FurnaceTickContext {
    pub player: Option<Uuid>,
    pub dimension: String,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub input: Option<ItemStack>,
    pub fuel: Option<ItemStack>,
    pub output: Option<ItemStack>,
    pub burn_time: i32,
    pub cook_time: i32,
    pub cook_time_total: i32,
}

/// 玩法钩子：未安装时为空，默认原版行为零变化。
#[derive(Clone, Default)]
pub struct GameplayHooks {
    /// `CraftingRecipeQuery` 对应：返回 `Some(stack)` 替换/禁用结果，`None` 使用原版配方表。
    pub crafting_recipe:
        Option<Arc<dyn Fn(CraftingRecipeContext) -> Option<ItemStack> + Send + Sync>>,
    /// `CraftItemQuery` 对应：返回 `false` 取消本次合成。
    pub craft_item: Option<Arc<dyn Fn(CraftItemContext) -> bool + Send + Sync>>,
    /// `FurnaceRecipeQuery` 对应：返回 `Some((产物, cook_time))` 替换原版熔炼配方。
    pub furnace_recipe:
        Option<Arc<dyn Fn(ItemStack) -> Option<(ItemStack, i32)> + Send + Sync>>,
    /// `FurnaceTickPayload` 对应：熔炉每 tick 状态通知。
    pub furnace_tick: Option<Arc<dyn Fn(FurnaceTickContext) + Send + Sync>>,
}

/// 内存中保留的区块缓存上限，避免走遍大地图时无限增长。
const MAX_DIRTY_CHUNKS: usize = 512;

struct WorkQueue {
    /// 待处理区块票据队列：每个 `(dimension, coord)` 至多一条。
    queue: VecDeque<(String, (i32, i32))>,
    /// 已排队的区块票据：等待该区块载荷的玩家集合。
    queued: HashMap<(String, (i32, i32)), HashSet<Uuid>>,
    /// 在途票据（worker 已取出、正在生成/编码）：新等待者直接并入，
    /// 同一区块只生成并编码一次，完成后向所有等待者扇出。
    inflight: HashMap<(String, (i32, i32)), HashSet<Uuid>>,
}

/// 区块单飞加载令牌：离开作用域时从 `loading` 集合移除并唤醒等待线程。
struct LoadingGuard<'a> {
    world: &'a PlayWorld,
    key: (String, (i32, i32)),
}

impl Drop for LoadingGuard<'_> {
    fn drop(&mut self) {
        let mut loading = self
            .world
            .loading
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        loading.remove(&self.key);
        drop(loading);
        self.world.loading_cond.notify_all();
    }
}

impl WorkQueue {
    fn new() -> Self {
        Self {
            queue: VecDeque::new(),
            queued: HashMap::new(),
            inflight: HashMap::new(),
        }
    }
}

/// 区块工作队列与条件变量：独立 `Arc` 使后台 worker 在等待时无需持有 `PlayWorld` 强引用。
struct WorkQueueShared {
    inner: Mutex<WorkQueue>,
    cond: Condvar,
}

struct SpawnSnapshot {
    dimension: String,
    cx: i32,
    cz: i32,
    position: (f64, f64, f64),
    yaw: f32,
    pitch: f32,
    selected: u8,
    mode: GameMode,
    health: (f32, i32, f32),
    xp: (f32, i32, i32),
    inventory: Vec<ItemStack>,
}

/// 受管实体（NPC/小游戏棋子）的宿主记录；`key` 与桥接侧一致，稳定映射到实体 ID。
#[derive(Debug, Clone)]
struct EntityRecord {
    entity_id: i32,
    uuid: [u8; 16],
    key: String,
    dimension: String,
    entity_type: String,
    x: f64,
    y: f64,
    z: f64,
    yaw: f32,
    pitch: f32,
    display_name: String,
    main_hand_event: String,
    off_hand_event: String,
    attack_event: String,
    /// 受管实体当前生命值；`EntityUpsert` 创建时默认 20.0，由攻击结果动作扣减。
    health: f32,
    /// 最大生命/攻击/护甲属性（对齐规格 §6.2 `EntityAttributes`）。
    max_health: f32,
    attack_damage: f32,
    armor: f32,
    /// 命名空间 KV（PDC 等价）：`"namespace:key" -> KvValue JSON`。
    meta: BTreeMap<String, serde_json::Value>,
}

/// 方块编辑/容器传输可交互的通用容器类型（含漏斗自身）。
fn is_item_container(entity: &BlockEntity) -> bool {
    containers::is_container_block_entity(entity)
        || entity.entity_type == block_entities::TYPE_HOPPER
}

/// 熔炉/高炉/烟熏炉（槽位 `[输入, 燃料, 产物]`，不计入通用容器输出）。
fn is_furnace_entity(entity: &BlockEntity) -> bool {
    matches!(
        entity.entity_type,
        block_entities::TYPE_FURNACE
            | block_entities::TYPE_BLAST_FURNACE
            | block_entities::TYPE_SMOKER
    )
}

/// 酿造台（槽位 `[瓶0, 瓶1, 瓶2, 原料, 燃料]`）。
fn is_brewing_stand_entity(entity: &BlockEntity) -> bool {
    entity.entity_type == block_entities::TYPE_BREWING_STAND
}

/// 在槽位列表中查找可放入 `item` 的目标槽（空槽或同类未满堆叠）。
fn stackable_slot(slots: &[ItemStack], item: u32) -> Option<usize> {
    slots.iter().position(|slot| {
        slot.is_empty() || (slot.item == item && slot.count < crate::player::MAX_STACK)
    })
}

/// 从槽位取走 1 个物品（保留组件数据）。
fn take_one(slot: &mut ItemStack) -> ItemStack {
    let moving = slot.with_count(1);
    slot.count -= 1;
    if slot.count <= 0 {
        *slot = ItemStack::empty();
    }
    moving
}

/// 向空槽放入物品或使同类堆叠 +1。
fn put_one(slot: &mut ItemStack, moving: ItemStack) {
    if slot.is_empty() {
        *slot = moving;
    } else {
        slot.count += 1;
    }
}

/// 将整组物品合并到给定槽位列表（先同类合并再空槽），返回未放下的剩余物品。
fn quick_move_into(slots: &mut [ItemStack], stack: ItemStack) -> ItemStack {
    if stack.is_empty() {
        return ItemStack::empty();
    }
    let mut remaining = stack;
    for slot in slots.iter_mut() {
        if remaining.is_empty() {
            break;
        }
        if slot.item == remaining.item
            && slot.count > 0
            && slot.count < crate::player::MAX_STACK
            && slot.name == remaining.name
            && slot.lore == remaining.lore
            && slot.enchantments == remaining.enchantments
            && slot.custom_model_data == remaining.custom_model_data
            && slot.damage == remaining.damage
            && slot.potion == remaining.potion
        {
            let add = (crate::player::MAX_STACK - slot.count).min(remaining.count);
            slot.count += add;
            remaining.count -= add;
        }
    }
    for slot in slots.iter_mut() {
        if remaining.is_empty() {
            break;
        }
        if slot.is_empty() {
            let add = crate::player::MAX_STACK.min(remaining.count);
            *slot = remaining.with_count(add);
            remaining.count -= add;
        }
    }
    remaining.normalized()
}

/// 把实体键稳定映射到 `0x4000_0000..=0x7fff_ffff`，避免与玩家实体 ID 冲突。
fn entity_id_for_key(key: &str) -> i32 {
    let bytes = stable_uuid_bytes(key);
    let low = u32::from_be_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
    0x4000_0000_i32 | ((low & 0x3fff_ffff) as i32)
}

/// 一批同维度方块编辑在落盘前的暂存项。
struct BlockEdit {
    dimension: String,
    x: i32,
    y: i32,
    z: i32,
    state: u32,
}

/// 插件注册的运行时编辑区域（小游戏场馆保护，键 `(normalized_dimension, id)`）。
#[derive(Debug, Clone)]
struct EditRegion {
    id: String,
    dimension: String,
    min_x: i32,
    max_x: i32,
    min_y: i32,
    max_y: i32,
    min_z: i32,
    max_z: i32,
    allow_player_break: bool,
    allow_player_place: bool,
    allow_plugin_write: bool,
    /// 仅运行时生效（不落盘），由 v4 协议提供；宿主区域本身为运行时状态。
    #[allow(dead_code)]
    runtime_only: bool,
}

/// 由 `CoreSdk` 当前区块引擎驱动的轻量 Play 世界。
pub struct PlayWorld {
    core: CoreSdk,
    registry: &'static Registry,
    view_radius: i32,
    save_dir: Option<PathBuf>,
    /// 测试世界编辑器模式（`QEXED_TEST_WORLD_EDITOR=1`）：新玩家默认获得可用调试棒。
    test_world_editor: std::sync::atomic::AtomicBool,
    players: PlayerTable,
    /// 在线会话原子计数：避免热路径为判断 >32 在线而遍历 16 把玩家分片锁。
    online_players: AtomicUsize,
    /// Folia 式区域分片区块缓存：按 `(dimension, cx, cz)` 哈希分到独立锁分片。
    chunks: Vec<Mutex<ChunkShard>>,
    /// 含至少一个方块实体的区块坐标索引（避免无方块实体时全量扫描 64 个分片）。
    active_block_entity_chunks: Mutex<HashSet<(String, i32, i32)>>,
    /// 高速实体瞬态稀疏碰撞切片（不占完整区块缓存、不下发客户端帧）。
    sparse_chunks: sparse_cache::SparseChunkCache,
    /// 正在加载/生成的区块键（单飞）：避免后台 worker 与主线程同时生成同一区块。
    /// 可注入区块来源（测试/扩展 API）：替换默认区块创建（`CoreSdk::generate_chunk_in`）。
    /// 返回 `Ok(None)` 表示该来源不处理，回退默认链（存档 → 注入 → 引擎）。
    chunk_source: Mutex<Option<ChunkSourceFn>>,
    loading: Mutex<HashSet<(String, (i32, i32))>>,
    loading_cond: Condvar,
    work: Arc<WorkQueueShared>,
    /// 后台就绪区块：按玩家 UUID 分桶，`poll_ready_for` 只取自己的队列（避免 O(玩家²) 全表扫描）。
    ready: Mutex<HashMap<Uuid, Vec<(String, (i32, i32), Vec<u8>)>>>,
    broadcasts: BroadcastQueues,
    world_time: AtomicI64,
    seed: i64,
    /// 配置驱动的箱子菜单（默认关闭，未配置时零行为变化）。
    menus: Menus,
    active_menu: Mutex<HashMap<Uuid, String>>,
    hidden_players: Mutex<HashSet<Uuid>>,
    entities: Mutex<HashMap<String, EntityRecord>>,
    /// 在线玩家稳定实体 ID（与受管实体 0x4000_0000+ 段隔离）。
    player_entity_ids: Mutex<HashMap<Uuid, i32>>,
    /// Folia 式区域 tick 槽位：每玩家独占一个槽位，保证全部区域桶被覆盖。
    player_tick_slots: Mutex<HashMap<Uuid, usize>>,
    /// 主世界自然生成生物（按区域桶分摊生成与上限）。
    natural_mobs: spawning::NaturalMobStore,
    /// 玩家丢弃/击杀产生的物理掉落物实体（`minecraft:item`）。
    dropped_items: DropStore,
    /// 掉落物最近推进的世界 tick。
    last_drop_tick: AtomicU64,
    /// 投射物实体（弓箭/雪球/鸡蛋/末影珍珠）。
    projectiles: ProjectileStore,
    /// 投射物最近推进的世界 tick。
    last_projectile_tick: AtomicU64,
    /// 经验球实体（`minecraft:experience_orb`）。
    xp_orbs: OrbStore,
    /// 经验球最近推进的世界 tick。
    last_orb_tick: AtomicU64,
    /// 挂墙装饰实体（画 / 物品展示框 / 发光展示框）内存实体表。
    /// 实体 ID 从 `0x2000_0000` 段分配，与玩家/NPC/掉落物/投射物/经验球隔离。
    hangings: paintings::MemoryHangingEntityStore,
    /// 已点燃 TNT 引信：`(dimension, x, y, z) -> 剩余 tick`。
    tnt_fuses: Mutex<HashMap<(String, i32, i32, i32), u64>>,
    /// TNT 引信最近推进的世界 tick。
    last_tnt_tick: AtomicU64,
    /// 区块缓存淘汰最近执行的世界 tick（避免每次玩家移动扫描全部分片）。
    last_prune_tick: AtomicU64,
    next_player_entity_id: AtomicI32,
    /// 插件运行时编辑区域保护：`(normalized_dimension, id) -> EditRegion`。
    edit_regions: Mutex<HashMap<(String, String), EditRegion>>,
    last_step: Mutex<HashMap<Uuid, Option<(String, i32, i32, i32)>>>,
    on_ground: Mutex<HashMap<Uuid, bool>>,
    /// 玩家合成网格：`uuid -> (2×2 背包网格, 3×3 工作台网格)`。
    crafting_grids: Mutex<HashMap<Uuid, (CraftingGrid, CraftingGrid)>>,
    /// 当前打开的熔炉方块实体坐标：`uuid -> (dimension, x, y, z)`。
    active_furnace: Mutex<HashMap<Uuid, (String, i32, i32, i32)>>,
    /// 当前打开的铁砧会话（含左右输入与重命名文本）。
    anvils: Mutex<HashMap<Uuid, AnvilSession>>,
    /// 当前打开的附魔台会话（物品/青金石与三档选项）。
    enchanting_sessions: Mutex<HashMap<Uuid, EnchantingSession>>,
    /// 当前打开的砂轮会话（左右输入）。
    grindstones: Mutex<HashMap<Uuid, GrindstoneSession>>,
    /// 当前打开的锻造台会话（模板/基础/附加）。
    smithing_sessions: Mutex<HashMap<Uuid, SmithingSession>>,
    /// 当前打开的酿造台坐标：`uuid -> (dimension, x, y, z)`。
    active_brewing: Mutex<HashMap<Uuid, (String, i32, i32, i32)>>,
    /// 当前打开末影箱的玩家。
    active_ender_chest: Mutex<HashSet<Uuid>>,
    /// 当前打开的信标坐标：`uuid -> (dimension, x, y, z)`。
    active_beacon: Mutex<HashMap<Uuid, (String, i32, i32, i32)>>,
    /// 当前打开的方块容器（箱子/木桶/潜影盒）坐标：`uuid -> (dimension, x, y, z)`。
    active_container: Mutex<HashMap<Uuid, (String, i32, i32, i32)>>,
    /// 熔炉最近推进的世界 tick（按区域 tick 桶独立去重）。
    last_furnace_tick: Vec<AtomicU64>,
    /// 漏斗最近推进的世界 tick（按区域 tick 桶独立去重）。
    last_hopper_tick: Vec<AtomicU64>,
    /// 酿造台最近推进的世界 tick（按区域 tick 桶独立去重）。
    last_brewing_tick: Vec<AtomicU64>,
    /// 实体行为最近推进的世界 tick（避免多玩家同 tick 重复推进）。
    last_entity_tick: AtomicU64,
    /// 寻路 AI 接线开关：默认关闭，未启用时自然生物 AI 完全走既有 `spawning::ai_step`。
    pathfinding_ai_enabled: AtomicBool,
    /// 账号级管理数据（OP / 白名单 / 封禁）。
    admin: Mutex<ServerAdmin>,
    /// 管理/规则持久化目录（`QEXED_ROOT` 或存档目录；`None` 为纯内存）。
    admin_dir: Option<PathBuf>,
    /// 游戏规则（难度/PvP/自然回血/摔落伤害/昼夜循环/死亡保留物品）。
    rules: Mutex<ServerRules>,
    /// 世界边界（`/worldborder` 与边界外伤害）。
    border: Mutex<WorldBorder>,
    /// 世界边界最近推进的世界 tick。
    last_border_tick: AtomicU64,
    /// 当前天气与剩余时间（`/weather` 与自然周期）。
    weather: Mutex<WeatherState>,
    /// 天气最近推进的世界 tick。
    last_weather_tick: AtomicU64,
    /// 当前活跃火焰位置（按维度），供火焰推进/蔓延/熄灭扫描。
    fires: Mutex<HashSet<(String, i32, i32, i32)>>,
    /// 火焰最近推进的世界 tick（按区域 tick 桶独立去重）。
    last_fire_tick: Vec<AtomicU64>,
    /// Folia 式区域所有权锁（同一区域串行写，不同区域可并发）。
    region_locks: region::RegionLocks,
    /// 区域任务调度器（按区域并行编码/持久化预处理）。
    region_scheduler: region::RegionScheduler,
    /// 当前世界 tick（供按钮自动复位等延时计划使用）。
    world_tick: AtomicU64,
    /// 红石待传播方块队列（按坐标去重）。
    redstone_queue: Mutex<RedstoneQueue>,
    /// 每 tick 红石更新预算（默认 256；严格测试世界可下调以满足 3ms/tick）。
    redstone_budget: AtomicUsize,
    /// 按钮自动复位计划：`(到期 tick, dimension, x, y, z)`。
    button_releases: Mutex<Vec<(u64, String, i32, i32, i32)>>,
    /// 中继器延时输出计划：`(到期 tick, dimension, x, y, z, powered)`。
    repeater_schedule: Mutex<Vec<(u64, String, i32, i32, i32, bool)>>,
    /// 随机刻最近推进的世界 tick（避免多玩家同 tick 重复推进）。
    last_random_tick: Vec<AtomicU64>,
    /// 流体待检查位置（按维度去重）。
    fluid_queue: Mutex<HashSet<(String, i32, i32, i32)>>,
    /// 流体最近推进的世界 tick（避免多玩家同 tick 重复推进）。
    last_fluid_tick: AtomicU64,
    /// 等待异步批持久化的区块键：`(dimension, (cx, cz))`。
    /// 玩家活跃状态效果（按 UUID 分片，与 `PlayerTable` 同键）。
    player_effects: Vec<Mutex<HashMap<Uuid, EffectSet>>>,
    /// 宿主玩法事件钩子（预留给 `ExternalEvent` 桥接）。
    gameplay_hooks: Mutex<GameplayHooks>,
    /// 方块行为插件注册表：空注册表时所有分发入口与计划刻排空零开销直通。
    block_behavior_registry: RwLock<BlockBehaviorRegistry>,
    /// 与注册表同步的非空快路径标志，避免热路径抢读锁。
    block_behavior_active: AtomicBool,
    /// 行为插件同步计划刻队列（`sequence` 由宿主入队时单调赋予）。
    block_behavior_ticks: Mutex<Vec<ScheduledTick>>,
    block_behavior_seq: AtomicU64,
    /// 行为插件声明式输出/命令请求，由核心输出通道与命令树消费。
    block_behavior_outputs: Mutex<Vec<OutputEvent>>,
    block_behavior_commands: Mutex<Vec<(BlockAddress, String, CommandSource)>>,
    /// 行为输出动作日志（宿主回放/测试观测用，仅记录 SetState 动作）。
    block_behavior_actions: Mutex<Vec<BehaviorAction>>,
}

/// 管理目录：`QEXED_ROOT` 优先（Paper 兼容，op/whitelist/ban JSON 位于服务端根目录），
/// 否则回退到存档目录（便于独立实例/测试）。
fn admin_dir_from_env(save_dir: Option<&Path>) -> Option<PathBuf> {
    if let Ok(root) = std::env::var("QEXED_ROOT") {
        let root = root.trim();
        if !root.is_empty() {
            return Some(PathBuf::from(root));
        }
    }
    save_dir.map(Path::to_path_buf)
}

/// 初始白名单开关：`QEXED_WHITELIST` 优先，其次服务端根目录 `server.properties`
/// 的 `white-list` / `enforce-whitelist`。
fn initial_whitelist_enabled(admin_dir: Option<&Path>) -> bool {
    if let Ok(raw) = std::env::var("QEXED_WHITELIST") {
        match raw.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "on" | "yes" => return true,
            "0" | "false" | "off" | "no" => return false,
            _ => {}
        }
    }
    let Some(dir) = admin_dir else {
        return false;
    };
    let Ok(Some(props)) =
        qexed_properties::Properties::load_if_exists(&dir.join("server.properties"))
    else {
        return false;
    };
    let is_true =
        |key: &str| props.get(key).is_some_and(|value| value.trim().eq_ignore_ascii_case("true"));
    is_true("white-list") || is_true("enforce-whitelist")
}

/// 初始难度：`QEXED_DIFFICULTY` 优先，其次服务端根目录 `server.properties` 的 `difficulty`。
fn initial_difficulty(admin_dir: Option<&Path>) -> Option<String> {
    if let Ok(raw) = std::env::var("QEXED_DIFFICULTY")
        && rules::normalize_difficulty(&raw).is_ok()
    {
        return Some(raw);
    }
    let dir = admin_dir?;
    let Ok(Some(props)) =
        qexed_properties::Properties::load_if_exists(&dir.join("server.properties"))
    else {
        return None;
    };
    props
        .get("difficulty")
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn env_save_dir() -> Option<PathBuf> {
    for key in ["QEXED_PLAY_SAVE_DIR", "QEXED_SAVE_DIR"] {
        if let Ok(raw) = std::env::var(key) {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                return Some(PathBuf::from(trimmed));
            }
        }
    }
    if let Ok(root) = std::env::var("QEXED_ROOT") {
        let trimmed = root.trim();
        if !trimmed.is_empty() {
            let root = PathBuf::from(trimmed);
            // Paper `server.properties` 的 `level-name`（默认 `world`）。
            let level = level_name_from_properties(&root).unwrap_or_else(|| "world".to_string());
            return Some(root.join(level));
        }
    }
    None
}

/// 读取 `<root>/server.properties` 的 `level-name`；非法路径名或文件缺失返回 `None`。
fn level_name_from_properties(root: &Path) -> Option<String> {
    let props = qexed_properties::Properties::load_if_exists(&root.join("server.properties"))
        .ok()??;
    let raw = props.get_non_empty("level-name")?.trim();
    if raw.is_empty()
        || raw == "."
        || raw == ".."
        || raw.contains("..")
        || raw.contains(['/', '\\'])
    {
        return None;
    }
    Some(raw.to_string())
}

impl Drop for PlayWorld {
    fn drop(&mut self) {
        let addr = self as *const Self as usize;
        if let Ok(mut states) = tick_states().lock() {
            states.remove(&addr);
        }
        if let Ok(mut ticks) = last_projectile_bucket_tick().write() {
            ticks.retain(|&(world_addr, _), _| world_addr != addr);
        }
        let chat_addr = self.broadcasts.addr();
        for shard in chat_shards() {
            if let Ok(mut guard) = shard.write() {
                guard.retain(|&(world_addr, _), _| world_addr != chat_addr);
            }
        }
        HANGING_VIEWS.with(|slot| {
            slot.borrow_mut()
                .retain(|&(view_addr, _), _| view_addr != addr);
        });
        // 最后一个 Arc 释放时确保标脏区块全部落盘（兼容原同步持久化语义）。
        self.flush_dirty_chunks();
    }
}

impl PlayWorld {
    /// 无堆分配规则快照：仅拷贝原始字段，避免热路径的全局 Mutex + `String` 克隆。
    #[inline]
    pub fn rules_snapshot_fast(&self) -> RulesSnapshot {
        let rules = self
            .rules
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        RulesSnapshot {
            difficulty: rules.difficulty_name(),
            pvp: rules.pvp,
            keep_inventory: rules.keep_inventory,
            natural_regeneration: rules.natural_regeneration,
            fall_damage: rules.fall_damage,
            do_daylight_cycle: rules.do_daylight_cycle,
            do_mob_spawning: rules.do_mob_spawning,
            do_weather_cycle: rules.do_weather_cycle,
            random_tick_speed: rules.random_tick_speed,
        }
    }
}


mod core;
mod block_behavior_bridge;
pub use block_behavior_bridge::{actor_handle_for, item_slot_handle_for};
pub mod snapshot_support;
mod tick_living;
mod pathfinding_bridge;
mod admin;
mod chunks;
mod blocks;
pub(crate) mod status_effects;
mod tick_environment;
mod crafting_flow;
mod menus_open;
mod streaming;
mod session;
mod sparse_cache;
mod breaking;
mod movement;
mod interact;
pub mod pick;
pub mod spawn_egg;
mod menu_clicks_a;
mod menu_clicks_b;
mod combat;
mod external_actions;
mod external_meta;
mod external_commands;
#[path = "paintings.rs"]
pub mod paintings;

#[cfg(test)]
mod tests_common;
#[cfg(test)]
mod tests_host_a;
#[cfg(test)]
mod tests_host_b;
#[cfg(test)]
mod tests_host_c;
#[cfg(test)]
mod tests_host_d;
#[cfg(test)]
mod tests_save_dir;

#[cfg(test)]
mod tests_redstone_wiki;
/// 破坏方块的锁内结果：事件收集与掉落查询留待释放 `players` 锁后派发/结算。
struct BreakOutcome {
    block_break_event: Option<ExternalEvent>,
    drops_event: Option<ExternalEvent>,
    default_drop_item: Option<u32>,
}

/// 把插件返回的单件掉落解析为宿主物品 ID；未知项返回 `None` 由调用方告警并忽略。
fn resolve_external_drop_item(registry: &Registry, name: &str, item_id: i32) -> Option<u32> {
    if item_id > 0 {
        let id = item_id as u32;
        if registry.item(id).is_some() {
            return Some(id);
        }
    }
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return None;
    }
    let full = if trimmed.contains(':') {
        trimmed.to_string()
    } else {
        format!("minecraft:{trimmed}")
    };
    registry.item_id(&full)
}

/// 合成网格单格与光标交互（左键整堆放置/交换，右键单件放置/取 1）。
fn apply_grid_cursor_click(
    grid: &mut CraftingGrid,
    index: usize,
    cursor: &mut ItemStack,
    right: bool,
) {
    let cell = grid.slot(index);
    if right {
        if cursor.is_empty() && !cell.is_empty() {
            *cursor = cell.with_count(1);
            grid.set_slot(index, if cell.count > 1 { cell.with_count(cell.count - 1) } else { ItemStack::empty() });
        } else if !cursor.is_empty()
            && (cell.is_empty() || (cell.item == cursor.item && cell.count < crate::player::MAX_STACK))
        {
            let next = if cell.is_empty() {
                cursor.with_count(1)
            } else {
                cell.with_count(cell.count + 1)
            };
            cursor.count -= 1;
            if cursor.count <= 0 {
                *cursor = ItemStack::empty();
            }
            grid.set_slot(index, next);
        }
        return;
    }
    if cursor.is_empty() && !cell.is_empty() {
        *cursor = cell;
        grid.set_slot(index, ItemStack::empty());
    } else if !cursor.is_empty() && cell.is_empty() {
        grid.set_slot(index, cursor.clone());
        *cursor = ItemStack::empty();
    } else if !cursor.is_empty() && cell.item == cursor.item && cell.count < crate::player::MAX_STACK {
        let add = (crate::player::MAX_STACK - cell.count).min(cursor.count);
        grid.set_slot(index, cell.with_count(cell.count + add));
        cursor.count -= add;
        if cursor.count <= 0 {
            *cursor = ItemStack::empty();
        }
    } else if !cursor.is_empty() && !cell.is_empty() {
        grid.set_slot(index, cursor.clone());
        *cursor = cell;
    }
}

/// 熔炉输入/燃料槽与光标交互。
fn apply_furnace_slot_click(slot: &mut ItemStack, cursor: &mut ItemStack, right: bool) {
    if right {
        if cursor.is_empty() && !slot.is_empty() {
            *cursor = slot.with_count(1);
            slot.count -= 1;
            if slot.count <= 0 {
                *slot = ItemStack::empty();
            }
        } else if !cursor.is_empty()
            && (slot.is_empty() || (slot.item == cursor.item && slot.count < crate::player::MAX_STACK))
        {
            if slot.is_empty() {
                *slot = cursor.with_count(1);
            } else {
                slot.count += 1;
            }
            cursor.count -= 1;
            if cursor.count <= 0 {
                *cursor = ItemStack::empty();
            }
        }
        return;
    }
    if cursor.is_empty() && !slot.is_empty() {
        *cursor = slot.clone();
        *slot = ItemStack::empty();
    } else if !cursor.is_empty() && slot.is_empty() {
        *slot = cursor.clone();
        *cursor = ItemStack::empty();
    } else if !cursor.is_empty() && slot.item == cursor.item && slot.count < crate::player::MAX_STACK {
        let add = (crate::player::MAX_STACK - slot.count).min(cursor.count);
        slot.count += add;
        cursor.count -= add;
        if cursor.count <= 0 {
            *cursor = ItemStack::empty();
        }
    } else if !cursor.is_empty() && !slot.is_empty() {
        std::mem::swap(slot, cursor);
    }
}

/// 26.4.1 `Direction` 枚举顺序：`DOWN, UP, NORTH, SOUTH, WEST, EAST`。
fn direction_offset(direction: u8) -> Option<(i32, i32, i32)> {
    match direction {
        0 => Some((0, -1, 0)),
        1 => Some((0, 1, 0)),
        2 => Some((0, 0, -1)),
        3 => Some((0, 0, 1)),
        4 => Some((-1, 0, 0)),
        5 => Some((1, 0, 0)),
        _ => None,
    }
}

#[cfg(test)]
mod broadcast_queue_tests {
    use super::*;

    fn frame(tag: u8) -> ReplyFrames {
        vec![("minecraft:test", vec![tag])]
    }

    #[test]
    fn sharded_broadcast_preserves_fifo_and_shared_payload() {
        let queues = BroadcastQueues::new();
        let alice = Uuid::from_u128(1);
        let bob = Uuid::from_u128(2);
        let targets = [alice, bob];
        queues.broadcast_to_targets(&targets, frame(1));
        queues.push_broadcast(alice, frame(2));
        queues
            .lock()
            .unwrap()
            .entry(bob)
            .or_default()
            .push_back(frame(3));
        queues.broadcast_to_targets(&targets, frame(4));

        let expected_alice = ReplyFrames::from([
            ("minecraft:test", vec![1]),
            ("minecraft:test", vec![2]),
            ("minecraft:test", vec![4]),
        ]);
        let expected_bob = ReplyFrames::from([
            ("minecraft:test", vec![1]),
            ("minecraft:test", vec![3]),
            ("minecraft:test", vec![4]),
        ]);
        assert_eq!(queues.drain_for(&alice), expected_alice);
        assert_eq!(queues.drain_for(&bob), expected_bob);
        assert!(queues.drain_for(&alice).is_empty());
    }

    #[test]
    fn compat_view_reflects_sharded_enqueues() {
        let queues = BroadcastQueues::new();
        let uuid = Uuid::from_u128(42);
        queues.push_broadcast(uuid, frame(7));
        let view = queues.lock().unwrap();
        assert_eq!(view[&uuid].front(), Some(&frame(7)));
    }

    #[test]
    fn materialized_and_shared_broadcasts_are_byte_identical() {
        let shared = BroadcastQueues::new();
        let materialized = BroadcastQueues::new();
        let alice = Uuid::from_u128(11);
        let bob = Uuid::from_u128(12);
        let carol = Uuid::from_u128(13);
        let targets = [alice, bob, carol, alice];
        let frames = ReplyFrames::from([
            ("minecraft:test", vec![1, 2, 3]),
            ("minecraft:other", vec![4, 5]),
        ]);
        shared.broadcast_to_targets(&targets, frames.clone());
        materialized.broadcast_to_targets_materialized(&targets, &frames);
        for uuid in [alice, bob, carol] {
            assert_eq!(shared.drain_for(&uuid), frames);
            assert_eq!(materialized.drain_for(&uuid), frames);
            assert!(shared.drain_for(&uuid).is_empty());
            assert!(materialized.drain_for(&uuid).is_empty());
        }
        assert!(shared
            .shard_counts
            .iter()
            .all(|c| c.load(Ordering::Acquire) == 0));
        assert!(materialized
            .shard_counts
            .iter()
            .all(|c| c.load(Ordering::Acquire) == 0));
    }

    #[test]
    fn materialized_broadcast_preserves_fifo_with_compat_writes() {
        let queues = BroadcastQueues::new();
        let alice = Uuid::from_u128(21);
        let bob = Uuid::from_u128(22);
        queues.broadcast_to_targets_materialized(&[alice, bob], &frame(1));
        queues.push_broadcast(alice, frame(2));
        queues
            .lock()
            .unwrap()
            .entry(bob)
            .or_default()
            .push_back(frame(3));
        queues.broadcast_to_targets_materialized(&[alice, bob], &frame(4));
        assert_eq!(
            queues.drain_for(&alice),
            ReplyFrames::from([
                ("minecraft:test", vec![1]),
                ("minecraft:test", vec![2]),
                ("minecraft:test", vec![4]),
            ])
        );
        assert_eq!(
            queues.drain_for(&bob),
            ReplyFrames::from([
                ("minecraft:test", vec![1]),
                ("minecraft:test", vec![3]),
                ("minecraft:test", vec![4]),
            ])
        );
    }

    #[test]
    fn drain_for_empty_fast_path_and_remove_keep_shard_counts() {
        let queues = BroadcastQueues::new();
        let uuid = Uuid::from_u128(31);
        assert!(queues.drain_for(&uuid).is_empty());
        assert!(!queues.compat_dirty.load(Ordering::Acquire));
        queues.push_broadcast(uuid, frame(9));
        queues.remove(&uuid);
        assert!(queues
            .shard_counts
            .iter()
            .all(|c| c.load(Ordering::Acquire) == 0));
        assert!(queues.drain_for(&uuid).is_empty());
    }
}

#[cfg(test)]
mod round2_optimization_tests {
    use super::*;
    use crate::codec::SERVERBOUND_ATTACK;
    use super::tests_common::{TEST_LOCK, frame_count, inbound, system_texts, test_world};

    #[test]
    fn rules_snapshot_fast_matches_server_rules() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let check = |world: &PlayWorld| {
            let full = world.rules_snapshot();
            let fast = world.rules_snapshot_fast();
            assert_eq!(fast.difficulty_name(), full.difficulty_name());
            assert_eq!(fast.is_peaceful(), full.is_peaceful());
            assert_eq!(fast.damage_multiplier(), full.damage_multiplier());
            assert_eq!(fast.pvp, full.pvp);
            assert_eq!(fast.keep_inventory, full.keep_inventory);
            assert_eq!(fast.natural_regeneration, full.natural_regeneration);
            assert_eq!(fast.fall_damage, full.fall_damage);
            assert_eq!(fast.do_daylight_cycle, full.do_daylight_cycle);
            assert_eq!(fast.do_mob_spawning, full.do_mob_spawning);
            assert_eq!(fast.do_weather_cycle, full.do_weather_cycle);
            assert_eq!(fast.random_tick_speed, full.random_tick_speed);
        };
        check(&world);
        world.set_difficulty("hard").unwrap();
        {
            let mut rules = world.rules.lock().unwrap();
            rules.pvp = false;
            rules.natural_regeneration = false;
            rules.random_tick_speed = 7;
        }
        check(&world);
    }

    #[test]
    fn pvp_death_chat_delivered_exactly_once_to_all_online() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(9001);
        let bob = Uuid::from_u128(9002);
        let carol = Uuid::from_u128(9003);
        for (uuid, name) in [(alice, "Alice"), (bob, "Bob"), (carol, "Carol")] {
            world.spawn_frames_for(&uuid, name);
            let mut players = world.players.lock_shard(&uuid);
            let session = players.get_mut(&uuid).unwrap();
            session.game_mode = GameMode::Survival;
            session.survival.health = 20.0;
        }
        // 初始化所有玩家的全局聊天水位（等价于入服后的首次 poll_ready_for）。
        for uuid in [alice, bob, carol] {
            world.poll_ready_for(&uuid);
        }
        {
            let mut players = world.players.lock_shard(&bob);
            players.get_mut(&bob).unwrap().survival.health = 1.0;
        }
        let bob_id = world.player_entity_id(&bob);
        let mut body = Vec::new();
        crate::codec::write_varint(&mut body, bob_id);
        let attack = inbound(SERVERBOUND_ATTACK, &body);
        let attack_reply = world.handle_inbound_for(&alice, &attack);
        // 死亡聊天走全局聊天批次，不在击杀者攻击回包中重复附加。
        assert_eq!(frame_count(&attack_reply, PACKET_SYSTEM_CHAT), 0);

        let mut collected: HashMap<Uuid, ReplyFrames> = HashMap::new();
        collected.insert(alice, attack_reply);
        for uuid in [alice, bob, carol] {
            let mut frames = world.on_tick_for(&uuid, 1);
            frames.extend(world.poll_ready_for(&uuid));
            collected.entry(uuid).or_default().extend(frames);
        }
        for uuid in [alice, bob, carol] {
            let texts = system_texts(&collected[&uuid]);
            let died: Vec<&String> = texts.iter().filter(|text| text.contains("died")).collect();
            assert_eq!(died.len(), 1, "uuid={uuid} texts={texts:?}");
            assert!(died[0].contains("Bob died"), "uuid={uuid} text={}", died[0]);
        }
    }
}

