//! 服务端交互控制台：从 stdin 读取命令并交给与 RCON 相同的命令分派器。
//!
//! - **非 TTY / 管道（降级）**：沿用 `tokio::io::stdin` 按行读取，`stop` / `end` 触发
//!   `shutdown_tx`，保证现有脚本与 RCON 测试零回归；
//! - **交互式（默认，stdin 为真实 TTY 且未显式关闭）**：
//!   使用 [`qexed_line_editor`] 的行编辑、历史与 Tab 补全。行编辑 ANSI 重绘经
//!   [`qexed_log::interactive_terminal_write`] 无前缀原始终端通道输出（不经 `log::info!`，
//!   避免 `tklog::ASYNC_LOG` 前缀与自动换行破坏原位重绘），命令响应/系统日志仍走 `log::info!`；
//!   两者分别位于 `qexed_log` 门面与 `log` 门面，不直写 stdout/stderr，也不调用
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
    enter_raw_mode, filter_candidates, merge_candidates, stdin_is_tty, tokenize_prefix,
};
use qexed_rcon::RconHandler;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::watch;

use crate::rcon_commands::RconCommandHandler;

/// 控制台运行选项（由环境变量派生；真实 TTY 默认启用交互模式）。
#[derive(Debug, Clone, Default)]
pub struct ConsoleOptions {
    /// 是否启用交互式行编辑（还需 `enter_raw_mode()` 成功，即 stdin 为真实 TTY）。
    pub interactive: bool,
    /// 可选历史文件路径；`None` 表示仅内存历史。
    pub history_path: Option<PathBuf>,
    /// 已配置的服务器名（`/server <name>` 补全）；来自 `QEXED_SERVERS`。
    pub configured_servers: Vec<String>,
}

impl ConsoleOptions {
    /// 从环境变量与 stdin TTY 探测读取选项：
    /// - 默认真实 TTY 启用交互模式；`QEXED_CONSOLE_INTERACTIVE` / `QEXED_INTERACTIVE`
    ///   设为 `0`/`false`（或 `off`/`no`）显式关闭，管道/非 TTY 自动降级；
    /// - `QEXED_CONSOLE_HISTORY` 指定历史文件；
    /// - `QEXED_SERVERS` 逗号分隔的已配置子服名。
    pub fn from_env() -> Self {
        Self::from_env_with(stdin_is_tty(), |key| std::env::var(key).ok())
    }

