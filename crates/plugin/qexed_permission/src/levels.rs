//! 原版 Java Edition OP level 0..4 语义与命令门控表（依据 Minecraft Wiki）。
//!
//! 参考：
//! - <https://minecraft.wiki/w/Permission_level>：level 0 无管理权，level 1 可绕过出生点保护，
//!   level 2 可用命令方块与多数游戏命令，level 3 多人管理命令，level 4 服务器管理命令；
//!   等级是**累积**的（等级 n 包含所有 < n 的能力）。
//! - <https://minecraft.wiki/w/Command#Permission_levels>（`Commands` 页 Java Edition 命令表）：
//!   各命令所需的 OP level。
//!
//! `ops.json` 的读写由核心/宿主提供；本模块只定义与 `ops.json` 兼容的条目结构和纯函数门控逻辑。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// 原版最高 OP level（0..=4）。
pub const MAX_OP_LEVEL: u8 = 4;

/// 未列入命令表的命令默认所需 level（fail-closed，防止非 OP 执行未知管理命令）。
pub const UNKNOWN_COMMAND_LEVEL: u8 = 2;

/// `ops.json` 中的默认 OP level（与 `qexed_cmd_api::OpEntry` 一致，默认 4）。
pub const DEFAULT_OPS_JSON_LEVEL: u8 = 4;

/// 与 Paper / 原版 `ops.json` 兼容的条目：`uuid`、`name`、`level`、`bypassesPlayerLimit`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpEntry {
    /// UUID 字符串；纯名称授权可为空。
    #[serde(default)]
    pub uuid: String,
    /// 玩家名。
    pub name: String,
    /// OP level（0..=4）；`ops.json` 缺省为 4。
    #[serde(default = "default_ops_json_level")]
    pub level: u8,
    /// 是否绕过玩家上限。
    #[serde(rename = "bypassesPlayerLimit", default)]
    pub bypasses_player_limit: bool,
}

fn default_ops_json_level() -> u8 {
    DEFAULT_OPS_JSON_LEVEL
}

impl OpEntry {
    /// 由玩家名构造 OP 条目（level 自动夹取到 0..=4）。
    #[must_use]
    pub fn new(name: impl Into<String>, level: u8) -> Self {
        Self {
            uuid: String::new(),
            name: name.into(),
            level: level.min(MAX_OP_LEVEL),
            bypasses_player_limit: false,
        }
    }
}

/// 原版 Java Edition 命令 → OP level（严格按 Wiki `Commands` 页）。
///
/// Level 1 不解锁任何命令（仅绕过出生点保护），因此表中没有 level 1 条目。
pub const VANILLA_COMMAND_LEVELS: &[(&str, u8)] = &[
    // Level 0：所有玩家（非 OP）可用
    ("help", 0),
    ("list", 0),
    ("me", 0),
    ("msg", 0),
    ("tell", 0),
    ("w", 0),
    ("teammsg", 0),
    ("tm", 0),
    ("trigger", 0),
    // Level 2：Gamemaster — 多数游戏/方块/实体命令
    ("advancement", 2),
    ("attribute", 2),
    ("bossbar", 2),
    ("clear", 2),
    ("clone", 2),
    ("compute", 2),
    ("damage", 2),
    ("data", 2),
    ("datapack", 2),
    ("defaultgamemode", 2),
    ("dialog", 2),
    ("difficulty", 2),
    ("effect", 2),
    ("enchant", 2),
    ("execute", 2),
    ("experience", 2),
    ("fetchprofile", 2),
    ("fill", 2),
    ("fillbiome", 2),
    ("forceload", 2),
    ("function", 2),
    ("gamemode", 2),
    ("gamerule", 2),
    ("give", 2),
    ("item", 2),
    ("kill", 2),
    ("locate", 2),
    ("loot", 2),
    ("particle", 2),
    ("place", 2),
    ("playsound", 2),
    ("posteffect", 2),
    ("recipe", 2),
    ("reload", 2),
    ("return", 2),
    ("ride", 2),
    ("rotate", 2),
    ("say", 2),
    ("schedule", 2),
    ("scoreboard", 2),
    ("seed", 2),
    ("setblock", 2),
    ("setworldspawn", 2),
    ("spawnpoint", 2),
    ("spectate", 2),
    ("spreadplayers", 2),
    ("stopsound", 2),
    ("stopwatch", 2),
    ("summon", 2),
    ("swing", 2),
    ("tag", 2),
    ("team", 2),
    ("teleport", 2),
    ("tellraw", 2),
    ("test", 2),
    ("time", 2),
    ("title", 2),
    ("tp", 2),
    ("version", 2),
    ("waypoint", 2),
    ("weather", 2),
    ("worldborder", 2),
    ("xp", 2),
    // Level 3：Admin — 多人管理命令
    ("ban", 3),
    ("ban-ip", 3),
    ("banlist", 3),
    ("debug", 3),
    ("deop", 3),
    ("kick", 3),
    ("op", 3),
    ("pardon", 3),
    ("pardon-ip", 3),
    ("setidletimeout", 3),
    ("tick", 3),
    ("transfer", 3),
    ("whitelist", 3),
    // Level 4：Owner — 服务器管理命令
    ("jfr", 4),
    ("perf", 4),
    ("publish", 4),
    ("save-all", 4),
    ("save-off", 4),
    ("save-on", 4),
    ("stop", 4),
    ("unpublish", 4),
];

