//! 26.4.1 原版天气状态机。
//!
//! 常量与周期均取自 `joined-26.4.1.jar` 字节码：
//! - `net.minecraft.server.level.ServerLevel` 静态初始化：
//!   `RAIN_DELAY = UniformInt.of(12000, 180000)`、
//!   `RAIN_DURATION = UniformInt.of(12000, 24000)`、
//!   `THUNDER_DELAY = UniformInt.of(12000, 180000)`、
//!   `THUNDER_DURATION = UniformInt.of(3600, 15600)`；
//! - `ServerLevel#advanceWeatherCycle`：雨/雷霆强度每 tick ±`0.01f`，clamp 到 `[0, 1]`；
//! - `net.minecraft.world.level.saveddata.WeatherData`：
//!   `clear_weather_time` / `rain_time` / `thunder_time` / `raining` / `thundering`；
//! - `net.minecraft.server.commands.WeatherCommand`：
//!   `/weather clear|rain|thunder [duration]`，缺省时长分别取
//!   `RAIN_DELAY` / `RAIN_DURATION` / `THUNDER_DURATION`。
//!
//! 本状态机提供固定 seed 的确定性随机源，以便测试随机切换边界；
//! 生物群系降雪与维度天气准入通过宿主接口 [`WeatherHost`] 注入。

use crate::codec::{WeatherEvent, WeatherFrame};
use crate::config::WeatherConfig;

/// 每游戏秒 tick 数。
pub const TICKS_PER_SECOND: u64 = 20;
/// `ServerLevel.RAIN_DELAY` 下界（tick）。
pub const RAIN_DELAY_MIN: u64 = 12_000;
/// `ServerLevel.RAIN_DELAY` 上界（tick）。
pub const RAIN_DELAY_MAX: u64 = 180_000;
/// `ServerLevel.RAIN_DURATION` 下界（tick）。
pub const RAIN_DURATION_MIN: u64 = 12_000;
/// `ServerLevel.RAIN_DURATION` 上界（tick）。
pub const RAIN_DURATION_MAX: u64 = 24_000;
/// `ServerLevel.THUNDER_DELAY` 下界（tick）。
pub const THUNDER_DELAY_MIN: u64 = 12_000;
/// `ServerLevel.THUNDER_DELAY` 上界（tick）。
pub const THUNDER_DELAY_MAX: u64 = 180_000;
/// `ServerLevel.THUNDER_DURATION` 下界（tick）。
pub const THUNDER_DURATION_MIN: u64 = 3_600;
/// `ServerLevel.THUNDER_DURATION` 上界（tick）。
pub const THUNDER_DURATION_MAX: u64 = 15_600;
/// `ServerLevel#advanceWeatherCycle` 每 tick 强度插值步长。
pub const WEATHER_INTENSITY_STEP: f32 = 0.01;

/// 原版天气种类（与 `qexed_play_env::weather::Weather` 口径一致）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Weather {
    Clear,
    Rain,
    Thunder,
}

impl Weather {
    /// 解析 `/weather` 参数名（大小写不敏感，含原版别名 `sun`/`storm`）。
    #[must_use]
    pub fn from_name(raw: &str) -> Option<Self> {
        match raw.to_ascii_lowercase().as_str() {
            "clear" | "sun" => Some(Self::Clear),
            "rain" => Some(Self::Rain),
            "thunder" | "storm" => Some(Self::Thunder),
            _ => None,
        }
    }

    /// 原版字面量名称。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Clear => "clear",
            Self::Rain => "rain",
            Self::Thunder => "thunder",
        }
    }

    /// 是否处于降雨态（雷暴同样降雨）。
    #[must_use]
    pub const fn is_raining(self) -> bool {
        !matches!(self, Self::Clear)
    }

    /// 是否处于雷暴态。
    #[must_use]
    pub const fn is_thundering(self) -> bool {
        matches!(self, Self::Thunder)
    }
}

/// 固定种子确定性伪随机源（SplitMix64），用于 `UniformInt` 区间采样。
#[derive(Debug, Clone)]
pub struct WeatherRng {
    state: u64,
}

