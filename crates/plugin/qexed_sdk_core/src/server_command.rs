//! 服务端命令钩子注册表（RCON / 控制台共用的插件命令扩展点）。
//!
//! 与 [`crate::command::CommandBuffer`]（内核确定性方块/实体命令缓冲）不同，本模块面向
//! 控制台/RCON 的文本命令：插件在 `on_register` 中通过
//! [`CoreSdk::register_server_command`](crate::CoreSdk::register_server_command) 注册命令名与
//! 处理闭包；服务端内置命令（`list`/`version`/`plugins`/`tps`）优先，未命中时调用插件命令。
//! 命令全部是冷路径（人工/脚本触发），不在 tick/实体热循环中。

use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, Mutex};

use qexed_kernel::PluginId;

use crate::error::CoreError;

/// 插件命令处理闭包：参数为去空白后的 argv（不含命令名），返回响应文本。
pub type ServerCommandHandler = Arc<dyn Fn(&[&str]) -> String + Send + Sync>;

/// 参数级 Tab 补全闭包：`(已确认 token（含命令名）, 当前 token 前缀, 在线玩家名) -> 候选`。
pub type ServerCommandArgCandidates =
    Arc<dyn Fn(&[&str], &str, &[String]) -> Vec<String> + Send + Sync>;

/// 插件注册的命令。
#[derive(Clone)]
pub struct ServerCommand {
    /// 命令名（如 `wiki`、`qexed:guild`）。
    pub name: String,
    /// 简短描述。
    pub description: String,
    /// 用法文本（如 `/wiki <term>`）。
    pub usage: String,
    /// 处理闭包。
    pub handler: ServerCommandHandler,
    /// 参数级 Tab 补全候选（可选；`None` 表示该命令不提供参数补全）。
    pub arg_candidates: Option<ServerCommandArgCandidates>,
}

impl ServerCommand {
    /// 构造命令（`usage` 默认 `/name`）。
    pub fn new<F>(name: impl Into<String>, description: impl Into<String>, handler: F) -> Self
    where
        F: Fn(&[&str]) -> String + Send + Sync + 'static,
    {
        let name = normalize_command_name(name.into().as_str());
        Self {
            usage: format!("/{name}"),
            name,
            description: description.into(),
            handler: Arc::new(handler),
            arg_candidates: None,
        }
    }

    /// 指定用法文本。
    pub fn with_usage(mut self, usage: impl Into<String>) -> Self {
        self.usage = usage.into();
        self
    }

    /// 指定参数级 Tab 补全闭包；未调用时命令没有参数候选。
    pub fn with_arg_candidates<F>(mut self, candidates: F) -> Self
    where
        F: Fn(&[&str], &str, &[String]) -> Vec<String> + Send + Sync + 'static,
    {
        self.arg_candidates = Some(Arc::new(candidates));
        self
    }
}

/// 已注册命令的只读信息（列出/补全用）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerCommandInfo {
    /// 命令名。
    pub name: String,
    /// 简短描述。
    pub description: String,
    /// 用法文本。
    pub usage: String,
    /// 注册归属插件。
    pub plugin: PluginId,
}

struct RegisteredCommand {
    plugin: PluginId,
    command: ServerCommand,
}

/// 插件命令注册表（`Mutex` 保护；命令调用为冷路径）。
#[derive(Default)]
pub struct ServerCommandRegistry {
    inner: Mutex<BTreeMap<String, RegisteredCommand>>,
}

/// 规范化命令名：去空白、转小写；空/含非法字符返回 `None`。
pub fn normalize_command_name(raw: &str) -> String {
    raw.trim().to_ascii_lowercase()
}

fn valid_command_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':' | '.'))
}

impl ServerCommandRegistry {
    /// 空注册表。
    pub fn new() -> Self {
        Self::default()
    }

    /// 注册命令；同名已被注册时返回 [`CoreError::CommandAlreadyRegistered`]。
    pub fn register(&self, plugin: &PluginId, command: ServerCommand) -> Result<(), CoreError> {
        if !valid_command_name(&command.name) {
            return Err(CoreError::InvalidServerCommand(command.name));
        }
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        if guard.contains_key(&command.name) {
            return Err(CoreError::CommandAlreadyRegistered(command.name));
        }
        guard.insert(
            command.name.clone(),
            RegisteredCommand {
                plugin: plugin.clone(),
                command,
            },
        );
        Ok(())
    }

    /// 注销某插件的指定命令，返回是否移除。
    pub fn unregister(&self, plugin: &PluginId, name: &str) -> bool {
        let name = normalize_command_name(name);
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        if guard.get(&name).is_some_and(|entry| entry.plugin == *plugin) {
            guard.remove(&name);
            true
        } else {
            false
        }
    }

    /// 移除某插件的全部命令，返回移除数量（插件禁用/卸载/清理回滚用）。
    pub fn remove_plugin(&self, plugin: &PluginId) -> usize {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        let before = guard.len();
        guard.retain(|_, entry| entry.plugin != *plugin);
        before - guard.len()
    }

    /// 清空全部命令。
    pub fn clear(&self) {
        self.inner
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .clear();
    }

