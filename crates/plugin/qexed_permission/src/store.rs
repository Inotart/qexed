//! `PermissionStore`：权限数据后端抽象、默认内存实现与 Paper 兼容 `ops.json` 文件实现。
//!
//! [`FilePermissionStore`] 是服务端唯一的 `ops.json` 读写后端（Paper/vanilla 字段兼容），
//! 由宿主注入 [`crate::plugin::QexedPermissionPlugin::with_store`]；
//! OP level 0..4 判定、精细权限与顶替 hook 统一由 `qexed_permission` 提供，
//! 默认 [`MemoryPermissionStore`] 与可选的 `qexed.database` 适配器实现同一 trait，
//! 两种路径的判定行为完全一致。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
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

    /// 按 UUID 文本与玩家名查询 OP 条目（任一命中即生效；默认仅按玩家名）。
    fn op_entry_by_identity(&self, uuid_text: &str, name: &str) -> Option<OpEntry> {
        if !name.trim().is_empty()
            && let Some(entry) = self.op_entry(name)
        {
            return Some(entry);
        }
        if !uuid_text.is_empty() {
            self.op_entry(uuid_text)
        } else {
            None
        }
    }

    /// 按 UUID 文本与玩家名设置/撤销 OP，返回状态是否变化（默认仅按玩家名）。
    fn set_op_by_identity(
        &self,
        _uuid: Option<&str>,
        name: &str,
        level: Option<u8>,
    ) -> Result<bool, String> {
        self.set_op(name, level).map(|_| true)
    }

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

#[derive(Debug, Default)]
struct FileState {
    ops: Vec<OpEntry>,
    users: BTreeMap<String, UserPermissionRecord>,
}

/// Paper/vanilla 兼容 `ops.json` 文件权限存储：服务端唯一 OP 持久化后端。
///
/// 字段与 `qexed_play_admin::OperatorEntry` 一致（`uuid` / `name` / `level` /
/// `bypassesPlayerLimit`）；缺失 `level` 按原版默认 4，读入越界值夹取到 0..=4。
/// 名称与 UUID 任一命中即视为 OP（ASCII 大小写不敏感）；持久化失败时返回错误文本。
#[derive(Debug)]
pub struct FilePermissionStore {
    path: PathBuf,
    state: Mutex<FileState>,
}

impl FilePermissionStore {
    /// 打开（或创建空表）指定 `ops.json` 路径；损坏的 JSON 回退为空表并告警。
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, String> {
        let path = path.into();
        let ops = if path.exists() {
            let raw = fs::read_to_string(&path).map_err(|err| err.to_string())?;
            if raw.trim().is_empty() {
                Vec::new()
            } else {
                serde_json::from_str::<Vec<OpEntry>>(&raw).unwrap_or_else(|err| {
                    log::warn!(
                        target: "qexed_permission",
                        "failed to parse {}: {err}; using empty ops list",
                        path.display()
                    );
                    Vec::new()
                })
            }
        } else {
            Vec::new()
        };
        let ops = ops
            .into_iter()
            .map(|mut entry| {
                entry.level = clamp_op_level(entry.level);
                entry
            })
            .collect();
        Ok(Self {
            path,
            state: Mutex::new(FileState {
                ops,
                users: BTreeMap::new(),
            }),
        })
    }

    /// `ops.json` 文件路径。
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, FileState> {
        self.state.lock().unwrap_or_else(|err| err.into_inner())
    }

    fn find_position(ops: &[OpEntry], uuid_text: &str, name: &str) -> Option<usize> {
        ops.iter().position(|entry| {
            (!uuid_text.is_empty()
                && !entry.uuid.is_empty()
                && entry.uuid.eq_ignore_ascii_case(uuid_text))
                || (!name.is_empty() && entry.name.eq_ignore_ascii_case(name))
                || (!name.is_empty()
                    && uuid_text.is_empty()
                    && !entry.uuid.is_empty()
                    && entry.uuid.eq_ignore_ascii_case(name))
        })
    }

