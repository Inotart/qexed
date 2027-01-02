//! 计分板数据模型（objective / 侧栏行 / 分数条目 / 队伍 / 显示槽）。
//!
//! 约束来源：
//! - MC Wiki《Scoreboard》：sidebar 最多显示 15 个最高分条目；objective 名为单字（Java 允许
//!   `A-Z a-z 0-9 - + . _`）；方括号标题与 `sidebar.team.<color>` 显示槽；
//! - `.opencode/docs/v4-lobby-gap-audit.md` E9：objective ≤16 字符、≤15 行、按分数降序；
//! - 行文本 ≤64 字符为本插件的保守展示约束（Vanilla 1.18 21w37a 起移除了命令侧硬长度上限，
//!   但客户端 `FriendlyByteBuf.writeUtf` 仍上限 32767 字符；侧栏按 15 行展示，过长行会挤占 UI）。
//!
//! 队伍（`Team`）本 crate **仅提供数据模型与校验**，不生成 `ClientboundSetPlayerTeamPacket`：
//! E9 最小扩展仅涵盖 `set_objective` / `set_display_objective` / `set_score` / `reset_score`，
//! 队伍包编码留待主会话扩展宿主时一并补齐（见 `README.md`）。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// objective 内部名最大字符数（E9 口径）。
pub const MAX_OBJECTIVE_NAME_LEN: usize = 16;
/// 侧栏最大行数（Vanilla sidebar 显示上限）。
pub const MAX_SIDEBAR_LINES: usize = 15;
/// 单行/标题最大字符数（保守展示约束）。
pub const MAX_LINE_LEN: usize = 64;
/// 队伍名最大字符数。
pub const MAX_TEAM_NAME_LEN: usize = 16;
/// 侧栏显示槽 `DisplaySlot.SIDEBAR` 的 779 网络 id（`writeById` VarInt）。
pub const SET_DISPLAY_SLOT: DisplaySlot = DisplaySlot::Sidebar;
/// 默认 objective 名（配置非法时的安全兜底）。
pub const DEFAULT_OBJECTIVE_NAME: &str = "qexed_lobby";
/// 默认 criteria（`'dummy'`，只由命令/插件改写）。
pub const DEFAULT_CRITERIA: &str = "dummy";

/// 合法 objective / 队伍名字符（MC Wiki Java Edition 单字约束）。
#[must_use]
pub fn is_valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= MAX_OBJECTIVE_NAME_LEN
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'+' | b'.' | b'_'))
}

/// 将任意字符串安全降级为合法 objective / 队伍名。
#[must_use]
pub fn sanitize_objective_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '+' | '.' | '_'))
        .take(MAX_OBJECTIVE_NAME_LEN)
        .collect();
    if cleaned.is_empty() {
        DEFAULT_OBJECTIVE_NAME.to_string()
    } else {
        cleaned
    }
}

/// 合法 criteria 字符（单字或 `minecraft.killed_by:minecraft.zombie` 等复合名）。
#[must_use]
pub fn is_valid_criteria(criteria: &str) -> bool {
    !criteria.is_empty()
        && criteria
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'+' | b'.' | b'_' | b':'))
}

/// 779 `ObjectiveCriteria.RenderType`（`writeEnum`，VarInt ordinal）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RenderType {
    /// `integer`（ordinal 0）。
    #[default]
    Integer,
    /// `hearts`（ordinal 1）。
    Hearts,
}

impl RenderType {
    /// 网络编码序号（`writeEnum` 写 ordinal）。
    #[must_use]
    pub const fn id(self) -> i32 {
        match self {
            Self::Integer => 0,
            Self::Hearts => 1,
        }
    }
}

/// 779 `DisplaySlot`（`writeById(DisplaySlot::BY_ID)` VarInt id，26.4.1 含 16 个队伍色槽）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum DisplaySlot {
    /// `list`（id 0）。
    List,
    /// `sidebar`（id 1，本插件默认显示槽）。
    #[default]
    Sidebar,
    /// `below_name`（id 2）。
    BelowName,
    /// `sidebar.team.<color>`（id 3..=18，按 16 色调色板顺序）。
    TeamColor(TeamColor),
}

