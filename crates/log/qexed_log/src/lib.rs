//! `qexed_log`：全局日志服务（基于 `tklog` + `log` 门面）。
//!
//! 项目内禁止使用 `println!` / `print!` / `eprintln!` / `eprint!`：
//! - 服务端/库运行日志统一通过 `log::{trace,debug,info,warn,error}!` 输出，
//!   由 [`init`] 注册的 `qexed_log` 处理器同时写入控制台与轮转文件；
//! - CLI 的结构化数据输出（JSON、协议行、benchmark 结果）仅限独立 CLI 工具/示例/测试
//!   通过 [`stdout_line`] / [`stdout_write`] 写入 stdout，错误/诊断通过 [`stderr_line`] /
//!   [`stderr_write`] 写入 stderr，保持机器可解析格式，不经过日志前缀；
//! - **`bin qexed_server` 运行时依赖闭包内（含其链接的 lib 与主二进制）禁止调用
//!   [`stdout_line`]/[`stdout_write`]/[`stderr_line`]/[`stderr_write`] 或直接写 stdout/stderr**；
//!   调试信息使用 `log::debug!()` / `tklog::debug!()`，普通日志走 `log::*`。
//!
//! 约束由 `tests/no_print_macros.rs` 在 `cargo test --workspace` 中强制检查。

pub mod config;
pub mod error;

use std::io::{self, IsTerminal, Write};
use std::sync::atomic::{AtomicBool, Ordering};

use config::LogConfig;
use qexed_config::Config;
use tklog::ASYNC_LOG;

/// 彩色日志输出开关（仅由 `qexed_server` 交互 TTY 入口通过 [`set_ansi_color_enabled`] 打开）。
static ANSI_COLOR_ENABLED: AtomicBool = AtomicBool::new(false);

/// 启用/禁用交互 TTY 的日志正文彩色输出。
///
/// 仅当 `enabled` 为真、stdout 为真实终端且未设置 `NO_COLOR` 时生效；
/// 非 TTY/管道模式或 `NO_COLOR` 下保持纯文本，避免污染日志文件与机器可解析输出。
/// 命名刻意避开 `stdout_*` / `stderr_*`，符合 `qexed_server` 运行时依赖闭包约束。
pub fn set_ansi_color_enabled(enabled: bool) {
    let allowed = enabled
        && std::env::var_os("NO_COLOR").is_none()
        && io::stdout().is_terminal();
    ANSI_COLOR_ENABLED.store(allowed, Ordering::Relaxed);
}

/// 当前是否允许将 Minecraft 颜色/格式码转为 ANSI 输出。
pub fn ansi_color_enabled() -> bool {
    ANSI_COLOR_ENABLED.load(Ordering::Relaxed)
}

/// 初始化全局日志服务。
///
/// 会自动初始化一次进程级配置根目录（`QEXED_CONFIG_ROOT`，默认当前工作目录），
/// 读取/生成 `<root>/log.toml`（[`LogConfig`]），注册 `log` 门面。
/// 重复调用安全（`log::set_logger` 与 `init_config_path` 的已初始化错误均被忽略）。
#[allow(clippy::borrow_interior_mutable_const)] // tklog::ASYNC_LOG 是 once_cell::sync::Lazy 常量
pub async fn init() -> Result<(), error::LogError> {
    ensure_config_root()?;
    let config = LogConfig::load_and_create_default(true)?;
    let level = config.level.as_tklog();
    ASYNC_LOG
        .set_level(level)
        .set_cutmode_by_time(
            &config.filename,
            config.mode.as_tklog(),
            config.maxbackups,
            config.compress,
        )
        .await;
    if config.json {
        ASYNC_LOG.set_formatter(
            "{\"level\":\"{level}\",\"time\":\"{time}\",\"file\":\"{file}\",\"message\":\"{message}\"}\n",
        );
    } else {
        ASYNC_LOG.set_console(false).set_custom_handler(log_handler);
    }
    ASYNC_LOG.uselog();
    Ok(())
}

fn ensure_config_root() -> Result<(), error::LogError> {
    let root = std::env::var("QEXED_CONFIG_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| {
            std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."))
        });
    match qexed_config::init_config_path(root) {
        Ok(()) | Err(qexed_config::error::ConfigError::AlreadyInitialized) => Ok(()),
        Err(err) => Err(err.into()),
    }
}

