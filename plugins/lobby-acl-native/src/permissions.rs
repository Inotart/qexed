//! 命令权限解析与判定（`*` / `prefix.*` / `group.<名>` 继承、OP、显式拒绝优先）。
//!
//! 仅依赖现有 ABI：`ExternalEvent::Command` 返回非空 `SystemMessage` 即短路宿主命令执行。

use std::collections::BTreeSet;

use serde::Serialize;

use qexed_plugin_api::ExternalPlayer;

use crate::config::{PermissionsConfig, UserConfig};

/// 玩家权限快照（在 `PlayerJoin` 或首次命令事件时解析并缓存）。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct ResolvedPermissions {
    pub primary_group: String,
    pub groups: Vec<String>,
    pub op: bool,
    pub allow_by_default: bool,
    pub allowed: Vec<String>,
    pub denied: Vec<String>,
}

impl ResolvedPermissions {
    /// 按配置解析玩家所属组、继承链、允许/拒绝节点与 OP 身份。
    #[must_use]
    pub fn resolve(config: &PermissionsConfig, player: &ExternalPlayer) -> Self {
        let user = find_user(config, player);
        let mut primary_group = user.group.clone();
        if primary_group.is_empty() {
            primary_group = config.default_group.clone();
        }
        let mut roots: Vec<String> = Vec::new();
        roots.push(primary_group.clone());
        roots.extend(user.groups.iter().cloned());

        // 检查 OP 列表：UUID / 用户名 / "group:<名>"。
        let mut op = false;
        for entry in &config.op {
            if let Some(group) = entry.strip_prefix("group:") {
                let group = group.trim().to_ascii_lowercase();
                if !group.is_empty() && roots.contains(&group) {
                    op = true;
                    roots.push(group);
                }
            } else if entry.eq_ignore_ascii_case(&player.uuid)
                || (!player.username.is_empty() && entry.eq_ignore_ascii_case(&player.username))
            {
                op = true;
            }
        }

        let mut visited = BTreeSet::new();
        let mut groups = Vec::new();
        let mut allowed = BTreeSet::new();
        let mut denied = BTreeSet::new();
        for root in &roots {
            collect_group(config, root, &mut visited, &mut groups, &mut allowed, &mut denied);
        }
        for pattern in &user.permissions {
            allowed.insert(pattern.clone());
        }
        for pattern in &user.denied {
            denied.insert(pattern.clone());
        }

        Self {
            primary_group,
            groups,
            op,
            allow_by_default: config.allow_by_default,
            allowed: allowed.into_iter().collect(),
            denied: denied.into_iter().collect(),
        }
    }

    /// 判断是否允许执行命令；OP 绕过所有拒绝节点，其余情况显式拒绝优先。
    #[must_use]
    pub fn allows(&self, command: &str) -> bool {
        if self.op {
            return true;
        }
        let Some((root, node)) = command_nodes(command) else {
            return true;
        };
        if self
            .denied
            .iter()
            .any(|pattern| node_matches(pattern, &node) || pattern == &root)
        {
            return false;
        }
        if self
            .allowed
            .iter()
            .any(|pattern| node_matches(pattern, &node) || (pattern != &root && node_matches(pattern, &root)))
        {
            return true;
        }
        self.allow_by_default
    }
}

fn find_user(config: &PermissionsConfig, player: &ExternalPlayer) -> UserConfig {
    config
        .users
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(&player.uuid))
        .or_else(|| {
            config
                .users
                .iter()
                .find(|(key, _)| !player.username.is_empty() && key.eq_ignore_ascii_case(&player.username))
        })
        .map_or_else(UserConfig::default, |(_, user)| user.clone())
}

#[allow(clippy::too_many_arguments)]
fn collect_group(
    config: &PermissionsConfig,
    name: &str,
    visited: &mut BTreeSet<String>,
    groups: &mut Vec<String>,
    allowed: &mut BTreeSet<String>,
    denied: &mut BTreeSet<String>,
) {
    let name = name.trim().to_ascii_lowercase();
    if name.is_empty() || !visited.insert(name.clone()) {
        return;
    }
    groups.push(name.clone());
    let Some(group) = config.groups.get(&name) else {
        return;
    };
    for pattern in &group.permissions {
        allowed.insert(pattern.clone());
    }
    for pattern in &group.denied {
        denied.insert(pattern.clone());
    }
    // `group.<名>` 节点与 `inherits` 均触发递归继承。
    for pattern in &group.permissions {
        if let Some(child) = pattern.strip_prefix("group.") {
            collect_group(config, child, visited, groups, allowed, denied);
        }
    }
    for child in &group.inherits {
        collect_group(config, child, visited, groups, allowed, denied);
    }
}

/// 从命令字符串提取 `(根命令, 完整权限节点)`；子命令节点形如 `lobby.status`，
/// 过滤以 `-` 开头的参数。
#[must_use]
pub fn command_nodes(raw: &str) -> Option<(String, String)> {
    let mut parts = raw.trim().trim_start_matches('/').split_whitespace();
    let root = parts.next()?.to_ascii_lowercase();
    if root.is_empty() {
        return None;
    }
    let specific = parts.next().map(str::to_ascii_lowercase).filter(|segment| {
        !segment.starts_with('-')
            && segment
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':'))
    });
    let node = match specific {
        Some(sub) => format!("{root}.{sub}"),
        None => root.clone(),
    };
    Some((root, node))
}

