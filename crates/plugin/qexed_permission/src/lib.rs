//! `qexed_permission`：默认内建 MIT 权限插件（`id = "qexed.permission"`, `runtime = "static"`）。
//!
//! - **默认原版语义**：无精细配置时按 Minecraft Wiki 的 Java Edition OP level 0..4
//!   门控命令；`ops.json` 的读写由核心/宿主通过 [`PermissionStore`] 提供，
//!   默认内存实现 [`MemoryPermissionStore`]，非 OP 仅可执行 level 0 命令；
//! - **精细权限模式**：配置声明 `[groups.*]` / `[users.*]` 或 `enable = true` 后启用
//!   类 LuckPerms 模型——组继承链（环检测）、`allow`/`deny` 节点、`*` 与 `prefix.*` 通配、
//!   玩家单独覆盖、`default_group`、拒绝文案、命令/节点映射；配置经核心
//!   `PluginConfigRead` 推送规范化 JSON 热更新，不直接读盘、不依赖 TOML 解析库；
//! - **顶替与可选数据库**：[`PermissionRegistry`] 以 `qexed.permission` 为默认兜底，
//!   第三方注册 [`PermissionHook`] 即短路顶替、卸载自动恢复；可选 `qexed.database`
//!   服务通过 [`crate::database`] 的 JSON 桥接持久化玩家组/节点，**无数据库插件时独立工作**。
//!
//! 详细 schema、原版权限级别表、接线点与限制见 `crates/plugin/qexed_permission/README.md`。

pub mod config;
pub mod database;
pub mod engine;
pub mod hook;
pub mod levels;
pub mod plugin;
pub mod store;

pub use config::{
    CONFIG_NAME, CONFIG_PATH, ConfigError, DEFAULT_CONFIG_TOML, DEFAULT_DENIED_MESSAGE,
    DEFAULT_GROUP, DatabaseConfig, GroupConfig, PermissionConfig, PermissionConfigHandle,
    UserConfig, publish_config_save, subscribe_config_read,
};
pub use database::{
    DATABASE_PLUGIN_ID, DatabasePermissionBridge, DatabasePermissionOp, DatabasePermissionRequest,
    DatabasePermissionResponse, DatabaseServiceDescriptor, HybridPermissionStore,
    database_service_detected, detect_database_bridge,
};
pub use engine::{
    GroupResolution, PermissionDecision, PermissionMode, PermissionReason, PermissionRequest,
    ResolvedPlayer, check_request, command_parts, evaluate, mapped_command_node, node_matches,
    op_entry_satisfies, resolve_groups, resolve_player, validate_inheritance_cycles,
};
pub use hook::{DefaultPermissionHook, PermissionHook, PermissionRegistry};
pub use levels::{
    DEFAULT_OPS_JSON_LEVEL, MAX_OP_LEVEL, OpEntry, QEXED_COMMAND_LEVELS, UNKNOWN_COMMAND_LEVEL,
    VANILLA_COMMAND_LEVELS, bypasses_spawn_protection, can_use_command_blocks, clamp_op_level,
    command_root, default_command_levels, vanilla_command_level,
};
pub use plugin::QexedPermissionPlugin;
pub use store::{
    FilePermissionStore, MemoryPermissionStore, PermissionStore, UserPermissionRecord,
    normalize_nodes, op_level_of, op_level_satisfies, validate_player_name,
};

/// 插件 id（与 `plugin.toml` 一致）。
pub const PLUGIN_ID: &str = "qexed.permission";

/// 服务名（与 `plugin.toml` `[provides].services` 一致）。
pub const SERVICE_NAME: &str = "qexed:permission";
