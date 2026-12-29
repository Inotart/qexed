//! Play 世界状态：按玩家 UUID 保存会话（背包/游戏模式/生存/位置/挖掘），
//! 共享区块缓存与后台流式加载队列，并持久化玩家数据与脏区块。
//!
//! 出生区块与已缓存区块同步下发以避免入服等待；其余区块由后台工作线程异步生成
//! 并经 [`PlayWorld::poll_ready_for`] 按玩家批量下发，移动/交互不阻塞在地形生成上。

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI32, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::{Duration, Instant};

use bytes::BytesMut;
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
    PACKET_LEVEL_CHUNK_WITH_LIGHT, PACKET_LEVEL_EVENT, PACKET_OPEN_SIGN_EDITOR,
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
    entity_custom_name_payload, entity_health_payload, forget_level_chunk_payload, game_event_payload,
    level_event_payload,
    inventory_to_menu_slot, menu_slot_to_inventory, open_sign_editor_payload, parse_custom_payload,
    player_abilities_payload_for, player_combat_kill_payload,
    player_info_latency_payload, player_info_remove_payload, player_position_payload, read_f32_be,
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
use crate::furnace::{self, FURNACE_WINDOW_ID, FurnaceState, furnace_content_frame, furnace_data_frames};
use crate::grindstone::{self, GRINDSTONE_WINDOW_ID, GrindstoneSession};
use crate::smithing::{self, SMITHING_WINDOW_ID, SmithingSession};
use crate::spawning;
use crate::menus::{MenuAction, MenuActionKind, Menus, menu_window_id};
use crate::nbt_chunk::ChunkData;
use crate::orbs::{self, OrbStore};
use crate::projectiles::{self, Projectile, ProjectileKind, ProjectileStore};
use crate::player::{
    GameMode, Inventory, ItemStack, MAX_HEALTH, MIN_BREAK_DURATION, PendingDig, PlayerSession,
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

/// 稳定槽位分配：为在线玩家分配 `0..TICK_BUCKETS` 槽位，
/// 使任意在线规模下全部区域桶都被覆盖且尽量互不重叠。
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
    players: Mutex<HashMap<Uuid, PlayerSession>>,
    /// Folia 式区域分片区块缓存：按 `(dimension, cx, cz)` 哈希分到独立锁分片。
    chunks: Vec<Mutex<ChunkShard>>,
    /// 正在加载/生成的区块键（单飞）：避免后台 worker 与主线程同时生成同一区块。
    loading: Mutex<HashSet<(String, (i32, i32))>>,
    loading_cond: Condvar,
    work: Arc<WorkQueueShared>,
    /// 后台就绪区块：按玩家 UUID 分桶，`poll_ready_for` 只取自己的队列（避免 O(玩家²) 全表扫描）。
    ready: Mutex<HashMap<Uuid, Vec<(String, (i32, i32), Vec<u8>)>>>,
    broadcasts: Mutex<HashMap<Uuid, VecDeque<ReplyFrames>>>,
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
    dirty_chunks: Mutex<HashSet<(String, (i32, i32))>>,
    /// 玩家活跃状态效果（药水效果）。
    player_effects: Mutex<HashMap<Uuid, EffectSet>>,
    /// 宿主玩法事件钩子（预留给 `ExternalEvent` 桥接）。
    gameplay_hooks: Mutex<GameplayHooks>,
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
        // 最后一个 Arc 释放时确保标脏区块全部落盘（兼容原同步持久化语义）。
        self.flush_dirty_chunks();
    }
}

impl PlayWorld {
    pub fn new(core: CoreSdk) -> Arc<Self> {
        let raw = std::env::var("QEXED_PLAY_VIEW_RADIUS")
            .or_else(|_| std::env::var("QEXED_PLAY_SPAWN_RADIUS"))
            .ok()
            .and_then(|raw| raw.trim().parse::<i32>().ok())
            .unwrap_or(3);
        Self::with_save_dir(core, raw, env_save_dir())
    }

    /// 兼容旧构造名：设置以玩家为中心的方形区块视距半径（0..=3）。
    pub fn with_spawn_radius(core: CoreSdk, view_radius: i32) -> Arc<Self> {
        Self::with_view_radius(core, view_radius)
    }

    /// 纯内存模式（测试/默认）：不读写存档文件。
    pub fn with_view_radius(core: CoreSdk, view_radius: i32) -> Arc<Self> {
        Self::with_save_dir(core, view_radius, None)
    }

    /// 指定存档目录（`<save>/playerdata` 与 `<save>/region`）；`None` 为纯内存模式。
    pub fn with_save_dir(core: CoreSdk, view_radius: i32, save_dir: Option<PathBuf>) -> Arc<Self> {
        Self::with_menus(core, view_radius, save_dir, Menus::load())
    }

    /// 显式指定管理目录与初始白名单开关（测试/嵌入方；避免依赖环境变量）。
    pub fn with_admin(
        core: CoreSdk,
        view_radius: i32,
        save_dir: Option<PathBuf>,
        admin_dir: Option<PathBuf>,
        whitelist_enabled: bool,
    ) -> Arc<Self> {
        Self::with_menus_admin(
            core,
            view_radius,
            save_dir,
            Menus::load(),
            admin_dir,
            whitelist_enabled,
        )
    }

    fn with_menus(
        core: CoreSdk,
        view_radius: i32,
        save_dir: Option<PathBuf>,
        menus: Menus,
    ) -> Arc<Self> {
        let admin_dir = admin_dir_from_env(save_dir.as_deref());
        let whitelist_enabled = initial_whitelist_enabled(admin_dir.as_deref());
        Self::with_menus_admin(
            core,
            view_radius,
            save_dir,
            menus,
            admin_dir,
            whitelist_enabled,
        )
    }

    fn with_menus_admin(
        core: CoreSdk,
        view_radius: i32,
        save_dir: Option<PathBuf>,
        menus: Menus,
        admin_dir: Option<PathBuf>,
        whitelist_enabled: bool,
    ) -> Arc<Self> {
        let registry = Registry::get();
        let seed = std::env::var("QEXED_WORLD_SEED")
            .ok()
            .and_then(|raw| raw.trim().parse::<i64>().ok())
            .unwrap_or(0);
        let rules = ServerRules::load(
            admin_dir.as_deref(),
            initial_difficulty(admin_dir.as_deref()).as_deref(),
        );
        let border = WorldBorder::load(admin_dir.as_deref());
        let work = Arc::new(WorkQueueShared {
            inner: Mutex::new(WorkQueue::new()),
            cond: Condvar::new(),
        });
        let world = Arc::new(Self {
            core,
            registry,
            view_radius: view_radius.clamp(0, 3),
            save_dir,
            players: Mutex::new(HashMap::new()),
            chunks: (0..region::CHUNK_SHARDS)
            .map(|_| Mutex::new(HashMap::new()))
            .collect(),
            loading: Mutex::new(HashSet::new()),
            loading_cond: Condvar::new(),
            work: work.clone(),
            ready: Mutex::new(HashMap::new()),
            broadcasts: Mutex::new(HashMap::new()),
            world_time: AtomicI64::new(0),
            seed,
            menus,
            active_menu: Mutex::new(HashMap::new()),
            hidden_players: Mutex::new(HashSet::new()),
            entities: Mutex::new(HashMap::new()),
            player_entity_ids: Mutex::new(HashMap::new()),
        player_tick_slots: Mutex::new(HashMap::new()),
        natural_mobs: spawning::NaturalMobStore::new(),
        dropped_items: DropStore::new(),
        last_drop_tick: AtomicU64::new(u64::MAX),
        projectiles: ProjectileStore::new(),
        last_projectile_tick: AtomicU64::new(u64::MAX),
        xp_orbs: OrbStore::new(),
        last_orb_tick: AtomicU64::new(u64::MAX),
        tnt_fuses: Mutex::new(HashMap::new()),
        last_tnt_tick: AtomicU64::new(u64::MAX),
        last_prune_tick: AtomicU64::new(u64::MAX),
            next_player_entity_id: AtomicI32::new(1),
            edit_regions: Mutex::new(HashMap::new()),
            last_step: Mutex::new(HashMap::new()),
            on_ground: Mutex::new(HashMap::new()),
            crafting_grids: Mutex::new(HashMap::new()),
            active_furnace: Mutex::new(HashMap::new()),
            anvils: Mutex::new(HashMap::new()),
            enchanting_sessions: Mutex::new(HashMap::new()),
            grindstones: Mutex::new(HashMap::new()),
            smithing_sessions: Mutex::new(HashMap::new()),
            active_brewing: Mutex::new(HashMap::new()),
            active_ender_chest: Mutex::new(HashSet::new()),
            active_beacon: Mutex::new(HashMap::new()),
            active_container: Mutex::new(HashMap::new()),
            last_furnace_tick: (0..TICK_BUCKETS)
                .map(|_| AtomicU64::new(u64::MAX))
                .collect(),
            last_hopper_tick: (0..TICK_BUCKETS)
                .map(|_| AtomicU64::new(u64::MAX))
                .collect(),
            last_brewing_tick: (0..TICK_BUCKETS)
                .map(|_| AtomicU64::new(u64::MAX))
                .collect(),
            last_entity_tick: AtomicU64::new(u64::MAX),
            admin: Mutex::new(ServerAdmin::load(admin_dir.clone(), whitelist_enabled)),
            admin_dir,
            rules: Mutex::new(rules),
            border: Mutex::new(border),
            last_border_tick: AtomicU64::new(u64::MAX),
            weather: Mutex::new(WeatherState::default()),
            last_weather_tick: AtomicU64::new(u64::MAX),
            fires: Mutex::new(HashSet::new()),
            last_fire_tick: (0..TICK_BUCKETS)
                .map(|_| AtomicU64::new(u64::MAX))
                .collect(),
            region_locks: region::RegionLocks::default(),
            region_scheduler: region::RegionScheduler::default(),
            world_tick: AtomicU64::new(0),
            redstone_queue: Mutex::new(RedstoneQueue::default()),
            button_releases: Mutex::new(Vec::new()),
            repeater_schedule: Mutex::new(Vec::new()),
            last_random_tick: (0..TICK_BUCKETS)
                .map(|_| AtomicU64::new(u64::MAX))
                .collect(),
            fluid_queue: Mutex::new(HashSet::new()),
            last_fluid_tick: AtomicU64::new(u64::MAX),
            dirty_chunks: Mutex::new(HashSet::new()),
            player_effects: Mutex::new(HashMap::new()),
            gameplay_hooks: Mutex::new(GameplayHooks::default()),
        });
        // Folia 式多区域区块工作线程：共享单飞队列，不同区域并行生成/编码；
        // 线程均持 Weak，世界释放后自动退出。`QEXED_PLAY_CHUNK_WORKERS` 可显式控制并发。
        let workers = std::env::var("QEXED_PLAY_CHUNK_WORKERS")
            .ok()
            .and_then(|raw| raw.parse::<usize>().ok())
            .unwrap_or_else(|| {
                std::thread::available_parallelism()
                    .map(|n| n.get().clamp(1, 4))
                    .unwrap_or(2)
            })
            .clamp(1, 16);
        let weak = Arc::downgrade(&world);
        for index in 0..workers {
            let weak = weak.clone();
            let work = work.clone();
            std::thread::Builder::new()
                .name(format!("qexed-play-chunks-{index}"))
                .spawn(move || Self::background_worker(weak, work))
                .expect("spawn chunk worker");
        }
        world
    }

    fn background_worker(weak: Weak<Self>, shared: Arc<WorkQueueShared>) {
        loop {
            let ((dimension, coord), waiters) = {
                let mut queue = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                loop {
                    if let Some(key) = queue.queue.pop_front() {
                        if let Some(waiters) = queue.queued.remove(&key) {
                            queue.inflight.insert(key.clone(), waiters.clone());
                            break (key, waiters);
                        }
                        continue;
                    }
                    queue = shared
                        .cond
                        .wait(queue)
                        .unwrap_or_else(|e| e.into_inner());
                }
            };
            // 等待期间只持 `shared`，不持 `PlayWorld` 强引用；取到票据后才升级。
            let Some(world) = weak.upgrade() else {
                return;
            };
            let built = world.build_chunk_payload(&dimension, coord, &waiters);
            let mut notify = false;
            {
                let mut queue = world.work.inner.lock().unwrap_or_else(|e| e.into_inner());
                let key = (dimension.clone(), coord);
                let final_waiters = queue.inflight.remove(&key).unwrap_or_default();
                match built {
                    Some(payload) => {
                        // 在释放 work 锁前把 ready 入队，避免 drain 观察到
                        // pending==0 而 ready 尚未写入的竞态。
                        let online: Vec<Uuid> = {
                            let players =
                                world.players.lock().unwrap_or_else(|e| e.into_inner());
                            final_waiters
                                .into_iter()
                                .filter(|uuid| players.contains_key(uuid))
                                .collect()
                        };
                        if !online.is_empty() {
                            let mut payload = Some(payload);
                            let mut ready =
                                world.ready.lock().unwrap_or_else(|e| e.into_inner());
                            let last = online.len() - 1;
                            for (index, uuid) in online.into_iter().enumerate() {
                                let data = if index == last {
                                    payload.take().unwrap_or_default()
                                } else {
                                    payload.as_ref().cloned().unwrap_or_default()
                                };
                                ready
                                    .entry(uuid)
                                    .or_default()
                                    .push((dimension.clone(), coord, data));
                            }
                        }
                    }
                    None => {
                        // 生成期间新加入的等待者需要重新排队（避免检查与并入之间丢失唤醒）。
                        let fresh: HashSet<Uuid> = final_waiters
                            .iter()
                            .filter(|uuid| !waiters.contains(*uuid))
                            .copied()
                            .collect();
                        if !fresh.is_empty() {
                            queue.queued.insert(key.clone(), fresh);
                            queue.queue.push_back(key);
                            notify = true;
                        }
                    }
                }
            }
            if notify {
                shared.cond.notify_all();
            }
        }
    }

    /// 后台生成单个区块并编码为 779 帧；若所有等待者都已走远/离开/切换维度则跳过。
    fn build_chunk_payload(
        &self,
        dimension: &str,
        coord: (i32, i32),
        waiters: &HashSet<Uuid>,
    ) -> Option<Vec<u8>> {
        let needed = {
            let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            waiters.iter().any(|uuid| {
                players.get(uuid).is_some_and(|session| {
                    session.dimension == dimension
                        && !session.sent.contains(&coord)
                        && (session.center.0 - coord.0).abs() <= self.view_radius
                        && (session.center.1 - coord.1).abs() <= self.view_radius
                })
            })
        };
        if !needed {
            return None;
        }
        self.chunk_in(dimension, coord.0, coord.1).ok()?;
        let chunk = self.chunk_arc(dimension, coord.0, coord.1)?;
        Some(chunk.level_chunk_with_light_payload())
    }

    pub fn registry(&self) -> &'static Registry {
        self.registry
    }

    pub fn view_radius(&self) -> i32 {
        self.view_radius
    }

    pub fn save_dir(&self) -> Option<&Path> {
        self.save_dir.as_deref()
    }

    /// 管理数据快照（只读副本）。
    pub fn admin_snapshot(&self) -> ServerAdmin {
        self.admin
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// 游戏规则快照（只读副本）。
    pub fn rules_snapshot(&self) -> ServerRules {
        self.rules
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// 世界边界快照。
    pub fn world_border_snapshot(&self) -> WorldBorder {
        self.border
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// 推进世界边界尺寸插值（同一 tick 只推进一次）。
    pub fn tick_world_border_for(&self, tick: u64) -> ReplyFrames {
        if self.last_border_tick.swap(tick, Ordering::Relaxed) == tick {
            return Vec::new();
        }
        let mut border = self.border.lock().unwrap_or_else(|e| e.into_inner());
        border.tick();
        Vec::new()
    }

    fn weather_event_frames(events: &[i32]) -> ReplyFrames {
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

    fn emit_weather_events(&self, actor: &Uuid, events: &[i32]) -> ReplyFrames {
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

    fn tick_fires_for_bucket(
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
        self.broadcast_except(actor, &broadcast);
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
        let chunks = self.all_chunk_entries();
        let mut frames = ReplyFrames::new();
        for bucket in 0..TICK_BUCKETS {
            if self.natural_mobs.count_in_bucket(bucket) >= spawning::MAX_MOBS_PER_BUCKET {
                continue;
            }
            let bucket_chunks: Vec<(i32, i32, Arc<ChunkData>)> = chunks
                .iter()
                .filter(|(dim, cx, cz, _)| {
                    dim == OVERWORLD && region_tick_bucket(dim, *cx, *cz) == bucket
                })
                .map(|(_, cx, cz, arc)| (*cx, *cz, arc.clone()))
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
            let (cx, cz, _) = &bucket_chunks[pick as usize];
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
                let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                players
                    .iter()
                    .filter(|(_, session)| {
                        session.dimension == drop.dimension && !session.survival.dead
                    })
                    .map(|(id, session)| {
                        let dx = session.position.0 - drop.x;
                        let dz = session.position.2 - drop.z;
                        (dx * dx + dz * dz, (session.position.1 - drop.y).abs(), *id)
                    })
                    .filter(|(d2, dy, _)| *d2 <= drops::PICKUP_RADIUS.powi(2) && *dy <= 2.0)
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .map(|(_, _, id)| id)
            } else {
                None
            };
            if let Some(picker_uuid) = picker {
                self.dropped_items.remove(&drop.dimension, drop.entity_id);
                let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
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
        self.broadcast_except(actor, &broadcast);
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
            let alive = p.step();
            let bx = p.x.floor() as i32;
            let by = p.y.floor() as i32;
            let bz = p.z.floor() as i32;
            let solid = self
                .get_block_in(&p.dimension, bx, by, bz)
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
                    let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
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
                    let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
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
                                        self.players.lock().unwrap_or_else(|e| e.into_inner());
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
                let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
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
        self.broadcast_except(actor, &broadcast);
        frames
    }

    /// 在击杀位置生成经验球实体（替代直接加经验），并广播给同维度玩家。
    fn spawn_xp_orb_for(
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
                        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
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
            let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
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
                    player_damage.push((*id, dmg));
                }
            }
        }
        for (uuid, damage) in player_damage {
            let (sync, death) = {
                let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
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
        self.broadcast_except(actor, &broadcast);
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
                let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                players
                    .iter()
                    .filter(|(_, s)| s.dimension == orb.dimension && !s.survival.dead)
                    .map(|(id, s)| {
                        let dx = s.position.0 - orb.x;
                        let dz = s.position.2 - orb.z;
                        (dx * dx + dz * dz, (s.position.1 - orb.y).abs(), *id)
                    })
                    .filter(|(d2, dy, _)| *d2 <= orbs::PICKUP_RADIUS.powi(2) && *dy <= 2.0)
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .map(|(_, _, id)| id)
            } else {
                None
            };
            if let Some(picker) = owner {
                self.xp_orbs.remove(&orb.dimension, orb.entity_id);
                let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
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
                    let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some((dx, dz)) = players
                        .values()
                        .filter(|s| s.dimension == orb.dimension && !s.survival.dead)
                        .map(|s| (s.position.0 - orb.x, s.position.2 - orb.z))
                        .find(|(dx, dz)| dx * dx + dz * dz <= orbs::ATTRACT_RADIUS.powi(2))
                    {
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
        self.broadcast_except(actor, &broadcast);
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
                    let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                    players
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
                        .min_by(|a, b| a.0.total_cmp(&b.0))
                        .map(|(_, pos)| pos)
                } else {
                    None
                };
                let (nx, nz, yaw, attack) = spawning::ai_step(&mob, tick, self.seed, target);
                if attack
                    && let Some((uuid, ..)) = {
                        let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                        players
                            .iter()
                            .filter(|(_, s)| s.dimension == mob.dimension && !s.survival.dead)
                            .map(|(id, s)| {
                                let dx = s.position.0 - mob.x;
                                let dz = s.position.2 - mob.z;
                                (dx * dx + dz * dz, *id)
                            })
                            .filter(|(d2, _)| *d2 <= 2.0 * 2.0)
                            .min_by(|a, b| a.0.total_cmp(&b.0))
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
                let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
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
        self.broadcast_except(actor, &broadcast);
        frames
    }

    fn broadcast_global_frames(
        &self,
        actor: &Uuid,
        frames: &ReplyFrames,
        out: &mut ReplyFrames,
    ) {
        if frames.is_empty() {
            return;
        }
        out.extend(frames.iter().cloned());
        let targets: Vec<Uuid> = {
            let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            players.keys().copied().filter(|id| id != actor).collect()
        };
        if targets.is_empty() {
            return;
        }
        let mut map = self.broadcasts.lock().unwrap_or_else(|e| e.into_inner());
        for target in targets {
            map.entry(target).or_default().push_back(frames.clone());
        }
    }

    fn apply_world_border_action(
        &self,
        uuid: &Uuid,
        action: WorldBorderAction,
        out: &mut ReplyFrames,
    ) {
        let mut frames = ReplyFrames::new();
        let message = {
            let mut border = self.border.lock().unwrap_or_else(|e| e.into_inner());
            match action {
                WorldBorderAction::Query => Some(format!(
                    "世界边界：中心 ({:.1}, {:.1})，大小 {:.1}，伤害 {:.2}/方块（缓冲 {:.1}），警告 {} 格/{} 秒",
                    border.center_x,
                    border.center_z,
                    border.size,
                    border.damage_per_block,
                    border.damage_buffer,
                    border.warning_blocks,
                    border.warning_time
                )),
                WorldBorderAction::Set { size, seconds } => {
                    if !size.is_finite() || size <= 0.0 || !seconds.is_finite() || seconds < 0.0 {
                        Some("无效的边界大小或时间".to_string())
                    } else {
                        border.set_size(size, seconds);
                        border.save(self.admin_dir.as_deref());
                        frames.push(border.initialize_frame());
                        Some(format!(
                            "世界边界大小已设为 {:.1}{}",
                            border.target_size,
                            if border.lerp_total > 0 {
                                format!("（{:.1} 秒内）", seconds)
                            } else {
                                String::new()
                            }
                        ))
                    }
                }
                WorldBorderAction::Center { x, z } => {
                    if !x.is_finite() || !z.is_finite() {
                        Some("坐标无效".to_string())
                    } else {
                        border.set_center(x, z);
                        border.save(self.admin_dir.as_deref());
                        frames.push(border.initialize_frame());
                        Some(format!("世界边界中心已设为 ({x:.1}, {z:.1})"))
                    }
                }
                WorldBorderAction::Damage { amount, buffer } => {
                    if !amount.is_finite() || amount < 0.0 || !buffer.is_finite() || buffer < 0.0 {
                        Some("无效的伤害或缓冲值".to_string())
                    } else {
                        border.set_damage(amount, buffer);
                        border.save(self.admin_dir.as_deref());
                        Some(format!(
                            "世界边界伤害已设为 {:.2}/方块（缓冲 {:.1}）",
                            border.damage_per_block, border.damage_buffer
                        ))
                    }
                }
                WorldBorderAction::Warning { distance, time } => {
                    border.set_warning(distance, time);
                    border.save(self.admin_dir.as_deref());
                    frames.push(border.initialize_frame());
                    Some(format!(
                        "世界边界警告：{} 格 / {} 秒",
                        border.warning_blocks, border.warning_time
                    ))
                }
                WorldBorderAction::Usage => Some(
                    "用法：/worldborder get|set <size> [seconds]|center <x> <z>|damage <amount> [buffer]|warning <distance> [time]".to_string(),
                ),
            }
        };
        if !frames.is_empty() {
            self.broadcast_global_frames(uuid, &frames, out);
        }
        if let Some(message) = message {
            Self::system_msg(out, &message);
        }
    }

    /// 设置难度并持久化，返回规范化名称。
    pub fn set_difficulty(&self, raw: &str) -> Result<&'static str, String> {
        let mut rules = self.rules.lock().unwrap_or_else(|e| e.into_inner());
        let name = rules.set_difficulty(raw)?;
        rules.save(self.admin_dir.as_deref());
        Ok(name)
    }

    /// 设置游戏规则值并持久化。
    pub fn set_gamerule_value(&self, name: &str, value: commands::RuleValue) -> Result<(), String> {
        let mut rules = self.rules.lock().unwrap_or_else(|e| e.into_inner());
        rules.set_gamerule_value(name, value)?;
        rules.save(self.admin_dir.as_deref());
        Ok(())
    }

    /// 设置/取消 OP（`uuid` 为 `None` 时按名字预授权）。返回状态是否变化。
    pub fn set_operator_for(&self, uuid: Option<Uuid>, name: &str, op: bool) -> bool {
        self.admin
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .set_operator(uuid, name, op)
    }

    /// 加入白名单。返回是否新增。
    pub fn add_whitelist_for(&self, uuid: &Uuid, name: &str) -> bool {
        self.admin
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .add_whitelist(Some(*uuid), name)
    }

    /// 移出白名单。返回是否移除。
    pub fn remove_whitelist_for(&self, name: &str) -> bool {
        self.admin
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove_whitelist(name)
    }

    /// 封禁玩家。返回是否记录。
    pub fn ban_for(&self, uuid: &Uuid, name: &str, reason: &str, source: &str) -> bool {
        self.admin
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .ban(Some(*uuid), name, reason, source)
    }

    /// 解除封禁。返回是否移除。
    pub fn pardon_for(&self, name: &str) -> bool {
        self.admin
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pardon(name)
    }

    /// 切换运行时白名单开关。
    pub fn set_whitelist_enabled(&self, enabled: bool) {
        self.admin
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .set_whitelist_enabled(enabled);
    }

    /// 登录准入检查：封禁优先，其次白名单（OP 可绕过白名单）。`None` 允许登录。
    pub fn login_rejection(&self, uuid: &Uuid, username: &str) -> Option<String> {
        self.admin
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .login_rejection(uuid, username)
    }

    fn is_operator_player(&self, uuid: &Uuid) -> bool {
        if uuid.is_nil() {
            return true;
        }
        let name = self
            .players
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(uuid)
            .map(|session| session.username.clone())
            .unwrap_or_default();
        self.admin
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_operator(uuid, &name)
    }

    fn resolve_online_player(&self, name: &str) -> Option<(Uuid, String)> {
        let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        players
            .iter()
            .find(|(_, session)| session.username.eq_ignore_ascii_case(name))
            .map(|(uuid, session)| (*uuid, session.username.clone()))
    }

    fn actor_name(&self, uuid: &Uuid) -> String {
        if uuid.is_nil() {
            return "Server".to_string();
        }
        self.players
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(uuid)
            .map(|session| session.username.clone())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "Server".to_string())
    }

    pub fn center(&self) -> (i32, i32) {
        self.center_for(&Uuid::nil())
    }

    pub fn center_for(&self, uuid: &Uuid) -> (i32, i32) {
        self.players
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(uuid)
            .map(|session| session.center)
            .unwrap_or((0, 0))
    }

    pub fn sent_chunks(&self) -> HashSet<(i32, i32)> {
        self.sent_chunks_for(&Uuid::nil())
    }

    pub fn sent_chunks_for(&self, uuid: &Uuid) -> HashSet<(i32, i32)> {
        self.players
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(uuid)
            .map(|session| session.sent.clone())
            .unwrap_or_default()
    }

    /// 玩家会话快照（只读副本；未进入世界返回 `None`）。
    pub fn session_snapshot(&self, uuid: &Uuid) -> Option<PlayerSession> {
        self.players
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(uuid)
            .cloned()
    }

    pub fn pending_count(&self) -> usize {
        let queue = self.work.inner.lock().unwrap_or_else(|e| e.into_inner());
        queue.queued.len() + queue.inflight.len()
    }

    pub fn ready_len(&self) -> usize {
        self.ready
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .map(Vec::len)
            .sum()
    }

    /// 读取或惰性生成主世界区块：启用存档时优先读 `.mca`，否则经 `CoreSdk::generate_chunk_in`。
    pub fn chunk(&self, cx: i32, cz: i32) -> Result<(), String> {
        self.chunk_in(OVERWORLD, cx, cz)
    }

    /// 区块所属缓存分片（不同区域互不争用同一把锁）。
    fn chunk_shard(&self, dimension: &str, cx: i32, cz: i32) -> &Mutex<ChunkShard> {
        &self.chunks[region::chunk_shard_index(dimension, cx, cz, region::CHUNK_SHARDS)]
    }

    /// 锁外读取区块 `Arc`（无需持有整个维度/全局缓存锁）。
    fn chunk_arc(&self, dimension: &str, cx: i32, cz: i32) -> Option<Arc<ChunkData>> {
        let guard = self
            .chunk_shard(dimension, cx, cz)
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard.get(&(dimension.to_string(), cx, cz)).cloned()
    }

    fn insert_chunk(&self, dimension: &str, cx: i32, cz: i32, data: ChunkData) {
        let mut guard = self
            .chunk_shard(dimension, cx, cz)
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard
            .entry((dimension.to_string(), cx, cz))
            .or_insert_with(|| Arc::new(data));
    }

    /// 在单分片锁内按写时复制修改区块，返回 `f` 的结果。
    fn with_chunk_mut<R>(
        &self,
        dimension: &str,
        cx: i32,
        cz: i32,
        f: impl FnOnce(&mut ChunkData) -> Option<R>,
    ) -> Option<R> {
        let key = (dimension.to_string(), cx, cz);
        let mut guard = self
            .chunk_shard(dimension, cx, cz)
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let chunk = guard.get_mut(&key)?;
        f(Arc::make_mut(chunk))
    }

    /// 仅移除未标脏的区块（玩家移出视距后的缓存回收）。
    fn remove_unsent_chunk(&self, dimension: &str, cx: i32, cz: i32) {
        let key = (dimension.to_string(), cx, cz);
        let mut guard = self
            .chunk_shard(dimension, cx, cz)
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if guard.get(&key).is_some_and(|data| !data.dirty) {
            guard.remove(&key);
        }
    }

    /// 维度缓存超限时淘汰离中心最远、且未发送给玩家的干净区块。
    fn prune_dimension_chunks(
        &self,
        dimension: &str,
        center: (i32, i32),
        sent: &HashSet<(i32, i32)>,
        max_chunks: usize,
    ) {
        // 每 20 tick 最多扫描一次全部分片：玩家移动热路径无需逐次遍历 64 把分片锁。
        let now = self.world_tick.load(Ordering::Relaxed);
        if now.saturating_sub(self.last_prune_tick.swap(now, Ordering::Relaxed)) < 20 {
            return;
        }
        let mut coords = Vec::new();
        for shard in &self.chunks {
            let guard = shard.lock().unwrap_or_else(|e| e.into_inner());
            for (dim, cx, cz) in guard.keys() {
                if dim == dimension {
                    coords.push((*cx, *cz));
                }
            }
        }
        if coords.len() <= max_chunks {
            return;
        }
        coords.sort_by_key(|&(x, z)| {
            std::cmp::Reverse((x - center.0).abs().max((z - center.1).abs()))
        });
        let excess = coords.len() - max_chunks;
        for (cx, cz) in coords.into_iter().take(excess) {
            if !sent.contains(&(cx, cz)) {
                self.remove_unsent_chunk(dimension, cx, cz);
            }
        }
    }

    /// 收集所有分片中的区块快照（逐个分片短暂持锁，不跨分片同时持锁）。
    fn all_chunk_entries(&self) -> Vec<(String, i32, i32, Arc<ChunkData>)> {
        let mut out = Vec::new();
        for shard in &self.chunks {
            let guard = shard.lock().unwrap_or_else(|e| e.into_inner());
            for ((dimension, cx, cz), data) in guard.iter() {
                out.push((dimension.clone(), *cx, *cz, data.clone()));
            }
        }
        out
    }

    /// 读取或惰性生成指定维度区块：启用存档时优先读该维度 `.mca`；
    /// 原版三维度经 `CoreSdk::generate_chunk_in` 交给当前区块引擎/自定义世界，
    /// 自定义维度直接使用纯空气 void 区块（插件自建场馆，不触发地形生成）。
    pub fn chunk_in(&self, dimension: &str, cx: i32, cz: i32) -> Result<(), String> {
        let dimension = dimension::normalize(dimension)
            .ok_or_else(|| format!("invalid dimension `{dimension}`"))?;
        let key = (dimension.clone(), (cx, cz));
        loop {
            if self.chunk_arc(&dimension, cx, cz).is_some() {
                return Ok(());
            }
            {
                let mut loading = self.loading.lock().unwrap_or_else(|e| e.into_inner());
                if loading.contains(&key) {
                    // 其他线程正在生成/读取同一区块：等待其完成后重新检查缓存。
                    let guard = self
                        .loading_cond
                        .wait(loading)
                        .unwrap_or_else(|e| e.into_inner());
                    drop(guard);
                    continue;
                }
                loading.insert(key.clone());
            }
            // 单飞令牌在 drop（含 panic）时释放并唤醒等待者。
            let _guard = LoadingGuard { world: self, key };
            return self.load_chunk_in(&dimension, cx, cz);
        }
    }

    /// 单飞保护内的实际加载路径：存档优先，其次自定义维度 void / 区块引擎生成。
    fn load_chunk_in(&self, dimension: &str, cx: i32, cz: i32) -> Result<(), String> {
        let dimension = dimension.to_string();
        if let Some(save) = &self.save_dir {
            let region = qexed_world::region::region_path(
                &dimension::region_dir(save, &dimension),
                cx,
                cz,
            );
            let local_x = cx.rem_euclid(32);
            let local_z = cz.rem_euclid(32);
            if let Ok(Some(bytes)) = qexed_world::region::read_chunk(&region, local_x, local_z)
                && let Ok(data) = ChunkData::from_nbt(&bytes, self.registry) {
                    self.insert_chunk(&dimension, cx, cz, data);
                    return Ok(());
                }
        }
        // 自定义维度为插件通过 `world_set_blocks` 自建的纯 void 场馆：不调用区块引擎，
        // 避免回退 Overworld 地形生成（地下深板岩洞/临时生成区块超时）。
        // 存档优先、按维度分隔的缓存与脏区块持久化路径保持原样。
        if !dimension::is_vanilla(&dimension) {
            self.insert_chunk(&dimension, cx, cz, ChunkData::void(cx, cz, self.registry));
            return Ok(());
        }
        let nbt = self.core.generate_chunk_in(&dimension, cx, cz)?;
        let data = ChunkData::from_nbt(&nbt, self.registry)?;
        self.insert_chunk(&dimension, cx, cz, data);
        Ok(())
    }

    /// 注册/替换插件编辑区域（同维度同 id 覆盖，对齐 v4 `register_region`）。
    fn register_edit_region(&self, region: EditRegion) {
        let Some(dimension) = dimension::normalize(&region.dimension) else {
            return;
        };
        let mut region = region;
        region.dimension = dimension.clone();
        self.edit_regions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert((dimension, region.id.clone()), region);
    }

    fn regions_at(&self, dimension: &str, x: i32, y: i32, z: i32) -> Vec<EditRegion> {
        let Some(normalized) = dimension::normalize(dimension) else {
            return Vec::new();
        };
        self.edit_regions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .filter(|region| {
                region.dimension == normalized
                    && x >= region.min_x
                    && x <= region.max_x
                    && y >= region.min_y
                    && y <= region.max_y
                    && z >= region.min_z
                    && z <= region.max_z
            })
            .cloned()
            .collect()
    }

    /// 玩家是否可破坏该坐标方块：自定义维度默认只读，仅允许显式 `allow_player_break=true` 区域；
    /// 任一包含区域 `allow_player_break=false` 时一律拒绝（最保守）。
    fn player_can_break(&self, dimension: &str, x: i32, y: i32, z: i32) -> bool {
        let Some(normalized) = dimension::normalize(dimension) else {
            return false;
        };
        let regions = self.regions_at(&normalized, x, y, z);
        if regions.iter().any(|r| !r.allow_player_break) {
            return false;
        }
        if !dimension::is_vanilla(&normalized) {
            return regions.iter().any(|r| r.allow_player_break);
        }
        true
    }

    /// 玩家是否可在该坐标放置方块：与 `player_can_break` 对称，使用 `allow_player_place`。
    fn player_can_place(&self, dimension: &str, x: i32, y: i32, z: i32) -> bool {
        let Some(normalized) = dimension::normalize(dimension) else {
            return false;
        };
        let regions = self.regions_at(&normalized, x, y, z);
        if regions.iter().any(|r| !r.allow_player_place) {
            return false;
        }
        if !dimension::is_vanilla(&normalized) {
            return regions.iter().any(|r| r.allow_player_place);
        }
        true
    }

    /// 插件是否可写入该坐标方块：默认允许，仅当包含区域显式 `allow_plugin_write=false` 时拒绝。
    fn plugin_can_write(&self, dimension: &str, x: i32, y: i32, z: i32) -> bool {
        !self
            .regions_at(dimension, x, y, z)
            .iter()
            .any(|r| !r.allow_plugin_write)
    }

    /// 标记区块为待持久化（异步后台线程批量落盘，不阻塞玩家编辑热路径）。
    fn persist_chunk_in(&self, dimension: &str, cx: i32, cz: i32) {
        if self.save_dir.is_none() {
            return;
        }
        let Some(dimension) = dimension::normalize(dimension) else {
            return;
        };
        self.dirty_chunks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert((dimension.to_string(), (cx, cz)));
    }

    /// 将一个标脏区块同步写回该维度 `.mca`（仅在 `flush_dirty_chunks` 中调用）。
    fn persist_chunk_now(&self, dimension: &str, cx: i32, cz: i32) -> bool {
        if self.save_dir.is_none() {
            return false;
        }
        let Some(dimension) = dimension::normalize(dimension) else {
            return false;
        };
        let Some(bytes) = self.with_chunk_mut(&dimension, cx, cz, |chunk| {
            if !chunk.dirty {
                return None;
            }
            let Ok(bytes) = chunk.to_nbt_bytes(self.registry) else {
                return None;
            };
            chunk.dirty = false;
            Some(bytes)
        }) else {
            return false;
        };
        self.write_chunk_nbt(&dimension, cx, cz, &bytes)
    }

    /// 把已编码的 26.4.1 命名 NBT 写入该维度 `.mca`（磁盘写保持串行，避免同文件竞态）。
    fn write_chunk_nbt(&self, dimension: &str, cx: i32, cz: i32, bytes: &[u8]) -> bool {
        let Some(save) = &self.save_dir else {
            return false;
        };
        let Some(dimension) = dimension::normalize(dimension) else {
            return false;
        };
        let region = qexed_world::region::region_path(
            &dimension::region_dir(save, &dimension),
            cx,
            cz,
        );
        let local_x = cx.rem_euclid(32);
        let local_z = cz.rem_euclid(32);
        qexed_world::region::write_chunk(&region, local_x, local_z, bytes).is_ok()
    }

    /// 刷出全部待持久化区块，返回实际写盘数量；`on_exit` 与后台线程均调用。
    pub fn flush_dirty_chunks(&self) -> usize {
        let batch: Vec<(String, (i32, i32))> = {
            let mut dirty = self.dirty_chunks.lock().unwrap_or_else(|e| e.into_inner());
            dirty.drain().collect()
        };
        if batch.len() <= 1 || self.save_dir.is_none() {
            let mut written = 0;
            for (dimension, (cx, cz)) in batch {
                if self.persist_chunk_now(&dimension, cx, cz) {
                    written += 1;
                }
            }
            return written;
        }
        // Folia 式按区域并行编码 NBT；编码完成后按区域顺序串行落盘（避免同 .mca 文件并发写）。
        let registry = self.registry;
        let tasks = batch
            .into_iter()
            .filter_map(|(dimension, (cx, cz))| {
                let arc = self.chunk_arc(&dimension, cx, cz)?;
                if !arc.dirty {
                    return None;
                }
                Some((
                    region::RegionCoord::of(&dimension, cx, cz),
                    move || (dimension, cx, cz, arc.to_nbt_bytes(registry)),
                ))
            })
            .collect();
        let encoded = self.region_scheduler.run_regions(tasks);
        let mut written = 0;
        for (_region, (dimension, cx, cz, encoded)) in encoded {
            let Ok(bytes) = encoded else {
                continue;
            };
            let cleared = self
                .with_chunk_mut(&dimension, cx, cz, |chunk| {
                    if chunk.dirty {
                        chunk.dirty = false;
                        Some(())
                    } else {
                        None
                    }
                })
                .is_some();
            if cleared && self.write_chunk_nbt(&dimension, cx, cz, &bytes) {
                written += 1;
            }
        }
        written
    }

    /// 当前待持久化区块数量（测试/观测使用）。
    pub fn dirty_chunk_count(&self) -> usize {
        self.dirty_chunks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len()
    }

    /// 将尚未发送且未排队的区块交给后台工作线程生成。
    ///
    /// 票据按 `(dimension, coord)` 全局去重：多个玩家需要同一区块时只生成/编码一次，
    /// 完成后向所有等待者扇出。
    fn enqueue_for(&self, uuid: &Uuid, dimension: &str, coords: &[(i32, i32)]) {
        let mut queue = self.work.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut added = false;
        for &coord in coords {
            let key = (dimension.to_string(), coord);
            if let Some(waiters) = queue.queued.get_mut(&key) {
                waiters.insert(*uuid);
            } else if let Some(waiters) = queue.inflight.get_mut(&key) {
                waiters.insert(*uuid);
            } else {
                queue.queued.insert(key.clone(), HashSet::from([*uuid]));
                queue.queue.push_back(key);
                added = true;
            }
        }
        drop(queue);
        if added {
            self.work.cond.notify_all();
        }
    }

    /// 读取主世界方块状态。
    pub fn get_block(&self, x: i32, y: i32, z: i32) -> Option<u32> {
        self.get_block_in(OVERWORLD, x, y, z)
    }

    /// 读取指定维度方块状态。
    pub fn get_block_in(&self, dimension: &str, x: i32, y: i32, z: i32) -> Option<u32> {
        let dimension = dimension::normalize(dimension)?;
        let cx = x.div_euclid(16);
        let cz = z.div_euclid(16);
        self.chunk_in(&dimension, cx, cz).ok()?;
        self.chunk_arc(&dimension, cx, cz)?
            .block(x.rem_euclid(16), y, z.rem_euclid(16))
    }

    /// 只读已缓存区块的方块，不触发同步区块加载/生成（移动热路径避免阻塞）。
    pub fn get_block_cached(&self, dimension: &str, x: i32, y: i32, z: i32) -> Option<u32> {
        let dimension = dimension::normalize(dimension)?;
        let cx = x.div_euclid(16);
        let cz = z.div_euclid(16);
        self.chunk_arc(&dimension, cx, cz)?
            .block(x.rem_euclid(16), y, z.rem_euclid(16))
    }

    /// 修改主世界方块并返回修改前的值（启用存档时立即写回 `.mca`）。
    pub fn set_block(&self, x: i32, y: i32, z: i32, state_id: u32) -> Option<u32> {
        self.set_block_in(OVERWORLD, x, y, z, state_id)
    }

    /// 修改指定维度方块并返回修改前的值（启用存档时立即写回该维度 `.mca`）。
    pub fn set_block_in(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        state_id: u32,
    ) -> Option<u32> {
        let dimension = dimension::normalize(dimension)?;
        let cx = x.div_euclid(16);
        let cz = z.div_euclid(16);
        self.chunk_in(&dimension, cx, cz).ok()?;
        let region = region::RegionCoord::of(&dimension, cx, cz);
        let prev = Some(self.region_locks.with_regions(&[region], || {
            self.with_chunk_mut(&dimension, cx, cz, |chunk| {
                let lx = x.rem_euclid(16);
                let lz = z.rem_euclid(16);
                let prev = chunk.block(lx, y, lz)?;
                if chunk.set_block(lx, y, lz, state_id) {
                    if state_id == AIR_STATE_ID as u32 {
                        chunk.remove_block_entity(x, y, z);
                    } else if chunk.block_entity_at(x, y, z).is_none()
                        && let Some(name) = self.registry.block_state_name(state_id)
                        && let Some(entity) = BlockEntity::for_block_state(x, y, z, name)
                    {
                        chunk.set_block_entity(entity);
                    }
                    Some(prev)
                } else {
                    None
                }
            })
        })?);
        if prev.is_some() {
            self.persist_chunk_in(&dimension, cx, cz);
            if let Some(name) = self.registry.block_state_name(state_id) {
                let (base, props) = redstone::parse_state_name(name);
                if redstone::is_wire_or_source(base, &props) || redstone::is_powered_consumer(base) {
                    self.enqueue_redstone(&dimension, x, y, z);
                }
            }
            if fluid::fluid_at(
                self.registry
                    .block_state_name(state_id)
                    .unwrap_or("minecraft:air"),
            )
            .is_some()
            {
                self.enqueue_fluid(&dimension, x, y, z);
            } else if let Some(prev_name) = prev.and_then(|id| self.registry.block_state_name(id))
                && fluid::fluid_at(prev_name).is_some()
            {
                // 流体被移除：让相邻流动方块在下一 tick 重新评估是否消散。
                self.enqueue_fluid_neighbors(&dimension, x, y, z);
            }
            let fire_key = (dimension.to_string(), x, y, z);
            let is_fire = self
                .registry
                .block_state_name(state_id)
                .is_some_and(|name| fire::fire_age(name).is_some());
            let was_fire = prev
                .and_then(|id| self.registry.block_state_name(id))
                .is_some_and(|name| fire::fire_age(name).is_some());
            if is_fire {
                self.fires
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(fire_key);
            } else if was_fire {
                self.fires
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&fire_key);
            }
        }
        prev
    }

    /// 安装宿主玩法钩子（供后续 `ExternalEvent::CraftingRecipe/CraftItem/FurnaceTick` 桥接）。
    pub fn install_gameplay_hooks(&self, hooks: GameplayHooks) {
        *self.gameplay_hooks.lock().unwrap_or_else(|e| e.into_inner()) = hooks;
    }

    pub fn gameplay_hooks(&self) -> GameplayHooks {
        self.gameplay_hooks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// 读取指定坐标的方块实体（不触发区块生成以外的副作用）。
    pub fn block_entity(&self, dimension: &str, x: i32, y: i32, z: i32) -> Option<BlockEntity> {
        let dimension = dimension::normalize(dimension)?;
        let cx = x.div_euclid(16);
        let cz = z.div_euclid(16);
        self.chunk_in(&dimension, cx, cz).ok()?;
        self.chunk_arc(&dimension, cx, cz)?
            .block_entity_at(x, y, z)
            .cloned()
    }

    /// 写入方块实体并立即持久化；返回需下发的 `minecraft:block_entity_data` 帧。
    pub fn set_block_entity(&self, dimension: &str, entity: BlockEntity) -> ReplyFrames {
        let Some(dimension) = dimension::normalize(dimension) else {
            return Vec::new();
        };
        let cx = entity.x.div_euclid(16);
        let cz = entity.z.div_euclid(16);
        if self.chunk_in(&dimension, cx, cz).is_err() {
            return Vec::new();
        }
        let _ = self.with_chunk_mut(&dimension, cx, cz, |chunk| {
            chunk.set_block_entity(entity.clone());
            Some(())
        });
        self.persist_chunk_in(&dimension, cx, cz);
        vec![block_entity_data_frame(&entity)]
    }

    /// 指定区块内所有方块实体的 779 `block_entity_data` 同步帧。
    pub fn block_entity_frames_for(&self, dimension: &str, coord: (i32, i32)) -> ReplyFrames {
        let Some(chunk) = self.chunk_arc(dimension, coord.0, coord.1) else {
            return Vec::new();
        };
        chunk
            .block_entities
            .iter()
            .map(block_entity_data_frame)
            .collect()
    }

    pub fn furnace_state_at(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
    ) -> Option<FurnaceState> {
        let entity = self.block_entity(dimension, x, y, z)?;
        if !matches!(entity.entity_type, block_entities::TYPE_FURNACE | block_entities::TYPE_BLAST_FURNACE | block_entities::TYPE_SMOKER) {
            return None;
        }
        Some(entity.furnace_state(self.registry))
    }

    pub fn set_furnace_state_at(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        state: &FurnaceState,
    ) -> ReplyFrames {
        let Some(mut entity) = self.block_entity(dimension, x, y, z) else {
            return Vec::new();
        };
        entity.set_furnace_state(state, self.registry);
        self.set_block_entity(dimension, entity)
    }

    /// 推进指定坐标熔炉 1 tick（含 `FurnaceRecipe`/`FurnaceTick` 钩子），返回是否变化。
    pub fn tick_furnace_at(&self, dimension: &str, x: i32, y: i32, z: i32) -> bool {
        let Some(mut entity) = self.block_entity(dimension, x, y, z) else {
            return false;
        };
        if !matches!(entity.entity_type, block_entities::TYPE_FURNACE | block_entities::TYPE_BLAST_FURNACE | block_entities::TYPE_SMOKER) {
            return false;
        }
        let hooks = self.gameplay_hooks();
        let mut state = entity.furnace_state(self.registry);
        if !state.input.is_empty()
            && let Some(override_fn) = hooks.furnace_recipe.as_ref()
            && let Some((result, cook_time)) = override_fn(state.input.clone())
        {
            let _ = state.tick_with_override(&result, cook_time);
        } else {
            let _ = state.tick();
        }
        if let Some(notify) = hooks.furnace_tick.as_ref() {
            notify(FurnaceTickContext {
                player: None,
                dimension: dimension.to_string(),
                x,
                y,
                z,
                input: (!state.input.is_empty()).then(|| state.input.clone()),
                fuel: (!state.fuel.is_empty()).then(|| state.fuel.clone()),
                output: (!state.output.is_empty()).then(|| state.output.clone()),
                burn_time: state.burn_time,
                cook_time: state.cook_time,
                cook_time_total: state.cook_time_total,
            });
        }
        let before = entity.clone();
        entity.set_furnace_state(&state, self.registry);
        if entity == before {
            return false;
        }
        let _ = self.set_block_entity(dimension, entity);
        true
    }

    /// 世界每 tick 推进已加载区块中的熔炉；同一 `tick` 只推进一次。
    pub fn tick_furnaces_for(&self, tick: u64) -> ReplyFrames {
        self.tick_furnaces_for_bucket(tick, None)
    }

    fn tick_furnaces_for_bucket(
        &self,
        tick: u64,
        buckets: Option<Vec<usize>>,
    ) -> ReplyFrames {
        let buckets: Vec<usize> = buckets
            .unwrap_or_else(|| (0..TICK_BUCKETS).collect())
            .into_iter()
            .filter(|&b| self.last_furnace_tick[b].swap(tick, Ordering::Relaxed) != tick)
            .collect();
        if buckets.is_empty() {
            return Vec::new();
        }
        let hooks = self.gameplay_hooks();
        let viewer = {
            let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            players
                .iter()
                .next()
                .map(|(uuid, session)| (*uuid, session.dimension.clone(), session.sent.clone()))
        };
        let mut changed_entities: Vec<(String, (i32, i32), BlockEntity)> = Vec::new();
        let mut dirty_chunks: Vec<(String, i32, i32)> = Vec::new();
        for (dimension, cx, cz, chunk_arc) in self.all_chunk_entries() {
            if !buckets.contains(&region_tick_bucket(&dimension, cx, cz)) {
                continue;
            }
            // 先只读扫描：没有熔炉变化时不触发写时复制克隆。
            let mut pending: Vec<(usize, FurnaceState)> = Vec::new();
            for (index, entity) in chunk_arc.block_entities.iter().enumerate() {
                if !matches!(
                    entity.entity_type,
                    block_entities::TYPE_FURNACE
                        | block_entities::TYPE_BLAST_FURNACE
                        | block_entities::TYPE_SMOKER
                ) {
                    continue;
                }
                let mut state = entity.furnace_state(self.registry);
                let kind = furnace::FurnaceKind::from_entity_type(entity.entity_type);
                let cook_speed = kind.cook_speed();
                let changed = if !state.input.is_empty()
                    && let Some(override_fn) = hooks.furnace_recipe.as_ref()
                    && let Some((result, cook_time)) = override_fn(state.input.clone())
                {
                    state.tick_with_override_speed(&result, cook_time, cook_speed)
                } else {
                    state.tick_with_kind(kind)
                };
                if changed {
                    pending.push((index, state));
                }
            }
            drop(chunk_arc);
            if pending.is_empty() {
                continue;
            }
            let mut emitted: Vec<(BlockEntity, (i32, i32))> = Vec::new();
            let Some(()) = self.with_chunk_mut(&dimension, cx, cz, |chunk| {
                for (index, state) in pending {
                    let Some(entity) = chunk.block_entities.get_mut(index) else {
                        continue;
                    };
                    entity.set_furnace_state(&state, self.registry);
                    emitted.push((entity.clone(), (cx, cz)));
                    if let Some(notify) = hooks.furnace_tick.as_ref() {
                        notify(FurnaceTickContext {
                            player: viewer.as_ref().map(|(uuid, _, _)| *uuid),
                            dimension: dimension.clone(),
                            x: entity.x,
                            y: entity.y,
                            z: entity.z,
                            input: (!state.input.is_empty()).then(|| state.input.clone()),
                            fuel: (!state.fuel.is_empty()).then(|| state.fuel.clone()),
                            output: (!state.output.is_empty()).then(|| state.output.clone()),
                            burn_time: state.burn_time,
                            cook_time: state.cook_time,
                            cook_time_total: state.cook_time_total,
                        });
                    }
                }
                chunk.dirty = true;
                Some(())
            }) else {
                continue;
            };
            changed_entities.extend(emitted.into_iter().map(|(e, coord)| (dimension.clone(), coord, e)));
            dirty_chunks.push((dimension.clone(), cx, cz));
        }
        for (dimension, cx, cz) in dirty_chunks {
            self.persist_chunk_in(&dimension, cx, cz);
        }
        let mut frames = ReplyFrames::new();
        let (viewer_uuid, viewer_dim, viewer_sent) = match viewer {
            Some(v) => v,
            None => return frames,
        };
        for (dimension, coord, entity) in changed_entities {
            if dimension != viewer_dim || !viewer_sent.contains(&coord) {
                continue;
            }
            frames.push(block_entity_data_frame(&entity));
            let active = self
                .active_furnace
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(&viewer_uuid)
                .cloned();
            if active.as_ref().is_some_and(|(dim, x, y, z)| {
                dim == &dimension && *x == entity.x && *y == entity.y && *z == entity.z
            }) {
                frames.extend(furnace_data_frames(&entity.furnace_state(self.registry)));
            }
        }
        frames
    }

    /// 世界每 tick 推进已加载区块中的酿造台（400 tick 完成、消耗烈焰粉燃料与原料）。
    pub fn tick_brewing_for(&self, tick: u64) -> ReplyFrames {
        self.tick_brewing_for_bucket(tick, None)
    }

    fn tick_brewing_for_bucket(
        &self,
        tick: u64,
        buckets: Option<Vec<usize>>,
    ) -> ReplyFrames {
        let buckets: Vec<usize> = buckets
            .unwrap_or_else(|| (0..TICK_BUCKETS).collect())
            .into_iter()
            .filter(|&b| self.last_brewing_tick[b].swap(tick, Ordering::Relaxed) != tick)
            .collect();
        if buckets.is_empty() {
            return Vec::new();
        }
        let viewer = {
            let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            players
                .iter()
                .next()
                .map(|(uuid, session)| (*uuid, session.dimension.clone(), session.sent.clone()))
        };
        let mut changed_entities: Vec<(String, (i32, i32), BlockEntity)> = Vec::new();
        let mut dirty_chunks: Vec<(String, i32, i32)> = Vec::new();
        for (dimension, cx, cz, chunk_arc) in self.all_chunk_entries() {
            if !buckets.contains(&region_tick_bucket(&dimension, cx, cz)) {
                continue;
            }
            let mut pending: Vec<(usize, BrewingState)> = Vec::new();
            for (index, entity) in chunk_arc.block_entities.iter().enumerate() {
                if entity.entity_type != block_entities::TYPE_BREWING_STAND {
                    continue;
                }
                let mut state = entity.brewing_state(self.registry);
                if state.tick() {
                    pending.push((index, state));
                }
            }
            drop(chunk_arc);
            if pending.is_empty() {
                continue;
            }
            let mut emitted = Vec::new();
            let Some(()) = self.with_chunk_mut(&dimension, cx, cz, |chunk| {
                for (index, state) in pending {
                    if let Some(entity) = chunk.block_entities.get_mut(index) {
                        entity.set_brewing_state(&state, self.registry);
                        emitted.push(entity.clone());
                    }
                }
                chunk.dirty = true;
                Some(())
            }) else {
                continue;
            };
            changed_entities.extend(
                emitted
                    .into_iter()
                    .map(|entity| (dimension.clone(), (cx, cz), entity)),
            );
            dirty_chunks.push((dimension.clone(), cx, cz));
        }
        for (dimension, cx, cz) in dirty_chunks {
            self.persist_chunk_in(&dimension, cx, cz);
        }
        let mut frames = ReplyFrames::new();
        let Some((viewer_uuid, viewer_dim, viewer_sent)) = viewer else {
            return frames;
        };
        for (dimension, coord, entity) in changed_entities {
            if dimension != viewer_dim || !viewer_sent.contains(&coord) {
                continue;
            }
            frames.push(block_entity_data_frame(&entity));
            let active = self
                .active_brewing
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(&viewer_uuid)
                .cloned();
            if active.as_ref().is_some_and(|(dim, x, y, z)| {
                dim == &dimension && *x == entity.x && *y == entity.y && *z == entity.z
            }) {
                frames.extend(brewing::brewing_data_frames(
                    &entity.brewing_state(self.registry),
                ));
            }
        }
        frames
    }

    /// 世界每 tick 推进已加载区块中的漏斗：冷却递减，归零时先向下方容器输出 1 个物品，
    /// 否则从上方容器抽取 1 个；成功传输后冷却重置为 8 tick。同一 tick 只推进一次。
    pub fn tick_hoppers_for(&self, tick: u64) -> ReplyFrames {
        self.tick_hoppers_for_bucket(tick, None)
    }

    fn tick_hoppers_for_bucket(
        &self,
        tick: u64,
        buckets: Option<Vec<usize>>,
    ) -> ReplyFrames {
        let buckets: Vec<usize> = buckets
            .unwrap_or_else(|| (0..TICK_BUCKETS).collect())
            .into_iter()
            .filter(|&b| self.last_hopper_tick[b].swap(tick, Ordering::Relaxed) != tick)
            .collect();
        if buckets.is_empty() {
            return Vec::new();
        }
        struct HopperSnapshot {
            dimension: String,
            hopper: BlockEntity,
            above: Option<BlockEntity>,
            below: Option<BlockEntity>,
        }
        let mut snapshots = Vec::new();
        for (dimension, cx, cz, chunk) in self.all_chunk_entries() {
            if !buckets.contains(&region_tick_bucket(&dimension, cx, cz)) {
                continue;
            }
            for entity in &chunk.block_entities {
                if entity.entity_type == block_entities::TYPE_HOPPER {
                    snapshots.push((dimension.clone(), entity.clone()));
                }
            }
        }
        let lookup = |dimension: &str, x: i32, y: i32, z: i32| -> Option<BlockEntity> {
            let cx = x.div_euclid(16);
            let cz = z.div_euclid(16);
            self.chunk_arc(dimension, cx, cz)?
                .block_entity_at(x, y, z)
                .cloned()
        };
        let snapshots: Vec<HopperSnapshot> = snapshots
            .into_iter()
            .map(|(dimension, hopper)| HopperSnapshot {
                above: lookup(&dimension, hopper.x, hopper.y + 1, hopper.z),
                below: lookup(&dimension, hopper.x, hopper.y - 1, hopper.z),
                dimension,
                hopper,
            })
            .collect();
        if snapshots.is_empty() {
            return Vec::new();
        }
        let mut changed: Vec<(String, BlockEntity)> = Vec::new();
        for snapshot in snapshots {
            let mut hopper = snapshot.hopper;
            let cooldown = hopper.hopper_cooldown();
            let ready = if cooldown > 0 {
                let next = cooldown - 1;
                hopper.set_hopper_cooldown(next);
                next == 0
            } else {
                true
            };
            let mut moved = false;
            let mut items = hopper.items(self.registry);
            if ready {
                // 1) 先尝试向下方容器/熔炉输出 1 个物品。
                if let Some(mut below) = snapshot.below {
                    if is_furnace_entity(&below) {
                        if let Some(source_index) = items.iter().position(|s| !s.is_empty()) {
                            let source_item = items[source_index].item;
                            let mut state = below.furnace_state(self.registry);
                            let kind = furnace::FurnaceKind::from_entity_type(below.entity_type);
                            let smeltable = furnace::recipe_for_input(source_item)
                                .is_some_and(|recipe| kind.allows(recipe.input));
                            let to_input = smeltable
                                && (state.input.is_empty()
                                    || (state.input.item == source_item
                                        && state.input.count < crate::player::MAX_STACK));
                            let fuel = furnace::fuel_ticks(&items[source_index]) > 0;
                            let to_fuel = !to_input
                                && fuel
                                && (state.fuel.is_empty()
                                    || (state.fuel.item == source_item
                                        && state.fuel.count < crate::player::MAX_STACK));
                            if to_input || to_fuel {
                                let moving = take_one(&mut items[source_index]);
                                if to_input {
                                    put_one(&mut state.input, moving);
                                } else {
                                    put_one(&mut state.fuel, moving);
                                }
                                below.set_furnace_state(&state, self.registry);
                                changed.push((snapshot.dimension.clone(), below));
                                moved = true;
                            }
                        }
                    } else if is_brewing_stand_entity(&below) {
                        if let Some(source_index) = items.iter().position(|s| !s.is_empty()) {
                            let source = items[source_index].clone();
                            let source_name = self
                                .registry
                                .item(source.item)
                                .map(|info| info.name)
                                .unwrap_or("");
                            let mut state = below.brewing_state(self.registry);
                            let can_stack = |slot: &ItemStack, item: &ItemStack| {
                                slot.is_empty()
                                    || (slot.item == item.item
                                        && slot.potion == item.potion
                                        && slot.count < crate::player::MAX_STACK)
                            };
                            let mut dest: Option<usize> = None;
                            if brewing::is_potion_item_name(source_name) {
                                dest = (0..3).find(|&index| can_stack(&state.bottles[index], &source));
                            } else if brewing::is_blaze_powder(&source)
                                && can_stack(&state.fuel, &source)
                            {
                                dest = Some(3);
                            } else if brewing::is_brewing_ingredient(source_name)
                                && can_stack(&state.ingredient, &source)
                            {
                                dest = Some(4);
                            }
                            if let Some(dest) = dest {
                                let moving = take_one(&mut items[source_index]);
                                match dest {
                                    0..=2 => put_one(&mut state.bottles[dest], moving),
                                    3 => put_one(&mut state.fuel, moving),
                                    _ => put_one(&mut state.ingredient, moving),
                                }
                                below.set_brewing_state(&state, self.registry);
                                changed.push((snapshot.dimension.clone(), below));
                                moved = true;
                            }
                        }
                    } else if is_item_container(&below)
                        && let Some(source_index) = items.iter().position(|s| !s.is_empty())
                    {
                        let source_item = items[source_index].item;
                        let mut target_items = below.items(self.registry);
                        if let Some(dest_index) = stackable_slot(&target_items, source_item) {
                            let moving = take_one(&mut items[source_index]);
                            put_one(&mut target_items[dest_index], moving);
                            below.set_items(&target_items, self.registry);
                            changed.push((snapshot.dimension.clone(), below));
                            moved = true;
                        }
                    }
                }
                // 2) 否则从上方容器/熔炉抽取 1 个物品（熔炉仅取产物槽）。
                if !moved
                    && let Some(mut above) = snapshot.above
                {
                    if is_furnace_entity(&above) {
                        let mut state = above.furnace_state(self.registry);
                        if !state.output.is_empty()
                            && let Some(dest_index) = stackable_slot(&items, state.output.item)
                        {
                            let moving = take_one(&mut state.output);
                            put_one(&mut items[dest_index], moving);
                            above.set_furnace_state(&state, self.registry);
                            changed.push((snapshot.dimension.clone(), above));
                            moved = true;
                        }
                    } else if is_brewing_stand_entity(&above) {
                        let mut state = above.brewing_state(self.registry);
                        if let Some(bottle_index) =
                            (0..3).find(|&index| !state.bottles[index].is_empty())
                            && let Some(dest_index) = items.iter().position(|slot| {
                                slot.is_empty()
                                    || (slot.item == state.bottles[bottle_index].item
                                        && slot.potion == state.bottles[bottle_index].potion
                                        && slot.count < crate::player::MAX_STACK)
                            })
                        {
                            let moving = take_one(&mut state.bottles[bottle_index]);
                            put_one(&mut items[dest_index], moving);
                            above.set_brewing_state(&state, self.registry);
                            changed.push((snapshot.dimension.clone(), above));
                            moved = true;
                        }
                    } else if is_item_container(&above) {
                        let mut source_items = above.items(self.registry);
                        if let Some(source_index) =
                            source_items.iter().position(|stack| !stack.is_empty())
                        {
                            let source_item = source_items[source_index].item;
                            if let Some(dest_index) = stackable_slot(&items, source_item) {
                                let moving = take_one(&mut source_items[source_index]);
                                put_one(&mut items[dest_index], moving);
                                above.set_items(&source_items, self.registry);
                                changed.push((snapshot.dimension.clone(), above));
                                moved = true;
                            }
                        }
                    }
                }
            }
            if moved {
                hopper.set_items(&items, self.registry);
                hopper.set_hopper_cooldown(8);
            }
            if moved || cooldown > 0 {
                changed.push((snapshot.dimension, hopper));
            }
        }
        for (dimension, entity) in changed {
            let _ = self.set_block_entity(&dimension, entity);
        }
        Vec::new()
    }

    /// 红石源交互：右键拉杆切换 `powered`，右键按钮置 `powered=true` 并计划自动复位。
    /// 返回 `(block_update 帧, 是否命中)`；命中时由调用方追加 `block_changed_ack`。
    /// 右键木门/活板门/栅栏门切换 `open` 属性，并广播 `block_update`。
    fn toggle_openable_for(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
    ) -> Option<ReplyFrames> {
        let state = self.get_block_in(dimension, x, y, z)?;
        let name = self.registry.block_state_name(state)?;
        let (base, _) = redstone::parse_state_name(name);
        let openable = base.ends_with("_door")
            || base.ends_with("_trapdoor")
            || base.ends_with("_fence_gate");
        if !openable {
            return None;
        }
        let next = redstone::toggle_bool_prop(self.registry, name, "open")?;
        self.set_block_in(dimension, x, y, z, next)?;
        let frame = (PACKET_BLOCK_UPDATE, block_update_payload((x, y, z), next));
        self.broadcast_except_in(&Uuid::nil(), Some(dimension), std::slice::from_ref(&frame));
        Some(vec![frame])
    }

    fn toggle_redstone_input(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        tick: u64,
    ) -> Option<ReplyFrames> {
        let state = self.get_block_in(dimension, x, y, z)?;
        let name = self.registry.block_state_name(state)?;
        let (base, _) = redstone::parse_state_name(name);
        let next = if base == "minecraft:lever" {
            redstone::toggle_bool_prop(self.registry, name, "powered")
        } else if base.ends_with("_button") {
            let pressed = redstone::set_bool_prop(self.registry, name, "powered", true);
            if pressed.is_some() {
                self.button_releases
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push((tick + 10, dimension.to_string(), x, y, z));
            }
            pressed
        } else {
            None
        }?;
        self.set_block_in(dimension, x, y, z, next)?;
        self.enqueue_redstone(dimension, x, y, z);
        Some(vec![(
            PACKET_BLOCK_UPDATE,
            block_update_payload((x, y, z), next),
        )])
    }

    fn enqueue_redstone(&self, dimension: &str, x: i32, y: i32, z: i32) {
        for (dx, dy, dz) in std::iter::once((0, 0, 0)).chain(redstone::NEIGHBORS) {
            self.redstone_queue
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .enqueue(dimension, (x + dx, y + dy, z + dz));
        }
    }

    fn schedule_repeater(&self, dimension: &str, x: i32, y: i32, z: i32, at_tick: u64, powered: bool) {
        let mut schedule = self
            .repeater_schedule
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        schedule.retain(|entry| {
            !(entry.1 == dimension && entry.2 == x && entry.3 == y && entry.4 == z)
        });
        schedule.push((at_tick, dimension.to_string(), x, y, z, powered));
    }

    /// 直接推进一格作物生长（供插件/随机刻使用）；返回是否发生状态变化。
    pub fn grow_crop_at(&self, dimension: &str, x: i32, y: i32, z: i32) -> bool {
        let Some(dimension) = dimension::normalize(dimension) else {
            return false;
        };
        let Some(state) = self.get_block_in(&dimension, x, y, z) else {
            return false;
        };
        let Some(name) = self.registry.block_state_name(state) else {
            return false;
        };
        let Some(next) = random_ticks::next_crop_state(self.registry, name) else {
            return false;
        };
        self.set_block_in(&dimension, x, y, z, next).is_some()
    }

    fn enqueue_fluid(&self, dimension: &str, x: i32, y: i32, z: i32) {
        let mut queue = self.fluid_queue.lock().unwrap_or_else(|e| e.into_inner());
        queue.insert((dimension.to_string(), x, y, z));
        for (dx, dy, dz) in fluid::NEIGHBORS {
            queue.insert((dimension.to_string(), x + dx, y + dy, z + dz));
        }
    }

    fn enqueue_fluid_neighbors(&self, dimension: &str, x: i32, y: i32, z: i32) {
        let mut queue = self.fluid_queue.lock().unwrap_or_else(|e| e.into_inner());
        for (dx, dy, dz) in fluid::NEIGHBORS {
            queue.insert((dimension.to_string(), x + dx, y + dy, z + dz));
        }
    }

    /// 给玩家当前选中物品附加附魔；返回是否成功（物品不适用/附魔未知时返回 false）。
    pub fn enchant_selected(&self, uuid: &Uuid, raw: &str, level: i32) -> bool {
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = players.get_mut(uuid) else {
            return false;
        };
        let slot = session.inventory.selected_index();
        let mut stack = session.inventory.get(slot);
        if !enchantment::apply_enchantment(&mut stack, raw, level) {
            return false;
        }
        session.inventory.set(slot, stack);
        true
    }

    /// 玩家当前活跃状态效果快照。
    pub fn effect_snapshot(&self, uuid: &Uuid) -> Vec<effects::ActiveEffect> {
        self.player_effects
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(uuid)
            .map(|set| set.all().to_vec())
            .unwrap_or_default()
    }

    /// 应用药水效果（含瞬间治疗/伤害），返回需要下发给玩家的包；未知效果返回空帧。
    pub fn apply_effect(
        &self,
        uuid: &Uuid,
        effect_id: u32,
        amplifier: i32,
        duration_ticks: i32,
    ) -> ReplyFrames {
        if effects::effect_name(effect_id).is_none() || duration_ticks <= 0 {
            return Vec::new();
        }
        let mut out = ReplyFrames::new();
        if effect_id == 5 || effect_id == 6 {
            let delta = ((amplifier.max(0) + 1) * 4) as f32;
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            let Some(session) = players.get_mut(uuid) else {
                return Vec::new();
            };
            if session.survival.dead {
                return Vec::new();
            }
            if effect_id == 5 {
                session.survival.health = (session.survival.health + delta).min(session.survival.max_health);
            } else {
                session.survival.damage(delta);
            }
            let (sync, _) = self.prepare_survival_sync(uuid, session);
            out.extend(sync);
            return out;
        }
        {
            let mut map = self.player_effects.lock().unwrap_or_else(|e| e.into_inner());
            let Some(applied) = map
                .entry(*uuid)
                .or_default()
                .apply(effect_id, amplifier, duration_ticks)
            else {
                return Vec::new();
            };
            out.push((
                PACKET_UPDATE_MOB_EFFECT,
                update_mob_effect_payload(
                    1,
                    applied.effect_id,
                    applied.amplifier,
                    applied.remaining_ticks,
                    0x06,
                ),
            ));
        }
        // 力量/虚弱影响玩家攻击伤害属性。
        if matches!(effect_id, 4 | 17) {
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(session) = players.get_mut(uuid) {
                let strength = self
                    .effect_snapshot(uuid)
                    .into_iter()
                    .find(|effect| effect.effect_id == 4)
                    .map(|effect| 0.5 * (effect.amplifier + 1) as f32)
                    .unwrap_or(0.0);
                let weakness = self
                    .effect_snapshot(uuid)
                    .into_iter()
                    .find(|effect| effect.effect_id == 17)
                    .map(|effect| 0.5 * (effect.amplifier + 1) as f32)
                    .unwrap_or(0.0);
                session.attack_damage = (1.0 + strength - weakness).max(0.5);
            }
        }
        out
    }

    /// 清除玩家全部状态效果并返回移除帧。
    pub fn clear_effects(&self, uuid: &Uuid) -> ReplyFrames {
        let ids = self
            .player_effects
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_mut(uuid)
            .map(|set| set.clear())
            .unwrap_or_default();
        if ids.is_empty() {
            return Vec::new();
        }
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(session) = players.get_mut(uuid) {
            session.attack_damage = 1.0;
        }
        ids.into_iter()
            .map(|id| (PACKET_REMOVE_MOB_EFFECT, remove_mob_effect_payload(1, id)))
            .collect()
    }

    /// 每 tick 递减状态效果持续时间，处理周期作用（再生/中毒/凋零/饥饿）并同步血量。
    pub fn tick_effects_for(&self, uuid: &Uuid, tick: u64) -> ReplyFrames {
        let _ = tick;
        let (expired, periodic) = {
            let mut map = self.player_effects.lock().unwrap_or_else(|e| e.into_inner());
            let Some(set) = map.get_mut(uuid) else {
                return Vec::new();
            };
            let expired = set.tick();
            let periodic: Vec<effects::ActiveEffect> = set
                .all()
                .iter()
                .copied()
                .filter(|effect| effects::EffectSet::periodic_interval(effect.effect_id, effect.amplifier).is_some())
                .collect();
            (expired, periodic)
        };
        let mut out: ReplyFrames = expired
            .into_iter()
            .map(|id| (PACKET_REMOVE_MOB_EFFECT, remove_mob_effect_payload(1, id)))
            .collect();
        for effect in &periodic {
            if let Some(interval) =
                effects::EffectSet::periodic_interval(effect.effect_id, effect.amplifier)
                && !tick.is_multiple_of(interval as u64)
            {
                continue;
            }
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            let Some(session) = players.get_mut(uuid) else {
                continue;
            };
            if session.survival.dead {
                continue;
            }
            match effect.effect_id {
                9 => {
                    session.survival.health =
                        (session.survival.health + 1.0).min(session.survival.max_health);
                }
                18 | 19 => {
                    session.survival.health = (session.survival.health - 1.0).max(0.5);
                }
                16 => {
                    if session.survival.saturation > 0.0 {
                        session.survival.saturation = (session.survival.saturation - 1.0).max(0.0);
                    } else if session.survival.food > 0 {
                        session.survival.food -= 1;
                    }
                }
                _ => {}
            }
        }
        if !periodic.is_empty() {
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(session) = players.get_mut(uuid) {
                let (sync, _) = self.prepare_survival_sync(uuid, session);
                out.extend(sync);
            }
        }
        out
    }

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

    fn tick_random_ticks_for_bucket(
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

    /// 玩家合成网格快照（`table=false` 为背包 2×2，`true` 为工作台 3×3）。
    pub fn crafting_grid(&self, uuid: &Uuid, table: bool) -> CraftingGrid {
        let grids = self.crafting_grids.lock().unwrap_or_else(|e| e.into_inner());
        let entry = grids
            .get(uuid)
            .map(|(inv, work)| if table { work } else { inv });
        entry
            .cloned()
            .unwrap_or_else(|| CraftingGrid::new(if table { 3 } else { 2 }, if table { 3 } else { 2 }))
    }

    pub fn set_crafting_grid_slot(
        &self,
        uuid: &Uuid,
        table: bool,
        index: usize,
        stack: ItemStack,
    ) -> bool {
        let mut grids = self.crafting_grids.lock().unwrap_or_else(|e| e.into_inner());
        let (inv, work) = grids
            .entry(*uuid)
            .or_insert_with(|| (CraftingGrid::new(2, 2), CraftingGrid::new(3, 3)));
        let grid = if table { work } else { inv };
        grid.set_slot(index, stack)
    }

    /// 公开合成入口（供菜单与后续事件桥调用）：匹配当前网格、消耗原料并将产物加入背包。
    pub fn craft(&self, uuid: &Uuid, width: usize, height: usize) -> Option<ItemStack> {
        let table = width >= 3 && height >= 3;
        let hooks = self.gameplay_hooks();
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let session = players.get_mut(uuid)?;
        let mut grids = self.crafting_grids.lock().unwrap_or_else(|e| e.into_inner());
        let (inv, work) = grids
            .entry(*uuid)
            .or_insert_with(|| (CraftingGrid::new(2, 2), CraftingGrid::new(3, 3)));
        let grid = if table { work } else { inv };
        if grid.result.is_empty() {
            return None;
        }
        if let Some(allow) = hooks.craft_item.as_ref() {
            let ingredients = grid
                .slots
                .iter()
                .filter(|slot| !slot.is_empty())
                .cloned()
                .collect();
            let ctx = CraftItemContext {
                player: *uuid,
                recipe_id: grid.recipe_id.unwrap_or_default().to_string(),
                result: grid.result.clone(),
                ingredients,
            };
            if !allow(ctx) {
                return None;
            }
        }
        grid.take_result(&mut session.inventory)
    }

    /// 合成并返回需要下发的背包/网格同步帧。
    pub fn craft_frames(&self, uuid: &Uuid, width: usize, height: usize) -> ReplyFrames {
        let table = width >= 3 && height >= 3;
        let crafted = self.craft(uuid, width, height);
        if crafted.is_none() {
            return Vec::new();
        }
        let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = players.get(uuid) else {
            return Vec::new();
        };
        let grid = self.crafting_grid(uuid, table);
        let content = if table {
            table_crafting_content_payload(&grid, &session.inventory)
        } else {
            crafting::inventory_crafting_content_payload(&grid, &session.inventory)
        };
        vec![
            (PACKET_CONTAINER_SET_CONTENT, content),
            (PACKET_SET_CURSOR_ITEM, set_cursor_item_payload(&session.inventory.cursor)),
        ]
    }

    /// 打开 3×3 工作台窗口（供菜单与后续事件桥调用）。
    pub fn open_crafting_table_for(&self, uuid: &Uuid) -> ReplyFrames {
        let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = players.get(uuid) else {
            return Vec::new();
        };
        let grid = self.crafting_grid(uuid, true);
        let mut out = crafting::crafting_open_frames(CRAFTING_TABLE_WINDOW_ID, "Crafting Table");
        out.push((
            PACKET_CONTAINER_SET_CONTENT,
            table_crafting_content_payload(&grid, &session.inventory),
        ));
        out
    }

    /// 打开熔炉窗口并绑定方块实体坐标。
    pub fn open_furnace_for(
        &self,
        uuid: &Uuid,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
    ) -> ReplyFrames {
        let Some(dimension) = dimension::normalize(dimension) else {
            return Vec::new();
        };
        self.active_furnace
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(*uuid, (dimension.clone(), x, y, z));
        let mut out = furnace::furnace_open_frames();
        if let Some(state) = self.furnace_state_at(&dimension, x, y, z) {
            let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(session) = players.get(uuid) {
                out.push(furnace_content_frame(&state, &session.inventory));
            }
            out.extend(furnace_data_frames(&state));
        }
        out
    }

    /// 骨粉催熟：推进目标作物 age（确定性 2..=5），生存消耗 1 个骨粉并广播方块更新。
    fn apply_bone_meal_for(
        &self,
        uuid: &Uuid,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        sequence: i32,
    ) -> ReplyFrames {
        let mut out = ReplyFrames::new();
        let Some(current) = self.get_block_in(dimension, x, y, z) else {
            return Vec::new();
        };
        let Some(name) = self.registry.block_state_name(current) else {
            return Vec::new();
        };
        let seed = self.world_tick.load(Ordering::Relaxed)
            ^ (x as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (y as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
            ^ (z as i64 as u64).wrapping_mul(0x94D0_49BB_1331_11EB)
            ^ (uuid.as_u128() as u64);
        let Some(next) = random_ticks::bone_meal_crop(self.registry, name, seed) else {
            out.push((
                PACKET_BLOCK_CHANGED_ACK,
                block_changed_ack_payload(sequence),
            ));
            return out;
        };
        if self.set_block_in(dimension, x, y, z, next).is_none() {
            out.push((
                PACKET_BLOCK_CHANGED_ACK,
                block_changed_ack_payload(sequence),
            ));
            return out;
        }
        let block_frame = (
            PACKET_BLOCK_UPDATE,
            block_update_payload((x, y, z), next),
        );
        self.broadcast_except_in(uuid, Some(dimension), std::slice::from_ref(&block_frame));
        out.push(block_frame);
        let mut inventory_frames = ReplyFrames::new();
        {
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(session) = players.get_mut(uuid)
                && session.game_mode.is_survival_like()
                && !session.survival.dead
            {
                let slot_index = session.inventory.selected_index();
                let mut stack = session.inventory.get(slot_index);
                if !stack.is_empty() {
                    stack.count -= 1;
                    if stack.count <= 0 {
                        stack = ItemStack::empty();
                    }
                    session.inventory.set(slot_index, stack);
                    inventory_frames = Self::inventory_frames(&session.inventory);
                }
            }
        }
        out.extend(inventory_frames);
        out.push((
            PACKET_BLOCK_CHANGED_ACK,
            block_changed_ack_payload(sequence),
        ));
        out
    }

    /// 右键床设置个人重生点（维度 + 方块坐标）。
    pub fn set_bed_spawn_for(
        &self,
        uuid: &Uuid,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
    ) -> ReplyFrames {
        let Some(dimension) = dimension::normalize(dimension) else {
            return Vec::new();
        };
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        if session.survival.dead {
            return Vec::new();
        }
        session.spawn_point = Some((dimension, x, y, z));
        let mut out = ReplyFrames::new();
        Self::system_msg(&mut out, &format!("已将重生点设置为 ({x}, {y}, {z})"));
        let time = self.world_time.load(Ordering::Relaxed);
        let day_time = time.rem_euclid(24_000);
        if (12_542..23_460).contains(&day_time) {
            let next_day = (time.div_euclid(24_000) + 1) * 24_000;
            self.world_time.store(next_day, Ordering::Relaxed);
            out.push((
                PACKET_SET_TIME,
                set_time_payload(next_day, Some((0, next_day, 0.0, 1.0))),
            ));
            Self::system_msg(&mut out, "已跳过夜晚");
        }
        out
    }

    /// 扫描信标金字塔层级（1..=4）：每层 (2t+1)^2 均为矿物块。
    fn beacon_levels_at(&self, dimension: &str, x: i32, y: i32, z: i32) -> i32 {
        let mut levels = 0;
        for tier in 1..=4 {
            let layer_y = y - tier;
            let mut complete = true;
            'layer: for dx in -tier..=tier {
                for dz in -tier..=tier {
                    let Some(state) = self.get_block_in(dimension, x + dx, layer_y, z + dz)
                    else {
                        complete = false;
                        break 'layer;
                    };
                    let name = self
                        .registry
                        .block_state_name(state)
                        .map(|raw| raw.split('[').next().unwrap_or(raw))
                        .unwrap_or("");
                    if !matches!(
                        name,
                        "minecraft:iron_block"
                            | "minecraft:gold_block"
                            | "minecraft:diamond_block"
                            | "minecraft:emerald_block"
                            | "minecraft:netherite_block"
                    ) {
                        complete = false;
                        break 'layer;
                    }
                }
            }
            if !complete {
                break;
            }
            levels = tier;
        }
        levels
    }

    /// 打开信标窗口（窗口 30 / 菜单类型 10），刷新金字塔层级并下发状态。
    pub fn open_beacon_for(
        &self,
        uuid: &Uuid,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
    ) -> ReplyFrames {
        let Some(dimension) = dimension::normalize(dimension) else {
            return Vec::new();
        };
        let mut entity = match self.block_entity(&dimension, x, y, z) {
            Some(entity) if entity.entity_type == block_entities::TYPE_BEACON => entity,
            _ => BlockEntity::beacon(x, y, z),
        };
        let mut state = entity.beacon_state();
        state.levels = self.beacon_levels_at(&dimension, x, y, z);
        if state.levels == 0 {
            state.primary = None;
            state.secondary = None;
        } else if state.levels < beacon::SECONDARY_LEVEL {
            state.secondary = None;
        }
        let payment = entity.items(self.registry).into_iter().next().unwrap_or_default();
        entity.set_beacon_state(&state, &payment, self.registry);
        self.active_beacon
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(*uuid, (dimension.clone(), x, y, z));
        let _ = self.set_block_entity(&dimension, entity);
        let mut out = beacon::beacon_open_frames();
        let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(player) = players.get(uuid) {
            out.push(beacon::beacon_content_frame(&payment, &player.inventory));
        }
        out.extend(beacon::beacon_data_frames(&state));
        out
    }

    /// 信标窗口点击（0 支付物品、1..36 玩家背包）。
    fn handle_beacon_click_for(
        &self,
        uuid: &Uuid,
        slot: i16,
        button: u8,
        input: i32,
    ) -> ReplyFrames {
        let active = self
            .active_beacon
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(uuid)
            .cloned();
        let Some((dimension, x, y, z)) = active else {
            return Vec::new();
        };
        let Some(mut entity) = self.block_entity(&dimension, x, y, z) else {
            return Vec::new();
        };
        let state = entity.beacon_state();
        let mut payment = entity.items(self.registry).into_iter().next().unwrap_or_default();
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        if input == 1 {
            if slot == 0 {
                let stack = std::mem::replace(&mut payment, ItemStack::empty());
                payment = quick_move_into(&mut session.inventory.slots, stack);
            } else {
                let inv_index = match slot {
                    1..=27 => Some((slot - 1) as usize + 9),
                    28..=36 => Some((slot - 28) as usize),
                    _ => None,
                };
                if let Some(index) = inv_index {
                    let stack = std::mem::replace(
                        &mut session.inventory.slots[index],
                        ItemStack::empty(),
                    );
                    let leftover = if beacon::is_payment_stack(&stack)
                        && (payment.is_empty()
                            || (payment.item == stack.item
                                && payment.count < crate::player::MAX_STACK))
                    {
                        quick_move_into(std::slice::from_mut(&mut payment), stack)
                    } else {
                        stack
                    };
                    session.inventory.slots[index] = leftover;
                }
            }
        } else if slot == 0 {
            let cursor = &session.inventory.cursor;
            let cursor_ok = cursor.is_empty() || beacon::is_payment_stack(cursor);
            if cursor_ok {
                apply_furnace_slot_click(
                    &mut payment,
                    &mut session.inventory.cursor,
                    button == 1,
                );
            }
        } else {
            let inv_index = match slot {
                1..=27 => Some((slot - 1) as usize + 9),
                28..=36 => Some((slot - 28) as usize),
                _ => None,
            };
            if let Some(index) = inv_index {
                let creative = session.game_mode.is_creative();
                let menu_slot = inventory_to_menu_slot(index);
                let _ = session.inventory.click(menu_slot, (button as i8) & 1, 0, creative);
            }
        }
        let content_frame = beacon::beacon_content_frame(&payment, &session.inventory);
        let data_frames = beacon::beacon_data_frames(&state);
        let cursor_frame = set_cursor_item_payload(&session.inventory.cursor);
        drop(players);
        entity.set_beacon_state(&state, &payment, self.registry);
        let mut out = self.set_block_entity(&dimension, entity);
        out.push(content_frame);
        out.extend(data_frames);
        out.push((PACKET_SET_CURSOR_ITEM, cursor_frame));
        out
    }

    /// `ServerboundSetBeaconPacket`：optional primary + optional secondary（各 bool + VarInt 效果 ID）。
    fn handle_set_beacon_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let active = self
            .active_beacon
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(uuid)
            .cloned();
        let Some((dimension, x, y, z)) = active else {
            return Vec::new();
        };
        let mut idx = 0;
        let Some(has_primary) = read_u8(payload, &mut idx) else {
            return Vec::new();
        };
        let primary = if has_primary != 0 {
            read_varint(payload, &mut idx)
        } else {
            Some(-1)
        };
        let Some(has_secondary) = read_u8(payload, &mut idx) else {
            return Vec::new();
        };
        let secondary = if has_secondary != 0 {
            read_varint(payload, &mut idx)
        } else {
            Some(-1)
        };
        let (Some(primary), Some(secondary)) = (primary, secondary) else {
            return Vec::new();
        };
        let Some(mut entity) = self.block_entity(&dimension, x, y, z) else {
            return Vec::new();
        };
        let mut state = entity.beacon_state();
        if state.levels <= 0 {
            return Vec::new();
        }
        state.primary = (primary >= 0 && beacon::effect_allowed(primary)).then_some(primary);
        state.secondary = (state.levels >= beacon::SECONDARY_LEVEL
            && secondary >= 0
            && beacon::effect_allowed(secondary)
            && state.primary != Some(secondary))
        .then_some(secondary);
        let mut payment = entity.items(self.registry).into_iter().next().unwrap_or_default();
        if !beacon::is_payment_stack(&payment) || state.primary.is_none() {
            state.primary = None;
            state.secondary = None;
        } else {
            payment.count -= 1;
            if payment.count <= 0 {
                payment = ItemStack::empty();
            }
        }
        entity.set_beacon_state(&state, &payment, self.registry);
        let mut out = self.set_block_entity(&dimension, entity);
        let content_frame = {
            let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            players
                .get(uuid)
                .map(|session| beacon::beacon_content_frame(&payment, &session.inventory))
        };
        if let Some(frame) = content_frame {
            out.push(frame);
        }
        out.extend(beacon::beacon_data_frames(&state));

        // 对范围内同维度玩家应用信标效果。
        let mut targets: Vec<(Uuid, bool)> = Vec::new();
        let (cx, cz) = (x as f64 + 0.5, z as f64 + 0.5);
        let radius = beacon::range(state.levels);
        {
            let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            for (player_uuid, session) in players.iter() {
                if session.dimension != dimension || session.survival.dead {
                    continue;
                }
                let dx = session.position.0 - cx;
                let dz = session.position.2 - cz;
                if dx * dx + dz * dz <= radius * radius {
                    targets.push((*player_uuid, player_uuid == uuid));
                }
            }
        }
        for (target, is_actor) in targets {
            let mut effects = Vec::new();
            if let Some(primary) = state.primary {
                let amplifier = i32::from(state.secondary == Some(primary));
                effects.push((primary, amplifier));
            }
            if let Some(secondary) = state.secondary {
                effects.push((secondary, 0));
            }
            for (effect_id, amplifier) in effects {
                let frames = self.apply_effect(
                    &target,
                    effect_id as u32,
                    amplifier,
                    beacon::EFFECT_DURATION_TICKS,
                );
                if is_actor {
                    out.extend(frames);
                } else {
                    self.deliver_to_player(uuid, &target, &frames, &mut out);
                }
            }
        }
        out
    }

    /// 打开末影箱窗口（窗口 29 / `generic_9x3`，读取玩家个人末影箱 27 格）。
    pub fn open_ender_chest_for(&self, uuid: &Uuid) -> ReplyFrames {
        let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = players.get(uuid) else {
            return Vec::new();
        };
        self.active_ender_chest
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(*uuid);
        let mut out = containers::ender_chest_open_frames();
        out.push((
            PACKET_CONTAINER_SET_CONTENT,
            containers::ender_chest_content_payload(&session.ender_chest, &session.inventory),
        ));
        out
    }

    /// 末影箱窗口点击（0..26 末影箱、27..62 玩家背包）。
    fn handle_ender_chest_click_for(
        &self,
        uuid: &Uuid,
        slot: i16,
        button: u8,
        input: i32,
    ) -> ReplyFrames {
        if !self
            .active_ender_chest
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(uuid)
        {
            return Vec::new();
        }
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        let size = containers::ENDER_CHEST_SLOTS;
        if input == 1 {
            if slot >= 0 && (slot as usize) < size {
                let stack = std::mem::replace(
                    &mut session.ender_chest[slot as usize],
                    ItemStack::empty(),
                );
                session.ender_chest[slot as usize] =
                    quick_move_into(&mut session.inventory.slots, stack);
            } else if let Some(index) = containers::container_slot_to_inventory(slot, size) {
                let stack = std::mem::replace(
                    &mut session.inventory.slots[index],
                    ItemStack::empty(),
                );
                session.inventory.slots[index] =
                    quick_move_into(&mut session.ender_chest, stack);
            } else {
                return Vec::new();
            }
        } else if slot >= 0 && (slot as usize) < size {
            apply_furnace_slot_click(
                &mut session.ender_chest[slot as usize],
                &mut session.inventory.cursor,
                button == 1,
            );
        } else if let Some(index) = containers::container_slot_to_inventory(slot, size) {
            let creative = session.game_mode.is_creative();
            let menu_slot = inventory_to_menu_slot(index);
            let _ = session.inventory.click(menu_slot, (button as i8) & 1, 0, creative);
        } else {
            return Vec::new();
        }
        let content = containers::ender_chest_content_payload(&session.ender_chest, &session.inventory);
        let cursor = set_cursor_item_payload(&session.inventory.cursor);
        vec![
            (PACKET_CONTAINER_SET_CONTENT, content),
            (PACKET_SET_CURSOR_ITEM, cursor),
        ]
    }

    /// 打开锻造台窗口（窗口 28 / 菜单类型 22）。
    pub fn open_smithing_for(
        &self,
        uuid: &Uuid,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
    ) -> ReplyFrames {
        let Some(dimension) = dimension::normalize(dimension) else {
            return Vec::new();
        };
        let session = SmithingSession {
            dimension,
            x,
            y,
            z,
            ..SmithingSession::default()
        };
        self.smithing_sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(*uuid, session.clone());
        let mut out = smithing::smithing_open_frames();
        let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(player) = players.get(uuid) {
            out.push(smithing::smithing_content_frame(
                &session,
                &player.inventory,
            ));
        }
        out
    }

    /// 打开砂轮窗口（窗口 27 / 菜单类型 16）。
    pub fn open_grindstone_for(
        &self,
        uuid: &Uuid,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
    ) -> ReplyFrames {
        let Some(dimension) = dimension::normalize(dimension) else {
            return Vec::new();
        };
        let session = GrindstoneSession {
            dimension,
            x,
            y,
            z,
            ..GrindstoneSession::default()
        };
        self.grindstones
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(*uuid, session.clone());
        let mut out = grindstone::grindstone_open_frames();
        let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(player) = players.get(uuid) {
            out.push(grindstone::grindstone_content_frame(
                &session,
                &player.inventory,
            ));
        }
        out
    }

    /// 打开铁砧窗口并建立玩家级会话（左右输入与重命名文本）。
    pub fn open_anvil_for(
        &self,
        uuid: &Uuid,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
    ) -> ReplyFrames {
        let Some(dimension) = dimension::normalize(dimension) else {
            return Vec::new();
        };
        let session = AnvilSession {
            dimension,
            x,
            y,
            z,
            ..AnvilSession::default()
        };
        self.anvils
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(*uuid, session.clone());
        let mut out = anvil::anvil_open_frames();
        let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(player) = players.get(uuid) {
            out.push(anvil::anvil_content_frame(&session, &player.inventory));
        }
        out.push(anvil::anvil_cost_frame(&session));
        out
    }

    /// 打开附魔台窗口：创建会话（物品/青金石槽与三档选项）并下发内容与数据属性。
    pub fn open_enchanting_table_for(
        &self,
        uuid: &Uuid,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
    ) -> ReplyFrames {
        let Some(dimension) = dimension::normalize(dimension) else {
            return Vec::new();
        };
        let seed = (self.seed as u64
            ^ (x as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (y as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
            ^ (z as i64 as u64).wrapping_mul(0x94D0_49BB_1331_11EB)
            ^ (uuid.as_u128() as u64)) as i64;
        let mut session = EnchantingSession::new(dimension, x, y, z, seed);
        session.recompute();
        self.enchanting_sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(*uuid, session.clone());
        let mut out = enchanting::enchanting_open_frames();
        let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(player) = players.get(uuid) {
            out.push(enchanting::enchanting_content_frame(
                &session,
                &player.inventory,
            ));
            out.extend(enchanting::enchanting_data_frames(&session));
        }
        out
    }

    /// 打开酿造台窗口并绑定方块实体坐标。
    pub fn open_brewing_for(
        &self,
        uuid: &Uuid,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
    ) -> ReplyFrames {
        let Some(dimension) = dimension::normalize(dimension) else {
            return Vec::new();
        };
        self.active_brewing
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(*uuid, (dimension.clone(), x, y, z));
        let mut out = brewing::brewing_open_frames();
        if let Some(entity) = self.block_entity(&dimension, x, y, z) {
            let state = entity.brewing_state(self.registry);
            let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(player) = players.get(uuid) {
                out.push(brewing::brewing_content_frame(&state, &player.inventory));
            }
            out.extend(brewing::brewing_data_frames(&state));
        }
        out
    }

    /// 打开方块容器（箱子/木桶/潜影盒）窗口并绑定方块实体坐标。
    pub fn open_container_for(
        &self,
        uuid: &Uuid,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
    ) -> ReplyFrames {
        let Some(dimension) = dimension::normalize(dimension) else {
            return Vec::new();
        };
        let Some(entity) = self.block_entity(&dimension, x, y, z) else {
            return Vec::new();
        };
        if !containers::is_container_block_entity(&entity) {
            return Vec::new();
        }
        let size = entity.container_size();
        if size == 0 || size % 9 != 0 {
            return Vec::new();
        }
        let items = entity.items(self.registry);
        self.active_container
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(*uuid, (dimension.clone(), x, y, z));
        let mut out =
            containers::container_open_frames(containers::container_title(&entity), size);
        let inventory = self
            .players
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(uuid)
            .map(|session| session.inventory.clone());
        if let Some(inventory) = inventory {
            out.push((
                PACKET_CONTAINER_SET_CONTENT,
                containers::container_content_payload(&items, &inventory),
            ));
        }
        out
    }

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

    /// 指定维度出生点地面高度。
    pub fn spawn_y_in(&self, dimension: &str, x: i32, z: i32) -> i32 {
        let mut surface = MIN_Y + 1;
        for y in (MIN_Y..MIN_Y + 384).rev() {
            if self
                .get_block_in(dimension, x, y, z)
                .is_some_and(|state| state != AIR_STATE_ID as u32)
            {
                surface = y + 1;
                break;
            }
        }
        surface
    }

    /// 按切比雪夫距离由近及远枚举以 `(cx, cz)` 为中心的方形视距区块。
    fn surrounding(cx: i32, cz: i32, radius: i32) -> Vec<(i32, i32)> {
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
    fn cached_chunk_frames(
        &self,
        dimension: &str,
        coords: &[(i32, i32)],
    ) -> (ReplyFrames, Vec<(i32, i32)>) {
        let entries: Vec<(i32, i32, Arc<ChunkData>)> = coords
            .iter()
            .filter_map(|&coord| {
                self.chunk_arc(dimension, coord.0, coord.1)
                    .map(|chunk| (coord.0, coord.1, chunk))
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

    fn join_tail_frames(&self, snap: &SpawnSnapshot, spawn_y: i32) -> ReplyFrames {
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

    fn spawn_frames_with(
        &self,
        uuid: &Uuid,
        username: &str,
        emit_dimension_respawn: bool,
        emit_join: bool,
    ) -> ReplyFrames {
        let mut frames = ReplyFrames::new();
        frames.push((
            PACKET_SET_CHUNK_CACHE_RADIUS,
            set_chunk_cache_radius_payload(self.view_radius),
        ));
        let (fresh_unpositioned, dimension) = {
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(session) = players.get_mut(uuid) {
                if !username.is_empty() {
                    session.username = username.to_string();
                }
                (false, session.dimension.clone())
            } else {
                let mut session = PlayerSession::new(username, self.registry);
                let loaded = match &self.save_dir {
                    Some(save) => load_player_data(save, uuid, self.registry, &mut session),
                    None => false,
                };
                session.username = username.to_string();
                let dimension = session.dimension.clone();
                players.insert(*uuid, session);
                let mut slots = self
                    .player_tick_slots
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                claim_player_slot(&mut slots, uuid);
                (!loaded, dimension)
            }
        };
        let spawn_y = self.spawn_y_in(&dimension, 8, 8);
        let snap = {
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            let session = players.get_mut(uuid).expect("session inserted");
            if fresh_unpositioned {
                session.position = (8.5, spawn_y as f64, 8.5);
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
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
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
        // 客户端 respawn 会清空实体表，因此入服/切维度/重生均补发当前维度已有实体。
        frames.extend(self.entity_spawn_frames_in(&snap.dimension));
        if emit_join {
            // 兴趣管理：仅交换同维度 64 格追踪范围内的玩家实体（多玩家时避免 O(N²) 全网广播）。
            let (other_ids, targets) = {
                let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                if !players.contains_key(uuid) {
                    (Vec::new(), Vec::new())
                } else {
                let self_session = &players[uuid];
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
                let others = players
                    .iter()
                    .filter(|(id, s)| {
                        *id != uuid && in_range(s) && !hidden.contains(id)
                    })
                    .map(|(id, _)| *id)
                    .collect();
                let targets = players
                    .iter()
                    .filter(|(id, s)| *id != uuid && in_range(s))
                    .map(|(id, _)| *id)
                    .collect();
                (others, targets)
                }
            };
            for other in other_ids {
                frames.extend(self.player_spawn_entity_frames(&other));
            }
            let self_frames = self.player_spawn_entity_frames(uuid);
            if !self_frames.is_empty() {
                let mut map = self.broadcasts.lock().unwrap_or_else(|e| e.into_inner());
                for target in targets {
                    map.entry(target)
                        .or_default()
                        .push_back(self_frames.clone());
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
    fn player_entity_id(&self, uuid: &Uuid) -> i32 {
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
    fn player_spawn_entity_frames(&self, uuid: &Uuid) -> ReplyFrames {
        let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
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
                player_info_latency_payload(&bytes, name, 0),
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

    /// 玩家当前维度已有受管实体的 `add_entity` + `set_entity_data` 帧。
    fn entity_spawn_frames_in(&self, dimension: &str) -> ReplyFrames {
        let entities = self
            .entities
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut frames = ReplyFrames::new();
        for record in entities.values().filter(|e| e.dimension == dimension) {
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
        let natural = self.natural_mobs.snapshot_all();
        for mob in natural
            .into_iter()
            .filter(|mob| mob.dimension == dimension)
        {
            frames.extend(mob.spawn_frames());
        }
        for drop in self
            .dropped_items
            .snapshot()
            .into_iter()
            .filter(|item| item.dimension == dimension)
        {
            frames.extend(drop.spawn_frames());
        }
        for proj in self
            .projectiles
            .snapshot()
            .into_iter()
            .filter(|p| p.dimension == dimension)
        {
            frames.extend(proj.spawn_frames());
        }
        for orb in self
            .xp_orbs
            .snapshot()
            .into_iter()
            .filter(|o| o.dimension == dimension)
        {
            frames.extend(orb.spawn_frames());
        }
        frames
    }

    /// 玩家当前维度键；未进入世界返回 `None`。
    pub fn dimension_of(&self, uuid: &Uuid) -> Option<String> {
        self.players
            .lock()
            .unwrap_or_else(|e| e.into_inner())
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
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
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
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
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
        frames.extend(self.spawn_frames_with(uuid, &username, false, false));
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
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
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

    /// 取出后台已生成（nil UUID 玩家）的区块并批量下发。
    pub fn poll_ready(&self) -> ReplyFrames {
        self.poll_ready_for(&Uuid::nil())
    }

    /// 取出指定玩家后台已生成的区块并批量下发；过滤已离开视距/已切换维度的区块。
    pub fn poll_ready_for(&self, uuid: &Uuid) -> ReplyFrames {
        let (center, dimension) = {
            let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            match players.get(uuid) {
                Some(session) => (session.center, session.dimension.clone()),
                None => return Vec::new(),
            }
        };
        let target: HashSet<(i32, i32)> =
            Self::surrounding(center.0, center.1, self.view_radius)
                .into_iter()
                .collect();
        let mut mine = {
            let mut ready = self.ready.lock().unwrap_or_else(|e| e.into_inner());
            ready.remove(uuid).unwrap_or_default()
        };
        mine.retain(|(ready_dimension, _, _)| ready_dimension == &dimension);

        let mut chunk_frames = ReplyFrames::new();
        let mut mine_payload_coords = Vec::new();
        let mut missing = Vec::new();
        {
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            let Some(session) = players.get_mut(uuid) else {
                return Vec::new();
            };
            for (_, coord, payload) in mine {
                if target.contains(&coord) && session.sent.insert(coord) {
                    chunk_frames.push((PACKET_LEVEL_CHUNK_WITH_LIGHT, payload));
                    mine_payload_coords.push(coord);
                }
            }
            // 并行区块 worker 下 ready 到达时刻可能早于玩家中心更新；
            // 未下发且未排队的视距区块重新入队，由后台 worker 编码（不阻塞 tick 线程）。
            for &coord in &target {
                if !session.sent.contains(&coord) {
                    missing.push(coord);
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
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let async_stream = players.len() > 32;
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
        for (x, z) in unload {
            out.push((PACKET_FORGET_LEVEL_CHUNK, forget_level_chunk_payload(x, z)));
            session.sent.remove(&(x, z));
            self.remove_unsent_chunk(&dimension, x, z);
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
        session.center = (cx, cz);
        let still_needed: Vec<(i32, i32)> = if async_stream {
            load
        } else {
            load.into_iter()
                .filter(|coord| !session.sent.contains(coord))
                .collect()
        };
        drop(players);
        self.enqueue_for(uuid, &dimension, &still_needed);
        out
    }

    /// 处理 779 入站帧（nil UUID 玩家）；返回需要立即发出的 779 权威出站帧。
    pub fn handle_inbound(&self, frame: &BytesMut) -> ReplyFrames {
        self.handle_inbound_for(&Uuid::nil(), frame)
    }

    /// 处理指定玩家的 779 入站帧。
    pub fn handle_inbound_for(&self, uuid: &Uuid, frame: &BytesMut) -> ReplyFrames {
        let Some((id, payload)) = split_inbound(frame) else {
            return Vec::new();
        };
        match id {
            SERVERBOUND_MOVE_PLAYER_POS | SERVERBOUND_MOVE_PLAYER_POS_ROT => {
                self.handle_move_player_for(uuid, id, payload)
            }
            SERVERBOUND_MOVE_PLAYER_ROT => self.handle_move_rot_for(uuid, payload),
            SERVERBOUND_MOVE_PLAYER_STATUS_ONLY => self.handle_move_status_for(uuid, payload),
            SERVERBOUND_PLAYER_ACTION => self.handle_player_action_for(uuid, payload),
            SERVERBOUND_USE_ITEM_ON => self.handle_use_item_on_for(uuid, payload),
            SERVERBOUND_USE_ITEM => self.handle_use_item_for(uuid, payload),
            SERVERBOUND_SET_CARRIED_ITEM => self.handle_set_carried_item_for(uuid, payload),
            SERVERBOUND_CONTAINER_CLICK => self.handle_container_click_for(uuid, payload),
            SERVERBOUND_CONTAINER_CLOSE => self.handle_container_close_for(uuid, payload),
            SERVERBOUND_CONTAINER_BUTTON_CLICK => {
                self.handle_container_button_click_for(uuid, payload)
            }
            SERVERBOUND_RENAME_ITEM => self.handle_rename_item_for(uuid, payload),
            SERVERBOUND_SIGN_UPDATE => self.handle_sign_update_for(uuid, payload),
            SERVERBOUND_SET_BEACON => self.handle_set_beacon_for(uuid, payload),
            SERVERBOUND_ATTACK => self.handle_attack_for(uuid, payload),
            SERVERBOUND_INTERACT => self.handle_interact_for(uuid, payload),
            SERVERBOUND_SET_CREATIVE_MODE_SLOT => {
                self.handle_set_creative_mode_slot_for(uuid, payload)
            }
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
    fn handle_command_suggestion_for(&self, _uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(transaction_id) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(text) = read_string(payload, &mut idx) else {
            return Vec::new();
        };
        let players: Vec<String> = {
            let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            players
                .values()
                .map(|session| {
                    if session.username.is_empty() {
                        "Player".to_string()
                    } else {
                        session.username.clone()
                    }
                })
                .collect()
        };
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

    /// 入站 779 `custom_payload`：解析 `(channel, data)` 后在锁外派发 `PluginMessage` 事件。
    fn handle_custom_payload_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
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
        let buckets = {
            let slots = self
                .player_tick_slots
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            owned_tick_buckets(&slots, uuid)
        };
        let mut frames = self.poll_ready_for(uuid);
        frames.extend(self.tick_furnaces_for_bucket(tick, Some(buckets.clone())));
        frames.extend(self.tick_hoppers_for_bucket(tick, Some(buckets.clone())));
        frames.extend(self.tick_brewing_for_bucket(tick, Some(buckets.clone())));
        frames.extend(self.tick_world_border_for(tick));
        frames.extend(self.tick_weather_for(uuid, tick));
        frames.extend(self.tick_fires_for_bucket(uuid, tick, Some(buckets.clone())));
        frames.extend(self.tick_natural_spawns_for(uuid, tick));
        frames.extend(self.tick_natural_mob_ai_for(uuid, tick, Some(buckets.clone())));
        frames.extend(self.tick_dropped_items_for(uuid, tick));
        frames.extend(self.tick_projectiles_for(uuid, tick));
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
        if tick.is_multiple_of(20) {
            self.flush_dirty_chunks();
        }
        if let Ok(mut map) = self.broadcasts.lock()
            && let Some(queue) = map.get_mut(uuid) {
                while let Some(batch) = queue.pop_front() {
                    frames.extend(batch);
                }
            }
        let mut broadcast_batch: ReplyFrames = Vec::new();
        let mut break_outcomes: Vec<BreakOutcome> = Vec::new();
        let mut death_event: Option<ExternalEvent> = None;
        let block_dimension: Option<String>;
        {
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            let Some(session) = players.get_mut(uuid) else {
                return frames;
            };
            let dimension = session.dimension.clone();
            block_dimension = Some(dimension.clone());
            if session.game_mode.is_survival_like() {
                if !session.survival.dead {
                    let (natural_regeneration, peaceful, damage_multiplier) = {
                        let rules = self.rules_snapshot();
                        (
                            rules.natural_regeneration,
                            rules.is_peaceful(),
                            rules.damage_multiplier(),
                        )
                    };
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
                        && dig.can_finish(Instant::now()) {
                            session.pending_dig = None;
                            if self.player_can_break(
                                &dimension,
                                dig.position.0,
                                dig.position.1,
                                dig.position.2,
                            )
                                && let Some(current) = self.get_block_in(
                                    &dimension,
                                    dig.position.0,
                                    dig.position.1,
                                    dig.position.2,
                                )
                                    && current != AIR_STATE_ID as u32 && current == dig.state_id {
                                        let before = frames.len();
                                        break_outcomes.push(self.apply_break(
                                            uuid,
                                            session,
                                            dig.position.0,
                                            dig.position.1,
                                            dig.position.2,
                                            current,
                                            &mut frames,
                                        ));
                                        broadcast_batch.extend(frames[before..].iter().cloned());
                                    }
                        }
            }
            if let Some(save) = &self.save_dir
                && tick.is_multiple_of(100) {
                    let _ = save_player_data(save, uuid, self.registry, session);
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
            let daylight = self
                .rules
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .do_daylight_cycle;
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
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            players.remove(uuid)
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
        if let Ok(mut map) = self.broadcasts.lock() {
            map.remove(uuid);
        }
        if let Ok(mut active) = self.active_menu.lock() {
            active.remove(uuid);
        }
        if let Ok(mut active) = self.active_container.lock() {
            active.remove(uuid);
        }
        if let Ok(mut effects) = self.player_effects.lock() {
            effects.remove(uuid);
        }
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

    fn broadcast_except(&self, actor: &Uuid, frames: &[(&'static str, Vec<u8>)]) {
        self.broadcast_except_in(actor, None, frames);
    }

    /// 广播给其他玩家；`dimension = Some(d)` 时只发给同维度玩家（方块更新），
    /// `None` 时发给所有在线玩家（聊天）。
    fn broadcast_except_in(
        &self,
        actor: &Uuid,
        dimension: Option<&str>,
        frames: &[(&'static str, Vec<u8>)],
    ) {
        if frames.is_empty() {
            return;
        }
        let targets: Vec<Uuid> = {
            let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            players
                .iter()
                .filter(|(u, session)| {
                    *u != actor
                        && dimension.is_none_or(|dim| session.dimension == dim)
                })
                .map(|(u, _)| *u)
                .collect()
        };
        if targets.is_empty() {
            return;
        }
        let mut map = self.broadcasts.lock().unwrap_or_else(|e| e.into_inner());
        for target in targets {
            let queue = map.entry(target).or_default();
            queue.push_back(frames.to_vec());
        }
    }

    /// 把帧投递给同维度玩家：actor 若在该维度则直接追加到 `out`，其余玩家入广播队列。
    fn deliver_frames_in_dimension(
        &self,
        actor: &Uuid,
        dimension: &str,
        frames: &ReplyFrames,
        out: &mut ReplyFrames,
    ) {
        if frames.is_empty() {
            return;
        }
        let (actor_in_dim, targets) = {
            let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            let actor_in_dim = players
                .get(actor)
                .is_some_and(|session| session.dimension == dimension);
            let targets: Vec<Uuid> = players
                .iter()
                .filter(|(u, session)| **u != *actor && session.dimension == dimension)
                .map(|(u, _)| *u)
                .collect();
            (actor_in_dim, targets)
        };
        if actor_in_dim {
            out.extend(frames.iter().cloned());
        }
        if targets.is_empty() {
            return;
        }
        let mut map = self.broadcasts.lock().unwrap_or_else(|e| e.into_inner());
        for target in targets {
            map.entry(target)
                .or_default()
                .push_back(frames.to_vec());
        }
    }

    /// 把帧定向投递给单个在线玩家；目标为 `actor` 时直接追加到 `out`。
    fn deliver_to_player(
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
            .players
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(target);
        if online
            && let Ok(mut map) = self.broadcasts.lock() {
                map.entry(*target)
                    .or_default()
                    .push_back(frames.to_vec());
            }
    }

    /// 把 `custom_payload` 帧投递给指定 `viewer`（UUID 字符串）；未解析成功时退化为广播。
    fn deliver_plugin_message(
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
        let targets: Vec<Uuid> = {
            let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            players.keys().copied().collect()
        };
        if targets.contains(actor) {
            out.extend(frames.iter().cloned());
        }
        let others: Vec<Uuid> = targets.into_iter().filter(|u| u != actor).collect();
        if others.is_empty() {
            return;
        }
        let mut map = self.broadcasts.lock().unwrap_or_else(|e| e.into_inner());
        for target in others {
            map.entry(target)
                .or_default()
                .push_back(frames.to_vec());
        }
    }

    fn prepare_survival_sync(
        &self,
        uuid: &Uuid,
        session: &mut PlayerSession,
    ) -> (ReplyFrames, Option<ExternalEvent>) {
        let mut out = Vec::new();
        let mut death_event = None;
        if session.survival.dead && !session.death_notified {
            session.death_notified = true;
            let keep_inventory = self
                .rules
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .keep_inventory;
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
            let message = format!("{name} died");
            out.push((
                PACKET_PLAYER_COMBAT_KILL,
                player_combat_kill_payload(1, &message),
            ));
            Self::system_msg(&mut out, &format!("{name} died"));
            out.push((
                PACKET_GAME_EVENT,
                game_event_payload(3, session.game_mode.as_u8() as f32),
            ));
            if external_bridge::has_sink() {
                death_event = Some(ExternalEvent::PlayerDeath {
                    player: self.external_player_snapshot(uuid, session),
                    cause: "unknown".to_string(),
                });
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

    fn inventory_frames(inventory: &Inventory) -> ReplyFrames {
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

    /// 在释放 `players` 锁之后派发死亡事件，并将插件动作落地到当前玩家帧。
    fn apply_death_event(
        &self,
        uuid: &Uuid,
        event: Option<ExternalEvent>,
        out: &mut ReplyFrames,
    ) {
        if let Some(event) = event
            && external_bridge::has_sink() {
                let actions = external_bridge::dispatch(event);
                out.extend(self.apply_external_actions(uuid, actions));
            }
    }

    /// 从已持有的 `PlayerSession` 构造外部玩家快照（避免重入 `players` 锁）。
    fn external_player_snapshot(&self, uuid: &Uuid, session: &PlayerSession) -> ExternalPlayer {
        ExternalPlayer {
            uuid: uuid.to_string(),
            username: session.username.clone(),
            entity_id: self.player_entity_id(uuid),
            dimension: session.dimension.clone(),
            language: "zh-CN".to_string(),
            game_mode: session.game_mode.as_u8() as i32,
            x: session.position.0,
            y: session.position.1,
            z: session.position.2,
            yaw: session.yaw,
            pitch: session.pitch,
            on_ground: self
                .on_ground
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(uuid)
                .copied()
                .unwrap_or(false),
        }
    }

    fn block_break_event(
        &self,
        uuid: &Uuid,
        session: &PlayerSession,
        x: i32,
        y: i32,
        z: i32,
        state_id: u32,
    ) -> Option<ExternalEvent> {
        if !external_bridge::has_sink() {
            return None;
        }
        let block_name = self
            .registry
            .block_state_name(state_id)
            .unwrap_or("minecraft:stone")
            .to_string();
        Some(ExternalEvent::BlockBreak {
            player: self.external_player_snapshot(uuid, session),
            x,
            y,
            z,
            block_state: state_id,
            block_name,
        })
    }

    fn dispatch_block_break_events(
        &self,
        uuid: &Uuid,
        events: Vec<ExternalEvent>,
        out: &mut ReplyFrames,
    ) {
        for event in events {
            if external_bridge::has_sink() {
                let actions = external_bridge::dispatch(event);
                out.extend(self.apply_external_actions(uuid, actions));
            }
        }
    }

    /// 破坏方块第一阶段（持 `players` 锁）：更新区块、写入方块更新帧，并收集待派发事件。
    /// 返回 `BreakOutcome`，由调用者在释放锁后调用 [`PlayWorld::finish_break`] 完成派发与掉落结算。
    fn apply_break(
        &self,
        uuid: &Uuid,
        session: &mut PlayerSession,
        x: i32,
        y: i32,
        z: i32,
        state_id: u32,
        out: &mut ReplyFrames,
    ) -> BreakOutcome {
        let dimension = session.dimension.clone();
        let mut block_break_event = None;
        let mut tool_worn = false;
        if self
            .set_block_in(&dimension, x, y, z, AIR_STATE_ID as u32)
            .is_some()
        {
            out.push((
                PACKET_BLOCK_UPDATE,
                block_update_payload((x, y, z), AIR_STATE_ID as u32),
            ));
            block_break_event = self.block_break_event(uuid, session, x, y, z, state_id);
            tool_worn = durability::wear_selected_tool(self.registry, session);
        }
        if tool_worn {
            out.push((
                PACKET_CONTAINER_SET_CONTENT,
                container_set_content_payload(&session.inventory.slots),
            ));
        }
        let default_drop_item = if session.game_mode.is_survival_like() {
            drop_item_for_block_state(self.registry, state_id)
        } else {
            None
        };
        let drops_event = if session.game_mode.is_survival_like() && external_bridge::has_sink() {
            self.block_drops_event(uuid, session, x, y, z, state_id, default_drop_item)
        } else {
            None
        };
        BreakOutcome {
            block_break_event,
            drops_event,
            default_drop_item,
        }
    }

    /// 破坏方块第二阶段（不持 `players` 锁）：派发 `BlockBreak`/`BlockDrops`，
    /// 应用插件掉落并同步背包帧。无外部桥接时完全保持内置掉落行为。
    fn finish_break(&self, uuid: &Uuid, outcome: BreakOutcome, out: &mut ReplyFrames) {
        if let Some(event) = outcome.block_break_event {
            self.dispatch_block_break_events(uuid, vec![event], out);
        }
        let mut drops = outcome.default_drop_item.map(|item| vec![(item, 1)]);
        let mut has_plugin_result = false;
        let mut cancel = false;
        let mut plugin_drops: Vec<(u32, i32)> = Vec::new();
        if let Some(event) = outcome.drops_event {
            let actions = external_bridge::dispatch(event);
            for action in actions {
                if let ExternalAction::BlockDropsResult {
                    cancel: replace,
                    items,
                    ..
                } = action
                {
                    has_plugin_result = true;
                    // 对齐 v4 `BlockDropResponse.replace`：true 替换内置掉落，false 追加。
                    if replace {
                        cancel = true;
                        plugin_drops.clear();
                    }
                    for item in items {
                        let count = item.count.min(64);
                        if count <= 0 {
                            continue;
                        }
                        if let Some(id) =
                            resolve_external_drop_item(self.registry, &item.item_name, item.item_id)
                        {
                            plugin_drops.push((id, count));
                        } else {
                            log::warn!(
                                "[qexed_play_world] unknown plugin block drop item: {}",
                                item.item_name
                            );
                        }
                    }
                }
            }
        }
        if has_plugin_result {
            let mut resolved = if cancel {
                Vec::new()
            } else {
                drops.take().unwrap_or_default()
            };
            resolved.extend(plugin_drops);
            drops = Some(resolved);
        }
        let Some(drops) = drops.filter(|drops| !drops.is_empty()) else {
            return;
        };
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = players.get_mut(uuid) else {
            return;
        };
        if !session.game_mode.is_survival_like() {
            return;
        }
        let mut changed = false;
        for (item, count) in drops {
            if session.inventory.add_item(item, count) < count {
                changed = true;
            }
        }
        if changed {
            out.push((
                PACKET_CONTAINER_SET_CONTENT,
                container_set_content_payload(&session.inventory.slots),
            ));
        }
    }

    /// 生存 START_DESTROY_BLOCK 的实际落地：按插件修正后的所需时长建立/结算挖掘。
    fn apply_start_destroy(
        &self,
        uuid: &Uuid,
        session: &mut PlayerSession,
        x: i32,
        y: i32,
        z: i32,
        state_id: u32,
        now: Instant,
        required: Duration,
        out: &mut ReplyFrames,
        block_broadcast: &mut ReplyFrames,
        break_outcome: &mut Option<BreakOutcome>,
    ) {
        let dig = PendingDig::with_required((x, y, z), state_id, now, required);
        if dig.can_finish(now) {
            session.pending_dig = None;
            let before = out.len();
            *break_outcome = Some(self.apply_break(uuid, session, x, y, z, state_id, out));
            block_broadcast.extend(out[before..].iter().cloned());
        } else {
            session.pending_dig = Some(dig);
        }
    }

    fn mining_speed_event(
        &self,
        uuid: &Uuid,
        session: &PlayerSession,
        x: i32,
        y: i32,
        z: i32,
        state_id: u32,
        block_name: &str,
        hardness: f32,
    ) -> ExternalEvent {
        let held = session.inventory.selected_stack();
        ExternalEvent::MiningSpeed {
            player: self.external_player_snapshot(uuid, session),
            dimension: session.dimension.clone(),
            x,
            y,
            z,
            block_state: state_id,
            block_name: block_name.to_string(),
            tool_item: self
                .registry
                .item(held.item)
                .map(|info| info.name.to_string())
                .unwrap_or_default(),
            tool_count: held.count,
            tool_item_id: (held.item != 0).then_some(held.item as i32),
            hardness,
            speed: 1.0,
        }
    }

    fn block_drops_event(
        &self,
        uuid: &Uuid,
        session: &PlayerSession,
        x: i32,
        y: i32,
        z: i32,
        state_id: u32,
        default_drop_item: Option<u32>,
    ) -> Option<ExternalEvent> {
        let held = session.inventory.selected_stack();
        let block_name = self
            .registry
            .block_state_name(state_id)
            .unwrap_or("minecraft:stone")
            .to_string();
        Some(ExternalEvent::BlockDrops {
            player: self.external_player_snapshot(uuid, session),
            dimension: session.dimension.clone(),
            x,
            y,
            z,
            block_state: state_id,
            block_name,
            tool_item: self
                .registry
                .item(held.item)
                .map(|info| info.name.to_string())
                .unwrap_or_default(),
            tool_count: held.count,
            tool_item_id: (held.item != 0).then_some(held.item as i32),
            default_item: default_drop_item
                .and_then(|id| self.registry.item(id))
                .map(|info| info.name.to_string())
                .unwrap_or_default(),
            default_item_id: default_drop_item.map(|id| id as i32),
        })
    }

    /// `ServerboundMovePlayerPacket$Pos` / `$PosRot`：3×f64 BE 坐标 + 可选 2×f32 + flags。
    fn handle_move_player_for(&self, uuid: &Uuid, id: i32, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(x) = read_f64_be(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(y) = read_f64_be(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(z) = read_f64_be(payload, &mut idx) else {
            return Vec::new();
        };
        if !x.is_finite() || !y.is_finite() || !z.is_finite() {
            return Vec::new();
        }
        let (yaw, pitch) = if id == SERVERBOUND_MOVE_PLAYER_POS_ROT {
            let yaw = read_f32_be(payload, &mut idx);
            let pitch = read_f32_be(payload, &mut idx);
            (yaw, pitch)
        } else {
            (None, None)
        };
        let flags = read_u8(payload, &mut idx).unwrap_or(0);
        let on_ground = flags & 0x01 != 0;
        if let Ok(mut ground) = self.on_ground.lock() {
            ground.insert(*uuid, on_ground);
        }
        let cx = match i32::try_from((x.floor() as i64).div_euclid(16)) {
            Ok(v) => v,
            Err(_) => return Vec::new(),
        };
        let cz = match i32::try_from((z.floor() as i64).div_euclid(16)) {
            Ok(v) => v,
            Err(_) => return Vec::new(),
        };
        let mut out = ReplyFrames::new();
        let previous: ExternalPose;
        let mut death_event = None;
        {
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            let Some(session) = players.get_mut(uuid) else {
                return Vec::new();
            };
            previous = ExternalPose {
                x: session.position.0,
                y: session.position.1,
                z: session.position.2,
                yaw: session.yaw,
                pitch: session.pitch,
                on_ground,
            };
            let moved_horizontal = (x - session.position.0).hypot(z - session.position.2);
            let prev_y = session.position.1;
            session.position = (x, y, z);
            if let Some(yaw) = yaw
                && yaw.is_finite() {
                    session.yaw = yaw;
                }
            if let Some(pitch) = pitch
                && pitch.is_finite() {
                    session.pitch = pitch;
                }
            if session.game_mode.is_survival_like() && !session.survival.dead {
                let (fall_damage, multiplier) = {
                    let rules = self.rules_snapshot();
                    (rules.fall_damage, rules.damage_multiplier())
                };
                let climbing = self.player_on_ladder(&session.dimension, &session.position);
                if climbing {
                    session.survival.fall_start_y = None;
                    session.survival.exhaust_for_move(
                        moved_horizontal + (y - prev_y).max(0.0),
                        false,
                    );
                } else {
                    session.survival.exhaust_for_move(moved_horizontal, false);
                }
                let grounded = on_ground || climbing;
                if let Some(damage) = session.survival.on_move(y, grounded)
                    && fall_damage
                    && multiplier > 0.0
                {
                    session.survival.damage(damage * multiplier);
                }
                let (sync, death) = self.prepare_survival_sync(uuid, session);
                out.extend(sync);
                death_event = death;
            }
        }
        self.apply_death_event(uuid, death_event, &mut out);
        out.extend(self.update_center_for(uuid, cx, cz));
        if external_bridge::has_sink()
            && let Some(player) = self.external_player(uuid)
        {
            let block_name = self
                .get_block_cached(&player.dimension, player.x.floor() as i32, player.y.floor() as i32, player.z.floor() as i32)
                .and_then(|state| self.registry.block_state_name(state).map(str::to_string))
                .unwrap_or_default();
            let actions = external_bridge::dispatch(ExternalEvent::PlayerMove {
                player,
                previous,
                block_name,
            });
            out.extend(self.apply_external_actions(uuid, actions));
        }
        if on_ground {
            self.dispatch_block_step_for(uuid, &mut out);
        }
        out
    }

    /// 玩家是否附着梯子/藤蔓（用于攀爬免摔落伤害）。
    fn player_on_ladder(&self, dimension: &str, position: &(f64, f64, f64)) -> bool {
        let bx = position.0.floor() as i32;
        let by = position.1.floor() as i32;
        let bz = position.2.floor() as i32;
        let check = |x: i32, y: i32, z: i32| {
            self.get_block_cached(dimension, x, y, z)
                .and_then(|id| self.registry.block_state_name(id))
                .is_some_and(|name| {
                    let base = name.split('[').next().unwrap_or(name);
                    base == "minecraft:ladder" || base == "minecraft:vine"
                })
        };
        [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)]
            .iter()
            .any(|(dx, dz)| check(bx + dx, by, bz + dz) || check(bx + dx, by + 1, bz + dz))
    }

    /// 脚下方块位置变化时派发 `BlockStep`（对齐 v4 `stepped_plugin_block`）。
    fn dispatch_block_step_for(&self, uuid: &Uuid, out: &mut ReplyFrames) {
        let (dimension, px, py, pz) = {
            let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            let Some(session) = players.get(uuid) else {
                return;
            };
            (
                session.dimension.clone(),
                session.position.0,
                session.position.1,
                session.position.2,
            )
        };
        let sx = px.floor() as i32;
        let sy = (py - 0.0001).floor() as i32;
        let sz = pz.floor() as i32;
        let step = self
            .get_block_cached(&dimension, sx, sy, sz)
            .filter(|&state| state != AIR_STATE_ID as u32)
            .map(|state| (dimension.clone(), sx, sy, sz, state));
        let should_dispatch = {
            let mut last = self.last_step.lock().unwrap_or_else(|e| e.into_inner());
            let next_key = step.as_ref().map(|(dim, x, y, z, _)| {
                (dim.clone(), *x, *y, *z)
            });
            let previous = last.insert(*uuid, next_key.clone());
            if let Some(Some((ref dim, x, y, z))) = previous
                && next_key.as_ref() != Some(&(dim.clone(), x, y, z))
            {
                // 离开压力板：若没有其他玩家站在同一坐标，则复位为未通电。
                let occupied = {
                    let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                    players.iter().any(|(other, session)| {
                        *other != *uuid
                            && session.dimension == *dim
                            && (session.position.0.floor() as i32,
                                (session.position.1 - 0.0001).floor() as i32,
                                session.position.2.floor() as i32) == (x, y, z)
                    })
                };
                if !occupied
                    && let Some(state) = self.get_block_in(dim, x, y, z)
                    && let Some(name) = self.registry.block_state_name(state)
                {
                    let (base, props) = redstone::parse_state_name(name);
                    if base.ends_with("_pressure_plate") && props.get("powered") == Some(&"true")
                        && let Some(off) = redstone::set_bool_prop(self.registry, name, "powered", false)
                    {
                        self.set_block_in(dim, x, y, z, off);
                        out.push((
                            PACKET_BLOCK_UPDATE,
                            block_update_payload((x, y, z), off),
                        ));
                        self.enqueue_redstone(dim, x, y, z);
                    }
                }
            }
            next_key.is_some()
                && previous.as_ref().is_none_or(|prev| prev.as_ref() != next_key.as_ref())
        };
        if !should_dispatch {
            return;
        }
        let Some((_, sx, sy, sz, state)) = step else {
            return;
        };
        let block_name = self
            .registry
            .block_state_name(state)
            .unwrap_or_default()
            .to_string();
        // 踩上压力板：置 powered=true 并触发红石传播（无外部桥接时同样生效）。
        let (base, props) = redstone::parse_state_name(&block_name);
        if base.ends_with("_pressure_plate") && props.get("powered") == Some(&"false")
            && let Some(pressed) = redstone::set_bool_prop(self.registry, &block_name, "powered", true)
        {
            self.set_block_in(&dimension, sx, sy, sz, pressed);
            out.push((
                PACKET_BLOCK_UPDATE,
                block_update_payload((sx, sy, sz), pressed),
            ));
            self.enqueue_redstone(&dimension, sx, sy, sz);
        }
        if let Some(player) = self.external_player(uuid) {
            let actions = external_bridge::dispatch(ExternalEvent::BlockStep {
                player,
                x: sx,
                y: sy,
                z: sz,
                block_state: state,
                block_name,
            });
            out.extend(self.apply_external_actions(uuid, actions));
        }
    }

    /// `ServerboundMovePlayerPacket$Rot`：yaw f32 + pitch f32 + flags。
    fn handle_move_rot_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(yaw) = read_f32_be(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(pitch) = read_f32_be(payload, &mut idx) else {
            return Vec::new();
        };
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(session) = players.get_mut(uuid) {
            if yaw.is_finite() {
                session.yaw = yaw;
            }
            if pitch.is_finite() {
                session.pitch = pitch;
            }
        }
        Vec::new()
    }

    /// `ServerboundMovePlayerPacket$StatusOnly`：flags 字节。
    fn handle_move_status_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        if let Some(&flags) = payload.first()
            && let Ok(mut ground) = self.on_ground.lock() {
                ground.insert(*uuid, flags & 0x01 != 0);
            }
        Vec::new()
    }

    /// `ServerboundPlayerActionPacket`：
    /// `action:VarInt + pos:i64 + direction:u8 + sequence:VarInt`。
    fn handle_player_action_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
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
        let now = Instant::now();
        let mut out = ReplyFrames::new();
        let mut block_broadcast: ReplyFrames = Vec::new();
        let mut block_break_events: Vec<ExternalEvent> = Vec::new();
        let mut break_outcome: Option<BreakOutcome> = None;
        // 生存 START_DESTROY_BLOCK 需要在释放 players 锁后派发 MiningSpeed；
        // 收集查询并暂缓 PendingDig 计算，避免持锁跨进程调用。
        let mut mining_request: Option<(ExternalEvent, u32, f32)> = None;

        let dimension: String;
        {
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            let Some(session) = players.get_mut(uuid) else {
                return Vec::new();
            };
            dimension = session.dimension.clone();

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
                            && prev != AIR_STATE_ID as u32 {
                                let name = self
                                    .registry
                                    .block_state_name(prev)
                                    .unwrap_or("minecraft:stone");
                                let hardness = block_hardness(name);
                                if hardness.is_finite() {
                                    if external_bridge::has_sink() {
                                        mining_request = Some((
                                            self.mining_speed_event(
                                                uuid, session, x, y, z, prev, name, hardness,
                                            ),
                                            prev,
                                            hardness,
                                        ));
                                    } else {
                                        let speed = durability::dig_speed(
                                            self.registry,
                                            &session.inventory.selected_stack(),
                                            name,
                                        );
                                        self.apply_start_destroy(
                                            uuid,
                                            session,
                                            x,
                                            y,
                                            z,
                                            prev,
                                            now,
                                            required_dig_duration(hardness, speed),
                                            &mut out,
                                            &mut block_broadcast,
                                            &mut break_outcome,
                                        );
                                    }
                                } else {
                                    session.pending_dig = None;
                                }
                            }
                        out.push((
                            PACKET_BLOCK_CHANGED_ACK,
                            block_changed_ack_payload(sequence),
                        ));
                    } else if session.game_mode.is_creative() {
                        if let Some(prev) = self.get_block_in(&dimension, x, y, z)
                            && prev != AIR_STATE_ID as u32
                                && self
                                    .set_block_in(&dimension, x, y, z, AIR_STATE_ID as u32)
                                    .is_some()
                            {
                                out.push((
                                    PACKET_BLOCK_UPDATE,
                                    block_update_payload((x, y, z), AIR_STATE_ID as u32),
                                ));
                                if let Some(event) =
                                    self.block_break_event(uuid, session, x, y, z, prev)
                                {
                                    block_break_events.push(event);
                                }
                            }
                        out.push((
                            PACKET_BLOCK_CHANGED_ACK,
                            block_changed_ack_payload(sequence),
                        ));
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
                                && self
                                    .set_block_in(&dimension, x, y, z, AIR_STATE_ID as u32)
                                    .is_some()
                            {
                                out.push((
                                    PACKET_BLOCK_UPDATE,
                                    block_update_payload((x, y, z), AIR_STATE_ID as u32),
                                ));
                                if let Some(event) =
                                    self.block_break_event(uuid, session, x, y, z, prev)
                                {
                                    block_break_events.push(event);
                                }
                            }
                        out.push((
                            PACKET_BLOCK_CHANGED_ACK,
                            block_changed_ack_payload(sequence),
                        ));
                    } else if session.game_mode.is_survival_like() && !session.survival.dead {
                        let pending = session.pending_dig.take();
                        if let Some(dig) = pending
                            && dig.position == (x, y, z) && dig.can_finish(now)
                                && let Some(current) = self.get_block_in(&dimension, x, y, z)
                                    && current != AIR_STATE_ID as u32 && current == dig.state_id {
                                        let before = out.len();
                                        break_outcome = Some(self.apply_break(
                                            uuid, session, x, y, z, current, &mut out,
                                        ));
                                        block_broadcast.extend(out[before..].iter().cloned());
                                    }
                        out.push((
                            PACKET_BLOCK_CHANGED_ACK,
                            block_changed_ack_payload(sequence),
                        ));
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
                        let yaw_rad = (session.yaw as f64).to_radians();
                        let entity_id = self.dropped_items.allocate_id();
                        let drop = drops::DroppedItem {
                            entity_id,
                            uuid: DropStore::stable_uuid(entity_id),
                            dimension: dimension.clone(),
                            stack: thrown,
                            x: session.position.0 + yaw_rad.sin() * 0.6,
                            y: session.position.1 + 1.2,
                            z: session.position.2 - yaw_rad.cos() * 0.6,
                            age_ticks: 0,
                            on_ground: false,
                        };
                        let spawn = drop.spawn_frames();
                        out.extend(spawn.iter().cloned());
                        block_broadcast.extend(spawn);
                        self.dropped_items.insert(drop);
                    }
                }
                _ => {}
            }
        }
        // 锁外派发 MiningSpeed 并按结果落地 PendingDig；无结果时回退原硬度公式。
        if let Some((event, prev_state, hardness)) = mining_request {
            let speed = external_bridge::dispatch(event).into_iter().find_map(|action| {
                match action {
                    ExternalAction::MiningSpeedResult { speed }
                        if speed.is_finite() && speed > 0.0 =>
                    {
                        Some(speed)
                    }
                    _ => None,
                }
            });
            let required = required_dig_duration(hardness, speed);
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(session) = players.get_mut(uuid)
                && session.game_mode.is_survival_like()
                    && !session.survival.dead
                    && self.get_block_in(&dimension, x, y, z) == Some(prev_state)
                {
                    self.apply_start_destroy(
                        uuid,
                        session,
                        x,
                        y,
                        z,
                        prev_state,
                        Instant::now(),
                        required,
                        &mut out,
                        &mut block_broadcast,
                        &mut break_outcome,
                    );
                }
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
    fn handle_use_item_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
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
        let mut out = ReplyFrames::new();
        let mut potion_effects: Vec<(u32, i32, i32)> = Vec::new();
        let mut clear_effects = false;
        {
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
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
                let effects = brewing::potion_effects(potion);
                if effects.is_empty() {
                    return Vec::new();
                }
                let mut updated = stack;
                updated.count -= 1;
                if updated.count <= 0 {
                    updated = ItemStack::empty();
                }
                session.inventory.set(slot_index, updated);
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
                } else {
                if session.survival.food < crate::player::MAX_FOOD
                    && let Some((nutrition, saturation)) = food::food_properties(item.name)
                {
                    let mut updated = stack;
                    updated.count -= 1;
                    if updated.count <= 0 {
                        updated = ItemStack::empty();
                    }
                    session.inventory.set(slot_index, updated);
                    session.survival.food =
                        (session.survival.food + nutrition).min(crate::player::MAX_FOOD);
                    session.survival.saturation = (session.survival.saturation + saturation)
                        .clamp(0.0, session.survival.food as f32);
                    out.push((
                        PACKET_BLOCK_CHANGED_ACK,
                        block_changed_ack_payload(sequence),
                    ));
                    out.extend(Self::inventory_frames(&session.inventory));
                    let (sync, _) = self.prepare_survival_sync(uuid, session);
                    out.extend(sync);
                    for effect in food::food_effects(item.name) {
                        if let Some(effect_id) = effects::effect_id(effect.effect) {
                            potion_effects.push((
                                effect_id,
                                effect.amplifier,
                                effect.duration_ticks,
                            ));
                        }
                    }
                }
                }
            }
        }
        // 弓/弩/雪球/鸡蛋/末影珍珠：按客户端 yaw/pitch 发射投射物。
        let launched = (|| -> Option<ReplyFrames> {
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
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
        if clear_effects {
            out.extend(self.clear_effects(uuid));
        }
        for (effect_id, amplifier, duration) in potion_effects {
            out.extend(self.apply_effect(uuid, effect_id, amplifier, duration));
        }
        out
    }

    /// 水桶/岩浆桶放置与收集、打火石点火；返回 `None` 表示未处理，继续默认放置流程。
    fn apply_bucket_or_flint_for(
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
        enum Action {
            Place(u32, Option<&'static str>),
            Collect(u32, Option<&'static str>),
            Ignite(u32, bool),
        }
        let (action, slot_index) = {
            let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            let session = players.get(uuid)?;
            if session.survival.dead {
                return None;
            }
            let stack = session.inventory.selected_stack();
            let item_name = self.registry.item(stack.item)?.name;
            let survival = session.game_mode == GameMode::Survival;
            let slot_index = session.inventory.selected_index();
            let action = if let Some(kind) = tools::bucket_place_fluid(item_name)
                && fluid::is_replaceable(&target_name, kind)
                && self.player_can_place(dimension, target.0, target.1, target.2)
            {
                let state_id = fluid::fluid_state_id(self.registry, kind, 0)?;
                Action::Place(state_id, survival.then_some("minecraft:bucket"))
            } else if tools::is_empty_bucket(item_name)
                && let Some((kind, 0)) = fluid::fluid_at(&clicked_name)
                && self.player_can_break(dimension, clicked.0, clicked.1, clicked.2)
            {
                let bucket_name = match kind {
                    fluid::FluidKind::Water => "minecraft:water_bucket",
                    fluid::FluidKind::Lava => "minecraft:lava_bucket",
                };
                Action::Collect(u32::from(AIR_STATE_ID), survival.then_some(bucket_name))
            } else if item_name == "minecraft:flint_and_steel"
                && clicked_base == "minecraft:tnt"
                && self.player_can_place(dimension, clicked.0, clicked.1, clicked.2)
            {
                Action::Ignite(
                    self.registry
                        .block_state_id(explosions::TNT_UNSTABLE_STATE)?,
                    survival,
                )
            } else if item_name == "minecraft:flint_and_steel"
                && target_name == "minecraft:air"
                && tools::is_ignitable_support(&clicked_name)
                && self.player_can_place(dimension, target.0, target.1, target.2)
            {
                Action::Ignite(self.registry.block_state_id(tools::FIRE_STATE)?, survival)
            } else {
                return None;
            };
            (action, slot_index)
        };
        let (pos, state_id, ignited_tnt) = match &action {
            Action::Place(state, _) | Action::Ignite(state, _) => (
                if matches!(action, Action::Ignite(_, _) if clicked_base == "minecraft:tnt") {
                    clicked
                } else {
                    target
                },
                *state,
                matches!(action, Action::Ignite(_, _) if clicked_base == "minecraft:tnt"),
            ),
            Action::Collect(state, _) => (clicked, *state, false),
        };
        self.set_block_in(dimension, pos.0, pos.1, pos.2, state_id)?;
        if ignited_tnt {
            self.tnt_fuses
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(
                    (dimension.to_string(), pos.0, pos.1, pos.2),
                    explosions::FUSE_TICKS,
                );
        }
        let updated_stack = {
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            let session = players.get_mut(uuid)?;
            match &action {
                Action::Place(_, Some(name)) | Action::Collect(_, Some(name)) => {
                    if let Some(item_id) = self.registry.item_id(name) {
                        let mut stack = session.inventory.selected_stack();
                        stack.item = item_id;
                        session.inventory.set(slot_index, stack);
                        Some(session.inventory.selected_stack())
                    } else {
                        None
                    }
                }
                Action::Ignite(_, wear) => {
                    if *wear {
                        durability::wear_selected_tool(self.registry, session);
                        Some(session.inventory.selected_stack())
                    } else {
                        None
                    }
                }
                _ => None,
            }
        };
        let mut out = ReplyFrames::new();
        out.push((PACKET_BLOCK_UPDATE, block_update_payload(pos, state_id)));
        out.push((
            PACKET_BLOCK_CHANGED_ACK,
            block_changed_ack_payload(sequence),
        ));
        if let Some(stack) = updated_stack {
            out.push((
                PACKET_CONTAINER_SET_SLOT,
                container_set_slot_payload(inventory_to_menu_slot(slot_index), &stack),
            ));
        }
        self.broadcast_except_in(
            uuid,
            Some(dimension),
            &[(PACKET_BLOCK_UPDATE, block_update_payload(pos, state_id))],
        );
        Some(out)
    }

    fn handle_use_item_on_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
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
        for _ in 0..3 {
            if read_f32_be(payload, &mut idx).is_none() {
                return Vec::new();
            }
        }
        if read_u8(payload, &mut idx).is_none() || read_u8(payload, &mut idx).is_none() {
            return Vec::new();
        }
        let Some(sequence) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        let (x, y, z) = unpack_block_pos(packed);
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

        // 右键方块交互：工作台/熔炉/容器窗口优先打开，不触发放置。
        let dimension = {
            let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            let Some(session) = players.get(uuid) else {
                return Vec::new();
            };
            session.dimension.clone()
        };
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
        if let Some(mut open_frames) = self.toggle_openable_for(&dimension, x, y, z) {
            open_frames.push((
                PACKET_BLOCK_CHANGED_ACK,
                block_changed_ack_payload(sequence),
            ));
            return open_frames;
        }
        // 右键拉杆/按钮：切换输入信号并触发红石传播。
        if let Some(mut redstone_frames) = self.toggle_redstone_input(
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

        // 水桶/岩浆桶放置与收集、打火石点火。
        if let Some(frames) =
            self.apply_bucket_or_flint_for(uuid, &dimension, (x, y, z), (tx, ty, tz), sequence)
        {
            return frames;
        }

        // 骨粉催熟：右键作物且主手为骨粉时优先于方块放置。
        if random_ticks::crop_max_age(&base_block).is_some() {
            let uses_bone_meal = {
                let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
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

        let mut out = ReplyFrames::new();
        let mut block_broadcast: ReplyFrames = Vec::new();
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        let dimension = session.dimension.clone();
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
        let can_place = !session.survival.dead
            && matches!(session.game_mode, GameMode::Creative | GameMode::Survival);
        if can_place {
            let stack = session.inventory.selected_stack();
            let state_id = if stack.is_empty() {
                None
            } else {
                self.registry
                    .item(stack.item)
                    .and_then(|info| u32::try_from(info.block_state_id).ok())
            };
            if let Some(state_id) = state_id
                && self.get_block_in(&dimension, tx, ty, tz) == Some(AIR_STATE_ID as u32)
                    && self
                        .set_block_in(&dimension, tx, ty, tz, state_id)
                        .is_some()
                {
                    out.push((
                        PACKET_BLOCK_UPDATE,
                        block_update_payload((tx, ty, tz), state_id),
                    ));
                    block_broadcast.push((
                        PACKET_BLOCK_UPDATE,
                        block_update_payload((tx, ty, tz), state_id),
                    ));
                    if session.game_mode == GameMode::Survival {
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
        out.push((
            PACKET_BLOCK_CHANGED_ACK,
            block_changed_ack_payload(sequence),
        ));
        drop(players);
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

    /// `ServerboundSetCarriedItemPacket`：slot i16 BE。
    fn handle_set_carried_item_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(slot) = read_i16_be(payload, &mut idx) else {
            return Vec::new();
        };
        if !(0..9).contains(&slot) {
            return Vec::new();
        }
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        session.inventory.selected = slot as u8;
        vec![(PACKET_SET_HELD_SLOT, set_held_slot_payload(slot as u8))]
    }

    /// `ServerboundContainerClickPacket`：只解析到 `input`（其后预测槽位与 carried 忽略）。
    fn handle_container_click_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(container_id) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        if !(container_id == 0
            || container_id == menu_window_id()
            || container_id == CRAFTING_TABLE_WINDOW_ID
            || container_id == FURNACE_WINDOW_ID
            || container_id == ANVIL_WINDOW_ID
            || container_id == ENCHANTING_WINDOW_ID
            || container_id == GRINDSTONE_WINDOW_ID
            || container_id == SMITHING_WINDOW_ID
            || container_id == BREWING_WINDOW_ID
            || container_id == ENDER_CHEST_WINDOW_ID
            || container_id == BEACON_WINDOW_ID
            || container_id == CONTAINER_WINDOW_ID)
        {
            return Vec::new();
        }
        let Some(_state_id) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(slot) = read_i16_be(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(button) = read_u8(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(input) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        if container_id == menu_window_id() {
            return self.handle_menu_click_for(uuid, slot, button);
        }
        if container_id == CRAFTING_TABLE_WINDOW_ID {
            return self.handle_crafting_table_click_for(uuid, slot, button, input);
        }
        if container_id == FURNACE_WINDOW_ID {
            return self.handle_furnace_click_for(uuid, slot, button, input);
        }
        if container_id == ANVIL_WINDOW_ID {
            return self.handle_anvil_click_for(uuid, slot, button, input);
        }
        if container_id == ENCHANTING_WINDOW_ID {
            return self.handle_enchanting_click_for(uuid, slot, button, input);
        }
        if container_id == GRINDSTONE_WINDOW_ID {
            return self.handle_grindstone_click_for(uuid, slot, button, input);
        }
        if container_id == SMITHING_WINDOW_ID {
            return self.handle_smithing_click_for(uuid, slot, button, input);
        }
        if container_id == BREWING_WINDOW_ID {
            return self.handle_brewing_click_for(uuid, slot, button, input);
        }
        if container_id == ENDER_CHEST_WINDOW_ID {
            return self.handle_ender_chest_click_for(uuid, slot, button, input);
        }
        if container_id == BEACON_WINDOW_ID {
            return self.handle_beacon_click_for(uuid, slot, button, input);
        }
        if container_id == CONTAINER_WINDOW_ID {
            return self.handle_block_container_click_for(uuid, slot, button, input);
        }
        if (0..=4).contains(&slot) {
            return self.handle_inventory_crafting_click_for(uuid, slot, button, input);
        }
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        let creative = session.game_mode.is_creative();
        if !session.inventory.click(slot, button as i8, input, creative) {
            return Vec::new();
        }
        let mut out = Self::inventory_frames(&session.inventory);
        drop(players);
        if external_bridge::has_sink()
            && let Some(player) = self.external_player(uuid) {
                let actions = external_bridge::dispatch(ExternalEvent::ContainerClick {
                    player,
                    slot,
                    button: button as i8,
                });
                out.extend(self.apply_external_actions(uuid, actions));
            }
        out
    }

    fn hooks_allow_craft(&self, uuid: &Uuid, grid: &CraftingGrid) -> bool {
        let hooks = self.gameplay_hooks();
        let Some(allow) = hooks.craft_item.as_ref() else {
            return true;
        };
        allow(CraftItemContext {
            player: *uuid,
            recipe_id: grid.recipe_id.unwrap_or_default().to_string(),
            result: grid.result.clone(),
            ingredients: grid
                .slots
                .iter()
                .filter(|slot| !slot.is_empty())
                .cloned()
                .collect(),
        })
    }

    /// 玩家背包 46 槽窗口内 0..=4 的 2×2 合成交互。
    fn handle_inventory_crafting_click_for(
        &self,
        uuid: &Uuid,
        slot: i16,
        button: u8,
        input: i32,
    ) -> ReplyFrames {
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        {
            let mut grids = self.crafting_grids.lock().unwrap_or_else(|e| e.into_inner());
            let (grid, _) = grids
                .entry(*uuid)
                .or_insert_with(|| (CraftingGrid::new(2, 2), CraftingGrid::new(3, 3)));
            match slot {
                0 => {
                    if self.hooks_allow_craft(uuid, grid) {
                        if input == 1 {
                            let _ = grid.take_result_batch(&mut session.inventory, 64);
                        } else {
                            let _ = grid.take_result(&mut session.inventory);
                        }
                    }
                }
                1..=4 => apply_grid_cursor_click(
                    grid,
                    (slot - 1) as usize,
                    &mut session.inventory.cursor,
                    button == 1,
                ),
                _ => {}
            }
            vec![
                (
                    PACKET_CONTAINER_SET_CONTENT,
                    crafting::inventory_crafting_content_payload(grid, &session.inventory),
                ),
                (
                    PACKET_SET_CURSOR_ITEM,
                    set_cursor_item_payload(&session.inventory.cursor),
                ),
            ]
        }
    }

    /// 3×3 工作台窗口点击（0 结果、1..9 网格、10..45 玩家背包）。
    fn handle_crafting_table_click_for(
        &self,
        uuid: &Uuid,
        slot: i16,
        button: u8,
        input: i32,
    ) -> ReplyFrames {
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        {
            let mut grids = self.crafting_grids.lock().unwrap_or_else(|e| e.into_inner());
            let (_, grid) = grids
                .entry(*uuid)
                .or_insert_with(|| (CraftingGrid::new(2, 2), CraftingGrid::new(3, 3)));
            match slot {
                0 => {
                    if self.hooks_allow_craft(uuid, grid) {
                        if input == 1 {
                            let _ = grid.take_result_batch(&mut session.inventory, 64);
                        } else {
                            let _ = grid.take_result(&mut session.inventory);
                        }
                    }
                }
                1..=9 => apply_grid_cursor_click(
                    grid,
                    (slot - 1) as usize,
                    &mut session.inventory.cursor,
                    button == 1,
                ),
                _ => {
                    if let Some(index) = table_slot_to_inventory(slot) {
                        let creative = session.game_mode.is_creative();
                        let menu_slot = inventory_to_menu_slot(index);
                        let _ = session.inventory.click(menu_slot, button as i8, input, creative);
                    }
                }
            }
            vec![
                (
                    PACKET_CONTAINER_SET_CONTENT,
                    table_crafting_content_payload(grid, &session.inventory),
                ),
                (
                    PACKET_SET_CURSOR_ITEM,
                    set_cursor_item_payload(&session.inventory.cursor),
                ),
            ]
        }
    }

    /// 方块容器窗口点击（`0..size` 容器格，随后 27 主背包 + 9 快捷栏）。
    fn handle_block_container_click_for(
        &self,
        uuid: &Uuid,
        slot: i16,
        button: u8,
        input: i32,
    ) -> ReplyFrames {
        let Some((dimension, x, y, z)) = self
            .active_container
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(uuid)
            .cloned()
        else {
            return Vec::new();
        };
        let Some(mut entity) = self.block_entity(&dimension, x, y, z) else {
            return Vec::new();
        };
        if !containers::is_container_block_entity(&entity) {
            return Vec::new();
        }
        let size = entity.container_size();
        let mut items = entity.items(self.registry);
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        if input == 1 {
            // Shift 点击：容器 ↔ 玩家背包整组转移。
            if slot >= 0 && (slot as usize) < size {
                let stack = std::mem::replace(&mut items[slot as usize], ItemStack::empty());
                let leftover = quick_move_into(&mut session.inventory.slots, stack);
                items[slot as usize] = leftover;
            } else if let Some(index) = containers::container_slot_to_inventory(slot, size) {
                let stack = std::mem::replace(
                    &mut session.inventory.slots[index],
                    ItemStack::empty(),
                );
                let leftover = quick_move_into(&mut items, stack);
                session.inventory.slots[index] = leftover;
            } else {
                return Vec::new();
            }
        } else if slot >= 0 && (slot as usize) < size {
            apply_furnace_slot_click(
                &mut items[slot as usize],
                &mut session.inventory.cursor,
                button == 1,
            );
        } else if let Some(index) = containers::container_slot_to_inventory(slot, size) {
            let creative = session.game_mode.is_creative();
            let menu_slot = inventory_to_menu_slot(index);
            let _ = session.inventory.click(menu_slot, (button as i8) & 1, 0, creative);
        } else {
            return Vec::new();
        }
        let content = containers::container_content_payload(&items, &session.inventory);
        let cursor = set_cursor_item_payload(&session.inventory.cursor);
        drop(players);
        entity.set_items(&items, self.registry);
        let _ = self.set_block_entity(&dimension, entity);
        vec![
            (PACKET_CONTAINER_SET_CONTENT, content),
            (PACKET_SET_CURSOR_ITEM, cursor),
        ]
    }

    /// 熔炉窗口点击（0 输入、1 燃料、2 产物、3..38 玩家背包）。
    fn handle_furnace_click_for(
        &self,
        uuid: &Uuid,
        slot: i16,
        button: u8,
        input: i32,
    ) -> ReplyFrames {
        let active = self
            .active_furnace
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(uuid)
            .cloned();
        let Some((dimension, x, y, z)) = active else {
            return Vec::new();
        };
        let Some(entity) = self.block_entity(&dimension, x, y, z) else {
            return Vec::new();
        };
        let mut state = entity.furnace_state(self.registry);
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        let cursor = &mut session.inventory.cursor;
        let mut xp_frames = ReplyFrames::new();
        if input == 1 {
            // Shift 点击：槽位 ↔ 玩家背包。
            match slot {
                0..=2 => {
                    let target = match slot {
                        0 => &mut state.input,
                        1 => &mut state.fuel,
                        _ => &mut state.output,
                    };
                    let stack = std::mem::replace(target, ItemStack::empty());
                    *target = quick_move_into(&mut session.inventory.slots, stack);
                }
                _ => {
                    let inv_index = match slot {
                        3..=29 => Some((slot - 3) as usize + 9),
                        30..=38 => Some((slot - 30) as usize),
                        _ => None,
                    };
                    if let Some(index) = inv_index {
                        let stack = std::mem::replace(
                            &mut session.inventory.slots[index],
                            ItemStack::empty(),
                        );
                        let kind = furnace::FurnaceKind::from_entity_type(entity.entity_type);
                        let smeltable = furnace::recipe_for_input(stack.item)
                            .is_some_and(|recipe| kind.allows(recipe.input));
                        let fuel = furnace::fuel_ticks(&stack) > 0;
                        let input_fits = state.input.is_empty()
                            || (state.input.item == stack.item
                                && state.input.count < crate::player::MAX_STACK);
                        let fuel_fits = state.fuel.is_empty()
                            || (state.fuel.item == stack.item
                                && state.fuel.count < crate::player::MAX_STACK);
                        let leftover = if smeltable && input_fits {
                            quick_move_into(std::slice::from_mut(&mut state.input), stack)
                        } else if fuel && fuel_fits {
                            quick_move_into(std::slice::from_mut(&mut state.fuel), stack)
                        } else {
                            stack
                        };
                        session.inventory.slots[index] = leftover;
                    }
                }
            }
        } else {
        match slot {
            0 | 1 => {
                let target = if slot == 0 {
                    &mut state.input
                } else {
                    &mut state.fuel
                };
                apply_furnace_slot_click(target, cursor, button == 1);
            }
            2 => {
                if !state.output.is_empty() && (cursor.is_empty() || cursor.item == state.output.item) {
                    let take = if button == 1 { 1 } else { state.output.count };
                    let remaining = state.output.count - take;
                    let output_item = state.output.item;
                    cursor.count += take;
                    cursor.name = state.output.name.clone();
                    cursor.lore = state.output.lore.clone();
                    cursor.enchantments = state.output.enchantments.clone();
                    cursor.custom_model_data = state.output.custom_model_data;
                    cursor.damage = state.output.damage;
                    cursor.potion = state.output.potion.clone();
                    cursor.item = state.output.item;
                    state.output = if remaining > 0 {
                        state.output.with_count(remaining)
                    } else {
                        ItemStack::empty()
                    };
                    if session.game_mode.is_survival_like() {
                        let xp = furnace::experience_for_output(output_item);
                        if xp > 0.0 {
                            let gain = (xp * take as f32).round().max(1.0) as i32;
                            let total = session.xp_total.saturating_add(gain);
                            let (progress, level, total) = xp_state_for_total(total);
                            session.xp_progress = progress;
                            session.xp_level = level;
                            session.xp_total = total;
                            session.last_xp_sent = (progress, level, total);
                            xp_frames.push((
                                PACKET_SET_EXPERIENCE,
                                set_experience_payload(progress, level, total),
                            ));
                        }
                    }
                }
            }
            _ => {
                let inv_index = match slot {
                    3..=29 => Some((slot - 3) as usize + 9),
                    30..=38 => Some((slot - 30) as usize),
                    _ => None,
                };
                if let Some(index) = inv_index {
                    let creative = session.game_mode.is_creative();
                    let menu_slot = inventory_to_menu_slot(index);
                    let _ = session.inventory.click(menu_slot, (button as i8) & 1, 0, creative);
                }
            }
        }
        }
        let content_frame = furnace_content_frame(&state, &session.inventory);
        let cursor_frame = set_cursor_item_payload(&session.inventory.cursor);
        drop(players);
        let mut entity = entity;
        entity.set_furnace_state(&state, self.registry);
        let mut out = self.set_block_entity(&dimension, entity);
        out.push(content_frame);
        out.extend(furnace_data_frames(&state));
        out.push((PACKET_SET_CURSOR_ITEM, cursor_frame));
        out.extend(xp_frames);
        out
    }

    /// 铁砧改名包（`minecraft:rename_item`）：更新重命名文本并刷新产物预览。
    fn handle_rename_item_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(name) = read_string(payload, &mut idx) else {
            return Vec::new();
        };
        let session = {
            let mut anvils = self.anvils.lock().unwrap_or_else(|e| e.into_inner());
            let Some(session) = anvils.get_mut(uuid) else {
                return Vec::new();
            };
            session.rename = Some(name);
            session.clone()
        };
        let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(player) = players.get(uuid) else {
            return Vec::new();
        };
        vec![
            anvil::anvil_content_frame(&session, &player.inventory),
            anvil::anvil_cost_frame(&session),
        ]
    }

    /// 告示牌文本提交（`minecraft:sign_update`）：BlockPos + 4 行文本 + 正反面槽位。
    fn handle_sign_update_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(packed) = read_i64_be(payload, &mut idx) else {
            return Vec::new();
        };
        let mut lines: [String; 4] = std::array::from_fn(|_| String::new());
        for line in &mut lines {
            let Some(raw) = read_string(payload, &mut idx) else {
                return Vec::new();
            };
            *line = raw
                .replace(['\r', '\n'], " ")
                .chars()
                .take(384)
                .collect();
        }
        let Some(slot) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        if slot != 1 {
            return Vec::new();
        }
        let dimension = {
            let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            let Some(session) = players.get(uuid) else {
                return Vec::new();
            };
            session.dimension.clone()
        };
        let (x, y, z) = unpack_block_pos(packed);
        let Some(mut entity) = self.block_entity(&dimension, x, y, z) else {
            return Vec::new();
        };
        if !matches!(
            entity.entity_type,
            block_entities::TYPE_SIGN | block_entities::TYPE_HANGING_SIGN
        ) {
            return Vec::new();
        }
        entity.set_sign_lines(lines);
        let frames = self.set_block_entity(&dimension, entity);
        let mut out = ReplyFrames::new();
        self.deliver_frames_in_dimension(uuid, &dimension, &frames, &mut out);
        out
    }

    /// 锻造台窗口点击（0 模板、1 基础、2 附加、3 产物、4..39 玩家背包）。
    fn handle_smithing_click_for(
        &self,
        uuid: &Uuid,
        slot: i16,
        button: u8,
        input: i32,
    ) -> ReplyFrames {
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(player) = players.get_mut(uuid) else {
            return Vec::new();
        };
        let mut sessions = self
            .smithing_sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let Some(session) = sessions.get_mut(uuid) else {
            return Vec::new();
        };
        let inv_index = match slot {
            4..=30 => Some((slot - 4) as usize + 9),
            31..=39 => Some((slot - 31) as usize),
            _ => None,
        };
        if input == 1 {
            if (0..=2).contains(&slot) {
                let target = match slot {
                    0 => &mut session.template,
                    1 => &mut session.base,
                    _ => &mut session.addition,
                };
                let stack = std::mem::replace(target, ItemStack::empty());
                *target = quick_move_into(&mut player.inventory.slots, stack);
            } else if slot == 3 {
                if let Some(result) =
                    smithing::smith(&session.template, &session.base, &session.addition)
                {
                    let leftover = quick_move_into(&mut player.inventory.slots, result);
                    if leftover.is_empty() {
                        for input in [
                            &mut session.template,
                            &mut session.base,
                            &mut session.addition,
                        ] {
                            input.count -= 1;
                            if input.count <= 0 {
                                *input = ItemStack::empty();
                            }
                        }
                    }
                }
            } else if let Some(index) = inv_index {
                let stack = std::mem::replace(
                    &mut player.inventory.slots[index],
                    ItemStack::empty(),
                );
                let leftover = if session.template.is_empty()
                    && self
                        .registry
                        .item(stack.item)
                        .is_some_and(|info| info.name == "minecraft:netherite_upgrade_smithing_template")
                {
                    quick_move_into(std::slice::from_mut(&mut session.template), stack)
                } else if session.base.is_empty() {
                    quick_move_into(std::slice::from_mut(&mut session.base), stack)
                } else if session.addition.is_empty()
                    && self
                        .registry
                        .item(stack.item)
                        .is_some_and(|info| info.name == "minecraft:netherite_ingot")
                {
                    quick_move_into(std::slice::from_mut(&mut session.addition), stack)
                } else {
                    stack
                };
                player.inventory.slots[index] = leftover;
            }
        } else {
        match slot {
            0..=2 => {
                let target = match slot {
                    0 => &mut session.template,
                    1 => &mut session.base,
                    _ => &mut session.addition,
                };
                apply_furnace_slot_click(target, &mut player.inventory.cursor, button == 1);
            }
            3 => {
                if let Some(result) =
                    smithing::smith(&session.template, &session.base, &session.addition)
                {
                    let cursor = &mut player.inventory.cursor;
                    let cursor_fits = cursor.is_empty()
                        || (cursor.item == result.item
                            && cursor.name == result.name
                            && cursor.lore == result.lore
                            && cursor.enchantments == result.enchantments
                            && cursor.custom_model_data == result.custom_model_data
                            && cursor.damage == result.damage
                            && cursor.potion == result.potion
                            && cursor.count < crate::player::MAX_STACK);
                    if cursor_fits {
                        if cursor.is_empty() {
                            *cursor = result;
                        } else {
                            cursor.count += 1;
                        }
                        for input in [
                            &mut session.template,
                            &mut session.base,
                            &mut session.addition,
                        ] {
                            input.count -= 1;
                            if input.count <= 0 {
                                *input = ItemStack::empty();
                            }
                        }
                    }
                }
            }
            _ => {
                if let Some(index) = inv_index {
                    let creative = player.game_mode.is_creative();
                    let menu_slot = inventory_to_menu_slot(index);
                    let _ = player.inventory.click(menu_slot, (button as i8) & 1, 0, creative);
                }
            }
        }
        }
        let content_frame = smithing::smithing_content_frame(session, &player.inventory);
        let cursor_frame = set_cursor_item_payload(&player.inventory.cursor);
        drop(sessions);
        drop(players);
        vec![
            content_frame,
            (PACKET_SET_CURSOR_ITEM, cursor_frame),
        ]
    }

    /// 砂轮窗口点击（0/1 输入、2 产物、3..38 玩家背包）。
    fn handle_grindstone_click_for(
        &self,
        uuid: &Uuid,
        slot: i16,
        button: u8,
        input: i32,
    ) -> ReplyFrames {
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(player) = players.get_mut(uuid) else {
            return Vec::new();
        };
        let mut sessions = self.grindstones.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = sessions.get_mut(uuid) else {
            return Vec::new();
        };
        let mut xp_frames = ReplyFrames::new();
        let inv_index = match slot {
            3..=29 => Some((slot - 3) as usize + 9),
            30..=38 => Some((slot - 30) as usize),
            _ => None,
        };
        if input == 1 {
            if slot == 0 || slot == 1 {
                let target = if slot == 0 {
                    &mut session.left
                } else {
                    &mut session.right
                };
                let stack = std::mem::replace(target, ItemStack::empty());
                *target = quick_move_into(&mut player.inventory.slots, stack);
            } else if slot == 2 {
                if let Some(result) = grindstone::grind(&session.left, &session.right) {
                    let leftover = quick_move_into(&mut player.inventory.slots, result.stack);
                    if leftover.is_empty() {
                        session.left.count -= 1;
                        if session.left.count <= 0 {
                            session.left = ItemStack::empty();
                        }
                        if !session.right.is_empty() {
                            session.right.count -= 1;
                            if session.right.count <= 0 {
                                session.right = ItemStack::empty();
                            }
                        }
                        if player.game_mode.is_survival_like() && result.xp > 0 {
                            let total = player.xp_total.saturating_add(result.xp);
                            let (progress, level, total) = xp_state_for_total(total);
                            player.xp_progress = progress;
                            player.xp_level = level;
                            player.xp_total = total;
                            player.last_xp_sent = (progress, level, total);
                            xp_frames.push((
                                PACKET_SET_EXPERIENCE,
                                set_experience_payload(progress, level, total),
                            ));
                        }
                    }
                }
            } else if let Some(index) = inv_index {
                let stack = std::mem::replace(
                    &mut player.inventory.slots[index],
                    ItemStack::empty(),
                );
                let leftover = if session.left.is_empty() {
                    quick_move_into(std::slice::from_mut(&mut session.left), stack)
                } else if session.right.is_empty()
                    && session.left.item == stack.item
                    && session.left.potion == stack.potion
                {
                    quick_move_into(std::slice::from_mut(&mut session.right), stack)
                } else {
                    stack
                };
                player.inventory.slots[index] = leftover;
            }
        } else {
        match slot {
            0 | 1 => {
                let target = if slot == 0 {
                    &mut session.left
                } else {
                    &mut session.right
                };
                apply_furnace_slot_click(target, &mut player.inventory.cursor, button == 1);
            }
            2 => {
                if let Some(result) = grindstone::grind(&session.left, &session.right) {
                    let cursor = &mut player.inventory.cursor;
                    let cursor_fits = cursor.is_empty()
                        || (cursor.item == result.stack.item
                            && cursor.name == result.stack.name
                            && cursor.lore == result.stack.lore
                            && cursor.enchantments == result.stack.enchantments
                            && cursor.custom_model_data == result.stack.custom_model_data
                            && cursor.damage == result.stack.damage
                            && cursor.potion == result.stack.potion
                            && cursor.count + result.stack.count
                                <= crate::player::MAX_STACK);
                    if cursor_fits {
                        if cursor.is_empty() {
                            *cursor = result.stack.clone();
                        } else {
                            cursor.count += result.stack.count;
                        }
                        session.left.count -= 1;
                        if session.left.count <= 0 {
                            session.left = ItemStack::empty();
                        }
                        if !session.right.is_empty() {
                            session.right.count -= 1;
                            if session.right.count <= 0 {
                                session.right = ItemStack::empty();
                            }
                        }
                        if player.game_mode.is_survival_like() && result.xp > 0 {
                            let total = player.xp_total.saturating_add(result.xp);
                            let (progress, level, total) = xp_state_for_total(total);
                            player.xp_progress = progress;
                            player.xp_level = level;
                            player.xp_total = total;
                            player.last_xp_sent = (progress, level, total);
                            xp_frames.push((
                                PACKET_SET_EXPERIENCE,
                                set_experience_payload(progress, level, total),
                            ));
                        }
                    }
                }
            }
            _ => {
                if let Some(index) = inv_index {
                    let creative = player.game_mode.is_creative();
                    let menu_slot = inventory_to_menu_slot(index);
                    let _ = player.inventory.click(menu_slot, (button as i8) & 1, 0, creative);
                }
            }
        }
        }
        let content_frame = grindstone::grindstone_content_frame(session, &player.inventory);
        let cursor_frame = set_cursor_item_payload(&player.inventory.cursor);
        drop(sessions);
        drop(players);
        let mut out = vec![content_frame];
        out.push((PACKET_SET_CURSOR_ITEM, cursor_frame));
        out.extend(xp_frames);
        out
    }

    /// 铁砧窗口点击（0 左输入、1 右输入、2 产物、3..38 玩家背包）。
    fn handle_anvil_click_for(
        &self,
        uuid: &Uuid,
        slot: i16,
        button: u8,
        input: i32,
    ) -> ReplyFrames {
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(player) = players.get_mut(uuid) else {
            return Vec::new();
        };
        let mut anvils = self.anvils.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = anvils.get_mut(uuid) else {
            return Vec::new();
        };
        let inv_index = match slot {
            3..=29 => Some((slot - 3) as usize + 9),
            30..=38 => Some((slot - 30) as usize),
            _ => None,
        };
        let mut xp_frames = ReplyFrames::new();
        if input == 1 {
            if slot == 0 || slot == 1 {
                let target = if slot == 0 {
                    &mut session.left
                } else {
                    &mut session.right
                };
                let stack = std::mem::replace(target, ItemStack::empty());
                *target = quick_move_into(&mut player.inventory.slots, stack);
            } else if slot == 2 {
                if let Ok(result) = anvil::combine(
                    &session.left,
                    &session.right,
                    session.rename.as_deref(),
                ) {
                    let can_afford = !player.game_mode.is_survival_like()
                        || player.xp_level >= result.cost;
                    let leftover = quick_move_into(&mut player.inventory.slots, result.stack);
                    if can_afford && leftover.is_empty() {
                        session.left = ItemStack::empty();
                        if result.consume_right {
                            session.right.count -= 1;
                            if session.right.count <= 0 {
                                session.right = ItemStack::empty();
                            }
                        }
                        if player.game_mode.is_survival_like() && result.cost > 0 {
                            let new_level = (player.xp_level - result.cost).max(0);
                            let total = xp_total_for_level_progress(
                                new_level,
                                player.xp_progress,
                            );
                            let (progress, level, total) = xp_state_for_total(total);
                            player.xp_progress = progress;
                            player.xp_level = level;
                            player.xp_total = total;
                            player.last_xp_sent = (progress, level, total);
                            xp_frames.push((
                                PACKET_SET_EXPERIENCE,
                                set_experience_payload(progress, level, total),
                            ));
                        }
                    }
                }
            } else if let Some(index) = inv_index {
                let stack = std::mem::replace(
                    &mut player.inventory.slots[index],
                    ItemStack::empty(),
                );
                let leftover = if session.left.is_empty() {
                    quick_move_into(std::slice::from_mut(&mut session.left), stack)
                } else if session.right.is_empty() {
                    quick_move_into(std::slice::from_mut(&mut session.right), stack)
                } else {
                    stack
                };
                player.inventory.slots[index] = leftover;
            }
        } else {
        match slot {
            0 | 1 => {
                let target = if slot == 0 {
                    &mut session.left
                } else {
                    &mut session.right
                };
                apply_furnace_slot_click(target, &mut player.inventory.cursor, button == 1);
            }
            2 => {
                if let Ok(result) = anvil::combine(
                    &session.left,
                    &session.right,
                    session.rename.as_deref(),
                ) {
                    let survival = player.game_mode.is_survival_like();
                    let can_afford = !survival || player.xp_level >= result.cost;
                    let cursor = &mut player.inventory.cursor;
                    let cursor_fits = cursor.is_empty()
                        || (cursor.item == result.stack.item
                            && cursor.name == result.stack.name
                            && cursor.lore == result.stack.lore
                            && cursor.enchantments == result.stack.enchantments
                            && cursor.custom_model_data == result.stack.custom_model_data
                            && cursor.damage == result.stack.damage
                            && cursor.potion == result.stack.potion
                            && cursor.count + result.stack.count
                                <= crate::player::MAX_STACK);
                    if can_afford && cursor_fits {
                        if cursor.is_empty() {
                            *cursor = result.stack.clone();
                        } else {
                            cursor.count += result.stack.count;
                        }
                        session.left = ItemStack::empty();
                        if result.consume_right {
                            session.right.count -= 1;
                            if session.right.count <= 0 {
                                session.right = ItemStack::empty();
                            }
                        }
                        if survival && result.cost > 0 {
                            let new_level = (player.xp_level - result.cost).max(0);
                            let total = xp_total_for_level_progress(
                                new_level,
                                player.xp_progress,
                            );
                            let (progress, level, total) = xp_state_for_total(total);
                            player.xp_progress = progress;
                            player.xp_level = level;
                            player.xp_total = total;
                            player.last_xp_sent = (progress, level, total);
                            xp_frames.push((
                                PACKET_SET_EXPERIENCE,
                                set_experience_payload(progress, level, total),
                            ));
                        }
                    }
                }
            }
            _ => {
                if let Some(index) = inv_index {
                    let creative = player.game_mode.is_creative();
                    let menu_slot = inventory_to_menu_slot(index);
                    let _ = player.inventory.click(menu_slot, (button as i8) & 1, 0, creative);
                }
            }
        }
        }
        let content_frame = anvil::anvil_content_frame(session, &player.inventory);
        let cost_frame = anvil::anvil_cost_frame(session);
        let cursor_frame = set_cursor_item_payload(&player.inventory.cursor);
        drop(anvils);
        drop(players);
        let mut out = vec![content_frame, cost_frame];
        out.push((PACKET_SET_CURSOR_ITEM, cursor_frame));
        out.extend(xp_frames);
        out
    }

    /// 附魔台选项按钮包（`minecraft:container_button_click`）。
    fn handle_container_button_click_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(window_id) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(button) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        if window_id == ENCHANTING_WINDOW_ID {
            return self.handle_enchanting_button_for(uuid, button);
        }
        Vec::new()
    }

    /// 附魔台窗口点击（0 物品、1 青金石、2..37 玩家背包）。
    fn handle_enchanting_click_for(
        &self,
        uuid: &Uuid,
        slot: i16,
        button: u8,
        input: i32,
    ) -> ReplyFrames {
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(player) = players.get_mut(uuid) else {
            return Vec::new();
        };
        let mut sessions = self
            .enchanting_sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let Some(session) = sessions.get_mut(uuid) else {
            return Vec::new();
        };
        let inv_index = match slot {
            2..=28 => Some((slot - 2) as usize + 9),
            29..=37 => Some((slot - 29) as usize),
            _ => None,
        };
        if input == 1 {
            if slot == 0 || slot == 1 {
                let target = if slot == 0 {
                    &mut session.item
                } else {
                    &mut session.lapis
                };
                let stack = std::mem::replace(target, ItemStack::empty());
                *target = quick_move_into(&mut player.inventory.slots, stack);
                session.recompute();
            } else if let Some(index) = inv_index {
                let stack = std::mem::replace(
                    &mut player.inventory.slots[index],
                    ItemStack::empty(),
                );
                let leftover = if session.item.is_empty() {
                    quick_move_into(std::slice::from_mut(&mut session.item), stack)
                } else if session.lapis.is_empty()
                    && self
                        .registry
                        .item(stack.item)
                        .is_some_and(|info| info.name == "minecraft:lapis_lazuli")
                {
                    quick_move_into(std::slice::from_mut(&mut session.lapis), stack)
                } else {
                    stack
                };
                player.inventory.slots[index] = leftover;
                session.recompute();
            }
        } else {
        match slot {
            0 => {
                apply_furnace_slot_click(
                    &mut session.item,
                    &mut player.inventory.cursor,
                    button == 1,
                );
                session.recompute();
            }
            1 => {
                let cursor = &player.inventory.cursor;
                if cursor.is_empty() || EnchantingSession::is_lapis(cursor) {
                    apply_furnace_slot_click(
                        &mut session.lapis,
                        &mut player.inventory.cursor,
                        button == 1,
                    );
                    session.recompute();
                }
            }
            _ => {
                if let Some(index) = inv_index {
                    let creative = player.game_mode.is_creative();
                    let menu_slot = inventory_to_menu_slot(index);
                    let _ = player.inventory.click(menu_slot, (button as i8) & 1, 0, creative);
                }
            }
        }
        }
        let content_frame = enchanting::enchanting_content_frame(session, &player.inventory);
        let data_frames = enchanting::enchanting_data_frames(session);
        let cursor_frame = set_cursor_item_payload(&player.inventory.cursor);
        drop(sessions);
        drop(players);
        let mut out = vec![content_frame];
        out.extend(data_frames);
        out.push((PACKET_SET_CURSOR_ITEM, cursor_frame));
        out
    }

    /// 附魔台按钮 0..=2：校验青金石与等级、随机附魔并扣费刷新。
    fn handle_enchanting_button_for(&self, uuid: &Uuid, button: i32) -> ReplyFrames {
        let Ok(index) = usize::try_from(button) else {
            return Vec::new();
        };
        if index >= enchanting::OPTION_COUNT {
            return Vec::new();
        }
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(player) = players.get_mut(uuid) else {
            return Vec::new();
        };
        let mut sessions = self
            .enchanting_sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let Some(session) = sessions.get_mut(uuid) else {
            return Vec::new();
        };
        let Some(option) = session.options[index] else {
            return Vec::new();
        };
        let survival = player.game_mode.is_survival_like();
        if survival
            && (player.xp_level < option.cost_levels || session.lapis.count < option.lapis_cost)
        {
            return Vec::new();
        }
        let Some(new_stack) = session.roll_option(index) else {
            return Vec::new();
        };
        session.item = new_stack;
        let mut xp_frames = ReplyFrames::new();
        if survival {
            session.lapis.count -= option.lapis_cost;
            if session.lapis.count <= 0 {
                session.lapis = ItemStack::empty();
            }
            let new_level = (player.xp_level - option.cost_levels).max(0);
            let total = xp_total_for_level_progress(new_level, player.xp_progress);
            let (progress, level, total) = xp_state_for_total(total);
            player.xp_progress = progress;
            player.xp_level = level;
            player.xp_total = total;
            player.last_xp_sent = (progress, level, total);
            xp_frames.push((
                PACKET_SET_EXPERIENCE,
                set_experience_payload(progress, level, total),
            ));
        }
        session.recompute();
        let content_frame = enchanting::enchanting_content_frame(session, &player.inventory);
        let data_frames = enchanting::enchanting_data_frames(session);
        let cursor_frame = set_cursor_item_payload(&player.inventory.cursor);
        drop(sessions);
        drop(players);
        let mut out = vec![content_frame];
        out.extend(data_frames);
        out.push((PACKET_SET_CURSOR_ITEM, cursor_frame));
        out.extend(xp_frames);
        out
    }

    /// 酿造台窗口点击（0..2 药水瓶、3 原料、4 燃料、5..40 玩家背包）。
    fn handle_brewing_click_for(
        &self,
        uuid: &Uuid,
        slot: i16,
        button: u8,
        input: i32,
    ) -> ReplyFrames {
        let active = self
            .active_brewing
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(uuid)
            .cloned();
        let Some((dimension, x, y, z)) = active else {
            return Vec::new();
        };
        let Some(entity) = self.block_entity(&dimension, x, y, z) else {
            return Vec::new();
        };
        let mut state = entity.brewing_state(self.registry);
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        let right = button == 1;
        let cursor = &mut session.inventory.cursor;
        if input == 1 {
            // Shift 点击：酿造台 ↔ 玩家背包。
            match slot {
                0..=2 => {
                    let index = slot as usize;
                    let stack =
                        std::mem::replace(&mut state.bottles[index], ItemStack::empty());
                    state.bottles[index] =
                        quick_move_into(&mut session.inventory.slots, stack);
                }
                3 | 4 => {
                    let target = if slot == 3 {
                        &mut state.ingredient
                    } else {
                        &mut state.fuel
                    };
                    let stack = std::mem::replace(target, ItemStack::empty());
                    *target = quick_move_into(&mut session.inventory.slots, stack);
                }
                _ => {
                    let inv_index = match slot {
                        5..=31 => Some((slot - 5) as usize + 9),
                        32..=40 => Some((slot - 32) as usize),
                        _ => None,
                    };
                    if let Some(index) = inv_index {
                        let stack = std::mem::replace(
                            &mut session.inventory.slots[index],
                            ItemStack::empty(),
                        );
                        let item_name = self
                            .registry
                            .item(stack.item)
                            .map(|info| info.name)
                            .unwrap_or("");
                        let mut leftover = stack;
                        if brewing::is_potion_item_name(item_name) {
                            if let Some(bottle) = state.bottles.iter_mut().find(|bottle| {
                                bottle.is_empty()
                                    || (bottle.item == leftover.item
                                        && bottle.potion == leftover.potion
                                        && bottle.count < crate::player::MAX_STACK)
                            }) {
                                leftover = quick_move_into(std::slice::from_mut(bottle), leftover);
                            }
                        } else if brewing::is_blaze_powder(&leftover)
                            && (state.fuel.is_empty()
                                || (state.fuel.item == leftover.item
                                    && state.fuel.count < crate::player::MAX_STACK))
                        {
                            leftover = quick_move_into(
                                std::slice::from_mut(&mut state.fuel),
                                leftover,
                            );
                        } else if brewing::is_brewing_ingredient(item_name)
                            && (state.ingredient.is_empty()
                                || (state.ingredient.item == leftover.item
                                    && state.ingredient.count < crate::player::MAX_STACK))
                        {
                            leftover = quick_move_into(
                                std::slice::from_mut(&mut state.ingredient),
                                leftover,
                            );
                        }
                        session.inventory.slots[index] = leftover;
                    }
                }
            }
        } else {
        match slot {
            0..=2 => {
                let index = slot as usize;
                let cursor_ok = cursor.is_empty()
                    || self
                        .registry
                        .item(cursor.item)
                        .is_some_and(|info| brewing::is_potion_item_name(info.name));
                if cursor_ok {
                    apply_furnace_slot_click(&mut state.bottles[index], cursor, right);
                }
            }
            3 => {
                apply_furnace_slot_click(&mut state.ingredient, cursor, right);
            }
            4 => {
                if cursor.is_empty() || brewing::is_blaze_powder(cursor) {
                    apply_furnace_slot_click(&mut state.fuel, cursor, right);
                }
            }
            _ => {
                let inv_index = match slot {
                    5..=31 => Some((slot - 5) as usize + 9),
                    32..=40 => Some((slot - 32) as usize),
                    _ => None,
                };
                if let Some(index) = inv_index {
                    let creative = session.game_mode.is_creative();
                    let menu_slot = inventory_to_menu_slot(index);
                    let _ = session.inventory.click(menu_slot, (button as i8) & 1, 0, creative);
                }
            }
        }
        }
        let content_frame = brewing::brewing_content_frame(&state, &session.inventory);
        let data_frames = brewing::brewing_data_frames(&state);
        let cursor_frame = set_cursor_item_payload(&session.inventory.cursor);
        drop(players);
        let mut entity = entity;
        entity.set_brewing_state(&state, self.registry);
        let mut out = self.set_block_entity(&dimension, entity);
        out.push(content_frame);
        out.extend(data_frames);
        out.push((PACKET_SET_CURSOR_ITEM, cursor_frame));
        out
    }

    /// 配置箱子菜单点击：清光标、重同步内容、执行槽位动作。
    fn handle_menu_click_for(&self, uuid: &Uuid, slot: i16, button: u8) -> ReplyFrames {
        let active = self
            .active_menu
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(uuid);
        let mut out = vec![(
            PACKET_CONTAINER_SET_SLOT,
            container_set_slot_payload_for(-1, 0, -1, &MenuItemStack::empty()),
        )];
        let action = if self.menus.enabled() {
            active
                .as_deref()
                .and_then(|id| self.menus.resolve_menu(id))
                .map(|menu| {
                    out.push((
                        PACKET_CONTAINER_SET_CONTENT,
                        self.menus.content_payload(self.registry, menu),
                    ));
                    menu.items
                        .iter()
                        .find(|item| i32::from(item.slot) == i32::from(slot))
                        .map(|item| item.action.clone())
                        .unwrap_or_default()
                })
                .unwrap_or_default()
        } else {
            MenuAction::default()
        };
        let _ = button;
        if self.run_menu_action(uuid, action, &mut out).is_none() {
            out.push((
                PACKET_CONTAINER_CLOSE,
                container_close_payload(menu_window_id()),
            ));
        }
        out
    }

    /// `ServerboundContainerClosePacket`：window_id VarInt。
    fn handle_container_close_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(window_id) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        if window_id == menu_window_id() {
            self.active_menu
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(uuid);
        }
        if window_id == CONTAINER_WINDOW_ID {
            self.active_container
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(uuid);
        }
        if window_id == FURNACE_WINDOW_ID {
            self.active_furnace
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(uuid);
        }
        if window_id == ANVIL_WINDOW_ID {
            let session = self
                .anvils
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(uuid);
            if let Some(session) = session {
                let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(player) = players.get_mut(uuid) {
                    for stack in [session.left, session.right] {
                        if !stack.is_empty() {
                            let _ = player.inventory.add_stack(stack);
                        }
                    }
                }
            }
        }
        if window_id == ENCHANTING_WINDOW_ID {
            let session = self
                .enchanting_sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(uuid);
            if let Some(session) = session {
                let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(player) = players.get_mut(uuid) {
                    for stack in [session.item, session.lapis] {
                        if !stack.is_empty() {
                            let _ = player.inventory.add_stack(stack);
                        }
                    }
                }
            }
        }
        if window_id == SMITHING_WINDOW_ID {
            let session = self
                .smithing_sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(uuid);
            if let Some(session) = session {
                let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(player) = players.get_mut(uuid) {
                    for stack in [session.template, session.base, session.addition] {
                        if !stack.is_empty() {
                            let _ = player.inventory.add_stack(stack);
                        }
                    }
                }
            }
        }
        if window_id == GRINDSTONE_WINDOW_ID {
            let session = self
                .grindstones
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(uuid);
            if let Some(session) = session {
                let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(player) = players.get_mut(uuid) {
                    for stack in [session.left, session.right] {
                        if !stack.is_empty() {
                            let _ = player.inventory.add_stack(stack);
                        }
                    }
                }
            }
        }
        if window_id == BREWING_WINDOW_ID {
            self.active_brewing
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(uuid);
        }
        if window_id == ENDER_CHEST_WINDOW_ID {
            self.active_ender_chest
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(uuid);
        }
        if window_id == BEACON_WINDOW_ID {
            self.active_beacon
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(uuid);
        }
        if external_bridge::has_sink()
            && let Some(player) = self.external_player(uuid) {
                let _ = external_bridge::dispatch(ExternalEvent::ContainerClose {
                    player,
                    window_id,
                });
            }
        Vec::new()
    }

    /// 执行菜单配置动作；返回新打开的菜单 id（无则返回 `None`，由调用方关闭窗口）。
    fn run_menu_action(
        &self,
        uuid: &Uuid,
        action: MenuAction,
        out: &mut ReplyFrames,
    ) -> Option<String> {
        match action.kind {
            MenuActionKind::None => None,
            MenuActionKind::OpenMenu => self.open_menu_for(uuid, &action.target, out),
            MenuActionKind::Transfer => {
                let message = action.message.trim();
                if !message.is_empty() {
                    Self::system_msg(out, message);
                }
                let target = action.target.trim();
                if let Some((host, port)) = target.rsplit_once(':')
                    && !host.is_empty()
                        && let Ok(port) = port.parse::<u16>() {
                            out.push((PACKET_TRANSFER, transfer_payload(host, port)));
                            return None;
                        }
                if commands::validate_server_name(target).is_ok() {
                    out.push((
                        PACKET_CUSTOM_PAYLOAD,
                        custom_payload_payload(
                            BUNGEECORD_CHANNEL_MODERN,
                            &bungeecord_connect_payload(target),
                        ),
                    ));
                }
                None
            }
            MenuActionKind::Command => {
                let line = action
                    .target
                    .trim()
                    .trim_start_matches('/')
                    .trim()
                    .to_string();
                if !line.is_empty() {
                    out.extend(self.execute_command_for(uuid, &line));
                }
                self.active_menu
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(uuid)
                    .cloned()
            }
            MenuActionKind::Message => {
                let text = if action.message.trim().is_empty() {
                    action.target.trim()
                } else {
                    action.message.trim()
                };
                if !text.is_empty() {
                    Self::system_msg(out, text);
                }
                None
            }
            MenuActionKind::HidePlayers => {
                out.extend(self.set_players_visible(uuid, false));
                None
            }
            MenuActionKind::ShowPlayers => {
                out.extend(self.set_players_visible(uuid, true));
                None
            }
            MenuActionKind::TogglePlayers => {
                let hidden = self
                    .hidden_players
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .contains(uuid);
                out.extend(self.set_players_visible(uuid, hidden));
                None
            }
        }
    }

    /// 打开配置菜单；未启用或未命中时返回 `None` 且不发任何帧。
    fn open_menu_for(&self, uuid: &Uuid, menu_id: &str, out: &mut ReplyFrames) -> Option<String> {
        if !self.menus.enabled() {
            return None;
        }
        let menu = self.menus.resolve_menu(menu_id)?;
        out.extend(self.menus.open_frames(self.registry, menu));
        self.active_menu
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(*uuid, menu.id.clone());
        Some(menu.id.clone())
    }

    /// 隐藏/显示其他玩家：隐藏时移除其 PlayerInfo，显示时重新 ADD_LOAD。
    fn set_players_visible(&self, uuid: &Uuid, visible: bool) -> ReplyFrames {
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
    fn handle_attack_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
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
    fn handle_interact_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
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
    fn handle_npc_interact_for(&self, uuid: &Uuid, entity_id: i32, hand: &str) -> ReplyFrames {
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
    fn handle_set_creative_mode_slot_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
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
    fn handle_chat_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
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
    fn handle_client_command_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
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

    fn respawn_for(&self, uuid: &Uuid) -> ReplyFrames {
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
    fn handle_change_game_mode_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(raw) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(mode) = GameMode::from_id(raw) else {
            return Vec::new();
        };
        self.set_game_mode_for(uuid, mode)
    }

    fn set_game_mode_for(&self, uuid: &Uuid, mode: GameMode) -> ReplyFrames {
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

    /// 当前玩家快照（供 v4 WASM 插件事件载荷使用）。
    fn external_player(&self, uuid: &Uuid) -> Option<ExternalPlayer> {
        let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let session = players.get(uuid)?;
        Some(self.external_player_snapshot(uuid, session))
    }

    /// 将外部事件插件返回的动作在 r1 PlayWorld 中落地。
    ///
    /// `SetBlock`/`BreakBlock` 按连续批次收集并按区块批量写入，遇到其他动作前先 flush，
    /// 保证“先铺棋盘再传送”这类顺序语义。
    fn apply_external_actions(&self, uuid: &Uuid, actions: Vec<ExternalAction>) -> ReplyFrames {
        let mut out = ReplyFrames::new();
        let mut edits: Vec<BlockEdit> = Vec::new();
        for action in actions {
            match action {
                ExternalAction::SetBlock {
                    dimension,
                    x,
                    y,
                    z,
                    block,
                } => {
                    let state = self
                        .registry
                        .block_state_id(&block)
                        .unwrap_or(u32::from(AIR_STATE_ID));
                    if let Some(dimension) = dimension::normalize(&dimension) {
                        edits.push(BlockEdit {
                            dimension,
                            x,
                            y,
                            z,
                            state,
                        });
                    }
                }
                ExternalAction::BreakBlock {
                    dimension,
                    x,
                    y,
                    z,
                } => {
                    if let Some(dimension) = dimension::normalize(&dimension) {
                        edits.push(BlockEdit {
                            dimension,
                            x,
                            y,
                            z,
                            state: u32::from(AIR_STATE_ID),
                        });
                    }
                }
                other => {
                    self.flush_block_edits(uuid, &mut edits, &mut out);
                    self.apply_single_external_action(uuid, other, &mut out);
                }
            }
        }
        self.flush_block_edits(uuid, &mut edits, &mut out);
        out
    }

    /// 按 `(dimension, cx, cz)` 去重加载/落盘，并把 `block_update` 按维度投递。
    fn flush_block_edits(&self, uuid: &Uuid, edits: &mut Vec<BlockEdit>, out: &mut ReplyFrames) {
        if edits.is_empty() {
            return;
        }
        let edits = std::mem::take(edits);
        let mut grouped: HashMap<(String, i32, i32), Vec<(i32, i32, i32, u32)>> = HashMap::new();
        let mut order: Vec<(String, i32, i32)> = Vec::new();
        for edit in edits {
            if !self.plugin_can_write(&edit.dimension, edit.x, edit.y, edit.z) {
                continue;
            }
            let key = (edit.dimension, edit.x.div_euclid(16), edit.z.div_euclid(16));
            if !grouped.contains_key(&key) {
                order.push(key.clone());
            }
            grouped.entry(key).or_default().push((
                edit.x.rem_euclid(16),
                edit.y,
                edit.z.rem_euclid(16),
                edit.state,
            ));
        }
        let mut by_dimension: HashMap<String, ReplyFrames> = HashMap::new();
        for (dimension, cx, cz) in order {
            let Some(local_edits) = grouped.remove(&(dimension.clone(), cx, cz)) else {
                continue;
            };
            if self.chunk_in(&dimension, cx, cz).is_err() {
                continue;
            }
            let Some(changed) = self.with_chunk_mut(&dimension, cx, cz, |chunk| {
                Some(chunk.set_blocks(&local_edits))
            }) else {
                continue;
            };
            if changed.iter().any(|c| *c) {
                self.persist_chunk_in(&dimension, cx, cz);
            }
            for (&did_change, &(lx, y, lz, state)) in changed.iter().zip(local_edits.iter()) {
                if did_change {
                    by_dimension.entry(dimension.clone()).or_default().push((
                        PACKET_BLOCK_UPDATE,
                        block_update_payload((cx * 16 + lx, y, cz * 16 + lz), state),
                    ));
                }
            }
        }
        for (dimension, frames) in by_dimension {
            self.deliver_frames_in_dimension(uuid, &dimension, &frames, out);
        }
    }

    fn meta_key(namespace: &str, key: &str) -> String {
        format!("{}:{}", namespace.trim(), key.trim())
    }

    fn find_entity_key(entities: &HashMap<String, EntityRecord>, id: &str) -> Option<String> {
        let id = id.trim();
        if entities.contains_key(id) {
            return Some(id.to_string());
        }
        let target = Uuid::parse_str(id).ok()?;
        let bytes = *target.as_bytes();
        entities
            .values()
            .find(|record| {
                record.uuid == bytes
                    || Uuid::from_bytes(record.uuid)
                        .to_string()
                        .eq_ignore_ascii_case(id)
            })
            .map(|record| record.key.clone())
    }

    fn resolve_player_uuid(actor: &Uuid, uuid_str: &str) -> Uuid {
        if uuid_str.trim().is_empty() {
            *actor
        } else {
            Uuid::parse_str(uuid_str.trim()).unwrap_or(*actor)
        }
    }

    fn apply_set_entity_meta(
        &self,
        entity_uuid: &str,
        namespace: &str,
        key: &str,
        value: Option<serde_json::Value>,
    ) {
        let key = Self::meta_key(namespace, key);
        if key == ":" {
            return;
        }
        let mut entities = self.entities.lock().unwrap_or_else(|e| e.into_inner());
        let Some(entity_key) = Self::find_entity_key(&entities, entity_uuid) else {
            return;
        };
        if let Some(record) = entities.get_mut(&entity_key) {
            match value {
                Some(value) => {
                    record.meta.insert(key, value);
                }
                None => {
                    record.meta.remove(&key);
                }
            }
        }
    }

    fn apply_set_player_meta(
        &self,
        actor: &Uuid,
        player_uuid: &str,
        namespace: &str,
        key: &str,
        value: Option<serde_json::Value>,
    ) {
        let key = Self::meta_key(namespace, key);
        if key == ":" {
            return;
        }
        let target = Self::resolve_player_uuid(actor, player_uuid);
        if let Ok(mut players) = self.players.lock()
            && let Some(session) = players.get_mut(&target)
        {
            match value {
                Some(value) => {
                    session.meta.insert(key, value);
                }
                None => {
                    session.meta.remove(&key);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_set_entity_attributes(
        &self,
        actor: &Uuid,
        entity_uuid: &str,
        max_health: Option<f32>,
        health: Option<f32>,
        attack_damage: Option<f32>,
        armor: Option<f32>,
        heal_to_max: bool,
        keep_health_ratio: bool,
        out: &mut ReplyFrames,
    ) {
        let mut entities = self.entities.lock().unwrap_or_else(|e| e.into_inner());
        let Some(entity_key) = Self::find_entity_key(&entities, entity_uuid) else {
            return;
        };
        let (dead, frame) = {
            let Some(record) = entities.get_mut(&entity_key) else {
                return;
            };
            let ratio = if record.max_health > 0.0 {
                record.health / record.max_health
            } else {
                1.0
            };
            if let Some(max) = max_health.filter(|v| v.is_finite() && *v > 0.0) {
                record.max_health = max;
                if keep_health_ratio {
                    record.health = (ratio * max).clamp(0.0, max);
                }
            }
            if let Some(attack) = attack_damage.filter(|v| v.is_finite() && *v >= 0.0) {
                record.attack_damage = attack;
            }
            if let Some(armor) = armor.filter(|v| v.is_finite() && *v >= 0.0) {
                record.armor = armor;
            }
            if heal_to_max {
                record.health = record.max_health;
            } else if let Some(health) = health.filter(|v| v.is_finite()) {
                record.health = health.clamp(0.0, record.max_health);
            } else {
                record.health = record.health.clamp(0.0, record.max_health);
            }
            (
                record.health <= 0.0,
                (
                    record.entity_id,
                    record.dimension.clone(),
                    entity_health_payload(record.entity_id, record.health),
                ),
            )
        };
        let (entity_id, dimension, payload) = frame;
        if dead {
            entities.remove(&entity_key);
            let frames = vec![(
                PACKET_REMOVE_ENTITIES,
                remove_entities_payload(&[entity_id]),
            )];
            self.deliver_frames_in_dimension(actor, &dimension, &frames, out);
        } else {
            let frames = vec![(PACKET_SET_ENTITY_DATA, payload)];
            self.deliver_frames_in_dimension(actor, &dimension, &frames, out);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_set_player_attributes(
        &self,
        actor: &Uuid,
        player_uuid: &str,
        max_health: Option<f32>,
        attack_damage: Option<f32>,
        health: Option<f32>,
        keep_health_ratio: bool,
        out: &mut ReplyFrames,
    ) {
        let target = Self::resolve_player_uuid(actor, player_uuid);
        let (frames, death_event) = {
            let Ok(mut players) = self.players.lock() else {
                return;
            };
            let Some(session) = players.get_mut(&target) else {
                return;
            };
            let old_max = session.survival.max_health;
            let ratio = if old_max > 0.0 {
                session.survival.health / old_max
            } else {
                1.0
            };
            if let Some(max) = max_health.filter(|v| v.is_finite() && *v > 0.0) {
                session.survival.max_health = max;
                if keep_health_ratio {
                    session.survival.set_health(ratio * max);
                }
            }
            if let Some(attack) = attack_damage.filter(|v| v.is_finite() && *v >= 0.0) {
                session.attack_damage = attack;
            }
            if let Some(health) = health.filter(|v| v.is_finite()) {
                session.survival.set_health(health);
            }
            self.prepare_survival_sync(&target, session)
        };
        self.deliver_to_player(actor, &target, &frames, out);
        self.dispatch_death_event_for(actor, &target, death_event, out);
    }

    fn apply_set_health(
        &self,
        actor: &Uuid,
        entity_uuid: &str,
        player_uuid: &str,
        health: f32,
        out: &mut ReplyFrames,
    ) {
        if !entity_uuid.trim().is_empty() {
            let mut entities = self.entities.lock().unwrap_or_else(|e| e.into_inner());
            let Some(entity_key) = Self::find_entity_key(&entities, entity_uuid) else {
                return;
            };
            let result = {
                let Some(record) = entities.get_mut(&entity_key) else {
                    return;
                };
                record.health = if health.is_finite() {
                    health.clamp(0.0, record.max_health)
                } else {
                    record.health
                };
                (
                    record.health <= 0.0,
                    record.entity_id,
                    record.dimension.clone(),
                    entity_health_payload(record.entity_id, record.health),
                )
            };
            let (dead, entity_id, dimension, payload) = result;
            if dead {
                entities.remove(&entity_key);
                let frames = vec![(
                    PACKET_REMOVE_ENTITIES,
                    remove_entities_payload(&[entity_id]),
                )];
                self.deliver_frames_in_dimension(actor, &dimension, &frames, out);
            } else {
                let frames = vec![(PACKET_SET_ENTITY_DATA, payload)];
                self.deliver_frames_in_dimension(actor, &dimension, &frames, out);
            }
            return;
        }
        let target = Self::resolve_player_uuid(actor, player_uuid);
        let (frames, death_event) = {
            let Ok(mut players) = self.players.lock() else {
                return;
            };
            let Some(session) = players.get_mut(&target) else {
                return;
            };
            session.survival.set_health(health);
            self.prepare_survival_sync(&target, session)
        };
        self.deliver_to_player(actor, &target, &frames, out);
        self.dispatch_death_event_for(actor, &target, death_event, out);
    }

    /// 将死亡事件派发给插件，并把结果帧定向投递给死亡玩家。
    fn dispatch_death_event_for(
        &self,
        actor: &Uuid,
        target: &Uuid,
        event: Option<ExternalEvent>,
        out: &mut ReplyFrames,
    ) {
        let Some(event) = event else {
            return;
        };
        if !external_bridge::has_sink() {
            return;
        }
        let actions = external_bridge::dispatch(event);
        let mut action_frames = self.apply_external_actions(target, actions);
        if target == actor {
            out.append(&mut action_frames);
        } else {
            self.deliver_to_player(actor, target, &action_frames, out);
        }
    }

    fn apply_single_external_action(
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
                        && let Ok(mut players) = self.players.lock()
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
                        if let Ok(mut players) = self.players.lock()
                            && let Some(session) = players.get_mut(uuid) {
                                session.inventory.add_stack(stack);
                                out.extend(Self::inventory_frames(&session.inventory));
                            }
                    }
            }
            ExternalAction::ResetInventory => {
                if let Ok(mut players) = self.players.lock()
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
                if let Ok(mut players) = self.players.lock()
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

    fn entity_add_frames(&self, record: &EntityRecord) -> ReplyFrames {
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

    fn apply_entity_upsert(&self, uuid: &Uuid, record: EntityRecord, out: &mut ReplyFrames) {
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

    fn system_msg(out: &mut ReplyFrames, text: &str) {
        out.push((PACKET_SYSTEM_CHAT, system_chat_payload(text, false)));
    }

    /// 真实 779 Title/Subtitle/TitleAnimation/ClearTitles 包序列。
    fn title_frames(
        out: &mut ReplyFrames,
        title: &str,
        subtitle: &str,
        fade_in: i32,
        stay: i32,
        fade_out: i32,
        clear: bool,
    ) {
        if clear {
            out.push((PACKET_CLEAR_TITLES, clear_titles_payload(true)));
        }
        out.push((
            PACKET_SET_TITLES_ANIMATION,
            set_titles_animation_payload(fade_in, stay, fade_out),
        ));
        if !subtitle.is_empty() {
            out.push((
                PACKET_SET_SUBTITLE_TEXT,
                set_subtitle_text_payload(subtitle),
            ));
        }
        if !title.is_empty() {
            out.push((PACKET_SET_TITLE_TEXT, set_title_text_payload(title)));
        }
    }

    fn execute_command_for(&self, uuid: &Uuid, command: &str) -> ReplyFrames {
        if external_bridge::has_sink()
            && let Some(player) = self.external_player(uuid) {
                let actions = external_bridge::dispatch(ExternalEvent::Command {
                    player,
                    command: command.to_string(),
                });
                if !actions.is_empty() {
                    return self.apply_external_actions(uuid, actions);
                }
            }
        let parsed = commands::parse(command);
        let mut out = ReplyFrames::new();
        let requires_op = matches!(
            parsed,
            Command::GameMode { .. }
                | Command::Teleport { .. }
                | Command::Give { .. }
                | Command::TimeSet(_)
                | Command::TimeAdd(_)
                | Command::XpAdd(_)
                | Command::XpSet(_)
                | Command::Op { .. }
                | Command::Deop { .. }
                | Command::Whitelist(_)
                | Command::Ban { .. }
                | Command::Kick { .. }
                | Command::Pardon { .. }
                | Command::Difficulty { .. }
                | Command::GameRule { .. }
                | Command::Effect(_)
                | Command::Enchant { .. }
                | Command::WorldBorder(_)
                | Command::SpawnPoint { .. }
                | Command::Weather { .. }
                | Command::Summon { .. }
        );
        if requires_op && !self.is_operator_player(uuid) {
            Self::system_msg(&mut out, "你没有权限执行此命令（需要 OP）。");
            return out;
        }
        match parsed {
            Command::Help => {
                for line in commands::help_lines() {
                    Self::system_msg(&mut out, &line);
                }
            }
            Command::List => {
                let names: Vec<String> = {
                    let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                    players
                        .values()
                        .map(|session| {
                            if session.username.is_empty() {
                                "Player".to_string()
                            } else {
                                session.username.clone()
                            }
                        })
                        .collect()
                };
                Self::system_msg(
                    &mut out,
                    &format!("在线玩家 ({}): {}", names.len(), names.join(", ")),
                );
            }
            Command::Version => {
                Self::system_msg(&mut out, "qexed 26.4.1 (协议 779) · 原生 Play 世界层");
            }
            Command::Plugins => {
                Self::system_msg(
                    &mut out,
                    "世界引擎：qexed.world.vanilla（可选进程插件经 qexed 插件运行时加载）",
                );
            }
            Command::Seed => {
                Self::system_msg(&mut out, &format!("世界种子：{}", self.seed));
            }
            Command::Spawn => {
                let dimension = self
                    .dimension_of(uuid)
                    .unwrap_or_else(|| OVERWORLD.to_string());
                let y = self.spawn_y_in(&dimension, 8, 8);
                out.extend(self.teleport_for(uuid, 8.5, y as f64, 8.5));
                Self::system_msg(&mut out, "已传送至世界出生点");
            }
            Command::Dimension { dimension } => match dimension {
                Some(raw) => match dimension::normalize(&raw) {
                    Some(target) => {
                        let current = self.dimension_of(uuid);
                        if current.as_deref() == Some(target.as_str()) {
                            Self::system_msg(&mut out, &format!("当前已在维度 {target}"));
                        } else {
                            let frames = self.switch_dimension_for(uuid, &target);
                            if frames.is_empty() {
                                Self::system_msg(&mut out, "未找到玩家会话");
                            } else {
                                out.extend(frames);
                                Self::system_msg(&mut out, &format!("已切换到维度 {target}"));
                            }
                        }
                    }
                    None => Self::system_msg(
                        &mut out,
                        "用法：/dimension <overworld|nether|end|命名空间:维度>",
                    ),
                },
                None => {
                    let current = self
                        .dimension_of(uuid)
                        .unwrap_or_else(|| OVERWORLD.to_string());
                    Self::system_msg(&mut out, &format!("当前维度：{current}"));
                }
            },
            Command::Server { name } => match name {
                Some(target) => {
                    if let Err(reason) = commands::validate_server_name(&target) {
                        Self::system_msg(&mut out, reason);
                    } else {
                        Self::system_msg(&mut out, &format!("正在发送你到 {target}..."));
                        out.push((
                            PACKET_CUSTOM_PAYLOAD,
                            custom_payload_payload(
                                BUNGEECORD_CHANNEL_MODERN,
                                &bungeecord_connect_payload(&target),
                            ),
                        ));
                    }
                }
                None => Self::system_msg(&mut out, "用法：/server <name>"),
            },
            Command::GameMode { mode } => match mode {
                Some(mode) => {
                    let frames = self.set_game_mode_for(uuid, mode);
                    if frames.is_empty() {
                        Self::system_msg(&mut out, "未找到玩家会话");
                    } else {
                        out.extend(frames);
                        Self::system_msg(
                            &mut out,
                            &format!("游戏模式已设置为 {}", mode.name()),
                        );
                    }
                }
                None => {
                    let current = {
                        let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                        players.get(uuid).map(|s| s.game_mode.name())
                    };
                    Self::system_msg(
                        &mut out,
                        &format!("当前游戏模式：{}", current.unwrap_or("unknown")),
                    );
                }
            },
            Command::Teleport { x, y, z } => {
                if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                    Self::system_msg(&mut out, "坐标无效");
                } else {
                    let frames = self.teleport_for(uuid, x, y, z);
                    if frames.is_empty() {
                        Self::system_msg(&mut out, "未找到玩家会话");
                    } else {
                        out.extend(frames);
                        Self::system_msg(&mut out, &format!("已传送至 ({x:.1}, {y:.1}, {z:.1})"));
                    }
                }
            }
            Command::Give { item, count } => {
                let name = commands::normalize_item_name(&item);
                match self.registry.item_id(&name) {
                    Some(item_id) => {
                        let mut players =
                            self.players.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(session) = players.get_mut(uuid) {
                            let leftover = session.inventory.add_item(item_id, count);
                            let added = count - leftover;
                            out.extend(Self::inventory_frames(&session.inventory));
                            drop(players);
                            Self::system_msg(
                                &mut out,
                                &format!("已给予 {name} ×{added}（剩余未放入 {leftover}）"),
                            );
                        } else {
                            Self::system_msg(&mut out, "未找到玩家会话");
                        }
                    }
                    None => {
                        Self::system_msg(&mut out, &format!("未知物品：{name}"));
                    }
                }
            }
            Command::TimeSet(ticks) => {
                self.world_time.store(ticks, Ordering::Relaxed);
                Self::system_msg(&mut out, &format!("时间已设置为 {ticks}"));
                out.push((
                    PACKET_SET_TIME,
                    set_time_payload(ticks, Some((0, ticks, 0.0, 1.0))),
                ));
            }
            Command::TimeAdd(delta) => {
                let now = self.world_time.fetch_add(delta, Ordering::Relaxed) + delta;
                Self::system_msg(&mut out, &format!("时间已增加 {delta}，当前 {now}"));
                out.push((
                    PACKET_SET_TIME,
                    set_time_payload(now, Some((0, now, 0.0, 1.0))),
                ));
            }
            Command::TimeQuery => {
                let now = self.world_time.load(Ordering::Relaxed);
                Self::system_msg(&mut out, &format!("当前时间：{now}"));
            }
            Command::Kill => {
                let mut death_event = None;
                {
                    let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(session) = players.get_mut(uuid) {
                        if !session.survival.dead {
                            session.survival.damage(MAX_HEALTH);
                        }
                        let (sync, death) = self.prepare_survival_sync(uuid, session);
                        out.extend(sync);
                        death_event = death;
                    }
                }
                self.apply_death_event(uuid, death_event, &mut out);
            }
            Command::Clear => {
                let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(session) = players.get_mut(uuid) {
                    session.inventory.clear();
                    out.extend(Self::inventory_frames(&session.inventory));
                    drop(players);
                    Self::system_msg(&mut out, "已清空背包");
                }
            }
            Command::XpAdd(amount) => {
                let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(session) = players.get_mut(uuid) {
                    let total = (session.xp_total + amount).max(0);
                    let (progress, level, total) = xp_state_for_total(total);
                    session.xp_progress = progress;
                    session.xp_level = level;
                    session.xp_total = total;
                    session.last_xp_sent = (progress, level, total);
                    out.push((
                        PACKET_SET_EXPERIENCE,
                        set_experience_payload(progress, level, total),
                    ));
                    drop(players);
                    Self::system_msg(
                        &mut out,
                        &format!("经验已变更（{amount:+}）：等级 {level}，累计 {total}"),
                    );
                }
            }
            Command::XpSet(level) => {
                let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(session) = players.get_mut(uuid) {
                    let target = level.clamp(0, 1000);
                    let mut total = 0i32;
                    for lvl in 0..target {
                        total = total.saturating_add(xp_needed_for_level(lvl));
                    }
                    let (progress, lvl, total) = xp_state_for_total(total);
                    session.xp_progress = progress;
                    session.xp_level = lvl;
                    session.xp_total = total;
                    session.last_xp_sent = (progress, lvl, total);
                    out.push((
                        PACKET_SET_EXPERIENCE,
                        set_experience_payload(progress, lvl, total),
                    ));
                    drop(players);
                    Self::system_msg(&mut out, &format!("经验等级已设置为 {lvl}（累计 {total}）"));
                }
            }
            Command::XpQuery => {
                let (level, total, progress) = {
                    let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                    players
                        .get(uuid)
                        .map(|s| (s.xp_level, s.xp_total, s.xp_progress))
                        .unwrap_or((0, 0, 0.0))
                };
                Self::system_msg(
                    &mut out,
                    &format!("等级 {level}，累计经验 {total}，进度 {:.0}%", progress * 100.0),
                );
            }
            Command::Op { name } => match name {
                Some(target) => {
                    let online = self.resolve_online_player(&target);
                    let (target_uuid, target_name) = match online {
                        Some((uuid, online_name)) => (Some(uuid), online_name),
                        None => (None, target.clone()),
                    };
                    if target_name.trim().is_empty() {
                        Self::system_msg(&mut out, "用法：/op <player>");
                    } else {
                        let changed = self
                            .admin
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .set_operator(target_uuid, &target_name, true);
                        Self::system_msg(
                            &mut out,
                            &if changed {
                                format!("已将 {target_name} 设为 OP")
                            } else {
                                format!("{target_name} 已经是 OP")
                            },
                        );
                    }
                }
                None => Self::system_msg(&mut out, "用法：/op <player>"),
            },
            Command::Deop { name } => match name {
                Some(target) => {
                    let uuid = self.resolve_online_player(&target).map(|(uuid, _)| uuid);
                    let changed = self
                        .admin
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .set_operator(uuid, &target, false);
                    Self::system_msg(
                        &mut out,
                        &if changed {
                            format!("已取消 {target} 的 OP")
                        } else {
                            format!("{target} 不是 OP")
                        },
                    );
                }
                None => Self::system_msg(&mut out, "用法：/deop <player>"),
            },
            Command::Whitelist(action) => match action {
                commands::WhitelistAction::Add(target) => {
                    let uuid = self
                        .resolve_online_player(&target)
                        .map(|(uuid, _)| uuid)
                        .unwrap_or_else(Uuid::nil);
                    let changed = self
                        .admin
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .add_whitelist(Some(uuid), &target);
                    Self::system_msg(
                        &mut out,
                        &if changed {
                            format!("已将 {target} 加入白名单")
                        } else {
                            format!("{target} 已在白名单中")
                        },
                    );
                }
                commands::WhitelistAction::Remove(target) => {
                    let changed = self
                        .admin
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .remove_whitelist(&target);
                    Self::system_msg(
                        &mut out,
                        &if changed {
                            format!("已将 {target} 移出白名单")
                        } else {
                            format!("{target} 不在白名单中")
                        },
                    );
                }
                commands::WhitelistAction::List => {
                    let snapshot = self.admin_snapshot();
                    let names: Vec<String> = snapshot
                        .whitelist()
                        .iter()
                        .map(|entry| entry.name.clone())
                        .collect();
                    let state = if snapshot.whitelist_enabled() { "开启" } else { "关闭" };
                    Self::system_msg(
                        &mut out,
                        &if names.is_empty() {
                            format!("白名单（{state}）：空")
                        } else {
                            format!("白名单（{state}，{}）：{}", names.len(), names.join(", "))
                        },
                    );
                }
                commands::WhitelistAction::On => {
                    self.set_whitelist_enabled(true);
                    Self::system_msg(&mut out, "白名单已开启");
                }
                commands::WhitelistAction::Off => {
                    self.set_whitelist_enabled(false);
                    Self::system_msg(&mut out, "白名单已关闭");
                }
                commands::WhitelistAction::Usage => Self::system_msg(
                    &mut out,
                    "用法：/whitelist <add|remove|list|on|off> [player]",
                ),
            },
            Command::Ban { name, reason } => match name {
                Some(target) if !target.trim().is_empty() => {
                    let source = self.actor_name(uuid);
                    let (target_uuid, online) = match self.resolve_online_player(&target) {
                        Some((uuid, online_name)) => (Some(uuid), Some((uuid, online_name))),
                        None => (None, None),
                    };
                    self.admin
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .ban(target_uuid, &target, &reason, &source);
                    if let Some((target_uuid, _)) = online {
                        let message = if reason.trim().is_empty() {
                            "You are banned from this server.".to_string()
                        } else {
                            format!("You are banned from this server.\nReason: {}", reason.trim())
                        };
                        let frames = vec![(PACKET_DISCONNECT, disconnect_payload(&message))];
                        self.deliver_to_player(uuid, &target_uuid, &frames, &mut out);
                        Self::system_msg(&mut out, &format!("已封禁 {target}（在线玩家已断开）"));
                    } else {
                        Self::system_msg(&mut out, &format!("已封禁 {target}"));
                    }
                }
                _ => Self::system_msg(&mut out, "用法：/ban <player> [reason]"),
            },
            Command::Kick { name, reason } => match name {
                Some(target) if !target.trim().is_empty() => {
                    match self.resolve_online_player(&target) {
                        Some((target_uuid, _)) => {
                            let message = if reason.trim().is_empty() {
                                "Kicked by an operator.".to_string()
                            } else {
                                reason.trim().to_string()
                            };
                            let frames = vec![(PACKET_DISCONNECT, disconnect_payload(&message))];
                            self.deliver_to_player(uuid, &target_uuid, &frames, &mut out);
                            Self::system_msg(&mut out, &format!("已踢出 {target}"));
                        }
                        None => Self::system_msg(&mut out, &format!("玩家 {target} 不在线")),
                    }
                }
                _ => Self::system_msg(&mut out, "用法：/kick <player> [reason]"),
            },
            Command::Pardon { name } => match name {
                Some(target) if !target.trim().is_empty() => {
                    let changed = self
                        .admin
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .pardon(&target);
                    Self::system_msg(
                        &mut out,
                        &if changed {
                            format!("已解封 {target}")
                        } else {
                            format!("{target} 未被封禁")
                        },
                    );
                }
                _ => Self::system_msg(&mut out, "用法：/pardon <player>"),
            },
            Command::Difficulty { value } => match value {
                Some(raw) => match self.set_difficulty(&raw) {
                    Ok(name) => Self::system_msg(&mut out, &format!("难度已设置为 {name}")),
                    Err(message) => Self::system_msg(&mut out, &message),
                },
                None => {
                    let current = self.rules_snapshot().difficulty_name();
                    Self::system_msg(&mut out, &format!("当前难度：{current}"));
                }
            },
            Command::GameRule { name, value } => match (name, value) {
                (None, _) => {
                    let rules = self.rules_snapshot();
                    for rule in ServerRules::GAMERULES {
                        let value = rules.get_gamerule(rule).unwrap_or(false);
                        Self::system_msg(&mut out, &format!("{rule} = {value}"));
                    }
                    Self::system_msg(
                        &mut out,
                        &format!("randomTickSpeed = {}", rules.random_tick_speed),
                    );
                }
                (Some(name), None) => {
                    let rules = self.rules_snapshot();
                    if name.trim().eq_ignore_ascii_case("randomTickSpeed") {
                        Self::system_msg(
                            &mut out,
                            &format!("randomTickSpeed = {}", rules.random_tick_speed),
                        );
                    } else {
                        match rules.get_gamerule(&name) {
                            Some(value) => {
                                Self::system_msg(&mut out, &format!("{name} = {value}"));
                            }
                            None => Self::system_msg(&mut out, &format!("未知游戏规则：{name}")),
                        }
                    }
                }
                (Some(name), Some(value)) => match self.set_gamerule_value(&name, value) {
                    Ok(()) => {
                        let text = match value {
                            commands::RuleValue::Bool(v) => v.to_string(),
                            commands::RuleValue::Int(v) => v.to_string(),
                        };
                        Self::system_msg(&mut out, &format!("{name} 已设置为 {text}"));
                    }
                    Err(message) => Self::system_msg(&mut out, &message),
                },
            },
            Command::Effect(action) => match action {
                commands::EffectAction::Give {
                    player,
                    effect,
                    seconds,
                    amplifier,
                } => {
                    let Some(id) = effects::effect_id(&effect) else {
                        Self::system_msg(&mut out, &format!("未知状态效果：{effect}"));
                        return out;
                    };
                    let target = match player {
                        Some(name) => match self.resolve_online_player(&name) {
                            Some((uuid, _)) => uuid,
                            None => {
                                Self::system_msg(&mut out, &format!("玩家 {name} 不在线"));
                                return out;
                            }
                        },
                        None => *uuid,
                    };
                    let frames = self.apply_effect(&target, id, amplifier, seconds * 20);
                    self.deliver_to_player(uuid, &target, &frames, &mut out);
                    Self::system_msg(
                        &mut out,
                        &format!(
                            "已给予 {} 状态效果 {}（{} 秒，等级 {}）",
                            self.actor_name(&target),
                            effects::effect_name(id).unwrap_or("?"),
                            seconds,
                            amplifier
                        ),
                    );
                }
                commands::EffectAction::Clear(player) => {
                    let target = match player {
                        Some(name) => match self.resolve_online_player(&name) {
                            Some((uuid, _)) => uuid,
                            None => {
                                Self::system_msg(&mut out, &format!("玩家 {name} 不在线"));
                                return out;
                            }
                        },
                        None => *uuid,
                    };
                    let frames = self.clear_effects(&target);
                    self.deliver_to_player(uuid, &target, &frames, &mut out);
                    Self::system_msg(&mut out, &format!("已清除 {} 的状态效果", self.actor_name(&target)));
                }
                commands::EffectAction::Usage => Self::system_msg(
                    &mut out,
                    "用法：/effect give <effect> [seconds] [amplifier] | /effect clear [player]",
                ),
            },
            Command::Enchant {
                target,
                enchantment: name,
                level,
            } => {
                let target_uuid = match target {
                    Some(name) => match self.resolve_online_player(&name) {
                        Some((uuid, _)) => uuid,
                        None => {
                            Self::system_msg(&mut out, &format!("玩家 {name} 不在线"));
                            return out;
                        }
                    },
                    None => *uuid,
                };
                if self.enchant_selected(&target_uuid, &name, level) {
                    let frames = {
                        let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                        players
                            .get(&target_uuid)
                            .map(|session| Self::inventory_frames(&session.inventory))
                            .unwrap_or_default()
                    };
                    self.deliver_to_player(uuid, &target_uuid, &frames, &mut out);
                    Self::system_msg(
                        &mut out,
                        &format!(
                            "已为 {} 的选中物品附加 {name} {level}",
                            self.actor_name(&target_uuid)
                        ),
                    );
                } else {
                    Self::system_msg(
                        &mut out,
                        &format!("无法将 {name} 应用到 {} 的选中物品", self.actor_name(&target_uuid)),
                    );
                }
            }
            Command::WorldBorder(action) => {
                self.apply_world_border_action(uuid, action, &mut out);
            }
            Command::SpawnPoint { position } => {
                let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                let Some(session) = players.get_mut(uuid) else {
                    return out;
                };
                let invalid = position.is_some_and(|(x, y, z)| {
                    !x.is_finite() || !y.is_finite() || !z.is_finite()
                });
                if invalid {
                    Self::system_msg(&mut out, "坐标无效");
                } else {
                    let (x, y, z) = position.unwrap_or((
                        session.position.0.floor(),
                        session.position.1.floor(),
                        session.position.2.floor(),
                    ));
                    let (x, y, z) = (x.floor() as i32, y.floor() as i32, z.floor() as i32);
                    let dimension = session.dimension.clone();
                    session.spawn_point = Some((dimension, x, y, z));
                    Self::system_msg(
                        &mut out,
                        &format!("已将重生点设置为 ({x}, {y}, {z})"),
                    );
                }
            }
            Command::Weather { kind, duration } => {
                out.extend(self.set_weather_for(uuid, kind, duration));
                Self::system_msg(&mut out, &format!("天气已设为 {}", kind.as_str()));
            }
            Command::Summon { name, position } => {
                let Some((entity_type, hostile, max_health)) = spawning::mob_kind_by_name(&name)
                else {
                    Self::system_msg(&mut out, &format!("未知生物：{name}"));
                    return out;
                };
                let (x, y, z) = position.unwrap_or_else(|| {
                    let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                    players
                        .get(uuid)
                        .map(|s| {
                            let yaw = (s.yaw as f64).to_radians();
                            (
                                s.position.0 + yaw.sin() * 3.0,
                                s.position.1,
                                s.position.2 - yaw.cos() * 3.0,
                            )
                        })
                        .unwrap_or((8.5, 64.0, 8.5))
                });
                if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                    Self::system_msg(&mut out, "坐标无效");
                    return out;
                }
                let bx = x.floor() as i32;
                let bz = z.floor() as i32;
                let entity_id = self.natural_mobs.allocate_id();
                let bucket = region_tick_bucket(OVERWORLD, bx, bz);
                let mob = spawning::NaturalMob {
                    entity_id,
                    uuid: spawning::NaturalMobStore::stable_uuid(entity_id),
                    dimension: OVERWORLD.to_string(),
                    entity_type,
                    hostile,
                    x: x + 0.5,
                    y,
                    z: z + 0.5,
                    yaw: 0.0,
                    pitch: 0.0,
                    health: max_health,
                    max_health,
                    bucket,
                };
                let spawn = mob.spawn_frames();
                self.natural_mobs.insert(mob);
                self.broadcast_global_frames(uuid, &spawn, &mut out);
                Self::system_msg(&mut out, &format!("已生成 {name} (#{entity_id})"));
            }
            Command::Unknown(message) => {
                Self::system_msg(&mut out, &message);
            }
        }
        out
    }

    fn teleport_for(&self, uuid: &Uuid, x: f64, y: f64, z: f64) -> ReplyFrames {
        let (yaw, pitch, cx, cz) = {
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            let Some(session) = players.get_mut(uuid) else {
                return Vec::new();
            };
            session.position = (x, y, z);
            session.pending_dig = None;
            session.survival.fall_start_y = None;
            let cx = i32::try_from((x.floor() as i64).div_euclid(16)).unwrap_or(0);
            let cz = i32::try_from((z.floor() as i64).div_euclid(16)).unwrap_or(0);
            (session.yaw, session.pitch, cx, cz)
        };
        let mut out = vec![(
            PACKET_PLAYER_POSITION,
            player_position_payload(x, y, z, yaw, pitch),
        )];
        out.extend(self.update_center_for(uuid, cx, cz));
        out
    }
}
/// 破坏方块的锁内结果：事件收集与掉落查询留待释放 `players` 锁后派发/结算。
struct BreakOutcome {
    block_break_event: Option<ExternalEvent>,
    drops_event: Option<ExternalEvent>,
    default_drop_item: Option<u32>,
}

/// 插件挖掘速度（有限正数）作用于 r1 的“硬度即秒数”模型；无插件结果时保持原公式。
fn required_dig_duration(hardness: f32, speed: Option<f32>) -> Duration {
    let base = Duration::from_secs_f64(hardness.max(0.0) as f64);
    let Some(speed) = speed.filter(|value| value.is_finite() && *value > 0.0) else {
        return base.max(MIN_BREAK_DURATION);
    };
    Duration::from_secs_f64((hardness.max(0.0) as f64) / speed as f64).max(MIN_BREAK_DURATION)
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
mod host_tests {
    use super::*;
    use crate::codec::{PACKET_OPEN_SCREEN, SERVERBOUND_MOVE_PLAYER_POS, pack_block_pos, write_varint};
    use crate::menus::MenuActionKind;
    use crate::registry::AIR_STATE_ID;
    use std::sync::Mutex as StdMutex;

    static TEST_LOCK: StdMutex<()> = StdMutex::new(());

    /// 仅含 `xPos/zPos/sections` 的全空气 779 区块 NBT，供无插件引擎单元测试使用。
    fn air_chunk_nbt(cx: i32, cz: i32) -> Vec<u8> {
        let mut root = HashMap::new();
        root.insert("xPos".to_string(), qexed_nbt::Tag::Int(cx));
        root.insert("zPos".to_string(), qexed_nbt::Tag::Int(cz));
        root.insert(
            "sections".to_string(),
            qexed_nbt::Tag::List(
                qexed_nbt::ListHeader {
                    tag_id: 0x0a,
                    length: 0,
                },
                Vec::new().into(),
            ),
        );
        qexed_nbt::named::to_vec("", &qexed_nbt::Tag::Compound(root.into())).unwrap()
    }

    fn test_world(menus: Menus) -> Arc<PlayWorld> {
        let world = PlayWorld::with_menus(CoreSdk::default(), 0, None, menus);
        for dim in [OVERWORLD, "qexed:xiangqi_lobby"] {
            for cx in -1..=1 {
                for cz in -1..=1 {
                    let data =
                        ChunkData::from_nbt(&air_chunk_nbt(cx, cz), world.registry()).unwrap();
                    world.insert_chunk(dim, cx, cz, data);
                }
            }
        }
        world
    }

    fn test_world_with_save(save: std::path::PathBuf) -> Arc<PlayWorld> {
        let world = PlayWorld::with_menus_admin(
            CoreSdk::default(),
            0,
            Some(save.clone()),
            Menus::default(),
            Some(save),
            false,
        );
        for dim in [OVERWORLD, "qexed:xiangqi_lobby"] {
            for cx in -1..=1 {
                for cz in -1..=1 {
                    let data =
                        ChunkData::from_nbt(&air_chunk_nbt(cx, cz), world.registry()).unwrap();
                    world.insert_chunk(dim, cx, cz, data);
                }
            }
        }
        world
    }

    fn inbound(id: i32, body: &[u8]) -> BytesMut {
        let mut out = Vec::new();
        write_varint(&mut out, id);
        out.extend_from_slice(body);
        BytesMut::from(&out[..])
    }

    fn container_click(container_id: i32, slot: i16, button: u8) -> BytesMut {
        container_click_with_input(container_id, slot, button, 0)
    }

    fn container_click_with_input(
        container_id: i32,
        slot: i16,
        button: u8,
        input: i32,
    ) -> BytesMut {
        let mut body = Vec::new();
        write_varint(&mut body, container_id);
        write_varint(&mut body, 0);
        body.extend_from_slice(&slot.to_be_bytes());
        body.push(button);
        write_varint(&mut body, input);
        inbound(SERVERBOUND_CONTAINER_CLICK, &body)
    }

    fn move_player(x: f64, y: f64, z: f64, on_ground: bool) -> BytesMut {
        let mut body = Vec::new();
        body.extend_from_slice(&x.to_be_bytes());
        body.extend_from_slice(&y.to_be_bytes());
        body.extend_from_slice(&z.to_be_bytes());
        body.push(u8::from(on_ground));
        inbound(SERVERBOUND_MOVE_PLAYER_POS, &body)
    }

    fn use_item(hand: i32, sequence: i32) -> BytesMut {
        let mut body = Vec::new();
        write_varint(&mut body, hand);
        write_varint(&mut body, sequence);
        body.extend_from_slice(&0.0_f32.to_bits().to_be_bytes());
        body.extend_from_slice(&0.0_f32.to_bits().to_be_bytes());
        inbound(SERVERBOUND_USE_ITEM, &body)
    }

    fn use_item_on(hand: i32, pos: (i32, i32, i32), direction: u8, sequence: i32) -> BytesMut {
        let mut body = Vec::new();
        write_varint(&mut body, hand);
        body.extend_from_slice(&pack_block_pos(pos.0, pos.1, pos.2).to_be_bytes());
        body.push(direction);
        for _ in 0..3 {
            body.extend_from_slice(&0.5_f32.to_bits().to_be_bytes());
        }
        body.push(0);
        body.push(0);
        write_varint(&mut body, sequence);
        inbound(SERVERBOUND_USE_ITEM_ON, &body)
    }

    fn frame_count(frames: &ReplyFrames, name: &'static str) -> usize {
        frames.iter().filter(|(id, _)| *id == name).count()
    }

    /// 从 JSON 构造外部动作，同时验证中性桥协议兼容。
    fn action_from_json(json: &str) -> ExternalAction {
        qexed_plugin_api::ActionBatch::from_json(format!(r#"{{"actions":[{json}]}}"#).as_bytes())
            .unwrap()
            .actions
            .remove(0)
    }

    fn system_texts(frames: &ReplyFrames) -> Vec<String> {
        frames
            .iter()
            .filter(|(id, _)| *id == PACKET_SYSTEM_CHAT)
            .filter_map(|(_, payload)| {
                let mut pos = 2;
                let len = read_varint(payload, &mut pos)? as usize;
                std::str::from_utf8(&payload[pos..pos + len])
                    .ok()
                    .map(str::to_string)
            })
            .collect()
    }

    fn first_varint(payload: &[u8]) -> i32 {
        let mut pos = 0;
        read_varint(payload, &mut pos).unwrap()
    }

    fn menu_config() -> Menus {
        Menus::from_toml(
            r#"
[menus]
enable = true

[[menus.chests]]
id = "xiangqi_select"
title = "中国象棋"
rows = 3

[[menus.chests.items]]
slot = 10
item = "red_concrete"
name = "开始人机对弈"
[menus.chests.items.action]
kind = "command"
target = "/xiangqi bot"

[[menus.chests.items]]
slot = 14
item = "paper"
name = "更多"
[menus.chests.items.action]
kind = "open_menu"
target = "sub_menu"

[[menus.chests]]
id = "sub_menu"
title = "子菜单"
rows = 3

[[menus.chests.items]]
slot = 10
item = "paper"
name = "返回"
[menus.chests.items.action]
kind = "transfer"
target = "127.0.0.1:25566"
message = "正在跳转"
"#,
        )
        .unwrap()
    }

    #[test]
    fn menu_open_click_actions_and_close() {
        let _guard = TEST_LOCK.lock().unwrap();
        let events = Arc::new(StdMutex::new(Vec::<ExternalEvent>::new()));
        let recorded = events.clone();
        external_bridge::install_test_handler(move |event| {
            recorded.lock().unwrap().push(event.clone());
            match event {
                ExternalEvent::Command { command, .. } => {
                    vec![ExternalAction::SystemMessage(format!("cmd:{command}"))]
                }
                _ => Vec::new(),
            }
        });
        let world = test_world(menu_config());
        let alice = Uuid::from_u128(301);
        world.spawn_frames_for(&alice, "Alice");

        // OpenMenu 命中配置：open_screen + container_set_content，无占位文本。
        let open = world.apply_external_actions(
            &alice,
            vec![ExternalAction::OpenMenu("xiangqi_select".into())],
        );
        assert_eq!(frame_count(&open, PACKET_OPEN_SCREEN), 1);
        assert_eq!(frame_count(&open, PACKET_CONTAINER_SET_CONTENT), 1);
        assert!(system_texts(&open).is_empty());
        assert_eq!(
            world.active_menu.lock().unwrap().get(&alice).map(String::as_str),
            Some("xiangqi_select")
        );

        // 点击槽位 10：清光标 + 重同步内容 + 执行命令 + 关闭窗口。
        let click = world.handle_inbound_for(&alice, &container_click(2, 10, 0));
        assert_eq!(frame_count(&click, PACKET_CONTAINER_SET_SLOT), 1);
        assert_eq!(frame_count(&click, PACKET_CONTAINER_SET_CONTENT), 1);
        assert_eq!(frame_count(&click, PACKET_CONTAINER_CLOSE), 1);
        assert!(system_texts(&click).contains(&"cmd:xiangqi bot".to_string()));
        assert!(world.active_menu.lock().unwrap().get(&alice).is_none());

        // OpenMenu kind 打开子菜单并保留 active_menu；Transfer 发 transfer 帧与消息。
        let _ = world.apply_external_actions(
            &alice,
            vec![ExternalAction::OpenMenu("xiangqi_select".into())],
        );
        let sub = world.handle_inbound_for(&alice, &container_click(2, 14, 0));
        assert_eq!(frame_count(&sub, PACKET_OPEN_SCREEN), 1);
        assert_eq!(frame_count(&sub, PACKET_CONTAINER_CLOSE), 0);
        assert_eq!(
            world.active_menu.lock().unwrap().get(&alice).map(String::as_str),
            Some("sub_menu")
        );
        let transfer = world.handle_inbound_for(&alice, &container_click(2, 10, 0));
        assert_eq!(frame_count(&transfer, PACKET_TRANSFER), 1);
        assert!(system_texts(&transfer).contains(&"正在跳转".to_string()));

        // 入站 ContainerClose 清 active_menu 并派发事件，不返回帧。
        let _ = world.apply_external_actions(
            &alice,
            vec![ExternalAction::OpenMenu("xiangqi_select".into())],
        );
        let mut close_body = Vec::new();
        write_varint(&mut close_body, 2);
        let close = world.handle_inbound_for(&alice, &inbound(SERVERBOUND_CONTAINER_CLOSE, &close_body));
        assert!(close.is_empty());
        assert!(world.active_menu.lock().unwrap().get(&alice).is_none());
        assert!(events.lock().unwrap().iter().any(|event| matches!(
            event,
            ExternalEvent::ContainerClose { window_id: 2, .. }
        )));
        assert_eq!(menu_config().chests[0].items[0].action.kind, MenuActionKind::Command);
        external_bridge::clear_test_handler();
    }

    #[test]
    fn teleport_with_custom_dimension_switches_without_player_join() {
        let _guard = TEST_LOCK.lock().unwrap();
        let events = Arc::new(StdMutex::new(Vec::<ExternalEvent>::new()));
        let recorded = events.clone();
        external_bridge::install_test_handler(move |event| {
            recorded.lock().unwrap().push(event.clone());
            Vec::new()
        });
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(302);
        world.spawn_frames_for(&alice, "Alice");
        assert_eq!(events.lock().unwrap().len(), 1); // 仅 PlayerJoin

        let frames = world.apply_external_actions(
            &alice,
            vec![ExternalAction::Teleport {
                dimension: "qexed:xiangqi_lobby".into(),
                x: 12.0,
                y: 70.0,
                z: 13.0,
                yaw: Some(90.0),
                pitch: Some(10.0),
            }],
        );
        assert_eq!(frame_count(&frames, PACKET_RESPAWN), 1);
        assert_eq!(world.dimension_of(&alice).as_deref(), Some("qexed:xiangqi_lobby"));
        let snap = world.session_snapshot(&alice).unwrap();
        assert_eq!(snap.position, (12.0, 70.0, 13.0));
        assert_eq!(snap.yaw, 90.0);
        assert_eq!(snap.pitch, 10.0);
        // 切维度不得重复触发 PlayerJoin。
        assert_eq!(
            events
                .lock()
                .unwrap()
                .iter()
                .filter(|e| matches!(e, ExternalEvent::PlayerJoin { .. }))
                .count(),
            1
        );
        assert!(world.switch_dimension_for(&alice, "qexed:xiangqi_lobby").is_empty());
        external_bridge::clear_test_handler();
    }

    #[test]
    fn entity_upsert_move_remove_emit_dimension_frames() {
        let _guard = TEST_LOCK.lock().unwrap();
        external_bridge::install_test_handler(|_| Vec::new());
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(303);
        let bob = Uuid::from_u128(304);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&bob, "Bob");

        let upsert = ExternalAction::EntityUpsert {
            key: "npc_chess".into(),
            dimension: OVERWORLD.into(),
            entity_type: "minecraft:villager".into(),
            x: 10.5,
            y: 64.0,
            z: 11.5,
            yaw: 0.0,
            pitch: 0.0,
            display_name: "棋手".into(),
            main_hand_event: "main_click".into(),
            off_hand_event: "off_click".into(),
            attack_event: "attack_hit".into(),
        };
        let frames = world.apply_external_actions(&alice, vec![upsert.clone()]);
        assert_eq!(frame_count(&frames, PACKET_ADD_ENTITY), 1);
        assert_eq!(frame_count(&frames, PACKET_SET_ENTITY_DATA), 1);
        let entity_id = frames
            .iter()
            .find(|(name, _)| *name == PACKET_ADD_ENTITY)
            .map(|(_, payload)| first_varint(payload))
            .unwrap();
        assert!((0x4000_0000..=0x7fff_ffff).contains(&entity_id));
        let bob_tick = world.on_tick_for(&bob, 1);
        assert_eq!(frame_count(&bob_tick, PACKET_ADD_ENTITY), 1);

        // 幂等 upsert 不发帧。
        assert!(world.apply_external_actions(&alice, vec![upsert.clone()]).is_empty());
        // 重生/切维度补发当前维度实体。
        let respawn_frames = world.spawn_frames_with(&alice, "Alice", false, false);
        assert_eq!(frame_count(&respawn_frames, PACKET_ADD_ENTITY), 1);

        let moved = world.apply_external_actions(
            &alice,
            vec![ExternalAction::EntityMove {
                key: "npc_chess".into(),
                dimension: OVERWORLD.into(),
                x: 20.5,
                y: 65.0,
                z: 21.5,
                yaw: 90.0,
                pitch: 0.0,
            }],
        );
        assert_eq!(frame_count(&moved, PACKET_TELEPORT_ENTITY), 1);
        assert_eq!(world.entities.lock().unwrap()["npc_chess"].x, 20.5);

        let removed = world.apply_external_actions(
            &alice,
            vec![ExternalAction::EntityRemove {
                key: "npc_chess".into(),
            }],
        );
        assert_eq!(frame_count(&removed, PACKET_REMOVE_ENTITIES), 1);
        assert!(world.entities.lock().unwrap().is_empty());
        // 未知实体 remove 忽略。
        assert!(world
            .apply_external_actions(
                &alice,
                vec![ExternalAction::EntityRemove {
                    key: "missing".into()
                }]
            )
            .is_empty());
        external_bridge::clear_test_handler();
    }

    #[test]
    fn chest_container_window_moves_items_and_persists_to_block_entity() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(605);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let diamond = registry.item_id("minecraft:diamond").unwrap();
        let chest_item = registry.item_id("minecraft:chest").expect("chest item");
        let chest_state = u32::try_from(registry.item(chest_item).unwrap().block_state_id)
            .expect("chest block state");
        world.set_block_in(OVERWORLD, 8, 64, 8, chest_state);
        assert!(
            world.block_entity(OVERWORLD, 8, 64, 8).is_some(),
            "placing a chest block must create its block entity"
        );
        let mut chest = BlockEntity::chest(8, 64, 8, 27, None);
        chest.set_items(&[ItemStack::new(diamond, 5)], registry);
        let _ = world.set_block_entity(OVERWORLD, chest);

        let opened = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 1));
        assert_eq!(frame_count(&opened, crate::codec::PACKET_OPEN_SCREEN), 1);
        assert_eq!(frame_count(&opened, PACKET_CONTAINER_SET_CONTENT), 1);
        assert_eq!(frame_count(&opened, PACKET_BLOCK_CHANGED_ACK), 1);
        assert!(world.active_container.lock().unwrap().contains_key(&alice));

        // 容器格 0 -> 光标。
        let click = world.handle_inbound_for(&alice, &container_click(CONTAINER_WINDOW_ID, 0, 0));
        assert_eq!(frame_count(&click, PACKET_CONTAINER_SET_CONTENT), 1);
        assert_eq!(frame_count(&click, PACKET_SET_CURSOR_ITEM), 1);
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert_eq!(snapshot.inventory.cursor.item, diamond);
        assert_eq!(snapshot.inventory.cursor.count, 5);
        assert!(
            world
                .block_entity(OVERWORLD, 8, 64, 8)
                .unwrap()
                .items(registry)[0]
                .is_empty()
        );

        // 光标 -> 容器格 1。
        let click = world.handle_inbound_for(&alice, &container_click(CONTAINER_WINDOW_ID, 1, 0));
        assert_eq!(frame_count(&click, PACKET_CONTAINER_SET_CONTENT), 1);
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert!(snapshot.inventory.cursor.is_empty());
        let stored = world.block_entity(OVERWORLD, 8, 64, 8).unwrap();
        let items = stored.items(registry);
        assert!(items[0].is_empty());
        assert_eq!(items[1].item, diamond);
        assert_eq!(items[1].count, 5);

        // 关闭窗口解除绑定。
        let mut close_body = Vec::new();
        write_varint(&mut close_body, CONTAINER_WINDOW_ID);
        let closed =
            world.handle_inbound_for(&alice, &inbound(SERVERBOUND_CONTAINER_CLOSE, &close_body));
        assert!(closed.is_empty());
        assert!(!world.active_container.lock().unwrap().contains_key(&alice));

        // 破坏箱子方块同时移除方块实体。
        let air = u32::from(AIR_STATE_ID);
        assert!(world.set_block_in(OVERWORLD, 8, 64, 8, air).is_some());
        assert!(world.block_entity(OVERWORLD, 8, 64, 8).is_none());
    }

    #[test]
    fn hopper_feeds_brewing_stand_and_pulls_finished_potion() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(628);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let potion = registry.item_id("minecraft:potion").unwrap();
        let wart = registry.item_id("minecraft:nether_wart").unwrap();
        let blaze = registry.item_id("minecraft:blaze_powder").unwrap();
        let mut water = ItemStack::new(potion, 1);
        water.potion = Some("water".to_string());

        let mut upper = BlockEntity::for_block_state(
            8,
            64,
            8,
            "minecraft:hopper[facing=down,enabled=true]",
        )
        .expect("hopper");
        upper.set_items(
            &[
                water,
                ItemStack::new(wart, 1),
                ItemStack::new(blaze, 1),
            ],
            registry,
        );
        let _ = world.set_block_entity(OVERWORLD, upper);
        let mut brewing = BlockEntity::brewing(8, 63, 8);
        brewing.set_brewing_state(&BrewingState::default(), registry);
        let _ = world.set_block_entity(OVERWORLD, brewing);

        for tick in 1..=18 {
            world.on_tick_for(&alice, tick);
        }
        let state = world
            .block_entity(OVERWORLD, 8, 63, 8)
            .unwrap()
            .brewing_state(registry);
        assert_eq!(state.bottles[0].potion.as_deref(), Some("water"));
        assert_eq!(state.ingredient.item, wart);
        // tick 18 开始时酿造已消耗烈焰粉启动，燃料转换为 20 次使用额度。
        assert_eq!(state.fuel_power, brewing::FUEL_PER_POWDER);

        let mut brewing = world.block_entity(OVERWORLD, 8, 63, 8).unwrap();
        let mut state = brewing.brewing_state(registry);
        state.brew_time = brewing::BREW_TIME_TICKS - 1;
        brewing.set_brewing_state(&state, registry);
        let _ = world.set_block_entity(OVERWORLD, brewing);
        world.on_tick_for(&alice, 19);
        let lower = BlockEntity::for_block_state(
            8,
            62,
            8,
            "minecraft:hopper[facing=down,enabled=true]",
        )
        .expect("hopper below");
        let _ = world.set_block_entity(OVERWORLD, lower);
        world.on_tick_for(&alice, 20);
        let lower_items = world
            .block_entity(OVERWORLD, 8, 62, 8)
            .unwrap()
            .items(registry);
        assert!(
            lower_items
                .iter()
                .any(|stack| stack.item == potion && stack.potion.as_deref() == Some("awkward"))
        );
    }

    #[test]
    fn hopper_feeds_furnace_and_pulls_output() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(610);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let raw_iron = registry.item_id("minecraft:raw_iron").unwrap();
        let coal = registry.item_id("minecraft:coal").unwrap();
        let iron_ingot = registry.item_id("minecraft:iron_ingot").unwrap();

        let mut hopper = BlockEntity::for_block_state(
            8,
            64,
            8,
            "minecraft:hopper[facing=down,enabled=true]",
        )
        .expect("hopper");
        hopper.set_items(
            &[ItemStack::new(raw_iron, 1), ItemStack::new(coal, 1)],
            registry,
        );
        let _ = world.set_block_entity(OVERWORLD, hopper);
        let _ = world.set_block_entity(OVERWORLD, BlockEntity::furnace(8, 63, 8, None));

        // tick 1：漏斗把粗铁推入熔炉输入槽；tick 9：把煤炭推入燃料槽。
        world.on_tick_for(&alice, 1);
        let state = world
            .block_entity(OVERWORLD, 8, 63, 8)
            .unwrap()
            .furnace_state(registry);
        assert_eq!(state.input.item, raw_iron);
        assert_eq!(state.input.count, 1);
        for tick in 2..=9 {
            world.on_tick_for(&alice, tick);
        }
        let state = world
            .block_entity(OVERWORLD, 8, 63, 8)
            .unwrap()
            .furnace_state(registry);
        assert_eq!(state.fuel.item, coal);
        assert_eq!(state.fuel.count, 1);
        let hopper_items = world
            .block_entity(OVERWORLD, 8, 64, 8)
            .unwrap()
            .items(registry);
        assert!(hopper_items.iter().all(ItemStack::is_empty));

        // 熔炼完成后产物在熔炉输出槽；下方再放一个漏斗抽取产物。
        for tick in 10..=230 {
            world.on_tick_for(&alice, tick);
        }
        let state = world
            .block_entity(OVERWORLD, 8, 63, 8)
            .unwrap()
            .furnace_state(registry);
        assert_eq!(state.output.item, iron_ingot);
        assert_eq!(state.output.count, 1);

        let _ = world.set_block_entity(
            OVERWORLD,
            BlockEntity::for_block_state(8, 62, 8, "minecraft:hopper[facing=down,enabled=true]")
                .expect("hopper below furnace"),
        );
        world.on_tick_for(&alice, 231);
        let state = world
            .block_entity(OVERWORLD, 8, 63, 8)
            .unwrap()
            .furnace_state(registry);
        assert!(state.output.is_empty());
        let lower_hopper = world
            .block_entity(OVERWORLD, 8, 62, 8)
            .unwrap()
            .items(registry);
        assert!(
            lower_hopper
                .iter()
                .any(|stack| stack.item == iron_ingot && stack.count == 1)
        );
    }

    #[test]
    fn enchanting_table_menu_enchants_and_charges_levels_and_lapis() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(617);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let sword = registry.item_id("minecraft:diamond_sword").unwrap();
        let lapis = registry.item_id("minecraft:lapis_lazuli").unwrap();
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.xp_level = 10;
            session.xp_total = 0;
            session.xp_progress = 0.0;
            session.inventory = Inventory::empty();
            session.inventory.cursor = ItemStack::new(sword, 1);
        }

        let opened = world.open_enchanting_table_for(&alice, OVERWORLD, 8, 63, 8);
        assert!(opened.iter().any(|(name, _)| *name == PACKET_OPEN_SCREEN));
        world.handle_inbound_for(&alice, &container_click(ENCHANTING_WINDOW_ID, 0, 0));
        world
            .players
            .lock()
            .unwrap()
            .get_mut(&alice)
            .unwrap()
            .inventory
            .cursor = ItemStack::new(lapis, 3);
        world.handle_inbound_for(&alice, &container_click(ENCHANTING_WINDOW_ID, 1, 0));

        let mut body = Vec::new();
        write_varint(&mut body, ENCHANTING_WINDOW_ID);
        write_varint(&mut body, 0);
        let reply = world.handle_inbound_for(
            &alice,
            &inbound(SERVERBOUND_CONTAINER_BUTTON_CLICK, &body),
        );
        assert!(reply.iter().any(|(name, _)| *name == PACKET_SET_EXPERIENCE));
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert_eq!(snapshot.xp_level, 5);
        {
            let sessions = world.enchanting_sessions.lock().unwrap();
            let session = sessions.get(&alice).unwrap();
            assert!(!session.item.enchantments.is_empty());
            assert_eq!(session.lapis.count, 2);
        }

        let mut expensive = Vec::new();
        write_varint(&mut expensive, ENCHANTING_WINDOW_ID);
        write_varint(&mut expensive, 2);
        let refused = world.handle_inbound_for(
            &alice,
            &inbound(SERVERBOUND_CONTAINER_BUTTON_CLICK, &expensive),
        );
        assert!(refused.is_empty());

        let mut close = Vec::new();
        write_varint(&mut close, ENCHANTING_WINDOW_ID);
        world.handle_inbound_for(&alice, &inbound(SERVERBOUND_CONTAINER_CLOSE, &close));
        assert!(world.enchanting_sessions.lock().unwrap().get(&alice).is_none());
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert!(
            snapshot
                .inventory
                .slots
                .iter()
                .any(|s| s.item == sword && !s.enchantments.is_empty())
        );
        assert!(snapshot.inventory.slots.iter().any(|s| s.item == lapis && s.count == 2));
    }

    #[test]
    fn brewing_menu_ticks_and_potion_consumption_applies_effect() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(618);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let potion_item = registry.item_id("minecraft:potion").unwrap();
        let nether_wart = registry.item_id("minecraft:nether_wart").unwrap();
        let blaze_powder = registry.item_id("minecraft:blaze_powder").unwrap();

        let mut entity = BlockEntity::brewing(8, 63, 8);
        entity.set_brewing_state(&BrewingState::default(), registry);
        world.set_block_entity(OVERWORLD, entity);
        let opened = world.open_brewing_for(&alice, OVERWORLD, 8, 63, 8);
        assert!(opened.iter().any(|(name, _)| *name == PACKET_OPEN_SCREEN));

        let mut water = ItemStack::new(potion_item, 1);
        water.potion = Some("water".to_string());
        world
            .players
            .lock()
            .unwrap()
            .get_mut(&alice)
            .unwrap()
            .inventory
            .cursor = water;
        world.handle_inbound_for(&alice, &container_click(BREWING_WINDOW_ID, 0, 0));
        world
            .players
            .lock()
            .unwrap()
            .get_mut(&alice)
            .unwrap()
            .inventory
            .cursor = ItemStack::new(nether_wart, 1);
        world.handle_inbound_for(&alice, &container_click(BREWING_WINDOW_ID, 3, 0));
        world
            .players
            .lock()
            .unwrap()
            .get_mut(&alice)
            .unwrap()
            .inventory
            .cursor = ItemStack::new(blaze_powder, 1);
        world.handle_inbound_for(&alice, &container_click(BREWING_WINDOW_ID, 4, 0));

        let mut state = world
            .block_entity(OVERWORLD, 8, 63, 8)
            .unwrap()
            .brewing_state(registry);
        assert_eq!(state.bottles[0].potion.as_deref(), Some("water"));
        state.brew_time = brewing::BREW_TIME_TICKS - 1;
        let mut entity = BlockEntity::brewing(8, 63, 8);
        entity.set_brewing_state(&state, registry);
        world.set_block_entity(OVERWORLD, entity);
        world.tick_brewing_for(1);
        let after = world
            .block_entity(OVERWORLD, 8, 63, 8)
            .unwrap()
            .brewing_state(registry);
        assert_eq!(after.bottles[0].potion.as_deref(), Some("awkward"));
        assert_eq!(after.fuel_power, brewing::FUEL_PER_POWDER - 1);
        assert!(after.fuel.is_empty());
        assert!(after.ingredient.is_empty());

        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.survival.food = crate::player::MAX_FOOD;
            let mut swiftness = ItemStack::new(potion_item, 1);
            swiftness.potion = Some("swiftness".to_string());
            session.inventory.slots[0] = swiftness;
            session.inventory.selected = 0;
        }
        world.handle_inbound_for(&alice, &use_item(0, 0));
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert!(snapshot.inventory.slots[0].is_empty());
        let speed_id = effects::effect_id("speed").unwrap();
        assert!(
            world
                .effect_snapshot(&alice)
                .iter()
                .any(|effect| effect.effect_id == speed_id)
        );
    }

    #[test]
    fn worldborder_command_updates_state_broadcasts_and_damages_outside() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(620);
        let bob = Uuid::from_u128(621);
        let op = Uuid::from_u128(622);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&bob, "Bob");
        world.spawn_frames_for(&op, "Operator");
        assert!(world.set_operator_for(Some(op), "Operator", true));

        let denied = world.execute_command_for(&alice, "worldborder set 10");
        assert!(system_texts(&denied).join("\n").contains("权限"));

        let updated = world.execute_command_for(&op, "worldborder set 10");
        assert_eq!(
            frame_count(&updated, crate::codec::PACKET_INITIALIZE_BORDER),
            1
        );
        assert!(system_texts(&updated).join("\n").contains("边界大小已设为"));
        assert_eq!(world.world_border_snapshot().size, 10.0);
        let bobs = world.on_tick_for(&bob, 1);
        assert_eq!(
            frame_count(&bobs, crate::codec::PACKET_INITIALIZE_BORDER),
            1
        );

        let centered = world.execute_command_for(&op, "worldborder center 100 -50");
        assert_eq!(
            frame_count(&centered, crate::codec::PACKET_INITIALIZE_BORDER),
            1
        );
        assert_eq!(world.world_border_snapshot().center_x, 100.0);
        assert_eq!(world.world_border_snapshot().center_z, -50.0);

        let damage = world.execute_command_for(&op, "worldborder damage 0.2 5");
        assert!(system_texts(&damage).join("\n").contains("世界边界伤害"));
        let query = world.execute_command_for(&op, "worldborder get");
        let text = system_texts(&query).join("\n");
        assert!(text.contains("中心 (100.0, -50.0)"));
        assert!(text.contains("大小 10.0"));
        let warning = world.execute_command_for(&op, "worldborder warning 8 12");
        assert!(system_texts(&warning).join("\n").contains("8 格 / 12 秒"));
        assert_eq!(world.world_border_snapshot().warning_blocks, 8);
        assert_eq!(world.world_border_snapshot().warning_time, 12);

        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.survival.health = 20.0;
            session.survival.food = 20;
        }
        world.handle_inbound_for(&alice, &move_player(120.0, 64.0, -50.0, true));
        world.on_tick_for(&alice, 10);
        assert!(world.session_snapshot(&alice).unwrap().survival.health < 20.0);
    }

    #[test]
    fn smithing_table_upgrades_diamond_gear_to_netherite() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(626);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let table_item = registry.item_id("minecraft:smithing_table").unwrap();
        let table_state =
            u32::try_from(registry.item(table_item).unwrap().block_state_id).unwrap();
        world.set_block_in(OVERWORLD, 8, 64, 8, table_state);
        let template = registry
            .item_id("minecraft:netherite_upgrade_smithing_template")
            .unwrap();
        let sword = registry.item_id("minecraft:diamond_sword").unwrap();
        let ingot = registry.item_id("minecraft:netherite_ingot").unwrap();
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.inventory = Inventory::empty();
            session.inventory.cursor = ItemStack::new(template, 1);
        }
        let opened = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 1));
        assert_eq!(frame_count(&opened, PACKET_OPEN_SCREEN), 1);
        world.handle_inbound_for(&alice, &container_click(SMITHING_WINDOW_ID, 0, 0));

        let mut base = ItemStack::new(sword, 1);
        base.damage = Some(17);
        base.enchantments.push(qexed_plugin_api::ItemEnchantment {
            id: "sharpness".to_string(),
            level: 3,
        });
        {
            world
                .players
                .lock()
                .unwrap()
                .get_mut(&alice)
                .unwrap()
                .inventory
                .cursor = base.clone();
        }
        world.handle_inbound_for(&alice, &container_click(SMITHING_WINDOW_ID, 1, 0));
        {
            world
                .players
                .lock()
                .unwrap()
                .get_mut(&alice)
                .unwrap()
                .inventory
                .cursor = ItemStack::new(ingot, 1);
        }
        world.handle_inbound_for(&alice, &container_click(SMITHING_WINDOW_ID, 2, 0));
        let taken = world.handle_inbound_for(&alice, &container_click(SMITHING_WINDOW_ID, 3, 0));
        assert!(!taken.is_empty());
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert_eq!(
            snapshot.inventory.cursor.item,
            registry.item_id("minecraft:netherite_sword").unwrap()
        );
        assert_eq!(snapshot.inventory.cursor.damage, Some(17));
        assert_eq!(
            snapshot.inventory.cursor.enchantments,
            base.enchantments
        );
        let mut close = Vec::new();
        write_varint(&mut close, SMITHING_WINDOW_ID);
        world.handle_inbound_for(&alice, &inbound(SERVERBOUND_CONTAINER_CLOSE, &close));
        assert!(world.smithing_sessions.lock().unwrap().get(&alice).is_none());
    }

    #[test]
    fn grindstone_removes_enchants_and_grants_survival_xp() {
        use qexed_plugin_api::ItemEnchantment;

        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(625);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let sword = registry.item_id("minecraft:diamond_sword").unwrap();
        let grindstone_item = registry.item_id("minecraft:grindstone").unwrap();
        let grindstone_state =
            u32::try_from(registry.item(grindstone_item).unwrap().block_state_id).unwrap();
        world.set_block_in(OVERWORLD, 8, 64, 8, grindstone_state);

        let mut enchanted = ItemStack::new(sword, 1);
        enchanted.enchantments = vec![
            ItemEnchantment {
                id: "sharpness".to_string(),
                level: 3,
            },
            ItemEnchantment {
                id: "unbreaking".to_string(),
                level: 2,
            },
        ];
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.inventory = Inventory::empty();
            session.inventory.cursor = enchanted;
        }
        let opened = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 1));
        assert_eq!(frame_count(&opened, PACKET_OPEN_SCREEN), 1);
        world.handle_inbound_for(&alice, &container_click(GRINDSTONE_WINDOW_ID, 0, 0));
        let taken = world.handle_inbound_for(&alice, &container_click(GRINDSTONE_WINDOW_ID, 2, 0));
        assert!(taken.iter().any(|(name, _)| *name == PACKET_SET_EXPERIENCE));
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert_eq!(snapshot.inventory.cursor.item, sword);
        assert!(snapshot.inventory.cursor.enchantments.is_empty());
        assert_eq!(snapshot.xp_total, 5);

        let mut close = Vec::new();
        write_varint(&mut close, GRINDSTONE_WINDOW_ID);
        world.handle_inbound_for(&alice, &inbound(SERVERBOUND_CONTAINER_CLOSE, &close));
        assert!(world.grindstones.lock().unwrap().get(&alice).is_none());
    }

    #[test]
    fn player_visibility_and_pvp_respect_gamerule_and_weapon_damage() {
        use qexed_plugin_api::ItemEnchantment;

        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(637);
        let bob = Uuid::from_u128(638);
        let op = Uuid::from_u128(639);
        let alice_join = world.spawn_frames_for(&alice, "Alice");
        assert_eq!(frame_count(&alice_join, PACKET_ADD_ENTITY), 0);
        let bob_join = world.spawn_frames_for(&bob, "Bob");
        assert_eq!(frame_count(&bob_join, PACKET_ADD_ENTITY), 1);
        assert_eq!(frame_count(&bob_join, PACKET_PLAYER_INFO_UPDATE), 1);
        let alice_view = world.on_tick_for(&alice, 1);
        assert_eq!(frame_count(&alice_view, PACKET_ADD_ENTITY), 1);

        let bob_id = world.player_entity_id(&bob);
        let sword = Registry::get().item_id("minecraft:diamond_sword").unwrap();
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.inventory = Inventory::empty();
            let mut stack = ItemStack::new(sword, 1);
            stack.enchantments.push(ItemEnchantment {
                id: "sharpness".to_string(),
                level: 2,
            });
            session.inventory.slots[0] = stack;
            session.inventory.selected = 0;
            players.get_mut(&bob).unwrap().game_mode = GameMode::Survival;
            let _ = world.set_operator_for(Some(op), "Operator", true);
        }
        let mut attack = Vec::new();
        write_varint(&mut attack, bob_id);
        let hit = world.handle_inbound_for(&alice, &inbound(SERVERBOUND_ATTACK, &attack));
        assert_eq!(frame_count(&hit, PACKET_CONTAINER_SET_CONTENT), 1);
        let bob_view = world.on_tick_for(&bob, 2);
        assert_eq!(frame_count(&bob_view, PACKET_SET_HEALTH), 1);
        assert_eq!(world.session_snapshot(&bob).unwrap().survival.health, 9.5);
        assert!(!world.session_snapshot(&bob).unwrap().survival.dead);

        world.execute_command_for(&op, "gamerule pvp false");
        let blocked = world.handle_inbound_for(&alice, &inbound(SERVERBOUND_ATTACK, &attack));
        assert_eq!(frame_count(&blocked, PACKET_CONTAINER_SET_CONTENT), 1);
        assert_eq!(world.session_snapshot(&bob).unwrap().survival.health, 9.5);
        let bob_tick3 = world.on_tick_for(&bob, 3);
        assert_eq!(
            frame_count(&bob_tick3, PACKET_SET_HEALTH),
            0,
            "frames: {:?}",
            bob_tick3.iter().map(|(name, _)| *name).collect::<Vec<_>>()
        );
        assert_eq!(world.session_snapshot(&bob).unwrap().survival.health, 9.5);

        world.on_exit(&bob);
        let alice_after = world.on_tick_for(&alice, 2);
        assert_eq!(frame_count(&alice_after, PACKET_REMOVE_ENTITIES), 1);
        assert_eq!(frame_count(&alice_after, PACKET_PLAYER_INFO_REMOVE), 1);
    }

    #[test]
    fn death_broadcasts_death_screen_and_system_message() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(636);
        world.spawn_frames_for(&alice, "Alice");
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
        }
        let reply = world.execute_command_for(&alice, "kill");
        assert_eq!(frame_count(&reply, PACKET_PLAYER_COMBAT_KILL), 1);
        assert_eq!(frame_count(&reply, PACKET_GAME_EVENT), 1);
        assert!(system_texts(&reply).join("\n").contains("died"));
    }

    #[test]
    fn beacon_pyramid_applies_primary_effect_and_consumes_payment() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(635);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let iron_block = registry.item_id("minecraft:iron_block").unwrap();
        let iron_block_state =
            u32::try_from(registry.item(iron_block).unwrap().block_state_id).unwrap();
        for dx in -1..=1 {
            for dz in -1..=1 {
                world.set_block_in(OVERWORLD, 8 + dx, 63, 8 + dz, iron_block_state);
            }
        }
        let beacon_item = registry.item_id("minecraft:beacon").unwrap();
        let beacon_state = u32::try_from(registry.item(beacon_item).unwrap().block_state_id).unwrap();
        world.set_block_in(OVERWORLD, 8, 64, 8, beacon_state);
        assert!(world.block_entity(OVERWORLD, 8, 64, 8).is_some());
        let ingot = registry.item_id("minecraft:iron_ingot").unwrap();
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.inventory = Inventory::empty();
            session.inventory.cursor = ItemStack::new(ingot, 2);
            session.position = (8.5, 64.0, 8.5);
        }
        let opened = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 1));
        assert_eq!(frame_count(&opened, PACKET_OPEN_SCREEN), 1);
        world.handle_inbound_for(&alice, &container_click(BEACON_WINDOW_ID, 0, 0));
        let entity = world.block_entity(OVERWORLD, 8, 64, 8).unwrap();
        let state = entity.beacon_state();
        assert_eq!(state.levels, 1);
        assert_eq!(entity.items(registry)[0].count, 2);

        let mut body = Vec::new();
        body.push(1);
        write_varint(&mut body, 4);
        body.push(0);
        let applied = world.handle_inbound_for(&alice, &inbound(SERVERBOUND_SET_BEACON, &body));
        assert!(
            applied
                .iter()
                .any(|(name, _)| *name == PACKET_UPDATE_MOB_EFFECT)
        );
        let entity = world.block_entity(OVERWORLD, 8, 64, 8).unwrap();
        let state = entity.beacon_state();
        assert_eq!(state.primary, Some(4));
        assert_eq!(state.secondary, None);
        assert_eq!(entity.items(registry)[0].count, 1);
        let strength = effects::effect_id("strength").unwrap();
        assert!(
            world
                .effect_snapshot(&alice)
                .iter()
                .any(|effect| effect.effect_id == strength)
        );
        let mut close = Vec::new();
        write_varint(&mut close, BEACON_WINDOW_ID);
        world.handle_inbound_for(&alice, &inbound(SERVERBOUND_CONTAINER_CLOSE, &close));
        assert!(world.active_beacon.lock().unwrap().get(&alice).is_none());
    }

    #[test]
    fn shift_click_moves_between_container_and_inventory() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(634);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let diamond = registry.item_id("minecraft:diamond").unwrap();
        let raw_iron = registry.item_id("minecraft:raw_iron").unwrap();
        let coal = registry.item_id("minecraft:coal").unwrap();
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.inventory = Inventory::empty();
            session.inventory.slots[9] = ItemStack::new(diamond, 5);
            session.inventory.slots[10] = ItemStack::new(raw_iron, 3);
            session.inventory.slots[11] = ItemStack::new(coal, 4);
        }
        let _ = world.open_ender_chest_for(&alice);
        // 末影箱 size=27：菜单槽 27 = 玩家背包索引 9。
        world.handle_inbound_for(
            &alice,
            &container_click_with_input(ENDER_CHEST_WINDOW_ID, 27, 0, 1),
        );
        {
            let snapshot = world.session_snapshot(&alice).unwrap();
            assert_eq!(snapshot.ender_chest[0].item, diamond);
            assert_eq!(snapshot.ender_chest[0].count, 5);
            assert!(snapshot.inventory.slots[9].is_empty());
        }
        world.handle_inbound_for(
            &alice,
            &container_click_with_input(ENDER_CHEST_WINDOW_ID, 0, 0, 1),
        );
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert!(snapshot.ender_chest.iter().all(ItemStack::is_empty));
        assert!(
            snapshot
                .inventory
                .slots
                .iter()
                .any(|stack| stack.item == diamond && stack.count == 5)
        );

        let _ = world.set_block_entity(OVERWORLD, BlockEntity::furnace(8, 63, 8, None));
        let _ = world.open_furnace_for(&alice, OVERWORLD, 8, 63, 8);
        // 熔炉 size=3：菜单槽 3 = 玩家背包索引 9；4 = 10；5 = 11。
        world.handle_inbound_for(
            &alice,
            &container_click_with_input(FURNACE_WINDOW_ID, 4, 0, 1),
        );
        world.handle_inbound_for(
            &alice,
            &container_click_with_input(FURNACE_WINDOW_ID, 5, 0, 1),
        );
        let state = world
            .block_entity(OVERWORLD, 8, 63, 8)
            .unwrap()
            .furnace_state(registry);
        assert_eq!(state.input.item, raw_iron);
        assert_eq!(state.input.count, 3);
        assert_eq!(state.fuel.item, coal);
        assert_eq!(state.fuel.count, 4);
    }

    #[test]
    fn ender_chest_stores_items_per_player_and_persists() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(632);
        let bob = Uuid::from_u128(633);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&bob, "Bob");
        let registry = Registry::get();
        let ender_item = registry.item_id("minecraft:ender_chest").unwrap();
        let ender_state = u32::try_from(registry.item(ender_item).unwrap().block_state_id).unwrap();
        world.set_block_in(OVERWORLD, 8, 64, 8, ender_state);
        let diamond = registry.item_id("minecraft:diamond").unwrap();
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.inventory = Inventory::empty();
            session.inventory.cursor = ItemStack::new(diamond, 5);
        }
        let opened = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 1));
        assert_eq!(frame_count(&opened, PACKET_OPEN_SCREEN), 1);
        assert_eq!(frame_count(&opened, PACKET_CONTAINER_SET_CONTENT), 1);
        let placed = world.handle_inbound_for(&alice, &container_click(ENDER_CHEST_WINDOW_ID, 0, 0));
        assert_eq!(frame_count(&placed, PACKET_CONTAINER_SET_CONTENT), 1);
        assert_eq!(
            world.session_snapshot(&alice).unwrap().ender_chest[0].item,
            diamond
        );
        assert_eq!(
            world.session_snapshot(&alice).unwrap().ender_chest[0].count,
            5
        );
        assert!(world.session_snapshot(&bob).unwrap().ender_chest.iter().all(ItemStack::is_empty));

        let mut close = Vec::new();
        write_varint(&mut close, ENDER_CHEST_WINDOW_ID);
        world.handle_inbound_for(&alice, &inbound(SERVERBOUND_CONTAINER_CLOSE, &close));
        assert!(!world.active_ender_chest.lock().unwrap().contains(&alice));

        let snapshot = world.session_snapshot(&alice).unwrap();
        let tag = crate::player::player_data_to_nbt(&snapshot, registry);
        let mut restored = PlayerSession::new("Alice", registry);
        assert!(crate::player::apply_player_data(&tag, registry, &mut restored));
        assert_eq!(restored.ender_chest[0].item, diamond);
        assert_eq!(restored.ender_chest[0].count, 5);
    }

    #[test]
    fn bed_use_at_night_skips_to_next_day() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(631);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let bed_item = registry.item_id("minecraft:red_bed").unwrap();
        let bed_state = u32::try_from(registry.item(bed_item).unwrap().block_state_id).unwrap();
        world.set_block_in(OVERWORLD, 8, 64, 8, bed_state);
        world.world_time.store(18_000, Ordering::Relaxed);
        let used = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 1));
        assert_eq!(frame_count(&used, PACKET_SET_TIME), 1);
        assert_eq!(world.world_time.load(Ordering::Relaxed), 24_000);
        assert!(system_texts(&used).join("\n").contains("已跳过夜晚"));

        world.world_time.store(6_000, Ordering::Relaxed);
        let day_used = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 2));
        assert_eq!(frame_count(&day_used, PACKET_SET_TIME), 0);
        assert_eq!(world.world_time.load(Ordering::Relaxed), 6_000);
    }

    #[test]
    fn bed_use_sets_respawn_point_and_respawns_there() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(623);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let bed_item = registry.item_id("minecraft:red_bed").unwrap();
        let bed_state = u32::try_from(registry.item(bed_item).unwrap().block_state_id).unwrap();
        world.set_block_in(OVERWORLD, 8, 64, 8, bed_state);

        let used = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 1));
        assert_eq!(frame_count(&used, PACKET_BLOCK_CHANGED_ACK), 1);
        assert!(system_texts(&used).join("\n").contains("重生点"));
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert_eq!(
            snapshot.spawn_point,
            Some((OVERWORLD.to_string(), 8, 64, 8))
        );
        let tag = crate::player::player_data_to_nbt(&snapshot, registry);
        let mut restored = PlayerSession::new("Alice", registry);
        assert!(crate::player::apply_player_data(&tag, registry, &mut restored));
        assert_eq!(restored.spawn_point, snapshot.spawn_point);

        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.survival.health = 0.0;
            session.survival.dead = true;
        }
        let respawn = world.respawn_for(&alice);
        assert_eq!(frame_count(&respawn, PACKET_RESPAWN), 1);
        let after = world.session_snapshot(&alice).unwrap();
        assert_eq!(after.dimension, OVERWORLD);
        assert_eq!((after.position.0, after.position.1, after.position.2), (8.5, 65.0, 8.5));

        let op = Uuid::from_u128(624);
        world.spawn_frames_for(&op, "Operator");
        assert!(world.set_operator_for(Some(op), "Operator", true));
        let denied = world.execute_command_for(&alice, "spawnpoint 4 70 6");
        assert!(system_texts(&denied).join("\n").contains("权限"));
        let set = world.execute_command_for(&op, "spawnpoint 4 70 6");
        assert!(system_texts(&set).join("\n").contains("(4, 70, 6)"));
        assert_eq!(
            world.session_snapshot(&op).unwrap().spawn_point,
            Some((OVERWORLD.to_string(), 4, 70, 6))
        );
    }

    #[test]
    fn command_suggestion_request_returns_matches_packet() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(630);
        world.spawn_frames_for(&alice, "Alice");
        let join_frames = world.spawn_frames_for(&alice, "Alice");
        assert_eq!(frame_count(&join_frames, PACKET_COMMANDS), 1);

        let mut body = Vec::new();
        write_varint(&mut body, 7);
        crate::codec::write_string(&mut body, "/gamemode s");
        let reply = world.handle_inbound_for(&alice, &inbound(SERVERBOUND_COMMAND_SUGGESTION, &body));
        assert_eq!(frame_count(&reply, PACKET_COMMAND_SUGGESTIONS), 1);
        let (_, payload) = reply
            .iter()
            .find(|(name, _)| *name == PACKET_COMMAND_SUGGESTIONS)
            .unwrap();
        let mut cursor = 0;
        assert_eq!(read_varint(payload, &mut cursor), Some(7));
        assert_eq!(read_varint(payload, &mut cursor), Some(10));
        assert_eq!(read_varint(payload, &mut cursor), Some(1));
        assert_eq!(read_varint(payload, &mut cursor), Some(2));
        assert_eq!(
            read_string(payload, &mut cursor).as_deref(),
            Some("survival")
        );
    }

    #[test]
    fn bone_meal_grows_crop_and_consumes_item() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(629);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let wheat = registry.block_state_id("minecraft:wheat[age=0]").unwrap();
        world.set_block_in(OVERWORLD, 8, 64, 8, wheat);
        let bone_meal = registry.item_id("minecraft:bone_meal").unwrap();
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.inventory = Inventory::empty();
            session.inventory.slots[0] = ItemStack::new(bone_meal, 2);
            session.inventory.selected = 0;
        }
        let reply = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 5));
        assert_eq!(frame_count(&reply, PACKET_BLOCK_UPDATE), 1);
        assert_eq!(frame_count(&reply, PACKET_BLOCK_CHANGED_ACK), 1);
        let state = world.get_block_in(OVERWORLD, 8, 64, 8).unwrap();
        let name = registry.block_state_name(state).unwrap();
        let age: u8 = name
            .split("age=")
            .nth(1)
            .unwrap()
            .trim_end_matches(']')
            .parse()
            .unwrap();
        assert!((2..=5).contains(&age));
        assert_eq!(world.session_snapshot(&alice).unwrap().inventory.slots[0].count, 1);

        let ripe = registry.block_state_id("minecraft:wheat[age=7]").unwrap();
        world.set_block_in(OVERWORLD, 8, 64, 8, ripe);
        let reply = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 6));
        assert_eq!(frame_count(&reply, PACKET_BLOCK_UPDATE), 0);
        assert_eq!(frame_count(&reply, PACKET_BLOCK_CHANGED_ACK), 1);
        assert_eq!(world.session_snapshot(&alice).unwrap().inventory.slots[0].count, 1);
    }

    #[test]
    fn sign_edit_opens_editor_and_persists_lines() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(619);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let sign_item = registry.item_id("minecraft:oak_sign").unwrap();
        let sign_state = u32::try_from(registry.item(sign_item).unwrap().block_state_id).unwrap();
        world.set_block_in(OVERWORLD, 8, 64, 8, sign_state);
        assert!(world.block_entity(OVERWORLD, 8, 64, 8).is_some());

        let opened = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 1));
        assert_eq!(frame_count(&opened, PACKET_OPEN_SIGN_EDITOR), 1);
        assert_eq!(frame_count(&opened, PACKET_BLOCK_CHANGED_ACK), 1);

        let mut body = Vec::new();
        body.extend_from_slice(&pack_block_pos(8, 64, 8).to_be_bytes());
        for line in ["Hello", "", "A|B", "line4"] {
            crate::codec::write_string(&mut body, line);
        }
        write_varint(&mut body, 1);
        let updated = world.handle_inbound_for(&alice, &inbound(SERVERBOUND_SIGN_UPDATE, &body));
        assert!(
            updated
                .iter()
                .any(|(name, _)| *name == block_entities::PACKET_BLOCK_ENTITY_DATA)
        );
        let entity = world.block_entity(OVERWORLD, 8, 64, 8).unwrap();
        assert_eq!(entity.sign_lines(), ["Hello", "", "A|B", "line4"]);
    }

    #[test]
    fn anvil_combines_tools_renames_and_charges_levels() {
        use qexed_plugin_api::ItemEnchantment;

        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(616);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let sword = registry.item_id("minecraft:diamond_sword").unwrap();
        let mut left = ItemStack::new(sword, 1);
        left.damage = Some(100);
        left.enchantments.push(ItemEnchantment {
            id: "sharpness".to_string(),
            level: 1,
        });
        let mut right = ItemStack::new(sword, 1);
        right.damage = Some(100);
        right.enchantments.push(ItemEnchantment {
            id: "sharpness".to_string(),
            level: 1,
        });
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.xp_level = 10;
            session.xp_total = 0;
            session.xp_progress = 0.0;
            session.inventory.cursor = left;
        }

        let opened = world.open_anvil_for(&alice, OVERWORLD, 8, 63, 8);
        assert!(opened.iter().any(|(name, _)| *name == PACKET_OPEN_SCREEN));
        assert_eq!(ANVIL_WINDOW_ID, 24);
        assert_eq!(anvil::ANVIL_MENU_TYPE, 9);

        world.handle_inbound_for(&alice, &container_click(ANVIL_WINDOW_ID, 0, 0));
        world
            .players
            .lock()
            .unwrap()
            .get_mut(&alice)
            .unwrap()
            .inventory
            .cursor = right;
        world.handle_inbound_for(&alice, &container_click(ANVIL_WINDOW_ID, 1, 0));

        let mut body = Vec::new();
        crate::codec::write_string(&mut body, "Excalibur");
        let renamed = world.handle_inbound_for(&alice, &inbound(SERVERBOUND_RENAME_ITEM, &body));
        assert!(renamed.iter().any(|(name, _)| *name == PACKET_CONTAINER_SET_CONTENT));

        let taken = world.handle_inbound_for(&alice, &container_click(ANVIL_WINDOW_ID, 2, 0));
        assert!(taken.iter().any(|(name, _)| *name == PACKET_SET_EXPERIENCE));
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert_eq!(snapshot.inventory.cursor.item, sword);
        assert_eq!(snapshot.inventory.cursor.name, "Excalibur");
        assert_eq!(snapshot.inventory.cursor.damage, None);
        assert_eq!(
            snapshot.inventory.cursor.enchantments,
            vec![ItemEnchantment {
                id: "sharpness".to_string(),
                level: 2,
            }]
        );
        // base 2 + sharpness 升级 2 + 改名 1 = 5 级。
        assert_eq!(snapshot.xp_level, 5);
        assert_eq!(snapshot.xp_total, 55);
    }

    #[test]
    fn taking_smelting_output_grants_survival_experience() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(615);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let iron_ingot = registry.item_id("minecraft:iron_ingot").unwrap();
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
        }
        let mut furnace = BlockEntity::furnace(8, 63, 8, None);
        furnace.set_furnace_state(
            &FurnaceState {
                output: ItemStack::new(iron_ingot, 2),
                ..FurnaceState::default()
            },
            registry,
        );
        let _ = world.set_block_entity(OVERWORLD, furnace);
        let _ = world.open_furnace_for(&alice, OVERWORLD, 8, 63, 8);
        let reply = world.handle_inbound_for(&alice, &container_click(FURNACE_WINDOW_ID, 2, 0));
        assert!(
            reply
                .iter()
                .any(|(name, _)| *name == PACKET_SET_EXPERIENCE)
        );
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert_eq!(snapshot.xp_total, 1, "0.7 * 2 rounded to 1 experience");
        assert_eq!(snapshot.inventory.cursor.item, iron_ingot);
        assert_eq!(snapshot.inventory.cursor.count, 2);
    }

    #[test]
    fn blast_furnace_and_smoker_cook_at_double_speed() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(614);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let raw_iron = registry.item_id("minecraft:raw_iron").unwrap();
        let iron_ingot = registry.item_id("minecraft:iron_ingot").unwrap();
        let beef = registry.item_id("minecraft:beef").unwrap();
        let cooked_beef = registry.item_id("minecraft:cooked_beef").unwrap();
        let coal = registry.item_id("minecraft:coal").unwrap();

        let mut blast = BlockEntity::for_block_state(
            8,
            63,
            8,
            "minecraft:blast_furnace[facing=north,lit=false]",
        )
        .expect("blast furnace");
        blast.set_furnace_state(
            &FurnaceState {
                input: ItemStack::new(raw_iron, 1),
                fuel: ItemStack::new(coal, 1),
                ..FurnaceState::default()
            },
            registry,
        );
        let _ = world.set_block_entity(OVERWORLD, blast);

        let mut smoker = BlockEntity::for_block_state(
            9,
            63,
            8,
            "minecraft:smoker[facing=north,lit=false]",
        )
        .expect("smoker");
        smoker.set_furnace_state(
            &FurnaceState {
                input: ItemStack::new(beef, 1),
                fuel: ItemStack::new(coal, 1),
                ..FurnaceState::default()
            },
            registry,
        );
        let _ = world.set_block_entity(OVERWORLD, smoker);

        let mut furnace = BlockEntity::furnace(10, 63, 8, None);
        furnace.set_furnace_state(
            &FurnaceState {
                input: ItemStack::new(raw_iron, 1),
                fuel: ItemStack::new(coal, 1),
                ..FurnaceState::default()
            },
            registry,
        );
        let _ = world.set_block_entity(OVERWORLD, furnace);

        for tick in 1..=100 {
            world.on_tick_for(&alice, tick);
        }
        assert_eq!(
            world
                .block_entity(OVERWORLD, 8, 63, 8)
                .unwrap()
                .furnace_state(registry)
                .output
                .item,
            iron_ingot
        );
        assert_eq!(
            world
                .block_entity(OVERWORLD, 9, 63, 8)
                .unwrap()
                .furnace_state(registry)
                .output
                .item,
            cooked_beef
        );
        let control = world
            .block_entity(OVERWORLD, 10, 63, 8)
            .unwrap()
            .furnace_state(registry);
        assert!(control.output.is_empty());
        assert_eq!(control.cook_time, 100);

        for tick in 101..=200 {
            world.on_tick_for(&alice, tick);
        }
        assert_eq!(
            world
                .block_entity(OVERWORLD, 10, 63, 8)
                .unwrap()
                .furnace_state(registry)
                .output
                .item,
            iron_ingot
        );
    }

    #[test]
    fn redstone_lever_propagates_through_wire_to_lamp() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(616);
        world.spawn_frames_for(&alice, "Alice");
        let r = Registry::get();
        let state = |name: &str| r.block_state_id(name).expect("known block state");
        let power = |x: i32| -> u8 {
            let id = world.get_block(x, 64, 8).unwrap();
            let (_, props) = redstone::parse_state_name(r.block_state_name(id).unwrap());
            props.get("power").and_then(|v| v.parse().ok()).unwrap_or(0)
        };
        let lit = |x: i32| -> bool {
            let id = world.get_block(x, 64, 8).unwrap();
            let (_, props) = redstone::parse_state_name(r.block_state_name(id).unwrap());
            props.get("lit") == Some(&"true")
        };

        world.set_block(8, 64, 8, state("minecraft:lever[face=floor,facing=north,powered=false]"));
        for x in 9..=11 {
            world.set_block(x, 64, 8, state("minecraft:redstone_wire[east=up,north=up,power=0,south=up,west=up]"));
        }
        world.set_block(12, 64, 8, state("minecraft:redstone_lamp[lit=false]"));

        let toggled = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 1));
        assert_eq!(
            toggled
                .iter()
                .filter(|(name, _)| *name == PACKET_BLOCK_UPDATE)
                .count(),
            1
        );
        assert_eq!(
            r.block_state_name(world.get_block(8, 64, 8).unwrap()),
            Some("minecraft:lever[face=floor,facing=north,powered=true]")
        );
        world.on_tick_for(&alice, 1);
        assert_eq!((power(9), power(10), power(11)), (15, 14, 13));
        assert!(lit(12));

        // 关闭拉杆后信号归零、红石灯熄灭。
        world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 2));
        world.on_tick_for(&alice, 2);
        assert_eq!((power(9), power(10), power(11)), (0, 0, 0));
        assert!(!lit(12));
    }

    #[test]
    fn redstone_button_auto_releases_and_plate_activates_lamp() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(617);
        world.spawn_frames_for(&alice, "Alice");
        let r = Registry::get();
        let state = |name: &str| r.block_state_id(name).expect("known block state");

        world.set_block(8, 64, 8, state("minecraft:stone_button[face=floor,facing=north,powered=false]"));
        world.set_block(8, 65, 8, state("minecraft:redstone_lamp[lit=false]"));
        world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 1));
        assert_eq!(
            r.block_state_name(world.get_block(8, 64, 8).unwrap()),
            Some("minecraft:stone_button[face=floor,facing=north,powered=true]")
        );
        for tick in 1..=10 {
            world.on_tick_for(&alice, tick);
        }
        assert_eq!(
            r.block_state_name(world.get_block(8, 64, 8).unwrap()),
            Some("minecraft:stone_button[face=floor,facing=north,powered=false]")
        );

        // 压力板：玩家踩上后通电并点亮相邻红石灯（脚下方块为 y=63）。
        world.set_block(8, 63, 8, state("minecraft:stone_pressure_plate[powered=false]"));
        world.set_block(9, 63, 8, state("minecraft:redstone_lamp[lit=false]"));
        world.handle_inbound_for(&alice, &move_player(8.5, 64.0, 8.5, true));
        assert_eq!(
            r.block_state_name(world.get_block(8, 63, 8).unwrap()),
            Some("minecraft:stone_pressure_plate[powered=true]")
        );
        for tick in 11..=12 {
            world.on_tick_for(&alice, tick);
        }
        assert_eq!(
            r.block_state_name(world.get_block(9, 63, 8).unwrap()),
            Some("minecraft:redstone_lamp[lit=true]")
        );
        // 玩家离开后压力板复位并熄灭红石灯。
        world.handle_inbound_for(&alice, &move_player(24.5, 64.0, 8.5, true));
        assert_eq!(
            r.block_state_name(world.get_block(8, 63, 8).unwrap()),
            Some("minecraft:stone_pressure_plate[powered=false]")
        );
        for tick in 13..=14 {
            world.on_tick_for(&alice, tick);
        }
        assert_eq!(
            r.block_state_name(world.get_block(9, 63, 8).unwrap()),
            Some("minecraft:redstone_lamp[lit=false]")
        );
    }

    #[test]
    fn redstone_torch_inverts_adjacent_power_and_feeds_wire() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(618);
        world.spawn_frames_for(&alice, "Alice");
        let r = Registry::get();
        let state = |name: &str| r.block_state_id(name).expect("known block state");

        world.set_block(8, 64, 8, state("minecraft:stone"));
        world.set_block(8, 65, 8, state("minecraft:redstone_torch[lit=true]"));
        world.set_block(9, 65, 8, state("minecraft:redstone_wire[east=up,north=up,power=0,south=up,west=up]"));
        world.set_block(9, 66, 8, state("minecraft:stone"));
        world.set_block(8, 65, 9, state("minecraft:lever[face=wall,facing=north,powered=false]"));
        world.on_tick_for(&alice, 1);
        let wire_power = || -> u8 {
            let id = world.get_block(9, 65, 8).unwrap();
            let (_, props) = redstone::parse_state_name(r.block_state_name(id).unwrap());
            props.get("power").and_then(|v| v.parse().ok()).unwrap_or(0)
        };
        assert_eq!(
            r.block_state_name(world.get_block(8, 65, 8).unwrap()),
            Some("minecraft:redstone_torch[lit=true]")
        );
        let torch_signal = redstone::strong_signal(
            r.block_state_name(world.get_block_in(OVERWORLD, 8, 65, 8).unwrap())
                .unwrap(),
        );
        assert_eq!(torch_signal, 15);
        assert_eq!(
            wire_power(),
            15,
            "lit redstone torch powers adjacent wire; wire={:?}",
            r.block_state_name(world.get_block(9, 65, 8).unwrap())
        );

        // 打开相邻拉杆 → 火把熄灭（反相）→ 红石粉失电。
        world.handle_inbound_for(&alice, &use_item_on(0, (8, 65, 9), 1, 1));
        world.on_tick_for(&alice, 2);
        assert_eq!(
            r.block_state_name(world.get_block(8, 65, 8).unwrap()),
            Some("minecraft:redstone_torch[lit=false]")
        );
        assert_eq!(wire_power(), 0);

        // 关闭拉杆 → 火把重新点亮并恢复供电。
        world.handle_inbound_for(&alice, &use_item_on(0, (8, 65, 9), 1, 2));
        world.on_tick_for(&alice, 3);
        assert_eq!(
            r.block_state_name(world.get_block(8, 65, 8).unwrap()),
            Some("minecraft:redstone_torch[lit=true]")
        );
        assert_eq!(wire_power(), 15);
    }

    #[test]
    fn redstone_repeater_delays_and_powered_door_opens() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(619);
        world.spawn_frames_for(&alice, "Alice");
        let r = Registry::get();
        let state = |name: &str| r.block_state_id(name).expect("known block state");
        let props_at = |x: i32, y: i32, z: i32| -> HashMap<&'static str, String> {
            let id = world.get_block(x, y, z).unwrap();
            let (_, props) = redstone::parse_state_name(r.block_state_name(id).unwrap());
            props.into_iter().map(|(k, v)| (k, v.to_string())).collect()
        };

        world.set_block(8, 64, 8, state("minecraft:lever[face=floor,facing=north,powered=false]"));
        world.set_block(9, 64, 8, state("minecraft:redstone_wire[east=up,north=up,power=0,south=up,west=up]"));
        world.set_block(10, 64, 8, state("minecraft:repeater[delay=2,facing=east,locked=false,powered=false]"));
        world.set_block(11, 64, 8, state("minecraft:redstone_wire[east=up,north=up,power=0,south=up,west=up]"));
        world.set_block(12, 64, 8, state("minecraft:redstone_lamp[lit=false]"));
        world.set_block(8, 65, 8, state("minecraft:iron_door[facing=north,half=lower,hinge=left,open=false,powered=false]"));

        world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 1));
        world.on_tick_for(&alice, 1);
        assert_eq!(props_at(9, 64, 8).get("power").map(String::as_str), Some("15"));
        assert_eq!(props_at(10, 64, 8).get("powered").map(String::as_str), Some("false"));
        assert_eq!(props_at(11, 64, 8).get("power").map(String::as_str), Some("0"));
        assert_eq!(props_at(8, 65, 8).get("opened").map(String::as_str), None);
        assert_eq!(props_at(8, 65, 8).get("open").map(String::as_str), Some("true"));
        assert_eq!(props_at(8, 65, 8).get("powered").map(String::as_str), Some("true"));

        world.on_tick_for(&alice, 2);
        assert_eq!(props_at(10, 64, 8).get("powered").map(String::as_str), Some("false"));
        world.on_tick_for(&alice, 3);
        assert_eq!(props_at(10, 64, 8).get("powered").map(String::as_str), Some("true"));
        world.on_tick_for(&alice, 4);
        assert_eq!(props_at(11, 64, 8).get("power").map(String::as_str), Some("15"));
        assert_eq!(props_at(12, 64, 8).get("lit").map(String::as_str), Some("true"));
    }

    #[test]
    fn async_persist_flushes_dirty_chunks_and_survives_reload() {
        let _guard = TEST_LOCK.lock().unwrap();
        let save = std::env::temp_dir().join(format!(
            "qexed-async-persist-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&save);
        let world = test_world_with_save(save.clone());
        let alice = Uuid::from_u128(630);
        world.spawn_frames_for(&alice, "Alice");
        let stone = world.registry().block_state_id("minecraft:stone").unwrap();
        world.set_block(8, 64, 8, stone);

        let flushed = world.flush_dirty_chunks();
        assert!(
            save.join("region").join("r.0.0.mca").exists(),
            "flushed={flushed} dirty={} region_dir={:?}",
            world.dirty_chunk_count(),
            save.join("region")
        );
        assert_eq!(world.flush_dirty_chunks(), 0, "no duplicate writes after flush");
        world.on_exit(&alice);
        assert_eq!(world.dirty_chunk_count(), 0);

        let reloaded = test_world_with_save(save.clone());
        for shard in &reloaded.chunks {
            shard.lock().unwrap().clear();
        }
        reloaded.spawn_frames_for(&alice, "Alice");
        assert_eq!(reloaded.get_block(8, 64, 8), Some(stone));
        let _ = std::fs::remove_dir_all(&save);
    }

    #[test]
    fn water_spreads_horizontally_and_drains_without_source() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(621);
        world.spawn_frames_for(&alice, "Alice");
        let r = Registry::get();
        let stone = r.block_state_id("minecraft:stone").unwrap();
        let water0 = r.block_state_id("minecraft:water[level=0]").unwrap();
        let air = u32::from(AIR_STATE_ID);

        world.set_block(8, 63, 8, stone);
        world.set_block(8, 64, 8, water0);
        let frames = world.on_tick_for(&alice, 5);
        assert!(
            frames
                .iter()
                .any(|(name, _)| *name == PACKET_BLOCK_UPDATE)
        );
        assert_eq!(world.get_block(8, 64, 8), Some(water0));
        assert_eq!(world.get_block(9, 64, 8), r.block_state_id("minecraft:water[level=1]"));
        assert_eq!(world.get_block(8, 63, 8), Some(stone));

        // 移除源方块后，流动方块在无上游支撑时消散为空气。
        world.set_block(8, 64, 8, air);
        world.on_tick_for(&alice, 10);
        assert_eq!(world.get_block(9, 64, 8), Some(air));
    }

    #[test]
    fn random_tick_grows_sampled_crops_once_per_tick() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(620);
        world.spawn_frames_for(&alice, "Alice");
        let r = Registry::get();
        let wheat0 = r.block_state_id("minecraft:wheat[age=0]").unwrap();

        // 找到首个有随机刻命中的 tick 与采样点。
        let mut target = None;
        for tick in 1..=32_u64 {
            for (index, (x, y, z)) in
                random_ticks::sample_positions(tick, 0, 0, world.seed, 3).into_iter().enumerate()
            {
                let roll = random_ticks::pseudo_rand(
                    tick ^ ((x as u64) << 32) ^ ((z as u64) << 16) ^ (index as u64) ^ (world.seed as u64),
                );
                if (roll & 3) == 0 {
                    target = Some((tick, x, y, z));
                    break;
                }
            }
            if target.is_some() {
                break;
            }
        }
        let (tick, x, y, z) = target.expect("a sampled crop growth within 32 ticks");
        world.set_block(x, y, z, wheat0);
        let frames = world.on_tick_for(&alice, tick);
        assert!(
            frames
                .iter()
                .any(|(name, _)| *name == PACKET_BLOCK_UPDATE)
        );
        assert_eq!(
            r.block_state_name(world.get_block(x, y, z).unwrap()),
            Some("minecraft:wheat[age=1]")
        );
        // 同一 tick 不重复推进。
        world.on_tick_for(&alice, tick);
        assert_eq!(
            r.block_state_name(world.get_block(x, y, z).unwrap()),
            Some("minecraft:wheat[age=1]")
        );

        // 直接催熟到成熟后不再变化。
        let ripe = r.block_state_id("minecraft:wheat[age=7]").unwrap();
        world.set_block(x, y, z, ripe);
        assert!(!world.grow_crop_at(OVERWORLD, x, y, z));
        assert_eq!(world.get_block(x, y, z), Some(ripe));
    }

    #[test]
    fn rules_commands_and_gameplay_effects() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(611);
        let bob = Uuid::from_u128(612);
        let op = Uuid::from_u128(613);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&bob, "Bob");
        world.spawn_frames_for(&op, "Operator");
        assert!(world.set_operator_for(Some(op), "Operator", true));

        // 权限门禁：非 OP 不能修改规则。
        let denied = world.execute_command_for(&alice, "difficulty hard");
        assert!(system_texts(&denied).join("\n").contains("权限"));
        assert_eq!(world.rules_snapshot().difficulty_name(), "normal");

        // 难度查询/设置/非法值。
        let query = world.execute_command_for(&op, "difficulty");
        assert!(system_texts(&query).join("\n").contains("normal"));
        let set = world.execute_command_for(&op, "difficulty hard");
        assert!(system_texts(&set).join("\n").contains("hard"));
        assert_eq!(world.rules_snapshot().difficulty_name(), "hard");
        let bad = world.execute_command_for(&op, "difficulty nightmare");
        assert!(system_texts(&bad).join("\n").contains("无效难度"));
        assert!(world.set_difficulty("nightmare").is_err());

        // gamerule 设置/查询/列表/未知规则。
        let set = world.execute_command_for(&op, "gamerule naturalRegeneration false");
        assert!(system_texts(&set).join("\n").contains("false"));
        assert!(!world.rules_snapshot().natural_regeneration);
        let query = world.execute_command_for(&op, "gamerule naturalRegeneration");
        assert!(system_texts(&query).join("\n").contains("false"));
        let list = world.execute_command_for(&op, "gamerule");
        let list_text = system_texts(&list).join("\n");
        assert!(
            list_text.contains("keepInventory"),
            "gamerule list output: {list_text:?}"
        );
        assert!(list_text.contains("randomTickSpeed = 3"));
        let speed = world.execute_command_for(&op, "gamerule randomTickSpeed 6");
        assert!(system_texts(&speed).join("\n").contains("6"));
        assert_eq!(world.rules_snapshot().random_tick_speed, 6);
        let bad_speed = world.execute_command_for(&op, "gamerule randomTickSpeed true");
        assert!(system_texts(&bad_speed).join("\n").contains("需要整数值"));
        let query_speed = world.execute_command_for(&op, "gamerule randomTickSpeed");
        assert!(system_texts(&query_speed).join("\n").contains("6"));
        let unknown = world.execute_command_for(&op, "gamerule bogus true");
        assert!(system_texts(&unknown).join("\n").contains("未知游戏规则"));

        // fallDamage=false 时落地不掉血；开启后正常计算摔落伤害。
        world.execute_command_for(&op, "gamerule fallDamage false");
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.survival.health = 20.0;
            session.survival.food = 20;
        }
        world.handle_inbound_for(&alice, &move_player(8.5, 80.0, 8.5, false));
        world.handle_inbound_for(&alice, &move_player(8.5, 64.0, 8.5, true));
        assert_eq!(
            world.session_snapshot(&alice).unwrap().survival.health,
            20.0
        );
        world.execute_command_for(&op, "gamerule fallDamage true");
        world.handle_inbound_for(&alice, &move_player(8.5, 80.0, 8.5, false));
        world.handle_inbound_for(&alice, &move_player(8.5, 64.0, 8.5, true));
        assert!(world.session_snapshot(&alice).unwrap().survival.health < 20.0);

        // naturalRegeneration=false 不回血；开启后 80 tick 回复 1 点。
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.survival.health = 10.0;
            session.survival.food = 20;
            session.survival.regen_ticks = 0;
            session.survival.fall_start_y = None;
        }
        for tick in 1..=90 {
            world.on_tick_for(&alice, tick);
        }
        assert_eq!(
            world.session_snapshot(&alice).unwrap().survival.health,
            10.0
        );
        world.execute_command_for(&op, "gamerule naturalRegeneration true");
        for tick in 91..=190 {
            world.on_tick_for(&alice, tick);
        }
        assert_eq!(
            world.session_snapshot(&alice).unwrap().survival.health,
            11.0
        );

        // doDaylightCycle=false 时时间冻结（仍下发 set_time）。
        world.execute_command_for(&op, "gamerule doDaylightCycle false");
        world.world_time.store(1000, Ordering::Relaxed);
        let frozen = world.on_tick_for(&op, 25);
        assert_eq!(world.world_time.load(Ordering::Relaxed), 1000);
        assert!(frozen.iter().any(|(name, _)| *name == PACKET_SET_TIME));
        world.execute_command_for(&op, "gamerule doDaylightCycle true");
        let advanced = world.on_tick_for(&op, 50);
        assert_eq!(world.world_time.load(Ordering::Relaxed), 1020);
        assert!(advanced.iter().any(|(name, _)| *name == PACKET_SET_TIME));

        // keepInventory=false 死亡清空背包；true 时保留。
        let apple = world.registry.item_id("minecraft:apple").unwrap();
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.survival.health = 20.0;
            session.survival.dead = false;
            session.death_notified = false;
            let slot = session.inventory.selected_index();
            session.inventory.set(slot, ItemStack::new(apple, 2));
        }
        let _ = world.execute_command_for(&alice, "kill");
        assert!(
            world
                .session_snapshot(&alice)
                .unwrap()
                .inventory
                .slots
                .iter()
                .all(ItemStack::is_empty)
        );
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&bob).unwrap();
            session.game_mode = GameMode::Survival;
            session.survival.health = 20.0;
            session.survival.dead = false;
            session.death_notified = false;
            let slot = session.inventory.selected_index();
            session.inventory.set(slot, ItemStack::new(apple, 2));
        }
        world.execute_command_for(&op, "gamerule keepInventory true");
        let _ = world.execute_command_for(&bob, "kill");
        let bob_session = world.session_snapshot(&bob).unwrap();
        assert!(
            bob_session
                .inventory
                .slots
                .iter()
                .any(|stack| stack.item == apple && stack.count == 2)
        );
    }

    #[test]
    fn enchant_command_applies_component_to_selected_item() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(631);
        world.spawn_frames_for(&alice, "Alice");
        assert!(world.set_operator_for(Some(alice), "Alice", true));
        let sword = world.registry().item_id("minecraft:diamond_sword").unwrap();
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            let slot = session.inventory.selected_index();
            session.inventory.set(slot, ItemStack::new(sword, 1));
        }
        let reply = world.execute_command_for(&alice, "enchant sharpness 9");
        assert!(
            reply
                .iter()
                .any(|(name, _)| *name == PACKET_CONTAINER_SET_CONTENT)
        );
        let snapshot = world.session_snapshot(&alice).unwrap();
        let stack = snapshot.inventory.get(snapshot.inventory.selected_index());
        assert_eq!(stack.enchantments.len(), 1);
        assert_eq!(stack.enchantments[0].id, "sharpness");
        assert_eq!(stack.enchantments[0].level, 5);

        let denied = world.execute_command_for(&alice, "enchant fortune 3");
        assert!(system_texts(&denied).join("\n").contains("无法将"));
        assert_eq!(
            world
                .session_snapshot(&alice)
                .unwrap()
                .inventory
                .get(snapshot.inventory.selected_index())
                .enchantments
                .len(),
            1
        );

        let _ = world.execute_command_for(&alice, "enchant unbreaking 3");
        let snapshot = world.session_snapshot(&alice).unwrap();
        let stack = snapshot.inventory.get(snapshot.inventory.selected_index());
        assert_eq!(stack.enchantments.len(), 2);
    }

    #[test]
    fn effect_commands_apply_periodic_effects_and_expire() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(624);
        let op = Uuid::from_u128(625);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&op, "Operator");
        assert!(world.set_operator_for(Some(op), "Operator", true));
        assert!(world.set_operator_for(Some(alice), "Alice", true));
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.survival.health = 10.0;
            session.survival.food = 20;
        }

        let applied = world.execute_command_for(&op, "effect give Alice regeneration 10 1");
        assert!(
            applied
                .iter()
                .any(|(name, _)| *name == PACKET_SYSTEM_CHAT)
        );
        assert_eq!(world.effect_snapshot(&alice).len(), 1);
        assert_eq!(world.effect_snapshot(&alice)[0].remaining_ticks, 200);
        let first_tick = world.on_tick_for(&alice, 1);
        assert!(
            first_tick
                .iter()
                .any(|(name, _)| *name == PACKET_UPDATE_MOB_EFFECT)
        );
        for tick in 2..=25 {
            world.on_tick_for(&alice, tick);
        }
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 11.0);
        assert_eq!(world.effect_snapshot(&alice)[0].remaining_ticks, 175);

        // 力量提升攻击伤害，清除后恢复默认。
        world.execute_command_for(&op, "effect give Alice strength 10 0");
        assert_eq!(world.session_snapshot(&alice).unwrap().attack_damage, 1.5);
        let cleared = world.execute_command_for(&alice, "effect clear");
        assert!(
            cleared
                .iter()
                .any(|(name, _)| *name == PACKET_REMOVE_MOB_EFFECT)
        );
        assert!(world.effect_snapshot(&alice).is_empty());
        assert_eq!(world.session_snapshot(&alice).unwrap().attack_damage, 1.0);

        // 瞬间治疗立即回血，不进入活跃效果表。
        world.execute_command_for(&op, "effect give Alice instant_health 0 2");
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 20.0);
        assert!(world.effect_snapshot(&alice).is_empty());

        // 效果到期发送 remove_mob_effect。
        let applied = world.apply_effect(&alice, 0, 0, 3);
        assert_eq!(
            applied
                .iter()
                .filter(|(name, _)| *name == PACKET_UPDATE_MOB_EFFECT)
                .count(),
            1
        );
        let mut expired = Vec::new();
        for tick in 26..=28 {
            expired.extend(world.tick_effects_for(&alice, tick));
        }
        assert_eq!(
            expired
                .iter()
                .filter(|(name, _)| *name == PACKET_REMOVE_MOB_EFFECT)
                .count(),
            1
        );
        assert!(world.effect_snapshot(&alice).is_empty());
    }

    #[test]
    fn difficulty_scales_fall_damage_and_disables_starvation_in_peaceful() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(622);
        let op = Uuid::from_u128(623);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&op, "Operator");
        assert!(world.set_operator_for(Some(op), "Operator", true));
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.survival.health = 20.0;
            session.survival.food = 20;
            session.survival.fall_start_y = None;
        }

        // 和平模式：摔落与饥饿不造成伤害。
        world.execute_command_for(&op, "difficulty peaceful");
        world.handle_inbound_for(&alice, &move_player(8.5, 80.0, 8.5, false));
        world.handle_inbound_for(&alice, &move_player(8.5, 64.0, 8.5, true));
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.survival.food = 0;
            session.survival.saturation = 0.0;
        }
        for tick in 1..=90 {
            world.on_tick_for(&alice, tick);
        }
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 20.0);

        // 简单模式：摔落伤害按 0.5 倍缩放（16 格落差 → 13 点 × 0.5 = 6.5）。
        world.execute_command_for(&op, "difficulty easy");
        world.handle_inbound_for(&alice, &move_player(8.5, 80.0, 8.5, false));
        world.handle_inbound_for(&alice, &move_player(8.5, 64.0, 8.5, true));
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 13.5);

        // 困难模式：摔落伤害按 1.5 倍缩放（至少 1 点）。
        world.execute_command_for(&op, "difficulty hard");
        {
            let mut players = world.players.lock().unwrap();
            players.get_mut(&alice).unwrap().survival.health = 20.0;
        }
        world.handle_inbound_for(&alice, &move_player(8.5, 80.0, 8.5, false));
        world.handle_inbound_for(&alice, &move_player(8.5, 64.0, 8.5, true));
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 0.5);
    }

    #[test]
    fn tool_wear_on_mining_and_attack_breaks_at_durability_limit() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(609);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let pickaxe = registry
            .item_id("minecraft:diamond_pickaxe")
            .expect("diamond pickaxe");
        let dirt_state = registry.block_state_id("minecraft:dirt").unwrap();
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            let slot = session.inventory.selected_index();
            session.inventory.set(slot, ItemStack::new(pickaxe, 1));
        }

        world.set_block_in(OVERWORLD, 8, 64, 8, dirt_state);
        let mut frames = Vec::new();
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            let _ = world.apply_break(&alice, session, 8, 64, 8, dirt_state, &mut frames);
            assert_eq!(
                session
                    .inventory
                    .get(session.inventory.selected_index())
                    .damage,
                Some(1)
            );
        }
        assert!(
            frames
                .iter()
                .any(|(name, _)| *name == PACKET_CONTAINER_SET_CONTENT)
        );

        // 达到耐久上限后工具损坏并从槽位移除。
        world.set_block_in(OVERWORLD, 8, 64, 8, dirt_state);
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            let slot = session.inventory.selected_index();
            let mut stack = session.inventory.get(slot);
            stack.damage = Some(1560);
            session.inventory.set(slot, stack);
            let mut frames = Vec::new();
            let _ = world.apply_break(&alice, session, 8, 64, 8, dirt_state, &mut frames);
            assert!(session.inventory.get(slot).is_empty());
        }

        // 攻击实体同样消耗主手工具耐久。
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            let slot = session.inventory.selected_index();
            session.inventory.set(slot, ItemStack::new(pickaxe, 1));
        }
        let mut body = Vec::new();
        write_varint(&mut body, 99);
        let reply = world.handle_inbound_for(&alice, &inbound(SERVERBOUND_ATTACK, &body));
        assert!(
            reply
                .iter()
                .any(|(name, _)| *name == PACKET_CONTAINER_SET_CONTENT)
        );
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert_eq!(
            snapshot
                .inventory
                .get(snapshot.inventory.selected_index())
                .damage,
            Some(1)
        );
    }

    #[test]
    fn golden_apple_applies_effects_and_milk_clears_them() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(627);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let golden_apple = registry.item_id("minecraft:golden_apple").unwrap();
        let milk = registry.item_id("minecraft:milk_bucket").unwrap();
        let bucket = registry.item_id("minecraft:bucket").unwrap();
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.inventory = Inventory::empty();
            session.inventory.slots[0] = ItemStack::new(golden_apple, 1);
            session.inventory.selected = 0;
            session.survival.food = 10;
        }
        world.handle_inbound_for(&alice, &use_item(0, 0));
        let effects_list = world.effect_snapshot(&alice);
        assert!(
            effects_list
                .iter()
                .any(|effect| effect.effect_id == effects::effect_id("absorption").unwrap())
        );
        assert!(
            effects_list
                .iter()
                .any(|effect| effect.effect_id == effects::effect_id("regeneration").unwrap())
        );
        assert!(world.session_snapshot(&alice).unwrap().inventory.slots[0].is_empty());

        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.survival.food = crate::player::MAX_FOOD;
            session.inventory.slots[0] = ItemStack::new(milk, 1);
        }
        world.handle_inbound_for(&alice, &use_item(0, 1));
        assert!(world.effect_snapshot(&alice).is_empty());
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert!(
            snapshot
                .inventory
                .slots
                .iter()
                .any(|stack| stack.item == bucket && stack.count == 1)
        );
    }

    #[test]
    fn food_consumption_restores_food_and_consumes_selected_stack() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(608);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let apple = registry.item_id("minecraft:apple").expect("apple item");
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.survival.food = 10;
            session.survival.saturation = 0.0;
            let slot = session.inventory.selected_index();
            session.inventory.set(slot, ItemStack::new(apple, 2));
        }

        let reply = world.handle_inbound_for(&alice, &use_item(0, 1));
        assert_eq!(frame_count(&reply, PACKET_SET_HEALTH), 1);
        assert_eq!(frame_count(&reply, PACKET_CONTAINER_SET_CONTENT), 1);
        assert_eq!(frame_count(&reply, PACKET_BLOCK_CHANGED_ACK), 1);
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert_eq!(snapshot.survival.food, 14);
        assert!(snapshot.survival.saturation >= 2.4 - f32::EPSILON);
        assert_eq!(
            snapshot.inventory.get(snapshot.inventory.selected_index()).count,
            1
        );

        // 再次进食：饥饿值 18，物品耗尽。
        let reply = world.handle_inbound_for(&alice, &use_item(0, 2));
        assert_eq!(frame_count(&reply, PACKET_SET_HEALTH), 1);
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert_eq!(snapshot.survival.food, 18);
        assert!(
            snapshot
                .inventory
                .get(snapshot.inventory.selected_index())
                .is_empty()
        );

        // 饥饿值已满时不消耗食物。
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.survival.food = crate::player::MAX_FOOD;
            let slot = session.inventory.selected_index();
            session.inventory.set(slot, ItemStack::new(apple, 1));
        }
        let reply = world.handle_inbound_for(&alice, &use_item(0, 3));
        assert!(reply.is_empty());
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert_eq!(
            snapshot.inventory.get(snapshot.inventory.selected_index()).count,
            1
        );

        // 非食物不触发消耗。
        let stone = registry.item_id("minecraft:stone").unwrap();
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.survival.food = 10;
            let slot = session.inventory.selected_index();
            session.inventory.set(slot, ItemStack::new(stone, 1));
        }
        let reply = world.handle_inbound_for(&alice, &use_item(0, 4));
        assert!(reply.is_empty());
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert_eq!(snapshot.survival.food, 10);
    }

    #[test]
    fn hopper_pulls_pushes_and_respects_cooldown() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(607);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let diamond = registry.item_id("minecraft:diamond").unwrap();

        let mut top = BlockEntity::chest(8, 65, 8, 27, None);
        top.set_items(&[ItemStack::new(diamond, 3)], registry);
        let _ = world.set_block_entity(OVERWORLD, top);
        let _ = world.set_block_entity(OVERWORLD, BlockEntity::for_block_state(8, 64, 8, "minecraft:hopper[facing=down,enabled=true]").expect("hopper"));
        let _ = world.set_block_entity(OVERWORLD, BlockEntity::chest(8, 63, 8, 27, None));

        let counts = || {
            let top = world
                .block_entity(OVERWORLD, 8, 65, 8)
                .unwrap()
                .items(registry);
            let hopper = world
                .block_entity(OVERWORLD, 8, 64, 8)
                .unwrap()
                .items(registry);
            let bottom = world
                .block_entity(OVERWORLD, 8, 63, 8)
                .unwrap()
                .items(registry);
            let count = |items: &[ItemStack]| -> i32 {
                items
                    .iter()
                    .filter(|stack| stack.item == diamond)
                    .map(|stack| stack.count)
                    .sum()
            };
            (count(&top), count(&hopper), count(&bottom))
        };

        // tick 1：空漏斗从上方箱子抽取 1 个，并设置 8 tick 冷却。
        world.on_tick_for(&alice, 1);
        assert_eq!(counts(), (2, 1, 0));
        assert_eq!(
            world
                .block_entity(OVERWORLD, 8, 64, 8)
                .unwrap()
                .hopper_cooldown(),
            8
        );

        // tick 2..8：冷却递减，不传输。
        for tick in 2..=8 {
            world.on_tick_for(&alice, tick);
        }
        assert_eq!(counts(), (2, 1, 0));

        // tick 9：冷却归零，向下方箱子输出 1 个。
        world.on_tick_for(&alice, 9);
        assert_eq!(counts(), (2, 0, 1));

        // tick 10..17：再次冷却归零后从上方抽取 1 个。
        for tick in 10..=17 {
            world.on_tick_for(&alice, tick);
        }
        assert_eq!(counts(), (1, 1, 1));

        // 重复 tick 不重复推进。
        world.on_tick_for(&alice, 17);
        assert_eq!(counts(), (1, 1, 1));
    }

    #[test]
    fn furnace_and_crafting_table_open_on_use_item_on() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(606);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();

        // 放置熔炉方块自动创建方块实体；右键打开熔炉窗口并绑定坐标。
        let furnace_item = registry.item_id("minecraft:furnace").expect("furnace item");
        let furnace_state = u32::try_from(registry.item(furnace_item).unwrap().block_state_id)
            .expect("furnace block state");
        world.set_block_in(OVERWORLD, 8, 64, 8, furnace_state);
        assert!(world.block_entity(OVERWORLD, 8, 64, 8).is_some());
        let opened = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 1));
        assert_eq!(frame_count(&opened, crate::codec::PACKET_OPEN_SCREEN), 1);
        assert_eq!(frame_count(&opened, PACKET_CONTAINER_SET_CONTENT), 1);
        assert_eq!(frame_count(&opened, PACKET_BLOCK_CHANGED_ACK), 1);
        assert!(world.active_furnace.lock().unwrap().contains_key(&alice));

        let mut close_body = Vec::new();
        write_varint(&mut close_body, FURNACE_WINDOW_ID);
        let clicked = world.handle_inbound_for(&alice, &container_click(FURNACE_WINDOW_ID, 4, 0));
        assert_eq!(frame_count(&clicked, PACKET_CONTAINER_SET_CONTENT), 1);
        let closed =
            world.handle_inbound_for(&alice, &inbound(SERVERBOUND_CONTAINER_CLOSE, &close_body));
        assert!(closed.is_empty());
        assert!(!world.active_furnace.lock().unwrap().contains_key(&alice));

        // 工作台方块右键打开 3×3 工作台窗口。
        let table_item = registry
            .item_id("minecraft:crafting_table")
            .expect("crafting table item");
        let table_state = u32::try_from(registry.item(table_item).unwrap().block_state_id)
            .expect("crafting table block state");
        world.set_block_in(OVERWORLD, 9, 64, 8, table_state);
        let opened = world.handle_inbound_for(&alice, &use_item_on(0, (9, 64, 8), 1, 2));
        assert_eq!(frame_count(&opened, crate::codec::PACKET_OPEN_SCREEN), 1);
        assert_eq!(frame_count(&opened, PACKET_CONTAINER_SET_CONTENT), 1);
        assert_eq!(frame_count(&opened, PACKET_BLOCK_CHANGED_ACK), 1);
    }

    #[test]
    fn entity_behavior_tick_moves_damages_and_removes_managed_entities() {
        struct TestBehavior;
        impl qexed_sdk_core::Behavior for TestBehavior {
            fn tick_batch(&self, ctx: &mut BehaviorCtx<'_>, entities: &mut [EntityState]) {
                for (index, entity) in entities.iter_mut().enumerate() {
                    if !entity.alive {
                        continue;
                    }
                    entity.pos[0] += 1.0;
                    entity.yaw = 45.0;
                    if ctx.tick == 2 && index == 0 {
                        ctx.commands.push(CoreCommand::Damage {
                            entity_id: entity.entity_id,
                            amount: 100.0,
                            source_raw_id: entity.type_raw_id,
                        });
                    }
                }
            }
        }

        let _guard = TEST_LOCK.lock().unwrap();
        let core = CoreSdk::new();
        let world = PlayWorld::with_menus(core.clone(), 0, None, Menus::default());
        for cx in -1..=1 {
            for cz in -1..=1 {
                let data = ChunkData::from_nbt(&air_chunk_nbt(cx, cz), world.registry()).unwrap();
                world.insert_chunk(OVERWORLD, cx, cz, data);
            }
        }
        let alice = Uuid::from_u128(503);
        let bob = Uuid::from_u128(504);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&bob, "Bob");

        let raw_id = RawId::new(
            u32::try_from(
                world
                    .registry
                    .entity_type_id("minecraft:zombie")
                    .expect("zombie entity type"),
            )
            .expect("entity type id"),
        );
        let plugin = qexed_kernel::PluginId::new("test.ai");
        core.register_behavior(
            &plugin,
            raw_id,
            qexed_sdk_core::SlotKind::Tick,
            qexed_sdk_core::BehaviorOp::Replace,
            1000,
            Arc::new(TestBehavior),
        )
        .expect("register behavior");
        assert!(core.resolve_behaviors().diagnostics.is_empty());

        for (key, x) in [("z1", 10.5), ("z2", 20.5)] {
            world.apply_external_actions(
                &alice,
                vec![ExternalAction::EntityUpsert {
                    key: key.to_string(),
                    dimension: OVERWORLD.to_string(),
                    entity_type: "minecraft:zombie".to_string(),
                    x,
                    y: 64.0,
                    z: 8.5,
                    yaw: 0.0,
                    pitch: 0.0,
                    display_name: String::new(),
                    main_hand_event: String::new(),
                    off_hand_event: String::new(),
                    attack_event: String::new(),
                }],
            );
        }

        // tick=1：实体批量 AI 移动 +1 格，两玩家均收到 teleport_entity（同 tick 只推进一次）。
        let alice_tick = world.on_tick_for(&alice, 1);
        assert_eq!(frame_count(&alice_tick, PACKET_TELEPORT_ENTITY), 2);
        let bob_tick = world.on_tick_for(&bob, 1);
        assert_eq!(frame_count(&bob_tick, PACKET_TELEPORT_ENTITY), 2);
        {
            let entities = world.entities.lock().unwrap();
            assert_eq!(entities["z1"].x, 11.5);
            assert_eq!(entities["z2"].x, 21.5);
            assert_eq!(entities["z1"].yaw, 45.0);
        }

        // tick=2：行为发 Damage 命令击杀其中一个实体并广播 remove_entities。
        let killed = world.on_tick_for(&alice, 2);
        assert_eq!(frame_count(&killed, PACKET_REMOVE_ENTITIES), 1);
        assert_eq!(frame_count(&killed, PACKET_TELEPORT_ENTITY), 1);
        let entities = world.entities.lock().unwrap();
        assert_eq!(entities.len(), 1);
        let survivor = entities.values().next().unwrap();
        assert!(
            survivor.x == 12.5 || survivor.x == 22.5,
            "unexpected survivor x: {}",
            survivor.x
        );
        drop(entities);

        // 无新 tick 时不重复推进。
        let repeated = world.on_tick_for(&alice, 2);
        assert_eq!(frame_count(&repeated, PACKET_TELEPORT_ENTITY), 0);
        assert_eq!(frame_count(&repeated, PACKET_REMOVE_ENTITIES), 0);
    }

    #[test]
    fn block_step_use_item_on_and_npc_interact_route_to_bridge() {
        let _guard = TEST_LOCK.lock().unwrap();
        let events = Arc::new(StdMutex::new(Vec::<ExternalEvent>::new()));
        let recorded = events.clone();
        external_bridge::install_test_handler(move |event| {
            recorded.lock().unwrap().push(event.clone());
            match event {
                ExternalEvent::BlockStep { .. } => {
                    vec![ExternalAction::SystemMessage("stepped".into())]
                }
                ExternalEvent::UseItemOn { hand, .. } => {
                    vec![ExternalAction::SystemMessage(format!("used:{hand}"))]
                }
                ExternalEvent::NpcInteract { configured_event, .. } => {
                    vec![ExternalAction::SystemMessage(format!("npc:{configured_event}"))]
                }
                _ => Vec::new(),
            }
        });
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(305);
        world.spawn_frames_for(&alice, "Alice");
        events.lock().unwrap().clear();

        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        world.set_block_in(OVERWORLD, 8, -64, 8, stone).unwrap();

        let step = world.handle_inbound_for(&alice, &move_player(8.5, -63.0, 8.5, true));
        assert!(system_texts(&step).contains(&"stepped".to_string()));
        let step_events: Vec<_> = events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| matches!(e, ExternalEvent::BlockStep { .. }))
            .cloned()
            .collect();
        assert_eq!(step_events.len(), 1);
        assert!(matches!(
            &step_events[0],
            ExternalEvent::BlockStep { x: 8, y: -64, z: 8, block_state, .. }
                if *block_state == stone
        ));
        // 同一格不重复触发。
        let repeat = world.handle_inbound_for(&alice, &move_player(8.5, -63.0, 8.5, true));
        assert!(!system_texts(&repeat).contains(&"stepped".to_string()));

        // UseItemOn：插件返回动作时取消原版放置并补 block_changed_ack。
        let click = world.handle_inbound_for(&alice, &use_item_on(1, (8, -64, 8), 1, 7));
        assert!(system_texts(&click).contains(&"used:off_hand".to_string()));
        assert_eq!(frame_count(&click, PACKET_BLOCK_CHANGED_ACK), 1);
        assert_eq!(frame_count(&click, PACKET_BLOCK_UPDATE), 0);
        assert!(events.lock().unwrap().iter().any(|e| matches!(
            e,
            ExternalEvent::UseItemOn { hand, sequence: 7, .. } if hand == "off_hand"
        )));

        // 实体交互：main_hand / off_hand / attack 分别按配置事件派发。
        let upsert = world.apply_external_actions(
            &alice,
            vec![ExternalAction::EntityUpsert {
                key: "npc_token".into(),
                dimension: OVERWORLD.into(),
                entity_type: "minecraft:villager".into(),
                x: 9.5,
                y: 64.0,
                z: 9.5,
                yaw: 0.0,
                pitch: 0.0,
                display_name: "Token".into(),
                main_hand_event: "main_click".into(),
                off_hand_event: "off_click".into(),
                attack_event: "attack_hit".into(),
            }],
        );
        let entity_id = upsert
            .iter()
            .find(|(name, _)| *name == PACKET_ADD_ENTITY)
            .map(|(_, payload)| first_varint(payload))
            .unwrap();

        let interact_frame = |entity_id: i32, hand: i32| {
            let mut body = Vec::new();
            write_varint(&mut body, entity_id);
            write_varint(&mut body, hand);
            body.extend_from_slice(&[0u8; 24]);
            inbound(SERVERBOUND_INTERACT, &body)
        };
        let main = world.handle_inbound_for(&alice, &interact_frame(entity_id, 0));
        assert!(system_texts(&main).contains(&"npc:main_click".to_string()));
        assert!(events.lock().unwrap().iter().any(|e| matches!(
            e,
            ExternalEvent::NpcInteract { action, hand, configured_event, .. }
                if action == "main_click" && hand == "main_hand" && configured_event == "main_click"
        )));

        let off = world.handle_inbound_for(&alice, &interact_frame(entity_id, 1));
        assert!(system_texts(&off).contains(&"npc:off_click".to_string()));

        let mut attack = Vec::new();
        write_varint(&mut attack, entity_id);
        let hit = world.handle_inbound_for(&alice, &inbound(SERVERBOUND_ATTACK, &attack));
        assert!(system_texts(&hit).contains(&"npc:attack_hit".to_string()));
        assert!(events.lock().unwrap().iter().any(|e| matches!(
            e,
            ExternalEvent::NpcInteract { hand, .. } if hand == "attack"
        )));
        external_bridge::clear_test_handler();
    }

    #[test]
    fn player_attack_block_break_and_death_route_to_bridge() {
        let _guard = TEST_LOCK.lock().unwrap();
        let events = Arc::new(StdMutex::new(Vec::<ExternalEvent>::new()));
        let recorded = events.clone();
        let attack_mode = Arc::new(StdMutex::new(0u8));
        let mode = attack_mode.clone();
        external_bridge::install_test_handler(move |event| {
            recorded.lock().unwrap().push(event.clone());
            match event {
                ExternalEvent::PlayerAttack {
                    target_entity_id, ..
                } => {
                    let mut actions = vec![ExternalAction::SystemMessage("attack_hook".into())];
                    let result = match *mode.lock().unwrap() {
                        0 => ExternalAction::EntityAttackResult {
                            entity_id: target_entity_id,
                            cancel: false,
                            damage: Some(5.0),
                            knockback: None,
                            fire_ticks: None,
                        },
                        1 => ExternalAction::EntityAttackResult {
                            entity_id: target_entity_id,
                            cancel: true,
                            damage: Some(5.0),
                            knockback: None,
                            fire_ticks: None,
                        },
                        _ => ExternalAction::EntityAttackResult {
                            entity_id: target_entity_id,
                            cancel: false,
                            damage: None,
                            knockback: None,
                            fire_ticks: None,
                        },
                    };
                    actions.push(result);
                    actions
                }
                ExternalEvent::BlockBreak { .. } => {
                    vec![ExternalAction::SystemMessage("break_hook".into())]
                }
                ExternalEvent::NpcInteract { configured_event, .. } => {
                    vec![ExternalAction::SystemMessage(format!("npc:{configured_event}"))]
                }
                ExternalEvent::PlayerDeath { .. } => {
                    vec![ExternalAction::SystemMessage("death_hook".into())]
                }
                _ => Vec::new(),
            }
        });
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(315);
        let bob = Uuid::from_u128(316);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&bob, "Bob");
        let sword = world.registry.item_id("minecraft:diamond_sword").unwrap();
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            let slot = session.inventory.selected_index();
            session.inventory.set(slot, ItemStack::new(sword, 3));
        }
        events.lock().unwrap().clear();

        let upsert = world.apply_external_actions(
            &alice,
            vec![ExternalAction::EntityUpsert {
                key: "npc_target".into(),
                dimension: OVERWORLD.into(),
                entity_type: "minecraft:villager".into(),
                x: 10.5,
                y: 64.0,
                z: 10.5,
                yaw: 0.0,
                pitch: 0.0,
                display_name: "Target".into(),
                main_hand_event: "main_click".into(),
                off_hand_event: "off_click".into(),
                attack_event: "attack_hit".into(),
            }],
        );
        let entity_id = upsert
            .iter()
            .find(|(name, _)| *name == PACKET_ADD_ENTITY)
            .map(|(_, payload)| first_varint(payload))
            .unwrap();
        let entity_uuid = world.entities.lock().unwrap()["npc_target"].uuid;
        assert_eq!(world.entities.lock().unwrap()["npc_target"].health, 20.0);

        let attack_frame = |entity_id: i32| {
            let mut body = Vec::new();
            write_varint(&mut body, entity_id);
            inbound(SERVERBOUND_ATTACK, &body)
        };
        let hit = world.handle_inbound_for(&alice, &attack_frame(entity_id));
        assert!(system_texts(&hit).contains(&"attack_hook".to_string()));
        // 原有 NpcInteract attack_event 行为保留。
        assert!(system_texts(&hit).contains(&"npc:attack_hit".to_string()));
        let attack_events: Vec<_> = events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| matches!(e, ExternalEvent::PlayerAttack { .. }))
            .cloned()
            .collect();
        assert_eq!(attack_events.len(), 1);
        assert!(matches!(
            &attack_events[0],
            ExternalEvent::PlayerAttack {
                target,
                target_entity_id,
                target_uuid,
                target_player: None,
                weapon_item,
                weapon_count,
                damage,
                knockback,
                fire_ticks,
                ..
            } if target == "minecraft:villager"
                && *target_entity_id == entity_id
                && *target_uuid == entity_uuid
                && weapon_item == "minecraft:diamond_sword"
                && *weapon_count == 3
                && *damage == 1.0
                && *knockback == 0.0
                && *fire_ticks == 0
        ));
        assert_eq!(world.entities.lock().unwrap()["npc_target"].health, 15.0);

        // cancel:true 时插件动作仍执行，但不扣血。
        *attack_mode.lock().unwrap() = 1;
        let canceled = world.handle_inbound_for(&alice, &attack_frame(entity_id));
        assert!(system_texts(&canceled).contains(&"attack_hook".to_string()));
        assert!(system_texts(&canceled).contains(&"npc:attack_hit".to_string()));
        assert_eq!(world.entities.lock().unwrap()["npc_target"].health, 15.0);

        // 再命中三次扣至 0，实体移除并向同维度玩家广播 remove_entities。
        *attack_mode.lock().unwrap() = 0;
        let mut remove_frames = Vec::new();
        for _ in 0..3 {
            remove_frames.extend(world.handle_inbound_for(&alice, &attack_frame(entity_id)));
        }
        assert!(world.entities.lock().unwrap().is_empty());
        assert_eq!(frame_count(&remove_frames, PACKET_REMOVE_ENTITIES), 1);
        let bob_tick = world.on_tick_for(&bob, 1);
        assert_eq!(frame_count(&bob_tick, PACKET_REMOVE_ENTITIES), 1);

        // 生存破坏方块派发 BlockBreak，并应用插件返回的动作。
        events.lock().unwrap().clear();
        let grass = world.registry.block_state_id("minecraft:short_grass").unwrap();
        world.set_block_in(OVERWORLD, 8, -64, 8, grass).unwrap();
        let broken = world.handle_inbound_for(&alice, &player_action(0, (8, -64, 8), 10));
        assert!(system_texts(&broken).contains(&"break_hook".to_string()));
        let break_events: Vec<_> = events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| matches!(e, ExternalEvent::BlockBreak { .. }))
            .cloned()
            .collect();
        assert_eq!(break_events.len(), 1);
        assert!(matches!(
            &break_events[0],
            ExternalEvent::BlockBreak {
                x: 8,
                y: -64,
                z: 8,
                block_state,
                block_name,
                ..
            } if *block_state == grass && block_name == "minecraft:short_grass"
        ));
        // STOP_DESTROY_BLOCK 完成挖掘路径同样派发。
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        world.set_block_in(OVERWORLD, 9, -64, 9, stone).unwrap();
        let _ = world.handle_inbound_for(&alice, &player_action(0, (9, -64, 9), 11));
        std::thread::sleep(std::time::Duration::from_millis(80));
        let _ = world.handle_inbound_for(&alice, &player_action(3, (9, -64, 9), 12));
        assert_eq!(
            events
                .lock()
                .unwrap()
                .iter()
                .filter(|e| matches!(e, ExternalEvent::BlockBreak { .. }))
                .count(),
            2
        );

        // 死亡派发 PlayerDeath，保留死亡聊天与 respawn 行为。
        events.lock().unwrap().clear();
        let kill = world.apply_external_actions(&alice, vec![ExternalAction::DamagePlayer(100.0)]);
        assert!(system_texts(&kill).contains(&"death_hook".to_string()));
        assert!(events.lock().unwrap().iter().any(|e| matches!(
            e,
            ExternalEvent::PlayerDeath { player, cause }
                if player.username == "Alice" && cause == "unknown"
        )));
        let _ = world.handle_inbound_for(&alice, &inbound(SERVERBOUND_CLIENT_COMMAND, &[0]));
        let _ = world.execute_command_for(&alice, "/kill");
        assert_eq!(
            events
                .lock()
                .unwrap()
                .iter()
                .filter(|e| matches!(e, ExternalEvent::PlayerDeath { .. }))
                .count(),
            2
        );
        external_bridge::clear_test_handler();
    }

    #[test]
    fn entity_attack_result_keeps_following_actions() {
        let _guard = TEST_LOCK.lock().unwrap();
        let attack_mode = Arc::new(StdMutex::new(0u8));
        let mode = attack_mode.clone();
        external_bridge::install_test_handler(move |event| match event {
            ExternalEvent::PlayerAttack {
                target_entity_id, ..
            } => match *mode.lock().unwrap() {
                0 => vec![
                    ExternalAction::EntityAttackResult {
                        entity_id: target_entity_id,
                        cancel: true,
                        damage: Some(5.0),
                        knockback: None,
                        fire_ticks: None,
                    },
                    ExternalAction::SystemMessage("after-cancel".into()),
                ],
                1 => vec![
                    ExternalAction::EntityAttackResult {
                        entity_id: target_entity_id,
                        cancel: false,
                        damage: Some(5.0),
                        knockback: None,
                        fire_ticks: None,
                    },
                    ExternalAction::SystemMessage("after-hit".into()),
                ],
                _ => vec![
                    ExternalAction::SetBlock {
                        dimension: OVERWORLD.into(),
                        x: 12,
                        y: 64,
                        z: 12,
                        block: "minecraft:stone".into(),
                    },
                    ExternalAction::EntityAttackResult {
                        entity_id: target_entity_id,
                        cancel: true,
                        damage: Some(5.0),
                        knockback: None,
                        fire_ticks: None,
                    },
                    ExternalAction::SystemMessage("tail".into()),
                ],
            },
            _ => Vec::new(),
        });
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(317);
        world.spawn_frames_for(&alice, "Alice");
        let upsert = world.apply_external_actions(
            &alice,
            vec![ExternalAction::EntityUpsert {
                key: "npc_chain".into(),
                dimension: OVERWORLD.into(),
                entity_type: "minecraft:villager".into(),
                x: 10.5,
                y: 64.0,
                z: 10.5,
                yaw: 0.0,
                pitch: 0.0,
                display_name: "Chain".into(),
                main_hand_event: String::new(),
                off_hand_event: String::new(),
                attack_event: String::new(),
            }],
        );
        let entity_id = upsert
            .iter()
            .find(|(name, _)| *name == PACKET_ADD_ENTITY)
            .map(|(_, payload)| first_varint(payload))
            .unwrap();
        let attack_frame = |entity_id: i32| {
            let mut body = Vec::new();
            write_varint(&mut body, entity_id);
            inbound(SERVERBOUND_ATTACK, &body)
        };

        // cancel:true 只跳过扣血，不丢后续 SystemMessage。
        let canceled = world.handle_inbound_for(&alice, &attack_frame(entity_id));
        assert_eq!(world.entities.lock().unwrap()["npc_chain"].health, 20.0);
        assert!(system_texts(&canceled).contains(&"after-cancel".to_string()));

        // cancel:false 扣血后仍处理后续 SystemMessage。
        *attack_mode.lock().unwrap() = 1;
        let hit = world.handle_inbound_for(&alice, &attack_frame(entity_id));
        assert_eq!(world.entities.lock().unwrap()["npc_chain"].health, 15.0);
        assert!(system_texts(&hit).contains(&"after-hit".to_string()));

        // SetBlock 在 EntityAttackResult 之前：编辑块先 flush，后续 tail 消息不丢失。
        *attack_mode.lock().unwrap() = 2;
        let chained = world.handle_inbound_for(&alice, &attack_frame(entity_id));
        assert_eq!(world.entities.lock().unwrap()["npc_chain"].health, 15.0);
        assert!(system_texts(&chained).contains(&"tail".to_string()));
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        assert_eq!(world.get_block_in(OVERWORLD, 12, 64, 12), Some(stone));
        assert_eq!(frame_count(&chained, PACKET_BLOCK_UPDATE), 1);
        external_bridge::clear_test_handler();
    }

    #[test]
    fn cross_dimension_teleport_streams_target_chunks_without_default_spawn() {
        let _guard = TEST_LOCK.lock().unwrap();
        external_bridge::install_test_handler(|_| Vec::new());
        let world = PlayWorld::with_menus(CoreSdk::default(), 1, None, Menus::default());
        let alice = Uuid::from_u128(310);
        world.spawn_frames_for(&alice, "Alice");
        let dim = "qexed:tictactoe_game";
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();

        // 在目标相邻区块 (128,128) 预放方块，验证后续 tick 能继续下发该缓存区块。
        assert_eq!(
            world.set_block_in(dim, 2048, -51, 2048, stone),
            Some(u32::from(AIR_STATE_ID))
        );

        let frames = world.apply_external_actions(
            &alice,
            vec![ExternalAction::Teleport {
                dimension: dim.into(),
                x: 2049.5,
                y: -51.0,
                z: 2046.5,
                yaw: Some(90.0),
                pitch: Some(-5.0),
            }],
        );
        assert_eq!(frame_count(&frames, PACKET_RESPAWN), 1);
        assert_eq!(frame_count(&frames, PACKET_CHUNK_BATCH_START), 1);
        assert_eq!(frame_count(&frames, PACKET_CHUNK_BATCH_FINISHED), 1);
        assert_eq!(frame_count(&frames, PACKET_FORGET_LEVEL_CHUNK), 0);
        assert_eq!(frame_count(&frames, PACKET_LEVEL_CHUNK_WITH_LIGHT), 1);
        let chunk_coords: Vec<(i32, i32)> = frames
            .iter()
            .filter(|(name, _)| *name == PACKET_LEVEL_CHUNK_WITH_LIGHT)
            .map(|(_, payload)| {
                (
                    i32::from_be_bytes(payload[0..4].try_into().unwrap()),
                    i32::from_be_bytes(payload[4..8].try_into().unwrap()),
                )
            })
            .collect();
        assert_eq!(chunk_coords, vec![(128, 127)]);
        assert_eq!(
            frames
                .iter()
                .find(|(name, _)| *name == PACKET_CHUNK_BATCH_FINISHED)
                .map(|(_, payload)| payload.as_slice()),
            Some(&[1][..])
        );

        let pos_payload = frames
            .iter()
            .find(|(name, _)| *name == PACKET_PLAYER_POSITION)
            .map(|(_, payload)| payload.as_slice())
            .unwrap();
        let mut idx = 1; // teleportId varint
        assert_eq!(read_f64_be(pos_payload, &mut idx), Some(2049.5));
        assert_eq!(read_f64_be(pos_payload, &mut idx), Some(-51.0));
        assert_eq!(read_f64_be(pos_payload, &mut idx), Some(2046.5));
        for _ in 0..3 {
            assert_eq!(read_f64_be(pos_payload, &mut idx), Some(0.0));
        }
        assert_eq!(read_f32_be(pos_payload, &mut idx), Some(90.0));
        assert_eq!(read_f32_be(pos_payload, &mut idx), Some(-5.0));

        let snap = world.session_snapshot(&alice).unwrap();
        assert_eq!(snap.dimension, dim);
        assert_eq!(snap.center, (128, 127));
        assert_eq!(snap.position, (2049.5, -51.0, 2046.5));
        assert_eq!(snap.yaw, 90.0);
        assert_eq!(snap.pitch, -5.0);
        assert_eq!(snap.sent, HashSet::from([(128, 127)]));

        // 后续 tick 从后台队列下发目标周围区块（含预编辑的 (128,128)），无 (0,0) 出生区块。
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut streamed: Vec<(i32, i32)> = Vec::new();
        loop {
            for (name, payload) in world.on_tick_for(&alice, 1) {
                if name == PACKET_LEVEL_CHUNK_WITH_LIGHT {
                    streamed.push((
                        i32::from_be_bytes(payload[0..4].try_into().unwrap()),
                        i32::from_be_bytes(payload[4..8].try_into().unwrap()),
                    ));
                }
            }
            if world.pending_count() == 0 && world.ready_len() == 0 {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "background chunk generation timed out");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(streamed.contains(&(128, 128)), "expected adjacent chunk: {streamed:?}");
        assert!(!streamed.contains(&(0, 0)), "unexpected default spawn chunk: {streamed:?}");
        assert_eq!(world.get_block_in(dim, 2048, -51, 2048), Some(stone));
        external_bridge::clear_test_handler();
    }

    fn player_action(action: i32, pos: (i32, i32, i32), sequence: i32) -> BytesMut {
        let mut body = Vec::new();
        write_varint(&mut body, action);
        body.extend_from_slice(&pack_block_pos(pos.0, pos.1, pos.2).to_be_bytes());
        body.push(1);
        write_varint(&mut body, sequence);
        inbound(SERVERBOUND_PLAYER_ACTION, &body)
    }

    fn edit_region(
        id: &str,
        dimension: &str,
        min: (i32, i32, i32),
        max: (i32, i32, i32),
        allow_player_break: bool,
        allow_player_place: bool,
        allow_plugin_write: bool,
    ) -> EditRegion {
        EditRegion {
            id: id.into(),
            dimension: dimension.into(),
            min_x: min.0,
            max_x: max.0,
            min_y: min.1,
            max_y: max.1,
            min_z: min.2,
            max_z: max.2,
            allow_player_break,
            allow_player_place,
            allow_plugin_write,
            runtime_only: true,
        }
    }

    fn block_update_state(payload: &[u8]) -> u32 {
        let mut pos = 8;
        read_varint(payload, &mut pos).unwrap() as u32
    }

    #[test]
    fn edit_regions_protect_custom_dimension_players_and_plugins() {
        let _guard = TEST_LOCK.lock().unwrap();
        external_bridge::install_test_handler(|_| Vec::new());
        let world = PlayWorld::with_menus(CoreSdk::default(), 0, None, Menus::default());
        let alice = Uuid::from_u128(311);
        world.spawn_frames_for(&alice, "Alice");
        let dim = "qexed:test_arena";
        let _ = world.switch_dimension_for(&alice, dim);
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        let air = u32::from(AIR_STATE_ID);

        assert_eq!(world.set_block_in(dim, 8, -52, 8, stone), Some(air));

        // 自定义维度默认只读：创造模式 START/STOP 破坏、UseItemOn 放置均被拒绝并回滚。
        let frames = world.handle_inbound_for(&alice, &player_action(0, (8, -52, 8), 1));
        assert_eq!(frame_count(&frames, PACKET_BLOCK_CHANGED_ACK), 1);
        assert_eq!(frame_count(&frames, PACKET_BLOCK_UPDATE), 1);
        let update = frames
            .iter()
            .find(|(name, _)| *name == PACKET_BLOCK_UPDATE)
            .map(|(_, payload)| block_update_state(payload))
            .unwrap();
        assert_eq!(update, stone);
        assert_eq!(world.get_block_in(dim, 8, -52, 8), Some(stone));
        let frames = world.handle_inbound_for(&alice, &player_action(3, (8, -52, 8), 2));
        assert_eq!(frame_count(&frames, PACKET_BLOCK_UPDATE), 1);
        assert_eq!(world.get_block_in(dim, 8, -52, 8), Some(stone));
        let frames = world.handle_inbound_for(&alice, &use_item_on(0, (8, -52, 8), 1, 3));
        assert_eq!(frame_count(&frames, PACKET_BLOCK_CHANGED_ACK), 1);
        assert_eq!(world.get_block_in(dim, 8, -51, 8), Some(air));

        // 显式注册全禁止区域（allow_plugin_write=true）：玩家仍拒绝，插件可写。
        world.register_edit_region(edit_region(
            "arena", dim, (0, -60, 0), (16, -40, 16), false, false, true,
        ));
        let frames = world.handle_inbound_for(&alice, &player_action(0, (8, -52, 8), 4));
        assert_eq!(frame_count(&frames, PACKET_BLOCK_UPDATE), 1);
        assert_eq!(world.get_block_in(dim, 8, -52, 8), Some(stone));
        let frames = world.apply_external_actions(
            &alice,
            vec![ExternalAction::SetBlock {
                dimension: dim.into(),
                x: 8,
                y: -51,
                z: 8,
                block: "minecraft:stone".into(),
            }],
        );
        assert_eq!(world.get_block_in(dim, 8, -51, 8), Some(stone));
        assert_eq!(frame_count(&frames, PACKET_BLOCK_UPDATE), 1);

        // allow_plugin_write=false 区域拒绝插件编辑；vs allow=true 区域最保守优先。
        world.register_edit_region(edit_region(
            "no_plugin", dim, (9, -60, 0), (9, -40, 16), false, false, false,
        ));
        let _ = world.apply_external_actions(
            &alice,
            vec![ExternalAction::SetBlock {
                dimension: dim.into(),
                x: 9,
                y: -51,
                z: 8,
                block: "minecraft:stone".into(),
            }],
        );
        assert_eq!(world.get_block_in(dim, 9, -51, 8), Some(air));

        // 同维度同 id 覆盖更新为允许玩家破坏/放置后生效。
        world.register_edit_region(edit_region(
            "arena", dim, (0, -60, 0), (16, -40, 16), true, true, true,
        ));
        let frames = world.handle_inbound_for(&alice, &player_action(0, (8, -52, 8), 5));
        assert_eq!(frame_count(&frames, PACKET_BLOCK_UPDATE), 1);
        assert_eq!(world.get_block_in(dim, 8, -52, 8), Some(air));
        let frames = world.handle_inbound_for(&alice, &use_item_on(0, (8, -54, 8), 1, 6));
        assert_eq!(frame_count(&frames, PACKET_BLOCK_UPDATE), 1);
        assert_eq!(world.get_block_in(dim, 8, -53, 8), Some(stone));
        // (9,-51,8) 仍受 no_plugin 保护，玩家与插件均不可写。
        assert!(!world.player_can_break(dim, 9, -51, 8));
        assert!(!world.plugin_can_write(dim, 9, -51, 8));
        external_bridge::clear_test_handler();
    }

    #[test]
    fn edit_regions_restrict_vanilla_dimension_without_breaking_defaults() {
        let _guard = TEST_LOCK.lock().unwrap();
        external_bridge::install_test_handler(|_| Vec::new());
        let world = PlayWorld::with_menus(CoreSdk::default(), 0, None, Menus::default());
        let alice = Uuid::from_u128(312);
        world.spawn_frames_for(&alice, "Alice");
        // 注入原版主世界全空气区块（测试用 CoreSdk 无区块引擎）。
        world.insert_chunk(OVERWORLD, 0, 0, ChunkData::void(0, 0, world.registry()));
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        let air = u32::from(AIR_STATE_ID);

        // 原版维度默认允许玩家破坏/放置（无区域保护）。
        assert_eq!(world.set_block_in(OVERWORLD, 8, -52, 8, stone), Some(air));
        assert!(world.player_can_break(OVERWORLD, 8, -52, 8));
        assert!(world.player_can_place(OVERWORLD, 8, -51, 8));
        let frames = world.handle_inbound_for(&alice, &player_action(0, (8, -52, 8), 1));
        assert_eq!(world.get_block_in(OVERWORLD, 8, -52, 8), Some(air));
        assert_eq!(frame_count(&frames, PACKET_BLOCK_UPDATE), 1);
        let frames = world.handle_inbound_for(&alice, &use_item_on(0, (8, -53, 8), 1, 2));
        assert_eq!(world.get_block_in(OVERWORLD, 8, -52, 8), Some(stone));
        assert_eq!(frame_count(&frames, PACKET_BLOCK_UPDATE), 1);

        // 原版维度注册 allow=false 区域后拒绝玩家破坏/放置与插件写入。
        world.register_edit_region(edit_region(
            "protected", OVERWORLD, (8, -60, 8), (8, -40, 8), false, false, false,
        ));
        let frames = world.handle_inbound_for(&alice, &player_action(0, (8, -52, 8), 3));
        assert_eq!(frame_count(&frames, PACKET_BLOCK_UPDATE), 1);
        assert_eq!(world.get_block_in(OVERWORLD, 8, -52, 8), Some(stone));
        let frames = world.handle_inbound_for(&alice, &use_item_on(0, (8, -53, 8), 1, 4));
        assert_eq!(frame_count(&frames, PACKET_BLOCK_UPDATE), 1);
        assert_eq!(world.get_block_in(OVERWORLD, 8, -52, 8), Some(stone));
        let _ = world.apply_external_actions(
            &alice,
            vec![ExternalAction::BreakBlock {
                dimension: OVERWORLD.into(),
                x: 8,
                y: -52,
                z: 8,
            }],
        );
        assert_eq!(world.get_block_in(OVERWORLD, 8, -52, 8), Some(stone));
        external_bridge::clear_test_handler();
    }

    #[test]
    fn custom_dimension_void_chunks_work_without_chunk_source() {
        let _guard = TEST_LOCK.lock().unwrap();
        external_bridge::install_test_handler(|_| Vec::new());
        // CoreSdk::default() 的 NoopChunkSource 对任何 generate_chunk_in 均报错。
        let world = PlayWorld::with_menus(CoreSdk::default(), 0, None, Menus::default());
        let air = u32::from(AIR_STATE_ID);
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();

        // 原版维度仍依赖引擎，失败时不产出区块帧。
        assert!(world.chunk_in(OVERWORLD, 0, 0).is_err());
        let alice = Uuid::from_u128(309);
        let spawn = world.spawn_frames_for(&alice, "Alice");
        assert_eq!(frame_count(&spawn, PACKET_LEVEL_CHUNK_WITH_LIGHT), 0);

        // 自定义维度即时 void 区块，无需引擎；负 y 场景与出生偏移 chunk 均为空气。
        let dim = "qexed:test_lobby";
        assert!(world.chunk_in(dim, 0, -1).is_ok());
        assert_eq!(world.get_block_in(dim, 0, -52, -24), Some(air));
        assert_eq!(world.get_block_in(dim, 8, 64, 8), Some(air));

        // 插件 world_set_blocks 编辑可读且维度隔离，主世界仍无缓存。
        assert_eq!(world.set_block_in(dim, 3, -52, -24, stone), Some(air));
        assert_eq!(world.get_block_in(dim, 3, -52, -24), Some(stone));
        assert_eq!(world.get_block_in("qexed:other_lobby", 3, -52, -24), Some(air));
        assert!(world.chunk_in(OVERWORLD, 0, -1).is_err());

        // 切维度/入服帧不依赖区块引擎，直接下发 void 初始区块。
        let switch = world.switch_dimension_for(&alice, dim);
        assert_eq!(frame_count(&switch, PACKET_RESPAWN), 1);
        assert_eq!(frame_count(&switch, PACKET_LEVEL_CHUNK_WITH_LIGHT), 1);
        let finished = switch
            .iter()
            .find(|(name, _)| *name == PACKET_CHUNK_BATCH_FINISHED)
            .map(|(_, payload)| payload.as_slice())
            .unwrap();
        assert_eq!(finished, &[1]);
        external_bridge::clear_test_handler();
    }

    #[test]
    fn spawn_frames_tolerate_chunk_generation_failure() {
        let _guard = TEST_LOCK.lock().unwrap();
        let events = Arc::new(StdMutex::new(Vec::<ExternalEvent>::new()));
        let recorded = events.clone();
        external_bridge::install_test_handler(move |event| {
            recorded.lock().unwrap().push(event);
            Vec::new()
        });
        // CoreSdk::default() 的 NoopChunkSource 会在 chunk_in 时返回错误。
        let world = PlayWorld::with_menus(CoreSdk::default(), 0, None, Menus::default());
        let alice = Uuid::from_u128(308);
        let frames = world.spawn_frames_for(&alice, "Alice");
        assert_eq!(frame_count(&frames, PACKET_LEVEL_CHUNK_WITH_LIGHT), 0);
        assert_eq!(frame_count(&frames, PACKET_CHUNK_BATCH_START), 1);
        let finished = frames
            .iter()
            .find(|(name, _)| *name == PACKET_CHUNK_BATCH_FINISHED)
            .map(|(_, payload)| payload.as_slice())
            .unwrap();
        assert_eq!(finished, &[0]);
        assert_eq!(frame_count(&frames, PACKET_PLAYER_POSITION), 1);
        let event_names: Vec<String> = events
            .lock()
            .unwrap()
            .iter()
            .map(|event| format!("{event:?}"))
            .collect();
        assert_eq!(event_names.len(), 1, "events: {event_names:?}");
        assert!(matches!(
            events.lock().unwrap().first(),
            Some(ExternalEvent::PlayerJoin { .. })
        ));

        // 切维度时若引擎失败同样不 panic，且不会补发 PlayerJoin；
        // 自定义维度走 void 区块而不依赖引擎，因此仍可下发初始区块。
        let switch = world.switch_dimension_for(&alice, "qexed:chess_lobby");
        assert_eq!(frame_count(&switch, PACKET_RESPAWN), 1);
        assert_eq!(frame_count(&switch, PACKET_LEVEL_CHUNK_WITH_LIGHT), 1);
        let event_names: Vec<String> = events
            .lock()
            .unwrap()
            .iter()
            .map(|event| format!("{event:?}"))
            .collect();
        assert_eq!(event_names.len(), 1, "events: {event_names:?}");
        external_bridge::clear_test_handler();
    }

    #[test]
    fn batch_block_edits_flush_before_teleport_and_set_players_visible() {
        let _guard = TEST_LOCK.lock().unwrap();
        external_bridge::install_test_handler(|_| Vec::new());
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(306);
        let bob = Uuid::from_u128(307);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&bob, "Bob");

        let mut actions = Vec::new();
        for x in 0..32 {
            for z in 0..8 {
                actions.push(ExternalAction::SetBlock {
                    dimension: OVERWORLD.into(),
                    x,
                    y: 64,
                    z,
                    block: "minecraft:stone".into(),
                });
            }
        }
        actions.push(ExternalAction::Teleport {
            dimension: String::new(),
            x: 1.5,
            y: 65.0,
            z: 1.5,
            yaw: None,
            pitch: None,
        });
        let frames = world.apply_external_actions(&alice, actions);
        assert_eq!(frame_count(&frames, PACKET_BLOCK_UPDATE), 256);
        let last_update = frames
            .iter()
            .rposition(|(name, _)| *name == PACKET_BLOCK_UPDATE)
            .unwrap();
        let teleport = frames
            .iter()
            .position(|(name, _)| *name == PACKET_PLAYER_POSITION)
            .unwrap();
        assert!(last_update < teleport, "block edits must precede teleport");
        assert_eq!(
            world.get_block_in(OVERWORLD, 31, 64, 7),
            Some(world.registry.block_state_id("minecraft:stone").unwrap())
        );
        assert_ne!(
            world.get_block_in(OVERWORLD, 0, 64, 0),
            Some(u32::from(AIR_STATE_ID))
        );
        let bob_tick = world.on_tick_for(&bob, 1);
        assert_eq!(frame_count(&bob_tick, PACKET_BLOCK_UPDATE), 256);

        let hidden = world.apply_external_actions(
            &alice,
            vec![ExternalAction::SetPlayersVisible { visible: false }],
        );
        assert_eq!(frame_count(&hidden, PACKET_PLAYER_INFO_REMOVE), 1);
        assert!(world.hidden_players.lock().unwrap().contains(&alice));
        let shown = world.apply_external_actions(
            &alice,
            vec![ExternalAction::SetPlayersVisible { visible: true }],
        );
        assert_eq!(frame_count(&shown, PACKET_PLAYER_INFO_UPDATE), 1);
        assert!(!world.hidden_players.lock().unwrap().contains(&alice));
        external_bridge::clear_test_handler();
    }

    fn make_survival_with_empty_inventory(world: &Arc<PlayWorld>, uuid: &Uuid) {
        let _ = world.set_game_mode_for(uuid, GameMode::Survival);
        let mut players = world.players.lock().unwrap();
        let session = players.get_mut(uuid).unwrap();
        let size = session.inventory.pairs().len();
        for slot in 0..size {
            session.inventory.set(slot, ItemStack::empty());
        }
    }

    #[test]
    fn mining_speed_result_adjusts_pending_dig_duration() {
        let _guard = TEST_LOCK.lock().unwrap();
        let events = Arc::new(StdMutex::new(Vec::<ExternalEvent>::new()));
        let recorded = events.clone();
        let speed = Arc::new(StdMutex::new(Some(4.0_f32)));
        let speed_ref = speed.clone();
        external_bridge::install_test_handler(move |event| {
            recorded.lock().unwrap().push(event.clone());
            match event {
                ExternalEvent::MiningSpeed { .. } => speed_ref
                    .lock()
                    .unwrap()
                    .map(|speed| ExternalAction::MiningSpeedResult { speed })
                    .into_iter()
                    .collect(),
                _ => Vec::new(),
            }
        });
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(321);
        world.spawn_frames_for(&alice, "Alice");
        make_survival_with_empty_inventory(&world, &alice);
        events.lock().unwrap().clear();
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        let air = u32::from(AIR_STATE_ID);
        world.set_block_in(OVERWORLD, 8, -64, 8, stone).unwrap();

        let _ = world.handle_inbound_for(&alice, &player_action(0, (8, -64, 8), 1));
        let mining: Vec<_> = events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| matches!(e, ExternalEvent::MiningSpeed { .. }))
            .cloned()
            .collect();
        assert_eq!(mining.len(), 1);
        assert!(matches!(
            &mining[0],
            ExternalEvent::MiningSpeed {
                x: 8,
                y: -64,
                z: 8,
                block_state,
                block_name,
                hardness,
                speed: reported_speed,
                ..
            } if *block_state == stone
                && block_name == "minecraft:stone"
                && (*hardness - 1.5).abs() < 0.001
                && (*reported_speed - 1.0).abs() < 0.001
        ));
        let dig = world.session_snapshot(&alice).unwrap().pending_dig.unwrap();
        assert_eq!(dig.position, (8, -64, 8));
        assert!(dig.required >= MIN_BREAK_DURATION);
        assert!(
            dig.required < Duration::from_millis(450),
            "speed 4.0 should shorten 1.5s hardness dig: {:?}",
            dig.required
        );

        std::thread::sleep(Duration::from_millis(420));
        let broken = world.handle_inbound_for(&alice, &player_action(3, (8, -64, 8), 2));
        assert_eq!(frame_count(&broken, PACKET_BLOCK_UPDATE), 1);
        assert_eq!(world.get_block_in(OVERWORLD, 8, -64, 8), Some(air));

        // 插件未给出有效速度时回退原硬度公式（stone = 1.5s）。
        *speed.lock().unwrap() = None;
        world.set_block_in(OVERWORLD, 9, -64, 9, stone).unwrap();
        let _ = world.handle_inbound_for(&alice, &player_action(0, (9, -64, 9), 3));
        let dig = world.session_snapshot(&alice).unwrap().pending_dig.unwrap();
        assert!(
            dig.required >= Duration::from_millis(1450),
            "fallback must use hardness: {:?}",
            dig.required
        );
        assert_eq!(world.get_block_in(OVERWORLD, 9, -64, 9), Some(stone));
        external_bridge::clear_test_handler();
    }

    #[test]
    fn block_drops_result_replaces_and_appends_builtin_drop() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        let cobblestone = world.registry.item_id("minecraft:cobblestone").unwrap();
        let diamond = world.registry.item_id("minecraft:diamond").unwrap();
        let events = Arc::new(StdMutex::new(Vec::<ExternalEvent>::new()));
        let recorded = events.clone();
        let cancel = Arc::new(StdMutex::new(true));
        let cancel_ref = cancel.clone();
        external_bridge::install_test_handler(move |event| {
            recorded.lock().unwrap().push(event.clone());
            match event {
                ExternalEvent::MiningSpeed { .. } => {
                    vec![ExternalAction::MiningSpeedResult { speed: 100.0 }]
                }
                ExternalEvent::BlockDrops { .. } => {
                    vec![ExternalAction::BlockDropsResult {
                        cancel: *cancel_ref.lock().unwrap(),
                        items: vec![
                            crate::external_bridge::BlockDropItem {
                                item_id: diamond as i32,
                                item_name: "minecraft:diamond".into(),
                                count: 3,
                            },
                            crate::external_bridge::BlockDropItem {
                                item_id: -1,
                                item_name: "minecraft:unknown_fake_item".into(),
                                count: 2,
                            },
                        ],
                        break_positions: vec![crate::external_bridge::BlockDropPosition {
                            x: 8,
                            y: -64,
                            z: 8,
                        }],
                    }]
                }
                _ => Vec::new(),
            }
        });
        let alice = Uuid::from_u128(322);
        world.spawn_frames_for(&alice, "Alice");
        make_survival_with_empty_inventory(&world, &alice);
        events.lock().unwrap().clear();
        let air = u32::from(AIR_STATE_ID);
        world.set_block_in(OVERWORLD, 8, -64, 8, stone).unwrap();

        // speed 100.0 使 1.5s 硬度夹到 MIN_BREAK_DURATION，配合容差即时完成挖掘。
        let broken = world.handle_inbound_for(&alice, &player_action(0, (8, -64, 8), 1));
        assert_eq!(frame_count(&broken, PACKET_CONTAINER_SET_CONTENT), 1);
        assert_eq!(world.get_block_in(OVERWORLD, 8, -64, 8), Some(air));
        let drops_events: Vec<_> = events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| matches!(e, ExternalEvent::BlockDrops { .. }))
            .cloned()
            .collect();
        assert_eq!(drops_events.len(), 1);
        assert!(matches!(
            &drops_events[0],
            ExternalEvent::BlockDrops {
                x: 8,
                y: -64,
                z: 8,
                block_state,
                block_name,
                default_item,
                default_item_id,
                ..
            } if *block_state == stone
                && block_name == "minecraft:stone"
                && default_item == "minecraft:cobblestone"
                && *default_item_id == Some(cobblestone as i32)
        ));
        let pairs = world.session_snapshot(&alice).unwrap().inventory.pairs();
        assert_eq!(
            pairs
                .iter()
                .filter(|(id, _)| *id == diamond)
                .map(|(_, count)| *count)
                .sum::<i32>(),
            3
        );
        assert!(!pairs.iter().any(|(id, _)| *id == cobblestone));

        // cancel:false 时在内置掉落基础上追加插件物品。
        *cancel.lock().unwrap() = false;
        world.set_block_in(OVERWORLD, 9, -64, 9, stone).unwrap();
        let _ = world.handle_inbound_for(&alice, &player_action(0, (9, -64, 9), 2));
        let pairs = world.session_snapshot(&alice).unwrap().inventory.pairs();
        assert_eq!(
            pairs
                .iter()
                .filter(|(id, _)| *id == cobblestone)
                .map(|(_, count)| *count)
                .sum::<i32>(),
            1
        );
        assert_eq!(
            pairs
                .iter()
                .filter(|(id, _)| *id == diamond)
                .map(|(_, count)| *count)
                .sum::<i32>(),
            6
        );
        external_bridge::clear_test_handler();
    }

    #[test]
    fn block_drops_without_bridge_falls_back_to_builtin_drop() {
        let _guard = TEST_LOCK.lock().unwrap();
        external_bridge::clear_test_handler();
        assert!(!external_bridge::has_sink());
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(323);
        world.spawn_frames_for(&alice, "Alice");
        make_survival_with_empty_inventory(&world, &alice);
        let dirt = world.registry.block_state_id("minecraft:dirt").unwrap();
        let dirt_item = world.registry.item_id("minecraft:dirt").unwrap();
        let air = u32::from(AIR_STATE_ID);
        world.set_block_in(OVERWORLD, 8, -64, 8, dirt).unwrap();

        let _ = world.handle_inbound_for(&alice, &player_action(0, (8, -64, 8), 1));
        let dig = world.session_snapshot(&alice).unwrap().pending_dig.unwrap();
        assert!(
            dig.required >= Duration::from_millis(450),
            "no-bridge dig must follow hardness: {:?}",
            dig.required
        );
        std::thread::sleep(Duration::from_millis(450));
        let broken = world.handle_inbound_for(&alice, &player_action(3, (8, -64, 8), 2));
        assert_eq!(frame_count(&broken, PACKET_CONTAINER_SET_CONTENT), 1);
        assert_eq!(world.get_block_in(OVERWORLD, 8, -64, 8), Some(air));
        let pairs = world.session_snapshot(&alice).unwrap().inventory.pairs();
        assert_eq!(
            pairs
                .iter()
                .filter(|(id, _)| *id == dirt_item)
                .map(|(_, count)| *count)
                .sum::<i32>(),
            1
        );
    }

    #[test]
    fn custom_payload_inbound_and_outbound_roundtrip() {
        use crate::codec::{parse_custom_payload, write_string};
        let _guard = TEST_LOCK.lock().unwrap();
        let observed = Arc::new(StdMutex::new(Vec::<(String, Vec<u8>)>::new()));
        let record = observed.clone();
        external_bridge::install_test_handler(move |event| match event {
            ExternalEvent::PluginMessage { channel, data, .. } => {
                record
                    .lock()
                    .unwrap()
                    .push((channel.clone(), data.clone()));
                vec![ExternalAction::SendPluginMessage {
                    channel: "qexed:entity_meta".into(),
                    data: format!("reply:{}", data.len()).into_bytes(),
                    viewer: None,
                }]
            }
            _ => Vec::new(),
        });
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(330);
        let bob = Uuid::from_u128(331);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&bob, "Bob");

        let mut body = Vec::new();
        write_string(&mut body, "floodgate:netease");
        body.extend_from_slice(&[0x92, 0x01, 0x02]);
        let frames =
            world.handle_inbound_for(&alice, &inbound(SERVERBOUND_CUSTOM_PAYLOAD, &body));
        assert_eq!(
            *observed.lock().unwrap(),
            vec![("floodgate:netease".to_string(), vec![0x92, 0x01, 0x02])]
        );
        let outbound: Vec<_> = frames
            .iter()
            .filter(|(id, _)| *id == PACKET_CUSTOM_PAYLOAD)
            .collect();
        assert_eq!(outbound.len(), 1);
        assert_eq!(
            parse_custom_payload(&outbound[0].1),
            Some(("qexed:entity_meta".to_string(), &b"reply:3"[..]))
        );
        let bob_queue = world.broadcasts.lock().unwrap();
        let bob_batch = bob_queue[&bob].front().unwrap();
        assert_eq!(
            parse_custom_payload(&bob_batch[0].1),
            Some(("qexed:entity_meta".to_string(), &b"reply:3"[..]))
        );
        drop(bob_queue);

        // viewer 定向：只投递目标玩家，不进入当前事件玩家帧。
        let targeted = world.apply_external_actions(
            &alice,
            vec![ExternalAction::SendPluginMessage {
                channel: "floodgate:form".into(),
                data: b"{}".to_vec(),
                viewer: Some(bob.to_string()),
            }],
        );
        assert_eq!(frame_count(&targeted, PACKET_CUSTOM_PAYLOAD), 0);
        let bob_queue = world.broadcasts.lock().unwrap();
        let last = bob_queue[&bob].back().unwrap();
        assert_eq!(
            parse_custom_payload(&last[0].1),
            Some(("floodgate:form".to_string(), &b"{}"[..]))
        );
        external_bridge::clear_test_handler();
    }

    #[test]
    fn entity_and_player_meta_attributes_and_health_roundtrip() {
        use crate::player::{load_player_data, save_player_data};
        let _guard = TEST_LOCK.lock().unwrap();
        let deaths = Arc::new(StdMutex::new(Vec::<String>::new()));
        let record_deaths = deaths.clone();
        external_bridge::install_test_handler(move |event| match event {
            ExternalEvent::PlayerDeath { player, .. } => {
                record_deaths.lock().unwrap().push(player.username.clone());
                vec![ExternalAction::SystemMessage("death-hook".into())]
            }
            _ => Vec::new(),
        });
        let world = PlayWorld::with_save_dir(CoreSdk::default(), 0, Some(std::env::temp_dir().join(
            format!("qexed_p03_world_{}", std::process::id()),
        )));
        let alice = Uuid::from_u128(340);
        world.spawn_frames_for(&alice, "Alice");

        let upsert = world.apply_external_actions(
            &alice,
            vec![ExternalAction::EntityUpsert {
                key: "boss_goblin".into(),
                dimension: OVERWORLD.into(),
                entity_type: "minecraft:zombie".into(),
                x: 10.5,
                y: 64.0,
                z: 10.5,
                yaw: 0.0,
                pitch: 0.0,
                display_name: "Goblin".into(),
                main_hand_event: String::new(),
                off_hand_event: String::new(),
                attack_event: String::new(),
            }],
        );
        let entity_id = upsert
            .iter()
            .find(|(name, _)| *name == PACKET_ADD_ENTITY)
            .map(|(_, payload)| first_varint(payload))
            .unwrap();
        let uuid_str = Uuid::from_bytes(world.entities.lock().unwrap()["boss_goblin"].uuid).to_string();

        let frames = world.apply_external_actions(
            &alice,
            vec![
                action_from_json(
                    r#"{"SetEntityMeta":{"entity_uuid":"boss_goblin","namespace":"entity_level","key":"entity_level","value":{"Int":7}}}"#,
                ),
                action_from_json(&format!(
                    r#"{{"SetEntityMeta":{{"entity_uuid":"{uuid_str}","namespace":"qexed","key":"display","value":{{"String":"哥布林"}}}}}}"#
                )),
                ExternalAction::SetEntityAttributes {
                    entity_uuid: "boss_goblin".into(),
                    max_health: Some(100.0),
                    health: None,
                    attack_damage: Some(12.5),
                    armor: Some(4.0),
                    heal_to_max: false,
                    keep_health_ratio: true,
                },
                ExternalAction::SetHealth {
                    entity_uuid: "boss_goblin".into(),
                    player_uuid: String::new(),
                    health: 60.0,
                },
            ],
        );
        {
            let entities = world.entities.lock().unwrap();
            let record = &entities["boss_goblin"];
            assert_eq!(record.health, 60.0);
            assert_eq!(record.max_health, 100.0);
            assert_eq!(record.attack_damage, 12.5);
            assert_eq!(record.armor, 4.0);
            assert_eq!(
                record.meta.get("entity_level:entity_level"),
                Some(&serde_json::json!({"Int": 7}))
            );
            assert_eq!(
                record.meta.get("qexed:display"),
                Some(&serde_json::json!({"String": "哥布林"}))
            );
        }
        let health_frames: Vec<_> = frames
            .iter()
            .filter(|(name, _)| *name == PACKET_SET_ENTITY_DATA)
            .collect();
        assert_eq!(health_frames.len(), 2);
        assert_eq!(health_frames[0].1, entity_health_payload(entity_id, 100.0));
        assert_eq!(health_frames[1].1, entity_health_payload(entity_id, 60.0));

        let killed = world.apply_external_actions(
            &alice,
            vec![ExternalAction::SetHealth {
                entity_uuid: "boss_goblin".into(),
                player_uuid: String::new(),
                health: 0.0,
            }],
        );
        assert!(world.entities.lock().unwrap().is_empty());
        assert_eq!(killed.len(), 1);
        assert_eq!(killed[0].0, PACKET_REMOVE_ENTITIES);
        assert_eq!(killed[0].1, remove_entities_payload(&[entity_id]));

        // 玩家命名空间 KV + 属性 + 生命同步，并写入存档再重载恢复。
        let player_frames = world.apply_external_actions(
            &alice,
            vec![
                action_from_json(
                    r#"{"SetPlayerMeta":{"player_uuid":"","namespace":"entity_level","key":"entity_level","value":{"Int":9}}}"#,
                ),
                action_from_json(
                    r#"{"SetPlayerMeta":{"player_uuid":"","namespace":"qexed","key":"temp","value":{"String":"drop"}}}"#,
                ),
                ExternalAction::SetPlayerMeta {
                    player_uuid: String::new(),
                    namespace: "qexed".into(),
                    key: "temp".into(),
                    value: None,
                },
                ExternalAction::SetPlayerAttributes {
                    player_uuid: String::new(),
                    max_health: Some(50.0),
                    attack_damage: Some(6.0),
                    health: Some(42.0),
                    keep_health_ratio: false,
                },
            ],
        );
        assert!(player_frames
            .iter()
            .any(|(name, payload)| *name == PACKET_SET_HEALTH
                && *payload == set_health_payload_values(42.0, 20, 5.0)));
        {
            let session = world.session_snapshot(&alice).unwrap();
            assert_eq!(session.survival.max_health, 50.0);
            assert_eq!(session.survival.health, 42.0);
            assert_eq!(session.attack_damage, 6.0);
            assert_eq!(session.meta.len(), 1);
            assert_eq!(
                session.meta.get("entity_level:entity_level"),
                Some(&serde_json::json!({"Int": 9}))
            );
        }
        let dir = world.save_dir().unwrap().to_path_buf();
        save_player_data(&dir, &alice, world.registry(), &world.session_snapshot(&alice).unwrap())
            .unwrap();
        let mut restored = crate::player::PlayerSession::new("Alice", world.registry());
        assert!(load_player_data(&dir, &alice, world.registry(), &mut restored));
        assert_eq!(restored.survival.max_health, 50.0);
        assert_eq!(restored.survival.health, 42.0);
        assert_eq!(restored.attack_damage, 6.0);
        assert_eq!(
            restored.meta.get("entity_level:entity_level"),
            Some(&serde_json::json!({"Int": 9}))
        );

        let dead = world.apply_external_actions(
            &alice,
            vec![ExternalAction::SetHealth {
                entity_uuid: String::new(),
                player_uuid: String::new(),
                health: 0.0,
            }],
        );
        assert!(dead.iter().any(|(name, _)| *name == PACKET_PLAYER_COMBAT_KILL));
        assert_eq!(*deaths.lock().unwrap(), vec!["Alice".to_string()]);
        external_bridge::clear_test_handler();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn give_item_applies_extensions_and_title_actionbar_frames() {
        let _guard = TEST_LOCK.lock().unwrap();
        external_bridge::clear_test_handler();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(350);
        world.spawn_frames_for(&alice, "Alice");
        make_survival_with_empty_inventory(&world, &alice);

        let give = action_from_json(
            r#"{"GiveItem":{"item":"minecraft:diamond_sword","count":1,
                "name":"万魂幡","lore":["第一行","第二行"],
                "enchantments":[{"id":"minecraft:sharpness","level":5}],
                "custom_model_data":1234,"damage":7}}"#,
        );
        let frames = world.apply_external_actions(&alice, vec![give]);
        let content = frames
            .iter()
            .find(|(name, _)| *name == PACKET_CONTAINER_SET_CONTENT)
            .map(|(_, payload)| payload.as_slice())
            .unwrap();
        let snapshot = world.session_snapshot(&alice).unwrap();
        let stack = snapshot.inventory.get(0);
        let stack_payload = set_cursor_item_payload(&stack);
        assert!(
            stack_payload.windows(4).any(|w| w == [5, 0, 3, 7]),
            "payload={:02x?}",
            stack_payload
        );
        assert!(content
            .windows(stack_payload.len())
            .any(|w| w == stack_payload.as_slice()));
        let snapshot = world.session_snapshot(&alice).unwrap();
        let stack = snapshot.inventory.get(0);
        assert_eq!(stack.item, world.registry.item_id("minecraft:diamond_sword").unwrap());
        assert_eq!(stack.name, "万魂幡");
        assert_eq!(stack.lore, vec!["第一行", "第二行"]);
        assert_eq!(stack.enchantments.len(), 1);
        assert_eq!(stack.enchantments[0].id, "minecraft:sharpness");
        assert_eq!(stack.enchantments[0].level, 5);
        assert_eq!(stack.custom_model_data, Some(1234));
        assert_eq!(stack.damage, Some(7));

        let legacy_title = world.apply_external_actions(
            &alice,
            vec![ExternalAction::SetTitle("Legend".into())],
        );
        assert_eq!(frame_count(&legacy_title, PACKET_SYSTEM_CHAT), 0);
        assert_eq!(frame_count(&legacy_title, PACKET_SET_TITLE_TEXT), 1);
        assert_eq!(frame_count(&legacy_title, PACKET_SET_TITLES_ANIMATION), 1);
        assert_eq!(
            legacy_title
                .iter()
                .find(|(name, _)| *name == PACKET_SET_TITLE_TEXT)
                .unwrap()
                .1,
            set_title_text_payload("Legend")
        );

        let full_title = world.apply_external_actions(
            &alice,
            vec![ExternalAction::SetTitleFull {
                title: "Boss".into(),
                subtitle: "Phase 2".into(),
                fade_in: 5,
                stay: 40,
                fade_out: 10,
                clear: true,
            }],
        );
        let names: Vec<_> = full_title.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            names,
            vec![
                PACKET_CLEAR_TITLES,
                PACKET_SET_TITLES_ANIMATION,
                PACKET_SET_SUBTITLE_TEXT,
                PACKET_SET_TITLE_TEXT,
            ]
        );
        assert_eq!(
            full_title[1].1,
            set_titles_animation_payload(5, 40, 10)
        );
        assert_eq!(full_title[2].1, set_subtitle_text_payload("Phase 2"));
        assert_eq!(full_title[3].1, set_title_text_payload("Boss"));

        let actionbar = world.apply_external_actions(
            &alice,
            vec![ExternalAction::SetActionBar {
                text: "HP 30/50".into(),
            }],
        );
        assert_eq!(actionbar.len(), 1);
        assert_eq!(actionbar[0].0, PACKET_SET_ACTION_BAR_TEXT);
        assert_eq!(actionbar[0].1, set_action_bar_text_payload("HP 30/50"));
    }

    #[test]
    fn weather_command_broadcasts_level_events_and_syncs_joiners() {
        use crate::weather::{EVENT_BEGIN_RAIN, EVENT_BEGIN_THUNDER, EVENT_END_RAIN, EVENT_END_THUNDER};
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(700);
        let bob = Uuid::from_u128(701);
        let op = Uuid::from_u128(702);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&bob, "Bob");
        world.spawn_frames_for(&op, "Operator");
        assert!(world.set_operator_for(Some(op), "Operator", true));

        let denied = world.execute_command_for(&alice, "weather rain 30");
        assert!(system_texts(&denied).join("\n").contains("权限"));
        assert!(world.weather_frames_for().is_empty());

        let rain = world.execute_command_for(&op, "weather rain 30");
        assert_eq!(frame_count(&rain, PACKET_LEVEL_EVENT), 1);
        assert_eq!(
            rain.iter()
                .find(|(name, _)| *name == PACKET_LEVEL_EVENT)
                .unwrap()
                .1,
            level_event_payload(EVENT_BEGIN_RAIN, (0, 0, 0), 0, true)
        );
        // 其他在线玩家通过广播队列收到同一事件。
        let bob_tick = world.on_tick_for(&bob, 1);
        assert_eq!(frame_count(&bob_tick, PACKET_LEVEL_EVENT), 1);
        // 新入服玩家同步当前天气。
        let carol = Uuid::from_u128(703);
        let join = world.spawn_frames_for(&carol, "Carol");
        assert_eq!(frame_count(&join, PACKET_LEVEL_EVENT), 1);
        assert_eq!(
            join.iter()
                .find(|(name, _)| *name == PACKET_LEVEL_EVENT)
                .unwrap()
                .1,
            level_event_payload(EVENT_BEGIN_RAIN, (0, 0, 0), 0, true)
        );

        // Rain -> Thunder 只补发 begin thunder。
        let thunder = world.execute_command_for(&op, "weather thunder 5");
        assert_eq!(frame_count(&thunder, PACKET_LEVEL_EVENT), 1);
        assert_eq!(
            thunder[0].1,
            level_event_payload(EVENT_BEGIN_THUNDER, (0, 0, 0), 0, true)
        );

        // 30 秒（600 tick）后自动结束天气，发送 end thunder + end rain。
        let mut last_events = ReplyFrames::new();
        for tick in 2..=602 {
            let frames = world.tick_weather_for(&op, tick);
            let events: ReplyFrames = frames
                .into_iter()
                .filter(|(name, _)| *name == PACKET_LEVEL_EVENT)
                .collect();
            if !events.is_empty() {
                last_events = events;
            }
        }
        assert_eq!(last_events.len(), 2);
        assert_eq!(last_events[0].1, level_event_payload(EVENT_END_THUNDER, (0, 0, 0), 0, true));
        assert_eq!(last_events[1].1, level_event_payload(EVENT_END_RAIN, (0, 0, 0), 0, true));
        assert!(world.weather_frames_for().is_empty());
    }

    #[test]
    fn folia_region_partition_parallel_writes_and_chunk_shards() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        let empty = u32::from(AIR_STATE_ID);
        // 预生成跨多个 Folia 区域与缓存分片的区块，并行从不同区域写入。
        std::thread::scope(|scope| {
            for rx in 0..2 {
                for rz in 0..2 {
                    let world = world.clone();
                    scope.spawn(move || {
                        let cx = rx * region::REGION_CHUNKS;
                        let cz = rz * region::REGION_CHUNKS;
                        world.insert_chunk(
                            OVERWORLD,
                            cx,
                            cz,
                            ChunkData::void(cx, cz, world.registry()),
                        );
                        let x = cx * 16 + 3;
                        let z = cz * 16 + 5;
                        assert_eq!(world.set_block_in(OVERWORLD, x, 60, z, stone), Some(empty));
                        assert_eq!(world.get_block_in(OVERWORLD, x, 60, z), Some(stone));
                    });
                }
            }
        });
        for rx in 0..2 {
            for rz in 0..2 {
                let x = rx * region::REGION_CHUNKS * 16 + 3;
                let z = rz * region::REGION_CHUNKS * 16 + 5;
                assert_eq!(world.get_block_in(OVERWORLD, x, 60, z), Some(stone));
            }
        }
        // 同一区域内并发写同一坐标：区域所有权锁保证写时复制无数据竞争。
        std::thread::scope(|scope| {
            for _ in 0..4 {
                let world = world.clone();
                scope.spawn(move || {
                    let _ = world.set_block_in(OVERWORLD, 8, 61, 8, stone);
                });
            }
        });
        assert_eq!(world.get_block_in(OVERWORLD, 8, 61, 8), Some(stone));
    }

    #[test]
    fn natural_mobs_spawn_and_drop_loot_when_attacked() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(740);
        world.spawn_frames_for(&alice, "Alice");
        let grass = world
            .registry
            .block_state_id("minecraft:grass_block[snowy=false]")
            .unwrap();
        for cx in -2..=2 {
            for cz in -2..=2 {
                let sy = world.spawn_y_in(OVERWORLD, cx * 16 + 8, cz * 16 + 8);
                for lx in 0..16 {
                    for lz in 0..16 {
                        world.set_block_in(
                            OVERWORLD,
                            cx * 16 + lx,
                            sy - 1,
                            cz * 16 + lz,
                            grass,
                        );
                    }
                }
            }
        }
        let frames = world.tick_natural_spawns_for(&alice, spawning::SPAWN_INTERVAL_TICKS);
        let add_frames: ReplyFrames = frames
            .iter()
            .filter(|(name, _)| *name == PACKET_ADD_ENTITY)
            .cloned()
            .collect();
        assert!(!add_frames.is_empty(), "expected natural mob add_entity frames");
        let mobs = world.natural_mobs.snapshot_all();
        assert!(!mobs.is_empty());
        let target = mobs[0].clone();
        assert!(spawning::is_natural_mob(target.entity_type));
        assert!(target.health > 0.0);

        // 高伤害武器（钻石剑）一击击杀，掉落物入背包。
        let sword = world.registry.item_id("minecraft:diamond_sword").unwrap();
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            let mut stack = ItemStack::new(sword, 1);
            stack.damage = Some(0);
            session.inventory.set(0, stack);
            session.inventory.selected = 0;
        }
        let mut attack_body = Vec::new();
        write_varint(&mut attack_body, target.entity_id);
        let attack = inbound(SERVERBOUND_ATTACK, &attack_body);
        let attack_frames = world.handle_inbound_for(&alice, &attack);
        assert!(attack_frames
            .iter()
            .any(|(name, _)| *name == PACKET_REMOVE_ENTITIES));
        assert!(world.natural_mobs.get(OVERWORLD, target.entity_id).is_none());
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert!(snapshot.inventory.slots.iter().any(|s| !s.is_empty()));
    }

    #[test]
    fn flint_and_steel_ignites_tnt_fuse_and_explodes_surrounding_blocks() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(800);
        world.spawn_frames_for(&alice, "Alice");
        let tnt = world
            .registry
            .block_state_id("minecraft:tnt[unstable=false]")
            .unwrap();
        let unstable = world
            .registry
            .block_state_id(explosions::TNT_UNSTABLE_STATE)
            .unwrap();
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        let flint = world
            .registry
            .item_id("minecraft:flint_and_steel")
            .unwrap();
        for x in 4..=12 {
            for z in 4..=12 {
                world.set_block_in(OVERWORLD, x, 63, z, stone);
            }
        }
        world.set_block_in(OVERWORLD, 8, 64, 8, tnt);
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.inventory.set(0, ItemStack::new(flint, 1));
            session.inventory.selected = 0;
            session.position = (8.5, 64.0, 13.5);
        }
        let resp = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 9));
        assert!(resp.iter().any(|(n, _)| *n == PACKET_BLOCK_UPDATE));
        let names: Vec<&str> = resp.iter().map(|(n, _)| *n).collect();
        assert_eq!(
            world.get_block_in(OVERWORLD, 8, 64, 8),
            Some(unstable),
            "frames={names:?} fuses={}",
            world.tnt_fuses.lock().unwrap().len()
        );
        assert_eq!(world.tnt_fuses.lock().unwrap().len(), 1);
        let mut detonated = false;
        for tick in 1..=explosions::FUSE_TICKS {
            let frames = world.tick_tnt_fuses_for(&alice, tick);
            if !frames.is_empty() {
                detonated = true;
                break;
            }
        }
        assert!(detonated);
        assert!(world.tnt_fuses.lock().unwrap().is_empty());
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(AIR_STATE_ID as u32));
        assert_eq!(world.get_block_in(OVERWORLD, 9, 63, 8), Some(AIR_STATE_ID as u32));
        assert_eq!(world.get_block_in(OVERWORLD, 5, 63, 5), Some(stone));
    }

    #[test]
    fn mob_kill_spawns_xp_orb_that_grants_experience_on_pickup() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(790);
        world.spawn_frames_for(&alice, "Alice");
        let sword = world.registry.item_id("minecraft:diamond_sword").unwrap();
        let id = world.natural_mobs.allocate_id();
        world.natural_mobs.insert(spawning::NaturalMob {
            entity_id: id,
            uuid: spawning::NaturalMobStore::stable_uuid(id),
            dimension: OVERWORLD.to_string(),
            entity_type: spawning::ENTITY_COW,
            hostile: false,
            x: 8.5,
            y: 64.0,
            z: 8.5,
            yaw: 0.0,
            pitch: 0.0,
            health: 6.0,
            max_health: 10.0,
            bucket: 0,
        });
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.inventory.set(0, ItemStack::new(sword, 1));
            session.inventory.selected = 0;
            session.position = (8.5, 64.0, 8.5);
        }
        let mut body = Vec::new();
        write_varint(&mut body, id);
        let kill = world.handle_inbound_for(&alice, &inbound(SERVERBOUND_ATTACK, &body));
        let names: Vec<&str> = kill.iter().map(|(n, _)| *n).collect();
        assert_eq!(
            frame_count(&kill, PACKET_ADD_ENTITY),
            1,
            "frames={names:?} mobs={} orbs={} bridge={}",
            world.natural_mobs.snapshot_all().len(),
            world.xp_orbs.snapshot().len(),
            external_bridge::has_sink()
        );
        assert_eq!(world.xp_orbs.snapshot().len(), 1);
        assert_eq!(world.session_snapshot(&alice).unwrap().xp_total, 0);
        let mut picked = false;
        for tick in 1..=30 {
            let frames = world.tick_xp_orbs_for(&alice, tick);
            if frames
                .iter()
                .any(|(name, _)| *name == PACKET_SET_EXPERIENCE)
            {
                picked = true;
                break;
            }
        }
        assert!(picked, "xp orb should grant experience");
        assert!(world.xp_orbs.snapshot().is_empty());
        assert!(world.session_snapshot(&alice).unwrap().xp_total > 0);
    }

    #[test]
    fn bow_projectile_damages_natural_mob_on_impact() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(780);
        world.spawn_frames_for(&alice, "Alice");
        let bow = world.registry.item_id("minecraft:bow").unwrap();
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.inventory.set(0, ItemStack::new(bow, 1));
            session.inventory.selected = 0;
            session.position = (8.5, 64.0, 12.5);
            session.yaw = 0.0;
            session.pitch = 0.0;
        }
        let id = world.natural_mobs.allocate_id();
        world.natural_mobs.insert(spawning::NaturalMob {
            entity_id: id,
            uuid: spawning::NaturalMobStore::stable_uuid(id),
            dimension: OVERWORLD.to_string(),
            entity_type: spawning::ENTITY_ZOMBIE,
            hostile: true,
            x: 8.5,
            y: 64.0,
            z: 8.5,
            yaw: 0.0,
            pitch: 0.0,
            health: 20.0,
            max_health: 20.0,
            bucket: 0,
        });
        let fired = world.handle_inbound_for(&alice, &use_item(0, 7));
        let names: Vec<&str> = fired.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            frame_count(&fired, PACKET_ADD_ENTITY),
            1,
            "frames={names:?} projectiles={}",
            world.projectiles.snapshot().len()
        );
        assert_eq!(world.projectiles.snapshot().len(), 1);
        let mut hit = false;
        for tick in 1..=8 {
            let frames = world.tick_projectiles_for(&alice, tick);
            if frames
                .iter()
                .any(|(name, _)| *name == PACKET_SET_ENTITY_DATA)
            {
                hit = true;
                break;
            }
        }
        assert!(hit, "arrow should hit the zombie");
        assert_eq!(world.natural_mobs.get(OVERWORLD, id).unwrap().health, 14.0);
        assert!(world.projectiles.snapshot().is_empty());
    }

    #[test]
    fn summon_command_spawns_official_mob_with_op_gate() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(770);
        let op = Uuid::from_u128(771);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&op, "Op");
        assert!(world.set_operator_for(Some(op), "Op", true));
        assert!(system_texts(&world.execute_command_for(&alice, "summon zombie 8 64 8"))
            .join("\n")
            .contains("权限"));
        let frames = world.execute_command_for(&op, "summon zombie 8 64 8");
        assert_eq!(frame_count(&frames, PACKET_ADD_ENTITY), 1);
        assert_eq!(frame_count(&frames, PACKET_SET_ENTITY_DATA), 1);
        let mobs = world.natural_mobs.snapshot_all();
        assert_eq!(mobs.len(), 1);
        assert_eq!(mobs[0].entity_type, spawning::ENTITY_ZOMBIE);
        assert!(mobs[0].hostile);
        assert_eq!(mobs[0].max_health, 20.0);
        assert!(system_texts(&world.execute_command_for(&op, "summon bogus 8 64 8"))
            .join("\n")
            .contains("未知生物"));
    }

    #[test]
    fn natural_mob_ai_chases_players_and_burns_in_daylight() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(750);
        world.spawn_frames_for(&alice, "Alice");
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        for x in 8..=11 {
            for z in 7..=9 {
                world.set_block_in(OVERWORLD, x, 63, z, stone);
            }
        }
        let id = world.natural_mobs.allocate_id();
        let zombie = spawning::NaturalMob {
            entity_id: id,
            uuid: spawning::NaturalMobStore::stable_uuid(id),
            dimension: OVERWORLD.to_string(),
            entity_type: spawning::ENTITY_ZOMBIE,
            hostile: true,
            x: 10.5,
            y: 64.0,
            z: 8.5,
            yaw: 0.0,
            pitch: 0.0,
            health: 20.0,
            max_health: 20.0,
            bucket: region_tick_bucket(OVERWORLD, 0, 0),
        };
        world.natural_mobs.insert(zombie);
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.position = (8.5, 64.0, 8.5);
            session.survival.health = 20.0;
        }
        let frames = world.tick_natural_mob_ai_for(&alice, 20, None);
        let frame_names: Vec<&str> = frames.iter().map(|(name, _)| *name).collect();
        assert!(
            frames
                .iter()
                .any(|(name, _)| *name == PACKET_TELEPORT_ENTITY),
            "frames={frame_names:?} mob={:?}",
            world.natural_mobs.get(OVERWORLD, id)
        );
        let moved = world.natural_mobs.get(OVERWORLD, id).unwrap();
        assert!(moved.x < 10.5, "zombie should move toward player");
        // 紧贴玩家时造成近战伤害。
        let mut close = world.natural_mobs.remove(OVERWORLD, id).unwrap();
        close.x = 9.0;
        world.natural_mobs.insert(close);
        let hit = world.tick_natural_mob_ai_for(&alice, 40, None);
        assert!(hit.iter().any(|(name, _)| *name == PACKET_SET_HEALTH));
        assert!(world.session_snapshot(&alice).unwrap().survival.health < 20.0);
        // 白天露天灼烧：20 次 AI tick（400 tick）后僵尸被 sunlight 烧死。
        world.rules_snapshot();
        for i in 1..=22 {
            world.tick_natural_mob_ai_for(&alice, 40 + i * 20, None);
        }
        assert!(world.natural_mobs.get(OVERWORLD, id).is_none());
    }

    #[test]
    fn dropped_items_fall_and_pick_up_after_delay() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(760);
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        for x in 7..=10 {
            for z in 7..=10 {
                world.set_block_in(OVERWORLD, x, 63, z, stone);
            }
        }
        world.spawn_frames_for(&alice, "Alice");
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.inventory.set(0, ItemStack::new(stone, 3));
            session.inventory.selected = 0;
            session.position = (8.5, 64.0, 8.5);
            session.yaw = 0.0;
        }
        let drop_frames = world.handle_inbound_for(&alice, &player_action(5, (0, 0, 0), 1));
        assert_eq!(frame_count(&drop_frames, PACKET_ADD_ENTITY), 1);
        assert_eq!(frame_count(&drop_frames, PACKET_SET_ENTITY_DATA), 1);
        assert_eq!(world.session_snapshot(&alice).unwrap().inventory.slots[0].count, 2);
        assert_eq!(world.dropped_items.snapshot().len(), 1);

        // 等待冷却并推进重力，掉落物停在地面后被玩家拾取回背包。
        let mut picked = false;
        for tick in 1..=40 {
            let frames = world.tick_dropped_items_for(&alice, tick);
            if frames
                .iter()
                .any(|(name, _)| *name == PACKET_REMOVE_ENTITIES)
            {
                picked = true;
                break;
            }
        }
        assert!(picked, "dropped item should be picked up");
        assert!(world.dropped_items.snapshot().is_empty());
        assert_eq!(world.session_snapshot(&alice).unwrap().inventory.slots[0].count, 3);
    }

    #[test]
    fn climbing_ladder_cancels_fall_damage() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(820);
        world.spawn_frames_for(&alice, "Alice");
        let ladder = world
            .registry
            .block_state_id("minecraft:ladder[facing=north,waterlogged=false]")
            .unwrap_or_else(|| {
                world
                    .registry
                    .block_state_id("minecraft:ladder[facing=south,waterlogged=false]")
                    .unwrap()
            });
        world.set_block_in(OVERWORLD, 8, 64, 7, ladder);
        world.set_block_in(OVERWORLD, 8, 65, 7, ladder);
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.position = (8.5, 70.0, 8.5);
            session.survival.fall_start_y = Some(70.0);
        }
        let frames = world.handle_inbound_for(&alice, &move_player(8.5, 64.0, 8.5, false));
        assert!(
            !frames
                .iter()
                .any(|(name, _)| *name == PACKET_SET_HEALTH),
            "ladder climb should not apply fall damage"
        );
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 20.0);
    }

    #[test]
    fn right_click_toggles_door_trapdoor_and_fence_gate_open_state() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(810);
        world.spawn_frames_for(&alice, "Alice");
        for (name, expected) in [
            (
                "minecraft:oak_door[facing=north,half=upper,hinge=left,open=false,powered=true]",
                "minecraft:oak_door[facing=north,half=upper,hinge=left,open=true,powered=true]",
            ),
            (
                "minecraft:oak_trapdoor[facing=north,half=top,open=false,powered=true,waterlogged=true]",
                "minecraft:oak_trapdoor[facing=north,half=top,open=true,powered=true,waterlogged=true]",
            ),
            (
                "minecraft:oak_fence_gate[facing=north,in_wall=true,open=false,powered=true]",
                "minecraft:oak_fence_gate[facing=north,in_wall=true,open=true,powered=true]",
            ),
        ] {
            let closed = world.registry.block_state_id(name).unwrap();
            let opened = world.registry.block_state_id(expected).unwrap();
            world.set_block_in(OVERWORLD, 8, 64, 8, closed);
            let frames = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 11));
            assert!(frames
                .iter()
                .any(|(id, payload)| *id == PACKET_BLOCK_UPDATE && payload == &block_update_payload((8, 64, 8), opened)));
            assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(opened));
        }
    }

    #[test]
    fn player_join_only_sends_entities_within_tracking_range() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        for i in 0..20_u128 {
            let uuid = Uuid::from_u128(900 + i);
            world.spawn_frames_for(&uuid, &format!("P{i}"));
        }
        // 把前 18 名玩家移到 32 区块之外（超出 4 区块追踪范围）。
        for i in 0..18_u128 {
            let uuid = Uuid::from_u128(900 + i);
            world.update_center_for(&uuid, 20 + i as i32, 0);
        }
        let newcomer = Uuid::from_u128(999);
        let frames = world.spawn_frames_for(&newcomer, "New");
        let add_count = frame_count(&frames, PACKET_ADD_ENTITY);
        assert_eq!(add_count, 2, "only 2 nearby players should be sent");
    }

    #[test]
    fn folia_tick_slot_assignment_covers_all_region_buckets() {
        for count in [1_usize, 2, 4, 8, 16, 32] {
            let mut slots = HashMap::new();
            let uuids: Vec<Uuid> = (0..count)
                .map(|i| Uuid::from_u128(900 + i as u128))
                .collect();
            for uuid in &uuids {
                claim_player_slot(&mut slots, uuid);
            }
            assert_eq!(slots.len(), count.min(TICK_BUCKETS));
            let mut covered = HashSet::new();
            for uuid in &uuids {
                covered.extend(owned_tick_buckets(&slots, uuid));
            }
            assert_eq!(
                covered.len(),
                TICK_BUCKETS,
                "count={count} covered={}",
                covered.len()
            );
        }
    }

    #[test]
    fn buckets_place_and_collect_fluids_and_flint_ignites_fire() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(710);
        world.spawn_frames_for(&alice, "Alice");
        let water_bucket = world.registry.item_id("minecraft:water_bucket").unwrap();
        let empty_bucket = world.registry.item_id("minecraft:bucket").unwrap();
        let flint = world.registry.item_id("minecraft:flint_and_steel").unwrap();
        let water = world.registry.block_state_id("minecraft:water[level=0]").unwrap();
        let planks = world.registry.block_state_id("minecraft:oak_planks").unwrap();
        let fire = world
            .registry
            .block_state_id(crate::tools::FIRE_STATE)
            .unwrap();
        world.set_block_in(OVERWORLD, 8, 63, 8, planks);

        let select = |world: &PlayWorld, item: u32| {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            let mut stack = ItemStack::empty();
            stack.item = item;
            stack.count = 1;
            session.inventory.set(0, stack);
            session.inventory.selected = 0;
        };
        select(&world, water_bucket);
        let placed = world.handle_inbound_for(&alice, &use_item_on(0, (8, 63, 8), 1, 100));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(water));
        assert_eq!(frame_count(&placed, PACKET_BLOCK_UPDATE), 1);
        assert_eq!(frame_count(&placed, PACKET_BLOCK_CHANGED_ACK), 1);
        assert_eq!(
            world.session_snapshot(&alice).unwrap().inventory.slots[0].item,
            empty_bucket
        );

        // 空桶右键水源：收集为空气并返还水桶。
        select(&world, empty_bucket);
        let collected = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 101));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(AIR_STATE_ID as u32));
        assert_eq!(frame_count(&collected, PACKET_BLOCK_UPDATE), 1);
        assert!(collected
            .iter()
            .any(|(name, payload)| *name == PACKET_BLOCK_CHANGED_ACK
                && payload == &block_changed_ack_payload(101)));
        assert_eq!(
            world.session_snapshot(&alice).unwrap().inventory.slots[0].item,
            water_bucket
        );

        // 打火石在可燃气方块上点火，生存消耗 1 点耐久。
        select(&world, flint);
        let ignited = world.handle_inbound_for(&alice, &use_item_on(0, (8, 63, 8), 1, 102));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(fire));
        assert_eq!(frame_count(&ignited, PACKET_BLOCK_UPDATE), 1);
        assert_eq!(
            world.session_snapshot(&alice).unwrap().inventory.slots[0].damage,
            Some(1)
        );
    }

    #[test]
    fn fire_ages_spreads_and_extinguishes_in_rain() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(720);
        let op = Uuid::from_u128(721);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&op, "Op");
        assert!(world.set_operator_for(Some(op), "Op", true));
        let planks = world.registry.block_state_id("minecraft:oak_planks").unwrap();
        let fire0 = world
            .registry
            .block_state_id(crate::tools::FIRE_STATE)
            .unwrap();
        for x in 8..=10 {
            world.set_block_in(OVERWORLD, x, 63, 8, planks);
        }
        world.set_block_in(OVERWORLD, 8, 64, 8, fire0);
        assert!(world
            .fires
            .lock()
            .unwrap()
            .contains(&(OVERWORLD.to_string(), 8, 64, 8)));

        let mut advanced = false;
        for tick in 20..=400 {
            let frames = world.tick_fires_for(&alice, tick);
            if !frames.is_empty() {
                advanced = true;
                break;
            }
        }
        assert!(advanced, "fire should age or spread over ticks");

        // 下雨时露天火焰熄灭并从活跃集合移除。
        world.set_weather_for(&op, crate::weather::Weather::Rain, Some(10_000));
        for tick in 401..=460 {
            world.tick_fires_for(&alice, tick);
        }
        assert!(world.fires.lock().unwrap().is_empty());
    }
}

#[cfg(test)]
mod save_dir_tests {
    use super::level_name_from_properties;
    use std::fs;
    use std::path::PathBuf;

    fn temp_root(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "qexed_play_world_level_name_{label}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn reads_level_name_from_server_properties() {
        let root = temp_root("read");
        fs::write(root.join("server.properties"), "level-name=dungeon_tpl\n").unwrap();
        assert_eq!(
            level_name_from_properties(&root).as_deref(),
            Some("dungeon_tpl")
        );
        // 空值回退默认 world。
        fs::write(root.join("server.properties"), "level-name=\n").unwrap();
        assert_eq!(level_name_from_properties(&root), None);
        // 路径穿越/分隔符拒绝。
        fs::write(root.join("server.properties"), "level-name=../escape\n").unwrap();
        assert_eq!(level_name_from_properties(&root), None);
        // Windows 分隔符（properties 中需 `\\` 转义）同样拒绝。
        fs::write(root.join("server.properties"), "level-name=sub\\\\dir\n").unwrap();
        assert_eq!(level_name_from_properties(&root), None);
        fs::write(root.join("server.properties"), "level-name=sub/dir\n").unwrap();
        assert_eq!(level_name_from_properties(&root), None);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_properties_returns_none() {
        let root = temp_root("missing");
        assert_eq!(level_name_from_properties(&root), None);
        let _ = fs::remove_dir_all(&root);
    }
}