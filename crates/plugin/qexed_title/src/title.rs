//! 每玩家标题状态机（对齐 26.4.1 `net.minecraft.client.gui.Hud` 的字段与计时）。
//!
//! 原版 `Hud` 语义（`javap -c -p` 逐字段核实）：
//! - 默认时长 `titleFadeInTime = 10`、`titleStayTime = 70`、`titleFadeOutTime = 20`；
//! - `setTitle(Component)`：`title = component`，`titleTime = fadeIn + stay + fadeOut`（重启动画）；
//! - `setSubtitle(Component)`：仅设置 `subtitle`，**不重启** `titleTime`；
//! - `setTimes(fadeIn, stay, fadeOut)`：负数字段忽略；若 `titleTime > 0` 则重置为三项之和；
//! - `setOverlayMessage(Component, false)`（actionbar）：`overlayMessageTime = 60`，逐 tick 递减；
//! - `clearTitles()`：`title = null`、`subtitle = null`、`titleTime = 0`，**不重置时长**、不清除 actionbar；
//! - `resetTitleTimes()`：时长恢复 10/70/20（对应 `ClientboundClearTitlesPacket(true)` 的
//!   `clearTitles()` + `resetTitleTimes()`）；
//! - 每 tick `titleTime--` / `overlayMessageTime--`，归零时清空对应组件。

use std::collections::BTreeMap;

use serde_json::Value;

use crate::codec::{TitleFrame, join_frames, validate_component};

/// 原版默认淡入 tick（`Hud.titleFadeInTime`）。
pub const DEFAULT_FADE_IN: i32 = 10;
/// 原版默认停留 tick（`Hud.titleStayTime`）。
pub const DEFAULT_STAY: i32 = 70;
/// 原版默认淡出 tick（`Hud.titleFadeOutTime`）。
pub const DEFAULT_FADE_OUT: i32 = 20;
/// actionbar 覆盖消息显示 tick（`Hud.setOverlayMessage` 固定 60）。
pub const ACTIONBAR_TICKS: i32 = 60;

/// 标题文本类别，与 `/title` 的 `title|subtitle|actionbar` 一一对应。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TitleKind {
    /// 主标题（`ClientboundSetTitleTextPacket`）。
    Title,
    /// 副标题（`ClientboundSetSubtitleTextPacket`）。
    Subtitle,
    /// 行动栏（`ClientboundSetActionBarTextPacket`）。
    ActionBar,
}

impl TitleKind {
    /// 解析子命令字面量（大小写不敏感）。
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.to_ascii_lowercase().as_str() {
            "title" => Some(Self::Title),
            "subtitle" => Some(Self::Subtitle),
            "actionbar" => Some(Self::ActionBar),
            _ => None,
        }
    }

    /// 子命令字面量。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Subtitle => "subtitle",
            Self::ActionBar => "actionbar",
        }
    }
}

/// 标题动画时长（tick），三项非负且总和不超过 `i32::MAX`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TitleTimes {
    /// 淡入 tick。
    pub fade_in: i32,
    /// 停留 tick。
    pub stay: i32,
    /// 淡出 tick。
    pub fade_out: i32,
}

impl Default for TitleTimes {
    fn default() -> Self {
        Self::VANILLA
    }
}

impl TitleTimes {
    /// 26.4.1 原版默认时长 10/70/20。
    pub const VANILLA: Self = Self {
        fade_in: DEFAULT_FADE_IN,
        stay: DEFAULT_STAY,
        fade_out: DEFAULT_FADE_OUT,
    };

    /// 构造并校验时长（非负、总和在 `i32::MAX` 内）。
    #[must_use]
    pub fn new(fade_in: i32, stay: i32, fade_out: i32) -> Option<Self> {
        let times = Self {
            fade_in,
            stay,
            fade_out,
        };
        times.valid().then_some(times)
    }

    /// 三项非负且总和未溢出。
    #[must_use]
    pub fn valid(self) -> bool {
        self.fade_in >= 0
            && self.stay >= 0
            && self.fade_out >= 0
            && self.fade_in.checked_add(self.stay).is_some_and(|sum| {
                sum.checked_add(self.fade_out).is_some_and(|total| total >= 0)
            })
    }

    /// 动画总 tick（`fade_in + stay + fade_out`）。
    #[must_use]
    pub const fn total_ticks(self) -> i32 {
        // TitleTimes::new / VANILLA 保证不会溢出。
        self.fade_in + self.stay + self.fade_out
    }

    /// 转为 `(fade_in, stay, fade_out)` 元组（供入服同步帧使用）。
    #[must_use]
    pub const fn as_tuple(self) -> (i32, i32, i32) {
        (self.fade_in, self.stay, self.fade_out)
    }

    /// 生成 `ClientboundSetTitlesAnimationPacket` 帧。
    #[must_use]
    pub const fn frame(self) -> TitleFrame {
        TitleFrame::SetTitlesAnimation {
            fade_in: self.fade_in,
            stay: self.stay,
            fade_out: self.fade_out,
        }
    }
}

