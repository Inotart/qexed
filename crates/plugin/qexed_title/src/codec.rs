//! 26.4.1（协议 779）标题相关 5 类客户端包的纯函数编解码。
//!
//! **字节码依据**（`crates/protocol/qexed_protocol_test/headless_client/build/runtime-libs/26.4.1/joined-26.4.1.jar`）：
//!
//! | 包 id | 包名（`GamePacketTypes`） | 真实类名 | `STREAM_CODEC` 载荷 |
//! |---|---|---|---|
//! | 117 | `minecraft:set_title_text` | `net.minecraft.network.protocol.game.ClientboundSetTitleTextPacket` | `ComponentSerialization.TRUSTED_STREAM_CODEC` |
//! | 115 | `minecraft:set_subtitle_text` | `net.minecraft.network.protocol.game.ClientboundSetSubtitleTextPacket` | `ComponentSerialization.TRUSTED_STREAM_CODEC` |
//! | 90 | `minecraft:set_action_bar_text` | `net.minecraft.network.protocol.game.ClientboundSetActionBarTextPacket` | `ComponentSerialization.TRUSTED_STREAM_CODEC` |
//! | 118 | `minecraft:set_titles_animation` | `net.minecraft.network.protocol.game.ClientboundSetTitlesAnimationPacket` | `writeInt(fadeIn) + writeInt(stay) + writeInt(fadeOut)`（3 × i32 BE） |
//! | 15 | `minecraft:clear_titles` | `net.minecraft.network.protocol.game.ClientboundClearTitlesPacket` | `writeBoolean(resetTimes)`（1 字节） |
//!
//! `TRUSTED_STREAM_CODEC = ByteBufCodecs.fromCodecWithRegistriesTrusted(ComponentSerialization.CODEC)`
//! 底层是 `Utf8String.write/read(..., 32767)`：**VarInt 字节长度 + UTF-8 编码的组件 JSON 文本**。
//! `ComponentSerialization.CODEC` 接受 JSON 字符串（纯文本简写）、非空字符串数组或组件对象
//! （`text` / `translate` / `keybind` / `score` / `selector` / `nbt` / `object` / `type`）。
//!
//! 本模块严格拒绝截断、尾随字节、非法/超长 VarInt、越界时长、非规范布尔值与非法组件 JSON。

use serde_json::Value;

/// `ClientboundSetTitleTextPacket` 的 779 包 ident。
pub const PACKET_SET_TITLE_TEXT: &str = "minecraft:set_title_text";
/// `ClientboundSetSubtitleTextPacket` 的 779 包 ident。
pub const PACKET_SET_SUBTITLE_TEXT: &str = "minecraft:set_subtitle_text";
/// `ClientboundSetActionBarTextPacket` 的 779 包 ident。
pub const PACKET_SET_ACTION_BAR_TEXT: &str = "minecraft:set_action_bar_text";
/// `ClientboundSetTitlesAnimationPacket` 的 779 包 ident。
pub const PACKET_SET_TITLES_ANIMATION: &str = "minecraft:set_titles_animation";
/// `ClientboundClearTitlesPacket` 的 779 包 ident。
pub const PACKET_CLEAR_TITLES: &str = "minecraft:clear_titles";

/// `GamePacketTypes.CLIENTBOUND_SET_TITLE_TEXT` 客户端包 id。
pub const PACKET_ID_SET_TITLE_TEXT: i32 = 117;
/// `GamePacketTypes.CLIENTBOUND_SET_SUBTITLE_TEXT` 客户端包 id。
pub const PACKET_ID_SET_SUBTITLE_TEXT: i32 = 115;
/// `GamePacketTypes.CLIENTBOUND_SET_ACTION_BAR_TEXT` 客户端包 id。
pub const PACKET_ID_SET_ACTION_BAR_TEXT: i32 = 90;
/// `GamePacketTypes.CLIENTBOUND_SET_TITLES_ANIMATION` 客户端包 id。
pub const PACKET_ID_SET_TITLES_ANIMATION: i32 = 118;
/// `GamePacketTypes.CLIENTBOUND_CLEAR_TITLES` 客户端包 id。
pub const PACKET_ID_CLEAR_TITLES: i32 = 15;

