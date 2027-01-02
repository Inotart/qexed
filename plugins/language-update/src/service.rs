//! 基于 HTTP 的语言文档/翻译异步拉取与缓存（由可选插件使用）。
//!
//! 路由约定（与旧 `qexed_language::service` 一致）：
//! - `{server_url}/api/v1/qexed/{commit}/{language}.json` —— 本体翻译
//! - `{server_url}/api/v1/{author}/{plugin}/{commit}/{language}.json` —— 插件翻译
//!
//! 三级回退（插件）：`plugin_server_url[plugin][language]` → `plugin_author_server_url[author]`
//! → `server_url`。全部经 [`TranslationStore`] 交给核心/宿主缓存，不直接写任意文件。

use std::future::Future;
use std::time::Duration;

use reqwest::Client;
use serde_json::Value;

use crate::config::{DEFAULT_SERVER_URL, UpdateConfig};
use crate::error::UpdateError;
use crate::store::TranslationStore;

/// 从 url 拉取翻译 json 文本；非 2xx、超时或网络错误一律 Err。
pub async fn fetch(client: &Client, url: &str, timeout: Duration) -> Result<String, UpdateError> {
    let response = tokio::time::timeout(timeout, client.get(url).send())
        .await
        .map_err(|_| UpdateError::Remote(format!("timeout fetching {url}")))?
        .map_err(UpdateError::Http)?;
    if !response.status().is_success() {
        return Err(UpdateError::Remote(format!(
            "HTTP {} for {url}",
            response.status()
        )));
    }
    let text = tokio::time::timeout(timeout, response.text())
        .await
        .map_err(|_| UpdateError::Remote(format!("timeout reading {url}")))?
        .map_err(UpdateError::Http)?;
    Ok(text)
}

/// 从服务器拉取本体翻译：`{server_url}/api/v1/qexed/{commit}/{language}.json`。
pub async fn fetch_qexed(
    client: &Client,
    config: &UpdateConfig,
    commit: &str,
    language: &str,
) -> Result<String, UpdateError> {
    if commit.trim().is_empty() {
        return Err(UpdateError::Remote("commit not configured".into()));
    }
    let base = config
        .server_url
        .as_deref()
        .filter(|url| !url.trim().is_empty())
        .unwrap_or(DEFAULT_SERVER_URL);
    let url = format!(
        "{}/api/v1/qexed/{commit}/{language}.json",
        base.trim_end_matches('/')
    );
    fetch(client, &url, config.timeout()).await
}

/// 三级服务器回退拉取插件翻译：
/// `plugin_server_url[plugin]` → `plugin_author_server_url[author]` → `server_url`。
pub async fn fetch_plugin(
    client: &Client,
    config: &UpdateConfig,
    author: &str,
    plugin: &str,
    commit: &str,
    language: &str,
) -> Result<String, UpdateError> {
    let route = format!("/api/v1/{author}/{plugin}/{commit}/{language}.json");
    let mut errors: Vec<String> = Vec::new();
    let mut bases: Vec<String> = Vec::new();
    if let Some(lang_map) = config.plugin_server_url.get(plugin)
        && let Some(base) = lang_map.get(language)
    {
        bases.push(base.clone());
    }
    if let Some(base) = config.plugin_author_server_url.get(author) {
        bases.push(base.clone());
    }
    bases.push(config.effective_server_url());

    for base in bases {
        let url = format!("{}{}", base.trim_end_matches('/'), route);
        match fetch(client, &url, config.timeout()).await {
            Ok(text) => return Ok(text),
            Err(err) => errors.push(format!("{base}: {err}")),
        }
    }
    Err(UpdateError::AllSourcesFailed(errors.join("; ")))
}

/// 确保一种语言的翻译就绪：缓存命中 → 校验并返回；缺失/损坏 → 拉取、校验并交
/// [`TranslationStore`] 保存。`fetch_me` 为本体/插件各自的拉取 future。
pub async fn ensure_translations(
    store: &dyn TranslationStore,
    locale: &str,
    fetch_me: impl Future<Output = Result<String, UpdateError>>,
) -> Result<String, UpdateError> {
    if let Some(cached) = store.load(locale)
        && is_translation_object(&cached)
    {
        return Ok(cached);
    }
    let body = fetch_me.await?;
    if !is_translation_object(&body) {
        return Err(UpdateError::InvalidJson(
            "translation payload must be a JSON object".into(),
        ));
    }
    store.save(locale, &body)?;
    Ok(body)
}

fn is_translation_object(json: &str) -> bool {
    serde_json::from_str::<Value>(json).is_ok_and(|value| value.is_object())
}

/// 统计翻译 JSON 的键数量。
pub fn entry_count(json: &str) -> Result<usize, UpdateError> {
    let value: Value = serde_json::from_str(json)?;
    value
        .as_object()
        .map(|map| map.len())
        .ok_or_else(|| UpdateError::InvalidJson("translation payload must be an object".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::MemoryStore;

    #[tokio::test]
    async fn ensure_translations_uses_cache_and_rejects_invalid_payload() {
        let store = MemoryStore::new();
        store.save("zh-CN", r#"{"cached":"yes"}"#).unwrap();
        let called = std::sync::atomic::AtomicBool::new(false);
        let out = ensure_translations(&store, "zh-CN", async {
            called.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(r#"{"remote":"no"}"#.to_string())
        })
        .await
        .unwrap();
        assert_eq!(out, r#"{"cached":"yes"}"#);
        assert!(!called.load(std::sync::atomic::Ordering::SeqCst));

        let err = ensure_translations(&store, "en_us", async { Ok("[]".to_string()) })
            .await
            .unwrap_err();
        assert!(matches!(err, UpdateError::InvalidJson(_)));
        assert_eq!(store.load("en_us"), None);
    }
}
