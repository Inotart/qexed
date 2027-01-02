//! 协议层 fuzz harness 共享库。
//!
//! 所有 fuzz 逻辑以纯函数形式放在这里（输入 `&[u8]`，无 panic 期望），供两类驱动复用：
//! 1. libFuzzer 目标（`fuzz_targets/*.rs`，feature = "libfuzzer"，nightly）；
//! 2. 纯 Rust 确定性长跑驱动（`src/bin/driver.rs` + `#[test]`，stable，Windows 可用）。
//!
//! 覆盖两类输入策略：纯字节流 mutation（截断/超长/VarInt 边界）与结构化生成
//! （随机包 ID + schema 字段生成 + 随机破坏），后者针对"差一个字段"类布局 bug。

use std::sync::OnceLock;

use bytes::BytesMut;
use qexed_packet::net_types::{VarInt, VarLong};
use qexed_packet::{PacketCodec as _, PacketReader, PacketWriter};
use qexed_play_world::world::{PlayWorld, ReplyFrames};
use qexed_sdk_core::CoreSdk;
use uuid::Uuid;

use qexed_play_world::codec::{
    add_entity_payload, bungeecord_connect_payload, block_changed_ack_payload,
    block_update_payload, game_event_payload, keep_alive_payload, level_event_payload,
    pack_block_pos, pack_chunk_pos, player_position_payload, read_f32_be, read_i64_be,
    read_string, read_varint, remove_entities_payload, set_chunk_cache_center_payload,
    set_experience_payload, set_health_payload_values, set_time_payload, split_inbound,
    teleport_entity_payload, unpack_block_pos, unpack_chunk_pos, write_string, write_varint,
};

/// 单帧处理上限：防 OOM/无限区块生成的硬预算（libFuzzer 侧另有 -rss_limit_mb）。
pub const MAX_INPUT_LEN: usize = 8 * 1024;
const MAX_FRAMES_PER_INPUT: usize = 4;

// ─────────────────────────────────────────────────────────────────────────────
// 确定性随机源（xorshift64*）：libFuzzer 无需它，纯 Rust 回退驱动依赖它。
// ─────────────────────────────────────────────────────────────────────────────

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next_u64() % n as u64) as usize
        }
    }

    /// 从输入派生字节流：混合「原样字节 / VarInt 边界 token / 截断」三种变异。
    pub fn mutated(&mut self, data: &[u8], max_len: usize) -> Vec<u8> {
        let data = if data.len() > max_len {
            &data[..max_len]
        } else {
            data
        };
        let mut out = Vec::with_capacity(data.len() + 8);
        for &byte in data {
            match self.below(8) {
                0 => out.push(self.next_u64() as u8),
                1 => out.push(match self.below(4) {
                    0 => 0x7F,
                    1 => 0x80,
                    2 => 0xFF,
                    _ => 0x00,
                }),
                _ => out.push(byte),
            }
        }
        // 随机截断（覆盖"差一个字段"）与随机 VarInt 追加（覆盖越界长度）。
        match self.below(6) {
            0 if out.len() > 1 => {
                out.truncate(self.below(out.len()) + 1);
            }
            1 => {
                let v = [-1_i32, i32::MAX, i32::MIN, 0, self.next_u64() as i32];
                write_varint(&mut out, v[self.below(v.len())]);
            }
            _ => {}
        }
        out
    }
}