/// `Utf8String.write/read` 的最大字符数（`ByteBufCodecs.STRING_UTF8 = stringUtf8(32767)`）。
pub const MAX_COMPONENT_CHARS: usize = 32_767;
/// `ByteBufUtil.utf8MaxBytes(32767)`：UTF-8 字节长度上限。
pub const MAX_COMPONENT_UTF8_BYTES: usize = 98_301;
/// 组件 JSON 递归校验的最大深度（防御栈溢出）。
pub const MAX_COMPONENT_DEPTH: usize = 32;

/// 26.4.1 标题系统全部 779 客户端帧（不含玩家名，帧按目标单播/组播）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TitleFrame {
    /// `ClientboundSetTitleTextPacket(Component)`（包 117）。
    SetTitleText {
        /// 原版组件 JSON（字符串、非空字符串数组或组件对象）。
        component: Value,
    },
    /// `ClientboundSetSubtitleTextPacket(Component)`（包 115）。
    SetSubtitleText {
        /// 原版组件 JSON。
        component: Value,
    },
    /// `ClientboundSetActionBarTextPacket(Component)`（包 90）。
    SetActionBarText {
        /// 原版组件 JSON。
        component: Value,
    },
    /// `ClientboundSetTitlesAnimationPacket(fadeIn, stay, fadeOut)`（包 118）。
    SetTitlesAnimation {
        /// 淡入 tick，非负。
        fade_in: i32,
        /// 停留 tick，非负。
        stay: i32,
        /// 淡出 tick，非负。
        fade_out: i32,
    },
    /// `ClientboundClearTitlesPacket(resetTimes)`（包 15）。
    ClearTitles {
        /// 是否同时把时长恢复为 10/70/20（`/title ... reset` 为 `true`）。
        reset_times: bool,
    },
}

impl TitleFrame {
    /// 779 客户端包 id。
    #[must_use]
    pub const fn packet_id(&self) -> i32 {
        match self {
            Self::SetTitleText { .. } => PACKET_ID_SET_TITLE_TEXT,
            Self::SetSubtitleText { .. } => PACKET_ID_SET_SUBTITLE_TEXT,
            Self::SetActionBarText { .. } => PACKET_ID_SET_ACTION_BAR_TEXT,
            Self::SetTitlesAnimation { .. } => PACKET_ID_SET_TITLES_ANIMATION,
            Self::ClearTitles { .. } => PACKET_ID_CLEAR_TITLES,
        }
    }

