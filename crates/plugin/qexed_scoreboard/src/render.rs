//! 占位符渲染、富文本安全降级与侧栏行排序。
//!
//! 原生占位符名与 `qexed_plugin_api::NATIVE_PLACEHOLDER_DOCS` 完全一致（含 `{online_servers}` /
//! `{total_servers}` / `{servers}` 别名）；`extra_tokens` 仅作补充，不覆盖原生 token。
//! 本渲染器为纯函数：不依赖宿主 `ExternalEvent::Placeholders`（E7 尚未接入），
//! 宿主统一占位符管线落地后可由第三方 `ScoreboardHook` 替换。

use std::collections::BTreeMap;

use qexed_plugin_api::NATIVE_PLACEHOLDER_DOCS;

use crate::model::{MAX_LINE_LEN, MAX_SIDEBAR_LINES, ScoreEntry};

/// 稳定的侧栏分数持有者前缀（不以 `#` 开头，避免被 Vanilla 判定为不可见假玩家）。
pub const SIDEBAR_OWNER_PREFIX: &str = "qexed_lobby_line_";

/// 空 extra_tokens 静态表（便于构造默认上下文）。
pub static EMPTY_TOKENS: BTreeMap<String, String> = BTreeMap::new();

/// 渲染上下文（每玩家一次刷新）。
#[derive(Debug, Clone)]
pub struct PlaceholderContext<'a> {
    pub player_name: Option<&'a str>,
    pub player_uuid: Option<&'a str>,
    pub player_language: Option<&'a str>,
    pub player_dimension: Option<&'a str>,
    pub online_players: Option<usize>,
    pub max_players: Option<usize>,
    pub lobby_online_servers: Option<usize>,
    pub lobby_total_servers: Option<usize>,
    pub lobby_servers: Option<&'a str>,
    /// 自定义 token 表；键可带或不带 `%` 包裹。
    pub extra_tokens: &'a BTreeMap<String, String>,
}

impl<'a> Default for PlaceholderContext<'a> {
    fn default() -> Self {
        Self {
            player_name: None,
            player_uuid: None,
            player_language: None,
            player_dimension: None,
            online_players: None,
            max_players: None,
            lobby_online_servers: None,
            lobby_total_servers: None,
            lobby_servers: None,
            extra_tokens: &EMPTY_TOKENS,
        }
    }
}

impl<'a> PlaceholderContext<'a> {
    /// 仅带自定义 token 表的上下文。
    #[must_use]
    pub fn with_extra_tokens(extra_tokens: &'a BTreeMap<String, String>) -> Self {
        Self {
            extra_tokens,
            ..Self::default()
        }
    }

    /// 解析单个 token（含 `%...%` 或 `{...}` 包裹）；未知/无上下文时返回 `None`。
    #[must_use]
    pub fn value_for(&self, token: &str) -> Option<String> {
        for doc in NATIVE_PLACEHOLDER_DOCS {
            if doc.token == token || doc.aliases.contains(&token) {
                return match doc.token {
                    "%online_players%" => self.online_players.map(|value| value.to_string()),
                    "%max_players%" => self.max_players.map(|value| value.to_string()),
                    "%lobby_online_servers%" => {
                        self.lobby_online_servers.map(|value| value.to_string())
                    }
                    "%lobby_total_servers%" => {
                        self.lobby_total_servers.map(|value| value.to_string())
                    }
                    "%lobby_servers%" => self.lobby_servers.map(str::to_string),
                    "%player_name%" => self.player_name.map(str::to_string),
                    "%player_uuid%" => self.player_uuid.map(str::to_string),
                    "%player_language%" => self.player_language.map(str::to_string),
                    "%player_dimension%" => self.player_dimension.map(str::to_string),
                    _ => None,
                };
            }
        }
        let key = token
            .strip_prefix('%')
            .and_then(|rest| rest.strip_suffix('%'))
            .or_else(|| token.strip_prefix('{').and_then(|rest| rest.strip_suffix('}')))
            .unwrap_or(token);
        self.extra_tokens.get(key).cloned()
    }

