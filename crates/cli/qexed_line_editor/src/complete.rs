//! Tab 补全：词法切分（含引号/转义）、动态命令与参数候选收集、公共前缀计算。

use std::sync::Arc;

/// 一次补全请求的结果（候选与需要替换的行内字节区间）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Completion {
    /// 待替换 token 的起始字节索引。
    pub start: usize,
    /// 待替换 token 的结束字节索引。
    pub end: usize,
    /// 去重排序后的候选列表。
    pub candidates: Vec<String>,
}

/// 补全来源：命令名与参数级候选均可由调用方动态提供。
pub trait Completer: Send + Sync {
    /// 针对 `line[..cursor]` 返回补全候选与替换区间。
    fn complete(&self, line: &str, cursor: usize) -> Completion;
}

/// 由「动态命令表 + 参数补全闭包」构成的补全器。
pub struct CompletionSpec {
    /// 命令名（可来自 RCON 命令表、原生世界命令表与插件注册表）。
    pub commands: Vec<String>,
    /// 参数级补全：`(已确认 token（含命令名）, 当前 token 前缀) -> 候选`。
    pub arg_provider: Option<Arc<dyn Fn(&[String], &str) -> Vec<String> + Send + Sync>>,
}

impl CompletionSpec {
    /// 构造仅补全命令名的 spec。
    pub fn commands(commands: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self { commands: commands.into_iter().map(Into::into).collect(), arg_provider: None }
    }
}

/// 当前光标前一条命令的词法上下文。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenContext {
    /// 当前 token 的起始字节索引。
    pub start: usize,
    /// 当前 token 的结束字节索引（通常为 cursor）。
    pub end: usize,
    /// 当前 token 去掉引号与转义后的文本。
    pub current: String,
    /// 当前 token 是否处于引号内。
    pub quoted: bool,
    /// 已完成的 token（命令名位置为空）。
    pub completed: Vec<String>,
    /// 是否正在补全第一个 token（命令名）。
    pub is_command: bool,
}

/// 解析 `line[..cursor]` 中与最后一个 token 相关的上下文，支持 `'...'`、`"..."` 与反斜杠转义。
pub fn tokenize_prefix(line: &str, cursor: usize) -> TokenContext {
    let prefix = &line[..cursor.min(line.len())];
    // 前导 `/` 是命令提示符前缀（bash 风格），不属于命令名 token。
    let leading_slash = prefix.starts_with('/');
    let mut completed = Vec::new();
    let mut current = String::new();
    let mut token_start: Option<usize> = None;
    let mut quote: Option<char> = None;
    let mut escaped = false;

    for (offset, ch) in prefix.char_indices() {
        if leading_slash && offset == 0 {
            continue;
        }
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && quote != Some('\'') {
            token_start.get_or_insert(offset);
            escaped = true;
            continue;
        }
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            } else {
                current.push(ch);
            }
            continue;
        }
        match ch {
            '"' | '\'' => {
                token_start.get_or_insert(offset);
                quote = Some(ch);
            }
            c if c.is_whitespace() => {
                if token_start.take().is_some() {
                    completed.push(std::mem::take(&mut current));
                }
            }
            c => {
                token_start.get_or_insert(offset);
                current.push(c);
            }
        }
    }

    TokenContext {
        start: token_start.unwrap_or(prefix.len()),
        end: prefix.len(),
        current,
        quoted: quote.is_some() || escaped,
        is_command: completed.is_empty(),
        completed,
    }
}

/// 合并多组补全候选并去重排序（大小写不敏感去重，保留首次出现的大小写形态）。
///
/// 用于把插件命令/参数候选与原生命令表候选做并集，避免同一命令名或在线玩家名重复出现。
pub fn merge_candidates(
    sources: impl IntoIterator<Item = impl IntoIterator<Item = impl Into<String>>>,
) -> Vec<String> {
    let mut merged = Vec::new();
    for source in sources {
        merged.extend(source);
    }
    filter_candidates(merged, "")
}

