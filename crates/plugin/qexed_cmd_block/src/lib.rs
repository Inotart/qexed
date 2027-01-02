//! `qexed_cmd_block` — 内置 MIT 26.4.1 命令方块行为插件。
//!
//! - 按 `block_state_id` 识别脉冲 / 循环 / 连锁与 `conditional` / `facing` 属性，
//!   方块实体 NBT 中读写 `Command` / `SuccessCount` / `auto` / `powered` / `conditionMet`；
//! - 严格基于 `qexed_block_behavior` 契约：只返回纯数据 `BehaviorOutcome`，
//!   经 `BehaviorAction::EmitCommand` 提交命令，**不解析命令、不绕过权限与命令树**；
//! - 以 `id = "qexed.cmd.block"`、`runtime = "static"` 注册默认兜底行为，
//!   第三方注册可顶替、卸载自动恢复；配置经核心 `PluginConfigRead` 规范化 JSON 热更新；
//! - 不依赖 `toml` / `toml_edit` / `qexed_toml`，不使用 `println` 系宏。

pub mod behavior;
pub mod config;
pub mod nbt;
pub mod plugin;
pub mod state;

pub use behavior::{
    CHAIN_DEPTH_MASK, CHAIN_DEPTH_SHIFT, COMMAND_BLOCK_PRIORITY, CommandBlockBehavior,
    TRIGGER_CONDITION_MET, TRIGGER_POWERED, is_command_block, output_signal_flags,
};
pub use config::{
    CONFIG_NAME, CommandBlockConfig, ConfigHandle, DEFAULT_CONFIG_TOML, DEFAULT_MAX_CHAIN_LENGTH,
    apply_config_event, current_config, subscribe_config_read,
};
pub use nbt::{
    CHAIN_PULSE_FLAG_CONDITION_MET, CHAIN_PULSE_FLAG_SUBMITTED, CHAIN_PULSE_LEN, CHAIN_PULSE_MAGIC,
    COMMAND_BLOCK_ENTITY_ID, ChainPulse, CommandBlockNbt, NBT_AUTO, NBT_COMMAND, NBT_CONDITIONAL,
    NBT_CONDITION_MET, NBT_POWERED, NBT_SUCCESS_COUNT, NBT_TRACK_OUTPUT,
    decode_command_block_nbt, encode_command_block_nbt,
};
pub use plugin::{
    PLUGIN_ID, QexedCmdBlockPlugin, SharedBehaviorRegistry, plugin_config,
    register_default_behavior,
};
pub use state::{
    CHAIN_BASE_STATE_ID, COMMAND_BLOCK_STATE_COUNT, COMMAND_BLOCK_STATE_NAMES,
    IMPULSE_BASE_STATE_ID, REPEATING_BASE_STATE_ID, STATES_PER_KIND, CommandBlockKind,
    CommandBlockStateSpec, command_block_state_ids, decode_state_id, is_command_block_state,
};
