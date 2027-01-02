//! `config/scoreboard.toml` 的配置模型与核心事件接入。
//!
//! 配置 I/O 与 TOML 解析由核心独占：
//! - 核心读取 `<root>/plugins/qexed.scoreboard/config/scoreboard.toml`，解析为规范化 JSON 后
//!   定向发布 `qexed_kernel::config_events::PluginConfigRead`；
//! - 本插件订阅该事件，用 `serde_json` 直接消费核心给出的结构化 JSON（不读文件、不解析 TOML）；
//! - 保存则经 `PluginContext::send_config_save("scoreboard", json)` 发布 `PluginConfigSave`，
//!   由核心转换为 TOML 并写盘，再回发 `PluginConfigRead` 回执。
//!
//! 同时为 `ScoreboardConfig` 实现 `qexed_config::Config` 1.0.0  trait 以声明配置路径/名称元数据，
//! 但不调用其任何文件读写方法。所有字段 `#[serde(default)]`，缺失或越界值安全降级。

use std::collections::BTreeMap;
use std::time::Duration;

use qexed_config::Config as QexedConfig;
use serde::{Deserialize, Serialize};

use crate::model::{
    DEFAULT_OBJECTIVE_NAME, DisplaySlot, MAX_SIDEBAR_LINES, Objective, SET_DISPLAY_SLOT,
    sanitize_objective_name,
};
use crate::render::sanitize_rich_text;

/// 内嵌默认配置（与 `config/scoreboard.toml` 一致；仅作默认字段与文档参考，插件不直接读文件）。
pub const DEFAULT_CONFIG_TOML: &str = include_str!("../config/scoreboard.toml");

/// 插件配置目录（相对服务器根目录，供核心定位）。
pub const CONFIG_PATH: &str = "plugins/qexed.scoreboard/config";
/// 插件配置名（不含扩展名，用于 `PluginConfigRead` / `PluginConfigSave` 的 `name`）。
pub const CONFIG_NAME: &str = "scoreboard";

/// 刷新周期允许范围（秒）：低于 1 或高于 3600 按默认 5 秒降级。
pub const MIN_REFRESH_SECS: u64 = 1;
pub const MAX_REFRESH_SECS: u64 = 3600;
pub const DEFAULT_REFRESH_SECS: u64 = 5;

/// `config/scoreboard.toml` 的强类型视图（所有字段可省略）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScoreboardConfig {
    /// 是否启用默认侧栏提供者。
    pub enable: bool,
    /// objective 内部名（≤16 字符，合法单字）。
    pub objective: String,
    /// 侧栏标题（objective display name）。
    pub title: String,
    /// 侧栏行模板（最多 15 行，单行 ≤64 字符）。
    pub lines: Vec<String>,
    /// 刷新周期（秒），供宿主 tick 判断是否重渲染。
    pub refresh_secs: u64,
    /// 显示槽序列化名；当前仅 `sidebar` 对应 `SET_DISPLAY_SLOT`。
    pub slot: String,
    /// 自定义占位符表：`%key%` -> 值，不覆盖原生 token。
    pub extra_tokens: BTreeMap<String, String>,
}

impl Default for ScoreboardConfig {
    fn default() -> Self {
        Self {
            enable: true,
            objective: DEFAULT_OBJECTIVE_NAME.to_string(),
            title: "Qexed Lobby".to_string(),
            lines: vec![
                "Player: %player_name%".to_string(),
                "Online: %online_players%/%max_players%".to_string(),
                String::new(),
                "Welcome to Qexed".to_string(),
            ],
            refresh_secs: DEFAULT_REFRESH_SECS,
            slot: SET_DISPLAY_SLOT.serialized_name().to_string(),
            extra_tokens: BTreeMap::new(),
        }
    }
}

/// 仅声明配置路径/名称元数据；运行时配置内容经核心事件到达，不使用文件 I/O。
impl QexedConfig for ScoreboardConfig {
    const PATH: &'static str = CONFIG_PATH;
    const NAME: &'static str = CONFIG_NAME;
}

impl ScoreboardConfig {
    /// 消费核心 `PluginConfigRead.content` 给出的规范化 JSON，并做保守降级。
    pub fn from_core_json(json: &str) -> Result<Self, serde_json::Error> {
        let config: Self = serde_json::from_str(json)?;
        Ok(config.normalized())
    }

    /// 生成核心 `PluginConfigSave.content` 所需的规范化 JSON。
    pub fn to_core_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(&self.normalized())
    }

    /// 安全降级：非法 objective / 标题 / 行 / 刷新周期 / 显示槽全部规范化。
    #[must_use]
    pub fn normalized(&self) -> Self {
        let objective = sanitize_objective_name(&self.objective);
        let title = sanitize_rich_text(&self.title);
        let lines = self
            .lines
            .iter()
            .take(MAX_SIDEBAR_LINES)
            .map(|line| sanitize_rich_text(line))
            .collect();
        let refresh_secs = if (MIN_REFRESH_SECS..=MAX_REFRESH_SECS).contains(&self.refresh_secs) {
            self.refresh_secs
        } else {
            DEFAULT_REFRESH_SECS
        };
        let slot = DisplaySlot::from_serialized_name(&self.slot)
            .unwrap_or(SET_DISPLAY_SLOT)
            .serialized_name()
            .to_string();
        let extra_tokens = self
            .extra_tokens
            .iter()
            .filter(|(key, _)| !key.is_empty())
            .map(|(key, value)| {
                (
                    key.chars().take(64).collect(),
                    sanitize_rich_text(value),
                )
            })
            .collect();
        Self {
            enable: self.enable,
            objective: if objective.is_empty() {
                DEFAULT_OBJECTIVE_NAME.to_string()
            } else {
                objective
            },
            title,
            lines,
            refresh_secs,
            slot,
            extra_tokens,
        }
    }

    /// 解析显示槽（非法时回退 `sidebar`）。
    #[must_use]
    pub fn display_slot(&self) -> DisplaySlot {
        DisplaySlot::from_serialized_name(&self.slot).unwrap_or(SET_DISPLAY_SLOT)
    }

    /// 刷新周期 `Duration`（已 clamp 到 1..=3600 秒）。
    #[must_use]
    pub fn refresh_duration(&self) -> Duration {
        Duration::from_secs(
            self.refresh_secs
                .clamp(MIN_REFRESH_SECS, MAX_REFRESH_SECS),
        )
    }

    /// 由配置生成合法 `Objective`（标题经过安全降级）。
    #[must_use]
    pub fn objective_model(&self) -> Objective {
        Objective::new(&self.objective, &self.title)
    }
}
