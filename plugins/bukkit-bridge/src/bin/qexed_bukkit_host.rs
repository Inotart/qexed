//! 手工驱动 JVM 子进程桥的最小命令行 harness（调试/验收用）。
//!
//! 用法示例：
//! ```text
//! qexed_bukkit_host --classes build/classes --plugins ../../qexed-bukkit-bridge-tests/plugins \
//!   --cmd describe
//! qexed_bukkit_host --classes build/classes --plugins ../../qexed-bukkit-bridge-tests/plugins \
//!   --cmd dispatch --payload '{"events":[{"PlayerJoin":{...}}]}'
//! ```
//! 日志统一输出到 stderr（不使用 println!/print!/eprintln!）。

use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use qexed_bukkit_host::bridge::{ActionBatch, EventBatch};
use qexed_bukkit_host::process::{DEFAULT_TIMEOUT_MS, ENV_JAVA, JvmBridgeConfig, JvmBridgeProcess};
use qexed_bukkit_host::DEFAULT_MAIN_CLASS;

struct StderrLogger;

impl log::Log for StderrLogger {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool { true }

    fn log(&self, record: &log::Record<'_>) {
        let mut stderr = std::io::stderr().lock();
        let _ = writeln!(stderr, "[{}] {}", record.level(), record.args());
    }

    fn flush(&self) {
        let _ = std::io::stderr().flush();
    }
}

static LOGGER: StderrLogger = StderrLogger;

fn stderr_line(message: &str) {
    let mut stderr = std::io::stderr().lock();
    let _ = writeln!(stderr, "{message}");
}

fn main() {
    let _ = log::set_logger(&LOGGER).map(|()| log::set_max_level(log::LevelFilter::Info));
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut classes = PathBuf::from("build/classes");
    let mut plugins = PathBuf::from("plugins");
    let mut main_class = DEFAULT_MAIN_CLASS.to_string();
    let mut cmd = "ping".to_string();
    let mut payload = String::new();
    let mut timeout_ms = DEFAULT_TIMEOUT_MS;
    let mut java = std::env::var(ENV_JAVA).ok().filter(|v| !v.trim().is_empty());

    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--classes" => {
                index += 1;
                classes = PathBuf::from(args.get(index).unwrap_or(&"build/classes".to_string()));
            }
            "--plugins" => {
                index += 1;
                plugins = PathBuf::from(args.get(index).unwrap_or(&"plugins".to_string()));
            }
            "--main-class" => {
                index += 1;
                main_class = args.get(index).cloned().unwrap_or_else(|| DEFAULT_MAIN_CLASS.to_string());
            }
            "--java" => {
                index += 1;
                java = args.get(index).cloned();
            }
            "--timeout-ms" => {
                index += 1;
                timeout_ms = args.get(index).and_then(|value| value.parse().ok()).unwrap_or(DEFAULT_TIMEOUT_MS);
            }
            "--cmd" => {
                index += 1;
                cmd = args.get(index).cloned().unwrap_or_else(|| "ping".to_string());
            }
            "--payload" => {
                index += 1;
                payload = args.get(index).cloned().unwrap_or_default();
            }
            "--help" => {
                stderr_line("usage: qexed_bukkit_host [--java JAVA] [--classes DIR] [--plugins DIR] \
                             [--main-class CLASS] [--timeout-ms MS] [--cmd ping|describe|call|notify|dispatch|shutdown] \
                             [--payload TEXT]");
                return;
            }
            other => {
                stderr_line(&format!("unknown argument: {other}"));
                return;
            }
        }
        index += 1;
    }

    let mut config = JvmBridgeConfig::from_env(vec![classes], main_class);
    config.plugins_dir = plugins;
    if let Some(java) = java.filter(|value| !value.is_empty()) {
        config.java = PathBuf::from(java);
    }
    let bridge = JvmBridgeProcess::new(config).with_timeout(Duration::from_millis(timeout_ms));
    let result = match cmd.as_str() {
        "ping" => bridge.ping().map(|()| "pong".to_string()),
        "describe" => bridge.describe().map(|methods| methods.join(", ")),
        "call" => {
            let mut parts = payload.splitn(2, char::is_whitespace);
            let method = parts.next().unwrap_or("plugins");
            let body = parts.next().unwrap_or("{}").as_bytes();
            bridge.call(method, body).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        }
        "notify" => {
            let mut parts = payload.splitn(2, char::is_whitespace);
            let event = parts.next().unwrap_or("tick");
            let body = parts.next().unwrap_or("{}").as_bytes();
            bridge.notify(event, body).map(|()| "ok".to_string())
        }
        "dispatch" => match EventBatch::from_json(payload.as_bytes()) {
            Ok(batch) => bridge.dispatch(&batch).map(|actions: ActionBatch| {
                String::from_utf8_lossy(&actions.to_json()).into_owned()
            }),
            Err(err) => Err(err),
        },
        "shutdown" => {
            bridge.shutdown();
            Ok("shutdown".to_string())
        }
        other => Err(format!("unknown command: {other}")),
    };
    match result {
        Ok(output) => stderr_line(&output),
        Err(err) => {
            stderr_line(&format!("ERROR: {err}"));
            std::process::exit(1);
        }
    }
}