/// 单个玩家的标题状态（对应客户端 `Hud` 的标题相关字段）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerTitleState {
    /// 当前标题组件（`Hud.title`）。
    pub title: Option<Value>,
    /// 当前副标题组件（`Hud.subtitle`）。
    pub subtitle: Option<Value>,
    /// 当前 actionbar 组件（`Hud.overlayMessageString`）。
    pub actionbar: Option<Value>,
    /// 标题剩余 tick（`Hud.titleTime`；0 表示未显示）。
    pub title_remaining: i32,
    /// actionbar 剩余 tick（`Hud.overlayMessageTime`；0 表示未显示）。
    pub actionbar_remaining: i32,
    /// 当前生效的动画时长。
    pub times: TitleTimes,
}

impl PlayerTitleState {
    /// 以指定默认时长创建空状态。
    #[must_use]
    pub const fn new(times: TitleTimes) -> Self {
        Self {
            title: None,
            subtitle: None,
            actionbar: None,
            title_remaining: 0,
            actionbar_remaining: 0,
            times,
        }
    }

    /// 标题/副标题是否仍在显示（与 `Hud.renderTitleAndSubtitle` 门控一致）。
    #[must_use]
    pub const fn has_active_title(&self) -> bool {
        self.title.is_some() && self.title_remaining > 0
    }

    /// actionbar 是否仍在显示。
    #[must_use]
    pub const fn has_active_actionbar(&self) -> bool {
        self.actionbar.is_some() && self.actionbar_remaining > 0
    }

    /// 显示标题（重启计时），返回需要下发的帧；非法组件返回 `None`。
    pub fn show_title(&mut self, component: Value) -> Option<TitleFrame> {
        if !validate_component(&component) {
            return None;
        }
        self.title = Some(component.clone());
        self.title_remaining = self.times.total_ticks();
        Some(TitleFrame::SetTitleText { component })
    }

    /// 显示副标题（不重启计时），返回需要下发的帧；非法组件返回 `None`。
    pub fn show_subtitle(&mut self, component: Value) -> Option<TitleFrame> {
        if !validate_component(&component) {
            return None;
        }
        self.subtitle = Some(component.clone());
        Some(TitleFrame::SetSubtitleText { component })
    }

    /// 显示 actionbar（固定 60 tick 计时），返回需要下发的帧；非法组件返回 `None`。
    pub fn show_actionbar(&mut self, component: Value) -> Option<TitleFrame> {
        if !validate_component(&component) {
            return None;
        }
        self.actionbar = Some(component.clone());
        self.actionbar_remaining = ACTIONBAR_TICKS;
        Some(TitleFrame::SetActionBarText { component })
    }

    /// 按类别显示文本，返回需要下发的帧。
    pub fn show(&mut self, kind: TitleKind, component: Value) -> Option<TitleFrame> {
        match kind {
            TitleKind::Title => self.show_title(component),
            TitleKind::Subtitle => self.show_subtitle(component),
            TitleKind::ActionBar => self.show_actionbar(component),
        }
    }

    /// 设置时长（若在显示中则重启 `title_remaining`），返回动画帧。
    pub fn set_times(&mut self, times: TitleTimes) -> TitleFrame {
        self.times = times;
        if self.title_remaining > 0 {
            self.title_remaining = times.total_ticks();
        }
        times.frame()
    }

    /// `/title <targets> clear`：清屏但不重置时长（`ClientboundClearTitlesPacket(false)`）。
    pub fn clear(&mut self) -> TitleFrame {
        self.title = None;
        self.subtitle = None;
        self.title_remaining = 0;
        TitleFrame::ClearTitles { reset_times: false }
    }

    /// `/title <targets> reset`：清屏并把时长恢复为 10/70/20（`ClientboundClearTitlesPacket(true)`）。
    pub fn reset(&mut self) -> TitleFrame {
        self.clear();
        self.times = TitleTimes::VANILLA;
        TitleFrame::ClearTitles { reset_times: true }
    }

    /// 推进 1 tick；标题/actionbar 到期后清空组件，不产生新帧（客户端自行停止渲染）。
    pub fn tick(&mut self) {
        if self.title_remaining > 0 {
            self.title_remaining -= 1;
            if self.title_remaining == 0 {
                self.title = None;
                self.subtitle = None;
            }
        }
        if self.actionbar_remaining > 0 {
            self.actionbar_remaining -= 1;
            if self.actionbar_remaining == 0 {
                self.actionbar = None;
            }
        }
    }

    /// 入服同步帧（动画 + 当前仍在显示的标题/副标题）。
    #[must_use]
    pub fn frames_for_join(&self) -> Vec<TitleFrame> {
        if self.has_active_title() {
            join_frames(
                self.times.as_tuple(),
                self.title.as_ref(),
                self.subtitle.as_ref(),
            )
        } else {
            join_frames(self.times.as_tuple(), None, None)
        }
    }
}

