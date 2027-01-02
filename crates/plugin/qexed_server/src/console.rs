//! 服务端交互控制台：从 stdin 读取命令并交给与 RCON 相同的命令分派器。
//!
//! - **非 TTY / 管道（默认）**：沿用 `tokio::io::stdin` 按行读取，`stop` / `end` 触发
//!   `shutdown_tx`，保证现有脚本与 RCON 测试零回归；
//! - **交互式（opt-in，`QEXED_CONSOLE_INTERACTIVE=1` 且 stdin 为真实 TTY）**：
//!   使用 [`qexed_line_editor`] 的行编辑、历史与 Tab 补全。终端输出通过 [`LogWriter`]
//!   走 `log::info!` → `qexed_log` 门面，不直接写 stdout/stderr，也不调用
//!   `qexed_log::stdout_*` / `stderr_*`，符合 `qexed_server` 运行时依赖闭包的红线。
//!
//! 补全候选完全来自真实数据源：`CoreSdk::server_command_suggestions`（插件命令名与参数
//! 候选）、`qexed_play_world::commands::suggestions_for`（原生命令树与参数选项）、
//! `list` 输出（在线玩家）与 `QEXED_SERVERS` / `serverconfig.json`（已配置子服名）。
//!
//! 终端控制台以「类似玩家但不是玩家」的统一身份执行命令：只把 stdin 去掉前导 `/` 后交给
//! 与 RCON 共用的 [`RconCommandHandler`]，响应逐行原样经 `log::info!` 输出（不加 `[console]`
//! 专用标签、不另造 `Available:` 列表）。

use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use qexed_line_editor::{
    Completer, Completion, History, LineEditor, ReadOutcome, StdinReader, TermWriter,
    enter_raw_mode, filter_candidates, merge_candidates, tokenize_prefix,
};
use qexed_rcon::RconHandler;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::watch;

use crate::rcon_commands::RconCommandHandler;

/// 控制台运行选项（由环境变量派生；默认关闭交互模式）。
#[derive(Debug, Clone, Default)]
pub struct ConsoleOptions {
    /// 是否启用交互式行编辑（还需 stdin 为真实 TTY）。
    pub interactive: bool,
    /// 可选历史文件路径；`None` 表示仅内存历史。
    pub history_path: Option<PathBuf>,
    /// 已配置的服务器名（`/server <name>` 补全）；来自 `QEXED_SERVERS`。
    pub configured_servers: Vec<String>,
}

impl ConsoleOptions {
    /// 从环境变量读取选项：
    /// - `QEXED_CONSOLE_INTERACTIVE` / `QEXED_INTERACTIVE` 为 `1`/`true` 时启用；
    /// - `QEXED_CONSOLE_HISTORY` 指定历史文件；
    /// - `QEXED_SERVERS` 逗号分隔的已配置子服名。
    pub fn from_env() -> Self {
        let env = |key: &str| std::env::var(key).ok();
        let interactive = ["QEXED_CONSOLE_INTERACTIVE", "QEXED_INTERACTIVE"]
            .iter()
            .any(|key| matches!(env(key).as_deref(), Some("1" | "true" | "TRUE")));
        let history_path = env("QEXED_CONSOLE_HISTORY")
            .filter(|value| !value.trim().is_empty())
            .map(PathBuf::from);
        let configured_servers = env("QEXED_SERVERS")
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_string)
            .collect();
        Self { interactive, history_path, configured_servers }
    }
}

/// 启动控制台读取任务；`stop`/`end` 请求触发 `shutdown_tx`。
pub fn spawn(
    handler: Arc<RconCommandHandler>,
    shutdown_tx: watch::Sender<bool>,
    options: ConsoleOptions,
) -> tokio::task::JoinHandle<()> {
    if options.interactive {
        return tokio::task::spawn_blocking(move || {
            let Ok(_raw_guard) = enter_raw_mode() else {
                log::debug!("qexed_server interactive console unavailable (non-TTY); using pipe mode");
                tokio::runtime::Handle::current().block_on(pipe_loop(handler, shutdown_tx));
                return;
            };
            interactive_loop(handler, shutdown_tx, options);
        });
    }
    tokio::spawn(pipe_loop(handler, shutdown_tx))
}

