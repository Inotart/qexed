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

use std::io::Write;

use config::LogConfig;
use qexed_config::Config;
use tklog::ASYNC_LOG;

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
    let mut stdout = std::io::stdout().lock();

    if body.is_empty() {
        let _ = writeln!(stdout, "{}", prefix.trim_end());
        let _ = stdout.flush();
        return;
    }

    for line in body.lines() {
        let _ = writeln!(stdout, "{prefix}{line}");
    }

    let _ = stdout.flush();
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
}