    fn write_ops(&self, ops: &[OpEntry]) -> Result<(), String> {
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|err| err.to_string())?;
        }
        let json = serde_json::to_string_pretty(ops).map_err(|err| err.to_string())?;
        fs::write(&self.path, json).map_err(|err| err.to_string())
    }

    /// 按 UUID 文本与玩家名设置/撤销 OP，返回状态是否变化。
    ///
    /// `level = None` 撤销；`Some(level)` 夹取到 0..=4（缺省授权用
    /// [`DEFAULT_OPS_JSON_LEVEL`]）。`uuid` 可为 `None`（离线按名字预授权）。
    pub fn set_op_entry(
        &self,
        uuid: Option<&str>,
        name: &str,
        level: Option<u8>,
    ) -> Result<bool, String> {
        let name = name.trim();
        let uuid_text = uuid.map(str::trim).unwrap_or("");
        let uuid_text = if uuid_text.is_nil_like() {
            ""
        } else {
            uuid_text
        };
        if name.is_empty() && uuid_text.is_empty() {
            return Err("empty player name and uuid".to_string());
        }
        if !name.is_empty() {
            validate_player_name(name)?;
        }

        let mut guard = self.lock();
        let position = Self::find_position(&guard.ops, uuid_text, name);
        let next = match (level, position) {
            (None, Some(index)) => {
                let mut ops = guard.ops.clone();
                ops.remove(index);
                ops
            }
            (None, None) => return Ok(false),
            (Some(raw_level), Some(index)) => {
                let mut ops = guard.ops.clone();
                let entry = &mut ops[index];
                let desired = clamp_op_level(raw_level);
                let changed = entry.level != desired
                    || !entry.name.eq_ignore_ascii_case(name)
                    || (!uuid_text.is_empty() && !entry.uuid.eq_ignore_ascii_case(uuid_text));
                if !changed {
                    return Ok(false);
                }
                if !name.is_empty() {
                    entry.name = name.to_string();
                }
                if !uuid_text.is_empty() {
                    entry.uuid = uuid_text.to_string();
                }
                entry.level = desired;
                ops
            }
            (Some(raw_level), None) => {
                let mut ops = guard.ops.clone();
                ops.push(OpEntry {
                    uuid: uuid_text.to_string(),
                    name: name.to_string(),
                    level: clamp_op_level(raw_level),
                    bypasses_player_limit: false,
                });
                ops
            }
        };
        self.write_ops(&next)?;
        guard.ops = next;
        Ok(true)
    }

    /// 当前 `ops.json` 条目快照（按小写玩家名排序）。
    #[must_use]
    pub fn ops_json(&self) -> Vec<OpEntry> {
        let mut ops = self.lock().ops.clone();
        ops.sort_by_key(|entry| entry.name.to_ascii_lowercase());
        ops
    }
}

/// 判定 UUID 文本是否为空或 nil UUID。
trait UuidTextExt {
    fn is_nil_like(&self) -> bool;
}

impl UuidTextExt for str {
    fn is_nil_like(&self) -> bool {
        self.trim().is_empty()
            || self.eq_ignore_ascii_case("00000000-0000-0000-0000-000000000000")
            || self.eq_ignore_ascii_case("00000000000000000000000000000000")
    }
}

impl PermissionStore for FilePermissionStore {
    fn op_entry(&self, player: &str) -> Option<OpEntry> {
        let key = player.trim();
        if key.is_empty() {
            return None;
        }
        let guard = self.lock();
        Self::find_position(&guard.ops, "", key)
            .map(|index| guard.ops[index].clone())
    }

    fn op_entry_by_identity(&self, uuid_text: &str, name: &str) -> Option<OpEntry> {
        let uuid_text = uuid_text.trim();
        let uuid_text = if uuid_text.is_nil_like() {
            ""
        } else {
            uuid_text
        };
        let guard = self.lock();
        Self::find_position(&guard.ops, uuid_text, name.trim())
            .map(|index| guard.ops[index].clone())
    }

    fn set_op(&self, player: &str, level: Option<u8>) -> Result<(), String> {
        self.set_op_entry(None, player, level).map(|_| ())
    }

    fn set_op_by_identity(
        &self,
        uuid: Option<&str>,
        name: &str,
        level: Option<u8>,
    ) -> Result<bool, String> {
        self.set_op_entry(uuid, name, level)
    }

    fn op_entries(&self) -> Vec<OpEntry> {
        self.ops_json()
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
        "ops.json"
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