    /// 单次扫描替换 `%token%` 与 `{alias}`；不递归展开替换结果，避免注入循环。
    #[must_use]
    pub fn render(&self, template: &str) -> String {
        let mut out = String::with_capacity(template.len());
        let bytes = template.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            let close = if bytes[i] == b'%' {
                Some(b'%')
            } else if bytes[i] == b'{' {
                Some(b'}')
            } else {
                None
            };
            if let Some(close) = close
                && let Some(rel_end) = template[i + 1..].find(close as char)
            {
                let end = i + 1 + rel_end;
                let token = &template[i..=end];
                if let Some(value) = self.value_for(token) {
                    out.push_str(&value);
                } else {
                    out.push_str(token);
                }
                i = end + 1;
                continue;
            }
            let ch = template[i..].chars().next().unwrap_or_default();
            out.push(ch);
            i += ch.len_utf8();
        }
        out
    }
}

/// 将可能包含 JSON 文本组件 / `§` 颜色码 / 控制字符的输入安全降级为纯文本。
///
/// - `{"text":"...","extra":[...]}` 递归提取纯文本，丢弃样式、点击/悬浮事件；
/// - 去除 `§[0-9a-fk-or]` 格式码与控制字符；
/// - 按 Unicode scalar 截断到 [`MAX_LINE_LEN`]。
#[must_use]
pub fn sanitize_rich_text(input: &str) -> String {
    let plain = if input.trim_start().starts_with('{') {
        serde_json::from_str::<serde_json::Value>(input.trim())
            .ok()
            .map(|value| extract_component_text(&value))
            .unwrap_or_else(|| input.to_string())
    } else {
        input.to_string()
    };
    let mut cleaned = String::with_capacity(plain.len());
    let mut chars = plain.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '§' {
            if matches!(chars.peek(), Some(next) if next.is_ascii_hexdigit() || matches!(next, 'k'..='o' | 'r' | 'K'..='O' | 'R')) {
                chars.next();
            } else {
                cleaned.push(ch);
            }
            continue;
        }
        if ch.is_control() {
            cleaned.push(' ');
        } else {
            cleaned.push(ch);
        }
    }
    cleaned.chars().take(MAX_LINE_LEN).collect()
}

fn extract_component_text(value: &serde_json::Value) -> String {
    let mut out = String::new();
    if let Some(text) = value.get("text").and_then(serde_json::Value::as_str) {
        out.push_str(text);
    } else if let Some(translate) = value.get("translate").and_then(serde_json::Value::as_str) {
        out.push_str(translate);
    }
    if let Some(extra) = value.get("extra").and_then(serde_json::Value::as_array) {
        for child in extra {
            out.push_str(&extract_component_text(child));
        }
    }
    out
}

/// 安全降级分数持有者名：控制/空白字符替换为 `_`，避免前导 `#`（Vanilla 不显示）。
#[must_use]
pub fn sanitize_owner(input: &str) -> String {
    let mut cleaned: String = input
        .chars()
        .map(|c| if c.is_control() || c.is_whitespace() { '_' } else { c })
        .take(MAX_LINE_LEN)
        .collect();
    if cleaned.starts_with('#') {
        cleaned.insert(0, '_');
    }
    cleaned
}

/// 按配置模板渲染侧栏行（≤15 行，单行 ≤64 字符）。
#[must_use]
pub fn render_sidebar_lines(lines: &[String], ctx: &PlaceholderContext<'_>) -> Vec<String> {
    lines
        .iter()
        .take(MAX_SIDEBAR_LINES)
        .map(|template| sanitize_rich_text(&ctx.render(template)))
        .collect()
}

/// 把已渲染的侧栏行映射为按分数降序的 `ScoreEntry`（首行分数最高）。
///
/// 使用稳定 owner（`qexed_lobby_line_01`..`15`）+ `display` 组件承载行文本，
/// 刷新时直接覆写同一批条目，不会残留旧行。
#[must_use]
pub fn lines_to_entries(lines: &[String]) -> Vec<ScoreEntry> {
    lines
        .iter()
        .take(MAX_SIDEBAR_LINES)
        .enumerate()
        .map(|(index, text)| {
            let score = (lines.len().min(MAX_SIDEBAR_LINES) as i32) - index as i32;
            ScoreEntry {
                owner: format!("{SIDEBAR_OWNER_PREFIX}{:02}", index + 1),
                score,
                display: Some(sanitize_rich_text(text)),
            }
        })
        .collect()
}

/// 对任意分数条目按分数降序（同分按 owner 升序）排序并截断到 15 条。
#[must_use]
pub fn sort_score_entries(entries: &[ScoreEntry]) -> Vec<ScoreEntry> {
    let mut sorted = entries.to_vec();
    sorted.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.owner.cmp(&b.owner)));
    sorted.truncate(MAX_SIDEBAR_LINES);
    sorted
}
