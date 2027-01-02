//! 服务端账号级管理数据：OP、白名单与封禁列表。
//!
//! 持久化文件与 Paper/vanilla 兼容（JSON 数组），位于管理目录：
//! `ops.json`、`whitelist.json`、`banned-players.json`。纯内存世界（无管理目录）只保留内存状态。
//!
//! 匹配规则：UUID 或玩家名（ASCII 大小写不敏感）任一命中即生效；封禁条目优先于白名单。
//! 白名单初始开关来自 `QEXED_WHITELIST` 环境变量或 `server.properties` 的
//! `white-list` / `enforce-whitelist`；`/whitelist on|off` 仅改变运行时状态。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// 统一权限桥接：由宿主用 `qexed_permission` 实现并注入，接管本模块的 OP 判定与写入。
///
/// 白名单 / 封禁仍由 [`ServerAdmin`] 自身持久化；bridge 存在时 OP 读写、OP level 0..4
/// 与命令门控全部经宿主的 `PermissionRegistry` / `PermissionHook` 判定，避免两套 OP 状态。
pub trait PermissionBridge: std::fmt::Debug + Send + Sync + 'static {
    /// 按 UUID 文本或玩家名判定是否为 OP（含精细模式与顶替 hook）。
    fn is_operator(&self, uuid_text: &str, name: &str) -> bool;
    /// 设置/取消 OP；`uuid` 可为 `None`（离线按名字预授权），返回状态是否变化。
    fn set_operator(&self, uuid: Option<&str>, name: &str, op: bool) -> bool;
    /// 经当前生效 `PermissionHook` 判定玩家命令权限。
    fn check_command(&self, uuid_text: &str, name: &str, command: &str) -> bool;
    /// 当前 OP 条目快照（Paper 兼容字段）。
    fn op_entries(&self) -> Vec<OperatorEntry>;
}

/// `ops.json` 条目（Paper/vanilla 字段兼容）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OperatorEntry {
    pub uuid: String,
    pub name: String,
    #[serde(default = "default_op_level")]
    pub level: u32,
    #[serde(rename = "bypassesPlayerLimit", default)]
    pub bypasses_player_limit: bool,
}

fn default_op_level() -> u32 {
    4
}

/// `whitelist.json` 条目。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WhitelistEntry {
    #[serde(default)]
    pub uuid: String,
    pub name: String,
}

/// `banned-players.json` 条目。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BanEntry {
    #[serde(default)]
    pub uuid: String,
    pub name: String,
    #[serde(default)]
    pub created: String,
    #[serde(default)]
    pub source: String,
    #[serde(default = "default_expires")]
    pub expires: String,
    #[serde(default)]
    pub reason: String,
}

fn default_expires() -> String {
    "forever".to_string()
}

fn unix_seconds() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_else(|_| "0".to_string())
}

fn uuid_text(uuid: &Uuid) -> String {
    if uuid.is_nil() {
        String::new()
    } else {
        uuid.to_string()
    }
}

fn matches(uuid_text: &str, entry_uuid: &str, entry_name: &str, name: &str) -> bool {
    let uuid_match = !uuid_text.is_empty()
        && !entry_uuid.is_empty()
        && entry_uuid.eq_ignore_ascii_case(uuid_text);
    let name_match = !name.is_empty() && entry_name.eq_ignore_ascii_case(name);
    uuid_match || name_match
}

fn read_json<T: for<'de> Deserialize<'de> + Default>(path: &Path) -> T {
    match fs::read_to_string(path) {
        Ok(raw) => match serde_json::from_str(&raw) {
            Ok(value) => value,
            Err(err) => {
                log::warn!("failed to parse {}: {err}", path.display());
                T::default()
            }
        },
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => T::default(),
        Err(err) => {
            log::warn!("failed to read {}: {err}", path.display());
            T::default()
        }
    }
}

fn write_json<T: Serialize>(path: &Path, value: &T) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    match serde_json::to_string_pretty(value) {
        Ok(raw) => {
            if let Err(err) = fs::write(path, raw) {
                log::warn!("failed to write {}: {err}", path.display());
            }
        }
        Err(err) => log::warn!("failed to serialize {}: {err}", path.display()),
    }
}

/// OP / 白名单 / 封禁状态与持久化（OP 可由宿主注入 [`PermissionBridge`] 统一接管）。
#[derive(Debug, Clone, Default)]
pub struct ServerAdmin {
    dir: Option<PathBuf>,
    whitelist_enabled: bool,
    operators: Vec<OperatorEntry>,
    whitelist: Vec<WhitelistEntry>,
    banned: Vec<BanEntry>,
    bridge: Option<Arc<dyn PermissionBridge>>,
}

