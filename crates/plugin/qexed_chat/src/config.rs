//! `qexed.chat` 配置模型与核心事件接入。
//!
//! 配置 I/O 与解析由核心独占：核心读取插件自身配置目录，解析后把**规范化 JSON**
//! 经 [`qexed_kernel::PluginConfigRead`] 定向推送给 `qexed.chat`；本插件仅用
//! `serde_json` 消费该 JSON，不读盘、不解析其他配置格式。
//! [`qexed_config::Config`] 1.0.0 trait 只用于声明配置路径/名称元数据。

use qexed_config::Config as QexedConfig;
use qexed_play_world::chat::{SignPolicy, DEFAULT_CHAT_FORMAT, DEFAULT_MAX_CHAT_LENGTH};
use serde::{Deserialize, Serialize};

/// 插件配置目录（相对服务器根目录，供核心定位；本插件不直接访问）。
pub const CONFIG_PATH: &str = "plugins/qexed.chat/config";
/// 插件配置名（不含扩展名，用于 `PluginConfigRead` / `PluginConfigSave` 的 `name`）。
pub const CONFIG_NAME: &str = "chat";
/// 每 10 秒允许的消息条数上限；`0` 表示不限速（默认，零回归）。
pub const DEFAULT_RATE_LIMIT_PER_10S: usize = 0;
pub const MAX_RATE_LIMIT_PER_10S: usize = 200;
/// 速率限制窗口。
pub const RATE_WINDOW: std::time::Duration = std::time::Duration::from_secs(10);

/// `chat` 插件配置视图（所有字段均可省略，缺失或越界值安全降级）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChatConfig {
    /// 聊天行格式模板，须包含 `{name}` 与 `{message}`；默认 `<{name}> {message}`。
    pub format: String,
    /// 单条聊天最大字符数（1..=256，与 26.4.1 `stringUtf8(256)` 对齐）。
    pub max_length: usize,
    /// 每 10 秒每玩家最大消息数；`0` 为不限速。
    pub rate_limit_per_10s: usize,
    /// 默认签名策略（结构层策略，非 Mojang RSA 验签）。
    pub sign_policy: SignPolicy,
}

impl Default for ChatConfig {
    fn default() -> Self {
        Self {
            format: DEFAULT_CHAT_FORMAT.to_string(),
            max_length: DEFAULT_MAX_CHAT_LENGTH,
            rate_limit_per_10s: DEFAULT_RATE_LIMIT_PER_10S,
            sign_policy: SignPolicy::AllowUnsigned,
        }
    }
}

impl QexedConfig for ChatConfig {
    const PATH: &'static str = CONFIG_PATH;
    const NAME: &'static str = CONFIG_NAME;
}

impl ChatConfig {
    /// 消费核心 `PluginConfigRead.content` 给出的规范化 JSON。
    pub fn from_core_json(json: &str) -> Result<Self, serde_json::Error> {
        let config: Self = serde_json::from_str(json)?;
        Ok(config.normalized())
    }

    /// 生成核心 `PluginConfigSave.content` 所需的规范化 JSON。
    pub fn to_core_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(&self.normalized())
    }

    /// 安全降级：模板缺少占位符/过长、长度越界、限速越界均回退默认值。
    #[must_use]
    pub fn normalized(&self) -> Self {
        let format = if self.format.is_empty()
            || self.format.chars().count() > 256
            || !self.format.contains("{name}")
            || !self.format.contains("{message}")
        {
            DEFAULT_CHAT_FORMAT.to_string()
        } else {
            self.format.clone()
        };
        let max_length = if (1..=DEFAULT_MAX_CHAT_LENGTH).contains(&self.max_length) {
            self.max_length
        } else {
            DEFAULT_MAX_CHAT_LENGTH
        };
        let rate_limit_per_10s = self.rate_limit_per_10s.min(MAX_RATE_LIMIT_PER_10S);
        Self {
            format,
            max_length,
            rate_limit_per_10s,
            sign_policy: self.sign_policy,
        }
    }

    /// 按模板渲染聊天行（仅替换 `{name}` 与 `{message}`，不做富文本解析）。
    #[must_use]
    pub fn render(&self, name: &str, message: &str) -> String {
        if self.format == DEFAULT_CHAT_FORMAT {
            format!("<{name}> {message}")
        } else {
            self.format
                .replace("{name}", name)
                .replace("{message}", message)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_matches_existing_chat_semantics() {
        let cfg = ChatConfig::default();
        assert_eq!(cfg.format, DEFAULT_CHAT_FORMAT);
        assert_eq!(cfg.max_length, 256);
        assert_eq!(cfg.rate_limit_per_10s, 0);
        assert_eq!(cfg.sign_policy, SignPolicy::AllowUnsigned);
        assert_eq!(cfg.render("Alice", "hello"), "<Alice> hello");
        assert_eq!(ChatConfig::PATH, "plugins/qexed.chat/config");
        assert_eq!(ChatConfig::NAME, "chat");
    }

    #[test]
    fn core_json_roundtrips_and_normalizes_out_of_range_values() {
        let json = r#"{
            "format": "[{name}] {message}",
            "max_length": 120,
            "rate_limit_per_10s": 5,
            "sign_policy": "require_valid"
        }"#;
        let config = ChatConfig::from_core_json(json).expect("valid JSON");
        assert_eq!(config.format, "[{name}] {message}");
        assert_eq!(config.max_length, 120);
        assert_eq!(config.rate_limit_per_10s, 5);
        assert_eq!(config.sign_policy, SignPolicy::RequireValid);
        assert_eq!(config.render("Bob", "hi"), "[Bob] hi");
        assert_eq!(
            ChatConfig::from_core_json(&config.to_core_json().unwrap()).unwrap(),
            config
        );

        let bad = r#"{
            "format": "{message}",
            "max_length": 9999,
            "rate_limit_per_10s": 5000,
            "sign_policy": "strip_signature"
        }"#;
        let normalized = ChatConfig::from_core_json(bad).unwrap();
        assert_eq!(normalized.format, DEFAULT_CHAT_FORMAT);
        assert_eq!(normalized.max_length, DEFAULT_MAX_CHAT_LENGTH);
        assert_eq!(normalized.rate_limit_per_10s, MAX_RATE_LIMIT_PER_10S);
        assert_eq!(normalized.sign_policy, SignPolicy::StripSignature);
    }

    #[test]
    fn malformed_json_is_rejected_without_panic() {
        assert!(ChatConfig::from_core_json("not json").is_err());
        assert!(ChatConfig::from_core_json(r#"{"sign_policy":"unknown"}"#).is_err());
    }
}
