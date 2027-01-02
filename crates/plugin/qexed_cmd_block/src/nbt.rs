//! 命令方块实体 NBT 与连锁脉冲帧的不透明字节编解码。
//!
//! ## 方块实体 NBT
//!
//! `BlockContext::block_entity_nbt` / `set_block_entity_nbt` 只交换不透明字节；
//! 本模块按 26.4.1 `CommandBlockEntity.saveAdditional` / `BaseCommandBlock.save`
//! 的字段口径编解码为 **qexed_nbt 命名 NBT**（与 `PlayWorld` 的
//! `qexed_nbt::named::to_vec("", &entity.to_nbt())` 同格式）：
//!
//! | NBT 字段 | 类型 | 来源 |
//! |---|---|---|
//! | `id` / `x` / `y` / `z` | String / Int | Anvil 方块实体公共字段 |
//! | `Command` | String | `BaseCommandBlock.command` |
//! | `SuccessCount` | Int | `BaseCommandBlock.successCount`（成功计数/比较器输出） |
//! | `auto` | Byte | `CommandBlockEntity.auto` |
//! | `powered` | Byte | `CommandBlockEntity.powered` |
//! | `conditionMet` | Byte | `CommandBlockEntity.conditionMet` |
//! | `conditional` | Byte | 镜像 `CommandBlock.CONDITIONAL` 状态属性（便于不透明往返） |
//! | `TrackOutput` | Byte | `BaseCommandBlock.trackOutput`（默认 1） |
//!
//! `conditional` 在原版是方块状态属性而非 NBT 字段；这里镜像进不透明字节，
//! 宿主落盘时以方块状态为准，NBT 中的镜像仅用于往返与诊断。
//!
//! ## 连锁脉冲帧
//!
//! `BlockAddress` 不提供坐标偏移构造，邻块地址必须由核心校验后传入。
//! 因此连锁传播以 `OutputEvent::Frame { channel: FrameChannel::Effect, payload }`
//! 表达纯数据脉冲，由宿主解析 [`decode_chain_pulse`] 后沿 `facing` 解析并校验下一块。

use std::collections::HashMap;
use std::sync::Arc;

use qexed_block_behavior::{BlockAddress, Direction, FrameChannel, OutputEvent};
use qexed_nbt::Tag;

/// 26.4.1 命令方块实体类型 ID。
pub const COMMAND_BLOCK_ENTITY_ID: &str = "minecraft:command_block";
pub const NBT_COMMAND: &str = "Command";
pub const NBT_SUCCESS_COUNT: &str = "SuccessCount";
pub const NBT_AUTO: &str = "auto";
pub const NBT_POWERED: &str = "powered";
pub const NBT_CONDITION_MET: &str = "conditionMet";
pub const NBT_CONDITIONAL: &str = "conditional";
pub const NBT_TRACK_OUTPUT: &str = "TrackOutput";

/// 连锁脉冲帧标识（`QCP1`）。
pub const CHAIN_PULSE_MAGIC: [u8; 4] = *b"QCP1";
/// 连锁脉冲帧长度（4 magic + 1 facing + 1 flags + 4 depth）。
pub const CHAIN_PULSE_LEN: usize = 10;
/// 脉冲标志位：上游命令已提交（条件满足）。
pub const CHAIN_PULSE_FLAG_SUBMITTED: u8 = 1 << 0;
/// 脉冲标志位：条件模式判定通过（非条件方块也置 1）。
pub const CHAIN_PULSE_FLAG_CONDITION_MET: u8 = 1 << 1;

/// 命令方块实体 NBT 字段的强类型视图。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandBlockNbt {
    /// 待执行的原始命令串（ plugin 不解析、不执行）。
    pub command: String,
    /// 成功计数（`SuccessCount`，0..=15 用于红石信号）。
    pub success_count: i32,
    /// `CommandBlockEntity.auto`。
    pub auto: bool,
    /// `CommandBlockEntity.powered`（红石上升沿检测）。
    pub powered: bool,
    /// `CommandBlockEntity.conditionMet`（条件模式判定结果）。
    pub condition_met: bool,
    /// `CommandBlock.CONDITIONAL` 状态镜像。
    pub conditional: bool,
}

impl CommandBlockNbt {
    /// 按 `conditional` / `auto` 构造 26.4.1 默认方块实体数据。
    #[must_use]
    pub fn new(conditional: bool, auto: bool) -> Self {
        Self {
            command: String::new(),
            success_count: 0,
            auto,
            powered: false,
            condition_met: !conditional,
            conditional,
        }
    }

    /// 供红石比较器/信号查询使用的钳制强度（0..=15）。
    #[inline]
    pub fn signal_strength(&self) -> u8 {
        self.success_count.clamp(0, 15) as u8
    }
}

