//! 真实 PlayWorld 基准的公共夹具：确定性 CoreSdk、后台地形排空、帧汇聚与统计。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use bytes::BytesMut;
use qexed_kernel::{EngineMode, PluginId};
use qexed_play_world::codec::{
    SERVERBOUND_ATTACK, SERVERBOUND_MOVE_PLAYER_POS_ROT, SERVERBOUND_PLAYER_ACTION,
    SERVERBOUND_USE_ITEM, SERVERBOUND_USE_ITEM_ON, pack_block_pos, write_varint,
};
use qexed_play_world::{PlayWorld, ReplyFrames};
use qexed_sdk_core::CoreSdk;
use uuid::Uuid;

use super::fast_chunk::{ChunkVariant, FastChunkSource};

pub const OVERWORLD: &str = "minecraft:overworld";
pub const STONE: &str = "minecraft:stone";
pub const AIR: &str = "minecraft:air";

pub fn fast_core(variant: ChunkVariant) -> (CoreSdk, Arc<FastChunkSource>) {
    let core = CoreSdk::new();
    let source = Arc::new(FastChunkSource::new(variant));
    core.install_chunk(
        &PluginId::new("bench.fast_chunks"),
        source.clone(),
        EngineMode::Compatibility,
    );
    (core, source)
}

pub fn block_state(name: &str) -> u32 {
    qexed_play_world::Registry::get()
        .block_state_id(name)
        .unwrap_or_else(|| panic!("missing 26.4.1 block state `{name}`"))
}

pub fn player_uuid(index: usize) -> Uuid {
    Uuid::from_u128(index as u128 + 1)
}

pub fn player_name(index: usize) -> String {
    format!("bench_{index}")
}

/// 构造 779 `SERVERBOUND_MOVE_PLAYER_POS(_ROT)` 权威入站帧。
pub fn move_pos_frame(id: i32, x: f64, y: f64, z: f64) -> BytesMut {
    let mut body = Vec::new();
    for value in [x, y, z] {
        body.extend_from_slice(&value.to_bits().to_be_bytes());
    }
    if id == SERVERBOUND_MOVE_PLAYER_POS_ROT {
        body.extend_from_slice(&0.0_f32.to_bits().to_be_bytes());
        body.extend_from_slice(&0.0_f32.to_bits().to_be_bytes());
    }
    body.push(0x01); // onGround = true
    let mut full = Vec::new();
    write_varint(&mut full, id);
    full.extend_from_slice(&body);
    BytesMut::from(&full[..])
}

pub fn move_step_frame(x: f64, y: f64, z: f64) -> BytesMut {
    move_pos_frame(SERVERBOUND_MOVE_PLAYER_POS_ROT, x, y, z)
}

/// 构造任意 779 入站帧（VarInt 包 ID + body）。
pub fn inbound_frame(id: i32, body: &[u8]) -> BytesMut {
    let mut full = Vec::with_capacity(8 + body.len());
    write_varint(&mut full, id);
    full.extend_from_slice(body);
    BytesMut::from(&full[..])
}

/// `SERVERBOUND_ATTACK`：VarInt entityId。
pub fn attack_frame(entity_id: i32) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, entity_id);
    inbound_frame(SERVERBOUND_ATTACK, &body)
}

/// `SERVERBOUND_PLAYER_ACTION`：VarInt action + packed BlockPos + u8 face + VarInt sequence。
pub fn player_action_frame(action: i32, pos: (i32, i32, i32), sequence: i32) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, action);
    body.extend_from_slice(&pack_block_pos(pos.0, pos.1, pos.2).to_be_bytes());
    body.push(1);
    write_varint(&mut body, sequence);
    inbound_frame(SERVERBOUND_PLAYER_ACTION, &body)
}

/// `SERVERBOUND_USE_ITEM_ON`：VarInt hand + BlockHitResult + VarInt sequence。
pub fn use_item_on_frame(
    hand: i32,
    pos: (i32, i32, i32),
    direction: u8,
    sequence: i32,
) -> BytesMut {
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
    inbound_frame(SERVERBOUND_USE_ITEM_ON, &body)
}