/// 权限节点匹配：`*` 全匹配，`prefix.*` 匹配任意子层级，其余精确匹配。
#[must_use]
pub fn node_matches(pattern: &str, node: &str) -> bool {
    if pattern == "*" {
        return true;
    }
    if let Some(prefix) = pattern.strip_suffix(".*") {
        return node
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with('.'));
    }
    pattern == node
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(uuid: &str, username: &str) -> ExternalPlayer {
        ExternalPlayer {
            uuid: uuid.into(),
            username: username.into(),
            entity_id: 1,
            dimension: "minecraft:overworld".into(),
            language: "zh-CN".into(),
            game_mode: 0,
            x: 0.0,
            y: 64.0,
            z: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            on_ground: true,
        }
    }

    fn sample_config() -> PermissionsConfig {
        PermissionsConfig::from_core_json(
            r#"
            {
              "default_group": "default",
              "allow_by_default": false,
              "op": ["00000000-0000-0000-0000-000000000004", "group:operator"],
              "groups": {
                "default": {
                  "permissions": ["help", "lobby", "group.guest"],
                  "denied": ["gamemode", "give", "tp", "clear"]
                },
                "guest": { "permissions": ["list"] },
                "vip": {
                  "permissions": ["lobby.*", "server.*", "group.default"],
                  "denied": ["lobby.refresh"],
                  "inherits": ["default"]
                },
                "admin": { "permissions": ["*"], "denied": ["stop"], "inherits": [] },
                "operator": { "permissions": ["help"] }
              },
              "users": {
                "00000000-0000-0000-0000-000000000002": { "group": "vip" },
                "00000000-0000-0000-0000-000000000003": { "group": "admin" }
              }
            }
            "#,
        )
        .expect("valid config")
    }

    #[test]
    fn default_group_blocks_privileged_commands_and_inherits_group_node() {
        let cfg = sample_config();
        let p = player("00000000-0000-0000-0000-000000000001", "Alice");
        let perms = ResolvedPermissions::resolve(&cfg, &p);
        assert_eq!(perms.primary_group, "default");
        assert!(perms.groups.contains(&"guest".to_string()));
        assert!(!perms.op);
        assert!(perms.allows("help"));
        assert!(perms.allows("/list"));
        assert!(perms.allows("/lobby"));
        assert!(!perms.allows("gamemode creative"));
        assert!(!perms.allows("/give @s diamond 64"));
        assert!(!perms.allows("/tp 0 64 0"));
        assert!(!perms.allows("/clear"));
        assert!(!perms.allows("/lobby status"));
    }

    #[test]
    fn group_inheritance_wildcards_and_denied_priority() {
        let cfg = sample_config();
        let p = player("00000000-0000-0000-0000-000000000002", "Bob");
        let perms = ResolvedPermissions::resolve(&cfg, &p);
        assert_eq!(perms.primary_group, "vip");
        for name in ["default", "guest", "vip"] {
            assert!(perms.groups.contains(&name.to_string()), "{name} missing from {:?}", perms.groups);
        }
        assert!(perms.allows("/lobby status"));
        assert!(perms.allows("/server survival"));
        assert!(!perms.allows("/lobby refresh"), "explicit denied must beat lobby.*");
        assert!(!perms.allows("/gamemode"), "inherited denied must beat default");
    }

    #[test]
    fn admin_wildcard_is_overridden_by_explicit_denied_but_op_bypasses() {
        let cfg = sample_config();
        let admin = player("00000000-0000-0000-0000-000000000003", "Carol");
        let perms = ResolvedPermissions::resolve(&cfg, &admin);
        assert_eq!(perms.primary_group, "admin");
        assert!(perms.allows("/gamemode creative"));
        assert!(!perms.allows("/stop"));

        let op = player("00000000-0000-0000-0000-000000000004", "Dave");
        let op_perms = ResolvedPermissions::resolve(&cfg, &op);
        assert!(op_perms.op);
        assert!(op_perms.allows("/stop"));
        assert!(op_perms.allows("/gamemode creative"));
    }

    #[test]
    fn op_group_entry_and_username_lookup() {
        let cfg = sample_config();
        let p = player("uuid-new", "Eve");
        let mut cfg = cfg;
        cfg.users.insert(
            "Eve".into(),
            UserConfig {
                group: "operator".into(),
                ..UserConfig::default()
            },
        );
        cfg.normalize();
        let perms = ResolvedPermissions::resolve(&cfg, &p);
        assert!(perms.op);
        assert!(perms.allows("/stop"));
    }

    #[test]
    fn allow_by_default_and_node_matching() {
        let cfg = PermissionsConfig::from_core_json(
            r#"
            {
              "allow_by_default": true,
              "groups": { "default": { "denied": ["danger.*"] } }
            }
            "#,
        )
        .expect("valid config");
        let perms = ResolvedPermissions::resolve(&cfg, &player("u", "X"));
        assert!(perms.allows("help"));
        assert!(!perms.allows("danger.kill"));
        assert!(perms.allows("danger"));

        assert!(node_matches("*", "anything.deep"));
        assert!(node_matches("lobby.*", "lobby.status"));
        assert!(!node_matches("lobby.*", "lobby"));
        assert!(!node_matches("lobby.*", "lobbyish.status"));
        assert_eq!(
            command_nodes("//LOBBY status"),
            Some(("lobby".into(), "lobby.status".into()))
        );
        assert_eq!(command_nodes("/give -1"), Some(("give".into(), "give".into())));
    }

    #[test]
    fn group_cycle_does_not_loop() {
        let cfg = PermissionsConfig::from_core_json(
            r#"
            {
              "groups": {
                "a": { "permissions": ["help", "group.b"] },
                "b": { "permissions": ["list", "group.a"] }
              },
              "users": { "u": { "group": "a" } }
            }
            "#,
        )
        .expect("valid config");
        let perms = ResolvedPermissions::resolve(&cfg, &player("u", "X"));
        assert_eq!(perms.groups, vec!["a", "b"]);
        assert!(perms.allows("help"));
        assert!(perms.allows("list"));
    }
}
