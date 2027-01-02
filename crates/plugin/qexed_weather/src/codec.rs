//! 协议 779 / 26.4.1 天气同步帧编解码。
//!
//! **真实包名**：`joined-26.4.1.jar` 中不存在 `ClientboundSetWeatherPacket`；
//! 天气由 `net.minecraft.network.protocol.game.ClientboundGameEventPacket`
//! （`minecraft:game_event`，协议 779 客户端包 id `40`）同步：
//!
//! ```text
//! STREAM_CODEC = StreamCodec.composite(
//!     ByteBufUtil::readUnsignedByte, Type::id,   // FriendlyByteBuf.writeByte(int)
//!     FriendlyByteBuf::readFloat, param,         // FriendlyByteBuf.writeFloat(float), BE
//!     ClientboundGameEventPacket::new);
//! ```
//!
//! 26.4.1 天气相关 `ClientboundGameEventPacket.Type`：
//! - `1` `START_RAINING`（客户端 `setRainLevel(0.0F)`）
//! - `2` `STOP_RAINING`（客户端 `setRainLevel(1.0F)`，26.4.1 语义倒置，见 README）
//! - `7` `RAIN_LEVEL_CHANGE`（`ClientLevel.setRainLevel(param)`）
//! - `8` `THUNDER_LEVEL_CHANGE`（`ClientLevel.setThunderLevel(param)`）
//!
//! 本模块严格拒绝截断、尾随字节、未知事件 id、非有限/越界强度与非法 START/STOP 参数。

/// 779 客户端包 ident（`map_GameProtocols_CLIENTBOUND_TEMPLATE.tsv` 第 41 行）。
pub const PACKET_GAME_EVENT: &str = "minecraft:game_event";
/// 779 `GamePacketTypes.CLIENTBOUND_GAME_EVENT` 包 id。
pub const PACKET_ID_GAME_EVENT: i32 = 40;

/// `ClientboundGameEventPacket.Type.START_RAINING`。
pub const EVENT_START_RAINING: u8 = 1;
/// `ClientboundGameEventPacket.Type.STOP_RAINING`。
pub const EVENT_STOP_RAINING: u8 = 2;
/// `ClientboundGameEventPacket.Type.RAIN_LEVEL_CHANGE`。
pub const EVENT_RAIN_LEVEL_CHANGE: u8 = 7;
/// `ClientboundGameEventPacket.Type.THUNDER_LEVEL_CHANGE`。
pub const EVENT_THUNDER_LEVEL_CHANGE: u8 = 8;

/// 天气相关 `game_event`（`STREAM_CODEC` 载荷：event:u8 + param:f32 BE）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WeatherEvent {
    StartRaining,
    StopRaining,
    RainLevelChange(f32),
    ThunderLevelChange(f32),
}

impl WeatherEvent {
    /// 事件 id（与 `ClientboundGameEventPacket.Type.id` 一致）。
    #[must_use]
    pub const fn event_id(self) -> u8 {
        match self {
            Self::StartRaining => EVENT_START_RAINING,
            Self::StopRaining => EVENT_STOP_RAINING,
            Self::RainLevelChange(_) => EVENT_RAIN_LEVEL_CHANGE,
            Self::ThunderLevelChange(_) => EVENT_THUNDER_LEVEL_CHANGE,
        }
    }

    /// 事件参数（与 `ClientboundGameEventPacket.param` 一致）。
    #[must_use]
    pub const fn param(self) -> f32 {
        match self {
            Self::StartRaining | Self::StopRaining => 0.0,
            Self::RainLevelChange(level) | Self::ThunderLevelChange(level) => level,
        }
    }

    /// 按 `STREAM_CODEC` 编码 5 字节载荷（不含包 id）。
    #[must_use]
    pub fn encode_payload(self) -> [u8; 5] {
        let mut out = [0_u8; 5];
        out[0] = self.event_id();
        out[1..5].copy_from_slice(&self.param().to_be_bytes());
        out
    }

    /// 严格解码 5 字节 `STREAM_CODEC` 载荷。
    #[must_use]
    pub fn decode_payload(raw: &[u8]) -> Option<Self> {
        if raw.len() != 5 {
            return None;
        }
        let param = f32::from_be_bytes([raw[1], raw[2], raw[3], raw[4]]);
        match raw[0] {
            EVENT_START_RAINING | EVENT_STOP_RAINING => {
                // 原版 ServerLevel 发送 fconst_0；拒绝任何非零参数。
                (param.to_bits() == 0.0_f32.to_bits()).then_some(if raw[0] == EVENT_START_RAINING {
                    Self::StartRaining
                } else {
                    Self::StopRaining
                })
            }
            EVENT_RAIN_LEVEL_CHANGE => valid_level(param).then_some(Self::RainLevelChange(param)),
            EVENT_THUNDER_LEVEL_CHANGE => {
                valid_level(param).then_some(Self::ThunderLevelChange(param))
            }
            _ => None,
        }
    }
}

