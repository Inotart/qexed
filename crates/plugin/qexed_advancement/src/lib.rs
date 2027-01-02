//! `qexed_advancement`：默认内建 MIT 成就插件（`id = "qexed.advancement"`, `runtime = "static"`）。
//!
//! - **编译期全量原版表**：`build.rs` 直接从官方 `joined-26.4.1.jar` 读取并校验全部
//!   1919 条 `data/minecraft/advancement/*.json`，生成强类型静态表到 `$OUT_DIR`，
//!   含 ID、父/子关系、display 图标/标题/描述/帧、criteria/trigger、requirements、rewards 与 telemetry；
//!   生成物不入库，`--check` 等价性测试逐字段与官方 jar 对比。
//! - **779 帧纯函数编解码**：`ClientboundUpdateAdvancementsPacket`（134）、
//!   `ClientboundSelectAdvancementsTabPacket`（88）、`ServerboundSeenAdvancementsPacket`（51），
//!   严格拒绝截断、尾随字节、非法 VarInt 与越界 ID。
//! - **状态与触发**：每玩家已解锁集合与 criteria 进度、父/子与组解锁、经验/配方奖励请求；
//!   10 种有明确依据的核心触发器求值，其余 44 种标注 `DataOnly` 并经宿主接口输入。
//! - **顶替与扩展**：`AdvancementProvider` + `AdvancementRegistry` 支持按优先级顶替默认 provider、
//!   自定义成就与同 ID 覆盖（`plugin > json > vanilla_static`），卸载自动回滚；
//!   配置经核心 `PluginConfigRead` 推送，进度经可注入 `AdvancementStore` 持久化。
//!
//! 详细清单、触发器边界、注册示例与接线点见 `crates/plugin/qexed_advancement/README.md`。

pub mod advancement;
pub mod codec;
pub mod config;
pub mod jar;
pub mod model;
pub mod parse;
pub mod plugin;
pub mod registration;
pub mod static_table;
pub mod triggers;

pub use advancement::{
    AdvancementEngine, AdvancementOutcome, AdvancementStore, MemoryAdvancementStore,
    PlayerProgressSnapshot, RewardGrant,
};
pub use codec::{
    AdvancementData, AdvancementProgress, CodecError, NetworkDisplay, NetworkIcon,
    PACKET_CLIENTBOUND_SELECT_ADVANCEMENTS_TAB, PACKET_CLIENTBOUND_UPDATE_ADVANCEMENTS,
    PACKET_SERVERBOUND_SEEN_ADVANCEMENTS, PositionedAdvancement, SeenAdvancements,
    SelectAdvancementsTab, UpdateAdvancements, decode_select_advancements_tab,
    decode_seen_advancements, decode_update_advancements, encode_select_advancements_tab,
    encode_seen_advancements, encode_update_advancements,
};
pub use config::{
    CONFIG_NAME, CONFIG_PATH, AdvancementConfig, AdvancementConfigHandle, ConfigError,
    publish_config_save, subscribe_config_read,
};
pub use model::{
    Advancement, Criterion, DisplayInfo, Frame, GAME_VERSION, IconTemplate, PROTOCOL_VERSION,
    Rewards, VANILLA_ADVANCEMENT_COUNT, VANILLA_JAR_REL,
};
pub use plugin::{
    ConfiguredVanillaProvider, QexedAdvancementPlugin, is_default_active, save_config,
};
pub use registration::{
    AdvancementProvider, AdvancementRegistry, VanillaAdvancementProvider,
};
pub use triggers::{
    EmptyTagLookup, GameEvent, LEGACY_ALIASES, SUPPORTED_TRIGGERS, TagLookup, TriggerSupport,
    VANILLA_TRIGGERS, matches_criterion, normalize_trigger, trigger_support,
};

/// 插件 id（与 `plugin.toml` 一致）。
pub const PLUGIN_ID: &str = "qexed.advancement";
/// 服务名（与 `plugin.toml` `[provides].services` 一致）。
pub const SERVICE_NAME: &str = "qexed:advancement";
