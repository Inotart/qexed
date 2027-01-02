//! 权限判定引擎：原版 OP level 门控 + 类 LuckPerms 精细权限模型。
//!
//! 精细权限语义（参考 v4 `*`/`prefix.*`/`group.` 思路，独立 MIT 实现）：
//! - 组继承来自 `GroupConfig::inherits` 与 `permissions` 中的 `group.<名>` 节点，
//!   带环检测；环边被安全忽略并告警，不会死循环；
//! - `*` 匹配全部节点，`prefix.*` 匹配 `prefix` 及其任意子层级；
//! - 显式 deny 优先于 allow（含玩家覆盖、继承链）；可选 `op_bypasses_deny` 开关；
//! - 玩家单独覆盖来自配置 `[users.<key>]` 与 [`crate::store::PermissionStore`] 的动态记录；
//! - `default_group` 作为未显式分组玩家的根组；未命中任何节点时取 `allow_by_default`。

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::config::PermissionConfig;
use crate::levels::{MAX_OP_LEVEL, OpEntry, clamp_op_level};
use crate::store::{PermissionStore, UserPermissionRecord, normalize_nodes, op_level_of};

/// 生效的权限判定模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionMode {
    /// 原版 OP level 门控（无精细配置时的默认行为）。
    Vanilla,
    /// 类 LuckPerms 组/节点精细权限模式。
    FineGrained,
}

/// 判定原因（便于诊断与第三方 hook 复用）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionReason {
    /// 原版 OP level 满足/不满足要求。
    VanillaLevel,
    /// 命中显式 deny 节点。
    ExplicitDeny,
    /// 命中显式 allow 节点。
    ExplicitAllow,
    /// 未命中任何节点，且 `allow_by_default = true`。
    AllowByDefault,
    /// 未命中任何节点，且 `allow_by_default = false`。
    DenyByDefault,
    /// `op_bypasses_deny = true` 且 level 4 OP 绕过拒绝。
    OpBypass,
}

/// 单次权限检查请求。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionRequest {
    /// 玩家名或 UUID（大小写不敏感）。
    pub player: String,
    /// 命令文本，如 `"gamemode creative"` 或 `"/gamemode"`。
    pub command: String,
    /// 可选的直接权限节点；给出时精细模式直接检查该节点。
    #[serde(default)]
    pub node: Option<String>,
}

impl PermissionRequest {
    /// 构造命令检查请求。
    #[must_use]
    pub fn command(player: impl Into<String>, command: impl Into<String>) -> Self {
        Self {
            player: player.into(),
            command: command.into(),
            node: None,
        }
    }

    /// 构造直接节点检查请求（精细模式）。
    #[must_use]
    pub fn node(player: impl Into<String>, node: impl Into<String>) -> Self {
        let node = node.into();
        Self {
            player: player.into(),
            command: node.clone(),
            node: Some(node),
        }
    }
}

/// 权限检查响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionDecision {
    /// 是否允许。
    pub allowed: bool,
    /// 本次判定使用的模式。
    pub mode: PermissionMode,
    /// 命令所需 OP level（原版模式或诊断值）。
    pub required_level: u8,
    /// 玩家当前 OP level（非 OP 为 0）。
    pub op_level: u8,
    /// 实际参与匹配的权限节点。
    pub node: String,
    /// 判定原因。
    pub reason: PermissionReason,
    /// 拒绝时格式化后的拒绝文案（允许时为空串）。
    pub message: String,
}

impl PermissionDecision {
    fn denied(
        mode: PermissionMode,
        required_level: u8,
        op_level: u8,
        node: String,
        reason: PermissionReason,
        message: String,
    ) -> Self {
        Self {
            allowed: false,
            mode,
            required_level,
            op_level,
            node,
            reason,
            message,
        }
    }

    fn allowed(
        mode: PermissionMode,
        required_level: u8,
        op_level: u8,
        node: String,
        reason: PermissionReason,
    ) -> Self {
        Self {
            allowed: true,
            mode,
            required_level,
            op_level,
            node,
            reason,
            message: String::new(),
        }
    }
}

