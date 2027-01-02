//! `qexed.chat` 默认兜底 chat hook 与速率限制器。
//!
//! 默认配置下执行当前服务端聊天语义：trim、≤256 字符、
//! `PACKET_SYSTEM_CHAT` 广播 `<name> text`、签名策略 `AllowUnsigned`；
//! 不替换核心的 `ExternalEvent::Chat` 派发（无自定义格式时 hook 返回
//! `ChatOutcome::SignDecision`，由核心 `handle_chat_for` 继续外部事件与默认广播）。

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

use qexed_play_world::chat::{
    ChatContext, ChatHook, ChatOutcome, SignPolicy, DEFAULT_CHAT_FORMAT, DEFAULT_MAX_CHAT_LENGTH,
};
use uuid::Uuid;

use crate::config::{ChatConfig, RATE_WINDOW};

/// 共享配置句柄（核心 `PluginConfigRead` 事件热更新）。
pub type SharedChatConfig = Arc<RwLock<ChatConfig>>;
/// 共享速率限制器句柄。
pub type SharedChatRateLimiter = Arc<Mutex<ChatRateLimiter>>;

/// 每 10 秒滑动窗口的每玩家消息限速；`limit == 0` 表示不限速。
#[derive(Debug, Default)]
pub struct ChatRateLimiter {
    windows: HashMap<Uuid, VecDeque<Instant>>,
}

impl ChatRateLimiter {
    #[must_use]
    pub fn allow(&mut self, uuid: Uuid, limit: usize) -> bool {
        self.allow_at(uuid, limit, Instant::now())
    }

    /// 以显式时刻判定滑动窗口，便于确定性测试。
    #[must_use]
    pub fn allow_at(&mut self, uuid: Uuid, limit: usize, now: Instant) -> bool {
        if limit == 0 {
            return true;
        }
        let entry = self.windows.entry(uuid).or_default();
        while entry
            .front()
            .is_some_and(|t| now.duration_since(*t) >= RATE_WINDOW)
        {
            entry.pop_front();
        }
        if entry.len() >= limit {
            return false;
        }
        entry.push_back(now);
        if self.windows.len() > 64 {
            self.windows.retain(|_, queue| !queue.is_empty());
        }
        true
    }

    pub fn clear(&mut self) {
        self.windows.clear();
    }
}

/// 构造 `qexed.chat` 的默认/兜底 chat hook。
///
/// - 配置热更新通过 [`SharedChatConfig`] 生效，无需重注册 hook；
/// - 拒绝（超长、空消息、限速、`Reject` 签名策略）返回 `Handled`，不派发外部事件也不广播；
/// - 自定义格式模板通过 [`ChatOutcome::ReplyFrames`] 广播渲染后的系统聊天行；
/// - 默认模板返回 [`ChatOutcome::SignDecision`]，把最终策略交给核心链门禁与外部事件路径。
#[must_use]
pub fn default_chat_hook(config: SharedChatConfig, limiter: SharedChatRateLimiter) -> ChatHook {
    Arc::new(move |ctx: &ChatContext<'_>| {
        let cfg = config.read().unwrap_or_else(|err| err.into_inner()).clone();
        let text = ctx.message.trim();
        if text.is_empty() || text.chars().count() > cfg.max_length.min(DEFAULT_MAX_CHAT_LENGTH) {
            return ChatOutcome::Handled;
        }
        let allowed = limiter
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .allow(*ctx.uuid, cfg.rate_limit_per_10s);
        if !allowed {
            return ChatOutcome::Handled;
        }
        if cfg.sign_policy == SignPolicy::Reject {
            return ChatOutcome::SignDecision(SignPolicy::Reject);
        }
        if cfg.format != DEFAULT_CHAT_FORMAT {
            let line = cfg.render(ctx.name, text);
            return ChatOutcome::ReplyFrames(
                ctx.world.broadcast_system_chat(Some(ctx.uuid), &line),
            );
        }
        ChatOutcome::SignDecision(cfg.sign_policy)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_limiter_uses_sliding_10s_window() {
        let mut limiter = ChatRateLimiter::default();
        let id = Uuid::from_u128(0x2001);
        let base = Instant::now();
        assert!(limiter.allow_at(id, 2, base));
        assert!(limiter.allow_at(id, 2, base));
        assert!(!limiter.allow_at(id, 2, base));
        assert!(limiter.allow_at(id, 2, base + RATE_WINDOW));
        assert!(limiter.allow_at(Uuid::from_u128(0x2002), 2, base));
        assert!(limiter.allow_at(id, 0, base));
        limiter.clear();
        assert!(limiter.allow_at(id, 2, base));
    }
}
