//! 供 `HookRegistry` / 宿主外部事件桥消费的 `SetSidebar` / `ClearSidebar` 动作构造器。
//!
//! 与 `.opencode/docs/v4-lobby-gap-audit.md` E9 的
//! `ExternalAction::SetSidebar{objective,title,lines,viewer?}` /
//! `ClearSidebar{objective}` 语义对齐；本 crate 只产出动作与 779 帧，
//! **不直接操作 PlayWorld 网络会话**（宿主接线点见 `README.md`）。

use serde::{Deserialize, Serialize};

use crate::codec::{
    PACKET_RESET_SCORE, PACKET_SET_DISPLAY_OBJECTIVE, PACKET_SET_OBJECTIVE, PACKET_SET_SCORE,
    clear_objective, frame, reset_score, set_display_objective, set_objective, set_score,
};
use crate::config::ScoreboardConfig;
use crate::model::{
    DEFAULT_OBJECTIVE_NAME, DisplaySlot, Objective, ObjectiveMethod, ScoreEntry,
    sanitize_objective_name,
};
use crate::render::{
    PlaceholderContext, lines_to_entries, render_sidebar_lines, sanitize_owner,
    sanitize_rich_text,
};

/// 一条完整的 779 Play Clientbound 帧（VarInt packet id + STREAM_CODEC 载荷）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub packet_id: i32,
    pub payload: Vec<u8>,
}

impl Frame {
    /// 构造帧。
    #[must_use]
    pub fn new(packet_id: i32, payload: Vec<u8>) -> Self {
        Self { packet_id, payload }
    }

    /// 输出带 VarInt 帧 id 的完整字节串。
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        frame(self.packet_id, &self.payload)
    }
}

/// E9 `SetSidebar` 动作构造器。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SetSidebar {
    /// objective 内部名（≤16 字符，合法单字）。
    pub objective: String,
    /// 侧栏标题。
    pub title: String,
    /// 侧栏行模板（≤15 行，单行 ≤64 字符）。
    pub lines: Vec<String>,
    /// 显示槽；默认 `sidebar`。
    pub slot: DisplaySlot,
    /// 目标 viewer（E9 `viewer?`；本 crate 仅透传，由宿主决定定向下发）。
    pub viewer: Option<String>,
}

impl Default for SetSidebar {
    fn default() -> Self {
        Self {
            objective: DEFAULT_OBJECTIVE_NAME.to_string(),
            title: DEFAULT_OBJECTIVE_NAME.to_string(),
            lines: Vec::new(),
            slot: DisplaySlot::Sidebar,
            viewer: None,
        }
    }
}

impl SetSidebar {
    /// 构造并安全降级（objective / 标题 / ≤15 行 / ≤64 字符）。
    #[must_use]
    pub fn new(
        objective: impl Into<String>,
        title: impl Into<String>,
        lines: Vec<String>,
    ) -> Self {
        Self {
            objective: sanitize_objective_name(&objective.into()),
            title: sanitize_rich_text(&title.into()),
            lines: lines
                .iter()
                .take(crate::model::MAX_SIDEBAR_LINES)
                .map(|line| sanitize_rich_text(line))
                .collect(),
            slot: DisplaySlot::Sidebar,
            viewer: None,
        }
    }

    /// 由规范化配置构造默认侧栏动作。
    #[must_use]
    pub fn from_config(config: &ScoreboardConfig) -> Self {
        let safe = config.normalized();
        let slot = safe.display_slot();
        Self {
            objective: safe.objective,
            title: safe.title,
            lines: safe.lines,
            slot,
            viewer: None,
        }
    }

    /// 指定显示槽。
    #[must_use]
    pub fn with_slot(mut self, slot: DisplaySlot) -> Self {
        self.slot = slot;
        self
    }

    /// 指定 viewer（供宿主定向发送）。
    #[must_use]
    pub fn with_viewer(mut self, viewer: impl Into<String>) -> Self {
        self.viewer = Some(sanitize_owner(&viewer.into()));
        self
    }

    /// 当前 objective 模型。
    #[must_use]
    pub fn objective_model(&self) -> Objective {
        Objective::new(&self.objective, &self.title)
    }