/// 按大小写不敏感前缀过滤、去重并排序候选。
pub fn filter_candidates<S: Into<String>>(
    candidates: impl IntoIterator<Item = S>,
    prefix: &str,
) -> Vec<String> {
    let needle = prefix.to_ascii_lowercase();
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<String> = candidates
        .into_iter()
        .map(Into::into)
        .filter(|candidate| {
            !candidate.is_empty()
                && candidate.to_ascii_lowercase().starts_with(&needle)
                && seen.insert(candidate.to_ascii_lowercase())
        })
        .collect();
    out.sort_by(|a, b| a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()).then_with(|| a.cmp(b)));
    out
}

/// 计算一组候选的最长公共前缀（按 UTF-8 字符边界，避免截断多字节字符）。
pub fn common_prefix(candidates: &[String]) -> String {
    let Some(first) = candidates.first() else {
        return String::new();
    };
    let mut prefix = String::new();
    for ch in first.chars() {
        if candidates
            .iter()
            .all(|candidate| candidate.get(prefix.len()..).is_some_and(|rest| rest.starts_with(ch)))
        {
            prefix.push(ch);
        } else {
            break;
        }
    }
    prefix
}

/// 将多候选格式化为 bash 风格的列出文本（按宽度折行，候选间两个空格）。
pub fn format_candidates(candidates: &[String], width: usize) -> Vec<String> {
    let width = width.max(20);
    let mut lines = Vec::new();
    let mut line = String::new();
    for candidate in candidates {
        if !line.is_empty() && line.len() + 2 + candidate.len() > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push_str("  ");
        }
        line.push_str(candidate);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

impl Completer for CompletionSpec {
    fn complete(&self, line: &str, cursor: usize) -> Completion {
        let ctx = tokenize_prefix(line, cursor);
        let raw = if ctx.is_command {
            self.commands.clone()
        } else {
            self.arg_provider
                .as_ref()
                .map(|provider| provider(&ctx.completed, &ctx.current))
                .unwrap_or_default()
        };
        Completion {
            start: ctx.start,
            end: ctx.end,
            candidates: filter_candidates(raw, &ctx.current),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizes_quotes_and_escapes() {
        let ctx = tokenize_prefix("gamemode \"creative mode\" ga", 28);
        assert_eq!(ctx.completed, vec!["gamemode", "creative mode"]);
        assert_eq!(ctx.current, "ga");
        assert!(!ctx.is_command);
        assert_eq!(ctx.start, 25);

        let quoted = tokenize_prefix("say \"hel", 8);
        assert_eq!(quoted.completed, vec!["say"]);
        assert_eq!(quoted.current, "hel");
        assert!(quoted.quoted);

        let slash = tokenize_prefix("/gamemode ", 10);
        assert_eq!(slash.completed, vec!["gamemode"]);
        assert_eq!(slash.current, "");
        assert_eq!(slash.start, 10);
        assert!(!slash.is_command);

        let slash_only = tokenize_prefix("/", 1);
        assert!(slash_only.is_command);
        assert_eq!(slash_only.current, "");
        assert_eq!(slash_only.start, 1);
    }

    #[test]
    fn merges_and_dedups_candidates_from_multiple_sources() {
        let merged = merge_candidates([
            vec!["list", "op", "Steve"],
            vec!["op", "deop", "steve", "Alex"],
        ]);
        assert_eq!(merged, vec!["Alex", "deop", "list", "op", "Steve"]);
        assert!(merge_candidates(Vec::<Vec<&str>>::new()).is_empty());
    }

    #[test]
    fn dedups_sorts_and_computes_common_prefix() {
        assert_eq!(
            filter_candidates(["Spectator", "survival", "survival", "creative"], "s"),
            vec!["Spectator", "survival"]
        );
        assert_eq!(common_prefix(&["gamemode".into(), "game".into()]), "game");
        assert_eq!(common_prefix(&["你好世界".into(), "你好中国".into()]), "你好");
    }
}
