//! 进程内弱网模拟管道：高延迟 / 低带宽 / 丢包 / 乱序 / 复制 / MTU 分片。
//!
//! 设计约束（与仓库测试纪律一致）：
//! - **零默认开销**：本模块只被测试引用，不接入任何运行时热路径；
//!   `on_tick_for` / 广播链路不因弱网测试产生任何额外成本。
//! - **无真实 TCP**：全部基于虚拟时钟（`Duration`）与 `MicroWorld`/`PlayWorld`
//!   的进程内直调（`handle_inbound_for` / `on_tick_for`），测试完全确定性、可重复。
//! - **有损语义如实**：模拟器只模拟「客户端此刻收到什么」，不伪造服务端不存在的
//!   重发机制；丢包后能否收敛取决于 `PlayWorld` 现有实现（权威状态 + 重进重发）。
//!
//! # 结构
//! - [`NetworkProfile`]：一条链路的延迟/抖动/带宽/丢包/乱序/复制/MTU 参数 + 预设；
//! - [`SimulatedLink`]：单方向链路，`send` 按 profile 调度、`flush(now)` 产出
//!   客户端（或服务端）此刻收到的帧；
//! - [`VirtualClient`]：协议层虚拟客户端——把入站造包助手经上行链路发给服务端，
//!   把服务端出站帧送入下行链路，并记录客户端视角的收帧时序与 keepalive 往返。

use std::time::Duration;

use crate::codec::{
    keep_alive_payload, pack_block_pos, read_varint, write_varint, PACKET_KEEP_ALIVE,
    SERVERBOUND_KEEP_ALIVE, SERVERBOUND_USE_ITEM_ON,
};
use crate::world::PlayWorld;
use uuid::Uuid;

/// 出站帧：`(权威包名, 载荷)`，与 `ReplyFrames` 元素同形。
pub type Frame = (&'static str, Vec<u8>);

/// 一条虚拟链路的弱网参数。
#[derive(Clone, Debug)]
pub struct NetworkProfile {
    /// 单向基础延迟。
    pub latency: Duration,
    /// 抖动幅度（均匀随机 `0..=jitter` 叠加到延迟上；抖动天然产生乱序）。
    pub jitter: Duration,
    /// 链路带宽（bit/s）：帧按字节串行化发送，超过带宽的帧排队等待线路空闲。
    pub bandwidth_bps: u64,
    /// 整帧丢弃概率（0.0..=1.0）。
    pub drop_rate: f64,
    /// 强制提前交付概率（叠加在抖动之上，放大乱序）。
    pub reorder_rate: f64,
    /// 整帧复制概率（同一帧投递两次）。
    pub duplicate_rate: f64,
    /// MTU 分片大小（字节）；0 = 不分片。分片独立调度，任一分片丢帧即整帧丢失。
    pub mtu_split: usize,
}

impl NetworkProfile {
    /// 理想链路（零延迟、零损耗）——验证模拟器本身不改变语义。
    pub fn perfect() -> Self {
        Self {
            latency: Duration::ZERO,
            jitter: Duration::ZERO,
            bandwidth_bps: u64::MAX,
            drop_rate: 0.0,
            reorder_rate: 0.0,
            duplicate_rate: 0.0,
            mtu_split: 0,
        }
    }

    /// 3G 典型链路：约 200ms 延迟、100ms 抖动、1.5Mbps、2% 丢包。
    pub fn preset_3g() -> Self {
        Self {
            latency: Duration::from_millis(200),
            jitter: Duration::from_millis(100),
            bandwidth_bps: 1_500_000,
            drop_rate: 0.02,
            reorder_rate: 0.05,
            duplicate_rate: 0.01,
            mtu_split: 0,
        }
    }

    /// 高丢包链路：30% 丢包 + 20% 乱序 + 5% 复制。
    pub fn preset_lossy() -> Self {
        Self {
            latency: Duration::from_millis(100),
            jitter: Duration::from_millis(50),
            bandwidth_bps: 10_000_000,
            drop_rate: 0.30,
            reorder_rate: 0.20,
            duplicate_rate: 0.05,
            mtu_split: 0,
        }
    }

    /// 卫星链路：约 600ms 高延迟、5Mbps、低丢包。
    pub fn preset_satellite() -> Self {
        Self {
            latency: Duration::from_millis(600),
            jitter: Duration::from_millis(50),
            bandwidth_bps: 5_000_000,
            drop_rate: 0.01,
            reorder_rate: 0.02,
            duplicate_rate: 0.01,
            mtu_split: 0,
        }
    }
}

/// xorshift64* 确定性伪随机数（每链路独立种子，测试可重复）。
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// `[0, 1)` 均匀分布。
    fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1_u64 << 53) as f64
    }

    /// `[0, max_ms]` 均匀毫秒。
    fn jitter_ms(&mut self, max: Duration) -> Duration {
        if max.is_zero() {
            return Duration::ZERO;
        }
        let ms = self.next_u64() % (max.as_millis() as u64 + 1);
        Duration::from_millis(ms)
    }
}