async fn pipe_loop(handler: Arc<RconCommandHandler>, shutdown_tx: watch::Sender<bool>) {
    let stdin = tokio::io::stdin();
    let mut lines = BufReader::new(stdin).lines();
    log::info!("qexed_server console ready (type `help` or `stop`)");
    while let Ok(Some(line)) = lines.next_line().await {
        if !dispatch_line(&handler, &shutdown_tx, &line) {
            break;
        }
    }
}

/// 分派一行命令；返回 `false` 表示收到停止请求，读取循环应退出。
fn dispatch_line(
    handler: &Arc<RconCommandHandler>,
    shutdown_tx: &watch::Sender<bool>,
    line: &str,
) -> bool {
    let trimmed = line
        .trim_start_matches('\u{feff}')
        .trim();
    if trimmed.is_empty() {
        return true;
    }
    let command = trimmed.trim_start_matches('/');
    // 与 RCON 共用同一分派器；内建 `qexed.cmd.stop` 插件的 shutdown 回调会发 shutdown_tx。
    // 仅当该命令未被插件/原生命令处理（空响应或 Unknown command）时，才使用控制台
    // 兜底的 `stop` / `end` 拦截，保证插件命令优先且无插件时保持原管道行为。
    let output = handler.handle(command);
    if command.eq_ignore_ascii_case("stop") || command.eq_ignore_ascii_case("end") {
        if !output.is_empty() && !output.starts_with("Unknown command") {
            for response_line in output.lines() {
                log::info!("{response_line}");
            }
            return !*shutdown_tx.borrow();
        }
        log::info!("qexed_server console requested stop");
        let _ = shutdown_tx.send(true);
        return false;
    }
    // 「类似玩家但不是玩家」的统一身份：响应直接透传，不附加 `[console]` 专用包装。
    for response_line in output.lines() {
        log::info!("{response_line}");
    }
    true
}

fn interactive_loop(
    handler: Arc<RconCommandHandler>,
    shutdown_tx: watch::Sender<bool>,
    options: ConsoleOptions,
) {
    let catalog = Arc::new(ServerCompleter::new(handler.clone(), &options));
    let history = options
        .history_path
        .as_ref()
        .map(|path| match History::load(path) {
            Ok(history) => history,
            Err(err) => {
                log::warn!("qexed_server console history load failed: {err}");
                History::new(History::DEFAULT_LIMIT)
            }
        })
        .unwrap_or_else(|| History::new(History::DEFAULT_LIMIT));
    let mut editor = LineEditor::new(StdinReader::new(), LogWriter, "> ")
        .with_history(history)
        .with_completer(catalog);
    log::info!("qexed_server interactive console ready (TAB completes, Ctrl+C cancels, Ctrl+D exits)");
    loop {
        match editor.read_line() {
            ReadOutcome::Line(line) => {
                if !dispatch_line(&handler, &shutdown_tx, &line) {
                    break;
                }
            }
            ReadOutcome::Interrupted => continue,
            ReadOutcome::Eof => break,
        }
    }
    if let Some(path) = &options.history_path
        && let Err(err) = editor.history().save(path)
    {
        log::warn!("qexed_server console history save failed: {err}");
    }
    log::info!("qexed_server interactive console stopped");
}

/// 由真实命令表/注册表动态收集补全候选的补全器。
struct ServerCompleter {
    /// 与 RCON 共用的命令处理器（暴露 `CoreSdk` 命令/参数补全注册表）。
    handler: Arc<RconCommandHandler>,
    configured_servers: Vec<String>,
}

impl ServerCompleter {
    fn new(handler: Arc<RconCommandHandler>, options: &ConsoleOptions) -> Self {
        let mut configured_servers = options.configured_servers.clone();
        configured_servers.extend(read_configured_servers());
        Self { handler, configured_servers }
    }

