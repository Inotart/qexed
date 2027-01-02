//! 成就领域模型：26.4.1 官方 `data/minecraft/advancement/*.json` 的强类型表示。
//!
//! 本模块与 `src/parse.rs` 由 `build.rs` 以 `#[path]` 复用，保证编译期静态表与
//! 运行期 JSON 动态层使用完全一致的解析与校验规则。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 26.4.1 官方 jar 内的原版成就总数。
pub const VANILLA_ADVANCEMENT_COUNT: usize = 1919;
/// 协议版本。
pub const PROTOCOL_VERSION: u32 = 779;
/// 游戏版本。
pub const GAME_VERSION: &str = "26.4.1";
/// 相对工作区根目录的官方 jar 路径。
pub const VANILLA_JAR_REL: &str = "../../protocol/qexed_protocol_test/headless_client/build/runtime-libs/26.4.1/joined-26.4.1.jar";

/// 成就帧类型（26.4.1 `AdvancementType` 枚举序：0=TASK, 1=CHALLENGE, 2=GOAL）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Frame {
    #[default]
    Task,
    Challenge,
    Goal,
}

impl Frame {
    /// 网络枚举 ID。
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            Self::Task => 0,
            Self::Challenge => 1,
            Self::Goal => 2,
        }
    }

    /// 从网络枚举 ID 构造。
    pub const fn from_id(id: u8) -> Option<Self> {
        match id {
            0 => Some(Self::Task),
            1 => Some(Self::Challenge),
            2 => Some(Self::Goal),
            _ => None,
        }
    }

    /// JSON 帧名。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Task => "task",
            Self::Challenge => "challenge",
            Self::Goal => "goal",
        }
    }
}

/// Display 图标模板（26.4.1 `ItemStackTemplate`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IconTemplate {
    /// 物品资源 ID（如 `minecraft:stick`）。
    pub id: String,
    /// 堆叠数量，默认 1。
    #[serde(default = "one")]
    pub count: u32,
    /// `components` 原始 JSON（原版 parity 对比用；网络编码走 `patch_hex`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub components: Option<Value>,
    /// 官方 `DataComponentPatch.STREAM_CODEC` 编码的十六进制字节（不含 item/count）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patch_hex: Option<String>,
}

fn one() -> u32 {
    1
}

/// 成就显示信息（26.4.1 `DisplayInfo`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayInfo {
    pub icon: IconTemplate,
    pub title: String,
    pub description: String,
    #[serde(default)]
    pub frame: Frame,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    #[serde(default = "default_true")]
    pub show_toast: bool,
    #[serde(default = "default_true")]
    pub announce_to_chat: bool,
    #[serde(default)]
    pub hidden: bool,
}

fn default_true() -> bool {
    true
}

/// 单条 criterion（`trigger` + 原始 `conditions` JSON）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Criterion {
    pub trigger: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conditions: Option<Value>,
}

/// 奖励（经验、配方、战利品表、函数）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rewards {
    #[serde(default)]
    pub experience: u32,
    #[serde(default)]
    pub recipes: Vec<String>,
    #[serde(default)]
    pub loot: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub function: Option<String>,
}

impl Rewards {
    /// 是否为空奖励。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.experience == 0
            && self.recipes.is_empty()
            && self.loot.is_empty()
            && self.function.is_none()
    }
}

/// 单条成就（静态层与动态层统一模型）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Advancement {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// 子成就 ID（由父关系派生，静态表编译期生成）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<DisplayInfo>,
    pub criteria: BTreeMap<String, Criterion>,
    /// 需求组：所有内层列表至少满足一项（AND of OR）。
    pub requirements: Vec<Vec<String>>,
    #[serde(default)]
    pub rewards: Rewards,
    /// 同组成就（组的任意一条完成即整组解锁）；26.4.1 原版 JSON 未使用，供扩展层使用。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<String>,
    #[serde(default)]
    pub sends_telemetry_event: bool,
}

impl Advancement {
    /// 当前成就是否已满足所有需求。
    #[must_use]
    pub fn is_satisfied_by(&self, completed: &std::collections::BTreeSet<&str>) -> bool {
        !self.requirements.is_empty()
            && self
                .requirements
                .iter()
                .all(|group| group.iter().any(|name| completed.contains(name.as_str())))
    }

    /// 全部 criterion 名称集合。
    #[must_use]
    pub fn criterion_names(&self) -> std::collections::BTreeSet<&str> {
        self.criteria.keys().map(String::as_str).collect()
    }

    /// 规范 JSON（字段排序，用于 `--check` 逐字段对比）。
    #[must_use]
    pub fn canonical_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".into())
    }
}