    /// 779 客户端包 ident。
    #[must_use]
    pub const fn packet_name(&self) -> &'static str {
        match self {
            Self::SetTitleText { .. } => PACKET_SET_TITLE_TEXT,
            Self::SetSubtitleText { .. } => PACKET_SET_SUBTITLE_TEXT,
            Self::SetActionBarText { .. } => PACKET_SET_ACTION_BAR_TEXT,
            Self::SetTitlesAnimation { .. } => PACKET_SET_TITLES_ANIMATION,
            Self::ClearTitles { .. } => PACKET_CLEAR_TITLES,
        }
    }

    /// 按 `STREAM_CODEC` 编码载荷（不含 VarInt 包 id）；非法组件或越界时长返回 `None`。
    #[must_use]
    pub fn encode_payload(&self) -> Option<Vec<u8>> {
        match self {
            Self::SetTitleText { component }
            | Self::SetSubtitleText { component }
            | Self::SetActionBarText { component } => encode_component(component),
            Self::SetTitlesAnimation {
                fade_in,
                stay,
                fade_out,
            } => {
                let total = fade_in
                    .checked_add(*stay)
                    .and_then(|sum| sum.checked_add(*fade_out))?;
                (*fade_in >= 0 && *stay >= 0 && *fade_out >= 0 && total >= 0).then(|| {
                    let mut out = Vec::with_capacity(12);
                    out.extend_from_slice(&fade_in.to_be_bytes());
                    out.extend_from_slice(&stay.to_be_bytes());
                    out.extend_from_slice(&fade_out.to_be_bytes());
                    out
                })
            }
            Self::ClearTitles { reset_times } => Some(vec![u8::from(*reset_times)]),
        }
    }

    /// 严格按 `STREAM_CODEC` 解码载荷（不含包 id）；截断、尾随或非法内容返回 `None`。
    #[must_use]
    pub fn decode_payload(packet_id: i32, payload: &[u8]) -> Option<Self> {
        let (frame, consumed) = Self::decode_payload_with_len(packet_id, payload)?;
        (consumed == payload.len()).then_some(frame)
    }

    fn decode_payload_with_len(packet_id: i32, payload: &[u8]) -> Option<(Self, usize)> {
        match packet_id {
            PACKET_ID_SET_TITLE_TEXT => {
                let mut cursor = 0usize;
                let component = read_component_str(payload, &mut cursor)?;
                let value: Value = serde_json::from_str(&component).ok()?;
                validate_component(&value).then_some((Self::SetTitleText { component: value }, cursor))
            }
            PACKET_ID_SET_SUBTITLE_TEXT => {
                let mut cursor = 0usize;
                let component = read_component_str(payload, &mut cursor)?;
                let value: Value = serde_json::from_str(&component).ok()?;
                validate_component(&value)
                    .then_some((Self::SetSubtitleText { component: value }, cursor))
            }
            PACKET_ID_SET_ACTION_BAR_TEXT => {
                let mut cursor = 0usize;
                let component = read_component_str(payload, &mut cursor)?;
                let value: Value = serde_json::from_str(&component).ok()?;
                validate_component(&value)
                    .then_some((Self::SetActionBarText { component: value }, cursor))
            }
            PACKET_ID_SET_TITLES_ANIMATION => {
                if payload.len() < 12 {
                    return None;
                }
                let fade_in = i32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]);
                let stay = i32::from_be_bytes([payload[4], payload[5], payload[6], payload[7]]);
                let fade_out = i32::from_be_bytes([payload[8], payload[9], payload[10], payload[11]]);
                let total = fade_in.checked_add(stay)?.checked_add(fade_out)?;
                (fade_in >= 0 && stay >= 0 && fade_out >= 0 && total >= 0).then_some((
                    Self::SetTitlesAnimation {
                        fade_in,
                        stay,
                        fade_out,
                    },
                    12,
                ))
            }
            PACKET_ID_CLEAR_TITLES => match payload.first() {
                Some(0) => Some((Self::ClearTitles { reset_times: false }, 1)),
                Some(1) => Some((Self::ClearTitles { reset_times: true }, 1)),
                _ => None,
            },
            _ => None,
        }
    }

    /// 编码为完整 779 帧：`VarInt(packet_id) + STREAM_CODEC 载荷`。
    #[must_use]
    pub fn encode(&self) -> Option<Vec<u8>> {
        let payload = self.encode_payload()?;
        let mut out = Vec::with_capacity(5 + payload.len());
        write_varint(&mut out, self.packet_id());
        out.extend_from_slice(&payload);
        Some(out)
    }

    /// 严格解码完整 779 帧；任何截断、尾随字节或非法字段返回 `None`。
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut cursor = 0usize;
        let packet_id = read_varint(bytes, &mut cursor)?;
        Self::decode_payload(packet_id, &bytes[cursor..])
    }
}

/// 编码任意帧序列为连续 779 字节流（供主会话按目标下发）。
#[must_use]
pub fn encode_frames(frames: &[TitleFrame]) -> Vec<u8> {
    let mut out = Vec::new();
    for frame in frames {
        if let Some(bytes) = frame.encode() {
            out.extend_from_slice(&bytes);
        }
    }
    out
}

/// 严格解码连续 779 帧流；任一帧非法或末尾存在尾随字节返回 `None`。
#[must_use]
pub fn decode_frames(bytes: &[u8]) -> Option<Vec<TitleFrame>> {
    let mut cursor = 0usize;
    let mut frames = Vec::new();
    while cursor < bytes.len() {
        let packet_id = read_varint(bytes, &mut cursor)?;
        let (frame, consumed) = TitleFrame::decode_payload_with_len(packet_id, &bytes[cursor..])?;
        cursor += consumed;
        frames.push(frame);
    }
    Some(frames)
}

/// 构造玩家入服同步帧：动画时长 + 当前仍在显示的标题/副标题（与 `Hud` 字段一致）。
#[must_use]
pub fn join_frames(
    times: (i32, i32, i32),
    title: Option<&Value>,
    subtitle: Option<&Value>,
) -> Vec<TitleFrame> {
    let mut frames = vec![TitleFrame::SetTitlesAnimation {
        fade_in: times.0,
        stay: times.1,
        fade_out: times.2,
    }];
    if let Some(component) = title {
        frames.push(TitleFrame::SetTitleText {
            component: component.clone(),
        });
    }
    if let Some(component) = subtitle {
        frames.push(TitleFrame::SetSubtitleText {
            component: component.clone(),
        });
    }
    frames
}

