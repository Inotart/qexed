//! MC Wiki 核实的三套经验公式与对齐原版 `Player.addExperience` 的状态演算。
//!
//! 所有累计/升级所需计算在 `i128` 中完成，避免 `i32::MAX` 边界溢出；
//! 结果按 `max_total_experience`（默认 `i32::MAX`）clamp。
//!
//! Wiki 来源：
//! - `Now`：<https://minecraft.wiki/w/Experience>（26.4.1 `Player.getXpNeededForNextLevel` 表与逆公式）
//! - `1.3.1`：<https://minecraft.wiki/w/Experience/Before_14w02a>
//! - `Beta 1.8`：<https://minecraft.wiki/w/Experience/Before_12w23a>

use crate::config::BuiltinFormula;
use crate::hook::XpHook;

/// 玩家经验状态：`(progress, level, total)`，与 `qexed_play_world::xp_state_for_total` 同形。
pub type XpState = (f32, i32, i32);

/// `totalExperience` 的默认上限（`i32::MAX`，对齐原版 `Mth.clamp(..., 0, Integer.MAX_VALUE)`）。
pub const VANILLA_MAX_TOTAL_EXPERIENCE: i32 = i32::MAX;

/// MC Wiki 记载的 JE 等级阈值 `238_609_312`：到达该等级时升下一级所需经验
/// `9L - 158 = 2_147_483_650` 超过 `i32::MAX`（原版 int 溢出导致经验条消失）。
/// 因此最后一个「升下一级所需仍可表示」的等级是 `238_609_311`；本实现用饱和到
/// `i32::MAX` 代替原版溢出，避免出现负数需求。
pub const JE_MAX_LEVEL_BEFORE_NEEDED_OVERFLOW: i32 = 238_609_311;
/// Wiki 原文提到的经验条消失等级（所需经验超出 32 位整数上限）。
pub const JE_WIKI_BAR_DISAPPEAR_LEVEL: i32 = 238_609_312;

impl BuiltinFormula {
    /// 升下一级所需经验，按 i128 计算（level < 0 视为 0）。
    #[must_use]
    pub fn needed_for_next_level_i128(self, level: i32) -> i128 {
        let level = i128::from(level.max(0));
        match self {
            Self::Now => {
                if level <= 15 {
                    2 * level + 7
                } else if level <= 30 {
                    5 * level - 38
                } else {
                    9 * level - 158
                }
            }
            Self::V131 => {
                if level <= 14 {
                    17
                } else if level < 30 {
                    3 * level - 28
                } else {
                    7 * level - 148
                }
            }
            // Wiki 表前 50 级逐项核对的精确等价式：floor(3.5 * L + 7) = floor(7 * (L + 2) / 2)。
            Self::Beta18 => 7 * (level + 2) / 2,
        }
    }

    /// 到达 `level` 级所需的累计经验，按 i128 精确计算。
    #[must_use]
    pub fn total_xp_for_level_i128(self, level: i32) -> i128 {
        let level = i128::from(level.max(0));
        match self {
            Self::Now => {
                if level <= 16 {
                    level * level + 6 * level
                } else if level <= 31 {
                    (5 * level * level - 81 * level + 720) / 2
                } else {
                    (9 * level * level - 325 * level + 4440) / 2
                }
            }
            Self::V131 => {
                if level <= 15 {
                    17 * level
                } else if level < 30 {
                    (3 * level * level - 59 * level + 720) / 2
                } else {
                    (7 * level * level - 303 * level + 4440) / 2
                }
            }
            // sum_{L=0}^{n-1} floor(7(L+2)/2) = ceil(7n²/4 + 5n) = (7n² + 20n + 3) / 4。
            Self::Beta18 => (7 * level * level + 20 * level + 3) / 4,
        }
    }

