//! 插件配置、核心配置事件缓存与凭据脱敏。
//!
//! 配置内容与核心 `PluginConfigRead` 规范化 JSON 由 `serde_json` 解析；插件自身
//! 不读文件、不依赖 `toml` / `toml_edit` / `qexed_toml`。`url` 中的密码与 `api_key`
//! 仅驻留内存，绝不出现在日志、错误、统计或诊断输出中。

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;
use std::sync::{Arc, Mutex};

use qexed_kernel::{PluginConfigRead, PluginConfigSave};
use serde::{Deserialize, Serialize};

use crate::error::DatabaseError;

/// 核心配置名（对应 `config/database.toml`，由核心解析后以规范化 JSON 注入）。
pub const CONFIG_NAME: &str = "database";

/// 连接池与后端参数上限。
pub const MAX_CONNECTIONS_LIMIT: usize = 128;
pub const MAX_TIMEOUT_SECS: u64 = 600;
pub const MAX_IDLE_TIMEOUT_SECS: u64 = 86_400;
pub const MAX_RETRIES: u32 = 3;
pub const MAX_RETRY_DELAY_MS: u64 = 1_000;

/// 默认 KV 表/集合名（SQL 后端可据此建表；后端实现负责标识符转义）。
pub const DEFAULT_KV_TABLE: &str = "qexed_kv";

/// 运行期配置快照；手写 `Debug` 确保 URL 中的凭据不被格式化输出。
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct DatabaseConfig {
    /// 连接 URL，如 `memory://`、`mysql://user:pass@127.0.0.1:3306/qexed`。
    pub url: String,
    /// 池上限（含活跃与空闲连接）。
    pub max_connections: usize,
    /// 启动时预热的最小连接数（不超过 `max_connections`）。
    pub min_connections: usize,
    /// 获取连接超时秒数。
    pub acquire_timeout_secs: u64,
    /// 空闲连接回收秒数。
    pub idle_timeout_secs: u64,
    /// 断连时单条幂等操作的最大重试次数。
    pub max_retries: u32,
    /// 重试间隔毫秒数。
    pub retry_delay_ms: u64,
    /// 可选：显式指定后端名，优先于 URL scheme 自动匹配。
    pub backend: Option<String>,
    /// KV 接口使用的表名/集合名。
    pub kv_table: String,
    /// 可选 API key（用于提供凭据给扩展后端，不进入日志或响应帧）。
    pub api_key: String,
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self {
            // 无扩展后端时安全降级为明确标注“非持久化”的内存 KV。
            url: "memory://".to_string(),
            max_connections: 8,
            min_connections: 0,
            acquire_timeout_secs: 5,
            idle_timeout_secs: 300,
            max_retries: 1,
            retry_delay_ms: 20,
            backend: None,
            kv_table: DEFAULT_KV_TABLE.to_string(),
            api_key: String::new(),
        }
    }
}

impl fmt::Debug for DatabaseConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DatabaseConfig")
            .field("url", &redact_url(&self.url))
            .field("max_connections", &self.max_connections)
            .field("min_connections", &self.min_connections)
            .field("acquire_timeout_secs", &self.acquire_timeout_secs)
            .field("idle_timeout_secs", &self.idle_timeout_secs)
            .field("max_retries", &self.max_retries)
            .field("retry_delay_ms", &self.retry_delay_ms)
            .field("backend", &self.backend)
            .field("kv_table", &self.kv_table)
            .field("api_key", &"[REDACTED]")
            .finish()
    }
}

#[derive(Deserialize)]
#[serde(default)]
struct RawConfig {
    url: String,
    max_connections: usize,
    min_connections: usize,
    acquire_timeout_secs: u64,
    idle_timeout_secs: u64,
    max_retries: u32,
    retry_delay_ms: u64,
    backend: Option<String>,
    kv_table: String,
    api_key: String,
}

impl Default for RawConfig {
    fn default() -> Self {
        let d = DatabaseConfig::default();
        Self {
            url: d.url,
            max_connections: d.max_connections,
            min_connections: d.min_connections,
            acquire_timeout_secs: d.acquire_timeout_secs,
            idle_timeout_secs: d.idle_timeout_secs,
            max_retries: d.max_retries,
            retry_delay_ms: d.retry_delay_ms,
            backend: d.backend,
            kv_table: d.kv_table,
            api_key: d.api_key,
        }
    }
}