/// 编码玩家入服同步帧为 779 字节流。
#[must_use]
pub fn encode_join_frames(
    times: (i32, i32, i32),
    title: Option<&Value>,
    subtitle: Option<&Value>,
) -> Vec<u8> {
    encode_frames(&join_frames(times, title, subtitle))
}

/// 校验组件 JSON 是否符合 `ComponentSerialization.CODEC` 的形态与长度约束。
#[must_use]
pub fn validate_component(value: &Value) -> bool {
    validate_component_depth(value, 0)
}

fn validate_component_depth(value: &Value, depth: usize) -> bool {
    if depth > MAX_COMPONENT_DEPTH {
        return false;
    }
    match value {
        Value::String(text) => text.chars().count() <= MAX_COMPONENT_CHARS,
        Value::Array(items) => {
            !items.is_empty()
                && items.iter().all(|item| {
                    matches!(item, Value::String(text) if text.chars().count() <= MAX_COMPONENT_CHARS)
                })
        }
        Value::Object(map) => {
            const CONTENT_KEYS: &[&str] = &[
                "text",
                "translate",
                "keybind",
                "score",
                "selector",
                "nbt",
                "object",
                "type",
            ];
            if !map.keys().any(|key| CONTENT_KEYS.contains(&key.as_str())) {
                return false;
            }
            if let Some(extra) = map.get("extra")
                && let Value::Array(children) = extra
                && !children.iter().all(|child| validate_component_depth(child, depth + 1))
            {
                return false;
            }
            if let Some(with) = map.get("with")
                && let Value::Object(args) = with
                && !args
                    .values()
                    .all(|arg| validate_component_depth(arg, depth + 1))
            {
                return false;
            }
            true
        }
        Value::Number(_) | Value::Bool(_) | Value::Null => false,
    }
}

/// 按 `Utf8String.write(buf, json, 32767)` 编码组件 JSON。
fn encode_component(value: &Value) -> Option<Vec<u8>> {
    if !validate_component(value) {
        return None;
    }
    let json = serde_json::to_string(value).ok()?;
    if json.chars().count() > MAX_COMPONENT_CHARS || json.len() > MAX_COMPONENT_UTF8_BYTES {
        return None;
    }
    let mut out = Vec::with_capacity(5 + json.len());
    write_varint(&mut out, json.len() as i32);
    out.extend_from_slice(json.as_bytes());
    Some(out)
}

fn read_component_str(bytes: &[u8], cursor: &mut usize) -> Option<String> {
    let length = read_varint(bytes, cursor)?;
    if length < 0 || (length as usize) > MAX_COMPONENT_UTF8_BYTES {
        return None;
    }
    let len = length as usize;
    let end = cursor.checked_add(len)?;
    let raw = bytes.get(*cursor..end)?;
    *cursor = end;
    let text = std::str::from_utf8(raw).ok()?;
    if text.chars().count() > MAX_COMPONENT_CHARS {
        return None;
    }
    Some(text.to_string())
}

/// 写入 Minecraft VarInt（i32 的 5 字节 LEB128 上限）。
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

