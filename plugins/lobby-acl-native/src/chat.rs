//! 聊天格式化、join/leave 模板与令牌桶式滑动窗口限流。
//!
//! ABI 边界（审计 E11）：`ExternalEvent::Chat` 返回非空动作即短路宿主默认
//! `<name> text` 全服广播；`ExternalAction::SystemMessage` 只写事件玩家 out，
//! 故格式化聊天与进出消息目前仅事件玩家可见，全服广播需 E11。
//! 超限/超长采用空文本 `SystemMessage` 作为短路哨兵（静默拒绝，不给其他玩家广播）。

use std::collections::VecDeque;

use qexed_plugin_api::ExternalAction;

use crate::config::{ChatConfig, RateLimitConfig};
use crate::placeholders::PlaceholderContext;

/// 静默拒绝哨兵：非空 `ActionBatch` 短路默认广播，空文本不给事件玩家可见提示。
#[must_use]
pub fn silent_reject() -> Vec<ExternalAction> {
    vec![ExternalAction::SystemMessage(String::new())]
}

/// 单玩家滑动窗口时间戳。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RateWindow {
    stamps: VecDeque<u64>,
}

impl RateWindow {
    /// 以 `now_ms`（由 `qexed_native_tick` 的 `delta_ms` 累加）检查并登记一条消息。
    #[must_use]
    pub fn allow(&mut self, now_ms: u64, limit: &RateLimitConfig) -> bool {
        if !limit.enable {
            return true;
        }
        while self
            .stamps
            .front()
            .is_some_and(|&stamp| now_ms.saturating_sub(stamp) >= limit.window_ms)
        {
            self.stamps.pop_front();
        }
        if self.stamps.len() >= limit.max_messages {
            return false;
        }
        self.stamps.push_back(now_ms);
        true
    }

    /// 清理过期窗口条目，避免长时间在线玩家累积时间戳。
    pub fn prune(&mut self, now_ms: u64, limit: &RateLimitConfig) {
        if !limit.enable {
            self.stamps.clear();
            return;
        }
        while self
            .stamps
            .front()
            .is_some_and(|&stamp| now_ms.saturating_sub(stamp) >= limit.window_ms)
        {
            self.stamps.pop_front();
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.stamps.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.stamps.is_empty()
    }
}

/// 处理 `ExternalEvent::Chat`：格式化 + 占位符 + 限流 + 短路默认广播。
#[must_use]
pub fn handle_chat(
    config: &ChatConfig,
    ctx: &PlaceholderContext<'_>,
    window: &mut RateWindow,
    now_ms: u64,
    message: &str,
) -> Vec<ExternalAction> {
    if !config.enable {
        return Vec::new();
    }
    let text = message.trim();
    if text.is_empty() || text.chars().count() > config.max_message_length {
        return silent_reject();
    }
    if !window.allow(now_ms, &config.rate_limit) {
        return silent_reject();
    }
    let mut chat_ctx = *ctx;
    chat_ctx.message = Some(text);
    let rendered = chat_ctx.render(&config.format);
    if rendered.trim().is_empty() {
        return silent_reject();
    }
    vec![ExternalAction::SystemMessage(rendered)]
}

/// `PlayerJoin` 的入服模板（仅事件玩家可见，全服广播需 E11）。
#[must_use]
pub fn join_template(config: &ChatConfig, ctx: &PlaceholderContext<'_>) -> Option<ExternalAction> {
    if !config.enable || !config.join_enable || config.join.trim().is_empty() {
        return None;
    }
    let text = ctx.render(&config.join);
    (!text.trim().is_empty()).then_some(ExternalAction::SystemMessage(text))
}

/// `PlayerLeave` 的离服模板（宿主当前丢弃 `PlayerLeave` 动作，需 E11 消费）。
#[must_use]
pub fn leave_template(config: &ChatConfig, ctx: &PlaceholderContext<'_>) -> Option<ExternalAction> {
    if !config.enable || !config.leave_enable || config.leave.trim().is_empty() {
        return None;
    }
    let text = ctx.render(&config.leave);
    (!text.trim().is_empty()).then_some(ExternalAction::SystemMessage(text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use qexed_plugin_api::ExternalPlayer;

    fn make_ctx<'a>(p: &'a ExternalPlayer, extra: &'a BTreeMap<String, String>) -> PlaceholderContext<'a> {
        PlaceholderContext {
            player: Some(p),
            player_group: "vip",
            online_players: 3,
            extra_tokens: extra,
            ..PlaceholderContext::empty()
        }
    }

    fn player() -> ExternalPlayer {
        ExternalPlayer {
            uuid: "u-1".into(),
            username: "Alice".into(),
            entity_id: 1,
            dimension: "minecraft:overworld".into(),
            language: "zh-CN".into(),
            game_mode: 0,
            x: 0.0,
            y: 64.0,
            z: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            on_ground: true,
        }
    }

    #[test]
    fn formats_chat_and_rate_limits_with_sliding_window() {
        let mut extra = BTreeMap::new();
        extra.insert("tag".into(), "VIP".into());
        let p = player();
        let ctx = make_ctx(&p, &extra);
        let cfg = ChatConfig::from_core_json(
            r#"
            {
              "format": "[%tag%] <%player_name%|%player_group%> %message%",
              "max_message_length": 32,
              "rate_limit": { "enable": true, "max_messages": 2, "window_ms": 1000 }
            }
            "#,
        )
        .expect("valid config");
        let mut window = RateWindow::default();

        assert_eq!(
            handle_chat(&cfg, &ctx, &mut window, 100, "  hello  "),
            vec![ExternalAction::SystemMessage("[VIP] <Alice|vip> hello".into())]
        );
        assert_eq!(
            handle_chat(&cfg, &ctx, &mut window, 200, "hi %tag%"),
            vec![ExternalAction::SystemMessage("[VIP] <Alice|vip> hi %tag%".into())]
        );
        assert_eq!(handle_chat(&cfg, &ctx, &mut window, 300, "spam"), silent_reject());
        window.prune(1200, &cfg.rate_limit);
        assert_eq!(
            handle_chat(&cfg, &ctx, &mut window, 1200, "again"),
            vec![ExternalAction::SystemMessage("[VIP] <Alice|vip> again".into())]
        );
        assert_eq!(handle_chat(&cfg, &ctx, &mut window, 1300, "x".repeat(33).as_str()), silent_reject());
        assert_eq!(handle_chat(&cfg, &ctx, &mut window, 1400, "   "), silent_reject());
    }

    #[test]
    fn join_and_leave_templates_respect_switches() {
        let extra = BTreeMap::new();
        let p = player();
        let ctx = make_ctx(&p, &extra);
        let cfg = ChatConfig::from_core_json(
            r#"
            {
              "join": "欢迎 %player_name%（在线 %online_players%）",
              "leave": "%player_name% 离开",
              "join_enable": true,
              "leave_enable": true
            }
            "#,
        )
        .expect("valid config");
        assert_eq!(
            join_template(&cfg, &ctx),
            Some(ExternalAction::SystemMessage("欢迎 Alice（在线 3）".into()))
        );
        assert_eq!(
            leave_template(&cfg, &ctx),
            Some(ExternalAction::SystemMessage("Alice 离开".into()))
        );
        let cfg_default = ChatConfig::default();
        assert_eq!(join_template(&cfg_default, &ctx), None);
        assert_eq!(leave_template(&cfg_default, &ctx), None);
    }
}
