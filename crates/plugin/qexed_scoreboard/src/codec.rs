//! 26.4.1（协议 779）计分板客户端帧的纯函数编解码。
//!
//! 编码依据（`javap -c -p -cp .../joined-26.4.1.jar` 实机核对）：
//! - `ClientboundSetObjectivePacket.STREAM_CODEC`：`writeUtf(objectiveName)` + `writeByte(method)`；
//!   `method == 0 (METHOD_ADD) || 2 (METHOD_CHANGE)` 时继续写
//!   `ComponentSerialization.TRUSTED_STREAM_CODEC` + `writeEnum(RenderType)`（VarInt ordinal）
//!   + `NumberFormatTypes.OPTIONAL_STREAM_CODEC`（无格式写单字节 `0`）；
//! - `ClientboundSetDisplayObjectivePacket.STREAM_CODEC`：
//!   `writeById(DisplaySlot::BY_ID)`（VarInt 0..=18）+ `writeUtf(objectiveName)`（空串清槽）；
//! - `ClientboundSetScorePacket.STREAM_CODEC`：
//!   `STRING_UTF8(owner)` + `STRING_UTF8(objectiveName)` + `VAR_INT(score)`
//!   + `ComponentSerialization.TRUSTED_OPTIONAL_STREAM_CODEC` + `OPTIONAL_STREAM_CODEC(numberFormat)`；
//! - `ClientboundResetScorePacket.STREAM_CODEC`：
//!   `writeUtf(owner)` + `writeNullable(STRING_UTF8, objectiveName)`。
//!
//! 文本组件采用 `Component.literal(text)` 的匿名根 `TAG_String` NBT 编码
//! （`0x08 + u16 BE 长度 + UTF-8`），与 `qexed_play_world::codec::component_literal` 一致；
//! 本 crate 不编码富文本样式（见 `render::sanitize_rich_text` 的安全降级）。
//!
//! 帧 id 来自仓库 `crates/protocol/qexed_protocol_test/tests/data/779/map_GameProtocols_CLIENTBOUND_TEMPLATE.tsv`，
//! 与 26.4.1 `GamePacketTypes` 客户端注册顺序一致。所有编码器返回**不含 packet id 的载荷**，
//! 需由宿主 `qexed_play_world::codec` 前置 VarInt 帧 id 后下发（见 [`frame`]）。

use crate::model::{DisplaySlot, Objective, ObjectiveMethod, RenderType};

/// 779 Play Clientbound `minecraft:set_objective` 帧 id。
pub const PACKET_SET_OBJECTIVE: i32 = 109;
/// 779 Play Clientbound `minecraft:set_display_objective` 帧 id。
pub const PACKET_SET_DISPLAY_OBJECTIVE: i32 = 101;
/// 779 Play Clientbound `minecraft:set_score` 帧 id。
pub const PACKET_SET_SCORE: i32 = 113;
/// 779 Play Clientbound `minecraft:reset_score` 帧 id。
pub const PACKET_RESET_SCORE: i32 = 81;

/// `FriendlyByteBuf.writeUtf` 默认最大 UTF-16 字符数；3 字节 UTF-8 上界。
const MAX_UTF16_CHARS: usize = 32767;
const MAX_UTF8_BYTES: usize = MAX_UTF16_CHARS * 3;

/// VarInt（LEB128）编码，最多 5 字节。
pub fn write_varint(out: &mut Vec<u8>, value: i32) {
    let mut rest = value as u32;
    loop {
        let mut byte = (rest & 0x7f) as u8;
        rest >>= 7;
        if rest != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if rest == 0 {
            break;
        }
    }
}

/// VarInt（LEB128）解码；拒绝超过 5 字节与高位脏位。
#[must_use]
pub fn read_varint(bytes: &[u8], pos: &mut usize) -> Option<i32> {
    let mut result: u32 = 0;
    for shift in (0..35).step_by(7) {
        let byte = *bytes.get(*pos)?;
        *pos += 1;
        result |= u32::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(result as i32);
        }
    }
    None
}

/// `FriendlyByteBuf.writeUtf`：VarInt 字节长度 + UTF-8 内容；超长安全截断。
pub fn write_utf(out: &mut Vec<u8>, text: &str) {
    let mut safe = text;
    if safe.encode_utf16().count() > MAX_UTF16_CHARS {
        let mut end = safe.len().min(MAX_UTF8_BYTES);
        while !safe.is_char_boundary(end) {
            end -= 1;
        }
        safe = &safe[..end];
    }
    write_varint(out, safe.len() as i32);
    out.extend_from_slice(safe.as_bytes());
}

