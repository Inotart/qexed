//! `/weather clear|rain|thunder [seconds]` 解析、原版响应文本与 Tab 候选。
//!
//! 依据 `joined-26.4.1.jar` 的 `net.minecraft.server.commands.WeatherCommand`
//! 与 `assets/minecraft/lang/en_us.json`：
//! - `commands.weather.set.clear` = `"Set the weather to clear"`
//! - `commands.weather.set.rain` = `"Set the weather to rain"`
//! - `commands.weather.set.thunder` = `"Set the weather to rain and thunder"`
//! - Brigadier `TimeArgument.time(1)` 接受整数 tick 或 `d`/`s`/`t` 后缀；
//!   本实现同时兼容既有 `qexed_play_world` 的秒数语义（裸整数按秒 ×20）。

use crate::weather::{TICKS_PER_SECOND, Weather};

/// 原版 1 天（Minecraft day）对应 tick 数：`TimeArgument` 的 `d` 后缀。
pub const TICKS_PER_DAY: u64 = 24_000;

/// 命令名（与 `ServerCommand::name` 一致）。
pub const COMMAND_NAME: &str = "weather";
/// 用法文本。
pub const USAGE: &str = "/weather clear|rain|thunder [seconds]";
/// `commands.weather.set.clear`。
pub const RESPONSE_CLEAR: &str = "Set the weather to clear";
/// `commands.weather.set.rain`。
pub const RESPONSE_RAIN: &str = "Set the weather to rain";
/// `commands.weather.set.thunder`。
pub const RESPONSE_THUNDER: &str = "Set the weather to rain and thunder";

/// 解析后的 `/weather` 参数。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeatherCommandArgs {
    pub kind: Weather,
    /// `None` 表示按原版区间随机采样；`Some(ticks)` 为显式持续时间（tick）。
    pub duration_ticks: Option<u64>,
}

/// 解析去空白后的 argv（不含命令名）。
pub fn parse_weather_args(args: &[&str]) -> Result<WeatherCommandArgs, String> {
    match args {
        [raw_kind] => Weather::from_name(raw_kind)
            .map(|kind| WeatherCommandArgs {
                kind,
                duration_ticks: None,
            })
            .ok_or_else(|| USAGE.to_string()),
        [raw_kind, raw_duration] => {
            let kind = Weather::from_name(raw_kind).ok_or_else(|| USAGE.to_string())?;
            let duration_ticks = parse_duration(raw_duration).ok_or_else(|| USAGE.to_string())?;
            Ok(WeatherCommandArgs {
                kind,
                duration_ticks: Some(duration_ticks),
            })
        }
        _ => Err(USAGE.to_string()),
    }
}

/// 原版响应文本。
#[must_use]
pub const fn response_text(kind: Weather) -> &'static str {
    match kind {
        Weather::Clear => RESPONSE_CLEAR,
        Weather::Rain => RESPONSE_RAIN,
        Weather::Thunder => RESPONSE_THUNDER,
    }
}

/// `ServerCommand::with_arg_candidates` 使用的 Tab 补全候选。
///
/// `/weather <Tab>` 返回 `clear`/`rain`/`thunder`（注册表按前缀过滤）；
/// 第二参数不提供候选。
#[must_use]
pub fn weather_arg_candidates(
    completed: &[&str],
    _token: &str,
    _players: &[String],
) -> Vec<String> {
    if completed.len() != 1 {
        return Vec::new();
    }
    ["clear", "rain", "thunder"]
        .iter()
        .map(|name| (*name).to_string())
        .collect()
}

/// 解析持续时间：裸整数按秒（×20 tick），`t` 为 tick，`s` 为秒，`d` 为天（24000 tick）。
fn parse_duration(raw: &str) -> Option<u64> {
    if raw.is_empty() {
        return None;
    }
    let (digits, multiplier) = match raw.as_bytes().last()? {
        b't' => (&raw[..raw.len() - 1], 1_u64),
        b's' => (&raw[..raw.len() - 1], TICKS_PER_SECOND),
        b'd' => (&raw[..raw.len() - 1], TICKS_PER_DAY),
        _ => (raw, TICKS_PER_SECOND),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let value: u64 = digits.parse().ok()?;
    if value == 0 {
        return None;
    }
    value.checked_mul(multiplier)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_vanilla_and_qexed_duration_forms() {
        assert_eq!(
            parse_weather_args(&["clear"]),
            Ok(WeatherCommandArgs {
                kind: Weather::Clear,
                duration_ticks: None
            })
        );
        assert_eq!(
            parse_weather_args(&["RAIN", "600"]),
            Ok(WeatherCommandArgs {
                kind: Weather::Rain,
                duration_ticks: Some(12_000)
            })
        );
        assert_eq!(
            parse_weather_args(&["storm", "3600t"]),
            Ok(WeatherCommandArgs {
                kind: Weather::Thunder,
                duration_ticks: Some(3_600)
            })
        );
        assert_eq!(
            parse_weather_args(&["sun", "2d"]),
            Ok(WeatherCommandArgs {
                kind: Weather::Clear,
                duration_ticks: Some(48_000)
            })
        );
        assert_eq!(
            parse_weather_args(&["rain", "5s"]),
            Ok(WeatherCommandArgs {
                kind: Weather::Rain,
                duration_ticks: Some(100)
            })
        );
    }

    #[test]
    fn rejects_invalid_args_and_returns_vanilla_response_text() {
        for args in [
            &[][..],
            &["hail"][..],
            &["clear", "0"][..],
            &["rain", "-1"][..],
            &["rain", "abc"][..],
            &["rain", "18446744073709551615"][..],
            &["rain", "1", "2"][..],
            &["rain", "1.5"][..],
        ] {
            assert_eq!(parse_weather_args(args), Err(USAGE.to_string()), "args={args:?}");
        }
        assert_eq!(response_text(Weather::Clear), RESPONSE_CLEAR);
        assert_eq!(response_text(Weather::Rain), RESPONSE_RAIN);
        assert_eq!(response_text(Weather::Thunder), RESPONSE_THUNDER);
        assert_eq!(weather_arg_candidates(&["weather"], "", &[]), vec!["clear", "rain", "thunder"]);
        assert!(weather_arg_candidates(&["weather", "rain"], "", &[]).is_empty());
    }
}
