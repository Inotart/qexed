//! `qexed_kernel`：面向「万物皆插件」的最小内核契约与 hook 点。
//!
//! 本 crate 只提供**契约与轻量实现**，不引入 ECS / WASM / JNI 等重依赖，也不改变
//! 现有流程的默认行为；现有 `status/login/configuration/play/hand/network/translate/world`
//! 通过可选 hook 接口接入，默认均为空操作（零行为变化）。
//!
//! 模块划分与设计文档 `.opencode/docs/plugin-system-design.md` 对齐：
//! - [`manifest`]：`plugin.toml` 清单、运行时分层、能力清单；
//! - [`plugin`]：`Plugin` 生命周期、`PluginContext`、`PluginHost` 依赖拓扑与状态机；
//! - [`service`]：类型化服务注册表（`Arc<dyn Trait>` 级别，热路径直接持有解析结果）；
//! - [`event`]：冷事件总线（类型化、优先级、取消）+ 热事件批量表（按 [`RawId`] 稠密索引，无字符串查表）；
//! - [`schedule`]：tick 阶段、系统描述符（数据访问声明）、阶段栅栏与延迟命令队列；
//! - [`registry`]：命名空间键注册表、只追加 [`RawId`] 与不可变快照；
//! - [`engine`]：可替换引擎槽（兼容档/差分测试/回退）、行为槽与伤害管线；
//! - [`world`]：多世界契约（维度描述、同步区块操作模式与插件自定义世界源）；
//! - [`budget`]：每插件 tick/热事件预算与看门狗计数；
//! - [`paths`]：每插件数据/配置目录。
//!
//! 性能纪律：热路径不得按字符串/哈希查表或逐实体跨 FFI；热事件使用
//! [`HotEventTable`] 的稠密切片批量分发，协议/行为插件使用扁平槽表。

pub mod budget;
pub mod config_events;
pub mod config_host;
pub mod engine;
pub mod error;
pub mod event;
pub mod events;
pub mod manifest;
pub mod paths;
pub mod plugin;
pub mod primary;
pub mod registry;
pub mod schedule;
pub mod service;
pub mod world;

pub use budget::PluginBudget;
pub use engine::{
    BehaviorTable, BlockPos, ChunkSource, DamageContext, DamagePipeline, DamageStage,
    DifferentialOutcome, EngineMode, EngineSlot, EntityBehavior, EntityState, PathPlanner,
    PathRequest, RedstoneChange, RedstoneEngine, RedstoneMiddleware, RedstoneRegion,
    ScheduledRedstoneTick, SignalChange,
};
pub use config_events::{PluginConfigRead, PluginConfigSave};
pub use config_host::{ConfigHostError, PluginConfigHost};
pub use error::KernelError;
pub use event::{
    ColdHandler, Event, EventBus, EventPriority, HotCallback, HotEventTable, SubscriptionId,
    SubscriptionMask,
};
pub use events::{
    ConnectionClosed, ConnectionOpened, HandshakeReceived, LoginFailed, LoginSucceeded,
    PlayEntered, PlayExited, TickEvent,
};
pub use manifest::{
    Capabilities, KERNEL_API_VERSION, PluginDependency, PluginManifest, PluginRuntime, Provides,
    Requires,
};
pub use paths::PluginPaths;
pub use plugin::{KernelShared, Plugin, PluginContext, PluginHost, PluginId, PluginState};
pub use registry::{RawId, Registry, RegistryError, RegistrySnapshot};
pub use schedule::{
    CommandQueue, DataAccess, DeferredCommand, Phase, PhaseRun, Scheduler, System, SystemContext,
    SystemDescriptor, SystemId, TickReport,
};
pub use service::ServiceRegistry;
pub use world::{
    WorldChunkMode, WorldCreateRequest, WorldDescriptor, WorldPersistence, WorldSource,
};
