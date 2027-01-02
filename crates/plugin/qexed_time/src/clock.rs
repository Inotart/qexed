//! 原版 Minecraft 游戏时间模型（26.4.1 / Wiki Daylight cycle）。
//!
//! - `game_time`：世界自创建以来的总 tick（单调，对应 `LevelData#gameTime`，
//!   `/time query game`）；`day = game_time / 24000`（向下取整，`/time query day`）。
//! - `day_time`：`game_time % 24000`（0..=23999，对应 `LevelData#dayTime`，
//!   `/time query daytime`；原版 0=日出、6000=正午、12000=日落、18000=午夜）。
//! - `/time set <ticks>` 对应 `TimeCommand#setTime` + `ServerLevel#setDayTime`：
//!   **保持天数不变**，只把 `day_time` 置为目标值，即 `game_time = day * 24000 + ticks`。
//! - `/time add <delta>` 在 `game_time` 上累加 delta，自然跨天并同步 `day_time`。
//! - `advance_time` 对应 gamerule `doDaylightCycle`：仅门控自然 tick 推进；
//!   由指令/服务发起的 set/add 始终生效（与原版一致）。
//! - `tick_rate` 对应 26.4.1 `ClockNetworkState.rate`（默认 `1.0`；`doDaylightCycle=false`
//!   时下发 `0.0`），供客户端平滑插值。

use crate::codec::{OVERWORLD_CLOCK_ID, SetTimePacket, WorldClockState};

/// 原版一个完整昼夜周期的 tick 数。
pub const TICKS_PER_DAY: i64 = 24_000;
/// `/time set day` 的目标 day_time（1000，日出后不久）。
pub const PRESET_DAY: i64 = 1_000;
/// `/time set noon` 的目标 day_time（6000，正午）。
pub const PRESET_NOON: i64 = 6_000;
/// `/time set night` / `sunset` 的目标 day_time（13000，入夜）。
pub const PRESET_NIGHT: i64 = 13_000;
/// `/time set midnight` 的目标 day_time（18000，午夜）。
pub const PRESET_MIDNIGHT: i64 = 18_000;
/// `/time set sunrise` 的目标 day_time（23000，兼容旧别名）。
pub const PRESET_SUNRISE: i64 = 23_000;
/// 26.4.1 时钟默认推进速率。
pub const DEFAULT_TICK_RATE: f32 = 1.0;
/// 配置允许的最大时钟速率（防御式上限）。
pub const MAX_TICK_RATE: f32 = 100.0;

/// `/time set` 的时间预设或原始 tick 数。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TimePreset {
    Day,
    Noon,
    Night,
    Midnight,
    /// 显式 tick 数（可为负，按原版取模归一到 0..24000）。
    Ticks(i64),
}

impl TimePreset {
    /// 解析预设名或 i64 tick 字面量（大小写不敏感；`day`/`noon`/`night`/`midnight`，
    /// 并兼容既有 `commands.rs` 的 `morning`/`sunset`/`sunrise` 别名）。
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "day" | "morning" => Some(Self::Day),
            "noon" => Some(Self::Noon),
            "night" | "sunset" => Some(Self::Night),
            "midnight" => Some(Self::Midnight),
            "sunrise" => Some(Self::Ticks(PRESET_SUNRISE)),
            other => other.parse::<i64>().ok().map(Self::Ticks),
        }
    }

    /// 归一到 `0..TICKS_PER_DAY` 的目标 `day_time`。
    #[must_use]
    pub fn day_time(self) -> i64 {
        let raw = match self {
            Self::Day => PRESET_DAY,
            Self::Noon => PRESET_NOON,
            Self::Night => PRESET_NIGHT,
            Self::Midnight => PRESET_MIDNIGHT,
            Self::Ticks(ticks) => ticks,
        };
        normalize_day_time(raw)
    }
}

/// `/time query` 的查询维度。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TimeQuery {
    /// 已经过的天数（`game_time / 24000`）。
    Day,
    /// 当前 day_time（`game_time % 24000`），也是无参数 `/time query` 的默认值。
    DayTime,
    /// 世界总 tick（`game_time`）。
    Game,
}

impl TimeQuery {
    /// 解析 `day` / `daytime` / `game`（大小写不敏感）。
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "day" => Some(Self::Day),
            "daytime" | "day_time" => Some(Self::DayTime),
            "game" => Some(Self::Game),
            _ => None,
        }
    }
}