    /// 由累计经验精确求等级（封闭形式 + 精确整数校正 / 二分）。
    #[must_use]
    pub fn level_for_total(self, total: i32) -> i32 {
        let total_i128 = i128::from(total.max(0));
        match self {
            Self::Now => {
                // MC Wiki 三段逆公式：
                // 0..=16 (0..=352): sqrt(total + 9) - 3
                // 17..=31 (353..=1507): 81/10 + sqrt((2/5)(total - 7839/40))
                // 32+ (1508+): 325/18 + sqrt((2/9)(total - 54215/72))
                let t = f64::from(total.max(0));
                let approx = if total <= 352 {
                    (t + 9.0).sqrt() - 3.0
                } else if total <= 1507 {
                    8.1 + (0.4 * (t - 7839.0 / 40.0)).sqrt()
                } else {
                    325.0 / 18.0 + ((2.0 / 9.0) * (t - 54215.0 / 72.0)).sqrt()
                };
                let mut level = (approx.floor().max(0.0) as i64).min(i64::from(i32::MAX)) as i32;
                while level > 0 && self.total_xp_for_level_i128(level) > total_i128 {
                    level -= 1;
                }
                loop {
                    let next = level.saturating_add(1);
                    if next == level || self.total_xp_for_level_i128(next) > total_i128 {
                        break;
                    }
                    level = next;
                }
                level
            }
            // Wiki 明确注明 1.3.1 的逆公式不易写成简洁分段式；
            // 由于累计函数严格单调，用 i128 二分保证全 i32 范围精确。
            Self::V131 | Self::Beta18 => {
                let mut lo = 0i32;
                let mut hi = i32::MAX;
                while lo < hi {
                    let mid = ((i64::from(lo) + i64::from(hi) + 1) / 2) as i32;
                    if self.total_xp_for_level_i128(mid) <= total_i128 {
                        lo = mid;
                    } else {
                        hi = mid - 1;
                    }
                }
                lo
            }
        }
    }

    /// Beta 1.8 Wiki 表的精确代数逆公式 `floor((sqrt(100 + 28*total) - 10) / 7)`（供核验）。
    #[must_use]
    pub fn beta18_inverse_closed_form(total: i32) -> i32 {
        let t = f64::from(total.max(0));
        (((100.0 + 28.0 * t).sqrt() - 10.0) / 7.0).floor().max(0.0) as i32
    }

    /// 累计经验 → `(progress, level, total)`，带 `max_total_experience` clamp。
    #[must_use]
    pub fn state_for_total_with_cap(self, total: i32, max_total: i32) -> XpState {
        let total = total.clamp(0, max_total.max(0));
        let level = self.level_for_total(total);
        let into_level = (total as i128 - self.total_xp_for_level_i128(level)) as i32;
        let need = self.needed_for_next_level_i128(level).max(1) as i32;
        let progress = (into_level as f32 / need as f32).clamp(0.0, 1.0);
        (progress, level, total)
    }
}

impl XpHook for BuiltinFormula {
    fn formula_label(&self) -> String {
        (*self).label().to_string()
    }

    fn needed_for_next_level(&self, level: i32) -> i32 {
        (*self)
            .needed_for_next_level_i128(level)
            .min(i128::from(i32::MAX)) as i32
    }

    fn total_xp_for_level(&self, level: i32) -> i32 {
        (*self)
            .total_xp_for_level_i128(level)
            .min(i128::from(i32::MAX)) as i32
    }

    fn state_for_total(&self, total: i32) -> XpState {
        (*self).state_for_total_with_cap(total, VANILLA_MAX_TOTAL_EXPERIENCE)
    }

    fn add_experience(
        &self,
        total: i32,
        level: i32,
        progress: f32,
        amount: i32,
    ) -> XpState {
        (*self).add_experience_with_cap(total, level, progress, amount, VANILLA_MAX_TOTAL_EXPERIENCE)
    }

    fn give_experience_levels(
        &self,
        total: i32,
        level: i32,
        progress: f32,
        levels: i32,
    ) -> XpState {
        (*self).give_experience_levels_with_cap(
            total,
            level,
            progress,
            levels,
            VANILLA_MAX_TOTAL_EXPERIENCE,
        )
    }
}

impl BuiltinFormula {
    /// 对齐原版 `Player.addExperience`：进度累加、负数逐级扣回、`totalExperience` clamp。
    #[must_use]
    pub fn add_experience_with_cap(
        self,
        total: i32,
        level: i32,
        progress: f32,
        amount: i32,
        max_total: i32,
    ) -> XpState {
        default_add_experience_with_cap(&self, total, level, progress, amount, max_total)
    }

    /// 对齐原版 `Player.giveExperienceLevels`：等级饱和加、进度归零、累计同步。
    #[must_use]
    pub fn give_experience_levels_with_cap(
        self,
        total: i32,
        level: i32,
        progress: f32,
        levels: i32,
        max_total: i32,
    ) -> XpState {
        default_give_experience_levels_with_cap(&self, total, level, progress, levels, max_total)
    }
}

