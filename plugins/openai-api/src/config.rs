//! 插件配置与核心事件缓存：配置内容只经核心 `PluginConfigRead` 注入，插件不读文件、
//! 不使用任何 TOML 库；`api_key` 仅保存在内存中，不出现在日志、错误与输出帧中。

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;
use std::sync::{Arc, Mutex};

use qexed_kernel::PluginConfigRead;
use serde::Deserialize;

/// 核心配置名（对应 `config/openai.toml`）。
pub const CONFIG_NAME: &str = "openai";

/// 最大允许的 HTTP 超时秒数。
pub const MAX_TIMEOUT_SECS: u64 = 600;
/// 最大允许的并发 HTTP 请求数。
pub const MAX_CONCURRENT_REQUESTS: usize = 64;
/// 待处理请求队列容量（超过时提交端立即返回 `queue_full` 错误，不阻塞调用方）。
pub const QUEUE_CAPACITY: usize = 256;

/// 运行期配置快照；手写 `Debug` 确保 `api_key` 永不被格式化输出。
#[derive(Clone, PartialEq, Eq)]
pub struct OpenAiConfig {
    pub api_base: String,
    pub api_key: String,
    pub model: String,
    pub timeout_secs: u64,
    pub max_concurrent_requests: usize,
}

impl Default for OpenAiConfig {
    fn default() -> Self {
        Self {
            api_base: "https://api.openai.com/v1".to_string(),
            api_key: String::new(),
            model: "gpt-4o-mini".to_string(),
            timeout_secs: 30,
            max_concurrent_requests: 4,
        }
    }
}

impl fmt::Debug for OpenAiConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenAiConfig")
            .field("api_base", &self.api_base)
            .field("api_key", &"[REDACTED]")
            .field("model", &self.model)
            .field("timeout_secs", &self.timeout_secs)
            .field("max_concurrent_requests", &self.max_concurrent_requests)
            .finish()
    }
}

#[derive(Deserialize)]
#[serde(default)]
struct RawConfig {
    api_base: String,
    api_key: String,
    model: String,
    timeout_secs: u64,
    max_concurrent_requests: usize,
}

impl Default for RawConfig {
    fn default() -> Self {
        let d = OpenAiConfig::default();
        Self {
            api_base: d.api_base,
            api_key: d.api_key,
            model: d.model,
            timeout_secs: d.timeout_secs,
            max_concurrent_requests: d.max_concurrent_requests,
        }
    }
}

impl OpenAiConfig {
    /// 解析核心 `PluginConfigRead` 携带的规范化 JSON；未知字段忽略，缺省值回退到安全默认。
    pub fn from_core_json(input: &str) -> Result<Self, String> {
        let raw: RawConfig = serde_json::from_str(input)
            .map_err(|err| format!("[openai-api] invalid config JSON: {err}"))?;
        let api_base = raw.api_base.trim().trim_end_matches('/').to_string();
        if api_base.is_empty() {
            return Err("[openai-api] `api_base` must not be empty".to_string());
        }
        let model = raw.model.trim().to_string();
        if model.is_empty() {
            return Err("[openai-api] `model` must not be empty".to_string());
        }
        Ok(Self {
            api_base,
            api_key: raw.api_key.trim().to_string(),
            model,
            timeout_secs: raw.timeout_secs.clamp(1, MAX_TIMEOUT_SECS),
            max_concurrent_requests: raw.max_concurrent_requests.clamp(1, MAX_CONCURRENT_REQUESTS),
        })
    }

    /// 是否具备向服务端发起请求所需的最小配置（不触发实际网络访问）。
    pub fn is_configured(&self) -> bool {
        !self.api_key.is_empty()
    }
}

/// 抹除敏感凭据：替换已知 `api_key` 以及任意 `Bearer <token>` 片段。
pub fn redact(text: &str, api_key: &str) -> String {
    let mut out = text.to_string();
    if !api_key.is_empty() {
        out = out.replace(api_key, "[REDACTED]");
    }
    // 简化扫描器：抹除 `Bearer ` 后的非空白/非引号 token，避免依赖正则库。
    const PREFIX: &str = "Bearer ";
    let mut result = String::with_capacity(out.len());
    let mut rest = out.as_str();
    while let Some(idx) = rest.find(PREFIX) {
        result.push_str(&rest[..idx]);
        result.push_str(PREFIX);
        let after = &rest[idx + PREFIX.len()..];
        let token_len = after
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ',' | '}'))
            .unwrap_or(after.len());
        if token_len > 0 {
            result.push_str("[REDACTED]");
        }
        rest = &after[token_len..];
    }
    result.push_str(rest);
    result
}