impl WeatherRng {
    /// 以指定种子创建随机源。
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// 当前内部状态（便于测试断言确定性）。
    #[must_use]
    pub const fn state(&self) -> u64 {
        self.state
    }

    /// 下一个 `u64` 伪随机数。
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut x = self.state;
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^ (x >> 31)
    }

    /// 闭区间 `[min, max]` 均匀采样（对齐 `UniformInt.sample`）。
    pub fn uniform(&mut self, min: u64, max: u64) -> u64 {
        assert!(min <= max, "invalid uniform range {min}..={max}");
        let span = max - min + 1;
        min + (self.next_u64() % span)
    }
}

/// 宿主天气环境接口：维度准入与生物群系降雪形态。
pub trait WeatherHost: Send + Sync {
    /// 原版 `Level::canHaveWeather`：下界/末地无天气。
    fn can_have_weather(&self, dimension: &str) -> bool {
        !matches!(dimension, "minecraft:the_nether" | "minecraft:the_end")
    }

    /// 生物群系是否以降雪代替降雨（由宿主按实际生物群系实现）。
    fn has_snow_precipitation(&self, biome: &str) -> bool {
        let _ = biome;
        false
    }
}

/// 默认宿主实现：仅按维度判定准入，不假定任何降雪生物群系。
#[derive(Debug, Default, Clone, Copy)]
pub struct DefaultWeatherHost;

impl WeatherHost for DefaultWeatherHost {}

/// 天气只读快照。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeatherSnapshot {
    pub kind: Weather,
    /// 当前天气剩余 tick；`Clear` 时表示距离下次自然天气的 tick。
    pub remaining_ticks: u64,
    /// 客户端雨强 `[0, 1]`。
    pub rain_level: f32,
    /// 客户端雷霆强度 `[0, 1]`。
    pub thunder_level: f32,
}

/// 一次天气变更/推进产生的 779 帧与最新状态。
#[derive(Debug, Clone, PartialEq)]
pub struct WeatherTransition {
    pub frames: Vec<WeatherFrame>,
    pub state: WeatherSnapshot,
}

impl WeatherTransition {
    /// 编码产生的全部 779 帧。
    #[must_use]
    pub fn encode_frames(&self) -> Vec<Vec<u8>> {
        self.frames.iter().map(|frame| frame.encode()).collect()
    }
}

/// 纯天气状态机（无 I/O、无全局状态，固定 seed 完全确定）。
#[derive(Debug, Clone, PartialEq)]
pub struct WeatherState {
    kind: Weather,
    remaining_ticks: u64,
    rain_level: f32,
    thunder_level: f32,
    config: WeatherConfig,
}

impl Default for WeatherState {
    fn default() -> Self {
        Self::new(WeatherConfig::default())
    }
}

impl WeatherState {
    /// 以配置创建初始晴天状态机。
    #[must_use]
    pub fn new(config: WeatherConfig) -> Self {
        Self {
            kind: Weather::Clear,
            remaining_ticks: if config.natural_cycle {
                WeatherRng::new(config.seed).uniform(RAIN_DELAY_MIN, RAIN_DELAY_MAX)
            } else {
                0
            },
            rain_level: 0.0,
            thunder_level: 0.0,
            config,
        }
    }

    /// 更新配置（不影响当前天气种类，仅影响后续周期与插值行为）。
    pub fn set_config(&mut self, config: WeatherConfig) {
        self.config = config;
    }

    /// 当前生效配置。
    #[must_use]
    pub const fn config(&self) -> &WeatherConfig {
        &self.config
    }

    /// 设置当前天气剩余 tick（测试/种子初始化用）。
    pub fn set_remaining_ticks(&mut self, ticks: u64) {
        self.remaining_ticks = ticks;
    }

    /// 当前快照。
    #[must_use]
    pub const fn snapshot(&self) -> WeatherSnapshot {
        WeatherSnapshot {
            kind: self.kind,
            remaining_ticks: self.remaining_ticks,
            rain_level: self.rain_level,
            thunder_level: self.thunder_level,
        }
    }

    /// 当前天气种类。
    #[must_use]
    pub const fn kind(&self) -> Weather {
        self.kind
    }