fn log_handler(log: &tklog::LogContext) -> bool {
    if log.level == tklog::LEVEL::Off {
        return false;
    }

    let time = chrono::Local::now().format("%H:%M:%S");
    if log.modname == "qexed_wasm_runtime::modern::log" {
        let prefix = format!("{time} [{}] ", format_level(&log.level));
        write_console_log(&prefix, &log.log_body);
    } else {
        let package_name = log.modname.split("::").next().unwrap_or(&log.modname);
        let prefix = format!(
            "{time} [{}]{} [{}] ",
            format_level(&log.level),
            format_level_space(&log.level),
            qexed_language::t(package_name),
        );
        write_console_log(&prefix, &log.log_body);
    }

    true
}

fn write_console_log(prefix: &str, body: &str) {
    let body = body.trim_end_matches(['\r', '\n']);
    let color = ansi_color_enabled();
    let mut stdout = std::io::stdout().lock();

    if body.is_empty() {
        let line = format_console_log_line(prefix.trim_end(), "", color);
        let _ = writeln!(stdout, "{line}");
        let _ = stdout.flush();
        return;
    }

    for line in body.lines() {
        let rendered = format_console_log_line(prefix, line, color);
        let _ = writeln!(stdout, "{rendered}");
    }

    let _ = stdout.flush();
}

/// 纯函数：按彩色开关渲染一行控制台日志；启用时转换 `§`/`&` 颜色码并追加 `\x1b[0m` 复位，
/// 避免颜色泄漏到后续日志前缀。
fn format_console_log_line(prefix: &str, body: &str, color: bool) -> String {
    if color {
        format!("{prefix}{}\x1b[0m", minecraft_to_ansi(body))
    } else {
        format!("{prefix}{body}")
    }
}

/// 将 Minecraft `§`/`&` 颜色与格式码转换为 ANSI SGR（规则与
/// `qexed_line_editor::color::minecraft_to_ansi` 一致；此处避免给日志门面新增依赖）。
/// 非格式码（如 `§z`、`& `、尾随单独 `§`/`&`）保持原样。
fn minecraft_to_ansi(text: &str) -> String {
    const COLORS: [&str; 16] = [
        "30", "34", "32", "36", "31", "35", "33", "37", // 0-7
        "90", "94", "92", "96", "91", "95", "93", "97", // 8-f
    ];
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if (ch == '§' || ch == '&')
            && let Some(code) = chars.peek().map(|next| next.to_ascii_lowercase())
            && let Some(sgr) = match code {
                '0'..='9' => Some(COLORS[usize::from(code as u8 - b'0')]),
                'a'..='f' => Some(COLORS[10 + usize::from(code as u8 - b'a')]),
                'k' => Some("8"),
                'l' => Some("1"),
                'm' => Some("9"),
                'n' => Some("4"),
                'o' => Some("3"),
                'r' => Some("0"),
                _ => None,
            }
        {
            chars.next();
            out.push_str("\x1b[");
            out.push_str(sgr);
            out.push('m');
        } else {
            out.push(ch);
        }
    }
    out
}

/// 交互 TUI 专用无前缀原始字节输出门面：原样写入 stdout，不附加日志前缀与换行。
///
/// 仅供 `qexed_server` 交互控制台的 `TermWriter` 发送 ANSI 原位重绘字节流；
/// 普通运行日志仍走 `log::*`（见 [`init`]）。命名刻意避开 `stdout_*` / `stderr_*`，
/// 满足 `qexed_server` 运行时依赖闭包的直写标准流禁令（本 crate 为日志门面，
/// `.github/workflows/no-println.yml` 的运行时闭包扫描显式跳过 `qexed_log`）。
pub fn interactive_terminal_write(bytes: &[u8]) -> io::Result<()> {
    write_interactive_bytes(&mut io::stdout().lock(), bytes)
}

/// 字节透传实现（供单测用内存汇验证编码与顺序，不写真实标准流）。
fn write_interactive_bytes(out: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    out.write_all(bytes)?;
    out.flush()
}

