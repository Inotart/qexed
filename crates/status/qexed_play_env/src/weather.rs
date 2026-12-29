//! 原版天气（`/weather` 与自然周期），通过 26.4.1 `ClientboundLevelEventPacket` 同步。
//!
//! 事件常量对齐官方 `ClientboundLevelEventPacket` / 客户端 `ClientLevel` 处理：
//! `1001` 开始下雨、`1002` 结束下雨、`1003` 开始雷暴、`1004` 结束雷暴。

/// 26.4.1 `LevelEvent` 天气事件类型。
pub const EVENT_BEGIN_RAIN: i32 = 1001;
pub const EVENT_END_RAIN: i32 = 1002;
pub const EVENT_BEGIN_THUNDER: i32 = 1003;
pub const EVENT_END_THUNDER: i32 = 1004;

/// 默认 `/weather rain|thunder` 持续时间（tick，20 tick/s，约 10 分钟）。
pub const DEFAULT_WEATHER_TICKS: u64 = 12_000;
/// 自然天气周期检查间隔（tick，约 20 分钟）。
pub const NATURAL_CYCLE_INTERVAL: u64 = 24_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weather {
    Clear,
    Rain,
    Thunder,
}

impl Weather {
    /// 解析 `/weather` 参数名。
    pub fn from_name(raw: &str) -> Option<Self> {
        match raw.to_ascii_lowercase().as_str() {
            "clear" | "sun" => Some(Self::Clear),
            "rain" => Some(Self::Rain),
            "thunder" | "storm" => Some(Self::Thunder),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Clear => "clear",
            Self::Rain => "rain",
            Self::Thunder => "thunder",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeatherState {
    pub kind: Weather,
    /// 剩余 tick；`Clear` 时为 0。
    pub remaining_ticks: u64,
}

impl Default for WeatherState {
    fn default() -> Self {
        Self {
            kind: Weather::Clear,
            remaining_ticks: 0,
        }
    }
}

/// 从当前天气切换到目标天气需要发送的 `level_event` 类型序列。
pub fn transition_events(from: Weather, to: Weather) -> Vec<i32> {
    let mut events = Vec::new();
    let was_raining = from != Weather::Clear;
    let will_rain = to != Weather::Clear;
    let was_thundering = from == Weather::Thunder;
    let will_thunder = to == Weather::Thunder;
    if will_rain && !was_raining {
        events.push(EVENT_BEGIN_RAIN);
    }
    if will_thunder && !was_thundering {
        events.push(EVENT_BEGIN_THUNDER);
    }
    if !will_thunder && was_thundering {
        events.push(EVENT_END_THUNDER);
    }
    if !will_rain && was_raining {
        events.push(EVENT_END_RAIN);
    }
    events
}

/// 玩家入服时同步当前天气所需的事件序列。
pub fn current_events(kind: Weather) -> Vec<i32> {
    transition_events(Weather::Clear, kind)
}

/// 固定种子伪随机（0..1000），仅用于自然天气判定，保证同 tick/种子结果确定。
fn roll(tick: u64, seed: i64) -> u64 {
    let mut x = tick
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add((seed as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9));
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x.wrapping_mul(0x94D0_49BB_1331_11EB) >> 54
}

impl WeatherState {
    /// 设置天气与持续时间，返回需要广播的事件序列。
    pub fn set(&mut self, kind: Weather, duration_ticks: Option<u64>) -> Vec<i32> {
        let from = self.kind;
        self.kind = kind;
        self.remaining_ticks = if kind == Weather::Clear {
            0
        } else {
            duration_ticks.unwrap_or(DEFAULT_WEATHER_TICKS).max(1)
        };
        transition_events(from, kind)
    }

    /// 推进 1 tick；天气到期或自然周期切换时返回需要广播的事件序列。
    pub fn tick(&mut self, tick: u64, do_cycle: bool, seed: i64) -> Vec<i32> {
        if self.kind != Weather::Clear {
            self.remaining_ticks = self.remaining_ticks.saturating_sub(1);
            if self.remaining_ticks == 0 {
                return self.set(Weather::Clear, None);
            }
            return Vec::new();
        }
        if !do_cycle || tick == 0 || !tick.is_multiple_of(NATURAL_CYCLE_INTERVAL) {
            return Vec::new();
        }
        let roll = roll(tick, seed);
        if roll < 260 {
            let storm = roll < 70;
            let duration = if storm { 3_000 + roll * 4 } else { 6_000 + roll * 20 };
            self.set(
                if storm {
                    Weather::Thunder
                } else {
                    Weather::Rain
                },
                Some(duration),
            )
        } else {
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weather_name_and_transition_events_match_vanilla() {
        assert_eq!(Weather::from_name("CLEAR"), Some(Weather::Clear));
        assert_eq!(Weather::from_name("rain"), Some(Weather::Rain));
        assert_eq!(Weather::from_name("storm"), Some(Weather::Thunder));
        assert_eq!(Weather::from_name("hail"), None);
        assert_eq!(transition_events(Weather::Clear, Weather::Clear), Vec::<i32>::new());
        assert_eq!(transition_events(Weather::Clear, Weather::Rain), vec![EVENT_BEGIN_RAIN]);
        assert_eq!(
            transition_events(Weather::Clear, Weather::Thunder),
            vec![EVENT_BEGIN_RAIN, EVENT_BEGIN_THUNDER]
        );
        assert_eq!(
            transition_events(Weather::Rain, Weather::Thunder),
            vec![EVENT_BEGIN_THUNDER]
        );
        assert_eq!(
            transition_events(Weather::Thunder, Weather::Rain),
            vec![EVENT_END_THUNDER]
        );
        assert_eq!(
            transition_events(Weather::Thunder, Weather::Clear),
            vec![EVENT_END_THUNDER, EVENT_END_RAIN]
        );
        assert_eq!(current_events(Weather::Rain), vec![EVENT_BEGIN_RAIN]);
        assert_eq!(current_events(Weather::Clear), Vec::<i32>::new());
    }

    #[test]
    fn weather_expires_and_natural_cycle_respects_gamerule() {
        let mut state = WeatherState::default();
        assert_eq!(state.set(Weather::Rain, Some(2)), vec![EVENT_BEGIN_RAIN]);
        assert_eq!(state.tick(1, true, 12345), Vec::<i32>::new());
        assert_eq!(state.remaining_ticks, 1);
        assert_eq!(state.tick(2, true, 12345), vec![EVENT_END_RAIN]);
        assert_eq!(state.kind, Weather::Clear);

        // 关闭 doWeatherCycle 时自然周期不触发。
        assert!(state.tick(NATURAL_CYCLE_INTERVAL, false, 12345).is_empty());
        assert_eq!(state.kind, Weather::Clear);

        // 找到一个会触发自然天气的种子，并验证后续会到期转晴。
        let mut triggered = None;
        for seed in 0..64_i64 {
            let mut probe = WeatherState::default();
            let events = probe.tick(NATURAL_CYCLE_INTERVAL, true, seed);
            if !events.is_empty() {
                triggered = Some((seed, probe, events));
                break;
            }
        }
        let (seed, mut probe, events) = triggered.expect("some seed triggers weather");
        assert_ne!(probe.kind, Weather::Clear);
        assert!(!events.is_empty());
        let end_events = loop {
            let tick = probe.remaining_ticks;
            let emitted = probe.tick(tick, true, seed);
            if !emitted.is_empty() {
                break emitted;
            }
        };
        assert_eq!(probe.kind, Weather::Clear);
        assert_eq!(probe.remaining_ticks, 0);
        assert!(end_events.contains(&EVENT_END_RAIN));
    }
}