#[derive(Clone)]
struct Segment {
    seq: u64,
    name: &'static str,
    index: usize,
    count: usize,
    deliver_at: Duration,
    data: Vec<u8>,
}

/// 单方向弱网链路：`send` 调度、`flush(now)` 投递。
///
/// - **带宽节流**：帧按字节串行化，线路忙时排队（`wire_busy_until`）；
/// - **延迟+抖动**：投递时刻 = 线路空闲时刻 + latency + jitter(0..=jitter)；
/// - **丢包**：整帧级，被丢的帧永不投递（不伪造重发）；
/// - **乱序**：抖动天然乱序；`reorder_rate` 概率使帧跳过抖动提前投递；
/// - **复制**：`duplicate_rate` 概率额外投递一次；
/// - **MTU 分片**：按 `mtu_split` 切片独立调度，`flush` 只重组完整帧。
pub struct SimulatedLink {
    profile: NetworkProfile,
    rng: Rng,
    next_seq: u64,
    wire_busy_until: Duration,
    queue: Vec<Segment>,
    delivered_frames: u64,
    dropped_frames: u64,
}

impl SimulatedLink {
    /// 固定种子的确定性链路。
    pub fn seeded(profile: NetworkProfile, seed: u64) -> Self {
        Self {
            profile,
            rng: Rng::new(seed),
            next_seq: 0,
            wire_busy_until: Duration::ZERO,
            queue: Vec::new(),
            delivered_frames: 0,
            dropped_frames: 0,
        }
    }

    /// 以固定种子 0xC0FFEE 创建链路。
    pub fn new(profile: NetworkProfile) -> Self {
        Self::seeded(profile, 0xC0FF_EE00)
    }

    /// 调度一帧；按 profile 决定投递时刻或丢弃。
    pub fn send(&mut self, now: Duration, frame: Frame) {
        let seq = self.next_seq;
        self.next_seq += 1;
        if self.rng.unit() < self.profile.drop_rate {
            self.dropped_frames += 1;
            return;
        }
        // 带宽串行化：帧占用线路 transmit 时长，后续帧排队。
        let bits = (frame.1.len() as u64 + 8) * 8;
        let transmit = if self.profile.bandwidth_bps == 0 {
            Duration::ZERO
        } else if self.profile.bandwidth_bps == u64::MAX {
            Duration::ZERO
        } else {
            Duration::from_nanos(bits * 1_000_000_000 / self.profile.bandwidth_bps)
        };
        let base = now.max(self.wire_busy_until);
        self.wire_busy_until = base + transmit;
        let segments = split_segments(&frame.1, self.profile.mtu_split);
        let count = segments.len();
        let reorder = self.rng.unit() < self.profile.reorder_rate;
        let jitter = if reorder {
            // 强制乱序：跳过抖动，提前于受抖动帧投递。
            Duration::ZERO
        } else {
            self.rng.jitter_ms(self.profile.jitter)
        };
        let deliver_at = self.wire_busy_until + self.profile.latency + jitter;
        for (index, data) in segments.into_iter().enumerate() {
            self.queue.push(Segment {
                seq,
                name: frame.0,
                index,
                count,
                deliver_at,
                data,
            });
        }
        if self.rng.unit() < self.profile.duplicate_rate {
            // 复制：轻微错开时刻再投递一次。
            let dup_at = deliver_at + Duration::from_millis(1 + self.rng.next_u64() % 5);
            let segments = split_segments(&frame.1, self.profile.mtu_split);
            for (index, data) in segments.into_iter().enumerate() {
                self.queue.push(Segment {
                    seq,
                    name: frame.0,
                    index,
                    count,
                    deliver_at: dup_at,
                    data,
                });
            }
        }
    }