/// 时间只读快照（用于监听器通知与跨插件查询）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimeSnapshot {
    pub game_time: i64,
    pub day_time: i64,
    pub day: i64,
    pub tick_rate: f32,
    pub advance_time: bool,
}

impl TimeSnapshot {
    /// 按查询维度取出数值。
    #[must_use]
    pub fn query(self, kind: TimeQuery) -> i64 {
        match kind {
            TimeQuery::Day => self.day,
            TimeQuery::DayTime => self.day_time,
            TimeQuery::Game => self.game_time,
        }
    }
}

/// 将任意 tick 归一到 `0..TICKS_PER_DAY`。
#[must_use]
pub fn normalize_day_time(ticks: i64) -> i64 {
    ticks.rem_euclid(TICKS_PER_DAY)
}

/// 由总 tick 计算天数（`game_time / 24000`，向下取整）。
#[must_use]
pub fn day_of(game_time: i64) -> i64 {
    game_time.div_euclid(TICKS_PER_DAY)
}

/// 规范化时钟速率：非有限值或非正值回退 [`DEFAULT_TICK_RATE`]，并夹取到 `MAX_TICK_RATE`。
#[must_use]
pub fn normalize_tick_rate(rate: f32) -> f32 {
    if !rate.is_finite() || rate <= 0.0 {
        DEFAULT_TICK_RATE
    } else {
        rate.min(MAX_TICK_RATE)
    }
}

/// 权威世界时钟：所有 set/add/query/tick 与 779 帧生成的唯一数据源。
#[derive(Debug, Clone, PartialEq)]
pub struct WorldClock {
    game_time: i64,
    tick_rate: f32,
    advance_time: bool,
}

impl Default for WorldClock {
    fn default() -> Self {
        Self::new(0)
    }
}

impl WorldClock {
    /// 以给定 `game_time` 创建时钟（负值夹取到 0），默认 `tick_rate = 1.0`、
    /// `advance_time = true`（原版 `doDaylightCycle` 默认开启）。
    #[must_use]
    pub fn new(game_time: i64) -> Self {
        Self {
            game_time: game_time.max(0),
            tick_rate: DEFAULT_TICK_RATE,
            advance_time: true,
        }
    }

    /// 设置时钟速率（经 [`normalize_tick_rate`] 规范化）。
    #[must_use]
    pub fn with_tick_rate(mut self, rate: f32) -> Self {
        self.tick_rate = normalize_tick_rate(rate);
        self
    }

    /// 设置 `doDaylightCycle` 语义。
    #[must_use]
    pub fn with_advance_time(mut self, advance_time: bool) -> Self {
        self.advance_time = advance_time;
        self
    }

    /// 当前总游戏时间（tick）。
    #[must_use]
    pub fn game_time(&self) -> i64 {
        self.game_time
    }

    /// 当前 `day_time`（`0..TICKS_PER_DAY`）。
    #[must_use]
    pub fn day_time(&self) -> i64 {
        normalize_day_time(self.game_time)
    }

    /// 当前天数（`game_time / TICKS_PER_DAY`）。
    #[must_use]
    pub fn day(&self) -> i64 {
        day_of(self.game_time)
    }

    /// 时钟插值速率（对应 `ClockNetworkState.rate`）。
    #[must_use]
    pub fn tick_rate(&self) -> f32 {
        self.tick_rate
    }

    /// `advance_time` gamerule 状态。
    #[must_use]
    pub fn advance_time(&self) -> bool {
        self.advance_time
    }

    /// 更新时钟速率（返回规范化后的值）。
    pub fn set_tick_rate(&mut self, rate: f32) -> f32 {
        self.tick_rate = normalize_tick_rate(rate);
        self.tick_rate
    }

    /// 更新 `advance_time` gamerule。
    pub fn set_advance_time(&mut self, advance_time: bool) {
        self.advance_time = advance_time;
    }

    /// 直接设置总 `game_time`（供存档恢复与配置初始化；负值夹取到 0）。
    pub fn set_game_time(&mut self, game_time: i64) -> i64 {
        self.game_time = game_time.max(0);
        self.game_time
    }