/// `SERVERBOUND_USE_ITEM`：VarInt hand + VarInt sequence + 2×f32 yaw/pitch。
pub fn use_item_frame(hand: i32, sequence: i32) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, hand);
    write_varint(&mut body, sequence);
    body.extend_from_slice(&0.0_f32.to_bits().to_be_bytes());
    body.extend_from_slice(&0.0_f32.to_bits().to_be_bytes());
    inbound_frame(SERVERBOUND_USE_ITEM, &body)
}

pub fn surrounding(cx: i32, cz: i32, radius: i32) -> HashSet<(i32, i32)> {
    let mut out = HashSet::new();
    for dz in -radius..=radius {
        for dx in -radius..=radius {
            out.insert((cx + dx, cz + dz));
        }
    }
    out
}

/// 排空后台区块生成工作队列，模拟每 tick 的 `poll_ready_for` 调度。
pub struct DrainResult {
    pub frames: ReplyFrames,
    pub polls: usize,
    pub wait_ms: f64,
    pub timed_out: bool,
}

pub fn drain_background(world: &PlayWorld, uuids: &[Uuid]) -> DrainResult {
    let started = Instant::now();
    let deadline = started + Duration::from_secs(30);
    let mut frames = ReplyFrames::new();
    let mut polls = 0;
    loop {
        let mut round = ReplyFrames::new();
        for uuid in uuids {
            round.extend(world.poll_ready_for(uuid));
        }
        polls += 1;
        frames.extend(round);
        if world.pending_count() == 0 && world.ready_len() == 0 {
            return DrainResult {
                frames,
                polls,
                wait_ms: started.elapsed().as_secs_f64() * 1000.0,
                timed_out: false,
            };
        }
        if Instant::now() >= deadline {
            return DrainResult {
                frames,
                polls,
                wait_ms: started.elapsed().as_secs_f64() * 1000.0,
                timed_out: true,
            };
        }
        thread::sleep(Duration::from_millis(1));
    }
}

/// 只统计不写 socket 的帧汇聚器（模拟 `PacketSink`）。
#[derive(Default)]
pub struct MockPacketSink {
    pub frames: u64,
    pub bytes: u64,
    pub by_name: HashMap<&'static str, u64>,
}

impl MockPacketSink {
    pub fn record(&mut self, frames: &ReplyFrames) {
        for (name, payload) in frames {
            self.frames += 1;
            self.bytes += payload.len() as u64;
            *self.by_name.entry(name).or_default() += 1;
        }
    }

    /// 按数量降序返回前 N 个帧类型及其计数（性能热点诊断）。
    pub fn top_frames(&self, limit: usize) -> serde_json::Value {
        let mut entries: Vec<(&'static str, u64)> = self
            .by_name
            .iter()
            .map(|(name, count)| (*name, *count))
            .collect();
        entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        let map: serde_json::Map<String, serde_json::Value> = entries
            .into_iter()
            .take(limit)
            .map(|(name, count)| (name.to_string(), serde_json::json!(count)))
            .collect();
        serde_json::Value::Object(map)
    }

    pub fn count(&self, name: &'static str) -> u64 {
        self.by_name.get(name).copied().unwrap_or(0)
    }
}

#[derive(Debug, Clone, Default)]
pub struct StatsSummary {
    pub count: usize,
    pub avg_ms: f64,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub p999_ms: f64,
    pub max_ms: f64,
    pub total_ms: f64,
}

#[derive(Default)]
pub struct Samples {
    values: Vec<f64>,
}

impl Samples {
    pub fn record(&mut self, elapsed: Duration) {
        self.values.push(elapsed.as_secs_f64() * 1000.0);
    }

    pub fn push_ms(&mut self, ms: f64) {
        self.values.push(ms);
    }

    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    pub fn summary(&self) -> StatsSummary {
        let mut sorted = self.values.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let total_ms = sorted.iter().sum();
        let count = sorted.len();
        let percentile = |q: f64| -> f64 {
            if count == 0 {
                return 0.0;
            }
            let idx = ((count - 1) as f64 * q).ceil() as usize;
            sorted.get(idx.min(count - 1)).copied().unwrap_or(0.0)
        };
        StatsSummary {
            count,
            avg_ms: if count == 0 { 0.0 } else { total_ms / count as f64 },
            p50_ms: percentile(0.50),
            p95_ms: percentile(0.95),
            p99_ms: percentile(0.99),
            p999_ms: percentile(0.999),
            max_ms: sorted.last().copied().unwrap_or(0.0),
            total_ms,
        }
    }
}