/// 编码为 Anvil 方块实体命名 NBT 字节；失败返回 `None`。
#[must_use]
pub fn encode_command_block_nbt(address: BlockAddress, data: &CommandBlockNbt) -> Option<Vec<u8>> {
    let mut map = HashMap::with_capacity(11);
    map.insert("id".to_owned(), Tag::String(Arc::from(COMMAND_BLOCK_ENTITY_ID)));
    map.insert("x".to_owned(), Tag::Int(address.x()));
    map.insert("y".to_owned(), Tag::Int(address.y()));
    map.insert("z".to_owned(), Tag::Int(address.z()));
    map.insert(NBT_COMMAND.to_owned(), Tag::String(Arc::from(data.command.as_str())));
    map.insert(NBT_SUCCESS_COUNT.to_owned(), Tag::Int(data.success_count.max(0)));
    map.insert(NBT_AUTO.to_owned(), Tag::Byte(i8::from(data.auto)));
    map.insert(NBT_POWERED.to_owned(), Tag::Byte(i8::from(data.powered)));
    map.insert(NBT_CONDITION_MET.to_owned(), Tag::Byte(i8::from(data.condition_met)));
    map.insert(NBT_CONDITIONAL.to_owned(), Tag::Byte(i8::from(data.conditional)));
    map.insert(NBT_TRACK_OUTPUT.to_owned(), Tag::Byte(1));
    qexed_nbt::named::to_vec_canonical("", &Tag::Compound(Arc::new(map))).ok()
}

/// 从不透明 NBT 字节解析命令方块实体数据；畸形字节返回 `None`。
///
/// 兼容 Byte / Int 两种布尔表示，缺省字段按 26.4.1 默认值回退。
#[must_use]
pub fn decode_command_block_nbt(bytes: &[u8]) -> Option<CommandBlockNbt> {
    let (_, tag) = qexed_nbt::named::from_slice(bytes).ok()?;
    let Tag::Compound(map) = tag else {
        return None;
    };
    let command = match map.get(NBT_COMMAND) {
        Some(Tag::String(s)) => s.to_string(),
        Some(_) => return None,
        None => String::new(),
    };
    let success_count = match map.get(NBT_SUCCESS_COUNT) {
        Some(Tag::Int(v)) => (*v).max(0),
        Some(_) => return None,
        None => 0,
    };
    Some(CommandBlockNbt {
        command,
        success_count,
        auto: read_bool(map.get(NBT_AUTO))?,
        powered: read_bool(map.get(NBT_POWERED))?,
        condition_met: read_bool(map.get(NBT_CONDITION_MET))?,
        conditional: read_bool(map.get(NBT_CONDITIONAL))?,
    })
}

fn read_bool(tag: Option<&Tag>) -> Option<bool> {
    match tag {
        None => Some(false),
        Some(Tag::Byte(v)) => Some(*v != 0),
        Some(Tag::Int(v)) => Some(*v != 0),
        Some(_) => None,
    }
}

/// 连锁脉冲的纯数据描述（由宿主解析并沿 `facing` 定位下一块）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChainPulse {
    pub facing: Direction,
    pub condition_met: bool,
    pub submitted: bool,
    pub depth: u32,
}

impl ChainPulse {
    /// 编码为 `OutputEvent::Frame`。
    #[must_use]
    pub fn to_frame(self, origin: BlockAddress) -> OutputEvent {
        let mut payload = Vec::with_capacity(CHAIN_PULSE_LEN);
        payload.extend_from_slice(&CHAIN_PULSE_MAGIC);
        payload.push(self.facing as u8);
        let mut flags = 0_u8;
        if self.submitted {
            flags |= CHAIN_PULSE_FLAG_SUBMITTED;
        }
        if self.condition_met {
            flags |= CHAIN_PULSE_FLAG_CONDITION_MET;
        }
        payload.push(flags);
        payload.extend_from_slice(&self.depth.to_le_bytes());
        OutputEvent::Frame {
            address: origin,
            channel: FrameChannel::Effect,
            payload,
        }
    }

    /// 从 `OutputEvent::Frame` 解析连锁脉冲；非脉冲帧返回 `None`。
    #[must_use]
    pub fn from_frame(event: &OutputEvent) -> Option<Self> {
        let OutputEvent::Frame {
            channel: FrameChannel::Effect,
            payload,
            ..
        } = event
        else {
            return None;
        };
        Self::decode(payload)
    }

    /// 从脉冲字节解析。
    #[must_use]
    pub fn decode(payload: &[u8]) -> Option<Self> {
        if payload.len() != CHAIN_PULSE_LEN || payload[..4] != CHAIN_PULSE_MAGIC {
            return None;
        }
        let facing = match payload[4] {
            0 => Direction::North,
            1 => Direction::East,
            2 => Direction::South,
            3 => Direction::West,
            4 => Direction::Up,
            5 => Direction::Down,
            _ => return None,
        };
        let flags = payload[5];
        let depth = u32::from_le_bytes([payload[6], payload[7], payload[8], payload[9]]);
        Some(Self {
            facing,
            condition_met: flags & CHAIN_PULSE_FLAG_CONDITION_MET != 0,
            submitted: flags & CHAIN_PULSE_FLAG_SUBMITTED != 0,
            depth,
        })
    }
}
