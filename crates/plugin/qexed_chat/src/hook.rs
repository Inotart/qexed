//! `qexed.chat` 默认兜底 chat hook 与速率限制器。
//!
//! 默认配置下执行当前服务端聊天语义：trim、≤256 字符、
//! `PACKET_SYSTEM_CHAT` 广播 `<name> text`、签名策略 `AllowUnsigned`；
//! 不替换核心的 `ExternalEvent::Chat` 派发（无自定义格式时 hook 返回
//! `ChatOutcome::SignDecision`，由核心 `handle_chat_for` 继续外部事件与默认广播）。

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

use qexed_kernel::ServiceRegistry;
use qexed_language::LanguageService;
use qexed_play_world::chat::{
    ChatContext, ChatHook, ChatOutcome, SignPolicy, DEFAULT_CHAT_FORMAT, DEFAULT_MAX_CHAT_LENGTH,
};
use qexed_play_world::PlayWorld;
use uuid::Uuid;

use crate::config::{ChatConfig, RATE_WINDOW};

/// 共享配置句柄（核心 `PluginConfigRead` 事件热更新）。
pub type SharedChatConfig = Arc<RwLock<ChatConfig>>;
/// 共享速率限制器句柄。
pub type SharedChatRateLimiter = Arc<Mutex<ChatRateLimiter>>;

/// 替换模板中的 `%{name}` 占位符（对齐 `qexed_language` 的插值口径）。
fn interpolate(template: &str, vars: &[(&str, &str)]) -> String {
    let mut out = template.to_string();
    for (key, value) in vars {
        out = out.replace(&format!("%{{{key}}}"), value);
    }
    out
}

/// 可选语言服务句柄：持有内核服务注册表，兼容 `qexed.language` 晚于本插件启用。
///
/// 服务缺失或 key 未命中时保持原版拒绝/静默丢弃行为，保证无语言插件时聊天广播零回归。
#[derive(Clone)]
pub struct ChatLanguage {
    services: ServiceRegistry,
}

impl ChatLanguage {
    /// 由插件服务注册表构造。
    #[must_use]
    pub fn new(services: ServiceRegistry) -> Self {
        Self { services }
    }

    /// 查询当前已注册的 `dyn LanguageService`（可选）。
    #[must_use]
    pub fn service(&self) -> Option<Arc<dyn LanguageService>> {
        self.services.get::<dyn LanguageService>()
    }

    /// 按客户端身份查翻译；未命中或未知 key 返回 `None`。
    #[must_use]
    pub fn lookup_for_client(&self, key: &str, client: &str) -> Option<String> {
        let text = self.service()?.t_for_client(key, client);
        (text != key).then_some(text)
    }

    /// 按客户端身份查翻译，未知 key 或缺失服务时回退 `fallback`。
    #[must_use]
    pub fn t_for_client(&self, key: &str, client: &str, fallback: &str) -> String {
        self.lookup_for_client(key, client)
            .unwrap_or_else(|| fallback.to_string())
    }

    /// 按客户端语言读取 `chat.format` 模板（默认 `<{name}> {message}`）。
    #[must_use]
    pub fn format_for_client(&self, client: &str) -> Option<String> {
        self.lookup_for_client("chat.format", client)
    }
}

/// 拒绝路径：有语言服务时向发信人返回本地化提示帧，否则保持原版静默丢弃。
fn reject_outcome(
    language: Option<&ChatLanguage>,
    client: &str,
    key: &str,
    vars: &[(&str, &str)],
) -> ChatOutcome {
    let Some(lang) = language else {
        return ChatOutcome::Handled;
    };
    match lang.lookup_for_client(key, client) {
        Some(template) => {
            let text = interpolate(&template, vars);
            ChatOutcome::ReplyFrames(PlayWorld::send_system_chat(&text))
        }
        // 无语言服务或未知 key：保持原版静默丢弃，零回归。
        None => ChatOutcome::Handled,
    }
}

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
    default_chat_hook_with_language(config, limiter, None)
}

/// 构造带可选多语言服务的默认/兜底 chat hook。
///
/// - 默认模板 `<{name}> {message}` 保持不变；`chat.format` 可由语言表覆盖，
///   配置中的显式 `format` 始终优先；
/// - 拒绝（空消息、超长、限速、`Reject` 签名策略）在有 `LanguageService` 时
///   向发信人返回按客户端语言渲染的提示帧，无服务时保持原版静默丢弃。
#[must_use]
pub fn default_chat_hook_with_language(
    config: SharedChatConfig,
    limiter: SharedChatRateLimiter,
    language: Option<ChatLanguage>,
) -> ChatHook {
    Arc::new(move |ctx: &ChatContext<'_>| {
        let cfg = config.read().unwrap_or_else(|err| err.into_inner()).clone();
        let client = ctx.uuid.to_string();
        let text = ctx.message.trim();
        let max = cfg.max_length.min(DEFAULT_MAX_CHAT_LENGTH);
        if text.is_empty() {
            return reject_outcome(
                language.as_ref(),
                &client,
                "chat.rejected.empty",
                &[],
            );
        }
        if text.chars().count() > max {
            let limit = max.to_string();
            return reject_outcome(
                language.as_ref(),
                &client,
                "chat.rejected.too_long",
                &[("limit", &limit)],
            );
        }
        let allowed = limiter
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .allow(*ctx.uuid, cfg.rate_limit_per_10s);
        if !allowed {
            let limit = cfg.rate_limit_per_10s.to_string();
            let window = "10";
            return reject_outcome(
                language.as_ref(),
                &client,
                "chat.rejected.rate_limited",
                &[("limit", &limit), ("window", window)],
            );
        }
        if cfg.sign_policy == SignPolicy::Reject {
            return match language.as_ref().and_then(|lang| lang.lookup_for_client("chat.rejected.signature", &client)) {
                Some(notice) => ChatOutcome::ReplyFrames(PlayWorld::send_system_chat(&notice)),
                None => ChatOutcome::SignDecision(SignPolicy::Reject),
            };
        }
        if cfg.format != DEFAULT_CHAT_FORMAT {
            let line = cfg.render(ctx.name, text);
            return ChatOutcome::ReplyFrames(
                ctx.world.broadcast_system_chat(Some(ctx.uuid), &line),
            );
        }
        if let Some(template) = language.as_ref().and_then(|lang| lang.format_for_client(&client))
            && template != DEFAULT_CHAT_FORMAT
        {
            let line = template
                .replace("{name}", ctx.name)
                .replace("{message}", text);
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
