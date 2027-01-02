//! 凭据脱敏：所有对外日志、状态快照与错误响应都必须经过本模块处理。
//!
//! 不依赖正则引擎，避免把原始 URL / `user:pass` / `password=...` 透出到日志或 JSON 响应。

const SENSITIVE_KEYS: &[&str] = &[
    "password", "passwd", "pass", "pwd", "secret", "token", "api_key",
];

/// 脱敏连接 URL：保留 scheme / host / port / database，遮蔽 userinfo 与敏感查询参数。
pub fn redact_url(raw: &str) -> String {
    if let Ok(mut parsed) = url::Url::parse(raw) {
        if !parsed.username().is_empty() || parsed.password().is_some() {
            let _ = parsed.set_username("***");
            let _ = parsed.set_password(Some("***"));
        }
        if let Some(query) = parsed.query().map(redact_query) {
            parsed.set_query(Some(&query));
        }
        return parsed.to_string();
    }
    redact_text(raw)
}

/// 脱敏任意文本（错误字符串、日志、配置片段）中出现的 URL 凭据与键值凭据。
pub fn redact_text(input: &str) -> String {
    redact_sensitive_kv(&redact_urls(input))
}

fn redact_query(query: &str) -> String {
    query
        .split('&')
        .map(|pair| {
            let Some((key, _)) = pair.split_once('=') else {
                return pair.to_string();
            };
            let lower = key.to_ascii_lowercase();
            if SENSITIVE_KEYS.iter().any(|k| lower == *k || lower.ends_with(k)) {
                format!("{key}=***")
            } else {
                pair.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("&")
}

fn redact_urls(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find("://") {
        let scheme_start = rest[..pos]
            .rfind(|c: char| {
                c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '=' | '(' | '[')
            })
            .map_or(0, |p| p + 1);
        out.push_str(&rest[..scheme_start]);
        let scheme = &rest[scheme_start..pos + 3];
        let authority_start = pos + 3;
        let authority_end = rest[authority_start..]
            .find(|c: char| {
                matches!(
                    c,
                    '/' | '?' | '#' | ' ' | '"' | '\'' | '\n' | '\r' | '\t' | '<' | '>' | ','
                        | ';' | ')'
                )
            })
            .map_or(rest.len(), |p| authority_start + p);
        let authority = &rest[authority_start..authority_end];
        if let Some(at) = authority.rfind('@') {
            out.push_str(scheme);
            out.push_str("***:***@");
            out.push_str(&authority[at + 1..]);
        } else {
            out.push_str(scheme);
            out.push_str(authority);
        }
        rest = &rest[authority_end..];
    }
    out.push_str(rest);
    out
}

fn redact_sensitive_kv(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    loop {
        let lower = rest.to_ascii_lowercase();
        let found = SENSITIVE_KEYS
            .iter()
            .filter_map(|key| {
                lower.match_indices(key).find(|(idx, _)| {
                    *idx == 0
                        || rest[..*idx]
                            .chars()
                            .next_back()
                            .is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_')
                })
            })
            .map(|(idx, matched)| (idx, matched.len()))
            .min_by_key(|(idx, _)| *idx);
        let Some((idx, key_len)) = found else {
            break;
        };
        let after = idx + key_len;
        let bytes = rest.as_bytes();
        let mut pos = after;
        while pos < bytes.len() && matches!(bytes[pos], b' ' | b'\t' | b'"' | b'\'') {
            pos += 1;
        }
        let (value_start, quoted) = if bytes.get(pos) == Some(&b'=') {
            pos += 1;
            while pos < bytes.len() && matches!(bytes[pos], b' ' | b'\t') {
                pos += 1;
            }
            (pos, false)
        } else if bytes.get(pos) == Some(&b':') {
            pos += 1;
            while pos < bytes.len() && matches!(bytes[pos], b' ' | b'\t') {
                pos += 1;
            }
            if bytes.get(pos) == Some(&b'"') {
                pos += 1;
                (pos, true)
            } else {
                (pos, false)
            }
        } else {
            out.push_str(&rest[..after]);
            rest = &rest[after..];
            continue;
        };
        out.push_str(&rest[..value_start]);
        let value_rest = &rest[value_start..];
        let end = value_rest
            .find(|c: char| {
                if quoted {
                    c == '"'
                } else {
                    matches!(
                        c,
                        '&' | ',' | ';' | ' ' | '\n' | '\r' | '\t' | '"' | '\'' | '}'
                    )
                }
            })
            .unwrap_or(value_rest.len());
        out.push_str("***");
        rest = &value_rest[end..];
    }
    out.push_str(rest);
    out
}