impl ServerAdmin {
    /// 从管理目录加载（`None` 仅内存模式）。`whitelist_enabled` 为初始白名单开关。
    pub fn load(dir: Option<PathBuf>, whitelist_enabled: bool) -> Self {
        let mut admin = Self {
            dir,
            whitelist_enabled,
            ..Self::default()
        };
        if let Some(dir) = &admin.dir {
            admin.operators = read_json(&dir.join("ops.json"));
            admin.whitelist = read_json(&dir.join("whitelist.json"));
            admin.banned = read_json(&dir.join("banned-players.json"));
        }
        admin
    }

    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    pub fn whitelist_enabled(&self) -> bool {
        self.whitelist_enabled
    }

    pub fn set_whitelist_enabled(&mut self, enabled: bool) {
        self.whitelist_enabled = enabled;
    }

    pub fn operators(&self) -> &[OperatorEntry] {
        &self.operators
    }

    /// 注入宿主统一权限后端（来自 `qexed_permission`），同步 OP 快照。
    pub fn set_permission_bridge(&mut self, bridge: Arc<dyn PermissionBridge>) {
        self.operators = bridge.op_entries();
        self.bridge = Some(bridge);
    }

    /// 当前注入的统一权限后端（无宿主时返回 `None`）。
    pub fn permission_bridge(&self) -> Option<&Arc<dyn PermissionBridge>> {
        self.bridge.as_ref()
    }

    pub fn whitelist(&self) -> &[WhitelistEntry] {
        &self.whitelist
    }

    pub fn banned(&self) -> &[BanEntry] {
        &self.banned
    }

    pub fn is_operator(&self, uuid: &Uuid, name: &str) -> bool {
        let uuid_text = uuid_text(uuid);
        if let Some(bridge) = &self.bridge {
            return bridge.is_operator(&uuid_text, name);
        }
        self.operators
            .iter()
            .any(|entry| matches(&uuid_text, &entry.uuid, &entry.name, name))
    }

    /// 经当前生效 `PermissionHook` 判定玩家命令权限；无宿主时回退到 OP 身份判定。
    pub fn check_command(&self, uuid: &Uuid, name: &str, command: &str) -> bool {
        let uuid_text = uuid_text(uuid);
        if let Some(bridge) = &self.bridge {
            return bridge.check_command(&uuid_text, name, command);
        }
        self.is_operator(uuid, name)
    }

    /// 设置/取消 OP；`uuid` 可为 `None`（离线按名字预授权，登录时按名字匹配）。
    /// 返回状态是否变化。
    pub fn set_operator(&mut self, uuid: Option<Uuid>, name: &str, op: bool) -> bool {
        if let Some(bridge) = &self.bridge {
            let uuid_text = uuid.as_ref().map(uuid_text);
            let changed = bridge.set_operator(uuid_text.as_deref(), name, op);
            self.operators = bridge.op_entries();
            return changed;
        }
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        let uuid_text = uuid.map(|u| uuid_text(&u)).unwrap_or_default();
        let position = self.operators.iter().position(|entry| {
            matches(&uuid_text, &entry.uuid, &entry.name, name)
        });
        if op {
            if let Some(index) = position {
                let entry = &mut self.operators[index];
                let mut changed = false;
                if entry.name != name && !entry.name.eq_ignore_ascii_case(name) {
                    entry.name = name.to_string();
                    changed = true;
                }
                if !uuid_text.is_empty() && entry.uuid != uuid_text {
                    entry.uuid = uuid_text;
                    changed = true;
                }
                if changed {
                    self.save_operators();
                }
                return changed;
            }
            self.operators.push(OperatorEntry {
                uuid: uuid_text,
                name: name.to_string(),
                level: default_op_level(),
                bypasses_player_limit: false,
            });
            self.save_operators();
            true
        } else if let Some(index) = position {
            self.operators.remove(index);
            self.save_operators();
            true
        } else {
            false
        }
    }

    pub fn add_whitelist(&mut self, uuid: Option<Uuid>, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        let uuid_text = uuid.map(|u| uuid_text(&u)).unwrap_or_default();
        if self
            .whitelist
            .iter()
            .any(|entry| matches(&uuid_text, &entry.uuid, &entry.name, name))
        {
            return false;
        }
        self.whitelist.push(WhitelistEntry {
            uuid: uuid_text,
            name: name.to_string(),
        });
        self.save_whitelist();
        true
    }