    /// 已注册命令列表（按命令名排序）。
    pub fn list(&self) -> Vec<ServerCommandInfo> {
        let guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        guard
            .values()
            .map(|entry| ServerCommandInfo {
                name: entry.command.name.clone(),
                description: entry.command.description.clone(),
                usage: entry.command.usage.clone(),
                plugin: entry.plugin.clone(),
            })
            .collect()
    }

    /// 调用命令（不持有锁执行闭包）；未注册返回 `None`。
    pub fn invoke(&self, name: &str, args: &[&str]) -> Option<String> {
        let name = normalize_command_name(name);
        let handler = {
            let guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
            guard.get(&name).map(|entry| entry.command.handler.clone())
        }?;
        Some(handler(args))
    }

    /// Tab 补全候选：命令名位置（`completed` 为空）返回全部已注册命令名，
    /// 参数位置返回该命令声明的 `arg_candidates`；按 `token` 前缀（大小写不敏感）过滤并去重排序。
    ///
    /// `completed` 为已确认 token（含命令名），`players` 为当前在线玩家名。
    pub fn suggestions(&self, completed: &[&str], token: &str, players: &[String]) -> Vec<String> {
        let raw = if completed.is_empty() {
            let guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
            guard.keys().cloned().collect()
        } else {
            let name = normalize_command_name(completed[0].trim_start_matches('/'));
            let candidates = {
                let guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
                guard.get(&name).and_then(|entry| entry.command.arg_candidates.clone())
            };
            candidates
                .map(|candidates| candidates(completed, token, players))
                .unwrap_or_default()
        };
        let needle = token.to_ascii_lowercase();
        let mut seen = HashSet::new();
        let mut out: Vec<String> = raw
            .into_iter()
            .filter(|candidate| {
                !candidate.is_empty()
                    && candidate.to_ascii_lowercase().starts_with(&needle)
                    && seen.insert(candidate.to_ascii_lowercase())
            })
            .collect();
        out.sort_by(|a, b| {
            a.to_ascii_lowercase()
                .cmp(&b.to_ascii_lowercase())
                .then_with(|| a.cmp(b))
        });
        out
    }

    /// 已注册命令数量。
    pub fn len(&self) -> usize {
        self.inner
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .len()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_invoke_and_cleanup_by_plugin() {
        let registry = ServerCommandRegistry::new();
        let plugin = PluginId::new("test.plugin");
        let other = PluginId::new("test.other");
        registry
            .register(
                &plugin,
                ServerCommand::new("Wiki", "wiki lookup", |args| {
                    format!("wiki:{}", args.join(" "))
                }),
            )
            .unwrap();
        assert_eq!(registry.len(), 1);
        assert!(matches!(
            registry.register(&other, ServerCommand::new("wiki", "dup", |_| String::new())),
            Err(CoreError::CommandAlreadyRegistered(_))
        ));
        assert_eq!(registry.invoke("WIKI", &["foo", "bar"]).as_deref(), Some("wiki:foo bar"));
        assert!(!registry.unregister(&other, "wiki"));
        assert!(registry.unregister(&plugin, "wiki"));
        assert_eq!(registry.invoke("wiki", &[]), None);

        registry
            .register(&plugin, ServerCommand::new("a", "a", |_| "a".into()))
            .unwrap();
        registry
            .register(&other, ServerCommand::new("b", "b", |_| "b".into()))
            .unwrap();
        assert_eq!(registry.remove_plugin(&plugin), 1);
        assert_eq!(registry.list().len(), 1);
        assert_eq!(registry.list()[0].plugin, other);
        registry.clear();
        assert!(registry.is_empty());
    }

    #[test]
    fn rejects_invalid_command_names() {
        let registry = ServerCommandRegistry::new();
        let plugin = PluginId::new("test.plugin");
        assert!(matches!(
            registry.register(&plugin, ServerCommand::new("", "empty", |_| "".into())),
            Err(CoreError::InvalidServerCommand(_))
        ));
        assert!(matches!(
            registry.register(&plugin, ServerCommand::new("bad name", "space", |_| "".into())),
            Err(CoreError::InvalidServerCommand(_))
        ));
    }

    #[test]
    fn suggestions_cover_command_names_and_arg_candidates() {
        let registry = ServerCommandRegistry::new();
        let plugin = PluginId::new("test.plugin");
        let players = vec!["Alice".to_string(), "Alex".to_string()];
        registry
            .register(
                &plugin,
                ServerCommand::new("op", "grant op", |_| "ok".into())
                    .with_arg_candidates(move |completed, _token, players| {
                        assert_eq!(completed, &["op"]);
                        players.to_vec()
                    }),
            )
            .unwrap();
        registry
            .register(&plugin, ServerCommand::new("list", "list", |_| "ok".into()))
            .unwrap();
        assert_eq!(registry.suggestions(&[], "", &players), vec!["list", "op"]);
        assert_eq!(registry.suggestions(&[], "o", &players), vec!["op"]);
        assert_eq!(registry.suggestions(&["op"], "Al", &players), vec!["Alex", "Alice"]);
        assert_eq!(registry.suggestions(&["LIST"], "", &players), Vec::<String>::new());
    }
}
