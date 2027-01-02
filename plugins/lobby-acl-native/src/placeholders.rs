//! 单次扫描占位符渲染器（宿主统一占位符渲染需 E7）。
//!
//! 覆盖 `qexed_plugin_api::NATIVE_PLACEHOLDER_DOCS` 的 9 个原生 token 与别名，
//! 以及两份配置中的 `extra_tokens` 与动态上下文（玩家权限组、命令、聊天正文）。
//! 单遍扫描不递归展开替换值，避免聊天正文中的 `%...%` 触发二次占位符注入。

use std::collections::BTreeMap;

use qexed_plugin_api::ExternalPlayer;

/// 空静态 token 表，供无上下文渲染使用（单元测试）。
#[cfg(test)]
static EMPTY_TOKENS: BTreeMap<String, String> = BTreeMap::new();

/// 渲染上下文。
#[derive(Debug, Clone, Copy)]
pub struct PlaceholderContext<'a> {
    pub player: Option<&'a ExternalPlayer>,
    pub player_group: &'a str,
    pub command: Option<&'a str>,
    pub message: Option<&'a str>,
    pub online_players: usize,
    pub max_players: usize,
    pub online_servers: usize,
    pub total_servers: usize,
    pub servers_summary: &'a str,
    pub extra_tokens: &'a BTreeMap<String, String>,
}

impl<'a> PlaceholderContext<'a> {
    /// 构造无玩家、无自定义 token 的空上下文（用于单元测试）。
    #[cfg(test)]
    #[must_use]
    pub fn empty() -> Self {
        Self {
            player: None,
            player_group: "",
            command: None,
            message: None,
            online_players: 0,
            max_players: 100,
            online_servers: 0,
            total_servers: 0,
            servers_summary: "",
            extra_tokens: &EMPTY_TOKENS,
        }
    }

    /// 解析单个 token 名（不含 `%` / `{}` 分隔符）；未知 token 返回 `None`。
    #[must_use]
    pub fn resolve(&self, key: &str) -> Option<String> {
        let key = key.to_ascii_lowercase();
        let player_value = |get: fn(&ExternalPlayer) -> &str| {
            self.player.map_or_else(String::new, |p| get(p).to_string())
        };
        match key.as_str() {
            "online_players" => Some(self.online_players.to_string()),
            "max_players" => Some(self.max_players.to_string()),
            "lobby_online_servers" | "online_servers" => Some(self.online_servers.to_string()),
            "lobby_total_servers" | "total_servers" => Some(self.total_servers.to_string()),
            "lobby_servers" | "servers" => Some(self.servers_summary.to_string()),
            "player_name" | "player" => Some(player_value(|p| &p.username)),
            "player_uuid" => Some(player_value(|p| &p.uuid)),
            "player_language" => Some(player_value(|p| &p.language)),
            "player_dimension" => Some(player_value(|p| &p.dimension)),
            "player_group" => Some(self.player_group.to_string()),
            "command" => Some(self.command.unwrap_or_default().to_string()),
            "message" => Some(self.message.unwrap_or_default().to_string()),
            _ => self.extra_tokens.get(&key).cloned(),
        }
    }

    /// 单遍替换 `%token%` 与 `{token}`；未知 token 原样保留，替换值不参与二次解析。
    #[must_use]
    pub fn render(&self, template: &str) -> String {
        let mut out = String::with_capacity(template.len());
        let bytes = template.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes[i] == b'%' || bytes[i] == b'{' {
                let close = if bytes[i] == b'%' { b'%' } else { b'}' };
                let tail = &template[i + 1..];
                if let Some(end) = tail.find(char::from(close)) {
                    let span_end = i + 1 + end + 1;
                    let key = &template[i + 1..i + 1 + end];
                    if let Some(value) = self.resolve(key) {
                        out.push_str(&value);
                    } else {
                        out.push_str(&template[i..span_end]);
                    }
                    i = span_end;
                    continue;
                }
            }
            let Some(ch) = template[i..].chars().next() else {
                break;
            };
            out.push(ch);
            i += ch.len_utf8();
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn renders_native_tokens_aliases_and_extra_tokens_in_one_pass() {
        let mut extra = BTreeMap::new();
        extra.insert("tag".into(), "VIP".into());
        let p = player();
        let ctx = PlaceholderContext {
            player: Some(&p),
            player_group: "vip",
            command: Some("/gamemode creative"),
            online_players: 7,
            max_players: 100,
            online_servers: 2,
            total_servers: 4,
            servers_summary: "lobby, survival",
            extra_tokens: &extra,
            ..PlaceholderContext::empty()
        };
        assert_eq!(
            ctx.render(
                "%online_players%/%max_players% {online_servers}/{total_servers} {servers} \
                 %player_name% {player} %player_uuid% %player_language% %player_dimension% \
                 %player_group% %command% [%tag%] {TAG} %unknown%"
            ),
            "7/100 2/4 lobby, survival Alice Alice u-1 zh-CN minecraft:overworld \
             vip /gamemode creative [VIP] VIP %unknown%"
        );
    }

    #[test]
    fn message_content_is_not_re_expanded() {
        let mut extra = BTreeMap::new();
        extra.insert("tag".into(), "STAFF".into());
        let p = player();
        let ctx = PlaceholderContext {
            player: Some(&p),
            player_group: "admin",
            message: Some("hi %tag% {player}"),
            extra_tokens: &extra,
            ..PlaceholderContext::empty()
        };
        assert_eq!(
            ctx.render("[%tag%] <%player_name%> %message%"),
            "[STAFF] <Alice> hi %tag% {player}"
        );
    }

    #[test]
    fn missing_context_and_unclosed_braces_are_safe() {
        let ctx = PlaceholderContext::empty();
        assert_eq!(ctx.render("hi {player} %player_dimension% %unclosed"), "hi   %unclosed");
        assert_eq!(ctx.render("中文 %player_group%"), "中文 ");
    }
}