    /// 当前剩余 tick。
    #[must_use]
    pub const fn remaining_ticks(&self) -> u64 {
        self.remaining_ticks
    }

    /// 当前雨强。
    #[must_use]
    pub const fn rain_level(&self) -> f32 {
        self.rain_level
    }

    /// 当前雷霆强度。
    #[must_use]
    pub const fn thunder_level(&self) -> f32 {
        self.thunder_level
    }

    /// 设置天气与持续时间，返回需要广播的 779 帧与最新状态。
    ///
    /// - `ticks = None` 时按原版 `WeatherCommand` 对应区间采样：
    ///   `Clear` → `RAIN_DELAY`，`Rain` → `RAIN_DURATION`，`Thunder` → `THUNDER_DURATION`；
    /// - `Clear` 立即停雨（雨/雷霆强度归零，并发送 `STOP_RAINING` + 强度 0 帧），
    ///   规避 26.4.1 `STOP_RAINING` 客户端 `setRainLevel(1.0F)` 的倒置语义；
    /// - `Rain`/`Thunder` 从 `0.0` 起每 tick 以 `0.01` 插值到 `1.0`；
    /// - `remaining_ticks` 在 `Clear` 时表示距离下一次自然天气的 tick。
    pub fn set_weather(
        &mut self,
        kind: Weather,
        ticks: Option<u64>,
        rng: &mut WeatherRng,
    ) -> WeatherTransition {
        let from = self.kind;
        let duration = match (kind, ticks) {
            (Weather::Clear, Some(ticks)) => ticks,
            (Weather::Clear, None) => rng.uniform(RAIN_DELAY_MIN, RAIN_DELAY_MAX),
            (Weather::Rain, Some(ticks)) => ticks.max(1),
            (Weather::Rain, None) => rng.uniform(RAIN_DURATION_MIN, RAIN_DURATION_MAX),
            (Weather::Thunder, Some(ticks)) => ticks.max(1),
            (Weather::Thunder, None) => rng.uniform(THUNDER_DURATION_MIN, THUNDER_DURATION_MAX),
        };
        self.kind = kind;
        self.remaining_ticks = duration;

        let mut frames = Vec::new();
        if kind == Weather::Clear {
            let old_rain = self.rain_level;
            let old_thunder = self.thunder_level;
            // 立即停雨：显式 /weather clear 不等待 100 tick 淡出。
            self.rain_level = 0.0;
            self.thunder_level = 0.0;
            if from != Weather::Clear {
                frames.push(WeatherFrame::new(WeatherEvent::StopRaining));
            }
            if from != Weather::Clear || old_rain != 0.0 {
                frames.push(WeatherFrame::new(WeatherEvent::RainLevelChange(0.0)));
            }
            if from != Weather::Clear || old_thunder != 0.0 {
                frames.push(WeatherFrame::new(WeatherEvent::ThunderLevelChange(0.0)));
            }
        } else {
            if from == Weather::Clear {
                frames.push(WeatherFrame::new(WeatherEvent::StartRaining));
                self.rain_level = 0.0;
                self.thunder_level = 0.0;
                frames.push(WeatherFrame::new(WeatherEvent::RainLevelChange(0.0)));
                frames.push(WeatherFrame::new(WeatherEvent::ThunderLevelChange(0.0)));
            }
            if kind == Weather::Rain && self.thunder_level != 0.0 {
                self.thunder_level = 0.0;
                frames.push(WeatherFrame::new(WeatherEvent::ThunderLevelChange(0.0)));
            }
        }
        WeatherTransition {
            frames,
            state: self.snapshot(),
        }
    }