/// CLI 结构化数据输出：向 stdout 追加一行，不添加日志前缀。
pub fn stdout_line(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

/// CLI 结构化数据输出：向 stdout 原样写入（用于不换行的提示/用法文本）。
pub fn stdout_write(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(text.as_bytes());
    let _ = out.flush();
}

/// CLI 诊断输出：向 stderr 追加一行（替代 `eprintln!`，保持错误信息机器可读）。
pub fn stderr_line(line: &str) {
    let mut err = std::io::stderr().lock();
    let _ = writeln!(err, "{line}");
    let _ = err.flush();
}

/// CLI 诊断输出：向 stderr 原样写入（替代 `eprint!`）。
pub fn stderr_write(text: &str) {
    let mut err = std::io::stderr().lock();
    let _ = err.write_all(text.as_bytes());
    let _ = err.flush();
}

fn format_level(level: &tklog::LEVEL) -> colored::ColoredString {
    match level {
        tklog::LEVEL::Trace => colored::Colorize::magenta("TRACE"),
        tklog::LEVEL::Debug => colored::Colorize::blue("DEBUG"),
        tklog::LEVEL::Info => colored::Colorize::green("INFO"),
        tklog::LEVEL::Warn => colored::Colorize::yellow("WARN"),
        tklog::LEVEL::Error => colored::Colorize::bright_red("ERROR"),
        tklog::LEVEL::Fatal => colored::Colorize::on_bright_red("FATAL"),
        tklog::LEVEL::Off => colored::Colorize::magenta("Off"),
    }
}

fn format_level_space(level: &tklog::LEVEL) -> &'static str {
    match level {
        tklog::LEVEL::Info | tklog::LEVEL::Warn => " ",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interactive_terminal_bytes_pass_through_unmodified() {
        let mut sink = Vec::new();
        let frames: &[&[u8]] = &[
            b"\r\x1b[2K> h",
            b"\r\x1b[2K> help ",
            b"\r\nadventure  creative\r\n",
            b"\r\x1b[2K> ",
        ];
        for frame in frames {
            write_interactive_bytes(&mut sink, frame).unwrap();
        }
        assert_eq!(
            String::from_utf8(sink).unwrap(),
            "\r\x1b[2K> h\r\x1b[2K> help \r\nadventure  creative\r\n\r\x1b[2K> "
        );
        // 空字节写入安全且无副作用。
        let mut empty = Vec::new();
        write_interactive_bytes(&mut empty, b"").unwrap();
        assert!(empty.is_empty());
    }

    #[test]
    fn log_level_and_mode_map_to_tklog() {
        assert_eq!(config::loglevel::LogLevel::default().as_tklog(), tklog::LEVEL::Info);
        assert_eq!(config::loglevel::LogLevel::Trace.as_tklog(), tklog::LEVEL::Trace);
        assert_eq!(config::loglevel::LogLevel::Off.as_tklog(), tklog::LEVEL::Off);
        assert!(matches!(
            config::mode::MODE::default().as_tklog(),
            tklog::MODE::DAY
        ));
        assert!(matches!(
            config::mode::MODE::HOUR.as_tklog(),
            tklog::MODE::HOUR
        ));
        assert!(matches!(
            config::mode::MODE::MONTH.as_tklog(),
            tklog::MODE::MONTH
        ));
    }

    #[test]
    fn config_schema_has_six_fields() {
        let parsed: qexed_doc::serde_json::Value =
            qexed_doc::serde_json::from_str(&LogConfig::schema_json()).unwrap();
        assert_eq!(parsed["fields"].as_array().unwrap().len(), 6);
    }

    #[test]
    fn console_log_line_converts_minecraft_codes_and_resets_color() {
        let line = format_console_log_line("[INFO] ", "§a成功 &c失败§r §z尾", true);
        assert_eq!(
            line,
            "[INFO] \x1b[92m成功 \x1b[91m失败\x1b[0m §z尾\x1b[0m"
        );
        assert!(line.ends_with("\x1b[0m"), "每条日志结尾必须复位颜色");

        // 彩色关闭时保持纯文本，不输出任何 ANSI 序列。
        let plain = format_console_log_line("[INFO] ", "§a成功 &c失败§r", false);
        assert_eq!(plain, "[INFO] §a成功 &c失败§r");
        assert!(!plain.contains('\x1b'));
    }

    #[test]
    fn minecraft_to_ansi_supports_16_colors_formats_and_preserves_non_codes() {
        assert_eq!(minecraft_to_ansi("§0§8§9§a§f§r"), "\x1b[30m\x1b[90m\x1b[94m\x1b[92m\x1b[97m\x1b[0m");
        assert_eq!(minecraft_to_ansi("&L&N&O&K&M&R"), "\x1b[1m\x1b[4m\x1b[3m\x1b[8m\x1b[9m\x1b[0m");
        assert_eq!(minecraft_to_ansi("§z & hello§"), "§z & hello§");
    }

    #[test]
    fn ansi_color_enabled_respects_no_color_and_non_tty() {
        set_ansi_color_enabled(false);
        assert!(!ansi_color_enabled());
        // 测试进程 stdout 通常为捕获管道；即便显式开启，也不得污染非 TTY 日志。
        if !io::stdout().is_terminal() {
            set_ansi_color_enabled(true);
            assert!(!ansi_color_enabled());
        }
    }
}