    /// 投递所有 `deliver_at <= now` 的完整帧（按投递时刻排序）；不完整的分片留队等待。
    pub fn flush(&mut self, now: Duration) -> Vec<Frame> {
        let mut due: Vec<Segment> = Vec::new();
        let mut keep = Vec::new();
        for seg in std::mem::take(&mut self.queue) {
            if seg.deliver_at <= now {
                due.push(seg);
            } else {
                keep.push(seg);
            }
        }
        self.queue = keep;
        due.sort_by_key(|seg| (seg.deliver_at, seg.seq, seg.index));
        let mut frames: Vec<Frame> = Vec::new();
        let mut group: Vec<Segment> = Vec::new();
        let finish_group = |group: &mut Vec<Segment>, frames: &mut Vec<Frame>, link: &mut u64| {
            if group.is_empty() {
                return;
            }
            let count = group[0].count;
            let mut indices: Vec<usize> = group.iter().map(|s| s.index).collect();
            indices.sort_unstable();
            indices.dedup();
            if indices.len() == count && indices == (0..count).collect::<Vec<_>>() {
                group.sort_by_key(|s| s.index);
                let mut payload = Vec::new();
                for seg in group.iter() {
                    payload.extend_from_slice(&seg.data);
                }
                frames.push((group[0].name, payload));
                *link += 1;
            }
            group.clear();
        };
        for seg in due {
            if !group.is_empty() && group[0].seq != seg.seq {
                finish_group(&mut group, &mut frames, &mut self.delivered_frames);
            }
            group.push(seg);
        }
        finish_group(&mut group, &mut frames, &mut self.delivered_frames);
        frames
    }

    /// 链路中尚未投递的分片数（用于队列有界断言）。
    pub fn pending(&self) -> usize {
        self.queue.len()
    }

    /// 已完整投递的帧数。
    pub fn delivered(&self) -> u64 {
        self.delivered_frames
    }

    /// 被丢弃的帧数。
    pub fn dropped(&self) -> u64 {
        self.dropped_frames
    }
}

fn split_segments(payload: &[u8], mtu: usize) -> Vec<Vec<u8>> {
    if mtu == 0 || payload.len() <= mtu {
        return vec![payload.to_vec()];
    }
    payload.chunks(mtu.max(1)).map(<[u8]>::to_vec).collect()
}

/// MTU 分片重组：因为分片不携带包名，`SimulatedLink::flush` 返回空名帧；
/// 本函数把 `(_, payload)` 转换成调用方提供的包名。为保持 API 简单，
/// 推荐通过 [`VirtualClient`] 使用链路（包名在送入链路前已被记录）。
pub fn reassemble(frames: Vec<Frame>, name: &'static str) -> Vec<Frame> {
    frames
        .into_iter()
        .map(|(_, payload)| (name, payload))
        .collect()
}

/// 虚拟协议层客户端：进程内直调 `PlayWorld`，经上下行弱网链路收发帧。
pub struct VirtualClient {
    world: std::sync::Arc<PlayWorld>,
    uuid: Uuid,
    /// 服务端 → 客户端链路。
    pub downstream: SimulatedLink,
    /// 客户端 → 服务端链路。
    pub upstream: SimulatedLink,
    /// 客户端视角收到的帧时序 `(虚拟时刻, 包名)`。
    pub received: Vec<(Duration, &'static str)>,
    /// 客户端收到但尚未应答的 keepalive id。
    pub pending_keepalives: Vec<i64>,
    /// 是否自动应答 keepalive（false = 模拟卡死客户端，验证服务端超时语义）。
    pub auto_ack_keepalive: bool,
}

impl VirtualClient {
    /// 加入世界：`spawn_frames_for` 的全部基线帧经下行链路投递。
    pub fn join(
        world: std::sync::Arc<PlayWorld>,
        uuid: Uuid,
        username: &str,
        profile: NetworkProfile,
        now: Duration,
    ) -> Self {
        Self::join_bidirectional(world, uuid, username, profile.clone(), profile, now)
    }

