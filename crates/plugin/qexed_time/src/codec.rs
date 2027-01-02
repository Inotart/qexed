//! 26.4.1（协议 779）`ClientboundSetTimePacket` 纯函数编解码。
//!
//! 依据 `joined-26.4.1.jar` 的 `ClientboundSetTimePacket.STREAM_CODEC` 与
//! `crates/status/qexed_play_world/src/codec.rs::set_time_payload`：
//!
//! ```text
//! i64 game_time                         // 8 字节大端，世界总 tick（单调）
//! VarInt clock_updates                  // WorldClock 更新条目数
//! for each update:
//!     VarInt clock_holder               // 维度时钟注册表 ID，overworld = 0
//!     VarLong total_ticks               // ClockNetworkState.totalTicks
//!     f32 partial_tick (BE bits)        // ClockNetworkState.partialTick
//!     f32 rate (BE bits)                // ClockNetworkState.rate
//! ```
//!
//! 本模块不依赖线格式 crate，也不需要运行时；`world_clock` 为第一条（通常为主世界）
//! 时钟更新，其余更新按线格式顺序保存在 `additional_clocks`，保证多时钟帧无损往返。

/// `minecraft:set_time` 的 779 协议 ID 名（与 `qexed_play_world::codec::PACKET_SET_TIME` 一致）。
pub const PACKET_SET_TIME: &str = "minecraft:set_time";
/// 主世界（overworld）时钟 holder 的注册表 ID。
pub const OVERWORLD_CLOCK_ID: i32 = 0;
/// 单帧允许的最大时钟更新条目数（防御式上限）。
pub const MAX_CLOCK_UPDATES: usize = 32;

/// `ClockNetworkState`：单条世界时钟同步状态。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldClockState {
    /// `WorldClock` holder 注册表 ID（主世界为 0）。
    pub clock_id: i32,
    /// 客户端应使用的总 tick。
    pub total_ticks: i64,
    /// 当前 tick 内插值（原版通常发送 `0.0`）。
    pub partial_tick: f32,
    /// 客户端时钟推进速率（原版默认 `1.0`；`doDaylightCycle=false` 时为 `0.0`）。
    pub rate: f32,
}

impl WorldClockState {
    /// 构造主世界时钟状态。
    #[must_use]
    pub fn overworld(total_ticks: i64, partial_tick: f32, rate: f32) -> Self {
        Self {
            clock_id: OVERWORLD_CLOCK_ID,
            total_ticks,
            partial_tick,
            rate,
        }
    }
}

/// 779 `ClientboundSetTimePacket` 载荷（不含 packet id）。
#[derive(Debug, Clone, PartialEq)]
pub struct SetTimePacket {
    /// 世界总游戏时间（tick）。
    pub game_time: i64,
    /// 可选的首条时钟更新（主世界 `clock_id = 0`）。
    pub world_clock: Option<WorldClockState>,
    /// 其余时钟更新，保持线格式顺序。
    pub additional_clocks: Vec<WorldClockState>,
}

impl SetTimePacket {
    /// 仅携带 `game_time`、不含时钟更新的帧（如 `ClientboundSetTimePacket(6000L, Map.of())`）。
    #[must_use]
    pub fn without_clock(game_time: i64) -> Self {
        Self {
            game_time,
            world_clock: None,
            additional_clocks: Vec::new(),
        }
    }

    /// 携带单条主世界时钟更新的帧。
    #[must_use]
    pub fn overworld(game_time: i64, total_ticks: i64, partial_tick: f32, rate: f32) -> Self {
        Self {
            game_time,
            world_clock: Some(WorldClockState::overworld(total_ticks, partial_tick, rate)),
            additional_clocks: Vec::new(),
        }
    }

    /// 编码为 779 字节载荷。
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        encode_set_time(self)
    }

    /// 从 779 字节载荷解码；长度不符、VarInt/VarLong 越界或尾随字节均返回 `None`。
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        decode_set_time(bytes)
    }
}

/// 编码 779 `ClientboundSetTimePacket` 载荷。
#[must_use]
pub fn encode_set_time(packet: &SetTimePacket) -> Vec<u8> {
    let mut out = Vec::with_capacity(16);
    out.extend_from_slice(&packet.game_time.to_be_bytes());
    let count = usize::from(packet.world_clock.is_some()) + packet.additional_clocks.len();
    write_varint(&mut out, count.min(MAX_CLOCK_UPDATES) as i32);
    if let Some(clock) = &packet.world_clock {
        write_clock_state(&mut out, clock);
    }
    for clock in packet
        .additional_clocks
        .iter()
        .take(MAX_CLOCK_UPDATES.saturating_sub(usize::from(packet.world_clock.is_some())))
    {
        write_clock_state(&mut out, clock);
    }
    out
}

