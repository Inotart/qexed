//! `qexed_scoreboard`：默认内建 MIT 计分板插件（MC 26.4.1 / 协议 779）。
//!
//! - 数据模型：objective（≤16 字符 / 合法单字 / criteria / display name）、≤15 行侧栏
//!   （按分数降序、行文本 ≤64 字符与富文本安全降级）、每玩家分数条目、队伍（仅模型范围）、
//!   `SET_DISPLAY_SLOT = DisplaySlot::Sidebar`（779 id = 1）；
//! - 可替换服务：`ScoreboardHook` + `ScoreboardHookRegistry`，通过 `PluginContext::provide`
//!   注册；本插件作为**默认/低优先级提供者**，第三方注册后顶替，卸载后自动恢复；
//! - 动作构造器：`SetSidebar` / `ClearSidebar`（E9 `ExternalAction` 语义）及 `Frame`；
//! - 纯函数 779 载荷：`set_objective`、`set_display_objective`、`set_score`、`reset_score`、
//!   `clear_objective`，按官方 `STREAM_CODEC` 字节编码，附严格解码器供字节级校验；
//! - 配置：核心独占文件 I/O 与 TOML 解析，经 `PluginConfigRead`（规范化 JSON）推送；
//!   本插件只以 `serde_json` 消费结构化配置，保存经 `PluginConfigSave` 交给核心；
//!   `config/scoreboard.toml` 为默认配置模板，全部字段 `#[serde(default)]`。
//!
//! **边界**：本 crate 尚未接入 `qexed_play_world::codec` 与 `HookRegistry` / `SetSidebar` 派发，
//! 也未同步 764..=777 旧协议投影；详见 `crates/plugin/qexed_scoreboard/README.md`。

pub mod action;
pub mod codec;
pub mod config;
pub mod hook;
pub mod model;
pub mod plugin;
pub mod render;

pub use action::{ClearSidebar, Frame, SetSidebar};
pub use codec::{
    DecodedResetScore, DecodedSetDisplayObjective, DecodedSetObjective, DecodedSetScore,
    PACKET_RESET_SCORE, PACKET_SET_DISPLAY_OBJECTIVE, PACKET_SET_OBJECTIVE, PACKET_SET_SCORE,
    clear_objective, decode_component_literal, decode_reset_score, decode_set_display_objective,
    decode_set_objective, decode_set_score, frame, render_type_from_id, reset_score,
    set_display_objective, set_objective, set_score, write_utf, write_varint, read_varint,
};
pub use config::{
    CONFIG_NAME, CONFIG_PATH, DEFAULT_CONFIG_TOML, DEFAULT_REFRESH_SECS, MAX_REFRESH_SECS,
    MIN_REFRESH_SECS, ScoreboardConfig,
};
pub use hook::{DefaultScoreboardHook, ScoreboardHook, ScoreboardHookRegistry};
pub use model::{
    DEFAULT_CRITERIA, DEFAULT_OBJECTIVE_NAME, DisplaySlot, MAX_LINE_LEN, MAX_OBJECTIVE_NAME_LEN,
    MAX_SIDEBAR_LINES, MAX_TEAM_NAME_LEN, Objective, ObjectiveMethod, RenderType, ScoreEntry,
    ScoreboardState, SET_DISPLAY_SLOT, Team, TeamColor, TeamRule, is_valid_criteria,
    is_valid_name, sanitize_objective_name,
};
pub use plugin::{QexedScoreboardPlugin, SharedScoreboardConfig, save_config};
pub use render::{
    EMPTY_TOKENS, SIDEBAR_OWNER_PREFIX, PlaceholderContext, lines_to_entries,
    render_sidebar_lines, sanitize_owner, sanitize_rich_text, sort_score_entries,
};

/// 插件 id（与 `plugin.toml` 一致）。
pub const PLUGIN_ID: &str = "qexed.scoreboard";
