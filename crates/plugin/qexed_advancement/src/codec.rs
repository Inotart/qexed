//! 26.4.1（协议 779）成就三类包的纯函数编解码，严格对齐官方字节码：
//!
//! `ClientboundUpdateAdvancementsPacket.STREAM_CODEC`（包 ID 134）：
//! `bool reset`, `List<PositionedAdvancement> added`, `Set<Identifier> removed`,
//! `Map<Identifier, AdvancementProgress> progress`, `bool showAdvancements`。
//!
//! `PositionedAdvancement` = `AdvancementHolder(id, Advancement)`, `f32 x`, `f32 y`。
//! `Advancement` 网络流 = `Option<Identifier> parent`, `Option<DisplayInfo> display`,
//! `AdvancementRequirements (List<List<String>>)`, `bool sendsTelemetryEvent`。
//! `DisplayInfo.serializeToNetwork` = `NBT TAG_String title`, `NBT TAG_String description`,
//! `ItemStackTemplate(item VarInt, count VarInt, DataComponentPatch)`, `AdvancementType VarInt`,
//! `i32 flags (1=background, 2=showToast, 4=hidden)`, `Option<Identifier> background`。
//! `AdvancementProgress` = `Map<String, CriterionProgress>`，`CriterionProgress` =
//! `Optional<Instant>`（`bool` + 8 字节大端 epoch millis）。
//!
//! `ClientboundSelectAdvancementsTabPacket`（包 ID 88）= `Option<Identifier> tab`。
//! `ServerboundSeenAdvancementsPacket`（包 ID 51）= `VarInt action`
//! （0=OPENED_TAB + Identifier，1=CLOSED_SCREEN 无附加字段）。
//!
//! 严格拒绝截断、尾随字节、非法 VarInt、越界/非法 ID、非法枚举与超长集合。

use std::collections::BTreeMap;
use std::fmt;

use crate::model::{Advancement, DisplayInfo, Frame, IconTemplate, Rewards};
use crate::parse::is_valid_resource_location;
use crate::static_table::{decode_hex_patch, vanilla_item_id, vanilla_item_name};

/// 客户端更新成就包 ID（779）。
pub const PACKET_CLIENTBOUND_UPDATE_ADVANCEMENTS: i32 = 134;
/// 客户端选择成就标签包 ID（779）。
pub const PACKET_CLIENTBOUND_SELECT_ADVANCEMENTS_TAB: i32 = 88;
/// 服务端已查看成就包 ID（779）。
pub const PACKET_SERVERBOUND_SEEN_ADVANCEMENTS: i32 = 51;

/// 官方 `ByteBufCodecs.MAX_INITIAL_COLLECTION_SIZE`。
pub const MAX_COLLECTION_SIZE: usize = 65536;
/// 官方 `FriendlyByteBuf.MAX_STRING_LENGTH`。
pub const MAX_STRING_LENGTH: usize = 32767;
/// 单帧上限（防御性限制；官方集合/字符串限制仍逐字段生效）。
pub const MAX_FRAME_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodecError {
    Truncated,
    TrailingBytes(usize),
    InvalidVarInt,
    InvalidBool(u8),
    InvalidUtf8,
    InvalidResourceLocation(String),
    InvalidNbt(String),
    InvalidEnum(String),
    OutOfBounds(String),
    LimitExceeded(String),
}

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => write!(f, "truncated advancement frame"),
            Self::TrailingBytes(n) => write!(f, "{n} trailing bytes in advancement frame"),
            Self::InvalidVarInt => write!(f, "invalid VarInt"),
            Self::InvalidBool(b) => write!(f, "invalid boolean byte {b}"),
            Self::InvalidUtf8 => write!(f, "invalid UTF-8 string"),
            Self::InvalidResourceLocation(s) => write!(f, "invalid resource location `{s}`"),
            Self::InvalidNbt(reason) => write!(f, "invalid component NBT: {reason}"),
            Self::InvalidEnum(reason) => write!(f, "invalid enum value: {reason}"),
            Self::OutOfBounds(reason) => write!(f, "out of bounds: {reason}"),
            Self::LimitExceeded(reason) => write!(f, "limit exceeded: {reason}"),
        }
    }
}