impl DisplaySlot {
    /// 网络 `ById` 序号（与 ordinal 一致，0..=18）。
    #[must_use]
    pub const fn id(self) -> i32 {
        match self {
            Self::List => 0,
            Self::Sidebar => 1,
            Self::BelowName => 2,
            Self::TeamColor(color) => 3 + color.id(),
        }
    }

    /// Vanilla `StringRepresentable.getSerializedName()`。
    #[must_use]
    pub const fn serialized_name(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Sidebar => "sidebar",
            Self::BelowName => "below_name",
            Self::TeamColor(TeamColor::Black) => "sidebar.team.black",
            Self::TeamColor(TeamColor::DarkBlue) => "sidebar.team.dark_blue",
            Self::TeamColor(TeamColor::DarkGreen) => "sidebar.team.dark_green",
            Self::TeamColor(TeamColor::DarkAqua) => "sidebar.team.dark_aqua",
            Self::TeamColor(TeamColor::DarkRed) => "sidebar.team.dark_red",
            Self::TeamColor(TeamColor::DarkPurple) => "sidebar.team.dark_purple",
            Self::TeamColor(TeamColor::Gold) => "sidebar.team.gold",
            Self::TeamColor(TeamColor::Gray) => "sidebar.team.gray",
            Self::TeamColor(TeamColor::DarkGray) => "sidebar.team.dark_gray",
            Self::TeamColor(TeamColor::Blue) => "sidebar.team.blue",
            Self::TeamColor(TeamColor::Green) => "sidebar.team.green",
            Self::TeamColor(TeamColor::Aqua) => "sidebar.team.aqua",
            Self::TeamColor(TeamColor::Red) => "sidebar.team.red",
            Self::TeamColor(TeamColor::LightPurple) => "sidebar.team.light_purple",
            Self::TeamColor(TeamColor::Yellow) => "sidebar.team.yellow",
            Self::TeamColor(TeamColor::White) => "sidebar.team.white",
        }
    }

    /// 按 Vanilla 序列化名解析；未知值返回 `None`。
    #[must_use]
    pub fn from_serialized_name(name: &str) -> Option<Self> {
        match name {
            "list" => Some(Self::List),
            "sidebar" => Some(Self::Sidebar),
            "below_name" => Some(Self::BelowName),
            other => TeamColor::from_slot_name(other).map(Self::TeamColor),
        }
    }
}

/// 16 种队伍颜色（与 `DisplaySlot.sidebar.team.<color>` 顺序一致）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TeamColor {
    #[default]
    Black,
    DarkBlue,
    DarkGreen,
    DarkAqua,
    DarkRed,
    DarkPurple,
    Gold,
    Gray,
    DarkGray,
    Blue,
    Green,
    Aqua,
    Red,
    LightPurple,
    Yellow,
    White,
}

impl TeamColor {
    /// 调色板序号（0..=15）。
    #[must_use]
    pub const fn id(self) -> i32 {
        match self {
            Self::Black => 0,
            Self::DarkBlue => 1,
            Self::DarkGreen => 2,
            Self::DarkAqua => 3,
            Self::DarkRed => 4,
            Self::DarkPurple => 5,
            Self::Gold => 6,
            Self::Gray => 7,
            Self::DarkGray => 8,
            Self::Blue => 9,
            Self::Green => 10,
            Self::Aqua => 11,
            Self::Red => 12,
            Self::LightPurple => 13,
            Self::Yellow => 14,
            Self::White => 15,
        }
    }