/// 多玩家标题状态机（按目标名索引，惰性创建玩家状态）。
#[derive(Debug, Clone)]
pub struct TitleStateMachine {
    players: BTreeMap<String, PlayerTitleState>,
    default_times: TitleTimes,
}

impl Default for TitleStateMachine {
    fn default() -> Self {
        Self::new(TitleTimes::VANILLA)
    }
}

impl TitleStateMachine {
    /// 以默认时长创建空状态机。
    #[must_use]
    pub const fn new(default_times: TitleTimes) -> Self {
        Self {
            players: BTreeMap::new(),
            default_times,
        }
    }

    /// 当前默认时长。
    #[must_use]
    pub const fn default_times(&self) -> TitleTimes {
        self.default_times
    }

    /// 配置热更新默认时长，同时更新所有已登记玩家并返回需下发的动画帧。
    pub fn set_default_times(&mut self, times: TitleTimes) -> Vec<(String, TitleFrame)> {
        self.default_times = times;
        self.players
            .iter_mut()
            .map(|(name, state)| (name.clone(), state.set_times(times)))
            .collect()
    }

    /// 查询玩家状态。
    #[must_use]
    pub fn state(&self, target: &str) -> Option<&PlayerTitleState> {
        self.players.get(target)
    }

    /// 查询可变玩家状态（不存在时以默认时长惰性创建）。
    pub fn player_mut(&mut self, target: &str) -> &mut PlayerTitleState {
        self.players
            .entry(target.to_string())
            .or_insert_with(|| PlayerTitleState::new(self.default_times))
    }

    /// 移除玩家（退出登录时清理）。
    pub fn remove_player(&mut self, target: &str) -> bool {
        self.players.remove(target).is_some()
    }

    /// 当前已登记玩家数量。
    #[must_use]
    pub fn player_count(&self) -> usize {
        self.players.len()
    }

    /// 全部玩家推进 1 tick；到期清理由客户端自行完成，不产生新帧。
    pub fn tick(&mut self) {
        for state in self.players.values_mut() {
            state.tick();
        }
    }

    /// 构造玩家入服同步帧。
    #[must_use]
    pub fn frames_for_join(&self, target: &str) -> Vec<TitleFrame> {
        self.players
            .get(target)
            .map_or_else(|| join_frames(self.default_times.as_tuple(), None, None), PlayerTitleState::frames_for_join)
    }

    /// 清空全部玩家状态并恢复默认时长（插件卸载回滚）。
    pub fn clear_all(&mut self) {
        self.players.clear();
        self.default_times = TitleTimes::VANILLA;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn title_expiry_after_fade_in_stay_fade_out_ticks() {
        let mut state = PlayerTitleState::new(TitleTimes::new(2, 3, 1).unwrap());
        assert_eq!(
            state.show(TitleKind::Title, json!({"text": "Hi"})),
            Some(TitleFrame::SetTitleText {
                component: json!({"text": "Hi"})
            })
        );
        assert_eq!(state.title_remaining, 6);
        for _ in 0..5 {
            state.tick();
            assert!(state.has_active_title());
        }
        state.tick();
        assert_eq!(state.title_remaining, 0);
        assert!(!state.has_active_title());
        assert_eq!(state.title, None);
    }

    #[test]
    fn subtitle_does_not_restart_timer_and_clear_reset_follow_hud() {
        let mut state = PlayerTitleState::new(TitleTimes::VANILLA);
        state.show(TitleKind::Title, json!("T")).unwrap();
        for _ in 0..10 {
            state.tick();
        }
        assert_eq!(state.title_remaining, 90);
        state.show(TitleKind::Subtitle, json!("S")).unwrap();
        assert_eq!(state.title_remaining, 90);

        assert_eq!(state.clear(), TitleFrame::ClearTitles { reset_times: false });
        assert_eq!(state.times, TitleTimes::VANILLA);

        state.set_times(TitleTimes::new(1, 2, 3).unwrap());
        assert_eq!(state.times.total_ticks(), 6);
        assert_eq!(state.reset(), TitleFrame::ClearTitles { reset_times: true });
        assert_eq!(state.times, TitleTimes::VANILLA);
    }

    #[test]
    fn actionbar_counts_down_independently() {
        let mut state = PlayerTitleState::new(TitleTimes::VANILLA);
        assert_eq!(
            state.show(TitleKind::ActionBar, json!("AB")),
            Some(TitleFrame::SetActionBarText {
                component: json!("AB")
            })
        );
        assert_eq!(state.actionbar_remaining, ACTIONBAR_TICKS);
        for _ in 0..59 {
            state.tick();
            assert!(state.has_active_actionbar());
        }
        state.tick();
        assert!(!state.has_active_actionbar());
        assert_eq!(state.actionbar, None);
    }
}
