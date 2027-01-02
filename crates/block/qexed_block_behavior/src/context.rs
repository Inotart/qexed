//! `BlockContext`：宿主注入给方块行为插件的最小受控门面。
//!
//! ## 核心保留职责（插件不得接管）
//!
//! | 职责 | 归属 | 说明 |
//! |---|---|---|
//! | 静态方块状态表 | 核心 `qexed_block` | 26.4.1 / 协议 779 的 37,840 个 `block_state_id` 及硬度、发光、碰撞、掉落、红石导体等静态事实；本模块只暴露只读查询 [`static_facts`]，无任何修改入口 |
//! | 区块流式加载与卸载 | 核心 `PlayWorld` | 坐标与维度校验、区块加载状态、高度边界；插件只能拿到核心已校验的 [`BlockAddress`] |
//! | 持久化 | 核心 | 区块/方块实体落盘与加载，插件不接触存储后端 |
//! | 权限与命令树 | 核心 | 命令解析、op/权限判定与执行；插件只通过 [`crate::BehaviorAction::EmitCommand`] 提出声明式请求 |
//!
//! 插件只接收 `&dyn BlockContext`；门面全部方法为同步、对象安全，
//! 不暴露内部 `ItemStack` / `CompoundTag` / 世界存储结构，不引入 tokio 或进程桥。

use core::fmt;
use core::ops::{BitAnd, BitOr};

use crate::ScheduledTick;

/// 核心静态方块状态表容量（26.4.1 / 协议 779，只读）。
pub const STATE_COUNT: u32 = qexed_block::STATE_COUNT as u32;
/// 核心静态方块种类数量（只读）。
pub const BLOCK_COUNT: u32 = qexed_block::BLOCK_COUNT as u32;

/// 判断 `state_id` 是否落在核心静态状态表范围内。
#[inline]
pub const fn is_valid_state_id(state_id: u32) -> bool {
    (state_id as usize) < qexed_block::STATE_COUNT
}

/// 从核心静态状态表读取的只读事实子集。
///
/// 值全部来自 `qexed_block::meta(state_id)`；插件只能读，不能覆盖或扩展。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StaticBlockFacts {
    pub light_emission: u8,
    pub redstone_conductor: bool,
    pub is_signal_source: bool,
    pub solid: bool,
    pub replaceable: bool,
    pub has_collision: bool,
    pub random_ticks: bool,
}

/// 只读查询核心静态状态表；越界 ID 返回 `None`。
#[inline]
pub const fn static_facts(state_id: u32) -> Option<StaticBlockFacts> {
    if !is_valid_state_id(state_id) {
        return None;
    }
    let meta = qexed_block::meta(state_id);
    Some(StaticBlockFacts {
        light_emission: meta.light_emission,
        redstone_conductor: meta.redstone_conductor,
        is_signal_source: meta.is_signal_source,
        solid: meta.solid,
        replaceable: meta.replaceable,
        has_collision: meta.has_collision,
        random_ticks: meta.random_ticks,
    })
}

/// 核心校验过坐标与维度后的方块地址。
///
/// 构造入口 [`Self::from_core_validated`] 的语义是「核心在检查维度存在、
/// 世界高度边界与区块加载状态之后签发」；插件不得自行拼装任意坐标写入世界，
/// 只能使用事件与查询中由宿主提供的地址。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BlockAddress {
    dimension: u32,
    x: i32,
    y: i32,
    z: i32,
}

impl BlockAddress {
    /// 仅核心宿主调用：在校验坐标与维度后签发地址句柄。
    #[inline]
    pub const fn from_core_validated(dimension: u32, x: i32, y: i32, z: i32) -> Self {
        Self { dimension, x, y, z }
    }

    #[inline]
    pub const fn dimension(&self) -> u32 {
        self.dimension
    }
    #[inline]
    pub const fn x(&self) -> i32 {
        self.x
    }
    #[inline]
    pub const fn y(&self) -> i32 {
        self.y
    }
    #[inline]
    pub const fn z(&self) -> i32 {
        self.z
    }
    // 不提供坐标偏移构造：邻块地址同样必须由核心校验并传入事件。
}

/// 核心签发的不可变参与者句柄（玩家 / 实体 / 命令源）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActorRef(u64);