/// `FriendlyByteBuf.readUtf` 等价解码；拒绝越界长度、非法 UTF-8。
#[must_use]
pub fn read_utf(bytes: &[u8], pos: &mut usize) -> Option<String> {
    let len = usize::try_from(read_varint(bytes, pos)?).ok()?;
    if len > MAX_UTF8_BYTES {
        return None;
    }
    let end = pos.checked_add(len)?;
    let slice = bytes.get(*pos..end)?;
    let text = std::str::from_utf8(slice).ok()?;
    *pos = end;
    Some(text.to_string())
}

/// `Component.literal(text)` 网络 NBT：匿名根 `TAG_String`。
#[must_use]
pub fn component_literal(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let len = u16::try_from(bytes.len()).unwrap_or(u16::MAX);
    let mut out = Vec::with_capacity(3 + usize::from(len));
    out.push(0x08); // TAG_String
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&bytes[..usize::from(len)]);
    out
}

/// 解码匿名根 `TAG_String` 文本组件。
#[must_use]
pub fn decode_component_literal(bytes: &[u8], pos: &mut usize) -> Option<String> {
    if *bytes.get(*pos)? != 0x08 {
        return None;
    }
    *pos += 1;
    let hi = pos.checked_add(1)?;
    let len = usize::from(u16::from_be_bytes([*bytes.get(*pos)?, *bytes.get(hi)?]));
    *pos = hi + 1;
    let end = pos.checked_add(len)?;
    let text = std::str::from_utf8(bytes.get(*pos..end)?).ok()?;
    *pos = end;
    Some(text.to_string())
}

/// `ClientboundSetObjectivePacket` 载荷（`method` 为 Add/Change 时写显示名、渲染类型与空 numberFormat）。
#[must_use]
pub fn set_objective(objective: &Objective, method: ObjectiveMethod) -> Vec<u8> {
    let mut out = Vec::new();
    write_utf(&mut out, &objective.name);
    out.push(method.id());
    if matches!(method, ObjectiveMethod::Add | ObjectiveMethod::Change) {
        out.extend_from_slice(&component_literal(&objective.display_name));
        write_varint(&mut out, objective.render_type.id());
        out.push(0); // Optional<NumberFormat> = empty
    }
    out
}

/// `ClientboundSetObjectivePacket(method = REMOVE)`：删除目标 objective。
#[must_use]
pub fn clear_objective(objective_name: &str) -> Vec<u8> {
    let mut out = Vec::new();
    write_utf(&mut out, objective_name);
    out.push(ObjectiveMethod::Remove.id());
    out
}

/// `ClientboundSetDisplayObjectivePacket` 载荷；`objective_name` 为空串即清空该显示槽。
#[must_use]
pub fn set_display_objective(slot: DisplaySlot, objective_name: &str) -> Vec<u8> {
    let mut out = Vec::new();
    write_varint(&mut out, slot.id());
    write_utf(&mut out, objective_name);
    out
}

/// `ClientboundSetScorePacket` 载荷；`display` 为行文本组件（覆盖 owner 文本），numberFormat 恒空。
#[must_use]
pub fn set_score(
    owner: &str,
    objective_name: &str,
    score: i32,
    display: Option<&str>,
) -> Vec<u8> {
    let mut out = Vec::new();
    write_utf(&mut out, owner);
    write_utf(&mut out, objective_name);
    write_varint(&mut out, score);
    match display {
        Some(text) => {
            out.push(1);
            out.extend_from_slice(&component_literal(text));
        }
        None => out.push(0),
    }
    out.push(0); // Optional<NumberFormat> = empty
    out
}

/// `ClientboundResetScorePacket` 载荷；`objective_name = None` 时清空该 owner 全部 objective 分数。
#[must_use]
pub fn reset_score(owner: &str, objective_name: Option<&str>) -> Vec<u8> {
    let mut out = Vec::new();
    write_utf(&mut out, owner);
    match objective_name {
        Some(name) => {
            out.push(1);
            write_utf(&mut out, name);
        }
        None => out.push(0),
    }
    out
}

