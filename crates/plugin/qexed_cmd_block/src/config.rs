//! 配置由核心独占解析并通过 [`qexed_kernel::PluginConfigRead`] 定向推送规范化 JSON。
//!
//! 本插件不直接读写配置文件、不依赖 `toml` / `toml_edit` / `qexed_toml`，
//! 仅以 `serde_json` 反序列化；`qexed_config` 1.0.0 冻结接口只用于声明 schema 元数据。
//! 非法配置（语法错误、字段类型错误、事件错误）记录 `log::warn!` 并保留当前有效配置。

use std::sync::{Arc, RwLock};

use qexed_block_behavior::REDSTONE_TICK_BUDGET;
use qexed_config::Config;
use qexed_kernel::{EventBus, EventPriority, PluginConfigRead, SubscriptionId};
use serde::{Deserialize, Serialize};

/// 内嵌默认配置文本（仅作文档/默认值参考，不由本插件解析）。
pub const DEFAULT_CONFIG_TOML: &str = include_str!("../config/qexed_cmd_block.toml");
/// 配置文件名（不含 `.toml`），与 `PluginConfigRead::name` 一致。
pub const CONFIG_NAME: &str = "qexed_cmd_block";
/// 26.4.1 `GameRules.MAX_COMMAND_SEQUENCE_LENGTH` 默认值。
pub const DEFAULT_MAX_CHAIN_LENGTH: usize = 65_536;

/// 核心配置事件热更新的共享配置句柄。
pub type ConfigHandle = Arc<RwLock<CommandBlockConfig>>;

/// `qexed_cmd_block` 配置（所有字段可选，缺省与 `config/qexed_cmd_block.toml` 一致）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CommandBlockConfig {
    /// 是否启用命令方块行为；`false` 时钩子安全降级为空操作、红石输出 0。
    pub enable_command_blocks: bool,
    /// 每 tick 最多提交的 `EmitCommand` 条数（收敛到 `1..=REDSTONE_TICK_BUDGET`）。
    pub max_commands_per_tick: usize,
    /// 连锁命令序列最大深度（收敛到 `1..=65_536`）。
    pub max_chain_length: usize,
    /// 循环/连锁方块新建时 `auto` 默认值；脉冲方块恒为 `false`。
    pub auto_default: bool,
}

impl Default for CommandBlockConfig {
    fn default() -> Self {
        Self {
            enable_command_blocks: true,
            max_commands_per_tick: 64,
            max_chain_length: DEFAULT_MAX_CHAIN_LENGTH,
            auto_default: true,
        }
    }
}

/// 向冻结的 `qexed_config` 1.0.0 声明配置 schema。
impl Config for CommandBlockConfig {
    const PATH: &'static str = "config";
    const NAME: &'static str = CONFIG_NAME;
}

impl CommandBlockConfig {
    /// 解析核心推送的规范化 JSON 并收敛数值到安全范围。
    pub fn from_json(input: &str) -> Result<Self, serde_json::Error> {
        let mut config: Self = serde_json::from_str(input)?;
        config.max_commands_per_tick = config
            .max_commands_per_tick
            .clamp(1, REDSTONE_TICK_BUDGET);
        config.max_chain_length = config.max_chain_length.clamp(1, DEFAULT_MAX_CHAIN_LENGTH);
        Ok(config)
    }

    /// 序列化为 JSON 文本（供宿主/测试观测）。
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_owned())
    }
}

/// 处理单条核心 `PluginConfigRead` 事件；仅接受本插件、本配置名的成功事件。
pub fn apply_config_event(config: &ConfigHandle, event: &PluginConfigRead) -> bool {
    if event.plugin_id != crate::PLUGIN_ID || event.name != CONFIG_NAME {
        return false;
    }
    if let Some(err) = &event.error {
        log::warn!(
            target: "qexed_cmd_block",
            "core config read failed for {}: {err}; keeping current config",
            event.name
        );
        return false;
    }
    let Some(json) = event.content.as_deref() else {
        // 配置文件不存在：保留当前（默认）配置。
        return false;
    };
    match CommandBlockConfig::from_json(json) {
        Ok(parsed) => {
            *config.write().unwrap_or_else(|err| err.into_inner()) = parsed;
            true
        }
        Err(err) => {
            log::warn!(
                target: "qexed_cmd_block",
                "invalid config JSON: {err}; keeping current config"
            );
            false
        }
    }
}

/// 订阅核心定向发布的 `PluginConfigRead`（仅处理本插件 `qexed_cmd_block` 配置）。
#[must_use]
pub fn subscribe_config_read(
    events: &EventBus,
    plugin_id: &str,
    config: ConfigHandle,
) -> SubscriptionId {
    let target = plugin_id.to_string();
    events.subscribe_for_plugin::<PluginConfigRead, _>(
        target.clone(),
        EventPriority::Normal,
        move |event| {
            if event.plugin_id == target {
                apply_config_event(&config, event);
            }
        },
    )
}

/// 读取当前生效配置快照。
#[must_use]
pub fn current_config(config: &ConfigHandle) -> CommandBlockConfig {
    config.read().unwrap_or_else(|err| err.into_inner()).clone()
}