/// 读取 Minecraft VarInt；截断或超过 5 字节返回 `None`。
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[test]
    fn five_packet_ids_and_payloads_match_26_4_1_bytecode() {
        assert_eq!(
            TitleFrame::SetTitleText {
                component: json!("Hello"),
            }
            .encode(),
            Some(vec![0x75, 0x07, b'"', b'H', b'e', b'l', b'l', b'o', b'"'])
        );
        assert_eq!(PACKET_ID_SET_TITLE_TEXT, 117);
        assert_eq!(PACKET_ID_SET_SUBTITLE_TEXT, 115);
        assert_eq!(PACKET_ID_SET_ACTION_BAR_TEXT, 90);
        assert_eq!(PACKET_ID_SET_TITLES_ANIMATION, 118);
        assert_eq!(PACKET_ID_CLEAR_TITLES, 15);

        let anim = TitleFrame::SetTitlesAnimation {
            fade_in: 10,
            stay: 70,
            fade_out: 20,
        };
        assert_eq!(hex(&anim.encode().unwrap()), "760000000a0000004600000014");
        assert_eq!(TitleFrame::decode(&anim.encode().unwrap()), Some(anim));

        let clear = TitleFrame::ClearTitles { reset_times: true };
        assert_eq!(clear.encode(), Some(vec![0x0f, 0x01]));
        assert_eq!(TitleFrame::decode(&[0x0f, 0x00]), Some(TitleFrame::ClearTitles { reset_times: false }));
    }

    #[test]
    fn all_component_forms_roundtrip() {
        for component in [
            json!("Hello 世界"),
            json!({"text": "Hello", "color": "red", "bold": true}),
            json!(["Line 1", "Line 2"]),
            json!({"type": "translatable", "translate": "chat.type.text", "with": [{"text": "Alex"}]}),
        ] {
            for make_frame in [
                |c| TitleFrame::SetTitleText { component: c } as TitleFrame,
                |c| TitleFrame::SetSubtitleText { component: c },
                |c| TitleFrame::SetActionBarText { component: c },
            ] {
                let frame = make_frame(component.clone());
                assert_eq!(TitleFrame::decode(&frame.encode().unwrap()), Some(frame));
            }
        }
    }

    #[test]
    fn rejects_malformed_frames() {
        // 截断、尾随字节
        let frame = TitleFrame::SetTitleText {
            component: json!("Hi"),
        }
        .encode()
        .unwrap();
        for cut in 0..frame.len() {
            assert_eq!(TitleFrame::decode(&frame[..cut]), None, "cut={cut}");
        }
        let mut trailing = frame.clone();
        trailing.push(0);
        assert_eq!(TitleFrame::decode(&trailing), None);

        // 非法 VarInt（第 5 字节 > 0x0f）与未知包 id
        assert_eq!(TitleFrame::decode(&[0x80, 0x80, 0x80, 0x80, 0x10]), None);
        assert_eq!(TitleFrame::decode(&[0x7f, 0x00]), None);

        // 越界时长与非法布尔
        assert_eq!(
            TitleFrame::SetTitlesAnimation {
                fade_in: -1,
                stay: 70,
                fade_out: 20,
            }
            .encode(),
            None
        );
        assert_eq!(
            TitleFrame::SetTitlesAnimation {
                fade_in: i32::MAX,
                stay: 1,
                fade_out: 0,
            }
            .encode(),
            None
        );
        assert_eq!(TitleFrame::decode(&[0x0f, 0x02]), None);
        assert_eq!(TitleFrame::decode(&[0x0f]), None);

        // 非法组件 JSON
        for bad in [json!(123), json!(null), json!(true), json!([]), json!({})] {
            assert!(!validate_component(&bad));
            assert_eq!(
                TitleFrame::SetTitleText {
                    component: bad,
                }
                .encode(),
                None
            );
        }
    }

    #[test]
    fn encode_decode_frames_and_join_frames() {
        let frames = vec![
            TitleFrame::SetTitlesAnimation {
                fade_in: 10,
                stay: 70,
                fade_out: 20,
            },
            TitleFrame::SetTitleText {
                component: json!({"text": "Title"}),
            },
            TitleFrame::SetSubtitleText {
                component: json!("Subtitle"),
            },
        ];
        let bytes = encode_frames(&frames);
        assert_eq!(decode_frames(&bytes), Some(frames.clone()));
        assert_eq!(decode_frames(&bytes[..bytes.len() - 1]), None);
        assert_eq!(
            encode_join_frames((10, 70, 20), Some(&json!("T")), Some(&json!("S"))),
            encode_frames(&[
                TitleFrame::SetTitlesAnimation {
                    fade_in: 10,
                    stay: 70,
                    fade_out: 20,
                },
                TitleFrame::SetTitleText {
                    component: json!("T"),
                },
                TitleFrame::SetSubtitleText {
                    component: json!("S"),
                },
            ])
        );
        assert_eq!(
            join_frames((10, 70, 20), None, None),
            vec![TitleFrame::SetTitlesAnimation {
                fade_in: 10,
                stay: 70,
                fade_out: 20,
            }]
        );
    }
}