/// 提取 `(根命令, 权限节点)`；节点可为 `root` 或 `root.<subcommand>`。
#[must_use]
pub fn command_parts(raw: &str) -> Option<(String, String)> {
    let mut parts = raw.trim().trim_start_matches('/').split_whitespace();
    let root = parts.next()?.to_ascii_lowercase();
    if root.is_empty() {
        return None;
    }
    let node = parts
        .next()
        .map(str::to_ascii_lowercase)
        .filter(|sub| {
            !sub.starts_with('-')
                && sub
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':'))
        })
        .map_or_else(|| root.clone(), |sub| format!("{root}.{sub}"));
    Some((root, node))
}

/// 按配置的 `command_nodes` 把 `(root, node)` 映射为最终权限节点。
#[must_use]
pub fn mapped_command_node(config: &PermissionConfig, root: &str, node: &str) -> String {
    if let Some(mapped) = config.command_nodes.get(node) {
        return mapped.clone();
    }
    if let Some(mapped) = config.command_nodes.get(root) {
        if node == root {
            return mapped.clone();
        }
        if let Some(sub) = node
            .strip_prefix(root)
            .and_then(|rest| rest.strip_prefix('.'))
        {
            return format!("{mapped}.{sub}");
        }
    }
    node.to_string()
}

/// 通配节点匹配：`*` 全匹配，`prefix.*` 匹配 `prefix` 及 `prefix.<任意>`，其余精确匹配。
#[must_use]
pub fn node_matches(pattern: &str, node: &str) -> bool {
    let pattern = pattern.trim().to_ascii_lowercase();
    let node = node.trim().to_ascii_lowercase();
    if pattern == "*" {
        return true;
    }
    if let Some(prefix) = pattern.strip_suffix(".*") {
        return node == prefix || node.starts_with(&format!("{prefix}."));
    }
    pattern == node
}

/// 组继承解析结果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroupResolution {
    /// 已解析的组名（含继承链，按发现顺序）。
    pub groups: Vec<String>,
    /// 继承链上的全部 allow 节点。
    pub allow: BTreeSet<String>,
    /// 继承链上的全部 deny 节点。
    pub deny: BTreeSet<String>,
    /// 是否检测到继承环。
    pub cycle_detected: bool,
}

/// 组继承链静态环检测：返回所有检测到的环（已规范化去重排序）。
#[must_use]
pub fn validate_inheritance_cycles(config: &PermissionConfig) -> Vec<Vec<String>> {
    let mut cycles: Vec<Vec<String>> = Vec::new();
    for group_name in config.groups.keys() {
        let mut path = vec![group_name.clone()];
        walk_cycles(config, group_name, &mut path, &mut cycles);
    }
    normalize_cycles(cycles)
}

fn walk_cycles(
    config: &PermissionConfig,
    current: &str,
    path: &mut Vec<String>,
    out: &mut Vec<Vec<String>>,
) {
    for child in group_children(config, current) {
        if let Some(pos) = path.iter().position(|name| name == &child) {
            let mut cycle: Vec<String> = path[pos..].to_vec();
            cycle.push(child);
            out.push(cycle);
        } else if config.groups.contains_key(&child) && path.len() < 64 {
            path.push(child.clone());
            walk_cycles(config, &child, path, out);
            path.pop();
        }
    }
}

fn normalize_cycles(mut cycles: Vec<Vec<String>>) -> Vec<Vec<String>> {
    for cycle in &mut cycles {
        // 去掉末尾重复起点并旋转到字典序最小元素，便于比较。
        if cycle.len() >= 2 && cycle.first() == cycle.last() {
            cycle.pop();
        }
        if let Some(min_pos) = cycle
            .iter()
            .enumerate()
            .min_by_key(|(_, name)| *name)
            .map(|(i, _)| i)
        {
            cycle.rotate_left(min_pos);
        }
    }
    cycles.sort();
    cycles.dedup();
    cycles
}