impl DatabaseConfig {
    /// 解析核心 `PluginConfigRead` 携带的规范化 JSON；未知字段忽略，越界值收敛到安全范围。
    pub fn from_core_json(input: &str) -> Result<Self, DatabaseError> {
        let raw: RawConfig = serde_json::from_str(input)
            .map_err(|err| DatabaseError::InvalidConfig(format!("invalid config JSON: {err}")))?;
        let url = raw.url.trim().to_string();
        if scheme_of(&url).is_none() {
            return Err(DatabaseError::InvalidConfig(format!(
                "invalid URL `{}` (expected `<scheme>://...`)",
                redact_url(&url)
            )));
        }
        let kv_table = raw.kv_table.trim().to_string();
        if !is_safe_identifier(&kv_table) {
            return Err(DatabaseError::InvalidConfig(
                "kv_table must match [A-Za-z_][A-Za-z0-9_]*".to_string(),
            ));
        }
        let backend = raw.backend.map(|b| b.trim().to_ascii_lowercase()).filter(|b| !b.is_empty());
        let max_connections = raw.max_connections.clamp(1, MAX_CONNECTIONS_LIMIT);
        Ok(Self {
            url,
            max_connections,
            min_connections: raw.min_connections.min(max_connections),
            acquire_timeout_secs: raw.acquire_timeout_secs.clamp(1, MAX_TIMEOUT_SECS),
            idle_timeout_secs: raw.idle_timeout_secs.clamp(1, MAX_IDLE_TIMEOUT_SECS),
            max_retries: raw.max_retries.min(MAX_RETRIES),
            retry_delay_ms: raw.retry_delay_ms.min(MAX_RETRY_DELAY_MS),
            backend,
            kv_table,
            api_key: raw.api_key.trim().to_string(),
        })
    }

    /// 生成用于核心 `PluginConfigSave` 的规范化 JSON（含真实凭据，仅交给核心持久化，不写日志）。
    #[must_use]
    pub fn to_save_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_string())
    }

    /// 收集需要抹除的敏感串（URL 用户密码、URL 查询密钥、`api_key`）。
    #[must_use]
    pub fn secrets(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(userinfo) = url_userinfo(&self.url)
            && let Some((_, pass)) = userinfo.split_once(':')
            && !pass.is_empty()
        {
            out.push(pass.to_string());
        }
        for (key, value) in url_query_pairs(&self.url) {
            if is_secret_key(&key) && !value.is_empty() {
                out.push(value.to_string());
            }
        }
        if !self.api_key.is_empty() {
            out.push(self.api_key.clone());
        }
        out.sort_by_key(|s| std::cmp::Reverse(s.len()));
        out.dedup();
        out
    }

    /// 日志/错误脱敏：`text` 中已知凭据与常见凭据模式全部替换为 `[REDACTED]`。
    #[must_use]
    pub fn redact(&self, text: &str) -> String {
        let secrets = self.secrets();
        let refs: Vec<&str> = secrets.iter().map(String::as_str).collect();
        redact_text(text, &refs)
    }
}

/// 构造核心 [`PluginConfigSave`] 事件（由宿主事件桥发布给核心落盘）。
#[must_use]
pub fn config_save_event(config: &DatabaseConfig) -> PluginConfigSave {
    PluginConfigSave {
        plugin_id: "qexed.database".to_string(),
        name: CONFIG_NAME.to_string(),
        content: config.to_save_json(),
    }
}

/// 提取 URL scheme（小写）；仅接受 `<scheme>://...` 形式。
#[must_use]
pub fn scheme_of(url: &str) -> Option<&str> {
    let (scheme, _) = url.split_once("://")?;
    if scheme.is_empty()
        || !scheme.as_bytes()[0].is_ascii_alphabetic()
        || !scheme
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
    {
        return None;
    }
    Some(scheme)
}

fn authority_and_query(url: &str) -> Option<(&str, &str)> {
    let (_, rest) = url.split_once("://")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    let tail = &rest[end..].split('#').next().unwrap_or("");
    let query = tail
        .find('?')
        .map_or("", |start| &tail[start..]);
    Some((authority, query))
}

fn url_userinfo(url: &str) -> Option<&str> {
    let (authority, _) = authority_and_query(url)?;
    let (userinfo, _) = authority.rsplit_once('@')?;
    Some(userinfo)
}

fn url_query_pairs(url: &str) -> Vec<(String, String)> {
    let Some((_, query)) = authority_and_query(url) else {
        return Vec::new();
    };
    query
        .trim_start_matches('?')
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .map(|(k, v)| (k.to_ascii_lowercase(), v.to_string()))
        .collect()
}

fn is_secret_key(key: &str) -> bool {
    matches!(
        key,
        "api_key"
            | "apikey"
            | "key"
            | "token"
            | "access_token"
            | "refresh_token"
            | "password"
            | "passwd"
            | "pwd"
            | "secret"
            | "client_secret"
            | "auth"
    )
}