fn valid_level(param: f32) -> bool {
    param.is_finite() && (0.0..=1.0).contains(&param)
}

/// 完整 779 客户端包帧（VarInt 包 id + `STREAM_CODEC` 载荷）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeatherFrame {
    pub event: WeatherEvent,
}

impl WeatherFrame {
    /// 构造天气帧。
    #[must_use]
    pub const fn new(event: WeatherEvent) -> Self {
        Self { event }
    }

    /// 编码为完整 779 帧（VarInt 40 + event:u8 + param:f32 BE，共 6 字节）。
    #[must_use]
    pub fn encode(self) -> Vec<u8> {
        let mut out = encode_varint(PACKET_ID_GAME_EVENT);
        out.extend_from_slice(&self.event.encode_payload());
        out
    }

    /// 从完整 779 帧严格解码；包 id / 事件 / 参数非法均返回 `None`。
    #[must_use]
    pub fn decode(raw: &[u8]) -> Option<Self> {
        let (packet_id, consumed) = decode_varint(raw)?;
        if packet_id != PACKET_ID_GAME_EVENT {
            return None;
        }
        let event = WeatherEvent::decode_payload(&raw[consumed..])?;
        Some(Self { event })
    }
}

/// 编码非负 VarInt（Protocol 779 标准）。
#[must_use]
pub fn encode_varint(value: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(5);
    let mut unsigned = value as u32;
    loop {
        let mut byte = (unsigned & 0x7F) as u8;
        unsigned >>= 7;
        if unsigned != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if unsigned == 0 {
            break;
        }
    }
    out
}

/// 严格解码非负 VarInt；拒绝超长、负值与不完整字节，返回 `(值, 消费字节数)`。
#[must_use]
pub fn decode_varint(raw: &[u8]) -> Option<(i32, usize)> {
    let mut result: u32 = 0;
    for (index, &byte) in raw.iter().take(5).enumerate() {
        result |= u32::from(byte & 0x7F) << (7 * index);
        if byte & 0x80 == 0 {
            // 拒绝非最短编码（如 0x80 0x00）。
            if index > 0 && raw[index] == 0 {
                return None;
            }
            return i32::try_from(result).ok().map(|value| (value, index + 1));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weather_frame_roundtrips_all_vanilla_weather_events() {
        let events = [
            WeatherEvent::StartRaining,
            WeatherEvent::StopRaining,
            WeatherEvent::RainLevelChange(0.0),
            WeatherEvent::RainLevelChange(0.01),
            WeatherEvent::RainLevelChange(1.0),
            WeatherEvent::ThunderLevelChange(0.0),
            WeatherEvent::ThunderLevelChange(0.5),
            WeatherEvent::ThunderLevelChange(1.0),
        ];
        for event in events {
            assert_eq!(WeatherEvent::decode_payload(&event.encode_payload()), Some(event));
            let frame = WeatherFrame::new(event);
            let encoded = frame.encode();
            assert_eq!(encoded.len(), 6, "event={event:?}");
            assert_eq!(encoded[0], 40);
            assert_eq!(encoded[1], event.event_id());
            assert_eq!(WeatherFrame::decode(&encoded), Some(frame));
        }
    }

    #[test]
    fn malformed_frames_are_strictly_rejected() {
        let valid = WeatherFrame::new(WeatherEvent::RainLevelChange(0.5)).encode();
        let mut bad_id = valid.clone();
        bad_id[0] = 41;
        assert_eq!(WeatherFrame::decode(&bad_id), None);

        for bad in [
            &Vec::<u8>::new()[..],
            &[0x28][..],
            &[0x28, 0x07, 0x3F][..],
            &[0x28, 0x07, 0x3F, 0x00, 0x00, 0x00, 0x00][..], // 尾随字节
            &[0x28, 0x09, 0x00, 0x00, 0x00, 0x00][..],       // 未知事件 id
            &[0x28, 0x07, 0xFF, 0xFF, 0xFF, 0xFF][..],       // NaN
            &[0x28, 0x07, 0x7F, 0x80, 0x00, 0x00][..],       // +Inf
            &[0x28, 0x07, 0xBF, 0x80, 0x00, 0x00][..],       // -1.0
            &[0x28, 0x07, 0x3F, 0x80, 0x00, 0x01][..],       // 1.0000001 (>1)
            &[0x28, 0x01, 0x00, 0x00, 0x00, 0x01][..],       // START_RAINING 参数非 0
            &[0x28, 0x02, 0x3F, 0x80, 0x00, 0x00][..],       // STOP_RAINING 参数非 0
            &[0x80, 0x00, 0x07, 0x00, 0x00, 0x00, 0x00][..], // 非最短 VarInt
            &[0x80, 0x80, 0x80, 0x80, 0x80][..],             // 超长 VarInt
        ] {
            assert_eq!(WeatherFrame::decode(bad), None, "bad={bad:?}");
        }
    }
}