/// qexed 内建/扩展命令的默认 OP level 覆盖层。
///
/// - `plugins` / `spawn` / `tps` 为 qexed 内建命令，原版无对应项，默认 level 0；
/// - `version` / `seed` 在 Wiki 单人口径为 level 0、多人口径为 level 2；
///   按本插件默认约定保留 level 0（公开信息），需要严格多人原版口径时可在
///   `command_levels` 中将其覆写为 2；
/// - `dimension` 为 qexed 维度管理扩展，视为 level 3（多人/世界管理）。
pub const QEXED_COMMAND_LEVELS: &[(&str, u8)] = &[
    ("plugins", 0),
    ("spawn", 0),
    ("tps", 0),
    ("version", 0),
    ("seed", 0),
    ("dimension", 3),
];

/// 合并原版表与 qexed 覆盖层后的默认命令 level 表。
#[must_use]
pub fn default_command_levels() -> BTreeMap<String, u8> {
    let mut levels = BTreeMap::new();
    for (cmd, level) in VANILLA_COMMAND_LEVELS {
        levels.insert((*cmd).to_string(), *level);
    }
    for (cmd, level) in QEXED_COMMAND_LEVELS {
        levels.insert((*cmd).to_string(), *level);
    }
    levels
}

/// 查询单个命令的默认 OP level；未收录的命令返回 `None`。
#[must_use]
pub fn vanilla_command_level(command: &str) -> Option<u8> {
    let root = command_root(command)?;
    default_command_levels().get(&root).copied()
}

/// 提取命令根名（去掉前导 `/`，转小写，取首个空白分隔 token）。
#[must_use]
pub fn command_root(raw: &str) -> Option<String> {
    let root = raw
        .trim()
        .trim_start_matches('/')
        .split_whitespace()
        .next()?;
    let root = root.to_ascii_lowercase();
    (!root.is_empty()).then_some(root)
}

/// level 1 的原版能力：绕过出生点保护。
#[must_use]
pub const fn bypasses_spawn_protection(level: u8) -> bool {
    level >= 1
}

/// level 2 的原版能力：使用命令方块 / 游戏模式切换器 / 目标选择器等。
#[must_use]
pub const fn can_use_command_blocks(level: u8) -> bool {
    level >= 2
}

/// 把任意 level 夹取到原版 0..=4 范围。
#[must_use]
pub const fn clamp_op_level(level: u8) -> u8 {
    if level > MAX_OP_LEVEL {
        MAX_OP_LEVEL
    } else {
        level
    }
}
