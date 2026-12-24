//! Play 世界状态：区块缓存、出生点与方块放置/破坏状态机。

use std::collections::HashMap;
use std::sync::Mutex;

use bytes::BytesMut;
use qexed_sdk_core::CoreSdk;

use crate::codec::{
    MIN_Y, PACKET_BLOCK_CHANGED_ACK, PACKET_BLOCK_UPDATE, PACKET_CHUNK_BATCH_FINISHED,
    PACKET_CHUNK_BATCH_START, PACKET_CONTAINER_SET_CONTENT, PACKET_GAME_EVENT,
    PACKET_LEVEL_CHUNK_WITH_LIGHT, PACKET_PLAYER_ABILITIES, PACKET_PLAYER_POSITION,
    PACKET_SET_DEFAULT_SPAWN_POSITION, PACKET_SET_HEALTH, PACKET_SET_HELD_SLOT,
    SERVERBOUND_PLAYER_ACTION, SERVERBOUND_USE_ITEM_ON, block_changed_ack_payload,
    block_update_payload, chunk_batch_finished_payload, chunk_batch_start_payload,
    container_set_content_payload, default_inventory, game_event_payload,
    player_abilities_payload, player_position_payload, read_i64_be, read_u8, read_varint,
    set_default_spawn_position_payload, set_health_payload, set_held_slot_payload, split_inbound,
};
use crate::nbt_chunk::ChunkData;
use crate::registry::{AIR_STATE_ID, Registry};

pub type ReplyFrames = Vec<(&'static str, Vec<u8>)>;

/// 由 `CoreSdk` 当前区块引擎驱动的轻量 Play 世界。
pub struct PlayWorld {
    core: CoreSdk,
    registry: &'static Registry,
    spawn_radius: i32,
    chunks: Mutex<HashMap<(i32, i32), ChunkData>>,
    inventory: Vec<(u32, i32)>,
}

impl PlayWorld {
    pub fn new(core: CoreSdk) -> Self {
        let spawn_radius = std::env::var("QEXED_PLAY_SPAWN_RADIUS")
            .ok()
            .and_then(|raw| raw.trim().parse::<i32>().ok())
            .unwrap_or(0)
            .clamp(0, 2);
        Self::with_spawn_radius(core, spawn_radius)
    }

    pub fn with_spawn_radius(core: CoreSdk, spawn_radius: i32) -> Self {
        let registry = Registry::get();
        let inventory = default_inventory(registry);
        Self {
            core,
            registry,
            spawn_radius: spawn_radius.clamp(0, 2),
            chunks: Mutex::new(HashMap::new()),
            inventory,
        }
    }

    pub fn registry(&self) -> &'static Registry {
        self.registry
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
        guard.entry((cx, cz)).or_insert(data);
        Ok(())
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

    /// 生成进入 Play 的初始世界帧（出生点、区块、背包、游戏模式）。
    pub fn spawn_frames(&self) -> ReplyFrames {
        let mut frames = ReplyFrames::new();
        let radius = self.spawn_radius;
        let mut coords = Vec::new();
        // 先加载出生区块 (0,0)，再按曼哈顿距离由近及远扩展。
        for r in 0..=radius {
            for dz in -r..=r {
                for dx in -r..=r {
                    if dx.abs().max(dz.abs()) == r {
                        coords.push((dx, dz));
                    }
                }
            }
        }
        let mut loaded = 0usize;
        frames.push((
            PACKET_CHUNK_BATCH_START,
            chunk_batch_start_payload(),
        ));
        for (cx, cz) in coords {
            if self.chunk(cx, cz).is_err() {
                continue;
            }
            let guard = self.chunks.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(chunk) = guard.get(&(cx, cz)) {
                frames.push((
                    PACKET_LEVEL_CHUNK_WITH_LIGHT,
                    chunk.level_chunk_with_light_payload(),
                ));
                loaded += 1;
            }
        }
        frames.push((
            PACKET_CHUNK_BATCH_FINISHED,
            chunk_batch_finished_payload(loaded as i32),
        ));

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
        frames.push((PACKET_GAME_EVENT, game_event_payload(3, 1.0)));
        frames.push((
            PACKET_CONTAINER_SET_CONTENT,
            container_set_content_payload(&self.inventory),
        ));
        frames.push((PACKET_SET_HELD_SLOT, set_held_slot_payload(0)));
        frames
    }

    /// 处理 779 入站帧；返回需要立即发出的 779 权威出站帧。
    pub fn handle_inbound(&self, frame: &BytesMut) -> ReplyFrames {
        let Some((id, payload)) = split_inbound(frame) else {
            return Vec::new();
        };
        match id {
            SERVERBOUND_PLAYER_ACTION => self.handle_player_action(payload),
            SERVERBOUND_USE_ITEM_ON => self.handle_use_item_on(payload),
            _ => Vec::new(),
        }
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