    /// 按 `sidebar.team.<color>` 解析。
    #[must_use]
    pub fn from_slot_name(name: &str) -> Option<Self> {
        match name.strip_prefix("sidebar.team.")? {
            "black" => Some(Self::Black),
            "dark_blue" => Some(Self::DarkBlue),
            "dark_green" => Some(Self::DarkGreen),
            "dark_aqua" => Some(Self::DarkAqua),
            "dark_red" => Some(Self::DarkRed),
            "dark_purple" => Some(Self::DarkPurple),
            "gold" => Some(Self::Gold),
            "gray" => Some(Self::Gray),
            "dark_gray" => Some(Self::DarkGray),
            "blue" => Some(Self::Blue),
            "green" => Some(Self::Green),
            "aqua" => Some(Self::Aqua),
            "red" => Some(Self::Red),
            "light_purple" => Some(Self::LightPurple),
            "yellow" => Some(Self::Yellow),
            "white" => Some(Self::White),
            _ => None,
        }
    }
}

/// 779 `ClientboundSetObjectivePacket.method`（`writeByte`）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum ObjectiveMethod {
    /// `METHOD_ADD = 0`（写 displayName / renderType / numberFormat）。
    #[default]
    Add = 0,
    /// `METHOD_REMOVE = 1`（仅写 objectiveName 与 method）。
    Remove = 1,
    /// `METHOD_CHANGE = 2`（写 displayName / renderType / numberFormat）。
    Change = 2,
}

impl ObjectiveMethod {
    /// 协议字节值。
    #[must_use]
    pub const fn id(self) -> u8 {
        self as u8
    }
}

/// 计分板 objective 定义（对应 `ClientboundSetObjectivePacket`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Objective {
    /// 内部名（≤16 字符，合法单字）。
    pub name: String,
    /// 统计准则（默认 `dummy`）。
    pub criteria: String,
    /// 显示名（纯文本 / 富文本安全降级后 ≤64 字符）。
    pub display_name: String,
    /// 玩家列表渲染类型（侧栏忽略此项，仅玩家列表 `list` 槽生效）。
    pub render_type: RenderType,
}

impl Objective {
    /// 按给定内部名与标题构造 objective（`criteria = "dummy"`）。
    #[must_use]
    pub fn new(name: impl Into<String>, display_name: impl Into<String>) -> Self {
        Self {
            name: sanitize_objective_name(&name.into()),
            criteria: DEFAULT_CRITERIA.to_string(),
            display_name: crate::render::sanitize_rich_text(&display_name.into()),
            render_type: RenderType::Integer,
        }
    }

    /// 直接构造并保留已校验字段；不做隐式改写。
    #[must_use]
    pub fn validated(
        name: impl Into<String>,
        criteria: impl Into<String>,
        display_name: impl Into<String>,
        render_type: RenderType,
    ) -> Option<Self> {
        let name = name.into();
        let criteria = criteria.into();
        if !is_valid_name(&name) || !is_valid_criteria(&criteria) {
            return None;
        }
        Some(Self {
            name,
            criteria,
            display_name: crate::render::sanitize_rich_text(&display_name.into()),
            render_type,
        })
    }

    /// 安全降级：非法名/criteria 替换为合法兜底，标题截断与富文本降级。
    #[must_use]
    pub fn sanitized(&self) -> Self {
        Self {
            name: sanitize_objective_name(&self.name),
            criteria: if is_valid_criteria(&self.criteria) {
                self.criteria.clone()
            } else {
                DEFAULT_CRITERIA.to_string()
            },
            display_name: crate::render::sanitize_rich_text(&self.display_name),
            render_type: self.render_type,
        }
    }
}

impl Default for Objective {
    fn default() -> Self {
        Self::new(DEFAULT_OBJECTIVE_NAME, DEFAULT_OBJECTIVE_NAME)
    }
}

/// 每玩家/实体的分数条目（对应 `ClientboundSetScorePacket`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScoreEntry {
    /// 分数持有者名（玩家用户名或实体 UUID 字符串）。
    pub owner: String,
    /// 32 位整数分数（按降序在 sidebar 展示）。
    pub score: i32,
    /// 可选的显示文本组件（纯文本降级后 ≤64 字符；用于覆盖 owner 文本）。
    pub display: Option<String>,
}