impl ActorRef {
    /// 仅核心宿主调用：由内部实体/玩家句柄编号生成不透明引用。
    #[inline]
    pub const fn from_core_handle(raw: u64) -> Self {
        Self(raw)
    }
    #[inline]
    pub const fn raw(&self) -> u64 {
        self.0
    }
}

/// 核心签发的不可变物品槽句柄；插件不接触内部 `ItemStack` 结构。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ItemSlotRef(u64);

impl ItemSlotRef {
    /// 仅核心宿主调用：由容器与槽位编号生成不透明引用。
    #[inline]
    pub const fn from_core_handle(raw: u64) -> Self {
        Self(raw)
    }
    #[inline]
    pub const fn raw(&self) -> u64 {
        self.0
    }
}

/// 交互使用的手。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Hand {
    Main = 0,
    Off = 1,
}

/// 六向邻块方向，顺序与 `qexed_block::Facing::ALL` 一致。
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Direction {
    North = 0,
    East = 1,
    South = 2,
    West = 3,
    Up = 4,
    Down = 5,
}

impl Direction {
    pub const ALL: [Self; 6] = [
        Self::North,
        Self::East,
        Self::South,
        Self::West,
        Self::Up,
        Self::Down,
    ];

    /// 单位坐标偏移 `(dx, dy, dz)`；仅供排序/诊断，不用于构造 [`BlockAddress`]。
    #[inline]
    pub const fn offset(self) -> (i32, i32, i32) {
        match self {
            Self::North => (0, 0, -1),
            Self::East => (1, 0, 0),
            Self::South => (0, 0, 1),
            Self::West => (-1, 0, 0),
            Self::Up => (0, 1, 0),
            Self::Down => (0, -1, 0),
        }
    }

    #[inline]
    pub const fn opposite(self) -> Self {
        match self {
            Self::North => Self::South,
            Self::East => Self::West,
            Self::South => Self::North,
            Self::West => Self::East,
            Self::Up => Self::Down,
            Self::Down => Self::Up,
        }
    }
}

/// 与 vanilla `LevelChunk.setBlockState` 更新标记对齐的最小位集。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StateUpdateFlags(u8);

impl StateUpdateFlags {
    pub const NEIGHBORS: Self = Self(1 << 0);
    pub const CLIENTS: Self = Self(1 << 1);
    pub const INTERNALS: Self = Self(1 << 2);
    pub const NO_SAVE: Self = Self(1 << 3);
    pub const REDSTONE_NO_PROPAGATE: Self = Self(1 << 4);
    pub const ALL: Self = Self(0x1F);

    #[inline]
    pub const fn empty() -> Self {
        Self(0)
    }
    #[inline]
    pub const fn bits(self) -> u8 {
        self.0
    }
    #[inline]
    pub const fn from_bits_truncate(bits: u8) -> Self {
        Self(bits & Self::ALL.0)
    }
    #[inline]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }
    #[inline]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
    #[inline]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

impl BitOr for StateUpdateFlags {
    type Output = Self;
    #[inline]
    fn bitor(self, rhs: Self) -> Self {
        self.union(rhs)
    }
}

impl BitAnd for StateUpdateFlags {
    type Output = Self;
    #[inline]
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

/// 客户端输出帧通道。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FrameChannel {
    BlockState = 0,
    BlockEntity = 1,
    Effect = 2,
    Custom = 3,
}

/// 音效 / 粒子 / 发帧输出通道的纯数据事件。
///
/// 音量与音高使用定点百分比（100 = 1.0），避免浮点破坏确定性排序与比较。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum OutputEvent {
    Sound {
        address: BlockAddress,
        sound_id: String,
        volume_percent: u8,
        pitch_percent: u8,
    },
    Particles {
        address: BlockAddress,
        particle_id: String,
        count: u8,
    },
    Frame {
        address: BlockAddress,
        channel: FrameChannel,
        payload: Vec<u8>,
    },
}

impl OutputEvent {
    #[inline]
    pub fn sound(address: BlockAddress, sound_id: impl Into<String>) -> Self {
        Self::Sound {
            address,
            sound_id: sound_id.into(),
            volume_percent: 100,
            pitch_percent: 100,
        }
    }

    #[inline]
    pub fn particles(address: BlockAddress, particle_id: impl Into<String>, count: u8) -> Self {
        Self::Particles {
            address,
            particle_id: particle_id.into(),
            count,
        }
    }