    /// `/time set`：保持 `day` 不变，仅把 `day_time` 置为 `preset.day_time()`；
    /// 返回新的 `day_time`。
    pub fn set(&mut self, preset: TimePreset) -> i64 {
        let day_time = preset.day_time();
        let base = self.day().saturating_mul(TICKS_PER_DAY);
        self.game_time = base.saturating_add(day_time);
        day_time
    }

    /// `/time add`：在总 `game_time` 上累加 `delta`（允许负数跨天），
    /// 返回新的 `game_time`。
    pub fn add(&mut self, delta: i64) -> i64 {
        self.game_time = self.game_time.saturating_add(delta).max(0);
        self.game_time
    }

    /// 自然推进 1 tick；`advance_time = false` 时冻结（返回当前 `game_time`）。
    pub fn tick(&mut self) -> i64 {
        self.advance(1)
    }

    /// 自然推进 `delta` tick；`advance_time = false` 时冻结。
    pub fn advance(&mut self, delta: i64) -> i64 {
        if self.advance_time {
            self.add(delta)
        } else {
            self.game_time
        }
    }

    /// `/time query` 对应维度的值。
    #[must_use]
    pub fn query(&self, kind: TimeQuery) -> i64 {
        match kind {
            TimeQuery::Day => self.day(),
            TimeQuery::DayTime => self.day_time(),
            TimeQuery::Game => self.game_time(),
        }
    }

    /// 当前只读快照。
    #[must_use]
    pub fn snapshot(&self) -> TimeSnapshot {
        TimeSnapshot {
            game_time: self.game_time,
            day_time: self.day_time(),
            day: self.day(),
            tick_rate: self.tick_rate,
            advance_time: self.advance_time,
        }
    }

    /// 构造 26.4.1 `SetTimePacket`（overworld clock，`partial_tick = 0.0`；
    /// `doDaylightCycle=false` 时 `rate = 0.0`）。
    #[must_use]
    pub fn set_time_packet(&self) -> SetTimePacket {
        SetTimePacket {
            game_time: self.game_time,
            world_clock: Some(self.world_clock_state()),
            additional_clocks: Vec::new(),
        }
    }

    /// 构造 26.4.1 `ClockNetworkState`（主世界 holder id = 0）。
    #[must_use]
    pub fn world_clock_state(&self) -> WorldClockState {
        WorldClockState {
            clock_id: OVERWORLD_CLOCK_ID,
            total_ticks: self.game_time,
            partial_tick: 0.0,
            rate: if self.advance_time { self.tick_rate } else { 0.0 },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_and_day_time_normalization() {
        assert_eq!(TimePreset::parse("DAY"), Some(TimePreset::Day));
        assert_eq!(TimePreset::parse("noon").unwrap().day_time(), PRESET_NOON);
        assert_eq!(TimePreset::parse("night").unwrap().day_time(), PRESET_NIGHT);
        assert_eq!(TimePreset::parse("midnight").unwrap().day_time(), PRESET_MIDNIGHT);
        assert_eq!(TimePreset::parse("24001").unwrap().day_time(), 1);
        assert_eq!(TimePreset::parse("-1").unwrap().day_time(), 23999);
        assert_eq!(TimePreset::parse("bogus"), None);
        assert_eq!(TimeQuery::parse("day"), Some(TimeQuery::Day));
        assert_eq!(TimeQuery::parse("daytime"), Some(TimeQuery::DayTime));
        assert_eq!(TimeQuery::parse("game"), Some(TimeQuery::Game));
        assert_eq!(TimeQuery::parse("other"), None);
    }

    #[test]
    fn set_preserves_day_and_add_crosses_boundaries() {
        let mut clock = WorldClock::new(3 * TICKS_PER_DAY + 23_950);
        assert_eq!(clock.day(), 3);
        assert_eq!(clock.day_time(), 23_950);
        assert_eq!(clock.add(100), 4 * TICKS_PER_DAY + 50);
        assert_eq!(clock.day(), 4);
        assert_eq!(clock.day_time(), 50);
        assert_eq!(clock.set(TimePreset::Day), PRESET_DAY);
        assert_eq!(clock.game_time(), 4 * TICKS_PER_DAY + PRESET_DAY);
        assert_eq!(clock.day(), 4);
        assert_eq!(clock.add(-1000), 4 * TICKS_PER_DAY);
        assert_eq!(clock.add(-1), 3 * TICKS_PER_DAY + 23_999);
        assert_eq!((clock.day(), clock.day_time()), (3, 23_999));
    }
}