    /// 按上下文渲染占位符并生成分数降序条目（稳定 owner + display 组件）。
    #[must_use]
    pub fn rendered_entries(&self, ctx: &PlaceholderContext<'_>) -> Vec<ScoreEntry> {
        let lines = render_sidebar_lines(&self.lines, ctx);
        lines_to_entries(&lines)
    }

    /// 生成完整 779 帧序列：Add/Change objective → SetDisplayObjective → 逐行 SetScore。
    #[must_use]
    pub fn frames(&self, method: ObjectiveMethod, ctx: &PlaceholderContext<'_>) -> Vec<Frame> {
        let objective = self.objective_model();
        let mut frames = Vec::with_capacity(2 + self.lines.len());
        frames.push(Frame::new(
            PACKET_SET_OBJECTIVE,
            set_objective(&objective, method),
        ));
        frames.push(Frame::new(
            PACKET_SET_DISPLAY_OBJECTIVE,
            set_display_objective(self.slot, &objective.name),
        ));
        for entry in self.rendered_entries(ctx) {
            frames.push(Frame::new(
                PACKET_SET_SCORE,
                set_score(
                    &entry.owner,
                    &objective.name,
                    entry.score,
                    entry.display.as_deref(),
                ),
            ));
        }
        frames
    }

    /// 兼容模式：以行文本本身作为 score owner（不写 display 组件，对齐 v4 风格）。
    #[must_use]
    pub fn frames_with_line_owner(
        &self,
        method: ObjectiveMethod,
        ctx: &PlaceholderContext<'_>,
    ) -> Vec<Frame> {
        let objective = self.objective_model();
        let lines = render_sidebar_lines(&self.lines, ctx);
        let mut frames = Vec::with_capacity(2 + lines.len());
        frames.push(Frame::new(
            PACKET_SET_OBJECTIVE,
            set_objective(&objective, method),
        ));
        frames.push(Frame::new(
            PACKET_SET_DISPLAY_OBJECTIVE,
            set_display_objective(self.slot, &objective.name),
        ));
        for (index, text) in lines.iter().enumerate() {
            let score = lines.len() as i32 - index as i32;
            frames.push(Frame::new(
                PACKET_SET_SCORE,
                set_score(&sanitize_owner(text), &objective.name, score, None),
            ));
        }
        frames
    }

    /// 刷新差异：产出对 `previous` 中已消失的 owner 的 `reset_score` 帧
    /// （仅在 `frames_with_line_owner` 模式下需要，稳定 owner 模式直接覆写即可）。
    #[must_use]
    pub fn stale_owner_reset_frames(
        previous: &[String],
        next: &[String],
        objective: &str,
    ) -> Vec<Frame> {
        let next_owners: Vec<String> = next.iter().map(|line| sanitize_owner(line)).collect();
        previous
            .iter()
            .map(|line| sanitize_owner(line))
            .filter(|owner| !owner.is_empty() && !next_owners.contains(owner))
            .map(|owner| Frame::new(PACKET_RESET_SCORE, reset_score(&owner, Some(objective))))
            .collect()
    }
}

/// E9 `ClearSidebar` 动作构造器。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClearSidebar {
    /// objective 内部名。
    pub objective: String,
    /// 要清空的显示槽。
    pub slot: DisplaySlot,
}

impl Default for ClearSidebar {
    fn default() -> Self {
        Self {
            objective: DEFAULT_OBJECTIVE_NAME.to_string(),
            slot: DisplaySlot::Sidebar,
        }
    }
}

impl ClearSidebar {
    /// 构造清栏动作。
    #[must_use]
    pub fn new(objective: impl Into<String>) -> Self {
        Self {
            objective: sanitize_objective_name(&objective.into()),
            slot: DisplaySlot::Sidebar,
        }
    }

    /// 指定显示槽。
    #[must_use]
    pub fn with_slot(mut self, slot: DisplaySlot) -> Self {
        self.slot = slot;
        self
    }

    /// 生成 779 清栏帧：先清空显示槽，再删除 objective（对齐 `Scoreboard.removeObjective`）。
    #[must_use]
    pub fn frames(&self) -> Vec<Frame> {
        vec![
            Frame::new(
                PACKET_SET_DISPLAY_OBJECTIVE,
                set_display_objective(self.slot, ""),
            ),
            Frame::new(PACKET_SET_OBJECTIVE, clear_objective(&self.objective)),
        ]
    }
}