impl std::error::Error for CodecError {}

/// 图标模板在线格式：`ItemStackTemplate.STREAM_CODEC`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkIcon {
    /// 26.4.1 物品注册表数字 ID（VarInt）。
    pub item_id: u32,
    /// 堆叠数量 1..=99。
    pub count: u32,
    /// `DataComponentPatch.STREAM_CODEC` 原始字节（含 set_count/remove_count 前缀）。
    pub patch: Vec<u8>,
}

impl NetworkIcon {
    /// 无组件补丁的图标模板。
    #[must_use]
    pub fn simple(item_id: u32, count: u32) -> Self {
        Self { item_id, count: count.clamp(1, 99), patch: vec![0, 0] }
    }

    /// 从官方十六进制补丁构造。
    pub fn with_patch_hex(item_id: u32, count: u32, patch_hex: &str) -> Option<Self> {
        let patch = decode_hex_patch(patch_hex)?;
        if patch.len() < 2 {
            return None;
        }
        Some(Self { item_id, count: count.clamp(1, 99), patch })
    }

    /// 补丁十六进制串。
    #[must_use]
    pub fn patch_hex(&self) -> String {
        let mut s = String::with_capacity(self.patch.len() * 2);
        for byte in &self.patch {
            s.push_str(&format!("{byte:02x}"));
        }
        s
    }

    /// 还原为 `IconTemplate`（已知 26.4.1 物品 ID 时）。
    #[must_use]
    pub fn to_icon_template(&self) -> IconTemplate {
        IconTemplate {
            id: vanilla_item_name(self.item_id).unwrap_or("minecraft:air").to_string(),
            count: self.count,
            components: None,
            patch_hex: (self.patch != [0, 0]).then(|| self.patch_hex()),
        }
    }
}

/// `DisplayInfo` 线格式视图。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkDisplay {
    pub title: String,
    pub description: String,
    pub icon: NetworkIcon,
    pub frame: Frame,
    pub flags: u32,
    pub background: Option<String>,
}

impl NetworkDisplay {
    /// 从领域模型构造（使用编译期 26.4.1 物品 ID / 组件补丁表）。
    pub fn from_display(display: &DisplayInfo) -> Result<Self, CodecError> {
        let item_id = vanilla_item_id(&display.icon.id).ok_or_else(|| {
            CodecError::OutOfBounds(format!("unknown 26.4.1 item id `{}`", display.icon.id))
        })?;
        let icon = match &display.icon.patch_hex {
            Some(hex) => NetworkIcon::with_patch_hex(item_id, display.icon.count, hex)
                .ok_or_else(|| CodecError::InvalidNbt("bad icon patch hex".into()))?,
            None => NetworkIcon::simple(item_id, display.icon.count),
        };
        let flags = u32::from(display.background.is_some())
            | (u32::from(display.show_toast) << 1)
            | (u32::from(display.hidden) << 2);
        Ok(Self {
            title: display.title.clone(),
            description: display.description.clone(),
            icon,
            frame: display.frame,
            flags,
            background: display.background.clone(),
        })
    }

    /// 还原为领域模型（注意：官方 `fromNetwork` 固定 `announceToChat=false`）。
    #[must_use]
    pub fn to_display(&self) -> DisplayInfo {
        DisplayInfo {
            icon: self.icon.to_icon_template(),
            title: self.title.clone(),
            description: self.description.clone(),
            frame: self.frame,
            background: self.background.clone(),
            show_toast: self.flags & 2 != 0,
            announce_to_chat: false,
            hidden: self.flags & 4 != 0,
        }
    }
}

/// 单条 `AdvancementHolder` 网络数据。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdvancementData {
    pub parent: Option<String>,
    pub display: Option<NetworkDisplay>,
    pub requirements: Vec<Vec<String>>,
    pub sends_telemetry_event: bool,
}

/// `PositionedAdvancement`。
#[derive(Debug, Clone, PartialEq)]
pub struct PositionedAdvancement {
    pub id: String,
    pub advancement: AdvancementData,
    pub x: f32,
    pub y: f32,
}