/// 抹除 URL 中的用户密码与敏感查询参数，供日志/统计/错误使用。
#[must_use]
pub fn redact_url(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return redact_text(url, &[]);
    };
    let (before_fragment, fragment) = rest
        .split_once('#')
        .map_or((rest, None), |(a, b)| (a, Some(b)));
    let (before_query, query) = before_fragment
        .split_once('?')
        .map_or((before_fragment, None), |(a, b)| (a, Some(b)));
    let (authority, path) = before_query
        .find('/')
        .map_or((before_query, ""), |i| (&before_query[..i], &before_query[i..]));

    let mut result = format!("{scheme}://");
    if let Some((userinfo, host)) = authority.rsplit_once('@') {
        if let Some((user, _)) = userinfo.split_once(':') {
            result.push_str(user);
            result.push_str(":[REDACTED]@");
        } else {
            result.push_str("[REDACTED]@");
        }
        result.push_str(host);
    } else {
        result.push_str(authority);
    }
    result.push_str(path);
    if let Some(query) = query {
        result.push('?');
        result.push_str(&redact_query_pairs(query));
    }
    if let Some(fragment) = fragment {
        result.push('#');
        result.push_str(&redact_text(fragment, &[]));
    }
    result
}

fn redact_query_pairs(query: &str) -> String {
    let mut out = String::with_capacity(query.len());
    for (i, pair) in query.split('&').enumerate() {
        if i > 0 {
            out.push('&');
        }
        if let Some((key, _)) = pair.split_once('=')
            && is_secret_key(&key.to_ascii_lowercase())
        {
            out.push_str(key);
            out.push_str("=[REDACTED]");
        } else {
            out.push_str(pair);
        }
    }
    out
}

/// 通用文本脱敏：已知凭据（优先长串）+ `Bearer <token>` + `key=value` + `user:pass@host`。
#[must_use]
pub fn redact_text(text: &str, secrets: &[&str]) -> String {
    let mut sorted: Vec<&str> = secrets.iter().copied().filter(|s| !s.is_empty()).collect();
    sorted.sort_by_key(|s| std::cmp::Reverse(s.len()));
    sorted.dedup();
    let mut out = text.to_string();
    for secret in sorted {
        out = out.replace(secret, "[REDACTED]");
    }
    out = redact_bearer(&out);
    out = redact_assignments(&out);
    out = redact_url_userinfo(&out);
    out
}

fn redact_bearer(text: &str) -> String {
    const PREFIX: &str = "Bearer ";
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(idx) = rest.find(PREFIX) {
        result.push_str(&rest[..idx]);
        result.push_str(PREFIX);
        let after = &rest[idx + PREFIX.len()..];
        let len = after
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ',' | '}' | '&'))
            .unwrap_or(after.len());
        if len > 0 {
            result.push_str("[REDACTED]");
        }
        rest = &after[len..];
    }
    result.push_str(rest);
    result
}

fn is_high_confidence_secret_key(key: &str) -> bool {
    !matches!(key, "key" | "auth") && is_secret_key(key)
}

fn redact_assignments(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find(['=', ':']) {
        let before = &rest[..pos];
        let trimmed = before.trim_end_matches('"');
        let key_start = trimmed
            .rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .map_or(0, |i| i + 1);
        let key = &trimmed[key_start..];
        if !is_high_confidence_secret_key(&key.to_ascii_lowercase()) {
            result.push_str(&rest[..=pos]);
            rest = &rest[pos + 1..];
            continue;
        }
        let after_sep = &rest[pos + 1..];
        let ws_len = after_sep.len() - after_sep.trim_start_matches(char::is_whitespace).len();
        let after_ws = &after_sep[ws_len..];
        result.push_str(&rest[..pos + 1 + ws_len]);
        if let Some(after_quote) = after_ws.strip_prefix('"') {
            result.push('"');
            let end = after_quote.find('"').unwrap_or(after_quote.len());
            if end > 0 {
                result.push_str("[REDACTED]");
            }
            rest = &after_quote[end..];
        } else {
            let end = after_ws
                .find(|c: char| c.is_whitespace() || matches!(c, '&' | ',' | '}' | ';'))
                .unwrap_or(after_ws.len());
            if end > 0 {
                result.push_str("[REDACTED]");
            }
            rest = &after_ws[end..];
        }
    }
    result.push_str(rest);
    result
}

