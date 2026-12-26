//! Play 世界状态：按玩家 UUID 保存会话（背包/游戏模式/生存/位置/挖掘），
//! 共享区块缓存与后台流式加载队列，并持久化玩家数据与脏区块。
//!
//! 出生区块与已缓存区块同步下发以避免入服等待；其余区块由后台工作线程异步生成
//! 并经 [`PlayWorld::poll_ready_for`] 按玩家批量下发，移动/交互不阻塞在地形生成上。

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::Instant;

use bytes::BytesMut;
use qexed_sdk_core::CoreSdk;
use uuid::Uuid;

use crate::codec::{
    MIN_Y, PACKET_BLOCK_CHANGED_ACK, PACKET_BLOCK_UPDATE, PACKET_CHUNK_BATCH_FINISHED,
    PACKET_CHUNK_BATCH_START, PACKET_CONTAINER_SET_CONTENT, PACKET_CONTAINER_SET_SLOT,
    PACKET_FORGET_LEVEL_CHUNK, PACKET_GAME_EVENT, PACKET_LEVEL_CHUNK_WITH_LIGHT,
    PACKET_PLAYER_ABILITIES, PACKET_PLAYER_COMBAT_KILL, PACKET_PLAYER_POSITION, PACKET_RESPAWN,
    PACKET_CUSTOM_PAYLOAD, PACKET_SET_CHUNK_CACHE_CENTER, PACKET_SET_CHUNK_CACHE_RADIUS, PACKET_SET_CURSOR_ITEM,
    PACKET_SET_DEFAULT_SPAWN_POSITION, PACKET_SET_EXPERIENCE, PACKET_SET_HEALTH,
    PACKET_SET_HELD_SLOT, PACKET_SET_TIME, PACKET_SYSTEM_CHAT, BUNGEECORD_CHANNEL_MODERN, SERVERBOUND_CHANGE_GAME_MODE,
    SERVERBOUND_CHAT_COMMAND, SERVERBOUND_CHAT_COMMAND_SIGNED, SERVERBOUND_CHAT,
    SERVERBOUND_CLIENT_COMMAND, SERVERBOUND_CONTAINER_CLICK, SERVERBOUND_MOVE_PLAYER_POS,
    SERVERBOUND_MOVE_PLAYER_POS_ROT, SERVERBOUND_MOVE_PLAYER_ROT,
    SERVERBOUND_MOVE_PLAYER_STATUS_ONLY, SERVERBOUND_PLAYER_ACTION, SERVERBOUND_SET_CARRIED_ITEM,
    SERVERBOUND_SET_CREATIVE_MODE_SLOT, SERVERBOUND_USE_ITEM_ON,
    block_changed_ack_payload, block_update_payload, bungeecord_connect_payload,
    chunk_batch_finished_payload,
    chunk_batch_start_payload, container_set_content_payload, container_set_slot_payload,
    custom_payload_payload,
    forget_level_chunk_payload, game_event_payload, inventory_to_menu_slot, menu_slot_to_inventory,
    player_abilities_payload_for, player_combat_kill_payload, player_position_payload, read_f32_be,
    read_f64_be, read_i16_be, read_i64_be, read_string, read_u8, read_varint, respawn_payload_in,
    set_chunk_cache_center_payload, set_chunk_cache_radius_payload, set_cursor_item_payload,
    set_default_spawn_position_payload, set_experience_payload, set_health_payload_values,
    set_held_slot_payload, set_time_payload, split_inbound, system_chat_payload, unpack_block_pos,
};
use crate::commands::{self, Command};
use crate::dimension::{self, OVERWORLD};
use crate::nbt_chunk::ChunkData;
use crate::player::{
    GameMode, Inventory, ItemStack, MAX_HEALTH, PendingDig, PlayerSession, block_hardness,
    drop_item_for_block_state, load_player_data, save_player_data, xp_needed_for_level,
    xp_state_for_total,
};
use crate::registry::{AIR_STATE_ID, Registry};
use crate::external_bridge::{self, ExternalAction, ExternalEvent, ExternalPlayer, ExternalPose};