impl PositionedAdvancement {
    /// 从领域模型构造；`x`/`y` 为成就树节点坐标（由宿主布局计算）。
    pub fn from_advancement(adv: &Advancement, x: f32, y: f32) -> Result<Self, CodecError> {
        Ok(Self {
            id: adv.id.clone(),
            advancement: AdvancementData {
                parent: adv.parent.clone(),
                display: adv.display.as_ref().map(NetworkDisplay::from_display).transpose()?,
                requirements: adv.requirements.clone(),
                sends_telemetry_event: adv.sends_telemetry_event,
            },
            x,
            y,
        })
    }

    /// 还原领域模型（criteria/rewards 需要由静态/动态层补全）。
    #[must_use]
    pub fn to_advancement(&self) -> Advancement {
        Advancement {
            id: self.id.clone(),
            parent: self.advancement.parent.clone(),
            children: Vec::new(),
            display: self.advancement.display.as_ref().map(NetworkDisplay::to_display),
            criteria: BTreeMap::new(),
            requirements: self.advancement.requirements.clone(),
            rewards: Rewards::default(),
            groups: Vec::new(),
            sends_telemetry_event: self.advancement.sends_telemetry_event,
        }
    }
}

/// `AdvancementProgress` 线格式（criterion → 完成毫秒时间戳，`None` 表示未完成）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AdvancementProgress {
    pub criteria: BTreeMap<String, Option<i64>>,
}

impl AdvancementProgress {
    /// 按需求组判断是否全部满足。
    #[must_use]
    pub fn is_done(&self, requirements: &[Vec<String>]) -> bool {
        !requirements.is_empty()
            && requirements.iter().all(|group| {
                group.iter().any(|name| self.criteria.get(name).is_some_and(Option::is_some))
            })
    }
}

/// `ClientboundUpdateAdvancementsPacket` 主体。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UpdateAdvancements {
    pub reset: bool,
    pub added: Vec<PositionedAdvancement>,
    pub removed: Vec<String>,
    pub progress: BTreeMap<String, AdvancementProgress>,
    pub show_advancements: bool,
}

impl UpdateAdvancements {
    /// 重置并发送全量成就（登录/重载）。
    #[must_use]
    pub fn full(added: Vec<PositionedAdvancement>, progress: BTreeMap<String, AdvancementProgress>) -> Self {
        Self { reset: true, added, removed: Vec::new(), progress, show_advancements: true }
    }

    /// 增量进度更新。
    #[must_use]
    pub fn progress(id: impl Into<String>, criterion: impl Into<String>, obtained_millis: Option<i64>) -> Self {
        let mut criteria = BTreeMap::new();
        criteria.insert(criterion.into(), obtained_millis);
        let mut progress = BTreeMap::new();
        progress.insert(id.into(), AdvancementProgress { criteria });
        Self { reset: false, added: Vec::new(), removed: Vec::new(), progress, show_advancements: false }
    }

    /// 移除成就。
    #[must_use]
    pub fn remove(ids: Vec<String>) -> Self {
        Self { reset: false, added: Vec::new(), removed: ids, progress: BTreeMap::new(), show_advancements: false }
    }
}

/// `ClientboundSelectAdvancementsTabPacket`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectAdvancementsTab {
    Tab(String),
    None,
}

/// `ServerboundSeenAdvancementsPacket`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeenAdvancements {
    OpenedTab(String),
    ClosedScreen,
}

// ---------- 基础原语 ----------

pub fn write_varint(out: &mut Vec<u8>, value: i32) {
    let mut v = value as u32;
    loop {
        let mut byte = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if v == 0 {
            break;
        }
    }
}

pub fn read_varint(input: &mut &[u8]) -> Result<i32, CodecError> {
    let mut result: u32 = 0;
    for i in 0..5 {
        let byte = *input.first().ok_or(CodecError::Truncated)?;
        *input = &input[1..];
        result |= u32::from(byte & 0x7f) << (7 * i);
        if byte & 0x80 == 0 {
            return Ok(result as i32);
        }
    }
    Err(CodecError::InvalidVarInt)
}

fn write_bool(out: &mut Vec<u8>, value: bool) {
    out.push(u8::from(value));
}