impl ScoreEntry {
    /// 构造条目；`owner` 中的控制/空白字符被安全替换，`display` 富文本降级。
    #[must_use]
    pub fn new(owner: impl Into<String>, score: i32, display: Option<String>) -> Self {
        Self {
            owner: crate::render::sanitize_owner(&owner.into()),
            score,
            display: display.map(|text| crate::render::sanitize_rich_text(&text)),
        }
    }

    /// 纯行文本构造：以 `owner` 作为分数持有者，不设置 display 组件。
    #[must_use]
    pub fn from_line(owner: impl Into<String>, score: i32) -> Self {
        Self::new(owner, score, None)
    }
}

/// 队伍可见性/碰撞规则（模型范围；E9 暂不编码队伍包）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TeamRule {
    #[default]
    Always,
    Never,
    PushOtherTeams,
    PushOwnTeam,
    HideForOtherTeams,
    HideForOwnTeam,
}

/// 计分板队伍（**仅模型与校验**，不生成 779 队伍网络帧）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Team {
    /// 队伍名（≤16 字符，单字约束）。
    pub name: String,
    /// 显示名（≤64 字符，安全降级）。
    pub display_name: String,
    /// 队伍颜色（决定 `sidebar.team.<color>` 专属槽）。
    pub color: TeamColor,
    /// 名称前缀 / 后缀（各 ≤32 字符）。
    pub prefix: String,
    pub suffix: String,
    /// 成员（分数持有者名）。
    pub members: Vec<String>,
    pub friendly_fire: bool,
    pub see_friendly_invisibles: bool,
    pub collision_rule: TeamRule,
    pub nametag_visibility: TeamRule,
    pub death_message_visibility: TeamRule,
}

impl Team {
    /// 创建默认队伍（无成员、无前后缀、`friendly_fire = false`）。
    #[must_use]
    pub fn new(name: impl Into<String>, color: TeamColor) -> Self {
        Self {
            name: sanitize_objective_name(&name.into()),
            display_name: String::new(),
            color,
            prefix: String::new(),
            suffix: String::new(),
            members: Vec::new(),
            friendly_fire: false,
            see_friendly_invisibles: false,
            collision_rule: TeamRule::Always,
            nametag_visibility: TeamRule::Always,
            death_message_visibility: TeamRule::Always,
        }
    }

    /// 校验名字并加入成员（避免重复）；返回是否成功加入。
    pub fn add_member(&mut self, owner: &str) -> bool {
        let owner = crate::render::sanitize_owner(owner);
        if owner.is_empty() || self.members.contains(&owner) {
            return false;
        }
        self.members.push(owner);
        true
    }

    /// 安全降级所有文本字段。
    #[must_use]
    pub fn sanitized(&self) -> Self {
        Self {
            name: sanitize_objective_name(&self.name),
            display_name: crate::render::sanitize_rich_text(&self.display_name),
            color: self.color,
            prefix: crate::render::sanitize_rich_text(&self.prefix)
                .chars()
                .take(32)
                .collect(),
            suffix: crate::render::sanitize_rich_text(&self.suffix)
                .chars()
                .take(32)
                .collect(),
            members: self
                .members
                .iter()
                .map(|owner| crate::render::sanitize_owner(owner))
                .filter(|owner| !owner.is_empty())
                .collect(),
            friendly_fire: self.friendly_fire,
            see_friendly_invisibles: self.see_friendly_invisibles,
            collision_rule: self.collision_rule,
            nametag_visibility: self.nametag_visibility,
            death_message_visibility: self.death_message_visibility,
        }
    }
}

impl Default for Team {
    fn default() -> Self {
        Self::new("qexed_default", TeamColor::Gray)
    }
}