/// 任意 `XpHook` 的通用累计经验 → 状态实现（以 `total_xp_for_level` 单调为前提）。
///
/// 内置公式请改用 [`BuiltinFormula::state_for_total_with_cap`]（精确封闭形式 / 二分）。
#[must_use]
pub fn default_state_for_total(hook: &(impl XpHook + ?Sized), total: i32) -> XpState {
    let total = total.max(0);
    let target = i128::from(total);
    let mut lo = 0i32;
    let mut hi = i32::MAX;
    while lo < hi {
        let mid = ((i64::from(lo) + i64::from(hi) + 1) / 2) as i32;
        if i128::from(hook.total_xp_for_level(mid)) <= target {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let base = hook.total_xp_for_level(lo);
    let into_level = (total - base).max(0);
    let need = hook.needed_for_next_level(lo).max(1);
    let progress = (into_level as f32 / need as f32).clamp(0.0, 1.0);
    (progress, lo, total)
}

/// 任意 `XpHook` 的通用 `Player.addExperience` 演算（上限 `i32::MAX`）。
#[must_use]
pub fn default_add_experience(
    hook: &(impl XpHook + ?Sized),
    total: i32,
    level: i32,
    progress: f32,
    amount: i32,
) -> XpState {
    default_add_experience_with_cap(
        hook,
        total,
        level,
        progress,
        amount,
        VANILLA_MAX_TOTAL_EXPERIENCE,
    )
}

/// 带 `max_total_experience` 的 `Player.addExperience` 演算。
///
/// - `totalExperience` 按 `[0, max_total]` clamp（原版为 `[0, i32::MAX]`）；
/// - 正向经验按当前等级所需逐级累加并升级；
/// - 负向经验先扣当前等级内进度，耗尽后逐级回退（最低 0 级）；
/// - `level` / `progress` 为调用方当前状态；若 `level` 与 `state_for_total(total)` 不一致，
///   以 `total` 为权威重建状态。
#[must_use]
pub fn default_add_experience_with_cap(
    hook: &(impl XpHook + ?Sized),
    total: i32,
    level: i32,
    progress: f32,
    amount: i32,
    max_total: i32,
) -> XpState {
    let max_total = max_total.max(0);
    let old_total = total.clamp(0, max_total);
    let new_total = (i64::from(total) + i64::from(amount)).clamp(0, i64::from(max_total)) as i32;
    // 与 clamp 后的 totalExperience 同步，避免上限截断后等级/进度越过 total 所能表示的状态。
    let mut remaining = i64::from(new_total) - i64::from(old_total);
    let (canonical_progress, canonical_level, _) = hook.state_for_total(old_total);

    let mut current_level = level.max(0);
    let mut bar_xp = if current_level == canonical_level {
        let need = i64::from(hook.needed_for_next_level(current_level).max(1));
        ((progress.clamp(0.0, 1.0) * need as f32).floor() as i64).clamp(0, need)
    } else {
        let need = i64::from(hook.needed_for_next_level(canonical_level).max(1));
        ((canonical_progress * need as f32).floor() as i64).clamp(0, need)
    };
    if current_level != canonical_level {
        current_level = canonical_level;
    }

    while remaining > 0 {
        let need = i64::from(hook.needed_for_next_level(current_level).max(1));
        let space = (need - bar_xp).max(1);
        if remaining < space {
            bar_xp += remaining;
            remaining = 0;
        } else {
            remaining -= space;
            current_level = current_level.saturating_add(1);
            bar_xp = 0;
        }
    }
    while remaining < 0 {
        if current_level == 0 && bar_xp == 0 {
            break;
        }
        if bar_xp == 0 {
            current_level = current_level.saturating_sub(1);
            bar_xp = i64::from(hook.needed_for_next_level(current_level).max(1));
        }
        let take = (-remaining).min(bar_xp);
        bar_xp -= take;
        remaining += take;
    }

    let need = i64::from(hook.needed_for_next_level(current_level).max(1));
    let progress = (bar_xp as f32 / need as f32).clamp(0.0, 1.0);
    (progress, current_level, new_total)
}

/// 带 `max_total_experience` 的 `Player.giveExperienceLevels` 演算（等级饱和加）。
#[must_use]
pub fn default_give_experience_levels_with_cap(
    hook: &(impl XpHook + ?Sized),
    _total: i32,
    level: i32,
    _progress: f32,
    levels: i32,
    max_total: i32,
) -> XpState {
    let max_total = max_total.max(0);
    let target = level.max(0).saturating_add(levels).max(0);
    let target_total = hook.total_xp_for_level(target).clamp(0, max_total);
    // 若上限截断导致目标等级不可表示，以 total 对应的可达状态为准。
    if hook.state_for_total(target_total).1 != target {
        return hook.state_for_total(target_total);
    }
    (0.0, target, target_total)
}