/// 从输入派生确定性种子。
fn seed_of(data: &[u8]) -> u64 {
    let mut seed = 0x243F_6A88_85A3_08D3_u64;
    for (i, &b) in data.iter().enumerate() {
        seed ^= (b as u64).rotate_left((i % 8 * 8) as u32).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
    seed | 1
}

/// 约束到 `[lo, hi]` 的随机 i32（结构化生成用，避免远程触发无限区块生成）。
fn clamped(rng: &mut Rng, lo: i32, hi: i32) -> i32 {
    lo + (rng.next_u64() % ((hi - lo) as u64 + 1)) as i32
}

/// BlockPos 打包可无损往返的坐标（x/z 26 位、y 12 位有符号范围；含边界值）。
fn coord_bounded(rng: &mut Rng) -> (i32, i32, i32) {
    if rng.below(4) == 0 {
        match rng.below(4) {
            0 => (33_554_431, 2047, -33_554_432),
            1 => (-33_554_432, -2048, 33_554_431),
            2 => (0, -2048, 2047),
            _ => (-64, 319, 65),
        }
    } else {
        (
            clamped(rng, -100_000, 100_000),
            clamped(rng, -2048, 2047),
            clamped(rng, -100_000, 100_000),
        )
    }
}

/// 随机方块坐标（含边界值，区块范围限制在 ±64 防无限生成）。
fn coord(rng: &mut Rng) -> (i32, i32, i32) {
    if rng.below(4) == 0 {
        match rng.below(5) {
            0 => (i32::MAX, i32::MIN, 0),
            1 => (i32::MIN, 320, -64),
            2 => (0, -64, 319),
            3 => (-64, 319, -64),
            _ => (64, 63, -65),
        }
    } else {
        (
            clamped(rng, -64, 64),
            clamped(rng, -64, 320),
            clamped(rng, -64, 64),
        )
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// 目标 1：VarInt / VarLong 解码（qexed_packet）
// ─────────────────────────────────────────────────────────────────────────────

pub fn fuzz_varint(data: &[u8]) {
    let mut rest = data;
    let mut reader = PacketReader::new(&mut rest);
    let mut value = VarInt::default();
    if value.deserialize(&mut reader).is_ok() {
        // 解码成功的值必须能原样往返（编码 → 解码 幂等）。
        let mut out = Vec::new();
        value
            .serialize(&mut PacketWriter::new(&mut out))
            .expect("VarInt serialize of decoded value");
        let mut rest = &out[..];
        let mut re = PacketReader::new(&mut rest);
        let mut back = VarInt::default();
        assert!(
            back.deserialize(&mut re).is_ok(),
            "VarInt roundtrip failed for {}",
            value.0
        );
        assert_eq!(back.0, value.0, "VarInt roundtrip value mismatch");
    }

    let mut rest = data;
    let mut reader = PacketReader::new(&mut rest);
    let mut long = VarLong::default();
    if long.deserialize(&mut reader).is_ok() {
        let mut out = Vec::new();
        long.serialize(&mut PacketWriter::new(&mut out))
            .expect("VarLong serialize of decoded value");
        let mut rest = &out[..];
        let mut re = PacketReader::new(&mut rest);
        let mut back = VarLong::default();
        assert!(
            back.deserialize(&mut re).is_ok(),
            "VarLong roundtrip failed for {}",
            long.0
        );
        assert_eq!(back.0, long.0, "VarLong roundtrip value mismatch");
    }

    // 协议字符串解码：负长度 / 超长长度必须报错而非 panic/巨分配。
    let mut rest = data;
    let mut reader = PacketReader::new(&mut rest);
    let mut text = String::new();
    let _ = text.deserialize(&mut reader);
}

// ─────────────────────────────────────────────────────────────────────────────
// 目标 2：779 入站帧切分 + 逐字段读取（qexed_play_world::codec）
// ─────────────────────────────────────────────────────────────────────────────

pub fn fuzz_split_inbound(data: &[u8]) {
    let frame = BytesMut::from(data);
    let Some((_id, payload)) = split_inbound(&frame) else {
        return;
    };
    let mut pos = 0;
    let _ = read_varint(payload, &mut pos);
    let _ = read_i64_be(payload, &mut pos);
    let _ = read_f32_be(payload, &mut pos);
    let _ = read_string(payload, &mut pos);
    // 连续 varint 推进不得停滞（每次至少前进 1 字节或读到尽头）。
    let mut pos = 0;
    while pos < payload.len() {
        let before = pos;
        if read_varint(payload, &mut pos).is_none() {
            break;
        }
        assert!(pos > before, "read_varint stalled at {before}");
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// 目标 3：NBT 解码（qexed_packet 网络 NBT + qexed_nbt 命名 NBT）
// ─────────────────────────────────────────────────────────────────────────────

pub fn fuzz_nbt(data: &[u8]) {
    // 网络 NBT（匿名 Tag，qexed_packet codec）：解码 + 再编码均不得 panic。
    let mut rest = data;
    let mut reader = PacketReader::new(&mut rest);
    let mut tag = qexed_nbt::Tag::default();
    if tag.deserialize(&mut reader).is_ok() {
        let mut out = Vec::new();
        let _ = tag.serialize(&mut PacketWriter::new(&mut out));
    }

    // 命名 NBT（磁盘格式，qexed_nbt named）：解码 + 再编码。
    if let Ok((_name, tag)) = qexed_nbt::named::from_slice(data) {
        let _ = qexed_nbt::named::to_vec("fuzz", &tag);
    }
    if let Ok((_name, tag)) = qexed_nbt::named::from_slice_lossy(data) {
        let _ = qexed_nbt::named::to_vec("fuzz", &tag);
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// 目标 4：出站 payload 构造 → 按官方字段布局解码 → 字段一致（roundtrip）
// ─────────────────────────────────────────────────────────────────────────────

struct Cur<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> Cur<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.b.get(self.pos..self.pos + n)?;
        self.pos += n;
        Some(s)
    }
    fn u8v(&mut self) -> Option<u8> {
        self.take(1).map(|s| s[0])
    }
    fn i32_be(&mut self) -> Option<i32> {
        self.take(4).map(|s| i32::from_be_bytes(s.try_into().unwrap()))
    }
    fn i64_be(&mut self) -> Option<i64> {
        self.take(8).map(|s| i64::from_be_bytes(s.try_into().unwrap()))
    }
    fn u32_be(&mut self) -> Option<u32> {
        self.take(4).map(|s| u32::from_be_bytes(s.try_into().unwrap()))
    }
    fn f64_be(&mut self) -> Option<u64> {
        self.take(8).map(|s| u64::from_be_bytes(s.try_into().unwrap()))
    }
    fn f32_be(&mut self) -> Option<u32> {
        self.take(4).map(|s| u32::from_be_bytes(s.try_into().unwrap()))
    }
    fn varint(&mut self) -> Option<i32> {
        read_varint(self.b, &mut self.pos)
    }
    fn done(&self) -> bool {
        self.pos == self.b.len()
    }
}

/// 边界/随机混合的 f64 样本。
fn f64_sample(rng: &mut Rng) -> f64 {
    match rng.below(6) {
        0 => f64::MAX,
        1 => f64::MIN,
        2 => f64::INFINITY,
        3 => f64::NEG_INFINITY,
        4 => f64::NAN,
        _ => f64::from_bits(rng.next_u64()),
    }
}

/// 边界/随机混合的 f32 样本。
fn f32_sample(rng: &mut Rng) -> f32 {
    match rng.below(6) {
        0 => f32::MAX,
        1 => f32::MIN,
        2 => f32::INFINITY,
        3 => f32::NEG_INFINITY,
        4 => f32::NAN,
        _ => f32::from_bits(rng.next_u64() as u32),
    }
}

pub fn fuzz_outbound_roundtrip(data: &[u8]) {
    let mut rng = Rng::new(seed_of(data));
    match rng.below(12) {
        0 => {
            let id = rng.next_u64() as i64;
            let payload = keep_alive_payload(id);
            let mut c = Cur { b: &payload, pos: 0 };
            assert_eq!(c.i64_be().unwrap(), id);
            assert!(c.done());
        }
        1 => {
            let pos0 = coord_bounded(&mut rng);
            let state = match rng.below(4) {
                0 => u32::MAX,
                1 => 0,
                2 => 0x7FFF_FFFF,
                _ => rng.next_u64() as u32,
            };
            let payload = block_update_payload(pos0, state);
            let mut c = Cur { b: &payload, pos: 0 };
            let packed = c.i64_be().unwrap();
            assert_eq!(unpack_block_pos(packed), pos0);
            assert_eq!(c.varint().unwrap() as u32, state);
            assert!(c.done());
        }
        2 => {
            let seq = [-1, 0, i32::MAX, i32::MIN, rng.next_u64() as i32][rng.below(5)];
            let payload = block_changed_ack_payload(seq);
            let mut c = Cur { b: &payload, pos: 0 };
            assert_eq!(c.varint().unwrap(), seq);
            assert!(c.done());
        }
        3 => {
            let (x, z) = (rng.next_u64() as i32, rng.next_u64() as i32);
            let payload = set_chunk_cache_center_payload(x, z);
            let mut c = Cur { b: &payload, pos: 0 };
            assert_eq!(c.varint().unwrap(), x);
            assert_eq!(c.varint().unwrap(), z);
            assert!(c.done());
        }
        4 => {
            let packed = pack_chunk_pos(rng.next_u64() as i32, rng.next_u64() as i32);
            let (x, z) = unpack_chunk_pos(packed);
            assert_eq!(pack_chunk_pos(x, z), packed);
        }
        5 => {
            // player_position：teleportId + 6×f64 + 2×f32 + u32 flags。
            let values = [f64_sample(&mut rng), f64_sample(&mut rng), f64_sample(&mut rng)];
            let payload = player_position_payload(values[0], values[1], values[2], 1.0, -1.0);
            let mut c = Cur { b: &payload, pos: 0 };
            assert_eq!(c.varint().unwrap(), 1);
            for bits in values.map(|v| v.to_bits()) {
                assert_eq!(c.f64_be().unwrap(), bits);
            }
            for _ in 0..3 {
                let _ = c.f64_be().unwrap();
            }
            assert_eq!(c.f32_be().unwrap(), 1.0_f32.to_bits());
            assert_eq!(c.f32_be().unwrap(), (-1.0_f32).to_bits());
            assert_eq!(c.u32_be().unwrap(), 0);
            assert!(c.done());
        }
        6 => {
            let id = rng.next_u64() as i32;
            let pos = f64_sample(&mut rng);
            let payload = teleport_entity_payload(id, pos, 0.0, pos, 90.0, -180.0, true);
            let mut c = Cur { b: &payload, pos: 0 };
            assert_eq!(c.varint().unwrap(), id);
            assert_eq!(c.f64_be().unwrap(), pos.to_bits());
            assert_eq!(c.f64_be().unwrap(), 0.0_f64.to_bits());
            assert_eq!(c.f64_be().unwrap(), pos.to_bits());
            for _ in 0..3 {
                let _ = c.f64_be().unwrap();
            }
            assert_eq!(c.f32_be().unwrap(), 90.0_f32.to_bits());
            assert_eq!(c.f32_be().unwrap(), (-180.0_f32).to_bits());
            assert_eq!(c.u32_be().unwrap(), 0);
            assert_eq!(c.u8v().unwrap(), 1);
            assert!(c.done());
        }
        7 => {
            let ids: Vec<i32> = (0..rng.below(8))
                .map(|_| match rng.below(3) {
                    0 => i32::MAX,
                    1 => i32::MIN,
                    _ => rng.next_u64() as i32,
                })
                .collect();
            let payload = remove_entities_payload(&ids);
            let mut c = Cur { b: &payload, pos: 0 };
            assert_eq!(c.varint().unwrap() as usize, ids.len());
            for expected in &ids {
                assert_eq!(c.varint().unwrap(), *expected);
            }
            assert!(c.done());
        }
        8 => {
            let progress = f32_sample(&mut rng);
            let (level, total) = (rng.next_u64() as i32, rng.next_u64() as i32);
            let payload = set_experience_payload(progress, level, total);
            let mut c = Cur { b: &payload, pos: 0 };
            assert_eq!(c.f32_be().unwrap(), progress.to_bits());
            assert_eq!(c.varint().unwrap(), level);
            assert_eq!(c.varint().unwrap(), total);
            assert!(c.done());
        }
        9 => {
            let health = f32_sample(&mut rng);
            let food = [-1, 20, i32::MAX][rng.below(3)];
            let saturation = f32_sample(&mut rng);
            let payload = set_health_payload_values(health, food, saturation);
            let mut c = Cur { b: &payload, pos: 0 };
            assert_eq!(c.f32_be().unwrap(), health.to_bits());
            assert_eq!(c.varint().unwrap(), food);
            assert_eq!(c.f32_be().unwrap(), saturation.to_bits());
            assert!(c.done());
        }
        10 => {
            let game_time = rng.next_u64() as i64;
            let clock = if rng.below(2) == 0 {
                None
            } else {
                Some((rng.next_u64() as i32, rng.next_u64() as i64, 0.5, 2.0))
            };
            let payload = set_time_payload(game_time, clock);
            let mut c = Cur { b: &payload, pos: 0 };
            assert_eq!(c.i64_be().unwrap(), game_time);
            let _ = c.varint().unwrap();
        }
        _ => {
            let event_type = rng.next_u64() as i32;
            let pos0 = coord_bounded(&mut rng);
            let data_field = rng.next_u64() as i32;
            let payload = level_event_payload(event_type, pos0, data_field, true);
            let mut c = Cur { b: &payload, pos: 0 };
            assert_eq!(c.i32_be().unwrap(), event_type);
            assert_eq!(unpack_block_pos(c.i64_be().unwrap()), pos0);
            assert_eq!(c.i32_be().unwrap(), data_field);
            assert_eq!(c.u8v().unwrap(), 1);
            assert!(c.done());

            // game_event 一并覆盖。
            let event = rng.next_u64() as u8;
            let payload = game_event_payload(event, f32_sample(&mut rng));
            let mut c = Cur { b: &payload, pos: 0 };
            assert_eq!(c.u8v().unwrap(), event);
            let _ = c.f32_be().unwrap();
            assert!(c.done());
        }
    }

    // add_entity 单独覆盖（uuid + type + 3×f64 边界）。
    let id = rng.next_u64() as i32;
    let type_id = rng.next_u64() as i32;
    let uuid_bytes: [u8; 16] = [
        rng.next_u64().to_be_bytes(),
        rng.next_u64().to_be_bytes(),
    ]
    .concat()
    .try_into()
    .unwrap();
    let (x, y, z) = (f64_sample(&mut rng), -64.0, 319.5);
    let payload = add_entity_payload(id, &uuid_bytes, type_id, x, y, z, 180.0, -90.0, 0.0);
    let mut c = Cur { b: &payload, pos: 0 };
    assert_eq!(c.varint().unwrap(), id);
    assert_eq!(c.take(16).unwrap(), &uuid_bytes[..]);
    assert_eq!(c.varint().unwrap(), type_id);
    assert_eq!(c.f64_be().unwrap(), x.to_bits());
    assert_eq!(c.f64_be().unwrap(), y.to_bits());
    assert_eq!(c.f64_be().unwrap(), z.to_bits());
    // movement Vec3 单字节 + 3×pack_degrees + data VarInt。
    let _ = c.u8v().unwrap();
    for expected_deg in [0.0_f32, 180.0, -90.0] {
        let _ = c.u8v().unwrap();
        let _ = expected_deg;
    }
    assert_eq!(c.varint().unwrap(), 0);
    assert!(c.done());
    let _ = unpack_chunk_pos(0);
}

// ─────────────────────────────────────────────────────────────────────────────
// 目标 5：PlayWorld::handle_inbound_for 全入口（虚拟玩家 + 随机帧）
// ─────────────────────────────────────────────────────────────────────────────

struct FuzzWorld {
    world: std::sync::Arc<PlayWorld>,
    players: [Uuid; 2],
}

static FUZZ_WORLD: OnceLock<FuzzWorld> = OnceLock::new();

fn fuzz_world() -> &'static FuzzWorld {
    FUZZ_WORLD.get_or_init(|| {
        // 后台区块流式线程收敛为 1，限制 fuzz 期间的资源与并发。
        // SAFETY: 初始化发生在任何工作线程创建之前。
        unsafe { std::env::set_var("QEXED_PLAY_CHUNK_WORKERS", "1") };
        let world = PlayWorld::with_save_dir(CoreSdk::default(), 0, None);
        let players = [Uuid::from_u128(0xF00D), Uuid::from_u128(0xBEEF)];
        for (i, uuid) in players.iter().enumerate() {
            world.spawn_frames_for(uuid, &format!("Fuzz{i}"));
        }
        FuzzWorld { world, players }
    })
}

/// 结构化生成：先选合法包 ID，再按 schema 生成字段（坐标限制在合理范围，
/// 防止 payload 随机值远程触发无限区块生成 / OOM——若 fuzz 仍发现此类路径，
/// 即为真实漏洞，libFuzzer 由 -rss_limit_mb、回退驱动由迭代上限兜底）。
fn structured_frame(rng: &mut Rng) -> BytesMut {
    use qexed_play_world::codec as c;
    const IDS: &[i32] = &[
        c::SERVERBOUND_MOVE_PLAYER_POS,
        c::SERVERBOUND_MOVE_PLAYER_POS_ROT,
        c::SERVERBOUND_MOVE_PLAYER_ROT,
        c::SERVERBOUND_MOVE_PLAYER_STATUS_ONLY,
        c::SERVERBOUND_PLAYER_ACTION,
        c::SERVERBOUND_USE_ITEM_ON,
        c::SERVERBOUND_USE_ITEM,
        c::SERVERBOUND_SET_CARRIED_ITEM,
        c::SERVERBOUND_CONTAINER_CLICK,
        c::SERVERBOUND_CONTAINER_CLOSE,
        c::SERVERBOUND_CONTAINER_BUTTON_CLICK,
        c::SERVERBOUND_RENAME_ITEM,
        c::SERVERBOUND_SIGN_UPDATE,
        c::SERVERBOUND_SET_BEACON,
        c::SERVERBOUND_ATTACK,
        c::SERVERBOUND_INTERACT,
        c::SERVERBOUND_SET_CREATIVE_MODE_SLOT,
        c::SERVERBOUND_CHAT,
        c::SERVERBOUND_CHAT_COMMAND,
        c::SERVERBOUND_CHAT_COMMAND_SIGNED,
        c::SERVERBOUND_COMMAND_SUGGESTION,
        c::SERVERBOUND_CLIENT_COMMAND,
        c::SERVERBOUND_CHANGE_GAME_MODE,
        c::SERVERBOUND_CUSTOM_PAYLOAD,
        c::SERVERBOUND_KEEP_ALIVE,
        c::SERVERBOUND_CHUNK_BATCH_RECEIVED,
        c::SERVERBOUND_PICK_ITEM_FROM_BLOCK,
        c::SERVERBOUND_PICK_ITEM_FROM_ENTITY,
    ];
    let id = IDS[rng.below(IDS.len())];
    let mut body: Vec<u8> = Vec::with_capacity(64);
    let pos = coord(rng);
    match id {
        c::SERVERBOUND_MOVE_PLAYER_POS => {
            for v in [0.5_f64, -64.0, 0.5] {
                body.extend_from_slice(&v.to_bits().to_be_bytes());
            }
            body.push(rng.below(2) as u8);
        }
        c::SERVERBOUND_MOVE_PLAYER_POS_ROT | c::SERVERBOUND_MOVE_PLAYER_ROT => {
            for v in [0.5_f64, -64.0, 0.5] {
                body.extend_from_slice(&v.to_bits().to_be_bytes());
            }
            body.push(rng.below(2) as u8);
            body.extend_from_slice(&90.0_f32.to_bits().to_be_bytes());
            body.extend_from_slice(&0.0_f32.to_bits().to_be_bytes());
            if id == c::SERVERBOUND_MOVE_PLAYER_POS_ROT {
                body.push(rng.below(2) as u8);
            }
        }
        c::SERVERBOUND_MOVE_PLAYER_STATUS_ONLY => body.push(rng.below(2) as u8),
        c::SERVERBOUND_PLAYER_ACTION | c::SERVERBOUND_USE_ITEM_ON => {
            write_varint(&mut body, rng.below(8) as i32);
            body.extend_from_slice(&pack_block_pos(pos.0, pos.1, pos.2).to_be_bytes());
            if id == c::SERVERBOUND_PLAYER_ACTION {
                body.push(rng.below(8) as u8);
                write_varint(&mut body, rng.below(64) as i32);
            } else {
                body.push(rng.below(8) as u8);
                for _ in 0..3 {
                    body.extend_from_slice(&0.5_f32.to_bits().to_be_bytes());
                }
                body.push(0);
                body.push(0);
                write_varint(&mut body, rng.below(64) as i32);
            }
        }
        c::SERVERBOUND_USE_ITEM => {
            write_varint(&mut body, rng.below(2) as i32);
            write_varint(&mut body, rng.below(64) as i32);
            body.extend_from_slice(&0.5_f32.to_bits().to_be_bytes());
            body.extend_from_slice(&0.5_f32.to_bits().to_be_bytes());
        }
        c::SERVERBOUND_SET_CARRIED_ITEM => body.push(rng.below(9) as u8),
        c::SERVERBOUND_CONTAINER_CLICK => {
            write_varint(&mut body, rng.below(8) as i32);
            write_varint(&mut body, rng.below(64) as i32);
            body.extend_from_slice(&(rng.below(64) as i16).to_be_bytes());
            body.push(rng.below(8) as u8);
            write_varint(&mut body, rng.below(64) as i32);
        }
        c::SERVERBOUND_CONTAINER_CLOSE => write_varint(&mut body, rng.below(8) as i32),
        c::SERVERBOUND_CONTAINER_BUTTON_CLICK => {
            write_varint(&mut body, rng.below(8) as i32);
            body.push(rng.below(4) as u8);
        }
        c::SERVERBOUND_RENAME_ITEM => write_string(&mut body, "fuzz"),
        c::SERVERBOUND_SIGN_UPDATE => {
            body.extend_from_slice(&pack_block_pos(pos.0, pos.1, pos.2).to_be_bytes());
            body.push(rng.below(2) as u8);
            write_string(&mut body, "front");
            write_string(&mut body, "back");
        }
        c::SERVERBOUND_SET_BEACON => {
            write_varint(&mut body, rng.below(4) as i32);
            write_varint(&mut body, rng.below(4) as i32);
        }
        c::SERVERBOUND_ATTACK | c::SERVERBOUND_INTERACT | c::SERVERBOUND_PICK_ITEM_FROM_ENTITY => {
            write_varint(&mut body, rng.below(128) as i32);
            if id == c::SERVERBOUND_INTERACT {
                write_varint(&mut body, rng.below(4) as i32);
                if rng.below(2) == 0 {
                    body.extend_from_slice(&0.5_f32.to_bits().to_be_bytes());
                }
            }
            if id == c::SERVERBOUND_PICK_ITEM_FROM_ENTITY {
                body.push(rng.below(2) as u8);
            }
        }
        c::SERVERBOUND_SET_CREATIVE_MODE_SLOT => {
            body.extend_from_slice(&(rng.below(46) as i16).to_be_bytes());
            write_varint(&mut body, 0);
        }
        c::SERVERBOUND_CHAT => write_string(&mut body, "hello fuzz"),
        c::SERVERBOUND_CHAT_COMMAND | c::SERVERBOUND_CHAT_COMMAND_SIGNED => {
            write_string(&mut body, "help");
        }
        c::SERVERBOUND_COMMAND_SUGGESTION => {
            write_varint(&mut body, rng.below(8) as i32);
            write_string(&mut body, "ti");
        }
        c::SERVERBOUND_CLIENT_COMMAND => write_varint(&mut body, rng.below(4) as i32),
        c::SERVERBOUND_CHANGE_GAME_MODE => write_varint(&mut body, rng.below(4) as i32),
        c::SERVERBOUND_CUSTOM_PAYLOAD => {
            write_string(&mut body, "bungeecord:main");
            body.extend_from_slice(&bungeecord_connect_payload("lobby"));
        }
        c::SERVERBOUND_KEEP_ALIVE => body.extend_from_slice(&rng.next_u64().to_be_bytes()),
        c::SERVERBOUND_CHUNK_BATCH_RECEIVED => write_varint(&mut body, rng.below(32) as i32),
        c::SERVERBOUND_PICK_ITEM_FROM_BLOCK => {
            body.extend_from_slice(&pack_block_pos(pos.0, pos.1, pos.2).to_be_bytes());
            body.push(rng.below(2) as u8);
        }
        _ => {}
    }
    let mut frame = Vec::with_capacity(8 + body.len());
    write_varint(&mut frame, id);
    frame.extend_from_slice(&body);
    BytesMut::from(&frame[..])
}

/// 随机帧送入 `handle_inbound_for`：验证不 panic / 不死锁 / 会话状态可推进。
/// 每个输入推 4 帧并在两个虚拟玩家间轮换，随后 poll/tick 一轮保持会话一致。
pub fn fuzz_handle_inbound(data: &[u8]) {
    let data = if data.len() > MAX_INPUT_LEN {
        &data[..MAX_INPUT_LEN]
    } else {
        data
    };
    let harness = fuzz_world();
    let mut rng = Rng::new(seed_of(data));
    for round in 0..MAX_FRAMES_PER_INPUT {
        let uuid = harness.players[round % harness.players.len()];
        let frame = if data.first().copied().unwrap_or(0) & 1 == 0 && data.len() >= 4 {
            structured_frame(&mut rng)
        } else {
            // 纯 mutation：输入窗口随轮次滑动，覆盖截断/错位。
            let start = round.min(data.len().saturating_sub(1));
            BytesMut::from(rng.mutated(&data[start..], MAX_INPUT_LEN).as_slice())
        };
        if frame.is_empty() {
            continue;
        }
        let _frames: ReplyFrames = harness.world.handle_inbound_for(&uuid, &frame);
        let _tick: ReplyFrames = harness.world.on_tick_for(&uuid, round as u64);
        let _ready: ReplyFrames = harness.world.poll_ready_for(&uuid);
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// 目标 6：779 权威线格式（原 qexed_translate 跨协议转译层已移除）
// ─────────────────────────────────────────────────────────────────────────────

/// 779 权威线格式下的透传钩子：保留 `PacketTranslator` 接口供外部裸字节插件/代理接入。
struct Wire779Passthrough;

impl qexed_network::PacketTranslator for Wire779Passthrough {
    fn translate_outbound(
        &self,
        frame: BytesMut,
    ) -> Result<Option<BytesMut>, Box<dyn std::error::Error + Send + Sync>> {
        debug_assert_eq!(qexed_network::DEFAULT_PROTOCOL_VERSION, 779);
        let _ = qexed_network::split_packet_id(&frame)?;
        Ok(Some(frame))
    }

    fn translate_inbound(
        &self,
        frame: BytesMut,
    ) -> Result<Option<BytesMut>, Box<dyn std::error::Error + Send + Sync>> {
        debug_assert_eq!(qexed_network::DEFAULT_PROTOCOL_VERSION, 779);
        let _ = qexed_network::split_packet_id(&frame)?;
        Ok(Some(frame))
    }
}

pub fn fuzz_translate(data: &[u8]) {
    let data = if data.len() > MAX_INPUT_LEN {
        &data[..MAX_INPUT_LEN]
    } else {
        data
    };
    use qexed_network::PacketTranslator as _;
    let translator = Wire779Passthrough;
    let mut rng = Rng::new(seed_of(data));
    for _ in 0..MAX_FRAMES_PER_INPUT {
        let frame = if data.first().copied().unwrap_or(0) & 1 == 0 && data.len() >= 4 {
            structured_frame(&mut rng)
        } else {
            BytesMut::from(data)
        };
        let _ = translator.translate_inbound(frame.clone());
        if let Ok(Some(out)) = translator.translate_outbound(frame) {
            let _ = split_inbound(&out);
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// 目标注册表：回退驱动与测试共用。
// ─────────────────────────────────────────────────────────────────────────────

type TargetEntry = (&'static str, fn(&[u8]));

pub const TARGETS: &[TargetEntry] = &[
    ("fuzz_varint", fuzz_varint as fn(&[u8])),
    ("fuzz_split_inbound", fuzz_split_inbound),
    ("fuzz_nbt", fuzz_nbt),
    ("fuzz_outbound_roundtrip", fuzz_outbound_roundtrip),
    ("fuzz_handle_inbound", fuzz_handle_inbound),
    ("fuzz_translate", fuzz_translate),
];

pub fn run_target(name: &str, data: &[u8]) {
    for (target, f) in TARGETS {
        if *target == name {
            f(data);
            return;
        }
    }
    panic!("unknown fuzz target: {name}");
}

/// 由输入生成下一轮随机字节（回退驱动的核心循环逻辑）。
pub fn next_input(rng: &mut Rng) -> Vec<u8> {
    let len = rng.below(MAX_INPUT_LEN / 2) + 1;
    (0..len).map(|_| rng.next_u64() as u8).collect()
}

#[cfg(test)]
mod deterministic_tests {
    use super::*;

    /// 短跑 smoke：每个目标 4 种子 × 256 迭代，CI/本地默认执行。
    #[test]
    fn smoke_all_targets() {
        for (name, _) in TARGETS {
            for seed in 0..4_u64 {
                let mut rng = Rng::new(seed.wrapping_mul(0x1234_5678_9ABC_DEF0) | 1);
                for _ in 0..256 {
                    run_target(name, &next_input(&mut rng));
                }
            }
        }
    }

    /// 长跑：`cargo test --features long-run --release` 时执行更大规模。
    #[cfg(feature = "long-run")]
    #[test]
    fn long_run_all_targets() {
        for (name, _) in TARGETS {
            for seed in 0..16_u64 {
                let mut rng = Rng::new(seed.wrapping_mul(0xDEAD_BEEF_CAFE_F00D) | 1);
                for _ in 0..20_000 {
                    run_target(name, &next_input(&mut rng));
                }
            }
        }
    }
}