fn group_children(config: &PermissionConfig, name: &str) -> Vec<String> {
    let Some(group) = config.groups.get(name) else {
        return Vec::new();
    };
    let mut children = group.inherits.clone();
    for pattern in &group.permissions {
        if let Some(child) = pattern.strip_prefix("group.") {
            children.push(child.to_string());
        }
    }
    normalize_nodes(&children)
}

struct GroupWalker<'a> {
    config: &'a PermissionConfig,
    resolution: GroupResolution,
    visited: BTreeSet<String>,
    active: Vec<String>,
    stack: Vec<(String, Vec<String>, usize)>,
}

impl<'a> GroupWalker<'a> {
    fn new(config: &'a PermissionConfig) -> Self {
        Self {
            config,
            resolution: GroupResolution::default(),
            visited: BTreeSet::new(),
            active: Vec::new(),
            stack: Vec::new(),
        }
    }

    fn enter(&mut self, raw: &str) {
        let name = raw.trim().to_ascii_lowercase();
        if name.is_empty() {
            return;
        }
        if self.active.contains(&name) {
            self.resolution.cycle_detected = true;
            log::warn!(target: "qexed_permission", "permission group inheritance cycle detected at `{name}`; ignoring cycle edge");
            return;
        }
        if !self.visited.insert(name.clone()) {
            return;
        }
        self.resolution.groups.push(name.clone());
        let Some(group) = self.config.groups.get(&name) else {
            return;
        };
        for pattern in &group.permissions {
            if !pattern.starts_with("group.") {
                self.resolution.allow.insert(pattern.clone());
            }
        }
        for pattern in &group.denied {
            self.resolution.deny.insert(pattern.clone());
        }
        self.active.push(name.clone());
        let children = group_children(self.config, &name);
        self.stack.push((name, children, 0));
    }

    fn resolve(mut self, roots: &[String]) -> GroupResolution {
        for root in roots {
            self.enter(root);
        }
        while let Some((_, children, index)) = self.stack.last_mut() {
            if *index >= children.len() {
                let (name, _, _) = self.stack.pop().expect("stack top exists");
                if self.active.last().is_some_and(|last| last == &name) {
                    self.active.pop();
                }
                continue;
            }
            let child = children[*index].clone();
            *index += 1;
            self.enter(&child);
        }
        self.resolution
    }
}

/// 解析组继承链（公开便捷入口）。
#[must_use]
pub fn resolve_groups(config: &PermissionConfig, roots: &[String]) -> GroupResolution {
    GroupWalker::new(config).resolve(roots)
}

/// 玩家的完整有效权限视图。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedPlayer {
    /// 规范化玩家键。
    pub player: String,
    /// 主组名。
    pub primary_group: String,
    /// 含继承链的全部组。
    pub groups: Vec<String>,
    /// 有效 allow 节点集。
    pub allow: BTreeSet<String>,
    /// 有效 deny 节点集。
    pub deny: BTreeSet<String>,
    /// 当前 OP level（非 OP 为 0）。
    pub op_level: u8,
    /// 继承链是否出现环。
    pub cycle_detected: bool,
}

