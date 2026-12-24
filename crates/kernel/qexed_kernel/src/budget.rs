//! 每插件预算与看门狗计数（tick 耗时 / 热事件回调次数）。

/// 默认每 tick 预算（毫秒）。
pub const DEFAULT_TICK_BUDGET_MS: f32 = 2.0;

/// 每插件预算状态。
#[derive(Debug, Clone, PartialEq)]
pub struct PluginBudget {
    /// 每 tick 毫秒预算；`None` 使用 [`DEFAULT_TICK_BUDGET_MS`]。
    pub tick_budget_ms: f32,
    /// 每 tick 热事件回调预算；`None` 不限制。
    pub hot_event_budget: Option<u32>,
    /// 本 tick 已使用毫秒。
    pub used_ms: f32,
    /// 本 tick 已触发热事件回调次数。
    pub hot_events: u32,
    /// 本 tick 是否超预算。
    pub last_tick_exceeded: bool,
    /// 累计超预算次数。
    pub violations: u64,
    /// 已统计 tick 次数。
    pub tick_samples: u64,
}

impl Default for PluginBudget {
    fn default() -> Self {
        Self::new(None, None)
    }
}

impl PluginBudget {
    /// 由能力清单创建预算。
    pub fn new(tick_budget_ms: Option<f32>, hot_event_budget: Option<u32>) -> Self {
        Self {
            tick_budget_ms: tick_budget_ms.unwrap_or(DEFAULT_TICK_BUDGET_MS),
            hot_event_budget,
            used_ms: 0.0,
            hot_events: 0,
            last_tick_exceeded: false,
            violations: 0,
            tick_samples: 0,
        }
    }

    /// 记录一次 tick 耗时；返回是否超预算。
    pub fn record_tick(&mut self, elapsed_ms: f32) -> bool {
        self.used_ms += elapsed_ms.max(0.0);
        self.tick_samples += 1;
        let exceeded = self.used_ms > self.tick_budget_ms;
        if exceeded {
            self.last_tick_exceeded = true;
            self.violations += 1;
        }
        exceeded
    }

    /// 记录本 tick 热事件回调次数；返回是否超预算。
    pub fn record_hot_events(&mut self, count: u32) -> bool {
        self.hot_events = self.hot_events.saturating_add(count);
        let exceeded = self
            .hot_event_budget
            .is_some_and(|budget| self.hot_events > budget);
        if exceeded {
            self.last_tick_exceeded = true;
            self.violations += 1;
        }
        exceeded
    }

    /// 本 tick 是否超预算。
    pub fn exceeded(&self) -> bool {
        self.last_tick_exceeded
    }

    /// tick 边界重置本 tick 使用量（保留累计违规计数）。
    pub fn reset_tick(&mut self) {
        self.used_ms = 0.0;
        self.hot_events = 0;
        self.last_tick_exceeded = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budget_tracks_tick_and_hot_event_violations() {
        let mut budget = PluginBudget::new(Some(2.0), Some(10));
        assert!(!budget.record_tick(1.5));
        assert!(budget.record_tick(1.0));
        assert!(budget.exceeded());
        assert_eq!(budget.violations, 1);
        budget.reset_tick();
        assert!(!budget.exceeded());
        assert!(!budget.record_hot_events(10));
        assert!(budget.record_hot_events(1));
        assert_eq!(budget.violations, 2);
    }
}
