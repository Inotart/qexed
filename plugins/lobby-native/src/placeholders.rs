//! 插件自输出文本的占位符渲染（宿主统一占位符渲染需 E7）。
//!
//! 对齐 `qexed_plugin_api::NATIVE_PLACEHOLDER_DOCS` 的 9 个 token 与别名，
//! 但不渲染宿主静态菜单/侧栏文本（超出当前 ABI 边界）。

use qexed_plugin_api::ExternalPlayer;

/// 渲染上下文。
#[derive(Debug, Clone, Copy, Default)]
pub struct PlaceholderContext<'a> {
    pub player: Option<&'a ExternalPlayer>,
    pub server: Option<&'a str>,
    pub status: Option<&'a str>,
    pub online_players: usize,
    pub max_players: usize,
    pub online_servers: usize,
    pub total_servers: usize,
    pub summary: &'a str,
}

impl<'a> PlaceholderContext<'a> {
    /// 从玩家快照构造上下文（无在线总数查询 ABI，计数默认 0）。
    #[must_use]
    pub fn from_player(player: Option<&'a ExternalPlayer>) -> Self {
        Self {
            player,
            ..Self::default()
        }
    }

    /// 替换插件输出中的所有已知 token（未知 token 原样保留）。
    #[must_use]
    pub fn render(self, text: &str) -> String {
        let mut out = text.to_string();
        let replacements = [
            ("%online_players%", self.online_players.to_string()),
            ("%max_players%", self.max_players.to_string()),
            ("%lobby_online_servers%", self.online_servers.to_string()),
            ("{online_servers}", self.online_servers.to_string()),
            ("%lobby_total_servers%", self.total_servers.to_string()),
            ("{total_servers}", self.total_servers.to_string()),
            ("%lobby_servers%", self.summary.to_string()),
            ("{servers}", self.summary.to_string()),
            (
                "%player_name%",
                self.player.map_or_else(String::new, |p| p.username.clone()),
            ),
            (
                "{player}",
                self.player.map_or_else(String::new, |p| p.username.clone()),
            ),
            (
                "%player_uuid%",
                self.player.map_or_else(String::new, |p| p.uuid.clone()),
            ),
            (
                "%player_language%",
                self.player.map_or_else(String::new, |p| p.language.clone()),
            ),
            (
                "%player_dimension%",
                self.player.map_or_else(String::new, |p| p.dimension.clone()),
            ),
            ("{server}", self.server.unwrap_or_default().to_string()),
            ("{status}", self.status.unwrap_or_default().to_string()),
        ];
        for (token, value) in replacements {
            if out.contains(token) {
                out = out.replace(token, &value);
            }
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
    fn renders_native_tokens_and_aliases() {
        let p = player();
        let ctx = PlaceholderContext {
            player: Some(&p),
            server: Some("survival"),
            status: Some("在线"),
            online_servers: 2,
            total_servers: 4,
            summary: "survival, creative",
            ..PlaceholderContext::default()
        };
        assert_eq!(
            ctx.render("%lobby_online_servers%/{total_servers} %lobby_servers% {player} {server} {status} %unknown%"),
            "2/4 survival, creative Alice survival 在线 %unknown%"
        );
    }

    #[test]
    fn missing_player_context_renders_empty() {
        let ctx = PlaceholderContext::default();
        assert_eq!(ctx.render("hi {player} %player_dimension%"), "hi  ");
    }
}
