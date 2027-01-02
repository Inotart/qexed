//! 可选插件配置：全部经核心 `PluginConfigRead` 的规范化 JSON 接收，不使用任何 TOML 库。

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// 核心定向推送的插件配置名（`<root>/plugins/qexed.language.update/config/language_update.toml`）。
pub const CONFIG_NAME: &str = "language_update";

/// 默认官方文档语言服务器（仅在配置启用但未指定 `server_url` 时使用）。
pub const DEFAULT_SERVER_URL: &str = "https://language.qexed.com/";

/// 翻译 JSON 交核心保存时的配置名前缀（核心校验名字仅允许 ASCII 字母数字与 `_`）。
pub const SAVED_CONFIG_PREFIX: &str = "language_";

/// 将语言标签转成合法的核心配置名（`zh-CN` → `language_zh_CN`）。
#[must_use]
pub fn saved_config_name(locale: &str) -> String {
    let normalized: String = locale
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{SAVED_CONFIG_PREFIX}{}", normalized.trim_matches('_'))
}

/// 在线语言文档/翻译更新配置（无配置时插件保持禁用，不发起网络请求）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateConfig {
    /// 是否启用在线拉取；默认关闭，避免无配置时产生网络流量。
    pub enable: bool,
    /// 默认语言服务器；enable 且未配置时使用 [`DEFAULT_SERVER_URL`]。
    pub server_url: Option<String>,
    /// 本体构建 commit；为空时不拉取本体翻译路由。
    pub commit: String,
    /// 定期自动拉取的语言列表。
    pub locales: Vec<String>,
    /// 后台轮询间隔（秒）；0 表示仅手动 `update_now`。
    pub interval_secs: u64,
    /// 单次 HTTP 请求超时（秒）。
    pub timeout_secs: u64,
    /// 按插件作者兜底的语言服务器映射：author → base url。
    pub plugin_author_server_url: HashMap<String, String>,
    /// 按插件单独指定的语言服务器映射：plugin → locale → base url。
    pub plugin_server_url: HashMap<String, HashMap<String, String>>,
}

impl Default for UpdateConfig {
    fn default() -> Self {
        Self {
            enable: false,
            server_url: None,
            commit: String::new(),
            locales: vec!["zh-CN".into(), "en_us".into()],
            interval_secs: 3600,
            timeout_secs: 5,
            plugin_author_server_url: HashMap::new(),
            plugin_server_url: HashMap::new(),
        }
    }
}

impl UpdateConfig {
    /// 从核心 `PluginConfigRead` 的规范化 JSON 解析配置。
    pub fn from_core_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }

    /// 生效的服务器 base url（去掉末尾 `/`）。
    #[must_use]
    pub fn effective_server_url(&self) -> String {
        self.server_url
            .as_deref()
            .filter(|url| !url.trim().is_empty())
            .unwrap_or(DEFAULT_SERVER_URL)
            .trim_end_matches('/')
            .to_string()
    }

    /// 单次请求超时时长。
    #[must_use]
    pub fn timeout(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.timeout_secs.max(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_disabled_and_names_are_valid_core_config_names() {
        let config = UpdateConfig::default();
        assert!(!config.enable);
        assert_eq!(config.effective_server_url(), "https://language.qexed.com");
        for locale in ["zh-CN", "en_us", "pt-br", "../evil"] {
            let name = saved_config_name(locale);
            assert!(name.starts_with("language_"));
            assert!(name[1..].chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
        }
        assert_eq!(saved_config_name("zh-CN"), "language_zh_CN");
    }

    #[test]
    fn parses_core_json_with_partial_fields() {
        let config =
            UpdateConfig::from_core_json(r#"{"enable":true,"commit":"abc123","locales":["zh-CN"]}"#)
                .unwrap();
        assert!(config.enable);
        assert_eq!(config.commit, "abc123");
        assert_eq!(config.locales, vec!["zh-CN"]);
        assert_eq!(config.timeout_secs, 5);
    }
}