fn redact_url_userinfo(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(idx) = rest.find("://") {
        let prefix_end = idx + 3;
        result.push_str(&rest[..prefix_end]);
        let after = &rest[prefix_end..];
        let authority_len = after
            .find(['/', '?', '#', ' ', '"', '\'', ','])
            .unwrap_or(after.len());
        let authority = &after[..authority_len];
        if let Some((userinfo, host)) = authority.rsplit_once('@')
            && let Some((user, _)) = userinfo.split_once(':')
        {
            result.push_str(user);
            result.push_str(":[REDACTED]@");
            result.push_str(host);
        } else {
            result.push_str(authority);
        }
        rest = &after[authority_len..];
    }
    result.push_str(rest);
    result
}

/// KV 表名/SQL 标识符白名单校验，杜绝将用户输入拼入标识符。
#[must_use]
pub fn is_safe_identifier(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.is_empty()
        || !(bytes[0].is_ascii_alphabetic() || bytes[0] == b'_')
        || bytes.len() > 64
    {
        return false;
    }
    bytes
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || *b == b'_')
}

/// 核心配置事件缓存：严格按 `plugin_id` 过滤，不缓存其它插件的配置。
#[derive(Debug, Clone)]
pub struct ConfigEventCache {
    plugin_id: String,
    entries: Arc<Mutex<BTreeMap<String, Option<String>>>>,
}

impl ConfigEventCache {
    #[must_use]
    pub fn new(plugin_id: impl Into<String>) -> Self {
        Self {
            plugin_id: plugin_id.into(),
            entries: Arc::new(Mutex::new(BTreeMap::new())),
        }
    }

    /// 接收核心 `PluginConfigRead` 事件；`plugin_id` 不符、名称非法或事件含错误时忽略。
    pub fn on_config_read(&self, event: &PluginConfigRead) -> bool {
        if event.plugin_id != self.plugin_id || event.error.is_some() {
            return false;
        }
        if qexed_config::plugin_config_file_at(Path::new("."), &self.plugin_id, &event.name).is_err()
        {
            return false;
        }
        self.entries
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .insert(event.name.clone(), event.content.clone());
        true
    }

    /// 尚未收到事件返回 `None`；配置文件不存在返回 `Some(None)`。
    pub fn read_json(&self, name: &str) -> Result<Vec<u8>, String> {
        match self
            .entries
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .get(name)
            .cloned()
        {
            Some(Some(json)) => Ok(json.into_bytes()),
            Some(None) => Err(format!("[database] config `{name}` not found")),
            None => Err(format!(
                "[database] no PluginConfigRead event for `{name}` (core config event bridge not wired)"
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_non_persistent_memory() {
        let cfg = DatabaseConfig::default();
        assert_eq!(cfg.url, "memory://");
        assert_eq!(scheme_of(&cfg.url), Some("memory"));
        assert_eq!(cfg.max_connections, 8);
        assert_eq!(cfg.min_connections, 0);
        assert_eq!(cfg.kv_table, DEFAULT_KV_TABLE);
        assert!(cfg.api_key.is_empty());
    }

    #[test]
    fn redacts_url_debug_and_arbitrary_text() {
        let cfg = DatabaseConfig::from_core_json(
            r#"{"url":"mysql://alice:S3cr3t!@db.internal:3306/qexed?password=p@ss&ssl=true#frag","api_key":"sk-live-ABC123"}"#,
        )
        .unwrap();
        let debug = format!("{cfg:?}");
        assert!(!debug.contains("S3cr3t!"));
        assert!(!debug.contains("sk-live-ABC123"));
        assert!(!debug.contains("p@ss"));
        assert!(debug.contains("[REDACTED]"));
        let redacted = cfg.redact("connect failed: Bearer sk-live-ABC123, api_key=sk-live-ABC123");
        assert!(!redacted.contains("sk-live-ABC123"));
        assert_eq!(redacted, "connect failed: Bearer [REDACTED], api_key=[REDACTED]");
        assert_eq!(
            redact_text(r#"{"key":"alice","found":true,"api_key":"sk-live-ABC123","value":{"group":"admin"}}"#, &[]),
            r#"{"key":"alice","found":true,"api_key":"[REDACTED]","value":{"group":"admin"}}"#
        );
        assert_eq!(
            DatabaseConfig::default().redact(r#"{"key":"qexed.permission:alice","found":true,"value":{"group":"admin"}}"#),
            r#"{"key":"qexed.permission:alice","found":true,"value":{"group":"admin"}}"#
        );
        assert_eq!(
            DatabaseConfig::default().redact(r#"{"ok":true,"key":"qexed.permission:alice"}"#),
            r#"{"ok":true,"key":"qexed.permission:alice"}"#
        );
        assert!(redact_url(&cfg.url).contains("alice:[REDACTED]@"));
        assert!(redact_url(&cfg.url).contains("password=[REDACTED]"));
    }
}
