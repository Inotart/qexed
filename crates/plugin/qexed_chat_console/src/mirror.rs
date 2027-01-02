//! 控制台镜像核心：配置热更新、原版 `System chat: ...` 输出与短窗去重。

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

use crate::config::{ChatConsoleConfig, DEDUP_WINDOW};

/// 日志输出通道；默认为 `log::info!`，测试可注入内存收集器。
pub type LogSink = Arc<dyn Fn(&str) + Send + Sync>;

/// 默认输出通道：逐行经 `log::info!` 走 `qexed_log` 门面，不直写 stdout/stderr。
#[must_use]
pub fn default_log_sink() -> LogSink {
    Arc::new(|line| log::info!("{line}"))
}

/// 共享的控制台聊天镜像状态。
pub struct ConsoleMirror {
    config: Arc<RwLock<ChatConsoleConfig>>,
    sink: LogSink,
    recent: Mutex<VecDeque<(String, Instant)>>,
}

impl ConsoleMirror {
    /// 使用指定配置与输出通道构造镜像。
    #[must_use]
    pub fn new(config: Arc<RwLock<ChatConsoleConfig>>, sink: LogSink) -> Self {
        Self { config, sink, recent: Mutex::new(VecDeque::new()) }
    }

    /// 以初始配置与输出通道构造镜像。
    #[must_use]
    pub fn with_config(config: ChatConsoleConfig, sink: LogSink) -> Self {
        Self::new(Arc::new(RwLock::new(config.normalized())), sink)
    }

    /// 当前配置快照。
    #[must_use]
    pub fn config(&self) -> ChatConsoleConfig {
        self.config
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .clone()
    }

    /// 核心配置事件热更新。
    pub fn set_config(&self, config: ChatConsoleConfig) {
        *self.config.write().unwrap_or_else(|err| err.into_inner()) = config.normalized();
    }

    /// 输出一行系统消息正文（不含前缀）；返回是否实际输出。
    ///
    /// - `enabled = false` 时直接静默；
    /// - 同一行在 [`DEDUP_WINDOW`] 内只输出一次，消除多连接与多观测点重复。
    pub fn emit(&self, body: &str) -> bool {
        let cfg = self.config();
        if !cfg.enabled {
            return false;
        }
        let body = body.trim_end_matches(['\r', '\n']);
        if body.is_empty() {
            return false;
        }
        let line = format!("{}{body}", cfg.prefix);
        let now = Instant::now();
        {
            let mut recent = self.recent.lock().unwrap_or_else(|err| err.into_inner());
            while recent
                .front()
                .is_some_and(|(_, seen)| now.duration_since(*seen) >= DEDUP_WINDOW)
            {
                recent.pop_front();
            }
            if recent.iter().any(|(existing, _)| existing == &line) {
                return false;
            }
            recent.push_back((line.clone(), now));
            if recent.len() > 128 {
                recent.pop_front();
            }
        }
        (self.sink)(&line);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emit_dedups_within_window_and_allows_distinct_lines() {
        let lines = Arc::new(Mutex::new(Vec::<String>::new()));
        let sink = Arc::new({
            let lines = lines.clone();
            move |line: &str| lines.lock().unwrap().push(line.to_string())
        });
        let mirror = ConsoleMirror::with_config(ChatConsoleConfig::default(), sink);
        assert!(mirror.emit("<Alice> hello"));
        assert!(!mirror.emit("<Alice> hello"));
        assert!(mirror.emit("<Bob> world"));
        assert_eq!(
            *lines.lock().unwrap(),
            vec!["System chat: <Alice> hello", "System chat: <Bob> world"]
        );
    }
}