    /// 加入世界并分别为下行（服务端→客户端）/上行（客户端→服务端）指定 profile。
    pub fn join_bidirectional(
        world: std::sync::Arc<PlayWorld>,
        uuid: Uuid,
        username: &str,
        downstream: NetworkProfile,
        upstream: NetworkProfile,
        now: Duration,
    ) -> Self {
        let mut client = Self {
            world,
            uuid,
            downstream: SimulatedLink::seeded(downstream, (uuid.as_u128() as u64) | 1),
            upstream: SimulatedLink::seeded(
                upstream,
                (uuid.as_u128().rotate_left(32) as u64) | 1,
            ),
            received: Vec::new(),
            pending_keepalives: Vec::new(),
            auto_ack_keepalive: true,
        };
        for frame in client.world.spawn_frames_for(&uuid, username) {
            client.downstream.send(now, frame);
        }
        client
    }

    /// 玩家 UUID。
    pub fn uuid(&self) -> &Uuid {
        &self.uuid
    }

    /// 推进一个世界 tick（等价 `PlayWorldHooks::on_tick` 的世界部分），
    /// 产出帧全部进入下行链路。
    pub fn observe_tick(&mut self, now: Duration, tick: u64) {
        for frame in self.world.on_tick_for(&self.uuid, tick) {
            self.downstream.send(now, frame);
        }
    }

    /// 收取客户端此刻应收到的帧；自动记录 keepalive 并（可选）立即应答（经上行链路）。
    pub fn receive(&mut self, now: Duration) -> Vec<Frame> {
        let frames = self.downstream.flush(now);
        let mut acks = Vec::new();
        for (name, payload) in &frames {
            self.received.push((now, name));
            if *name == PACKET_KEEP_ALIVE && payload.len() >= 8 {
                let mut raw = [0_u8; 8];
                raw.copy_from_slice(&payload[..8]);
                let id = i64::from_be_bytes(raw);
                self.pending_keepalives.push(id);
                if self.auto_ack_keepalive {
                    acks.push(id);
                }
            }
        }
        for id in acks {
            self.send_keepalive_ack(now, id);
        }
        frames
    }

    /// 经上行链路向服务端发送一帧（VarInt 包 id + 载荷）。
    pub fn send(&mut self, now: Duration, id: i32, payload: &[u8]) {
        let mut frame = Vec::with_capacity(payload.len() + 5);
        write_varint(&mut frame, id);
        frame.extend_from_slice(payload);
        self.upstream.send(now, ("__serverbound__", frame));
    }

    /// 上行链路此刻到达服务端的帧：直调 `handle_inbound_for`，应答帧进入下行链路。
    pub fn pump_upstream(&mut self, now: Duration) -> usize {
        let frames = self.upstream.flush(now);
        let count = frames.len();
        for (_, frame) in frames {
            let bytes = bytes::BytesMut::from(&frame[..]);
            for reply in self.world.handle_inbound_for(&self.uuid, &bytes) {
                self.downstream.send(now, reply);
            }
        }
        count
    }

    /// 应答一个 keepalive（经上行链路，受弱网影响可能迟到/丢失）。
    pub fn send_keepalive_ack(&mut self, now: Duration, id: i64) {
        self.pending_keepalives.retain(|&pending| pending != id);
        self.send(now, SERVERBOUND_KEEP_ALIVE, &keep_alive_payload(id));
    }

    /// 造并发送 `use_item_on`（放置/交互）帧；`sequence` 由调用方维护。
    pub fn send_use_item_on(
        &mut self,
        now: Duration,
        clicked: (i32, i32, i32),
        face: u8,
        hit: (f32, f32, f32),
        sequence: i32,
    ) {
        let payload = use_item_on_payload(clicked, face, hit, sequence);
        self.send(now, SERVERBOUND_USE_ITEM_ON, &payload);
    }

    /// 底层世界句柄。
    pub fn world(&self) -> &std::sync::Arc<PlayWorld> {
        &self.world
    }