/// 前置 779 VarInt 帧 id，生成完整出站帧（载荷 + 帧 id 分离便于宿主 `codec.rs` 复用）。
#[must_use]
pub fn frame(packet_id: i32, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(5 + payload.len());
    write_varint(&mut out, packet_id);
    out.extend_from_slice(payload);
    out
}

/// `ClientboundSetObjectivePacket` 解码结果（字节级校验用）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedSetObjective {
    pub objective_name: String,
    pub method: u8,
    pub display_name: Option<String>,
    pub render_type: Option<i32>,
    pub number_format_present: bool,
}

/// 解码并严格校验 `set_objective` / `clear_objective` 载荷（不允许尾随字节）。
#[must_use]
pub fn decode_set_objective(bytes: &[u8]) -> Option<DecodedSetObjective> {
    let mut pos = 0;
    let objective_name = read_utf(bytes, &mut pos)?;
    let method = *bytes.get(pos)?;
    pos += 1;
    if method > 2 {
        return None;
    }
    let (display_name, render_type, number_format_present) = if matches!(method, 0 | 2) {
        let display = decode_component_literal(bytes, &mut pos)?;
        let render = read_varint(bytes, &mut pos)?;
        let format_flag = *bytes.get(pos)?;
        pos += 1;
        (Some(display), Some(render), format_flag == 1)
    } else {
        (None, None, false)
    };
    (pos == bytes.len()).then_some(DecodedSetObjective {
        objective_name,
        method,
        display_name,
        render_type,
        number_format_present,
    })
}

/// `ClientboundSetDisplayObjectivePacket` 解码结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedSetDisplayObjective {
    pub slot_id: i32,
    pub objective_name: String,
}

/// 解码并严格校验 `set_display_objective` 载荷。
#[must_use]
pub fn decode_set_display_objective(bytes: &[u8]) -> Option<DecodedSetDisplayObjective> {
    let mut pos = 0;
    let slot_id = read_varint(bytes, &mut pos)?;
    if !(0..=18).contains(&slot_id) {
        return None;
    }
    let objective_name = read_utf(bytes, &mut pos)?;
    (pos == bytes.len()).then_some(DecodedSetDisplayObjective {
        slot_id,
        objective_name,
    })
}

/// `ClientboundSetScorePacket` 解码结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedSetScore {
    pub owner: String,
    pub objective_name: String,
    pub score: i32,
    pub display: Option<String>,
    pub number_format_present: bool,
}

/// 解码并严格校验 `set_score` 载荷。
#[must_use]
pub fn decode_set_score(bytes: &[u8]) -> Option<DecodedSetScore> {
    let mut pos = 0;
    let owner = read_utf(bytes, &mut pos)?;
    let objective_name = read_utf(bytes, &mut pos)?;
    let score = read_varint(bytes, &mut pos)?;
    let display_flag = *bytes.get(pos)?;
    pos += 1;
    let display = match display_flag {
        0 => None,
        1 => Some(decode_component_literal(bytes, &mut pos)?),
        _ => return None,
    };
    let format_flag = *bytes.get(pos)?;
    pos += 1;
    (pos == bytes.len() && format_flag <= 1).then_some(DecodedSetScore {
        owner,
        objective_name,
        score,
        display,
        number_format_present: format_flag == 1,
    })
}

/// `ClientboundResetScorePacket` 解码结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedResetScore {
    pub owner: String,
    pub objective_name: Option<String>,
}

/// 解码并严格校验 `reset_score` 载荷。
#[must_use]
pub fn decode_reset_score(bytes: &[u8]) -> Option<DecodedResetScore> {
    let mut pos = 0;
    let owner = read_utf(bytes, &mut pos)?;
    let objective_name = match *bytes.get(pos)? {
        0 => {
            pos += 1;
            None
        }
        1 => {
            pos += 1;
            Some(read_utf(bytes, &mut pos)?)
        }
        _ => return None,
    };
    (pos == bytes.len()).then_some(DecodedResetScore {
        owner,
        objective_name,
    })
}

/// 将渲染类型映射回枚举（解码测试用）。
#[must_use]
pub fn render_type_from_id(id: i32) -> Option<RenderType> {
    match id {
        0 => Some(RenderType::Integer),
        1 => Some(RenderType::Hearts),
        _ => None,
    }
}
