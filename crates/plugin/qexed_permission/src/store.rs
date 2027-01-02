//! `PermissionStore`：权限数据后端抽象与默认内存实现。
//!
//! `ops.json` 的文件 I/O 由核心/宿主负责；本插件只通过 [`PermissionStore`] 读写
//! [`OpEntry`]（level / bypassesPlayerLimit）与玩家精细化覆盖记录，不直接访问磁盘。
//! 默认 [`MemoryPermissionStore`] 与可选的 `qexed.database` 适配器实现同一 trait，
//! 两种路径的判定行为完全一致。

use std::collections::BTreeMap;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::levels::{MAX_OP_LEVEL, OpEntry, clamp_op_level};

/// 玩家精细化权限覆盖记录（可按用户名或 UUID 键控，供数据库持久化）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserPermissionRecord {
    /// 玩家名或 UUID 字符串（规范化为小写作为键）。
    pub player: String,
    /// 额外所属组（主组来自配置 `[users.<key>].group` 或 `default_group`）。
    #[serde(default)]
    pub groups: Vec<String>,
    /// 玩家单独 allow 节点。
    #[serde(default)]
    pub allow: Vec<String>,
    /// 玩家单独 deny 节点（优先于 allow）。
    #[serde(default)]
    pub deny: Vec<String>,
}

impl UserPermissionRecord {
    /// 规范化键与节点文本。
    #[must_use]
    pub fn normalized(mut self) -> Self {
        self.player = self.player.trim().to_ascii_lowercase();
        self.groups = self
            .groups
            .iter()
            .map(|g| g.trim().to_ascii_lowercase())
            .filter(|g| !g.is_empty())
            .collect();
        self.allow = normalize_nodes(&self.allow);
        self.deny = normalize_nodes(&self.deny);
        self
    }
}

/// 规范化权限/组节点列表：trim + 小写 + 去重，保留声明顺序。
#[must_use]
pub fn normalize_nodes(nodes: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for node in nodes {
        let clean = node.trim().to_ascii_lowercase();
        if !clean.is_empty() && !out.contains(&clean) {
            out.push(clean);
        }
    }
    out
}

/// 校验 Minecraft 玩家名（1..=16 位 ASCII 字母/数字/下划线），与 `qexed_cmd_api` 一致。
pub fn validate_player_name(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name.len() > 16
        || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(format!("Invalid player name `{name}`"));
    }
    Ok(())
}

/// 权限数据后端：`None` 表示无覆盖/非 OP；写入失败返回错误文本（核心负责真实持久化）。
pub trait PermissionStore: Send + Sync + 'static {
    /// 查询玩家 OP 条目（大小写不敏感）；非 OP 返回 `None`。
    fn op_entry(&self, player: &str) -> Option<OpEntry>;

    /// 设置 OP level（`Some(level)` 夹取到 0..=4）或撤销 OP（`None`）。
    fn set_op(&self, player: &str, level: Option<u8>) -> Result<(), String>;

    /// 已授权 OP 条目（按小写玩家名排序）。
    fn op_entries(&self) -> Vec<OpEntry>;

    /// 加载玩家精细化覆盖记录。
    fn load_user(&self, player: &str) -> Result<Option<UserPermissionRecord>, String>;

    /// 保存/删除玩家精细化覆盖记录（空记录表示删除）。
    fn save_user(&self, record: UserPermissionRecord) -> Result<(), String>;

    /// 存储后端标识（诊断/测试用，默认 `"memory"`）。
    fn backend_name(&self) -> &'static str {
        "memory"
    }
}

#[derive(Debug, Default)]
struct MemoryState {
    ops: BTreeMap<String, OpEntry>,
    users: BTreeMap<String, UserPermissionRecord>,
}

/// 默认内存权限存储（无文件 I/O，可由宿主替换为 `ops.json` 支持实现）。
#[derive(Debug, Default)]
pub struct MemoryPermissionStore {
    state: Mutex<MemoryState>,
}

impl MemoryPermissionStore {
    /// 空存储。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 由宿主注入 `ops.json` 解析出的 OP 条目构造存储。
    #[must_use]
    pub fn with_ops(entries: impl IntoIterator<Item = OpEntry>) -> Self {
        let mut ops = BTreeMap::new();
        for entry in entries {
            let key = entry.name.trim().to_ascii_lowercase();
            if !key.is_empty() {
                let mut normalized = entry;
                normalized.level = clamp_op_level(normalized.level);
                ops.insert(key, normalized);
            }
        }
        Self {
            state: Mutex::new(MemoryState {
                ops,
                users: BTreeMap::new(),
            }),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, MemoryState> {
        self.state.lock().unwrap_or_else(|err| err.into_inner())
    }
}

impl PermissionStore for MemoryPermissionStore {
    fn op_entry(&self, player: &str) -> Option<OpEntry> {
        self.lock()
            .ops
            .get(&player.trim().to_ascii_lowercase())
            .cloned()
    }

    fn set_op(&self, player: &str, level: Option<u8>) -> Result<(), String> {
        let key = player.trim();
        validate_player_name(key)?;
        let key = key.to_ascii_lowercase();
        let mut guard = self.lock();
        match level {
            Some(level) => {
                let entry = guard
                    .ops
                    .entry(key)
                    .or_insert_with(|| OpEntry::new(player.trim(), 0));
                entry.name = player.trim().to_string();
                entry.level = clamp_op_level(level);
            }
            None => {
                guard.ops.remove(&key);
            }
        }
        Ok(())
    }

    fn op_entries(&self) -> Vec<OpEntry> {
        self.lock().ops.values().cloned().collect()
    }

    fn load_user(&self, player: &str) -> Result<Option<UserPermissionRecord>, String> {
        Ok(self
            .lock()
            .users
            .get(&player.trim().to_ascii_lowercase())
            .cloned())
    }

    fn save_user(&self, record: UserPermissionRecord) -> Result<(), String> {
        let record = record.normalized();
        if record.player.is_empty() {
            return Err("empty player key".to_string());
        }
        let mut guard = self.lock();
        if record.groups.is_empty() && record.allow.is_empty() && record.deny.is_empty() {
            guard.users.remove(&record.player);
        } else {
            guard.users.insert(record.player.clone(), record);
        }
        Ok(())
    }

    fn backend_name(&self) -> &'static str {
        "memory"
    }
}

/// 便捷检查：玩家当前 OP level（非 OP 为 0）。
#[must_use]
pub fn op_level_of(store: &dyn PermissionStore, player: &str) -> u8 {
    store
        .op_entry(player)
        .map_or(0, |entry| clamp_op_level(entry.level))
}

/// 便捷检查：玩家 OP level 是否达到 `required`。
#[must_use]
pub fn op_level_satisfies(store: &dyn PermissionStore, player: &str, required: u8) -> bool {
    op_level_of(store, player) >= required.min(MAX_OP_LEVEL)
}
