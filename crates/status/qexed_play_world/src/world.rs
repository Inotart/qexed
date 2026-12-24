//! Play 世界状态：区块缓存、出生点、方块放置/破坏状态机与动态流式加载/卸载。
//!
//! 出生区块与已缓存区块同步下发以避免入服等待；其余区块由后台工作线程异步生成
//! 并经 [`PlayWorld::poll_ready`] 按批下发，移动/交互不阻塞在地形生成上。

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Condvar, Mutex, Weak};

use bytes::BytesMut;
use qexed_sdk_core::CoreSdk;

use crate::codec::{
    MIN_Y, PACKET_BLOCK_CHANGED_ACK, PACKET_BLOCK_UPDATE, PACKET_CHUNK_BATCH_FINISHED,
    PACKET_CHUNK_BATCH_START, PACKET_CONTAINER_SET_CONTENT, PACKET_FORGET_LEVEL_CHUNK,
    PACKET_GAME_EVENT, PACKET_LEVEL_CHUNK_WITH_LIGHT, PACKET_PLAYER_ABILITIES,
    PACKET_PLAYER_POSITION, PACKET_SET_CHUNK_CACHE_CENTER, PACKET_SET_CHUNK_CACHE_RADIUS,
    PACKET_SET_DEFAULT_SPAWN_POSITION, PACKET_SET_HEALTH, PACKET_SET_HELD_SLOT,
    SERVERBOUND_MOVE_PLAYER_POS, SERVERBOUND_MOVE_PLAYER_POS_ROT, SERVERBOUND_PLAYER_ACTION,
    SERVERBOUND_USE_ITEM_ON, block_changed_ack_payload, block_update_payload,
    chunk_batch_finished_payload, chunk_batch_start_payload, container_set_content_payload,
    default_inventory, forget_level_chunk_payload, game_event_payload, player_abilities_payload,
    player_position_payload, read_f64_be, read_i64_be, read_u8, read_varint,
    set_chunk_cache_center_payload, set_chunk_cache_radius_payload,
    set_default_spawn_position_payload, set_health_payload, set_held_slot_payload, split_inbound,
};
use crate::nbt_chunk::ChunkData;
use crate::registry::{AIR_STATE_ID, Registry};

