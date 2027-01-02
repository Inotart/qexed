//! `qexed_weather`：默认内建 MIT 天气插件（26.4.1 天气状态机 + 779 帧 + `/weather` 指令）。
//!
//! - 真实 779 天气同步包为 `net.minecraft.network.protocol.game.ClientboundGameEventPacket`
//!   （`minecraft:game_event`，包 id `40`），26.4.1  jar 中**不存在** `ClientboundSetWeatherPacket`；
//!   天气相关事件 id 为 `1` `START_RAINING`、`2` `STOP_RAINING`、
//!   `7` `RAIN_LEVEL_CHANGE`、`8` `THUNDER_LEVEL_CHANGE`。
//! - 状态机常量逐项对齐 `ServerLevel` 字节码（见 [`weather`]）：
//!   `RAIN_DELAY = 12000..=180000`、`RAIN_DURATION = 12000..=24000`、
//!   `THUNDER_DELAY = 12000..=180000`、`THUNDER_DURATION = 3600..=15600`，
//!   强度每 tick ±`0.01` 插值；`Clear` 立即停雨。
//! - `on_register` 经 `CoreSdk::register_server_command` 注册 `/weather`，
//!   发布 [`WeatherService`] / [`WeatherRegistry`] 服务，并以默认兜底 +
//!   第三方按优先级顶替 + `on_cleanup` 自动恢复的方式管理 [`WeatherHook`]。
//! - 配置由核心 `PluginConfigRead` 定向推送规范化 JSON；本 crate 不使用
//!   `toml` / `toml_edit` / `qexed_toml`，也不使用 `println` 系宏。
//!
//! 详见 `crates/plugin/qexed_weather/README.md`。

pub mod codec;
pub mod command;
pub mod config;
pub mod plugin;
pub mod service;
pub mod weather;

/// 插件 id（与 `plugin.toml` 一致）。
pub const PLUGIN_ID: &str = "qexed.weather";
/// 内核服务名（与 `plugin.toml` 的 `[provides] services` 一致）。
pub const SERVICE_NAME: &str = "qexed:weather_service";

pub use codec::{
    EVENT_RAIN_LEVEL_CHANGE, EVENT_START_RAINING, EVENT_STOP_RAINING,
    EVENT_THUNDER_LEVEL_CHANGE, PACKET_GAME_EVENT, PACKET_ID_GAME_EVENT, WeatherEvent, WeatherFrame,
    decode_varint, encode_varint,
};
pub use command::{
    COMMAND_NAME, RESPONSE_CLEAR, RESPONSE_RAIN, RESPONSE_THUNDER, TICKS_PER_DAY, USAGE,
    WeatherCommandArgs, parse_weather_args, response_text, weather_arg_candidates,
};
pub use config::{
    CONFIG_NAME, DEFAULT_CONFIG_JSON, ConfigHandle, WeatherConfig, apply_config_event,
    publish_config_save, subscribe_config_read,
};
pub use plugin::{
    QexedWeatherPlugin, register_weather_hook, register_weather_hook_with_priority,
};
pub use service::{
    DefaultWeatherHook, WeatherHook, WeatherRegistry, WeatherService,
};
pub use weather::{
    DefaultWeatherHost, RAIN_DELAY_MAX, RAIN_DELAY_MIN, RAIN_DURATION_MAX, RAIN_DURATION_MIN,
    THUNDER_DELAY_MAX, THUNDER_DELAY_MIN, THUNDER_DURATION_MAX, THUNDER_DURATION_MIN,
    TICKS_PER_SECOND, WEATHER_INTENSITY_STEP, Weather, WeatherHost, WeatherRng, WeatherSnapshot,
    WeatherState, WeatherTransition,
};