/// 合并配置静态定义与存储动态覆盖，解析玩家有效权限。
#[must_use]
pub fn resolve_player(
    config: &PermissionConfig,
    store: &dyn PermissionStore,
    player: &str,
) -> ResolvedPlayer {
    let key = player.trim().to_ascii_lowercase();
    let op_level = op_level_of(store, &key);
    let config_user = config.users.get(&key).cloned().unwrap_or_default();
    let dynamic = match store.load_user(&key) {
        Ok(record) => record.unwrap_or_default().normalized(),
        Err(err) => {
            log::warn!(target: "qexed_permission", "failed to load permission record for `{key}`: {err}; using config only");
            UserPermissionRecord::default()
        }
    };

    let primary_group = config_user
        .group
        .clone()
        .unwrap_or_else(|| config.default_group.clone());
    let mut roots = Vec::new();
    roots.push(primary_group.clone());
    roots.extend(config_user.groups.iter().cloned());
    roots.extend(dynamic.groups.iter().cloned());

    // 配置与动态记录中的 `group.<名>` 也触发组继承。
    for pattern in config_user.permissions.iter().chain(dynamic.allow.iter()) {
        if let Some(group) = pattern.strip_prefix("group.") {
            roots.push(group.to_string());
        }
    }

    let mut resolution = resolve_groups(config, &roots);
    for pattern in config_user.permissions.iter().chain(dynamic.allow.iter()) {
        if !pattern.starts_with("group.") {
            resolution.allow.insert(pattern.clone());
        }
    }
    for pattern in config_user.denied.iter().chain(dynamic.deny.iter()) {
        resolution.deny.insert(pattern.clone());
    }

    ResolvedPlayer {
        player: key,
        primary_group,
        groups: resolution.groups,
        allow: resolution.allow,
        deny: resolution.deny,
        op_level,
        cycle_detected: resolution.cycle_detected,
    }
}

fn matches_either(patterns: &BTreeSet<String>, node: &str, root: &str) -> bool {
    patterns
        .iter()
        .any(|pattern| node_matches(pattern, node) || (root != node && node_matches(pattern, root)))
}

/// 按当前配置对已解析玩家做出权限判定。
#[must_use]
pub fn evaluate(
    config: &PermissionConfig,
    resolved: &ResolvedPlayer,
    command: &str,
    root: &str,
    node: &str,
) -> PermissionDecision {
    let required_level = config.required_op_level(root);
    let mode = if config.is_fine_grained() {
        PermissionMode::FineGrained
    } else {
        PermissionMode::Vanilla
    };

    let (allowed, reason) = match mode {
        PermissionMode::Vanilla => (
            resolved.op_level >= required_level,
            PermissionReason::VanillaLevel,
        ),
        PermissionMode::FineGrained => {
            let denied = matches_either(&resolved.deny, node, root);
            let allowed = matches_either(&resolved.allow, node, root);
            if config.op_bypasses_deny && resolved.op_level >= MAX_OP_LEVEL {
                (true, PermissionReason::OpBypass)
            } else if denied {
                (false, PermissionReason::ExplicitDeny)
            } else if allowed {
                (true, PermissionReason::ExplicitAllow)
            } else if config.allow_by_default {
                (true, PermissionReason::AllowByDefault)
            } else {
                (false, PermissionReason::DenyByDefault)
            }
        }
    };

    if allowed {
        PermissionDecision::allowed(
            mode,
            required_level,
            resolved.op_level,
            node.to_string(),
            reason,
        )
    } else {
        let message = config.format_denied_message(
            &resolved.player,
            command,
            node,
            &resolved.primary_group,
            required_level,
            resolved.op_level,
        );
        PermissionDecision::denied(
            mode,
            required_level,
            resolved.op_level,
            node.to_string(),
            reason,
            message,
        )
    }
}

/// 直接对 `(config, store, request)` 执行完整判定（供第三方 hook / 测试复用）。
#[must_use]
pub fn check_request(
    config: &PermissionConfig,
    store: &dyn PermissionStore,
    request: &PermissionRequest,
) -> PermissionDecision {
    let (root, default_node) = request
        .node
        .as_deref()
        .and_then(command_parts)
        .or_else(|| command_parts(&request.command))
        .unwrap_or_else(|| ("".to_string(), "".to_string()));
    let node = request
        .node
        .as_deref()
        .map(|n| n.trim().to_ascii_lowercase())
        .unwrap_or_else(|| mapped_command_node(config, &root, &default_node));
    let resolved = resolve_player(config, store, &request.player);
    evaluate(config, &resolved, &request.command, &root, &node)
}

/// 判断 OP 条目是否达到指定 level（并处理 `ops.json` 中 > 4 的越界值）。
#[must_use]
pub fn op_entry_satisfies(entry: &OpEntry, required: u8) -> bool {
    clamp_op_level(entry.level) >= required.min(MAX_OP_LEVEL)
}