    /// 由 TTY 判定与环境变量查询构造选项（纯逻辑，便于单测与降级路径验证）。
    fn from_env_with(is_tty: bool, lookup: impl Fn(&str) -> Option<String>) -> Self {
        let env = |key: &str| lookup(key);
        let interactive = resolve_interactive(
            is_tty,
            env("QEXED_CONSOLE_INTERACTIVE").as_deref(),
            env("QEXED_INTERACTIVE").as_deref(),
        );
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

/// 纯函数：根据 TTY 探测与显式开关决定交互模式。
///
/// - 未设置任何开关时按 `is_tty`（来自 `stdin_is_tty()`，与 `enter_raw_mode()` 同一判定）；
/// - 显式关闭优先于显式开启；主开关 `QEXED_CONSOLE_INTERACTIVE` 优先于兼容开关
///   `QEXED_INTERACTIVE`。
fn resolve_interactive(is_tty: bool, console: Option<&str>, legacy: Option<&str>) -> bool {
    fn parse(value: Option<&str>) -> Option<bool> {
        match value.map(str::trim) {
            Some("0" | "false" | "FALSE" | "False" | "off" | "OFF" | "no" | "NO") => Some(false),
            Some("1" | "true" | "TRUE" | "True" | "on" | "ON" | "yes" | "YES") => Some(true),
            _ => None,
        }
    }
    parse(console).or_else(|| parse(legacy)).unwrap_or(is_tty)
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
    let mut editor = LineEditor::new(StdinReader::new(), RawTermWriter::default(), "> ")
        .with_history(history)
        .with_completer(catalog)
        .with_color_enabled(true);
    // 仅交互 TTY 启用日志正文的 Minecraft 颜色码 → ANSI 转换（非 TTY/NO_COLOR 自动禁用）。
    qexed_log::set_ansi_color_enabled(true);
    // 进入交互模式时先换到干净新行，确保就绪提示与提示符不与启动日志重叠。
    let _ = qexed_log::interactive_terminal_write(b"\r\n");
    log::info!(
        "qexed_server interactive console ready (TAB completes, Ctrl+C cancels, Ctrl+D exits; QEXED_CONSOLE_INTERACTIVE=0 disables)"
    );
    settle_async_logs();
    editor.redraw_prompt();
    loop {
        // 命令执行 / 异步日志期间窗口可能缩放；读取下一行前同步尺寸并重绘。
        editor.refresh_size();
        match editor.read_line() {
            ReadOutcome::Line(line) => {
                // Enter 已由编辑器输出 \r\n；清理当前行状态，保证命令响应从行首开始。
                let _ = qexed_log::interactive_terminal_write(b"\r\x1b[2K");
                if !dispatch_line(&handler, &shutdown_tx, &line) {
                    break;
                }
                // 等待响应经 ASYNC_LOG 全部写出后再恢复提示符，避免异步日志覆盖到 `> ` 之后。
                settle_async_logs();
                editor.redraw_prompt();
            }
            ReadOutcome::Interrupted => {
                settle_async_logs();
                editor.redraw_prompt();
            }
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

/// 交互控制台的 ANSI 原位重绘输出汇：按帧缓冲后走 [`qexed_log::interactive_terminal_write`]
/// 原始终端通道，不经 `log::info!`、不附加时间/级别/模块前缀与自动换行。
///
/// `write!` 会把一次重绘拆成多个 `write_bytes` 片段（如 `\r\x1b[2K`、`> `、`ga`），
/// 必须缓冲到 `flush()` 后一次性写出，保证同一帧在 stdout 锁内原子输出，
/// 不会与 `qexed_log` 异步日志的某条前缀交错。
#[derive(Default)]
struct RawTermWriter {
    pending: Vec<u8>,
}

impl RawTermWriter {
    /// 取出当前已缓冲的完整 ANSI 帧（纯逻辑，便于单测断言）。
    fn take_frame(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.pending)
    }
}

impl TermWriter for RawTermWriter {
    fn write_bytes(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.pending.extend_from_slice(bytes);
        Ok(())
    }

    fn flush(&mut self) -> io::Result<()> {
        let frame = self.take_frame();
        if !frame.is_empty() {
            qexed_log::interactive_terminal_write(&frame)?;
        }
        Ok(())
    }

    fn supports_ansi(&self) -> bool {
        true
    }
}

/// 等待 `tklog::ASYNC_LOG` 的异步队列排空（`ASYNC_LOG` 未提供同步 flush API）。
/// 仅用于交互 TUI 与 `log::info!` 命令响应的顺序衔接，不影响非 TTY 管道模式。
fn settle_async_logs() {
    std::thread::sleep(std::time::Duration::from_millis(30));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_from_env_defaults_to_non_interactive_struct() {
        let opts = ConsoleOptions { interactive: false, ..ConsoleOptions::default() };
        assert!(!opts.interactive);
        assert!(opts.history_path.is_none());
        assert!(opts.configured_servers.is_empty());
    }

    #[test]
    fn options_from_env_with_enables_interactive_by_default_on_tty() {
        let opts = ConsoleOptions::from_env_with(true, |_| None);
        assert!(opts.interactive, "真实 TTY 且开关缺省时必须默认启用交互控制台");
        let opts = ConsoleOptions::from_env_with(true, |key| match key {
            "QEXED_SERVERS" => Some("lobby, rpg-1".to_string()),
            "QEXED_CONSOLE_HISTORY" => Some("history.txt".to_string()),
            _ => None,
        });
        assert!(opts.interactive);
        assert_eq!(opts.history_path, Some(PathBuf::from("history.txt")));
        assert_eq!(opts.configured_servers, vec!["lobby", "rpg-1"]);
    }

    #[test]
    fn options_from_env_with_explicit_disable_and_non_tty_fallback() {
        for off in ["0", "false", "FALSE", "off", "no"] {
            let opts = ConsoleOptions::from_env_with(true, |key| {
                (key == "QEXED_CONSOLE_INTERACTIVE").then(|| off.to_string())
            });
            assert!(!opts.interactive, "QEXED_CONSOLE_INTERACTIVE={off} 必须关闭交互模式");
            let opts = ConsoleOptions::from_env_with(true, |key| {
                (key == "QEXED_INTERACTIVE").then(|| off.to_string())
            });
            assert!(!opts.interactive, "兼容开关 QEXED_INTERACTIVE={off} 必须关闭交互模式");
        }
        // 非 TTY 降级：即使显式开启，enter_raw_mode 仍会失败并由 spawn 走 pipe_loop。
        let opts = ConsoleOptions::from_env_with(false, |_| None);
        assert!(!opts.interactive);
    }

    #[test]
    fn resolve_interactive_precedence_and_legacy_compat() {
        assert!(resolve_interactive(true, None, None));
        assert!(!resolve_interactive(false, None, None));
        assert!(resolve_interactive(false, Some("1"), None));
        assert!(resolve_interactive(false, None, Some("true")));
        // 主开关优先，显式关闭优先于任何开启。
        assert!(!resolve_interactive(true, Some("0"), Some("1")));
        assert!(resolve_interactive(true, Some("1"), Some("0")));
        // 无效值按未设置处理。
        assert!(resolve_interactive(true, Some(""), None));
        assert!(!resolve_interactive(false, Some("maybe"), None));
    }

    #[test]
    fn raw_term_writer_buffers_ansi_frame_without_prefix_or_extra_newline() {
        let mut writer = RawTermWriter::default();
        assert!(writer.supports_ansi());
        // `write!` 逐片段写入：缓冲到同一次 flush 后作为单帧原样输出。
        assert!(writer.write_bytes(b"\r\x1b[2K").is_ok());
        assert_eq!(writer.pending, b"\r\x1b[2K");
        assert!(writer.write_bytes(b"> ").is_ok());
        assert!(writer.write_bytes(b"help ").is_ok());
        assert_eq!(writer.pending, b"\r\x1b[2K> help ");
        assert_eq!(writer.take_frame(), b"\r\x1b[2K> help ");
        assert!(writer.pending.is_empty());

        // 候选列表同样原样透传，不附加任何日志前缀或复位尾缀。
        assert!(writer.write_bytes(b"\r\ndeop  help  list\r\n").is_ok());
        assert_eq!(writer.take_frame(), b"\r\ndeop  help  list\r\n");
        assert!(writer.pending.is_empty());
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