pub type ReplyFrames = Vec<(&'static str, Vec<u8>)>;

/// 内存中保留的区块缓存上限，避免走遍大地图时无限增长。
const MAX_DIRTY_CHUNKS: usize = 512;

struct WorkQueue {
    queue: VecDeque<(Uuid, String, (i32, i32))>,
    inflight: HashSet<(Uuid, String, (i32, i32))>,
}

impl WorkQueue {
    fn new() -> Self {
        Self {
            queue: VecDeque::new(),
            inflight: HashSet::new(),
        }
    }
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
    inventory: Vec<(u32, i32)>,
}

/// 由 `CoreSdk` 当前区块引擎驱动的轻量 Play 世界。
pub struct PlayWorld {
    core: CoreSdk,
    registry: &'static Registry,
    view_radius: i32,
    save_dir: Option<PathBuf>,
    players: Mutex<HashMap<Uuid, PlayerSession>>,
    /// 按维度分隔的区块缓存：`dimension -> (cx, cz) -> ChunkData`。
    chunks: Mutex<HashMap<String, HashMap<(i32, i32), ChunkData>>>,
    work: Mutex<WorkQueue>,
    work_cond: Condvar,
    /// 后台就绪区块：`(owner, dimension, (cx, cz), 779 payload)`。
    ready: Mutex<Vec<(Uuid, String, (i32, i32), Vec<u8>)>>,
    broadcasts: Mutex<HashMap<Uuid, VecDeque<ReplyFrames>>>,
    world_time: AtomicI64,
    seed: i64,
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
        let registry = Registry::get();
        let seed = std::env::var("QEXED_WORLD_SEED")
            .ok()
            .and_then(|raw| raw.trim().parse::<i64>().ok())
            .unwrap_or(0);
        let world = Arc::new(Self {
            core,
            registry,
            view_radius: view_radius.clamp(0, 3),
            save_dir,
            players: Mutex::new(HashMap::new()),
            chunks: Mutex::new(HashMap::new()),
            work: Mutex::new(WorkQueue::new()),
            work_cond: Condvar::new(),
            ready: Mutex::new(Vec::new()),
            broadcasts: Mutex::new(HashMap::new()),
            world_time: AtomicI64::new(0),
            seed,
        });
        // 进程级世界：后台工作线程持 Weak，世界释放后下一个循环自动退出。
        let weak = Arc::downgrade(&world);
        std::thread::Builder::new()
            .name("qexed-play-chunks".into())
            .spawn(move || Self::background_worker(weak))
            .expect("spawn chunk worker");
        world
    }

    fn background_worker(weak: Weak<Self>) {
        loop {
            let Some(world) = weak.upgrade() else {
                return;
            };
            let (uuid, dimension, coord) = {
                let mut queue = world.work.lock().unwrap_or_else(|e| e.into_inner());
                loop {
                    if let Some(item) = queue.queue.pop_front() {
                        queue.inflight.insert(item.clone());
                        break item;
                    }
                    queue = world
                        .work_cond
                        .wait(queue)
                        .unwrap_or_else(|e| e.into_inner());
                }
            };
            let built = world.build_chunk_frame(&uuid, &dimension, coord);
            {
                let mut queue = world.work.lock().unwrap_or_else(|e| e.into_inner());
                queue.inflight.remove(&(uuid, dimension.clone(), coord));
            }
            if let Some(payload) = built {
                world
                    .ready
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push((uuid, dimension, coord, payload));
            }
        }
    }

    /// 后台生成单个区块并编码为 779 帧；若玩家已走远/离开/切换维度则跳过。
    fn build_chunk_frame(
        &self,
        uuid: &Uuid,
        dimension: &str,
        coord: (i32, i32),
    ) -> Option<Vec<u8>> {
        let (center, already_sent) = {
            let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            let session = players.get(uuid)?;
            if session.dimension != dimension {
                return None;
            }
            (session.center, session.sent.contains(&coord))
        };
        if already_sent {
            return None;
        }
        if !Self::surrounding(center.0, center.1, self.view_radius).contains(&coord) {
            return None;
        }
        self.chunk_in(dimension, coord.0, coord.1).ok()?;
        let guard = self.chunks.lock().unwrap_or_else(|e| e.into_inner());
        let chunk = guard.get(dimension)?.get(&coord)?;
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
        let queue = self.work.lock().unwrap_or_else(|e| e.into_inner());
        queue.queue.len() + queue.inflight.len()
    }

    pub fn ready_len(&self) -> usize {
        self.ready
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len()
    }

    /// 读取或惰性生成主世界区块：启用存档时优先读 `.mca`，否则经 `CoreSdk::generate_chunk_in`。
    pub fn chunk(&self, cx: i32, cz: i32) -> Result<(), String> {
        self.chunk_in(OVERWORLD, cx, cz)
    }

    /// 读取或惰性生成指定维度区块：启用存档时优先读该维度 `.mca`，
    /// 否则经 `CoreSdk::generate_chunk_in` 交给当前区块引擎/自定义世界。
    pub fn chunk_in(&self, dimension: &str, cx: i32, cz: i32) -> Result<(), String> {
        let dimension = dimension::normalize(dimension)
            .ok_or_else(|| format!("invalid dimension `{dimension}`"))?;
        {
            let guard = self.chunks.lock().unwrap_or_else(|e| e.into_inner());
            if guard
                .get(&dimension)
                .is_some_and(|chunks| chunks.contains_key(&(cx, cz)))
            {
                return Ok(());
            }
        }
        if let Some(save) = &self.save_dir {
            let region = qexed_world::region::region_path(
                &dimension::region_dir(save, &dimension),
                cx,
                cz,
            );
            let local_x = cx.rem_euclid(32);
            let local_z = cz.rem_euclid(32);
            if let Ok(Some(bytes)) = qexed_world::region::read_chunk(&region, local_x, local_z) {
                if let Ok(data) = ChunkData::from_nbt(&bytes, self.registry) {
                    let mut guard = self.chunks.lock().unwrap_or_else(|e| e.into_inner());
                    guard
                        .entry(dimension.clone())
                        .or_default()
                        .entry((cx, cz))
                        .or_insert(data);
                    return Ok(());
                }
            }
        }
        let nbt = self.core.generate_chunk_in(&dimension, cx, cz)?;
        let data = ChunkData::from_nbt(&nbt, self.registry)?;
        let mut guard = self.chunks.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .entry(dimension)
            .or_default()
            .entry((cx, cz))
            .or_insert(data);
        Ok(())
    }

    fn persist_chunk_in(&self, dimension: &str, cx: i32, cz: i32) {
        let Some(save) = &self.save_dir else {
            return;
        };
        let Some(dimension) = dimension::normalize(dimension) else {
            return;
        };
        let bytes = {
            let mut guard = self.chunks.lock().unwrap_or_else(|e| e.into_inner());
            let Some(chunk) = guard
                .get_mut(&dimension)
                .and_then(|chunks| chunks.get_mut(&(cx, cz)))
            else {
                return;
            };
            if !chunk.dirty {
                return;
            }
            let Ok(bytes) = chunk.to_nbt_bytes(self.registry) else {
                return;
            };
            chunk.dirty = false;
            bytes
        };
        let region = qexed_world::region::region_path(
            &dimension::region_dir(save, &dimension),
            cx,
            cz,
        );
        let local_x = cx.rem_euclid(32);
        let local_z = cz.rem_euclid(32);
        let _ = qexed_world::region::write_chunk(&region, local_x, local_z, &bytes);
    }

    /// 将尚未发送且未排队的区块交给后台工作线程生成。
    fn enqueue_for(&self, uuid: &Uuid, dimension: &str, coords: &[(i32, i32)]) {
        let mut queue = self.work.lock().unwrap_or_else(|e| e.into_inner());
        for &coord in coords {
            let key = (*uuid, dimension.to_string(), coord);
            if !queue.queue.contains(&key) && !queue.inflight.contains(&key) {
                queue.queue.push_back(key);
            }
        }
        self.work_cond.notify_all();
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
        let guard = self.chunks.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .get(&dimension)?
            .get(&(cx, cz))?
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
        let prev = {
            let mut guard = self.chunks.lock().unwrap_or_else(|e| e.into_inner());
            let chunk = guard.get_mut(&dimension)?.get_mut(&(cx, cz))?;
            let lx = x.rem_euclid(16);
            let lz = z.rem_euclid(16);
            let prev = chunk.block(lx, y, lz)?;
            if chunk.set_block(lx, y, lz, state_id) {
                Some(prev)
            } else {
                None
            }
        };
        if prev.is_some() {
            self.persist_chunk_in(&dimension, cx, cz);
        }
        prev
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
    fn cached_chunk_frames(
        &self,
        dimension: &str,
        coords: &[(i32, i32)],
    ) -> (ReplyFrames, Vec<(i32, i32)>) {
        let mut frames = ReplyFrames::new();
        let mut loaded = Vec::new();
        let guard = self.chunks.lock().unwrap_or_else(|e| e.into_inner());
        let Some(chunks) = guard.get(dimension) else {
            return (frames, loaded);
        };
        for &coord in coords {
            if let Some(chunk) = chunks.get(&coord) {
                frames.push((
                    PACKET_LEVEL_CHUNK_WITH_LIGHT,
                    chunk.level_chunk_with_light_payload(),
                ));
                loaded.push(coord);
            }
        }
        (frames, loaded)
    }

    fn join_tail_frames(&self, snap: &SpawnSnapshot, spawn_y: i32) -> ReplyFrames {
        let time = self.world_time.load(Ordering::Relaxed);
        vec![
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
            (PACKET_SET_HELD_SLOT, set_held_slot_payload(snap.selected)),
        ]
    }

    /// 生成进入 Play 的初始世界帧（视距、出生区块、出生点、背包、游戏模式）。
    pub fn spawn_frames(&self) -> ReplyFrames {
        self.spawn_frames_for(&Uuid::nil(), "")
    }

    /// 为指定玩家生成入服帧；若启用存档则从 `<save>/playerdata` 恢复状态
    /// （含维度）。存档维度非主世界时先附加 `respawn` 帧切换客户端维度。
    pub fn spawn_frames_for(&self, uuid: &Uuid, username: &str) -> ReplyFrames {
        self.spawn_frames_with(uuid, username, true)
    }

    fn spawn_frames_with(
        &self,
        uuid: &Uuid,
        username: &str,
        emit_dimension_respawn: bool,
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
                inventory: session.inventory.pairs(),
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
        self.chunk_in(&snap.dimension, snap.cx, snap.cz)
            .expect("generate spawn chunk");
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
        if external_bridge::has_sink() {
            if let Some(player) = self.external_player(uuid) {
                let actions = external_bridge::dispatch(ExternalEvent::PlayerJoin { player });
                frames.extend(self.apply_external_actions(uuid, actions));
            }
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
    /// `respawn` 帧 + 新维度初始世界帧。维度名非法或当前引擎不支持时返回空。
    pub fn switch_dimension_for(&self, uuid: &Uuid, dimension: &str) -> ReplyFrames {
        let Some(normalized) = dimension::normalize(dimension) else {
            return Vec::new();
        };
        if !self.core.supports_dimension(&normalized) && !dimension::is_vanilla(&normalized) {
            return Vec::new();
        }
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
        frames.extend(self.spawn_frames_with(uuid, &username, false));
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
        let mut ready = self.ready.lock().unwrap_or_else(|e| e.into_inner());
        if ready.is_empty() {
            return Vec::new();
        }
        let mut mine = Vec::new();
        let mut keep = Vec::with_capacity(ready.len());
        for (owner, ready_dimension, coord, payload) in ready.drain(..) {
            if owner == *uuid {
                if ready_dimension == dimension {
                    mine.push((coord, payload));
                }
            } else {
                keep.push((owner, ready_dimension, coord, payload));
            }
        }
        *ready = keep;
        drop(ready);

        let mut chunk_frames = ReplyFrames::new();
        {
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            let Some(session) = players.get_mut(uuid) else {
                return Vec::new();
            };
            for (coord, payload) in mine {
                if target.contains(&coord) && session.sent.insert(coord) {
                    chunk_frames.push((PACKET_LEVEL_CHUNK_WITH_LIGHT, payload));
                }
            }
        }
        if chunk_frames.is_empty() {
            return Vec::new();
        }
        let count = chunk_frames.len() as i32;
        let mut out = ReplyFrames::with_capacity(chunk_frames.len() + 2);
        out.push((PACKET_CHUNK_BATCH_START, chunk_batch_start_payload()));
        out.extend(chunk_frames);
        out.push((PACKET_CHUNK_BATCH_FINISHED, chunk_batch_finished_payload(count)));
        out
    }

    /// 玩家中心区块变化时增量卸载离开视距的区块、立即下发已缓存的新区块，
    /// 其余新区块交给后台线程异步生成（nil UUID 玩家）。
    pub fn update_center(&self, cx: i32, cz: i32) -> ReplyFrames {
        self.update_center_for(&Uuid::nil(), cx, cz)
    }

    pub fn update_center_for(&self, uuid: &Uuid, cx: i32, cz: i32) -> ReplyFrames {
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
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
            let mut chunks = self.chunks.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(map) = chunks.get_mut(&dimension) {
                if map.get(&(x, z)).is_some_and(|data| !data.dirty) {
                    map.remove(&(x, z));
                }
            }
        }

        // 防止区块缓存无限增长：超限时淘汰该维度离当前中心最远的非已发送区块。
        {
            let mut chunks = self.chunks.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(map) = chunks.get_mut(&dimension) {
                if map.len() > MAX_DIRTY_CHUNKS {
                    let mut keys: Vec<(i32, i32)> = map.keys().copied().collect();
                    keys.sort_by_key(|&(x, z)| {
                        std::cmp::Reverse((x - cx).abs().max((z - cz).abs()))
                    });
                    for key in keys.into_iter().take(map.len() - MAX_DIRTY_CHUNKS) {
                        if !session.sent.contains(&key) {
                            map.remove(&key);
                        }
                    }
                }
            }
        }

        out.push((
            PACKET_SET_CHUNK_CACHE_CENTER,
            set_chunk_cache_center_payload(cx, cz),
        ));
        let load: Vec<(i32, i32)> = target_vec
            .into_iter()
            .filter(|coord| !session.sent.contains(coord))
            .collect();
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
        session.center = (cx, cz);
        let still_needed: Vec<(i32, i32)> = load
            .into_iter()
            .filter(|coord| !session.sent.contains(coord))
            .collect();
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
            SERVERBOUND_SET_CARRIED_ITEM => self.handle_set_carried_item_for(uuid, payload),
            SERVERBOUND_CONTAINER_CLICK => self.handle_container_click_for(uuid, payload),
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
            SERVERBOUND_CLIENT_COMMAND => self.handle_client_command_for(uuid, payload),
            SERVERBOUND_CHANGE_GAME_MODE => self.handle_change_game_mode_for(uuid, payload),
            _ => Vec::new(),
        }
    }

    /// 玩家每 tick 更新：下发区块/广播/时间/生存状态，并处理挖掘完成与周期存档。
    pub fn on_tick_for(&self, uuid: &Uuid, tick: u64) -> ReplyFrames {
        let mut frames = self.poll_ready_for(uuid);
        if let Ok(mut map) = self.broadcasts.lock() {
            if let Some(queue) = map.get_mut(uuid) {
                while let Some(batch) = queue.pop_front() {
                    frames.extend(batch);
                }
            }
        }
        let mut broadcast_batch: ReplyFrames = Vec::new();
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
                    session.survival.tick(session.position.1);
                }
                frames.extend(Self::prepare_survival_sync(session));
                if !session.survival.dead {
                    if let Some(dig) = session.pending_dig {
                        if dig.can_finish(Instant::now()) {
                            session.pending_dig = None;
                            if let Some(current) = self.get_block_in(
                                &dimension,
                                dig.position.0,
                                dig.position.1,
                                dig.position.2,
                            ) {
                                if current != AIR_STATE_ID as u32 && current == dig.state_id {
                                    let before = frames.len();
                                    self.apply_break(
                                        session,
                                        dig.position.0,
                                        dig.position.1,
                                        dig.position.2,
                                        current,
                                        &mut frames,
                                    );
                                    broadcast_batch.extend(frames[before..].iter().cloned());
                                }
                            }
                        }
                    }
                }
            }
            if let Some(save) = &self.save_dir {
                if tick % 100 == 0 {
                    let _ = save_player_data(save, uuid, self.registry, session);
                }
            }
        }
        // 仅把方块更新广播给同维度其他玩家（背包/血量帧与 actor 绑定）。
        let block_only: ReplyFrames = broadcast_batch
            .into_iter()
            .filter(|(name, _)| *name == PACKET_BLOCK_UPDATE)
            .collect();
        self.broadcast_except_in(uuid, block_dimension.as_deref(), &block_only);

        // 时间同步：每 25 tick（约 1s）发送一次包含 overworld clock 的 set_time（20 tick/s）。
        if tick > 0 && tick % 25 == 0 {
            let time = self.world_time.fetch_add(20, Ordering::Relaxed) + 20;
            frames.push((
                PACKET_SET_TIME,
                set_time_payload(time, Some((0, time, 0.0, 1.0))),
            ));
        }
        if external_bridge::has_sink() {
            if let Some(player) = self.external_player(uuid) {
                let actions = external_bridge::dispatch(ExternalEvent::PlayerTick { tick, player });
                frames.extend(self.apply_external_actions(uuid, actions));
            }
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
        let dirty: Vec<(String, (i32, i32))> = {
            let guard = self.chunks.lock().unwrap_or_else(|e| e.into_inner());
            guard
                .iter()
                .flat_map(|(dimension, chunks)| {
                    chunks
                        .iter()
                        .filter(|(_, chunk)| chunk.dirty)
                        .map(|(coord, _)| (dimension.clone(), *coord))
                })
                .collect()
        };
        for (dimension, (cx, cz)) in dirty {
            self.persist_chunk_in(&dimension, cx, cz);
        }
        {
            let mut ready = self.ready.lock().unwrap_or_else(|e| e.into_inner());
            ready.retain(|(owner, _, _, _)| owner != uuid);
        }
        if let Ok(mut map) = self.broadcasts.lock() {
            map.remove(uuid);
        }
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

    fn prepare_survival_sync(session: &mut PlayerSession) -> ReplyFrames {
        let mut out = Vec::new();
        if session.survival.dead && !session.death_notified {
            session.death_notified = true;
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
        }
        if session.health_changed() {
            let (health, food, saturation) = session.survival.snapshot();
            out.push((
                PACKET_SET_HEALTH,
                set_health_payload_values(health, food, saturation),
            ));
            session.last_health_sent = (health, food, saturation);
        }
        out
    }

    fn inventory_frames(inventory: &Inventory) -> ReplyFrames {
        vec![
            (
                PACKET_CONTAINER_SET_CONTENT,
                container_set_content_payload(&inventory.pairs()),
            ),
            (
                PACKET_SET_CURSOR_ITEM,
                set_cursor_item_payload(inventory.cursor.item, inventory.cursor.count),
            ),
        ]
    }

    /// 破坏方块：更新区块、广播给其他玩家，并在生存模式把掉落物放入背包。
    fn apply_break(
        &self,
        session: &mut PlayerSession,
        x: i32,
        y: i32,
        z: i32,
        state_id: u32,
        out: &mut ReplyFrames,
    ) {
        let dimension = session.dimension.clone();
        if self
            .set_block_in(&dimension, x, y, z, AIR_STATE_ID as u32)
            .is_some()
        {
            out.push((
                PACKET_BLOCK_UPDATE,
                block_update_payload((x, y, z), AIR_STATE_ID as u32),
            ));
        }
        if session.game_mode.is_survival_like() {
            if let Some(item) = drop_item_for_block_state(self.registry, state_id) {
                let leftover = session.inventory.add_item(item, 1);
                if leftover == 0 {
                    out.push((
                        PACKET_CONTAINER_SET_CONTENT,
                        container_set_content_payload(&session.inventory.pairs()),
                    ));
                }
            }
        }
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
            session.position = (x, y, z);
            if let Some(yaw) = yaw {
                if yaw.is_finite() {
                    session.yaw = yaw;
                }
            }
            if let Some(pitch) = pitch {
                if pitch.is_finite() {
                    session.pitch = pitch;
                }
            }
            if session.game_mode.is_survival_like() && !session.survival.dead {
                if let Some(damage) = session.survival.on_move(y, on_ground) {
                    session.survival.damage(damage);
                }
                out.extend(Self::prepare_survival_sync(session));
            }
        }
        out.extend(self.update_center_for(uuid, cx, cz));
        if external_bridge::has_sink() {
            if let Some(player) = self.external_player(uuid) {
                let block_name = self
                    .get_block_in(&player.dimension, player.x.floor() as i32, player.y.floor() as i32, player.z.floor() as i32)
                    .and_then(|state| self.registry.block_state_name(state).map(str::to_string))
                    .unwrap_or_default();
                let actions = external_bridge::dispatch(ExternalEvent::PlayerMove {
                    player,
                    previous,
                    block_name,
                });
                out.extend(self.apply_external_actions(uuid, actions));
            }
        }
        out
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
    fn handle_move_status_for(&self, _uuid: &Uuid, _payload: &[u8]) -> ReplyFrames {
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

        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        let dimension = session.dimension.clone();

        match action {
            // START_DESTROY_BLOCK
            0 => {
                if session.game_mode.is_survival_like() && !session.survival.dead {
                    if let Some(prev) = self.get_block_in(&dimension, x, y, z) {
                        if prev != AIR_STATE_ID as u32 {
                            let name = self
                                .registry
                                .block_state_name(prev)
                                .unwrap_or("minecraft:stone");
                            let hardness = block_hardness(name);
                            if hardness.is_finite() {
                                let dig = PendingDig::new((x, y, z), prev, now, hardness);
                                if dig.can_finish(now) {
                                    session.pending_dig = None;
                                    let before = out.len();
                                    self.apply_break(session, x, y, z, prev, &mut out);
                                    block_broadcast.extend(out[before..].iter().cloned());
                                } else {
                                    session.pending_dig = Some(dig);
                                }
                            } else {
                                session.pending_dig = None;
                            }
                        }
                    }
                    out.push((
                        PACKET_BLOCK_CHANGED_ACK,
                        block_changed_ack_payload(sequence),
                    ));
                } else if session.game_mode.is_creative() {
                    if let Some(prev) = self.get_block_in(&dimension, x, y, z) {
                        if prev != AIR_STATE_ID as u32
                            && self
                                .set_block_in(&dimension, x, y, z, AIR_STATE_ID as u32)
                                .is_some()
                        {
                            out.push((
                                PACKET_BLOCK_UPDATE,
                                block_update_payload((x, y, z), AIR_STATE_ID as u32),
                            ));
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
                    if let Some(prev) = self.get_block_in(&dimension, x, y, z) {
                        if prev != AIR_STATE_ID as u32
                            && self
                                .set_block_in(&dimension, x, y, z, AIR_STATE_ID as u32)
                                .is_some()
                        {
                            out.push((
                                PACKET_BLOCK_UPDATE,
                                block_update_payload((x, y, z), AIR_STATE_ID as u32),
                            ));
                        }
                    }
                    out.push((
                        PACKET_BLOCK_CHANGED_ACK,
                        block_changed_ack_payload(sequence),
                    ));
                } else if session.game_mode.is_survival_like() && !session.survival.dead {
                    let pending = session.pending_dig.take();
                    if let Some(dig) = pending {
                        if dig.position == (x, y, z) && dig.can_finish(now) {
                            if let Some(current) = self.get_block_in(&dimension, x, y, z) {
                                if current != AIR_STATE_ID as u32 && current == dig.state_id {
                                    let before = out.len();
                                    self.apply_break(session, x, y, z, current, &mut out);
                                    block_broadcast.extend(out[before..].iter().cloned());
                                }
                            }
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
            // DROP_ALL_ITEMS / DROP_ITEM
            4 | 5 => {
                let slot = session.inventory.selected_index();
                let stack = session.inventory.get(slot);
                if !stack.is_empty() {
                    let remove = if action == 4 { stack.count } else { 1 };
                    let left = stack.count - remove;
                    session.inventory.set(
                        slot,
                        if left > 0 {
                            ItemStack::new(stack.item, left)
                        } else {
                            ItemStack::empty()
                        },
                    );
                    let current = session.inventory.get(slot);
                    out.push((
                        PACKET_CONTAINER_SET_SLOT,
                        container_set_slot_payload(
                            inventory_to_menu_slot(slot),
                            current.item,
                            current.count,
                        ),
                    ));
                }
            }
            _ => {}
        }
        drop(players);
        self.broadcast_except_in(uuid, Some(&dimension), &block_broadcast);
        out
    }

    /// `ServerboundUseItemOnPacket`：
    /// `hand:VarInt + BlockHitResult(pos:i64, direction:u8, 3×f32, 2×bool) + sequence:VarInt`。
    fn handle_use_item_on_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        if read_varint(payload, &mut idx).is_none() {
            return Vec::new();
        }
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

        let mut out = ReplyFrames::new();
        let mut block_broadcast: ReplyFrames = Vec::new();
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        let dimension = session.dimension.clone();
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
            if let Some(state_id) = state_id {
                if self.get_block_in(&dimension, tx, ty, tz) == Some(AIR_STATE_ID as u32)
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
                                current.item,
                                current.count,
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
        drop(players);
        self.broadcast_except_in(uuid, Some(&dimension), &block_broadcast);
        if !block_broadcast.is_empty() && external_bridge::has_sink() {
            if let Some(player) = self.external_player(uuid) {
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
        if container_id != 0 {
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
        if external_bridge::has_sink() {
            if let Some(player) = self.external_player(uuid) {
                let actions = external_bridge::dispatch(ExternalEvent::ContainerClick {
                    player,
                    slot,
                    button: button as i8,
                });
                out.extend(self.apply_external_actions(uuid, actions));
            }
        }
        out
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
            container_set_slot_payload(slot, current.item, current.count),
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
        self.broadcast_except(uuid, &[frame.clone()]);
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
        let (mode, username) = {
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            let Some(session) = players.get_mut(uuid) else {
                return Vec::new();
            };
            if !session.survival.dead {
                return Vec::new();
            }
            session.survival.reset();
            session.pending_dig = None;
            session.position = (8.5, spawn_y as f64, 8.5);
            session.yaw = 0.0;
            session.pitch = 0.0;
            session.death_notified = false;
            session.last_health_sent = session.survival.snapshot();
            (session.game_mode, session.username.clone())
        };
        let mut frames = vec![(
            PACKET_RESPAWN,
            respawn_payload_in(&dimension, mode.as_u8(), 3),
        )];
        frames.extend(self.spawn_frames_with(uuid, &username, false));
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
        Some(ExternalPlayer {
            uuid: uuid.to_string(),
            username: session.username.clone(),
            entity_id: (uuid.as_u128().wrapping_mul(0x9E37_79B9_7F4A_7C15) as i64) as i32,
            dimension: session.dimension.clone(),
            language: "zh-CN".to_string(),
            game_mode: session.game_mode.as_u8() as i32,
            x: session.position.0,
            y: session.position.1,
            z: session.position.2,
            yaw: session.yaw,
            pitch: session.pitch,
            on_ground: false,
        })
    }

    /// 将外部事件插件返回的动作在 r1 PlayWorld 中落地。
    fn apply_external_actions(&self, uuid: &Uuid, actions: Vec<ExternalAction>) -> ReplyFrames {
        let mut out = ReplyFrames::new();
        for action in actions {
            match action {
                ExternalAction::SystemMessage(text) => Self::system_msg(&mut out, &text),
                ExternalAction::Teleport {
                    x,
                    y,
                    z,
                    yaw,
                    pitch,
                } => {
                    out.extend(self.teleport_for(uuid, x, y, z));
                    if yaw.is_some() || pitch.is_some() {
                        if let Ok(mut players) = self.players.lock() {
                            if let Some(session) = players.get_mut(uuid) {
                                if let Some(yaw) = yaw {
                                    session.yaw = yaw;
                                }
                                if let Some(pitch) = pitch {
                                    session.pitch = pitch;
                                }
                            }
                        }
                    }
                }
                ExternalAction::GiveItem { item, count } => {
                    let name = commands::normalize_item_name(&item);
                    if let Some(id) = self.registry.item_id(&name) {
                        if let Ok(mut players) = self.players.lock() {
                            if let Some(session) = players.get_mut(uuid) {
                                session.inventory.add_item(id, count.max(1));
                                out.extend(Self::inventory_frames(&session.inventory));
                            }
                        }
                    }
                }
                ExternalAction::ResetInventory => {
                    if let Ok(mut players) = self.players.lock() {
                        if let Some(session) = players.get_mut(uuid) {
                            session.inventory.clear();
                            out.extend(Self::inventory_frames(&session.inventory));
                        }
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
                    if let Ok(mut players) = self.players.lock() {
                        if let Some(session) = players.get_mut(uuid) {
                            if session.survival.damage(amount) {
                                Self::system_msg(&mut out, &format!("{} died", session.username));
                                out.extend(Self::prepare_survival_sync(session));
                            }
                        }
                    }
                }
                ExternalAction::SetTitle(text) => Self::system_msg(&mut out, &text),
                ExternalAction::OpenMenu(menu) => {
                    Self::system_msg(&mut out, &format!("打开菜单: {menu}"));
                }
                ExternalAction::SetBlock { dimension, x, y, z, block } => {
                    let state = self
                        .registry
                        .block_state_id(&block)
                        .unwrap_or(u32::from(AIR_STATE_ID));
                    if self.set_block_in(&dimension, x, y, z, state).is_some() {
                        self.broadcast_external_block_update(&dimension, x, y, z, state);
                    }
                }
                ExternalAction::BreakBlock { dimension, x, y, z } => {
                    let state = u32::from(AIR_STATE_ID);
                    if self.set_block_in(&dimension, x, y, z, state).is_some() {
                        self.broadcast_external_block_update(&dimension, x, y, z, state);
                    }
                }
            }
        }
        out
    }

    fn system_msg(out: &mut ReplyFrames, text: &str) {
        out.push((PACKET_SYSTEM_CHAT, system_chat_payload(text, false)));
    }

    fn execute_command_for(&self, uuid: &Uuid, command: &str) -> ReplyFrames {
        if external_bridge::has_sink() {
            if let Some(player) = self.external_player(uuid) {
                let actions = external_bridge::dispatch(ExternalEvent::Command {
                    player,
                    command: command.to_string(),
                });
                if !actions.is_empty() {
                    return self.apply_external_actions(uuid, actions);
                }
            }
        }
        let parsed = commands::parse(command);
        let mut out = ReplyFrames::new();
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
                        } else if !self.core.supports_dimension(&target)
                            && !dimension::is_vanilla(&target)
                        {
                            Self::system_msg(&mut out, &format!("当前引擎不支持维度：{target}"));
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
                        "用法：/dimension <overworld|nether|end>",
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
                let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(session) = players.get_mut(uuid) {
                    if !session.survival.dead {
                        session.survival.damage(MAX_HEALTH);
                    }
                    out.extend(Self::prepare_survival_sync(session));
                }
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