    /// 推进 1 tick：倒计时、自然天气切换与雨/雷霆强度插值。
    pub fn tick(&mut self, rng: &mut WeatherRng) -> WeatherTransition {
        let mut frames = Vec::new();
        if self.config.do_weather_cycle && self.config.natural_cycle && self.remaining_ticks > 0 {
            self.remaining_ticks -= 1;
            if self.remaining_ticks == 0 {
                match self.kind {
                    Weather::Clear => {
                        let thunder = rng.uniform(0, 99) < u64::from(self.config.thunder_chance_pct);
                        let next = if thunder { Weather::Thunder } else { Weather::Rain };
                        frames.extend(self.set_weather(next, None, rng).frames);
                    }
                    Weather::Rain | Weather::Thunder => {
                        // 原版 rain_time / thunder_time 到期后回到晴天，重置下次晴天时长。
                        frames.extend(
                            self.set_weather(Weather::Clear, Some(rng.uniform(RAIN_DELAY_MIN, RAIN_DELAY_MAX)), rng)
                                .frames,
                        );
                    }
                }
            }
        }

        let old_rain = self.rain_level;
        let old_thunder = self.thunder_level;
        let target_rain = if self.kind == Weather::Clear { 0.0 } else { 1.0 };
        let target_thunder = if self.kind == Weather::Thunder { 1.0 } else { 0.0 };
        self.rain_level = step_toward(self.rain_level, target_rain);
        self.thunder_level = step_toward(self.thunder_level, target_thunder);
        if self.rain_level != old_rain {
            frames.push(WeatherFrame::new(WeatherEvent::RainLevelChange(self.rain_level)));
        }
        if self.thunder_level != old_thunder {
            frames.push(WeatherFrame::new(WeatherEvent::ThunderLevelChange(self.thunder_level)));
        }
        WeatherTransition {
            frames,
            state: self.snapshot(),
        }
    }

    /// 玩家入服时同步当前天气所需的 779 帧。
    #[must_use]
    pub fn frames_for_join(&self) -> Vec<WeatherFrame> {
        let mut frames = Vec::new();
        frames.push(WeatherFrame::new(if self.kind == Weather::Clear {
            WeatherEvent::StopRaining
        } else {
            WeatherEvent::StartRaining
        }));
        frames.push(WeatherFrame::new(WeatherEvent::RainLevelChange(self.rain_level)));
        frames.push(WeatherFrame::new(WeatherEvent::ThunderLevelChange(self.thunder_level)));
        frames
    }

    /// 当前天气是否以降雪形式降水（由宿主决定生物群系/维度）。
    #[must_use]
    pub fn precipitation_is_snow(
        &self,
        host: &dyn WeatherHost,
        dimension: &str,
        biome: &str,
    ) -> bool {
        self.kind.is_raining()
            && host.can_have_weather(dimension)
            && host.has_snow_precipitation(biome)
    }
}

fn step_toward(current: f32, target: f32) -> f32 {
    if (current - target).abs() <= WEATHER_INTENSITY_STEP {
        target
    } else if current < target {
        (current + WEATHER_INTENSITY_STEP).min(1.0)
    } else {
        (current - WEATHER_INTENSITY_STEP).max(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vanilla_26_4_1_intervals_match_server_level_bytecode() {
        assert_eq!((RAIN_DELAY_MIN, RAIN_DELAY_MAX), (12_000, 180_000));
        assert_eq!((RAIN_DURATION_MIN, RAIN_DURATION_MAX), (12_000, 24_000));
        assert_eq!((THUNDER_DELAY_MIN, THUNDER_DELAY_MAX), (12_000, 180_000));
        assert_eq!((THUNDER_DURATION_MIN, THUNDER_DURATION_MAX), (3_600, 15_600));
        assert_eq!(WEATHER_INTENSITY_STEP, 0.01);

        let mut rng = WeatherRng::new(2641);
        for _ in 0..500 {
            assert!((RAIN_DELAY_MIN..=RAIN_DELAY_MAX).contains(&rng.uniform(RAIN_DELAY_MIN, RAIN_DELAY_MAX)));
            assert!((RAIN_DURATION_MIN..=RAIN_DURATION_MAX).contains(&rng.uniform(RAIN_DURATION_MIN, RAIN_DURATION_MAX)));
            assert!((THUNDER_DELAY_MIN..=THUNDER_DELAY_MAX).contains(&rng.uniform(THUNDER_DELAY_MIN, THUNDER_DELAY_MAX)));
            assert!((THUNDER_DURATION_MIN..=THUNDER_DURATION_MAX).contains(&rng.uniform(THUNDER_DURATION_MIN, THUNDER_DURATION_MAX)));
        }
    }
}