/// 核心配置事件缓存：严格按 `plugin_id` 过滤，不缓存其它插件的配置。
#[derive(Debug, Clone)]
pub struct ConfigEventCache {
    plugin_id: String,
    entries: Arc<Mutex<BTreeMap<String, Option<String>>>>,
}

impl ConfigEventCache {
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

    /// 尚未收到事件时返回 `None`；配置文件不存在时返回 `Some(None)`。
    pub fn read_json(&self, name: &str) -> Result<Vec<u8>, String> {
        match self
            .entries
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .get(name)
            .cloned()
        {
            Some(Some(json)) => Ok(json.into_bytes()),
            Some(None) => Err(format!("[openai-api] config `{name}` not found")),
            None => Err(format!(
                "[openai-api] no PluginConfigRead event for `{name}` (core config event bridge not wired)"
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_defaults_are_safe_and_debug_hides_key() {
        let cfg = OpenAiConfig::default();
        assert_eq!(cfg.api_base, "https://api.openai.com/v1");
        assert!(cfg.api_key.is_empty());
        assert!(!cfg.is_configured());
        assert_eq!(cfg.timeout_secs, 30);
        assert_eq!(cfg.max_concurrent_requests, 4);
        let debug = format!("{cfg:?}");
        assert!(debug.contains("[REDACTED]"));
    }

    #[test]
    fn parses_core_json_with_defaults_and_clamps() {
        let cfg = OpenAiConfig::from_core_json(
            r#"{"api_base":"http://127.0.0.1:9/v1/","api_key":"sk-secret","timeout_secs":99999,"max_concurrent_requests":0,"unknown":true}"#,
        )
        .unwrap();
        assert_eq!(cfg.api_base, "http://127.0.0.1:9/v1");
        assert_eq!(cfg.api_key, "sk-secret");
        assert_eq!(cfg.model, "gpt-4o-mini");
        assert_eq!(cfg.timeout_secs, MAX_TIMEOUT_SECS);
        assert_eq!(cfg.max_concurrent_requests, 1);
        assert!(cfg.is_configured());

        let minimal = OpenAiConfig::from_core_json(r#"{}"#).unwrap();
        assert_eq!(minimal, OpenAiConfig::default());
        assert!(OpenAiConfig::from_core_json(r#"{"api_base":""}"#).is_err());
        assert!(OpenAiConfig::from_core_json(r#"{"timeout_secs":"x"}"#).is_err());
    }

    #[test]
    fn redacts_api_key_and_bearer_header() {
        let key = "sk-live-VERYSECRET123";
        let text = format!("failed: Bearer {key}, key={key}");
        let safe = redact(&text, key);
        assert!(!safe.contains(key));
        assert_eq!(safe, "failed: Bearer [REDACTED], key=[REDACTED]");
    }

    #[test]
    fn config_event_cache_filters_plugin_id_and_errors() {
        let cache = ConfigEventCache::new("qexed.openai.api");
        let other = PluginConfigRead {
            plugin_id: "qexed.lobby.native".into(),
            name: CONFIG_NAME.into(),
            content: Some("{}".into()),
            error: None,
        };
        assert!(!cache.on_config_read(&other));
        assert!(cache.read_json(CONFIG_NAME).is_err());

        let err = PluginConfigRead {
            plugin_id: "qexed.openai.api".into(),
            name: CONFIG_NAME.into(),
            content: None,
            error: Some("io error".into()),
        };
        assert!(!cache.on_config_read(&err));

        let ok = PluginConfigRead {
            plugin_id: "qexed.openai.api".into(),
            name: CONFIG_NAME.into(),
            content: Some(r#"{"api_key":"sk-test"}"#.into()),
            error: None,
        };
        assert!(cache.on_config_read(&ok));
        assert_eq!(
            String::from_utf8(cache.read_json(CONFIG_NAME).unwrap()).unwrap(),
            r#"{"api_key":"sk-test"}"#
        );
    }
}