/// 进程内计分板状态（objective / 显示槽 / 分数 / 队伍）。
///
/// 纯数据结构：不持有任何网络句柄，供 Hook / 动作构造器与测试使用。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScoreboardState {
    objectives: BTreeMap<String, Objective>,
    display_slots: BTreeMap<i32, String>,
    scores: BTreeMap<(String, String), ScoreEntry>,
    teams: BTreeMap<String, Team>,
}

impl ScoreboardState {
    /// 空状态。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 添加或更新 objective（安全降级），返回生效的 objective。
    pub fn add_objective(&mut self, objective: &Objective) -> Objective {
        let safe = objective.sanitized();
        self.objectives.insert(safe.name.clone(), safe.clone());
        safe
    }

    /// 获取 objective。
    #[must_use]
    pub fn objective(&self, name: &str) -> Option<&Objective> {
        self.objectives.get(name)
    }

    /// 设置显示槽；传空 objective 名即清空该槽。
    pub fn set_display(&mut self, slot: DisplaySlot, objective_name: &str) {
        if objective_name.is_empty() {
            self.display_slots.remove(&slot.id());
        } else {
            let name = sanitize_objective_name(objective_name);
            if self.objectives.contains_key(&name) {
                self.display_slots.insert(slot.id(), name);
            }
        }
    }

    /// 查询显示槽绑定的 objective。
    #[must_use]
    pub fn display_objective(&self, slot: DisplaySlot) -> Option<&str> {
        self.display_slots.get(&slot.id()).map(String::as_str)
    }

    /// 设置单条分数；objective 不存在时返回 `false`。
    pub fn set_score(&mut self, objective: &str, entry: ScoreEntry) -> bool {
        if !self.objectives.contains_key(objective) {
            return false;
        }
        let entry = entry.sanitized_entry();
        self.scores
            .insert((objective.to_string(), entry.owner.clone()), entry);
        true
    }

    /// 删除单条分数。
    pub fn reset_score(&mut self, objective: &str, owner: &str) -> bool {
        self.scores.remove(&(objective.to_string(), owner.to_string())).is_some()
    }

    /// 按分数降序（同分按 owner 升序）返回该 objective 的分数条目。
    #[must_use]
    pub fn sorted_scores(&self, objective: &str) -> Vec<&ScoreEntry> {
        let mut rows: Vec<&ScoreEntry> = self
            .scores
            .iter()
            .filter(|((obj, _), _)| obj == objective)
            .map(|(_, entry)| entry)
            .collect();
        rows.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.owner.cmp(&b.owner)));
        rows
    }

    /// 删除 objective，并同步清理显示槽与全部分数条目（对齐 `Scoreboard.removeObjective`）。
    pub fn remove_objective(&mut self, name: &str) -> bool {
        if self.objectives.remove(name).is_none() {
            return false;
        }
        self.display_slots.retain(|_, obj| obj != name);
        self.scores.retain(|(obj, _), _| obj != name);
        true
    }

    /// 登记队伍（安全降级）。
    pub fn add_team(&mut self, team: &Team) -> Team {
        let safe = team.sanitized();
        self.teams.insert(safe.name.clone(), safe.clone());
        safe
    }

    /// 查询队伍。
    #[must_use]
    pub fn team(&self, name: &str) -> Option<&Team> {
        self.teams.get(name)
    }

    /// 移除队伍。
    pub fn remove_team(&mut self, name: &str) -> bool {
        self.teams.remove(name).is_some()
    }

    /// objective 数量。
    #[must_use]
    pub fn objective_count(&self) -> usize {
        self.objectives.len()
    }

    /// 分数条目数量。
    #[must_use]
    pub fn score_count(&self) -> usize {
        self.scores.len()
    }

    /// 队伍数量。
    #[must_use]
    pub fn team_count(&self) -> usize {
        self.teams.len()
    }
}

impl ScoreEntry {
    fn sanitized_entry(&self) -> Self {
        Self {
            owner: crate::render::sanitize_owner(&self.owner),
            score: self.score,
            display: self.display.as_deref().map(crate::render::sanitize_rich_text),
        }
    }
}