    #[inline]
    pub fn frame(address: BlockAddress, channel: FrameChannel, payload: Vec<u8>) -> Self {
        Self::Frame {
            address,
            channel,
            payload,
        }
    }
}

/// 宿主门面拒绝操作的确定性错误。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ContextError {
    /// `state_id` 不在核心 37,840 状态表内。
    InvalidStateId(u32),
    /// 地址所属区块未加载或超出核心校验范围。
    UnloadedAddress(BlockAddress),
    /// 方块实体 NBT 字节无法被核心反序列化。
    InvalidNbt(BlockAddress),
    /// 物品栈字节无法被核心解析或句柄无效。
    InvalidItemHandle(ItemSlotRef),
    /// 扣减数量不足（原子失败，不产生部分扣减）。
    InsufficientItems { slot: ItemSlotRef, requested: u32 },
    /// 计划刻队列已满或该 tick 已过期。
    ScheduleRejected(ScheduledTick),
    /// 输出通道拒绝（例如发帧带宽/音效限流）。
    OutputRejected,
}

impl fmt::Display for ContextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidStateId(id) => write!(f, "block state id {id} is outside core table"),
            Self::UnloadedAddress(addr) => write!(f, "block address {addr:?} is not loaded"),
            Self::InvalidNbt(addr) => write!(f, "invalid block entity nbt at {addr:?}"),
            Self::InvalidItemHandle(slot) => write!(f, "invalid item slot handle {}", slot.raw()),
            Self::InsufficientItems { slot, requested } => {
                write!(f, "insufficient items in slot {} for deduction {requested}", slot.raw())
            }
            Self::ScheduleRejected(tick) => write!(f, "scheduled tick rejected: {tick:?}"),
            Self::OutputRejected => f.write_str("output channel rejected event"),
        }
    }
}

impl std::error::Error for ContextError {}

/// 方块行为插件可获得的全部世界能力。
///
/// 约定：
/// - 由宿主实现并注入，插件仅获得 `&dyn BlockContext`（不可变 trait 对象）；
/// - 所有方法同步、确定性，不含异步等待、锁阻塞策略或跨帧可变全局状态；
/// - 写入类操作只允许落在核心校验过的 [`BlockAddress`] 与静态表范围内的 `state_id`；
/// - NBT 与物品栈仅以不透明字节 / 不可变句柄交互，不暴露内部数据结构。
pub trait BlockContext: Send + Sync {
    /// 读取已校验地址处的 `block_state_id`；未加载返回 `None`。
    fn state_id(&self, address: BlockAddress) -> Option<u32>;

    /// 写入 `block_state_id`。宿主必须拒绝越界 `state_id` 与未校验地址，
    /// 且不得改动核心静态状态表本身。返回 `true` 表示状态实际发生变化。
    fn set_state_id(
        &self,
        address: BlockAddress,
        state_id: u32,
        flags: StateUpdateFlags,
    ) -> Result<bool, ContextError>;

    /// 读取方块实体 NBT 的不透明序列化字节；无方块实体返回 `None`。
    fn block_entity_nbt(&self, address: BlockAddress) -> Option<Vec<u8>>;

    /// 写入方块实体 NBT 字节；由核心反序列化、校验并负责持久化。
    fn set_block_entity_nbt(&self, address: BlockAddress, nbt: &[u8]) -> Result<(), ContextError>;

    /// 读取物品栈的不透明编码字节；句柄无效或槽位为空返回 `None`。
    fn item_stack_bytes(&self, actor: ActorRef, slot: ItemSlotRef) -> Option<Vec<u8>>;

    /// 原子扣减物品数量，返回实际扣减值；不足时返回
    /// [`ContextError::InsufficientItems`] 且不修改背包。
    fn deduct_item(
        &self,
        actor: ActorRef,
        slot: ItemSlotRef,
        count: u32,
    ) -> Result<u32, ContextError>;

    /// 红石等热路径的同步计划刻调度入口（无异步/进程桥）。
    fn schedule_tick(&self, tick: ScheduledTick) -> Result<(), ContextError>;

    /// 音效 / 粒子 / 发帧输出通道。
    fn emit_output(&self, event: OutputEvent) -> Result<(), ContextError>;

    /// 只读静态事实查询；默认直接委托核心 `qexed_block` 表，插件无法覆写。
    #[inline]
    fn static_facts(&self, state_id: u32) -> Option<StaticBlockFacts> {
        static_facts(state_id)
    }
}