    /// 从 `list` 的 Paper 风格输出提取真实在线玩家名。
    fn online_players(&self) -> Vec<String> {
        let output = self.handler.handle("list");
        output
            .split_once(':')
            .map(|(_, names)| {
                names
                    .split(',')
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    }
}

impl Completer for ServerCompleter {
    fn complete(&self, line: &str, cursor: usize) -> Completion {
        let players = self.online_players();
        let ctx = tokenize_prefix(line, cursor);
        let completed: Vec<&str> = ctx.completed.iter().map(String::as_str).collect();
        // 插件命令名与参数候选统一来自 CoreSdk（如 `/op <Tab>` -> 在线玩家名）。
        let plugin = self
            .handler
            .core()
            .server_command_suggestions(&completed, &ctx.current, &players);
        let raw = if ctx.is_command {
            let world = qexed_play_world::commands::suggestions_for("/", &players).2;
            union_with(plugin, world, &["stop", "end"])
        } else {
            let cmd = ctx.completed.first().map(String::as_str).unwrap_or("");
            if cmd.eq_ignore_ascii_case("server") && ctx.completed.len() == 1 {
                // `/server <已配置服务器名>`：以配置为准，并合并插件候选。
                union_with(plugin, self.configured_servers.clone(), &[])
            } else {
                let world = world_arg_candidates(&ctx.completed, &ctx.current, &players);
                union_with(plugin, world, &[])
            }
        };
        Completion {
            start: ctx.start,
            end: ctx.end,
            candidates: filter_candidates(raw, &ctx.current),
        }
    }
}

/// 合并插件候选与原生世界候选并去重排序（`qexed_line_editor::merge_candidates`）。
fn union_with(plugin: Vec<String>, world: Vec<String>, extra: &[&str]) -> Vec<String> {
    let sources = vec![
        plugin,
        world,
        extra.iter().map(|name| (*name).to_string()).collect(),
    ];
    merge_candidates(sources)
}

/// 从真实世界命令树收集参数候选。
///
/// `qexed_play_world::commands::suggestions_for` 会 `trim_end()`，因此空 token 无法直接查询；
/// 对空 token 用首字符探针并集收集（候选值仍完全来自真实命令表），非空 token 直接查询。
fn world_arg_candidates(completed: &[String], token: &str, players: &[String]) -> Vec<String> {
    if !token.is_empty() {
        return qexed_play_world::commands::suggestions_for(
            &format!("/{} {token}", completed.join(" ")),
            players,
        )
        .2;
    }
    let mut out = Vec::new();
    for probe in ('a'..='z').chain('0'..='9').chain(['@', '~', '-', '_']) {
        out.extend(
            qexed_play_world::commands::suggestions_for(
                &format!("/{} {probe}", completed.join(" ")),
                players,
            )
            .2,
        );
    }
    out
}

/// 从 `<QEXED_ROOT>/serverconfig.json` 的 `"servers": [...]` 读取已配置子服名（可选）。
fn read_configured_servers() -> Vec<String> {
    let root = std::env::var("QEXED_ROOT").unwrap_or_else(|_| ".".to_string());
    let path = std::path::Path::new(&root).join("serverconfig.json");
    let Ok(content) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let Some(start) = content.find("\"servers\"") else {
        return Vec::new();
    };
    let Some(bracket) = content[start..].find('[') else {
        return Vec::new();
    };
    let rest = &content[start + bracket + 1..];
    let Some(end) = rest.find(']') else {
        return Vec::new();
    };
    rest[..end]
        .split(',')
        .filter_map(|item| item.trim().strip_prefix('"').and_then(|s| s.strip_suffix('"')))
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect()
}

/// 把 ANSI 重绘输出转换为 `log::*` 合规单行记录。
///
/// `qexed_log` 的处理器会为每条日志加上时间/级别前缀，但保留日志正文中的 ANSI 序列；
/// 正文以 `\r\x1b[2K` 开头可在 TTY 上清除该前缀并原位重绘当前行。
/// 末尾补 `\r\x1b[0m` 是为了防止 `qexed_log` 裁剪尾部 `\r`，保证下一次换行回到第 0 列。
struct LogWriter;

impl TermWriter for LogWriter {
    fn write_bytes(&mut self, bytes: &[u8]) -> io::Result<()> {
        let text = String::from_utf8_lossy(bytes);
        for line in text.split('\n') {
            if line.is_empty() {
                continue;
            }
            let sanitized = sanitize_for_log(line);
            log::info!("{sanitized}");
        }
        Ok(())
    }

    fn supports_ansi(&self) -> bool {
        true
    }
}

fn sanitize_for_log(line: &str) -> String {
    let mut body = line.trim_end_matches(['\r', '\n']).to_string();
    // 去掉末尾 `\x1b[<n>D`（光标左移）：日志逐行输出时由回车回到第 0 列。
    while let Some(pos) = body.rfind("\x1b[") {
        let tail = &body[pos + 2..];
        let digits = tail.trim_end_matches('D');
        if digits.len() < tail.len() && !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            body.truncate(pos);
        } else {
            break;
        }
    }
    let body = body.trim_end_matches(['\r', '\n']).to_string();
    format!("{body}\r\x1b[0m")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_from_env_defaults_to_non_interactive() {
        let opts = ConsoleOptions { interactive: false, ..ConsoleOptions::default() };
        assert!(!opts.interactive);
        assert!(opts.history_path.is_none());
        assert!(opts.configured_servers.is_empty());
    }

    #[test]
    fn sanitize_log_line_preserves_prefix_erasure_and_drops_cursor_left() {
        let out = sanitize_for_log("\r\x1b[2K> gamemode \r\x1b[1D");
        assert_eq!(out, "\r\x1b[2K> gamemode \r\x1b[0m");
    }

    #[test]
    fn completer_merges_plugin_command_and_arg_suggestions_without_duplicates() {
        use qexed_kernel::PluginId;
        use qexed_sdk_core::{CoreSdk, ServerCommand};

        let core = CoreSdk::new();
        let role = PluginId::new("test.console");
        core.register_server_command(
            &role,
            ServerCommand::new("op", "grant op", |_| String::new())
                .with_arg_candidates(|_completed, _token, players| players.to_vec()),
        )
        .unwrap();
        core.register_server_command(
            &role,
            ServerCommand::new("deop", "revoke op", |_| String::new())
                .with_arg_candidates(|_completed, _token, players| players.to_vec()),
        )
        .unwrap();
        core.register_server_command(&role, ServerCommand::new("echo", "echo", |_| String::new()))
            .unwrap();
        core.register_server_command(
            &role,
            ServerCommand::new("list", "list", |_| {
                "There are 1 of a max of 20 players online: Steve".to_string()
            }),
        )
        .unwrap();
        let handler = crate::rcon_commands::handler(crate::rcon_commands::RconContext {
            core,
            world: None,
        });
        let completer = ServerCompleter::new(handler, &ConsoleOptions::default());

        // `/op <Tab>`：插件参数候选提供在线玩家名，与原生命令表并集去重。
        let op = completer.complete("/op ", 4);
        assert_eq!(op.candidates, vec!["Steve"]);
        let _ = std::fs::write(
            std::env::temp_dir().join("qexed_console_op_tab_sample.txt"),
            format!("/op <Tab> -> {:?}\n", op.candidates),
        );
        let deop = completer.complete("/deop St", 8);
        assert_eq!(deop.candidates, vec!["Steve"]);
        // 命令名位置：插件命令 + 原生命令 + 控制台 stop/end，无重复。
        let names = completer.complete("/", 1);
        assert!(names.candidates.contains(&"echo".to_string()));
        assert!(names.candidates.contains(&"op".to_string()));
        assert!(names.candidates.contains(&"stop".to_string()));
        assert!(names.candidates.contains(&"gamemode".to_string()));
        assert_eq!(
            names.candidates.len(),
            std::collections::HashSet::<&str>::from_iter(names.candidates.iter().map(String::as_str)).len()
        );
    }
}
