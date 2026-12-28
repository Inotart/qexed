//! `qexed_sdk_core`：Core SDK（高性能层，设计文档 §17.4 / §19.6）。
//!
//! 提供 T0/T1/T2 插件共享的高性能内核接口：
//! - [`slot`]：行为槽覆盖语义（replace/wrap/add/disable + 优先级 + 冲突诊断）与
//!   解析期拍平 [`FlatBehaviorTable`]（按 [`RawId`](qexed_kernel::RawId) 稠密索引，零字符串/哈希查找）；
//! - [`abi`]：版本化批量 ABI v1（header + 固定小端记录，实体 96B / 方块 20B，缓冲复用）；
//! - [`command`]：确定性命令缓冲 [`CommandBuffer`]（FIFO，阶段末应用）；
//! - [`registry`]：按能力清单校验的注册表写 API（方块/物品/实体/方块实体，只追加 `RawId`）；
//! - [`furnace`]：熔炉批量处理（活跃位图 + 批处理器契约，空闲零成本跳过）；
//! - [`engine`]：可替换引擎集合（ChunkSource/RedstoneEngine/PathPlanner）与红石中间件链；
//! - [`sdk`]：[`CoreSdk`] 门面（由 `qexed_plugin::PluginManager` 注册为服务）。
//!
//! 性能纪律：热路径按 `RawId` 直接下标索引、批量处理整片切片、稳态零分配；
//! 禁止逐实体跨 FFI 或在 tick 中动态字符串/哈希查表。

pub mod abi;
pub mod command;
pub mod engine;
pub mod error;
pub mod furnace;
pub mod registry;
pub mod remote;
pub mod sdk;
pub mod server_command;
pub mod slot;

pub use abi::{
    ABI_VERSION, AbiError, BLOCK_RECORD_SIZE, BatchHeader, BatchKind, BlockRecord,
    ENTITY_RECORD_SIZE, EntityRecord, HEADER_LEN, MAGIC, decode_blocks, decode_blocks_into,
    decode_entities, decode_entities_into, decode_entity_records_into, encode_block_records_into,
    encode_blocks, encode_blocks_into, encode_entities, encode_entities_into,
    encode_entity_records_into, parse_batch,
};
pub use command::{CommandBuffer, CoreCommand};
pub use engine::{
    EngineHub, NoopChunkSource, NoopPathPlanner, NoopRedstoneEngine,
};
pub use error::CoreError;
pub use furnace::{
    ActiveSet, BlockEntityBatch, FURNACE_BURN_TICKS, FURNACE_COOK_TICKS, FurnaceBatch,
    FurnaceState, FurnaceTickStats,
};
pub use registry::{RegistryEntry, RegistryHub, RegistryKind};
pub use remote::RemoteService;
pub use sdk::CoreSdk;
pub use server_command::{
    ServerCommand, ServerCommandHandler, ServerCommandInfo, ServerCommandRegistry,
    normalize_command_name,
};
pub use qexed_kernel::{DamageContext, EntityState, RawId};
pub use qexed_protocol::{
    DEFAULT_PRIMARY_PROTOCOL, MAX_PROTOCOL, MIN_PROTOCOL, PROTOCOL_COUNT, ServerVersion,
    VersionError, allowed_primary_protocols, game_version_of_protocol, is_supported_protocol,
    resolve_protocol, supported_protocols,
};
pub use slot::{
    Behavior, BehaviorCtx, BehaviorOp, BehaviorRegistry, BehaviorResolution, BlockState,
    DiagnosticKind, FlatBehaviorTable, MAX_WRAP_DEPTH, ResolvedSlot, SlotDiagnostic, SlotKind,
    priority,
};