fn read_bool(input: &mut &[u8]) -> Result<bool, CodecError> {
    match *input.first().ok_or(CodecError::Truncated)? {
        0 => {
            *input = &input[1..];
            Ok(false)
        }
        1 => {
            *input = &input[1..];
            Ok(true)
        }
        other => Err(CodecError::InvalidBool(other)),
    }
}

fn write_u16_be(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn read_u16_be(input: &mut &[u8]) -> Result<u16, CodecError> {
    if input.len() < 2 {
        return Err(CodecError::Truncated);
    }
    let value = u16::from_be_bytes([input[0], input[1]]);
    *input = &input[2..];
    Ok(value)
}

fn write_i32_be(out: &mut Vec<u8>, value: i32) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn read_i32_be(input: &mut &[u8]) -> Result<i32, CodecError> {
    if input.len() < 4 {
        return Err(CodecError::Truncated);
    }
    let value = i32::from_be_bytes([input[0], input[1], input[2], input[3]]);
    *input = &input[4..];
    Ok(value)
}

fn write_i64_be(out: &mut Vec<u8>, value: i64) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn read_i64_be(input: &mut &[u8]) -> Result<i64, CodecError> {
    if input.len() < 8 {
        return Err(CodecError::Truncated);
    }
    let mut bytes = [0u8; 8];
    bytes.copy_from_slice(&input[..8]);
    *input = &input[8..];
    Ok(i64::from_be_bytes(bytes))
}

fn write_f32_be(out: &mut Vec<u8>, value: f32) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn read_f32_be(input: &mut &[u8]) -> Result<f32, CodecError> {
    if input.len() < 4 {
        return Err(CodecError::Truncated);
    }
    let value = f32::from_be_bytes([input[0], input[1], input[2], input[3]]);
    *input = &input[4..];
    Ok(value)
}

fn write_utf8(out: &mut Vec<u8>, value: &str) -> Result<(), CodecError> {
    let bytes = value.as_bytes();
    if bytes.len() > MAX_STRING_LENGTH * 3 || value.chars().count() > MAX_STRING_LENGTH {
        return Err(CodecError::LimitExceeded("string exceeds 32767 chars".into()));
    }
    write_varint(out, bytes.len() as i32);
    out.extend_from_slice(bytes);
    Ok(())
}

fn read_utf8(input: &mut &[u8]) -> Result<String, CodecError> {
    let len = usize::try_from(read_varint(input)?)
        .map_err(|_| CodecError::OutOfBounds("negative string length".into()))?;
    if len > MAX_STRING_LENGTH * 3 {
        return Err(CodecError::LimitExceeded("string byte length exceeds 98301".into()));
    }
    if input.len() < len {
        return Err(CodecError::Truncated);
    }
    let text = std::str::from_utf8(&input[..len]).map_err(|_| CodecError::InvalidUtf8)?;
    if text.chars().count() > MAX_STRING_LENGTH {
        return Err(CodecError::LimitExceeded("string exceeds 32767 chars".into()));
    }
    *input = &input[len..];
    Ok(text.to_string())
}

fn write_identifier(out: &mut Vec<u8>, value: &str) -> Result<(), CodecError> {
    if !is_valid_resource_location(value) || value.len() > MAX_STRING_LENGTH {
        return Err(CodecError::InvalidResourceLocation(value.to_string()));
    }
    write_utf8(out, value)
}

fn read_identifier(input: &mut &[u8]) -> Result<String, CodecError> {
    let value = read_utf8(input)?;
    if !is_valid_resource_location(&value) {
        return Err(CodecError::InvalidResourceLocation(value));
    }
    Ok(value)
}

/// NBT `TAG_String`（`NbtIo.writeAnyTag`：type=8 + `DataOutput.writeUTF` 长度前缀值），
/// 对应 `ComponentSerialization.TRUSTED_STREAM_CODEC`。
fn write_nbt_string(out: &mut Vec<u8>, value: &str) -> Result<(), CodecError> {
    out.push(8);
    let bytes = value.as_bytes();
    if bytes.len() > MAX_STRING_LENGTH * 3 {
        return Err(CodecError::LimitExceeded("NBT component string too long".into()));
    }
    write_u16_be(out, u16::try_from(bytes.len()).map_err(|_| CodecError::LimitExceeded("NBT string length".into()))?);
    out.extend_from_slice(bytes);
    Ok(())
}

fn read_nbt_string(input: &mut &[u8]) -> Result<String, CodecError> {
    let tag = *input.first().ok_or(CodecError::Truncated)?;
    *input = &input[1..];
    if tag != 8 {
        return Err(CodecError::InvalidNbt(format!("expected TAG_String(8), got {tag}")));
    }
    let value_len = read_u16_be(input)? as usize;
    if input.len() < value_len {
        return Err(CodecError::Truncated);
    }
    let text = std::str::from_utf8(&input[..value_len]).map_err(|_| CodecError::InvalidUtf8)?;
    *input = &input[value_len..];
    Ok(text.to_string())
}

fn read_count(input: &mut &[u8], what: &str) -> Result<usize, CodecError> {
    let raw = read_varint(input)?;
    if raw < 0 {
        return Err(CodecError::OutOfBounds(format!("negative {what} count")));
    }
    let count = raw as usize;
    if count > MAX_COLLECTION_SIZE {
        return Err(CodecError::LimitExceeded(format!("{what} count {count} exceeds 65536")));
    }
    Ok(count)
}

fn finish(input: &[u8]) -> Result<(), CodecError> {
    if input.is_empty() {
        Ok(())
    } else {
        Err(CodecError::TrailingBytes(input.len()))
    }
}

// ---------- 三类包编解码 ----------

fn write_display(out: &mut Vec<u8>, display: &NetworkDisplay) -> Result<(), CodecError> {
    write_nbt_string(out, &display.title)?;
    write_nbt_string(out, &display.description)?;
    write_varint(out, display.icon.item_id as i32);
    if !(1..=99).contains(&display.icon.count) {
        return Err(CodecError::OutOfBounds("icon count must be in 1..=99".into()));
    }
    write_varint(out, display.icon.count as i32);
    if display.icon.patch.len() < 2 {
        return Err(CodecError::InvalidNbt("missing DataComponentPatch counts".into()));
    }
    out.extend_from_slice(&display.icon.patch);
    write_varint(out, display.frame.id() as i32);
    write_i32_be(out, display.flags as i32);
    if display.flags & 1 != 0 {
        let background = display.background.as_deref()
            .ok_or_else(|| CodecError::InvalidNbt("background flag set without texture".into()))?;
        write_identifier(out, background)?;
    }
    Ok(())
}

fn read_display(input: &mut &[u8]) -> Result<NetworkDisplay, CodecError> {
    let title = read_nbt_string(input)?;
    let description = read_nbt_string(input)?;
    let item_id = u32::try_from(read_varint(input)?)
        .map_err(|_| CodecError::OutOfBounds("negative icon item id".into()))?;
    let count = u32::try_from(read_varint(input)?)
        .map_err(|_| CodecError::OutOfBounds("negative icon count".into()))?;
    if !(1..=99).contains(&count) {
        return Err(CodecError::OutOfBounds("icon count must be in 1..=99".into()));
    }
    // DataComponentPatch.STREAM_CODEC: VarInt set_count, VarInt remove_count,
    // 后接 set_count 个 (type_id + payload) 与 remove_count 个 type_id。
    let set_count = read_count(input, "component patch set")?;
    let remove_count = read_count(input, "component patch remove")?;
    let mut patch = Vec::new();
    write_varint(&mut patch, set_count as i32);
    write_varint(&mut patch, remove_count as i32);
    if set_count != 0 || remove_count != 0 {
        // 任意组件载荷由各组件类型的专属编解码器决定；此处匹配编译期从官方 jar 导出的
        // 原版补丁表（覆盖全部 1919 条原版成就图标），未注册补丁严格拒绝。
        let known = crate::static_table::KNOWN_PATCHES
            .iter()
            .find_map(|(raw, bytes)| {
                (bytes.len() >= patch.len()
                    && bytes.starts_with(&patch)
                    && input.starts_with(&bytes[patch.len()..]))
                    .then_some((raw, bytes))
            })
            .ok_or_else(|| CodecError::InvalidNbt("unknown component patch".into()))?;
        *input = &input[known.1.len() - patch.len()..];
        patch = known.0.clone();
    }
    let frame_id = read_varint(input)?;
    let frame = Frame::from_id(u8::try_from(frame_id).map_err(|_| CodecError::InvalidEnum(format!("frame {frame_id}")))?)
        .ok_or_else(|| CodecError::InvalidEnum(format!("frame {frame_id}")))?;
    let flags = u32::try_from(read_i32_be(input)?)
        .map_err(|_| CodecError::OutOfBounds("negative display flags".into()))?;
    let background = if flags & 1 != 0 {
        Some(read_identifier(input)?)
    } else {
        None
    };
    Ok(NetworkDisplay { title, description, icon: NetworkIcon { item_id, count, patch }, frame, flags, background })
}

fn write_positioned(out: &mut Vec<u8>, entry: &PositionedAdvancement) -> Result<(), CodecError> {
    write_identifier(out, &entry.id)?;
    write_bool(out, entry.advancement.parent.is_some());
    if let Some(parent) = &entry.advancement.parent {
        write_identifier(out, parent)?;
    }
    write_bool(out, entry.advancement.display.is_some());
    if let Some(display) = &entry.advancement.display {
        write_display(out, display)?;
    }
    let groups = &entry.advancement.requirements;
    if groups.len() > MAX_COLLECTION_SIZE {
        return Err(CodecError::LimitExceeded("requirements too large".into()));
    }
    write_varint(out, groups.len() as i32);
    for group in groups {
        if group.len() > MAX_COLLECTION_SIZE {
            return Err(CodecError::LimitExceeded("requirement group too large".into()));
        }
        write_varint(out, group.len() as i32);
        for name in group {
            write_utf8(out, name)?;
        }
    }
    write_bool(out, entry.advancement.sends_telemetry_event);
    write_f32_be(out, entry.x);
    write_f32_be(out, entry.y);
    Ok(())
}

fn read_positioned(input: &mut &[u8]) -> Result<PositionedAdvancement, CodecError> {
    let id = read_identifier(input)?;
    let parent = read_bool(input)?.then(|| read_identifier(input)).transpose()?;
    let display = read_bool(input)?.then(|| read_display(input)).transpose()?;
    let groups = read_count(input, "requirements")?;
    let mut requirements = Vec::with_capacity(groups);
    for _ in 0..groups {
        let count = read_count(input, "requirement group")?;
        let mut group = Vec::with_capacity(count);
        for _ in 0..count {
            group.push(read_utf8(input)?);
        }
        requirements.push(group);
    }
    let sends_telemetry_event = read_bool(input)?;
    let x = read_f32_be(input)?;
    let y = read_f32_be(input)?;
    Ok(PositionedAdvancement {
        id,
        advancement: AdvancementData { parent, display, requirements, sends_telemetry_event },
        x,
        y,
    })
}

fn write_progress(out: &mut Vec<u8>, progress: &AdvancementProgress) -> Result<(), CodecError> {
    write_varint(out, progress.criteria.len() as i32);
    for (name, obtained) in &progress.criteria {
        write_utf8(out, name)?;
        write_bool(out, obtained.is_some());
        if let Some(millis) = obtained {
            write_i64_be(out, *millis);
        }
    }
    Ok(())
}

fn read_progress(input: &mut &[u8]) -> Result<AdvancementProgress, CodecError> {
    let count = read_count(input, "criterion progress")?;
    let mut criteria = BTreeMap::new();
    for _ in 0..count {
        let name = read_utf8(input)?;
        let obtained = read_bool(input)?.then(|| read_i64_be(input)).transpose()?;
        criteria.insert(name, obtained);
    }
    Ok(AdvancementProgress { criteria })
}

/// 编码 `ClientboundUpdateAdvancementsPacket` 主体。
pub fn encode_update_advancements(packet: &UpdateAdvancements) -> Result<Vec<u8>, CodecError> {
    let mut out = Vec::new();
    write_bool(&mut out, packet.reset);
    if packet.added.len() > MAX_COLLECTION_SIZE {
        return Err(CodecError::LimitExceeded("added advancements exceeds 65536".into()));
    }
    write_varint(&mut out, packet.added.len() as i32);
    for entry in &packet.added {
        write_positioned(&mut out, entry)?;
    }
    if packet.removed.len() > MAX_COLLECTION_SIZE {
        return Err(CodecError::LimitExceeded("removed advancements exceeds 65536".into()));
    }
    write_varint(&mut out, packet.removed.len() as i32);
    for id in &packet.removed {
        write_identifier(&mut out, id)?;
    }
    if packet.progress.len() > MAX_COLLECTION_SIZE {
        return Err(CodecError::LimitExceeded("progress map exceeds 65536".into()));
    }
    write_varint(&mut out, packet.progress.len() as i32);
    for (id, progress) in &packet.progress {
        write_identifier(&mut out, id)?;
        write_progress(&mut out, progress)?;
    }
    write_bool(&mut out, packet.show_advancements);
    if out.len() > MAX_FRAME_BYTES {
        return Err(CodecError::LimitExceeded("frame exceeds 8 MiB".into()));
    }
    Ok(out)
}

/// 解码 `ClientboundUpdateAdvancementsPacket` 主体（严格拒绝尾随字节）。
pub fn decode_update_advancements(bytes: &[u8]) -> Result<UpdateAdvancements, CodecError> {
    let mut input = bytes;
    let reset = read_bool(&mut input)?;
    let added_count = read_count(&mut input, "added")?;
    let mut added = Vec::with_capacity(added_count.min(4096));
    for _ in 0..added_count {
        added.push(read_positioned(&mut input)?);
    }
    let removed_count = read_count(&mut input, "removed")?;
    let mut removed = Vec::with_capacity(removed_count.min(4096));
    for _ in 0..removed_count {
        removed.push(read_identifier(&mut input)?);
    }
    let progress_count = read_count(&mut input, "progress")?;
    let mut progress = BTreeMap::new();
    for _ in 0..progress_count {
        let id = read_identifier(&mut input)?;
        let entry = read_progress(&mut input)?;
        progress.insert(id, entry);
    }
    let show_advancements = read_bool(&mut input)?;
    finish(input)?;
    Ok(UpdateAdvancements { reset, added, removed, progress, show_advancements })
}

/// 编码 `ClientboundSelectAdvancementsTabPacket` 主体。
pub fn encode_select_advancements_tab(packet: &SelectAdvancementsTab) -> Result<Vec<u8>, CodecError> {
    let mut out = Vec::new();
    match packet {
        SelectAdvancementsTab::None => write_bool(&mut out, false),
        SelectAdvancementsTab::Tab(tab) => {
            write_bool(&mut out, true);
            write_identifier(&mut out, tab)?;
        }
    }
    Ok(out)
}

/// 解码 `ClientboundSelectAdvancementsTabPacket` 主体。
pub fn decode_select_advancements_tab(bytes: &[u8]) -> Result<SelectAdvancementsTab, CodecError> {
    let mut input = bytes;
    let result = if read_bool(&mut input)? {
        SelectAdvancementsTab::Tab(read_identifier(&mut input)?)
    } else {
        SelectAdvancementsTab::None
    };
    finish(input)?;
    Ok(result)
}

/// 编码 `ServerboundSeenAdvancementsPacket` 主体。
pub fn encode_seen_advancements(packet: &SeenAdvancements) -> Result<Vec<u8>, CodecError> {
    let mut out = Vec::new();
    match packet {
        SeenAdvancements::OpenedTab(tab) => {
            write_varint(&mut out, 0);
            write_identifier(&mut out, tab)?;
        }
        SeenAdvancements::ClosedScreen => write_varint(&mut out, 1),
    }
    Ok(out)
}

/// 解码 `ServerboundSeenAdvancementsPacket` 主体。
pub fn decode_seen_advancements(bytes: &[u8]) -> Result<SeenAdvancements, CodecError> {
    let mut input = bytes;
    let action = read_varint(&mut input)?;
    let result = match action {
        0 => SeenAdvancements::OpenedTab(read_identifier(&mut input)?),
        1 => SeenAdvancements::ClosedScreen,
        other => return Err(CodecError::InvalidEnum(format!("seen action {other}"))),
    };
    finish(input)?;
    Ok(result)
}