    pub fn remove_whitelist(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        let before = self.whitelist.len();
        let empty_uuid = String::new();
        self.whitelist
            .retain(|entry| !matches(&empty_uuid, &entry.uuid, &entry.name, name));
        let changed = self.whitelist.len() != before;
        if changed {
            self.save_whitelist();
        }
        changed
    }

    pub fn is_whitelisted(&self, uuid: &Uuid, name: &str) -> bool {
        let uuid_text = uuid_text(uuid);
        self.whitelist
            .iter()
            .any(|entry| matches(&uuid_text, &entry.uuid, &entry.name, name))
    }

    pub fn ban(&mut self, uuid: Option<Uuid>, name: &str, reason: &str, source: &str) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        let uuid_text = uuid.map(|u| uuid_text(&u)).unwrap_or_default();
        let entry = BanEntry {
            uuid: uuid_text.clone(),
            name: name.to_string(),
            created: unix_seconds(),
            source: source.to_string(),
            expires: default_expires(),
            reason: reason.trim().to_string(),
        };
        if let Some(existing) = self
            .banned
            .iter_mut()
            .find(|e| matches(&uuid_text, &e.uuid, &e.name, name))
        {
            *existing = entry;
        } else {
            self.banned.push(entry);
        }
        self.save_banned();
        true
    }

    pub fn pardon(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        let before = self.banned.len();
        self.banned
            .retain(|entry| !matches("", &entry.uuid, &entry.name, name));
        let changed = self.banned.len() != before;
        if changed {
            self.save_banned();
        }
        changed
    }

    pub fn ban_entry(&self, uuid: &Uuid, name: &str) -> Option<&BanEntry> {
        let uuid_text = uuid_text(uuid);
        self.banned
            .iter()
            .find(|entry| matches(&uuid_text, &entry.uuid, &entry.name, name))
    }

    pub fn is_banned(&self, uuid: &Uuid, name: &str) -> bool {
        self.ban_entry(uuid, name).is_some()
    }

    /// 登录准入检查：封禁优先，其次白名单（OP 可绕过白名单）。
    pub fn login_rejection(&self, uuid: &Uuid, name: &str) -> Option<String> {
        if let Some(entry) = self.ban_entry(uuid, name) {
            return Some(if entry.reason.is_empty() {
                "You are banned from this server.".to_string()
            } else {
                format!("You are banned from this server.\nReason: {}", entry.reason)
            });
        }
        if self.whitelist_enabled
            && !self.is_whitelisted(uuid, name)
            && !self.is_operator(uuid, name)
        {
            return Some("You are not white-listed on this server!".to_string());
        }
        None
    }

    fn save_operators(&self) {
        if let Some(dir) = &self.dir {
            write_json(&dir.join("ops.json"), &self.operators);
        }
    }

    fn save_whitelist(&self) {
        if let Some(dir) = &self.dir {
            write_json(&dir.join("whitelist.json"), &self.whitelist);
        }
    }

    fn save_banned(&self) {
        if let Some(dir) = &self.dir {
            write_json(&dir.join("banned-players.json"), &self.banned);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "qexed-admin-{name}-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn operator_whitelist_and_ban_roundtrip_paper_json() {
        let dir = temp_dir("roundtrip");
        let uuid = Uuid::from_u128(0x1234_5678_9abc_def0_1234_5678_9abc_def0);
        let mut admin = ServerAdmin::load(Some(dir.clone()), true);
        assert!(admin.set_operator(Some(uuid), "Alice", true));
        assert!(!admin.set_operator(Some(uuid), "Alice", true));
        assert!(admin.add_whitelist(Some(uuid), "Alice"));
        assert!(!admin.add_whitelist(Some(uuid), "Alice"));
        assert!(admin.ban(Some(uuid), "Bob", "cheating", "server"));

        let reloaded = ServerAdmin::load(Some(dir.clone()), true);
        assert!(reloaded.is_operator(&uuid, "alice"));
        assert!(reloaded.is_whitelisted(&uuid, "ALICE"));
        assert!(reloaded.is_banned(&uuid, "bob"));
        assert_eq!(
            reloaded.ban_entry(&uuid, "bob").map(|e| e.reason.as_str()),
            Some("cheating")
        );
        assert!(reloaded.operators()[0].uuid.contains('-'));
        assert!(dir.join("ops.json").exists());
        assert!(dir.join("whitelist.json").exists());
        assert!(dir.join("banned-players.json").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn login_rejection_enforces_ban_then_whitelist() {
        let uuid = Uuid::from_u128(7);
        let mut admin = ServerAdmin::load(None, true);
        assert_eq!(
            admin.login_rejection(&uuid, "Cara").as_deref(),
            Some("You are not white-listed on this server!")
        );
        assert!(admin.add_whitelist(Some(uuid), "Cara"));
        assert!(admin.login_rejection(&uuid, "Cara").is_none());

        // 白名单关闭后仍可被 OP 绕过；封禁始终优先。
        admin.set_operator(Some(uuid), "Cara", true);
        admin.set_whitelist_enabled(false);
        assert!(admin.login_rejection(&uuid, "Cara").is_none());
        admin.ban(Some(uuid), "Cara", "griefing", "console");
        assert_eq!(
            admin.login_rejection(&uuid, "Cara").as_deref(),
            Some("You are banned from this server.\nReason: griefing")
        );
        assert!(admin.pardon("cara"));
        assert!(admin.login_rejection(&uuid, "Cara").is_none());
    }

    #[test]
    fn offline_pre_authorization_matches_by_name() {
        let uuid = Uuid::from_u128(42);
        let mut admin = ServerAdmin::load(None, false);
        assert!(admin.set_operator(None, "Steve", true));
        assert!(admin.is_operator(&uuid, "steve"));
        assert!(admin.add_whitelist(None, "Steve"));
        assert!(admin.is_whitelisted(&uuid, "STEVE"));
        assert!(admin.set_operator(None, "Steve", false));
        assert!(!admin.is_operator(&uuid, "Steve"));
        assert!(admin.remove_whitelist("steve"));
        assert!(!admin.is_whitelisted(&uuid, "Steve"));
    }

    #[test]
    fn malformed_json_falls_back_to_empty_lists() {
        let dir = temp_dir("malformed");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("ops.json"), b"{not json").unwrap();
        let admin = ServerAdmin::load(Some(dir.clone()), false);
        assert!(admin.operators().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn permission_bridge_takes_over_ops_while_whitelist_and_ban_stay_local() {
        #[derive(Debug)]
        struct TestBridge(Mutex<Vec<OperatorEntry>>);

        impl PermissionBridge for TestBridge {
            fn is_operator(&self, uuid_text: &str, name: &str) -> bool {
                let uuid_text = uuid_text.trim();
                self.0
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|entry| matches(uuid_text, &entry.uuid, &entry.name, name))
            }
            fn set_operator(&self, uuid: Option<&str>, name: &str, op: bool) -> bool {
                let mut guard = self.0.lock().unwrap();
                let uuid_text = uuid.unwrap_or("");
                let pos = guard
                    .iter()
                    .position(|entry| matches(uuid_text, &entry.uuid, &entry.name, name));
                if op {
                    if pos.is_some() {
                        false
                    } else {
                        guard.push(OperatorEntry {
                            uuid: uuid_text.to_string(),
                            name: name.to_string(),
                            level: 4,
                            bypasses_player_limit: false,
                        });
                        true
                    }
                } else if let Some(index) = pos {
                    guard.remove(index);
                    true
                } else {
                    false
                }
            }
            fn check_command(&self, uuid_text: &str, name: &str, command: &str) -> bool {
                self.is_operator(uuid_text, name) && command == "gamemode survival"
            }
            fn op_entries(&self) -> Vec<OperatorEntry> {
                self.0.lock().unwrap().clone()
            }
        }

        let uuid = Uuid::from_u128(99);
        let mut admin = ServerAdmin::load(None, true);
        admin.set_permission_bridge(Arc::new(TestBridge(Mutex::new(Vec::new()))));
        assert!(admin.set_operator(Some(uuid), "BridgeOp", true));
        assert!(admin.is_operator(&uuid, "bridgeop"));
        assert_eq!(admin.operators().len(), 1);
        assert!(admin.check_command(&uuid, "BridgeOp", "gamemode survival"));
        assert!(!admin.check_command(&uuid, "BridgeOp", "stop"));
        assert_eq!(
            admin.login_rejection(&uuid, "BridgeOp").as_deref(),
            None,
            "OP from unified bridge must bypass whitelist"
        );
        assert!(admin.add_whitelist(Some(uuid), "BridgeOp"));
        assert!(admin.ban(Some(uuid), "BridgeOp", "test", "console"));
        assert!(admin.is_banned(&uuid, "BridgeOp"));
        assert!(admin.set_operator(Some(uuid), "BridgeOp", false));
        assert!(!admin.is_operator(&uuid, "BridgeOp"));
        assert!(admin.operators().is_empty());
    }
}