/// 解码 779 `ClientboundSetTimePacket` 载荷。
#[must_use]
pub fn decode_set_time(bytes: &[u8]) -> Option<SetTimePacket> {
    let mut cursor = 0usize;
    let game_time = read_i64_be(bytes, &mut cursor)?;
    let count = read_varint(bytes, &mut cursor)?;
    if count < 0 || (count as usize) > MAX_CLOCK_UPDATES {
        return None;
    }
    let mut clocks = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let clock_id = read_varint(bytes, &mut cursor)?;
        let total_ticks = read_varlong(bytes, &mut cursor)?;
        let partial_tick = f32::from_bits(read_u32_be(bytes, &mut cursor)?);
        let rate = f32::from_bits(read_u32_be(bytes, &mut cursor)?);
        clocks.push(WorldClockState {
            clock_id,
            total_ticks,
            partial_tick,
            rate,
        });
    }
    if cursor != bytes.len() {
        return None;
    }
    let mut iter = clocks.into_iter();
    Some(SetTimePacket {
        game_time,
        world_clock: iter.next(),
        additional_clocks: iter.collect(),
    })
}

fn write_clock_state(out: &mut Vec<u8>, clock: &WorldClockState) {
    write_varint(out, clock.clock_id);
    write_varlong(out, clock.total_ticks);
    out.extend_from_slice(&clock.partial_tick.to_bits().to_be_bytes());
    out.extend_from_slice(&clock.rate.to_bits().to_be_bytes());
}

/// 写入 Minecraft VarInt（i32 的 5 字节上限 LEB128）。
pub fn write_varint(out: &mut Vec<u8>, value: i32) {
    let mut val = value as u32;
    loop {
        let mut byte = (val & 0x7F) as u8;
        val >>= 7;
        if val != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if val == 0 {
            return;
        }
    }
}

/// 读取 Minecraft VarInt；越界或截断返回 `None`。
#[must_use]
pub fn read_varint(bytes: &[u8], cursor: &mut usize) -> Option<i32> {
    let mut value = 0_i32;
    for position in 0..5 {
        let byte = *bytes.get(*cursor)?;
        *cursor += 1;
        let payload = byte & 0x7F;
        if position == 4 && payload > 0x0F {
            return None;
        }
        value |= (payload as i32) << (7 * position);
        if (byte & 0x80) == 0 {
            return Some(value);
        }
    }
    None
}

/// 写入 Minecraft VarLong（i64 的 10 字节上限 LEB128）。
pub fn write_varlong(out: &mut Vec<u8>, value: i64) {
    let mut val = value as u64;
    loop {
        let mut byte = (val & 0x7F) as u8;
        val >>= 7;
        if val != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if val == 0 {
            return;
        }
    }
}

/// 读取 Minecraft VarLong；越界或截断返回 `None`。
#[must_use]
pub fn read_varlong(bytes: &[u8], cursor: &mut usize) -> Option<i64> {
    let mut value = 0_i64;
    for position in 0..10 {
        let byte = *bytes.get(*cursor)?;
        *cursor += 1;
        let payload = byte & 0x7F;
        if position == 9 && payload > 0x01 {
            return None;
        }
        value |= (payload as i64) << (7 * position);
        if (byte & 0x80) == 0 {
            return Some(value);
        }
    }
    None
}

fn read_u32_be(bytes: &[u8], cursor: &mut usize) -> Option<u32> {
    let slice: [u8; 4] = bytes.get(*cursor..*cursor + 4)?.try_into().ok()?;
    *cursor += 4;
    Some(u32::from_be_bytes(slice))
}

fn read_i64_be(bytes: &[u8], cursor: &mut usize) -> Option<i64> {
    let slice: [u8; 8] = bytes.get(*cursor..*cursor + 8)?.try_into().ok()?;
    *cursor += 8;
    Some(i64::from_be_bytes(slice))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[test]
    fn matches_official_779_codec_samples() {
        let with_clock = SetTimePacket::overworld(1000, 1000, 0.25, 1.0);
        assert_eq!(
            hex(&with_clock.encode()),
            "00000000000003e80100e8073e8000003f800000"
        );
        assert_eq!(decode_set_time(&with_clock.encode()), Some(with_clock));

        let without_clock = SetTimePacket::without_clock(6000);
        assert_eq!(hex(&without_clock.encode()), "000000000000177000");
        assert_eq!(decode_set_time(&without_clock.encode()), Some(without_clock));
    }

    #[test]
    fn rejects_truncated_and_trailing_frames() {
        let frame = SetTimePacket::overworld(1, 1, 0.0, 1.0).encode();
        for cut in 0..frame.len() {
            assert_eq!(decode_set_time(&frame[..cut]), None, "cut={cut}");
        }
        let mut trailing = frame.clone();
        trailing.push(0);
        assert_eq!(decode_set_time(&trailing), None);
        assert_eq!(decode_set_time(&[]), None);
    }
}