pub type ReplyFrames = Vec<(&'static str, Vec<u8>)>;

/// 内存中保留的脏区块上限，避免走遍大地图时玩家改动无限增长。
const MAX_DIRTY_CHUNKS: usize = 512;

struct WorkQueue {
    queue: VecDeque<(i32, i32)>,
    inflight: HashSet<(i32, i32)>,
}

impl WorkQueue {
    fn new() -> Self {
        Self {
            queue: VecDeque::new(),
            inflight: HashSet::new(),
        }
    }
}

/// 由 `CoreSdk` 当前区块引擎驱动的轻量 Play 世界。
pub struct PlayWorld {
    core: CoreSdk,
    registry: &'static Registry,
    view_radius: i32,
    center: Mutex<(i32, i32)>,
    chunks: Mutex<HashMap<(i32, i32), ChunkData>>,
    sent: Mutex<HashSet<(i32, i32)>>,
    inventory: Vec<(u32, i32)>,
    work: Mutex<WorkQueue>,
    work_cond: Condvar,
    ready: Mutex<Vec<((i32, i32), Vec<u8>)>>,
}

impl PlayWorld {
    pub fn new(core: CoreSdk) -> Arc<Self> {
        let raw = std::env::var("QEXED_PLAY_VIEW_RADIUS")
            .or_else(|_| std::env::var("QEXED_PLAY_SPAWN_RADIUS"))
            .ok()
            .and_then(|raw| raw.trim().parse::<i32>().ok())
            .unwrap_or(1);
        Self::with_spawn_radius(core, raw)
    }

    /// 兼容旧构造名：设置以玩家为中心的方形区块视距半径（0..=3）。
    pub fn with_spawn_radius(core: CoreSdk, view_radius: i32) -> Arc<Self> {
        Self::with_view_radius(core, view_radius)
    }

    pub fn with_view_radius(core: CoreSdk, view_radius: i32) -> Arc<Self> {
        let registry = Registry::get();
        let inventory = default_inventory(registry);
        let world = Arc::new(Self {
            core,
            registry,
            view_radius: view_radius.clamp(0, 3),
            center: Mutex::new((0, 0)),
            chunks: Mutex::new(HashMap::new()),
            sent: Mutex::new(HashSet::new()),
            inventory,
            work: Mutex::new(WorkQueue::new()),
            work_cond: Condvar::new(),
            ready: Mutex::new(Vec::new()),
        });
        // 进程级单例世界：后台工作线程持 Weak，世界释放后下一个循环自动退出。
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
            let coord = {
                let mut queue = world.work.lock().unwrap_or_else(|e| e.into_inner());
                loop {
                    if let Some(coord) = queue.queue.pop_front() {
                        queue.inflight.insert(coord);
                        break coord;
                    }
                    queue = world
                        .work_cond
                        .wait(queue)
                        .unwrap_or_else(|e| e.into_inner());
                }
            };
            let built = world.build_chunk_frame(coord);
            {
                let mut queue = world.work.lock().unwrap_or_else(|e| e.into_inner());
                queue.inflight.remove(&coord);
            }
            if let Some((coord, payload)) = built {
                world
                    .ready
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push((coord, payload));
            }
        }
    }

    /// 后台生成单个区块并编码为 779 帧；若玩家已走远则跳过。
    fn build_chunk_frame(&self, coord: (i32, i32)) -> Option<((i32, i32), Vec<u8>)> {
        let center = self.center();
        if !Self::surrounding(center.0, center.1, self.view_radius).contains(&coord) {
            return None;
        }
        if self.sent_chunks().contains(&coord) {
            return None;
        }
        self.chunk(coord.0, coord.1).ok()?;
        let guard = self.chunks.lock().unwrap_or_else(|e| e.into_inner());
        let chunk = guard.get(&coord)?;
        Some((coord, chunk.level_chunk_with_light_payload()))
    }

    pub fn registry(&self) -> &'static Registry {
        self.registry
    }

    pub fn view_radius(&self) -> i32 {
        self.view_radius
    }

    pub fn center(&self) -> (i32, i32) {
        *self.center.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn sent_chunks(&self) -> HashSet<(i32, i32)> {
        self.sent
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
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

    /// 读取或惰性生成指定区块（经 `CoreSdk::generate_chunk`，即当前默认/插件区块引擎）。
    pub fn chunk(&self, cx: i32, cz: i32) -> Result<(), String> {
        {
            let guard = self.chunks.lock().unwrap_or_else(|e| e.into_inner());
            if guard.contains_key(&(cx, cz)) {
                return Ok(());
            }
        }
        let nbt = self.core.generate_chunk(cx, cz)?;
        let data = ChunkData::from_nbt(&nbt, self.registry)?;
        let mut guard = self.chunks.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .entry((cx, cz))
            .or_insert(data);
        Ok(())
    }

    /// 将尚未发送且未排队的区块交给后台工作线程生成。
    fn enqueue(&self, coords: &[(i32, i32)]) {
        let mut queue = self.work.lock().unwrap_or_else(|e| e.into_inner());
        for &coord in coords {
            if !queue.queue.contains(&coord) && !queue.inflight.contains(&coord) {
                queue.queue.push_back(coord);
            }
        }
        self.work_cond.notify_all();
    }

    pub fn get_block(&self, x: i32, y: i32, z: i32) -> Option<u32> {
        let cx = x.div_euclid(16);
        let cz = z.div_euclid(16);
        self.chunk(cx, cz).ok()?;
        let guard = self.chunks.lock().unwrap_or_else(|e| e.into_inner());
        guard.get(&(cx, cz))?.block(x.rem_euclid(16), y, z.rem_euclid(16))
    }

    /// 修改方块并返回修改前的值。
    pub fn set_block(&self, x: i32, y: i32, z: i32, state_id: u32) -> Option<u32> {
        let cx = x.div_euclid(16);
        let cz = z.div_euclid(16);
        self.chunk(cx, cz).ok()?;
        let mut guard = self.chunks.lock().unwrap_or_else(|e| e.into_inner());
        let chunk = guard.get_mut(&(cx, cz))?;
        let lx = x.rem_euclid(16);
        let lz = z.rem_euclid(16);
        let prev = chunk.block(lx, y, lz)?;
        if chunk.set_block(lx, y, lz, state_id) {
            Some(prev)
        } else {
            None
        }
    }

    pub fn spawn_y(&self, x: i32, z: i32) -> i32 {
        let mut surface = MIN_Y + 1;
        for y in (MIN_Y..MIN_Y + 384).rev() {
            if self
                .get_block(x, y, z)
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
    fn cached_chunk_frames(&self, coords: &[(i32, i32)]) -> (ReplyFrames, Vec<(i32, i32)>) {
        let mut frames = ReplyFrames::new();
        let mut loaded = Vec::new();
        let guard = self.chunks.lock().unwrap_or_else(|e| e.into_inner());
        for &coord in coords {
            if let Some(chunk) = guard.get(&coord) {
                frames.push((
                    PACKET_LEVEL_CHUNK_WITH_LIGHT,
                    chunk.level_chunk_with_light_payload(),
                ));
                loaded.push(coord);
            }
        }
        (frames, loaded)
    }

    /// 生成进入 Play 的初始世界帧（视距、出生区块、出生点、背包、游戏模式）。
    ///
    /// 仅同步生成出生区块以保证入服延迟；视距内其余区块交由后台线程渐进下发。
    pub fn spawn_frames(&self) -> ReplyFrames {
        let mut frames = ReplyFrames::new();
        frames.push((
            PACKET_SET_CHUNK_CACHE_RADIUS,
            set_chunk_cache_radius_payload(self.view_radius),
        ));
        frames.push((
            PACKET_SET_CHUNK_CACHE_CENTER,
            set_chunk_cache_center_payload(0, 0),
        ));

        self.chunk(0, 0).expect("generate spawn chunk");
        let (chunk_frames, loaded) = self.cached_chunk_frames(&[(0, 0)]);
        frames.push((PACKET_CHUNK_BATCH_START, chunk_batch_start_payload()));
        frames.extend(chunk_frames);
        frames.push((
            PACKET_CHUNK_BATCH_FINISHED,
            chunk_batch_finished_payload(loaded.len() as i32),
        ));
        {
            let mut sent = self.sent.lock().unwrap_or_else(|e| e.into_inner());
            sent.clear();
            sent.extend(loaded);
        }
        *self.center.lock().unwrap_or_else(|e| e.into_inner()) = (0, 0);

        let pending: Vec<(i32, i32)> = Self::surrounding(0, 0, self.view_radius)
            .into_iter()
            .filter(|c| *c != (0, 0))
            .collect();
        self.enqueue(&pending);

        let spawn_x = 8;
        let spawn_z = 8;
        let spawn_y = self.spawn_y(spawn_x, spawn_z);
        frames.push((
            PACKET_PLAYER_POSITION,
            player_position_payload(spawn_x as f64 + 0.5, spawn_y as f64, spawn_z as f64 + 0.5, 0.0, 0.0),
        ));
        frames.push((
            PACKET_SET_DEFAULT_SPAWN_POSITION,
            set_default_spawn_position_payload(spawn_x, spawn_y, spawn_z),
        ));
        frames.push((PACKET_PLAYER_ABILITIES, player_abilities_payload()));
        frames.push((PACKET_SET_HEALTH, set_health_payload()));
        // 26.4.1 官方 ClientboundGameEventPacket.Type.LEVEL_CHUNKS_LOAD_START = 13，参数 0.0F。
        // 客户端 ClientPacketListener.handleGameEvent 收到它才会调用
        // LevelLoadTracker.loadingPacketsReceived()，从 WaitingForServer 转入
        // WaitingForPlayerChunk，否则永远停在「加载地形中」直到 30s 超时断开。
        frames.push((PACKET_GAME_EVENT, game_event_payload(13, 0.0)));
        frames.push((
            PACKET_CONTAINER_SET_CONTENT,
            container_set_content_payload(&self.inventory),
        ));
        frames.push((PACKET_SET_HELD_SLOT, set_held_slot_payload(0)));
        frames
    }

    /// 取出后台已生成的区块并批量下发；过滤玩家已离开视距的区块。
    pub fn poll_ready(&self) -> ReplyFrames {
        let center = self.center();
        let target: HashSet<(i32, i32)> =
            Self::surrounding(center.0, center.1, self.view_radius)
                .into_iter()
                .collect();
        let mut ready = self.ready.lock().unwrap_or_else(|e| e.into_inner());
        if ready.is_empty() {
            return Vec::new();
        }
        let mut chunk_frames = ReplyFrames::new();
        {
            let mut sent = self.sent.lock().unwrap_or_else(|e| e.into_inner());
            for (coord, payload) in ready.drain(..) {
                if target.contains(&coord) && sent.insert(coord) {
                    chunk_frames.push((PACKET_LEVEL_CHUNK_WITH_LIGHT, payload));
                }
            }
        }
        drop(ready);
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
    /// 其余新区块交给后台线程异步生成。
    pub fn update_center(&self, cx: i32, cz: i32) -> ReplyFrames {
        let mut center = self.center.lock().unwrap_or_else(|e| e.into_inner());
        if *center == (cx, cz) {
            return Vec::new();
        }
        let target_vec = Self::surrounding(cx, cz, self.view_radius);
        let target_set: HashSet<(i32, i32)> = target_vec.iter().copied().collect();
        let mut sent = self.sent.lock().unwrap_or_else(|e| e.into_inner());
        let mut unload: Vec<(i32, i32)> = sent.difference(&target_set).copied().collect();
        // 先卸载离新中心最远的区块。
        unload.sort_by_key(|&(x, z)| std::cmp::Reverse((x - cx).abs().max((z - cz).abs())));

        let mut out = ReplyFrames::new();
        for (x, z) in unload {
            out.push((PACKET_FORGET_LEVEL_CHUNK, forget_level_chunk_payload(x, z)));
            sent.remove(&(x, z));
            let mut chunks = self.chunks.lock().unwrap_or_else(|e| e.into_inner());
            if chunks.get(&(x, z)).is_some_and(|data| !data.dirty) {
                chunks.remove(&(x, z));
            }
        }

        // 防止玩家改动区块无限增长：超限时淘汰离当前中心最远的脏区块。
        {
            let mut chunks = self.chunks.lock().unwrap_or_else(|e| e.into_inner());
            if chunks.len() > MAX_DIRTY_CHUNKS {
                let mut keys: Vec<(i32, i32)> = chunks.keys().copied().collect();
                keys.sort_by_key(|&(x, z)| std::cmp::Reverse((x - cx).abs().max((z - cz).abs())));
                for key in keys.into_iter().take(chunks.len() - MAX_DIRTY_CHUNKS) {
                    if !sent.contains(&key) {
                        chunks.remove(&key);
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
            .filter(|coord| !sent.contains(coord))
            .collect();
        let (chunk_frames, loaded) = self.cached_chunk_frames(&load);
        if !chunk_frames.is_empty() {
            out.push((PACKET_CHUNK_BATCH_START, chunk_batch_start_payload()));
            out.extend(chunk_frames);
            out.push((
                PACKET_CHUNK_BATCH_FINISHED,
                chunk_batch_finished_payload(loaded.len() as i32),
            ));
            sent.extend(loaded);
        }
        *center = (cx, cz);
        drop(sent);
        drop(center);

        let still_needed: Vec<(i32, i32)> = load
            .into_iter()
            .filter(|coord| !self.sent_chunks().contains(coord))
            .collect();
        self.enqueue(&still_needed);
        out
    }

    /// 处理 779 入站帧；返回需要立即发出的 779 权威出站帧。
    pub fn handle_inbound(&self, frame: &BytesMut) -> ReplyFrames {
        let Some((id, payload)) = split_inbound(frame) else {
            return Vec::new();
        };
        match id {
            SERVERBOUND_MOVE_PLAYER_POS | SERVERBOUND_MOVE_PLAYER_POS_ROT => {
                self.handle_move_player(payload)
            }
            SERVERBOUND_PLAYER_ACTION => self.handle_player_action(payload),
            SERVERBOUND_USE_ITEM_ON => self.handle_use_item_on(payload),
            _ => Vec::new(),
        }
    }

    /// `ServerboundMovePlayerPacket$Pos` / `$PosRot`：3×f64 BE 坐标 + (2×f32 + flags)。
    fn handle_move_player(&self, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(x) = read_f64_be(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(_y) = read_f64_be(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(z) = read_f64_be(payload, &mut idx) else {
            return Vec::new();
        };
        if !x.is_finite() || !z.is_finite() {
            return Vec::new();
        }
        let cx = match i32::try_from((x.floor() as i64).div_euclid(16)) {
            Ok(v) => v,
            Err(_) => return Vec::new(),
        };
        let cz = match i32::try_from((z.floor() as i64).div_euclid(16)) {
            Ok(v) => v,
            Err(_) => return Vec::new(),
        };
        self.update_center(cx, cz)
    }

    /// `ServerboundPlayerActionPacket`：
    /// `action:VarInt + pos:i64 + direction:u8 + sequence:VarInt`。
    fn handle_player_action(&self, payload: &[u8]) -> ReplyFrames {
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
        let (x, y, z) = crate::codec::unpack_block_pos(packed);
        let mut out = Vec::new();
        // 0 = START_DESTROY_BLOCK，2 = ABORT_DESTROY_BLOCK，3 = STOP_DESTROY_BLOCK。
        if action == 0 || action == 3 {
            if let Some(prev) = self.get_block(x, y, z) {
                if prev != AIR_STATE_ID as u32
                    && self.set_block(x, y, z, AIR_STATE_ID as u32).is_some()
                {
                    out.push((PACKET_BLOCK_UPDATE, block_update_payload((x, y, z), 0)));
                }
            }
        }
        if matches!(action, 0 | 2 | 3) {
            out.push((PACKET_BLOCK_CHANGED_ACK, block_changed_ack_payload(sequence)));
        }
        out
    }

    /// `ServerboundUseItemOnPacket`：
    /// `hand:VarInt + BlockHitResult(pos:i64, direction:u8, 3×f32, 2×bool) + sequence:VarInt`。
    fn handle_use_item_on(&self, payload: &[u8]) -> ReplyFrames {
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
        // 3 个 f32 命中相对坐标 + 2 个 bool
        if read_f32_skip(payload, &mut idx, 3).is_none() {
            return Vec::new();
        }
        if read_u8(payload, &mut idx).is_none() || read_u8(payload, &mut idx).is_none() {
            return Vec::new();
        }
        let Some(sequence) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        let (x, y, z) = crate::codec::unpack_block_pos(packed);
        let Some((dx, dy, dz)) = direction_offset(direction) else {
            return Vec::new();
        };
        let (tx, ty, tz) = (x + dx, y + dy, z + dz);
        let item_id = self.inventory.first().map(|(id, _)| *id).unwrap_or(1);
        let state_id = self
            .registry
            .item(item_id)
            .and_then(|info| {
                if info.block_state_id >= 0 {
                    Some(info.block_state_id as u32)
                } else {
                    None
                }
            })
            .unwrap_or_else(|| self.registry.block_state_id("minecraft:stone").unwrap_or(1));

        let mut out = Vec::new();
        if let Some(prev) = self.get_block(tx, ty, tz) {
            if prev == AIR_STATE_ID as u32 && self.set_block(tx, ty, tz, state_id).is_some() {
                out.push((PACKET_BLOCK_UPDATE, block_update_payload((tx, ty, tz), state_id)));
            }
        }
        out.push((PACKET_BLOCK_CHANGED_ACK, block_changed_ack_payload(sequence)));
        out
    }
}

fn read_f32_skip(bytes: &[u8], pos: &mut usize, count: usize) -> Option<()> {
    for _ in 0..count {
        let end = pos.checked_add(4)?;
        bytes.get(*pos..end)?;
        *pos = end;
    }
    Some(())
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