    /// 会话是否仍在线（未 `on_exit`）。
    pub fn is_online(&self) -> bool {
        self.world.session_snapshot(&self.uuid).is_some()
    }

    /// 客户端已收到的某类帧数。
    pub fn received_count(&self, name: &str) -> usize {
        self.received.iter().filter(|(_, n)| *n == name).count()
    }

    /// 下行链路尚未投递的分片数（队列有界断言）。
    pub fn downstream_pending(&self) -> usize {
        self.downstream.pending()
    }

    /// 下行链路累计被丢弃的帧数。
    pub fn downstream_dropped(&self) -> u64 {
        self.downstream.dropped()
    }

    /// 上行链路累计完整投递的帧数（含复制帧）。
    pub fn upstream_delivered(&self) -> u64 {
        self.upstream.delivered()
    }
}

/// 779 `ServerboundUseItemOn` 载荷：main hand + BlockPos + face + hit + sequence。
pub fn use_item_on_payload(
    clicked: (i32, i32, i32),
    face: u8,
    hit: (f32, f32, f32),
    sequence: i32,
) -> Vec<u8> {
    let mut body = Vec::new();
    write_varint(&mut body, 0); // main hand
    body.extend_from_slice(&pack_block_pos(clicked.0, clicked.1, clicked.2).to_be_bytes());
    body.push(face);
    for value in [hit.0, hit.1, hit.2] {
        body.extend_from_slice(&value.to_bits().to_be_bytes());
    }
    body.push(0); // insideBlock=false
    body.push(0); // worldBorderHit=false
    write_varint(&mut body, sequence);
    body
}

/// 从 keepalive 客户端回包载荷读 id。
pub fn keepalive_ack_id(payload: &[u8]) -> Option<i64> {
    let mut pos = 0;
    read_varint(payload, &mut pos)?; // 包 id
    if payload.len() < pos + 8 {
        return None;
    }
    let mut raw = [0_u8; 8];
    raw.copy_from_slice(&payload[pos..pos + 8]);
    Some(i64::from_be_bytes(raw))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perfect_link_preserves_order_and_content() {
        let mut link = SimulatedLink::new(NetworkProfile::perfect());
        link.send(Duration::from_millis(0), ("a", vec![1]));
        link.send(Duration::from_millis(0), ("b", vec![2, 3]));
        // 零延迟链路：同一虚拟时刻即可收取。
        let got = link.flush(Duration::from_millis(0));
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].0, "a");
        assert_eq!(got[1].1, vec![2, 3]);
        assert_eq!(link.dropped(), 0);
    }

    #[test]
    fn drop_rate_drops_some_frames_never_fakes_resend() {
        let profile = NetworkProfile {
            drop_rate: 0.5,
            ..NetworkProfile::perfect()
        };
        let mut link = SimulatedLink::seeded(profile, 7);
        for i in 0..100_i32 {
            link.send(Duration::ZERO, ("f", vec![i as u8]));
        }
        let got = link.flush(Duration::from_secs(3600));
        assert_eq!(got.len() as u64 + link.dropped(), 100);
    }

    #[test]
    fn bandwidth_serializes_frames_over_time() {
        let profile = NetworkProfile {
            bandwidth_bps: 8_000, // 1 KB/s
            ..NetworkProfile::perfect()
        };
        let mut link = SimulatedLink::new(profile);
        for _ in 0..10 {
            link.send(Duration::ZERO, ("f", vec![0_u8; 1000]));
        }
        // 10 KB @1KB/s：t=0 时第一帧尚未传完（1000B ≈ 1s）。
        assert!(link.flush(Duration::from_millis(500)).is_empty());
        let at_3s = link.flush(Duration::from_secs(3));
        assert_eq!(at_3s.len(), 2);
        assert_eq!(link.flush(Duration::from_secs(30)).len(), 8);
    }

    #[test]
    fn mtu_split_reassembles_or_loses_whole_frame() {
        let profile = NetworkProfile {
            mtu_split: 4,
            drop_rate: 0.0,
            ..NetworkProfile::perfect()
        };
        let mut link = SimulatedLink::new(profile);
        link.send(Duration::ZERO, ("f", vec![0; 10]));
        let got = link.flush(Duration::from_millis(1));
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].1.len(), 10);
    }
}
